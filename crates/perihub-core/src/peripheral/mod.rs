//! Mice and keyboards of other brands, supported from published documentation of their protocols
//! (`docs/protocols`, credits in `THIRD-PARTY-NOTICES.md`). Nobody has tried them with PeriHub yet:
//! they are read, and changed only as an experimental feature.
//!
//! The guardrails are here, under every driver, not only in the interface:
//! - every command goes through [`Io`], which refuses any command missing from the driver's list,
//!   and any command that changes something on a connection that may not change anything;
//! - nothing is changed without a backup of the settings first, every change is read back, and a
//!   change the user does not keep is undone (see [`task::PeripheralTask`]);
//! - an answer that does not look as documented leaves the device read-only.

pub mod asus;
pub mod attack_shark;
pub mod coolermaster;
pub mod corsair_legacy;
pub mod corsair_legacy_mouse;
pub mod evga;
pub mod evision;
pub mod logitech_g213;
pub mod logitech_g600;
pub mod logitech_hidpp10;
pub mod logitech_pro_kda;
pub mod mchose;
pub mod memory;
pub mod nordic;
pub mod pulsar;
pub mod qmk;
pub mod razer;
pub mod razer_keyboard;
#[rustfmt::skip]
pub mod razer_keyboard_models;
#[rustfmt::skip]
pub mod razer_models;
pub mod roccat;
pub mod sinowealth;
pub mod sinowealth_keyboard;
pub mod sinowealth_keyboard_10c;
pub mod sinowealth_receiver;
pub mod steelseries;
pub mod steelseries_apex;
#[rustfmt::skip]
pub mod steelseries_models;
pub mod task;
pub mod wraith;
pub mod yjx;

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::color::Rgb;
use crate::error::{Error, Result};

/// What kind of device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Mouse,
    Keyboard,
}

/// What a command does to the device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    /// Only asks for something.
    Read,
    /// Changes a setting. It may last only until the device is turned off, or not: the drivers
    /// treat it as one that stays.
    Change,
    /// Stores the settings in the device's memory.
    Save,
}

/// A command a driver may send, recognized by its bytes from `at`.
#[derive(Debug, Clone, Copy)]
pub struct Command {
    pub prefix: &'static [u8],
    /// Where the bytes are: 0 for most protocols, 6 for Razer's class and command.
    pub at: usize,
    pub effect: Effect,
    pub name: &'static str,
}

/// Which protocol a model speaks, with what its driver needs to know about it.
#[derive(Debug, Clone, Copy)]
pub enum Protocol {
    Asus(asus::Params),
    AttackShark,
    CoolerMaster(coolermaster::Params),
    CorsairLegacy(corsair_legacy::Params),
    CorsairLegacyMouse(corsair_legacy_mouse::Params),
    Evga(evga::Params),
    Evision(evision::Params),
    LogitechG213,
    LogitechG600,
    LogitechHidpp10(logitech_hidpp10::Params),
    LogitechProKda(&'static logitech_pro_kda::Board),
    Mchose,
    Nordic(nordic::Params),
    Pulsar(pulsar::Params),
    Qmk(qmk::Params),
    Razer(razer::Params),
    RazerKeyboard(razer_keyboard::Params),
    Roccat(roccat::Params),
    Sinowealth(sinowealth::Params),
    SinowealthReceiver,
    SinowealthKeyboard,
    SinowealthKeyboard10c,
    SteelSeries(steelseries::Params),
    SteelSeriesApex(steelseries_apex::Params),
    Wraith(wraith::Params),
    Yjx(yjx::Params),
}

/// A device PeriHub recognizes, from a driver's table.
#[derive(Debug, Clone, Copy)]
pub struct Model {
    pub vendor_id: u16,
    /// USB product ids: a wireless mouse has one on its cable and one through its receiver.
    pub product_ids: &'static [u16],
    pub brand: &'static str,
    pub name: &'static str,
    pub kind: Kind,
    /// The USB interface of the configuration collection, where a source says which one.
    pub interface: Option<i32>,
    /// The usage page of the configuration collection, where a source says which one.
    pub usage_page: Option<u16>,
    pub protocol: Protocol,
}

/// Every model of every driver.
pub fn models() -> impl Iterator<Item = &'static Model> {
    asus::MODELS
        .iter()
        .chain(steelseries_models::MODELS)
        .chain(steelseries_apex::MODELS)
        .chain(razer_models::MODELS)
        .chain(razer_keyboard_models::MODELS)
        .chain(razer_keyboard::KEYPADS)
        .chain(sinowealth::MODELS)
        .chain(sinowealth_receiver::MODELS)
        .chain(sinowealth_keyboard::MODELS)
        .chain(sinowealth_keyboard_10c::MODELS)
        .chain(logitech_g213::MODELS)
        .chain(logitech_g600::MODELS)
        .chain(logitech_hidpp10::MODELS)
        .chain(logitech_pro_kda::MODELS)
        .chain(roccat::MODELS)
        .chain(pulsar::MODELS)
        .chain(coolermaster::MODELS)
        .chain(corsair_legacy::MODELS)
        .chain(corsair_legacy_mouse::MODELS)
        .chain(nordic::MODELS)
        .chain(evga::MODELS)
        .chain(evision::MODELS)
        .chain(yjx::MODELS)
        .chain(wraith::MODELS)
        .chain(mchose::MODELS)
        .chain(attack_shark::MODELS)
}

pub fn find(vendor_id: u16, product_id: u16) -> Option<&'static Model> {
    models().find(|m| m.vendor_id == vendor_id && m.product_ids.contains(&product_id))
}

/// Whether 70-perihub.rules opens the model's configuration interface on Linux. Where it does not,
/// PeriHub does not open the model there either: the Wraith W60, whose collection can carry how far
/// each key is pressed, the Razer keyboards whose interface may also carry typed keys, the EVision keyboards,
/// whose vendor collection shares its interface with a keyboard collection, the SinoWealth keyboards and the Logitech G213
/// and PRO K/DA, whose vendor collections are on interface 1 with keyboard collections, the SinoWealth receiver, the
/// same, whose id several products share, the MCHOSE receiver, whose interface also holds what looks like its
/// firmware updater, and the Attack Shark X11, whose interface also has the report that restarts it in its bootloader.
pub fn opened_on_linux(model: &Model) -> bool {
    match model.protocol {
        Protocol::Wraith(_)
        | Protocol::Evision(_)
        | Protocol::LogitechG213
        | Protocol::LogitechProKda(_)
        | Protocol::SinowealthKeyboard
        | Protocol::SinowealthKeyboard10c
        | Protocol::SinowealthReceiver
        | Protocol::Mchose
        | Protocol::AttackShark => false,
        Protocol::RazerKeyboard(p) => p.linux,
        _ => true,
    }
}

/// The vendors with a driver: only their devices are looked at.
pub fn vendors() -> impl Iterator<Item = u16> {
    let mut ids: Vec<u16> = models().map(|m| m.vendor_id).collect();
    ids.sort_unstable();
    ids.dedup();
    ids.into_iter()
}

/// The settings PeriHub can show and change, the same for every driver. A driver fills what its
/// devices have and leaves the rest empty.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    pub dpi_levels: Vec<u16>,
    pub polling_hz: Option<u16>,
    /// Other settings with a few values each, such as button response, by id (see [`Choice`]).
    pub options: BTreeMap<String, u16>,
    pub leds: Vec<Led>,
    /// A keyboard's colours per LED, for its per-key lighting mode, in the keyboard's LED order (see
    /// [`KeyColorLimits`]). Empty where they are not read.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub key_colors: Vec<Rgb>,
    /// What each entry of a keyboard's key table does, in the table's order (see [`KeyLimits`]). Empty where
    /// the table is not read.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keys: Vec<KeyAction>,
}

