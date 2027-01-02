//! Logitech HID++ 2.0 devices on a connection of their own, without a receiver, such as a keyboard on
//! its USB cable, or one connected over Bluetooth Low Energy. PeriHub only reads them until someone tests one: nothing but the reads of
//! [`super::READ_ONLY_CALLS`] is ever sent (docs/protocols/logitech-usb-hidpp.md).
//!
//! Newer Logitech devices put HID++ in collections of the vendor usage page 0xFF43 instead of
//! 0xFF00. Which collection carries the long reports PeriHub sends is not documented, so each HID++
//! collection is tried in turn: on Windows, where each collection has a path of its own, a write
//! to a collection without the long report fails at once.

use std::cmp::Reverse;
use std::ffi::CString;

use super::models::WIRED_INDEX;
use super::receiver::UnsupportedDevice;
use super::{HidppDevice, Transport};
use crate::error::{Error, Result};

/// The vendor usage page of the HID++ collections of the newer Logitech devices.
pub const USAGE_PAGE_HIDPP: u16 = 0xFF43;
/// The usage page of the HID++ collections of the older ones, and of the receivers.
pub const USAGE_PAGE_HIDPP_OLD: u16 = 0xFF00;
/// The HID++ collection usage of Logitech Bluetooth Low Energy devices on [`USAGE_PAGE_HIDPP`].
pub const USAGE_BLE_HIDPP: u16 = 0x0202;

/// Why PeriHub leaves a direct Logitech device closed on Linux when its HID++ node shares a hidraw
/// device with keyboard typing. The UI matches this text (`LogitechDevice.svelte`).
pub const SHARED_TYPING_REASON: &str =
    "its HID++ collection shares a device node with the keyboard's typing (Linux): PeriHub does not open it";

/// Why PeriHub leaves a dynamically discovered Logitech device closed on Linux when its sysfs report
/// descriptor cannot be read or parsed, so typing safety cannot be verified.
pub const UNREADABLE_DESCRIPTOR_REASON: &str =
    "its report descriptor could not be read on Linux, so PeriHub leaves it closed";

/// Logitech's virtual keyboard created by its official software (docs/protocols/logitech-usb-hidpp.md).
const VIRTUAL_KEYBOARD: u16 = 0xC232;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DirectKind {
    Keyboard,
    Mouse,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DirectModel {
    pub product_id: u16,
    pub name: &'static str,
    pub kind: DirectKind,
    /// The USB interface with the HID++ collections, as the device reports them. -1 for a device over
    /// Bluetooth, which has no interface number.
    pub interface: i32,
    /// How it connects, as its page and its test report say it.
    pub connection: &'static str,
    /// Its HID++ interface also carries what is typed on the keyboard. On Linux one hidraw node holds
    /// every collection of an interface: PeriHub never opens it there, and the udev rule leaves it
    /// closed. On Windows the HID++ collection has a path of its own.
    pub typing: bool,
    /// Connected over Bluetooth Low Energy: `product_id` is the id it has there, and its HID++ collection is
    /// asked like a Bluetooth mouse's (`HidppDevice::over_bluetooth`).
    pub bluetooth: bool,
    /// PeriHub gives the keyboard what it gives one behind a receiver that it knows by its features: the lights
    /// in host mode and the G, M and MR keys, as experimental, behind the No warranty box (everything else is
    /// only read). Without it the connection is read-only, nothing is ever sent but reads.
    pub drive: bool,
}

impl DirectModel {
    /// Linux shares a node across the interface. An incomplete list from hidapi
    /// cannot override a known keyboard collection in its report descriptor.
    pub(crate) fn carries_typing(&self, linux: bool, keyboard_on_path: bool) -> bool {
        keyboard_on_path || (linux && self.typing)
    }
}

/// The devices PeriHub reads on their own connection. Interfaces and collections come from the
/// owners' device requests.
///
/// The PRO K/DA (issue #40) and the G910 Orion Spectrum (issue #374) were read here until they got a driver of
/// their own (`crate::peripheral::logitech_pro_kda`).
pub const DIRECT: &[DirectModel] = &[
    // Issue #146: interface 0 keyboard; interface 1 mouse, system and consumer collections; interface 2
    // only HID++ (FF00, usages 0001 and 0002), so no typing shares it.
    DirectModel {
        product_id: 0xC35B,
        name: "PRO X RAPID",
        kind: DirectKind::Keyboard,
        interface: 2,
        connection: "USB cable",
        typing: false,
        bluetooth: false,
        drive: false,
    },
    // Issue #355: interface 0 keyboard (0001/0006); interface 1 mouse (0001/0002) and consumer (000c/0001);
    // interface 2 only HID++ (FF00, usages 0001 id 10 and 0002 id 11), so no typing shares it.
    DirectModel {
        product_id: 0xC36A,
        name: "G316 X 75",
        kind: DirectKind::Keyboard,
        interface: 2,
        connection: "USB cable",
        typing: false,
        bluetooth: false,
        drive: false,
    },
    // Issue #181 (Windows): connected over Bluetooth, which gives no interface number. Its collections are the
    // keyboard (0001/0006), consumer keys (000c/0001) and HID++ (ff43/0202, the long report only). On Linux one
    // hidraw node holds all three, so typing shares it.
    DirectModel {
        product_id: 0xB369,
        name: "MX Keys Mini",
        kind: DirectKind::Keyboard,
        interface: -1,
        connection: "Bluetooth connection",
        typing: true,
        bluetooth: true,
        drive: false,
    },
    // Issue #212: the Linux descriptor confirms keyboard, mouse, consumer and both
    // HID++ collections (ff43/0602 and ff43/0604) on interface 1.
    DirectModel {
        product_id: 0xC33F,
        name: "G815",
        kind: DirectKind::Keyboard,
        interface: 1,
        connection: "USB cable",
        typing: true,
        bluetooth: false,
        drive: true,
    },
    // The G515 LS TKL on its USB cable: the keyboard of issue #253 gave this id itself, behind its receiver (0x0003
    // function 0: Bluetooth Low Energy b389, receiver 40b4, USB c355), and OpenRGB's list of Logitech devices has it (a
    // #define only, GPL-2.0, facts only). No report or capture of one on a cable has reached PeriHub. Interface 1 with typing is the G815's and the PRO K/DA's layout: **unconfirmed**, so it stays closed on Linux,
    // and its test report says what its interfaces hold. Behind its receiver the same keyboard already gets its lights
    // driven by its features (issue #253, the G915 X LS's set); on its cable it gets the same, experimental, as the
    // G815 does (issue #451). A collection that does not answer leaves it unread, nothing is sent.
    DirectModel {
        product_id: 0xC355,
        name: "G515 LS TKL",
        kind: DirectKind::Keyboard,
        interface: 1,
        connection: "USB cable",
        typing: true,
        bluetooth: false,
        drive: true,
    },
    // Issue #496 (Windows): a keyboard that names itself G515_LS_TKL over Bluetooth, on b390. The one of issue #253 and
    // Solaar's dump of another list b389 there, so the request is the only source of this id. Its collections are the
    // mouse (0001/0002, id 15), the keyboard (0001/0006, id 18), consumer keys (000c/0001, id 03), HID++ (ff43/0202, the
    // long report only) and ff47/0001 (id f0), which PeriHub leaves alone. On Linux one hidraw node holds them all, so
    // typing shares it. The report of issue #504 (Windows, PeriHub 0.18.1) was clean: over Bluetooth it lists the
    // features, zone, effects and keys the G515 of issue #253 lists behind its receiver, and names b390, 40b4 and c355 as
    // its own ids. Host mode fits in the 20-byte reports of this connection, so it gets the same lights, experimental,
    // in RAM only: the startup effect and the timers it keeps are not saved over Bluetooth (`LogitechTask`).
    DirectModel {
        product_id: 0xB390,
        name: "G515 LS TKL",
        kind: DirectKind::Keyboard,
        interface: -1,
        connection: "Bluetooth connection",
        typing: true,
        bluetooth: true,
        drive: true,
    },
    // Issues #574 and #575 (Windows, PeriHub 0.19.0 test build): the G515 TKL on its USB cable, naming itself
    // "G515 TKL" (firmware BL2 32.00.0006, U1 67.01.0008, HID++ 4.2 at index ff). Its 0x0003 device info lists
    // receiver id 40b4 and USB id c358 (no Bluetooth id). Interface 0 holds the keyboard (0001/0006); interface 1
    // mouse, system and consumer collections (0001/0002, 0001/0080, 000c/0001); interface 2 only HID++ (ff00/0001
    // and ff00/0002), matching PRO X RAPID, G316 X 75 and G915 X, so no typing shares it (Linux descriptor not yet
    // reported). The clean report in #575 confirms the exact same lighting features (0x8040 v0, 0x8071 v4, 0x8081 v0,
    // 0x8101 v0), zone, effects and 95 keys as the G515 LS TKL behind its receiver (#253), with no 0x8010 G keys, so
    // it gets the same experimental lighting in host mode (startup/shutdown effects and light timers are saved behind
    // the No warranty box). Layout code 0x04 matched the owner's German ISO system.
    DirectModel {
        product_id: 0xC358,
        name: "G515 TKL",
        kind: DirectKind::Keyboard,
        interface: 2,
        connection: "USB cable",
        typing: false,
        bluetooth: false,
        drive: true,
    },
    // Issue #377 (Linux): interface 0 keyboard; interface 1 mouse, system and consumer collections; interface 2
    // only HID++ (ff00/0001 id 10, ff00/0002 id 11), so no typing shares it. The report of issue #476 (Windows) was
    // clean and answers the lighting features as the G915 X LS of issue #30 does behind its receiver, zone by zone, so
    // it gets the same lights, experimental. It lists no 0x8010: no G keys for software macros.
    DirectModel {
        product_id: 0xC359,
        name: "G915 X",
        kind: DirectKind::Keyboard,
        interface: 2,
        connection: "USB cable",
        typing: false,
        bluetooth: false,
        drive: true,
    },
    // Older G keyboards on their USB cable, from OpenRGB's list of Logitech ids (GPL-2.0, facts only: at release 0.9 its
    // G810 and G910 controllers open them on interface 1, usage page ff43, as on the G910 of issue #374) and g810-led's
    // (GPL-3.0, facts only), which drives the same lighting commands on every one of them. Solaar gives the G512 RGB
    // c33c on interface 1 too; g810-led calls that id the G513. No report or capture of any has reached PeriHub: they are
    // only read, and kept closed on Linux (`typing`) until a descriptor shows what interface 1 carries.
    DirectModel {
        product_id: 0xC342,
        name: "G512",
        kind: DirectKind::Keyboard,
        interface: 1,
        connection: "USB cable",
        typing: true,
        bluetooth: false,
        drive: false,
    },
    DirectModel {
        product_id: 0xC33C,
        name: "G512 RGB",
        kind: DirectKind::Keyboard,
        interface: 1,
        connection: "USB cable",
        typing: true,
        bluetooth: false,
        drive: false,
    },
    DirectModel {
        product_id: 0xC333,
        name: "G610 Orion",
        kind: DirectKind::Keyboard,
        interface: 1,
        connection: "USB cable",
        typing: true,
        bluetooth: false,
        drive: false,
    },
    DirectModel {
        product_id: 0xC338,
        name: "G610 Orion",
        kind: DirectKind::Keyboard,
        interface: 1,
        connection: "USB cable",
        typing: true,
        bluetooth: false,
        drive: false,
    },
    DirectModel {
        product_id: 0xC331,
        name: "G810 Orion Spectrum",
        kind: DirectKind::Keyboard,
        interface: 1,
        connection: "USB cable",
        typing: true,
        bluetooth: false,
        drive: false,
    },
    DirectModel {
        product_id: 0xC337,
        name: "G810 Orion Spectrum",
        kind: DirectKind::Keyboard,
        interface: 1,
        connection: "USB cable",
        typing: true,
        bluetooth: false,
        drive: false,
    },
    // The first G910 (the G910 Orion Spark), beside c335, which has a driver (g810-led and usb.ids list both).
    DirectModel {
        product_id: 0xC32B,
        name: "G910 Orion Spark",
        kind: DirectKind::Keyboard,
        interface: 1,
        connection: "USB cable",
        typing: true,
        bluetooth: false,
        drive: false,
    },
    // The G915 on its USB cable (046d:c33e): Linux report descriptors confirm interface 2 carries only HID++
    // (ff00/0001 report id 10, 6B; ff00/0002 report id 11, 19B), with no typing collection. It reports HID++ 4.2 and
    // the same lighting and G-key features as behind its LIGHTSPEED receiver (0x8010, 0x8020, 0x8030, 0x8040, 0x8071
    // v0, 0x8081 v2, 0x8100, 0x4540; G1–G5 are 180–184). Verified on Linux with the patched PeriHub binary (connects
    // on interface 2, reads features as experimental, and acquires G keys) and direct HID++ probes for G/M/MR diversion,
    // 0x8100 host mode, 0x8071 claim/release/POWER_FULL/zone fixed (RAM), and 0x8081 per-key writes (func 6 and 7).
    DirectModel {
        product_id: 0xC33E,
        name: "G915",
        kind: DirectKind::Keyboard,
        interface: 2,
        connection: "USB cable",
        typing: false,
        bluetooth: false,
        drive: true,
    },
    // The G915 TKL (046d:c343) on its USB cable: OpenRGB opens it on interface 2, usage page ff00, usage 0002, as on
    // the G915 and G915 X above; Solaar gives c343 to the G915 TKL. Whether interface 2 also carries typing is
    // **unconfirmed**, so it stays read-only and closed on Linux until a descriptor shows it.
    DirectModel {
        product_id: 0xC343,
        name: "G915 TKL",
        kind: DirectKind::Keyboard,
        interface: 2,
        connection: "USB cable",
        typing: true,
        bluetooth: false,
        drive: false,
    },
    // Issue #360 (Windows): Logitech Signature M650 L over Bluetooth (advertised as Logi_M650_L; no
    // interface number). Its collections are the mouse (0001/0002) and HID++ (ff43/0202, report id 11,
    // 20 bytes in and out), with no keyboard collection. On Linux one hidraw node holds both (no typing, so
    // it can be opened there too). Read-only until a test report arrives.
    DirectModel {
        product_id: 0xB02A,
        name: "Signature M650 L",
        kind: DirectKind::Mouse,
        interface: -1,
        connection: "Bluetooth connection",
        typing: false,
        bluetooth: true,
        drive: false,
    },
];

/// The Logitech keyboards that have a driver of their own and that PeriHub never opens on Linux: their HID++
/// collections share interface 1, and so one hidraw node, with a keyboard collection that carries what is typed.
/// On Linux they are listed here as closed devices (nothing is read, the node is never opened), so that the
/// list of devices shows them and says why; elsewhere the driver opens them.
const CLOSED_ON_LINUX: &[DirectModel] = &[
    // Issue #40: interface 0 and 1 both have a keyboard collection; interface 1 also has the consumer keys and the
    // HID++ collections ff43/0602 and ff43/0604.
    DirectModel {
        product_id: 0xC339,
        name: "PRO K/DA",
        kind: DirectKind::Keyboard,
        interface: 1,
        connection: "USB cable",
        typing: true,
        bluetooth: false,
        drive: false,
    },
    // Issue #374 (Windows) and issue #679 (Linux): interface 1 carries a 20-byte NKRO keyboard collection (0001/0006
    // id 01), consumer keys (000c/0001 id 02) and both HID++ collections (ff43/0602 id 11, ff43/0604 id 12),
    // byte-for-byte identical to the PRO K/DA (046d:c339).
    DirectModel {
        product_id: 0xC335,
        name: "G910",
        kind: DirectKind::Keyboard,
        interface: 1,
        connection: "USB cable",
        typing: true,
        bluetooth: false,
        drive: false,
    },
    // Its HID++ collection (ff43) is on interface 1 with two keyboard collections (docs/protocols/logitech-g213.md).
    DirectModel {
        product_id: 0xC336,
        name: "G213 Prodigy",
        kind: DirectKind::Keyboard,
        interface: 1,
        connection: "USB cable",
        typing: true,
        bluetooth: false,
        drive: false,
    },
];

/// Logitech's USB vendor id.
const LOGITECH: u16 = 0x046D;

/// The direct model with this product id, unless a driver of its own has the device. The HID++
/// collections of such a device may be on the very usage page this module looks for (the Logitech
/// G213's and PRO K/DA's are on 0xFF43, docs/protocols/logitech-g213.md and logitech-pro-kda.md): a
/// model there is opened by its driver only, never read a second time as a direct device.
pub fn find(product_id: u16) -> Option<&'static DirectModel> {
    find_in(DIRECT, product_id).or_else(|| closed_on_linux(product_id))
}

