//! App profiles: while an app is in focus, the keyboard shows one of the saved lightings and the
//! mouse switches to one of its onboard profiles. When no rule matches, both go back to how they were.
//!
//! Only the active profile changes on the mouse: its memory is never written. Key mappings are not
//! part of app profiles, because changing them writes the keyboard's memory.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use crate::config::{AppProfiles, LightingPreset};
use crate::error::{Error, Result};
use crate::focus;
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
/// When the app of a rule leaves the focus, a mouse behind a receiver goes back to its profile only once no rule's
/// app has been in focus for this long, counted from the change of focus: a glance at another window and back
/// sends it nothing. Issue #124: 30 s (test build v3) made every Alt-Tab out of the game slow for its tester. In
/// that tester's logs (December 7 to 15) the four times the mouse stopped answering right after a switch, the
/// switch before it was 30 to 115 s earlier, and none of the 157 switches made less than 5 s after another one was
/// followed by a drop: a short wait does not pile up the switches the mouse dropped after, and a long one only
/// delays the profile. Of that tester's 476 trips away from the game, 53 were shorter than 3 s.
const MOUSE_RETURN_DELAY: Duration = Duration::from_secs(3);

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
    focused: Option<String>,
    recent: Vec<String>,
    /// Preset shown on the keyboard right now (`None`: the normal lighting).
    lighting: Option<String>,
    /// Profile a rule activated on the mouse.
    mouse: Option<u8>,
    /// The profile to go back to when no rule asks for one, and for which mouse (product id): the one the mouse was
    /// on when a rule's app came into focus, unless a rule had put it there or it was already the rule's profile. It
    /// outlives the switch back and the mouse dropping off its receiver: in issue #124 the mouse came back from a
    /// drop on the game's profile, App profiles took that for the profile to go back to, and the mouse stayed on the
    /// game's profile until PeriHub was restarted.
    mouse_home: Option<(u16, u8)>,
    /// The profile a rule put the mouse on (switched to, or found already active), until it goes back.
    mouse_rule_set: Option<u8>,
    keyboard_connected: bool,
    mouse_connected: bool,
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
    /// Since when no rule asks for a mouse profile while one is in use (see [`MOUSE_RETURN_DELAY`]): the change of
    /// focus that left the rule's app, and whether the wait has had its line in the log.
    mouse_leaving: Option<(Instant, bool)>,
    /// The profile App profiles last left the mouse on (switched to, or found active), to notice a mouse that
    /// changed profile without them: its own button, or a restart (issue #124).
    mouse_left_on: Option<u8>,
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
    /// [`MOUSE_RETURN_DELAY`], none in most tests.
    mouse_return: Duration,
}

impl Drop for AppProfileEngine {
    fn drop(&mut self) {
        self.debouncer.pending.lock().unwrap().stopped = true;
        self.debouncer.wake.notify_all();
    }
}

impl AppProfileEngine {
    pub fn new(manager: Manager, profiles: AppProfiles, presets: Vec<LightingPreset>) -> Arc<Self> {
        Self::with_timing(manager, profiles, presets, FOCUS_DEBOUNCE, MOUSE_SWITCH_GAP, MOUSE_PAUSE, MOUSE_RETURN_DELAY)
    }

    #[cfg(test)]
    fn with_debounce(
        manager: Manager,
        profiles: AppProfiles,
        presets: Vec<LightingPreset>,
        debounce_delay: Duration,
    ) -> Arc<Self> {
        Self::with_timing(manager, profiles, presets, debounce_delay, MOUSE_SWITCH_GAP, MOUSE_PAUSE, Duration::ZERO)
    }

