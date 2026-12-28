//! The scroll wheel, thumb wheel and buttons of a Logitech device PeriHub knows by its features, such as the
//! MX Master 3S of issue #179: SmartShift (0x2110, or 0x2111 on newer devices), the high-resolution wheel
//! (0x2121), the thumb wheel (0x2150) and the reprogrammable controls (0x1B04). What each call and byte means
//! is in docs/protocols/logitech-mouse-controls.md, with its sources. The computer it is on (0x1814) is read
//! with the device ([`super::receiver`]).
//!
//! The reads are in `READ_ONLY_CALLS`. The changes are experimental, and stay in the device's RAM as far as the
//! sources say (the official software and Solaar set them again every time the device connects, and so
//! does PeriHub): the wheel mode and SmartShift threshold (0x2110 function 1), the wheel's resolution
//! and direction (0x2121 function 2, its reporting target sent back as it was read), the thumb wheel's
//! direction (0x2150 function 2, its reporting mode as it was read) and a control's remapping to another
//! one of the groups it lists (0x1B04 function 3, with no reporting flag). A control can also be diverted to
//! PeriHub, which then does its action itself ([`super::buttons`]); never persistently, never the left button.
//! The thumb wheel's rotation can be diverted the same way (0x2150 function 2, its direction sent back as it was
//! read); the scroll wheel's never is. [`super::HidppDevice`] refuses any other reporting flag, and switching the device to
//! another computer (0x1814 function 1).

use serde::{Deserialize, Serialize};

use super::buttons::ButtonRule;
use super::keyboard_state::{BacklightSet, BacklightV4};
use super::{HidppDevice, feature};
use crate::error::{Error, Result};

/// The SmartShift threshold that keeps the wheel ratcheted at any speed.
pub const ALWAYS_RATCHET: u8 = 0xFF;
/// A device that says it has more controls than this is not believed, and none is read: a part of the list would
/// offer remappings from incomplete groups. The most known is 41, on the MX Mechanical (the 131 device files of Solaar,
/// facts only); each control takes two calls and about 95 characters of the test report, so 64 stay under 6,500.
const MAX_CONTROLS: u8 = 64;
/// The left button: never remapped, whatever the device says.
pub const LEFT_BUTTON: u16 = 0x0050;

/// 0x1B04 control flags (function 1, bytes 4 and 8 as one 16-bit field).
pub mod control_flag {
    /// The control can be remapped to another one.
    pub const REPROGRAMMABLE: u16 = 0x0010;
    /// The control can send its presses to software instead (see [`super::set_diversion`]).
    pub const DIVERTABLE: u16 = 0x0020;
    /// A control the device makes up, with no button of its own.
    pub const VIRTUAL: u16 = 0x0080;
    /// The control can also send the mouse's movement while it is held: a gesture button.
    pub const RAW_XY: u16 = 0x0100;
}

/// 0x1B04 reporting flags (function 2, bytes 2 and 5): set by another program, such as Logi Options+.
pub mod reporting_flag {
    pub const DIVERTED: u16 = 0x0001;
    pub const PERSISTENTLY_DIVERTED: u16 = 0x0004;
    pub const RAW_XY_DIVERTED: u16 = 0x0010;
}

/// The features this module reads. The last four are for the office mice and keyboards: the older high-resolution
/// scrolling switch (0x2120) and the Fn key swap (0x40A0, 0x40A2, 0x40A3). Their layout: Solaar (facts only), see
/// `docs/protocols/logitech-mouse-controls.md`.
pub const FEATURES: [u16; 9] = [
    feature::SMART_SHIFT,
    feature::SMART_SHIFT_ENHANCED,
    feature::HIRES_WHEEL,
    feature::THUMBWHEEL,
    feature::REPROG_CONTROLS_V4,
    feature::HIRES_SCROLLING,
    feature::FN_INVERSION,
    feature::NEW_FN_INVERSION,
    feature::K375S_FN_INVERSION,
];

/// The Fn key swap of an office keyboard, and the feature it is read from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct FnSwap {
    /// Bit 0 of the feature's state: set, the F1–F12 keys do their media (special) actions and Fn gives the standard
    /// F keys; clear, the other way round (Solaar's `FnSwap`, `NewFnSwap` and `K375sFnSwap`).
    pub media_first: bool,
    pub feature: u16,
    /// 0x40A3 only: the computer (Easy-Switch slot, from 0) whose state this is. The keyboard keeps one for each.
    pub host: Option<u8>,
}

impl FnSwap {
    /// The keyboard keeps the state itself, one for each computer (0x40A3): PeriHub sets it when asked and never again,
    /// so the keyboard's own Fn Lock key goes on working. The older ones may forget it, and get it at every connection.
    pub fn kept_by_keyboard(&self) -> bool {
        self.host.is_some()
    }
}

/// The computer 0x40A3 is asked about when the keyboard does not say which one it is on (no 0x1814): the current one.
/// Not used otherwise: an MX Keys S answers it with a fixed state and ignores a change sent with it.
const CURRENT_HOST: u8 = 0xFF;

/// The wheel's ratchet (0x2110): what PeriHub sets, and keeps to set again.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SmartShift {
    /// The wheel spins freely (mode 1) instead of clicking (mode 2).
    pub free_spin: bool,
    /// The speed past which a ratcheted wheel lets go and spins freely, 1 to 254; 255 never.
    pub threshold: u8,
}

/// SmartShift as the device reports it (0x2110 function 0, or 0x2111 function 1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct SmartShiftNow {
    pub free_spin: bool,
    pub threshold: u8,
    pub default_threshold: u8,
    /// Read from 0x2111, and set there.
    pub enhanced: bool,
}

/// The high-resolution wheel (0x2121): what it can do (function 0), how it reports now (function 1) and
/// where its ratchet switch is (function 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct HiresWheel {
    /// Steps per notch in high-resolution mode.
    pub multiplier: u8,
    pub has_invert: bool,
    pub has_ratchet_switch: bool,
    pub high_resolution: bool,
    pub inverted: bool,
    /// The wheel sends HID++ notifications to a program instead of scrolling (set by another program).
    pub diverted: bool,
    /// The ratchet switch, if it has one: `true` ratcheted.
    pub ratchet: Option<bool>,
}

/// The thumb wheel (0x2150 function 1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Thumbwheel {
    /// It sends HID++ notifications to a program instead of scrolling (set by another program).
    pub diverted: bool,
    pub inverted: bool,
}

/// A button or key of 0x1B04 (functions 1 and 2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Control {
    /// Control id, such as 0x0053 for Back.
    pub cid: u16,
    /// Task id: what it does by default.
    pub task: u16,
    /// See [`control_flag`].
    pub flags: u16,
    /// 1 to 16 for an F key, otherwise 0.
    pub position: u8,
    /// Its group (1 to 8), 0 for none: controls whose group mask has this group can be remapped to it.
    pub group: u8,
    /// The groups it can be remapped to, one bit each.
    pub group_mask: u8,
    /// The control whose action it does now: its own id when it is not remapped.
    pub mapped_to: u16,
    /// See [`reporting_flag`]; `None` when the device did not answer function 2.
    pub reporting: Option<u16>,
    /// What it can be remapped to, its own id first: empty when it cannot be.
    pub targets: Vec<u16>,
}

/// Only the two navigation buttons, the thumb gesture button of #179 and the Action Ring thumb button of #236
/// may be diverted.
pub(super) fn software_button(cid: u16) -> bool {
    matches!(cid, 0x0053 | 0x0056 | 0x00c3 | 0x01a0)
}

/// Only the thumb gesture button of #179 and the Action Ring thumb button of #236 may be diverted with raw XY.
pub(super) fn gesture_button(cid: u16) -> bool {
    matches!(cid, 0x00c3 | 0x01a0)
}

impl Control {
    pub fn remappable(&self) -> bool {
        !self.targets.is_empty()
    }

    /// PeriHub may take its presses: the device says it can divert them, and it is not the left button.
    pub fn divertable(&self) -> bool {
        software_button(self.cid)
            && self.flags & control_flag::DIVERTABLE != 0
            && self.flags & control_flag::VIRTUAL == 0
    }

    /// It can also send the mouse's movement while it is held (raw XY): a gesture button.
    pub fn gesture(&self) -> bool {
        gesture_button(self.cid) && self.divertable() && self.flags & control_flag::RAW_XY != 0
    }
}

