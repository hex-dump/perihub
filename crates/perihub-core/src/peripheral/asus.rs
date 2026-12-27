//! ASUS ROG and TUF mice. The protocol is in `docs/protocols/asus-rog.md`. The table below comes
//! from libratbag's `data/devices/asus-*.device` (MIT, see `THIRD-PARTY-NOTICES.md`), and each
//! mouse's interface from OpenRGB's detector (a fact, no code); the mice libratbag has no file for take their figures
//! from G-Helper's mouse models (GPL-3.0, facts only, no code). The TUF Gaming Mini WL Mouse Miku (`0b05:1c57`) was
//! tried on real hardware in issue #509; every other model is untested with PeriHub.

use std::time::Duration;

use super::task::Driver;
use super::{
    ButtonView, Choice, Command, DpiLimits, Effect, Io, Kind, Led, LedLimits, Limits, Model, Protocol, Reading,
    Settings,
};
use crate::color::Rgb;
use crate::error::{Error, Result};

pub const VENDOR: u16 = 0x0B05;
const PACKET: usize = 64;
const TIMEOUT: Duration = Duration::from_millis(1000);
/// The vendor collection the commands go to.
const USAGE_PAGE: u16 = 0xFF01;

pub const DOUBLE_DPI: u16 = 1 << 0;
pub const STRIX_PROFILE: u16 = 1 << 1;
/// The DPI is shown, never changed: the sources disagree on whether this mouse stores half the DPI.
pub const DPI_UNSETTLED: u16 = 1 << 2;
pub const RAW_BRIGHTNESS: u16 = 1 << 3;
pub const SEPARATE_XY_DPI: u16 = 1 << 4;
pub const SEPARATE_LEDS: u16 = 1 << 5;
pub const BUTTONS_SECONDARY: u16 = 1 << 6;
/// Only read: the sources disagree on how many DPI levels the mouse holds, which places every other setting.
pub const LAYOUT_UNSETTLED: u16 = 1 << 7;
pub const LED_V2: u16 = 1 << 8;
pub const SETTINGS_V2: u16 = 1 << 9;
/// Each DPI preset carries a 3-byte RGB indicator colour in `51 31` bytes 6–8: PeriHub does not
/// write DPI on these mice yet so it does not blank those indicator colours.
pub const DPI_COLORS: u16 = 1 << 10;
/// Wireless battery query (`12 07`): byte 4 is 0–100 %, byte 9 > 0 while charging.
pub const BATTERY_PCT: u16 = 1 << 11;
/// Wireless battery query (`12 07`): byte 4 is 0–4 (× 25 %), byte 9 > 0 while charging.
pub const BATTERY_STEPS: u16 = 1 << 12;
/// LED brightness uses a 0–255 scale in `12 03` and `51 28`, scaled to 0–100 % in PeriHub.
pub const BRIGHTNESS_255: u16 = 1 << 13;

/// The quirks of the mice whose DPI PeriHub never writes.
const DPI_NOT_CHANGED: u16 = DPI_COLORS | DPI_UNSETTLED | LAYOUT_UNSETTLED;

const GET_PROFILE: [u8; 2] = [0x12, 0x00];
const GET_LEDS: [u8; 2] = [0x12, 0x03];
const GET_SETTINGS: [u8; 2] = [0x12, 0x04];
const GET_BUTTONS: [u8; 2] = [0x12, 0x05];
const GET_BATTERY: [u8; 2] = [0x12, 0x07];
const SET_SETTING: [u8; 2] = [0x51, 0x31];
const SET_LED: [u8; 2] = [0x51, 0x28];
const SAVE: [u8; 2] = [0x50, 0x03];
/// The mouse is asleep, away from its receiver, or refuses the request.
const STATUS_ERROR: [u8; 2] = [0xFF, 0xAA];

/// Everything PeriHub may send to an ASUS mouse. Switching profiles (`50 02`), button bindings
/// (`51 21`) and the Omni receiver's identification (`12 12`) are left out on purpose.
pub const COMMANDS: &[Command] = &[
    Command { prefix: &GET_PROFILE, at: 0, effect: Effect::Read, name: "read profile" },
    Command { prefix: &GET_LEDS, at: 0, effect: Effect::Read, name: "read LEDs" },
    Command { prefix: &GET_SETTINGS, at: 0, effect: Effect::Read, name: "read settings" },
    Command { prefix: &GET_BUTTONS, at: 0, effect: Effect::Read, name: "read buttons" },
    Command { prefix: &GET_BATTERY, at: 0, effect: Effect::Read, name: "read battery" },
    Command { prefix: &SET_SETTING, at: 0, effect: Effect::Change, name: "set a setting" },
    Command { prefix: &SET_LED, at: 0, effect: Effect::Change, name: "set an LED" },
    Command { prefix: &SAVE, at: 0, effect: Effect::Save, name: "save to the mouse's memory" },
];

const POLLING_HZ: [u16; 4] = [125, 250, 500, 1000];
const DEBOUNCE_MS: [u16; 8] = [4, 8, 12, 16, 20, 24, 28, 32];
const DEBOUNCE: &str = "debounce";
const SNAPPING: &str = "angle_snapping";

const DEFAULT_MODES: &[(u8, &str)] = &[(0, "Static"), (1, "Breathing"), (2, "Colour cycle")];
/// The Pugio's colour cycle is mode 3 (libratbag `LedModes=ON;BREATHING;ON;CYCLE`).
const PUGIO_MODES: &[(u8, &str)] = &[(0, "Static"), (1, "Breathing"), (3, "Colour cycle")];

/// The buttons, by position in the mouse's binding list, when its file lists none.
const DEFAULT_BUTTONS: &[u8] = &[0xF0, 0xF1, 0xF2, 0xE4, 0xE5, 0xE6, 0xE8, 0xE9];

#[derive(Debug, Clone, Copy)]
pub struct Params {
    pub profiles: u8,
    /// 2 or 4 DPI levels.
    pub dpis: u8,
    pub dpi_min: u16,
    pub dpi_max: u16,
    pub dpi_step: u16,
    pub leds: u8,
    /// Physical buttons, as libratbag counts them.
    pub buttons: u8,
    /// Button code at each position of the first binding group (0: none there).
    pub button_map: &'static [u8],
    /// The second group, on mice with `BUTTONS_SECONDARY`.
    pub button_map2: &'static [u8],
    pub quirks: u16,
    pub modes: &'static [(u8, &'static str)],
}

const fn params(profiles: u8, dpis: u8, range: (u16, u16, u16), leds: u8, buttons: u8, quirks: u16) -> Params {
    Params {
        profiles,
        dpis,
        dpi_min: range.0,
        dpi_max: range.1,
        dpi_step: range.2,
        leds,
        buttons,
        button_map: DEFAULT_BUTTONS,
        button_map2: &[],
        quirks,
        modes: DEFAULT_MODES,
    }
}

const fn mouse(product_ids: &'static [u16], name: &'static str, interface: Option<i32>, p: Params) -> Model {
    Model {
        vendor_id: VENDOR,
        product_ids,
        brand: "ASUS",
        name,
        kind: Kind::Mouse,
        interface,
        usage_page: Some(USAGE_PAGE),
        protocol: Protocol::Asus(p),
    }
}

const fn with_buttons(mut p: Params, map: &'static [u8], map2: &'static [u8]) -> Params {
    p.button_map = map;
    p.button_map2 = map2;
    p
}

