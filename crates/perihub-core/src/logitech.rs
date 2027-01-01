//! A Logitech HID++ 2.0 device behind a receiver that PeriHub knows only by the features it reports
//! (see [`UnsupportedDevice`]), on its own thread: its battery and DPI as they are now, the DPI the
//! user chose, and the lights of a keyboard PeriHub drives in host mode (see [`crate::hidpp::host`]).
//!
//! Host mode lasts for the session: the manager keeps the look and shows it again every time the
//! keyboard connects (see [`LightsMemory`]); the look itself is saved in PeriHub's settings, but the
//! lights are only taken when the user asks. PeriHub gives the lights back when the user asks, when
//! G HUB or Solaar starts, when a command is refused and taking the lights again fails too, and when
//! PeriHub quits. A keyboard that does not answer for a while ends the thread without giving them
//! back: the manager opens it again and takes them again.
//!
//! The DPI goes to the device's RAM only (0x2201 function 3): nothing is written to its memory. Such
//! devices forget it when they are turned off or fall asleep, so PeriHub sets it again every time
//! the device connects (the thread ends when the device stops answering, and the manager opens it
//! again when it is back). Changing it is an experimental feature: a tester set it, and put the device's
//! own back, on an MX Master 3S through a Logi Bolt receiver (issue #179).
//!
//! The wheels and buttons of the MX mice (SmartShift, the high-resolution and thumb wheels, the remapping of a
//! button, see [`crate::hidpp::controls`]) go the same way, as an experimental feature: read when the device
//! connects, changed in its RAM, and set again every time it connects; "back to the device's own" sends what
//! the device had when it connected.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::error::{Error, Result};
use crate::hidpp::buttons::{self, ButtonAction, ButtonRule, Buttons, Effect};
use crate::hidpp::controls::{self, ControlChange, ControlsWanted, MouseControls};
use crate::hidpp::gkeys::{GKeySettings, GKeys, GKeysInfo, GKeysStatus, KeyboardMemory};
use crate::hidpp::host::{self, Host, HostStatus, Look, ModeFeature};
use crate::hidpp::keyboard_state::{BACKLIGHT_V4, BacklightSet};
use crate::hidpp::light_memory::{self, LightMemory};
use crate::hidpp::lighting::{Lighting, LightingNow};
use crate::hidpp::receiver::UnsupportedDevice;
use crate::hidpp::{Access, Battery, DpiCapabilities, Event, HidppDevice, feature};
use crate::softmacro::inject::{self, Injector};
use crate::worker::DeviceTask;

/// How often the thread checks that the device still answers.
const CHECK_EVERY: Duration = Duration::from_secs(10);
/// While PeriHub drives the lights: how often the keyboard's notices are read, and how often PeriHub
/// checks that it still has the lights and that no other Logitech program started.
const EVENTS_EVERY: Duration = Duration::from_millis(200);
const HOST_CHECK_EVERY: Duration = Duration::from_secs(5);
/// Calls in a row the keyboard does not answer before the thread ends, to be opened again. One
/// missed reply is common over the radio: the G915 X LS took up to 1.4 s to answer in the G HUB
/// captures of issue #30.
const TIMEOUTS_IN_A_ROW: u32 = 3;
/// While PeriHub gets the G keys: how often the keyboard's notices are read, so that a macro starts
/// without a delay anyone notices.
const KEYS_EVERY: Duration = Duration::from_millis(20);
/// The interface counts down 15 seconds: what the user did not keep of the lighting a keyboard keeps in its memory
/// (see [`LogitechTask::save_light_memory`]) is put back a bit later.
const LIGHT_UNDO_AFTER: Duration = Duration::from_secs(20);

/// Runs the software macro with this trigger key (see [`crate::softmacro::SoftMacroEngine::press`]).
pub type GKeyHandler = Arc<dyn Fn(u8) + Send + Sync>;

/// What the manager shares with every keyboard's thread about the G keys: the user's settings by
/// settings key (saved in PeriHub's settings), and what runs the macros.
#[derive(Clone, Default)]
pub struct KeysLink {
    pub settings: Arc<Mutex<std::collections::HashMap<String, GKeySettings>>>,
    pub handler: Arc<Mutex<Option<GKeyHandler>>>,
}

/// The G keys of a keyboard, for its page and the test report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GKeysLive {
    pub info: GKeysInfo,
    pub settings: GKeySettings,
    /// PeriHub gets the keys now.
    pub active: bool,
    #[serde(flatten)]
    pub status: GKeysStatus,
    /// Why PeriHub does not get them now although the user wants it, such as G HUB running.
    pub waiting: Option<String>,
}

/// While PeriHub takes buttons: how long each look for their notifications waits (the delay of a press, at most).
const BUTTON_EVENTS_WAIT_MS: i32 = 10;
/// The shortest movement of a gesture button that is not a tap, in counts, when the DPI is unknown.
const GESTURE_MIN: i32 = 100;

/// While a button has an action for given apps only: how often PeriHub looks at the app in focus, to take that
/// button while one of them is in focus and give it back (its own action) as soon as another one is.
const FOCUS_CHECK_EVERY: Duration = Duration::from_millis(200);

/// Opens the simulated keyboard and mouse the buttons PeriHub takes press (see [`inject::open`]); tests replace it.
type OpenInjector = Box<dyn Fn() -> Result<Box<dyn Injector>> + Send>;

/// How host mode went this session, across give-backs and reconnections, for the test report.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct HostLog {
    /// Times PeriHub took the lights, and of them when the keyboard connected again.
    pub taken: u32,
    pub on_connect: u32,
    /// Times PeriHub gave them back, and why the last time ("asked" when the user did).
    pub given_back: u32,
    pub last_reason: Option<String>,
    /// Calls the keyboard did not answer in time while PeriHub drove it.
    pub timeouts: u32,
    pub idle_events: u32,
    pub active_events: u32,
    pub retaken: u32,
    pub shown: u32,
    pub resets: u32,
}

/// What the manager keeps about a keyboard's lights while its thread comes and goes.
#[derive(Debug, Clone, Default)]
pub struct LightsMemory {
    /// The user wants PeriHub to drive these lights (saved in the settings): set by "Drive the
    /// lights", cleared only by "Give the lights back" and the tray's "Turn off experimental
    /// lighting". While it is set PeriHub takes the lights every time the keyboard connects, at
    /// every start too, and again once G HUB or Solaar quit.
    pub wanted: Arc<AtomicBool>,
    /// PeriHub took the lights this session and has not given them back: a keyboard that still says
    /// a program drives them is driven by PeriHub (it went away and came back).
    pub ours: Arc<AtomicBool>,
    /// The last look the user showed, saved in PeriHub's settings: the editor starts from it.
    pub saved: Option<Look>,
    pub log: Arc<Mutex<HostLog>>,
}

/// What to do when a call fails while PeriHub drives the lights.
#[derive(Debug, PartialEq, Eq)]
enum AfterError {
    /// The keyboard is gone (asleep, turned off, out of reach): end the thread without giving the
    /// lights back; the manager opens it again and takes them again.
    EndThread,
    /// No answer in time: paint again at the next tick.
    TryAgain,
    /// Refused (such as error 5, "not allowed", once the keyboard left host mode): take the lights
    /// again, and give them back only if that fails too.
    TakeAgain,
}

fn after_error(error: &Error, timeouts_in_a_row: u32) -> AfterError {
    match error {
        Error::Hid(_) | Error::Unreachable => AfterError::EndThread,
        Error::Timeout if timeouts_in_a_row >= TIMEOUTS_IN_A_ROW => AfterError::EndThread,
        Error::Timeout => AfterError::TryAgain,
        _ => AfterError::TakeAgain,
    }
}

/// What changes while the device is in use.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LogitechLive {
    pub battery: Option<Battery>,
    /// The DPI it uses now, if it has 0x2201.
    pub dpi: Option<u16>,
    /// The DPI PeriHub sets every time the device connects, if the user chose one.
    pub saved_dpi: Option<u16>,
    /// Its lighting as it is now, if it has a lighting feature PeriHub reads.
    pub lighting: Option<LightingNow>,
    /// While PeriHub drives the lights: the look and how host mode went.
    pub host: Option<HostLive>,
    /// Why PeriHub gave the lights back on its own, if it did.
    pub gave_back: Option<String>,
    /// The last look shown on the keyboard, kept in PeriHub's settings.
    pub saved_look: Option<Look>,
    /// How host mode went this session, once PeriHub took the lights.
    pub host_log: Option<HostLog>,
    /// PeriHub takes the lights every time the keyboard connects, at every start too.
    pub drive_at_start: bool,
    /// Why PeriHub does not drive them now although it should, such as G HUB running.
    pub waiting: Option<String>,
    /// What the keyboard keeps of its lighting in its own memory and PeriHub can save (see [`light_memory_changeable`]).
    pub light_memory: Option<LightMemoryLive>,
    /// The G keys, M keys and MR key of a keyboard that has them.
    pub gkeys: Option<GKeysLive>,
    /// What a keyboard keeps in its onboard profiles, read once (read only), for the test report.
    pub memory: Option<KeyboardMemory>,
    /// Its wheels, buttons and Easy-Switch, if it has those features (see [`crate::hidpp::controls`]).
    pub controls: Option<MouseControls>,
    /// PeriHub may change its wheels and buttons (see [`controls_changeable`]).
    pub controls_changeable: bool,
    /// Of those, only the Fn key swap (see [`fn_keys_only`]).
    pub fn_keys_only: bool,
    pub actions_changeable: bool,
    pub software_buttons: Vec<u16>,
    pub restore_available: bool,
    pub controls_error: Option<String>,
    /// What PeriHub sets on its wheels and buttons every time it connects.
    pub saved_controls: ControlsWanted,
    /// The buttons PeriHub takes now and does the actions of (see [`crate::hidpp::buttons`]).
    pub taken_buttons: Vec<u16>,
    /// Why PeriHub does not take them now although it should, such as Logi Options+ running.
    pub buttons_waiting: Option<String>,
}

/// What a keyboard keeps of its lighting in its own memory now, and whether a save waits to be kept or undone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LightMemoryLive {
    pub current: LightMemory,
    pub pending_undo: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HostLive {
    pub look: Look,
    #[serde(flatten)]
    pub status: HostStatus,
}

pub struct LogitechTask {
    dev: HidppDevice,
    pub device: UnsupportedDevice,
    saved_dpi: Option<u16>,
    last_check: Instant,
    /// Set while PeriHub drives the keyboard's lights.
    host: Option<Host>,
    /// What the keyboard kept before the last save of its startup and shutdown effects and light timers, and when
    /// that is put back unless the user keeps it.
    light_undo: Option<(LightMemory, Instant)>,
    last_host_check: Instant,
    gave_back: Option<String>,
    lights: LightsMemory,
    timeouts_in_a_row: u32,
    /// Why the lights were not taken automatically (see [`LightsMemory::wanted`]).
    waiting: Option<String>,
    /// No automatic take-over until the keyboard connects again: one failed, or PeriHub is quitting.
    auto_paused: bool,
    /// Finds the Logitech programs running now (see [`other_programs`]); tests replace it.
    programs: fn() -> Vec<&'static str>,
    battery: crate::battery::Schedule,
    /// The device answered and has no battery feature: it is not asked again.
    no_battery: bool,
    keys: KeysLink,
    /// What the keyboard has of G, M and MR keys, if PeriHub can use them (see [`gkeys_usable`]).
    gkeys_info: Option<GKeysInfo>,
    /// Set while PeriHub gets the G keys.
    gkeys: Option<GKeys>,
    /// How they went, kept when PeriHub stops getting them.
    gkeys_status: GKeysStatus,
    gkeys_waiting: Option<String>,
    last_keys_check: Option<Instant>,
    /// The keyboard's notices of this tick: the G keys' first, then host mode's.
    pending_events: Vec<Event>,
    /// The keyboard's onboard profiles, read at the first tick.
    memory: Option<KeyboardMemory>,
    memory_read: bool,
    /// Its wheels, buttons and Easy-Switch as last read, if it has those features.
    controls: Option<MouseControls>,
    /// What its wheels and buttons were when it connected, before PeriHub set anything: what "back to
    /// the device's own" sends.
    own_controls: Option<ControlsWanted>,
    /// What PeriHub sets on its wheels and buttons every time it connects.
    wanted_controls: ControlsWanted,
    restore: ControlsWanted,
    controls_error: Option<String>,
    /// The buttons the user gave actions to, and what they hold now.
    buttons: Buttons,
    /// The buttons PeriHub diverted, each with whether its movement too (a gesture button).
    taken: Vec<(u16, bool)>,
    /// Why the buttons are not taken although they should be.
    buttons_waiting: Option<String>,
    last_buttons_check: Instant,
    injector: Option<Box<dyn Injector>>,
    open_injector: OpenInjector,
    /// The app in focus (see [`crate::app_profiles::focused_app`]); tests replace it.
    focused: fn() -> Option<String>,
    /// The DPI before a DPI shift button was pressed, put back when it is released.
    dpi_before_shift: Option<u16>,
    /// The shortest movement of a gesture button that is not a tap: a tenth of an inch at the DPI it had.
    gesture_min: i32,
    /// The app in focus when the buttons were last taken or given back, for actions of given apps.
    last_focus: Option<String>,
    /// Where the buttons PeriHub took are written down, to give them back at the next start after a crash
    /// (a diversion lasts until the device resets); `None`: nowhere (tests that do not ask for it).
    taken_file: Option<std::path::PathBuf>,
}

/// Where the buttons PeriHub took from the device with `key` are written down while it has them.
fn taken_file(key: &str) -> std::path::PathBuf {
    let name: String = key.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect();
    crate::config::config_dir().join("taken-buttons").join(format!("{name}.json"))
}

/// PeriHub can drive the device's lights in host mode (see [`host::can_drive`]).
/// Not on a device whose DPI PeriHub changes: that one gets RAM access, which has no host mode. Never
/// on a device PeriHub only reads (see [`UnsupportedDevice::read_only`]).
pub fn lights_drivable(device: &UnsupportedDevice) -> bool {
    let features: Vec<u16> = device.features.iter().map(|f| f.id).collect();
    !device.read_only && !dpi_changeable(device) && host::can_drive(&features, device.lighting.as_ref())
}

/// PeriHub can save what the keyboard keeps of its lighting: it drives the lights (see [`lights_drivable`]) and answered
/// the reads of its startup or shutdown effect or its light timers (0x8071 functions 3 and 7).
pub fn light_memory_changeable(device: &UnsupportedDevice) -> bool {
    lights_drivable(device)
        && device.lighting.as_ref().and_then(|l| l.effects.as_ref()).is_some_and(|e| !LightMemory::of(e).is_empty())
}

/// PeriHub can get the G keys of the device and run software macros with them (see
/// [`crate::hidpp::gkeys`]): it lists 0x8010. As for the lights, never on a device PeriHub only reads,
/// nor on one whose DPI it changes.
pub fn gkeys_usable(device: &UnsupportedDevice) -> bool {
    !device.read_only && !dpi_changeable(device) && device.features.iter().any(|f| f.id == feature::GKEY)
}

/// Logitech programs that would fight PeriHub over the lights, running now.
fn other_programs() -> Vec<&'static str> {
    let mut found: Vec<&'static str> = crate::conflicts::running()
        .iter()
        .filter(|c| **c == crate::conflicts::Conflict::LogitechGHub)
        .map(|c| c.name())
        .collect();
    found.extend(crate::conflicts::logitech_programs_running());
    found
}

/// The DPI can be changed: the device has adjustable DPI (0x2201) and no onboard profiles. With
/// onboard profiles the DPI comes from the active profile, and a 0x2201 change is only a preview that
/// the next profile or DPI level change overrides. Never on a device PeriHub only reads.
pub fn dpi_changeable(device: &UnsupportedDevice) -> bool {
    !device.read_only && device.dpi.is_some() && device.onboard.is_none()
}

/// The wheels and buttons can be changed (see [`crate::hidpp::controls`]): the device lists one of those
/// features, has no onboard profiles (whose profiles hold the buttons of the gaming mice) and is not a keyboard
/// whose lights PeriHub drives (host mode allows nothing else). Never on a device PeriHub only reads.
pub fn controls_changeable(device: &UnsupportedDevice) -> bool {
    let features: Vec<u16> = device.features.iter().map(|f| f.id).collect();
    (device.kind == Some(3) || fn_keys_only(device))
        && !device.read_only
        && device.onboard.is_none()
        && !lights_drivable(device)
        && controls::any(&features)
}

/// An office keyboard (kind 0) with an Fn key swap: with a version 4 backlight ([`read_controls`]), the one setting of
/// [`crate::hidpp::controls`] PeriHub changes on a keyboard, whatever else it lists (an MX Keys has reprogrammable keys, a K400 has 0x2120 for its touchpad). Not one
/// whose G keys PeriHub gets, which has only host mode's calls.
fn fn_keys_only(device: &UnsupportedDevice) -> bool {
    device.kind == Some(0)
        && !gkeys_usable(device)
        && device
            .features
            .iter()
            .any(|f| matches!(f.id, feature::FN_INVERSION | feature::NEW_FN_INVERSION | feature::K375S_FN_INVERSION))
}

/// Everything [`MouseControls`] holds, and the backlight of a keyboard whose version PeriHub can change.
fn read_controls(dev: &mut HidppDevice, device: &UnsupportedDevice) -> Result<MouseControls> {
    let features: Vec<u16> = device.features.iter().map(|f| f.id).collect();
    let mut read = MouseControls::read(dev, &features)?;
    if controls_changeable(device)
        && fn_keys_only(device)
        && device.features.iter().any(|f| f.id == feature::BACKLIGHT2 && f.version == BACKLIGHT_V4)
    {
        read.read_backlight(dev)?;
    }
    Ok(read)
}

/// Why nothing of [`controls_changeable`] is changed now: something PeriHub would have to put back could not be read. A
/// keyboard's Fn key swap needs only its own answer.
fn controls_blocked(device: &UnsupportedDevice, now: &MouseControls) -> Option<String> {
    let errors = match device.kind {
        Some(0) if now.fn_swap.is_some() => return None,
        Some(0) => &now.office_errors,
        _ => &now.read_errors,
    };
    (!errors.is_empty()).then(|| errors.join("; "))
}

fn actions_changeable(device: &UnsupportedDevice) -> bool {
    controls_changeable(device) && device.name.as_deref() == Some("MX Master 3S For Business")
}

/// Whether `dpi` is one the device accepts, from what it reports.
fn check_dpi(caps: &DpiCapabilities, dpi: u16) -> Result<()> {
    let accepted = if caps.list.is_empty() {
        (caps.min..=caps.max).contains(&dpi) && (caps.step == 0 || (dpi - caps.min).is_multiple_of(caps.step))
    } else {
        caps.list.contains(&dpi)
    };
    if accepted { Ok(()) } else { Err(Error::Invalid(format!("this device does not accept {dpi} DPI"))) }
}

impl LogitechTask {
    /// `dev` comes read-only; it gets RAM changes only if the DPI can be changed (see
    /// [`dpi_changeable`]). `saved_dpi` is set at once: the device has just connected or woken up, and
    /// has forgotten it.
    ///
    /// `device` was read earlier, maybe from another device in the same receiver slot: the unit id is
    /// checked first, and a different device gives [`Error::OtherDevice`] with nothing sent to it but
    /// reads.
    ///
    /// `lights`: what the manager keeps about the keyboard's lights. If the user wants PeriHub to
    /// drive them, it takes them and shows the saved look, with the checks of "Drive the lights"
    /// (see [`LogitechTask::auto_take`]).
    pub fn open(
        dev: HidppDevice,
        device: UnsupportedDevice,
        saved_dpi: Option<u16>,
        lights: LightsMemory,
        keys: KeysLink,
    ) -> Result<Self> {
        Self::open_with_controls(dev, device, saved_dpi, ControlsWanted::default(), lights, keys)
    }

