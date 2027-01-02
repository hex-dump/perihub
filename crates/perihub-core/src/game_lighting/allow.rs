//! The devices and settings game lighting may use: an explicit list.
//!
//! **Game events arrive many times a minute, for hours. Nothing that is written to a device's memory (flash) may
//! be sent on one.** A device takes part only if the way PeriHub sets its colour is one that the device forgets at
//! power off, **and** there is a known way to give the device back, and each line below says why both are known.
//! Anything uncertain is left out. A device that PeriHub lists here is also only used if the setting is really
//! there, a colour and not remembered (see [`sink_for`]), so a driver that changed would drop out by itself, and
//! the tests check every model.
//!
//! The Apex keyboards are the ones the maintainer's own hardware showed to work. Every other brand below is
//! **experimental**: off until the user picks the device on the Game lighting page (behind the "No warranty" box),
//! and nobody has tried it with a game yet.
//!
//! | Device | Colour (not saved) | Way back |
//! |---|---|---|
//! | SteelSeries Apex 3 TKL | output reports per zone, forgotten at power off | PeriHub's own lighting, or the app profile's |
//! | SteelSeries Apex Pro, 7, 7 TKL, 5, 9 TKL | direct lighting (`3a` on Gen 1; `40` on Apex 9 TKL, with `4b` init on Gen 3), lasts until told to go back | the "onboard lighting" choice (`3b`, or `41` on Gen 3) |
//! | Razer mice and keyboards | the custom frame, storage `00` | what PeriHub last sent (below) |
//! | Logitech G213 | one command at a time, never stored | what PeriHub last sent (below) |
//! | Corsair (tested models only) | software mode, one colour on every LED, keep-alive | hardware mode |
//!
//! "What PeriHub last sent": the way back is the setting PeriHub sent last to the device since it was connected
//! (its one colour, or the G213's lighting), and for a Razer keyboard also the effect the keyboard keeps in its
//! memory, which PeriHub remembers across sessions. It is read when the game takes the device and sent again
//! when the game lets go. A device PeriHub has sent nothing to is not offered: there is nothing to go back to.
//!
//! Left out on purpose, each for the reason given:
//! - **Logitech HID++ 0x8070 / 0x8071** (keyboards' host mode, mice's lights): host mode is a state of its own in
//!   PeriHub, with the user's wish saved in the settings, the look painted again every 100 ms, dimming when idle and
//!   a check for G HUB and Solaar; a game driving the same lights would fight it. On a mouse the lights are stored
//!   in the onboard profile, and the one RAM-only preview is a command-line check without a documented way back.
//! - **Corsair models nobody has confirmed**: in software mode a keyboard or mouse may stop typing or clicking (not
//!   known, see `docs/protocols/corsair-bragi.md`), and PeriHub's own page asks the user to confirm within 15
//!   seconds that it still works. A game cannot ask that, so only a model a tester confirmed takes part.
//! - SteelSeries mice (the generated settings of each model were not checked one by one), the lighting effects of
//!   Razer keyboards (stored in the keyboard; only used as the way back), and all the other brands: nobody has
//!   checked them for this use yet.

use std::time::Duration;

use serde::Serialize;

use super::state::Game;
use crate::peripheral::logitech_g213 as g213;
use crate::peripheral::razer;
use crate::peripheral::razer_keyboard as razer_kb;
use crate::peripheral::steelseries_apex::{
    ALL_ID as APEX_ALL, ONBOARD_ID as APEX_ONBOARD, ONBOARD_NAME as APEX_ONBOARD_NAME,
};
use crate::peripheral::{BlindKind, BlindValue, PeripheralInfo, Protocol};

/// The brand name of SteelSeries devices, as the device list shows it.
pub const STEELSERIES: &str = "SteelSeries";

/// Whether SteelSeries GG or Engine is on the computer, and in what state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GgState {
    /// Neither installed nor running.
    #[default]
    Absent,
    /// Installed (its folders exist) but not running.
    Installed,
    Running,
}

impl GgState {
    pub fn of(installed: bool, running: bool) -> Self {
        if running {
            Self::Running
        } else if installed {
            Self::Installed
        } else {
            Self::Absent
        }
    }
}

