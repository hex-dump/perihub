use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};

use super::super::task::{PeripheralTask, start_for_test};
use super::super::{Hid, find, opened_on_linux};
use super::*;

/// What the L7 Pro+ of the recording answered through its receiver (`16-dongle-connect.json`,
/// `17-wireless-1000hz.json`), as it came: every byte after the report number inverted.
const RECORDED_RECEIVER: &str = "11 fc fe ac ad df ef fe ff ff ff ff ff ff ff ff ff ff ff ff ff";
const RECORDED_MOUSE: &str = "11 f9 c8 c7 ea bf df fa fa ff f6 9b ff 9b ff ff ff ff ff ff ff";
const RECORDED_MOUSE_FIRMWARE: &str = "11 fb f7 ca d1 cc cd d1 ca d1 cf ff ff ff ff ff ff ff ff ff ff";
const RECORDED_RECEIVER_FIRMWARE: &str = "11 fb f8 ca d1 c8 d1 c9 d1 cf ff ff ff ff ff ff ff ff ff ff ff";
const RECORDED_SETTINGS: &str = "12 98 ff df df ff df fc df fc bf f9 7f f3 ff e6 6f 9a fe 7e ff fd ff ff ff ff ef ff ff ff \
     df ff ff ff cf ff ff ff bf ff ff ff af ff ff ff ff ff ff ff ff ff 7f df fc df fc bf f9 7f f3 ff e6 6f 9a";
/// What the receiver of issue #175 had in report 11 when nothing had been asked: its USB name.
const UNASKED: &str = "28 fc b2 ff bc ff b7 ff b0 ff ac ff ba ff df ff be ff c8 ff df";

fn bytes(text: &str) -> Vec<u8> {
    text.split_whitespace().map(|b| u8::from_str_radix(b, 16).unwrap()).collect()
}

#[derive(Default)]
struct State {
    /// The answer to each request, by its command and parameter. Without one the request gets no `e5`.
    answers: HashMap<(u8, u8), Vec<u8>>,
    /// Reports waiting to be read.
    pending: VecDeque<Vec<u8>>,
    buffer: Vec<u8>,
    sent: Vec<Vec<u8>>,
    refuses: bool,
}

#[derive(Clone)]
struct Receiver(Arc<Mutex<State>>);

impl Receiver {
    /// The receiver of issue #175 as it should answer, if it speaks the recorded protocol: its own id in the first
    /// answer, the rest as recorded.
    fn new() -> Self {
        let mut own = bytes(RECORDED_RECEIVER);
        own[3..7].copy_from_slice(&[!0x37, !0x38, !0x0B, !0x10]);
        let answers = HashMap::from([
            ((GET_RECEIVER, 0), own),
            ((GET_MOUSE, 0), bytes(RECORDED_MOUSE)),
            ((GET_FIRMWARE, 0), bytes(RECORDED_MOUSE_FIRMWARE)),
            ((GET_FIRMWARE, OF_RECEIVER), bytes(RECORDED_RECEIVER_FIRMWARE)),
            ((GET_SETTINGS, 0), bytes(RECORDED_SETTINGS)),
        ]);
        Receiver(Arc::new(Mutex::new(State { answers, buffer: bytes(UNASKED), ..Default::default() })))
    }

    fn with(self, command: (u8, u8), change: impl FnOnce(&mut Vec<u8>)) -> Self {
        change(self.0.lock().unwrap().answers.get_mut(&command).unwrap());
        self
    }

    fn silent(self, command: (u8, u8)) -> Self {
        self.0.lock().unwrap().answers.remove(&command);
        self
    }

    fn start(&self, name: &str) -> PeripheralTask {
        let folder = std::env::temp_dir().join(format!("perihub-test-mchose-{name}-{}", std::process::id()));
        let model = find(VENDOR, PRODUCT).unwrap();
        start_for_test(Box::new(self.clone()), model, PRODUCT, true, folder).unwrap()
    }

    /// The commands sent, each once, in order.
    fn asked(&self) -> Vec<(u8, u8)> {
        let mut list: Vec<(u8, u8)> = self.0.lock().unwrap().sent.iter().map(|r| (!r[1], !r[2])).collect();
        list.dedup();
        list
    }
}