    /// [`Self::open`], with what to set on the device's wheels and buttons (see [`controls_changeable`]). They
    /// are read first, with reads only; `saved_controls` is set at once, as the DPI is.
    pub fn open_with_controls(
        mut dev: HidppDevice,
        device: UnsupportedDevice,
        saved_dpi: Option<u16>,
        saved_controls: ControlsWanted,
        lights: LightsMemory,
        keys: KeysLink,
    ) -> Result<Self> {
        // Its test report carries the transcript of the reading in `device`.
        dev.stop_recording();
        if let Some(unit) = device.unit_id {
            let info = dev.device_info()?;
            if info[1..5] != unit {
                return Err(Error::OtherDevice);
            }
        }
        if dpi_changeable(&device) {
            dev.grant(Access::Ram);
        } else if lights_drivable(&device) || gkeys_usable(&device) {
            dev.grant(Access::Host);
        } else if controls_changeable(&device) {
            dev.grant(Access::Ram);
        }
        let gkeys_info = if gkeys_usable(&device) {
            let features: Vec<u16> = device.features.iter().map(|f| f.id).collect();
            match GKeysInfo::read(&mut dev, &features, device.lighting.as_ref()) {
                Ok(info) => info,
                Err(e @ (Error::Hid(_) | Error::Unreachable)) => return Err(e),
                Err(e) => {
                    log::warn!("{}: the M keys could not be read: {e}", device.label());
                    None
                }
            }
        } else {
            None
        };
        dev.set_label(device.label());
        let features: Vec<u16> = device.features.iter().map(|f| f.id).collect();
        let read_controls = if controls::any(&features) {
            match read_controls(&mut dev, &device) {
                Ok(read) => Some(read),
                Err(e @ (Error::Hid(_) | Error::Unreachable)) => return Err(e),
                Err(e) => {
                    log::warn!("{}: reading its wheels and buttons failed: {e}", device.label());
                    None
                }
            }
        } else {
            None
        };
        let own_controls = read_controls.as_ref().map(|now| controls::own_before(controls::own(now), &saved_controls));
        let mut task = Self {
            dev,
            device,
            saved_dpi,
            last_check: Instant::now(),
            host: None,
            last_host_check: Instant::now(),
            gave_back: None,
            lights: lights.clone(),
            timeouts_in_a_row: 0,
            waiting: None,
            auto_paused: false,
            // Tests never look at the programs running on the machine that runs them.
            programs: if cfg!(test) { Vec::new } else { other_programs },
            battery: crate::battery::Schedule::new(Instant::now()),
            no_battery: false,
            keys,
            gkeys_info,
            gkeys: None,
            gkeys_status: GKeysStatus::default(),
            gkeys_waiting: None,
            last_keys_check: None,
            pending_events: Vec::new(),
            memory: None,
            memory_read: false,
            controls: read_controls,
            own_controls,
            buttons: Buttons::default(),
            restore: ControlsWanted::default(),
            controls_error: None,
            wanted_controls: saved_controls,
            taken: Vec::new(),
            buttons_waiting: None,
            last_buttons_check: Instant::now(),
            injector: None,
            open_injector: Box::new(inject::open),
            focused: crate::app_profiles::focused_app,
            dpi_before_shift: None,
            gesture_min: GESTURE_MIN,
            last_focus: None,
            taken_file: None,
            light_undo: None,
        };
        task.taken_file = Some(taken_file(&task.device.settings_key()));
        task.adopt_left_behind()?;
        task.apply_saved_controls()?;
        task.take_buttons()?;
        if let Some(dpi) = saved_dpi {
            match task.apply_dpi(dpi) {
                Ok(()) => log::info!("{}: DPI set to {dpi} again", task.device.label()),
                Err(e @ (Error::Hid(_) | Error::Unreachable)) => return Err(e),
                Err(e) => log::warn!("{}: setting the DPI again failed: {e}", task.device.label()),
            }
        }
        task.auto_take()?;
        Ok(task)
    }

    /// Takes the lights and shows the saved look if the user wants PeriHub to drive them and it
    /// does not yet, with the checks of "Drive the lights": G HUB and Solaar are not running, and
    /// the keyboard drives its own lights (or PeriHub did, before it went away). The "No warranty"
    /// box was accepted for the keyboard when the user first pressed "Drive the lights", which is
    /// what makes [`LightsMemory::wanted`] true. Otherwise it says why on the page and tries again
    /// at the next check. Only a keyboard that is gone is an error.
    fn auto_take(&mut self) -> Result<()> {
        let wanted = self.lights.wanted.load(Ordering::SeqCst);
        let Some(look) = self.lights.saved.clone().filter(|_| wanted && self.host.is_none() && !self.auto_paused)
        else {
            return Ok(());
        };
        // Read-only mode: nothing is sent; taken again once it is off.
        if crate::writes::read_only() {
            self.waiting = Some("read-only mode is on".into());
            return Ok(());
        }
        let again = self.lights.ours.load(Ordering::SeqCst);
        match self.drive(look, again) {
            Ok(_) => {
                log::info!("{}: PeriHub drives the lights, as the user asked", self.device.label());
                self.lights.log.lock().unwrap().on_connect += 1;
                Ok(())
            }
            Err(e @ (Error::Hid(_) | Error::Unreachable)) => Err(e),
            // Refused before anything was sent (G HUB runs, another program drives the lights),
            // or no answer: tried again at the next check.
            Err(e @ (Error::Invalid(_) | Error::Timeout)) => {
                if self.waiting.is_none() {
                    log::info!("{}: not driving the lights yet: {e}", self.device.label());
                }
                self.waiting = Some(e.to_string().trim_start_matches("invalid value: ").to_string());
                Ok(())
            }
            // The take-over failed and the keyboard got its lights back: not again until it
            // connects again.
            Err(e) => {
                log::warn!("{}: taking the lights failed: {e}", self.device.label());
                self.auto_paused = true;
                self.waiting =
                    Some(format!("taking them failed ({e}): PeriHub tries again when the keyboard connects"));
                Ok(())
            }
        }
    }

    /// Takes the keyboard's lights over (host mode) and shows `look`, or shows it if PeriHub drives
    /// them already. Refused while G HUB or Solaar runs, or while the keyboard says a program drives
    /// its lights. Returns the key to keep the look under for the session.
    pub fn drive_lights(&mut self, look: Look) -> Result<String> {
        let key = self.drive(look, false)?;
        self.lights.wanted.store(true, Ordering::SeqCst);
        self.auto_paused = false;
        Ok(key)
    }

    /// `again`: PeriHub drove the lights before the keyboard went away, so a program driving them
    /// (mode 3) is PeriHub itself, unless G HUB or Solaar runs.
    fn drive(&mut self, look: Look, again: bool) -> Result<String> {
        crate::writes::refuse_if_read_only()?;
        let lighting = self.device.lighting.clone().filter(|_| lights_drivable(&self.device));
        let lighting =
            lighting.ok_or_else(|| Error::Invalid("PeriHub cannot drive the lights of this device".into()))?;
        host::check(&look, &lighting)?;
        let kept = look.clone();
        let result = match self.host.as_mut() {
            Some(host) => {
                let mut shown = host.show(&mut self.dev, &lighting, look);
                // Refused (such as error 5, "not allowed") because the keyboard left host mode on its own since
                // the last check (it restarted, or slept deeply): taken again with the new look, as the thread's
                // check does, rather than given back (issue #157). Refused while it still says a program drives
                // its lights: given back below, as before.
                if matches!(shown, Err(Error::Hidpp(_))) && matches!(host::who_drives(&mut self.dev), Ok(0)) {
                    log::info!("{}: the keyboard took its lights back: taking them again", self.device.label());
                    shown = host.retake(&mut self.dev, &lighting);
                }
                shown
            }
            None => {
                let others = (self.programs)();
                if !others.is_empty() {
                    return Err(Error::Invalid(format!(
                        "quit {} first: it drives the lights of Logitech keyboards too",
                        others.join(" and ")
                    )));
                }
                let control = host::who_drives(&mut self.dev)?;
                if control != 0 && !again {
                    return Err(Error::Invalid(format!(
                        "another program drives the lights (mode {control}): quit it first, such as G HUB"
                    )));
                }
                if control != 0 {
                    log::info!(
                        "{}: the keyboard is still in host mode from before: taking it again",
                        self.device.label()
                    );
                }
                let label = self.device.label();
                let mode = self
                    .mode()
                    .ok_or_else(|| Error::Invalid("PeriHub cannot drive the lights of this device".into()))?;
                Host::take(&mut self.dev, &lighting, look, mode).map(|host| {
                    log::info!("{label}: PeriHub drives the lights (host mode)");
                    self.host = Some(host);
                    self.last_host_check = Instant::now();
                    self.timeouts_in_a_row = 0;
                    self.gave_back = None;
                    self.waiting = None;
                    self.lights.ours.store(true, Ordering::SeqCst);
                    self.lights.log.lock().unwrap().taken += 1;
                })
            }
        };
        match result {
            Ok(()) => {
                self.lights.saved = Some(kept);
                Ok(self.device.settings_key())
            }
            // No answer in time while PeriHub drives the lights: the next tick paints again.
            Err(Error::Timeout) if self.host.is_some() => {
                self.lights.saved = Some(kept);
                self.lights.log.lock().unwrap().timeouts += 1;
                if let Some(host) = self.host.as_mut() {
                    host.paint_later();
                }
                Err(Error::Protocol("the keyboard did not answer in time: PeriHub shows it again in a moment".into()))
            }
            Err(error) => {
                self.release(&format!("a command failed: {error}"), true);
                self.auto_paused = true;
                Err(Error::Protocol(format!("{error}. The keyboard has its own lights back.")))
            }
        }
    }

    /// Gives the lights back to the keyboard because the user asked: PeriHub no longer takes them
    /// when the keyboard connects (the look stays in the editor). Returns the settings key.
    pub fn give_back_lights(&mut self) -> Result<String> {
        self.lights.wanted.store(false, Ordering::SeqCst);
        self.release("asked", false);
        self.gave_back = None;
        self.waiting = None;
        Ok(self.device.settings_key())
    }

    /// Gives the lights back because PeriHub quits or installs an update: they are taken again at
    /// the next start, not before.
    pub fn give_back_for_now(&mut self) -> Result<()> {
        self.auto_paused = true;
        self.give_back_buttons();
        self.release("PeriHub quits", false);
        self.release_keys("PeriHub quits");
        Ok(())
    }

    /// Gives the lights back because read-only mode goes on: afterwards nothing could be sent to dim
    /// them or give them back. They are taken again once read-only mode is off.
    pub fn give_back_for_read_only(&mut self) -> Result<()> {
        self.give_back_buttons();
        self.last_buttons_check = Instant::now();
        self.release("read-only mode went on", false);
        self.release_keys("read-only mode went on");
        Ok(())
    }

    /// How the keyboard goes to host mode and back (see [`ModeFeature::of`]).
    fn mode(&self) -> Option<ModeFeature> {
        let features: Vec<u16> = self.device.features.iter().map(|f| f.id).collect();
        ModeFeature::of(&features)
    }

    /// The user's settings of the G keys, kept by the manager under the keyboard's settings key.
    fn gkey_settings(&self) -> GKeySettings {
        self.keys.settings.lock().unwrap().get(&self.device.settings_key()).cloned().unwrap_or_default()
    }

    /// Sets what the G keys, M keys and MR key do, and whether PeriHub gets them; the next tick acts on it.
    /// Returns the key to save the settings under.
    pub fn set_gkeys(&mut self, settings: GKeySettings) -> Result<String> {
        let info = self
            .gkeys_info
            .as_ref()
            .ok_or_else(|| Error::Invalid("PeriHub cannot use the G keys of this device".into()))?;
        settings.validate(info)?;
        if settings.enabled {
            crate::writes::refuse_if_read_only()?;
        }
        let key = self.device.settings_key();
        self.keys.settings.lock().unwrap().insert(key.clone(), settings);
        // At once, not at the next check.
        self.last_keys_check = None;
        Ok(key)
    }

    /// The G keys do what they did before PeriHub, best effort: the keyboard may be gone already.
    fn release_keys(&mut self, why: &str) {
        if let Some(keys) = self.gkeys.take() {
            self.gkeys_status = keys.status();
            match GKeys::stop(&mut self.dev) {
                Ok(()) => log::info!("{}: G keys given back ({why})", self.device.label()),
                Err(e) => log::warn!("{}: giving the G keys back failed: {e}", self.device.label()),
            }
        }
    }

    /// Starts or stops getting the G keys as the user wants, every few seconds (G HUB and Solaar get them
    /// first: PeriHub waits until they quit), and runs the macros of the keys pressed.
    fn keys_tick(&mut self) -> Result<()> {
        let Some(info) = self.gkeys_info.clone() else { return Ok(()) };
        let settings = self.gkey_settings();
        let due = self.last_keys_check.is_none_or(|at| at.elapsed() >= HOST_CHECK_EVERY);
        if due {
            self.last_keys_check = Some(Instant::now());
            let others = if settings.enabled { (self.programs)() } else { Vec::new() };
            let blocked = if !settings.enabled {
                None
            } else if crate::writes::read_only() {
                Some("read-only mode is on".to_string())
            } else if !others.is_empty() {
                Some(format!("{} runs: it uses the G keys too", others.join(" and ")))
            } else {
                None
            };
            match (settings.enabled && blocked.is_none(), self.gkeys.is_some()) {
                (true, false) => match GKeys::start(&mut self.dev, info.clone()) {
                    Ok(keys) => {
                        log::info!("{}: PeriHub gets the G keys", self.device.label());
                        self.gkeys = Some(keys);
                        self.gkeys_waiting = None;
                    }
                    Err(e @ (Error::Hid(_) | Error::Unreachable)) => return Err(e),
                    Err(e) => {
                        log::warn!("{}: getting the G keys failed: {e}", self.device.label());
                        self.gkeys_waiting = Some(format!("the keyboard refused ({e}); PeriHub tries again"));
                    }
                },
                (false, true) => self.release_keys(blocked.as_deref().unwrap_or("asked")),
                _ => {}
            }
            if blocked.is_some() {
                self.gkeys_waiting = blocked;
            } else if !settings.enabled {
                self.gkeys_waiting = None;
            }
        }
        let Some(keys) = self.gkeys.as_mut() else { return Ok(()) };
        let run = match keys.on_events(&mut self.dev, &self.pending_events, &settings) {
            Ok(run) => run,
            Err(e @ (Error::Hid(_) | Error::Unreachable)) => return Err(e),
            // Such as an M key's light that did not answer in time: the keys still work.
            Err(e) => {
                log::debug!("{}: G keys: {e}", self.device.label());
                Vec::new()
            }
        };
        if !run.is_empty() {
            let handler = self.keys.handler.lock().unwrap().clone();
            for key in run {
                match &handler {
                    Some(handler) => handler(key),
                    None => {
                        log::warn!("{}: a G key was pressed but software macros are not ready", self.device.label())
                    }
                }
            }
        }
        Ok(())
    }

    /// The G keys for the page and the test report.
    fn gkeys_live(&self) -> Option<GKeysLive> {
        let info = self.gkeys_info.clone()?;
        let settings = self.gkey_settings();
        Some(GKeysLive {
            info,
            active: self.gkeys.is_some(),
            status: self.gkeys.as_ref().map(|k| k.status()).unwrap_or_else(|| self.gkeys_status.clone()),
            waiting: self.gkeys_waiting.clone().filter(|_| settings.enabled && self.gkeys.is_none()),
            settings,
        })
    }

    /// Ends host mode without a word to the keyboard (it is gone), keeping the counts.
    fn end_host(&mut self) -> Option<Host> {
        let host = self.host.take()?;
        let status = host.status();
        let mut log = self.lights.log.lock().unwrap();
        log.idle_events += status.idle_events;
        log.active_events += status.active_events;
        log.retaken += status.retaken;
        log.shown += status.shown;
        log.resets += status.resets;
        Some(host)
    }

    /// How host mode went this session, the lights PeriHub drives now included.
    fn host_log(&self) -> HostLog {
        let mut log = self.lights.log.lock().unwrap().clone();
        if let Some(status) = self.host.as_ref().map(|h| h.status()) {
            log.idle_events += status.idle_events;
            log.active_events += status.active_events;
            log.retaken += status.retaken;
            log.shown += status.shown;
            log.resets += status.resets;
        }
        log
    }

    /// Back to the keyboard's own lights, best effort: it may be gone already. `notice`: `why` is
    /// shown on the page, PeriHub did it on its own.
    fn release(&mut self, why: &str, notice: bool) {
        if self.end_host().is_some() {
            self.lights.ours.store(false, Ordering::SeqCst);
            let Some(mode) = self.mode() else { return };
            match host::give_back(&mut self.dev, mode) {
                Ok(()) => log::info!("{}: lights given back to the keyboard ({why})", self.device.label()),
                Err(e) => log::warn!("{}: giving the lights back failed: {e}", self.device.label()),
            }
            let mut log = self.lights.log.lock().unwrap();
            log.given_back += 1;
            log.last_reason = Some(why.to_string());
            if notice {
                self.gave_back = Some(why.to_string());
            }
        }
    }

    /// PeriHub can save what the keyboard keeps of its lighting on this connection: not over Bluetooth, where nobody has
    /// seen a save yet and the lights are only driven in RAM (issue #504).
    fn saves_light_memory(&self) -> bool {
        light_memory_changeable(&self.device) && !self.dev.is_over_bluetooth()
    }

    /// What the keyboard keeps of its lighting, as PeriHub last read or wrote it.
    fn light_memory_live(&self) -> Option<LightMemoryLive> {
        if !self.saves_light_memory() {
            return None;
        }
        let effects = self.device.lighting.as_ref()?.effects.as_ref()?;
        Some(LightMemoryLive { current: LightMemory::of(effects), pending_undo: self.light_undo.is_some() })
    }

    /// Saves the startup and shutdown effects and the light timers `change` has to the keyboard's own memory
    /// (experimental). The keyboard keeps them after it is turned off, with nothing running: unlike what PeriHub
    /// shows with the lights in host mode. Every call is read back; what was there before is put back unless the
    /// user keeps the change (see [`Self::keep_light_memory`]) within 15 seconds, or the read-back differs. Not
    /// while G HUB, Logi Options+ or Solaar runs.
    pub fn save_light_memory(&mut self, change: LightMemory) -> Result<LightMemoryLive> {
        if !self.saves_light_memory() {
            return Err(Error::Invalid("PeriHub cannot save to this keyboard's lighting memory".into()));
        }
        let others = (self.programs)();
        if !others.is_empty() {
            return Err(Error::Invalid(format!("{} is running: close it first", others.join(" and "))));
        }
        let change = light_memory::check(&change)?;
        let before = light_memory::read(&mut self.dev, &change)?;
        match light_memory::write(&mut self.dev, &change) {
            Ok(kept) => {
                log::info!("{}: lighting memory saved: {kept:?}", self.device.label());
                self.apply_light_memory(&kept);
                // Two saves in a row: the first one's state is the one to go back to.
                let older = self.light_undo.take().map(|(older, _)| older);
                let before = older.map_or(before.clone(), |older| before.over(&older));
                self.light_undo = Some((before, Instant::now() + LIGHT_UNDO_AFTER));
            }
            Err(error) => {
                log::warn!("{}: saving the lighting memory failed ({error}): putting it back", self.device.label());
                if !matches!(error, Error::Hid(_) | Error::Unreachable | Error::ReadOnly) {
                    let _ = light_memory::write(&mut self.dev, &before);
                }
                return Err(error);
            }
        }
        self.light_memory_live().ok_or_else(|| Error::Invalid("the keyboard's lighting memory is not shown".into()))
    }

    /// The user keeps what the last save wrote. `false`: too late, what was there before was put back already.
    pub fn keep_light_memory(&mut self) -> bool {
        self.light_undo.take().is_some()
    }

    /// Puts back what the keyboard kept before the saves the user has not kept.
    pub fn undo_light_memory(&mut self) -> Result<LightMemoryLive> {
        // Refused first: the put-back is kept for when the mode is off, not given up with nothing sent.
        crate::writes::refuse_if_read_only()?;
        let (before, _) = self.light_undo.take().ok_or_else(|| Error::Invalid("nothing to undo".into()))?;
        let kept = light_memory::write(&mut self.dev, &before)?;
        log::info!("{}: lighting memory put back: {kept:?}", self.device.label());
        self.apply_light_memory(&kept);
        self.light_memory_live().ok_or_else(|| Error::Invalid("the keyboard's lighting memory is not shown".into()))
    }

    fn apply_light_memory(&mut self, kept: &LightMemory) {
        let Some(effects) = self.device.lighting.as_mut().and_then(|l| l.effects.as_mut()) else { return };
        let mut now = LightMemory::of(effects);
        now.apply(kept);
        (effects.startup, effects.shutdown, effects.idle_s, effects.sleep_s) =
            (now.startup, now.shutdown, now.idle_s, now.sleep_s);
        let sleep_s = effects.sleep_s;
        if let Some(host) = self.host.as_mut() {
            host.set_sleep_after(sleep_s);
        }
    }

    /// A save the user did not keep is put back once the time is up, or once read-only mode is off if it was up then.
    fn undo_light_memory_if_due(&mut self) {
        if !crate::writes::read_only()
            && self.light_undo.as_ref().is_some_and(|(_, at)| Instant::now() >= *at)
            && let Err(e) = self.undo_light_memory()
        {
            log::warn!("{}: putting the lighting memory back failed: {e}", self.device.label());
        }
    }

    /// Sets the brightness of all the lights; the keyboard keeps it, as with its brightness key.
    pub fn set_brightness(&mut self, value: u16) -> Result<()> {
        let lighting = self.device.lighting.clone().filter(|_| lights_drivable(&self.device));
        let lighting = lighting.ok_or_else(|| Error::Invalid("PeriHub cannot change this device's lights".into()))?;
        host::set_brightness(&mut self.dev, &lighting, value)?;
        log::info!("{}: brightness set to {value}", self.device.label());
        Ok(())
    }

