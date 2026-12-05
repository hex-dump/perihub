//! Shows a game's state on the devices the user picked, and gives them back.
//!
//! One thread does the work. It wakes when a message arrives, when the settings change, and when a scene changes by
//! itself (a flash ends, the bomb blinks). For each device it sends only a scene that differs from the last, and not
//! sooner than the device's minimum interval after the last send. Devices are given back when the game says it is in a
//! menu, when it has been silent for [`STALE`], when the feature or the game is turned off, when the device is
//! taken off the list, and when PeriHub quits.
//!
//! **Priority**, in one line: a game that is sending state wins over the app profile's keyboard lighting and over
//! PeriHub's normal lighting; everything else (the mouse's profile switching, devices not picked) goes on as before.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::Value;

use super::gamesense::{self, Session, Update};
use super::scene::{Scene, Tracker, preview_script};
use super::server::{HttpResult, Server};
use super::state::{Game, GameState, Message, parse};
use crate::config::GameLightingConfig;
use crate::error::{Error, Result};

/// A game that sends nothing for this long is taken to be closed: the games send a heartbeat every 10 seconds.
pub const STALE: Duration = Duration::from_secs(30);
/// After a failed send to a device, it is left alone this long.
const RETRY_AFTER: Duration = Duration::from_secs(10);
const GAMESENSE_STALE: Duration = Duration::from_secs(15);
const CHECK_CONFLICT: Duration = Duration::from_secs(1);
/// The preview is checked this often.
const PREVIEW_TICK: Duration = Duration::from_millis(100);

/// A device that may take part.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Device {
    /// How the settings name it.
    pub key: String,
    pub label: String,
    #[serde(skip)]
    pub min_interval: Duration,
}

/// The devices behind game lighting (see [`super::ManagerLights`]; the tests use a fake).
pub trait Lights: Send + Sync + 'static {
    /// The devices that may take part and are connected now.
    fn devices(&self) -> Vec<Device>;
    fn show(&self, key: &str, scene: &Scene) -> Result<()>;
    /// Release ownership. Skip the restore write when the device is absent or GG has taken over.
    fn restore(&self, key: &str, restore: bool) -> Result<()>;
    fn blocked(&self) -> bool {
        false
    }
}

/// What the interface shows.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Status {
    /// The listener is up, on this port.
    pub listening: Option<u16>,
    /// Why it is not, when it should be.
    pub error: Option<String>,
    pub gg_present: bool,
    /// The last game that sent a message while PeriHub ran.
    pub last_game: Option<Game>,
    /// Seconds since that message.
    pub last_seen_secs: Option<u64>,
    /// Devices are showing a game now.
    pub active: bool,
    pub devices: Vec<Device>,
}

struct Received {
    at: Instant,
    message: Message,
}

struct Preview {
    started: Instant,
    script: Vec<(Duration, GameState)>,
}

impl Preview {
    fn state_at(&self, now: Instant) -> Option<GameState> {
        let mut t = now.saturating_duration_since(self.started);
        for (length, state) in &self.script {
            if t < *length {
                return Some(*state);
            }
            t -= *length;
        }
        None
    }
}

struct Inner {
    config: GameLightingConfig,
    devices: Vec<Device>,
    refresh: bool,
    /// Raised at every change the thread must look at, so that none is missed between looking and waiting.
    version: u64,
    received: HashMap<Game, Received>,
    gamesense: Session,
    blocked: bool,
    suspended: bool,
    settled: u64,
    last_game: Option<(Game, Instant)>,
    preview: Option<Preview>,
    server: Option<(u16, Server)>,
    error: Option<String>,
    active: bool,
    stop: bool,
}

struct Shared {
    lights: Arc<dyn Lights>,
    inner: Mutex<Inner>,
    wake: Condvar,
    stale: Duration,
}

pub struct GameLighting {
    shared: Arc<Shared>,
    thread: Mutex<Option<JoinHandle<()>>>,
    control: Mutex<()>,
    stopped: AtomicBool,
}

