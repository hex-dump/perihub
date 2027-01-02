//! What testers confirmed on real hardware, as data: the one table `cargo xtask confirm` edits.
//!
//! - A device of another brand or a Corsair device is **confirmed** by its USB id: the catalogue
//!   lists it as supported and the interface shows it as tested (`tested` on its info).
//! - A Logitech mouse is confirmed by the memory format it reports (profile format and sector
//!   size), not by its model: any mouse with a confirmed format counts as tested (see
//!   `mouse::support`).
//! - A connection by radio is confirmed per model, Bluetooth and the LIGHTSPEED receiver apart: it changes what is
//!   said about that connection, not how saves work on it.
//!
//! Every entry names the GitHub issue whose report confirmed it, and the GitHub login of the tester who opened it
//! (the website thanks them); 0 and an empty login mean the maintainer's own hardware, before issues were used.
//! The tables are sorted and one entry per line (`cargo xtask confirm` keeps them so).

/// A USB id a tester confirmed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UsbConfirmation {
    pub vendor_id: u16,
    pub product_id: u16,
    pub issue: u32,
    /// The GitHub login of the issue's author: empty for the maintainer.
    pub login: &'static str,
}

/// A Logitech memory format a tester saved to on a real mouse.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemoryConfirmation {
    pub profile_format: u8,
    pub sector_size: u16,
    pub issue: u32,
    pub login: &'static str,
}

// Unused while no id is confirmed: the table below gets its entries from `cargo xtask confirm`.
#[allow(dead_code)]
const fn usb(vendor_id: u16, product_id: u16, issue: u32, login: &'static str) -> UsbConfirmation {
    UsbConfirmation { vendor_id, product_id, issue, login }
}

const fn memory(profile_format: u8, sector_size: u16, issue: u32, login: &'static str) -> MemoryConfirmation {
    MemoryConfirmation { profile_format, sector_size, issue, login }
}

/// Devices of other brands and Corsair devices, by USB id (vendor, product).
#[rustfmt::skip]
pub const USB: &[UsbConfirmation] = &[
    usb(0x046d, 0xc336, 232, "4lexjm"),
    usb(0x1038, 0x1610, 111, "ProtoMixing"),
    usb(0x1038, 0x1730, 97, "ProtoMixing"),
    usb(0x1038, 0x1872, 590, "achimd1"),
    usb(0x1532, 0x0043, 285, "Hamza-beta"),
    usb(0x1532, 0x0067, 163, "culteasyup"),
    usb(0x1532, 0x0084, 627, "David06110"),
    usb(0x1532, 0x0098, 323, "Finn3exe"),
    usb(0x1532, 0x0099, 505, "Freedomfox22"),
    usb(0x1532, 0x00b6, 299, "radulescubg"),
    usb(0x1532, 0x00b7, 327, "radulescubg"),
    usb(0x1532, 0x00cb, 662, "AxelFrotscher"),
    usb(0x1532, 0x022b, 436, "H3xx1st"),
    usb(0x1532, 0x026b, 479, "locos11"),
    usb(0x1532, 0x0293, 528, "Freedomfox22"),
    usb(0x1b1c, 0x1b1e, 320, "scott-force"),
    usb(0x1b1c, 0x1b3c, 430, "itsABR4R"),
    usb(0x1b1c, 0x1b49, 599, "kikoptr"),
    usb(0x1b1c, 0x1b73, 618, "AxelFrotscher"),
    usb(0x1b1c, 0x1be3, 375, "Luminous-Lua"),
    usb(0x1b1c, 0x2b22, 239, "CuriousOctopus"),
    usb(0x2e3c, 0xc365, 301, "bandai223"),
    usb(0x320f, 0x5000, 520, "JakeMasterr"),
    usb(0x320f, 0x5064, 218, "Tester798"),
];

/// Logitech mice a tester saved to over Bluetooth Low Energy, by the id they have there (the `bluetooth_id` of the
/// model): saving is supported over that connection and not experimental, as it is with a cable. The memory format has
/// to be a tested one too. Edited by hand: `cargo xtask confirm` knows USB ids and memory formats only.
#[rustfmt::skip]
pub const BLUETOOTH: &[UsbConfirmation] = &[
    usb(0x046d, 0xb024, 43, "ilyonfly"),
];

/// Logitech mice a tester saved to through a LIGHTSPEED receiver, with every check of the save passed (saved, found
/// again, kept after a replug, restored and undone), by the id PeriHub lists the model under (`product_id` in
/// `hidpp::models`: the cable's, or the receiver's on a mouse without a data cable). On a tested memory format the
/// interface, the catalogue and the test report call that connection confirmed; the safeguards of a save over the radio
/// stay. Edited by hand, like [`BLUETOOTH`]. The report of issue #28 is older than the save test: its owner ticked
/// that a change took effect, stayed after a replug and was undone after 15 seconds.
#[rustfmt::skip]
pub const LIGHTSPEED: &[UsbConfirmation] = &[
    usb(0x046d, 0x4074, 363, "Migumifan393"),
    usb(0x046d, 0xc08d, 28, "omeggga"),
    usb(0x046d, 0xc094, 350, "Kiyot4ka-rgb"),
    usb(0x046d, 0xc098, 385, "yinwenhao1995"),
];

