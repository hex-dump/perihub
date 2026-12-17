//! Transcripts (what a test report carries of the conversation with a device) must not hold what tells
//! one unit apart: the HID++ unit id and serial number of the device information feature (0x0003),
//! and the bytes a driver names private. Canaries stand in for them: if one is in the JSON in any
//! spelling, the test fails.

use perihub_core::replay::{Classifier, Device, Event, Family, Op, Private, Transcript, anonymize, anonymize_hidpp};

const UNIT_ID: [u8; 4] = [0xCA, 0xFE, 0xBA, 0xBE];
/// 16 bytes: all a long HID++ report holds of a serial number.
const SERIAL: &str = "SERIAL-CANARY-12";

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn leaks(json: &str) -> Vec<&'static str> {
    let lower = json.to_ascii_lowercase();
    // The transcript writes bytes as "ab cd", with a space.
    let spaced = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" ");
    let canaries: [(&'static str, String); 6] = [
        ("unit id", spaced(&UNIT_ID)),
        ("unit id, joined", hex(&UNIT_ID)),
        ("serial", spaced(SERIAL.as_bytes())),
        ("serial, joined", hex(SERIAL.as_bytes())),
        ("serial as text", SERIAL.to_ascii_lowercase()),
        ("host name", "canary-host".into()),
    ];
    canaries.into_iter().filter(|(_, needle)| lower.contains(needle)).map(|(what, _)| what).collect()
}

fn long(device: u8, feature: u8, function: u8, params: &[u8]) -> Vec<u8> {
    let mut report = vec![0x11, device, feature, (function << 4) | 0x0B];
    report.extend_from_slice(params);
    report.resize(20, 0);
    report
}

fn write(bytes: &[u8]) -> Event {
    Event::new(Op::Write, "main", None, bytes)
}

fn read(bytes: &[u8]) -> Event {
    Event::new(Op::Read, "main", None, bytes)
}

/// A reading of a mouse behind a receiver (slot 1): the root feature finds 0x0003 at index 4, then
/// the device information (function 0: entity count, unit id, transports) and the serial number
/// (function 2).
fn reading() -> Vec<Event> {
    let mut serial = vec![];
    serial.extend_from_slice(SERIAL.as_bytes());
    vec![
        write(&long(0x01, 0x00, 0, &[0x00, 0x03])),
        read(&long(0x01, 0x00, 0, &[0x04, 0x00, 0x01])),
        write(&long(0x01, 0x04, 0, &[])),
        read(&long(0x01, 0x04, 0, &[0x03, UNIT_ID[0], UNIT_ID[1], UNIT_ID[2], UNIT_ID[3], 0x00, 0x02, 0x40, 0x93])),
        // A notification from the device in between: not an answer, and not touched.
        read(&long(0x01, 0x07, 1, &[0x42])),
        write(&long(0x01, 0x04, 2, &[])),
        read(&long(0x01, 0x04, 2, &serial)),
    ]
}

fn transcript(events: Vec<Event>) -> String {
    let device = Device { vendor_id: "046d".into(), product_id: "c548".into(), name: "Receiver".into() };
    Transcript::recorded(device, Family::HidppReceiver, events, &Classifier::Hidpp).to_json()
}

#[test]
fn the_unit_id_and_the_serial_number_of_a_hidpp_reading_are_not_in_the_transcript() {
    // Without the filter the canaries are in it (the test would prove nothing otherwise).
    let raw = leaks(&transcript(reading()));
    assert!(raw.contains(&"unit id") && raw.contains(&"serial"), "{raw:?}");
    let mut events = reading();
    anonymize_hidpp(&mut events, &[]);
    let json = transcript(events);
    assert_eq!(leaks(&json), Vec::<&str>::new(), "{json}");
    // The rest of the answer stays: the entity count and the transports after the unit id.
    assert!(json.contains("03 xx xx xx xx 00 02 40 93"), "{json}");
    // And the notification in between is the device's own, written as it came.
    assert!(json.contains("42"), "{json}");
}

#[test]
fn the_feature_index_known_before_the_events_is_enough() {
    // A transcript made after the root feature was asked earlier (the index was looked up before it).
    let mut events = reading().split_off(2);
    anonymize_hidpp(&mut events, &[(4, 0x0003)]);
    assert_eq!(leaks(&transcript(events)), Vec::<&str>::new());
}

#[test]
fn a_bluetooth_device_that_answers_on_another_device_index_is_hidden_too() {
    // Asked on 0xFF, answered on 0x00 (HidppDevice::over_bluetooth).
    let mut events = vec![
        write(&long(0xFF, 0x00, 0, &[0x00, 0x03])),
        read(&long(0x00, 0x00, 0, &[0x04, 0x00, 0x01])),
        write(&long(0xFF, 0x04, 0, &[])),
        read(&long(0x00, 0x04, 0, &[0x03, UNIT_ID[0], UNIT_ID[1], UNIT_ID[2], UNIT_ID[3]])),
        write(&long(0xFF, 0x04, 2, &[])),
        read(&long(0x00, 0x04, 2, SERIAL.as_bytes())),
    ];
    anonymize_hidpp(&mut events, &[]);
    assert_eq!(leaks(&transcript(events)), Vec::<&str>::new());
}

#[test]
fn the_bytes_a_driver_names_private_are_hidden_in_input_and_feature_reports() {
    let rules = [Private { request: &[0x05, 0x82], at: 0, answer: 2..6 }];
    let mut feature = Event::new(
        Op::FeatureGet,
        "main",
        Some(0x05),
        &[0x05, 0x82, UNIT_ID[0], UNIT_ID[1], UNIT_ID[2], UNIT_ID[3], 0x01],
    );
    feature.report_id = Some(0x05);
    let mut events = vec![
        Event::new(Op::Write, "main", None, &[0x00, 0x05, 0x82]),
        Event::new(Op::Read, "main", None, &[0x05, 0x82, UNIT_ID[0], UNIT_ID[1], UNIT_ID[2], UNIT_ID[3], 0x01]),
        write(&[0x00, 0x05, 0x82]),
        feature,
    ];
    anonymize(&mut events, &rules);
    let json = transcript(events);
    assert_eq!(leaks(&json), Vec::<&str>::new(), "{json}");
}

#[test]
fn the_transcript_names_the_program_and_the_device_only() {
    let json = transcript(reading());
    let value: serde_json::Value = serde_json::from_str(&json).unwrap();
    let mut keys: Vec<&str> = value.as_object().unwrap().keys().map(String::as_str).collect();
    keys.sort_unstable();
    // No path, no host, no user: only what the program is and the device's USB ids and name.
    assert_eq!(keys, ["access", "device", "events", "family", "format", "recorded_by", "version"]);
    let recorded_by = value["recorded_by"].as_str().unwrap();
    assert!(recorded_by.starts_with("PeriHub ") && recorded_by.contains(std::env::consts::OS), "{recorded_by}");
}
