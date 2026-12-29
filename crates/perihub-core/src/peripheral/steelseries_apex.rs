//! SteelSeries Apex Pro (1038:1610), Apex 7 (1612), Apex 7 TKL (1618), Apex 5 (161c) and Apex 9 TKL (1634):
//! the vendor collection on USB interface 1 (usage page ffc0). The protocol is in `docs/protocols/steelseries-apex.md`,
//! from facts found in OpenRGB (GPL: no code copied) and, for the OLED display of the first-generation models,
//! apex-tux (Unlicense). Reports: Apex Pro (#111), Apex 7 TKL (#364), Apex 9 TKL (#376).
//!
//! What it reads: the keyboard firmware (and, on first-generation models only, the LED controller firmware) and the
//! brightness. What it changes, as an experimental feature: the brightness (read back, backed up and undone like every
//! other change), and, for the session only, the colours of the keys, the way back to the keyboard's own lighting, and
//! (on first-generation models only) the OLED display. Those cannot be read, so they are sent one at a time under a
//! warning. Nothing is stored in the keyboard: no command that stores anything is listed. Profile select (`89`), region
//! (`f5`) and the serial number (`ff`) are never sent.
//!
//! Experimental, on the first-generation models only (made for the Apex 7 TKL): a lighting mode with a
//! colour per key ("Per key (PeriHub)", in the `3a` frame, or the keyboard's own lighting with `3b`), backed up and
//! undone like the brightness. The keyboard cannot be asked what it shows, so PeriHub reads back what it sent. It keeps
//! the colours per key and whether they are on in its settings folder, and sends them again once when the keyboard is
//! connected again: the keyboard forgets them at power off, and nothing of them is stored in it. The Apex 9 TKL keeps
//! its group lighting only.
//!
//! Only interface 1 is opened: the others carry what is typed.

use std::sync::Mutex;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use super::task::Driver;
use super::{
    BlindKind, BlindSetting, BlindValue, Command, Effect, Io, KeyAction, KeyColorLimits, Kind, Led, LedLimits, Limits,
    Model, Protocol, Reading, Settings,
};
use crate::color::Rgb;
use crate::error::{Error, Result};

const STEELSERIES: u16 = 0x1038;
const INTERFACE: i32 = 1;
const USAGE_PAGE: u16 = 0xFFC0;

/// An output report is 64 bytes after the report number; feature reports are 642 bytes on Gen 1 and 512 on Apex 9 TKL.
const OUTPUT_LEN: usize = 64;
const FEATURE_LEN_GEN1: usize = 642;
const FEATURE_LEN_APEX9: usize = 512;
/// OpenRGB waits 2 ms for the firmware and 100 ms for the brightness.
const TIMEOUT: Duration = Duration::from_millis(300);
/// The keyboard needs a moment before the brightness it was given can be read.
const SETTLE: Duration = Duration::from_millis(100);

const READ_VERSION: u8 = 0x90;
const READ_BRIGHTNESS: u8 = 0xA3;
const SET_BRIGHTNESS: u8 = 0x23;
const DIRECT_GEN1: u8 = 0x3A;
const DIRECT_GEN2: u8 = 0x40;
const ONBOARD_GEN1: u8 = 0x3B;
const ONBOARD_GEN3: u8 = 0x41;
const INIT_GEN3: u8 = 0x4B;
const DISPLAY: u8 = 0x61;
/// Firmware version from which Apex 9 TKL uses Gen 3 direct lighting (`4b` init, `40` colours, `41` onboard).
const GEN3_MIN_VERSION: (u32, u32, u32) = (1, 19, 7);
/// The brightness goes from 0 to 10, and the page shows tens of percent.
const MAX_BRIGHTNESS: u8 = 10;
/// What the answer of a keyboard without the brightness has in its second byte.
const UNSUPPORTED: u8 = 0xFF;

/// Everything PeriHub may send to first-generation models (Apex Pro, Apex 7, Apex 7 TKL, Apex 5).
pub const COMMANDS: &[Command] = &[
    Command { prefix: &[READ_VERSION, 0x00], at: 0, effect: Effect::Read, name: "read keyboard firmware" },
    Command { prefix: &[READ_VERSION, 0x01], at: 0, effect: Effect::Read, name: "read LED firmware" },
    Command { prefix: &[READ_BRIGHTNESS], at: 0, effect: Effect::Read, name: "read brightness" },
    Command { prefix: &[SET_BRIGHTNESS], at: 0, effect: Effect::Change, name: "brightness" },
    Command { prefix: &[DIRECT_GEN1], at: 0, effect: Effect::Change, name: "colours of the keys" },
    Command { prefix: &[ONBOARD_GEN1], at: 0, effect: Effect::Change, name: "back to the keyboard's own lighting" },
    Command { prefix: &[DISPLAY], at: 0, effect: Effect::Change, name: "picture on the display" },
];

