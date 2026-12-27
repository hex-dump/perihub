//! Profile format 10 in 255-byte sectors, the one newer firmware brings: the G502 X PLUS of issue #490 (`046d:c095`
//! firmware MPM 27.01.0022). Its first report, through its LIGHTSPEED receiver, holds a blank profile list and factory
//! profile 1: nothing had been saved to it. The second, with its cable, holds profile 1 as Logitech's Onboard Memory
//! Manager saved it, with the values its owner set there. Another list of this format comes from the G502 X Wireless of
//! issue #125. The others hold the profile before and after PeriHub's own saves with the cable, and after Logitech's tool saved
//! it through the receiver.

use perihub_core::color::Rgb;
use perihub_core::hidpp::profile::{
    ButtonAction, LedEffect, ProfileSettings, crc_ccitt, crc_is_valid, directory_sectors, is_blank_directory,
    parse_directory, write_crc,
};
use serde_json::Value;

const SECTOR_SIZE: usize = 255;
const BUTTONS: usize = 11;
const FORMAT_10: &str = "logitech-g502-x-plus-format10-receiver.json";
/// The same mouse after a profile was saved to it.
const FORMAT_10_SAVED: &str = "logitech-g502-x-plus-format10.json";
/// Later, through its receiver, with 250 Hz saved for the cable and 500 Hz for the receiver.
const FORMAT_10_RECEIVER_500: &str = "logitech-g502-x-plus-format10-receiver-500.json";
/// And with its cable, after PeriHub saved DPI level 3 and the polling rate.
const FORMAT_10_BY_PERIHUB: &str = "logitech-g502-x-plus-format10-by-perihub.json";
/// Later, with its cable, after PeriHub saved Fixed orange (#FF5200) lighting.
const FORMAT_10_BY_PERIHUB_LIGHTING: &str = "logitech-g502-x-plus-format10-by-perihub-lighting.json";
/// Later, through its receiver, after Logitech's Onboard Memory Manager saved DPI level 5 on that connection.
const FORMAT_10_RECEIVER_BY_LOGITECH: &str = "logitech-g502-x-plus-format10-receiver-by-logitech.json";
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
fn nothing_was_saved_to_the_mouse_of_issue_490_at_first() {
    let list = sector(FORMAT_10, 0x0c, 0);
    assert_eq!(list, [0xff; SECTOR_SIZE]);
    assert!(is_blank_directory(&list) && !crc_is_valid(&list));
}

/// The profile list of the G502 X Wireless of issue #125.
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

/// Profile 1 as Logitech's Onboard Memory Manager saved it.
fn saved_profile() -> Vec<u8> {
    sector(FORMAT_10_SAVED, 0x0c, 1)
}

#[test]
fn the_saved_profile_holds_what_was_set_in_logitech_s_software() {
    let (list, saved) = (sector(FORMAT_10_SAVED, 0x0c, 0), saved_profile());
    assert!(crc_is_valid(&list) && crc_is_valid(&saved));
    assert_eq!((&list[..4], list[4]), (&[0, 1, 1, 0][..], 0xff));
    assert_eq!(parse_directory(&list, 5), [true, false, false, false, false]);

    // 250 Hz with the cable, 500 Hz through the receiver; byte 0 says 1000 Hz.
    let wired = ProfileSettings::parse_format10(&saved, BUTTONS, false).unwrap();
    let wireless = ProfileSettings::parse_format10(&saved, BUTTONS, true).unwrap();
    assert_eq!((wired.report_rate_ms, wireless.report_rate_ms, saved[0]), (4, 2, 1));
    assert_eq!(wired.dpi_levels, [400, 850, 1250, 2600, 4800]);
    assert_eq!(saved[86..96], saved[3..13], "X and Y were linked");
    assert_eq!((wired.default_dpi_index, wired.shift_dpi_index), (2, 0));
    assert_eq!(wired.buttons[6], ButtonAction::Mouse { button: 3 });
}