/// A keyboard with a driver of its own that PeriHub keeps closed on Linux (see [`CLOSED_ON_LINUX`]); none elsewhere.
fn closed_on_linux(product_id: u16) -> Option<&'static DirectModel> {
    if cfg!(target_os = "linux") { CLOSED_ON_LINUX.iter().find(|m| m.product_id == product_id) } else { None }
}

fn find_in(table: &'static [DirectModel], product_id: u16) -> Option<&'static DirectModel> {
    if crate::peripheral::find(LOGITECH, product_id).is_some() {
        return None;
    }
    table.iter().find(|m| m.product_id == product_id)
}

impl DirectKind {
    /// The kind HID++ 0x0005 function 2 would report.
    pub fn hidpp_kind(self) -> u8 {
        match self {
            DirectKind::Keyboard => 0,
            DirectKind::Mouse => 3,
        }
    }
}

impl DirectModel {
    /// The kind HID++ 0x0005 function 2 would report, for its page before it has answered.
    pub fn hidpp_kind(&self) -> Option<u8> {
        Some(self.kind.hidpp_kind())
    }
}

/// Whether a Logitech (`046d:*`) product id is already handled by one of PeriHub's dedicated tables
/// or drivers (onboard mice, receivers, static direct devices, G300, or peripheral drivers such as
/// G213, PRO K/DA, G910, G600 and HID++ 1.0 mice).
///
/// Dynamic HID++ 2.0 discovery never claims any of these ids, so existing devices keep their exact
/// behaviour.
pub fn is_known_logitech(product_id: u16) -> bool {
    super::models::find(product_id).is_some()
        || super::models::find_bluetooth(product_id).is_some()
        || super::receiver::is_receiver(product_id)
        || find(product_id).is_some()
        || product_id == crate::g300::PRODUCT_ID
        || crate::peripheral::find(LOGITECH, product_id).is_some()
}

/// Whether `(usage_page, usage)` is a Logitech HID++ collection over USB: `0xFF00` usages `0x0001`
/// (short report) and `0x0002` (long report), or any collection on `0xFF43` (such as `0x0202`,
/// `0x0602` or `0x0604`).
pub fn is_dynamic_usb_hidpp_collection(usage_page: u16, usage: u16) -> bool {
    (usage_page == USAGE_PAGE_HIDPP_OLD && matches!(usage, 0x0001 | 0x0002)) || usage_page == USAGE_PAGE_HIDPP
}

/// Whether `(usage_page, usage)` is a Logitech HID++ collection over Bluetooth Low Energy
/// (`0xFF43`/`0x0202`).
pub fn is_dynamic_ble_hidpp_collection(usage_page: u16, usage: u16) -> bool {
    usage_page == USAGE_PAGE_HIDPP && usage == USAGE_BLE_HIDPP
}

/// Whether `(usage_page, usage)` is a Generic Desktop keyboard or keypad collection (`0001/0006` or
/// `0001/0007`).
pub fn is_keyboard_collection(usage_page: u16, usage: u16) -> bool {
    usage_page == 0x0001 && matches!(usage, 0x0006 | 0x0007)
}

/// A Logitech device connected on its own USB cable or over Bluetooth Low Energy, either from the
/// static [`DIRECT`]/[`CLOSED_ON_LINUX`] tables or discovered dynamically by its HID++ collection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirectTarget {
    pub product_id: u16,
    /// Fallback display name before HID++ 0x0005 is read (without a leading `"Logitech "`).
    pub fallback_name: Option<String>,
    /// Fallback device kind before HID++ 0x0005 function 2 is read.
    pub kind: Option<DirectKind>,
    /// `"USB cable"` or `"Bluetooth connection"`.
    pub connection: &'static str,
    pub bluetooth: bool,
    /// Only static models marked `drive: true` in [`DIRECT`] may ever drive lights or G keys.
    /// Dynamically discovered devices always have `drive == false`.
    pub drive: bool,
    /// Discovered dynamically by its HID++ collection (not listed in [`DIRECT`]/[`CLOSED_ON_LINUX`]).
    /// Always strictly read-only.
    pub dynamic: bool,
}

impl DirectTarget {
    pub fn from_model(model: &DirectModel) -> Self {
        Self {
            product_id: model.product_id,
            fallback_name: Some(model.name.to_owned()),
            kind: Some(model.kind),
            connection: model.connection,
            bluetooth: model.bluetooth,
            drive: model.drive,
            dynamic: false,
        }
    }

    /// Name used in log lines.
    pub fn log_name(&self) -> String {
        self.fallback_name.clone().unwrap_or_else(|| format!("{:04x}", self.product_id))
    }

    /// Placeholder shown on its page and test report before HID++ answers (or when closed on Linux).
    pub fn not_read(&self, why: String) -> UnsupportedDevice {
        UnsupportedDevice {
            slot: INDEXES[0],
            name: self.fallback_name.clone(),
            kind: self.kind.map(DirectKind::hidpp_kind),
            protocol: "not read".into(),
            wireless_id: None,
            unit_id: None,
            device_info: None,
            firmware: Vec::new(),
            features: Vec::new(),
            dpi: None,
            dpi_extended: None,
            report_rates_ms: Vec::new(),
            report_rates_hz: Vec::new(),
            onboard: None,
            lighting: None,
            layout: None,
            easy_switch: None,
            backlight: None,
            led_zones: Vec::new(),
            pointer: None,
            scrolling: None,
            battery: None,
            battery_reply: None,
            read_only: true,
            read_errors: vec![why],
            transcript: String::new(),
        }
    }
}

/// One HID node/collection seen by hidapi, paired with its Linux sysfs report descriptor when
/// available (read without opening the node).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HidCandidateNode {
    pub vendor_id: u16,
    pub product_id: u16,
    pub product: Option<String>,
    pub path: CString,
    pub interface: i32,
    pub usage_page: u16,
    pub usage: u16,
    pub bluetooth: bool,
    /// Raw report descriptor read from sysfs on Linux (never by opening the hidraw node).
    pub descriptor: Option<Vec<u8>>,
}

/// A dynamically discovered Logitech (`046d:*`) HID++ candidate ready for read-only probing (or
/// safely closed on Linux when its HID++ node shares typing or has an unreadable descriptor).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DynamicCandidate {
    pub target: DirectTarget,
    pub key: CString,
    /// Openable HID++ collection paths in [`try_order`], paired with their resolved `(usage_page, usage)`.
    /// Always empty when blocked on Linux (typing or unreadable descriptor).
    pub collections: Vec<(CString, u16, u16)>,
    /// Every HID collection listed for the device, for test reports.
    pub listed: Vec<String>,
    /// Why PeriHub does not open it, if `collections` is empty.
    pub closed: Option<String>,
    /// True when blocked on Linux specifically because its HID++ node carries keyboard typing.
    pub blocked_typing: bool,
    /// Report descriptors of its interfaces (Linux sysfs), formatted via [`descriptor_lines`].
    pub descriptors: Vec<String>,
}

/// Device names that clearly identify headsets, audio devices, receivers or dongles (out of scope
/// for direct read-only discovery).
fn is_excluded_dynamic_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    ["headset", "headphone", "earphone", "earbud", "microphone", "receiver", "dongle"]
        .iter()
        .any(|word| lower.contains(word))
}

/// Product name cleaned for display alongside PeriHub's `"Logitech "` prefix.
fn clean_dynamic_name(same: &[&HidCandidateNode]) -> Option<String> {
    same.iter().find_map(|n| {
        let raw = n.product.as_deref()?.trim();
        if raw.is_empty() {
            return None;
        }
        let lower = raw.to_ascii_lowercase();
        if lower == "logitech" {
            return None;
        }
        if let Some(rest) = lower.strip_prefix("logitech ") {
            let trimmed = raw[raw.len() - rest.len()..].trim();
            (!trimmed.is_empty()).then(|| trimmed.to_owned())
        } else {
            Some(raw.to_owned())
        }
    })
}

/// Fallback kind from the device's name and collections before HID++ 0x0005 function 2 is read.
fn infer_dynamic_kind(
    name: Option<&str>,
    all_collections: &[(u16, u16)],
    keyboard_has_output: bool,
) -> Option<DirectKind> {
    if let Some(name) = name {
        let lower = name.to_ascii_lowercase();
        if lower.contains("mouse") {
            return Some(DirectKind::Mouse);
        }
        if lower.contains("keyboard") {
            return Some(DirectKind::Keyboard);
        }
    }
    let has_mouse = all_collections.iter().any(|&(p, u)| p == 0x0001 && matches!(u, 0x0001 | 0x0002));
    let has_keyboard = all_collections.iter().any(|&(p, u)| is_keyboard_collection(p, u));
    match (has_mouse, has_keyboard) {
        (true, false) => Some(DirectKind::Mouse),
        (false, true) => Some(DirectKind::Keyboard),
        (true, true) if keyboard_has_output => Some(DirectKind::Keyboard),
        _ => None,
    }
}

/// Discovers unlisted Logitech (`046d:*`) USB and Bluetooth HID++ 2.0 mouse/keyboard candidates from
/// enumerated HID nodes, strictly enforcing read-only access (`drive = false`) and Linux typing
/// protection.
///
/// - Any id already handled by [`is_known_logitech`] (or the virtual keyboard `0xC232`) is ignored.
/// - Non-mouse/non-keyboard Logitech devices (headsets, webcams, audio, gamepads, receivers) and
///   plain devices without a HID++ collection (`0xFF00/0001`, `0xFF00/0002`, `0xFF43/*` on USB;
///   `0xFF43/0202` on Bluetooth) are ignored.
/// - On Linux (`linux == true`), a HID++ node is opened ONLY if its sysfs report descriptor was
///   read and parsed cleanly and carries no keyboard/keypad collection or keyboard usage page
///   (`0x0007`, `0x0001/0x0006`, `0x0001/0x0007`), and hidapi reports no keyboard/keypad collection
///   on that path. If the descriptor is missing/unreadable or carries typing, `collections` stays
///   empty so the node is never opened.
pub fn discover_dynamic(nodes: &[HidCandidateNode], linux: bool) -> Vec<DynamicCandidate> {
    let mut groups: Vec<(u16, bool)> = Vec::new();
    for n in nodes {
        if n.vendor_id != LOGITECH || n.product_id == VIRTUAL_KEYBOARD || is_known_logitech(n.product_id) {
            continue;
        }
        let group = (n.product_id, n.bluetooth);
        if !groups.contains(&group) {
            groups.push(group);
        }
    }

    let mut found = Vec::new();
    for (product_id, bluetooth) in groups {
        let same: Vec<&HidCandidateNode> = nodes
            .iter()
            .filter(|n| n.vendor_id == LOGITECH && n.product_id == product_id && n.bluetooth == bluetooth)
            .collect();
        if same.iter().any(|n| n.product.as_deref().is_some_and(is_excluded_dynamic_name)) {
            continue;
        }

        // Gather all collections advertised by hidapi and by parsed report descriptors across every
        // interface of this device.
        let mut all_collections: Vec<(u16, u16)> = Vec::new();
        let mut keyboard_has_output = false;
        let mut raw_descriptors: Vec<(i32, Vec<u8>)> = Vec::new();
        for n in &same {
            if n.usage_page != 0 {
                all_collections.push((n.usage_page, n.usage));
            }
            if let Some(desc) = &n.descriptor {
                let entry = (n.interface, desc.clone());
                if !raw_descriptors.contains(&entry) {
                    raw_descriptors.push(entry);
                }
                if let Some(top) = crate::hid_descriptor::summarize(desc) {
                    for c in &top {
                        all_collections.push((c.usage_page, c.usage));
                        if is_keyboard_collection(c.usage_page, c.usage) && c.reports.iter().any(|r| r.output > 0) {
                            keyboard_has_output = true;
                        }
                    }
                }
            }
        }

        // PeriHub is for mice and keyboards only: require a standard mouse/pointer/keyboard/keypad
        // collection so headsets (such as PRO X `046d:0aaa`), webcams, speakers and gamepads are
        // never probed even when they expose `0xFF43` or `0xFF00`.
        let has_input =
            all_collections.iter().any(|&(p, u)| p == 0x0001 && matches!(u, 0x0001 | 0x0002 | 0x0006 | 0x0007));
        if !has_input {
            continue;
        }

        let hidpp_matches = |page: u16, usage: u16| {
            if bluetooth {
                is_dynamic_ble_hidpp_collection(page, usage)
            } else {
                is_dynamic_usb_hidpp_collection(page, usage)
            }
        };

        let mut openable: Vec<(CString, u16, u16)> = Vec::new();
        let mut first_hidpp_path: Option<CString> = None;
        let mut any_blocked_typing = false;
        let mut any_blocked_unreadable = false;

        for o in &same {
            let mut matched: Vec<(u16, u16)> = Vec::new();
            if hidpp_matches(o.usage_page, o.usage) {
                matched.push((o.usage_page, o.usage));
            }
            let parsed_top = o.descriptor.as_deref().and_then(crate::hid_descriptor::summarize);
            if let Some(top) = &parsed_top {
                for c in top {
                    if hidpp_matches(c.usage_page, c.usage) {
                        matched.push((c.usage_page, c.usage));
                    }
                }
            }
            let Some(&(best_page, best_usage)) = matched.iter().min_by_key(|&&(p, u)| try_order(p, u)) else {
                continue;
            };
            if first_hidpp_path.is_none() {
                first_hidpp_path = Some(o.path.clone());
            }

            let hidapi_typing = nodes.iter().any(|k| k.path == o.path && is_keyboard_collection(k.usage_page, k.usage));
            if linux {
                match (&o.descriptor, &parsed_top) {
                    (Some(desc), Some(top)) => {
                        let desc_typing = crate::peripheral::descriptor_carries_typing(desc)
                            || top.iter().any(|c| is_keyboard_collection(c.usage_page, c.usage));
                        if hidapi_typing || desc_typing {
                            any_blocked_typing = true;
                            continue;
                        }
                    }
                    _ => {
                        if hidapi_typing {
                            any_blocked_typing = true;
                        } else {
                            // Fail closed: on Linux, never open an unknown node whose report
                            // descriptor could not be read and parsed.
                            any_blocked_unreadable = true;
                        }
                        continue;
                    }
                }
            } else if hidapi_typing {
                any_blocked_typing = true;
                continue;
            }

            match openable.iter_mut().find(|(p, _, _)| *p == o.path) {
                Some((_, page, usage)) => {
                    if try_order(best_page, best_usage) < try_order(*page, *usage) {
                        *page = best_page;
                        *usage = best_usage;
                    }
                }
                None => openable.push((o.path.clone(), best_page, best_usage)),
            }
        }

        if openable.is_empty() && !any_blocked_typing && !any_blocked_unreadable {
            continue;
        }
        openable.sort_by_key(|&(_, page, usage)| try_order(page, usage));

        let mut listed: Vec<String> = same
            .iter()
            .map(|o| format!("interface {}, usage page {:04x}, usage {:04x}", o.interface, o.usage_page, o.usage))
            .collect();
        listed.sort();
        listed.dedup();

        let fallback_name = clean_dynamic_name(&same);
        let kind = infer_dynamic_kind(fallback_name.as_deref(), &all_collections, keyboard_has_output);
        let (closed, blocked_typing) = if !openable.is_empty() {
            (None, false)
        } else if any_blocked_typing {
            (Some(SHARED_TYPING_REASON.to_owned()), true)
        } else {
            (Some(UNREADABLE_DESCRIPTOR_REASON.to_owned()), false)
        };
        let key =
            openable.first().map(|(p, _, _)| p.clone()).or(first_hidpp_path).unwrap_or_else(|| same[0].path.clone());
        let descriptors = if linux { descriptor_lines(&raw_descriptors) } else { Vec::new() };

        found.push(DynamicCandidate {
            target: DirectTarget {
                product_id,
                fallback_name,
                kind,
                connection: if bluetooth { "Bluetooth connection" } else { "USB cable" },
                bluetooth,
                drive: false,
                dynamic: true,
            },
            key,
            collections: openable,
            listed,
            closed,
            blocked_typing,
            descriptors,
        });
    }
    found
}