/// libratbag's ASUS mice, except the ROG Omni receiver and the mice that use it, then the mice of OpenRGB's list that
/// libratbag does not have, with G-Helper's figures.
pub const MODELS: &[Model] = &[
    mouse(&[0x1816], "ROG GX860 Buzzard", None, params(3, 2, (100, 8200, 100), 0, 10, 0)),
    mouse(&[0x1958], "ROG Chakram Core", Some(0), params(3, 4, (100, 16000, 100), 3, 5, DOUBLE_DPI | STRIX_PROFILE)),
    mouse(
        &[0x18E3, 0x18E5],
        "ROG Chakram",
        Some(0),
        params(3, 4, (100, 16000, 100), 3, 5, DOUBLE_DPI | STRIX_PROFILE | BATTERY_STEPS),
    ),
    mouse(
        &[0x1A18, 0x1A1A],
        "ROG Chakram X",
        Some(0),
        with_buttons(
            params(
                5,
                4,
                (100, 36000, 100),
                3,
                14,
                DOUBLE_DPI
                    | RAW_BRIGHTNESS
                    | SEPARATE_XY_DPI
                    | DPI_COLORS
                    | SEPARATE_LEDS
                    | BUTTONS_SECONDARY
                    | BATTERY_PCT,
            ),
            &[0xF0, 0xF1, 0xF2, 0, 0, 0xE6, 0xE8, 0xE9, 0xD0, 0xD1, 0xD2, 0xD3],
            &[0, 0, 0xEA, 0xEB, 0xEC, 0xED],
        ),
    ),
    mouse(
        &[0x1845],
        "ROG Gladius II",
        Some(2),
        with_buttons(
            params(3, 2, (100, 12000, 100), 3, 9, 0),
            &[0xF0, 0xF1, 0xF2, 0xE4, 0xE5, 0xE6, 0xE7, 0xE8, 0xE9],
            &[],
        ),
    ),
    mouse(&[0x1877], "ROG Gladius II Origin", Some(2), params(3, 2, (100, 12000, 100), 3, 8, DOUBLE_DPI)),
    mouse(&[0x18CD], "ROG Gladius II Origin PNK LTD", Some(2), params(3, 2, (100, 12000, 100), 3, 8, DOUBLE_DPI)),
    mouse(&[0x1A92], "ROG Harpe Wireless", None, params(5, 4, (100, 36000, 50), 1, 5, BATTERY_PCT)),
    // The ROG Gladius III Wireless AimPoint (cable 1a70, 2.4 GHz 1a72) and the ROG Harpe Ace Mini on its cable (1b63;
    // its Omni receiver id is left out like the other Omni mice), facts only, see docs/protocols/asus-rog.md. G-Helper
    // reads their DPI from the X and Y block and sends a colour with each level, so their DPI is not changed, and
    // their brightness goes to 100. The AimPoint has one zone (OpenRGB). The Harpe Ace Mini's lighting is left alone:
    // the sources number its only zone differently. Not tried with PeriHub.
    mouse(
        &[0x1A70, 0x1A72],
        "ROG Gladius III Wireless AimPoint",
        Some(0),
        params(5, 4, (100, 36000, 50), 1, 7, SEPARATE_XY_DPI | DPI_COLORS | RAW_BRIGHTNESS | BATTERY_PCT),
    ),
    mouse(
        &[0x1B63],
        "ROG Harpe Ace Mini",
        Some(0),
        params(5, 4, (100, 42000, 50), 0, 5, SEPARATE_XY_DPI | DPI_COLORS | BATTERY_PCT),
    ),
    mouse(&[0x195C], "ROG Keris", Some(0), params(3, 4, (100, 16000, 100), 2, 8, DOUBLE_DPI)),
    mouse(&[0x1A66, 0x1A68], "ROG Keris Wireless AimPoint", Some(0), params(5, 4, (100, 36000, 50), 1, 7, BATTERY_PCT)),
    mouse(
        &[0x195E, 0x1960],
        "ROG Keris Wireless",
        Some(0),
        params(3, 4, (100, 16000, 100), 2, 8, DOUBLE_DPI | BATTERY_STEPS),
    ),
    mouse(
        &[0x1846],
        "ROG Pugio",
        Some(2),
        Params {
            modes: PUGIO_MODES,
            ..with_buttons(
                params(3, 2, (100, 7200, 100), 3, 10, 0),
                &[0xF0, 0xF1, 0xF2, 0xE4, 0xE5, 0xE6, 0, 0xE8, 0xE9, 0xE1, 0xE2],
                &[],
            )
        },
    ),
    mouse(
        &[0x1979, 0x1977],
        "ROG Spatha X",
        Some(0),
        with_buttons(
            params(5, 4, (100, 19000, 50), 3, 14, BATTERY_PCT),
            &[0xF0, 0xF1, 0xF2, 0xE4, 0xE5, 0xE6, 0xE8, 0xE9, 0xEA, 0xEB, 0xEC, 0xED, 0xEE, 0xEF],
            &[],
        ),
    ),
    mouse(&[0x18B4], "ROG Strix Carry", None, params(3, 2, (100, 7200, 100), 0, 8, STRIX_PROFILE)),
    mouse(&[0x18E1], "ROG Strix Impact II", Some(0), params(3, 4, (200, 6200, 100), 3, 8, 0)),
    mouse(
        &[0x1947, 0x1949],
        "ROG Strix Impact II Wireless",
        Some(0),
        params(3, 4, (100, 16000, 100), 3, 8, BATTERY_STEPS),
    ),
    mouse(&[0x1A88], "ROG Strix Impact III", Some(0), params(3, 4, (100, 12000, 50), 2, 8, LED_V2 | SETTINGS_V2)),
    mouse(&[0x1847], "ROG Strix Impact", Some(2), params(1, 2, (100, 5000, 100), 1, 6, 0)),
    // From OpenRGB's ASUS mouse list (GPL-2.0, facts only: the ids, and the interface of the configuration collection)
    // and G-Helper's mouse models (GPL-3.0, facts only: the number of DPI levels, profiles and lighting zones, the DPI
    // range and step), see docs/protocols/asus-rog.md. libratbag has no file for them. None has been tried with PeriHub:
    // experimental, like every ASUS mouse here.
    //
    // Editions of mice above: the same figures as the mouse they are an edition of (G-Helper makes each a copy of it).
    mouse(&[0x18B1], "ROG Gladius II Origin COD", Some(2), params(3, 2, (100, 12000, 100), 3, 8, DOUBLE_DPI)),
    // libratbag and G-Helper disagree on how the Strix Impact II stores its DPI, so its editions' DPI is not changed.
    mouse(&[0x1956], "ROG Strix Impact II Electro Punk", Some(0), params(3, 4, (200, 6200, 100), 3, 8, DPI_UNSETTLED)),
    mouse(
        &[0x19D2],
        "ROG Strix Impact II Moonlight White",
        Some(0),
        params(3, 4, (200, 6200, 100), 3, 8, DPI_UNSETTLED),
    ),
    // G-Helper makes the Gladius II Core a Strix Impact II with two lighting zones (logo and scroll wheel) and four DPI
    // levels; OpenMouse gives it two levels and says it borrowed the figure from another mouse. Only read.
    mouse(
        &[0x18DD],
        "ROG Gladius II Core",
        Some(0),
        params(3, 4, (100, 6200, 100), 2, 8, DOUBLE_DPI | LAYOUT_UNSETTLED),
    ),
    // G-Helper's own figures. Its DPI step of 50 is libratbag's plain coding; its brightness goes to 100, which
    // PeriHub keeps as it is (RAW_BRIGHTNESS). Cable-only Gladius III (197b); Gladius III Wireless on its cable (197d)
    // and through its receiver (197f). G-Helper asks them for one lighting zone at a time (SEPARATE_LEDS).
    mouse(&[0x197B], "ROG Gladius III", Some(0), params(5, 4, (100, 26000, 50), 3, 8, RAW_BRIGHTNESS | SEPARATE_LEDS)),
    mouse(
        &[0x197D, 0x197F],
        "ROG Gladius III Wireless",
        Some(0),
        params(5, 4, (100, 26000, 50), 3, 8, RAW_BRIGHTNESS | SEPARATE_LEDS | BATTERY_PCT),
    ),
    // G-Helper's figures with a DPI step of 100: it codes a level as (DPI - 100) / 100, which is libratbag's DOUBLE_DPI.
    // On some mice that both describe, libratbag and G-Helper disagree on this, and for these only G-Helper says it:
    // their DPI is shown, not changed, until a test report.
    mouse(
        &[0x18A0],
        "ROG Gladius II Wireless",
        Some(2),
        params(1, 2, (100, 16000, 100), 2, 8, DOUBLE_DPI | DPI_UNSETTLED | BATTERY_STEPS),
    ),
    mouse(
        &[0x1906, 0x1908],
        "ROG Pugio II",
        Some(0),
        params(3, 4, (100, 16000, 100), 3, 8, DOUBLE_DPI | DPI_UNSETTLED | BATTERY_STEPS),
    ),
    mouse(&[0x1910], "TUF Gaming M3", Some(1), params(1, 4, (100, 7000, 100), 1, 8, DOUBLE_DPI | DPI_UNSETTLED)),
    mouse(&[0x1898], "TUF Gaming M5", Some(2), params(3, 2, (100, 6200, 100), 1, 8, DOUBLE_DPI | DPI_UNSETTLED)),
    mouse(&[0x1A9B], "TUF Gaming M3 Gen II", Some(2), params(3, 4, (100, 8000, 100), 1, 8, 0)),
    mouse(&[0x1A03], "TUF Gaming M4 Air", None, params(3, 4, (100, 16000, 100), 0, 6, 0)),
    // Interface 0 (`0xFF01`), 0–255 brightness scaled to 0–100 % (`BRIGHTNESS_255`), `12 04 02` X/Y DPI without
    // per-level colours, and `12 07` battery percentage: from libratbag, G-Helper (issue #5723) and real hardware
    // reports in #509.
    mouse(
        &[0x1C56, 0x1C57],
        "TUF Gaming Mini WL Mouse Miku",
        Some(0),
        params(5, 4, (100, 12000, 100), 1, 8, SEPARATE_XY_DPI | BRIGHTNESS_255 | BATTERY_PCT),
    ),
];

fn button_name(code: u8) -> Option<&'static str> {
    Some(match code {
        0xF0 => "Left",
        0xF1 => "Right",
        0xF2 => "Middle",
        0xE4 | 0xE1 => "Back",
        0xE5 | 0xE2 => "Forward",
        0xE6 => "DPI",
        0xE7 => "DPI target",
        0xE8 => "Wheel up",
        0xE9 => "Wheel down",
        0xEA => "Side button A",
        0xEB => "Side button B",
        0xEC => "Side button C",
        0xED => "Side button D",
        0xEE => "Side button E",
        0xEF => "Side button F",
        0xD0 => "Joystick up",
        0xD1 => "Joystick down",
        0xD2 => "Joystick forward",
        0xD3 => "Joystick back",
        0xD7 => "Joystick axis −Y",
        0xD8 => "Joystick axis +Y",
        0xDA => "Joystick axis −X",
        0xDB => "Joystick axis +X",
        _ => return None,
    })
}

fn action_name(code: u8, kind: u8) -> String {
    match (kind, code) {
        (_, 0xFF) => "Disabled".into(),
        (1, _) => button_name(code).map(str::to_string).unwrap_or_else(|| format!("Button code {code:02x}")),
        (0, 0x04..=0x1D) => format!("Key {}", (b'A' + code - 0x04) as char),
        (0, 0x1E..=0x26) => format!("Key {}", code - 0x1D),
        (0, 0x27) => "Key 0".into(),
        (0, 0x3A..=0x45) => format!("Key F{}", code - 0x39),
        (0, _) => format!("Key code {code:02x}"),
        _ => format!("Action {kind:02x} {code:02x}"),
    }
}

fn u16_at(r: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([r[at], r[at + 1]])
}

fn from_brightness_255(raw: u8) -> u8 {
    ((raw as u16 * 100 + 127) / 255) as u8
}

fn to_brightness_255(pct: u8) -> u8 {
    ((pct.min(100) as u16 * 255 + 50) / 100) as u8
}

fn is_bcd(b: u8) -> bool {
    (b >> 4) <= 9 && (b & 0x0F) <= 9
}

fn bcd_version(bytes: [u8; 3]) -> Option<String> {
    if bytes == [0, 0, 0] || !bytes.into_iter().all(is_bcd) {
        return None;
    }
    Some(format!("{:x}.{:02x}.{:02x}", bytes[2], bytes[1], bytes[0]))
}

/// Parses mouse firmware and optional receiver firmware from a `12 00` reply (`docs/protocols/asus-rog.md`).
fn parse_firmware(profile: &[u8; PACKET]) -> (Option<String>, Option<String>) {
    let primary = if profile[12] == 0xFF && profile[13] == 0xFF {
        bcd_version([profile[14], profile[15], profile[16]])
    } else {
        bcd_version([profile[13], profile[14], profile[15]])
    };
    let lower = if profile[7] == 0 {
        bcd_version([profile[4], profile[5], profile[6]])
    } else if profile[4..=7].iter().all(u8::is_ascii_digit) {
        std::str::from_utf8(&profile[4..=7]).ok().map(str::to_string)
    } else {
        None
    };
    match (primary, lower) {
        (Some(mouse), receiver) => (Some(mouse), receiver),
        (None, Some(mouse)) => (Some(mouse), None),
        (None, None) => (None, None),
    }
}