/// What an entry of a keyboard's key table does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum KeyAction {
    /// A key, by its HID usage on the keyboard page; usage 0: the key does nothing.
    Key { usage: u8 },
    /// A modifier key, by its bit in the modifier byte (0x01 left Ctrl, 0x02 left Shift … 0x80 right Win).
    Modifier { bit: u8 },
    /// A consumer-control (media) usage.
    Media { usage: u16 },
    /// The Fn key: never changed.
    Fn,
    /// An entry no source describes, as read: never changed.
    Other { bytes: Vec<u8> },
}

impl KeyAction {
    /// One of the forms a source documents, which may be written: a key, a modifier or a media usage.
    pub fn changeable(&self) -> bool {
        matches!(self, Self::Key { .. } | Self::Modifier { .. } | Self::Media { .. })
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Led {
    /// The device's own mode number (see [`LedLimits::modes`]).
    pub mode: u8,
    /// Percent, where the device has a brightness.
    pub brightness: Option<u8>,
    pub color: Rgb,
}

/// What may be changed, and to what. Something missing here is shown but not changed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Limits {
    pub dpi: Option<DpiLimits>,
    /// Empty: the polling rate is not changed.
    pub polling_hz: Vec<u16>,
    pub options: Vec<Choice>,
    pub leds: Vec<LedLimits>,
    /// The colours per key may be changed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key_colors: Option<KeyColorLimits>,
    /// Entries of the key table may be changed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keys: Option<KeyLimits>,
}

/// A keyboard's colours per LED: LED `i` is in row `i / columns`, column `i % columns`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct KeyColorLimits {
    pub columns: u8,
    /// The key at each LED, by what it sends, where a source names it; `None`: a position no source names.
    pub keys: Vec<Option<KeyAction>>,
    /// Where those names come from, and what they are worth on this keyboard: shown with them.
    pub note: String,
    /// The LED map the names come from, on keyboards that have several to choose from (see [`crate::ledmap`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub map: Option<crate::ledmap::LedMapInfo>,
    /// The lighting mode that shows the colours, for the editor that lights one LED to find its key.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub show_mode: Option<u8>,
}

/// The entries of a keyboard's key table that may be changed, and to what.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct KeyLimits {
    /// What each entry did when PeriHub first read this keyboard, which names the key after it is changed;
    /// `None`: the entry is never changed (the Fn key, an entry no source describes).
    pub factory: Vec<Option<KeyAction>>,
    /// What a key may be set to.
    pub actions: Vec<KeyAction>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct DpiLimits {
    pub min: u16,
    pub max: u16,
    pub step: u16,
}

impl DpiLimits {
    pub fn accepts(&self, dpi: u16) -> bool {
        (self.min..=self.max).contains(&dpi) && (dpi - self.min).is_multiple_of(self.step)
    }
}

/// A setting with a few values, such as "Button response: 4, 8 … 32 ms".
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Choice {
    pub id: &'static str,
    pub label: &'static str,
    /// Value as stored, and how it reads.
    pub values: Vec<(u16, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LedLimits {
    pub name: String,
    /// Modes that may be set: the device's number and a name.
    pub modes: Vec<(u8, &'static str)>,
    /// The steps the brightness takes, in percent (25 on a 0–4 scale); `None`: not changed.
    pub brightness_step: Option<u8>,
    pub color: bool,
}

/// A physical button and what it does now, as read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ButtonView {
    pub name: String,
    pub action: String,
}

/// A setting of a device that cannot report it: PeriHub can send it but not read it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BlindSetting {
    pub id: &'static str,
    pub label: &'static str,
    pub kind: BlindKind,
    /// What PeriHub last sent since the device was connected, if anything. For a [`remembered`](Self::remembered)
    /// setting, what it last sent in any session.
    pub last: Option<BlindValue>,
    /// The device keeps this setting in its memory, so PeriHub remembers what it sent (in its own settings, by the
    /// device's key: see [`memory`]) and can put the one before back. It cannot put back what the device had before
    /// PeriHub's first change: that was set by something else and cannot be read.
    pub remembered: bool,
    /// What PeriHub sent before [`last`](Self::last), which "put back" sends again. `None`: nothing is known, which is
    /// always the case before the second change of a remembered setting.
    pub previous: Option<BlindValue>,
}

impl BlindSetting {
    /// A setting sent on request, not saved to the device's memory and not remembered.
    pub fn new(id: &'static str, label: &'static str, kind: BlindKind) -> Self {
        Self { id, label, kind, last: None, remembered: false, previous: None }
    }

    /// A setting the device keeps in its memory: PeriHub remembers what it sent.
    pub fn remembered(id: &'static str, label: &'static str, kind: BlindKind) -> Self {
        Self { remembered: true, ..Self::new(id, label, kind) }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum BlindKind {
    Choice {
        values: Vec<String>,
    },
    Color,
    Range {
        min: i32,
        max: i32,
        step: i32,
    },
    /// DPI presets, from one to `max_presets`.
    Dpi {
        min: i32,
        max: i32,
        step: i32,
        max_presets: u8,
    },
    /// A lighting effect of the device, with the colours and the speed it takes.
    Effect {
        effects: Vec<EffectSpec>,
    },
}

/// One effect of a [`BlindKind::Effect`] setting, and what it takes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EffectSpec {
    pub name: &'static str,
    /// How many colours the effect takes: none, one or two.
    pub colors: u8,
    /// The speeds the effect takes, by the device's number and a name. Empty: the effect has no speed.
    pub speeds: Vec<(u8, &'static str)>,
}

/// An effect as the user chose it: its name (from [`EffectSpec::name`]), its colours and its speed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EffectValue {
    pub name: String,
    pub colors: Vec<Rgb>,
    pub speed: Option<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum BlindValue {
    Choice(String),
    Color(Rgb),
    Number(i32),
    Dpi(Vec<u16>),
    Effect(EffectValue),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Battery {
    /// Percent.
    pub level: u8,
    pub charging: bool,
}

/// What a driver reads from a device.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Reading {
    pub firmware: Option<String>,
    /// Level in percent and charging.
    pub battery: Option<(u8, bool)>,
    /// From 1.
    pub active_profile: Option<u8>,
    /// From 1.
    pub active_dpi: Option<u8>,
    pub settings: Settings,
    pub limits: Limits,
    pub buttons: Vec<ButtonView>,
    /// Other things read and shown as they are, such as what a profile stores: label and value.
    pub details: Vec<(String, String)>,
    /// Something did not look as documented: nothing is changed on this device.
    pub problem: Option<String>,
    /// The device has not let its settings be read yet, as a wireless mouse that is asleep: nothing is changed on it, and
    /// no undo is tried, until a reading has them.
    pub waiting: bool,
    /// A keyboard's physical layout, when its protocol has a read for it.
    pub layout: Option<crate::kblayout::DeviceLayout>,
}

/// What the interface shows of a device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PeripheralInfo {
    /// "vvvv:pppp", how the interface names the device.
    pub key: String,
    pub vendor_id: u16,
    pub product_id: u16,
    pub brand: String,
    pub model: String,
    pub kind: Kind,
    /// Where PeriHub knows the protocol from, for the page and the test report.
    pub source: &'static str,
    /// A tester confirmed this model on real hardware (see `confirmed`).
    pub tested: bool,
    pub profiles: u8,
    pub firmware: Option<String>,
    pub battery: Option<Battery>,
    pub active_profile: Option<u8>,
    pub active_dpi: Option<u8>,
    /// The device can report its settings. If not, PeriHub shows `blind` instead.
    pub readable: bool,
    pub settings: Settings,
    pub limits: Limits,
    pub buttons: Vec<ButtonView>,
    /// Other things read and shown as they are: label and value.
    pub details: Vec<(String, String)>,
    /// Settings PeriHub can send to a device that cannot report them, one at a time.
    pub blind: Vec<BlindSetting>,
    /// What PeriHub sent that changed something, and how the device answered each, newest last: kept
    /// for test reports, which would otherwise lose it at the next reading. Empty for most drivers.
    pub sent: Vec<String>,
    /// Every change stays in the device's memory: there is no separate save.
    pub changes_stay: bool,
    /// Changes may be tried: this is PeriHub's app (not the command line) and everything read looked
    /// as documented.
    pub editable: bool,
    /// The device has a command that stores the settings in its memory.
    pub can_save: bool,
    /// `can_save` applies only to a separate memory-only setting (such as a keyboard's startup effect), not to
    /// general settings like DPI, brightness or polling rate.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub save_partial: bool,
    pub problem: Option<String>,
    /// A change was neither kept nor undone, and this connection could not undo it.
    pub pending_undo: bool,
    /// Every request and answer of the last reading, for test reports.
    pub raw: Vec<String>,
    /// Every request and answer in full, as a transcript (`crate::replay`) in JSON: the first
    /// reading, and the latest one when it differs. Nothing in it tells the unit apart.
    pub transcript: String,
    /// A keyboard's physical layout, when its protocol has a read for it.
    pub layout: Option<crate::kblayout::DeviceLayout>,
    /// The ids of the settings sent with `send_blind` since the device was connected, the last one sent at the
    /// end (one entry per id): what game lighting uses to know what to send again to give a device back, and what
    /// the save test of Test my device sends again to put a keyboard's lighting back (saveTest.ts).
    pub blind_order: Vec<&'static str>,
    /// Sending a setting takes the device over, and it could stop typing meanwhile (see `task::Driver::takes_over`): the
    /// page asks for the No warranty box first, and then whether it still works.
    pub takes_over: bool,
    /// PeriHub has taken the device over and not given it back.
    pub taken_over: bool,
    /// PeriHub has just taken the device over, and gives it back in seconds unless the user keeps it.
    pub on_trial: bool,
}

/// The HID calls the drivers use: a device, or a simulated one in the tests.
pub trait Hid: Send {
    fn write(&self, data: &[u8]) -> Result<usize>;
    /// Returns 0 if nothing arrived in time.
    fn read_timeout(&self, buf: &mut [u8], timeout_ms: i32) -> Result<usize>;
    fn send_feature(&self, data: &[u8]) -> Result<()>;
    fn get_feature(&self, buf: &mut [u8]) -> Result<usize>;
    /// The collection's report descriptor: asked of the system, nothing is sent to the device's
    /// configuration. Windows rebuilds it from what it parsed.
    fn report_descriptor(&self, _buf: &mut [u8]) -> Result<usize> {
        Err(Error::Invalid("no report descriptor".into()))
    }
}

impl Hid for hidapi::HidDevice {
    fn write(&self, data: &[u8]) -> Result<usize> {
        Ok(hidapi::HidDevice::write(self, data)?)
    }
    fn read_timeout(&self, buf: &mut [u8], timeout_ms: i32) -> Result<usize> {
        Ok(hidapi::HidDevice::read_timeout(self, buf, timeout_ms)?)
    }
    fn send_feature(&self, data: &[u8]) -> Result<()> {
        Ok(self.send_feature_report(data)?)
    }
    fn get_feature(&self, buf: &mut [u8]) -> Result<usize> {
        Ok(self.get_feature_report(buf)?)
    }
    fn report_descriptor(&self, buf: &mut [u8]) -> Result<usize> {
        Ok(self.get_report_descriptor(buf)?)
    }
}

pub fn hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 3);
    for (i, b) in bytes.iter().enumerate() {
        if i > 0 {
            s.push(' ');
        }
        s.push_str(&format!("{b:02x}"));
    }
    s
}