/// Everything this module reads from a device.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct MouseControls {
    pub smartshift: Option<SmartShiftNow>,
    pub hires_wheel: Option<HiresWheel>,
    pub thumbwheel: Option<Thumbwheel>,
    pub controls: Vec<Control>,
    /// The older high-resolution scrolling switch (0x2120): on or off.
    pub hires_scrolling: Option<bool>,
    /// The Fn key swap of an office keyboard (0x40A0, 0x40A2 or 0x40A3).
    pub fn_swap: Option<FnSwap>,
    /// A keyboard's version 4 backlight, when it answers as documented (see [`Self::read_backlight`]).
    pub backlight: Option<BacklightV4>,
    /// Every answer as it came, such as "2110 function 0: 02 0a 0a", for test reports.
    pub replies: Vec<String>,
    /// What could not be read.
    pub read_errors: Vec<String>,
    /// The same for the older high-resolution scrolling switch and the Fn key swap, apart: they stand alone, and one
    /// that does not answer takes nothing away from the wheels and buttons.
    pub office_errors: Vec<String>,
}

/// A remapping PeriHub keeps: control `control` does what `to` does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Remap {
    pub control: u16,
    pub to: u16,
}

/// What the user changed, kept in PeriHub's settings by the device's settings key and set again every
/// time the device connects. `None` and no remapping: the device's own.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ControlsWanted {
    pub smartshift: Option<SmartShift>,
    pub high_resolution: Option<bool>,
    pub wheel_inverted: Option<bool>,
    pub thumb_inverted: Option<bool>,
    pub remaps: Vec<Remap>,
    /// The older high-resolution scrolling switch (0x2120).
    pub hires_scrolling: Option<bool>,
    /// The Fn key swap, on a keyboard that may forget it (see [`FnSwap::kept_by_keyboard`]).
    pub fn_media_first: Option<bool>,
    /// What the Fn key swap was before PeriHub first changed it: a keyboard that keeps PeriHub's state reports that at the
    /// next connection, not its own. Nothing is set from this until the user asks for the keyboard's own.
    pub fn_original: Option<bool>,
    /// The backlight, only to put it back: PeriHub sets it once, when asked, never at a connection.
    pub backlight: Option<BacklightSet>,
    /// What the backlight was before PeriHub first changed it, as for [`Self::fn_original`].
    pub backlight_original: Option<BacklightSet>,
    /// The buttons PeriHub takes and what they do while it runs (see [`super::buttons`]).
    pub actions: Vec<ButtonRule>,
    /// What the settings above were before PeriHub first changed them (see [`own_before`]). Never set on the device
    /// until the user asks for its own settings.
    pub originals: Originals,
}

/// The device's own value of each wheel setting and remapping that [`ControlsWanted`] has (the Fn key swap has
/// [`ControlsWanted::fn_original`]). Settings saved by PeriHub 0.17 and earlier have none.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Originals {
    pub smartshift: Option<SmartShift>,
    pub high_resolution: Option<bool>,
    pub wheel_inverted: Option<bool>,
    pub thumb_inverted: Option<bool>,
    pub hires_scrolling: Option<bool>,
    pub remaps: Vec<Remap>,
}

fn remap_in(remaps: &[Remap], control: u16) -> Option<u16> {
    remaps.iter().find(|r| r.control == control).map(|r| r.to)
}

impl ControlsWanted {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// The remapping of `control` kept here, if any.
    pub fn remap_of(&self, control: u16) -> Option<u16> {
        remap_in(&self.remaps, control)
    }

    /// Keeps the device's own values, from `own`, of the settings wanted here, and forgets those of the others. One
    /// that `own` does not have (it could not be read) stays as it was kept.
    pub fn keep_originals(&mut self, own: &ControlsWanted) {
        let old = std::mem::take(&mut self.originals);
        self.originals = Originals {
            smartshift: self.smartshift.and(own.smartshift.or(old.smartshift)),
            high_resolution: self.high_resolution.and(own.high_resolution.or(old.high_resolution)),
            wheel_inverted: self.wheel_inverted.and(own.wheel_inverted.or(old.wheel_inverted)),
            thumb_inverted: self.thumb_inverted.and(own.thumb_inverted.or(old.thumb_inverted)),
            hires_scrolling: self.hires_scrolling.and(own.hires_scrolling.or(old.hires_scrolling)),
            remaps: self
                .remaps
                .iter()
                .filter_map(|r| {
                    let to = own.remap_of(r.control).or(remap_in(&old.remaps, r.control))?;
                    Some(Remap { control: r.control, to })
                })
                .collect(),
        };
        if self.fn_media_first.is_some() {
            self.fn_original = own.fn_media_first.or(self.fn_original);
        }
    }
}

/// One change, as the page asks for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ControlChange {
    SmartShift {
        free_spin: bool,
        threshold: u8,
    },
    HiresWheel {
        high_resolution: bool,
        inverted: bool,
    },
    Thumbwheel {
        inverted: bool,
    },
    Remap {
        control: u16,
        to: u16,
    },
    /// 0x2120 on or off.
    HiresScrolling {
        on: bool,
    },
    /// The Fn key swap.
    FnSwap {
        media_first: bool,
    },
    /// A keyboard's version 4 backlight.
    Backlight {
        on: bool,
        level: u8,
    },
}

impl ControlChange {
    /// `wanted` with this change in it. A remapping to the control itself is no remapping.
    pub fn into_wanted(self, mut wanted: ControlsWanted) -> ControlsWanted {
        match self {
            Self::SmartShift { free_spin, threshold } => wanted.smartshift = Some(SmartShift { free_spin, threshold }),
            Self::HiresWheel { high_resolution, inverted } => {
                wanted.high_resolution = Some(high_resolution);
                wanted.wheel_inverted = Some(inverted);
            }
            Self::Thumbwheel { inverted } => wanted.thumb_inverted = Some(inverted),
            Self::HiresScrolling { on } => wanted.hires_scrolling = Some(on),
            Self::FnSwap { media_first } => wanted.fn_media_first = Some(media_first),
            Self::Backlight { on, level } => wanted.backlight = Some(BacklightSet { on, level }),
            Self::Remap { control, to } => {
                wanted.remaps.retain(|r| r.control != control);
                if to != control {
                    wanted.remaps.push(Remap { control, to });
                    wanted.remaps.sort_by_key(|r| r.control);
                }
            }
        }
        wanted
    }
}

fn hex(bytes: &[u8]) -> String {
    crate::peripheral::hex(bytes)
}

/// Whether the device lists one of the features this module reads.
pub fn any(features: &[u16]) -> bool {
    FEATURES.iter().any(|id| features.contains(id))
}

impl MouseControls {
    /// Reads the features of [`FEATURES`] that `features` lists, with read calls only. A device that
    /// went away gives the error; anything else that fails is kept in [`Self::read_errors`] or
    /// [`Self::office_errors`].
    pub fn read(dev: &mut HidppDevice, features: &[u16]) -> Result<Self> {
        let mut out = Self::default();
        let has = |id: u16| features.contains(&id);
        if has(feature::SMART_SHIFT_ENHANCED) || has(feature::SMART_SHIFT) {
            let read = out.smartshift(dev, has(feature::SMART_SHIFT_ENHANCED));
            out.smartshift = out.keep("SmartShift", read)?;
        }
        if has(feature::HIRES_WHEEL) {
            let read = out.hires(dev);
            out.hires_wheel = out.keep("high-resolution wheel (0x2121)", read)?;
        }
        if has(feature::THUMBWHEEL) {
            let read = out.thumb(dev);
            out.thumbwheel = out.keep("thumb wheel (0x2150)", read)?;
        }
        if has(feature::REPROG_CONTROLS_V4) {
            let read = out.read_controls(dev);
            out.controls = out.keep("buttons (0x1b04)", read)?.unwrap_or_default();
        }
        if has(feature::HIRES_SCROLLING) && !has(feature::HIRES_WHEEL) {
            let read = out.hires_scrolling_read(dev);
            out.hires_scrolling = out.keep_office("high-resolution scrolling (0x2120)", read)?;
        }
        if let Some(&id) =
            [feature::K375S_FN_INVERSION, feature::NEW_FN_INVERSION, feature::FN_INVERSION].iter().find(|&&id| has(id))
        {
            let read = fn_host(dev, id, has(feature::CHANGE_HOST)).and_then(|host| out.fn_swap_read(dev, id, host));
            out.fn_swap = out.keep_office("Fn key swap", read)?;
        }
        Ok(out)
    }

    /// Reads a keyboard's version 4 backlight, with read calls only. One that does not answer as documented is an
    /// office error, and is not changed.
    pub fn read_backlight(&mut self, dev: &mut HidppDevice) -> Result<()> {
        let read = dev.backlight_levels().and_then(|levels| self.backlight_read(dev, levels));
        self.backlight = self.keep_office("backlight (0x1982)", read)?;
        Ok(())
    }

    fn backlight_read(&mut self, dev: &mut HidppDevice, levels: u8) -> Result<BacklightV4> {
        let (now, reply) = dev.backlight_v4(levels)?;
        self.keep_reply("1982 function 0".into(), &reply);
        Ok(now)
    }

