//! LIGHTSPEED, Logi Bolt, Unifying and Nano receivers. A wireless mouse is reached through the receiver,
//! with the receiver's slot (1–6) as the HID++ device index.
//!
//! PeriHub only talks to the mice behind a receiver, with the same rules as for a mouse on a
//! cable. It never sends the receiver's own commands (HID++ 1.0 registers), which also pair and
//! unpair devices. Receiver ids: Linux's hid-logitech-dj and Solaar (ids only, no code).

use std::collections::HashMap;
use std::ffi::{CStr, CString};
use std::ops::RangeInclusive;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError, Weak};
use std::time::{Duration, Instant};

use serde::Serialize;

use super::lighting::Lighting;
use super::{
    Battery, DpiCapabilities, FeatureEntry, FirmwareEntity, HIDPP10_ERROR, HidppDevice, LedZone, OnboardInfo,
    PointerInfo, REPORT_LONG, REPORT_SHORT, SHORT_LEN, SOFTWARE_ID, ScrollingInfo, Transport, feature,
    unreachable_code,
};
use crate::error::{Error, Result};

pub const RECEIVERS: &[u16] = &[
    0xC539,
    0xC53A,
    0xC53D,
    0xC53F,
    0xC541,
    0xC543,
    0xC545,
    0xC547,
    0xC54D,
    BOLT,
    UNIFYING[0],
    UNIFYING[1],
    NANO,
    NANO_2,
];

/// Unifying receivers, for the MX, M and K mice and keyboards (ids from Linux's hid-logitech-dj).
/// On Linux their HID++ interface also carries what is typed on the keyboards paired with them
/// (hid-logitech-dj puts them in DJ mode), so PeriHub's udev rule does not open it: see
/// `packaging/linux/70-perihub.rules`, and the optional `73-perihub-unifying.rules`.
pub const UNIFYING: [u16; 2] = [0xC52B, 0xC532];

/// The Logi Bolt receiver, for the MX and other office mice and keyboards. The devices behind it are read
/// by their features (see [`UnsupportedDevice`] and `crate::logitech`): issues #17 and #179.
pub const BOLT: u16 = 0xC548;

/// The Nano receiver sold with office mice such as the M325 (issues #425, #426 and #428): HID++ on interface 1,
/// not 2 (Solaar's receiver table and the collections of the reports), and Linux's hid-logitech-dj drives it as
/// a receiver for a mouse only, so no keyboard's typing shares its node. PeriHub only reads what is paired with
/// it (see [`reads_only`]).
pub const NANO: u16 = 0xC52F;

/// The other HID++ Nano receiver, sold with office mice such as the M220 and with keyboard and mouse sets: HID++ on
/// interface 1 like [`NANO`], two slots (Solaar's receiver table, `NANO_RECEIVER_C534`). Linux's hid-logitech-dj
/// drives it as a HID++ receiver that may carry a keyboard ("Nano (non DJ) receiver"); the kernel log of Ubuntu bug
/// 2151217 shows a paired keyboard typing through interface 1. So PeriHub's udev rule does not open it (see
/// [`closed_on_linux`]): it is read where the system lets PeriHub open it, such as on Windows. Only read, like
/// [`NANO`]. The M220 behind it has wireless id 0x4091 (same bug) and names itself "Wireless Mouse".
pub const NANO_2: u16 = 0xC534;

/// Slots a receiver can have. LIGHTSPEED receivers use the first one or two.
pub const SLOTS: RangeInclusive<u8> = 1..=6;

/// The receiver answers at once, also for a mouse that is asleep.
const PING_TIMEOUT: Duration = Duration::from_millis(300);

/// One turn at a time on a receiver: every request PeriHub sends through it holds this from the write until its
/// answer comes or its time is up. The mouse's thread, the threads of other devices on the same receiver and the
/// detection's ping each open their own connection to the receiver, and without it their requests went out
/// over each other: every few seconds the detection pinged the slot of the open mouse while a profile switch
/// was on its way to it (issue #124).
pub type Bus = Arc<Mutex<()>>;

/// The bus of the receiver whose long HID++ collection is at `path`: the same one for every connection PeriHub
/// opens to that receiver while one of them is open.
pub fn bus(path: &CStr) -> Bus {
    static BUSES: LazyLock<Mutex<HashMap<CString, Weak<Mutex<()>>>>> = LazyLock::new(Default::default);
    let mut buses = BUSES.lock().unwrap_or_else(PoisonError::into_inner);
    buses.retain(|_, bus| bus.strong_count() > 0);
    if let Some(bus) = buses.get(path).and_then(Weak::upgrade) {
        return bus;
    }
    let bus = Bus::default();
    buses.insert(path.to_owned(), Arc::downgrade(&bus));
    bus
}

/// Waits for the bus: a thread that panicked while holding it left nothing half sent that matters here.
pub fn take_turn(bus: &Bus) -> MutexGuard<'_, ()> {
    bus.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn is_receiver(product_id: u16) -> bool {
    RECEIVERS.contains(&product_id)
}

pub fn is_unifying(product_id: u16) -> bool {
    UNIFYING.contains(&product_id)
}

/// The USB interface of the receiver's HID++ collections.
pub fn hidpp_interface(product_id: u16) -> u8 {
    if is_nano(product_id) { 1 } else { 2 }
}