/// The lines of a test report that show the report descriptors of a device's interfaces (one per interface,
/// `(interface number, descriptor)`): the top-level collections as `usage page/usage`, a keyboard one marked, and
/// the descriptor in hex. They tell whether an interface carries what is typed (a `0001/0006` collection) without
/// anyone opening it: on Linux the descriptors come from sysfs.
pub fn descriptor_lines(nodes: &[(i32, Vec<u8>)]) -> Vec<String> {
    let mut nodes: Vec<&(i32, Vec<u8>)> = nodes.iter().collect();
    nodes.sort();
    nodes
        .into_iter()
        .map(|(interface, descriptor)| {
            let top = crate::hid_descriptor::summarize(descriptor).map_or_else(
                || "collections not read".to_owned(),
                |collections| {
                    collections
                        .iter()
                        .map(|c| {
                            let keyboard = if (c.usage_page, c.usage) == (0x0001, 0x0006) { " (keyboard)" } else { "" };
                            format!("{:04x}/{:04x}{keyboard}", c.usage_page, c.usage)
                        })
                        .collect::<Vec<_>>()
                        .join(", ")
                },
            );
            format!("interface {interface}: {top}; hex {}", crate::hid_descriptor::hex(descriptor))
        })
        .collect()
}

/// What its page and test report show of a device that has not answered yet: its name from the
/// table, and `why` among what could not be read.
pub fn not_read(model: &DirectModel, why: String) -> UnsupportedDevice {
    DirectTarget::from_model(model).not_read(why)
}

/// The device indexes tried, in order. 0xFF is the index of a device without a receiver: Linux's
/// hid-logitech-hidpp sends every request with it, and Solaar uses it for devices on their own
/// USB connection.
pub const INDEXES: &[u8] = &[WIRED_INDEX];

/// Whether a collection may carry HID++: the vendor usage pages above, or 0 when hidapi did not read
/// the usage (older hidapi on Linux).
pub fn hidpp_collection(usage_page: u16) -> bool {
    matches!(usage_page, USAGE_PAGE_HIDPP | USAGE_PAGE_HIDPP_OLD | 0)
}

/// The collections known to carry the long HID++ report (id 0x11, 20 bytes): 0xFF00/0x0002 on the
/// older devices and the receivers, 0xFF43/0x0602 on the newer ones (the G213's descriptor,
/// docs/protocols/logitech-g213.md, and the PRO K/DA's answers in issue #40), and 0xFF43/0x0202 on the
/// ones over Bluetooth (the descriptor of the MX Keys Mini, issue #181, and of the G604, issue #43). 0xFF43/0x0604 carries
/// the 64-byte report (id 0x12) instead: Windows refuses a long report there before anything reaches
/// the device ("Incorrect function").
pub fn long_collection(usage_page: u16, usage: u16) -> bool {
    matches!((usage_page, usage), (USAGE_PAGE_HIDPP, 0x0602 | 0x0202) | (USAGE_PAGE_HIDPP_OLD, 0x0002))
}

/// The order the collections are tried in: those known to carry the long report first, then 0xFF43
/// before 0xFF00, the higher usages first.
pub fn try_order(usage_page: u16, usage: u16) -> (bool, bool, Reverse<u16>) {
    (!long_collection(usage_page, usage), usage_page != USAGE_PAGE_HIDPP, Reverse(usage))
}

/// Why [`connect_probe`] did not open a HID++ 2.0 connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProbeFailure {
    /// The device explicitly answered with HID++ 1.x or a HID++ 1.0 error (not a HID++ 2.0 device).
    NotHidpp2,
    /// No answer in time, device asleep/unreachable, or HID transport error.
    NoAnswer,
}

/// Like [`connect`], also telling whether the device explicitly answered as non-HID++ 2.0
/// (e.g. HID++ 1.x or a HID++ 1.0 error) so dynamic discovery does not keep re-probing it.
pub fn connect_probe(
    open: &mut dyn FnMut() -> Result<Box<dyn Transport>>,
    label: &str,
    bluetooth: bool,
    answers: &mut Vec<String>,
) -> std::result::Result<(HidppDevice, u8), ProbeFailure> {
    let mut saw_non_hidpp2 = false;
    for &index in INDEXES {
        let result = open().and_then(|dev| {
            if bluetooth { HidppDevice::over_bluetooth(dev, true) } else { HidppDevice::new(dev, index, true) }
        });
        match result {
            Ok(mut dev) => {
                let version = dev.protocol_version().map(|(major, minor)| format!("HID++ {major}.{minor}"));
                answers.push(format!("{label}, index {index:02x}: {}", version.unwrap_or_else(|e| e.to_string())));
                return Ok((dev, index));
            }
            Err(error) => {
                if matches!(error, Error::Protocol(_)) {
                    saw_non_hidpp2 = true;
                }
                answers.push(format!("{label}, index {index:02x}: {error}"));
                if matches!(error, Error::Hid(_)) {
                    break;
                }
            }
        }
    }
    Err(if saw_non_hidpp2 { ProbeFailure::NotHidpp2 } else { ProbeFailure::NoAnswer })
}

/// Asks the device for its HID++ version (a read: root function 1) at each of [`INDEXES`], on a
/// collection `open` opens again for every try, and returns the device at the first index where it
/// answers as HID++ 2.0 or newer, read-only. Every answer goes into `answers` for the test report,
/// as "`label`, index ff: HID++ 4.2". A collection that refuses the write is not asked again.
/// `bluetooth`: the device is connected over Bluetooth Low Energy (see [`DirectModel::bluetooth`]).
pub fn connect(
    open: &mut dyn FnMut() -> Result<Box<dyn Transport>>,
    label: &str,
    bluetooth: bool,
    answers: &mut Vec<String>,
) -> Option<(HidppDevice, u8)> {
    connect_probe(open, label, bluetooth, answers).ok()
}

impl Transport for Box<dyn Transport> {
    fn write(&self, data: &[u8]) -> Result<()> {
        (**self).write(data)
    }

    fn read_timeout(&self, buf: &mut [u8], millis: i32) -> Result<usize> {
        (**self).read_timeout(buf, millis)
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{FakeDevice, reply};
    use super::super::{REPORT_LONG, feature, is_read_call};
    use super::*;

    /// The features of the keyboard below, by index (made up, in the shape of a wired G keyboard).
    const FEATURES: &[u16] = &[
        feature::ROOT,
        feature::FEATURE_SET,
        feature::DEVICE_INFO,
        feature::DEVICE_NAME,
        0x1B04,
        feature::COLOR_LED_EFFECTS,
        feature::EXTENDED_REPORT_RATE,
    ];

    /// A keyboard on its cable that answers HID++ 2.0 at index 0xFF only, with long reports.
    fn keyboard() -> FakeDevice {
        FakeDevice::new(|request| {
            if request[0] != REPORT_LONG || request[1] != WIRED_INDEX {
                return Vec::new();
            }
            let (index, function, param) = (request[2] as usize, request[3] >> 4, request[4]);
            let payload: Vec<u8> = match (FEATURES.get(index).copied(), function) {
                // 11 ff 00 1b 00 00 5a → 11 ff 00 1b 04 02 5a: HID++ 4.2.
                (Some(feature::ROOT), 1) => vec![4, 2, request[6]],
                (Some(feature::ROOT), 0) => {
                    let id = u16::from_be_bytes([request[4], request[5]]);
                    vec![FEATURES.iter().position(|&f| f == id).unwrap_or(0) as u8, 0, 0]
                }
                (Some(feature::FEATURE_SET), 0) => vec![FEATURES.len() as u8 - 1],
                (Some(feature::FEATURE_SET), 1) => {
                    let [high, low] = FEATURES[param as usize].to_be_bytes();
                    vec![high, low, 0, 0]
                }
                // Two entities, unit id 11 22 33 44, USB only (transport bit 3), product id c339.
                (Some(feature::DEVICE_INFO), 0) => vec![2, 0x11, 0x22, 0x33, 0x44, 0x00, 0x08, 0xC3, 0x39],
                (Some(feature::DEVICE_INFO), 1) if param == 0 => vec![0, b'K', b'B', b'D', 0x01, 0x02, 0x00, 0x15],
                (Some(feature::DEVICE_INFO), 1) => vec![1, b'B', b'O', b'T', 0x01, 0x00, 0x00, 0x05],
                (Some(feature::DEVICE_NAME), 0) => vec![8],
                (Some(feature::DEVICE_NAME), 1) => b"PRO K/DA".to_vec(),
                (Some(feature::DEVICE_NAME), 2) => vec![0],
                // Distinct masks make a receiver query on the USB cable visible.
                (Some(feature::EXTENDED_REPORT_RATE), 0) => vec![0, if param == 0 { 0x0f } else { 0x03 }],
                // Two zones: the keys (location 1) with off, fixed colour and colour cycle; the logo
                // (location 2) with off and fixed colour.
                (Some(feature::COLOR_LED_EFFECTS), 0) => vec![2],
                (Some(feature::COLOR_LED_EFFECTS), 1) => vec![param, 0x00, param + 1, if param == 0 { 3 } else { 2 }],
                (Some(feature::COLOR_LED_EFFECTS), 2) => {
                    vec![param, request[5], 0x00, [0x00, 0x01, 0x03][request[5] as usize]]
                }
                // Anything else: "invalid function".
                _ => {
                    return vec![
                        [&[REPORT_LONG, WIRED_INDEX, 0xFF, request[2], request[3], 0x07][..], &[0; 14]].concat(),
                    ];
                }
            };
            vec![reply(request, &payload)]
        })
    }

    /// A collection that refuses every write, as Windows does for one without the long report.
    struct Refusing;

    impl Transport for Refusing {
        fn write(&self, _: &[u8]) -> Result<()> {
            Err(Error::Hid(hidapi::HidError::HidApiError { message: "The parameter is incorrect.".into() }))
        }

        fn read_timeout(&self, _: &mut [u8], _: i32) -> Result<usize> {
            Ok(0)
        }
    }

    #[test]
    fn the_long_report_collections_are_tried_first() {
        // Issue #40: on the PRO K/DA, 0604 refused the long report on Windows and 0602 answered.
        let mut found = [(0xFF00, 0x0001), (0xFF00, 0x0002), (0xFF43, 0x0604), (0xFF43, 0x0602), (0x000C, 0x0001)];
        found.sort_by_key(|&(page, usage)| try_order(page, usage));
        assert_eq!(&found[..4], [(0xFF43, 0x0602), (0xFF00, 0x0002), (0xFF43, 0x0604), (0xFF00, 0x0001)]);
        assert!(!long_collection(0xFF43, 0x0604) && !long_collection(0xFF00, 0x0001));
        assert!(hidpp_collection(0xFF43) && hidpp_collection(0xFF00) && hidpp_collection(0));
        assert!(!hidpp_collection(0x0001) && !hidpp_collection(0x000C));
        // Issue #146: its HID++ collections (ff00) are alone on interface 2, with no typing.
        let rapid = find(0xC35B).unwrap();
        assert_eq!((rapid.interface, rapid.typing), (2, false));
        // Issue #355: G316 X 75 keeps its HID++ collections (ff00) alone on interface 2, with no typing.
        let g316 = find(0xC36A).unwrap();
        assert_eq!((g316.interface, g316.typing, g316.drive), (2, false, false));
        // Issue #40: the PRO K/DA has a driver of its own now, on the same collections; on Linux, where that driver
        // does not open it, it is listed as a closed device.
        assert_eq!(find(0xC339).map(|m| (m.interface, m.typing)), cfg!(target_os = "linux").then_some((1, true)));
        assert_eq!(find(0xC336).is_some(), cfg!(target_os = "linux"));
        // Every one of them is a model of a driver that is not opened on Linux, or the list of devices would show it twice.
        for m in CLOSED_ON_LINUX {
            let model = crate::peripheral::find(LOGITECH, m.product_id).expect("has a driver");
            assert!(!crate::peripheral::opened_on_linux(model), "{}", m.name);
        }
        // Issue #212: the G815's HID++ collections are on interface 1; its Linux descriptor confirms typing.
        let g815 = find(0xC33F).unwrap();
        assert_eq!((g815.interface, g815.typing, g815.bluetooth), (1, true, false));
        // Issue #253: the G515 LS TKL on its cable, on the G815's layout.
        let g515 = find(0xC355).unwrap();
        assert_eq!((g515.interface, g515.typing, g515.drive), (1, true, true));
        // Issues #574 and #575: Windows report shows G515 TKL HID++ (ff00) alone on interface 2, no typing.
        let g515_tkl = find(0xC358).unwrap();
        assert_eq!((g515_tkl.interface, g515_tkl.typing, g515_tkl.bluetooth, g515_tkl.drive), (2, false, false, true));
        // Issue #377: Linux descriptor confirms G915 X interface 2 carries only HID++ (ff00), no typing.
        let g915x = find(0xC359).unwrap();
        assert_eq!((g915x.interface, g915x.typing, g915x.drive), (2, false, true));
        // Linux descriptor confirms wired G915 (046d:c33e) interface 2 carries only HID++ (ff00), no typing.
        let g915 = find(0xC33E).unwrap();
        assert_eq!((g915.interface, g915.typing, g915.bluetooth, g915.drive), (2, false, false, true));
        // Issues #374 and #679: the G910 has the K/DA's driver now, and its Linux descriptor confirms typing on interface 1.
        assert_eq!(find(0xC335).map(|m| (m.interface, m.typing)), cfg!(target_os = "linux").then_some((1, true)));
    }

    #[test]
    fn mixed_keyboard_interfaces_stay_closed_even_with_a_partial_listing() {
        // Interface 1 descriptors from the Linux reports in #212, #40 and #679.
        for (model, hex, collections) in [
            (
                find(0xC33F).unwrap(),
                "05010906a1010507190029e7150026e7007508951485018100c005010902a10185020901a10005091901291015002501951075018102050116018026ff7f751095020930093181061581257f7508950109388106050c0a380295018106c0c0050c0901a1018503150025017501950709b509b609b709cd09e909ea09e2810295018101c00643ff0a0206a101851175089513150026ff000902810009029100c00643ff0a0406a10185127508953f150026ff000904810009049100c0",
                "0001/0006 (keyboard), 0001/0002, 000c/0001, ff43/0602, ff43/0604",
            ),
            (
                CLOSED_ON_LINUX.iter().find(|m| m.product_id == 0xC339).unwrap(),
                "05010906a1010507190029e7150026e7007508951485018100c0050c0901a1018502150025017501950709b509b609b709cd09e909ea09e2810295018101c00643ff0a0206a101851175089513150026ff000902810009029100c00643ff0a0406a10185127508953f150026ff000904810009049100c0",
                "0001/0006 (keyboard), 000c/0001, ff43/0602, ff43/0604",
            ),
            (
                CLOSED_ON_LINUX.iter().find(|m| m.product_id == 0xC335).unwrap(),
                "05010906a1010507190029e7150026e7007508951485018100c0050c0901a1018502150025017501950709b509b609b709cd09e909ea09e2810295018101c00643ff0a0206a101851175089513150026ff000902810009029100c00643ff0a0406a10185127508953f150026ff000904810009049100c0",
                "0001/0006 (keyboard), 000c/0001, ff43/0602, ff43/0604",
            ),
        ] {
            let bytes = (0..hex.len()).step_by(2).map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap()).collect();
            assert!(
                descriptor_lines(&[(model.interface, bytes)])[0].starts_with(&format!("interface 1: {collections};"))
            );
            assert!(model.carries_typing(true, false));
            assert!(model.carries_typing(true, true));
            assert!(model.carries_typing(false, true));
            assert!(!model.carries_typing(false, false));
        }
        let rapid = find(0xC35B).unwrap();
        assert!(!rapid.carries_typing(true, false));
        assert!(rapid.carries_typing(true, true));
    }

