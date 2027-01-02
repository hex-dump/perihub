//! The thread of one device of another brand: reads it, and makes the experimental changes the
//! user asks for, the same way for every driver.
//!
//! A change: the settings are read again and checked against what the device accepts, a backup of
//! them is saved, the driver sends only what differs, and the settings are read back. A change
//! that does not read back is undone at once. One the user does not keep within the countdown is
//! undone too, also the next time the device is opened if PeriHub was closed in between.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use super::{
    BlindSetting, BlindValue, Command, Hid, Io, Model, PeripheralInfo, Protocol, Reading, Settings, asus, attack_shark,
    check_settings, coolermaster, corsair_legacy, corsair_legacy_mouse, evga, evision, logitech_g213, logitech_g600,
    logitech_hidpp10, logitech_pro_kda, mchose, memory, nordic, pulsar, qmk, razer, razer_keyboard, roccat, sinowealth,
    sinowealth_keyboard, sinowealth_keyboard_10c, sinowealth_receiver, steelseries, steelseries_apex, wraith, yjx,
};
use crate::config;
use crate::error::{Error, Result};
use crate::replay::{self, Event, Op, Transcript};
use crate::undo::{Opened, Undo};
use crate::worker::DeviceTask;

/// How a protocol reads and changes a device. A driver reaches the device only through [`Io`].
pub trait Driver: Send {
    /// The commands the driver may send: [`Io`] refuses every other one.
    fn commands(&self) -> Vec<Command>;
    /// The device can report its settings. If not, only [`Driver::send_blind`] changes it.
    fn readable(&self) -> bool {
        true
    }
    /// The settings of a device that cannot report them.
    fn blind_settings(&self) -> Vec<BlindSetting> {
        Vec::new()
    }
    /// Sending a setting takes the device over: a software mode in which it could stop typing. PeriHub then asks for the
    /// No warranty box first, refuses while another program drives the device, and gives it back with
    /// [`Driver::release`] unless the user confirms that it still works (see [`PeripheralTask::set_blind`]).
    fn takes_over(&self) -> bool {
        false
    }
    /// PeriHub has taken the device over and not given it back: from the first packet that does it on, also when a later
    /// one failed.
    fn holds(&self) -> bool {
        false
    }
    /// Gives a device taken over back to its own settings.
    fn release(&mut self, _io: &mut Io) -> Result<()> {
        Ok(())
    }
    /// Sends one setting to a device that cannot report it. Unless the setting is
    /// [`remembered`](BlindSetting::remembered), without saving it to the device's memory.
    fn send_blind(&mut self, _io: &mut Io, id: &str, _value: &BlindValue) -> Result<()> {
        Err(Error::Invalid(format!("{id}: this device's settings are changed together")))
    }
    /// What the driver sent that changed something, with the device's answer to each, newest last (a few dozen
    /// lines at most): kept in the page's information for test reports.
    fn sent(&self) -> Vec<String> {
        Vec::new()
    }
    /// The next reading must come from the device: called before a change and before an undo, for a driver that does not
    /// ask for everything at every reading.
    fn read_again(&mut self) {}
    /// Reads what the page shows, with read commands only.
    fn read(&mut self, io: &mut Io) -> Result<Reading>;
    /// Sends what turns `from` into `to`, only what differs. `to` was checked against the limits.
    fn apply(&mut self, io: &mut Io, from: &Settings, to: &Settings) -> Result<()>;
    /// Stores the settings in the device's memory, on devices that can.
    fn save(&mut self, io: &mut Io) -> Result<()>;
    fn can_save(&self) -> bool;
    /// `can_save` covers only a separate memory-only setting (such as a keyboard's startup effect), not DPI,
    /// brightness or polling rate.
    fn save_partial(&self) -> bool {
        false
    }
    /// Every change stays in the device's memory by itself (no separate save).
    fn changes_stay(&self) -> bool {
        false
    }
    /// What in the change from `from` to `to` the device stores in its memory as soon as it is sent, on a device
    /// whose other changes do not stay (such as a keyboard's startup effect): that change is made only with Save to
    /// memory, behind the No warranty box. `None`: nothing.
    fn stored_at_once(&self, _from: &Settings, _to: &Settings) -> Option<String> {
        None
    }
    /// Why the change from `from` to `to` cannot be saved to the memory, on a device that saves only some of its settings:
    /// nothing is sent then. `None`: it can.
    fn cannot_save(&self, _from: &Settings, _to: &Settings) -> Option<String> {
        None
    }
    /// The settings the device will read back for `wanted`, where the page's values do not map one to
    /// one onto the device's (a colour the device keeps as hue and saturation).
    fn normalize(&self, wanted: &Settings) -> Settings {
        wanted.clone()
    }
    /// Bytes of answers that tell one unit apart, such as a serial number: they are left out of the
    /// transcript of a test report.
    fn private_answers(&self) -> Vec<crate::replay::Private> {
        Vec::new()
    }
    /// Bytes to keep from the first reading of the device, such as the key table a keyboard had then, which
    /// names its keys once they are changed. The task writes them to the device's backup folder once, and hands
    /// them back with [`Driver::recall_first_reading`] before the first read every time the device is opened.
    fn first_reading(&self) -> Option<Vec<u8>> {
        None
    }
    /// What [`Driver::first_reading`] gave the first time, read back from the backup folder.
    fn recall_first_reading(&mut self, _bytes: &[u8]) {}
    /// Tells the driver which USB ids it drives, before the first read: for a driver that keeps a choice of the user
    /// per keyboard (such as the LED map of an EVision keyboard).
    fn identify(&mut self, _vendor_id: u16, _product_id: u16) {}
    /// A known variant sharing a USB ID, identified by the first read or by a later one.
    fn model_variant(&self) -> Option<&'static str> {
        None
    }
    /// Where the protocol is documented, for the page and the test report.
    fn source(&self) -> &'static str;
    fn profiles(&self) -> u8;
}

