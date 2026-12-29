//! Logitech mouse state and operations, run on the device's dedicated thread.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::config::{self, BackupEntry, write_backup};
use crate::confirmed;
use crate::conflicts;
use crate::error::{Error, HidppErrorCode, Result};
use crate::hidpp::macros::{self, Macro, Packer};
use crate::hidpp::models::MouseModel;
use crate::hidpp::profile::{self, ButtonAction, ExtendedProfile, LedEffect, ProfileSettings};
use crate::hidpp::{
    Access, Battery, BatteryState, DpiCapabilities, ExtendedDpiNow, FeatureEntry, FirmwareEntity, HidppDevice, LedZone,
    OnboardInfo, ROM_SECTOR_BASE, SwLed, feature,
};
use crate::undo::{Opened, Undo};
use crate::worker::DeviceTask;

/// Profile formats PeriHub writes, with one layout for all of them. Formats 1 to 5 as libratbag and Solaar do:
/// format 4 (the G903 HERO's, issue #115) only adds fields after the ones PeriHub writes, format 1 (the G502 Proteus Core's,
/// issue #159) has them where the others do but leaves the LED blocks blank, and format 5 (the G502 X PLUS's,
/// issue #149) has them where formats 2 to 4 do, with the CRC in the last two bytes. Format 10 only in some
/// sectors: see [`writable_memory`], which decides. docs/protocols/logitech-onboard-profiles.md has the details.
/// The others can be read but not written.
pub const WRITABLE_PROFILE_FORMATS: &[u8] = &[1, 2, 3, 4, 5, 10];
/// The format of a G502 X PLUS (issue #490) and a G502 X Wireless (issue #125) with newer firmware: the layout of
/// format 5, plus the Y axis of the DPI levels and a polling rate for each connection
/// ([`ProfileSettings::apply_format10`]).
const FORMAT_10: u8 = 10;
/// The only sector size format 10 was seen in, and the only one it is written in.
const FORMAT_10_SECTOR_SIZE: u16 = 255;
/// Sector sizes PeriHub writes: 256 bytes, or 255 with the CRC one byte earlier (other mice, and
/// newer G502 HERO firmware: issue #20).
pub const WRITABLE_SECTOR_SIZES: std::ops::RangeInclusive<usize> =
    profile::MIN_WRITE_SECTOR_SIZE..=profile::VERIFIED_SECTOR_SIZE;

/// Whether PeriHub can write a memory with this profile format and sector size.
pub fn writable_memory(profile_format: u8, sector_size: u16) -> bool {
    WRITABLE_PROFILE_FORMATS.contains(&profile_format)
        && WRITABLE_SECTOR_SIZES.contains(&(sector_size as usize))
        && (profile_format != FORMAT_10 || sector_size == FORMAT_10_SECTOR_SIZE)
}

/// Whether a memory format (profile format, sector size) was saved to on a real mouse, with its USB
/// cable: the table is `confirmed::MEMORY`, where `cargo xtask confirm` adds the formats testers
/// confirm. The memory format decides how a save is laid out, not the model. Format 10 is excluded
/// even though it is listed in `confirmed::MEMORY` (issue #490): see [`confirmed::FORMAT_10_CABLE`].
#[cfg(not(test))]
fn tested_memory(profile_format: u8, sector_size: u16) -> bool {
    profile_format != FORMAT_10 && confirmed::memory_tested(profile_format, sector_size)
}

/// The memory formats the tests of this crate (the mouse tests and the replays of the transcripts) treat as saved
/// to on a real mouse. It is a fixed set and not [`confirmed::MEMORY`]: every confirmation made by
/// `cargo xtask confirm` (the bot's, too) adds a format to that table, and a test that said "nobody has saved to
/// this format" or expected a mouse to be experimental would fail the day somebody did. A test that needs a format
/// nobody saved to takes one that is not here (format 4 in 256-byte sectors, format 2 in 255, format 1 in 256,
/// format 10 in 255), and stays right whatever is confirmed; the table itself is checked in `confirmed.rs`.
#[cfg(test)]
const TESTED_MEMORY_FOR_TESTS: &[(u8, u16)] = &[(2, 256), (3, 255), (4, 255), (5, 255)];

#[cfg(test)]
fn tested_memory(profile_format: u8, sector_size: u16) -> bool {
    TESTED_MEMORY_FOR_TESTS.contains(&(profile_format, sector_size))
}
const ONBOARD_MODE: u8 = 1;
const HOST_MODE: u8 = 2;
/// How often the mouse is checked for another program having taken control of it.
const MODE_CHECK: Duration = Duration::from_secs(5);
/// How long the profiles [`MouseTask::state`] read are given again, while PeriHub sent nothing that may change
/// them and no other program took the mouse: opening the mouse page again and again read the whole memory each
/// time, well over a hundred requests (issue #156).
const MEMORY_REUSE: Duration = Duration::from_secs(30);
/// How long App profiles switch with the list of enabled profiles they last read (issue #124). PeriHub's own
/// writes to the memory and another program taking the mouse make them read it again before the next switch.
const LIST_REUSE: Duration = Duration::from_secs(5 * 60);

#[derive(Debug, Clone, Serialize)]
pub struct MouseInfo {
    pub product_id: u16,
    /// Model name from PeriHub's list, e.g. "G502 HERO".
    pub model: String,
    /// Name reported by the mouse itself.
    pub name: String,
    /// Tested: its memory format (or the model itself) was tested on a real mouse. See [`support`].
    pub verified: bool,
    /// Its memory uses a format PeriHub can write but has never saved to on a real mouse:
    /// saves are experimental, and each one is undone unless the user keeps it.
    pub experimental: bool,
    /// A save to this mouse was neither kept nor undone (PeriHub was closed, or the mouse
    /// unplugged, during the countdown), and the mouse cannot be written to now: the backup goes
    /// back when it can be (with its cable, or through its receiver where PeriHub saves that way).
    pub pending_undo: bool,
    /// Connected through a LIGHTSPEED receiver instead of its cable.
    pub receiver: bool,
    /// Connected over Bluetooth Low Energy: the id the mouse has there (the G604's `b024`). As through a
    /// receiver, a tested memory format is saved to as an experimental feature in the interface only (see
    /// [`support`]); any other memory, and the command line, only read it.
    pub bluetooth: Option<u16>,
    /// A tester saved to this model over Bluetooth ([`confirmed::BLUETOOTH`], the G604 of issue #43). It changes what
    /// the interface and the test report say, not how saves work: they stay experimental over the radio, with the
    /// No warranty box, the read-back and the 15-second undo.
    pub bluetooth_confirmed: bool,
    /// A tester saved to this model through a LIGHTSPEED receiver ([`confirmed::LIGHTSPEED`]) and its memory format
    /// is a tested one. Like `bluetooth_confirmed`, it changes what the interface and the test report say, not how
    /// saves work: `experimental` stays set, with the No warranty box, the read-back and the 15-second undo.
    pub receiver_confirmed: bool,
    /// The mouse reports memory format 10 and a tester saved to this model in it with the USB cable
    /// ([`confirmed::FORMAT_10_CABLE`], the G502 X PLUS of issue #490). With the cable it changes what the interface and
    /// the test report say, not what PeriHub does: `verified` stays off and `experimental` stays set. Through a receiver
    /// it is what lets the interface save, as an experimental feature (see [`support`]).
    pub cable_confirmed: bool,
    /// Which receiver and slot, for test reports.
    pub link: Option<ReceiverLink>,
    /// Another program left the mouse under software control, so its onboard profiles are not in use.
    pub host_mode: bool,
    /// PeriHub gives the mouse its onboard profiles back by itself once no other program controls
    /// it: models tested as a whole only (see [`mode_action`]).
    pub switches_back: bool,
    pub firmware: Vec<FirmwareEntity>,
    pub dpi: DpiCapabilities,
    pub report_rates_ms: Vec<u8>,
    /// What the PRO X 2 family's extended features (0x2202, 0x8061) and format 7 profiles report,
    /// which PeriHub only reads for now.
    pub extended: Option<ExtendedReads>,
    pub led_zones: Vec<LedZone>,
    /// The lights without colour (0x1300) of a mouse that has no coloured zone: PeriHub only reads and shows them.
    pub sw_leds: Vec<SwLed>,
    /// The HID++ features the mouse lists, for test reports: they show what a mouse has that
    /// PeriHub does not read yet.
    pub features: Vec<FeatureEntry>,
    pub onboard: OnboardInfo,
    pub writable: bool,
    /// PeriHub knows how to write the memory format the mouse reports: with its cable (and in the
    /// interface, for an untested format) it can be saved to.
    pub writable_format: bool,
    /// The mouse's profile list when it was connected (for test reports;
    /// [`MouseState::profile_list`] is the state now).
    pub profile_list: ProfileList,
    /// Which profiles are enabled (`true`: selectable in the mouse's profile list or factory
    /// profiles). Updated whenever the profile list is read or saved.
    #[serde(default)]
    pub enabled_profiles: Vec<bool>,
    /// What the mouse refused to say when it was opened and PeriHub does without (see [`optional`]), for test
    /// reports: the values above are empty then, which is not what the mouse has.
    pub read_errors: Vec<String>,
    /// Every request and answer of the reading when PeriHub connected, in full, as a transcript
    /// (`crate::replay`) in JSON, for test reports. Nothing in it tells the unit apart.
    pub transcript: String,
}

impl MouseInfo {
    /// Connected by radio, through a receiver or over Bluetooth: it has a battery to watch, and the
    /// polling rate of its wireless connection counts.
    fn over_radio(&self) -> bool {
        self.receiver || self.bluetooth.is_some()
    }
}

/// What mice with the extended DPI and polling features (0x2202, 0x8061) and format 7 profiles
/// tell, read-only, for the mouse page and the test report. A read that failed is in `errors`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ExtendedReads {
    /// The Y axis, when it has a range of its own (the X axis is [`MouseInfo::dpi`]).
    pub dpi_y: Option<DpiCapabilities>,
    pub dpi_now: Option<ExtendedDpiNow>,
    /// Polling rates in Hz on each connection.
    pub rates_wired_hz: Vec<u16>,
    pub rates_wireless_hz: Vec<u16>,
    /// The rate in use on the connection the mouse is on.
    pub rate_now_hz: Option<u16>,
    /// What the mouse sent, as received, so that a wrong reading shows in the report.
    pub raw: Vec<String>,
    /// One line for each format 7 profile.
    pub profiles: Vec<String>,
    pub errors: Vec<String>,
}

impl ExtendedReads {
    /// Reads what the mouse has, with read commands only. Errors other than the mouse going
    /// away are kept in the result.
    fn read(dev: &mut HidppDevice) -> Result<Self> {
        let wireless = dev.is_behind_receiver();
        // The polling rate feature numbers two connections, the cable and the LIGHTSPEED receiver: it says
        // nothing about Bluetooth, so nothing is asked of it there.
        let rates = !dev.is_over_bluetooth();
        let mut out = Self::default();
        let noted = |errors: &mut Vec<String>, what: &str, error: Error| match error {
            Error::Unreachable => Err(Error::Unreachable),
            error => {
                errors.push(format!("{what}: {error}"));
                Ok(())
            }
        };
        if dev.has_feature(feature::EXTENDED_DPI) {
            match dev.extended_dpi(0) {
                Ok(dpi) => {
                    match dev.extended_sensor_dpi(0, &dpi) {
                        Ok(now) => out.dpi_now = Some(now),
                        Err(error) => noted(&mut out.errors, "DPI now", error)?,
                    }
                    out.dpi_y = dpi.y;
                }
                Err(error) => noted(&mut out.errors, "DPI (0x2202)", error)?,
            }
        }
        if rates && dev.has_feature(feature::EXTENDED_REPORT_RATE) {
            for (name, on_receiver) in [("cable", false), ("receiver", true)] {
                match dev.extended_report_rates(on_receiver) {
                    Ok((rates, raw)) => {
                        out.raw.push(format!("rates {name}: {:02x} {:02x}", raw[0], raw[1]));
                        if on_receiver { out.rates_wireless_hz = rates } else { out.rates_wired_hz = rates }
                    }
                    Err(error) => noted(&mut out.errors, &format!("polling rates ({name})"), error)?,
                }
            }
            match dev.extended_report_rate(wireless) {
                Ok((hz, index)) => {
                    out.raw.push(format!("rate in use: index {index}"));
                    out.rate_now_hz = hz;
                }
                Err(error) => noted(&mut out.errors, "polling rate in use", error)?,
            }
        }
        Ok(out)
    }

    fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// The list in the mouse's memory (sector 0) that says which profiles it uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ProfileList {
    /// The mouse has its own list and uses the profiles saved in its memory.
    Own,
    /// Nothing was ever saved to the mouse: the sector is blank, and the mouse uses its factory
    /// profiles. The first save creates the list.
    Factory,
    /// Something is there, but its checksum does not match: PeriHub cannot tell which profiles
    /// the mouse uses, and does not save over it.
    Damaged,
}

/// Where a mouse behind a LIGHTSPEED receiver is.
#[derive(Debug, Clone, Serialize)]
pub struct ReceiverLink {
    /// USB product id of the receiver.
    pub receiver_id: u16,
    pub slot: u8,
    /// Id the mouse reports through the receiver.
    pub wireless_id: u16,
}

#[derive(Debug, Clone, Serialize)]
pub struct MouseProfile {
    pub number: u8,
    pub enabled: bool,
    pub settings: ProfileSettings,
}

#[derive(Debug, Clone, Serialize)]
pub struct MouseState {
    pub active_profile: u8,
    pub active_dpi_index: u8,
    pub current_dpi: u16,
    pub profiles: Vec<MouseProfile>,
    /// Bytes free for new macros: the sectors that no profile and no macro use.
    pub macro_space: u32,
    /// Without a list of its own ([`ProfileList::Factory`]) the mouse uses its factory profiles,
    /// which are then the ones in `profiles`.
    pub profile_list: ProfileList,
}

/// Said when a change is asked of a mouse connected over Bluetooth that PeriHub only reads there: a memory format
/// nobody has saved to yet, or the command line, which never changes a mouse over Bluetooth.
const BLUETOOTH_READ_ONLY: &str = "PeriHub changes a mouse over Bluetooth only from its window, and only when its memory \
     format has been tested: use its LIGHTSPEED receiver to change it";

/// What changes without PeriHub: the active profile and DPI, which the mouse's own buttons
/// change, and the battery of a wireless mouse.
#[derive(Debug, Clone, Serialize)]
pub struct MouseLive {
    pub active_profile: u8,
    pub active_dpi_index: u8,
    pub current_dpi: u16,
    pub battery: Option<Battery>,
}

pub struct MouseTask {
    dev: HidppDevice,
    model: &'static MouseModel,
    pub info: MouseInfo,
    /// Another program controls the mouse now (shared with the manager, for the status).
    host_mode: Arc<AtomicBool>,
    /// Enabled profiles from the last profile list read (shared with the manager, for the status).
    enabled_profiles_state: Arc<Mutex<Vec<bool>>>,
    last_mode_check: Instant,
    /// The slow battery read for a mouse on its receiver (see [`crate::battery::Schedule`]).
    battery_read: crate::battery::Schedule,
    /// The mouse answered and has no battery feature: it is not asked again.
    no_battery: bool,
    /// Last valid active profile, restored if the mouse comes back without one.
    last_profile: u8,
    /// A DPI or LED preview is shown instead of the saved settings.
    previewing: bool,
    /// The undo of the last experimental save (see [`MouseTask::undo_last_write`] and [`crate::undo`]).
    undo: Undo,
    /// The mouse's profile list, as last read (see [`MouseTask::read_directory`]).
    list: ProfileList,
    /// The profiles last read by [`MouseTask::state`] (see [`MEMORY_REUSE`]).
    memory: Option<MemoryRead>,
    /// When the enabled profiles were last read from the mouse's list, while that reading still holds: `None`
    /// after a write to the memory or another program taking the mouse (see [`LIST_REUSE`]).
    list_checked: Option<Instant>,
}

/// The profiles and the free macro space read from the mouse's memory, when, and after how many changes
/// ([`HidppDevice::changes`]).
struct MemoryRead {
    at: Instant,
    changes: u64,
    profiles: Vec<MouseProfile>,
    macro_space: u32,
}

impl Drop for MouseTask {
    /// A mouse that went away (or fell asleep behind its receiver) shows no battery any more.
    fn drop(&mut self) {
        crate::battery::forget(&self.battery_id());
    }
}

/// How far PeriHub goes with a mouse.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Support {
    /// Tested (see [`MouseInfo::verified`]): the profile list can be created and changed, and the
    /// active profile and DPI level switched, also through a receiver.
    pub tested: bool,
    /// Saves are possible but untested: each one can be undone (see [`MouseInfo::experimental`]).
    pub experimental: bool,
    /// Profiles can be saved to the mouse's memory.
    pub writable: bool,
    /// PeriHub knows how to write the mouse's memory format (with the cable, and a tested format or
    /// the interface's undo).
    pub writable_format: bool,
}

impl Support {
    fn access(&self) -> Access {
        if self.writable {
            Access::Full
        } else if self.tested {
            Access::Ram
        } else {
            Access::ReadOnly
        }
    }
}

/// What PeriHub does with a mouse, from the memory format it reports:
/// - a tested memory (see [`tested_memory`]), or a model tested as a whole: supported. Never format 10: a tester
///   confirmed DPI levels, the polling rate, buttons, G-Shift, single-sector macros and lighting in it, with the cable
///   of one model (issue #490), which does not cover multi-sector macros, the profile list, a receiver, or the G502 X
///   Wireless that newer firmware moved to it (issue #125). It keeps
///   the undo everywhere ([`MouseInfo::cable_confirmed`] says what was confirmed);
/// - another memory PeriHub can write: experimental saves, if `untested_saves` (the interface asks
///   whether to keep each one; the command line never saves to such a mouse);
/// - any other memory: read-only.
///
/// Through a LIGHTSPEED receiver, as G HUB does, but only on a tested memory, and each save is undone unless the
/// user keeps it, as an experimental one: a write over the radio can stop halfway. A memory nobody has tested is not
/// tried over the radio on top of that: in format 10 only the models a tester saved to with their cable are
/// ([`tried_format_10`]). The models a tester saved to that way ([`confirmed::LIGHTSPEED`]) are called
/// confirmed instead of experimental, with the same safeguards.
///
/// Over Bluetooth ([`bluetooth_support`]), the same on a tested memory, but nothing at all without `untested_saves`: no
/// write of any kind has been seen on a mouse over Bluetooth yet (issue #43), so the command line, which cannot offer
/// the undo, sends none, not even a profile switch.
pub fn support(model: &MouseModel, onboard: &OnboardInfo, radio: bool, untested_saves: bool) -> Support {
    support_with(model, onboard, radio, untested_saves, tested_memory(onboard.profile_format, onboard.sector_size))
}

fn support_with(
    model: &MouseModel,
    onboard: &OnboardInfo,
    radio: bool,
    untested_saves: bool,
    tested_memory: bool,
) -> Support {
    let known = writable_memory(onboard.profile_format, onboard.sector_size);
    let tested = known && onboard.profile_format != FORMAT_10 && (model.verified || tested_memory);
    let radio_saves = tested || tried_format_10(model, onboard);
    let writable = known && if radio { radio_saves && untested_saves } else { tested || untested_saves };
    Support { tested, experimental: writable && (!tested || radio), writable, writable_format: known }
}

/// Whether a mouse reports format 10 and is a model a tester saved to in it with its cable
/// ([`confirmed::FORMAT_10_CABLE`]). Its layout is known to be right there, so the radio is the only thing left to try,
/// as on a tested memory. Logitech's Onboard Memory Manager saved to that same mouse through its receiver, and the
/// profile was the one PeriHub had written with the cable for the same change (issue #490).
fn tried_format_10(model: &MouseModel, onboard: &OnboardInfo) -> bool {
    onboard.profile_format == FORMAT_10 && confirmed::format_10_cable_confirmed(LOGITECH_VENDOR, model.product_id)
}

/// Whether a mouse connected through a LIGHTSPEED receiver counts as confirmed on that connection:
/// format 10 never does, even though it is listed in `confirmed::MEMORY` (issue #490).
fn receiver_confirmed_with(
    radio: bool,
    writable_format: bool,
    profile_format: u8,
    tested_memory: bool,
    model_id: u16,
) -> bool {
    radio
        && writable_format
        && profile_format != FORMAT_10
        && tested_memory
        && confirmed::lightspeed_confirmation(LOGITECH_VENDOR, model_id).is_some()
}

/// The USB vendor id of Logitech, the first of a Bluetooth confirmation's ids.
const LOGITECH_VENDOR: u16 = 0x046d;

/// [`support`] over Bluetooth Low Energy: as through a receiver on a tested memory, and read-only on any other (format 10
/// too, on every model) and without `untested_saves`.
pub fn bluetooth_support(model: &MouseModel, onboard: &OnboardInfo, untested_saves: bool) -> Support {
    let support = support(model, onboard, true, untested_saves);
    if untested_saves && support.tested {
        support
    } else {
        Support { tested: false, experimental: false, writable: false, ..support }
    }
}

/// Below this charge a save over the radio (a receiver or Bluetooth) is refused: a mouse that turns off halfway
/// leaves a profile half written until the undo can run.
const MIN_BATTERY_FOR_RADIO_SAVE: u8 = 15;

/// Whether `new` changes an LED slot of the profile that is not one of the mouse's LED zones.
fn unknown_led_slots_changed(current: &ProfileSettings, new: &ProfileSettings, zones: &[u8]) -> bool {
    (0..profile::LED_SLOTS).any(|i| !zones.contains(&(i as u8)) && new.leds.get(i) != current.leds.get(i))
}

/// What to do after reading the mouse's mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ModeAction {
    /// The onboard profiles are in use.
    Fine,
    /// Software control, left alone: the interface tells the user.
    Report,
    /// Software control that nobody uses any more (e.g. after a wake-up): back to the onboard profiles.
    SwitchBack,
}

/// The switch back happens by itself as soon as the mouse is connected, so it stays on models
/// tested as a whole; and a program that is running (G HUB) takes the mouse again at once, so
/// only a mouse that nothing else controls is switched back.
fn mode_action(mode: u8, verified: bool, conflict_running: bool) -> ModeAction {
    if mode == ONBOARD_MODE {
        ModeAction::Fine
    } else if verified && !conflict_running {
        ModeAction::SwitchBack
    } else {
        ModeAction::Report
    }
}

/// How to go back to the saved settings of the active profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Reload {
    /// Switch to this other profile and back. Selecting the same profile again keeps a preview
    /// (verified on the G502 HERO). Always an enabled profile: see [`reload_method`].
    Through(u8),
    /// Host mode, then onboard mode again: drops a DPI preview on the G502 HERO and keeps the
    /// profile and DPI level (verified on 2026-11-05). For mice with a single profile, such as
    /// the G403 HERO, where there is no other profile to go through.
    ModeSwitch,
    /// The other profiles are all disabled in the mouse's list: nothing is sent. A profile the list
    /// disables is never selected (libratbag enables it first; a G303 Shroud Edition most likely
    /// answered "invalid argument" to that switch, issue #34). A written profile takes effect by itself on the
    /// G502 HERO (verified on 2026-11-05); a preview stays until the mouse changes level.
    Stay,
}

/// The profile to switch to after a restore, if the backup disabled the active one. With no active
/// profile (0, another program controls the mouse) the mouse is left as it is.
fn profile_after_restore(active: u8, enabled: &[bool]) -> Option<u8> {
    if active == 0 {
        return None;
    }
    let active_enabled = enabled.get((active as usize).wrapping_sub(1)).copied().unwrap_or(false);
    if active_enabled {
        return None;
    }
    enabled.iter().position(|&on| on).map(|i| i as u8 + 1)
}

// Keep transport errors intact for disconnect handling. A rejected read here precedes any write.
fn save_read_error(error: Error, step: &str) -> Error {
    match error {
        Error::Hidpp(code) => {
            Error::Protocol(format!("the mouse rejected a read while {step}: {code}. Nothing was written."))
        }
        other => other,
    }
}

/// Mice with more profiles keep the way verified since 0.1.0, through another enabled profile only.
fn reload_method(active: u8, enabled: &[bool]) -> Reload {
    if enabled.len() <= 1 {
        return Reload::ModeSwitch;
    }
    match (1..=enabled.len() as u8).find(|&n| n != active && enabled[n as usize - 1]) {
        Some(other) => Reload::Through(other),
        None => Reload::Stay,
    }
}

/// The mouse's lighting zones: from 0x8070, or from 0x8071 on a mouse that has that one instead (the G903 HERO,
/// issue #115), which PeriHub only reads and shows: which LED slot of a profile holds which 0x8071 zone is not
/// known (docs/protocols/logitech-onboard-profiles.md), so their profile slots are left alone. A 0x8071 answer
/// PeriHub cannot use leaves the list empty instead of the mouse unopened.
///
/// `zones` is what 0x8070 gave (`None` without that feature); 0x8071 is asked only of a mouse whose feature table
/// lists it, so that the others are asked nothing more than before.
fn read_led_zones(
    dev: &mut HidppDevice,
    zones: Option<Vec<LedZone>>,
    features: &[FeatureEntry],
    errors: &mut Vec<String>,
) -> Result<Vec<LedZone>> {
    if let Some(zones) = zones {
        return Ok(zones);
    }
    if !features.iter().any(|f| f.id == feature::RGB_EFFECTS) {
        return Ok(Vec::new());
    }
    optional(dev, "lighting zones", errors, |dev| missing_as_empty(dev.rgb_led_zones()))
}

/// The lights without colour of a mouse that lists 0x1300 and has no coloured zone (a G502 Proteus Core): asked only
/// then, so that the other mice are asked nothing more than before. A 0x1300 answer PeriHub cannot use leaves the
/// list empty instead of the mouse unopened.
fn read_sw_leds(
    dev: &mut HidppDevice,
    zones: &[LedZone],
    features: &[FeatureEntry],
    errors: &mut Vec<String>,
) -> Result<Vec<SwLed>> {
    if !zones.is_empty() || !features.iter().any(|f| f.id == feature::LED_SW_CONTROL) {
        return Ok(Vec::new());
    }
    optional(dev, "lights without colour", errors, |dev| missing_as_empty(dev.sw_leds()))
}

/// A read the mouse can do without, while it is opened: when the mouse answers with a HID++ error the value stays
/// empty, and `errors` and the log say so. Any other error still ends the opening. Only for what no save depends
/// on: never the memory's description, the DPI range and polling rates a save is checked against, the profile list,
/// the profiles or the mode.
fn optional<T: Default>(
    dev: &mut HidppDevice,
    what: &str,
    errors: &mut Vec<String>,
    read: impl FnOnce(&mut HidppDevice) -> Result<T>,
) -> Result<T> {
    match read(dev) {
        Err(Error::Hidpp(code)) => {
            let request = dev.failed_request().map(|r| format!(" (HID++ {r})")).unwrap_or_default();
            log::warn!("the mouse refused to give its {what}{request}: {code}. It is opened without");
            errors.push(format!("{what}{request}: {code}"));
            Ok(T::default())
        }
        other => other,
    }
}

/// Features that some mice lack (no LEDs, a different polling rate feature) leave an empty list.
fn missing_as_empty<T>(result: Result<Vec<T>>) -> Result<Vec<T>> {
    match result {
        Err(Error::FeatureMissing(_)) => Ok(Vec::new()),
        other => other,
    }
}

/// Why a mouse PeriHub recognized could not be opened. `error` is the one that came, unchanged: whether the mouse is
/// asleep, busy, in use or refused by the system is still read from it.
#[derive(Debug)]
pub struct OpenFailure {
    pub error: Error,
    /// What PeriHub was doing: "reading the profile list". `None` when the system did not open the connection.
    pub step: Option<&'static str>,
    /// The request that got the error, or no answer: "0x8100 function 5".
    pub request: Option<String>,
    /// Every request and answer up to the failure, as [`MouseInfo::transcript`]. Empty if nothing was recorded.
    pub transcript: String,
}

impl OpenFailure {
    /// The mouse did not say which HID++ version it speaks, the first thing it is asked (a system error comes from
    /// opening the connection, before that).
    pub fn connecting(error: Error) -> Self {
        let step = (!matches!(error, Error::Hid(_))).then_some("asking for its HID++ version");
        Self { step, ..error.into() }
    }

    fn new(stopped: Stopped, dev: &mut HidppDevice, model: &MouseModel) -> Self {
        Self {
            error: stopped.error,
            step: Some(stopped.step),
            request: dev.failed_request().map(str::to_string),
            transcript: transcript(dev, model),
        }
    }
}

impl From<Error> for OpenFailure {
    fn from(error: Error) -> Self {
        Self { error, step: None, request: None, transcript: String::new() }
    }
}

impl From<OpenFailure> for Error {
    fn from(failure: OpenFailure) -> Self {
        failure.error
    }
}

impl std::fmt::Display for OpenFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.error)?;
        if let Some(step) = self.step {
            write!(f, ", while {step}")?;
        }
        if let Some(request) = &self.request {
            write!(f, " (HID++ {request})")?;
        }
        Ok(())
    }
}

/// An error, and the step of the opening it ended.
struct Stopped {
    step: &'static str,
    error: Error,
}

trait Step<T> {
    /// Names what was being done, for the message of a mouse that could not be opened.
    fn step(self, step: &'static str) -> std::result::Result<T, Stopped>;
}

impl<T> Step<T> for Result<T> {
    fn step(self, step: &'static str) -> std::result::Result<T, Stopped> {
        self.map_err(|error| Stopped { step, error })
    }
}

/// What was asked of the mouse so far and its answers, for test reports.
fn transcript(dev: &mut HidppDevice, model: &MouseModel) -> String {
    let bluetooth = if dev.is_over_bluetooth() { model.bluetooth_id } else { None };
    let device = crate::replay::Device {
        vendor_id: "046d".into(),
        product_id: format!("{:04x}", bluetooth.unwrap_or(model.product_id)),
        name: format!("Logitech {}", model.name),
    };
    dev.transcript(device, crate::replay::Family::HidppMouse).to_json()
}

impl MouseTask {
    /// `dev` comes read-only: what else PeriHub may send depends on the memory format the mouse
    /// reports (see [`support`]). `untested_saves`: whether a mouse whose memory format is untested
    /// may be saved to (only the interface, which asks whether to keep each save).
    pub fn open(
        mut dev: HidppDevice,
        model: &'static MouseModel,
        untested_saves: bool,
    ) -> std::result::Result<Self, OpenFailure> {
        // A mouse over Bluetooth that stops answering while it is read is asleep, or used by another program.
        let other_program = dev.other_program_flag();
        let failed = |stopped: Stopped, dev: &mut HidppDevice| {
            let mut failure = OpenFailure::new(stopped, dev, model);
            failure.error = crate::hidpp::in_use_or(failure.error, &other_program);
            failure
        };
        let (info, unit) = match Self::read_info(&mut dev, model, untested_saves) {
            Ok(read) => read,
            Err(stopped) => return Err(failed(stopped, &mut dev)),
        };
        let mut task = Self {
            dev,
            model,
            enabled_profiles_state: Arc::new(Mutex::new(info.enabled_profiles.clone())),
            info,
            host_mode: Arc::new(AtomicBool::new(false)),
            last_mode_check: Instant::now(),
            battery_read: crate::battery::Schedule::new(Instant::now()),
            no_battery: false,
            last_profile: 1,
            previewing: false,
            undo: Undo::new(config::config_dir().join("backups").join(model.backup_dir()), unit),
            list: ProfileList::Own,
            memory: None,
            list_checked: None,
        };
        if let Err(stopped) = task.read_first() {
            return Err(failed(stopped, &mut task.dev));
        }
        task.info.transcript = transcript(&mut task.dev, model);
        task.dev.stop_recording();
        Ok(task)
    }

    /// What the mouse is, before its memory is read, and which unit it is, hashed, if it can be told. A name, firmware, lighting zone or feature list the mouse
    /// refuses to give stays empty (see [`optional`]); without the rest it is not opened.
    fn read_info(
        dev: &mut HidppDevice,
        model: &'static MouseModel,
        untested_saves: bool,
    ) -> std::result::Result<(MouseInfo, Option<String>), Stopped> {
        let onboard = dev.onboard_info().step("reading what its onboard memory is")?;
        if onboard.memory_model != 1 || onboard.macro_format != 1 {
            return Err(Error::Protocol("onboard profile memory uses an unknown format".into()))
                .step("reading what its onboard memory is");
        }
        let support = if dev.is_over_bluetooth() {
            bluetooth_support(model, &onboard, untested_saves)
        } else {
            support(model, &onboard, dev.is_behind_receiver(), untested_saves)
        };
        dev.grant(support.access());
        dev.set_label(model.name.to_string());
        let mut read_errors = Vec::new();
        let name = optional(dev, "name", &mut read_errors, |dev| dev.device_name()).step("reading its name")?;
        // The unit and the number of firmware entities: without it both stay unknown.
        let device_info = optional(dev, "device information", &mut read_errors, |dev| dev.device_info())
            .step("reading its device information")?;
        let firmware = optional(dev, "firmware", &mut read_errors, |dev| dev.firmware_of(&device_info))
            .step("reading its firmware")?;
        // Hashed like a serial number, under the model's own id: the same on every connection.
        let unit = crate::hidpp::unit_id_from_device_info(&device_info)
            .map(|unit| unit.iter().map(|b| format!("{b:02x}")).collect::<String>());
        let unit = crate::manager::unit_serial(LOGITECH_VENDOR, model.product_id, unit.as_deref());
        // A save is checked against these two: without them the mouse is not opened.
        let dpi = dev.any_dpi_capabilities().step("reading its DPI range")?;
        let report_rates_ms = missing_as_empty(dev.report_rates()).step("reading its polling rates")?;
        // Without its zones no light of a profile can be changed (see `MouseTask::check_led_slots`).
        let errors_before_zones = read_errors.len();
        let color_led_zones = optional(dev, "lighting zones", &mut read_errors, |dev| match dev.led_zones() {
            Err(Error::FeatureMissing(_)) => Ok(None),
            other => other.map(Some),
        })
        .step("reading its lighting zones")?;
        let zones_refused = read_errors.len() > errors_before_zones;
        // For the test report and the lighting zones: a list that cannot be read leaves it empty.
        let features = match dev.feature_table() {
            Ok(features) => features,
            Err(Error::Unreachable) => return Err(Error::Unreachable).step("reading its list of features"),
            Err(error) => {
                log::warn!("the mouse's list of features could not be read: {error}");
                read_errors.push(format!("list of features: {error}"));
                Vec::new()
            }
        };
        // A mouse without lights can still list 0x8070, hidden, and refuse it (a G Pro X Superlight with
        // firmware BL1 25.01.0018, issue #379): nothing is missing then.
        let hidden_zones =
            features.iter().any(|f| f.id == feature::COLOR_LED_EFFECTS && f.kind & FeatureEntry::HIDDEN != 0);
        if zones_refused && hidden_zones {
            read_errors.remove(errors_before_zones);
        }
        let mut led_zones =
            read_led_zones(dev, color_led_zones, &features, &mut read_errors).step("reading its lighting zones")?;
        for zone in led_zones.iter_mut().filter(|z| z.feature == feature::COLOR_LED_EFFECTS) {
            zone.slot = crate::hidpp::profile_led_slot(model.product_id, zone.index, zone.location);
        }
        for zone in led_zones.iter_mut().filter(|z| z.feature == feature::RGB_EFFECTS) {
            if let Some((slot, effects)) =
                crate::hidpp::rgb_profile_light(model.product_id, onboard.profile_format, zone.index)
            {
                (zone.slot, zone.saved_effects) = (Some(slot), effects.to_vec());
            }
        }
        let sw_leds = read_sw_leds(dev, &led_zones, &features, &mut read_errors).step("reading its lights")?;
        let info = MouseInfo {
            product_id: model.product_id,
            model: model.name.into(),
            name,
            verified: support.tested,
            experimental: support.experimental,
            pending_undo: false,
            receiver: dev.is_behind_receiver(),
            bluetooth: if dev.is_over_bluetooth() { model.bluetooth_id } else { None },
            bluetooth_confirmed: dev.is_over_bluetooth()
                && model.bluetooth_id.is_some_and(|id| confirmed::bluetooth_confirmed(LOGITECH_VENDOR, id)),
            receiver_confirmed: receiver_confirmed_with(
                dev.is_behind_receiver(),
                support.writable_format,
                onboard.profile_format,
                tested_memory(onboard.profile_format, onboard.sector_size),
                model.product_id,
            ),
            cable_confirmed: support.writable_format && tried_format_10(model, &onboard),
            link: None,
            host_mode: false,
            switches_back: model.verified && support.tested,
            firmware,
            dpi,
            report_rates_ms,
            extended: None,
            led_zones,
            sw_leds,
            features,
            writable: support.writable,
            writable_format: support.writable_format,
            profile_list: ProfileList::Own,
            enabled_profiles: vec![true; onboard.profile_count as usize],
            onboard,
            read_errors,
            transcript: String::new(),
        };
        Ok((info, unit))
    }

