//! Logitech HID++ 2.0 protocol (mice such as the G502 HERO, with a cable or through a receiver).
//!
//! References: libratbag (MIT) and data read from the real device.

pub mod buttons;
pub mod controls;
pub mod direct;
pub mod gkeys;
pub mod host;
pub mod keyboard_state;
pub mod light_memory;
pub mod lighting;
pub mod macros;
pub mod models;
pub mod profile;
pub mod receiver;

use std::collections::HashMap;
use std::time::{Duration, Instant};

use hidapi::HidDevice;
use serde::Serialize;

use crate::error::{Error, HidppErrorCode, Result};
use profile::LedEffect;
use receiver::Presence;

const REPORT_SHORT: u8 = 0x10;
const REPORT_LONG: u8 = 0x11;
const SHORT_LEN: usize = 7;
const LONG_LEN: usize = 20;
const SOFTWARE_ID: u8 = 0x0B;
const TIMEOUT: Duration = Duration::from_millis(1000);
/// How long a change sent to a mouse over Bluetooth Low Energy may take to be answered: Solaar waits 4 seconds for any
/// request to a device (`DEFAULT_TIMEOUT` in its `base.py`), the kernel's HID++ driver 5. Reads keep [`TIMEOUT`], so
/// that a mouse that fell asleep is noticed as quickly as before; a memory write that is answered late is not taken for
/// a mouse that went away, which would stop a save halfway (docs/protocols/logitech-onboard-profiles.md).
const BLUETOOTH_CHANGE_TIMEOUT: Duration = Duration::from_secs(4);
/// HID++ 1.0 error message, which a receiver sends for a mouse it cannot reach.
const HIDPP10_ERROR: u8 = 0x8F;

pub mod feature {
    pub const ROOT: u16 = 0x0000;
    pub const FEATURE_SET: u16 = 0x0001;
    pub const DEVICE_INFO: u16 = 0x0003;
    pub const DEVICE_NAME: u16 = 0x0005;
    pub const BATTERY_STATUS: u16 = 0x1000;
    /// Easy-Switch: the computers a keyboard or mouse can connect to.
    pub const CHANGE_HOST: u16 = 0x1814;
    /// The backlight of a keyboard (the second version of the feature; 0x1981 is the first).
    pub const BACKLIGHT2: u16 = 0x1982;
    /// LED software control: the lights without colour (DPI and profile indicators, a logo that breathes).
    pub const LED_SW_CONTROL: u16 = 0x1300;
    pub const BATTERY_VOLTAGE: u16 = 0x1001;
    pub const UNIFIED_BATTERY: u16 = 0x1004;
    /// Keyboard international layouts: a keyboard's layout code.
    pub const KEYBOARD_LAYOUT: u16 = 0x4540;
    pub const ADJUSTABLE_DPI: u16 = 0x2201;
    pub const EXTENDED_DPI: u16 = 0x2202;
    pub const REPORT_RATE: u16 = 0x8060;
    pub const EXTENDED_REPORT_RATE: u16 = 0x8061;
    pub const COLOR_LED_EFFECTS: u16 = 0x8070;
    pub const ONBOARD_PROFILES: u16 = 0x8100;
    pub const BRIGHTNESS_CONTROL: u16 = 0x8040;
    pub const RGB_EFFECTS: u16 = 0x8071;
    pub const PER_KEY_LIGHTING_V2: u16 = 0x8081;
    pub const PROFILE_MANAGEMENT: u16 = 0x8101;
    pub const CONTROL_LIST: u16 = 0x1B10;
    pub const FULL_KEY_CUSTOMIZATION: u16 = 0x1B05;
    pub const DISABLE_CONTROLS: u16 = 0x4523;
    pub const LOGI_MODIFIERS: u16 = 0x8051;
    /// The G keys of a keyboard (G1 to G5 on the G915): what they send, and whether PeriHub gets them.
    pub const GKEY: u16 = 0x8010;
    /// The M keys (M1 to M3) and their lights.
    pub const MKEYS: u16 = 0x8020;
    /// The MR key (macro recording) and its light.
    pub const MR: u16 = 0x8030;
    /// Special keys and mouse buttons, version 4 and up: the controls and their remapping.
    pub const REPROG_CONTROLS_V4: u16 = 0x1B04;
    /// The ratchet of the scroll wheel (SmartShift).
    pub const SMART_SHIFT: u16 = 0x2110;
    /// SmartShift, newer version: the same settings, read with function 1 and set with function 2.
    pub const SMART_SHIFT_ENHANCED: u16 = 0x2111;
    pub const HIRES_WHEEL: u16 = 0x2121;
    pub const THUMBWHEEL: u16 = 0x2150;
}

/// Opens the device's HID connection again (see [`HidppDevice::reopen_with`]).
pub type Reopen = Box<dyn FnMut() -> Result<Box<dyn Transport>> + Send>;

/// A HID connection, as [`HidppDevice`] uses it. Tests replace the device with a simulated one.
pub trait Transport: Send {
    fn write(&self, data: &[u8]) -> Result<()>;
    /// Reads one report into `buf`, waiting up to `millis`. Returns 0 if none arrived.
    fn read_timeout(&self, buf: &mut [u8], millis: i32) -> Result<usize>;
}

impl Transport for HidDevice {
    fn write(&self, data: &[u8]) -> Result<()> {
        HidDevice::write(self, data)?;
        Ok(())
    }

    fn read_timeout(&self, buf: &mut [u8], millis: i32) -> Result<usize> {
        Ok(HidDevice::read_timeout(self, buf, millis)?)
    }
}

/// The only HID++ features the app may use. The others (DFU, Logitech internal
/// features 0x18xx, 0x00c2…) must never be touched.
const ALLOWED_FEATURES: &[u16] = &[
    feature::ROOT,
    feature::FEATURE_SET,
    feature::DEVICE_INFO,
    feature::DEVICE_NAME,
    feature::BATTERY_STATUS,
    feature::CHANGE_HOST,
    feature::BACKLIGHT2,
    feature::LED_SW_CONTROL,
    feature::BATTERY_VOLTAGE,
    feature::UNIFIED_BATTERY,
    feature::KEYBOARD_LAYOUT,
    feature::ADJUSTABLE_DPI,
    feature::EXTENDED_DPI,
    feature::REPORT_RATE,
    feature::EXTENDED_REPORT_RATE,
    feature::COLOR_LED_EFFECTS,
    feature::ONBOARD_PROFILES,
    feature::BRIGHTNESS_CONTROL,
    feature::RGB_EFFECTS,
    feature::PER_KEY_LIGHTING_V2,
    feature::PROFILE_MANAGEMENT,
    feature::CONTROL_LIST,
    feature::FULL_KEY_CUSTOMIZATION,
    feature::DISABLE_CONTROLS,
    feature::LOGI_MODIFIERS,
    feature::GKEY,
    feature::MKEYS,
    feature::MR,
    feature::REPROG_CONTROLS_V4,
    feature::SMART_SHIFT,
    feature::SMART_SHIFT_ENHANCED,
    feature::HIRES_WHEEL,
    feature::THUMBWHEEL,
];

/// The only (feature, function) pairs allowed on a read-only device: they read state and
/// change nothing, not even in RAM.
const READ_ONLY_CALLS: &[(u16, u8)] = &[
    (feature::FEATURE_SET, 0),
    (feature::FEATURE_SET, 1),
    (feature::DEVICE_INFO, 0),
    (feature::DEVICE_INFO, 1),
    (feature::DEVICE_NAME, 0),
    (feature::DEVICE_NAME, 1),
    (feature::DEVICE_NAME, 2),
    (feature::BATTERY_STATUS, 0),
    // Easy-Switch: how many computers and which one is current. Not function 1, which switches to another one.
    (feature::CHANGE_HOST, 0),
    // The backlight: its state (0) and its number of levels (2). Not function 1, which sets it.
    (feature::BACKLIGHT2, 0),
    (feature::BACKLIGHT2, 2),
    // The lights without colour: how many (0), what each one is and can show (1), what it shows now (4). Not 2 (who
    // drives them: no source says which answer is which) nor the functions that set or save (3, 5).
    (feature::LED_SW_CONTROL, 0),
    (feature::LED_SW_CONTROL, 1),
    (feature::LED_SW_CONTROL, 4),
    (feature::BATTERY_VOLTAGE, 0),
    (feature::UNIFIED_BATTERY, 1),
    (feature::KEYBOARD_LAYOUT, 0),
    (feature::ADJUSTABLE_DPI, 1),
    (feature::ADJUSTABLE_DPI, 2),
    (feature::EXTENDED_DPI, 0),
    (feature::EXTENDED_DPI, 1),
    (feature::EXTENDED_DPI, 2),
    (feature::EXTENDED_DPI, 5),
    (feature::REPORT_RATE, 0),
    (feature::REPORT_RATE, 1),
    (feature::EXTENDED_REPORT_RATE, 0),
    (feature::EXTENDED_REPORT_RATE, 2),
    (feature::COLOR_LED_EFFECTS, 0),
    (feature::COLOR_LED_EFFECTS, 1),
    (feature::COLOR_LED_EFFECTS, 2),
    (feature::ONBOARD_PROFILES, 0),
    (feature::ONBOARD_PROFILES, 2),
    (feature::ONBOARD_PROFILES, 4),
    (feature::ONBOARD_PROFILES, 5),
    (feature::ONBOARD_PROFILES, 0x0B),
    (feature::BRIGHTNESS_CONTROL, 0),
    (feature::BRIGHTNESS_CONTROL, 1),
    (feature::BRIGHTNESS_CONTROL, 3),
    (feature::RGB_EFFECTS, 0),
    (feature::PER_KEY_LIGHTING_V2, 0),
    // The newer keyboards' features no public document describes: only function 0, which other
    // projects asked on a G515 without effect (docs/protocols/logitech-keyboard-lighting.md).
    (feature::PROFILE_MANAGEMENT, 0),
    // Profile files: function 8 loads one into the keyboard's read buffer, function 12 reads 16 bytes
    // of it. Only asked on request, with no other Logitech program running (it shares the buffer).
    (feature::PROFILE_MANAGEMENT, 8),
    (feature::PROFILE_MANAGEMENT, 0x0C),
    (feature::FULL_KEY_CUSTOMIZATION, 0),
    // Not 0x4523 function 0: G HUB writes the game mode's disabled keys with it (issue #30 capture),
    // so asking it with zeros may turn them all back on.
    (feature::LOGI_MODIFIERS, 0),
    // The list of the keyboard's controls: its size, then one entry at a time.
    (feature::CONTROL_LIST, 0),
    (feature::CONTROL_LIST, 1),
    // How many M keys a keyboard has (Solaar reads it so). Not function 1, which lights them, nor 0x8010 and
    // 0x8030, whose function 0 no public source names a read (0x8030 function 0 lights the MR key).
    (feature::MKEYS, 0),
    // The wheels, buttons and Easy-Switch of the MX mice (docs/protocols/logitech-mouse-controls.md): SmartShift
    // (0), the high-resolution wheel's capabilities, mode and ratchet switch (0, 1, 3), the thumb wheel's status (1),
    // the controls' count, information and reporting (0, 1, 2).
    (feature::SMART_SHIFT, 0),
    (feature::SMART_SHIFT_ENHANCED, 1),
    (feature::HIRES_WHEEL, 0),
    (feature::HIRES_WHEEL, 1),
    (feature::HIRES_WHEEL, 3),
    (feature::THUMBWHEEL, 1),
    (feature::REPROG_CONTROLS_V4, 0),
    (feature::REPROG_CONTROLS_V4, 1),
    (feature::REPROG_CONTROLS_V4, 2),
];

/// The reporting flags PeriHub may send with 0x1B04 function 3: none (a remapping only), give back (0x02) or divert
/// (0x03) a control's presses, and the same with its movement (raw XY, 0x22 and 0x33). Never a persistent divert.
pub const REPORTING_FLAGS_SENT: [u8; 5] = [0x00, 0x02, 0x03, 0x22, 0x33];

/// Calls never sent, whatever PeriHub may send to the device: switching it to another computer (0x1814
/// function 1, the device would leave this one); 0x1B04 function 3 with reporting flags other than
/// [`REPORTING_FLAGS_SENT`] or anything after the remapping (persistent divert, forced raw XY, analytics), and a
/// divert of the left button (see docs/protocols/logitech-mouse-controls.md).
fn is_never_sent(feature: u16, function: u8, params: &[u8]) -> bool {
    let reporting = || {
        let flags = params.get(2).copied().unwrap_or(0);
        let Some(&[hi, lo]) = params.get(..2) else { return true };
        let cid = u16::from_be_bytes([hi, lo]);
        !REPORTING_FLAGS_SENT.contains(&flags)
            || params.iter().skip(5).any(|&b| b != 0)
            || cid == controls::LEFT_BUTTON
            || (flags != 0 && !controls::software_button(cid))
            || (flags & 0x20 != 0 && !controls::gesture_button(cid))
    };
    (feature == feature::CHANGE_HOST && function != 0)
        || (feature == feature::REPROG_CONTROLS_V4 && function == 3 && reporting())
}

/// Functions that read or change, by their first parameter: 0 reads ("get"), anything else changes
/// (see docs/protocols/logitech-keyboard-lighting.md). A read-only device gets them only with 0.
const READ_ONLY_GETS: &[(u16, u8)] = &[
    // Startup and shutdown effects (the change is written to the device's memory).
    (feature::RGB_EFFECTS, 3),
    // Who drives the lights: the device or a program.
    (feature::RGB_EFFECTS, 5),
    // Idle and sleep timers of the lights (the change is likely kept in the device's memory).
    (feature::RGB_EFFECTS, 7),
    // Who drives the keyboard: itself, with its saved profiles, or a program (host mode).
    (feature::PROFILE_MANAGEMENT, 6),
];

/// What a program sends while it drives a keyboard's lights in host mode, as Logitech G HUB does
/// with its on-board memory mode off, and while it gets a keyboard's G keys
/// (docs/protocols/logitech-keyboard-lighting.md): everything stays in the keyboard's RAM. Nothing else that changes is sent, not even with [`Access::Host`]:
/// no timers or startup effects (written to the keyboard's memory), no profile files, no power-off.
fn is_host_call(feature: u16, function: u8, params: &[u8]) -> bool {
    let first = params.first().copied().unwrap_or(0);
    match (feature, function) {
        (feature::BRIGHTNESS_CONTROL, 2) => true,
        // Host mode on (05) and back to the keyboard's own profiles (03).
        (feature::PROFILE_MANAGEMENT, 6) => matches!(first, 0x05 | 0x03),
        // The same on a keyboard with onboard profiles instead (the G915): host mode (2) and back to the
        // onboard profiles (1), as Solaar and g810-led send them (docs/protocols/logitech-keyboard-lighting.md).
        (feature::ONBOARD_PROFILES, 1) => matches!(first, 0x01 | 0x02),
        // The G and M keys tell PeriHub when they are pressed (1), or do what they did before (0).
        (feature::GKEY, 2) => matches!(first, 0x00 | 0x01),
        // The lights of the M keys (a bit each) and of the MR key (on or off).
        (feature::MKEYS, 1) => true,
        (feature::MR, 0) => matches!(first, 0x00 | 0x01),
        // Take the lights with the keyboard telling when it is idle (01 03 06), give them back (01 00 00).
        (feature::RGB_EFFECTS, 5) => params.starts_with(&[1, 3, 6]) || params.starts_with(&[1, 0, 0]),
        // An effect, kept in RAM only: the last byte is the persistence, 1 = RAM.
        (feature::RGB_EFFECTS, 1) => params.len() == 13 && params[12] == 0x01,
        // Lights off when idle (01 03 00), on again (01 01 00).
        (feature::RGB_EFFECTS, 8) => params.starts_with(&[1, 3, 0]) || params.starts_with(&[1, 1, 0]),
        (feature::PER_KEY_LIGHTING_V2, 1 | 5 | 6) => true,
        // End of a frame, in RAM (persistence 0).
        (feature::PER_KEY_LIGHTING_V2, 7) => first == 0,
        _ => false,
    }
}

/// What a keyboard keeps in its own memory of its lighting, and PeriHub sets only when the user saves it
/// (docs/protocols/logitech-keyboard-lighting.md): a startup (0x0001) or shutdown (0x0040) effect, on (1) or off (2) with
/// its two colours, by 0x8071 function 3; and the times without use before the lights dim and turn off, by
/// function 7 with the flags the specification leaves empty. Nothing else is kept in memory by this.
fn is_keep_call(feature: u16, function: u8, params: &[u8]) -> bool {
    match (feature, function) {
        (feature::RGB_EFFECTS, 3) => {
            params.len() == 10
                && params[0] == 1
                && matches!(params[1..3], [0, 0x01] | [0, 0x40])
                && matches!(params[3], 1 | 2)
        }
        (feature::RGB_EFFECTS, 7) => params.len() == 7 && params[0] == 1 && params[1..3] == [0, 0],
        _ => false,
    }
}

