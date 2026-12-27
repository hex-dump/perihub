//! Wireless mice behind the SinoWealth receiver `258a:002f`, an id several brands share. The protocol is in
//! `docs/protocols/sinowealth-receiver.md`, from the facts of OpenMouse's recordings of a Redragon M690 PRO and a
//! Cosmic Byte Kilonova 3335IC (AGPL-3.0, facts only, no code copied). The Windows report in issue #568 covers
//! the identifier, link and battery reads with another mouse, but not its settings.
//!
//! It only reads. The mouse's own identifier says which mouse is behind the receiver: the settings are decoded only
//! for the two mice whose recordings PeriHub knows; any other mouse gets its identifier, its link and its battery.
//!
//! The vendor collections are on interface 1, which also holds a keyboard collection: on Linux one node carries them
//! all, so the receiver is not opened there (see [`super::opened_on_linux`]). On Windows the commands (report 5) and the
//! settings block (report 8) are collections of their own, found as for the Glorious mice.

use std::time::Duration;

use super::task::Driver;
use super::{Command, Effect, Io, Kind, Model, Protocol, Reading, Settings};
use crate::error::{Error, Result};

const COMMAND_REPORT: u8 = 5;
const BLOCK_REPORT: u8 = 8;
/// The feature reports that hold the settings block, for finding their collection on Windows.
pub const BLOCK_REPORTS: &[u8] = &[BLOCK_REPORT];
/// A command and a short answer, report number included. The mouse refuses a reading of another length.
const SHORT: usize = 8;
/// Report 8 as the descriptor declares it, report number included.
const BLOCK_MAX: usize = 520;
/// The part of it the settings take. The rest is zeros, when it arrives at all.
const BLOCK: usize = 154;

const IDENTIFY: u8 = 0x01;
const LINK: u8 = 0x80;
const BATTERY: u8 = 0x90;
const SETTINGS: u8 = 0x21;

const fn request(command: u8) -> [u8; SHORT] {
    [COMMAND_REPORT, command, 0, 0, 0, 0, 0, 0]
}

const READ_IDENTIFIER: [u8; SHORT] = request(IDENTIFY);
const READ_LINK: [u8; SHORT] = request(LINK);
const READ_BATTERY: [u8; SHORT] = request(BATTERY);
const READ_SETTINGS: [u8; SHORT] = request(SETTINGS);

/// Everything PeriHub may send to this receiver: the four reads of the recordings, whole. The buttons, the macros, the
/// blocks of the cable and every write are left out.
pub const COMMANDS: &[Command] = &[
    Command { prefix: &READ_IDENTIFIER, at: 0, effect: Effect::Read, name: "read identifier" },
    Command { prefix: &READ_LINK, at: 0, effect: Effect::Read, name: "read link" },
    Command { prefix: &READ_BATTERY, at: 0, effect: Effect::Read, name: "read battery" },
    Command { prefix: &READ_SETTINGS, at: 0, effect: Effect::Read, name: "ask for the settings" },
];

/// Before an answer is read, and before it is read again when it is not there yet: a margin of PeriHub's own.
const WAIT: Duration = Duration::from_millis(100);
const TRIES: usize = 3;

/// The link byte of the battery answer through the receiver.
const WIRELESS: u8 = 0x11;

/// Offsets in the settings block, report number included.
const MOUSE: usize = 0x09;
const RATE: usize = 0x0A;
/// The level in use (from 1) in the high 4 bits, how many there are in the low ones.
const LEVELS: usize = 0x0B;
/// Zero in every recording.
const LEVELS_OFF: usize = 0x0C;
/// Two bytes a level: a number, then zero.
const DPIS: usize = 0x0D;
/// Three bytes a level: red, green, blue.
const COLORS: usize = 0x2D;
const EFFECT: usize = 0x45;
const END: usize = 0x98;

pub const MODELS: &[Model] = &[Model {
    vendor_id: 0x258A,
    product_ids: &[0x002F],
    brand: "SinoWealth",
    name: "wireless mouse 258a 002f",
    kind: Kind::Mouse,
    interface: Some(1),
    usage_page: Some(0xFF00),
    protocol: Protocol::SinowealthReceiver,
}];

