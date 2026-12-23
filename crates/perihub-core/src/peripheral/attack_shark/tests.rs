use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use super::super::task::{PeripheralTask, start_for_replay, start_for_test};
use super::super::{Hid, find, opened_on_linux};
use super::*;
use crate::worker::DeviceTask;

/// The descriptor of interface 2 through the receiver, as attack-shark-x11-driver publishes it.
const WIRELESS: &str = "05 01 09 80 a1 01 85 01 05 01 19 81 29 83 15 00 25 01 95 03 75 01 81 06 95 01 75 05 81 01 c0 05 \
     0c 09 01 a1 01 85 02 15 00 26 80 03 19 00 2a 80 03 75 10 95 01 81 00 c0 05 0a 09 00 a1 01 85 03 19 00 29 00 15 00 \
     25 00 75 08 95 04 81 01 c0 05 0b 09 00 a1 01 85 04 95 37 b1 01 85 05 95 0e b1 01 85 06 95 08 b1 01 85 07 95 07 b1 \
     01 85 08 95 3a b1 01 85 09 95 3f b1 01 85 0a 95 07 b1 01 85 0b 95 07 b1 01 85 0c 95 09 b1 01 85 10 95 07 b1 01 85 \
     a0 95 07 b1 01 c0";
/// What an X11 answered through its receiver on 2026-12-12, as attack-shark-x11-windows publishes it.
const PROFILE_READ: &[u8] = &[12, 10, 2, 253, 5, 250, 0, 0, 0, 0];
const DPI_READ: &[u8] = &[
    4, 56, 2, 0, 1, 63, 32, 32, 18, 37, 56, 75, 117, 129, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 2, 255, 0, 0, 0, 255, 0, 0, 0,
    255, 255, 255, 0, 0, 255, 255, 255, 0, 255, 255, 64, 0, 255, 255, 255, 2, 15, 104, 0, 0, 0, 0,
];
const PREFERENCES_READ: &[u8] = &[5, 15, 2, 0, 3, 168, 0, 255, 0, 1, 4, 1, 175, 0, 0];
const POLLING_READ: &[u8] = &[6, 9, 2, 1, 254, 0, 0, 0, 0];
const BUTTONS_READ: &[u8] = &[
    8, 59, 2, 2, 0, 0, 3, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 13, 0, 0, 6, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 9, 0, 0, 10, 0, 0, 0, 52,
];
const BATTERY: [u8; 5] = [3, 0x55, 0x40, 1, 74];

fn bytes(text: &str) -> Vec<u8> {
    text.split_whitespace().map(|b| u8::from_str_radix(b, 16).unwrap()).collect()
}

struct State {
    descriptor: Vec<u8>,
    reports: HashMap<u8, Vec<u8>>,
    /// What the mouse sent by itself, waiting to be read.
    events: VecDeque<Vec<u8>>,
    /// The report that may be read, once.
    allowed: Option<u8>,
    asleep: bool,
    /// How a write is answered: its status, or nothing.
    answers: Option<u8>,
    /// Writes that fail before one is taken.
    stalls: usize,
    /// Writes that are answered as good and not kept.
    ignores: bool,
    sent: Vec<Vec<u8>>,
    /// The numbers of the feature reports read.
    read: Vec<u8>,
}

#[derive(Clone)]
struct Mouse(Arc<Mutex<State>>);

impl Mouse {
    fn new() -> Self {
        let read = [PROFILE_READ, DPI_READ, PREFERENCES_READ, POLLING_READ, BUTTONS_READ];
        Mouse(Arc::new(Mutex::new(State {
            descriptor: bytes(WIRELESS),
            reports: read.iter().map(|r| (r[0], r.to_vec())).collect(),
            events: VecDeque::from([BATTERY.to_vec()]),
            allowed: None,
            asleep: false,
            answers: Some(0),
            stalls: 0,
            ignores: false,
            sent: Vec::new(),
            read: Vec::new(),
        })))
    }

