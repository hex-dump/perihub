//! The Logitech PRO K/DA and G910 Orion Spectrum keyboards on their cable. The protocol is in
//! `docs/protocols/logitech-pro-kda.md` and `docs/protocols/logitech-g910.md`, written from the keyboards' own answers
//! (issues #40 and #374), Logitech's published HID++ specifications (0x8070, 0x8060, 0x4522, 0x40a2), and facts from
//! g810-led, OpenRGB, keyleds and Solaar (GPL: no code was copied). The K/DA's tester tried the test builds of issue
//! #40; nobody has tried a change on the G910 yet. What differs between the two is in [`Board`].
//!
//! The keyboard speaks HID++ 2.0 on a vendor collection of its own (usage page `ff43`, usage `0602`), and takes its
//! colours per key as very long reports on the other one (`0604`). PeriHub reads everything it shows: the effect and
//! colour of both lighting zones (0x8070 function 14), the colours per key (0x8080 function 2), the polling rate, the Fn
//! inversion and the startup effect. Changes are experimental: **Apply** sends an effect for the session (persistence
//! 0), **Save to memory** stores the zones' effects (persistence 1) and reads them back from the keyboard's memory. The
//! keys game mode turns off cannot be read back, so those are only sent, one at a time.
//!
//! The feature indexes are those each keyboard reported (and g810-led sends to): the list of commands is fixed before
//! anything is read, so a keyboard that lists a feature elsewhere is only shown, with the reason.
//!
//! On Linux one hidraw node carries every collection of an interface, so the node of interface 1 also carries what
//! is typed: the keyboard is not opened there (see [`super::opened_on_linux`]).

use std::time::Duration;

use super::task::Driver;
use super::{
    BlindKind, BlindSetting, BlindValue, Choice, Command, Effect, Io, KeyAction, KeyColorLimits, Kind, Led, LedLimits,
    Limits, Model, Protocol, Reading, Settings,
};
use crate::color::Rgb;
use crate::error::{Error, HidppErrorCode, Result};

const INTERFACE: i32 = 1;
const USAGE_PAGE: u16 = 0xFF43;
/// The collection of the long reports (id 0x11, 20 bytes): every request goes there.
const LONG_USAGE: u16 = 0x0602;
/// The collection of the very long reports (id 0x12, 64 bytes): the colours per key, and one answer.
const VERY_LONG_USAGE: u16 = 0x0604;

/// The collection PeriHub opens the keyboard by (`long`), or its second one (`!long`).
pub fn is_collection(usage_page: u16, usage: u16, long: bool) -> bool {
    usage_page == USAGE_PAGE && usage == if long { LONG_USAGE } else { VERY_LONG_USAGE }
}

const LONG: u8 = 0x11;
const VERY_LONG: u8 = 0x12;
const REPORT: usize = 20;
const VERY_LONG_REPORT: usize = 64;
/// The device index of a device on its own cable.
const DEVICE: u8 = 0xFF;
/// In place of a feature index: the answer is an error.
const ERROR: u8 = 0xFF;
const PING: u8 = 0x5A;
const TIMEOUT: Duration = Duration::from_millis(1000);
/// HID++ error 8: busy. Asked again a little later, three times at most.
const BUSY: u8 = 0x08;

/// Function `n`, software id a.
const fn f(n: u8) -> u8 {
    (n << 4) | 0x0A
}

/// The feature indexes both keyboards list alike (issues #40 and #374); the others are in [`Board`].
const ROOT: u8 = 0x00;
const FEATURE_SET: u8 = 0x01;
const DEVICE_INFO: u8 = 0x02;
const KEYS_OFF: u8 = 0x03;
const NAME: u8 = 0x04;
const LAYOUT: u8 = 0x06;
/// The Fn inversion, which only the K/DA lists.
const FN_SWAP: u8 = 0x11;

/// One keyboard of this family: where it lists the features PeriHub uses, and what its sources say of its lighting.
#[derive(Debug)]
pub struct Board {
    /// The features PeriHub uses, with the index it sends them to.
    used: &'static [(u16, u8, &'static str)],
    /// Everything PeriHub may send to it.
    commands: &'static [Command],
    rate: u8,
    per_key: u8,
    leds: u8,
    /// The key types of 0x8080 PeriHub asks about and sends.
    key_types: &'static [u16],
    key_note: &'static str,
    /// The names the keyboard may give itself that PeriHub shows instead of the model's.
    names: &'static [&'static str],
    source: &'static str,
    /// The keys' effect paints over the colours per key: it is stopped before them, and the logo's sent after them
    /// (seen on the K/DA). The G910's sources send the colours alone.
    stops_effect: bool,
    /// How long PeriHub waits after a change, besides waiting for its answer.
    pause: Duration,
    /// A keyboard that cannot read back what it saved still gets its startup effect, which it can: alone.
    startup_alone: bool,
    /// A keyboard that cannot say which effect its zones play still gets one colour and the simple effects, sent only.
    blind_lighting: bool,
}

/// The features at the same index on both keyboards, then the ones that are not.
macro_rules! used {
    ($rate:expr, $per_key:expr, $leds:expr $(, $more:expr)*) => {
        &[
            (0x0001, FEATURE_SET, "feature set"),
            (0x0003, DEVICE_INFO, "device information"),
            (0x4522, KEYS_OFF, "game mode keys"),
            (0x0005, NAME, "device name"),
            (0x4540, LAYOUT, "keyboard layout"),
            (0x8060, $rate, "report rate"),
            (0x8080, $per_key, "per-key lighting"),
            (0x8070, $leds, "colour LED effects"),
            $($more,)*
        ]
    };
}

/// The PRO K/DA (issue #40); g810-led sends to 0c and 0d on the G PRO.
const PRO_KDA: Board = Board {
    used: used!(0x08, 0x0C, 0x0D, (0x40A2, FN_SWAP, "Fn inversion")),
    commands: PRO_KDA_COMMANDS,
    rate: 0x08,
    per_key: 0x0C,
    leds: 0x0D,
    key_types: &[0x0001, 0x0002, 0x0004, 0x0008, LOGO_KEYS, 0x0040],
    key_note: "Read from the keyboard (0x8080). They show once the keys' effect is \"Colours per key\", until another effect is set on the keys: PeriHub first stops the keys' effect for the session (experimental), so that it does not paint over them. The last LEDs, without a key name, are the indicators (lighting key, game mode, Caps Lock, Scroll Lock, as OpenRGB names them on the G PRO); the logo keeps the effect of its own zone. The keyboard is not known to keep them after it is unplugged.",
    // Several models use c339: only the exact names seen in #365 and #393.
    names: &["PRO Gaming Keyboard", "PRO League of Legends"],
    source: "Logitech's HID++ specifications, g810-led, OpenRGB and Solaar (facts only)",
    stops_effect: true,
    pause: Duration::ZERO,
    startup_alone: false,
    blind_lighting: false,
};

/// The G910 Orion Spectrum (issue #374); g810-led and keyleds send to 0f and 10. Its index 0c is the DFU control
/// (00c1), where g810-led sends its indicator colours: nothing goes there (see [`G910_COMMANDS`]).
const G910: Board = Board {
    used: used!(0x0B, 0x0F, 0x10),
    commands: G910_COMMANDS,
    rate: 0x0B,
    per_key: 0x0F,
    leds: 0x10,
    // The media keys (0002) are only on or off (keyleds), the logo and the badge (0010) have a zone of their own.
    key_types: &[0x0001, 0x0004],
    key_note: "Read from the keyboard (0x8080). They show once the keys' effect is \"Colours per key\", until another effect is set on the keys. The last LEDs, without a key name, are the G keys, from G1. The media keys and the indicators have no colour of their own, and the logo keeps the effect of its own zone. The keyboard is not known to keep them after it is unplugged.",
    names: &["G910 Orion Spectrum"],
    source: "Logitech's HID++ specifications, g810-led, OpenRGB and keyleds (facts only)",
    stops_effect: false,
    // Its firmware stops when commands overlap within about a millisecond (g810-led's issues 45, 52, 63 and 64).
    pause: Duration::from_millis(2),
    startup_alone: true,
    blind_lighting: true,
};

/// What the feature table's other entries are, where a public source names them (Solaar). PeriHub never calls them.
const NAMES: [(u16, &str); 10] = [
    (0x1E00, "enable hidden features"),
    (0x00C1, "DFU control, unsigned (firmware updates)"),
    (0x8010, "G keys"),
    (0x8020, "M keys"),
    (0x8030, "MR key"),
    (0x00C2, "DFU control, signed (firmware updates)"),
    (0x1802, "device reset"),
    (0x1806, "configurable device properties"),
    (0x1BC0, "report HID usage"),
    (0x0000, "root"),
];

const fn read(prefix: &'static [u8], name: &'static str) -> Command {
    Command { prefix, at: 0, effect: Effect::Read, name }
}

const fn change(prefix: &'static [u8], name: &'static str) -> Command {
    Command { prefix, at: 0, effect: Effect::Change, name }
}