    /// While PeriHub drives the lights: the keyboard's notices, the off timer, and every few seconds
    /// whether PeriHub still has the lights and no other program started. A failed call never gives
    /// the lights back at once (see [`after_error`]): before, one missed reply or one refused call
    /// gave them back, and a keyboard that went away and came back still in host mode was not taken
    /// again (issue #30: "the Drive the lights button is there again").
    fn drive_tick(&mut self) -> Result<()> {
        let Some(lighting) = self.device.lighting.clone() else { return Ok(()) };
        let check = self.last_host_check.elapsed() >= HOST_CHECK_EVERY;
        if check {
            self.last_host_check = Instant::now();
            self.last_check = Instant::now();
            let others = (self.programs)();
            if !others.is_empty() {
                self.release(&format!("{} started", others.join(" and ")), true);
                return Ok(());
            }
        }
        let error = match self.drive_step(&lighting, check) {
            Ok(()) => {
                self.timeouts_in_a_row = 0;
                return Ok(());
            }
            Err(error) => error,
        };
        if matches!(error, Error::Timeout) {
            self.timeouts_in_a_row += 1;
            self.lights.log.lock().unwrap().timeouts += 1;
        }
        match after_error(&error, self.timeouts_in_a_row) {
            AfterError::EndThread => {
                log::info!("{}: the keyboard does not answer ({error}): opened again later", self.device.label());
                self.end_host();
                Err(error)
            }
            AfterError::TryAgain => {
                if let Some(host) = self.host.as_mut() {
                    host.paint_later();
                }
                Ok(())
            }
            AfterError::TakeAgain => {
                log::info!("{}: {error}: taking the lights again", self.device.label());
                let Some(host) = self.host.as_mut() else { return Ok(()) };
                match host.retake(&mut self.dev, &lighting) {
                    Ok(()) => Ok(()),
                    Err(e @ (Error::Hid(_) | Error::Unreachable | Error::Timeout)) => {
                        self.end_host();
                        Err(e)
                    }
                    Err(e) => {
                        self.release(&format!("a command failed: {error}, then {e}"), true);
                        self.auto_paused = true;
                        Ok(())
                    }
                }
            }
        }
    }

    fn drive_step(&mut self, lighting: &Lighting, check: bool) -> Result<()> {
        // Read at the start of the tick (see `tick`).
        let events = std::mem::take(&mut self.pending_events);
        let Some(host) = self.host.as_mut() else { return Ok(()) };
        host.catch_up(&mut self.dev, lighting)?;
        host.on_events(&mut self.dev, lighting, &events)?;
        host.on_timer(&mut self.dev)?;
        // The keyboard is on its own lights again: it restarted without PeriHub noticing.
        if check && host::who_drives(&mut self.dev)? == 0 {
            log::info!("{}: the keyboard took its lights back: taking them again", self.device.label());
            host.retake(&mut self.dev, lighting)?;
        }
        // The logo's breathing or colour cycle, played on its key under colours per key.
        host.animate(&mut self.dev, lighting)
    }

    /// Reads what a keyboard keeps in its onboard profiles, once, for the test report (reads only).
    fn read_memory(&mut self) -> Result<()> {
        self.memory_read = true;
        let Some(info) = self.device.onboard.clone().filter(|_| self.device.kind == Some(0)) else { return Ok(()) };
        match KeyboardMemory::read(&mut self.dev, &info) {
            Ok(memory) => self.memory = Some(memory),
            Err(e @ (Error::Hid(_) | Error::Unreachable)) => return Err(e),
            Err(e) => log::info!("{}: its onboard profiles could not be read: {e}", self.device.label()),
        }
        Ok(())
    }

    fn battery_id(&self) -> String {
        format!("logitech:{}", self.device.settings_key())
    }

    /// The slow read that keeps the warnings and the tray going while the window is closed. Any
    /// error, a sleeping device included, only waits for the next time: the check in `tick`
    /// decides whether the device is still there.
    fn read_battery_quietly(&mut self) {
        match self.dev.battery() {
            Ok(Some(battery)) => {
                crate::battery::report(
                    &self.battery_id(),
                    self.device.name.as_deref().unwrap_or("Logitech device"),
                    Some(battery.reading()),
                );
            }
            Ok(None) => self.no_battery = true,
            Err(e) => log::debug!("{} battery: {e}", self.device.label()),
        }
    }

    pub fn live(&mut self) -> Result<LogitechLive> {
        self.battery.read(Instant::now());
        let battery = match self.dev.battery() {
            Ok(battery) => battery,
            Err(e @ (Error::Hid(_) | Error::Unreachable)) => return Err(e),
            Err(e) => {
                log::debug!("{} battery: {e}", self.device.label());
                None
            }
        };
        crate::battery::report(
            &self.battery_id(),
            self.device.name.as_deref().unwrap_or("Logitech device"),
            battery.map(|b| b.reading()),
        );
        let dpi = if self.device.dpi.is_some() { Some(self.dev.sensor_dpi(0)?.0) } else { None };
        let lighting = match &self.device.lighting {
            Some(lighting) => {
                let effects = lighting.effects.is_some();
                match LightingNow::read(&mut self.dev, lighting, effects) {
                    Ok(now) => Some(now),
                    Err(e @ (Error::Hid(_) | Error::Unreachable)) => return Err(e),
                    Err(e) => {
                        log::debug!("{} lighting: {e}", self.device.label());
                        None
                    }
                }
            }
            None => None,
        };
        if let Some(now) = self.controls.as_mut() {
            match now.refresh_wheels(&mut self.dev) {
                Err(e @ (Error::Hid(_) | Error::Unreachable)) => return Err(e),
                Err(e) => log::debug!("{} wheels: {e}", self.device.label()),
                Ok(()) => {}
            }
        }
        let host = self.host.as_ref().map(|h| HostLive { look: h.look.clone(), status: h.status() });
        let log = self.host_log();
        Ok(LogitechLive {
            battery,
            dpi,
            saved_dpi: self.saved_dpi,
            lighting,
            host,
            gave_back: self.gave_back.clone(),
            saved_look: self.lights.saved.clone(),
            host_log: (log.taken > 0).then_some(log),
            drive_at_start: self.wants_lights(),
            waiting: self.waiting.clone().filter(|_| self.host.is_none() && self.wants_lights()),
            light_memory: self.light_memory_live(),
            gkeys: self.gkeys_live(),
            memory: self.memory.clone(),
            controls: self.controls.clone(),
            controls_changeable: controls_changeable(&self.device)
                && self.controls.as_ref().is_some_and(|c| controls_blocked(&self.device, c).is_none()),
            fn_keys_only: fn_keys_only(&self.device),
            saved_controls: self.wanted_controls.clone(),
            actions_changeable: actions_changeable(&self.device),
            software_buttons: self
                .controls
                .iter()
                .flat_map(|c| &c.controls)
                .filter(|c| c.divertable())
                .map(|c| c.cid)
                .chain(self.controls.as_ref().and_then(|c| c.thumbwheel).map(|_| buttons::THUMB_WHEEL))
                .collect(),
            restore_available: !self.restore.is_empty() || !self.taken.is_empty(),
            controls_error: self.controls_error.clone(),
            taken_buttons: self.taken.iter().map(|&(control, _)| control).collect(),
            buttons_waiting: self.buttons_waiting.clone(),
        })
    }

    /// How soon the next tick comes while PeriHub drives the lights: sooner while it plays the logo's
    /// effect on the logo's key (see [`Host::animates`]).
    fn drive_every(&self) -> Duration {
        let animates = match (&self.host, &self.device.lighting) {
            (Some(host), Some(lighting)) => host.animates(lighting),
            _ => false,
        };
        if animates { host::ANIMATE_EVERY } else { EVENTS_EVERY }
    }

    /// The user wants PeriHub to drive the lights, and there is a look to show.
    fn wants_lights(&self) -> bool {
        self.lights.wanted.load(Ordering::SeqCst) && self.lights.saved.is_some()
    }

    /// Sets what the user chose for the wheels and buttons again, as the device has just connected or woken up.
    /// Only a device that is gone is an error.
    fn apply_saved_controls(&mut self) -> Result<()> {
        if self.wanted_controls.is_empty() || !controls_changeable(&self.device) {
            return Ok(());
        }
        let Some(now) = self.controls.clone() else { return Ok(()) };
        // Whatever happens next, the way back to the device's own settings is there.
        if let Some(own) = &self.own_controls {
            self.wanted_controls.keep_originals(own);
        }
        let wanted = &self.wanted_controls;
        let originals = wanted.originals.clone();
        self.restore = ControlsWanted {
            smartshift: originals.smartshift.filter(|_| now.smartshift.is_some()),
            high_resolution: originals.high_resolution.filter(|_| now.hires_wheel.is_some()),
            wheel_inverted: originals.wheel_inverted.filter(|_| now.hires_wheel.is_some()),
            thumb_inverted: originals.thumb_inverted.filter(|_| now.thumbwheel.is_some()),
            hires_scrolling: originals.hires_scrolling.filter(|_| now.hires_scrolling.is_some()),
            remaps: originals.remaps.into_iter().filter(|r| now.controls.iter().any(|c| c.cid == r.control)).collect(),
            fn_media_first: wanted.fn_original.filter(|_| now.fn_swap.is_some()),
            backlight: wanted.backlight_original.filter(|_| now.backlight.is_some()),
            ..ControlsWanted::default()
        };
        let nothing_to_set = ControlsWanted { fn_original: None, backlight_original: None, ..wanted.clone() }
            == ControlsWanted::default();
        if crate::writes::read_only() || nothing_to_set {
            return Ok(());
        }
        if let Some(blocked) = controls_blocked(&self.device, &now) {
            self.controls_error = Some(blocked);
            return Ok(());
        }
        match controls::apply(&mut self.dev, &now, &self.wanted_controls) {
            Ok(failed) if failed.is_empty() => {
                log::info!("{}: wheels and buttons set again", self.device.label());
            }
            Ok(failed) => self.controls_error = Some(failed.join("; ")),
            Err(e) => return Err(e),
        }
        // The buttons only when one was remapped: a keyboard has up to 41 keys to ask about, twice each.
        self.reread_controls(!self.wanted_controls.remaps.is_empty())
    }

    /// Reads the wheels and buttons again after a change: all of them, or only the wheels.
    fn reread_controls(&mut self, all: bool) -> Result<()> {
        let result = match self.controls.as_mut() {
            Some(now) if !all => now.refresh_wheels(&mut self.dev),
            _ => read_controls(&mut self.dev, &self.device).map(|read| self.controls = Some(read)),
        };
        match result {
            Err(e @ (Error::Hid(_) | Error::Unreachable)) => Err(e),
            Err(e) => {
                log::debug!("{}: reading its wheels and buttons again: {e}", self.device.label());
                Ok(())
            }
            Ok(()) => Ok(()),
        }
    }

    /// Changes one of the wheels or buttons (experimental), and keeps it to set it again every time the
    /// device connects. Returns the settings key and everything kept for the device.
    pub fn set_control(&mut self, change: ControlChange) -> Result<(String, ControlsWanted)> {
        if !controls_changeable(&self.device) {
            return Err(Error::Invalid("PeriHub does not change the wheels or buttons of this device".into()));
        }
        if fn_keys_only(&self.device)
            && !matches!(change, ControlChange::FnSwap { .. } | ControlChange::Backlight { .. })
        {
            return Err(Error::Invalid("PeriHub changes only the Fn keys and backlight of this keyboard".into()));
        }
        let now = self.controls.clone().ok_or_else(|| Error::Invalid("its wheels and buttons were not read".into()))?;
        crate::writes::refuse_if_read_only()?;
        if let Some(blocked) = controls_blocked(&self.device, &now) {
            return Err(Error::Protocol(blocked));
        }
        // Keep the connection-time backup available even if a write succeeds but verification fails.
        let own =
            self.own_controls.as_ref().ok_or_else(|| Error::Invalid("no original wheel and button settings".into()))?;
        match change {
            ControlChange::SmartShift { .. } => {
                self.restore.smartshift = Some(own.smartshift.ok_or(Error::FeatureMissing(feature::SMART_SHIFT))?)
            }
            ControlChange::HiresWheel { .. } => {
                self.restore.high_resolution =
                    Some(own.high_resolution.ok_or(Error::FeatureMissing(feature::HIRES_WHEEL))?);
                self.restore.wheel_inverted = own.wheel_inverted;
            }
            ControlChange::Thumbwheel { .. } => {
                self.restore.thumb_inverted =
                    Some(own.thumb_inverted.ok_or(Error::FeatureMissing(feature::THUMBWHEEL))?)
            }
            ControlChange::Remap { control, .. } => {
                let to = own
                    .remap_of(control)
                    .ok_or_else(|| Error::Invalid("no original mapping for this button".into()))?;
                if self.restore.remap_of(control).is_none() {
                    self.restore.remaps.push(controls::Remap { control, to });
                }
            }
            ControlChange::HiresScrolling { .. } => {
                self.restore.hires_scrolling =
                    Some(own.hires_scrolling.ok_or(Error::FeatureMissing(feature::HIRES_SCROLLING))?)
            }
            ControlChange::FnSwap { .. } => {
                let own = own.fn_media_first.ok_or(Error::FeatureMissing(feature::FN_INVERSION))?;
                self.restore.fn_media_first = Some(self.wanted_controls.fn_original.unwrap_or(own))
            }
            ControlChange::Backlight { .. } => {
                let own = own.backlight.ok_or(Error::FeatureMissing(feature::BACKLIGHT2))?;
                self.restore.backlight = Some(self.wanted_controls.backlight_original.unwrap_or(own))
            }
        }
        let result = match change {
            ControlChange::SmartShift { free_spin, threshold } => {
                let read = now.smartshift.ok_or(Error::FeatureMissing(crate::hidpp::feature::SMART_SHIFT))?;
                controls::set_smartshift(&mut self.dev, controls::SmartShift { free_spin, threshold }, read.enhanced)
            }
            ControlChange::HiresWheel { high_resolution, inverted } => {
                let wheel = now.hires_wheel.ok_or(Error::FeatureMissing(crate::hidpp::feature::HIRES_WHEEL))?;
                controls::set_hires_wheel(&mut self.dev, &wheel, high_resolution, inverted)
            }
            ControlChange::Thumbwheel { inverted } => {
                let thumb = now.thumbwheel.ok_or(Error::FeatureMissing(crate::hidpp::feature::THUMBWHEEL))?;
                controls::set_thumbwheel(&mut self.dev, &thumb, inverted)
            }
            ControlChange::Remap { control, to } => controls::remap(&mut self.dev, &now.controls, control, to),
            ControlChange::HiresScrolling { on } => {
                now.hires_scrolling.ok_or(Error::FeatureMissing(feature::HIRES_SCROLLING))?;
                controls::set_hires_scrolling(&mut self.dev, on)
            }
            ControlChange::FnSwap { media_first } => {
                let f = now.fn_swap.ok_or(Error::FeatureMissing(feature::FN_INVERSION))?;
                controls::set_fn_swap(&mut self.dev, &f, media_first)
            }
            ControlChange::Backlight { on, level } => {
                let b = now.backlight.ok_or(Error::FeatureMissing(feature::BACKLIGHT2))?;
                controls::set_backlight(&mut self.dev, &b, BacklightSet { on, level })
            }
        };
        if let Err(e) = result {
            log::warn!("{}: {change:?} failed: {e}", self.device.label());
            self.controls_error = Some(e.to_string());
            return Err(e);
        }
        self.controls_error = None;
        log::info!("{}: {change:?}", self.device.label());
        self.wanted_controls = change.into_wanted(std::mem::take(&mut self.wanted_controls));
        self.wanted_controls.keep_originals(&self.restore);
        if matches!(change, ControlChange::FnSwap { .. }) {
            self.wanted_controls.fn_original = self.restore.fn_media_first;
            if now.fn_swap.is_some_and(|f| f.kept_by_keyboard()) {
                self.wanted_controls.fn_media_first = None;
            }
        }
        if matches!(change, ControlChange::Backlight { .. }) {
            // Set once: the keyboard has backlight keys of its own.
            self.wanted_controls.backlight = None;
            self.wanted_controls.backlight_original = self.restore.backlight;
        }
        self.reread_controls(matches!(change, ControlChange::Remap { .. }))?;
        Ok((self.device.settings_key(), self.wanted_controls.clone()))
    }

    /// What is kept for the wheels and buttons: opening the device may have changed the originals in it (see
    /// [`controls::own_before`]).
    pub fn kept_controls(&self) -> &ControlsWanted {
        &self.wanted_controls
    }

    /// Puts back what the wheels and buttons PeriHub changed were before it changed them, and stops setting them.
    /// Returns the settings key and what could not be put back.
    pub fn reset_controls(&mut self) -> Result<(String, Vec<String>)> {
        if !controls_changeable(&self.device) {
            return Err(Error::Invalid("PeriHub does not change the wheels or buttons of this device".into()));
        }
        crate::writes::refuse_if_read_only()?;
        let now = self
            .controls
            .clone()
            .ok_or_else(|| Error::Invalid("no wheel and button backup for this connection".into()))?;
        let released = self.buttons.set_rules(Vec::new());
        self.run_effects(released);
        let mut failed = self.release_buttons()?;
        failed.extend(controls::apply(&mut self.dev, &now, &self.restore)?);
        log::info!("{}: wheels and buttons back to what they were before PeriHub changed them", self.device.label());
        self.reread_controls(true)?;
        if failed.is_empty() {
            self.wanted_controls = ControlsWanted::default();
            self.restore = ControlsWanted::default();
            self.controls_error = None;
        } else {
            self.controls_error = Some(failed.join("; "));
        }
        Ok((self.device.settings_key(), failed))
    }

    /// Gives the buttons the user chose actions for (experimental), replacing those it had: PeriHub diverts them
    /// and does the actions while it runs, and keeps them to take them again every time the device connects.
    /// Returns the settings key and everything kept for the device.
    pub fn set_actions(&mut self, rules: Vec<ButtonRule>) -> Result<(String, ControlsWanted)> {
        crate::writes::refuse_if_read_only()?;
        if !actions_changeable(&self.device) {
            return Err(Error::Invalid("PeriHub does not change the wheels or buttons of this device".into()));
        }
        buttons::validate(&rules)?;
        let now = self.controls.clone().ok_or_else(|| Error::Invalid("its wheels and buttons were not read".into()))?;
        if !now.read_errors.is_empty() && !rules.is_empty() {
            return Err(Error::Protocol(now.read_errors.join("; ")));
        }
        for (control, gesture) in buttons::controls(&rules) {
            if control == buttons::THUMB_WHEEL {
                if now.thumbwheel.is_none() {
                    return Err(Error::Invalid("this device has no thumb wheel PeriHub read".into()));
                }
                continue;
            }
            let found = now.controls.iter().find(|c| c.cid == control).filter(|c| c.divertable());
            let found =
                found.ok_or_else(|| Error::Invalid(format!("control {control:#06x} cannot be taken by PeriHub")))?;
            if gesture && !found.gesture() {
                return Err(Error::Invalid(format!("control {control:#06x} is not a gesture button")));
            }
        }
        for rule in &rules {
            let dpis: &[u16] = match &rule.action {
                ButtonAction::DpiShift { dpi } => std::slice::from_ref(dpi),
                ButtonAction::DpiCycle { values } => values,
                _ => continue,
            };
            let caps = self.device.dpi.as_ref().filter(|_| dpi_changeable(&self.device));
            let caps = caps.ok_or_else(|| Error::Invalid("PeriHub does not change the DPI of this device".into()))?;
            dpis.iter().try_for_each(|&dpi| check_dpi(caps, dpi))?;
        }
        let previous = std::mem::replace(&mut self.wanted_controls.actions, rules);
        let result = self.take_buttons();
        if !matches!(&result, Ok(failed) if failed.is_empty()) {
            self.wanted_controls.actions = previous;
            let rollback = self.take_buttons();
            let failures = result?;
            let mut messages = failures;
            messages.extend(rollback?);
            let error = messages.join("; ");
            self.controls_error = Some(error.clone());
            return Err(Error::Protocol(error));
        }
        self.update_button_rules();
        self.controls_error = None;
        log::info!("{}: {} button actions", self.device.label(), self.wanted_controls.actions.len());
        self.reread_controls(true)?;
        Ok((self.device.settings_key(), self.wanted_controls.clone()))
    }

    /// Diverts the buttons that have actions and gives back those that no longer have any: only on a device whose
    /// buttons PeriHub may change, and not while another Logitech program runs (it would take them too: they are
    /// given back, and taken again once it quits). Returns what failed; only a device that is gone is an error.
    fn take_buttons(&mut self) -> Result<Vec<String>> {
        self.last_buttons_check = Instant::now();
        if crate::writes::read_only() {
            self.buttons_waiting = (!self.wanted_controls.actions.is_empty()).then(|| "Read-only mode".into());
            return Ok(Vec::new());
        }
        let focused = (self.focused)();
        let mut wanted = if actions_changeable(&self.device) {
            buttons::controls_in_focus(&self.wanted_controls.actions, focused.as_deref())
        } else {
            Vec::new()
        };
        self.last_focus = focused;
        self.buttons_waiting = None;
        if !wanted.is_empty()
            && let Some(now) = &self.controls
            && !now.read_errors.is_empty()
        {
            self.controls_error = Some(now.read_errors.join("; "));
            wanted.clear();
        }
        if !wanted.is_empty() {
            let others = (self.programs)();
            if !others.is_empty() {
                self.buttons_waiting = Some(format!("{} is running", others.join(", ")));
                wanted.clear();
            }
        }
        if !wanted.is_empty()
            && self.injector.is_none()
            && self.wanted_controls.actions.iter().any(|r| {
                matches!(r.action, ButtonAction::Keys { .. } | ButtonAction::Media { .. } | ButtonAction::Mouse { .. })
                    || r.action.thumb_step().is_some()
            })
        {
            match (self.open_injector)() {
                Ok(injector) => self.injector = Some(injector),
                Err(e) => {
                    // Nothing could do their actions: none of them stays taken.
                    let message = format!("Cannot send button actions: {e}");
                    let mut failed = vec![message];
                    failed.extend(self.reconcile_buttons(&[])?);
                    self.controls_error = Some(failed.join("; "));
                    return Ok(failed);
                }
            }
        }
        self.reconcile_buttons(&wanted)
    }