/// A mouse whose settings block a recording covers.
struct Known {
    identifier: &'static str,
    /// Byte 9 of its settings block.
    byte: u8,
    name: &'static str,
    levels: u8,
    dpi: fn(u8) -> Dpi,
    /// The polling rate of each number, where someone measured it.
    polling: &'static [(u8, u16)],
    /// Where the colours and the effect are is known.
    lighting: bool,
}

/// What the number stored for a DPI level stands for.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Dpi {
    Known(u16),
    /// A number the mouse can hold, whose DPI no recording shows.
    Unnamed,
    /// Not a number of this mouse.
    Outside,
}

const KNOWN: [Known; 2] = [
    Known {
        identifier: "2945",
        byte: 0x13,
        name: "Redragon M690 PRO",
        levels: 5,
        dpi: m690_pro_dpi,
        polling: &[(1, 125), (2, 250), (3, 500), (4, 1000)],
        lighting: true,
    },
    Known {
        identifier: "2315",
        byte: 0x11,
        name: "Cosmic Byte Kilonova 3335IC",
        levels: 6,
        dpi: kilonova_dpi,
        polling: &[],
        lighting: false,
    },
];

/// The numbers whose DPI the official app showed while it was recorded. The highest number it wrote is `18`.
fn m690_pro_dpi(number: u8) -> Dpi {
    match number {
        0x01 => Dpi::Known(250),
        0x02 => Dpi::Known(500),
        0x04 => Dpi::Known(1000),
        0x08 => Dpi::Known(2000),
        0x0C => Dpi::Known(3000),
        0x18 => Dpi::Known(8000),
        0x03..0x18 => Dpi::Unnamed,
        _ => Dpi::Outside,
    }
}

fn kilonova_dpi(number: u8) -> Dpi {
    if number <= 0x9F { Dpi::Known((u16::from(number) + 1) * 100) } else { Dpi::Outside }
}

/// The effects of the M690 PRO, as its official app names them.
const EFFECTS: [(u8, &str); 3] = [(1, "Colorful Streaming"), (2, "Steady"), (3, "Breathing")];

/// Whether the collections declare the two feature reports, with the lengths of issue #332 and of the recordings.
fn has_reports(descriptors: &[Vec<u8>]) -> bool {
    let reports: Vec<_> = descriptors
        .iter()
        .filter_map(|d| crate::hid_descriptor::summarize(d))
        .flatten()
        .flat_map(|collection| collection.reports)
        .collect();
    [(COMMAND_REPORT, SHORT), (BLOCK_REPORT, BLOCK_MAX)]
        .iter()
        .all(|&(id, len)| reports.iter().any(|r| r.id == id && r.feature as usize == len))
}

/// Asks for `command` and reads its answer on `report` into `buf`: how many bytes came. An answer that repeats another
/// command is an older one: it is read again, nothing is sent twice.
fn ask(io: &mut Io, request: &[u8; SHORT], report: u8, buf: &mut [u8]) -> Result<usize> {
    io.send_numbered(request)?;
    let mut why = String::new();
    for _ in 0..TRIES {
        std::thread::sleep(WAIT);
        let read =
            if report == BLOCK_REPORT { io.read_numbered_second(report, buf) } else { io.read_numbered(report, buf) };
        match read {
            Ok(n) if n >= 2 && buf[0] == report && buf[1] == request[1] => return Ok(n),
            Ok(n) => why = format!("{n} bytes, {}", super::hex(&buf[..n.min(SHORT)])),
            Err(e) => why = e.to_string(),
        }
    }
    Err(Error::Protocol(why))
}

/// A short answer: its bytes 2 and 3 on, checked to be 8 bytes long.
fn ask_short(io: &mut Io, request: &[u8; SHORT]) -> Result<[u8; SHORT - 2]> {
    let mut answer = [0u8; SHORT];
    let n = ask(io, request, COMMAND_REPORT, &mut answer)?;
    if n != SHORT {
        return Err(Error::Protocol(format!("{n} bytes, {}", super::hex(&answer[..n.min(SHORT)]))));
    }
    Ok(answer[2..].try_into().expect("6 bytes"))
}