    /// The first reading of the mouse's memory and mode. All of it is needed: an error to the profile list says
    /// nothing about what the list holds (see [`Self::read_directory`] for the one that does).
    fn read_first(&mut self) -> std::result::Result<(), Stopped> {
        let directory = self.read_directory().step("reading the profile list")?;
        self.info.profile_list = self.list;
        let count = self.profile_count() as usize;
        let initial_enabled = match directory.as_deref() {
            Some(dir) => profile::parse_directory(dir, count),
            None if self.factory_memory() => (1..=count).map(|n| n as u8 <= self.selectable_profiles()).collect(),
            None => vec![true; count],
        };
        self.sync_enabled_profiles(&initial_enabled);
        self.last_profile = initial_enabled.iter().position(|&on| on).map_or(1, |i| i as u8 + 1);
        self.read_extended().step("reading its extended features and profiles")?;
        self.check_mode().step("checking its onboard mode")?;
        self.info.host_mode = self.host_mode.load(Ordering::SeqCst);
        self.finish_pending_undo();
        let active = self.dev.active_profile().step("reading the active profile")?;
        if (1..=self.profile_count()).contains(&active) {
            self.last_profile = active;
        }
        Ok(())
    }

    /// The reads of mice with the extended features, and the profiles of memory format 7 as lines
    /// for the test report. On an unknown/unwritable memory format, and on format 10, which is confirmed on one
    /// model with its cable only, also reads profile 1 and factory profile 1 once (read-only) so its layout lands in the test report
    /// transcript. Nothing is written.
    fn read_extended(&mut self) -> Result<()> {
        let mut reads = ExtendedReads::read(&mut self.dev)?;
        let (buttons, format) = (self.info.onboard.button_count as usize, self.info.onboard.profile_format);
        if ExtendedProfile::is_format(format) {
            for number in 1..=self.profile_count() {
                let line = self
                    .read_profile_sector(number)
                    .and_then(|sector| ExtendedProfile::parse(&sector, buttons, format))
                    .map(|profile| profile.summary(number));
                match line {
                    Ok(line) => reads.profiles.push(line),
                    Err(Error::Unreachable) => return Err(Error::Unreachable),
                    Err(error) => reads.errors.push(format!("profile {number}: {error}")),
                }
            }
        } else if (!self.info.writable_format || format == FORMAT_10) && self.sector_size() >= 16 {
            let size = self.sector_size();
            let user_sector = !self.factory_memory() && self.profile_count() >= 1;
            let rom_sector = self.info.onboard.rom_profile_count >= 1;
            let mut read_opt = |sector: u16| -> Result<()> {
                match self.dev.read_sector(sector, size) {
                    Ok(_) => Ok(()),
                    Err(Error::Unreachable) => Err(Error::Unreachable),
                    Err(Error::Hidpp(_) | Error::Protocol(_)) => Ok(()),
                    Err(e) => Err(e),
                }
            };
            if user_sector {
                read_opt(1)?;
            }
            if rom_sector {
                read_opt(ROM_SECTOR_BASE + 1)?;
            }
        }
        // A profile holds its polling interval in milliseconds. A mouse without 0x8060 gives its rates through 0x8061
        // only (the G502 X PLUS of issue #490): those of the cable that are whole milliseconds, so that a profile of
        // a format PeriHub writes can be saved. One choice is saved for both connections, so both must have it.
        if self.info.report_rates_ms.is_empty() && self.info.writable_format {
            let wireless = &reads.rates_wireless_hz;
            let shared = reads
                .rates_wired_hz
                .iter()
                .filter(|&&hz| (1..=1000).contains(&hz) && (wireless.is_empty() || wireless.contains(&hz)));
            self.info.report_rates_ms = shared.rev().map(|hz| (1000 / hz) as u8).collect();
        }
        self.info.extended = (!reads.is_empty()).then_some(reads);
        Ok(())
    }

    /// One profile sector as the page shows it: the layout depends on the memory format.
    fn parse_profile(&self, sector: &[u8]) -> Result<ProfileSettings> {
        let buttons = self.info.onboard.button_count as usize;
        if ExtendedProfile::is_format(self.info.onboard.profile_format) {
            Ok(ExtendedProfile::parse(sector, buttons, self.info.onboard.profile_format)?
                .settings(self.info.over_radio()))
        } else if self.info.onboard.profile_format == FORMAT_10 {
            ProfileSettings::parse_format10(sector, buttons, self.info.over_radio())
        } else {
            ProfileSettings::parse(sector, buttons)
        }
    }

    /// The DPI level in use. A mouse PeriHub only reads can answer this with an error (the
    /// onboard profiles of a PRO X 2 are not in use while another program controls it).
    fn active_dpi_index(&mut self) -> Result<u8> {
        match self.dev.active_dpi_index() {
            Err(Error::Hidpp(_)) if !self.info.verified => Ok(0),
            other => other,
        }
    }

    /// Set while another program controls the mouse; read by the manager for the status.
    pub fn host_mode_flag(&self) -> Arc<AtomicBool> {
        self.host_mode.clone()
    }

    /// Enabled profile flags (`1..=profile_count`); read by the manager for the status.
    pub fn enabled_profiles_flag(&self) -> Arc<Mutex<Vec<bool>>> {
        self.enabled_profiles_state.clone()
    }

    fn sync_enabled_profiles(&mut self, enabled: &[bool]) {
        self.info.enabled_profiles = enabled.to_vec();
        *self.enabled_profiles_state.lock().unwrap() = enabled.to_vec();
    }

    /// Reads the mouse's mode and acts on it (see [`mode_action`]). G HUB, for example, takes the
    /// mouse when it starts and after every wake-up.
    fn check_mode(&mut self) -> Result<()> {
        self.last_mode_check = Instant::now();
        let mode = self.dev.onboard_mode()?;
        // Processes are listed only when the mouse is not in its onboard mode.
        let conflict_running = mode != ONBOARD_MODE && !conflicts::running().is_empty();
        let host_mode = match mode_action(mode, self.info.switches_back, conflict_running) {
            ModeAction::Fine => false,
            ModeAction::Report => true,
            // Read-only mode: the mouse stays as it is, and the interface says another program has it.
            ModeAction::SwitchBack if crate::writes::read_only() => true,
            ModeAction::SwitchBack => {
                log::info!("the mouse was left under software control: switching back to its onboard profiles");
                // The program that had it may have changed the profile list.
                self.list_checked = None;
                self.dev.set_onboard_mode(ONBOARD_MODE)?;
                // After a wake-up the G502 HERO came back with no active profile (0).
                let active = self.dev.active_profile()?;
                if !(1..=self.profile_count()).contains(&active) {
                    self.select_profile(self.last_profile)?;
                }
                false
            }
        };
        if self.host_mode.swap(host_mode, Ordering::SeqCst) != host_mode {
            log::info!("mouse under the control of another program: {host_mode}");
            // The other program may change the memory: it is read again.
            self.memory = None;
            self.list_checked = None;
        }
        Ok(())
    }

    fn sector_size(&self) -> u16 {
        self.info.onboard.sector_size
    }

    fn profile_count(&self) -> u8 {
        self.info.onboard.profile_count
    }

    fn check_number(&self, number: u8) -> Result<()> {
        if (1..=self.profile_count()).contains(&number) {
            Ok(())
        } else {
            Err(Error::Invalid(format!("profile {number}")))
        }
    }

    fn check_writable(&self) -> Result<()> {
        crate::writes::refuse_if_read_only()?;
        if self.info.writable {
            Ok(())
        } else if self.info.bluetooth.is_some() {
            Err(Error::Invalid(BLUETOOTH_READ_ONLY.into()))
        } else {
            Err(Error::Invalid("saving is not supported on this mouse model yet".into()))
        }
    }

    /// Refuses a new save while an earlier experimental save has not been undone yet, so its
    /// `pending-undo` mark and backup are never overwritten.
    fn check_no_pending_undo(&self) -> Result<()> {
        if self.info.pending_undo {
            return Err(Error::Invalid(
                "nothing was saved: an earlier save has not been undone yet. Restore its backup or reconnect the mouse before saving again"
                    .into(),
            ));
        }
        Ok(())
    }

    /// Changes that stay in the mouse's RAM (active profile, DPI level, previews): a tested mouse,
    /// or one with experimental saves.
    fn check_controllable(&self) -> Result<()> {
        crate::writes::refuse_if_read_only()?;
        if self.info.verified || self.info.experimental {
            Ok(())
        } else if self.info.bluetooth.is_some() {
            Err(Error::Invalid(BLUETOOTH_READ_ONLY.into()))
        } else {
            Err(Error::Invalid("PeriHub only reads this mouse: its memory format is not one it can write yet".into()))
        }
    }

    /// The list of enabled profiles (sector 0) is written only on tested mice: on an experimental
    /// one a list that went wrong could not be put back with the usual undo.
    fn check_tested(&self) -> Result<()> {
        // Experimental saves (an untested memory, or through the receiver) leave the list alone.
        if self.info.verified && !self.info.experimental {
            Ok(())
        } else {
            Err(Error::Invalid("enabling or disabling profiles needs a tested memory format".into()))
        }
    }

    /// The profile list (sector 0), if the mouse has a valid one of its own. Otherwise
    /// [`Self::list`] says why not:
    /// - a blank sector means that nothing was ever saved to the mouse, which uses its factory
    ///   profiles (libratbag reads a list without a valid CRC that way, Solaar one that starts
    ///   with four blank bytes: PeriHub wants both). Some mice, the G305 for one, refuse to read
    ///   the sector at all then;
    /// - anything else without a valid CRC is a damaged list, which is never taken for a blank one:
    ///   creating a new list would replace profiles the mouse may be using.
    fn read_directory(&mut self) -> Result<Option<Vec<u8>>> {
        let (list, directory) = match self.dev.read_sector(0, self.sector_size()) {
            Ok(sector) if profile::crc_is_valid(&sector) => (ProfileList::Own, Some(sector)),
            Ok(sector) if profile::is_blank_directory(&sector) => (ProfileList::Factory, None),
            Ok(_) => (ProfileList::Damaged, None),
            Err(Error::Hidpp(HidppErrorCode(0x02))) => (ProfileList::Factory, None),
            Err(e) => return Err(e),
        };
        if list != self.list {
            log::info!("mouse profile list: {list:?}");
        }
        self.list = list;
        Ok(directory)
    }

    /// The mouse uses its factory profiles: it has no profile list of its own.
    fn factory_memory(&self) -> bool {
        self.list == ProfileList::Factory
    }

    /// Which profiles are enabled: what the mouse's list says, or without one the factory list
    /// (sector 0x0100). If no list can be read, every profile counts as enabled.
    fn enabled_profiles(&mut self, directory: Option<&[u8]>) -> Result<Vec<bool>> {
        let count = self.profile_count() as usize;
        if let Some(directory) = directory {
            return Ok(profile::parse_directory(directory, count));
        }
        if !self.factory_memory() {
            return Ok(vec![true; count]);
        }
        let factory = match self.dev.read_sector(ROM_SECTOR_BASE, self.sector_size()) {
            Ok(sector) => {
                profile::parse_factory_directory(&sector, count, self.info.onboard.rom_profile_count as usize)
            }
            Err(Error::Hidpp(_)) => None,
            Err(e) => return Err(e),
        };
        Ok(factory.unwrap_or_else(|| vec![true; count]))
    }

    /// How many profiles can be selected: all of them, or only the factory ones while the mouse
    /// has no profile list.
    fn selectable_profiles(&self) -> u8 {
        if self.factory_memory() {
            self.profile_count().min(self.info.onboard.rom_profile_count)
        } else {
            self.profile_count()
        }
    }

    /// Selects a profile where the mouse keeps the ones it uses: its own memory, or the factory
    /// profiles while it has no profile list.
    fn select_profile(&mut self, number: u8) -> Result<()> {
        self.dev.set_active_profile(self.factory_memory(), number)
    }

    /// Before a save, with the profile list just read. A damaged list is left alone. Creating the
    /// list of a mouse that has none is for tested mice: on an experimental one the save could not
    /// be undone, since the backup holds no list to put back.
    fn check_list_for_saving(&self) -> Result<()> {
        match self.list {
            ProfileList::Own => Ok(()),
            ProfileList::Factory if self.info.verified => Ok(()),
            ProfileList::Factory => Err(Error::Invalid(
                "nothing was saved: this mouse has never had profiles saved to its memory and uses its factory ones. \
                 PeriHub creates that first profile list only on mice whose memory format has been tested: save a \
                 profile once with Logitech G HUB (or Onboard Memory Manager), then try again"
                    .into(),
            )),
            ProfileList::Damaged => Err(Error::Invalid(
                "nothing was saved: the profile list in the mouse's memory is damaged (its checksum does not match), \
                 so PeriHub cannot tell which profiles the mouse uses. Restore a backup with Backups…, or save a \
                 profile once with Logitech G HUB (or Onboard Memory Manager). Please send a mouse test report too"
                    .into(),
            )),
        }
    }

    /// For a mouse without a profile list, or a profile about to be enabled: the factory copy of
    /// each of these profile sectors that holds no profile the mouse uses, so that the list never
    /// points to an empty sector. Without a list (`listed` false) that is whatever the sector holds.
    fn missing_profile_sectors(
        &mut self,
        numbers: impl Iterator<Item = u8>,
        listed: bool,
    ) -> Result<Vec<(u8, Vec<u8>)>> {
        let mut sectors = Vec::new();
        for number in numbers {
            let current = self.dev.read_sector(number as u16, self.sector_size())?;
            if listed && profile::crc_is_valid(&current) {
                continue;
            }
            let factory = self.read_factory_sector(number)?;
            if current != factory {
                sectors.push((number, factory));
            }
        }
        Ok(sectors)
    }

    /// After the mouse got its first profile list: from the factory profile it was using to the
    /// same profile in its own memory, or to `fallback` if that one is not enabled.
    fn adopt_own_profiles(&mut self, enabled: &[bool], fallback: u8) -> Result<()> {
        self.list = ProfileList::Own;
        let active = self.dev.active_profile()?;
        let usable = |n: u8| enabled.get((n as usize).wrapping_sub(1)).copied().unwrap_or(false);
        let target = if usable(active) {
            active
        } else if usable(fallback) {
            fallback
        } else {
            enabled.iter().position(|&on| on).map_or(fallback, |i| i as u8 + 1)
        };
        log::info!("the mouse had no profile list: created, switching to profile {target} of its own memory");
        match self.select_profile(target) {
            Ok(()) => {
                self.last_profile = target;
                self.previewing = false;
                Ok(())
            }
            // Everything is saved by now: a mouse that refuses the switch starts using its new
            // list when it is plugged in again, and the save must not be reported as failed.
            Err(Error::Hidpp(code)) => {
                log::warn!("the mouse refused to switch to its new profile list ({code:?})");
                Ok(())
            }
            Err(e) => Err(e),
        }
    }

    /// The profiles, and the active profile and DPI. The profiles are read again only after a change PeriHub sent,
    /// another program taking the mouse, or [`MEMORY_REUSE`]; the rest is read every time.
    pub fn state(&mut self) -> Result<MouseState> {
        let now = Instant::now();
        let changes = self.dev.changes();
        let kept = self
            .memory
            .as_ref()
            .filter(|m| m.changes == changes && now.duration_since(m.at) < MEMORY_REUSE)
            .map(|m| (m.profiles.clone(), m.macro_space));
        let (profiles, macro_space) = match kept {
            Some(kept) => kept,
            None => {
                self.memory = None;
                let (profiles, macro_space) = self.read_memory()?;
                self.memory = Some(MemoryRead { at: now, changes, profiles: profiles.clone(), macro_space });
                (profiles, macro_space)
            }
        };
        Ok(MouseState {
            active_profile: self.read_active_profile()?,
            active_dpi_index: self.active_dpi_index()?,
            current_dpi: self.dev.current_dpi()?,
            profiles,
            macro_space,
            profile_list: self.list,
        })
    }

    /// Every profile in the mouse's memory, and the macro space left, in bytes.
    fn read_memory(&mut self) -> Result<(Vec<MouseProfile>, u32)> {
        let directory = self.read_directory()?;
        let enabled = self.enabled_profiles(directory.as_deref())?;
        self.sync_enabled_profiles(&enabled);
        self.list_checked = Some(Instant::now());
        let mut profiles = Vec::new();
        let mut macro_sectors = HashMap::new();
        let mut used = self.reserved_sectors(directory.as_deref());
        for number in 1..=self.profile_count() {
            let sector = self.read_profile_sector(number)?;
            let mut settings = self.parse_profile(&sector)?;
            self.read_macros(&mut settings, &mut macro_sectors)?;
            for (s, o) in settings.macro_addresses() {
                // Only for the space shown: a save that needs room for a macro is stricter (see `place_macros`).
                used.extend(self.macro_sectors(&mut macro_sectors, s, o)?.unwrap_or_else(|| vec![s]));
            }
            profiles.push(MouseProfile { number, enabled: enabled[number as usize - 1], settings });
        }
        let free = (self.profile_count() + 1..self.info.onboard.sector_count).filter(|s| !used.contains(s)).count();
        Ok((profiles, free as u32 * (self.sector_size() as u32 - 2)))
    }

    /// The directory and the profile sectors, by number and as the directory lists them:
    /// macros never go there.
    fn reserved_sectors(&self, directory: Option<&[u8]>) -> HashSet<u8> {
        let mut reserved: HashSet<u8> = (0..=self.profile_count()).collect();
        if let Some(directory) = directory {
            let listed = profile::directory_sectors(directory, self.profile_count() as usize);
            reserved.extend(listed.into_iter().filter_map(|s| u8::try_from(s).ok()));
        }
        reserved
    }

    /// The profile as the mouse uses it: its sector in the mouse's memory, or the factory profile
    /// if that sector was never written (invalid CRC) or the mouse has no profile list at all (a
    /// sector left there by an older list is not in use). Goes by the list as last read.
    fn read_profile_sector(&mut self, number: u8) -> Result<Vec<u8>> {
        if !self.factory_memory() {
            let sector = self.dev.read_sector(number as u16, self.sector_size())?;
            if profile::crc_is_valid(&sector) {
                return Ok(sector);
            }
        }
        self.read_factory_sector(number)
    }

    /// Reads a sector through `cache`, since profiles can share macro sectors.
    fn read_cached(&mut self, cache: &mut HashMap<u16, Vec<u8>>, id: u16) -> Result<Vec<u8>> {
        if let Some(data) = cache.get(&id) {
            return Ok(data.clone());
        }
        let data = self.dev.read_sector(id, self.sector_size())?;
        cache.insert(id, data.clone());
        Ok(data)
    }

    /// Reads the macro at `sector`/`offset`. `None` if PeriHub cannot read it; errors talking to
    /// the mouse are returned.
    fn read_macro(&mut self, cache: &mut HashMap<u16, Vec<u8>>, sector: u8, offset: u16) -> Result<Option<Macro>> {
        match macros::parse(|id| self.read_cached(cache, id), sector, offset) {
            Ok(content) => Ok(Some(content)),
            Err(e) if e.is_no_answer() => Err(e),
            Err(e) => {
                log::warn!("macro at sector {sector:#04x} offset {offset:#06x}: {e}");
                Ok(None)
            }
        }
    }

    /// Sectors used by the macro at `sector`/`offset`. `None` if its commands cannot be followed to the end, so
    /// that it may use others than the one it starts in; errors talking to the mouse are returned.
    fn macro_sectors(&mut self, cache: &mut HashMap<u16, Vec<u8>>, sector: u8, offset: u16) -> Result<Option<Vec<u8>>> {
        match macros::sectors_used(|id| self.read_cached(cache, id), sector, offset) {
            Ok(sectors) => Ok(Some(sectors)),
            Err(e) if e.is_no_answer() => Err(e),
            Err(_) => Ok(None),
        }
    }

    /// Fills in the content of the macros bound to the profile's buttons.
    fn read_macros(&mut self, settings: &mut ProfileSettings, cache: &mut HashMap<u16, Vec<u8>>) -> Result<()> {
        for action in settings.buttons.iter_mut().chain(settings.gshift_buttons.iter_mut()) {
            if let ButtonAction::Macro { sector, offset, content } = action {
                *content = self.read_macro(cache, *sector, *offset)?;
            }
        }
        Ok(())
    }

    /// Gives every macro of the profile being saved an address. A macro whose content is already in
    /// the mouse, on any button of any profile, uses that copy; the others are packed into sectors
    /// that no profile uses, returned to be written before the profile. Sectors in use, including
    /// those of the macros this save replaces, are never overwritten: if writing stops halfway,
    /// every profile still points to intact macros. Replaced macros free their sectors for the
    /// next save. While a macro in the mouse cannot be followed to its end, no sector is known to be
    /// free and new macros are refused. In format 10 a macro over two sectors has no report on any connection (issue
    /// #490), so over the radio a new one stays in one sector, or is refused if it is longer.
    fn place_macros(&mut self, settings: &mut ProfileSettings) -> Result<Vec<(u8, Vec<u8>)>> {
        let buttons = self.info.onboard.button_count as usize;
        let mut cache = HashMap::new();
        let directory = self.read_directory()?;
        let mut used = self.reserved_sectors(directory.as_deref());
        // Macros in the mouse now.
        let mut existing = Vec::new();
        // The profile of a macro whose sectors are not all known.
        let mut unknown = None;
        for n in 1..=self.profile_count() {
            let sector = self.read_profile_sector(n)?;
            for (s, o) in ProfileSettings::parse(&sector, buttons)?.macro_addresses() {
                match self.macro_sectors(&mut cache, s, o)? {
                    Some(sectors) => used.extend(sectors),
                    None => unknown = Some(n),
                }
                if !existing.iter().any(|(address, _)| *address == (s, o)) {
                    let content = self.read_macro(&mut cache, s, o)?;
                    existing.push(((s, o), content));
                }
            }
        }
        // Macros of this profile that are new or changed, and whether one replaces a macro whose
        // sectors stay in use until this save is finished.
        let mut new = Vec::new();
        let mut replaces = false;
        for action in settings.buttons.iter_mut().chain(settings.gshift_buttons.iter_mut()) {
            let ButtonAction::Macro { sector, offset, content } = action else { continue };
            let current = existing.iter().find(|(address, _)| *address == (*sector, *offset));
            match (content, current) {
                // Unchanged, or one PeriHub cannot read (it is kept byte for byte).
                (Some(content), Some((_, Some(old)))) if content == old => {}
                (None, Some(_)) => {}
                (None, None) => {
                    return Err(Error::Invalid("a button points to a macro that is not in the mouse".into()));
                }
                (Some(content), _) => {
                    content.validate()?;
                    // One key too many and the mouse can leave a key pressed.
                    content.limit_held_keys();
                    // The same macro on another button or profile is shared, not written twice.
                    match existing.iter().find(|(_, old)| old.as_ref() == Some(&*content)) {
                        Some((address, _)) => (*sector, *offset) = *address,
                        None => {
                            replaces |= current.is_some();
                            new.push(action)
                        }
                    }
                }
            }
        }
        if new.is_empty() {
            return Ok(Vec::new());
        }
        if let Some(n) = unknown {
            return Err(Error::Invalid(format!(
                "profile {n} has a macro that PeriHub cannot read to its end, so it cannot tell which memory is free for a new macro. Nothing was saved. Give the button with that macro another function and save, then add the new macro"
            )));
        }
        let one_sector = self.info.onboard.profile_format == FORMAT_10 && self.info.over_radio();
        let most = self.sector_size() as usize - 2;
        let too_long =
            |a: &&mut ButtonAction| matches!(a, ButtonAction::Macro { content: Some(m), .. } if m.size() > most);
        if one_sector && new.iter().any(too_long) {
            return Err(Error::Invalid(format!(
                "a new macro is longer than {most} bytes, and in this memory format nobody has tried one that long through a receiver yet. Nothing was saved. Make the macro shorter, or connect the USB cable to save it"
            )));
        }
        let free = (self.profile_count() + 1..self.info.onboard.sector_count).filter(|s| !used.contains(s));
        let mut packer = Packer::new(free, self.sector_size());
        let mut placed: Vec<(Macro, (u8, u16))> = Vec::new();
        for action in new {
            let ButtonAction::Macro { sector, offset, content: Some(content) } = action else { unreachable!() };
            // The same macro on two buttons is written once.
            let address = match placed.iter().find(|(m, _)| m == content) {
                Some((_, address)) => *address,
                None => {
                    let address = if one_sector { packer.place_in_one_sector(content) } else { packer.place(content) };
                    let address = address.map_err(|e| {
                        if !replaces {
                            return e;
                        }
                        Error::Invalid("the mouse has no room for the changed macro next to the one it replaces, which is kept until the save is finished. Nothing was saved. Export the macro to a file, give its button another function and save, then import the macro and save again".into())
                    })?;
                    placed.push((content.clone(), address));
                    address
                }
            };
            (*sector, *offset) = address;
        }
        let mut sectors = packer.finish();
        for (_, data) in &mut sectors {
            profile::write_crc(data);
        }
        Ok(sectors)
    }

    fn read_factory_sector(&mut self, number: u8) -> Result<Vec<u8>> {
        let rom = if number <= self.info.onboard.rom_profile_count { number } else { 1 };
        let mut sector = self.dev.read_sector(ROM_SECTOR_BASE + rom as u16, self.sector_size())?;
        profile::write_crc(&mut sector);
        Ok(sector)
    }

    /// Reads every sector of the mouse's memory (`0..sector_count`) for backing up or comparing before
    /// a restore.
    ///
    /// On some mice — observed on a G305 in issue #363 (`sector_count = 6`, 1 profile) — an unwritten
    /// macro sector answers a read with HID++ `invalid argument (0x02)`, the same way the G305 answers
    /// an unwritten profile list. A macro sector that is not the directory, not a profile sector, and
    /// not referenced by any profile's macros may safely be recorded as blank (`0xFF`), which
    /// [`restore_order`] already skips instead of writing back. Every directory, profile, and
    /// referenced macro sector — and any other error on any sector — still fails the read.
    fn read_memory_sectors(&mut self, action: &str) -> Result<Vec<Vec<u8>>> {
        let count = self.info.onboard.sector_count as usize;
        let size = self.sector_size();
        let profile_count = self.profile_count() as usize;
        let buttons = self.info.onboard.button_count as usize;

        let mut sectors: Vec<Option<Vec<u8>>> = vec![None; count];
        let strict_end = (profile_count + 1).min(count);
        for (idx, slot) in sectors.iter_mut().enumerate().take(strict_end) {
            let sector = idx as u16;
            let data = self
                .dev
                .read_sector(sector, size)
                .map_err(|e| save_read_error(e, &format!("{action} sector {sector}")))?;
            *slot = Some(data);
        }

        let mut required: HashSet<u16> = (0..strict_end as u16).collect();
        if let Some(dir) = sectors.first().and_then(|s| s.as_deref())
            && profile::crc_is_valid(dir)
        {
            for addr in profile::directory_sectors(dir, profile_count) {
                if (addr as usize) < count {
                    required.insert(addr);
                }
            }
        }
        for &sector in &required {
            let slot = &mut sectors[sector as usize];
            if slot.is_none() {
                let data = self
                    .dev
                    .read_sector(sector, size)
                    .map_err(|e| save_read_error(e, &format!("{action} sector {sector}")))?;
                *slot = Some(data);
            }
        }

        // Only treat unreferenced macro sectors answering 0x02 as blank if every valid-CRC profile
        // parsed cleanly, so a profile we could not parse never hides a macro reference.
        let mut all_profiles_parsed = true;
        let mut cache: HashMap<u16, Vec<u8>> = HashMap::new();
        for (idx, data) in sectors.iter().enumerate() {
            let sector = idx as u16;
            if sector == 0 || !required.contains(&sector) {
                continue;
            }
            let Some(raw) = data.as_deref() else { continue };
            if !profile::crc_is_valid(raw) {
                continue;
            }
            match ProfileSettings::parse(raw, buttons) {
                Ok(settings) => {
                    for (macro_sector, offset) in settings.macro_addresses() {
                        required.insert(macro_sector as u16);
                        let mut failed_sector = macro_sector as u16;
                        match macros::sectors_used(
                            |id| {
                                required.insert(id);
                                failed_sector = id;
                                self.read_cached(&mut cache, id)
                            },
                            macro_sector,
                            offset,
                        ) {
                            Ok(used) => {
                                for s in used {
                                    required.insert(s as u16);
                                }
                            }
                            Err(e) if matches!(e, Error::Hidpp(_)) || e.is_no_answer() => {
                                return Err(save_read_error(e, &format!("{action} sector {failed_sector}")));
                            }
                            Err(_) => {}
                        }
                    }
                }
                Err(_) => all_profiles_parsed = false,
            }
        }

        let mut out = Vec::with_capacity(count);
        for (idx, existing) in sectors.into_iter().enumerate() {
            let sector = idx as u16;
            let data = if let Some(data) = existing {
                data
            } else if let Some(cached) = cache.remove(&sector) {
                cached
            } else {
                match self.dev.read_sector(sector, size) {
                    Ok(data) => data,
                    Err(Error::Hidpp(HidppErrorCode(0x02))) if all_profiles_parsed && !required.contains(&sector) => {
                        log::info!(
                            "{action}: unreferenced macro sector {sector} answered invalid argument (0x02); treating as blank"
                        );
                        vec![0xFF; size as usize]
                    }
                    Err(e) => return Err(save_read_error(e, &format!("{action} sector {sector}"))),
                }
            };
            out.push(data);
        }
        Ok(out)
    }

    /// Saves every sector to a backup and returns its id and the sectors.
    fn backup_all(&mut self, label: &str) -> Result<(String, Vec<Vec<u8>>)> {
        let sectors = self.read_memory_sectors("backing up")?;
        let files: Vec<(String, Vec<u8>)> =
            sectors.into_iter().enumerate().map(|(sector, data)| (format!("sector_{sector:04x}.bin"), data)).collect();
        let refs: Vec<(&str, &[u8])> = files.iter().map(|(n, d)| (n.as_str(), d.as_slice())).collect();
        let dir = write_backup(&self.model.backup_dir(), label, &refs)?;
        // The folder name only: the full path would put the user's name in the log file.
        let id = dir.file_name().unwrap_or_default().to_string_lossy().into_owned();
        log::info!("mouse backup saved: {id}");
        Ok((id, files.into_iter().map(|(_, data)| data).collect()))
    }

    fn write_verified(&mut self, sector: u16, data: &[u8]) -> Result<()> {
        // The list of enabled profiles may change: App profiles read it again before their next switch.
        self.list_checked = None;
        self.dev.write_sector(sector, data, &self.info.onboard)?;
        let back = self.dev.read_sector(sector, self.sector_size())?;
        if back != data {
            // Not the folder: it holds the user's name, and this text goes to the interface and into reports.
            return Err(Error::Protocol(format!(
                "sector {sector:#06x} read back differs from what was written (the backup from before is in Backups…)"
            )));
        }
        Ok(())
    }

    /// Reloads the active profile after it was written. On the G502 HERO a written profile already
    /// takes effect (DPI and polling, verified on 2026-11-05); the reload also drops any preview.
    fn reload_if_active(&mut self, number: u8) -> Result<()> {
        if self.dev.active_profile()? == number {
            self.reload_active()?;
        }
        Ok(())
    }

    /// Goes back to the saved settings of the active profile, dropping DPI and LED previews (RAM only).
    fn reload_active(&mut self) -> Result<()> {
        let active = self.dev.active_profile()?;
        let directory = self.read_directory()?;
        let enabled = self.enabled_profiles(directory.as_deref())?;
        match reload_method(active, &enabled[..self.selectable_profiles() as usize]) {
            Reload::Through(other) => {
                self.select_profile(other)?;
                self.select_profile(active)?;
            }
            Reload::ModeSwitch => {
                let level = self.dev.active_dpi_index()?;
                self.dev.set_onboard_mode(HOST_MODE)?;
                self.dev.set_onboard_mode(ONBOARD_MODE)?;
                self.dev.set_active_dpi_index(level)?;
            }
            Reload::Stay => {
                log::info!("no other enabled profile to reload profile {active} through: left as it is");
                return Ok(());
            }
        }
        self.previewing = false;
        Ok(())
    }

    /// After every sector of a save or restore was written and read back. Loading the new settings
    /// by switching profiles is a convenience: a mouse that refuses the switch keeps what was written,
    /// so the save is not reported as failed, and an experimental one is not undone (issue #34).
    fn reload_after_writing(&mut self, reload: Result<()>) -> Result<()> {
        match reload {
            // Only while the mouse is still in onboard mode: a single-profile mouse refusing to go
            // back from host mode must not be reported as saved.
            Err(Error::Hidpp(code)) if matches!(self.dev.onboard_mode(), Ok(ONBOARD_MODE)) => {
                log::warn!(
                    "the mouse refused to load the profile again after a write ({code:?}): the memory is written"
                );
                Ok(())
            }
            other => other,
        }
    }

    /// Raw read of a sector (diagnostics).
    pub fn read_raw_sector(&mut self, sector: u16) -> Result<Vec<u8>> {
        self.dev.read_sector(sector, self.sector_size())
    }

    /// Cancels DPI and LED previews by going back to the saved settings.
    pub fn revert_preview(&mut self) -> Result<()> {
        self.reload_active()?;
        if self.previewing {
            return Err(Error::Invalid(
                "the preview stays until the mouse changes DPI level or is unplugged: PeriHub cancels it by switching \
                 to another enabled profile and back, and this mouse has none"
                    .into(),
            ));
        }
        Ok(())
    }

    /// Cancels a preview left by an interface that went away.
    pub fn revert_preview_if_any(&mut self) -> Result<()> {
        if self.previewing { self.revert_preview() } else { Ok(()) }
    }

