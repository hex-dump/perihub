//! Detects supported devices when they are plugged in or unplugged.

use std::collections::{HashMap, HashSet};
use std::ffi::{CStr, CString};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use hidapi::{BusType, DeviceInfo, HidApi};
use serde::Serialize;

use crate::apex::Apex3Tkl;
use crate::config::{DeviceUses, KeyboardConfig};
use crate::conflicts::{self, Conflict};
use crate::corsair::device::{CorsairInfo, CorsairTask};
use crate::corsair::{self, BragiDevice};
use crate::error::{Error, Result};
use crate::g300::{self, G300Info, G300Task};
use crate::hidpp::controls::ControlsWanted;
use crate::hidpp::direct::{self, DirectModel};
use crate::hidpp::host::Look;
use crate::hidpp::models::{self, MouseModel};
use crate::hidpp::receiver::{self, Presence, UnsupportedDevice};
use crate::hidpp::{HidppDevice, Transport};
use crate::keyboard::{KeyInterfaces, KeyboardInfo, KeyboardTask};
use crate::logitech::LogitechTask;
use crate::logitech::{GKeyHandler, KeysLink, LightsMemory};
use crate::mouse::{MouseInfo, MouseTask, OpenFailure, ReceiverLink};
use crate::peripheral::qmk::{self, Found};
use crate::peripheral::task::{Identity, PeripheralTask};
use crate::peripheral::{self, PeripheralInfo, Protocol};
use crate::report_devices::{self, ReportDevice};
use crate::softmacro::KeyboardTriggers;
use crate::sync::LockExt;
use crate::worker::Worker;

/// How long giving the lights back waits for a request in doubt to end (see [`Worker::settle`]): requests used to
/// wait up to 30 s in the queue for it; quitting should not.
const RELEASE_SETTLE: Duration = Duration::from_secs(5);

const POLL_INTERVAL: Duration = Duration::from_secs(2);
/// How long a mouse that did not answer in time while it was opened waits before it is opened again.
const MOUSE_RETRY: Duration = Duration::from_secs(10);
/// The Send a report page counts as open this long after it last asked for the devices (it asks every
/// two seconds).
const REPORT_PAGE_OPEN: Duration = Duration::from_secs(6);
/// Start of the error shown while the system's HID access cannot be opened.
const HID_UNAVAILABLE: &str = "HID unavailable";
/// The wait before the first new try to open the system's HID access, and the longest wait.
const HID_RETRY_FIRST: Duration = Duration::from_secs(2);
const HID_RETRY_MAX: Duration = Duration::from_secs(30);

/// The wait after the `attempt`-th failure (1 for the first): 2 s, 4 s, 8 s, 16 s, then 30 s.
fn retry_delay(attempt: u32) -> Duration {
    HID_RETRY_FIRST.saturating_mul(1u32 << attempt.saturating_sub(1).min(5)).min(HID_RETRY_MAX)
}

/// Calls `attempt` until it works, waiting longer after each failure (see [`retry_delay`]).
/// `failed` is told the number of the failure, the error and the wait that follows.
fn retry_with_backoff<T, E>(
    mut attempt: impl FnMut() -> std::result::Result<T, E>,
    mut failed: impl FnMut(u32, &E, Duration),
    mut sleep: impl FnMut(Duration),
) -> T {
    let mut failures = 0u32;
    loop {
        match attempt() {
            Ok(value) => return value,
            Err(error) => {
                failures = failures.saturating_add(1);
                let wait = retry_delay(failures);
                failed(failures, &error, wait);
                sleep(wait);
            }
        }
    }
}

/// Runs one step of a detection pass; a panic in it is logged and counts as "nothing changed", so
/// the other steps and the next passes still run. A mutex the step held is recovered by
/// [`LockExt::lock_recover`].
fn guarded(what: &str, step: impl FnOnce() -> bool) -> bool {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(step)) {
        Ok(changed) => changed,
        Err(_) => {
            log::error!("detection of {what} panicked: skipped for this pass");
            false
        }
    }
}
/// Conflicting programs are looked for every this many detection passes (10 seconds).
/// How often a Corsair receiver without a connected device is asked again.
const CORSAIR_RECEIVER_RETRY: Duration = Duration::from_secs(10);
/// Wait between retries when a wired Corsair device hits a transient open error (e.g. while
/// re-enumerating on USB after a polling rate change).
const CORSAIR_OPEN_RETRY: Duration = Duration::from_secs(2);
/// Maximum transient open retries before marking a wired Corsair path failed until unplugged.
const CORSAIR_OPEN_RETRIES: u8 = 5;
const CONFLICT_CHECK_EVERY: u32 = 5;
/// While a mouse is open, the receivers are asked for the other devices paired with them every this
/// many passes (10 seconds).
const RECEIVER_SCAN_EVERY: u32 = 5;

const STEELSERIES: u16 = 0x1038;
pub const APEX_3_TKL: u16 = 0x1622;
/// Recognized but not supported yet: never opened, see issue #9.
pub const APEX_3: u16 = 0x161A;
const LOGITECH: u16 = 0x046D;
/// Shown while a mouse PeriHub has not seen yet sleeps behind its receiver.
const WIRELESS_MOUSE: &str = "Wireless mouse";

fn is_keyboard_config_interface(d: &DeviceInfo) -> bool {
    d.vendor_id() == STEELSERIES
        && d.product_id() == APEX_3_TKL
        && d.interface_number() == 1
        && ((d.usage_page() == 0xFFC0 && d.usage() == 1) || d.usage_page() == 0)
}

/// Usage page and usage of the HID++ collection of a Logitech device connected over Bluetooth Low Energy
/// (the request of issue #43 shows it next to the mouse, keyboard and consumer collections).
const BLE_HIDPP_PAGE: u16 = 0xFF43;
const BLE_HIDPP_USAGE: u16 = 0x0202;

/// How a mouse over Bluetooth is named in the log, and what the page says when its node is there and nothing
/// answered on it (no receiver is there to say that it sleeps: without this the mouse would stay out of sight).
const BLUETOOTH: &str = "Bluetooth";
const BLUETOOTH_SILENT: &str = "connected over Bluetooth, but it does not answer (asleep, out of range, taken by \
     another device, or busy with another program such as Logitech's software?)";
/// What the page says when the mouse over Bluetooth did not answer while another program was using it (see
/// `HidppDevice::other_program_flag`): it is not asleep. PeriHub asks again at every pass, so the mouse comes back
/// once that program lets it go.
const BLUETOOTH_IN_USE: &str = "connected over Bluetooth, but another program is using it (Logitech's software, \
     such as Onboard Memory Manager or G HUB?): close that program and PeriHub opens the mouse again by itself";

/// The message about a mouse over Bluetooth that did not answer, which goes away when its node does.
fn is_bluetooth_note(message: &str) -> bool {
    message.ends_with(BLUETOOTH_SILENT) || message.ends_with(BLUETOOTH_IN_USE)
}

/// The model of a Logitech mouse connected over Bluetooth Low Energy, if this is the node PeriHub reads it
/// through. Windows lists every collection with a path of its own: only the vendor-defined HID++ one is
/// opened, never the mouse or keyboard collections next to it. Linux has one hidraw node for the whole
/// device (`one_node`), which hidapi names after its first collection.
fn bluetooth_mouse(product_id: u16, usage_page: u16, usage: u16, one_node: bool) -> Option<&'static MouseModel> {
    let hidpp = usage_page == BLE_HIDPP_PAGE && usage == BLE_HIDPP_USAGE;
    if hidpp || one_node { models::find_bluetooth(product_id) } else { None }
}

/// "Long" HID++ collection (report 0x11) of a known mouse. On Windows it has a separate path
/// from the short one. A mouse connected over Bluetooth Low Energy has one collection of its own.
fn mouse_hidpp_interface(d: &DeviceInfo) -> Option<&'static MouseModel> {
    if d.vendor_id() != LOGITECH {
        return None;
    }
    if matches!(d.bus_type(), BusType::Bluetooth) {
        return bluetooth_mouse(d.product_id(), d.usage_page(), d.usage(), cfg!(target_os = "linux"));
    }
    let long_collection =
        (d.usage_page() == 0xFF00 && d.usage() == 2) || (d.usage_page() == 0 && d.interface_number() == 1);
    if long_collection { models::find(d.product_id()) } else { None }
}

/// The control interfaces of the Corsair devices PeriHub knows, one per device. On Windows an
/// interface can have more than one collection: the vendor-defined one is preferred (not verified
/// on a real device yet).
fn corsair_control_interfaces(devices: &[DeviceInfo]) -> Vec<(DeviceInfo, &'static corsair::models::CorsairModel)> {
    pick_collections(devices, |d| corsair::models::find(d.product_id()))
}

/// The control interfaces of the Corsair wireless receivers PeriHub knows.
fn corsair_receiver_interfaces(devices: &[DeviceInfo]) -> Vec<(DeviceInfo, ())> {
    pick_collections(devices, |d| corsair::models::is_receiver(d.product_id()).then_some(()))
}

/// One collection of interface 1 per Corsair device that `known` accepts.
fn pick_collections<T: Copy>(devices: &[DeviceInfo], known: impl Fn(&DeviceInfo) -> Option<T>) -> Vec<(DeviceInfo, T)> {
    let mut found: Vec<(DeviceInfo, T)> = Vec::new();
    for d in devices {
        let Some(model) = (d.vendor_id() == corsair::CORSAIR && d.interface_number() == corsair::CONTROL_INTERFACE)
            .then(|| known(d))
            .flatten()
        else {
            continue;
        };
        // Collections of the same interface share the serial number and product id.
        let same =
            found.iter().position(|(o, _)| o.product_id() == d.product_id() && o.serial_number() == d.serial_number());
        match same {
            Some(i) if found[i].0.usage_page() < 0xFF00 && d.usage_page() >= 0xFF00 => found[i] = (d.clone(), model),
            Some(_) => {}
            None => found.push((d.clone(), model)),
        }
    }
    found
}

/// What tells one unit of a model from another of the same model: its serial number, hashed with the model's USB ids so
/// that it is never kept, logged or shown as it is (the notes of unfinished save tests keep it, see the app's
/// save_test.rs). `None` when the device gives no serial number that tells units apart: none, shorter than 4
/// characters, one character over and over (cheap devices give "000000" or "1111" to every unit), or with no digit at
/// all (a name such as "Receiver" or the product's own, given to every unit).
pub fn unit_serial(vendor_id: u16, product_id: u16, serial: Option<&str>) -> Option<String> {
    let serial = serial?.trim();
    let first = serial.chars().next()?;
    if serial.chars().count() < 4 || serial.chars().all(|c| c == first) || !serial.chars().any(|c| c.is_ascii_digit()) {
        return None;
    }
    let digest = sha256(format!("perihub-unit:{vendor_id:04x}:{product_id:04x}:{serial}").as_bytes());
    Some(digest.iter().take(8).map(|b| format!("{b:02x}")).collect())
}

/// SHA-256, for [`unit_serial`].
fn sha256(data: &[u8]) -> [u8; 32] {
    use sha2::Digest as _;
    sha2::Sha256::digest(data).into()
}

/// The collection with the usage page `model`'s driver talks to. The Corsair devices of the older protocol have the same
/// usage page on interface 0, which carries their own events (and a mouse's answers, see `corsair_answers`; on a
/// keyboard also what is typed), and on interface 1, where they are asked: only the second is the driver's.
fn driver_collection(model: &peripheral::Model, usage_page: u16, interface: i32) -> bool {
    model.usage_page == Some(usage_page)
        && (!matches!(model.protocol, Protocol::CorsairLegacy(_) | Protocol::CorsairLegacyMouse(_))
            || model.interface == Some(interface))
}

/// The configuration collection of each device of another brand PeriHub knows, one per device: the
/// one with the usage page its driver talks to, or else the interface a source names. Devices of a
/// brand PeriHub has no driver for, and models missing from the tables, are never opened.
fn peripheral_collections(devices: &[DeviceInfo]) -> Vec<(DeviceInfo, &'static peripheral::Model)> {
    let same = |a: &DeviceInfo, b: &DeviceInfo| {
        a.vendor_id() == b.vendor_id() && a.product_id() == b.product_id() && a.serial_number() == b.serial_number()
    };
    let mut found: Vec<(DeviceInfo, &'static peripheral::Model)> = Vec::new();
    // On Windows an interface can have several collections: a vendor-defined one goes first.
    let mut ordered: Vec<&DeviceInfo> = devices.iter().collect();
    ordered.sort_by_key(|d| d.usage_page() < 0xFF00);
    for by_usage in [true, false] {
        for d in ordered.iter().copied() {
            let Some(model) = peripheral::find(d.vendor_id(), d.product_id()) else { continue };
            let matches = if by_usage {
                driver_collection(model, d.usage_page(), d.interface_number())
            } else {
                model.interface == Some(d.interface_number())
            };
            if matches && !found.iter().any(|(o, _)| same(o, d)) {
                found.push((d.clone(), model));
            }
        }
    }
    found
}

/// The HID++ collection with `usage` (2 long, 1 short) of the same interface as `of`, a Logitech
/// HID++ 1.0 mouse. On Windows each has a path of its own; on Linux they are the same node.
fn hidpp10_collection<'a>(devices: &'a [DeviceInfo], of: &DeviceInfo, usage: u16) -> Option<&'a DeviceInfo> {
    devices.iter().find(|d| {
        d.vendor_id() == of.vendor_id()
            && d.product_id() == of.product_id()
            && d.serial_number() == of.serial_number()
            && d.interface_number() == of.interface_number()
            && d.usage_page() == 0xFF00
            && d.usage() == usage
    })
}

/// The collection of a Logitech G213 or PRO K/DA that takes HID++ long reports (`long`), or the PRO K/DA's collection
/// of very long reports (`!long`), of the same interface as `of`. On Windows each has a path of its own.
fn hidpp_keyboard_collection<'a>(
    devices: &'a [DeviceInfo],
    of: &DeviceInfo,
    model: &peripheral::Model,
    long: bool,
) -> Option<&'a DeviceInfo> {
    devices.iter().find(|d| {
        d.vendor_id() == of.vendor_id()
            && d.product_id() == of.product_id()
            && d.serial_number() == of.serial_number()
            && d.interface_number() == of.interface_number()
            && match model.protocol {
                Protocol::LogitechG213 => {
                    long && peripheral::logitech_g213::is_command_collection(d.usage_page(), d.usage())
                }
                Protocol::LogitechProKda(_) => {
                    peripheral::logitech_pro_kda::is_collection(d.usage_page(), d.usage(), long)
                }
                _ => false,
            }
    })
}

/// Where a Corsair mouse of the older protocol without a keyboard collection on interface 0 (SCIMITAR RGB, HARPOON RGB)
/// answers: report 0e of its first interface (usage page ffc2, usage 3, a collection of its own on Windows; on Linux
/// the hidraw node of the whole interface, which also carries the mouse's movements), as the recording of issue #298
/// shows. It is asked on its interface 1. Models that carry a keyboard collection on interface 0 (SCIMITAR PRO RGB)
/// stay on interface 1 only.
fn corsair_answers<'a>(devices: &'a [DeviceInfo], of: &DeviceInfo) -> Option<&'a DeviceInfo> {
    devices.iter().find(|d| {
        d.vendor_id() == of.vendor_id()
            && d.product_id() == of.product_id()
            && d.serial_number() == of.serial_number()
            && d.interface_number() == 0
            && ((d.usage_page() == 0xFFC2 && d.usage() == 3) || (cfg!(target_os = "linux") && d.usage_page() == 1))
    })
}

/// Where an Attack Shark X11 sends what it reports by itself: on the interface it is asked on, in a collection that has a
/// path of its own on Windows.
fn attack_shark_events<'a>(devices: &'a [DeviceInfo], of: &DeviceInfo) -> Option<&'a DeviceInfo> {
    devices.iter().find(|d| {
        d.vendor_id() == of.vendor_id()
            && d.product_id() == of.product_id()
            && d.serial_number() == of.serial_number()
            && d.interface_number() == of.interface_number()
            && d.usage_page() == peripheral::attack_shark::EVENTS_PAGE
    })
}

// Two identical mice can both have an empty (or the same) serial number.
// Only Windows splits the top-level collections across handles.
#[cfg(any(windows, test))]
fn same_container(first: Option<u128>, other: Option<u128>) -> bool {
    first.is_some_and(|id| id != 0 && Some(id) == other)
}

#[cfg(windows)]
fn container_id(device: &hidapi::HidDevice) -> Option<u128> {
    let id = device.get_container_id().ok()?;
    Some(
        (u128::from(id.data1) << 96)
            | (u128::from(id.data2) << 80)
            | (u128::from(id.data3) << 64)
            | u128::from(u64::from_be_bytes(id.data4)),
    )
}

#[cfg(any(windows, test))]
fn take_collection_pair<T>(mut items: Vec<T>, main: usize, second: Option<usize>) -> (T, Option<T>) {
    let first = items.remove(main);
    let other = second.map(|i| items.remove(if i > main { i - 1 } else { i }));
    (first, other)
}

/// Main HID collection, optional second collection, and optional read-only diagnostic note for a
/// peripheral with split Windows collections.
struct SplitOpen {
    main: Box<dyn peripheral::Hid>,
    second: Option<Box<dyn peripheral::Hid>>,
    note: Option<String>,
}

#[cfg(any(windows, test))]
#[derive(Debug, Clone, PartialEq, Eq)]
enum SiblingStatus {
    Main { container: &'static str, desc: String },
    Candidate { open: std::result::Result<(), String>, container: &'static str, desc: Option<String> },
    OtherPage,
    OtherInterface,
}

#[cfg(any(windows, test))]
#[derive(Debug, Clone, PartialEq, Eq)]
struct CollectionDiag {
    interface: i32,
    usage_page: u16,
    usage: u16,
    status: SiblingStatus,
}

#[cfg(any(windows, test))]
fn container_state(id: Option<u128>) -> &'static str {
    match id {
        None => "none",
        Some(0) => "zero",
        Some(_) => "ok",
    }
}

#[cfg(any(windows, test))]
fn container_match(first: Option<u128>, other: Option<u128>) -> &'static str {
    if same_container(first, other) {
        "same"
    } else if other == Some(0) {
        "zero"
    } else if other.is_none() {
        "none"
    } else if first.is_some_and(|id| id != 0) {
        "diff"
    } else {
        "ok"
    }
}

#[cfg(any(windows, test))]
fn compact_error(s: &str) -> String {
    let clean = s.split_whitespace().collect::<Vec<_>>().join(" ");
    const MAX: usize = 80;
    if clean.chars().count() <= MAX {
        clean
    } else {
        let mut out: String = clean.chars().take(MAX).collect();
        out.push_str("...");
        out
    }
}

#[cfg(any(windows, test))]
fn summarize_descriptor_reports(descriptor: std::result::Result<&[u8], &str>) -> String {
    let bytes = match descriptor {
        Ok(b) => b,
        Err(e) => return format!("err({})", compact_error(e)),
    };
    let Some(collections) = crate::hid_descriptor::summarize(bytes) else {
        return format!("unparsed:{}b", bytes.len());
    };
    let mut parts = Vec::new();
    for report in collections.iter().flat_map(|c| &c.reports) {
        let mut kinds = Vec::new();
        if report.input > 0 {
            kinds.push(format!("i{}", report.input));
        }
        if report.output > 0 {
            kinds.push(format!("o{}", report.output));
        }
        if report.feature > 0 {
            kinds.push(format!("f{}", report.feature));
        }
        parts.push(format!("id{}:{}", report.id, kinds.join("/")));
    }
    if parts.is_empty() { "none".into() } else { parts.join(",") }
}

#[cfg(any(windows, test))]
fn format_collection_diag(entries: &[CollectionDiag]) -> String {
    entries
        .iter()
        .map(|entry| {
            let head = format!("if={} {:04x}/{:04x}", entry.interface, entry.usage_page, entry.usage);
            match &entry.status {
                SiblingStatus::Main { container, desc } => {
                    format!("{head} (main, container={container}, desc={desc})")
                }
                SiblingStatus::Candidate { open: Err(err), .. } => {
                    format!("{head} (open_err={})", compact_error(err))
                }
                SiblingStatus::Candidate { open: Ok(()), container, desc } => match desc {
                    Some(desc) => format!("{head} (container={container}, desc={desc})"),
                    None => format!("{head} (container={container})"),
                },
                SiblingStatus::OtherPage => format!("{head} (other-page)"),
                SiblingStatus::OtherInterface => format!("{head} (other-if)"),
            }
        })
        .collect::<Vec<_>>()
        .join("; ")
}

/// `first`, opened from `device`, and the other collections of the same usage page and interface of the same unit: on
/// Windows each top-level collection has a path of its own.
#[cfg(windows)]
fn sibling_collections(
    api: &HidApi,
    devices: &[DeviceInfo],
    device: &DeviceInfo,
    first: hidapi::HidDevice,
) -> Vec<hidapi::HidDevice> {
    let container = container_id(&first);
    let mut opened = vec![first];
    for info in devices {
        if info.vendor_id() != device.vendor_id()
            || info.product_id() != device.product_id()
            || info.usage_page() != device.usage_page()
            || info.path() == device.path()
            || info.interface_number() != device.interface_number()
        {
            continue;
        }
        if let Ok(dev) = info.open_device(api)
            && same_container(container, container_id(&dev))
        {
            opened.push(dev);
        }
    }
    opened
}