    #[test]
    fn the_descriptors_of_the_interfaces_go_into_the_report_with_their_collections() {
        // A keyboard (0001/0006, report id 1), consumer keys (000c/0001, id 3) and a vendor collection (ff43/0602).
        let interface_1: Vec<u8> = vec![
            0x05, 0x01, 0x09, 0x06, 0xA1, 0x01, 0x85, 0x01, 0x95, 0x01, 0x75, 0x08, 0x81, 0x01, 0xC0, // keyboard
            0x05, 0x0C, 0x09, 0x01, 0xA1, 0x01, 0x85, 0x03, 0x95, 0x01, 0x75, 0x10, 0x81, 0x00, 0xC0, // consumer
            0x06, 0x43, 0xFF, 0x0A, 0x02, 0x06, 0xA1, 0x01, 0x85, 0x11, 0x95, 0x13, 0x75, 0x08, 0x81, 0x00, 0xC0,
        ];
        let lines = descriptor_lines(&[(1, interface_1.clone()), (0, vec![0x05, 0x01, 0x09, 0x06, 0xA1, 0x01, 0xC0])]);
        assert_eq!(lines.len(), 2);
        assert!(lines[0].starts_with("interface 0: 0001/0006 (keyboard); hex 05010906a101c0"), "{lines:?}");
        assert!(lines[1].starts_with("interface 1: 0001/0006 (keyboard), 000c/0001, ff43/0602; hex 0501"), "{lines:?}");
        assert!(lines[1].ends_with(&crate::hid_descriptor::hex(&interface_1)));
        // A descriptor that cannot be read still shows its bytes.
        assert!(descriptor_lines(&[(2, vec![0xFF])])[0].starts_with("interface 2: collections not read; hex ff"));
    }

    #[test]
    fn only_the_g815_g515_and_g915_x_are_driven_every_other_direct_device_is_only_read() {
        let driven: Vec<&str> = DIRECT.iter().filter(|m| m.drive).map(|m| m.name).collect();
        assert_eq!(driven, ["G815", "G515 LS TKL", "G515 LS TKL", "G515 TKL", "G915 X", "G915"]);
        // Of the devices over Bluetooth, only the G515 (issue #504).
        let over_bluetooth: Vec<u16> = DIRECT.iter().filter(|m| m.drive && m.bluetooth).map(|m| m.product_id).collect();
        assert_eq!(over_bluetooth, [0xB390]);
        // The features the G915 X listed on its cable (issue #476): host mode through 0x8101, and no G keys (0x8010).
        let g915x = [
            0x0001, 0x0003, 0x0005, 0x0020, 0x0011, 0x8071, 0x8081, 0x1B10, 0x4523, 0x4540, 0x8040, 0x8101, 0x1B05,
            0x8051, 0x00C3, 0x00D0,
        ];
        assert_eq!(
            crate::hidpp::host::ModeFeature::of(&g915x),
            Some(crate::hidpp::host::ModeFeature::ProfileManagement)
        );
        assert!(!g915x.contains(&crate::hidpp::feature::GKEY));
    }

    #[test]
    fn a_device_with_a_driver_of_its_own_is_never_a_direct_device() {
        use crate::peripheral::{self, Protocol};
        // The G213 keeps its HID++ in the same usage page (ff43) as the PRO K/DA: the page alone does not tell
        // them apart, so the product id decides, and the G213 is opened by its own driver only.
        let g213 = peripheral::find(LOGITECH, 0xC336).expect("the G213 has a driver");
        assert!(matches!(g213.protocol, Protocol::LogitechG213));
        assert_eq!(g213.usage_page, Some(USAGE_PAGE_HIDPP));
        assert!(hidpp_collection(USAGE_PAGE_HIDPP));
        // It is never opened as a direct device: on Linux, where its driver leaves it closed, it is only listed as closed.
        assert!(find_in(DIRECT, 0xC336).is_none());
        // Even a row for it in the table is ignored.
        static MISTAKE: [DirectModel; 1] = [DirectModel {
            product_id: 0xC336,
            name: "G213",
            kind: DirectKind::Keyboard,
            interface: 1,
            connection: "USB cable",
            typing: true,
            bluetooth: false,
            drive: false,
        }];
        assert!(find_in(&MISTAKE, 0xC336).is_none());
        // No id is in both tables: every direct model passes, no model with a driver does.
        for model in DIRECT {
            assert!(peripheral::find(LOGITECH, model.product_id).is_none(), "{}", model.name);
            assert_eq!(find(model.product_id), Some(model), "{}", model.name);
        }
        for model in peripheral::models().filter(|m| m.vendor_id == LOGITECH) {
            for &id in model.product_ids {
                assert!(find_in(DIRECT, id).is_none(), "{} {id:04x}", model.name);
                // Only the ones a driver leaves closed on Linux are listed, and only there.
                let closed = cfg!(target_os = "linux") && !crate::peripheral::opened_on_linux(model);
                assert_eq!(
                    find(id).is_some(),
                    closed && CLOSED_ON_LINUX.iter().any(|m| m.product_id == id),
                    "{} {id:04x}",
                    model.name
                );
            }
        }
    }

    #[test]
    fn a_collection_that_refuses_the_write_is_not_asked_again() {
        let mut answers = Vec::new();
        let mut open = || Ok(Box::new(Refusing) as Box<dyn Transport>);
        assert!(connect(&mut open, "usage page ff43, usage 0602", false, &mut answers).is_none());
        assert_eq!(answers.len(), 1);
        assert!(answers[0].starts_with("usage page ff43, usage 0602, index ff: HID error"), "{answers:?}");
    }

    #[test]
    fn a_keyboard_on_its_cable_is_read_with_reads_only() {
        let fake = keyboard();
        let written = fake.written.clone();
        let mut fake = Some(fake);
        let mut open = || Ok(Box::new(fake.take().unwrap()) as Box<dyn Transport>);
        let mut answers = Vec::new();
        let (mut dev, index) = connect(&mut open, "usage page ff43, usage 0604", false, &mut answers).unwrap();
        assert_eq!(index, 0xFF);
        assert_eq!(answers, ["usage page ff43, usage 0604, index ff: HID++ 4.2"]);

        let mut device = UnsupportedDevice::read(&mut dev, index).unwrap();
        device.read_only = true;
        assert_eq!(device.name.as_deref(), Some("PRO K/DA"));
        assert_eq!((device.kind, device.protocol.as_str()), (Some(0), "4.2"));
        assert_eq!(device.firmware, ["KBD 01.02.0015", "BOT 01.00.0005"]);
        assert_eq!(device.device_info.as_deref(), Some("02 xx xx xx xx 00 08 c3 39 00 00 00 00 00 00 00"));
        assert_eq!(device.wireless_id, None, "no receiver transport");
        let ids: Vec<u16> = device.features.iter().map(|f| f.id).collect();
        assert_eq!(ids, [0x0001, 0x0003, 0x0005, 0x1B04, 0x8070, 0x8061]);
        assert_eq!(device.report_rates_hz, [125, 250, 500, 1000]);
        let zones: Vec<(u16, Vec<u16>)> = device.led_zones.iter().map(|z| (z.location, z.effects.clone())).collect();
        assert_eq!(zones, [(1, vec![0x00, 0x01, 0x03]), (2, vec![0x00, 0x01])]);
        assert_eq!((device.battery, device.battery_reply.as_deref()), (None, None), "no battery on a cable");
        assert!(device.lighting.is_none() && device.dpi.is_none() && device.onboard.is_none());
        assert!(device.read_errors.is_empty(), "{:?}", device.read_errors);
        assert!(!crate::logitech::lights_drivable(&device) && !crate::logitech::dpi_changeable(&device));

        // Long reports to index 0xFF, and only reads: the root, then the features by their index.
        for request in written.lock().unwrap().iter() {
            assert_eq!(&request[..2], [REPORT_LONG, WIRED_INDEX]);
            let (index, function) = (request[2] as usize, request[3] >> 4);
            if index > 0 {
                assert!(is_read_call(FEATURES[index], function, &request[4..]), "{:04x} {function}", FEATURES[index]);
            }
        }
        // Nothing else gets through on this connection.
        assert!(dev.preview_led_effect(&device.led_zones[0], &super::super::profile::LedEffect::Off).is_err());
    }

    /// A keyboard over Bluetooth Low Energy, in the shape of the MX Keys Mini (issue #181): a Bluetooth device answers on
    /// index 0xFF as well as on 0x00. The features are made up for the test: a battery, a layout and the ones
    /// the page names without reading them.
    fn bluetooth_keyboard() -> FakeDevice {
        const FEATURES: &[u16] = &[
            feature::ROOT,
            feature::FEATURE_SET,
            feature::DEVICE_INFO,
            feature::DEVICE_NAME,
            feature::UNIFIED_BATTERY,
            0x1814,
            0x1982,
            feature::KEYBOARD_LAYOUT,
        ];
        FakeDevice::new(|request| {
            let (index, function, param) = (request[2] as usize, request[3] >> 4, request[4]);
            let payload: Vec<u8> = match (FEATURES.get(index).copied(), function) {
                (Some(feature::ROOT), 1) => vec![4, 5, request[6]],
                (Some(feature::ROOT), 0) => {
                    let id = u16::from_be_bytes([request[4], request[5]]);
                    vec![FEATURES.iter().position(|&f| f == id).unwrap_or(0) as u8, 0, 0]
                }
                (Some(feature::FEATURE_SET), 0) => vec![FEATURES.len() as u8 - 1],
                (Some(feature::FEATURE_SET), 1) => {
                    let [high, low] = FEATURES[param as usize].to_be_bytes();
                    vec![high, low, 0, 0]
                }
                // One entity, transport bits for Bluetooth Low Energy, product id b369.
                (Some(feature::DEVICE_INFO), 0) => vec![1, 0x11, 0x22, 0x33, 0x44, 0x00, 0x10, 0xB3, 0x69],
                (Some(feature::DEVICE_INFO), 1) => vec![0, b'M', b'P', b'K', 0x12, 0x01, 0x00, 0x13],
                (Some(feature::DEVICE_NAME), 0) => vec![12],
                (Some(feature::DEVICE_NAME), 1) => b"MX Keys Mini".to_vec(),
                (Some(feature::DEVICE_NAME), 2) => vec![0],
                // 80 %, "good" level, discharging.
                (Some(feature::UNIFIED_BATTERY), 1) => vec![80, 0x08, 0x00],
                (Some(feature::KEYBOARD_LAYOUT), 0) => vec![1],
                // Three hosts, the first one current.
                (Some(0x1814), 0) => vec![3, 0],
                // Backlight on, all three modes offered, mode 3, level 2, delays of 10 s, 10 s and 30 s.
                (Some(0x1982), 0) => vec![1, 0x18, 0x38, 0, 0, 2, 2, 0, 2, 0, 6, 0],
                _ => {
                    let mut error = vec![REPORT_LONG, request[1], 0xFF, request[2], request[3], 0x07];
                    error.resize(20, 0);
                    return vec![error];
                }
            };
            // The answers of a Bluetooth device come on index 0x00.
            let mut report = reply(request, &payload);
            report[1] = 0x00;
            vec![report]
        })
    }

    #[test]
    fn a_keyboard_over_bluetooth_is_read_on_its_own_collection_with_reads_only() {
        // Issue #181: no interface number, three collections, HID++ on ff43/0202 with the long report only.
        let model = find(0xB369).unwrap();
        assert_eq!(
            (model.name, model.kind, model.interface, model.bluetooth),
            ("MX Keys Mini", DirectKind::Keyboard, -1, true)
        );
        assert!(model.typing, "on Linux one node holds the typing too: never opened there");
        assert!(long_collection(0xFF43, 0x0202) && hidpp_collection(0xFF43));
        assert!(
            !hidpp_collection(0x0001) && !hidpp_collection(0x000C),
            "the keyboard and consumer collections stay shut"
        );
        assert!(
            DIRECT
                .iter()
                .filter(|m| m.bluetooth)
                .all(|m| m.interface == -1 && m.typing == (m.kind == DirectKind::Keyboard))
        );

        let fake = bluetooth_keyboard();
        let written = fake.written.clone();
        let mut fake = Some(fake);
        let mut open = || Ok(Box::new(fake.take().unwrap()) as Box<dyn Transport>);
        let mut answers = Vec::new();
        let (mut dev, index) = connect(&mut open, "usage page ff43, usage 0202", true, &mut answers).unwrap();
        assert_eq!((index, dev.is_over_bluetooth()), (0xFF, true));
        assert_eq!(answers, ["usage page ff43, usage 0202, index ff: HID++ 4.5"]);

        let mut device = UnsupportedDevice::read(&mut dev, index).unwrap();
        device.read_only = true;
        assert_eq!(device.name.as_deref(), Some("MX Keys Mini"));
        assert_eq!((device.kind, device.protocol.as_str()), (Some(0), "4.5"));
        assert_eq!(device.firmware, ["MPK 12.01.0013"]);
        assert_eq!(device.battery.map(|b| b.percent), Some(80));
        assert!(device.layout.as_ref().is_some_and(|l| l.read.contains('1')), "the layout code is read");
        assert_eq!(device.easy_switch.map(|h| (h.hosts, h.current)), Some((3, 0)));
        let backlight = device.backlight.unwrap();
        assert!(backlight.enabled && backlight.permanent && (backlight.mode, backlight.level) == (3, 2));
        assert_eq!((backlight.hands_out_s, backlight.hands_in_s, backlight.powered_s), (10, 10, 30));
        assert_eq!(backlight.levels, None, "the feature's version in the table is 0: the levels are not asked");
        let ids: Vec<u16> = device.features.iter().map(|f| f.id).collect();
        assert_eq!(ids, [0x0001, 0x0003, 0x0005, 0x1004, 0x1814, 0x1982, 0x4540]);
        assert!(device.read_errors.is_empty(), "{:?}", device.read_errors);
        assert!(!crate::logitech::lights_drivable(&device) && !crate::logitech::dpi_changeable(&device));

        // Every request goes to index 0xFF as a long report, and only reads are sent.
        let features = [0x0000, 0x0001, 0x0003, 0x0005, 0x1004, 0x1814, 0x1982, 0x4540];
        for request in written.lock().unwrap().iter() {
            assert_eq!(&request[..2], [REPORT_LONG, WIRED_INDEX]);
            let (index, function) = (request[2] as usize, request[3] >> 4);
            if index > 0 {
                assert!(is_read_call(features[index], function, &request[4..]), "{:04x} {function}", features[index]);
            }
        }
        // Nothing else gets through on this connection.
        assert!(dev.set_sensor_dpi(0, 1600).is_err());
    }