/// Nothing is changed on a device behind this receiver, whatever features it lists.
pub fn reads_only(product_id: u16) -> bool {
    is_nano(product_id)
}

/// A Nano receiver ([`NANO`] or [`NANO_2`]).
pub fn is_nano(product_id: u16) -> bool {
    product_id == NANO || product_id == NANO_2
}

/// PeriHub's udev rule leaves it closed on Linux on purpose: a keyboard's typing may come through its HID++
/// interface ([`UNIFYING`], [`NANO_2`]).
pub fn closed_on_linux(product_id: u16) -> bool {
    is_unifying(product_id) || product_id == NANO_2
}

/// What the receiver is called in messages and test reports.
pub fn name(product_id: u16) -> &'static str {
    if product_id == BOLT {
        "Logi Bolt receiver"
    } else if is_nano(product_id) {
        "Nano receiver"
    } else if is_unifying(product_id) {
        "Unifying receiver"
    } else {
        "LIGHTSPEED receiver"
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Presence {
    /// A HID++ 2.0 device answers.
    Online,
    /// A device is paired in the slot but turned off or asleep.
    Asleep,
    /// Nothing usable in the slot: no device, or a HID++ 1.0 one.
    Empty,
}

/// How long each of a receiver's two collections is read in turn, on Windows.
const SLICE_MS: i32 = 10;

/// Asks the device in `slot` for its HID++ version, which only reads. The request is a short
/// report, which the receiver answers for every slot: on Windows `channel` must be the
/// receiver's short HID++ collection, and `long` its long one. The receiver's errors come back
/// on the short collection, the device's answer as a long report on the long one (issue #4):
/// both are read. On Linux both are the same hidraw node, and `long` is `None`.
pub fn ping(channel: &dyn Transport, long: Option<&dyn Transport>, slot: u8) -> Result<Presence> {
    ping_answer(channel, long, slot)?.0.ok_or(Error::Timeout)
}

/// [`ping`], with what the slot answered, for test reports: the device's HID++ version, or the
/// receiver's HID++ 1.0 error code, and on Windows the collection it came on. `None` when nothing
/// answered in time; the text then lists the other reports that came for the slot, if any.
pub fn ping_answer(
    channel: &dyn Transport,
    long: Option<&dyn Transport>,
    slot: u8,
) -> Result<(Option<Presence>, String)> {
    const MARK: u8 = 0x5A;
    let address = (1 << 4) | SOFTWARE_ID;
    let mut request = [0u8; SHORT_LEN];
    request[..4].copy_from_slice(&[REPORT_SHORT, slot, 0, address]);
    request[6] = MARK;
    channel.write(&request)?;

    let mut channels: Vec<(&dyn Transport, &str)> = vec![(channel, "short collection")];
    channels.extend(long.map(|l| (l, "long collection")));
    let split = channels.len() > 1;
    let deadline = Instant::now() + PING_TIMEOUT;
    let mut buf = [0u8; 64];
    let mut others: Vec<String> = Vec::new();
    loop {
        for &(dev, label) in &channels {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                let text = if others.is_empty() {
                    "no answer".to_string()
                } else {
                    format!("no answer (other reports: {})", others.join(", "))
                };
                return Ok((None, text));
            }
            let mut wait = remaining.as_millis().max(1) as i32;
            if split {
                wait = wait.min(SLICE_MS);
            }
            let n = dev.read_timeout(&mut buf, wait)?;
            if n < SHORT_LEN || !(buf[0] == REPORT_SHORT || buf[0] == REPORT_LONG) || buf[1] != slot {
                continue;
            }
            let from = |text: String| if split { format!("{text} ({label})") } else { text };
            if buf[2] == 0 && buf[3] == address && buf[6] == MARK {
                let presence = if buf[4] >= 2 { Presence::Online } else { Presence::Empty };
                return Ok((Some(presence), from(format!("HID++ {}.{}", buf[4], buf[5]))));
            }
            if buf[0] == REPORT_SHORT && buf[2] == HIDPP10_ERROR && buf[3] == 0 && buf[4] == address {
                // 0x08 is an empty slot, 0x01 a HID++ 1.0 device.
                let asleep = unreachable_code(buf[5]) && buf[5] != 0x08;
                let presence = if asleep { Presence::Asleep } else { Presence::Empty };
                return Ok((Some(presence), from(format!("HID++ 1.0 error {:#04x}", buf[5]))));
            }
            // Something else for this slot: its first bytes say what, for the test report.
            if others.len() < 3 {
                others.push(from(crate::peripheral::hex(&buf[..n.min(7)])));
            }
        }
    }
}