    pub fn save_profile(&mut self, number: u8, settings: &ProfileSettings) -> Result<MouseState> {
        self.check_writable()?;
        self.check_no_pending_undo()?;
        self.check_number(number)?;
        let caps = &self.info.dpi;
        // #363: a G305 can advertise only 8 ms while its own profile still contains 1 ms.
        // Validate the draft now, then verify the exception against the destination before saving.
        let keep_g305_rate = self.model.product_id == 0x4074
            && self.info.receiver
            && self.info.report_rates_ms == [8]
            && settings.report_rate_ms == 1;
        let rates = if keep_g305_rate { &[1, 8][..] } else { &self.info.report_rates_ms };
        settings.validate(self.info.onboard.button_count as usize, caps.min, caps.max, rates)?;
        if caps.step > 0 && settings.dpi_levels.iter().any(|d| !(d - caps.min).is_multiple_of(caps.step)) {
            return Err(Error::Invalid(format!("DPI values must be multiples of {}", caps.step)));
        }
        // A mouse nothing was ever saved to has no profile list: the save creates it, with the
        // factory copy of every other profile, so the mouse goes on as before except for this one.
        let listed = self.read_directory()?.is_some();
        self.check_list_for_saving()?;
        let mut sector = if keep_g305_rate {
            // A blank or damaged destination must not inherit the factory profile's rate.
            let raw = self
                .dev
                .read_sector(number.into(), self.sector_size())
                .map_err(|e| save_read_error(e, "reading the destination profile"))?;
            if !listed
                || !profile::crc_is_valid(&raw)
                || ProfileSettings::parse(&raw, self.info.onboard.button_count as usize)?.report_rate_ms != 1
            {
                return Err(Error::Invalid("polling interval 1 ms".into()));
            }
            raw
        } else {
            self.read_profile_sector(number).map_err(|e| save_read_error(e, "reading the destination profile"))?
        };
        // Not on a model tested as a whole, unless its firmware moved to a memory nobody has saved to.
        if !(self.model.verified && self.info.verified) {
            self.check_led_slots(&sector, settings)?;
        }
        self.check_listed_dpi(&sector, settings)?;
        let mut settings = settings.clone();
        let macro_sectors =
            self.place_macros(&mut settings).map_err(|e| save_read_error(e, "reading profiles and macros"))?;
        if self.info.onboard.profile_format == FORMAT_10 {
            settings.apply_format10(&mut sector, self.info.over_radio())?;
        } else {
            settings.apply(&mut sector)?;
        }
        let (others, new_list) = if listed {
            (Vec::new(), None)
        } else {
            let others = self.missing_profile_sectors((1..=self.profile_count()).filter(|&n| n != number), false)?;
            let enabled = self.enabled_profiles(None)?;
            (others, Some((profile::build_directory(&enabled, self.sector_size() as usize), enabled)))
        };
        self.backup_before_writing(&format!("profile{number}"))?;
        let written = (|| {
            // Macros first: if writing stops halfway, the profile still points to the old ones.
            for (id, data) in &macro_sectors {
                self.write_verified(*id as u16, data)?;
            }
            for (id, data) in &others {
                self.write_verified(*id as u16, data)?;
            }
            self.write_verified(number as u16, &sector)?;
            match &new_list {
                // The list last: until it is there, the mouse keeps using its factory profiles.
                Some((directory, enabled)) => {
                    self.write_verified(0, directory)?;
                    self.adopt_own_profiles(enabled, number)
                }
                None => {
                    let reload = self.reload_if_active(number);
                    self.reload_after_writing(reload)
                }
            }
        })();
        self.after_writing(written)?;
        self.saved_state()
    }

    /// The state to answer a save with: the time to keep it starts now.
    fn saved_state(&mut self) -> Result<MouseState> {
        let state = self.state()?;
        self.undo.written();
        Ok(state)
    }

    pub fn restore_factory_profile(&mut self, number: u8) -> Result<MouseState> {
        self.check_writable()?;
        self.check_no_pending_undo()?;
        self.check_number(number)?;
        // Without a profile list the mouse already uses its factory profiles.
        self.read_directory()?;
        if self.factory_memory() {
            return self.state();
        }
        self.check_list_for_saving()?;
        let sector = self.read_factory_sector(number)?;
        self.backup_before_writing(&format!("factory{number}"))?;
        let written = (|| {
            self.write_verified(number as u16, &sector)?;
            let reload = self.reload_if_active(number);
            self.reload_after_writing(reload)
        })();
        self.after_writing(written)?;
        self.saved_state()
    }

    /// Backs up the memory before a save. On an experimental mouse the backup must be one PeriHub can
    /// put back, and the undo is armed before the first write, so that a save that stops halfway
    /// is undone too, also if PeriHub is closed or the mouse unplugged (see [`Self::finish_pending_undo`]).
    fn backup_before_writing(&mut self, label: &str) -> Result<()> {
        if self.info.over_radio() {
            self.check_battery_for_radio_save()?;
        }
        let (id, sectors) = self.backup_all(label)?;
        if !self.info.experimental {
            return Ok(());
        }
        check_backup(&sectors, &self.info.onboard).map_err(|e| {
            Error::Invalid(format!("nothing was saved: PeriHub could not undo a save on this mouse ({e})"))
        })?;
        self.undo.arm(id, &[])
    }

    /// On an experimental mouse a failed save is undone at once.
    fn after_writing(&mut self, written: Result<()>) -> Result<()> {
        let Err(error) = written else { return Ok(()) };
        if !self.info.experimental {
            return Err(error);
        }
        match self.undo_last_write() {
            Ok(_) => Err(Error::Protocol(format!("{error}. The backup was put back."))),
            // The mouse fell asleep, went out of range or was turned off in the middle of the save (over Bluetooth
            // or through the receiver): the mark of the save that was not kept stays, and the backup goes back
            // by itself as soon as the mouse answers again (see [`Self::finish_pending_undo`]).
            Err(Error::Unreachable | Error::Hid(_)) if self.undo.mark_path().exists() => {
                self.info.pending_undo = true;
                Err(Error::Protocol(format!(
                    "{error}. The mouse stopped answering in the middle of the save, so the backup could not be put back \
                     yet: wake the mouse up and keep it close, and PeriHub puts the backup back by itself as soon as it \
                     answers again (or use Backups… then)."
                )))
            }
            Err(undo) => {
                if self.undo.mark_path().exists() {
                    self.info.pending_undo = true;
                }
                Err(Error::Protocol(format!(
                    "{error}. Putting the backup back failed too ({undo}): try Backups…, or Logitech G HUB."
                )))
            }
        }
    }

    /// Through the receiver or over Bluetooth: a battery that is nearly empty and not charging stops the save.
    fn check_battery_for_radio_save(&mut self) -> Result<()> {
        let battery = match self.dev.battery() {
            Ok(battery) => battery,
            Err(e @ (Error::Hid(_) | Error::Unreachable)) => return Err(e),
            Err(_) => None,
        };
        match battery {
            Some(b) if b.state == BatteryState::Discharging && b.percent < MIN_BATTERY_FOR_RADIO_SAVE => {
                Err(Error::Invalid(format!(
                    "nothing was saved: the battery is at {}%. Charge the mouse (or change its battery), and save again",
                    b.percent
                )))
            }
            _ => Ok(()),
        }
    }

    /// File that marks an experimental save that was neither kept nor undone yet.
    #[cfg(test)]
    fn pending_undo_path(&self) -> std::path::PathBuf {
        self.undo.mark_path()
    }

    /// The user checked the mouse after an experimental save and keeps the changes. `false`: too late, the save was
    /// undone already (see [`Undo::keep`]).
    pub fn keep_changes(&mut self) -> bool {
        self.undo.keep()
    }

    /// When the mouse is opened: a save that was neither kept nor undone (PeriHub closed, mouse
    /// unplugged during the countdown) is undone now, if the mouse can be written to.
    fn finish_pending_undo(&mut self) {
        match self.undo.on_open(self.info.writable, &self.info.model) {
            Opened::Nothing => {}
            Opened::Waits => self.info.pending_undo = true,
            Opened::Undo(_) => {
                if let Err(e) = self.undo_last_write() {
                    log::warn!("undo failed: {e}");
                    if self.undo.mark_path().exists() {
                        self.info.pending_undo = true;
                    }
                }
            }
        }
    }

    /// On a model not tested as a whole, LED slots that are not the slot of one of the mouse's zones keep
    /// their bytes: PeriHub only knows what they mean on the G502 HERO.
    fn check_led_slots(&self, sector: &[u8], settings: &ProfileSettings) -> Result<()> {
        let current = self.parse_profile(sector)?;
        let zones: Vec<u8> = self.info.led_zones.iter().filter_map(|z| z.slot).collect();
        if unknown_led_slots_changed(&current, settings, &zones) {
            return Err(Error::Invalid("this mouse has no such LED zone".into()));
        }
        Ok(())
    }

    /// On a mouse that gives its DPI values as a list (no single step), a level must be one of them, or one the
    /// profile already holds.
    fn check_listed_dpi(&self, sector: &[u8], settings: &ProfileSettings) -> Result<()> {
        let listed = &self.info.dpi.list;
        if listed.is_empty() {
            return Ok(());
        }
        let current = ProfileSettings::parse(sector, self.info.onboard.button_count as usize)?.dpi_levels;
        match settings.dpi_levels.iter().find(|&dpi| !listed.contains(dpi) && !current.contains(dpi)) {
            Some(dpi) => Err(Error::Invalid(format!("{dpi} DPI is not one of the values this mouse offers"))),
            None => Ok(()),
        }
    }

    /// Puts back the memory saved before the last write: the "Keep these changes?" countdown on an
    /// experimental mouse calls this when it is not confirmed.
    pub fn undo_last_write(&mut self) -> Result<MouseRestore> {
        let id = self.undo.begin()?;
        let restore = self.restore_backup(&id)?;
        self.undo.done();
        self.info.pending_undo = false;
        log::info!("last write undone: backup {id} put back");
        Ok(restore)
    }

    /// The backups saved for this mouse model, newest first.
    pub fn backups(&self) -> Vec<BackupEntry> {
        config::list_backups(&self.model.backup_dir())
    }

    /// Writes back the memory saved in a backup, after backing up the current one. Only sectors that
    /// differ are written, each one read back and compared.
    pub fn restore_backup(&mut self, id: &str) -> Result<MouseRestore> {
        self.check_writable()?;
        let onboard = self.info.onboard.clone();
        let device = self.model.backup_dir();
        let backup = (0..onboard.sector_count as u16)
            .map(|sector| config::read_backup_file(&device, id, &format!("sector_{sector:04x}.bin")))
            .collect::<Result<Vec<_>>>()?;
        check_backup(&backup, &onboard)?;
        let current = self.read_memory_sectors("reading current memory")?;
        let order = restore_order(&current, &backup, onboard.profile_count as usize);
        if order.contains(&0) {
            self.check_tested()?;
        }
        if !order.is_empty() {
            if self.info.over_radio() {
                self.check_battery_for_radio_save()?;
            }
            self.backup_all("restore")?;
            for &sector in &order {
                self.write_verified(sector, &backup[sector as usize])?;
            }
            let enabled = profile::parse_directory(&backup[0], onboard.profile_count as usize);
            let reload = match profile_after_restore(self.dev.active_profile()?, &enabled) {
                Some(other) => {
                    self.list = ProfileList::Own;
                    self.select_profile(other).map(|()| self.previewing = false)
                }
                None => self.reload_active(),
            };
            self.reload_after_writing(reload)?;
            log::info!("mouse backup restored: {id}, sectors {order:?}");
        }
        let profiles =
            order.iter().filter(|&&s| (1..=onboard.profile_count as u16).contains(&s)).map(|&s| s as u8).collect();
        Ok(MouseRestore {
            state: self.state()?,
            profiles,
            macros: order.iter().any(|&s| s > onboard.profile_count as u16),
            directory: order.contains(&0),
        })
    }

    pub fn set_profile_enabled(&mut self, number: u8, enabled: bool) -> Result<MouseState> {
        self.check_writable()?;
        self.check_tested()?;
        self.check_number(number)?;
        let listed = self.read_directory()?.is_some();
        self.check_list_for_saving()?;
        let mut flags = self.state()?.profiles.iter().map(|p| p.enabled).collect::<Vec<_>>();
        flags[number as usize - 1] = enabled;
        if !flags.iter().any(|&f| f) {
            return Err(Error::Invalid("at least one profile must stay enabled".into()));
        }
        // The list must not point to a sector that holds no profile: a profile that was never
        // saved gets its factory copy first. Without a list yet, that is every profile.
        let missing = if !listed {
            self.missing_profile_sectors(1..=self.profile_count(), false)?
        } else if enabled {
            self.missing_profile_sectors(std::iter::once(number), true)?
        } else {
            Vec::new()
        };
        let directory = profile::build_directory(&flags, self.sector_size() as usize);
        self.backup_all("directory")?;
        for (id, data) in &missing {
            self.write_verified(*id as u16, data)?;
        }
        self.write_verified(0, &directory)?;
        if !listed {
            self.adopt_own_profiles(&flags, number)?;
        }
        self.state()
    }

    pub fn active_profile(&mut self) -> Result<u8> {
        self.read_active_profile()
    }

    /// Every request to the mouse gets a line in the log for `duration` (see [`HidppDevice::trace_requests_for`]).
    pub fn trace_requests_for(&mut self, duration: Duration) {
        self.dev.trace_requests_for(duration);
    }

    #[cfg(test)]
    pub(crate) fn tracing_requests(&self) -> bool {
        self.dev.tracing_requests()
    }

    /// Live RGB colour of the logo LED on a wired G502 HERO (046d:c08b), read-only via 0x8070 fn 0x0C.
    /// Returns `Ok(None)` on any other device, wireless/Bluetooth connection, or without a discovered 0x8070 logo zone.
    pub fn live_logo_rgb(&mut self) -> Result<Option<crate::color::Rgb>> {
        if self.info.product_id != crate::hidpp::models::G502_HERO
            || self.info.over_radio()
            || self.dev.is_behind_receiver()
            || self.dev.is_over_bluetooth()
        {
            return Ok(None);
        }
        let Some(logo) =
            self.info.led_zones.iter().find(|z| z.feature == feature::COLOR_LED_EFFECTS && z.location == 2)
        else {
            return Ok(None);
        };
        self.dev.led_zone_color(logo.index).map(Some)
    }

    /// Active profile and DPI, which the mouse's buttons change without PeriHub, and the battery.
    pub fn live(&mut self) -> Result<MouseLive> {
        self.battery_read.read(Instant::now());
        let battery = match self.dev.battery() {
            Ok(battery) => battery,
            Err(e @ (Error::Hid(_) | Error::Unreachable)) => return Err(e),
            // An odd battery report must not hide the DPI.
            Err(e) => {
                log::debug!("mouse battery: {e}");
                None
            }
        };
        crate::battery::report(&self.battery_id(), &self.info.model, battery.map(|b| b.reading()));
        Ok(MouseLive {
            active_profile: self.read_active_profile()?,
            active_dpi_index: self.active_dpi_index()?,
            current_dpi: self.dev.current_dpi()?,
            battery,
        })
    }

    fn battery_id(&self) -> String {
        format!("mouse:{:04x}", self.info.product_id)
    }

    fn read_active_profile(&mut self) -> Result<u8> {
        let active = self.dev.active_profile()?;
        if (1..=self.profile_count()).contains(&active) {
            self.last_profile = active;
        }
        Ok(active)
    }

    /// Whether profile `number` can be switched to (`true` = enabled in the profile list or
    /// selectable among the factory profiles). Refreshes [`MouseInfo::enabled_profiles`].
    pub fn is_profile_enabled(&mut self, number: u8) -> Result<bool> {
        self.check_number(number)?;
        if number > self.selectable_profiles() {
            return Ok(false);
        }
        let directory = self.read_directory()?;
        let enabled = self.enabled_profiles(directory.as_deref())?;
        self.sync_enabled_profiles(&enabled);
        self.list_checked = Some(Instant::now());
        Ok(enabled.get(number as usize - 1).copied().unwrap_or(false))
    }

    pub fn set_active_profile(&mut self, number: u8) -> Result<()> {
        self.check_controllable()?;
        self.check_number(number)?;
        if number > self.selectable_profiles() {
            return Err(Error::Invalid(format!(
                "profile {number} is not in use yet: the mouse has only its factory profiles until one is saved to it"
            )));
        }
        if !self.is_profile_enabled(number)? {
            return Err(Error::Invalid(format!("profile {number} is disabled on the mouse")));
        }
        self.select_enabled(number)
    }

    /// App profiles: selects profile `number` if the mouse's list has it enabled; `false`, and nothing sent, if
    /// it is disabled. The list is the one read less than [`LIST_REUSE`] ago, unless PeriHub wrote to the memory
    /// or another program took the mouse since: then it is read again. So a switch over the radio is one write,
    /// not sixteen reads of the list and a write each time the app in focus changes (issue #124).
    pub fn switch_profile_if_enabled(&mut self, number: u8) -> Result<bool> {
        self.check_controllable()?;
        if !self.profile_enabled_recently(number)? {
            return Ok(false);
        }
        self.select_enabled(number)?;
        Ok(true)
    }

    /// [`Self::is_profile_enabled`], from the list read less than [`LIST_REUSE`] ago if it still holds.
    fn profile_enabled_recently(&mut self, number: u8) -> Result<bool> {
        self.check_number(number)?;
        if number > self.selectable_profiles() {
            return Ok(false);
        }
        match self.list_checked {
            Some(at) if at.elapsed() < LIST_REUSE => {
                Ok(self.info.enabled_profiles.get(number as usize - 1).copied().unwrap_or(false))
            }
            _ => self.is_profile_enabled(number),
        }
    }

    /// Selects profile `number`, which the caller found enabled.
    fn select_enabled(&mut self, number: u8) -> Result<()> {
        match self.select_profile(number) {
            // The mouse refuses while another program controls it: check, then try once more.
            Err(Error::Hidpp(HidppErrorCode(0x02))) => {
                self.check_mode()?;
                if self.host_mode.load(Ordering::SeqCst) {
                    return Err(Error::Invalid("another program, such as Logitech G HUB, controls the mouse".into()));
                }
                self.select_profile(number)?;
            }
            other => other?,
        }
        self.last_profile = number;
        Ok(())
    }

    pub fn set_active_dpi_index(&mut self, index: u8) -> Result<()> {
        self.check_controllable()?;
        self.dev.set_active_dpi_index(index)
    }

    /// DPI preview (not saved: the mouse goes back to the profile at the next level change).
    pub fn preview_dpi(&mut self, dpi: u16) -> Result<()> {
        self.check_controllable()?;
        let caps = &self.info.dpi;
        if dpi < caps.min || dpi > caps.max {
            return Err(Error::Invalid(format!("{dpi} DPI")));
        }
        self.dev.set_sensor_dpi(0, dpi)?;
        self.previewing = true;
        Ok(())
    }

