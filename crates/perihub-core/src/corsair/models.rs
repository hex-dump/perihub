//! Corsair mice and keyboards PeriHub recognizes on their USB cable, from the tables in
//! `docs/protocols/corsair-bragi.md`. None has been tested on real hardware yet.

use serde::Serialize;

use super::LightingFormat;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Mouse,
    Keyboard,
}

/// Documented DPI bounds for a Bragi mouse (`docs/protocols/corsair-bragi.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct DpiRange {
    pub min: u16,
    pub max: u16,
    pub step: u16,
}

/// Polling rates supported on standard Bragi mice over their USB cable.
pub const POLLING_1000: &[u16] = &[125, 250, 500, 1000];
/// Polling rates supported on wired AXON 8000 Hz Bragi mice over their USB cable.
pub const POLLING_8000: &[u16] = &[125, 250, 500, 1000, 2000, 4000, 8000];

const DPI_STEP: u16 = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CorsairModel {
    pub product_id: u16,
    pub name: &'static str,
    pub kind: Kind,
    /// LEDs the lighting data covers; 0 for mice without lighting.
    pub leds: u8,
    /// Packet size in bytes: 64 on most mice, up to 1024 on keyboards.
    pub packet: usize,
    /// How it takes its lighting.
    pub lighting: LightingFormat,
    /// Documented DPI range for Bragi mice; `None` on keyboards, non-Bragi models, and models where
    /// sources disagree on the DPI property (`0x20` vs `0x21`/`0x22`).
    pub dpi: Option<DpiRange>,
    /// Documented USB-cable polling rates in Hz; empty on keyboards, receiver-only mice and models whose polling rate
    /// is left read-only.
    pub polling_rates_hz: &'static [u16],
}

const fn mouse(
    product_id: u16,
    name: &'static str,
    leds: u8,
    min_dpi: u16,
    max_dpi: u16,
    polling_rates_hz: &'static [u16],
) -> CorsairModel {
    CorsairModel {
        product_id,
        name,
        kind: Kind::Mouse,
        leds,
        packet: super::PACKET,
        lighting: LightingFormat::Planar,
        dpi: Some(DpiRange { min: min_dpi, max: max_dpi, step: DPI_STEP }),
        polling_rates_hz,
    }
}

/// A Bragi mouse whose DPI is left read-only (OpenLinkHub writes `0x20`, ckb-next writes `0x21`/`0x22`),
/// until real hardware reports confirm which property it uses.
const fn mouse_dpi_readonly(
    product_id: u16,
    name: &'static str,
    leds: u8,
    polling_rates_hz: &'static [u16],
) -> CorsairModel {
    CorsairModel {
        product_id,
        name,
        kind: Kind::Mouse,
        leds,
        packet: super::PACKET,
        lighting: LightingFormat::Planar,
        dpi: None,
        polling_rates_hz,
    }
}

/// A mouse with no Bragi DPI/polling support (e.g. SABRE V2 PRO, which uses a separate protocol).
const fn non_bragi_mouse(product_id: u16, name: &'static str) -> CorsairModel {
    CorsairModel {
        product_id,
        name,
        kind: Kind::Mouse,
        leds: 0,
        packet: super::PACKET,
        lighting: LightingFormat::Planar,
        dpi: None,
        polling_rates_hz: &[],
    }
}

const fn big(product_id: u16, name: &'static str, leds: u8, min_dpi: u16, max_dpi: u16) -> CorsairModel {
    CorsairModel {
        product_id,
        name,
        kind: Kind::Mouse,
        leds,
        packet: 128,
        lighting: LightingFormat::Planar,
        dpi: Some(DpiRange { min: min_dpi, max: max_dpi, step: DPI_STEP }),
        polling_rates_hz: POLLING_1000,
    }
}

const fn keyboard(product_id: u16, name: &'static str, packet: usize, leds: u8) -> CorsairModel {
    CorsairModel {
        product_id,
        name,
        kind: Kind::Keyboard,
        leds,
        packet,
        lighting: LightingFormat::Planar,
        dpi: None,
        polling_rates_hz: &[],
    }
}

/// A keyboard that refuses the usual lighting resource (status 0x06) and takes the interleaved one.
const fn interleaved(product_id: u16, name: &'static str, packet: usize, leds: u8) -> CorsairModel {
    CorsairModel {
        product_id,
        name,
        kind: Kind::Keyboard,
        leds,
        packet,
        lighting: LightingFormat::Interleaved,
        dpi: None,
        polling_rates_hz: &[],
    }
}