    /// Reads the wheels and the Fn key swap again, which the device's own buttons and keys can change (the button
    /// under the wheel switches between ratchet and free spin), as for [`Self::read`].
    pub fn refresh_wheels(&mut self, dev: &mut HidppDevice) -> Result<()> {
        if let Some(before) = self.smartshift {
            let read = self.smartshift(dev, before.enhanced);
            if let Some(now) = self.keep("SmartShift", read)? {
                self.smartshift = Some(now);
            }
        }
        if self.hires_wheel.is_some() {
            let read = self.hires(dev);
            if let Some(now) = self.keep("high-resolution wheel (0x2121)", read)? {
                self.hires_wheel = Some(now);
            }
        }
        if self.thumbwheel.is_some() {
            let read = self.thumb(dev);
            if let Some(now) = self.keep("thumb wheel (0x2150)", read)? {
                self.thumbwheel = Some(now);
            }
        }
        if self.hires_scrolling.is_some() {
            let read = self.hires_scrolling_read(dev);
            if let Some(now) = self.keep_office("high-resolution scrolling (0x2120)", read)? {
                self.hires_scrolling = Some(now);
            }
        }
        if let Some(before) = self.fn_swap {
            let read = self.fn_swap_read(dev, before.feature, before.host);
            if let Some(now) = self.keep_office("Fn key swap", read)? {
                self.fn_swap = Some(now);
            }
        }
        if let Some(before) = self.backlight {
            let read = self.backlight_read(dev, before.levels);
            if let Some(now) = self.keep_office("backlight (0x1982)", read)? {
                self.backlight = Some(now);
            }
        }
        Ok(())
    }

    fn keep<T>(&mut self, what: &str, read: Result<T>) -> Result<Option<T>> {
        Self::keep_in(&mut self.read_errors, what, read)
    }

    fn keep_office<T>(&mut self, what: &str, read: Result<T>) -> Result<Option<T>> {
        Self::keep_in(&mut self.office_errors, what, read)
    }

    fn keep_in<T>(errors: &mut Vec<String>, what: &str, read: Result<T>) -> Result<Option<T>> {
        match read {
            Ok(value) => Ok(Some(value)),
            Err(e @ (Error::Unreachable | Error::Hid(_))) => Err(e),
            Err(error) => {
                let line = format!("{what}: {error}");
                if !errors.contains(&line) {
                    errors.push(line);
                }
                Ok(None)
            }
        }
    }

    /// A call whose answer is kept for the test report (the first copy of each).
    fn call(&mut self, dev: &mut HidppDevice, id: u16, function: u8, params: &[u8], len: usize) -> Result<[u8; 16]> {
        let reply = dev.call(id, function, params)?;
        let asked = if params.is_empty() { String::new() } else { format!(" ({})", hex(params)) };
        self.keep_reply(format!("{id:04x} function {function}{asked}"), &reply[..len]);
        Ok(reply)
    }

    fn keep_reply(&mut self, key: String, reply: &[u8]) {
        let line = format!("{key}: {}", hex(reply));
        if let Some(old) = self.replies.iter_mut().find(|l| l.split(':').next() == Some(key.as_str())) {
            *old = line;
        } else {
            self.replies.push(line);
        }
    }

    fn smartshift(&mut self, dev: &mut HidppDevice, enhanced: bool) -> Result<SmartShiftNow> {
        let r = if enhanced {
            self.call(dev, feature::SMART_SHIFT_ENHANCED, 1, &[], 3)?
        } else {
            self.call(dev, feature::SMART_SHIFT, 0, &[], 3)?
        };
        let free_spin = match r[0] {
            1 => true,
            2 => false,
            other => return Err(Error::Protocol(format!("wheel mode {other}, not 1 (free spin) or 2 (ratchet)"))),
        };
        if r[1] == 0 {
            return Err(Error::Protocol("invalid SmartShift threshold 0".into()));
        }
        Ok(SmartShiftNow { free_spin, threshold: r[1], default_threshold: r[2], enhanced })
    }

    fn hires(&mut self, dev: &mut HidppDevice) -> Result<HiresWheel> {
        let caps = self.call(dev, feature::HIRES_WHEEL, 0, &[], 2)?;
        let mode = self.call(dev, feature::HIRES_WHEEL, 1, &[], 1)?[0];
        let has_ratchet_switch = caps[1] & 0x04 != 0;
        let ratchet = if has_ratchet_switch {
            Some(self.call(dev, feature::HIRES_WHEEL, 3, &[], 1)?[0] & 0x01 != 0)
        } else {
            None
        };
        Ok(HiresWheel {
            multiplier: caps[0],
            has_invert: caps[1] & 0x08 != 0,
            has_ratchet_switch,
            high_resolution: mode & 0x02 != 0,
            inverted: mode & 0x04 != 0,
            diverted: mode & 0x01 != 0,
            ratchet,
        })
    }

    fn hires_scrolling_read(&mut self, dev: &mut HidppDevice) -> Result<bool> {
        Ok(self.call(dev, feature::HIRES_SCROLLING, 0, &[], 2)?[0] & 0x01 != 0)
    }

    fn fn_swap_read(&mut self, dev: &mut HidppDevice, id: u16, host: Option<u8>) -> Result<FnSwap> {
        let media_first = match host {
            Some(host) => {
                let r = self.call(dev, id, 0, &[host], 4)?;
                verify(r[0] == host, "Fn key swap computer")?;
                r[1] & 0x01 != 0
            }
            None => self.call(dev, id, 0, &[], 2)?[0] & 0x01 != 0,
        };
        Ok(FnSwap { media_first, feature: id, host })
    }

    fn thumb(&mut self, dev: &mut HidppDevice) -> Result<Thumbwheel> {
        let r = self.call(dev, feature::THUMBWHEEL, 1, &[], 2)?;
        Ok(Thumbwheel { diverted: r[0] & 0x01 != 0, inverted: r[1] & 0x01 != 0 })
    }

    fn read_controls(&mut self, dev: &mut HidppDevice) -> Result<Vec<Control>> {
        let count = self.call(dev, feature::REPROG_CONTROLS_V4, 0, &[], 1)?[0];
        if count > MAX_CONTROLS {
            return Err(Error::Protocol(format!("{count} controls")));
        }
        let mut controls = Vec::new();
        for index in 0..count {
            let r = self.call(dev, feature::REPROG_CONTROLS_V4, 1, &[index], 9)?;
            let cid = u16::from_be_bytes([r[0], r[1]]);
            controls.push(Control {
                cid,
                task: u16::from_be_bytes([r[2], r[3]]),
                flags: u16::from(r[4]) | (u16::from(r[8]) << 8),
                position: r[5],
                group: r[6],
                group_mask: r[7],
                mapped_to: cid,
                reporting: None,
                targets: Vec::new(),
            });
        }
        for control in &mut controls {
            let cid = control.cid;
            let r = self.call(dev, feature::REPROG_CONTROLS_V4, 2, &cid.to_be_bytes(), 6)?;
            if u16::from_be_bytes([r[0], r[1]]) != cid {
                return Err(Error::Protocol(format!("control {cid:#06x} answered for another one")));
            }
            let remap = u16::from_be_bytes([r[3], r[4]]);
            control.mapped_to = if remap == 0 { cid } else { remap };
            control.reporting = Some(u16::from(r[2]) | (u16::from(r[5]) << 8));
        }
        let groups: Vec<(u8, u16)> = controls.iter().map(|c| (c.group, c.cid)).collect();
        for control in &mut controls {
            control.targets = targets(control, &groups);
        }
        Ok(controls)
    }
}

/// What `control` can be remapped to, from the groups of every control (`(group, cid)`): its own id first,
/// then those of the groups its mask has. None for the left button, or a control the device does not
/// say is reprogrammable.
fn targets(control: &Control, groups: &[(u8, u16)]) -> Vec<u16> {
    if control.cid == LEFT_BUTTON || control.flags & control_flag::REPROGRAMMABLE == 0 || control.group_mask == 0 {
        return Vec::new();
    }
    let mut out = vec![control.cid];
    for &(group, cid) in groups {
        let in_mask = (1..=8).contains(&group) && control.group_mask & (1 << (group - 1)) != 0;
        if in_mask && !out.contains(&cid) {
            out.push(cid);
        }
    }
    if out.len() == 1 { Vec::new() } else { out }
}

/// Sets the wheel's ratchet, through 0x2111 when `enhanced`. `threshold` 1 to 255 (255: always ratcheted).
pub fn set_smartshift(dev: &mut HidppDevice, s: SmartShift, enhanced: bool) -> Result<()> {
    if s.threshold == 0 {
        return Err(Error::Invalid("the SmartShift threshold goes from 1 to 255".into()));
    }
    let mode = if s.free_spin { 1 } else { 2 };
    // The third byte, the default threshold, is left as it is (0).
    let (feature, read) = if enhanced { (feature::SMART_SHIFT_ENHANCED, 1) } else { (feature::SMART_SHIFT, 0) };
    dev.call(feature, read + 1, &[mode, s.threshold, 0])?;
    verify(dev.call(feature, read, &[])?[..2] == [mode, s.threshold], "SmartShift")
}

