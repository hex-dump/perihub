//! Hall-effect keyboards on the W669 / Artery platform (`2e3c:c368` Wraith W60 and `2e3c:c365`
//! AULA WIN60 HE / X68HE / other W669 keyboards). The protocol is in `docs/protocols/wraith-he.md`,
//! from AulaControl (Apache-2.0), which documents the WIN60 HE (`2e3c:c365`); the W60 (`2e3c:c368`)
//! and X68HE (`2e3c:c365`, issue #123) have the same configuration collection. No code was copied.
//! A W60 with firmware V3.22.19 (issue #35) and a W669 with firmware V3.22.02 (issue #254) answered the
//! reads on Windows: PeriHub reads the model, the firmware and the key and side lighting, and changes
//! the lighting as an experimental feature (mode, speed, brightness, both colours, direction and full
//! colour, each zone as one write, read back and undone unless kept). Nothing else is written: key
//! travel, SOCD and per-key colours need facts the documentation does not give from captures.
//!
//! The configuration collection can also send how far each key is pressed while the vendor's travel
//! test runs. PeriHub never asks for that, skips such reports, and on Linux the keyboard needs a rule
//! the user turns on (not in this build).

use std::time::Duration;

use super::task::Driver;
use super::{Choice, Command, Effect, Io, Kind, Led, LedLimits, Limits, Model, Protocol, Reading, Settings};
use crate::color::Rgb;
use crate::error::{Error, Result};

/// Report number, then 63 bytes.
const REPORT_ID: u8 = 0x01;
const REPORT: usize = 64;

const DEVICE_INFO: u8 = 0x0D;
const KEY_LIGHT: u8 = 0x07;
const SIDE_LIGHT: u8 = 0x08;
/// Second byte of a lighting request. The answer repeats the command but has 0 here.
const READ: u8 = 0x01;
/// Second byte of a lighting write.
const WRITE: u8 = 0x00;
/// The length byte of a lighting write: 14, where the answer to a read says 12 (AulaControl's captures).
const WRITE_LENGTH: u8 = 0x0E;
/// The values of a lighting answer.
const VALUES: usize = 12;
/// Speed and brightness count 0 to 4.
const LEVELS: u8 = 4;
/// What one brightness level is, in percent.
const STEP: u8 = 25;

const TIMEOUT: Duration = Duration::from_millis(500);
/// A lighting write may be answered or not (AulaControl saw the write succeed without an answer): it is not waited for long.
const ACK_TIMEOUT: Duration = Duration::from_millis(300);
/// After a write, answers still on their way are dropped for this long, so that none is taken for the answer to a read.
const SETTLE: Duration = Duration::from_millis(50);

/// Everything PeriHub may send, after the report number: three reads and the two lighting writes.
pub const COMMANDS: &[Command] = &[
    Command { prefix: &[REPORT_ID, DEVICE_INFO, 0x00, 0x00, 0x00], at: 0, effect: Effect::Read, name: "read model" },
    Command { prefix: &[REPORT_ID, KEY_LIGHT, READ], at: 0, effect: Effect::Read, name: "read key lighting" },
    Command { prefix: &[REPORT_ID, SIDE_LIGHT, READ], at: 0, effect: Effect::Read, name: "read side lighting" },
    Command {
        prefix: &[REPORT_ID, KEY_LIGHT, WRITE, 0x00, 0x00, WRITE_LENGTH],
        at: 0,
        effect: Effect::Change,
        name: "set key lighting",
    },
    Command {
        prefix: &[REPORT_ID, SIDE_LIGHT, WRITE, 0x00, 0x00, WRITE_LENGTH],
        at: 0,
        effect: Effect::Change,
        name: "set side lighting",
    },
];

/// What a model of the family may do.
#[derive(Debug, Clone, Copy)]
pub struct Params {
    /// The lighting may be changed (experimental). Only where a keyboard of the platform answered the reads as
    /// documented; an id added by itself from a request's descriptors is read only until someone has tried it.
    pub edit: bool,
}

impl Params {
    pub const READ: Params = Params { edit: false };
    pub const EDIT: Params = Params { edit: true };
}

pub const MODELS: &[Model] = &[
    Model {
        vendor_id: 0x2E3C,
        product_ids: &[0xC368],
        brand: "Wraith",
        name: "W60",
        kind: Kind::Keyboard,
        interface: Some(2),
        usage_page: Some(0xFF1B),
        protocol: Protocol::Wraith(Params::EDIT),
    },
    Model {
        vendor_id: 0x2E3C,
        product_ids: &[0xC365],
        brand: "Artery",
        name: "W669 keyboard 2e3c c365",
        kind: Kind::Keyboard,
        interface: Some(2),
        usage_page: Some(0xFF1B),
        protocol: Protocol::Wraith(Params::EDIT),
    },
];