    /// The same mouse on its cable, whose reports 4, 5 and 12 are declared shorter. It says nothing by itself.
    fn wired() -> Self {
        let mouse = Self::new();
        mouse.with(|s| {
            let d = WIRELESS.replace("85 04 95 37", "85 04 95 33").replace("85 05 95 0e", "85 05 95 0c");
            s.descriptor = bytes(&d.replace("85 0c 95 09", "85 0c 95 05"));
            s.events.clear();
        });
        mouse
    }

    fn with<T>(&self, change: impl FnOnce(&mut State) -> T) -> T {
        change(&mut self.0.lock().unwrap())
    }

    fn start(&self, id: u16, name: &str) -> PeripheralTask {
        self.open(id, folder(name)).unwrap()
    }

    fn open(&self, id: u16, folder: PathBuf) -> Result<PeripheralTask> {
        start_for_test(Box::new(self.clone()), find(VENDOR, id).unwrap(), id, true, folder)
    }

    fn report(&self, id: u8) -> Vec<u8> {
        self.with(|s| s.reports[&id].clone())
    }

    /// The settings reports sent, without the requests to read.
    fn writes(&self) -> Vec<Vec<u8>> {
        self.with(|s| s.sent.iter().filter(|r| r[0] != PERMISSION).cloned().collect())
    }

    fn sent(&self) -> usize {
        self.with(|s| s.sent.len())
    }
}

fn folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("perihub-test-x11-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    folder
}

fn refused(message: &str) -> Error {
    Error::Hid(hidapi::HidError::HidApiError { message: message.into() })
}

impl Hid for Mouse {
    fn write(&self, data: &[u8]) -> Result<usize> {
        panic!("no output report is ever sent: {data:02x?}")
    }
    fn read_timeout(&self, buf: &mut [u8], timeout_ms: i32) -> Result<usize> {
        match self.with(|s| s.events.pop_front()) {
            Some(r) => {
                buf[..r.len()].copy_from_slice(&r);
                Ok(r.len())
            }
            None => {
                std::thread::sleep(Duration::from_millis(timeout_ms.clamp(0, 5) as u64));
                Ok(0)
            }
        }
    }
    fn send_feature(&self, data: &[u8]) -> Result<()> {
        self.with(|s| {
            s.sent.push(data.to_vec());
            if data[0] == PERMISSION {
                s.allowed = (!s.asleep).then_some(data[1]);
                return Ok(());
            }
            if s.stalls > 0 {
                s.stalls -= 1;
                return Err(refused("stalled"));
            }
            assert!(matches!(data[0], DPI | PREFERENCES | POLLING), "{data:02x?}");
            if !s.ignores && s.answers != Some(1) {
                s.reports.get_mut(&data[0]).unwrap()[..data.len()].copy_from_slice(data);
            }
            if let Some(status) = s.answers {
                s.events.push_back(vec![3, X11, ANSWER_EVENT, status, data[0]]);
            }
            Ok(())
        })
    }
    fn get_feature(&self, buf: &mut [u8]) -> Result<usize> {
        self.with(|s| {
            let id = buf[0];
            s.read.push(id);
            let answer = if id == PERMISSION {
                vec![PERMISSION, u8::from(s.allowed.is_some()), 0, 0, 0, 0, 0, 0]
            } else {
                assert_eq!(s.allowed.take(), Some(id), "a report is read only once it was allowed");
                s.reports[&id].clone()
            };
            let n = answer.len().min(buf.len());
            buf[..n].copy_from_slice(&answer[..n]);
            Ok(n)
        })
    }
    fn report_descriptor(&self, buf: &mut [u8]) -> Result<usize> {
        self.with(|s| {
            buf[..s.descriptor.len()].copy_from_slice(&s.descriptor);
            Ok(s.descriptor.len())
        })
    }
}

/// Fixes the sum after a change.
fn summed(mut report: Vec<u8>, change: impl FnOnce(&mut Vec<u8>)) -> Vec<u8> {
    change(&mut report);
    let at = sum_at(report[0]).unwrap();
    let total = sum(&report[3..at]);
    report[at..at + 2].copy_from_slice(&total);
    report
}