/// Most requests and answers kept for a test report.
const RAW_MAX: usize = 64;
/// Most bytes of a numbered feature report kept for a test report: a SinoWealth configuration block.
const NUMBERED_SHOWN: usize = 170;

/// The only way a driver reaches its device. Every command is checked against the driver's list
/// before it is sent.
pub struct Io {
    hid: Box<dyn Hid>,
    /// A second collection of the same device, where Windows gives it a path of its own: the
    /// short HID++ collection of a Logitech HID++ 1.0 mouse, the very long one (report 0x12) of
    /// the Logitech PRO K/DA, the answer interface of a Corsair mouse of the older protocol,
    /// the configuration-block collection of a SinoWealth mouse, or the one with the Attack Shark
    /// X11's own reports.
    short: Option<Box<dyn Hid>>,
    commands: Vec<Command>,
    /// Commands that change something may be sent.
    changes: bool,
    /// The connection was opened to change things (PeriHub's app, never the command line).
    granted: bool,
    raw: Vec<String>,
    /// The device's name in the write log.
    device: String,
    /// Every call to the device in full, for the transcript of a test report.
    tape: crate::replay::Recording,
}

impl Io {
    pub fn new(hid: Box<dyn Hid>, commands: Vec<Command>, changes: bool) -> Self {
        let tape = crate::replay::Recording::default();
        let hid = tape.wrap(hid, crate::replay::MAIN);
        Self { hid, short: None, commands, changes, granted: changes, raw: Vec::new(), device: String::new(), tape }
    }

    /// Names the device in the write log.
    pub fn with_device(mut self, name: String) -> Self {
        self.device = name;
        self
    }

    /// Names the device again, once it has said which model it is.
    pub fn set_device(&mut self, name: String) {
        self.device = name;
    }

    /// Adds the short HID++ collection, when it has a path of its own (Windows).
    pub fn with_short(mut self, short: Option<Box<dyn Hid>>) -> Self {
        self.short = short.map(|s| self.tape.wrap(s, "short"));
        self
    }

    /// The connection has a second collection (see [`Io::with_short`]).
    pub fn has_second(&self) -> bool {
        self.short.is_some()
    }

    pub fn granted(&self) -> bool {
        self.granted
    }

    /// Changes allowed again, only on a connection opened for them: an undo sends back values the
    /// device itself gave, also after something else looked wrong.
    pub fn set_changes(&mut self, on: bool) {
        self.changes = on && self.granted;
    }

    pub fn changes_allowed(&self) -> bool {
        self.changes
    }

    /// No more changes on this connection (an answer did not look as documented).
    pub fn forbid_changes(&mut self) {
        self.changes = false;
    }

    /// What may be sent: a command of the list, and on a read-only connection, or in read-only
    /// mode, only a read.
    pub fn check(&self, payload: &[u8]) -> Result<Effect> {
        self.command(payload).map(|c| c.effect)
    }

    fn command(&self, payload: &[u8]) -> Result<Command> {
        let command = self
            .commands
            .iter()
            .find(|c| payload.get(c.at..).is_some_and(|p| p.starts_with(c.prefix)))
            .ok_or_else(|| {
                Error::Invalid(format!("{} is not a command PeriHub may send", hex(&payload[..payload.len().min(4)])))
            })?;
        if command.effect != Effect::Read {
            crate::writes::allow(&self.device, command.name, payload)?;
            if !self.changes {
                return Err(Error::Invalid(format!("{}: this connection may not change anything", command.name)));
            }
        }
        Ok(*command)
    }

    /// Keeps a change that was sent in the write log.
    fn logged(&self, command: &Command, data: &[u8], sent: Result<()>) -> Result<()> {
        if command.effect != Effect::Read {
            crate::writes::sent(&self.device, command.name, data, &sent);
        }
        sent
    }

    /// The requests and answers since the last call, for test reports.
    pub fn take_raw(&mut self) -> Vec<String> {
        std::mem::take(&mut self.raw)
    }

    /// Every call to the device since the last call, in full, as transcript events.
    pub fn take_transcript(&mut self) -> Vec<crate::replay::Event> {
        self.tape.take()
    }