    fn with_timing(
        manager: Manager,
        profiles: AppProfiles,
        presets: Vec<LightingPreset>,
        debounce_delay: Duration,
        mouse_gap: Duration,
        mouse_pause: Duration,
        mouse_return: Duration,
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
            mouse_return,
        })
    }

    /// Starts following the focused app (once). `notify` is called on every change, for the interface.
    pub fn watch_focus(self: &Arc<Self>, notify: impl Fn(Option<&str>) + Send + 'static) {
        if self.watching.swap(true, Ordering::SeqCst) {
            return;
        }
        self.ensure_debouncer();
        let engine = self.clone();
        let started = focus::watch(move |app| {
            if engine.focus_changed(app) {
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

    /// Returns `true` if the focused app changed.
    fn focus_changed(self: &Arc<Self>, app: Option<String>) -> bool {
        {
            let mut state = self.state.lock().unwrap();
            if state.focused == app {
                return false;
            }
            let now = Instant::now();
            state.focus_seen = Some(now);
            let rule_profile = |app: Option<&str>| {
                app.filter(|_| state.profiles.enabled).and_then(|app| {
                    state.profiles.rules.iter().find(|r| r.app.trim().eq_ignore_ascii_case(app))?.mouse_profile
                })
            };
            let wanted = rule_profile(app.as_deref());
            // The wait before going back starts when the rule's app leaves the focus, not when the focus has settled
            // (see [`MOUSE_RETURN_DELAY`]); a rule's app coming back cancels it.
            if wanted.is_some() {
                state.mouse_leaving = None;
            } else if rule_profile(state.focused.as_deref()).is_some() && state.mouse_leaving.is_none() {
                state.mouse_leaving = Some((now, false));
            }
            // A line for each change while a mouse may be switched, so that a mouse dropping off its receiver can
            // be lined up with the changes of focus (issue #124). Never the app: only what its rule asks for.
            if state.profiles.enabled && state.mouse_connected {
                match wanted {
                    Some(number) => {
                        log::info!("app profiles: the app in focus changed; its rule asks for mouse profile {number}")
                    }
                    None => log::info!("app profiles: the app in focus changed; no rule asks for a mouse profile"),
                }
            }
            if let Some(app) = &app {
                state.recent.retain(|a| a != app);
                state.recent.insert(0, app.clone());
                state.recent.truncate(RECENT_APPS);
            }
            if let Ok(mut focused) = FOCUSED_APP.lock() {
                focused.clone_from(&app);
            }
            state.focused = app;
        }
        self.schedule_update();
        true
    }

    pub fn focused(&self) -> Option<String> {
        self.state.lock().unwrap().focused.clone()
    }

    pub fn recent_apps(&self) -> Vec<String> {
        self.state.lock().unwrap().recent.clone()
    }

    /// The normal lighting was just applied from the interface.
    pub fn lighting_reset(&self) {
        self.state.lock().unwrap().lighting = None;
    }

    /// A device that connects starts from its own settings, so the matching rule is applied again.
    pub fn devices_changed(&self, status: &DeviceStatus) {
        self.debouncer.pending.lock().unwrap().deadline = None;
        {
            let mut state = self.state.lock().unwrap();
            if state.keyboard_connected != status.keyboard.is_some() {
                state.keyboard_connected = status.keyboard.is_some();
                state.lighting = None;
            }
            if state.mouse_connected != status.mouse.is_some() {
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
                state.mouse_rule_set = None;
                state.mouse_leaving = None;
                state.mouse_left_on = None;
                // The profile to go back to is kept for the same mouse coming back (see [`State::mouse_home`]).
                if let (Some((id, _)), Some(mouse)) = (state.mouse_home, &status.mouse)
                    && id != mouse.product_id
                {
                    state.mouse_home = None;
                }
                if let Some(mouse) = &status.mouse {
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
        }
        self.update();
    }

    fn update(&self) {
        // Read-only mode: nothing is sent; the rule is applied at the next change after it is off.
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
    }

    /// What the matching rule asks for: a preset name and a mouse profile.
    fn targets(&self) -> (Option<String>, Option<u8>) {
        let state = self.state.lock().unwrap();
        let rule = state
            .focused
            .as_deref()
            .filter(|_| state.profiles.enabled)
            .and_then(|app| state.profiles.rules.iter().find(|r| r.app.trim().eq_ignore_ascii_case(app)));
        let lighting =
            rule.and_then(|r| r.lighting.clone()).filter(|name| state.presets.iter().any(|p| &p.name == name));
        (lighting, rule.and_then(|r| r.mouse_profile))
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
        self.manager.keyboard()?.call(move |k| k.set_lighting(lighting))?;
        self.state.lock().unwrap().lighting = target;
        Ok(())
    }

    fn apply_mouse(&self, target: Option<u8>) -> Result<()> {
        let (home, rule_set, asked, paused, focus_seen, left_on) = {
            let mut state = self.state.lock().unwrap();
            if target.is_some() {
                state.mouse_leaving = None;
            }
            if state.mouse == target || !state.mouse_connected {
                return Ok(());
            }
            (
                state.mouse_home,
                state.mouse_rule_set,
                state.mouse_asked,
                state.mouse_paused_until,
                state.focus_seen,
                state.mouse_left_on,
            )
        };
        // Untested models are read-only, and so is a Bluetooth connection PeriHub does not change: their profile is
        // left alone. A tested memory over Bluetooth is `verified` only where PeriHub changes it (issue #43).
        let Some(info) = self.manager.status().mouse.filter(|m| m.verified) else {
            return Ok(());
        };
        // Behind a receiver, switches keep their distance and a mouse that did not answer is left alone for a
        // while (issue #124). With its cable, it is switched at once.
        let over_receiver = info.receiver;
        // Leaving a rule's app: over the radio the mouse stays on the rule's profile for a while, so that a quick
        // visit to another window and back sends it nothing (see [`MOUSE_RETURN_DELAY`]).
        if over_receiver && target.is_none() && !self.mouse_return.is_zero() {
            let now = Instant::now();
            let mut state = self.state.lock().unwrap();
            if state.profiles.enabled {
                let leaving = state.mouse_leaving.get_or_insert((now, false));
                let ready = leaving.0 + self.mouse_return;
                if now < ready {
                    if !leaving.1 {
                        leaving.1 = true;
                        log::info!(
                            "app profiles: the mouse goes back to its profile in {} ms if no rule's app comes back \
                             in focus",
                            ready.saturating_duration_since(now).as_millis()
                        );
                    }
                    drop(state);
                    self.update_at(ready);
                    return Ok(());
                }
            }
        }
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
        // It gives the profile to go back to later, the switch it sent (from, to), if any, and the profile a rule put
        // the mouse on.
        let home = home.filter(|&(id, _)| id == info.product_id).map(|(_, profile)| profile);
        let result = mouse.call(move |m| {
            if over_receiver {
                m.trace_requests_for(MOUSE_TRACE);
            }
            let active = m.active_profile()?;
            if let Some(left) = left_on.filter(|&left| left != active) {
                log::info!(
                    "app profiles: the mouse is on profile {active}, not on profile {left} where App profiles left \
                     it: it changed profile without them (its own button, or a restart)"
                );
            }
            // A rule's app comes into focus: the profile the mouse is on is the one to go back to later, unless a rule
            // put it there (from one rule's app to another's) or it is already the rule's profile (the mouse may come
            // back on it after a drop, issue #124): then the one known before is kept.
            let home = match target {
                Some(number) if number != active && rule_set != Some(active) => Some(active),
                // With none known yet (PeriHub just started, or another mouse), the one in use, as before.
                Some(_) => home.or(Some(active)),
                None => home,
            };
            // Back to that profile, if it is still enabled.
            let go_back = |m: &mut crate::mouse::MouseTask| -> Result<Option<(u8, u8)>> {
                if let Some(prev) = home.filter(|&prev| prev != active) {
                    if m.switch_profile_if_enabled(prev)? {
                        return Ok(Some((active, prev)));
                    }
                    log::warn!("app profiles: profile {prev} is disabled on the mouse; staying on {active}");
                }
                Ok(None)
            };
            let (switched, rule_set) = match target {
                // Already the active one: nothing to send, not even a reading of the profile list.
                Some(number) if number == active => (None, Some(number)),
                Some(number) => {
                    if m.switch_profile_if_enabled(number)? {
                        (Some((active, number)), Some(number))
                    } else {
                        log::warn!("app profiles: profile {number} is disabled on the mouse; skipping");
                        (go_back(m)?, None)
                    }
                }
                None => (go_back(m)?, None),
            };
            Ok((home, switched, rule_set, active))
        });
        let (home, switched, rule_set, active) = match result {
            Ok(done) => done,
            // The mouse stopped answering in the middle of it: whether the switch got there is not known, and
            // sending it again, or the next one, to a mouse that does not answer is what must not happen. It is
            // left alone for a while; the next switch reads its active profile first.
            Err(error @ (Error::Timeout | Error::Unreachable | Error::Hid(_))) if over_receiver => {
                let until = Instant::now() + self.mouse_pause;
                self.state.lock().unwrap().mouse_paused_until = Some((until, info.product_id));
                log::warn!(
                    "app profiles: the mouse did not answer; no profile switch for {} s",
                    self.mouse_pause.as_secs()
                );
                self.update_at(until);
                return Err(error);
            }
            Err(error) => return Err(error),
        };
        let mut state = self.state.lock().unwrap();
        state.mouse = target;
        let home = home.map(|profile| (info.product_id, profile));
        if home != state.mouse_home
            && let Some((_, profile)) = home
        {
            log::info!("app profiles: the mouse goes back to profile {profile} when no rule asks for one");
        }
        state.mouse_home = home;
        state.mouse_rule_set = rule_set;
        state.mouse_leaving = None;
        state.mouse_left_on = Some(switched.map_or(active, |(_, to)| to));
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
                AppRule { app: "game.exe".into(), lighting: None, mouse_profile: Some(4) },
                AppRule { app: "editor.exe".into(), lighting: None, mouse_profile: Some(2) },
            ],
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
                AppRule { app: "editor.exe".into(), lighting: None, mouse_profile: Some(1) },
                AppRule { app: "game.exe".into(), lighting: None, mouse_profile: Some(2) },
            ],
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
                AppRule { app: "editor.exe".into(), lighting: None, mouse_profile: Some(1) },
                AppRule { app: "game.exe".into(), lighting: None, mouse_profile: Some(3) },
            ],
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
                AppRule { app: "game.exe".into(), lighting: None, mouse_profile: Some(2) },
                AppRule { app: "editor.exe".into(), lighting: None, mouse_profile: Some(3) },
            ],
        };
        let engine = AppProfileEngine::with_timing(
            manager,
            profiles,
            Vec::new(),
            Duration::ZERO,
            Duration::ZERO,
            Duration::from_secs(60),
            Duration::ZERO,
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
                rules: vec![AppRule { app: "game.exe".into(), lighting: None, mouse_profile: Some(3) }],
            };
            let engine = AppProfileEngine::with_timing(
                manager.clone(),
                profiles,
                Vec::new(),
                Duration::ZERO,
                Duration::ZERO,
                Duration::from_secs(60),
                Duration::ZERO,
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
                AppRule { app: "game.exe".into(), lighting: None, mouse_profile: Some(2) },
                AppRule { app: "editor.exe".into(), lighting: None, mouse_profile: Some(3) },
            ],
        };
        let pause = Duration::from_millis(400);
        let engine = AppProfileEngine::with_timing(
            manager,
            profiles,
            Vec::new(),
            Duration::from_millis(10),
            Duration::ZERO,
            pause,
            Duration::ZERO,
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
            rules: vec![AppRule { app: "game.exe".into(), lighting: None, mouse_profile: Some(2) }],
        };
        let gap = Duration::from_millis(600);
        let engine = AppProfileEngine::with_timing(
            manager,
            profiles,
            Vec::new(),
            Duration::from_millis(30),
            gap,
            MOUSE_PAUSE,
            Duration::ZERO,
        );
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
            rules: vec![AppRule { app: "game.exe".into(), lighting: None, mouse_profile: Some(2) }],
        };
        let gap = Duration::from_millis(500);
        let engine = AppProfileEngine::with_timing(
            manager,
            profiles.clone(),
            Vec::new(),
            Duration::from_millis(10),
            gap,
            MOUSE_PAUSE,
            Duration::ZERO,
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
                AppRule { app: "game.exe".into(), lighting: None, mouse_profile: Some(2) },
                AppRule { app: "editor.exe".into(), lighting: None, mouse_profile: Some(3) },
            ],
        };
        let engine = AppProfileEngine::with_timing(
            manager,
            profiles,
            Vec::new(),
            Duration::ZERO,
            Duration::from_secs(60),
            Duration::from_secs(60),
            Duration::ZERO,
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
            rules: vec![AppRule { app: "game.exe".into(), lighting: None, mouse_profile: Some(2) }],
        };
        let gap = Duration::from_secs(30);
        let debounce = Duration::from_millis(20);
        let engine =
            AppProfileEngine::with_timing(manager, profiles, Vec::new(), debounce, gap, MOUSE_PAUSE, Duration::ZERO);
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

    /// Issue #124: leaving a rule's app, a mouse behind a receiver stays on the rule's profile for a while, so that
    /// a quick visit to another window and back sends it nothing at all; once no rule's app has been in focus for
    /// that long it goes back, once.
    #[test]
    fn a_short_trip_away_from_the_game_sends_nothing_to_a_mouse_on_its_receiver() {
        let (task, sim) = sim_mouse_on_receiver(&[true, true, true, false, false]);
        let manager = Manager::with_mouse_for_test(task);
        let status = manager.status();
        let profiles = AppProfiles {
            enabled: true,
            rules: vec![AppRule { app: "game.exe".into(), lighting: None, mouse_profile: Some(3) }],
        };
        let back_after = Duration::from_millis(500);
        let engine = AppProfileEngine::with_timing(
            manager,
            profiles,
            Vec::new(),
            Duration::from_millis(10),
            Duration::ZERO,
            MOUSE_PAUSE,
            back_after,
        );
        engine.devices_changed(&status);
        let selected = || sim.lock().unwrap().selected.clone();

        assert!(engine.focus_changed(Some("game.exe".into())));
        wait_until(|| !selected().is_empty());
        assert_eq!(selected(), [[0, 3]]);

        // Away for less than the delay, through two windows, and back: not a single request.
        let requests = sim.lock().unwrap().requests;
        assert!(engine.focus_changed(Some("chat.exe".into())));
        std::thread::sleep(Duration::from_millis(100));
        assert!(engine.focus_changed(Some("browser.exe".into())));
        std::thread::sleep(Duration::from_millis(100));
        assert!(engine.focus_changed(Some("game.exe".into())));
        std::thread::sleep(back_after + Duration::from_millis(200));
        assert_eq!(sim.lock().unwrap().requests, requests, "a quick trip away asked the mouse something");
        assert_eq!(selected(), [[0, 3]]);

        // Away for longer: back to profile 1 once the delay is over, and only then.
        let left = Instant::now();
        assert!(engine.focus_changed(Some("chat.exe".into())));
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(selected(), [[0, 3]], "back before the delay");
        wait_until(|| selected().len() >= 2);
        assert!(left.elapsed() >= back_after - Duration::from_millis(50), "{:?}", left.elapsed());
        assert_eq!(selected(), [[0, 3], [0, 1]]);
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(selected(), [[0, 3], [0, 1]]);

        // A rule's app is switched to at once, delay or not.
        assert!(engine.focus_changed(Some("game.exe".into())));
        wait_until(|| selected().len() >= 3);
        assert_eq!(selected(), [[0, 3], [0, 1], [0, 3]]);
    }

    /// The delay before going back is for a mouse behind a receiver: with its cable the mouse goes back at once, and
    /// App profiles turned off put it back at once too.
    #[test]
    fn a_wired_mouse_or_app_profiles_turned_off_go_back_at_once() {
        let (task, sim) = sim_mouse(&[true, true, true, false, false]);
        let manager = Manager::with_mouse_for_test(task);
        let status = manager.status();
        let profiles = AppProfiles {
            enabled: true,
            rules: vec![AppRule { app: "game.exe".into(), lighting: None, mouse_profile: Some(3) }],
        };
        let engine = AppProfileEngine::with_timing(
            manager,
            profiles.clone(),
            Vec::new(),
            Duration::ZERO,
            Duration::ZERO,
            MOUSE_PAUSE,
            Duration::from_secs(60),
        );
        engine.devices_changed(&status);
        assert!(engine.focus_changed(Some("game.exe".into())));
        assert!(engine.focus_changed(Some("notes.exe".into())));
        assert_eq!(sim.lock().unwrap().selected, [[0, 3], [0, 1]]);

        let (task, sim) = sim_mouse_on_receiver(&[true, true, true, false, false]);
        let manager = Manager::with_mouse_for_test(task);
        let status = manager.status();
        let engine = AppProfileEngine::with_timing(
            manager,
            profiles.clone(),
            Vec::new(),
            Duration::ZERO,
            Duration::ZERO,
            MOUSE_PAUSE,
            Duration::from_secs(60),
        );
        engine.devices_changed(&status);
        assert!(engine.focus_changed(Some("game.exe".into())));
        assert_eq!(sim.lock().unwrap().selected, [[0, 3]]);
        engine.set_profiles(AppProfiles { enabled: false, ..profiles }, Vec::new());
        assert_eq!(sim.lock().unwrap().selected, [[0, 3], [0, 1]]);
    }

    /// Issue #124: App profiles remember the profile they left the mouse on, so that the log can say when the mouse
    /// is found on another one (its own button, or a restart: the mouse of #124 came back on profile 1).
    #[test]
    fn the_profile_the_mouse_was_left_on_is_remembered() {
        let (task, sim) = sim_mouse_on_receiver(&[true, true, true, false, false]);
        let manager = Manager::with_mouse_for_test(task);
        let status = manager.status();
        let profiles = AppProfiles {
            enabled: true,
            rules: vec![
                AppRule { app: "game.exe".into(), lighting: None, mouse_profile: Some(3) },
                AppRule { app: "editor.exe".into(), lighting: None, mouse_profile: Some(2) },
            ],
        };
        let engine = AppProfileEngine::with_timing(
            manager,
            profiles,
            Vec::new(),
            Duration::ZERO,
            Duration::ZERO,
            MOUSE_PAUSE,
            Duration::ZERO,
        );
        engine.devices_changed(&status);
        let left_on = || engine.state.lock().unwrap().mouse_left_on;
        assert_eq!(left_on(), None);
        assert!(engine.focus_changed(Some("game.exe".into())));
        assert_eq!(left_on(), Some(3));

        // The mouse restarts on profile 1; the next switch starts from there.
        sim.lock().unwrap().active = [0, 1];
        assert!(engine.focus_changed(Some("editor.exe".into())));
        assert_eq!(left_on(), Some(2));
        assert_eq!(sim.lock().unwrap().selected, [[0, 3], [0, 2]]);

        // Gone and back: nothing is assumed about the mouse that comes back.
        let mut gone = status.clone();
        gone.mouse = None;
        engine.devices_changed(&gone);
        assert_eq!(left_on(), None);
    }

    /// Issue #124: the wait before going back starts when the rule's app leaves the focus, not once the focus has
    /// settled, and moving on to a third window does not start it again; the tester of #124 found the wait after
    /// each Alt-Tab too long.
    #[test]
    fn the_wait_before_going_back_counts_from_the_rules_app_leaving_the_focus() {
        let (task, sim) = sim_mouse_on_receiver(&[true, true, true, false, false]);
        let manager = Manager::with_mouse_for_test(task);
        let status = manager.status();
        let profiles = AppProfiles {
            enabled: true,
            rules: vec![AppRule { app: "game.exe".into(), lighting: None, mouse_profile: Some(3) }],
        };
        let debounce = Duration::from_millis(200);
        let back_after = Duration::from_millis(600);
        let engine = AppProfileEngine::with_timing(
            manager,
            profiles,
            Vec::new(),
            debounce,
            Duration::ZERO,
            MOUSE_PAUSE,
            back_after,
        );
        engine.devices_changed(&status);
        let selected = || sim.lock().unwrap().selected.clone();
        assert!(engine.focus_changed(Some("game.exe".into())));
        wait_until(|| !selected().is_empty());
        // Past the second of quiet the mouse gets after a switch over the radio.
        std::thread::sleep(Duration::from_millis(1100));

        let left = Instant::now();
        assert!(engine.focus_changed(Some("chat.exe".into())));
        std::thread::sleep(Duration::from_millis(300));
        assert!(engine.focus_changed(Some("browser.exe".into())));
        wait_until(|| selected().len() >= 2);
        let took = left.elapsed();
        assert_eq!(selected(), [[0, 3], [0, 1]]);
        // From the first change of focus: not from the browser's, nor from the focus settling after it.
        assert!(took >= back_after - Duration::from_millis(50), "back too soon: {took:?}");
        assert!(took < back_after + Duration::from_millis(350), "back too late: {took:?}");
    }

    /// Issue #124: the mouse came back from a drop on the game's profile, App profiles found it there when the game
    /// came into focus and took that profile for the one to go back to, so the mouse never went back again. The
    /// profile known before is kept.
    #[test]
    fn a_mouse_found_on_the_rules_profile_still_goes_back_to_the_profile_before() {
        let (task, sim) = sim_mouse(&[true, true, true, false, false]);
        let manager = Manager::with_mouse_for_test(task);
        let status = manager.status();
        let profiles = AppProfiles {
            enabled: true,
            rules: vec![AppRule { app: "game.exe".into(), lighting: None, mouse_profile: Some(3) }],
        };
        let engine = AppProfileEngine::with_debounce(manager, profiles, Vec::new(), Duration::ZERO);
        engine.devices_changed(&status);
        assert!(engine.focus_changed(Some("game.exe".into())));
        assert!(engine.focus_changed(Some("notes.exe".into())));
        assert_eq!(sim.lock().unwrap().selected, [[0, 3], [0, 1]]);

        // Back from a drop on profile 3: the game comes into focus, nothing to send, and leaving it goes back to 1.
        sim.lock().unwrap().active = [0, 3];
        assert!(engine.focus_changed(Some("game.exe".into())));
        assert_eq!(sim.lock().unwrap().selected, [[0, 3], [0, 1]]);
        assert!(engine.focus_changed(Some("notes.exe".into())));
        assert_eq!(sim.lock().unwrap().selected, [[0, 3], [0, 1], [0, 1]]);
    }

    /// The profile to go back to is the one the mouse was on before the first rule: going from one rule's app to
    /// another's keeps it, and a profile picked with the mouse's own button outside the rules' apps replaces it.
    #[test]
    fn the_profile_to_go_back_to_is_the_last_one_chosen_outside_the_rules() {
        let (task, sim) = sim_mouse(&[true, true, true, false, false]);
        let manager = Manager::with_mouse_for_test(task);
        let status = manager.status();
        let profiles = AppProfiles {
            enabled: true,
            rules: vec![
                AppRule { app: "game.exe".into(), lighting: None, mouse_profile: Some(3) },
                AppRule { app: "editor.exe".into(), lighting: None, mouse_profile: Some(2) },
            ],
        };
        let engine = AppProfileEngine::with_debounce(manager, profiles, Vec::new(), Duration::ZERO);
        engine.devices_changed(&status);
        let selected = || sim.lock().unwrap().selected.clone();
        assert!(engine.focus_changed(Some("game.exe".into())));
        assert!(engine.focus_changed(Some("editor.exe".into())));
        assert!(engine.focus_changed(Some("notes.exe".into())));
        assert_eq!(selected(), [[0, 3], [0, 2], [0, 1]]);

        // The button puts the mouse on profile 2 outside the rules: that is where it goes back to now.
        sim.lock().unwrap().active = [0, 2];
        assert!(engine.focus_changed(Some("game.exe".into())));
        assert!(engine.focus_changed(Some("notes.exe".into())));
        assert_eq!(selected(), [[0, 3], [0, 2], [0, 1], [0, 3], [0, 2]]);
    }

    /// The profile to go back to outlives the mouse going away and coming back on the rule's profile, and is
    /// forgotten when another mouse comes.
    #[test]
    fn the_profile_to_go_back_to_outlives_the_same_mouse_coming_back() {
        let (task, sim) = sim_mouse(&[true, true, true, false, false]);
        let manager = Manager::with_mouse_for_test(task);
        let status = manager.status();
        let profiles = AppProfiles {
            enabled: true,
            rules: vec![AppRule { app: "game.exe".into(), lighting: None, mouse_profile: Some(3) }],
        };
        let engine = AppProfileEngine::with_debounce(manager, profiles, Vec::new(), Duration::ZERO);
        engine.devices_changed(&status);
        let home = || engine.state.lock().unwrap().mouse_home.map(|(_, profile)| profile);
        assert!(engine.focus_changed(Some("game.exe".into())));
        assert_eq!(home(), Some(1));

        let mut gone = status.clone();
        gone.mouse = None;
        engine.devices_changed(&gone);
        sim.lock().unwrap().active = [0, 3];
        engine.devices_changed(&status);
        assert_eq!(sim.lock().unwrap().selected, [[0, 3]]);
        assert!(engine.focus_changed(Some("notes.exe".into())));
        assert_eq!(sim.lock().unwrap().selected, [[0, 3], [0, 1]]);
        assert_eq!(home(), Some(1));

        let mut other = status.clone();
        engine.devices_changed(&gone);
        other.mouse.as_mut().unwrap().product_id = 0xC539;
        engine.devices_changed(&other);
        assert_eq!(home(), None);
    }

    #[test]
    fn coalesces_transient_focus_flips_before_switching_the_mouse() {
        let (task, sim) = sim_mouse(&[true, true, true, false, false]);
        let manager = Manager::with_mouse_for_test(task);
        let status = manager.status();
        let profiles = AppProfiles {
            enabled: true,
            rules: vec![AppRule { app: "game.exe".into(), lighting: None, mouse_profile: Some(2) }],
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
}
