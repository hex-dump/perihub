//! A save test of "Test my device" that did not finish: its old value goes back as soon as PeriHub runs and the
//! device is there, with or without a window. The interface notes each test before it writes (save_test_note) and
//! drops the note once the old value is back and read back; if PeriHub closes, crashes or loses its window in
//! between, the note stays in a file and this module puts the value back. The web view is gone while PeriHub sits in
//! the tray (window.rs), so the interface cannot do it: a G502 kept a test's DPI for 16 minutes, until the window was
//! opened. The core's own undo does not cover this either: the test keeps its change so that unplugging does not undo
//! it, and a confirmed memory format or a device through a receiver has no undo at all.
//!
//! A value goes back by itself only on the unit the test was made on. Two mice of one model have the same USB ids and
//! may hold the same value, so the note keeps which unit it was (its serial number, hashed, and its connection in this
//! run of PeriHub): on another unit, or one PeriHub cannot tell apart, nothing is written and the note stays, and the
//! interface offers to put the value back (save_test_restore) or to leave it (save_test_drop). The value is read,
//! compared and written in one request to the device's thread, so no other device can take its place in between.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use perihub_core::peripheral::PeripheralInfo;
use perihub_core::peripheral::task::PeripheralTask;
use perihub_core::worker::Worker;
use perihub_core::{DeviceStatus, Error};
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
/// A note older than this does not go back by itself: what the device holds may be the user's own choice by now.
const MAX_AGE_MS: u64 = 24 * 60 * 60 * 1000;
/// A note dated further in the future than this: the clock was changed, and its age is not known.
const MAX_AHEAD_MS: u64 = 5 * 60 * 1000;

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
    Polling,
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

/// Which unit a save test was made on, noted by PeriHub when the test notes its value (the interface does not send it;
/// what it sends is replaced). Kept in the file of the notes only: never logged, nor sent to the interface.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Unit {
    /// Its serial number, hashed (perihub_core::manager::unit_serial); None when it gives none that tells units apart.
    pub serial: Option<String>,
    pub firmware: Option<String>,
    /// The active profile the change went to, on a device whose changes go to the active profile.
    pub profile: Option<u8>,
    /// The thread of its connection (Worker::id): in the same run of PeriHub, the same unit, not unplugged since.
    pub connection: Option<u64>,
    /// The run of PeriHub that noted it (boot()): a connection means nothing in another run.
    pub boot: Option<String>,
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
    /// Which unit. Missing from the notes of PeriHub 0.14.1 and older, which never go back by themselves.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<Unit>,
}

/// The note as the interface gets it: without the unit, whose serial number stays in the file of the notes.
fn shown<S: serde::Serializer>(test: &UnfinishedTest, serializer: S) -> Result<S::Ok, S::Error> {
    UnfinishedTest { unit: None, ..test.clone() }.serialize(serializer)
}

/// What became of an unfinished test, kept until the interface shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Outcome {
    /// Put back and read back. `own`: a device through a receiver that PeriHub set no DPI on before the test was given
    /// its own DPI back, and `value` is that DPI as read, which may differ from the one before the test.
    Restored {
        #[serde(serialize_with = "shown")]
        test: UnfinishedTest,
        value: u32,
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        own: bool,
    },
    /// Already back: nothing sent.
    Already {
        #[serde(serialize_with = "shown")]
        test: UnfinishedTest,
        value: u32,
    },
    /// Changed since by the user: left alone.
    Changed {
        #[serde(serialize_with = "shown")]
        test: UnfinishedTest,
        value: u32,
    },
    /// Read-only mode is on: nothing sent, the note stays.
    ReadOnly {
        #[serde(serialize_with = "shown")]
        test: UnfinishedTest,
    },
    /// Not put back: the note stays, and it is tried again the next time the device is there. `held`: nothing was
    /// sent because PeriHub cannot tell that the device there is the unit of the test; the interface may offer to put
    /// the value back (save_test_restore) or to leave it (save_test_drop). An older interface shows `error`.
    Failed {
        #[serde(serialize_with = "shown")]
        test: UnfinishedTest,
        error: Failure,
        #[serde(skip_serializing_if = "Option::is_none")]
        held: Option<Held>,
    },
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

/// A value not put back by itself, as the unit there may not be the one of the test.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Held {
    pub reason: Reason,
    /// What the device there reads now, if it was read.
    pub value: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Reason {
    /// Its serial number is another unit's.
    OtherUnit,
    /// PeriHub cannot tell: no serial number and another connection (or another run of PeriHub), another firmware, or
    /// a note from an older PeriHub.
    Unconfirmed,
    /// The note is more than a day old, or dated in the future.
    Expired,
    /// The device is on another profile than the one the test changed.
    Profile,
}

impl Reason {
    /// For the interfaces that do not know `held` yet.
    fn message(self) -> &'static str {
        match self {
            Reason::OtherUnit => "another device of the same model is connected: nothing was put back automatically",
            Reason::Unconfirmed => {
                "PeriHub cannot tell that this is the device the test was made on: nothing was put back automatically"
            }
            Reason::Expired => "the test was cut short more than a day ago: nothing was put back automatically",
            Reason::Profile => {
                "the device is on another profile than during the test: nothing was put back automatically"
            }
        }
    }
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

/// This run of PeriHub and the time: what a note's unit and age are checked against.
#[derive(Debug, Clone)]
pub struct Now {
    pub boot: String,
    /// Milliseconds since 1970.
    pub ms: u64,
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

/// This run of PeriHub: a value no other run has, so that the connection of a note made before a restart (the ids of
/// the device threads start again from 1) is never taken for one of now.
fn boot() -> &'static str {
    static BOOT: OnceLock<String> = OnceLock::new();
    BOOT.get_or_init(|| {
        use std::hash::{BuildHasher, Hasher};
        // Keys the system's random source gave this process, with the time and the process id.
        let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
        hasher.write_u128(SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos()));
        hasher.write_u32(std::process::id());
        format!("{:016x}", hasher.finish())
    })
}

/// Among two units of one model connected at once, the one of the note: its connection in this run of PeriHub, else
/// its serial number.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Wanted {
    pub connection: Option<u64>,
    pub serial: Option<String>,
}

impl Wanted {
    fn of(test: &UnfinishedTest, now: &Now) -> Self {
        let Some(unit) = &test.unit else { return Self::default() };
        let this_run = unit.boot.as_deref() == Some(now.boot.as_str());
        Self { connection: unit.connection.filter(|_| this_run), serial: unit.serial.clone() }
    }

    /// Which of `units` (connection, hashed serial number) to look at: the wanted one if it is there, else the first.
    pub fn pick(&self, units: &[(u64, Option<String>)]) -> Option<usize> {
        let by_connection = self.connection.and_then(|c| units.iter().position(|(id, _)| *id == c));
        let by_serial = || self.serial.as_ref().and_then(|s| units.iter().position(|(_, u)| u.as_ref() == Some(s)));
        by_connection.or_else(by_serial).or((!units.is_empty()).then_some(0))
    }
}

/// Whether the old value of `test` may go back by itself on the unit `seen`: only on the unit of the test, the same
/// connection in this run of PeriHub or the same serial number with the same firmware, on the same profile, within a
/// day of the test.
fn decide(test: &UnfinishedTest, seen: &Unit, now: &Now) -> Result<(), Reason> {
    let noted = test.unit.as_ref();
    if let Some((a, b)) = noted.and_then(|n| n.serial.as_ref()).zip(seen.serial.as_ref())
        && a != b
    {
        return Err(Reason::OtherUnit);
    }
    if now.ms.saturating_sub(test.at) > MAX_AGE_MS || test.at.saturating_sub(now.ms) > MAX_AHEAD_MS {
        return Err(Reason::Expired);
    }
    let Some(noted) = noted else { return Err(Reason::Unconfirmed) };
    let same_connection = noted.boot.as_deref() == Some(now.boot.as_str())
        && noted.connection.is_some()
        && noted.connection == seen.connection;
    let same_serial = noted.serial.is_some() && noted.serial == seen.serial && noted.firmware == seen.firmware;
    if !same_connection && !same_serial {
        return Err(Reason::Unconfirmed);
    }
    same_profile(test, seen)
}

/// The device is on the profile the test changed, where that profile is the active one.
fn same_profile(test: &UnfinishedTest, seen: &Unit) -> Result<(), Reason> {
    match test.unit.as_ref().and_then(|u| u.profile) {
        Some(profile) if seen.profile != Some(profile) => Err(Reason::Profile),
        _ => Ok(()),
    }
}

/// Which unit a change would be made on now, and its value there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seen {
    /// Without `boot`, which the restorer knows.
    pub unit: Unit,
    /// None when the device does not report it.
    pub value: Option<u32>,
}

/// Where an old value may be written: only on this connection, and on this profile if it is the active one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Guard {
    pub connection: u64,
    pub profile: Option<u8>,
}