    pub fn preview_led(&mut self, zone: u8, effect: &LedEffect) -> Result<()> {
        self.check_controllable()?;
        let zone = self
            .info
            .led_zones
            .iter()
            .find(|z| z.index == zone)
            .cloned()
            .ok_or_else(|| Error::Invalid(format!("LED zone {zone}")))?;
        if zone.feature != feature::COLOR_LED_EFFECTS {
            return Err(Error::Invalid(
                "PeriHub does not preview this mouse's lights (0x8071): it only reads them there".into(),
            ));
        }
        self.dev.preview_led_effect(&zone, effect)?;
        self.previewing = true;
        Ok(())
    }
}

impl DeviceTask for MouseTask {
    fn tick(&mut self) -> Result<Duration> {
        if self.undo.due() {
            log::warn!("an experimental save was not kept: undoing it");
            if let Err(e) = self.undo_last_write() {
                log::warn!("undo failed: {e}");
                if self.undo.mark_path().exists() {
                    self.info.pending_undo = true;
                }
            }
        }
        // tick also runs after every request: the mode is read only every MODE_CHECK.
        if self.last_mode_check.elapsed() >= MODE_CHECK {
            match self.check_mode() {
                Ok(()) => {}
                // The mouse is gone, or asleep behind its receiver: the manager opens it again
                // when it is back. When it last answered lines its going away up with what was sent to it
                // (issue #124).
                Err(e @ (Error::Hid(_) | Error::Unreachable)) => {
                    match self.dev.since_last_answer() {
                        Some(ago) => log::info!(
                            "mouse: no answer to the presence check (0x8100 function 2); its last answer came {} ms before",
                            ago.as_millis()
                        ),
                        None => log::info!("mouse: no answer to the presence check (0x8100 function 2)"),
                    }
                    return Err(e);
                }
                // Anything else (a busy mouse, a refused command) must not close the connection.
                Err(e) => log::debug!("mouse mode check: {e}"),
            }
        }
        // Only a mouse on its receiver has a battery to watch. An error, a sleeping mouse included,
        // waits for the next time: the mode check above ends the thread if the mouse is gone.
        if self.info.over_radio() && !self.no_battery && self.battery_read.due(Instant::now()) {
            match self.dev.battery() {
                Ok(Some(battery)) => {
                    crate::battery::report(&self.battery_id(), &self.info.model, Some(battery.reading()))
                }
                Ok(None) => self.no_battery = true,
                Err(e) => log::debug!("mouse battery: {e}"),
            }
        }
        Ok(self.undo.wait(MODE_CHECK.saturating_sub(self.last_mode_check.elapsed())))
    }
}

/// What restoring a backup changed in the mouse's memory.
#[derive(Debug, Clone, Serialize)]
pub struct MouseRestore {
    pub state: MouseState,
    /// Profiles whose settings changed.
    pub profiles: Vec<u8>,
    /// Whether the macros stored in the mouse changed.
    pub macros: bool,
    /// Whether the list of enabled profiles changed.
    pub directory: bool,
}

/// Checks that a backup's sectors fit this mouse and hold a valid profile list, so restoring them
/// cannot leave the mouse with a broken memory.
fn check_backup(backup: &[Vec<u8>], onboard: &OnboardInfo) -> Result<()> {
    let size = onboard.sector_size as usize;
    if backup.len() != onboard.sector_count as usize || backup.iter().any(|s| s.len() != size) {
        return Err(Error::Invalid("this backup does not match the memory of this mouse".into()));
    }
    let directory = &backup[0];
    if !profile::crc_is_valid(directory) {
        let blank = directory.iter().all(|&b| b == 0xFF) || directory.iter().all(|&b| b == 0x00);
        return Err(Error::Invalid(if blank {
            "this backup is from before anything was saved to the mouse: its memory was empty and it used its \
             factory profiles. To go back to those, use Factory settings on each profile"
                .into()
        } else {
            "the profile list in this backup is damaged".into()
        }));
    }
    for address in profile::directory_sectors(directory, onboard.profile_count as usize) {
        let sector = backup.get(address as usize).filter(|_| address != 0);
        if !sector.is_some_and(|s| profile::crc_is_valid(s)) {
            return Err(Error::Invalid(format!("profile sector {address:#06x} in this backup is damaged")));
        }
    }
    Ok(())
}

/// Sectors that differ from the backup, in the order they are written: macros first, then the
/// profiles, then the profile list, so a profile never points to macros that are not there yet.
///
/// A macro sector that is blank in the backup is left as it is: no profile of the backup points to
/// it, so what it holds now is unused memory, and writing a blank sector has never been tried on a
/// real mouse.
fn restore_order(current: &[Vec<u8>], backup: &[Vec<u8>], profile_count: usize) -> Vec<u16> {
    let mut profiles = profile::directory_sectors(&backup[0], profile_count);
    profiles.extend(profile::directory_sectors(&current[0], profile_count));
    let rank = |sector: u16| match sector {
        0 => 2,
        s if profiles.contains(&s) => 1,
        _ => 0,
    };
    let blank = |data: &[u8]| data.iter().all(|&b| b == 0x00) || data.iter().all(|&b| b == 0xFF);
    let mut changed: Vec<u16> = (0..backup.len() as u16)
        .filter(|&s| current[s as usize] != backup[s as usize])
        .filter(|&s| rank(s) > 0 || !blank(&backup[s as usize]))
        .collect();
    changed.sort_by_key(|&s| (rank(s), s));
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switches_back_only_a_verified_mouse_nobody_else_controls() {
        assert_eq!(mode_action(ONBOARD_MODE, true, true), ModeAction::Fine);
        assert_eq!(mode_action(2, true, false), ModeAction::SwitchBack);
        assert_eq!(mode_action(2, true, true), ModeAction::Report);
        assert_eq!(mode_action(2, false, false), ModeAction::Report);
    }

    #[test]
    fn reload_goes_through_another_profile_when_there_is_one() {
        // The first other enabled profile.
        assert_eq!(reload_method(4, &[true; 5]), Reload::Through(1));
        assert_eq!(reload_method(1, &[true; 5]), Reload::Through(2));
        assert_eq!(reload_method(1, &[true, false, true, true, true]), Reload::Through(3));
        // Never a disabled one (issue #34): with no other enabled profile nothing is switched.
        assert_eq!(reload_method(1, &[true, false]), Reload::Stay);
        assert_eq!(reload_method(1, &[true, false, false, false, false]), Reload::Stay);
        assert_eq!(reload_method(3, &[false; 5]), Reload::Stay);
        // A single profile (G403 HERO): host mode and back.
        assert_eq!(reload_method(1, &[true]), Reload::ModeSwitch);
    }

    /// The real G502 HERO memory of the fixtures (sectors 0–5), with empty macro sectors 6–15.
    fn g502_memory() -> (Vec<Vec<u8>>, OnboardInfo) {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/g502");
        let mut sectors: Vec<Vec<u8>> =
            (0..6).map(|s| std::fs::read(format!("{dir}/sector_{s:04x}.bin")).unwrap()).collect();
        let size = sectors[0].len();
        sectors.resize(16, vec![0; size]);
        let onboard = OnboardInfo {
            memory_model: 1,
            profile_format: 2,
            macro_format: 1,
            profile_count: 5,
            rom_profile_count: 5,
            button_count: 11,
            sector_count: 16,
            sector_size: size as u16,
            has_gshift: true,
            has_dpi_shift: true,
        };
        (sectors, onboard)
    }

    #[test]
    fn support_follows_the_memory_format_not_the_model() {
        let (_, g502) = g502_memory();
        let g403 = model_of(0xC083);
        let hero = model_of(G502_HERO);
        let supported = Support { tested: true, experimental: false, writable: true, writable_format: true };
        let experimental = Support { tested: false, experimental: true, writable: true, writable_format: true };
        let read_only = Support { tested: false, experimental: false, writable: false, writable_format: true };
        let unknown = Support { writable_format: false, ..read_only };

        // The two tested memories make any model supported: format 2 in 256-byte sectors (G502
        // HERO), format 3 in 255-byte ones (G502 X Wireless, issue #15).
        let format_3 = OnboardInfo { profile_format: 3, sector_size: 255, ..g502.clone() };
        for memory in [&g502, &format_3] {
            assert_eq!(support(g403, memory, false, false), supported);
            assert_eq!(support(g403, memory, false, true), supported);
        }
        // Through a receiver: experimental saves on a tested memory, in the interface only.
        let over_radio = support(g403, &g502, true, true);
        assert_eq!(over_radio, Support { experimental: true, ..supported });
        assert_eq!(over_radio.access(), Access::Full);
        let command_line = support(g403, &g502, true, false);
        assert_eq!(command_line, Support { writable: false, ..supported });
        assert_eq!(command_line.access(), Access::Ram);

        // A memory PeriHub can write but never saved to: experimental, only where saves can be undone.
        let untested = OnboardInfo { sector_size: 255, ..g502.clone() };
        assert_eq!(support(g403, &untested, false, true), experimental);
        assert_eq!(support(g403, &untested, false, false), read_only, "the command line");
        assert_eq!(support(g403, &untested, true, true), read_only, "through a receiver");
        assert_eq!(read_only.access(), Access::ReadOnly);
        // A model tested as a whole stays tested: the G502 HERO with 255-byte sectors (issue #20).
        assert_eq!(support(hero, &untested, false, false), supported);

        // Format 4 has the layout of formats 2 and 3 where PeriHub writes (the G903 HERO of issue #115): confirmed
        // on real hardware by a tester (the G502 X of issue #315), so it is supported with the cable and
        // experimental through a receiver. Only the size it was confirmed in: 256-byte sectors are not.
        let format_4 = OnboardInfo { profile_format: 4, sector_size: 255, ..g502.clone() };
        assert_eq!(support(g403, &format_4, false, true), supported);
        assert_eq!(support(g403, &format_4, false, false), supported, "the command line");
        assert_eq!(support(g403, &format_4, true, true), over_radio, "through a receiver");
        let format_4_256 = OnboardInfo { profile_format: 4, sector_size: 256, ..g502.clone() };
        assert_eq!(support(g403, &format_4_256, false, true), experimental);
        assert_eq!(support(g403, &format_4_256, false, false), read_only, "the command line");
        assert_eq!(support(g403, &format_4_256, true, true), read_only, "through a receiver");

        // Format 1 (the G502 Proteus Core of issue #159, 256-byte sectors): the same layout where PeriHub writes, the
        // profile checked byte for byte (crates/perihub-core/tests/g502_proteus_core_format1.rs). Experimental with
        // the cable, read-only through a receiver until a tester confirms it.
        let format_1 = OnboardInfo { profile_format: 1, ..g502.clone() };
        assert_eq!(support(g403, &format_1, false, true), experimental);
        assert_eq!(support(g403, &format_1, false, false), read_only, "the command line");
        assert_eq!(support(g403, &format_1, true, true), read_only, "through a receiver");

        // Format 5 (the G502 X PLUS of issue #149, 255-byte sectors): confirmed on real hardware by a tester,
        // so it is supported with the cable and experimental through a receiver, just like formats 2 and 3.
        let format_5 = OnboardInfo { profile_format: 5, sector_size: 255, ..g502.clone() };
        assert_eq!(support(g403, &format_5, false, true), supported);
        assert_eq!(support(g403, &format_5, false, false), supported, "the command line");
        assert_eq!(support(g403, &format_5, true, true), over_radio, "through a receiver");

        // Memories PeriHub cannot write.
        for format in [0, 6, 7, 11] {
            let other = OnboardInfo { profile_format: format, ..g502.clone() };
            assert_eq!(support(g403, &other, false, true), unknown, "profile format {format}");
        }
        // Even a model tested on its original format becomes read-only once firmware moves to an unknown format.
        let g502_x = model_of(G502_X_WIRELESS);
        let format_11 = OnboardInfo { profile_format: 11, sector_size: 255, ..g502.clone() };
        assert_eq!(support(g502_x, &format_11, false, true), unknown);
        assert_eq!(support(g502_x, &format_11, true, true), unknown);
        for size in [240, 512] {
            let other = OnboardInfo { sector_size: size, ..g502.clone() };
            assert_eq!(support(g403, &other, false, true), unknown, "{size}-byte sectors");
        }
    }

    /// Format 10 (the G502 X PLUS of issue #490, the G502 X Wireless of issue #125), whose factory profile is that of
    /// format 5: experimental with the cable, through a receiver only on the model a tester saved to with its cable, and
    /// only in 255-byte sectors.
    #[test]
    fn format_10_is_experimental_with_the_cable_and_through_the_receiver_of_the_model_that_was_tried() {
        let (_, g502) = g502_memory();
        let format_10 = OnboardInfo { profile_format: 10, sector_size: 255, ..g502.clone() };
        let experimental = Support { tested: false, experimental: true, writable: true, writable_format: true };
        let read_only = Support { tested: false, experimental: false, writable: false, writable_format: true };
        // The G502 X Wireless was tested as a whole with its older firmware: that says nothing about this format.
        for model in [G502_X_PLUS, G502_X_WIRELESS].map(model_of) {
            // Its line in confirmed::MEMORY (issue #490) opens nothing: that of confirmed::FORMAT_10_CABLE does.
            for (radio, untested_saves) in [(false, true), (false, false), (true, true), (true, false)] {
                let confirmed = support_with(model, &format_10, radio, untested_saves, true);
                assert_eq!(confirmed, support(model, &format_10, radio, untested_saves), "{}", model.name);
            }
            assert_eq!(support(model, &format_10, false, true), experimental, "{}", model.name);
            assert_eq!(support(model, &format_10, false, false), read_only, "{}: the command line", model.name);
            let receiver = if model.product_id == G502_X_PLUS { experimental } else { read_only };
            assert_eq!(support(model, &format_10, true, true), receiver, "{}: through a receiver", model.name);
            assert_eq!(support(model, &format_10, true, false), read_only, "{}", model.name);
            assert_eq!(bluetooth_support(model, &format_10, true), read_only, "{}", model.name);
            // 256-byte sectors were never seen in this format: not written on any connection.
            let other_size = OnboardInfo { sector_size: 256, ..format_10.clone() };
            for (radio, untested_saves) in [(false, true), (false, false), (true, true)] {
                let support = support(model, &other_size, radio, untested_saves);
                assert_eq!(support, Support { writable_format: false, ..read_only }, "{}", model.name);
            }
        }
        // The G502 X Wireless is in confirmed::LIGHTSPEED (issue #385), and (10, 255) is in confirmed::MEMORY
        // (issue #490): through a receiver in format 10 it still must never count as receiver_confirmed.
        assert!(confirmed::memory_tested(FORMAT_10, 255));
        assert!(!receiver_confirmed_with(true, true, FORMAT_10, true, G502_X_WIRELESS));
        assert!(receiver_confirmed_with(true, true, 3, true, G502_X_WIRELESS));
        assert!(writable_memory(10, 255) && !writable_memory(10, 256) && !writable_memory(10, 254));
        // The other formats are written in both sizes, as before.
        assert!((1..=5).all(|format| writable_memory(format, 255) && writable_memory(format, 256)));
        assert!([0, 6, 7, 8, 9, 11].iter().all(|&format| !writable_memory(format, 255)));
    }

    #[test]
    fn led_slots_that_are_not_zones_of_the_mouse_keep_their_bytes() {
        let (memory, onboard) = g502_memory();
        let current = ProfileSettings::parse(&memory[1], onboard.button_count as usize).unwrap();
        let mut new = current.clone();
        assert!(!unknown_led_slots_changed(&current, &new, &[]));
        new.leds[1] = LedEffect::Off;
        assert_ne!(new.leds[1], current.leds[1], "the fixture must have an effect in slot 1");
        assert!(!unknown_led_slots_changed(&current, &new, &[0, 1]), "both zones exist");
        assert!(unknown_led_slots_changed(&current, &new, &[0]), "only zone 0 exists");
        assert!(unknown_led_slots_changed(&current, &new, &[]), "a mouse without LEDs");
    }

    #[test]
    fn an_untested_mouse_with_a_blank_profile_list_cannot_be_undone_so_it_is_not_saved() {
        // backup_before_writing refuses a save when check_backup refuses the backup just taken.
        let (mut memory, onboard) = g502_memory();
        memory[0] = vec![0xFF; onboard.sector_size as usize];
        assert!(check_backup(&memory, &onboard).is_err());
    }

    #[test]
    fn a_real_backup_passes_the_checks() {
        let (backup, onboard) = g502_memory();
        check_backup(&backup, &onboard).unwrap();
    }

    #[test]
    fn damaged_or_foreign_backups_are_refused() {
        let (backup, onboard) = g502_memory();
        let mut short = backup.clone();
        short.pop();
        assert!(check_backup(&short, &onboard).is_err(), "missing sector");
        let mut small = backup.clone();
        small[7].truncate(240);
        assert!(check_backup(&small, &onboard).is_err(), "sector of another size");
        let mut directory = backup.clone();
        directory[0][1] ^= 0xFF;
        assert!(check_backup(&directory, &onboard).is_err(), "damaged profile list");
        let mut profile = backup.clone();
        profile[3][10] ^= 0x01;
        assert!(check_backup(&profile, &onboard).is_err(), "damaged profile");
    }

    #[test]
    fn restore_writes_only_what_changed_macros_first_and_the_list_last() {
        let (backup, _) = g502_memory();
        assert!(restore_order(&backup, &backup, 5).is_empty());
        let mut current = backup.clone();
        current[0][4] ^= 1; // a profile was disabled
        current[4][20] ^= 1; // profile 4 was edited
        current[2][7] ^= 1; // profile 2 was edited
        assert_eq!(restore_order(&current, &backup, 5), [2, 4, 0]);

        let mut backup = backup;
        backup[7][..4].copy_from_slice(&[0x43, 0x00, 0x1B, 0xFF]); // a macro the backup had
        current[7] = vec![0; backup[7].len()];
        assert_eq!(restore_order(&current, &backup, 5), [7, 2, 4, 0]);
    }

    #[test]
    fn restore_leaves_sectors_that_are_blank_in_the_backup() {
        let (backup, _) = g502_memory();
        let mut current = backup.clone();
        current[9][0] = 0x43; // a macro added after the backup, in a sector the backup had empty
        assert!(restore_order(&current, &backup, 5).is_empty());
    }

    #[test]
    fn a_restore_that_disables_the_active_profile_switches_to_an_enabled_one() {
        assert_eq!(profile_after_restore(4, &[true; 5]), None);
        assert_eq!(profile_after_restore(4, &[false, true, true, false, true]), Some(2));
        assert_eq!(profile_after_restore(1, &[false, false, true, true, true]), Some(3));
        // While another program controls the mouse no profile is active (0).
        assert_eq!(profile_after_restore(0, &[true; 5]), None);
    }

    // ---- A simulated mouse: whole saves, as the mouse sees them ----

    use std::sync::Mutex;

    use crate::hidpp::tests::{FakeDevice, reply};
    use crate::hidpp::{feature, models};

    const SIM_FEATURES: &[u16] = &[
        feature::ROOT,
        feature::DEVICE_INFO,
        feature::DEVICE_NAME,
        feature::ADJUSTABLE_DPI,
        feature::REPORT_RATE,
        feature::ONBOARD_PROFILES,
        feature::FEATURE_SET,
    ];

    /// The features of a mouse with LED effects (0x8070), such as the G502 HERO.
    const LED_SIM_FEATURES: &[u16] = &[
        feature::ROOT,
        feature::DEVICE_INFO,
        feature::DEVICE_NAME,
        feature::ADJUSTABLE_DPI,
        feature::REPORT_RATE,
        feature::ONBOARD_PROFILES,
        feature::FEATURE_SET,
        feature::COLOR_LED_EFFECTS,
    ];

    /// The features of a mouse with RGB effects (0x8071) instead of 0x8070.
    const RGB_SIM_FEATURES: &[u16] = &[
        feature::ROOT,
        feature::DEVICE_INFO,
        feature::DEVICE_NAME,
        feature::ADJUSTABLE_DPI,
        feature::REPORT_RATE,
        feature::ONBOARD_PROFILES,
        feature::FEATURE_SET,
        feature::RGB_EFFECTS,
    ];

    /// The features of a mouse with lights without colour (0x1300) and no coloured zone.
    const SW_LED_SIM_FEATURES: &[u16] = &[
        feature::ROOT,
        feature::DEVICE_INFO,
        feature::DEVICE_NAME,
        feature::ADJUSTABLE_DPI,
        feature::REPORT_RATE,
        feature::ONBOARD_PROFILES,
        feature::FEATURE_SET,
        feature::LED_SW_CONTROL,
    ];

    /// The features of a PRO X 2 style mouse: extended DPI and polling rate instead of 0x2201 and 0x8060.
    const PRO_FEATURES: &[u16] = &[
        feature::ROOT,
        feature::DEVICE_INFO,
        feature::DEVICE_NAME,
        feature::EXTENDED_DPI,
        feature::EXTENDED_REPORT_RATE,
        feature::ONBOARD_PROFILES,
        feature::FEATURE_SET,
    ];

    /// The memory and state of a HID++ mouse with onboard profiles, as far as PeriHub talks to one.
    struct Sim {
        features: &'static [u16],
        onboard: OnboardInfo,
        /// The mouse's own sectors, from the profile list (0) on.
        user: Vec<Vec<u8>>,
        /// The factory sectors: the list at 0x0100, the profiles after it.
        rom: HashMap<u16, Vec<u8>>,
        active: [u8; 2],
        writing: Option<(u16, usize, Vec<u8>)>,
        /// Sectors written, in order.
        written: Vec<u16>,
        /// Profile addresses selected, in order.
        selected: Vec<[u8; 2]>,
        /// Like the G305: reading the profile list fails until one was written.
        refuses_blank_list: bool,
        /// Answers "invalid argument" to the selection of a profile its own list disables, as the
        /// G303 Shroud Edition of issue #34 most likely did.
        refuses_disabled_profiles: bool,
        /// Answers "invalid argument" to every profile switch.
        refuses_switches: bool,
        /// Answers "invalid argument" to the start of every memory write.
        refuses_writes: bool,
        /// Per-sector read error codes returned by `0x8100` function 5 (e.g. `0x02` for unwritten
        /// sectors on a G305, or `0x04` for a hardware error). Cleared when the sector is written.
        refused_sector_reads: HashMap<u16, u8>,
        /// Requests answered with an error code, by feature and function, whatever their parameters.
        refused: HashMap<(u16, u8), u8>,
        /// Profile switches answered with an error.
        refused_switches: Vec<[u8; 2]>,
        /// The type and version of each feature in the feature table, from index 1 (0 0 if not given).
        table: Vec<(u8, u8)>,
        name: &'static str,
        /// 0x0003 function 0: the entity count first.
        device_info: Vec<u8>,
        /// 0x0003 function 1, one answer for each entity.
        firmware: Vec<Vec<u8>>,
        /// The 0x2202 DPI list of both axes, as the pages carry it.
        dpi_list: Vec<u8>,
        /// 0x2202 function 5.
        dpi_now: Vec<u8>,
        /// 0x2202 function 1: the sensor, then what it has (bit 0 a Y axis, bit 1 a lift-off distance).
        dpi_axes: Vec<u8>,
        /// 0x8061 function 0: the bytes of the rate mask on the cable and through the receiver.
        rate_masks: [u8; 2],
        /// The 0x8060 polling rate bitmask (0x8B = 1, 2, 4 and 8 ms).
        report_rate_mask: u8,
        /// The 0x8061 polling rate index in use, on the cable and through the receiver.
        rate_in_use: [u8; 2],
        /// 0x2201 function 2: the DPI now and the default one.
        dpi_sensor: [u16; 2],
        /// 0x1000 function 0, if the mouse has that battery feature.
        battery: Vec<u8>,
        /// 0x8070 functions 0 and 1 (the zones, the first zone), and function 2 for each of its effects.
        led_info: Vec<u8>,
        led_zone: Vec<u8>,
        /// When set, the location of each 0x8070 zone, in place of the one in `led_zone` (which every zone shares).
        led_locations: Vec<u16>,
        led_effects: Vec<Vec<u8>>,
        /// 0x8070 function 0x0C replies, keyed by zone index.
        led_live_color: HashMap<u8, Vec<u8>>,
        /// 0x8071 function 0: the zone count (asked with FF FF), each zone (zone FF), each effect of each zone.
        rgb_info: Vec<u8>,
        rgb_zones: Vec<Vec<u8>>,
        rgb_effects: Vec<Vec<Vec<u8>>>,
        /// Bytes 0x8100 function 0 sends after the ones PeriHub reads.
        onboard_extra: Vec<u8>,
        /// Gone (asleep, out of range, turned off): the system refuses every write to it.
        gone: Arc<AtomicBool>,
        /// Goes away once this many sectors were written, before the sector is read back.
        asleep_after_writes: Option<usize>,
        /// How long the mouse takes to store a sector.
        write_takes: Duration,
        /// Sector writes are accepted and not stored: the read-back differs.
        forgets_writes: bool,
        /// The transport panics once this many sectors were written (see `panic_now`).
        panic_after_writes: Option<usize>,
        /// Set once the sector counted by `panic_after_writes` is written: the connection panics when it answers,
        /// after it let go of the simulated mouse.
        panic_now: bool,
        /// 0x1300 functions 1 and 4: what each light is, and what it shows (function 0 counts them).
        sw_led_info: Vec<Vec<u8>>,
        sw_led_state: Vec<Vec<u8>>,
    }

    impl Sim {
        /// The G502 HERO of the fixtures. Its factory profiles are its saved ones at 400 DPI more,
        /// and the factory list enables the first three.
        fn g502() -> Self {
            let (user, onboard) = g502_memory();
            Self::new(user, onboard)
        }

        fn new(user: Vec<Vec<u8>>, onboard: OnboardInfo) -> Self {
            let size = onboard.sector_size as usize;
            let mut rom = HashMap::new();
            let mut list = vec![0xFF; size];
            for n in 1..=onboard.rom_profile_count {
                let mut sector = user[n as usize].clone();
                let dpi = u16::from_le_bytes([sector[3], sector[4]]) + 400;
                sector[3..5].copy_from_slice(&dpi.to_le_bytes());
                rom.insert(ROM_SECTOR_BASE + n as u16, sector);
                let at = 4 * (n as usize - 1);
                list[at..at + 4].copy_from_slice(&[0x01, n, (n <= 3) as u8, 0xFF]);
            }
            let end = 4 * onboard.rom_profile_count as usize;
            list[end..end + 4].copy_from_slice(&[0xFF, 0xFF, 0x00, 0x00]);
            rom.insert(ROM_SECTOR_BASE, list);
            Self {
                features: SIM_FEATURES,
                onboard,
                user,
                rom,
                active: [0, 1],
                writing: None,
                written: Vec::new(),
                selected: Vec::new(),
                refuses_blank_list: false,
                refuses_disabled_profiles: false,
                refuses_switches: false,
                refuses_writes: false,
                refused_sector_reads: HashMap::new(),
                refused: HashMap::new(),
                refused_switches: Vec::new(),
                table: Vec::new(),
                name: "Test",
                device_info: vec![1],
                firmware: vec![vec![0, b'U', b'1', b' ', 0x27, 0x03, 0x00, 0x00]],
                // 100 to 25600 DPI in steps of 50.
                dpi_list: vec![0x00, 0x64, 0xE0, 0x32, 0x64, 0x00],
                dpi_now: vec![0, 0x04, 0xB0, 0x03, 0x20, 0x04, 0xB0, 0x03, 0x20, 2],
                dpi_axes: vec![0, 0, 3],
                rate_masks: [0x0F, 0x7F],
                report_rate_mask: 0x8B,
                rate_in_use: [3, 4],
                dpi_sensor: [800, 800],
                battery: Vec::new(),
                led_info: Vec::new(),
                led_zone: Vec::new(),
                led_locations: Vec::new(),
                led_effects: Vec::new(),
                led_live_color: HashMap::new(),
                rgb_info: Vec::new(),
                rgb_zones: Vec::new(),
                rgb_effects: Vec::new(),
                onboard_extra: Vec::new(),
                gone: Arc::default(),
                asleep_after_writes: None,
                write_takes: Duration::ZERO,
                forgets_writes: false,
                panic_after_writes: None,
                panic_now: false,
                sw_led_info: Vec::new(),
                sw_led_state: Vec::new(),
            }
        }

        /// The same mouse before anything was saved to it: an empty memory, on factory profile 1.
        fn blank(mut self) -> Self {
            let size = self.onboard.sector_size as usize;
            self.user.iter_mut().for_each(|sector| *sector = vec![0xFF; size]);
            self.active = [1, 1];
            self
        }

        /// The memory of a mouse with `size`-byte sectors and this profile format: the same
        /// profiles, with the CRC where that sector size puts it.
        fn resized(mut self, size: usize, profile_format: u8) -> Self {
            for sector in self.user.iter_mut().chain(self.rom.values_mut()) {
                sector.truncate(size);
                profile::write_crc(sector);
            }
            self.onboard.sector_size = size as u16;
            self.onboard.profile_format = profile_format;
            self
        }

        /// A PRO X 2 style mouse: profile format 7 in 255-byte sectors, 16 buttons, the extended
        /// DPI and polling features, and no profile saved to it yet (it uses its factory profiles).
        fn pro() -> Self {
            let (memory, onboard) = g502_memory();
            let mut sim = Self::new(memory, OnboardInfo { button_count: 16, ..onboard }).resized(255, 7);
            for n in 1..=5u8 {
                let sector =
                    format7_sector(&format!("P{n}"), &[(400 * n as u16, 800 * n as u16, 2), (1600, 1600, 2)], 6, 3);
                sim.user[n as usize] = sector.clone();
                sim.rom.insert(ROM_SECTOR_BASE + n as u16, sector);
            }
            sim.features = PRO_FEATURES;
            sim
        }

        fn factory(&self, number: u8) -> Vec<u8> {
            let mut sector = self.rom[&(ROM_SECTOR_BASE + number as u16)].clone();
            profile::write_crc(&mut sector);
            sector
        }

        fn answer(&mut self, feature: u16, function: u8, p: &[u8]) -> std::result::Result<Vec<u8>, u8> {
            const INVALID_ARGUMENT: u8 = 2;
            if let Some(&code) = self.refused.get(&(feature, function)) {
                return Err(code);
            }
            let info = &self.onboard;
            Ok(match (feature, function) {
                (feature::DEVICE_INFO, 0) => self.device_info.clone(),
                (feature::DEVICE_INFO, 1) => self.firmware.get(p[0] as usize).ok_or(INVALID_ARGUMENT)?.clone(),
                // The count leaves out the root, at index 0.
                (feature::FEATURE_SET, 0) => vec![self.features.len() as u8 - 1],
                (feature::FEATURE_SET, 1) => {
                    let id = *self.features.get(p[0] as usize).ok_or(INVALID_ARGUMENT)?;
                    let (kind, version) = self.table.get(p[0] as usize - 1).copied().unwrap_or_default();
                    vec![(id >> 8) as u8, id as u8, kind, version]
                }
                // Sensor 0 has an X and a Y axis and a lift-off distance.
                (feature::EXTENDED_DPI, 1) => self.dpi_axes.clone(),
                // The same list on both axes, 13 bytes in each page.
                (feature::EXTENDED_DPI, 2) => {
                    let mut page = vec![p[0], p[1], p[2]];
                    page.extend(self.dpi_list.iter().skip(13 * p[2] as usize).take(13));
                    page.resize(16, 0);
                    page
                }
                (feature::EXTENDED_DPI, 5) => self.dpi_now.clone(),
                // On the cable up to 1000 Hz (bits 0 to 3), through the receiver up to 8000 Hz.
                (feature::EXTENDED_REPORT_RATE, 0) => vec![0, self.rate_masks[(p[0] != 0) as usize]],
                (feature::EXTENDED_REPORT_RATE, 2) => vec![self.rate_in_use[(p[0] != 0) as usize]],
                (feature::DEVICE_NAME, 0) => vec![self.name.len() as u8],
                (feature::DEVICE_NAME, 1) => {
                    let mut chunk: Vec<u8> = self.name.bytes().skip(p[0] as usize).take(16).collect();
                    chunk.resize(16, 0);
                    chunk
                }
                // 100 to 25600 DPI in steps of 50.
                (feature::ADJUSTABLE_DPI, 1) => vec![0, 0x00, 0x64, 0xE0, 0x32, 0x64, 0x00],
                (feature::ADJUSTABLE_DPI, 2) => {
                    let [now, default] = self.dpi_sensor;
                    vec![0, (now >> 8) as u8, now as u8, (default >> 8) as u8, default as u8]
                }
                (feature::BATTERY_STATUS, 0) if !self.battery.is_empty() => self.battery.clone(),
                (feature::COLOR_LED_EFFECTS, 0) => self.led_info.clone(),
                (feature::COLOR_LED_EFFECTS, 1) => match self.led_locations.get(p[0] as usize) {
                    Some(location) => {
                        let [high, low] = location.to_be_bytes();
                        let mut zone = self.led_zone.clone();
                        zone[..3].copy_from_slice(&[p[0], high, low]);
                        zone
                    }
                    None => self.led_zone.clone(),
                },
                (feature::COLOR_LED_EFFECTS, 2) => self.led_effects.get(p[1] as usize).ok_or(INVALID_ARGUMENT)?.clone(),
                (feature::COLOR_LED_EFFECTS, 0x0C) => self.led_live_color.get(&p[0]).ok_or(INVALID_ARGUMENT)?.clone(),
                (feature::RGB_EFFECTS, 0) => match (p[0], p[1]) {
                    (0xFF, 0xFF) if !self.rgb_info.is_empty() => self.rgb_info.clone(),
                    (zone, 0xFF) => self.rgb_zones.get(zone as usize).ok_or(INVALID_ARGUMENT)?.clone(),
                    (zone, effect) => self
                        .rgb_effects
                        .get(zone as usize)
                        .and_then(|effects| effects.get(effect as usize))
                        .ok_or(INVALID_ARGUMENT)?
                        .clone(),
                },
                (feature::LED_SW_CONTROL, 0) => vec![self.sw_led_info.len() as u8],
                (feature::LED_SW_CONTROL, 1) => self.sw_led_info.get(p[0] as usize).ok_or(INVALID_ARGUMENT)?.clone(),
                (feature::LED_SW_CONTROL, 4) => self.sw_led_state.get(p[0] as usize).ok_or(INVALID_ARGUMENT)?.clone(),
                (feature::ADJUSTABLE_DPI, 3) => vec![],
                // 0x8060 supported polling rate bitmask (default 0x8B = 1, 2, 4 and 8 ms).
                (feature::REPORT_RATE, 0) => vec![self.report_rate_mask],
                (feature::ONBOARD_PROFILES, 0) => {
                    let [hi, lo] = info.sector_size.to_be_bytes();
                    let mut answer = vec![
                        info.memory_model,
                        info.profile_format,
                        info.macro_format,
                        info.profile_count,
                        info.rom_profile_count,
                        info.button_count,
                        info.sector_count,
                        hi,
                        lo,
                        0x0A,
                    ];
                    answer.extend(&self.onboard_extra);
                    answer
                }
                (feature::ONBOARD_PROFILES, 1) => vec![],
                (feature::ONBOARD_PROFILES, 2) => vec![ONBOARD_MODE],
                (feature::ONBOARD_PROFILES, 3) => {
                    let limit = if p[0] == 1 { info.rom_profile_count } else { info.profile_count };
                    let list = &self.user[0];
                    let own = p[0] == 0 && profile::crc_is_valid(list);
                    let refused = p[0] > 1
                        || !(1..=limit).contains(&p[1])
                        || self.refuses_switches
                        || (self.refuses_disabled_profiles
                            && own
                            && !profile::parse_directory(list, info.profile_count as usize)[p[1] as usize - 1]);
                    if refused {
                        self.refused_switches.push([p[0], p[1]]);
                        return Err(INVALID_ARGUMENT);
                    }
                    self.active = [p[0], p[1]];
                    self.selected.push(self.active);
                    vec![]
                }
                (feature::ONBOARD_PROFILES, 4) => self.active.to_vec(),
                (feature::ONBOARD_PROFILES, 5) => {
                    let (sector, offset) =
                        (u16::from_be_bytes([p[0], p[1]]), u16::from_be_bytes([p[2], p[3]]) as usize);
                    if let Some(&code) = self.refused_sector_reads.get(&sector) {
                        if code == ASLEEP {
                            self.refused_sector_reads.remove(&sector);
                        }
                        return Err(code);
                    }
                    let data = match self.user.get(sector as usize) {
                        Some(data) => data,
                        None => self.rom.get(&sector).ok_or(INVALID_ARGUMENT)?,
                    };
                    if sector == 0 && self.refuses_blank_list && !profile::crc_is_valid(data) {
                        return Err(INVALID_ARGUMENT);
                    }
                    data.get(offset..offset + 16).ok_or(INVALID_ARGUMENT)?.to_vec()
                }
                (feature::ONBOARD_PROFILES, 6) => {
                    let (sector, length) =
                        (u16::from_be_bytes([p[0], p[1]]), u16::from_be_bytes([p[4], p[5]]) as usize);
                    if sector as usize >= self.user.len() || length != info.sector_size as usize || self.refuses_writes
                    {
                        return Err(INVALID_ARGUMENT);
                    }
                    self.writing = Some((sector, length, Vec::new()));
                    vec![]
                }
                (feature::ONBOARD_PROFILES, 7) => {
                    self.writing.as_mut().ok_or(INVALID_ARGUMENT)?.2.extend_from_slice(&p[..16]);
                    vec![]
                }
                (feature::ONBOARD_PROFILES, 8) => {
                    let (sector, length, data) = self.writing.take().ok_or(INVALID_ARGUMENT)?;
                    let data = data.get(..length).ok_or(INVALID_ARGUMENT)?.to_vec();
                    if !self.forgets_writes {
                        self.user[sector as usize] = data;
                        self.refused_sector_reads.remove(&sector);
                    }
                    self.written.push(sector);
                    std::thread::sleep(self.write_takes);
                    if self.asleep_after_writes == Some(self.written.len()) {
                        self.gone.store(true, Ordering::SeqCst);
                    }
                    self.panic_now = self.panic_after_writes == Some(self.written.len());
                    vec![]
                }
                (feature::ONBOARD_PROFILES, 0x0B) => vec![0],
                (feature::ONBOARD_PROFILES, 0x0C) => vec![],
                _ => return Err(INVALID_ARGUMENT),
            })
        }
    }

    /// In `Sim::refused_sector_reads`: the receiver answers once that the mouse is asleep, and it is back right after.
    const ASLEEP: u8 = 0xEE;

    fn model_of(product_id: u16) -> &'static MouseModel {
        models::MODELS.iter().find(|m| m.product_id == product_id).unwrap()
    }

    const G502_HERO: u16 = 0xC08B;
    const G502_X_WIRELESS: u16 = 0xC098;
    const G502_X_PLUS: u16 = 0xC095;

    /// The simulated mouse as a HID connection. `reply_index`: the device index its answers carry, when it is
    /// not the one it was asked on (a Bluetooth mouse asked on 0xFF may answer on 0x00).
    fn sim_transport(sim: Sim, reply_index: Option<u8>) -> (FakeDevice, Arc<Mutex<Sim>>) {
        let sim = Arc::new(Mutex::new(sim));
        (sim_connection(&sim, reply_index), sim)
    }

    /// A new connection to a simulated mouse that is already there, with what was written to it.
    fn sim_connection(sim: &Arc<Mutex<Sim>>, reply_index: Option<u8>) -> FakeDevice {
        let (features, gone) = {
            let mouse = sim.lock().unwrap();
            (mouse.features, mouse.gone.clone())
        };
        let mouse = sim.clone();
        let mut fake = FakeDevice::new(move |request| {
            let (index, function) = (request[2] as usize, request[3] >> 4);
            let mut replies = if index == 0 && function == 1 {
                vec![reply(request, &[4, 2, request[6]])]
            } else if index == 0 && function == 0 {
                let id = u16::from_be_bytes([request[4], request[5]]);
                let found = features.iter().position(|&f| f == id).map_or(0, |i| i as u8);
                vec![reply(request, &[found])]
            } else {
                let (answer, panic_now) = {
                    let mut sim = mouse.lock().unwrap();
                    let answer = sim.answer(features[index], function, &request[4..]);
                    (answer, std::mem::take(&mut sim.panic_now))
                };
                assert!(!panic_now, "the connection went wrong in the middle of a save");
                match answer {
                    Ok(payload) => vec![reply(request, &payload)],
                    Err(ASLEEP) => vec![crate::hidpp::tests::receiver_error(request, 0x04)],
                    Err(code) => {
                        let mut error = reply(request, &[]);
                        error[2..6].copy_from_slice(&[0xFF, request[2], request[3], code]);
                        vec![error]
                    }
                }
            };
            if let Some(index) = reply_index {
                replies.iter_mut().for_each(|r| r[1] = index);
            }
            replies
        });
        fake.gone = gone;
        fake
    }

    /// PeriHub's connection to the simulated mouse, with its cable.
    fn open_sim(sim: Sim, product_id: u16, untested_saves: bool) -> (MouseTask, Arc<Mutex<Sim>>) {
        open_sim_through(sim, product_id, untested_saves, false)
    }

    /// PeriHub's connection to the simulated mouse, with its cable or through a receiver. The
    /// connection starts read-only, as the manager opens it.
    fn open_sim_through(
        sim: Sim,
        product_id: u16,
        untested_saves: bool,
        receiver: bool,
    ) -> (MouseTask, Arc<Mutex<Sim>>) {
        let (fake, sim) = sim_transport(sim, None);
        let dev = if receiver {
            HidppDevice::behind_receiver(fake, None, 1, true).unwrap()
        } else {
            HidppDevice::new(fake, models::WIRED_INDEX, true).unwrap()
        };
        let task = MouseTask::open(dev, model_of(product_id), untested_saves).unwrap();
        (task, sim)
    }

    /// A format 7 profile sector as the PRO X 2 family stores it, with `rate_wireless` and
    /// `rate_wired` as indexes of the polling rate list.
    fn format7_sector(name: &str, dpi: &[(u16, u16, u8)], rate_wireless: u8, rate_wired: u8) -> Vec<u8> {
        let mut s = vec![0xFF; 255];
        s[0] = rate_wireless;
        s[1] = rate_wired;
        s[2] = 1; // default level: the second
        s[3] = 0;
        for i in 0..5 {
            let (x, y, lod) = dpi.get(i).copied().unwrap_or((0, 0, 0));
            let at = 4 + 5 * i;
            s[at..at + 2].copy_from_slice(&x.to_le_bytes());
            s[at + 2..at + 4].copy_from_slice(&y.to_le_bytes());
            s[at + 4] = lod;
        }
        s[37] = 0;
        s[44..46].copy_from_slice(&120u16.to_le_bytes());
        s[46..48].copy_from_slice(&900u16.to_le_bytes());
        s[48..52].copy_from_slice(&[0x80, 0x01, 0x00, 0x01]); // button 1: left click
        s[160..208].fill(0);
        for (i, unit) in name.encode_utf16().enumerate() {
            s[160 + 2 * i..162 + 2 * i].copy_from_slice(&unit.to_le_bytes());
        }
        s[208..252].fill(0);
        profile::write_crc(&mut s);
        s
    }

    fn parsed(sector: &[u8]) -> ProfileSettings {
        ProfileSettings::parse(sector, 11).unwrap()
    }

    /// The settings of `profile` with another first DPI level.
    fn edited(state: &MouseState, profile: u8) -> ProfileSettings {
        let mut settings = state.profiles[profile as usize - 1].settings.clone();
        settings.dpi_levels[0] = 3250;
        settings
    }

    fn forget_test_files() {
        let _ = std::fs::remove_dir_all(config::config_dir());
    }

    /// Opening the mouse page again reads the profiles once, not every time (issue #156): until PeriHub sends a
    /// change, only the active profile and DPI are asked again.
    #[test]
    fn the_profiles_are_read_again_only_after_a_change() {
        let (fake, _sim) = sim_transport(Sim::g502(), None);
        let written = fake.written.clone();
        let dev = HidppDevice::new(fake, models::WIRED_INDEX, true).unwrap();
        let mut task = MouseTask::open(dev, model_of(G502_HERO), false).unwrap();
        let sent = || written.lock().unwrap().len();

        let before = sent();
        let first = task.state().unwrap();
        let whole = sent() - before;
        assert!(whole > 50, "the whole memory: {whole} requests");

        let before = sent();
        let again = task.state().unwrap();
        assert_eq!(sent() - before, 3, "active profile, DPI level and DPI only");
        assert_eq!(serde_json::to_string(&again.profiles).unwrap(), serde_json::to_string(&first.profiles).unwrap());

        task.set_active_dpi_index(1).unwrap();
        let before = sent();
        task.state().unwrap();
        assert_eq!(sent() - before, whole, "a change sent: everything is read again");
    }

    /// A mode check whose write Windows leaves pending opens the mouse again instead of ending its thread
    /// (issue #156).
    #[test]
    fn a_stalled_mode_check_keeps_the_mouse() {
        struct Stalls(FakeDevice, Arc<std::sync::atomic::AtomicBool>);
        impl crate::hidpp::Transport for Stalls {
            fn write(&self, data: &[u8]) -> Result<()> {
                if self.1.swap(false, Ordering::SeqCst) {
                    return Err(Error::Hid(hidapi::HidError::HidApiError {
                        message: "hid_write/WaitForSingleObject: (0x000003E5) Overlapped I/O operation is in progress."
                            .into(),
                    }));
                }
                self.0.write(data)
            }
            fn read_timeout(&self, buf: &mut [u8], millis: i32) -> Result<usize> {
                self.0.read_timeout(buf, millis)
            }
        }
        let stall = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (fake, sim) = sim_transport(Sim::g502(), None);
        let mut dev = HidppDevice::new(Stalls(fake, stall.clone()), models::WIRED_INDEX, true).unwrap();
        let reopened = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = reopened.clone();
        dev.reopen_with(Box::new(move || {
            flag.store(true, Ordering::SeqCst);
            // The same simulated mouse behind a new connection.
            let mouse = sim.clone();
            let features = mouse.lock().unwrap().features;
            Ok(Box::new(FakeDevice::new(move |request| {
                let (index, function) = (request[2] as usize, request[3] >> 4);
                match mouse.lock().unwrap().answer(features[index], function, &request[4..]) {
                    Ok(payload) => vec![reply(request, &payload)],
                    Err(_) => Vec::new(),
                }
            })) as Box<dyn crate::hidpp::Transport>)
        }));
        let mut task = MouseTask::open(dev, model_of(G502_HERO), false).unwrap();
        stall.store(true, Ordering::SeqCst);
        task.last_mode_check = Instant::now() - MODE_CHECK;
        task.tick().expect("the thread goes on");
        assert!(reopened.load(Ordering::SeqCst));
    }

    #[test]
    fn a_save_writes_only_that_profile_when_the_mouse_has_a_profile_list() {
        let (mut task, sim) = open_sim(Sim::g502(), G502_HERO, false);
        let state = task.state().unwrap();
        assert_eq!(state.profile_list, ProfileList::Own);
        let before = sim.lock().unwrap().user.clone();

        let state = task.save_profile(2, &edited(&state, 2)).unwrap();
        assert_eq!(state.profiles[1].settings.dpi_levels[0], 3250);
        let mouse = sim.lock().unwrap();
        assert_eq!(mouse.written, [2]);
        assert!(mouse.selected.is_empty(), "profile 2 is not the active one");
        for sector in (0..16).filter(|&s| s != 2) {
            assert_eq!(mouse.user[sector], before[sector], "sector {sector}");
        }
        drop(mouse);

        // The active profile is loaded again, through another profile of the mouse's own memory.
        task.save_profile(1, &edited(&state, 1)).unwrap();
        assert_eq!(sim.lock().unwrap().selected, [[0, 2], [0, 1]]);
        forget_test_files();
    }

    #[test]
    fn a_mouse_nothing_was_saved_to_shows_its_factory_profiles() {
        let mut sim = Sim::g502().blank();
        // A profile left from an older list is not what the mouse uses.
        sim.user[2] = g502_memory().0[2].clone();
        let factory: Vec<ProfileSettings> = (1..=5).map(|n| parsed(&sim.factory(n))).collect();
        let (mut task, sim) = open_sim(sim, G502_HERO, false);

        let state = task.state().unwrap();
        assert_eq!(state.profile_list, ProfileList::Factory);
        assert_eq!(state.active_profile, 1);
        assert_eq!(state.profiles.iter().map(|p| p.enabled).collect::<Vec<_>>(), [true, true, true, false, false]);
        for (profile, factory) in state.profiles.iter().zip(&factory) {
            assert_eq!(&profile.settings, factory, "profile {}", profile.number);
        }

        // Profiles are selected among the factory ones.
        task.set_active_profile(3).unwrap();
        assert_eq!(sim.lock().unwrap().selected, [[1, 3]]);
        assert!(sim.lock().unwrap().written.is_empty());
    }

    #[test]
    fn a_mouse_that_refuses_to_read_a_missing_profile_list_is_read_too() {
        let mut sim = Sim::g502().blank();
        sim.refuses_blank_list = true;
        let (mut task, _) = open_sim(sim, G502_HERO, false);
        assert_eq!(task.state().unwrap().profile_list, ProfileList::Factory);
    }

    #[test]
    fn only_the_factory_profiles_can_be_selected_without_a_profile_list() {
        let (memory, onboard) = g502_memory();
        let sim = Sim::new(memory, OnboardInfo { rom_profile_count: 2, ..onboard }).blank();
        let (mut task, sim) = open_sim(sim, G502_HERO, false);
        task.set_active_profile(2).unwrap();
        assert!(task.set_active_profile(3).is_err());
        assert_eq!(sim.lock().unwrap().selected, [[1, 2]]);
        // Profiles past the factory ones start as copies of the first.
        let state = task.state().unwrap();
        assert_eq!(state.profiles[4].settings, state.profiles[0].settings);
    }

    #[test]
    fn the_first_save_creates_the_profile_list() {
        let mut sim = Sim::g502().blank();
        sim.user[4] = g502_memory().0[4].clone();
        let factory: Vec<Vec<u8>> = (0..=5).map(|n| if n == 0 { Vec::new() } else { sim.factory(n) }).collect();
        let (mut task, sim) = open_sim(sim, G502_HERO, false);
        let state = task.state().unwrap();

        let state = task.save_profile(2, &edited(&state, 2)).unwrap();
        assert_eq!(state.profile_list, ProfileList::Own);
        assert_eq!(state.active_profile, 1);
        assert_eq!(state.profiles[1].settings.dpi_levels[0], 3250);
        assert_eq!(state.profiles.iter().map(|p| p.enabled).collect::<Vec<_>>(), [true, true, true, false, false]);

        let mouse = sim.lock().unwrap();
        // Every other profile gets its factory copy, then the saved one, and the list last.
        assert_eq!(mouse.written, [1, 3, 4, 5, 2, 0]);
        for n in [1, 3, 4, 5] {
            assert_eq!(mouse.user[n], factory[n], "profile {n}");
        }
        let mut expected = parsed(&factory[2]);
        expected.dpi_levels[0] = 3250;
        assert_eq!(parsed(&mouse.user[2]), expected);
        assert!(profile::crc_is_valid(&mouse.user[0]));
        assert_eq!(profile::directory_sectors(&mouse.user[0], 5), [1, 2, 3, 4, 5]);
        // From factory profile 1 to profile 1 of its own memory.
        assert_eq!(mouse.selected, [[0, 1]]);
        drop(mouse);

        // From now on a save writes that profile only.
        sim.lock().unwrap().written.clear();
        task.save_profile(3, &edited(&state, 3)).unwrap();
        assert_eq!(sim.lock().unwrap().written, [3]);
        forget_test_files();
    }

    #[test]
    fn enabling_a_profile_creates_the_missing_list_too() {
        let (mut task, sim) = open_sim(Sim::g502().blank(), G502_HERO, false);
        let state = task.set_profile_enabled(4, true).unwrap();
        assert_eq!(state.profile_list, ProfileList::Own);
        assert_eq!(state.profiles.iter().map(|p| p.enabled).collect::<Vec<_>>(), [true, true, true, true, false]);
        let mouse = sim.lock().unwrap();
        assert_eq!(mouse.written, [1, 2, 3, 4, 5, 0]);
        assert_eq!(mouse.selected, [[0, 1]]);
        forget_test_files();
    }

    #[test]
    fn a_profile_that_was_never_saved_gets_its_factory_copy_before_it_is_enabled() {
        let mut sim = Sim::g502();
        sim.user[0] = profile::build_directory(&[true, true, true, false, true], 256);
        sim.user[4] = vec![0xFF; 256];
        let factory = sim.factory(4);
        let (mut task, sim) = open_sim(sim, G502_HERO, false);

        task.set_profile_enabled(4, true).unwrap();
        let mouse = sim.lock().unwrap();
        assert_eq!(mouse.written, [4, 0]);
        assert_eq!(mouse.user[4], factory);
        drop(mouse);

        // Disabling writes the list only, and so does enabling a profile that is there.
        sim.lock().unwrap().written.clear();
        task.set_profile_enabled(4, false).unwrap();
        task.set_profile_enabled(4, true).unwrap();
        assert_eq!(sim.lock().unwrap().written, [0, 0]);
        forget_test_files();
    }

    #[test]
    fn restoring_factory_settings_writes_nothing_to_a_mouse_without_a_profile_list() {
        let (mut task, sim) = open_sim(Sim::g502().blank(), G502_HERO, false);
        assert_eq!(task.restore_factory_profile(2).unwrap().profile_list, ProfileList::Factory);
        assert!(sim.lock().unwrap().written.is_empty());
    }