    /// Some button has an action for given apps only, so what PeriHub takes depends on the app in focus.
    fn follows_focus(&self) -> bool {
        actions_changeable(&self.device) && self.wanted_controls.actions.iter().any(|r| r.app.is_some())
    }

    fn release_buttons(&mut self) -> Result<Vec<String>> {
        self.reconcile_buttons(&[])
    }

    fn update_button_rules(&mut self) {
        let rules = self
            .wanted_controls
            .actions
            .iter()
            .filter(|r| self.taken.iter().any(|&(cid, _)| cid == r.control))
            .cloned()
            .collect();
        let released = self.buttons.set_rules(rules);
        self.run_effects(released);
    }

    fn reconcile_buttons(&mut self, wanted: &[(u16, bool)]) -> Result<Vec<String>> {
        let before = self.taken.clone();
        let Some(now) = self.controls.clone() else { return Ok(Vec::new()) };
        let mut failed = Vec::new();
        for (control, raw) in self.taken.clone() {
            if wanted.contains(&(control, raw)) {
                continue;
            }
            match self.set_diversion(control, false, raw) {
                Err(e @ (Error::Hid(_) | Error::Unreachable)) => return Err(e),
                Err(e) => {
                    failed.push(format!("giving back {control:#06x}: {e}"));
                    continue;
                }
                Ok(()) => {}
            }
            self.taken.retain(|&t| t != (control, raw));
        }
        if self.taken.is_empty() {
            let released = self.buttons.release_all();
            self.run_effects(released);
        }
        for &(control, raw) in wanted {
            if self.taken.contains(&(control, raw)) {
                continue;
            }
            let available = if control == buttons::THUMB_WHEEL {
                controls::check_thumb_available(&mut self.dev, &now)
            } else {
                controls::check_available(&mut self.dev, &now.controls, control, raw)
            };
            match available {
                Err(e @ (Error::Hid(_) | Error::Unreachable)) => return Err(e),
                Err(e) => {
                    failed.push(e.to_string());
                    continue;
                }
                Ok(()) => {}
            }
            // Even a timeout can follow a successful write. Keep ownership until a release is verified, written
            // down before the write, so that a crash right after it still gives the button back at the next start.
            self.taken.push((control, raw));
            self.remember_taken();
            match self.set_diversion(control, true, raw) {
                Err(e @ (Error::Hid(_) | Error::Unreachable)) => return Err(e),
                Err(e) => {
                    failed.push(format!("taking {control:#06x}: {e}"));
                    match self.set_diversion(control, false, raw) {
                        Ok(()) => self.taken.retain(|&t| t != (control, raw)),
                        Err(e) => failed.push(format!("giving back {control:#06x}: {e}")),
                    }
                }
                Ok(()) => {}
            }
        }
        if self.taken != before {
            self.update_button_rules();
            self.remember_taken();
        }
        if self.taken != before && self.taken.iter().any(|&(_, raw)| raw) && self.device.dpi.is_some() {
            match self.dev.sensor_dpi(0) {
                Ok((dpi, _)) => self.gesture_min = (i32::from(dpi) / 10).max(1),
                Err(e @ (Error::Hid(_) | Error::Unreachable)) => return Err(e),
                Err(_) => {}
            }
        }
        if !failed.is_empty() {
            self.controls_error = Some(failed.join("; "));
        }
        Ok(failed)
    }

    /// Diverts a button, or the thumb wheel, to PeriHub or gives it back.
    fn set_diversion(&mut self, control: u16, on: bool, raw: bool) -> Result<()> {
        if control == buttons::THUMB_WHEEL {
            controls::set_thumb_diversion(&mut self.dev, on)
        } else {
            controls::set_diversion(&mut self.dev, control, on, raw)
        }
    }

    /// Writes down the buttons PeriHub has taken (nothing when none), for [`Self::adopt_left_behind`].
    fn remember_taken(&self) {
        let Some(path) = &self.taken_file else { return };
        let result = if self.taken.is_empty() {
            match std::fs::remove_file(path) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                other => other,
            }
        } else {
            let text = serde_json::to_string(&self.taken).unwrap_or_default();
            path.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::write(path, text))
        };
        if let Err(e) = result {
            log::warn!("{}: cannot write down the buttons PeriHub took: {e}", self.device.label());
        }
    }

    /// After a crash the device still sends the presses of the buttons PeriHub took to nobody, until it resets: the
    /// ones written down that are still diverted are PeriHub's again, given back by [`Self::take_buttons`] unless
    /// they still have actions. Not while another Logitech program runs: it may have taken them since.
    fn adopt_left_behind(&mut self) -> Result<()> {
        let Some(path) = &self.taken_file else { return Ok(()) };
        let Ok(text) = std::fs::read_to_string(path) else { return Ok(()) };
        let listed: Vec<(u16, bool)> = serde_json::from_str(&text).unwrap_or_default();
        if listed.is_empty() || crate::writes::read_only() || !(self.programs)().is_empty() {
            return Ok(());
        }
        let Some(now) = self.controls.clone() else { return Ok(()) };
        for (control, raw) in listed {
            let thumb = control == buttons::THUMB_WHEEL;
            if !(thumb && now.thumbwheel.is_some() || now.controls.iter().any(|c| c.cid == control && c.divertable())) {
                continue;
            }
            let diverted = if thumb {
                controls::thumb_diverted(&mut self.dev)
            } else {
                controls::diverted(&mut self.dev, control)
            };
            match diverted {
                Ok(true) => {
                    log::info!("{}: button {control:#06x} left diverted by PeriHub, taken back", self.device.label());
                    self.taken.push((control, raw));
                }
                Ok(false) => {}
                Err(e @ (Error::Hid(_) | Error::Unreachable)) => return Err(e),
                Err(e) => log::warn!("{}: button {control:#06x}: {e}", self.device.label()),
            }
        }
        self.update_button_rules();
        if self.taken.is_empty() {
            self.remember_taken();
        } else if self.wanted_controls.actions.is_empty() || !actions_changeable(&self.device) {
            // Nothing left to do with them: given back now (with actions, take_buttons does it).
            let failed = self.release_buttons()?;
            if !failed.is_empty() {
                self.controls_error = Some(failed.join("; "));
            }
        }
        Ok(())
    }

    /// Gives every button PeriHub took back and lets go of what they hold, as PeriHub stops; errors are only
    /// logged: a device that is gone has forgotten them anyway.
    fn give_back_buttons(&mut self) {
        let released = self.buttons.release_all();
        self.run_effects(released);
        match self.release_buttons() {
            Ok(failed) if failed.is_empty() => {}
            Ok(failed) => self.controls_error = Some(failed.join("; ")),
            Err(e) => self.controls_error = Some(e.to_string()),
        }
    }

    /// Reads the notifications of the buttons PeriHub took and does their actions.
    fn button_events(&mut self) -> Result<()> {
        let events = self.dev.events(BUTTON_EVENTS_WAIT_MS)?;
        let mut effects = Vec::new();
        for event in &events {
            match (event.feature, event.event) {
                (feature::REPROG_CONTROLS_V4, 0) => {
                    let focused = (self.focused)();
                    effects.extend(self.buttons.on_held(&event.data, focused.as_deref(), self.gesture_min));
                }
                (feature::REPROG_CONTROLS_V4, 1) => self.buttons.on_move(&event.data),
                (feature::THUMBWHEEL, 0) if self.taken.iter().any(|&(c, _)| c == buttons::THUMB_WHEEL) => {
                    let focused = (self.focused)();
                    effects.extend(self.buttons.on_thumb(&event.data, focused.as_deref()));
                }
                _ => {}
            }
        }
        self.run_effects(effects);
        Ok(())
    }

    fn run_effects(&mut self, effects: Vec<Effect>) {
        for effect in effects {
            if let Err(e) = self.run_effect(&effect) {
                self.controls_error = Some(format!("Button action: {e}"));
                log::warn!("{}: {effect:?}: {e}", self.device.label());
            }
        }
    }

    fn run_effect(&mut self, effect: &Effect) -> Result<()> {
        match *effect {
            Effect::Keys { modifiers, key, down } => self.inject(|i| i.keys(modifiers, key, down)),
            Effect::Media { usage, down } => self.inject(|i| i.consumer(usage, down)),
            Effect::Mouse { buttons, down } => self.inject(|i| i.buttons(buttons, down)),
            Effect::HScroll { amount } => self.inject(|i| i.hwheel(amount)),
            // Ctrl held around the scroll wheel, as the zoom of most programs reads it.
            Effect::Zoom { amount } => self.inject(|i| {
                i.keys(0x01, 0, true)?;
                let scrolled = i.wheel(amount);
                i.keys(0x01, 0, false)?;
                scrolled
            }),
            Effect::DpiShift { dpi, down: true } => {
                let (before, _) = self.dev.sensor_dpi(0)?;
                self.dpi_before_shift.get_or_insert(before);
                self.apply_dpi(dpi)
            }
            Effect::DpiShift { down: false, .. } => match self.dpi_before_shift {
                Some(before) => {
                    self.apply_dpi(before)?;
                    self.dpi_before_shift = None;
                    Ok(())
                }
                None => Ok(()),
            },
            Effect::DpiCycle { ref values } => {
                let (now, _) = self.dev.sensor_dpi(0)?;
                match buttons::next_dpi(values, now) {
                    Some(next) => self.apply_dpi(next),
                    None => Ok(()),
                }
            }
        }
    }

    fn inject(&mut self, action: impl FnOnce(&mut dyn Injector) -> Result<()>) -> Result<()> {
        if self.injector.is_none() {
            self.injector = Some((self.open_injector)()?);
        }
        action(self.injector.as_deref_mut().expect("just opened"))
    }

    fn apply_dpi(&mut self, dpi: u16) -> Result<()> {
        if !dpi_changeable(&self.device) {
            return Err(Error::Invalid("PeriHub does not change the DPI of this device".into()));
        }
        let caps = self.device.dpi.as_ref().ok_or(Error::FeatureMissing(feature::ADJUSTABLE_DPI))?;
        check_dpi(caps, dpi)?;
        self.dev.set_sensor_dpi(0, dpi)?;
        if self.dev.sensor_dpi(0)?.0 != dpi {
            return Err(Error::Protocol(format!("DPI read-back differs from {dpi}")));
        }
        Ok(())
    }

    /// Sets the DPI and keeps it, to set it again every time the device connects. Returns the key
    /// to save it under (see [`UnsupportedDevice::settings_key`]).
    pub fn set_dpi(&mut self, dpi: u16) -> Result<String> {
        self.apply_dpi(dpi)?;
        self.saved_dpi = Some(dpi);
        log::info!("{}: DPI set to {dpi}", self.device.label());
        Ok(self.device.settings_key())
    }

    /// Goes back to the device's own default DPI and stops setting one. Returns the settings key.
    pub fn reset_dpi(&mut self) -> Result<String> {
        let (_, default) = self.dev.sensor_dpi(0)?;
        self.apply_dpi(default)?;
        self.saved_dpi = None;
        log::info!("{}: DPI back to its default, {default}", self.device.label());
        Ok(self.device.settings_key())
    }
}

impl Drop for LogitechTask {
    fn drop(&mut self) {
        self.give_back_buttons();
        self.release("PeriHub stopped driving them", false);
        self.release_keys("PeriHub stopped");
        crate::battery::forget(&self.battery_id());
    }
}