/// Everything PeriHub may send to a keyboard, by the indexes that differ. Never: 0x8070 functions 6 to 13 and 15 (who
/// drives the lights, the factory LED calibration, clearing a zone), function 5 with anything but the startup effect
/// (demo mode leaves the keyboard without HID), 0x8080 functions 4 and up but 5, and every feature not in
/// [`Board::used`] (firmware update, reset…).
macro_rules! commands {
    ($rate:expr, $per_key:expr, $leds:expr $(, $more:expr)*) => {
        &[
            read(&[LONG, DEVICE, ROOT, f(0)], "find a feature"),
            read(&[LONG, DEVICE, ROOT, f(1)], "read the HID++ version"),
            read(&[LONG, DEVICE, FEATURE_SET, f(0)], "count the features"),
            read(&[LONG, DEVICE, FEATURE_SET, f(1)], "read a feature id"),
            read(&[LONG, DEVICE, DEVICE_INFO, f(1)], "read a firmware"),
            read(&[LONG, DEVICE, NAME, f(0)], "read the name's length"),
            read(&[LONG, DEVICE, NAME, f(1)], "read the name"),
            read(&[LONG, DEVICE, KEYS_OFF, f(0)], "read how many keys game mode turns off"),
            read(&[LONG, DEVICE, LAYOUT, f(0)], "read the layout"),
            read(&[LONG, DEVICE, $rate, f(0)], "read the polling rates"),
            read(&[LONG, DEVICE, $rate, f(1)], "read the polling rate"),
            read(&[LONG, DEVICE, $per_key, f(0)], "read the per-key lighting"),
            read(&[LONG, DEVICE, $per_key, f(1)], "read a key type"),
            read(&[LONG, DEVICE, $per_key, f(2)], "read colours per key"),
            read(&[LONG, DEVICE, $leds, f(0)], "read the lighting"),
            read(&[LONG, DEVICE, $leds, f(1)], "read a lighting zone"),
            read(&[LONG, DEVICE, $leds, f(2)], "read a zone's effect list"),
            read(&[LONG, DEVICE, $leds, f(4), 0x00, 0x01], "read the startup effect"),
            read(&[LONG, DEVICE, $leds, f(14)], "read a zone's effect"),
            change(&[LONG, DEVICE, $rate, f(2)], "set the polling rate"),
            change(&[LONG, DEVICE, KEYS_OFF, f(1)], "game mode: turn a key off"),
            change(&[LONG, DEVICE, KEYS_OFF, f(2)], "game mode: turn a key back on"),
            change(&[LONG, DEVICE, KEYS_OFF, f(3)], "game mode: turn every key back on"),
            // Persistence 0 with Apply, 1 with Save to memory (byte 16).
            change(&[LONG, DEVICE, $leds, f(3)], "set a zone's effect"),
            Command {
                prefix: &[LONG, DEVICE, $leds, f(5), 0x00, 0x01],
                at: 0,
                effect: Effect::Save,
                name: "set the startup effect",
            },
            change(&[VERY_LONG, DEVICE, $per_key, f(3)], "set colours per key"),
            change(&[LONG, DEVICE, $per_key, f(5)], "show the colours per key"),
            $($more,)*
        ]
    };
}

const PRO_KDA_COMMANDS: &[Command] = commands!(
    0x08,
    0x0C,
    0x0D,
    read(&[LONG, DEVICE, FN_SWAP, f(0)], "read the Fn inversion"),
    change(&[LONG, DEVICE, FN_SWAP, f(1)], "set the Fn inversion")
);
const G910_COMMANDS: &[Command] = commands!(0x0B, 0x0F, 0x10);

const fn model(product_ids: &'static [u16], name: &'static str, board: &'static Board) -> Model {
    Model {
        vendor_id: 0x046D,
        product_ids,
        brand: "Logitech",
        name,
        kind: Kind::Keyboard,
        interface: Some(INTERFACE),
        usage_page: Some(USAGE_PAGE),
        protocol: Protocol::LogitechProKda(board),
    }
}

pub const MODELS: &[Model] = &[model(&[0xC339], "PRO K/DA", &PRO_KDA), model(&[0xC335], "G910", &G910)];

/// A long request.
fn request(feature: u8, function: u8, params: &[u8]) -> Vec<u8> {
    let mut r = vec![0u8; REPORT];
    r[..4].copy_from_slice(&[LONG, DEVICE, feature, function]);
    r[4..4 + params.len()].copy_from_slice(params);
    r
}

/// Sends a request, long or very long, and returns the keyboard's answer (long or very long); an error answer is an
/// error. A keyboard that says it is busy is asked again after 30, 60 and 90 ms.
fn exchange(io: &mut Io, packet: &[u8]) -> Result<Vec<u8>> {
    let (feature, address) = (packet[2], packet[3]);
    for wait in [30, 60, 90, 0] {
        let answer = io.hidpp_exchange(packet, TIMEOUT, false, move |r| {
            r.len() >= 7
                && matches!(r[0], LONG | VERY_LONG)
                && r[1] == DEVICE
                && ((r[2] == feature && r[3] == address) || (r[2] == ERROR && r[3] == feature && r[4] == address))
        })?;
        if answer[2] != ERROR {
            return Ok(answer);
        }
        if answer[5] != BUSY || wait == 0 {
            return Err(Error::Hidpp(HidppErrorCode(answer[5])));
        }
        std::thread::sleep(Duration::from_millis(wait));
    }
    unreachable!("the last try returns")
}

/// The parameters of an answer (after the four bytes of the header).
fn call(io: &mut Io, feature: u8, function: u8, params: &[u8]) -> Result<Vec<u8>> {
    Ok(exchange(io, &request(feature, function, params))?[4..].to_vec())
}

/// A read the page can do without: an error answer of the keyboard (hardware error, invalid argument…) is `Ok(Err(text))`
/// and means "not supported", for that one read only. Anything else (a timeout, a broken report) stays an error.
fn soft(result: Result<Vec<u8>>) -> Result<std::result::Result<Vec<u8>, String>> {
    match result {
        Ok(r) => Ok(Ok(r)),
        Err(Error::Hidpp(code)) => Ok(Err(code.to_string())),
        Err(e) => Err(e),
    }
}

/// The modes of a zone, as the page shows them: an effect id, a wave with its direction, or the colours per key.
const OFF: u8 = 0x00;
const FIXED: u8 = 0x01;
const CYCLE: u8 = 0x03;
const STARLIGHT: u8 = 0x05;
const BREATHING: u8 = 0x0A;
/// A wave: 0x40 plus its direction (0 the keyboard's default, 1 to 8).
const WAVE: u8 = 0x40;
/// The keys show the colours per key PeriHub sent (0x8080), not a zone effect.
const PER_KEY_MODE: u8 = 0xF0;

/// Effect ids of 0x8070 (Logitech's table).
const ID_WAVE: u16 = 0x0004;

const WAVES: [(u8, &str); 9] = [
    (0, "Wave, the keyboard's default direction"),
    (1, "Wave, horizontal"),
    (2, "Wave, vertical"),
    (3, "Wave, from the centre out"),
    (4, "Wave, inward"),
    (5, "Wave, outward"),
    (6, "Wave, horizontal, the other way"),
    (7, "Wave, vertical, the other way"),
    (8, "Wave, to the centre"),
];
/// The capability bit of each wave direction (0x8070 function 2); none set: horizontal, vertical, centre out.
const WAVE_BITS: [(u8, u16); 8] =
    [(1, 0x0020), (2, 0x0040), (3, 0x0080), (4, 0x0100), (5, 0x0200), (6, 0x0400), (7, 0x0800), (8, 0x1000)];

fn takes_color(mode: u8) -> bool {
    matches!(mode, FIXED | BREATHING | STARLIGHT)
}

fn takes_period(mode: u8) -> bool {
    mode == BREATHING || mode == CYCLE || (WAVE..=WAVE + 8).contains(&mode)
}

fn effect_id(mode: u8) -> u16 {
    if (WAVE..=WAVE + 8).contains(&mode) { ID_WAVE } else { mode as u16 }
}

fn mode_name(mode: u8) -> &'static str {
    match mode {
        OFF => "Off",
        FIXED => "Fixed colour",
        BREATHING => "Breathing",
        CYCLE => "Colour cycle",
        STARLIGHT => "Starlight",
        PER_KEY_MODE => "Colours per key",
        m if (WAVE..=WAVE + 8).contains(&m) => WAVES[(m - WAVE) as usize].1,
        _ => "Other",
    }
}

/// The sky of a starlight (0x8070 effect 5, parameters 1–3): a setting holds a number, not a colour, so it is one of
/// these. The zone's colour is the stars' (parameters 4–6).
const SKIES: [([u8; 3], &str); 10] = [
    ([0x00, 0x00, 0x00], "Black (only the stars light up)"),
    ([0xFF, 0xFF, 0xFF], "White"),
    ([0xFF, 0x00, 0x00], "Red"),
    ([0xFF, 0x80, 0x00], "Orange"),
    ([0xFF, 0xFF, 0x00], "Yellow"),
    ([0x00, 0xFF, 0x00], "Green"),
    ([0x00, 0xFF, 0xFF], "Cyan"),
    ([0x00, 0x00, 0xFF], "Blue"),
    ([0x80, 0x00, 0xFF], "Purple"),
    ([0xFF, 0x00, 0x80], "Pink"),
];
/// The sky's setting when the keyboard reported a sky that is none of [`SKIES`]: it is sent back as it was.
const SKY_AS_READ: u16 = 0xFFFF;
/// Parameter 9 of a starlight. Logitech's table leaves parameters 7 to 10 of the effect blank. g810-led sends 100 there
/// to the G PRO (the ninth byte of its effect packet, for effect index 5, which it calls "ripple" and says looks like
/// stars on the G410 and G810), and the K/DA of issue #40 froze its lights with 0 there: PeriHub sends 100 unless the
/// keyboard reported another value that is not 0 (unconfirmed: see docs/protocols/logitech-pro-kda.md).
const STARLIGHT_NINTH: u8 = 100;
const ID_STARLIGHT: u16 = 0x0005;
const ID_OFF: u16 = 0x0000;

