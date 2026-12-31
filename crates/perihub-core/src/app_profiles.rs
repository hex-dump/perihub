//! App profiles: while an app is in focus, the keyboard shows one of the saved lightings and the
//! mouse switches to one of its onboard profiles. When no rule matches, both go back to how they were.
//!
//! Only the active profile changes on the mouse: its memory is never written. Key mappings are not
//! part of app profiles, because changing them writes the keyboard's memory.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::config::{AppProfiles, LightingPreset};
use crate::error::{Error, Result};
use crate::focus::{self, Focus};
use crate::manager::{DeviceStatus, Manager};

/// The app in focus as the engine last saw it, for the buttons PeriHub does (see [`crate::hidpp::buttons`]).
static FOCUSED_APP: Mutex<Option<String>> = Mutex::new(None);

/// The app in focus, lowercase as App profiles name it, while PeriHub follows the focus; `None` otherwise.
pub fn focused_app() -> Option<String> {
    FOCUSED_APP.lock().map(|f| f.clone()).unwrap_or(None)
}

/// Apps seen recently, offered when adding a rule.
const RECENT_APPS: usize = 12;
/// How long focus must settle before sending profile changes: skips transient window flips (such
/// as Alt-Tab, taskbar clicks or elevated windows polling `None` on Windows) so a wireless mouse is
/// not flooded with rapid `0x8100` switches.
const FOCUS_DEBOUNCE: Duration = Duration::from_millis(800);
/// The least time between the starts of two profile switches sent to a mouse behind a receiver (and between its
/// opening and the first switch), so that a run of focus changes slower than [`FOCUS_DEBOUNCE`] still gives the
/// mouse time to load each profile before the next one. A wired mouse and the keyboard lighting are not held back.
const MOUSE_SWITCH_GAP: Duration = Duration::from_secs(2);
/// After a mouse behind a receiver did not answer during a switch, App profiles send it nothing for this long, even
/// when it goes away and comes back in the meantime, and then start from the profile it reports instead of sending
/// the same switch again (issue #124).
const MOUSE_PAUSE: Duration = Duration::from_secs(60);
/// How long every request to a mouse behind a receiver gets a line in the log once a switch starts: the switch
/// and the next two presence checks (every 5 s), so that a mouse dropping off its receiver can be lined up, to
/// the millisecond, with the change of focus and what was sent to it (issue #124).
const MOUSE_TRACE: Duration = Duration::from_secs(12);

/// How soon a change refused because an earlier request to the device is still in doubt is tried again.
const BUSY_RETRY: Duration = Duration::from_millis(500);

#[derive(Default)]
struct PendingUpdate {
    deadline: Option<Instant>,
    stopped: bool,
}

#[derive(Default)]
struct Debouncer {
    pending: Mutex<PendingUpdate>,
    wake: Condvar,
}

#[derive(Default)]
struct State {
    profiles: AppProfiles,
    presets: Vec<LightingPreset>,
    focused: Option<Focus>,
    recent: Vec<String>,
    /// When the mouse last got the profile of each rule, by its app in lowercase (milliseconds since 1970).
    activated: HashMap<String, u64>,
    /// Preset shown on the keyboard right now (`None`: the normal lighting).
    lighting: Option<String>,
    /// Profile a rule activated on the mouse, and the profile to go back to afterwards.
    mouse: Option<u8>,
    mouse_before: Option<u8>,
    /// The product id of the mouse last seen, which `mouse_before` belongs to: it outlasts that mouse going away and
    /// coming back (a mouse that sleeps behind its receiver keeps the profile a rule gave it), not another mouse.
    mouse_product: Option<u16>,
    keyboard_connected: bool,
    mouse_connected: bool,
    mouse_on_receiver: bool,
    /// When App profiles last asked the mouse anything (or it was opened behind its receiver), for
    /// [`MOUSE_SWITCH_GAP`].
    mouse_asked: Option<Instant>,
    /// Until when the mouse behind a receiver is left alone after it did not answer (see [`MOUSE_PAUSE`]), and
    /// which mouse (product id): the pause survives that mouse going away and coming back, not another mouse.
    mouse_paused_until: Option<(Instant, u16)>,
    /// When App profiles last switched the mouse, and to which profile. Each switch also gets a line in the log
    /// (never the app in focus), so that a mouse dropping off its receiver can be lined up with them (issue #124).
    mouse_switched: Option<(Instant, u8)>,
    /// When the app in focus last changed, for the log of the switch that follows (issue #124).
    focus_seen: Option<Instant>,
}

pub struct AppProfileEngine {
    manager: Manager,
    state: Mutex<State>,
    /// Held while changing the devices, so two updates never interleave.
    applying: Mutex<()>,
    watching: AtomicBool,
    debouncer_started: AtomicBool,
    debouncer: Arc<Debouncer>,
    debounce_delay: Duration,
    /// [`MOUSE_SWITCH_GAP`] and [`MOUSE_PAUSE`], shorter in tests.
    mouse_gap: Duration,
    mouse_pause: Duration,
}

impl Drop for AppProfileEngine {
    fn drop(&mut self) {
        self.debouncer.pending.lock().unwrap().stopped = true;
        self.debouncer.wake.notify_all();
    }
}

impl AppProfileEngine {
    pub fn new(manager: Manager, profiles: AppProfiles, presets: Vec<LightingPreset>) -> Arc<Self> {
        Self::with_timing(manager, profiles, presets, FOCUS_DEBOUNCE, MOUSE_SWITCH_GAP, MOUSE_PAUSE)
    }

    #[cfg(test)]
    fn with_debounce(
        manager: Manager,
        profiles: AppProfiles,
        presets: Vec<LightingPreset>,
        debounce_delay: Duration,
    ) -> Arc<Self> {
        Self::with_timing(manager, profiles, presets, debounce_delay, MOUSE_SWITCH_GAP, MOUSE_PAUSE)
    }

    fn with_timing(
        manager: Manager,
        profiles: AppProfiles,
        presets: Vec<LightingPreset>,
        debounce_delay: Duration,
        mouse_gap: Duration,
        mouse_pause: Duration,
    ) -> Arc<Self> {
        let state = State { profiles, presets, ..State::default() };
        Arc::new(Self {
            manager,
            state: Mutex::new(state),
            applying: Mutex::new(()),
            watching: AtomicBool::new(false),
            debouncer_started: AtomicBool::new(false),
            debouncer: Arc::new(Debouncer::default()),
            debounce_delay,
            mouse_gap,
            mouse_pause,
        })
    }

    /// Starts following the focused app (once). `notify` is called on every change, for the interface.
    pub fn watch_focus(self: &Arc<Self>, notify: impl Fn(Option<&str>) + Send + 'static) {
        if self.watching.swap(true, Ordering::SeqCst) {
            return;
        }
        self.ensure_debouncer();
        let engine = self.clone();
        let started = focus::watch(move |focus| {
            if engine.focus_moved(focus) {
                notify(engine.focused().as_deref());
            }
        });
        if !started {
            self.watching.store(false, Ordering::SeqCst);
        }
    }

    fn ensure_debouncer(self: &Arc<Self>) {
        if self.debouncer_started.swap(true, Ordering::SeqCst) {
            return;
        }
        let weak = Arc::downgrade(self);
        let debouncer = Arc::clone(&self.debouncer);
        let spawned = std::thread::Builder::new().name("perihub-app-profiles".into()).spawn(move || {
            loop {
                let should_update = {
                    let mut pending = debouncer.pending.lock().unwrap();
                    loop {
                        if pending.stopped || weak.strong_count() == 0 {
                            return;
                        }
                        let Some(at) = pending.deadline else {
                            pending = debouncer.wake.wait(pending).unwrap();
                            continue;
                        };
                        let now = Instant::now();
                        if now >= at {
                            pending.deadline = None;
                            break true;
                        }
                        let (guard, _) =
                            debouncer.wake.wait_timeout(pending, at.saturating_duration_since(now)).unwrap();
                        pending = guard;
                    }
                };
                if should_update {
                    let Some(engine) = weak.upgrade() else { break };
                    engine.update();
                }
            }
        });
        if spawned.is_err() {
            self.debouncer_started.store(false, Ordering::SeqCst);
        }
    }

    fn schedule_update(self: &Arc<Self>) {
        if self.debounce_delay.is_zero() {
            self.debouncer.pending.lock().unwrap().deadline = None;
            self.update();
            return;
        }
        self.ensure_debouncer();
        // Only the focus settling here: the mouse's own timing (gap, pause) is kept by [`Self::apply_mouse`], so
        // the keyboard lighting is not held back by it.
        self.debouncer.pending.lock().unwrap().deadline = Some(Instant::now() + self.debounce_delay);
        self.debouncer.wake.notify_one();
    }

