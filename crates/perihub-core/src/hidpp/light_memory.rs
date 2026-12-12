//! What a Logitech keyboard keeps of its lighting in its own memory, and PeriHub sets only when the user saves
//! it: the effect it plays when it is turned on (startup) and off (shutdown), and how long it waits without use
//! before the lights dim and then turn off. Everything else PeriHub sends to a keyboard's lights stays in its RAM
//! (see [`super::host`]): the effect of a zone has no memory to go to on the keyboards that list 0x8071 version 4,
//! their zones tell "persistency not supported".
//!
//! What each call and byte means is in docs/protocols/logitech-keyboard-lighting.md, with its sources (Logitech's
//! specification of 0x8071, functions 3 and 7). A change is read back; the caller keeps what was there to put it
//! back (see `LogitechTask::save_light_memory`).

use serde::{Deserialize, Serialize};

use super::host::send;
use super::lighting::{PowerEffect, RgbEffects, SHUTDOWN, STARTUP};
use super::{Access, HidppDevice, feature};
use crate::color::Rgb;
use crate::error::{Error, Result};

/// A timer that never runs out: the lights stay as they are (0xFFFF in the specification).
pub const NEVER: u16 = 0xFFFF;

/// The settings a keyboard keeps. Every field is optional: as a request, the ones that are `None` are left alone;
/// as a reading, the ones the keyboard does not have are `None`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LightMemory {
    #[serde(default)]
    pub startup: Option<PowerEffect>,
    #[serde(default)]
    pub shutdown: Option<PowerEffect>,
    /// Seconds without use before the lights dim; [`NEVER`] for no dimming.
    #[serde(default)]
    pub idle_s: Option<u16>,
    /// Seconds from dimming to turning the lights off; [`NEVER`] for never.
    #[serde(default)]
    pub sleep_s: Option<u16>,
}

impl LightMemory {
    /// What was read of the keyboard when it connected.
    pub fn of(effects: &RgbEffects) -> Self {
        Self {
            startup: effects.startup.clone(),
            shutdown: effects.shutdown.clone(),
            idle_s: effects.idle_s,
            sleep_s: effects.sleep_s,
        }
    }

    /// Nothing to read or write.
    pub fn is_empty(&self) -> bool {
        self.startup.is_none() && self.shutdown.is_none() && self.idle_s.is_none() && self.sleep_s.is_none()
    }

    /// The fields of `self` that `other` has, as `other` says: what to put back after a change.
    pub fn only(&self, other: &Self) -> Self {
        Self {
            startup: other.startup.as_ref().and(self.startup.clone()),
            shutdown: other.shutdown.as_ref().and(self.shutdown.clone()),
            idle_s: other.idle_s.and(self.idle_s),
            sleep_s: other.sleep_s.and(self.sleep_s),
        }
    }

    /// The fields `self` has, over the ones `older` has: what to put back after two changes in a row.
    pub fn over(&self, older: &Self) -> Self {
        Self {
            startup: older.startup.clone().or_else(|| self.startup.clone()),
            shutdown: older.shutdown.clone().or_else(|| self.shutdown.clone()),
            idle_s: older.idle_s.or(self.idle_s),
            sleep_s: older.sleep_s.or(self.sleep_s),
        }
    }

    /// Puts what `new` has over what `self` has.
    pub fn apply(&mut self, new: &Self) {
        if new.startup.is_some() {
            self.startup = new.startup.clone();
        }
        if new.shutdown.is_some() {
            self.shutdown = new.shutdown.clone();
        }
        if new.idle_s.is_some() {
            self.idle_s = new.idle_s;
        }
        if new.sleep_s.is_some() {
            self.sleep_s = new.sleep_s;
        }
    }
}

fn parse(color: &str) -> Result<Rgb> {
    Rgb::from_hex(color).ok_or_else(|| Error::Invalid(format!("\"{color}\" is not a colour (#rrggbb)")))
}