pub(crate) fn is_read_call(feature: u16, function: u8, params: &[u8]) -> bool {
    READ_ONLY_CALLS.contains(&(feature, function))
        || (READ_ONLY_GETS.contains(&(feature, function)) && params.first().copied().unwrap_or(0) == 0)
}

/// Whether a call of a feature only reads ([`READ_ONLY_CALLS`], or a get of [`READ_ONLY_GETS`]
/// with its parameters): for the replay tests.
pub(crate) fn is_read_request(feature: u16, function: u8, params: &[u8]) -> bool {
    is_read_call(feature, function, params)
}

/// Mouse memory sectors reserved for the factory profiles (read-only).
pub const ROM_SECTOR_BASE: u16 = 0x0100;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DpiCapabilities {
    pub min: u16,
    pub max: u16,
    pub step: u16,
    /// Allowed values, if the sensor exposes a list instead of a range.
    pub list: Vec<u16>,
}

/// What the extended DPI feature (0x2202) reports about a sensor: a DPI range for each axis, and
/// whether the lift-off distance is adjustable too.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ExtendedDpi {
    pub x: DpiCapabilities,
    /// Only when the sensor has a separate Y axis.
    pub y: Option<DpiCapabilities>,
    pub has_lod: bool,
}

/// The DPI a 0x2202 sensor uses now, and its default.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ExtendedDpiNow {
    pub x: u16,
    pub default_x: u16,
    pub y: Option<u16>,
    pub default_y: Option<u16>,
    /// Lift-off distance: 1 low, 2 medium, 3 high (as the sensors of libratbag's tested mouse answer).
    pub lod: Option<u8>,
}

/// Polling rates of the extended report rate feature (0x8061), by bit or index: 125 Hz up to 8000 Hz.
pub const EXTENDED_RATES_HZ: [u16; 7] = [125, 250, 500, 1000, 2000, 4000, 8000];

/// The polling rate of a 0x8061 index, as it is also stored in format 7 profiles.
pub fn extended_rate_hz(index: u8) -> Option<u16> {
    EXTENDED_RATES_HZ.get(index as usize).copied()
}

/// How many DPI list pages are read before giving up on a list that never ends.
const MAX_DPI_PAGES: u8 = 16;
/// Longest DPI list kept as a list.
const MAX_DPI_VALUES: usize = 1024;

/// Reads a 0x2202 DPI list: 16-bit values, a value of 0 ends it, and a value whose top three bits
/// are set (`0xE000 | step`) is followed by an end value and fills in the DPI values after the
/// previous one, `step` apart, up to that end. `None` while the list has not ended in `data`.
fn parse_extended_dpi_list(data: &[u8]) -> Option<Result<DpiCapabilities>> {
    let mut values: Vec<u16> = Vec::new();
    let mut words = data.as_chunks::<2>().0.iter().map(|w| u16::from_be_bytes(*w));
    while let Some(word) = words.next() {
        if word == 0 {
            return Some(capabilities_from_values(values));
        }
        if word >> 13 == 0b111 {
            let step = word & 0x1FFF;
            let end = words.next()?;
            let Some(&last) = values.last() else {
                return Some(Err(Error::Protocol("DPI list starts with a step".into())));
            };
            if step == 0 || end < last {
                return Some(Err(Error::Protocol("DPI list with a wrong step".into())));
            }
            let count = (end - last) / step;
            if values.len() + count as usize > MAX_DPI_VALUES {
                return Some(Err(Error::Protocol("DPI list is too long".into())));
            }
            values.extend((1..=count).map(|i| last + i * step));
        } else {
            values.push(word);
        }
        if values.len() > MAX_DPI_VALUES {
            return Some(Err(Error::Protocol("DPI list is too long".into())));
        }
    }
    None
}

/// A range (smallest, largest, step) when the values are evenly spaced, else the list itself.
fn capabilities_from_values(values: Vec<u16>) -> Result<DpiCapabilities> {
    let (Some(&min), Some(&max)) = (values.iter().min(), values.iter().max()) else {
        return Err(Error::Protocol("empty DPI list".into()));
    };
    let step = if values.len() > 2 { values[1].wrapping_sub(values[0]) } else { 0 };
    let even = step > 0 && values.windows(2).all(|w| w[1].wrapping_sub(w[0]) == step);
    if even {
        Ok(DpiCapabilities { min, max, step, list: Vec::new() })
    } else {
        Ok(DpiCapabilities { min, max, step: 0, list: values })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LedZone {
    /// The zone's number in the feature that reported it.
    pub index: u8,
    /// 1 = primary, 2 = logo (per the HID++ 0x8070 specification; 0x8071 uses the same numbers).
    pub location: u16,
    pub effects: Vec<u16>,
    /// The feature that reported the zone: [`feature::COLOR_LED_EFFECTS`] (0x8070), whose zones PeriHub can
    /// preview in RAM, or [`feature::RGB_EFFECTS`] (0x8071), which PeriHub only reads.
    pub feature: u16,
    /// The LED slot of the onboard profile that holds the zone's effect, if PeriHub knows it: for 0x8070 the mouse
    /// sets it from the light the zone is (see [`profile_led_slot`]); for 0x8071 it stays `None` and the zone is
    /// only shown (docs/protocols/logitech-onboard-profiles.md).
    pub slot: Option<u8>,
}

/// The wired G502 HERO (and G502 SE HERO), whose profile keeps its two lights the other way round from its 0x8070
/// zones.
const G502_HERO: u16 = 0xC08B;

/// The profile LED slot of 0x8070 zone `index` at `location`.
///
/// On the wired G502 HERO the first slot is the G logo (location 2) and the second the DPI indicator (location 1).
/// Checked on a real one (046d:c08b) on 2026-11-21: a profile saved red in the first slot and green in the second
/// lit the G logo red and the DPI indicator green, while a preview of zone 0 (location 1) lit the DPI indicator. It
/// agrees with logirgb's test on a G502 SE HERO and with libhidpp, which calls the first block the logo effect.
/// Before 0.9.8 PeriHub put zone *n* in slot *n* there too, which swapped the two lights.
///
/// Elsewhere zone *n* stays in slot *n*, as PeriHub has always saved it: right on the G502 HERO Wireless, whose zone
/// 0 is its logo (issue #28), and not checked on other mice, where the sources disagree
/// (docs/protocols/logitech-onboard-profiles.md).
pub fn profile_led_slot(product_id: u16, index: u8, location: u16) -> Option<u8> {
    let slot = match (product_id, location) {
        (G502_HERO, 2) => 0,
        (G502_HERO, 1) => 1,
        (G502_HERO, _) => return None,
        _ => index,
    };
    ((slot as usize) < profile::LED_SLOTS).then_some(slot)
}

/// A light without colour that a mouse reports through 0x1300, read only: a group of LEDs of one kind, such as the
/// three DPI indicators or the logo of a G502 Proteus Core. The layout of the answers is in
/// docs/protocols/logitech-onboard-profiles.md.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SwLed {
    pub index: u8,
    /// What the light is, as libratbag names the numbers: 1 battery, 2 DPI, 3 profile, 4 logo, 5 cosmetic.
    pub kind: u8,
    /// How many LEDs the group has.
    pub count: u8,
    /// The modes it can show, a mask with the bits of [`SwLed::mode`]: 0x01 off, 0x02 on, 0x04 blink, 0x08 travel,
    /// 0x10 ramp up, 0x20 ramp down, 0x40 heartbeat, 0x80 breathing.
    pub modes: u16,
    /// The mode it showed when PeriHub asked (one of the bits above), `None` if the mouse refused to say.
    pub mode: Option<u8>,
}

/// At most this many 0x1300 lights are read: the device says how many it has.
const MAX_SW_LEDS: u8 = 16;
/// At most this many 0x8071 zones and effects per zone are read: the device says how many it has.
const MAX_RGB_ZONES: u8 = 16;
const MAX_RGB_EFFECTS: u8 = 32;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OnboardInfo {
    pub memory_model: u8,
    pub profile_format: u8,
    pub macro_format: u8,
    pub profile_count: u8,
    pub rom_profile_count: u8,
    pub button_count: u8,
    pub sector_count: u8,
    pub sector_size: u16,
    pub has_gshift: bool,
    pub has_dpi_shift: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct FirmwareEntity {
    pub kind: u8,
    pub name: String,
    pub version: String,
}

impl FirmwareEntity {
    /// "RBM 22.01.0006" for the test report. An entity with a version and no name (the G305 X's
    /// type 5 entry, issue #296) is shown by its type instead of with a blank where the name goes.
    pub fn label(&self) -> String {
        if self.name.is_empty() {
            format!("type {} {}", self.kind, self.version)
        } else {
            format!("{} {}", self.name, self.version)
        }
    }
}

/// One entry of a device's feature table (0x0001 function 1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct FeatureEntry {
    pub id: u16,
    /// Flags: 0x80 obsolete, 0x40 hidden, 0x20 engineering.
    pub kind: u8,
    pub version: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BatteryState {
    Discharging,
    Charging,
    Full,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Battery {
    pub percent: u8,
    /// Worked out from the voltage or from a coarse level: the mouse reports no percentage.
    pub estimated: bool,
    pub state: BatteryState,
}

/// A battery feature's id, its reply as it came, and what PeriHub reads in it.
pub type BatteryReading = (u16, [u8; 16], Option<Battery>);

impl Battery {
    /// For [`crate::battery::report`]: percent, charging, full.
    pub fn reading(&self) -> (u8, bool, bool) {
        (self.percent, self.state == BatteryState::Charging, self.state == BatteryState::Full)
    }
}

/// Charge of a single-cell lithium battery by voltage (mV), on its usual discharge curve.
const VOLTAGE_CURVE: &[(u16, u8)] = &[
    (4150, 100),
    (4050, 90),
    (3970, 80),
    (3910, 70),
    (3860, 60),
    (3820, 50),
    (3790, 40),
    (3760, 30),
    (3730, 20),
    (3690, 10),
    (3600, 5),
    (3500, 0),
];

/// One entry of the 0x0003 firmware list. The G502 X lists ten empty entries (no name,
/// version 00.00.0000) after its real ones: those are left out.
pub(crate) fn firmware_entity(r: &[u8]) -> Option<FirmwareEntity> {
    let name = String::from_utf8_lossy(&r[1..4]).trim_matches(|c: char| c == '\0' || c.is_whitespace()).to_string();
    if name.is_empty() && r[4..8].iter().all(|&b| b == 0) {
        return None;
    }
    Some(FirmwareEntity { kind: r[0], name, version: format!("{:02x}.{:02x}.{:02x}{:02x}", r[4], r[5], r[6], r[7]) })
}

/// How many firmware entities of 0x0003 are asked for at most.
const MAX_FIRMWARE_ENTITIES: u8 = 4;

/// The firmware of a device that lists 0x0003 ("KBD 01.02.0015"), for the drivers that talk HID++ 2.0 on their own
/// connection. `entity` sends function 1 for the entity it is given and returns the parameters of the answer. The
/// entities are asked one by one until the device answers with an error, and not by the count of function 0: that
/// answer comes with the unit id, which stays out of the test report.
pub(crate) fn firmware_from_entities(mut entity: impl FnMut(u8) -> Result<Vec<u8>>) -> Result<Vec<String>> {
    let mut out = Vec::new();
    for n in 0..MAX_FIRMWARE_ENTITIES {
        match entity(n) {
            Ok(r) if r.len() >= 8 => {
                if let Some(e) = firmware_entity(&r) {
                    out.push(e.label());
                }
            }
            Ok(_) => break,
            Err(Error::Hidpp(_)) => break,
            Err(e) => return Err(e),
        }
    }
    Ok(out)
}

fn percent_from_voltage(millivolts: u16) -> u8 {
    let (top, bottom) = (VOLTAGE_CURVE[0], VOLTAGE_CURVE[VOLTAGE_CURVE.len() - 1]);
    if millivolts >= top.0 {
        return top.1;
    }
    if millivolts <= bottom.0 {
        return bottom.1;
    }
    let (high, low) = VOLTAGE_CURVE
        .windows(2)
        .map(|pair| (pair[0], pair[1]))
        .find(|(_, low)| millivolts > low.0)
        .expect("between the ends of the curve");
    let span = (high.0 - low.0) as u32;
    (low.1 as u32 + (millivolts - low.0) as u32 * (high.1 - low.1) as u32 / span) as u8
}

/// 0x1004 function 1: charge in percent (0 if the mouse only knows a coarse level), the level
/// (bits: 8 full, 4 good, 2 low, 1 critical) and the charging state.
fn parse_unified_battery(r: &[u8; 16]) -> Option<Battery> {
    let state = match r[2] {
        1 | 2 => BatteryState::Charging,
        3 => BatteryState::Full,
        _ => BatteryState::Discharging,
    };
    if r[0] > 0 {
        return Some(Battery { percent: r[0].min(100), estimated: false, state });
    }
    let percent = match r[1] {
        level if level & 8 != 0 => 100,
        level if level & 4 != 0 => 60,
        level if level & 2 != 0 => 20,
        level if level & 1 != 0 => 5,
        _ => return None,
    };
    Some(Battery { percent, estimated: true, state })
}

/// 0x1000 function 0: charge in percent (0 if unknown), the next level, then the state:
/// 0 discharging, 1 charging, 2 almost full, 3 full, 4 charging slowly, 5–6 errors.
fn parse_battery_status(r: &[u8; 16]) -> Option<Battery> {
    let state = match r[2] {
        1 | 2 | 4 => BatteryState::Charging,
        3 => BatteryState::Full,
        _ => BatteryState::Discharging,
    };
    match (r[0], state) {
        (0, BatteryState::Full) => Some(Battery { percent: 100, estimated: true, state }),
        (0, _) => None,
        (percent, _) => Some(Battery { percent: percent.min(100), estimated: false, state }),
    }
}

/// 0x1001 function 0: voltage in mV, then flags: bit 7 on external power, and then bit 0 charged.
fn parse_battery_voltage(r: &[u8; 16]) -> Option<Battery> {
    let millivolts = u16::from_be_bytes([r[0], r[1]]);
    if millivolts == 0 {
        return None;
    }
    let state = match r[2] {
        flags if flags & 0x80 == 0 => BatteryState::Discharging,
        flags if flags & 0x01 != 0 => BatteryState::Full,
        _ => BatteryState::Charging,
    };
    Some(Battery { percent: percent_from_voltage(millivolts), estimated: true, state })
}

/// 0x0003 function 0: entity count, unit id (4 bytes), transports (2 bytes), then up to three
/// product ids (6 bytes), one for each transport bit set, from bit 0 up.
fn wireless_id_from_device_info(r: &[u8; 16]) -> Option<u16> {
    const RECEIVER_BIT: u8 = 2;
    let transports = r[6];
    if transports & (1 << RECEIVER_BIT) == 0 {
        return None;
    }
    let position = (transports & ((1 << RECEIVER_BIT) - 1)).count_ones() as usize;
    let at = 7 + 2 * position;
    Some(u16::from_be_bytes([r[at], r[at + 1]]))
}

/// `error`, or [`Error::InUse`] if it says that the device does not answer and `other_program` is set (see
/// [`HidppDevice::other_program_flag`]).
pub fn in_use_or(error: Error, other_program: &std::sync::atomic::AtomicBool) -> Error {
    match error {
        Error::Unreachable if other_program.load(std::sync::atomic::Ordering::SeqCst) => Error::InUse,
        error => error,
    }
}

/// An answer, or an error, to a request sent with a software id other than PeriHub's: the low half of the
/// function byte (of the byte after the error's feature index for an error). Events have software id 0.
fn is_other_programs_answer(report: &[u8]) -> bool {
    let at = if report[2] == 0xFF || report[2] == HIDPP10_ERROR { 4 } else { 3 };
    let software_id = report[at] & 0x0F;
    software_id != 0 && software_id != SOFTWARE_ID
}

/// HID++ 1.0 errors a receiver sends for one of its slots: 0x04 connection failed and
/// 0x09 resource error for a mouse that is off or asleep, 0x08 unknown device for an empty slot.
fn unreachable_code(code: u8) -> bool {
    matches!(code, 0x04 | 0x08 | 0x09)
}

/// What PeriHub may send to a device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    /// Only [`READ_ONLY_CALLS`]: nothing changes, not even in RAM.
    ReadOnly,
    /// Also changes that stay in the device's RAM (active profile, DPI level, previews), but
    /// nothing written to its onboard memory.
    Ram,
    /// Everything in [`ALLOWED_FEATURES`], onboard memory writes included.
    Full,
    /// The reads, and what drives a keyboard's lights in host mode (see [`is_host_call`]).
    Host,
    /// Host mode's calls, and the lighting settings a keyboard keeps in its own memory: the startup and shutdown
    /// effects and the light timers (see [`is_keep_call`]). Only for the time a save of those takes.
    HostKeep,
}

/// Onboard memory writes (0x8100 functions 6, 7 and 8), and the changes of the 0x8071 startup
/// and shutdown effects and light timers: the calls that outlast a power cycle.
fn is_memory_write(feature: u16, function: u8, params: &[u8]) -> bool {
    (feature == feature::ONBOARD_PROFILES && matches!(function, 6..=8))
        || (feature == feature::RGB_EFFECTS && matches!(function, 3 | 7) && params.first().copied().unwrap_or(0) != 0)
        // The newer keyboards' profiles and key tables: never with RAM access, only host mode's own calls.
        || (matches!(
            feature,
            feature::PROFILE_MANAGEMENT
                | feature::FULL_KEY_CUSTOMIZATION
                | feature::DISABLE_CONTROLS
                | feature::LOGI_MODIFIERS
                | feature::CONTROL_LIST
        ) && !is_read_call(feature, function, params))
}

/// "ok, answer 01 02, 35 ms": a change that went through, as the write log keeps it over Bluetooth. The answer
/// leaves out its trailing zeros (most changes answer with none).
fn answered(reply: &[u8; 16], took: Duration) -> String {
    let len = reply.iter().rposition(|&b| b != 0).map_or(0, |i| i + 1);
    let answer = if len == 0 { "empty".to_string() } else { crate::peripheral::hex(&reply[..len]) };
    format!("ok, answer {answer}, {} ms", took.as_millis())
}

/// A report the device sent on its own (software id 0), such as a lighting feature telling that
/// the keyboard is idle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Event {
    pub feature: u16,
    /// The event number (the high 4 bits of byte 3).
    pub event: u8,
    pub data: [u8; 16],
}

/// At most this many events wait to be read: older ones are dropped.
const MAX_EVENTS: usize = 64;

/// Wireless device status: the device sends its event (01 01 01 and the like) when it connects to its receiver again,
/// after it was switched on or restarted; Solaar reads status 1 as a reconnection. PeriHub never sends to this
/// feature: it only writes its events in the log (issue #124).
const WIRELESS_DEVICE_STATUS: u16 = 0x1D4B;
/// The notification a receiver sends about the radio link of the device in one of its slots (HID++ 1.0 "device
/// connection"): bit 0x40 of its first data byte is set while the link is not established.
const RECEIVER_LINK_NOTIFICATION: u8 = 0x41;

/// How a device is reached.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Link {
    /// Its own USB cable, device index 0xFF.
    Cable,
    /// A LIGHTSPEED, Bolt or Unifying receiver, in the receiver's slot.
    Receiver,
    /// Bluetooth Low Energy: the device's own HID++ collection, device index 0xFF.
    Bluetooth,
}