/// The effects AulaControl lists for the WIN60 HE's lighting, by the number the keyboard uses. Custom (10, per-key
/// colours PeriHub does not write) and the microphone effect (100) are not offered; a keyboard that is in a mode
/// that is not here (the W60's side lighting reads 5) shows it as a number and keeps it unless it is changed.
const MODES: &[(u8, &str)] = &[
    (0, "Static"),
    (1, "Breath"),
    (2, "Wave"),
    (3, "Neon"),
    (4, "Radar"),
    (6, "Reactive"),
    (7, "Aurora"),
    (8, "Ripple"),
    (9, "Twinkle"),
    (11, "Cross"),
    (12, "Speed respond"),
    (14, "Auto ripple"),
    (15, "Striation"),
    (16, "Fireworks"),
];

/// One of the two lighting zones: its command, and how the page names it and its settings.
struct Zone {
    command: u8,
    name: &'static str,
    second_name: &'static str,
    speed: &'static str,
    speed_label: &'static str,
    direction: &'static str,
    direction_label: &'static str,
    full: &'static str,
    full_label: &'static str,
}

static ZONES: [Zone; 2] = [
    Zone {
        command: KEY_LIGHT,
        name: "Key lighting",
        second_name: "Key lighting, second colour",
        speed: "key_speed",
        speed_label: "Key lighting speed",
        direction: "key_direction",
        direction_label: "Key lighting direction",
        full: "key_full_colour",
        full_label: "Key lighting full colour",
    },
    Zone {
        command: SIDE_LIGHT,
        name: "Side lighting",
        second_name: "Side lighting, second colour",
        speed: "side_speed",
        speed_label: "Side lighting speed",
        direction: "side_direction",
        direction_label: "Side lighting direction",
        full: "side_full_colour",
        full_label: "Side lighting full colour",
    },
];

/// A request: the report number, the command and its second byte, zeros up to 64 bytes.
fn request(command: u8, second: u8) -> [u8; REPORT] {
    let mut r = [0u8; REPORT];
    r[0] = REPORT_ID;
    r[1] = command;
    r[2] = second;
    r
}

/// The text of a device-info answer: its length is at byte 5 (after the report number; the W60 says
/// 0x32 even when the text is shorter, the rest is zeros), the text follows.
fn info_text(answer: &[u8; REPORT]) -> Option<String> {
    let len = answer[5] as usize;
    let text = answer.get(6..6 + len)?;
    let text: Vec<u8> = text.iter().copied().take_while(|&b| b != 0).collect();
    (!text.is_empty() && text.iter().all(|b| (0x20..0x7F).contains(b))).then(|| String::from_utf8(text).unwrap())
}

/// What a device-info answer holds, by the index at byte 4: 0 is the model, 1 the build date.
fn info_label(answer: &[u8; REPORT]) -> String {
    match answer[4] {
        0 => "Model".into(),
        1 => "Firmware date".into(),
        n => format!("Device info {n}"),
    }
}

/// The version, the last field of the model text (`W669,34,KB,ML,AP61HEARGB,V3.22.19`).
fn firmware(model: &str) -> Option<String> {
    let last = model.rsplit(',').next()?;
    (last.len() > 1 && last.starts_with('V') && last[1..].chars().all(|c| c.is_ascii_digit() || c == '.'))
        .then(|| last.to_string())
}

/// A lighting answer: 12 values after the length (0x0c). A write has the same 12 values after its length (0x0e).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Lighting {
    /// A number: the effects of the WIN60 HE are in [`MODES`].
    mode: u8,
    /// 0 to 4.
    speed: u8,
    /// 0 to 4.
    brightness: u8,
    colour: [u8; 3],
    second_colour: [u8; 3],
    /// A number: what it means for each effect is not known.
    direction: u8,
    /// 1: the effect cycles through all colours instead of using the colour.
    full_colour: u8,
    /// The last value. Not documented anywhere: shown as the number, and sent back as it was read.
    last: u8,
}

impl Lighting {
    /// Report number, command, second byte, 0, index, length, then the values.
    fn parse(a: &[u8; REPORT]) -> Option<Self> {
        if (a[5] as usize) < VALUES {
            return None;
        }
        let v = &a[6..6 + VALUES];
        Some(Self {
            mode: v[0],
            speed: v[1],
            brightness: v[2],
            colour: [v[3], v[4], v[5]],
            second_colour: [v[6], v[7], v[8]],
            direction: v[9],
            full_colour: v[10],
            last: v[11],
        })
    }

    /// Whether the figures are those PeriHub can show and send back: speed and brightness count 0 to 4.
    fn in_range(&self) -> bool {
        self.speed <= LEVELS && self.brightness <= LEVELS
    }

    fn values(&self) -> [u8; VALUES] {
        let [r, g, b] = self.colour;
        let [r2, g2, b2] = self.second_colour;
        [self.mode, self.speed, self.brightness, r, g, b, r2, g2, b2, self.direction, self.full_colour, self.last]
    }

    fn text(&self) -> String {
        let hex = |c: [u8; 3]| format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2]);
        let full = match self.full_colour {
            0 => "off".to_string(),
            1 => "on (rainbow)".to_string(),
            n => n.to_string(),
        };
        format!(
            "mode {}, speed {}/4, brightness {}/4, colour {}, second colour {}, direction {}, full colour {}, last byte {}",
            self.mode,
            self.speed,
            self.brightness,
            hex(self.colour),
            hex(self.second_colour),
            self.direction,
            full,
            self.last
        )
    }
}