/// A write acknowledgement alone does not establish that the setting changed.
fn verify(matches: bool, setting: &str) -> Result<()> {
    if matches {
        Ok(())
    } else {
        Err(Error::Protocol(format!("{setting}: read-back differs from the requested value")))
    }
}

fn reporting(dev: &mut HidppDevice, cid: u16) -> Result<[u8; 16]> {
    let r = dev.call(feature::REPROG_CONTROLS_V4, 2, &cid.to_be_bytes())?;
    verify(r[..2] == cid.to_be_bytes(), "button id")?;
    Ok(r)
}

/// Sets the wheel's resolution and direction, keeping its reporting target as `now` has it.
pub fn set_hires_wheel(dev: &mut HidppDevice, now: &HiresWheel, high_resolution: bool, inverted: bool) -> Result<()> {
    if inverted && !now.has_invert {
        return Err(Error::Invalid("this wheel cannot scroll the other way".into()));
    }
    let current = dev.call(feature::HIRES_WHEEL, 1, &[])?[0];
    let mode = (current & !0x06) | (u8::from(high_resolution) << 1) | (u8::from(inverted) << 2);
    dev.call(feature::HIRES_WHEEL, 2, &[mode])?;
    verify(dev.call(feature::HIRES_WHEEL, 1, &[])?[0] == mode, "scroll wheel")
}

/// Switches the older high-resolution scrolling (0x2120 function 1), then reads it back.
pub fn set_hires_scrolling(dev: &mut HidppDevice, on: bool) -> Result<()> {
    dev.call(feature::HIRES_SCROLLING, 1, &[u8::from(on)])?;
    verify((dev.call(feature::HIRES_SCROLLING, 0, &[])?[0] & 0x01 != 0) == on, "high-resolution scrolling")
}

/// The computer to name in the calls of 0x40A3: the one the keyboard says it is on (0x1814 function 0). `None` for the
/// other Fn swap features, which have one state.
fn fn_host(dev: &mut HidppDevice, id: u16, easy_switch: bool) -> Result<Option<u8>> {
    if id != feature::K375S_FN_INVERSION {
        return Ok(None);
    }
    if !easy_switch {
        return Ok(Some(CURRENT_HOST));
    }
    let now = dev.easy_switch()?;
    if now.current >= now.hosts {
        return Err(Error::Protocol(format!("computer {} of {}", now.current, now.hosts)));
    }
    Ok(Some(now.current))
}

/// Sets the Fn key swap (function 1 of the feature it was read from), then reads it back.
pub fn set_fn_swap(dev: &mut HidppDevice, now: &FnSwap, media_first: bool) -> Result<()> {
    let v = u8::from(media_first);
    if let Some(host) = now.host {
        dev.call(now.feature, 1, &[host, v])?;
        let r = dev.call(now.feature, 0, &[host])?;
        verify(r[0] == host && (r[1] & 0x01 != 0) == media_first, "Fn key swap")
    } else {
        dev.call(now.feature, 1, &[v])?;
        verify((dev.call(now.feature, 0, &[])?[0] & 0x01 != 0) == media_first, "Fn key swap")
    }
}

/// Turns a keyboard's version 4 backlight on or off and sets its level, then reads it back.
pub fn set_backlight(dev: &mut HidppDevice, now: &BacklightV4, set: BacklightSet) -> Result<()> {
    dev.set_backlight_v4(now.levels, set)
}

/// Sets the thumb wheel's direction, keeping its reporting mode as `now` has it.
pub fn set_thumbwheel(dev: &mut HidppDevice, _now: &Thumbwheel, inverted: bool) -> Result<()> {
    let current = dev.call(feature::THUMBWHEEL, 1, &[])?;
    let mode = [current[0], (current[1] & !1) | u8::from(inverted)];
    dev.call(feature::THUMBWHEEL, 2, &mode)?;
    verify(dev.call(feature::THUMBWHEEL, 1, &[])?[..2] == mode, "thumb wheel")
}

/// Remaps `control` to `to`, one of its targets (its own id: back to its own action). No reporting flag
/// is changed.
pub fn remap(dev: &mut HidppDevice, controls: &[Control], control: u16, to: u16) -> Result<()> {
    let found = controls.iter().find(|c| c.cid == control);
    let Some(found) = found.filter(|c| c.remappable()) else {
        return Err(Error::Invalid(format!("control {control:#06x} cannot be remapped")));
    };
    if !found.targets.contains(&to) {
        return Err(Error::Invalid(format!("control {control:#06x} cannot do what {to:#06x} does")));
    }
    let [c1, c2] = control.to_be_bytes();
    let [t1, t2] = to.to_be_bytes();
    dev.call(feature::REPROG_CONTROLS_V4, 3, &[c1, c2, 0, t1, t2])?;
    let r = reporting(dev, control)?;
    let mapped = u16::from_be_bytes([r[3], r[4]]);
    verify(mapped == to || (mapped == 0 && to == control), "button remap")
}

/// Diverts `control`'s presses to PeriHub (`on`), with the mouse's movement while it is held for a gesture button
/// (`raw_xy`), or gives them back. Never persistently, never the left button: see [`super::REPORTING_FLAGS_SENT`].
#[cfg(test)]
fn divert(dev: &mut HidppDevice, controls: &[Control], control: u16, on: bool, raw_xy: bool) -> Result<()> {
    if on {
        check_available(dev, controls, control, raw_xy)?;
    }
    set_diversion(dev, control, on, raw_xy)
}

pub(crate) fn check_available(dev: &mut HidppDevice, controls: &[Control], control: u16, raw_xy: bool) -> Result<()> {
    let Some(found) = controls.iter().find(|c| c.cid == control).filter(|c| c.divertable()) else {
        return Err(Error::Invalid(format!("control {control:#06x} cannot be taken by PeriHub")));
    };
    if raw_xy && !found.gesture() {
        return Err(Error::Invalid(format!("control {control:#06x} is not a gesture button")));
    }
    let before = reporting(dev, control)?[2];
    if before & 0x15 != 0 {
        return Err(Error::Invalid(format!("control {control:#06x} is already diverted")));
    }
    Ok(())
}

/// The control's presses go to software now (temporarily diverted, 0x1B04 function 2).
pub(crate) fn diverted(dev: &mut HidppDevice, control: u16) -> Result<bool> {
    Ok(reporting(dev, control)?[2] & 0x01 != 0)
}

/// The caller has either checked that the control is available or recorded ownership before trying the write.
pub(crate) fn set_diversion(dev: &mut HidppDevice, control: u16, on: bool, raw_xy: bool) -> Result<()> {
    let flags = match (on, raw_xy) {
        (true, false) => 0x03,
        (false, false) => 0x02,
        (true, true) => 0x33,
        (false, true) => 0x22,
    };
    let [c1, c2] = control.to_be_bytes();
    dev.call(feature::REPROG_CONTROLS_V4, 3, &[c1, c2, flags, 0, 0])?;
    let mask = if raw_xy { 0x11 } else { 1 };
    verify(reporting(dev, control)?[2] & mask == if on { mask } else { 0 }, "button diversion")
}

/// The thumb wheel's rotation goes to software now (0x2150 function 1, byte 0 bit 0).
pub(crate) fn thumb_diverted(dev: &mut HidppDevice) -> Result<bool> {
    Ok(dev.call(feature::THUMBWHEEL, 1, &[])?[0] & 0x01 != 0)
}

/// The thumb wheel can be taken: another program has not diverted it.
pub(crate) fn check_thumb_available(dev: &mut HidppDevice, now: &MouseControls) -> Result<()> {
    if now.thumbwheel.is_none() {
        return Err(Error::Invalid("this device has no thumb wheel PeriHub read".into()));
    }
    if thumb_diverted(dev)? {
        return Err(Error::Invalid("the thumb wheel is already diverted".into()));
    }
    Ok(())
}

/// Diverts the thumb wheel's rotation to PeriHub (`on`) or gives it back: 0x2150 function 2 with the reporting
/// bit set or cleared and the rest of what function 1 read (its direction) sent back as it was. Read back.
pub(crate) fn set_thumb_diversion(dev: &mut HidppDevice, on: bool) -> Result<()> {
    let current = dev.call(feature::THUMBWHEEL, 1, &[])?;
    let mode = [(current[0] & !0x01) | u8::from(on), current[1]];
    dev.call(feature::THUMBWHEEL, 2, &mode)?;
    verify(thumb_diverted(dev)? == on, "thumb wheel diversion")
}