pub struct HidppDevice {
    /// Events that came while PeriHub waited for a reply, by feature index.
    events: std::collections::VecDeque<(u8, u8, [u8; 16])>,
    dev: Box<dyn Transport>,
    device_index: u8,
    access: Access,
    /// Feature indexes, 0 for a feature the device does not have.
    features: HashMap<u16, u8>,
    link: Link,
    /// The receiver's short HID++ collection, when it has its own path (Windows).
    short: Option<Box<dyn Transport>>,
    /// The device's name in the write log.
    label: String,
    /// Every request and answer, for the transcript of a test report (`crate::replay`).
    tape: crate::replay::Recording,
    /// Opens the connection again after a write the system left pending (see [`Error::is_write_stall`]).
    reopen: Option<Reopen>,
    /// Requests sent that may have changed something (see [`Self::changes`]).
    changes: u64,
    /// Taken for each request until its answer (or its time limit): shared by everything PeriHub opens on the
    /// same receiver, so that only one request at a time is on its way to the devices behind it (issue #124).
    bus: receiver::Bus,
    /// Until when every request gets a line in the log, with how long its answer took (see
    /// [`Self::trace_requests_for`]).
    trace_until: Option<Instant>,
    /// When the device last answered a request (an error it sends back counts: it answered).
    last_answer: Option<Instant>,
    /// Nothing is sent to the device before then (see [`Self::hold_requests_for`]).
    quiet_until: Option<Instant>,
    /// The index of [`WIRELESS_DEVICE_STATUS`], once [`Self::feature_table`] listed it.
    status_index: Option<u8>,
    /// Over Bluetooth: set when something showed that another program has the device (see
    /// [`Self::other_program_flag`]).
    other_program: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

/// Windows refusing a read or a write on a connection: 0x05 access denied, 0x20 sharing violation (hidapi puts the
/// system's error code in its message, as "WriteFile: (0x00000005) Access is denied.", in any language). hidapi opens
/// a device that another program holds for itself without read and write access, as it does for the system's mice
/// and keyboards: the open works, and then every read and write on it is refused with 0x05.
fn refused_by_windows(error: &hidapi::HidError) -> bool {
    let text = error.to_string();
    text.contains("(0x00000005)") || text.contains("(0x00000020)")
}

impl HidppDevice {
    /// `read_only` limits the device to [`READ_ONLY_CALLS`] until [`Self::grant`] says otherwise.
    pub fn new(dev: impl Transport + 'static, device_index: u8, read_only: bool) -> Result<Self> {
        Self::open(Box::new(dev), None, device_index, Link::Cable, read_only, receiver::Bus::default())
    }

    /// A mouse connected over Bluetooth Low Energy. `dev` is its vendor HID++ collection (usage page 0xFF43,
    /// usage 0x0202 on Windows; on Linux the hidraw node that holds it), which only takes long reports. A directly
    /// connected HID++ 2.0 device answers to the index 0xFF there as it does on its cable.
    pub fn over_bluetooth(dev: impl Transport + 'static, read_only: bool) -> Result<Self> {
        Self::open(Box::new(dev), None, models::WIRED_INDEX, Link::Bluetooth, read_only, receiver::Bus::default())
    }

    /// The mouse in `slot` of a LIGHTSPEED receiver. `long` is the receiver's long HID++
    /// collection; `short` its short one, when that has a path of its own (Windows).
    pub fn behind_receiver(
        long: impl Transport + 'static,
        short: Option<Box<dyn Transport>>,
        slot: u8,
        read_only: bool,
    ) -> Result<Self> {
        Self::behind_receiver_on(receiver::Bus::default(), long, short, slot, read_only)
    }

    /// [`Self::behind_receiver`], taking turns on `bus` with everything else PeriHub opened on that receiver
    /// (see [`receiver::bus`]).
    pub fn behind_receiver_on(
        bus: receiver::Bus,
        long: impl Transport + 'static,
        short: Option<Box<dyn Transport>>,
        slot: u8,
        read_only: bool,
    ) -> Result<Self> {
        Self::open(Box::new(long), short, slot, Link::Receiver, read_only, bus)
    }

    fn open(
        dev: Box<dyn Transport>,
        short: Option<Box<dyn Transport>>,
        device_index: u8,
        link: Link,
        read_only: bool,
        bus: receiver::Bus,
    ) -> Result<Self> {
        let access = if read_only { Access::ReadOnly } else { Access::Full };
        let label = match link {
            Link::Receiver => format!("Logitech device in receiver slot {device_index}"),
            Link::Bluetooth => "Logitech device over Bluetooth".to_string(),
            Link::Cable => "Logitech device".to_string(),
        };
        // Recording only writes down what goes through: it sends nothing of its own.
        let tape = crate::replay::Recording::default();
        let dev = tape.transport(dev, crate::replay::MAIN);
        let short = short.map(|s| tape.transport(s, "short"));
        let mut device = Self {
            events: std::collections::VecDeque::new(),
            dev,
            device_index,
            access,
            features: HashMap::new(),
            link,
            short,
            label,
            tape,
            reopen: None,
            changes: 0,
            bus,
            trace_until: None,
            last_answer: None,
            quiet_until: None,
            status_index: None,
            other_program: Default::default(),
        };
        let (major, _) = device.protocol_version().map_err(|e| device.in_use_or(e))?;
        if major < 2 {
            return Err(Error::Protocol(format!("HID++ {major}.x is not supported")));
        }
        Ok(device)
    }

    pub fn is_behind_receiver(&self) -> bool {
        self.link == Link::Receiver
    }

    /// Connected over Bluetooth Low Energy (see [`Self::over_bluetooth`]).
    pub fn is_over_bluetooth(&self) -> bool {
        self.link == Link::Bluetooth
    }

    /// Set once a device over Bluetooth that did not answer PeriHub showed that another program has it: answers
    /// to requests PeriHub did not send came while PeriHub waited for its own, so the device was awake and talking
    /// to someone else, or Windows refused PeriHub's read or write (see [`refused_by_windows`]). Over Bluetooth
    /// nothing else tells such a device from one that is asleep: both are [`Error::Unreachable`] to the calls, and
    /// whoever opens the device says which with [`Self::in_use_or`]. Shared, so that it can still be read once the
    /// device is dropped.
    pub fn other_program_flag(&self) -> std::sync::Arc<std::sync::atomic::AtomicBool> {
        std::sync::Arc::clone(&self.other_program)
    }

    /// `error`, or [`Error::InUse`] if it says that the device does not answer and [`Self::other_program_flag`]
    /// is set.
    pub fn in_use_or(&self, error: Error) -> Error {
        in_use_or(error, &self.other_program)
    }

    /// Every request and answer since the device was opened or since the last call, as a
    /// transcript (`docs/replay.md`): the unit id left out, the receiver slot given.
    pub fn transcript(
        &mut self,
        device: crate::replay::Device,
        family: crate::replay::Family,
    ) -> crate::replay::Transcript {
        let mut events = self.tape.take();
        let known: Vec<(u8, u16)> =
            self.features.iter().filter(|(_, index)| **index != 0).map(|(&feature, &index)| (index, feature)).collect();
        crate::replay::anonymize_hidpp(&mut events, &known);
        let mut transcript =
            crate::replay::Transcript::recorded(device, family, events, &crate::replay::Classifier::Hidpp);
        transcript.slot = self.is_behind_receiver().then_some(self.device_index);
        transcript
    }

    /// Records nothing more: the transcript of a test report holds the first reading.
    pub fn stop_recording(&self) {
        self.tape.stop();
    }

    /// Changes what PeriHub may send. A mouse is opened read-only, and [`crate::mouse::MouseTask`]
    /// grants more once it has read which memory format the mouse uses.
    pub fn grant(&mut self, access: Access) {
        self.access = access;
    }

    /// Names the device in the write log.
    pub fn set_label(&mut self, label: String) {
        self.label = label;
    }

    /// How to open the connection again when a write stays pending (on Windows, see [`Error::is_write_stall`]).
    /// Without it such a write ends the connection, as any other HID error does.
    pub fn reopen_with(&mut self, reopen: Reopen) {
        self.reopen = Some(reopen);
    }

    /// How many requests that are not reads were sent (or tried) since the device was opened: what was read
    /// before a change may be out of date.
    pub fn changes(&self) -> u64 {
        self.changes
    }

    /// For `duration` from now, every request gets a line in the log: the feature, the function and how long its
    /// answer took (or what went wrong). Never the parameters. App profiles turn it on around a switch, so that the
    /// log shows, to the millisecond, what reached a mouse that drops off its receiver (issue #124).
    pub fn trace_requests_for(&mut self, duration: Duration) {
        self.trace_until = Some(Instant::now() + duration);
    }

    pub fn tracing_requests(&self) -> bool {
        self.trace_until.is_some_and(|until| Instant::now() < until)
    }

    /// Sends nothing to the device for `duration` from now: the next request waits until then. After a profile
    /// switch the mouse loads the new profile, and the firmware's own profile button sends nothing to it meanwhile
    /// (issue #124).
    pub fn hold_requests_for(&mut self, duration: Duration) {
        self.quiet_until = Some(Instant::now() + duration);
    }

    /// How long ago the device last answered a request, if it ever did.
    pub fn since_last_answer(&self) -> Option<Duration> {
        self.last_answer.map(|at| at.elapsed())
    }

    /// The feature at `index`, for the log: its number, or the index if PeriHub did not look it up.
    fn feature_at(&self, index: u8) -> String {
        if index == 0 {
            return "0x0000".into();
        }
        self.features
            .iter()
            .find(|(_, i)| **i == index)
            .map_or_else(|| format!("index {index}"), |(feature, _)| format!("{feature:#06x}"))
    }

    /// Sends `packet`. A write the system left pending (Windows) closes the handle, which cancels it, and opens a
    /// new one: the old handle's write slot stays taken otherwise. A read is sent once more on the new handle; a
    /// change is not, since the first one may have reached the device after all. Then the device counts as busy
    /// ([`Error::Timeout`]), not as gone: the connection stays.
    fn send(&mut self, packet: &[u8], read: bool) -> Result<()> {
        let error = match self.dev.write(packet) {
            Err(error) if error.is_write_stall() && self.reopen.is_some() => error,
            other => return other,
        };
        log::warn!("{}: {error}; opening its connection again", self.label);
        self.reopen_connection()?;
        if !read {
            return Err(Error::Timeout);
        }
        match self.dev.write(packet) {
            Err(error) if error.is_write_stall() => {
                log::warn!("{}: {error} again; opening its connection again", self.label);
                self.reopen_connection()?;
                Err(Error::Timeout)
            }
            other => other,
        }
    }

    /// Replaces the connection with a new one, recorded as the old one was. The old handle is closed once the new
    /// one is open (hidapi cancels its pending I/O when it closes it); if no new one opens, the error is the
    /// system's, which ends the connection as an unplugged device does.
    fn reopen_connection(&mut self) -> Result<()> {
        let reopen = self.reopen.as_mut().expect("checked by the caller");
        let fresh = reopen()?;
        self.dev = self.tape.transport(fresh, crate::replay::MAIN);
        // Answers that came for the old handle are not read on the new one; anything already waiting is dropped
        // all the same, so that no late answer is taken for the next one.
        let mut buf = [0u8; 64];
        for _ in 0..64 {
            if self.dev.read_timeout(&mut buf, 0)? == 0 {
                break;
            }
        }
        Ok(())
    }

    /// `read`: the request only reads (see [`is_read_call`]), so it may be sent twice.
    /// The bus is held from the write to the answer, the presence check after a missed answer included: nothing
    /// else PeriHub sends to that receiver goes out in between.
    fn transact(&mut self, index: u8, function: u8, params: &[u8], read: bool) -> Result<[u8; 16]> {
        self.transact_within(index, function, params, read, TIMEOUT)
    }

    fn transact_within(
        &mut self,
        index: u8,
        function: u8,
        params: &[u8],
        read: bool,
        timeout: Duration,
    ) -> Result<[u8; 16]> {
        if let Some(until) = self.quiet_until.take() {
            let wait = until.saturating_duration_since(Instant::now());
            if !wait.is_zero() {
                std::thread::sleep(wait);
            }
        }
        let bus = std::sync::Arc::clone(&self.bus);
        let _turn = receiver::take_turn(&bus);
        let sent = Instant::now();
        let answered_before = self.last_answer;
        let result = self.transact_in_turn(index, function, params, read, timeout);
        if matches!(result, Ok(_) | Err(Error::Hidpp(_))) {
            self.last_answer = Some(Instant::now());
        }
        // A request the device did not answer, while (behind a receiver) the receiver still says it is there, gets a
        // line in the log even when nothing is traced: a mouse that stops answering without leaving its receiver
        // showed nothing before (issue #124).
        if !self.tracing_requests()
            && let Err(error @ Error::Timeout) = &result
        {
            let last = answered_before.map_or_else(
                || "it has not answered yet".to_string(),
                |at| format!("its last answer came {} ms before", at.elapsed().as_millis()),
            );
            log::info!(
                "{}: HID++ {} function {function}: {error} after {} ms; {last}",
                self.label,
                self.feature_at(index),
                sent.elapsed().as_millis()
            );
        }
        if self.tracing_requests() {
            let outcome = match &result {
                Ok(_) => "answered".to_string(),
                Err(error) => format!("{error}"),
            };
            log::info!(
                "{}: HID++ {} function {function}: {outcome} after {} ms",
                self.label,
                self.feature_at(index),
                sent.elapsed().as_millis()
            );
        }
        result
    }