/// Everything PeriHub may send to the Apex 9 TKL (`1038:1634`). Never includes `90 01` (LED firmware), `3a` (Gen 1
/// direct lighting), `61` (OLED display), `89` (select profile), `f5` (region), `ff` (serial) or any save command.
pub const APEX9_COMMANDS: &[Command] = &[
    Command { prefix: &[READ_VERSION, 0x00], at: 0, effect: Effect::Read, name: "read keyboard firmware" },
    Command { prefix: &[READ_BRIGHTNESS], at: 0, effect: Effect::Read, name: "read brightness" },
    Command { prefix: &[SET_BRIGHTNESS], at: 0, effect: Effect::Change, name: "brightness" },
    Command { prefix: &[DIRECT_GEN2], at: 0, effect: Effect::Change, name: "colours of the keys" },
    Command { prefix: &[ONBOARD_GEN1], at: 0, effect: Effect::Change, name: "back to the keyboard's own lighting" },
    Command { prefix: &[INIT_GEN3], at: 0, effect: Effect::Change, name: "initialise direct lighting" },
    Command { prefix: &[ONBOARD_GEN3], at: 0, effect: Effect::Change, name: "back to the keyboard's own lighting" },
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    Gen1,
    Apex9,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Params {
    pub family: Family,
}

const GEN1: Params = Params { family: Family::Gen1 };
const APEX9: Params = Params { family: Family::Apex9 };

const fn apex(product_ids: &'static [u16], name: &'static str, params: Params) -> Model {
    Model {
        vendor_id: STEELSERIES,
        product_ids,
        brand: "SteelSeries",
        name,
        kind: Kind::Keyboard,
        interface: Some(INTERFACE),
        usage_page: Some(USAGE_PAGE),
        protocol: Protocol::SteelSeriesApex(params),
    }
}

/// The models PeriHub drives on this vendor collection: the four first-generation keyboards and the Apex 9 TKL.
pub const MODELS: &[Model] = &[
    apex(&[0x1610], "Apex Pro", GEN1),
    apex(&[0x1612], "Apex 7", GEN1),
    apex(&[0x1618], "Apex 7 TKL", GEN1),
    apex(&[0x161C], "Apex 5", GEN1),
    apex(&[0x1634], "Apex 9 TKL", APEX9),
];

/// The keys of a colour frame, as OpenRGB sends them: HID usages, 112 of them. The keyboard picks the ones it has.
#[rustfmt::skip]
pub const KEYS: [u8; 112] = [
    0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0A, 0x0B, 0x0C, 0x0D, 0x0E, 0x0F,
    0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18, 0x19, 0x1A, 0x1B,
    0x1C, 0x1D, 0x1E, 0x1F, 0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27,
    0x28, 0x29, 0x2A, 0x2B, 0x2C, 0x2D, 0x2E, 0x2F, 0x30, 0x32, 0x33, 0x34,
    0x35, 0x36, 0x37, 0x38, 0x39, 0x3A, 0x3B, 0x3C, 0x3D, 0x3E, 0x3F, 0x40,
    0x41, 0x42, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49, 0x4A, 0x4B, 0x4C,
    0x4D, 0x4E, 0x4F, 0x50, 0x51, 0x52, 0x64, 0xE0, 0xE1, 0xE2, 0xE3, 0xE4,
    0xE5, 0xE6, 0xE7, 0xF0, 0x31, 0x87, 0x88, 0x89, 0x8A, 0x8B, 0x53, 0x54,
    0x55, 0x56, 0x57, 0x58, 0x59, 0x5A, 0x5B, 0x5C, 0x5D, 0x5E, 0x5F, 0x60,
    0x61, 0x62, 0x63, 0xFB,
];

/// Groups of keys that get one colour each: id and label.
pub const GROUPS: [(&str, &str); 7] = [
    ("keys-letters", "Letters"),
    ("keys-numbers", "Number row"),
    ("keys-functions", "Function keys (F1 to F12)"),
    ("keys-navigation", "Navigation keys and arrows"),
    ("keys-numpad", "Number pad"),
    ("keys-modifiers", "Modifiers and the SteelSeries key"),
    ("keys-other", "Other keys (Esc, Enter, Space, punctuation…)"),
];
/// The ids and the name of the choice that game lighting uses (see `crate::game_lighting::allow`).
pub(crate) const ALL_ID: &str = "colour-all";
pub(crate) const ONBOARD_ID: &str = "lighting";
pub(crate) const ONBOARD_NAME: &str = "Back to the keyboard's own lighting";
const DISPLAY_ID: &str = "display";
const DISPLAY_CLEAR: &str = "Clear the display";
const DISPLAY_FILL: &str = "Light every pixel";
const DISPLAY_TEST: &str = "Test pattern (frame, a big square top left, a small one top right)";

/// The lighting modes of the page (first-generation models). Neither number is sent: the keyboard's own lighting
/// is `3b`, the colours per key the `3a` frame.
pub const OWN_MODE: u8 = 0;
pub const PER_KEY: u8 = 0xFF;
const OWN_NAME: &str = "Keyboard's own lighting";
const PER_KEY_NAME: &str = "Per key (PeriHub)";

/// The colours per key on the page: a grid of a full-size ANSI/ISO keyboard, 22 columns (the main block, the
/// navigation keys, the number pad) and 6 rows, each cell the HID usage of its key (0: no key). PeriHub's own map,
/// from the key list above: the keyboard picks the keys it has, so the Apex 7 TKL shows no number pad.
pub const COLUMNS: usize = 22;
const ROWS: usize = 6;
pub const SLOTS: usize = COLUMNS * ROWS;
#[rustfmt::skip]
pub const LAYOUT: [[u8; COLUMNS]; ROWS] = [
    // Esc, F1 … F12; Print Screen, Scroll Lock, Pause.
    [0x29, 0, 0x3A, 0x3B, 0x3C, 0x3D, 0x3E, 0x3F, 0x40, 0x41, 0x42, 0x43, 0x44, 0x45, 0, 0x46, 0x47, 0x48, 0, 0, 0, 0],
    // `, 1 … 0, -, =, Backspace; Insert, Home, Page Up; Num Lock, /, *, -.
    [0x35, 0x1E, 0x1F, 0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x2D, 0x2E, 0x2A, 0, 0x49, 0x4A, 0x4B, 0x53, 0x54, 0x55, 0x56],
    // Tab, Q … P, [, ], \ (ANSI); Delete, End, Page Down; 7, 8, 9, +.
    [0x2B, 0x14, 0x1A, 0x08, 0x15, 0x17, 0x1C, 0x18, 0x0C, 0x12, 0x13, 0x2F, 0x30, 0x31, 0, 0x4C, 0x4D, 0x4E, 0x5F, 0x60, 0x61, 0x57],
    // Caps Lock, A … L, ;, ', # (ISO), Enter; 4, 5, 6.
    [0x39, 0x04, 0x16, 0x07, 0x09, 0x0A, 0x0B, 0x0D, 0x0E, 0x0F, 0x33, 0x34, 0x32, 0x28, 0, 0, 0, 0, 0x5C, 0x5D, 0x5E, 0],
    // Left Shift, \ (ISO), Z … /, right Shift; Up; 1, 2, 3, Enter.
    [0xE1, 0x64, 0x1D, 0x1B, 0x06, 0x19, 0x05, 0x11, 0x10, 0x36, 0x37, 0x38, 0xE5, 0, 0, 0, 0x52, 0, 0x59, 0x5A, 0x5B, 0x58],
    // Left Ctrl, Win, Alt, Space, right Alt, right Win, the SteelSeries key, right Ctrl; Left, Down, Right; 0, .
    [0xE0, 0xE3, 0xE2, 0, 0, 0, 0x2C, 0, 0, 0xE6, 0xE7, 0xF0, 0xE4, 0, 0, 0x50, 0x51, 0x4F, 0x62, 0, 0x63, 0],
];
/// The keys of the frame that are not on the grid (the Japanese keys, media play/pause) take the colour of the key
/// given here: the frame always carries all 112 keys.
const OFF_GRID: [(u8, u8); 6] = [(0x87, 0x2C), (0x88, 0x2C), (0x89, 0x2C), (0x8A, 0x2C), (0x8B, 0x2C), (0xFB, 0x48)];

/// The key under each cell of the grid, in its order: what the page names the cells by.
pub fn led_keys() -> Vec<Option<KeyAction>> {
    LAYOUT
        .iter()
        .flatten()
        .map(|&usage| match usage {
            0 => None,
            0xF0 => Some(KeyAction::Fn),
            u if (0xE0..=0xE7).contains(&u) => Some(KeyAction::Modifier { bit: 1 << (u - 0xE0) }),
            usage => Some(KeyAction::Key { usage }),
        })
        .collect()
}

/// The cell of the grid a key is in.
fn slot_of(usage: u8) -> Option<usize> {
    LAYOUT.iter().flatten().position(|&u| u != 0 && u == usage)
}

/// The colour a key of the frame gets from the colours per key.
fn per_key_colour(colors: &[Rgb], usage: u8) -> Rgb {
    let slot =
        slot_of(usage).or_else(|| OFF_GRID.iter().find(|(k, _)| *k == usage).and_then(|&(_, like)| slot_of(like)));
    slot.and_then(|i| colors.get(i).copied()).unwrap_or(Rgb::BLACK)
}

/// The index in [GROUPS] of the group a key is in.
pub fn group_of(usage: u8) -> usize {
    match usage {
        0x04..=0x1D => 0,
        0x1E..=0x27 => 1,
        0x3A..=0x45 => 2,
        0x46..=0x52 => 3,
        0x53..=0x63 => 4,
        0xE0..=0xE7 | 0xF0 => 5,
        _ => 6,
    }
}

/// The direct lighting feature report: all 112 keys, each with the colour `colour` gives it.
fn frame_of(colour: impl Fn(u8) -> Rgb, cmd: u8, feature_len: usize) -> Vec<u8> {
    let mut frame = vec![0u8; feature_len];
    frame[0] = cmd;
    frame[1] = KEYS.len() as u8;
    for (i, &key) in KEYS.iter().enumerate() {
        let at = 2 + 4 * i;
        frame[at] = key;
        frame[at + 1..at + 4].copy_from_slice(&colour(key).to_bytes());
    }
    frame
}

/// The feature report that gives every key the colour of its group.
fn colour_frame(groups: &[Rgb; GROUPS.len()], cmd: u8, feature_len: usize) -> Vec<u8> {
    frame_of(|key| groups[group_of(key)], cmd, feature_len)
}

/// The feature report that gives every key its colour per key (one for each cell of [LAYOUT]).
pub fn per_key_frame(colors: &[Rgb], cmd: u8, feature_len: usize) -> Vec<u8> {
    frame_of(|key| per_key_colour(colors, key), cmd, feature_len)
}

/// The Gen 3 direct-lighting initialisation feature report (`4b`), padded to the keyboard's feature report size.
fn init_frame(feature_len: usize) -> Vec<u8> {
    let mut frame = vec![0u8; feature_len];
    frame[0] = INIT_GEN3;
    frame
}

/// What PeriHub keeps of a keyboard's colours per key, by its key ("vvvv:pppp"), to send them again when it is
/// connected again.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Kept {
    on: bool,
    /// 3 bytes a cell of the grid.
    colors: Vec<u8>,
}

const FILE: &str = "steelseries-apex-colours.json";
static LOCK: Mutex<()> = Mutex::new(());

fn kept_path() -> std::path::PathBuf {
    crate::config::config_dir().join(FILE)
}

fn load_all() -> std::collections::BTreeMap<String, Kept> {
    std::fs::read(kept_path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn load(device: &str) -> Option<Kept> {
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    load_all().remove(device)
}

fn store(device: &str, kept: &Kept) {
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut all = load_all();
    all.insert(device.to_string(), kept.clone());
    let written = serde_json::to_vec_pretty(&all).map_err(|e| e.to_string()).and_then(|json| {
        std::fs::create_dir_all(crate::config::config_dir()).map_err(|e| e.to_string())?;
        crate::config::write_atomic(&kept_path(), &json).map_err(|e| e.to_string())
    });
    if let Err(e) = written {
        log::warn!("{device}: the colours per key could not be kept for the next connection: {e}");
    }
}

const WIDTH: usize = 128;
const HEIGHT: usize = 40;

/// The feature report with a picture of the display: 128 x 40 pixels, one bit each, row by row from the top, the
/// leftmost pixel in the highest bit of a byte, after the command and before a last zero.
fn picture(lit: impl Fn(usize, usize) -> bool) -> Vec<u8> {
    let mut report = vec![0u8; FEATURE_LEN_GEN1];
    report[0] = DISPLAY;
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            if lit(x, y) {
                report[1 + (y * WIDTH + x) / 8] |= 0x80 >> (x % 8);
            }
        }
    }
    report
}

/// A frame around the display, a big square in its top left corner and a small one in the top right: shows at a
/// glance whether the picture came out mirrored or upside down.
fn test_pattern(x: usize, y: usize) -> bool {
    let border = x == 0 || y == 0 || x == WIDTH - 1 || y == HEIGHT - 1;
    let big = (4..20).contains(&x) && (4..20).contains(&y);
    let small = (WIDTH - 12..WIDTH - 4).contains(&x) && (4..12).contains(&y);
    border || big || small
}

/// The text of a version answer: after the echo of the command if the answer has one, up to the first zero. A version
/// has at least two dots, as in OpenRGB's reading of it, and is printable.
fn version(reply: &[u8]) -> Option<String> {
    let body = reply.strip_prefix(&[READ_VERSION]).unwrap_or(reply);
    let body = &body[body.iter().position(|&b| b != 0)?..];
    let text = &body[..body.iter().position(|&b| b == 0).unwrap_or(body.len())];
    let printable = text.iter().all(|b| (0x20..0x7F).contains(b));
    (printable && text.len() <= 32 && text.iter().filter(|&&b| b == b'.').count() >= 2)
        .then(|| String::from_utf8_lossy(text).into_owned())
}

/// Parses `major.minor.patch` from a firmware version string (such as `"1.19.7"`).
fn parse_version(text: &str) -> Option<(u32, u32, u32)> {
    let mut parts = text.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next()?.parse().ok()?;
    if !parts.all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit())) {
        return None;
    }
    Some((major, minor, patch))
}

/// What the brightness read answered.
#[derive(Debug, PartialEq, Eq)]
enum Brightness {
    Level(u8),
    /// The keyboard has no brightness to read: OpenRGB then leaves it alone.
    Unsupported,
    Odd,
}

fn brightness(reply: &[u8]) -> Brightness {
    match (reply[1], reply[2]) {
        (UNSUPPORTED, _) => Brightness::Unsupported,
        (0, level) if level <= MAX_BRIGHTNESS => Brightness::Level(level),
        _ => Brightness::Odd,
    }
}

/// A request, padded with zeros to a whole output report.
fn request(bytes: &[u8]) -> [u8; OUTPUT_LEN] {
    let mut report = [0u8; OUTPUT_LEN];
    report[..bytes.len()].copy_from_slice(bytes);
    report
}

