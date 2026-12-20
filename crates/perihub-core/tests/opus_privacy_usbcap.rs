//! A USB recording must not carry a unit's serial number into the text of a device request, whichever
//! way the device hands it over: the string descriptor (left out by design) or the same serial number
//! inside a report that is kept because it is vendor-defined. The serial number here is a canary:
//! if it shows up in the final text, in any of its spellings, the test fails.

use perihub_core::usbcap::pcap::{Frame, Link};
use perihub_core::usbcap::{Step, Target, summarize};

const SERIAL: &str = "SERIAL-CANARY-1234";
const T: i64 = 1_800_000_000_000_000;

/// A USBPcap frame: its 27-byte header (28 for a control transfer, with its stage), then the data.
fn usbpcap(time_us: i64, irp: u64, address: u16, endpoint: u8, transfer: u8, stage: Option<u8>, data: &[u8]) -> Frame {
    let header: u16 = if stage.is_some() { 28 } else { 27 };
    let from_device = stage.map_or(endpoint & 0x80 != 0, |s| s != 0);
    let mut d = Vec::new();
    d.extend_from_slice(&header.to_le_bytes());
    d.extend_from_slice(&irp.to_le_bytes());
    d.extend_from_slice(&0u32.to_le_bytes());
    d.extend_from_slice(&0u16.to_le_bytes());
    d.push(u8::from(from_device));
    d.extend_from_slice(&2u16.to_le_bytes());
    d.extend_from_slice(&address.to_le_bytes());
    d.push(endpoint);
    d.push(transfer);
    d.extend_from_slice(&(data.len() as u32).to_le_bytes());
    d.extend(stage);
    d.extend_from_slice(data);
    Frame { time_us, data: d }
}

/// A control request and its answer.
fn control(time_us: i64, irp: u64, setup: [u8; 8], answer: &[u8]) -> [Frame; 2] {
    [usbpcap(time_us, irp, 6, 0x80, 2, Some(0), &setup), usbpcap(time_us + 100, irp, 6, 0x80, 2, Some(3), answer)]
}