/// What the device has now, as wanted settings: what PeriHub puts back.
pub fn own(now: &MouseControls) -> ControlsWanted {
    ControlsWanted {
        smartshift: now.smartshift.map(|s| SmartShift { free_spin: s.free_spin, threshold: s.threshold }),
        high_resolution: now.hires_wheel.map(|w| w.high_resolution),
        wheel_inverted: now.hires_wheel.map(|w| w.inverted),
        thumb_inverted: now.thumbwheel.map(|t| t.inverted),
        remaps: now
            .controls
            .iter()
            .filter(|c| c.remappable())
            .map(|c| Remap { control: c.cid, to: c.mapped_to })
            .collect(),
        hires_scrolling: now.hires_scrolling,
        fn_media_first: now.fn_swap.map(|f| f.media_first),
        fn_original: None,
        backlight: now.backlight.map(|b| BacklightSet { on: b.on, level: b.level }),
        backlight_original: None,
        actions: Vec::new(),
        originals: Originals::default(),
    }
}

/// The device's own settings, when it has just connected with `now` (see [`own`]) and PeriHub had set `saved` on it.
///
/// They are in the device's RAM: turned off and on it has its own again, while one that stayed on, as when only PeriHub
/// started again, still has PeriHub's. Nothing the device says tells the two apart, so each setting is judged by itself:
/// one that still has the value PeriHub set gives the original kept for it; any other value is the device's own now (it
/// started again, or another program set it), and an older original is not put back over it.
pub fn own_before(now: ControlsWanted, saved: &ControlsWanted) -> ControlsWanted {
    fn before<T: PartialEq>(now: Option<T>, set: Option<T>, original: Option<T>) -> Option<T> {
        if now.is_some() && now == set { original.or(now) } else { now }
    }
    let kept = &saved.originals;
    // By the threshold alone: the button under the wheel switches between ratchet and free spin at any time.
    let still_set = now.smartshift.map(|s| s.threshold) == saved.smartshift.map(|s| s.threshold);
    ControlsWanted {
        smartshift: now.smartshift.map(|s| kept.smartshift.filter(|_| still_set).unwrap_or(s)),
        high_resolution: before(now.high_resolution, saved.high_resolution, kept.high_resolution),
        wheel_inverted: before(now.wheel_inverted, saved.wheel_inverted, kept.wheel_inverted),
        thumb_inverted: before(now.thumb_inverted, saved.thumb_inverted, kept.thumb_inverted),
        hires_scrolling: before(now.hires_scrolling, saved.hires_scrolling, kept.hires_scrolling),
        fn_media_first: before(now.fn_media_first, saved.fn_media_first, saved.fn_original),
        remaps: now
            .remaps
            .iter()
            .map(|r| {
                let to = before(Some(r.to), saved.remap_of(r.control), remap_in(&kept.remaps, r.control));
                Remap { control: r.control, to: to.unwrap_or(r.to) }
            })
            .collect(),
        ..now
    }
}