enum BrightnessAccess {
    Unknown,
    Readable,
    Unavailable(&'static str),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Generation {
    Gen1,
    Gen2,
    Gen3,
}

pub struct Apex {
    params: Params,
    /// The firmware, read once: the keyboard and (on Gen 1) the LED controller.
    versions: Option<(String, Option<String>)>,
    /// The resolved protocol generation (fixed to Gen 1 on Gen 1 models; selected from firmware on Apex 9 TKL).
    generation: Option<Generation>,
    /// On Gen 3 firmware, whether the `4b` init feature report has been sent since opening or returning to onboard.
    direct_ready: bool,
    /// Keep the reason across refreshes without repeating an unanswered request.
    brightness: BrightnessAccess,
    /// The colour of each group as it was sent: the keyboard cannot be asked what it shows. A group never sent is dark.
    groups: [Rgb; GROUPS.len()],
    /// "vvvv:pppp", for the colours per key kept between connections.
    device: String,
    /// The colours per key, one for each cell of [LAYOUT].
    colors: Vec<Rgb>,
    /// The colours per key are wanted on.
    on: bool,
    /// They are to be sent once, in full, as soon as the keyboard answered (it was connected again).
    due: bool,
}

impl Apex {
    pub fn new(params: Params) -> Self {
        let generation = match params.family {
            Family::Gen1 => Some(Generation::Gen1),
            Family::Apex9 => None,
        };
        Self {
            params,
            versions: None,
            generation,
            direct_ready: false,
            brightness: BrightnessAccess::Unknown,
            groups: [Rgb::BLACK; GROUPS.len()],
            device: String::new(),
            colors: vec![Rgb::WHITE; SLOTS],
            on: false,
            due: false,
        }
    }

    /// The colours per key are offered on the first-generation models only.
    fn per_key(&self) -> bool {
        self.params.family == Family::Gen1
    }

    fn keep(&self) {
        if !self.device.is_empty() {
            let colors = self.colors.iter().flat_map(|c| c.to_bytes()).collect();
            store(&self.device, &Kept { on: self.on, colors });
        }
    }

    /// The command that gives the keyboard its own lighting back, for the generation read from its firmware.
    fn onboard_cmd(&self) -> Result<u8> {
        match self.generation {
            Some(Generation::Gen1 | Generation::Gen2) => Ok(ONBOARD_GEN1),
            Some(Generation::Gen3) => Ok(ONBOARD_GEN3),
            None => Err(Error::Invalid("the keyboard's firmware has not been read yet".into())),
        }
    }

    /// Sends the colours per key in one direct lighting frame (after the Gen 3 initialisation when it is due).
    fn send_per_key(&mut self, io: &mut Io, colors: &[Rgb]) -> Result<()> {
        let Some(generation) = self.generation else {
            return Err(Error::Invalid("the keyboard's firmware has not been read yet".into()));
        };
        if generation == Generation::Gen3 && !self.direct_ready {
            io.send(&init_frame(self.feature_len()), true)?;
            self.direct_ready = true;
        }
        io.send(&per_key_frame(colors, self.direct_cmd(), self.feature_len()), true)
    }

    fn feature_len(&self) -> usize {
        match self.params.family {
            Family::Gen1 => FEATURE_LEN_GEN1,
            Family::Apex9 => FEATURE_LEN_APEX9,
        }
    }

    fn has_display(&self) -> bool {
        self.params.family == Family::Gen1
    }

    fn direct_cmd(&self) -> u8 {
        match self.params.family {
            Family::Gen1 => DIRECT_GEN1,
            Family::Apex9 => DIRECT_GEN2,
        }
    }

    fn ask(io: &mut Io, bytes: &[u8], answers: impl Fn(&[u8]) -> bool) -> Result<[u8; OUTPUT_LEN]> {
        let mut reply = [0u8; OUTPUT_LEN];
        io.output_exchange(&request(bytes), &mut reply, TIMEOUT, answers)?;
        Ok(reply)
    }

    /// The firmware, asked twice if the first request got no answer. The LED controller's version is asked only on
    /// first-generation models (Gen 2+ models report only keyboard firmware and ignore `90 01`).
    fn read_versions(&self, io: &mut Io) -> Result<Option<(String, Option<String>)>> {
        let is_version = |r: &[u8]| r[0] == READ_VERSION || r[0].is_ascii_digit();
        let mut keyboard = None;
        for _ in 0..2 {
            match Self::ask(io, &[READ_VERSION, 0x00], is_version) {
                Ok(reply) => {
                    keyboard = Some(reply);
                    break;
                }
                Err(Error::Timeout) => {}
                Err(e) => return Err(e),
            }
        }
        let Some(keyboard) = keyboard else { return Ok(None) };
        let Some(text) = version(&keyboard) else {
            return Err(Error::Protocol(format!(
                "the firmware answer {} does not look like a version",
                super::hex(&keyboard[..16])
            )));
        };
        if self.params.family == Family::Apex9 && parse_version(&text).is_none() {
            return Err(Error::Protocol(format!("the firmware version {text} cannot be parsed as major.minor.patch")));
        }
        let led = match self.params.family {
            Family::Gen1 => match Self::ask(io, &[READ_VERSION, 0x01], is_version) {
                Ok(reply) => version(&reply),
                Err(Error::Timeout) => None,
                Err(e) => return Err(e),
            },
            Family::Apex9 => None,
        };
        Ok(Some((text, led)))
    }

    fn send_output(io: &mut Io, bytes: &[u8]) -> Result<()> {
        io.send(&request(bytes), false)
    }

    fn send_direct(&mut self, io: &mut Io, groups: [Rgb; GROUPS.len()]) -> Result<()> {
        let Some(generation) = self.generation else {
            return Err(Error::Invalid("the keyboard's firmware has not been read yet".into()));
        };
        if generation == Generation::Gen3 && !self.direct_ready {
            io.send(&init_frame(self.feature_len()), true)?;
            self.direct_ready = true;
        }
        io.send(&colour_frame(&groups, self.direct_cmd(), self.feature_len()), true)?;
        self.groups = groups;
        Ok(())
    }

    fn send_blind_choice(&mut self, io: &mut Io, id: &str, name: &str) -> Result<()> {
        match (id, name) {
            (ONBOARD_ID, ONBOARD_NAME) => {
                let cmd = self.onboard_cmd()?;
                Self::send_output(io, &[cmd])?;
                // The keyboard's own lighting is back: the colours sent before are gone with it, and Gen 3 firmware
                // needs `4b` again before the next direct-lighting frame.
                self.groups = [Rgb::BLACK; GROUPS.len()];
                self.direct_ready = false;
                self.on = false;
                self.due = false;
                Ok(())
            }
            (DISPLAY_ID, DISPLAY_CLEAR) if self.has_display() => io.send(&picture(|_, _| false), true),
            (DISPLAY_ID, DISPLAY_FILL) if self.has_display() => io.send(&picture(|_, _| true), true),
            (DISPLAY_ID, DISPLAY_TEST) if self.has_display() => io.send(&picture(test_pattern), true),
            _ => Err(Error::Invalid(format!("{name} is not a value of {id} on this keyboard"))),
        }
    }

    /// The lighting change on the first-generation models: the brightness and the colours per key.
    fn apply_per_key(&mut self, io: &mut Io, from: &Settings, to: &Settings) -> Result<()> {
        let (Some(old), Some(new)) = (from.leds.first(), to.leds.first()) else {
            return Err(Error::Invalid("this keyboard has only its lighting to change".into()));
        };
        if from.leds.len() != 1 || to.leds.len() != 1 || from.dpi_levels != to.dpi_levels || from.options != to.options
        {
            return Err(Error::Invalid("this keyboard has only its lighting to change".into()));
        }
        if !matches!(new.mode, OWN_MODE | PER_KEY) {
            return Err(Error::Invalid(format!("lighting mode {}", new.mode)));
        }
        if to.key_colors.len() != SLOTS {
            return Err(Error::Invalid(format!("this keyboard has {SLOTS} colours per key")));
        }
        if new.brightness != old.brightness {
            let percent = new.brightness.ok_or_else(|| Error::Invalid("brightness".into()))?;
            if percent % 10 != 0 || percent / 10 > MAX_BRIGHTNESS {
                return Err(Error::Invalid(format!("brightness {percent} %: in tens, up to 100")));
            }
            Self::send_output(io, &[SET_BRIGHTNESS, percent / 10])?;
            std::thread::sleep(SETTLE);
        }
        let want_on = new.mode == PER_KEY;
        let changed = to.key_colors != self.colors;
        let was_on = self.on || old.mode == PER_KEY;
        if was_on && !want_on {
            let cmd = self.onboard_cmd()?;
            Self::send_output(io, &[cmd])?;
            self.on = false;
            self.due = false;
            self.direct_ready = false;
        }
        if want_on && (!self.on || changed || self.due) {
            self.send_per_key(io, &to.key_colors)?;
            self.on = true;
            self.due = false;
        }
        self.colors = to.key_colors.clone();
        self.keep();
        Ok(())
    }
}

impl Driver for Apex {
    fn commands(&self) -> Vec<Command> {
        match self.params.family {
            Family::Gen1 => COMMANDS.to_vec(),
            Family::Apex9 => APEX9_COMMANDS.to_vec(),
        }
    }

    fn source(&self) -> &'static str {
        match self.params.family {
            Family::Gen1 => "OpenRGB (facts only) and apex-tux",
            Family::Apex9 => "OpenRGB (facts only)",
        }
    }

    fn profiles(&self) -> u8 {
        1
    }

    fn can_save(&self) -> bool {
        false
    }

    fn blind_settings(&self) -> Vec<BlindSetting> {
        let color = |id, label| BlindSetting::new(id, label, BlindKind::Color);
        let mut settings = vec![color(ALL_ID, "Whole keyboard, one colour")];
        settings.extend(GROUPS.iter().map(|&(id, label)| color(id, label)));
        settings.push(BlindSetting::new(
            ONBOARD_ID,
            "Lighting",
            BlindKind::Choice { values: vec![ONBOARD_NAME.to_string()] },
        ));
        if self.has_display() {
            settings.push(BlindSetting::new(
                DISPLAY_ID,
                "Display",
                BlindKind::Choice {
                    values: vec![DISPLAY_CLEAR.to_string(), DISPLAY_FILL.to_string(), DISPLAY_TEST.to_string()],
                },
            ));
        }
        settings
    }

    fn send_blind(&mut self, io: &mut Io, id: &str, value: &BlindValue) -> Result<()> {
        log::info!("SteelSeries Apex: {id} ← {value:?}");
        match (id, value) {
            (ALL_ID, BlindValue::Color(color)) => {
                self.send_direct(io, [*color; GROUPS.len()])?;
                // The group colours take over the keys for this session; the colours per key kept for the next
                // connection stay as they are.
                self.on = false;
                self.due = false;
            }
            (group, BlindValue::Color(color)) if GROUPS.iter().any(|(g, _)| *g == group) => {
                let index = GROUPS.iter().position(|(g, _)| *g == group).expect("found above");
                let mut groups = self.groups;
                groups[index] = *color;
                self.send_direct(io, groups)?;
                self.on = false;
                self.due = false;
            }
            (id, BlindValue::Choice(name)) => {
                self.send_blind_choice(io, id, name)?;
            }
            (id, _) => {
                return Err(Error::Invalid(format!("{id} is not a setting of this keyboard, or not of this kind")));
            }
        }
        Ok(())
    }