fn utf16(text: &str) -> Vec<u8> {
    text.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

/// A string descriptor: its length, its type 3, the text in UTF-16LE.
fn string_descriptor(text: &str) -> Vec<u8> {
    let body = utf16(text);
    [vec![2 + body.len() as u8, 3], body].concat()
}

fn get_string(index: u8) -> [u8; 8] {
    [0x80, 0x06, index, 0x03, 0x09, 0x04, 0xFF, 0x00]
}

/// 1234:5678 with iManufacturer 1, iProduct 2 and iSerialNumber `serial_index`, and one vendor-specific
/// interface (0) whose interrupt IN endpoint is 0x82.
fn device_descriptor(serial_index: u8) -> Vec<u8> {
    vec![0x12, 0x01, 0x00, 0x02, 0x00, 0x00, 0x00, 0x40, 0x34, 0x12, 0x78, 0x56, 0x00, 0x01, 1, 2, serial_index, 1]
}

const CONFIG: &[u8] = &[
    0x09, 0x02, 0x19, 0x00, 0x01, 0x01, 0x00, 0xA0, 0x32, // configuration
    0x09, 0x04, 0x00, 0x00, 0x01, 0xFF, 0x00, 0x00, 0x00, // interface 0: vendor-specific
    0x07, 0x05, 0x82, 0x03, 0x40, 0x00, 0x01, // endpoint 0x82, interrupt IN
];

fn target() -> Target {
    Target { vendor_id: 0x1234, product_id: 0x5678, addresses: vec![(2, 6)], ..Default::default() }
}

/// Every way the canary can be written in the final text: as characters in either case, as the hex of
/// those bytes, and as the hex of the UTF-16 a string descriptor uses.
fn leaks(text: &str) -> Vec<String> {
    let lower = text.to_ascii_lowercase();
    let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
    let (upper, small) = (SERIAL.to_ascii_uppercase(), SERIAL.to_ascii_lowercase());
    let spelled = [
        ("characters".to_string(), small.clone()),
        ("hex".to_string(), hex(upper.as_bytes())),
        ("hex in small letters".to_string(), hex(small.as_bytes())),
        // Without its last zero byte: a run of zeros at the end of a report is written as (00×N).
        ("hex of UTF-16".to_string(), hex(&utf16(&upper)[..utf16(&upper).len() - 1])),
        ("hex of UTF-16 in small letters".to_string(), hex(&utf16(&small)[..utf16(&small).len() - 1])),
        // Whatever part of it a person could still read: the unit's own words.
        ("its first half".to_string(), small[..8].to_string()),
        ("its first half in hex".to_string(), hex(&upper.as_bytes()[..8])),
        ("its first half in hex, small letters".to_string(), hex(&small.as_bytes()[..8])),
    ];
    spelled.into_iter().filter(|(_, needle)| lower.contains(needle)).map(|(how, _)| how).collect()
}

/// The recording of a device that tells its serial number in three ways: its string descriptor, an
/// answer on its vendor-defined endpoint, and a GET_REPORT feature answer (both with the serial number
/// as the device wrote it into a "device information" report, once in capitals, once as UTF-16).
fn recording(serial_index: u8) -> Vec<Frame> {
    let mut report = vec![0x01];
    report.extend_from_slice(SERIAL.as_bytes());
    report.resize(32, 0);
    let mut feature = vec![0x05, 0xAA];
    feature.extend_from_slice(&utf16(&SERIAL.to_ascii_lowercase()));
    feature.resize(48, 0);
    let mut frames = Vec::new();
    frames.extend(control(T, 1, [0x80, 0x06, 0x00, 0x01, 0x00, 0x00, 0x12, 0x00], &device_descriptor(serial_index)));
    frames.extend(control(T + 1_000, 2, [0x80, 0x06, 0x00, 0x02, 0x00, 0x00, 0x19, 0x00], CONFIG));
    frames.extend(control(T + 2_000, 3, get_string(0), &[4, 3, 9, 4]));
    frames.extend(control(T + 3_000, 4, get_string(1), &string_descriptor("Maker")));
    frames.extend(control(T + 4_000, 5, get_string(2), &string_descriptor("Gaming Mouse")));
    frames.extend(control(T + 5_000, 6, get_string(3), &string_descriptor(SERIAL)));
    frames.push(usbpcap(T + 10_000, 7, 6, 0x82, 1, None, &report));
    frames.extend(control(T + 20_000, 8, [0xA1, 0x01, 0x05, 0x03, 0x00, 0x00, 0x30, 0x00], &feature));
    frames
}

#[test]
fn the_serial_number_never_reaches_the_text_of_a_recording() {
    let text = summarize(Link::UsbPcap, &recording(3), &target(), &[], "USBPcap").text;
    // The string descriptor of the serial number is left out, and the other two are shown...
    assert!(!text.contains("GET_DESCRIPTOR string 3"), "{text}");
    assert!(text.contains("GET_DESCRIPTOR string 2"), "{text}");
    // ...and so is the serial number wherever else the device wrote it.
    assert_eq!(leaks(&text), Vec::<String>::new(), "the serial number is in the text:\n{text}");
    // What is around it is still there: the report ids, the shape of the answer, where the serial was.
    assert!(text.contains("← in ep82 if0: 01xx"), "{text}");
    assert!(text.contains("← GET_REPORT feature id 05 if0: 05aa"), "{text}");
}

#[test]
fn a_serial_number_in_the_product_string_slot_is_hidden_too() {
    // A device that gives its product and its serial number the same string index.
    let mut frames = recording(2);
    frames.extend(control(T + 30_000, 9, get_string(2), &string_descriptor(SERIAL)));
    let text = summarize(Link::UsbPcap, &frames, &target(), &[], "USBPcap").text;
    assert!(!text.contains("GET_DESCRIPTOR string 2"), "the serial's string index is never shown:\n{text}");
    assert_eq!(leaks(&text), Vec::<String>::new(), "{text}");
}

#[test]
fn a_serial_number_that_tells_no_unit_apart_does_not_damage_the_bytes_around_it() {
    // Some devices have "000000" or one repeated character: nothing to hide, and hiding it would
    // write xx over a harmless field of the report.
    let mut frames = recording(3);
    frames.retain(|f| f.time_us != T + 5_000 && f.time_us != T + 5_100);
    frames.extend(control(T + 5_000, 6, get_string(3), &string_descriptor("000000")));
    let mut report = vec![0x01];
    report.extend_from_slice(b"000000");
    report.resize(32, 0);
    frames.push(usbpcap(T + 11_000, 70, 6, 0x82, 1, None, &report));
    let text =
        summarize(Link::UsbPcap, &frames, &target(), &[Step { at_ms: T / 1000, name: "Read".into() }], "USBPcap").text;
    assert!(text.contains("01303030303030"), "{text}");
}

#[test]
fn the_serial_number_the_system_gives_is_hidden_when_the_recording_never_read_its_string() {
    // Linux: the recording starts after the device was enumerated, so no string descriptor is in it.
    let mut frames = recording(3);
    frames.retain(|f| !(T + 5_000..T + 5_200).contains(&f.time_us));
    let none = summarize(Link::UsbPcap, &frames, &target(), &[], "usbmon").text;
    assert!(!leaks(&none).is_empty(), "without the serial number from the system nothing tells what to hide");
    let known = Target { serial: Some(SERIAL.into()), ..target() };
    let text = summarize(Link::UsbPcap, &frames, &known, &[], "usbmon").text;
    assert_eq!(leaks(&text), Vec::<String>::new(), "{text}");
}

#[test]
fn the_text_says_when_it_hid_the_serial_number_without_repeating_it() {
    let text = summarize(Link::UsbPcap, &recording(3), &target(), &[], "USBPcap").text;
    assert!(text.contains("serial number"), "{text}");
    assert!(text.contains("written as xx"), "{text}");
}