impl Hid for Receiver {
    fn write(&self, data: &[u8]) -> Result<usize> {
        panic!("no output report is ever sent: {data:02x?}")
    }
    fn read_timeout(&self, buf: &mut [u8], timeout_ms: i32) -> Result<usize> {
        match self.0.lock().unwrap().pending.pop_front() {
            Some(r) => {
                buf[..r.len()].copy_from_slice(&r);
                Ok(r.len())
            }
            None => {
                std::thread::sleep(Duration::from_millis(timeout_ms.clamp(0, 20) as u64));
                Ok(0)
            }
        }
    }
    fn send_feature(&self, data: &[u8]) -> Result<()> {
        let mut state = self.0.lock().unwrap();
        state.sent.push(data.to_vec());
        if state.refuses {
            return Err(Error::Hid(hidapi::HidError::HidApiError { message: "refused".into() }));
        }
        if let Some(answer) = state.answers.get(&(!data[1], !data[2])).cloned() {
            state.buffer = answer;
            // The mouse's own report comes first, as when its DPI button is pressed (`24-dpi-button-cycle.json`).
            state.pending.push_back(bytes("13 1d fe fe ff 9b fd fd fc d8 b3 c8 df af 8d 90 d4 ff ff ff ff"));
            let mut ready = vec![0xFF; SHORT];
            ready[..3].copy_from_slice(&[READY[0], READY[1], data[1]]);
            state.pending.push_back(ready);
        }
        Ok(())
    }
    fn get_feature(&self, buf: &mut [u8]) -> Result<usize> {
        let answer = self.0.lock().unwrap().buffer.clone();
        let n = answer.len().min(buf.len());
        buf[..n].copy_from_slice(&answer[..n]);
        Ok(n)
    }
}

const ALL: [(u8, u8); 5] =
    [(GET_RECEIVER, 0), (GET_MOUSE, 0), (GET_FIRMWARE, 0), (GET_FIRMWARE, OF_RECEIVER), (GET_SETTINGS, 0)];

fn detail<'a>(task: &'a PeripheralTask, label: &str) -> Option<&'a str> {
    task.info.details.iter().find(|(l, _)| l == label).map(|(_, v)| v.as_str())
}

/// Nothing read is shown, and the page says why.
fn shows_nothing(task: &PeripheralTask, why: &str) {
    let info = &task.info;
    assert!(info.problem.as_deref().is_some_and(|p| p.contains(why)), "{:?}", info.problem);
    assert!(info.details.is_empty() && info.firmware.is_none() && info.battery.is_none(), "{info:?}");
    assert!(info.settings == Settings::default() && !info.editable);
}

#[test]
fn the_requests_are_the_recorded_ones() {
    let padded = |start: &str, length: usize| {
        let mut r = bytes(start);
        r.resize(length, 0xFF);
        r
    };
    assert_eq!(READ_RECEIVER.to_vec(), padded("11 fc", 21));
    assert_eq!(READ_MOUSE.to_vec(), padded("11 f9", 21));
    assert_eq!(READ_MOUSE_FIRMWARE.to_vec(), padded("11 fb", 21));
    assert_eq!(READ_RECEIVER_FIRMWARE.to_vec(), padded("11 fb 55", 21));
    assert_eq!(READ_SETTINGS.to_vec(), padded("12 98", 65));
}

#[test]
fn the_mouse_is_identified_and_its_settings_only_go_in_the_report() {
    let receiver = Receiver::new();
    let task = receiver.start("good");
    let info = &task.info;
    assert_eq!(info.problem, None);
    assert_eq!(info.firmware.as_deref(), Some("5.32.5.0"));
    assert_eq!(detail(&task, "Mouse id"), Some("3837:4015"));
    assert_eq!(detail(&task, "Receiver firmware"), Some("5.7.6.0"));
    assert!(detail(&task, "Settings").unwrap().contains("not shown"));
    assert!(info.settings == Settings::default(), "no DPI or polling rate is shown");
    assert!(info.battery.is_none() && info.active_dpi.is_none() && info.active_profile.is_none());
    assert!(!info.editable && info.limits == Default::default(), "nothing may be changed");
    let settings = hex(&bytes(RECORDED_SETTINGS));
    assert!(info.raw.iter().any(|l| l.contains(&settings)), "the whole answer is in the report: {:?}", info.raw);
    assert_eq!(receiver.asked(), ALL);
    for sent in &receiver.0.lock().unwrap().sent {
        assert!(COMMANDS.iter().any(|c| c.prefix == &sent[..]), "{sent:02x?}");
    }
}

#[test]
fn a_receiver_that_does_not_name_itself_is_asked_nothing_else() {
    // The recorded receiver's own id, 5253:1020, is not the id this one has on USB.
    let other = Receiver::new().with((GET_RECEIVER, 0), |a| *a = bytes(RECORDED_RECEIVER));
    shows_nothing(&other.start("other-id"), "unexpected answer: the receiver's id");
    assert_eq!(other.asked(), [(GET_RECEIVER, 0)]);
}