/// What a request asks, with the colours in the form the keyboard's reply has, or why it is refused.
pub fn check(change: &LightMemory) -> Result<LightMemory> {
    if change.is_empty() {
        return Err(Error::Invalid("nothing to save".into()));
    }
    let effect = |e: &Option<PowerEffect>| -> Result<Option<PowerEffect>> {
        e.as_ref()
            .map(|e| {
                Ok(PowerEffect {
                    enabled: e.enabled,
                    colors: [parse(&e.colors[0])?.to_hex(), parse(&e.colors[1])?.to_hex()],
                })
            })
            .transpose()
    };
    for seconds in [change.idle_s, change.sleep_s].into_iter().flatten() {
        if seconds == 0 {
            return Err(Error::Invalid("a light timer is at least one second (or never)".into()));
        }
    }
    Ok(LightMemory {
        startup: effect(&change.startup)?,
        shutdown: effect(&change.shutdown)?,
        idle_s: change.idle_s,
        sleep_s: change.sleep_s,
    })
}

fn read_effect(dev: &mut HidppDevice, capability: u16) -> Result<PowerEffect> {
    let [high, low] = capability.to_be_bytes();
    Ok(PowerEffect::from_reply(&dev.call(feature::RGB_EFFECTS, 3, &[0, high, low])?))
}

/// The two timers, with the flags between them (none are defined, and PeriHub writes them back as it read them).
fn read_timers(dev: &mut HidppDevice) -> Result<([u8; 2], u16, u16)> {
    let r = dev.call(feature::RGB_EFFECTS, 7, &[0])?;
    Ok(([r[1], r[2]], u16::from_be_bytes([r[3], r[4]]), u16::from_be_bytes([r[5], r[6]])))
}

/// Reads the settings `which` has (the others stay `None`), with reads only.
pub fn read(dev: &mut HidppDevice, which: &LightMemory) -> Result<LightMemory> {
    let mut out = LightMemory::default();
    if which.startup.is_some() {
        out.startup = Some(read_effect(dev, STARTUP)?);
    }
    if which.shutdown.is_some() {
        out.shutdown = Some(read_effect(dev, SHUTDOWN)?);
    }
    if which.idle_s.is_some() || which.sleep_s.is_some() {
        let (_, idle, sleep) = read_timers(dev)?;
        out.idle_s = which.idle_s.map(|_| idle);
        out.sleep_s = which.sleep_s.map(|_| sleep);
    }
    Ok(out)
}

/// Writes the settings `change` has to the keyboard's memory and reads them back: what the keyboard keeps now,
/// or an error if it kept something else. Only for a keyboard opened with [`Access::Host`]; the access is the
/// same afterwards.
pub fn write(dev: &mut HidppDevice, change: &LightMemory) -> Result<LightMemory> {
    let change = check(change)?;
    if dev.access != Access::Host {
        return Err(Error::Invalid("PeriHub only reads this keyboard".into()));
    }
    dev.grant(Access::HostKeep);
    let done = write_granted(dev, &change);
    dev.grant(Access::Host);
    done
}