    fn note(&mut self, line: String) {
        if self.raw.len() < RAW_MAX {
            self.raw.push(line);
        }
    }

    /// Drops the input reports left waiting.
    pub fn drain(&mut self) {
        self.drain_seeing(|_| ());
    }

    /// Like [`Io::drain`], and gives each report it drops to `seen`.
    pub fn drain_seeing(&mut self, mut seen: impl FnMut(&[u8])) {
        let mut scratch = [0u8; 256];
        for _ in 0..64 {
            match self.hid.read_timeout(&mut scratch, 0) {
                Ok(n) if n > 0 => seen(&scratch[..n]),
                _ => break,
            }
        }
    }

    /// Sends `request` as feature report 0, waits `wait`, and reads feature report 0 back until
    /// `ready` accepts it (a device that answers "busy" is asked again, five times at most).
    pub fn feature_query<const N: usize>(
        &mut self,
        request: &[u8; N],
        wait: Duration,
        ready: impl Fn(&[u8; N]) -> bool,
    ) -> Result<[u8; N]> {
        let command = self.command(request)?;
        let mut report = Vec::with_capacity(N + 1);
        report.push(0);
        report.extend_from_slice(request);
        self.logged(&command, request, self.hid.send_feature(&report))?;
        let mut buf = vec![0u8; N + 1];
        for _ in 0..5 {
            std::thread::sleep(wait);
            buf.fill(0);
            let n = self.hid.get_feature(&mut buf)?;
            if n < N + 1 {
                continue;
            }
            let answer: [u8; N] = buf[1..=N].try_into().expect("length checked");
            if ready(&answer) {
                self.note(format!("{} → {}", hex(&request[..N.min(10)]), hex(&answer[..N.min(16)])));
                return Ok(answer);
            }
        }
        self.note(format!("{} → no answer", hex(&request[..N.min(10)])));
        Err(Error::Timeout)
    }

    /// Sends `payload`, after report number 0, as an output report or a feature report.
    pub fn send(&mut self, payload: &[u8], feature: bool) -> Result<()> {
        let command = self.command(payload)?;
        let mut report = Vec::with_capacity(payload.len() + 1);
        report.push(0);
        report.extend_from_slice(payload);
        let sent = if feature { self.hid.send_feature(&report) } else { self.hid.write(&report).map(|_| ()) };
        self.logged(&command, payload, sent)?;
        self.note(format!("{} {}", if feature { "feature" } else { "out" }, hex(payload)));
        Ok(())
    }

    /// Sends `report` as a feature report whose first byte is its report number, not 0 (SinoWealth
    /// mice). It is checked against the list like every other command, report number included.
    pub fn send_numbered(&mut self, report: &[u8]) -> Result<()> {
        self.send_numbered_to(false, report)
    }

    /// [`Io::send_numbered`] through the second collection when the connection has one (Windows,
    /// where a SinoWealth mouse's configuration block can live on a collection of its own), else
    /// through the main one.
    pub fn send_numbered_second(&mut self, report: &[u8]) -> Result<()> {
        self.send_numbered_to(true, report)
    }

    fn send_numbered_to(&mut self, second: bool, report: &[u8]) -> Result<()> {
        if report.first().is_none_or(|&id| id == 0) {
            return Err(Error::Invalid("a numbered feature report needs its number".into()));
        }
        let command = self.command(report)?;
        let target = if second { self.short.as_deref().unwrap_or(&*self.hid) } else { &*self.hid };
        self.logged(&command, report, target.send_feature(report))?;
        self.note(format!("feature {}", hex(&report[..report.len().min(NUMBERED_SHOWN)])));
        Ok(())
    }

    /// Reads feature report `id` into `buf`, whose first byte becomes the report number. Reading a
    /// feature report sends only its number and changes nothing on the device. Returns how many bytes
    /// came, the report number included.
    pub fn read_numbered(&mut self, id: u8, buf: &mut [u8]) -> Result<usize> {
        self.read_numbered_from(false, id, buf)
    }

    /// [`Io::read_numbered`] from the second collection when the connection has one (Windows,
    /// where a SinoWealth mouse's configuration block can live on a collection of its own), else
    /// from the main one.
    pub fn read_numbered_second(&mut self, id: u8, buf: &mut [u8]) -> Result<usize> {
        self.read_numbered_from(true, id, buf)
    }

    fn read_numbered_from(&mut self, second: bool, id: u8, buf: &mut [u8]) -> Result<usize> {
        buf.fill(0);
        buf[0] = id;
        let target = if second { self.short.as_deref().unwrap_or(&*self.hid) } else { &*self.hid };
        let n = target.get_feature(buf)?;
        let shown = n.min(buf.len()).min(NUMBERED_SHOWN);
        self.note(format!("  ← feature {id}, {n} bytes: {}", hex(&buf[..shown])));
        Ok(n)
    }