/// The answer of a mouse to the polling rate in use (0x8061, at 0x0e, function 2): an index.
fn rate_in_use(file: &str) -> u8 {
    let path = format!("{}/tests/fixtures/transcripts/{file}", env!("CARGO_MANIFEST_DIR"));
    let transcript: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let answers = transcript["events"].as_array().unwrap().iter().filter(|e| e["op"] == "read");
    let mut found = answers.map(|e| hex(e["data"].as_str().unwrap())).filter(|d| d[2..4] == [0x0e, 0x2b]);
    found.next().expect("the mouse was asked")[4]
}

#[test]
fn what_perihub_saved_to_the_mouse_is_what_its_code_writes() {
    // Before PeriHub's saves: as Logitech's tool left it, but for byte 0 (ff after G HUB had been open) and the CRC.
    let before = sector(FORMAT_10_RECEIVER_500, 0x0c, 1);
    let from_tool = saved_profile();
    let changed = |a: &[u8], b: &[u8]| (0..SECTOR_SIZE).filter(|&i| a[i] != b[i]).collect::<Vec<_>>();
    assert_eq!(changed(&from_tool, &before), [0, 253, 254]);
    assert_eq!(before[0], 0xff);

    // The two saves the tester kept: level 3 from 1250 to 1600, then 1000 Hz.
    let mut after = before.clone();
    let mut settings = ProfileSettings::parse_format10(&after, BUTTONS, false).unwrap();
    assert_eq!(settings.report_rate_ms, 4);
    settings.dpi_levels[2] = 1600;
    settings.apply_format10(&mut after, false).unwrap();
    settings.report_rate_ms = 1;
    settings.apply_format10(&mut after, false).unwrap();
    assert_eq!(after, sector(FORMAT_10_BY_PERIHUB, 0x0c, 1), "byte for byte what the mouse holds");
    assert_eq!(changed(&before, &after), [7, 8, 20, 21, 90, 91, 253, 254]);
    assert_eq!((after[0], after[253], after[254]), (0xff, 0x86, 0x0b));
}

#[test]
fn byte_20_is_the_rate_of_the_receiver_and_byte_21_of_the_cable() {
    // Restarted on its receiver, the mouse runs at the rate of byte 20; on its cable, at that of byte 21.
    let through_receiver = sector(FORMAT_10_RECEIVER_500, 0x0c, 1);
    assert_eq!((through_receiver[20], through_receiver[21], rate_in_use(FORMAT_10_RECEIVER_500)), (2, 1, 2));
    assert_eq!((saved_profile()[20], saved_profile()[21], rate_in_use(FORMAT_10_SAVED)), (2, 1, 1));
}

#[test]
fn only_what_was_set_and_the_blank_function_bytes_differ_from_the_factory_profile() {
    let (factory, saved) = (factory_profile(), saved_profile());
    let known = |i: usize| matches!(i, 3..=12 | 20..=21 | 56..=59 | 86..=95 | 253..=254);
    for i in (0..SECTOR_SIZE).filter(|&i| saved[i] != factory[i] && !known(i)) {
        // The last two bytes of a special function (0x90).
        let slot = i - i % 4;
        assert!((32..76).contains(&i) && i % 4 >= 2 && saved[slot] == 0x90, "byte {i}");
        assert_eq!((factory[i], saved[i]), (0, 0xff), "byte {i}");
    }
}

#[test]
fn saving_the_profile_of_logitech_s_software_unchanged_leaves_every_byte_as_it_is() {
    let before = saved_profile();
    for wireless in [false, true] {
        let mut after = before.clone();
        let settings = ProfileSettings::parse_format10(&before, BUTTONS, wireless).unwrap();
        settings.apply_format10(&mut after, wireless).unwrap();
        assert_eq!(after, before, "wireless: {wireless}");
    }
}

#[test]
fn the_slots_of_levels_that_are_not_used_keep_their_bytes() {
    // Two levels, the other three blank on both axes: made up, nobody has seen such a profile in this format.
    let mut before = saved_profile();
    before[7..13].fill(0xff);
    before[90..96].fill(0xff);
    before[1] = 0;
    write_crc(&mut before);
    let mut settings = ProfileSettings::parse_format10(&before, BUTTONS, false).unwrap();
    assert_eq!(settings.dpi_levels, [400, 850]);
    settings.dpi_levels[0] = 1000;
    let mut after = before.clone();
    settings.apply_format10(&mut after, false).unwrap();
    let changed: Vec<usize> = (0..SECTOR_SIZE).filter(|&i| after[i] != before[i]).collect();
    assert_eq!(changed, [3, 4, 86, 87, 253, 254]);
}

