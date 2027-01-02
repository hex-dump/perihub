//! packaging/linux/70-perihub.rules: one rule per USB id the device list opens.

use std::fmt::Write;

use perihub_core::hidpp::receiver;

use crate::catalog::{Access, Device, Level};

pub const PATH: &str = "packaging/linux/70-perihub.rules";

const PREAMBLE: &str = r#"# PeriHub: give the user with the active session access to the HID configuration interfaces.
# Manual install:
#   sudo cp 70-perihub.rules /etc/udev/rules.d/ && sudo udevadm control --reload && sudo udevadm trigger

# Interface numbers (most systems already import them in 60-persistent-hidraw.rules).
KERNEL=="hidraw*", SUBSYSTEMS=="usb", ENV{ID_USB_INTERFACE_NUM}=="", IMPORT{builtin}="usb_id""#;

/// What each section of the rule says about the interfaces it opens. A new family needs one: the
/// generator stops until it is written.
fn header(family: &str) -> &'static str {
    match family {
        "apex" => {
            r#"SteelSeries Apex 3 TKL: only the configuration interface (lighting, brightness, key mapping).
The interfaces that report key presses stay closed: see 71-perihub-keys.rules."#
        }
        "logitech-onboard" => {
            r#"Logitech mice with onboard memory (supported, experimental or read-only by the memory format each one
reports): the whole mouse. Their HID++ collection shares an interface with the mouse's movements and the
keys assigned to its buttons, so that interface is readable too; keyboards stay closed."#
        }
        "logitech-direct" => {
            r#"Logitech devices with HID++ on their own connection, without a receiver (read only or
experimental, untested): only the interface with their HID++ collections (usage page ff43), or the
Bluetooth node of a mouse that carries no typing. A device whose HID++ collections share a node with what
is typed on it is left out: one hidraw node holds both."#
        }
        "lightspeed" => {
            r#"LIGHTSPEED receivers, for wireless Logitech mice (read-only until they are tested): only the
receiver's own HID++ interface (02). Movements and typing arrive on its other interfaces, which
stay closed, and so do the devices that Linux creates for the mice paired with it."#
        }
        "bolt" => r#"Logi Bolt receiver: PeriHub only reads what is paired with it, for test reports."#,
        "unifying" => {
            r#"Unifying receivers (c52b, c532) are left out on purpose. Linux puts them in DJ mode, where what is
typed on the keyboards paired with them arrives on the same interface as HID++ (02): opening it
to the user would let any program running as the user read that typing. PeriHub offers the
optional 73-perihub-unifying.rules, with that warning, and reads them where another rule already
opens them, such as Solaar's."#
        }
        "nano" => {
            r#"Nano receiver (c52f), for office mice such as the M325 (read only): its HID++ interface (01). Linux's
hid-logitech-dj drives it as a receiver for a mouse only, and the collections of a test report (issue #428) show
no keyboard there, only the consumer keys and HID++."#
        }
        "g300" => {
            r#"Logitech G300 (read only): interface 1, which holds its profiles. It also has a keyboard collection,
which sends only the keys assigned to the mouse's own buttons."#
        }
        "corsair-mouse" => {
            r#"Corsair mice (experimental, untested), on their USB cable: only the control interface; the others report movements and clicks."#
        }
        "corsair-keyboard" => {
            r#"Corsair keyboards (experimental, untested), on their USB cable: only the control interface (1). Key presses arrive on
interface 0, and in software mode on interface 2 (OpenLinkHub): both stay closed."#
        }
        "k55-rgb" => {
            r#"Corsair keyboards of the older protocol (experimental lighting, untested; facts from ckb-next and OpenRGB): the K55 RGB's
control interface (1, usage page ffc2), which holds nothing else. Key presses arrive on interface 0, which stays closed."#
        }
        "k70-rgb-mk2" => {
            r#"Corsair K70 RGB MK.2 and K95 RGB, keyboards of the older protocol (read only; facts from ckb-next and OpenRGB):
their control interface (1, usage page ffc2), which holds nothing else. Key presses arrive on interface 0, which stays
closed. For the K95 RGB (1b1c:1b11), only bcdDevice 0308 (firmware 3.08, verified in #645) is opened: earlier revisions
(1.30 and 2.05) put a keyboard collection or an unverified 112-byte descriptor on interface 1."#
        }
        "scimitar-rgb" => {
            r#"Corsair mice of the older protocol (SCIMITAR RGB supported, HARPOON RGB read only, SCIMITAR PRO RGB read only
identification; USB recordings of iCUE, facts from ckb-next and OpenRGB): SCIMITAR RGB and HARPOON RGB open the whole
mouse because they are asked on interface 1 (usage page ffc2) and answer on interface 0 (report 0e), which carries only
the mouse's movements and clicks, never what is typed on a keyboard. SCIMITAR PRO RGB (1b1c:1b3e) has a keyboard
collection (0001/0006, report 10) on interface 0, so only its control interface (1, usage page ffc2) is opened."#
        }
        "corsair-receiver" => r#"Corsair wireless receivers (experimental, untested): only the control interface."#,
        "asus" => {
            r#"ASUS ROG and TUF mice (experimental, untested; protocol from libratbag). The configuration collection
shares its interface with the mouse's movements and the keys assigned to its buttons, as on the
Logitech mice above. Where no source names that interface, the whole mouse is opened. The ROG Omni
receiver (0b05:1ace) is left out: it is shared with other devices and may carry a keyboard's typing."#
        }
        "steelseries-mice" => {
            r#"SteelSeries mice (experimental, except the Rival 700 / 710, tested; commands from rivalcfg): only the interface rivalcfg sends
to. On the mice where that is interface 0 it also carries the mouse's movements and clicks, as on
the Logitech mice above. The 2.4 GHz receivers listed are the mice's own, not shared ones."#
        }
        "steelseries-apex" => {
            r#"SteelSeries Apex Pro, Apex 7, Apex 7 TKL, Apex 5 and Apex 9 TKL (experimental, except the Apex Pro; facts from
OpenRGB and, for the OLED display of the first-generation models, apex-tux): only interface 1, the vendor
collection (usage page ffc0) of their lighting, brightness and (on Gen 1) display. The interfaces that carry the
keyboard, the mouse and the media keys, and the second vendor collection (interface 4), stay closed."#
        }
        "razer" => {
            r#"Razer mice (experimental, untested; facts from OpenRazer): only the interface OpenRazer sends to (0, or 3
on some newer mice). Interface 0 also carries the mouse's movements and clicks, as on the Logitech mice
above. Of receivers and docks, only those that OpenRazer documents as one mouse's own are here; some of those
dongles can also pair a Razer keyboard. Only the interface named above is opened on them."#
        }
        "razer-keyboard" => {
            r#"Razer keyboards and keypads (untested; facts from OpenRazer): only the BlackWidow V4 Mini HyperSpeed's
interface 3 (holds only the media keys, issue #24) and the Tartarus V2 and Tartarus Pro's interface 2
(mouse/scroll-wheel collection and 90-byte feature report, no typed keys, issues #347 and #663). PeriHub also reads
each keyboard node's report descriptor and does not open one that carries typed keys. The receiver (02ba) belongs to
the V4 Mini alone. The other Razer keyboards are left out on Linux for now: on most of them the interface OpenRazer
sends to also carries typed keys."#
        }
        "yjx" => {
            r#"Mice on the YJX platform (MAMBASNAKE, Rajin, K-Snake, EWEADN…; read only, untested): only interface 2,
which holds the vendor configuration collection and nothing else."#
        }
        "mchose" => {
            r#"MCHOSE receiver 3837:100b (read only, untested; facts from recordings of another MCHOSE mouse): not opened on
Linux. Interface 2 holds its vendor collection (usage page ff01) and what looks like the firmware updater (ff0b),
and Linux has one hidraw node per interface: a rule that opened it would let any program running as the user reach both.
Windows only for now."#
        }
        "attack-shark" => {
            r#"Attack Shark X11 (experimental, untested; facts from USB recordings and tests of attack-shark-x11-driver and
attack-shark-x11-windows): not opened on Linux. The collection with its settings also has the report that restarts the mouse
in its bootloader, even when it is only read, and Linux has one hidraw node per interface: a rule that opened it would let any
program running as the user do that. Windows only for now."#
        }
        "wraith" => {
            r#"Wraith W60 and Artery W669 keyboards (2e3c:c368, 2e3c:c365; their lighting is changed as an experimental feature): not opened on Linux. Their configuration collection can carry how far each key is pressed, so it will need a rule the user turns on. Windows only for now."#
        }
        "evision" => {
            r#"EVision keyboards (read only, untested; facts from OpenRGB and OpenEVision): not opened on Linux. Their vendor
collection (usage page ff1c) is on interface 1, which also holds a keyboard collection, and Linux has one hidraw
node per interface: a rule that opened it would let any program running as the user read what is typed. Windows
only for now."#
        }
        "sinowealth-keyboard" => {
            r#"SinoWealth keyboards (258a:013b and 258a:010c, ids several brands share; read only, untested; facts from hideck,
T-Dagger Lighting Control Panel and OpenRGB): not opened on Linux. Their vendor collections (usage page ff00) are on
interface 1, which also holds a keyboard collection, and Linux has one hidraw node per interface: a rule that opened it
would let any program running as the user read what is typed. Windows only for now."#
        }
        "glorious" => {
            r#"Glorious mice (experimental, untested; protocol from libratbag): only the ids that belong to
Glorious, not the generic SinoWealth ones, which other brands' devices share. No source names the
interface, so the whole mouse is opened, as for the ASUS mice above. Besides the configuration,
it carries the mouse's movements, clicks and the keys assigned to its own buttons, never what is
typed on a keyboard."#
        }
        "sinowealth" => {
            r#"Wireless mice behind the SinoWealth receiver 258a:002f (read only, untested; facts from OpenMouse's recordings):
not opened on Linux. Its vendor collections (usage page ff00) are on interface 1, which also holds a keyboard
collection, several products share the id, and Linux has one hidraw node per interface: a rule that opened it could let
any program running as the user read what is typed. Windows only for now."#
        }
        "g213" => {
            r#"Logitech G213 Prodigy (experimental lighting, untested; facts from OpenRGB, g810-led, G213Colors and gdevd): not
opened on Linux. Its HID++ collection (usage page ff43) is on interface 1, which also holds two keyboard collections,
and Linux has one hidraw node per interface: a rule that opened it would let any program running as the user read
what is typed. Windows only for now."#
        }
        "logitech-pro-kda" => {
            r#"Logitech PRO K/DA and G910 Orion Spectrum (experimental; Logitech's HID++ specifications and facts from
g810-led, OpenRGB, keyleds and Solaar): not opened on Linux. Their HID++ collections (usage page ff43) are on
interface 1, which also carries keyboard collections (confirmed on both by Linux descriptors), and Linux has one hidraw node per
interface: a rule that opened them would let any program running as the user read what is typed. Windows only for now."#
        }
        "g600" => {
            r#"Logitech G600 (experimental, untested; protocol from libratbag, interface from OpenRGB): interface 1,
which holds its profiles. It also carries the keys the mouse's own side buttons send, never what is
typed on a keyboard."#
        }
        "logitech-hidpp10" => {
            r#"Logitech HID++ 1.0 mice (experimental, untested; protocol from libratbag, interface from Solaar):
interface 1, with their HID++ registers and onboard memory. It may also carry the keys and macros
the mouse's own buttons send, never what is typed on a keyboard."#
        }
        "roccat" => {
            r#"Roccat mice (read only, untested; protocol from libratbag): interface 0, the boot mouse interface,
where the kernel's own Roccat drivers find their configuration. Interface 1, with the keys the
mouse's buttons can send, stays closed."#
        }
        "pulsar" => {
            r#"Pulsar mice on their cable (experimental, untested; protocol from pulsar-mouse-linux): interface 3,
which holds their configuration. Interface 1, with the keys a button bound to a key or a macro types,
is never opened."#
        }
        "coolermaster" => {
            r#"Cooler Master mice, their lighting (experimental, untested; protocol from captures of Cooler Master's app):
interface 1, a vendor collection only. Interface 2, with the keys a button bound to a key types, is never opened."#
        }
        "nordic" => {
            r#"Pulsar CrazyLight and Lamzu Atlantis on their cable (experimental, untested; protocol from pulsar-mouse-linux
and lamzu-cfg): interface 1, which carries their configuration and the mouse's own input, never a keyboard's typing."#
        }
        "evga" => {
            r#"EVGA mice on their cable (lighting; facts from OpenRGB, untested): the X12's interface 1 (its LED collection) and
the X20's interface 2 (a vendor collection), which may also carry the keys their own buttons send, never a
keyboard's typing. The Z15 and Z20 keyboards are left out."#
        }
        _ => panic!("70-perihub.rules: write a header for the device family {family:?} in crates/xtask/src/udev.rs"),
    }
}

