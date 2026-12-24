//! Profile format 10 in 255-byte sectors, the one newer firmware brings: the G502 X PLUS of issue #490 (`046d:c095`
//! through its LIGHTSPEED receiver, firmware MPM 27.01.0022). Nothing was ever saved to that mouse, so its report
//! holds a blank profile list and factory profile 1. The list of a mouse that was saved to in this format comes from
//! the G502 X Wireless of issue #125. **Nobody has seen a profile saved in format 10**: these tests say what the
//! factory profile holds and what PeriHub changes in it, not that a saved profile has the same layout.

use perihub_core::hidpp::profile::{
    LedEffect, ProfileSettings, crc_ccitt, crc_is_valid, directory_sectors, is_blank_directory, parse_directory,
    write_crc,
};
use serde_json::Value;

const SECTOR_SIZE: usize = 255;
const BUTTONS: usize = 11;
const FORMAT_10: &str = "logitech-g502-x-plus-format10-receiver.json";
const FORMAT_5: &str = "logitech-g502-x-plus-receiver.json";

fn hex(text: &str) -> Vec<u8> {
    text.split_whitespace().map(|b| u8::from_str_radix(b, 16).unwrap_or(0)).collect()
}

/// A sector as the mouse of a transcript sent it: every read (function 5) of 0x8100, which is at `feature` in its
/// feature table, to `id`. The last read, at 0xEF, overlaps the one before it and must agree with it.
fn sector(file: &str, feature: u8, id: u16) -> Vec<u8> {
    let path = format!("{}/tests/fixtures/transcripts/{file}", env!("CARGO_MANIFEST_DIR"));
    let transcript: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let events = transcript["events"].as_array().unwrap();
    let mut bytes: Vec<Option<u8>> = vec![None; SECTOR_SIZE];
    for pair in events.windows(2).filter(|p| p[0]["op"] == "write" && p[1]["op"] == "read") {
        let mut sent = hex(pair[0]["data"].as_str().unwrap());
        sent.resize(8, 0);
        if sent[2..4] != [feature, 0x5b] || u16::from_be_bytes([sent[4], sent[5]]) != id {
            continue;
        }
        let offset = u16::from_be_bytes([sent[6], sent[7]]) as usize;
        let mut got = hex(pair[1]["data"].as_str().unwrap());
        got.resize(20, 0);
        for (i, &byte) in got[4..20].iter().enumerate().filter(|(i, _)| offset + i < SECTOR_SIZE) {
            let slot = &mut bytes[offset + i];
            assert!(slot.is_none_or(|b| b == byte), "sector {id:#06x}: two reads disagree at {}", offset + i);
            *slot = Some(byte);
        }
    }
    bytes.into_iter().map(|b| b.expect("every byte of the sector was read")).collect()
}

fn factory_profile() -> Vec<u8> {
    sector(FORMAT_10, 0x0c, 0x0101)
}

#[test]
fn the_factory_profile_is_byte_for_byte_the_one_of_format_5() {
    let factory = factory_profile();
    assert_eq!(factory, sector(FORMAT_5, 0x0b, 0x0101));
    assert!(!crc_is_valid(&factory), "factory sectors have no CRC");
}

#[test]
fn nothing_was_ever_saved_to_the_mouse_of_issue_490() {
    let list = sector(FORMAT_10, 0x0c, 0);
    assert_eq!(list, [0xff; SECTOR_SIZE]);
    assert!(is_blank_directory(&list) && !crc_is_valid(&list));
}

/// The one thing seen that was written in format 10: the profile list of the G502 X Wireless of issue #125.
#[test]
fn the_profile_list_of_issue_125_has_the_entries_and_the_crc_of_the_other_formats() {
    let mut list = vec![0xff; SECTOR_SIZE];
    list[..20].copy_from_slice(&hex("00 01 01 ff 00 02 00 ff 00 03 00 ff 00 04 00 ff 00 05 00 ff"));
    list[253..].copy_from_slice(&[0x40, 0x37]);
    assert_eq!(crc_ccitt(&list[..253]), 0x4037);
    assert!(crc_is_valid(&list));
    assert_eq!(parse_directory(&list, 5), [true, false, false, false, false]);
    assert_eq!(directory_sectors(&list, 5), [1, 2, 3, 4, 5]);
}

#[test]
fn a_save_on_top_of_the_factory_profile_keeps_what_perihub_does_not_describe() {
    let mut before = factory_profile();
    write_crc(&mut before);
    let read = ProfileSettings::parse(&before, BUTTONS).unwrap();
    assert_eq!((read.report_rate_ms, &read.dpi_levels[..]), (1, &[800, 1200, 1600, 2400, 3200][..]));
    let unknown = LedEffect::Raw { bytes: [0x0f, 0, 0, 0, 0, 0, 0, 0, 0x64, 0, 0] };
    assert_eq!(read.leds, [unknown.clone(), unknown]);

    let mut after = before.clone();
    read.apply(&mut after).unwrap();
    assert_eq!(after, before, "written back unchanged");

    // The largest value the mouse offers (44000 DPI, ABE0) fits the two bytes of a level.
    let mut settings = read.clone();
    settings.dpi_levels[2] = 44000;
    settings.apply(&mut after).unwrap();
    let changed: Vec<usize> = (0..SECTOR_SIZE).filter(|&i| after[i] != before[i]).collect();
    assert_eq!(changed, [7, 8, 253, 254]);
    assert_eq!(after[7..9], [0xe0, 0xab]);
    assert_eq!(ProfileSettings::parse(&after, BUTTONS).unwrap(), settings);
    // The LED blocks (0x0F at 208 and 219), the alternate ones (0x10 at 230 and 241) and byte 252.
    assert_eq!((after[208], after[219], after[230], after[241], after[252]), (0x0f, 0x0f, 0x10, 0x10, 0x03));
    assert!(crc_is_valid(&after));
}