pub const MODELS: &[CorsairModel] = &[
    // DPI read-only: OpenLinkHub writes 0x20 while ckb-next writes 0x21/0x22.
    mouse_dpi_readonly(0x1B93, "KATAR PRO", 1, POLLING_1000),
    mouse(0x1BAC, "KATAR PRO XT", 1, 100, 18000, POLLING_1000),
    // DPI read-only: OpenLinkHub writes 0x20 while ckb-next writes 0x21/0x22.
    mouse_dpi_readonly(0x1B70, "M55 RGB PRO", 2, POLLING_1000),
    mouse(0x1B9E, "M65 RGB ULTRA", 3, 100, 26000, POLLING_8000),
    mouse(0x1BF0, "M75", 2, 100, 26000, POLLING_8000),
    mouse(0x1B79, "SABRE RGB PRO", 5, 100, 18000, POLLING_8000),
    mouse(0x1B7A, "SABRE PRO CS", 1, 100, 18000, POLLING_8000),
    // Wireless mice on their cable.
    mouse(0x1B4C, "IRONCLAW RGB WIRELESS", 6, 200, 18000, POLLING_1000),
    mouse(0x2B32, "IRONCLAW WIRELESS SE", 6, 100, 26000, POLLING_1000),
    mouse(0x1B80, "DARK CORE RGB PRO", 12, 100, 18000, POLLING_1000),
    mouse(0x1B7E, "DARK CORE RGB PRO SE", 12, 100, 18000, POLLING_1000),
    // DPI read-only: OpenLinkHub writes 0x20 while ckb-next writes 0x21/0x22.
    mouse_dpi_readonly(0x1B5E, "HARPOON RGB WIRELESS", 2, POLLING_1000),
    mouse(0x2B2E, "HARPOON V2", 2, 100, 26000, POLLING_1000),
    mouse(0x1BB5, "M65 RGB ULTRA WIRELESS", 2, 100, 26000, POLLING_1000),
    mouse(0x1BD6, "M65 RGB ULTRA WIRELESS", 2, 100, 26000, POLLING_1000),
    // Capped at 1000 Hz: Corsair's spec lists 1000 Hz max while OpenLinkHub lists up to 8000 Hz.
    mouse(0x1BF1, "M75 WIRELESS", 2, 100, 26000, POLLING_1000),
    mouse(0x2B08, "M75 WIRELESS", 2, 100, 26000, POLLING_1000),
    // Polling rate left read-only: OpenLinkHub sends an undocumented 0x01 0xc9 command before SET 0x01.
    mouse(0x1BF2, "M75 AIR WIRELESS", 1, 100, 26000, &[]),
    mouse(0x1BB8, "NIGHTSABRE WIRELESS", 15, 100, 26000, POLLING_1000),
    mouse(0x1BDB, "SCIMITAR RGB ELITE WIRELESS", 4, 100, 26000, POLLING_1000),
    mouse(0x2B22, "SCIMITAR ELITE WIRELESS SE", 4, 100, 33000, POLLING_1000),
    mouse(0x1B98, "SABRE RGB PRO WIRELESS", 4, 100, 26000, POLLING_1000),
    mouse(0x1BB2, "DARKSTAR RGB WIRELESS", 13, 100, 26000, POLLING_1000),
    // Non-Bragi protocol in OpenLinkHub: never send Bragi DPI or polling writes.
    non_bragi_mouse(0x2B28, "SABRE V2 PRO"),
    non_bragi_mouse(0x2B29, "SABRE V2 PRO MG"),
    non_bragi_mouse(0x2B25, "SABRE V2 PRO CF"),
    // 128-byte packets.
    big(0x1BE3, "SCIMITAR RGB ELITE", 5, 100, 18000),
    big(0x2B03, "M55", 1, 100, 16000),
    // Keyboards.
    keyboard(0x1BA4, "K55 PRO RGB", 64, 5),
    keyboard(0x1BA1, "K55 RGB PRO XT", 64, 137),
    keyboard(0x1BFE, "K55 CORE RGB", 64, 10),
    keyboard(0x2B05, "K55 CORE RGB", 64, 10),
    keyboard(0x2B20, "K55 CORE TKL RGB", 64, 8),
    keyboard(0x1B6E, "K57 RGB WIRELESS", 64, 137),
    keyboard(0x1BA0, "K60 RGB PRO", 64, 123),
    keyboard(0x1BAD, "K60 RGB PRO LP", 64, 123),
    // ckb-next counts 1bc7 among its K60 RGB PRO keyboards; OpenRGB lists it and the white one (1bed, also seen in a
    // user's lsusb) with the K60 RGB PRO LP's lighting zone. Packet and LEDs as the K60 RGB PRO, not checked on one, so
    // they are only read (see READ_ONLY).
    keyboard(0x1BC7, "K60 RGB PRO TKL", 64, 123),
    keyboard(0x1BED, "K60 RGB PRO TKL", 64, 123),
    keyboard(0x2B10, "K65 PLUS WIRELESS", 64, 123),
    keyboard(0x2B11, "K65 PLUS WIRELESS", 64, 123),
    keyboard(0x2B23, "K65 PLUS WIRELESS", 64, 123),
    keyboard(0x1BD7, "K65 PRO MINI", 128, 130),
    keyboard(0x1BAF, "K65 RGB MINI", 1024, 124),
    keyboard(0x1BC3, "K65 RGB MINI", 1024, 124),
    keyboard(0x1BCF, "K65 RGB MINI", 1024, 124),
    keyboard(0x1BFD, "K70 CORE RGB", 64, 123),
    keyboard(0x1BFF, "K70 CORE RGB", 64, 123),
    keyboard(0x2B0A, "K70 CORE RGB", 64, 123),
    keyboard(0x2B01, "K70 CORE TKL", 64, 125),
    keyboard(0x2B02, "K70 CORE TKL WIRELESS", 64, 123),
    interleaved(0x1BC0, "K70 MAX", 128, 142),
    keyboard(0x1BB3, "K70 PRO", 1024, 142),
    keyboard(0x1BC4, "K70 PRO", 1024, 142),
    keyboard(0x1BC6, "K70 PRO", 1024, 142),
    keyboard(0x1BD4, "K70 PRO", 1024, 142),
    keyboard(0x1BB6, "K70 PRO MINI WIRELESS", 1024, 130),
    keyboard(0x1BD3, "K70 PRO MINI WIRELESS", 1024, 130),
    // 131 LEDs and more hung a real one: see the page before raising this count.
    interleaved(0x2B14, "K70 PRO TKL", 256, 125),
    // Resource 0x01 planar stride is 193 LEDs (579 bytes; ckb-next issue #745 / led_bragi.c),
    // not OpenLinkHub's 130 (which is for resource 0x22). 1bb9 stays at 130 until 1b73 is confirmed.
    keyboard(0x1B73, "K70 RGB TKL", 1024, 193),
    keyboard(0x1BB9, "K70 RGB TKL CS", 1024, 130),
    keyboard(0x1B89, "K95 RGB PLATINUM XT", 64, 156),
    keyboard(0x1B7C, "K100 RGB", 1024, 194),
    keyboard(0x1B7D, "K100 RGB", 1024, 194),
    keyboard(0x1BC5, "K100 RGB", 1024, 194),
    keyboard(0x1BAB, "K100 AIR WIRELESS", 1024, 137),
    keyboard(0x2B04, "MAKR 75", 512, 137),
];

