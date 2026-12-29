//! Every device PeriHub recognizes by its USB id, gathered from the drivers' own tables. Each
//! generated file (udev rule, device list, website, AppStream metadata) is written from this list.

use perihub_core::confirmed;
use perihub_core::corsair::models as corsair;
use perihub_core::hidpp::{direct, models as hidpp, receiver};
use perihub_core::manager;
use perihub_core::peripheral::{self, Effect, Kind as PeripheralKind, Protocol, task};
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Mouse,
    Keyboard,
    Receiver,
}

/// How far PeriHub supports a device: the levels of docs/devices.md.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    /// Tested on real hardware.
    Supported,
    /// Changes at the user's own risk, under a warning.
    Experimental,
    /// Read, never changed.
    ReadOnly,
    /// A Logitech mouse with onboard profiles: the level follows the memory format it reports.
    ByMemoryFormat,
    /// Named, nothing sent to it.
    Recognized,
}

/// What the Linux udev rule opens to the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case", tag = "kind", content = "interface")]
pub enum Access {
    /// One USB interface.
    Interface(i32),
    /// Every interface of the device: no source names the one with the configuration.
    Whole,
    /// A Logitech receiver's own HID++ interface (02), not the devices Linux creates for what is paired.
    ReceiverHidpp,
    /// Not opened by 70-perihub.rules.
    Closed,
}

#[derive(Debug, Clone)]
pub struct Device {
    /// The section of the device list, and of the udev rule, the device belongs to.
    pub family: &'static str,
    pub brand: &'static str,
    pub name: String,
    pub kind: Kind,
    pub vendor_id: u16,
    /// USB product ids: a wireless mouse may have one on its cable and one through its own receiver.
    pub product_ids: Vec<u16>,
    /// The id a Logitech mouse reports through a LIGHTSPEED receiver.
    pub wireless_id: Option<u16>,
    /// The id a Logitech mouse has over Bluetooth Low Energy, where Linux has a hidraw node of its own for it.
    pub bluetooth_id: Option<u16>,
    pub level: Level,
    pub access: Access,
    /// The driver's own description of the model, for the device list.
    pub model: Source,
}

/// Where a device comes from, for the columns of the device list that depend on its driver.
#[derive(Debug, Clone, Copy)]
pub enum Source {
    Apex,
    Logitech,
    Receiver,
    G300,
    Corsair,
    Peripheral(&'static peripheral::Model),
}

const LOGITECH: u16 = 0x046D;
const STEELSERIES: u16 = 0x1038;
const CORSAIR: u16 = 0x1B1C;
/// The Apex 3 TKL's configuration interface (see perihub-core/src/apex).
const APEX_INTERFACE: i32 = 1;

/// The family of a driver's table, as the device list names its section.
pub fn family(protocol: &Protocol) -> Option<&'static str> {
    Some(match protocol {
        Protocol::Asus(_) => "asus",
        Protocol::AttackShark => "attack-shark",
        Protocol::SteelSeries(_) => "steelseries-mice",
        Protocol::SteelSeriesApex(_) => "steelseries-apex",
        Protocol::Razer(_) => "razer",
        Protocol::RazerKeyboard(_) => "razer-keyboard",
        Protocol::Mchose => "mchose",
        Protocol::Yjx(_) => "yjx",
        Protocol::Wraith(_) => "wraith",
        Protocol::Sinowealth(_) => "glorious",
        Protocol::SinowealthReceiver => "sinowealth",
        Protocol::SinowealthKeyboard | Protocol::SinowealthKeyboard10c => "sinowealth-keyboard",
        // Apart: a keyboard that is only read is not confirmed like one whose lighting is sent (tools/triage.py).
        Protocol::CorsairLegacy(params) if params.read_only => "k70-rgb-mk2",
        Protocol::CorsairLegacy(_) => "k55-rgb",
        Protocol::CorsairLegacyMouse(_) => "scimitar-rgb",
        Protocol::LogitechG213 => "g213",
        Protocol::LogitechProKda(_) => "logitech-pro-kda",
        Protocol::LogitechG600 => "g600",
        Protocol::LogitechHidpp10(_) => "logitech-hidpp10",
        Protocol::Roccat(_) => "roccat",
        Protocol::Pulsar(_) => "pulsar",
        Protocol::CoolerMaster(_) => "coolermaster",
        Protocol::Nordic(_) => "nordic",
        Protocol::Evga(_) => "evga",
        Protocol::Evision(_) => "evision",
        // Known by their collection and serial number, not by a USB id.
        Protocol::Qmk(_) => return None,
    })
}

