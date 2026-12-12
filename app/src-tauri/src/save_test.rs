//! A save test of "Test my device" that did not finish: its old value goes back as soon as PeriHub runs and the
//! device is there, with or without a window. The interface notes each test before it writes (save_test_note) and
//! drops the note once the old value is back and read back; if PeriHub closes, crashes or loses its window in
//! between, the note stays in a file and this module puts the value back. The web view is gone while PeriHub sits in
//! the tray (window.rs), so the interface cannot do it: a G502 kept a test's DPI for 16 minutes, until the window was
//! opened. The core's own undo does not cover this either: the test keeps its change so that unplugging does not undo
//! it, and a confirmed memory format or a device through a receiver has no undo at all.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use perihub_core::DeviceStatus;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager as _};

use crate::AppState;

/// The file of the notes, in PeriHub's config folder next to config.json.
const FILE: &str = "save-test-unfinished.json";
/// Sent when results wait to be shown: the interface asks for them with save_test_results.
pub const EVENT: &str = "save-test-results";
/// How many times a device that just came back is read before PeriHub gives up for now.
const TRIES: u32 = 5;
/// How often a device that waits for a running test or the core's own undo is looked at again.
const RETRY: Duration = Duration::from_secs(3);
/// After the window is gone: a command it sent just before (a write of the test) reaches the device first.
const AFTER_WINDOW: Duration = Duration::from_secs(1);
/// Results kept for a window that is not opened: the newest only.
const KEPT_RESULTS: usize = 20;

/// The one change a save test makes, and where, as the interface's Change in saveTest.ts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "family", rename_all = "kebab-case", rename_all_fields = "camelCase")]
pub enum Change {
    LogitechMemory {
        product_id: u16,
        profile: u8,
        level: usize,
        experimental: bool,
    },
    G300 {
        profile: u8,
        level: usize,
    },
    Peripheral {
        key: String,
        setting: Setting,
        index: usize,
        save: bool,
        #[serde(default)]
        light: String,
    },
    LogitechReceiver {
        receiver_id: u16,
        slot: u8,
        saved_dpi: Option<u16>,
    },
    /// Noted by nobody: the lighting lasts for the session only. Here for save_test_begin and save_test_end.
    Corsair {
        product_id: u16,
    },
    /// The lighting of a keyboard that cannot report it (Logitech G213, Corsair K55 RGB), sent with its page's blind
    /// settings: noted by nobody either, as the keyboard forgets it when it is unplugged. The same device as a
    /// Peripheral change of the same key.
    KeyboardLighting {
        key: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Setting {
    Dpi,
    Brightness,
}

impl Change {
    /// The device a change is made on: one note is kept for each.
    fn device(&self) -> String {
        match self {
            Change::LogitechMemory { product_id, .. } => format!("mouse:{product_id}"),
            Change::G300 { .. } => "g300".to_string(),
            Change::Peripheral { key, .. } | Change::KeyboardLighting { key } => format!("peripheral:{key}"),
            Change::LogitechReceiver { receiver_id, slot, .. } => format!("receiver:{receiver_id}:{slot}"),
            Change::Corsair { product_id } => format!("corsair:{product_id}"),
        }
    }
}

/// A save test whose old value is not known to be back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnfinishedTest {
    /// The device's name, for the notice.
    pub device: String,
    pub change: Change,
    /// The value before the test: the one that goes back.
    pub from: u32,
    /// The value the test wrote: the old one goes back only over this one.
    pub to: u32,
    /// When, in milliseconds since 1970.
    pub at: u64,
}

/// What became of an unfinished test, kept until the interface shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Outcome {
    /// Put back and read back.
    Restored { test: UnfinishedTest, value: u32 },
    /// Already back: nothing sent.
    Already { test: UnfinishedTest, value: u32 },
    /// Changed since by the user: left alone.
    Changed { test: UnfinishedTest, value: u32 },
    /// Read-only mode is on: nothing sent, the note stays.
    ReadOnly { test: UnfinishedTest },
    /// Not put back: the note stays, and it is tried again the next time the device is there.
    Failed { test: UnfinishedTest, error: Failure },
}

/// Why an old value did not go back, for the interface to say in its language.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "why", rename_all = "camelCase")]
pub enum Failure {
    /// What the device or the core said.
    Device { message: String },
    /// The write went through but the device reads something else.
    ReadsBack { value: u32 },
    /// The device answered without the value.
    NotRead,
}

impl Outcome {
    fn test(&self) -> &UnfinishedTest {
        match self {
            Outcome::Restored { test, .. }
            | Outcome::Already { test, .. }
            | Outcome::Changed { test, .. }
            | Outcome::ReadOnly { test }
            | Outcome::Failed { test, .. } => test,
        }
    }

    /// Nothing is left to put back: the note goes.
    fn settles(&self) -> bool {
        matches!(self, Outcome::Restored { .. } | Outcome::Already { .. } | Outcome::Changed { .. })
    }