#[test]
fn a_level_without_a_y_gets_one_and_the_others_keep_theirs() {
    // Made up: a Y axis blank on level 4 only, and a Y of its own on level 2.
    let mut before = saved_profile();
    before[88..90].copy_from_slice(&900u16.to_le_bytes());
    before[92..94].fill(0xff);
    write_crc(&mut before);
    let mut settings = ProfileSettings::parse_format10(&before, BUTTONS, false).unwrap();
    settings.dpi_levels[0] = 1000;
    let mut after = before.clone();
    settings.apply_format10(&mut after, false).unwrap();
    let y: Vec<u16> = (0..5).map(|i| u16::from_le_bytes([after[86 + 2 * i], after[87 + 2 * i]])).collect();
    assert_eq!(y, [1000, 900, 1250, 2600, 4800]);
}

#[test]
fn what_would_not_fit_the_format_is_refused_and_leaves_the_sector_alone() {
    let before = saved_profile();
    let settings = |buttons| ProfileSettings::parse_format10(&before, buttons, false).unwrap();
    // The Y axis starts in the 14th button slot.
    let mut after = before.clone();
    settings(13).apply_format10(&mut after, false).unwrap();
    let error = settings(14).apply_format10(&mut after, false).unwrap_err().to_string();
    assert!(error.contains("14 buttons"), "{error}");
    // An interval that is no rate of 0x8061.
    for interval in [0, 3] {
        let odd = ProfileSettings { report_rate_ms: interval, ..settings(BUTTONS) };
        let error = odd.apply_format10(&mut after, false).unwrap_err().to_string();
        assert!(error.contains(&format!("polling interval {interval} ms")), "{error}");
    }
    assert_eq!(after, before);
}

/// Profile 1 of the mouse of issue #490 after its owner saved each lighting effect with Logitech's Onboard Memory
/// Manager 2.7.4428, one after the other, read back from the mouse each time: the effect, both LED blocks (208, 219),
/// both alternate ones (230, 241), byte 252 and the CRC. Nothing else in the profile changed.
#[rustfmt::skip]
fn lighting_from_the_tool() -> Vec<(LedEffect, &'static str, &'static str, u8, u16)> {
    vec![
        (LedEffect::Fixed { color: Rgb::new(0xff, 0, 0) }, "01 ff 00 00 02 00 00 00 00 00 00", "01 7f 00 00 02 00 00 00 00 00 00", 0x00, 0x71c6),
        (LedEffect::Breathing { color: Rgb::new(0, 0xaa, 0xff), period_ms: 5000, brightness: 100 }, "0a 00 aa ff 13 88 00 64 00 00 00", "0a 00 55 7f 13 88 00 32 00 00 00", 0x00, 0x73c7),
        (LedEffect::Cycle { period_ms: 5000, brightness: 100 }, "03 00 00 00 00 00 13 88 64 00 00", "03 00 00 00 00 00 13 88 32 00 00", 0x00, 0x8433),
        (LedEffect::Wave, "04 00 00 00 00 00 00 88 01 64 13", "04 00 00 00 00 00 00 88 01 32 13", 0x03, 0x9adb),
        (LedEffect::NeutronNull, "10 00 00 00 00 00 00 00 64 00 00", "10 00 00 00 00 00 00 00 32 00 00", 0x03, 0x18e2),
        (LedEffect::Off, "00 00 00 00 00 00 00 00 00 00 00", "00 00 00 00 00 00 00 00 00 00 00", 0x00, 0x0c50),
        (LedEffect::PulsarPoint, "0f 00 00 00 00 00 00 00 64 00 00", "0f 00 00 00 00 00 00 00 32 00 00", 0x03, 0x77a9),
    ]
}

