//! A simulated receiver: the answers are made from `docs/protocols/sinowealth-receiver.md`, not copied from a recording.

use std::sync::{Arc, Mutex};

use super::super::fake::FakeHid;
use super::super::sinowealth::{CollectionReports, collection_reports, pick_collections};
use super::super::task::{PeripheralTask, start_for_replay, start_for_test};
use super::super::{Limits, find, opened_on_linux};
use super::*;

/// The four vendor collections of interface 1, from the report descriptors in issue #332.
const COMMANDS_COLLECTION: &[u8] = &[
    0x06, 0x00, 0xFF, 0x09, 0x01, 0xA1, 0x01, 0x85, 0x05, 0x19, 0x01, 0x29, 0x02, 0x15, 0x00, 0x26, 0xFF, 0x00, 0x75,
    0x08, 0x95, 0x07, 0xB1, 0x02, 0xC0,
];
const EVENTS_COLLECTION: &[u8] = &[
    0x06, 0x00, 0xFF, 0x09, 0x01, 0xA1, 0x01, 0x85, 0x07, 0x19, 0x01, 0x29, 0x02, 0x15, 0x00, 0x26, 0xFF, 0x00, 0x75,
    0x08, 0x95, 0x07, 0x81, 0x00, 0xC0,
];
const BLOCK_COLLECTION: &[u8] = &[
    0x06, 0x00, 0xFF, 0x09, 0x01, 0xA1, 0x01, 0x85, 0x08, 0x19, 0x01, 0x29, 0x02, 0x15, 0x00, 0x26, 0xFF, 0x00, 0x75,
    0x08, 0x96, 0x07, 0x02, 0xB1, 0x02, 0xC0,
];

struct Receiver {
    identifier: Vec<u8>,
    link: Vec<u8>,
    battery: Vec<u8>,
    block: Vec<u8>,
    /// The command the receiver refuses, if any.
    refuses: Option<u8>,
    /// Readings that still give the answer before this one.
    late: usize,
    asked: Option<u8>,
    sent: Vec<Vec<u8>>,
}

type Shared = Arc<Mutex<Receiver>>;

fn short(command: u8, bytes: &[u8]) -> Vec<u8> {
    let mut answer = vec![COMMAND_REPORT, command];
    answer.extend_from_slice(bytes);
    answer.resize(SHORT, 0);
    answer
}

fn settings_block(byte: u8, rate: u8, levels: u8, dpis: &[u8]) -> Vec<u8> {
    let mut b = vec![0u8; BLOCK];
    b[0] = BLOCK_REPORT;
    b[1] = SETTINGS;
    b[MOUSE] = byte;
    b[RATE] = rate;
    b[LEVELS] = levels;
    for (i, dpi) in dpis.iter().enumerate() {
        b[DPIS + 2 * i] = *dpi;
    }
    b[END] = 0xA5;
    b
}

/// A Redragon M690 PRO: 500 Hz, levels 500, 1000, 2000, 3000, 8000, the third in use, Breathing, battery 99 %.
fn m690_pro() -> Shared {
    let mut block = settings_block(0x13, 3, 0x35, &[0x02, 0x04, 0x08, 0x0C, 0x18]);
    block[COLORS..COLORS + 15].copy_from_slice(&[255, 0, 0, 0, 0, 255, 0, 255, 0, 255, 0, 255, 255, 255, 0]);
    block[EFFECT] = 3;
    Arc::new(Mutex::new(Receiver {
        identifier: short(IDENTIFY, b"2945"),
        link: short(LINK, &[1, 1]),
        battery: short(BATTERY, &[0x11, 99]),
        block,
        refuses: None,
        late: 0,
        asked: None,
        sent: Vec::new(),
    }))
}

/// A Cosmic Byte Kilonova 3335IC: six levels, the third in use, battery 70 %.
fn kilonova() -> Shared {
    let state = m690_pro();
    {
        let mut r = state.lock().unwrap();
        r.identifier = short(IDENTIFY, b"2315");
        r.battery = short(BATTERY, &[0x11, 70]);
        r.block = settings_block(0x11, 4, 0x36, &[3, 7, 15, 31, 63, 159]);
    }
    state
}

