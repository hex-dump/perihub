//! The devices and settings game lighting may use: an explicit list.
//!
//! **Game events arrive many times a minute, for hours. Nothing that is written to a device's memory (flash) may
//! be sent on one.** A device takes part only if the way PeriHub sets its colour is one that the device forgets at
//! power off, and each line below says why that is known. Anything uncertain is left out. A device that PeriHub
//! lists here is also only used if the setting is really there, a colour and not remembered (see
//! [`sink_for`]), so a driver that changed would drop out by itself, and the tests check every model.
//!
//! Left out on purpose: every Logitech device (HID++ lighting is stored in the onboard profile, or driven
//! with host mode that is its own experimental feature), Corsair (PeriHub's experimental lighting must be
//! confirmed by the user within seconds or it is switched off), SteelSeries mice (the generated settings of each model
//! were not checked one by one), the lighting effects of Razer keyboards (stored in the keyboard), and all the
//! other brands: nobody has checked them for this use yet.

use std::time::Duration;

use crate::peripheral::steelseries_apex::{
    ALL_ID as APEX_ALL, ONBOARD_ID as APEX_ONBOARD, ONBOARD_NAME as APEX_ONBOARD_NAME,
};
use crate::peripheral::{BlindKind, PeripheralInfo, Protocol};

/// How the device is driven.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sink {
    /// The id of the colour setting sent for the whole device.
    pub id: &'static str,
    /// The choice that gives the device back to its own lighting, as (setting id, value).
    pub way_back: (&'static str, &'static str),
    /// The shortest time between two sends.
    pub min_interval: Duration,
}

/// The keyboard PeriHub drives itself (SteelSeries Apex 3 TKL): its lighting is output reports of colours per zone
/// that the keyboard shows until it is told otherwise and forgets at power off (the key map and the brightness are
/// the only things PeriHub stores in it, and game lighting touches neither). The way back is PeriHub's normal
/// lighting, or the app profile's.
pub const KEYBOARD_KEY: &str = "keyboard";
pub const KEYBOARD_INTERVAL: Duration = Duration::from_millis(100);

const PERIPHERAL_INTERVAL: Duration = Duration::from_millis(250);

/// Only volatile paths with a defined way back. Razer custom frames and Logitech G213
/// colours are volatile, but the drivers cannot restore their previous lighting.
fn sink_of(protocol: &Protocol) -> Option<Sink> {
    matches!(protocol, Protocol::SteelSeriesApex(_)).then_some(Sink {
        id: APEX_ALL,
        // Colour and return to onboard lighting use output reports 0x3A and 0x3B respectively.
        way_back: (APEX_ONBOARD, APEX_ONBOARD_NAME),
        min_interval: PERIPHERAL_INTERVAL,
    })
}

/// The sink of a connected device, if it may take part: a protocol on the list, and the setting is there, is a
/// colour, and is not one the device remembers.
pub fn sink_for(info: &PeripheralInfo) -> Option<Sink> {
    let model = crate::peripheral::find(info.vendor_id, info.product_id)?;
    let sink = sink_of(&model.protocol)?;
    let colour = info.blind.iter().any(|b| b.id == sink.id && b.kind == BlindKind::Color && !b.remembered);
    let (id, name) = sink.way_back;
    let way_back_ok = info.blind.iter().any(|b| {
        b.id == id
            && !b.remembered
            && matches!(&b.kind, BlindKind::Choice { values } if values.iter().any(|v| v == name))
    });
    (colour && way_back_ok).then_some(sink)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::peripheral::task::driver;

    /// Every model on the list has the setting, as a colour that is not remembered, and the way back as a choice.
    #[test]
    fn every_listed_model_sets_a_colour_the_device_forgets() {
        let mut listed = 0;
        for model in crate::peripheral::models() {
            let Some(sink) = sink_of(&model.protocol) else { continue };
            let settings = driver(model).blind_settings();
            let colour = settings.iter().find(|s| s.id == sink.id).expect("a volatile colour setting");
            listed += 1;
            assert_eq!(colour.kind, BlindKind::Color, "{} {}", model.brand, model.name);
            assert!(!colour.remembered, "{} {} remembers its colour: it is stored", model.brand, model.name);
            let (id, name) = sink.way_back;
            let back = settings.iter().find(|s| s.id == id).expect("the way back is a setting");
            assert!(matches!(&back.kind, BlindKind::Choice { values } if values.iter().any(|v| v == name)));
            assert!(!back.remembered);
        }
        assert_eq!(listed, 4);
    }

    #[test]
    fn nothing_but_the_listed_protocols_takes_part() {
        let others = crate::peripheral::models().filter(|m| sink_of(&m.protocol).is_none()).count();
        assert!(others > 0);
        // The volatile paths without a way back are excluded.
        assert!(
            crate::peripheral::models()
                .filter(|m| matches!(
                    m.protocol,
                    Protocol::LogitechG213 | Protocol::Razer(_) | Protocol::RazerKeyboard(_)
                ))
                .all(|m| sink_of(&m.protocol).is_none())
        );
    }
}
