//! The MCHOSE receiver `3837:100b`, which calls itself "MCHOSE A7 V2 Ultra+" (issue #175). The protocol is in
//! `docs/protocols/mchose-mice.md`, from OpenMouse's recordings of another MCHOSE mouse, the L7 Pro+ (AGPL-3.0, facts
//! only). No code was copied. Nobody has tried it with PeriHub yet.
//!
//! No recording of this receiver exists, so PeriHub first asks it for its own USB id: an answer that names it shows that
//! it speaks the recorded protocol, and without one nothing else is sent. Then it reads which mouse is behind it and the
//! firmware versions. The settings are read for the test report and not shown: the recording covers another mouse.
//!
//! What looks like the firmware updater (usage page ff0b) is on the same USB interface. The table names no interface, so that this
//! collection is found by its usage page alone, and the receiver is not opened on Linux, where one node holds both (see
//! [`super::opened_on_linux`]).

use std::time::{Duration, Instant};

use super::task::Driver;
use super::{Command, Effect, Io, Kind, Model, Protocol, Reading, Settings, hex};
use crate::error::{Error, Result};

const VENDOR: u16 = 0x3837;
const PRODUCT: u16 = 0x100B;

/// Lengths of the two feature reports, report number included.
const SHORT: usize = 21;
const LONG: usize = 65;

const GET_RECEIVER: u8 = 0x03;
const GET_FIRMWARE: u8 = 0x04;
const GET_MOUSE: u8 = 0x06;
const GET_SETTINGS: u8 = 0x67;
/// The parameter that asks for the receiver's firmware instead of the mouse's.
const OF_RECEIVER: u8 = 0xAA;

/// A whole request as it is sent: every byte after the report number is inverted.
const fn request<const N: usize>(report: u8, command: u8, parameter: u8) -> [u8; N] {
    let mut r = [0xFF; N];
    r[0] = report;
    r[1] = !command;
    r[2] = !parameter;
    r
}

const READ_RECEIVER: [u8; SHORT] = request(0x11, GET_RECEIVER, 0);
const READ_MOUSE: [u8; SHORT] = request(0x11, GET_MOUSE, 0);
const READ_MOUSE_FIRMWARE: [u8; SHORT] = request(0x11, GET_FIRMWARE, 0);
const READ_RECEIVER_FIRMWARE: [u8; SHORT] = request(0x11, GET_FIRMWARE, OF_RECEIVER);
const READ_SETTINGS: [u8; LONG] = request(0x12, GET_SETTINGS, 0);

/// Everything PeriHub may send: five reads, each listed whole, so that no other parameter can go out.
pub const COMMANDS: &[Command] = &[
    Command { prefix: &READ_RECEIVER, at: 0, effect: Effect::Read, name: "read the receiver's id" },
    Command { prefix: &READ_MOUSE, at: 0, effect: Effect::Read, name: "read the mouse's id" },
    Command { prefix: &READ_MOUSE_FIRMWARE, at: 0, effect: Effect::Read, name: "read the mouse's firmware" },
    Command { prefix: &READ_RECEIVER_FIRMWARE, at: 0, effect: Effect::Read, name: "read the receiver's firmware" },
    Command { prefix: &READ_SETTINGS, at: 0, effect: Effect::Read, name: "read settings" },
];

/// Input report 13, `e5` inverted: the answer to the command that follows is ready.
const READY: [u8; 2] = [0x13, !0xE5];
/// The longest wait for it in the recording was 125 ms.
const READY_TIMEOUT: Duration = Duration::from_millis(300);
/// The vendor's page also asks again when nothing comes.
const ATTEMPTS: usize = 2;

pub const MODELS: &[Model] = &[Model {
    vendor_id: VENDOR,
    product_ids: &[PRODUCT],
    brand: "MCHOSE",
    name: "mouse (receiver 100b)",
    kind: Kind::Mouse,
    // Interface 2 also holds the firmware updater: never chosen by its number.
    interface: None,
    usage_page: Some(0xFF01),
    protocol: Protocol::Mchose,
}];

fn unexpected(what: &str, answer: &[u8]) -> Error {
    Error::Protocol(format!("{what}: {}", hex(&answer[..answer.len().min(SHORT)])))
}

/// Nothing but zeros after the command: the receiver answers, the mouse behind it did not.
fn empty(answer: &[u8]) -> bool {
    answer[2..].iter().all(|&b| b == 0)
}

fn id_at(answer: &[u8], at: usize) -> (u16, u16) {
    let word = |i: usize| u16::from_le_bytes([answer[i], answer[i + 1]]);
    (word(at), word(at + 2))
}

/// A version: its length, then digits and dots, then zeros.
fn version(answer: &[u8; SHORT]) -> Result<Option<String>> {
    if empty(answer) {
        return Ok(None);
    }
    let text = answer.get(3..3 + answer[2] as usize).filter(|t| t.iter().all(|b| b.is_ascii_digit() || *b == b'.'));
    match text {
        Some(t) if !t.is_empty() && answer[3 + t.len()..].iter().all(|&b| b == 0) => {
            Ok(Some(String::from_utf8_lossy(t).into_owned()))
        }
        _ => Err(unexpected("firmware", answer)),
    }
}