fn write_granted(dev: &mut HidppDevice, change: &LightMemory) -> Result<LightMemory> {
    for (capability, effect) in [(STARTUP, &change.startup), (SHUTDOWN, &change.shutdown)] {
        let Some(effect) = effect else { continue };
        let [high, low] = capability.to_be_bytes();
        let mut params = vec![1, high, low, if effect.enabled { 1 } else { 2 }];
        for color in &effect.colors {
            params.extend(parse(color)?.to_bytes());
        }
        send(dev, feature::RGB_EFFECTS, 3, &params)?;
    }
    if change.idle_s.is_some() || change.sleep_s.is_some() {
        let (flags, idle, sleep) = read_timers(dev)?;
        if flags != [0, 0] {
            return Err(Error::Invalid("this keyboard's light timers have flags PeriHub does not know".into()));
        }
        let [idle_high, idle_low] = change.idle_s.unwrap_or(idle).to_be_bytes();
        let [sleep_high, sleep_low] = change.sleep_s.unwrap_or(sleep).to_be_bytes();
        send(dev, feature::RGB_EFFECTS, 7, &[1, 0, 0, idle_high, idle_low, sleep_high, sleep_low])?;
    }
    let kept = read(dev, change)?;
    // A disabled effect keeps its colours only if the keyboard says so: they are compared when it is on.
    let same = |asked: &Option<PowerEffect>, got: &Option<PowerEffect>| match (asked, got) {
        (Some(a), Some(g)) => a.enabled == g.enabled && (!a.enabled || a.colors == g.colors),
        (None, _) => true,
        (Some(_), None) => false,
    };
    if !same(&change.startup, &kept.startup)
        || !same(&change.shutdown, &kept.shutdown)
        || kept.idle_s != change.idle_s.or(kept.idle_s)
        || kept.sleep_s != change.sleep_s.or(kept.sleep_s)
    {
        return Err(Error::Protocol("the keyboard did not keep what was written to it".into()));
    }
    Ok(kept)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hidpp::host::tests::{Keyboard, Pending, calls, keyboard_read_only};
    use crate::hidpp::{Access, is_read_call};
    use std::sync::{Arc, Mutex};

    fn pink() -> PowerEffect {
        PowerEffect { enabled: true, colors: ["#ff0081".into(), "#80AAFF".into()] }
    }

    /// A keyboard that has the startup effect off and the timers of a G915 X LS (60 s, then 270 s), in host access.
    fn keyboard() -> (HidppDevice, Arc<Mutex<Keyboard>>, Pending) {
        let (mut dev, state, pending) = keyboard_read_only();
        {
            let mut k = state.lock().unwrap();
            k.effects.insert(STARTUP, vec![2, 0xFF, 0x00, 0x81, 0x80, 0xAA, 0xFF]);
            k.effects.insert(SHUTDOWN, vec![1, 0x10, 0x20, 0x30, 0x40, 0x50, 0x60]);
            k.timers = [0, 0, 0, 60, 1, 0x0E];
        }
        dev.grant(Access::Host);
        (dev, state, pending)
    }

    #[test]
    fn the_effects_and_timers_are_written_as_the_specification_says_and_read_back() {
        let (mut dev, state, _) = keyboard();
        let change = LightMemory { startup: Some(pink()), idle_s: Some(600), ..LightMemory::default() };
        let kept = write(&mut dev, &change).unwrap();
        assert_eq!(
            kept,
            LightMemory {
                startup: Some(PowerEffect { enabled: true, colors: ["#ff0081".into(), "#80aaff".into()] }),
                idle_s: Some(600),
                ..LightMemory::default()
            }
        );
        assert_eq!(
            calls(&state),
            [
                // The startup effect on, with two colours; then the timers read (flags and the other timer are kept)
                // and written; then both read back.
                (feature::RGB_EFFECTS, 3, vec![1, 0, 1, 1, 0xFF, 0, 0x81, 0x80, 0xAA, 0xFF]),
                (feature::RGB_EFFECTS, 7, vec![]),
                (feature::RGB_EFFECTS, 7, vec![1, 0, 0, 0x02, 0x58, 0x01, 0x0E]),
                (feature::RGB_EFFECTS, 3, vec![0, 0, 1]),
                (feature::RGB_EFFECTS, 7, vec![]),
            ]
        );
        // The shutdown effect and the other timer were left alone.
        let k = state.lock().unwrap();
        assert_eq!(k.effects[&SHUTDOWN], [1, 0x10, 0x20, 0x30, 0x40, 0x50, 0x60]);
        assert_eq!(k.timers, [0, 0, 0x02, 0x58, 0x01, 0x0E]);
        // The access is what it was: nothing else that changes goes through.
        drop(k);
        assert!(dev.call(feature::RGB_EFFECTS, 9, &[1]).is_err());
        assert!(dev.call(feature::RGB_EFFECTS, 3, &[1, 0, 1, 1, 0, 0, 0, 0, 0, 0]).is_err());
    }

    #[test]
    fn the_shutdown_effect_is_written_with_its_own_capability() {
        let (mut dev, state, _) = keyboard();
        let off = PowerEffect { enabled: false, colors: ["#000000".into(), "#ffffff".into()] };
        let change = LightMemory { shutdown: Some(off.clone()), sleep_s: Some(NEVER), ..LightMemory::default() };
        let kept = write(&mut dev, &change).unwrap();
        assert_eq!((kept.shutdown, kept.sleep_s), (Some(off), Some(NEVER)));
        let sent = calls(&state);
        assert_eq!(sent[0], (feature::RGB_EFFECTS, 3, vec![1, 0, 0x40, 2, 0, 0, 0, 0xFF, 0xFF, 0xFF]));
        assert_eq!(sent[2], (feature::RGB_EFFECTS, 7, vec![1, 0, 0, 0, 60, 0xFF, 0xFF]));
    }

    #[test]
    fn a_keyboard_that_keeps_nothing_is_an_error() {
        let (mut dev, state, _) = keyboard();
        state.lock().unwrap().forgets = true;
        let change = LightMemory { startup: Some(pink()), ..LightMemory::default() };
        assert!(matches!(write(&mut dev, &change), Err(Error::Protocol(_))));
        let change = LightMemory { idle_s: Some(30), ..LightMemory::default() };
        assert!(matches!(write(&mut dev, &change), Err(Error::Protocol(_))));
    }

    #[test]
    fn what_is_asked_is_checked_before_anything_is_sent() {
        let (mut dev, state, _) = keyboard();
        let bad_colour = PowerEffect { enabled: true, colors: ["red".into(), "#ffffff".into()] };
        for change in [
            LightMemory::default(),
            LightMemory { startup: Some(bad_colour), ..LightMemory::default() },
            LightMemory { idle_s: Some(0), ..LightMemory::default() },
            LightMemory { sleep_s: Some(0), ..LightMemory::default() },
        ] {
            assert!(matches!(write(&mut dev, &change), Err(Error::Invalid(_))), "{change:?}");
        }
        // Timers with flags nobody documents are not touched.
        state.lock().unwrap().timers = [0, 1, 0, 60, 1, 0x0E];
        let change = LightMemory { idle_s: Some(30), ..LightMemory::default() };
        assert!(matches!(write(&mut dev, &change), Err(Error::Invalid(_))));
        assert!(calls(&state).iter().all(|c| is_read_call(c.0, c.1, &c.2)), "nothing but reads");
    }

    #[test]
    fn a_keyboard_that_is_only_read_is_never_written() {
        let (mut dev, state, _) = keyboard_read_only();
        let change = LightMemory { startup: Some(pink()), ..LightMemory::default() };
        assert!(matches!(write(&mut dev, &change), Err(Error::Invalid(_))));
        assert!(calls(&state).is_empty());
        let (mut dev, state, _) = keyboard();
        let _read_only = crate::writes::test::read_only_mode();
        assert!(matches!(write(&mut dev, &change), Err(Error::ReadOnly)));
        assert!(calls(&state).iter().all(|c| is_read_call(c.0, c.1, &c.2)), "nothing but reads");
    }

    #[test]
    fn what_to_put_back_comes_from_the_oldest_save() {
        let before_first = LightMemory { idle_s: Some(60), sleep_s: Some(270), ..LightMemory::default() };
        let before_second = LightMemory { idle_s: Some(600), startup: Some(pink()), ..LightMemory::default() };
        let back = before_second.over(&before_first);
        assert_eq!((back.idle_s, back.sleep_s, back.startup.is_some()), (Some(60), Some(270), true));
        let now = LightMemory { idle_s: Some(900), sleep_s: Some(1), ..LightMemory::default() };
        assert_eq!(now.only(&before_first), now);
        assert_eq!(now.only(&LightMemory { idle_s: Some(0), ..LightMemory::default() }).sleep_s, None);
    }
}