/// Where a game's state comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// Game State Integration of Counter-Strike 2 and Dota 2.
    Gsi,
    /// A GameSense-compatible client.
    GameSense,
}

impl Source {
    pub fn of(game: Game) -> Self {
        match game {
            Game::Cs2 | Game::Dota2 => Self::Gsi,
            Game::GameSense => Self::GameSense,
        }
    }
}

/// The maintainer's rule for SteelSeries GG: does it pause the lighting of a device of `brand` fed by `source`?
/// GG **running** pauses only SteelSeries devices, whatever the source (it drives them itself); the other brands
/// keep following the game. GG installed but not running pauses nothing here (see [`gamesense_allowed`]).
pub fn gg_pauses(gg: GgState, brand: &str, source: Source) -> bool {
    match (gg, source) {
        (GgState::Running, Source::Gsi | Source::GameSense) => brand == STEELSERIES,
        (GgState::Installed | GgState::Absent, _) => false,
    }
}

/// The GameSense-compatible interface is only on while GG is neither installed nor running: a game that finds PeriHub
/// there would not look for GG, and GG installed means the game is meant to talk to GG.
pub fn gamesense_allowed(gg: GgState) -> bool {
    gg == GgState::Absent
}

/// How the device is given back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WayBack {
    /// A choice of the device that puts it back to its own lighting, as (setting id, value).
    Choice { id: &'static str, name: &'static str },
    /// The setting PeriHub sent last among `ids` is sent again. `saved` is the setting the device keeps in its own
    /// memory and PeriHub remembers across sessions: it is the way back when nothing else is known.
    Resend { ids: &'static [&'static str], saved: Option<&'static str> },
}

/// What a game takes from a device, and how it gives it back: read when the game takes the device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Back {
    Choice(&'static str, &'static str),
    Resend(&'static str, BlindValue),
}

/// How the device is driven.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sink {
    /// The id of the colour setting sent for the whole device.
    pub id: &'static str,
    pub way_back: WayBack,
    /// The shortest time between two sends.
    pub min_interval: Duration,
    /// Not tried with a game yet: off until the user picks the device, behind the "No warranty" box.
    pub experimental: bool,
}

/// The keyboard PeriHub drives itself (SteelSeries Apex 3 TKL): its lighting is output reports of colours per zone
/// that the keyboard shows until it is told otherwise and forgets at power off (the key map and the brightness are
/// the only things PeriHub stores in it, and game lighting touches neither). The way back is PeriHub's normal
/// lighting, or the app profile's.
pub const KEYBOARD_KEY: &str = "keyboard";
pub const KEYBOARD_INTERVAL: Duration = Duration::from_millis(100);

const PERIPHERAL_INTERVAL: Duration = Duration::from_millis(250);
/// A Razer keyboard takes a report per row of its custom frame, then the one that shows it.
const RAZER_KEYBOARD_INTERVAL: Duration = Duration::from_millis(500);
pub const CORSAIR_INTERVAL: Duration = Duration::from_millis(250);

/// The ids of the G213's lighting settings: the colour of the whole keyboard, of an area, and the breathing colour,
/// and its effect. The speed and brightness are not lighting of their own: they change the effect sent last.
const G213_IDS: &[&str] =
    &[g213::ALL_ID, "area-1", "area-2", "area-3", "area-4", "area-5", g213::BREATHING_ID, g213::EFFECT_ID];