/// Sets `wanted` on a device that has `now`: only what `wanted` has, and only what `now` read.
/// Returns what failed, by name; a device that went away gives the error.
pub fn apply(dev: &mut HidppDevice, now: &MouseControls, wanted: &ControlsWanted) -> Result<Vec<String>> {
    let mut failed = Vec::new();
    if wanted.smartshift.is_some() && now.smartshift.is_none() {
        failed.push("SmartShift state unavailable".into());
    }
    if (wanted.high_resolution.is_some() || wanted.wheel_inverted.is_some()) && now.hires_wheel.is_none() {
        failed.push("wheel state unavailable".into());
    }
    if wanted.thumb_inverted.is_some() && now.thumbwheel.is_none() {
        failed.push("thumb wheel state unavailable".into());
    }
    let mut check = |what: String, result: Result<()>| match result {
        Ok(()) => Ok(()),
        Err(e @ (Error::Unreachable | Error::Hid(_))) => Err(e),
        Err(error) => {
            failed.push(format!("{what}: {error}"));
            Ok(())
        }
    };
    if let (Some(s), Some(read)) = (wanted.smartshift, now.smartshift) {
        check("SmartShift".into(), set_smartshift(dev, s, read.enhanced))?;
    }
    if let Some(wheel) = now.hires_wheel
        && (wanted.high_resolution.is_some() || wanted.wheel_inverted.is_some())
    {
        let high = wanted.high_resolution.unwrap_or(wheel.high_resolution);
        let inverted = wanted.wheel_inverted.unwrap_or(wheel.inverted);
        check("wheel".into(), set_hires_wheel(dev, &wheel, high, inverted))?;
    }
    if let (Some(inverted), Some(thumb)) = (wanted.thumb_inverted, now.thumbwheel) {
        check("thumb wheel".into(), set_thumbwheel(dev, &thumb, inverted))?;
    }
    for r in &wanted.remaps {
        check(format!("control {:#06x}", r.control), remap(dev, &now.controls, r.control, r.to))?;
    }
    if let (Some(on), Some(_)) = (wanted.hires_scrolling, now.hires_scrolling) {
        check("high-resolution scrolling".into(), set_hires_scrolling(dev, on))?;
    }
    if let (Some(media_first), Some(f)) = (wanted.fn_media_first, now.fn_swap) {
        check("Fn key swap".into(), set_fn_swap(dev, &f, media_first))?;
    }
    if let (Some(set), Some(b)) = (wanted.backlight, now.backlight) {
        check("backlight".into(), set_backlight(dev, &b, set))?;
    }
    Ok(failed)
}

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::{Arc, Mutex};

    use super::super::tests::{FakeDevice, reply};
    use super::*;

    /// A mouse in slot 1 with the features of the MX Master 3S of issue #179 at the indexes it
    /// reported, and wheels and controls laid out as the sources describe them (the values are made
    /// up: the report did not read them). `sent` gets every change.
    pub(crate) struct SimMouse {
        pub ignore_thumb_write: bool,
        pub dpi: u16,
        pub smartshift: [u8; 3],
        pub wheel_mode: u8,
        pub thumb: [u8; 2],
        /// (cid, task, flags, group, group mask, remapped to, reporting flags)
        pub controls: Vec<(u16, u16, u16, u8, u8, u16, u8)>,
        /// 0x2120: on or off.
        pub hires_scrolling: u8,
        /// 0x40A0 and 0x40A2: media keys first or not.
        pub fn_state: u8,
        /// 0x40A3: the same for each computer, and the computer the device is on (0x1814).
        pub fn_hosts: [u8; 3],
        pub host: u8,
        /// 0x1982 version 4: function 0's answer, and whether a change is refused (error 2) or loses the delays.
        pub backlight: [u8; 16],
        pub backlight_refuses: bool,
        pub backlight_one_delay: bool,
        /// How many more reads find the backlight on its way to its level.
        pub backlight_fading: u8,
        /// A feature that answers every call with an error.
        pub no_answer: Option<u16>,
        /// How many times a control was asked about (0x1B04 functions 1 and 2).
        pub control_reads: usize,
        pub sent: Vec<Vec<u8>>,
        /// The feature at each index: [`MX_MASTER_3S`] unless a test changes it.
        pub features: Vec<u16>,
    }

    /// The feature at each index, as the MX Master 3S of issue #179 reported it.
    pub(crate) const MX_MASTER_3S: &[u16] = &[
        0x0000, 0x0001, 0x0003, 0x0005, 0x1D4B, 0x0020, 0x0021, 0x0007, 0x1004, 0x1B04, 0x1814, 0x1815, 0x2250, 0x2201,
        0x2110, 0x2121, 0x2150, 0x2251, 0x00C3,
    ];

    /// The backlight of the Alto Keys K98M of issue #583: on, level 3 of 8, delays 15, 30, 300 and 30 s.
    pub(crate) const K98M_BACKLIGHT: [u8; 16] = [1, 0x25, 0x45, 3, 0, 3, 3, 0, 6, 0, 0x3C, 0, 6, 0, 0, 0];

    impl SimMouse {
        pub(crate) fn new() -> Self {
            Self {
                ignore_thumb_write: false,
                dpi: 1000,
                smartshift: [2, 10, 10],
                wheel_mode: 0x00,
                thumb: [0, 0],
                controls: vec![
                    // Left and right: no group mask.
                    (0x0050, 0x0038, 0x01, 0, 0, 0, 0),
                    (0x0051, 0x0039, 0x01, 0, 0, 0, 0),
                    // Middle, back, forward: group 3, remappable among it.
                    (0x0052, 0x003A, 0x31, 3, 0x04, 0, 0),
                    (0x0053, 0x003C, 0x31, 3, 0x04, 0, 0),
                    (0x0056, 0x003E, 0x31, 3, 0x04, 0, 0),
                    // The gesture button (raw XY), diverted by another program, and the mode button.
                    (0x00C3, 0x00A9, 0x131, 4, 0x04, 0, 0x01),
                    (0x00C4, 0x00AA, 0x31, 4, 0x04, 0, 0),
                ],
                hires_scrolling: 0,
                fn_state: 0,
                fn_hosts: [0; 3],
                host: 0,
                backlight: K98M_BACKLIGHT,
                backlight_refuses: false,
                backlight_one_delay: false,
                backlight_fading: 0,
                no_answer: None,
                control_reads: 0,
                sent: Vec::new(),
                features: MX_MASTER_3S.to_vec(),
            }
        }

        pub(crate) fn answer(&mut self, request: &[u8]) -> Option<Vec<u8>> {
            let (index, function) = (request[2] as usize, request[3] >> 4);
            let p = &request[4..];
            if self.no_answer.is_some_and(|id| self.features.get(index) == Some(&id)) {
                return None;
            }
            if self.features.get(index) == Some(&0x1B04) && matches!(function, 1 | 2) {
                self.control_reads += 1;
            }
            let payload: Vec<u8> = match (self.features.get(index).copied()?, function) {
                (0x0000, 0) => {
                    let id = u16::from_be_bytes([p[0], p[1]]);
                    vec![self.features.iter().position(|&f| f == id).unwrap_or(0) as u8]
                }
                (0x0000, 1) => vec![4, 5, p[2]],
                (0x2110, 0) | (0x2111, 1) => self.smartshift.to_vec(),
                (0x2110, 1) | (0x2111, 2) => {
                    self.sent.push(request.to_vec());
                    if p[0] != 0 {
                        self.smartshift[0] = p[0];
                    }
                    if p[1] != 0 {
                        self.smartshift[1] = p[1];
                    }
                    vec![]
                }
                (0x2121, 0) => vec![15, 0x0C],
                (0x2121, 1) => vec![self.wheel_mode],
                (0x2121, 2) => {
                    self.sent.push(request.to_vec());
                    self.wheel_mode = p[0];
                    vec![p[0]]
                }
                (0x2121, 3) => vec![1],
                (0x2150, 1) => self.thumb.to_vec(),
                (0x2150, 2) => {
                    self.sent.push(request.to_vec());
                    if !self.ignore_thumb_write {
                        self.thumb = [p[0], p[1]];
                    }
                    vec![]
                }
                (0x1B04, 0) => vec![self.controls.len() as u8],
                (0x1B04, 1) => {
                    let (cid, task, flags, group, mask, _, _) = *self.controls.get(p[0] as usize)?;
                    let [high, low] = flags.to_be_bytes();
                    [&cid.to_be_bytes()[..], &task.to_be_bytes(), &[low, 0, group, mask, high]].concat()
                }
                (0x1B04, 2) => {
                    let cid = u16::from_be_bytes([p[0], p[1]]);
                    let c = self.controls.iter().find(|c| c.0 == cid)?;
                    [&cid.to_be_bytes()[..], &[c.6], &c.5.to_be_bytes(), &[0]].concat()
                }
                (0x1B04, 3) => {
                    self.sent.push(request.to_vec());
                    let cid = u16::from_be_bytes([p[0], p[1]]);
                    let to = u16::from_be_bytes([p[3], p[4]]);
                    let c = self.controls.iter_mut().find(|c| c.0 == cid)?;
                    if to != 0 {
                        c.5 = if to == cid { 0 } else { to };
                    }
                    // Each reporting flag with its valid bit just above it.
                    for bit in [0x01u8, 0x04, 0x10] {
                        if p[2] & (bit << 1) != 0 {
                            c.6 = (c.6 & !bit) | (p[2] & bit);
                        }
                    }
                    p[..5].to_vec()
                }
                (0x1814, 0) => vec![3, self.host, 0],
                (0x2120, 0) => vec![self.hires_scrolling, 8],
                (0x2120, 1) => {
                    self.sent.push(request.to_vec());
                    self.hires_scrolling = p[0];
                    vec![p[0]]
                }
                (0x40A0 | 0x40A2, 0) => vec![self.fn_state, 1],
                (0x40A0 | 0x40A2, 1) => {
                    self.sent.push(request.to_vec());
                    self.fn_state = p[0];
                    vec![p[0], 1]
                }
                // As the MX Keys S of Solaar's issue 2280: computer ff always answers 0, and a change sent to it is
                // answered and ignored; each computer has its own state, by its number.
                (0x40A3, function @ (0 | 1)) => {
                    if function == 1 {
                        self.sent.push(request.to_vec());
                        if let Some(state) = self.fn_hosts.get_mut(p[0] as usize) {
                            *state = p[1];
                        }
                    }
                    vec![p[0], self.fn_hosts.get(p[0] as usize).copied().unwrap_or(0), 1, 1]
                }
                (0x1982, 0) => {
                    let mut now = self.backlight;
                    if !self.sent.is_empty() && self.backlight_fading > 0 {
                        self.backlight_fading -= 1;
                        now[5] /= 2;
                    }
                    now.to_vec()
                }
                (0x1982, 2) => vec![8],
                (0x1982, 1) => {
                    self.sent.push(request.to_vec());
                    if self.backlight_refuses {
                        let mut error = vec![0u8; 20];
                        error[..6].copy_from_slice(&[0x11, request[1], 0xFF, request[2], request[3], 2]);
                        return Some(error);
                    }
                    self.backlight[0] = p[0];
                    self.backlight[1] = p[1];
                    self.backlight[5] = if p[0] == 0 { 0 } else { p[3] };
                    self.backlight[6..14].copy_from_slice(&p[4..12]);
                    if self.backlight_one_delay {
                        self.backlight[6] = 6;
                    }
                    vec![]
                }
                // Battery and DPI as the report read them: 80 %, charging; 1000 DPI.
                (0x1004, 1) => vec![80, 0x08, 0x01, 0x01],
                (0x2201, 2) => vec![0, self.dpi.to_be_bytes()[0], self.dpi.to_be_bytes()[1], 0x03, 0xE8],
                (0x2201, 3) => {
                    self.dpi = u16::from_be_bytes([p[1], p[2]]);
                    self.sent.push(request.to_vec());
                    p[..3].to_vec()
                }
                _ => return None,
            };
            Some(reply(request, &payload))
        }
    }

    /// The device opened on the simulated mouse, the mouse, and every report written to it.
    type Opened = (HidppDevice, Arc<Mutex<SimMouse>>, Arc<Mutex<Vec<Vec<u8>>>>);

    fn open(mouse: SimMouse, read_only: bool) -> Opened {
        let state = Arc::new(Mutex::new(mouse));
        let sim = state.clone();
        let fake = FakeDevice::new(move |request| {
            let answer = sim.lock().unwrap().answer(request);
            // A function it does not have: HID++ 2.0 error 7 (invalid function).
            vec![answer.unwrap_or_else(|| {
                let mut error = vec![0u8; 20];
                error[..7].copy_from_slice(&[0x11, request[1], 0xFF, request[2], request[3], 0x07, 0]);
                error
            })]
        });
        let written = fake.written.clone();
        (HidppDevice::behind_receiver(fake, None, 1, read_only).unwrap(), state, written)
    }

    #[test]
    fn the_wheels_and_buttons_are_read_with_reads_only() {
        let (mut dev, _, written) = open(SimMouse::new(), true);
        let read = MouseControls::read(&mut dev, MX_MASTER_3S).unwrap();
        assert!(read.read_errors.is_empty(), "{:?}", read.read_errors);
        assert_eq!(
            read.smartshift,
            Some(SmartShiftNow { free_spin: false, threshold: 10, default_threshold: 10, enhanced: false })
        );
        let wheel = read.hires_wheel.unwrap();
        assert_eq!(wheel.multiplier, 15);
        assert!(wheel.has_invert && wheel.has_ratchet_switch && !wheel.high_resolution && !wheel.inverted);
        assert_eq!(wheel.ratchet, Some(true));
        assert_eq!(read.thumbwheel, Some(Thumbwheel { diverted: false, inverted: false }));
        let cids: Vec<u16> = read.controls.iter().map(|c| c.cid).collect();
        assert_eq!(cids, [0x50, 0x51, 0x52, 0x53, 0x56, 0xC3, 0xC4]);
        // Left and right cannot be remapped; back can do what middle and forward do.
        assert!(!read.controls[0].remappable() && !read.controls[1].remappable());
        assert_eq!(read.controls[3].targets, [0x53, 0x52, 0x56]);
        assert_eq!(read.controls[5].reporting, Some(reporting_flag::DIVERTED));
        // What the device says can be diverted, never the left button; only the gesture button with its movement.
        assert!(!read.controls[0].divertable() && !read.controls[1].divertable() && read.controls[3].divertable());
        assert!(read.controls[5].gesture() && !read.controls[3].gesture());
        assert!(read.replies.iter().any(|l| l == "2110 function 0: 02 0a 0a"), "{:?}", read.replies);
        // Only reads went out: on a read-only device anything else is refused before it is sent.
        for request in written.lock().unwrap().iter() {
            let (index, function) = (request[2] as usize, request[3] >> 4);
            let feature = MX_MASTER_3S[index];
            assert!(
                index == 0 || super::super::is_read_call(feature, function, &request[4..]),
                "{feature:#06x} function {function}"
            );
        }
    }

    /// `count` keys that only say what they are, as most of a keyboard's.
    pub(crate) fn keys(count: u16) -> Vec<(u16, u16, u16, u8, u8, u16, u8)> {
        (0..count).map(|i| (0x00C7 + i, 0x00A0 + i, 0x20, 0, 0, 0, 0)).collect()
    }

    #[test]
    fn all_the_controls_of_a_large_keyboard_are_read_and_fit_a_test_report() {
        // The MX Mechanical lists 41.
        for (count, all) in [(41, true), (u16::from(MAX_CONTROLS), true), (u16::from(MAX_CONTROLS) + 1, false)] {
            let mut keyboard = SimMouse::new();
            keyboard.controls = keys(count);
            let (mut dev, sim, _) = open(keyboard, true);
            let read = MouseControls::read(&mut dev, MX_MASTER_3S).unwrap();
            assert_eq!(read.read_errors.is_empty(), all, "{count}: {:?}", read.read_errors);
            assert_eq!(read.controls.len(), if all { usize::from(count) } else { 0 });
            assert_eq!(sim.lock().unwrap().control_reads, 2 * read.controls.len());
            assert!(read.replies.join("; ").len() < 6_500, "{count}: {}", read.replies.join("; ").len());
        }
    }

    #[test]
    fn an_answer_that_is_not_as_documented_is_an_error_not_a_value() {
        let mut mouse = SimMouse::new();
        mouse.smartshift = [7, 10, 10];
        let (mut dev, _, _) = open(mouse, true);
        let read = MouseControls::read(&mut dev, MX_MASTER_3S).unwrap();
        assert_eq!(read.smartshift, None);
        assert_eq!(read.read_errors.len(), 1, "{:?}", read.read_errors);
        assert!(read.read_errors[0].starts_with("SmartShift"));
    }

    #[test]
    fn changes_keep_what_another_program_set_and_send_no_reporting_flag() {
        let mut mouse = SimMouse::new();
        // Another program diverted the wheel and the thumb wheel.
        mouse.wheel_mode = 0x01;
        mouse.thumb = [1, 0];
        let (mut dev, state, _) = open(mouse, false);
        dev.grant(super::super::Access::Ram);
        let now = MouseControls::read(&mut dev, MX_MASTER_3S).unwrap();
        set_smartshift(&mut dev, SmartShift { free_spin: false, threshold: ALWAYS_RATCHET }, false).unwrap();
        set_hires_wheel(&mut dev, now.hires_wheel.as_ref().unwrap(), true, true).unwrap();
        set_thumbwheel(&mut dev, now.thumbwheel.as_ref().unwrap(), true).unwrap();
        remap(&mut dev, &now.controls, 0x53, 0x56).unwrap();
        let sent: Vec<Vec<u8>> = state.lock().unwrap().sent.iter().map(|r| r[2..9].to_vec()).collect();
        assert_eq!(
            sent,
            [
                vec![14, 0x1B, 2, 0xFF, 0, 0, 0],
                // Diverted as it was, high resolution, inverted.
                vec![15, 0x2B, 0x07, 0, 0, 0, 0],
                vec![16, 0x2B, 1, 1, 0, 0, 0],
                // Back does what forward does; flags byte 0.
                vec![9, 0x3B, 0x00, 0x53, 0, 0x00, 0x56],
            ]
        );
        let again = MouseControls::read(&mut dev, MX_MASTER_3S).unwrap();
        assert_eq!(again.controls[3].mapped_to, 0x56);
    }

    #[test]
    fn what_the_device_does_not_allow_is_refused_before_anything_is_sent() {
        let (mut dev, state, _) = open(SimMouse::new(), false);
        dev.grant(super::super::Access::Ram);
        let now = MouseControls::read(&mut dev, MX_MASTER_3S).unwrap();
        // The left button, a control to a group it does not list, a threshold of 0.
        assert!(remap(&mut dev, &now.controls, 0x50, 0x52).is_err());
        assert!(remap(&mut dev, &now.controls, 0x53, 0xC4).is_err());
        assert!(remap(&mut dev, &now.controls, 0x1234, 0x52).is_err());
        assert!(set_smartshift(&mut dev, SmartShift { free_spin: true, threshold: 0 }, false).is_err());
        // The left button is never taken, the back button has no movement to send.
        assert!(divert(&mut dev, &now.controls, 0x50, true, false).is_err());
        assert!(divert(&mut dev, &now.controls, 0x53, true, true).is_err());
        let mut no_invert = now.hires_wheel.unwrap();
        no_invert.has_invert = false;
        assert!(set_hires_wheel(&mut dev, &no_invert, true, true).is_err());
        assert!(state.lock().unwrap().sent.is_empty());
    }

    #[test]
    fn switching_the_computer_and_diverting_for_good_are_never_sent() {
        let (mut dev, _, written) = open(SimMouse::new(), false);
        dev.grant(super::super::Access::Full);
        assert!(dev.call(feature::CHANGE_HOST, 1, &[1]).is_err());
        // Persistently diverted, forced raw XY, analytics after the remapping, the left button diverted.
        assert!(dev.call(feature::REPROG_CONTROLS_V4, 3, &[0x00, 0x53, 0x0C, 0x00, 0x00]).is_err());
        assert!(dev.call(feature::REPROG_CONTROLS_V4, 3, &[0x00, 0xC3, 0xC0, 0x00, 0x00]).is_err());
        assert!(dev.call(feature::REPROG_CONTROLS_V4, 3, &[0x00, 0x53, 0x03, 0x00, 0x00, 0x03]).is_err());
        assert!(dev.call(feature::REPROG_CONTROLS_V4, 3, &[0x00, 0x50, 0x03, 0x00, 0x00]).is_err());
        // Refused before the feature's index is even asked.
        assert!(written.lock().unwrap().iter().all(|r| r[2] == 0), "{:02x?}", written.lock().unwrap());
    }

    #[test]
    fn a_read_only_device_gets_no_change_at_all() {
        let (mut dev, state, _) = open(SimMouse::new(), true);
        let now = MouseControls::read(&mut dev, MX_MASTER_3S).unwrap();
        assert!(set_smartshift(&mut dev, SmartShift { free_spin: true, threshold: 10 }, false).is_err());
        assert!(divert(&mut dev, &now.controls, 0x53, true, false).is_err());
        assert!(remap(&mut dev, &now.controls, 0x53, 0x56).is_err());
        assert!(state.lock().unwrap().sent.is_empty());
    }

    #[test]
    fn wanted_settings_are_kept_and_put_back() {
        let (mut dev, state, _) = open(SimMouse::new(), false);
        dev.grant(super::super::Access::Ram);
        let now = MouseControls::read(&mut dev, MX_MASTER_3S).unwrap();
        let first = own(&now);
        assert_eq!(first.smartshift, Some(SmartShift { free_spin: false, threshold: 10 }));
        assert_eq!(first.remap_of(0x53), Some(0x53));
        let wanted = ControlChange::Remap { control: 0x53, to: 0x56 }.into_wanted(ControlsWanted::default());
        let wanted = ControlChange::SmartShift { free_spin: true, threshold: 20 }.into_wanted(wanted);
        assert_eq!(wanted.remaps, [Remap { control: 0x53, to: 0x56 }]);
        assert!(apply(&mut dev, &now, &wanted).unwrap().is_empty());
        assert_eq!(state.lock().unwrap().smartshift[..2], [1, 20]);
        // Remapping a control to itself is no remapping any more.
        let back = ControlChange::Remap { control: 0x53, to: 0x53 }.into_wanted(wanted.clone());
        assert!(back.remaps.is_empty());
        // Putting back what was read first.
        assert!(apply(&mut dev, &now, &first).unwrap().is_empty());
        let m = state.lock().unwrap();
        assert_eq!(m.smartshift[..2], [2, 10]);
        assert_eq!(m.controls[3].5, 0, "back is back to its own action");
    }

    #[test]
    fn a_button_is_taken_and_given_back_with_its_valid_bits() {
        let mut mouse = SimMouse::new();
        mouse.controls[5].6 = 0;
        let (mut dev, state, _) = open(mouse, false);
        dev.grant(super::super::Access::Ram);
        let now = MouseControls::read(&mut dev, MX_MASTER_3S).unwrap();
        divert(&mut dev, &now.controls, 0x53, true, false).unwrap();
        divert(&mut dev, &now.controls, 0xC3, true, true).unwrap();
        divert(&mut dev, &now.controls, 0x53, false, false).unwrap();
        divert(&mut dev, &now.controls, 0xC3, false, true).unwrap();
        let sent: Vec<Vec<u8>> = state.lock().unwrap().sent.iter().map(|r| r[2..9].to_vec()).collect();
        assert_eq!(
            sent,
            [
                vec![9, 0x3B, 0x00, 0x53, 0x03, 0, 0],
                vec![9, 0x3B, 0x00, 0xC3, 0x33, 0, 0],
                vec![9, 0x3B, 0x00, 0x53, 0x02, 0, 0],
                vec![9, 0x3B, 0x00, 0xC3, 0x22, 0, 0],
            ]
        );
        let m = state.lock().unwrap();
        assert_eq!((m.controls[3].6, m.controls[5].6, m.controls[3].5), (0, 0, 0), "given back, remapping kept");
    }

    #[test]
    fn essential_mode_and_unknown_controls_cannot_be_diverted_even_when_advertised() {
        let mut mouse = SimMouse::new();
        for c in &mut mouse.controls {
            c.2 |= control_flag::DIVERTABLE;
        }
        let (mut dev, state, _) = open(mouse, false);
        dev.grant(super::super::Access::Ram);
        let now = MouseControls::read(&mut dev, MX_MASTER_3S).unwrap();
        for cid in [0x0050u16, 0x0051, 0x0052, 0x00c4, 0x1234] {
            assert!(check_available(&mut dev, &now.controls, cid, false).is_err());
            let [hi, lo] = cid.to_be_bytes();
            assert!(dev.call(feature::REPROG_CONTROLS_V4, 3, &[hi, lo, 0x03, 0, 0]).is_err());
        }
        assert!(state.lock().unwrap().sent.is_empty());
    }

    #[test]
    fn a_device_with_the_newer_smartshift_is_read_and_set_there() {
        let mut mouse = SimMouse::new();
        mouse.features[14] = 0x2111;
        let features = mouse.features.clone();
        let (mut dev, state, _) = open(mouse, false);
        dev.grant(super::super::Access::Ram);
        let now = MouseControls::read(&mut dev, &features).unwrap();
        let s = now.smartshift.unwrap();
        assert!(s.enhanced && !s.free_spin && s.threshold == 10);
        let wanted =
            ControlsWanted { smartshift: Some(SmartShift { free_spin: true, threshold: 30 }), ..Default::default() };
        assert!(apply(&mut dev, &now, &wanted).unwrap().is_empty());
        let m = state.lock().unwrap();
        assert_eq!(m.sent[0][2..7], [14, 0x2B, 1, 30, 0], "0x2111 function 2");
        assert_eq!(m.smartshift[..2], [1, 30]);
    }

    #[test]
    fn a_change_is_read_from_the_page_as_json() {
        let change: ControlChange = serde_json::from_str(r#"{"kind":"remap","control":83,"to":86}"#).unwrap();
        assert_eq!(change, ControlChange::Remap { control: 0x53, to: 0x56 });
        let change: ControlChange =
            serde_json::from_str(r#"{"kind":"smart_shift","free_spin":false,"threshold":255}"#).unwrap();
        assert_eq!(change, ControlChange::SmartShift { free_spin: false, threshold: 255 });
    }

    #[test]
    fn the_thumb_wheel_is_diverted_and_given_back_keeping_its_direction() {
        let mut mouse = SimMouse::new();
        mouse.thumb = [0, 1];
        let (mut dev, sim, _) = open(mouse, false);
        dev.grant(super::super::Access::Ram);
        let now = MouseControls::read(&mut dev, MX_MASTER_3S).unwrap();
        check_thumb_available(&mut dev, &now).unwrap();
        set_thumb_diversion(&mut dev, true).unwrap();
        assert_eq!(sim.lock().unwrap().thumb, [1, 1], "diverted, still inverted");
        assert!(check_thumb_available(&mut dev, &now).is_err(), "taken already");
        set_thumb_diversion(&mut dev, false).unwrap();
        assert_eq!(sim.lock().unwrap().thumb, [0, 1]);
        // A mouse that ignores the write: the read-back tells.
        sim.lock().unwrap().ignore_thumb_write = true;
        assert!(set_thumb_diversion(&mut dev, true).is_err());
    }

    #[test]
    fn action_ring_thumb_button_is_divertable_and_a_gesture_button() {
        let mut mouse = SimMouse::new();
        mouse.controls.push((0x01a0, 0x0109, 0x0531, 2, 3, 0, 0));
        let (mut dev, state, _) = open(mouse, false);
        dev.grant(super::super::Access::Ram);
        let now = MouseControls::read(&mut dev, MX_MASTER_3S).unwrap();
        let ring = now.controls.iter().find(|c| c.cid == 0x01a0).expect("0x01a0 present");
        assert!(ring.divertable() && ring.gesture());
        check_available(&mut dev, &now.controls, 0x01a0, true).unwrap();
        set_diversion(&mut dev, 0x01a0, true, true).unwrap();
        set_diversion(&mut dev, 0x01a0, false, true).unwrap();
        let sent: Vec<_> = state.lock().unwrap().sent.iter().map(|s| s[2..9].to_vec()).collect();
        assert_eq!(sent, [vec![9, 0x3B, 0x01, 0xA0, 0x33, 0, 0], vec![9, 0x3B, 0x01, 0xA0, 0x22, 0, 0]]);
    }

    /// What the simulated keyboard lists, with `fn_feature` for its Fn key swap.
    fn office_keyboard(fn_feature: u16) -> SimMouse {
        SimMouse { features: vec![0x0000, 0x0001, 0x1814, fn_feature], ..SimMouse::new() }
    }

    #[test]
    fn the_fn_keys_of_a_multi_computer_keyboard_are_read_and_set_for_the_computer_it_is_on() {
        let keyboard = SimMouse { host: 2, fn_hosts: [0, 0, 1], ..office_keyboard(0x40A3) };
        let features = keyboard.features.clone();
        let (mut dev, sim, _) = open(keyboard, false);
        let now = MouseControls::read(&mut dev, &features).unwrap().fn_swap.unwrap();
        assert_eq!(now, FnSwap { media_first: true, feature: 0x40A3, host: Some(2) });
        set_fn_swap(&mut dev, &now, false).unwrap();
        set_fn_swap(&mut dev, &now, true).unwrap();
        set_fn_swap(&mut dev, &now, false).unwrap();
        assert_eq!(sim.lock().unwrap().fn_hosts, [0, 0, 0]);
        let sent: Vec<_> = sim.lock().unwrap().sent.iter().map(|s| s[2..6].to_vec()).collect();
        assert_eq!(sent, [[3, 0x1B, 2, 0], [3, 0x1B, 2, 1], [3, 0x1B, 2, 0]]);
    }

    #[test]
    fn the_fn_keys_of_the_older_keyboards_have_one_state() {
        for id in [0x40A0, 0x40A2] {
            let keyboard = office_keyboard(id);
            let features = keyboard.features.clone();
            let (mut dev, sim, _) = open(keyboard, false);
            let now = MouseControls::read(&mut dev, &features).unwrap().fn_swap.unwrap();
            assert_eq!(now, FnSwap { media_first: false, feature: id, host: None });
            set_fn_swap(&mut dev, &now, true).unwrap();
            assert_eq!(sim.lock().unwrap().fn_state, 1);
        }
    }

    #[test]
    fn office_options_are_kept() {
        let wanted = ControlChange::FnSwap { media_first: true }.into_wanted(ControlsWanted::default());
        assert_eq!(wanted.fn_media_first, Some(true));
        let wanted = ControlChange::HiresScrolling { on: false }.into_wanted(wanted);
        assert_eq!(wanted.hires_scrolling, Some(false));
        assert!(!wanted.is_empty());
        // The page sends them by these names.
        let c: ControlChange = serde_json::from_str(r#"{"kind":"fn_swap","media_first":true}"#).unwrap();
        assert_eq!(c, ControlChange::FnSwap { media_first: true });
        let c: ControlChange = serde_json::from_str(r#"{"kind":"hires_scrolling","on":true}"#).unwrap();
        assert_eq!(c, ControlChange::HiresScrolling { on: true });
        // Settings saved before these options still load.
        let old: ControlsWanted = serde_json::from_str(r#"{"high_resolution":true}"#).unwrap();
        assert_eq!((old.fn_media_first, old.hires_scrolling), (None, None));
        // own() carries what was read.
        let now = MouseControls {
            hires_scrolling: Some(true),
            fn_swap: Some(FnSwap { media_first: false, feature: feature::K375S_FN_INVERSION, host: Some(0) }),
            ..Default::default()
        };
        let own = own(&now);
        assert_eq!((own.hires_scrolling, own.fn_media_first), (Some(true), Some(false)));
        assert!(any(&[feature::NEW_FN_INVERSION]) && any(&[feature::HIRES_SCROLLING]));
    }
}
