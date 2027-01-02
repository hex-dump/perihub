//! Keyboards on a SinoWealth controller with the USB id `258a:010c` (issue #558), shared across several brands and
//! models (Kreo Swarm, AULA F75/F99/F87 Pro, LEOBOG Hi75C Pro, Redragon K686 Eisa Pro and others).
//!
//! Written from `docs/protocols/sinowealth-keyboard-10c.md` alone (facts from OpenRGB commit `be4e3c0`,
//! GPL-2.0-or-later, and aula-rgb-controller commit `3d73b1b`, GPL-3.0, no code copied, plus issues #558 and #610).
//!
//! PeriHub is strictly read-only on this keyboard: it sends only the identification request on feature report `0x06`
//! (`Effect::Read`) and reads back the 14-byte answer (or 520-byte padded answer) to show the model id byte at index
//! `13`. The streaming direct lighting write documented in OpenRGB has no read-back and is not implemented or listed in
//! `commands()`.
//!
//! On Linux these keyboards are not opened: interface 1 also carries what is typed (report id `04`, see
//! `peripheral::opened_on_linux`).

use std::time::Duration;

use super::task::Driver;
use super::{Command, Effect, Io, Kind, Model, Protocol, Reading, Settings};
use crate::error::{Error, Result};

/// The vendor collections are on interface 1, usage page `0xFF00`, usage `0x0001`.
const INTERFACE: i32 = 1;
const USAGE_PAGE: u16 = 0xFF00;
const USAGE: u16 = 0x0001;

/// Feature report used for identification, and its length including the report id byte.
const REPORT_ID: u8 = 0x06;
const LENGTH: usize = 520;
/// Identification response length returned by `GET_REPORT` on Windows and in USB captures:
/// the 8-byte header followed by the 6-byte payload requested by byte 6 (`0x06`).
const RESPONSE_LENGTH: usize = 14;

/// Read-only identification request prefix (followed by zeros up to `LENGTH` bytes).
const IDENTIFY_PREFIX: [u8; 7] = [REPORT_ID, 0x82, 0x01, 0x00, 0x01, 0x00, 0x06];

/// Byte offset of the model id in the 520-byte identification response.
const MODEL_ID_INDEX: usize = 13;

/// Retry budget when the keyboard is temporarily busy or answers unexpectedly.
const TRIES: u32 = 3;
const RETRY_WAIT: Duration = Duration::from_millis(120);

/// The single command PeriHub may send to `258a:010c`: read-only identification.
pub const COMMANDS: &[Command] =
    &[Command { prefix: &IDENTIFY_PREFIX, at: 0, effect: Effect::Read, name: "identify keyboard" }];

pub const MODELS: &[Model] = &[Model {
    vendor_id: 0x258A,
    product_ids: &[0x010C],
    brand: "SinoWealth",
    name: "keyboard 258a 010c",
    kind: Kind::Keyboard,
    interface: Some(INTERFACE),
    usage_page: Some(USAGE_PAGE),
    protocol: Protocol::SinowealthKeyboard10c,
}];

/// Declared length of feature report `0x06` (including the report id byte) in a `0xFF00`/`0x0001` collection.
fn declared_length(descriptor: &[u8]) -> Option<usize> {
    let collections = crate::hid_descriptor::summarize(descriptor)?;
    let report = collections
        .iter()
        .filter(|c| c.usage_page == USAGE_PAGE && c.usage == USAGE)
        .flat_map(|c| &c.reports)
        .find(|r| r.id == REPORT_ID && r.feature > 0)?;
    Some(report.feature as usize)
}

/// The collection PeriHub reads on Windows: usage page `0xFF00`, usage `0x0001`, feature report `0x06` of 520 bytes.
pub fn has_vendor_report(descriptor: &[u8]) -> bool {
    declared_length(descriptor) == Some(LENGTH)
}