    /// Runs an update at `at` unless one is due sooner (which comes back here if it is still too early).
    fn update_at(&self, at: Instant) {
        let mut pending = self.debouncer.pending.lock().unwrap();
        pending.deadline = Some(pending.deadline.map_or(at, |due| due.min(at)));
        self.debouncer.wake.notify_one();
    }

    pub fn set_profiles(&self, profiles: AppProfiles, presets: Vec<LightingPreset>) {
        self.debouncer.pending.lock().unwrap().deadline = None;
        {
            let mut state = self.state.lock().unwrap();
            state.profiles = profiles;
            state.presets = presets;
        }
        self.update();
    }

    #[cfg(test)]
    fn focus_changed(self: &Arc<Self>, app: Option<String>) -> bool {
        self.focus_moved(app.map(Focus::from))
    }

    /// Returns `true` if the focused app changed.
    fn focus_moved(self: &Arc<Self>, focus: Option<Focus>) -> bool {
        {
            let mut state = self.state.lock().unwrap();
            if state.focused == focus {
                return false;
            }
            state.focus_seen = Some(Instant::now());
            // A line for each change while a mouse may be switched, so that a mouse dropping off its receiver can
            // be lined up with the changes of focus (issue #124). Never the app: only what its rule asks for.
            if state.profiles.enabled && state.mouse_connected {
                match state.profiles.mouse_profile_for(focus.as_ref()) {
                    Some(number) => {
                        log::info!("app profiles: the app in focus changed; its rule asks for mouse profile {number}")
                    }
                    None => log::info!("app profiles: the app in focus changed; no rule asks for a mouse profile"),
                }
            }
            let app = focus.as_ref().map(|f| f.app.clone());
            if let Some(app) = &app {
                state.recent.retain(|a| a != app);
                state.recent.insert(0, app.clone());
                state.recent.truncate(RECENT_APPS);
            }
            if let Ok(mut focused) = FOCUSED_APP.lock() {
                *focused = app;
            }
            state.focused = focus;
        }
        self.schedule_update();
        true
    }

    pub fn focused(&self) -> Option<String> {
        self.state.lock().unwrap().focused.as_ref().map(|f| f.app.clone())
    }

    /// When each rule last gave the mouse its profile since PeriHub started, by its app in lowercase.
    pub fn activated(&self) -> HashMap<String, u64> {
        self.state.lock().unwrap().activated.clone()
    }

    pub fn recent_apps(&self) -> Vec<String> {
        self.state.lock().unwrap().recent.clone()
    }

    /// The normal lighting was just applied from the interface.
    pub fn lighting_reset(&self) {
        self.state.lock().unwrap().lighting = None;
    }

    /// Read-only mode went off: the rule of the app in focus, which was not applied while it was on, is now.
    pub fn read_only_off(self: &Arc<Self>) {
        self.schedule_update();
    }

    /// A device that connects starts from its own settings, so the matching rule is applied again.
    pub fn devices_changed(&self, status: &DeviceStatus) {
        let presence_changed = {
            let mut state = self.state.lock().unwrap();
            let mut changed = false;
            if state.keyboard_connected != status.keyboard.is_some() {
                changed = true;
                state.keyboard_connected = status.keyboard.is_some();
                state.lighting = None;
            }
            // One scan can replace the cable with the receiver without ever reporting a missing mouse.
            // Recheck the active profile on the new connection, but keep the return profile for the same model.
            let replaced = status
                .mouse
                .as_ref()
                .is_some_and(|m| state.mouse_product != Some(m.product_id) || state.mouse_on_receiver != m.receiver);
            if state.mouse_connected != status.mouse.is_some() || replaced {
                changed = true;
                // Lines a mouse that drops off its receiver up with the last switch (issue #124).
                if state.mouse_connected
                    && state.profiles.enabled
                    && let Some((at, to)) = state.mouse_switched
                {
                    log::info!(
                        "app profiles: the mouse went away {} s after the last switch (to profile {to})",
                        at.elapsed().as_secs()
                    );
                }
                state.mouse_connected = status.mouse.is_some();
                state.mouse = None;
                // The profile to go back to outlasts the same mouse going away and coming back: it kept the profile
                // the rule gave it, and the app that lost the focus meanwhile must still give it back (issue #124).
                if let Some(mouse) = &status.mouse {
                    if state.mouse_product != Some(mouse.product_id) {
                        state.mouse_before = None;
                    }
                    state.mouse_product = Some(mouse.product_id);
                    state.mouse_on_receiver = mouse.receiver;
                    // The pause of a mouse that did not answer outlasts its going away and coming back (issue
                    // #124: it drops off the receiver and is opened again ten seconds later); another mouse
                    // starts without it.
                    if state.mouse_paused_until.is_some_and(|(_, product_id)| product_id != mouse.product_id) {
                        state.mouse_paused_until = None;
                    }
                    // It was just opened, which is a burst of requests through the receiver: the first switch
                    // keeps the gap after it.
                    if mouse.receiver {
                        state.mouse_asked = Some(Instant::now());
                    }
                }
            }
            changed
        };
        let mut pending = self.debouncer.pending.lock().unwrap();
        // A change that is not a device coming or going (the manager reports every one, of any device) is no reason
        // to apply a focus that is still settling, or a switch that waits for its gap: the update already due reads
        // the state as it is then. Without this, an Alt-Tab through other windows reached the mouse as the switches
        // the debounce is there to skip (issue #124).
        if !presence_changed && pending.deadline.is_some() {
            return;
        }
        pending.deadline = None;
        drop(pending);
        self.update();
    }

    fn update(&self) {
        // Read-only mode: nothing is sent; the rule is applied when it goes off (see [`Self::read_only_off`]).
        if crate::writes::read_only() {
            return;
        }
        let _applying = self.applying.lock().unwrap();
        let (lighting, mouse) = self.targets();
        if let Err(error) = self.apply_lighting(lighting) {
            log::warn!("app profiles: keyboard lighting not changed: {error}");
        }
        if let Err(error) = self.apply_mouse(mouse) {
            log::warn!("app profiles: mouse profile not changed: {error}");
        }
        self.note_activated();
    }

    /// Remembers when the rule of the app in focus had its profile on the mouse, to show that it works.
    fn note_activated(&self) {
        let mut state = self.state.lock().unwrap();
        if !state.profiles.enabled || !state.mouse_connected || state.profiles.pinned_profile().is_some() {
            return;
        }
        let rule = state.focused.as_ref().and_then(|focus| state.profiles.rule_for(focus));
        if let Some(rule) = rule.filter(|r| r.mouse_profile.is_some() && r.mouse_profile == state.mouse) {
            let app = rule.app.trim().to_lowercase();
            let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64;
            state.activated.insert(app, now);
        }
    }

    /// What the matching rule asks for: a preset name and a mouse profile.
    fn targets(&self) -> (Option<String>, Option<u8>) {
        let state = self.state.lock().unwrap();
        let pinned = state.profiles.pinned_profile();
        if !state.profiles.enabled {
            return (None, pinned);
        }
        let rule = state.focused.as_ref().and_then(|focus| state.profiles.rule_for(focus));
        let lighting =
            rule.and_then(|r| r.lighting.clone()).filter(|name| state.presets.iter().any(|p| &p.name == name));
        (lighting, pinned.or_else(|| state.profiles.mouse_profile_for(state.focused.as_ref())))
    }

    fn apply_lighting(&self, target: Option<String>) -> Result<()> {
        let lighting = {
            let state = self.state.lock().unwrap();
            if state.lighting == target || !state.keyboard_connected {
                return Ok(());
            }
            match &target {
                Some(name) => state.presets.iter().find(|p| &p.name == name).map(|p| p.lighting.clone()),
                None => None,
            }
        };
        let lighting = lighting.unwrap_or_else(|| self.manager.keyboard_config().lighting);
        if let Err(error) = self.manager.keyboard()?.call(move |k| k.set_lighting(lighting)) {
            // An earlier request to the keyboard did not respond in time and may still run: the lighting of the app
            // in focus goes out once it ends, not at the next change of focus.
            if matches!(error, Error::Unconfirmed | Error::Busy) {
                self.update_at(Instant::now() + BUSY_RETRY);
            }
            return Err(error);
        }
        self.state.lock().unwrap().lighting = target;
        Ok(())
    }