/// What a request that puts a value back did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Put {
    /// Written, kept, and read back: what the device reads now (None: not reported).
    Written(Option<u32>),
    /// Nothing written: the device does not read the test's value, but this (None: not reported).
    NotWritten(Option<u32>),
    /// Nothing written: the connection is gone (unplugged, or another device in its place).
    Gone,
    /// Nothing written: the device is on another profile.
    OtherProfile,
}

/// What the restore needs of the devices: the real ones (Connected), or a fake in the tests.
pub trait Devices {
    fn read_only(&self) -> bool;
    /// The connections the change can be made on now (Worker::id), one per unit: none when the device is not there.
    fn connections(&self, change: &Change) -> Vec<u64>;
    /// The core waits to undo a change of its own on this device: that undo comes first.
    fn undo_waiting(&self, change: &Change) -> bool;
    /// Which unit a change would be made on now, from what PeriHub already knows of it (nothing is read from the
    /// device): the first unit of the model, as the device's page and the save test use.
    fn unit(&self, change: &Change) -> Result<Unit, String>;
    /// In one request to the device's thread: which unit (the one `wanted` names if it is there) and the value the
    /// change is made to, read now.
    fn look(&self, change: &Change, wanted: &Wanted) -> Result<Seen, String>;
    /// In one request to the thread of `on.connection`, so that no other device can take its place in between: reads
    /// the value again and, only if it is `to`, writes `from` the way the device's page and the save test do, keeps it
    /// (stops the core's 15-second undo of the write, where there is one) and reads it back.
    fn put_back(&self, change: &Change, on: Guard, from: u32, to: u32) -> Result<Put, String>;
}

/// Puts the old value of an unfinished test back and reads it back, as the save test does when it puts its value
/// back. Only on the unit of the test (see decide) and over the value the test wrote: a value changed since is left
/// alone. Nothing is sent in read-only mode.
pub fn finish(test: &UnfinishedTest, devices: &dyn Devices, sleep: &dyn Fn(Duration), now: &Now) -> Outcome {
    settle(test, devices, sleep, now, false)
}

/// finish, or with `asked` the user's own choice to put the value back on the unit there now, whichever it is: then
/// only the profile is checked.
fn settle(test: &UnfinishedTest, devices: &dyn Devices, sleep: &dyn Fn(Duration), now: &Now, asked: bool) -> Outcome {
    if devices.read_only() {
        return Outcome::ReadOnly { test: test.clone() };
    }
    let change = &test.change;
    let wanted = Wanted::of(test, now);
    // A device that just came back may need a moment before it answers its first reading.
    let look = || -> Result<Seen, Failure> {
        let mut tries = 1;
        loop {
            let failure = match devices.look(change, &wanted) {
                Ok(seen) => return Ok(seen),
                Err(message) => Failure::Device { message },
            };
            if tries >= TRIES {
                return Err(failure);
            }
            tries += 1;
            sleep(Duration::from_secs(1));
        }
    };
    let failed = |error| Outcome::Failed { test: test.clone(), error, held: None };
    let held = |reason: Reason, value| Outcome::Failed {
        test: test.clone(),
        error: Failure::Device { message: reason.message().to_string() },
        held: Some(Held { reason, value }),
    };
    let seen = match look() {
        Ok(seen) => seen,
        Err(error) => return failed(error),
    };
    let allowed = if asked { same_profile(test, &seen.unit) } else { decide(test, &seen.unit, now) };
    if let Err(reason) = allowed {
        return held(reason, seen.value);
    }
    let Some(value) = seen.value else { return failed(Failure::NotRead) };
    let left = |value| {
        if value == test.from {
            Outcome::Already { test: test.clone(), value }
        } else {
            Outcome::Changed { test: test.clone(), value }
        }
    };
    if value != test.to {
        return left(value);
    }
    let Some(connection) = seen.unit.connection else { return held(Reason::Unconfirmed, Some(value)) };
    let guard = Guard { connection, profile: test.unit.as_ref().and_then(|u| u.profile) };
    let back = match devices.put_back(change, guard, test.from, test.to) {
        Err(message) => return failed(Failure::Device { message }),
        Ok(Put::Gone) => return held(Reason::Unconfirmed, None),
        Ok(Put::OtherProfile) => return held(Reason::Profile, None),
        Ok(Put::NotWritten(Some(value))) => return left(value),
        Ok(Put::NotWritten(None) | Put::Written(None)) => return failed(Failure::NotRead),
        Ok(Put::Written(Some(back))) => back,
    };
    // A device PeriHub set no DPI on before the test has its own back (as in the test's restored check).
    let own = matches!(change, Change::LogitechReceiver { saved_dpi: None, .. });
    if back != test.from && !own {
        return failed(Failure::ReadsBack { value: back });
    }
    Outcome::Restored { test: test.clone(), value: back, own }
}

#[derive(Default)]
struct Inner {
    tests: Vec<UnfinishedTest>,
    /// Devices a save test runs on in the window: the test puts its own value back.
    running: HashSet<String>,
    /// The devices whose value goes back now: no test starts on them meanwhile, and they are not put back twice.
    restoring: HashSet<String>,
    /// The connections of each device tried since they connected: not again until the device is unplugged, another
    /// unit of it connects, or read-only mode is turned off.
    tried: HashMap<String, HashSet<u64>>,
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
    /// This run of PeriHub (boot()).
    boot: String,
    inner: Mutex<Inner>,
}

impl Restorer {
    /// The notes of the file; none if there is no file or it cannot be read.
    pub fn load(path: PathBuf) -> Self {
        Self::load_in(path, boot().to_string())
    }