    #[test]
    fn a_damaged_profile_list_is_never_taken_for_a_blank_one() {
        let mut sim = Sim::g502();
        // A list with its entries and a checksum that does not match.
        sim.user[0][254] ^= 0xFF;
        let saved: Vec<ProfileSettings> = (1..=5).map(|n| parsed(&sim.user[n])).collect();
        let (mut task, sim) = open_sim(sim, G502_HERO, false);
        assert_eq!(task.info.profile_list, ProfileList::Damaged);

        // Read as before: the profiles in the mouse's memory, all enabled.
        let state = task.state().unwrap();
        assert_eq!(state.profile_list, ProfileList::Damaged);
        assert!(state.profiles.iter().all(|p| p.enabled));
        for (profile, saved) in state.profiles.iter().zip(&saved) {
            assert_eq!(&profile.settings, saved);
        }

        // Nothing is written over it: no profile, no factory copies, no new list.
        let error = task.save_profile(2, &edited(&state, 2)).unwrap_err().to_string();
        assert!(error.contains("damaged"), "{error}");
        assert!(task.set_profile_enabled(2, false).is_err());
        assert!(task.restore_factory_profile(2).is_err());
        assert!(sim.lock().unwrap().written.is_empty());

        // Profiles are still selected in the mouse's own memory.
        task.set_active_profile(2).unwrap();
        assert_eq!(sim.lock().unwrap().selected, [[0, 2]]);
        forget_test_files();
    }

    /// The G502 X Wireless of issue #15, as its test report describes it.
    fn g502_x() -> Sim {
        let (memory, onboard) = g502_memory();
        Sim::new(memory, OnboardInfo { rom_profile_count: 2, ..onboard }).resized(255, 3)
    }

    /// A memory PeriHub can write but has never saved to on a real mouse: format 2 in 255-byte
    /// sectors, on a model that was not tested as a whole.
    fn untested_memory() -> Sim {
        let (memory, onboard) = g502_memory();
        Sim::new(memory, OnboardInfo { rom_profile_count: 2, ..onboard }).resized(255, 2)
    }

    #[test]
    fn a_model_nobody_tested_is_supported_when_its_memory_format_was_tested() {
        // The G502 X PLUS with the G502 X Wireless's memory: format 3, 255-byte sectors.
        let (mut task, sim) = open_sim(g502_x(), G502_X_PLUS, false);
        assert!(task.info.verified && task.info.writable && !task.info.experimental);
        let state = task.state().unwrap();
        task.save_profile(2, &edited(&state, 2)).unwrap();
        assert!(!task.pending_undo_path().exists(), "no 15-second undo");
        task.set_profile_enabled(3, false).unwrap();
        task.set_active_profile(2).unwrap();
        let mouse = sim.lock().unwrap();
        assert_eq!(mouse.written, [2, 0]);
        assert_eq!(mouse.selected, [[0, 2]]);
        drop(mouse);
        forget_test_files();
    }

    /// Profile format 5 in 255-byte sectors, the G502 X PLUS's (issue #149): the same layout where PeriHub writes.
    fn format_5() -> Sim {
        let (memory, onboard) = g502_memory();
        Sim::new(memory, OnboardInfo { rom_profile_count: 2, ..onboard }).resized(255, 5)
    }

    #[test]
    fn a_g502_x_plus_with_profile_format_5_is_supported_on_cable_and_experimental_through_a_receiver() {
        // With the cable: confirmed (format 5 in 255-byte sectors, issue #149), so saving is supported
        // (no 15-second undo) and changes one DPI level and the CRC.
        let (mut task, sim) = open_sim(format_5(), G502_X_PLUS, true);
        assert!(task.info.verified && task.info.writable && task.info.writable_format && !task.info.experimental);
        let before = sim.lock().unwrap().user.clone();
        let state = task.state().unwrap();
        task.save_profile(2, &edited(&state, 2)).unwrap();
        assert!(!task.pending_undo_path().exists(), "confirmed cable saves do not arm the experimental undo");
        {
            let mouse = sim.lock().unwrap();
            assert_eq!(mouse.written, [2]);
            // The first DPI level (bytes 3 and 4) and the CRC (253 and 254) of 255 bytes, nothing else.
            let changed: Vec<usize> = (0..255).filter(|&i| mouse.user[2][i] != before[2][i]).collect();
            assert_eq!(changed, [3, 4, 253, 254]);
        }
        forget_test_files();

        // Confirmed format: writable from the command line on its cable too.
        let (task, _) = open_sim(format_5(), G502_X_PLUS, false);
        assert!(task.info.verified && task.info.writable && task.info.writable_format && !task.info.experimental);
        // Through the receiver (the report of #149): experimental saves with backup and 15-second undo.
        let (mut task, sim) = open_sim_through(format_5(), G502_X_PLUS, true, true);
        assert!(task.info.verified && task.info.writable && task.info.writable_format && task.info.experimental);
        let before = sim.lock().unwrap().user.clone();
        let state = task.state().unwrap();
        task.save_profile(2, &edited(&state, 2)).unwrap();
        assert!(task.pending_undo_path().exists(), "the 15-second undo is armed through a receiver");
        task.undo_last_write().unwrap();
        assert_eq!(sim.lock().unwrap().user, before, "the backup goes back");
        forget_test_files();
    }

    /// The features of the G502 X PLUS of issue #490 that PeriHub uses: 0x2202 and 0x8061, not 0x2201 and 0x8060.
    const G502_X_PLUS_490: &[u16] = &[
        feature::ROOT,
        feature::FEATURE_SET,
        feature::DEVICE_INFO,
        feature::DEVICE_NAME,
        feature::EXTENDED_DPI,
        feature::RGB_EFFECTS,
        feature::ONBOARD_PROFILES,
        feature::EXTENDED_REPORT_RATE,
    ];

    /// A sector of the G502 X PLUS of issue #490, from the report made with its cable after a profile was saved to it.
    fn sector_490(id: u16) -> Vec<u8> {
        let path =
            concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/transcripts/logitech-g502-x-plus-format10.json");
        let transcript = crate::replay::Transcript::from_json(&std::fs::read_to_string(path).unwrap()).unwrap();
        let [hi, lo] = id.to_be_bytes();
        let mut sector = vec![0; 255];
        for pair in transcript.events.windows(2) {
            let (sent, got) = (pair[0].bytes().unwrap(), pair[1].bytes().unwrap());
            // 0x8100 is at index 0x0C: function 5 reads 16 bytes of a sector.
            if pair[0].op == crate::replay::Op::Write && sent[2..6] == [0x0C, 0x5B, hi, lo] {
                let offset = u16::from_be_bytes([sent[6], sent[7]]) as usize;
                sector[offset..offset + 16].copy_from_slice(&got[4..20]);
            }
        }
        sector
    }

    /// The mouse of issue #490 with nothing saved to it: format 10, 255-byte sectors, a blank memory and its real
    /// factory profile 1. The rest of its factory memory was not read: profile 2 is made up as a copy of 1.
    fn format_10() -> Sim {
        let factory = sector_490(ROM_SECTOR_BASE + 1);
        let (_, onboard) = g502_memory();
        let onboard = OnboardInfo { profile_format: 10, sector_size: 255, rom_profile_count: 2, ..onboard };
        let mut sim = Sim::new(vec![factory.clone(); 16], onboard).blank();
        sim.rom.insert(ROM_SECTOR_BASE + 1, factory.clone());
        sim.rom.insert(ROM_SECTOR_BASE + 2, factory);
        sim.features = G502_X_PLUS_490;
        // The answers of the report: 100 to 44000 DPI in 957 values on both axes, 125 to 1000 Hz, one 0x8071 zone.
        sim.dpi_axes = vec![0, 0x05, 0x0D];
        sim.dpi_list = vec![
            0x00, 0x64, 0xE0, 0x01, 0x00, 0xC8, 0xE0, 0x02, 0x01, 0xF4, 0xE0, 0x05, 0x03, 0xE8, 0xE0, 0x0A, 0x07, 0xD0,
            0xE0, 0x14, 0x13, 0x88, 0xE0, 0x32, 0x27, 0x10, 0xE0, 0x64, 0x4E, 0x20, 0xE0, 0x7D, 0x7D, 0x00, 0xE0, 0xC8,
            0xAB, 0xE0, 0x00, 0x00,
        ];
        sim.dpi_now = vec![0, 0x06, 0x40, 0x06, 0x40, 0x06, 0x40, 0xFF, 0xFF, 0];
        sim.rate_masks = [0x0F, 0x0F];
        sim.rate_in_use = [3, 3];
        sim.rgb_info = vec![0xFF, 0x00, 0x01, 0x00, 0x33, 0x00, 0x04, 0x05];
        sim.rgb_zones = vec![vec![0x00, 0x00, 0x00, 0x01, 0x04, 0x01]];
        sim.rgb_effects = vec![vec![
            vec![0x00, 0x00, 0x00, 0x00],
            vec![0x00, 0x01, 0x00, 0x01],
            vec![0x00, 0x02, 0x00, 0x0A, 0xC0, 0x01, 0x1E, 0x0B],
            vec![0x00, 0x03, 0x00, 0x03, 0xC0, 0x05, 0x03, 0xE0],
        ]];
        sim
    }

    /// The same mouse with five profiles in its list, the one the G502 X Wireless of issue #125 had in format 10, byte
    /// for byte. The profiles are the factory one with a CRC, whose Y axis and polling rates are blank.
    fn format_10_with_a_list() -> Sim {
        let mut sim = format_10();
        let mut list = vec![0xFF; 255];
        for n in 1..=5u8 {
            let at = 4 * (n as usize - 1);
            list[at..at + 4].copy_from_slice(&[0x00, n, (n == 1) as u8, 0xFF]);
        }
        list[253..].copy_from_slice(&[0x40, 0x37]);
        assert!(profile::crc_is_valid(&list), "the CRC of issue #125");
        sim.user[0] = list;
        for n in 1..=5 {
            sim.user[n] = sim.factory(1);
        }
        sim.active = [0, 1];
        sim
    }

    /// The mouse of issue #490 after Logitech's Onboard Memory Manager saved profile 1: its real list and profile.
    /// DPI 400 to 4800 on both axes, 250 Hz with the cable and 500 Hz through the receiver.
    fn format_10_as_saved() -> Sim {
        let mut sim = format_10();
        sim.user[0] = sector_490(0);
        sim.user[1] = sector_490(1);
        sim.active = [0, 1];
        sim.rate_in_use = [1, 2];
        sim
    }

    /// Saves profile 1 of `sim` after `edit`: the sector before and after, and the bytes that changed.
    fn save_format_10(sim: Sim, edit: impl Fn(&mut ProfileSettings)) -> (Vec<u8>, Vec<u8>, Vec<usize>) {
        let (mut task, sim) = open_sim(sim, G502_X_PLUS, true);
        let before = sim.lock().unwrap().user[1].clone();
        let mut settings = task.state().unwrap().profiles[0].settings.clone();
        edit(&mut settings);
        let saved = task.save_profile(1, &settings).unwrap();
        assert_eq!(saved.profiles[0].settings, settings, "read back");
        let after = sim.lock().unwrap().user[1].clone();
        assert!(profile::crc_is_valid(&after));
        forget_test_files();
        let changed = (0..255).filter(|&i| after[i] != before[i]).collect();
        (before, after, changed)
    }

    /// The five levels of an axis of a format 10 profile: X from byte 3, Y from byte 86.
    fn axis(sector: &[u8], at: usize) -> [u16; 5] {
        std::array::from_fn(|i| u16::from_le_bytes([sector[at + 2 * i], sector[at + 2 * i + 1]]))
    }

    #[test]
    fn a_dpi_level_changed_in_format_10_changes_on_both_axes() {
        let (_, after, changed) = save_format_10(format_10_as_saved(), |s| s.dpi_levels[2] = 1600);
        assert_eq!(axis(&after, 3), [400, 850, 1600, 2600, 4800]);
        assert_eq!(axis(&after, 86), [400, 850, 1600, 2600, 4800]);
        assert_eq!(changed, [7, 8, 90, 91, 253, 254], "level 3 of each axis and the CRC");
    }

    #[test]
    fn a_dpi_level_left_alone_in_format_10_keeps_its_own_y() {
        let mut sim = format_10_as_saved();
        sim.user[1][88..90].copy_from_slice(&900u16.to_le_bytes());
        profile::write_crc(&mut sim.user[1]);
        let (_, after, _) = save_format_10(sim, |s| s.dpi_levels[2] = 1600);
        assert_eq!(axis(&after, 86), [400, 900, 1600, 2600, 4800]);
    }

    #[test]
    fn a_dpi_change_on_a_blank_y_axis_in_format_10_fills_all_of_it() {
        // Profile 1 as the factory one, whose Y levels are ff: Logitech's software writes all five.
        let mut sim = format_10_as_saved();
        sim.user[1] = sim.factory(1);
        let (before, after, _) = save_format_10(sim, |s| s.dpi_levels[4] = 44000);
        assert_eq!(axis(&before, 86), [0xFFFF; 5]);
        assert_eq!(axis(&after, 86), [800, 1200, 1600, 2400, 44000]);
        assert_eq!(axis(&after, 3), axis(&after, 86));
    }

    #[test]
    fn the_polling_rate_of_a_format_10_profile_is_the_one_of_the_connection() {
        // Byte 0 is 1 (1000 Hz in the older formats) in this profile, whatever the connection.
        for (receiver, interval) in [(false, 4), (true, 2)] {
            let (mut task, _) = open_sim_through(format_10_as_saved(), G502_X_PLUS, true, receiver);
            assert_eq!(task.state().unwrap().profiles[0].settings.report_rate_ms, interval, "receiver: {receiver}");
        }
        // A profile with neither rate, as the factory ones, has what byte 0 says.
        let mut sim = format_10_as_saved();
        sim.user[1] = sim.factory(1);
        let (mut task, _) = open_sim(sim, G502_X_PLUS, true);
        assert_eq!(task.state().unwrap().profiles[0].settings.report_rate_ms, 1);
        forget_test_files();
    }

    #[test]
    fn a_polling_rate_changed_in_format_10_is_saved_for_the_cable_and_the_receiver() {
        let (_, after, changed) = save_format_10(format_10_as_saved(), |s| s.report_rate_ms = 1);
        assert_eq!(after[20..22], [3, 3], "1000 Hz as 0x8061 indexes");
        assert_eq!(changed, [20, 21, 253, 254], "byte 0 stays as Logitech's software leaves it");
    }

    #[test]
    fn a_save_that_changes_neither_in_format_10_leaves_both_rates_and_the_y_axis() {
        let (_, after, changed) =
            save_format_10(format_10_as_saved(), |s| s.buttons[6] = ButtonAction::Mouse { button: 4 });
        assert_eq!(changed, [59, 253, 254], "button 7 and the CRC");
        assert_eq!(after[20..22], [2, 1], "500 Hz through the receiver, 250 Hz with the cable");
    }

    #[test]
    fn the_number_of_dpi_levels_of_a_format_10_profile_cannot_be_changed_yet() {
        let (mut task, sim) = open_sim(format_10_as_saved(), G502_X_PLUS, true);
        let mut settings = task.state().unwrap().profiles[0].settings.clone();
        settings.dpi_levels.pop();
        let error = task.save_profile(1, &settings).unwrap_err().to_string();
        assert!(error.contains("number of DPI levels"), "{error}");
        assert!(sim.lock().unwrap().written.is_empty() && !task.pending_undo_path().exists());
        forget_test_files();
    }

    #[test]
    fn a_format_10_mouse_offers_the_polling_rates_both_connections_have() {
        // One choice sets both rates, so a rate only the cable has (1000 Hz here) is not one of them.
        let mut sim = format_10_as_saved();
        sim.rate_masks = [0x0F, 0x07];
        let (task, _) = open_sim(sim, G502_X_PLUS, true);
        assert_eq!(task.info.report_rates_ms, [2, 4, 8]);
        forget_test_files();
    }

    #[test]
    fn a_mouse_with_profile_format_10_is_saved_to_as_an_experimental_feature_and_undone() {
        // Both mice seen with this format: the G502 X Wireless is a model tested as a whole, with an older format.
        for product_id in [G502_X_PLUS, G502_X_WIRELESS] {
            let (mut task, sim) = open_sim(format_10_with_a_list(), product_id, true);
            assert!(task.info.writable && task.info.writable_format && task.info.experimental);
            assert!(!task.info.verified && !task.info.receiver_confirmed && !task.info.switches_back);
            // Its values come through 0x2202 and 0x8061.
            assert_eq!((task.info.dpi.min, task.info.dpi.max, task.info.dpi.list.len()), (100, 44000, 957));
            assert_eq!(task.info.report_rates_ms, [1, 2, 4, 8]);

            let before = sim.lock().unwrap().user.clone();
            let state = task.state().unwrap();
            assert_eq!(state.profile_list, ProfileList::Own);
            assert_eq!(
                state.profiles.iter().map(|p| p.enabled).collect::<Vec<_>>(),
                [true, false, false, false, false]
            );
            assert_eq!(state.profiles[0].settings.dpi_levels, [800, 1200, 1600, 2400, 3200]);

            let mut settings = state.profiles[0].settings.clone();
            settings.dpi_levels[4] = 44000;
            settings.report_rate_ms = 2;
            let saved = task.save_profile(1, &settings).unwrap();
            assert_eq!(saved.profiles[0].settings, settings, "read back");
            assert!(task.pending_undo_path().exists(), "the 15-second undo is armed");
            {
                let mouse = sim.lock().unwrap();
                assert_eq!(mouse.written, [1], "the profile only: the list is never written");
                // Level 5 (little-endian, as in format 5), the polling rate of both connections, the Y axis, which was
                // blank, and the CRC. Byte 0, the LED blocks (0x0F and 0x10), byte 252 and the rest stay as they were.
                let changed: Vec<usize> = (0..255).filter(|&i| mouse.user[1][i] != before[1][i]).collect();
                assert_eq!(changed, [vec![11, 12, 20, 21], (86..96).collect(), vec![253, 254]].concat());
                assert_eq!(mouse.user[1][20..22], [2, 2]);
                assert_eq!(mouse.user[1][11..13], 44000u16.to_le_bytes());
                assert_eq!(mouse.user[1][208..253], sector_490(ROM_SECTOR_BASE + 1)[208..253]);
                assert!(profile::crc_is_valid(&mouse.user[1]));
            }
            task.undo_last_write().unwrap();
            assert_eq!(sim.lock().unwrap().user, before, "every sector is back");
            assert!(!task.pending_undo_path().exists());
            forget_test_files();
        }
    }

    #[test]
    fn a_mouse_with_profile_format_10_is_saved_only_values_it_offers() {
        let (mut task, sim) = open_sim(format_10_with_a_list(), G502_X_WIRELESS, true);
        let current = task.state().unwrap().profiles[0].settings.clone();
        // 10050 is between two values of the list (steps of 100 there); 44200 is past its end.
        for (dpi, why) in [(10050, "not one of the values this mouse offers"), (44200, "outside the 100–44000 range")]
        {
            let mut settings = current.clone();
            settings.dpi_levels[0] = dpi;
            let error = task.save_profile(1, &settings).unwrap_err().to_string();
            assert!(error.contains(why), "{error}");
        }
        // Neither LED block of the profile is known to be the mouse's light, on a model tested with another format too.
        let mut settings = current.clone();
        settings.leds[0] = LedEffect::Off;
        assert!(task.save_profile(1, &settings).unwrap_err().to_string().contains("no such LED zone"));
        // The list is left alone.
        assert!(task.set_profile_enabled(2, true).is_err());
        assert!(sim.lock().unwrap().written.is_empty());
        forget_test_files();
    }

    #[test]
    fn the_light_of_a_g502_x_plus_in_format_10_is_saved_and_undone() {
        let (fake, sim) = sim_transport(format_10_as_saved(), None);
        let requests = fake.written.clone();
        let dev = HidppDevice::new(fake, models::WIRED_INDEX, true).unwrap();
        let mut task = MouseTask::open(dev, model_of(G502_X_PLUS), true).unwrap();
        assert_eq!(zones_of(&task.info), [(0, 1, feature::RGB_EFFECTS, Some(1))]);
        // What the mouse lists, and what its profile holds besides.
        let zone = &task.info.led_zones[0];
        assert_eq!((&zone.effects[..], &zone.saved_effects[..]), (&[0, 1, 10, 3][..], &[4, 0x0F, 0x10][..]));

        let before = sim.lock().unwrap().user.clone();
        let current = task.state().unwrap().profiles[0].settings.clone();
        assert_eq!(current.leds, [LedEffect::PulsarPoint, LedEffect::PulsarPoint]);
        for effect in [
            LedEffect::Fixed { color: crate::color::Rgb { r: 0x12, g: 0x34, b: 0x56 } },
            LedEffect::Wave,
            LedEffect::Off,
        ] {
            let mut settings = current.clone();
            settings.leds[1] = effect.clone();
            sim.lock().unwrap().written.clear();
            let saved = task.save_profile(1, &settings).unwrap();
            assert_eq!(saved.profiles[0].settings.leds, [effect.clone(), effect], "both blocks");
            {
                let mouse = sim.lock().unwrap();
                assert_eq!(mouse.written, [1]);
                let changed = (0..255).filter(|&i| mouse.user[1][i] != before[1][i]);
                assert!(changed.clone().count() > 8 && changed.clone().all(|i| (208..255).contains(&i)));
            }
            task.undo_last_write().unwrap();
            assert_eq!(sim.lock().unwrap().user, before, "every sector is back");
        }
        // The other block alone is not the light, and 0x8071 itself is still only read.
        let mut settings = current.clone();
        settings.leds[0] = LedEffect::Off;
        assert!(task.save_profile(1, &settings).unwrap_err().to_string().contains("no such LED zone"));
        assert!(task.preview_led(0, &LedEffect::Off).is_err());
        let index = G502_X_PLUS_490.iter().position(|&f| f == feature::RGB_EFFECTS).unwrap() as u8;
        for request in requests.lock().unwrap().iter().filter(|r| r[2] == index) {
            assert_eq!(request[3] >> 4, 0, "{request:02x?}");
        }
        forget_test_files();
    }

    /// Issue #490: Logitech's Onboard Memory Manager saved to this mouse through its receiver, and PeriHub had saved to it
    /// with its cable. Over the radio it is an experimental feature, with everything that protects such a save.
    #[test]
    fn a_g502_x_plus_in_format_10_is_saved_to_through_its_receiver_and_undone() {
        let (mut task, sim) = open_sim_through(format_10_as_saved(), G502_X_PLUS, true, true);
        assert!(task.info.receiver && task.info.writable && task.info.writable_format && task.info.experimental);
        assert!(!task.info.verified && !task.info.receiver_confirmed && !task.info.switches_back);
        assert!(task.info.cable_confirmed, "the cable is what a tester confirmed");

        let before = sim.lock().unwrap().user.clone();
        let mut settings = task.state().unwrap().profiles[0].settings.clone();
        assert_eq!(settings.report_rate_ms, 2, "the rate of the receiver, 500 Hz");
        settings.dpi_levels[4] = 5000;
        settings.report_rate_ms = 1;
        settings.leds[1] = LedEffect::Wave;
        let saved = task.save_profile(1, &settings).unwrap().profiles[0].settings.clone();
        assert_eq!((saved.dpi_levels, saved.report_rate_ms), (settings.dpi_levels.clone(), 1), "read back");
        assert_eq!(saved.leds, [LedEffect::Wave, LedEffect::Wave]);
        assert!(task.pending_undo_path().exists(), "the 15-second undo is armed");
        {
            let mouse = sim.lock().unwrap();
            assert_eq!(mouse.written, [1], "the profile only");
            let levels = [400, 850, 1250, 2600, 5000];
            assert_eq!((axis(&mouse.user[1], 3), axis(&mouse.user[1], 86)), (levels, levels), "X and Y");
            assert_eq!(mouse.user[1][20..22], [3, 3], "the rate of both connections");
            assert!(profile::crc_is_valid(&mouse.user[1]));
        }
        task.undo_last_write().unwrap();
        assert_eq!(sim.lock().unwrap().user, before, "every sector is back");
        assert!(!task.pending_undo_path().exists());
        // The profile list is left alone, as with the cable.
        assert!(task.set_profile_enabled(2, true).is_err());
        assert_eq!(sim.lock().unwrap().user, before);
        forget_test_files();
    }

    /// A macro that goes on in a second sector has no report in format 10 on any connection (issue #490): it is not tried
    /// over the radio on top of that.
    #[test]
    fn a_macro_longer_than_a_sector_needs_the_cable_in_format_10() {
        use crate::hidpp::macros::MacroStep;
        // 42 key presses and the end: the 253 bytes of a sector before its CRC. One command more is too long.
        let fits = typing(42);
        let mut long = fits.clone();
        long.press.push(MacroStep::Noop);
        assert_eq!((fits.size(), long.size()), (253, 254));

        let (mut task, sim) = open_sim_through(format_10_as_saved(), G502_X_PLUS, true, true);
        let state = task.state().unwrap();
        let before = sim.lock().unwrap().user.clone();
        let error = task.save_profile(1, &with_macro(&state, 1, long.clone())).unwrap_err().to_string();
        assert!(error.contains("longer than 253 bytes") && error.contains("USB cable"), "{error}");
        assert!(error.contains("Nothing was saved"), "{error}");
        assert_eq!(sim.lock().unwrap().user, before);
        assert!(!task.pending_undo_path().exists());
        let saved = task.save_profile(1, &with_macro(&state, 1, fits.clone())).unwrap();
        let ButtonAction::Macro { content, .. } = &saved.profiles[0].settings.buttons[5] else { panic!("no macro") };
        assert_eq!(content.as_ref(), Some(&fits));
        assert_eq!(sim.lock().unwrap().written.len(), 2, "one macro sector and the profile");
        forget_test_files();

        // With the cable it is saved, as before.
        let (mut task, sim) = open_sim(format_10_as_saved(), G502_X_PLUS, true);
        let state = task.state().unwrap();
        task.save_profile(1, &with_macro(&state, 1, long)).unwrap();
        assert_eq!(sim.lock().unwrap().written.len(), 3, "two macro sectors and the profile");
        forget_test_files();
    }

    /// Macros are written one after the other, and one that does not fit in the rest of a sector goes on in the next: not
    /// through this receiver, where each short macro stays in one sector.
    #[test]
    fn short_macros_are_not_split_over_two_sectors_through_the_receiver_in_format_10() {
        let two = |state: &MouseState| {
            let mut settings = with_macro(state, 1, typing(30));
            settings.buttons[7] = ButtonAction::Macro { sector: 0, offset: 0, content: Some(typing(31)) };
            settings
        };
        for receiver in [true, false] {
            let (mut task, sim) = open_sim_through(format_10_as_saved(), G502_X_PLUS, true, receiver);
            let state = task.state().unwrap();
            let saved = task.save_profile(1, &two(&state)).unwrap().profiles[0].settings.clone();
            let mouse = sim.lock().unwrap();
            for (button, count) in [(5, 30), (7, 31)] {
                let ButtonAction::Macro { sector, offset, content } = &saved.buttons[button] else {
                    panic!("no macro")
                };
                assert_eq!(content.as_ref(), Some(&typing(count)));
                let read = |id: u16| Ok(mouse.user[id as usize].clone());
                let sectors = macros::sectors_used(read, *sector, *offset).unwrap();
                let split = !receiver && button == 7;
                assert_eq!(sectors.len(), if split { 2 } else { 1 }, "receiver {receiver}, button {button}");
            }
            assert_eq!(mouse.written.len(), 3, "two macro sectors and the profile");
            drop(mouse);
            forget_test_files();
        }
    }

    #[test]
    fn a_g502_x_plus_in_format_10_with_a_low_battery_is_not_saved_to_through_its_receiver() {
        let mut sim = format_10_as_saved();
        sim.features = Box::leak([G502_X_PLUS_490, &[feature::BATTERY_STATUS]].concat().into_boxed_slice());
        sim.battery = vec![0x0A, 0x05, 0x00]; // 10 %, discharging
        let (mut task, sim) = open_sim_through(sim, G502_X_PLUS, true, true);
        let mut settings = task.state().unwrap().profiles[0].settings.clone();
        settings.dpi_levels[4] = 5000;
        let error = task.save_profile(1, &settings).unwrap_err().to_string();
        assert!(error.contains("nothing was saved: the battery is at 10%"), "{error}");
        assert!(sim.lock().unwrap().written.is_empty() && !task.pending_undo_path().exists());
        forget_test_files();
    }

    /// The mouse goes away once the profile is written, before it is read back: out of range, turned off or unplugged. The
    /// backup goes back by itself on whichever connection it is back.
    #[test]
    fn a_g502_x_plus_in_format_10_that_goes_away_during_a_save_gets_its_backup_back_on_either_connection() {
        for (saved_through_receiver, back_through_receiver) in [(true, true), (true, false), (false, true)] {
            let mut sim = format_10_as_saved();
            sim.asleep_after_writes = Some(1);
            let (mut task, sim) = open_sim_through(sim, G502_X_PLUS, true, saved_through_receiver);
            let before = sim.lock().unwrap().user.clone();
            let mut settings = task.state().unwrap().profiles[0].settings.clone();
            settings.dpi_levels[4] = 5000;
            let error = task.save_profile(1, &settings).unwrap_err().to_string();
            assert!(error.contains("stopped answering in the middle of the save"), "{error}");
            assert_ne!(sim.lock().unwrap().user[1], before[1], "the new profile is in the mouse");
            assert!(task.pending_undo_path().exists(), "the save is marked as not kept");
            drop(task);

            {
                let mut mouse = sim.lock().unwrap();
                mouse.gone.store(false, Ordering::SeqCst);
                mouse.asleep_after_writes = None;
            }
            let fake = sim_connection(&sim, None);
            let dev = if back_through_receiver {
                HidppDevice::behind_receiver(fake, None, 1, true)
            } else {
                HidppDevice::new(fake, models::WIRED_INDEX, true)
            };
            let task = MouseTask::open(dev.unwrap(), model_of(G502_X_PLUS), true).unwrap();
            assert_eq!(sim.lock().unwrap().user, before, "{saved_through_receiver} {back_through_receiver}");
            assert!(!task.pending_undo_path().exists() && !task.info.pending_undo);
            forget_test_files();
        }
    }

    #[test]
    fn a_low_battery_blocks_radio_restore_and_preserves_pending_undo_until_recovered() {
        let mut sim = format_10_as_saved();
        sim.features = Box::leak([G502_X_PLUS_490, &[feature::BATTERY_STATUS]].concat().into_boxed_slice());
        sim.battery = vec![0x32, 0x05, 0x00]; // 50 %, discharging
        let (mut task, sim) = open_sim_through(sim, G502_X_PLUS, true, true);
        let before = sim.lock().unwrap().user.clone();
        let mut settings = task.state().unwrap().profiles[0].settings.clone();
        settings.dpi_levels[4] = 5000;
        task.save_profile(1, &settings).unwrap();
        let backup_id = task.backups()[0].id.clone();
        let mark_before = std::fs::read_to_string(task.pending_undo_path()).unwrap();
        drop(task);

        // Battery drops below 15% before the mouse is opened again through its receiver.
        {
            let mut mouse = sim.lock().unwrap();
            mouse.battery = vec![0x0A, 0x05, 0x00]; // 10 %, discharging
            mouse.written.clear();
        }
        let dev = HidppDevice::behind_receiver(sim_connection(&sim, None), None, 1, true).unwrap();
        let mut task = MouseTask::open(dev, model_of(G502_X_PLUS), true).unwrap();
        assert!(task.info.pending_undo, "failed undo on open must keep pending_undo set");
        assert!(task.pending_undo_path().exists(), "pending-undo mark must stay on disk");
        assert!(sim.lock().unwrap().written.is_empty(), "low battery must stop radio restore before any write");

        // Manual restore over the radio is also refused below 15% battery.
        let restore_err = task.restore_backup(&backup_id).unwrap_err().to_string();
        assert!(restore_err.contains("battery is at 10%"), "{restore_err}");
        assert!(sim.lock().unwrap().written.is_empty());

        // New saves are blocked while pending_undo is unresolved so the original backup mark is never overwritten.
        let save_err = task.save_profile(1, &settings).unwrap_err().to_string();
        assert!(save_err.contains("has not been undone yet"), "{save_err}");
        let factory_err = task.restore_factory_profile(1).unwrap_err().to_string();
        assert!(factory_err.contains("has not been undone yet"), "{factory_err}");
        assert_eq!(std::fs::read_to_string(task.pending_undo_path()).unwrap(), mark_before);
        drop(task);

        // Connected with its USB cable, the pending undo finishes automatically regardless of radio battery.
        let dev = HidppDevice::new(sim_connection(&sim, None), models::WIRED_INDEX, true).unwrap();
        let task = MouseTask::open(dev, model_of(G502_X_PLUS), true).unwrap();
        assert_eq!(sim.lock().unwrap().user, before);
        assert!(!task.pending_undo_path().exists() && !task.info.pending_undo);
        forget_test_files();
    }

    #[test]
    fn a_failed_undo_in_tick_marks_pending_undo_and_blocks_new_saves() {
        let mut sim = format_10_as_saved();
        sim.features = Box::leak([G502_X_PLUS_490, &[feature::BATTERY_STATUS]].concat().into_boxed_slice());
        sim.battery = vec![0x32, 0x05, 0x00]; // 50 %, discharging
        let (mut task, sim) = open_sim_through(sim, G502_X_PLUS, true, true);
        let before = sim.lock().unwrap().user.clone();
        let mut settings = task.state().unwrap().profiles[0].settings.clone();
        settings.dpi_levels[4] = 5000;
        task.save_profile(1, &settings).unwrap();
        let mark_before = std::fs::read_to_string(task.pending_undo_path()).unwrap();

        sim.lock().unwrap().battery = vec![0x0A, 0x05, 0x00]; // 10 %, discharging
        task.undo.expire();
        task.tick().unwrap();
        assert!(task.info.pending_undo, "failed undo in tick must set pending_undo");
        assert!(task.pending_undo_path().exists());
        assert!(!task.keep_changes(), "cannot keep a save whose undo already began");

        let save_err = task.save_profile(1, &settings).unwrap_err().to_string();
        assert!(save_err.contains("has not been undone yet"), "{save_err}");
        assert_eq!(std::fs::read_to_string(task.pending_undo_path()).unwrap(), mark_before);

        // Once battery recovers, retrying undo_last_write succeeds and clears pending_undo.
        sim.lock().unwrap().battery = vec![0x32, 0x05, 0x00];
        task.undo_last_write().unwrap();
        assert_eq!(sim.lock().unwrap().user, before);
        assert!(!task.info.pending_undo && !task.pending_undo_path().exists());
        forget_test_files();
    }

    #[test]
    fn the_light_of_another_format_or_another_model_is_only_shown() {
        // The same lights on a G502 X PLUS with older firmware, and on a mouse of format 10 that nobody has tried.
        let mut format_5 = format_10_as_saved();
        format_5.onboard.profile_format = 5;
        for (sim, product_id) in [(format_5, G502_X_PLUS), (format_10_as_saved(), G502_X_WIRELESS)] {
            let (mut task, sim) = open_sim(sim, product_id, true);
            assert_eq!(zones_of(&task.info), [(0, 1, feature::RGB_EFFECTS, None)]);
            assert!(task.info.led_zones[0].saved_effects.is_empty());
            let mut settings = task.state().unwrap().profiles[0].settings.clone();
            settings.leds[1] = LedEffect::Off;
            assert!(task.save_profile(1, &settings).unwrap_err().to_string().contains("no such LED zone"));
            assert!(sim.lock().unwrap().written.is_empty());
        }
        forget_test_files();
    }

    #[test]
    fn a_mouse_with_profile_format_10_and_nothing_saved_to_it_is_not_written_at_all() {
        // The mouse of issue #490, with its cable: the save is refused before anything is written, and says what to do.
        let (mut task, sim) = open_sim(format_10(), G502_X_PLUS, true);
        assert!(task.info.writable && task.info.experimental);
        let before = sim.lock().unwrap().user.clone();
        assert_eq!(before[0], [0xFF; 255]);
        let state = task.state().unwrap();
        assert_eq!(state.profile_list, ProfileList::Factory);
        let mut settings = state.profiles[0].settings.clone();
        settings.dpi_levels[0] = 900;
        assert_eq!(
            task.save_profile(1, &settings).unwrap_err().to_string(),
            "invalid value: nothing was saved: this mouse has never had profiles saved to its memory and uses its \
             factory ones. PeriHub creates that first profile list only on mice whose memory format has been tested: \
             save a profile once with Logitech G HUB (or Onboard Memory Manager), then try again"
        );
        assert!(task.set_profile_enabled(1, true).is_err());
        // Factory settings: the mouse uses them already, so nothing is sent.
        assert_eq!(task.restore_factory_profile(1).unwrap().profile_list, ProfileList::Factory);
        let mouse = sim.lock().unwrap();
        assert!(mouse.written.is_empty() && mouse.selected.is_empty() && mouse.writing.is_none());
        assert_eq!(mouse.user, before);
        drop(mouse);
        assert!(!task.pending_undo_path().exists());
        forget_test_files();
    }