pub fn driver(model: &'static Model) -> Box<dyn Driver> {
    match model.protocol {
        Protocol::Asus(params) => Box::new(asus::Asus::new(params)),
        Protocol::AttackShark => Box::new(attack_shark::AttackShark::new()),
        Protocol::SteelSeries(params) => Box::new(steelseries::SteelSeries::new(params)),
        Protocol::SteelSeriesApex(params) => Box::new(steelseries_apex::Apex::new(params)),
        Protocol::Razer(params) => Box::new(razer::Razer::new(params)),
        Protocol::RazerKeyboard(params) => Box::new(razer_keyboard::RazerKeyboard::new(params)),
        Protocol::Sinowealth(params) => Box::new(sinowealth::Sinowealth::new(params)),
        Protocol::SinowealthReceiver => Box::new(sinowealth_receiver::SinowealthReceiver::new()),
        Protocol::SinowealthKeyboard => Box::new(sinowealth_keyboard::SinowealthKeyboard::new()),
        Protocol::SinowealthKeyboard10c => Box::new(sinowealth_keyboard_10c::SinowealthKeyboard10c::new()),
        Protocol::Qmk(params) => Box::new(qmk::Qmk::new(params)),
        Protocol::LogitechG213 => Box::new(logitech_g213::G213::new()),
        Protocol::LogitechProKda(board) => Box::new(logitech_pro_kda::ProKda::new(board)),
        Protocol::LogitechG600 => Box::new(logitech_g600::G600::new()),
        Protocol::LogitechHidpp10(params) => Box::new(logitech_hidpp10::Hidpp10::new(params)),
        Protocol::Roccat(params) => Box::new(roccat::Roccat::new(params)),
        Protocol::Pulsar(params) => Box::new(pulsar::Pulsar::new(params)),
        Protocol::CoolerMaster(params) => Box::new(coolermaster::CoolerMaster::new(params)),
        Protocol::CorsairLegacy(params) => Box::new(corsair_legacy::CorsairLegacy::new(params)),
        Protocol::CorsairLegacyMouse(params) => Box::new(corsair_legacy_mouse::CorsairLegacyMouse::new(params)),
        Protocol::Nordic(params) => Box::new(nordic::Nordic::new(params)),
        Protocol::Evga(params) => Box::new(evga::Evga::new(params)),
        Protocol::Evision(params) => Box::new(evision::Evision::new(params)),
        Protocol::Mchose => Box::new(mchose::Mchose::default()),
        Protocol::Yjx(params) => Box::new(yjx::Yjx::new(params)),
        Protocol::Wraith(params) => Box::new(wraith::Wraith::new(params)),
    }
}

/// Who a device is: from its model's table, or, for a keyboard PeriHub knows by its collection
/// rather than by its USB id (QMK), from what it says over USB.
#[derive(Debug, Clone)]
pub struct Identity {
    pub vendor_id: u16,
    pub product_id: u16,
    pub brand: String,
    pub name: String,
    /// The folder of its backups.
    pub folder: String,
    /// Which unit of the model it is, if it says (see [`crate::manager::unit_serial`]).
    pub unit: Option<String>,
}

impl Identity {
    pub fn of(model: &Model, product_id: u16) -> Self {
        Self {
            vendor_id: model.vendor_id,
            product_id,
            brand: model.brand.to_string(),
            name: model.name.to_string(),
            folder: format!("{}-{product_id:04x}", model.brand.to_lowercase()),
            unit: None,
        }
    }

    /// A QMK keyboard, by its USB ids and strings.
    pub fn qmk(
        model: &Model,
        vendor_id: u16,
        product_id: u16,
        manufacturer: Option<&str>,
        product: Option<&str>,
    ) -> Self {
        let (brand, name) = qmk::names(manufacturer, product, model);
        Self { vendor_id, product_id, brand, name, folder: format!("qmk-{vendor_id:04x}-{product_id:04x}"), unit: None }
    }
}