/// A device in a receiver's slot that PeriHub does not support yet: what it is and what it can do,
/// as far as it can be read without changing anything. Its page shows it, and its test report
/// carries it. Only what does not change while the device is in use is read here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UnsupportedDevice {
    pub slot: u8,
    pub name: Option<String>,
    /// What kind of device it is (0x0005 function 2): see [`HidppDevice::device_type`].
    pub kind: Option<u8>,
    /// HID++ version, such as "4.5".
    pub protocol: String,
    /// The id it reports through a LIGHTSPEED receiver, if it lists one.
    pub wireless_id: Option<u16>,
    /// Its unit id (0x0003 function 0, bytes 1 to 4), which tells two devices of the same model
    /// apart: the key its settings are saved under on this PC. Never shown or reported.
    #[serde(skip)]
    pub unit_id: Option<[u8; 4]>,
    /// 0x0003 function 0 as read, in hex: entity count, unit id, transport bits and product ids.
    /// The unit id identifies the single device, so it is left out ("xx"): the report is public.
    pub device_info: Option<String>,
    pub firmware: Vec<String>,
    pub features: Vec<FeatureEntry>,
    /// The DPI it accepts (0x2201), if it has that feature.
    pub dpi: Option<DpiCapabilities>,
    /// The DPI it accepts on the X axis (0x2202), if it has that feature instead of 0x2201.
    pub dpi_extended: Option<DpiCapabilities>,
    /// The polling rates it offers, in milliseconds (0x8060), if it has that feature.
    pub report_rates_ms: Vec<u8>,
    /// The polling rates it offers on this connection, in Hz (0x8061), if it has that feature.
    pub report_rates_hz: Vec<u16>,
    /// Its onboard profile memory (0x8100), if it has one.
    pub onboard: Option<OnboardInfo>,
    /// Its lighting (0x8040, 0x8071, 0x8081, 0x4540), if it has one of those features.
    pub lighting: Option<Lighting>,
    /// The zones of the older lighting feature (0x8070) and the effects each offers, if it has it.
    pub led_zones: Vec<LedZone>,
    /// The sensor resolution of an older office mouse (0x2200), if it has that feature.
    pub pointer: Option<PointerInfo>,
    /// What its scroll wheel is made of (0x2100), if it has that feature. Read for a test report only (see
    /// [`Self::read_recorded`]).
    pub scrolling: Option<ScrollingInfo>,
    /// Its battery when it was read, if it has a battery feature.
    pub battery: Option<Battery>,
    /// The battery feature's reply as it came, such as "1004: 50 04 00 00", to check what it means.
    pub battery_reply: Option<String>,
    /// PeriHub only reads it, whatever features it has: a device on its own USB connection that
    /// nobody has tested yet (see [`super::direct`]), or one behind a receiver PeriHub only reads
    /// (see [`reads_only`]). No DPI change and no driving of its lights.
    pub read_only: bool,
    /// What could not be read.
    pub read_errors: Vec<String>,
    /// A keyboard's layout code (0x4540), if it has that feature.
    pub layout: Option<crate::kblayout::DeviceLayout>,
    /// The computers it can switch between (Easy-Switch, 0x1814), if it has that feature.
    pub easy_switch: Option<super::keyboard_state::EasySwitch>,
    /// Its backlight (0x1982), if it has that feature.
    pub backlight: Option<super::keyboard_state::Backlight>,
    /// Every request and answer of the reading, in full, as a transcript (`crate::replay`) in
    /// JSON, for test reports: set by whoever knows the receiver's USB ids. The unit id is left out.
    pub transcript: String,
}

fn logitech_name(name: &str) -> String {
    let trimmed = name.trim_start();
    let lower = trimmed.to_ascii_lowercase();
    if lower == "logitech" || lower.starts_with("logitech ") { trimmed.to_owned() } else { format!("Logitech {name}") }
}

impl UnsupportedDevice {
    /// [`Self::read`], with the transcript of every request and answer since `dev` was opened, for
    /// the test report. `receiver_id`: the receiver's USB product id.
    pub fn read_recorded(dev: &mut HidppDevice, slot: u8, receiver_id: u16) -> Result<Self> {
        let mut device = Self::read(dev, slot)?;
        device.read_only = reads_only(receiver_id);
        // Asked here and not in [`Self::read`]: no report has recorded an answer to 0x2100 yet, so the replay of
        // the M325's report (issue #428), which plays `read`, has nothing to answer it with.
        if device.features.iter().any(|f| f.id == feature::VERTICAL_SCROLLING) {
            match dev.scrolling_info() {
                Ok(scrolling) => device.scrolling = Some(scrolling),
                Err(Error::Unreachable) => return Err(Error::Unreachable),
                Err(error) => device.read_errors.push(format!("vertical scrolling (0x2100): {error}")),
            }
        }
        let ids = crate::replay::Device {
            vendor_id: "046d".into(),
            product_id: format!("{receiver_id:04x}"),
            name: format!("{} through a {}", logitech_name(&device.label()), name(receiver_id)),
        };
        device.transcript = dev.transcript(ids, crate::replay::Family::HidppReceiver).to_json();
        Ok(device)
    }