/// Opens the collection of a SinoWealth keyboard that declares its vendor report: several of them have the same usage
/// page and usage on Windows. If none does, the first one is opened: the driver sees it in its descriptor, asks the
/// keyboard for nothing and says so.
fn open_sinowealth_keyboard(
    api: &HidApi,
    devices: &[DeviceInfo],
    device: &DeviceInfo,
    match_descriptor: fn(&[u8]) -> bool,
) -> Result<Box<dyn peripheral::Hid>> {
    let first = device.open_device(api)?;
    #[cfg(not(windows))]
    {
        let _ = (devices, match_descriptor);
        Ok(Box::new(first))
    }
    #[cfg(windows)]
    {
        let mut opened = sibling_collections(api, devices, device, first);
        let mut buf = [0u8; crate::hid_descriptor::MAX_DESCRIPTOR];
        let matched = opened.iter().position(|dev| {
            dev.get_report_descriptor(&mut buf).is_ok_and(|n| match_descriptor(&buf[..n.min(buf.len())]))
        });
        Ok(Box::new(opened.swap_remove(matched.unwrap_or(0))))
    }
}

/// Opens a SinoWealth mouse: on a single node (Linux) just that node; when the system splits its
/// `0xFF00` collections into separate paths (Windows), opens them, reads each one's report
/// descriptor to tell which holds the commands (report 5) and which holds the configuration block
/// (one of the reports `config`), and returns `(commands, Some(config))` when they differ.
/// When no second collection is paired on Windows, attaches a read-only summary of all HID
/// collections seen for the same USB id (without opening other usage pages or interfaces, and
/// without recording paths, serial numbers or raw container IDs).
fn open_sinowealth(api: &HidApi, devices: &[DeviceInfo], device: &DeviceInfo, config: &[u8]) -> Result<SplitOpen> {
    let first = device.open_device(api)?;
    #[cfg(not(windows))]
    {
        let _ = (devices, config);
        Ok(SplitOpen { main: Box::new(first), second: None, note: None })
    }
    #[cfg(windows)]
    {
        let container = container_id(&first);
        let mut buf = [0u8; crate::hid_descriptor::MAX_DESCRIPTOR];
        let mut read_desc =
            |dev: &hidapi::HidDevice| -> std::result::Result<(peripheral::sinowealth::CollectionReports, String), String> {
                match dev.get_report_descriptor(&mut buf) {
                    Ok(n) => {
                        let slice = &buf[..n.min(buf.len())];
                        let reports = peripheral::sinowealth::collection_reports(slice, config);
                        let desc = summarize_descriptor_reports(Ok(slice));
                        Ok((reports, desc))
                    }
                    Err(e) => Err(e.to_string()),
                }
            };
        let first_desc = read_desc(&first);
        let first_roles = first_desc.as_ref().map(|(r, _)| *r).unwrap_or_default();
        let first_desc_text =
            first_desc.as_ref().map(|(_, d)| d.clone()).unwrap_or_else(|e| summarize_descriptor_reports(Err(e)));
        let mut opened = vec![first];
        let mut roles = vec![first_roles];
        let mut diag = Vec::new();
        for info in devices {
            if info.vendor_id() != device.vendor_id() || info.product_id() != device.product_id() {
                continue;
            }
            if info.path() == device.path() {
                diag.push(CollectionDiag {
                    interface: info.interface_number(),
                    usage_page: info.usage_page(),
                    usage: info.usage(),
                    status: SiblingStatus::Main {
                        container: container_state(container),
                        desc: first_desc_text.clone(),
                    },
                });
                continue;
            }
            if info.interface_number() != device.interface_number() {
                diag.push(CollectionDiag {
                    interface: info.interface_number(),
                    usage_page: info.usage_page(),
                    usage: info.usage(),
                    status: SiblingStatus::OtherInterface,
                });
                continue;
            }
            if info.usage_page() != device.usage_page() {
                diag.push(CollectionDiag {
                    interface: info.interface_number(),
                    usage_page: info.usage_page(),
                    usage: info.usage(),
                    status: SiblingStatus::OtherPage,
                });
                continue;
            }
            match info.open_device(api) {
                Ok(dev) => {
                    let other_container = container_id(&dev);
                    let match_state = container_match(container, other_container);
                    let desc = read_desc(&dev);
                    let desc_text =
                        desc.as_ref().map(|(_, d)| d.clone()).unwrap_or_else(|e| summarize_descriptor_reports(Err(e)));
                    if same_container(container, other_container) {
                        roles.push(desc.as_ref().map(|(r, _)| *r).unwrap_or_default());
                        opened.push(dev);
                    }
                    diag.push(CollectionDiag {
                        interface: info.interface_number(),
                        usage_page: info.usage_page(),
                        usage: info.usage(),
                        status: SiblingStatus::Candidate {
                            open: Ok(()),
                            container: match_state,
                            desc: Some(desc_text),
                        },
                    });
                }
                Err(e) => {
                    diag.push(CollectionDiag {
                        interface: info.interface_number(),
                        usage_page: info.usage_page(),
                        usage: info.usage(),
                        status: SiblingStatus::Candidate { open: Err(e.to_string()), container: "n/a", desc: None },
                    });
                }
            }
        }
        let (cmd, cfg) = peripheral::sinowealth::pick_collections(&roles).ok_or(Error::NotConnected)?;
        let (main, second) = take_collection_pair(opened, cmd, cfg);
        let note = second.is_none().then(|| format_collection_diag(&diag));
        Ok(SplitOpen { main: Box::new(main), second: second.map(|s| Box::new(s) as Box<dyn peripheral::Hid>), note })
    }
}

/// HID++ collection of a receiver: usage 2 is the long one, 1 the short one. On Linux both are the
/// same hidraw node.
fn receiver_collection(d: &DeviceInfo, usage: u16) -> bool {
    d.vendor_id() == LOGITECH
        && receiver::is_receiver(d.product_id())
        && ((d.usage_page() == 0xFF00 && d.usage() == usage)
            || (d.usage_page() == 0 && d.interface_number() == i32::from(receiver::hidpp_interface(d.product_id()))))
}

/// A Logitech device PeriHub reads on its own USB or Bluetooth connection (see [`direct`]), either
/// from the static tables or discovered dynamically by its HID++ collection.
struct DirectPaths {
    target: direct::DirectTarget,
    /// What it is kept under: the path of its first HID++ collection, or of its first collection.
    key: CString,
    /// Its openable HID++ collections, in the order they are tried, with resolved `(usage_page, usage)`.
    collections: Vec<(DeviceInfo, u16, u16)>,
    /// Every collection of the device, for the test report.
    listed: Vec<String>,
    /// Why PeriHub does not open it, if it does not.
    closed: Option<String>,
    /// Dynamically discovered device blocked on Linux specifically because its HID++ node carries typing.
    blocked_typing: bool,
    /// The report descriptors of its interfaces, as lines for the test report (see [`direct::descriptor_lines`]).
    descriptors: Vec<String>,
}

/// Reads the report descriptor of a Linux hidraw node from sysfs without opening the node.
#[cfg(target_os = "linux")]
fn sysfs_descriptor(path: &CStr) -> Option<Vec<u8>> {
    let path = path.to_str().ok()?;
    report_devices::read_sysfs(std::path::Path::new("/sys/class/hidraw"), path).descriptor
}

#[cfg(not(target_os = "linux"))]
fn sysfs_descriptor(_path: &CStr) -> Option<Vec<u8>> {
    None
}

/// The report descriptors of the interfaces of a device on its own connection, from sysfs and without opening any
/// node (a node that carries typing stays closed): the test report then shows whether an interface has a
/// keyboard collection. Only on Linux, where the hidraw node holds a whole interface.
#[cfg(target_os = "linux")]
fn interface_descriptors(same: &[&DeviceInfo]) -> Vec<String> {
    let mut nodes: Vec<(i32, Vec<u8>)> = Vec::new();
    for o in same {
        if let Some(descriptor) = sysfs_descriptor(o.path()) {
            let node = (o.interface_number(), descriptor);
            if !nodes.contains(&node) {
                nodes.push(node);
            }
        }
    }
    direct::descriptor_lines(&nodes)
}

#[cfg(not(target_os = "linux"))]
fn interface_descriptors(_same: &[&DeviceInfo]) -> Vec<String> {
    Vec::new()
}

/// While a device on its own USB connection has not answered, it is asked again this often: each
/// try waits up to a second for each collection and index.
const DIRECT_RETRY: Duration = Duration::from_secs(30);
/// How often a device that answered before, and whose thread ended, is opened again.
const DIRECT_REOPEN: Duration = Duration::from_secs(10);
/// Maximum probe attempts for a dynamically discovered USB device that never answers HID++ 2.0
/// before stopping until it is unplugged and plugged back in.
const DYNAMIC_USB_MAX_TRIES: u8 = 2;

/// Whether this collection or node can be tried as the HID++ channel of `model`.
/// Over Bluetooth on Linux (`one_node`), a mouse without typing has one hidraw node for the whole device.
fn direct_hidpp_node(model: &DirectModel, interface: i32, usage_page: u16, one_node: bool) -> bool {
    interface == model.interface
        && (direct::hidpp_collection(usage_page) || (model.bluetooth && !model.typing && one_node))
}

fn collection_text(d: &DeviceInfo) -> String {
    format!("interface {}, usage page {:04x}, usage {:04x}", d.interface_number(), d.usage_page(), d.usage())
}

/// Removes Logitech devices already shown via direct HID++ discovery from the unknown-device list so
/// they are not duplicated in Send a report or Test my device.
fn filter_direct_from_report_devices(report: &mut Vec<ReportDevice>, receivers: &[ReceiverReport]) {
    let direct_ids: HashSet<u16> = receivers.iter().filter(|r| r.direct).map(|r| r.product_id).collect();
    report.retain(|d| !(d.vendor_id == LOGITECH && direct_ids.contains(&d.product_id)));
}

/// The Logitech devices of [`direct::DIRECT`] connected, plus any unlisted Logitech (`046d:*`) USB
/// or Bluetooth HID++ 2.0 candidates discovered dynamically in strict read-only mode. A collection
/// whose path also carries a keyboard's typing is never opened: on Linux one node holds every
/// collection of an interface, and dynamically discovered nodes are only opened after verifying
/// their sysfs report descriptor carries no typing.
fn direct_devices(devices: &[DeviceInfo]) -> Vec<DirectPaths> {
    let mut found: Vec<DirectPaths> = Vec::new();
    let mut seen: Vec<(u16, Option<String>)> = Vec::new();
    // Whether each device found has no HID++ collection of its model's interface (see below).
    let mut no_hidpp: Vec<bool> = Vec::new();
    for d in devices {
        let Some(model) = (d.vendor_id() == LOGITECH).then(|| direct::find(d.product_id())).flatten() else { continue };
        let id = (d.product_id(), d.serial_number().map(str::to_owned));
        if seen.contains(&id) {
            continue;
        }
        seen.push(id.clone());
        let same: Vec<&DeviceInfo> = devices
            .iter()
            .filter(|o| o.vendor_id() == LOGITECH && (o.product_id(), o.serial_number().map(str::to_owned)) == id)
            .collect();
        let mut listed: Vec<String> = same.iter().map(|o| collection_text(o)).collect();
        listed.sort();
        listed.dedup();
        let typing = |o: &DeviceInfo| {
            model.carries_typing(
                cfg!(target_os = "linux"),
                devices
                    .iter()
                    .any(|k| k.path() == o.path() && direct::is_keyboard_collection(k.usage_page(), k.usage())),
            )
        };
        let one_node = cfg!(target_os = "linux");
        let hidpp: Vec<&DeviceInfo> = same
            .iter()
            .copied()
            .filter(|o| direct_hidpp_node(model, o.interface_number(), o.usage_page(), one_node))
            .collect();
        let mut collections: Vec<(DeviceInfo, u16, u16)> = Vec::new();
        for o in hidpp.iter().filter(|o| !typing(o)) {
            if !collections.iter().any(|(c, _, _)| c.path() == o.path()) {
                collections.push(((*o).clone(), o.usage_page(), o.usage()));
            }
        }
        collections.sort_by_key(|&(_, page, usage)| direct::try_order(page, usage));
        let closed = if !collections.is_empty() {
            None
        } else if model.carries_typing(cfg!(target_os = "linux"), false) || !hidpp.is_empty() {
            Some(direct::SHARED_TYPING_REASON.into())
        } else if model.bluetooth {
            Some("no HID++ collection (usage page ff43 or ff00)".into())
        } else {
            Some(format!("no HID++ collection (usage page ff43 or ff00) on interface {}", model.interface))
        };
        let key = collections.first().map_or_else(|| d.path().to_owned(), |(c, _, _)| c.path().to_owned());
        let descriptors = interface_descriptors(&same);
        found.push(DirectPaths {
            target: direct::DirectTarget::from_model(model),
            key,
            collections,
            listed,
            closed,
            blocked_typing: false,
            descriptors,
        });
        no_hidpp.push(hidpp.is_empty());
    }
    // One device can list a collection under another serial number (Windows lists the PRO K/DA's typing and
    // media collections apart from its HID++ ones): the same model then showed twice, "USB cable" with no HID++
    // collection beside the keyboard that answered, and the app drew two pages with one key (issue #40). A
    // listing with no HID++ collection at all is left out when another of the same model has one.
    let reached: Vec<u16> =
        found.iter().zip(&no_hidpp).filter(|(_, none)| !**none).map(|(p, _)| p.target.product_id).collect();
    let mut no_hidpp = no_hidpp.into_iter();
    found.retain(|p| !no_hidpp.next().unwrap_or(false) || !reached.contains(&p.target.product_id));

    // Dynamically discover unlisted Logitech USB and Bluetooth devices exposing a HID++ collection.
    let dynamic_nodes: Vec<direct::HidCandidateNode> = devices
        .iter()
        .filter_map(|d| {
            let bluetooth = match d.bus_type() {
                BusType::Usb => false,
                BusType::Bluetooth => true,
                _ => return None,
            };
            if d.vendor_id() != LOGITECH || direct::is_known_logitech(d.product_id()) {
                return None;
            }
            let product = d
                .product_string()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|s| report_devices::hide_in_text(s.to_owned(), d.serial_number()));
            Some(direct::HidCandidateNode {
                vendor_id: d.vendor_id(),
                product_id: d.product_id(),
                product,
                path: d.path().to_owned(),
                interface: d.interface_number(),
                usage_page: d.usage_page(),
                usage: d.usage(),
                bluetooth,
                descriptor: sysfs_descriptor(d.path()),
            })
        })
        .collect();
    for candidate in direct::discover_dynamic(&dynamic_nodes, cfg!(target_os = "linux")) {
        let collections: Vec<(DeviceInfo, u16, u16)> = candidate
            .collections
            .into_iter()
            .filter_map(|(path, page, usage)| {
                let info = devices.iter().find(|d| d.path() == path.as_c_str())?;
                Some((info.clone(), page, usage))
            })
            .collect();
        found.push(DirectPaths {
            target: candidate.target,
            key: candidate.key,
            collections,
            listed: candidate.listed,
            closed: candidate.closed,
            blocked_typing: candidate.blocked_typing,
            descriptors: candidate.descriptors,
        });
    }
    found
}

/// What PeriHub knows of a device on its own USB or Bluetooth connection.
struct DirectState {
    /// What it read, once the device answered.
    device: Option<UnsupportedDevice>,
    /// The collection and device index it answered on.
    reached: Option<(CString, u8)>,
    /// What each collection and index answered, for the test report.
    answers: Vec<String>,
    last_try: Option<Instant>,
    /// The system refused to open it (on Linux, no udev rule gives access to it).
    denied: bool,
    /// Dynamically discovered candidate (not in the static tables).
    dynamic: bool,
    /// Failed probe attempts for a dynamic USB candidate before stopping until replugged.
    attempts: u8,
    /// Dynamic candidate explicitly answered non-HID++ 2.0 (or exceeded USB probe tries) or reported
    /// an out-of-scope kind: stop probing until unplugged and plugged back in.
    give_up: bool,
}

/// A receiver's long HID++ collection, and its short one when that has a path of its own (Windows).
type ReceiverPaths = (DeviceInfo, Option<DeviceInfo>);

/// What a receiver's slots hold.
#[derive(Default)]
struct Probe {
    /// Slots whose device answers.
    online: Vec<u8>,
    /// Slots whose paired device is turned off or asleep.
    asleep: Vec<u8>,
    /// What each slot answered, for test reports.
    answers: Vec<String>,
}

/// Opens `path` again for [`HidppDevice::reopen_with`], with a hidapi context of its own, made the first time.
fn reopener(path: &CStr) -> crate::hidpp::Reopen {
    let path = path.to_owned();
    let mut api: Option<HidApi> = None;
    Box::new(move || {
        if api.is_none() {
            api = Some(HidApi::new()?);
        }
        let api = api.as_ref().expect("made above");
        Ok(Box::new(api.open_path(&path)?) as Box<dyn Transport>)
    })
}

/// An error that says the mouse was busy, not that it cannot be opened: it is asked again later.
fn is_transient_open_error(error: &Error) -> bool {
    matches!(error, Error::Timeout) || error.is_write_stall()
}

/// An error that can happen briefly while a Corsair device boots or re-enumerates on USB (for
/// example after a polling rate write on property `0x01`).
fn is_transient_corsair_open_error(error: &Error) -> bool {
    if is_permission_error(error) {
        return false;
    }
    is_transient_open_error(error)
        || matches!(error, Error::Hid(_))
        || matches!(error, Error::Protocol(msg) if msg.starts_with("the device did not answer"))
}

fn open_channel(api: &HidApi, info: &DeviceInfo) -> Result<hidapi::HidDevice> {
    info.open_device(api).map_err(Error::from)
}

/// Pings the slots of a receiver. `open`: the slots of the devices PeriHub has open on it (see [`ask_slots`]).
fn probe(api: &HidApi, (long, short): &ReceiverPaths, open: &[u8]) -> Result<Probe> {
    let bus = receiver::bus(long.path());
    let long_dev = open_channel(api, long)?;
    let short_dev = short.as_ref().map(|d| open_channel(api, d)).transpose()?;
    // On Windows the ping goes to the short collection, and the answer is read on both.
    let (channel, long): (&dyn Transport, Option<&dyn Transport>) = match &short_dev {
        Some(dev) => (dev, Some(&long_dev)),
        None => (&long_dev, None),
    };
    ask_slots(channel, long, &bus, open)
}

/// Pings each slot, taking a turn on the receiver's bus for each ping, so that none goes out while a device's
/// thread waits for an answer through the same receiver. A slot in `open` holds a device PeriHub has open: its
/// own thread asks it and notices when it is gone, so it is not pinged here (issue #124: every ten seconds the
/// open mouse got a ping from here, over whatever its thread was sending it) and counts as online.
fn ask_slots(channel: &dyn Transport, long: Option<&dyn Transport>, bus: &receiver::Bus, open: &[u8]) -> Result<Probe> {
    let mut found = Probe::default();
    let mut timeouts = 0;
    for slot in receiver::SLOTS {
        if open.contains(&slot) {
            found.answers.push(format!("slot {slot}: open in PeriHub"));
            found.online.push(slot);
            continue;
        }
        let (presence, answer) = {
            let _turn = receiver::take_turn(bus);
            receiver::ping_answer(channel, long, slot)?
        };
        found.answers.push(format!("slot {slot}: {answer}"));
        match presence {
            Some(Presence::Online) => found.online.push(slot),
            Some(Presence::Asleep) => found.asleep.push(slot),
            Some(Presence::Empty) => {}
            None => {
                // A receiver that does not answer twice: nothing more to ask it in this pass.
                timeouts += 1;
                if timeouts == 2 {
                    break;
                }
            }
        }
    }
    Ok(found)
}

fn open_behind(api: &HidApi, (long, short): &ReceiverPaths, slot: u8, read_only: bool) -> Result<HidppDevice> {
    let short_dev = match short {
        Some(info) => Some(Box::new(open_channel(api, info)?) as Box<dyn Transport>),
        None => None,
    };
    HidppDevice::behind_receiver_on(receiver::bus(long.path()), open_channel(api, long)?, short_dev, slot, read_only)
}

/// The model of the device in `slot`, or a description of a device PeriHub does not support.
fn identify(
    api: &HidApi,
    paths: &ReceiverPaths,
    slot: u8,
) -> Result<std::result::Result<&'static MouseModel, UnsupportedDevice>> {
    let mut dev = open_behind(api, paths, slot, true)?;
    let model = match dev.wireless_id() {
        Ok(id) => id.and_then(models::find_wireless),
        Err(Error::Unreachable) => return Err(Error::Unreachable),
        // Without the list of ids (on a Logi Bolt receiver it can lack the LIGHTSPEED one) the
        // device is not one PeriHub knows: the test report shows what it has.
        Err(_) => None,
    };
    // Nothing behind a receiver PeriHub only reads is opened as a mouse it could write to.
    let model = model.filter(|_| !receiver::reads_only(paths.0.product_id()));
    match model {
        Some(model) => Ok(Ok(model)),
        None => Ok(Err(UnsupportedDevice::read_recorded(&mut dev, slot, paths.0.product_id())?)),
    }
}

/// The HID collections of every Logitech receiver connected, by product id, for test reports:
/// they show why PeriHub cannot reach a receiver.
fn receiver_collections(api: &HidApi) -> Vec<(u16, Vec<String>)> {
    let mut found: Vec<(u16, Vec<String>)> = Vec::new();
    for d in api.device_list().filter(|d| d.vendor_id() == LOGITECH && receiver::is_receiver(d.product_id())) {
        let collection =
            format!("interface {}, usage page {:04x}, usage {:04x}", d.interface_number(), d.usage_page(), d.usage());
        match found.iter_mut().find(|(id, _)| *id == d.product_id()) {
            Some((_, list)) if list.contains(&collection) => {}
            Some((_, list)) => list.push(collection),
            None => found.push((d.product_id(), vec![collection])),
        }
    }
    for (_, list) in &mut found {
        list.sort();
    }
    found.sort_by_key(|(id, _)| *id);
    found
}