/// Keyboards PeriHub only reads: added from other projects' lists while no keyboard of this protocol is confirmed by a
/// tester yet (CONTRIBUTING.md, "New devices"). Once one is, their lighting can be opened as experimental.
pub const READ_ONLY: &[u16] = &[0x1BC7, 0x1BED];

/// Whether PeriHub only reads this model.
pub fn reads_only(product_id: u16) -> bool {
    READ_ONLY.contains(&product_id)
}

/// Wireless receivers (Slipstream and older ones of the same generation), from the protocol page.
pub const RECEIVERS: &[(u16, &str)] = &[
    (0x1BA6, "SLIPSTREAM WIRELESS USB Receiver"),
    (0x1BDC, "SLIPSTREAM WIRELESS USB Receiver"),
    (0x2B00, "SLIPSTREAM WIRELESS USB Receiver"),
    (0x1B65, "HARPOON RGB WIRELESS receiver"),
    (0x1B7F, "DARK CORE RGB PRO SE receiver"),
    (0x1B81, "DARK CORE RGB PRO receiver"),
    (0x1B66, "IRONCLAW RGB WIRELESS receiver"),
    (0x1B94, "KATAR PRO WIRELESS Gaming Dongle"),
];

/// Mice sold with a receiver of their own and no USB data cable: what answers behind that receiver
/// is always this mouse, whatever product id it reports. No lighting until one is tested; polling
/// rate is never written behind a receiver.
pub const OWN_RECEIVER_MICE: &[(u16, CorsairModel)] =
    &[(0x1B94, mouse(0x1B94, "KATAR PRO WIRELESS", 0, 200, 10000, &[]))];

/// The mouse behind `receiver`, if that receiver belongs to one mouse only.
pub fn behind_own_receiver(receiver: u16) -> Option<&'static CorsairModel> {
    OWN_RECEIVER_MICE.iter().find(|(id, _)| *id == receiver).map(|(_, model)| model)
}

pub fn is_receiver(product_id: u16) -> bool {
    RECEIVERS.iter().any(|&(id, _)| id == product_id)
}