    #[test]
    fn the_g515_over_bluetooth_is_driven_as_on_its_cable_and_stays_closed_on_linux() {
        // Issues #496 and #504: the same name and lights as on the cable.
        let model = find(0xB390).unwrap();
        assert_eq!(
            (model.name, model.kind, model.interface, model.typing, model.bluetooth, model.drive),
            ("G515 LS TKL", DirectKind::Keyboard, -1, true, true, true)
        );
        assert_eq!(find(0xC355).map(|m| (m.name, m.drive)), Some((model.name, true)));
        // The id the keyboard of issue #253 lists for itself over Bluetooth: nobody has connected one there.
        assert!(find(0xB389).is_none());

        // The report descriptors of the request, one per collection as Windows gives them.
        let descriptors = [
            "05010902a1010901a10085150509190129101500250175019510810205010930093116008026ff7f75109502810609381580257f750895018106050c0a38021580257f750895018106c0c0",
            "05010906a1018518050719e029e71500250175019508810219042973150025017501957081021987298b15002501750195058102199029921500250175019503810205081901290515002501750195059102750395019103c0",
            "050c0901a101850319012aff02150126ff02751095028100c0",
            "0643ff0a0202a10185110902150026ff007508951381000902150026ff00750895139100c0",
            "0647ff0901a10185f00901150026ff0075089504b102c0",
        ];
        let all = descriptors.concat();
        let node = (0..all.len()).step_by(2).map(|i| u8::from_str_radix(&all[i..i + 2], 16).unwrap()).collect();
        // On Linux one node holds the five, the typing among them.
        assert!(
            descriptor_lines(&[(-1, node)])[0]
                .starts_with("interface -1: 0001/0002, 0001/0006 (keyboard), 000c/0001, ff43/0202, ff47/0001; hex")
        );
        assert!(model.carries_typing(true, false));
        assert!(!model.carries_typing(false, false), "on Windows the HID++ collection has a path of its own");
        assert!(long_collection(0xFF43, 0x0202) && !hidpp_collection(0xFF47));
    }

    #[test]
    fn g515_tkl_on_cable_opens_interface_2_with_issue_575_replies() {
        let model = find(0xC358).expect("G515 TKL is registered");
        assert_eq!(
            (model.name, model.kind, model.interface, model.typing, model.bluetooth, model.drive),
            ("G515 TKL", DirectKind::Keyboard, 2, false, false, true)
        );
        assert!(is_known_logitech(0xC358));

        // Issue #575 Windows collections: interface 2 carries only ff00/0001 and ff00/0002 (no 0001/0006).
        let reported = [
            (0, 0x0001u16, 0x0006u16),
            (1, 0x0001, 0x0002),
            (1, 0x0001, 0x0080),
            (1, 0x000C, 0x0001),
            (2, 0xFF00, 0x0001),
            (2, 0xFF00, 0x0002),
        ];
        let mut selected: Vec<(i32, u16, u16)> = reported
            .into_iter()
            .filter(|&(iface, page, _)| iface == model.interface && hidpp_collection(page))
            .collect();
        selected.sort_by_key(|&(_, page, usage)| try_order(page, usage));
        assert_eq!(selected, [(2, 0xFF00, 0x0002), (2, 0xFF00, 0x0001)]);
        assert!(!model.carries_typing(true, false));
        assert!(model.carries_typing(true, true));

        // Feature list and exact replies from issue #575.
        const G515_TKL_FEATURES: &[u16] = &[
            feature::ROOT,
            feature::FEATURE_SET,
            feature::DEVICE_INFO,
            feature::DEVICE_NAME,
            0x0020,
            0x0011,
            feature::RGB_EFFECTS,
            feature::PER_KEY_LIGHTING_V2,
            feature::CONTROL_LIST,
            0x4523,
            feature::KEYBOARD_LAYOUT,
            feature::BRIGHTNESS_CONTROL,
            feature::PROFILE_MANAGEMENT,
            feature::FULL_KEY_CUSTOMIZATION,
            feature::LOGI_MODIFIERS,
            0x00C3,
            0x00D0,
        ];
        let fake = FakeDevice::new(|request| {
            if request[0] != REPORT_LONG || request[1] != WIRED_INDEX {
                return Vec::new();
            }
            let (index, function, p0, p1, p2) =
                (request[2] as usize, request[3] >> 4, request[4], request[5], request[6]);
            let payload: Vec<u8> = match (G515_TKL_FEATURES.get(index).copied(), function) {
                (Some(feature::ROOT), 1) => vec![4, 2, p2],
                (Some(feature::ROOT), 0) => {
                    let id = u16::from_be_bytes([p0, p1]);
                    vec![G515_TKL_FEATURES.iter().position(|&f| f == id).unwrap_or(0) as u8, 0, 0]
                }
                (Some(feature::FEATURE_SET), 0) => vec![G515_TKL_FEATURES.len() as u8 - 1],
                (Some(feature::FEATURE_SET), 1) => {
                    let id = G515_TKL_FEATURES[p0 as usize];
                    let ver = match id {
                        feature::FEATURE_SET => 2,
                        feature::DEVICE_INFO => 6,
                        feature::DEVICE_NAME => 3,
                        feature::RGB_EFFECTS => 4,
                        0x4523 | feature::KEYBOARD_LAYOUT | feature::FULL_KEY_CUSTOMIZATION => 1,
                        0x00D0 => 3,
                        _ => 0,
                    };
                    let [high, low] = id.to_be_bytes();
                    vec![high, low, 0, ver]
                }
                (Some(feature::DEVICE_INFO), 0) => {
                    vec![0x03, 0x11, 0x22, 0x33, 0x44, 0x00, 0x0C, 0x40, 0xB4, 0xC3, 0x58, 0x00, 0x00, 0x00, 0x01, 0x00]
                }
                (Some(feature::DEVICE_INFO), 1) if p0 == 0 => vec![1, b'B', b'L', b'2', 0x32, 0x00, 0x00, 0x06],
                (Some(feature::DEVICE_INFO), 1) if p0 == 1 => vec![0, b'U', b'1', 0x00, 0x67, 0x01, 0x00, 0x08],
                (Some(feature::DEVICE_INFO), 1) => vec![8],
                (Some(feature::DEVICE_NAME), 0) => vec![8],
                (Some(feature::DEVICE_NAME), 1) => b"G515 TKL".to_vec(),
                (Some(feature::DEVICE_NAME), 2) => vec![0],
                (Some(feature::BRIGHTNESS_CONTROL), 0) => vec![0x00, 0x64, 0x05, 0x03],
                (Some(feature::RGB_EFFECTS), 0) => match (p0, p1, p2) {
                    (0xFF, 0xFF, 0x00) => vec![0xFF, 0x00, 0x01, 0x00, 0x63, 0x00, 0x26, 0x06],
                    (0x00, 0xFF, 0x00) => vec![0x00, 0x00, 0x00, 0x01, 0x06],
                    (0x00, 0x00, 0x00) => vec![0x00],
                    (0x00, 0x01, 0x00) => vec![0x00, 0x01, 0x00, 0x01],
                    (0x00, 0x02, 0x00) => vec![0x00, 0x02, 0x00, 0x0A, 0xC0, 0x01, 0x1E, 0x0B],
                    (0x00, 0x03, 0x00) => vec![0x00, 0x03, 0x00, 0x15, 0xC0, 0x05, 0x03, 0xE0],
                    (0x00, 0x04, 0x00) => vec![0x00, 0x04, 0x00, 0x16, 0xDC, 0xE1, 0x00, 0x1E],
                    (0x00, 0x05, 0x00) => vec![0x00, 0x05, 0x00, 0x17, 0x00, 0x00, 0x00, 0x32],
                    _ => return Vec::new(),
                },
                (Some(feature::RGB_EFFECTS), 3) if p0 == 0 && p1 == 0 && p2 == 0x01 => {
                    vec![0x00, 0x00, 0x01, 0x01, 0xFF, 0x00, 0x81, 0x80, 0xAA, 0xFF]
                }
                (Some(feature::RGB_EFFECTS), 3) if p0 == 0 && p1 == 0 && p2 == 0x40 => {
                    vec![0x00, 0x00, 0x40, 0x01, 0xFF, 0x00, 0x81, 0x80, 0xAA, 0xFF]
                }
                (Some(feature::RGB_EFFECTS), 7) if p0 == 0 => vec![0x00, 0x00, 0x00, 0xFF, 0xFF, 0xFF, 0xFF],
                (Some(feature::PER_KEY_LIGHTING_V2), 0) => match (p0, p1) {
                    (0x00, 0x00) => {
                        vec![
                            0x00, 0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x00, 0x00, 0xFE,
                            0xFF,
                        ]
                    }
                    (0x00, 0x01) => vec![0x00, 0x01],
                    (0x00, 0x02) => vec![0x00, 0x02, 0x00, 0x00, 0x00, 0x40],
                    _ => return Vec::new(),
                },
                (Some(feature::KEYBOARD_LAYOUT), 0) => vec![0x04],
                (Some(feature::PROFILE_MANAGEMENT), 0) => {
                    vec![0x01, 0x01, 0x00, 0x80, 0x05, 0x80, 0x7F, 0x7F, 0x07, 0x14, 0xFF, 0xFF, 0xFF, 0x20, 0x01, 0x07]
                }
                (Some(feature::PROFILE_MANAGEMENT), 6) if p0 == 0 => vec![0x01, 0x00, 0x01],
                (Some(feature::CONTROL_LIST), 0) => vec![0x80],
                (Some(feature::FULL_KEY_CUSTOMIZATION), 0) => vec![0x01, 0x00, 0x05, 0x80, 0x00, 0x00, 0x7F, 0x01],
                (Some(feature::LOGI_MODIFIERS), 0) => vec![0x03, 0xFF, 0x03],
                _ => {
                    return vec![
                        [&[REPORT_LONG, WIRED_INDEX, 0xFF, request[2], request[3], 0x07][..], &[0; 14]].concat(),
                    ];
                }
            };
            vec![reply(request, &payload)]
        });
        let written = fake.written.clone();
        let mut fake = Some(fake);
        let mut open = || Ok(Box::new(fake.take().unwrap()) as Box<dyn Transport>);
        let mut answers = Vec::new();
        let (mut dev, index) = connect(&mut open, "usage page ff00, usage 0002", false, &mut answers).unwrap();
        assert_eq!(index, 0xFF);
        assert_eq!(answers, ["usage page ff00, usage 0002, index ff: HID++ 4.2"]);

        let mut device = UnsupportedDevice::read(&mut dev, index).unwrap();
        device.read_only = !model.drive;
        assert_eq!(device.name.as_deref(), Some("G515 TKL"));
        assert_eq!((device.kind, device.protocol.as_str()), (Some(0), "4.2"));
        assert_eq!(device.firmware, ["BL2 32.00.0006", "U1 67.01.0008"]);
        assert_eq!(device.device_info.as_deref(), Some("03 xx xx xx xx 00 0c 40 b4 c3 58 00 00 00 01 00"));
        assert!(device.read_errors.is_empty(), "{:?}", device.read_errors);
        assert!(crate::logitech::lights_drivable(&device));
        assert!(crate::logitech::light_memory_changeable(&device));
        assert!(!crate::logitech::gkeys_usable(&device));

        let lighting = device.lighting.as_ref().unwrap();
        assert_eq!(lighting.keys.len(), 95);
        assert_eq!(lighting.layout, Some(0x04));
        let memory = crate::hidpp::light_memory::LightMemory::of(lighting.effects.as_ref().unwrap());
        assert_eq!(memory.startup.as_ref().map(|s| s.enabled), Some(true));
        assert_eq!(memory.shutdown.as_ref().map(|s| s.enabled), Some(true));
        assert_eq!((memory.idle_s, memory.sleep_s), (Some(65535), Some(65535)));

        let wave = crate::hidpp::host::ZoneLook {
            zone: 0,
            effect: crate::hidpp::host::effect::WAVE,
            color: None,
            period_ms: Some(5000),
            direction: Some(1),
        };
        assert!(
            crate::hidpp::host::check(&crate::hidpp::host::Look { zones: vec![wave], keys: Vec::new() }, lighting)
                .is_ok()
        );

        for request in written.lock().unwrap().iter() {
            assert_eq!(&request[..2], [REPORT_LONG, WIRED_INDEX]);
            let (idx, function) = (request[2] as usize, request[3] >> 4);
            if idx > 0 {
                assert!(
                    is_read_call(G515_TKL_FEATURES[idx], function, &request[4..]),
                    "{:04x} {function}",
                    G515_TKL_FEATURES[idx]
                );
            }
        }
    }