impl GameLighting {
    pub fn new(lights: Arc<dyn Lights>, config: GameLightingConfig) -> Arc<Self> {
        Self::with_stale(lights, config, STALE)
    }

    fn with_stale(lights: Arc<dyn Lights>, config: GameLightingConfig, stale: Duration) -> Arc<Self> {
        let inner = Inner {
            config,
            devices: Vec::new(),
            refresh: true,
            version: 0,
            received: HashMap::new(),
            gamesense: Session::default(),
            blocked: false,
            suspended: false,
            settled: 0,
            last_game: None,
            preview: None,
            server: None,
            error: None,
            active: false,
            stop: false,
        };
        let shared = Arc::new(Shared { lights, inner: Mutex::new(inner), wake: Condvar::new(), stale });
        let worker = shared.clone();
        let thread = std::thread::Builder::new()
            .name("perihub-game-lighting-engine".into())
            .spawn(move || run(worker))
            .expect("failed to start the game lighting thread");
        let engine = Arc::new(Self {
            shared,
            thread: Mutex::new(Some(thread)),
            control: Mutex::new(()),
            stopped: AtomicBool::new(false),
        });
        engine.listen();
        engine
    }

    /// Reconcile while holding control, with no inner lock held while joining a listener.
    fn listen(&self) {
        let (old, want, port) = {
            let mut inner = self.shared.inner.lock().unwrap();
            let c = &inner.config;
            let port = c.port;
            let want = !inner.stop
                && c.enabled
                && ((!c.token.is_empty() && (c.cs2 || c.dota2)) || gamesense::valid_id(&c.gamesense));
            if want && inner.server.as_ref().is_some_and(|(requested, _)| *requested == port) {
                return;
            }
            inner.error = None;
            (inner.server.take(), want, port)
        };
        drop(old);
        if !want {
            return;
        }
        let weak = Arc::downgrade(&self.shared);
        let started = Server::start(port, move |path, body| {
            let shared = weak.upgrade().ok_or("503 Service Unavailable")?;
            route(&shared, port, path, body)
        });
        let mut inner = self.shared.inner.lock().unwrap();
        match started {
            Ok(server) => inner.server = Some((port, server)),
            Err(e) => {
                log::warn!("game lighting: {e}");
                inner.error = Some(e.to_string());
            }
        }
    }

    /// The settings changed.
    pub fn set_config(&self, config: GameLightingConfig) {
        let _control = self.control.lock().unwrap();
        {
            let mut inner = self.shared.inner.lock().unwrap();
            if inner.stop {
                return;
            }
            let old = &inner.config;
            let reset_all = !config.enabled || config.port != old.port;
            let reset_gsi = reset_all || config.token != old.token;
            let reset_gamesense = reset_all || config.gamesense != old.gamesense;
            inner.received.retain(|game, _| {
                game_on(&config, *game)
                    && match game {
                        Game::GameSense => !reset_gamesense,
                        _ => !reset_gsi,
                    }
            });
            if reset_gamesense {
                inner.gamesense = Session::default();
            }
            if !config.enabled {
                inner.preview = None;
            }
            inner.config = config;
            inner.version += 1;
        }
        self.shared.wake.notify_all();
        self.listen();
    }

    /// Waits for restoration before the global write guard changes to read-only.
    pub fn suspend(&self, on: bool) {
        let mut inner = self.shared.inner.lock().unwrap();
        if inner.stop {
            return;
        }
        inner.suspended = on;
        inner.received.clear();
        inner.preview = None;
        inner.version += 1;
        let version = inner.version;
        self.shared.wake.notify_all();
        while on && !inner.stop && inner.settled < version {
            inner = self.shared.wake.wait(inner).unwrap();
        }
    }

    /// Devices connected or went away.
    pub fn devices_changed(&self) {
        {
            let mut inner = self.shared.inner.lock().unwrap();
            inner.refresh = true;
            inner.version += 1;
        }
        self.shared.wake.notify_all();
    }