    fn read(&mut self, io: &mut Io) -> Result<Reading> {
        // For the test report, at every pass.
        let _ = io.report_descriptor();
        let first = self.versions.is_none();
        if first {
            match self.read_versions(io) {
                Ok(Some(versions)) => {
                    if self.params.family == Family::Apex9 {
                        let parsed = parse_version(&versions.0).expect("checked in read_versions");
                        self.generation =
                            Some(if parsed >= GEN3_MIN_VERSION { Generation::Gen3 } else { Generation::Gen2 });
                    }
                    self.versions = Some(versions);
                }
                // Off, or busy with another program: the page and its test report show it, and it is read again every few
                // seconds.
                Ok(None) => {
                    io.forbid_changes();
                    return Ok(Reading {
                        details: vec![(
                            "Status".into(),
                            "no answer yet: if the keyboard is plugged in, is SteelSeries GG closed? Please send a test report"
                                .into(),
                        )],
                        ..Default::default()
                    });
                }
                Err(Error::Protocol(problem)) => {
                    return Ok(Reading { problem: Some(problem), ..Default::default() });
                }
                Err(e) => return Err(e),
            }
        }
        let (firmware, led) = self.versions.clone().expect("read above");
        let protocol_note = match self.generation.expect("set when versions read") {
            Generation::Gen1 => "first generation (colours in feature report 3a)",
            Generation::Gen2 => "second generation (colours in feature report 40, back to onboard 3b)",
            Generation::Gen3 => "third generation (init 4b, colours in feature report 40, back to onboard 41)",
        };
        let mut details = vec![("Protocol".to_string(), protocol_note.to_string())];
        if let Some(led) = led {
            details.push(("LED controller firmware".into(), led));
        }
        let mut reading = Reading { firmware: Some(firmware), ..Default::default() };
        let mut level = None;
        // The brightness is asked every time (the keys of the keyboard change it), once it answered.
        let readable = matches!(self.brightness, BrightnessAccess::Readable);
        if first || readable {
            match Self::ask(io, &[READ_BRIGHTNESS], |r| r[0] == READ_BRIGHTNESS) {
                Ok(reply) => match brightness(&reply) {
                    Brightness::Level(l) => {
                        self.brightness = BrightnessAccess::Readable;
                        level = Some(l * 10);
                        reading.settings.leds = vec![Led { mode: 0, brightness: Some(l * 10), color: Rgb::default() }];
                        reading.limits = Limits {
                            leds: vec![LedLimits {
                                name: "Backlight".into(),
                                modes: Vec::new(),
                                brightness_step: Some(10),
                                color: false,
                            }],
                            ..Default::default()
                        };
                    }
                    Brightness::Unsupported => {
                        self.brightness = BrightnessAccess::Unavailable("not read: the keyboard says it has none");
                    }
                    Brightness::Odd => {
                        reading.problem = Some(format!(
                            "the brightness answer {} does not look as documented (a3 00 and a level from 0 to 10)",
                            super::hex(&reply[..4])
                        ))
                    }
                },
                // A keyboard that answered before and stops is gone: the manager opens it again when it is back.
                Err(Error::Timeout) if readable => return Err(Error::Timeout),
                Err(Error::Timeout) => self.brightness = BrightnessAccess::Unavailable("not read: no answer"),
                Err(e) => return Err(e),
            }
        }
        if let BrightnessAccess::Unavailable(reason) = self.brightness {
            details.push(("Brightness".into(), reason.into()));
        }
        if self.per_key() && reading.problem.is_none() {
            // What PeriHub sent is what the keyboard shows: it cannot be asked.
            let live = self.on && io.changes_allowed() && !crate::writes::read_only();
            let mode = if live { PER_KEY } else { OWN_MODE };
            reading.settings.leds = vec![Led { mode, brightness: level, color: Rgb::default() }];
            reading.settings.key_colors = self.colors.clone();
            reading.limits = Limits {
                leds: vec![LedLimits {
                    name: "Lighting".into(),
                    modes: vec![(OWN_MODE, OWN_NAME), (PER_KEY, PER_KEY_NAME)],
                    brightness_step: level.map(|_| 10),
                    color: false,
                }],
                key_colors: Some(KeyColorLimits {
                    columns: COLUMNS as u8,
                    keys: led_keys(),
                    note: "Keys on PeriHub's map of a full-size keyboard (the keyboard lights the keys it has: no number pad on the Apex 7 TKL). The colours show in the \"Per key (PeriHub)\" mode, sent in one frame and sent again when the keyboard is connected again; nothing of it is stored in the keyboard.".into(),
                    map: None,
                    show_mode: Some(PER_KEY),
                }),
                ..Default::default()
            };
        }
        reading.details = details;
        Ok(reading)
    }

    fn apply(&mut self, io: &mut Io, from: &Settings, to: &Settings) -> Result<()> {
        if self.per_key() {
            return self.apply_per_key(io, from, to);
        }
        let (Some(old), Some(new)) = (from.leds.first(), to.leds.first()) else {
            return Err(Error::Invalid("this keyboard has only its brightness to change".into()));
        };
        if from.leds.len() != 1 || to.leds.len() != 1 || from.dpi_levels != to.dpi_levels || from.options != to.options
        {
            return Err(Error::Invalid("this keyboard has only its brightness to change".into()));
        }
        if new.brightness != old.brightness {
            let percent = new.brightness.ok_or_else(|| Error::Invalid("brightness".into()))?;
            if percent % 10 != 0 || percent / 10 > MAX_BRIGHTNESS {
                return Err(Error::Invalid(format!("brightness {percent} %: in tens, up to 100")));
            }
            Self::send_output(io, &[SET_BRIGHTNESS, percent / 10])?;
            std::thread::sleep(SETTLE);
        }
        Ok(())
    }

    fn save(&mut self, _io: &mut Io) -> Result<()> {
        Err(Error::Invalid("PeriHub does not save anything to the memory of this keyboard".into()))
    }

    fn identify(&mut self, vendor_id: u16, product_id: u16) {
        if !self.per_key() {
            return;
        }
        self.device = format!("{vendor_id:04x}:{product_id:04x}");
        if let Some(kept) = load(&self.device) {
            if kept.colors.len() == SLOTS * 3 {
                self.colors = kept.colors.as_chunks::<3>().0.iter().map(|c| Rgb::from_bytes(c)).collect();
            }
            self.on = kept.on;
            self.due = kept.on;
        }
    }