/// A Logitech receiver that is connected, for the test report that helps support what is paired
/// with it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReceiverReport {
    pub product_id: u16,
    /// "LIGHTSPEED receiver", "Logi Bolt receiver", "Unifying receiver" or "Nano receiver".
    pub name: &'static str,
    /// Its HID collections, such as "interface 2, usage page ff00, usage 0002".
    pub collections: Vec<String>,
    /// A Logi Bolt receiver: nothing paired with it is supported yet.
    pub bolt: bool,
    /// A Unifying receiver: nothing paired with it is supported yet, and on Linux PeriHub's udev
    /// rule does not open it (see [`receiver::UNIFYING`]).
    pub unifying: bool,
    /// PeriHub found the collection it talks to the paired devices through.
    pub reachable: bool,
    /// The system refused to open it (on Linux, no udev rule gives access to it).
    pub denied: bool,
    /// What each of its slots answered the last time PeriHub asked, or why it could not ask.
    pub slots: Vec<String>,
    /// Slots whose device PeriHub has open by its features: its DPI can be read and changed now.
    pub open_slots: Vec<u8>,
    /// Paired devices that answer and that PeriHub does not support yet.
    pub unsupported: Vec<UnsupportedDevice>,
    /// Paired devices that answer and that PeriHub could not open, one line each: the slot, and what went wrong.
    pub unopened: Vec<String>,
    /// Not a receiver: a device on its own USB connection (see [`direct`]). `name` says how it
    /// connects, `slots` what its HID++ collections answered, and `unsupported` holds the device
    /// itself, always, with what PeriHub could read of it; its "slot" is the HID++ device index.
    pub direct: bool,
    /// For a device on its own connection: the report descriptors of its interfaces (Linux, from sysfs), one line
    /// each, with their top-level collections and the bytes. Empty for a receiver.
    pub descriptors: Vec<String>,
}

/// A Logitech mouse PeriHub recognized and could not open (issue #379), for its test report.
#[derive(Debug, Clone, Serialize)]
pub struct UnopenedMouse {
    pub product_id: u16,
    /// Model name from PeriHub's list.
    pub model: String,
    /// The id it has over Bluetooth, when it is connected that way.
    pub bluetooth: Option<u16>,
    /// Which receiver and slot, when it is behind one.
    pub link: Option<ReceiverLink>,
    /// The error as it came, without the step and the request.
    pub error: String,
    /// What PeriHub was doing: "reading the profile list".
    pub step: String,
    /// The request that failed, if it was one: "0x8100 function 5".
    pub request: Option<String>,
    /// Every request and answer up to the failure, as a transcript (`crate::replay`) in JSON. Empty if nothing was
    /// recorded. Nothing in it tells the unit apart.
    pub transcript: String,
    /// The whole message, as the log and the mouse page show it.
    pub message: String,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct DeviceStatus {
    pub keyboard: Option<KeyboardInfo>,
    pub mouse: Option<MouseInfo>,
    /// Last connection error, to show to the user (e.g. missing permissions).
    pub keyboard_error: Option<String>,
    pub mouse_error: Option<String>,
    /// Connected mice PeriHub recognized and could not open, for their test report.
    pub mouse_unopened: Vec<UnopenedMouse>,
    /// A mouse paired with a connected LIGHTSPEED receiver that is turned off or asleep: its
    /// model, if PeriHub has seen it since it started.
    pub mouse_asleep: Option<String>,
    /// A keyboard PeriHub recognizes but does not support yet: it is not opened.
    pub unsupported_keyboard: Option<String>,
    /// Running programs that take control of the devices, such as Logitech G HUB.
    pub conflicts: Vec<String>,
    /// A Logitech G300.
    pub g300: Option<G300Info>,
    pub g300_error: Option<String>,
    /// Corsair mice and keyboards (experimental support).
    pub corsair: Vec<CorsairInfo>,
    pub corsair_error: Option<String>,
    /// Mice and keyboards of other brands, from published protocol documentation (experimental).
    pub peripherals: Vec<PeripheralInfo>,
    pub peripheral_error: Option<String>,
    /// Keyboards with QMK firmware found by their raw HID collection, open or not.
    pub qmk: Vec<QmkKeyboard>,
    /// Connected Logitech receivers (LIGHTSPEED and Logi Bolt).
    pub receivers: Vec<ReceiverReport>,
    /// Running programs that set their own DPI and other settings on Logitech devices (Solaar,
    /// logiops): they may undo what PeriHub sets on the devices it knows by their features.
    pub logitech_programs: Vec<String>,
    /// PeriHub runs in a Flatpak sandbox and cannot see the other programs running (see
    /// [`conflicts::sandboxed`]).
    pub sandboxed: bool,
    /// The first detection pass is over. Until then the lists above are empty because nothing was looked
    /// at yet, not because nothing is connected: the interface must not offer a report for it.
    pub scanned: bool,
    /// The kinds of device PeriHub is used with: one that is off is in none of the lists above.
    pub uses: DeviceUses,
}

impl DeviceStatus {
    /// Without the kinds that are off: at once, though the next detection pass is what closes them.
    fn of_used(mut self) -> Self {
        let uses = self.uses;
        if !uses.keyboard {
            (self.keyboard, self.keyboard_error, self.unsupported_keyboard) = (None, None, None);
            self.qmk.clear();
        }
        if !uses.mouse {
            (self.mouse, self.mouse_error, self.mouse_asleep) = (None, None, None);
            (self.g300, self.g300_error) = (None, None);
            self.mouse_unopened.clear();
        }
        let used = |keyboard| if keyboard { uses.keyboard } else { uses.mouse };
        self.corsair.retain(|d| used(d.kind == corsair::models::Kind::Keyboard));
        self.peripherals.retain(|d| used(d.kind == peripheral::Kind::Keyboard));
        // With nothing behind it but what is off, it is not a receiver whose mouse does not answer.
        let of_mouse = self.mouse.as_ref().and_then(|m| m.link.as_ref()).map(|link| link.receiver_id);
        self.receivers.retain_mut(|r| {
            let had = !r.unsupported.is_empty();
            r.unsupported.retain(|d| uses.logitech(d.kind));
            !had || !r.unsupported.is_empty() || of_mouse == Some(r.product_id)
        });
        self
    }
}

/// A keyboard with QMK firmware: PeriHub reads Vial keyboards by itself, and other keyboards with a raw
/// HID collection only once the user turns them on as VIA keyboards.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct QmkKeyboard {
    /// "vvvv:pppp", as in the peripherals.
    pub key: String,
    pub vendor_id: u16,
    pub product_id: u16,
    pub brand: String,
    pub name: String,
    pub vial: bool,
    /// PeriHub may open it: a Vial keyboard, or one the user turned on.
    pub enabled: bool,
    /// Open now, with a page of its own.
    pub open: bool,
    /// The system refused to open it (on Linux, no rule opens its raw HID interface).
    pub denied: bool,
}

#[derive(Default)]
struct Slots {
    keyboard: Option<(Worker<KeyboardTask>, KeyboardInfo)>,
    mouse: Option<(Worker<MouseTask>, MouseInfo)>,
    /// The Logitech G300, by the path of its vendor collection.
    g300: Option<(CString, Worker<G300Task>, G300Info)>,
    /// G300 that failed to open: not retried until it is plugged in again.
    g300_failed: Option<CString>,
    g300_error: Option<String>,
    /// Open Corsair devices, by the path of their control interface.
    corsair: Vec<(CString, Worker<CorsairTask>, CorsairInfo)>,
    corsair_error: Option<String>,
    /// Corsair devices that failed to open: not retried until they are plugged in again.
    corsair_failed: Vec<CString>,
    /// Corsair receivers without a connected device, and when they were last asked.
    corsair_waiting: HashMap<CString, std::time::Instant>,
    /// Wired Corsair devices that hit a transient open error (e.g. during USB re-enumeration after
    /// a polling rate change): `(last_attempt, attempts)` until they open or hit `CORSAIR_OPEN_RETRIES`.
    corsair_open_retries: HashMap<CString, (std::time::Instant, u8)>,
    /// Open devices of other brands, by the path of their configuration collection.
    peripherals: Vec<(CString, Worker<PeripheralTask>, PeripheralInfo)>,
    peripheral_error: Option<String>,
    /// Devices of other brands that failed to open: not retried until they are plugged in again.
    peripheral_failed: Vec<CString>,
    /// Devices that did not answer (asleep, or away from their receiver), and when they were asked.
    peripheral_waiting: HashMap<CString, std::time::Instant>,
    /// QMK keyboards found, and the paths of those the system refused to open (asked again at every
    /// pass: a rule may have been installed since).
    qmk: Vec<QmkKeyboard>,
    qmk_denied: HashSet<CString>,
    /// The hashed serial number (see [`unit_serial`]) of each open mouse, G300 and device of another brand that gave
    /// one, by the id of its thread ([`Worker::id`]).
    serials: HashMap<u64, String>,
    /// Set by the mouse's thread while another program controls the mouse.
    mouse_host_mode: Option<Arc<AtomicBool>>,
    reported_host_mode: bool,
    /// Enabled profiles from the mouse's last directory read.
    mouse_enabled_profiles: Option<Arc<Mutex<Vec<bool>>>>,
    conflicts: Vec<Conflict>,
    keyboard_error: Option<String>,
    mouse_error: Option<String>,
    /// Path of the open mouse, to notice when it goes away while another one is connected.
    mouse_path: Option<CString>,
    /// Unverified mouse that failed to open: not retried until it is plugged in again.
    mouse_failed: Option<CString>,
    /// Connected mice that failed to open, by the path of the mouse or of its receiver.
    mouse_unopened: HashMap<CString, UnopenedMouse>,
    /// Mouse that did not answer in time while it was opened, and when: asked again after [`MOUSE_RETRY`].
    mouse_waiting: Option<(CString, Instant)>,
    mouse_asleep: Option<String>,
    /// What the receivers have that PeriHub cannot open, shown while no mouse is open.
    receiver_note: Option<String>,
    unsupported_keyboard: Option<String>,
    /// Model last seen behind each receiver (by path), to name it while it sleeps.
    receiver_models: HashMap<CString, &'static str>,
    /// Devices PeriHub does not support, by receiver and slot: not identified again.
    receiver_unsupported: HashMap<(CString, u8), UnsupportedDevice>,
    /// Connected Logitech receivers, for test reports.
    receivers: Vec<ReceiverReport>,
    /// What each receiver's slots answered (by path), for test reports.
    receiver_answers: HashMap<CString, Vec<String>>,
    /// Receivers the system refused to open (by path).
    receiver_denied: HashSet<CString>,
    /// What went wrong with the slots that answered and whose device could not be opened, by receiver and slot.
    receiver_unopened: HashMap<(CString, u8), String>,
    /// Slots that answered the last time each receiver was asked (by path).
    receiver_online: HashMap<CString, Vec<u8>>,
    /// Devices PeriHub knows by their features, open on their own thread, by receiver path and slot,
    /// with the receiver's product id. A device on its own USB connection is here too, by the path of
    /// its HID++ collection and its device index, with its own product id.
    logitech: HashMap<(CString, u8), (Worker<LogitechTask>, u16)>,
    /// Logitech devices on their own USB connection, by [`DirectPaths::key`].
    direct: HashMap<CString, DirectState>,
    logitech_programs: Vec<&'static str>,
    /// Interfaces of the connected keyboard that report key presses.
    key_interfaces: KeyInterfaces,
    /// The connected devices PeriHub does not know, for a device request.
    report_devices: Vec<ReportDevice>,
    /// The first detection pass is over.
    scanned: bool,
    /// What was read from the nodes of those devices (their report descriptors), once each.
    report_details: report_devices::DetailsCache,
    /// The Send a report page asked for the list of devices this recently: only then are the feature
    /// reports of those devices read (see [`crate::feature_reports`]), never in the background.
    report_page_seen: Option<std::time::Instant>,
    /// Keys of the connected keyboard's map that start software macros, kept by its thread.
    keyboard_macro_keys: Option<Arc<Mutex<Vec<u8>>>>,
}

impl Slots {
    /// Whether a wired Corsair path is eligible for an open attempt now (neither already open,
    /// permanently failed, nor cooling down after a transient open error).
    fn corsair_ready_to_open(&self, path: &CStr) -> bool {
        !self.corsair.iter().any(|(p, _, _)| p.as_c_str() == path)
            && !self.corsair_failed.iter().any(|p| p.as_c_str() == path)
            && self.corsair_open_retries.get(path).is_none_or(|(at, _)| at.elapsed() >= CORSAIR_OPEN_RETRY)
    }

    /// Records a wired Corsair open failure. Transient boot/re-enumeration errors retry up to
    /// `CORSAIR_OPEN_RETRIES` times before entering `corsair_failed`, so a mouse reconnecting
    /// after `SET 0x01` is not permanently locked out. Returns `true` if `corsair_error` changed.
    fn record_corsair_open_failure(&mut self, path: CString, model_name: &str, error: Error) -> bool {
        if is_transient_corsair_open_error(&error) {
            let attempts = self.corsair_open_retries.get(&path).map_or(0, |&(_, n)| n).saturating_add(1);
            if attempts < CORSAIR_OPEN_RETRIES {
                log::info!(
                    "Corsair {model_name}: transient open error (attempt {attempts}/{CORSAIR_OPEN_RETRIES}): {error}"
                );
                self.corsair_open_retries.insert(path, (std::time::Instant::now(), attempts));
                return false;
            }
            self.corsair_open_retries.remove(&path);
        }
        let message = format!("Corsair {model_name}: {}", open_error_message(error));
        // Without the udev rule it is tried again at every pass: said once, not every time.
        let new = self.corsair_error.as_ref() != Some(&message);
        if new {
            log::warn!("{message}");
        }
        if !message.contains("permission denied") {
            self.corsair_failed.push(path);
        }
        self.corsair_error = Some(message);
        new
    }

    /// Keeps the hashed serial number of a device just opened on `worker`, and forgets those of the devices closed
    /// since. The ids are never given twice, so a stale one could not name another device; this only keeps the map small.
    fn keep_serial(&mut self, worker: u64, serial: Option<String>) {
        let open: HashSet<u64> = self
            .mouse
            .iter()
            .map(|(w, _)| w.id())
            .chain(self.g300.iter().map(|(_, w, _)| w.id()))
            .chain(self.peripherals.iter().map(|(_, w, _)| w.id()))
            .collect();
        self.serials.retain(|id, _| open.contains(id));
        if let Some(serial) = serial {
            self.serials.insert(worker, serial);
        }
    }

    /// Forgets the mice that failed to open whose path is gone, with the message of one that is not there any more.
    /// Returns `true` if there was one.
    fn forget_unopened(&mut self, present: impl Fn(&CStr) -> bool) -> bool {
        self.receiver_unopened.retain(|(path, _), _| present(path));
        let gone: Vec<CString> = self.mouse_unopened.keys().filter(|path| !present(path)).cloned().collect();
        for path in &gone {
            if let Some(mouse) = self.mouse_unopened.remove(path)
                && self.mouse_error.as_ref() == Some(&mouse.message)
            {
                self.mouse_error = None;
            }
        }
        !gone.is_empty()
    }

    /// The lines of [`ReceiverReport::unopened`] for the receiver on `paths`.
    fn unopened_behind(&self, paths: &[&CStr]) -> Vec<String> {
        let mut found: Vec<(u8, &String)> = self
            .receiver_unopened
            .iter()
            .filter(|((path, _), _)| paths.contains(&path.as_c_str()))
            .map(|((_, slot), text)| (*slot, text))
            .collect();
        found.sort();
        found.into_iter().map(|(slot, text)| format!("slot {slot}: {text}")).collect()
    }

    /// The mouse that did not answer while it was opened, while it still waits to be asked again.
    fn waiting_mouse(&self) -> Option<CString> {
        self.mouse_waiting.as_ref().filter(|(_, at)| at.elapsed() < MOUSE_RETRY).map(|(path, _)| path.clone())
    }
}

pub type Listener = Box<dyn Fn(&DeviceStatus) + Send + Sync>;

/// What is kept for a device's wheels and buttons, changed as it connected: the device had other settings of its own
/// (see [`crate::hidpp::controls::own_before`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefreshedControls {
    pub key: String,
    pub before: ControlsWanted,
    pub now: ControlsWanted,
}

impl RefreshedControls {
    /// Puts it in `saved`, unless the user changed something since: that change has the new originals already.
    pub fn store(&self, saved: &mut HashMap<String, ControlsWanted>) -> bool {
        match saved.get_mut(&self.key) {
            Some(kept) if *kept == self.before => {
                *kept = self.now.clone();
                true
            }
            _ => false,
        }
    }
}

#[derive(Clone)]
pub struct Manager {
    slots: Arc<Mutex<Slots>>,
    keyboard_config: Arc<Mutex<KeyboardConfig>>,
    /// Mice whose memory format is untested may be saved to (see [`MouseTask::open`]).
    untested_saves: bool,
    /// The DPI to set on the devices PeriHub knows by their features, by settings key.
    logitech_dpi: Arc<Mutex<HashMap<String, u16>>>,
    /// What to set on the wheels and buttons of those devices, by settings key.
    logitech_controls: Arc<Mutex<HashMap<String, ControlsWanted>>>,
    /// Those that changed as a device connected, for the settings (see [`Manager::take_refreshed_controls`]).
    refreshed_controls: Arc<Mutex<Vec<RefreshedControls>>>,
    /// The lights of the keyboards PeriHub knows by their features, by settings key: the look it
    /// shows again every time such a keyboard connects (this session only), the last look shown
    /// (saved in the settings), and how host mode went.
    logitech_lights: Arc<Mutex<HashMap<String, LightsMemory>>>,
    /// The G keys of the keyboards PeriHub knows by their features: what each key runs, by settings key,
    /// and what runs the macros (see [`Manager::set_logitech_gkeys`]).
    logitech_keys: KeysLink,
    /// Keyboards with a raw HID collection the user turned on as VIA keyboards, by "vvvv:pppp".
    qmk_enabled: Arc<Mutex<HashSet<String>>>,
    uses: Arc<Mutex<DeviceUses>>,
}

impl Manager {
    /// Starts detection in the background. `listener` is called on every change.
    /// `untested_saves`: a mouse whose memory format is untested may be saved to, each save undone
    /// unless the user keeps it. Only the interface asks that; the command line never saves to one.
    /// `logitech_dpi`: the DPI to set on the devices PeriHub knows by their features every time they
    /// connect, by settings key (see [`Manager::set_logitech_dpi`]); `logitech_controls` what to set on their
    /// wheels and buttons (see [`Manager::set_logitech_controls`]). `qmk_keyboards`: the keyboards
    /// the user turned on as VIA keyboards (see [`Manager::set_qmk_enabled`]). `logitech_looks`: the
    /// last look shown on each keyboard whose lights PeriHub drove; `logitech_drive`: the keyboards
    /// whose lights the user wants PeriHub to drive, taken with that look whenever they connect.
    // Each argument is something the settings hold, set before the first device is opened.
    #[allow(clippy::too_many_arguments)]
    pub fn start(
        keyboard_config: KeyboardConfig,
        untested_saves: bool,
        logitech_dpi: HashMap<String, u16>,
        logitech_controls: HashMap<String, ControlsWanted>,
        logitech_looks: HashMap<String, Look>,
        logitech_drive: Vec<String>,
        qmk_keyboards: Vec<String>,
        uses: DeviceUses,
        listener: Listener,
    ) -> Self {
        let manager = Self {
            slots: Arc::new(Mutex::new(Slots::default())),
            keyboard_config: Arc::new(Mutex::new(keyboard_config)),
            untested_saves,
            logitech_dpi: Arc::new(Mutex::new(logitech_dpi)),
            logitech_controls: Arc::new(Mutex::new(logitech_controls)),
            refreshed_controls: Arc::default(),
            logitech_lights: Arc::new(Mutex::new(
                logitech_looks
                    .into_iter()
                    .map(|(key, look)| {
                        let wanted = logitech_drive.contains(&key);
                        let memory = LightsMemory { saved: Some(look), ..LightsMemory::default() };
                        memory.wanted.store(wanted, std::sync::atomic::Ordering::SeqCst);
                        (key, memory)
                    })
                    .collect(),
            )),
            qmk_enabled: Arc::new(Mutex::new(qmk_keyboards.into_iter().collect())),
            uses: Arc::new(Mutex::new(uses)),
            logitech_keys: KeysLink::default(),
        };
        let background = manager.clone();
        thread::Builder::new()
            .name("perihub-hotplug".into())
            .spawn(move || background.hotplug_loop(listener))
            .expect("failed to start device detection");
        manager
    }

    fn hotplug_loop(&self, listener: Listener) {
        // At login (autostart) hidraw or its permissions may not be ready yet: try again, slowly,
        // instead of leaving PeriHub without detection until it is restarted.
        let mut api = retry_with_backoff(
            HidApi::new,
            |attempt, error, wait| {
                log::warn!("HID unavailable (attempt {attempt}), trying again in {} s: {error}", wait.as_secs());
                let mut slots = self.slots.lock_recover();
                slots.keyboard_error = Some(format!("{HID_UNAVAILABLE}, trying again: {error}"));
                slots.mouse_error = slots.keyboard_error.clone();
                slots.scanned = true;
                drop(slots);
                listener(&self.status());
            },
            thread::sleep,
        );
        {
            // The message of the failed attempts goes away with the first success.
            let mut guard = self.slots.lock_recover();
            let slots = &mut *guard;
            for error in [&mut slots.keyboard_error, &mut slots.mouse_error] {
                if error.as_deref().is_some_and(|e| e.starts_with(HID_UNAVAILABLE)) {
                    *error = None;
                }
            }
            drop(guard);
            listener(&self.status());
        }
        let mut pass = 0u32;
        loop {
            // A panic in the code for one kind of device must not end the detection of all.
            let mut changed =
                guarded("receivers and Logitech", || self.poll(&mut api, pass.is_multiple_of(RECEIVER_SCAN_EVERY)));
            changed |= guarded("Corsair", || self.poll_corsair(&api));
            changed |= guarded("G300", || self.poll_g300(&api));
            changed |= guarded("other brands", || self.poll_peripherals(&api));
            if pass.is_multiple_of(CONFLICT_CHECK_EVERY) {
                changed |= guarded("conflicts", || self.check_conflicts());
            }
            // The first pass is always announced, also when it finds nothing: that is the answer.
            let first = !std::mem::replace(&mut self.slots.lock_recover().scanned, true);
            if changed || first {
                listener(&self.status());
            }
            pass = pass.wrapping_add(1);
            thread::sleep(POLL_INTERVAL);
        }
    }