    fn transact_in_turn(
        &mut self,
        index: u8,
        function: u8,
        params: &[u8],
        read: bool,
        timeout: Duration,
    ) -> Result<[u8; 16]> {
        match self.exchange(index, function, params, read, timeout) {
            // A Bluetooth mouse that does not answer, or that the system cannot write to any more, is asleep or
            // out of range, as one behind a receiver that does not answer is: the manager asks again when it
            // is back, instead of giving up on it. (A refusal to open it comes earlier, and is shown.)
            Err(error @ (Error::Timeout | Error::Hid(_))) if self.is_over_bluetooth() => {
                if matches!(&error, Error::Hid(e) if refused_by_windows(e)) {
                    log::info!("{}: {error}: another program has it", self.label);
                    self.other_program.store(true, std::sync::atomic::Ordering::SeqCst);
                }
                Err(Error::Unreachable)
            }
            // On Windows the receiver says that the mouse is asleep on its other collection: ask there.
            Err(Error::Timeout) if self.is_behind_receiver() => {
                let (channel, long) = match self.short.as_deref() {
                    Some(short) => (short, Some(&*self.dev)),
                    None => (&*self.dev, None),
                };
                match receiver::ping(channel, long, self.device_index)? {
                    Presence::Online => Err(Error::Timeout),
                    Presence::Asleep | Presence::Empty => Err(Error::Unreachable),
                }
            }
            other => other,
        }
    }

    /// Whether a report with this device index answers a request sent to `device_index`. A Bluetooth device may
    /// answer to 0x00 when it was asked on 0xFF (Solaar's code has this for "BT device returning 0x00").
    fn is_ours(&self, reply_index: u8) -> bool {
        reply_index == self.device_index
            || (self.is_over_bluetooth() && (self.device_index, reply_index) == (models::WIRED_INDEX, 0x00))
    }