    /// load, in the run of PeriHub `boot`.
    fn load_in(path: PathBuf, boot: String) -> Self {
        let tests = match std::fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|e| {
                // The file's name, not its path: the path holds the user's name on Windows.
                log::warn!("cannot read {FILE}: {e}");
                Vec::new()
            }),
            Err(_) => Vec::new(),
        };
        Self { path, boot, inner: Mutex::new(Inner { tests, ..Inner::default() }) }
    }

    fn now(&self) -> Now {
        Now { boot: self.boot.clone(), ms: now_ms() }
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
        if inner.restoring.contains(&device) || inner.tests.iter().any(|t| t.change.device() == device) {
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

    /// Noted before each write of a test, replacing the device's earlier note, with the unit the test writes to
    /// (whatever unit the interface named). An error means the test writes nothing.
    pub fn note(&self, test: UnfinishedTest, devices: &dyn Devices) -> std::io::Result<()> {
        let unit = devices.unit(&test.change).map_err(std::io::Error::other)?;
        let test = UnfinishedTest { unit: Some(Unit { boot: Some(self.boot.clone()), ..unit }), ..test };
        self.update(|inner| {
            let device = test.change.device();
            // A new note is tried again, even on a device tried since it connected.
            inner.tried.remove(&device);
            inner.tests.retain(|t| t.change.device() != device);
            inner.tests.push(test);
        })
    }

    /// The old value is back and read back, or the user leaves it.
    pub fn drop_note(&self, change: &Change) -> std::io::Result<()> {
        let device = change.device();
        self.update(|inner| inner.tests.retain(|t| t.change.device() != device))
    }

    /// The notes an older PeriHub kept in the interface: each one is taken unless there is one for its device. They
    /// never name a unit (one that does is not believed), so they do not go back by themselves.
    pub fn import(&self, tests: Vec<UnfinishedTest>) -> std::io::Result<()> {
        self.update(|inner| {
            for test in tests {
                let device = test.change.device();
                if !inner.tests.iter().any(|t| t.change.device() == device) {
                    inner.tried.remove(&device);
                    inner.tests.push(UnfinishedTest { unit: None, ..test });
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

    /// Takes a note out once its old value is back, or left alone by the user, on the unit of the test. Kept if it
    /// cannot be saved.
    fn settled(&self, inner: &mut Inner, test: &UnfinishedTest) {
        let before = inner.tests.clone();
        inner.tests.retain(|t| t != test);
        if let Err(e) = Self::save(&self.path, &inner.tests) {
            log::warn!("cannot save {FILE}: {e}");
            inner.tests = before;
        }
    }

    /// Puts back the old values of the noted tests whose device is there. Each connection of a device is tried once
    /// (and again when read-only mode is turned off); not while a test runs on it in the window, and not while the core
    /// still has an undo of its own to make on it. The lock is not held while the device is written, so the
    /// interface's commands do not wait for it.
    pub fn check(&self, devices: &dyn Devices, sleep: &dyn Fn(Duration)) -> Checked {
        let mut checked = Checked::default();
        let tests = {
            let mut inner = self.inner.lock().unwrap();
            let tests = inner.tests.clone();
            for test in &tests {
                if devices.connections(&test.change).is_empty() {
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
                if lighting || !inner.tests.contains(&test) {
                    continue;
                }
                let connections = devices.connections(&test.change);
                let tried = inner.tried.get(&device).is_some_and(|t| connections.iter().all(|c| t.contains(c)));
                if connections.is_empty() || tried {
                    continue;
                }
                if inner.running.contains(&device)
                    || inner.restoring.contains(&device)
                    || devices.undo_waiting(&test.change)
                {
                    checked.waiting = true;
                    continue;
                }
                inner.tried.entry(device.clone()).or_default().extend(connections);
                inner.restoring.insert(device.clone());
            }
            let outcome = finish(&test, devices, sleep, &self.now());
            outcome.log();
            let mut inner = self.inner.lock().unwrap();
            inner.restoring.remove(&device);
            if outcome.settles() {
                self.settled(&mut inner, &test);
            }
            inner.results.push(outcome);
            let extra = inner.results.len().saturating_sub(KEPT_RESULTS);
            inner.results.drain(..extra);
            checked.reported = true;
        }
        checked
    }

    /// The user asks for the old value of the device's note to go back now, on the unit connected now, after PeriHub
    /// held it back (see Held): read, compared with the value the test wrote, and written in one request to the
    /// device, never in read-only mode and never onto another profile. The note goes only once the old value reads
    /// back; a value changed since is left alone, and so is the note.
    pub fn restore(&self, change: &Change, devices: &dyn Devices, sleep: &dyn Fn(Duration)) -> Result<Outcome, String> {
        let device = change.device();
        let busy = devices.undo_waiting(change);
        let test = {
            let mut inner = self.inner.lock().unwrap();
            let test = inner
                .tests
                .iter()
                .find(|t| t.change.device() == device)
                .cloned()
                .ok_or("there is no unfinished save test on this device")?;
            if inner.running.contains(&device) || inner.restoring.contains(&device) || busy {
                return Err("PeriHub is still busy with this device: try again in a moment".into());
            }
            inner.restoring.insert(device.clone());
            test
        };
        let outcome = settle(&test, devices, sleep, &self.now(), true);
        outcome.log();
        let mut inner = self.inner.lock().unwrap();
        inner.restoring.remove(&device);
        if matches!(outcome, Outcome::Restored { .. } | Outcome::Already { .. }) {
            self.settled(&mut inner, &test);
        }
        Ok(outcome)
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

/// The firmware a Logitech device reports, as one line.
fn firmware_text(versions: impl IntoIterator<Item = String>) -> Option<String> {
    let line = versions.into_iter().collect::<Vec<_>>().join(", ");
    (!line.is_empty()).then_some(line)
}

/// The unit of a device behind a Logitech receiver: its unit id (0x0003), hashed, tells it from another device paired
/// to the same slot since.
fn receiver_serial(receiver_id: u16, wireless_id: Option<u16>, unit_id: Option<[u8; 4]>) -> Option<String> {
    let unit: String = unit_id?.iter().map(|b| format!("{b:02x}")).collect();
    perihub_core::manager::unit_serial(0x046d, wireless_id.unwrap_or(receiver_id), Some(&unit))
}

/// The value a Peripheral change is made to.
fn peripheral_value(info: &PeripheralInfo, setting: Setting, index: usize) -> Option<u32> {
    match setting {
        Setting::Dpi => info.settings.dpi_levels.get(index).map(|&d| u32::from(d)),
        Setting::Brightness => info.settings.leds.get(index).and_then(|l| l.brightness).map(u32::from),
        Setting::Polling => info.settings.polling_hz.map(u32::from),
    }
}

/// A mouse whose memory PeriHub can write, but not on the connection it has now: format 10 through the receiver of a
/// model nobody has saved to in it (issue #490). For a note it is not there yet: its value goes back once the USB cable
/// is connected, and trying before only reports a failure. A mouse in a format PeriHub cannot write at all is tried, and
/// the interface says why it failed.
fn waits_for_cable(writable: bool, writable_format: bool) -> bool {
    writable_format && !writable
}

impl Connected<'_> {
    /// Keeps the page in step with what a device of another brand shows: only for the first unit of its model, the
    /// one its page shows.
    fn show(&self, key: &str, worker: &Worker<PeripheralTask>, info: &PeripheralInfo) {
        if self.state.manager.peripheral(key).is_ok_and(|first| first.same(worker)) {
            crate::commands::peripheral_changed(self.app, info);
        }
    }
}

impl Devices for Connected<'_> {
    fn read_only(&self) -> bool {
        perihub_core::writes::read_only()
    }

    fn connections(&self, change: &Change) -> Vec<u64> {
        let (s, manager) = (&self.status, &self.state.manager);
        let id = |worker: Option<u64>| worker.into_iter().collect::<Vec<_>>();
        match change {
            Change::LogitechMemory { product_id, .. } => {
                let there = s
                    .mouse
                    .as_ref()
                    .is_some_and(|m| m.product_id == *product_id && !waits_for_cable(m.writable, m.writable_format));
                if there { id(manager.mouse().ok().map(|w| w.id())) } else { Vec::new() }
            }
            Change::G300 { .. } => id(manager.g300().ok().map(|w| w.id())),
            Change::Peripheral { key, .. } => manager.peripherals_with_key(key).iter().map(Worker::id).collect(),
            Change::LogitechReceiver { receiver_id, slot, .. } => {
                let present = s.receivers.iter().any(|r| {
                    r.product_id == *receiver_id
                        && r.open_slots.contains(slot)
                        && r.unsupported.iter().any(|d| d.slot == *slot)
                });
                if present { id(manager.logitech(*receiver_id, *slot).ok().map(|w| w.id())) } else { Vec::new() }
            }
            Change::Corsair { .. } | Change::KeyboardLighting { .. } => Vec::new(),
        }
    }

    fn undo_waiting(&self, change: &Change) -> bool {
        // A request that did not respond in time still runs on the device, and every request to it is refused
        // until it ends: the check looks again soon instead of failing now and waiting for the device to be
        // plugged in again.
        let manager = &self.state.manager;
        let in_doubt = match change {
            Change::LogitechMemory { .. } => manager.mouse().is_ok_and(|w| w.in_doubt()),
            Change::G300 { .. } => manager.g300().is_ok_and(|w| w.in_doubt()),
            // Every unit of the model: the one the note is about may not be the first.
            Change::Peripheral { key, .. } => manager.peripherals_with_key(key).iter().any(|w| w.in_doubt()),
            Change::LogitechReceiver { receiver_id, slot, .. } => {
                manager.logitech(*receiver_id, *slot).is_ok_and(|w| w.in_doubt())
            }
            Change::Corsair { .. } | Change::KeyboardLighting { .. } => false,
        };
        if in_doubt {
            return true;
        }
        let s = &self.status;
        match change {
            Change::LogitechMemory { .. } => s.mouse.as_ref().is_some_and(|m| m.pending_undo),
            Change::G300 { .. } => s.g300.as_ref().is_some_and(|g| g.pending_undo),
            Change::Peripheral { key, .. } => s.peripherals.iter().any(|p| &p.key == key && p.pending_undo),
            Change::LogitechReceiver { .. } | Change::Corsair { .. } | Change::KeyboardLighting { .. } => false,
        }
    }

    fn unit(&self, change: &Change) -> Result<Unit, String> {
        let manager = &self.state.manager;
        let unit = |connection: u64, firmware, profile| Unit {
            serial: manager.serial_of(connection),
            firmware,
            profile,
            connection: Some(connection),
            boot: None,
        };
        match change.clone() {
            Change::LogitechMemory { product_id, .. } => {
                let mouse = manager.mouse().map_err(text)?;
                let (id, firmware) = mouse
                    .call(|m| Ok((m.info.product_id, firmware_text(m.info.firmware.iter().map(|f| f.label())))))
                    .map_err(text)?;
                if id != product_id {
                    return Err("the mouse connected now is another model".into());
                }
                Ok(unit(mouse.id(), firmware, None))
            }
            Change::G300 { .. } => Ok(unit(manager.g300().map_err(text)?.id(), None, None)),
            Change::Peripheral { key, .. } => {
                let worker = manager.peripheral(&key).map_err(text)?;
                let (firmware, profile) =
                    worker.call(|p| Ok((p.info.firmware.clone(), p.info.active_profile))).map_err(text)?;
                Ok(unit(worker.id(), firmware, profile))
            }
            Change::LogitechReceiver { receiver_id, slot, .. } => {
                let device = manager.logitech(receiver_id, slot).map_err(text)?;
                let (serial, firmware) = device
                    .call(move |d| {
                        let it = &d.device;
                        Ok((
                            receiver_serial(receiver_id, it.wireless_id, it.unit_id),
                            firmware_text(it.firmware.clone()),
                        ))
                    })
                    .map_err(text)?;
                Ok(Unit { serial, ..unit(device.id(), firmware, None) })
            }
            Change::Corsair { .. } | Change::KeyboardLighting { .. } => Err("the lighting is not noted".to_string()),
        }
    }

    fn look(&self, change: &Change, wanted: &Wanted) -> Result<Seen, String> {
        let manager = &self.state.manager;
        let unit = |connection: u64, firmware, profile| Unit {
            serial: manager.serial_of(connection),
            firmware,
            profile,
            connection: Some(connection),
            boot: None,
        };
        match change.clone() {
            Change::LogitechMemory { product_id, profile, level, .. } => {
                let mouse = manager.mouse().map_err(text)?;
                let (id, firmware, state) = mouse
                    .call(|m| {
                        let firmware = firmware_text(m.info.firmware.iter().map(|f| f.label()));
                        Ok((m.info.product_id, firmware, m.state()?))
                    })
                    .map_err(text)?;
                if id != product_id {
                    return Err("the mouse connected now is another model".into());
                }
                let p = state
                    .profiles
                    .iter()
                    .find(|p| p.number == profile)
                    .ok_or_else(|| gone("profile", profile.into()))?;
                let value = p.settings.dpi_levels.get(level).map(|&d| u32::from(d));
                Ok(Seen { unit: unit(mouse.id(), firmware, None), value })
            }
            Change::G300 { profile, level } => {
                let g300 = manager.g300().map_err(text)?;
                let info = g300.call(|g| g.info()).map_err(text)?;
                let p = info
                    .profiles
                    .get(usize::from(profile).wrapping_sub(1))
                    .ok_or_else(|| gone("profile", profile.into()))?;
                Ok(Seen { unit: unit(g300.id(), None, None), value: p.dpi_levels.get(level).map(|&d| u32::from(d)) })
            }
            Change::Peripheral { key, setting, index, .. } => {
                let workers = manager.peripherals_with_key(&key);
                let units: Vec<_> = workers.iter().map(|w| (w.id(), manager.serial_of(w.id()))).collect();
                let worker = wanted.pick(&units).map(|i| &workers[i]).ok_or_else(|| text(Error::NotConnected))?;
                let info = worker.call(|p| p.info()).map_err(text)?;
                self.show(&key, worker, &info);
                let value = peripheral_value(&info, setting, index);
                Ok(Seen { unit: unit(worker.id(), info.firmware, info.active_profile), value })
            }
            Change::LogitechReceiver { receiver_id, slot, .. } => {
                let device = manager.logitech(receiver_id, slot).map_err(text)?;
                let (serial, firmware, value) = device
                    .call(move |d| {
                        let it = &d.device;
                        let serial = receiver_serial(receiver_id, it.wireless_id, it.unit_id);
                        let firmware = firmware_text(it.firmware.clone());
                        Ok((serial, firmware, d.live()?.dpi.map(u32::from)))
                    })
                    .map_err(text)?;
                Ok(Seen { unit: Unit { serial, ..unit(device.id(), firmware, None) }, value })
            }
            Change::Corsair { .. } | Change::KeyboardLighting { .. } => {
                Err("the lighting is not read here".to_string())
            }
        }
    }

    fn put_back(&self, change: &Change, on: Guard, from: u32, to: u32) -> Result<Put, String> {
        let manager = &self.state.manager;
        match change.clone() {
            // As the save test: the profile read now, with one DPI level changed, saved like the mouse page saves it.
            // Kept in any case: the mouse's format may be experimental now even if it was not during the test, and
            // keeping a save that has no undo does nothing.
            Change::LogitechMemory { profile, level, .. } => {
                let value = dpi(from)?;
                let mouse = manager.mouse().map_err(text)?;
                if mouse.id() != on.connection {
                    return Ok(Put::Gone);
                }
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
                        if u32::from(*slot) != to {
                            return Ok(Ok(Put::NotWritten(Some(u32::from(*slot)))));
                        }
                        *slot = value;
                        m.save_profile(profile, &settings)?;
                        m.keep_changes();
                        let state = m.state()?;
                        let back = state.profiles.iter().find(|p| p.number == profile);
                        Ok(Ok(Put::Written(back.and_then(|p| p.settings.dpi_levels.get(level)).map(|&d| d.into()))))
                    })
                    .map_err(text)?
            }
            // The same settings as the G300 page's editor starts from, with one DPI level changed.
            Change::G300 { profile, level } => {
                let value = dpi(from)?;
                let g300 = manager.g300().map_err(text)?;
                if g300.id() != on.connection {
                    return Ok(Put::Gone);
                }
                let index = usize::from(profile).wrapping_sub(1);
                g300.call(move |g| {
                    let info = g.info()?;
                    let Some(p) = info.profiles.get(index) else {
                        return Ok(Err(gone("profile", profile.into())));
                    };
                    let now = p.dpi_levels.get(level).map(|&d| u32::from(d));
                    if now != Some(to) {
                        return Ok(Ok(Put::NotWritten(now)));
                    }
                    let mut settings = p.settings();
                    let Some(slot) = settings.dpi_levels.get_mut(level) else {
                        return Ok(Err(gone("level", level + 1)));
                    };
                    *slot = value;
                    g.save(profile, &settings)?;
                    g.keep_changes();
                    let info = g.info()?;
                    let back = info.profiles.get(index).and_then(|p| p.dpi_levels.get(level)).map(|&d| d.into());
                    Ok(Ok(Put::Written(back)))
                })
                .map_err(text)?
            }
            // As peripheral_change from the device's page: its settings read now, with one value changed, on the
            // profile of the test.
            Change::Peripheral { key, setting, index, save, .. } => {
                let Some(worker) = manager.peripherals_with_key(&key).into_iter().find(|w| w.id() == on.connection)
                else {
                    return Ok(Put::Gone);
                };
                let result = worker.call(move |p| {
                    let info = p.info()?;
                    if on.profile.is_some() && info.active_profile != on.profile {
                        return Ok(Ok(Put::OtherProfile));
                    }
                    let now = peripheral_value(&info, setting, index);
                    if now != Some(to) {
                        return Ok(Ok(Put::NotWritten(now)));
                    }
                    let mut wanted = info.settings.clone();
                    let set = match setting {
                        Setting::Dpi => {
                            wanted.dpi_levels.get_mut(index).zip(u16::try_from(from).ok()).map(|(d, v)| *d = v)
                        }
                        Setting::Brightness => {
                            wanted.leds.get_mut(index).zip(u8::try_from(from).ok()).map(|(l, v)| l.brightness = Some(v))
                        }
                        Setting::Polling => u16::try_from(from).ok().map(|v| wanted.polling_hz = Some(v)),
                    };
                    if set.is_none() {
                        return Ok(Err(gone("setting", index + 1)));
                    }
                    let after = p.change(&wanted, save, info.active_profile)?;
                    p.keep_changes();
                    Ok(Ok(Put::Written(peripheral_value(&after, setting, index))))
                });
                // Also after an error: the change may have been undone, and what the device shows changed.
                if let Ok(info) = worker.call(|p| Ok(p.info.clone())) {
                    self.show(&key, &worker, &info);
                }
                result.map_err(text)?
            }
            // PeriHub set no DPI before the test: it stops setting one, and the device has its own back.
            Change::LogitechReceiver { receiver_id, slot, saved_dpi } => {
                let value = saved_dpi.map(|_| dpi(from)).transpose()?;
                let device = manager.logitech(receiver_id, slot).map_err(text)?;
                if device.id() != on.connection {
                    return Ok(Put::Gone);
                }
                let (put, saved) = device
                    .call(move |d| {
                        let now = d.live()?.dpi.map(u32::from);
                        if now != Some(to) {
                            return Ok((Put::NotWritten(now), None));
                        }
                        let (key, kept) = match value {
                            None => (d.reset_dpi()?, None),
                            Some(value) => (d.set_dpi(value)?, Some(value)),
                        };
                        Ok((Put::Written(d.live()?.dpi.map(u32::from)), Some((key, kept))))
                    })
                    .map_err(text)?;
                if let Some((key, kept)) = saved {
                    crate::commands::save_logitech_dpi(self.state, key, kept)?;
                }
                Ok(put)
            }
            Change::Corsair { .. } | Change::KeyboardLighting { .. } => {
                Err("the lighting is not put back here".to_string())
            }
        }
    }
}

/// Runs `f` on a thread of its own with the devices PeriHub has open, as it waits for them: never on the thread of
/// the window.
async fn with_devices<T: Send + 'static>(
    app: AppHandle,
    f: impl FnOnce(&AppHandle, &Connected) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.try_state::<AppState>().ok_or("PeriHub is still starting")?;
        let devices = Connected { app: &app, state: &state, status: state.manager.status() };
        f(&app, &devices)
    })
    .await
    .map_err(|e| e.to_string())?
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

/// Notes a test before it writes, with the unit it writes to; an error means the test writes nothing.
#[tauri::command]
pub async fn save_test_note(app: AppHandle, test: UnfinishedTest) -> Result<(), String> {
    with_devices(app, move |app, devices| {
        let tests = app.state::<SaveTests>();
        tests.restorer.note(test, devices).map_err(|e| format!("cannot note the value to put back: {e}"))
    })
    .await
}

/// The old value is back and read back, or the user leaves the value of a test PeriHub held back as it is.
#[tauri::command]
pub fn save_test_drop(tests: tauri::State<'_, SaveTests>, change: Change) -> Result<(), String> {
    tests.restorer.drop_note(&change).map_err(|e| e.to_string())
}

/// The user puts the old value of a test PeriHub held back (Held) back on the device connected now.
#[tauri::command]
pub async fn save_test_restore(app: AppHandle, change: Change) -> Result<Outcome, String> {
    with_devices(app, move |app, devices| {
        app.state::<SaveTests>().restorer.restore(&change, devices, &std::thread::sleep)
    })
    .await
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

    /// One device with one value: what the test left on it, which unit it is, and how it answers.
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
        /// The unit there now (without boot): its connection, hashed serial number, firmware and active profile.
        unit: RefCell<Unit>,
        /// What the unit becomes right after it is read: another unit in its place, or another profile.
        after_look: RefCell<Option<Unit>>,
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
                unit: RefCell::new(Unit { connection: Some(1), ..Unit::default() }),
                after_look: RefCell::new(None),
            }
        }

        /// Another unit, or the same one plugged in again: a new connection.
        fn plug(&self, connection: u64, serial: Option<&str>, value: u32) {
            let mut unit = self.unit.borrow_mut();
            unit.connection = Some(connection);
            unit.serial = serial.map(str::to_string);
            self.value.set(value);
            self.present.set(true);
        }

        fn readable(&self) -> Option<u32> {
            (!self.unreadable.get()).then(|| self.value.get())
        }
    }

    impl Devices for Fake {
        fn read_only(&self) -> bool {
            self.read_only.get()
        }
        fn connections(&self, _: &Change) -> Vec<u64> {
            if self.present.get() { self.unit.borrow().connection.into_iter().collect() } else { Vec::new() }
        }
        fn undo_waiting(&self, _: &Change) -> bool {
            self.undo_waiting.get()
        }
        fn unit(&self, _: &Change) -> Result<Unit, String> {
            if !self.present.get() {
                return Err("device not connected".into());
            }
            Ok(self.unit.borrow().clone())
        }
        fn look(&self, _: &Change, _: &Wanted) -> Result<Seen, String> {
            if self.read_fails.get() > 0 {
                self.read_fails.set(self.read_fails.get() - 1);
                return Err("the device did not respond in time".into());
            }
            let seen = Seen { unit: self.unit.borrow().clone(), value: self.readable() };
            if let Some(next) = self.after_look.borrow_mut().take() {
                *self.unit.borrow_mut() = next;
            }
            Ok(seen)
        }
        fn put_back(&self, change: &Change, on: Guard, from: u32, to: u32) -> Result<Put, String> {
            let unit = self.unit.borrow().clone();
            if !self.present.get() || unit.connection != Some(on.connection) {
                return Ok(Put::Gone);
            }
            if on.profile.is_some() && unit.profile != on.profile {
                return Ok(Put::OtherProfile);
            }
            if self.readable() != Some(to) {
                return Ok(Put::NotWritten(self.readable()));
            }
            if self.read_only.get() {
                return Err("Read-only mode is on".into());
            }
            if let Some(error) = self.restore_error.borrow().clone() {
                return Err(error);
            }
            self.writes.borrow_mut().push(from);
            let own = matches!(change, Change::LogitechReceiver { saved_dpi: None, .. });
            self.value.set(if own { self.own_dpi.get() } else { self.keeps_instead.get().unwrap_or(from) });
            self.keeps.set(self.keeps.get() + 1);
            Ok(Put::Written(self.readable()))
        }
    }

    const RUN: &str = "run-1";

    fn g502() -> Change {
        Change::LogitechMemory { product_id: 0xc08b, profile: 1, level: 1, experimental: false }
    }

    fn peripheral() -> Change {
        Change::Peripheral {
            key: "1532:0084".into(),
            setting: Setting::Dpi,
            index: 1,
            save: true,
            light: String::new(),
        }
    }

    /// When the tests' notes were made: now, the same for all of them.
    fn at() -> u64 {
        static AT: OnceLock<u64> = OnceLock::new();
        *AT.get_or_init(now_ms)
    }

    /// A G502 HERO whose test was cut short at 1650 DPI.
    fn note(change: Change) -> UnfinishedTest {
        UnfinishedTest { device: "G502 HERO".into(), change, from: 1600, to: 1650, at: at(), unit: None }
    }

    /// A restorer with a file of its own, empty, in the run of PeriHub RUN.
    fn restorer(name: &str) -> Restorer {
        let dir = std::env::temp_dir().join(format!("perihub-save-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Restorer::load_in(dir.join(FILE), RUN.into())
    }

    fn noted(r: &Restorer) -> Vec<UnfinishedTest> {
        r.inner.lock().unwrap().tests.clone()
    }

    fn check(r: &Restorer, d: &Fake) -> Checked {
        r.check(d, &|_| {})
    }

    /// The results without the units of their notes, as the interface gets them.
    fn results(r: &Restorer) -> Vec<Outcome> {
        r.take_results().into_iter().map(bare).collect()
    }

    fn bare(outcome: Outcome) -> Outcome {
        let strip = |test: UnfinishedTest| UnfinishedTest { unit: None, ..test };
        match outcome {
            Outcome::Restored { test, value, own } => Outcome::Restored { test: strip(test), value, own },
            Outcome::Already { test, value } => Outcome::Already { test: strip(test), value },
            Outcome::Changed { test, value } => Outcome::Changed { test: strip(test), value },
            Outcome::ReadOnly { test } => Outcome::ReadOnly { test: strip(test) },
            Outcome::Failed { test, error, held } => Outcome::Failed { test: strip(test), error, held },
        }
    }

    fn kinds(results: &[Outcome]) -> Vec<&'static str> {
        results
            .iter()
            .map(|o| match o {
                Outcome::Restored { .. } => "restored",
                Outcome::Already { .. } => "already",
                Outcome::Changed { .. } => "changed",
                Outcome::ReadOnly { .. } => "readOnly",
                Outcome::Failed { held: Some(h), .. } => match h.reason {
                    Reason::OtherUnit => "held: otherUnit",
                    Reason::Unconfirmed => "held: unconfirmed",
                    Reason::Expired => "held: expired",
                    Reason::Profile => "held: profile",
                },
                Outcome::Failed { .. } => "failed",
            })
            .collect()
    }

    fn held(test: UnfinishedTest, reason: Reason, value: Option<u32>) -> Outcome {
        let error = Failure::Device { message: reason.message().into() };
        Outcome::Failed { test, error, held: Some(Held { reason, value }) }
    }

    #[test]
    fn puts_the_old_value_back_reads_it_back_and_drops_the_note() {
        let r = restorer("restored");
        let d = Fake::new(1650);
        r.note(note(g502()), &d).unwrap();
        assert!(r.path.exists());
        assert_eq!(check(&r, &d), Checked { reported: true, waiting: false });
        assert_eq!(*d.writes.borrow(), [1600]);
        assert_eq!(d.keeps.get(), 1);
        assert_eq!(results(&r), [Outcome::Restored { test: note(g502()), value: 1600, own: false }]);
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
        let d = Fake::new(1600);
        r.note(note(g502()), &d).unwrap();
        check(&r, &d);
        assert_eq!(results(&r), [Outcome::Already { test: note(g502()), value: 1600 }]);
        assert!(noted(&r).is_empty());

        r.note(note(g502()), &d).unwrap();
        d.value.set(2400);
        check(&r, &d);
        assert_eq!(results(&r), [Outcome::Changed { test: note(g502()), value: 2400 }]);
        assert!(noted(&r).is_empty());
        assert!(d.writes.borrow().is_empty());
    }

    #[test]
    fn sends_nothing_in_read_only_mode_and_tries_again_once_it_is_off() {
        let r = restorer("read-only");
        let d = Fake::new(1650);
        r.note(note(g502()), &d).unwrap();
        d.read_only.set(true);
        check(&r, &d);
        assert_eq!(kinds(&r.take_results()), ["readOnly"]);
        assert_eq!(noted(&r).len(), 1);
        // Said once, not at every change of the devices.
        check(&r, &d);
        assert!(r.take_results().is_empty());
        // Nor when the user asks.
        assert_eq!(kinds(&[r.restore(&g502(), &d, &|_| {}).unwrap()]), ["readOnly"]);
        assert!(d.writes.borrow().is_empty());
        d.read_only.set(false);
        r.read_only_off();
        check(&r, &d);
        assert_eq!(kinds(&r.take_results()), ["restored"]);
        assert_eq!(*d.writes.borrow(), [1600]);
    }

    #[test]
    fn keeps_the_note_when_the_value_does_not_go_back_and_tries_again_when_the_device_is_back() {
        let r = restorer("failed");
        let d = Fake::new(1650);
        d.plug(1, Some("5f1e9d0c2b7a4e33"), 1650);
        r.note(note(g502()), &d).unwrap();
        *d.restore_error.borrow_mut() = Some("the device rejected the command: 0x05".into());
        check(&r, &d);
        let outcomes = r.take_results();
        assert!(
            matches!(&outcomes[..], [Outcome::Failed { error: Failure::Device { message }, held: None, .. }] if message.contains("rejected"))
        );
        assert_eq!(noted(&r).len(), 1);
        check(&r, &d);
        assert!(r.take_results().is_empty());
        // Unplugged and plugged back in: another connection, the same serial number.
        d.present.set(false);
        assert_eq!(check(&r, &d), Checked::default());
        d.plug(2, Some("5f1e9d0c2b7a4e33"), 1650);
        *d.restore_error.borrow_mut() = None;
        check(&r, &d);
        assert_eq!(kinds(&r.take_results()), ["restored"]);
        assert!(noted(&r).is_empty());
    }

    #[test]
    fn says_what_the_device_reads_after_a_write_that_did_not_take() {
        let r = restorer("reads-back");
        let d = Fake::new(1650);
        r.note(note(g502()), &d).unwrap();
        d.keeps_instead.set(Some(1700));
        check(&r, &d);
        assert_eq!(
            results(&r),
            [Outcome::Failed { test: note(g502()), error: Failure::ReadsBack { value: 1700 }, held: None }]
        );
        assert_eq!(noted(&r).len(), 1);
    }

    #[test]
    fn reads_a_device_that_just_came_back_a_few_times() {
        let now = Now { boot: RUN.into(), ms: at() };
        let mine = UnfinishedTest {
            unit: Some(Unit { connection: Some(1), boot: Some(RUN.into()), ..Unit::default() }),
            ..note(g502())
        };
        let d = Fake::new(1650);
        d.read_fails.set(3);
        let slept = Cell::new(0);
        let outcome = finish(&mine, &d, &|_| slept.set(slept.get() + 1), &now);
        assert_eq!(bare(outcome), Outcome::Restored { test: note(g502()), value: 1600, own: false });
        assert_eq!(slept.get(), 3);

        let d = Fake::new(1650);
        d.read_fails.set(TRIES);
        let outcome = finish(&mine, &d, &|_| {}, &now);
        assert!(matches!(outcome, Outcome::Failed { error: Failure::Device { .. }, held: None, .. }));
        assert!(d.writes.borrow().is_empty());

        let d = Fake::new(1650);
        d.unreadable.set(true);
        assert_eq!(
            bare(finish(&mine, &d, &|_| {}, &now)),
            Outcome::Failed { test: note(g502()), error: Failure::NotRead, held: None }
        );
    }

    #[test]
    fn leaves_a_device_to_the_test_running_on_it_until_it_ends() {
        let r = restorer("running");
        let d = Fake::new(1650);
        assert!(r.begin(&g502()));
        r.note(note(g502()), &d).unwrap();
        assert_eq!(check(&r, &d), Checked { reported: false, waiting: true });
        assert!(r.restore(&g502(), &d, &|_| {}).is_err(), "not put back by hand either");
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
        r.note(note(g502()), &d).unwrap();
        check(&r, &d);
        r.window_closed();
        assert_eq!(check(&r, &d), Checked { reported: true, waiting: false });
        assert_eq!(kinds(&r.take_results()), ["restored"]);
        assert_eq!(d.value.get(), 1600);
    }

    #[test]
    fn waits_for_the_core_s_own_undo() {
        let r = restorer("core-undo");
        let d = Fake::new(1650);
        r.note(note(g502()), &d).unwrap();
        d.undo_waiting.set(true);
        assert_eq!(check(&r, &d), Checked { reported: false, waiting: true });
        assert!(d.writes.borrow().is_empty());
        d.undo_waiting.set(false);
        check(&r, &d);
        assert_eq!(kinds(&r.take_results()), ["restored"]);
    }

    #[test]
    fn a_mouse_perihub_only_reads_through_its_receiver_gets_its_value_back_with_the_cable() {
        // Issue #490: unplugged during the test, a G502 X Wireless with memory format 10 is back through its receiver.
        assert!(waits_for_cable(false, true));
        assert!(!waits_for_cable(true, true), "the cable, or a receiver PeriHub saves through");
        assert!(!waits_for_cable(false, false), "a format PeriHub cannot write: tried, and the failure is said");

        let r = restorer("receiver-read-only");
        let d = Fake::new(1650);
        let serial = Some("5f1e9d0c2b7a4e33");
        d.plug(1, serial, 1650);
        r.note(note(g502()), &d).unwrap();
        // Connected::connections leaves it out through the receiver: nothing is tried, nothing is reported.
        d.plug(2, serial, 1650);
        d.present.set(!waits_for_cable(false, true));
        assert_eq!(check(&r, &d), Checked::default());
        assert!(d.writes.borrow().is_empty() && noted(&r).len() == 1);
        d.plug(3, serial, 1650);
        d.present.set(!waits_for_cable(true, true));
        check(&r, &d);
        assert_eq!(kinds(&r.take_results()), ["restored"]);
        assert_eq!(*d.writes.borrow(), [1600]);
        assert!(noted(&r).is_empty());
    }

    #[test]
    fn a_second_test_does_not_start_on_a_device_with_a_note() {
        let r = restorer("blocked");
        let d = Fake::new(1650);
        r.note(note(g502()), &d).unwrap();
        assert!(!r.begin(&g502()));
        let other = Change::G300 { profile: 1, level: 0 };
        assert!(r.begin(&other));
        r.drop_note(&g502()).unwrap();
        assert!(r.begin(&g502()));
        r.end(&g502());
        // Nor while the value of a note is held back on another unit.
        r.note(note(g502()), &d).unwrap();
        d.plug(2, None, 1650);
        check(&r, &d);
        assert_eq!(kinds(&r.take_results()), ["held: unconfirmed"]);
        assert!(!r.begin(&g502()));
    }

    #[test]
    fn a_new_note_on_a_device_tried_since_it_connected_is_tried_too() {
        let r = restorer("new-note");
        let d = Fake::new(1650);
        r.note(note(g502()), &d).unwrap();
        check(&r, &d);
        assert_eq!(kinds(&r.take_results()), ["restored"]);
        // A second test, cut short while the device stayed connected.
        assert!(r.begin(&g502()));
        r.note(note(g502()), &d).unwrap();
        d.value.set(1650);
        r.window_closed();
        check(&r, &d);
        assert_eq!(kinds(&r.take_results()), ["restored"]);
    }

    #[test]
    fn the_notes_are_kept_in_a_file_and_a_note_that_cannot_be_saved_is_refused() {
        let r = restorer("file");
        let d = Fake::new(1650);
        r.note(note(g502()), &d).unwrap();
        let unit = Unit { connection: Some(1), boot: Some(RUN.into()), ..Unit::default() };
        assert_eq!(noted(&Restorer::load(r.path.clone())), [UnfinishedTest { unit: Some(unit), ..note(g502()) }]);
        // A folder where the file should be: it cannot be written.
        let blocked = r.path.parent().unwrap().join("blocked");
        std::fs::create_dir_all(blocked.join(FILE)).unwrap();
        let r = Restorer::load(blocked.join(FILE));
        assert!(r.note(note(g502()), &d).is_err());
        assert!(noted(&r).is_empty());
        assert!(r.begin(&g502()));
        // Nor one whose device is not there to tell which unit it is.
        let r = restorer("no-unit");
        d.present.set(false);
        assert!(r.note(note(g502()), &d).is_err());
        assert!(noted(&r).is_empty());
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
        assert_eq!(old[0], UnfinishedTest { at: 1, ..note(g502()) });
        let d = Fake::new(850);
        let mine = UnfinishedTest { from: 800, to: 850, ..note(Change::G300 { profile: 1, level: 0 }) };
        r.note(mine.clone(), &d).unwrap();
        r.import(old).unwrap();
        let unit = Unit { connection: Some(1), boot: Some(RUN.into()), ..Unit::default() };
        assert_eq!(noted(&r), [UnfinishedTest { unit: Some(unit), ..mine }, UnfinishedTest { at: 1, ..note(g502()) }]);
    }

    #[test]
    fn gives_a_device_through_a_receiver_its_own_dpi_back_and_says_it_is_its_own() {
        let r = restorer("receiver");
        let change = Change::LogitechReceiver { receiver_id: 0xc548, slot: 1, saved_dpi: None };
        let d = Fake::new(1050);
        r.note(UnfinishedTest { from: 1000, to: 1050, ..note(change.clone()) }, &d).unwrap();
        check(&r, &d);
        let outcomes = r.take_results();
        assert!(matches!(&outcomes[..], [Outcome::Restored { value: 800, own: true, .. }]));
        assert!(noted(&r).is_empty());
        // Detected, not put back: the interface can tell.
        let json = serde_json::to_value(&outcomes[0]).unwrap();
        assert_eq!((&json["kind"], &json["value"], &json["own"]), (&"restored".into(), &800.into(), &true.into()));
        // A device PeriHub set a DPI on gets that DPI back, and nothing more is said.
        let change = Change::LogitechReceiver { receiver_id: 0xc548, slot: 1, saved_dpi: Some(1000) };
        r.note(UnfinishedTest { from: 1000, to: 1050, ..note(change.clone()) }, &d).unwrap();
        d.value.set(1050);
        check(&r, &d);
        let json = serde_json::to_value(&r.take_results()[0]).unwrap();
        assert_eq!(json["value"], 1000);
        assert!(json.get("own").is_none());
    }

    // ---- Which unit ----

    #[test]
    fn a_second_unit_without_a_serial_number_is_not_written_to() {
        // Unit A's test was cut short at 1650; A is unplugged and unit B, the same model without a serial number,
        // reading 1650 too, is plugged in.
        let r = restorer("unit-b-same-value");
        let d = Fake::new(1650);
        r.note(note(g502()), &d).unwrap();
        d.present.set(false);
        check(&r, &d);
        d.plug(2, None, 1650);
        check(&r, &d);
        assert!(d.writes.borrow().is_empty());
        assert_eq!(results(&r), [held(note(g502()), Reason::Unconfirmed, Some(1650))]);
        assert_eq!(noted(&r).len(), 1, "the note stays");
        // Said once for this connection.
        check(&r, &d);
        assert!(r.take_results().is_empty());
    }

    #[test]
    fn a_unit_with_another_serial_number_is_left_alone_and_the_first_is_put_back_when_it_is_back() {
        let r = restorer("unit-b-serial");
        let d = Fake::new(1650);
        d.plug(1, Some("aaaaaaaa00000001"), 1650);
        r.note(note(g502()), &d).unwrap();
        // B reads something else: the note of A is not dropped as "changed since".
        d.present.set(false);
        check(&r, &d);
        d.plug(2, Some("bbbbbbbb00000002"), 2400);
        check(&r, &d);
        assert_eq!(results(&r), [held(note(g502()), Reason::OtherUnit, Some(2400))]);
        assert_eq!(noted(&r).len(), 1);
        // B reading the value of the test is not written to either.
        d.present.set(false);
        check(&r, &d);
        d.plug(3, Some("bbbbbbbb00000002"), 1650);
        check(&r, &d);
        assert_eq!(kinds(&r.take_results()), ["held: otherUnit"]);
        assert!(d.writes.borrow().is_empty());
        // A is back: its value goes back.
        d.present.set(false);
        check(&r, &d);
        d.plug(4, Some("aaaaaaaa00000001"), 1650);
        check(&r, &d);
        assert_eq!(kinds(&r.take_results()), ["restored"]);
        assert_eq!(*d.writes.borrow(), [1600]);
        assert!(noted(&r).is_empty());
    }

    #[test]
    fn another_unit_in_the_place_of_the_first_is_looked_at_without_being_unplugged_first() {
        // B was held; between two checks A takes its place (the devices changed, B never seen gone).
        let r = restorer("unit-swap");
        let d = Fake::new(1650);
        d.plug(1, Some("aaaaaaaa00000001"), 1650);
        r.note(note(g502()), &d).unwrap();
        d.plug(2, Some("bbbbbbbb00000002"), 1650);
        check(&r, &d);
        assert_eq!(kinds(&r.take_results()), ["held: otherUnit"]);
        d.plug(3, Some("aaaaaaaa00000001"), 1650);
        check(&r, &d);
        assert_eq!(kinds(&r.take_results()), ["restored"]);
    }

    #[test]
    fn the_same_unit_after_a_restart_is_put_back_by_its_serial_number_only() {
        let r = restorer("restart");
        let d = Fake::new(1650);
        d.plug(1, Some("aaaaaaaa00000001"), 1650);
        d.unit.borrow_mut().firmware = Some("RQR 12.01.0019".into());
        r.note(note(g502()), &d).unwrap();
        // PeriHub starts again: the ids of the device threads start again from 1.
        let again = Restorer::load_in(r.path.clone(), "run-2".into());
        check(&again, &d);
        assert_eq!(kinds(&again.take_results()), ["restored"]);
        assert_eq!(*d.writes.borrow(), [1600]);

        // Without a serial number, connection 1 of another run is not this one.
        let r = restorer("restart-no-serial");
        let d = Fake::new(1650);
        r.note(note(g502()), &d).unwrap();
        let again = Restorer::load_in(r.path.clone(), "run-2".into());
        check(&again, &d);
        assert_eq!(kinds(&again.take_results()), ["held: unconfirmed"]);
        assert!(d.writes.borrow().is_empty());
        assert_eq!(noted(&again).len(), 1);
    }

    #[test]
    fn another_firmware_or_no_serial_number_any_more_is_not_believed() {
        for (serial, firmware) in [(Some("aaaaaaaa00000001"), "RQR 12.02.0001"), (None, "RQR 12.01.0019")] {
            let r = restorer("firmware");
            let d = Fake::new(1650);
            d.plug(1, Some("aaaaaaaa00000001"), 1650);
            d.unit.borrow_mut().firmware = Some("RQR 12.01.0019".into());
            r.note(note(g502()), &d).unwrap();
            // Updated, or now through a receiver, whose serial number is not the mouse's.
            d.present.set(false);
            check(&r, &d);
            d.plug(2, serial, 1650);
            d.unit.borrow_mut().firmware = Some(firmware.into());
            check(&r, &d);
            assert_eq!(kinds(&r.take_results()), ["held: unconfirmed"], "{serial:?} {firmware}");
            assert!(d.writes.borrow().is_empty());
        }
    }

    #[test]
    fn nothing_goes_back_onto_another_profile() {
        let r = restorer("profile");
        let d = Fake::new(1650);
        d.unit.borrow_mut().profile = Some(1);
        r.note(note(peripheral()), &d).unwrap();
        // The device's button switched it to profile 2, whose level reads 1650 too.
        d.unit.borrow_mut().profile = Some(2);
        check(&r, &d);
        assert_eq!(results(&r), [held(note(peripheral()), Reason::Profile, Some(1650))]);
        assert_eq!(kinds(&[r.restore(&peripheral(), &d, &|_| {}).unwrap()]), ["held: profile"]);
        assert!(d.writes.borrow().is_empty());
        assert_eq!(noted(&r).len(), 1);
        // Switched between the reading and the write: the request that writes sees it.
        d.unit.borrow_mut().profile = Some(1);
        *d.after_look.borrow_mut() = Some(Unit { profile: Some(2), ..d.unit.borrow().clone() });
        r.read_only_off();
        check(&r, &d);
        assert_eq!(results(&r), [held(note(peripheral()), Reason::Profile, None)]);
        assert!(d.writes.borrow().is_empty());
        // Back on profile 1.
        d.unit.borrow_mut().profile = Some(1);
        r.read_only_off();
        check(&r, &d);
        assert_eq!(kinds(&r.take_results()), ["restored"]);
        assert_eq!(*d.writes.borrow(), [1600]);
    }

    #[test]
    fn the_device_cannot_change_between_the_reading_and_the_write() {
        let r = restorer("switch");
        let d = Fake::new(1650);
        r.note(note(g502()), &d).unwrap();
        // Unit A is read; then unit B, reading 1650 too, is where the write would go.
        *d.after_look.borrow_mut() = Some(Unit { connection: Some(2), ..Unit::default() });
        check(&r, &d);
        assert!(d.writes.borrow().is_empty());
        assert_eq!(results(&r), [held(note(g502()), Reason::Unconfirmed, None)]);
        assert_eq!(noted(&r).len(), 1);
    }

    #[test]
    fn a_note_of_an_older_perihub_is_not_put_back_by_itself() {
        let r = restorer("legacy");
        let d = Fake::new(1650);
        // As PeriHub 0.14.1 wrote its file, and as an interface could hand over a note that claims a unit.
        let file: Vec<UnfinishedTest> = serde_json::from_str(&format!(
            r#"[{{"device":"G502 HERO","change":{{"family":"logitech-memory","productId":49291,"profile":1,"level":1,"experimental":false}},"from":1600,"to":1650,"at":{at}}}]"#,
            at = at()
        ))
        .unwrap();
        assert_eq!(file, [note(g502())]);
        std::fs::create_dir_all(r.path.parent().unwrap()).unwrap();
        std::fs::write(&r.path, serde_json::to_string(&file).unwrap()).unwrap();
        let r = Restorer::load_in(r.path.clone(), RUN.into());
        check(&r, &d);
        assert_eq!(results(&r), [held(note(g502()), Reason::Unconfirmed, Some(1650))]);
        assert_eq!(noted(&r).len(), 1);

        let r = restorer("legacy-import");
        let claims = Unit { connection: Some(1), boot: Some(RUN.into()), ..Unit::default() };
        r.import(vec![UnfinishedTest { unit: Some(claims), ..note(g502()) }]).unwrap();
        assert_eq!(noted(&r), [note(g502())]);
        check(&r, &d);
        assert_eq!(kinds(&r.take_results()), ["held: unconfirmed"]);
        assert!(d.writes.borrow().is_empty());
        // The user puts it back.
        assert_eq!(kinds(&[r.restore(&g502(), &d, &|_| {}).unwrap()]), ["restored"]);
        assert_eq!(*d.writes.borrow(), [1600]);
        assert!(noted(&r).is_empty());
    }

    #[test]
    fn a_note_more_than_a_day_old_or_from_the_future_is_held() {
        let hour = 60 * 60 * 1000;
        for (offset, kind) in
            [(-25 * hour, "held: expired"), (10 * 60 * 1000, "held: expired"), (60 * 1000, "restored")]
        {
            let r = restorer("expired");
            let d = Fake::new(1650);
            r.note(UnfinishedTest { at: at().saturating_add_signed(offset), ..note(g502()) }, &d).unwrap();
            check(&r, &d);
            assert_eq!(kinds(&r.take_results()), [kind], "{offset}");
            assert_eq!(noted(&r).is_empty(), kind == "restored");
        }
    }

    #[test]
    fn the_user_puts_a_held_value_back_on_the_unit_there_now() {
        let r = restorer("by-hand");
        let d = Fake::new(1650);
        assert!(r.restore(&g502(), &d, &|_| {}).is_err(), "no note");
        r.note(note(g502()), &d).unwrap();
        d.plug(2, None, 2400);
        check(&r, &d);
        assert_eq!(kinds(&r.take_results()), ["held: unconfirmed"]);
        // Changed since: left alone, and the note stays for the user to drop.
        assert_eq!(
            bare(r.restore(&g502(), &d, &|_| {}).unwrap()),
            Outcome::Changed { test: note(g502()), value: 2400 }
        );
        assert_eq!(noted(&r).len(), 1);
        d.value.set(1650);
        assert_eq!(
            bare(r.restore(&g502(), &d, &|_| {}).unwrap()),
            Outcome::Restored { test: note(g502()), value: 1600, own: false }
        );
        assert_eq!(*d.writes.borrow(), [1600]);
        assert!(noted(&r).is_empty());
        assert!(r.begin(&g502()));
    }

    #[test]
    fn the_unit_of_a_note_is_decided_by_its_connection_or_serial_number() {
        let now = Now { boot: RUN.into(), ms: at() };
        let unit = |serial: Option<&str>, firmware: Option<&str>, profile, connection, boot: Option<&str>| Unit {
            serial: serial.map(str::to_string),
            firmware: firmware.map(str::to_string),
            profile,
            connection,
            boot: boot.map(str::to_string),
        };
        let noted = |u: Unit| UnfinishedTest { unit: Some(u), ..note(peripheral()) };
        let a = Some("aaaaaaaa00000001");
        let b = Some("bbbbbbbb00000002");
        let cases = [
            // The same connection in this run.
            (noted(unit(None, None, None, Some(7), Some(RUN))), unit(None, None, None, Some(7), None), Ok(())),
            // The same connection number in another run.
            (
                noted(unit(None, None, None, Some(7), Some("run-0"))),
                unit(None, None, None, Some(7), None),
                Err(Reason::Unconfirmed),
            ),
            (
                noted(unit(None, None, None, Some(7), Some(RUN))),
                unit(None, None, None, Some(8), None),
                Err(Reason::Unconfirmed),
            ),
            (
                noted(unit(a, Some("1.0"), None, Some(7), Some("run-0"))),
                unit(a, Some("1.0"), None, Some(8), None),
                Ok(()),
            ),
            (
                noted(unit(a, Some("1.0"), None, Some(7), Some("run-0"))),
                unit(a, Some("1.1"), None, Some(8), None),
                Err(Reason::Unconfirmed),
            ),
            (
                noted(unit(a, None, None, Some(7), Some(RUN))),
                unit(b, None, None, Some(7), None),
                Err(Reason::OtherUnit),
            ),
            (
                noted(unit(a, None, None, Some(7), Some(RUN))),
                unit(None, None, None, Some(8), None),
                Err(Reason::Unconfirmed),
            ),
            (
                noted(unit(None, None, Some(1), Some(7), Some(RUN))),
                unit(None, None, Some(2), Some(7), None),
                Err(Reason::Profile),
            ),
            (
                noted(unit(None, None, Some(1), Some(7), Some(RUN))),
                unit(None, None, None, Some(7), None),
                Err(Reason::Profile),
            ),
            (note(peripheral()), unit(None, None, None, Some(7), None), Err(Reason::Unconfirmed)),
            (
                UnfinishedTest { at: 0, ..noted(unit(a, None, None, Some(7), Some(RUN))) },
                unit(b, None, None, Some(7), None),
                Err(Reason::OtherUnit),
            ),
            (
                UnfinishedTest { at: 0, ..noted(unit(None, None, None, Some(7), Some(RUN))) },
                unit(None, None, None, Some(7), None),
                Err(Reason::Expired),
            ),
        ];
        for (i, (test, seen, decided)) in cases.into_iter().enumerate() {
            assert_eq!(decide(&test, &seen, &now), decided, "case {i}");
        }
    }

    #[test]
    fn of_two_units_of_one_model_the_one_of_the_note_is_looked_at() {
        let units = [(4, Some("bbbb".to_string())), (5, Some("aaaa".to_string())), (6, None)];
        let wanted = |connection, serial: Option<&str>| Wanted { connection, serial: serial.map(str::to_string) };
        assert_eq!(wanted(Some(6), Some("aaaa")).pick(&units), Some(2), "its connection first");
        assert_eq!(wanted(Some(9), Some("aaaa")).pick(&units), Some(1), "then its serial number");
        assert_eq!(wanted(None, Some("cccc")).pick(&units), Some(0), "else the first, as its page");
        assert_eq!(wanted(None, None).pick(&[]), None);
        // A connection of another run of PeriHub is not looked for.
        let test = UnfinishedTest {
            unit: Some(Unit { connection: Some(5), boot: Some("run-0".into()), ..Unit::default() }),
            ..note(g502())
        };
        assert_eq!(Wanted::of(&test, &Now { boot: RUN.into(), ms: 0 }), Wanted::default());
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
        let polling: Change = serde_json::from_str(
            r#"{"family":"peripheral","key":"0b05:1a1a","setting":"polling","index":0,"save":true,"light":""}"#,
        )
        .unwrap();
        assert_eq!(
            polling,
            Change::Peripheral {
                key: "0b05:1a1a".into(),
                setting: Setting::Polling,
                index: 0,
                save: true,
                light: String::new()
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
        let failed = Outcome::Failed { test: note(g502()), error: Failure::ReadsBack { value: 1700 }, held: None };
        let json = serde_json::to_value(&failed).unwrap();
        assert_eq!(json["kind"], "failed");
        assert_eq!(json["error"], serde_json::json!({ "why": "readsBack", "value": 1700 }));
        assert!(json.get("held").is_none());
        assert_eq!(json["test"]["change"]["productId"], 0xc08b);
        assert_eq!(serde_json::to_value(Outcome::ReadOnly { test: note(g502()) }).unwrap()["kind"], "readOnly");
    }

    #[test]
    fn the_unit_stays_in_the_file_and_the_interface_gets_why_a_value_was_held() {
        let unit = Unit {
            serial: Some("7aae022555524a4b".into()),
            firmware: Some("1.02".into()),
            profile: Some(1),
            connection: Some(12),
            boot: Some("3f9c2e17a4b0d851".into()),
        };
        let test = UnfinishedTest {
            device: "Razer Basilisk V3".into(),
            at: 1_766_000_000_000,
            unit: Some(unit),
            ..note(peripheral())
        };
        // The file of the notes.
        assert_eq!(
            serde_json::to_value(&test).unwrap(),
            serde_json::json!({
                "device": "Razer Basilisk V3",
                "change": { "family": "peripheral", "key": "1532:0084", "setting": "dpi", "index": 1, "save": true, "light": "" },
                "from": 1600, "to": 1650, "at": 1_766_000_000_000u64,
                "unit": { "serial": "7aae022555524a4b", "firmware": "1.02", "profile": 1, "connection": 12, "boot": "3f9c2e17a4b0d851" }
            })
        );
        // What the interface gets: no unit.
        let outcome = held(test.clone(), Reason::OtherUnit, Some(1650));
        assert_eq!(
            serde_json::to_value(&outcome).unwrap(),
            serde_json::json!({
                "kind": "failed",
                "test": {
                    "device": "Razer Basilisk V3",
                    "change": { "family": "peripheral", "key": "1532:0084", "setting": "dpi", "index": 1, "save": true, "light": "" },
                    "from": 1600, "to": 1650, "at": 1_766_000_000_000u64
                },
                "error": { "why": "device", "message": "another device of the same model is connected: nothing was put back automatically" },
                "held": { "reason": "otherUnit", "value": 1650 }
            })
        );
        for (reason, name) in
            [(Reason::Unconfirmed, "unconfirmed"), (Reason::Expired, "expired"), (Reason::Profile, "profile")]
        {
            let json = serde_json::to_value(held(test.clone(), reason, None)).unwrap();
            assert_eq!(json["held"], serde_json::json!({ "reason": name, "value": null }));
            assert!(json["error"]["message"].as_str().unwrap().ends_with("nothing was put back automatically"));
        }
        let restored = Outcome::Restored { test, value: 1600, own: false };
        assert!(serde_json::to_value(&restored).unwrap().get("own").is_none());
        // A note without a unit, as the interface sends it, reads as one.
        let sent: UnfinishedTest = serde_json::from_value(serde_json::json!({
            "device": "G502 HERO",
            "change": { "family": "logitech-memory", "productId": 49291, "profile": 1, "level": 1, "experimental": false },
            "from": 1600, "to": 1650, "at": at()
        }))
        .unwrap();
        assert_eq!(sent, note(g502()));
    }
}