/// The setting of a sky, and the choices offered: the palette, and the sky as read when it is not one of them.
fn sky_choice(sky: Rgb) -> (u16, Vec<(u16, String)>) {
    let mut values: Vec<(u16, String)> =
        SKIES.iter().enumerate().map(|(i, (_, n))| (i as u16, n.to_string())).collect();
    match SKIES.iter().position(|(c, _)| Rgb::from_bytes(c) == sky) {
        Some(i) => (i as u16, values),
        None => {
            values.push((SKY_AS_READ, format!("{} (as the keyboard has it)", sky.to_hex())));
            (SKY_AS_READ, values)
        }
    }
}

/// The sky a setting stands for; `None`: the sky as read (kept).
fn sky_of_value(value: u16) -> Result<Option<Rgb>> {
    match SKIES.get(value as usize) {
        Some((c, _)) => Ok(Some(Rgb::from_bytes(c))),
        None if value == SKY_AS_READ => Ok(None),
        None => Err(Error::Invalid(format!("sky colour {value}"))),
    }
}

/// The period offered, in ms: 1 to 20 seconds (g810-led sends any period; Logitech's table asks cycles and waves for
/// a multiple of the effect's period, which OpenRGB found to be its default period on the G810).
const PERIODS: std::ops::RangeInclusive<u16> = 1..=20;
const DEFAULT_PERIOD: u16 = 5000;

/// One effect a zone lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ZoneEffect {
    id: u16,
    caps: u16,
    period: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Zone {
    location: u16,
    effects: Vec<ZoneEffect>,
}

impl Zone {
    fn name(&self, index: usize) -> String {
        match self.location {
            1 => "Keys".into(),
            2 => "Logo".into(),
            l => format!("Zone {} (location {l})", index + 1),
        }
    }

    /// The ids of the period option and its label.
    fn period_option(&self, index: usize) -> (&'static str, &'static str) {
        match self.location {
            1 => ("keys-period", "Keys: time of one cycle"),
            2 => ("logo-period", "Logo: time of one cycle"),
            _ => [
                ("zone-1-period", "Zone 1: time of one cycle"),
                ("zone-2-period", "Zone 2: time of one cycle"),
                ("zone-3-period", "Zone 3: time of one cycle"),
                ("zone-4-period", "Zone 4: time of one cycle"),
            ][index.min(3)],
        }
    }

    /// The modes PeriHub can set on this zone, from the effects it lists.
    fn modes(&self, per_key: bool) -> Vec<(u8, &'static str)> {
        let mut modes = Vec::new();
        for e in &self.effects {
            match e.id {
                0x00 | 0x01 | 0x03 | 0x05 | 0x0A => modes.push((e.id as u8, mode_name(e.id as u8))),
                ID_WAVE => {
                    modes.push((WAVE, WAVES[0].1));
                    let bits: Vec<u8> = if e.caps & 0x1FE0 == 0 {
                        vec![1, 2, 3]
                    } else {
                        WAVE_BITS.iter().filter(|(_, bit)| e.caps & bit != 0).map(|(d, _)| *d).collect()
                    };
                    modes.extend(bits.into_iter().map(|d| (WAVE + d, WAVES[d as usize].1)));
                }
                _ => {}
            }
        }
        if per_key && self.location == 1 {
            modes.push((PER_KEY_MODE, mode_name(PER_KEY_MODE)));
        }
        modes
    }

    /// The id and label of the setting of a starlight's sky, where the zone lists starlight.
    fn sky_option(&self, index: usize) -> Option<(&'static str, &'static str)> {
        self.index_of(ID_STARLIGHT)?;
        Some(match self.location {
            1 => ("keys-sky", "Keys: Starlight, colour of the sky"),
            2 => ("logo-sky", "Logo: Starlight, colour of the sky"),
            _ => [
                ("zone-1-sky", "Zone 1: Starlight, colour of the sky"),
                ("zone-2-sky", "Zone 2: Starlight, colour of the sky"),
                ("zone-3-sky", "Zone 3: Starlight, colour of the sky"),
                ("zone-4-sky", "Zone 4: Starlight, colour of the sky"),
            ][index.min(3)],
        })
    }

    fn index_of(&self, id: u16) -> Option<u8> {
        self.effects.iter().position(|e| e.id == id).map(|i| i as u8)
    }

    fn has_period(&self) -> bool {
        self.effects.iter().any(|e| takes_period(e.id as u8) || e.id == ID_WAVE)
    }
}

/// What a zone shows, and what PeriHub keeps for the parts the effect does not use (the colour of a wave, the period of
/// a fixed colour): they are what the next effect is sent with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Look {
    mode: u8,
    /// The colour of the effect; the stars' colour of a starlight.
    color: Rgb,
    /// The sky of a starlight.
    sky: Rgb,
    period: u16,
}

/// A zone's effect as the keyboard reported it (0x8070 function 14): the effect index and its ten parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Playing {
    index: u8,
    params: [u8; 10],
}

/// The look of an effect the keyboard reported, with `memory` for what it does not use. `None`: an effect id PeriHub
/// does not show (it is named, not changed).
fn look_of(id: u16, p: &[u8; 10], memory: Look) -> Look {
    let color = Rgb::from_bytes(&p[0..3]);
    match id {
        0x00 => Look { mode: OFF, ..memory },
        0x01 => Look { mode: FIXED, color, ..memory },
        0x0A => Look { mode: BREATHING, color, period: u16::from_be_bytes([p[3], p[4]]), ..memory },
        0x03 => Look { mode: CYCLE, period: u16::from_be_bytes([p[5], p[6]]), ..memory },
        ID_WAVE => Look { mode: WAVE + p[7].min(0x3F), period: u16::from_be_bytes([p[9], p[6]]), ..memory },
        ID_STARLIGHT => Look { mode: STARLIGHT, color: Rgb::from_bytes(&p[3..6]), sky: color, ..memory },
        other => Look { mode: (other as u8).min(0x3F) | 0x80, ..memory },
    }
}

/// The ten parameters of a look. `kept`: what the keyboard reported for the same effect, whose bytes PeriHub does not
/// show (the ramp of a fixed colour, the waveform of a breathing) stay as they were.
fn params_of(look: &Look, kept: Option<&[u8; 10]>) -> [u8; 10] {
    let mut p = [0u8; 10];
    let keep = |i: usize, default: u8| kept.map_or(default, |k| k[i]);
    let [high, low] = look.period.to_be_bytes();
    match look.mode {
        FIXED => {
            p[0..3].copy_from_slice(&look.color.to_bytes());
            p[3] = keep(3, 0);
        }
        BREATHING => {
            p[0..3].copy_from_slice(&look.color.to_bytes());
            p[3..5].copy_from_slice(&[high, low]);
            p[5] = keep(5, 0);
            p[6] = keep(6, 0);
        }
        CYCLE => {
            p[5..7].copy_from_slice(&[high, low]);
            p[7] = keep(7, 0);
        }
        STARLIGHT => {
            // Logitech: 1–3 the sky, 4–6 the stars. The rest as the keyboard reported it, but the ninth never 0.
            p[0..3].copy_from_slice(&look.sky.to_bytes());
            p[3..6].copy_from_slice(&look.color.to_bytes());
            p[6] = keep(6, 0);
            p[7] = keep(7, 0);
            p[8] = match keep(8, STARLIGHT_NINTH) {
                0 => STARLIGHT_NINTH,
                v => v,
            };
            p[9] = keep(9, 0);
        }
        m if (WAVE..=WAVE + 8).contains(&m) => {
            if let Some(k) = kept {
                p[0..6].copy_from_slice(&k[0..6]);
            }
            p[6] = low;
            p[7] = m - WAVE;
            p[8] = keep(8, 100);
            p[9] = high;
        }
        _ => {}
    }
    p
}

/// The LEDs of 0x8080, and how many keys of each type function 1 reports.
type KeyList = (Vec<KeyLed>, Vec<(u16, usize)>);

/// One LED of the per-key lighting: its key type and key id (0x8080).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct KeyLed {
    kind: u16,
    id: u8,
}

/// The logo's key type of 0x8080. The others (OpenRGB): 0001 keys by HID usage, 0002 media, 0004 G keys, 0008 buttons,
/// 0040 indicators.
const LOGO_KEYS: u16 = 0x0010;
/// Entries in one answer of function 2, and in one write of function 3.
const KEYS_PER_FRAME: usize = 14;
/// The grid of the colours per key on the page.
const COLUMNS: u8 = 16;