/// The device's buttons change its active DPI level and profile: read again this often.
const REFRESH: Duration = Duration::from_secs(5);
/// A device taken over is given back unless the user confirms that it still works (see [`PeripheralTask::keep_changes`]).
/// The interface counts down 15 seconds and gives it back itself; this is the fallback if the window was closed or
/// stopped answering.
const CONFIRM_WITHIN: Duration = Duration::from_secs(20);
/// How often PeriHub looks for other programs that drive a device it has taken over.
const PROGRAMS_CHECK: Duration = Duration::from_secs(20);
const SETTINGS_FILE: &str = "settings.json";
const RAW_FILE: &str = "answers.txt";
/// What the driver kept from the first reading of the device (see [`Driver::first_reading`]).
const FIRST_READING_FILE: &str = "first-reading.bin";

pub struct PeripheralTask {
    io: Io,
    driver: Box<dyn Driver>,
    pub info: PeripheralInfo,
    backups: PathBuf,
    /// The undo of the last change (see [`crate::undo`]).
    undo: Undo,
    /// The last change was also saved to the device's memory: undoing it saves too.
    last_saved: bool,
    /// The profile in use when the last change was made: its undo writes to that profile only.
    last_profile: Option<u8>,
    /// An undo was refused because the device is on another profile: no new change until it is done,
    /// or the new change would replace its backup.
    undo_waits_for: Option<u8>,
    last_refresh: Instant,
    /// The last reading had no settings yet (see [`Reading::waiting`]).
    waiting: bool,
    /// What the device's memory is taken to hold, for each profile (`None`: a device without profiles): the
    /// settings read the first time PeriHub saw that profile active, until a save to it is kept. The undo of a save
    /// puts this back, not what a kept Apply left in RAM, and never the settings of another profile: a device
    /// switched from one profile to another with its button loads the other one's.
    in_memory: BTreeMap<Option<u8>, Settings>,
    /// The calls of the first reading, and of the latest one, for the transcript.
    first_reading: Option<Vec<Event>>,
    latest_reading: Vec<Event>,
    /// What was sent to each remembered setting, by id: read from PeriHub's settings folder when the device was
    /// opened, and saved there after each send (see [`memory`]).
    histories: BTreeMap<&'static str, memory::History>,
    /// When a device just taken over is given back, unless the user keeps it.
    confirm_by: Option<Instant>,
    last_programs_check: Instant,
    /// Extra read-only diagnostic summary of HID collections seen when opening a split-collection
    /// device, included under `info.details` while `info.problem` is set.
    collections_note: Option<String>,
    /// Finds the other programs that drive a device this driver takes over; tests replace it.
    programs: fn() -> Vec<&'static str>,
}

impl Drop for PeripheralTask {
    fn drop(&mut self) {
        self.give_back();
        crate::battery::forget(&format!("peripheral:{}", self.info.key));
    }
}

impl PeripheralTask {
    /// `changes`: changes may be tried (PeriHub's app; never the command line).
    /// `short`: the short HID++ collection of a Logitech HID++ 1.0 mouse, when it has a path of its
    /// own (Windows).
    pub fn open(
        hid: Box<dyn Hid>,
        short: Option<Box<dyn Hid>>,
        model: &'static Model,
        who: Identity,
        changes: bool,
    ) -> Result<Self> {
        let backups = config::config_dir().join("backups").join(&who.folder);
        Self::start(hid, short, driver(model), model, who, changes, backups)
    }

    fn start(
        hid: Box<dyn Hid>,
        short: Option<Box<dyn Hid>>,
        mut driver: Box<dyn Driver>,
        model: &'static Model,
        who: Identity,
        changes: bool,
        backups: PathBuf,
    ) -> Result<Self> {
        let mut io = Io::new(hid, driver.commands(), changes)
            .with_short(short)
            .with_device(format!("{} {}", who.brand, who.name));
        driver.identify(who.vendor_id, who.product_id);
        if let Ok(first) = std::fs::read(backups.join(FIRST_READING_FILE)) {
            driver.recall_first_reading(&first);
        }
        let reading = driver.read(&mut io)?;
        let name = if let Some(variant) = driver.model_variant() {
            io = io.with_device(format!("{} {variant}", who.brand));
            variant.to_string()
        } else {
            who.name
        };
        let info = PeripheralInfo {
            key: format!("{:04x}:{:04x}", who.vendor_id, who.product_id),
            vendor_id: who.vendor_id,
            product_id: who.product_id,
            brand: who.brand,
            model: name,
            kind: model.kind,
            source: driver.source(),
            tested: crate::confirmed::model_confirmed(who.vendor_id, model.product_ids),
            profiles: driver.profiles(),
            firmware: None,
            battery: None,
            active_profile: None,
            active_dpi: None,
            readable: driver.readable(),
            settings: Settings::default(),
            limits: Default::default(),
            buttons: Vec::new(),
            details: Vec::new(),
            blind: driver.blind_settings(),
            sent: Vec::new(),
            editable: false,
            can_save: driver.can_save(),
            save_partial: driver.save_partial(),
            changes_stay: driver.changes_stay(),
            problem: None,
            pending_undo: false,
            raw: Vec::new(),
            transcript: String::new(),
            layout: None,
            blind_order: Vec::new(),
            takes_over: driver.takes_over(),
            taken_over: false,
            on_trial: false,
        };
        let mut task = Self {
            io,
            driver,
            info,
            undo: Undo::new(backups.clone(), who.unit),
            backups,
            last_saved: false,
            last_profile: None,
            undo_waits_for: None,
            last_refresh: Instant::now(),
            waiting: false,
            in_memory: BTreeMap::new(),
            first_reading: None,
            latest_reading: Vec::new(),
            histories: BTreeMap::new(),
            confirm_by: None,
            last_programs_check: Instant::now(),
            collections_note: None,
            programs: if cfg!(test) { Vec::new } else { crate::conflicts::corsair_programs_running },
        };
        task.take(reading);
        task.keep_first_reading();
        task.recall();
        log::info!(
            "{} {} connected (experimental, from {}): {}",
            task.info.brand,
            task.info.model,
            task.info.source,
            match (&task.info.problem, task.info.editable) {
                (Some(problem), _) => format!("read-only, {problem}"),
                (None, true) => "may be changed".into(),
                (None, false) => "read-only".into(),
            }
        );
        task.finish_pending_undo();
        // What the undo, if there was one, left: the memory now.
        task.in_memory.clear();
        task.note_memory();
        Ok(task)
    }