impl DeviceTask for LogitechTask {
    fn tick(&mut self) -> Result<Duration> {
        self.undo_light_memory_if_due();
        if !self.memory_read {
            self.read_memory()?;
        }
        // Read-only mode went on some other way while PeriHub drove the lights: nothing can be sent
        // any more, not even to give them back (the app gives them back before it turns it on).
        if self.host.is_some() && crate::writes::read_only() {
            log::info!("{}: read-only mode is on: PeriHub no longer drives the lights", self.device.label());
            self.end_host();
        }
        // The keyboard's notices, read once for the G keys and for host mode.
        if self.host.is_some() || self.gkeys.is_some() {
            match self.dev.events(0) {
                Ok(events) => self.pending_events.extend(events),
                Err(e @ (Error::Hid(_) | Error::Unreachable)) => {
                    self.end_host();
                    return Err(e);
                }
                Err(e) => log::debug!("{}: {e}", self.device.label()),
            }
        }
        self.keys_tick()?;
        let keys_every = self.gkeys.as_ref().map(|_| KEYS_EVERY);
        if self.host.is_some() {
            let result = self.drive_tick();
            self.pending_events.clear();
            result?;
            return Ok(keys_every.map_or(self.drive_every(), |k| k.min(self.drive_every())));
        }
        self.pending_events.clear();
        // The user wants PeriHub to drive the lights and it does not: tried again every few
        // seconds, such as once G HUB or Solaar quit.
        let auto = self.wants_lights() && !self.auto_paused;
        if auto && self.last_host_check.elapsed() >= HOST_CHECK_EVERY {
            self.last_host_check = Instant::now();
            self.auto_take()?;
            if self.host.is_some() {
                return Ok(self.drive_every());
            }
        }
        if crate::writes::read_only() && !self.taken.is_empty() {
            let released = self.buttons.release_all();
            self.run_effects(released);
        }
        // The buttons wait for another Logitech program to quit: tried again every few seconds. Those with actions
        // for given apps only are taken while one of them is in focus, and given back as soon as another one is
        // (not while a button is held: once it is released).
        if !self.auto_paused && !self.wanted_controls.actions.is_empty() {
            let focus_moved = self.follows_focus() && (self.focused)() != self.last_focus && self.buttons.idle();
            if focus_moved || self.last_buttons_check.elapsed() >= HOST_CHECK_EVERY {
                self.take_buttons()?;
            }
        }
        if !self.taken.is_empty() && !crate::writes::read_only() {
            self.button_events()?;
        }
        if self.last_check.elapsed() >= CHECK_EVERY {
            self.last_check = Instant::now();
            // A device that fell asleep or was turned off ends the thread: it has forgotten its
            // DPI, which is set again when it is opened next.
            match self.dev.protocol_version() {
                Err(e @ (Error::Hid(_) | Error::Unreachable)) => return Err(e),
                Err(e) => log::debug!("{}: {e}", self.device.label()),
                Ok(_) => {}
            }
        }
        if !self.no_battery && self.battery.due(Instant::now()) {
            self.read_battery_quietly();
        }
        let mut next = CHECK_EVERY.saturating_sub(self.last_check.elapsed());
        if auto {
            next = next.min(HOST_CHECK_EVERY.saturating_sub(self.last_host_check.elapsed()));
        }
        if !self.no_battery {
            next = next.min(self.battery.wait(Instant::now()));
        }
        if self.gkeys_info.is_some() {
            next = next.min(keys_every.unwrap_or(HOST_CHECK_EVERY));
        }
        if !self.auto_paused && !self.wanted_controls.actions.is_empty() {
            next = next.min(HOST_CHECK_EVERY.saturating_sub(self.last_buttons_check.elapsed()));
            if self.follows_focus() {
                next = next.min(FOCUS_CHECK_EVERY);
            }
        }
        if let Some((_, at)) = &self.light_undo {
            let left = at.saturating_duration_since(Instant::now());
            // Up in read-only mode: put back at the first look after the mode is off, not by spinning until then.
            if !(left.is_zero() && crate::writes::read_only()) {
                next = next.min(left);
            }
        }
        // Taken buttons: their notifications are read again at once (each look waits a little).
        if !self.taken.is_empty() && !crate::writes::read_only() {
            next = Duration::ZERO;
        }
        Ok(next)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;
    use crate::hidpp::tests::{FakeDevice, receiver_error, reply};

    #[test]
    fn only_dpi_values_the_device_reports_are_accepted() {
        let range = DpiCapabilities { min: 200, max: 8000, step: 50, list: Vec::new() };
        assert!(check_dpi(&range, 200).is_ok() && check_dpi(&range, 1650).is_ok() && check_dpi(&range, 8000).is_ok());
        assert!(
            check_dpi(&range, 100).is_err() && check_dpi(&range, 8050).is_err() && check_dpi(&range, 1625).is_err()
        );
        let list = DpiCapabilities { min: 400, max: 1600, step: 0, list: vec![400, 800, 1600] };
        assert!(check_dpi(&list, 800).is_ok() && check_dpi(&list, 1000).is_err());
    }

    /// A mouse in slot 1 with battery (0x1004) and DPI (0x2201): 200 to 8000 in steps of 50, 1000 now,
    /// 1000 by default. Records every DPI it is set to; `asleep` makes it stop answering.
    struct Mouse {
        dpi: u16,
        set: Vec<u16>,
        asleep: bool,
    }

    const FEATURES: &[u16] = &[feature::ROOT, feature::UNIFIED_BATTERY, feature::ADJUSTABLE_DPI, feature::DEVICE_INFO];

    /// The unit id the simulated mouse reports.
    const UNIT: [u8; 4] = [0x12, 0x34, 0x56, 0x78];

    fn open(saved: Option<u16>, dpi_feature: bool) -> (Result<LogitechTask>, Arc<Mutex<Mouse>>) {
        open_with(saved, dpi_feature, None, UNIT)
    }

    /// `known_unit`: the unit id read earlier from the device in that slot.
    fn open_with(
        saved: Option<u16>,
        dpi_feature: bool,
        onboard: Option<crate::hidpp::OnboardInfo>,
        known_unit: [u8; 4],
    ) -> (Result<LogitechTask>, Arc<Mutex<Mouse>>) {
        let mouse = Arc::new(Mutex::new(Mouse { dpi: 1000, set: Vec::new(), asleep: false }));
        let state = mouse.clone();
        let fake = FakeDevice::new(move |request| {
            let mut m = state.lock().unwrap();
            if m.asleep {
                return vec![receiver_error(request, 0x09)];
            }
            let (index, function) = (request[2] as usize, request[3] >> 4);
            let payload = match (FEATURES.get(index).copied(), function) {
                (Some(feature::ROOT), 1) => vec![4, 5, request[6]],
                (Some(feature::ROOT), 0) => {
                    let id = u16::from_be_bytes([request[4], request[5]]);
                    vec![FEATURES.iter().position(|&f| f == id).unwrap_or(0) as u8]
                }
                (Some(feature::UNIFIED_BATTERY), 1) => vec![80, 0x04, 0, 0],
                (Some(feature::DEVICE_INFO), 0) => [&[1][..], &UNIT, &[0, 0x02, 0xB0, 0x34]].concat(),
                (Some(feature::ADJUSTABLE_DPI), 2) => {
                    let [h, l] = m.dpi.to_be_bytes();
                    vec![0, h, l, 0x03, 0xE8]
                }
                (Some(feature::ADJUSTABLE_DPI), 3) => {
                    m.dpi = u16::from_be_bytes([request[5], request[6]]);
                    let dpi = m.dpi;
                    m.set.push(dpi);
                    vec![0]
                }
                _ => vec![],
            };
            vec![reply(request, &payload)]
        });
        let dev = HidppDevice::behind_receiver(fake, None, 1, true).unwrap();
        let device = UnsupportedDevice {
            slot: 1,
            name: Some("MX Master 3S".into()),
            kind: Some(3),
            protocol: "4.5".into(),
            wireless_id: None,
            unit_id: Some(known_unit),
            device_info: None,
            firmware: Vec::new(),
            features: Vec::new(),
            dpi: dpi_feature.then(|| DpiCapabilities { min: 200, max: 8000, step: 50, list: Vec::new() }),
            dpi_extended: None,
            report_rates_ms: Vec::new(),
            report_rates_hz: Vec::new(),
            onboard,
            lighting: None,
            led_zones: Vec::new(),
            pointer: None,
            scrolling: None,
            battery: None,
            battery_reply: None,
            read_only: false,
            read_errors: Vec::new(),
            layout: None,
            easy_switch: None,
            backlight: None,
            transcript: String::new(),
        };
        (LogitechTask::open(dev, device, saved, LightsMemory::default(), KeysLink::default()), mouse)
    }

    /// The MX Master 3S For Business of issue #179 as PeriHub read it: its report's transcript, replayed.
    fn mx_master_3s_from_its_report() -> UnsupportedDevice {
        use crate::replay::{Classifier, MAIN, Replay, Transcript};
        let path =
            concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/transcripts/logitech-mx-master-3s-receiver.json");
        let t = Transcript::from_json(&std::fs::read_to_string(path).unwrap()).unwrap();
        let replay = Replay::new(&t, Classifier::Hidpp).unwrap();
        let mut dev = HidppDevice::behind_receiver(replay.collection(MAIN), None, 1, true).unwrap();
        UnsupportedDevice::read(&mut dev, 1).unwrap()
    }

    /// That mouse, opened on a simulated one with the same features at the same indexes, whose wheels and
    /// controls are as `SimMouse` lays them out (the report did not read them).
    fn open_mx(
        device: UnsupportedDevice,
        saved: ControlsWanted,
    ) -> (Result<LogitechTask>, Arc<Mutex<crate::hidpp::controls::tests::SimMouse>>) {
        use crate::hidpp::controls::tests::{MX_MASTER_3S, SimMouse};
        let ids: Vec<u16> = device.features.iter().map(|f| f.id).collect();
        assert_eq!(ids[..MX_MASTER_3S.len() - 1], MX_MASTER_3S[1..], "the simulated mouse has the report's indexes");
        let sim = Arc::new(Mutex::new(SimMouse::new()));
        let state = sim.clone();
        let fake = FakeDevice::new(move |request| match state.lock().unwrap().answer(request) {
            Some(answer) => vec![answer],
            None => panic!("not simulated: {:02x?}", &request[..7]),
        });
        let dev = HidppDevice::behind_receiver(fake, None, 1, true).unwrap();
        (LogitechTask::open_with_controls(dev, device, None, saved, LightsMemory::default(), KeysLink::default()), sim)
    }

    #[test]
    fn the_mx_master_3s_of_issue_179_gets_its_wheels_and_buttons_set_again_and_put_back() {
        use crate::hidpp::controls::{Remap, SmartShift};
        let device = mx_master_3s_from_its_report();
        assert!(dpi_changeable(&device) && controls_changeable(&device) && !lights_drivable(&device));
        let saved = ControlsWanted {
            smartshift: Some(SmartShift { free_spin: true, threshold: 30 }),
            remaps: vec![Remap { control: 0x53, to: 0x56 }],
            ..Default::default()
        };
        let (task, sim) = open_mx(device, saved.clone());
        let mut task = task.unwrap();
        {
            let m = sim.lock().unwrap();
            assert_eq!(m.smartshift[..2], [1, 30], "set again when it connected");
            assert_eq!(m.controls[3].5, 0x56);
        }
        let live = task.live().unwrap();
        assert!(live.controls_changeable);
        let kept = ControlsWanted { originals: live.saved_controls.originals.clone(), ..saved.clone() };
        assert_eq!(live.saved_controls, kept, "nothing but the mouse's own values is added");
        assert_eq!(live.dpi, Some(1000));
        let controls = live.controls.unwrap();
        assert_eq!(controls.controls[3].mapped_to, 0x56);
        assert!(controls.smartshift.unwrap().free_spin);

        let (key, wanted) = task.set_control(ControlChange::Thumbwheel { inverted: true }).unwrap();
        assert_eq!(key, task.device.settings_key());
        assert_eq!(wanted.thumb_inverted, Some(true));
        assert_eq!(sim.lock().unwrap().thumb, [0, 1]);

        // Back to what it had when it connected: ratchet at 10, back does its own action, the thumb wheel the
        // way it was. Nothing is set any more.
        let (_, failed) = task.reset_controls().unwrap();
        assert!(failed.is_empty(), "{failed:?}");
        let m = sim.lock().unwrap();
        assert_eq!(m.smartshift[..2], [2, 10]);
        assert_eq!(m.controls[3].5, 0);
        assert_eq!(m.thumb, [0, 0]);
        drop(m);
        assert!(task.live().unwrap().saved_controls.is_empty());
    }

    /// Records what the buttons PeriHub takes press, as text.
    struct Recorder(Arc<Mutex<Vec<String>>>);

    impl Injector for Recorder {
        fn keys(&mut self, modifiers: u8, key: u8, down: bool) -> Result<()> {
            self.0.lock().unwrap().push(format!("keys {modifiers:02x} {key:02x} {down}"));
            Ok(())
        }
        fn buttons(&mut self, buttons: u16, down: bool) -> Result<()> {
            self.0.lock().unwrap().push(format!("buttons {buttons:02x} {down}"));
            Ok(())
        }
        fn consumer(&mut self, usage: u16, down: bool) -> Result<()> {
            self.0.lock().unwrap().push(format!("consumer {usage:04x} {down}"));
            Ok(())
        }
        fn wheel(&mut self, amount: i8) -> Result<()> {
            self.0.lock().unwrap().push(format!("wheel {amount}"));
            Ok(())
        }
        fn hwheel(&mut self, amount: i8) -> Result<()> {
            self.0.lock().unwrap().push(format!("hwheel {amount}"));
            Ok(())
        }
        fn text(&mut self, _: &str) -> Result<()> {
            Ok(())
        }
    }

    /// A notification of 0x1B04 (index 9 on that mouse) from slot 1.
    fn button_event(event: u8, data: &[u8]) -> Vec<u8> {
        let mut report = vec![0u8; 20];
        report[..4].copy_from_slice(&[0x11, 1, 9, event << 4]);
        report[4..4 + data.len()].copy_from_slice(data);
        report
    }

    /// [`open_mx`], with the queue of what the mouse sends and a recorder for what PeriHub presses.
    type WithEvents = (
        LogitechTask,
        Arc<Mutex<crate::hidpp::controls::tests::SimMouse>>,
        Arc<Mutex<std::collections::VecDeque<Vec<u8>>>>,
        Arc<Mutex<Vec<String>>>,
    );

    fn open_mx_with_events() -> WithEvents {
        use crate::hidpp::controls::tests::SimMouse;
        let mut mouse = SimMouse::new();
        mouse.controls[5].6 = 0;
        let sim = Arc::new(Mutex::new(mouse));
        let (task, pending, pressed) = open_mx_on(&sim, ControlsWanted::default());
        (task, sim, pending, pressed)
    }

    /// [`open_mx_on`]: the task, the queue of what the mouse sends and what PeriHub presses.
    type Opened = (LogitechTask, Arc<Mutex<std::collections::VecDeque<Vec<u8>>>>, Arc<Mutex<Vec<String>>>);

    /// The task of the simulated mouse `sim`, opened with `saved` as the settings kept for it.
    fn open_mx_on(sim: &Arc<Mutex<crate::hidpp::controls::tests::SimMouse>>, saved: ControlsWanted) -> Opened {
        let state = sim.clone();
        let fake = FakeDevice::new(move |request| match state.lock().unwrap().answer(request) {
            Some(answer) => vec![answer],
            None => panic!("not simulated: {:02x?}", &request[..7]),
        });
        let pending = fake.pending.clone();
        let dev = HidppDevice::behind_receiver(fake, None, 1, true).unwrap();
        let device = mx_master_3s_from_its_report();
        let mut task =
            LogitechTask::open_with_controls(dev, device, None, saved, LightsMemory::default(), KeysLink::default())
                .unwrap();
        let pressed = Arc::new(Mutex::new(Vec::new()));
        let log = pressed.clone();
        task.open_injector = Box::new(move || Ok(Box::new(Recorder(log.clone())) as Box<dyn Injector>));
        task.focused = || Some("firefox".to_string());
        (task, pending, pressed)
    }

    /// An office mouse or keyboard (`kind`) behind a receiver PeriHub does not only read, with the features of `sim`.
    fn open_office(
        sim: &Arc<Mutex<crate::hidpp::controls::tests::SimMouse>>,
        kind: u8,
        saved: ControlsWanted,
    ) -> LogitechTask {
        let mut device = mx_master_3s_from_its_report();
        device.name = Some("Office device".into());
        device.kind = Some(kind);
        device.dpi = None;
        let ids = sim.lock().unwrap().features.clone();
        device.features = ids.into_iter().map(|id| crate::hidpp::FeatureEntry { id, kind: 0, version: 0 }).collect();
        let state = sim.clone();
        let fake = FakeDevice::new(move |request| match state.lock().unwrap().answer(request) {
            Some(answer) => vec![answer],
            // A function it does not have: HID++ 2.0 error 7.
            None => {
                let mut error = vec![0u8; 20];
                error[..7].copy_from_slice(&[0x11, request[1], 0xFF, request[2], request[3], 0x07, 0]);
                vec![error]
            }
        });
        let dev = HidppDevice::behind_receiver(fake, None, 1, true).unwrap();
        LogitechTask::open_with_controls(dev, device, None, saved, LightsMemory::default(), KeysLink::default())
            .unwrap()
    }

    fn office_sim(features: &[u16]) -> Arc<Mutex<crate::hidpp::controls::tests::SimMouse>> {
        let mut sim = crate::hidpp::controls::tests::SimMouse::new();
        sim.features = features.to_vec();
        Arc::new(Mutex::new(sim))
    }

    #[test]
    fn office_settings_are_shown_as_the_device_has_them_after_a_change() {
        let mouse = office_sim(&[0x0000, 0x0001, 0x1004, 0x2120]);
        let mut task = open_office(&mouse, 3, ControlsWanted::default());
        task.set_control(ControlChange::HiresScrolling { on: true }).unwrap();
        assert_eq!(task.live().unwrap().controls.unwrap().hires_scrolling, Some(true));

        let keyboard = office_sim(&[0x0000, 0x0001, 0x1004, 0x1814, 0x40A3]);
        let mut task = open_office(&keyboard, 0, ControlsWanted::default());
        task.set_control(ControlChange::FnSwap { media_first: true }).unwrap();
        assert!(task.live().unwrap().controls.unwrap().fn_swap.unwrap().media_first);
        // The keyboard's own Fn Lock key.
        keyboard.lock().unwrap().fn_hosts[0] = 0;
        assert!(!task.live().unwrap().controls.unwrap().fn_swap.unwrap().media_first);
    }

    use crate::hidpp::controls::tests::{MX_MASTER_3S, SimMouse};

    /// The simulated mouse with settings of its own, and what PeriHub keeps after changing every one of them.
    fn changed_mouse() -> (Arc<Mutex<SimMouse>>, ControlsWanted) {
        let sim = office_sim(MX_MASTER_3S);
        own_settings(&mut sim.lock().unwrap(), 20);
        let mut task = open_office(&sim, 3, ControlsWanted::default());
        for change in [
            ControlChange::SmartShift { free_spin: false, threshold: 50 },
            ControlChange::HiresWheel { high_resolution: false, inverted: true },
            ControlChange::Thumbwheel { inverted: true },
            ControlChange::Remap { control: 0x53, to: 0x52 },
        ] {
            task.set_control(change).unwrap();
        }
        let saved = task.kept_controls().clone();
        (sim, saved)
    }

    /// High resolution on, and Back mapped to Forward by another program.
    fn own_settings(sim: &mut SimMouse, threshold: u8) {
        sim.smartshift = [2, threshold, 10];
        sim.wheel_mode = 0x02;
        sim.thumb = [0, 0];
        sim.controls.iter_mut().find(|c| c.0 == 0x53).unwrap().5 = 0x56;
    }

    fn has_own_settings(sim: &SimMouse, threshold: u8) -> bool {
        let back = sim.controls.iter().find(|c| c.0 == 0x53).unwrap().5;
        (sim.smartshift, sim.wheel_mode, sim.thumb, back) == ([2, threshold, 10], 0x02, [0, 0], 0x56)
    }

    #[test]
    fn a_mouse_that_stayed_on_gets_its_own_settings_back_after_peri_hub_starts_again() {
        let (sim, saved) = changed_mouse();
        assert!(!has_own_settings(&sim.lock().unwrap(), 20));
        // As the settings file keeps it. The button under the wheel was pressed in the meantime.
        let saved: ControlsWanted = serde_json::from_str(&serde_json::to_string(&saved).unwrap()).unwrap();
        sim.lock().unwrap().smartshift[0] = 1;
        // Twice: what the second start keeps is still the mouse's own.
        let saved = open_office(&sim, 3, saved).kept_controls().clone();
        let mut task = open_office(&sim, 3, saved);
        // A further change does not take PeriHub's value for the mouse's own either.
        task.set_control(ControlChange::SmartShift { free_spin: false, threshold: 70 }).unwrap();
        assert!(task.reset_controls().unwrap().1.is_empty());
        assert!(has_own_settings(&sim.lock().unwrap(), 20));
        assert!(task.kept_controls().is_empty());
    }

    #[test]
    fn an_old_original_is_not_put_back_over_what_the_mouse_has_of_its_own_now() {
        let (sim, saved) = changed_mouse();
        // Turned off and on: another threshold, set by another program, the Back button with its own action, and the
        // rest as at first.
        let back = |sim: &mut SimMouse, to: u16| sim.controls.iter_mut().find(|c| c.0 == 0x53).unwrap().5 = to;
        own_settings(&mut sim.lock().unwrap(), 30);
        back(&mut sim.lock().unwrap(), 0);
        let saved = open_office(&sim, 3, saved).kept_controls().clone();
        assert_eq!(saved.originals.smartshift.map(|s| s.threshold), Some(30));
        // PeriHub starts again while the mouse stays on, then gives its settings back.
        let mut task = open_office(&sim, 3, saved);
        assert!(task.reset_controls().unwrap().1.is_empty());
        let mut sim = sim.lock().unwrap();
        assert_eq!(sim.controls.iter().find(|c| c.0 == 0x53).unwrap().5, 0);
        back(&mut sim, 0x56);
        assert!(has_own_settings(&sim, 30));
    }

    #[test]
    fn a_keyboard_with_41_controls_is_asked_about_each_once_when_it_connects() {
        let sim = office_sim(&[0x0000, 0x0001, 0x1004, 0x1B04, 0x40A2]);
        sim.lock().unwrap().controls = crate::hidpp::controls::tests::keys(41);
        let saved = ControlsWanted { fn_media_first: Some(true), ..Default::default() };
        let mut task = open_office(&sim, 0, saved);
        assert_eq!(sim.lock().unwrap().fn_state, 1);
        assert_eq!(sim.lock().unwrap().control_reads, 2 * 41);
        let controls = task.live().unwrap().controls.unwrap();
        assert_eq!((controls.controls.len(), controls.read_errors.len()), (41, 0));
    }

    #[test]
    fn the_older_scrolling_switch_gets_its_own_state_back_after_peri_hub_starts_again() {
        let sim = office_sim(&[0x0000, 0x0001, 0x1004, 0x2120]);
        let mut task = open_office(&sim, 3, ControlsWanted::default());
        let (_, saved) = task.set_control(ControlChange::HiresScrolling { on: true }).unwrap();
        drop(task);
        assert!(open_office(&sim, 3, saved).reset_controls().unwrap().1.is_empty());
        assert_eq!(sim.lock().unwrap().hires_scrolling, 0);
    }

    #[test]
    fn settings_saved_without_originals_load_and_take_what_the_mouse_has() {
        let old = r#"{"smartshift":{"free_spin":false,"threshold":50},"high_resolution":null,"wheel_inverted":null,
            "thumb_inverted":true,"remaps":[{"control":83,"to":82}],"actions":[]}"#;
        let saved: ControlsWanted = serde_json::from_str(old).unwrap();
        assert_eq!(saved.originals, controls::Originals::default());
        let sim = office_sim(MX_MASTER_3S);
        own_settings(&mut sim.lock().unwrap(), 20);
        let mut task = open_office(&sim, 3, saved);
        assert_eq!(sim.lock().unwrap().smartshift[1], 50);
        assert!(task.reset_controls().unwrap().1.is_empty());
        assert!(has_own_settings(&sim.lock().unwrap(), 20));
    }

    #[test]
    fn a_keyboard_that_keeps_its_fn_keys_is_set_once_and_gets_its_own_back_later() {
        let sim = office_sim(&[0x0000, 0x0001, 0x1004, 0x1814, 0x40A3]);
        sim.lock().unwrap().fn_hosts = [1, 1, 1];
        let mut task = open_office(&sim, 0, ControlsWanted::default());
        let (_, saved) = task.set_control(ControlChange::FnSwap { media_first: false }).unwrap();
        assert_eq!((saved.fn_media_first, saved.fn_original), (None, Some(true)));
        assert_eq!(sim.lock().unwrap().fn_hosts, [0, 1, 1]);
        drop(task);

        // The user presses the Fn Lock key, then the keyboard sleeps and comes back: PeriHub sends nothing.
        sim.lock().unwrap().fn_hosts[0] = 1;
        sim.lock().unwrap().sent.clear();
        let task = open_office(&sim, 0, saved.clone());
        assert!(sim.lock().unwrap().sent.is_empty());
        drop(task);

        // Connected again with PeriHub's state still in it, also while read-only mode was on: "back to its own" is the
        // state from before PeriHub, not the one it connected with.
        sim.lock().unwrap().fn_hosts[0] = 0;
        let mut task = {
            let _read_only = crate::writes::test::read_only_mode();
            open_office(&sim, 0, saved)
        };
        assert!(task.live().unwrap().restore_available);
        let (_, wanted) = task.set_control(ControlChange::FnSwap { media_first: false }).unwrap();
        assert_eq!(wanted.fn_original, Some(true));
        assert!(task.reset_controls().unwrap().1.is_empty());
        assert_eq!(sim.lock().unwrap().fn_hosts, [1, 1, 1]);
        assert!(task.live().unwrap().saved_controls.is_empty());
    }

    #[test]
    fn a_keyboard_that_may_forget_its_fn_keys_gets_them_again_and_its_own_back() {
        let sim = office_sim(&[0x0000, 0x0001, 0x1004, 0x40A2]);
        let mut task = open_office(&sim, 0, ControlsWanted::default());
        let (_, saved) = task.set_control(ControlChange::FnSwap { media_first: true }).unwrap();
        assert_eq!((saved.fn_media_first, saved.fn_original), (Some(true), Some(false)));
        drop(task);
        sim.lock().unwrap().fn_state = 0;
        drop(open_office(&sim, 0, saved.clone()));
        assert_eq!(sim.lock().unwrap().fn_state, 1, "set again");
        // PeriHub starts again while the keyboard stayed on, with PeriHub's state.
        let mut task = open_office(&sim, 0, saved);
        assert!(task.reset_controls().unwrap().1.is_empty());
        assert_eq!(sim.lock().unwrap().fn_state, 0);
    }

    #[test]
    fn only_the_fn_keys_of_an_office_keyboard_are_changed() {
        // A keyboard that also lists keys to remap and 0x2120.
        let sim = office_sim(&[0x0000, 0x0001, 0x1004, 0x1B04, 0x2120, 0x40A2]);
        let mut task = open_office(&sim, 0, ControlsWanted::default());
        assert!(task.set_control(ControlChange::Remap { control: 0x53, to: 0x56 }).is_err());
        assert!(task.set_control(ControlChange::HiresScrolling { on: true }).is_err());
        assert!(sim.lock().unwrap().sent.is_empty());
        let live = task.live().unwrap();
        assert!(live.controls_changeable && live.fn_keys_only);
        task.set_control(ControlChange::FnSwap { media_first: true }).unwrap();
        assert_eq!(sim.lock().unwrap().fn_state, 1);

        // Never behind a receiver PeriHub only reads, nor with G keys PeriHub gets.
        let read_only = UnsupportedDevice { read_only: true, ..task.device.clone() };
        assert!(!controls_changeable(&read_only));
        let mut g_keys = task.device.clone();
        g_keys.features.push(crate::hidpp::FeatureEntry { id: feature::GKEY, kind: 0, version: 0 });
        assert!(!controls_changeable(&g_keys));
    }

    #[test]
    fn an_office_setting_that_cannot_be_read_does_not_block_the_others_nor_they_it() {
        // 0x2120 does not answer as documented: the thumb wheel is still set again and changed.
        let mouse = office_sim(&[0x0000, 0x0001, 0x1004, 0x2150, 0x2120]);
        mouse.lock().unwrap().no_answer = Some(0x2120);
        let saved = ControlsWanted { thumb_inverted: Some(true), ..Default::default() };
        let mut task = open_office(&mouse, 3, saved);
        assert_eq!(mouse.lock().unwrap().thumb, [0, 1]);
        let live = task.live().unwrap();
        assert!(live.controls_changeable && live.controls.unwrap().office_errors.len() == 1);
        task.set_control(ControlChange::Thumbwheel { inverted: false }).unwrap();

        // An MX Mechanical lists 41 controls, more than PeriHub reads: its Fn keys can still be set.
        let keyboard = office_sim(&[0x0000, 0x0001, 0x1004, 0x1B04, 0x1814, 0x40A3]);
        let control = keyboard.lock().unwrap().controls[0];
        keyboard.lock().unwrap().controls = vec![control; 41];
        let mut task = open_office(&keyboard, 0, ControlsWanted::default());
        assert!(task.live().unwrap().controls_changeable);
        task.set_control(ControlChange::FnSwap { media_first: true }).unwrap();
        assert_eq!(keyboard.lock().unwrap().fn_hosts, [1, 0, 0]);

        // A keyboard whose Fn keys do not answer is only read.
        keyboard.lock().unwrap().no_answer = Some(0x40A3);
        let mut task = open_office(&keyboard, 0, ControlsWanted::default());
        assert!(!task.live().unwrap().controls_changeable);
        assert!(task.set_control(ControlChange::FnSwap { media_first: false }).is_err());
        assert_eq!(keyboard.lock().unwrap().fn_hosts, [1, 0, 0]);
    }