fn detail<'a>(task: &'a PeripheralTask, label: &str) -> Option<&'a str> {
    task.info.details.iter().find(|(l, _)| l == label).map(|(_, v)| v.as_str())
}

/// The change is refused for good by the mouse's page, and nothing but reads went out.
fn stays_read_only(task: &mut PeripheralTask, mouse: &Mouse) {
    assert!(!task.info.editable, "{:?}", task.info);
    let mut wanted = task.info.settings.clone();
    wanted.polling_hz = Some(500);
    assert!(task.change(&wanted, false, None).is_err());
    assert!(mouse.writes().is_empty(), "{:02x?}", mouse.writes());
}

#[test]
fn dpi_values_are_stored_as_recorded() {
    // Each as the official software wrote it in the recordings: byte, flag, bit of the masks.
    let recorded: [(u16, u8, u8, bool); 21] = [
        (50, 1, 0, false),
        (300, 6, 0, false),
        (350, 8, 0, false),
        (400, 9, 0, false),
        (800, 18, 0, false),
        (850, 19, 0, false),
        (1600, 37, 0, false),
        (2850, 67, 0, false),
        (5000, 117, 0, false),
        (9950, 234, 0, false),
        (10000, 235, 0, false),
        (10100, 118, 1, false),
        (10800, 127, 1, false),
        (12000, 141, 1, false),
        (12100, 142, 0, true),
        (12500, 147, 0, true),
        (17600, 207, 0, true),
        (20000, 235, 0, true),
        (20200, 118, 1, true),
        (21600, 127, 1, true),
        (22000, 129, 1, true),
    ];
    for (dpi, byte, flag, high) in recorded {
        assert_eq!(encode_dpi(dpi), Some((byte, flag, high)), "{dpi}");
        assert_eq!(decode_dpi((byte, flag, high)), Some(dpi), "{dpi}");
    }
    for dpi in [0, 49, 75, 10_050, 12_150, 20_100, 20_300, 22_200, 25_000] {
        assert_eq!(encode_dpi(dpi), None, "{dpi}");
    }
    assert_eq!(decode_dpi((7, 0, false)), None);
}

#[test]
fn reads_what_a_real_mouse_answered_and_sends_only_reads() {
    let mouse = Mouse::new();
    let task = mouse.start(RECEIVER, "read");
    let info = &task.info;
    assert!(info.problem.is_none() && info.editable && info.changes_stay && !info.can_save, "{info:?}");
    assert_eq!((info.brand.as_str(), info.model.as_str()), ("Attack Shark", "X11"));
    assert_eq!((info.active_profile, info.profiles, info.active_dpi), (Some(2), 5, Some(2)));
    assert_eq!(info.battery.map(|b| (b.level, b.charging)), Some((74, false)));
    let s = &info.settings;
    assert_eq!(s.dpi_levels, [800, 1600, 2400, 3200, 5000, 22000]);
    assert_eq!(s.polling_hz, Some(1000));
    let options: Vec<(&str, u16)> = s.options.iter().map(|(k, v)| (k.as_str(), *v)).collect();
    assert_eq!(
        options,
        [(ANGLE_SNAPPING, 0), (DEBOUNCE, 8), (STAGE_LIGHT, 2), (BRIGHTNESS, 8), (SPEED, 3), (RIPPLE_CONTROL, 1),]
    );
    assert_eq!((s.leds[0].mode, s.leds[0].color), (0, Rgb::new(0, 255, 0)));
    assert_eq!(s.leds.len(), 7, "the light and the six enabled levels");
    assert_eq!((s.leds[1].color, s.leds[3].color), (Rgb::new(255, 0, 0), Rgb::new(0, 0, 255)));
    assert_eq!((detail(&task, "Sleep after"), detail(&task, "Deep sleep after")), (Some("0.5 min"), Some("10 min")));
    let actions: Vec<&str> = info.buttons.iter().map(|b| b.action.as_str()).collect();
    assert_eq!(
        actions,
        ["Left click", "Right click", "Middle click", "Next DPI level", "Forward", "Back", "Scroll up", "Scroll down"]
    );
    assert!(mouse.writes().is_empty());
    let read = mouse.with(|s| s.read.clone());
    assert!(read.iter().all(|id| *id == PERMISSION || REPORTS.iter().any(|(r, ..)| r == id)), "{read:02x?}");
}