    fn log(&self) {
        let t = self.test();
        let name = &t.device;
        match self {
            Outcome::Restored { value, .. } => {
                log::info!("unfinished save test on {name}: {} put back over {} (reads {value})", t.from, t.to)
            }
            Outcome::Already { value, .. } => log::info!("unfinished save test on {name}: already back to {value}"),
            Outcome::Changed { value, .. } => {
                log::info!(
                    "unfinished save test on {name}: changed since to {value} (the test wrote {}), left alone",
                    t.to
                )
            }
            Outcome::ReadOnly { .. } => {
                log::info!("unfinished save test on {name}: read-only mode is on, {} goes back once it is off", t.from)
            }
            Outcome::Failed { error, .. } => {
                log::warn!("unfinished save test on {name}: {} not put back: {error:?}", t.from)
            }
        }
    }
}

/// What the restore needs of the devices: the real ones (Connected), or a fake in the tests.
pub trait Devices {
    fn read_only(&self) -> bool;
    fn present(&self, change: &Change) -> bool;
    /// The core waits to undo a change of its own on this device: that undo comes first.
    fn undo_waiting(&self, change: &Change) -> bool;
    /// The value the change is made to, None when the device does not report it.
    fn read(&self, change: &Change) -> Result<Option<u32>, String>;
    /// Writes the value the way the device's page and the save test do.
    fn restore(&self, change: &Change, value: u32) -> Result<(), String>;
    /// Stops the core's 15-second undo of the write (nothing where there is none).
    fn keep(&self, change: &Change) -> Result<(), String>;
}

/// Puts the old value of an unfinished test back and reads it back, as the save test does when it puts its value
/// back. Only over the value the test wrote: a value changed since is left alone. Nothing is sent in read-only mode.
pub fn finish(test: &UnfinishedTest, devices: &dyn Devices, sleep: &dyn Fn(Duration)) -> Outcome {
    if devices.read_only() {
        return Outcome::ReadOnly { test: test.clone() };
    }
    let change = &test.change;
    // A device that just came back may need a moment before it answers its first reading.
    let read = || -> Result<u32, Failure> {
        let mut tries = 1;
        loop {
            let failure = match devices.read(change) {
                Ok(Some(value)) => return Ok(value),
                Ok(None) => Failure::NotRead,
                Err(message) => Failure::Device { message },
            };
            if tries >= TRIES {
                return Err(failure);
            }
            tries += 1;
            sleep(Duration::from_secs(1));
        }
    };
    let failed = |error| Outcome::Failed { test: test.clone(), error };
    let now = match read() {
        Ok(value) => value,
        Err(error) => return failed(error),
    };
    if now == test.from {
        return Outcome::Already { test: test.clone(), value: now };
    }
    if now != test.to {
        return Outcome::Changed { test: test.clone(), value: now };
    }
    if let Err(message) = devices.restore(change, test.from) {
        return failed(Failure::Device { message });
    }
    if let Err(error) = devices.keep(change) {
        log::warn!("unfinished save test on {}: keeping the value: {error}", test.device);
    }
    let back = match read() {
        Ok(value) => value,
        Err(error) => return failed(error),
    };
    // A device PeriHub set no DPI on before the test has its own back (as in the test's restored check).
    let own = matches!(change, Change::LogitechReceiver { saved_dpi: None, .. });
    if back != test.from && !own {
        return failed(Failure::ReadsBack { value: back });
    }
    Outcome::Restored { test: test.clone(), value: back }
}

#[derive(Default)]
struct Inner {
    tests: Vec<UnfinishedTest>,
    /// Devices a save test runs on in the window: the test puts its own value back.
    running: HashSet<String>,
    /// The device whose value goes back now: no test starts on it meanwhile.
    restoring: Option<String>,
    /// Devices tried since they connected: not again until they are unplugged or read-only mode is turned off.
    tried: HashSet<String>,
    results: Vec<Outcome>,
}

/// What a check did.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Checked {
    /// Results were added for the interface.
    pub reported: bool,
    /// A device is there but waits for a running test or the core's undo: look again soon.
    pub waiting: bool,
}

/// The notes, kept in a file, and what was done with them.
pub struct Restorer {
    path: PathBuf,
    inner: Mutex<Inner>,
}