    #[test]
    fn g915_on_cable_opens_interface_2_without_typing_and_supports_gkeys() {
        let model = find(0xC33E).expect("G915 is registered");
        assert_eq!(
            (model.name, model.kind, model.interface, model.typing, model.bluetooth, model.drive),
            ("G915", DirectKind::Keyboard, 2, false, false, true)
        );
        let iface2_hex = "0600ff0901a101851095067508150026ff000901810009019100c00600ff0902a101851195137508150026ff000902810009029100c0";
        let iface2_bytes =
            (0..iface2_hex.len()).step_by(2).map(|i| u8::from_str_radix(&iface2_hex[i..i + 2], 16).unwrap()).collect();
        let line = &descriptor_lines(&[(2, iface2_bytes)])[0];
        assert!(line.starts_with("interface 2: ff00/0001, ff00/0002; hex "), "{line}");
        assert!(!model.carries_typing(true, false));

        const G915_FEATURES: &[u16] = &[
            feature::ROOT,
            feature::FEATURE_SET,
            feature::DEVICE_INFO,
            feature::DEVICE_NAME,
            feature::RGB_EFFECTS,
            feature::PER_KEY_LIGHTING_V2,
            feature::KEYBOARD_LAYOUT,
            feature::GKEY,
            feature::MKEYS,
            feature::MR,
            feature::BRIGHTNESS_CONTROL,
            feature::ONBOARD_PROFILES,
        ];
        let fake = FakeDevice::new(|request| {
            if request[0] != REPORT_LONG || request[1] != WIRED_INDEX {
                return Vec::new();
            }
            let (index, function, p0, p1, p2) =
                (request[2] as usize, request[3] >> 4, request[4], request[5], request[6]);
            let payload: Vec<u8> = match (G915_FEATURES.get(index).copied(), function) {
                (Some(feature::ROOT), 1) => vec![4, 2, p2],
                (Some(feature::ROOT), 0) => {
                    let id = u16::from_be_bytes([p0, p1]);
                    vec![G915_FEATURES.iter().position(|&f| f == id).unwrap_or(0) as u8, 0, 0]
                }
                (Some(feature::FEATURE_SET), 0) => vec![G915_FEATURES.len() as u8 - 1],
                (Some(feature::FEATURE_SET), 1) => {
                    let id = G915_FEATURES[p0 as usize];
                    let ver = match id {
                        feature::FEATURE_SET => 1,
                        feature::DEVICE_INFO => 4,
                        feature::PER_KEY_LIGHTING_V2 => 2,
                        _ => 0,
                    };
                    let [high, low] = id.to_be_bytes();
                    vec![high, low, 0, ver]
                }
                (Some(feature::DEVICE_INFO), 0) => {
                    vec![0x05, 0x11, 0x22, 0x33, 0x44, 0x00, 0x0E, 0xB3, 0x54, 0x40, 0x7C, 0xC3, 0x3E, 0x02]
                }
                (Some(feature::DEVICE_INFO), 1) if p0 == 0 => vec![1, b'B', b'O', b'T', 0x77, 0x03, 0x00, 0x41],
                (Some(feature::DEVICE_INFO), 1) if p0 == 2 => vec![0, b'M', b'P', b'K', 0x09, 0x04, 0x00, 0x42],
                (Some(feature::DEVICE_INFO), 1) => vec![8],
                (Some(feature::DEVICE_NAME), 0) => vec![42],
                (Some(feature::DEVICE_NAME), 1) => {
                    let name = b"G915 WIRELESS RGB MECHANICAL GAMING KEYBOARD";
                    name.get(p0 as usize..).unwrap_or(&[]).iter().take(16).copied().collect()
                }
                (Some(feature::DEVICE_NAME), 2) => vec![0],
                (Some(feature::BRIGHTNESS_CONTROL), 0) => vec![0x00, 0x64, 0x05, 0x03],
                (Some(feature::RGB_EFFECTS), 0) => match (p0, p1, p2) {
                    (0xFF, 0xFF, 0x00) => vec![0xFF, 0x00, 0x02, 0x00, 0x02, 0x00, 0x04],
                    (0x00, 0xFF, 0x00) => vec![0x00, 0x00, 0x00, 0x02, 0x04],
                    (0x00, 0x00, 0x00) => vec![0x00, 0x00, 0x00, 0x00],
                    (0x00, 0x01, 0x00) => vec![0x00, 0x01, 0x00, 0x01],
                    (0x00, 0x02, 0x00) => vec![0x00, 0x02, 0x00, 0x03, 0xC0, 0x05, 0x03, 0xE0],
                    (0x00, 0x03, 0x00) => vec![0x00, 0x03, 0x00, 0x0A, 0xC0, 0x01, 0x1E, 0x0B],
                    (0x01, 0xFF, 0x00) => vec![0x01, 0x00, 0x00, 0x01, 0x07],
                    (0x01, 0x00, 0x00) => vec![0x01, 0x00, 0x00, 0x00],
                    (0x01, 0x01, 0x00) => vec![0x01, 0x01, 0x00, 0x01],
                    (0x01, 0x02, 0x00) => vec![0x01, 0x02, 0x00, 0x0A, 0xC0, 0x01, 0x1E, 0x0B],
                    (0x01, 0x03, 0x00) => vec![0x01, 0x03, 0x00, 0x03, 0xC0, 0x05, 0x03, 0xE0],
                    (0x01, 0x04, 0x00) => vec![0x01, 0x04, 0x00, 0x04, 0xDC, 0xE1, 0x00, 0x1E],
                    (0x01, 0x05, 0x00) => vec![0x01, 0x05, 0x00, 0x0B, 0x00, 0x00, 0x00, 0x32],
                    (0x01, 0x06, 0x00) => vec![0x01, 0x06, 0x00, 0x0C, 0x00, 0x1B, 0x02, 0x34],
                    _ => return Vec::new(),
                },
                (Some(feature::RGB_EFFECTS), 3) => {
                    return vec![
                        [&[REPORT_LONG, WIRED_INDEX, 0xFF, request[2], request[3], 0x02][..], &[0; 14]].concat(),
                    ];
                }
                (Some(feature::RGB_EFFECTS), 7) if p0 == 0 => vec![0x00, 0x00, 0x00, 0x00, 0x3C, 0x01, 0x2C],
                (Some(feature::PER_KEY_LIGHTING_V2), 0) => match (p0, p1) {
                    (0x00, 0x00) => {
                        vec![
                            0x00, 0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF,
                            0xFF,
                        ]
                    }
                    (0x00, 0x01) => {
                        vec![
                            0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x7A, 0x00, 0x00, 0xF0, 0x01, 0x00, 0x00, 0x04,
                            0x00,
                        ]
                    }
                    (0x00, 0x02) => vec![0x00, 0x02],
                    _ => return Vec::new(),
                },
                (Some(feature::KEYBOARD_LAYOUT), 0) => vec![0x01],
                (Some(feature::GKEY), 0) => vec![0x05],
                (Some(feature::MKEYS), 0) => vec![0x03],
                (Some(feature::ONBOARD_PROFILES), 0) => {
                    vec![0x01, 0x04, 0x01, 0x03, 0x03, 0x08, 0x10, 0x00, 0xFF, 0x36, 0x04]
                }
                _ => {
                    return vec![
                        [&[REPORT_LONG, WIRED_INDEX, 0xFF, request[2], request[3], 0x07][..], &[0; 14]].concat(),
                    ];
                }
            };
            vec![reply(request, &payload)]
        });
        let mut fake = Some(fake);
        let mut open = || Ok(Box::new(fake.take().unwrap()) as Box<dyn Transport>);
        let mut answers = Vec::new();
        let (mut dev, index) = connect(&mut open, "usage page ff00, usage 0002", false, &mut answers).unwrap();
        assert_eq!(index, 0xFF);
        let mut device = UnsupportedDevice::read(&mut dev, index).unwrap();
        device.read_only = !model.drive;
        assert_eq!(device.kind, Some(0));
        assert_eq!(device.protocol, "4.2");
        assert!(crate::logitech::gkeys_usable(&device));
        let lighting = device.lighting.as_ref().unwrap();
        assert_eq!(lighting.keys.len(), 122);
        assert_eq!(lighting.layout, Some(0x01));
    }

    #[test]
    fn a_keyboard_over_bluetooth_that_does_not_answer_is_asleep_not_broken() {
        let mut open = || Ok(Box::new(silent_device()) as Box<dyn Transport>);
        let mut answers = Vec::new();
        assert!(connect(&mut open, "usage page ff43, usage 0202", true, &mut answers).is_none());
        assert_eq!(answers.len(), 1);
        assert!(answers[0].starts_with("usage page ff43, usage 0202, index ff: "), "{answers:?}");
    }

    fn silent_device() -> FakeDevice {
        FakeDevice::new(|_| Vec::new())
    }

    #[test]
    fn a_device_that_has_not_answered_shows_its_name_and_why() {
        let device = not_read(find(0xC35B).unwrap(), "no HID++ answer yet".into());
        assert_eq!((device.name.as_deref(), device.kind, device.slot), (Some("PRO X RAPID"), Some(0), 0xFF));
        assert!(device.read_only);
        assert_eq!(device.read_errors, ["no HID++ answer yet"]);

        let m650l = not_read(find(0xB02A).unwrap(), "no HID++ answer yet".into());
        assert_eq!((m650l.name.as_deref(), m650l.kind, m650l.slot), (Some("Signature M650 L"), Some(3), 0xFF));
        assert!(m650l.read_only);
    }

    #[test]
    fn a_mouse_over_bluetooth_is_read_with_reads_only() {
        const FEATURES: &[u16] = &[
            feature::ROOT,
            feature::FEATURE_SET,
            feature::DEVICE_INFO,
            feature::DEVICE_NAME,
            feature::UNIFIED_BATTERY,
            feature::ADJUSTABLE_DPI,
        ];
        let model = find(0xB02A).unwrap();
        assert_eq!(
            (model.name, model.kind, model.interface, model.typing, model.bluetooth, model.drive),
            ("Signature M650 L", DirectKind::Mouse, -1, false, true, false)
        );
        assert_eq!(model.hidpp_kind(), Some(3));

        let fake = FakeDevice::new(|request| {
            let (index, function, param) = (request[2] as usize, request[3] >> 4, request[4]);
            let payload: Vec<u8> = match (FEATURES.get(index).copied(), function) {
                (Some(feature::ROOT), 1) => vec![4, 5, request[6]],
                (Some(feature::ROOT), 0) => {
                    let id = u16::from_be_bytes([request[4], request[5]]);
                    vec![FEATURES.iter().position(|&f| f == id).unwrap_or(0) as u8, 0, 0]
                }
                (Some(feature::FEATURE_SET), 0) => vec![FEATURES.len() as u8 - 1],
                (Some(feature::FEATURE_SET), 1) => {
                    let [high, low] = FEATURES[param as usize].to_be_bytes();
                    vec![high, low, 0, 0]
                }
                (Some(feature::DEVICE_INFO), 0) => vec![1, 0x11, 0x22, 0x33, 0x44, 0x00, 0x10, 0xB0, 0x2A],
                (Some(feature::DEVICE_INFO), 1) => vec![0, b'R', b'B', b'M', 0x31, 0x00, 0x00, 0x14],
                (Some(feature::DEVICE_NAME), 0) => vec![16],
                (Some(feature::DEVICE_NAME), 1) => b"Signature M650 L".to_vec(),
                (Some(feature::DEVICE_NAME), 2) => vec![3],
                (Some(feature::UNIFIED_BATTERY), 1) => vec![90, 0x08, 0x00],
                // DPI range: 400 to 4000 in steps of 50 (0x0190 .. 0x0FA0, 0xe032 = step 50).
                (Some(feature::ADJUSTABLE_DPI), 1) => vec![0, 0x01, 0x90, 0xE0, 0x32, 0x0F, 0xA0],
                _ => {
                    let mut error = vec![REPORT_LONG, request[1], 0xFF, request[2], request[3], 0x07];
                    error.resize(20, 0);
                    return vec![error];
                }
            };
            let mut report = reply(request, &payload);
            report[1] = 0x00;
            vec![report]
        });
        let written = fake.written.clone();
        let mut fake = Some(fake);
        let mut open = || Ok(Box::new(fake.take().unwrap()) as Box<dyn Transport>);
        let mut answers = Vec::new();
        let (mut dev, index) = connect(&mut open, "usage page ff43, usage 0202", true, &mut answers).unwrap();
        assert_eq!((index, dev.is_over_bluetooth()), (0xFF, true));

        let mut device = UnsupportedDevice::read(&mut dev, index).unwrap();
        device.read_only = !model.drive;
        assert_eq!(device.name.as_deref(), Some("Signature M650 L"));
        assert_eq!((device.kind, device.protocol.as_str()), (Some(3), "4.5"));
        assert_eq!(device.firmware, ["RBM 31.00.0014"]);
        assert_eq!(device.battery.map(|b| b.percent), Some(90));
        let dpi = device.dpi.as_ref().unwrap();
        assert_eq!((dpi.min, dpi.max, dpi.step), (400, 4000, 50));
        assert!(device.read_errors.is_empty(), "{:?}", device.read_errors);
        assert!(!crate::logitech::dpi_changeable(&device) && !crate::logitech::controls_changeable(&device));

        for request in written.lock().unwrap().iter() {
            assert_eq!(&request[..2], [REPORT_LONG, WIRED_INDEX]);
            let (index, function) = (request[2] as usize, request[3] >> 4);
            if index > 0 {
                assert!(is_read_call(FEATURES[index], function, &request[4..]), "{:04x} {function}", FEATURES[index]);
            }
        }
        assert!(dev.set_sensor_dpi(0, 1600).is_err());
    }

    #[test]
    fn g316_x_75_opens_interface_2_read_only_and_parses() {
        let model = find(0xC36A).expect("G316 X 75 is registered");
        assert_eq!(
            (model.name, model.kind, model.interface, model.typing, model.bluetooth, model.drive),
            ("G316 X 75", DirectKind::Keyboard, 2, false, false, false)
        );

        // Issue #355 collections: interface 0 (keyboard), interface 1 (mouse + consumer), interface 2 (ff00 HID++).
        // Only interface 2's HID++ collections may be opened, with ff00/0002 (long report) first.
        let reported = [
            (0, 0x0001u16, 0x0006u16),
            (1, 0x0001, 0x0002),
            (1, 0x000C, 0x0001),
            (2, 0xFF00, 0x0001),
            (2, 0xFF00, 0x0002),
        ];
        let mut selected: Vec<(i32, u16, u16)> = reported
            .into_iter()
            .filter(|&(iface, page, _)| iface == model.interface && hidpp_collection(page))
            .collect();
        selected.sort_by_key(|&(_, page, usage)| try_order(page, usage));
        assert_eq!(selected, [(2, 0xFF00, 0x0002), (2, 0xFF00, 0x0001)]);

        // Issue #355 report descriptors: interface 0 carries keyboard typing; interface 2 carries only ff00/0001 and ff00/0002.
        let desc_if0 = [
            0x05, 0x01, 0x09, 0x06, 0xA1, 0x01, 0x05, 0x07, 0x19, 0xE0, 0x29, 0xE7, 0x15, 0x00, 0x25, 0x01, 0x75, 0x01,
            0x95, 0x08, 0x81, 0x02, 0x19, 0x04, 0x29, 0x73, 0x15, 0x00, 0x25, 0x01, 0x75, 0x01, 0x95, 0x70, 0x81, 0x02,
            0x19, 0x87, 0x29, 0x8B, 0x15, 0x00, 0x25, 0x01, 0x75, 0x01, 0x95, 0x05, 0x81, 0x02, 0x19, 0x90, 0x29, 0x92,
            0x15, 0x00, 0x25, 0x01, 0x75, 0x01, 0x95, 0x03, 0x81, 0x02, 0x05, 0x08, 0x19, 0x01, 0x29, 0x05, 0x15, 0x00,
            0x25, 0x01, 0x75, 0x01, 0x95, 0x05, 0x91, 0x02, 0x75, 0x03, 0x95, 0x01, 0x91, 0x03, 0xC0,
        ];
        let desc_if2 = [
            0x06, 0x00, 0xFF, 0x09, 0x01, 0xA1, 0x01, 0x85, 0x10, 0x09, 0x01, 0x15, 0x00, 0x26, 0xFF, 0x00, 0x75, 0x08,
            0x95, 0x06, 0x81, 0x00, 0x09, 0x01, 0x15, 0x00, 0x26, 0xFF, 0x00, 0x75, 0x08, 0x95, 0x06, 0x91, 0x00, 0xC0,
            0x06, 0x00, 0xFF, 0x09, 0x02, 0xA1, 0x01, 0x85, 0x11, 0x09, 0x02, 0x15, 0x00, 0x26, 0xFF, 0x00, 0x75, 0x08,
            0x95, 0x13, 0x81, 0x00, 0x09, 0x02, 0x15, 0x00, 0x26, 0xFF, 0x00, 0x75, 0x08, 0x95, 0x13, 0x91, 0x00, 0xC0,
        ];
        let lines = descriptor_lines(&[(0, desc_if0.to_vec()), (2, desc_if2.to_vec())]);
        assert!(lines[0].starts_with("interface 0: 0001/0006 (keyboard); hex "), "{lines:?}");
        assert!(lines[1].starts_with("interface 2: ff00/0001, ff00/0002; hex "), "{lines:?}");

        const G316_FEATURES: &[u16] = &[
            feature::ROOT,
            feature::FEATURE_SET,
            feature::DEVICE_INFO,
            feature::DEVICE_NAME,
            feature::KEYBOARD_LAYOUT,
            feature::COLOR_LED_EFFECTS,
        ];
        let fake = FakeDevice::new(|request| {
            if request[0] != REPORT_LONG || request[1] != WIRED_INDEX {
                return Vec::new();
            }
            let (index, function, param) = (request[2] as usize, request[3] >> 4, request[4]);
            let payload: Vec<u8> = match (G316_FEATURES.get(index).copied(), function) {
                (Some(feature::ROOT), 1) => vec![4, 2, request[6]],
                (Some(feature::ROOT), 0) => {
                    let id = u16::from_be_bytes([request[4], request[5]]);
                    vec![G316_FEATURES.iter().position(|&f| f == id).unwrap_or(0) as u8, 0, 0]
                }
                (Some(feature::FEATURE_SET), 0) => vec![G316_FEATURES.len() as u8 - 1],
                (Some(feature::FEATURE_SET), 1) => {
                    let [high, low] = G316_FEATURES[param as usize].to_be_bytes();
                    vec![high, low, 0, 0]
                }
                (Some(feature::DEVICE_INFO), 0) => vec![1, 0x11, 0x22, 0x33, 0x44, 0x00, 0x08, 0xC3, 0x6A],
                (Some(feature::DEVICE_INFO), 1) => vec![0, b'K', b'B', b'D', 0x02, 0x00, 0x00, 0x01],
                (Some(feature::DEVICE_NAME), 0) => vec![9],
                (Some(feature::DEVICE_NAME), 1) => b"G316 X 75".to_vec(),
                (Some(feature::DEVICE_NAME), 2) => vec![0],
                (Some(feature::KEYBOARD_LAYOUT), 0) => vec![13],
                (Some(feature::COLOR_LED_EFFECTS), 0) => vec![1],
                (Some(feature::COLOR_LED_EFFECTS), 1) => vec![param, 0x00, 1, 2],
                (Some(feature::COLOR_LED_EFFECTS), 2) => {
                    vec![param, request[5], 0x00, [0x00, 0x01][request[5] as usize]]
                }
                _ => {
                    return vec![
                        [&[REPORT_LONG, WIRED_INDEX, 0xFF, request[2], request[3], 0x07][..], &[0; 14]].concat(),
                    ];
                }
            };
            vec![reply(request, &payload)]
        });
        let written = fake.written.clone();
        let mut fake = Some(fake);
        let mut open = || Ok(Box::new(fake.take().unwrap()) as Box<dyn Transport>);
        let mut answers = Vec::new();
        let (mut dev, index) = connect(&mut open, "usage page ff00, usage 0002", false, &mut answers).unwrap();
        assert_eq!(index, 0xFF);
        assert_eq!(answers, ["usage page ff00, usage 0002, index ff: HID++ 4.2"]);

        let mut device = UnsupportedDevice::read(&mut dev, index).unwrap();
        device.read_only = true;
        assert_eq!(device.name.as_deref(), Some("G316 X 75"));
        assert_eq!((device.kind, device.protocol.as_str()), (Some(0), "4.2"));
        assert_eq!(device.firmware, ["KBD 02.00.0001"]);
        assert_eq!(device.device_info.as_deref(), Some("01 xx xx xx xx 00 08 c3 6a 00 00 00 00 00 00 00"));
        assert!(device.layout.as_ref().is_some_and(|l| l.read == "Logitech HID++ 0x4540 = 0d"));
        assert_eq!(device.led_zones.len(), 1);
        assert!(device.read_errors.is_empty(), "{:?}", device.read_errors);
        assert!(!crate::logitech::lights_drivable(&device) && !crate::logitech::dpi_changeable(&device));

        for request in written.lock().unwrap().iter() {
            assert_eq!(&request[..2], [REPORT_LONG, WIRED_INDEX]);
            let (idx, function) = (request[2] as usize, request[3] >> 4);
            if idx > 0 {
                assert!(
                    is_read_call(G316_FEATURES[idx], function, &request[4..]),
                    "{:04x} {function}",
                    G316_FEATURES[idx]
                );
            }
        }
        assert!(dev.preview_led_effect(&device.led_zones[0], &super::super::profile::LedEffect::Off).is_err());
    }

