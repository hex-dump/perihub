//! Keyboards on a SinoWealth controller with the USB id `258a:013b` (issue #361), which AJAZZ, T-Dagger, NACODEX,
//! MageGee and other brands share. The protocol is in `docs/protocols/sinowealth-keyboards.md`, from what hideck (MIT)
//! and T-Dagger Lighting Control Panel (Unlicense) saw on real keyboards. No code was copied. Nobody has tried one with
//! this driver yet.
//!
//! PeriHub reads one feature report, the lighting in use, and sends nothing: the driver's list of commands is empty. A
//! program for the NK68, which has the same id, finds the effect and the speed elsewhere in the same report, and the
//! report does not tell the two layouts apart: where they differ the page shows both readings.
//!
//! On Linux these keyboards are not opened: the interface also carries what is typed (see
//! `peripheral::opened_on_linux`).

use std::time::Duration;

use super::task::Driver;
use super::{Command, Io, Kind, Model, Protocol, Reading, Settings};
use crate::error::{Error, Result};

/// The vendor collections, on interface 1. Five of them have this usage page and the same usage.
const INTERFACE: i32 = 1;
const USAGE_PAGE: u16 = 0xFF00;

/// The feature report with the lighting in use, and its length, report number included.
const LIGHTING: u8 = 0x0A;
const LENGTH: usize = 42;

const EFFECT: usize = 1;
/// The effect on an NK68. On an AK820 it changes nothing.
const NK68_EFFECT: usize = 2;
const SPEED: usize = 3;
const BRIGHTNESS: usize = 4;
/// Fixed bytes: `93`, then `0a` (AK820, issue #361) or `10` (Bora Lite), and zeros after them.
const FIXED: (usize, u8) = (9, 0x93);
const FIXED_BY_BRAND: (usize, [u8; 2]) = (14, [0x0A, 0x10]);
const ZEROS_FROM: usize = 15;

const EFFECT_MAX: u8 = 21;
const NK68_EFFECT_MAX: u8 = 12;
const SPEED_MAX: u8 = 5;
const BRIGHTNESS_MAX: u8 = 5;

/// The keyboard sometimes refuses a request while it is busy: it is asked this many times, waiting longer each time.
const TRIES: u32 = 3;
const RETRY_WAIT: Duration = Duration::from_millis(120);

pub const MODELS: &[Model] = &[Model {
    vendor_id: 0x258A,
    product_ids: &[0x013B],
    brand: "SinoWealth",
    name: "keyboard 258a 013b",
    kind: Kind::Keyboard,
    interface: Some(INTERFACE),
    usage_page: Some(USAGE_PAGE),
    protocol: Protocol::SinowealthKeyboard,
}];

/// How long feature report `0a` is in a report descriptor, report number included; `None`: it is not there.
fn declared_length(descriptor: &[u8]) -> Option<usize> {
    let collections = crate::hid_descriptor::summarize(descriptor)?;
    let report = collections.iter().flat_map(|c| &c.reports).find(|r| r.id == LIGHTING && r.feature > 0)?;
    Some(report.feature as usize)
}

/// The collection PeriHub reads: on Windows each one has a path of its own, and only its descriptor tells it.
pub fn has_lighting_report(descriptor: &[u8]) -> bool {
    declared_length(descriptor) == Some(LENGTH)
}

/// The lighting in use, as the report holds it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Lighting {
    effect: u8,
    /// The byte an NK68 has its effect in.
    second: u8,
    /// 1 to 5.
    speed: u8,
    /// 0 to 5.
    brightness: u8,
}