pub struct Asus {
    p: Params,
    /// LED bytes as last read (mode, brightness, red, green, blue): the brightness of
    /// `RAW_BRIGHTNESS` mice is sent back as it was, its range being unknown.
    led_bytes: Vec<[u8; 5]>,
    /// True when a `SEPARATE_XY_DPI` mouse currently has at least one level with X != Y:
    /// PeriHub refuses to overwrite its DPI so it never flattens the Y axis.
    separate_axes: bool,
}

impl Asus {
    pub fn new(p: Params) -> Self {
        Self { p, led_bytes: Vec::new(), separate_axes: false }
    }

    fn has(&self, quirk: u16) -> bool {
        self.p.quirks & quirk != 0
    }

    fn query(&self, io: &mut Io, command: [u8; 2], arg: u8) -> Result<[u8; PACKET]> {
        let mut request = [0u8; PACKET];
        request[..2].copy_from_slice(&command);
        request[2] = arg;
        let mut reply = [0u8; PACKET];
        io.output_query(&request, &mut reply, TIMEOUT)?;
        if reply[..2] == STATUS_ERROR {
            return Err(Error::Unreachable);
        }
        Ok(reply)
    }

    /// Sends a command that changes something, and checks the mouse did not refuse it.
    fn set(&self, io: &mut Io, command: [u8; 2], bytes: &[(usize, u8)]) -> Result<()> {
        let mut request = [0u8; PACKET];
        request[..2].copy_from_slice(&command);
        for &(at, b) in bytes {
            request[at] = b;
        }
        let mut reply = [0u8; PACKET];
        io.output_query(&request, &mut reply, TIMEOUT)?;
        if reply[..2] == STATUS_ERROR {
            return Err(Error::Protocol("the mouse refused the change".into()));
        }
        Ok(())
    }

    fn dpi_from(&self, raw: u16) -> u32 {
        let dpi = raw as u32 * 50 + 50;
        if self.has(DOUBLE_DPI) { dpi * 2 } else { dpi }
    }

    fn dpi_to(&self, dpi: u16) -> u16 {
        let dpi = if self.has(DOUBLE_DPI) { dpi / 2 } else { dpi };
        (dpi - 50) / 50
    }

    /// The settings answer: DPI levels and the three other fields, by layout.
    fn parse_settings(&self, r: &[u8; PACKET], problems: &mut Vec<String>) -> (Vec<u32>, u16, u16, u16) {
        let n = self.p.dpis as usize;
        let dpi: Vec<u32> = (0..n).map(|i| self.dpi_from(u16_at(r, 4 + 2 * i))).collect();
        let (rate, debounce, snapping) = if self.has(SETTINGS_V2) {
            ((r[12] & 0x07) as u16, r[14] as u16, r[16] as u16)
        } else {
            let at = 4 + 2 * n;
            (u16_at(r, at), u16_at(r, at + 2), u16_at(r, at + 4))
        };
        if rate as usize >= POLLING_HZ.len() {
            problems.push(format!("polling rate index {rate}"));
        }
        if debounce as usize >= DEBOUNCE_MS.len() {
            problems.push(format!("button response index {debounce}"));
        }
        if snapping > 1 {
            problems.push(format!("angle snapping {snapping}"));
        }
        (dpi, rate, debounce, snapping)
    }

    fn led_limits(&self) -> Vec<LedLimits> {
        (0..self.p.leds)
            .map(|i| LedLimits {
                name: format!("LED {}", i + 1),
                modes: self.p.modes.to_vec(),
                brightness_step: if self.has(RAW_BRIGHTNESS) {
                    None
                } else if self.has(LED_V2 | BRIGHTNESS_255) {
                    Some(1)
                } else {
                    Some(25)
                },
                color: true,
            })
            .collect()
    }

    fn read_leds(&mut self, io: &mut Io) -> Result<Vec<Led>> {
        let mut bytes = Vec::new();
        if self.has(SEPARATE_LEDS | LED_V2) {
            for i in 0..self.p.leds {
                let r = self.query(io, GET_LEDS, i)?;
                bytes.push([r[4], r[5], r[6], r[7], r[8]]);
            }
        } else if self.p.leds > 0 {
            let r = self.query(io, GET_LEDS, 0)?;
            for i in 0..self.p.leds as usize {
                let at = 4 + 5 * i;
                bytes.push([r[at], r[at + 1], r[at + 2], r[at + 3], r[at + 4]]);
            }
        }
        self.led_bytes = bytes.clone();
        Ok(bytes
            .iter()
            .map(|b| Led {
                mode: b[0],
                brightness: if self.has(RAW_BRIGHTNESS) {
                    None
                } else if self.has(BRIGHTNESS_255) {
                    Some(from_brightness_255(b[1]))
                } else if self.has(LED_V2) {
                    Some(b[1])
                } else {
                    Some(b[1].saturating_mul(25))
                },
                color: Rgb::new(b[2], b[3], b[4]),
            })
            .collect())
    }

    fn read_buttons(&self, io: &mut Io) -> Result<Vec<ButtonView>> {
        let mut views = Vec::new();
        let mut groups = vec![(0u8, self.p.button_map)];
        if self.has(BUTTONS_SECONDARY) {
            groups.push((1, self.p.button_map2));
        }
        for (group, map) in groups {
            let r = self.query(io, GET_BUTTONS, group)?;
            for (i, &code) in map.iter().enumerate().take(17) {
                let Some(name) = button_name(code) else { continue };
                if views.len() >= self.p.buttons as usize {
                    break;
                }
                views.push(ButtonView { name: name.into(), action: action_name(r[4 + 2 * i], r[5 + 2 * i]) });
            }
        }
        Ok(views)
    }

    fn read_battery(&self, io: &mut Io) -> Option<(u8, bool)> {
        if !self.has(BATTERY_PCT | BATTERY_STEPS) {
            return None;
        }
        let Ok(r) = self.query(io, GET_BATTERY, 0) else {
            return None;
        };
        if r[..2] != GET_BATTERY {
            return None;
        }
        let charging = r[9] > 0;
        let level =
            if self.has(BATTERY_STEPS) { (r[4] <= 4).then(|| r[4] * 25)? } else { (r[4] <= 100).then_some(r[4])? };
        if level == 0 && !charging {
            return None;
        }
        Some((level, charging))
    }

    fn parse_xy_dpi(&self, xy: &[u8; PACKET]) -> (Vec<u32>, bool) {
        let mut separate_axes = false;
        let scale = |raw: u16| {
            let v = raw as u32 * 50 + 50;
            if self.has(DOUBLE_DPI) && !self.has(SETTINGS_V2) { v * 2 } else { v }
        };
        let dpi = (0..self.p.dpis as usize)
            .map(|i| {
                let x = scale(u16_at(xy, 4 + 4 * i));
                let y = scale(u16_at(xy, 6 + 4 * i));
                if x != y {
                    separate_axes = true;
                }
                x
            })
            .collect();
        (dpi, separate_axes)
    }
}

impl Driver for Asus {
    fn commands(&self) -> Vec<Command> {
        COMMANDS.to_vec()
    }