#[test]
fn the_mouse_is_not_asked_again_until_something_changes() {
    let mouse = Mouse::new();
    let mut task = mouse.start(RECEIVER, "quiet");
    let asked = mouse.sent();
    let transcript = task.info.transcript.clone();
    mouse.with(|s| s.events.push_back(vec![3, X11, 0x40, 3, 80]));
    let info = task.info().unwrap();
    assert_eq!(mouse.sent(), asked, "only what the mouse sent was taken");
    assert_eq!(info.battery.map(|b| (b.level, b.charging)), Some((80, true)));
    assert_eq!(info.settings.dpi_levels.len(), 6);
    assert!(info.raw.iter().any(|l| l.contains("04 38 02")), "a test report still shows what was read: {:?}", info.raw);
    assert!(info.transcript.len() >= transcript.len());

    // The DPI button: the level in use is read again.
    mouse.with(|s| {
        s.reports.insert(DPI, summed(DPI_READ.to_vec(), |r| r[24] = 4));
        s.events.push_back(vec![3, X11, STAGE_EVENT, 4, 0]);
    });
    assert_eq!(task.info().unwrap().active_dpi, Some(4));
    assert!(mouse.sent() > asked);
}

#[test]
fn nothing_is_sent_through_the_receiver_until_the_mouse_says_what_it_is() {
    let mouse = Mouse::new();
    mouse.with(|s| s.events.clear());
    // An event no source explains does not count.
    mouse.with(|s| s.events.push_back(vec![3, X11, 0xFE, 0xFF, 0]));
    let mut task = mouse.start(RECEIVER, "waiting");
    assert_eq!(task.info.model, UNNAMED);
    assert!(detail(&task, "Status").is_some_and(|s| s.contains("move it")));
    assert!(task.info.problem.is_none());
    stays_read_only(&mut task, &mouse);
    assert_eq!(mouse.sent(), 0);

    mouse.with(|s| s.events.push_back(BATTERY.to_vec()));
    let info = task.info().unwrap();
    assert_eq!((info.model.as_str(), info.editable), ("X11", true));
    assert_eq!(info.settings.dpi_levels.len(), 6);
}

#[test]
fn another_mouse_behind_the_same_receiver_is_left_alone() {
    let mouse = Mouse::new();
    mouse.with(|s| s.events = VecDeque::from([vec![3, 0x10, 0x40, 1, 50]]));
    let mut task = mouse.start(RECEIVER, "other");
    assert_eq!(task.info.model, UNNAMED);
    assert!(task.info.problem.as_deref().is_some_and(|p| p.contains("model 10")), "{:?}", task.info.problem);
    stays_read_only(&mut task, &mouse);
    assert_eq!(mouse.sent(), 0);
}

#[test]
fn an_interface_that_does_not_look_like_the_x11_is_sent_nothing() {
    let typing = format!("{WIRELESS} 05 01 09 06 a1 01 05 07 19 e0 29 e7 15 00 25 01 75 01 95 08 81 02 c0");
    let cases = [
        WIRELESS.replace("85 0c 95 09 b1 01", ""),
        WIRELESS.replace("85 a0 95 07", "85 a1 95 07"),
        WIRELESS.replace("85 04 95 37", "85 04 95 33"),
        typing,
        "05 0b 09 00".into(),
    ];
    for descriptor in cases {
        let mouse = Mouse::new();
        mouse.with(|s| s.descriptor = bytes(&descriptor));
        let mut task = mouse.start(RECEIVER, "descriptor");
        assert!(task.info.problem.as_deref().is_some_and(|p| p.contains("nothing was sent")), "{descriptor}");
        stays_read_only(&mut task, &mouse);
        assert_eq!(mouse.sent(), 0);
    }
}

/// One of the two collections Windows opens by themselves: only one of them has input reports.
struct Collection {
    mouse: Mouse,
    events: bool,
    descriptor: Option<&'static str>,
}