/// The profile those effects were saved to: the one PeriHub had saved, with DPI level 3 changed to 2400.
fn profile_before_the_lighting() -> Vec<u8> {
    let mut sector = sector(FORMAT_10_BY_PERIHUB, 0x0c, 1);
    let mut settings = ProfileSettings::parse_format10(&sector, BUTTONS, false).unwrap();
    settings.dpi_levels[2] = 2400;
    settings.apply_format10(&mut sector, false).unwrap();
    sector
}

/// The profile as the mouse held it after each effect of [`lighting_from_the_tool`].
fn profiles_with_each_effect() -> Vec<(LedEffect, Vec<u8>)> {
    let before = profile_before_the_lighting();
    let with = |(effect, block, idle, animation, crc): (LedEffect, &str, &str, u8, u16)| {
        let mut sector = before.clone();
        sector[208..252].copy_from_slice(&[hex(block), hex(block), hex(idle), hex(idle)].concat());
        sector[252] = animation;
        sector[253..].copy_from_slice(&crc.to_be_bytes());
        assert!(crc_is_valid(&sector), "{effect:?}: the CRC the mouse held is that of these bytes");
        (effect, sector)
    };
    lighting_from_the_tool().into_iter().map(with).collect()
}

#[test]
fn each_lighting_effect_is_saved_byte_for_byte_as_logitech_s_tool_saves_it() {
    let mut mouse = profile_before_the_lighting();
    for (effect, expected) in profiles_with_each_effect() {
        let mut settings = ProfileSettings::parse_format10(&mouse, BUTTONS, false).unwrap();
        settings.leds[1] = effect.clone();
        settings.apply_format10(&mut mouse, false).unwrap();
        assert_eq!(mouse, expected, "{effect:?}");
        assert_eq!(ProfileSettings::parse_format10(&mouse, BUTTONS, true).unwrap().leds, [effect.clone(), effect]);
    }
}

#[test]
fn the_lighting_transcript_matches_fixed_orange_saved_by_perihub_byte_for_byte() {
    let mut sector_bytes = profile_before_the_lighting();
    let mut settings = ProfileSettings::parse_format10(&sector_bytes, BUTTONS, false).unwrap();
    let fixed_orange = LedEffect::Fixed { color: Rgb::new(0xff, 0x52, 0x00) };
    settings.leds[1] = fixed_orange.clone();
    settings.apply_format10(&mut sector_bytes, false).unwrap();
    assert_eq!(sector_bytes, sector(FORMAT_10_BY_PERIHUB_LIGHTING, 0x0c, 1));
    assert_eq!((sector_bytes[253], sector_bytes[254]), (0x23, 0x49));
    assert_eq!(
        ProfileSettings::parse_format10(&sector_bytes, BUTTONS, true).unwrap().leds,
        [fixed_orange.clone(), fixed_orange]
    );
}

#[test]
fn logitech_s_tool_saves_through_the_receiver_what_perihub_writes() {
    let before = profile_before_the_lighting();
    let through_receiver = sector(FORMAT_10_RECEIVER_BY_LOGITECH, 0x0c, 1);
    let changed: Vec<usize> = (0..SECTOR_SIZE).filter(|&i| before[i] != through_receiver[i]).collect();
    assert_eq!(changed, [11, 12, 94, 95, 253, 254], "DPI level 5 on X and Y, and the CRC");
    // The profile list is the one the mouse had.
    assert_eq!(sector(FORMAT_10_RECEIVER_BY_LOGITECH, 0x0c, 0), sector(FORMAT_10_BY_PERIHUB_LIGHTING, 0x0c, 0));
    for wireless in [true, false] {
        let mut sector = before.clone();
        let mut settings = ProfileSettings::parse_format10(&sector, BUTTONS, wireless).unwrap();
        assert_eq!(settings.dpi_levels, [400, 850, 2400, 2600, 4800]);
        settings.dpi_levels[4] = 5000;
        settings.apply_format10(&mut sector, wireless).unwrap();
        assert_eq!(sector, through_receiver, "read on the receiver: {wireless}");
    }
}