    fn source(&self) -> &'static str {
        "libratbag (MIT)"
    }

    fn profiles(&self) -> u8 {
        self.p.profiles
    }

    fn can_save(&self) -> bool {
        true
    }

    fn read(&mut self, io: &mut Io) -> Result<Reading> {
        let mut problems = Vec::new();
        let profile = self.query(io, GET_PROFILE, 0)?;
        let profile_index = if self.has(STRIX_PROFILE) { profile[9] } else { profile[10] };
        if self.p.profiles > 1 && profile_index >= self.p.profiles {
            problems.push(format!("active profile {profile_index}"));
        }
        if profile[11] > self.p.dpis {
            problems.push(format!("active DPI level {}", profile[11]));
        }
        let (firmware, receiver_firmware) = parse_firmware(&profile);

        let settings_reply = self.query(io, GET_SETTINGS, 0)?;
        let (mut dpi, rate, debounce, snapping) = self.parse_settings(&settings_reply, &mut problems);
        self.separate_axes = false;
        if self.has(SEPARATE_XY_DPI) {
            let xy = self.query(io, GET_SETTINGS, 2)?;
            let (xy_dpi, separate_axes) = self.parse_xy_dpi(&xy);
            dpi = xy_dpi;
            self.separate_axes = separate_axes;
        }
        for (i, &d) in dpi.iter().enumerate() {
            if d < self.p.dpi_min as u32 || d > self.p.dpi_max as u32 {
                problems.push(format!("DPI level {} reads {d}, outside {}–{}", i + 1, self.p.dpi_min, self.p.dpi_max));
            }
        }
        let leds = self.read_leds(io)?;
        for (i, l) in self.led_bytes.iter().enumerate() {
            let max = if self.has(LED_V2) { 100 } else { 4 };
            if !self.has(RAW_BRIGHTNESS | BRIGHTNESS_255) && l[1] > max {
                problems.push(format!("LED {} brightness {}", i + 1, l[1]));
            }
        }
        let buttons = self.read_buttons(io)?;
        let battery = self.read_battery(io);

        let settings = Settings {
            dpi_levels: dpi.iter().map(|&d| d.min(u16::MAX as u32) as u16).collect(),
            polling_hz: POLLING_HZ.get(rate as usize).copied(),
            options: [(DEBOUNCE.to_string(), debounce), (SNAPPING.to_string(), snapping)].into(),
            leds,
            ..Default::default()
        };
        let mut details = Vec::new();
        if let Some(receiver) = receiver_firmware {
            details.push(("Receiver firmware".to_string(), receiver));
        }
        if self.has(DPI_UNSETTLED | LAYOUT_UNSETTLED) {
            details.push((
                "DPI".to_string(),
                "the sources disagree on how this mouse stores it: the numbers shown may be twice or half the real ones"
                    .to_string(),
            ));
        } else if self.separate_axes && !self.has(DPI_NOT_CHANGED) {
            details.push((
                "DPI".to_string(),
                "separate X and Y DPI are set on this mouse: only X is shown, and PeriHub does not change DPI so Y is not overwritten"
                    .to_string(),
            ));
        }
        let problem =
            (!problems.is_empty()).then(|| format!("unexpected answer: {}", problems.join(", "))).or_else(|| {
                self.has(LAYOUT_UNSETTLED)
                    .then(|| "the sources disagree on how this mouse lays out its settings: it is only read".into())
            });
        let limits = Limits {
            dpi: (!self.has(DPI_NOT_CHANGED) && !self.separate_axes).then_some(DpiLimits {
                min: self.p.dpi_min,
                max: self.p.dpi_max,
                step: self.p.dpi_step,
            }),
            polling_hz: POLLING_HZ.to_vec(),
            options: vec![
                Choice {
                    id: DEBOUNCE,
                    label: "Button response",
                    values: DEBOUNCE_MS.iter().enumerate().map(|(i, ms)| (i as u16, format!("{ms} ms"))).collect(),
                },
                Choice { id: SNAPPING, label: "Angle snapping", values: vec![(0, "Off".into()), (1, "On".into())] },
            ],
            leds: self.led_limits(),
            ..Default::default()
        };
        Ok(Reading {
            firmware,
            battery,
            active_profile: (self.p.profiles > 1).then_some(profile_index + 1),
            active_dpi: (profile[11] > 0).then_some(profile[11]),
            settings,
            limits,
            buttons,
            details,
            problem,
            waiting: false,
            layout: None,
        })
    }

    fn apply(&mut self, io: &mut Io, from: &Settings, to: &Settings) -> Result<()> {
        let dpis = self.p.dpis;
        let mut changed_dpi = false;
        for (i, (&new, &old)) in to.dpi_levels.iter().zip(&from.dpi_levels).enumerate() {
            if new != old {
                if self.has(DPI_NOT_CHANGED) {
                    return Err(Error::Invalid("the DPI of this mouse is not changed".into()));
                }
                let [lo, hi] = self.dpi_to(new).to_le_bytes();
                self.set(io, SET_SETTING, &[(2, i as u8), (4, lo), (5, hi)])?;
                changed_dpi = true;
            }
        }
        if changed_dpi && self.has(SEPARATE_XY_DPI) {
            let xy = self.query(io, GET_SETTINGS, 2)?;
            let (_, separate_axes) = self.parse_xy_dpi(&xy);
            if separate_axes {
                return Err(Error::Protocol("the mouse updated only one DPI axis (X and Y no longer match)".into()));
            }
        }
        if to.polling_hz != from.polling_hz {
            let index = POLLING_HZ
                .iter()
                .position(|&hz| Some(hz) == to.polling_hz)
                .ok_or_else(|| Error::Invalid("polling rate".into()))?;
            self.set(io, SET_SETTING, &[(2, dpis), (4, index as u8)])?;
        }
        for (field, id) in [(1u8, DEBOUNCE), (2, SNAPPING)] {
            let (new, old) = (to.options.get(id), from.options.get(id));
            if let (Some(&new), true) = (new, new != old) {
                self.set(io, SET_SETTING, &[(2, dpis + field), (4, new as u8)])?;
            }
        }
        for (i, (new, old)) in to.leds.iter().zip(&from.leds).enumerate() {
            if new == old {
                continue;
            }
            let brightness = match new.brightness {
                _ if self.has(RAW_BRIGHTNESS) => self.led_bytes.get(i).map(|b| b[1]).unwrap_or(0),
                Some(b) if self.has(BRIGHTNESS_255) => to_brightness_255(b),
                Some(b) if self.has(LED_V2) => b,
                Some(b) => b / 25,
                None => return Err(Error::Invalid("LED brightness".into())),
            };
            let Rgb { r, g, b } = new.color;
            self.set(io, SET_LED, &[(2, i as u8), (4, new.mode), (5, brightness), (6, r), (7, g), (8, b)])?;
        }
        Ok(())
    }

    fn save(&mut self, io: &mut Io) -> Result<()> {
        self.set(io, SAVE, &[])
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;
    use crate::peripheral::fake::FakeHid;
    use crate::peripheral::task::{start_for_test, start_unit_for_test};
    use crate::peripheral::{find, models};

    /// A simulated ASUS mouse with four DPI levels, keeping its settings, LEDs and a saved copy.
    #[derive(Default)]
    struct Mouse {
        dpi: [u16; 4],
        /// Optional Y axis values when simulating a `SEPARATE_XY_DPI` mouse whose Y differs from X.
        dpi_y: Option<[u16; 4]>,
        /// Simulates a broken firmware where `51 31` updates only X and leaves Y at its previous value.
        x_only_write: bool,
        rate: u16,
        debounce: u16,
        snapping: u16,
        leds: [[u8; 5]; 3],
        /// Optional raw battery reply bytes `(byte4, byte9)` for `12 07`.
        battery: Option<(u8, u8)>,
        /// Answers `ff aa` to `12 07` only.
        battery_refused: bool,
        saved: Option<([u16; 4], u16)>,
        /// Answers `ff aa` to everything.
        asleep: bool,
        /// Ignores changes.
        stubborn: bool,
        /// How long it takes over a setting.
        slow: std::time::Duration,
        /// The active profile as the mouse reports it, counted from 0 (`None`: 1, that is profile 2).
        profile: Option<u8>,
        /// What each profile holds in the mouse's memory, by profile as reported: (DPI levels, rate).
        memory: std::collections::BTreeMap<u8, ([u16; 4], u16)>,
    }

    impl Mouse {
        /// The button under the wheel: the mouse loads another profile from its memory.
        fn switch_to(&mut self, profile: u8) {
            let (dpi, rate) = self.memory[&profile];
            self.profile = Some(profile);
            self.dpi = dpi;
            self.rate = rate;
        }
    }

    fn fake(mouse: Arc<Mutex<Mouse>>, two_dpis: bool) -> FakeHid {
        FakeHid::new(move |req| {
            let mut m = mouse.lock().unwrap();
            let mut r = vec![0u8; 64];
            r[..2].copy_from_slice(&req[..2]);
            if m.asleep {
                r[..2].copy_from_slice(&STATUS_ERROR);
                return vec![r];
            }
            let n = if two_dpis { 2 } else { 4 };
            match [req[0], req[1]] {
                GET_PROFILE => {
                    r[10] = m.profile.unwrap_or(1);
                    r[11] = 2;
                    r[13..16].copy_from_slice(&[0x03, 0x02, 0x01]);
                }
                // Separate X and Y: four pairs.
                GET_SETTINGS if req[2] == 2 => {
                    let y = m.dpi_y.unwrap_or(m.dpi);
                    for i in 0..n {
                        r[4 + 4 * i..6 + 4 * i].copy_from_slice(&m.dpi[i].to_le_bytes());
                        r[6 + 4 * i..8 + 4 * i].copy_from_slice(&y[i].to_le_bytes());
                    }
                }
                GET_SETTINGS => {
                    for i in 0..n {
                        r[4 + 2 * i..6 + 2 * i].copy_from_slice(&m.dpi[i].to_le_bytes());
                    }
                    let at = 4 + 2 * n;
                    r[at..at + 2].copy_from_slice(&m.rate.to_le_bytes());
                    r[at + 2..at + 4].copy_from_slice(&m.debounce.to_le_bytes());
                    r[at + 4..at + 6].copy_from_slice(&m.snapping.to_le_bytes());
                }
                // LED 0 (or all of them): every LED in one answer. Another one asked alone: that one, first.
                GET_LEDS if req[2] > 0 => r[4..9].copy_from_slice(&m.leds[req[2] as usize]),
                GET_LEDS => {
                    for (i, l) in m.leds.iter().enumerate() {
                        r[4 + 5 * i..9 + 5 * i].copy_from_slice(l);
                    }
                }
                GET_BUTTONS => {
                    for (i, b) in DEFAULT_BUTTONS.iter().enumerate() {
                        r[4 + 2 * i] = *b;
                        r[5 + 2 * i] = 1;
                    }
                    r[4 + 2 * 3] = 0x04;
                    r[5 + 2 * 3] = 0;
                }
                GET_BATTERY => {
                    if m.battery_refused {
                        r[..2].copy_from_slice(&STATUS_ERROR);
                    } else if let Some((level, charging)) = m.battery {
                        r[4] = level;
                        r[9] = charging;
                    }
                }
                SET_SETTING if !m.stubborn => {
                    std::thread::sleep(m.slow);
                    let (field, value) = (req[2] as usize, u16::from_le_bytes([req[4], req[5]]));
                    match field {
                        f if f < n => {
                            if m.x_only_write && m.dpi_y.is_none() {
                                m.dpi_y = Some(m.dpi);
                            }
                            m.dpi[f] = value;
                            if !m.x_only_write
                                && let Some(y) = m.dpi_y.as_mut()
                            {
                                y[f] = value;
                            }
                        }
                        f if f == n => m.rate = value,
                        f if f == n + 1 => m.debounce = value,
                        _ => m.snapping = value,
                    }
                }
                SET_LED if !m.stubborn => m.leds[req[2] as usize] = [req[4], req[5], req[6], req[7], req[8]],
                SAVE => {
                    m.saved = Some((m.dpi, m.rate));
                    let (profile, held) = (m.profile.unwrap_or(1), (m.dpi, m.rate));
                    m.memory.insert(profile, held);
                }
                _ => {}
            }
            // A movement report of the mouse on the same interface, before the answer.
            vec![vec![0x01, 0, 3, 0, 0, 0, 0], r]
        })
    }

    fn keris() -> &'static Model {
        find(VENDOR, 0x195C).unwrap()
    }

    fn standard() -> Arc<Mutex<Mouse>> {
        Arc::new(Mutex::new(Mouse {
            // DOUBLE_DPI: 400, 800, 1600, 3200 are stored halved.
            dpi: [3, 7, 15, 31],
            rate: 3,
            debounce: 1,
            snapping: 0,
            leds: [[0, 4, 255, 0, 0], [1, 2, 0, 0, 255], [0; 5]],
            ..Default::default()
        }))
    }

    fn temp(name: &str) -> std::path::PathBuf {
        let root = std::env::temp_dir().join(format!("perihub-test-asus-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        root
    }

    #[test]
    fn the_table_is_consistent() {
        let mut ids = Vec::new();
        for m in models() {
            let Protocol::Asus(p) = m.protocol else { continue };
            assert!(p.dpis == 2 || p.dpis == 4, "{}", m.name);
            let double = if p.quirks & DOUBLE_DPI != 0 { 100 } else { 50 };
            assert!(p.dpi_min >= double && p.dpi_step.is_multiple_of(double), "{}: DPI range encodable", m.name);
            assert!((p.dpi_max - p.dpi_min).is_multiple_of(p.dpi_step), "{}", m.name);
            assert!(p.leds <= 3 && p.button_map.len() <= 17, "{}", m.name);
            ids.extend(m.product_ids);
        }
        let count = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), count, "a product id appears twice");
        assert!(!ids.contains(&0x1ACE), "the Omni receiver is left out");
        assert!(!ids.contains(&0x1AD7), "the mice that use the Omni receiver are left out");
    }

    #[test]
    fn forbidden_commands_never_leave() {
        let mouse = standard();
        let hid = fake(mouse, false);
        let mut io = Io::new(Box::new(hid.clone()), COMMANDS.to_vec(), true);
        let mut reply = [0u8; 64];
        for command in
            [[0x50, 0x02], [0x51, 0x21], [0x12, 0x12], [0x00, 0x00], [0xEE, 0x01], [0x50, 0x00], [0x51, 0x00]]
        {
            let mut request = [0u8; 64];
            request[..2].copy_from_slice(&command);
            assert!(io.output_query(&request, &mut reply, TIMEOUT).is_err(), "{command:02x?}");
        }
        assert!(hid.sent().is_empty());
    }

    #[test]
    fn a_keris_reads_as_documented() {
        let hid = fake(standard(), false);
        let task = start_for_test(Box::new(hid.clone()), keris(), 0x195C, false, temp("read")).unwrap();
        let info = &task.info;
        assert_eq!(info.firmware.as_deref(), Some("1.02.03"));
        assert_eq!(info.active_profile, Some(2));
        assert_eq!(info.active_dpi, Some(2));
        assert_eq!(info.settings.dpi_levels, [400, 800, 1600, 3200]);
        assert_eq!(info.settings.polling_hz, Some(1000));
        assert_eq!(info.settings.options["debounce"], 1);
        assert_eq!(info.settings.leds.len(), 2, "the Keris has two LEDs");
        assert_eq!(info.settings.leds[0], Led { mode: 0, brightness: Some(100), color: Rgb::new(255, 0, 0) });
        assert_eq!(info.buttons[0], ButtonView { name: "Left".into(), action: "Left".into() });
        assert_eq!(info.buttons[3].action, "Key A");
        assert!(info.problem.is_none());
        assert!(!info.editable, "opened for reading only");
        assert!(hid.sent().iter().all(|r| r[0] == 0x12), "only reads were sent");
        assert!(info.raw.iter().any(|l| l.starts_with("12 04")), "{:?}", info.raw);
    }

    #[test]
    fn an_answer_out_of_range_leaves_the_mouse_read_only() {
        let mouse = standard();
        mouse.lock().unwrap().rate = 9;
        let hid = fake(mouse, false);
        let mut task = start_for_test(Box::new(hid.clone()), keris(), 0x195C, true, temp("odd")).unwrap();
        assert!(task.info.problem.as_deref().unwrap().contains("polling rate index 9"));
        assert!(!task.info.editable);
        let mut wanted = task.info.settings.clone();
        wanted.dpi_levels[0] = 600;
        assert!(task.change(&wanted, false, None).is_err());
        assert!(hid.sent().iter().all(|r| r[0] == 0x12));
    }

    #[test]
    fn an_asleep_mouse_is_unreachable() {
        let mouse = standard();
        mouse.lock().unwrap().asleep = true;
        let result = start_for_test(Box::new(fake(mouse, false)), keris(), 0x195C, true, temp("asleep"));
        assert!(matches!(result, Err(Error::Unreachable)));
    }

    #[test]
    fn a_change_is_backed_up_sent_field_by_field_and_read_back() {
        let mouse = standard();
        let hid = fake(mouse.clone(), false);
        let mut task = start_for_test(Box::new(hid.clone()), keris(), 0x195C, true, temp("change")).unwrap();
        let mut wanted = task.info.settings.clone();
        wanted.dpi_levels[1] = 1000;
        wanted.polling_hz = Some(500);
        wanted.leds[1].color = Rgb::new(0, 255, 0);
        wanted.leds[1].brightness = Some(75);
        let info = task.change(&wanted, false, None).unwrap();
        assert_eq!(info.settings, wanted);
        let changes: Vec<Vec<u8>> = hid.sent().into_iter().filter(|r| r[0] != 0x12).collect();
        assert_eq!(changes.len(), 3, "DPI level 2, polling rate, LED 2");
        assert_eq!(changes[0][..6], [0x51, 0x31, 1, 0, 9, 0], "1000 DPI halved: (500 - 50) / 50");
        assert_eq!(changes[1][..5], [0x51, 0x31, 4, 0, 2], "field 4: polling rate, index of 500 Hz");
        assert_eq!(changes[2][..9], [0x51, 0x28, 1, 0, 1, 3, 0, 255, 0]);
        assert!(mouse.lock().unwrap().saved.is_none(), "not saved to memory");
        assert!(task.backups().join("pending-undo").exists());
        task.keep_changes();
        assert!(!task.backups().join("pending-undo").exists());
        let _ = std::fs::remove_dir_all(task.backups());
    }

    #[test]
    fn values_the_mouse_does_not_take_are_refused_before_anything_is_sent() {
        let hid = fake(standard(), false);
        let mut task = start_for_test(Box::new(hid.clone()), keris(), 0x195C, true, temp("refused")).unwrap();
        let reads = hid.sent().len();
        for change in [
            (|s: &mut Settings| s.dpi_levels[0] = 16100) as fn(&mut Settings),
            |s| s.dpi_levels[0] = 450,
            |s| s.polling_hz = Some(2000),
            |s| s.leds[0].mode = 4,
            |s| s.leds[0].brightness = Some(60),
            |s| {
                s.options.insert("debounce".into(), 8);
            },
        ] {
            let mut wanted = task.info.settings.clone();
            change(&mut wanted);
            assert!(task.change(&wanted, false, None).is_err(), "{wanted:?}");
        }
        assert!(hid.sent()[reads..].iter().all(|r| r[0] == 0x12), "nothing but reads");
        let _ = std::fs::remove_dir_all(task.backups());
    }

    #[test]
    fn a_change_that_does_not_read_back_is_undone_and_reported() {
        let mouse = standard();
        mouse.lock().unwrap().stubborn = true;
        let mut task =
            start_for_test(Box::new(fake(mouse.clone(), false)), keris(), 0x195C, true, temp("stubborn")).unwrap();
        let mut wanted = task.info.settings.clone();
        wanted.dpi_levels[0] = 600;
        let error = task.change(&wanted, false, None).unwrap_err().to_string();
        assert!(error.contains("reads back"), "{error}");
        assert!(error.contains("put back"), "{error}");
        assert!(!task.backups().join("pending-undo").exists());
        let _ = std::fs::remove_dir_all(task.backups());
    }

    #[test]
    fn a_save_that_is_not_kept_is_undone_and_saved_again() {
        let mouse = standard();
        let mut task =
            start_for_test(Box::new(fake(mouse.clone(), false)), keris(), 0x195C, true, temp("save")).unwrap();
        let mut wanted = task.info.settings.clone();
        wanted.dpi_levels[3] = 6400;
        task.change(&wanted, true, None).unwrap();
        assert_eq!(mouse.lock().unwrap().saved.unwrap().0[3], 63);
        task.expire_undo();
        crate::worker::DeviceTask::tick(&mut task).unwrap();
        assert!(!task.keep_changes(), "too late to keep it");
        let m = mouse.lock().unwrap();
        assert_eq!(m.dpi[3], 31, "back to 3200");
        assert_eq!(m.saved.unwrap().0[3], 31, "and saved again");
        drop(m);
        let _ = std::fs::remove_dir_all(task.backups());
    }

    #[test]
    fn the_time_to_keep_a_change_starts_when_it_is_made() {
        let mouse = standard();
        let mut task =
            start_for_test(Box::new(fake(mouse.clone(), false)), keris(), 0x195C, true, temp("slow")).unwrap();
        mouse.lock().unwrap().slow = std::time::Duration::from_millis(600);
        let mut wanted = task.info.settings.clone();
        wanted.polling_hz = Some(125);
        task.change(&wanted, false, None).unwrap();
        assert!(task.undo_left().unwrap() > crate::undo::UNDO_AFTER - std::time::Duration::from_millis(300));
        assert!(task.keep_changes());
        let _ = std::fs::remove_dir_all(task.backups());
    }

    /// Two mice of one model: the change left pending on the first waits for the first, and the second one, changed in
    /// the meantime, does not lose it its undo.
    #[test]
    fn a_change_left_pending_on_one_mouse_is_not_undone_on_another_one() {
        let (a, b) = (standard(), standard());
        b.lock().unwrap().dpi = [5, 7, 15, 31];
        let backups = temp("two-units");
        let open = |mouse: &Arc<Mutex<Mouse>>, unit: &str| {
            start_unit_for_test(Box::new(fake(mouse.clone(), false)), keris(), 0x195C, unit, backups.clone()).unwrap()
        };
        let mut task = open(&a, "a");
        let mut wanted = task.info.settings.clone();
        wanted.polling_hz = Some(125);
        task.change(&wanted, false, None).unwrap();
        drop(task);

        let mut task = open(&b, "b");
        assert_eq!(b.lock().unwrap().dpi[0], 5, "the first mouse's backup went onto the second one");
        let mut wanted = task.info.settings.clone();
        wanted.dpi_levels[1] = 1000;
        task.change(&wanted, false, None).unwrap();
        assert!(task.keep_changes());
        drop(task);

        assert_eq!(a.lock().unwrap().rate, 0);
        drop(open(&a, "a"));
        assert_eq!(a.lock().unwrap().rate, 3, "back to 1000 Hz");
        let _ = std::fs::remove_dir_all(backups);
    }

    #[test]
    fn a_change_left_pending_is_undone_when_the_mouse_is_opened_again() {
        let mouse = standard();
        let backups = temp("pending");
        let mut task =
            start_for_test(Box::new(fake(mouse.clone(), false)), keris(), 0x195C, true, backups.clone()).unwrap();
        let mut wanted = task.info.settings.clone();
        wanted.polling_hz = Some(125);
        task.change(&wanted, false, None).unwrap();
        drop(task);
        assert_eq!(mouse.lock().unwrap().rate, 0);
        let read_only =
            start_for_test(Box::new(fake(mouse.clone(), false)), keris(), 0x195C, false, backups.clone()).unwrap();
        assert!(read_only.info.pending_undo);
        assert_eq!(mouse.lock().unwrap().rate, 0, "read-only: nothing sent");
        let task =
            start_for_test(Box::new(fake(mouse.clone(), false)), keris(), 0x195C, true, backups.clone()).unwrap();
        assert_eq!(mouse.lock().unwrap().rate, 3, "back to 1000 Hz");
        assert!(!task.info.pending_undo);
        let _ = std::fs::remove_dir_all(backups);
    }

    /// Opened while read-only mode is on, a change that was not kept waits with its mark; it is undone once the mode is
    /// off, not only the next time the device is plugged in.
    #[test]
    fn a_change_left_pending_while_read_only_mode_is_on_is_undone_once_it_is_off() {
        use crate::worker::DeviceTask as _;
        let mouse = standard();
        let backups = temp("pending-read-only");
        let mut task =
            start_for_test(Box::new(fake(mouse.clone(), false)), keris(), 0x195C, true, backups.clone()).unwrap();
        let mut wanted = task.info.settings.clone();
        wanted.polling_hz = Some(125);
        task.change(&wanted, false, None).unwrap();
        drop(task);
        assert_eq!(mouse.lock().unwrap().rate, 0);
        let mut task = {
            let _read_only = crate::writes::test::read_only_mode();
            let mut task =
                start_for_test(Box::new(fake(mouse.clone(), false)), keris(), 0x195C, true, backups.clone()).unwrap();
            assert!(task.info.pending_undo);
            task.tick().unwrap();
            assert_eq!(mouse.lock().unwrap().rate, 0, "read-only: nothing sent");
            task
        };
        task.tick().unwrap();
        assert_eq!(mouse.lock().unwrap().rate, 3, "back to 1000 Hz once read-only mode is off");
        assert!(!task.info.pending_undo && !task.undo_pending());
        let _ = std::fs::remove_dir_all(backups);
    }

    /// Review: a saved change found not kept while read-only mode was on is undone by the tick once the mode is off.
    /// The memory the next save is backed up from must be the memory after that undo (as the opening does with
    /// `in_memory.clear()`): otherwise the undo of the next save that is not kept puts the earlier change back.
    #[test]
    fn review_the_save_after_a_pending_undo_done_by_the_tick_is_backed_up_from_the_memory_after_it() {
        use crate::worker::DeviceTask as _;
        let mouse = standard();
        let backups = temp("review-pending-read-only-memory");
        let mut task =
            start_for_test(Box::new(fake(mouse.clone(), false)), keris(), 0x195C, true, backups.clone()).unwrap();
        let mut wanted = task.info.settings.clone();
        wanted.polling_hz = Some(125);
        task.change(&wanted, true, None).unwrap();
        drop(task);
        assert_eq!(mouse.lock().unwrap().rate, 0, "the saved change that was not kept");
        let mut task = {
            let _read_only = crate::writes::test::read_only_mode();
            let task =
                start_for_test(Box::new(fake(mouse.clone(), false)), keris(), 0x195C, true, backups.clone()).unwrap();
            assert!(task.info.pending_undo);
            task
        };
        task.tick().unwrap();
        assert_eq!(mouse.lock().unwrap().rate, 3, "undone once read-only mode is off");
        assert_eq!(mouse.lock().unwrap().saved.map(|s| s.1), Some(3), "and saved");

        // The next save, of another setting, is not kept either: its undo puts back the memory as it is now.
        let mut wanted = task.info.settings.clone();
        wanted.dpi_levels[0] = 600;
        task.change(&wanted, true, None).unwrap();
        task.expire_undo();
        task.tick().unwrap();
        let m = mouse.lock().unwrap();
        assert_eq!(m.dpi[0], 3, "the DPI is back");
        assert_eq!(m.rate, 3, "the undo put back the polling rate of the change undone before");
        drop(m);
        let _ = std::fs::remove_dir_all(backups);
    }

    /// Review: after read-only mode goes off, the first thing the device's thread runs may be a change from the page (a
    /// request runs before the tick of its turn). It arms its own undo over the mark of the change found not kept, and
    /// the tick that then finishes the pending undo reads that new mark: it puts back the backup of the user's change at
    /// once, without its countdown, and the change found not kept stays in the device for good.
    #[test]
    fn review_a_change_made_before_the_tick_after_read_only_mode_is_not_undone_in_place_of_the_pending_one() {
        use crate::worker::DeviceTask as _;
        let mouse = standard();
        let backups = temp("review-pending-then-change");
        let mut task =
            start_for_test(Box::new(fake(mouse.clone(), false)), keris(), 0x195C, true, backups.clone()).unwrap();
        let mut wanted = task.info.settings.clone();
        wanted.polling_hz = Some(125);
        task.change(&wanted, false, None).unwrap();
        drop(task);
        assert_eq!(mouse.lock().unwrap().rate, 0, "the change that was not kept");
        let mut task = {
            let _read_only = crate::writes::test::read_only_mode();
            let task =
                start_for_test(Box::new(fake(mouse.clone(), false)), keris(), 0x195C, true, backups.clone()).unwrap();
            assert!(task.info.pending_undo);
            task
        };
        // Read-only mode is off; the user's change reaches the thread before its next tick.
        let mut wanted = task.info.settings.clone();
        wanted.dpi_levels[0] = 600;
        task.change(&wanted, false, None).unwrap();
        assert_eq!(mouse.lock().unwrap().dpi[0], 5);
        task.tick().unwrap();
        let m = mouse.lock().unwrap();
        assert_eq!(m.dpi[0], 5, "the user's change was undone at once, without its countdown");
        drop(m);
        assert!(task.undo_pending(), "the user's change has no countdown of its own any more");
        let _ = std::fs::remove_dir_all(backups);
    }

    #[test]
    fn two_level_layout_puts_the_rate_after_two_dpis() {
        let mouse = standard();
        let gladius = find(VENDOR, 0x1845).unwrap();
        let mut task = start_for_test(Box::new(fake(mouse.clone(), true)), gladius, 0x1845, true, temp("two")).unwrap();
        assert_eq!(task.info.settings.dpi_levels, [200, 400], "no DOUBLE_DPI: 3 → 200, 7 → 400");
        assert_eq!(task.info.settings.polling_hz, Some(1000));
        let mut wanted = task.info.settings.clone();
        wanted.polling_hz = Some(250);
        task.change(&wanted, false, None).unwrap();
        assert_eq!(mouse.lock().unwrap().rate, 1, "field 2 on a mouse with two levels");
        let _ = std::fs::remove_dir_all(task.backups());
    }

    #[test]
    fn separate_xy_dpi_is_shown_but_not_changed() {
        let chakram_x = find(VENDOR, 0x1A18).unwrap();
        let mut task = start_for_test(Box::new(fake(standard(), false)), chakram_x, 0x1A18, true, temp("xy")).unwrap();
        assert!(task.info.limits.dpi.is_none());
        assert!(task.info.limits.leds.iter().all(|l| l.brightness_step.is_none()), "RAW_BRIGHTNESS");
        let mut wanted = task.info.settings.clone();
        wanted.dpi_levels[0] += 100;
        assert!(task.change(&wanted, false, None).is_err());
        let _ = std::fs::remove_dir_all(task.backups());
    }

    #[test]
    fn a_dpi_the_sources_disagree_on_is_shown_but_never_written() {
        for id in [0x1956, 0x19D2, 0x18A0, 0x1906, 0x1910, 0x1898] {
            let model = find(VENDOR, id).unwrap();
            let Protocol::Asus(p) = model.protocol else { panic!("{}", model.name) };
            let hid = fake(standard(), p.dpis == 2);
            let mut task = start_for_test(Box::new(hid.clone()), model, id, true, temp("unsettled")).unwrap();
            assert!(task.info.limits.dpi.is_none(), "{}", model.name);
            assert!(task.info.editable, "{}: {:?}", model.name, task.info.problem);
            assert_eq!(task.info.details[0].0, "DPI");
            let mut wanted = task.info.settings.clone();
            wanted.dpi_levels[0] += 100;
            assert!(task.change(&wanted, false, None).is_err(), "{}", model.name);
            assert!(hid.sent().iter().all(|r| r[0] == 0x12), "{}: nothing but reads", model.name);
            let mut wanted = task.info.settings.clone();
            wanted.polling_hz = Some(500);
            task.change(&wanted, false, None).unwrap();
            assert!(hid.sent().iter().any(|r| r[..3] == [0x51, 0x31, p.dpis]), "{}: polling field", model.name);
            let _ = std::fs::remove_dir_all(task.backups());
        }
    }

    #[test]
    fn a_layout_the_sources_disagree_on_is_only_read() {
        let core = find(VENDOR, 0x18DD).unwrap();
        let hid = fake(standard(), false);
        let mut task = start_for_test(Box::new(hid.clone()), core, 0x18DD, true, temp("layout")).unwrap();
        assert!(!task.info.editable);
        assert!(task.info.problem.as_deref().unwrap().contains("only read"), "{:?}", task.info.problem);
        let mut wanted = task.info.settings.clone();
        wanted.polling_hz = Some(500);
        assert!(task.change(&wanted, false, None).is_err());
        assert!(hid.sent().iter().all(|r| r[0] == 0x12));
    }

    #[test]
    fn a_gladius_iii_asks_for_its_lights_one_at_a_time() {
        let mouse = standard();
        let hid = fake(mouse.clone(), false);
        let gladius = find(VENDOR, 0x197B).unwrap();
        let mut task = start_for_test(Box::new(hid.clone()), gladius, 0x197B, true, temp("separate")).unwrap();
        assert_eq!(task.info.settings.leds[1].color, Rgb::new(0, 0, 255), "the second zone, not zeros");
        let mut wanted = task.info.settings.clone();
        wanted.leds[1].color = Rgb::new(0, 255, 0);
        task.change(&wanted, false, None).unwrap();
        assert_eq!(mouse.lock().unwrap().leds[1], [1, 2, 0, 255, 0], "its brightness is kept");
        let _ = std::fs::remove_dir_all(task.backups());
    }

    #[test]
    fn the_dpi_of_the_aimpoint_and_the_harpe_mini_is_read_from_x_and_y_and_not_changed() {
        for (id, lights) in [(0x1A70, 1), (0x1A72, 1), (0x1B63, 0)] {
            let model = find(VENDOR, id).unwrap();
            let hid = fake(standard(), false);
            let mut task = start_for_test(Box::new(hid.clone()), model, id, true, temp("xy-new")).unwrap();
            assert_eq!(task.info.settings.dpi_levels, [200, 400, 800, 1600], "{}", model.name);
            assert!(task.info.limits.dpi.is_none());
            assert_eq!(task.info.settings.leds.len(), lights);
            assert_eq!(hid.sent().iter().any(|r| r[..2] == GET_LEDS), lights > 0);
            let mut wanted = task.info.settings.clone();
            wanted.dpi_levels[0] = 600;
            assert!(task.change(&wanted, false, None).is_err());
            assert!(hid.sent().iter().all(|r| r[0] == 0x12), "nothing but reads");
            let _ = std::fs::remove_dir_all(task.backups());
        }
    }

    #[test]
    fn undoing_a_save_puts_back_what_the_memory_held_not_a_kept_apply() {
        let mouse = standard();
        let mut task =
            start_for_test(Box::new(fake(mouse.clone(), false)), keris(), 0x195C, true, temp("memory")).unwrap();
        let mut applied = task.info.settings.clone();
        applied.polling_hz = Some(500);
        task.change(&applied, false, None).unwrap();
        task.keep_changes();
        let mut saved = applied.clone();
        saved.dpi_levels[0] = 600;
        task.change(&saved, true, None).unwrap();
        task.expire_undo();
        crate::worker::DeviceTask::tick(&mut task).unwrap();
        let m = mouse.lock().unwrap();
        assert_eq!(m.saved.unwrap(), ([3, 7, 15, 31], 3), "the memory holds the settings from when PeriHub connected");
        drop(m);
        let _ = std::fs::remove_dir_all(task.backups());
    }

    #[test]
    fn undoing_a_save_after_a_switch_on_the_mouse_puts_back_that_profiles_memory() {
        // PeriHub connects on profile 2; the mouse is switched to profile 3, which holds other settings; a save to
        // profile 3 that is not kept must put back profile 3's settings, not profile 2's.
        let mouse = standard();
        {
            let mut m = mouse.lock().unwrap();
            m.memory = [(1, (m.dpi, m.rate)), (2, ([5, 11, 23, 47], 1))].into();
        }
        let mut task =
            start_for_test(Box::new(fake(mouse.clone(), false)), keris(), 0x195C, true, temp("switched")).unwrap();
        assert_eq!(task.info.active_profile, Some(2));
        mouse.lock().unwrap().switch_to(2);
        let page = task.info().unwrap();
        assert_eq!(page.active_profile, Some(3));
        let mut wanted = page.settings.clone();
        wanted.dpi_levels[0] = 1000;
        task.change(&wanted, true, Some(3)).unwrap();
        assert_eq!(mouse.lock().unwrap().memory[&2].0[0], 9, "saved to profile 3");
        task.expire_undo();
        crate::worker::DeviceTask::tick(&mut task).unwrap();
        let m = mouse.lock().unwrap();
        assert_eq!(m.memory[&2], ([5, 11, 23, 47], 1), "profile 3 holds its own settings again");
        assert_eq!(m.memory[&1], ([3, 7, 15, 31], 3), "profile 2 untouched");
        drop(m);

        // A save that is kept is what the memory holds for that profile from then on, also after a switch away
        // and back.
        task.change(&wanted, true, Some(3)).unwrap();
        task.keep_changes();
        mouse.lock().unwrap().switch_to(1);
        task.info().unwrap();
        mouse.lock().unwrap().switch_to(2);
        task.info().unwrap();
        let mut again = wanted.clone();
        again.dpi_levels[1] = 1200;
        task.change(&again, true, Some(3)).unwrap();
        task.expire_undo();
        crate::worker::DeviceTask::tick(&mut task).unwrap();
        assert_eq!(mouse.lock().unwrap().memory[&2], ([9, 11, 23, 47], 1), "back to the kept save");
        let _ = std::fs::remove_dir_all(task.backups());
    }

    #[test]
    fn a_change_made_on_another_profile_is_refused() {
        let hid = fake(standard(), false);
        let mut task = start_for_test(Box::new(hid.clone()), keris(), 0x195C, true, temp("profile")).unwrap();
        assert_eq!(task.info.active_profile, Some(2));
        let mut wanted = task.info.settings.clone();
        wanted.polling_hz = Some(250);
        let error = task.change(&wanted, false, Some(1)).unwrap_err().to_string();
        assert!(error.contains("switched to profile 2"), "{error}");
        assert!(hid.sent().iter().all(|r| r[0] == 0x12), "nothing but reads");
        task.change(&wanted, false, Some(2)).unwrap();
        let _ = std::fs::remove_dir_all(task.backups());
    }

    #[test]
    fn firmware_parsing_handles_wired_wireless_and_newer_ff_ff_layouts() {
        let packet = |bytes: &[u8]| {
            let mut p = [0u8; PACKET];
            p[..bytes.len()].copy_from_slice(bytes);
            p
        };
        // Issue #509: TUF Gaming Mini WL Mouse Miku (0b05:1c57, 2.4 GHz receiver).
        let miku = packet(&[
            0x12, 0x00, 0x00, 0x00, 0x02, 0x00, 0x01, 0x00, 0x05, 0x07, 0x00, 0x02, 0xFF, 0xFF, 0x04, 0x00, 0x01,
        ]);
        assert_eq!(parse_firmware(&miku), (Some("1.00.04".into()), Some("1.00.02".into())));

        // libratbag #1524: ROG Chakram X (0b05:1a1a, wireless).
        let chakram_x = packet(&[
            0x12, 0x00, 0x00, 0x00, 0x10, 0x00, 0x01, 0x00, 0x05, 0x07, 0x00, 0x03, 0xFF, 0xFF, 0x11, 0x12, 0x21,
        ]);
        assert_eq!(parse_firmware(&chakram_x), (Some("21.12.11".into()), Some("1.00.10".into())));

        // OpenMouse capture: ROG Harpe Ace Mini (wireless).
        let harpe = packet(&[
            0x12, 0x00, 0x00, 0x00, 0x08, 0x00, 0x07, 0x00, 0x05, 0x07, 0x00, 0x03, 0xFF, 0xFF, 0x15, 0x00, 0x01,
        ]);
        assert_eq!(parse_firmware(&harpe), (Some("1.00.15".into()), Some("7.00.08".into())));

        // libratbag #1683: ROG Keris Wireless AimPoint connected by USB cable (upper slot zero).
        let keris_wired = packet(&[
            0x12, 0x00, 0x00, 0x00, 0x09, 0x00, 0x03, 0x00, 0x05, 0x07, 0x00, 0x03, 0xFF, 0xFF, 0x00, 0x00, 0x00,
        ]);
        assert_eq!(parse_firmware(&keris_wired), (Some("3.00.09".into()), None));

        // libratbag #1674: ROG Chakram Core wired (BCD at 4..=6, byte 7 == 0).
        let chakram_core = packet(&[
            0x12, 0x00, 0x00, 0x00, 0x07, 0x00, 0x01, 0x00, 0x03, 0x04, 0x04, 0x03, 0x00, 0x00, 0x00, 0x00, 0x00,
        ]);
        assert_eq!(parse_firmware(&chakram_core), (Some("1.00.07".into()), None));

        // OpenMouse capture: ROG Gladius II wired (ASCII 4 digits at 4..=7).
        let gladius_ii = packet(&[0x12, 0x00, 0x00, 0x00, 0x30, 0x31, 0x39, 0x35, 0x03, 0x06, 0x00, 0x01, 0x0E, 0x00]);
        assert_eq!(parse_firmware(&gladius_ii), (Some("0195".into()), None));

        // Older wireless generation: bytes 13..=15 mouse, bytes 4..=6 receiver.
        let older_wl = packet(&[
            0x12, 0x00, 0x00, 0x00, 0x05, 0x00, 0x01, 0x00, 0x03, 0x00, 0x00, 0x01, 0x00, 0x09, 0x01, 0x02, 0x00,
        ]);
        assert_eq!(parse_firmware(&older_wl), (Some("2.01.09".into()), Some("1.00.05".into())));

        // Invalid non-BCD bytes or all zeros return None, never "0.04.ff".
        let invalid = packet(&[
            0x12, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0xFF, 0xFF, 0xFF, 0x00, 0x01,
        ]);
        assert_eq!(parse_firmware(&invalid), (None, None));
    }

    #[test]
    fn miku_509_transcript_reads_firmware_dpi_brightness_and_buttons() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/transcripts/asus-tuf-gaming-mini-wl-mouse-miku.json");
        let t = crate::replay::Transcript::from_json(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let split = t.events.iter().position(|e| e.op == crate::replay::Op::Mark).unwrap();
        for (which, slice, expected_color) in [
            ("first", &t.events[..split], Rgb::new(0x2E, 0xD9, 0xC3)),
            ("latest", &t.events[split + 1..], Rgb::new(0xF1, 0x00, 0x84)),
        ] {
            let mut pairs: Vec<(Vec<u8>, Vec<u8>)> = Vec::new();
            for [write, read] in slice.as_chunks::<2>().0 {
                pairs.push((write.bytes().unwrap(), read.bytes().unwrap()));
            }
            let hid = FakeHid::new(move |req| {
                if req[..2] == GET_BATTERY {
                    let mut err = vec![0u8; 64];
                    err[..2].copy_from_slice(&STATUS_ERROR);
                    return vec![err];
                }
                let mut padded = vec![0u8; 65];
                padded[1..].copy_from_slice(&req[..64]);
                let (_, reply) = pairs.iter().find(|(w, _)| *w == padded).expect("request in #509 transcript");
                vec![reply.clone()]
            });
            let miku = find(VENDOR, 0x1C57).unwrap();
            assert_eq!(miku.interface, Some(0));
            let task = start_for_test(Box::new(hid), miku, 0x1C57, true, temp(&format!("miku-509-{which}"))).unwrap();
            let info = &task.info;
            assert_eq!(info.firmware.as_deref(), Some("1.00.04"));
            assert_eq!(info.details, vec![("Receiver firmware".to_string(), "1.00.02".to_string())]);
            assert_eq!(info.active_profile, Some(1));
            assert_eq!(info.active_dpi, Some(2));
            assert_eq!(info.settings.dpi_levels, [400, 800, 1600, 3200]);
            assert_eq!(info.settings.polling_hz, Some(1000));
            assert_eq!(info.settings.options["debounce"], 2);
            assert_eq!(info.settings.options["angle_snapping"], 0);
            // 0x32 (50) on the 0–255 brightness scale confirmed by 0xff in #509 comment #3 rounds to 20 %.
            assert_eq!(info.settings.leds, vec![Led { mode: 0, brightness: Some(20), color: expected_color }]);
            assert_eq!(info.limits.dpi, Some(DpiLimits { min: 100, max: 12000, step: 100 }));
            assert_eq!(info.limits.leds[0].brightness_step, Some(1));
            assert_eq!(info.buttons.len(), 8);
            assert_eq!(info.buttons[0], ButtonView { name: "Left".into(), action: "Left".into() });
            assert_eq!(info.buttons[5], ButtonView { name: "DPI".into(), action: "DPI".into() });
            assert!(info.battery.is_none(), "ff aa on 12 07 degrades cleanly");
            assert!(info.problem.is_none());
            assert!(info.editable);
            let _ = std::fs::remove_dir_all(task.backups());
        }
    }

    #[test]
    fn miku_writes_dpi_and_brightness_with_readback_and_undo() {
        let mouse = Arc::new(Mutex::new(Mouse {
            dpi: [7, 15, 31, 63],
            rate: 3,
            debounce: 2,
            snapping: 0,
            // Raw 0xFF (255) as reported in #509 comment #3 -> 100 %.
            leds: [[0, 0xFF, 0xFF, 0x00, 0xD4], [0; 5], [0; 5]],
            battery: Some((72, 0)),
            ..Default::default()
        }));
        let miku = find(VENDOR, 0x1C57).unwrap();
        let hid = fake(mouse.clone(), false);
        let mut task = start_for_test(Box::new(hid.clone()), miku, 0x1C57, true, temp("miku-write")).unwrap();
        assert!(task.info.problem.is_none());
        assert!(task.info.editable);
        assert_eq!(task.info.settings.dpi_levels, [400, 800, 1600, 3200]);
        assert_eq!(task.info.settings.leds[0].brightness, Some(100));
        assert_eq!(task.info.battery, Some(crate::peripheral::Battery { level: 72, charging: false }));

        let mut wanted = task.info.settings.clone();
        wanted.dpi_levels[1] = 1000;
        wanted.leds[0].brightness = Some(75);
        let after = task.change(&wanted, true, Some(2)).unwrap();
        assert_eq!(after.settings.dpi_levels[1], 1000);
        assert_eq!(after.settings.leds[0].brightness, Some(75));
        assert!(hid.sent().iter().any(|r| r[..6] == [0x51, 0x31, 1, 0, 19, 0]), "(1000 - 50) / 50 = 19");
        assert!(
            hid.sent().iter().any(|r| r[..9] == [0x51, 0x28, 0, 0, 0, 0xBF, 0xFF, 0x00, 0xD4]),
            "75 % -> round(75 * 255 / 100) = 191 (0xbf)"
        );
        assert_eq!(mouse.lock().unwrap().saved.unwrap().0[1], 19);

        // Undo puts both DPI and brightness back and saves again.
        task.expire_undo();
        crate::worker::DeviceTask::tick(&mut task).unwrap();
        assert_eq!(mouse.lock().unwrap().dpi[1], 15);
        assert_eq!(mouse.lock().unwrap().leds[0][1], 0xFF);
        let _ = std::fs::remove_dir_all(task.backups());
    }

    #[test]
    fn brightness_255_scaling_round_trips_every_percentage_and_leaves_other_quirks_untouched() {
        for pct in 0..=100u8 {
            assert_eq!(from_brightness_255(to_brightness_255(pct)), pct, "read-back must round-trip for {pct} %");
        }
        assert_eq!(from_brightness_255(0x00), 0);
        assert_eq!(from_brightness_255(0x32), 20);
        assert_eq!(from_brightness_255(0xBF), 75);
        assert_eq!(from_brightness_255(0xFF), 100);
        assert_eq!(to_brightness_255(0), 0x00);
        assert_eq!(to_brightness_255(75), 0xBF);
        assert_eq!(to_brightness_255(100), 0xFF);

        // LED_V2 (ROG Strix Impact III, 0x1A88) keeps 0–100 % unscaled and still flags 255 as unexpected.
        let impact_iii = find(VENDOR, 0x1A88).unwrap();
        let mouse = Arc::new(Mutex::new(Mouse {
            dpi: [7, 15, 31, 63],
            rate: 3,
            debounce: 2,
            leds: [[0, 0xFF, 0xFF, 0, 0], [0, 50, 0, 0xFF, 0], [0; 5]],
            ..Default::default()
        }));
        let task = start_for_test(Box::new(fake(mouse, false)), impact_iii, 0x1A88, true, temp("led-v2-255")).unwrap();
        assert!(!task.info.editable);
        assert!(task.info.problem.as_deref().unwrap().contains("LED 1 brightness 255"));

        // RAW_BRIGHTNESS (ROG Chakram X, 0x1A18) still keeps brightness unset and editable.
        let chakram_x = find(VENDOR, 0x1A18).unwrap();
        let mouse = Arc::new(Mutex::new(Mouse {
            dpi: [7, 15, 31, 63],
            rate: 3,
            debounce: 2,
            leds: [[0, 0xFF, 0xFF, 0, 0], [0, 0x32, 0, 0xFF, 0], [0, 0, 0, 0, 0xFF]],
            ..Default::default()
        }));
        let task =
            start_for_test(Box::new(fake(mouse, false)), chakram_x, 0x1A18, true, temp("raw-brightness-255")).unwrap();
        assert!(task.info.problem.is_none());
        assert!(task.info.editable);
        assert!(task.info.settings.leds.iter().all(|l| l.brightness.is_none()));
        let _ = std::fs::remove_dir_all(task.backups());
    }

    #[test]
    fn separate_xy_dpi_is_left_read_only_when_axes_differ_and_aborts_if_only_x_moves() {
        // 1. Mouse already has X != Y on level 2: DPI is shown (X) and not changed, polling still editable.
        let split = Arc::new(Mutex::new(Mouse {
            dpi: [7, 15, 31, 63],
            dpi_y: Some([7, 19, 31, 63]),
            rate: 3,
            debounce: 2,
            leds: [[0, 50, 0x2E, 0xD9, 0xC3], [0; 5], [0; 5]],
            ..Default::default()
        }));
        let miku = find(VENDOR, 0x1C57).unwrap();
        let mut task =
            start_for_test(Box::new(fake(split.clone(), false)), miku, 0x1C57, true, temp("xy-split")).unwrap();
        assert!(task.info.limits.dpi.is_none());
        assert!(task.info.details.iter().any(|(k, v)| k == "DPI" && v.contains("separate X and Y")));
        assert!(task.info.editable);
        let mut wanted = task.info.settings.clone();
        wanted.dpi_levels[1] = 1000;
        assert!(task.change(&wanted, false, None).is_err());
        let mut rate_only = task.info.settings.clone();
        rate_only.polling_hz = Some(500);
        task.change(&rate_only, false, None).unwrap();
        assert_eq!(split.lock().unwrap().rate, 2);
        let _ = std::fs::remove_dir_all(task.backups());

        // 2. Mouse starts with X == Y, but firmware only updates X on 51 31: detected before SAVE and undone!
        let broken = Arc::new(Mutex::new(Mouse {
            dpi: [7, 15, 31, 63],
            x_only_write: true,
            rate: 3,
            debounce: 2,
            leds: [[0, 50, 0x2E, 0xD9, 0xC3], [0; 5], [0; 5]],
            ..Default::default()
        }));
        let mut task =
            start_for_test(Box::new(fake(broken.clone(), false)), miku, 0x1C57, true, temp("xy-broken")).unwrap();
        let mut wanted = task.info.settings.clone();
        wanted.dpi_levels[1] = 1000;
        let err = task.change(&wanted, true, None).unwrap_err().to_string();
        assert!(err.contains("only one DPI axis"), "{err}");
        assert_eq!(broken.lock().unwrap().dpi[1], 15, "old X put back by undo");
        assert_eq!(
            broken.lock().unwrap().saved.map(|s| s.0[1]),
            Some(15),
            "drifted DPI was never saved; undo saved back the original 800 DPI"
        );
        let _ = std::fs::remove_dir_all(task.backups());
    }

    #[test]
    fn battery_reads_percentage_steps_charging_and_degrades_cleanly() {
        let miku = find(VENDOR, 0x1C57).unwrap();
        let keris_wl = find(VENDOR, 0x1960).unwrap();

        // Percentage + charging on BATTERY_PCT mouse.
        let mouse = Arc::new(Mutex::new(Mouse {
            dpi: [7, 15, 31, 63],
            leds: [[0, 50, 0, 0, 0], [0; 5], [0; 5]],
            battery: Some((65, 1)),
            ..Default::default()
        }));
        let task = start_for_test(Box::new(fake(mouse.clone(), false)), miku, 0x1C57, true, temp("bat-pct")).unwrap();
        assert_eq!(task.info.battery, Some(crate::peripheral::Battery { level: 65, charging: true }));

        // 0% while not charging (asleep) -> None; 0% while charging -> Some(0, true); >100 -> None.
        mouse.lock().unwrap().battery = Some((0, 0));
        let task = start_for_test(Box::new(fake(mouse.clone(), false)), miku, 0x1C57, true, temp("bat-zero")).unwrap();
        assert_eq!(task.info.battery, None);
        mouse.lock().unwrap().battery = Some((0, 1));
        let task = start_for_test(Box::new(fake(mouse.clone(), false)), miku, 0x1C57, true, temp("bat-zchg")).unwrap();
        assert_eq!(task.info.battery, Some(crate::peripheral::Battery { level: 0, charging: true }));
        mouse.lock().unwrap().battery = Some((105, 0));
        let task = start_for_test(Box::new(fake(mouse.clone(), false)), miku, 0x1C57, true, temp("bat-over")).unwrap();
        assert_eq!(task.info.battery, None);
        assert!(task.info.problem.is_none() && task.info.editable);

        // ff aa refusal on 12 07 -> battery None, mouse stays editable.
        mouse.lock().unwrap().battery_refused = true;
        let task = start_for_test(Box::new(fake(mouse.clone(), false)), miku, 0x1C57, true, temp("bat-ref")).unwrap();
        assert_eq!(task.info.battery, None);
        assert!(task.info.problem.is_none() && task.info.editable);

        // 25% steps on older BATTERY_STEPS wireless mouse (Keris Wireless).
        let old = standard();
        old.lock().unwrap().battery = Some((3, 0));
        let task =
            start_for_test(Box::new(fake(old.clone(), false)), keris_wl, 0x1960, true, temp("bat-step")).unwrap();
        assert_eq!(task.info.battery, Some(crate::peripheral::Battery { level: 75, charging: false }));
        old.lock().unwrap().battery = Some((5, 0));
        let task =
            start_for_test(Box::new(fake(old.clone(), false)), keris_wl, 0x1960, true, temp("bat-step-bad")).unwrap();
        assert_eq!(task.info.battery, None);

        // Wired-only mouse never sends 12 07.
        let hid = fake(standard(), false);
        let _ = start_for_test(Box::new(hid.clone()), keris(), 0x195C, false, temp("bat-wired")).unwrap();
        assert!(hid.sent().iter().all(|r| r[..2] != GET_BATTERY));
    }
}