    /// Connected again with the colours per key on: they are sent once, in full, as soon as the keyboard answered.
    fn keep_alive(&mut self, io: &mut Io) -> Result<Option<Duration>> {
        if !self.due || !self.on || self.versions.is_none() || !io.changes_allowed() || crate::writes::read_only() {
            return Ok(None);
        }
        self.due = false;
        let colors = self.colors.clone();
        match self.send_per_key(io, &colors) {
            Ok(()) => log::info!("SteelSeries Apex {}: the colours per key were sent again", self.device),
            Err(e @ (Error::Timeout | Error::Protocol(_) | Error::Invalid(_) | Error::ReadOnly)) => {
                log::warn!("SteelSeries Apex {}: the colours per key could not be sent again: {e}", self.device);
            }
            Err(e) => return Err(e),
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::super::fake::FakeHid;
    use super::super::task::start_for_test;
    use super::super::{find, opened_on_linux};
    use super::*;

    struct State {
        level: u8,
        /// The second byte of the brightness answer: 0 is an answer, ff says the keyboard has none.
        status: u8,
        /// The version answers start with the echo of the command.
        echo: bool,
        firmware: &'static str,
        led: &'static str,
        /// Does not answer at all.
        silent: bool,
        ignore_brightness: bool,
        /// Ignores the brightness it is given.
        deaf: bool,
    }

    type Shared = Arc<Mutex<State>>;

    fn state() -> Shared {
        Arc::new(Mutex::new(State {
            level: 8,
            status: 0,
            echo: true,
            firmware: "1.2.3",
            led: "4.5.6",
            silent: false,
            ignore_brightness: false,
            deaf: false,
        }))
    }

    /// A SteelSeries Apex keyboard as OpenRGB describes it: every output request is 64 bytes, every answer is 64 bytes,
    /// and every feature report must match `expected_feature_len`.
    fn keyboard_for(state: Shared, allow_led_version: bool, expected_feature_len: usize) -> FakeHid {
        let hid = FakeHid::new(move |req: &[u8]| {
            let mut s = state.lock().unwrap();
            assert_eq!(req.len(), OUTPUT_LEN, "{req:02x?}");
            if s.silent || (req[0] == READ_BRIGHTNESS && s.ignore_brightness) {
                return Vec::new();
            }
            let mut answer = vec![0u8; OUTPUT_LEN];
            let text = |answer: &mut Vec<u8>, text: &str| {
                let at = usize::from(s.echo);
                if s.echo {
                    answer[0] = READ_VERSION;
                }
                answer[at..at + text.len()].copy_from_slice(text.as_bytes());
            };
            match (req[0], req[1]) {
                (READ_VERSION, 0) => text(&mut answer, s.firmware),
                (READ_VERSION, 1) if allow_led_version => text(&mut answer, s.led),
                (READ_BRIGHTNESS, _) => answer[..3].copy_from_slice(&[READ_BRIGHTNESS, s.status, s.level]),
                (SET_BRIGHTNESS, level) => {
                    if !s.deaf {
                        s.level = level;
                    }
                    return Vec::new();
                }
                (ONBOARD_GEN1, _) => return Vec::new(),
                (ONBOARD_GEN3, _) if !allow_led_version => return Vec::new(),
                other => panic!("unexpected output request {other:02x?}"),
            }
            vec![answer]
        });
        hid.0.lock().unwrap().on_feature = Some(Box::new(move |report: &[u8]| {
            assert_eq!(report.len(), expected_feature_len, "feature report size mismatch");
            Vec::new()
        }));
        hid
    }

    fn keyboard(state: Shared) -> FakeHid {
        keyboard_for(state, true, FEATURE_LEN_GEN1)
    }

    fn temp(name: &str) -> std::path::PathBuf {
        let root = std::env::temp_dir().join(format!("perihub-test-apex-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        root
    }

    fn open(state: &Shared, name: &str, changes: bool) -> (super::super::task::PeripheralTask, FakeHid) {
        open_as(0x1610, state, name, changes)
    }

    fn open_as(id: u16, state: &Shared, name: &str, changes: bool) -> (super::super::task::PeripheralTask, FakeHid) {
        let hid = keyboard(state.clone());
        let model = find(STEELSERIES, id).unwrap();
        let task = start_for_test(Box::new(hid.clone()), model, id, changes, temp(name)).unwrap();
        (task, hid)
    }

    static KEPT_TEST_LOCK: Mutex<()> = Mutex::new(());

    fn forget_kept() {
        let _ = std::fs::remove_file(kept_path());
    }

    /// The colour of a key in a direct lighting frame.
    fn colour_in(frame: &[u8], key: u8) -> Rgb {
        let i = KEYS.iter().position(|&k| k == key).unwrap();
        assert_eq!(frame[2 + 4 * i], key);
        Rgb::from_bytes(&frame[3 + 4 * i..6 + 4 * i])
    }

    fn open_apex9(state: &Shared, name: &str, changes: bool) -> (super::super::task::PeripheralTask, FakeHid) {
        let hid = keyboard_for(state.clone(), false, FEATURE_LEN_APEX9);
        let model = find(STEELSERIES, 0x1634).unwrap();
        let task = start_for_test(Box::new(hid.clone()), model, 0x1634, changes, temp(name)).unwrap();
        (task, hid)
    }

    /// The reports sent that change something: feature reports, and the output reports that are not reads.
    fn changes_of(hid: &FakeHid, commands: &[Command]) -> Vec<Vec<u8>> {
        hid.sent()
            .into_iter()
            .filter(|r| commands.iter().any(|c| r.starts_with(c.prefix) && c.effect != Effect::Read))
            .collect()
    }

    fn changes(hid: &FakeHid) -> Vec<Vec<u8>> {
        changes_of(hid, COMMANDS)
    }

    fn apex9_changes(hid: &FakeHid) -> Vec<Vec<u8>> {
        changes_of(hid, APEX9_COMMANDS)
    }

    const RED: Rgb = Rgb { r: 0xff, g: 0, b: 0 };
    const BLUE: Rgb = Rgb { r: 0, g: 0, b: 0xff };

    #[test]
    fn the_five_models_are_keyboards_on_interface_1_and_the_others_of_the_family_are_left_out() {
        for (id, name) in [
            (0x1610, "Apex Pro"),
            (0x1612, "Apex 7"),
            (0x1618, "Apex 7 TKL"),
            (0x161C, "Apex 5"),
            (0x1634, "Apex 9 TKL"),
        ] {
            let m = find(STEELSERIES, id).unwrap();
            assert_eq!((m.name, m.kind, m.interface, m.usage_page), (name, Kind::Keyboard, Some(1), Some(0xFFC0)));
            assert!(matches!(m.protocol, Protocol::SteelSeriesApex(_)));
            assert!(opened_on_linux(m), "{name}: only interface 1 is opened, it carries no typing");
        }
        // The Apex Pro TKL changes protocol with its firmware, the Apex Pro 3 has another display, the Apex 3 TKL
        // has its own driver, and the other models are not added yet.
        for id in [0x1614, 0x1640, 0x1622, 0x161A, 0x1628, 0x1630] {
            assert!(find(STEELSERIES, id).is_none(), "{id:04x}");
        }
    }

    #[test]
    fn the_list_of_commands_holds_the_documented_ones_and_nothing_of_the_other_generations() {
        let gen1 = Apex::new(GEN1).commands();
        let gen1_firsts: Vec<u8> = gen1.iter().map(|c| c.prefix[0]).collect();
        for sent in [0x90, 0xA3, 0x23, 0x3A, 0x3B, 0x61] {
            assert!(gen1_firsts.contains(&sent), "{sent:02x}");
        }
        // Gen 2 and 3 (colours, back to the profile, initialisation), the region, the serial number and the profile select.
        let gen1_io = Io::new(Box::new(keyboard(state())), gen1.clone(), true);
        for never in [0x40, 0x41, 0x4B, 0xF5, 0xFF, 0x89] {
            assert!(!gen1_firsts.contains(&never), "{never:02x}");
            assert!(gen1_io.check(&[never]).is_err(), "Gen 1 must refuse {never:02x}");
        }
        assert_eq!(gen1.iter().filter(|c| c.effect == Effect::Read).count(), 3);
        assert!(gen1.iter().all(|c| c.effect != Effect::Save), "nothing is stored in the keyboard");

        let apex9 = Apex::new(APEX9).commands();
        let apex9_firsts: Vec<u8> = apex9.iter().map(|c| c.prefix[0]).collect();
        for sent in [0x90, 0xA3, 0x23, 0x40, 0x3B, 0x4B, 0x41] {
            assert!(apex9_firsts.contains(&sent), "{sent:02x}");
        }
        let apex9_io = Io::new(Box::new(keyboard_for(state(), false, FEATURE_LEN_APEX9)), apex9.clone(), true);
        for never in [0x3A, 0x61, 0xF5, 0xFF, 0x89] {
            assert!(!apex9_firsts.contains(&never), "{never:02x}");
            assert!(apex9_io.check(&[never]).is_err(), "Apex 9 TKL must refuse {never:02x}");
        }
        assert!(apex9_io.check(&[READ_VERSION, 0x01]).is_err(), "Apex 9 TKL must never send LED firmware query 90 01");
        assert_eq!(apex9.iter().filter(|c| c.effect == Effect::Read).count(), 2);
        assert!(apex9.iter().all(|c| c.effect != Effect::Save), "nothing is stored in the keyboard");
    }

    #[test]
    fn reads_the_firmware_and_the_brightness_as_documented_with_or_without_the_echo_and_only_reads() {
        for echo in [true, false] {
            let s = state();
            s.lock().unwrap().echo = echo;
            let (task, hid) = open(&s, "read", true);
            let info = &task.info;
            assert_eq!(info.firmware.as_deref(), Some("1.2.3"), "echo {echo}");
            assert!(info.details.contains(&("LED controller firmware".into(), "4.5.6".into())), "{:?}", info.details);
            assert_eq!(info.settings.leds, [Led { mode: 0, brightness: Some(80), color: Rgb::default() }]);
            assert_eq!(info.limits.leds[0].brightness_step, Some(10));
            assert_eq!(info.limits.leds[0].modes, [(OWN_MODE, OWN_NAME), (PER_KEY, PER_KEY_NAME)]);
            assert!(!info.limits.leds[0].color, "no built-in effect or colour of its own");
            assert_eq!(info.settings.key_colors.len(), SLOTS);
            assert_eq!(info.limits.key_colors.as_ref().unwrap().keys.len(), SLOTS);
            assert_eq!(info.problem, None);
            assert!(info.editable && info.readable && !info.can_save && !info.changes_stay);
            assert!(changes(&hid).is_empty());
            for req in hid.sent() {
                assert!(COMMANDS.iter().any(|c| c.effect == Effect::Read && req.starts_with(c.prefix)), "{req:02x?}");
            }
            let _ = std::fs::remove_dir_all(task.backups());
        }
    }

    #[test]
    fn a_connection_that_may_not_change_anything_sends_only_reads() {
        let s = state();
        let (mut task, hid) = open(&s, "readonly", false);
        assert!(!task.info.editable);
        let mut wanted = task.info.settings.clone();
        wanted.leds[0].brightness = Some(30);
        assert!(task.change(&wanted, false, None).is_err());
        let mut wanted = task.info.settings.clone();
        wanted.leds[0].mode = PER_KEY;
        assert!(task.change(&wanted, false, None).is_err());
        for (id, value) in [
            (ALL_ID, BlindValue::Color(RED)),
            (GROUPS[0].0, BlindValue::Color(RED)),
            (ONBOARD_ID, BlindValue::Choice(ONBOARD_NAME.into())),
            (DISPLAY_ID, BlindValue::Choice(DISPLAY_CLEAR.into())),
        ] {
            assert!(task.set_blind(id, &value).is_err(), "{id}");
        }
        assert!(changes(&hid).is_empty());
        let _ = std::fs::remove_dir_all(task.backups());
    }

    #[test]
    fn a_brightness_change_is_read_back_and_undone_unless_kept() {
        let s = state();
        let (mut task, hid) = open(&s, "brightness", true);
        let mut wanted = task.info.settings.clone();
        wanted.leds[0].brightness = Some(30);
        task.change(&wanted, false, None).unwrap();
        let sent = changes(&hid);
        assert_eq!(sent.len(), 1);
        assert_eq!(&sent[0][..2], &[SET_BRIGHTNESS, 3]);
        assert!(sent[0][2..].iter().all(|&b| b == 0));
        assert_eq!(task.info.settings, wanted, "read back");
        assert_eq!(s.lock().unwrap().level, 3);
        // Not kept: put back, as it was read.
        task.expire_undo();
        crate::worker::DeviceTask::tick(&mut task).unwrap();
        assert_eq!(s.lock().unwrap().level, 8);
        assert_eq!(task.info.settings.leds[0].brightness, Some(80));
        let _ = std::fs::remove_dir_all(task.backups());
    }

    #[test]
    fn a_brightness_the_keyboard_ignores_is_reported_and_put_back() {
        let s = state();
        let (mut task, _hid) = open(&s, "deaf", true);
        s.lock().unwrap().deaf = true;
        let mut wanted = task.info.settings.clone();
        wanted.leds[0].brightness = Some(30);
        let error = task.change(&wanted, false, None).unwrap_err().to_string();
        assert!(error.contains("reads back"), "{error}");
        assert_eq!(task.info.settings.leds[0].brightness, Some(80));
        let _ = std::fs::remove_dir_all(task.backups());
    }

    #[test]
    fn only_tens_of_percent_up_to_a_hundred_are_accepted() {
        let s = state();
        let (mut task, hid) = open(&s, "steps", true);
        for bad in [35, 110] {
            let mut wanted = task.info.settings.clone();
            wanted.leds[0].brightness = Some(bad);
            assert!(task.change(&wanted, false, None).is_err(), "{bad}");
        }
        assert!(changes(&hid).is_empty());
        let _ = std::fs::remove_dir_all(task.backups());
    }

    #[test]
    fn an_unanswered_brightness_read_stays_in_the_report_after_refresh() {
        let s = state();
        s.lock().unwrap().ignore_brightness = true;
        let (mut task, hid) = open(&s, "brightness-timeout", true);
        let before = hid.sent().len();
        let refreshed = task.info().unwrap();
        assert!(refreshed.details.contains(&("Brightness".into(), "not read: no answer".into())));
        assert_eq!(refreshed.settings.leds[0].brightness, None);
        assert_eq!(refreshed.limits.leds[0].brightness_step, None, "the brightness is not offered");
        assert_eq!(hid.sent().len(), before);
        let _ = std::fs::remove_dir_all(task.backups());
    }

    #[test]
    fn a_keyboard_without_a_brightness_is_shown_without_one_and_keeps_its_colours() {
        let s = state();
        s.lock().unwrap().status = UNSUPPORTED;
        let (mut task, hid) = open(&s, "nobrightness", true);
        assert_eq!(task.info.settings.leds[0].brightness, None);
        assert_eq!(task.info.limits.leds[0].brightness_step, None, "the brightness is not offered");
        assert!(task.info.details.iter().any(|(k, _)| k == "Brightness"), "{:?}", task.info.details);
        assert_eq!(task.info.problem, None);
        assert!(task.info.editable);
        // Read again by the refresh: no new request for the brightness.
        let before = hid.sent().len();
        let details = task.info.details.clone();
        assert_eq!(task.info().unwrap().details, details);
        assert_eq!(hid.sent().len(), before);
        task.set_blind(ALL_ID, &BlindValue::Color(RED)).unwrap();
        let _ = std::fs::remove_dir_all(task.backups());
    }

    #[test]
    fn answers_that_do_not_look_as_documented_leave_the_keyboard_read_only() {
        let s = state();
        s.lock().unwrap().firmware = "hello";
        let (task, _) = open(&s, "oddversion", true);
        let problem = task.info.problem.clone().unwrap();
        assert!(problem.contains("does not look like a version"), "{problem}");
        assert!(!task.info.editable && task.info.firmware.is_none());
        let _ = std::fs::remove_dir_all(task.backups());

        let s = state();
        s.lock().unwrap().level = 11;
        let (task, _) = open(&s, "oddlevel", true);
        let problem = task.info.problem.clone().unwrap();
        assert!(problem.contains("a3 00"), "{problem}");
        assert!(!task.info.editable);
        let _ = std::fs::remove_dir_all(task.backups());
    }

    #[test]
    fn a_keyboard_that_does_not_answer_gets_its_page_and_is_read_only() {
        let s = state();
        s.lock().unwrap().silent = true;
        let (task, hid) = open(&s, "silent", true);
        assert!(task.info.details[0].1.starts_with("no answer yet"), "{:?}", task.info.details);
        assert!(!task.info.editable);
        assert!(changes(&hid).is_empty());
        let _ = std::fs::remove_dir_all(task.backups());
    }

    #[test]
    fn versions_are_read_with_or_without_the_echo_and_only_when_they_look_like_one() {
        let mut a = vec![0u8; OUTPUT_LEN];
        a[..6].copy_from_slice(&[READ_VERSION, b'1', b'.', b'2', b'.', b'3']);
        assert_eq!(version(&a).as_deref(), Some("1.2.3"));
        a[..6].copy_from_slice(b"10.2.3");
        assert_eq!(version(&a).as_deref(), Some("10.2.3"));
        // A zero before the text, as another layout of the answer would have.
        a[..7].copy_from_slice(&[READ_VERSION, 0, b'1', b'.', b'2', b'.', b'3']);
        assert_eq!(version(&a).as_deref(), Some("1.2.3"));
        a[..4].copy_from_slice(&[b'1', b'.', b'2', 0]);
        assert_eq!(version(&a), None, "two dots");
        a[..6].copy_from_slice(&[0x01, b'.', b'2', b'.', b'3', 0]);
        assert_eq!(version(&a), None, "not printable");
        assert_eq!(version(&[0u8; OUTPUT_LEN]), None);
        assert_eq!(
            [
                brightness(&[0xA3, 0, 10]),
                brightness(&[0xA3, 0, 11]),
                brightness(&[0xA3, 0xFF, 0]),
                brightness(&[0xA3, 1, 5])
            ],
            [Brightness::Level(10), Brightness::Odd, Brightness::Unsupported, Brightness::Odd]
        );
    }

    #[test]
    fn the_112_keys_are_distinct_usages_and_each_is_in_one_group() {
        let mut sorted = KEYS.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), 112);
        assert_eq!(&KEYS[..3], &[0x04, 0x05, 0x06], "A first, as OpenRGB sends them");
        assert_eq!(KEYS[111], 0xFB, "media play/pause last");
        assert_eq!([group_of(0x04), group_of(0x27), group_of(0x3A), group_of(0x52), group_of(0x63)], [0, 1, 2, 3, 4]);
        assert_eq!([group_of(0xE0), group_of(0xF0), group_of(0x28), group_of(0x64), group_of(0xFB)], [5, 5, 6, 6, 6]);
        for (g, (_, label)) in GROUPS.iter().enumerate() {
            assert!(KEYS.iter().any(|&k| group_of(k) == g), "{label}");
        }
    }

    #[test]
    fn colours_go_out_as_one_frame_with_all_112_keys_and_a_group_keeps_the_others() {
        let s = state();
        let (mut task, hid) = open(&s, "colours", true);
        task.set_blind(ALL_ID, &BlindValue::Color(RED)).unwrap();
        task.set_blind(GROUPS[0].0, &BlindValue::Color(BLUE)).unwrap();
        let frames = changes(&hid);
        assert_eq!(frames.len(), 2);
        for frame in &frames {
            assert_eq!((frame.len(), frame[0], frame[1]), (FEATURE_LEN_GEN1, DIRECT_GEN1, 112));
            assert!(frame[2 + 4 * 112..].iter().all(|&b| b == 0), "zeros after the keys");
        }
        let colour_of = |frame: &Vec<u8>, key: u8| {
            let i = KEYS.iter().position(|&k| k == key).unwrap();
            assert_eq!(frame[2 + 4 * i], key);
            Rgb::from_bytes(&frame[3 + 4 * i..6 + 4 * i])
        };
        assert!(KEYS.iter().all(|&k| colour_of(&frames[0], k) == RED));
        assert_eq!(colour_of(&frames[1], 0x04), BLUE, "letters");
        assert_eq!(colour_of(&frames[1], 0x1D), BLUE);
        assert_eq!(colour_of(&frames[1], 0x1E), RED, "the number row kept its colour");
        assert_eq!(colour_of(&frames[1], 0xF0), RED);
        // Back to the keyboard's own lighting: one output report, and the colours sent before are forgotten.
        task.set_blind(ONBOARD_ID, &BlindValue::Choice(ONBOARD_NAME.into())).unwrap();
        task.set_blind(GROUPS[2].0, &BlindValue::Color(BLUE)).unwrap();
        let sent = changes(&hid);
        assert_eq!((sent[2].len(), sent[2][0]), (OUTPUT_LEN, ONBOARD_GEN1));
        assert!(sent[2][1..].iter().all(|&b| b == 0));
        assert_eq!(colour_of(&sent[3], 0x3A), BLUE, "F1");
        assert_eq!(colour_of(&sent[3], 0x04), Rgb::BLACK, "a group never sent is dark");
        assert_eq!(task.info.blind.iter().find(|b| b.id == ALL_ID).unwrap().last, Some(BlindValue::Color(RED)));
        let _ = std::fs::remove_dir_all(task.backups());
    }

    #[test]
    fn the_display_takes_a_picture_of_128_by_40_pixels_row_by_row_with_the_leftmost_pixel_in_the_highest_bit() {
        let s = state();
        let (mut task, hid) = open(&s, "display", true);
        for name in [DISPLAY_CLEAR, DISPLAY_FILL, DISPLAY_TEST] {
            task.set_blind(DISPLAY_ID, &BlindValue::Choice(name.into())).unwrap();
        }
        let pictures = changes(&hid);
        assert_eq!(pictures.len(), 3);
        for p in &pictures {
            assert_eq!((p.len(), p[0], p[641]), (FEATURE_LEN_GEN1, DISPLAY, 0));
        }
        assert!(pictures[0][1..].iter().all(|&b| b == 0));
        assert!(pictures[1][1..641].iter().all(|&b| b == 0xFF));
        let pixel = |p: &Vec<u8>, x: usize, y: usize| p[1 + y * 16 + x / 8] & (0x80 >> (x % 8)) != 0;
        let t = &pictures[2];
        assert!(pixel(t, 0, 0) && pixel(t, 127, 0) && pixel(t, 0, 39) && pixel(t, 127, 39), "the frame");
        assert!(pixel(t, 4, 4) && pixel(t, 19, 19) && !pixel(t, 20, 20), "the big square, top left");
        assert!(pixel(t, 116, 4) && pixel(t, 123, 11) && !pixel(t, 124, 4), "the small one, top right");
        assert!(!pixel(t, 4, 30) && !pixel(t, 120, 30), "nothing at the bottom");
        // The first byte of the second row holds pixels 0 to 7 of that row, the first pixel in the highest bit.
        assert_eq!(t[1 + 16], 0x80, "pixel (0, 1) only: the frame's left edge");
        let _ = std::fs::remove_dir_all(task.backups());
    }

    #[test]
    fn a_value_that_is_not_of_the_setting_is_refused_before_anything_is_sent() {
        let s = state();
        let (mut task, hid) = open(&s, "refused", true);
        assert!(task.set_blind(DISPLAY_ID, &BlindValue::Color(RED)).is_err());
        assert!(task.set_blind(DISPLAY_ID, &BlindValue::Choice("Something else".into())).is_err());
        assert!(task.set_blind(ONBOARD_ID, &BlindValue::Choice(DISPLAY_CLEAR.into())).is_err());
        assert!(task.set_blind(ALL_ID, &BlindValue::Number(3)).is_err());
        assert!(task.set_blind("nothing", &BlindValue::Color(RED)).is_err());
        assert!(changes(&hid).is_empty());
        let _ = std::fs::remove_dir_all(task.backups());
    }

    #[test]
    fn apex_9_tkl_reads_firmware_without_led_query_and_handles_brightness() {
        for echo in [true, false] {
            let s = state();
            {
                let mut g = s.lock().unwrap();
                g.echo = echo;
                g.firmware = "1.19.7";
            }
            let (mut task, hid) = open_apex9(&s, &format!("a9-read-{echo}"), true);
            let info = &task.info;
            assert_eq!(info.firmware.as_deref(), Some("1.19.7"), "echo {echo}");
            assert_eq!(info.source, "OpenRGB (facts only)");
            assert!(!info.details.iter().any(|(k, _)| k == "LED controller firmware"), "{:?}", info.details);
            assert!(info.details.iter().any(|(k, v)| k == "Protocol" && v.contains("third generation")));
            assert!(!info.blind.iter().any(|b| b.id == DISPLAY_ID), "Apex 9 TKL has no OLED display");
            assert_eq!(info.settings.leds, [Led { mode: 0, brightness: Some(80), color: Rgb::default() }]);
            assert_eq!(info.problem, None);
            assert!(info.editable && info.readable && !info.can_save && !info.changes_stay);
            assert!(apex9_changes(&hid).is_empty());
            for req in hid.sent() {
                assert!(
                    APEX9_COMMANDS.iter().any(|c| c.effect == Effect::Read && req.starts_with(c.prefix)),
                    "{req:02x?}"
                );
                assert_ne!(&req[..2], &[READ_VERSION, 0x01], "must not query LED firmware");
            }
            // Brightness change: read back and undone unless kept.
            let mut wanted = task.info.settings.clone();
            wanted.leds[0].brightness = Some(40);
            task.change(&wanted, false, None).unwrap();
            assert_eq!(s.lock().unwrap().level, 4);
            task.expire_undo();
            crate::worker::DeviceTask::tick(&mut task).unwrap();
            assert_eq!(s.lock().unwrap().level, 8);
            let _ = std::fs::remove_dir_all(task.backups());
        }

        // Unsupported brightness (`a3 ff`): omitted from settings/limits, direct lighting still works.
        let s = state();
        {
            let mut g = s.lock().unwrap();
            g.firmware = "1.18.9";
            g.status = UNSUPPORTED;
        }
        let (mut task, hid) = open_apex9(&s, "a9-nobrightness", true);
        assert!(task.info.settings.leds.is_empty() && task.info.limits.leds.is_empty());
        assert!(task.info.details.iter().any(|(k, _)| k == "Brightness"));
        assert!(task.info.editable && task.info.problem.is_none());
        let before = hid.sent().len();
        let _ = task.info().unwrap();
        assert_eq!(hid.sent().len(), before, "refresh does not repeat unsupported brightness read");
        task.set_blind(ALL_ID, &BlindValue::Color(RED)).unwrap();
        let _ = std::fs::remove_dir_all(task.backups());
    }

    #[test]
    fn apex_9_tkl_gen2_uses_512_byte_40_without_4b_and_returns_with_3b() {
        for fw in ["1.18.9", "1.19.6"] {
            let s = state();
            s.lock().unwrap().firmware = fw;
            let (mut task, hid) = open_apex9(&s, &format!("a9-gen2-{fw}"), true);
            assert!(task.info.details.iter().any(|(k, v)| k == "Protocol" && v.contains("second generation")));
            task.set_blind(ALL_ID, &BlindValue::Color(RED)).unwrap();
            task.set_blind(GROUPS[0].0, &BlindValue::Color(BLUE)).unwrap();
            task.set_blind(ONBOARD_ID, &BlindValue::Choice(ONBOARD_NAME.into())).unwrap();
            task.set_blind(GROUPS[2].0, &BlindValue::Color(BLUE)).unwrap();

            let sent = apex9_changes(&hid);
            assert_eq!(sent.len(), 4, "no 4b init on Gen 2 firmware {fw}");
            assert!(sent.iter().all(|r| r[0] != INIT_GEN3));
            for idx in [0, 1, 3] {
                assert_eq!((sent[idx].len(), sent[idx][0], sent[idx][1]), (FEATURE_LEN_APEX9, DIRECT_GEN2, 112));
                assert!(sent[idx][2 + 4 * 112..].iter().all(|&b| b == 0), "trailing zeros in 512-byte report");
            }
            let colour_of = |frame: &Vec<u8>, key: u8| {
                let i = KEYS.iter().position(|&k| k == key).unwrap();
                assert_eq!(frame[2 + 4 * i], key);
                Rgb::from_bytes(&frame[3 + 4 * i..6 + 4 * i])
            };
            assert!(KEYS.iter().all(|&k| colour_of(&sent[0], k) == RED));
            assert_eq!(colour_of(&sent[1], 0x04), BLUE);
            assert_eq!(colour_of(&sent[1], 0x1E), RED);
            assert_eq!((sent[2].len(), sent[2][0]), (OUTPUT_LEN, ONBOARD_GEN1));
            assert!(sent[2][1..].iter().all(|&b| b == 0));
            assert_eq!(colour_of(&sent[3], 0x3A), BLUE);
            assert_eq!(colour_of(&sent[3], 0x04), Rgb::BLACK);
            let _ = std::fs::remove_dir_all(task.backups());
        }
    }

    #[test]
    fn apex_9_tkl_gen3_sends_4b_once_before_40_and_reinits_after_41() {
        for fw in ["1.19.7", "2.0.0"] {
            let s = state();
            s.lock().unwrap().firmware = fw;
            let (mut task, hid) = open_apex9(&s, &format!("a9-gen3-{fw}"), true);
            assert!(task.info.details.iter().any(|(k, v)| k == "Protocol" && v.contains("third generation")));
            assert!(apex9_changes(&hid).is_empty(), "read must not send 4b");

            // First direct frame: sends 4b (512 bytes) then 40 (512 bytes).
            task.set_blind(ALL_ID, &BlindValue::Color(RED)).unwrap();
            // Second direct frame: 4b is NOT resent.
            task.set_blind(GROUPS[0].0, &BlindValue::Color(BLUE)).unwrap();
            // Back to onboard: 41 (64-byte output report).
            task.set_blind(ONBOARD_ID, &BlindValue::Choice(ONBOARD_NAME.into())).unwrap();
            // Entering direct lighting again after 41: 4b IS resent before 40.
            task.set_blind(GROUPS[2].0, &BlindValue::Color(BLUE)).unwrap();

            let sent = apex9_changes(&hid);
            assert_eq!(sent.len(), 6, "expected [4b, 40, 40, 41, 4b, 40] for firmware {fw}");
            for idx in [0, 4] {
                assert_eq!((sent[idx].len(), sent[idx][0]), (FEATURE_LEN_APEX9, INIT_GEN3));
                assert!(sent[idx][1..].iter().all(|&b| b == 0), "4b init report padded with zeros to 512 bytes");
            }
            for idx in [1, 2, 5] {
                assert_eq!((sent[idx].len(), sent[idx][0], sent[idx][1]), (FEATURE_LEN_APEX9, DIRECT_GEN2, 112));
                assert!(sent[idx][2 + 4 * 112..].iter().all(|&b| b == 0));
            }
            assert_eq!((sent[3].len(), sent[3][0]), (OUTPUT_LEN, ONBOARD_GEN3));
            assert!(sent[3][1..].iter().all(|&b| b == 0));
            let colour_of = |frame: &Vec<u8>, key: u8| {
                let i = KEYS.iter().position(|&k| k == key).unwrap();
                Rgb::from_bytes(&frame[3 + 4 * i..6 + 4 * i])
            };
            assert!(KEYS.iter().all(|&k| colour_of(&sent[1], k) == RED));
            assert_eq!(colour_of(&sent[2], 0x04), BLUE);
            assert_eq!(colour_of(&sent[2], 0x1E), RED);
            assert_eq!(colour_of(&sent[5], 0x3A), BLUE);
            assert_eq!(colour_of(&sent[5], 0x04), Rgb::BLACK);
            let _ = std::fs::remove_dir_all(task.backups());
        }
    }

    #[test]
    fn apex_9_tkl_read_only_stays_read_only_and_display_is_refused() {
        let s = state();
        s.lock().unwrap().firmware = "1.19.7";
        let (mut task, hid) = open_apex9(&s, "a9-readonly", false);
        assert!(!task.info.editable);
        assert!(!task.info.blind.iter().any(|b| b.id == DISPLAY_ID));
        let mut wanted = task.info.settings.clone();
        wanted.leds[0].brightness = Some(30);
        assert!(task.change(&wanted, false, None).is_err());
        for (id, value) in [
            (ALL_ID, BlindValue::Color(RED)),
            (GROUPS[0].0, BlindValue::Color(RED)),
            (ONBOARD_ID, BlindValue::Choice(ONBOARD_NAME.into())),
            (DISPLAY_ID, BlindValue::Choice(DISPLAY_CLEAR.into())),
        ] {
            assert!(task.set_blind(id, &value).is_err(), "{id}");
        }
        assert!(apex9_changes(&hid).is_empty());
        let _ = std::fs::remove_dir_all(task.backups());

        // Even when editable, the display setting is not offered and is refused without sending anything.
        let s = state();
        s.lock().unwrap().firmware = "1.19.7";
        let (mut task, hid) = open_apex9(&s, "a9-nodisplay", true);
        assert!(!task.info.blind.iter().any(|b| b.id == DISPLAY_ID));
        for choice in [DISPLAY_CLEAR, DISPLAY_FILL, DISPLAY_TEST] {
            assert!(task.set_blind(DISPLAY_ID, &BlindValue::Choice(choice.into())).is_err());
        }
        assert!(apex9_changes(&hid).is_empty());
        let _ = std::fs::remove_dir_all(task.backups());
    }

    #[test]
    fn apex_9_tkl_bad_answers_leave_keyboard_read_only() {
        let s = state();
        s.lock().unwrap().firmware = "hello";
        let (task, _) = open_apex9(&s, "a9-oddversion", true);
        assert!(task.info.problem.as_deref().unwrap().contains("does not look like a version"));
        assert!(!task.info.editable && task.info.firmware.is_none());
        let _ = std::fs::remove_dir_all(task.backups());

        // Has two dots, but cannot be parsed as major.minor.patch to tell Gen 2 from Gen 3.
        let s = state();
        s.lock().unwrap().firmware = "a.b.c";
        let (task, _) = open_apex9(&s, "a9-nonnumeric", true);
        assert!(task.info.problem.as_deref().unwrap().contains("major.minor.patch"));
        assert!(!task.info.editable && task.info.firmware.is_none());
        let _ = std::fs::remove_dir_all(task.backups());

        let s = state();
        {
            let mut g = s.lock().unwrap();
            g.firmware = "1.19.7";
            g.level = 11;
        }
        let (task, _) = open_apex9(&s, "a9-oddlevel", true);
        assert!(task.info.problem.as_deref().unwrap().contains("a3 00"));
        assert!(!task.info.editable);
        let _ = std::fs::remove_dir_all(task.backups());

        let s = state();
        s.lock().unwrap().silent = true;
        let (task, hid) = open_apex9(&s, "a9-silent", true);
        assert!(task.info.details[0].1.starts_with("no answer yet"));
        assert!(!task.info.editable);
        assert!(apex9_changes(&hid).is_empty());
        let _ = std::fs::remove_dir_all(task.backups());
    }

    #[test]
    fn the_grid_holds_every_key_of_the_frame_once_but_the_six_it_lends_a_colour_to() {
        let on_grid: Vec<u8> = LAYOUT.iter().flatten().copied().filter(|&u| u != 0).collect();
        let mut sorted = on_grid.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), on_grid.len(), "a key twice on the grid");
        assert!(on_grid.iter().all(|u| KEYS.contains(u)), "a key the frame does not carry");
        let off: Vec<u8> = KEYS.iter().copied().filter(|k| !on_grid.contains(k)).collect();
        assert_eq!(off, OFF_GRID.map(|(k, _)| k));
        assert!(OFF_GRID.iter().all(|&(_, like)| slot_of(like).is_some()));
        assert_eq!((on_grid.len(), SLOTS, led_keys().len()), (106, 132, 132));
        let keys = led_keys();
        assert_eq!(keys[0], Some(KeyAction::Key { usage: 0x29 }), "Esc top left");
        assert_eq!(keys[slot_of(0xF0).unwrap()], Some(KeyAction::Fn), "the SteelSeries key");
        assert_eq!(keys[slot_of(0xE1).unwrap()], Some(KeyAction::Modifier { bit: 0x02 }), "left Shift");
        assert_eq!(keys[1], None);
    }

