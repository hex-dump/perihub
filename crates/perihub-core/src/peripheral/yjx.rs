//! Mice on the YJX platform: a 2.4 GHz receiver `a8a5:2255` (`a8a4:2255` on the cable) that many
//! brands use (MAMBASNAKE, Rajin, K-Snake, EWEADN, Noir…). The protocol is in
//! `docs/protocols/yjx-mice.md`, from claws-mouse-linux (MIT), EWEADN-GS02-Pro-Control (MIT) and the
//! facts of OpenMouse's K-Snake driver (AGPL-3.0, facts only). No code was copied. Nobody has tried
//! it with PeriHub yet.
//!
//! The same product id stands for different mice, and the sources wrap the packets in two ways (a
//! `55` byte in front and no report number, or report number `f0` in the place of the `55`). So
//! PeriHub first reads the collection's report descriptor, which asks the system and sends nothing to
//! the mouse, and sends its reads in the format the descriptor declares: none, or report number `f0`
//! alone. Any other numbering is left alone. For now it only reads.

use std::time::Duration;

use super::task::Driver;
use super::{Command, Effect, Io, Kind, Model, Protocol, Reading, Settings};
use crate::error::{Error, Result};

const REPORT: usize = 64;
/// First byte of a request, and of an answer.
const REQUEST: u8 = 0x55;
const ANSWER: u8 = 0xAA;
/// The report number of the mice that number their reports (EWEADN-GS02-Pro-Control): it stands where the `55` and
/// the `aa` stand for the others, the command follows it.
const NUMBER: u8 = 0xF0;

const GET_VERSION: u8 = 0x03;
const GET_CONFIG: u8 = 0x0E;
const GET_BATTERY: u8 = 0x30;
/// What follows the battery command, as K-Snake's vendor panel sends it.
const BATTERY_TAIL: [u8; 8] = [0xA5, 0x0B, 0x2E, 0x01, 0x01, 0x00, 0x00, 0x00];
/// What follows the settings and battery commands of the mice with report number `f0`, as EWEADN's program sends it.
const NUMBERED_TAIL: [u8; 8] = [0xA5, 0x0B, 0x2E, 0x01, 0x01, 0x01, 0x00, 0x00];

const TIMEOUT: Duration = Duration::from_millis(1000);
const POLLING: [u16; 4] = [125, 250, 500, 1000];
const DPI_MIN: u16 = 50;
const DPI_MAX: u16 = 26000;

/// Everything PeriHub may send: three reads, with `55` in front or with report number `f0`. Writing the settings (`55 0f`) is left out until a
/// tester's mouse confirms the format; a malformed one can stop the sensor until the mouse is turned
/// off.
pub const COMMANDS: &[Command] = &[
    Command { prefix: &[REQUEST, GET_VERSION, 0x00], at: 0, effect: Effect::Read, name: "read version" },
    Command { prefix: &[REQUEST, GET_CONFIG, 0x00], at: 0, effect: Effect::Read, name: "read settings" },
    Command { prefix: &[REQUEST, GET_BATTERY, 0xA5, 0x0B, 0x2E], at: 0, effect: Effect::Read, name: "read battery" },
    Command { prefix: &[NUMBER, GET_VERSION, 0x00], at: 0, effect: Effect::Read, name: "read version (report f0)" },
    Command {
        prefix: &[NUMBER, GET_CONFIG, 0xA5, 0x0B, 0x2E],
        at: 0,
        effect: Effect::Read,
        name: "read settings (report f0)",
    },
    Command {
        prefix: &[NUMBER, GET_BATTERY, 0xA5, 0x0B, 0x2E],
        at: 0,
        effect: Effect::Read,
        name: "read battery (report f0)",
    },
];

#[derive(Debug, Clone, Copy)]
pub struct Params {
    /// Through the receiver: the mouse may be asleep.
    pub receiver: bool,
}

pub const MODELS: &[Model] = &[
    Model {
        vendor_id: 0xA8A5,
        product_ids: &[0x2255],
        brand: "YJX",
        name: "mouse (YJX receiver)",
        kind: Kind::Mouse,
        interface: Some(2),
        usage_page: Some(0xFF01),
        protocol: Protocol::Yjx(Params { receiver: true }),
    },
    Model {
        vendor_id: 0xA8A4,
        product_ids: &[0x2255],
        brand: "YJX",
        name: "mouse (YJX, on its cable)",
        kind: Kind::Mouse,
        interface: Some(2),
        usage_page: Some(0xFF01),
        protocol: Protocol::Yjx(Params { receiver: false }),
    },
];