    fn apply_mouse(&self, target: Option<u8>) -> Result<()> {
        let (before, asked, paused, focus_seen) = {
            let state = self.state.lock().unwrap();
            // Nothing is applied, but a profile to go back to is still owed: the rule that gave it is gone and the
            // mouse may still be on it (it came back from sleep on it, or its switch got there without an answer).
            let owes_a_return = target.is_none() && state.mouse_before.is_some();
            if (state.mouse == target && !owes_a_return) || !state.mouse_connected {
                return Ok(());
            }
            (state.mouse_before, state.mouse_asked, state.mouse_paused_until, state.focus_seen)
        };
        // Untested models are read-only, and so is a Bluetooth connection PeriHub does not change: their profile is
        // left alone. A tested memory over Bluetooth is `verified` only where PeriHub changes it (issue #43).
        let Some(info) = self.manager.status().mouse.filter(|m| m.verified) else {
            return Ok(());
        };
        // Behind a receiver, switches keep their distance and a mouse that did not answer is left alone for a
        // while (issue #124). With its cable, it is switched at once.
        let over_receiver = info.receiver;
        if over_receiver {
            let mut ready = asked.map(|asked| asked + self.mouse_gap);
            if let Some((until, _)) = paused {
                ready = ready.max(Some(until));
            }
            if let Some(ready) = ready.filter(|&ready| Instant::now() < ready) {
                log::info!(
                    "app profiles: mouse switch held back {} ms (two seconds between switches, or a pause)",
                    ready.saturating_duration_since(Instant::now()).as_millis()
                );
                self.update_at(ready);
                return Ok(());
            }
            match focus_seen {
                Some(at) => log::info!(
                    "app profiles: mouse switch starts {} ms after the app in focus changed",
                    at.elapsed().as_millis()
                ),
                None => log::info!("app profiles: mouse switch starts"),
            }
        }
        // Each switch over the radio is kept to what it needs (issue #124): the active profile, then, only when it
        // has to change, one write (the profile list is read again only when it may have changed). It goes
        // through the mouse's thread, which takes its turns on the receiver with everything else PeriHub sends.
        let mouse = self.manager.mouse()?;
        self.state.lock().unwrap().mouse_asked = Some(Instant::now());
        // The profile the mouse was on, as soon as it is read: a switch that fails after that may still have got there.
        let seen = Arc::new(Mutex::new(None));
        let seen_by_mouse = Arc::clone(&seen);
        // It gives the profile to go back to later, and the switch it sent (from, to), if any.
        let result = mouse.call(move |m| {
            if over_receiver {
                m.trace_requests_for(MOUSE_TRACE);
            }
            let active = m.active_profile()?;
            *seen_by_mouse.lock().unwrap() = Some(active);
            // Back to the profile in use before the first rule, if it is still enabled.
            let go_back = |m: &mut crate::mouse::MouseTask| -> Result<Option<(u8, u8)>> {
                if let Some(prev) = before.filter(|&prev| prev != active) {
                    if m.switch_profile_if_enabled(prev)? {
                        return Ok(Some((active, prev)));
                    }
                    log::warn!("app profiles: profile {prev} is disabled on the mouse; staying on {active}");
                }
                Ok(None)
            };
            match target {
                // Already the active one: nothing to send, not even a reading of the profile list.
                // Remember the profile in use before the first rule, to go back to it later.
                Some(number) if number == active => Ok((before.or(Some(active)), None)),
                Some(number) => {
                    if m.switch_profile_if_enabled(number)? {
                        Ok((before.or(Some(active)), Some((active, number))))
                    } else {
                        log::warn!("app profiles: profile {number} is disabled on the mouse; skipping");
                        Ok((None, go_back(m)?))
                    }
                }
                None => Ok((None, go_back(m)?)),
            }
        });
        if result.is_err() {
            // Whether the switch got there is not known (see below): the profile to go back to is not lost with it.
            let seen = *seen.lock().unwrap();
            let mut state = self.state.lock().unwrap();
            if let (Some(seen), Some(wanted), None) = (seen, target, state.mouse_before)
                && seen != wanted
            {
                state.mouse_before = Some(seen);
            }
        }
        let (back, switched) = match result {
            Ok(done) => done,
            // The mouse stopped answering in the middle of it: whether the switch got there is not known, and
            // sending it again, or the next one, to a mouse that does not answer is what must not happen. It is
            // left alone for a while; the next switch reads its active profile first.
            // The same for a switch that may still finish (Unconfirmed), or one refused because an earlier request
            // to the mouse may still finish (Busy).
            Err(error @ (Error::Timeout | Error::Unconfirmed | Error::Busy | Error::Unreachable | Error::Hid(_)))
                if over_receiver =>
            {
                let until = Instant::now() + self.mouse_pause;
                self.state.lock().unwrap().mouse_paused_until = Some((until, info.product_id));
                log::warn!(
                    "app profiles: the mouse did not answer; no profile switch for {} s",
                    self.mouse_pause.as_secs()
                );
                self.update_at(until);
                return Err(error);
            }
            // With its cable: tried again once the request in doubt has had time to end, with what the app in focus
            // asks for then. Refused requests send nothing, so this is no storm, and the switch is not lost.
            Err(error @ (Error::Unconfirmed | Error::Busy)) => {
                self.update_at(Instant::now() + BUSY_RETRY);
                return Err(error);
            }
            Err(error) => return Err(error),
        };
        let mut state = self.state.lock().unwrap();
        state.mouse = target;
        state.mouse_before = back;
        if let Some((from, to)) = switched {
            log::info!("app profiles: mouse switched from profile {from} to {to}");
            state.mouse_switched = Some((Instant::now(), to));
        } else if over_receiver {
            log::info!("app profiles: no mouse switch needed");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::AppRule;
    use crate::hidpp::models::MODELS;
    use crate::hidpp::tests::{FakeDevice, reply};
    use crate::hidpp::{HidppDevice, OnboardInfo, feature, profile};
    use crate::mouse::MouseTask;
    use std::sync::Mutex as StdMutex;

    /// Minimal simulated G502 HERO over a receiver or cable for testing AppProfileEngine.
    #[derive(Clone)]
    struct TestMouse {
        features: &'static [u16],
        onboard: OnboardInfo,
        user: Vec<Vec<u8>>,
        active: [u8; 2],
        selected: Vec<[u8; 2]>,
        /// How many times the profile list (sector 0) was read from its start.
        list_reads: usize,
        /// Every request it got.
        requests: usize,
        /// It stops answering, as the mouse of issue #124 did in the middle of a switch.
        silent: bool,
        /// The next profile switch gets there, but its answer is lost and the mouse is silent from then on: the
        /// switch that PeriHub cannot tell from one that never arrived.
        lose_select_reply: bool,
    }

    fn sim_mouse(enabled: &[bool]) -> (MouseTask, Arc<StdMutex<TestMouse>>) {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/g502");
        let mut user: Vec<Vec<u8>> =
            (0..6).map(|s| std::fs::read(format!("{dir}/sector_{s:04x}.bin")).unwrap()).collect();
        user.resize(16, vec![0; 256]);
        user[0] = profile::build_directory(enabled, 256);
        let onboard = OnboardInfo {
            memory_model: 1,
            profile_format: 2,
            macro_format: 1,
            profile_count: 5,
            rom_profile_count: 5,
            button_count: 11,
            sector_count: 16,
            sector_size: 256,
            has_gshift: true,
            has_dpi_shift: true,
        };
        let state = Arc::new(StdMutex::new(TestMouse {
            features: &[
                feature::ROOT,
                feature::FEATURE_SET,
                feature::DEVICE_INFO,
                feature::DEVICE_NAME,
                feature::ONBOARD_PROFILES,
                feature::ADJUSTABLE_DPI,
                feature::REPORT_RATE,
            ],
            onboard,
            user,
            active: [0, 1],
            selected: Vec::new(),
            list_reads: 0,
            requests: 0,
            silent: false,
            lose_select_reply: false,
        }));
        let mouse = state.clone();
        let fake = FakeDevice::new(move |request| {
            let mut m = mouse.lock().unwrap();
            m.requests += 1;
            if m.silent {
                return vec![];
            }
            let (index, function) = (request[2] as usize, request[3] >> 4);
            let payload: Vec<u8> = if index == 0 && function == 1 {
                vec![4, 2, request[6]]
            } else if index == 0 && function == 0 {
                let id = u16::from_be_bytes([request[4], request[5]]);
                let found = m.features.iter().position(|&f| f == id).map_or(0, |i| i as u8);
                vec![found]
            } else {
                let p = &request[4..];
                match (m.features[index], function) {
                    (feature::DEVICE_INFO, 0) => vec![1],
                    (feature::DEVICE_INFO, 1) => vec![0, b'U', b'1', b' ', 0x27, 0x03, 0, 0],
                    (feature::FEATURE_SET, 0) => vec![m.features.len() as u8 - 1],
                    (feature::FEATURE_SET, 1) => {
                        let id = m.features[p[0] as usize];
                        vec![(id >> 8) as u8, id as u8, 0, 0]
                    }
                    (feature::DEVICE_NAME, 0) => vec![4],
                    (feature::DEVICE_NAME, 1) => b"G502\0\0\0\0\0\0\0\0\0\0\0\0".to_vec(),
                    (feature::ADJUSTABLE_DPI, 1) => vec![0, 0, 0x64, 0xE0, 0x32, 0x64, 0],
                    (feature::ADJUSTABLE_DPI, 2) => vec![0, 0x03, 0x20, 0x03, 0x20],
                    (feature::REPORT_RATE, 0) => vec![0x8B],
                    (feature::ONBOARD_PROFILES, 0) => {
                        let [hi, lo] = m.onboard.sector_size.to_be_bytes();
                        vec![
                            m.onboard.memory_model,
                            m.onboard.profile_format,
                            m.onboard.macro_format,
                            m.onboard.profile_count,
                            m.onboard.rom_profile_count,
                            m.onboard.button_count,
                            m.onboard.sector_count,
                            hi,
                            lo,
                            0x0A,
                        ]
                    }
                    (feature::ONBOARD_PROFILES, 2) => vec![1],
                    (feature::ONBOARD_PROFILES, 3) => {
                        let active = [p[0], p[1]];
                        m.active = active;
                        m.selected.push(active);
                        if m.lose_select_reply {
                            m.lose_select_reply = false;
                            m.silent = true;
                            return vec![];
                        }
                        vec![]
                    }
                    (feature::ONBOARD_PROFILES, 4) => m.active.to_vec(),
                    (feature::ONBOARD_PROFILES, 5) => {
                        let sector = u16::from_be_bytes([p[0], p[1]]) as usize;
                        let offset = u16::from_be_bytes([p[2], p[3]]) as usize;
                        if (sector, offset) == (0, 0) {
                            m.list_reads += 1;
                        }
                        m.user[sector][offset..offset + 16].to_vec()
                    }
                    _ => return vec![],
                }
            };
            vec![reply(request, &payload)]
        });
        let model = MODELS.iter().find(|m| m.product_id == 0xC08B).unwrap();
        let dev = HidppDevice::new(fake, 0xFF, true).unwrap();
        (MouseTask::open(dev, model, false).unwrap(), state)
    }

    #[test]
    fn skips_disabled_mouse_profiles_instead_of_sending_0x8100_switches() {
        let (task, sim) = sim_mouse(&[true, true, false, false, false]);
        let manager = Manager::with_mouse_for_test(task);
        let status = manager.status();
        let profiles = AppProfiles {
            enabled: true,
            rules: vec![
                AppRule { app: "game.exe".into(), lighting: None, mouse_profile: Some(4), ..Default::default() },
                AppRule { app: "editor.exe".into(), lighting: None, mouse_profile: Some(2), ..Default::default() },
            ],
            ..Default::default()
        };
        let engine = AppProfileEngine::with_debounce(manager, profiles, Vec::new(), Duration::ZERO);
        engine.devices_changed(&status);

        // Rule targeting disabled profile 4 sends nothing to the mouse.
        assert!(engine.focus_changed(Some("game.exe".into())));
        assert!(sim.lock().unwrap().selected.is_empty());

        // Switching to an enabled rule switches to profile 2, and disabled rule restores profile 1.
        assert!(engine.focus_changed(Some("editor.exe".into())));
        assert!(engine.focus_changed(Some("game.exe".into())));
        assert_eq!(sim.lock().unwrap().selected, [[0, 2], [0, 1]]);
    }

    /// Issue #124: over the radio, the first switch reads the profile list, the next ones are the reading of the
    /// active profile and one write, and a rule whose profile is already the active one sends nothing but the
    /// reading of the active profile.
    #[test]
    fn a_switch_is_one_reading_and_one_write_and_nothing_when_the_profile_is_already_active() {
        let (task, sim) = sim_mouse(&[true, true, true, false, false]);
        let manager = Manager::with_mouse_for_test(task);
        let status = manager.status();
        let profiles = AppProfiles {
            enabled: true,
            rules: vec![
                AppRule { app: "editor.exe".into(), lighting: None, mouse_profile: Some(1), ..Default::default() },
                AppRule { app: "game.exe".into(), lighting: None, mouse_profile: Some(2), ..Default::default() },
            ],
            ..Default::default()
        };
        let engine = AppProfileEngine::with_debounce(manager, profiles, Vec::new(), Duration::ZERO);
        engine.devices_changed(&status);
        let start = sim.lock().unwrap().list_reads;
        let reads = || sim.lock().unwrap().list_reads - start;

        // Profile 1 is already active: no reading of the list, no switch.
        assert!(engine.focus_changed(Some("editor.exe".into())));
        assert_eq!(reads(), 0);
        assert!(sim.lock().unwrap().selected.is_empty());

        // 1 -> 2: one reading of the list, one switch.
        assert!(engine.focus_changed(Some("game.exe".into())));
        assert_eq!(reads(), 1);
        assert_eq!(sim.lock().unwrap().selected, [[0, 2]]);

        // No rule: back to profile 1, with the list just read: the active profile, then the switch.
        let requests = sim.lock().unwrap().requests;
        assert!(engine.focus_changed(Some("notes.exe".into())));
        assert_eq!(reads(), 1);
        assert_eq!(sim.lock().unwrap().requests - requests, 2);
        assert_eq!(sim.lock().unwrap().selected, [[0, 2], [0, 1]]);
    }

    /// Issue #124: every switch App profiles send is remembered (and logged), and only those: a rule whose
    /// profile is already the active one sends nothing and leaves no trace.
    #[test]
    fn only_the_switches_sent_to_the_mouse_are_noted() {
        let (task, sim) = sim_mouse(&[true, true, true, false, false]);
        let manager = Manager::with_mouse_for_test(task);
        let status = manager.status();
        let profiles = AppProfiles {
            enabled: true,
            rules: vec![
                AppRule { app: "editor.exe".into(), lighting: None, mouse_profile: Some(1), ..Default::default() },
                AppRule { app: "game.exe".into(), lighting: None, mouse_profile: Some(3), ..Default::default() },
            ],
            ..Default::default()
        };
        let engine = AppProfileEngine::with_debounce(manager, profiles, Vec::new(), Duration::ZERO);
        engine.devices_changed(&status);
        let switched = || engine.state.lock().unwrap().mouse_switched.map(|(_, to)| to);

        assert!(engine.focus_changed(Some("editor.exe".into())));
        assert_eq!(switched(), None, "profile 1 was already active");

        let before = Instant::now();
        assert!(engine.focus_changed(Some("game.exe".into())));
        assert_eq!(switched(), Some(3));
        assert!(engine.state.lock().unwrap().mouse_switched.is_some_and(|(at, _)| at >= before));

        // No rule: back to profile 1, which is a switch too.
        assert!(engine.focus_changed(Some("notes.exe".into())));
        assert_eq!(switched(), Some(1));
        assert_eq!(sim.lock().unwrap().selected, [[0, 3], [0, 1]]);
    }

    /// The simulated mouse behind a LIGHTSPEED receiver.
    fn sim_mouse_on_receiver(enabled: &[bool]) -> (MouseTask, Arc<StdMutex<TestMouse>>) {
        let (mut task, sim) = sim_mouse(enabled);
        task.info.receiver = true;
        (task, sim)
    }

    fn wait_until(what: impl Fn() -> bool) {
        for _ in 0..400 {
            if what() {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Issue #124: a mouse behind a receiver that stops answering during a switch gets nothing more from App
    /// profiles for a while, neither the same switch again nor the next one, not even when it drops off the
    /// receiver and is opened again.
    #[test]
    fn a_mouse_that_stops_answering_is_left_alone_even_when_it_comes_back() {
        let (task, sim) = sim_mouse_on_receiver(&[true, true, true, false, false]);
        let manager = Manager::with_mouse_for_test(task);
        let status = manager.status();
        let profiles = AppProfiles {
            enabled: true,
            rules: vec![
                AppRule { app: "game.exe".into(), lighting: None, mouse_profile: Some(2), ..Default::default() },
                AppRule { app: "editor.exe".into(), lighting: None, mouse_profile: Some(3), ..Default::default() },
            ],
            ..Default::default()
        };
        let engine = AppProfileEngine::with_timing(
            manager,
            profiles,
            Vec::new(),
            Duration::ZERO,
            Duration::ZERO,
            Duration::from_secs(60),
        );
        engine.devices_changed(&status);
        assert!(engine.focus_changed(Some("game.exe".into())));
        assert_eq!(sim.lock().unwrap().selected, [[0, 2]]);

        // It stops answering: one request, which times out, and then nothing at all.
        sim.lock().unwrap().silent = true;
        let requests = sim.lock().unwrap().requests;
        assert!(engine.focus_changed(Some("editor.exe".into())));
        assert_eq!(sim.lock().unwrap().requests - requests, 1);
        sim.lock().unwrap().silent = false;
        let requests = sim.lock().unwrap().requests;
        for app in ["notes.exe", "game.exe", "editor.exe"] {
            assert!(engine.focus_changed(Some(app.into())));
        }
        assert_eq!(sim.lock().unwrap().requests, requests, "a mouse that did not answer was asked again");

        // Gone and back, as the mouse of #124 drops off the receiver and is opened again: still left alone.
        let mut gone = status.clone();
        gone.mouse = None;
        engine.devices_changed(&gone);
        engine.devices_changed(&status);
        assert!(engine.focus_changed(Some("game.exe".into())));
        assert_eq!(sim.lock().unwrap().requests, requests, "the pause ended when the mouse came back");
        assert_eq!(sim.lock().unwrap().selected, [[0, 2]]);
    }

    /// Issue #124: a switch sent to a mouse behind a receiver puts every request to it in the log for a while
    /// (the switch and the presence checks after it), with the time of the change of focus; on its cable it
    /// does not.
    #[test]
    fn a_switch_over_the_radio_logs_each_request_to_the_mouse() {
        for on_receiver in [true, false] {
            let (task, sim) = if on_receiver {
                sim_mouse_on_receiver(&[true, true, true, false, false])
            } else {
                sim_mouse(&[true, true, true, false, false])
            };
            let manager = Manager::with_mouse_for_test(task);
            let status = manager.status();
            let profiles = AppProfiles {
                enabled: true,
                rules: vec![AppRule {
                    app: "game.exe".into(),
                    lighting: None,
                    mouse_profile: Some(3),
                    ..Default::default()
                }],
                ..Default::default()
            };
            let engine = AppProfileEngine::with_timing(
                manager.clone(),
                profiles,
                Vec::new(),
                Duration::ZERO,
                Duration::ZERO,
                Duration::from_secs(60),
            );
            engine.devices_changed(&status);
            let tracing = || manager.mouse().unwrap().call(|m| Ok(m.tracing_requests())).unwrap();
            assert!(!tracing(), "nothing was switched yet");

            let before = Instant::now();
            assert!(engine.focus_changed(Some("game.exe".into())));
            assert!(engine.state.lock().unwrap().focus_seen.is_some_and(|at| at >= before));
            assert_eq!(sim.lock().unwrap().selected, [[0, 3]]);
            assert_eq!(tracing(), on_receiver);
        }
    }

    /// Once the pause is over, App profiles start from the profile the mouse reports: nothing is sent again when
    /// the switch did get there.
    #[test]
    fn after_the_pause_switches_start_from_the_profile_the_mouse_reports() {
        let (task, sim) = sim_mouse_on_receiver(&[true, true, true, false, false]);
        let manager = Manager::with_mouse_for_test(task);
        let status = manager.status();
        let profiles = AppProfiles {
            enabled: true,
            rules: vec![
                AppRule { app: "game.exe".into(), lighting: None, mouse_profile: Some(2), ..Default::default() },
                AppRule { app: "editor.exe".into(), lighting: None, mouse_profile: Some(3), ..Default::default() },
            ],
            ..Default::default()
        };
        let pause = Duration::from_millis(400);
        let engine = AppProfileEngine::with_timing(
            manager,
            profiles,
            Vec::new(),
            Duration::from_millis(10),
            Duration::ZERO,
            pause,
        );
        engine.devices_changed(&status);
        assert!(engine.focus_changed(Some("editor.exe".into())));
        sim.lock().unwrap().silent = true;
        wait_until(|| engine.state.lock().unwrap().mouse_paused_until.is_some());
        let paused_at = Instant::now();
        assert!(engine.state.lock().unwrap().mouse_paused_until.is_some());

        // The switch got there after all, and the mouse comes back during the pause.
        {
            let mut m = sim.lock().unwrap();
            m.silent = false;
            m.active = [0, 3];
        }
        let mut gone = status.clone();
        gone.mouse = None;
        engine.devices_changed(&gone);
        engine.devices_changed(&status);
        let requests = sim.lock().unwrap().requests;
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(sim.lock().unwrap().requests, requests, "asked during the pause");

        // After it: the active profile is read, and it is already the one asked for.
        wait_until(|| sim.lock().unwrap().requests > requests);
        assert!(paused_at.elapsed() >= pause - Duration::from_millis(150));
        std::thread::sleep(Duration::from_millis(50));
        assert!(sim.lock().unwrap().selected.is_empty(), "the switch was sent again");
        assert_eq!(engine.state.lock().unwrap().mouse, Some(3));
    }

    /// Two switches sent to a mouse behind a receiver are at least the gap apart, even when the app in focus
    /// settles sooner.
    #[test]
    fn mouse_switches_keep_their_distance() {
        let (task, sim) = sim_mouse_on_receiver(&[true, true, true, false, false]);
        let manager = Manager::with_mouse_for_test(task);
        let status = manager.status();
        let profiles = AppProfiles {
            enabled: true,
            rules: vec![AppRule {
                app: "game.exe".into(),
                lighting: None,
                mouse_profile: Some(2),
                ..Default::default()
            }],
            ..Default::default()
        };
        let gap = Duration::from_millis(600);
        let engine =
            AppProfileEngine::with_timing(manager, profiles, Vec::new(), Duration::from_millis(30), gap, MOUSE_PAUSE);
        engine.devices_changed(&status);
        let selected = || sim.lock().unwrap().selected.clone();

        assert!(engine.focus_changed(Some("game.exe".into())));
        wait_until(|| !selected().is_empty());
        let first = Instant::now();
        assert_eq!(selected(), [[0, 2]]);
        assert!(engine.focus_changed(Some("notes.exe".into())));
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(selected(), [[0, 2]], "the next switch came before the gap");
        wait_until(|| selected().len() >= 2);
        assert_eq!(selected(), [[0, 2], [0, 1]]);
        assert!(first.elapsed() >= gap - Duration::from_millis(100));
    }

    /// A status change (or new rules) while a switch waits for the gap does not send it sooner, and a mouse
    /// that was just opened behind its receiver gets the gap before its first switch.
    #[test]
    fn a_status_change_does_not_bypass_the_gap() {
        let (task, sim) = sim_mouse_on_receiver(&[true, true, true, false, false]);
        let manager = Manager::with_mouse_for_test(task);
        let status = manager.status();
        let profiles = AppProfiles {
            enabled: true,
            rules: vec![AppRule {
                app: "game.exe".into(),
                lighting: None,
                mouse_profile: Some(2),
                ..Default::default()
            }],
            ..Default::default()
        };
        let gap = Duration::from_millis(500);
        let engine = AppProfileEngine::with_timing(
            manager,
            profiles.clone(),
            Vec::new(),
            Duration::from_millis(10),
            gap,
            MOUSE_PAUSE,
        );
        let opened = Instant::now();
        engine.devices_changed(&status);
        let selected = || sim.lock().unwrap().selected.clone();

        // Just opened: the first switch waits for the gap.
        assert!(engine.focus_changed(Some("game.exe".into())));
        std::thread::sleep(Duration::from_millis(100));
        engine.devices_changed(&status);
        assert!(selected().is_empty(), "a switch right after the mouse was opened");
        wait_until(|| !selected().is_empty());
        assert!(opened.elapsed() >= gap - Duration::from_millis(100));
        let first = Instant::now();

        // The next one waits for the gap, whatever else calls for an update meanwhile.
        assert!(engine.focus_changed(Some("notes.exe".into())));
        std::thread::sleep(Duration::from_millis(50));
        engine.devices_changed(&status);
        engine.set_profiles(profiles, Vec::new());
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(selected(), [[0, 2]], "a status change sent the switch before the gap");
        wait_until(|| selected().len() >= 2);
        assert_eq!(selected(), [[0, 2], [0, 1]]);
        assert!(first.elapsed() >= gap - Duration::from_millis(100));
    }

    /// The gap and the pause are for a mouse behind a receiver: with its cable it is switched at once, and a
    /// failed switch does not stop the next one.
    #[test]
    fn a_wired_mouse_has_no_gap_and_no_pause() {
        let (task, sim) = sim_mouse(&[true, true, true, false, false]);
        let manager = Manager::with_mouse_for_test(task);
        let status = manager.status();
        let profiles = AppProfiles {
            enabled: true,
            rules: vec![
                AppRule { app: "game.exe".into(), lighting: None, mouse_profile: Some(2), ..Default::default() },
                AppRule { app: "editor.exe".into(), lighting: None, mouse_profile: Some(3), ..Default::default() },
            ],
            ..Default::default()
        };
        let engine = AppProfileEngine::with_timing(
            manager,
            profiles,
            Vec::new(),
            Duration::ZERO,
            Duration::from_secs(60),
            Duration::from_secs(60),
        );
        engine.devices_changed(&status);
        assert!(engine.focus_changed(Some("game.exe".into())));
        assert!(engine.focus_changed(Some("editor.exe".into())));
        assert_eq!(sim.lock().unwrap().selected, [[0, 2], [0, 3]]);

        sim.lock().unwrap().silent = true;
        assert!(engine.focus_changed(Some("game.exe".into())));
        sim.lock().unwrap().silent = false;
        assert!(engine.state.lock().unwrap().mouse_paused_until.is_none());
        assert!(engine.focus_changed(Some("notes.exe".into())));
        assert!(engine.focus_changed(Some("game.exe".into())));
        assert_eq!(sim.lock().unwrap().selected.last(), Some(&[0, 2]));
    }

    /// The keyboard lighting is not held back by the mouse's gap: a focus change is applied once it settles,
    /// and only the mouse's part waits.
    #[test]
    fn the_mouse_gap_does_not_hold_back_the_keyboard_lighting() {
        let (task, sim) = sim_mouse_on_receiver(&[true, true, true, false, false]);
        let manager = Manager::with_mouse_for_test(task);
        let status = manager.status();
        let profiles = AppProfiles {
            enabled: true,
            rules: vec![AppRule {
                app: "game.exe".into(),
                lighting: None,
                mouse_profile: Some(2),
                ..Default::default()
            }],
            ..Default::default()
        };
        let gap = Duration::from_secs(30);
        let debounce = Duration::from_millis(20);
        let engine = AppProfileEngine::with_timing(manager, profiles, Vec::new(), debounce, gap, MOUSE_PAUSE);
        engine.devices_changed(&status);
        let asked = engine.state.lock().unwrap().mouse_asked.unwrap();

        let changed = Instant::now();
        assert!(engine.focus_changed(Some("game.exe".into())));
        let due = engine.debouncer.pending.lock().unwrap().deadline.unwrap();
        assert!(due <= changed + debounce + Duration::from_millis(50), "the whole update waited for the mouse");

        // The update ran (the lighting with it); the mouse's switch is put off to the end of the gap.
        wait_until(|| engine.debouncer.pending.lock().unwrap().deadline.is_some_and(|at| at > due));
        assert_eq!(engine.debouncer.pending.lock().unwrap().deadline, Some(asked + gap));
        assert!(sim.lock().unwrap().selected.is_empty());
    }

    #[test]
    fn coalesces_transient_focus_flips_before_switching_the_mouse() {
        let (task, sim) = sim_mouse(&[true, true, true, false, false]);
        let manager = Manager::with_mouse_for_test(task);
        let status = manager.status();
        let profiles = AppProfiles {
            enabled: true,
            rules: vec![AppRule {
                app: "game.exe".into(),
                lighting: None,
                mouse_profile: Some(2),
                ..Default::default()
            }],
            ..Default::default()
        };
        let engine = AppProfileEngine::with_debounce(manager, profiles, Vec::new(), Duration::from_millis(80));
        engine.devices_changed(&status);

        // Settle onto game.exe -> profile 2.
        assert!(engine.focus_changed(Some("game.exe".into())));
        for _ in 0..40 {
            if !sim.lock().unwrap().selected.is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        assert_eq!(sim.lock().unwrap().selected, [[0, 2]]);

        // Transient focus flip away (`None`) and back within debounce writes nothing.
        assert!(engine.focus_changed(None));
        assert!(engine.focus_changed(Some("game.exe".into())));
        std::thread::sleep(Duration::from_millis(130));
        assert_eq!(sim.lock().unwrap().selected, [[0, 2]]);
    }

    #[test]
    fn the_folder_of_a_game_and_the_profile_everywhere_else() {
        let game = |app: &str, folder: Option<&str>, n| AppRule {
            app: app.into(),
            mouse_profile: Some(n),
            folder: folder.map(Into::into),
            ..Default::default()
        };
        let profiles = AppProfiles {
            enabled: true,
            rules: vec![game("ph-launcher.exe", Some(r"C:\Games\PH"), 2), game("ph-tool.exe", None, 3)],
            other_mouse_profile: Some(1),
            ..Default::default()
        };
        let engine = AppProfileEngine::new(Manager::with_mouse_for_test(sim_mouse(&[true; 5]).0), profiles, Vec::new());
        let target = |focus: Focus| {
            engine.state.lock().unwrap().focused = Some(focus);
            engine.targets().1
        };
        // Any program of the game's folder, but a rule of its own comes first.
        assert_eq!(target(Focus::at(r"\\?\c:\games\ph\bin\ph-game.exe")), Some(2));
        assert_eq!(target(Focus::at(r"C:\Games\PH\ph-tool.exe")), Some(3));
        assert_eq!(target(Focus::at(r"C:\Games\PH 2\ph-other.exe")), Some(1));
        assert_eq!(target("ph-unknown.exe".to_string().into()), Some(1));
        engine.state.lock().unwrap().profiles.enabled = false;
        assert_eq!(engine.targets().1, None);
    }

    /// Two games may start a program of the same name: the folder it is in tells them apart.
    #[test]
    fn programs_that_share_a_name_switch_by_their_folder() {
        let (task, sim) = sim_mouse(&[true, true, true, true, false]);
        let manager = Manager::with_mouse_for_test(task);
        let status = manager.status();
        let game = |app: &str, folder: Option<&str>, n| AppRule {
            app: app.into(),
            mouse_profile: Some(n),
            folder: folder.map(Into::into),
            ..Default::default()
        };
        let profiles = AppProfiles {
            enabled: true,
            rules: vec![game("a.exe", Some(r"C:\Games\A"), 2), game("b.exe", Some(r"C:\Games\B"), 3)],
            other_mouse_profile: Some(1),
            ..Default::default()
        };
        let engine = AppProfileEngine::with_debounce(manager, profiles.clone(), Vec::new(), Duration::ZERO);
        engine.devices_changed(&status);
        let selected = || sim.lock().unwrap().selected.clone();
        let (a, b) = (Focus::at(r"C:\Games\A\launcher.exe"), Focus::at(r"C:\Games\B\Launcher.exe"));
        // Where it was last seen is for its icon only: a program without a path matches no folder.
        crate::app_icons::installed_at("launcher.exe", std::path::Path::new(r"C:\Games\B\launcher.exe"));

        assert!(engine.focus_moved(Some(a.clone())));
        assert!(engine.focus_moved(Some(b.clone())));
        assert_eq!(engine.focused().as_deref(), Some("launcher.exe"));
        assert!(!engine.focus_moved(Some(Focus::at(r"\\?\c:\games\b\launcher.exe"))));
        assert_eq!(selected(), [[0, 2], [0, 3]]);
        assert!(engine.focus_changed(Some("launcher.exe".into())));
        assert_eq!(selected(), [[0, 2], [0, 3], [0, 1]]);

        // A rule with its very name comes first, wherever it is.
        let mut named = profiles;
        named.rules.push(game("launcher.exe", None, 4));
        engine.set_profiles(named.clone(), Vec::new());
        for focus in [&a, &b] {
            assert!(engine.focus_moved(Some(focus.clone())));
        }
        assert_eq!(selected(), [[0, 2], [0, 3], [0, 1], [0, 4]]);

        // A pinned profile stays on.
        engine.set_profiles(AppProfiles { pinned: Some("a.exe".into()), ..named }, Vec::new());
        for focus in [&a, &b] {
            assert!(engine.focus_moved(Some(focus.clone())));
        }
        assert_eq!(selected(), [[0, 2], [0, 3], [0, 1], [0, 4], [0, 2]]);
    }

    #[test]
    fn a_pinned_profile_stays_on_and_only_a_rule_that_worked_is_noted() {
        let (task, sim) = sim_mouse(&[true, true, true, false, false]);
        let manager = Manager::with_mouse_for_test(task);
        let status = manager.status();
        let rule = |app: &str, n| AppRule { app: app.into(), mouse_profile: Some(n), ..Default::default() };
        let rules = vec![rule("Game.exe", 2), rule("other.exe", 3)];
        let pinned = AppProfiles { rules, pinned: Some("game.exe".into()), ..Default::default() };
        let engine = AppProfileEngine::with_debounce(manager, pinned.clone(), Vec::new(), Duration::ZERO);
        engine.devices_changed(&status);
        engine.focus_changed(Some("other.exe".into()));
        engine.set_profiles(AppProfiles { enabled: true, ..pinned.clone() }, Vec::new());
        assert_eq!(sim.lock().unwrap().selected, [[0, 2]]);
        assert!(engine.activated().is_empty());
        // Let go: the app in focus decides again, then the profile it had at first.
        engine.set_profiles(AppProfiles { enabled: true, pinned: None, ..pinned.clone() }, Vec::new());
        assert_eq!(engine.activated().keys().collect::<Vec<_>>(), ["other.exe"]);
        // Pinned to an app that has no rule any more: nothing to keep.
        engine.set_profiles(AppProfiles { pinned: Some("gone.exe".into()), ..pinned.clone() }, Vec::new());
        assert_eq!(sim.lock().unwrap().selected, [[0, 2], [0, 3], [0, 1]]);
        // The desktop's stays on too, whatever app comes to the front.
        let desktop = AppProfiles { enabled: true, pinned: None, pinned_slot: Some(1), ..pinned };
        engine.set_profiles(desktop, Vec::new());
        engine.focus_changed(Some("game.exe".into()));
        assert_eq!(sim.lock().unwrap().selected, [[0, 2], [0, 3], [0, 1]]);
    }

    #[test]
    fn the_profile_for_everywhere_else_reaches_the_mouse() {
        let (task, sim) = sim_mouse(&[true, true, true, false, false]);
        let manager = Manager::with_mouse_for_test(task);
        let status = manager.status();
        let game = AppRule { app: "game.exe".into(), mouse_profile: Some(2), ..Default::default() };
        let profiles =
            AppProfiles { enabled: true, rules: vec![game], other_mouse_profile: Some(3), ..Default::default() };
        let engine = AppProfileEngine::with_debounce(manager, profiles.clone(), Vec::new(), Duration::ZERO);
        engine.devices_changed(&status);
        for app in ["game.exe", "notes.exe", "mail.exe", "game.exe"] {
            engine.focus_changed(Some(app.into()));
        }
        // Then switched off: back to the profile it had at first.
        engine.set_profiles(AppProfiles { enabled: false, ..profiles }, Vec::new());
        assert_eq!(sim.lock().unwrap().selected, [[0, 3], [0, 2], [0, 3], [0, 2], [0, 1]]);
    }

    fn two_rules() -> AppProfiles {
        AppProfiles {
            enabled: true,
            rules: vec![
                AppRule { app: "a.exe".into(), lighting: None, mouse_profile: Some(2), ..Default::default() },
                AppRule { app: "b.exe".into(), lighting: None, mouse_profile: Some(3), ..Default::default() },
            ],
            ..Default::default()
        }
    }

    /// Issue #124: a run of focus changes, however fast, ends on the profile of the last window, a flip that
    /// settles back where it started sends nothing, and a window that goes away gives the mouse its own profile back.
    #[test]
    fn rapid_focus_changes_end_on_the_profile_of_the_last_window() {
        let (task, sim) = sim_mouse(&[true, true, true, true, false]);
        let manager = Manager::with_mouse_for_test(task);
        let status = manager.status();
        let engine = AppProfileEngine::with_debounce(manager, two_rules(), Vec::new(), Duration::from_millis(100));
        engine.devices_changed(&status);
        let selected = || sim.lock().unwrap().selected.clone();
        let settle = || std::thread::sleep(Duration::from_millis(300));

        // A, B, A: the mouse is asked for profile 2 once, and never for 3.
        for app in ["a.exe", "b.exe", "a.exe"] {
            assert!(engine.focus_changed(Some(app.into())));
        }
        wait_until(|| !selected().is_empty());
        settle();
        assert_eq!(selected(), [[0, 2]]);

        // A, B, no window, B: ends on B's profile, with one switch.
        for app in [Some("b.exe"), None, Some("b.exe")] {
            assert!(engine.focus_changed(app.map(String::from)));
        }
        wait_until(|| selected().len() >= 2);
        settle();
        assert_eq!(selected(), [[0, 2], [0, 3]]);

        // B goes away for good: the profile in use before the first rule comes back.
        assert!(engine.focus_changed(None));
        wait_until(|| selected().len() >= 3);
        settle();
        assert_eq!(selected(), [[0, 2], [0, 3], [0, 1]]);
    }

    /// The mouse goes away while the app in focus changes and comes back: it gets the profile of the app in focus
    /// then, whichever profile it comes back on.
    #[test]
    fn a_mouse_unplugged_during_a_focus_change_gets_the_profile_of_the_last_window() {
        for comes_back_on in [[0u8, 2u8], [0, 1]] {
            let (task, sim) = sim_mouse(&[true, true, true, true, false]);
            let manager = Manager::with_mouse_for_test(task);
            let status = manager.status();
            let engine = AppProfileEngine::with_debounce(manager, two_rules(), Vec::new(), Duration::ZERO);
            engine.devices_changed(&status);
            assert!(engine.focus_changed(Some("a.exe".into())));
            assert_eq!(sim.lock().unwrap().selected, [[0, 2]]);

            let mut gone = status.clone();
            gone.mouse = None;
            engine.devices_changed(&gone);
            assert!(engine.focus_changed(Some("b.exe".into())), "nothing can be sent to a mouse that is not there");
            assert_eq!(sim.lock().unwrap().selected, [[0, 2]]);

            sim.lock().unwrap().active = comes_back_on;
            engine.devices_changed(&status);
            assert_eq!(sim.lock().unwrap().selected, [[0, 2], [0, 3]], "back on {comes_back_on:?}");
        }
    }

    /// The manager reports a change of any device, and each one used to apply the app in focus at once, whatever
    /// the debounce: an Alt-Tab through other windows then reached the mouse as the switches the debounce is there
    /// to skip (issue #124).
    #[test]
    fn a_status_change_does_not_apply_the_focus_before_it_settles() {
        let (task, sim) = sim_mouse(&[true, true, true, true, false]);
        let manager = Manager::with_mouse_for_test(task);
        let status = manager.status();
        let debounce = Duration::from_millis(300);
        let engine = AppProfileEngine::with_debounce(manager, two_rules(), Vec::new(), debounce);
        engine.devices_changed(&status);
        let selected = || sim.lock().unwrap().selected.clone();

        let changed = Instant::now();
        assert!(engine.focus_changed(Some("a.exe".into())));
        // Another device reports something.
        engine.devices_changed(&status);
        assert!(selected().is_empty(), "the focus was applied before it settled");
        wait_until(|| !selected().is_empty());
        assert!(changed.elapsed() >= debounce - Duration::from_millis(50), "applied after {:?}", changed.elapsed());
        assert_eq!(selected(), [[0, 2]]);

        // The flip through another window, with a status change in the middle: nothing is sent.
        assert!(engine.focus_changed(None));
        engine.devices_changed(&status);
        assert!(engine.focus_changed(Some("a.exe".into())));
        std::thread::sleep(debounce + Duration::from_millis(200));
        assert_eq!(selected(), [[0, 2]], "the flip reached the mouse");
    }

    #[test]
    fn rechecks_the_active_rule_when_the_same_mouse_moves_to_its_receiver() {
        let (mut task, sim) = sim_mouse_on_receiver(&[true, true, true, true, false]);
        task.info.product_id = crate::hidpp::models::G502_X_WIRELESS;
        let manager = Manager::with_mouse_for_test(task);
        let receiver = manager.status();
        let mut cable = receiver.clone();
        cable.mouse.as_mut().unwrap().receiver = false;
        let engine = AppProfileEngine::with_timing(
            manager,
            two_rules(),
            Vec::new(),
            Duration::ZERO,
            Duration::ZERO,
            MOUSE_PAUSE,
        );
        engine.devices_changed(&cable);
        assert!(engine.focus_changed(Some("a.exe".into())));

        // The same scan loses the cable and finds the mouse on its receiver, now on profile 3.
        sim.lock().unwrap().active = [0, 3];
        engine.devices_changed(&receiver);
        assert!(engine.focus_changed(None));
        assert_eq!(sim.lock().unwrap().selected, [[0, 2], [0, 2], [0, 1]]);
    }

    /// The mouse sleeps (or drops off its receiver) while an app with a rule has the focus, and wakes on the profile
    /// the rule gave it: when the app loses the focus it still goes back to the profile it was on before the rule.
    #[test]
    fn a_mouse_that_comes_back_still_goes_back_to_its_own_profile() {
        let (task, sim) = sim_mouse_on_receiver(&[true, true, true, true, false]);
        let manager = Manager::with_mouse_for_test(task);
        let status = manager.status();
        let engine = AppProfileEngine::with_timing(
            manager,
            two_rules(),
            Vec::new(),
            Duration::ZERO,
            Duration::ZERO,
            MOUSE_PAUSE,
        );
        engine.devices_changed(&status);
        assert!(engine.focus_changed(Some("a.exe".into())));
        assert_eq!(sim.lock().unwrap().selected, [[0, 2]]);

        let mut gone = status.clone();
        gone.mouse = None;
        engine.devices_changed(&gone);
        engine.devices_changed(&status);
        assert!(engine.focus_changed(None));
        assert_eq!(
            sim.lock().unwrap().selected,
            [[0, 2], [0, 1]],
            "left on the profile of the app that lost the focus"
        );

        // Another mouse that takes its place has nothing to go back to: it is left on the profile it came with.
        assert!(engine.focus_changed(Some("a.exe".into())));
        assert_eq!(sim.lock().unwrap().selected, [[0, 2], [0, 1], [0, 2]]);
        engine.devices_changed(&gone);
        assert!(engine.focus_changed(None));
        let mut other = status.clone();
        other.mouse.as_mut().unwrap().product_id += 1;
        engine.devices_changed(&other);
        assert_eq!(sim.lock().unwrap().selected, [[0, 2], [0, 1], [0, 2]], "another mouse was switched");
        assert!(engine.state.lock().unwrap().mouse_before.is_none());
    }

    /// A switch whose answer is lost may have got there: the profile the mouse was on before it is still the one to
    /// go back to once the mouse answers again.
    #[test]
    fn a_switch_that_got_lost_halfway_is_still_taken_back() {
        let (task, sim) = sim_mouse_on_receiver(&[true, true, true, true, false]);
        let manager = Manager::with_mouse_for_test(task);
        let status = manager.status();
        let engine = AppProfileEngine::with_timing(
            manager,
            two_rules(),
            Vec::new(),
            Duration::from_millis(10),
            Duration::ZERO,
            Duration::from_millis(150),
        );
        engine.devices_changed(&status);
        sim.lock().unwrap().lose_select_reply = true;
        assert!(engine.focus_changed(Some("a.exe".into())));
        wait_until(|| engine.state.lock().unwrap().mouse_paused_until.is_some());
        assert!(engine.state.lock().unwrap().mouse_paused_until.is_some(), "the lost answer was not noticed");
        assert_eq!(sim.lock().unwrap().selected, [[0, 2]], "the switch got there");

        // The mouse answers again, and the app that had the focus is gone.
        sim.lock().unwrap().silent = false;
        assert!(engine.focus_changed(None));
        wait_until(|| sim.lock().unwrap().selected.len() >= 2);
        assert_eq!(sim.lock().unwrap().selected, [[0, 2], [0, 1]], "left on the profile of a window that is gone");
    }

    /// Read-only mode on: nothing is sent, and the rule of the app in focus waits. When it goes off, the rule is
    /// applied without waiting for the next change of focus.
    #[test]
    fn the_rule_of_the_app_in_focus_is_applied_when_read_only_mode_goes_off() {
        let (task, sim) = sim_mouse(&[true, true, true, true, false]);
        let manager = Manager::with_mouse_for_test(task);
        let status = manager.status();
        let engine = AppProfileEngine::with_debounce(manager, two_rules(), Vec::new(), Duration::ZERO);
        let read_only = crate::writes::test::read_only_mode();
        engine.devices_changed(&status);
        assert!(engine.focus_changed(Some("a.exe".into())));
        assert!(sim.lock().unwrap().selected.is_empty(), "sent in read-only mode");

        drop(read_only);
        engine.read_only_off();
        assert_eq!(sim.lock().unwrap().selected, [[0, 2]], "the rule did not apply when read-only mode went off");
    }

    #[test]
    fn dropping_engine_stops_debouncer_without_leaking_strong_ref() {
        let (task, _sim) = sim_mouse(&[true, true, false, false, false]);
        let manager = Manager::with_mouse_for_test(task);
        let engine =
            AppProfileEngine::with_debounce(manager, AppProfiles::default(), Vec::new(), Duration::from_millis(80));
        let debouncer = Arc::clone(&engine.debouncer);
        let weak = Arc::downgrade(&engine);
        assert!(engine.focus_changed(Some("game.exe".into())));
        drop(engine);
        assert_eq!(weak.strong_count(), 0);
        assert!(debouncer.pending.lock().unwrap().stopped);
    }

    /// A request to the mouse that did not respond in time and still runs on it.
    fn leave_mouse_in_doubt(manager: &Manager) -> std::sync::mpsc::Sender<()> {
        let mouse = manager.mouse().unwrap();
        let (started_tx, started) = std::sync::mpsc::channel();
        let (release, release_rx) = std::sync::mpsc::channel::<()>();
        let left = mouse.call_within(Duration::from_millis(300), move |_| {
            let _ = started_tx.send(());
            let _ = release_rx.recv();
            Ok(())
        });
        started.recv_timeout(Duration::from_secs(3)).unwrap();
        assert!(matches!(left, Err(Error::Unconfirmed)), "{left:?}");
        assert!(mouse.in_doubt());
        release
    }

    /// With its cable: a switch refused because an earlier request to the mouse is still in doubt is sent once that
    /// request ends, not lost until the next change of focus, and nothing is sent meanwhile.
    #[test]
    fn a_switch_refused_while_a_request_is_in_doubt_is_sent_once_it_ends() {
        let (task, sim) = sim_mouse(&[true, true, true, false, false]);
        let manager = Manager::with_mouse_for_test(task);
        let status = manager.status();
        let profiles = AppProfiles {
            enabled: true,
            rules: vec![AppRule {
                app: "game.exe".into(),
                lighting: None,
                mouse_profile: Some(2),
                ..Default::default()
            }],
            ..Default::default()
        };
        let engine = AppProfileEngine::with_timing(
            manager.clone(),
            profiles,
            Vec::new(),
            Duration::from_millis(10),
            Duration::ZERO,
            Duration::from_secs(60),
        );
        engine.devices_changed(&status);
        let release = leave_mouse_in_doubt(&manager);
        let requests = sim.lock().unwrap().requests;
        assert!(engine.focus_changed(Some("game.exe".into())));
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(sim.lock().unwrap().requests, requests, "nothing is sent while the mouse is in doubt");
        release.send(()).unwrap();
        wait_until(|| !sim.lock().unwrap().selected.is_empty());
        assert_eq!(sim.lock().unwrap().selected, [[0, 2]], "the switch of the app in focus was lost");
    }

    /// Behind a receiver: a mouse with a request in doubt is left alone as one that did not answer (issue #124).
    #[test]
    fn a_mouse_on_a_receiver_with_a_request_in_doubt_is_left_alone() {
        let (task, sim) = sim_mouse_on_receiver(&[true, true, true, false, false]);
        let manager = Manager::with_mouse_for_test(task);
        let status = manager.status();
        let profiles = AppProfiles {
            enabled: true,
            rules: vec![AppRule {
                app: "game.exe".into(),
                lighting: None,
                mouse_profile: Some(2),
                ..Default::default()
            }],
            ..Default::default()
        };
        let engine = AppProfileEngine::with_timing(
            manager.clone(),
            profiles,
            Vec::new(),
            Duration::ZERO,
            Duration::ZERO,
            Duration::from_secs(60),
        );
        engine.devices_changed(&status);
        let release = leave_mouse_in_doubt(&manager);
        let requests = sim.lock().unwrap().requests;
        assert!(engine.focus_changed(Some("game.exe".into())));
        assert!(engine.state.lock().unwrap().mouse_paused_until.is_some(), "not paused: it would be asked again");
        release.send(()).unwrap();
        assert!(manager.mouse().unwrap().settle(Duration::from_secs(3)));
        for app in ["notes.exe", "game.exe"] {
            assert!(engine.focus_changed(Some(app.into())));
        }
        assert_eq!(sim.lock().unwrap().requests, requests, "asked again during the pause");
    }
}