impl Restorer {
    /// The notes of the file; none if there is no file or it cannot be read.
    pub fn load(path: PathBuf) -> Self {
        let tests = match std::fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|e| {
                log::warn!("cannot read {}: {e}", path.display());
                Vec::new()
            }),
            Err(_) => Vec::new(),
        };
        Self { path, inner: Mutex::new(Inner { tests, ..Inner::default() }) }
    }

    fn save(path: &Path, tests: &[UnfinishedTest]) -> std::io::Result<()> {
        if tests.is_empty() {
            return match std::fs::remove_file(path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            };
        }
        std::fs::create_dir_all(path.parent().unwrap_or(Path::new(".")))?;
        let text = serde_json::to_string_pretty(tests).map_err(std::io::Error::other)?;
        perihub_core::config::write_atomic(path, text.as_bytes())
    }

    /// Changes the notes and saves them; the change is undone if they cannot be saved.
    fn update(&self, change: impl FnOnce(&mut Inner)) -> std::io::Result<()> {
        let mut inner = self.inner.lock().unwrap();
        let before = inner.tests.clone();
        change(&mut inner);
        if inner.tests == before {
            return Ok(());
        }
        let saved = Self::save(&self.path, &inner.tests);
        if saved.is_err() {
            inner.tests = before;
        }
        saved
    }

    /// A save test starts on the device of change: false (and nothing changes) while an earlier test on it has not
    /// put its old value back, as a new one would take the changed value for the old.
    pub fn begin(&self, change: &Change) -> bool {
        let mut inner = self.inner.lock().unwrap();
        let device = change.device();
        if inner.restoring.as_ref() == Some(&device) || inner.tests.iter().any(|t| t.change.device() == device) {
            return false;
        }
        inner.running.insert(device);
        true
    }

    pub fn end(&self, change: &Change) {
        self.inner.lock().unwrap().running.remove(&change.device());
    }

    /// The window is gone, and with it its running tests: what they noted goes back now.
    pub fn window_closed(&self) {
        self.inner.lock().unwrap().running.clear();
    }

    /// Noted before each write of a test, replacing the device's earlier note. An error means the test writes nothing.
    pub fn note(&self, test: UnfinishedTest) -> std::io::Result<()> {
        self.update(|inner| {
            let device = test.change.device();
            // A new note is tried again, even on a device tried since it connected.
            inner.tried.remove(&device);
            inner.tests.retain(|t| t.change.device() != device);
            inner.tests.push(test);
        })
    }

    /// The old value is back and read back.
    pub fn drop_note(&self, change: &Change) -> std::io::Result<()> {
        let device = change.device();
        self.update(|inner| inner.tests.retain(|t| t.change.device() != device))
    }

    /// The notes an older PeriHub kept in the interface: each one is taken unless there is one for its device.
    pub fn import(&self, tests: Vec<UnfinishedTest>) -> std::io::Result<()> {
        self.update(|inner| {
            for test in tests {
                let device = test.change.device();
                if !inner.tests.iter().any(|t| t.change.device() == device) {
                    inner.tried.remove(&device);
                    inner.tests.push(test);
                }
            }
        })
    }

    /// Read-only mode went off: what it held back is tried again.
    pub fn read_only_off(&self) {
        self.inner.lock().unwrap().tried.clear();
    }

    /// The results not shown yet, oldest first; they are shown once.
    pub fn take_results(&self) -> Vec<Outcome> {
        std::mem::take(&mut self.inner.lock().unwrap().results)
    }

    /// Puts back the old values of the noted tests whose device is there. Each device is tried once each time it is
    /// there (and again when read-only mode is turned off); not while a test runs on it in the window, and not while
    /// the core still has an undo of its own to make on it. The lock is not held while the device is written, so the
    /// interface's commands do not wait for it.
    pub fn check(&self, devices: &dyn Devices, sleep: &dyn Fn(Duration)) -> Checked {
        let mut checked = Checked::default();
        let tests = {
            let mut inner = self.inner.lock().unwrap();
            let tests = inner.tests.clone();
            for test in &tests {
                if !devices.present(&test.change) {
                    inner.tried.remove(&test.change.device());
                }
            }
            tests
        };
        for test in tests {
            let device = test.change.device();
            {
                let mut inner = self.inner.lock().unwrap();
                // Lighting is never noted: it lasts for the session only.
                let lighting = matches!(test.change, Change::Corsair { .. } | Change::KeyboardLighting { .. });
                if lighting
                    || !inner.tests.contains(&test)
                    || inner.tried.contains(&device)
                    || !devices.present(&test.change)
                {
                    continue;
                }
                if inner.running.contains(&device) || devices.undo_waiting(&test.change) {
                    checked.waiting = true;
                    continue;
                }
                inner.tried.insert(device.clone());
                inner.restoring = Some(device);
            }
            let outcome = finish(&test, devices, sleep);
            outcome.log();
            let mut inner = self.inner.lock().unwrap();
            inner.restoring = None;
            if outcome.settles() {
                let before = inner.tests.clone();
                inner.tests.retain(|t| t != &test);
                if let Err(e) = Self::save(&self.path, &inner.tests) {
                    log::warn!("cannot save {}: {e}", self.path.display());
                    inner.tests = before;
                }
            }
            inner.results.push(outcome);
            let extra = inner.results.len().saturating_sub(KEPT_RESULTS);
            inner.results.drain(..extra);
            checked.reported = true;
        }
        checked
    }
}

/// The restore, run on a thread of its own: woken when the devices change, when a test ends, when the window is
/// gone and when read-only mode is turned off.
pub struct SaveTests {
    pub restorer: Arc<Restorer>,
    wake: Mutex<mpsc::Sender<Duration>>,
}

impl SaveTests {
    pub fn start(app: AppHandle) -> Self {
        let restorer = Arc::new(Restorer::load(perihub_core::config::config_dir().join(FILE)));
        let (wake, rx) = mpsc::channel();
        let thread_restorer = restorer.clone();
        let spawned =
            std::thread::Builder::new().name("save-test".into()).spawn(move || run(&app, &thread_restorer, &rx));
        if let Err(e) = spawned {
            log::warn!("cannot start the restore of unfinished save tests: {e}");
        }
        Self { restorer, wake: Mutex::new(wake) }
    }

    /// Looks at the notes again after delay.
    pub fn wake(&self, delay: Duration) {
        let _ = self.wake.lock().unwrap().send(delay);
    }

    pub fn window_closed(&self) {
        self.restorer.window_closed();
        self.wake(AFTER_WINDOW);
    }