    fn exchange(&mut self, index: u8, function: u8, params: &[u8], read: bool, timeout: Duration) -> Result<[u8; 16]> {
        if params.len() > LONG_LEN - 4 {
            return Err(Error::Invalid("too many HID++ parameters".into()));
        }
        let address = (function << 4) | SOFTWARE_ID;
        let mut packet = [0u8; LONG_LEN];
        packet[0] = REPORT_LONG;
        packet[1] = self.device_index;
        packet[2] = index;
        packet[3] = address;
        packet[4..4 + params.len()].copy_from_slice(params);
        self.send(&packet, read)?;

        let deadline = Instant::now() + timeout;
        let mut buf = [0u8; 64];
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(Error::Timeout);
            }
            let n = self.dev.read_timeout(&mut buf, remaining.as_millis().max(1) as i32)?;
            // The mouse's keyboard/media reports also arrive on this interface: ignore them.
            if n < 7 || !(buf[0] == REPORT_SHORT || buf[0] == REPORT_LONG) || !self.is_ours(buf[1]) {
                continue;
            }
            self.note_link_report(&buf[..n]);
            // Every program that opened the device gets every report it sends: an answer with another software id
            // is one to a request of another program (Logitech's software, Solaar, the Linux driver).
            if self.is_over_bluetooth() && is_other_programs_answer(&buf[..n]) {
                self.other_program.store(true, std::sync::atomic::Ordering::SeqCst);
                continue;
            }
            if self.keep_event(&buf[..n]) {
                continue;
            }
            if buf[2] == index && buf[3] == address {
                let mut out = [0u8; 16];
                let len = (n - 4).min(16);
                out[..len].copy_from_slice(&buf[4..4 + len]);
                return Ok(out);
            }
            if buf[2] == 0xFF && buf[3] == index && buf[4] == address {
                return Err(Error::Hidpp(HidppErrorCode(buf[5])));
            }
            if buf[0] == REPORT_SHORT && buf[2] == HIDPP10_ERROR && buf[3] == index && buf[4] == address {
                return Err(if unreachable_code(buf[5]) {
                    Error::Unreachable
                } else {
                    Error::Protocol(format!("HID++ 1.0 error {:#04x}", buf[5]))
                });
            }
        }
    }

    /// Keeps `report` if it is an event of this device (software id 0, a feature index, not an
    /// error): it is no reply to anything PeriHub asked.
    fn keep_event(&mut self, report: &[u8]) -> bool {
        let event = report.len() >= 7
            && (report[0] == REPORT_SHORT || report[0] == REPORT_LONG)
            && self.is_ours(report[1])
            && report[2] != 0
            && report[2] != 0xFF
            && report[2] < 0x80
            && report[3] & 0x0F == 0;
        if event {
            let mut data = [0u8; 16];
            let len = (report.len() - 4).min(16);
            data[..len].copy_from_slice(&report[4..4 + len]);
            if self.status_index == Some(report[2]) {
                log::info!(
                    "{}: wireless status event (0x1d4b): {} (status 01: it connected to its receiver again)",
                    self.label,
                    crate::peripheral::hex(&data[..3])
                );
            }
            if self.events.len() == MAX_EVENTS {
                self.events.pop_front();
            }
            self.events.push_back((report[2], report[3] >> 4, data));
        }
        event
    }

    /// Writes a receiver's notification about this device's radio link in the log, with its bytes (issue #124: a
    /// mouse stopped answering while its receiver still answered for it, and nothing said whether the link had
    /// dropped). Nothing for a device that is not behind a receiver, or for any other report.
    fn note_link_report(&self, report: &[u8]) {
        if let Some(up) = self.link_notification(report) {
            let link = if up { "up" } else { "down" };
            log::info!(
                "{}: the receiver says its radio link is {link} (notification 0x41: {})",
                self.label,
                crate::peripheral::hex(&report[3..7])
            );
        }
    }

    /// Whether `report` is the receiver's notification about this device's radio link, and then whether the link
    /// is up.
    fn link_notification(&self, report: &[u8]) -> Option<bool> {
        (self.is_behind_receiver()
            && report.len() >= 7
            && report[0] == REPORT_SHORT
            && report[1] == self.device_index
            && report[2] == RECEIVER_LINK_NOTIFICATION)
            .then(|| report[4] & 0x40 == 0)
    }

    /// Reads what waits on the connection without sending anything, for a device behind a receiver: the
    /// receiver's notifications about its radio link and its wireless status events go in the log, and its other
    /// events are kept for [`Self::events`]. On Windows the receiver's notifications come on its short collection,
    /// which only this and the presence check read (issue #124).
    pub fn note_waiting_reports(&mut self) -> Result<()> {
        if !self.is_behind_receiver() {
            return Ok(());
        }
        let mut buf = [0u8; 64];
        for _ in 0..MAX_EVENTS {
            let mut any = false;
            let n = self.dev.read_timeout(&mut buf, 0)?;
            if n > 0 {
                any = true;
                let report = buf;
                self.note_link_report(&report[..n]);
                self.keep_event(&report[..n]);
            }
            if let Some(short) = &self.short {
                let n = short.read_timeout(&mut buf, 0)?;
                if n > 0 {
                    any = true;
                    let report = buf;
                    self.note_link_report(&report[..n]);
                    self.keep_event(&report[..n]);
                }
            }
            if !any {
                break;
            }
        }
        Ok(())
    }

    /// The events the device sent since the last call: those that came while PeriHub waited for a
    /// reply, and those waiting now, read for up to `wait_ms`. On Windows a receiver has two
    /// collections, and both are read (issue #4).
    pub fn events(&mut self, wait_ms: i32) -> Result<Vec<Event>> {
        let mut buf = [0u8; 64];
        let deadline = Instant::now() + Duration::from_millis(wait_ms.max(0) as u64);
        loop {
            let mut any = false;
            let n = self.dev.read_timeout(&mut buf, 1)?;
            if n > 0 {
                any = true;
                let report = buf;
                self.keep_event(&report[..n]);
            }
            if let Some(short) = &self.short {
                let n = short.read_timeout(&mut buf, 1)?;
                if n > 0 {
                    any = true;
                    let report = buf;
                    self.keep_event(&report[..n]);
                }
            }
            if (!any || wait_ms > 0) && Instant::now() >= deadline {
                break;
            }
        }
        let ids: HashMap<u8, u16> = self.features.iter().map(|(&id, &index)| (index, id)).collect();
        Ok(self
            .events
            .drain(..)
            .filter_map(|(index, event, data)| ids.get(&index).map(|&feature| Event { feature, event, data }))
            .collect())
    }

    fn feature_index(&mut self, id: u16) -> Result<u8> {
        if !ALLOWED_FEATURES.contains(&id) {
            return Err(Error::Invalid(format!("HID++ feature {id:#06x} is not allowed")));
        }
        if id == feature::ROOT {
            return Ok(0);
        }
        let index = match self.features.get(&id) {
            Some(&index) => index,
            None => {
                let index = self.transact(0, 0, &id.to_be_bytes(), true)?[0];
                self.features.insert(id, index);
                index
            }
        };
        if index == 0 { Err(Error::FeatureMissing(id)) } else { Ok(index) }
    }

    fn call(&mut self, feature: u16, function: u8, params: &[u8]) -> Result<[u8; 16]> {
        // Every call that is not a read changes something, if only in RAM: none in read-only mode.
        let change =
            (!is_read_call(feature, function, params)).then(|| format!("HID++ {feature:#06x} function {function}"));
        if is_never_sent(feature, function, params) {
            return Err(Error::Invalid(format!("PeriHub never sends HID++ {feature:#06x} function {function}")));
        }
        if let Some(kind) = &change {
            crate::writes::allow(&self.label, kind, params)?;
        }
        match self.access {
            Access::ReadOnly if !is_read_call(feature, function, params) => {
                return Err(Error::Invalid("PeriHub only reads this mouse".into()));
            }
            Access::Ram if is_memory_write(feature, function, params) => {
                return Err(Error::Invalid("PeriHub does not save to this mouse's memory".into()));
            }
            Access::Host if !is_read_call(feature, function, params) && !is_host_call(feature, function, params) => {
                return Err(Error::Invalid("PeriHub does not send this to this keyboard".into()));
            }
            Access::HostKeep
                if !is_read_call(feature, function, params)
                    && !is_host_call(feature, function, params)
                    && !is_keep_call(feature, function, params) =>
            {
                return Err(Error::Invalid("PeriHub does not send this to this keyboard".into()));
            }
            _ => {}
        }
        let index = self.feature_index(feature)?;
        if change.is_some() {
            self.changes += 1;
        }
        let bluetooth_change = change.is_some() && self.is_over_bluetooth();
        let timeout = if bluetooth_change { BLUETOOTH_CHANGE_TIMEOUT } else { TIMEOUT };
        let started = Instant::now();
        let result = self.transact_within(index, function, params, change.is_none(), timeout);
        match (&change, &result) {
            // Over Bluetooth, where no write had been seen before issue #43, the write log (and so the test report)
            // keeps what the mouse answered and how long it took.
            (Some(kind), Ok(reply)) if bluetooth_change => {
                crate::writes::note(&self.label, kind, params, &answered(reply, started.elapsed()))
            }
            (Some(kind), _) => crate::writes::sent(&self.label, kind, params, &result),
            (None, _) => {}
        }
        result
    }

    pub fn has_feature(&mut self, id: u16) -> bool {
        self.feature_index(id).is_ok()
    }

    pub fn protocol_version(&mut self) -> Result<(u8, u8)> {
        let reply = self.transact(0, 1, &[0, 0, 0x5A], true)?;
        Ok((reply[0], reply[1]))
    }

    pub fn device_name(&mut self) -> Result<String> {
        let length = self.call(feature::DEVICE_NAME, 0, &[])?[0] as usize;
        let mut name = Vec::with_capacity(length);
        while name.len() < length {
            let chunk = self.call(feature::DEVICE_NAME, 1, &[name.len() as u8])?;
            let take = (length - name.len()).min(16);
            name.extend_from_slice(&chunk[..take]);
        }
        Ok(String::from_utf8_lossy(&name).trim_end_matches('\0').to_string())
    }

    /// 0x0005 function 2: what kind of device it is. Logitech's HID++ 2.0 specification lists 0
    /// keyboard, 1 remote control, 2 numpad, 3 mouse, 4 touchpad, 5 trackball, 6 presenter and 7
    /// receiver; newer devices may report other values.
    pub fn device_type(&mut self) -> Result<u8> {
        Ok(self.call(feature::DEVICE_NAME, 2, &[])?[0])
    }

    /// The id the mouse has behind a LIGHTSPEED receiver. 0x0003 function 0 lists one product id
    /// for each way the mouse connects, in the order of the transport bits: Bluetooth (bit 0),
    /// Bluetooth Low Energy (1), receiver (2), USB (3).
    pub fn wireless_id(&mut self) -> Result<Option<u16>> {
        Ok(wireless_id_from_device_info(&self.device_info()?))
    }

    /// 0x0003 function 0 as the device sends it: firmware entity count, unit id, transport bits
    /// and the product ids.
    pub fn device_info(&mut self) -> Result<[u8; 16]> {
        self.call(feature::DEVICE_INFO, 0, &[])
    }

    /// The device's feature table (0x0001). It only lists the features: none of them is called.
    pub fn feature_table(&mut self) -> Result<Vec<FeatureEntry>> {
        // The count leaves out the root feature, which has index 0.
        let count = self.call(feature::FEATURE_SET, 0, &[])?[0];
        let mut out = Vec::with_capacity(count as usize);
        for index in 1..=count {
            let r = self.call(feature::FEATURE_SET, 1, &[index])?;
            out.push(FeatureEntry { id: u16::from_be_bytes([r[0], r[1]]), kind: r[2], version: r[3] });
        }
        self.status_index =
            out.iter().position(|f| f.id == WIRELESS_DEVICE_STATUS).and_then(|i| u8::try_from(i + 1).ok());
        Ok(out)
    }

    /// The battery, from whichever battery feature the mouse has, or `None` without one.
    pub fn battery(&mut self) -> Result<Option<Battery>> {
        Ok(self.battery_reading()?.and_then(|(_, _, battery)| battery))
    }

    /// The battery feature the device has, its reply as it came, and what PeriHub reads in it, or
    /// `None` without a battery feature.
    pub fn battery_reading(&mut self) -> Result<Option<BatteryReading>> {
        type Parse = fn(&[u8; 16]) -> Option<Battery>;
        let features: [(u16, u8, Parse); 3] = [
            (feature::UNIFIED_BATTERY, 1, parse_unified_battery),
            (feature::BATTERY_STATUS, 0, parse_battery_status),
            (feature::BATTERY_VOLTAGE, 0, parse_battery_voltage),
        ];
        for (feature, function, parse) in features {
            match self.call(feature, function, &[]) {
                Ok(reply) => return Ok(Some((feature, reply, parse(&reply)))),
                Err(Error::FeatureMissing(_)) => {}
                Err(error) => return Err(error),
            }
        }
        Ok(None)
    }

    pub fn firmware(&mut self) -> Result<Vec<FirmwareEntity>> {
        let count = self.call(feature::DEVICE_INFO, 0, &[])?[0];
        let mut out = Vec::new();
        for entity in 0..count {
            let r = self.call(feature::DEVICE_INFO, 1, &[entity])?;
            if let Some(entity) = firmware_entity(&r) {
                out.push(entity);
            }
        }
        Ok(out)
    }

    // ---- 0x2201 adjustable DPI ----

    pub fn dpi_capabilities(&mut self, sensor: u8) -> Result<DpiCapabilities> {
        let r = self.call(feature::ADJUSTABLE_DPI, 1, &[sensor])?;
        let mut caps = DpiCapabilities { min: u16::MAX, max: 0, step: 0, list: Vec::new() };
        for pair in r[1..].as_chunks::<2>().0 {
            let value = u16::from_be_bytes([pair[0], pair[1]]);
            if value == 0 {
                break;
            }
            if value > 0xE000 {
                caps.step = value - 0xE000;
            } else {
                caps.min = caps.min.min(value);
                caps.max = caps.max.max(value);
                caps.list.push(value);
            }
        }
        if caps.step > 0 {
            caps.list.clear();
        }
        if caps.max == 0 {
            return Err(Error::Protocol("empty DPI list".into()));
        }
        Ok(caps)
    }

    /// Returns (current DPI, default DPI).
    pub fn sensor_dpi(&mut self, sensor: u8) -> Result<(u16, u16)> {
        let r = self.call(feature::ADJUSTABLE_DPI, 2, &[sensor])?;
        Ok((u16::from_be_bytes([r[1], r[2]]), u16::from_be_bytes([r[3], r[4]])))
    }

    /// Changes the DPI immediately, without writing to the mouse's memory.
    pub fn set_sensor_dpi(&mut self, sensor: u8, dpi: u16) -> Result<()> {
        let [hi, lo] = dpi.to_be_bytes();
        self.call(feature::ADJUSTABLE_DPI, 3, &[sensor, hi, lo])?;
        Ok(())
    }

    // ---- 0x4540 keyboard international layouts ----

    /// The keyboard's layout code: function 0, first byte, as Solaar and OpenRGB read it. Only the
    /// codes a tester confirmed are named (see [`crate::kblayout::logitech`]).
    pub fn keyboard_layout_code(&mut self) -> Result<u8> {
        Ok(self.call(feature::KEYBOARD_LAYOUT, 0, &[])?[0])
    }

    // ---- 0x8060 polling rate ----

    /// Supported intervals in milliseconds (1 ms = 1000 Hz).
    pub fn report_rates(&mut self) -> Result<Vec<u8>> {
        let mask = self.call(feature::REPORT_RATE, 0, &[])?[0];
        Ok((0..8).filter(|bit| mask & (1 << bit) != 0).map(|bit| bit + 1).collect())
    }

    pub fn report_rate(&mut self) -> Result<u8> {
        Ok(self.call(feature::REPORT_RATE, 1, &[])?[0])
    }

    // ---- 0x2202 extended adjustable DPI ----

    /// The DPI ranges of sensor `sensor`, with an X axis, maybe a Y axis, and maybe a lift-off
    /// distance. Reads only.
    pub fn extended_dpi(&mut self, sensor: u8) -> Result<ExtendedDpi> {
        let axes = self.call(feature::EXTENDED_DPI, 1, &[sensor])?;
        if axes[0] != sensor {
            return Err(Error::Protocol("DPI axes answered for another sensor".into()));
        }
        let (has_y, has_lod) = (axes[2] & 1 != 0, axes[2] & 2 != 0);
        let x = self.extended_dpi_axis(sensor, 0)?;
        let y = if has_y { Some(self.extended_dpi_axis(sensor, 1)?) } else { None };
        Ok(ExtendedDpi { x, y, has_lod })
    }

    /// One axis list, which comes in pages of 13 bytes.
    fn extended_dpi_axis(&mut self, sensor: u8, axis: u8) -> Result<DpiCapabilities> {
        let mut data = Vec::new();
        for page in 0..MAX_DPI_PAGES {
            let r = self.call(feature::EXTENDED_DPI, 2, &[sensor, axis, page])?;
            if r[0] != sensor || r[1] != axis || r[2] != page {
                return Err(Error::Protocol("DPI list page out of order".into()));
            }
            data.extend_from_slice(&r[3..]);
            if let Some(caps) = parse_extended_dpi_list(&data) {
                return caps;
            }
        }
        Err(Error::Protocol("DPI list does not end".into()))
    }

    /// The DPI sensor `sensor` uses now, as the mouse sends it, with the Y axis and lift-off
    /// distance only if `dpi` says the sensor has them.
    pub fn extended_sensor_dpi(&mut self, sensor: u8, dpi: &ExtendedDpi) -> Result<ExtendedDpiNow> {
        let r = self.call(feature::EXTENDED_DPI, 5, &[sensor])?;
        let word = |at: usize| u16::from_be_bytes([r[at], r[at + 1]]);
        Ok(ExtendedDpiNow {
            x: word(1),
            default_x: word(3),
            y: dpi.y.is_some().then(|| word(5)),
            default_y: dpi.y.is_some().then(|| word(7)),
            lod: dpi.has_lod.then_some(r[9]),
        })
    }

    /// The DPI the mouse uses now, from whichever DPI feature it has.
    pub fn current_dpi(&mut self) -> Result<u16> {
        match self.sensor_dpi(0) {
            Err(Error::FeatureMissing(_)) => {
                let dpi = self.extended_dpi(0)?;
                Ok(self.extended_sensor_dpi(0, &dpi)?.x)
            }
            other => Ok(other?.0),
        }
    }

    /// The DPI ranges, from whichever DPI feature the mouse has (the X axis of 0x2202).
    pub fn any_dpi_capabilities(&mut self) -> Result<DpiCapabilities> {
        match self.dpi_capabilities(0) {
            Err(Error::FeatureMissing(_)) => Ok(self.extended_dpi(0)?.x),
            other => other,
        }
    }

    // ---- 0x8061 extended polling rate ----

    /// The polling rates in Hz that the mouse offers on a connection (`wireless`: through a
    /// LIGHTSPEED receiver, else with the cable), and the bytes it sent, for test reports.
    pub fn extended_report_rates(&mut self, wireless: bool) -> Result<(Vec<u16>, [u8; 2])> {
        let r = self.call(feature::EXTENDED_REPORT_RATE, 0, &[wireless as u8])?;
        let mask = u16::from_be_bytes([r[0], r[1]]);
        let rates = (0..EXTENDED_RATES_HZ.len()).filter(|bit| mask & (1 << bit) != 0).map(|i| EXTENDED_RATES_HZ[i]);
        Ok((rates.collect(), [r[0], r[1]]))
    }

    /// The polling rate in use on a connection: its Hz and the index the mouse sent.
    pub fn extended_report_rate(&mut self, wireless: bool) -> Result<(Option<u16>, u8)> {
        let index = self.call(feature::EXTENDED_REPORT_RATE, 2, &[wireless as u8])?[0];
        Ok((extended_rate_hz(index), index))
    }

    // ---- 0x8070 LED effects ----

    pub fn led_zones(&mut self) -> Result<Vec<LedZone>> {
        let count = self.call(feature::COLOR_LED_EFFECTS, 0, &[])?[0];
        let mut zones = Vec::new();
        for zone in 0..count {
            let info = self.call(feature::COLOR_LED_EFFECTS, 1, &[zone])?;
            let mut effects = Vec::new();
            for effect in 0..info[3] {
                let e = self.call(feature::COLOR_LED_EFFECTS, 2, &[zone, effect])?;
                effects.push(u16::from_be_bytes([e[2], e[3]]));
            }
            zones.push(LedZone {
                index: zone,
                location: u16::from_be_bytes([info[1], info[2]]),
                effects,
                feature: feature::COLOR_LED_EFFECTS,
                // Which light the zone is depends on the model: the mouse sets it (`profile_led_slot`).
                slot: None,
            });
        }
        Ok(zones)
    }

    /// The zones of 0x8071 (RGB effects), for a mouse that has it instead of 0x8070: function 0 only, which
    /// reads (with `FF FF` the zone count, with `zone FF` a zone's location and effect count, with `zone effect`
    /// an effect's id). The layout of the answers is in docs/protocols/logitech-keyboard-lighting.md.
    pub fn rgb_led_zones(&mut self) -> Result<Vec<LedZone>> {
        let count = self.call(feature::RGB_EFFECTS, 0, &[0xFF, 0xFF, 0])?[2];
        let mut zones = Vec::new();
        for zone in 0..count.min(MAX_RGB_ZONES) {
            let info = self.call(feature::RGB_EFFECTS, 0, &[zone, 0xFF, 0])?;
            let mut effects = Vec::new();
            for effect in 0..info[4].min(MAX_RGB_EFFECTS) {
                let e = self.call(feature::RGB_EFFECTS, 0, &[zone, effect, 0])?;
                effects.push(u16::from_be_bytes([e[2], e[3]]));
            }
            zones.push(LedZone {
                index: zone,
                location: u16::from_be_bytes([info[2], info[3]]),
                effects,
                feature: feature::RGB_EFFECTS,
                slot: None,
            });
        }
        Ok(zones)
    }

    /// The lights of 0x1300 (LED software control), for a mouse that has it: functions 0 (the count), 1 (one light's
    /// type, number of LEDs and modes) and 4 (what it shows), which read. A light whose state cannot be read is listed
    /// without one. Nothing is set, not even in RAM.
    pub fn sw_leds(&mut self) -> Result<Vec<SwLed>> {
        let count = self.call(feature::LED_SW_CONTROL, 0, &[])?[0];
        let mut leds = Vec::new();
        for index in 0..count.min(MAX_SW_LEDS) {
            let info = self.call(feature::LED_SW_CONTROL, 1, &[index])?;
            let mode = match self.call(feature::LED_SW_CONTROL, 4, &[index]) {
                Ok(state) => Some(state[1]),
                Err(Error::Hidpp(_)) => None,
                Err(other) => return Err(other),
            };
            leds.push(SwLed {
                index,
                kind: info[1],
                count: info[2],
                modes: u16::from_be_bytes([info[3], info[4]]),
                mode,
            });
        }
        Ok(leds)
    }

    /// Applies a LED effect immediately, in RAM only (preview): saved profiles are not touched.
    /// `zone.effects` is needed because here the mouse wants the effect's position in its list,
    /// while saved profiles use the effect code.
    pub fn preview_led_effect(&mut self, zone: &LedZone, effect: &LedEffect) -> Result<()> {
        if zone.feature != feature::COLOR_LED_EFFECTS {
            return Err(Error::Invalid("only 0x8070 zones are previewed".into()));
        }
        let mut encoded = effect.encode();
        let position = zone
            .effects
            .iter()
            .position(|&id| id == encoded[0] as u16)
            .ok_or_else(|| Error::Invalid("effect not supported by this zone".into()))?;
        encoded[0] = position as u8;
        let mut params = [0u8; 13];
        params[0] = zone.index;
        params[1..12].copy_from_slice(&encoded);
        params[12] = 0;
        self.call(feature::COLOR_LED_EFFECTS, 3, &params)?;
        Ok(())
    }

    // ---- 0x8100 onboard profiles ----

    pub fn onboard_info(&mut self) -> Result<OnboardInfo> {
        let r = self.call(feature::ONBOARD_PROFILES, 0, &[])?;
        Ok(OnboardInfo {
            memory_model: r[0],
            profile_format: r[1],
            macro_format: r[2],
            profile_count: r[3],
            rom_profile_count: r[4],
            button_count: r[5],
            sector_count: r[6],
            sector_size: u16::from_be_bytes([r[7], r[8]]),
            has_gshift: r[9] & 0x03 == 0x02,
            has_dpi_shift: (r[9] & 0x0C) >> 2 == 0x02,
        })
    }

    /// 1 = onboard profiles in the mouse's memory, 2 = host (software) control.
    pub fn onboard_mode(&mut self) -> Result<u8> {
        Ok(self.call(feature::ONBOARD_PROFILES, 2, &[])?[0])
    }

    pub fn set_onboard_mode(&mut self, mode: u8) -> Result<()> {
        if mode != 1 && mode != 2 {
            return Err(Error::Invalid(format!("mode {mode}")));
        }
        self.call(feature::ONBOARD_PROFILES, 1, &[mode])?;
        Ok(())
    }

    /// Active profile, numbered from 1.
    pub fn active_profile(&mut self) -> Result<u8> {
        Ok(self.call(feature::ONBOARD_PROFILES, 4, &[])?[1])
    }

    /// Selects a profile by its address: sector `number` of the mouse's own memory, or of the
    /// factory profiles (0x01nn, which Solaar selects the same way) with `factory`.
    pub fn set_active_profile(&mut self, factory: bool, number: u8) -> Result<()> {
        self.call(feature::ONBOARD_PROFILES, 3, &[factory as u8, number])?;
        Ok(())
    }

    pub fn active_dpi_index(&mut self) -> Result<u8> {
        Ok(self.call(feature::ONBOARD_PROFILES, 0x0B, &[])?[0])
    }

    pub fn set_active_dpi_index(&mut self, index: u8) -> Result<()> {
        if index > 4 {
            return Err(Error::Invalid(format!("DPI level {index}")));
        }
        self.call(feature::ONBOARD_PROFILES, 0x0C, &[index])?;
        Ok(())
    }

    pub fn read_sector(&mut self, sector: u16, size: u16) -> Result<Vec<u8>> {
        let size = size as usize;
        // Reads come in blocks of 16 bytes: a smaller sector cannot be read this way.
        if size < 16 {
            return Err(Error::Protocol(format!("the mouse reports {size}-byte sectors")));
        }
        let mut data = vec![0u8; size];
        let mut offset = 0usize;
        while offset < size {
            // The firmware rejects reads past the end of the sector: the last block is aligned to size-16.
            let at = if size - offset < 16 { size - 16 } else { offset };
            let [s_hi, s_lo] = sector.to_be_bytes();
            let [o_hi, o_lo] = (at as u16).to_be_bytes();
            let chunk = self.call(feature::ONBOARD_PROFILES, 5, &[s_hi, s_lo, o_hi, o_lo])?;
            data[at..at + 16].copy_from_slice(&chunk);
            offset = at + 16;
        }
        Ok(data)
    }

    /// Writes a user sector (directory, profile or macros). Factory sectors cannot be written.
    pub fn write_sector(&mut self, sector: u16, data: &[u8], info: &OnboardInfo) -> Result<()> {
        if sector >= info.sector_count as u16 {
            return Err(Error::Invalid(format!("sector {sector:#06x} is not writable")));
        }
        if data.len() != info.sector_size as usize {
            return Err(Error::Invalid("wrong sector size".into()));
        }
        if !profile::crc_is_valid(data) {
            return Err(Error::Invalid("invalid sector CRC".into()));
        }
        let [s_hi, s_lo] = sector.to_be_bytes();
        let [l_hi, l_lo] = (data.len() as u16).to_be_bytes();
        self.call(feature::ONBOARD_PROFILES, 6, &[s_hi, s_lo, 0, 0, l_hi, l_lo])?;
        // Data goes in blocks of 16 bytes. When the size is not a multiple of 16 (255 bytes on some
        // firmware) the last block is shorter: the rest of its report is zeros, past the length
        // announced above.
        for chunk in data.chunks(16) {
            self.call(feature::ONBOARD_PROFILES, 7, chunk)?;
        }
        self.call(feature::ONBOARD_PROFILES, 8, &[])?;
        Ok(())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::collections::VecDeque;
    use std::sync::{Arc, Mutex};

    use super::*;

    type Responder = Box<dyn FnMut(&[u8]) -> Vec<Vec<u8>> + Send>;

    #[test]
    fn the_wired_g502_hero_keeps_its_logo_in_the_first_led_slot_of_a_profile() {
        // Seen on a real G502 HERO (046d:c08b): the first slot lit the G logo (location 2), the second the DPI
        // indicator (location 1).
        assert_eq!(profile_led_slot(G502_HERO, 0, 1), Some(1));
        assert_eq!(profile_led_slot(G502_HERO, 1, 2), Some(0));
        assert_eq!(profile_led_slot(G502_HERO, 2, 3), None, "a light it does not have");
        // The G502 HERO Wireless (issue #28) and the others keep zone n in slot n.
        assert_eq!(profile_led_slot(0xC08D, 0, 1), Some(0));
        assert_eq!(profile_led_slot(0xC08D, 1, 2), Some(1));
        assert_eq!(profile_led_slot(0x4085, 0, 1), Some(0), "the G604's one zone");
        assert_eq!(profile_led_slot(0xC08F, 2, 3), None, "past the two slots of a profile");
    }

    /// A simulated HID connection: `respond` turns each report written into the reports read back.
    pub(crate) struct FakeDevice {
        respond: Mutex<Responder>,
        pub(crate) pending: Arc<Mutex<VecDeque<Vec<u8>>>>,
        pub(crate) written: Arc<Mutex<Vec<Vec<u8>>>>,
        /// The device went away: the system refuses every write to it, as for a Bluetooth mouse that fell asleep
        /// or went out of range.
        pub(crate) gone: Arc<std::sync::atomic::AtomicBool>,
    }

    impl FakeDevice {
        pub(crate) fn new(respond: impl FnMut(&[u8]) -> Vec<Vec<u8>> + Send + 'static) -> Self {
            Self {
                respond: Mutex::new(Box::new(respond)),
                pending: Arc::new(Mutex::new(VecDeque::new())),
                written: Arc::new(Mutex::new(Vec::new())),
                gone: Arc::default(),
            }
        }
    }

    impl Transport for FakeDevice {
        fn write(&self, data: &[u8]) -> Result<()> {
            if self.gone.load(std::sync::atomic::Ordering::SeqCst) {
                return Err(Error::Hid(hidapi::HidError::HidApiError {
                    message: "the device is not connected".into(),
                }));
            }
            self.written.lock().unwrap().push(data.to_vec());
            let replies = (self.respond.lock().unwrap())(data);
            self.pending.lock().unwrap().extend(replies);
            Ok(())
        }

        fn read_timeout(&self, buf: &mut [u8], millis: i32) -> Result<usize> {
            match self.pending.lock().unwrap().pop_front() {
                Some(report) => {
                    buf[..report.len()].copy_from_slice(&report);
                    Ok(report.len())
                }
                None => {
                    std::thread::sleep(Duration::from_millis(millis.clamp(0, 5) as u64));
                    Ok(0)
                }
            }
        }
    }

    /// The reply a mouse sends to `request`, with `payload` after the four header bytes.
    pub(crate) fn reply(request: &[u8], payload: &[u8]) -> Vec<u8> {
        let mut report = vec![0u8; LONG_LEN];
        report[0] = REPORT_LONG;
        report[1..4].copy_from_slice(&request[1..4]);
        report[4..4 + payload.len()].copy_from_slice(payload);
        report
    }

    /// The HID++ 1.0 error a receiver sends for `request`.
    pub(crate) fn receiver_error(request: &[u8], code: u8) -> Vec<u8> {
        vec![REPORT_SHORT, request[1], HIDPP10_ERROR, request[2], request[3], code, 0]
    }

    /// A HID++ 2.0 mouse whose features are listed in `features` by index (index 0 is the root).
    pub(crate) fn fake_mouse(features: &'static [u16], answer: fn(u16, u8) -> Vec<u8>) -> FakeDevice {
        FakeDevice::new(move |request| {
            let (index, function) = (request[2] as usize, request[3] >> 4);
            if index == 0 && function == 1 {
                return vec![reply(request, &[4, 2, request[6]])];
            }
            if index == 0 && function == 0 {
                let id = u16::from_be_bytes([request[4], request[5]]);
                let found = features.iter().position(|&f| f == id).map_or(0, |i| i as u8);
                return vec![reply(request, &[found])];
            }
            vec![reply(request, &answer(features[index], function))]
        })
    }

    #[test]
    fn an_extended_dpi_list_is_read_across_pages() {
        // 100 to 25600 DPI in steps of 50, on the PRO X 2: one value, a step, its end, the terminator.
        let range = [0x00, 0x64, 0xE0, 0x32, 0x64, 0x00, 0x00, 0x00];
        let caps = parse_extended_dpi_list(&range).unwrap().unwrap();
        assert_eq!(caps, DpiCapabilities { min: 100, max: 25600, step: 50, list: Vec::new() });

        // A step cut between two pages is not a list yet.
        assert!(parse_extended_dpi_list(&range[..3]).is_none());
        assert!(parse_extended_dpi_list(&range[..4]).is_none(), "its end value is on the next page");
        assert!(parse_extended_dpi_list(&range[..6]).is_none(), "no terminator yet");

        // Values that are not evenly spaced stay a list; the step fills in the ones between.
        let uneven = [0x01, 0x90, 0x03, 0x20, 0x06, 0x40, 0xE1, 0x90, 0x0C, 0x80, 0x00, 0x00];
        let caps = parse_extended_dpi_list(&uneven).unwrap().unwrap();
        assert_eq!((caps.min, caps.max, caps.step), (400, 3200, 0));
        assert_eq!(caps.list, [400, 800, 1600, 2000, 2400, 2800, 3200]);

        assert!(parse_extended_dpi_list(&[0xE0, 0x32, 0x64, 0x00]).unwrap().is_err(), "a step needs a first value");
        assert!(parse_extended_dpi_list(&[0x00, 0x64, 0xE0, 0x00, 0x64, 0x00]).unwrap().is_err(), "a step of 0");
        assert!(parse_extended_dpi_list(&[0x00, 0x00]).unwrap().is_err(), "an empty list");
    }

    /// A PRO X 2 style mouse: 0x2202 at index 1 and 0x8061 at index 2.
    fn extended_mouse() -> FakeDevice {
        FakeDevice::new(|request| {
            let (index, function) = (request[2], request[3] >> 4);
            let p = &request[4..];
            let payload: Vec<u8> = match (index, function) {
                (0, 1) => vec![4, 2, request[6]],
                (0, 0) => {
                    let id = u16::from_be_bytes([p[0], p[1]]);
                    vec![match id {
                        feature::EXTENDED_DPI => 1,
                        feature::EXTENDED_REPORT_RATE => 2,
                        _ => 0,
                    }]
                }
                (1, 1) => vec![p[0], 0, 3],
                // Pages of 13 bytes: the X list is 100, 200 … 600 (12 bytes) and the first byte of a step, which
                // goes on in the next page; the Y list fits in one.
                (1, 2) => {
                    let (axis, page) = (p[1], p[2]);
                    let x: [&[u8]; 2] = [
                        &[0, 100, 0, 200, 1, 44, 1, 144, 1, 244, 2, 88, 0xE0],
                        &[0x32, 0x13, 0x88, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
                    ];
                    let y: &[u8] = &[0, 100, 0xE0, 0x32, 0x64, 0, 0, 0, 0, 0, 0, 0, 0];
                    let data = if axis == 0 {
                        x[page as usize]
                    } else if page == 0 {
                        y
                    } else {
                        &[0; 13]
                    };
                    [&[p[0], axis, page], data].concat()
                }
                (1, 5) => vec![0, 0x04, 0xB0, 0x03, 0x20, 0x04, 0xB0, 0x03, 0x20, 2],
                (2, 0) => vec![0, if p[0] == 0 { 0x0F } else { 0x7F }],
                (2, 2) => vec![if p[0] == 0 { 3 } else { 6 }],
                _ => return vec![],
            };
            vec![reply(request, &payload)]
        })
    }

    #[test]
    fn the_extended_dpi_and_polling_rate_of_a_pro_x_2_are_read() {
        let mut dev = HidppDevice::new(extended_mouse(), 0xFF, true).unwrap();
        let dpi = dev.extended_dpi(0).unwrap();
        assert!(dpi.has_lod && dpi.y.is_some());
        assert_eq!((dpi.x.min, dpi.x.max, dpi.x.step), (100, 5000, 0));
        assert_eq!(dpi.x.list.len(), 6 + 88, "six values, then every 50 from 650 to 5000");
        assert_eq!(dpi.y.as_ref().unwrap().max, 25600);
        let now = dev.extended_sensor_dpi(0, &dpi).unwrap();
        assert_eq!((now.x, now.default_x, now.y, now.default_y, now.lod), (1200, 800, Some(1200), Some(800), Some(2)));
        assert_eq!(dev.current_dpi().unwrap(), 1200, "through whichever DPI feature the mouse has");
        assert_eq!(dev.any_dpi_capabilities().unwrap().max, 5000);

        assert_eq!(dev.extended_report_rates(false).unwrap(), (vec![125, 250, 500, 1000], [0, 0x0F]));
        assert_eq!(dev.extended_report_rates(true).unwrap().0, [125, 250, 500, 1000, 2000, 4000, 8000]);
        assert_eq!(dev.extended_report_rate(true).unwrap(), (Some(8000), 6));
        assert_eq!(dev.extended_report_rate(false).unwrap(), (Some(1000), 3));
    }

    #[test]
    fn the_extended_features_are_read_only_calls_and_nothing_else_gets_through() {
        let fake = extended_mouse();
        let written = fake.written.clone();
        let mut dev = HidppDevice::new(fake, 0xFF, true).unwrap();
        let before = written.lock().unwrap().len();
        // Setting the DPI (function 6 of 0x2202) or the rate (function 3 of 0x8061), or anything
        // else of those features, is refused on a read-only mouse.
        for (feature, function) in [
            (feature::EXTENDED_DPI, 6),
            (feature::EXTENDED_DPI, 3),
            (feature::EXTENDED_REPORT_RATE, 3),
            (feature::EXTENDED_REPORT_RATE, 1),
        ] {
            assert!(dev.call(feature, function, &[0, 0, 0, 0, 0, 0]).is_err(), "{feature:04x} {function}");
        }
        assert_eq!(written.lock().unwrap().len(), before, "nothing was even sent");
        // The reads are sent.
        dev.extended_dpi(0).unwrap();
        assert!(written.lock().unwrap().len() > before);
    }

    #[test]
    fn battery_comes_from_the_feature_the_mouse_has() {
        const FEATURES: &[u16] = &[feature::ROOT, feature::BATTERY_VOLTAGE];
        let fake = fake_mouse(FEATURES, |_, _| vec![0x0F, 0x82, 0x00]);
        let written = fake.written.clone();
        let mut dev = HidppDevice::new(fake, models::WIRED_INDEX, true).unwrap();
        let battery = dev.battery().unwrap().unwrap();
        // 3970 mV, on battery.
        assert_eq!(battery, Battery { percent: 80, estimated: true, state: BatteryState::Discharging });
        let lookups = written.lock().unwrap().len();
        dev.battery().unwrap();
        // The missing features are not asked for again: only the voltage is read.
        assert_eq!(written.lock().unwrap().len(), lookups + 1);
    }

    #[test]
    fn empty_firmware_entries_are_left_out() {
        let mut r = [0u8; 16];
        r[..8].copy_from_slice(&[0x01, b'B', b'L', b'1', 0x48, 0x00, 0x00, 0x14]);
        let entity = firmware_entity(&r).unwrap();
        assert_eq!((entity.kind, entity.name.as_str(), entity.version.as_str()), (1, "BL1", "48.00.0014"));
        // A name padded with zeros instead of spaces.
        r[..8].copy_from_slice(&[0x02, b'U', 0, 0, 0x01, 0x02, 0x00, 0x03]);
        assert_eq!(firmware_entity(&r).unwrap().name, "U");
        // The G305 X SUPERLIGHT's type 5 entry has a version and no name (issue #296).
        r[..8].copy_from_slice(&[0x05, 0, 0, 0, 0x00, 0x00, 0x01, 0x25]);
        assert_eq!(firmware_entity(&r).unwrap().label(), "type 5 00.00.0125");
        r[..8].copy_from_slice(&[0x01, b'B', b'L', b'2', 0x58, 0x00, 0x00, 0x12]);
        assert_eq!(firmware_entity(&r).unwrap().label(), "BL2 58.00.0012");
        r[..8].copy_from_slice(&[0x02, 0, 0, 0, 0, 0, 0, 0]);
        assert!(firmware_entity(&r).is_none());
        r[..8].copy_from_slice(&[0x02, b' ', b' ', b' ', 0, 0, 0, 0]);
        assert!(firmware_entity(&r).is_none());
    }

    #[test]
    fn battery_reports_are_decoded() {
        let mut r = [0u8; 16];
        r[..3].copy_from_slice(&[57, 4, 0]);
        assert_eq!(
            parse_unified_battery(&r),
            Some(Battery { percent: 57, estimated: false, state: BatteryState::Discharging })
        );
        r[..3].copy_from_slice(&[0, 2, 1]);
        assert_eq!(
            parse_unified_battery(&r),
            Some(Battery { percent: 20, estimated: true, state: BatteryState::Charging })
        );
        r[..3].copy_from_slice(&[90, 100, 2]);
        assert_eq!(
            parse_battery_status(&r),
            Some(Battery { percent: 90, estimated: false, state: BatteryState::Charging })
        );
        r[..3].copy_from_slice(&[0, 0, 0]);
        assert_eq!(parse_battery_status(&r), None);
        r[..3].copy_from_slice(&[0x10, 0x68, 0x81]);
        assert_eq!(
            parse_battery_voltage(&r),
            Some(Battery { percent: 100, estimated: true, state: BatteryState::Full })
        );
        r[..3].copy_from_slice(&[0x0E, 0x10, 0x80]);
        assert_eq!(
            parse_battery_voltage(&r),
            Some(Battery { percent: 5, estimated: true, state: BatteryState::Charging })
        );
        assert_eq!(percent_from_voltage(3000), 0);
        assert_eq!(percent_from_voltage(3840), 55);
    }

    #[test]
    fn wireless_id_follows_the_transport_bits() {
        let mut r = [0u8; 16];
        // Receiver and USB: the receiver's id comes first.
        r[6] = 0b1100;
        r[7..11].copy_from_slice(&[0x40, 0x93, 0xC0, 0x94]);
        assert_eq!(wireless_id_from_device_info(&r), Some(0x4093));
        // Bluetooth, receiver and USB: the receiver's id is the second one.
        r[6] = 0b1101;
        r[7..13].copy_from_slice(&[0xB0, 0x15, 0x40, 0x79, 0xC0, 0x88]);
        assert_eq!(wireless_id_from_device_info(&r), Some(0x4079));
        // USB only, like the G502 HERO.
        r[6] = 0b1000;
        assert_eq!(wireless_id_from_device_info(&r), None);
    }

    /// A connection that Windows opened without read and write access, as hidapi does when another program holds
    /// the device for itself: every write is refused with error 5 (issue #43, Onboard Memory Manager).
    struct RefusedByWindows;

    impl Transport for RefusedByWindows {
        fn write(&self, _: &[u8]) -> Result<()> {
            Err(Error::Hid(hidapi::HidError::HidApiError { message: "WriteFile: (0x00000005) Accesso negato.".into() }))
        }

        fn read_timeout(&self, _: &mut [u8], _: i32) -> Result<usize> {
            unreachable!("nothing is read after a refused write")
        }
    }

    #[test]
    fn a_device_over_bluetooth_that_windows_refuses_is_in_use_not_asleep() {
        assert!(matches!(HidppDevice::over_bluetooth(RefusedByWindows, true), Err(Error::InUse)));
        // Through a receiver nothing changes: the error is the system's.
        assert!(matches!(HidppDevice::behind_receiver(RefusedByWindows, None, 1, true), Err(Error::Hid(_))));
    }

    /// Issue #43: while another program talks to the mouse over Bluetooth, its answers reach PeriHub too.
    #[test]
    fn a_device_over_bluetooth_that_answers_another_program_only_is_in_use_not_asleep() {
        let busy = FakeDevice::new(|request| {
            let mut other = reply(request, &[4, 2]);
            other[3] = (other[3] & 0xF0) | 0x01;
            vec![other]
        });
        let started = Instant::now();
        assert!(matches!(HidppDevice::over_bluetooth(busy, true), Err(Error::InUse)));
        assert!(started.elapsed() >= TIMEOUT, "its answer is not taken for PeriHub's");
        // Events (software id 0) are no sign of another program: a mouse that sends nothing else is asleep.
        let events = FakeDevice::new(|request| {
            let mut event = reply(request, &[1]);
            event[2] = 0x04;
            event[3] = 0x00;
            vec![event]
        });
        assert!(matches!(HidppDevice::over_bluetooth(events, true), Err(Error::Unreachable)));
        let silent = FakeDevice::new(|_| Vec::new());
        assert!(matches!(HidppDevice::over_bluetooth(silent, true), Err(Error::Unreachable)));
    }

    #[test]
    fn a_mouse_the_receiver_cannot_reach_is_reported_at_once() {
        let fake = FakeDevice::new(|request| {
            if request[2] == 0 && request[3] >> 4 == 1 {
                vec![reply(request, &[4, 2, request[6]])]
            } else {
                vec![receiver_error(request, 0x09)]
            }
        });
        let mut dev = HidppDevice::behind_receiver(fake, None, 1, true).unwrap();
        let started = Instant::now();
        assert!(matches!(dev.firmware(), Err(Error::Unreachable)));
        assert!(started.elapsed() < TIMEOUT);
    }

    #[test]
    fn read_only_mode_refuses_every_call_that_is_not_a_read() {
        const FEATURES: &[u16] = &[feature::ROOT, feature::ADJUSTABLE_DPI, feature::ONBOARD_PROFILES];
        let fake = fake_mouse(FEATURES, |_, _| vec![0, 0x06, 0x40, 0x06, 0x40]);
        let written = fake.written.clone();
        let mut dev = HidppDevice::new(fake, models::WIRED_INDEX, false).unwrap();
        dev.set_label("hidpp read-only test".into());
        assert_eq!(dev.access, Access::Full);
        let info = OnboardInfo {
            memory_model: 1,
            profile_format: 2,
            macro_format: 1,
            profile_count: 1,
            rom_profile_count: 1,
            button_count: 11,
            sector_count: 4,
            sector_size: 16,
            has_gshift: false,
            has_dpi_shift: false,
        };
        let _read_only = crate::writes::test::read_only_mode();
        let before = written.lock().unwrap().len();
        assert!(matches!(dev.set_sensor_dpi(0, 800), Err(Error::ReadOnly)));
        let mut sector = vec![0u8; 16];
        profile::write_crc(&mut sector);
        assert!(matches!(dev.write_sector(1, &sector, &info), Err(Error::ReadOnly)));
        assert_eq!(written.lock().unwrap().len(), before, "nothing was sent");
        // Reads still go out, the ping of the device included.
        dev.sensor_dpi(0).unwrap();
        dev.protocol_version().unwrap();
        let reports = written.lock().unwrap()[before..].to_vec();
        assert!(reports.iter().filter(|r| r[2] != 0).all(|r| is_read_call(
            FEATURES[r[2] as usize],
            r[3] >> 4,
            &r[4..]
        )));
        let log = crate::writes::test::entries_of("hidpp read-only test");
        assert_eq!(log.len(), 2);
        assert_eq!(log[0].kind, "HID++ 0x2201 function 3");
        assert!(log.iter().all(|e| e.result == crate::writes::REFUSED));
    }

    #[test]
    fn the_battery_is_read_in_read_only_mode() {
        // The slow battery read of the warnings (logitech.rs, mouse.rs) only reads: it goes on.
        const FEATURES: &[u16] = &[feature::ROOT, feature::UNIFIED_BATTERY];
        let fake = fake_mouse(FEATURES, |_, _| vec![55, 0x04, 0x00, 0x00]);
        let mut dev = HidppDevice::new(fake, models::WIRED_INDEX, false).unwrap();
        dev.set_label("hidpp battery read-only test".into());
        let _read_only = crate::writes::test::read_only_mode();
        let battery = dev.battery().unwrap().expect("a battery");
        assert_eq!(battery.percent, 55);
        assert!(crate::writes::test::entries_of("hidpp battery read-only test").is_empty(), "no write, none refused");
    }

    /// The reports `write_sector` sends for a sector of `size` bytes, after the feature lookup.
    fn sector_write_reports(size: usize) -> Vec<Vec<u8>> {
        const FEATURES: &[u16] = &[feature::ROOT, feature::ONBOARD_PROFILES];
        let fake = fake_mouse(FEATURES, |_, _| vec![]);
        let written = fake.written.clone();
        let mut dev = HidppDevice::new(fake, models::WIRED_INDEX, false).unwrap();
        let info = OnboardInfo {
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
        let mut data: Vec<u8> = (0..size).map(|i| i as u8).collect();
        profile::write_crc(&mut data);
        dev.write_sector(3, &data, &info).unwrap();
        let reports = written.lock().unwrap();
        reports.iter().filter(|r| r[2] == 1).cloned().collect()
    }

    /// A report to feature index 1 (onboard profiles) of the fake mouse.
    fn onboard_report(function: u8, params: &[u8]) -> Vec<u8> {
        let mut report = vec![0u8; LONG_LEN];
        report[..4].copy_from_slice(&[REPORT_LONG, models::WIRED_INDEX, 1, (function << 4) | SOFTWARE_ID]);
        report[4..4 + params.len()].copy_from_slice(params);
        report
    }

    #[test]
    fn a_256_byte_sector_is_written_in_sixteen_full_blocks() {
        let mut data: Vec<u8> = (0..256).map(|i| i as u8).collect();
        profile::write_crc(&mut data);
        let mut expected = vec![onboard_report(6, &[0, 3, 0, 0, 0x01, 0x00])];
        expected.extend(data.chunks(16).map(|block| onboard_report(7, block)));
        expected.push(onboard_report(8, &[]));
        assert_eq!(sector_write_reports(256), expected);
    }

    /// Some mice report 255-byte sectors (issue #20): 255 bytes are announced, and the last
    /// of the 16 blocks carries 15 of them.
    #[test]
    fn a_255_byte_sector_ends_with_a_shorter_block() {
        let reports = sector_write_reports(255);
        assert_eq!(reports.len(), 18);
        assert_eq!(reports[0], onboard_report(6, &[0, 3, 0, 0, 0x00, 0xFF]));
        let mut data: Vec<u8> = (0..255).map(|i| i as u8).collect();
        profile::write_crc(&mut data);
        let sent: Vec<u8> = reports[1..17].iter().flat_map(|r| r[4..20].to_vec()).collect();
        assert_eq!(sent[..255], data[..]);
        assert_eq!(sent[255], 0, "padding after the announced length");
        assert_eq!(reports[17], onboard_report(8, &[]));
    }

    #[test]
    fn read_only_devices_cannot_change_anything() {
        let writes = [
            (feature::BATTERY_STATUS, 2),
            (feature::BATTERY_VOLTAGE, 1),
            (feature::UNIFIED_BATTERY, 2),
            (feature::ADJUSTABLE_DPI, 3),
            (feature::COLOR_LED_EFFECTS, 3),
            (feature::ONBOARD_PROFILES, 1),
            (feature::ONBOARD_PROFILES, 3),
            (feature::ONBOARD_PROFILES, 6),
            (feature::ONBOARD_PROFILES, 7),
            (feature::ONBOARD_PROFILES, 8),
            (feature::ONBOARD_PROFILES, 0x0C),
        ];
        for (feature, function) in writes {
            assert!(!is_read_call(feature, function, &[]), "{feature:#06x}/{function}");
        }
        assert!(READ_ONLY_CALLS.iter().all(|(feature, _)| ALLOWED_FEATURES.contains(feature)));
        assert!(READ_ONLY_GETS.iter().all(|(feature, _)| ALLOWED_FEATURES.contains(feature)));
    }

    #[test]
    fn of_the_lighting_features_a_read_only_device_gets_only_the_reads() {
        use feature::{BRIGHTNESS_CONTROL, PER_KEY_LIGHTING_V2, RGB_EFFECTS};
        // 0x8040: brightness and on/off are set by functions 2 and 4.
        assert!(!is_read_call(BRIGHTNESS_CONTROL, 2, &[0, 50]));
        assert!(!is_read_call(BRIGHTNESS_CONTROL, 4, &[1]));
        // 0x8071: the effect (1, 2), sync (6), power mode (8, 9) and anything past them.
        for function in [1, 2, 4, 6, 8, 9, 0x0E] {
            assert!(!is_read_call(RGB_EFFECTS, function, &[0]), "0x8071/{function}");
        }
        // Functions 3, 5 and 7 read with a first byte 0, and change with anything else.
        for function in [3, 5, 7] {
            assert!(is_read_call(RGB_EFFECTS, function, &[0, 0, 1]), "0x8071/{function} get");
            assert!(is_read_call(RGB_EFFECTS, function, &[]), "0x8071/{function} get, no params");
            assert!(!is_read_call(RGB_EFFECTS, function, &[1, 3, 4]), "0x8071/{function} set");
        }
        // 0x8081: only the list of keys; every function after 0 sets colours.
        for function in 1..=7 {
            assert!(!is_read_call(PER_KEY_LIGHTING_V2, function, &[0]), "0x8081/{function}");
        }
        // With RAM changes allowed, what stays after a power cycle is still refused.
        assert!(is_memory_write(RGB_EFFECTS, 3, &[1, 0, 1]));
        assert!(is_memory_write(RGB_EFFECTS, 7, &[1, 0, 0]));
        assert!(!is_memory_write(RGB_EFFECTS, 3, &[0, 0, 1]));
    }

    #[test]
    fn access_decides_what_reaches_the_device() {
        let sent = Arc::new(Mutex::new(Vec::new()));
        let log = sent.clone();
        let fake = FakeDevice::new(move |request| {
            log.lock().unwrap().push((request[2], request[3] >> 4));
            // IRoot: HID++ 4.2, and every feature at index 1.
            match (request[2], request[3] >> 4) {
                (0, 1) => vec![reply(request, &[4, 2, request[6]])],
                (0, _) => vec![reply(request, &[1])],
                _ => vec![reply(request, &[])],
            }
        });
        let mut dev = HidppDevice::new(fake, models::WIRED_INDEX, true).unwrap();
        let info = OnboardInfo {
            memory_model: 1,
            profile_format: 2,
            macro_format: 1,
            profile_count: 5,
            rom_profile_count: 5,
            button_count: 11,
            sector_count: 16,
            sector_size: 256,
            has_gshift: false,
            has_dpi_shift: false,
        };
        let mut sector = vec![0u8; 256];
        profile::write_crc(&mut sector);
        let sent_calls = |sent: &Arc<Mutex<Vec<(u8, u8)>>>| sent.lock().unwrap().iter().filter(|c| c.0 != 0).count();

        // Read-only: neither a RAM change nor a memory write leaves PeriHub.
        assert!(dev.set_active_profile(false, 2).is_err());
        assert!(dev.write_sector(1, &sector, &info).is_err());
        assert_eq!(sent_calls(&sent), 0);

        // RAM: the profile is switched, the memory is not written.
        dev.grant(Access::Ram);
        dev.set_active_profile(false, 2).unwrap();
        assert!(dev.write_sector(1, &sector, &info).is_err());
        assert_eq!(sent_calls(&sent), 1);

        dev.grant(Access::Full);
        dev.write_sector(1, &sector, &info).unwrap();
        assert_eq!(sent_calls(&sent), 1 + 1 + 16 + 1);
    }

    #[test]
    fn host_mode_sends_only_what_drives_the_lights_in_ram() {
        use feature::{BRIGHTNESS_CONTROL, PER_KEY_LIGHTING_V2, PROFILE_MANAGEMENT, RGB_EFFECTS};
        let mut effect = vec![0u8, 1, 0xFF, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        effect.push(1);
        let sent = [
            (BRIGHTNESS_CONTROL, 2, vec![0, 50]),
            (PROFILE_MANAGEMENT, 6, vec![5]),
            (PROFILE_MANAGEMENT, 6, vec![3]),
            (RGB_EFFECTS, 5, vec![1, 3, 6]),
            (RGB_EFFECTS, 5, vec![1, 0, 0]),
            (RGB_EFFECTS, 1, effect.clone()),
            (RGB_EFFECTS, 8, vec![1, 3, 0]),
            (RGB_EFFECTS, 8, vec![1, 1, 0]),
            (PER_KEY_LIGHTING_V2, 1, vec![4, 0xFF, 0, 0]),
            (PER_KEY_LIGHTING_V2, 5, vec![4, 10, 0xFF, 0, 0]),
            (PER_KEY_LIGHTING_V2, 6, vec![0xFF, 0, 0, 4, 5]),
            (PER_KEY_LIGHTING_V2, 7, vec![0]),
            // A keyboard with onboard profiles (the G915): host mode and back, its G keys, its M and MR lights.
            (feature::ONBOARD_PROFILES, 1, vec![2]),
            (feature::ONBOARD_PROFILES, 1, vec![1]),
            (feature::GKEY, 2, vec![1]),
            (feature::GKEY, 2, vec![0]),
            (feature::MKEYS, 1, vec![4]),
            (feature::MR, 0, vec![1]),
        ];
        for (feature, function, params) in &sent {
            assert!(is_host_call(*feature, *function, params), "{feature:#06x}/{function} {params:02x?}");
        }
        let mut kept = effect.clone();
        *kept.last_mut().unwrap() = 2;
        let refused = [
            // Kept in the keyboard's memory: the effect with another persistence, the startup and
            // shutdown effects, the timers, the end of a frame that is saved.
            (RGB_EFFECTS, 1, kept),
            (RGB_EFFECTS, 1, effect[..12].to_vec()),
            (RGB_EFFECTS, 3, vec![1, 0, 1, 1]),
            (RGB_EFFECTS, 7, vec![1, 0, 0, 0, 60, 1, 0x0E]),
            (PER_KEY_LIGHTING_V2, 7, vec![1]),
            // Other modes, and the power-off that takes the keyboard offline.
            (RGB_EFFECTS, 5, vec![1, 1, 0]),
            (RGB_EFFECTS, 8, vec![1, 2, 0]),
            (RGB_EFFECTS, 9, vec![1]),
            (PROFILE_MANAGEMENT, 6, vec![1]),
            (PROFILE_MANAGEMENT, 6, vec![2]),
            (PROFILE_MANAGEMENT, 6, vec![4]),
            // Profile files, key tables, game mode: never.
            (PROFILE_MANAGEMENT, 1, vec![0]),
            (PROFILE_MANAGEMENT, 4, vec![0]),
            (PROFILE_MANAGEMENT, 0x0D, vec![0]),
            (feature::FULL_KEY_CUSTOMIZATION, 1, vec![1]),
            (feature::DISABLE_CONTROLS, 0, vec![]),
            (feature::DISABLE_CONTROLS, 0, vec![0, 0, 0, 0, 0, 0, 0, 0, 8]),
            (feature::DISABLE_CONTROLS, 1, vec![1]),
            (feature::LOGI_MODIFIERS, 1, vec![1]),
            (feature::CONTROL_LIST, 2, vec![1]),
            (feature::ONBOARD_PROFILES, 6, vec![0]),
            (feature::ADJUSTABLE_DPI, 3, vec![0, 3, 0x20]),
            // Onboard profiles: no other mode, no profile switch, no memory write; no other G key or MR value.
            (feature::ONBOARD_PROFILES, 1, vec![3]),
            (feature::ONBOARD_PROFILES, 3, vec![0, 1]),
            (feature::ONBOARD_PROFILES, 6, vec![0, 1, 0, 0, 0, 0xFF]),
            (feature::GKEY, 2, vec![2]),
            (feature::MR, 0, vec![2]),
        ];
        for (feature, function, params) in &refused {
            assert!(
                !is_host_call(*feature, *function, params) && !is_read_call(*feature, *function, params),
                "{feature:#06x}/{function} {params:02x?}"
            );
        }
        // And none of the new keyboard features changes anything with RAM access.
        for (feature, function, params) in &refused[11..18] {
            assert!(is_memory_write(*feature, *function, params), "{feature:#06x}/{function}");
        }
    }

    /// What a simulated device got: feature index, function and the first parameters.
    type Sent = Arc<Mutex<Vec<(u8, u8, Vec<u8>)>>>;

    /// A keyboard in slot 1 with 0x8071 at index 1 and 0x8101 at index 2; it answers every call.
    fn host_keyboard(events_with_reply: Vec<Vec<u8>>) -> (FakeDevice, Sent) {
        let sent = Arc::new(Mutex::new(Vec::new()));
        let log = sent.clone();
        let mut extra = Some(events_with_reply);
        let fake = FakeDevice::new(move |request| {
            match (request[2], request[3] >> 4) {
                (0, 1) => return vec![reply(request, &[4, 2, request[6]])],
                (0, 0) => {
                    let id = u16::from_be_bytes([request[4], request[5]]);
                    let index = match id {
                        feature::RGB_EFFECTS => 1,
                        feature::PROFILE_MANAGEMENT => 2,
                        _ => 0,
                    };
                    return vec![reply(request, &[index])];
                }
                _ => {}
            }
            log.lock().unwrap().push((request[2], request[3] >> 4, request[4..8].to_vec()));
            // The first call gets the events before its reply, as a keyboard sends them.
            let mut out = extra.take().unwrap_or_default();
            out.push(reply(request, &[request[4]]));
            out
        });
        (fake, sent)
    }

    fn event_report(index: u8, event: u8, data: &[u8]) -> Vec<u8> {
        let mut report = vec![0u8; LONG_LEN];
        report[0] = REPORT_LONG;
        report[1] = 1;
        report[2] = index;
        report[3] = event << 4;
        report[4..4 + data.len()].copy_from_slice(data);
        report
    }

    #[test]
    fn host_access_refuses_the_rest_before_anything_is_sent() {
        let (fake, sent) = host_keyboard(Vec::new());
        let mut dev = HidppDevice::behind_receiver(fake, None, 1, true).unwrap();
        assert!(dev.call(feature::RGB_EFFECTS, 5, &[1, 3, 6]).is_err(), "read-only first");
        dev.grant(Access::Host);
        dev.call(feature::RGB_EFFECTS, 5, &[1, 3, 6]).unwrap();
        dev.call(feature::PROFILE_MANAGEMENT, 6, &[5]).unwrap();
        assert!(dev.call(feature::RGB_EFFECTS, 7, &[1, 0, 0, 0, 60]).is_err());
        assert!(dev.call(feature::RGB_EFFECTS, 9, &[1]).is_err());
        assert!(dev.call(feature::PROFILE_MANAGEMENT, 6, &[1]).is_err());
        dev.call(feature::RGB_EFFECTS, 5, &[0]).unwrap();
        let calls: Vec<(u8, u8, u8)> = sent.lock().unwrap().iter().map(|(i, f, p)| (*i, *f, p[0])).collect();
        assert_eq!(calls, [(1, 5, 1), (2, 6, 5), (1, 5, 0)]);
    }

    #[test]
    fn the_settings_a_keyboard_keeps_go_through_only_with_keep_access() {
        let startup_on = [1, 0, 1, 1, 0xFF, 0, 0x81, 0x80, 0xAA, 0xFF];
        let timers = [1, 0, 0, 0x02, 0x58, 0x03, 0x84];
        for (function, params) in [(3, &startup_on[..]), (7, &timers[..])] {
            assert!(is_keep_call(feature::RGB_EFFECTS, function, params));
            assert!(!is_host_call(feature::RGB_EFFECTS, function, params), "host mode never keeps anything");
            assert!(is_memory_write(feature::RGB_EFFECTS, function, params), "no RAM access either");
        }
        // Only the startup (0x0001) and shutdown (0x0040) effects, on or off, with all ten bytes; only
        // timers with no flags; no other function.
        let mut shutdown = startup_on;
        shutdown[2] = 0x40;
        assert!(is_keep_call(feature::RGB_EFFECTS, 3, &shutdown));
        for refused in [
            (3, vec![1, 0, 0x20, 1, 30, 0, 0, 0, 0, 0]),
            (3, vec![1, 0, 0x02, 1, 0, 0, 0, 0, 0, 0]),
            (3, vec![1, 0, 1, 3, 0, 0, 0, 0, 0, 0]),
            (3, vec![1, 0, 1, 1]),
            (3, vec![0, 0, 1, 1, 0, 0, 0, 0, 0, 0]),
            (7, vec![1, 0, 1, 0, 60, 1, 0x0E]),
            (7, vec![1, 0, 0, 0, 60]),
            (9, vec![1]),
            (5, vec![1, 3, 6]),
        ] {
            assert!(!is_keep_call(feature::RGB_EFFECTS, refused.0, &refused.1), "{refused:?}");
        }
        let (fake, sent) = host_keyboard(Vec::new());
        let mut dev = HidppDevice::behind_receiver(fake, None, 1, true).unwrap();
        for access in [Access::ReadOnly, Access::Ram, Access::Host] {
            dev.grant(access);
            assert!(dev.call(feature::RGB_EFFECTS, 3, &startup_on).is_err(), "{access:?}");
            assert!(dev.call(feature::RGB_EFFECTS, 7, &timers).is_err(), "{access:?}");
        }
        dev.grant(Access::HostKeep);
        dev.call(feature::RGB_EFFECTS, 3, &startup_on).unwrap();
        dev.call(feature::RGB_EFFECTS, 7, &timers).unwrap();
        dev.call(feature::RGB_EFFECTS, 5, &[1, 3, 6]).unwrap();
        assert!(dev.call(feature::RGB_EFFECTS, 9, &[1]).is_err());
        assert!(dev.call(feature::RGB_EFFECTS, 3, &[1, 0, 0x20, 1, 30, 0, 0, 0, 0, 0]).is_err());
        assert!(dev.call(feature::PROFILE_MANAGEMENT, 6, &[1]).is_err());
        assert_eq!(sent.lock().unwrap().len(), 3);
    }

    #[test]
    fn events_that_come_during_a_call_are_kept_for_later() {
        // Idle (0x8071 event 1, byte 0 = 0) before the reply, a receiver notification (0x41) and an
        // event of a feature PeriHub never asked for (index 5): only the first is given back.
        let (fake, _) =
            host_keyboard(vec![event_report(1, 1, &[0]), event_report(0x41, 0, &[0x10]), event_report(5, 0, &[7])]);
        let mut dev = HidppDevice::behind_receiver(fake, None, 1, true).unwrap();
        let reply = dev.call(feature::RGB_EFFECTS, 5, &[0]).unwrap();
        assert_eq!(reply[0], 0, "the reply, not the event");
        let events = dev.events(0).unwrap();
        assert_eq!(events.len(), 1, "{events:?}");
        assert_eq!((events[0].feature, events[0].event, events[0].data[0]), (feature::RGB_EFFECTS, 1, 0));
        assert!(dev.events(0).unwrap().is_empty(), "given once");
    }

    #[test]
    fn notifications_with_software_id_f_on_the_feature_asked_are_no_reply_and_no_event() {
        // A G915 (issue #157) sends reports "11 01 0b 6f ..." of feature index 0x0b (0x8081, the one PeriHub asks
        // about at that moment) with software id 0xf, between its replies: they are neither the reply (software id
        // 0xb) nor an event (software id 0), and the reply behind them is still found.
        let note = |function: u8, data: &[u8]| {
            let mut report = event_report(1, function, data);
            report[3] |= 0x0F;
            report
        };
        let (fake, _) =
            host_keyboard(vec![note(6, &[0xa1, 0x26, 0x46, 0x29]), note(1, &[0xb8, 0xd2, 0x99, 0xff]), note(7, &[])]);
        let mut dev = HidppDevice::behind_receiver(fake, None, 1, true).unwrap();
        let reply = dev.call(feature::RGB_EFFECTS, 5, &[0]).unwrap();
        assert_eq!(reply[0], 0, "the reply, not a notification");
        assert!(dev.events(0).unwrap().is_empty(), "software id f is no event");
    }

    /// Issue #124: what waits on a receiver's connection is read without sending anything, the receiver's
    /// notifications about the device's radio link are told apart from the device's events, and the index of the
    /// wireless status feature is taken from the feature list, which is read anyway.
    #[test]
    fn waiting_reports_are_read_without_sending_anything() {
        let fake = FakeDevice::new(|request| {
            let payload: Vec<u8> = match (request[2], request[3] >> 4) {
                (0, 1) => vec![4, 2, request[6]],
                (0, 0) => vec![u8::from(u16::from_be_bytes([request[4], request[5]]) == feature::FEATURE_SET)],
                (1, 0) => vec![2],
                (1, 1) if request[4] == 1 => vec![0x00, 0x01, 0, 0],
                (1, 1) => vec![0x1D, 0x4B, 0, 0],
                _ => return vec![],
            };
            vec![reply(request, &payload)]
        });
        let pending = fake.pending.clone();
        let written = fake.written.clone();
        let mut dev = HidppDevice::behind_receiver(fake, None, 1, true).unwrap();
        let ids: Vec<u16> = dev.feature_table().unwrap().iter().map(|f| f.id).collect();
        assert_eq!(ids, [feature::FEATURE_SET, WIRELESS_DEVICE_STATUS]);
        assert_eq!(dev.status_index, Some(2));

        let link = |flags: u8| vec![REPORT_SHORT, 1, RECEIVER_LINK_NOTIFICATION, 0x0C, flags, 0x7F, 0x40];
        assert_eq!(dev.link_notification(&link(0x00)), Some(true));
        assert_eq!(dev.link_notification(&link(0x40)), Some(false));
        let mut other_slot = link(0x00);
        other_slot[1] = 2;
        assert_eq!(dev.link_notification(&other_slot), None);
        assert_eq!(dev.link_notification(&event_report(2, 0, &[1, 1, 1])), None);

        let sent = written.lock().unwrap().len();
        pending.lock().unwrap().extend([link(0x40), link(0x00), event_report(2, 0, &[1, 1, 1])]);
        dev.note_waiting_reports().unwrap();
        assert!(pending.lock().unwrap().is_empty(), "everything waiting was read");
        assert_eq!(written.lock().unwrap().len(), sent, "nothing was sent");
        assert_eq!(dev.events.len(), 1, "the wireless status event is kept as an event");

        // On its cable there is no receiver to hear from: nothing is read.
        let cable = FakeDevice::new(|request| vec![reply(request, &[4, 2, request[6]])]);
        let cable_pending = cable.pending.clone();
        let mut dev = HidppDevice::new(cable, models::WIRED_INDEX, true).unwrap();
        cable_pending.lock().unwrap().push_back(link(0x40));
        dev.note_waiting_reports().unwrap();
        assert_eq!(cable_pending.lock().unwrap().len(), 1);
    }

    #[test]
    fn events_waiting_on_the_connection_are_read() {
        let (fake, _) = host_keyboard(Vec::new());
        let pending = fake.pending.clone();
        let mut dev = HidppDevice::behind_receiver(fake, None, 1, true).unwrap();
        dev.call(feature::RGB_EFFECTS, 5, &[0]).unwrap();
        assert!(dev.events(0).unwrap().is_empty());
        // In use again (byte 0 = 1), sent on its own after the call; then a short report.
        pending.lock().unwrap().push_back(event_report(1, 1, &[1]));
        pending.lock().unwrap().push_back(vec![REPORT_SHORT, 1, 1, 0x10, 0, 0, 0]);
        let events = dev.events(0).unwrap();
        let read: Vec<(u16, u8, u8)> = events.iter().map(|e| (e.feature, e.event, e.data[0])).collect();
        assert_eq!(read, [(feature::RGB_EFFECTS, 1, 1), (feature::RGB_EFFECTS, 1, 0)]);
    }

    /// The error hidapi gives on Windows for a write the system did not finish in time (issues #40 and #156).
    fn write_stall() -> Error {
        Error::Hid(hidapi::HidError::HidApiError {
            message: "hid_write/WaitForSingleObject: (0x000003E5) Overlapped I/O operation is in progress.".into(),
        })
    }

    /// A connection whose next `stalls` writes the system leaves pending. Every write tried is kept in `tried`.
    struct Stalling {
        inner: FakeDevice,
        stalls: Arc<std::sync::atomic::AtomicUsize>,
        tried: Arc<Mutex<Vec<Vec<u8>>>>,
    }

    impl Transport for Stalling {
        fn write(&self, data: &[u8]) -> Result<()> {
            use std::sync::atomic::Ordering;
            self.tried.lock().unwrap().push(data.to_vec());
            if self.stalls.load(Ordering::SeqCst) > 0 {
                self.stalls.fetch_sub(1, Ordering::SeqCst);
                return Err(write_stall());
            }
            self.inner.write(data)
        }

        fn read_timeout(&self, buf: &mut [u8], millis: i32) -> Result<usize> {
            self.inner.read_timeout(buf, millis)
        }
    }

    /// A mouse with 0x8100 at index 1 on a connection that may stall, and how many times it was opened again.
    #[allow(clippy::type_complexity)]
    fn stalling_mouse(
        reopens: bool,
    ) -> (HidppDevice, Arc<std::sync::atomic::AtomicUsize>, Arc<Mutex<Vec<Vec<u8>>>>, Arc<std::sync::atomic::AtomicUsize>)
    {
        const FEATURES: &[u16] = &[feature::ROOT, feature::ONBOARD_PROFILES];
        let stalls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let tried = Arc::new(Mutex::new(Vec::new()));
        let opened = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let connection = {
            let (stalls, tried) = (stalls.clone(), tried.clone());
            move || Stalling {
                inner: fake_mouse(FEATURES, |_, _| vec![2]),
                stalls: stalls.clone(),
                tried: tried.clone(),
            }
        };
        let mut dev = HidppDevice::new(connection(), models::WIRED_INDEX, false).unwrap();
        if reopens {
            let opened = opened.clone();
            dev.reopen_with(Box::new(move || {
                opened.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                Ok(Box::new(connection()) as Box<dyn Transport>)
            }));
        }
        // The feature index is known before anything stalls.
        assert_eq!(dev.active_dpi_index().unwrap(), 2);
        tried.lock().unwrap().clear();
        (dev, stalls, tried, opened)
    }

    #[test]
    fn a_read_whose_write_stays_pending_is_sent_again_on_a_new_connection() {
        use std::sync::atomic::Ordering;
        let (mut dev, stalls, tried, opened) = stalling_mouse(true);
        stalls.store(1, Ordering::SeqCst);
        assert_eq!(dev.active_dpi_index().unwrap(), 2, "answered on the new connection");
        assert_eq!(opened.load(Ordering::SeqCst), 1);
        let tried = tried.lock().unwrap();
        assert_eq!(tried.len(), 2, "the same read twice");
        assert_eq!(tried[0], tried[1]);
        assert_eq!(dev.changes(), 0, "a read changes nothing");
    }

    #[test]
    fn a_change_whose_write_stays_pending_is_not_sent_twice() {
        use std::sync::atomic::Ordering;
        let (mut dev, stalls, tried, opened) = stalling_mouse(true);
        dev.grant(Access::Ram);
        stalls.store(1, Ordering::SeqCst);
        // It may have reached the mouse after all: the mouse counts as busy, the connection stays.
        assert!(matches!(dev.set_active_dpi_index(1), Err(Error::Timeout)));
        assert_eq!(opened.load(Ordering::SeqCst), 1);
        assert_eq!(tried.lock().unwrap().len(), 1);
        assert_eq!(dev.changes(), 1, "counted, since it may have changed the mouse");
        // The new connection works.
        dev.set_active_dpi_index(1).unwrap();
        assert_eq!(dev.active_dpi_index().unwrap(), 2);
    }

    #[test]
    fn a_device_that_stays_stalled_is_busy_not_gone() {
        use std::sync::atomic::Ordering;
        let (mut dev, stalls, _, opened) = stalling_mouse(true);
        stalls.store(2, Ordering::SeqCst);
        assert!(matches!(dev.active_dpi_index(), Err(Error::Timeout)));
        assert_eq!(opened.load(Ordering::SeqCst), 2, "each pending write is cancelled by closing its connection");
        assert_eq!(dev.active_dpi_index().unwrap(), 2);
    }

    #[test]
    fn without_a_way_to_open_it_again_a_stalled_write_is_a_hid_error() {
        use std::sync::atomic::Ordering;
        let (mut dev, stalls, tried, _) = stalling_mouse(false);
        stalls.store(1, Ordering::SeqCst);
        let error = dev.active_dpi_index().unwrap_err();
        assert!(error.is_write_stall(), "{error}");
        assert_eq!(tried.lock().unwrap().len(), 1);
    }

    /// Issue #124: requests from two connections to the same receiver (the mouse's thread and another one)
    /// never go out over each other: each waits for the answer to the other's before it writes.
    #[test]
    fn connections_sharing_a_receiver_take_turns() {
        use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

        /// Notes a write that goes out while another request on the receiver still waits for its answer.
        struct Watched {
            inner: FakeDevice,
            waiting: Arc<AtomicBool>,
            overlaps: Arc<AtomicUsize>,
        }

        impl Transport for Watched {
            fn write(&self, data: &[u8]) -> Result<()> {
                if self.waiting.swap(true, Ordering::SeqCst) {
                    self.overlaps.fetch_add(1, Ordering::SeqCst);
                }
                std::thread::sleep(Duration::from_millis(2));
                self.inner.write(data)
            }

            fn read_timeout(&self, buf: &mut [u8], millis: i32) -> Result<usize> {
                let n = self.inner.read_timeout(buf, millis)?;
                if n > 0 {
                    self.waiting.store(false, Ordering::SeqCst);
                }
                Ok(n)
            }
        }

        let waiting = Arc::new(AtomicBool::new(false));
        let overlaps = Arc::new(AtomicUsize::new(0));
        let bus = receiver::Bus::default();
        let threads: Vec<_> = [1u8, 2]
            .into_iter()
            .map(|slot| {
                let link = Watched {
                    inner: fake_mouse(&[feature::ROOT], |_, _| Vec::new()),
                    waiting: waiting.clone(),
                    overlaps: overlaps.clone(),
                };
                let mut dev = HidppDevice::behind_receiver_on(bus.clone(), link, None, slot, true).unwrap();
                std::thread::spawn(move || {
                    for _ in 0..30 {
                        dev.protocol_version().unwrap();
                    }
                })
            })
            .collect();
        for thread in threads {
            thread.join().unwrap();
        }
        assert_eq!(overlaps.load(Ordering::SeqCst), 0, "a request went out while another waited for its answer");
    }

    /// Issue #124: when the device last answered is kept (a mouse the receiver says is unreachable did not
    /// answer), and every request gets a line in the log only while asked to.
    #[test]
    fn the_last_answer_is_kept_and_requests_are_traced_only_while_asked() {
        use std::sync::atomic::{AtomicBool, Ordering};

        let gone = Arc::new(AtomicBool::new(false));
        let away = gone.clone();
        let fake = FakeDevice::new(move |request| {
            if away.load(Ordering::SeqCst) {
                vec![receiver_error(request, 0x09)]
            } else {
                vec![reply(request, &[4, 2, request[6]])]
            }
        });
        let mut dev = HidppDevice::behind_receiver(fake, None, 1, true).unwrap();
        let answered = dev.since_last_answer().expect("it answered while it was opened");
        assert!(answered < Duration::from_secs(5));
        assert_eq!(dev.feature_at(0), "0x0000");
        assert_eq!(dev.feature_at(7), "index 7", "a feature PeriHub did not look up");

        assert!(!dev.tracing_requests());
        dev.trace_requests_for(Duration::from_secs(10));
        assert!(dev.tracing_requests());
        dev.protocol_version().unwrap();

        std::thread::sleep(Duration::from_millis(20));
        gone.store(true, Ordering::SeqCst);
        assert!(matches!(dev.protocol_version(), Err(Error::Unreachable)));
        assert!(dev.since_last_answer().unwrap() >= Duration::from_millis(20), "no answer is no answer");

        dev.trace_requests_for(Duration::ZERO);
        assert!(!dev.tracing_requests());
    }
}