/// How the collection's reports are numbered, from its report descriptor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Framing {
    /// No report numbers: `55` in front of each request, the answer starts with `aa`.
    Plain,
    /// Report numbers, listed: PeriHub sends only when it is `f0` alone.
    Numbered(Vec<u8>),
}

/// The report numbers a descriptor declares (its Report ID items), or `None` if it cannot be read.
pub fn framing(descriptor: &[u8]) -> Option<Framing> {
    let mut ids = Vec::new();
    let mut i = 0;
    while i < descriptor.len() {
        let prefix = descriptor[i];
        if prefix == 0xFE {
            return None;
        }
        let size = match prefix & 0x03 {
            3 => 4,
            n => n as usize,
        };
        let bytes = descriptor.get(i + 1..i + 1 + size)?;
        if prefix & 0xFC == 0x84 {
            let id = *bytes.first()?;
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        i += 1 + size;
    }
    if descriptor.is_empty() {
        return None;
    }
    Some(if ids.is_empty() { Framing::Plain } else { Framing::Numbered(ids) })
}

/// How this mouse's reports are wrapped, from its descriptor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Wire {
    /// `55` in front of each request, `aa` in front of each answer.
    Plain,
    /// Report number `f0` in front of both (63 bytes and the number).
    Numbered,
}

impl Wire {
    /// The format a descriptor declares, or `None`: other report numbers than `f0` alone are not sent to.
    fn of(framing: &Framing) -> Option<Wire> {
        match framing {
            Framing::Plain => Some(Wire::Plain),
            Framing::Numbered(ids) if ids.as_slice() == [NUMBER] => Some(Wire::Numbered),
            Framing::Numbered(_) => None,
        }
    }

    /// What follows the command in a read request: the sources send other bytes with report number `f0`.
    fn tail(self, command: u8) -> &'static [u8] {
        match (self, command) {
            (Wire::Plain, GET_BATTERY) => &BATTERY_TAIL,
            (Wire::Numbered, GET_CONFIG | GET_BATTERY) => &NUMBERED_TAIL,
            _ => &[],
        }
    }
}

/// A 64-byte request: the first byte of the format (`55`, or the report number `f0`), the command, then its tail.
fn request(wire: Wire, command: u8) -> [u8; REPORT] {
    let mut r = [0u8; REPORT];
    r[0] = if wire == Wire::Plain { REQUEST } else { NUMBER };
    r[1] = command;
    let tail = wire.tail(command);
    r[2..2 + tail.len()].copy_from_slice(tail);
    r
}

/// The text the version answer holds from byte 8, up to the first byte that is not printable ASCII: a zero, or the
/// `aa` that follows the name of the mouse of issue #493.
fn version_text(answer: &[u8]) -> Option<String> {
    let text: String = answer[8..].iter().take_while(|&&b| (0x20..0x7F).contains(&b)).map(|&b| char::from(b)).collect();
    (!text.is_empty()).then_some(text)
}

/// The settings block, as the sources read it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    pub light_mode: u8,
    pub polling_hz: Option<u16>,
    pub levels: Vec<u16>,
    /// From 1.
    pub active: u8,
    pub lift_off: u8,
}

/// Reads the settings answer; the problems found are returned with it.
pub fn decode_config(a: &[u8; REPORT]) -> (Config, Vec<String>) {
    let mut problems = Vec::new();
    let polling_hz = a[10].checked_sub(1).and_then(|i| POLLING.get(i as usize)).copied();
    if polling_hz.is_none() {
        problems.push(format!("polling rate code {:02x}", a[10]));
    }
    let count = a[11];
    if !(1..=6).contains(&count) {
        problems.push(format!("{count} DPI levels"));
    }
    let levels: Vec<u16> =
        (0..count.min(6) as usize).map(|i| u16::from_le_bytes([a[13 + 2 * i], a[14 + 2 * i]])).collect();
    if let Some(bad) = levels.iter().find(|&&d| !(DPI_MIN..=DPI_MAX).contains(&d)) {
        problems.push(format!("DPI {bad}"));
    }
    if a[12] == 0 || a[12] > count {
        problems.push(format!("active DPI level {}", a[12]));
    }
    (Config { light_mode: a[9], polling_hz, levels, active: a[12], lift_off: a[49] }, problems)
}