    pub fn read_only_off(&self) {
        self.restorer.read_only_off();
        self.wake(Duration::ZERO);
    }
}

fn run(app: &AppHandle, restorer: &Restorer, rx: &mpsc::Receiver<Duration>) {
    let mut waiting = false;
    loop {
        let delay = if waiting {
            match rx.recv_timeout(RETRY) {
                Ok(delay) => delay,
                Err(RecvTimeoutError::Timeout) => Duration::ZERO,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        } else {
            match rx.recv() {
                Ok(delay) => delay,
                Err(_) => return,
            }
        };
        std::thread::sleep(delay);
        // Wakes that came meanwhile are all served by this check.
        while rx.try_recv().is_ok() {}
        // Before the end of setup there are no devices yet: setup wakes it once they are.
        let Some(state) = app.try_state::<AppState>() else {
            waiting = false;
            continue;
        };
        let devices = Connected { app, state: &state, status: state.manager.status() };
        let checked = restorer.check(&devices, &std::thread::sleep);
        waiting = checked.waiting;
        if checked.reported {
            let _ = app.emit(EVENT, ());
        }
    }
}

/// The devices PeriHub has open, through the same calls as the commands of their pages.
struct Connected<'a> {
    app: &'a AppHandle,
    state: &'a AppState,
    status: DeviceStatus,
}

fn text(error: perihub_core::Error) -> String {
    error.to_string()
}

/// A profile, level or setting of the test that the device does not have any more.
fn gone(what: &str, number: usize) -> String {
    format!("{what} {number} is not there any more")
}

fn dpi(value: u32) -> Result<u16, String> {
    u16::try_from(value).map_err(|_| format!("{value} is not a DPI value"))
}