    #[test]
    fn a_mouse_with_profile_format_10_is_only_read_from_the_command_line_and_through_an_untried_receiver() {
        // Through its receiver, the interface saves to the model a tester saved to with its cable (issue #490) only.
        for (product_id, in_the_interface) in [(G502_X_PLUS, None), (G502_X_WIRELESS, Some((true, true)))] {
            for (untested_saves, receiver) in in_the_interface.into_iter().chain([(false, true), (false, false)]) {
                let (mut task, sim) = open_sim_through(format_10_with_a_list(), product_id, untested_saves, receiver);
                assert!(!task.info.writable && task.info.writable_format && !task.info.experimental);
                assert!(!task.info.verified && !task.info.receiver_confirmed && !task.info.switches_back);
                // The model a tester saved to with its cable (issue #490), and not the other one.
                assert_eq!(task.info.cable_confirmed, product_id == G502_X_PLUS);
                // Profile 1 and factory profile 1 go in the test report until the format is confirmed.
                let reads = |address: &str| task.info.transcript.contains(&format!("5b {address}"));
                assert!(reads("00 01") && reads("01 01"));
                let settings = task.state().unwrap().profiles[0].settings.clone();
                assert!(task.save_profile(1, &settings).is_err());
                assert!(task.set_active_profile(1).is_err());
                let mouse = sim.lock().unwrap();
                assert!(mouse.written.is_empty() && mouse.selected.is_empty());
            }
        }
        forget_test_files();
    }

    #[test]
    fn a_memory_format_perihub_cannot_write_is_locked_down_to_the_hidpp_layer() {
        let (memory, onboard) = g502_memory();
        let format_6 = Sim::new(memory, onboard).resized(256, 6);
        let (mut task, sim) = open_sim(format_6, G502_X_PLUS, true);
        assert!(!task.info.verified && !task.info.writable && !task.info.experimental);
        let state = task.state().unwrap();
        assert!(task.save_profile(2, &edited(&state, 2)).is_err());
        assert!(task.set_active_profile(2).is_err());
        // Not even a call straight to the device gets through.
        assert!(task.dev.set_active_profile(false, 2).is_err());
        assert!(task.dev.set_onboard_mode(HOST_MODE).is_err());
        let mouse = sim.lock().unwrap();
        assert!(mouse.written.is_empty() && mouse.selected.is_empty());
    }

    #[test]
    fn the_feature_list_is_read_from_a_read_only_mouse_behind_a_receiver() {
        // Issue #22: a G903 HERO through its receiver, here with profile format 4 in 256-byte sectors (the 255-byte
        // one is confirmed, issue #315). PeriHub can write format 4, but nobody has tested this size: through the
        // receiver it only reads.
        let (memory, onboard) = g502_memory();
        let format_4 = Sim::new(memory.clone(), onboard.clone()).resized(256, 4);
        let (task, _) = open_sim_through(format_4, G502_X_PLUS, true, true);
        assert!(!task.info.writable && task.info.writable_format && !task.info.experimental);
        let ids: Vec<u16> = task.info.features.iter().map(|f| f.id).collect();
        assert_eq!(ids, SIM_FEATURES[1..]);
        // A format PeriHub cannot write, the same way.
        let format_6 = Sim::new(memory, onboard).resized(255, 6);
        let (task, _) = open_sim_through(format_6, G502_X_PLUS, true, true);
        assert!(!task.info.writable && !task.info.writable_format && !task.info.experimental);
        assert_eq!(task.info.features.len(), SIM_FEATURES.len() - 1);
    }

    // ---- The G903 HERO of issue #115: profile format 4, lights through 0x8071 ----

    const G903_HERO: u16 = 0xC091;

    /// The feature table of the G903 HERO, as the test report of issue #115 lists it (the same as in the debug log of
    /// libratbag's issue #774, a G903 HERO on its cable).
    const G903_FEATURES: &[u16] = &[
        feature::ROOT,
        0x0001,
        0x0003,
        0x0005,
        0x1D4B,
        0x0020,
        0x1001,
        feature::RGB_EFFECTS,
        feature::ONBOARD_PROFILES,
        0x8110,
        feature::REPORT_RATE,
        feature::ADJUSTABLE_DPI,
        0x00C2,
        0x1802,
        0x1803,
        0x1805,
        0x1806,
        0x1811,
        0x1830,
        0x1890,
        0x1891,
        0x18A1,
        0x1801,
        0x18B1,
        0x1DF3,
        0x1E00,
        0x1EB0,
        0x1863,
        0x1E22,
        0x2121,
        0x18C0,
    ];
    /// The type (flags) and version of each G903 HERO feature after the root.
    const G903_TABLE: &[(u8, u8)] = &[
        (0, 1),
        (0, 2),
        (0, 0),
        (0, 0),
        (0, 0),
        (0, 2),
        (0, 0),
        (0, 0),
        (0, 0),
        (0, 0),
        (0, 1),
        (0, 0),
        (0x60, 0),
        (0x60, 0),
        (0x60, 0),
        (0x60, 4),
        (0x60, 0),
        (0x60, 0),
        (0x60, 4),
        (0x60, 4),
        (0x60, 0),
        (0x60, 0),
        (0x60, 0),
        (0x60, 0),
        (0x40, 0),
        (0x60, 0),
        (0x60, 0),
        (0x60, 0),
        (0, 0),
        (0x60, 0),
    ];

    /// A G903 HERO as the test report of issue #115 shows it: its name, firmware, feature table, memory (format 4,
    /// 16 sectors of 255 bytes, 5 profiles, 1 factory profile, 12 buttons), DPI range, polling rates, active profile
    /// and its profile list, byte for byte (profile 1 enabled, 2 to 5 disabled). Its two 0x8071 zones (location 1
    /// with 4 effects, location 2 with 4 effects) are what a G903 HERO answered in libratbag's issue #774. Made up:
    /// the unit id (12 34 56 78, which the transcript leaves out), the ids of the zones' effects (off, fixed, colour
    /// cycle, breathing) and the profiles themselves (the G502's, in 255-byte sectors), which the report did not read.
    fn g903_hero() -> Sim {
        let (memory, _) = g502_memory();
        let onboard = OnboardInfo {
            memory_model: 1,
            profile_format: 4,
            macro_format: 1,
            profile_count: 5,
            rom_profile_count: 1,
            button_count: 12,
            sector_count: 16,
            sector_size: 255,
            has_gshift: true,
            has_dpi_shift: true,
        };
        let mut sim = Sim::new(memory, onboard).resized(255, 4);
        let mut list = vec![0xFF; 255];
        for n in 1..=5u8 {
            let at = 4 * (n as usize - 1);
            list[at..at + 4].copy_from_slice(&[0x00, n, (n == 1) as u8, 0xFF]);
        }
        list[253..].copy_from_slice(&[0x40, 0x37]);
        sim.user[0] = list;
        sim.features = G903_FEATURES;
        sim.table = G903_TABLE.to_vec();
        sim.name = "G903 LIGHTSPEED Wireless Gaming Mouse w/ HERO";
        sim.device_info = vec![0x03, 0x12, 0x34, 0x56, 0x78, 0x00, 0x0C, 0x40, 0x87, 0xC0, 0x91, 0, 0, 0, 0, 0];
        sim.firmware = vec![
            vec![0x01, b'B', b'L', b'1', 0x06, 0x01, 0x00, 0x13, 0, 0, 0, 0x04, 0x70, 0x72, 0xFE, 0],
            vec![0x00, b'M', b'P', b'M', 0x23, 0x01, 0x00, 0x13, 0x01, 0x40, 0x87, 0x04, 0x70, 0x72, 0xFE, 0],
            vec![0x05, 0, 0, 0, 0, 0, 0, 0xAE],
        ];
        sim.onboard_extra = vec![0x04];
        sim.rgb_info = vec![0xFF, 0x00, 0x02, 0x00, 0x0B, 0x00, 0x04];
        sim.rgb_zones = vec![vec![0x00, 0x00, 0x00, 0x01, 0x04, 0x07], vec![0x01, 0x00, 0x00, 0x02, 0x04, 0x00]];
        sim.rgb_effects = (0..2u8)
            .map(|zone| {
                vec![
                    vec![zone, 0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00],
                    vec![zone, 1, 0x00, 0x01, 0x00, 0x01, 0x00, 0x00],
                    vec![zone, 2, 0x00, 0x03, 0x00, 0x04, 0x27, 0x10],
                    vec![zone, 3, 0x00, 0x0A, 0x00, 0x05, 0x0F, 0xA0],
                ]
            })
            .collect();
        sim
    }

    /// What the zones of a mouse are: (zone, location, feature, profile slot).
    fn zones_of(info: &MouseInfo) -> Vec<(u8, u16, u16, Option<u8>)> {
        info.led_zones.iter().map(|z| (z.index, z.location, z.feature, z.slot)).collect()
    }

    #[test]
    fn the_dpi_indicator_of_a_wired_g502_hero_is_saved_in_the_second_led_block() {
        // On a real G502 HERO the first LED block of a profile lights the G logo and the second the DPI indicator,
        // which 0x8070 reports as zone 0 at location 1 (checked on 2026-11-21).
        let (memory, onboard) = g502_memory();
        let mut sim = Sim::new(memory, onboard);
        sim.features = LED_SIM_FEATURES;
        sim.led_info = vec![2, 0, 3, 0, 4];
        sim.led_zone = vec![0, 0, 1, 4];
        sim.led_locations = vec![1, 2];
        sim.led_effects = vec![
            vec![0, 0, 0, 0, 0, 0, 0, 0],
            vec![0, 1, 0, 1, 0, 0, 0, 0],
            vec![0, 2, 0, 3, 0xC0, 5, 3, 0xE8],
            vec![0, 3, 0, 0x0A, 0xC1, 5, 0, 0x3C],
        ];
        let (mut task, sim) = open_sim(sim, G502_HERO, false);
        let led = feature::COLOR_LED_EFFECTS;
        assert_eq!(zones_of(&task.info), [(0, 1, led, Some(1)), (1, 2, led, Some(0))]);

        let before = sim.lock().unwrap().user.clone();
        let state = task.state().unwrap();
        let active = state.active_profile;
        let mut settings = state.profiles[active as usize - 1].settings.clone();
        let red = LedEffect::Fixed { color: crate::color::Rgb { r: 0xFF, g: 0, b: 0 } };
        assert_ne!(settings.leds[1], red, "the fixture must not have it already");
        settings.leds[1] = red;
        task.save_profile(active, &settings).unwrap();
        let mouse = sim.lock().unwrap();
        let sector = *mouse.written.last().unwrap() as usize;
        let changed: Vec<usize> =
            (0..mouse.user[sector].len()).filter(|&i| mouse.user[sector][i] != before[sector][i]).collect();
        let size = mouse.user[sector].len();
        assert!(
            !changed.is_empty() && changed.iter().all(|&i| (219..230).contains(&i) || i >= size - 2),
            "{changed:?}"
        );
    }

    /// A G502 Proteus Core's 0x1300 answers, as PeriHub 0.9.9 read them from a real one (issue #193, replayed byte for
    /// byte in `logitech-g502-proteus-core-193.json`): three lights, the DPI indicators (type 2, 3 LEDs, off or on),
    /// the profile indicators (type 3, 3 LEDs, off or on) and the logo (type 4, 1 LED, breathing). The answers to
    /// function 1 are the ones libratbag's issue #975 logs for another G502 Proteus Core; the states are what each
    /// light showed at that moment, and differ (see [`libratbag_975_states`]).
    fn proteus_core_lights() -> Sim {
        let (memory, onboard) = g502_memory();
        let mut sim = Sim::new(memory, onboard);
        sim.features = SW_LED_SIM_FEATURES;
        sim.sw_led_info = vec![
            vec![0x00, 0x02, 0x03, 0x00, 0x03, 0x07],
            vec![0x01, 0x03, 0x03, 0x00, 0x03, 0x00],
            vec![0x02, 0x04, 0x01, 0x00, 0x80, 0x00],
        ];
        // Issue #193: both groups of indicators off, the logo breathing with 0x61 after its zero byte.
        sim.sw_led_state = vec![vec![0x00, 0x01], vec![0x01, 0x01], vec![0x02, 0x80, 0x00, 0x61]];
        sim
    }

    /// The states of the three lights in libratbag's issue #975 (its first read of function 4, from another G502
    /// Proteus Core): the DPI indicators showed "on" there, and the logo's number was 0x20 (0x1E in its later reads).
    fn libratbag_975_states() -> Vec<Vec<u8>> {
        vec![vec![0x00, 0x02, 0x00, 0x00], vec![0x01, 0x01, 0x00, 0x00], vec![0x02, 0x80, 0x00, 0x20, 0x00]]
    }

    #[test]
    fn the_lights_without_colour_of_a_mouse_with_no_coloured_zone_are_read_and_only_read() {
        let (fake, _) = sim_transport(proteus_core_lights(), None);
        let requests = fake.written.clone();
        let dev = HidppDevice::new(fake, models::WIRED_INDEX, true).unwrap();
        let task = MouseTask::open(dev, model_of(0xC07D), false).unwrap();
        assert!(task.info.led_zones.is_empty());
        let led = |index, kind, count, modes, mode| SwLed { index, kind, count, modes, mode: Some(mode) };
        // What the report of issue #193 shows: both groups of indicators off, the logo breathing.
        assert_eq!(task.info.sw_leds, [led(0, 2, 3, 0x03, 0x01), led(1, 3, 3, 0x03, 0x01), led(2, 4, 1, 0x80, 0x80)]);
        // Functions 0, 1 and 4 only: nothing that sets a light or hands the lights to a program.
        let index = SW_LED_SIM_FEATURES.iter().position(|&f| f == feature::LED_SW_CONTROL).unwrap() as u8;
        let asked: Vec<u8> = requests.lock().unwrap().iter().filter(|r| r[2] == index).map(|r| r[3] >> 4).collect();
        assert_eq!(asked, [0, 1, 4, 1, 4, 1, 4]);
        forget_test_files();
    }

    #[test]
    fn a_light_that_shows_on_is_read_as_on() {
        // The states libratbag's issue #975 logged: the DPI indicators on, the logo's number another one.
        let mut sim = proteus_core_lights();
        sim.sw_led_state = libratbag_975_states();
        let (task, _) = open_sim(sim, 0xC07D, false);
        let modes: Vec<Option<u8>> = task.info.sw_leds.iter().map(|led| led.mode).collect();
        assert_eq!(modes, [Some(0x02), Some(0x01), Some(0x80)]);
        forget_test_files();
    }

    #[test]
    fn a_mouse_that_lists_0x1300_and_has_coloured_zones_is_not_asked_for_its_other_lights() {
        let mut sim = proteus_core_lights();
        sim.features = &[
            feature::ROOT,
            feature::DEVICE_INFO,
            feature::DEVICE_NAME,
            feature::ADJUSTABLE_DPI,
            feature::REPORT_RATE,
            feature::ONBOARD_PROFILES,
            feature::FEATURE_SET,
            feature::COLOR_LED_EFFECTS,
            feature::LED_SW_CONTROL,
        ];
        sim.led_info = vec![1, 0, 3, 0, 4];
        sim.led_zone = vec![0, 0, 1, 1];
        sim.led_effects = vec![vec![0, 0, 0, 0, 0, 0, 0, 0]];
        let (task, _) = open_sim(sim, G502_HERO, false);
        assert_eq!(task.info.led_zones.len(), 1);
        assert!(task.info.sw_leds.is_empty());
        forget_test_files();
    }

    #[test]
    fn the_profile_list_of_the_g903_hero_is_the_one_its_report_shows() {
        let list = &g903_hero().user[0];
        assert!(profile::crc_is_valid(list), "the CRC the mouse sent matches the bytes before it");
        assert_eq!(profile::parse_directory(list, 5), [true, false, false, false, false]);
    }

    #[test]
    fn a_g903_hero_with_its_cable_saves_format_4_as_a_supported_feature_and_only_shows_its_8071_zones() {
        let (fake, sim) = sim_transport(g903_hero(), None);
        let requests = fake.written.clone();
        let dev = HidppDevice::new(fake, models::WIRED_INDEX, true).unwrap();
        let mut task = MouseTask::open(dev, model_of(G903_HERO), true).unwrap();
        assert!(task.info.writable && task.info.writable_format && !task.info.experimental && task.info.verified);
        // The zones of 0x8071 are read and shown, with no profile slot: the sources disagree on which slot is which.
        let rgb = feature::RGB_EFFECTS;
        assert_eq!(zones_of(&task.info), [(0, 1, rgb, None), (1, 2, rgb, None)]);
        assert_eq!(task.info.led_zones[1].effects, [0, 1, 3, 10]);
        // 0x8071 is only read: no preview in RAM.
        assert!(task.preview_led(0, &LedEffect::Off).is_err());

        let before = sim.lock().unwrap().user.clone();
        let state = task.state().unwrap();
        let settings = edited(&state, 1);
        assert_eq!((settings.buttons.len(), settings.gshift_buttons.len()), (12, 12));
        // A change of a profile LED slot is refused, before anything is written.
        let mut lights = settings.clone();
        lights.leds[1] = LedEffect::Fixed { color: crate::color::Rgb { r: 0x12, g: 0x34, b: 0x56 } };
        let error = task.save_profile(1, &lights).unwrap_err().to_string();
        assert!(error.contains("no such LED zone"), "{error}");
        assert!(sim.lock().unwrap().written.is_empty());

        task.save_profile(1, &settings).unwrap();
        assert!(!task.pending_undo_path().exists(), "a confirmed memory is saved without the 15-second undo");
        {
            let mouse = sim.lock().unwrap();
            assert_eq!(mouse.written, [1]);
            assert!(mouse.selected.is_empty(), "profile 1 is the only one enabled: no switch");
            // The first DPI level and the CRC: not the four button slots past the twelfth, nor the lights.
            let changed: Vec<usize> = (0..255).filter(|&i| mouse.user[1][i] != before[1][i]).collect();
            assert_eq!(changed, [3, 4, 253, 254]);
        }

        // Only function 0 of 0x8071 reached the mouse.
        let index = G903_FEATURES.iter().position(|&f| f == rgb).unwrap() as u8;
        for request in requests.lock().unwrap().iter().filter(|r| r[2] == index) {
            assert_eq!(request[3] >> 4, 0, "{request:02x?}");
        }
        forget_test_files();
    }

    #[test]
    fn through_its_receiver_a_g903_hero_is_read_with_its_lights_and_saves_are_experimental() {
        let (mut task, sim) = open_sim_through(g903_hero(), G903_HERO, true, true);
        let info = task.info.clone();
        // Format 4 in 255-byte sectors is confirmed (issue #315): through a receiver, as for any confirmed memory,
        // saves are experimental. The lights of 0x8071 stay read-only.
        assert!(info.receiver && info.writable_format && info.writable && info.experimental && info.verified);
        assert_eq!(zones_of(&info).len(), 2);
        let state = task.state().unwrap();
        assert_eq!(state.profiles[0].settings.buttons.len(), 12);
        assert!(task.preview_led(1, &LedEffect::Off).is_err());
        let mouse = sim.lock().unwrap();
        assert!(mouse.written.is_empty() && mouse.selected.is_empty());
    }

    /// The replay test of the G903 HERO (`tests/fixtures/transcripts`) holds what PeriHub records when it opens
    /// the mouse of issue #115 through its receiver: run with PERIHUB_WRITE_TRANSCRIPTS=1 to write it again.
    #[test]
    fn the_replay_of_the_g903_hero_is_what_perihub_records_of_it() {
        let (task, _) = open_sim_through(g903_hero(), G903_HERO, true, true);
        assert_eq!(task.info.name, "G903 LIGHTSPEED Wireless Gaming Mouse w/ HERO");
        let text = &task.info.transcript;
        assert!(!text.contains("12 34 56 78"), "the unit id stays out of the transcript");
        let recorded = crate::replay::Transcript::from_json(text).unwrap();
        assert_eq!(recorded.access, crate::replay::Access::ReadOnly);
        crate::replay::tests::recorded_fixture("logitech-g903-hero-receiver.json", &recorded);
    }

    #[test]
    fn a_mouse_whose_8071_zones_cannot_be_read_still_opens() {
        let mut sim = untested_memory();
        sim.features = RGB_SIM_FEATURES;
        // No answer to the zone count: "invalid argument".
        let (task, _) = open_sim(sim, G903_HERO, true);
        assert!(task.info.led_zones.is_empty());
        forget_test_files();
    }

    /// Every request that reached the simulated mouse only read (issue #379: a mouse that fails to open is not
    /// written to).
    fn assert_only_reads(written: &Mutex<Vec<Vec<u8>>>, features: &[u16]) {
        for request in written.lock().unwrap().iter() {
            let (feature, function) = (features[request[2] as usize], request[3] >> 4);
            let read = feature == feature::ROOT || crate::hidpp::is_read_request(feature, function, &request[4..]);
            assert!(read, "{feature:#06x} function {function} is not a read");
        }
    }

    /// The index of a feature of [`SIM_FEATURES`].
    fn position(feature: u16) -> usize {
        SIM_FEATURES.iter().position(|&f| f == feature).unwrap()
    }

    /// What a mouse can do without when it is opened: with a HID++ error to it the mouse opens, saves as before, and
    /// says what is missing (issue #379).
    #[test]
    fn a_mouse_opens_without_the_optional_reads_it_refuses() {
        const CODE: &str = "Logitech internal error (0x05)";
        let cases = [
            ((feature::DEVICE_NAME, 0), format!("name (HID++ 0x0005 function 0): {CODE}")),
            ((feature::DEVICE_NAME, 1), format!("name (HID++ 0x0005 function 1): {CODE}")),
            ((feature::DEVICE_INFO, 0), format!("device information (HID++ 0x0003 function 0): {CODE}")),
            ((feature::DEVICE_INFO, 1), format!("firmware (HID++ 0x0003 function 1): {CODE}")),
            ((feature::COLOR_LED_EFFECTS, 0), format!("lighting zones (HID++ 0x8070 function 0): {CODE}")),
            ((feature::FEATURE_SET, 0), format!("list of features: the mouse rejected the command: {CODE}")),
        ];
        for (request, missing) in cases {
            let mut sim = g502_x();
            sim.features = LED_SIM_FEATURES;
            sim.led_info = vec![0];
            sim.refused.insert(request, 0x05);
            let (fake, sim) = sim_transport(sim, None);
            let written = fake.written.clone();
            let dev = HidppDevice::new(fake, models::WIRED_INDEX, true).unwrap();
            let mut task = MouseTask::open(dev, model_of(G502_X_WIRELESS), false).unwrap();
            assert_only_reads(&written, LED_SIM_FEATURES);
            assert_eq!(task.info.read_errors, [missing]);
            assert_eq!(task.info.name.is_empty(), request.0 == feature::DEVICE_NAME);
            assert_eq!(task.info.firmware.is_empty(), request.0 == feature::DEVICE_INFO);
            assert_eq!(task.info.features.is_empty(), request.0 == feature::FEATURE_SET);

            // What a save needs was all read.
            let state = task.state().unwrap();
            task.save_profile(2, &edited(&state, 2)).unwrap();
            assert_eq!(sim.lock().unwrap().written, [2]);
        }
        forget_test_files();
    }

    /// What a save depends on is never done without: the mouse is not opened, the message names the step and the
    /// request, the transcript ends with the refusal, and nothing was written.
    #[test]
    fn a_refused_read_that_a_save_needs_names_its_step() {
        let cases = [
            ((feature::ONBOARD_PROFILES, 0), "reading what its onboard memory is (HID++ 0x8100 function 0)"),
            ((feature::ADJUSTABLE_DPI, 1), "reading its DPI range (HID++ 0x2201 function 1)"),
            ((feature::REPORT_RATE, 0), "reading its polling rates (HID++ 0x8060 function 0)"),
            // 0x05 to the profile list is not the 0x02 of a list that was never written.
            ((feature::ONBOARD_PROFILES, 5), "reading the profile list (HID++ 0x8100 function 5)"),
            ((feature::ONBOARD_PROFILES, 2), "checking its onboard mode (HID++ 0x8100 function 2)"),
            ((feature::ONBOARD_PROFILES, 4), "reading the active profile (HID++ 0x8100 function 4)"),
        ];
        for (request, step) in cases {
            for receiver in [false, true] {
                let mut sim = g502_x();
                sim.refused.insert(request, 0x05);
                let (fake, sim) = sim_transport(sim, None);
                let written = fake.written.clone();
                let dev = if receiver {
                    HidppDevice::behind_receiver(fake, None, 1, true)
                } else {
                    HidppDevice::new(fake, models::WIRED_INDEX, true)
                };
                let failure = MouseTask::open(dev.unwrap(), model_of(G502_X_WIRELESS), true).err().unwrap();
                assert!(matches!(failure.error, Error::Hidpp(HidppErrorCode(0x05))), "the error stays as it came");
                let text = format!("the mouse rejected the command: Logitech internal error (0x05), while {step}");
                assert_eq!(failure.to_string(), text);

                assert_only_reads(&written, SIM_FEATURES);
                let mouse = sim.lock().unwrap();
                assert!(mouse.written.is_empty() && mouse.selected.is_empty());
                let transcript = crate::replay::Transcript::from_json(&failure.transcript).unwrap();
                assert_eq!(transcript.access, crate::replay::Access::ReadOnly);
                assert_eq!(transcript.slot, receiver.then_some(1));
                let last = transcript.events.last().unwrap().bytes().unwrap();
                assert_eq!((last[2], last[3] as usize, last[5]), (0xFF, position(request.0), 0x05));
            }
        }
        forget_test_files();
    }

    /// An error that is not a HID++ one keeps its kind, whatever the read: the mouse is asleep, not without a name.
    #[test]
    fn a_mouse_that_falls_asleep_during_an_optional_read_is_asleep() {
        let fake = FakeDevice::new(|request| {
            let (index, function) = (request[2] as usize, request[3] >> 4);
            match (SIM_FEATURES[index], function) {
                (feature::ROOT, 1) => vec![reply(request, &[4, 2, request[6]])],
                (feature::ROOT, _) => {
                    let id = u16::from_be_bytes([request[4], request[5]]);
                    vec![reply(request, &[position(id) as u8])]
                }
                (feature::DEVICE_NAME, _) => vec![crate::hidpp::tests::receiver_error(request, 0x09)],
                _ => vec![reply(request, &[1, 3, 1, 5, 2, 11, 16, 0, 255, 0x0A])],
            }
        });
        let dev = HidppDevice::behind_receiver(fake, None, 1, true).unwrap();
        let failure = MouseTask::open(dev, model_of(G502_X_WIRELESS), true).err().unwrap();
        assert!(matches!(failure.error, Error::Unreachable));
        assert_eq!(failure.step, Some("reading its name"));
    }

    const PRO_2: u16 = 0xC09A;
    const G303_SHROUD: u16 = 0xC097;

    #[test]
    fn a_pro_x_2_is_read_through_its_extended_features_and_nothing_is_changed() {
        let (mut task, sim) = open_sim_through(Sim::pro(), PRO_2, true, true);
        assert_eq!(task.info.model, "PRO 2 LIGHTSPEED");
        // Format 7 is not one PeriHub writes: nothing is tested, nothing is writable, even asked to.
        assert!(!task.info.verified && !task.info.writable && !task.info.writable_format && !task.info.experimental);

        // 0x2202 stands in for 0x2201, and 0x8061 for 0x8060.
        assert_eq!(task.info.dpi, DpiCapabilities { min: 100, max: 25600, step: 50, list: Vec::new() });
        assert!(task.info.report_rates_ms.is_empty());
        let extended = task.info.extended.clone().unwrap();
        assert_eq!(extended.dpi_y, Some(task.info.dpi.clone()));
        let now = extended.dpi_now.unwrap();
        assert_eq!((now.x, now.default_x, now.y, now.lod), (1200, 800, Some(1200), Some(2)));
        assert_eq!(extended.rates_wired_hz, [125, 250, 500, 1000]);
        assert_eq!(extended.rates_wireless_hz, [125, 250, 500, 1000, 2000, 4000, 8000]);
        assert_eq!(extended.rate_now_hz, Some(2000), "through the receiver");
        assert!(extended.errors.is_empty(), "{:?}", extended.errors);
        assert_eq!(extended.profiles.len(), 5);
        assert_eq!(
            extended.profiles[1],
            "Profile 2 \"P2\": DPI 800x1600 1600 (level 2 default, 1 shift; lift-off 2 2), \
             polling 8000 Hz wireless / 1000 Hz cable, BHOP 0, timeouts 120 / 900"
        );

        // The page shows the profiles, with the rate of the connection in use.
        let state = task.state().unwrap();
        assert_eq!(state.current_dpi, 1200);
        let settings = &state.profiles[0].settings;
        assert_eq!(settings.dpi_levels, [400, 1600]);
        assert_eq!((settings.report_rate_hz, settings.report_rate_ms), (Some(8000), 0));
        assert_eq!(settings.buttons[0], ButtonAction::Mouse { button: 1 });
        assert_eq!((settings.buttons.len(), settings.gshift_buttons.len()), (16, 16));
        assert!(task.live().unwrap().current_dpi == 1200);

        // Reads only: no change reaches the mouse, not even a profile switch or a DPI preview.
        assert!(task.save_profile(1, settings).is_err());
        assert!(task.set_active_profile(2).is_err());
        assert!(task.preview_dpi(800).is_err());
        assert!(task.dev.set_onboard_mode(ONBOARD_MODE).is_err(), "buttons stay as they are");
        let mouse = sim.lock().unwrap();
        assert!(mouse.written.is_empty() && mouse.selected.is_empty());
    }

    #[test]
    fn with_its_cable_a_pro_x_2_shows_the_rate_of_the_cable() {
        let (mut task, _) = open_sim(Sim::pro(), PRO_2, true);
        assert_eq!(task.info.extended.as_ref().unwrap().rate_now_hz, Some(1000));
        let state = task.state().unwrap();
        assert_eq!(state.profiles[0].settings.report_rate_hz, Some(1000));
        assert_eq!(state.profiles[0].settings.report_rate_ms, 1);
    }

    const PRO_X_2_DEX: u16 = 0xC0A0;

    /// The feature table of the PRO X 2 DEX in issue #32, hidden features included, and the type
    /// and version of each feature.
    const DEX_FEATURES: &[u16] = &[
        feature::ROOT,
        0x0001,
        0x0003,
        0x0005,
        0x1D4B,
        0x0020,
        0x1004,
        0x2250,
        0x2251,
        0x2202,
        0x8090,
        0x80E0,
        0x8061,
        0x8100,
        0x8110,
        0x1500,
        0x1801,
        0x1802,
        0x1803,
        0x1806,
        0x1817,
        0x1805,
        0x1830,
        0x1875,
        0x1861,
        0x1890,
        0x18A1,
        0x1E00,
        0x1E02,
        0x1E22,
        0x1602,
        0x1EB0,
        0x18B1,
    ];
    const DEX_TABLE: &[(u8, u8)] = &[
        (0, 2),
        (0, 7),
        (0, 5),
        (0, 0),
        (0, 0),
        (0, 5),
        (0, 1),
        (0, 0),
        (0, 0),
        (0, 3),
        (0, 0),
        (0, 0),
        (0, 0),
        (0, 0),
        (0, 0),
        (0x70, 0),
        (0x70, 0),
        (0x70, 1),
        (0x70, 8),
        (0x70, 0),
        (0x60, 0),
        (0x70, 0),
        (0x70, 0),
        (0x70, 1),
        (0x68, 9),
        (0x70, 0),
        (0x40, 0),
        (0x60, 0),
        (0x70, 1),
        (0, 0),
        (0x70, 0),
        (0x70, 0),
    ];

    /// A format 7 profile of the PRO X 2 DEX as its test report shows them: these DPI levels at
    /// lift-off 2, the first one the default, 1000 Hz on both connections, BHOP 255, timeouts 60 and
    /// 300, no name. The buttons and lights are not in the report: those of [`format7_sector`].
    fn dex_sector(dpi: &[u16]) -> Vec<u8> {
        let levels: Vec<(u16, u16, u8)> = dpi.iter().map(|&d| (d, d, 2)).collect();
        let mut s = format7_sector("", &levels, 3, 3);
        s[2] = 0; // default level: the first
        s[37] = 255; // BHOP
        s[44..46].copy_from_slice(&60u16.to_le_bytes());
        s[46..48].copy_from_slice(&300u16.to_le_bytes());
        profile::write_crc(&mut s);
        s
    }

    /// The PRO X 2 DEX of issue #32 through its receiver, as its two test reports describe it. Not in
    /// the reports, so made up: the unit id (12 34 56 78, which the transcript must leave out), the
    /// firmware entity types, the steps of its DPI list (957 values from 100 to 44000: 25 apart up to
    /// 4000, then 50), the buttons and lights of its profiles and its profile list (the G502's).
    fn pro_x_2_dex() -> Sim {
        let (memory, onboard) = g502_memory();
        let onboard = OnboardInfo {
            profile_count: 5,
            rom_profile_count: 1,
            button_count: 5,
            sector_count: 16,
            has_gshift: true,
            has_dpi_shift: true,
            ..onboard
        };
        let mut sim = Sim::new(memory, onboard).resized(255, 7);
        sim.user[1] = dex_sector(&[1200]);
        sim.user[2..=5].fill(dex_sector(&[800, 1200, 1600, 2400, 3200]));
        sim.rom.insert(ROM_SECTOR_BASE + 1, sim.user[1].clone());
        sim.features = DEX_FEATURES;
        sim.table = DEX_TABLE.to_vec();
        sim.name = "PRO X 2 DEX";
        sim.device_info = vec![0x02, 0x12, 0x34, 0x56, 0x78, 0x00, 0x0C, 0x40, 0xB8, 0xC0, 0xA0, 0, 0, 0, 0x01, 0];
        sim.firmware =
            vec![vec![1, b'B', b'L', b'2', 0x38, 0x01, 0x00, 0x05], vec![0, b'M', b'P', b'M', 0x37, 0x03, 0x00, 0x07]];
        sim.dpi_list = vec![0x00, 0x64, 0xE0, 0x19, 0x0F, 0xA0, 0xE0, 0x32, 0xAB, 0xE0, 0x00, 0x00];
        sim.dpi_now = vec![0, 0x04, 0xB0, 0x04, 0xB0, 0x04, 0xB0, 0x04, 0xB0, 2];
        sim.rate_in_use = [3, 3];
        sim
    }

    /// The replay test of the PRO X 2 DEX (`tests/fixtures/transcripts`) holds what PeriHub records
    /// when it opens the mouse of issue #32: run with PERIHUB_WRITE_TRANSCRIPTS=1 to write it again.
    #[test]
    fn the_replay_of_the_pro_x_2_dex_is_what_perihub_records_of_it() {
        let (task, _) = open_sim_through(pro_x_2_dex(), PRO_X_2_DEX, true, true);
        let extended = task.info.extended.clone().unwrap();
        // As the test report of issue #32 read it.
        assert_eq!(task.info.name, "PRO X 2 DEX");
        assert_eq!((task.info.dpi.min, task.info.dpi.max, task.info.dpi.list.len()), (100, 44000, 957));
        assert_eq!(extended.raw, ["rates cable: 00 0f", "rates receiver: 00 7f", "rate in use: index 3"]);
        assert_eq!(
            extended.profiles[0],
            "Profile 1: DPI 1200 (level 1 default, 1 shift; lift-off 2), polling 1000 Hz wireless / 1000 Hz cable, \
             BHOP 255, timeouts 60 / 300"
        );
        let text = &task.info.transcript;
        assert!(!text.contains("12 34 56 78"), "the unit id stays out of the transcript");
        let recorded = crate::replay::Transcript::from_json(text).unwrap();
        assert_eq!(recorded.access, crate::replay::Access::ReadOnly);
        crate::replay::tests::recorded_fixture("logitech-pro-x-2-dex.json", &recorded);
    }