/// The keys game mode can turn off, by HID usage (keyboard page), as the choices of the game mode settings. The
/// Windows and Menu keys are left out: Logitech's specification says game mode keeps them off whatever is sent.
const GAME_KEYS: &[(u8, &str)] = &[
    (0x29, "Esc"),
    (0x3A, "F1"),
    (0x3B, "F2"),
    (0x3C, "F3"),
    (0x3D, "F4"),
    (0x3E, "F5"),
    (0x3F, "F6"),
    (0x40, "F7"),
    (0x41, "F8"),
    (0x42, "F9"),
    (0x43, "F10"),
    (0x44, "F11"),
    (0x45, "F12"),
    (0x46, "Print Screen"),
    (0x47, "Scroll Lock"),
    (0x48, "Pause"),
    (0x35, "` (grave accent)"),
    (0x1E, "1"),
    (0x1F, "2"),
    (0x20, "3"),
    (0x21, "4"),
    (0x22, "5"),
    (0x23, "6"),
    (0x24, "7"),
    (0x25, "8"),
    (0x26, "9"),
    (0x27, "0"),
    (0x2D, "- (minus)"),
    (0x2E, "= (equals)"),
    (0x2A, "Backspace"),
    (0x49, "Insert"),
    (0x4A, "Home"),
    (0x4B, "Page Up"),
    (0x2B, "Tab"),
    (0x14, "Q"),
    (0x1A, "W"),
    (0x08, "E"),
    (0x15, "R"),
    (0x17, "T"),
    (0x1C, "Y"),
    (0x18, "U"),
    (0x0C, "I"),
    (0x12, "O"),
    (0x13, "P"),
    (0x2F, "[ (left bracket)"),
    (0x30, "] (right bracket)"),
    (0x31, "\\ (backslash)"),
    (0x4C, "Delete"),
    (0x4D, "End"),
    (0x4E, "Page Down"),
    (0x39, "Caps Lock"),
    (0x04, "A"),
    (0x16, "S"),
    (0x07, "D"),
    (0x09, "F"),
    (0x0A, "G"),
    (0x0B, "H"),
    (0x0D, "J"),
    (0x0E, "K"),
    (0x0F, "L"),
    (0x33, "; (semicolon)"),
    (0x34, "' (apostrophe)"),
    (0x32, "# (ISO, next to Enter)"),
    (0x28, "Enter"),
    (0xE1, "Left Shift"),
    (0x64, "\\ (ISO, next to Left Shift)"),
    (0x1D, "Z"),
    (0x1B, "X"),
    (0x06, "C"),
    (0x19, "V"),
    (0x05, "B"),
    (0x11, "N"),
    (0x10, "M"),
    (0x36, ", (comma)"),
    (0x37, ". (full stop)"),
    (0x38, "/ (slash)"),
    (0xE5, "Right Shift"),
    (0x52, "Up arrow"),
    (0xE0, "Left Ctrl"),
    (0xE2, "Left Alt"),
    (0x2C, "Space"),
    (0xE6, "Right Alt"),
    (0xE4, "Right Ctrl"),
    (0x50, "Left arrow"),
    (0x51, "Down arrow"),
    (0x4F, "Right arrow"),
];

const GAME_OFF: &str = "game-mode-off";
const GAME_ON: &str = "game-mode-on";
const GAME_RESET: &str = "game-mode-reset";
const GAME_RESET_VALUE: &str = "Every key on again (the Windows key stays off)";

/// The settings of a zone that is only sent to: one colour, and the effects that take none.
struct BlindZone {
    location: u16,
    color: &'static str,
    color_label: &'static str,
    effect: &'static str,
    effect_label: &'static str,
}

const BLIND_ZONES: [BlindZone; 2] = [
    BlindZone {
        location: 1,
        color: "keys-color",
        color_label: "Keys, one colour",
        effect: "keys-effect",
        effect_label: "Keys, effect",
    },
    BlindZone {
        location: 2,
        color: "logo-color",
        color_label: "Logo, one colour",
        effect: "logo-effect",
        effect_label: "Logo, effect",
    },
];

fn blind_modes(zone: &Zone) -> impl Iterator<Item = (u8, &'static str)> {
    zone.modes(false).into_iter().filter(|(mode, _)| !takes_color(*mode))
}

const FN_SWAP_ID: &str = "fn-swap";
const STARTUP_ID: &str = "startup";

/// Where the keyboard lists a feature.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Listed {
    index: u8,
    version: u8,
}

/// What the keyboard answered the first time, kept: none of it changes while it is plugged in.
#[derive(Debug)]
struct Probe {
    board: &'static Board,
    version: (u8, u8),
    /// Each feature of [`Board::used`], where the keyboard lists it.
    listed: Vec<(u16, &'static str, Option<Listed>)>,
    /// The whole feature table: id, flags, version.
    table: Vec<(u16, u8, u8)>,
    name: Option<String>,
    firmware: Vec<String>,
    keys_off_max: Option<u8>,
    layout: Option<u8>,
    rates_ms: Vec<u8>,
    /// 0x8070: non-volatile and extended capabilities, version, zones.
    nv_caps: u16,
    ext_caps: u16,
    leds_version: u8,
    zones: Vec<Zone>,
    /// 0x8080: the LEDs, or why they were not read.
    keys: std::result::Result<Vec<KeyLed>, String>,
    /// How many keys of each type function 1 reports.
    key_counts: Vec<(u16, usize)>,
    problems: Vec<String>,
    /// Reads the keyboard answered with an error: those parts are left out, the rest of the page stays.
    unread: Vec<String>,
}

impl Probe {
    fn new(board: &'static Board, version: (u8, u8)) -> Self {
        Self {
            board,
            version,
            listed: Vec::new(),
            table: Vec::new(),
            name: None,
            firmware: Vec::new(),
            keys_off_max: None,
            layout: None,
            rates_ms: Vec::new(),
            nv_caps: 0,
            ext_caps: 0,
            leds_version: 0,
            zones: Vec::new(),
            keys: Err("not read".into()),
            key_counts: Vec::new(),
            problems: Vec::new(),
            unread: Vec::new(),
        }
    }

    /// The feature is listed where PeriHub sends it.
    fn has(&self, id: u16) -> bool {
        self.listed
            .iter()
            .any(|(i, _, l)| *i == id && l.is_some_and(|l| self.board.used.iter().any(|u| u.0 == id && u.1 == l.index)))
    }

    fn version_of(&self, id: u16) -> u8 {
        self.listed.iter().find(|(i, _, _)| *i == id).and_then(|(_, _, l)| *l).map_or(0, |l| l.version)
    }

    /// The zones' effects can be read (extended capability 0x0001).
    fn effects_readable(&self) -> bool {
        self.has(0x8070) && self.ext_caps & 0x0001 != 0 && !self.zones.is_empty()
    }

    /// The saved effects can be read back (function 14 with its persistence byte, version 3 on).
    fn can_save(&self) -> bool {
        self.effects_readable() && self.leds_version >= 3
    }

    fn startup(&self) -> bool {
        self.has(0x8070) && self.nv_caps & 0x0001 != 0
    }
}

pub struct ProKda {
    board: &'static Board,
    probe: Option<Probe>,
    /// Per zone: what PeriHub keeps of its look (see [`Look`]), and what the keyboard reported last.
    looks: Vec<Look>,
    playing: Vec<Option<Playing>>,
    /// The colours per key PeriHub shows and sends, in the order of the probe's keys.
    frame: Vec<Rgb>,
    /// PeriHub sent a frame of colours per key since it last sent an effect to the keys: they show it.
    per_key_shown: bool,
    /// What the keys' zone reported right after that frame, on a keyboard whose effect is not stopped before it: while it
    /// reports the same, no other effect was set and the colours show.
    under_frame: Option<Playing>,
    /// The colours per key are read again at the next reading (after a frame was sent).
    frame_dirty: bool,
    /// The settings of the last reading, which a change must start from.
    last: Option<Settings>,
    sent: Vec<String>,
    /// The keyboard answered the read of its saved lighting with an error: PeriHub cannot check a save, so it offers none.
    saved_unreadable: bool,
    /// The keyboard answered the read of the effect a zone plays with an error: no lighting is shown or changed.
    effects_unreadable: bool,
    /// The startup effect can be saved although the zones' effects cannot (see [`Board::startup_alone`]).
    startup_alone: bool,
}

impl ProKda {
    pub fn new(board: &'static Board) -> Self {
        Self {
            board,
            probe: None,
            looks: Vec::new(),
            playing: Vec::new(),
            frame: Vec::new(),
            per_key_shown: false,
            under_frame: None,
            frame_dirty: true,
            last: None,
            sent: Vec::new(),
            saved_unreadable: false,
            effects_unreadable: false,
            startup_alone: false,
        }
    }

    /// The zones' effects can be saved, and the save checked.
    fn saves_effects(&self) -> bool {
        self.probe.as_ref().is_some_and(Probe::can_save) && !self.saved_unreadable && !self.effects_unreadable
    }

    /// The zones PeriHub only sends to, on a keyboard that does not say which effect they play.
    fn blind_zones(&self) -> &[Zone] {
        match &self.probe {
            Some(p)
                if self.board.blind_lighting && p.has(0x8070) && (!p.effects_readable() || self.effects_unreadable) =>
            {
                &p.zones
            }
            _ => &[],
        }
    }

    fn note(&mut self, what: String, result: &Result<Vec<u8>>) {
        let how = match result {
            Ok(_) => "answered".to_string(),
            Err(e) => e.to_string(),
        };
        self.sent.push(format!("{what} → {how}"));
        if self.sent.len() > 40 {
            self.sent.remove(0);
        }
    }

    /// Sends a change, and keeps it for the test report.
    fn send(&mut self, io: &mut Io, what: String, packet: &[u8]) -> Result<()> {
        let result = exchange(io, packet);
        self.note(what, &result);
        std::thread::sleep(self.board.pause);
        result.map(|_| ())
    }