/// A lighting write: the report number, the command, the second byte (0), index 0, the length (14) and the 12 values,
/// then zeros. The same as in AulaControl's captures of the vendor's page (`07 00 00 00 0e 00 04 03 ff 00 00 …`).
fn write_request(command: u8, light: &Lighting) -> [u8; REPORT] {
    let mut r = request(command, WRITE);
    r[5] = WRITE_LENGTH;
    r[6..6 + VALUES].copy_from_slice(&light.values());
    r
}

/// What the page shows of a zone, in two LEDs: the zone with its effect, brightness and colour, then its second colour.
fn leds_of(light: &Lighting) -> [Led; 2] {
    [
        Led { mode: light.mode, brightness: Some(light.brightness * STEP), color: Rgb::from_bytes(&light.colour) },
        Led { mode: 0, brightness: None, color: Rgb::from_bytes(&light.second_colour) },
    ]
}

fn numbers(from: u8, to: u8) -> Vec<(u16, String)> {
    (from..=to).map(|v| (u16::from(v), v.to_string())).collect()
}

/// A setting that is a number the keyboard gave, offered with the values PeriHub knows; one it read that is not among
/// them is offered too, so that the page shows it and keeps it.
fn offered(known: Vec<(u16, String)>, read: u8) -> Vec<(u16, String)> {
    let mut values = known;
    if !values.iter().any(|(v, _)| *v == u16::from(read)) {
        values.push((u16::from(read), format!("{read} (as the keyboard set it)")));
    }
    values
}

fn choices(zone: &Zone, light: &Lighting) -> [Choice; 3] {
    [
        Choice { id: zone.speed, label: zone.speed_label, values: numbers(0, LEVELS) },
        // What the numbers mean depends on the effect and is not documented: the figures are shown as they are.
        Choice { id: zone.direction, label: zone.direction_label, values: offered(numbers(0, 1), light.direction) },
        Choice {
            id: zone.full,
            label: zone.full_label,
            values: offered(vec![(0, "Off".into()), (1, "On (rainbow)".into())], light.full_colour),
        },
    ]
}

/// The lighting of zone `index` as `settings` ask for it, checked: `base` is what the keyboard held, whose last value
/// goes back as it was.
fn lighting_of(zone: &Zone, index: usize, settings: &Settings, base: &Lighting) -> Result<Lighting> {
    let invalid = |what: &str| Error::Invalid(format!("{}: {what}", zone.name));
    let (Some(main), Some(second)) = (settings.leds.get(index * 2), settings.leds.get(index * 2 + 1)) else {
        return Err(invalid("not read"));
    };
    if second.mode != 0 || second.brightness.is_some() {
        return Err(invalid("second colour"));
    }
    if main.mode != base.mode && !MODES.iter().any(|(m, _)| *m == main.mode) {
        return Err(invalid(&format!("mode {}", main.mode)));
    }
    let brightness = main
        .brightness
        .filter(|b| *b <= 100 && b.is_multiple_of(STEP))
        .map(|b| b / STEP)
        .ok_or_else(|| invalid("brightness"))?;
    let option = |id: &str, max: u8| -> Result<u8> {
        settings.options.get(id).and_then(|v| u8::try_from(*v).ok()).filter(|v| *v <= max).ok_or_else(|| invalid(id))
    };
    let direction = option(zone.direction, 255)?;
    let full_colour = option(zone.full, 255)?;
    if full_colour > 1 && full_colour != base.full_colour {
        return Err(invalid("full colour"));
    }
    Ok(Lighting {
        mode: main.mode,
        speed: option(zone.speed, LEVELS)?,
        brightness,
        colour: main.color.to_bytes(),
        second_colour: second.color.to_bytes(),
        direction,
        full_colour,
        last: base.last,
    })
}

pub struct Wraith {
    p: Params,
    /// What each zone held when it was last read, when it looked as documented: the one a change starts from.
    last: Vec<(&'static Zone, Lighting)>,
    /// What was sent that changes something, with the keyboard's answer, for the test report.
    sent: Vec<String>,
}

impl Wraith {
    pub fn new(p: Params) -> Self {
        Self { p, last: Vec::new(), sent: Vec::new() }
    }

    /// Sends one lighting write, and drops what the keyboard sends after it (an answer, if it gives one), so that the
    /// read that follows gets only its own answer.
    fn send(&mut self, io: &mut Io, zone: &Zone, light: &Lighting) -> Result<()> {
        let req = write_request(zone.command, light);
        let mut answer = [0u8; REPORT];
        let result = match io.numbered_output_exchange(&req, &mut answer, ACK_TIMEOUT, answers(zone.command)) {
            Ok(()) => format!("answered {}", super::hex(&answer[..18])),
            Err(Error::Timeout) => "no answer (the keyboard does not always give one)".into(),
            Err(e) => {
                self.note(zone, &req, &e.to_string());
                return Err(e);
            }
        };
        self.note(zone, &req, &result);
        let mut late = [0u8; REPORT];
        while io.read_matching(&mut late, SETTLE, answers(zone.command)).is_ok() {}
        Ok(())
    }