    /// Attaches a read-only HID collections diagnostic note shown under `info.details` while
    /// `info.problem` is set (for example, when a split-collection SinoWealth mouse fails to pair
    /// on Windows).
    pub fn with_collections_note(mut self, note: Option<String>) -> Self {
        self.collections_note = note;
        self.append_collections_note();
        self
    }

    fn append_collections_note(&mut self) {
        if self.info.problem.is_some()
            && let Some(note) = &self.collections_note
            && !self.info.details.iter().any(|(k, _)| k == "HID collections")
        {
            self.info.details.push(("HID collections".into(), note.clone()));
        }
    }

    /// Keeps what was read. Something that did not look as documented ends the changes for good.
    fn take(&mut self, reading: Reading) {
        if let Some(variant) = self.driver.model_variant()
            && variant != self.info.model
        {
            self.info.model = variant.to_string();
            self.io.set_device(format!("{} {variant}", self.info.brand));
        }
        self.waiting = reading.waiting;
        if let Some(problem) = &reading.problem {
            if self.info.problem.is_none() {
                log::warn!("{} {}: {problem}. Nothing will be changed on it.", self.info.brand, self.info.model);
            }
            self.io.forbid_changes();
        }
        self.info.firmware = reading.firmware;
        self.info.battery = reading.battery.map(|(level, charging)| super::Battery { level, charging });
        crate::battery::report(
            &format!("peripheral:{}", self.info.key),
            &format!("{} {}", self.info.brand, self.info.model),
            self.info.battery.map(|b| (b.level, b.charging, b.charging && b.level >= 100)),
        );
        self.info.active_profile = reading.active_profile;
        self.info.active_dpi = reading.active_dpi;
        self.info.settings = reading.settings;
        self.info.limits = reading.limits;
        self.info.buttons = reading.buttons;
        self.info.details = reading.details;
        self.info.sent = self.driver.sent();
        self.info.layout = reading.layout;
        self.info.problem = reading.problem.or(self.info.problem.take());
        self.append_collections_note();
        self.info.editable = self.io.changes_allowed() && !reading.waiting;
        self.info.profiles = self.driver.profiles();
        // A reading that asked nothing (a device taken over is not asked again) leaves what was there.
        let raw = self.io.take_raw();
        if !raw.is_empty() {
            self.info.raw = raw;
        }
        let events = self.io.take_transcript();
        match &self.first_reading {
            None => self.first_reading = Some(events),
            // A reading that only took what the device sent by itself does not replace one that asked it something.
            Some(_) if events.iter().any(|e| e.op != Op::Read) || self.latest_reading.is_empty() => {
                self.latest_reading = events;
            }
            Some(_) => {}
        }
        self.info.transcript = self.transcript().to_json();
        self.last_refresh = Instant::now();
        self.note_memory();
    }

    /// The first time a profile is seen active, its settings are what the memory holds for it.
    fn note_memory(&mut self) {
        if self.info.readable && !self.waiting {
            self.in_memory.entry(self.info.active_profile).or_insert_with(|| self.info.settings.clone());
        }
    }

    /// Every call to the device in full: the first reading, and the latest one when it differs
    /// (changes sent since are in it too). The bytes the driver names private are left out.
    pub fn transcript(&self) -> Transcript {
        let mut events = self.first_reading.clone().unwrap_or_default();
        if !self.latest_reading.is_empty()
            && self.first_reading.as_ref() != Some(&self.latest_reading)
            && replay::json_size(&events) + replay::json_size(&self.latest_reading) <= replay::REPORT_MAX
        {
            events.push(Event::mark("latest reading"));
            events.extend(self.latest_reading.iter().cloned());
        }
        replay::cut_to_fit(&mut events, replay::REPORT_MAX);
        replay::anonymize(&mut events, &self.driver.private_answers());
        let device = replay::Device {
            vendor_id: format!("{:04x}", self.info.vendor_id),
            product_id: format!("{:04x}", self.info.product_id),
            name: format!("{} {}", self.info.brand, self.info.model),
        };
        let commands = replay::Classifier::Commands(self.driver.commands());
        Transcript::recorded(device, replay::Family::Peripheral, events, &commands)
    }