#[test]
fn the_factory_lighting_is_pulsar_point_and_a_save_of_something_else_leaves_every_lighting_byte() {
    let factory = profile_before_the_lighting();
    let read = ProfileSettings::parse_format10(&factory, BUTTONS, false).unwrap();
    assert_eq!(read.leds, [LedEffect::PulsarPoint, LedEffect::PulsarPoint]);
    // Neutron Null while the mouse is not in use, at full brightness: only the factory profile has that.
    let mut profiles = vec![factory];
    profiles.extend(profiles_with_each_effect().into_iter().map(|(_, sector)| sector));
    for before in profiles {
        let mut after = before.clone();
        let mut settings = ProfileSettings::parse_format10(&before, BUTTONS, false).unwrap();
        settings.dpi_levels[0] = 500;
        settings.apply_format10(&mut after, false).unwrap();
        assert_eq!(after[208..253], before[208..253], "{:?}", settings.leds);
        assert_ne!(after[3..5], before[3..5]);
    }
}

#[test]
fn the_idle_lighting_is_half_as_bright_and_never_the_default_brightness() {
    // 0 means the default, 100: half of 1 must not become that.
    let mut sector = profile_before_the_lighting();
    let mut settings = ProfileSettings::parse_format10(&sector, BUTTONS, false).unwrap();
    settings.leds[1] = LedEffect::Breathing { color: Rgb::new(10, 0, 255), period_ms: 3000, brightness: 1 };
    settings.apply_format10(&mut sector, false).unwrap();
    assert_eq!(sector[219..230], hex("0a 0a 00 ff 0b b8 00 01 00 00 00"));
    assert_eq!(sector[241..252], hex("0a 05 00 7f 0b b8 00 01 00 00 00"));
    settings.leds[1] = LedEffect::Cycle { period_ms: 20000, brightness: 40 };
    settings.apply_format10(&mut sector, false).unwrap();
    assert_eq!((sector[227], sector[249]), (40, 20));
}

#[test]
fn an_effect_other_software_stored_another_way_is_read_and_kept_as_it_is() {
    // Made up: a fixed colour without the 2 in its fifth byte, and an effect nobody has named.
    for (block, effect) in [
        ("01 12 34 56 00 00 00 00 00 00 00", LedEffect::Fixed { color: Rgb::new(0x12, 0x34, 0x56) }),
        ("0b 01 02 03 04 05 06 07 08 09 0a", LedEffect::Raw { bytes: [11, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10] }),
    ] {
        let mut before = profile_before_the_lighting();
        before[219..230].copy_from_slice(&hex(block));
        write_crc(&mut before);
        let settings = ProfileSettings::parse_format10(&before, BUTTONS, false).unwrap();
        assert_eq!(settings.leds, [LedEffect::PulsarPoint, effect]);
        let mut after = before.clone();
        settings.apply_format10(&mut after, false).unwrap();
        assert_eq!(after, before);
    }
}

#[test]
fn lighting_that_cannot_be_saved_is_refused_and_leaves_the_sector_alone() {
    let before = profile_before_the_lighting();
    let current = ProfileSettings::parse_format10(&before, BUTTONS, false).unwrap();
    // Bytes PeriHub cannot name, and the first block alone: the page shows the second.
    for (slot, effect) in [(1, LedEffect::Raw { bytes: [11; 11] }), (0, LedEffect::Off)] {
        let mut settings = current.clone();
        settings.leds[slot] = effect;
        let mut after = before.clone();
        assert!(settings.apply_format10(&mut after, false).is_err(), "slot {slot}");
        assert_eq!(after, before);
    }
    // The other formats: nobody has seen these three effects saved in them.
    for effect in [LedEffect::Wave, LedEffect::PulsarPoint, LedEffect::NeutronNull] {
        let mut after = before.clone();
        let mut settings = ProfileSettings::parse(&before, BUTTONS).unwrap();
        settings.leds[1] = effect;
        let error = settings.apply(&mut after).unwrap_err().to_string();
        assert!(error.contains("lighting effect"), "{error}");
        assert_eq!(after, before);
    }
}