    fn probe(&mut self, io: &mut Io) -> Result<Probe> {
        let answer = call(io, ROOT, f(1), &[0, 0, PING])?;
        if answer[2] != PING {
            return Err(Error::Protocol(format!("the ping came back as {:02x}", answer[2])));
        }
        let mut probe = Probe::new(self.board, (answer[0], answer[1]));
        if probe.version.0 < 2 {
            probe.problems.push(format!("the keyboard says HID++ {}.{}", probe.version.0, probe.version.1));
            return Ok(probe);
        }
        for &(id, index, name) in self.board.used {
            let r = call(io, ROOT, f(0), &id.to_be_bytes())?;
            let listed = (r[0] != 0).then_some(Listed { index: r[0], version: r[2] });
            if let Some(l) = listed
                && l.index != index
            {
                probe.problems.push(format!(
                    "the keyboard lists the {name} ({id:04x}) at index {:02x}, not at {index:02x} where PeriHub sends it",
                    l.index
                ));
            }
            probe.listed.push((id, name, listed));
        }
        if !probe.problems.is_empty() {
            return Ok(probe);
        }
        if probe.has(0x0001) {
            match soft(call(io, FEATURE_SET, f(0), &[]))? {
                Ok(r) => {
                    for index in 1..=r[0] {
                        match soft(call(io, FEATURE_SET, f(1), &[index]))? {
                            Ok(r) => probe.table.push((u16::from_be_bytes([r[0], r[1]]), r[2], r[3])),
                            Err(why) => {
                                probe.unread.push(format!("feature {index}: the keyboard answered {why}"));
                                break;
                            }
                        }
                    }
                }
                Err(why) => probe.unread.push(format!("the feature table: the keyboard answered {why}")),
            }
        }
        if probe.has(0x0003) {
            probe.firmware = crate::hidpp::firmware_from_entities(|n| call(io, DEVICE_INFO, f(1), &[n]))?;
        }
        if probe.has(0x0005) {
            match soft(call(io, NAME, f(0), &[]))? {
                Ok(r) => {
                    let length = r[0] as usize;
                    let mut name = Vec::new();
                    while name.len() < length.min(64) {
                        let Ok(chunk) = soft(call(io, NAME, f(1), &[name.len() as u8]))? else { break };
                        let take = (length - name.len()).min(chunk.len());
                        if take == 0 {
                            break;
                        }
                        name.extend_from_slice(&chunk[..take]);
                    }
                    probe.name = Some(String::from_utf8_lossy(&name).trim_end_matches('\0').to_string());
                }
                Err(why) => probe.unread.push(format!("the name: the keyboard answered {why}")),
            }
        }
        if probe.has(0x4522) {
            match soft(call(io, KEYS_OFF, f(0), &[]))? {
                Ok(r) => probe.keys_off_max = Some(r[0]),
                Err(why) => probe.unread.push(format!("the game mode keys: the keyboard answered {why}")),
            }
        }
        if probe.has(0x4540) {
            match soft(call(io, LAYOUT, f(0), &[]))? {
                Ok(r) => probe.layout = Some(r[0]),
                Err(why) => probe.unread.push(format!("the layout: the keyboard answered {why}")),
            }
        }
        if probe.has(0x8060) {
            match soft(call(io, self.board.rate, f(0), &[]))? {
                Ok(r) => {
                    let mask = r[0];
                    probe.rates_ms = (0..8).filter(|bit| mask & (1 << bit) != 0).map(|bit| bit + 1).collect();
                    if probe.rates_ms.is_empty() {
                        probe.problems.push("the keyboard lists no polling rate".into());
                    }
                }
                Err(why) => probe.unread.push(format!("the polling rates: the keyboard answered {why}")),
            }
        }
        if probe.has(0x8070) {
            match soft(call(io, self.board.leds, f(0), &[]))? {
                Ok(r) => Self::read_zones(io, &mut probe, &r)?,
                Err(why) => probe.unread.push(format!("the lighting effects: the keyboard answered {why}")),
            }
        }
        if probe.has(0x8080) {
            // The logo has a zone of its own: it keeps that zone's effect, and is left out of the colours per key.
            let logo_zone = probe.zones.iter().any(|z| z.location == 2);
            probe.keys = match Self::key_list(io, self.board) {
                Ok((keys, counts)) => {
                    probe.key_counts =
                        counts.into_iter().filter(|(kind, _)| !(logo_zone && *kind == LOGO_KEYS)).collect();
                    Ok(keys.into_iter().filter(|k| !(logo_zone && k.kind == LOGO_KEYS)).collect())
                }
                Err(Error::Hidpp(code)) => Err(format!("the keyboard answered {code}")),
                Err(Error::Protocol(text)) => Err(text),
                Err(Error::Timeout) => Err("no answer".into()),
                Err(e) => return Err(e),
            };
        }
        Ok(probe)
    }

    /// The lighting zones of 0x8070 and the effects each lists (functions 1 and 2), from the answer of function 0. A zone
    /// the keyboard answers with an error, and the ones after it, are left out.
    fn read_zones(io: &mut Io, probe: &mut Probe, info: &[u8]) -> Result<()> {
        let count = info[0];
        probe.nv_caps = u16::from_be_bytes([info[1], info[2]]);
        probe.ext_caps = u16::from_be_bytes([info[3], info[4]]);
        probe.leds_version = probe.version_of(0x8070);
        if count > 4 {
            probe.problems.push(format!("the keyboard says it has {count} lighting zones"));
        }
        'zones: for zone in 0..count.min(4) {
            let z = match soft(call(io, probe.board.leds, f(1), &[zone]))? {
                Ok(z) => z,
                Err(why) => {
                    probe.unread.push(format!("lighting zone {zone}: the keyboard answered {why}"));
                    break;
                }
            };
            if z[0] != zone || z[3] > 16 {
                probe.problems.push(format!("lighting zone {zone} was answered as {}", super::hex(&z[..5])));
                break;
            }
            let mut effects = Vec::new();
            for effect in 0..z[3] {
                let e = match soft(call(io, probe.board.leds, f(2), &[zone, effect]))? {
                    Ok(e) => e,
                    Err(why) => {
                        probe
                            .unread
                            .push(format!("effect {effect} of lighting zone {zone}: the keyboard answered {why}"));
                        break 'zones;
                    }
                };
                if e[0] != zone || e[1] != effect {
                    probe
                        .problems
                        .push(format!("effect {effect} of zone {zone} was answered as {}", super::hex(&e[..8])));
                    break;
                }
                effects.push(ZoneEffect {
                    id: u16::from_be_bytes([e[2], e[3]]),
                    caps: u16::from_be_bytes([e[4], e[5]]),
                    period: u16::from_be_bytes([e[6], e[7]]),
                });
            }
            probe.zones.push(Zone { location: u16::from_be_bytes([z[1], z[2]]), effects });
        }
        Ok(())
    }

    /// The LEDs of 0x8080: the key types (function 0), how many keys each has (function 1), and the keys (function 2).
    /// Also returns how many keys function 1 gives each type, which says how many pages of function 2 to read.
    fn key_list(io: &mut Io, board: &Board) -> Result<KeyList> {
        let info = call(io, board.per_key, f(0), &[])?;
        let types = u16::from_be_bytes([info[0], info[1]]);
        let (mut keys, mut counts) = (Vec::new(), Vec::new());
        for kind in board.key_types.iter().copied().filter(|t| types & t != 0) {
            let count = match call(io, board.per_key, f(1), &kind.to_be_bytes()) {
                Ok(r) => u16::from_be_bytes([r[0], r[1]]) as usize,
                Err(Error::Hidpp(_)) => continue,
                Err(e) => return Err(e),
            };
            if count == 0 {
                continue;
            }
            counts.push((kind, count));
            for (id, _) in Self::colors_of(io, board, kind, count)? {
                if keys.contains(&KeyLed { kind, id }) {
                    return Err(Error::Protocol(format!("key {kind:04x}/{id:02x} is listed twice")));
                }
                keys.push(KeyLed { kind, id });
            }
        }
        if keys.is_empty() {
            return Err(Error::Protocol("the keyboard lists no key with a colour of its own".into()));
        }
        Ok((keys, counts))
    }

    /// The keys of one type and their colours (function 2, 14 a page).
    fn colors_of(io: &mut Io, board: &Board, kind: u16, count: usize) -> Result<Vec<(u8, Rgb)>> {
        let mut out = Vec::new();
        for page in 0..count.div_ceil(KEYS_PER_FRAME).min(16) {
            let [t0, t1] = kind.to_be_bytes();
            let [s0, s1] = ((page * KEYS_PER_FRAME) as u16).to_be_bytes();
            let answer = exchange(io, &request(board.per_key, f(2), &[t0, t1, s0, s1, 0x00]))?;
            if answer.len() < 12 {
                return Err(Error::Protocol(format!("the colours per key came in {} bytes", answer.len())));
            }
            let entries = &answer[8..answer.len().min(VERY_LONG_REPORT)];
            for entry in entries.as_chunks::<4>().0 {
                if entry[0] != 0 {
                    out.push((entry[0], Rgb::from_bytes(&entry[1..4])));
                }
            }
        }
        Ok(out)
    }

