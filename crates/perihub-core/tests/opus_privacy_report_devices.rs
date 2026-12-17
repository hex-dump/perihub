//! The list of devices PeriHub does not know goes into a public issue. Whatever identifies the unit
//! (serial number, path, user name, host name, a token) must not be in its JSON, in any spelling. The
//! values are canaries: if one shows up in the final text the test fails.

use perihub_core::feature_reports::{FeatureRead, Outcome, Report};
use perihub_core::report_devices::{
    Collection, Entry, NodeDetails, ReportDevice, hide_in_text, hide_serial, unknown_devices,
};

const SERIAL: &str = "SERIAL-CANARY-1234";
const USER: &str = "canary-user";
const HOST: &str = "canary-host";
const TOKEN: &str = "ghu_CANARYTOKEN";

fn utf16(text: &str) -> Vec<u8> {
    text.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Every spelling of the canaries the final text must not have, in lower case.
fn canaries() -> Vec<(String, String)> {
    let (upper, small) = (SERIAL.to_ascii_uppercase(), SERIAL.to_ascii_lowercase());
    let utf16_hex = |text: &str| {
        let bytes = utf16(text);
        hex(&bytes[..bytes.len() - 1])
    };
    vec![
        ("serial".into(), small.clone()),
        ("serial in hex".into(), hex(upper.as_bytes())),
        ("serial in small letters, in hex".into(), hex(small.as_bytes())),
        ("serial as UTF-16, in hex".into(), utf16_hex(&upper)),
        ("serial as UTF-16 in small letters, in hex".into(), utf16_hex(&small)),
        ("first half of the serial in hex".into(), hex(&upper.as_bytes()[..8])),
        ("user name".into(), USER.into()),
        ("host name".into(), HOST.into()),
        ("path".into(), "/home/".into()),
        ("token".into(), TOKEN.to_ascii_lowercase()),
    ]
}

fn leaks(text: &str) -> Vec<String> {
    let lower = text.to_ascii_lowercase();
    canaries().into_iter().filter(|(_, needle)| lower.contains(needle)).map(|(what, _)| what).collect()
}

/// A feature report as a device that writes its serial number into one answers it: "device information",
/// with the firmware version (1.2.3) in front and the serial number after it, as characters or as UTF-16.
fn information(wide: bool) -> Report {
    let mut bytes = vec![0x20, 0x01, 0x02, 0x03];
    bytes.extend(if wide { utf16(SERIAL) } else { SERIAL.as_bytes().to_vec() });
    bytes.resize(48, 0);
    Report { id: 0x20, length: 48, hex: Some(hex(&bytes)) }
}

fn entry(product: &str, features: Option<FeatureRead>) -> Entry {
    Entry {
        vendor_id: 0x1234,
        product_id: 0x0001,
        manufacturer: Some(hide_in_text("Maker".into(), Some(SERIAL))),
        product: Some(hide_in_text(product.into(), Some(SERIAL))),
        bus: "USB",
        collection: Collection { interface: 1, usage_page: 0xFF00, usage: 1 },
        release: Some(0x0100),
        details: NodeDetails { descriptor: None, usb_interfaces: Some(2), features },
    }
}

fn json_of(devices: &[ReportDevice]) -> String {
    serde_json::to_string_pretty(devices).unwrap()
}

#[test]
fn the_serial_number_in_a_feature_report_is_not_in_the_json() {
    let read = FeatureRead { outcome: Outcome::Read, reports: vec![information(false), information(true)] };
    let devices = unknown_devices([entry("Mouse X", Some(hide_serial(read, Some(SERIAL))))]);
    let json = json_of(&devices);
    assert_eq!(leaks(&json), Vec::<String>::new(), "a canary is in the report:\n{json}");
    // The firmware version in front of it, and where the serial number was, are still there.
    assert!(json.contains("20010203xx"), "{json}");
}

#[test]
fn a_name_that_carries_the_serial_number_is_not_in_the_json() {
    let name = format!("Gaming Mouse {SERIAL}");
    let devices = unknown_devices([entry(&name, Some(FeatureRead::new(Outcome::NothingToRead)))]);
    let json = json_of(&devices);
    assert_eq!(leaks(&json), Vec::<String>::new(), "{json}");
    assert_eq!(devices[0].product.as_deref(), Some("Gaming Mouse xx"));
}

#[test]
fn what_is_not_the_serial_number_is_left_alone() {
    // No serial number given by the device, or one that tells no unit apart: nothing is written over.
    let read = FeatureRead { outcome: Outcome::Read, reports: vec![information(false)] };
    assert_eq!(hide_serial(read.clone(), None), read);
    assert_eq!(hide_serial(read.clone(), Some("000000")), read);
    assert_eq!(hide_serial(read.clone(), Some("")), read);
    assert_eq!(hide_in_text("Mouse 000000".into(), Some("000000")), "Mouse 000000");
    let unanswered =
        FeatureRead { outcome: Outcome::StoppedAfterError, reports: vec![Report { id: 1, length: 3, hex: None }] };
    assert_eq!(hide_serial(unanswered.clone(), Some(SERIAL)), unanswered);
}

#[test]
fn the_json_has_no_field_that_could_hold_a_path_or_a_host() {
    // Where the path, the user name and the host name could come from, the list has no field for them.
    let devices = unknown_devices([entry("Mouse X", None)]);
    let value = serde_json::to_value(&devices).unwrap();
    let mut keys: Vec<&str> = value[0].as_object().unwrap().keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        [
            "bus",
            "collections",
            "descriptors",
            "feature_reports",
            "manufacturer",
            "product",
            "product_id",
            "release",
            "usb_interfaces",
            "vendor_id"
        ]
    );
    assert_eq!(leaks(&json_of(&devices)), Vec::<String>::new());
}