/// Only paths the device forgets, with a known way back.
fn sink_of(protocol: &Protocol) -> Option<Sink> {
    let sink = |id, way_back, min_interval, experimental| Sink { id, way_back, min_interval, experimental };
    match protocol {
        // Direct lighting (0x3A on Gen 1; 0x40 on Apex 9 TKL, with 0x4B init on Gen 3) and return to onboard
        // lighting (0x3B, or 0x41 on Gen 3).
        Protocol::SteelSeriesApex(_) => Some(sink(
            APEX_ALL,
            WayBack::Choice { id: APEX_ONBOARD, name: APEX_ONBOARD_NAME },
            PERIPHERAL_INTERVAL,
            false,
        )),
        // A custom frame with storage 00 (OpenRazer's own drawing): the mouse keeps its saved lighting under it, but
        // PeriHub cannot read which effect that is, so only what PeriHub itself sent can be sent again.
        Protocol::Razer(_) => {
            Some(sink(razer::COLOR, WayBack::Resend { ids: &[razer::COLOR], saved: None }, PERIPHERAL_INTERVAL, true))
        }
        // A keypad without verifiable stored effects can only restore a temporary frame.
        Protocol::RazerKeyboard(p) if p.change.is_some_and(|c| c.effects.offered == 0) => Some(sink(
            razer_kb::COLOR,
            WayBack::Resend { ids: &[razer_kb::COLOR], saved: None },
            RAZER_KEYBOARD_INTERVAL,
            true,
        )),
        // The same frame; the keyboard's own effect (stored with storage 01) is what PeriHub remembers.
        Protocol::RazerKeyboard(_) => Some(sink(
            razer_kb::COLOR,
            WayBack::Resend { ids: &[razer_kb::COLOR, razer_kb::EFFECT], saved: Some(razer_kb::EFFECT) },
            RAZER_KEYBOARD_INTERVAL,
            true,
        )),
        // Nothing a G213 is sent is stored (G213Colors and gdevd): sending PeriHub's last lighting again is the way back.
        Protocol::LogitechG213 => {
            Some(sink(g213::ALL_ID, WayBack::Resend { ids: G213_IDS, saved: None }, PERIPHERAL_INTERVAL, true))
        }
        _ => None,
    }
}

/// What to send to give the device back, read from what PeriHub knows of it now. `session`: the values PeriHub
/// sent since the device was connected can be trusted; after a game could not give the device back, they are the
/// game's own, and only what the device keeps in its memory is left.
pub fn way_back(info: &PeripheralInfo, sink: &Sink, session: bool) -> Option<Back> {
    let last = |id: &str| info.blind.iter().find(|b| b.id == id).and_then(|b| b.last.clone());
    match sink.way_back {
        WayBack::Choice { id, name } => Some(Back::Choice(id, name)),
        WayBack::Resend { ids, saved } => {
            let newest = session
                .then(|| {
                    info.blind_order.iter().rev().find_map(|sent| {
                        let id = *ids.iter().find(|id| *id == sent)?;
                        Some(Back::Resend(id, last(id)?))
                    })
                })
                .flatten();
            newest.or_else(|| {
                let id = saved?;
                Some(Back::Resend(id, last(id)?))
            })
        }
    }
}

/// The sink of a connected device, if it may take part: a protocol on the list, the setting is there, is a colour,
/// is not one the device remembers, and the way back is known.
pub fn sink_for(info: &PeripheralInfo, session: bool) -> Option<Sink> {
    let model = crate::peripheral::find(info.vendor_id, info.product_id)?;
    let sink = sink_of(&model.protocol)?;
    let colour = info.blind.iter().any(|b| b.id == sink.id && b.kind == BlindKind::Color && !b.remembered);
    let way_back_ok = match sink.way_back {
        WayBack::Choice { id, name } => info.blind.iter().any(|b| {
            b.id == id
                && !b.remembered
                && matches!(&b.kind, BlindKind::Choice { values } if values.iter().any(|v| v == name))
        }),
        WayBack::Resend { .. } => way_back(info, &sink, session).is_some(),
    };
    (colour && way_back_ok).then_some(sink)
}

/// A Corsair device that may take part: it has lights, and a tester confirmed the model on real hardware, so that
/// it is known to keep working in software mode. Its way back is hardware mode (or the colour of PeriHub's own
/// experimental lighting, if that was on).
pub fn corsair_may_take_part(info: &crate::corsair::device::CorsairInfo) -> bool {
    info.tested && info.leds > 0 && !info.read_only
}