    pub fn status(&self) -> Status {
        // The list of devices is read here and not under the lock: it asks the device manager.
        let devices = self.shared.lights.devices();
        let inner = self.shared.inner.lock().unwrap();
        Status {
            listening: inner.server.as_ref().map(|(_, server)| server.port()),
            error: inner.error.clone(),
            gg_present: inner.blocked,
            last_game: inner.last_game.map(|(g, _)| g),
            last_seen_secs: inner.last_game.map(|(_, at)| at.elapsed().as_secs()),
            active: inner.active,
            devices,
        }
    }

    /// Shows a short run of a health bar, a hit, the bomb and a won round on the devices picked, then gives them back.
    pub fn preview(&self) -> Result<()> {
        if crate::writes::read_only() {
            return Err(Error::Invalid("read-only mode is on: nothing is sent to the devices".into()));
        }
        let devices = self.shared.lights.devices();
        if self.shared.lights.blocked() {
            return Err(Error::Invalid("SteelSeries GG or Engine was detected".into()));
        }
        let mut inner = self.shared.inner.lock().unwrap();
        if inner.stop || inner.suspended || !inner.config.enabled {
            return Err(Error::Invalid("enable game lighting first".into()));
        }
        if !devices.iter().any(|d| inner.config.devices.contains(&d.key)) {
            return Err(Error::Invalid("pick a device that takes part first".into()));
        }
        inner.devices = devices;
        inner.version += 1;
        inner.preview = Some(Preview { started: Instant::now(), script: preview_script() });
        drop(inner);
        self.shared.wake.notify_all();
        Ok(())
    }

    /// Gives every device back and stops. PeriHub is quitting.
    pub fn shutdown(&self) {
        let _control = self.control.lock().unwrap();
        if self.stopped.swap(true, Ordering::SeqCst) {
            return;
        }
        let server = {
            let mut inner = self.shared.inner.lock().unwrap();
            inner.stop = true;
            inner.version += 1;
            inner.server.take()
        };
        self.shared.wake.notify_all();
        drop(server);
        if let Some(thread) = self.thread.lock().unwrap().take() {
            let _ = thread.join();
        }
    }
}