pub struct Yjx {
    p: Params,
}

impl Yjx {
    pub fn new(p: Params) -> Self {
        Self { p }
    }

    /// Asks for one read and returns the 64-byte answer to it (with its first byte: `aa`, or the report number).
    fn query(&self, io: &mut Io, wire: Wire, command: u8) -> Result<[u8; REPORT]> {
        let req = request(wire, command);
        let mut reply = [0u8; REPORT];
        match wire {
            Wire::Plain => io.output_exchange(&req, &mut reply, TIMEOUT, |r| r[0] == ANSWER && r[1] == command)?,
            Wire::Numbered => {
                io.numbered_output_exchange(&req, &mut reply, TIMEOUT, |r| r[0] == NUMBER && r[1] == command)?
            }
        }
        Ok(reply)
    }

    /// A mouse that does not answer still gets its page and test report, with the descriptor: the
    /// most likely way an untried format fails. Read again every few seconds, so it fills in once the
    /// mouse answers.
    fn no_answer(&self) -> Reading {
        let hint =
            if self.p.receiver { "if the mouse is on and near its receiver" } else { "if the mouse is plugged in" };
        Reading {
            details: vec![("Status".into(), format!("no answer yet: {hint}, please send a test report"))],
            ..Default::default()
        }
    }
}

impl Driver for Yjx {
    fn commands(&self) -> Vec<Command> {
        COMMANDS.to_vec()
    }