/// A handle that takes and gives the reports `ids` only.
fn handle(state: &Shared, ids: &'static [u8], descriptor: &[u8]) -> FakeHid {
    let hid = FakeHid::new(|_| panic!("no output report is ever sent"));
    let (set, get) = (state.clone(), state.clone());
    {
        let mut fake = hid.0.lock().unwrap();
        fake.descriptor = Some(descriptor.to_vec());
        fake.numbered = Some((
            Box::new(move |data: &[u8]| {
                let mut r = set.lock().unwrap();
                r.sent.push(data.to_vec());
                assert_eq!(data[0], COMMAND_REPORT, "report 8 is never written");
                if !ids.contains(&data[0]) || r.refuses == Some(data[1]) {
                    return false;
                }
                r.asked = Some(data[1]);
                true
            }),
            Box::new(move |id: u8| {
                let mut r = get.lock().unwrap();
                if !ids.contains(&id) {
                    return None;
                }
                if r.late > 0 {
                    r.late -= 1;
                    return Some(short(0, &[0x65, 0, 0x6F, 0, 0x75, 0]));
                }
                match (id, r.asked) {
                    (COMMAND_REPORT, Some(IDENTIFY)) => Some(r.identifier.clone()),
                    (COMMAND_REPORT, Some(LINK)) => Some(r.link.clone()),
                    (COMMAND_REPORT, Some(BATTERY)) => Some(r.battery.clone()),
                    (BLOCK_REPORT, Some(SETTINGS)) => Some(r.block.clone()),
                    _ => None,
                }
            }),
        ));
    }
    hid
}

fn model() -> &'static Model {
    find(0x258A, 0x002F).unwrap()
}

/// Opened as on Windows: the commands on one collection, the block on another.
fn open(state: &Shared) -> PeripheralTask {
    let main = handle(state, &[COMMAND_REPORT], COMMANDS_COLLECTION);
    let second = handle(state, &[BLOCK_REPORT], BLOCK_COLLECTION);
    let backups = std::env::temp_dir().join(format!("perihub-test-sinowealth-receiver-{}", std::process::id()));
    start_for_replay(Box::new(main), Some(Box::new(second)), model(), 0x002F, backups).unwrap()
}

fn commands_sent(state: &Shared) -> Vec<u8> {
    let sent = &state.lock().unwrap().sent;
    for report in sent {
        assert_eq!(report.len(), SHORT);
        assert!(COMMANDS.iter().any(|c| report[..] == *c.prefix), "{report:02x?}");
    }
    sent.iter().map(|r| r[1]).collect()
}

fn detail<'a>(task: &'a PeripheralTask, label: &str) -> Option<&'a str> {
    task.info.details.iter().find(|(l, _)| l == label).map(|(_, v)| v.as_str())
}

fn shows_no_settings(task: &PeripheralTask) -> bool {
    task.info.settings == Settings::default()
        && task.info.active_dpi.is_none()
        && [
            "DPI levels (numbers)",
            "DPI level in use",
            "DPI level colours",
            "Lighting effect",
            "Polling rate (a number)",
        ]
        .iter()
        .all(|label| detail(task, label).is_none())
}

fn problem(task: &PeripheralTask) -> &str {
    task.info.problem.as_deref().unwrap_or("")
}

#[test]
fn an_m690_pro_reads_as_its_official_app_showed_it() {
    let state = m690_pro();
    let task = open(&state);
    assert_eq!(task.info.problem, None);
    assert_eq!(detail(&task, "Mouse"), Some("Redragon M690 PRO"));
    assert_eq!(detail(&task, "Identifier"), Some("2945"));
    assert_eq!(detail(&task, "Link"), Some("connected"));
    assert_eq!(task.info.battery.map(|b| (b.level, b.charging)), Some((99, false)));
    assert_eq!(task.info.settings.dpi_levels, [500, 1000, 2000, 3000, 8000]);
    assert_eq!(task.info.active_dpi, Some(3));
    assert_eq!(task.info.settings.polling_hz, Some(500));
    assert_eq!(detail(&task, "DPI level colours"), Some("#ff0000, #0000ff, #00ff00, #ff00ff, #ffff00"));
    assert_eq!(detail(&task, "Lighting effect"), Some("Breathing"));
    assert_eq!(commands_sent(&state), [IDENTIFY, LINK, BATTERY, SETTINGS]);
    assert!(task.info.limits == Limits::default() && !task.info.editable && !task.info.can_save);
}