/// `Some` text, or `None` before the mouse has reached its receiver.
fn identifier(io: &mut Io) -> Result<Option<String>> {
    let answer = ask_short(io, &READ_IDENTIFIER)?;
    if answer == [0; SHORT - 2] {
        return Ok(None);
    }
    if answer[4..] != [0, 0] || !answer[..4].iter().all(u8::is_ascii_graphic) {
        return Err(Error::Protocol(super::hex(&answer)));
    }
    Ok(Some(String::from_utf8_lossy(&answer[..4]).into_owned()))
}

fn linked(io: &mut Io) -> Result<bool> {
    let answer = ask_short(io, &READ_LINK)?;
    match answer {
        // What the second byte means is not known.
        [on @ (0 | 1), _, 0, 0, 0, 0] => Ok(on == 1),
        _ => Err(Error::Protocol(super::hex(&answer))),
    }
}

fn battery(io: &mut Io) -> Result<u8> {
    let answer = ask_short(io, &READ_BATTERY)?;
    match answer {
        [WIRELESS, level @ 1..=100, 0, 0, 0, 0] => Ok(level),
        _ => Err(Error::Protocol(super::hex(&answer))),
    }
}

/// The settings block of `mouse`, checked to be one.
fn block(io: &mut Io, mouse: &Known) -> Result<Vec<u8>> {
    let mut block = vec![0u8; BLOCK_MAX];
    let n = ask(io, &READ_SETTINGS, BLOCK_REPORT, &mut block)?;
    if n != BLOCK && n != BLOCK_MAX {
        return Err(Error::Protocol(format!("{n} bytes")));
    }
    if block[2..8] != [0; 6] || block[END..BLOCK] != [0xA5, 0] || block[BLOCK..].iter().any(|&b| b != 0) {
        return Err(Error::Protocol(format!("{} … {}", super::hex(&block[..8]), super::hex(&block[END..BLOCK]))));
    }
    if block[MOUSE] != mouse.byte {
        return Err(Error::Protocol(format!("byte 9 is {:02x}, not {:02x}", block[MOUSE], mouse.byte)));
    }
    block.truncate(BLOCK);
    Ok(block)
}

/// Fills `reading` with what the block says; what does not look as recorded is returned and not shown.
fn decode(block: &[u8], mouse: &Known, reading: &mut Reading) -> Vec<String> {
    let mut problems = Vec::new();
    let mut detail = |label: &str, value: String| reading.details.push((label.into(), value));

    let rate = block[RATE];
    if mouse.polling.is_empty() {
        detail("Polling rate (a number)", rate.to_string());
    } else if let Some((_, hz)) = mouse.polling.iter().find(|(number, _)| *number == rate) {
        reading.settings.polling_hz = Some(*hz);
    } else {
        problems.push(format!("polling rate {rate:02x}"));
    }

    let (active, count) = (block[LEVELS] >> 4, block[LEVELS] & 0x0F);
    let stored = &block[DPIS..DPIS + 2 * usize::from(mouse.levels)];
    let dpis: Vec<Dpi> = stored.chunks(2).map(|n| if n[1] == 0 { (mouse.dpi)(n[0]) } else { Dpi::Outside }).collect();
    if count != mouse.levels || !(1..=count).contains(&active) || block[LEVELS_OFF] != 0 {
        problems.push(format!("DPI levels {}", super::hex(&block[LEVELS..=LEVELS_OFF])));
    } else if dpis.contains(&Dpi::Outside) {
        problems.push(format!("DPI {}", super::hex(stored)));
    } else if dpis.contains(&Dpi::Unnamed) {
        let numbers: Vec<String> = stored.chunks(2).map(|n| n[0].to_string()).collect();
        detail("DPI levels (numbers)", format!("{}: the DPI of one or more is not known", numbers.join(", ")));
        detail("DPI level in use", active.to_string());
    } else {
        let known = |d: &Dpi| if let Dpi::Known(dpi) = d { Some(*dpi) } else { None };
        reading.settings.dpi_levels = dpis.iter().filter_map(known).collect();
        reading.active_dpi = Some(active);
    }

    if mouse.lighting {
        let colors: Vec<String> = block[COLORS..COLORS + 3 * usize::from(mouse.levels)]
            .chunks(3)
            .map(|c| format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2]))
            .collect();
        detail("DPI level colours", colors.join(", "));
        match EFFECTS.iter().find(|(number, _)| *number == block[EFFECT]) {
            Some((_, name)) => detail("Lighting effect", (*name).into()),
            None => problems.push(format!("lighting effect {:02x}", block[EFFECT])),
        }
    }
    problems
}