    /// The Alto Keys K98M of issue #583, simulated, with version `version` of its backlight.
    fn open_k98m(sim: &Arc<Mutex<SimMouse>>, version: u8, saved: ControlsWanted) -> LogitechTask {
        let task = open_office(sim, 0, saved.clone());
        let mut device = task.device.clone();
        drop(task);
        device.features.iter_mut().find(|f| f.id == 0x1982).unwrap().version = version;
        let state = sim.clone();
        let fake = FakeDevice::new(move |request| vec![state.lock().unwrap().answer(request).unwrap()]);
        let dev = HidppDevice::behind_receiver(fake, None, 1, true).unwrap();
        LogitechTask::open_with_controls(dev, device, None, saved, LightsMemory::default(), KeysLink::default())
            .unwrap()
    }

    const K98M: &[u16] = &[0x0000, 0x0001, 0x1004, 0x1814, 0x1982, 0x40A3];

    #[test]
    fn the_version_4_backlight_is_set_with_the_keyboards_own_delays_and_put_back() {
        let sim = office_sim(K98M);
        let mut task = open_k98m(&sim, 4, ControlsWanted::default());
        assert!(sim.lock().unwrap().sent.is_empty(), "opening only reads");
        let (_, saved) = task.set_control(ControlChange::Backlight { on: true, level: 6 }).unwrap();
        let sent = sim.lock().unwrap().sent[0][2..].to_vec();
        assert_eq!((sent[0], sent[1] >> 4), (4, 1));
        assert_eq!(sent[2..], [1, 0x25, 0xFF, 6, 3, 0, 6, 0, 0x3C, 0, 6, 0, 0, 0, 0, 0]);
        let live = task.live().unwrap();
        assert_eq!(live.controls.unwrap().backlight.unwrap().level, 6);
        assert!(live.restore_available);
        // Kept only to put it back: nothing is sent at the next connection, also after the keyboard's own keys.
        let own = Some(BacklightSet { on: true, level: 3 });
        assert_eq!((saved.backlight, saved.backlight_original), (None, own));
        drop(task);
        let saved: ControlsWanted = serde_json::from_str(&serde_json::to_string(&saved).unwrap()).unwrap();
        sim.lock().unwrap().sent.clear();
        let mut task = open_k98m(&sim, 4, saved);
        assert!(sim.lock().unwrap().sent.is_empty());
        // Off: the level may read 0.
        let (_, saved) = task.set_control(ControlChange::Backlight { on: false, level: 6 }).unwrap();
        assert_eq!(saved.backlight_original, own);
        assert!(!task.live().unwrap().controls.unwrap().backlight.unwrap().on);
        assert!(task.reset_controls().unwrap().1.is_empty());
        assert_eq!(sim.lock().unwrap().backlight, crate::hidpp::controls::tests::K98M_BACKLIGHT);
        assert!(task.kept_controls().is_empty());
    }

    #[test]
    fn a_backlight_turned_on_gets_its_level_once_it_is_on() {
        // The K98M of issue #583, turned on from off, took level 4 instead of the 7 sent.
        let sim = office_sim(K98M);
        let mut task = open_k98m(&sim, 4, ControlsWanted::default());
        task.set_control(ControlChange::Backlight { on: false, level: 7 }).unwrap();
        sim.lock().unwrap().sent.clear();
        task.set_control(ControlChange::Backlight { on: true, level: 7 }).unwrap();
        let sent: Vec<_> = sim.lock().unwrap().sent.iter().map(|s| s[4..].to_vec()).collect();
        assert_eq!(sent.len(), 2);
        assert_eq!(sent[0], sent[1]);
        assert_eq!(sim.lock().unwrap().backlight[5], 7);
        // While it is on, and at the level it takes by itself, once is enough.
        sim.lock().unwrap().sent.clear();
        task.set_control(ControlChange::Backlight { on: true, level: 2 }).unwrap();
        assert_eq!(sim.lock().unwrap().sent.len(), 1);
        task.set_control(ControlChange::Backlight { on: false, level: 2 }).unwrap();
        sim.lock().unwrap().sent.clear();
        task.set_control(ControlChange::Backlight { on: true, level: 4 }).unwrap();
        assert_eq!(sim.lock().unwrap().sent.len(), 1);
    }

    #[test]
    fn a_backlight_that_refuses_or_changes_something_else_says_so_and_gets_nothing_more() {
        let sim = office_sim(K98M);
        let mut task = open_k98m(&sim, 4, ControlsWanted::default());
        assert!(task.set_control(ControlChange::Backlight { on: true, level: 8 }).is_err());
        assert!(sim.lock().unwrap().sent.is_empty(), "a level it does not have");
        sim.lock().unwrap().backlight_refuses = true;
        assert!(task.set_control(ControlChange::Backlight { on: true, level: 5 }).is_err());
        assert_eq!(sim.lock().unwrap().sent.len(), 1);
        assert_eq!(sim.lock().unwrap().backlight, crate::hidpp::controls::tests::K98M_BACKLIGHT);
        sim.lock().unwrap().backlight_refuses = false;
        sim.lock().unwrap().backlight_one_delay = true;
        let error = task.set_control(ControlChange::Backlight { on: true, level: 5 }).unwrap_err().to_string();
        assert!(error.contains("read-back differs"), "{error}");
        assert!(task.live().unwrap().restore_available);
    }

    #[test]
    fn a_backlight_of_another_version_or_answer_is_never_changed() {
        let refused = |sim: &Arc<Mutex<SimMouse>>, version: u8| {
            let mut task = open_k98m(sim, version, ControlsWanted::default());
            assert_eq!(task.live().unwrap().controls.unwrap().backlight, None);
            assert!(task.set_control(ControlChange::Backlight { on: false, level: 0 }).is_err());
            // Its Fn keys can still be set.
            assert!(task.live().unwrap().controls_changeable);
            assert!(sim.lock().unwrap().sent.is_empty());
        };
        for version in [0, 3, 5] {
            refused(&office_sim(K98M), version);
        }
        // Another enabled byte, a mode, a mode offered, a level past the last one.
        for (at, value) in [(0, 2), (1, 0x2D), (2, 0x4D), (5, 8)] {
            let sim = office_sim(K98M);
            sim.lock().unwrap().backlight[at] = value;
            refused(&sim, 4);
        }
        let sim = office_sim(K98M);
        let mut task = open_k98m(&sim, 4, ControlsWanted::default());
        let _read_only = crate::writes::test::read_only_mode();
        assert!(task.set_control(ControlChange::Backlight { on: false, level: 0 }).is_err());
        assert!(sim.lock().unwrap().sent.is_empty());
    }

    /// The app in focus for [`a_button_for_one_app_is_taken_only_while_it_is_in_focus`].
    static FOCUS: Mutex<Option<String>> = Mutex::new(None);

    #[test]
    fn a_button_for_one_app_is_taken_only_while_it_is_in_focus() {
        let (mut task, sim, pending, pressed) = open_mx_with_events();
        task.focused = || FOCUS.lock().unwrap().clone();
        let focus = |app: &str| *FOCUS.lock().unwrap() = Some(app.to_string());
        focus("firefox");
        let rules = vec![ButtonRule {
            control: 0x53,
            app: Some("code".into()),
            gesture: None,
            action: ButtonAction::Keys { modifiers: 1, key: 6 },
        }];
        task.set_actions(rules).unwrap();
        // Elsewhere back keeps its own action: not taken.
        assert!(task.live().unwrap().taken_buttons.is_empty());
        assert_eq!(sim.lock().unwrap().controls[3].6, 0);
        assert!(task.tick().unwrap() <= FOCUS_CHECK_EVERY, "the focus is looked at often");
        focus("code");
        task.tick().unwrap();
        assert_eq!(task.live().unwrap().taken_buttons, [0x53]);
        assert_eq!(sim.lock().unwrap().controls[3].6, 0x01);
        // Held while the focus moves: kept until it is released, then given back.
        pending.lock().unwrap().push_back(button_event(0, &[0, 0x53]));
        task.tick().unwrap();
        focus("firefox");
        task.tick().unwrap();
        assert_eq!(task.live().unwrap().taken_buttons, [0x53]);
        pending.lock().unwrap().push_back(button_event(0, &[]));
        task.tick().unwrap();
        task.tick().unwrap();
        assert!(task.live().unwrap().taken_buttons.is_empty());
        assert_eq!(sim.lock().unwrap().controls[3].6, 0);
        assert_eq!(*pressed.lock().unwrap(), ["keys 01 06 true", "keys 01 06 false"]);
    }

    #[test]
    fn buttons_left_taken_by_a_crash_are_given_back_at_the_next_start() {
        let (mut task, sim, _, _) = open_mx_with_events();
        let nothing = ButtonRule { control: 0x53, app: None, gesture: None, action: ButtonAction::Nothing };
        let (_, saved) = task.set_actions(vec![nothing]).unwrap();
        // A crash: nothing is given back, the mouse still sends back to nobody.
        std::mem::forget(task);
        assert_eq!(sim.lock().unwrap().controls[3].6, 0x01);
        // Started again with the action still there: back is PeriHub's again, not "taken by another program".
        let (mut task, _, _) = open_mx_on(&sim, saved);
        assert_eq!(task.live().unwrap().taken_buttons, [0x53]);
        assert!(task.live().unwrap().controls_error.is_none());
        std::mem::forget(task);
        // Started again without it: given back at once.
        sim.lock().unwrap().sent.clear();
        let (mut task, _, _) = open_mx_on(&sim, ControlsWanted::default());
        assert!(task.live().unwrap().taken_buttons.is_empty());
        assert_eq!(sim.lock().unwrap().controls[3].6, 0);
        assert!(!taken_file(&task.device.settings_key()).exists());
        // Not a button of another program: one PeriHub did not write down is left alone.
        drop(task);
        sim.lock().unwrap().controls[4].6 = 0x01;
        let (mut task, _, _) = open_mx_on(&sim, ControlsWanted::default());
        assert!(task.live().unwrap().taken_buttons.is_empty());
        assert_eq!(sim.lock().unwrap().controls[4].6, 0x01);
    }

    #[test]
    fn buttons_peri_hub_takes_do_their_actions_and_are_given_back() {
        use crate::hidpp::buttons::Gesture;
        let (mut task, sim, pending, pressed) = open_mx_with_events();
        let rule = |control, app: Option<&str>, gesture, action| ButtonRule {
            control,
            app: app.map(str::to_string),
            gesture,
            action,
        };
        let rules = vec![
            rule(0x53, None, None, ButtonAction::Keys { modifiers: 0x01, key: 0x06 }),
            rule(0x53, Some("firefox"), None, ButtonAction::Mouse { buttons: 0x08 }),
            rule(0xC3, None, Some(Gesture::Up), ButtonAction::Media { usage: 0xCD }),
            rule(0x56, None, None, ButtonAction::DpiCycle { values: vec![800, 1600] }),
        ];
        let (_, wanted) = task.set_actions(rules.clone()).unwrap();
        assert_eq!(wanted.actions, rules);
        {
            let m = sim.lock().unwrap();
            let reporting: Vec<u8> = [3, 4, 5].iter().map(|&i| m.controls[i].6).collect();
            assert_eq!(
                reporting,
                [0x01, 0x01, 0x11],
                "back and forward diverted, the gesture button with its movement"
            );
        }
        let live = task.live().unwrap();
        assert_eq!(live.taken_buttons, [0x53, 0x56, 0xC3]);
        assert_eq!(live.saved_controls.actions, rules);

        // In Firefox: back pressed and released, the gesture button moved up 256 counts, forward pressed.
        pending.lock().unwrap().extend([
            button_event(0, &[0, 0x53]),
            button_event(0, &[]),
            button_event(0, &[0, 0xC3]),
            button_event(1, &[0, 4, 0xFF, 0x00]),
            button_event(0, &[]),
            button_event(0, &[0, 0x56]),
            button_event(0, &[]),
        ]);
        task.tick().unwrap();
        assert_eq!(
            *pressed.lock().unwrap(),
            ["buttons 08 true", "buttons 08 false", "consumer 00cd true", "consumer 00cd false"]
        );
        // Forward set the first DPI of its cycle (1000 is not in it): 0x2201 (index 13) function 3, 800.
        let last = sim.lock().unwrap().sent.last().unwrap().clone();
        assert_eq!(last[2..7], [13, 0x3B, 0, 0x03, 0x20]);

        // Gone with PeriHub: every button is given back.
        drop(task);
        let m = sim.lock().unwrap();
        assert!(m.controls.iter().all(|c| c.0 == 0xC3 || c.6 == 0), "given back");
        let back: Vec<u8> = m.sent.iter().rev().take(3).map(|r| r[6]).collect();
        assert_eq!(back, [0x22, 0x02, 0x02]);
    }

    #[test]
    fn the_thumb_wheel_scrolls_sideways_through_peri_hub_and_is_given_back() {
        let (mut task, sim, pending, pressed) = open_mx_with_events();
        assert!(task.live().unwrap().software_buttons.contains(&buttons::THUMB_WHEEL));
        let rules = vec![ButtonRule {
            control: buttons::THUMB_WHEEL,
            app: None,
            gesture: None,
            action: ButtonAction::HorizontalScroll { step: 2 },
        }];
        task.set_actions(rules).unwrap();
        assert_eq!(sim.lock().unwrap().thumb, [1, 0], "diverted");
        assert_eq!(task.live().unwrap().taken_buttons, [buttons::THUMB_WHEEL]);
        // 0x2150 is at index 16 on that mouse: it starts turning (+3), then turns back (-4).
        let thumb = |rotation: i16, status: u8| {
            let mut report = vec![0u8; 20];
            report[..4].copy_from_slice(&[0x11, 1, 16, 0]);
            report[4..6].copy_from_slice(&rotation.to_be_bytes());
            report[8] = status;
            report
        };
        pending.lock().unwrap().extend([thumb(3, 1), thumb(-4, 2)]);
        task.tick().unwrap();
        assert_eq!(*pressed.lock().unwrap(), ["hwheel 1", "hwheel -1"]);
        drop(task);
        assert_eq!(sim.lock().unwrap().thumb, [0, 0], "given back when PeriHub goes");
    }

    #[test]
    fn a_thumb_wheel_another_program_diverted_is_not_taken() {
        let (mut task, sim, _, _) = open_mx_with_events();
        sim.lock().unwrap().thumb = [1, 0];
        let rules = vec![ButtonRule {
            control: buttons::THUMB_WHEEL,
            app: None,
            gesture: None,
            action: ButtonAction::Zoom { step: 5 },
        }];
        assert!(task.set_actions(rules).is_err());
        assert!(task.live().unwrap().taken_buttons.is_empty());
        drop(task);
        assert_eq!(sim.lock().unwrap().thumb, [1, 0], "left to the other program");
    }

    #[test]
    fn buttons_wait_while_another_logitech_program_runs_and_go_with_their_actions() {
        let (mut task, sim, _, _) = open_mx_with_events();
        task.programs = || vec!["Logi Options+"];
        let rules =
            vec![ButtonRule { control: 0x53, app: None, gesture: None, action: ButtonAction::Media { usage: 0xE9 } }];
        task.set_actions(rules.clone()).unwrap();
        let live = task.live().unwrap();
        assert!(live.taken_buttons.is_empty());
        assert_eq!(live.buttons_waiting.as_deref(), Some("Logi Options+ is running"));
        assert!(sim.lock().unwrap().sent.is_empty(), "nothing taken");
        task.programs = Vec::new;
        assert!(task.take_buttons().unwrap().is_empty());
        assert_eq!(task.live().unwrap().taken_buttons, [0x53]);
        // Back to the device's own: given back, and no action kept.
        let (_, failed) = task.reset_controls().unwrap();
        assert!(failed.is_empty(), "{failed:?}");
        assert!(task.live().unwrap().taken_buttons.is_empty());
        assert_eq!(sim.lock().unwrap().controls[3].6, 0);
        assert!(task.live().unwrap().saved_controls.actions.is_empty());
    }

    #[test]
    fn foreign_diversion_rolls_back_other_buttons_in_the_same_request() {
        let (mut task, sim, _, _) = open_mx_with_events();
        // Another program took the gesture button after discovery. Check the live flags before writing.
        sim.lock().unwrap().controls[5].6 = 0x11;
        let rules =
            [0x53, 0xc3].map(|control| ButtonRule { control, app: None, gesture: None, action: ButtonAction::Nothing });
        assert!(task.set_actions(rules.to_vec()).is_err());
        assert!(task.taken.is_empty() && task.wanted_controls.actions.is_empty());
        let mouse = sim.lock().unwrap();
        assert_eq!((mouse.controls[3].6, mouse.controls[5].6), (0, 0x11));
        assert!(mouse.sent.iter().all(|r| r[5] == 0x53));
    }

    #[test]
    fn unverified_writes_and_restores_keep_the_backup_for_retry() {
        let (mut task, sim, _, _) = open_mx_with_events();
        let change = ControlChange::Thumbwheel { inverted: true };
        sim.lock().unwrap().ignore_thumb_write = true;
        assert!(task.set_control(change).is_err());
        let live = task.live().unwrap();
        assert!(live.saved_controls.thumb_inverted.is_none());
        assert!(live.restore_available && live.controls_error.unwrap().contains("read-back"));
        sim.lock().unwrap().ignore_thumb_write = false;
        task.set_control(change).unwrap();
        sim.lock().unwrap().ignore_thumb_write = true;
        assert!(!task.reset_controls().unwrap().1.is_empty());
        assert_eq!(task.live().unwrap().saved_controls.thumb_inverted, Some(true));
        sim.lock().unwrap().ignore_thumb_write = false;
        assert!(task.reset_controls().unwrap().1.is_empty());
        assert_eq!(sim.lock().unwrap().thumb, [0, 0]);
        assert!(!task.live().unwrap().restore_available);
    }

    #[test]
    fn read_only_releases_held_keys_and_never_takes_a_button() {
        let (mut task, sim, pending, pressed) = open_mx_with_events();
        let rules = vec![ButtonRule {
            control: 0x53,
            app: None,
            gesture: None,
            action: ButtonAction::Keys { modifiers: 1, key: 6 },
        }];
        task.set_actions(rules.clone()).unwrap();
        pending.lock().unwrap().push_back(button_event(0, &[0, 0x53]));
        task.tick().unwrap();
        task.give_back_for_read_only().unwrap();
        let writes = sim.lock().unwrap().sent.len();
        let _read_only = crate::writes::test::read_only_mode();
        assert!(task.set_actions(rules).is_err());
        task.last_buttons_check = Instant::now() - HOST_CHECK_EVERY;
        task.tick().unwrap();
        assert_eq!(*pressed.lock().unwrap(), ["keys 01 06 true", "keys 01 06 false"]);
        assert!(task.taken.is_empty());
        assert_eq!(writes, sim.lock().unwrap().sent.len());
    }

    #[test]
    fn software_actions_require_the_mouse_and_an_available_injector() {
        let (mut task, sim, _, _) = open_mx_with_events();
        task.open_injector = Box::new(|| Err(Error::Invalid("simulated input unavailable".into())));
        let rules =
            vec![ButtonRule { control: 0x53, app: None, gesture: None, action: ButtonAction::Media { usage: 0xcd } }];
        assert!(task.set_actions(rules.clone()).unwrap_err().to_string().contains("input unavailable"));
        task.device.name = Some("MX Keys Wireless Keyboard".into());
        task.device.kind = Some(0);
        assert!(!controls_changeable(&task.device));
        assert!(task.set_actions(rules).is_err());
        assert!(sim.lock().unwrap().sent.is_empty());
    }

    #[test]
    fn buttons_the_device_cannot_give_are_refused() {
        use crate::hidpp::buttons::Gesture;
        let (mut task, sim, _, _) = open_mx_with_events();
        let action = ButtonAction::Keys { modifiers: 0, key: 0x04 };
        let rule = |control, gesture| ButtonRule { control, app: None, gesture, action: action.clone() };
        // The left button, a control it does not have, back as a gesture button, a DPI it does not accept.
        assert!(task.set_actions(vec![rule(0x50, None)]).is_err());
        assert!(task.set_actions(vec![rule(0x1234, None)]).is_err());
        assert!(task.set_actions(vec![rule(0x53, Some(Gesture::Up))]).is_err());
        let dpi = ButtonRule { control: 0x53, app: None, gesture: None, action: ButtonAction::DpiShift { dpi: 123 } };
        assert!(task.set_actions(vec![dpi]).is_err());
        assert!(sim.lock().unwrap().sent.is_empty());
    }

    #[test]
    fn the_wheels_and_buttons_of_a_device_peri_hub_only_reads_are_never_changed() {
        let mut device = mx_master_3s_from_its_report();
        device.read_only = true;
        let saved = ControlsWanted { thumb_inverted: Some(true), ..Default::default() };
        let (task, sim) = open_mx(device, saved);
        let mut task = task.unwrap();
        assert!(task.set_control(ControlChange::Thumbwheel { inverted: true }).is_err());
        assert!(task.reset_controls().is_err());
        assert!(sim.lock().unwrap().sent.is_empty());
        let live = task.live().unwrap();
        assert!(!live.controls_changeable && live.controls.is_some(), "read, not changed");
    }

    #[test]
    fn the_buttons_of_a_device_with_onboard_profiles_are_left_to_its_profiles() {
        let mut device = mx_master_3s_from_its_report();
        device.onboard = Some(crate::hidpp::OnboardInfo {
            memory_model: 1,
            profile_format: 2,
            macro_format: 1,
            profile_count: 5,
            rom_profile_count: 3,
            button_count: 11,
            sector_count: 16,
            sector_size: 256,
            has_gshift: false,
            has_dpi_shift: false,
        });
        assert!(!controls_changeable(&device));
    }