#[test]
fn answers_of_another_shape_show_nothing() {
    // Too short.
    let short = Receiver::new().with((GET_RECEIVER, 0), |a| a.truncate(20));
    shows_nothing(&short.start("short"), "unexpected answer: 20 bytes");
    assert_eq!(short.asked(), [(GET_RECEIVER, 0)]);
    // What the receiver holds when it was not asked, its USB name: neither the report number nor the command.
    let name = Receiver::new().with((GET_RECEIVER, 0), |a| *a = bytes(UNASKED));
    shows_nothing(&name.start("usb-name"), "unexpected answer: 21 bytes for command 03");
    // Another command's answer.
    let command = Receiver::new().with((GET_MOUSE, 0), |a| a[1] = !GET_FIRMWARE);
    shows_nothing(&command.start("command"), "unexpected answer: 21 bytes for command 06");
    assert_eq!(command.asked(), ALL[..2]);
    // A mouse of another vendor.
    let vendor = Receiver::new().with((GET_MOUSE, 0), |a| a[2] = 0);
    shows_nothing(&vendor.start("vendor"), "unexpected answer: the mouse's id");
    assert_eq!(vendor.asked(), ALL[..2]);
    // A version that is not one.
    for (name, at, value) in [("letter", 4, !b'x'), ("length", 2, !7), ("too-long", 2, !200)] {
        let version = Receiver::new().with((GET_FIRMWARE, 0), |a| a[at] = value);
        shows_nothing(&version.start(name), "unexpected answer: firmware");
        assert_eq!(version.asked(), ALL[..3], "{name}: the settings are not asked for");
    }
}

#[test]
fn a_mouse_that_is_off_leaves_a_page_that_says_so() {
    let nobody = Receiver::new().silent((GET_RECEIVER, 0));
    let task = nobody.start("silent");
    assert!(detail(&task, "Status").unwrap().starts_with("no answer yet"));
    assert_eq!((task.info.problem.as_deref(), nobody.asked()), (None, vec![(GET_RECEIVER, 0)]));

    let off = Receiver::new().silent((GET_MOUSE, 0));
    assert!(detail(&off.start("off"), "Status").unwrap().starts_with("no answer yet"));
    assert_eq!(off.asked(), ALL[..2]);

    // Only zeros after the command, as the receiver of the A7 Ultra answers.
    let zeros = Receiver::new().with((GET_MOUSE, 0), |a| a[2..].fill(0xFF));
    assert!(detail(&zeros.start("zeros"), "Status").unwrap().starts_with("no answer yet"));
    assert_eq!(zeros.asked(), ALL[..2]);
}

#[test]
fn what_is_missing_after_the_id_is_left_out() {
    let receiver = Receiver::new()
        .with((GET_FIRMWARE, 0), |a| a[2..].fill(0xFF))
        .silent((GET_FIRMWARE, OF_RECEIVER))
        .silent((GET_SETTINGS, 0));
    let task = receiver.start("partial");
    assert_eq!(task.info.problem, None);
    assert_eq!(detail(&task, "Mouse id"), Some("3837:4015"));
    assert_eq!((task.info.firmware.as_deref(), detail(&task, "Receiver firmware")), (None, None));
    assert_eq!(detail(&task, "Settings"), Some("no answer"));
}

#[test]
fn a_receiver_that_refuses_the_request_says_so() {
    let receiver = Receiver::new();
    receiver.0.lock().unwrap().refuses = true;
    shows_nothing(&receiver.start("refused"), "the receiver refused a read");
    assert_eq!(receiver.asked(), [(GET_RECEIVER, 0)]);
}

#[test]
fn nothing_but_the_five_reads_can_be_sent() {
    let receiver = Receiver::new();
    let mut io = Io::new(Box::new(receiver.clone()), COMMANDS.to_vec(), true);
    // The recording's writes (DPI, polling rate, lift-off, debounce, profile), the profile names, a read with another
    // parameter, a request that was not inverted, and reports of the firmware updater.
    for (report, command, parameter) in
        [(0x12, 0x40, 0), (0x11, 0x41, 2), (0x11, 0x42, 1), (0x11, 0x43, 1), (0x11, 0x58, 1), (0x12, 0x68, 0)]
    {
        assert!(io.send_numbered(&request::<SHORT>(report, command, parameter)).is_err(), "{command:02x}");
    }
    assert!(io.send_numbered(&request::<SHORT>(0x11, GET_MOUSE, 1)).is_err());
    assert!(io.send_numbered(&request::<SHORT>(0x2A, GET_MOUSE, 0)).is_err());
    let mut plain = [0u8; SHORT];
    plain[..2].copy_from_slice(&[0x11, GET_MOUSE]);
    assert!(io.send_numbered(&plain).is_err());
    let mut tail = READ_MOUSE;
    tail[20] = 0;
    assert!(io.send_numbered(&tail).is_err(), "each request is listed to its last byte");
    assert!(receiver.0.lock().unwrap().sent.is_empty());
    assert!(COMMANDS.iter().all(|c| c.effect == Effect::Read));
}

#[test]
fn the_firmware_updater_is_never_the_collection_opened() {
    let model = find(VENDOR, PRODUCT).unwrap();
    // It shares interface 2 with the updater (ff0b): no interface is named, so only the usage page finds it.
    assert_eq!((model.usage_page, model.interface), (Some(0xFF01), None));
    assert!(!opened_on_linux(model), "one hidraw node holds both collections");
}