    /// Fills `reply` with the first input report of at least its length, within `timeout`.
    pub fn read_at_least(&mut self, reply: &mut [u8], timeout: Duration) -> Result<()> {
        let mut scratch = [0u8; 256];
        let end = Instant::now() + timeout;
        loop {
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(Error::Timeout);
            }
            let n = self.hid.read_timeout(&mut scratch, left.as_millis().clamp(1, 1000) as i32)?;
            if n >= reply.len() && n > 0 {
                reply.copy_from_slice(&scratch[..reply.len()]);
                self.note(format!("  ← {}", hex(&scratch[..n.min(16)])));
                return Ok(());
            }
        }
    }

    /// Sends `payload` as an output report without a report number, and returns the first input
    /// report of exactly `reply.len()` bytes that arrives within `timeout`. Shorter or longer
    /// reports (a mouse's movements, on the same interface) are skipped. Answers left waiting from
    /// before are dropped first.
    pub fn output_query(&mut self, payload: &[u8], reply: &mut [u8], timeout: Duration) -> Result<()> {
        self.output_exchange(payload, reply, timeout, |_| true)
    }

    /// Sends `report` as an output report whose first byte is its report number, not 0 (the
    /// Nordic mice), checked against the list like every other command, report number included, and
    /// returns the first input report of `reply.len()` bytes that `answers` accepts within
    /// `timeout`.
    pub fn numbered_output_exchange(
        &mut self,
        report: &[u8],
        reply: &mut [u8],
        timeout: Duration,
        answers: impl Fn(&[u8]) -> bool,
    ) -> Result<()> {
        if report.first().is_none_or(|&id| id == 0) {
            return Err(Error::Invalid("a numbered output report needs its number".into()));
        }
        let command = self.command(report)?;
        self.logged(&command, report, self.hid.write(report).map(|_| ()))?;
        let mut scratch = [0u8; 256];
        let end = Instant::now() + timeout;
        loop {
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                self.note(format!("{} → no answer", hex(&report[..report.len().min(6)])));
                return Err(Error::Timeout);
            }
            let n = self.hid.read_timeout(&mut scratch, left.as_millis().clamp(1, 1000) as i32)?;
            if n == reply.len() && answers(&scratch[..n]) {
                reply.copy_from_slice(&scratch[..n]);
                self.note(format!("{} → {}", hex(&report[..report.len().min(6)]), hex(reply)));
                return Ok(());
            }
        }
    }

    /// Logitech HID++: sends `report`, whose first byte is its report number (0x10 short, 0x11
    /// long, 0x12 very long), and returns the first report from the device, of any length, that
    /// `answers` accepts within `timeout`. A short or very long report goes out through the second
    /// collection when it has a path of its own; answers are read from both collections. `quiet`:
    /// the exchange is not kept for the test report (the driver keeps a summary instead).
    pub fn hidpp_exchange(
        &mut self,
        report: &[u8],
        timeout: Duration,
        quiet: bool,
        answers: impl Fn(&[u8]) -> bool,
    ) -> Result<Vec<u8>> {
        if !matches!(report.first(), Some(0x10..=0x12)) {
            return Err(Error::Invalid("a HID++ report starts with 0x10, 0x11 or 0x12".into()));
        }
        let command = self.command(report)?;
        let mut scratch = [0u8; 64];
        for hid in std::iter::once(&self.hid).chain(self.short.as_ref()) {
            for _ in 0..64 {
                if hid.read_timeout(&mut scratch, 0)? == 0 {
                    break;
                }
            }
        }
        let out = match (&self.short, report[0]) {
            (Some(short), 0x10 | 0x12) => short,
            _ => &self.hid,
        };
        let sent = out.write(report).map(|_| ());
        self.logged(&command, report, sent)?;
        let end = Instant::now() + timeout;
        // With two collections each is asked in turn, briefly.
        let slice = if self.short.is_some() { 5 } else { 1000 };
        loop {
            for hid in std::iter::once(&self.hid).chain(self.short.as_ref()) {
                let left = end.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    self.note(format!("{} → no answer", hex(&report[..report.len().min(7)])));
                    return Err(Error::Timeout);
                }
                let n = hid.read_timeout(&mut scratch, (left.as_millis() as i32).clamp(1, slice))?;
                if n > 0 && answers(&scratch[..n]) {
                    let answer = scratch[..n].to_vec();
                    if !quiet {
                        self.note(format!("{} → {}", hex(&report[..report.len().min(7)]), hex(&answer)));
                    }
                    return Ok(answer);
                }
            }
        }
    }

    /// The report descriptor of the collection, kept for the test report. Nothing is sent to the
    /// device's configuration.
    pub fn report_descriptor(&mut self) -> Result<Vec<u8>> {
        let mut buf = vec![0u8; 4096];
        let n = self.hid.report_descriptor(&mut buf)?;
        buf.truncate(n.min(4096));
        self.note(format!("report descriptor, {n} bytes: {}", hex(&buf)));
        Ok(buf)
    }

    /// The report descriptor of the second collection, when the connection has one, kept for the
    /// test report.
    pub fn report_descriptor_second(&mut self) -> Result<Vec<u8>> {
        let Some(short) = &self.short else {
            return Err(Error::Invalid("no second collection".into()));
        };
        let mut buf = vec![0u8; 4096];
        let n = short.report_descriptor(&mut buf)?;
        buf.truncate(n.min(4096));
        self.note(format!("second report descriptor, {n} bytes: {}", hex(&buf)));
        Ok(buf)
    }

    /// The next input report of `reply.len()` bytes that `answers` accepts, within `timeout`,
    /// without sending anything: the second answer of a request answered twice.
    pub fn read_matching(
        &mut self,
        reply: &mut [u8],
        timeout: Duration,
        answers: impl Fn(&[u8]) -> bool,
    ) -> Result<()> {
        let mut scratch = [0u8; 256];
        let end = Instant::now() + timeout;
        loop {
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(Error::Timeout);
            }
            let n = self.hid.read_timeout(&mut scratch, left.as_millis().clamp(1, 1000) as i32)?;
            if n == reply.len() && answers(&scratch[..n]) {
                reply.copy_from_slice(&scratch[..n]);
                self.note(format!("  ← {}", hex(reply)));
                return Ok(());
            }
        }
    }

    /// The next input report, whatever it is, within `timeout`, or `None`: from the second collection when the
    /// connection has one (Windows, where the Attack Shark X11 sends its own reports on a collection of its own), else
    /// from the main one. Nothing is sent.
    pub fn next_report_second(&mut self, timeout: Duration) -> Result<Option<Vec<u8>>> {
        let mut scratch = [0u8; 256];
        let source = self.short.as_deref().unwrap_or(&*self.hid);
        let n = source.read_timeout(&mut scratch, timeout.as_millis().min(1000) as i32)?;
        if n == 0 {
            return Ok(None);
        }
        self.note(format!("  ← {}", hex(&scratch[..n.min(16)])));
        Ok(Some(scratch[..n].to_vec()))
    }

    /// Keeps a line for the test report.
    pub fn note_line(&mut self, line: String) {
        self.note(line);
    }

    /// [`Io::output_query`] that takes only an input report `answers` accepts: reports the device
    /// sends by itself on the same interface, of the same length, are skipped too.
    pub fn output_exchange(
        &mut self,
        payload: &[u8],
        reply: &mut [u8],
        timeout: Duration,
        answers: impl Fn(&[u8]) -> bool,
    ) -> Result<()> {
        let command = self.command(payload)?;
        let mut scratch = [0u8; 256];
        for _ in 0..64 {
            if self.hid.read_timeout(&mut scratch, 0)? == 0 {
                break;
            }
        }
        let mut report = Vec::with_capacity(payload.len() + 1);
        report.push(0);
        report.extend_from_slice(payload);
        self.logged(&command, payload, self.hid.write(&report).map(|_| ()))?;
        let end = Instant::now() + timeout;
        loop {
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                self.note(format!("{} → no answer", hex(&payload[..payload.len().min(4)])));
                return Err(Error::Timeout);
            }
            let n = self.hid.read_timeout(&mut scratch, left.as_millis().clamp(1, 1000) as i32)?;
            if n == reply.len() && answers(&scratch[..n]) {
                reply.copy_from_slice(&scratch[..n]);
                self.note(format!("{} → {}", hex(&payload[..payload.len().min(4)]), hex(reply)));
                return Ok(());
            }
        }
    }

    /// [`Io::output_exchange`] for a device that answers on another interface than the one it is asked on (the
    /// Corsair mice of the older protocol): the request goes out on the first collection, and the answer is taken from
    /// the second collection, if the connection has one, or from the first. Both are emptied first, and then asked in
    /// turn, briefly.
    pub fn output_exchange_both(
        &mut self,
        payload: &[u8],
        reply: &mut [u8],
        timeout: Duration,
        answers: impl Fn(&[u8]) -> bool,
    ) -> Result<()> {
        let command = self.command(payload)?;
        let mut scratch = [0u8; 256];
        for hid in std::iter::once(&self.hid).chain(self.short.as_ref()) {
            for _ in 0..64 {
                if hid.read_timeout(&mut scratch, 0)? == 0 {
                    break;
                }
            }
        }
        let mut report = Vec::with_capacity(payload.len() + 1);
        report.push(0);
        report.extend_from_slice(payload);
        self.logged(&command, payload, self.hid.write(&report).map(|_| ()))?;
        let end = Instant::now() + timeout;
        let slice = if self.short.is_some() { 5 } else { 1000 };
        loop {
            for hid in std::iter::once(&self.hid).chain(self.short.as_ref()) {
                let left = end.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    self.note(format!("{} → no answer", hex(&payload[..payload.len().min(4)])));
                    return Err(Error::Timeout);
                }
                let n = hid.read_timeout(&mut scratch, (left.as_millis() as i32).clamp(1, slice))?;
                if n == reply.len() && answers(&scratch[..n]) {
                    reply.copy_from_slice(&scratch[..n]);
                    self.note(format!("{} → {}", hex(&payload[..payload.len().min(4)]), hex(reply)));
                    return Ok(());
                }
            }
        }
    }
}