    #[test]
    fn the_per_key_frame_carries_all_112_keys_with_their_own_colour() {
        let colors: Vec<Rgb> = (0..SLOTS).map(|i| Rgb::new(i as u8, 255 - i as u8, 7)).collect();
        let frame = per_key_frame(&colors, DIRECT_GEN1, FEATURE_LEN_GEN1);
        assert_eq!((frame.len(), frame[0], frame[1]), (FEATURE_LEN_GEN1, DIRECT_GEN1, 112));
        assert!(frame[2 + 4 * 112..].iter().all(|&b| b == 0), "zeros after the keys");
        for &key in &KEYS {
            if let Some(slot) = slot_of(key) {
                assert_eq!(colour_in(&frame, key), colors[slot], "{key:02x}");
            }
        }
        // Esc is cell 0, A is row 3, column 1.
        assert_eq!(colour_in(&frame, 0x29), colors[0]);
        assert_eq!(colour_in(&frame, 0x04), colors[3 * COLUMNS + 1]);
        assert_eq!(&frame[2..6], &[0x04, 3 * COLUMNS as u8 + 1, 255 - (3 * COLUMNS as u8 + 1), 7]);
        // Off the grid: the Japanese keys as Space, media play/pause as Pause.
        assert_eq!(colour_in(&frame, 0x87), colors[slot_of(0x2C).unwrap()]);
        assert_eq!(colour_in(&frame, 0xFB), colors[slot_of(0x48).unwrap()]);
        // Too few colours: the keys without one are dark, never a panic.
        assert_eq!(colour_in(&per_key_frame(&[], DIRECT_GEN1, FEATURE_LEN_GEN1), 0x04), Rgb::BLACK);
    }

