//! What a Logitech keyboard says about its backlight (0x1982) and about the computers it can switch between
//! (Easy-Switch, 0x1814), read by its features. Read only: every call here is in `READ_ONLY_CALLS`. Changing
//! the backlight or switching the host is not offered until a tester's report shows what the keyboard does
//! (docs/protocols/logitech-keyboard-state.md has the bytes and their sources).

use serde::Serialize;

use super::{HidppDevice, feature};
use crate::error::Result;

/// The computers a keyboard can be connected to (0x1814 function 0).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct EasySwitch {
    /// How many hosts the keyboard has keys for.
    pub hosts: u8,
    /// The one it is connected to now, counted from 0.
    pub current: u8,
}

/// The backlight as the keyboard reports it (0x1982 function 0).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Backlight {
    /// The backlight is on (byte 0).
    pub enabled: bool,
    /// The modes the keyboard offers: lit by its ambient sensor, lit for a while after a key press, or at a fixed
    /// level (bits 3, 4 and 5 of byte 2).
    pub automatic: bool,
    pub temporary: bool,
    pub permanent: bool,
    /// The mode it is in now: bits 3 and 4 of the options byte (byte 1).
    pub mode: u8,
    /// The level it shows in the fixed mode (byte 5).
    pub level: u8,
    /// How many levels there are (function 2), from version 3 of the feature on.
    pub levels: Option<u8>,
    /// How long it stays lit, in seconds: with the hands away, with the hands near, and on external power.
    /// The keyboard counts in units of 5 seconds (bytes 6 to 11, little endian).
    pub hands_out_s: u32,
    pub hands_in_s: u32,
    pub powered_s: u32,
}

/// The keyboard reports its delays in units of this many seconds.
const DELAY_UNIT_S: u32 = 5;

/// Parses 0x1982 function 0: enabled, options, supported modes, effects (2 bytes), level, three delays (2 bytes each).
fn parse_backlight(reply: &[u8; 16]) -> Backlight {
    let delay = |at: usize| u32::from(u16::from_le_bytes([reply[at], reply[at + 1]])) * DELAY_UNIT_S;
    Backlight {
        enabled: reply[0] != 0,
        automatic: reply[2] & 0x08 != 0,
        temporary: reply[2] & 0x10 != 0,
        permanent: reply[2] & 0x20 != 0,
        mode: (reply[1] >> 3) & 0x03,
        level: reply[5],
        levels: None,
        hands_out_s: delay(6),
        hands_in_s: delay(8),
        powered_s: delay(10),
    }
}

impl HidppDevice {
    /// The hosts of a keyboard with Easy-Switch: function 0 of 0x1814 gives their number and the current one.
    pub fn easy_switch(&mut self) -> Result<EasySwitch> {
        let reply = self.call(feature::CHANGE_HOST, 0, &[])?;
        Ok(EasySwitch { hosts: reply[0], current: reply[1] })
    }

    /// The backlight of a keyboard with 0x1982. `version` is the version of the feature the device lists: the number
    /// of levels is only asked from version 3 on, where the function exists.
    pub fn backlight(&mut self, version: u8) -> Result<Backlight> {
        let mut backlight = parse_backlight(&self.call(feature::BACKLIGHT2, 0, &[])?);
        if version >= 3 {
            backlight.levels = self.call(feature::BACKLIGHT2, 2, &[]).ok().map(|reply| reply[0]).filter(|&n| n > 0);
        }
        Ok(backlight)
    }
}

#[cfg(test)]
mod tests {
    use super::super::REPORT_LONG;
    use super::super::tests::{FakeDevice, reply};
    use super::*;

    const FEATURES: &[u16] = &[feature::ROOT, feature::CHANGE_HOST, feature::BACKLIGHT2];

    /// A keyboard: three hosts, the second one current; backlight on in the fixed mode at level 3 of 7, with the
    /// delays 10 s, 20 s and 600 s, and all three modes offered.
    fn keyboard() -> FakeDevice {
        FakeDevice::new(|request| {
            if request[0] != REPORT_LONG {
                return Vec::new();
            }
            let (index, function) = (request[2] as usize, request[3] >> 4);
            let payload: Vec<u8> = match (FEATURES.get(index).copied(), function) {
                (Some(feature::ROOT), 0) => {
                    let id = u16::from_be_bytes([request[4], request[5]]);
                    vec![FEATURES.iter().position(|&f| f == id).unwrap_or(0) as u8, 0, 3]
                }
                (Some(feature::ROOT), 1) => vec![4, 5, request[6]],
                (Some(feature::CHANGE_HOST), 0) => vec![3, 1],
                (Some(feature::BACKLIGHT2), 0) => vec![1, 0x18, 0x38, 0, 0, 3, 2, 0, 4, 0, 120, 0],
                (Some(feature::BACKLIGHT2), 2) => vec![7],
                _ => return vec![],
            };
            vec![reply(request, &payload)]
        })
    }

    #[test]
    fn the_hosts_and_the_backlight_are_read_as_documented() {
        let fake = keyboard();
        let written = fake.written.clone();
        let mut dev = HidppDevice::over_bluetooth(fake, true).unwrap();
        assert_eq!(dev.easy_switch().unwrap(), EasySwitch { hosts: 3, current: 1 });
        let backlight = dev.backlight(3).unwrap();
        assert_eq!(
            backlight,
            Backlight {
                enabled: true,
                automatic: true,
                temporary: true,
                permanent: true,
                mode: 3,
                level: 3,
                levels: Some(7),
                hands_out_s: 10,
                hands_in_s: 20,
                powered_s: 600,
            }
        );
        // Before version 3 the number of levels is not asked.
        let before = written.lock().unwrap().len();
        assert_eq!(dev.backlight(2).unwrap().levels, None);
        let sent = written.lock().unwrap()[before..].to_vec();
        assert!(sent.iter().all(|r| r[3] >> 4 == 0 || r[2] == 0), "{sent:?}");
        // Only reads went out, and the connection refuses a switch of host or a change of backlight.
        for request in written.lock().unwrap().iter().filter(|r| r[2] > 0) {
            assert!(super::super::is_read_call(FEATURES[request[2] as usize], request[3] >> 4, &request[4..]));
        }
        assert!(dev.call(feature::CHANGE_HOST, 1, &[0]).is_err());
        assert!(dev.call(feature::BACKLIGHT2, 1, &[1, 0x18, 0xFF, 3, 0, 0, 0, 0, 0, 0]).is_err());
    }

    #[test]
    fn a_backlight_without_the_modes_bits_offers_none() {
        let mut bytes = [0u8; 16];
        bytes[0] = 1;
        let backlight = parse_backlight(&bytes);
        assert!(backlight.enabled && !backlight.automatic && !backlight.temporary && !backlight.permanent);
        assert_eq!((backlight.mode, backlight.hands_out_s), (0, 0));
    }
}