    fn source(&self) -> &'static str {
        "claws-mouse-linux, EWEADN-GS02-Pro-Control (MIT); OpenMouse (facts only)"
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
        // Read at every pass, so that the test report always holds it.
        let declared = io.report_descriptor().ok().and_then(|d| framing(&d));
        let Some(wire) = declared.as_ref().and_then(Wire::of) else {
            let why = match declared {
                Some(Framing::Numbered(ids)) => format!(
                    "this mouse numbers its reports ({}), a format PeriHub does not send",
                    ids.iter().map(|i| format!("{i:02x}")).collect::<Vec<_>>().join(", ")
                ),
                _ => "its report descriptor could not be read".into(),
            };
            return Ok(Reading {
                details: vec![("Status".into(), "nothing was sent to this mouse".into())],
                problem: Some(why),
                ..Default::default()
            });
        };
        let version = match self.query(io, wire, GET_VERSION) {
            Ok(answer) => version_text(&answer),
            Err(Error::Timeout) => return Ok(self.no_answer()),
            Err(e) => return Err(e),
        };
        let config = match self.query(io, wire, GET_CONFIG) {
            Ok(answer) => answer,
            Err(Error::Timeout) => return Ok(self.no_answer()),
            Err(e) => return Err(e),
        };
        // Through the receiver, a mouse that is off still gets an answer, all zeros (EWEADN-GS02-Pro-Control).
        if config[9..55].iter().all(|&b| b == 0) {
            return Ok(self.no_answer());
        }
        let (c, mut problems) = decode_config(&config);
        let battery = match self.query(io, wire, GET_BATTERY) {
            Ok(a) if a[8] <= 100 && a[9] <= 1 => Some((a[8], a[9] == 1)),
            Ok(a) => {
                problems.push(format!("battery {:02x} {:02x}", a[8], a[9]));
                None
            }
            // A mouse on its cable may not answer this.
            Err(Error::Timeout) => None,
            Err(e) => return Err(e),
        };
        let mut details = Vec::new();
        if wire == Wire::Numbered {
            details.push(("Report format".into(), "numbered reports, report number f0".into()));
        }
        if let Some(text) = version {
            details.push(("Model".into(), text));
        }
        details.push(("Lighting mode".into(), format!("{}", c.light_mode)));
        details.push(("Lift-off distance".into(), format!("{}", c.lift_off)));
        Ok(Reading {
            battery,
            active_dpi: Some(c.active),
            settings: Settings { dpi_levels: c.levels, polling_hz: c.polling_hz, ..Default::default() },
            details,
            problem: (!problems.is_empty()).then(|| format!("unexpected answer: {}", problems.join(", "))),
            ..Default::default()
        })
    }

    fn apply(&mut self, _io: &mut Io, _from: &Settings, _to: &Settings) -> Result<()> {
        Err(Error::Invalid("this mouse is only read for now".into()))
    }

    fn save(&mut self, _io: &mut Io) -> Result<()> {
        Err(Error::Invalid("this mouse is only read for now".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::super::fake::FakeHid;
    use super::super::find;
    use super::super::task::start_for_test;
    use super::*;

    /// A vendor collection without report numbers: page ff01, usage 10, 64 bytes in and out.
    const PLAIN: &[u8] = &[
        0x06, 0x01, 0xFF, 0x09, 0x10, 0xA1, 0x01, 0x15, 0x00, 0x26, 0xFF, 0x00, 0x75, 0x08, 0x95, 0x40, 0x09, 0x01,
        0x81, 0x02, 0x95, 0x40, 0x09, 0x01, 0x91, 0x02, 0xC0,
    ];
    /// The same with report number f0.
    const NUMBERED: &[u8] = &[
        0x06, 0x01, 0xFF, 0x09, 0x10, 0xA1, 0x01, 0x85, 0xF0, 0x15, 0x00, 0x26, 0xFF, 0x00, 0x75, 0x08, 0x95, 0x3F,
        0x09, 0x01, 0x81, 0x02, 0x95, 0x3F, 0x09, 0x01, 0x91, 0x02, 0xC0,
    ];

    /// The tester's M4 as the vendor panel showed it: 800, 1200 ×4, 1600, the second level in use,
    /// 1000 Hz. Battery 76 %, not charging.
    fn m4(descriptor: &[u8]) -> FakeHid {
        let hid = FakeHid::new(|req| {
            let mut a = vec![0u8; REPORT];
            a[0] = ANSWER;
            a[1] = req[1];
            match req[1] {
                GET_VERSION => a[8..23].copy_from_slice(b"M4 Gaming Mouse"),
                GET_CONFIG => {
                    a[9] = 1;
                    a[10] = 4;
                    a[11] = 6;
                    a[12] = 2;
                    for (i, d) in [800u16, 1200, 1200, 1200, 1200, 1600].iter().enumerate() {
                        a[13 + 2 * i..15 + 2 * i].copy_from_slice(&d.to_le_bytes());
                    }
                    a[49] = 1;
                }
                GET_BATTERY => {
                    a[8] = 76;
                    a[9] = 0;
                }
                _ => return Vec::new(),
            }
            // A DPI button press the mouse reports by itself comes first.
            let mut unasked = vec![0u8; REPORT];
            unasked[..3].copy_from_slice(&[ANSWER, 0xFA, 0xAE]);
            vec![unasked, a]
        });
        hid.0.lock().unwrap().descriptor = Some(descriptor.to_vec());
        hid
    }

    fn temp(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("perihub-test-yjx-{name}-{}", std::process::id()))
    }

    #[test]
    fn the_format_comes_from_the_descriptor() {
        assert_eq!(framing(PLAIN), Some(Framing::Plain));
        assert_eq!(framing(NUMBERED), Some(Framing::Numbered(vec![0xF0])));
        assert_eq!(framing(&[]), None);
        assert_eq!(framing(&[0x06, 0x01]), None, "cut short");
    }

    #[test]
    fn an_m4_reads_as_its_vendor_panel_shows_it_and_only_reads() {
        let hid = m4(PLAIN);
        let model = find(0xA8A5, 0x2255).unwrap();
        let task = start_for_test(Box::new(hid.clone()), model, 0x2255, true, temp("m4")).unwrap();
        let info = &task.info;
        assert_eq!(info.problem, None);
        assert_eq!(info.settings.dpi_levels, [800, 1200, 1200, 1200, 1200, 1600]);
        assert_eq!(info.active_dpi, Some(2));
        assert_eq!(info.settings.polling_hz, Some(1000));
        let battery = info.battery.unwrap();
        assert_eq!((battery.level, battery.charging), (76, false));
        assert!(info.details.contains(&("Model".into(), "M4 Gaming Mouse".into())));
        assert!(info.limits == Default::default(), "nothing may be changed");
        assert!(!info.editable);
        for req in hid.sent() {
            assert_eq!(req.len(), REPORT);
            assert!(COMMANDS.iter().any(|c| req.starts_with(c.prefix)), "{req:02x?}");
        }
        assert!(info.raw.iter().any(|l| l.starts_with("report descriptor")), "kept for the test report");
    }

    /// The descriptor in the test report of issue #325 (PeriHub 0.14.0, Windows, receiver `a8a5:2255`): page ff01, usage 10,
    /// report number f0, 63 bytes in and 63 out.
    const TESTER: &[u8] = &[
        0x06, 0x01, 0xFF, 0x09, 0x10, 0xA1, 0x01, 0x85, 0xF0, 0x19, 0x01, 0x29, 0x08, 0x15, 0x00, 0x26, 0xFF, 0x00,
        0x75, 0x08, 0x95, 0x3F, 0x81, 0x02, 0x19, 0x01, 0x29, 0x08, 0x15, 0x00, 0x26, 0xFF, 0x00, 0x75, 0x08, 0x95,
        0x3F, 0x91, 0x02, 0xC0,
    ];

    /// A mouse with report number f0, answering as EWEADN-GS02-Pro-Control reads one: the same layout as the others,
    /// with `f0` where `aa` stands. The values are examples (the first level in use, 1000 Hz, battery 64 %, charging),
    /// not a tester's. `zeros`: the receiver of a mouse that is off, which answers the settings with zeros.
    fn f0_mouse(descriptor: &[u8], zeros: bool) -> FakeHid {
        let hid = FakeHid::new(move |req| {
            assert_eq!(req[0], NUMBER, "{req:02x?}");
            let mut a = vec![0u8; REPORT];
            a[0] = NUMBER;
            a[1] = req[1];
            match req[1] {
                GET_VERSION => a[8..21].copy_from_slice(b"F0 Test Mouse"),
                GET_CONFIG if zeros => {}
                GET_CONFIG => {
                    a[9] = 3;
                    a[10] = 4;
                    a[11] = 6;
                    a[12] = 1;
                    for (i, d) in [400u16, 800, 1200, 1600, 2400, 3200].iter().enumerate() {
                        a[13 + 2 * i..15 + 2 * i].copy_from_slice(&d.to_le_bytes());
                    }
                    a[49] = 1;
                }
                GET_BATTERY => {
                    a[8] = 64;
                    a[9] = 1;
                }
                _ => return Vec::new(),
            }
            // A report the mouse sends by itself comes first (its layout in this format is assumed).
            let mut unasked = vec![0u8; REPORT];
            unasked[..3].copy_from_slice(&[NUMBER, 0xFA, 0xAE]);
            vec![unasked, a]
        });
        {
            let mut state = hid.0.lock().unwrap();
            state.numbered_output = true;
            state.descriptor = Some(descriptor.to_vec());
        }
        hid
    }

    #[test]
    fn a_mouse_with_report_f0_is_asked_three_reads_and_nothing_else() {
        assert_eq!(framing(TESTER), Some(Framing::Numbered(vec![0xF0])));
        let hid = f0_mouse(TESTER, false);
        let model = find(0xA8A5, 0x2255).unwrap();
        let task = start_for_test(Box::new(hid.clone()), model, 0x2255, true, temp("f0")).unwrap();
        let info = &task.info;
        assert_eq!(info.problem, None);
        assert_eq!(info.settings.dpi_levels, [400, 800, 1200, 1600, 2400, 3200]);
        assert_eq!(info.active_dpi, Some(1));
        assert_eq!(info.settings.polling_hz, Some(1000));
        let battery = info.battery.unwrap();
        assert_eq!((battery.level, battery.charging), (64, true));
        assert!(info.details.contains(&("Model".into(), "F0 Test Mouse".into())));
        assert!(info.details.contains(&("Report format".into(), "numbered reports, report number f0".into())));
        assert!(!info.editable);
        assert!(info.limits == Default::default(), "nothing may be changed");
        // The requests, byte for byte: report number f0, the command, the tail the EWEADN program sends.
        let tail = [0xA5, 0x0B, 0x2E, 0x01, 0x01, 0x01, 0x00, 0x00];
        let mut expected = vec![vec![0u8; REPORT]; 3];
        expected[0][..2].copy_from_slice(&[0xF0, 0x03]);
        expected[1][..2].copy_from_slice(&[0xF0, 0x0E]);
        expected[1][2..10].copy_from_slice(&tail);
        expected[2][..2].copy_from_slice(&[0xF0, 0x30]);
        expected[2][2..10].copy_from_slice(&tail);
        assert_eq!(hid.sent(), expected);
        assert!(info.raw.iter().any(|l| l.starts_with("report descriptor")), "kept for the test report");
        assert!(info.raw.iter().any(|l| l.starts_with("f0 0e")), "{:?}", info.raw);
    }

    #[test]
    fn a_mouse_with_report_f0_that_is_off_is_asked_again_later() {
        let hid = f0_mouse(TESTER, true);
        let model = find(0xA8A5, 0x2255).unwrap();
        let task = start_for_test(Box::new(hid.clone()), model, 0x2255, true, temp("f0-off")).unwrap();
        assert!(task.info.details[0].1.starts_with("no answer yet"), "{:?}", task.info.details);
        assert_eq!(task.info.problem, None);
        assert_eq!(hid.sent().len(), 2, "version, then settings: the zeros end the reading");
    }

    #[test]
    fn other_report_numbers_get_nothing() {
        // The same descriptor with report number 01, and one with two numbers.
        let mut one = TESTER.to_vec();
        one[8] = 0x01;
        let two = [&TESTER[..TESTER.len() - 1], &[0x85, 0x02, 0xC0][..]].concat();
        for descriptor in [one, two] {
            let hid = f0_mouse(&descriptor, false);
            let model = find(0xA8A5, 0x2255).unwrap();
            let task = start_for_test(Box::new(hid.clone()), model, 0x2255, true, temp("other")).unwrap();
            assert!(hid.sent().is_empty());
            assert!(task.info.problem.as_deref().unwrap().contains("numbers its reports"));
            assert!(!task.info.editable);
        }
    }

    /// The reading of a mouse with report f0 is a replay test: what PeriHub records of the simulated mouse above is
    /// `tests/fixtures/transcripts/yjx-report-f0-simulated.json`, with the descriptor of issue #325 and no write.
    #[test]
    fn the_replay_of_a_mouse_with_report_f0_is_what_perihub_records_of_it() {
        use crate::replay::{Access, Transcript};
        let model = find(0xA8A5, 0x2255).unwrap();
        let task = start_for_test(Box::new(f0_mouse(TESTER, false)), model, 0x2255, true, temp("f0-replay")).unwrap();
        let recorded = Transcript::from_json(&task.info.transcript).unwrap();
        assert_eq!(recorded.access, Access::ReadOnly);
        crate::replay::tests::recorded_fixture("yjx-report-f0-simulated.json", &recorded);
    }

    #[test]
    fn without_a_descriptor_nothing_is_sent() {
        let hid = FakeHid::new(|_| vec![vec![ANSWER; REPORT]]);
        let model = find(0xA8A5, 0x2255).unwrap();
        let task = start_for_test(Box::new(hid.clone()), model, 0x2255, true, temp("none")).unwrap();
        assert!(hid.sent().is_empty());
        assert!(task.info.problem.is_some());
    }

    #[test]
    fn a_mouse_that_is_off_gets_its_page_and_test_report() {
        let hid = FakeHid::new(|_| Vec::new());
        hid.0.lock().unwrap().descriptor = Some(PLAIN.to_vec());
        let model = find(0xA8A5, 0x2255).unwrap();
        let task = start_for_test(Box::new(hid), model, 0x2255, true, temp("off")).unwrap();
        assert!(task.info.details[0].1.starts_with("no answer yet"), "{:?}", task.info.details);
        assert_eq!(task.info.problem, None, "no problem kept once it answers");
        assert!(task.info.raw.iter().any(|l| l.starts_with("report descriptor")));
    }

    #[test]
    fn the_test_report_keeps_the_descriptor_and_version_after_a_refresh() {
        let model = find(0xA8A5, 0x2255).unwrap();
        let mut task = start_for_test(Box::new(m4(PLAIN)), model, 0x2255, true, temp("refresh")).unwrap();
        task.info().unwrap();
        let raw = task.info().unwrap().raw;
        assert!(raw.iter().any(|l| l.starts_with("report descriptor")), "{raw:?}");
        assert!(raw.iter().any(|l| l.starts_with("55 03")), "{raw:?}");
    }

    #[test]
    fn odd_settings_are_reported() {
        let mut a = [0u8; REPORT];
        a[10] = 9;
        a[11] = 7;
        a[12] = 0;
        let (_, problems) = decode_config(&a);
        // Polling code, level count, a DPI of 0 and the active level.
        assert_eq!(problems.len(), 4, "{problems:?}");
    }
}