    fn read(&mut self) -> Result<()> {
        let reading = self.driver.read(&mut self.io)?;
        self.take(reading);
        Ok(())
    }

    /// What the device shows now.
    pub fn info(&mut self) -> Result<PeripheralInfo> {
        self.read()?;
        Ok(self.info.clone())
    }

    /// Writes what the driver keeps from the first reading, once, on a connection opened to change things (the
    /// command line writes nothing). Before any change, so before anything PeriHub sends.
    fn keep_first_reading(&self) {
        let path = self.backups.join(FIRST_READING_FILE);
        if !self.io.granted() || path.exists() {
            return;
        }
        let Some(bytes) = self.driver.first_reading() else { return };
        if let Err(e) = std::fs::create_dir_all(&self.backups).and_then(|()| std::fs::write(&path, bytes)) {
            log::warn!("{} {}: the first reading could not be kept: {e}", self.info.brand, self.info.model);
        }
    }

    /// What PeriHub sent before to each remembered setting is read from its settings folder, and shown with the
    /// setting (see [`BlindSetting::remembered`]).
    fn recall(&mut self) {
        for setting in self.info.blind.iter_mut().filter(|b| b.remembered) {
            let history = memory::load(&self.info.key, setting.id);
            setting.last = history.last.clone();
            setting.previous = history.previous().cloned();
            self.histories.insert(setting.id, history);
        }
    }

    /// Keeps what was sent to a remembered setting, in memory and in PeriHub's settings folder. The device
    /// took the setting already: a folder that cannot be written only means a restart forgets it.
    fn remember(&mut self, index: usize, change: impl FnOnce(&mut memory::History)) {
        let setting = &mut self.info.blind[index];
        let history = self.histories.entry(setting.id).or_default();
        change(history);
        setting.last = history.last.clone();
        setting.previous = history.previous().cloned();
        if let Err(e) = memory::store(&self.info.key, setting.id, history) {
            log::warn!("{} {}: what was sent could not be kept for a restart: {e}", self.info.brand, self.info.model);
        }
    }

    fn blind_index(&self, id: &str) -> Result<usize> {
        self.info
            .blind
            .iter()
            .position(|b| b.id == id)
            .ok_or_else(|| Error::Invalid(format!("{id} is not a setting of this device")))
    }

    /// Sends one setting to a device that cannot report its settings. It cannot be read back or checked. Unless the
    /// setting is remembered (the device keeps it in its memory, and PeriHub keeps what it sent: see
    /// [`Self::put_back_blind`]), nothing is saved to the device's memory and unplugging it brings back what it has
    /// saved.
    ///
    /// A device that has to be taken over for it ([`Driver::takes_over`]) is given back when a packet fails, and unless
    /// [`Self::keep_changes`] is called within [`CONFIRM_WITHIN`]: its keys may not type meanwhile.
    pub fn set_blind(&mut self, id: &str, value: &BlindValue) -> Result<PeripheralInfo> {
        crate::writes::refuse_if_read_only()?;
        if !self.info.editable {
            return Err(Error::Invalid("this connection may not change anything".into()));
        }
        let index = self.blind_index(id)?;
        let held = self.driver.holds();
        if self.driver.takes_over() && !held {
            let others = (self.programs)();
            if !others.is_empty() {
                return Err(Error::Invalid(format!(
                    "quit {} first: two programs driving the same {} device can leave it unable to type",
                    others.join(" and "),
                    self.info.brand
                )));
            }
        }
        let mut result = self.driver.send_blind(&mut self.io, id, value);
        let raw = self.io.take_raw();
        if self.driver.holds() {
            if let Err(error) = &result {
                let back = if self.give_back() {
                    "The device was given back to its own settings."
                } else {
                    "Giving the device back to its own settings failed too: unplug it and plug it in again."
                };
                result = Err(Error::Protocol(format!("{error}. {back}")));
            } else if !held {
                log::info!("{} {}: taken over", self.info.brand, self.info.model);
                self.confirm_by = Some(Instant::now() + CONFIRM_WITHIN);
                self.last_programs_check = Instant::now();
            }
        } else {
            self.confirm_by = None;
        }
        self.info.taken_over = self.driver.holds();
        self.info.on_trial = self.confirm_by.is_some();
        // Also after a refusal: that is what a test report needs to show.
        self.info.sent = self.driver.sent();
        self.info.raw = raw;
        result?;
        let sent_id = self.info.blind[index].id;
        if self.driver.takes_over() && !self.driver.holds() {
            // The device was given back to its own settings: clear earlier session colours so they do not stay shown or
            // replayed by the lighting save test.
            for setting in self.info.blind.iter_mut().filter(|b| !b.remembered && b.id != sent_id) {
                setting.last = None;
            }
            self.info.blind_order.clear();
            self.info.blind[index].last = Some(value.clone());
            return Ok(self.info.clone());
        }
        self.info.blind_order.retain(|id| *id != sent_id);
        self.info.blind_order.push(sent_id);
        if self.info.blind[index].remembered {
            self.remember(index, |history| history.sent(value.clone()));
        } else {
            self.info.blind[index].last = Some(value.clone());
        }
        Ok(self.info.clone())
    }