impl Hid for Collection {
    fn write(&self, data: &[u8]) -> Result<usize> {
        self.mouse.write(data)
    }
    fn read_timeout(&self, buf: &mut [u8], timeout_ms: i32) -> Result<usize> {
        assert!(self.events, "the collection of the settings has no input report");
        self.mouse.read_timeout(buf, timeout_ms)
    }
    fn send_feature(&self, data: &[u8]) -> Result<()> {
        assert!(!self.events, "the collection of the events has no feature report");
        self.mouse.send_feature(data)
    }
    fn get_feature(&self, buf: &mut [u8]) -> Result<usize> {
        assert!(!self.events, "the collection of the events has no feature report");
        self.mouse.get_feature(buf)
    }
    fn report_descriptor(&self, buf: &mut [u8]) -> Result<usize> {
        let descriptor = bytes(self.descriptor.ok_or_else(|| refused("not rebuilt"))?);
        buf[..descriptor.len()].copy_from_slice(&descriptor);
        Ok(descriptor.len())
    }
}

#[test]
fn on_windows_the_two_collections_are_used_and_a_descriptor_without_reports_is_enough() {
    let open = |descriptor, second: bool, name: &str| {
        let mouse = Mouse::new();
        let collection = |events| Box::new(Collection { mouse: mouse.clone(), events, descriptor }) as Box<dyn Hid>;
        let model = find(VENDOR, RECEIVER).unwrap();
        let short = second.then(|| collection(true));
        let task = start_for_replay(collection(false), short, model, RECEIVER, folder(name)).map_err(|e| e.to_string());
        (mouse, task)
    };
    // As Windows gives it: constant data is not in it. Or not at all.
    for descriptor in [Some("05 0b 09 00 a1 01 c0"), None] {
        let (mouse, task) = open(descriptor, true, "windows");
        let mut task = task.unwrap();
        assert!(task.info.problem.is_none() && task.info.editable, "{:?}", task.info);
        let mut wanted = task.info.settings.clone();
        wanted.polling_hz = Some(500);
        task.change(&wanted, false, None).unwrap();
        assert_eq!(mouse.writes(), [vec![6, 9, 2, 2, 253, 0, 0, 0, 0]]);
        let _ = std::fs::remove_dir_all(task.backups());
    }
    // Without the collection of the events nothing says which mouse it is; other reports are another device.
    let (mouse, task) = open(Some("05 0b 09 00 a1 01 c0"), false, "windows-one");
    assert!(task.unwrap().info.problem.is_some());
    assert_eq!(mouse.sent(), 0);
    let other = "05 0b 09 00 a1 01 85 04 75 08 95 10 b1 02 c0";
    let (mouse, task) = open(Some(other), true, "windows-other");
    assert!(task.unwrap().info.problem.is_some());
    assert_eq!(mouse.sent(), 0);
}

#[test]
fn a_change_sends_only_the_reports_that_change_and_is_undone_unless_kept() {
    let mouse = Mouse::new();
    let mut task = mouse.start(RECEIVER, "change");
    let mut wanted = task.info.settings.clone();
    wanted.dpi_levels[0] = 12_500;
    wanted.dpi_levels[5] = 400;
    wanted.leds[2].color = Rgb::new(1, 2, 3);
    wanted.options.insert(ANGLE_SNAPPING.into(), 1);
    task.change(&wanted, false, Some(2)).unwrap();
    let expected = summed(DPI_READ.to_vec(), |r| {
        r[3] = 1;
        (r[6], r[7]) = (0x01, 0x01);
        (r[8], r[13]) = (147, 9);
        r[21] = 0;
        r[28..31].copy_from_slice(&[1, 2, 3]);
    });
    assert_eq!(mouse.writes(), [expected]);
    assert_eq!(task.info.settings, wanted);

    task.expire_undo();
    task.tick().unwrap();
    assert_eq!(mouse.report(DPI), DPI_READ, "every byte is back, the sum too");
    assert_eq!(mouse.writes().len(), 2);
    let _ = std::fs::remove_dir_all(task.backups());
}