    fn note(&mut self, zone: &Zone, req: &[u8; REPORT], result: &str) {
        self.sent.push(format!("{}: {}, {result}", zone.name.to_lowercase(), super::hex(&req[..18])));
        if self.sent.len() > 24 {
            self.sent.remove(0);
        }
    }
}

/// An answer to `command`: the reports the keyboard sends by itself (key travel) are skipped.
fn answers(command: u8) -> impl Fn(&[u8]) -> bool {
    move |r: &[u8]| r[0] == REPORT_ID && r[1] == command
}

impl Driver for Wraith {
    fn commands(&self) -> Vec<Command> {
        if self.p.edit {
            COMMANDS.to_vec()
        } else {
            COMMANDS.iter().copied().filter(|c| c.effect == Effect::Read).collect()
        }
    }

    fn source(&self) -> &'static str {
        "AulaControl (Apache-2.0)"
    }

    fn profiles(&self) -> u8 {
        1
    }

    fn can_save(&self) -> bool {
        false
    }

    /// The vendor's page has no save: a lighting that is set is taken as kept by the keyboard.
    fn changes_stay(&self) -> bool {
        true
    }

    fn sent(&self) -> Vec<String> {
        self.sent.clone()
    }

    fn read(&mut self, io: &mut Io) -> Result<Reading> {
        self.last.clear();
        if !self.p.edit {
            io.forbid_changes();
        }
        // For the test report, at every pass.
        let _ = io.report_descriptor();
        // One request, two answers: the model and the build date, in either order.
        let mut first = [0u8; REPORT];
        match io.numbered_output_exchange(&request(DEVICE_INFO, 0), &mut first, TIMEOUT, answers(DEVICE_INFO)) {
            Ok(()) => {}
            // The page and its test report show it, and it is read again every few seconds.
            Err(Error::Timeout) => {
                return Ok(Reading {
                    details: vec![(
                        "Status".into(),
                        "no answer yet: if the keyboard is plugged in, please send a test report".into(),
                    )],
                    ..Default::default()
                });
            }
            Err(e) => return Err(e),
        }
        let mut second = [0u8; REPORT];
        let second = io.read_matching(&mut second, TIMEOUT, answers(DEVICE_INFO)).ok().map(|_| second);
        let mut details = Vec::new();
        let mut firmware_version = None;
        for a in std::iter::once(first).chain(second) {
            let Some(text) = info_text(&a) else { continue };
            let label = info_label(&a);
            if label == "Model" {
                firmware_version = firmware(&text);
            }
            details.push((label, text));
        }
        let mut problems = Vec::new();
        let mut zones: Vec<(&'static Zone, Lighting)> = Vec::new();
        for zone in &ZONES {
            let mut a = [0u8; REPORT];
            match io.numbered_output_exchange(&request(zone.command, READ), &mut a, TIMEOUT, answers(zone.command)) {
                Ok(()) => match Lighting::parse(&a) {
                    Some(light) if light.in_range() => {
                        details.push((zone.name.into(), light.text()));
                        zones.push((zone, light));
                    }
                    Some(light) => {
                        details.push((zone.name.into(), light.text()));
                        problems.push(format!(
                            "{}: speed {} and brightness {} (0 to {LEVELS} expected)",
                            zone.name, light.speed, light.brightness
                        ));
                    }
                    None => problems.push(format!("{}: length {}", zone.name, a[5])),
                },
                // A keyboard without side lights may not answer.
                Err(Error::Timeout) if zone.command == SIDE_LIGHT => {}
                Err(e) => return Err(e),
            }
        }
        let mut settings = Settings::default();
        let mut limits = Limits::default();
        for (zone, light) in &zones {
            settings.leds.extend(leds_of(light));
            settings.options.insert(zone.speed.into(), u16::from(light.speed));
            settings.options.insert(zone.direction.into(), u16::from(light.direction));
            settings.options.insert(zone.full.into(), u16::from(light.full_colour));
            limits.leds.push(LedLimits {
                name: zone.name.into(),
                modes: MODES.to_vec(),
                brightness_step: Some(STEP),
                color: true,
            });
            limits.leds.push(LedLimits {
                name: zone.second_name.into(),
                modes: Vec::new(),
                brightness_step: None,
                color: true,
            });
            limits.options.extend(choices(zone, light));
        }
        // Only a keyboard whose key lighting read as documented is changed.
        let editable = self.p.edit && problems.is_empty() && zones.first().is_some_and(|(z, _)| z.command == KEY_LIGHT);
        if editable {
            self.last = zones;
        } else {
            limits = Limits::default();
        }
        Ok(Reading {
            firmware: firmware_version,
            details,
            settings,
            limits,
            problem: (!problems.is_empty()).then(|| format!("unexpected answer: {}", problems.join(", "))),
            ..Default::default()
        })
    }

    fn apply(&mut self, io: &mut Io, from: &Settings, to: &Settings) -> Result<()> {
        if !self.p.edit {
            return Err(Error::Invalid("this keyboard is only read for now".into()));
        }
        if self.last.is_empty() {
            return Err(Error::Invalid("the keyboard was not read as documented".into()));
        }
        let mut writes = Vec::new();
        for (i, (zone, then)) in self.last.clone().into_iter().enumerate() {
            if lighting_of(zone, i, from, &then)? != then {
                return Err(Error::Invalid("the keyboard's settings changed since they were read".into()));
            }
            let now = lighting_of(zone, i, to, &then)?;
            if now != then {
                writes.push((zone, now));
            }
        }
        for (zone, light) in writes {
            self.send(io, zone, &light)?;
        }
        Ok(())
    }

    fn save(&mut self, _io: &mut Io) -> Result<()> {
        Err(Error::Invalid("every change is stored as it is made".into()))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::super::fake::FakeHid;
    use super::super::find;
    use super::super::task::start_for_test;
    use super::*;

    /// An answer as the W60 sends it: report number, command, 0, 0, index, length, the values.
    fn answer(command: u8, index: u8, length: u8, payload: &[u8]) -> Vec<u8> {
        let mut a = vec![0u8; REPORT];
        a[..5].copy_from_slice(&[REPORT_ID, command, 0x00, 0x00, index]);
        a[5] = length;
        a[6..6 + payload.len()].copy_from_slice(payload);
        a
    }

    /// A simulated keyboard: what its two zones hold, whether it answers a write, and every write it got.
    struct Board {
        model: &'static [u8],
        key: [u8; VALUES],
        side: Option<[u8; VALUES]>,
        /// Answers a write, as AulaControl's captures show it may or may not.
        acks: bool,
        /// Keeps its old lighting whatever it is sent.
        ignores: bool,
        writes: Vec<Vec<u8>>,
    }

    type Shared = Arc<Mutex<Board>>;

    const W60_KEY: [u8; VALUES] = [0x10, 0x04, 0x04, 0xff, 0xff, 0xff, 0x00, 0xff, 0xff, 0x00, 0x00, 0x00];
    const W60_SIDE: [u8; VALUES] = [0x05, 0x04, 0x03, 0xff, 0x00, 0x00, 0x00, 0xff, 0x00, 0x00, 0x01, 0x01];

    /// The W60 of issue #35 (firmware V3.22.19).
    fn w60_board() -> Shared {
        Arc::new(Mutex::new(Board {
            model: b"W669,34,KB,ML,AP61HEARGB,V3.22.19",
            key: W60_KEY,
            side: Some(W60_SIDE),
            acks: true,
            ignores: false,
            writes: Vec::new(),
        }))
    }

    /// The keyboard behind `state`: it answers as the W60's report shows, with key travel reports in between as the
    /// keyboard may send them, and keeps what a write sets. The model's length byte says 0x32 although the text is shorter.
    fn keyboard(state: &Shared) -> FakeHid {
        let state = state.clone();
        let hid = FakeHid::new(move |req| {
            let travel = answer(0x21, 0x00, 0x05, &[0x01, 0x03, 0x02, 0x66, 0x00]);
            let mut board = state.lock().unwrap();
            match (req[1], req[2]) {
                (DEVICE_INFO, _) => vec![
                    travel.clone(),
                    answer(DEVICE_INFO, 0, 0x32, board.model),
                    travel,
                    answer(DEVICE_INFO, 1, 0x32, b"Aug  6 2026,13:31:21"),
                ],
                (KEY_LIGHT, READ) => vec![travel, answer(KEY_LIGHT, 0, 0x0c, &board.key)],
                (SIDE_LIGHT, READ) => board.side.map(|side| answer(SIDE_LIGHT, 0, 0x0c, &side)).into_iter().collect(),
                (command @ (KEY_LIGHT | SIDE_LIGHT), WRITE) => {
                    board.writes.push(req.to_vec());
                    let values: [u8; VALUES] = req[6..6 + VALUES].try_into().unwrap();
                    if !board.ignores {
                        if command == KEY_LIGHT {
                            board.key = values;
                        } else {
                            board.side = Some(values);
                        }
                    }
                    if board.acks { vec![answer(command, 0, 0x0e, &values)] } else { Vec::new() }
                }
                _ => Vec::new(),
            }
        });
        hid.0.lock().unwrap().numbered_output = true;
        hid
    }

    fn temp(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("perihub-test-wraith-{name}-{}", std::process::id()))
    }

    fn w60_task(state: &Shared, name: &str) -> super::super::task::PeripheralTask {
        let model = find(0x2E3C, 0xC368).unwrap();
        start_for_test(Box::new(keyboard(state)), model, 0xC368, true, temp(name)).unwrap()
    }

    #[test]
    fn a_keyboard_that_does_not_answer_gets_its_page_and_test_report() {
        let hid = FakeHid::new(|_| Vec::new());
        hid.0.lock().unwrap().numbered_output = true;
        hid.0.lock().unwrap().descriptor = Some(vec![0x06, 0x1B, 0xFF, 0x09, 0x91, 0xA1, 0x01, 0x85, 0x01, 0xC0]);
        let model = find(0x2E3C, 0xC368).unwrap();
        let mut task = start_for_test(Box::new(hid), model, 0xC368, true, temp("off")).unwrap();
        assert!(task.info.details[0].1.starts_with("no answer yet"));
        let raw = task.info().unwrap().raw;
        assert!(raw.iter().any(|l| l.starts_with("report descriptor")), "kept after a refresh: {raw:?}");
    }

    #[test]
    fn a_w60_reads_its_model_and_lighting() {
        let state = w60_board();
        let hid = keyboard(&state);
        let model = find(0x2E3C, 0xC368).unwrap();
        let task = start_for_test(Box::new(hid.clone()), model, 0xC368, true, temp("read")).unwrap();
        let d = &task.info.details;
        assert!(d.contains(&("Model".into(), "W669,34,KB,ML,AP61HEARGB,V3.22.19".into())), "{d:?}");
        assert!(d.contains(&("Firmware date".into(), "Aug  6 2026,13:31:21".into())), "{d:?}");
        assert!(
            d.contains(&(
                "Key lighting".into(),
                "mode 16, speed 4/4, brightness 4/4, colour #ffffff, second colour #00ffff, direction 0, full colour off, last byte 0"
                    .into()
            )),
            "{d:?}"
        );
        assert!(
            d.contains(&(
                "Side lighting".into(),
                "mode 5, speed 4/4, brightness 3/4, colour #ff0000, second colour #00ff00, direction 0, full colour on (rainbow), last byte 1"
                    .into()
            )),
            "{d:?}"
        );
        assert_eq!(task.info.firmware.as_deref(), Some("V3.22.19"));
        assert_eq!(task.info.problem, None);
        // Four LEDs: each zone and its second colour; the options are the speed, direction and full colour of each.
        let s = &task.info.settings;
        assert_eq!(s.leds.len(), 4);
        assert_eq!((s.leds[0].mode, s.leds[0].brightness), (16, Some(100)));
        assert_eq!((s.leds[2].mode, s.leds[2].brightness), (5, Some(75)));
        assert_eq!(s.leds[3].color, Rgb { r: 0, g: 255, b: 0 });
        assert_eq!(s.options.get("side_full_colour"), Some(&1));
        assert!(task.info.editable);
        assert!(task.info.changes_stay);
        assert!(state.lock().unwrap().writes.is_empty(), "a reading sends no write");
        for req in hid.sent() {
            assert_eq!(req.len(), REPORT);
            assert!(COMMANDS.iter().any(|c| req.starts_with(c.prefix)), "{req:02x?}");
        }
        let _ = std::fs::remove_dir_all(task.backups());
    }

    #[test]
    fn the_key_lighting_is_written_as_in_the_vendors_capture_and_read_back() {
        let state = w60_board();
        let mut task = w60_task(&state, "key");
        let mut wanted = task.info.settings.clone();
        // Static, speed 4, brightness 3 of 4, red, no second colour: the frame of AulaControl's "static red" capture.
        wanted.leds[0] = Led { mode: 0, brightness: Some(75), color: Rgb { r: 255, g: 0, b: 0 } };
        wanted.leds[1].color = Rgb::BLACK;
        wanted.options.insert("key_full_colour".into(), 0);
        let info = task.change(&wanted, false, None).unwrap();
        assert_eq!(info.settings, wanted);
        let writes = state.lock().unwrap().writes.clone();
        assert_eq!(writes.len(), 1, "only the zone that differs");
        let mut expected = vec![0u8; REPORT];
        expected[..14]
            .copy_from_slice(&[0x01, 0x07, 0x00, 0x00, 0x00, 0x0e, 0x00, 0x04, 0x03, 0xff, 0x00, 0x00, 0x00, 0x00]);
        assert_eq!(writes[0], expected);
        assert!(
            info.sent.iter().any(|l| l.starts_with("key lighting: 01 07 00 00 00 0e 00 04 03 ff 00 00")),
            "{:?}",
            info.sent
        );
        // The side lighting was not touched.
        assert_eq!(state.lock().unwrap().side, Some(W60_SIDE));
        let _ = std::fs::remove_dir_all(task.backups());
    }

    #[test]
    fn the_side_lighting_keeps_the_last_value_it_had_and_everything_else_can_be_changed() {
        let state = w60_board();
        let mut task = w60_task(&state, "side");
        let mut wanted = task.info.settings.clone();
        wanted.leds[2] = Led { mode: 2, brightness: Some(25), color: Rgb { r: 1, g: 2, b: 3 } };
        wanted.leds[3].color = Rgb { r: 4, g: 5, b: 6 };
        wanted.options.insert("side_speed".into(), 1);
        wanted.options.insert("side_direction".into(), 1);
        wanted.options.insert("side_full_colour".into(), 0);
        task.change(&wanted, false, None).unwrap();
        let board = state.lock().unwrap();
        assert_eq!(board.writes.len(), 1);
        assert_eq!(board.writes[0][1], SIDE_LIGHT);
        assert_eq!(board.writes[0][5], 0x0e);
        // Mode, speed, brightness, colour, second colour, direction, full colour, and the last value as it was read (1).
        assert_eq!(board.writes[0][6..18], [2, 1, 1, 1, 2, 3, 4, 5, 6, 1, 0, 1]);
        assert!(board.writes[0][18..].iter().all(|&b| b == 0));
        let _ = std::fs::remove_dir_all(task.backups());
    }

    #[test]
    fn a_keyboard_that_does_not_answer_a_write_is_still_changed_when_it_reads_back() {
        let state = w60_board();
        state.lock().unwrap().acks = false;
        let mut task = w60_task(&state, "noack");
        let mut wanted = task.info.settings.clone();
        wanted.leds[0].mode = 2;
        let info = task.change(&wanted, false, None).unwrap();
        assert_eq!(info.settings.leds[0].mode, 2);
        assert!(info.sent.iter().any(|l| l.contains("no answer")), "{:?}", info.sent);
        let _ = std::fs::remove_dir_all(task.backups());
    }

    #[test]
    fn a_change_that_is_not_kept_is_put_back() {
        let state = w60_board();
        let mut task = w60_task(&state, "undo");
        let mut wanted = task.info.settings.clone();
        wanted.leds[0] = Led { mode: 1, brightness: Some(50), color: Rgb { r: 0, g: 0, b: 255 } };
        wanted.options.insert("key_speed".into(), 0);
        task.change(&wanted, false, None).unwrap();
        assert_eq!(state.lock().unwrap().key[..3], [1, 0, 2]);
        task.expire_undo();
        crate::worker::DeviceTask::tick(&mut task).unwrap();
        assert_eq!(state.lock().unwrap().key, W60_KEY);
        assert_eq!(state.lock().unwrap().writes.len(), 2, "the change and its undo");
        let _ = std::fs::remove_dir_all(task.backups());
    }

    #[test]
    fn a_keyboard_that_keeps_its_old_lighting_is_reported_and_nothing_is_stored() {
        let state = w60_board();
        state.lock().unwrap().ignores = true;
        let mut task = w60_task(&state, "ignores");
        let mut wanted = task.info.settings.clone();
        wanted.leds[0].mode = 2;
        let error = task.change(&wanted, false, None).unwrap_err().to_string();
        assert!(error.contains("reads back"), "{error}");
        assert_eq!(state.lock().unwrap().key, W60_KEY);
        let _ = std::fs::remove_dir_all(task.backups());
    }

    #[test]
    fn nothing_changed_sends_nothing_and_what_the_keyboard_does_not_offer_is_refused() {
        let state = w60_board();
        let mut task = w60_task(&state, "refuse");
        let same = task.info.settings.clone();
        task.change(&same, false, None).unwrap();
        let refuse = |change: &dyn Fn(&mut Settings), what: &str, task: &mut super::super::task::PeripheralTask| {
            let mut wanted = same.clone();
            change(&mut wanted);
            assert!(task.change(&wanted, false, None).is_err(), "{what}");
        };
        // Custom (10) writes per-key colours, which PeriHub does not send; 100 is the microphone effect; 5 is not listed.
        refuse(&|s| s.leds[0].mode = 10, "custom mode", &mut task);
        refuse(&|s| s.leds[0].mode = 100, "microphone mode", &mut task);
        refuse(&|s| s.leds[0].mode = 5, "an unlisted mode", &mut task);
        refuse(&|s| s.leds[1].mode = 2, "a mode of the second colour", &mut task);
        refuse(&|s| s.leds[0].brightness = Some(30), "a brightness between steps", &mut task);
        refuse(&|s| _ = s.options.insert("key_speed".into(), 5), "a speed of 5", &mut task);
        refuse(&|s| _ = s.options.insert("key_direction".into(), 7), "a direction nobody documents", &mut task);
        refuse(&|s| _ = s.options.insert("key_full_colour".into(), 2), "full colour 2", &mut task);
        refuse(&|s| _ = s.options.insert("unknown".into(), 1), "an unknown setting", &mut task);
        // The side lighting's own mode (5) is kept while something else changes.
        let mut wanted = same.clone();
        wanted.leds[2].color = Rgb { r: 9, g: 9, b: 9 };
        task.change(&wanted, false, None).unwrap();
        assert_eq!(state.lock().unwrap().side.unwrap()[0], 5);
        assert_eq!(state.lock().unwrap().writes.len(), 1);
        let _ = std::fs::remove_dir_all(task.backups());
    }

    #[test]
    fn a_keyboard_without_side_lights_has_the_key_lighting_only() {
        let state = w60_board();
        state.lock().unwrap().side = None;
        let mut task = w60_task(&state, "noside");
        assert_eq!(task.info.settings.leds.len(), 2);
        assert!(task.info.editable);
        let mut wanted = task.info.settings.clone();
        wanted.leds[0].mode = 3;
        task.change(&wanted, false, None).unwrap();
        assert_eq!(state.lock().unwrap().key[0], 3);
        let _ = std::fs::remove_dir_all(task.backups());
    }

    #[test]
    fn figures_that_are_not_as_documented_leave_the_keyboard_read_only() {
        let state = w60_board();
        state.lock().unwrap().key[1] = 9;
        let task = w60_task(&state, "range");
        assert!(task.info.problem.as_deref().unwrap_or("").contains("Key lighting: speed 9"));
        assert!(!task.info.editable);
        assert!(task.info.limits.leds.is_empty());
        assert!(state.lock().unwrap().writes.is_empty());
        let _ = std::fs::remove_dir_all(task.backups());
    }

    #[test]
    fn a_model_that_is_only_read_has_no_write_command_and_no_limits() {
        assert!(Wraith::new(Params::READ).commands().iter().all(|c| c.effect == Effect::Read));
        assert!(Wraith::new(Params::EDIT).commands().iter().any(|c| c.effect == Effect::Change));
        let state = w60_board();
        let hid = keyboard(&state);
        let mut io = Io::new(Box::new(hid), Wraith::new(Params::READ).commands(), true);
        let mut driver = Wraith::new(Params::READ);
        let reading = driver.read(&mut io).unwrap();
        assert_eq!(reading.settings.leds.len(), 4, "the lighting is still shown");
        assert!(reading.limits.leds.is_empty() && reading.limits.options.is_empty());
        assert!(!io.changes_allowed());
        assert!(driver.apply(&mut io, &reading.settings, &reading.settings).is_err());
        assert!(state.lock().unwrap().writes.is_empty());
    }

    #[test]
    fn a_read_only_connection_never_writes() {
        let state = w60_board();
        let model = find(0x2E3C, 0xC368).unwrap();
        let mut task = start_for_test(Box::new(keyboard(&state)), model, 0xC368, false, temp("ro")).unwrap();
        assert!(!task.info.editable);
        let mut wanted = task.info.settings.clone();
        wanted.leds[0].mode = 2;
        assert!(task.change(&wanted, false, None).is_err());
        assert!(state.lock().unwrap().writes.is_empty());
        let _ = std::fs::remove_dir_all(task.backups());
    }

    #[test]
    fn the_index_says_which_answer_is_which_and_the_firmware_is_the_last_field() {
        // The date first, then the model: by the index, not by the text.
        let hid = FakeHid::new(|req| match req[1] {
            DEVICE_INFO => vec![
                answer(DEVICE_INFO, 1, 0x32, b"Aug  6 2026,13:31:21"),
                answer(DEVICE_INFO, 0, 0x32, b"W669,34,KB,V3.22.19"),
            ],
            KEY_LIGHT => vec![answer(KEY_LIGHT, 0, 0x0c, &[0; 12])],
            _ => Vec::new(),
        });
        hid.0.lock().unwrap().numbered_output = true;
        let model = find(0x2E3C, 0xC368).unwrap();
        let task = start_for_test(Box::new(hid), model, 0xC368, true, temp("order")).unwrap();
        assert_eq!(task.info.details[0], ("Firmware date".into(), "Aug  6 2026,13:31:21".into()));
        assert_eq!(task.info.details[1], ("Model".into(), "W669,34,KB,V3.22.19".into()));
        assert_eq!(task.info.firmware.as_deref(), Some("V3.22.19"));
        assert_eq!(firmware("W669,34,KB,ML"), None);
        assert_eq!(firmware("no commas"), None);
    }

    #[test]
    fn a_short_lighting_answer_is_a_problem() {
        let hid = FakeHid::new(|req| match req[1] {
            DEVICE_INFO => vec![answer(DEVICE_INFO, 0, 0x32, b"W669,34,KB,V3.22.19")],
            KEY_LIGHT => vec![answer(KEY_LIGHT, 0, 0x04, &[0x10, 0x04, 0x04, 0xff])],
            _ => Vec::new(),
        });
        hid.0.lock().unwrap().numbered_output = true;
        let model = find(0x2E3C, 0xC368).unwrap();
        let task = start_for_test(Box::new(hid), model, 0xC368, true, temp("short")).unwrap();
        assert!(task.info.problem.as_deref().unwrap_or("").contains("Key lighting: length 4"));
        assert!(!task.info.editable);
    }

    #[test]
    fn a_w669_of_issue_254_reads_and_is_changed_and_closed_on_linux() {
        let model = find(0x2E3C, 0xC365).unwrap();
        assert_eq!(model.brand, "Artery");
        assert_eq!(model.interface, Some(2));
        assert_eq!(model.usage_page, Some(0xFF1B));
        assert!(!super::super::opened_on_linux(model));

        // The YC75 keyboard of the report: firmware V3.22.02, key lighting Static, side lighting Wave.
        let state = Arc::new(Mutex::new(Board {
            model: b"W669,33,KB,YC,YC75WproHEARGB,V3.22.02",
            key: [0x00, 0x03, 0x02, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0, 0, 0],
            side: Some([0x02, 0x03, 0x02, 0xff, 0, 0, 0, 0, 0, 0, 0, 0]),
            acks: true,
            ignores: false,
            writes: Vec::new(),
        }));
        let mut task = start_for_test(Box::new(keyboard(&state)), model, 0xC365, true, temp("w669")).unwrap();
        assert_eq!(task.info.firmware.as_deref(), Some("V3.22.02"));
        assert!(task.info.details.contains(&("Model".into(), "W669,33,KB,YC,YC75WproHEARGB,V3.22.02".into())));
        assert_eq!(task.info.settings.leds[0].brightness, Some(50));
        assert!(task.info.editable);
        let mut wanted = task.info.settings.clone();
        wanted.leds[2].mode = 3;
        task.change(&wanted, false, None).unwrap();
        assert_eq!(state.lock().unwrap().side.unwrap()[0], 3);
        let _ = std::fs::remove_dir_all(task.backups());
    }
}