    /// Gives a device PeriHub has taken over back to its own settings, and forgets what was sent to it, which it no longer
    /// shows. Nothing is sent to any other device. `false`: it could not be given back.
    pub fn give_back(&mut self) -> bool {
        self.confirm_by = None;
        self.info.on_trial = false;
        if !self.driver.holds() {
            return true;
        }
        // Also on a connection where something since looked wrong: it only undoes what PeriHub did.
        let allowed = self.io.changes_allowed();
        self.io.set_changes(true);
        let result = self.driver.release(&mut self.io);
        self.io.set_changes(allowed);
        self.info.sent = self.driver.sent();
        self.info.taken_over = self.driver.holds();
        match &result {
            Ok(()) => {
                log::info!("{} {}: given back to its own settings", self.info.brand, self.info.model);
                for setting in self.info.blind.iter_mut().filter(|b| !b.remembered) {
                    setting.last = None;
                    self.info.blind_order.retain(|id| *id != setting.id);
                }
            }
            Err(e) => log::warn!("{} {}: giving it back failed: {e}", self.info.brand, self.info.model),
        }
        result.is_ok()
    }

    /// Sends a remembered setting again as it was before the last change PeriHub made to it. Only what PeriHub itself
    /// sent can be put back: before its first change the device held something set by other software, which it
    /// cannot read.
    pub fn put_back_blind(&mut self, id: &str) -> Result<PeripheralInfo> {
        crate::writes::refuse_if_read_only()?;
        if !self.info.editable {
            return Err(Error::Invalid("this connection may not change anything".into()));
        }
        let index = self.blind_index(id)?;
        let previous = self.info.blind[index].previous.clone().ok_or_else(|| {
            Error::Invalid(
                "PeriHub has nothing from before to put back: it only knows what it sent itself, not what the device held before its first change".into(),
            )
        })?;
        let result = self.driver.send_blind(&mut self.io, id, &previous);
        self.info.sent = self.driver.sent();
        self.info.raw = self.io.take_raw();
        result?;
        self.remember(index, |history| {
            history.put_back();
        });
        Ok(self.info.clone())
    }

    /// Changes the settings, and also saves them to the device's memory if `save`. Undone unless
    /// kept (see [`Self::keep_changes`]). `profile`: the active profile the settings were edited on;
    /// if the device switched profile since, nothing is changed.
    pub fn change(&mut self, wanted: &Settings, save: bool, profile: Option<u8>) -> Result<PeripheralInfo> {
        crate::writes::refuse_if_read_only()?;
        self.finish_waiting_undo();
        if !self.info.editable {
            return Err(Error::Invalid(match &self.info.problem {
                Some(problem) => format!("nothing is changed on this device: {problem}"),
                None => "this connection may not change anything".into(),
            }));
        }
        if !self.info.readable {
            return Err(Error::Invalid("this device cannot report its settings: they are sent one at a time".into()));
        }
        if save && !self.info.can_save {
            return Err(Error::Invalid("this device has no memory to save to".into()));
        }
        self.driver.read_again();
        self.read()?;
        if !self.info.editable {
            return Err(Error::Invalid(format!("nothing is changed on this device: {:?}", self.info.problem)));
        }
        if let Some(waiting) = self.undo_waits_for {
            return Err(Error::Invalid(format!(
                "a change made on profile {waiting} is still waiting to be undone: switch the device back to profile {waiting}, then unplug it and plug it in again, and PeriHub puts the settings from before back. Until then nothing else is changed on it"
            )));
        }
        if profile.is_some() && profile != self.info.active_profile {
            return Err(Error::Invalid(format!(
                "the device switched to profile {} since the page was edited: nothing was changed, check the page and try again",
                self.info.active_profile.map(|p| p.to_string()).unwrap_or_else(|| "?".into())
            )));
        }
        let before = self.info.settings.clone();
        let wanted = &self.driver.normalize(wanted);
        check_settings(&self.info.limits, &before, wanted)?;
        if *wanted == before && !save {
            return Ok(self.info.clone());
        }
        if !save && let Some(what) = self.driver.stored_at_once(&before, wanted) {
            return Err(Error::Invalid(format!(
                "{what} is stored in the device's memory as soon as it is sent: use Save to memory, which asks for the No warranty box first"
            )));
        }
        if save && let Some(why) = self.driver.cannot_save(&before, wanted) {
            return Err(Error::Invalid(why));
        }
        // Undoing a save puts back what the memory held, not what a kept Apply left in RAM.
        // The profile's own: the device may have been switched to it since PeriHub connected (ASUS).
        let restore = match self.in_memory.get(&self.info.active_profile) {
            Some(memory) if save => memory.clone(),
            _ => before.clone(),
        };
        let id = self.backup(&restore)?;
        // What the undo needs after a restart: whether to save too, and the profile it was made on.
        let profile = self.info.active_profile.map(|p| p.to_string()).unwrap_or_default();
        self.undo.arm(id, &[if save { "save" } else { "change" }, &profile])?;
        self.last_saved = save;
        self.last_profile = self.info.active_profile;
        log::info!(
            "{} {}: changing {before:?} to {wanted:?}{}",
            self.info.brand,
            self.info.model,
            if save { ", and saving" } else { "" }
        );

        let result = self
            .driver
            .apply(&mut self.io, &before, wanted)
            .and_then(|()| if save { self.driver.save(&mut self.io) } else { Ok(()) });
        let read_back = result.and_then(|()| self.read()).and_then(|()| {
            if self.info.settings == *wanted {
                Ok(())
            } else {
                Err(Error::Protocol(format!("the device reads back {:?} instead of what was sent", self.info.settings)))
            }
        });
        if let Err(error) = read_back {
            return Err(match self.undo_last_change() {
                Ok(_) => Error::Protocol(format!("{error}. The settings from before were put back.")),
                Err(undo) => Error::Protocol(format!(
                    "{error}. Putting the settings from before back failed too ({undo}): unplug the device and plug it in again."
                )),
            });
        }
        self.undo.written();
        Ok(self.info.clone())
    }