#[test]
fn lighting_debounce_and_polling_go_in_their_own_reports_and_leave_the_timers() {
    let mouse = Mouse::new();
    let mut task = mouse.start(RECEIVER, "lighting");
    let mut wanted = task.info.settings.clone();
    wanted.leds[0] = Led { mode: 2, brightness: None, color: Rgb::new(0x10, 0x20, 0x30) };
    wanted.options.insert(SPEED.into(), 5);
    wanted.options.insert(BRIGHTNESS.into(), 3);
    wanted.options.insert(DEBOUNCE.into(), 50);
    wanted.polling_hz = Some(125);
    task.change(&wanted, false, Some(2)).unwrap();
    let preferences = summed(PREFERENCES_READ.to_vec(), |r| {
        // Speed 5 is stored as 1; the high half of byte 5 is the deep sleep.
        r[3..11].copy_from_slice(&[0x20, 0x01, 0xA3, 0x10, 0x20, 0x30, 1, 25]);
    });
    assert_eq!(mouse.writes(), [preferences, vec![6, 9, 2, 8, 247, 0, 0, 0, 0]]);
    assert_eq!(detail(&task, "Deep sleep after"), Some("10 min"));
    let _ = std::fs::remove_dir_all(task.backups());
}

#[test]
fn values_the_mouse_does_not_take_are_rounded_down_or_refused() {
    let mouse = Mouse::new();
    let mut task = mouse.start(RECEIVER, "values");
    for dpi in [0, 75, 22_050, 25_000] {
        let mut wanted = task.info.settings.clone();
        wanted.dpi_levels[0] = dpi;
        assert!(task.change(&wanted, false, None).is_err(), "{dpi}");
    }
    for (id, value) in [(DEBOUNCE, 5), (DEBOUNCE, 52), (BRIGHTNESS, 9), (SPEED, 0), (STAGE_LIGHT, 3)] {
        let mut wanted = task.info.settings.clone();
        wanted.options.insert(id.into(), value);
        assert!(task.change(&wanted, false, None).is_err(), "{id} {value}");
    }
    let mut wanted = task.info.settings.clone();
    wanted.leds[0].mode = 7;
    assert!(task.change(&wanted, false, None).is_err());
    assert!(mouse.writes().is_empty());

    let mut wanted = task.info.settings.clone();
    wanted.dpi_levels[..3].copy_from_slice(&[10_050, 20_100, 21_950]);
    let info = task.change(&wanted, false, None).unwrap();
    assert_eq!(info.settings.dpi_levels[..3], [10_000, 20_000, 21_800]);
    let _ = std::fs::remove_dir_all(task.backups());
}

#[test]
fn a_lost_answer_is_settled_by_reading_back_and_a_refusal_is_an_error() {
    let mouse = Mouse::new();
    let mut task = mouse.start(RECEIVER, "answers");
    let mut wanted = task.info.settings.clone();
    wanted.polling_hz = Some(500);
    mouse.with(|s| s.answers = None);
    task.change(&wanted, false, None).unwrap();
    assert_eq!(mouse.writes().len(), 1, "it was there: not sent again");
    task.keep_changes();

    mouse.with(|s| s.answers = Some(1));
    wanted.polling_hz = Some(250);
    let error = task.change(&wanted, false, None).unwrap_err().to_string();
    assert!(error.contains("refused") && error.contains("put back"), "{error}");

    // Answered as good and not kept: the read-back says so.
    mouse.with(|s| (s.answers, s.ignores) = (Some(0), true));
    let error = task.change(&wanted, false, None).unwrap_err().to_string();
    assert!(error.contains("reads back"), "{error}");
    let _ = std::fs::remove_dir_all(task.backups());
}