    #[test]
    fn the_apex_7_tkl_takes_colours_per_key_undone_kept_and_sent_again_on_the_next_connection() {
        let _guard = KEPT_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        forget_kept();
        let s = state();
        let (mut task, hid) = open_as(0x1618, &s, "tkl-per-key", true);
        assert_eq!(task.info.settings.leds[0].mode, OWN_MODE);
        let green = Rgb::new(0, 255, 0);
        // Colours changed outside the per-key mode are only kept.
        let mut wanted = task.info.settings.clone();
        wanted.key_colors = vec![green; SLOTS];
        task.change(&wanted, false, None).unwrap();
        task.keep_changes();
        assert!(changes(&hid).is_empty());
        // The per-key mode sends one frame with every key.
        wanted.leds[0].mode = PER_KEY;
        let info = task.change(&wanted, false, None).unwrap();
        assert_eq!(info.settings.leds[0].mode, PER_KEY, "read back");
        let sent = changes(&hid);
        assert_eq!(sent.len(), 1);
        assert!(KEYS.iter().all(|&k| colour_in(&sent[0], k) == green));
        // Not kept: undone with the way back to the keyboard's own lighting.
        task.expire_undo();
        crate::worker::DeviceTask::tick(&mut task).unwrap();
        let sent = changes(&hid);
        assert_eq!((sent.len(), sent[1].len(), sent[1][0]), (2, OUTPUT_LEN, ONBOARD_GEN1));
        assert_eq!(task.info.settings.leds[0].mode, OWN_MODE);
        // On again and kept, with one key changed.
        let mut wanted = task.info.settings.clone();
        wanted.leds[0].mode = PER_KEY;
        wanted.key_colors[slot_of(0x29).unwrap()] = RED;
        task.change(&wanted, false, None).unwrap();
        task.keep_changes();
        let _ = std::fs::remove_dir_all(task.backups());
        drop(task);
        // Connected again: the colours are sent once, in full, after the keyboard answered.
        let s = state();
        let (mut task, hid) = open_as(0x1618, &s, "tkl-per-key-2", true);
        assert_eq!(task.info.settings.leds[0].mode, PER_KEY);
        assert_eq!(task.info.settings.key_colors[slot_of(0x29).unwrap()], RED);
        crate::worker::DeviceTask::tick(&mut task).unwrap();
        crate::worker::DeviceTask::tick(&mut task).unwrap();
        let sent = changes(&hid);
        assert_eq!(sent.len(), 1, "once");
        assert_eq!((colour_in(&sent[0], 0x29), colour_in(&sent[0], 0x04)), (RED, green));
        let _ = std::fs::remove_dir_all(task.backups());
        drop(task);
        // A connection that may not change anything sends nothing again.
        let s = state();
        let (mut task, hid) = open_as(0x1618, &s, "tkl-per-key-3", false);
        crate::worker::DeviceTask::tick(&mut task).unwrap();
        assert!(changes(&hid).is_empty());
        let _ = std::fs::remove_dir_all(task.backups());
        forget_kept();
    }

