//! Tests on the sectors of a real G604 (memory model 1, profile format 3, 255-byte sectors), from the debug log of
//! issue #43. The same three bindings were in the profile an issue #167 tester had in the mouse.

use perihub_core::hidpp::profile::{ButtonAction, ProfileSettings, SpecialFunction, crc_is_valid};

const BUTTONS: usize = 16;

fn sector(id: u16) -> Vec<u8> {
    let path = format!("{}/tests/fixtures/g604/sector_{id:04x}.bin", env!("CARGO_MANIFEST_DIR"));
    std::fs::read(path).unwrap()
}

#[test]
fn parse_then_apply_is_byte_identical() {
    for id in 1..=5 {
        let original = sector(id);
        assert!(crc_is_valid(&original), "sector {id}");
        let settings = ProfileSettings::parse(&original, BUTTONS).unwrap();
        let mut copy = original.clone();
        settings.apply(&mut copy).unwrap();
        assert_eq!(copy, original, "profile {id}");
    }
}

#[test]
fn the_wheel_controls_have_names() {
    let p = ProfileSettings::parse(&sector(1), BUTTONS).unwrap();
    assert_eq!(p.buttons[3], ButtonAction::Special { function: SpecialFunction::GShift });
    assert_eq!(p.buttons[13], ButtonAction::Special { function: SpecialFunction::ScrollDown });
    assert_eq!(p.buttons[14], ButtonAction::Special { function: SpecialFunction::ScrollUp });
    assert_eq!(p.buttons[15], ButtonAction::Special { function: SpecialFunction::NoAction });
    // Nothing in the profile is left as an unnamed binding.
    for (profile, id) in (1..=5).map(|id| (ProfileSettings::parse(&sector(id), BUTTONS).unwrap(), id)) {
        let raw: Vec<_> = profile
            .buttons
            .iter()
            .chain(&profile.gshift_buttons)
            .filter(|b| matches!(b, ButtonAction::Raw { .. }))
            .collect();
        assert!(raw.is_empty(), "profile {id}: {raw:?}");
    }
}

#[test]
fn a_wheel_control_changed_and_put_back_is_what_it_was() {
    let original = sector(1);
    let mut settings = ProfileSettings::parse(&original, BUTTONS).unwrap();
    settings.buttons[13] = ButtonAction::Mouse { button: 4 };
    settings.buttons[14] = ButtonAction::Special { function: SpecialFunction::DpiUp };
    let mut changed = original.clone();
    settings.apply(&mut changed).unwrap();
    assert_ne!(changed, original);

    let mut back = ProfileSettings::parse(&changed, BUTTONS).unwrap();
    back.buttons[13] = ButtonAction::Special { function: SpecialFunction::ScrollDown };
    back.buttons[14] = ButtonAction::Special { function: SpecialFunction::ScrollUp };
    back.apply(&mut changed).unwrap();
    // The function is the original; the two bytes the mouse ignores come back as 0xFF 0xFF instead of 0xFF 0x00.
    assert_eq!(ProfileSettings::parse(&changed, BUTTONS).unwrap(), ProfileSettings::parse(&original, BUTTONS).unwrap());
}