    /// Sends every colour per key, a frame of up to 14 for each type, then shows them.
    fn send_frame(&mut self, io: &mut Io, colors: &[Rgb]) -> Result<()> {
        let keys = match self.probe.as_ref().map(|p| &p.keys) {
            Some(Ok(keys)) if keys.len() == colors.len() => keys.clone(),
            _ => return Err(Error::Invalid("the colours per key were not read".into())),
        };
        for &kind in self.board.key_types {
            let of_kind: Vec<(u8, Rgb)> =
                keys.iter().zip(colors).filter(|(k, _)| k.kind == kind).map(|(k, c)| (k.id, *c)).collect();
            for chunk in of_kind.chunks(KEYS_PER_FRAME) {
                let mut packet = vec![0u8; VERY_LONG_REPORT];
                packet[..4].copy_from_slice(&[VERY_LONG, DEVICE, self.board.per_key, f(3)]);
                packet[4..6].copy_from_slice(&kind.to_be_bytes());
                packet[6..8].copy_from_slice(&(chunk.len() as u16).to_be_bytes());
                for (i, (id, color)) in chunk.iter().enumerate() {
                    packet[8 + 4 * i] = *id;
                    packet[9 + 4 * i..12 + 4 * i].copy_from_slice(&color.to_bytes());
                }
                self.send(io, format!("colours per key, type {kind:04x}, {} keys", chunk.len()), &packet)?;
            }
        }
        self.send(io, "show the colours per key".into(), &request(self.board.per_key, f(5), &[]))?;
        self.frame = colors.to_vec();
        self.per_key_shown = true;
        self.under_frame = None;
        self.frame_dirty = true;
        Ok(())
    }

    /// Stops a zone's effect for the session (effect "off", persistence 0), so that the colours per key sent after it
    /// stay. Seen on the K/DA of issue #40: a frame sent while the keys play an effect shows for a moment, then the
    /// effect paints over it; OpenRGB lists a zone's effect set to off among the steps before per-key colours on the
    /// G810. A zone that lists no "off" is left as it is.
    fn stop_effect(&mut self, io: &mut Io, zone: usize) -> Result<()> {
        let z = &self.probe.as_ref().ok_or_else(|| Error::Invalid("the keyboard was not read".into()))?.zones[zone];
        let Some(index) = z.index_of(ID_OFF) else { return Ok(()) };
        let name = z.name(zone);
        let mut body = [0u8; 13];
        body[0] = zone as u8;
        body[1] = index;
        self.send(
            io,
            format!("{name}: no effect, so that the colours per key stay"),
            &request(self.board.leds, f(3), &body),
        )?;
        if let Some(playing) = self.playing.get_mut(zone) {
            *playing = Some(Playing { index, params: [0; 10] });
        }
        Ok(())
    }

    /// Sends a zone's effect, for the session (persistence 0) or also saved (1).
    fn send_effect(&mut self, io: &mut Io, zone: usize, look: &Look, persistence: u8) -> Result<[u8; 12]> {
        let z = &self.probe.as_ref().ok_or_else(|| Error::Invalid("the keyboard was not read".into()))?.zones[zone];
        let index = z.index_of(effect_id(look.mode)).ok_or_else(|| {
            Error::Invalid(format!("{}: {} is not one of its effects", z.name(zone), mode_name(look.mode)))
        })?;
        let name = z.name(zone);
        let kept = self.playing.get(zone).copied().flatten().filter(|p| p.index == index).map(|p| p.params);
        let params = params_of(look, kept.as_ref());
        let mut body = [0u8; 13];
        body[0] = zone as u8;
        body[1] = index;
        body[2..12].copy_from_slice(&params);
        body[12] = persistence;
        let what = format!("{name}: {}{}", mode_name(look.mode), if persistence == 0 { "" } else { ", saved" });
        self.send(io, what, &request(self.board.leds, f(3), &body))?;
        let mut sent = [0u8; 12];
        sent.copy_from_slice(&body[..12]);
        Ok(sent)
    }

    /// The effect a zone plays (persistence 0) or has saved (1).
    fn zone_effect(&self, io: &mut Io, zone: usize, persistence: u8) -> Result<Playing> {
        let r = call(io, self.board.leds, f(14), &[zone as u8, persistence])?;
        if r[0] != zone as u8 {
            return Err(Error::Protocol(format!("the effect of zone {zone} was answered for zone {}", r[0])));
        }
        let mut params = [0u8; 10];
        params.copy_from_slice(&r[2..12]);
        Ok(Playing { index: r[1], params })
    }

    fn reading(&mut self, io: &mut Io, probe: &Probe) -> Result<Reading> {
        let mut reading = Reading::default();
        let mut problems = probe.problems.clone();
        // Parts the keyboard answered with an error: left out, the rest of the page stays.
        let mut unread = probe.unread.clone();
        let mut details = vec![("HID++".to_string(), format!("{}.{}", probe.version.0, probe.version.1))];
        if let Some(name) = &probe.name {
            details.push(("Name".into(), name.clone()));
        }
        if !probe.firmware.is_empty() {
            reading.firmware = Some(probe.firmware.join(", "));
        }
        let mut settings = Settings::default();
        let mut limits = Limits::default();

        // Polling rate.
        if probe.has(0x8060) && !probe.rates_ms.is_empty() {
            match soft(call(io, self.board.rate, f(1), &[]))? {
                Ok(r) => {
                    let ms = r[0];
                    if probe.rates_ms.contains(&ms) {
                        let hz = 1000 / u16::from(ms);
                        settings.polling_hz = Some(hz);
                        details.push(("Polling interval (0x8060)".into(), format!("{ms} ms ({hz} Hz)")));
                    } else {
                        problems.push(format!("the polling rate reads {ms} ms, which is not one the keyboard lists"));
                    }
                    limits.polling_hz = probe.rates_ms.iter().map(|&ms| 1000 / u16::from(ms)).collect();
                }
                Err(why) => unread.push(format!("the polling rate: the keyboard answered {why}")),
            }
        }

        // Fn inversion.
        if probe.has(0x40A2) {
            match soft(call(io, FN_SWAP, f(0), &[]))? {
                Ok(r) => {
                    settings.options.insert(FN_SWAP_ID.into(), u16::from(r[0] & 1));
                    details.push(("Fn inversion by default".into(), if r[1] & 1 != 0 { "on" } else { "off" }.into()));
                    limits.options.push(Choice {
                        id: FN_SWAP_ID,
                        label: "Fn inversion",
                        values: vec![
                            (0, "Off: the F keys type F1–F12, with Fn their other function".into()),
                            (1, "On: the F keys do their other function, with Fn F1–F12".into()),
                        ],
                    });
                }
                Err(why) => unread.push(format!("the Fn inversion: the keyboard answered {why}")),
            }
        }

        // Lighting zones.
        let zones = probe.zones.clone();
        let mut readable = probe.effects_readable();
        let mut per_key_ok = probe.keys.is_ok();
        // What the zones play now (persistence 0), all of them before anything is built from it.
        let mut now = Vec::new();
        if readable {
            for (i, zone) in zones.iter().enumerate() {
                match self.zone_effect(io, i, 0) {
                    Ok(playing) => now.push(playing),
                    Err(Error::Hidpp(code)) => {
                        unread.push(format!("the effect {} plays: the keyboard answered {code}", zone.name(i)));
                        readable = false;
                        break;
                    }
                    Err(e) => return Err(e),
                }
            }
        }
        self.effects_unreadable = probe.effects_readable() && !readable;
        // The saved effects are read back too, unless the keyboard refused it once.
        let mut saving = probe.can_save() && !self.saved_unreadable && readable;
        if self.looks.len() != zones.len() {
            self.looks = zones
                .iter()
                .map(|_| Look { mode: OFF, color: Rgb::WHITE, sky: Rgb::BLACK, period: DEFAULT_PERIOD })
                .collect();
            self.playing = vec![None; zones.len()];
        }
        if probe.has(0x8070) && !probe.effects_readable() {
            details.push((
                "Lighting effects".into(),
                format!(
                    "the keyboard does not say which effect each zone plays (0x8070 version {}, extended capabilities {:04x}): {}",
                    probe.leds_version,
                    probe.ext_caps,
                    if self.board.blind_lighting { "PeriHub can only send one" } else { "not changed" }
                ),
            ));
        }
        if readable {
            let mut saved = Vec::new();
            for (i, zone) in zones.iter().enumerate() {
                let playing = now[i];
                let Some(effect) = zone.effects.get(playing.index as usize) else {
                    problems.push(format!("{} plays effect {}, which it does not list", zone.name(i), playing.index));
                    continue;
                };
                let mut look = look_of(effect.id, &playing.params, self.looks[i]);
                // The colours per key show while the keys play no effect: PeriHub stops it before it sends them. An
                // effect playing again (set by something else) paints over them.
                if zone.location == 1 && self.per_key_shown {
                    let shown = if self.board.stops_effect {
                        effect.id == ID_OFF || zone.index_of(ID_OFF).is_none()
                    } else {
                        *self.under_frame.get_or_insert(playing) == playing
                    };
                    if shown {
                        look.mode = PER_KEY_MODE;
                    } else {
                        self.per_key_shown = false;
                    }
                }
                self.looks[i] = look;
                self.playing[i] = Some(playing);
                if saving {
                    match self.zone_effect(io, i, 1) {
                        Ok(stored) => {
                            let text = match zone.effects.get(stored.index as usize) {
                                Some(e) => {
                                    let l = look_of(e.id, &stored.params, look);
                                    describe(&l)
                                }
                                None => format!("effect {}", stored.index),
                            };
                            saved.push(format!("{}: {text}", zone.name(i)));
                        }
                        // Observed on the PRO K/DA (issue #40): function 14 with persistence 1 answers HW_ERROR.
                        Err(Error::Hidpp(code)) => {
                            self.saved_unreadable = true;
                            saving = false;
                            saved.clear();
                            unread.push(format!(
                                "the saved lighting: the keyboard answered {code}, so PeriHub does not save it"
                            ));
                        }
                        Err(e) => return Err(e),
                    }
                }
                settings.leds.push(Led { mode: look.mode, brightness: None, color: look.color });
                limits.leds.push(LedLimits {
                    name: zone.name(i),
                    modes: zone.modes(per_key_ok),
                    brightness_step: None,
                    color: true,
                });
                if zone.has_period() {
                    let (id, label) = zone.period_option(i);
                    settings.options.insert(id.into(), look.period);
                    let mut values: Vec<(u16, String)> = PERIODS.map(|s| (s * 1000, format!("{s} s"))).collect();
                    for p in zone.effects.iter().map(|e| e.period).chain([look.period]) {
                        if p > 0 && !values.iter().any(|(v, _)| *v == p) {
                            values.push((p, format!("{p} ms")));
                        }
                    }
                    values.sort();
                    limits.options.push(Choice { id, label, values });
                }
                if let Some((id, label)) = zone.sky_option(i) {
                    let (value, values) = sky_choice(look.sky);
                    settings.options.insert(id.into(), value);
                    limits.options.push(Choice { id, label, values });
                }
            }
            if !saved.is_empty() {
                details.push(("Saved in the keyboard".into(), saved.join("; ")));
            }
        }

        // Startup effect.
        // It is stored as soon as it is sent, so only Save to memory sets it: no use where saving is not offered.
        self.startup_alone = false;
        if probe.startup() && (saving || self.board.startup_alone) {
            match soft(call(io, self.board.leds, f(4), &[0x00, 0x01]))? {
                Ok(r) if r[0..2] != [0x00, 0x01] || r[2] > 2 => {
                    problems.push(format!("the startup effect was answered as {}", super::hex(&r[..3])));
                }
                Ok(r) => {
                    // 0 is "never changed", which is on. It cannot be set again (it asks for no change): shown as on,
                    // so that an undo has something to send and to read back.
                    settings.options.insert(STARTUP_ID.into(), u16::from(r[2].max(1)));
                    limits.options.push(Choice {
                        id: STARTUP_ID,
                        label: "Startup effect (Save to memory only)",
                        values: vec![(1, "On".to_string()), (2, "Off".to_string())],
                    });
                    self.startup_alone = !saving;
                    if self.startup_alone {
                        details.push((
                            "Save to memory".into(),
                            "saves only the startup effect: the keyboard does not read back a saved lighting effect"
                                .into(),
                        ));
                    }
                }
                Err(why) => unread.push(format!("the startup effect: the keyboard answered {why}")),
            }
        }

        // Colours per key.
        match &probe.keys {
            Ok(keys) => {
                let keys = keys.clone();
                if self.frame_dirty || self.frame.len() != keys.len() {
                    let mut read = Vec::new();
                    for &(kind, count) in &probe.key_counts {
                        match Self::colors_of(io, self.board, kind, count) {
                            Ok(colors) => read.extend(colors.into_iter().map(|(id, c)| (kind, id, c))),
                            Err(Error::Hidpp(code)) => {
                                unread.push(format!("the colours per key: the keyboard answered {code}"));
                                per_key_ok = false;
                                break;
                            }
                            Err(e) => return Err(e),
                        }
                    }
                    if per_key_ok {
                        let mut frame = Vec::with_capacity(keys.len());
                        for k in &keys {
                            match read.iter().find(|(kind, id, _)| *kind == k.kind && *id == k.id) {
                                Some((_, _, c)) => frame.push(*c),
                                None => {
                                    problems.push(format!(
                                        "key {:04x}/{:02x} is missing from the colours per key",
                                        k.kind, k.id
                                    ));
                                    frame.push(Rgb::BLACK);
                                }
                            }
                        }
                        self.frame = frame;
                        self.frame_dirty = false;
                    } else {
                        self.frame = Vec::new();
                    }
                }
                if per_key_ok {
                    settings.key_colors = self.frame.clone();
                    if readable {
                        limits.key_colors = Some(KeyColorLimits {
                            columns: COLUMNS,
                            keys: keys.iter().map(key_action).collect(),
                            note: self.board.key_note.to_string(),
                            map: None,
                            show_mode: None,
                        });
                    }
                    details.push(("Colours per key".into(), format!("{} LEDs read", keys.len())));
                } else {
                    // Not shown, and not offered as a look for the keys.
                    for led in &mut limits.leds {
                        led.modes.retain(|m| m.0 != PER_KEY_MODE);
                    }
                }
            }
            Err(why) if probe.has(0x8080) => details.push(("Colours per key".into(), format!("not read: {why}"))),
            Err(_) => {}
        }

        if let Some(max) = probe.keys_off_max {
            details.push((
                "Game mode".into(),
                format!("turns off up to {max} keys besides the Windows key; the keyboard cannot report which"),
            ));
        }
        if let Some(code) = probe.layout {
            reading.layout = Some(crate::kblayout::logitech(code));
            details.push((
                "Layout".into(),
                format!("code {code} (Solaar reads 1 as ANSI; PeriHub names a code once a test report confirms it)"),
            ));
        }
        details.push(("Features".into(), feature_list(probe)));
        if !unread.is_empty() {
            details
                .push(("Not read".into(), format!("{} (the rest of the page works without them)", unread.join("; "))));
        }

        reading.details = details;
        if problems.is_empty() {
            reading.limits = limits;
        } else {
            reading.problem = Some(problems.join("; "));
        }
        self.last = Some(settings.clone());
        reading.settings = settings;
        Ok(reading)
    }