    #[allow(clippy::too_many_arguments)]
    fn node(
        product_id: u16,
        product: Option<&str>,
        path: &str,
        interface: i32,
        usage_page: u16,
        usage: u16,
        bluetooth: bool,
        descriptor: Option<Vec<u8>>,
    ) -> HidCandidateNode {
        HidCandidateNode {
            vendor_id: LOGITECH,
            product_id,
            product: product.map(str::to_owned),
            path: CString::new(path).unwrap(),
            interface,
            usage_page,
            usage,
            bluetooth,
            descriptor,
        }
    }

    /// Standard mouse top-level collection (0001/0002), no keyboard usage.
    fn desc_mouse() -> Vec<u8> {
        vec![0x05, 0x01, 0x09, 0x02, 0xA1, 0x01, 0x85, 0x02, 0x75, 0x08, 0x95, 0x03, 0x81, 0x02, 0xC0]
    }

    /// Standard keyboard top-level collection (0001/0006) with LED output report.
    fn desc_keyboard() -> Vec<u8> {
        vec![
            0x05, 0x01, 0x09, 0x06, 0xA1, 0x01, 0x85, 0x01, 0x05, 0x07, 0x19, 0x00, 0x29, 0xE7, 0x75, 0x08, 0x95, 0x06,
            0x81, 0x00, 0x05, 0x08, 0x75, 0x01, 0x95, 0x05, 0x91, 0x02, 0xC0,
        ]
    }

    /// Standard keypad top-level collection (0001/0007).
    fn desc_keypad() -> Vec<u8> {
        vec![0x05, 0x01, 0x09, 0x07, 0xA1, 0x01, 0x85, 0x01, 0x75, 0x08, 0x95, 0x04, 0x81, 0x00, 0xC0]
    }

    /// Dedicated USB HID++ interface on 0xFF00 (usages 0001 short and 0002 long), no typing.
    fn desc_ff00_hidpp() -> Vec<u8> {
        vec![
            0x06, 0x00, 0xFF, 0x09, 0x01, 0xA1, 0x01, 0x85, 0x10, 0x75, 0x08, 0x95, 0x06, 0x81, 0x00, 0x91, 0x00, 0xC0,
            0x06, 0x00, 0xFF, 0x09, 0x02, 0xA1, 0x01, 0x85, 0x11, 0x75, 0x08, 0x95, 0x13, 0x81, 0x00, 0x91, 0x00, 0xC0,
        ]
    }

    /// Dedicated USB HID++ interface on 0xFF43 (usages 0602 long and 0604 very long), no typing.
    fn desc_ff43_usb_hidpp() -> Vec<u8> {
        vec![
            0x06, 0x43, 0xFF, 0x0A, 0x02, 0x06, 0xA1, 0x01, 0x85, 0x11, 0x75, 0x08, 0x95, 0x13, 0x81, 0x00, 0x91, 0x00,
            0xC0, 0x06, 0x43, 0xFF, 0x0A, 0x04, 0x06, 0xA1, 0x01, 0x85, 0x12, 0x75, 0x08, 0x95, 0x3F, 0x81, 0x00, 0x91,
            0x00, 0xC0,
        ]
    }

    /// Bluetooth LE HID++ collection (0xFF43/0x0202, report id 11, 20 bytes in/out).
    fn desc_ff43_ble_hidpp() -> Vec<u8> {
        vec![
            0x06, 0x43, 0xFF, 0x0A, 0x02, 0x02, 0xA1, 0x01, 0x85, 0x11, 0x75, 0x08, 0x95, 0x13, 0x81, 0x00, 0x91, 0x00,
            0xC0,
        ]
    }

    #[test]
    fn dynamic_discovery_never_claims_any_known_logitech_device() {
        let mut known_ids: Vec<u16> = Vec::new();
        for m in super::super::models::MODELS {
            if m.has_cable() {
                known_ids.push(m.product_id);
            }
            if let Some(bt) = m.bluetooth_id {
                known_ids.push(bt);
            }
        }
        known_ids.extend(DIRECT.iter().map(|m| m.product_id));
        known_ids.extend(CLOSED_ON_LINUX.iter().map(|m| m.product_id));
        known_ids.extend(super::super::receiver::RECEIVERS.iter().copied());
        known_ids.push(crate::g300::PRODUCT_ID);
        for m in crate::peripheral::models().filter(|m| m.vendor_id == LOGITECH) {
            known_ids.extend(m.product_ids.iter().copied());
        }
        known_ids.sort_unstable();
        known_ids.dedup();
        assert!(!known_ids.is_empty());

        for id in known_ids {
            assert!(is_known_logitech(id), "known id {id:04x} must be excluded from dynamic discovery");
            let nodes = vec![
                node(id, Some("Known"), "/dev/hidraw0", 0, 0x0001, 0x0002, false, Some(desc_mouse())),
                node(id, Some("Known"), "/dev/hidraw1", 1, 0xFF00, 0x0002, false, Some(desc_ff00_hidpp())),
                node(id, Some("Known"), "/dev/hidraw2", -1, 0xFF43, 0x0202, true, Some(desc_ff43_ble_hidpp())),
            ];
            assert!(discover_dynamic(&nodes, false).is_empty(), "{id:04x} on Windows");
            assert!(discover_dynamic(&nodes, true).is_empty(), "{id:04x} on Linux");
        }
        // Logitech Gaming Virtual Keyboard (046d:c232) is also left out.
        let vkbd = vec![
            node(0xC232, Some("Virtual Keyboard"), "/dev/hidraw0", 0, 0x0001, 0x0006, false, Some(desc_keyboard())),
            node(
                0xC232,
                Some("Virtual Keyboard"),
                "/dev/hidraw1",
                1,
                0xFF43,
                0x0602,
                false,
                Some(desc_ff43_usb_hidpp()),
            ),
        ];
        assert!(discover_dynamic(&vkbd, false).is_empty());
        assert!(discover_dynamic(&vkbd, true).is_empty());
    }

    #[test]
    fn dynamic_discovery_finds_unknown_usb_device_with_dedicated_hidpp_interface_read_only() {
        // Unknown Logitech USB keyboard (046d:c399) with typing on interface 0 and dedicated HID++ on interface 2.
        let win_nodes = vec![
            node(0xC399, Some("Logitech G999 Keyboard"), "win-if0", 0, 0x0001, 0x0006, false, None),
            node(0xC399, Some("Logitech G999 Keyboard"), "win-if2-short", 2, 0xFF00, 0x0001, false, None),
            node(0xC399, Some("Logitech G999 Keyboard"), "win-if2-long", 2, 0xFF00, 0x0002, false, None),
        ];
        let [win] = &discover_dynamic(&win_nodes, false)[..] else { panic!("expected one Windows candidate") };
        assert_eq!(win.target.product_id, 0xC399);
        assert_eq!(win.target.fallback_name.as_deref(), Some("G999 Keyboard"));
        assert_eq!(win.target.connection, "USB cable");
        assert!(!win.target.bluetooth && !win.target.drive && win.target.dynamic);
        assert!(!win.blocked_typing && win.closed.is_none());
        // Long report collection (ff00/0002) is tried before short (ff00/0001).
        assert_eq!(
            win.collections,
            vec![
                (CString::new("win-if2-long").unwrap(), 0xFF00, 0x0002),
                (CString::new("win-if2-short").unwrap(), 0xFF00, 0x0001),
            ]
        );

        // Same keyboard on Linux: sysfs proves interface 2 carries only HID++ (no typing), even when old hidapi
        // reports usage_page == 0.
        let linux_nodes = vec![
            node(
                0xC399,
                Some("Logitech G999 Keyboard"),
                "/dev/hidraw0",
                0,
                0x0001,
                0x0006,
                false,
                Some(desc_keyboard()),
            ),
            node(
                0xC399,
                Some("Logitech G999 Keyboard"),
                "/dev/hidraw2",
                2,
                0x0000,
                0x0000,
                false,
                Some(desc_ff00_hidpp()),
            ),
        ];
        let [lin] = &discover_dynamic(&linux_nodes, true)[..] else { panic!("expected one Linux candidate") };
        assert_eq!(lin.collections, vec![(CString::new("/dev/hidraw2").unwrap(), 0xFF00, 0x0002)]);
        assert!(!lin.blocked_typing && lin.closed.is_none() && !lin.target.drive && lin.target.dynamic);
        assert!(lin.descriptors.iter().any(|l| l.starts_with("interface 2: ff00/0001, ff00/0002;")));

        // Unknown USB device with dedicated 0xFF43 collections: 0602 is tried before 0604.
        let ff43_nodes = vec![
            node(0xC0FE, Some("Unknown Pro Mouse"), "win-mouse", 0, 0x0001, 0x0002, false, None),
            node(0xC0FE, Some("Unknown Pro Mouse"), "win-604", 1, 0xFF43, 0x0604, false, None),
            node(0xC0FE, Some("Unknown Pro Mouse"), "win-602", 1, 0xFF43, 0x0602, false, None),
        ];
        let [mouse] = &discover_dynamic(&ff43_nodes, false)[..] else { panic!("expected one ff43 candidate") };
        assert_eq!(
            mouse.collections,
            vec![
                (CString::new("win-602").unwrap(), 0xFF43, 0x0602),
                (CString::new("win-604").unwrap(), 0xFF43, 0x0604),
            ]
        );
        assert_eq!(mouse.target.kind, Some(DirectKind::Mouse));
        assert!(!mouse.target.drive && mouse.target.dynamic);
    }

    #[test]
    fn dynamic_discovery_blocks_usb_typing_and_unreadable_descriptors_on_linux() {
        // Mixed interface 1 on Linux: keyboard (0001/0006) + HID++ (ff43/0602, ff43/0604) in one hidraw node.
        let mixed_desc = [desc_keyboard(), desc_ff43_usb_hidpp()].concat();
        let linux_mixed = vec![
            node(0xC398, Some("Mixed Keyboard"), "/dev/hidraw0", 0, 0x0001, 0x0006, false, Some(desc_keyboard())),
            // Even when hidapi reports only the vendor usage page, the sysfs descriptor reveals typing!
            node(0xC398, Some("Mixed Keyboard"), "/dev/hidraw1", 1, 0xFF43, 0x0602, false, Some(mixed_desc.clone())),
        ];
        let [blocked] = &discover_dynamic(&linux_mixed, true)[..] else { panic!("expected blocked Linux candidate") };
        assert!(blocked.collections.is_empty(), "must never open a Linux node carrying keyboard typing");
        assert!(blocked.blocked_typing);
        assert_eq!(blocked.closed.as_deref(), Some(SHARED_TYPING_REASON));
        assert!(blocked.descriptors.iter().any(|l| l.contains("0001/0006 (keyboard)") && l.contains("ff43/0602")));

        // Keypad collection (0001/0007) on the same Linux node must also never be opened.
        let keypad_desc = [desc_keypad(), desc_ff00_hidpp()].concat();
        let linux_keypad =
            vec![node(0xC397, Some("Numpad"), "/dev/hidraw1", 1, 0xFF00, 0x0002, false, Some(keypad_desc))];
        let [kp] = &discover_dynamic(&linux_keypad, true)[..] else { panic!("expected blocked keypad candidate") };
        assert!(kp.collections.is_empty(), "must never open a Linux node carrying keypad typing");
        assert!(kp.blocked_typing);

        // Hidapi reporting keyboard on the same path blocks opening even without a readable descriptor.
        let hidapi_shared = vec![
            node(0xC396, Some("Shared Path Keyboard"), "/dev/hidraw1", 1, 0x0001, 0x0006, false, None),
            node(0xC396, Some("Shared Path Keyboard"), "/dev/hidraw1", 1, 0xFF43, 0x0602, false, None),
        ];
        let [shared] = &discover_dynamic(&hidapi_shared, true)[..] else { panic!("expected shared-path candidate") };
        assert!(shared.collections.is_empty());
        assert!(shared.blocked_typing);

        // Missing or malformed sysfs report descriptor on Linux: fail closed, NEVER open!
        for bad_desc in [None, Some(vec![0x06, 0x01])] {
            let unreadable = vec![
                node(0xC395, Some("Mystery Mouse"), "/dev/hidraw0", 0, 0x0001, 0x0002, false, Some(desc_mouse())),
                node(0xC395, Some("Mystery Mouse"), "/dev/hidraw1", 1, 0xFF00, 0x0002, false, bad_desc),
            ];
            let [closed] = &discover_dynamic(&unreadable, true)[..] else { panic!("expected closed candidate") };
            assert!(closed.collections.is_empty(), "unreadable Linux descriptor must never be opened");
            assert!(!closed.blocked_typing);
            assert_eq!(closed.closed.as_deref(), Some(UNREADABLE_DESCRIPTOR_REASON));
        }

        // If a device has BOTH a mixed typing interface 1 AND a clean dedicated interface 2 on Linux,
        // only the clean interface 2 is openable.
        let dual_if = vec![
            node(0xC394, Some("Dual Keyboard"), "/dev/hidraw0", 0, 0x0001, 0x0006, false, Some(desc_keyboard())),
            node(0xC394, Some("Dual Keyboard"), "/dev/hidraw1", 1, 0xFF43, 0x0602, false, Some(mixed_desc)),
            node(0xC394, Some("Dual Keyboard"), "/dev/hidraw2", 2, 0xFF00, 0x0002, false, Some(desc_ff00_hidpp())),
        ];
        let [dual] = &discover_dynamic(&dual_if, true)[..] else { panic!("expected dual-interface candidate") };
        assert_eq!(dual.collections, vec![(CString::new("/dev/hidraw2").unwrap(), 0xFF00, 0x0002)]);
        assert!(!dual.blocked_typing && dual.closed.is_none());
    }