    #[test]
    fn the_saved_dpi_of_a_device_is_never_set_on_another_one_in_its_slot() {
        let (task, mouse) = open_with(Some(1600), true, None, [0xAA, 0xBB, 0xCC, 0xDD]);
        assert!(matches!(task, Err(Error::OtherDevice)));
        assert!(mouse.lock().unwrap().set.is_empty());
    }

    #[test]
    fn the_dpi_of_a_device_with_onboard_profiles_is_left_to_its_profiles() {
        let onboard = crate::hidpp::OnboardInfo {
            memory_model: 1,
            profile_format: 5,
            macro_format: 1,
            profile_count: 5,
            rom_profile_count: 5,
            button_count: 13,
            sector_count: 16,
            sector_size: 255,
            has_gshift: false,
            has_dpi_shift: true,
        };
        let (task, mouse) = open_with(Some(1600), true, Some(onboard), UNIT);
        let mut task = task.unwrap();
        assert!(task.set_dpi(1600).is_err());
        assert!(task.dev.set_sensor_dpi(0, 1600).is_err(), "read-only at the HID++ layer");
        assert!(mouse.lock().unwrap().set.is_empty());
        assert_eq!(task.live().unwrap().dpi, Some(1000), "still read");
    }

    #[test]
    fn the_saved_dpi_is_set_again_when_the_device_connects() {
        let (task, mouse) = open(Some(1600), true);
        let mut task = task.unwrap();
        assert_eq!(mouse.lock().unwrap().set, [1600]);
        let live = task.live().unwrap();
        assert_eq!((live.dpi, live.saved_dpi), (Some(1600), Some(1600)));
        assert_eq!(live.battery.unwrap().percent, 80);
    }

    #[test]
    fn a_dpi_change_is_kept_and_a_reset_goes_back_to_the_default() {
        let (task, mouse) = open(None, true);
        let mut task = task.unwrap();
        assert!(mouse.lock().unwrap().set.is_empty(), "nothing to set again");
        assert_eq!(task.set_dpi(2400).unwrap(), "unit-12345678");
        assert!(task.set_dpi(2410).is_err(), "not a multiple of the step");
        assert_eq!(task.live().unwrap().saved_dpi, Some(2400));
        task.reset_dpi().unwrap();
        assert_eq!(mouse.lock().unwrap().set, [2400, 1000]);
        assert_eq!(task.live().unwrap().saved_dpi, None);
    }

    #[test]
    fn a_device_without_adjustable_dpi_is_only_read() {
        let (task, mouse) = open(Some(1600), false);
        let mut task = task.unwrap();
        assert!(task.set_dpi(1600).is_err());
        assert!(task.dev.set_sensor_dpi(0, 1600).is_err(), "read-only at the HID++ layer");
        assert!(mouse.lock().unwrap().set.is_empty());
        assert_eq!(task.live().unwrap().dpi, None);
    }

    #[test]
    fn a_device_that_falls_asleep_ends_its_thread() {
        let (task, mouse) = open(None, true);
        let mut task = task.unwrap();
        task.last_check = Instant::now() - CHECK_EVERY;
        mouse.lock().unwrap().asleep = true;
        assert!(matches!(task.tick(), Err(Error::Unreachable)));
    }

    mod keyboard {
        use super::*;
        use crate::hidpp::FeatureEntry;
        use crate::hidpp::host::tests::{Pending, RED, calls, g915x, idle_event, keyboard_read_only, look, zone};
        use crate::hidpp::host::{Power, effect};
        use crate::hidpp::is_read_call;

        fn device() -> UnsupportedDevice {
            let ids = [
                feature::BRIGHTNESS_CONTROL,
                feature::RGB_EFFECTS,
                feature::PER_KEY_LIGHTING_V2,
                feature::PROFILE_MANAGEMENT,
            ];
            UnsupportedDevice {
                slot: 1,
                name: Some("G915 X LS".into()),
                kind: Some(0),
                protocol: "4.2".into(),
                wireless_id: None,
                unit_id: None,
                device_info: None,
                firmware: Vec::new(),
                features: ids.iter().map(|&id| FeatureEntry { id, kind: 0, version: 0 }).collect(),
                dpi: None,
                dpi_extended: None,
                report_rates_ms: Vec::new(),
                report_rates_hz: Vec::new(),
                onboard: None,
                lighting: Some(g915x()),
                led_zones: Vec::new(),
                pointer: None,
                scrolling: None,
                battery: None,
                battery_reply: None,
                read_only: false,
                layout: None,
                easy_switch: None,
                backlight: None,
                transcript: String::new(),
                read_errors: Vec::new(),
            }
        }

        type Kb = std::sync::Arc<std::sync::Mutex<crate::hidpp::host::tests::Keyboard>>;

        fn open(look: Option<Look>) -> (LogitechTask, Kb) {
            let (task, state, _) = open_with(look, LightsMemory::default());
            (task, state)
        }

        fn open_with(look: Option<Look>, lights: LightsMemory) -> (LogitechTask, Kb, Pending) {
            let (dev, state, pending) = keyboard_read_only();
            let mut task = LogitechTask::open(dev, device(), None, lights, KeysLink::default()).unwrap();
            task.programs = Vec::new;
            if let Some(look) = look {
                task.drive_lights(look).unwrap();
            }
            (task, state, pending)
        }

        /// A G915 X LS whose startup effect is off and whose timers are 60 s and 270 s, as the simulated keyboard keeps them.
        fn open_with_light_memory() -> (LogitechTask, Kb) {
            use crate::hidpp::lighting::PowerEffect;
            let (dev, state, _) = keyboard_read_only();
            {
                let mut k = state.lock().unwrap();
                k.effects.insert(0x0001, vec![2, 0xFF, 0x00, 0x81, 0x80, 0xAA, 0xFF]);
                k.timers = [0, 0, 0, 60, 1, 0x0E];
            }
            let mut device = device();
            let effects = device.lighting.as_mut().unwrap().effects.as_mut().unwrap();
            effects.startup = Some(PowerEffect { enabled: false, colors: ["#ff0081".into(), "#80aaff".into()] });
            let mut task = LogitechTask::open(dev, device, None, LightsMemory::default(), KeysLink::default()).unwrap();
            task.programs = Vec::new;
            (task, state)
        }

        fn pink_startup_after_ten_minutes() -> LightMemory {
            use crate::hidpp::lighting::PowerEffect;
            LightMemory {
                startup: Some(PowerEffect { enabled: true, colors: ["#ff0081".into(), "#80aaff".into()] }),
                idle_s: Some(600),
                ..LightMemory::default()
            }
        }

        #[test]
        fn what_a_keyboard_keeps_of_its_lighting_is_saved_and_kept() {
            let (mut task, state) = open_with_light_memory();
            let live = task.live().unwrap().light_memory.unwrap();
            assert!(!live.pending_undo && live.current.startup.as_ref().is_some_and(|s| !s.enabled));
            let live = task.save_light_memory(pink_startup_after_ten_minutes()).unwrap();
            assert!(live.pending_undo);
            assert_eq!((live.current.idle_s, live.current.startup.map(|s| s.enabled)), (Some(600), Some(true)));
            assert_eq!(state.lock().unwrap().timers, [0, 0, 0x02, 0x58, 0x01, 0x0E]);
            // Kept: nothing is put back when the time is up.
            assert!(task.keep_light_memory());
            assert!(!task.live().unwrap().light_memory.unwrap().pending_undo);
            calls(&state);
            task.tick().unwrap();
            assert!(calls(&state).iter().all(|c| is_read_call(c.0, c.1, &c.2)));
            assert_eq!(state.lock().unwrap().timers, [0, 0, 0x02, 0x58, 0x01, 0x0E]);
            // The keyboard's lights are still its own: saving takes nothing over.
            assert!(task.live().unwrap().host.is_none());
        }

        #[test]
        fn a_save_that_is_not_kept_is_put_back_when_the_time_is_up_or_on_request() {
            let (mut task, state) = open_with_light_memory();
            task.save_light_memory(pink_startup_after_ten_minutes()).unwrap();
            // Two saves in a row go back to what the keyboard had before the first one.
            task.save_light_memory(LightMemory { idle_s: Some(30), ..LightMemory::default() }).unwrap();
            task.tick().unwrap();
            assert_eq!(state.lock().unwrap().timers, [0, 0, 0, 30, 0x01, 0x0E], "not yet");
            task.light_undo.as_mut().unwrap().1 = Instant::now();
            task.tick().unwrap();
            assert_eq!(state.lock().unwrap().timers, [0, 0, 0, 60, 0x01, 0x0E]);
            assert_eq!(state.lock().unwrap().effects[&0x0001][0], 2, "the startup effect is off again");
            let live = task.live().unwrap().light_memory.unwrap();
            assert!(!live.pending_undo);
            assert_eq!((live.current.idle_s, live.current.startup.map(|s| s.enabled)), (Some(60), Some(false)));
            // On request, the same.
            task.save_light_memory(pink_startup_after_ten_minutes()).unwrap();
            task.undo_light_memory().unwrap();
            assert_eq!(state.lock().unwrap().timers, [0, 0, 0, 60, 0x01, 0x0E]);
            assert!(task.undo_light_memory().is_err(), "nothing left to undo");
            assert!(!task.keep_light_memory(), "too late to keep it");
        }

        #[test]
        fn saving_and_undoing_timers_in_host_mode_updates_the_off_timer() {
            use crate::hidpp::host::tests::idle_event;
            let (dev, state, pending) = keyboard_read_only();
            state.lock().unwrap().timers = [0, 0, 0xFF, 0xFF, 0xFF, 0xFF];
            let mut device = device();
            let effects = device.lighting.as_mut().unwrap().effects.as_mut().unwrap();
            effects.idle_s = Some(0xFFFF);
            effects.sleep_s = Some(0xFFFF);
            let mut task = LogitechTask::open(dev, device, None, LightsMemory::default(), KeysLink::default()).unwrap();
            task.programs = Vec::new;
            task.drive_lights(look()).unwrap();

            // Dimmed while sleep_s is still 0xFFFF (never): stays dimmed.
            pending.lock().unwrap().push_back(idle_event(false));
            task.tick().unwrap();
            task.host.as_mut().unwrap().idle_for(Duration::from_secs(600));
            calls(&state);
            task.tick().unwrap();
            assert!(!calls(&state).contains(&(feature::RGB_EFFECTS, 8, vec![1, 3])));
            assert_eq!(task.host.as_ref().unwrap().status().power, host::Power::Dimmed);

            // Save a 30 s off timer, then undo it: the off timer returns to "never" and stays dimmed.
            task.save_light_memory(LightMemory { idle_s: Some(60), sleep_s: Some(30), ..LightMemory::default() })
                .unwrap();
            task.undo_light_memory().unwrap();
            task.host.as_mut().unwrap().idle_for(Duration::from_secs(600));
            calls(&state);
            task.tick().unwrap();
            assert!(!calls(&state).contains(&(feature::RGB_EFFECTS, 8, vec![1, 3])));
            assert_eq!(task.host.as_ref().unwrap().status().power, host::Power::Dimmed);

            // Save a 30 s off timer again: the active host turns the lights off without restarting host mode.
            task.save_light_memory(LightMemory { idle_s: Some(60), sleep_s: Some(30), ..LightMemory::default() })
                .unwrap();
            task.host.as_mut().unwrap().idle_for(Duration::from_secs(30));
            calls(&state);
            task.tick().unwrap();
            assert!(calls(&state).contains(&(feature::RGB_EFFECTS, 8, vec![1, 3])));
            assert_eq!(task.host.as_ref().unwrap().status().power, host::Power::Off);
        }

        /// Read-only mode goes on while the 15 seconds of a save to the keyboard's lighting memory run out: nothing can
        /// be put back then, and the put-back is kept (it is in memory only: given up, the save would stay in the
        /// keyboard for good) until the mode is off, without the thread spinning on a time that is already up.
        #[test]
        fn a_save_whose_time_is_up_in_read_only_mode_is_put_back_when_the_mode_is_off() {
            let (mut task, state) = open_with_light_memory();
            task.save_light_memory(pink_startup_after_ten_minutes()).unwrap();
            assert_eq!(state.lock().unwrap().timers, [0, 0, 0x02, 0x58, 0x01, 0x0E]);
            task.light_undo.as_mut().unwrap().1 = Instant::now();
            calls(&state);
            {
                let _read_only = crate::writes::test::read_only_mode();
                let wait = task.tick().unwrap();
                assert!(wait > Duration::ZERO, "the thread would spin on a put-back that cannot be sent");
                assert!(matches!(task.undo_light_memory(), Err(Error::ReadOnly)));
                assert!(task.light_undo.is_some(), "the put-back was given up");
                assert!(calls(&state).iter().all(|c| is_read_call(c.0, c.1, &c.2)), "something was sent");
            }
            task.tick().unwrap();
            assert_eq!(state.lock().unwrap().timers, [0, 0, 0, 60, 0x01, 0x0E], "the save stayed in the keyboard");
            assert!(task.light_undo.is_none());
        }

        #[test]
        fn saving_is_refused_while_another_program_runs_or_read_only_mode_is_on() {
            let (mut task, state) = open_with_light_memory();
            calls(&state);
            task.programs = || vec!["Logitech G HUB"];
            assert!(task.save_light_memory(pink_startup_after_ten_minutes()).is_err());
            task.programs = Vec::new;
            {
                let _read_only = crate::writes::test::read_only_mode();
                assert!(matches!(task.save_light_memory(pink_startup_after_ten_minutes()), Err(Error::ReadOnly)));
            }
            assert!(calls(&state).iter().all(|c| is_read_call(c.0, c.1, &c.2)), "nothing but reads");
            assert!(task.light_undo.is_none());
            // A keyboard that keeps nothing: the save is an error and nothing waits to be undone.
            state.lock().unwrap().forgets = true;
            assert!(task.save_light_memory(pink_startup_after_ten_minutes()).is_err());
            assert!(task.light_undo.is_none());
            assert_eq!(task.live().unwrap().light_memory.unwrap().current.idle_s, Some(60));
        }

        #[test]
        fn a_keyboard_that_cannot_be_driven_has_no_lighting_memory_to_save() {
            let (dev, _, _) = keyboard_read_only();
            let device = UnsupportedDevice { read_only: true, ..device() };
            let mut task = LogitechTask::open(dev, device, None, LightsMemory::default(), KeysLink::default()).unwrap();
            assert!(task.live().unwrap().light_memory.is_none());
            assert!(task.save_light_memory(pink_startup_after_ten_minutes()).is_err());
        }

        #[test]
        fn a_keyboard_that_went_away_in_host_mode_is_taken_again_when_it_answers() {
            let lights = LightsMemory::default();
            let (mut task, state, _) = open_with(Some(look()), lights.clone());
            // Out of reach for a moment: the thread ends without giving the lights back.
            state.lock().unwrap().asleep = true;
            task.last_host_check = Instant::now() - HOST_CHECK_EVERY;
            assert!(matches!(task.tick(), Err(Error::Unreachable)));
            drop(task);
            let k = state.lock().unwrap();
            assert!(k.host_mode && k.control == 3, "not given back");
            assert!(!k.calls.iter().any(|c| c.0 == feature::PROFILE_MANAGEMENT && c.2 == [3]));
            drop(k);
            // Back, still in host mode (mode 3): the manager opens it with the look it drove.
            let (dev, state, _) = keyboard_read_only();
            {
                let mut k = state.lock().unwrap();
                k.control = 3;
                k.host_mode = true;
            }
            let memory = LightsMemory { saved: Some(look()), ..lights };
            let mut again = LogitechTask::open(dev, device(), None, memory, KeysLink::default()).unwrap();
            again.programs = Vec::new;
            let live = again.live().unwrap();
            assert!(live.host.is_some(), "taken again");
            let log = live.host_log.unwrap();
            assert_eq!((log.taken, log.on_connect, log.given_back), (2, 1, 0));
            assert_eq!(live.saved_look, Some(look()));
            // Asked by the user, mode 3 is still refused.
            again.give_back_lights().unwrap();
            state.lock().unwrap().control = 3;
            assert!(matches!(again.drive_lights(look()), Err(Error::Invalid(_))));
        }

        /// The G915 of issue #157: onboard profiles in place of 0x8101, and G, M and MR keys.
        fn g915_device() -> UnsupportedDevice {
            let ids = &crate::hidpp::host::tests::G915_WITH_KEYS[1..];
            UnsupportedDevice {
                name: Some("G915 WIRELESS RGB MECHANICAL GAMING KEYBOARD".into()),
                features: ids.iter().map(|&id| FeatureEntry { id, kind: 0, version: 0 }).collect(),
                lighting: Some(crate::hidpp::host::tests::g915()),
                ..device()
            }
        }

        /// The G815 of issue #212 on its cable: the G915's lights and keys at the feature indexes of g810-led.
        fn g815_device() -> UnsupportedDevice {
            let ids = &crate::hidpp::host::tests::G815_FEATURES[1..];
            UnsupportedDevice {
                slot: crate::hidpp::models::WIRED_INDEX,
                name: Some("G815".into()),
                features: ids.iter().map(|&id| FeatureEntry { id, kind: 0, version: 0 }).collect(),
                lighting: Some(crate::hidpp::host::tests::g815()),
                ..device()
            }
        }

        #[test]
        fn a_g815_on_its_cable_drives_its_lights_and_runs_macros_with_its_g_keys() {
            let device = g815_device();
            assert!(lights_drivable(&device) && gkeys_usable(&device));
            // As the manager opens it when the model is marked `drive`; a read-only one is never driven.
            assert!(!lights_drivable(&UnsupportedDevice { read_only: true, ..g815_device() }));
            assert!(!gkeys_usable(&UnsupportedDevice { read_only: true, ..g815_device() }));
            let (dev, state, pending) =
                crate::hidpp::host::tests::keyboard_on_cable(crate::hidpp::host::tests::G815_FEATURES);
            let keys = KeysLink::default();
            let ran = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
            let log = ran.clone();
            *keys.handler.lock().unwrap() = Some(std::sync::Arc::new(move |key| log.lock().unwrap().push(key)));
            let mut task = LogitechTask::open(dev, device, None, LightsMemory::default(), keys.clone()).unwrap();
            task.programs = Vec::new;
            let live = task.live().unwrap().gkeys.unwrap();
            assert_eq!((live.info.g_keys, live.info.m_keys, live.info.mr, live.active), (5, 3, true, false));
            calls(&state);
            let look = Look { zones: vec![zone(1, effect::FIXED, Some(RED))], keys: Vec::new() };
            task.drive_lights(look).unwrap();
            assert!(calls(&state).contains(&(feature::ONBOARD_PROFILES, 1, vec![2])));
            task.give_back_lights().unwrap();
            assert!(calls(&state).contains(&(feature::ONBOARD_PROFILES, 1, vec![1])));
            // G1 runs the macro of F19 (0x6E); the notice comes from index 0xFF at the feature index 0x0a.
            let settings = GKeySettings { enabled: true, banks: vec![vec![0x6E]], mr: 0 };
            task.set_gkeys(settings).unwrap();
            task.tick().unwrap();
            assert!(task.live().unwrap().gkeys.unwrap().active);
            assert!(calls(&state).contains(&(feature::GKEY, 2, vec![1])));
            for bitmap in [0x01, 0x00] {
                let mut report = vec![0u8; 20];
                report[..5].copy_from_slice(&[0x11, 0xFF, 0x0a, 0x00, bitmap]);
                pending.lock().unwrap().push_back(report);
            }
            task.tick().unwrap();
            assert_eq!(*ran.lock().unwrap(), vec![0x6E]);
        }