impl Devices for Connected<'_> {
    fn read_only(&self) -> bool {
        perihub_core::writes::read_only()
    }

    fn present(&self, change: &Change) -> bool {
        let s = &self.status;
        match change {
            Change::LogitechMemory { product_id, .. } => s.mouse.as_ref().is_some_and(|m| m.product_id == *product_id),
            Change::G300 { .. } => s.g300.is_some(),
            Change::Peripheral { key, .. } => s.peripherals.iter().any(|p| &p.key == key),
            Change::LogitechReceiver { receiver_id, slot, .. } => s.receivers.iter().any(|r| {
                r.product_id == *receiver_id
                    && r.open_slots.contains(slot)
                    && r.unsupported.iter().any(|d| d.slot == *slot)
            }),
            Change::Corsair { .. } | Change::KeyboardLighting { .. } => false,
        }
    }

    fn undo_waiting(&self, change: &Change) -> bool {
        let s = &self.status;
        match change {
            Change::LogitechMemory { .. } => s.mouse.as_ref().is_some_and(|m| m.pending_undo),
            Change::G300 { .. } => s.g300.as_ref().is_some_and(|g| g.pending_undo),
            Change::Peripheral { key, .. } => s.peripherals.iter().any(|p| &p.key == key && p.pending_undo),
            Change::LogitechReceiver { .. } | Change::Corsair { .. } | Change::KeyboardLighting { .. } => false,
        }
    }

    fn read(&self, change: &Change) -> Result<Option<u32>, String> {
        let manager = &self.state.manager;
        match change.clone() {
            Change::LogitechMemory { profile, level, .. } => {
                let state = manager.mouse().and_then(|m| m.call(|m| m.state())).map_err(text)?;
                let p = state
                    .profiles
                    .iter()
                    .find(|p| p.number == profile)
                    .ok_or_else(|| gone("profile", profile.into()))?;
                Ok(p.settings.dpi_levels.get(level).map(|&d| u32::from(d)))
            }
            Change::G300 { profile, level } => {
                let info = manager.g300().and_then(|g| g.call(|g| g.info())).map_err(text)?;
                let p = info
                    .profiles
                    .get(usize::from(profile).wrapping_sub(1))
                    .ok_or_else(|| gone("profile", profile.into()))?;
                Ok(p.dpi_levels.get(level).map(|&d| u32::from(d)))
            }
            Change::Peripheral { key, setting, index, .. } => {
                let info = manager.peripheral(&key).and_then(|p| p.call(|p| p.info())).map_err(text)?;
                crate::commands::peripheral_changed(self.app, &info);
                Ok(match setting {
                    Setting::Dpi => info.settings.dpi_levels.get(index).map(|&d| u32::from(d)),
                    Setting::Brightness => info.settings.leds.get(index).and_then(|l| l.brightness).map(u32::from),
                })
            }
            Change::LogitechReceiver { receiver_id, slot, .. } => {
                let live = manager.logitech(receiver_id, slot).and_then(|d| d.call(|d| d.live())).map_err(text)?;
                Ok(live.dpi.map(u32::from))
            }
            Change::Corsair { .. } | Change::KeyboardLighting { .. } => Ok(None),
        }
    }

    fn restore(&self, change: &Change, value: u32) -> Result<(), String> {
        let manager = &self.state.manager;
        match change.clone() {
            // As the save test: the profile read now, with one DPI level changed, saved like the mouse page saves it.
            Change::LogitechMemory { profile, level, .. } => {
                let value = dpi(value)?;
                let mouse = manager.mouse().map_err(text)?;
                mouse
                    .call(move |m| {
                        let state = m.state()?;
                        let Some(p) = state.profiles.iter().find(|p| p.number == profile) else {
                            return Ok(Err(gone("profile", profile.into())));
                        };
                        let mut settings = p.settings.clone();
                        let Some(slot) = settings.dpi_levels.get_mut(level) else {
                            return Ok(Err(gone("level", level + 1)));
                        };
                        *slot = value;
                        m.save_profile(profile, &settings)?;
                        Ok(Ok(()))
                    })
                    .map_err(text)?
            }
            // The same settings as the G300 page's editor starts from, with one DPI level changed.
            Change::G300 { profile, level } => {
                let value = dpi(value)?;
                let g300 = manager.g300().map_err(text)?;
                g300.call(move |g| {
                    let info = g.info()?;
                    let Some(p) = info.profiles.get(usize::from(profile).wrapping_sub(1)) else {
                        return Ok(Err(gone("profile", profile.into())));
                    };
                    let mut settings = p.settings();
                    let Some(slot) = settings.dpi_levels.get_mut(level) else {
                        return Ok(Err(gone("level", level + 1)));
                    };
                    *slot = value;
                    g.save(profile, &settings)?;
                    Ok(Ok(()))
                })
                .map_err(text)?
            }
            // As peripheral_change from the device's page: its settings read now, with one value changed.
            Change::Peripheral { key, setting, index, save, .. } => {
                let worker = manager.peripheral(&key).map_err(text)?;
                let result = worker.call(move |p| {
                    let info = p.info()?;
                    let mut wanted = info.settings.clone();
                    let set = match setting {
                        Setting::Dpi => {
                            wanted.dpi_levels.get_mut(index).zip(u16::try_from(value).ok()).map(|(d, v)| *d = v)
                        }
                        Setting::Brightness => wanted
                            .leds
                            .get_mut(index)
                            .zip(u8::try_from(value).ok())
                            .map(|(l, v)| l.brightness = Some(v)),
                    };
                    if set.is_none() {
                        return Ok(Err(gone("setting", index + 1)));
                    }
                    p.change(&wanted, save, info.active_profile)?;
                    Ok(Ok(()))
                });
                // Also after an error: the change may have been undone, and what the device shows changed.
                if let Ok(info) = worker.call(|p| Ok(p.info.clone())) {
                    crate::commands::peripheral_changed(self.app, &info);
                }
                result.map_err(text)?
            }
            // PeriHub set no DPI before the test: it stops setting one, and the device has its own back.
            Change::LogitechReceiver { receiver_id, slot, saved_dpi } => {
                let device = manager.logitech(receiver_id, slot).map_err(text)?;
                let (key, kept) = match saved_dpi {
                    None => (device.call(|d| d.reset_dpi()).map_err(text)?, None),
                    Some(_) => {
                        let value = dpi(value)?;
                        (device.call(move |d| d.set_dpi(value)).map_err(text)?, Some(value))
                    }
                };
                crate::commands::save_logitech_dpi(self.state, key, kept)
            }
            Change::Corsair { .. } | Change::KeyboardLighting { .. } => {
                Err("the lighting is not put back here".to_string())
            }
        }
    }

    fn keep(&self, change: &Change) -> Result<(), String> {
        let manager = &self.state.manager;
        match change {
            // Kept in any case: the mouse's format may be experimental now even if it was not during the test, and
            // keeping a save that has no undo does nothing.
            Change::LogitechMemory { .. } => manager.mouse().and_then(|m| {
                m.call(|m| {
                    m.keep_changes();
                    Ok(())
                })
            }),
            Change::G300 { .. } => manager.g300().and_then(|g| {
                g.call(|g| {
                    g.keep_changes();
                    Ok(())
                })
            }),
            Change::Peripheral { key, .. } => manager.peripheral(key).and_then(|p| {
                p.call(|p| {
                    p.keep_changes();
                    Ok(())
                })
            }),
            Change::LogitechReceiver { .. } | Change::Corsair { .. } | Change::KeyboardLighting { .. } => Ok(()),
        }
        .map_err(text)
    }
}

// ---- Commands of the interface ----

/// A save test starts: false while an earlier test on the device has not put its old value back.
#[tauri::command]
pub fn save_test_begin(tests: tauri::State<'_, SaveTests>, change: Change) -> bool {
    tests.restorer.begin(&change)
}

/// A save test ended: what it could not put back goes back now.
#[tauri::command]
pub fn save_test_end(tests: tauri::State<'_, SaveTests>, change: Change) {
    tests.restorer.end(&change);
    tests.wake(Duration::ZERO);
}

/// Notes a test before it writes; an error means the test writes nothing.
#[tauri::command]
pub fn save_test_note(tests: tauri::State<'_, SaveTests>, test: UnfinishedTest) -> Result<(), String> {
    tests.restorer.note(test).map_err(|e| format!("cannot note the value to put back: {e}"))
}

/// The old value is back and read back.
#[tauri::command]
pub fn save_test_drop(tests: tauri::State<'_, SaveTests>, change: Change) -> Result<(), String> {
    tests.restorer.drop_note(&change).map_err(|e| e.to_string())
}