#[test]
fn a_kilonova_reads_with_its_own_dpi_rule_and_an_unmeasured_polling_rate() {
    let state = kilonova();
    let task = open(&state);
    assert_eq!(task.info.problem, None);
    assert_eq!(detail(&task, "Mouse"), Some("Cosmic Byte Kilonova 3335IC"));
    assert_eq!(task.info.settings.dpi_levels, [400, 800, 1600, 3200, 6400, 16000]);
    assert_eq!(task.info.active_dpi, Some(3));
    assert_eq!(task.info.battery.map(|b| b.level), Some(70));
    assert_eq!(task.info.settings.polling_hz, None);
    assert_eq!(detail(&task, "Polling rate (a number)"), Some("4"));
    assert_eq!(detail(&task, "DPI level colours"), None);
    assert_eq!(detail(&task, "Lighting effect"), None);
}

#[test]
fn a_block_padded_to_the_length_of_the_report_reads_the_same() {
    let state = m690_pro();
    state.lock().unwrap().block.resize(BLOCK_MAX, 0);
    let task = open(&state);
    assert_eq!(task.info.problem, None);
    assert_eq!(task.info.settings.dpi_levels, [500, 1000, 2000, 3000, 8000]);
}

#[test]
fn another_mouse_gets_its_identifier_link_and_battery_only() {
    let state = m690_pro();
    state.lock().unwrap().identifier = short(IDENTIFY, b"9999");
    let task = open(&state);
    assert_eq!(task.info.problem, None);
    assert_eq!(detail(&task, "Identifier"), Some("9999"));
    assert_eq!(detail(&task, "Mouse"), None);
    assert!(detail(&task, "Settings").unwrap().starts_with("not read"));
    assert_eq!(task.info.battery.map(|b| b.level), Some(99));
    assert!(shows_no_settings(&task));
    assert_eq!(commands_sent(&state), [IDENTIFY, LINK, BATTERY], "its settings are not even asked for");
}

/// Real Windows report, issue #568 (follow-up to #332). In addition to the generic fixture's expected reading,
/// check that exactly the three reads were sent to the command collection, without a settings request.
#[test]
fn the_mouse_of_issue_568_reads_only_identifier_link_and_battery() {
    let transcript = crate::replay::Transcript::from_json(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/transcripts/sinowealth-receiver-568.json"
    )))
    .unwrap();
    let (_, replay) = crate::replay::tests::replay(&transcript, "sinowealth-receiver-568");
    assert_eq!(
        replay.sent(),
        [READ_IDENTIFIER, READ_LINK, READ_BATTERY].map(|r| (crate::replay::MAIN.to_string(), r.to_vec()))
    );
    assert_eq!(replay.features_read(), 3);
    assert!(replay.unused().is_empty());
}

#[test]
fn a_mouse_that_never_reached_its_receiver_is_asked_again_later() {
    let state = m690_pro();
    {
        let mut r = state.lock().unwrap();
        r.identifier = short(IDENTIFY, &[]);
        r.link = short(LINK, &[0, 1]);
    }
    let mut task = open(&state);
    assert_eq!(task.info.problem, None);
    assert!(detail(&task, "Status").unwrap().starts_with("no answer yet"));
    assert!(task.info.battery.is_none() && shows_no_settings(&task));
    assert_eq!(commands_sent(&state), [IDENTIFY, LINK]);
    {
        let mut r = state.lock().unwrap();
        r.identifier = short(IDENTIFY, b"2945");
        r.link = short(LINK, &[1, 1]);
    }
    let info = task.info().unwrap();
    assert_eq!(info.settings.polling_hz, Some(500));
    assert_eq!(info.battery.map(|b| b.level), Some(99));
}

#[test]
fn a_mouse_that_is_off_shows_no_battery() {
    for unknown in [1, 2] {
        let state = m690_pro();
        state.lock().unwrap().link = short(LINK, &[0, unknown]);
        let task = open(&state);
        assert_eq!(task.info.problem, None);
        assert_eq!(detail(&task, "Link"), Some("the mouse is off or asleep"));
        assert!(task.info.battery.is_none(), "the receiver's last level is not the mouse's");
        assert_eq!(task.info.settings.polling_hz, Some(500), "the receiver's copy");
        assert_eq!(commands_sent(&state), [IDENTIFY, LINK, SETTINGS]);
    }
}

#[test]
fn a_dpi_number_no_recording_names_is_shown_as_a_number() {
    let state = m690_pro();
    state.lock().unwrap().block[DPIS + 2] = 0x05;
    let task = open(&state);
    assert_eq!(task.info.problem, None);
    assert!(task.info.settings.dpi_levels.is_empty() && task.info.active_dpi.is_none());
    assert!(detail(&task, "DPI levels (numbers)").unwrap().starts_with("2, 5, 8, 12, 24:"));
    assert_eq!(detail(&task, "DPI level in use"), Some("3"));
}