impl Lighting {
    /// `None` unless every byte with a known value has it and every value is one seen or tried on a keyboard.
    fn parse(answer: &[u8]) -> Option<Self> {
        let shape = answer.len() == LENGTH
            && answer[0] == LIGHTING
            && answer[FIXED.0] == FIXED.1
            && FIXED_BY_BRAND.1.contains(&answer[FIXED_BY_BRAND.0])
            && answer[ZEROS_FROM..].iter().all(|&b| b == 0);
        let values = shape
            && answer[EFFECT] <= EFFECT_MAX
            && (1..=SPEED_MAX).contains(&answer[SPEED])
            && answer[BRIGHTNESS] <= BRIGHTNESS_MAX;
        values.then(|| Self {
            effect: answer[EFFECT],
            second: answer[NK68_EFFECT],
            speed: answer[SPEED],
            brightness: answer[BRIGHTNESS],
        })
    }

    fn details(&self) -> Vec<(String, String)> {
        // A second byte above 12 is no effect of an NK68: then the report can be read in one way only.
        let nk68 = self.second <= NK68_EFFECT_MAX;
        let either = |value: String, on_nk68: String| {
            if nk68 && value != on_nk68 { format!("{value}, or {on_nk68} on an NK68") } else { value }
        };
        let effect = |n: u8| if n == 0 { "0 (off)".to_string() } else { n.to_string() };
        let of = |n: u8, max: u8| format!("{n} of {max}");
        vec![
            ("Lighting effect (number)".into(), either(effect(self.effect), effect(self.second))),
            ("Lighting speed".into(), either(of(6 - self.speed, SPEED_MAX), of(self.speed, SPEED_MAX))),
            ("Lighting brightness".into(), of(self.brightness, BRIGHTNESS_MAX)),
        ]
    }
}

#[derive(Default)]
pub struct SinowealthKeyboard;

impl SinowealthKeyboard {
    pub fn new() -> Self {
        Self
    }
}

impl Driver for SinowealthKeyboard {
    /// Nothing may be sent. Reading a feature report does not go through this list, and an entry for report `0a`
    /// would allow writing it.
    fn commands(&self) -> Vec<Command> {
        Vec::new()
    }

