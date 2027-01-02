//! The Linux udev rule must grant access to exactly the mice and receivers PeriHub recognizes.

use perihub_core::hidpp::models::MODELS;
use perihub_core::hidpp::receiver::{RECEIVERS, UNIFYING, closed_on_linux};

const RULE: &str = include_str!("../../../packaging/linux/70-perihub.rules");

fn sorted(mut ids: Vec<String>) -> Vec<String> {
    ids.sort();
    ids
}

#[test]
fn udev_rule_matches_mouse_list() {
    let in_rule: Vec<String> = RULE
        .lines()
        .filter(|line| line.contains(r#"ATTRS{idVendor}=="046d""#))
        .map(|line| line.split(r#"ATTRS{idProduct}==""#).nth(1).unwrap()[..4].to_string())
        .collect();
    // Mice without a cable are reached through a receiver only.
    let in_list = MODELS
        .iter()
        .filter(|m| m.has_cable())
        .map(|m| format!("{:04x}", m.product_id))
        .chain([format!("{:04x}", perihub_core::g300::PRODUCT_ID)])
        // Devices with HID++ on their own USB connection, except where that interface carries typing.
        .chain(
            perihub_core::hidpp::direct::DIRECT
                .iter()
                .filter(|m| !m.typing && !m.bluetooth)
                .map(|m| format!("{:04x}", m.product_id)),
        )
        // The G600 and the HID++ 1.0 mice, from the other brands' tables (checked there).
        .chain(perihub_core::peripheral::logitech_g600::MODELS.iter().map(|m| format!("{:04x}", m.product_ids[0])))
        // The HID++ 1.0 mice, from the other brands' tables too.
        .chain(perihub_core::peripheral::logitech_hidpp10::MODELS.iter().map(|m| format!("{:04x}", m.product_ids[0])))
        .collect();
    assert_eq!(sorted(in_rule), sorted(in_list));
}

#[test]
fn udev_rule_opens_a_mouse_over_bluetooth_by_the_hid_device_the_kernel_names_for_it() {
    // A Bluetooth Low Energy mouse has no USB id: its hidraw node hangs under the HID device `0005:VVVV:PPPP.NNNN`.
    let lines: Vec<&str> = RULE.lines().filter(|line| line.contains(r#"KERNELS=="0005:"#)).collect();
    for line in &lines {
        assert!(
            line.starts_with(r#"KERNEL=="hidraw*", KERNELS=="0005:046D:"#) && line.ends_with(r#".*", TAG+="uaccess""#),
            "{line}"
        );
    }
    let in_rule = lines.iter().map(|line| line.split("0005:046D:").nth(1).unwrap()[..4].to_lowercase()).collect();
    let in_list: Vec<String> = MODELS
        .iter()
        .filter_map(|m| m.bluetooth_id)
        .chain(perihub_core::hidpp::direct::DIRECT.iter().filter(|m| m.bluetooth && !m.typing).map(|m| m.product_id))
        .map(|id| format!("{id:04x}"))
        .collect();
    assert_eq!(sorted(in_rule), sorted(in_list));
}

#[test]
fn udev_rule_opens_only_the_hidpp_interface_of_the_receivers() {
    let lines: Vec<&str> = RULE.lines().filter(|line| line.contains(r#"KERNELS=="0003:046D:"#)).collect();
    for line in &lines {
        let id = u16::from_str_radix(&line.split("0003:046D:").nth(1).unwrap()[..4], 16).unwrap();
        // The Nano receiver's HID++ collections are on interface 1, the others' on interface 2.
        let interface = if id == 0xC52F { "01" } else { "02" };
        assert!(line.contains(&format!(r#"ENV{{ID_USB_INTERFACE_NUM}}=="{interface}""#)), "{line}");
    }
    let in_rule = lines.iter().map(|line| line.split("0003:046D:").nth(1).unwrap()[..4].to_lowercase()).collect();
    let in_list = RECEIVERS.iter().filter(|id| !closed_on_linux(**id)).map(|id| format!("{id:04x}")).collect();
    assert_eq!(sorted(in_rule), sorted(in_list));
}

const UNIFYING_RULE: &str = include_str!("../../../packaging/linux/73-perihub-unifying.rules");

#[test]
fn the_optional_unifying_rule_opens_only_their_hidpp_interface() {
    let lines: Vec<&str> = UNIFYING_RULE.lines().filter(|line| line.contains("TAG+=")).collect();
    for line in &lines {
        assert!(line.contains(r#"ENV{ID_USB_INTERFACE_NUM}=="02""#), "{line}");
        assert!(line.contains(r#"KERNELS=="0003:046D:"#), "{line}");
    }
    let in_rule = lines.iter().map(|line| line.split("0003:046D:").nth(1).unwrap()[..4].to_lowercase()).collect();
    let in_list = UNIFYING.iter().map(|id| format!("{id:04x}")).collect();
    assert_eq!(sorted(in_rule), sorted(in_list));
    assert!(UNIFYING_RULE.contains("WARNING"), "the rule explains what it opens");
}

#[test]
fn udev_rule_never_opens_a_unifying_receiver() {
    // In DJ mode, which Linux turns on for Unifying receivers, what is typed on the keyboards
    // paired with them comes through the same interface as HID++: opening it to the user would let
    // any program read it.
    for id in UNIFYING {
        let upper = format!("{id:04X}");
        let lower = format!("{id:04x}");
        for line in RULE.lines().filter(|line| !line.trim_start().starts_with('#')) {
            assert!(!line.contains(&upper) && !line.contains(&lower), "{line}");
        }
    }
}

#[test]
fn udev_rule_opens_only_the_control_interface_of_the_corsair_devices() {
    use perihub_core::corsair::models::MODELS as CORSAIR;
    let lines: Vec<&str> = RULE.lines().filter(|line| line.contains(r#"ATTRS{idVendor}=="1b1c""#)).collect();
    for line in &lines {
        // Legacy Corsair mice without a keyboard collection on interface 0 (SCIMITAR RGB, HARPOON RGB) are asked on
        // interface 1 and answer on interface 0 (a mouse's movements and clicks only): their rules open the whole
        // mouse. SCIMITAR PRO RGB (1b3e) has a keyboard collection on interface 0 and opens only interface 1.
        if line.contains(r#"ATTRS{idProduct}=="1b1e""#) || line.contains(r#"ATTRS{idProduct}=="1b3c""#) {
            assert!(!line.contains("ID_USB_INTERFACE_NUM"), "{line}");
            continue;
        }
        if line.contains(r#"ATTRS{idProduct}=="1b11""#) {
            assert!(line.contains(r#"ATTRS{bcdDevice}=="0308""#), "{line}");
        }
        assert!(line.contains(r#"ENV{ID_USB_INTERFACE_NUM}=="01""#), "{line}");
    }
    let in_rule =
        lines.iter().map(|line| line.split(r#"ATTRS{idProduct}==""#).nth(1).unwrap()[..4].to_string()).collect();
    let in_list = CORSAIR
        .iter()
        .map(|m| format!("{:04x}", m.product_id))
        .chain(perihub_core::corsair::models::RECEIVERS.iter().map(|(id, _)| format!("{id:04x}")))
        // The K95 RGB, K55 RGB, K70 RGB MK.2, SCIMITAR RGB, HARPOON RGB and SCIMITAR PRO RGB, of the older protocol, are models of the other brands' drivers.
        .chain(
            perihub_core::peripheral::models()
                .filter(|m| m.vendor_id == 0x1B1C)
                .flat_map(|m| m.product_ids.iter().map(|id| format!("{id:04x}"))),
        )
        .collect();
    assert_eq!(sorted(in_rule), sorted(in_list));
}

#[test]
fn udev_rule_opens_only_interface_1_of_the_g300() {
    let lines: Vec<&str> = RULE.lines().filter(|line| line.contains(r#"ATTRS{idProduct}=="c246""#)).collect();
    assert_eq!(lines.len(), 1);
    assert!(lines[0].contains(r#"ENV{ID_USB_INTERFACE_NUM}=="01""#));
}

#[test]
fn udev_rule_matches_the_other_brands_tables() {
    use perihub_core::peripheral::models;
    // The Wraith W60 is opened on Linux only by a rule the user turns on, not by this one: its
    // configuration collection can carry how far each key is pressed. Corsair's lines are checked above,
    // with the Bragi devices'.
    for vendor in perihub_core::peripheral::vendors().filter(|&v| v != 0x2E3C && v != 0x1B1C) {
        let tag = format!(r#"ATTRS{{idVendor}}=="{vendor:04x}""#);
        let lines: Vec<&str> = RULE.lines().filter(|l| !l.trim_start().starts_with('#') && l.contains(&tag)).collect();
        // Devices of the same vendor handled by PeriHub's own drivers (the Apex 3 TKL).
        let others = ["1622"];
        let mut in_rule: Vec<String> = lines
            .iter()
            .map(|l| l.split(r#"ATTRS{idProduct}==""#).nth(1).unwrap()[..4].to_string())
            .filter(|id| !(vendor == 0x1038 && others.contains(&id.as_str())))
            .collect();
        let mut in_tables = Vec::new();
        for model in models().filter(|m| m.vendor_id == vendor) {
            // Models PeriHub does not open on Linux have no line (checked below).
            if !perihub_core::peripheral::opened_on_linux(model) {
                continue;
            }
            for id in model.product_ids {
                let id = format!("{id:04x}");
                let line = lines.iter().find(|l| l.contains(&format!(r#"ATTRS{{idProduct}}=="{id}""#))).unwrap();
                match model.interface {
                    // Only the interface a source names.
                    Some(n) => assert!(line.contains(&format!(r#"ENV{{ID_USB_INTERFACE_NUM}}=="{n:02}""#)), "{line}"),
                    None => assert!(!line.contains("ID_USB_INTERFACE_NUM"), "{line}"),
                }
                in_tables.push(id);
            }
        }
        // Logitech's other lines are the HID++ mice and receivers, checked against their own lists.
        if vendor == 0x046D {
            in_rule.retain(|id| in_tables.contains(id));
        }
        in_rule.sort();
        in_tables.sort();
        assert_eq!(in_rule, in_tables, "vendor {vendor:04x}");
    }
}

#[test]
fn udev_rule_opens_only_the_hidpp_interface_of_the_logitech_usb_devices() {
    for m in perihub_core::hidpp::direct::DIRECT {
        let usb_tag = format!(r#"ATTRS{{idProduct}}=="{:04x}""#, m.product_id);
        let usb_lines: Vec<&str> =
            RULE.lines().filter(|l| !l.trim_start().starts_with('#') && l.contains(&usb_tag)).collect();
        if m.bluetooth {
            assert!(usb_lines.is_empty(), "{usb_lines:?}");
            let bt_tag = format!(r#"KERNELS=="0005:046D:{:04X}.*""#, m.product_id);
            let bt_lines: Vec<&str> =
                RULE.lines().filter(|l| !l.trim_start().starts_with('#') && l.contains(&bt_tag)).collect();
            assert_eq!(bt_lines.len(), usize::from(!m.typing), "{bt_lines:?}");
        } else if m.typing {
            assert!(usb_lines.is_empty(), "{usb_lines:?}");
        } else {
            assert_eq!(usb_lines.len(), 1);
            assert!(
                usb_lines[0].contains(&format!(r#"ENV{{ID_USB_INTERFACE_NUM}}=="{:02}""#, m.interface)),
                "{}",
                usb_lines[0]
            );
        }
    }
}

#[test]
fn udev_rule_never_opens_the_asus_omni_receiver() {
    for line in RULE.lines().filter(|l| !l.trim_start().starts_with('#')) {
        assert!(!line.contains(r#"ATTRS{idProduct}=="1ace""#), "{line}");
    }
}

#[test]
fn udev_rule_never_opens_the_wraith_keyboard() {
    for line in RULE.lines().filter(|l| !l.trim_start().starts_with('#')) {
        assert!(!line.contains(r#"ATTRS{idVendor}=="2e3c""#), "{line}");
    }
}

#[test]
fn udev_rule_never_opens_an_evision_keyboard() {
    // Their vendor collection shares interface 1 with a keyboard collection: one hidraw node carries both.
    use perihub_core::peripheral::{Protocol, models, opened_on_linux};
    let keyboards: Vec<_> = models().filter(|m| matches!(m.protocol, Protocol::Evision(_))).collect();
    assert!(keyboards.len() > 2);
    for model in keyboards {
        assert!(!opened_on_linux(model), "{}", model.name);
        for id in model.product_ids {
            let tag = format!(r#"ATTRS{{idVendor}}=="{:04x}", ATTRS{{idProduct}}=="{id:04x}""#, model.vendor_id);
            assert!(!RULE.lines().any(|l| !l.trim_start().starts_with('#') && l.contains(&tag)), "{}", model.name);
        }
    }
}

#[test]
fn udev_rule_never_opens_the_sinowealth_keyboard() {
    // Their vendor collections share interface 1 with a keyboard collection (issues #361, #558): one hidraw node
    // carries both.
    use perihub_core::peripheral::{find, opened_on_linux};
    for id in [0x013Bu16, 0x010C] {
        assert!(!opened_on_linux(find(0x258A, id).unwrap()), "{id:04x}");
        let tag = format!(r#"ATTRS{{idProduct}}=="{id:04x}""#);
        for line in RULE.lines().filter(|l| !l.trim_start().starts_with('#')) {
            assert!(!line.contains(&tag), "{line}");
        }
    }
}

#[test]
fn udev_rule_opens_only_interface_1_of_the_steelseries_apex_keyboards() {
    // Interface 1 is the vendor collection (usage page ffc0); interfaces 0, 2 and 3 carry the keyboard, the mouse and the
    // media keys, and interface 4 a second vendor collection that PeriHub never uses.
    use perihub_core::peripheral::{Protocol, models, opened_on_linux};
    let keyboards: Vec<_> = models().filter(|m| matches!(m.protocol, Protocol::SteelSeriesApex(_))).collect();
    assert_eq!(keyboards.len(), 5);
    for model in keyboards {
        assert!(opened_on_linux(model), "{}", model.name);
        assert_eq!((model.interface, model.usage_page), (Some(1), Some(0xFFC0)), "{}", model.name);
        for id in model.product_ids {
            let tag = format!(r#"ATTRS{{idVendor}}=="{:04x}", ATTRS{{idProduct}}=="{id:04x}""#, model.vendor_id);
            let lines: Vec<&str> =
                RULE.lines().filter(|l| !l.trim_start().starts_with('#') && l.contains(&tag)).collect();
            assert_eq!(lines.len(), 1, "{}", model.name);
            assert!(lines[0].contains(r#"ENV{ID_USB_INTERFACE_NUM}=="01""#), "{}", lines[0]);
        }
    }
}

#[test]
fn udev_rule_never_opens_the_logitech_g213() {
    // Its HID++ collection (usage page ff43) shares interface 1 with two keyboard collections: one hidraw node carries
    // all three, so what is typed would reach any program that could open it.
    let g213 = perihub_core::peripheral::find(0x046D, 0xC336).expect("a model");
    assert_eq!(g213.interface, Some(1));
    assert!(!perihub_core::peripheral::opened_on_linux(g213));
    for line in RULE.lines().filter(|l| !l.trim_start().starts_with('#')) {
        assert!(!line.contains(r#"ATTRS{idProduct}=="c336""#), "{line}");
    }
}

#[test]
fn udev_rule_never_opens_the_sinowealth_receiver() {
    // Its vendor collections share interface 1 with a keyboard collection (issue #332), and several products share the id.
    let receiver = perihub_core::peripheral::find(0x258A, 0x002F).expect("a model");
    assert_eq!(receiver.interface, Some(1));
    assert!(!perihub_core::peripheral::opened_on_linux(receiver));
    for line in RULE.lines().filter(|l| !l.trim_start().starts_with('#')) {
        assert!(!line.contains(r#"ATTRS{idVendor}=="258a", ATTRS{idProduct}=="002f""#), "{line}");
    }
}

#[test]
fn udev_rule_never_opens_a_razer_keyboard_whose_interface_may_carry_typing() {
    use perihub_core::peripheral::{Protocol, models, opened_on_linux};
    let keyboards: Vec<_> = models().filter(|m| matches!(m.protocol, Protocol::RazerKeyboard(_))).collect();
    assert!(keyboards.len() > 2);
    for model in keyboards {
        for id in model.product_ids {
            let tag = format!(r#"ATTRS{{idVendor}}=="1532", ATTRS{{idProduct}}=="{id:04x}""#);
            let opened = RULE.lines().any(|l| !l.trim_start().starts_with('#') && l.contains(&tag));
            assert_eq!(opened, opened_on_linux(model), "{} {id:04x}", model.name);
            // Only the BlackWidow V4 Mini HyperSpeed (interface 3, issue #24), Tartarus V2 (interface 2, issue #347) and Tartarus Pro (interface 2, issue #663).
            assert_eq!(opened, matches!(id, 0x02B9 | 0x02BA | 0x022B | 0x0244), "{} {id:04x}", model.name);
        }
    }
}

#[test]
fn udev_rule_never_opens_the_mchose_receiver() {
    // Its interface 2 holds the vendor collection PeriHub asks (ff01) and the firmware updater (ff0b): one hidraw node
    // carries both.
    let receiver = perihub_core::peripheral::find(0x3837, 0x100B).expect("a model");
    assert!(!perihub_core::peripheral::opened_on_linux(receiver));
    for line in RULE.lines().filter(|l| !l.trim_start().starts_with('#')) {
        assert!(!line.contains(r#"ATTRS{idVendor}=="3837""#), "{line}");
    }
}

#[test]
fn udev_rule_never_opens_the_attack_shark_x11() {
    // The collection PeriHub asks also has report 10, which restarts the mouse in its bootloader even when it is only read.
    for id in [0xFA60, 0xFA55] {
        let mouse = perihub_core::peripheral::find(0x1D57, id).expect("a model");
        assert!(!perihub_core::peripheral::opened_on_linux(mouse));
    }
    for line in RULE.lines().filter(|l| !l.trim_start().starts_with('#')) {
        assert!(!line.contains(r#"ATTRS{idVendor}=="1d57""#), "{line}");
    }
}