/// Logitech mice a tester saved to with their USB cable in memory format 10, the one format whose confirmation covers
/// only the model that was tried: DPI levels, the polling rate, buttons, G-Shift, single-sector macros and all seven
/// lighting effects were checked on a G502 X PLUS with its USB cable (issue #490), not multi-sector macros, the profile
/// list, receiver saves, nor another model (the G502 X Wireless of issue #125 has the format too). The
/// interface and the test report call that connection confirmed; everything else stays as on an untested format (the
/// safeguards of a save, the profile list left alone, read-only through a receiver and from the command line). Edited
/// by hand, like [`BLUETOOTH`].
#[rustfmt::skip]
pub const FORMAT_10_CABLE: &[UsbConfirmation] = &[
    usb(0x046d, 0xc095, 490, "finite-infinium"),
];

/// Models confirmed by hand, before `cargo xtask confirm` existed, whose support is written in the driver and not
/// listed in the table above: the website credits the tester (or the maintainer). Sorted like the others.
#[rustfmt::skip]
pub const BY_HAND: &[UsbConfirmation] = &[
    usb(0x046d, 0xc08b, 0, ""),
    usb(0x046d, 0xc098, 15, "Fomius"),
    usb(0x046d, 0xc246, 21, "omeggga"),
    usb(0x1038, 0x1622, 0, ""),
];

/// Memories PeriHub has saved to on real mice, with their USB cable: format 2 in 256-byte sectors on
/// the G502 HERO (before issues were used), format 3 in 255-byte sectors on the G502 X Wireless of
/// issue #15. The memory format decides how a save is laid out, not the model: any mouse whose
/// memory reports one of these counts as tested. The same model can change format with its
/// firmware, so it is read from the mouse every time. Format 10 is the exception: it is listed, and
/// `mouse::support` does not count it as tested (see [`FORMAT_10_CABLE`]).
#[rustfmt::skip]
pub const MEMORY: &[MemoryConfirmation] = &[
    memory(2, 256, 0, ""),
    memory(3, 255, 15, "Fomius"),
    memory(4, 255, 315, "scott-force"),
    memory(5, 255, 149, "noNyve"),
    memory(10, 255, 490, "finite-infinium"),
];

/// Whether a tester confirmed the device with this USB id.
pub fn usb_confirmed(vendor_id: u16, product_id: u16) -> bool {
    USB.iter().any(|c| c.vendor_id == vendor_id && c.product_id == product_id)
}

/// Who confirmed a model, by any of its USB ids: a tester's issue and login, or the maintainer (issue 0).
pub fn credit(vendor_id: u16, product_ids: &[u16]) -> Option<&'static UsbConfirmation> {
    USB.iter().chain(BY_HAND).find(|c| c.vendor_id == vendor_id && product_ids.contains(&c.product_id))
}

/// Whether a tester saved to the mouse with this Bluetooth id over Bluetooth.
pub fn bluetooth_confirmed(vendor_id: u16, bluetooth_id: u16) -> bool {
    BLUETOOTH.iter().any(|c| c.vendor_id == vendor_id && c.product_id == bluetooth_id)
}

/// Whether a tester saved to this model with its USB cable in memory format 10, by the id PeriHub lists it under.
pub fn format_10_cable_confirmed(vendor_id: u16, model_id: u16) -> bool {
    FORMAT_10_CABLE.iter().any(|c| c.vendor_id == vendor_id && c.product_id == model_id)
}

/// Who saved to a model through a LIGHTSPEED receiver, by the id PeriHub lists it under.
pub fn lightspeed_confirmation(vendor_id: u16, model_id: u16) -> Option<&'static UsbConfirmation> {
    LIGHTSPEED.iter().find(|c| c.vendor_id == vendor_id && c.product_id == model_id)
}

/// Whether a tester confirmed a model: any of its USB ids (a wireless mouse has one on its cable and
/// one through its receiver).
pub fn model_confirmed(vendor_id: u16, product_ids: &[u16]) -> bool {
    product_ids.iter().any(|&id| usb_confirmed(vendor_id, id))
}