/// The report descriptor declares keys that are typed: the Keyboard/Keypad usage page (0x07), or a
/// keyboard or keypad of the Generic Desktop page. A long item, which no keyboard needs, counts as
/// one too: the descriptor cannot be checked.
pub fn descriptor_carries_typing(descriptor: &[u8]) -> bool {
    let mut page = 0u32;
    let mut i = 0;
    while i < descriptor.len() {
        let prefix = descriptor[i];
        if prefix == 0xFE {
            return true;
        }
        let size = match prefix & 0x03 {
            3 => 4,
            n => n as usize,
        };
        let Some(bytes) = descriptor.get(i + 1..i + 1 + size) else { return true };
        let value = bytes.iter().rev().fold(0u32, |v, &b| (v << 8) | b as u32);
        match prefix & 0xFC {
            // Usage Page
            0x04 => {
                page = value;
                if page == 0x07 {
                    return true;
                }
            }
            // Usage, Usage Minimum, Usage Maximum: with their page in the high bytes when they have four.
            0x08 | 0x18 | 0x28 => {
                let (p, u) = if size == 4 { (value >> 16, value & 0xFFFF) } else { (page, value) };
                if p == 0x07 || (p == 0x01 && matches!(u, 0x06 | 0x07)) {
                    return true;
                }
            }
            _ => {}
        }
        i += 1 + size;
    }
    false
}

/// On Linux: the hidraw node at `path` declares typed keys (see [`descriptor_carries_typing`]), or
/// its descriptor cannot be read. A keyboard's node is opened only if not, whatever rule opened it.
/// Elsewhere the system keeps typed keys from other programs by itself: always `false`.
pub fn node_carries_typing(path: &str) -> bool {
    if !cfg!(target_os = "linux") {
        return false;
    }
    let Some(name) = path.strip_prefix("/dev/").filter(|n| n.starts_with("hidraw") && !n.contains('/')) else {
        return true;
    };
    std::fs::read(format!("/sys/class/hidraw/{name}/device/report_descriptor"))
        .map_or(true, |d| descriptor_carries_typing(&d))
}

/// Looks for a value in a list of (value, label) pairs.
pub fn label_of(values: &[(u16, String)], value: u16) -> Option<&str> {
    values.iter().find(|(v, _)| *v == value).map(|(_, l)| l.as_str())
}