fn known_model(model_id: u8) -> Option<&'static str> {
    match model_id {
        0xBE => Some("Kreo Swarm"),
        0xCD => Some("AULA F75"),
        0xA4 => Some("AULA F99"),
        0x0B => Some("AULA F87 Pro"),
        0xA3 => Some("LEOBOG Hi75C Pro"),
        0x20 | 0x05 => Some("Redragon K686 Eisa Pro"),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Identification {
    model_id: u8,
}

impl Identification {
    fn parse(answer: &[u8]) -> Option<Self> {
        let valid = (answer.len() == RESPONSE_LENGTH || answer.len() == LENGTH)
            && answer[0] == REPORT_ID
            && answer[1] == IDENTIFY_PREFIX[1]
            && answer[2..].iter().any(|&b| b != 0);
        valid.then_some(Self { model_id: answer[MODEL_ID_INDEX] })
    }

    fn details(self) -> Vec<(String, String)> {
        let model = match known_model(self.model_id) {
            Some(name) => name.to_string(),
            None => format!("unknown (0x{:02x})", self.model_id),
        };
        vec![("Model ID".into(), format!("0x{:02x}", self.model_id)), ("Detected model".into(), model)]
    }
}

#[derive(Default)]
pub struct SinowealthKeyboard10c {
    /// Cached once the keyboard returns a valid identification: the model id does not change while plugged in, and
    /// re-sending `06 82 ...` on every 5-second refresh triggers flaky answers (report id `0x03`, issue #610) and
    /// Windows `IOCTL_HID_GET_FEATURE` errors (`0x0000001F`) that would overwrite the details with "no answer yet".
    identified: Option<Identification>,
}

impl SinowealthKeyboard10c {
    pub fn new() -> Self {
        Self::default()
    }
}

impl Driver for SinowealthKeyboard10c {
    fn commands(&self) -> Vec<Command> {
        COMMANDS.to_vec()
    }

    fn source(&self) -> &'static str {
        "OpenRGB (GPL-2.0-or-later, facts only), aula-rgb-controller (GPL-3.0, facts only), and issues #558 and #610"
    }

    fn profiles(&self) -> u8 {
        1
    }

    fn can_save(&self) -> bool {
        false
    }

    fn read(&mut self, io: &mut Io) -> Result<Reading> {
        io.forbid_changes();
        if let Some(id) = self.identified {
            return Ok(Reading { details: id.details(), ..Default::default() });
        }
        let declared = io.report_descriptor().ok().and_then(|d| declared_length(&d));
        if declared != Some(LENGTH) {
            let why = match declared {
                Some(n) => format!("its vendor report (06) is {n} bytes long, not {LENGTH}"),
                None => "it does not declare the vendor report (06)".into(),
            };
            return Ok(Reading {
                details: vec![("Status".into(), "this keyboard was asked for nothing".into())],
                problem: Some(format!("another keyboard with the same USB ID: {why}")),
                ..Default::default()
            });
        }
        let mut request = [0u8; LENGTH];
        request[..IDENTIFY_PREFIX.len()].copy_from_slice(&IDENTIFY_PREFIX);
        let mut refused = None;
        for attempt in 0..TRIES {
            std::thread::sleep(RETRY_WAIT * attempt);
            if let Err(e) = io.send_numbered(&request) {
                refused = Some(e);
                continue;
            }
            let mut answer = [0u8; LENGTH];
            match io.read_numbered(REPORT_ID, &mut answer) {
                Ok(n) if n == RESPONSE_LENGTH || n == LENGTH => match Identification::parse(&answer[..n]) {
                    Some(id) => {
                        self.identified = Some(id);
                        return Ok(Reading { details: id.details(), ..Default::default() });
                    }
                    None => refused = None,
                },
                Ok(_) => refused = None,
                Err(e) => refused = Some(e),
            }
        }
        Ok(match refused {
            Some(e) => Reading {
                details: vec![("Status".into(), format!("no answer yet ({e}): please send a test report"))],
                ..Default::default()
            },
            None => Reading {
                problem: Some(
                    "unexpected answer: the identification report is not as documented, nothing from it is shown"
                        .into(),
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

    /// The three vendor collections from issue #558 (ids 03, 05, 06).
    const VENDOR_03: &[u8] = &[
        0x06, 0x00, 0xFF, 0x09, 0x01, 0xA1, 0x01, 0x85, 0x03, 0x09, 0x2F, 0x15, 0x00, 0x26, 0xFF, 0x00, 0x75, 0x08,
        0x95, 0x03, 0x81, 0x02, 0xC0,
    ];
    const VENDOR_05: &[u8] = &[
        0x06, 0x00, 0xFF, 0x09, 0x01, 0xA1, 0x01, 0x85, 0x05, 0x19, 0x01, 0x29, 0x02, 0x15, 0x00, 0x26, 0xFF, 0x00,
        0x75, 0x08, 0x95, 0x05, 0xB1, 0x02, 0xC0,
    ];
    const VENDOR_06: &[u8] = &[
        0x06, 0x00, 0xFF, 0x09, 0x01, 0xA1, 0x01, 0x85, 0x06, 0x09, 0x02, 0x15, 0x00, 0x26, 0xFF, 0x00, 0x75, 0x08,
        0x95, 0x07, 0x81, 0x00, 0x19, 0x01, 0x29, 0x02, 0x15, 0x00, 0x26, 0xFF, 0x00, 0x75, 0x08, 0x96, 0x07, 0x02,
        0xB1, 0x02, 0xC0,
    ];
    /// The NKRO keyboard collection on interface 1 of issue #558 (carries what is typed).
    const TYPING: &[u8] = &[
        0x05, 0x01, 0x09, 0x06, 0xA1, 0x01, 0x85, 0x04, 0x05, 0x07, 0x19, 0x04, 0x29, 0x70, 0x15, 0x00, 0x25, 0x01,
        0x75, 0x01, 0x95, 0x78, 0x81, 0x02, 0xC0,
    ];

    fn answer_with_model(model_id: u8) -> Vec<u8> {
        let mut r = vec![0u8; LENGTH];
        r[0] = REPORT_ID;
        r[1] = 0x82;
        r[MODEL_ID_INDEX] = model_id;
        r
    }

    type Log = Arc<Mutex<(Vec<Vec<u8>>, Vec<u8>)>>;

    fn keyboard(
        descriptor: &[u8],
        mut answer: impl FnMut(usize) -> Option<Vec<u8>> + Send + 'static,
    ) -> (FakeHid, Log) {
        let hid = FakeHid::new(|_| panic!("no output report may be sent"));
        let log = Log::default();
        let (sent_log, read_log) = (log.clone(), log.clone());
        {
            let mut state = hid.0.lock().unwrap();
            state.descriptor = Some(descriptor.to_vec());
            state.numbered = Some((
                Box::new(move |data: &[u8]| {
                    sent_log.lock().unwrap().0.push(data.to_vec());
                    true
                }),
                Box::new(move |id: u8| {
                    let mut guard = read_log.lock().unwrap();
                    guard.1.push(id);
                    let attempt = guard.1.len() - 1;
                    drop(guard);
                    answer(attempt)
                }),
            ));
        }
        (hid, log)
    }

    fn open(hid: &FakeHid) -> PeripheralTask {
        let model = find(0x258A, 0x010C).unwrap();
        let backups = std::env::temp_dir().join(format!("perihub-test-sinowealth-10c-{}", std::process::id()));
        start_for_test(Box::new(hid.clone()), model, 0x010C, true, backups).unwrap()
    }

    #[test]
    fn selects_only_vendor_collection_06_from_issue_558_and_linux_stays_closed() {
        assert!(!has_vendor_report(VENDOR_03));
        assert!(!has_vendor_report(VENDOR_05));
        assert!(has_vendor_report(VENDOR_06));
        assert!(!has_vendor_report(TYPING));

        // Same report id on a different usage page must not match.
        let mut wrong_page = VENDOR_06.to_vec();
        wrong_page[2] = 0x01;
        assert!(!has_vendor_report(&wrong_page));

        // Linux carries both typing and vendor collections on interface 1.
        let whole = [TYPING, VENDOR_06].concat();
        assert!(has_vendor_report(&whole) && descriptor_carries_typing(&whole));
        assert!(!opened_on_linux(find(0x258A, 0x010C).unwrap()));
    }

    #[test]
    fn identifies_known_models_and_keeps_connection_read_only() {
        for (model_id, expected_name) in [
            (0xBE, "Kreo Swarm"),
            (0xCD, "AULA F75"),
            (0xA4, "AULA F99"),
            (0x0B, "AULA F87 Pro"),
            (0xA3, "LEOBOG Hi75C Pro"),
            (0x20, "Redragon K686 Eisa Pro"),
            (0x05, "Redragon K686 Eisa Pro"),
        ] {
            let (hid, log) = keyboard(VENDOR_06, move |_| Some(answer_with_model(model_id)));
            let mut task = open(&hid);
            let info = &task.info;
            assert_eq!(info.problem, None);
            assert_eq!(info.brand, "SinoWealth");
            assert_eq!(info.model, "keyboard 258a 010c");
            assert!(!info.editable && !info.can_save && info.limits == Default::default());
            assert_eq!(
                info.details,
                [("Model ID".into(), format!("0x{model_id:02x}")), ("Detected model".into(), expected_name.into())]
            );
            assert!(task.change(&Settings::default(), false, None).is_err());
            let (sent, reads) = {
                let g = log.lock().unwrap();
                (g.0.clone(), g.1.clone())
            };
            assert_eq!(sent.len(), 1);
            assert_eq!(sent[0].len(), LENGTH);
            assert_eq!(&sent[0][..IDENTIFY_PREFIX.len()], &IDENTIFY_PREFIX);
            assert!(sent[0][IDENTIFY_PREFIX.len()..].iter().all(|&b| b == 0));
            assert_eq!(reads, [REPORT_ID]);
            assert_eq!(hid.sent(), sent);
        }
    }

    #[test]
    fn unknown_model_id_is_shown_as_hex_without_error() {
        let (hid, _) = keyboard(VENDOR_06, |_| Some(answer_with_model(0x7F)));
        let task = open(&hid);
        assert_eq!(task.info.problem, None);
        assert!(!task.info.editable && !task.info.can_save);
        assert_eq!(
            task.info.details,
            [("Model ID".into(), "0x7f".into()), ("Detected model".into(), "unknown (0x7f)".into())]
        );
    }

    #[test]
    fn fourteen_byte_windows_answer_is_accepted() {
        let short = [0x06, 0x82, 0x01, 0x00, 0x01, 0x00, 0x06, 0x00, 0x03, 0x00, 0x00, 0x00, 0x00, 0x41];
        let (hid, log) = keyboard(VENDOR_06, move |_| Some(short.to_vec()));
        let task = open(&hid);
        assert_eq!(task.info.problem, None);
        assert!(!task.info.editable && !task.info.can_save);
        assert_eq!(
            task.info.details,
            [("Model ID".into(), "0x41".into()), ("Detected model".into(), "unknown (0x41)".into())]
        );
        assert_eq!(log.lock().unwrap().1, [REPORT_ID]);
    }

    #[test]
    fn valid_identification_is_cached_and_not_overwritten_by_later_read_errors() {
        let short = [0x06, 0x82, 0x01, 0x00, 0x01, 0x00, 0x06, 0x00, 0x03, 0x00, 0x00, 0x00, 0x00, 0x41];
        let (hid, log) = keyboard(VENDOR_06, move |attempt| (attempt == 0).then(|| short.to_vec()));
        let mut task = open(&hid);
        let expected = [("Model ID".into(), "0x41".into()), ("Detected model".into(), "unknown (0x41)".into())];
        assert_eq!(task.info.details, expected);
        assert_eq!(log.lock().unwrap().0.len(), 1);
        assert_eq!(log.lock().unwrap().1, [REPORT_ID]);

        // Subsequent refreshes must not re-query the keyboard or erase Model ID with "no answer yet".
        let refreshed = task.info().unwrap();
        assert_eq!(refreshed.problem, None);
        assert_eq!(refreshed.details, expected);
        assert_eq!(log.lock().unwrap().0.len(), 1);
        assert_eq!(log.lock().unwrap().1, [REPORT_ID]);
    }

    #[test]
    fn failed_initial_read_retries_until_identified_then_stops() {
        let short = [0x06, 0x82, 0x01, 0x00, 0x01, 0x00, 0x06, 0x00, 0x03, 0x00, 0x00, 0x00, 0x00, 0x41];
        let (hid, log) = keyboard(VENDOR_06, move |attempt| (attempt == TRIES as usize).then(|| short.to_vec()));
        let mut task = open(&hid);
        assert!(task.info.details[0].1.starts_with("no answer yet"), "{:?}", task.info.details);
        assert_eq!(log.lock().unwrap().1.len(), TRIES as usize);

        let expected = [("Model ID".into(), "0x41".into()), ("Detected model".into(), "unknown (0x41)".into())];
        let recovered = task.info().unwrap();
        assert_eq!(recovered.problem, None);
        assert_eq!(recovered.details, expected);
        assert_eq!(log.lock().unwrap().1.len(), TRIES as usize + 1);

        // Once recovered, further refreshes stop querying the keyboard.
        let stable = task.info().unwrap();
        assert_eq!(stable.details, expected);
        assert_eq!(log.lock().unwrap().1.len(), TRIES as usize + 1);
    }

    #[test]
    fn malformed_or_wrong_id_answers_are_refused_safely() {
        type Damage = fn(&mut Vec<u8>);
        let cases: [(&str, Damage); 9] = [
            ("short", |r| r.truncate(12)),
            ("13 bytes", |r| r.truncate(RESPONSE_LENGTH - 1)),
            ("15 bytes", |r| r.truncate(RESPONSE_LENGTH + 1)),
            ("one byte short", |r| r.truncate(LENGTH - 1)),
            ("one byte long", |r| r.push(0)),
            ("wrong report id", |r| r[0] = 0x05),
            ("wrong command byte", |r| r[1] = 0x84),
            ("all zeros after id", |r| r[1..].fill(0)),
            ("all zeros after command", |r| r[2..].fill(0)),
        ];
        for (name, damage) in cases {
            let mut bad = answer_with_model(0xCD);
            damage(&mut bad);
            let (hid, log) = keyboard(VENDOR_06, move |_| Some(bad.clone()));
            let task = open(&hid);
            assert!(task.info.problem.as_deref().unwrap().starts_with("unexpected answer"), "{name}");
            assert!(task.info.details.is_empty() && !task.info.editable, "{name}");
            assert_eq!(log.lock().unwrap().1, [REPORT_ID; TRIES as usize], "{name}");
        }
    }

    #[test]
    fn wrong_collections_are_never_queried() {
        let mut wrong_len = VENDOR_06.to_vec();
        wrong_len[35] = 0x06;
        for descriptor in [VENDOR_03, VENDOR_05, TYPING, &wrong_len, &[]] {
            let (hid, log) = keyboard(descriptor, |_| Some(answer_with_model(0xCD)));
            let task = open(&hid);
            assert!(task.info.problem.as_deref().unwrap().starts_with("another keyboard"), "{:?}", task.info.problem);
            assert_eq!(task.info.details, [("Status".into(), "this keyboard was asked for nothing".into())]);
            let g = log.lock().unwrap();
            assert!(g.0.is_empty() && g.1.is_empty());
        }
    }

    #[test]
    fn commands_list_contains_only_identify_read_and_blocks_all_writes() {
        let cmds = SinowealthKeyboard10c::new().commands();
        assert_eq!(cmds.len(), 1);
        assert_eq!(cmds[0].effect, Effect::Read);
        assert_eq!(cmds[0].prefix, &IDENTIFY_PREFIX);
        assert_eq!(cmds[0].at, 0);

        let (hid, log) = keyboard(VENDOR_06, |_| None);
        let mut io = Io::new(Box::new(hid), cmds, true);
        let mut direct_write = [0u8; LENGTH];
        direct_write[..8].copy_from_slice(&[0x06, 0x08, 0x00, 0x00, 0x01, 0x00, 0x7A, 0x01]);
        assert!(io.send_numbered(&direct_write).is_err(), "lighting write must be refused");
        assert!(io.send_numbered(&[0x05, 0x01, 0x00, 0x00, 0x00, 0x00]).is_err(), "report 05 must be refused");
        assert!(io.send_numbered(&[0x03, 0x00, 0x00, 0x00]).is_err(), "report 03 must be refused");
        assert!(log.lock().unwrap().0.is_empty());
    }
}