impl Drop for GameLighting {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn route(shared: &Shared, port: u16, path: &str, body: &Value) -> HttpResult {
    let mut inner = shared.inner.lock().unwrap();
    if inner.stop || inner.suspended || inner.blocked || !inner.config.enabled || inner.config.port != port {
        return Err("503 Service Unavailable");
    }
    let now = Instant::now();
    if path == "/" {
        let given = body.pointer("/auth/token").and_then(Value::as_str).unwrap_or_default();
        let token = &inner.config.token;
        if token.is_empty() || !crate::quick::same(given, token) {
            return Err("403 Forbidden");
        }
        let message = parse(body).filter(|m| game_on(&inner.config, m.game())).ok_or("404 Not Found")?;
        receive(&mut inner, now, message);
    } else {
        let Inner { config, gamesense, .. } = &mut *inner;
        match gamesense.request(&config.gamesense, path, body)? {
            Update::None => return Ok(()),
            Update::Heartbeat => {
                if let Some(r) = inner.received.get_mut(&Game::GameSense)
                    && now.duration_since(r.at) < GAMESENSE_STALE
                {
                    r.at = now;
                    inner.last_game = Some((Game::GameSense, now));
                }
            }
            Update::Message(message) => receive(&mut inner, now, message),
        }
    }
    inner.version += 1;
    drop(inner);
    shared.wake.notify_all();
    Ok(())
}

fn receive(inner: &mut Inner, now: Instant, message: Message) {
    inner.last_game = Some((message.game(), now));
    match message {
        Message::Playing(_) => {
            inner.received.insert(message.game(), Received { at: now, message });
        }
        Message::Idle(game) => {
            inner.received.remove(&game);
        }
    }
}

/// What the engine has done to one device.
struct Taken {
    shown: Option<Scene>,
    sent_at: Option<Instant>,
    retry_at: Option<Instant>,
}

fn run(shared: Arc<Shared>) {
    let mut tracker = Tracker::new(Instant::now());
    let mut taken: HashMap<String, Taken> = HashMap::new();
    let mut last_state: Option<GameState> = None;
    let mut checked_conflict = None;
    loop {
        let should_check = {
            let inner = shared.inner.lock().unwrap();
            inner.config.enabled || !taken.is_empty()
        };
        if should_check && checked_conflict.is_none_or(|at: Instant| at.elapsed() >= CHECK_CONFLICT) {
            checked_conflict = Some(Instant::now());
            let blocked = shared.lights.blocked();
            let mut inner = shared.inner.lock().unwrap();
            if blocked {
                inner.received.clear();
                inner.gamesense = Session::default();
                inner.preview = None;
            }
            inner.blocked = blocked;
        }

        // Snapshot the desired state. The device calls run outside the inner lock.
        let (config, devices, wanted, refresh, stale_at, preview_on, stop, blocked, version) = {
            let mut inner = shared.inner.lock().unwrap();
            let now = Instant::now();
            let stale = |game| if game == Game::GameSense { GAMESENSE_STALE.min(shared.stale) } else { shared.stale };
            inner.received.retain(|game, r| now.saturating_duration_since(r.at) < stale(*game));
            let (mut wanted, mut stale_at) = (None, None);
            if inner.config.enabled && !inner.blocked && !inner.suspended && !crate::writes::read_only() {
                let live = inner.received.values().max_by_key(|r| (r.message.game() != Game::GameSense, r.at));
                if let Some(r) = live
                    && let Message::Playing(state) = r.message
                {
                    wanted = Some(state);
                    stale_at = Some(r.at + stale(state.game));
                    inner.preview = None;
                }
            }
            let preview = inner.preview.as_ref().and_then(|p| p.state_at(now));
            if preview.is_none() {
                inner.preview = None;
            }
            let preview_on = wanted.is_none() && preview.is_some() && !crate::writes::read_only();
            if preview_on {
                wanted = preview;
            }
            let refresh = std::mem::take(&mut inner.refresh);
            (
                inner.config.clone(),
                inner.devices.clone(),
                wanted,
                refresh,
                stale_at,
                preview_on,
                inner.stop,
                inner.blocked,
                inner.version,
            )
        };
        let devices = if refresh {
            let fresh = shared.lights.devices();
            shared.inner.lock().unwrap().devices = fresh.clone();
            fresh
        } else {
            devices
        };
        let now = Instant::now();
        let selected = |d: &Device| config.devices.contains(&d.key);

        // Devices that went away, were taken off the list, or that nothing is shown on any more.
        let give_back: Vec<String> = taken
            .keys()
            .filter(|key| stop || wanted.is_none() || !devices.iter().any(|d| &d.key == *key && selected(d)))
            .cloned()
            .collect();
        for key in give_back {
            let present = devices.iter().any(|d| d.key == key);
            taken.remove(&key);
            if let Err(e) = shared.lights.restore(&key, present && !blocked) {
                log::warn!("game lighting: {key} could not be given back: {e}");
            }
        }
        if stop {
            shared.inner.lock().unwrap().active = false;
            shared.wake.notify_all();
            break;
        }

        let mut wait: Option<Duration> = None;
        let mut soonest = |d: Duration| wait = Some(wait.map_or(d, |w| w.min(d)));
        if let Some(state) = wanted {
            if last_state.is_some_and(|old| old.game != state.game) {
                tracker.forget();
            }
            if last_state != Some(state) {
                tracker.observe(&state, now);
                last_state = Some(state);
            }
            let scene = tracker.scene(&state, &config.events, now);
            for device in devices.iter().filter(|d| selected(d)) {
                let entry =
                    taken.entry(device.key.clone()).or_insert(Taken { shown: None, sent_at: None, retry_at: None });
                if !refresh && entry.shown == Some(scene) {
                    continue;
                }
                if let Some(retry) = entry.retry_at.filter(|r| *r > now) {
                    soonest(retry - now);
                    continue;
                }
                if let Some(sent) = entry.sent_at {
                    let ready = sent + device.min_interval;
                    if ready > now {
                        soonest(ready - now);
                        continue;
                    }
                }
                match shared.lights.show(&device.key, &scene) {
                    Ok(()) => {
                        entry.shown = Some(scene);
                        entry.sent_at = Some(Instant::now());
                        entry.retry_at = None;
                    }
                    Err(e) => {
                        log::warn!("game lighting: {} could not be set: {e}", device.label);
                        // It may have been changed before the error: it is given back later all the same.
                        entry.shown = None;
                        entry.sent_at = Some(Instant::now());
                        entry.retry_at = Some(Instant::now() + RETRY_AFTER);
                    }
                }
            }
            if let Some(change) = tracker.next_change(&state, &config.events, now) {
                soonest(change);
            }
        } else {
            tracker.forget();
            last_state = None;
        }
        if preview_on {
            soonest(PREVIEW_TICK);
        }
        if let Some(at) = stale_at {
            soonest(at.saturating_duration_since(now));
        }

        if should_check {
            soonest(CHECK_CONFLICT);
        }
        let mut inner = shared.inner.lock().unwrap();
        inner.active = taken.values().any(|entry| entry.shown.is_some());
        inner.settled = version;
        shared.wake.notify_all();
        // Anything that changed while the devices were being sent to is looked at at once.
        if inner.version != version {
            continue;
        }
        match wait {
            Some(d) => drop(shared.wake.wait_timeout(inner, d.max(Duration::from_millis(5))).unwrap()),
            None => drop(shared.wake.wait(inner).unwrap()),
        }
    }
}

fn game_on(config: &GameLightingConfig, game: Game) -> bool {
    match game {
        Game::Cs2 => config.cs2,
        Game::Dota2 => config.dota2,
        Game::GameSense => gamesense::valid_id(&config.gamesense),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::Mutex as StdMutex;

    #[derive(Default)]
    struct Fake {
        devices: StdMutex<Vec<Device>>,
        shown: StdMutex<Vec<(String, Instant, Scene)>>,
        restored: StdMutex<Vec<String>>,
        /// SteelSeries GG or Engine is "running".
        blocked: AtomicBool,
    }

    impl Fake {
        fn with(keys: &[(&str, u64)]) -> Arc<Self> {
            let fake = Fake::default();
            *fake.devices.lock().unwrap() = keys
                .iter()
                .map(|(k, ms)| Device {
                    key: k.to_string(),
                    label: k.to_string(),
                    min_interval: Duration::from_millis(*ms),
                })
                .collect();
            Arc::new(fake)
        }
        fn shown(&self, key: &str) -> Vec<(Instant, Scene)> {
            self.shown.lock().unwrap().iter().filter(|(k, _, _)| k == key).map(|(_, t, s)| (*t, *s)).collect()
        }
        fn restored(&self) -> Vec<String> {
            self.restored.lock().unwrap().clone()
        }
    }

    impl Lights for Fake {
        fn devices(&self) -> Vec<Device> {
            self.devices.lock().unwrap().clone()
        }
        fn show(&self, key: &str, scene: &Scene) -> Result<()> {
            self.shown.lock().unwrap().push((key.to_string(), Instant::now(), *scene));
            Ok(())
        }
        fn restore(&self, key: &str, restore: bool) -> Result<()> {
            if restore {
                self.restored.lock().unwrap().push(key.to_string());
            }
            Ok(())
        }
        fn blocked(&self) -> bool {
            self.blocked.load(Ordering::SeqCst)
        }
    }

    fn config(devices: &[&str]) -> GameLightingConfig {
        GameLightingConfig {
            enabled: true,
            devices: devices.iter().map(|d| d.to_string()).collect(),
            ..Default::default()
        }
    }

    fn message(shared: &Shared, body: &Value) {
        let message = parse(body).unwrap();
        let mut inner = shared.inner.lock().unwrap();
        if inner.config.enabled && game_on(&inner.config, message.game()) {
            receive(&mut inner, Instant::now(), message);
            inner.version += 1;
            shared.wake.notify_all();
        }
    }

    fn cs2(health: i64) -> Value {
        json!({"provider": {"appid": 730, "steamid": "1"}, "round": {"phase": "live"},
               "player": {"steamid": "1", "activity": "playing", "team": "T", "state": {"health": health, "flashed": 0}}})
    }

    fn wait_for(what: &str, ok: impl FnMut() -> bool) {
        wait_secs(what, 3, ok)
    }

    fn wait_secs(what: &str, secs: u64, mut ok: impl FnMut() -> bool) {
        let end = Instant::now() + Duration::from_secs(secs);
        while Instant::now() < end {
            if ok() {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("timed out waiting for {what}");
    }

    /// An engine that is not listening on a port: the tests hand it messages.
    fn engine(fake: &Arc<Fake>, config: GameLightingConfig, stale: Duration) -> Arc<GameLighting> {
        GameLighting::with_stale(fake.clone(), config, stale)
    }

    #[test]
    fn a_message_lights_the_devices_picked_and_only_those() {
        let fake = Fake::with(&[("a", 0), ("b", 0)]);
        let engine = engine(&fake, config(&["a"]), STALE);
        message(&engine.shared, &cs2(100));
        wait_for("the first scene", || !fake.shown("a").is_empty());
        assert!(fake.shown("b").is_empty());
        assert!(engine.status().active);
        engine.shutdown();
        assert_eq!(fake.restored(), vec!["a".to_string()]);
    }

    #[test]
    fn a_menu_gives_the_devices_back() {
        let fake = Fake::with(&[("a", 0)]);
        let engine = engine(&fake, config(&["a"]), STALE);
        message(&engine.shared, &cs2(100));
        wait_for("the first scene", || !fake.shown("a").is_empty());
        let menu = json!({"provider": {"appid": 730, "steamid": "1"}, "player": {"steamid": "1", "activity": "menu"}});
        message(&engine.shared, &menu);
        wait_for("the way back", || fake.restored() == ["a"]);
        assert!(!engine.status().active);
    }

    #[test]
    fn silence_gives_the_devices_back() {
        let fake = Fake::with(&[("a", 0)]);
        let engine = engine(&fake, config(&["a"]), Duration::from_millis(200));
        message(&engine.shared, &cs2(100));
        wait_for("the first scene", || !fake.shown("a").is_empty());
        wait_for("the way back", || fake.restored() == ["a"]);
    }

    #[test]
    fn updates_come_no_faster_than_the_interval_and_repeats_are_not_sent() {
        let fake = Fake::with(&[("a", 300)]);
        let engine = engine(&fake, config(&["a"]), STALE);
        message(&engine.shared, &cs2(100));
        wait_for("the first scene", || fake.shown("a").len() == 1);
        // The same scene again sends nothing; a different one waits for the interval.
        message(&engine.shared, &cs2(100));
        message(&engine.shared, &cs2(50));
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(fake.shown("a").len(), 1, "too soon");
        wait_for("the second scene", || fake.shown("a").len() >= 2);
        let shown = fake.shown("a");
        assert!(shown[1].0 - shown[0].0 >= Duration::from_millis(290));
    }

    #[test]
    fn nothing_happens_while_the_feature_or_the_game_is_off() {
        let fake = Fake::with(&[("a", 0)]);
        let mut off = config(&["a"]);
        off.enabled = false;
        let engine = engine(&fake, off, STALE);
        message(&engine.shared, &cs2(100));
        std::thread::sleep(Duration::from_millis(150));
        assert!(fake.shown("a").is_empty());
        let mut no_cs2 = config(&["a"]);
        no_cs2.cs2 = false;
        engine.set_config(no_cs2);
        message(&engine.shared, &cs2(100));
        std::thread::sleep(Duration::from_millis(150));
        assert!(fake.shown("a").is_empty());
        assert!(fake.restored().is_empty());
    }

    #[test]
    fn turning_it_off_or_dropping_a_device_gives_back() {
        let fake = Fake::with(&[("a", 0), ("b", 0)]);
        let engine = engine(&fake, config(&["a", "b"]), STALE);
        message(&engine.shared, &cs2(100));
        wait_for("both", || !fake.shown("a").is_empty() && !fake.shown("b").is_empty());
        engine.set_config(config(&["a"]));
        wait_for("b given back", || fake.restored() == ["b"]);
        let mut off = config(&["a"]);
        off.enabled = false;
        engine.set_config(off);
        wait_for("a given back", || fake.restored().len() == 2);
    }

    #[test]
    fn the_preview_needs_a_device_and_gives_it_back() {
        let fake = Fake::with(&[("a", 0)]);
        let engine = engine(&fake, config(&[]), STALE);
        assert!(engine.preview().is_err());
        engine.set_config(config(&["a"]));
        engine.preview().unwrap();
        wait_for("the preview to show", || fake.shown("a").len() >= 3);
        wait_secs("the preview to end", 12, || fake.restored() == ["a"]);
    }

    /// What the listener does with a request, without a socket: the same function the server calls.
    fn request(engine: &GameLighting, path: &str, body: &Value) -> HttpResult {
        route(&engine.shared, crate::config::GAME_LIGHTING_PORT, path, body)
    }

    fn with_token(body: &Value, token: &str) -> Value {
        let mut body = body.clone();
        body["auth"] = json!({ "token": token });
        body
    }

    /// An engine with a secret and the default port, but not listening on it.
    fn secured(fake: &Arc<Fake>, edit: impl FnOnce(&mut GameLightingConfig)) -> Arc<GameLighting> {
        let mut c = config(&["a"]);
        edit(&mut c);
        let engine = engine(fake, c, STALE);
        engine.shared.inner.lock().unwrap().config.token = "secret".into();
        engine
    }

    #[test]
    fn a_game_message_needs_the_secret_and_a_game_that_is_turned_on() {
        let fake = Fake::with(&[("a", 0)]);
        let engine = secured(&fake, |c| c.dota2 = false);
        assert_eq!(request(&engine, "/", &cs2(100)), Err("403 Forbidden"));
        assert_eq!(request(&engine, "/", &with_token(&cs2(100), "wrong")), Err("403 Forbidden"));
        let dota =
            json!({"provider": {"appid": 570}, "player": {"health": 80, "max_health": 100}, "hero": {"alive": true}});
        assert_eq!(request(&engine, "/", &with_token(&dota, "secret")), Err("404 Not Found"));
        std::thread::sleep(Duration::from_millis(150));
        assert!(fake.shown("a").is_empty());
        assert_eq!(request(&engine, "/", &with_token(&cs2(100), "secret")), Ok(()));
        wait_for("the scene", || !fake.shown("a").is_empty());
    }

    fn gamesense(engine: &GameLighting, path: &str, extra: Value) -> HttpResult {
        let mut body = json!({"game": "PERIHUB_TEST", "event": "HEALTH"});
        body.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        request(engine, path, &body)
    }

    #[test]
    fn gamesense_health_lights_the_devices_and_gsi_wins_over_it() {
        let drive = |both: bool| {
            let fake = Fake::with(&[("a", 0)]);
            let engine = secured(&fake, |c| c.gamesense = "PERIHUB_TEST".into());
            // Not registered yet, wrong game id: refused.
            assert_eq!(gamesense(&engine, "/game_event", json!({"data": {"value": 20}})), Err("409 Conflict"));
            let other = json!({"game": "OTHER", "event": "HEALTH", "min_value": 0, "max_value": 100});
            assert_eq!(request(&engine, "/register_game_event", &other), Err("403 Forbidden"));
            assert_eq!(gamesense(&engine, "/register_game_event", json!({"min_value": 0, "max_value": 100})), Ok(()));
            assert_eq!(gamesense(&engine, "/game_event", json!({"data": {"value": 20}})), Ok(()));
            wait_for("the GameSense scene", || !fake.shown("a").is_empty());
            if both {
                assert_eq!(request(&engine, "/", &with_token(&cs2(100), "secret")), Ok(()));
                wait_for("the GSI scene", || fake.shown("a").len() >= 2);
            }
            let last = fake.shown("a").last().unwrap().1;
            engine.shutdown();
            last
        };
        let (only_gamesense, with_gsi) = (drive(false), drive(true));
        assert_ne!(only_gamesense, with_gsi);
        // The same scene as when only the game state integration sends.
        let fake = Fake::with(&[("a", 0)]);
        let engine = secured(&fake, |_| {});
        assert_eq!(request(&engine, "/", &with_token(&cs2(100), "secret")), Ok(()));
        wait_for("the scene", || !fake.shown("a").is_empty());
        assert_eq!(fake.shown("a").last().unwrap().1, with_gsi);
    }

    #[test]
    fn gamesense_is_off_without_an_id_and_removal_gives_the_devices_back() {
        let fake = Fake::with(&[("a", 0)]);
        let engine = secured(&fake, |_| {});
        assert_eq!(
            gamesense(&engine, "/register_game_event", json!({"min_value": 0, "max_value": 100})),
            Err("403 Forbidden")
        );
        let current = engine.shared.inner.lock().unwrap().config.clone();
        engine.set_config(GameLightingConfig { gamesense: "PERIHUB_TEST".into(), ..current });
        gamesense(&engine, "/register_game_event", json!({"min_value": 0, "max_value": 100})).unwrap();
        gamesense(&engine, "/game_event", json!({"data": {"value": 50}})).unwrap();
        wait_for("the scene", || !fake.shown("a").is_empty());
        request(&engine, "/remove_game", &json!({"game": "PERIHUB_TEST"})).unwrap();
        wait_for("the way back", || fake.restored() == ["a"]);
    }

    #[test]
    fn steelseries_gg_pauses_everything_and_nothing_is_sent_to_compete_with_it() {
        let fake = Fake::with(&[("a", 0)]);
        fake.blocked.store(true, Ordering::SeqCst);
        let engine = secured(&fake, |c| c.gamesense = "PERIHUB_TEST".into());
        wait_for("GG to be noticed", || engine.status().gg_present);
        assert_eq!(request(&engine, "/", &with_token(&cs2(100), "secret")), Err("503 Service Unavailable"));
        assert_eq!(
            gamesense(&engine, "/register_game_event", json!({"min_value": 0, "max_value": 100})),
            Err("503 Service Unavailable")
        );
        assert!(engine.preview().is_err());
        // GG goes away: lighting works.
        fake.blocked.store(false, Ordering::SeqCst);
        wait_secs("GG to be gone", 4, || !engine.status().gg_present);
        request(&engine, "/", &with_token(&cs2(100), "secret")).unwrap();
        wait_for("the scene", || !fake.shown("a").is_empty());
        // GG starts while a game is lit: the devices are let go without a frame of ours.
        fake.blocked.store(true, Ordering::SeqCst);
        wait_secs("GG to be noticed", 4, || engine.status().gg_present && !engine.status().active);
        assert!(fake.restored().is_empty(), "a restore frame would compete with GG");
    }

    #[test]
    fn a_device_that_cannot_be_set_is_left_alone_for_a_while() {
        struct Broken(Fake);
        impl Lights for Broken {
            fn devices(&self) -> Vec<Device> {
                self.0.devices()
            }
            fn show(&self, key: &str, scene: &Scene) -> Result<()> {
                self.0.shown.lock().unwrap().push((key.to_string(), Instant::now(), *scene));
                Err(Error::Timeout)
            }
            fn restore(&self, key: &str, restore: bool) -> Result<()> {
                self.0.restore(key, restore)
            }
        }
        let broken = Arc::new(Broken(Arc::try_unwrap(Fake::with(&[("a", 0)])).ok().unwrap()));
        let engine = GameLighting::with_stale(broken.clone(), config(&["a"]), STALE);
        message(&engine.shared, &cs2(100));
        message(&engine.shared, &cs2(50));
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(broken.0.shown("a").len(), 1);
    }
}