    #[test]
    fn a_lighting_mode_that_is_not_offered_is_refused() {
        let _guard = KEPT_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        forget_kept();
        let s = state();
        let (mut task, hid) = open_as(0x1618, &s, "tkl-mode", true);
        let mut wanted = task.info.settings.clone();
        wanted.leds[0].mode = 3;
        assert!(task.change(&wanted, false, None).is_err());
        let mut wanted = task.info.settings.clone();
        wanted.key_colors.push(RED);
        assert!(task.change(&wanted, false, None).is_err());
        assert!(changes(&hid).is_empty());
        let _ = std::fs::remove_dir_all(task.backups());
    }

    #[test]
    fn the_apex_9_tkl_keeps_its_group_lighting_without_the_colours_per_key() {
        let s = state();
        s.lock().unwrap().firmware = "1.19.7";
        let (task, _) = open_apex9(&s, "a9-no-per-key", true);
        assert!(task.info.limits.key_colors.is_none());
        assert!(task.info.limits.leds[0].modes.is_empty());
        let _ = std::fs::remove_dir_all(task.backups());
    }

    #[test]
    fn pending_undo_on_reopen_does_not_resend_per_key_colours() {
        let _guard = KEPT_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        forget_kept();
        let backups = temp("tkl-pending-undo");
        let model = find(STEELSERIES, 0x1618).unwrap();
        let s = state();
        let hid = keyboard(s.clone());
        let mut task = start_for_test(Box::new(hid), model, 0x1618, true, backups.clone()).unwrap();
        let mut wanted = task.info.settings.clone();
        wanted.leds[0].mode = PER_KEY;
        wanted.key_colors = vec![RED; SLOTS];
        task.change(&wanted, false, None).unwrap();
        // Dropped without keeping: the pending undo runs on the next open.
        drop(task);

        let hid = keyboard(s.clone());
        let mut task = start_for_test(Box::new(hid.clone()), model, 0x1618, true, backups.clone()).unwrap();
        assert_eq!(task.info.settings.leds[0].mode, OWN_MODE);
        crate::worker::DeviceTask::tick(&mut task).unwrap();
        let sent = changes(&hid);
        assert_eq!(sent.len(), 1, "only the undo back to onboard lighting, no per-key resend");
        assert_eq!((sent[0].len(), sent[0][0]), (OUTPUT_LEN, ONBOARD_GEN1));
        let _ = std::fs::remove_dir_all(backups);
        forget_kept();
    }

    #[test]
    fn blind_lighting_before_tick_cancels_pending_per_key_resend() {
        let _guard = KEPT_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        forget_kept();
        let s = state();
        let (mut task, _) = open_as(0x1618, &s, "tkl-blind-cancel-1", true);
        let mut wanted = task.info.settings.clone();
        wanted.leds[0].mode = PER_KEY;
        wanted.key_colors = vec![RED; SLOTS];
        task.change(&wanted, false, None).unwrap();
        task.keep_changes();
        let _ = std::fs::remove_dir_all(task.backups());
        drop(task);

        let (mut task, hid) = open_as(0x1618, &s, "tkl-blind-cancel-2", true);
        task.set_blind(ALL_ID, &BlindValue::Color(BLUE)).unwrap();
        crate::worker::DeviceTask::tick(&mut task).unwrap();
        let sent = changes(&hid);
        assert_eq!(sent.len(), 1, "keep_alive must not overwrite the session colour");
        assert!(KEYS.iter().all(|&k| colour_in(&sent[0], k) == BLUE));
        let _ = std::fs::remove_dir_all(task.backups());
        forget_kept();
    }
}