#[derive(Default)]
pub struct SinowealthReceiver;

impl SinowealthReceiver {
    pub fn new() -> Self {
        Self
    }
}

impl Driver for SinowealthReceiver {
    fn commands(&self) -> Vec<Command> {
        COMMANDS.to_vec()
    }

    fn source(&self) -> &'static str {
        "OpenMouse mouse-protocol recordings (facts only)"
    }

    fn profiles(&self) -> u8 {
        1
    }

    fn can_save(&self) -> bool {
        false
    }

    fn read(&mut self, io: &mut Io) -> Result<Reading> {
        io.forbid_changes();
        // Asked of the system, at every pass, so that the test report always holds them.
        let mut descriptors: Vec<Vec<u8>> = io.report_descriptor().into_iter().collect();
        if io.has_second() {
            descriptors.extend(io.report_descriptor_second());
        }
        if !has_reports(&descriptors) {
            return Ok(Reading {
                details: vec![("Status".into(), "nothing was sent to this receiver".into())],
                problem: Some("it does not have the feature reports 5 and 8 of the receivers PeriHub knows".into()),
                ..Default::default()
            });
        }

        let mut reading = Reading::default();
        let mut detail = |label: &str, value: String| reading.details.push((label.into(), value));
        // Without an identifier as recorded, this is not the protocol PeriHub knows: nothing more is asked.
        let identifier = match identifier(io) {
            Ok(identifier) => identifier,
            Err(e @ (Error::Hid(_) | Error::Protocol(_))) => {
                reading.problem = Some(format!("unexpected answer: identifier: {e}"));
                return Ok(reading);
            }
            Err(e) => return Err(e),
        };
        let mouse = identifier.as_deref().and_then(|text| KNOWN.iter().find(|m| m.identifier == text));
        match (&identifier, mouse) {
            (None, _) => detail(
                "Status",
                "no answer yet from the mouse: turn it on near its receiver, then please send a test report".into(),
            ),
            (Some(text), Some(mouse)) => {
                detail("Mouse", mouse.name.into());
                detail("Identifier", text.clone());
            }
            (Some(text), None) => {
                detail("Identifier", text.clone());
                detail(
                    "Settings",
                    "not read: PeriHub does not know the settings of a mouse with this identifier".into(),
                );
            }
        }

        let mut problems = Vec::new();
        let on = match linked(io) {
            Ok(on) => {
                detail("Link", if on { "connected" } else { "the mouse is off or asleep" }.into());
                on
            }
            Err(e @ (Error::Hid(_) | Error::Protocol(_))) => {
                problems.push(format!("link: {e}"));
                false
            }
            Err(e) => return Err(e),
        };
        // While the mouse is away the receiver answers with the last level it knew.
        if on {
            match battery(io) {
                Ok(level) => reading.battery = Some((level, false)),
                Err(e @ (Error::Hid(_) | Error::Protocol(_))) => problems.push(format!("battery: {e}")),
                Err(e) => return Err(e),
            }
        }
        if let Some(mouse) = mouse {
            match block(io, mouse) {
                Ok(block) => problems.extend(decode(&block, mouse, &mut reading)),
                Err(e @ (Error::Hid(_) | Error::Protocol(_))) => problems.push(format!("settings: {e}")),
                Err(e) => return Err(e),
            }
        }
        reading.problem = (!problems.is_empty()).then(|| format!("unexpected answer: {}", problems.join(", ")));
        Ok(reading)
    }

    fn apply(&mut self, _io: &mut Io, _from: &Settings, _to: &Settings) -> Result<()> {
        Err(Error::Invalid("this mouse is only read for now".into()))
    }

    fn save(&mut self, _io: &mut Io) -> Result<()> {
        Err(Error::Invalid("this mouse is only read for now".into()))
    }
}

#[cfg(test)]
mod tests;