/// Whether a Logitech memory format (profile format, sector size) was saved to on a real mouse.
pub fn memory_tested(profile_format: u8, sector_size: u16) -> bool {
    MEMORY.iter().any(|c| c.profile_format == profile_format && c.sector_size == sector_size)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::corsair::{self, models as corsair_models};
    use crate::peripheral;

    #[test]
    fn the_two_memories_tested_before_the_table_are_in_it() {
        // Later confirmations add entries: these two stay.
        assert!(memory_tested(2, 256) && memory_tested(3, 255));
        assert!(!memory_tested(2, 0) && !memory_tested(0, 256));
        let issues: Vec<_> = MEMORY
            .iter()
            .filter(|c| (c.profile_format, c.sector_size) == (2, 256) || (c.profile_format, c.sector_size) == (3, 255))
            .map(|c| c.issue)
            .collect();
        assert_eq!(issues, [0, 15]);
    }

    #[test]
    fn tables_are_sorted_without_repeats() {
        for table in [USB, BY_HAND, BLUETOOTH, LIGHTSPEED, FORMAT_10_CABLE] {
            let usb: Vec<_> = table.iter().map(|c| (c.vendor_id, c.product_id)).collect();
            assert!(usb.windows(2).all(|w| w[0] < w[1]), "{usb:04x?}");
        }
        let memory: Vec<_> = MEMORY.iter().map(|c| (c.profile_format, c.sector_size)).collect();
        assert!(memory.windows(2).all(|w| w[0] < w[1]), "{memory:?}");
    }

    #[test]
    fn every_confirmed_id_is_a_device_peripheral_or_corsair_knows() {
        for c in USB {
            let known = peripheral::find(c.vendor_id, c.product_id).is_some()
                || (c.vendor_id == corsair::CORSAIR
                    && (corsair_models::MODELS.iter().any(|m| m.product_id == c.product_id)
                        || corsair_models::RECEIVERS.iter().any(|&(id, _)| id == c.product_id)));
            assert!(known, "{:04x}:{:04x} is in no driver table", c.vendor_id, c.product_id);
            assert!(c.issue > 0, "{:04x}:{:04x} has no issue", c.vendor_id, c.product_id);
        }
    }

    #[test]
    fn every_login_is_a_github_login_and_only_the_maintainer_has_none() {
        let valid = |l: &str| {
            !l.is_empty()
                && l.len() <= 39
                && !l.starts_with('-')
                && !l.ends_with('-')
                && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        };
        for c in USB.iter().chain(BY_HAND).chain(BLUETOOTH).chain(LIGHTSPEED).chain(FORMAT_10_CABLE) {
            assert!(c.login.is_empty() == (c.issue == 0), "{:04x}:{:04x}", c.vendor_id, c.product_id);
            assert!(c.issue == 0 || valid(c.login), "{:04x}:{:04x}: {:?}", c.vendor_id, c.product_id, c.login);
        }
        for c in MEMORY {
            assert!(c.login.is_empty() == (c.issue == 0), "{}:{}", c.profile_format, c.sector_size);
            assert!(c.issue == 0 || valid(c.login), "{:?}", c.login);
        }
    }

    #[test]
    fn the_g604_over_bluetooth_is_confirmed_by_its_bluetooth_id() {
        assert!(bluetooth_confirmed(0x046d, 0xb024));
        // Its receiver id is not the Bluetooth id: that one is not confirmed by it.
        assert!(!bluetooth_confirmed(0x046d, 0x4085));
        let model = crate::hidpp::models::find_bluetooth(0xb024).unwrap();
        assert_eq!(model.bluetooth_id, Some(0xb024));
        assert!(BLUETOOTH.iter().all(|c| c.issue > 0));
    }

    #[test]
    fn every_model_confirmed_through_a_receiver_is_one_that_connects_that_way() {
        for c in LIGHTSPEED {
            let model = crate::hidpp::models::MODELS.iter().find(|m| m.product_id == c.product_id);
            assert!(model.is_some_and(|m| m.wireless_id.is_some()), "{:04x}", c.product_id);
            assert!(c.vendor_id == 0x046d && c.issue > 0, "{:04x}", c.product_id);
        }
        // The G305 of issue #363 has no data cable: its receiver id is the one it is listed under.
        assert_eq!(lightspeed_confirmation(0x046d, 0x4074).map(|c| c.issue), Some(363));
        // Listed under the cable id, not the receiver's.
        assert!(lightspeed_confirmation(0x046d, 0xc094).is_some() && lightspeed_confirmation(0x046d, 0x4093).is_none());
    }

    #[test]
    fn format_10_is_confirmed_with_the_cable_of_the_model_that_was_tried_only() {
        assert!(memory_tested(10, 255) && !memory_tested(10, 256));
        // The G502 X PLUS by its cable id, not its receiver's; not the G502 X Wireless of issue #125.
        assert!(format_10_cable_confirmed(0x046d, 0xc095) && !format_10_cable_confirmed(0x046d, 0x4099));
        assert!(!format_10_cable_confirmed(0x046d, 0xc098));
        for c in FORMAT_10_CABLE {
            let model = crate::hidpp::models::MODELS.iter().find(|m| m.product_id == c.product_id);
            assert!(model.is_some() && c.issue > 0, "{:04x}", c.product_id);
        }
    }

    #[test]
    fn credit_finds_a_tester_or_the_maintainer() {
        assert_eq!(credit(0x1038, &[0x1730]).map(|c| (c.issue, c.login)), Some((97, USB[1].login)));
        assert_eq!(credit(0x046d, &[0xc08b]).map(|c| c.issue), Some(0));
        assert!(credit(0x046d, &[0x0001]).is_none());
    }
}