/// The notes PeriHub 0.12 kept in the web view, handed over once. Entries it cannot read are left out.
#[tauri::command]
pub fn save_test_import(tests: tauri::State<'_, SaveTests>, list: Vec<serde_json::Value>) -> Result<(), String> {
    let list = list.into_iter().filter_map(|v| serde_json::from_value(v).ok()).collect();
    tests.restorer.import(list).map_err(|e| e.to_string())?;
    tests.wake(Duration::ZERO);
    Ok(())
}

/// The interface starts: it runs no test yet (flags left by an earlier one, after a reload, go), and it gets the
/// results kept while there was no window.
#[tauri::command]
pub fn save_test_window_open(tests: tauri::State<'_, SaveTests>) -> Vec<Outcome> {
    tests.restorer.window_closed();
    tests.wake(Duration::ZERO);
    tests.restorer.take_results()
}

/// The results not shown yet, after the save-test-results event.
#[tauri::command]
pub fn save_test_results(tests: tauri::State<'_, SaveTests>) -> Vec<Outcome> {
    tests.restorer.take_results()
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use super::*;

    /// One device with one value: what the test left on it, and how it answers.
    struct Fake {
        read_only: Cell<bool>,
        present: Cell<bool>,
        undo_waiting: Cell<bool>,
        value: Cell<u32>,
        /// Readings that fail before the device answers.
        read_fails: Cell<u32>,
        unreadable: Cell<bool>,
        restore_error: RefCell<Option<String>>,
        /// The write goes through, but the device keeps this value instead.
        keeps_instead: Cell<Option<u32>>,
        /// What a receiver's device shows when PeriHub stops setting a DPI.
        own_dpi: Cell<u32>,
        writes: RefCell<Vec<u32>>,
        keeps: Cell<u32>,
    }

    impl Fake {
        fn new(value: u32) -> Self {
            Self {
                read_only: Cell::new(false),
                present: Cell::new(true),
                undo_waiting: Cell::new(false),
                value: Cell::new(value),
                read_fails: Cell::new(0),
                unreadable: Cell::new(false),
                restore_error: RefCell::new(None),
                keeps_instead: Cell::new(None),
                own_dpi: Cell::new(800),
                writes: RefCell::new(Vec::new()),
                keeps: Cell::new(0),
            }
        }
    }

    impl Devices for Fake {
        fn read_only(&self) -> bool {
            self.read_only.get()
        }
        fn present(&self, _: &Change) -> bool {
            self.present.get()
        }
        fn undo_waiting(&self, _: &Change) -> bool {
            self.undo_waiting.get()
        }
        fn read(&self, _: &Change) -> Result<Option<u32>, String> {
            if self.read_fails.get() > 0 {
                self.read_fails.set(self.read_fails.get() - 1);
                return Err("the device did not respond in time".into());
            }
            Ok((!self.unreadable.get()).then(|| self.value.get()))
        }
        fn restore(&self, change: &Change, value: u32) -> Result<(), String> {
            if self.read_only.get() {
                return Err("Read-only mode is on".into());
            }
            if let Some(error) = self.restore_error.borrow().clone() {
                return Err(error);
            }
            self.writes.borrow_mut().push(value);
            let own = matches!(change, Change::LogitechReceiver { saved_dpi: None, .. });
            self.value.set(if own { self.own_dpi.get() } else { self.keeps_instead.get().unwrap_or(value) });
            Ok(())
        }
        fn keep(&self, _: &Change) -> Result<(), String> {
            self.keeps.set(self.keeps.get() + 1);
            Ok(())
        }
    }

    fn g502() -> Change {
        Change::LogitechMemory { product_id: 0xc08b, profile: 1, level: 1, experimental: false }
    }

    /// A G502 HERO whose test was cut short at 1650 DPI.
    fn note(change: Change) -> UnfinishedTest {
        UnfinishedTest { device: "G502 HERO".into(), change, from: 1600, to: 1650, at: 1 }
    }

    /// A restorer with a file of its own, empty.
    fn restorer(name: &str) -> Restorer {
        let dir = std::env::temp_dir().join(format!("perihub-save-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Restorer::load(dir.join(FILE))
    }

    fn noted(r: &Restorer) -> Vec<UnfinishedTest> {
        r.inner.lock().unwrap().tests.clone()
    }

    fn check(r: &Restorer, d: &Fake) -> Checked {
        r.check(d, &|_| {})
    }

    fn kinds(results: &[Outcome]) -> Vec<&'static str> {
        results
            .iter()
            .map(|o| match o {
                Outcome::Restored { .. } => "restored",
                Outcome::Already { .. } => "already",
                Outcome::Changed { .. } => "changed",
                Outcome::ReadOnly { .. } => "readOnly",
                Outcome::Failed { .. } => "failed",
            })
            .collect()
    }

    #[test]
    fn puts_the_old_value_back_reads_it_back_and_drops_the_note() {
        let r = restorer("restored");
        r.note(note(g502())).unwrap();
        assert!(r.path.exists());
        let d = Fake::new(1650);
        assert_eq!(check(&r, &d), Checked { reported: true, waiting: false });
        assert_eq!(*d.writes.borrow(), [1600]);
        assert_eq!(d.keeps.get(), 1);
        assert_eq!(r.take_results(), [Outcome::Restored { test: note(g502()), value: 1600 }]);
        assert!(noted(&r).is_empty());
        assert!(!r.path.exists());
        // Shown once, and done once.
        assert!(r.take_results().is_empty());
        assert_eq!(check(&r, &d), Checked::default());
        assert_eq!(d.writes.borrow().len(), 1);
    }

    #[test]
    fn writes_nothing_over_a_value_already_back_or_changed_since() {
        let r = restorer("already");
        r.note(note(g502())).unwrap();
        let d = Fake::new(1600);
        check(&r, &d);
        assert_eq!(r.take_results(), [Outcome::Already { test: note(g502()), value: 1600 }]);
        assert!(noted(&r).is_empty());

        r.note(note(g502())).unwrap();
        d.value.set(2400);
        check(&r, &d);
        assert_eq!(r.take_results(), [Outcome::Changed { test: note(g502()), value: 2400 }]);
        assert!(noted(&r).is_empty());
        assert!(d.writes.borrow().is_empty());
    }

    #[test]
    fn sends_nothing_in_read_only_mode_and_tries_again_once_it_is_off() {
        let r = restorer("read-only");
        r.note(note(g502())).unwrap();
        let d = Fake::new(1650);
        d.read_only.set(true);
        check(&r, &d);
        assert_eq!(kinds(&r.take_results()), ["readOnly"]);
        assert_eq!(noted(&r).len(), 1);
        // Said once, not at every change of the devices.
        check(&r, &d);
        assert!(r.take_results().is_empty());
        d.read_only.set(false);
        r.read_only_off();
        check(&r, &d);
        assert_eq!(kinds(&r.take_results()), ["restored"]);
        assert_eq!(*d.writes.borrow(), [1600]);
    }

    #[test]
    fn keeps_the_note_when_the_value_does_not_go_back_and_tries_again_when_the_device_is_back() {
        let r = restorer("failed");
        r.note(note(g502())).unwrap();
        let d = Fake::new(1650);
        *d.restore_error.borrow_mut() = Some("the mouse rejected the command: 0x05".into());
        check(&r, &d);
        let results = r.take_results();
        assert!(
            matches!(&results[..], [Outcome::Failed { error: Failure::Device { message }, .. }] if message.contains("rejected"))
        );
        assert_eq!(noted(&r).len(), 1);
        check(&r, &d);
        assert!(r.take_results().is_empty());
        // Unplugged and plugged back in.
        d.present.set(false);
        assert_eq!(check(&r, &d), Checked::default());
        d.present.set(true);
        *d.restore_error.borrow_mut() = None;
        check(&r, &d);
        assert_eq!(kinds(&r.take_results()), ["restored"]);
        assert!(noted(&r).is_empty());
    }

    #[test]
    fn says_what_the_device_reads_after_a_write_that_did_not_take() {
        let r = restorer("reads-back");
        r.note(note(g502())).unwrap();
        let d = Fake::new(1650);
        d.keeps_instead.set(Some(1700));
        check(&r, &d);
        assert_eq!(
            r.take_results(),
            [Outcome::Failed { test: note(g502()), error: Failure::ReadsBack { value: 1700 } }]
        );
        assert_eq!(noted(&r).len(), 1);
    }

    #[test]
    fn reads_a_device_that_just_came_back_a_few_times() {
        let d = Fake::new(1650);
        d.read_fails.set(3);
        let slept = Cell::new(0);
        let outcome = finish(&note(g502()), &d, &|_| slept.set(slept.get() + 1));
        assert_eq!(outcome, Outcome::Restored { test: note(g502()), value: 1600 });
        assert_eq!(slept.get(), 3);

        let d = Fake::new(1650);
        d.read_fails.set(TRIES);
        let outcome = finish(&note(g502()), &d, &|_| {});
        assert!(matches!(outcome, Outcome::Failed { error: Failure::Device { .. }, .. }));
        assert!(d.writes.borrow().is_empty());

        let d = Fake::new(1650);
        d.unreadable.set(true);
        assert_eq!(finish(&note(g502()), &d, &|_| {}), Outcome::Failed { test: note(g502()), error: Failure::NotRead });
    }

    #[test]
    fn leaves_a_device_to_the_test_running_on_it_until_it_ends() {
        let r = restorer("running");
        let d = Fake::new(1650);
        assert!(r.begin(&g502()));
        r.note(note(g502())).unwrap();
        assert_eq!(check(&r, &d), Checked { reported: false, waiting: true });
        assert!(d.writes.borrow().is_empty());
        // The test could not put its value back: it goes back once the test is over.
        r.end(&g502());
        check(&r, &d);
        assert_eq!(kinds(&r.take_results()), ["restored"]);
    }

    #[test]
    fn puts_the_value_back_when_the_window_is_gone_in_the_middle_of_a_test() {
        let r = restorer("window");
        let d = Fake::new(1650);
        assert!(r.begin(&g502()));
        r.note(note(g502())).unwrap();
        check(&r, &d);
        r.window_closed();
        assert_eq!(check(&r, &d), Checked { reported: true, waiting: false });
        assert_eq!(kinds(&r.take_results()), ["restored"]);
        assert_eq!(d.value.get(), 1600);
    }

    #[test]
    fn waits_for_the_core_s_own_undo() {
        let r = restorer("core-undo");
        r.note(note(g502())).unwrap();
        let d = Fake::new(1650);
        d.undo_waiting.set(true);
        assert_eq!(check(&r, &d), Checked { reported: false, waiting: true });
        assert!(d.writes.borrow().is_empty());
        d.undo_waiting.set(false);
        check(&r, &d);
        assert_eq!(kinds(&r.take_results()), ["restored"]);
    }

    #[test]
    fn a_second_test_does_not_start_on_a_device_with_a_note() {
        let r = restorer("blocked");
        r.note(note(g502())).unwrap();
        assert!(!r.begin(&g502()));
        let other = Change::G300 { profile: 1, level: 0 };
        assert!(r.begin(&other));
        r.drop_note(&g502()).unwrap();
        assert!(r.begin(&g502()));
    }

    #[test]
    fn a_new_note_on_a_device_tried_since_it_connected_is_tried_too() {
        let r = restorer("new-note");
        let d = Fake::new(1650);
        r.note(note(g502())).unwrap();
        check(&r, &d);
        assert_eq!(kinds(&r.take_results()), ["restored"]);
        // A second test, cut short while the device stayed connected.
        assert!(r.begin(&g502()));
        r.note(note(g502())).unwrap();
        d.value.set(1650);
        r.window_closed();
        check(&r, &d);
        assert_eq!(kinds(&r.take_results()), ["restored"]);
    }

    #[test]
    fn the_notes_are_kept_in_a_file_and_a_note_that_cannot_be_saved_is_refused() {
        let r = restorer("file");
        r.note(note(g502())).unwrap();
        assert_eq!(noted(&Restorer::load(r.path.clone())), [note(g502())]);
        // A folder where the file should be: it cannot be written.
        let blocked = r.path.parent().unwrap().join("blocked");
        std::fs::create_dir_all(blocked.join(FILE)).unwrap();
        let r = Restorer::load(blocked.join(FILE));
        assert!(r.note(note(g502())).is_err());
        assert!(noted(&r).is_empty());
        assert!(r.begin(&g502()));
    }

    #[test]
    fn takes_the_notes_of_the_interface_unless_there_is_one_for_the_device() {
        let r = restorer("import");
        // As PeriHub 0.12 kept them in the web view.
        let old: Vec<UnfinishedTest> = serde_json::from_str(
            r#"[{"device":"G502 HERO","family":"logitech-memory","change":{"family":"logitech-memory","productId":49291,"profile":1,"level":1,"experimental":false},"from":1600,"to":1650,"at":1},
                {"device":"Logitech G300","family":"g300","change":{"family":"g300","profile":1,"level":0},"from":500,"to":750,"at":2}]"#,
        )
        .unwrap();
        assert_eq!(old[0], note(g502()));
        let mine = UnfinishedTest { from: 800, to: 850, ..note(Change::G300 { profile: 1, level: 0 }) };
        r.note(mine.clone()).unwrap();
        r.import(old).unwrap();
        assert_eq!(noted(&r), [mine, note(g502())]);
    }

    #[test]
    fn gives_a_device_through_a_receiver_its_own_dpi_back() {
        let r = restorer("receiver");
        let change = Change::LogitechReceiver { receiver_id: 0xc548, slot: 1, saved_dpi: None };
        r.note(UnfinishedTest { from: 1000, to: 1050, ..note(change.clone()) }).unwrap();
        let d = Fake::new(1050);
        check(&r, &d);
        assert!(matches!(&r.take_results()[..], [Outcome::Restored { value: 800, .. }]));
        assert!(noted(&r).is_empty());
    }

    #[test]
    fn the_interface_reads_the_changes_and_results_as_save_test_ts_writes_them() {
        let change: Change = serde_json::from_str(
            r#"{"family":"peripheral","key":"0b05:195c","setting":"brightness","index":0,"save":true,"light":"Logo"}"#,
        )
        .unwrap();
        assert_eq!(
            change,
            Change::Peripheral {
                key: "0b05:195c".into(),
                setting: Setting::Brightness,
                index: 0,
                save: true,
                light: "Logo".into()
            }
        );
        let receiver: Change =
            serde_json::from_str(r#"{"family":"logitech-receiver","receiverId":50504,"slot":1,"savedDpi":null}"#)
                .unwrap();
        assert_eq!(receiver, Change::LogitechReceiver { receiver_id: 50504, slot: 1, saved_dpi: None });
        let lighting: Change = serde_json::from_str(r#"{"family":"keyboard-lighting","key":"046d:c336"}"#).unwrap();
        assert_eq!(lighting, Change::KeyboardLighting { key: "046d:c336".into() });
        // One test at a time on a keyboard, whichever of its settings it changes.
        assert_eq!(lighting.device(), "peripheral:046d:c336");
        let failed = Outcome::Failed { test: note(g502()), error: Failure::ReadsBack { value: 1700 } };
        let json = serde_json::to_value(&failed).unwrap();
        assert_eq!(json["kind"], "failed");
        assert_eq!(json["error"], serde_json::json!({ "why": "readsBack", "value": 1700 }));
        assert_eq!(json["test"]["change"]["productId"], 0xc08b);
        assert_eq!(serde_json::to_value(Outcome::ReadOnly { test: note(g502()) }).unwrap()["kind"], "readOnly");
    }
}