#[test]
fn what_another_program_changed_since_is_kept_by_a_change_and_by_its_undo() {
    let mouse = Mouse::new();
    let mut task = mouse.start(RECEIVER, "elsewhere");
    // The sleep timer, which PeriHub does not change, goes in the same report as the lighting.
    let timer = |minutes: u8| summed(PREFERENCES_READ.to_vec(), |r| r[9] = minutes * 2);
    mouse.with(|s| s.reports.insert(PREFERENCES, timer(5)));
    let mut wanted = task.info.settings.clone();
    wanted.leds[0].mode = 1;
    task.change(&wanted, false, None).unwrap();
    assert_eq!(mouse.report(PREFERENCES)[9], 10);
    mouse.with(|s| {
        let changed = summed(s.reports[&PREFERENCES].clone(), |r| r[9] = 14);
        s.reports.insert(PREFERENCES, changed);
    });
    task.expire_undo();
    task.tick().unwrap();
    assert_eq!(mouse.report(PREFERENCES), timer(7));
    let _ = std::fs::remove_dir_all(task.backups());
}

#[test]
fn on_the_cable_reports_have_their_own_lengths_and_a_stalled_write_goes_again() {
    let mouse = Mouse::wired();
    let mut task = mouse.start(CABLE, "cable");
    assert!(task.info.problem.is_none() && task.info.editable, "{:?}", task.info);
    assert_eq!(task.info.model, "X11");
    assert!(task.info.limits.polling_hz.is_empty());
    let mut wanted = task.info.settings.clone();
    wanted.polling_hz = Some(500);
    assert!(task.change(&wanted, false, None).is_err(), "not on the cable");
    assert!(mouse.writes().is_empty());

    mouse.with(|s| s.stalls = 1);
    let mut wanted = task.info.settings.clone();
    wanted.dpi_levels[0] = 1000;
    wanted.options.insert(BRIGHTNESS.into(), 1);
    task.change(&wanted, false, None).unwrap();
    let writes = mouse.writes();
    assert_eq!(
        writes.iter().map(|r| (r[0], r[1], r.len())).collect::<Vec<_>>(),
        [(4, 56, 52), (4, 56, 52), (5, 15, 13)]
    );
    assert_eq!(writes[0], writes[1]);
    let _ = std::fs::remove_dir_all(task.backups());
}

#[test]
fn a_mouse_asleep_is_not_asked_over_and_over() {
    let mouse = Mouse::new();
    mouse.with(|s| s.asleep = true);
    let mut task = mouse.start(RECEIVER, "asleep");
    assert!(detail(&task, "Status").is_some() && task.info.problem.is_none());
    let asked = mouse.sent();
    assert_eq!(asked, 1, "one request, then only its permission is looked at");
    task.info().unwrap();
    assert_eq!(mouse.sent(), asked, "not before the mouse says something");
    assert!(!mouse.with(|s| s.read.clone()).iter().any(|&id| id != PERMISSION));
    mouse.with(|s| {
        s.asleep = false;
        s.events.push_back(BATTERY.to_vec());
    });
    assert!(task.info().unwrap().editable);
}