    const G309: u16 = 0x40B1;

    /// The feature table of the G309 in issue #338 (the factory and test features included).
    const G309_FEATURES: &[u16] = &[
        feature::ROOT,
        0x0001,
        0x0003,
        0x0005,
        0x1D4B,
        0x0020,
        0x0007,
        0x0011,
        0x1004,
        0x2202,
        0x8090,
        0x8061,
        0x8100,
        0x8110,
        0x1500,
        0x00C3,
        0x1802,
        0x1803,
        0x1807,
        0x1817,
        0x1805,
        0x1830,
        0x1875,
        0x1890,
        0x1891,
        0x18A1,
        0x1E00,
        0x1E02,
        0x1E22,
        0x1602,
        0x1EB0,
        0x18B1,
    ];
    const G309_TABLE: &[(u8, u8)] = &[
        (0x00, 2),
        (0x00, 4),
        (0x00, 3),
        (0x00, 0),
        (0x00, 0),
        (0x00, 0),
        (0x00, 0),
        (0x00, 5),
        (0x00, 0),
        (0x00, 2),
        (0x00, 0),
        (0x00, 0),
        (0x00, 0),
        (0x00, 0),
        (0x00, 0),
        (0x70, 0),
        (0x70, 1),
        (0x70, 3),
        (0x70, 0),
        (0x60, 0),
        (0x70, 0),
        (0x70, 0),
        (0x68, 9),
        (0x68, 9),
        (0x70, 0),
        (0x40, 0),
        (0x60, 0),
        (0x70, 1),
        (0x00, 0),
        (0x70, 0),
        (0x70, 0),
    ];

    /// A format 6 profile as the report of issue #338 describes the mouse: not in the report (no
    /// sector was read), so made up from the layout of format 7, without the bunny-hop byte: 400,
    /// 800, 1600 and 3200 DPI, 1000 Hz on both connections, six buttons.
    fn g309_sector(name: &str) -> Vec<u8> {
        let levels: Vec<(u16, u16, u8)> = [400, 800, 1600, 3200].iter().map(|&d| (d, d, 0)).collect();
        let mut s = format7_sector(name, &levels, 3, 3);
        s[37] = 0xFF; // no bunny-hop in format 6: whatever is there is not read
        profile::write_crc(&mut s);
        s
    }

    /// The G309 of issue #338 through its receiver. From its report: the features, the firmware, the
    /// DPI list (100 to 12800 in steps of 50, then to 25600 in steps of 100: 383 values), no Y axis
    /// and no lift-off distance, polling rates up to 1000 Hz, the memory (format 6, 5 profiles, 6
    /// buttons, 10 sectors of 255 bytes). Made up: the unit id, the DPI now and the profiles.
    fn g309() -> Sim {
        let (memory, onboard) = g502_memory();
        let onboard = OnboardInfo {
            profile_count: 5,
            rom_profile_count: 1,
            button_count: 6,
            sector_count: 10,
            has_gshift: true,
            has_dpi_shift: true,
            ..onboard
        };
        let mut sim = Sim::new(memory, onboard).resized(255, 6);
        sim.user.truncate(10);
        sim.user[1..=5].fill(g309_sector(""));
        sim.rom.insert(ROM_SECTOR_BASE + 1, sim.user[1].clone());
        sim.features = G309_FEATURES;
        sim.table = G309_TABLE.to_vec();
        sim.name = "G309 LIGHTSPEED";
        sim.device_info = vec![0x03, 0x12, 0x34, 0x56, 0x78, 0x00, 0x06, 0xB0, 0x3C, 0x40, 0xB1, 0, 0, 0, 0x01, 0];
        sim.firmware = vec![
            vec![1, b'B', b'L', b'2', 0x15, 0x00, 0x00, 0x09],
            vec![5, 0, 0, 0, 0, 0, 0x01, 0x26],
            vec![0, b'M', b'P', b'M', 0x34, 0x01, 0x00, 0x10],
        ];
        sim.dpi_axes = vec![0, 5, 8];
        sim.dpi_list = vec![0x00, 0x64, 0xE0, 0x32, 0x32, 0x00, 0xE0, 0x64, 0x64, 0x00, 0x00, 0x00];
        sim.dpi_now = vec![0, 0x06, 0x40, 0x03, 0x20];
        sim.rate_masks = [0x0F, 0x0F];
        sim.rate_in_use = [3, 3];
        sim
    }

    #[test]
    fn a_g309_is_read_through_its_extended_features_in_profile_format_6_and_nothing_is_changed() {
        let (mut task, sim) = open_sim_through(g309(), G309, true, true);
        assert_eq!(task.info.model, "G309 LIGHTSPEED");
        // Format 6 is not one PeriHub writes: nothing is tested, nothing is writable, even asked to.
        assert!(!task.info.verified && !task.info.writable && !task.info.writable_format && !task.info.experimental);
        assert_eq!((task.info.dpi.min, task.info.dpi.max, task.info.dpi.list.len()), (100, 25600, 383));
        let extended = task.info.extended.clone().unwrap();
        // One axis and no lift-off distance: the DPI now is the X axis only.
        let now = extended.dpi_now.unwrap();
        assert_eq!((now.x, now.default_x, now.y, now.lod), (1600, 800, None, None));
        assert_eq!(extended.dpi_y, None);
        assert_eq!(extended.rates_wireless_hz, [125, 250, 500, 1000]);
        assert_eq!(extended.rate_now_hz, Some(1000));
        assert!(extended.errors.is_empty(), "{:?}", extended.errors);
        // Format 6 has no bunny-hop: the line leaves it out, and says the layout is not checked yet.
        assert_eq!(extended.profiles.len(), 5);
        assert_eq!(
            extended.profiles[0],
            "Profile 1: DPI 400 800 1600 3200 (level 2 default, 1 shift; lift-off 0 0 0 0), polling 1000 Hz wireless / \
             1000 Hz cable, timeouts 120 / 900 [format 6 layout, not checked against a mouse yet]"
        );

        let state = task.state().unwrap();
        assert_eq!(state.current_dpi, 1600, "the DPI now, from 0x2202");
        let settings = &state.profiles[0].settings;
        assert_eq!(settings.dpi_levels, [400, 800, 1600, 3200]);
        assert_eq!((settings.report_rate_hz, settings.report_rate_ms), (Some(1000), 1));
        assert_eq!((settings.buttons.len(), settings.gshift_buttons.len()), (6, 6));
        assert!(task.live().unwrap().current_dpi == 1600);

        // Reads only: no change reaches the mouse, not even a profile switch or a DPI preview.
        assert!(task.save_profile(1, settings).is_err());
        assert!(task.set_active_profile(2).is_err());
        assert!(task.preview_dpi(800).is_err());
        let mouse = sim.lock().unwrap();
        assert!(mouse.written.is_empty() && mouse.selected.is_empty());
        forget_test_files();
    }

    /// The replay test of the G309 (`tests/fixtures/transcripts`) holds what PeriHub records when it
    /// opens a mouse that answers like the one of issue #338: run with PERIHUB_WRITE_TRANSCRIPTS=1
    /// to write it again.
    #[test]
    fn the_replay_of_the_g309_is_what_perihub_records_of_it() {
        let (task, _) = open_sim_through(g309(), G309, true, true);
        assert_eq!(task.info.name, "G309 LIGHTSPEED");
        let text = &task.info.transcript;
        assert!(!text.contains("12 34 56 78"), "the unit id stays out of the transcript");
        let recorded = crate::replay::Transcript::from_json(text).unwrap();
        assert_eq!(recorded.access, crate::replay::Access::ReadOnly);
        crate::replay::tests::recorded_fixture("logitech-g309.json", &recorded);
        forget_test_files();
    }

    #[test]
    fn a_g303_shroud_edition_follows_its_memory_format_like_any_other_model() {
        // Issue #34: format 3 in 255-byte sectors, through a receiver.
        let model = models::find_wireless(0x409E).unwrap();
        assert_eq!((model.product_id, model.name), (G303_SHROUD, "G303 Shroud Edition"));
        let onboard = g502_x().onboard;
        assert_eq!(
            support(model, &onboard, true, true),
            Support { tested: true, experimental: true, writable: true, writable_format: true },
            "saves over the radio are experimental, with the 15-second undo"
        );
        let from_cli = support(model, &onboard, true, false);
        assert!(from_cli.tested && !from_cli.writable);

        let (task, _) = open_sim_through(g502_x(), G303_SHROUD, true, true);
        assert!(task.info.verified && task.info.writable && task.info.experimental);
        assert!(task.info.extended.is_none(), "no extended features to read");
    }

    #[test]
    fn a_model_confirmed_through_a_receiver_says_so_and_keeps_the_safeguards() {
        // The four models of confirmed::LIGHTSPEED (issues #28, #350, #363, #385), on a tested memory.
        for product_id in [0x4074, 0xC08D, 0xC094, G502_X_WIRELESS] {
            let (mut task, _) = open_sim_through(g502_x(), product_id, true, true);
            assert!(task.info.receiver_confirmed, "{product_id:04x}");
            assert!(task.info.verified && task.info.writable && task.info.experimental, "{product_id:04x}");
            let state = task.state().unwrap();
            task.save_profile(2, &edited(&state, 2)).unwrap();
            assert!(task.pending_undo_path().exists(), "the undo is armed");
            task.undo_last_write().unwrap();
            forget_test_files();
        }
        // The command line still never saves over the radio.
        let (task, _) = open_sim_through(g502_x(), 0xC094, false, true);
        assert!(task.info.receiver_confirmed && !task.info.writable && !task.info.experimental);
        // With the cable there is no receiver to speak of.
        let (task, _) = open_sim(g502_x(), 0xC094, true);
        assert!(!task.info.receiver_confirmed);
        forget_test_files();
    }

    #[test]
    fn a_model_nobody_confirmed_stays_experimental_through_a_receiver() {
        let (task, _) = open_sim_through(g502_x(), G303_SHROUD, true, true);
        assert!(task.info.experimental && !task.info.receiver_confirmed);
        forget_test_files();
    }

    #[test]
    fn an_untested_memory_is_not_confirmed_through_a_receiver() {
        // A confirmed model whose firmware now reports another format: only read.
        let (task, _) = open_sim_through(untested_memory(), 0xC094, true, true);
        assert!(!task.info.writable && !task.info.receiver_confirmed);
        forget_test_files();
        // Also on a model tested as a whole, where the format can still be saved to, as an experimental feature.
        let (task, _) = open_sim_through(untested_memory(), G502_X_WIRELESS, true, true);
        assert!(task.info.experimental && !task.info.receiver_confirmed);
        forget_test_files();
    }

    #[test]
    fn a_save_through_a_receiver_is_experimental_and_can_be_undone() {
        // A tested memory (issue #4): saved over the radio, with the 15-second undo.
        let (mut task, sim) = open_sim_through(g502_x(), G502_X_WIRELESS, true, true);
        assert!(task.info.verified && task.info.writable && task.info.experimental);
        let before = sim.lock().unwrap().user.clone();
        let state = task.state().unwrap();
        let saved = task.save_profile(2, &edited(&state, 2)).unwrap();
        assert_eq!(saved.profiles[1].settings.dpi_levels[0], 3250);
        assert!(task.pending_undo_path().exists(), "the undo is armed");
        assert_eq!(sim.lock().unwrap().written, [2]);
        task.undo_last_write().unwrap();
        assert_eq!(sim.lock().unwrap().user, before);
        assert!(!task.pending_undo_path().exists());
        // The profile list stays as it is.
        assert!(task.set_profile_enabled(2, false).is_err());
        task.set_active_profile(2).unwrap();
        forget_test_files();

        // The command line never saves over the radio: the profile is switched, nothing is written.
        let (mut task, sim) = open_sim_through(g502_x(), G502_X_WIRELESS, false, true);
        assert!(task.info.verified && !task.info.writable && !task.info.experimental);
        let state = task.state().unwrap();
        assert!(task.save_profile(2, &edited(&state, 2)).is_err());
        let sector = sim.lock().unwrap().user[2].clone();
        assert!(task.dev.write_sector(2, &sector, &task.info.onboard).is_err());
        task.set_active_profile(2).unwrap();
        assert!(sim.lock().unwrap().written.is_empty());
        assert_eq!(sim.lock().unwrap().selected, [[0, 2]]);

        // An untested one: only read.
        let (mut task, sim) = open_sim_through(untested_memory(), G502_X_PLUS, true, true);
        assert!(!task.info.verified && !task.info.writable && !task.info.experimental);
        assert!(task.set_active_profile(2).is_err());
        assert!(sim.lock().unwrap().selected.is_empty());
    }

    /// The G303 Shroud Edition of issue #34, as its test report describes it: format 3 in 255-byte
    /// sectors, one factory profile, six buttons and a profile list of its own. The report does not
    /// say which profiles that list enables: here only the first, and the mouse refuses to switch to
    /// the others.
    fn g303_shroud() -> Sim {
        let (memory, onboard) = g502_memory();
        let onboard = OnboardInfo { rom_profile_count: 1, button_count: 6, ..onboard };
        let mut sim = Sim::new(memory, onboard).resized(255, 3);
        sim.user[0] = profile::build_directory(&[true, false, false, false, false], 255);
        sim.refuses_disabled_profiles = true;
        sim
    }

    #[test]
    fn a_save_never_switches_to_a_disabled_profile_to_reload_the_active_one() {
        // Issue #34: the save of the active profile, and then its undo, ended in "invalid argument".
        let (mut task, sim) = open_sim_through(g303_shroud(), G303_SHROUD, true, true);
        assert!(task.info.writable && task.info.experimental);
        let before = sim.lock().unwrap().user.clone();
        let state = task.state().unwrap();
        assert_eq!(state.active_profile, 1);
        assert_eq!(state.profiles.iter().map(|p| p.enabled).collect::<Vec<_>>(), [true, false, false, false, false]);

        let saved = task.save_profile(1, &edited(&state, 1)).unwrap();
        assert_eq!(saved.profiles[0].settings.dpi_levels[0], 3250);
        assert!(task.pending_undo_path().exists(), "the undo is armed");
        {
            let mouse = sim.lock().unwrap();
            assert_eq!(mouse.written, [1]);
            assert!(mouse.selected.is_empty() && mouse.refused_switches.is_empty(), "no switch to a disabled profile");
        }

        // The undo puts the profile back the same way.
        task.undo_last_write().unwrap();
        let mouse = sim.lock().unwrap();
        assert_eq!(mouse.user, before);
        assert_eq!(mouse.written, [1, 1]);
        assert!(mouse.selected.is_empty() && mouse.refused_switches.is_empty());
        drop(mouse);
        assert!(!task.pending_undo_path().exists());
        forget_test_files();
    }

    #[test]
    fn a_refused_profile_switch_after_a_verified_write_neither_fails_nor_undoes_the_save() {
        let mut sim = g303_shroud();
        sim.user[0] = profile::build_directory(&[true; 5], 255);
        sim.refuses_switches = true;
        let (mut task, sim) = open_sim_through(sim, G303_SHROUD, true, true);
        let before = sim.lock().unwrap().user.clone();
        let state = task.state().unwrap();

        // Saved and read back: the refused switch to profile 2 and back is only logged.
        let saved = task.save_profile(1, &edited(&state, 1)).unwrap();
        assert_eq!(saved.profiles[0].settings.dpi_levels[0], 3250);
        assert_eq!(sim.lock().unwrap().written, [1]);
        assert!(task.pending_undo_path().exists(), "the 15-second undo is still there");

        // The undo succeeds too, instead of "Putting the backup back failed too".
        task.undo_last_write().unwrap();
        assert_eq!(sim.lock().unwrap().user, before);
        assert!(sim.lock().unwrap().selected.is_empty());
        assert!(!task.pending_undo_path().exists());
        forget_test_files();
    }

    #[test]
    fn a_refused_first_write_leaves_the_mouse_untouched_and_the_undo_writes_nothing() {
        let mut sim = g303_shroud();
        sim.refuses_writes = true;
        let (mut task, sim) = open_sim_through(sim, G303_SHROUD, true, true);
        let before = sim.lock().unwrap().user.clone();
        let state = task.state().unwrap();

        let error = task.save_profile(1, &edited(&state, 1)).unwrap_err().to_string();
        assert!(error.contains("invalid argument (0x02)"), "{error}");
        assert!(error.contains("The backup was put back"), "{error}");
        let mouse = sim.lock().unwrap();
        assert_eq!(mouse.user, before);
        assert!(mouse.written.is_empty() && mouse.selected.is_empty());
        // The start of the write was refused: no data, no end of write followed it.
        assert!(mouse.writing.is_none());
        drop(mouse);
        assert!(!task.pending_undo_path().exists(), "nothing left to undo");
        forget_test_files();
    }

    #[test]
    fn the_command_line_does_not_save_to_an_untested_memory() {
        let (mut task, sim) = open_sim(untested_memory(), G502_X_PLUS, false);
        assert!(!task.info.writable && !task.info.experimental);
        let state = task.state().unwrap();
        assert!(task.save_profile(2, &edited(&state, 2)).is_err());
        assert!(sim.lock().unwrap().written.is_empty());
    }

    /// The command line cannot count down to an undo: a save from it must never leave one pending, or the next
    /// opening of the mouse would put the backup back and the save would be lost without a word.
    #[test]
    fn the_command_line_never_leaves_a_save_waiting_to_be_undone() {
        let cases = [
            (Sim::g502(), G502_HERO, false),
            (g502_x(), G502_X_PLUS, false),
            (format_5(), G502_X_PLUS, false),
            (format_5(), G502_X_PLUS, true),
            (g502_x(), G502_X_WIRELESS, true),
            (untested_memory(), G502_X_PLUS, false),
        ];
        for (sim, product_id, receiver) in cases {
            let (mut task, sim) = open_sim_through(sim, product_id, false, receiver);
            assert!(!task.info.experimental, "{product_id:04x}, receiver {receiver}: no experimental saves");
            let state = task.state().unwrap();
            let saved = task.save_profile(2, &edited(&state, 2));
            assert_eq!(saved.is_ok(), task.info.writable, "{product_id:04x}, receiver {receiver}");
            if task.info.writable {
                task.restore_factory_profile(2).unwrap();
            } else {
                assert!(sim.lock().unwrap().written.is_empty());
            }
            assert!(!task.pending_undo_path().exists(), "{product_id:04x}, receiver {receiver}: nothing to undo later");
            forget_test_files();
        }
    }

    #[test]
    fn the_g502_hero_with_255_byte_sectors_still_creates_its_profile_list() {
        let sim = Sim::g502().resized(255, 2).blank();
        let (mut task, sim) = open_sim(sim, G502_HERO, false);
        assert!(task.info.verified && task.info.writable && !task.info.experimental);
        let state = task.state().unwrap();
        assert_eq!(state.profile_list, ProfileList::Factory);
        let state = task.save_profile(2, &edited(&state, 2)).unwrap();
        assert_eq!(state.profile_list, ProfileList::Own);
        assert_eq!(sim.lock().unwrap().written.last(), Some(&0));
        forget_test_files();
    }

    #[test]
    fn an_experimental_save_to_255_byte_sectors_can_be_kept_or_undone() {
        let (mut task, sim) = open_sim(untested_memory(), G502_X_PLUS, true);
        assert!(task.info.writable && task.info.experimental && !task.info.verified);
        let before = sim.lock().unwrap().user.clone();
        let state = task.state().unwrap();

        let saved = task.save_profile(2, &edited(&state, 2)).unwrap();
        assert_eq!(saved.profiles[1].settings.dpi_levels[0], 3250);
        assert!(task.pending_undo_path().exists(), "the undo is armed");
        {
            let mouse = sim.lock().unwrap();
            assert_eq!(mouse.written, [2]);
            assert_eq!(mouse.user[2].len(), 255);
            assert!(profile::crc_is_valid(&mouse.user[2]));
            // Nothing but the DPI level and the CRC changed.
            let changed: Vec<usize> = (0..255).filter(|&i| mouse.user[2][i] != before[2][i]).collect();
            assert_eq!(changed, [3, 4, 253, 254]);
        }

        task.undo_last_write().unwrap();
        assert_eq!(sim.lock().unwrap().user, before);
        assert!(!task.pending_undo_path().exists());
        assert!(!task.keep_changes(), "too late to keep it");

        // The profile list stays as it is on an experimental mouse.
        assert!(task.set_profile_enabled(2, false).is_err());

        task.save_profile(2, &edited(&state, 2)).unwrap();
        assert!(task.keep_changes());
        assert!(!task.pending_undo_path().exists());
        assert_eq!(parsed(&sim.lock().unwrap().user[2]).dpi_levels[0], 3250);
        forget_test_files();
    }

    #[test]
    fn the_time_to_keep_a_save_starts_when_it_is_made() {
        let (mut task, sim) = open_sim(untested_memory(), G502_X_PLUS, true);
        let state = task.state().unwrap();
        sim.lock().unwrap().write_takes = Duration::from_millis(600);
        let left = || crate::undo::UNDO_AFTER - Duration::from_millis(300);
        task.save_profile(2, &edited(&state, 2)).unwrap();
        assert!(task.undo.left().unwrap() > left(), "after a save");
        task.restore_factory_profile(2).unwrap();
        assert!(task.undo.left().unwrap() > left(), "after a factory reset");
        forget_test_files();
    }

    /// Two mice of one model share the folder of their backups. The first was unplugged, or PeriHub closed, before its save
    /// was kept: the second one is left as it is, also when it is saved to, and the first gets its backup back when it is
    /// opened again, on another connection too: its unit id is the same on all of them.
    #[test]
    fn a_save_left_pending_on_one_mouse_is_not_undone_on_another_one() {
        let unit = |id: [u8; 4]| {
            let mut sim = g502_x();
            sim.device_info = [&[1][..], &id].concat();
            Arc::new(Mutex::new(sim))
        };
        let (a, b) = (unit([0x11, 0x22, 0x33, 0x44]), unit([0x55, 0x66, 0x77, 0x88]));
        {
            let mut mouse = b.lock().unwrap();
            mouse.user[2] = mouse.user[3].clone();
        }
        let before = (a.lock().unwrap().user.clone(), b.lock().unwrap().user.clone());
        let receiver = |sim: &Arc<Mutex<Sim>>| {
            let dev = HidppDevice::behind_receiver(sim_connection(sim, None), None, 1, true).unwrap();
            MouseTask::open(dev, model_of(G502_X_WIRELESS), true).unwrap()
        };
        let mut task = receiver(&a);
        let state = task.state().unwrap();
        task.save_profile(2, &edited(&state, 2)).unwrap();
        drop(task);

        let mut task = receiver(&b);
        assert_eq!(b.lock().unwrap().user, before.1, "the first mouse's backup went onto the second one");
        let state = task.state().unwrap();
        task.save_profile(1, &edited(&state, 1)).unwrap();
        assert!(task.keep_changes());
        drop(task);

        assert_ne!(a.lock().unwrap().user, before.0);
        let dev = HidppDevice::new(sim_connection(&a, None), models::WIRED_INDEX, true).unwrap();
        drop(MouseTask::open(dev, model_of(G502_X_WIRELESS), true).unwrap());
        assert_eq!(a.lock().unwrap().user, before.0, "the first mouse did not get its backup back");
        forget_test_files();
    }

    #[test]
    fn read_only_mode_refuses_saves_switches_and_previews() {
        let (mut task, sim) = open_sim(g502_x(), G502_X_WIRELESS, false);
        let state = task.state().unwrap();
        let mut sector = vec![0u8; task.sector_size() as usize];
        crate::hidpp::profile::write_crc(&mut sector);
        let _read_only = crate::writes::test::read_only_mode();
        assert!(matches!(task.save_profile(2, &edited(&state, 2)), Err(Error::ReadOnly)));
        assert!(matches!(task.restore_factory_profile(2), Err(Error::ReadOnly)));
        assert!(matches!(task.set_active_profile(2), Err(Error::ReadOnly)));
        assert!(matches!(task.preview_dpi(800), Err(Error::ReadOnly)));
        // Below the checks of the task, the connection itself refuses the memory write.
        assert!(matches!(task.dev.write_sector(2, &sector, &task.info.onboard), Err(Error::ReadOnly)));
        let mouse = sim.lock().unwrap();
        assert!(mouse.written.is_empty() && mouse.selected.is_empty() && mouse.writing.is_none());
        drop(mouse);
        assert!(task.state().is_ok(), "reads still work");
        assert!(!task.pending_undo_path().exists());
        forget_test_files();
    }

    /// Read-only mode goes on while the 20 seconds of an experimental save run out: nothing is sent, the undo is not
    /// given up, and it goes through at the next tick after the mode is off.
    #[test]
    fn an_undo_that_falls_due_in_read_only_mode_waits_for_it_to_go_off() {
        let (mut task, sim) = open_sim_through(g502_x(), G502_X_WIRELESS, true, true);
        let before = sim.lock().unwrap().user.clone();
        let state = task.state().unwrap();
        task.save_profile(2, &edited(&state, 2)).unwrap();
        let saved = sim.lock().unwrap().user.clone();
        assert_ne!(saved, before);

        {
            let _read_only = crate::writes::test::read_only_mode();
            task.undo.expire();
            let wait = task.tick().unwrap();
            assert!(wait > Duration::ZERO, "the thread would spin on an undo that cannot be sent");
            assert!(matches!(task.undo_last_write(), Err(Error::ReadOnly)));
            assert_eq!(sim.lock().unwrap().user, saved, "nothing is sent in read-only mode");
            assert!(task.undo.counting_down() && task.pending_undo_path().exists(), "the undo was given up");
        }
        task.tick().unwrap();
        assert_eq!(sim.lock().unwrap().user, before, "the save that was not kept stayed in the mouse");
        assert!(!task.pending_undo_path().exists());
        forget_test_files();
    }

    /// Between an experimental save and its undo the user, then an app profile, switch the mouse to another profile:
    /// the undo puts back the sectors that were saved and nothing else, and leaves the mouse on the profile it was
    /// switched to. The backup is of the memory, not of whichever profile is active.
    #[test]
    fn an_undo_after_a_change_of_profile_puts_back_the_sectors_that_were_saved() {
        let (mut task, sim) = open_sim_through(g502_x(), G502_X_WIRELESS, true, true);
        let before = sim.lock().unwrap().user.clone();
        let state = task.state().unwrap();
        task.save_profile(2, &edited(&state, 2)).unwrap();
        let saved = sim.lock().unwrap().user.clone();
        assert_ne!(saved[2], before[2]);
        assert_eq!(sim.lock().unwrap().written, [2]);

        task.set_active_profile(3).unwrap();
        assert!(task.switch_profile_if_enabled(1).unwrap());
        assert!(task.pending_undo_path().exists(), "a change of profile is no reason to give the undo up");
        task.undo.expire();
        task.tick().unwrap();

        assert_eq!(sim.lock().unwrap().user, before, "the save was not undone, or something else was written");
        assert_eq!(sim.lock().unwrap().written, [2, 2], "the undo wrote a sector that was not saved");
        assert_eq!(sim.lock().unwrap().active, [0, 1], "the mouse is not on the profile it was switched to");
        assert!(!task.pending_undo_path().exists());
        forget_test_files();
    }