    fn zone_of(&self, location: u16) -> Option<usize> {
        self.probe.as_ref()?.zones.iter().position(|z| z.location == location)
    }
}

/// A look in words, for the details.
fn describe(look: &Look) -> String {
    let name = mode_name(look.mode);
    let mut text = if look.mode & 0x80 != 0 && look.mode != PER_KEY_MODE {
        format!("effect id {:#04x}", look.mode & 0x3F)
    } else {
        name.split(" (").next().unwrap_or(name).to_string()
    };
    if look.mode == STARLIGHT {
        text.push_str(&format!(", stars {}, sky {}", look.color.to_hex(), look.sky.to_hex()));
    } else if takes_color(look.mode) {
        text.push_str(&format!(", {}", look.color.to_hex()));
    }
    if takes_period(look.mode) {
        text.push_str(&format!(", {} ms", look.period));
    }
    text
}

/// The feature table in words, for the details and the test report.
fn feature_list(probe: &Probe) -> String {
    let named = |id: u16| {
        probe
            .board
            .used
            .iter()
            .find(|u| u.0 == id)
            .map(|u| u.2)
            .or_else(|| NAMES.iter().find(|n| n.0 == id).map(|n| n.1))
    };
    probe
        .table
        .iter()
        .map(|&(id, flags, version)| {
            let hidden = if flags & 0x40 != 0 { ", hidden" } else { "" };
            match named(id) {
                Some(name) => format!("{id:04x} v{version} {name}{hidden}"),
                None => format!("{id:04x} v{version} (no public name){hidden}"),
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// The key an LED of the per-key lighting is, where it is a key of the keyboard page.
fn key_action(key: &KeyLed) -> Option<KeyAction> {
    match (key.kind, key.id) {
        (0x0001, 0xE0..=0xE7) => Some(KeyAction::Modifier { bit: 1 << (key.id - 0xE0) }),
        (0x0001, usage) => Some(KeyAction::Key { usage }),
        _ => None,
    }
}

impl Driver for ProKda {
    fn commands(&self) -> Vec<Command> {
        self.board.commands.to_vec()
    }

    fn model_variant(&self) -> Option<&'static str> {
        let name = self.probe.as_ref()?.name.as_deref()?;
        self.board.names.iter().copied().find(|n| *n == name)
    }

    fn source(&self) -> &'static str {
        self.board.source
    }

    fn profiles(&self) -> u8 {
        1
    }

    fn can_save(&self) -> bool {
        self.saves_effects() || self.startup_alone
    }

    fn save_partial(&self) -> bool {
        self.startup_alone
    }

    fn cannot_save(&self, from: &Settings, to: &Settings) -> Option<String> {
        if !self.startup_alone {
            return None;
        }
        let mut only_startup = from.clone();
        if let Some(&startup) = to.options.get(STARTUP_ID) {
            only_startup.options.insert(STARTUP_ID.into(), startup);
        }
        (only_startup == *from || only_startup != *to).then(|| {
            "only the startup effect can be saved in this keyboard, because it does not read back a saved lighting effect. Change the startup effect alone and save it, and use Apply for the rest".into()
        })
    }

    fn sent(&self) -> Vec<String> {
        self.sent.clone()
    }

    fn blind_settings(&self) -> Vec<BlindSetting> {
        let mut settings = Vec::new();
        for zone in self.blind_zones() {
            let Some(b) = BLIND_ZONES.iter().find(|b| b.location == zone.location) else { continue };
            if zone.index_of(u16::from(FIXED)).is_some() {
                settings.push(BlindSetting::new(b.color, b.color_label, BlindKind::Color));
            }
            let values: Vec<String> = blind_modes(zone).map(|(_, name)| name.to_string()).collect();
            if !values.is_empty() {
                settings.push(BlindSetting::new(b.effect, b.effect_label, BlindKind::Choice { values }));
            }
        }
        if self.probe.as_ref().is_some_and(|p| p.has(0x4522)) {
            let keys: Vec<String> = GAME_KEYS.iter().map(|(_, n)| n.to_string()).collect();
            settings.extend([
                BlindSetting::new(GAME_OFF, "Game mode: also turn off", BlindKind::Choice { values: keys.clone() }),
                BlindSetting::new(GAME_ON, "Game mode: turn back on", BlindKind::Choice { values: keys }),
                BlindSetting::new(GAME_RESET, "Game mode", BlindKind::Choice { values: vec![GAME_RESET_VALUE.into()] }),
            ]);
        }
        settings
    }

    fn send_blind(&mut self, io: &mut Io, id: &str, value: &BlindValue) -> Result<()> {
        if let Some(b) = BLIND_ZONES.iter().find(|b| id == b.color || id == b.effect) {
            let not_here = || Error::Invalid(format!("{id} is not a setting of this keyboard"));
            let zone = self.blind_zones().iter().position(|z| z.location == b.location).ok_or_else(not_here)?;
            let (mode, color) = match value {
                BlindValue::Color(color) if id == b.color => (FIXED, *color),
                BlindValue::Choice(name) if id == b.effect => {
                    let mode = blind_modes(&self.blind_zones()[zone]).find(|(_, n)| n == name).map(|(m, _)| m);
                    (mode.ok_or_else(|| Error::Invalid(format!("{id}: {name}")))?, Rgb::WHITE)
                }
                _ => return Err(Error::Invalid(format!("{id}: wrong kind of value"))),
            };
            let look = Look { mode, color, sky: Rgb::BLACK, period: DEFAULT_PERIOD };
            return self.send_effect(io, zone, &look, 0).map(|_| ());
        }
        let BlindValue::Choice(name) = value else {
            return Err(Error::Invalid(format!("{id}: wrong kind of value")));
        };
        let usage = || {
            GAME_KEYS
                .iter()
                .find(|(_, n)| n == name)
                .map(|(u, _)| *u)
                .ok_or_else(|| Error::Invalid(format!("{name} is not a key game mode can turn off")))
        };
        match id {
            GAME_OFF => {
                let u = usage()?;
                self.send(io, format!("game mode: turn off {name}"), &request(KEYS_OFF, f(1), &[u, 0]))
            }
            GAME_ON => {
                let u = usage()?;
                self.send(io, format!("game mode: turn {name} back on"), &request(KEYS_OFF, f(2), &[u, 0]))
            }
            GAME_RESET if name == GAME_RESET_VALUE => {
                self.send(io, "game mode: every key on again".into(), &request(KEYS_OFF, f(3), &[]))
            }
            _ => Err(Error::Invalid(format!("{id} is not a setting of this keyboard"))),
        }
    }

    fn read(&mut self, io: &mut Io) -> Result<Reading> {
        if self.probe.is_none() {
            let probe = match self.probe(io) {
                Ok(probe) => probe,
                Err(Error::Hidpp(code)) => {
                    io.forbid_changes();
                    return Ok(Reading {
                        problem: Some(format!("the keyboard answered a read with an error: {code}")),
                        ..Default::default()
                    });
                }
                Err(Error::Protocol(text)) => {
                    io.forbid_changes();
                    return Ok(Reading { problem: Some(text), ..Default::default() });
                }
                Err(e) => return Err(e),
            };
            self.probe = Some(probe);
        }
        let probe = self.probe.take().expect("probed above");
        let result = self.reading(io, &probe);
        self.probe = Some(probe);
        match result {
            Ok(reading) => Ok(reading),
            Err(Error::Hidpp(code)) => {
                self.last = None;
                Ok(Reading {
                    problem: Some(format!("the keyboard answered a read with an error: {code}")),
                    ..Default::default()
                })
            }
            Err(Error::Protocol(text)) => {
                self.last = None;
                Ok(Reading { problem: Some(text), ..Default::default() })
            }
            Err(e) => Err(e),
        }
    }

    fn stored_at_once(&self, from: &Settings, to: &Settings) -> Option<String> {
        (from.options.get(STARTUP_ID) != to.options.get(STARTUP_ID)).then(|| "The startup effect".to_string())
    }

    fn apply(&mut self, io: &mut Io, from: &Settings, to: &Settings) -> Result<()> {
        if self.last.as_ref() != Some(from) {
            return Err(Error::Invalid("the keyboard's settings changed since they were read".into()));
        }
        let probe = self.probe.as_ref().ok_or_else(|| Error::Invalid("the keyboard was not read".into()))?;
        let (rates, zones) = (probe.rates_ms.clone(), probe.zones.clone());

        if to.polling_hz != from.polling_hz {
            let ms = rates
                .iter()
                .copied()
                .find(|&ms| Some(1000 / u16::from(ms)) == to.polling_hz)
                .ok_or_else(|| Error::Invalid(format!("polling rate {:?} Hz", to.polling_hz)))?;
            self.send(io, format!("polling rate {ms} ms"), &request(self.board.rate, f(2), &[ms]))?;
        }
        if let (Some(&a), Some(&b)) = (from.options.get(FN_SWAP_ID), to.options.get(FN_SWAP_ID))
            && a != b
        {
            if b > 1 {
                return Err(Error::Invalid("Fn inversion".into()));
            }
            self.send(io, format!("Fn inversion {b}"), &request(FN_SWAP, f(1), &[b as u8]))?;
        }
        if let (Some(&a), Some(&b)) = (from.options.get(STARTUP_ID), to.options.get(STARTUP_ID))
            && a != b
        {
            if !(1..=2).contains(&b) {
                return Err(Error::Invalid("startup effect".into()));
            }
            self.send(io, format!("startup effect {b}"), &request(self.board.leds, f(5), &[0x00, 0x01, b as u8]))?;
        }

        // The keys first (an effect, or the colours per key), then the other zones: the logo's effect comes after a
        // frame of colours per key.
        let keys_zone = self.zone_of(1);
        let mut order: Vec<usize> = (0..zones.len()).collect();
        order.sort_by_key(|&i| Some(i) != keys_zone);
        let colors_changed = to.key_colors != from.key_colors;
        let mut frame_sent = false;
        for i in order {
            let (Some(old), Some(new)) = (from.leds.get(i), to.leds.get(i)) else { continue };
            let zone = &zones[i];
            let period_of = |s: &Settings| s.options.get(zone.period_option(i).0).copied();
            let sky_of = |s: &Settings| zone.sky_option(i).and_then(|(id, _)| s.options.get(id).copied());
            let sky = match sky_of(to) {
                Some(value) => sky_of_value(value)?.unwrap_or(self.looks[i].sky),
                None => self.looks[i].sky,
            };
            let mut look =
                Look { mode: new.mode, color: new.color, sky, period: period_of(to).unwrap_or(self.looks[i].period) };
            if new.mode == PER_KEY_MODE {
                if Some(i) != keys_zone {
                    return Err(Error::Invalid(format!("{}: colours per key are for the keys", zone.name(i))));
                }
                if old.mode != PER_KEY_MODE || colors_changed {
                    // The keys' effect stops first, or it paints over the frame (issue #40).
                    if old.mode != PER_KEY_MODE && self.board.stops_effect {
                        self.stop_effect(io, i)?;
                    }
                    self.send_frame(io, &to.key_colors)?;
                    frame_sent = true;
                }
                look.mode = PER_KEY_MODE;
                self.looks[i] = look;
                continue;
            }
            // After a frame of colours per key, the other zones (the logo) get their effect again (K/DA).
            let matters = old.mode != new.mode
                || (takes_color(new.mode) && old.color != new.color)
                || (takes_period(new.mode) && period_of(from) != period_of(to))
                || (new.mode == STARLIGHT && sky_of(from) != sky_of(to))
                || (frame_sent && self.board.stops_effect && new.mode & 0x80 == 0);
            if matters {
                self.send_effect(io, i, &look, 0)?;
                if Some(i) == keys_zone {
                    self.per_key_shown = false;
                }
            }
            self.looks[i] = look;
        }
        // Colours per key changed while the keys show an effect: kept for when they show them.
        if colors_changed && !frame_sent {
            if to.key_colors.len() != self.frame.len() {
                return Err(Error::Invalid("colours per key".into()));
            }
            self.frame = to.key_colors.clone();
        }
        Ok(())
    }

    fn save(&mut self, io: &mut Io) -> Result<()> {
        // The startup effect is stored already: it is all that changed (see `cannot_save`).
        if self.startup_alone {
            return Ok(());
        }
        if !self.saves_effects() {
            return Err(Error::Invalid(
                "this keyboard cannot read its saved lighting back, so PeriHub does not save it".into(),
            ));
        }
        if self.per_key_shown {
            return Err(Error::Invalid(
                "the colours per key are not stored in the keyboard: PeriHub knows no command for that. Pick an effect for the keys to save the lighting".into(),
            ));
        }
        let count = self.probe.as_ref().map_or(0, |p| p.zones.len());
        for zone in 0..count {
            let look = self.looks[zone];
            // An effect PeriHub does not show is saved as the keyboard reported it.
            let sent = match self.playing[zone].filter(|_| look.mode & 0x80 != 0) {
                Some(playing) => {
                    let mut body = [0u8; 13];
                    body[0] = zone as u8;
                    body[1] = playing.index;
                    body[2..12].copy_from_slice(&playing.params);
                    body[12] = 1;
                    self.send(
                        io,
                        format!("zone {zone}: effect {} as read, saved", playing.index),
                        &request(self.board.leds, f(3), &body),
                    )?;
                    body[..12].try_into().expect("12 bytes")
                }
                None => self.send_effect(io, zone, &look, 1)?,
            };
            let stored = self.zone_effect(io, zone, 1)?;
            if stored.index != sent[1] || stored.params != sent[2..12] {
                return Err(Error::Protocol(format!(
                    "zone {zone}: the keyboard's memory reads back effect {} with {} instead of what was saved",
                    stored.index,
                    super::hex(&stored.params)
                )));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