    fn source(&self) -> &'static str {
        "hideck (MIT), T-Dagger Lighting Control Panel (Unlicense)"
    }

    fn profiles(&self) -> u8 {
        1
    }

    fn can_save(&self) -> bool {
        false
    }

    fn read(&mut self, io: &mut Io) -> Result<Reading> {
        io.forbid_changes();
        // Asked of the system, not of the keyboard. Read at every pass, so that the test report always holds it.
        let declared = io.report_descriptor().ok().and_then(|d| declared_length(&d));
        if declared != Some(LENGTH) {
            let why = match declared {
                Some(n) => format!("its lighting report (0a) is {n} bytes long, not {LENGTH}"),
                None => "it does not declare the lighting report (0a)".into(),
            };
            return Ok(Reading {
                details: vec![("Status".into(), "this keyboard was asked for nothing".into())],
                problem: Some(format!("another keyboard with the same USB ID: {why}")),
                ..Default::default()
            });
        }
        let mut refused = None;
        for attempt in 0..TRIES {
            std::thread::sleep(RETRY_WAIT * attempt);
            let mut answer = [0u8; LENGTH];
            match io.read_numbered(LIGHTING, &mut answer) {
                Ok(LENGTH) => match Lighting::parse(&answer) {
                    Some(lighting) => return Ok(Reading { details: lighting.details(), ..Default::default() }),
                    None => refused = None,
                },
                Ok(_) => refused = None,
                Err(e) => refused = Some(e),
            }
        }
        Ok(match refused {
            // Asked again every few seconds: the page fills in once the keyboard answers.
            Some(e) => Reading {
                details: vec![("Status".into(), format!("no answer yet ({e}): please send a test report"))],
                ..Default::default()
            },
            None => Reading {
                problem: Some(
                    "unexpected answer: the lighting report is not as documented, nothing from it is shown".into(),
                ),
                ..Default::default()
            },
        })
    }

    fn apply(&mut self, _io: &mut Io, _from: &Settings, _to: &Settings) -> Result<()> {
        Err(Error::Invalid("this keyboard is only read".into()))
    }

    fn save(&mut self, _io: &mut Io) -> Result<()> {
        Err(Error::Invalid("this keyboard is only read".into()))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::super::fake::FakeHid;
    use super::super::task::{PeripheralTask, start_for_test};
    use super::super::{descriptor_carries_typing, find, opened_on_linux};
    use super::*;

    /// The vendor collections of issue #361 as Windows gives them, by report: 05, 09, 0a, 0b, 0c.
    const VENDOR: [&[u8]; 5] = [
        &[
            0x06, 0x00, 0xFF, 0x09, 0x01, 0xA1, 0x01, 0x85, 0x05, 0x19, 0x01, 0x29, 0x02, 0x15, 0x00, 0x26, 0xFF, 0x00,
            0x75, 0x08, 0x95, 0x05, 0xB1, 0x02, 0xC0,
        ],
        &[
            0x06, 0x00, 0xFF, 0x09, 0x01, 0xA1, 0x01, 0x85, 0x09, 0x09, 0x00, 0x15, 0x00, 0x26, 0xFF, 0x00, 0x75, 0x08,
            0x96, 0xF8, 0x01, 0xB1, 0x02, 0xC0,
        ],
        &[
            0x06, 0x00, 0xFF, 0x09, 0x01, 0xA1, 0x01, 0x85, 0x0A, 0x09, 0x00, 0x15, 0x00, 0x26, 0xFF, 0x00, 0x75, 0x08,
            0x95, 0x29, 0xB1, 0x02, 0xC0,
        ],
        &[
            0x06, 0x00, 0xFF, 0x09, 0x01, 0xA1, 0x01, 0x85, 0x0B, 0x09, 0x00, 0x15, 0x00, 0x26, 0xFF, 0x00, 0x75, 0x08,
            0x95, 0x7E, 0xB1, 0x02, 0xC0,
        ],
        &[
            0x06, 0x00, 0xFF, 0x09, 0x01, 0xA1, 0x01, 0x85, 0x0C, 0x09, 0x00, 0x15, 0x00, 0x26, 0xFF, 0x00, 0x75, 0x08,
            0x96, 0x80, 0x07, 0xB1, 0x02, 0xC0,
        ],
    ];
    /// Its keyboard collection on the same interface: one bit per key.
    const TYPING: &[u8] = &[
        0x05, 0x01, 0x09, 0x06, 0xA1, 0x01, 0x85, 0x06, 0x05, 0x07, 0x19, 0x04, 0x29, 0x70, 0x15, 0x00, 0x25, 0x01,
        0x75, 0x01, 0x95, 0x78, 0x81, 0x02, 0xC0,
    ];

    /// A lighting report with these bytes 1 to 4 and the fixed bytes of issue #361.
    fn report(start: [u8; 4]) -> Vec<u8> {
        let mut r = vec![0u8; LENGTH];
        r[0] = LIGHTING;
        r[1..5].copy_from_slice(&start);
        r[9] = 0x93;
        r[14] = 0x0A;
        r
    }

    type Asked = Arc<Mutex<Vec<u8>>>;

    /// A simulated keyboard: `answer` gets how many reads came before. Also returns the ids of the reports read.
    fn keyboard(
        descriptor: &[u8],
        mut answer: impl FnMut(usize) -> Option<Vec<u8>> + Send + 'static,
    ) -> (FakeHid, Asked) {
        let hid = FakeHid::new(|_| panic!("no output report may be sent"));
        let asked = Asked::default();
        let log = asked.clone();
        {
            let mut state = hid.0.lock().unwrap();
            state.descriptor = Some(descriptor.to_vec());
            state.numbered = Some((
                Box::new(|data: &[u8]| panic!("no feature report may be sent: {data:02x?}")),
                Box::new(move |id: u8| {
                    let mut log = log.lock().unwrap();
                    log.push(id);
                    answer(log.len() - 1)
                }),
            ));
        }
        (hid, asked)
    }

    fn open(hid: &FakeHid) -> PeripheralTask {
        let model = find(0x258A, 0x013B).unwrap();
        let backups = std::env::temp_dir().join(format!("perihub-test-sinowealth-keyboard-{}", std::process::id()));
        start_for_test(Box::new(hid.clone()), model, 0x013B, true, backups).unwrap()
    }

    fn shown(start: [u8; 4]) -> [String; 3] {
        let details = Lighting::parse(&report(start)).unwrap().details();
        details.into_iter().map(|(_, v)| v).collect::<Vec<_>>().try_into().unwrap()
    }

    #[test]
    fn the_keyboard_of_issue_361_is_read_and_nothing_is_sent() {
        let (hid, asked) = keyboard(VENDOR[2], |_| Some(report([0x01, 0x01, 0x03, 0x04])));
        let mut task = open(&hid);
        let info = &task.info;
        assert_eq!(info.problem, None);
        let details: Vec<(&str, &str)> = info.details.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        assert_eq!(
            details,
            [("Lighting effect (number)", "1"), ("Lighting speed", "3 of 5"), ("Lighting brightness", "4 of 5")]
        );
        assert_eq!((info.brand.as_str(), info.model.as_str()), ("SinoWealth", "keyboard 258a 013b"));
        assert!(!info.editable && !info.can_save && info.limits == Default::default(), "nothing may be changed");
        assert!(info.raw.iter().any(|l| l.starts_with("report descriptor")), "kept for the test report");
        assert!(info.raw.iter().any(|l| l.contains("0a 01 01 03 04 00 00 00 00 93")), "{:?}", info.raw);
        assert!(task.change(&Settings::default(), false, None).is_err());
        assert!(task.change(&Settings::default(), true, None).is_err());
        assert!(asked.lock().unwrap().iter().all(|&id| id == LIGHTING), "only report 0a is read");
        assert!(hid.sent().is_empty());
    }

    #[test]
    fn nothing_can_be_sent_not_even_the_report_that_is_read() {
        let (hid, _) = keyboard(VENDOR[2], |_| None);
        let mut io = Io::new(Box::new(hid.clone()), SinowealthKeyboard::new().commands(), true);
        for id in [0x05, 0x09, LIGHTING, 0x0B, 0x0C] {
            assert!(io.send_numbered(&[id, 0, 0, 0, 0, 0]).is_err(), "{id:02x}");
        }
        assert!(io.send_numbered(&report([1, 1, 3, 4])).is_err());
        assert!(io.send(&[LIGHTING], true).is_err() && io.send(&[LIGHTING], false).is_err());
        assert!(hid.sent().is_empty());
    }

    #[test]
    fn where_the_two_layouts_differ_both_readings_are_shown() {
        // An AK820 after a factory reset, then as it was bought (hideck).
        assert_eq!(shown([4, 1, 3, 4]), ["4, or 1 on an NK68", "3 of 5", "4 of 5"]);
        assert_eq!(shown([18, 3, 2, 2]), ["18, or 3 on an NK68", "4 of 5, or 2 of 5 on an NK68", "2 of 5"]);
        // What nk68_ctl writes for effect 5, the fastest.
        assert_eq!(shown([8, 5, 5, 5]), ["8, or 5 on an NK68", "1 of 5, or 5 of 5 on an NK68", "5 of 5"]);
        // Byte 2 as an AK820 can hold it, no effect of an NK68: one reading.
        assert_eq!(shown([2, 0x84, 1, 0]), ["2", "5 of 5", "0 of 5"]);
        assert_eq!(shown([0, 0, 3, 5]), ["0 (off)", "3 of 5", "5 of 5"]);
        assert_eq!(shown([0, 1, 3, 5])[0], "0 (off), or 1 on an NK68");
    }

    #[test]
    fn the_fixed_bytes_of_a_bora_lite_are_accepted() {
        let mut r = report([1, 1, 3, 4]);
        r[14] = 0x10;
        assert!(Lighting::parse(&r).is_some());
    }

    #[test]
    fn an_answer_of_another_shape_shows_no_value() {
        type Damage = fn(&mut Vec<u8>);
        let cases: [(&str, Damage); 12] = [
            ("one byte short", |r| r.truncate(LENGTH - 1)),
            ("one byte long", |r| r.push(0)),
            ("empty", |r| r.clear()),
            ("another report number", |r| r[0] = 0x09),
            ("all zeros but the number", |r| r[1..].fill(0)),
            ("byte 9", |r| r[9] = 0x92),
            ("byte 14", |r| r[14] = 0x0B),
            ("something after byte 14", |r| r[41] = 1),
            ("effect 22", |r| r[1] = 22),
            ("speed byte 0", |r| r[3] = 0),
            ("speed byte 6", |r| r[3] = 6),
            ("brightness 6", |r| r[4] = 6),
        ];
        for (name, damage) in cases {
            let mut bad = report([1, 1, 3, 4]);
            damage(&mut bad);
            let (hid, asked) = keyboard(VENDOR[2], move |_| Some(bad.clone()));
            let task = open(&hid);
            assert!(task.info.problem.as_deref().unwrap().starts_with("unexpected answer"), "{name}");
            assert!(task.info.details.is_empty() && !task.info.editable, "{name}: {:?}", task.info.details);
            assert_eq!(*asked.lock().unwrap(), [LIGHTING; TRIES as usize], "{name}");
            assert!(hid.sent().is_empty(), "{name}");
        }
    }

    #[test]
    fn a_keyboard_that_refuses_the_read_is_asked_again_and_then_shown_without_values() {
        // Busy once, then an odd answer, then the report.
        let (hid, asked) = keyboard(VENDOR[2], |n| match n {
            0 => None,
            1 => Some(vec![LIGHTING; LENGTH]),
            _ => Some(report([1, 1, 3, 4])),
        });
        let task = open(&hid);
        assert_eq!((task.info.problem.as_deref(), task.info.details.len()), (None, 3));
        assert_eq!(asked.lock().unwrap().len(), 3);

        let (hid, asked) = keyboard(VENDOR[2], |_| None);
        let task = open(&hid);
        assert_eq!(task.info.problem, None, "it may answer later");
        assert_eq!(task.info.details.len(), 1);
        assert!(task.info.details[0].1.starts_with("no answer yet"), "{:?}", task.info.details);
        assert_eq!(asked.lock().unwrap().len(), TRIES as usize);
        assert!(hid.sent().is_empty());
    }

    #[test]
    fn a_keyboard_with_other_reports_is_asked_for_nothing() {
        let mut longer = VENDOR[2].to_vec();
        longer[19] = 0x2A;
        for descriptor in [VENDOR[0], VENDOR[1], VENDOR[3], VENDOR[4], &longer, TYPING, &[]] {
            let (hid, asked) = keyboard(descriptor, |_| Some(report([1, 1, 3, 4])));
            let task = open(&hid);
            assert!(task.info.problem.as_deref().unwrap().starts_with("another keyboard"), "{:?}", task.info.problem);
            assert_eq!(task.info.details, [("Status".into(), "this keyboard was asked for nothing".into())]);
            assert!(asked.lock().unwrap().is_empty() && hid.sent().is_empty());
        }
    }

    #[test]
    fn the_collection_is_told_by_its_descriptor_and_linux_leaves_it_closed() {
        let which: Vec<usize> = (0..VENDOR.len()).filter(|&i| has_lighting_report(VENDOR[i])).collect();
        assert_eq!(which, [2]);
        // Linux has one node for the whole interface, which carries what is typed.
        let whole = [TYPING, VENDOR[2]].concat();
        assert!(has_lighting_report(&whole) && descriptor_carries_typing(&whole));
        assert!(!opened_on_linux(find(0x258A, 0x013B).unwrap()));
    }
}