/// Waits for the input report that says the answer to `command` (as sent) is ready.
fn ready(io: &mut Io, command: u8) -> Result<bool> {
    let end = Instant::now() + READY_TIMEOUT;
    loop {
        let mut head = [0u8; 3];
        match io.read_at_least(&mut head, end.saturating_duration_since(Instant::now())) {
            Ok(()) if head == [READY[0], READY[1], command] => return Ok(true),
            // A report the mouse sends by itself, or the answer to another program.
            Ok(()) => {}
            Err(Error::Timeout) => return Ok(false),
            Err(e) => return Err(e),
        }
    }
}

/// Asks for one read. The answer is returned with its bytes turned back, the report number in front.
fn ask<const N: usize>(io: &mut Io, request: &[u8; N]) -> Result<[u8; N]> {
    let mut why = Error::Timeout;
    for _ in 0..ATTEMPTS {
        io.drain();
        io.send_numbered(request)?;
        if !ready(io, request[1])? {
            continue;
        }
        let mut answer = [0u8; N];
        let n = io.read_numbered(request[0], &mut answer)?;
        if n == N && answer[..2] == request[..2] {
            answer[1..].iter_mut().for_each(|b| *b = !*b);
            return Ok(answer);
        }
        why = unexpected(&format!("{n} bytes for command {:02x}", !request[1]), &answer);
    }
    Err(why)
}

/// [`ask`], where no answer is not an error.
fn ask_if_answered<const N: usize>(io: &mut Io, request: &[u8; N]) -> Result<Option<[u8; N]>> {
    match ask(io, request) {
        Ok(answer) => Ok(Some(answer)),
        Err(Error::Timeout) => Ok(None),
        Err(e) => Err(e),
    }
}

#[derive(Default)]
pub struct Mchose {
    /// The receiver answered before: from then on a failing call means that it is gone.
    read_once: bool,
}

impl Mchose {
    fn read_all(&self, io: &mut Io) -> Result<Reading> {
        let receiver = ask(io, &READ_RECEIVER)?;
        if id_at(&receiver, 3) != (VENDOR, PRODUCT) || receiver[8..].iter().any(|&b| b != 0) {
            return Err(unexpected("the receiver's id", &receiver));
        }
        let Some(mouse) = ask_if_answered(io, &READ_MOUSE)?.filter(|a| !empty(a)) else {
            return Ok(no_answer());
        };
        let (vendor, product) = id_at(&mouse, 2);
        if vendor != VENDOR || product == 0 {
            return Err(unexpected("the mouse's id", &mouse));
        }
        let mut details = vec![("Mouse id".into(), format!("{vendor:04x}:{product:04x}"))];
        let firmware = ask_if_answered(io, &READ_MOUSE_FIRMWARE)?.map(|a| version(&a)).transpose()?.flatten();
        let receiver_firmware =
            ask_if_answered(io, &READ_RECEIVER_FIRMWARE)?.map(|a| version(&a)).transpose()?.flatten();
        if let Some(text) = receiver_firmware {
            details.push(("Receiver firmware".into(), text));
        }
        let settings = match ask_if_answered(io, &READ_SETTINGS)? {
            Some(_) => "read for the test report, not shown: their layout on this mouse is not known yet",
            None => "no answer",
        };
        details.push(("Settings".into(), settings.into()));
        Ok(Reading { firmware, details, ..Default::default() })
    }
}

/// The page and its test report are there anyway, and fill in once the mouse answers.
fn no_answer() -> Reading {
    Reading {
        details: vec![(
            "Status".into(),
            "no answer yet: if the mouse is on and near its receiver, please send a test report".into(),
        )],
        ..Default::default()
    }
}

impl Driver for Mchose {
    fn commands(&self) -> Vec<Command> {
        COMMANDS.to_vec()
    }

    fn source(&self) -> &'static str {
        "OpenMouse's recordings of an MCHOSE L7 Pro+ (facts only)"
    }

    fn profiles(&self) -> u8 {
        1
    }

    fn can_save(&self) -> bool {
        false
    }

    fn read(&mut self, io: &mut Io) -> Result<Reading> {
        // Only read for now: the page shows it read-only.
        io.forbid_changes();
        match self.read_all(io) {
            Ok(reading) => {
                self.read_once = true;
                Ok(reading)
            }
            Err(Error::Timeout) => Ok(no_answer()),
            Err(Error::Protocol(why)) => {
                Ok(Reading { problem: Some(format!("unexpected answer: {why}")), ..Default::default() })
            }
            Err(e @ Error::Hid(_)) if !self.read_once => {
                Ok(Reading { problem: Some(format!("the receiver refused a read: {e}")), ..Default::default() })
            }
            Err(e) => Err(e),
        }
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