    #[test]
    fn dynamic_discovery_handles_unknown_bluetooth_devices_on_windows_and_linux() {
        // Unknown Bluetooth keyboard (046d:b399): readable on Windows (separate path), closed for typing on Linux.
        let win_bt_kb = vec![
            node(0xB399, Some("MX Keys S"), "win-bt-kb", -1, 0x0001, 0x0006, true, None),
            node(0xB399, Some("MX Keys S"), "win-bt-cc", -1, 0x000C, 0x0001, true, None),
            node(0xB399, Some("MX Keys S"), "win-bt-hidpp", -1, 0xFF43, 0x0202, true, None),
        ];
        let [w_kb] = &discover_dynamic(&win_bt_kb, false)[..] else { panic!("expected Windows BT keyboard") };
        assert_eq!(w_kb.target.connection, "Bluetooth connection");
        assert!(w_kb.target.bluetooth && !w_kb.target.drive && w_kb.target.dynamic);
        assert_eq!(w_kb.collections, vec![(CString::new("win-bt-hidpp").unwrap(), 0xFF43, 0x0202)]);
        assert!(w_kb.closed.is_none());

        let linux_bt_kb_desc = [desc_keyboard(), desc_ff43_ble_hidpp()].concat();
        let linux_bt_kb =
            vec![node(0xB399, Some("MX Keys S"), "/dev/hidraw6", -1, 0x0001, 0x0006, true, Some(linux_bt_kb_desc))];
        let [l_kb] = &discover_dynamic(&linux_bt_kb, true)[..] else { panic!("expected Linux BT keyboard") };
        assert!(l_kb.collections.is_empty(), "Bluetooth keyboard node on Linux carries typing and must stay closed");
        assert!(l_kb.blocked_typing);
        assert_eq!(l_kb.closed.as_deref(), Some(SHARED_TYPING_REASON));

        // Unknown Bluetooth mouse WITHOUT typing (046d:b099): readable on both Windows and Linux.
        let linux_bt_mouse_desc = [desc_mouse(), desc_ff43_ble_hidpp()].concat();
        let linux_bt_mouse = vec![node(
            0xB099,
            Some("MX Anywhere 4"),
            "/dev/hidraw5",
            -1,
            0x0001,
            0x0002,
            true,
            Some(linux_bt_mouse_desc),
        )];
        let [l_mouse] = &discover_dynamic(&linux_bt_mouse, true)[..] else { panic!("expected Linux BT mouse") };
        assert_eq!(l_mouse.target.connection, "Bluetooth connection");
        assert_eq!(l_mouse.target.kind, Some(DirectKind::Mouse));
        assert!(l_mouse.target.bluetooth && !l_mouse.target.drive && l_mouse.target.dynamic);
        assert_eq!(l_mouse.collections, vec![(CString::new("/dev/hidraw5").unwrap(), 0xFF43, 0x0202)]);
        assert!(!l_mouse.blocked_typing && l_mouse.closed.is_none());

        // Unknown Bluetooth mouse that ALSO exposes a keyboard collection on Linux: must stay closed on Linux.
        let bt_mouse_with_kb = [desc_mouse(), desc_keyboard(), desc_ff43_ble_hidpp()].concat();
        let linux_bt_mixed = vec![node(
            0xB098,
            Some("Macro BT Mouse"),
            "/dev/hidraw7",
            -1,
            0x0001,
            0x0002,
            true,
            Some(bt_mouse_with_kb),
        )];
        let [l_mixed] = &discover_dynamic(&linux_bt_mixed, true)[..] else { panic!("expected blocked BT mouse") };
        assert!(l_mixed.collections.is_empty());
        assert!(l_mixed.blocked_typing);

        // Unknown Bluetooth mouse with missing/unreadable sysfs descriptor on Linux: fail closed, never open.
        for bad_desc in [None, Some(vec![0x06, 0x43])] {
            let linux_bt_unreadable = vec![
                node(0xB096, Some("Mystery BT Mouse"), "/dev/hidraw8", -1, 0x0001, 0x0002, true, bad_desc.clone()),
                node(0xB096, Some("Mystery BT Mouse"), "/dev/hidraw8", -1, 0xFF43, 0x0202, true, bad_desc),
            ];
            let [closed] = &discover_dynamic(&linux_bt_unreadable, true)[..] else {
                panic!("expected closed unreadable BT mouse")
            };
            assert!(closed.collections.is_empty(), "unreadable Linux BT descriptor must never be opened");
            assert!(!closed.blocked_typing);
            assert_eq!(closed.closed.as_deref(), Some(UNREADABLE_DESCRIPTOR_REASON));
        }

        // Bluetooth device with only non-BLE vendor collection (e.g. ff47/0001) is ignored.
        let bt_non_hidpp = vec![
            node(0xB097, Some("BT Mouse"), "win-m", -1, 0x0001, 0x0002, true, None),
            node(0xB097, Some("BT Mouse"), "win-v", -1, 0xFF47, 0x0001, true, None),
        ];
        assert!(discover_dynamic(&bt_non_hidpp, false).is_empty());
    }

    #[test]
    fn dynamic_discovery_ignores_plain_devices_headsets_webcams_and_unknown_receivers() {
        let ignored = vec![
            // Standard optical mouse without any vendor HID++ collection (046d:c077).
            node(0xC077, Some("USB Optical Mouse"), "/dev/hidraw0", 0, 0x0001, 0x0002, false, Some(desc_mouse())),
            // Plain USB keyboard without HID++.
            node(0xC31C, Some("Keyboard K120"), "/dev/hidraw1", 0, 0x0001, 0x0006, false, Some(desc_keyboard())),
            // Logitech webcam.
            node(0x085C, Some("C922 Pro Stream Webcam"), "/dev/hidraw2", 3, 0x000C, 0x0001, false, None),
            // Logitech headset that exposes HID++ ff43/0202 alongside Telephony (no mouse/keyboard).
            node(0x0AAA, Some("PRO X"), "/dev/hidraw3", 3, 0x000B, 0x0005, false, None),
            node(0x0AAA, Some("PRO X"), "/dev/hidraw4", 3, 0xFF43, 0x0202, false, None),
            // Logitech headset named explicitly even if it had consumer keys + HID++.
            node(0x0AB5, Some("G733 Gaming Headset"), "/dev/hidraw5", 3, 0x000C, 0x0001, false, None),
            node(0x0AB5, Some("G733 Gaming Headset"), "/dev/hidraw6", 3, 0xFF43, 0x0202, false, None),
            // Unknown Logitech receiver (must stay in report_devices, never probed on 0xFF as direct).
            node(0xC555, Some("USB Receiver"), "/dev/hidraw7", 0, 0x0001, 0x0006, false, Some(desc_keyboard())),
            node(0xC555, Some("USB Receiver"), "/dev/hidraw8", 1, 0x0001, 0x0002, false, Some(desc_mouse())),
            node(0xC555, Some("USB Receiver"), "/dev/hidraw9", 2, 0xFF00, 0x0002, false, Some(desc_ff00_hidpp())),
            // Logitech USB device with unrelated vendor usage (0xFF00/0x0003).
            node(0xC0F0, Some("Other Mouse"), "/dev/hidraw10", 0, 0x0001, 0x0002, false, Some(desc_mouse())),
            node(0xC0F0, Some("Other Mouse"), "/dev/hidraw11", 1, 0xFF00, 0x0003, false, None),
            // Non-Logitech USB mouse exposing 0xFF00/0x0002 must never be touched.
            HidCandidateNode {
                vendor_id: 0x1234,
                ..node(
                    0xC399,
                    Some("Other Vendor Mouse"),
                    "/dev/hidraw12",
                    0,
                    0x0001,
                    0x0002,
                    false,
                    Some(desc_mouse()),
                )
            },
            HidCandidateNode {
                vendor_id: 0x1234,
                ..node(
                    0xC399,
                    Some("Other Vendor Mouse"),
                    "/dev/hidraw13",
                    1,
                    0xFF00,
                    0x0002,
                    false,
                    Some(desc_ff00_hidpp()),
                )
            },
        ];
        assert!(discover_dynamic(&ignored, false).is_empty());
        assert!(discover_dynamic(&ignored, true).is_empty());
    }

    #[test]
    fn dynamic_hidpp2_device_sends_only_read_only_calls_and_refuses_all_writes() {
        // Advertise every feature that PeriHub could otherwise write to (DPI, lights, G keys, SmartShift, controls).
        const ALL_FEATURES: &[u16] = &[
            feature::ROOT,
            feature::FEATURE_SET,
            feature::DEVICE_INFO,
            feature::DEVICE_NAME,
            feature::UNIFIED_BATTERY,
            feature::ADJUSTABLE_DPI,
            feature::BRIGHTNESS_CONTROL,
            feature::RGB_EFFECTS,
            feature::PER_KEY_LIGHTING_V2,
            feature::PROFILE_MANAGEMENT,
            feature::GKEY,
            feature::SMART_SHIFT,
            feature::REPROG_CONTROLS_V4,
        ];
        let fake = FakeDevice::new(|request| {
            if request[0] != REPORT_LONG || request[1] != WIRED_INDEX {
                return Vec::new();
            }
            let (index, function, param) = (request[2] as usize, request[3] >> 4, request[4]);
            let payload: Vec<u8> = match (ALL_FEATURES.get(index).copied(), function) {
                (Some(feature::ROOT), 1) => vec![4, 5, request[6]],
                (Some(feature::ROOT), 0) => {
                    let id = u16::from_be_bytes([request[4], request[5]]);
                    vec![ALL_FEATURES.iter().position(|&f| f == id).unwrap_or(0) as u8, 0, 0]
                }
                (Some(feature::FEATURE_SET), 0) => vec![ALL_FEATURES.len() as u8 - 1],
                (Some(feature::FEATURE_SET), 1) => {
                    let [high, low] = ALL_FEATURES[param as usize].to_be_bytes();
                    vec![high, low, 0, 0]
                }
                (Some(feature::DEVICE_INFO), 0) => vec![1, 0x11, 0x22, 0x33, 0x44, 0x00, 0x08, 0xC0, 0xFE],
                (Some(feature::DEVICE_INFO), 1) => vec![0, b'R', b'B', b'M', 0x01, 0x00, 0x00, 0x01],
                (Some(feature::DEVICE_NAME), 0) => vec![12],
                (Some(feature::DEVICE_NAME), 1) => b"Unknown Test".to_vec(),
                (Some(feature::DEVICE_NAME), 2) => vec![3],
                (Some(feature::UNIFIED_BATTERY), 1) => vec![85, 0x08, 0x00],
                (Some(feature::ADJUSTABLE_DPI), 1) => vec![0, 0x01, 0x90, 0xE0, 0x32, 0x0F, 0xA0],
                (Some(feature::ADJUSTABLE_DPI), 2) => vec![0, 0x03, 0x20, 0x03, 0x20],
                (Some(feature::SMART_SHIFT), 0) => vec![2, 10, 10],
                (Some(feature::REPROG_CONTROLS_V4), 0) => vec![0],
                (Some(feature::BRIGHTNESS_CONTROL), 0) => vec![0x00, 0x64, 0x00, 0x05],
                (Some(feature::RGB_EFFECTS), 0) => vec![0xFF, 0xFF, 0x01, 0x00, 0x00, 0x00, 0x01],
                (Some(feature::RGB_EFFECTS), 5) => vec![0, 0, 0],
                (Some(feature::PER_KEY_LIGHTING_V2), 0) => vec![0xFF, 0xFF, 0x00],
                _ => {
                    return vec![
                        [&[REPORT_LONG, WIRED_INDEX, 0xFF, request[2], request[3], 0x07][..], &[0; 14]].concat(),
                    ];
                }
            };
            vec![reply(request, &payload)]
        });
        let written = fake.written.clone();
        let mut fake = Some(fake);
        let mut open = || Ok(Box::new(fake.take().unwrap()) as Box<dyn Transport>);
        let mut answers = Vec::new();
        let (mut dev, index) = connect_probe(&mut open, "usage page ff00, usage 0002", false, &mut answers).unwrap();

        let mut device = UnsupportedDevice::read(&mut dev, index).unwrap();
        // Dynamic discovery always forces read_only = true regardless of features.
        device.read_only = true;
        assert!(!crate::logitech::dpi_changeable(&device));
        assert!(!crate::logitech::lights_drivable(&device));
        assert!(!crate::logitech::light_memory_changeable(&device));
        assert!(!crate::logitech::gkeys_usable(&device));
        assert!(!crate::logitech::controls_changeable(&device));

        // Even if a write is attempted via LogitechTask, every mutating method fails and sends nothing.
        let mut task = crate::logitech::LogitechTask::open(
            dev,
            device,
            Some(1600),
            crate::logitech::LightsMemory::default(),
            crate::logitech::KeysLink::default(),
        )
        .unwrap();
        assert!(task.set_dpi(1600).is_err());
        assert!(task.drive_lights(super::super::host::Look { zones: Vec::new(), keys: Vec::new() }).is_err());
        assert!(task.set_gkeys(super::super::gkeys::GKeySettings::default()).is_err());
        assert!(
            task.set_control(super::super::controls::ControlChange::SmartShift { free_spin: true, threshold: 10 })
                .is_err()
        );

        // Every single frame that ever reached the wire is strictly a root read or in READ_ONLY_CALLS/READ_ONLY_GETS.
        let sent = written.lock().unwrap();
        assert!(!sent.is_empty());
        for request in sent.iter() {
            assert_eq!(&request[..2], [REPORT_LONG, WIRED_INDEX]);
            let (idx, function) = (request[2] as usize, request[3] >> 4);
            if idx == 0 {
                assert!(function <= 1, "unexpected root function {function}");
            } else {
                let feat = ALL_FEATURES[idx];
                assert!(is_read_call(feat, function, &request[4..]), "non-read call sent: {feat:04x} fn {function}");
            }
        }
    }

    #[test]
    fn connect_probe_distinguishes_hidpp10_from_silence() {
        // HID++ 1.0 device answering protocol version 1.0.
        let mut hidpp10 = Some(FakeDevice::new(|request| vec![reply(request, &[1, 0, request[6]])]));
        let mut open_10 = || Ok(Box::new(hidpp10.take().unwrap()) as Box<dyn Transport>);
        let mut answers = Vec::new();
        assert_eq!(
            connect_probe(&mut open_10, "usage page ff00, usage 0002", false, &mut answers).err(),
            Some(ProbeFailure::NotHidpp2)
        );
        assert!(answers[0].contains("HID++ 1.x is not supported"), "{answers:?}");

        // Legacy device answering with HID++ 1.0 error 0x01 (invalid subID).
        let mut err10 = Some(FakeDevice::new(|request| vec![super::super::tests::receiver_error(request, 0x01)]));
        let mut open_err = || Ok(Box::new(err10.take().unwrap()) as Box<dyn Transport>);
        answers.clear();
        assert_eq!(
            connect_probe(&mut open_err, "usage page ff00, usage 0002", false, &mut answers).err(),
            Some(ProbeFailure::NotHidpp2)
        );
        assert!(answers[0].contains("HID++ 1.0 error 0x01"), "{answers:?}");

        // Silent device returns NoAnswer (retryable on Bluetooth, bounded on USB).
        let mut open_silent = || Ok(Box::new(silent_device()) as Box<dyn Transport>);
        answers.clear();
        assert_eq!(
            connect_probe(&mut open_silent, "usage page ff43, usage 0202", true, &mut answers).err(),
            Some(ProbeFailure::NoAnswer)
        );
    }
}