    fn backup(&self, settings: &Settings) -> Result<String> {
        let json = serde_json::to_vec_pretty(settings)?;
        let raw = self.info.raw.join("\n");
        let dir =
            config::write_backup_in(&self.backups, "settings", &[(SETTINGS_FILE, &json), (RAW_FILE, raw.as_bytes())])?;
        // The folder name only: the full path would put the user's name in the log file.
        let id = dir.file_name().unwrap_or_default().to_string_lossy().into_owned();
        log::info!("{} {} backup saved: {id}", self.info.brand, self.info.model);
        Ok(id)
    }

    /// The user checked the device after a change and keeps it. `false`: too late, the change was undone already (see
    /// [`Undo::keep`]), or a device taken over was given back already.
    pub fn keep_changes(&mut self) -> bool {
        if self.driver.takes_over() {
            self.confirm_by = None;
            self.info.on_trial = false;
            return self.driver.holds();
        }
        let counting = self.undo.counting_down();
        let kept = self.undo.keep();
        if counting && self.last_saved {
            if self.info.active_profile == self.last_profile {
                self.in_memory.insert(self.last_profile, self.info.settings.clone());
            } else {
                // Read again the next time that profile is active.
                self.in_memory.remove(&self.last_profile);
            }
        }
        kept
    }

    /// Puts back the settings from before the last change, and saves them if that change was saved. A device taken over is
    /// given back.
    pub fn undo_last_change(&mut self) -> Result<PeripheralInfo> {
        if self.driver.takes_over() {
            return if self.give_back() {
                Ok(self.info.clone())
            } else {
                Err(Error::Protocol(
                    "the device could not be given back to its own settings: unplug it and plug it in again".into(),
                ))
            };
        }
        let id = self.undo.begin()?;
        let saved: Settings = serde_json::from_slice(&config::read_backup_file_in(&self.backups, &id, SETTINGS_FILE)?)?;
        self.driver.read_again();
        self.read()?;
        // The settings of one profile never go onto another: the backup and the pending undo stay
        // for when the device is back on its profile.
        if let Some(profile) = self.last_profile.filter(|&p| self.info.active_profile != Some(p)) {
            self.undo_waits_for = Some(profile);
            return Err(Error::Invalid(format!(
                "the device switched from profile {profile} to {} since the change, so nothing was put back yet: switch it back to profile {profile}, then unplug it and plug it in again, and PeriHub puts the settings from before back",
                self.info.active_profile.map(|p| p.to_string()).unwrap_or_else(|| "another one".into())
            )));
        }
        let now = self.info.settings.clone();
        // The undo goes through even on a connection where something since looked wrong: it only
        // sends back values the device itself gave.
        let allowed = self.io.changes_allowed();
        self.io.set_changes(true);
        let sent = (|| {
            if now != saved {
                self.driver.apply(&mut self.io, &now, &saved)?;
            }
            if self.last_saved {
                self.driver.save(&mut self.io)?;
            }
            Ok::<(), Error>(())
        })();
        self.io.set_changes(allowed);
        sent?;
        self.read()?;
        self.undo.done();
        self.undo_waits_for = None;
        if self.info.settings != saved {
            return Err(Error::Protocol(format!("after the undo the device reads {:?}", self.info.settings)));
        }
        log::info!("{} {}: last change undone, backup {id} put back", self.info.brand, self.info.model);
        Ok(self.info.clone())
    }