fn rule(vendor_id: u16, product_id: u16, access: Access) -> Option<String> {
    let start =
        format!(r#"KERNEL=="hidraw*", ATTRS{{idVendor}}=="{vendor_id:04x}", ATTRS{{idProduct}}=="{product_id:04x}""#);
    Some(match access {
        // On the K95 RGB (1b1c:1b11), firmware 1.30 carries typing on interface 1 and 2.05 has an unverified 112-byte
        // descriptor there (corsair-protocol lsusb); only bcdDevice 0308 (issue #645) is verified as ffc2/0004 only.
        Access::Interface(n) if (vendor_id, product_id) == (0x1B1C, 0x1B11) => {
            format!(r#"{start}, ATTRS{{bcdDevice}}=="0308", ENV{{ID_USB_INTERFACE_NUM}}=="{n:02}", TAG+="uaccess""#)
        }
        Access::Interface(n) => format!(r#"{start}, ENV{{ID_USB_INTERFACE_NUM}}=="{n:02}", TAG+="uaccess""#),
        Access::Whole => format!(r#"{start}, TAG+="uaccess""#),
        Access::ReceiverHidpp => {
            format!(
                r#"KERNEL=="hidraw*", KERNELS=="0003:{vendor_id:04X}:{product_id:04X}.*", ENV{{ID_USB_INTERFACE_NUM}}=="{:02}", TAG+="uaccess""#,
                receiver::hidpp_interface(product_id)
            )
        }
        Access::Closed => return None,
    })
}

/// A mouse over Bluetooth Low Energy has one hidraw node for all of it: the HID++ collection, the movements and the keys
/// its own buttons send, never what is typed on a keyboard. Its parent is the HID device `0005:VVVV:PPPP.NNNN` (0005 is
/// the Bluetooth bus), whatever the Bluetooth address.
fn bluetooth_rule(vendor_id: u16, product_id: u16) -> String {
    format!(r#"KERNEL=="hidraw*", KERNELS=="0005:{vendor_id:04X}:{product_id:04X}.*", TAG+="uaccess""#)
}

pub fn render(devices: &[Device]) -> String {
    let mut out = format!("{PREAMBLE}\n");
    let mut families: Vec<&str> = Vec::new();
    for d in devices {
        if !families.contains(&d.family) {
            families.push(d.family);
        }
    }
    for family in families {
        let members: Vec<&Device> = devices.iter().filter(|d| d.family == family).collect();
        let opened: Vec<&&Device> = members
            .iter()
            .filter(|d| (d.access != Access::Closed && !d.product_ids.is_empty()) || d.bluetooth_id.is_some())
            .collect();
        out.push('\n');
        for line in header(family).lines() {
            out.push_str(if line.is_empty() { "#" } else { "# " });
            out.push_str(line);
            out.push('\n');
        }
        // A single device is named by the header already, and so are receivers that all have the same name.
        let named = opened.len() > 1 && !opened.iter().all(|d| d.name == opened[0].name);
        for d in opened {
            if named {
                let read_only = if d.level == Level::ReadOnly { " (read only)" } else { "" };
                writeln!(out, "# {} {}{read_only}", d.brand, d.name).unwrap();
            }
            for &id in &d.product_ids {
                if let Some(rule) = rule(d.vendor_id, id, d.access) {
                    writeln!(out, "{rule}").unwrap();
                }
            }
            if let Some(id) = d.bluetooth_id {
                writeln!(out, "# Over Bluetooth Low Energy: its own hidraw node, one for the whole mouse.").unwrap();
                writeln!(out, "{}", bluetooth_rule(d.vendor_id, id)).unwrap();
            }
        }
    }
    out
}