    /// One detection pass. Returns `true` if anything changed.
    /// `scan`: ask the receivers for their devices even while a mouse is open.
    fn poll(&self, api: &mut HidApi, scan: bool) -> bool {
        if let Err(error) = api.refresh_devices() {
            log::warn!("HID enumeration failed: {error}");
            return false;
        }
        // Reading descriptors can take a while (Windows opens each node): not under the lock.
        let (mut cache, page_open) = {
            let mut slots = self.slots.lock_recover();
            let open = slots.report_page_seen.is_some_and(|seen| seen.elapsed() < REPORT_PAGE_OPEN);
            (std::mem::take(&mut slots.report_details), open)
        };
        let mut report = report_devices::unknown_devices(report_devices::entries(api, &mut cache, page_open));
        self.slots.lock_recover().report_details = cache;
        let uses = self.uses();
        let keyboard = api.device_list().find(|d| uses.keyboard && is_keyboard_config_interface(d)).cloned();
        let key_interface = |number| {
            api.device_list()
                .find(|d| {
                    d.vendor_id() == STEELSERIES && d.product_id() == APEX_3_TKL && d.interface_number() == number
                })
                .map(|d| d.path().to_owned())
        };
        let key_interfaces = KeyInterfaces { boot: key_interface(0), bitmap: key_interface(2) };
        let mice: Vec<(DeviceInfo, &'static MouseModel)> = api
            .device_list()
            .filter(|_| uses.mouse)
            .filter_map(|d| mouse_hidpp_interface(d).map(|m| (d.clone(), m)))
            .collect();
        let receivers: Vec<ReceiverPaths> = api
            .device_list()
            .filter(|d| receiver_collection(d, 2))
            .map(|long| {
                let short = api.device_list().find(|d| {
                    receiver_collection(d, 1) && d.product_id() == long.product_id() && d.path() != long.path()
                });
                (long.clone(), short.cloned())
            })
            .collect();
        let unsupported_keyboard = api
            .device_list()
            .any(|d| uses.keyboard && d.vendor_id() == STEELSERIES && d.product_id() == APEX_3)
            .then(|| "SteelSeries Apex 3".to_string());
        let mut changed = false;
        {
            let mut slots = self.slots.lock_recover();
            changed |= !uses.keyboard && slots.keyboard_error.take().is_some();
            changed |= !uses.mouse && slots.mouse_error.take().is_some();
            if slots.unsupported_keyboard != unsupported_keyboard {
                if let Some(name) = &unsupported_keyboard {
                    log::info!("{name} connected: not supported yet, so PeriHub does not open it");
                }
                slots.unsupported_keyboard = unsupported_keyboard;
                changed = true;
            }
        }

        let keyboard_present = {
            let mut slots = self.slots.lock_recover();
            if slots.keyboard.as_ref().is_some_and(|(w, _)| !w.is_alive() || keyboard.is_none()) {
                slots.keyboard = None;
                log::info!("keyboard disconnected");
                slots.key_interfaces = KeyInterfaces::default();
                slots.keyboard_macro_keys = None;
                changed = true;
            }
            slots.keyboard.is_some()
        };
        if let (false, Some(info)) = (keyboard_present, &keyboard) {
            let config = self.keyboard_config.lock_recover().clone();
            let result = info
                .open_device(api)
                .map_err(Error::from)
                .and_then(|dev| KeyboardTask::open(Apex3Tkl::new(dev), &config, key_interfaces.clone()));
            let mut slots = self.slots.lock_recover();
            let error = match result {
                Ok(task) => {
                    let info = task.info.clone();
                    log::info!("keyboard connected: {}, firmware {}", info.name, info.firmware);
                    slots.keyboard_macro_keys = Some(task.macro_keys_handle());
                    slots.keyboard = Some((Worker::spawn("perihub-keyboard", task), info));
                    slots.key_interfaces = key_interfaces;
                    None
                }
                Err(error) => Some(open_error_message(error)),
            };
            changed |= slots.keyboard.is_some() || slots.keyboard_error != error;
            if let Some(message) = error.as_ref().filter(|_| slots.keyboard_error != error) {
                log::warn!("keyboard: {message}");
            }
            slots.keyboard_error = error;
        }

        let connected = |path: &Option<CString>| {
            mice.iter().any(|(d, _)| Some(d.path()) == path.as_deref())
                || uses.mouse && receivers.iter().any(|(d, _)| Some(d.path()) == path.as_deref())
        };
        let candidate = {
            let mut slots = self.slots.lock_recover();
            if slots.mouse.as_ref().is_some_and(|(w, _)| !w.is_alive()) || !connected(&slots.mouse_path) {
                if slots.mouse.take().is_some() {
                    log::info!("mouse disconnected");
                    changed = true;
                }
                slots.mouse_path = None;
            }
            if !connected(&slots.mouse_failed) {
                slots.mouse_failed = None;
            }
            changed |= slots.forget_unopened(|path| connected(&Some(path.to_owned())));
            slots.receiver_models.retain(|path, _| receivers.iter().any(|(d, _)| d.path() == path.as_c_str()));
            slots.receiver_answers.retain(|path, _| receivers.iter().any(|(d, _)| d.path() == path.as_c_str()));
            slots.receiver_denied.retain(|path| receivers.iter().any(|(d, _)| d.path() == path.as_c_str()));
            slots.receiver_online.retain(|path, _| receivers.iter().any(|(d, _)| d.path() == path.as_c_str()));
            slots
                .receiver_unsupported
                .retain(|(path, _), _| receivers.iter().any(|(d, _)| d.path() == path.as_c_str()));
            if slots.mouse.is_some() {
                None
            } else {
                // A tested model wins if more than one supported mouse is connected.
                let failed = slots.mouse_failed.clone();
                let waiting = slots.waiting_mouse();
                Some(
                    mice.iter()
                        .filter(|(d, _)| Some(d.path()) != failed.as_deref() && Some(d.path()) != waiting.as_deref())
                        .max_by_key(|(_, m)| m.verified),
                )
            }
        };
        match candidate.filter(|_| uses.mouse) {
            Some(Some((info, model))) => {
                let bluetooth = matches!(info.bus_type(), BusType::Bluetooth);
                let result = info
                    .open_device(api)
                    .map_err(Error::from)
                    // Read-only until the mouse's memory format says more (see `mouse::support`), and always
                    // over Bluetooth.
                    .and_then(|dev| {
                        if bluetooth {
                            HidppDevice::over_bluetooth(dev, true)
                        } else {
                            // A write that Windows leaves pending is cancelled by opening the mouse again
                            // (issue #156).
                            let mut dev = HidppDevice::new(dev, model.device_index, true)?;
                            dev.reopen_with(reopener(info.path()));
                            Ok(dev)
                        }
                    })
                    .map_err(OpenFailure::connecting)
                    .and_then(|dev| MouseTask::open(dev, model, self.untested_saves));
                // The serial number of a mouse on its cable or over Bluetooth is its own.
                let serial = unit_serial(info.vendor_id(), info.product_id(), info.serial_number());
                changed |= self.install_mouse(
                    result,
                    info.path(),
                    model,
                    bluetooth.then(|| BLUETOOTH.to_string()),
                    None,
                    serial,
                );
            }
            // No mouse with a cable: look behind the receivers.
            Some(None) => {
                {
                    // A Bluetooth mouse that did not answer is gone: that is no longer what is the matter.
                    let mut slots = self.slots.lock_recover();
                    if slots.mouse_error.as_deref().is_some_and(is_bluetooth_note) {
                        slots.mouse_error = None;
                        changed = true;
                    }
                }
                changed |= self.watch_receivers(api, &receivers);
            }
            None => {}
        }
        {
            let mut slots = self.slots.lock_recover();
            if slots.mouse.is_some() || receivers.is_empty() || !uses.mouse {
                changed |= slots.mouse_asleep.take().is_some() | slots.receiver_note.take().is_some();
            }
        }
        let mut direct =
            direct_devices(&api.device_list().filter(|d| d.vendor_id() == LOGITECH).cloned().collect::<Vec<_>>());
        // One whose kind is not known before it is read stays, read-only: the status leaves it out once it is known.
        direct.retain(|d| match d.target.kind {
            Some(kind) => uses.logitech(Some(kind.hidpp_kind())),
            None => uses.mouse || uses.keyboard,
        });
        changed |= self.poll_direct(api, &direct);
        changed |= self.poll_logitech(api, &receivers, scan);
        let mut reports = self.receiver_reports(api, &receivers);
        reports.extend(self.direct_reports(&direct));
        filter_direct_from_report_devices(&mut report, &reports);
        {
            let mut slots = self.slots.lock_recover();
            slots.report_devices = report;
            if slots.receivers != reports {
                for report in reports.iter().filter(|r| !r.reachable && !slots.receivers.contains(r)) {
                    log::info!(
                        "{} {:04x}: no HID++ collection to reach it through ({})",
                        report.name,
                        report.product_id,
                        report.collections.join("; ")
                    );
                }
                slots.receivers = reports;
                changed = true;
            }
        }
        // The mouse's thread notices when another program takes the mouse or gives it back.
        let mut slots = self.slots.lock_recover();
        let host_mode =
            slots.mouse.is_some() && slots.mouse_host_mode.as_ref().is_some_and(|f| f.load(Ordering::SeqCst));
        if host_mode != slots.reported_host_mode {
            slots.reported_host_mode = host_mode;
            changed = true;
        }
        if let Some(flag) = slots.mouse_enabled_profiles.clone()
            && let Some((_, mouse)) = &mut slots.mouse
        {
            let enabled = flag.lock().unwrap().clone();
            if mouse.enabled_profiles != enabled {
                mouse.enabled_profiles = enabled;
                changed = true;
            }
        }
        changed
    }

    /// Keeps the mouse that `result` opened, or its error. `via` describes the receiver for the log, `link` says
    /// which receiver and slot, `serial` is the mouse's hashed serial number (see [`unit_serial`]). Returns `true`
    /// if the status changed.
    fn install_mouse(
        &self,
        result: std::result::Result<MouseTask, OpenFailure>,
        path: &CStr,
        model: &'static MouseModel,
        via: Option<String>,
        link: Option<ReceiverLink>,
        serial: Option<String>,
    ) -> bool {
        let mut slots = self.slots.lock_recover();
        // What an earlier try said of the mouse on this path no longer counts.
        slots.mouse_unopened.remove(path);
        if let Some(link) = &link {
            slots.receiver_unopened.remove(&(path.to_owned(), link.slot));
        }
        let error = match result {
            Ok(mut task) => {
                task.info.link = link;
                let mouse = task.info.clone();
                slots.mouse_host_mode = Some(task.host_mode_flag());
                slots.reported_host_mode = mouse.host_mode;
                slots.mouse_enabled_profiles = Some(task.enabled_profiles_flag());
                log::info!(
                    "mouse connected: {} ({}{}), firmware {}",
                    mouse.model,
                    match (mouse.verified, mouse.experimental, mouse.writable) {
                        (true, _, true) => "tested memory format",
                        (true, _, false) => "tested memory format, no saves",
                        (false, true, _) => "experimental saves, untested memory format",
                        (false, false, _) => "read-only",
                    },
                    via.as_deref().map(|via| format!(", through {via}")).unwrap_or_default(),
                    mouse.firmware.iter().map(crate::hidpp::FirmwareEntity::label).collect::<Vec<_>>().join(", ")
                );
                if mouse.receiver {
                    slots.receiver_models.insert(path.to_owned(), model.name);
                }
                slots.receiver_note = None;
                slots.mouse_waiting = None;
                let worker = Worker::spawn("perihub-mouse", task);
                let id = worker.id();
                slots.mouse = Some((worker, mouse));
                slots.keep_serial(id, serial);
                slots.mouse_path = Some(path.to_owned());
                None
            }
            // A Bluetooth mouse whose node is there and does not answer is told about, and asked again at the next pass.
            Err(OpenFailure { error: Error::Unreachable, .. }) if via.as_deref() == Some(BLUETOOTH) => {
                Some(format!("{}: {BLUETOOTH_SILENT}", model.name))
            }
            // Not asleep: another program has it. Asked again at the next pass, as when it does not answer.
            Err(OpenFailure { error: Error::InUse, .. }) if via.as_deref() == Some(BLUETOOTH) => {
                Some(format!("{}: {BLUETOOTH_IN_USE}", model.name))
            }
            // It fell asleep while it was being opened: tried again at the next pass.
            Err(OpenFailure { error: Error::Unreachable, .. }) => None,
            Err(failure) => {
                // A permission message says what to do, and the step would not help with it.
                let step = failure.step.filter(|_| !is_permission_error(&failure.error));
                let with_step = failure.to_string();
                let OpenFailure { error, request, transcript, .. } = failure;
                // A mouse that did not answer in time is busy (issue #156): it is asked again a little later, not
                // given up on until it is plugged in again.
                if is_transient_open_error(&error) {
                    slots.mouse_waiting = Some((path.to_owned(), Instant::now()));
                } else if !model.verified && !is_permission_error(&error) {
                    slots.mouse_failed = Some(path.to_owned());
                }
                let raw = error.to_string();
                let text = if step.is_some() { with_step } else { open_error_message(error) };
                let message = format!("{}: {text}", model.name);
                if let Some(link) = &link {
                    slots.receiver_unopened.insert((path.to_owned(), link.slot), message.clone());
                }
                if let Some(step) = step {
                    let mouse = UnopenedMouse {
                        product_id: model.product_id,
                        model: model.name.into(),
                        bluetooth: if via.as_deref() == Some(BLUETOOTH) { model.bluetooth_id } else { None },
                        link,
                        error: raw,
                        step: step.into(),
                        request,
                        transcript,
                        message: message.clone(),
                    };
                    slots.mouse_unopened.insert(path.to_owned(), mouse);
                }
                Some(message)
            }
        };
        let changed = slots.mouse.is_some() || slots.mouse_error != error;
        if let Some(message) = error.as_ref().filter(|_| slots.mouse_error != error) {
            log::warn!("mouse: {message}");
        }
        slots.mouse_error = error;
        changed
    }

    /// The connected receivers, with the devices PeriHub found behind them and does not support.
    fn receiver_reports(&self, api: &HidApi, receivers: &[ReceiverPaths]) -> Vec<ReceiverReport> {
        let slots = self.slots.lock_recover();
        receiver_collections(api)
            .into_iter()
            .map(|(product_id, collections)| {
                let paths: Vec<&CStr> =
                    receivers.iter().filter(|(d, _)| d.product_id() == product_id).map(|(d, _)| d.path()).collect();
                let mut unsupported: Vec<UnsupportedDevice> = slots
                    .receiver_unsupported
                    .iter()
                    .filter(|((path, _), _)| paths.contains(&path.as_c_str()))
                    .map(|(_, device)| device.clone())
                    .collect();
                unsupported.sort_by_key(|d| d.slot);
                let answers = slots
                    .receiver_answers
                    .iter()
                    .filter(|(path, _)| paths.contains(&path.as_c_str()))
                    .flat_map(|(_, answers)| answers.iter().cloned())
                    .collect();
                let mut open_slots: Vec<u8> = slots
                    .logitech
                    .keys()
                    .filter(|(path, _)| paths.contains(&path.as_c_str()))
                    .map(|&(_, slot)| slot)
                    .collect();
                open_slots.sort();
                ReceiverReport {
                    open_slots,
                    unopened: slots.unopened_behind(&paths),
                    product_id,
                    name: receiver::name(product_id),
                    collections,
                    bolt: product_id == receiver::BOLT,
                    unifying: receiver::is_unifying(product_id),
                    reachable: !paths.is_empty(),
                    denied: paths.iter().any(|path| slots.receiver_denied.contains(*path)),
                    slots: answers,
                    unsupported,
                    direct: false,
                    descriptors: Vec::new(),
                }
            })
            .collect()
    }

    /// Looks for a mouse behind the receivers and opens the first one that answers,
    /// read-only until its model has been tested. Returns `true` if the status changed.
    fn watch_receivers(&self, api: &HidApi, receivers: &[ReceiverPaths]) -> bool {
        let (failed, waiting) = {
            let slots = self.slots.lock_recover();
            (slots.mouse_failed.clone(), slots.waiting_mouse())
        };
        let mut asleep = None;
        let mut note = None;
        for paths in receivers
            .iter()
            .filter(|(long, _)| Some(long.path()) != failed.as_deref() && Some(long.path()) != waiting.as_deref())
        {
            let path = paths.0.path().to_owned();
            let found = probe(api, paths, &self.open_slots(&path));
            let answers = match &found {
                Ok(found) => found.answers.clone(),
                Err(error) => vec![format!("could not ask: {error}")],
            };
            {
                let mut slots = self.slots.lock_recover();
                let online = found.as_ref().map(|f| f.online.clone()).unwrap_or_default();
                let sleeping = found.as_ref().is_ok_and(|f| !f.asleep.is_empty());
                // Once per change: what the slots of a receiver with nothing to open answered.
                let previous = slots.receiver_answers.insert(path.clone(), answers.clone());
                if online.is_empty() && !sleeping && previous.as_ref() != Some(&answers) {
                    let id = paths.0.product_id();
                    log::info!("{} {id:04x}: nothing paired answers ({})", receiver::name(id), answers.join("; "));
                }
                slots.receiver_unopened.retain(|(p, slot), _| *p != path || online.contains(slot));
                slots.receiver_online.insert(path.clone(), online);
                if matches!(&found, Err(error) if is_permission_error(error)) {
                    slots.receiver_denied.insert(path.clone());
                } else {
                    slots.receiver_denied.remove(&path);
                }
            }
            let found = match found {
                Ok(found) => found,
                // On Linux the udev rule leaves a Unifying receiver (the page says why) and the c534 Nano
                // receiver closed on purpose, instead of asking for the rule.
                Err(error) if receiver::closed_on_linux(paths.0.product_id()) && is_permission_error(&error) => {
                    continue;
                }
                Err(error) => {
                    note = Some(format!("{}: {}", receiver::name(paths.0.product_id()), open_error_message(error)));
                    continue;
                }
            };
            let receiver = format!("{} {:04x}", receiver::name(paths.0.product_id()), paths.0.product_id());
            // A device with a page of its own (a keyboard, say) asleep is not a mouse asleep (issue #30).
            let mouse_asleep = {
                let slots = self.slots.lock_recover();
                found.asleep.iter().any(|&slot| !slots.receiver_unsupported.contains_key(&(path.clone(), slot)))
            };
            if mouse_asleep {
                let seen = self.slots.lock_recover().receiver_models.get(&path).copied();
                if asleep.is_none() {
                    asleep = Some((seen.unwrap_or(WIRELESS_MOUSE).to_string(), receiver.clone()));
                }
            }
            for slot in found.online {
                let known = self.slots.lock_recover().receiver_unsupported.get(&(path.clone(), slot)).cloned();
                let identity = match known {
                    Some(device) => Ok(Err(device)),
                    None => identify(api, paths, slot),
                };
                let model = match identity {
                    Ok(Ok(model)) => model,
                    // It gets a page of its own (see `poll_logitech`): no note on the mouse entry, which
                    // would list a mouse that is not there (issue #30).
                    Ok(Err(device)) => {
                        self.slots.lock_recover().receiver_unsupported.insert((path.clone(), slot), device);
                        continue;
                    }
                    Err(Error::Unreachable) => continue,
                    Err(error) => {
                        let text = open_error_message(error);
                        note = Some(format!("{receiver}: {text}"));
                        self.slots.lock_recover().receiver_unopened.insert((path.clone(), slot), text);
                        continue;
                    }
                };
                let wireless_id = model.wireless_id.unwrap_or_default();
                let link = ReceiverLink { receiver_id: paths.0.product_id(), slot, wireless_id };
                // Over the radio `mouse::support` grants experimental saves on a tested memory, RAM changes otherwise.
                let result = open_behind(api, paths, slot, true)
                    .map_err(OpenFailure::connecting)
                    .and_then(|dev| MouseTask::open(dev, model, self.untested_saves));
                let via = format!("{receiver}, slot {slot}, wireless id {wireless_id:04x}");
                // The serial number here is the receiver's, not the mouse's: none.
                return self.install_mouse(result, &path, model, Some(via), Some(link), None);
            }
        }
        let mut slots = self.slots.lock_recover();
        let mut changed = false;
        let asleep_name = asleep.as_ref().map(|(name, _)| name.clone());
        if slots.mouse_asleep != asleep_name {
            if let Some((name, receiver)) = &asleep {
                log::info!("{name} behind {receiver}: turned off or asleep");
            }
            slots.mouse_asleep = asleep_name;
            changed = true;
        }
        if slots.receiver_note != note {
            if let Some(message) = &note {
                log::warn!("mouse: {message}");
            }
            slots.receiver_note = note;
            changed = true;
        }
        changed
    }

    /// The slots of the receiver at `path` whose device PeriHub has open: the mouse, and the devices it knows by
    /// their features. Their threads ask them; the detection leaves them alone (see [`ask_slots`]).
    fn open_slots(&self, path: &CStr) -> Vec<u8> {
        let slots = self.slots.lock_recover();
        let mouse = slots
            .mouse
            .as_ref()
            .filter(|(worker, _)| worker.is_alive() && slots.mouse_path.as_deref() == Some(path))
            .and_then(|(_, info)| info.link.as_ref().map(|link| link.slot));
        let others = slots
            .logitech
            .iter()
            .filter(|((p, _), (worker, _))| p.as_c_str() == path && worker.is_alive())
            .map(|((_, slot), _)| *slot);
        mouse.into_iter().chain(others).collect()
    }

    /// Opens a thread for every device behind a receiver that PeriHub knows by its features and that
    /// answers, and drops the threads of the devices that stopped answering (they are opened again,
    /// with their DPI set again, when they are back). `watch_receivers` asks the receivers only while
    /// no mouse is open: then they are asked here, when `scan` is set. Returns `true` if a device was
    /// found.
    fn poll_logitech(&self, api: &HidApi, receivers: &[ReceiverPaths], scan: bool) -> bool {
        let present = |path: &CStr| receivers.iter().any(|(d, _)| d.path() == path);
        let uses = self.uses();
        let mut changed = false;
        let mouse_link = {
            let mut slots = self.slots.lock_recover();
            let direct: Vec<(CString, u8)> = slots.direct.values().filter_map(|s| s.reached.clone()).collect();
            let slots = &mut *slots;
            let unsupported = &slots.receiver_unsupported;
            slots.logitech.retain(|key, (worker, _)| {
                let used = unsupported.get(key).is_none_or(|device| uses.logitech(device.kind));
                worker.is_alive() && used && (present(&key.0) || direct.contains(key))
            });
            // With mice off, nothing else asks the receivers for the keyboards behind them.
            let no_mouse = (!uses.mouse && uses.keyboard).then_some((None, None));
            slots
                .mouse
                .as_ref()
                .map(|(_, info)| (slots.mouse_path.clone(), info.link.as_ref().map(|l| l.slot)))
                .or(no_mouse)
        };
        if scan && let Some((mouse_path, mouse_slot)) = mouse_link {
            for paths in receivers {
                let path = paths.0.path().to_owned();
                let Ok(found) = probe(api, paths, &self.open_slots(&path)) else { continue };
                self.slots.lock_recover().receiver_online.insert(path.clone(), found.online.clone());
                for slot in found.online {
                    let known = self.slots.lock_recover().receiver_unsupported.contains_key(&(path.clone(), slot));
                    let the_mouse = mouse_path.as_deref() == Some(path.as_c_str()) && mouse_slot == Some(slot);
                    if known || the_mouse {
                        continue;
                    }
                    if let Ok(Err(device)) = identify(api, paths, slot) {
                        self.slots.lock_recover().receiver_unsupported.insert((path.clone(), slot), device);
                        changed = true;
                    }
                }
            }
        }
        let to_open: Vec<(ReceiverPaths, u8, UnsupportedDevice)> = {
            let slots = self.slots.lock_recover();
            slots
                .receiver_unsupported
                .iter()
                .filter(|((path, slot), device)| {
                    uses.logitech(device.kind)
                        && !slots.logitech.contains_key(&(path.clone(), *slot))
                        && slots.receiver_online.get(path).is_some_and(|online| online.contains(slot))
                })
                .filter_map(|((path, slot), device)| {
                    let paths = receivers.iter().find(|(d, _)| d.path() == path.as_c_str())?;
                    Some((paths.clone(), *slot, device.clone()))
                })
                .collect()
        };
        for (paths, slot, device) in to_open {
            let saved = self.logitech_dpi.lock_recover().get(&device.settings_key()).copied();
            let controls =
                self.logitech_controls.lock_recover().get(&device.settings_key()).cloned().unwrap_or_default();
            let lights = self.logitech_lights.lock_recover().entry(device.settings_key()).or_default().clone();
            let receiver_id = paths.0.product_id();
            let before = controls.clone();
            let open = |dev| {
                LogitechTask::open_with_controls(dev, device, saved, controls, lights, self.logitech_keys.clone())
            };
            match open_behind(api, &paths, slot, true).and_then(open) {
                Ok(task) => {
                    log::info!(
                        "{} connected through the {}, slot {slot} (read by its features)",
                        task.device.label(),
                        receiver::name(receiver_id)
                    );
                    changed |= self.refresh_controls(task.device.settings_key(), before, task.kept_controls());
                    let worker = Worker::spawn("perihub-logitech", task);
                    self.slots.lock_recover().logitech.insert((paths.0.path().to_owned(), slot), (worker, receiver_id));
                }
                // Asleep again: opened when it answers.
                Err(Error::Unreachable) => {}
                // Another device was paired in that slot: read it again before anything is set on it.
                Err(Error::OtherDevice) => {
                    log::info!("{}, slot {slot}: a different device answers now", receiver::name(receiver_id));
                    self.slots.lock_recover().receiver_unsupported.remove(&(paths.0.path().to_owned(), slot));
                    changed = true;
                }
                Err(error) => log::debug!("{}, slot {slot}: {error}", receiver::name(receiver_id)),
            }
        }
        changed
    }

    /// Reads the Logitech devices on their own USB or Bluetooth connection that have not answered
    /// yet, and opens a thread for each one that answers (see [`direct`]). Dynamically discovered
    /// devices are always strictly read-only. Returns `true` if anything changed.
    fn poll_direct(&self, api: &HidApi, direct: &[DirectPaths]) -> bool {
        let mut changed = false;
        {
            let mut slots = self.slots.lock_recover();
            slots.direct.retain(|key, state| {
                let there = direct.iter().any(|d| d.key == *key);
                if !there {
                    if !state.dynamic || state.device.is_some() {
                        // Not its path: on Windows the path of a Bluetooth LE device ends with the device's address.
                        log::info!("Logitech device on its own USB connection gone");
                        changed = true;
                    } else {
                        log::debug!("Logitech direct candidate gone");
                    }
                }
                there
            });
        }
        // Issue #40: a keyboard that showed up only after it was plugged in again. What the system lists
        // of it, once, tells whether it was there to be found.
        for paths in direct
            .iter()
            .filter(|p| !p.collections.is_empty() && !self.slots.lock_recover().direct.contains_key(&p.key))
        {
            let name = paths.target.log_name();
            if paths.target.dynamic {
                log::debug!(
                    "Logitech {name} ({:04x}) on its {} (candidate): {}",
                    paths.target.product_id,
                    paths.target.connection,
                    paths.listed.join("; ")
                );
            } else {
                log::info!(
                    "Logitech {name} ({:04x}) on its {}: {}{}",
                    paths.target.product_id,
                    paths.target.connection,
                    paths.listed.join("; "),
                    paths.closed.as_deref().map(|why| format!(" ({why})")).unwrap_or_default()
                );
            }
        }
        for paths in direct.iter().filter(|p| !p.collections.is_empty()) {
            let (known, reached) = {
                let mut guard = self.slots.lock_recover();
                let slots = &mut *guard;
                let state = slots.direct.entry(paths.key.clone()).or_insert_with(|| {
                    if !paths.target.dynamic {
                        changed = true;
                    }
                    DirectState {
                        device: None,
                        reached: None,
                        answers: Vec::new(),
                        last_try: None,
                        denied: false,
                        dynamic: paths.target.dynamic,
                        attempts: 0,
                        give_up: false,
                    }
                });
                let open =
                    state.reached.as_ref().and_then(|r| slots.logitech.get(r)).is_some_and(|(w, _)| w.is_alive());
                let wait = if state.device.is_some() { DIRECT_REOPEN } else { DIRECT_RETRY };
                if state.give_up || open || state.last_try.is_some_and(|t| t.elapsed() < wait) {
                    continue;
                }
                state.last_try = Some(Instant::now());
                (state.device.clone(), state.reached.clone())
            };
            let name = paths.target.log_name();
            let mut answers = Vec::new();
            let mut denied = false;
            let mut saw_non_hidpp2 = false;
            let mut found: Option<(CString, HidppDevice, u8)> = None;
            match (&known, &reached) {
                // Read before: opened again where it answered.
                (Some(_), Some((path, index))) => {
                    let info = paths.collections.iter().find(|(c, _, _)| c.path() == path.as_c_str());
                    let opened = info
                        .ok_or(Error::NotConnected)
                        .and_then(|(info, _, _)| open_channel(api, info))
                        .and_then(|dev| {
                            if paths.target.bluetooth {
                                HidppDevice::over_bluetooth(dev, true)
                            } else {
                                HidppDevice::new(dev, *index, true)
                            }
                        });
                    match opened {
                        Ok(dev) => found = Some((path.clone(), dev, *index)),
                        Err(error) => log::debug!("Logitech {name}: {error}"),
                    }
                }
                _ => {
                    for (info, page, usage) in &paths.collections {
                        let label = format!("usage page {page:04x}, usage {usage:04x}");
                        if let Err(error) = open_channel(api, info) {
                            denied |= is_permission_error(&error);
                            answers.push(format!("{label}: could not open it: {}", open_error_message(error)));
                            continue;
                        }
                        let mut open = || open_channel(api, info).map(|d| Box::new(d) as Box<dyn Transport>);
                        match direct::connect_probe(&mut open, &label, paths.target.bluetooth, &mut answers) {
                            Ok((dev, index)) => {
                                found = Some((info.path().to_owned(), dev, index));
                                break;
                            }
                            Err(direct::ProbeFailure::NotHidpp2) => saw_non_hidpp2 = true,
                            Err(direct::ProbeFailure::NoAnswer) => {}
                        }
                    }
                }
            }
            let mut device = known;
            let mut opened = None;
            let mut give_up = false;
            if let Some((path, mut dev, index)) = found {
                if device.is_none() {
                    match UnsupportedDevice::read(&mut dev, index) {
                        Ok(mut read) => {
                            // Receivers (kind 7) and headsets (kind 8) are out of scope for dynamic direct devices.
                            if paths.target.dynamic && matches!(read.kind, Some(7 | 8)) {
                                log::debug!(
                                    "Logitech {name} ({:04x}) on its {}: HID++ kind {:?} is out of scope",
                                    paths.target.product_id,
                                    paths.target.connection,
                                    read.kind
                                );
                                give_up = true;
                            } else {
                                // Dynamically discovered devices are always strictly read-only; only a static model
                                // marked `drive` gets what a keyboard behind a receiver gets.
                                read.read_only = paths.target.dynamic || !paths.target.drive;
                                log::info!(
                                    "Logitech {name} ({:04x}) on its {}: {}, read by its features{}{}",
                                    paths.target.product_id,
                                    paths.target.connection,
                                    read.label(),
                                    if read.read_only { ", read-only" } else { ", experimental" },
                                    if paths.target.dynamic { " (discovered dynamically)" } else { "" }
                                );
                                device = Some(read);
                            }
                        }
                        Err(error) => answers.push(format!("reading it: {error}")),
                    }
                }
                if let Some(read) = &device {
                    // What it keeps about its lights and G keys, as for a keyboard behind a receiver.
                    let (lights, keys) = if !paths.target.dynamic && paths.target.drive {
                        let lights =
                            self.logitech_lights.lock_recover().entry(read.settings_key()).or_default().clone();
                        (lights, self.logitech_keys.clone())
                    } else {
                        (LightsMemory::default(), KeysLink::default())
                    };
                    match LogitechTask::open(dev, read.clone(), None, lights, keys) {
                        Ok(task) => opened = Some((path.clone(), index, task)),
                        // Another device of the same model: read again before anything else.
                        Err(Error::OtherDevice) => device = None,
                        Err(error) => answers.push(format!("opening it: {error}")),
                    }
                }
                if !give_up {
                    let mut slots = self.slots.lock_recover();
                    if let Some(state) = slots.direct.get_mut(&paths.key) {
                        state.reached = Some((path, index));
                    }
                }
            }
            let mut slots = self.slots.lock_recover();
            if let Some((path, index, task)) = opened {
                let worker = Worker::spawn("perihub-logitech", task);
                slots.logitech.insert((path, index), (worker, paths.target.product_id));
                changed = true;
            }
            let Some(state) = slots.direct.get_mut(&paths.key) else { continue };
            if give_up {
                state.give_up = true;
                continue;
            }
            let visible = !paths.target.dynamic || device.is_some();
            if paths.target.dynamic && device.is_none() {
                if saw_non_hidpp2 && !denied {
                    state.give_up = true;
                } else if !paths.target.bluetooth && !denied {
                    state.attempts = state.attempts.saturating_add(1);
                    if state.attempts >= DYNAMIC_USB_MAX_TRIES {
                        state.give_up = true;
                    }
                }
            }
            if state.device != device {
                state.device = device;
                changed = true;
            }
            // A device opened again where it answered keeps what it answered the first time.
            if !answers.is_empty() && state.answers != answers {
                if state.answers.is_empty() || state.device.is_none() {
                    if visible {
                        log::info!("Logitech {name}: {}", answers.join("; "));
                    } else {
                        log::debug!("Logitech {name}: {}", answers.join("; "));
                    }
                }
                state.answers = answers;
                if visible {
                    changed = true;
                }
            }
            if state.denied != denied {
                state.denied = denied;
                if visible {
                    changed = true;
                }
            }
        }
        changed
    }

    /// The Logitech devices on their own USB or Bluetooth connection, in the shape of a receiver's
    /// report: the page and the test report show them as a device behind one. Dynamically discovered
    /// devices appear here once they answer HID++ 2.0, or on Linux when their HID++ node is
    /// transparently kept closed because it carries keyboard typing.
    fn direct_reports(&self, direct: &[DirectPaths]) -> Vec<ReceiverReport> {
        let slots = self.slots.lock_recover();
        direct
            .iter()
            .filter_map(|paths| {
                let state = slots.direct.get(&paths.key);
                if paths.target.dynamic && !paths.blocked_typing && !state.is_some_and(|s| s.device.is_some()) {
                    return None;
                }
                let open = |r: &(CString, u8)| slots.logitech.get(r).is_some_and(|(w, _)| w.is_alive());
                let open_slots = state.and_then(|s| s.reached.clone()).filter(open).map(|(_, i)| vec![i]);
                let mut answers: Vec<String> = paths.closed.iter().cloned().collect();
                answers.extend(state.iter().flat_map(|s| s.answers.iter().cloned()));
                let device = state.and_then(|s| s.device.clone()).unwrap_or_else(|| {
                    let why = paths.closed.clone().unwrap_or_else(|| "no HID++ answer yet".into());
                    paths.target.not_read(why)
                });
                Some(ReceiverReport {
                    product_id: paths.target.product_id,
                    name: paths.target.connection,
                    collections: paths.listed.clone(),
                    bolt: false,
                    unifying: false,
                    reachable: !paths.collections.is_empty(),
                    denied: state.is_some_and(|s| s.denied),
                    slots: answers,
                    open_slots: open_slots.unwrap_or_default(),
                    unsupported: vec![device],
                    unopened: Vec::new(),
                    direct: true,
                    descriptors: paths.descriptors.clone(),
                })
            })
            .collect()
    }

    /// The device PeriHub knows by its features in `slot` of a connected receiver.
    pub fn logitech(&self, receiver_id: u16, slot: u8) -> Result<Worker<LogitechTask>> {
        let slots = self.slots.lock_recover();
        slots
            .logitech
            .iter()
            .find(|((_, s), (_, id))| *s == slot && *id == receiver_id)
            .map(|(_, (worker, _))| worker.clone())
            .ok_or(Error::NotConnected)
    }

    /// Keeps the DPI to set on a device every time it connects (`None`: none any more), by
    /// [`UnsupportedDevice::settings_key`].
    pub fn set_logitech_dpi(&self, key: String, dpi: Option<u16>) {
        let mut saved = self.logitech_dpi.lock_recover();
        match dpi {
            Some(dpi) => saved.insert(key, dpi),
            None => saved.remove(&key),
        };
    }

    /// Keeps what to set on a device's wheels and buttons every time it connects (nothing: none any more), by
    /// [`UnsupportedDevice::settings_key`].
    pub fn set_logitech_controls(&self, key: String, wanted: ControlsWanted) {
        let mut saved = self.logitech_controls.lock_recover();
        if wanted.is_empty() {
            saved.remove(&key);
        } else {
            saved.insert(key, wanted);
        }
    }

    /// Keeps what a device that has just connected changed in what is kept for it. `true` if it changed anything.
    fn refresh_controls(&self, key: String, before: ControlsWanted, now: &ControlsWanted) -> bool {
        if before == *now {
            return false;
        }
        let refreshed = RefreshedControls { key, before, now: now.clone() };
        let stored = refreshed.store(&mut self.logitech_controls.lock_recover());
        if stored {
            self.refreshed_controls.lock_recover().push(refreshed);
        }
        stored
    }

    /// What changed in the kept wheel and button settings as devices connected since the last call, to save it.
    pub fn take_refreshed_controls(&self) -> Vec<RefreshedControls> {
        std::mem::take(&mut *self.refreshed_controls.lock_recover())
    }

    /// The user drove a keyboard's lights with `look` (`Some`): PeriHub takes them with it every
    /// time the keyboard connects, at every start too. `None`: the user gave them back; PeriHub no
    /// longer takes them (the look stays, for the editor).
    pub fn set_logitech_look(&self, key: String, look: Option<Look>) {
        let mut lights = self.logitech_lights.lock_recover();
        let memory = lights.entry(key).or_default();
        memory.wanted.store(look.is_some(), std::sync::atomic::Ordering::SeqCst);
        if look.is_some() {
            memory.saved = look;
        }
    }

    /// What the G keys of the keyboards run, by settings key (saved in PeriHub's settings). The keyboards'
    /// threads act on it at their next check.
    pub fn set_logitech_gkeys(&self, settings: HashMap<String, crate::hidpp::gkeys::GKeySettings>) {
        *self.logitech_keys.settings.lock_recover() = settings;
    }

    /// What runs the software macro a G key starts, by its trigger key.
    pub fn set_gkey_handler(&self, handler: GKeyHandler) {
        *self.logitech_keys.handler.lock_recover() = Some(handler);
    }

    /// The user wants PeriHub to drive the lights of a keyboard.
    pub fn drives_logitech_lights(&self) -> bool {
        self.logitech_lights.lock_recover().values().any(|m| m.wanted.load(std::sync::atomic::Ordering::SeqCst))
    }

    /// Gives the lights of every keyboard PeriHub drives back to the keyboard. `forget` (the tray's
    /// "Turn off experimental lighting"): PeriHub no longer takes them, as with "Give the lights
    /// back". Otherwise (quitting PeriHub, installing an update) they are taken again at the next
    /// start.
    pub fn release_logitech(&self, forget: bool) {
        let workers: Vec<_> = self.slots.lock_recover().logitech.values().map(|(w, _)| w.clone()).collect();
        if forget {
            for memory in self.logitech_lights.lock_recover().values() {
                memory.wanted.store(false, std::sync::atomic::Ordering::SeqCst);
            }
        }
        for worker in workers {
            // A request that did not respond in time ends first: giving the lights back is not refused because of it.
            worker.settle(RELEASE_SETTLE);
            let _ = if forget {
                worker.call(|d| d.give_back_lights().map(|_| ()))
            } else {
                worker.call(|d| d.give_back_for_now())
            };
        }
    }

    /// Gives the lights of every keyboard PeriHub drives back before read-only mode goes on. PeriHub
    /// takes them again once it is off.
    pub fn release_logitech_for_read_only(&self) {
        let workers: Vec<_> = self.slots.lock_recover().logitech.values().map(|(w, _)| w.clone()).collect();
        for worker in workers {
            worker.settle(RELEASE_SETTLE);
            let _ = worker.call(|d| d.give_back_for_read_only());
        }
    }

    /// Which kinds of device to use. One turned off leaves the status at once and is closed at the next pass, as if it
    /// was unplugged: its thread gives back what PeriHub drives on it.
    pub fn set_uses(&self, uses: DeviceUses) {
        *self.uses.lock_recover() = uses;
    }

    fn uses(&self) -> DeviceUses {
        *self.uses.lock_recover()
    }

    /// Turns a keyboard with a raw HID collection on or off as a VIA keyboard, by "vvvv:pppp". It is
    /// opened or closed at the next pass.
    pub fn set_qmk_enabled(&self, key: &str, on: bool) {
        let mut enabled = self.qmk_enabled.lock_recover();
        if on {
            enabled.insert(key.to_string());
        } else {
            enabled.remove(key);
        }
    }

    /// Looks for running programs that take control of the devices. Returns `true` if the list changed.
    fn check_conflicts(&self) -> bool {
        let (running, logitech_programs) = conflicts::running_and_logitech_programs();
        let mut slots = self.slots.lock_recover();
        if slots.conflicts == running && slots.logitech_programs == logitech_programs {
            return false;
        }
        log::info!("programs that conflict with PeriHub: {:?}", running.iter().map(|c| c.name()).collect::<Vec<_>>());
        if slots.logitech_programs != logitech_programs {
            log::info!("programs that set Logitech settings: {logitech_programs:?}");
        }
        slots.conflicts = running;
        slots.logitech_programs = logitech_programs;
        true
    }

    /// The connected USB and Bluetooth devices PeriHub does not know, as of the last pass.
    pub fn report_devices(&self) -> Vec<ReportDevice> {
        let mut slots = self.slots.lock_recover();
        slots.report_page_seen = Some(std::time::Instant::now());
        slots.report_devices.clone()
    }

    pub fn status(&self) -> DeviceStatus {
        let slots = self.slots.lock_recover();
        DeviceStatus {
            keyboard: slots.keyboard.as_ref().map(|(_, info)| info.clone()),
            mouse: slots
                .mouse
                .as_ref()
                .map(|(_, info)| MouseInfo { host_mode: slots.reported_host_mode, ..info.clone() }),
            keyboard_error: slots.keyboard_error.clone(),
            mouse_error: slots.mouse_error.clone().or_else(|| slots.receiver_note.clone()),
            mouse_unopened: {
                let mut mice: Vec<UnopenedMouse> = slots.mouse_unopened.values().cloned().collect();
                mice.sort_by_key(|m| (m.product_id, m.link.as_ref().map(|l| (l.receiver_id, l.slot))));
                mice
            },
            mouse_asleep: slots.mouse_asleep.clone(),
            unsupported_keyboard: slots.unsupported_keyboard.clone(),
            conflicts: slots.conflicts.iter().map(|c| c.name().to_string()).collect(),
            corsair: slots.corsair.iter().map(|(_, _, info)| info.clone()).collect(),
            g300: slots.g300.as_ref().map(|(_, _, info)| info.clone()),
            g300_error: slots.g300_error.clone(),
            corsair_error: slots.corsair_error.clone(),
            peripherals: slots.peripherals.iter().map(|(_, _, info)| info.clone()).collect(),
            peripheral_error: slots.peripheral_error.clone(),
            qmk: slots.qmk.clone(),
            receivers: slots.receivers.clone(),
            logitech_programs: slots.logitech_programs.iter().map(|name| name.to_string()).collect(),
            sandboxed: conflicts::sandboxed(),
            scanned: slots.scanned,
            uses: self.uses(),
        }
        .of_used()
    }

    pub fn g300(&self) -> Result<Worker<G300Task>> {
        self.slots.lock_recover().g300.as_ref().map(|(_, w, _)| w.clone()).ok_or(Error::NotConnected)
    }

    /// Opens or forgets the Logitech G300. Returns `true` if the status changed.
    fn poll_g300(&self, api: &HidApi) -> bool {
        let uses = self.uses();
        let candidates: Vec<&DeviceInfo> = api
            .device_list()
            .filter(|d| {
                uses.mouse
                    && d.vendor_id() == LOGITECH
                    && d.product_id() == g300::PRODUCT_ID
                    && d.interface_number() == g300::INTERFACE
            })
            .collect();
        // On Windows the interface has a keyboard collection too: the reports are in the vendor one.
        let found = candidates.iter().find(|d| d.usage_page() == g300::USAGE_PAGE).or(candidates.first()).copied();
        let path = found.map(|d| d.path().to_owned());
        let mut slots = self.slots.lock_recover();
        let mut changed = false;
        if slots.g300.as_ref().is_some_and(|(p, w, _)| !w.is_alive() || Some(p) != path.as_ref()) {
            slots.g300 = None;
            log::info!("Logitech G300 disconnected");
            changed = true;
        }
        if slots.g300_failed.is_some() && slots.g300_failed != path {
            slots.g300_failed = None;
        }
        let Some(device) = found else {
            return changed | slots.g300_error.take().is_some();
        };
        if slots.g300.is_some() || slots.g300_failed.as_deref() == Some(device.path()) {
            return changed;
        }
        drop(slots);
        let unit = unit_serial(device.vendor_id(), device.product_id(), device.serial_number());
        let result = device.open_device(api).map_err(Error::from).and_then(|dev| G300Task::open(dev, unit.clone()));
        let mut slots = self.slots.lock_recover();
        match result {
            Ok(task) => {
                let info = task.info.clone();
                let worker = Worker::spawn("perihub-g300", task);
                let id = worker.id();
                slots.g300 = Some((device.path().to_owned(), worker, info));
                slots.keep_serial(id, unit);
                slots.g300_error = None;
                true
            }
            Err(error) => {
                let message = format!("G300: {}", open_error_message(error));
                // Without the udev rule it is tried again at every pass: said once, not every time.
                let new = slots.g300_error.as_ref() != Some(&message);
                if new {
                    log::warn!("{message}");
                }
                if !message.contains("permission denied") {
                    slots.g300_failed = Some(device.path().to_owned());
                }
                slots.g300_error = Some(message);
                changed | new
            }
        }
    }

    /// The open device of another brand with this key ("vvvv:pppp").
    pub fn peripheral(&self, key: &str) -> Result<Worker<PeripheralTask>> {
        let slots = self.slots.lock_recover();
        slots
            .peripherals
            .iter()
            .find(|(_, _, info)| info.key == key)
            .map(|(_, w, _)| w.clone())
            .ok_or(Error::NotConnected)
    }

    /// Every open device of another brand with this key, in the order of [`Manager::peripheral`] (which gives the first):
    /// two units of one model have the same key.
    pub fn peripherals_with_key(&self, key: &str) -> Vec<Worker<PeripheralTask>> {
        let slots = self.slots.lock_recover();
        slots.peripherals.iter().filter(|(_, _, info)| info.key == key).map(|(_, w, _)| w.clone()).collect()
    }

    /// The hashed serial number (see [`unit_serial`]) of the device open on the thread `connection`
    /// ([`Worker::id`]), if it gave one. Never the serial number itself.
    pub fn serial_of(&self, connection: u64) -> Option<String> {
        self.slots.lock_recover().serials.get(&connection).cloned()
    }

    /// Gives every device of another brand that PeriHub has taken over (the lighting of the older Corsair keyboards) back to its
    /// own settings (tray menu, read-only mode, quitting PeriHub, installing an update).
    pub fn release_peripherals(&self) {
        let workers: Vec<_> = self
            .slots
            .lock_recover()
            .peripherals
            .iter()
            .filter(|(_, _, info)| info.takes_over)
            .map(|(_, w, _)| w.clone())
            .collect();
        for worker in workers {
            worker.settle(RELEASE_SETTLE);
            let given_back = worker.call(|p| {
                p.give_back();
                Ok(p.info.clone())
            });
            if let Ok(info) = given_back {
                self.peripheral_changed(&info);
            }
        }
    }

    /// Keeps the status in step with what a device of another brand shows after a change.
    pub fn peripheral_changed(&self, info: &PeripheralInfo) {
        let mut slots = self.slots.lock_recover();
        if let Some((_, _, current)) = slots.peripherals.iter_mut().find(|(_, _, i)| i.key == info.key) {
            *current = info.clone();
        }
    }

    /// Opens new devices of other brands and forgets the ones that went away. Returns `true` if
    /// the status changed.
    fn poll_peripherals(&self, api: &HidApi) -> bool {
        let uses = self.uses();
        let used = |kind| if kind == peripheral::Kind::Keyboard { uses.keyboard } else { uses.mouse };
        let qmk_found = |d: &DeviceInfo| qmk::classify(d.usage_page(), d.usage(), d.serial_number());
        let devices: Vec<DeviceInfo> = api
            .device_list()
            .filter(|d| peripheral::vendors().any(|v| v == d.vendor_id()) || qmk_found(d) != Found::No)
            .cloned()
            .collect();
        let mut found = peripheral_collections(&devices);
        // A HID++ 1.0 mouse is opened by its long collection, which gets the long answers.
        for (d, model) in found.iter_mut() {
            if matches!(model.protocol, Protocol::LogitechHidpp10(_))
                && let Some(long) = hidpp10_collection(&devices, d, 2)
            {
                *d = long.clone();
            }
        }
        // The G213 and the PRO K/DA are opened by their collection of HID++ long reports, and not at all where there
        // is none.
        found.retain_mut(|(d, model)| {
            if !matches!(model.protocol, Protocol::LogitechG213 | Protocol::LogitechProKda(_)) {
                return true;
            }
            match hidpp_keyboard_collection(&devices, d, model, true) {
                Some(long) => {
                    *d = long.clone();
                    true
                }
                None => false,
            }
        });
        let enabled = self.qmk_enabled.lock_recover().clone();
        let mut keyboards: Vec<(CString, QmkKeyboard)> = Vec::new();
        for d in devices.iter().filter(|_| uses.keyboard) {
            let model = match qmk_found(d) {
                Found::Vial => &qmk::VIAL_MODEL,
                Found::Via => &qmk::VIA_MODEL,
                Found::No | Found::Bootloader => continue,
            };
            let key = format!("{:04x}:{:04x}", d.vendor_id(), d.product_id());
            if found.iter().any(|(o, _)| o.path() == d.path()) || keyboards.iter().any(|(_, k)| k.key == key) {
                continue;
            }
            // Never a node that also carries what is typed, whatever rule opened it.
            if !qmk::node_carries_only_raw_hid(&d.path().to_string_lossy()) {
                continue;
            }
            let vial = matches!(model.protocol, Protocol::Qmk(p) if p.vial);
            let who = qmk_identity(d, model);
            let on = vial || enabled.contains(&key);
            keyboards.push((
                d.path().to_owned(),
                QmkKeyboard {
                    key,
                    vendor_id: d.vendor_id(),
                    product_id: d.product_id(),
                    brand: who.brand,
                    name: who.name,
                    vial,
                    enabled: on,
                    open: false,
                    denied: false,
                },
            ));
            if on {
                found.push((d.clone(), model));
            }
        }
        found.retain(|(_, model)| used(model.kind));
        // A keyboard of another brand is opened only where nothing typed arrives (Linux; elsewhere the
        // system keeps typed keys away from programs). QMK keyboards were checked above, more strictly.
        found.retain(|(d, model)| {
            // On Linux a model 70-perihub.rules does not open is not opened at all: the Wraith's collection
            // can carry how far each key is pressed (it will need a rule the user turns on), most Razer
            // keyboards' interface also carries typed keys, and so does the G213's.
            if cfg!(target_os = "linux") && !peripheral::opened_on_linux(model) {
                return false;
            }
            let typing = model.kind == peripheral::Kind::Keyboard
                && !matches!(model.protocol, Protocol::Qmk(_))
                && peripheral::node_carries_typing(&d.path().to_string_lossy());
            if typing {
                log::debug!("{} {}: its node also carries typed keys, not opened", model.brand, model.name);
            }
            !typing
        });
        let present = |path: &CStr| found.iter().any(|(d, _)| d.path() == path);
        let mut changed = false;
        let mut slots = self.slots.lock_recover();
        for info in forget_closed(&mut slots.peripherals, present) {
            log::info!("{} {} disconnected", info.brand, info.model);
            changed = true;
        }
        slots.peripheral_failed.retain(|path| present(path));
        slots.peripheral_waiting.retain(|path, _| present(path));
        if found.is_empty() && slots.peripheral_error.take().is_some() {
            changed = true;
        }
        let new: Vec<_> = found
            .into_iter()
            .filter(|(d, _)| {
                let path = d.path();
                !slots.peripherals.iter().any(|(p, _, _)| p.as_c_str() == path)
                    && !slots.peripheral_failed.iter().any(|p| p.as_c_str() == path)
                    && slots.peripheral_waiting.get(path).is_none_or(|at| at.elapsed() >= CORSAIR_RECEIVER_RETRY)
            })
            .collect();
        drop(slots);
        for (device, model) in new {
            let changes = self.untested_saves;
            let is_qmk = matches!(model.protocol, Protocol::Qmk(_));
            let mut who = if is_qmk { qmk_identity(&device, model) } else { Identity::of(model, device.product_id()) };
            let unit = unit_serial(device.vendor_id(), device.product_id(), device.serial_number());
            who.unit = unit.clone();
            let sinowealth_block = match model.protocol {
                Protocol::Sinowealth(_) => Some(peripheral::sinowealth::CONFIG_REPORTS),
                Protocol::SinowealthReceiver => Some(peripheral::sinowealth_receiver::BLOCK_REPORTS),
                _ => None,
            };
            let result = if let Some(config) = sinowealth_block {
                open_sinowealth(api, &devices, &device, config).and_then(|open| {
                    PeripheralTask::open(open.main, open.second, model, who, changes)
                        .map(|task| task.with_collections_note(open.note))
                })
            } else if matches!(model.protocol, Protocol::SinowealthKeyboard) {
                open_sinowealth_keyboard(api, &devices, &device, peripheral::sinowealth_keyboard::has_lighting_report)
                    .and_then(|dev| PeripheralTask::open(dev, None, model, who, changes))
            } else if matches!(model.protocol, Protocol::SinowealthKeyboard10c) {
                open_sinowealth_keyboard(api, &devices, &device, peripheral::sinowealth_keyboard_10c::has_vendor_report)
                    .and_then(|dev| PeripheralTask::open(dev, None, model, who, changes))
            } else {
                let short = match model.protocol {
                    Protocol::LogitechHidpp10(_) => {
                        hidpp10_collection(&devices, &device, 1).filter(|d| d.path() != device.path())
                    }
                    // Its colours per key go out as very long reports, on a collection of their own on Windows.
                    Protocol::LogitechProKda(_) => {
                        hidpp_keyboard_collection(&devices, &device, model, false).filter(|d| d.path() != device.path())
                    }
                    // It answers on its first interface, not on the one it is asked on (except ident-only models like
                    // SCIMITAR PRO RGB, whose interface 0 carries a keyboard collection).
                    Protocol::CorsairLegacyMouse(params) if !params.ident_only => {
                        corsair_answers(&devices, &device).filter(|d| d.path() != device.path())
                    }
                    // What it sends by itself, the model it is among it, has a collection of its own on Windows.
                    Protocol::AttackShark => {
                        attack_shark_events(&devices, &device).filter(|d| d.path() != device.path())
                    }
                    _ => None,
                };
                device.open_device(api).map_err(Error::from).and_then(|dev| {
                    let short = match short {
                        Some(d) => Some(Box::new(d.open_device(api)?) as Box<dyn peripheral::Hid>),
                        None => None,
                    };
                    PeripheralTask::open(Box::new(dev), short, model, who, changes)
                })
            };
            let mut slots = self.slots.lock_recover();
            let path = device.path().to_owned();
            match result {
                Ok(task) => {
                    let info = task.info.clone();
                    let worker = Worker::spawn("perihub-peripheral", task);
                    let id = worker.id();
                    slots.peripherals.push((path.clone(), worker, info));
                    slots.keep_serial(id, unit);
                    slots.peripheral_waiting.remove(&path);
                    slots.qmk_denied.remove(&path);
                    slots.peripheral_error = None;
                    changed = true;
                }
                // Its page says how to open it: asked again at every pass, without a message.
                Err(error) if is_qmk && is_permission_error(&error) => {
                    if slots.qmk_denied.insert(path) {
                        log::info!(
                            "QMK keyboard {:04x}:{:04x}: permission denied",
                            device.vendor_id(),
                            device.product_id()
                        );
                        changed = true;
                    }
                }
                // Asleep or away from its receiver: asked again later, without a message.
                Err(Error::Unreachable | Error::Timeout) => {
                    slots.peripheral_waiting.insert(path, std::time::Instant::now());
                }
                Err(error) => {
                    let message = format!("{} {}: {}", model.brand, model.name, open_error_message(error));
                    // Without the udev rule it is tried again at every pass: said once, not every time.
                    let new = slots.peripheral_error.as_ref() != Some(&message);
                    if new {
                        log::warn!("{message}");
                    }
                    if !message.contains("permission denied") {
                        slots.peripheral_failed.push(path);
                    }
                    slots.peripheral_error = Some(message);
                    changed |= new;
                }
            }
        }
        let mut slots = self.slots.lock_recover();
        let watch: Vec<_> = slots
            .peripherals
            .iter()
            .filter(|(_, _, info)| info.takes_over && (info.taken_over || !info.editable))
            .map(|(_, w, _)| w.clone())
            .collect();
        slots.qmk_denied.retain(|path| keyboards.iter().any(|(p, _)| p == path));
        let keyboards: Vec<QmkKeyboard> = keyboards
            .into_iter()
            .map(|(path, k)| QmkKeyboard {
                open: slots.peripherals.iter().any(|(p, _, _)| *p == path),
                denied: k.enabled && slots.qmk_denied.contains(&path),
                ..k
            })
            .collect();
        if slots.qmk != keyboards {
            slots.qmk = keyboards;
            changed = true;
        }
        drop(slots);
        // Keep status and tray menu in step when a keyboard's background tick gives it back (timeout or iCUE starting)
        // or finishes a late cold-boot identification.
        for worker in watch {
            if let Ok(latest) = worker.call(|p| Ok(p.info.clone())) {
                let mut slots = self.slots.lock_recover();
                if let Some((_, _, current)) = slots.peripherals.iter_mut().find(|(_, _, i)| i.key == latest.key)
                    && (current.taken_over != latest.taken_over
                        || current.on_trial != latest.on_trial
                        || current.editable != latest.editable
                        || current.firmware != latest.firmware)
                {
                    *current = latest;
                    changed = true;
                }
            }
        }
        changed
    }

    /// The open Corsair device with this USB product id.
    pub fn corsair(&self, product_id: u16) -> Result<Worker<CorsairTask>> {
        let slots = self.slots.lock_recover();
        slots
            .corsair
            .iter()
            .find(|(_, _, info)| info.product_id == product_id)
            .map(|(_, w, _)| w.clone())
            .ok_or(Error::NotConnected)
    }

    /// Keeps the status in step with a Corsair device's lighting (it lasts for the session only).
    pub fn corsair_changed(&self, info: &CorsairInfo) {
        let mut slots = self.slots.lock_recover();
        if let Some((_, _, current)) = slots.corsair.iter_mut().find(|(_, _, i)| i.product_id == info.product_id) {
            *current = info.clone();
        }
    }

    /// Keeps `slots.corsair` in step when a Corsair thread gives the device back or finishes an
    /// automatic undo in the background (confirmation timeout or another Corsair program
    /// starting). Returns `true` if any cached status changed.
    fn sync_corsair_status(&self) -> bool {
        let snapshot = |info: &CorsairInfo| {
            (
                info.lighting,
                info.on_trial,
                info.trial_setting,
                info.pending_undo,
                info.dpi,
                info.polling_hz,
                info.reconnecting,
            )
        };
        let watch: Vec<_> = self
            .slots
            .lock_recover()
            .corsair
            .iter()
            .filter(|(_, _, info)| info.lighting.is_some() || info.on_trial || info.pending_undo || info.reconnecting)
            .map(|(_, w, info)| (w.id(), w.clone(), snapshot(info)))
            .collect();
        let mut changed = false;
        for (id, worker, before) in watch {
            if let Ok(latest) = worker.call(|m| Ok(m.info())) {
                let mut slots = self.slots.lock_recover();
                if let Some((_, _, current)) = slots.corsair.iter_mut().find(|(_, w, _)| w.id() == id)
                    && snapshot(current) == before
                    && snapshot(current) != snapshot(&latest)
                {
                    *current = latest;
                    changed = true;
                }
            }
        }
        changed
    }

    /// Opens new Corsair devices and forgets the ones that went away. Returns `true` if the
    /// status changed.
    fn poll_corsair(&self, api: &HidApi) -> bool {
        let devices: Vec<DeviceInfo> = api.device_list().cloned().collect();
        let uses = self.uses();
        let used = |kind| if kind == corsair::models::Kind::Keyboard { uses.keyboard } else { uses.mouse };
        let mut found = corsair_control_interfaces(&devices);
        found.retain(|(_, model)| used(model.kind));
        let mut receivers = corsair_receiver_interfaces(&devices);
        receivers.retain(|_| uses.mouse || uses.keyboard);
        let present = |path: &CStr| {
            found.iter().any(|(d, _)| d.path() == path) || receivers.iter().any(|(d, _)| d.path() == path)
        };
        let mut changed = false;
        let mut slots = self.slots.lock_recover();
        // Those behind a receiver, whose path stays.
        let open = slots.corsair.len();
        slots.corsair.retain(|(_, _, info)| used(info.kind));
        changed |= slots.corsair.len() != open;
        for info in forget_closed(&mut slots.corsair, present) {
            log::info!("Corsair {} disconnected", info.model);
            changed = true;
        }
        slots.corsair_failed.retain(|path| present(path));
        slots.corsair_waiting.retain(|path, _| present(path));
        slots.corsair_open_retries.retain(|path, _| present(path));
        if found.is_empty() && receivers.is_empty() && slots.corsair_error.take().is_some() {
            changed = true;
        }
        let new: Vec<_> = found.into_iter().filter(|(d, _)| slots.corsair_ready_to_open(d.path())).collect();
        let open_receivers: Vec<DeviceInfo> = receivers
            .into_iter()
            .map(|(d, _)| d)
            .filter(|d| {
                let path = d.path();
                !slots.corsair.iter().any(|(p, _, _)| p.as_c_str() == path)
                    && !slots.corsair_failed.iter().any(|p| p.as_c_str() == path)
                    && slots.corsair_waiting.get(path).is_none_or(|at| at.elapsed() >= CORSAIR_RECEIVER_RETRY)
            })
            .collect();
        drop(slots);
        for receiver in open_receivers {
            changed |= self.open_corsair_receiver(api, &receiver);
        }
        for (device, model) in new {
            let unit = unit_serial(corsair::CORSAIR, model.product_id, device.serial_number());
            let result = device
                .open_device(api)
                .map_err(Error::from)
                .and_then(|dev| CorsairTask::open_managed(BragiDevice::new(dev, model.packet), model, unit));
            let mut slots = self.slots.lock_recover();
            match result {
                Ok(task) => {
                    let info = task.info();
                    log::info!("Corsair {} connected (experimental support)", info.model);
                    let path = device.path().to_owned();
                    slots.corsair_open_retries.remove(&path);
                    slots.corsair.push((path, Worker::spawn("perihub-corsair", task), info));
                    slots.corsair_error = None;
                    changed = true;
                }
                Err(error) => {
                    changed |= slots.record_corsair_open_failure(device.path().to_owned(), model.name, error);
                }
            }
        }
        changed |= self.sync_corsair_status();
        changed
    }

    /// Opens the first connected device behind a Corsair receiver that PeriHub knows. Returns
    /// `true` if the status changed.
    fn open_corsair_receiver(&self, api: &HidApi, receiver: &DeviceInfo) -> bool {
        let path = receiver.path().to_owned();
        let unit = unit_serial(corsair::CORSAIR, receiver.product_id(), receiver.serial_number());
        let uses = self.uses();
        let result = receiver.open_device(api).map_err(Error::from).and_then(|dev| {
            let mut dev = BragiDevice::new(dev, corsair::PACKET);
            for channel in dev.connected_channels()? {
                dev.set_channel(channel);
                let id = match dev.product_id() {
                    Ok(id) => id,
                    Err(e) => {
                        log::debug!("Corsair receiver, channel {channel}: {e}");
                        continue;
                    }
                };
                // A receiver that belongs to one mouse: that mouse, whatever id it reports.
                let own = corsair::models::behind_own_receiver(receiver.product_id());
                if own.is_some() {
                    log::info!(
                        "Corsair receiver {:04x}, channel {channel}: the mouse reports {id:04x}",
                        receiver.product_id()
                    );
                }
                match own.or_else(|| corsair::models::find(id)) {
                    Some(model)
                        if !(if model.kind == corsair::models::Kind::Keyboard {
                            uses.keyboard
                        } else {
                            uses.mouse
                        }) => {}
                    Some(model) => {
                        return CorsairTask::open_behind_managed(dev, model, receiver.product_id(), channel, unit)
                            .map(Some);
                    }
                    None => log::info!("Corsair receiver, channel {channel}: device {id:04x} is not supported yet"),
                }
            }
            Ok(None)
        });
        let mut slots = self.slots.lock_recover();
        match result {
            Ok(Some(task)) => {
                let info = task.info();
                log::info!("Corsair {} connected through its receiver (experimental support, read-only)", info.model);
                slots.corsair.push((path.clone(), Worker::spawn("perihub-corsair", task), info));
                slots.corsair_waiting.remove(&path);
                true
            }
            // Nothing connected (or nothing PeriHub knows): asked again later.
            Ok(None) => {
                slots.corsair_waiting.insert(path, std::time::Instant::now());
                false
            }
            Err(error) => {
                let message = format!("Corsair receiver: {}", open_error_message(error));
                let changed = slots.corsair_error.as_ref() != Some(&message);
                if changed {
                    log::warn!("{message}");
                }
                if message.contains("permission denied") {
                    slots.corsair_waiting.insert(path, std::time::Instant::now());
                } else {
                    slots.corsair_failed.push(path);
                }
                slots.corsair_error = Some(message);
                changed
            }
        }
    }

    /// Gives every Corsair device with experimental lighting back to its own settings and undoes
    /// any still-unconfirmed experimental DPI/polling change (tray menu, quitting PeriHub,
    /// read-only mode, installing an update).
    pub fn release_corsair(&self) {
        let workers: Vec<_> = self.slots.lock_recover().corsair.iter().map(|(_, w, _)| w.clone()).collect();
        for worker in workers {
            worker.settle(RELEASE_SETTLE);
            if let Ok(info) = worker.call(|m| m.release_for_shutdown()) {
                self.corsair_changed(&info);
            }
        }
    }

    pub fn keyboard(&self) -> Result<Worker<KeyboardTask>> {
        self.slots.lock_recover().keyboard.as_ref().map(|(w, _)| w.clone()).ok_or(Error::NotConnected)
    }

    /// The open mouse: path of its HID interface (the one that also carries its keyboard reports)
    /// and its USB product id. `None` for a mouse behind a receiver, whose keyboard reports arrive
    /// elsewhere: those mice are read-only, so no button of theirs starts a software macro.
    pub fn mouse_id(&self) -> Option<(CString, u16)> {
        let slots = self.slots.lock_recover();
        let (_, info) = slots.mouse.as_ref().filter(|(_, info)| !info.receiver)?;
        Some((slots.mouse_path.clone()?, info.product_id))
    }

    /// The connected keyboard as a source of keys that start software macros.
    pub fn keyboard_triggers(&self) -> Option<KeyboardTriggers> {
        let slots = self.slots.lock_recover();
        slots.keyboard.as_ref()?;
        Some(KeyboardTriggers {
            boot: slots.key_interfaces.boot.clone(),
            bitmap: slots.key_interfaces.bitmap.clone(),
            keys: slots.keyboard_macro_keys.as_ref()?.lock_recover().clone(),
        })
    }

    pub fn mouse(&self) -> Result<Worker<MouseTask>> {
        self.slots.lock_recover().mouse.as_ref().map(|(w, _)| w.clone()).ok_or(Error::NotConnected)
    }

    /// Whether PeriHub may read the keyboard's key presses (for reactive lighting), or `None` if
    /// the keyboard is not connected. Only opens the interface for a moment; nothing is read.
    pub fn key_presses_readable(&self) -> Option<bool> {
        let path = self.slots.lock_recover().key_interfaces.boot.clone()?;
        Some(HidApi::new().and_then(|api| api.open_path(&path)).is_ok())
    }

    /// Settings applied whenever the keyboard is connected.
    pub fn keyboard_config(&self) -> KeyboardConfig {
        self.keyboard_config.lock_recover().clone()
    }

    /// Updates the settings to reapply whenever the keyboard is reconnected.
    pub fn set_keyboard_config(&self, config: KeyboardConfig) {
        *self.keyboard_config.lock_recover() = config;
    }

    #[cfg(test)]
    pub(crate) fn with_mouse_for_test(task: MouseTask) -> Self {
        let mut slots = Slots::default();
        let mouse = task.info.clone();
        slots.mouse_host_mode = Some(task.host_mode_flag());
        slots.reported_host_mode = mouse.host_mode;
        slots.mouse_enabled_profiles = Some(task.enabled_profiles_flag());
        slots.mouse = Some((Worker::spawn("perihub-mouse-test", task), mouse));
        Self::with_slots_for_test(slots)
    }

    #[cfg(test)]
    fn with_slots_for_test(slots: Slots) -> Self {
        Self {
            slots: Arc::new(Mutex::new(slots)),
            keyboard_config: Arc::new(Mutex::new(KeyboardConfig::default())),
            untested_saves: false,
            logitech_dpi: Arc::new(Mutex::new(HashMap::new())),
            logitech_controls: Arc::new(Mutex::new(HashMap::new())),
            refreshed_controls: Arc::default(),
            logitech_lights: Arc::new(Mutex::new(HashMap::new())),
            qmk_enabled: Arc::new(Mutex::new(HashSet::new())),
            uses: Arc::default(),
            logitech_keys: KeysLink::default(),
        }
    }
}

/// Forgets the open devices whose node is gone or whose thread ended: the device stopped answering, or its thread
/// panicked (see [`Worker::is_alive`]). A later pass opens a device that is still there again. Returns what was
/// shown of the ones forgotten.
fn forget_closed<T: crate::worker::DeviceTask, I>(
    open: &mut Vec<(CString, Worker<T>, I)>,
    present: impl Fn(&CStr) -> bool,
) -> Vec<I> {
    let (keep, gone): (Vec<_>, Vec<_>) =
        std::mem::take(open).into_iter().partition(|(path, worker, _)| worker.is_alive() && present(path));
    *open = keep;
    gone.into_iter().map(|(_, _, info)| info).collect()
}

fn is_permission_error(error: &Error) -> bool {
    let text = error.to_string();
    text.contains("Permission denied") || text.contains("ermesso") || text.contains("ccess is denied")
}

/// Who a QMK keyboard is, from its USB strings.
fn qmk_identity(d: &DeviceInfo, model: &peripheral::Model) -> Identity {
    Identity::qmk(model, d.vendor_id(), d.product_id(), d.manufacturer_string(), d.product_string())
}

fn open_error_message(error: Error) -> String {
    if is_permission_error(&error) {
        "permission denied: install the PeriHub udev rule (see the README)".into()
    } else {
        error.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hidpp::tests::{FakeDevice, receiver_error, reply};

    /// A LIGHTSPEED receiver with a mouse in slot 1; the other slots are empty.
    fn receiver_with_mouse() -> FakeDevice {
        FakeDevice::new(|request| match request[1] {
            1 => vec![reply(request, &[4, 2, request[6]])],
            _ => vec![receiver_error(request, 0x08)],
        })
    }

    #[test]
    fn originals_found_at_a_connection_never_replace_a_later_change() {
        use crate::hidpp::controls::Originals;
        let before = ControlsWanted { thumb_inverted: Some(true), ..Default::default() };
        let originals = Originals { thumb_inverted: Some(false), ..Default::default() };
        let now = ControlsWanted { originals, ..before.clone() };
        let refreshed = RefreshedControls { key: "a".into(), before: before.clone(), now: now.clone() };
        let mut saved = HashMap::from([("a".to_string(), before)]);
        assert!(refreshed.store(&mut saved));
        assert_eq!(saved["a"], now);
        // Changed, or put back, by the user since.
        let changed = ControlsWanted { high_resolution: Some(true), ..now };
        saved.insert("a".into(), changed.clone());
        assert!(!refreshed.store(&mut saved) && saved["a"] == changed);
        saved.clear();
        assert!(!refreshed.store(&mut saved) && saved.is_empty());
    }

    /// A mouse and a keyboard that share a receiver, a receiver with a keyboard alone, and one where nothing answers.
    #[test]
    fn a_kind_turned_off_leaves_the_status_at_once_and_comes_back() {
        let device = |slot, kind| UnsupportedDevice {
            slot,
            kind: Some(kind),
            ..direct::not_read(&direct::DIRECT[0], "test".into())
        };
        let receiver = |product_id, unsupported| ReceiverReport {
            product_id,
            name: "test",
            collections: Vec::new(),
            bolt: false,
            unifying: false,
            reachable: true,
            denied: false,
            slots: Vec::new(),
            open_slots: Vec::new(),
            unsupported,
            unopened: Vec::new(),
            direct: false,
            descriptors: Vec::new(),
        };
        const KEYBOARD: u8 = 0;
        const MOUSE: u8 = 3;
        let slots = Slots {
            keyboard_error: Some("keyboard".into()),
            unsupported_keyboard: Some("SteelSeries Apex 3".into()),
            mouse_error: Some("mouse".into()),
            mouse_asleep: Some("G502 X".into()),
            g300_error: Some("mouse".into()),
            receivers: vec![
                receiver(1, vec![device(1, MOUSE), device(2, KEYBOARD)]),
                receiver(2, vec![device(1, KEYBOARD)]),
                receiver(3, Vec::new()),
            ],
            ..Slots::default()
        };
        let manager = Manager::with_slots_for_test(slots);
        // Whether each kind shows, and the slots behind each receiver that is left.
        let shown = |mouse, keyboard| {
            manager.set_uses(DeviceUses { mouse, keyboard });
            let s = manager.status();
            assert_eq!(s.uses, DeviceUses { mouse, keyboard });
            assert_eq!(s.keyboard_error.is_some(), s.unsupported_keyboard.is_some());
            assert_eq!([s.mouse_asleep.is_some(), s.g300_error.is_some()], [s.mouse_error.is_some(); 2]);
            let behind = |r: &ReceiverReport| (r.product_id, r.unsupported.iter().map(|d| d.slot).collect::<Vec<_>>());
            (s.mouse_error.is_some(), s.keyboard_error.is_some(), s.receivers.iter().map(behind).collect::<Vec<_>>())
        };
        let all = (true, true, vec![(1, vec![1, 2]), (2, vec![1]), (3, vec![])]);
        assert_eq!(shown(true, true), all);
        assert_eq!(shown(true, false), (true, false, vec![(1, vec![1]), (3, vec![])]));
        assert_eq!(shown(false, true), (false, true, vec![(1, vec![2]), (2, vec![1]), (3, vec![])]));
        assert_eq!(shown(false, false), (false, false, vec![(3, vec![])]));
        // Nothing was forgotten: what is still connected is there again without waiting for a pass.
        assert_eq!(shown(true, true), all);
    }

    #[test]
    fn split_mouse_collections_require_a_known_matching_container() {
        assert!(same_container(Some(1), Some(1)));
        assert!(!same_container(Some(1), Some(2)));
        assert!(!same_container(None, None));
        assert!(!same_container(Some(1), None));
        assert!(!same_container(Some(0), Some(0)));
    }

    #[test]
    fn split_mouse_collection_extraction_handles_any_enumeration_order() {
        assert_eq!(take_collection_pair(vec!["cmd", "cfg", "other"], 0, Some(1)), ("cmd", Some("cfg")));
        assert_eq!(take_collection_pair(vec!["cfg", "cmd"], 1, Some(0)), ("cmd", Some("cfg")));
        assert_eq!(take_collection_pair(vec!["other", "cfg", "cmd"], 2, Some(1)), ("cmd", Some("cfg")));
        assert_eq!(take_collection_pair(vec!["other", "cmd", "cfg"], 1, Some(2)), ("cmd", Some("cfg")));
        assert_eq!(take_collection_pair(vec!["both"], 0, None), ("both", None));
    }

    #[test]
    fn split_mouse_collection_diagnostic_summarizes_every_failure_reason() {
        let cmd_desc = [
            0x06, 0x00, 0xFF, 0x09, 0x01, 0xA1, 0x01, 0x85, 0x05, 0x09, 0x00, 0x15, 0x00, 0x26, 0xFF, 0x00, 0x75, 0x08,
            0x95, 0x05, 0xB1, 0x02, 0xC0,
        ];
        assert_eq!(summarize_descriptor_reports(Ok(&cmd_desc)), "id5:f6");
        assert_eq!(summarize_descriptor_reports(Ok(&[0x05])), "unparsed:1b");
        assert_eq!(
            summarize_descriptor_reports(Err("HidD_GetPreparsedData\nfailed")),
            "err(HidD_GetPreparsedData failed)"
        );

        assert_eq!(container_state(None), "none");
        assert_eq!(container_state(Some(0)), "zero");
        assert_eq!(container_state(Some(42)), "ok");
        assert_eq!(container_match(Some(42), Some(42)), "same");
        assert_eq!(container_match(Some(42), Some(99)), "diff");
        assert_eq!(container_match(Some(42), None), "none");
        assert_eq!(container_match(Some(42), Some(0)), "zero");
        assert_eq!(container_match(None, Some(99)), "ok");

        let formatted = format_collection_diag(&[
            CollectionDiag { interface: 0, usage_page: 0x0001, usage: 0x0002, status: SiblingStatus::OtherInterface },
            CollectionDiag { interface: 1, usage_page: 0xFF01, usage: 0x0001, status: SiblingStatus::OtherPage },
            CollectionDiag {
                interface: 1,
                usage_page: 0xFF00,
                usage: 0x0001,
                status: SiblingStatus::Main {
                    container: container_state(Some(42)),
                    desc: summarize_descriptor_reports(Ok(&cmd_desc)),
                },
            },
            CollectionDiag {
                interface: 1,
                usage_page: 0xFF00,
                usage: 0x0001,
                status: SiblingStatus::Candidate {
                    open: Ok(()),
                    container: container_match(Some(42), Some(99)),
                    desc: Some("id4:f520".into()),
                },
            },
            CollectionDiag {
                interface: 1,
                usage_page: 0xFF00,
                usage: 0x0001,
                status: SiblingStatus::Candidate {
                    open: Err("Access is denied.".into()),
                    container: "n/a",
                    desc: None,
                },
            },
        ]);
        assert_eq!(
            formatted,
            "if=0 0001/0002 (other-if); if=1 ff01/0001 (other-page); \
             if=1 ff00/0001 (main, container=ok, desc=id5:f6); \
             if=1 ff00/0001 (container=diff, desc=id4:f520); \
             if=1 ff00/0001 (open_err=Access is denied.)"
        );
    }

    /// A Corsair K70 RGB MK.2 (issue #491) and a K55 RGB (#255) list usage page ffc2 on both interfaces: the one that also
    /// carries typing comes first and must not be taken for the control interface.
    #[test]
    fn an_older_corsair_device_is_asked_on_its_control_interface_not_on_the_first_one() {
        for product in [0x1B11, 0x1B49, 0x1B3D, 0x1B1E, 0x1B3C] {
            let model = peripheral::find(0x1B1C, product).unwrap();
            assert!(!driver_collection(model, 0xFFC2, 0), "{}", model.name);
            assert!(driver_collection(model, 0xFFC2, 1), "{}", model.name);
            assert!(!driver_collection(model, 0x0001, 1), "{}", model.name);
        }
        // The other drivers go by the usage page alone.
        let wraith = peripheral::models().find(|m| m.usage_page.is_some() && m.vendor_id != 0x1B1C).unwrap();
        assert!(driver_collection(wraith, wraith.usage_page.unwrap(), 7));
    }

    /// Issue #124: the detection pinged the slot of the open mouse every ten seconds, from its own connection,
    /// over whatever the mouse's thread was sending it. The slot of a device PeriHub has open is not pinged.
    #[test]
    fn the_detection_does_not_ping_the_slot_of_an_open_mouse() {
        let receiver = receiver_with_mouse();
        let found = ask_slots(&receiver, None, &receiver::Bus::default(), &[1]).unwrap();
        assert!(receiver.written.lock().unwrap().iter().all(|request| request[1] != 1), "slot 1 was pinged");
        assert_eq!(found.online, [1]);
        assert_eq!(found.answers[0], "slot 1: open in PeriHub");
        assert_eq!(receiver.written.lock().unwrap().len(), 5, "slots 2 to 6 are still asked");

        // With nothing open, slot 1 is asked as before.
        let receiver = receiver_with_mouse();
        let found = ask_slots(&receiver, None, &receiver::Bus::default(), &[]).unwrap();
        assert_eq!(found.online, [1]);
        assert_eq!(found.answers[0], "slot 1: HID++ 4.2");
    }

    /// The detection's pings wait for their turn on the receiver: none goes out while a device's thread waits
    /// for an answer through the same receiver (issue #124).
    #[test]
    fn the_detection_waits_for_its_turn_on_the_receiver() {
        let receiver = std::sync::Arc::new(receiver_with_mouse());
        let bus = receiver::Bus::default();
        let busy = receiver::take_turn(&bus);
        let asking = {
            let (receiver, bus) = (receiver.clone(), bus.clone());
            std::thread::spawn(move || ask_slots(&*receiver, None, &bus, &[]).unwrap())
        };
        std::thread::sleep(Duration::from_millis(100));
        assert!(receiver.written.lock().unwrap().is_empty(), "a ping went out during another request");
        drop(busy);
        assert_eq!(asking.join().unwrap().online, [1]);
        assert_eq!(receiver.written.lock().unwrap().len(), 6);
    }

    /// Every connection PeriHub opens to one receiver shares its bus; another receiver has its own.
    #[test]
    fn connections_to_one_receiver_share_its_bus() {
        let a = receiver::bus(c"receiver-a");
        assert!(std::sync::Arc::ptr_eq(&a, &receiver::bus(c"receiver-a")));
        assert!(!std::sync::Arc::ptr_eq(&a, &receiver::bus(c"receiver-b")));
    }

    /// Everything that was sent to a simulated device.
    type Written = Arc<Mutex<Vec<Vec<u8>>>>;

    /// A G Pro X Superlight that answers its first requests and refuses to read its profile list with 0x05, on its
    /// cable or in slot 1 of a receiver.
    fn refusing_mouse(link: Option<&ReceiverLink>) -> (std::result::Result<MouseTask, OpenFailure>, Written) {
        const FEATURES: [u16; 6] = [0x0000, 0x0005, 0x0003, 0x2201, 0x8060, 0x8100];
        let answer = |request: &[u8]| {
            let (index, function) = (request[2] as usize, request[3] >> 4);
            let payload = match (FEATURES[index], function) {
                (0, 1) => vec![4, 2, request[6]],
                (0, _) => {
                    let id = u16::from_be_bytes([request[4], request[5]]);
                    vec![FEATURES.iter().position(|&f| f == id).unwrap_or(0) as u8]
                }
                (0x0005, 0) => vec![5],
                (0x0005, _) => b"PRO X".to_vec(),
                // Firmware entities, then a unit id.
                (0x0003, 0) => vec![0, 0xDE, 0xAD, 0xBE, 0xEF],
                (0x2201, _) => vec![0, 0x00, 0x64, 0xE0, 0x32, 0x64, 0x00],
                (0x8060, _) => vec![0x8B],
                (0x8100, 0) => vec![1, 4, 1, 5, 1, 5, 16, 0x00, 0xFF, 0x0A],
                _ => {
                    let mut error = reply(request, &[]);
                    error[2..6].copy_from_slice(&[0xFF, request[2], request[3], 0x05]);
                    return vec![error];
                }
            };
            vec![reply(request, &payload)]
        };
        let fake = FakeDevice::new(answer);
        let sent = fake.written.clone();
        let dev = match link {
            Some(link) => HidppDevice::behind_receiver(fake, None, link.slot, true),
            None => HidppDevice::new(fake, models::WIRED_INDEX, true),
        };
        (MouseTask::open(dev.unwrap(), models::find(0xC094).unwrap(), true), sent)
    }

    /// Issue #379: a mouse that is recognized and does not open is listed with the step, the request and the
    /// transcript, on its cable and through its receiver, whose report says that the slot answered.
    #[test]
    fn a_mouse_that_failed_to_open_is_kept_for_its_test_report() {
        let model = models::find(0xC094).unwrap();
        let message = "G Pro X Superlight: the device rejected the command: Logitech internal error (0x05), \
                       while reading the profile list (HID++ 0x8100 function 5)";
        for behind in [false, true] {
            let manager = Manager::with_slots_for_test(Slots::default());
            let link = behind.then_some(ReceiverLink { receiver_id: 0xC547, slot: 1, wireless_id: 0x4093 });
            let (result, sent) = refusing_mouse(link.as_ref());
            assert!(manager.install_mouse(result, c"path", model, None, link, None));

            let status = manager.status();
            assert!(status.mouse.is_none());
            assert_eq!(status.mouse_error.as_deref(), Some(message));
            let [mouse] = &status.mouse_unopened[..] else { panic!("{:?}", status.mouse_unopened) };
            assert_eq!((mouse.product_id, mouse.model.as_str()), (0xC094, "G Pro X Superlight"));
            assert_eq!(mouse.link.as_ref().map(|l| (l.receiver_id, l.slot)), behind.then_some((0xC547, 1)));
            assert_eq!(mouse.error, "the device rejected the command: Logitech internal error (0x05)");
            assert_eq!(mouse.step, "reading the profile list");
            assert_eq!(mouse.request.as_deref(), Some("0x8100 function 5"));
            let transcript = crate::replay::Transcript::from_json(&mouse.transcript).unwrap();
            assert_eq!(transcript.access, crate::replay::Access::ReadOnly);
            assert_eq!(transcript.slot, behind.then_some(1));
            assert!(!mouse.transcript.contains("de ad be ef"), "the unit id is left out");
            // The last thing asked is the profile list: nothing was written, nor asked after the refusal.
            let sent = sent.lock().unwrap();
            assert_eq!(sent.last().unwrap()[2..4], [5, 0x5B]);

            let mut slots = manager.slots.lock_recover();
            let lines = slots.unopened_behind(&[c"path"]);
            assert_eq!(lines, if behind { vec![format!("slot 1: {message}")] } else { Vec::new() });
            assert_eq!(slots.mouse_failed.as_deref(), Some(c"path"), "not tried again until it is plugged in again");

            // Unplugged: neither the mouse nor its message stays.
            assert!(slots.forget_unopened(|_| false));
            assert!(slots.mouse_unopened.is_empty() && slots.receiver_unopened.is_empty());
            assert_eq!(slots.mouse_error, None);
        }
    }

    /// A mouse that is asleep, or that the system does not let PeriHub open, is not one with something to report.
    #[test]
    fn a_mouse_asleep_or_without_permission_has_no_report_of_a_failed_opening() {
        let model = models::find(0xC094).unwrap();
        let denied = Error::Hid(hidapi::HidError::HidApiError { message: "Permission denied".into() });
        for (error, shown) in [(Error::Unreachable, None), (denied, Some("udev rule"))] {
            let manager = Manager::with_slots_for_test(Slots::default());
            manager.install_mouse(Err(OpenFailure::connecting(error)), c"path", model, None, None, None);
            let status = manager.status();
            assert!(status.mouse_unopened.is_empty());
            assert_eq!(status.mouse_error.is_some(), shown.is_some());
            assert!(shown.is_none_or(|text| status.mouse_error.unwrap().contains(text)));
        }
        // A mouse that did not answer in time is reported too, and still asked again later.
        let manager = Manager::with_slots_for_test(Slots::default());
        manager.install_mouse(Err(OpenFailure::connecting(Error::Timeout)), c"path", model, None, None, None);
        assert_eq!(manager.status().mouse_unopened[0].step, "asking for its HID++ version");
        let slots = manager.slots.lock_recover();
        assert!(slots.waiting_mouse().is_some() && slots.mouse_failed.is_none());
    }

    /// A mouse that did not answer in time while it was opened is asked again a little later (issue #156), while
    /// one that failed otherwise waits until it is plugged in again.
    #[test]
    fn a_mouse_that_did_not_answer_in_time_is_opened_again_later() {
        let stall = Error::Hid(hidapi::HidError::HidApiError {
            message: "hid_write/WaitForSingleObject: (0x000003E5) Overlapped I/O operation is in progress.".into(),
        });
        assert!(is_transient_open_error(&Error::Timeout));
        assert!(is_transient_open_error(&stall));
        assert!(!is_transient_open_error(&Error::Protocol("unknown memory format".into())));

        let path = CString::new("mouse").unwrap();
        let mut slots = Slots { mouse_waiting: Some((path.clone(), Instant::now())), ..Slots::default() };
        assert_eq!(slots.waiting_mouse(), Some(path.clone()));
        slots.mouse_waiting = Some((path, Instant::now() - MOUSE_RETRY));
        assert_eq!(slots.waiting_mouse(), None, "its turn again");
    }

    #[test]
    fn a_bluetooth_mouse_is_opened_by_its_hidpp_collection_on_windows_and_by_its_one_node_on_linux() {
        // Windows gives every collection a path of its own: only the vendor-defined HID++ one is opened.
        assert_eq!(bluetooth_mouse(0xB024, 0xFF43, 0x0202, false).map(|m| m.name), Some("G604"));
        for (page, usage) in [(0x0001, 0x0002), (0x0001, 0x0006), (0x000C, 0x0001)] {
            assert!(bluetooth_mouse(0xB024, page, usage, false).is_none(), "{page:04x}/{usage:04x}");
        }
        // Linux has one node for the whole device, which hidapi names after its first collection.
        assert_eq!(bluetooth_mouse(0xB024, 0x0001, 0x0002, true).map(|m| m.name), Some("G604"));
        // An id that is not a known Bluetooth mouse, or a wireless id, is never taken.
        assert!(bluetooth_mouse(0xB999, 0xFF43, 0x0202, true).is_none());
        assert!(bluetooth_mouse(0x4085, 0xFF43, 0x0202, true).is_none());
    }

    #[test]
    fn a_direct_bluetooth_mouse_opens_on_windows_hidpp_and_linux_single_node_while_bluetooth_keyboards_stay_closed_on_linux()
     {
        let m650l = direct::find(0xB02A).unwrap();
        assert!(direct_hidpp_node(m650l, -1, 0xFF43, false));
        assert!(!direct_hidpp_node(m650l, -1, 0x0001, false));
        assert!(direct_hidpp_node(m650l, -1, 0x0001, true));

        // The MX Keys Mini (issue #181) and the G515 LS TKL (issue #496), which also lists ff47/0001.
        for id in [0xB369, 0xB390] {
            let keyboard = direct::find(id).unwrap();
            assert!(direct_hidpp_node(keyboard, -1, 0xFF43, false), "{id:04x}");
            for page in [0x0001, 0x000C, 0xFF47] {
                assert!(!direct_hidpp_node(keyboard, -1, page, false), "{id:04x} {page:04x}");
                assert!(!direct_hidpp_node(keyboard, -1, page, true), "{id:04x} {page:04x}");
            }
        }
    }

    #[test]
    fn the_wait_between_tries_grows_to_30_seconds_and_stays_there() {
        let waits: Vec<u64> = (1..=9).map(|n| retry_delay(n).as_secs()).collect();
        assert_eq!(waits, [2, 4, 8, 16, 30, 30, 30, 30, 30]);
        // Many failures in a row (a session left open for days) do not overflow.
        assert_eq!(retry_delay(u32::MAX), HID_RETRY_MAX);
    }

    #[test]
    fn detection_tries_again_until_the_hid_access_opens() {
        let mut tries = 0;
        let mut told = Vec::new();
        let mut slept = Vec::new();
        let value = retry_with_backoff(
            || {
                tries += 1;
                if tries < 4 { Err(format!("not ready {tries}")) } else { Ok("opened") }
            },
            |n, error, wait| told.push((n, error.clone(), wait)),
            |wait| slept.push(wait),
        );
        assert_eq!(value, "opened");
        assert_eq!(tries, 4);
        assert_eq!(slept, [2, 4, 8].map(Duration::from_secs));
        assert_eq!(told[0], (1, "not ready 1".to_string(), Duration::from_secs(2)));
        assert_eq!(told.len(), 3);
    }

    #[test]
    fn a_first_success_does_not_wait_or_complain() {
        let value = retry_with_backoff(|| Ok::<_, String>(7), |_, _, _| panic!("no failure"), |_| panic!("no wait"));
        assert_eq!(value, 7);
    }

    /// A device thread for the slot tests.
    struct Idle;

    impl crate::worker::DeviceTask for Idle {
        fn tick(&mut self) -> Result<Duration> {
            Ok(Duration::from_secs(60))
        }
    }

    #[test]
    fn a_device_whose_thread_panicked_is_forgotten_and_opened_again_on_a_later_pass() {
        let path = |p: &str| CString::new(p).unwrap();
        let mut open = vec![
            (path("/dev/hidraw1"), Worker::spawn("test-slot-ok", Idle), "fine"),
            (path("/dev/hidraw2"), Worker::spawn("test-slot-panic", Idle), "panicked"),
            (path("/dev/hidraw3"), Worker::spawn("test-slot-gone", Idle), "unplugged"),
        ];
        let answer = open[1].1.call(|_| -> Result<()> { panic!("a short answer") });
        assert!(matches!(answer, Err(Error::NotConnected)));
        let end = std::time::Instant::now() + Duration::from_secs(3);
        while open[1].1.is_alive() && std::time::Instant::now() < end {
            thread::sleep(Duration::from_millis(5));
        }
        let present = |p: &CStr| p.to_bytes() != b"/dev/hidraw3";
        let gone = forget_closed(&mut open, present);
        assert_eq!(gone, ["panicked", "unplugged"]);
        assert_eq!(open.iter().map(|(_, _, info)| *info).collect::<Vec<_>>(), ["fine"]);
        // The panicked device's node is still there: nothing keeps it from being opened on the next pass.
        assert!(!open.iter().any(|(p, _, _)| p.as_c_str() == c"/dev/hidraw2"));
        assert!(forget_closed(&mut open, present).is_empty(), "nothing else to forget");
    }

    #[test]
    fn a_serial_number_is_kept_hashed_and_only_when_it_tells_units_apart() {
        let a = unit_serial(0x1532, 0x0084, Some("PM2023A1B2C3"));
        // The first 16 hex digits of the SHA-256 of "perihub-unit:1532:0084:PM2023A1B2C3", never the serial itself.
        assert_eq!(a.as_deref(), Some("7aae022555524a4b"));
        assert_eq!(unit_serial(0x1532, 0x0084, Some(" PM2023A1B2C3 ")), a);
        assert_ne!(unit_serial(0x1532, 0x0084, Some("PM2023A1B2C4")), a, "another unit");
        assert_ne!(unit_serial(0x1532, 0x0085, Some("PM2023A1B2C3")), a, "the same serial on another model");
        for none in [None, Some(""), Some("   "), Some("A1B"), Some("000000000000"), Some("1111"), Some(" FFFF ")] {
            assert_eq!(unit_serial(0x1532, 0x0084, none), None, "{none:?}");
        }
    }

    #[test]
    fn sha256_gives_the_digests_of_its_standard() {
        let hex = |d: [u8; 32]| d.iter().map(|b| format!("{b:02x}")).collect::<String>();
        assert_eq!(hex(sha256(b"")), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(hex(sha256(b"abc")), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        // Two blocks, and a length that leaves no room for the padding in the first.
        assert_eq!(
            hex(sha256(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq")),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
        assert_eq!(hex(sha256(&[b'a'; 1000])), "41edece42d63e8d9bf515a9ba6932e1c20cbc9f5a5d134645adb5db1b9737ea3");
    }

    #[test]
    fn the_serial_numbers_of_closed_devices_are_forgotten() {
        let mut slots = Slots::default();
        let open = Worker::spawn("test-serial-open", Idle);
        slots.keep_serial(open.id(), Some("aaaa".into()));
        // Not held in a slot: forgotten at the next device opened.
        slots.keep_serial(open.id() + 1000, None);
        assert!(slots.serials.is_empty());
        slots.keep_serial(open.id(), Some("aaaa".into()));
        assert_eq!(slots.serials.get(&open.id()).map(String::as_str), Some("aaaa"));
    }

    #[test]
    fn a_panic_in_one_step_is_skipped_and_the_next_steps_still_run() {
        assert!(!guarded("test", || panic!("a probe went wrong")));
        assert!(guarded("test", || true));
    }

    #[test]
    fn the_slots_stay_usable_after_a_panic_with_them_held() {
        let slots = Arc::new(Mutex::new(Slots::default()));
        let held = slots.clone();
        assert!(!guarded("test", move || {
            let mut slots = held.lock_recover();
            slots.scanned = true;
            panic!("a probe went wrong while holding the slots");
        }));
        assert!(slots.lock().is_err(), "the panic poisoned the lock");
        assert!(slots.lock_recover().scanned);
    }

    #[test]
    fn corsair_background_release_updates_cached_status_and_reports_change() {
        #[derive(Clone)]
        struct FakeBragiState {
            dpi_x: u16,
            dpi_y: u16,
            polling_code: u8,
            sent: Vec<Vec<u8>>,
        }
        #[derive(Clone)]
        struct FakeBragi(Arc<Mutex<FakeBragiState>>);
        impl Default for FakeBragi {
            fn default() -> Self {
                Self(Arc::new(Mutex::new(FakeBragiState {
                    dpi_x: 1200,
                    dpi_y: 1200,
                    polling_code: 4,
                    sent: Vec::new(),
                })))
            }
        }
        impl crate::hidpp::Transport for FakeBragi {
            fn write(&self, data: &[u8]) -> Result<()> {
                self.0.lock().unwrap().sent.push(data[1..].to_vec());
                Ok(())
            }
            fn read_timeout(&self, buf: &mut [u8], _millis: i32) -> Result<usize> {
                let mut st = self.0.lock().unwrap();
                let last = st.sent.last().unwrap().clone();
                buf.fill(0);
                buf[1] = last[1];
                match last[1] {
                    0x02 => {
                        let value: [u8; 4] = match last[2] {
                            0x03 => [1, 0, 0, 0],
                            0x01 => [st.polling_code, 0, 0, 0],
                            0x21 => {
                                let [lo, hi] = st.dpi_x.to_le_bytes();
                                [lo, hi, 0, 0]
                            }
                            0x22 => {
                                let [lo, hi] = st.dpi_y.to_le_bytes();
                                [lo, hi, 0, 0]
                            }
                            _ => [5, 6, 25, 0],
                        };
                        buf[3..7].copy_from_slice(&value);
                    }
                    0x01 => {
                        let val = u16::from_le_bytes([last[4], last[5]]);
                        match last[2] {
                            0x01 => st.polling_code = last[4],
                            0x21 => st.dpi_x = val,
                            0x22 => st.dpi_y = val,
                            _ => {}
                        }
                    }
                    _ => {}
                }
                Ok(64)
            }
        }
        let model = corsair::models::find(0x1BF1).unwrap();
        let task = CorsairTask::open(BragiDevice::new(FakeBragi::default(), model.packet), model).unwrap();
        let info = task.info();
        let worker = Worker::spawn("perihub-corsair-test", task);
        let mut slots = Slots::default();
        slots.corsair.push((CString::new("corsair-m75").unwrap(), worker.clone(), info));
        let manager = Manager::with_slots_for_test(slots);

        let blue = crate::color::Rgb { r: 0, g: 0, b: 255 };
        let on = worker.call(move |m| m.set_lighting(blue)).unwrap();
        manager.corsair_changed(&on);
        assert_eq!(manager.status().corsair[0].lighting, Some(blue));
        assert!(!manager.sync_corsair_status(), "still active: no status change");

        // Confirmation timeout runs inside the worker thread's tick() and switches back to hardware mode.
        worker
            .call(|m| {
                m.expire_confirmation_for_test();
                Ok(())
            })
            .unwrap();
        // Before polling syncs, the cached status still reports blue (issue #519).
        assert_eq!(manager.status().corsair[0].lighting, Some(blue));
        assert!(manager.sync_corsair_status(), "background release must be reported as a status change");
        assert_eq!(manager.status().corsair[0].lighting, None);
        assert!(!manager.sync_corsair_status(), "already synced: no second change");

        // Confirmed lighting stays on across syncs.
        let on = worker.call(move |m| m.set_lighting(blue)).unwrap();
        manager.corsair_changed(&on);
        assert!(worker.call(|m| Ok(m.keep_lighting())).unwrap());
        assert!(!manager.sync_corsair_status());
        assert_eq!(manager.status().corsair[0].lighting, Some(blue));

        // Background DPI auto-undo updates cached dpi/on_trial/trial_setting and reports change.
        let dpi_on = worker.call(|m| m.set_dpi(2400)).unwrap();
        manager.corsair_changed(&dpi_on);
        assert_eq!(manager.status().corsair[0].dpi, Some(2400));
        assert!(manager.status().corsair[0].on_trial);
        assert_eq!(manager.status().corsair[0].trial_setting, Some(corsair::device::TrialSetting::Dpi));
        worker
            .call(|m| {
                m.expire_undo_for_test();
                Ok(())
            })
            .unwrap();
        assert!(manager.sync_corsair_status(), "background DPI undo must be reported as a status change");
        assert_eq!(manager.status().corsair[0].dpi, Some(1200));
        assert!(!manager.status().corsair[0].on_trial);
        assert_eq!(manager.status().corsair[0].trial_setting, None);
        assert!(!manager.sync_corsair_status(), "already synced after DPI undo");

        // Background polling rate auto-undo updates cached polling_hz/on_trial/trial_setting and reports change.
        let poll_on = worker.call(|m| m.set_polling_rate(500)).unwrap();
        manager.corsair_changed(&poll_on);
        assert_eq!(manager.status().corsair[0].polling_hz, Some(500));
        assert!(manager.status().corsair[0].on_trial);
        assert_eq!(manager.status().corsair[0].trial_setting, Some(corsair::device::TrialSetting::PollingRate));
        worker
            .call(|m| {
                m.expire_undo_for_test();
                Ok(())
            })
            .unwrap();
        assert!(manager.sync_corsair_status(), "background polling undo must be reported as a status change");
        assert_eq!(manager.status().corsair[0].polling_hz, Some(1000));
        assert!(!manager.status().corsair[0].on_trial);
        assert_eq!(manager.status().corsair[0].trial_setting, None);
        assert!(!manager.sync_corsair_status(), "already synced after polling undo");

        let _ = worker.call(|m| m.close());
    }

    #[test]
    fn dynamically_discovered_direct_devices_are_removed_from_report_devices_without_affecting_others() {
        let make_report_dev = |vendor_id: u16, product_id: u16, product: &str| ReportDevice {
            vendor_id,
            product_id,
            manufacturer: Some("Logitech".into()),
            product: Some(product.into()),
            bus: "USB",
            collections: Vec::new(),
            release: None,
            usb_interfaces: None,
            descriptors: Vec::new(),
            feature_reports: None,
        };
        let mut report = vec![
            make_report_dev(LOGITECH, 0xC399, "Dynamic Keyboard"),
            make_report_dev(LOGITECH, 0xB099, "Dynamic BT Mouse"),
            make_report_dev(LOGITECH, 0xC077, "USB Optical Mouse"),
            make_report_dev(0x1234, 0xC399, "Same PID Other Vendor"),
        ];
        let direct_report = |product_id: u16, direct: bool| ReceiverReport {
            product_id,
            name: "USB cable",
            collections: Vec::new(),
            bolt: false,
            unifying: false,
            reachable: true,
            denied: false,
            slots: Vec::new(),
            open_slots: Vec::new(),
            unsupported: Vec::new(),
            unopened: Vec::new(),
            direct,
            descriptors: Vec::new(),
        };
        let receivers = vec![
            direct_report(0xC399, true),
            direct_report(0xB099, true),
            // A non-direct receiver entry never suppresses an unknown device id.
            direct_report(0xC077, false),
        ];
        filter_direct_from_report_devices(&mut report, &receivers);
        let kept: Vec<(u16, u16)> = report.iter().map(|d| (d.vendor_id, d.product_id)).collect();
        assert_eq!(kept, [(LOGITECH, 0xC077), (0x1234, 0xC399)]);
    }

    #[test]
    fn transient_corsair_open_errors_retry_before_marking_path_failed() {
        let path = CString::new("corsair-usb-reconnect").unwrap();
        let mut slots = Slots::default();
        let busy = Error::Hid(hidapi::HidError::HidApiError { message: "device busy".into() });
        let silent = Error::Protocol("the device did not answer (firmware: timeout)".into());
        assert!(is_transient_corsair_open_error(&Error::Timeout));
        assert!(is_transient_corsair_open_error(&busy));
        assert!(is_transient_corsair_open_error(&silent));
        assert!(!is_transient_corsair_open_error(&Error::Invalid("bad".into())));

        // First CORSAIR_OPEN_RETRIES - 1 transient failures cool down instead of entering corsair_failed.
        for attempt in 1..CORSAIR_OPEN_RETRIES {
            assert!(!slots.record_corsair_open_failure(path.clone(), "M75", Error::Timeout));
            assert!(slots.corsair_failed.is_empty(), "attempt {attempt} must not permanently fail");
            assert!(!slots.corsair_ready_to_open(&path), "cooling down right after attempt {attempt}");
            slots.corsair_open_retries.get_mut(&path).unwrap().0 = Instant::now() - CORSAIR_OPEN_RETRY;
            assert!(slots.corsair_ready_to_open(&path), "ready again after CORSAIR_OPEN_RETRY");
        }
        // Exhausting CORSAIR_OPEN_RETRIES moves the path into corsair_failed and reports the error.
        assert!(slots.record_corsair_open_failure(path.clone(), "M75", silent));
        assert_eq!(slots.corsair_failed, std::slice::from_ref(&path));
        assert!(!slots.corsair_ready_to_open(&path));
        assert!(slots.corsair_error.as_deref().unwrap().contains("did not answer"));

        // Non-transient errors still fail immediately.
        let other = CString::new("corsair-invalid").unwrap();
        assert!(slots.record_corsair_open_failure(other.clone(), "M75", Error::Invalid("bad".into())));
        assert!(slots.corsair_failed.contains(&other));
    }
}