#[test]
fn a_change_left_pending_is_undone_once_the_mouse_wakes_up() {
    let folder = folder("pending");
    let mouse = Mouse::new();
    let mut task = mouse.open(RECEIVER, folder.clone()).unwrap();
    let mut wanted = task.info.settings.clone();
    wanted.dpi_levels[0] = 400;
    task.change(&wanted, false, None).unwrap();
    drop(task);

    // PeriHub starts again while the mouse is still.
    mouse.with(|s| s.events.clear());
    let mut task = mouse.open(RECEIVER, folder.clone()).unwrap();
    assert!(task.info.pending_undo && !task.info.editable);
    task.tick().unwrap();
    assert_eq!(mouse.report(DPI)[8], 9);
    mouse.with(|s| s.events.push_back(BATTERY.to_vec()));
    task.info().unwrap();
    task.tick().unwrap();
    assert_eq!(mouse.report(DPI), DPI_READ);
    assert!(!task.undo_pending() && !task.info.pending_undo);
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn wrong_answers_leave_the_mouse_read_only() {
    let cases: [(&str, u8, Vec<u8>); 9] = [
        ("DPI sum", DPI, {
            let mut r = DPI_READ.to_vec();
            r[51] += 1;
            r
        }),
        ("another profile", DPI, {
            let mut r = DPI_READ.to_vec();
            r[2] = 1;
            r
        }),
        ("no level enabled", DPI, summed(DPI_READ.to_vec(), |r| r[5] = 0)),
        ("masks that differ", DPI, summed(DPI_READ.to_vec(), |r| r[7] = 1)),
        ("preferences sum", PREFERENCES, {
            let mut r = PREFERENCES_READ.to_vec();
            r[12] += 1;
            r
        }),
        ("brightness 0", PREFERENCES, summed(PREFERENCES_READ.to_vec(), |r| r[5] &= 0xF0)),
        ("polling pair", POLLING, vec![6, 9, 2, 1, 1, 0, 0, 0, 0]),
        ("polling rate", POLLING, vec![6, 9, 2, 16, 239, 0, 0, 0, 0]),
        ("profile pair", PROFILE, vec![12, 10, 2, 2, 5, 250, 0, 0, 0, 0]),
    ];
    for (name, id, report) in cases {
        let mouse = Mouse::new();
        mouse.with(|s| s.reports.insert(id, report));
        let mut task = mouse.start(RECEIVER, "wrong");
        assert!(task.info.problem.as_deref().is_some_and(|p| p.starts_with("unexpected")), "{name}: {:?}", task.info);
        assert!(task.info.settings == Settings::default(), "{name}");
        stays_read_only(&mut task, &mouse);
    }
}

#[test]
fn a_dpi_value_nobody_recorded_only_closes_the_dpi() {
    let mouse = Mouse::new();
    let odd = summed(DPI_READ.to_vec(), |r| r[13] = 146);
    mouse.with(|s| s.reports.insert(DPI, odd.clone()));
    let mut task = mouse.start(RECEIVER, "odd-dpi");
    assert!(task.info.settings.dpi_levels.is_empty() && task.info.limits.dpi.is_none());
    assert!(detail(&task, "DPI levels").is_some_and(|d| d.contains("not known")));
    let mut wanted = task.info.settings.clone();
    wanted.options.insert(RIPPLE_CONTROL.into(), 0);
    task.change(&wanted, false, None).unwrap();
    assert_eq!(mouse.report(DPI), summed(odd, |r| r[4] = 0));
    let _ = std::fs::remove_dir_all(task.backups());
}

#[test]
fn the_profile_is_read_in_both_documented_places() {
    assert_eq!(profiles_of(PROFILE_READ), Some((2, 5)));
    assert_eq!(profiles_of(&[12, 10, 1, 4, 0xFB, 5, 0xFA, 0, 0, 0]), Some((4, 5)));
    assert_eq!(profiles_of(&[12, 10, 6, 0xF9, 5, 0xFA, 0, 0, 0, 0]), None);
    assert_eq!(profiles_of(&[12, 10, 0, 0, 0, 0, 0, 0, 0, 0]), None);
}

#[test]
fn only_the_listed_reports_can_be_sent() {
    let mouse = Mouse::new();
    let mut io = Io::new(Box::new(mouse.clone()), AttackShark::new().commands(), true);
    for id in 1..=0xFFu8 {
        let mut permission = [PERMISSION, id, 8, 0, 1, 0, 0, 0];
        permission[2] = REPORTS.iter().find(|(r, ..)| *r == id).map_or(8, |(_, len, _)| *len);
        let read = REPORTS.iter().any(|(r, ..)| *r == id);
        assert_eq!(io.check(&permission).is_ok(), read, "{id:02x}");
        let write = io.check(&[id, permission[2], 1, 0]).is_ok();
        assert_eq!(write, matches!(id, DPI | PREFERENCES | POLLING), "{id:02x}");
    }
    for report in [vec![0x10; 8], vec![0x0B, 8, 0, 0], vec![BUTTONS, 59, 2], vec![PROFILE, 10, 1, 0xFE, 5, 0xFA]] {
        assert!(io.send_numbered(&report).is_err());
    }
    assert_eq!(mouse.sent(), 0);
}

#[test]
fn the_mouse_is_not_opened_on_linux() {
    assert!([RECEIVER, CABLE].iter().all(|&id| !opened_on_linux(find(VENDOR, id).unwrap())));
}