        /// The G515 LS TKL of issue #504, read by its features: what the report says it answered over Bluetooth.
        fn g515_over_bluetooth() -> UnsupportedDevice {
            use crate::hidpp::lighting::PowerEffect;
            let ids = &crate::hidpp::host::tests::G515_BLUETOOTH_FEATURES[1..];
            let mut lighting = g915x();
            // 8081 0 (00 00), (00 01) and (00 02): a bit for each key.
            let bits = [
                [0x00, 0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x00, 0x00, 0xFE, 0xFF],
                [0x00, 0x01, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
                [0x00, 0x02, 0x00, 0x00, 0x00, 0x40, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
            ];
            lighting.keys = crate::hidpp::lighting::keys_from_pages(&bits);
            let effects = lighting.effects.as_mut().unwrap();
            effects.zones.truncate(1);
            effects.startup = Some(PowerEffect { enabled: true, colors: ["#0bc7fd".into(), "#80aaff".into()] });
            UnsupportedDevice {
                slot: crate::hidpp::models::WIRED_INDEX,
                name: Some("G515 LS TKL".into()),
                features: ids.iter().map(|&id| FeatureEntry { id, kind: 0, version: 0 }).collect(),
                lighting: Some(lighting),
                ..device()
            }
        }

        #[test]
        fn a_g515_over_bluetooth_drives_its_lights_in_ram_with_the_reports_it_has() {
            use crate::hidpp::host::tests::{G515_BLUETOOTH_FEATURES, keyboard_over_bluetooth};
            // The simulated keyboard refuses any report but the 20 bytes of id 11, and answers from index 0.
            let (dev, state, pending) = keyboard_over_bluetooth(G515_BLUETOOTH_FEATURES);
            let device = g515_over_bluetooth();
            assert_eq!(device.lighting.as_ref().unwrap().keys.len(), 95, "as the G515 of issue #253");
            assert!(!gkeys_usable(&device), "it has no G keys");
            let keys: Vec<(u8, crate::color::Rgb)> =
                device.lighting.as_ref().unwrap().keys.iter().map(|&k| (k, RED)).collect();
            let mut task =
                LogitechTask::open(dev, device.clone(), None, LightsMemory::default(), KeysLink::default()).unwrap();
            task.programs = Vec::new;
            calls(&state);
            task.drive_lights(Look { zones: vec![zone(0, effect::FIXED, Some(RED))], keys: keys.clone() }).unwrap();
            let sent = calls(&state);
            assert!(sent.contains(&(feature::PROFILE_MANAGEMENT, 6, vec![5])), "{sent:?}");
            let zone_writes: Vec<_> = sent.iter().filter(|c| c.0 == feature::RGB_EFFECTS && c.1 == 1).collect();
            assert!(
                !zone_writes.is_empty() && zone_writes.iter().all(|c| c.2.len() == 13 && c.2[12] == 1),
                "{zone_writes:?}"
            );
            let per_key_writes: Vec<_> =
                sent.iter().filter(|c| c.0 == feature::PER_KEY_LIGHTING_V2 && c.1 == 6).collect();
            assert!(!per_key_writes.is_empty() && per_key_writes.iter().all(|c| c.2.len() <= 16), "{per_key_writes:?}");
            // `calls()` trims trailing zeros, so an all-zero RAM end-of-frame `[0; 5]` appears empty.
            assert!(sent.iter().any(|c| c.0 == feature::PER_KEY_LIGHTING_V2 && c.1 == 7 && c.2.is_empty()));
            // Layout code 0x41 (65) from issue #504 stays unnamed until the owner confirms the physical layout.
            assert_eq!(crate::kblayout::logitech(0x41).physical, None);
            assert_eq!(crate::kblayout::logitech(0x41).region, None);
            // An idle notice from index 0 dims it, as one from index ff would.
            let mut idle = vec![0u8; 20];
            idle[..5].copy_from_slice(&[0x11, 0x00, 9, 0x10, 0]);
            pending.lock().unwrap().push_back(idle);
            task.tick().unwrap();
            assert!(!calls(&state).is_empty(), "the notice was taken");
            // What the keyboard keeps is not offered on this connection, and refused.
            assert!(light_memory_changeable(&device) && task.live().unwrap().light_memory.is_none());
            assert!(task.save_light_memory(pink_startup_after_ten_minutes()).is_err());
            assert!(
                !calls(&state)
                    .iter()
                    .any(|c| c.0 == feature::RGB_EFFECTS && matches!(c.1, 3 | 7) && c.2.first() == Some(&1))
            );
            // PeriHub quits: the keyboard has its lights back.
            task.give_back_for_now().unwrap();
            assert!(calls(&state).contains(&(feature::PROFILE_MANAGEMENT, 6, vec![3])));
            assert_eq!(state.lock().unwrap().control, 0);
        }

        /// A G key notice: the bitmap of the G keys held (0x8010 is index 5 here).
        fn g_keys_held(bitmap: u8) -> Vec<u8> {
            let mut report = vec![0u8; 20];
            report[..5].copy_from_slice(&[0x11, 1, 5, 0x00, bitmap]);
            report
        }

        #[test]
        fn a_g915_drives_its_lights_through_0x8100_and_runs_macros_with_its_g_keys() {
            let device = g915_device();
            assert!(lights_drivable(&device) && gkeys_usable(&device));
            assert!(!gkeys_usable(&UnsupportedDevice { read_only: true, ..g915_device() }));
            let (dev, state, pending) =
                crate::hidpp::host::tests::keyboard_with(crate::hidpp::host::tests::G915_WITH_KEYS);
            let keys = KeysLink::default();
            let ran = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
            let log = ran.clone();
            *keys.handler.lock().unwrap() = Some(std::sync::Arc::new(move |key| log.lock().unwrap().push(key)));
            let mut task = LogitechTask::open(dev, device, None, LightsMemory::default(), keys.clone()).unwrap();
            task.programs = Vec::new;
            let live = task.live().unwrap().gkeys.unwrap();
            assert_eq!((live.info.g_keys, live.info.m_keys, live.info.mr, live.active), (5, 3, true, false));
            // The lights: host mode through the onboard profiles (2), then given back with 1.
            calls(&state);
            let look = Look { zones: vec![zone(1, effect::FIXED, Some(RED))], keys: Vec::new() };
            task.drive_lights(look).unwrap();
            assert!(calls(&state).contains(&(feature::ONBOARD_PROFILES, 1, vec![2])));
            task.give_back_lights().unwrap();
            assert!(calls(&state).contains(&(feature::ONBOARD_PROFILES, 1, vec![1])));
            // The G keys: G1 runs the macro of F19 (0x6E), G2 has none.
            let settings = GKeySettings { enabled: true, banks: vec![vec![0x6E]], mr: 0 };
            task.set_gkeys(settings.clone()).unwrap();
            task.tick().unwrap();
            assert!(task.live().unwrap().gkeys.unwrap().active);
            assert!(calls(&state).contains(&(feature::GKEY, 2, vec![1])));
            {
                let mut queue = pending.lock().unwrap();
                queue.push_back(g_keys_held(0x01));
                queue.push_back(g_keys_held(0x00));
                queue.push_back(g_keys_held(0x02));
            }
            task.tick().unwrap();
            assert_eq!(*ran.lock().unwrap(), vec![0x6E]);
            let live = task.live().unwrap().gkeys.unwrap();
            assert_eq!((live.status.presses, live.status.last.as_deref()), (2, Some("G2 (M1)")));
            // Turned off: the keys are given back at once.
            task.set_gkeys(GKeySettings { enabled: false, ..settings }).unwrap();
            task.tick().unwrap();
            assert!(calls(&state).contains(&(feature::GKEY, 2, Vec::new())));
            assert!(!task.live().unwrap().gkeys.unwrap().active);
            // Settings that name a key the keyboard does not have are refused.
            let bad = GKeySettings { enabled: true, banks: vec![vec![0x6E; 6]], mr: 0 };
            assert!(task.set_gkeys(bad).is_err());
        }

        /// A keyboard whose lights the user drove with `look()` (as saved in the settings).
        fn wanted() -> LightsMemory {
            let memory = LightsMemory { saved: Some(look()), ..LightsMemory::default() };
            memory.wanted.store(true, Ordering::SeqCst);
            memory
        }

        fn took(state: &Kb) -> bool {
            calls(state).iter().any(|c| *c == (feature::PROFILE_MANAGEMENT, 6, vec![5]))
        }

        #[test]
        fn a_read_only_keyboard_s_lights_and_dpi_are_never_changed() {
            let (dev, state, _) = keyboard_read_only();
            let dpi = Some(crate::hidpp::DpiCapabilities { min: 200, max: 8000, step: 50, list: Vec::new() });
            assert!(dpi_changeable(&UnsupportedDevice { dpi: dpi.clone(), ..device() }));
            let device = UnsupportedDevice { read_only: true, ..device() };
            assert!(!lights_drivable(&device) && !dpi_changeable(&UnsupportedDevice { dpi, ..device.clone() }));
            // Even with the user's wish to drive the lights kept from another keyboard of the same name.
            let mut task = LogitechTask::open(dev, device, None, wanted(), KeysLink::default()).unwrap();
            task.programs = Vec::new;
            assert!(matches!(task.drive_lights(look()), Err(Error::Invalid(_))));
            assert!(task.set_brightness(10).is_err());
            assert!(task.set_dpi(800).is_err());
            assert!(task.live().unwrap().host.is_none());
            assert!(!took(&state));
            assert!(!calls(&state).iter().any(|c| c.0 == feature::BRIGHTNESS_CONTROL && c.1 == 2));
        }

        #[test]
        fn the_saved_look_is_taken_when_the_keyboard_connects() {
            let (mut task, state, _) = open_with(None, wanted());
            assert!(took(&state));
            let live = task.live().unwrap();
            assert_eq!(live.host.unwrap().look, look());
            assert!(live.drive_at_start && live.waiting.is_none());
            assert_eq!(live.host_log.unwrap().on_connect, 1);
        }

        #[test]
        fn the_lights_are_not_taken_after_the_user_gave_them_back() {
            let memory = wanted();
            let (mut task, state, _) = open_with(None, memory.clone());
            task.give_back_lights().unwrap();
            assert!(!memory.wanted.load(Ordering::SeqCst));
            calls(&state);
            task.last_host_check = Instant::now() - HOST_CHECK_EVERY;
            task.tick().unwrap();
            assert!(!took(&state) && task.live().unwrap().host.is_none());
            assert!(!task.live().unwrap().drive_at_start);
            // Nor when it connects again (at the next start).
            drop(task);
            let (dev, state, _) = keyboard_read_only();
            let mut task = LogitechTask::open(dev, device(), None, memory, KeysLink::default()).unwrap();
            assert!(!took(&state) && task.live().unwrap().host.is_none());
        }

        #[test]
        fn the_lights_are_not_taken_while_g_hub_runs_or_another_program_has_them() {
            // At the start, the keyboard says a program drives its lights, and it was not PeriHub.
            let (dev, state, _) = keyboard_read_only();
            state.lock().unwrap().control = 3;
            let memory = wanted();
            let mut task = LogitechTask::open(dev, device(), None, memory.clone(), KeysLink::default()).unwrap();
            assert!(!took(&state));
            let live = task.live().unwrap();
            assert!(live.host.is_none() && live.drive_at_start);
            assert!(live.waiting.unwrap().contains("mode 3"));

            // G HUB runs: nothing is asked of the keyboard.
            state.lock().unwrap().control = 0;
            task.programs = || vec!["Logitech G HUB"];
            task.last_host_check = Instant::now() - HOST_CHECK_EVERY;
            calls(&state);
            task.tick().unwrap();
            assert!(calls(&state).is_empty());
            assert!(task.live().unwrap().waiting.unwrap().contains("G HUB"));
        }

        #[test]
        fn read_only_mode_gives_the_lights_back_first_then_sends_nothing_until_it_is_off() {
            let (mut task, state, _) = open_with(None, wanted());
            assert!(took(&state));
            // The app gives the lights back before it turns read-only mode on.
            task.give_back_for_read_only().unwrap();
            assert!(calls(&state).iter().any(|c| *c == (feature::PROFILE_MANAGEMENT, 6, vec![3])));
            let read_only = crate::writes::test::read_only_mode();
            task.last_host_check = Instant::now() - HOST_CHECK_EVERY;
            task.tick().unwrap();
            assert!(calls(&state).iter().all(|c| is_read_call(c.0, c.1, &c.2)), "nothing but reads");
            let live = task.live().unwrap();
            assert!(live.host.is_none() && live.drive_at_start);
            assert_eq!(live.waiting.as_deref(), Some("read-only mode is on"));
            assert!(matches!(task.drive_lights(look()), Err(Error::ReadOnly)));
            assert!(matches!(task.set_brightness(50), Err(Error::ReadOnly)));
            assert!(calls(&state).iter().all(|c| is_read_call(c.0, c.1, &c.2)), "nothing but reads");
            // Off again: the lights are taken with the saved look at the next check.
            drop(read_only);
            task.last_host_check = Instant::now() - HOST_CHECK_EVERY;
            task.tick().unwrap();
            assert!(took(&state) && task.live().unwrap().host.is_some());
        }

        #[test]
        fn read_only_mode_turned_on_while_driving_stops_sending_at_once() {
            let (mut task, state, _) = open_with(Some(look()), LightsMemory::default());
            calls(&state);
            let _read_only = crate::writes::test::read_only_mode();
            task.tick().unwrap();
            assert!(task.live().unwrap().host.is_none());
            assert!(calls(&state).iter().all(|c| is_read_call(c.0, c.1, &c.2)), "nothing but reads");
        }

        #[test]
        fn the_lights_are_taken_again_once_g_hub_quits() {
            let (mut task, state, _) = open_with(None, wanted());
            task.programs = || vec!["Logitech G HUB"];
            task.last_host_check = Instant::now() - HOST_CHECK_EVERY;
            task.tick().unwrap();
            let live = task.live().unwrap();
            assert!(live.host.is_none() && live.drive_at_start);
            assert_eq!(live.gave_back.as_deref(), Some("Logitech G HUB started"));
            calls(&state);
            // Still running at the next check; then it quits and gives the keyboard its lights.
            task.last_host_check = Instant::now() - HOST_CHECK_EVERY;
            task.tick().unwrap();
            assert!(!took(&state));
            task.programs = Vec::new;
            task.last_host_check = Instant::now() - HOST_CHECK_EVERY;
            // Sooner than EVENTS_EVERY: the look has colours per key and a breathing logo.
            assert_eq!(task.tick().unwrap(), host::ANIMATE_EVERY);
            assert!(took(&state));
            let live = task.live().unwrap();
            assert!(live.host.is_some() && live.gave_back.is_none() && live.waiting.is_none());
            assert_eq!(live.host_log.unwrap().taken, 2);
        }

        #[test]
        fn a_refused_command_takes_the_lights_again_instead_of_giving_them_back() {
            let (mut task, state, pending) = open_with(Some(look()), LightsMemory::default());
            pending.lock().unwrap().push_back(idle_event(false));
            task.tick().unwrap();
            assert_eq!(task.live().unwrap().host.unwrap().status.power, Power::Dimmed);
            // The keyboard restarted on its own lights: turning them off is refused (error 5).
            {
                let mut k = state.lock().unwrap();
                k.control = 0;
                k.host_mode = false;
                k.calls.clear();
            }
            task.host.as_mut().unwrap().idle_for(Duration::from_secs(270));
            task.tick().unwrap();
            let live = task.live().unwrap();
            assert!(live.host.is_some() && live.gave_back.is_none(), "{live:?}");
            assert_eq!(live.host_log.unwrap().retaken, 1);
            let k = state.lock().unwrap();
            assert!(k.host_mode && k.control == 3);
        }

        #[test]
        fn what_to_do_when_a_call_fails() {
            assert_eq!(after_error(&Error::Unreachable, 0), AfterError::EndThread);
            assert_eq!(after_error(&Error::Timeout, 1), AfterError::TryAgain);
            assert_eq!(after_error(&Error::Timeout, TIMEOUTS_IN_A_ROW), AfterError::EndThread);
            assert_eq!(after_error(&Error::Hidpp(crate::error::HidppErrorCode(5)), 0), AfterError::TakeAgain);
        }

        #[test]
        fn the_last_look_and_the_session_counts_stay_after_giving_back() {
            let (mut task, _state) = open(Some(look()));
            task.give_back_lights().unwrap();
            let live = task.live().unwrap();
            assert!(live.host.is_none() && live.gave_back.is_none());
            assert_eq!(live.saved_look, Some(look()));
            let log = live.host_log.unwrap();
            assert_eq!((log.taken, log.given_back, log.last_reason.as_deref()), (1, 1, Some("asked")));
        }

        #[test]
        fn the_lights_are_not_taken_while_another_program_drives_them() {
            let (mut task, state) = open(None);
            state.lock().unwrap().control = 3;
            assert!(matches!(task.drive_lights(look()), Err(Error::Invalid(_))));
            assert_eq!(calls(&state), [(feature::RGB_EFFECTS, 5, vec![])], "only asked");
            task.programs = || vec!["Logitech G HUB"];
            state.lock().unwrap().control = 0;
            assert!(matches!(task.drive_lights(look()), Err(Error::Invalid(m)) if m.contains("G HUB")));
            assert!(calls(&state).is_empty());
        }

        #[test]
        fn the_lights_are_given_back_on_request_and_when_the_task_ends() {
            let (mut task, state) = open(Some(look()));
            assert_eq!(task.live().unwrap().host.unwrap().status.power, Power::Full);
            calls(&state);
            assert_eq!(task.give_back_lights().unwrap(), "name-G915 X LS-0000");
            assert_eq!(calls(&state), [(feature::RGB_EFFECTS, 5, vec![1]), (feature::PROFILE_MANAGEMENT, 6, vec![3])]);
            assert!(task.live().unwrap().host.is_none());

            task.drive_lights(look()).unwrap();
            calls(&state);
            drop(task);
            assert_eq!(calls(&state), [(feature::RGB_EFFECTS, 5, vec![1]), (feature::PROFILE_MANAGEMENT, 6, vec![3])]);
        }

        #[test]
        fn the_thread_plays_the_logo_s_breathing_on_its_key() {
            let (mut task, state) = open(Some(look()));
            task.host.as_mut().unwrap().shown_for(Duration::from_millis(2500));
            calls(&state);
            assert_eq!(task.tick().unwrap(), host::ANIMATE_EVERY);
            assert!(calls(&state).contains(&(feature::PER_KEY_LIGHTING_V2, 6, vec![0, 0, 0, 210])));
        }

        #[test]
        fn a_keyboard_back_on_its_own_lights_is_taken_again() {
            let (mut task, state) = open(Some(look()));
            {
                let mut k = state.lock().unwrap();
                k.control = 0;
                k.host_mode = false;
                k.calls.clear();
            }
            task.last_host_check = Instant::now() - HOST_CHECK_EVERY;
            assert_eq!(task.tick().unwrap(), host::ANIMATE_EVERY);
            let sent = calls(&state);
            assert_eq!(sent[1], (feature::PROFILE_MANAGEMENT, 6, vec![5]));
            assert_eq!(sent[2], (feature::RGB_EFFECTS, 5, vec![1, 3, 6]));
            assert_eq!(task.live().unwrap().host.unwrap().status.retaken, 1);
            assert!(state.lock().unwrap().host_mode);
        }

        #[test]
        fn another_program_starting_gets_the_lights_back() {
            let (mut task, state) = open(Some(look()));
            calls(&state);
            task.programs = || vec!["Solaar"];
            task.last_host_check = Instant::now() - HOST_CHECK_EVERY;
            task.tick().unwrap();
            assert_eq!(calls(&state), [(feature::RGB_EFFECTS, 5, vec![1]), (feature::PROFILE_MANAGEMENT, 6, vec![3])]);
            let live = task.live().unwrap();
            assert!(live.host.is_none());
            assert_eq!(live.gave_back.as_deref(), Some("Solaar started"));
        }

        #[test]
        fn a_failed_command_gives_the_lights_back() {
            let (mut task, state) = open(Some(look()));
            state.lock().unwrap().busy = 10;
            let error = task.drive_lights(look()).unwrap_err().to_string();
            assert!(error.contains("own lights back"), "{error}");
            assert!(!state.lock().unwrap().host_mode);
            assert!(task.live().unwrap().gave_back.is_some());
        }

        #[test]
        fn a_new_look_on_a_keyboard_back_on_its_own_lights_takes_them_again() {
            // Issue #157: the keyboard left host mode between two checks, then the user showed a new look.
            let (mut task, state) = open(Some(look()));
            {
                let mut k = state.lock().unwrap();
                k.control = 0;
                k.host_mode = false;
                k.calls.clear();
            }
            let mut blue = look();
            blue.zones[0] = zone(0, effect::FIXED, Some(crate::color::Rgb::new(0, 0, 0xFF)));
            task.drive_lights(blue.clone()).unwrap();
            let sent = calls(&state);
            // Refused (error 5), asked who drives the lights, then host mode and the claim again.
            assert_eq!(sent[0].0, feature::RGB_EFFECTS);
            assert!(sent.contains(&(feature::RGB_EFFECTS, 5, vec![])));
            assert!(sent.contains(&(feature::PROFILE_MANAGEMENT, 6, vec![5])));
            assert!(sent.contains(&(feature::RGB_EFFECTS, 5, vec![1, 3, 6])));
            assert!(!sent.contains(&(feature::PROFILE_MANAGEMENT, 6, vec![3])), "not given back");
            let live = task.live().unwrap();
            assert!(live.gave_back.is_none(), "{live:?}");
            assert_eq!(live.host.as_ref().map(|h| &h.look), Some(&blue));
            assert_eq!(live.host.unwrap().status.retaken, 1);
            assert_eq!(live.saved_look, Some(blue));
            let k = state.lock().unwrap();
            assert!(k.host_mode && k.control == 3);
        }

        #[test]
        fn a_look_is_checked_before_anything_is_sent() {
            let (mut task, state) = open(None);
            let mut wrong = look();
            wrong.zones[0] = zone(0, effect::CYCLE, Some(RED));
            assert!(matches!(task.drive_lights(wrong), Err(Error::Invalid(_))));
            assert!(calls(&state).is_empty());
        }

        #[test]
        fn a_mouse_whose_dpi_peri_hub_changes_gets_no_host_mode() {
            let mut device = device();
            device.dpi = Some(DpiCapabilities { min: 200, max: 8000, step: 50, list: Vec::new() });
            assert!(!lights_drivable(&device));
            assert!(lights_drivable(&super::keyboard::device()));
        }
    }
}