#[test]
fn an_answer_that_arrives_late_is_read_again_and_not_asked_again() {
    let state = m690_pro();
    state.lock().unwrap().late = 2;
    let task = open(&state);
    assert_eq!(task.info.problem, None);
    assert_eq!(commands_sent(&state), [IDENTIFY, LINK, BATTERY, SETTINGS]);
}

#[test]
fn a_wrong_identifier_ends_the_reading() {
    let wrong: [Vec<u8>; 5] = [
        short(IDENTIFY, b"2945")[..6].to_vec(),
        short(LINK, b"2945"),
        [&[0x06][..], &short(IDENTIFY, b"2945")[1..]].concat(),
        short(IDENTIFY, &[0x32, 0x00, 0x34, 0x35]),
        short(IDENTIFY, b"29451"),
    ];
    for answer in wrong {
        let state = m690_pro();
        state.lock().unwrap().identifier = answer.clone();
        let task = open(&state);
        assert!(problem(&task).starts_with("unexpected answer: identifier"), "{answer:02x?}");
        assert!(task.info.details.is_empty() && task.info.battery.is_none() && shows_no_settings(&task));
        assert_eq!(commands_sent(&state), [IDENTIFY], "{answer:02x?}");
    }
}

#[test]
fn wrong_link_and_battery_answers_are_not_shown() {
    for link in
        [short(LINK, &[2, 1]), short(LINK, &[1, 1, 9]), short(LINK, &[1, 1])[..4].to_vec(), short(BATTERY, &[1])]
    {
        let state = m690_pro();
        state.lock().unwrap().link = link.clone();
        let task = open(&state);
        assert!(problem(&task).contains("link"), "{link:02x?}");
        assert!(detail(&task, "Link").is_none() && task.info.battery.is_none(), "{link:02x?}");
        assert!(!commands_sent(&state).contains(&BATTERY));
    }
    let wrong = [&[0x11, 101][..], &[0x11, 0], &[0x10, 50], &[0x11, 50, 1]].map(|bytes| short(BATTERY, bytes));
    for battery in wrong {
        let state = m690_pro();
        state.lock().unwrap().battery = battery.clone();
        let task = open(&state);
        assert!(problem(&task).contains("battery"), "{battery:02x?}");
        assert!(task.info.battery.is_none(), "{battery:02x?}");
    }
}

#[test]
fn a_block_that_is_not_as_recorded_shows_nothing_of_it() {
    type Damage = fn(&mut Vec<u8>);
    let cases: [(&str, Damage); 8] = [
        ("shorter", |b| b.truncate(BLOCK - 1)),
        ("another length", |b| b.resize(300, 0)),
        ("another report number", |b| b[0] = 6),
        ("the buttons", |b| b[1] = 0x22),
        ("not zeros after the command", |b| b[3] = 0x92),
        ("the byte of another mouse", |b| b[MOUSE] = 0x11),
        ("no end", |b| b[END] = 0),
        ("something after the end", |b| {
            b.resize(BLOCK_MAX, 0);
            b[400] = 1;
        }),
    ];
    for (name, damage) in cases {
        let state = m690_pro();
        damage(&mut state.lock().unwrap().block);
        let task = open(&state);
        assert!(problem(&task).contains("settings"), "{name}: {}", problem(&task));
        assert!(shows_no_settings(&task), "{name}");
        assert_eq!(task.info.battery.map(|b| b.level), Some(99), "{name}: the rest is shown");
    }
}

#[test]
fn a_value_outside_the_recorded_ones_is_not_shown() {
    let cases: [(&str, usize, u8); 7] = [
        ("polling rate", RATE, 5),
        ("DPI levels", LEVELS, 0x65),
        ("DPI levels", LEVELS, 0x05),
        ("DPI levels", LEVELS, 0x34),
        ("DPI levels", LEVELS_OFF, 1),
        ("DPI 02", DPIS + 1, 1),
        ("lighting effect", EFFECT, 7),
    ];
    for (what, at, value) in cases {
        let state = m690_pro();
        state.lock().unwrap().block[at] = value;
        let task = open(&state);
        assert!(problem(&task).contains(what), "{what}: {}", problem(&task));
        assert_eq!(task.info.settings.polling_hz.is_none(), what == "polling rate", "{what}");
        assert_eq!(task.info.settings.dpi_levels.is_empty(), what.starts_with("DPI"), "{what}");
        assert_eq!(task.info.active_dpi.is_none(), what.starts_with("DPI"), "{what}");
        assert_eq!(detail(&task, "Lighting effect").is_none(), what == "lighting effect", "{what}");
    }
    for number in [0x00, 0x19] {
        let state = m690_pro();
        state.lock().unwrap().block[DPIS] = number;
        assert!(problem(&open(&state)).contains("DPI"), "{number:02x}");
    }
    let state = kilonova();
    state.lock().unwrap().block[DPIS] = 0xA0;
    let task = open(&state);
    assert!(problem(&task).contains("DPI") && task.info.settings.dpi_levels.is_empty());
}