pub fn find(product_id: u16) -> Option<&'static CorsairModel> {
    MODELS.iter().find(|m| m.product_id == product_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn product_ids_are_unique_and_sizes_are_known() {
        let mut ids: Vec<u16> = MODELS.iter().map(|m| m.product_id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), MODELS.len());
        assert!(MODELS.iter().all(|m| matches!(m.packet, 64 | 128 | 256 | 512 | 1024)));
        assert!(MODELS.iter().filter(|m| m.kind == Kind::Mouse).all(|m| m.leds <= 15));
    }

    #[test]
    fn the_models_only_read_are_known_and_named_on_the_page() {
        let page = include_str!("../../../../docs/protocols/corsair-bragi.md");
        assert!(READ_ONLY.iter().all(|&id| find(id).is_some()));
        let ids: Vec<String> = READ_ONLY.iter().map(|id| format!("`{id:04x}`")).collect();
        let line = format!("PeriHub only reads: {}.", ids.join(", "));
        assert!(page.contains(&line), "missing from the page: {line}");
    }

    #[test]
    fn only_the_models_the_page_names_take_the_interleaved_lighting() {
        let page = include_str!("../../../../docs/protocols/corsair-bragi.md");
        let ids: Vec<String> = MODELS
            .iter()
            .filter(|m| m.lighting == LightingFormat::Interleaved)
            .map(|m| format!("`{:04x}`", m.product_id))
            .collect();
        let line = format!("PeriHub writes resource `0x22` on: {}.", ids.join(", "));
        assert!(page.contains(&line), "missing from the page: {line}");
    }

    #[test]
    fn receivers_match_the_protocol_page() {
        let page = include_str!("../../../../docs/protocols/corsair-bragi.md");
        for (id, name) in RECEIVERS {
            assert!(page.contains(&format!("| {name} | `{id:04x}` |")), "{name} {id:04x}");
            assert!(find(*id).is_none(), "a receiver is not a device");
        }
    }

    #[test]
    fn a_mouse_with_its_own_receiver_is_known_by_the_receiver() {
        let page = include_str!("../../../../docs/protocols/corsair-bragi.md");
        for (receiver, m) in OWN_RECEIVER_MICE {
            assert!(is_receiver(*receiver));
            assert_eq!(behind_own_receiver(*receiver), Some(m));
            assert_eq!(m.leds, 0, "read-only until tested");
            let row = format!("| {} | `{:04x}` | {} |", m.name, receiver, m.packet);
            assert!(page.contains(&row), "missing from the page: {row}");
        }
        assert_eq!(behind_own_receiver(0x1BA6), None);
    }

    #[test]
    fn the_tables_match_the_protocol_page() {
        let page = include_str!("../../../../docs/protocols/corsair-bragi.md");
        for m in MODELS {
            let row = format!("| {} | `{:04x}` | {} | {} |", m.name, m.product_id, m.packet, m.leds);
            assert!(page.contains(&row), "missing from the page: {row}");
        }
    }

    #[test]
    fn dpi_and_polling_limits_match_the_protocol_rules() {
        for m in MODELS {
            if m.kind == Kind::Keyboard {
                assert_eq!(m.dpi, None, "keyboards have no DPI: {}", m.name);
                assert!(m.polling_rates_hz.is_empty(), "keyboards have no polling writes: {}", m.name);
                continue;
            }
            if matches!(m.product_id, 0x2B28 | 0x2B29 | 0x2B25) {
                assert_eq!(m.dpi, None, "SABRE V2 PRO is non-Bragi: {}", m.name);
                assert!(m.polling_rates_hz.is_empty(), "SABRE V2 PRO is non-Bragi: {}", m.name);
                continue;
            }
            if matches!(m.product_id, 0x1B93 | 0x1B70 | 0x1B5E) {
                assert_eq!(m.dpi, None, "DPI must stay read-only where sources disagree: {}", m.name);
                assert_eq!(m.polling_rates_hz, POLLING_1000, "{}", m.name);
                continue;
            }
            let dpi = m.dpi.unwrap_or_else(|| panic!("Bragi mouse missing DPI range: {}", m.name));
            assert!(dpi.min >= 100 && dpi.max <= 33000 && dpi.min < dpi.max, "{}: {dpi:?}", m.name);
            assert_eq!(dpi.step, 100, "{}", m.name);
            assert_eq!(dpi.min % dpi.step, 0, "{}", m.name);
            assert_eq!(dpi.max % dpi.step, 0, "{}", m.name);
            if m.product_id == 0x1BF2 {
                assert!(m.polling_rates_hz.is_empty(), "M75 AIR WIRELESS polling is read-only");
            } else if matches!(m.product_id, 0x1B9E | 0x1BF0 | 0x1B79 | 0x1B7A) {
                assert_eq!(m.polling_rates_hz, POLLING_8000, "{}", m.name);
            } else {
                assert_eq!(m.polling_rates_hz, POLLING_1000, "{}", m.name);
            }
        }
        for (_, m) in OWN_RECEIVER_MICE {
            assert!(m.polling_rates_hz.is_empty(), "receiver mice never write polling rate: {}", m.name);
        }
    }
}