    /// Reads the device in `slot` with read commands only. A device that falls asleep meanwhile
    /// gives [`Error::Unreachable`], to be read again when it wakes up.
    pub fn read(dev: &mut HidppDevice, slot: u8) -> Result<Self> {
        let (major, minor) = dev.protocol_version()?;
        let mut device = Self {
            slot,
            name: None,
            kind: None,
            protocol: format!("{major}.{minor}"),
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
            led_zones: Vec::new(),
            pointer: None,
            scrolling: None,
            battery: None,
            battery_reply: None,
            read_only: false,
            read_errors: Vec::new(),
            layout: None,
            easy_switch: None,
            backlight: None,
            transcript: String::new(),
        };
        let mut failed = |what: &str, error: Error| match error {
            Error::Unreachable => Err(Error::Unreachable),
            error => {
                device.read_errors.push(format!("{what}: {error}"));
                Ok(())
            }
        };
        match dev.device_name() {
            Ok(name) => device.name = Some(name),
            Err(error) => failed("name", error)?,
        }
        match dev.device_info() {
            Ok(info) => {
                let bytes = info.iter().enumerate();
                let hex = bytes.map(|(i, b)| if (1..5).contains(&i) { "xx".into() } else { format!("{b:02x}") });
                device.device_info = Some(hex.collect::<Vec<_>>().join(" "));
                device.wireless_id = super::wireless_id_from_device_info(&info);
                device.unit_id = super::unit_id_from_device_info(&info);
            }
            Err(error) => failed("device info", error)?,
        }
        match dev.firmware() {
            Ok(firmware) => device.firmware = firmware.iter().map(FirmwareEntity::label).collect(),
            Err(error) => failed("firmware", error)?,
        }
        match dev.feature_table() {
            Ok(features) => device.features = features,
            Err(error) => failed("features", error)?,
        }
        let has = |id: u16| device.features.iter().any(|f| f.id == id);
        let (kind, dpi, rates, onboard, led_zones) = (
            has(feature::DEVICE_NAME),
            has(feature::ADJUSTABLE_DPI),
            has(feature::REPORT_RATE),
            has(feature::ONBOARD_PROFILES),
            has(feature::COLOR_LED_EFFECTS),
        );
        let (dpi_extended, rates_extended) = (has(feature::EXTENDED_DPI), has(feature::EXTENDED_REPORT_RATE));
        if kind {
            match dev.device_type() {
                Ok(kind) => device.kind = Some(kind),
                Err(error) => failed("type", error)?,
            }
        }
        if dpi {
            match dev.dpi_capabilities(0) {
                Ok(dpi) => device.dpi = Some(dpi),
                Err(error) => failed("DPI", error)?,
            }
        }
        if dpi_extended {
            match dev.extended_dpi(0) {
                Ok(dpi) => device.dpi_extended = Some(dpi.x),
                Err(error) => failed("DPI (0x2202)", error)?,
            }
        }
        if rates_extended {
            let wireless = dev.is_behind_receiver() || dev.is_over_bluetooth();
            match dev.extended_report_rates(wireless) {
                Ok((rates, _)) => device.report_rates_hz = rates,
                Err(error) => failed("polling rates (0x8061)", error)?,
            }
        }
        if rates {
            match dev.report_rates() {
                Ok(rates) => device.report_rates_ms = rates,
                Err(error) => failed("polling rates", error)?,
            }
        }
        if onboard {
            match dev.onboard_info() {
                Ok(info) => device.onboard = Some(info),
                Err(error) => failed("onboard memory", error)?,
            }
        }
        if led_zones {
            match dev.led_zones() {
                Ok(zones) => device.led_zones = zones,
                Err(error) => failed("LED zones", error)?,
            }
        }
        if has(feature::MOUSE_POINTER) {
            match dev.pointer_info() {
                Ok(pointer) => device.pointer = Some(pointer),
                Err(error) => failed("pointer (0x2200)", error)?,
            }
        }
        match dev.battery_reading() {
            Ok(Some((id, reply, battery))) => {
                device.battery = battery;
                device.battery_reply = Some(format!("{id:04x}: {}", crate::peripheral::hex(&reply[..4])));
            }
            Ok(None) => {}
            Err(error) => failed("battery", error)?,
        }
        if has(feature::KEYBOARD_LAYOUT) {
            match dev.keyboard_layout_code() {
                Ok(code) => device.layout = Some(crate::kblayout::logitech(code)),
                Err(error) => failed("keyboard layout (0x4540)", error)?,
            }
        }
        if has(feature::CHANGE_HOST) {
            match dev.easy_switch() {
                Ok(hosts) => device.easy_switch = Some(hosts),
                Err(error) => failed("Easy-Switch (0x1814)", error)?,
            }
        }
        if let Some(entry) = device.features.iter().find(|f| f.id == feature::BACKLIGHT2) {
            match dev.backlight(entry.version) {
                Ok(backlight) => device.backlight = Some(backlight),
                Err(error) => failed("backlight (0x1982)", error)?,
            }
        }
        let lighting =
            [feature::BRIGHTNESS_CONTROL, feature::RGB_EFFECTS, feature::PER_KEY_LIGHTING_V2, feature::KEYBOARD_LAYOUT];
        if lighting.iter().any(|&id| has(id)) {
            let ids: Vec<u16> = device.features.iter().map(|f| f.id).collect();
            device.lighting = Some(Lighting::read(dev, |id| ids.contains(&id))?);
        }
        Ok(device)
    }

    /// The key its settings are saved under: its unit id, or else its name and wireless id.
    pub fn settings_key(&self) -> String {
        match self.unit_id {
            Some(unit) => format!("unit-{}", unit.iter().map(|b| format!("{b:02x}")).collect::<String>()),
            None => format!("name-{}-{:04x}", self.name.as_deref().unwrap_or("device"), self.wireless_id.unwrap_or(0)),
        }
    }