#[test]
fn a_refused_command_is_reported_and_the_rest_is_read() {
    for (command, what) in [(IDENTIFY, "identifier"), (LINK, "link"), (BATTERY, "battery"), (SETTINGS, "settings")] {
        let state = m690_pro();
        state.lock().unwrap().refuses = Some(command);
        let task = open(&state);
        assert!(problem(&task).contains(what) && problem(&task).contains("refused"), "{}", problem(&task));
        assert_eq!(commands_sent(&state).iter().filter(|&&c| c == command).count(), 1, "{what}: asked once");
        assert_eq!(task.info.settings.polling_hz.is_some(), !matches!(command, IDENTIFY | SETTINGS), "{what}");
        assert_eq!(task.info.battery.is_some(), command == SETTINGS, "{what}");
    }
}

#[test]
fn a_receiver_without_the_two_reports_gets_nothing() {
    // Both reports, but the command report is one byte longer than the receiver's.
    let mut longer = [COMMANDS_COLLECTION, BLOCK_COLLECTION].concat();
    let count = longer.windows(2).position(|w| w == [0x95, 0x07]).unwrap() + 1;
    longer[count] = 0x08;
    let descriptors: [&[u8]; 4] = [&[], COMMANDS_COLLECTION, EVENTS_COLLECTION, &longer];
    for descriptor in descriptors {
        let state = m690_pro();
        let hid = handle(&state, &[COMMAND_REPORT, BLOCK_REPORT], descriptor);
        let task =
            start_for_test(Box::new(hid), model(), 0x002F, true, std::env::temp_dir().join("perihub-none")).unwrap();
        assert!(state.lock().unwrap().sent.is_empty(), "{descriptor:02x?}");
        assert!(problem(&task).contains("reports 5 and 8"));
        assert!(!task.info.editable);
    }
}

#[test]
fn only_the_four_reads_may_be_sent_and_nothing_is_changed() {
    let state = m690_pro();
    let hid = handle(&state, &[COMMAND_REPORT, BLOCK_REPORT], COMMANDS_COLLECTION);
    let mut io = Io::new(Box::new(hid), COMMANDS.to_vec(), true);
    for command in (0..=0xFF).filter(|c| ![IDENTIFY, LINK, BATTERY, SETTINGS].contains(c)) {
        assert!(io.send_numbered(&request(command)).is_err(), "{command:02x}");
    }
    for command in [IDENTIFY, LINK, BATTERY, SETTINGS] {
        let mut other = request(command);
        other[2] = 1;
        assert!(io.send_numbered(&other).is_err(), "{command:02x} with an argument");
        assert!(io.send_numbered(&[BLOCK_REPORT, command, 0, 0, 0, 0, 0, 0]).is_err(), "a write of {command:02x}");
    }
    assert!(io.send_numbered(&settings_block(0x13, 1, 0x15, &[1; 5])).is_err());
    assert!(state.lock().unwrap().sent.is_empty());
    assert!(COMMANDS.iter().all(|c| c.effect == Effect::Read));

    let mut task = open(&state);
    let mut wanted = task.info.settings.clone();
    wanted.polling_hz = Some(1000);
    assert!(task.change(&wanted, false, None).is_err());
    commands_sent(&state);
}

#[test]
fn windows_collections_are_told_apart_by_their_descriptors() {
    let roles =
        [EVENTS_COLLECTION, BLOCK_COLLECTION, COMMANDS_COLLECTION].map(|d| collection_reports(d, BLOCK_REPORTS));
    assert_eq!(roles[0], CollectionReports::default());
    assert_eq!(pick_collections(&roles), Some((2, Some(1))));
}

#[test]
fn the_receiver_is_not_opened_on_linux() {
    assert!(!opened_on_linux(model()), "interface 1 also carries a keyboard collection");
    assert_eq!((model().interface, model().usage_page), (Some(1), Some(0xFF00)));
}