/// How the settings name a Corsair device.
pub fn corsair_key(product_id: u16) -> String {
    format!("corsair-{product_id:04x}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::peripheral::task::driver;

    /// Every model on the list has the setting, as a colour that is not remembered, and a way back that exists.
    #[test]
    fn every_listed_model_sets_a_colour_the_device_forgets() {
        let mut listed = 0;
        for model in crate::peripheral::models() {
            let Some(sink) = sink_of(&model.protocol) else { continue };
            let settings = driver(model).blind_settings();
            // A Razer model without a custom frame (or one PeriHub does not change) has no colour setting: it is not
            // offered, which `sink_for` checks.
            let Some(colour) = settings.iter().find(|s| s.id == sink.id) else {
                assert!(matches!(model.protocol, Protocol::Razer(_) | Protocol::RazerKeyboard(_)), "{}", model.name);
                continue;
            };
            listed += 1;
            assert_eq!(colour.kind, BlindKind::Color, "{} {}", model.brand, model.name);
            assert!(!colour.remembered, "{} {} remembers its colour: it is stored", model.brand, model.name);
            match sink.way_back {
                WayBack::Choice { id, name } => {
                    let back = settings.iter().find(|s| s.id == id).expect("the way back is a setting");
                    assert!(matches!(&back.kind, BlindKind::Choice { values } if values.iter().any(|v| v == name)));
                    assert!(!back.remembered);
                    assert!(!sink.experimental, "the Apex way is the tried one");
                }
                WayBack::Resend { ids, saved } => {
                    assert!(sink.experimental);
                    for id in ids {
                        assert!(settings.iter().any(|s| s.id == *id), "{id} of {} {}", model.brand, model.name);
                    }
                    if let Some(saved) = saved {
                        assert!(
                            settings.iter().any(|s| s.id == saved && s.remembered),
                            "{saved} is kept by the device"
                        );
                    }
                }
            }
        }
        assert!(listed > 4);
    }

    #[test]
    fn the_g213_list_is_every_lighting_setting_but_the_speed_and_the_brightness() {
        let model = crate::peripheral::models().find(|m| matches!(m.protocol, Protocol::LogitechG213)).unwrap();
        let ids: Vec<&str> = driver(model).blind_settings().iter().map(|s| s.id).collect();
        assert_eq!(ids.len(), G213_IDS.len() + 2);
        assert!(G213_IDS.iter().all(|id| ids.contains(id)));
        assert!(g213::AREAS.iter().all(|(id, _)| G213_IDS.contains(id)));
    }

    #[test]
    fn nothing_but_the_listed_protocols_takes_part() {
        let others = crate::peripheral::models().filter(|m| sink_of(&m.protocol).is_none()).count();
        assert!(others > 0);
        // The other brands and the Logitech HID++ devices are left out, with the reasons at the top.
        assert!(
            crate::peripheral::models()
                .filter(|m| !matches!(
                    m.protocol,
                    Protocol::SteelSeriesApex(_)
                        | Protocol::LogitechG213
                        | Protocol::Razer(_)
                        | Protocol::RazerKeyboard(_)
                ))
                .all(|m| sink_of(&m.protocol).is_none())
        );
    }

    /// A device as the manager lists it, with the settings of the first model of the protocol that has any: only
    /// the list of settings and what was sent to them matter here.
    fn info_of(protocol: fn(&Protocol) -> bool) -> PeripheralInfo {
        let model = crate::peripheral::models()
            .find(|m| protocol(&m.protocol) && !driver(m).blind_settings().is_empty())
            .expect("a model");
        PeripheralInfo {
            key: format!("{:04x}:{:04x}", model.vendor_id, model.product_ids[0]),
            vendor_id: model.vendor_id,
            product_id: model.product_ids[0],
            brand: model.brand.to_string(),
            model: model.name.to_string(),
            kind: model.kind,
            source: "",
            tested: false,
            profiles: 1,
            firmware: None,
            battery: None,
            active_profile: None,
            active_dpi: None,
            readable: false,
            settings: Default::default(),
            limits: Default::default(),
            buttons: Vec::new(),
            details: Vec::new(),
            blind: driver(model).blind_settings(),
            sent: Vec::new(),
            changes_stay: false,
            editable: true,
            can_save: false,
            save_partial: false,
            problem: None,
            pending_undo: false,
            raw: Vec::new(),
            transcript: String::new(),
            layout: None,
            blind_order: Vec::new(),
            takes_over: false,
            taken_over: false,
            on_trial: false,
        }
    }

    fn sent(info: &mut PeripheralInfo, id: &'static str, value: BlindValue) {
        info.blind.iter_mut().find(|b| b.id == id).unwrap().last = Some(value);
        info.blind_order.retain(|i| *i != id);
        info.blind_order.push(id);
    }

    fn red() -> BlindValue {
        BlindValue::Color(crate::color::Rgb { r: 255, g: 0, b: 0 })
    }

    #[test]
    fn a_device_nothing_was_sent_to_has_no_way_back_and_is_not_offered() {
        let g213 = info_of(|p| matches!(p, Protocol::LogitechG213));
        assert!(sink_for(&g213, true).is_none());
        let razer = info_of(|p| matches!(p, Protocol::Razer(_)));
        assert!(sink_for(&razer, true).is_none());
        // The Apex has the choice to go back to: it is offered as it always was.
        let apex = info_of(|p| matches!(p, Protocol::SteelSeriesApex(_)));
        assert!(sink_for(&apex, true).is_some());
    }

    #[test]
    fn the_way_back_is_the_lighting_sent_last_and_the_g213_ignores_its_speed() {
        let mut info = info_of(|p| matches!(p, Protocol::LogitechG213));
        sent(&mut info, "area-2", red());
        sent(&mut info, g213::EFFECT_ID, BlindValue::Choice("Colour cycle".into()));
        sent(&mut info, g213::ALL_ID, red());
        let sink = sink_for(&info, true).expect("offered");
        assert_eq!(way_back(&info, &sink, true), Some(Back::Resend(g213::ALL_ID, red())));
        // Only the effect's speed sent after: the effect sent before it is still the lighting.
        sent(&mut info, g213::EFFECT_ID, BlindValue::Choice("Colour cycle".into()));
        sent(&mut info, "speed", BlindValue::Number(3000));
        assert_eq!(
            way_back(&info, &sink, true),
            Some(Back::Resend(g213::EFFECT_ID, BlindValue::Choice("Colour cycle".into())))
        );
    }

    #[test]
    fn after_a_game_could_not_give_a_device_back_only_what_the_device_keeps_is_trusted() {
        let mut info = info_of(|p| matches!(p, Protocol::RazerKeyboard(_)));
        let effect = BlindValue::Choice("kept".into());
        sent(&mut info, razer_kb::EFFECT, effect.clone());
        sent(&mut info, razer_kb::COLOR, red());
        let sink = sink_for(&info, true).unwrap();
        assert_eq!(way_back(&info, &sink, true), Some(Back::Resend(razer_kb::COLOR, red())));
        assert_eq!(way_back(&info, &sink, false), Some(Back::Resend(razer_kb::EFFECT, effect)));
        // A Razer mouse keeps nothing PeriHub can name.
        let mut mouse = info_of(|p| matches!(p, Protocol::Razer(_)));
        sent(&mut mouse, razer::COLOR, red());
        assert!(sink_for(&mouse, true).is_some());
        assert!(sink_for(&mouse, false).is_none());
    }

    #[test]
    fn steelseries_gg_pauses_only_steelseries_devices_and_only_while_it_runs() {
        for source in [Source::Gsi, Source::GameSense] {
            assert!(gg_pauses(GgState::Running, STEELSERIES, source));
            assert!(!gg_pauses(GgState::Running, "Razer", source));
            assert!(!gg_pauses(GgState::Running, "Corsair", source));
            assert!(!gg_pauses(GgState::Running, "Logitech", source));
            for gg in [GgState::Installed, GgState::Absent] {
                assert!(!gg_pauses(gg, STEELSERIES, source), "{gg:?}");
            }
        }
        assert!(gamesense_allowed(GgState::Absent));
        assert!(!gamesense_allowed(GgState::Installed));
        assert!(!gamesense_allowed(GgState::Running));
        assert_eq!(GgState::of(true, true), GgState::Running);
        assert_eq!(GgState::of(true, false), GgState::Installed);
        assert_eq!(GgState::of(false, false), GgState::Absent);
        assert_eq!(Source::of(Game::Cs2), Source::Gsi);
        assert_eq!(Source::of(Game::GameSense), Source::GameSense);
    }
}