/// The settings in `wanted` the device does not accept, as an error.
pub fn check_settings(limits: &Limits, current: &Settings, wanted: &Settings) -> Result<()> {
    if wanted.dpi_levels != current.dpi_levels {
        let dpi = limits.dpi.ok_or_else(|| Error::Invalid("the DPI of this device is not changed".into()))?;
        if wanted.dpi_levels.len() != current.dpi_levels.len() {
            return Err(Error::Invalid(format!("this device has {} DPI levels", current.dpi_levels.len())));
        }
        if let Some(bad) = wanted.dpi_levels.iter().find(|&&d| !dpi.accepts(d)) {
            return Err(Error::Invalid(format!(
                "{bad} DPI: this device takes {} to {} DPI in steps of {}",
                dpi.min, dpi.max, dpi.step
            )));
        }
    }
    if wanted.polling_hz != current.polling_hz && !wanted.polling_hz.is_some_and(|hz| limits.polling_hz.contains(&hz)) {
        return Err(Error::Invalid(format!("polling rate {:?} Hz", wanted.polling_hz)));
    }
    if wanted.options.keys().ne(current.options.keys()) {
        return Err(Error::Invalid("unknown setting".into()));
    }
    for (id, value) in &wanted.options {
        if current.options.get(id) == Some(value) {
            continue;
        }
        let choice = limits
            .options
            .iter()
            .find(|c| c.id == id)
            .ok_or_else(|| Error::Invalid(format!("{id} is not changed on this device")))?;
        if label_of(&choice.values, *value).is_none() {
            return Err(Error::Invalid(format!("{}: value {value}", choice.label)));
        }
    }
    if wanted.leds.len() != current.leds.len() {
        return Err(Error::Invalid(format!("this device has {} LEDs", current.leds.len())));
    }
    for (i, (new, old)) in wanted.leds.iter().zip(&current.leds).enumerate() {
        if new == old {
            continue;
        }
        let led = limits.leds.get(i).ok_or_else(|| Error::Invalid(format!("LED {} is not changed", i + 1)))?;
        if new.mode != old.mode && !led.modes.iter().any(|(m, _)| *m == new.mode) {
            return Err(Error::Invalid(format!("{}: mode {}", led.name, new.mode)));
        }
        let step_ok = |b: u8| led.brightness_step.is_some_and(|step| b <= 100 && b.is_multiple_of(step));
        if new.brightness != old.brightness && !new.brightness.is_some_and(step_ok) {
            return Err(Error::Invalid(format!("{}: brightness", led.name)));
        }
        if new.color != old.color && !led.color {
            return Err(Error::Invalid(format!("{}: colour", led.name)));
        }
    }
    if wanted.key_colors != current.key_colors {
        let colors =
            limits.key_colors.as_ref().ok_or_else(|| Error::Invalid("the colours per key are not changed".into()))?;
        if wanted.key_colors.len() != current.key_colors.len() || wanted.key_colors.len() != colors.keys.len() {
            return Err(Error::Invalid(format!("this keyboard has {} colours per key", current.key_colors.len())));
        }
    }
    if wanted.keys != current.keys {
        let keys = limits.keys.as_ref().ok_or_else(|| Error::Invalid("the keys are not changed".into()))?;
        if wanted.keys.len() != current.keys.len() || wanted.keys.len() != keys.factory.len() {
            return Err(Error::Invalid(format!("this keyboard has {} key table entries", current.keys.len())));
        }
        for (i, (new, old)) in wanted.keys.iter().zip(&current.keys).enumerate() {
            if new == old {
                continue;
            }
            if keys.factory[i].is_none() || !old.changeable() {
                return Err(Error::Invalid(format!("key table entry {i} is not changed")));
            }
            if !keys.actions.contains(new) {
                return Err(Error::Invalid(format!("key table entry {i}: {new:?} is not offered")));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod fake {
    //! A simulated device for the drivers' tests: answers through a closure, records what is sent.
    use std::collections::VecDeque;
    use std::sync::{Arc, Mutex};

    use super::*;

    type Answer = Box<dyn FnMut(&[u8]) -> Vec<Vec<u8>> + Send>;
    type FeatureAnswer = Box<dyn FnMut(&[u8]) -> Vec<u8> + Send>;
    /// Gets each numbered feature report sent, its number included; `false`: the device refuses it.
    type SetNumbered = Box<dyn FnMut(&[u8]) -> bool + Send>;
    /// Answers a read of a numbered feature report (number included), or `None`: no such report.
    type GetNumbered = Box<dyn FnMut(u8) -> Option<Vec<u8>> + Send>;

    #[derive(Clone)]
    pub struct FakeHid(pub Arc<Mutex<FakeState>>);

    pub struct FakeState {
        pub sent: Vec<Vec<u8>>,
        pub pending: VecDeque<Vec<u8>>,
        answer: Answer,
        /// Answers a feature report (without its report number) with the next one to read.
        pub on_feature: Option<FeatureAnswer>,
        feature_answer: Option<Vec<u8>>,
        /// A device whose feature reports have numbers (SinoWealth): replaces `on_feature`.
        pub numbered: Option<(SetNumbered, GetNumbered)>,
        /// A device whose output reports have numbers (the Nordic mice): `answer` gets them whole.
        pub numbered_output: bool,
        /// The report descriptor, if the device gives one.
        pub descriptor: Option<Vec<u8>>,
    }

    impl FakeHid {
        /// `answer` gets every output report (without the report number) and returns the input
        /// reports the device sends back.
        pub fn new(answer: impl FnMut(&[u8]) -> Vec<Vec<u8>> + Send + 'static) -> Self {
            FakeHid(Arc::new(Mutex::new(FakeState {
                sent: Vec::new(),
                pending: VecDeque::new(),
                answer: Box::new(answer),
                on_feature: None,
                feature_answer: None,
                numbered: None,
                numbered_output: false,
                descriptor: None,
            })))
        }

        pub fn sent(&self) -> Vec<Vec<u8>> {
            self.0.lock().unwrap().sent.clone()
        }
    }

    impl Hid for FakeHid {
        fn write(&self, data: &[u8]) -> Result<usize> {
            let mut state = self.0.lock().unwrap();
            let payload = if state.numbered_output {
                assert_ne!(data[0], 0, "this device's output reports have numbers");
                data.to_vec()
            } else {
                assert_eq!(data[0], 0, "output reports are sent with report number 0");
                data[1..].to_vec()
            };
            let answers = (state.answer)(&payload);
            state.sent.push(payload);
            state.pending.extend(answers);
            Ok(data.len())
        }
        fn read_timeout(&self, buf: &mut [u8], _timeout_ms: i32) -> Result<usize> {
            let mut state = self.0.lock().unwrap();
            match state.pending.pop_front() {
                Some(r) => {
                    buf[..r.len()].copy_from_slice(&r);
                    Ok(r.len())
                }
                None => Ok(0),
            }
        }
        fn send_feature(&self, data: &[u8]) -> Result<()> {
            let mut state = self.0.lock().unwrap();
            if state.numbered.is_some() {
                assert_ne!(data[0], 0, "this device's feature reports have numbers");
                if !(state.numbered.as_mut().unwrap().0)(data) {
                    let message = format!("feature report {} refused", data[0]);
                    return Err(Error::Hid(hidapi::HidError::HidApiError { message }));
                }
                state.sent.push(data.to_vec());
                return Ok(());
            }
            assert_eq!(data[0], 0, "feature reports are sent with report number 0");
            state.sent.push(data[1..].to_vec());
            let answer = state.on_feature.as_mut().map(|f| f(&data[1..]));
            state.feature_answer = answer;
            Ok(())
        }
        fn report_descriptor(&self, buf: &mut [u8]) -> Result<usize> {
            let state = self.0.lock().unwrap();
            let d = state.descriptor.as_ref().ok_or_else(|| Error::Invalid("no report descriptor".into()))?;
            buf[..d.len()].copy_from_slice(d);
            Ok(d.len())
        }
        fn get_feature(&self, buf: &mut [u8]) -> Result<usize> {
            let mut state = self.0.lock().unwrap();
            if let Some((_, get)) = state.numbered.as_mut() {
                let id = buf[0];
                let answer = get(id).ok_or_else(|| Error::Protocol(format!("no feature report {id}")))?;
                let n = answer.len().min(buf.len());
                buf[..n].copy_from_slice(&answer[..n]);
                return Ok(answer.len());
            }
            match &state.feature_answer {
                Some(a) => {
                    buf[0] = 0;
                    buf[1..=a.len()].copy_from_slice(a);
                    Ok(a.len() + 1)
                }
                None => Ok(0),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fake::FakeHid;
    use super::*;

    const COMMANDS: &[Command] = &[
        Command { prefix: &[0x12, 0x04], at: 0, effect: Effect::Read, name: "read" },
        Command { prefix: &[0x51, 0x31], at: 0, effect: Effect::Change, name: "change" },
    ];

    fn echo() -> FakeHid {
        FakeHid::new(|p| vec![vec![0x01; 8], p.iter().copied().chain(std::iter::repeat(0)).take(64).collect()])
    }

    #[test]
    fn read_only_mode_lets_only_reads_through_every_way_of_sending() {
        const HIDPP: &[Command] = &[
            Command { prefix: &[0x11, 0x00, 0x82], at: 0, effect: Effect::Change, name: "hidpp change" },
            Command { prefix: &[0x10, 0x00, 0x83], at: 0, effect: Effect::Read, name: "hidpp read" },
        ];
        const NUMBERED: &[Command] = &[Command { prefix: &[0x05, 0x01], at: 0, effect: Effect::Save, name: "save" }];
        let device = "io read-only test";
        let hid = echo();
        let mut commands = COMMANDS.to_vec();
        commands.extend_from_slice(HIDPP);
        commands.extend_from_slice(NUMBERED);
        let mut io = Io::new(Box::new(hid.clone()), commands, true).with_device(device.into());
        let mut reply = [0u8; 64];
        let wait = Duration::from_millis(20);
        let read_only = crate::writes::test::read_only_mode();
        let refused = |result: Result<()>| assert!(matches!(result, Err(Error::ReadOnly)), "{result:?}");
        refused(io.output_query(&[0x51, 0x31, 0], &mut reply, wait));
        refused(io.output_exchange(&[0x51, 0x31, 0], &mut reply, wait, |_| true));
        refused(io.send(&[0x51, 0x31, 0], false));
        refused(io.send(&[0x51, 0x31, 0], true));
        refused(io.feature_query(&[0x51, 0x31, 0], wait, |_| true).map(|_: [u8; 3]| ()));
        refused(io.send_numbered(&[0x05, 0x01, 0x02]));
        refused(io.send_numbered_second(&[0x05, 0x01, 0x02]));
        refused(io.numbered_output_exchange(&[0x05, 0x01, 0x02], &mut reply, wait, |_| true));
        refused(io.hidpp_exchange(&[0x11, 0x00, 0x82, 0x63, 0, 0, 0], wait, false, |_| true).map(|_| ()));
        assert!(hid.sent().is_empty(), "nothing reached the device: {:?}", hid.sent());
        // Reads still go out: PeriHub needs them to show the device.
        io.output_query(&[0x12, 0x04, 0], &mut reply, wait).unwrap();
        assert_eq!(hid.sent(), [vec![0x12, 0x04, 0]]);
        let log = crate::writes::test::entries_of(device);
        assert_eq!(log.len(), 9);
        assert!(log.iter().all(|e| e.result == crate::writes::REFUSED));
        assert_eq!((log[0].kind.as_str(), log[0].data.as_str()), ("change", "51 31 00"));

        // Off again: the same connection sends changes, and the log keeps them.
        drop(read_only);
        io.send(&[0x51, 0x31, 0], false).unwrap();
        assert_eq!(hid.sent().len(), 2);
        let log = crate::writes::test::entries_of(device);
        assert_eq!(log.last().map(|e| e.result.as_str()), Some("ok"));
        assert_eq!(log.len(), 10, "reads are not kept in the write log");
    }

    #[test]
    fn only_listed_commands_are_sent_and_reads_only_when_read_only() {
        let hid = echo();
        let mut io = Io::new(Box::new(hid.clone()), COMMANDS.to_vec(), false);
        let mut reply = [0u8; 64];
        io.output_query(&[0x12, 0x04, 0], &mut reply, Duration::from_millis(50)).unwrap();
        assert_eq!(reply[..2], [0x12, 0x04], "the short report in front was skipped");
        assert!(io.output_query(&[0x51, 0x31, 0], &mut reply, Duration::from_millis(50)).is_err());
        assert!(io.output_query(&[0x50, 0x03], &mut reply, Duration::from_millis(50)).is_err());
        assert_eq!(hid.sent().len(), 1, "refused commands never reach the device");

        let mut io = Io::new(Box::new(hid.clone()), COMMANDS.to_vec(), true);
        io.output_query(&[0x51, 0x31, 0], &mut reply, Duration::from_millis(50)).unwrap();
        assert!(io.output_query(&[0x50, 0x03], &mut reply, Duration::from_millis(50)).is_err(), "not listed");
        assert_eq!(hid.sent().len(), 2);
    }

    #[test]
    fn hidpp_short_requests_go_through_the_short_collection_and_answers_come_from_both() {
        const HIDPP: &[Command] = &[
            Command { prefix: &[0x10, 0x00, 0x83, 0x63], at: 0, effect: Effect::Read, name: "read" },
            Command { prefix: &[0x11, 0x00, 0x82, 0x63], at: 0, effect: Effect::Change, name: "change" },
        ];
        // Windows: the long answer to a short request arrives on the long collection.
        let long = FakeHid::new(|_| vec![vec![0x11, 0x00, 0x82, 0x63, 0, 0, 0]]);
        long.0.lock().unwrap().numbered_output = true;
        let long_state = long.0.clone();
        let short = FakeHid::new(move |_| {
            let mut answer = vec![0x11, 0x00, 0x83, 0x63, 0x20, 0x00, 0x20, 0x00];
            answer.resize(20, 0);
            long_state.lock().unwrap().pending.push_back(answer);
            vec![vec![0x10, 0x00, 0x41, 0x04, 0, 0, 0]]
        });
        short.0.lock().unwrap().numbered_output = true;
        let mut io = Io::new(Box::new(long.clone()), HIDPP.to_vec(), true).with_short(Some(Box::new(short.clone())));
        let accept = |sub: u8| move |r: &[u8]| r[2] == sub && r[3] == 0x63;
        let answer =
            io.hidpp_exchange(&[0x10, 0x00, 0x83, 0x63, 0, 0, 0], Duration::from_millis(100), false, accept(0x83));
        assert_eq!(answer.unwrap()[4], 0x20);
        assert_eq!(short.sent(), [vec![0x10, 0x00, 0x83, 0x63, 0, 0, 0]]);
        assert!(long.sent().is_empty());
        let mut set = vec![0x11, 0x00, 0x82, 0x63, 0x21, 0, 0x21, 0];
        set.resize(20, 0);
        io.hidpp_exchange(&set, Duration::from_millis(100), false, accept(0x82)).unwrap();
        assert_eq!(long.sent(), [set], "a long report goes through the long collection");
        assert!(
            io.hidpp_exchange(&[0x10, 0x00, 0x80, 0x0F, 0, 1, 0], Duration::from_millis(10), false, |_| true).is_err()
        );
        assert_eq!(short.sent().len(), 1, "not listed: never sent");
    }

    #[test]
    fn typed_keys_are_found_in_a_descriptor() {
        // A boot keyboard: Generic Desktop, Keyboard, then the Keyboard/Keypad page.
        assert!(descriptor_carries_typing(&[0x05, 0x01, 0x09, 0x06, 0xA1, 0x01, 0x05, 0x07, 0xC0]));
        // A keyboard usage alone, and one with its page in a four-byte usage.
        assert!(descriptor_carries_typing(&[0x05, 0x01, 0x09, 0x06, 0xA1, 0x01, 0xC0]));
        assert!(descriptor_carries_typing(&[0x0B, 0x06, 0x00, 0x01, 0x00, 0xA1, 0x01, 0xC0]));
        // Consumer control (media keys) and a vendor collection carry nothing typed.
        assert!(!descriptor_carries_typing(&[0x05, 0x0C, 0x09, 0x01, 0xA1, 0x01, 0x19, 0x00, 0x2A, 0x3C, 0x02, 0xC0]));
        assert!(!descriptor_carries_typing(&[0x06, 0x01, 0xFF, 0x09, 0x10, 0xA1, 0x01, 0x85, 0xF0, 0xC0]));
        // A cut descriptor cannot be checked.
        assert!(descriptor_carries_typing(&[0x06, 0x01]));
    }

    #[test]
    fn no_answer_is_a_timeout() {
        let hid = FakeHid::new(|_| Vec::new());
        let mut io = Io::new(Box::new(hid), COMMANDS.to_vec(), false);
        let mut reply = [0u8; 64];
        assert!(matches!(io.output_query(&[0x12, 0x04], &mut reply, Duration::from_millis(20)), Err(Error::Timeout)));
    }

    #[test]
    fn settings_outside_the_limits_are_refused() {
        let current = Settings {
            dpi_levels: vec![800, 1600],
            polling_hz: Some(1000),
            options: [("debounce".to_string(), 1)].into(),
            leds: vec![Led { mode: 0, brightness: Some(100), color: Rgb::WHITE }],
            ..Default::default()
        };
        let limits = Limits {
            dpi: Some(DpiLimits { min: 100, max: 12000, step: 100 }),
            polling_hz: vec![125, 250, 500, 1000],
            options: vec![Choice {
                id: "debounce",
                label: "Button response",
                values: vec![(0, "4 ms".into()), (1, "8 ms".into())],
            }],
            leds: vec![LedLimits {
                name: "Logo".into(),
                modes: vec![(0, "Static")],
                brightness_step: Some(25),
                color: true,
            }],
            ..Default::default()
        };
        let ok = |change: fn(&mut Settings)| {
            let mut s = current.clone();
            change(&mut s);
            check_settings(&limits, &current, &s).is_ok()
        };
        assert!(ok(|_| {}));
        assert!(ok(|s| s.dpi_levels[0] = 12000));
        assert!(!ok(|s| s.dpi_levels[0] = 12100));
        assert!(!ok(|s| s.dpi_levels[0] = 850));
        assert!(!ok(|s| s.dpi_levels.push(400)));
        assert!(!ok(|s| s.polling_hz = Some(2000)));
        assert!(!ok(|s| {
            s.options.insert("debounce".into(), 7);
        }));
        assert!(!ok(|s| {
            s.options.insert("other".into(), 0);
        }));
        assert!(!ok(|s| s.leds[0].mode = 2));
        assert!(!ok(|s| s.leds[0].brightness = Some(101)));
        assert!(!ok(|s| s.leds[0].brightness = Some(60)), "not a step of 25");
        assert!(ok(|s| s.leds[0].brightness = Some(75)));
        let mut no_dpi = limits.clone();
        no_dpi.dpi = None;
        let mut s = current.clone();
        s.dpi_levels[0] = 900;
        assert!(check_settings(&no_dpi, &current, &s).is_err(), "DPI shown but not changed");
    }

    #[test]
    fn colours_per_key_and_key_table_entries_outside_the_limits_are_refused() {
        let key = |usage| KeyAction::Key { usage };
        let current = Settings {
            key_colors: vec![Rgb::BLACK; 3],
            keys: vec![key(0x04), KeyAction::Fn, KeyAction::Other { bytes: vec![0xd0, 0xa2, 1] }, key(0x05)],
            ..Default::default()
        };
        let limits = Limits {
            key_colors: Some(KeyColorLimits {
                columns: 3,
                keys: vec![None; 3],
                note: String::new(),
                map: None,
                show_mode: None,
            }),
            keys: Some(KeyLimits {
                factory: vec![Some(key(0x04)), None, None, Some(key(0x06))],
                actions: vec![key(0x29), KeyAction::Modifier { bit: 1 }],
            }),
            ..Default::default()
        };
        let ok = |limits: &Limits, change: &dyn Fn(&mut Settings)| {
            let mut s = current.clone();
            change(&mut s);
            check_settings(limits, &current, &s).is_ok()
        };
        assert!(ok(&limits, &|s| s.key_colors[2] = Rgb::WHITE));
        assert!(!ok(&limits, &|s| s.key_colors.push(Rgb::WHITE)), "one LED more");
        assert!(ok(&limits, &|s| s.keys[0] = key(0x29)));
        assert!(ok(&limits, &|s| s.keys[3] = KeyAction::Modifier { bit: 1 }));
        assert!(!ok(&limits, &|s| s.keys[0] = key(0x2a)), "not offered");
        assert!(!ok(&limits, &|s| s.keys[1] = key(0x29)), "the Fn key");
        assert!(!ok(&limits, &|s| s.keys[2] = key(0x29)), "an entry no source describes");
        assert!(!ok(&limits, &|s| s.keys[0] = KeyAction::Fn), "Fn is not an action");
        assert!(
            !ok(&limits, &|s| {
                s.keys.pop();
            }),
            "one entry less"
        );
        let none = Limits::default();
        assert!(!ok(&none, &|s| s.key_colors[0] = Rgb::WHITE), "colours shown but not changed");
        assert!(!ok(&none, &|s| s.keys[0] = key(0x29)), "keys shown but not changed");
    }
}