/// The level of a device in a driver's table: supported once a tester confirmed it (see
/// `perihub_core::confirmed`), else experimental if the driver may send anything but reads.
pub fn peripheral_level(model: &'static peripheral::Model, confirmed: &dyn Fn(u16, u16) -> bool) -> Level {
    if model.product_ids.iter().any(|&id| confirmed(model.vendor_id, id)) {
        Level::Supported
    } else if task::driver(model).commands().iter().all(|c| c.effect == Effect::Read) {
        Level::ReadOnly
    } else {
        Level::Experimental
    }
}

#[allow(clippy::too_many_arguments)]
fn device(
    family: &'static str,
    brand: &'static str,
    name: &str,
    kind: Kind,
    vendor_id: u16,
    product_ids: Vec<u16>,
    level: Level,
    access: Access,
    model: Source,
) -> Device {
    Device {
        family,
        brand,
        name: name.to_owned(),
        kind,
        vendor_id,
        product_ids,
        wireless_id: None,
        bluetooth_id: None,
        level,
        access,
        model,
    }
}

pub fn devices() -> Vec<Device> {
    devices_with(&confirmed::usb_confirmed)
}

/// The model's page on the website, relative to its root: `devices/razer-viper-v2-pro.html`. Lowercase
/// ASCII, so the address stays the same whatever the name's punctuation.
pub fn page(brand: &str, name: &str) -> String {
    let mut slug = String::new();
    for c in format!("{brand} {}", name.replace('+', " plus ")).chars() {
        if c.is_ascii_alphanumeric() {
            slug.push(c.to_ascii_lowercase());
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
    }
    format!("devices/{}.html", slug.trim_end_matches('-'))
}

/// The catalogue, with `confirmed(vendor, product)` saying which USB ids testers confirmed.
pub fn devices_with(confirmed: &dyn Fn(u16, u16) -> bool) -> Vec<Device> {
    let mut list = Vec::new();
    let corsair_level = |id: u16| {
        if confirmed(CORSAIR, id) {
            Level::Supported
        } else if corsair::reads_only(id) {
            Level::ReadOnly
        } else {
            Level::Experimental
        }
    };

    list.push(device(
        "apex",
        "SteelSeries",
        "Apex 3 TKL",
        Kind::Keyboard,
        STEELSERIES,
        vec![manager::APEX_3_TKL],
        Level::Supported,
        Access::Interface(APEX_INTERFACE),
        Source::Apex,
    ));
    list.push(device(
        "apex",
        "SteelSeries",
        "Apex 3",
        Kind::Keyboard,
        STEELSERIES,
        vec![manager::APEX_3],
        Level::Recognized,
        Access::Closed,
        Source::Apex,
    ));

    for m in hidpp::MODELS {
        let level = if m.verified { Level::Supported } else { Level::ByMemoryFormat };
        let (ids, access) = if m.has_cable() { (vec![m.product_id], Access::Whole) } else { (vec![], Access::Closed) };
        list.push(device(
            "logitech-onboard",
            "Logitech",
            m.name,
            Kind::Mouse,
            LOGITECH,
            ids,
            level,
            access,
            Source::Logitech,
        ));
        let last = list.last_mut().unwrap();
        last.wireless_id = m.wireless_id;
        last.bluetooth_id = m.bluetooth_id;
    }
    for m in direct::DIRECT {
        let kind = match m.kind {
            direct::DirectKind::Keyboard => Kind::Keyboard,
            direct::DirectKind::Mouse => Kind::Mouse,
        };
        // A HID++ interface that also carries typing stays closed on Linux (see `DirectModel::typing`).
        // A Bluetooth mouse without typing has no USB interface and gets a Bluetooth udev rule instead.
        let (ids, access, bluetooth_id) = if m.bluetooth && !m.typing {
            (vec![], Access::Closed, Some(m.product_id))
        } else {
            let access = if m.typing { Access::Closed } else { Access::Interface(m.interface) };
            (vec![m.product_id], access, None)
        };
        list.push(device(
            "logitech-direct",
            "Logitech",
            m.name,
            kind,
            LOGITECH,
            ids,
            if m.drive { Level::Experimental } else { Level::ReadOnly },
            access,
            Source::Logitech,
        ));
        list.last_mut().unwrap().bluetooth_id = bluetooth_id;
    }
    for &id in receiver::RECEIVERS {
        let (family, name, access) = if id == receiver::BOLT {
            ("bolt", "Logi Bolt receiver", Access::ReceiverHidpp)
        } else if id == receiver::NANO {
            ("nano", "Nano receiver", Access::ReceiverHidpp)
        } else if id == receiver::NANO_2 {
            ("nano", "Nano receiver", Access::Closed)
        } else if receiver::UNIFYING.contains(&id) {
            ("unifying", "Unifying receiver", Access::Closed)
        } else {
            ("lightspeed", "LIGHTSPEED receiver", Access::ReceiverHidpp)
        };
        list.push(device(
            family,
            "Logitech",
            name,
            Kind::Receiver,
            LOGITECH,
            vec![id],
            if receiver::reads_only(id) { Level::ReadOnly } else { Level::Experimental },
            access,
            Source::Receiver,
        ));
    }
    list.push(device(
        "g300",
        "Logitech",
        "G300",
        Kind::Mouse,
        LOGITECH,
        vec![perihub_core::g300::PRODUCT_ID],
        Level::Supported,
        Access::Interface(perihub_core::g300::INTERFACE),
        Source::G300,
    ));

    for kind in [corsair::Kind::Mouse, corsair::Kind::Keyboard] {
        for m in corsair::MODELS.iter().filter(|m| m.kind == kind) {
            let (family, kind) = match kind {
                corsair::Kind::Mouse => ("corsair-mouse", Kind::Mouse),
                corsair::Kind::Keyboard => ("corsair-keyboard", Kind::Keyboard),
            };
            list.push(device(
                family,
                "Corsair",
                m.name,
                kind,
                CORSAIR,
                vec![m.product_id],
                corsair_level(m.product_id),
                Access::Interface(perihub_core::corsair::CONTROL_INTERFACE),
                Source::Corsair,
            ));
        }
    }
    for &(id, name) in corsair::RECEIVERS {
        list.push(device(
            "corsair-receiver",
            "Corsair",
            name,
            Kind::Receiver,
            CORSAIR,
            vec![id],
            corsair_level(id),
            Access::Interface(perihub_core::corsair::CONTROL_INTERFACE),
            Source::Corsair,
        ));
    }

    for m in peripheral::models() {
        let Some(family) = family(&m.protocol) else { continue };
        let kind = match m.kind {
            PeripheralKind::Mouse => Kind::Mouse,
            PeripheralKind::Keyboard => Kind::Keyboard,
        };
        // Not opened by 70-perihub.rules: the Wraith W60, whose configuration collection can carry how far
        // each key is pressed, the Razer keyboards whose interface may carry typed keys, and the Logitech G213
        // and PRO K/DA, whose vendor collections share their interface with keyboard collections
        // (perihub-core/src/peripheral/mod.rs).
        let access = if !peripheral::opened_on_linux(m) {
            Access::Closed
        } else if matches!(m.protocol, Protocol::CorsairLegacyMouse(p) if !p.ident_only) {
            // Asked on interface 1 and answering on interface 0, which carries only the mouse's movements and clicks.
            Access::Whole
        } else {
            m.interface.map_or(Access::Whole, Access::Interface)
        };
        list.push(device(
            family,
            m.brand,
            m.name,
            kind,
            m.vendor_id,
            m.product_ids.to_vec(),
            peripheral_level(m, confirmed),
            access,
            Source::Peripheral(m),
        ));
    }
    list
}