    /// A change found not kept when the device was opened in read-only mode waits with its mark (Opened::Waits): it is
    /// undone once the mode is off, not only the next time the device is plugged in. Before the next change too, which
    /// would write its own mark over this one, and then undo itself at once in its place. Tried once: an undo that
    /// fails keeps its mark for the next opening, as at the opening.
    fn finish_waiting_undo(&mut self) {
        if self.info.pending_undo && !self.waiting && self.io.granted() && !crate::writes::read_only() {
            self.info.pending_undo = false;
            self.finish_pending_undo();
            // What the undo left: the memory now, as after the opening.
            self.in_memory.clear();
            self.note_memory();
        }
    }

    /// When the device is opened: a change that was neither kept nor undone is undone now.
    fn finish_pending_undo(&mut self) {
        // Nothing can be put back before the settings are read: [`Self::finish_waiting_undo`] does it then.
        if self.waiting {
            self.info.pending_undo = self.undo.mark_path().exists();
            return;
        }
        let who = format!("{} {}", self.info.brand, self.info.model);
        match self.undo.on_open(self.io.granted(), &who) {
            Opened::Nothing => {}
            Opened::Waits => self.info.pending_undo = true,
            Opened::Undo(extra) => {
                self.last_saved = extra.first().is_some_and(|l| l == "save");
                // Missing in a pending undo written before PeriHub kept the profile: no check then.
                self.last_profile = extra.get(1).and_then(|l| l.parse().ok());
                if let Err(e) = self.undo_last_change() {
                    log::warn!("{} undo failed: {e}", self.info.model);
                }
            }
        }
    }
}

impl DeviceTask for PeripheralTask {
    fn tick(&mut self) -> Result<Duration> {
        self.finish_waiting_undo();
        if self.undo.due() {
            log::warn!("a change to the {} was not kept: undoing it", self.info.model);
            if let Err(e) = self.undo_last_change() {
                log::warn!("{} undo failed: {e}", self.info.model);
            }
        }
        if self.driver.holds() {
            if self.confirm_by.is_some_and(|at| Instant::now() >= at) {
                log::warn!("{} {}: nobody confirmed that it still works", self.info.brand, self.info.model);
                self.give_back();
            } else if self.last_programs_check.elapsed() >= PROGRAMS_CHECK {
                self.last_programs_check = Instant::now();
                let others = (self.programs)();
                if !others.is_empty() {
                    log::warn!("{} {}: {} started", self.info.brand, self.info.model, others.join(", "));
                    self.give_back();
                }
            }
        }
        if self.last_refresh.elapsed() >= REFRESH {
            // A device that stops answering is gone: the manager opens it again when it is back.
            self.read()?;
        }
        let wait = self.undo.wait(REFRESH);
        Ok(match self.confirm_by {
            Some(at) => wait.min(at.saturating_duration_since(Instant::now())),
            None => wait,
        })
    }
}

#[cfg(test)]
pub(crate) fn start_for_test(
    hid: Box<dyn Hid>,
    model: &'static Model,
    product_id: u16,
    changes: bool,
    backups: PathBuf,
) -> Result<PeripheralTask> {
    PeripheralTask::start(hid, None, driver(model), model, Identity::of(model, product_id), changes, backups)
}

/// [`start_for_test`] for a device that says which unit of the model it is.
#[cfg(test)]
pub(crate) fn start_unit_for_test(
    hid: Box<dyn Hid>,
    model: &'static Model,
    product_id: u16,
    unit: &str,
    backups: PathBuf,
) -> Result<PeripheralTask> {
    let who = Identity { unit: Some(unit.into()), ..Identity::of(model, product_id) };
    PeripheralTask::start(hid, None, driver(model), model, who, true, backups)
}

/// [`start_for_test`] with the second HID++ collection, for the replay tests.
#[cfg(test)]
pub(crate) fn start_for_replay(
    hid: Box<dyn Hid>,
    short: Option<Box<dyn Hid>>,
    model: &'static Model,
    product_id: u16,
    backups: PathBuf,
) -> Result<PeripheralTask> {
    PeripheralTask::start(hid, short, driver(model), model, Identity::of(model, product_id), true, backups)
}

#[cfg(test)]
impl PeripheralTask {
    pub(crate) fn backups(&self) -> &std::path::Path {
        &self.backups
    }
    pub(crate) fn expire_undo(&mut self) {
        self.undo.expire();
    }
    /// The time to confirm that a device taken over still works is up.
    pub(crate) fn expire_trial(&mut self) {
        self.confirm_by = self.confirm_by.map(|_| Instant::now());
    }
    /// These other programs drive the device now, and the next look for them is due.
    pub(crate) fn set_programs(&mut self, programs: fn() -> Vec<&'static str>) {
        self.programs = programs;
        self.last_programs_check = Instant::now().checked_sub(PROGRAMS_CHECK).expect("the computer just started");
    }
    pub(crate) fn undo_left(&self) -> Option<Duration> {
        self.undo.left()
    }
    pub(crate) fn undo_pending(&self) -> bool {
        self.undo.mark_path().exists()
    }
}