    /// A panic on the mouse's thread with an experimental save waiting to be undone, in the middle of the save, in
    /// the request that made it or in the tick after it: the thread ends, the mark of the save stays on the disk,
    /// and when the manager opens the mouse again the backup goes back before anything else.
    #[test]
    fn a_panic_with_an_undo_pending_is_undone_when_the_mouse_is_opened_again() {
        use crate::worker::Worker;
        use std::sync::atomic::AtomicBool;

        struct Doomed {
            task: MouseTask,
            panic_in_tick: Arc<AtomicBool>,
        }
        impl DeviceTask for Doomed {
            fn tick(&mut self) -> Result<Duration> {
                assert!(!self.panic_in_tick.load(Ordering::SeqCst), "a tick went wrong");
                self.task.tick()
            }
        }

        // The thread of the mouse is named like the test's, so that both use the same folder for the backups.
        let name = std::thread::current().name().unwrap().to_string();
        for case in ["in the middle of the save", "in the request that saved", "in the tick after the save"] {
            let (task, sim) = open_sim_through(g502_x(), G502_X_WIRELESS, true, true);
            let before = sim.lock().unwrap().user.clone();
            let panic_in_tick = Arc::new(AtomicBool::new(false));
            let worker = Worker::spawn(&name, Doomed { task, panic_in_tick: panic_in_tick.clone() });
            let save = |d: &mut Doomed| {
                let state = d.task.state()?;
                d.task.save_profile(2, &edited(&state, 2))
            };
            match case {
                "in the middle of the save" => {
                    sim.lock().unwrap().panic_after_writes = Some(1);
                    assert!(matches!(worker.call(move |d| save(d).map(|_| ())), Err(Error::NotConnected)), "{case}");
                }
                "in the request that saved" => {
                    let died = worker.call(move |d| -> Result<()> {
                        save(d)?;
                        panic!("an answer was shorter than documented");
                    });
                    assert!(matches!(died, Err(Error::NotConnected)), "{case}");
                }
                _ => {
                    worker.call(move |d| save(d).map(|_| ())).unwrap();
                    panic_in_tick.store(true, Ordering::SeqCst);
                    // The tick that follows the next request panics.
                    let _ = worker.call(|_| Ok(()));
                }
            }
            for _ in 0..400 {
                if !worker.is_alive() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            assert!(!worker.is_alive(), "{case}: the thread of the mouse did not end");
            assert_ne!(sim.lock().unwrap().user[2], before[2], "{case}: the save did not get to the mouse");
            let mark = config::config_dir().join("backups").join(model_of(G502_X_WIRELESS).backup_dir());
            assert!(mark.join(crate::undo::PENDING_FILE).exists(), "{case}: the save is not marked as not kept");

            // The manager opens the mouse again.
            let dev = HidppDevice::behind_receiver(sim_connection(&sim, None), None, 1, true).unwrap();
            let task = MouseTask::open(dev, model_of(G502_X_WIRELESS), true).unwrap();
            assert_eq!(sim.lock().unwrap().user, before, "{case}: the backup did not go back");
            assert!(!task.pending_undo_path().exists() && !task.info.pending_undo, "{case}");
            forget_test_files();
        }
    }

    /// The error of a write the mouse does not keep goes to the interface, and from there into reports: it never
    /// names the folder of the backups, which holds the user's name (the backup's id is all the log shows).
    #[test]
    fn a_write_that_does_not_read_back_is_reported_without_the_path_of_the_backups() {
        let (mut task, sim) = open_sim(g502_x(), G502_X_WIRELESS, false);
        sim.lock().unwrap().forgets_writes = true;
        let state = task.state().unwrap();
        let error = task.save_profile(2, &edited(&state, 2)).unwrap_err().to_string();
        assert!(error.contains("read back differs from what was written"), "{error}");
        let folder = config::config_dir();
        let user = folder.to_string_lossy();
        assert!(!error.contains(user.as_ref()), "the error names a folder of the user's: {error}");
        assert!(error.contains("Backups"), "it does not say where the backup is: {error}");
        forget_test_files();
    }

    #[test]
    fn a_mouse_opens_in_read_only_mode_without_a_write() {
        let _read_only = crate::writes::test::read_only_mode();
        let (task, sim) = open_sim(g502_x(), G502_X_WIRELESS, false);
        assert!(task.info.verified);
        let mouse = sim.lock().unwrap();
        assert!(mouse.written.is_empty() && mouse.selected.is_empty());
        drop(mouse);
        forget_test_files();
    }

    #[test]
    fn the_g502_x_wireless_is_supported_straight_away() {
        let (mut task, sim) = open_sim(g502_x(), G502_X_WIRELESS, false);
        assert!(task.info.verified && task.info.writable && !task.info.experimental);
        let state = task.state().unwrap();
        let saved = task.save_profile(2, &edited(&state, 2)).unwrap();
        assert_eq!(saved.profiles[1].settings.dpi_levels[0], 3250);
        assert!(!task.pending_undo_path().exists(), "verified mice do not need a 15-second undo");
        assert_eq!(sim.lock().unwrap().written, [2]);
        forget_test_files();
    }

    #[test]
    fn a_macro_longer_than_a_255_byte_sector_is_saved_and_read_back() {
        use crate::hidpp::macros::{MacroKind, MacroStep};
        let (mut task, sim) = open_sim(g502_x(), G502_X_WIRELESS, false);
        let state = task.state().unwrap();
        // 120 key presses: more than one sector of 253 bytes of macro.
        let press: Vec<MacroStep> = (0..120u8)
            .flat_map(|i| {
                let key = 0x04 + i % 26;
                [MacroStep::KeyDown { modifiers: 0, key }, MacroStep::KeyUp { modifiers: 0, key }]
            })
            .collect();
        let long = Macro { kind: MacroKind::Once, press, release: Vec::new() };
        let mut settings = state.profiles[1].settings.clone();
        settings.buttons[5] = ButtonAction::Macro { sector: 0, offset: 0, content: Some(long.clone()) };

        let saved = task.save_profile(2, &settings).unwrap();
        let ButtonAction::Macro { content, .. } = &saved.profiles[1].settings.buttons[5] else {
            panic!("button 6 holds no macro: {:?}", saved.profiles[1].settings.buttons[5]);
        };
        assert_eq!(content.as_ref(), Some(&long));
        let mouse = sim.lock().unwrap();
        // The macro's sectors first, the profile that points to them last.
        assert!(mouse.written.len() >= 3, "{:?}", mouse.written);
        assert_eq!(mouse.written.last(), Some(&2));
        assert!(mouse.written[..mouse.written.len() - 1].iter().all(|&s| s > 5));
        for &sector in &mouse.written {
            assert_eq!(mouse.user[sector as usize].len(), 255);
            assert!(profile::crc_is_valid(&mouse.user[sector as usize]), "sector {sector}");
        }
        drop(mouse);
        task.keep_changes();
        forget_test_files();
    }

    #[test]
    fn a_macro_that_holds_too_many_keys_is_saved_with_six() {
        use crate::hidpp::macros::{MacroKind, MacroStep};
        let (mut task, _sim) = open_sim(g502_x(), G502_X_WIRELESS, false);
        let state = task.state().unwrap();
        let down = (4..12u8).map(|key| MacroStep::KeyDown { modifiers: 0, key });
        let up = (4..12u8).map(|key| MacroStep::KeyUp { modifiers: 0, key });
        let recorded = Macro { kind: MacroKind::Once, press: down.chain(up).collect(), release: Vec::new() };
        let mut limited = recorded.clone();
        limited.limit_held_keys();
        assert_ne!(limited, recorded);
        let saved = task.save_profile(2, &with_macro(&state, 2, recorded)).unwrap();
        let ButtonAction::Macro { content, .. } = &saved.profiles[1].settings.buttons[5] else { panic!("no macro") };
        assert_eq!(content.as_ref(), Some(&limited));
        task.keep_changes();
        forget_test_files();
    }

    /// Replacing a macro writes the new one next to it, so a long one may not fit until it is taken off.
    #[test]
    fn a_changed_macro_without_room_next_to_the_old_one_says_what_to_do() {
        use crate::hidpp::macros::MacroStep;
        let (mut task, sim) = open_sim(g502_x(), G502_X_WIRELESS, false);
        let state = task.state().unwrap();
        // Too long by itself: shorter macros are the answer.
        let mut endless = typing(1);
        endless.press.extend(vec![MacroStep::Delay { ms: 1 }; 1000]);
        let error = task.save_profile(2, &with_macro(&state, 2, endless)).unwrap_err().to_string();
        assert!(error.contains("make the macros shorter"), "{error}");

        // 1531 bytes: seven of the ten free sectors.
        let saved = task.save_profile(2, &with_macro(&state, 2, typing(255))).unwrap();
        let mut settings = saved.profiles[1].settings.clone();
        let ButtonAction::Macro { content: Some(content), .. } = &mut settings.buttons[5] else { panic!("no macro") };
        content.press.push(MacroStep::Delay { ms: 1 });
        sim.lock().unwrap().written.clear();
        let error = task.save_profile(2, &settings).unwrap_err().to_string();
        assert!(error.contains("next to the one it replaces"), "{error}");
        assert!(sim.lock().unwrap().written.is_empty());

        // What the message says works.
        task.save_profile(2, &state.profiles[1].settings).unwrap();
        task.save_profile(2, &settings).unwrap();
        task.keep_changes();
        forget_test_files();
    }

    /// A macro of `count` keys, each pressed and released.
    fn typing(count: u8) -> Macro {
        use crate::hidpp::macros::{MacroKind, MacroStep};
        let press = (0..count)
            .flat_map(|i| {
                let key = 0x04 + i % 26;
                [MacroStep::KeyDown { modifiers: 0, key }, MacroStep::KeyUp { modifiers: 0, key }]
            })
            .collect();
        Macro { kind: MacroKind::Once, press, release: Vec::new() }
    }

    fn with_macro(state: &MouseState, profile: u8, content: Macro) -> ProfileSettings {
        let mut settings = state.profiles[profile as usize - 1].settings.clone();
        settings.buttons[5] = ButtonAction::Macro { sector: 0, offset: 0, content: Some(content) };
        settings
    }

    /// A mouse with a macro over two sectors in profile 2, and the second of them.
    fn with_a_long_macro() -> (MouseTask, Arc<Mutex<Sim>>, u16) {
        let (mut task, sim) = open_sim(g502_x(), G502_X_WIRELESS, false);
        let state = task.state().unwrap();
        task.save_profile(2, &with_macro(&state, 2, typing(80))).unwrap();
        let mut mouse = sim.lock().unwrap();
        assert_eq!(mouse.written.len(), 3, "two macro sectors and the profile: {:?}", mouse.written);
        let second = mouse.written[..2].iter().copied().max().unwrap();
        mouse.written.clear();
        drop(mouse);
        (task, sim, second)
    }

    /// The mouse falls asleep for one request while a save looks for the sectors the macros in it use: the rest of a
    /// macro must not look free, or the new macro is written over it.
    #[test]
    fn a_macro_is_not_written_over_another_one_when_the_mouse_does_not_answer_for_a_moment() {
        let (mut task, sim, second) = with_a_long_macro();
        let state = task.state().unwrap();
        let before = sim.lock().unwrap().user.clone();
        sim.lock().unwrap().refused_sector_reads.insert(second, ASLEEP);
        let result = task.save_profile(1, &with_macro(&state, 1, typing(3)));
        assert!(matches!(result, Err(Error::Unreachable)), "{result:?}");
        assert!(sim.lock().unwrap().written.is_empty());

        // The mouse is back: the same save goes to sectors nothing uses.
        task.save_profile(1, &with_macro(&state, 1, typing(3))).unwrap();
        let mouse = sim.lock().unwrap();
        assert!(!mouse.written.contains(&second));
        assert_eq!(mouse.user[2], before[2]);
        assert_eq!(mouse.user[second as usize], before[second as usize], "the macro of profile 2 was written over");
        drop(mouse);
        forget_test_files();
    }

    /// A macro PeriHub cannot follow to its end (another program's) may go on in any sector: the page still opens and
    /// the profiles can be saved, but there is no room known to be free for a new macro.
    #[test]
    fn no_macro_is_added_while_the_sectors_of_another_one_are_not_known() {
        let (mut task, sim, second) = with_a_long_macro();
        {
            let mut mouse = sim.lock().unwrap();
            let sector = &mut mouse.user[second as usize];
            sector[0] = 0x90; // no such command
            profile::write_crc(sector);
        }
        task.memory = None;
        let state = task.state().unwrap();
        assert!(matches!(state.profiles[1].settings.buttons[5], ButtonAction::Macro { content: None, .. }));
        let error = task.save_profile(1, &with_macro(&state, 1, typing(3))).unwrap_err().to_string();
        assert!(error.contains("profile 2 has a macro that PeriHub cannot read to its end"), "{error}");
        assert!(sim.lock().unwrap().written.is_empty());

        // A save without a new macro needs no room, and one that takes that macro off its button makes some.
        task.save_profile(1, &edited(&state, 1)).unwrap();
        let mut without = state.profiles[1].settings.clone();
        without.buttons[5] = without.buttons[4].clone();
        task.save_profile(2, &without).unwrap();
        task.save_profile(1, &with_macro(&state, 1, typing(3))).unwrap();
        forget_test_files();
    }

    #[test]
    fn an_experimental_mouse_without_a_profile_list_is_not_saved_to() {
        let (mut task, sim) = open_sim(untested_memory().blank(), G502_X_PLUS, true);
        let state = task.state().unwrap();
        assert_eq!(state.profile_list, ProfileList::Factory);
        let error = task.save_profile(1, &edited(&state, 1)).unwrap_err().to_string();
        assert!(error.contains("never had profiles saved"), "{error}");
        assert!(sim.lock().unwrap().written.is_empty());
        assert!(!task.pending_undo_path().exists());
        forget_test_files();
    }

    // ---- The G604, from the answers of a real one ----

    const G604: u16 = 0x4085;

    /// The feature table of a G604 through its LIGHTSPEED receiver, as the debug log of libratbag's issue #1477
    /// (a G604 on Linux, May 2023) shows it: 32 features after the root, hidden ones included. PeriHub never
    /// calls those that are not in `ALLOWED_FEATURES`: 0x0020 (reset) and 0x00C2 (firmware update) are there.
    const G604_FEATURES: &[u16] = &[
        feature::ROOT,
        0x0001,
        0x0003,
        0x0005,
        0x1D4B,
        0x0020,
        feature::BATTERY_STATUS,
        feature::COLOR_LED_EFFECTS,
        0x1300,
        feature::ONBOARD_PROFILES,
        0x8110,
        feature::REPORT_RATE,
        feature::ADJUSTABLE_DPI,
        0x00C2,
        0x1802,
        0x1803,
        0x1805,
        0x1806,
        0x1813,
        0x1830,
        0x1890,
        0x1891,
        0x1861,
        0x1801,
        0x18B1,
        0x1DF3,
        0x1E00,
        0x1EB0,
        0x1E22,
        0x2121,
        0x18C0,
        0x1814,
        0x1815,
    ];
    /// The type (flags) and version of each G604 feature after the root.
    const G604_TABLE: &[(u8, u8)] = &[
        (0, 1),
        (0, 2),
        (0, 0),
        (0, 0),
        (0, 0),
        (0, 0),
        (0, 4),
        (0, 0),
        (0, 0),
        (0, 0),
        (0, 0),
        (0, 1),
        (0, 0),
        (0x60, 0),
        (0x60, 0),
        (0x60, 0),
        (0x60, 4),
        (0x60, 0),
        (0x60, 0),
        (0x60, 5),
        (0x60, 5),
        (0x60, 0),
        (0x60, 0),
        (0x60, 0),
        (0x60, 0),
        (0x40, 0),
        (0x60, 0),
        (0x60, 0),
        (0, 0),
        (0x60, 0),
        (0, 1),
        (0, 1),
    ];

    /// A G604 as that log shows it: memory format 3 in 255-byte sectors, 5 profiles with one factory profile,
    /// 16 buttons, the profile list and profiles 1 to 5 and the macro sectors 6 and 7 as the mouse held them
    /// (profile 3 active, profiles 4 and 5 disabled), 100 to 25600 DPI in steps of 50 (4750 now, 800 the default), the
    /// polling intervals 1, 2, 4 and 8 ms, one logo LED zone with four effects, and 90 % of battery. The log
    /// has no name, firmware or unit id: those are made up (and the unit id stays out of the transcript).
    fn g604() -> Sim {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/g604");
        let mut user: Vec<Vec<u8>> =
            (0..8).map(|s| std::fs::read(format!("{dir}/sector_{s:04x}.bin")).unwrap()).collect();
        // The sectors the log did not read.
        user.resize(16, vec![0xFF; 255]);
        let onboard = OnboardInfo {
            memory_model: 1,
            profile_format: 3,
            macro_format: 1,
            profile_count: 5,
            rom_profile_count: 1,
            button_count: 16,
            sector_count: 16,
            sector_size: 255,
            has_gshift: true,
            has_dpi_shift: true,
        };
        let mut sim = Sim::new(user, onboard);
        sim.features = G604_FEATURES;
        sim.table = G604_TABLE.to_vec();
        sim.name = "G604 LIGHTSPEED";
        sim.device_info = vec![0x01, 0x12, 0x34, 0x56, 0x78, 0x00, 0x06, 0xB0, 0x24, 0x40, 0x85, 0, 0, 0, 0, 0];
        sim.active = [0, 3];
        sim.dpi_sensor = [4750, 800];
        sim.battery = vec![0x5A, 0x32, 0x00];
        sim.led_info = vec![1, 0, 3, 0, 4];
        sim.led_zone = vec![0, 0, 1, 4];
        sim.led_effects = vec![
            vec![0, 0, 0, 0, 0, 0, 0, 0],
            vec![0, 1, 0, 1, 0, 0, 0, 0],
            vec![0, 2, 0, 3, 0xC0, 5, 3, 0xE8],
            vec![0, 3, 0, 0x0A, 0xC1, 5, 0, 0x3C],
        ];
        sim
    }

    #[test]
    fn a_g604_is_read_through_its_receiver_as_its_own_answers_describe_it() {
        let (mut task, _) = open_sim_through(g604(), G604, true, true);
        let info = task.info.clone();
        assert_eq!((info.model.as_str(), info.product_id), ("G604", 0x4085));
        assert_eq!((info.onboard.profile_format, info.onboard.sector_size, info.onboard.button_count), (3, 255, 16));
        assert_eq!((info.dpi.min, info.dpi.max, info.dpi.step), (100, 25600, 50));
        assert_eq!(info.report_rates_ms, [1, 2, 4, 8]);
        assert_eq!(info.led_zones.len(), 1);
        assert_eq!((info.led_zones[0].location, info.led_zones[0].effects.clone()), (1, vec![0, 1, 3, 10]));
        assert_eq!(info.features.len(), 32, "the whole feature table is listed for the test report");
        assert!(info.extended.is_none(), "no extended DPI or polling rate: it has 0x2201 and 0x8060");
        assert_eq!(info.profile_list, ProfileList::Own);
        // Format 3 in 255-byte sectors is a tested memory: over the radio saves are experimental, with the undo.
        assert!(info.verified && info.writable && info.experimental && info.receiver && info.bluetooth.is_none());

        let state = task.state().unwrap();
        assert_eq!(state.active_profile, 3, "the mouse says 3, as the G502 HERO does: a profile number from 1");
        assert_eq!(state.profiles.iter().map(|p| p.enabled).collect::<Vec<_>>(), [true, true, true, false, false]);
        let first = &state.profiles[0].settings;
        assert_eq!((first.report_rate_ms, first.dpi_levels.clone(), first.default_dpi_index), (1, vec![4000], 0));
        assert_eq!(first.buttons.len(), 16);
        assert_eq!(first.buttons[0], ButtonAction::Mouse { button: 1 });
        assert_eq!(first.buttons[2], ButtonAction::Mouse { button: 3 });
        assert_eq!(first.buttons[3], ButtonAction::Special { function: profile::SpecialFunction::GShift });
        assert!(matches!(first.buttons[6], ButtonAction::Macro { sector: 6, offset: 0, .. }));
        // The last three slots are the wheel's scroll down and scroll up, and a slot with no function (issue #167).
        assert_eq!(first.buttons[13], ButtonAction::Special { function: profile::SpecialFunction::ScrollDown });
        assert_eq!(first.buttons[14], ButtonAction::Special { function: profile::SpecialFunction::ScrollUp });
        assert_eq!(first.buttons[15], ButtonAction::Special { function: profile::SpecialFunction::NoAction });
        assert!(first.gshift_buttons.iter().all(|b| *b == ButtonAction::Disabled));
        assert_eq!(state.profiles[2].settings.dpi_levels, [4750]);
        assert_eq!(state.profiles[4].settings.dpi_levels, [400, 800, 1600, 3200]);
        assert_eq!(state.profiles[4].settings.default_dpi_index, 1);
        assert_eq!(state.profiles[1].settings.buttons[6], ButtonAction::Key { modifiers: 0x00, key: 0x6C });

        let live = task.live().unwrap();
        assert_eq!(live.battery, Some(Battery { percent: 90, estimated: false, state: BatteryState::Discharging }));
        assert_eq!((live.active_profile, live.active_dpi_index, live.current_dpi), (3, 0, 4750));
        forget_test_files();
    }

    /// Opens the simulated mouse over Bluetooth Low Energy, where its answers come on device index 0x00.
    fn open_sim_over_bluetooth(sim: Sim, product_id: u16, untested_saves: bool) -> (MouseTask, Arc<Mutex<Sim>>) {
        let (fake, sim) = sim_transport(sim, Some(0x00));
        let dev = HidppDevice::over_bluetooth(fake, true).unwrap();
        let task = MouseTask::open(dev, model_of(product_id), untested_saves).unwrap();
        (task, sim)
    }

    #[test]
    fn a_g604_over_bluetooth_is_read_like_through_its_receiver_and_saved_to_as_an_experimental_feature() {
        let model = models::find_bluetooth(0xB024).unwrap();
        assert_eq!(model.product_id, G604);
        // In the interface, which offers the undo: format 3 in 255-byte sectors is a tested memory (issue #43).
        let (mut task, sim) = open_sim_over_bluetooth(g604(), G604, true);
        let info = task.info.clone();
        assert_eq!((info.model.as_str(), info.bluetooth, info.receiver), ("G604", Some(0xB024), false));
        assert!(info.verified && info.writable && info.experimental && info.writable_format);
        // A tester confirmed saving over Bluetooth (issue #43): the level shown changes, the safeties do not.
        assert!(info.bluetooth_confirmed);
        assert_eq!((info.dpi.min, info.dpi.max, info.dpi.step), (100, 25600, 50));
        assert_eq!(info.report_rates_ms, [1, 2, 4, 8]);
        assert_eq!(info.profile_list, ProfileList::Own);
        let state = task.state().unwrap();
        assert_eq!((state.active_profile, state.profiles.len()), (3, 5));
        assert_eq!(state.profiles[0].settings.dpi_levels, [4000]);
        // The battery is read, as through a receiver.
        let live = task.live().unwrap();
        assert_eq!(live.battery.map(|b| b.percent), Some(90));
        assert_eq!(live.current_dpi, 4750);
        // The transcript for the test report names the Bluetooth id, holds no unit id, and only reads.
        assert!(info.transcript.contains("b024") && !info.transcript.contains("12 34 56 78"));
        assert!(info.transcript.contains("\"access\": \"read-only\""));
        assert!(crate::writes::entries().is_empty(), "opening the mouse sends no change");

        // The active profile and the DPI level, in the mouse's RAM, as through a receiver.
        task.set_active_profile(2).unwrap();
        task.set_active_dpi_index(0).unwrap();
        task.preview_dpi(1600).unwrap();
        assert_eq!(sim.lock().unwrap().selected, [[0, 2]]);

        // A save: a backup first, the sector read back, and undone unless it is kept.
        let before = sim.lock().unwrap().user.clone();
        let saved = task.save_profile(1, &edited(&state, 1)).unwrap();
        assert_eq!(saved.profiles[0].settings.dpi_levels[0], 3250);
        assert_eq!(sim.lock().unwrap().written, [1]);
        assert!(task.pending_undo_path().exists(), "the 15-second undo is armed");
        task.undo_last_write().unwrap();
        assert_eq!(sim.lock().unwrap().user, before);
        assert!(!task.pending_undo_path().exists());
        // The profile list stays as it is, as with every experimental save.
        assert!(task.set_profile_enabled(2, false).is_err());
        assert_eq!(sim.lock().unwrap().user[0], before[0]);

        // The write log, and so the test report, has every change sent over Bluetooth with the mouse's answer.
        let log = crate::writes::entries();
        let kinds = |kind: &str| log.iter().filter(|e| e.kind == kind).count();
        // The save and the undo: one sector each, 16 blocks of data for 255 bytes.
        assert_eq!(kinds("HID++ 0x8100 function 6"), 2);
        assert_eq!(kinds("HID++ 0x8100 function 7"), 32);
        assert_eq!(kinds("HID++ 0x8100 function 8"), 2);
        assert!(log.iter().all(|e| e.device == "G604" && e.result.starts_with("ok, answer empty, ")), "{log:?}");
        assert!(log.iter().all(|e| e.result.ends_with(" ms")), "{log:?}");
        forget_test_files();
    }

    #[test]
    fn the_command_line_never_changes_a_mouse_over_bluetooth() {
        // Without the interface's undo, nothing is sent over Bluetooth, not even to RAM.
        let (mut task, sim) = open_sim_over_bluetooth(g604(), G604, false);
        let info = task.info.clone();
        assert!(!info.verified && !info.writable && !info.experimental);
        assert!(info.writable_format, "the memory is one PeriHub can write: only the connection is the reason");
        let state = task.state().unwrap();
        assert!(task.set_active_profile(2).unwrap_err().to_string().contains("Bluetooth"));
        assert!(task.set_active_dpi_index(1).is_err());
        assert!(task.preview_dpi(1600).is_err());
        assert!(task.save_profile(1, &edited(&state, 1)).unwrap_err().to_string().contains("Bluetooth"));
        assert!(task.set_profile_enabled(2, false).is_err());
        {
            let mouse = sim.lock().unwrap();
            assert!(mouse.written.is_empty() && mouse.selected.is_empty());
        }
        // Not even the DPI is written to the sensor, or the mode of the mouse switched.
        assert!(task.dev.set_sensor_dpi(0, 1600).is_err());
        assert!(task.dev.set_onboard_mode(HOST_MODE).is_err());
        assert!(crate::writes::entries().is_empty(), "nothing was sent");
        forget_test_files();
    }

    #[test]
    fn over_bluetooth_a_memory_format_nobody_saved_to_stays_read_only() {
        // Format 2 in 255-byte sectors is one PeriHub writes, but nobody has saved to it yet (the confirmed one has
        // 256): experimental with a cable only, never over Bluetooth, as through a receiver.
        let (mut task, sim) = open_sim_over_bluetooth(g604().resized(255, 2), G604, true);
        let info = task.info.clone();
        assert!(!info.verified && !info.writable && !info.experimental && info.writable_format);
        let state = task.state().unwrap();
        assert!(task.save_profile(1, &edited(&state, 1)).is_err());
        assert!(task.set_active_profile(2).is_err());
        let mouse = sim.lock().unwrap();
        assert!(mouse.written.is_empty() && mouse.selected.is_empty());
        drop(mouse);
        forget_test_files();
    }

    #[test]
    fn a_g604_that_stops_answering_in_the_middle_of_a_save_over_bluetooth_gets_its_backup_back_when_it_is_back() {
        let mut sim = g604();
        // The profile sector is written whole, then the mouse goes away before PeriHub reads it back.
        sim.asleep_after_writes = Some(1);
        let (mut task, sim) = open_sim_over_bluetooth(sim, G604, true);
        let before = sim.lock().unwrap().user.clone();
        let state = task.state().unwrap();
        let error = task.save_profile(1, &edited(&state, 1)).unwrap_err().to_string();
        assert!(error.contains("stopped answering in the middle of the save"), "{error}");
        assert!(error.contains("puts the backup back by itself"), "{error}");
        assert_ne!(sim.lock().unwrap().user[1], before[1], "the new profile is in the mouse");
        assert!(task.pending_undo_path().exists(), "the save is marked as not kept");
        drop(task);

        // The mouse is back, and the manager opens it again: the backup goes back before anything else.
        {
            let mouse = sim.lock().unwrap();
            mouse.gone.store(false, Ordering::SeqCst);
        }
        sim.lock().unwrap().asleep_after_writes = None;
        let dev = HidppDevice::over_bluetooth(sim_connection(&sim, Some(0x00)), true).unwrap();
        let task = MouseTask::open(dev, model_of(G604), true).unwrap();
        assert_eq!(sim.lock().unwrap().user, before);
        assert!(!task.pending_undo_path().exists() && !task.info.pending_undo);
        forget_test_files();
    }

    /// A connection to the simulated mouse on which, while `busy` is set, another program has the mouse: the
    /// mouse answers only that program's requests (another software id), never PeriHub's.
    struct SharedWithAnotherProgram {
        mouse: FakeDevice,
        busy: Arc<AtomicBool>,
    }

    impl crate::hidpp::Transport for SharedWithAnotherProgram {
        fn write(&self, data: &[u8]) -> Result<()> {
            if !self.busy.load(Ordering::SeqCst) {
                return self.mouse.write(data);
            }
            let mut other = reply(data, &[]);
            other[3] = (other[3] & 0xF0) | 0x01;
            self.mouse.pending.lock().unwrap().push_back(other);
            Ok(())
        }

        fn read_timeout(&self, buf: &mut [u8], millis: i32) -> Result<usize> {
            self.mouse.read_timeout(buf, millis)
        }
    }

    /// Issue #43: with Logitech's Onboard Memory Manager open, PeriHub said the G604 over Bluetooth was asleep. A
    /// mouse that answers another program and not PeriHub is in use, and opens again once that program is closed.
    #[test]
    fn a_g604_over_bluetooth_used_by_another_program_is_in_use_and_comes_back_when_it_is_closed() {
        let sim = Arc::new(Mutex::new(g604()));
        let busy = Arc::new(AtomicBool::new(false));
        let connect = || SharedWithAnotherProgram { mouse: sim_connection(&sim, Some(0x00)), busy: busy.clone() };
        // It was opened, then the other program took it while PeriHub read it.
        let dev = HidppDevice::over_bluetooth(connect(), true).unwrap();
        busy.store(true, Ordering::SeqCst);
        let opened = MouseTask::open(dev, model_of(G604), true);
        assert!(matches!(opened, Err(OpenFailure { error: Error::InUse, .. })));
        // The next pass of the manager opens it again: still taken.
        assert!(matches!(HidppDevice::over_bluetooth(connect(), true), Err(Error::InUse)));
        // The other program is closed.
        busy.store(false, Ordering::SeqCst);
        let dev = HidppDevice::over_bluetooth(connect(), true).unwrap();
        let task = MouseTask::open(dev, model_of(G604), true).unwrap();
        assert_eq!(task.info.model, "G604");
        forget_test_files();
    }

    #[test]
    fn a_mouse_over_bluetooth_that_does_not_answer_is_asleep_not_broken() {
        let silent = FakeDevice::new(|_| Vec::new());
        // The ping of the connection finds nobody: not an error to show, the manager asks again.
        assert!(matches!(HidppDevice::over_bluetooth(silent, true), Err(Error::Unreachable)));
    }

    #[test]
    fn set_active_profile_refuses_a_disabled_profile_before_sending_anything() {
        let mut sim = Sim::g502();
        sim.user[0] = profile::build_directory(&[true, true, false, true, false], 256);
        sim.refuses_disabled_profiles = true;
        let (mut task, sim) = open_sim(sim, G502_HERO, false);
        assert_eq!(task.info.enabled_profiles, vec![true, true, false, true, false]);

        let err = task.set_active_profile(3).unwrap_err().to_string();
        assert!(err.contains("disabled"), "{err}");
        {
            let mouse = sim.lock().unwrap();
            assert!(mouse.selected.is_empty() && mouse.refused_switches.is_empty());
        }

        // Enabling profile 3 updates `enabled_profiles` and lets the switch proceed.
        let state = task.set_profile_enabled(3, true).unwrap();
        assert_eq!(state.profiles.iter().map(|p| p.enabled).collect::<Vec<_>>(), [true, true, true, true, false]);
        assert_eq!(task.info.enabled_profiles, vec![true, true, true, true, false]);
        task.set_active_profile(3).unwrap();
        assert_eq!(sim.lock().unwrap().selected, [[0, 3]]);
        forget_test_files();
    }

    /// App profiles switch with the profile list they last read (issue #124), and read it again after PeriHub
    /// wrote to the memory: a profile disabled since is not switched to.
    #[test]
    fn app_profile_switches_read_the_list_again_after_a_write_to_the_memory() {
        let mut sim = Sim::g502();
        sim.user[0] = profile::build_directory(&[true, true, true, false, false], 256);
        let (mut task, sim) = open_sim(sim, G502_HERO, false);
        assert!(task.switch_profile_if_enabled(2).unwrap());
        assert!(task.list_checked.is_some());
        assert!(task.switch_profile_if_enabled(1).unwrap());
        assert!(!task.switch_profile_if_enabled(4).unwrap(), "disabled in the list read before");

        task.set_profile_enabled(2, false).unwrap();
        assert!(!task.switch_profile_if_enabled(2).unwrap());
        assert_eq!(sim.lock().unwrap().selected, [[0, 2], [0, 1]]);
        forget_test_files();
    }

    #[test]
    fn a_known_model_with_an_unknown_memory_format_stays_read_only_and_records_profile_one() {
        let (memory, onboard) = g502_memory();
        let onboard = OnboardInfo { rom_profile_count: 2, ..onboard };
        let mut sim = Sim::new(memory, onboard).resized(255, 11);
        sim.features = PRO_FEATURES;
        let (mut task, sim) = open_sim(sim, G502_X_WIRELESS, true);
        assert!(!task.info.verified);
        assert!(!task.info.writable);
        assert!(!task.info.writable_format);
        assert!(!task.info.experimental);
        assert!(!task.info.switches_back);

        // Both user sector 1 (00 01) and factory sector 1 (01 01) were recorded read-only in the transcript.
        assert!(task.info.transcript.contains("00 01 00 00"));
        assert!(task.info.transcript.contains("01 01 00 00"));

        // Mode switches back and profile writes stay off for the unknown memory format.
        let state = task.state().unwrap();
        assert!(task.save_profile(1, &edited(&state, 1)).is_err());
        assert!(task.set_active_profile(2).is_err());
        assert!(task.dev.set_onboard_mode(ONBOARD_MODE).is_err());
        assert!(sim.lock().unwrap().written.is_empty());
    }

    /// Issue #363: a G305 behind its LIGHTSPEED receiver (1 profile, 6 buttons, format 3, 6x255B
    /// sectors) answered `0x8060` with `0x80` (8 ms only) while profile 1 held 1 ms (1000 Hz) and
    /// 400 / 800 / 1600 / 3200 DPI. Saving a DPI change (800 -> 850) and undoing it must succeed
    /// while keeping 1 ms, switching to the listed 8 ms must succeed, and unlisted rates (2 ms, 4 ms)
    /// must still be refused.
    #[test]
    fn a_g305_that_lists_only_8ms_on_8060_can_save_and_undo_a_profile_at_1ms() {
        const G305: u16 = 0x4074;
        let onboard = OnboardInfo {
            memory_model: 1,
            profile_format: 3,
            macro_format: 1,
            profile_count: 1,
            rom_profile_count: 1,
            button_count: 6,
            sector_count: 6,
            sector_size: 255,
            has_gshift: true,
            has_dpi_shift: true,
        };
        let mut user = vec![vec![0xFF; 255]; 6];
        user[0] = profile::build_directory(&[true], 255);
        let mut p1 = vec![0xFF; 255];
        p1[0] = 1; // 1 ms (1000 Hz)
        p1[1] = 1; // default level 2 (800 DPI)
        p1[2] = 0; // shift level 1 (400 DPI)
        for (i, dpi) in [400u16, 800, 1600, 3200, 0].into_iter().enumerate() {
            p1[3 + 2 * i..5 + 2 * i].copy_from_slice(&dpi.to_le_bytes());
        }
        p1[208..230].fill(0);
        profile::write_crc(&mut p1);
        user[1] = p1;

        let mut sim = Sim::new(user, onboard);
        sim.name = "G305 Lightspeed Wireless Gaming Mouse";
        sim.report_rate_mask = 0x80; // 8 ms only
        sim.dpi_list = vec![0x00, 0xC8, 0xE0, 0x32, 0x2E, 0xE0]; // 200-12000 step 50
        sim.dpi_sensor = [800, 800];
        sim.battery = vec![0x5A, 0x32, 0x00]; // 90 %

        let (mut task, sim) = open_sim_through(sim, G305, true, true);
        assert_eq!(task.info.report_rates_ms, [8]);
        assert!(task.info.writable && task.info.experimental && task.info.receiver);

        let state = task.state().unwrap();
        let original = state.profiles[0].settings.clone();
        assert_eq!(original.report_rate_ms, 1);
        assert_eq!(original.dpi_levels, [400, 800, 1600, 3200]);

        // Save test change: 800 -> 850 DPI, keeping 1 ms.
        let mut changed = original.clone();
        changed.dpi_levels[1] = 850;
        sim.lock().unwrap().user[1][10] ^= 1;
        assert!(task.save_profile(1, &changed).unwrap_err().to_string().contains("polling interval 1 ms"));
        assert!(sim.lock().unwrap().written.is_empty());
        sim.lock().unwrap().user[1][10] ^= 1;
        // #363 follow-up (build c42a27f): on the real G305, reading unwritten macro sectors 2..=5
        // answers invalid argument (0x02). Unreferenced macro sectors answering 0x02 are recorded
        // as blank in the backup so both saving and undoing succeed without touching sectors 2..=5.
        for s in 2..6 {
            sim.lock().unwrap().refused_sector_reads.insert(s, 0x02);
        }
        let saved = task.save_profile(1, &changed).unwrap();
        assert_eq!(saved.profiles[0].settings.dpi_levels[1], 850);
        assert_eq!(saved.profiles[0].settings.report_rate_ms, 1);
        assert_eq!(sim.lock().unwrap().written, [1]);

        // Undo puts 800 DPI and 1 ms back even while sectors 2..=5 still answer 0x02.
        let undone = task.undo_last_write().unwrap();
        assert_eq!(undone.state.profiles[0].settings.dpi_levels[1], 800);
        assert_eq!(undone.state.profiles[0].settings.report_rate_ms, 1);
        assert_eq!(sim.lock().unwrap().written, [1, 1]);

        // Any error other than 0x02 on an unreferenced sector must still fail without writing.
        sim.lock().unwrap().written.clear();
        sim.lock().unwrap().refused_sector_reads.insert(5, 0x04);
        let err = task.save_profile(1, &changed).unwrap_err().to_string();
        assert!(err.contains("backing up sector 5: hardware error (0x04)"), "{err}");
        assert!(sim.lock().unwrap().written.is_empty());
        assert!(!task.pending_undo_path().exists());
        sim.lock().unwrap().refused_sector_reads.insert(5, 0x02);

        // Unlisted rates (not in 0x8060 and not already in the profile) are still refused.
        for bad in [2, 4] {
            let mut wrong = original.clone();
            wrong.report_rate_ms = bad;
            let err = task.save_profile(1, &wrong).unwrap_err().to_string();
            assert!(err.contains(&format!("polling interval {bad} ms")), "{err}");
        }

        // A custom macro can be saved when macro sectors were previously unwritten, and once a
        // profile references sector 2, a 0x02 error reading sector 2 must fail the next backup.
        use crate::hidpp::macros::{MacroKind, MacroStep};
        let key = Macro {
            kind: MacroKind::Once,
            press: vec![MacroStep::KeyDown { modifiers: 0, key: 4 }, MacroStep::KeyUp { modifiers: 0, key: 4 }],
            release: Vec::new(),
        };
        let mut bound = original.clone();
        bound.buttons[5] = ButtonAction::Macro { sector: 0, offset: 0, content: Some(key.clone()) };
        let saved = task.save_profile(1, &bound).unwrap();
        assert_eq!(saved.profiles[0].settings.report_rate_ms, 1);
        assert!(
            matches!(&saved.profiles[0].settings.buttons[5], ButtonAction::Macro { content: Some(m), .. } if m == &key)
        );
        // Now profile 1 references sector 2: if sector 2 answers 0x02 during backup, refuse to save.
        sim.lock().unwrap().written.clear();
        sim.lock().unwrap().refused_sector_reads.insert(2, 0x02);
        let err = task.save_profile(1, &changed).unwrap_err().to_string();
        assert!(err.contains("backing up sector 2: invalid argument (0x02)"), "{err}");
        assert!(sim.lock().unwrap().written.is_empty());
        sim.lock().unwrap().refused_sector_reads.remove(&2);
        task.undo_last_write().unwrap();

        // Switching to the rate 0x8060 does list (8 ms) is accepted.
        let mut endurance = original.clone();
        endurance.report_rate_ms = 8;
        let saved = task.save_profile(1, &endurance).unwrap();
        assert_eq!(saved.profiles[0].settings.report_rate_ms, 8);
        task.keep_changes();
        // An older draft no longer authorizes 1 ms after the mouse has saved 8 ms.
        let writes = sim.lock().unwrap().written.clone();
        assert!(task.save_profile(1, &original).unwrap_err().to_string().contains("polling interval 1 ms"));
        assert_eq!(sim.lock().unwrap().written, writes);
        forget_test_files();
    }

    #[test]
    fn live_logo_rgb_reads_wired_g502_hero_logo_only_and_never_writes() {
        let g502_with_zones = || {
            let mut sim = Sim::g502();
            sim.features = LED_SIM_FEATURES;
            sim.led_info = vec![2];
            sim.led_zone = vec![0, 0, 1, 1];
            sim.led_locations = vec![1, 2];
            sim.led_effects = vec![vec![0, 0, 0, 10]];
            sim.led_live_color.insert(1, vec![1, 0x22, 0xD8, 0x64, 0, 0]);
            sim
        };

        // Wired G502 HERO with 0x8070 logo zone (location 2 at index 1) returns live RGB with no writes.
        let (mut task, sim) = open_sim(g502_with_zones(), G502_HERO, false);
        let changes_before = task.dev.changes();
        let rgb = task.live_logo_rgb().unwrap();
        assert_eq!(rgb, Some(crate::color::Rgb::new(0x22, 0xD8, 0x64)));
        assert_eq!(task.dev.changes(), changes_before);
        assert!(sim.lock().unwrap().written.is_empty());

        // Still works in read-only mode because 0x8070 fn 0x0C is read-only.
        let _read_only = crate::writes::test::read_only_mode();
        assert_eq!(task.live_logo_rgb().unwrap(), Some(crate::color::Rgb::new(0x22, 0xD8, 0x64)));
        assert_eq!(task.dev.changes(), changes_before);
        drop(_read_only);

        // Failed reads: mismatched zone echo and HID++ error are reported.
        sim.lock().unwrap().led_live_color.insert(1, vec![0, 0xFF, 0x00, 0x00]);
        assert!(matches!(task.live_logo_rgb(), Err(Error::Protocol(_))));
        sim.lock().unwrap().led_live_color.remove(&1);
        assert!(matches!(task.live_logo_rgb(), Err(Error::Hidpp(_))));

        // Guard: other PID (G502 HERO Wireless) returns Ok(None) without querying 0x8070 fn 0x0C.
        let (mut wireless_pid, _) = open_sim(g502_with_zones(), 0xC08D, false);
        assert_eq!(wireless_pid.live_logo_rgb().unwrap(), None);

        // Guard: G502 HERO behind a receiver returns Ok(None).
        let (fake, _) = sim_transport(g502_with_zones(), None);
        let dev = HidppDevice::behind_receiver(fake, None, 1, true).unwrap();
        let mut behind_receiver = MouseTask::open(dev, model_of(G502_HERO), false).unwrap();
        assert_eq!(behind_receiver.live_logo_rgb().unwrap(), None);

        // Guard: wired G502 HERO without a discovered 0x8070 logo zone (only location 1) returns Ok(None).
        let mut no_logo = g502_with_zones();
        no_logo.led_info = vec![1];
        no_logo.led_locations = vec![1];
        let (mut task_no_logo, _) = open_sim(no_logo, G502_HERO, false);
        assert_eq!(task_no_logo.live_logo_rgb().unwrap(), None);
    }
}