    /// The device in a sentence, such as "MX Master 3S (b034)".
    pub fn label(&self) -> String {
        let name = self.name.clone().unwrap_or_else(|| "a device".into());
        match self.wireless_id {
            Some(id) => format!("{name} ({id:04x})"),
            None => name,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{FakeDevice, receiver_error, reply};
    use super::*;

    /// A receiver with an online mouse in slot 1 and one asleep in slot 2.
    fn receiver() -> FakeDevice {
        FakeDevice::new(|request| match request[1] {
            1 => vec![reply(request, &[4, 2, request[6]])],
            2 => vec![receiver_error(request, 0x09)],
            _ => vec![receiver_error(request, 0x08)],
        })
    }

    #[test]
    fn ping_tells_online_asleep_and_empty_slots_apart() {
        let receiver = receiver();
        assert_eq!(ping(&receiver, None, 1).unwrap(), Presence::Online);
        assert_eq!(ping(&receiver, None, 2).unwrap(), Presence::Asleep);
        assert_eq!(ping(&receiver, None, 3).unwrap(), Presence::Empty);
        assert_eq!(ping_answer(&receiver, None, 1).unwrap().1, "HID++ 4.2");
        assert_eq!(ping_answer(&receiver, None, 2).unwrap().1, "HID++ 1.0 error 0x09");
    }

    /// Reports waiting to be read from a collection.
    type Queue = std::sync::Arc<std::sync::Mutex<std::collections::VecDeque<Vec<u8>>>>;

    /// Sends a report written to the short collection to the queue it is answered on.
    type Route = Box<dyn Fn(&[u8]) + Send>;

    /// One of a receiver's two collections on Windows: `queue` holds what is read from it.
    struct Collection {
        queue: Queue,
        /// Where the reports written here go (the receiver's two queues), or `None` for the long
        /// collection, which the ping never writes to.
        route: Option<Route>,
    }

    impl Transport for Collection {
        fn write(&self, data: &[u8]) -> Result<()> {
            (self.route.as_ref().expect("the ping writes to the short collection"))(data);
            Ok(())
        }

        fn read_timeout(&self, buf: &mut [u8], millis: i32) -> Result<usize> {
            match self.queue.lock().unwrap().pop_front() {
                Some(report) => {
                    buf[..report.len()].copy_from_slice(&report);
                    Ok(report.len())
                }
                None => {
                    std::thread::sleep(Duration::from_millis(millis.clamp(0, 5) as u64));
                    Ok(0)
                }
            }
        }
    }

    /// A receiver as Windows shows it (issue #4): the receiver's errors come on the short
    /// collection, the mouse in slot 1 answers with a long report, which comes on the long one.
    fn split_receiver() -> (Collection, Collection) {
        let short_queue = Queue::default();
        let long_queue = Queue::default();
        let (sq, lq) = (short_queue.clone(), long_queue.clone());
        let route = move |request: &[u8]| match request[1] {
            1 => lq.lock().unwrap().push_back(reply(request, &[4, 2, request[6]])),
            2 => sq.lock().unwrap().push_back(receiver_error(request, 0x09)),
            _ => sq.lock().unwrap().push_back(receiver_error(request, 0x08)),
        };
        (Collection { queue: short_queue, route: Some(Box::new(route)) }, Collection { queue: long_queue, route: None })
    }

    #[test]
    fn ping_reads_the_long_collection_too_when_it_has_its_own_path() {
        let (short, long) = split_receiver();
        assert_eq!(
            ping_answer(&short, Some(&long), 1).unwrap(),
            (Some(Presence::Online), "HID++ 4.2 (long collection)".into())
        );
        assert_eq!(
            ping_answer(&short, Some(&long), 2).unwrap(),
            (Some(Presence::Asleep), "HID++ 1.0 error 0x09 (short collection)".into())
        );
        assert_eq!(ping(&short, Some(&long), 3).unwrap(), Presence::Empty);
        // Read on the short collection alone, as before, the mouse in slot 1 never answers.
        assert_eq!(ping_answer(&short, None, 1).unwrap(), (None, "no answer".into()));
    }

    #[test]
    fn a_ping_without_answer_lists_the_other_reports_for_the_slot() {
        let receiver = FakeDevice::new(|request| {
            let mut other = request.to_vec();
            other[2] = 0x41;
            vec![other]
        });
        let (presence, text) = ping_answer(&receiver, None, 1).unwrap();
        assert_eq!(presence, None);
        assert_eq!(text, "no answer (other reports: 10 01 41 1b 00 00 5a)");
        assert!(matches!(ping(&receiver, None, 1), Err(Error::Timeout)));
    }

    #[test]
    fn ping_only_sends_a_short_hidpp_20_version_request() {
        let receiver = receiver();
        for slot in SLOTS {
            ping(&receiver, None, slot).unwrap();
        }
        for (request, slot) in receiver.written.lock().unwrap().iter().zip(SLOTS) {
            // Short report, the slot, root feature (0), function 1 (version): never a register.
            assert_eq!(request[..4], [REPORT_SHORT, slot, 0, 0x1B]);
            assert_eq!(request.len(), SHORT_LEN);
        }
    }

    /// A device on a Logi Bolt receiver, in slot 2, that lists its product id under Bluetooth Low
    /// Energy only (the id here is made up).
    fn bolt_device() -> FakeDevice {
        use super::super::feature;
        const FEATURES: &[u16] =
            &[feature::ROOT, feature::FEATURE_SET, feature::DEVICE_INFO, feature::DEVICE_NAME, 0x2201];
        const NAME: &[u8] = b"Office mouse with a long name";
        FakeDevice::new(|request| {
            let (index, function, param) = (request[2] as usize, request[3] >> 4, request[4] as usize);
            if request[1] != 2 {
                return vec![receiver_error(request, 0x08)];
            }
            let payload: Vec<u8> = match (FEATURES.get(index).copied(), function) {
                (Some(feature::ROOT), 1) => vec![4, 5, request[6]],
                (Some(feature::ROOT), 0) => {
                    let id = u16::from_be_bytes([request[4], request[5]]);
                    vec![FEATURES.iter().position(|&f| f == id).unwrap_or(0) as u8]
                }
                (Some(feature::FEATURE_SET), 0) => vec![FEATURES.len() as u8 - 1],
                (Some(feature::FEATURE_SET), 1) => {
                    let [high, low] = FEATURES[param].to_be_bytes();
                    vec![high, low, if FEATURES[param] == 0x2201 { 0x40 } else { 0 }, 1]
                }
                (Some(feature::DEVICE_INFO), 0) => vec![1, 0xA1, 0xB2, 0xC3, 0xD4, 0, 0x02, 0x12, 0x34],
                (Some(feature::DEVICE_INFO), 1) => vec![0, b'R', b'B', b'M', 0x12, 0x01, 0x00, 0x08],
                (Some(feature::DEVICE_NAME), 0) => vec![NAME.len() as u8],
                (Some(feature::DEVICE_NAME), 1) => NAME[param..(param + 16).min(NAME.len())].to_vec(),
                // A mouse.
                (Some(feature::DEVICE_NAME), 2) => vec![3],
                // Sensor 0: 200 to 4000 DPI in steps of 50.
                (Some(0x2201), 1) => vec![0, 0x00, 0xC8, 0xE0, 0x32, 0x0F, 0xA0],
                _ => {
                    return vec![vec![
                        REPORT_LONG,
                        2,
                        0xFF,
                        request[2],
                        request[3],
                        0x02,
                        0,
                        0,
                        0,
                        0,
                        0,
                        0,
                        0,
                        0,
                        0,
                        0,
                        0,
                        0,
                        0,
                        0,
                    ]];
                }
            };
            vec![reply(request, &payload)]
        })
    }

    #[test]
    fn bolt_and_unifying_receivers_are_named_apart_from_the_lightspeed_ones() {
        assert!(is_receiver(BOLT));
        assert_eq!(name(BOLT), "Logi Bolt receiver");
        assert_eq!(name(0xC539), "LIGHTSPEED receiver");
        for id in [0xC52B, 0xC532] {
            assert!(is_receiver(id) && is_unifying(id));
            assert_eq!(name(id), "Unifying receiver");
        }
        assert!(!is_unifying(0xC539) && !is_unifying(BOLT));
    }

    #[test]
    fn a_device_behind_the_nano_receiver_is_only_read() {
        use super::super::feature;
        const FEATURES: &[u16] = &[
            feature::ROOT,
            feature::FEATURE_SET,
            feature::DEVICE_NAME,
            feature::MOUSE_POINTER,
            feature::VERTICAL_SCROLLING,
            feature::ADJUSTABLE_DPI,
        ];
        // A mouse with a DPI PeriHub could change behind any other receiver. The values are made up.
        let fake = FakeDevice::new(|request| {
            let (index, function, param) = (request[2] as usize, request[3] >> 4, request[4] as usize);
            let payload: Vec<u8> = match (FEATURES.get(index).copied(), function) {
                (Some(feature::ROOT), 1) => vec![2, 0, request[6]],
                (Some(feature::ROOT), 0) => {
                    let id = u16::from_be_bytes([request[4], request[5]]);
                    vec![FEATURES.iter().position(|&f| f == id).unwrap_or(0) as u8]
                }
                (Some(feature::FEATURE_SET), 0) => vec![FEATURES.len() as u8 - 1],
                (Some(feature::FEATURE_SET), 1) => {
                    let [high, low] = FEATURES[param].to_be_bytes();
                    vec![high, low]
                }
                (Some(feature::DEVICE_NAME), 2) => vec![3],
                (Some(feature::MOUSE_POINTER), 0) => vec![0x04, 0x00, 0x01],
                (Some(feature::VERTICAL_SCROLLING), 0) => vec![0x01, 24, 3],
                (Some(feature::ADJUSTABLE_DPI), 1) => vec![0, 0x00, 0xC8, 0xE0, 0x32, 0x0F, 0xA0],
                _ => vec![0],
            };
            vec![reply(request, &payload)]
        });
        let written = fake.written.clone();
        let mut dev = HidppDevice::behind_receiver(fake, None, 1, true).unwrap();
        let device = UnsupportedDevice::read_recorded(&mut dev, 1, NANO).unwrap();
        assert!(device.read_only);
        assert!(!crate::logitech::dpi_changeable(&device) && !crate::logitech::controls_changeable(&device));
        assert_eq!(device.pointer.as_ref().map(|p| p.dpi), Some(1024));
        let wheel = device.scrolling.as_ref().unwrap();
        assert_eq!((wheel.ratchets_per_turn, wheel.lines_per_step, wheel.reply.as_str()), (24, 3, "01 18 03"));
        // Of 0x2200 (index 3) and 0x2100 (index 4), only function 0.
        for request in written.lock().unwrap().iter() {
            assert!(!matches!(request[2], 3 | 4) || request[3] >> 4 == 0, "{request:?}");
        }
        assert_eq!((name(NANO), hidpp_interface(NANO), hidpp_interface(BOLT)), ("Nano receiver", 1, 2));
        assert!(is_receiver(NANO) && !is_unifying(NANO) && !reads_only(0xC539));
    }

    #[test]
    fn the_second_nano_receiver_is_only_read_and_closed_on_linux() {
        assert!(is_receiver(NANO_2) && reads_only(NANO_2) && !is_unifying(NANO_2));
        assert_eq!((name(NANO_2), hidpp_interface(NANO_2)), ("Nano receiver", 1));
        assert!(
            closed_on_linux(NANO_2) && closed_on_linux(UNIFYING[0]) && !closed_on_linux(NANO) && !closed_on_linux(BOLT)
        );
    }

    #[test]
    fn the_m220_behind_the_second_nano_receiver_is_only_read_and_named_by_its_wireless_id() {
        use super::super::feature;
        // From Ubuntu bug 2151217: wireless id 4091, HID++ 4.5, in slot 2 of a c534, named "Wireless Mouse" (the
        // kernel adds "Logitech "). Its features and unit id are not known: the ones here are made up.
        const FEATURES: &[u16] = &[feature::ROOT, feature::FEATURE_SET, feature::DEVICE_INFO, feature::DEVICE_NAME];
        const NAME: &[u8] = b"Wireless Mouse";
        let fake = FakeDevice::new(|request| {
            let (index, function, param) = (request[2] as usize, request[3] >> 4, request[4] as usize);
            if request[1] != 2 {
                return vec![receiver_error(request, 0x08)];
            }
            let payload: Vec<u8> = match (FEATURES.get(index).copied(), function) {
                (Some(feature::ROOT), 1) => vec![4, 5, request[6]],
                (Some(feature::ROOT), 0) => {
                    let id = u16::from_be_bytes([request[4], request[5]]);
                    vec![FEATURES.iter().position(|&f| f == id).unwrap_or(0) as u8]
                }
                (Some(feature::FEATURE_SET), 0) => vec![FEATURES.len() as u8 - 1],
                (Some(feature::FEATURE_SET), 1) => {
                    let [high, low] = FEATURES[param].to_be_bytes();
                    vec![high, low]
                }
                // Behind a receiver only (transport bit 2): its wireless id.
                (Some(feature::DEVICE_INFO), 0) => vec![1, 0x11, 0x22, 0x33, 0x44, 0, 0x04, 0x40, 0x91],
                (Some(feature::DEVICE_NAME), 0) => vec![NAME.len() as u8],
                (Some(feature::DEVICE_NAME), 1) => NAME[param..(param + 16).min(NAME.len())].to_vec(),
                (Some(feature::DEVICE_NAME), 2) => vec![3],
                _ => vec![0],
            };
            vec![reply(request, &payload)]
        });
        let written = fake.written.clone();
        let mut dev = HidppDevice::behind_receiver(fake, None, 2, true).unwrap();
        assert_eq!(dev.wireless_id().unwrap(), Some(0x4091));
        // Not a LIGHTSPEED model PeriHub could write to: it is known by its features.
        assert!(super::super::models::find_wireless(0x4091).is_none());
        let device = UnsupportedDevice::read_recorded(&mut dev, 2, NANO_2).unwrap();
        assert!(device.read_only);
        assert_eq!(device.protocol, "4.5");
        assert_eq!(device.wireless_id, Some(0x4091));
        assert_eq!(device.label(), "Wireless Mouse (4091)");
        assert!(!crate::logitech::dpi_changeable(&device) && !crate::logitech::controls_changeable(&device));
        // Only read functions, all to the mouse in slot 2.
        for request in written.lock().unwrap().iter() {
            assert_eq!(request[1], 2);
            assert!(request[2] <= 3, "feature index {}", request[2]);
        }
    }

    #[test]
    fn an_unsupported_device_is_described_with_read_commands_only() {
        let fake = bolt_device();
        let written = fake.written.clone();
        let mut dev = HidppDevice::behind_receiver(fake, None, 2, true).unwrap();
        let device = UnsupportedDevice::read(&mut dev, 2).unwrap();
        assert_eq!(device.name.as_deref(), Some("Office mouse with a long name"));
        assert_eq!(device.protocol, "4.5");
        // No LIGHTSPEED id: only the Bluetooth Low Energy bit is set. The raw bytes keep it.
        assert_eq!(device.wireless_id, None);
        // The unit id (bytes 1 to 4) stays out of the public report.
        assert!(device.device_info.as_deref().unwrap().starts_with("01 xx xx xx xx 00 02 12 34"));
        assert_eq!(device.firmware, ["RBM 12.01.0008"]);
        let ids: Vec<u16> = device.features.iter().map(|f| f.id).collect();
        assert_eq!(ids, [0x0001, 0x0003, 0x0005, 0x2201]);
        assert_eq!(device.features[3].kind, 0x40);
        assert!(device.read_errors.is_empty(), "{:?}", device.read_errors);
        assert_eq!(device.label(), "Office mouse with a long name");
        // The unit id is the settings key, and stays out of what is shown or reported.
        assert_eq!(device.settings_key(), "unit-a1b2c3d4");
        assert!(!serde_json::to_string(&device).unwrap().contains("a1"), "unit id serialized");
        assert_eq!(device.kind, Some(3));
        let dpi = device.dpi.as_ref().unwrap();
        assert_eq!((dpi.min, dpi.max, dpi.step), (200, 4000, 50));
        assert!(device.report_rates_ms.is_empty() && device.onboard.is_none(), "features it does not list");

        // Read functions only, all to the device in slot 2: none to the receiver itself, and of
        // 0x2201 (DPI, index 4) only the list of values it accepts.
        for request in written.lock().unwrap().iter() {
            assert_eq!(request[1], 2);
            let (index, function) = (request[2], request[3] >> 4);
            assert!(index <= 3 || (index, function) == (4, 1), "feature index {index}, function {function}");
        }
    }

    #[test]
    fn the_reading_of_an_unsupported_device_is_recorded_without_its_unit_id_and_replays() {
        let mut dev = HidppDevice::behind_receiver(bolt_device(), None, 2, true).unwrap();
        let device = UnsupportedDevice::read_recorded(&mut dev, 2, BOLT).unwrap();
        let t = crate::replay::Transcript::from_json(&device.transcript).unwrap();
        assert_eq!((t.device.product_id.as_str(), t.slot), ("c548", Some(2)));
        assert_eq!((t.family, t.access), (crate::replay::Family::HidppReceiver, crate::replay::Access::ReadOnly));
        assert!(!device.transcript.contains("a1 b2 c3 d4"), "unit id in the transcript");
        let (read, replay) = crate::replay::tests::replay(&t, "bolt");
        assert_eq!(read["name"], "Office mouse with a long name");
        assert_eq!(read["device_info"], serde_json::to_value(&device.device_info).unwrap());
        assert!(replay.unused().is_empty(), "{:?}", replay.unused());
    }

    #[test]
    fn a_keyboard_gives_its_layout_code_with_a_read() {
        use super::super::feature;
        const FEATURES: &[u16] = &[feature::ROOT, feature::FEATURE_SET, feature::DEVICE_NAME, feature::KEYBOARD_LAYOUT];
        let fake = FakeDevice::new(|request| {
            let index = request[2] as usize;
            let (function, param) = (request[3] >> 4, request[4] as usize);
            let payload: Vec<u8> = match (FEATURES.get(index).copied(), function) {
                (Some(feature::ROOT), 1) => vec![4, 5, request[6]],
                (Some(feature::ROOT), 0) => {
                    let id = u16::from_be_bytes([request[4], request[5]]);
                    vec![FEATURES.iter().position(|&f| f == id).unwrap_or(0) as u8]
                }
                (Some(feature::FEATURE_SET), 0) => vec![FEATURES.len() as u8 - 1],
                (Some(feature::FEATURE_SET), 1) => {
                    let [high, low] = FEATURES[param].to_be_bytes();
                    vec![high, low, 0, 0]
                }
                (Some(feature::DEVICE_NAME), 0) => vec![0],
                // A keyboard.
                (Some(feature::DEVICE_NAME), 2) => vec![0],
                (Some(feature::KEYBOARD_LAYOUT), 0) => vec![0x1A],
                _ => {
                    let mut error = vec![0u8; 20];
                    error[..6].copy_from_slice(&[REPORT_LONG, 2, 0xFF, request[2], request[3], 0x02]);
                    return vec![error];
                }
            };
            vec![reply(request, &payload)]
        });
        let written = fake.written.clone();
        let mut dev = HidppDevice::behind_receiver(fake, None, 2, true).unwrap();
        let device = UnsupportedDevice::read(&mut dev, 2).unwrap();
        assert_eq!(device.kind, Some(0));
        assert_eq!(device.layout.as_ref().map(|l| l.read.as_str()), Some("Logitech HID++ 0x4540 = 1a"));
        assert_eq!(device.layout.unwrap().physical, None, "a code no tester confirmed is not named");
        // Of 0x4540 (index 3), only function 0.
        for request in written.lock().unwrap().iter() {
            let (index, function) = (request[2], request[3] >> 4);
            assert!(index != 3 || function == 0, "function {function} of 0x4540");
        }
    }

    #[test]
    fn behind_a_receiver_only_hidpp_20_reads_reach_a_read_only_mouse() {
        use super::super::{HidppDevice, feature};
        const FEATURES: &[u16] = &[feature::ROOT, feature::ONBOARD_PROFILES];
        let fake = super::super::tests::fake_mouse(FEATURES, |_, _| vec![0; 16]);
        let written = fake.written.clone();
        let mut dev = HidppDevice::behind_receiver(fake, None, 1, true).unwrap();
        assert!(dev.set_onboard_mode(1).is_err());
        assert!(dev.set_active_profile(false, 1).is_err());
        dev.onboard_mode().unwrap();
        // Every request went to slot 1 as HID++ 2.0 (a feature index), none as a receiver register
        // (sub ids 0x80–0x83 to the receiver itself, index 0xFF).
        for request in written.lock().unwrap().iter() {
            assert_eq!(request[1], 1);
            assert!(!(0x80..=0x83).contains(&request[2]));
        }
    }

    #[test]
    fn logitech_name_does_not_repeat_the_brand_prefix() {
        assert_eq!(logitech_name("G610 Orion"), "Logitech G610 Orion");
        assert_eq!(logitech_name("Logitech Gaming Keyboard G610"), "Logitech Gaming Keyboard G610");
        assert_eq!(logitech_name("logitech Gaming Keyboard G610"), "logitech Gaming Keyboard G610");
        assert_eq!(logitech_name("  Logitech Gaming Keyboard G610"), "Logitech Gaming Keyboard G610");
        assert_eq!(logitech_name("Logitech"), "Logitech");
        assert_eq!(logitech_name("Logitech-like"), "Logitech Logitech-like");
    }
}
