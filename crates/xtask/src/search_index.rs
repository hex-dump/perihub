//! site/catalog-index.json: unified generated search and detail catalog index,
//! grouped by model with deterministic ordering and per-variant fidelity.

use std::collections::{BTreeMap, BTreeSet};

use perihub_core::confirmed::{self, UsbConfirmation};
use perihub_core::peripheral::{Effect, Protocol, task};
use serde::Serialize;

use crate::catalog::{self, Access, Device, Kind, Level, Source};
use crate::docs;

pub const PATH: &str = "site/catalog-index.json";
pub const SCHEMA_VERSION: u32 = 1;

#[derive(Serialize)]
struct SearchIndex {
    schema_version: u32,
    about: &'static str,
    counts: Counts,
    models: Vec<ModelEntry>,
}

#[derive(Serialize)]
struct Counts {
    models: usize,
    records: usize,
    usb_ids: usize,
    brands: usize,
}

#[derive(Serialize)]
struct ModelEntry {
    id: String,
    brand: &'static str,
    name: String,
    full_name: String,
    aliases: Vec<String>,
    kind: Kind,
    family: &'static str,
    page: String,
    level: Level,
    ids: Vec<String>,
    variants: Vec<VariantEntry>,
}

#[derive(Serialize)]
struct VariantEntry {
    usb_ids: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    wireless_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    bluetooth_id: Option<String>,
    transports: Vec<&'static str>,
    linux: LinuxAccess,
    level: Level,
    #[serde(skip_serializing_if = "Option::is_none")]
    confirmed_by: Option<ConfirmedBy>,
    feature_evidence: FeatureEvidence,
    #[serde(skip_serializing_if = "Option::is_none")]
    note: Option<String>,
}

#[derive(Serialize)]
struct LinuxAccess {
    kind: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    interface: Option<i32>,
    open_by_default: bool,
}

#[derive(Serialize)]
struct ConfirmedBy {
    #[serde(skip_serializing_if = "Option::is_none")]
    login: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    issue: Option<u32>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    maintainer: bool,
    confirmed_ids: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Evidence {
    Confirmed,
    SupportedByDriver,
    NotApplicable,
    Unknown,
}

#[derive(Serialize)]
struct FeatureEvidence {
    read: Evidence,
    write_observed: Evidence,
    readback: Evidence,
    persistence_after_replug: Evidence,
    restore: Evidence,
}

fn level_rank(level: Level) -> u8 {
    match level {
        Level::Supported => 4,
        Level::ByMemoryFormat => 3,
        Level::Experimental => 2,
        Level::ReadOnly => 1,
        Level::Recognized => 0,
    }
}

fn linux_access(access: Access) -> LinuxAccess {
    match access {
        Access::Interface(i) => LinuxAccess { kind: "interface", interface: Some(i), open_by_default: true },
        Access::Whole => LinuxAccess { kind: "whole", interface: None, open_by_default: true },
        Access::ReceiverHidpp => LinuxAccess { kind: "receiver_hidpp", interface: None, open_by_default: true },
        Access::Closed => LinuxAccess { kind: "closed", interface: None, open_by_default: false },
    }
}

/// Who saved to this Logitech mouse through its LIGHTSPEED receiver, and the id it has there.
fn lightspeed_confirmation(d: &Device) -> Option<(&'static UsbConfirmation, u16)> {
    let wireless_id = d.wireless_id?;
    // The id the model is listed under: the cable's, or the receiver's on a mouse without a data cable.
    let model_id = d.product_ids.first().copied().unwrap_or(wireless_id);
    confirmed::lightspeed_confirmation(d.vendor_id, model_id).map(|c| (c, wireless_id))
}

fn variant_confirmed_by(d: &Device) -> Option<ConfirmedBy> {
    let mut matched: Vec<(&'static UsbConfirmation, String)> = Vec::new();
    let mut product_ids = d.product_ids.clone();
    product_ids.sort_unstable();
    product_ids.dedup();

    for id in product_ids {
        let entry =
            confirmed::USB.iter().chain(confirmed::BY_HAND).find(|c| c.vendor_id == d.vendor_id && c.product_id == id);
        if let Some(c) = entry {
            matched.push((c, format!("{:04x}:{id:04x}", d.vendor_id)));
        }
    }

    if let Some(bt) = d.bluetooth_id
        && let Some(c) = confirmed::BLUETOOTH.iter().find(|c| c.vendor_id == d.vendor_id && c.product_id == bt)
    {
        let full = format!("{:04x}:{bt:04x}", d.vendor_id);
        if !matched.iter().any(|(_, id)| id == &full) {
            matched.push((c, full));
        }
    }

    // A save through a receiver is credited only where no other id is: a report speaks for its own connection.
    if matched.is_empty()
        && let Some((c, id)) = lightspeed_confirmation(d)
    {
        matched.push((c, format!("{:04x}:{id:04x}", d.vendor_id)));
    }

    if matched.is_empty() {
        return None;
    }

    matched.sort_by(|a, b| a.1.cmp(&b.1));
    let first = matched[0].0;
    let confirmed_ids = matched.into_iter().map(|(_, id)| id).collect();
    Some(if first.issue == 0 {
        ConfirmedBy { login: None, issue: None, maintainer: true, confirmed_ids }
    } else {
        ConfirmedBy { login: Some(first.login), issue: Some(first.issue), maintainer: false, confirmed_ids }
    })
}

fn feature_evidence(d: &Device) -> FeatureEvidence {
    if d.level == Level::Recognized {
        return FeatureEvidence {
            read: Evidence::NotApplicable,
            write_observed: Evidence::NotApplicable,
            readback: Evidence::NotApplicable,
            persistence_after_replug: Evidence::NotApplicable,
            restore: Evidence::NotApplicable,
        };
    }

    if d.level == Level::ReadOnly {
        return FeatureEvidence {
            read: Evidence::SupportedByDriver,
            write_observed: Evidence::NotApplicable,
            readback: Evidence::NotApplicable,
            persistence_after_replug: Evidence::NotApplicable,
            restore: Evidence::NotApplicable,
        };
    }

    match d.model {
        Source::Logitech => {
            let bt_confirmed = d.bluetooth_id.is_some_and(|bt| confirmed::bluetooth_confirmed(d.vendor_id, bt));
            if d.level == Level::Supported {
                FeatureEvidence {
                    read: Evidence::Confirmed,
                    write_observed: Evidence::Confirmed,
                    readback: Evidence::Confirmed,
                    persistence_after_replug: Evidence::Confirmed,
                    restore: Evidence::Unknown,
                }
            } else if lightspeed_confirmation(d).is_some() {
                // Through its receiver, and every check of the save passed.
                FeatureEvidence {
                    read: Evidence::Confirmed,
                    write_observed: Evidence::Confirmed,
                    readback: Evidence::Confirmed,
                    persistence_after_replug: Evidence::Confirmed,
                    restore: Evidence::Unknown,
                }
            } else if bt_confirmed {
                FeatureEvidence {
                    read: Evidence::Confirmed,
                    write_observed: Evidence::Confirmed,
                    readback: Evidence::Confirmed,
                    persistence_after_replug: Evidence::Unknown,
                    restore: Evidence::Unknown,
                }
            } else {
                FeatureEvidence {
                    read: Evidence::SupportedByDriver,
                    write_observed: Evidence::Unknown,
                    readback: Evidence::Unknown,
                    persistence_after_replug: Evidence::Unknown,
                    restore: Evidence::Unknown,
                }
            }
        }
        Source::Apex => FeatureEvidence {
            read: Evidence::Confirmed,
            write_observed: Evidence::Confirmed,
            readback: Evidence::Unknown,
            persistence_after_replug: Evidence::Unknown,
            restore: Evidence::Unknown,
        },
        Source::G300 => FeatureEvidence {
            read: Evidence::Confirmed,
            write_observed: Evidence::Confirmed,
            readback: Evidence::Confirmed,
            persistence_after_replug: Evidence::Unknown,
            restore: Evidence::Unknown,
        },
        Source::Receiver => FeatureEvidence {
            read: Evidence::SupportedByDriver,
            write_observed: Evidence::NotApplicable,
            readback: Evidence::NotApplicable,
            persistence_after_replug: Evidence::NotApplicable,
            restore: Evidence::NotApplicable,
        },
        Source::Corsair => FeatureEvidence {
            read: if d.level == Level::Supported { Evidence::Confirmed } else { Evidence::SupportedByDriver },
            write_observed: Evidence::Unknown,
            readback: Evidence::Unknown,
            persistence_after_replug: Evidence::Unknown,
            restore: Evidence::Unknown,
        },
        Source::Peripheral(m) => {
            let driven_keyboard = match m.protocol {
                Protocol::LogitechG213 => true,
                Protocol::CorsairLegacy(params) => !params.read_only(),
                _ => false,
            };
            if driven_keyboard {
                return FeatureEvidence {
                    read: Evidence::NotApplicable,
                    write_observed: if d.level == Level::Supported {
                        Evidence::Confirmed
                    } else {
                        Evidence::SupportedByDriver
                    },
                    readback: Evidence::NotApplicable,
                    persistence_after_replug: Evidence::NotApplicable,
                    restore: Evidence::Unknown,
                };
            }
            let read_only = task::driver(m).commands().iter().all(|c| c.effect == Effect::Read);
            if read_only {
                FeatureEvidence {
                    read: if d.level == Level::Supported { Evidence::Confirmed } else { Evidence::SupportedByDriver },
                    write_observed: Evidence::NotApplicable,
                    readback: Evidence::NotApplicable,
                    persistence_after_replug: Evidence::NotApplicable,
                    restore: Evidence::NotApplicable,
                }
            } else {
                FeatureEvidence {
                    read: if d.level == Level::Supported { Evidence::Confirmed } else { Evidence::SupportedByDriver },
                    write_observed: Evidence::Unknown,
                    readback: Evidence::Unknown,
                    persistence_after_replug: Evidence::Unknown,
                    restore: Evidence::Unknown,
                }
            }
        }
    }
}

fn strip_parentheticals(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut depth = 0usize;
    for ch in name.chars() {
        match ch {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            _ if depth == 0 => out.push(ch),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn build_aliases(brand: &str, name: &str, has_lightspeed_wireless: bool) -> Vec<String> {
    let full_name = format!("{brand} {name}");
    let mut seen: BTreeSet<String> = BTreeSet::new();
    seen.insert(name.to_ascii_lowercase());
    seen.insert(full_name.to_ascii_lowercase());

    let mut candidates: Vec<String> = Vec::new();
    let stripped = strip_parentheticals(name);
    if !stripped.is_empty() && stripped != name {
        candidates.push(stripped.clone());
        candidates.push(format!("{brand} {stripped}"));
    }

    if brand == "Logitech" && has_lightspeed_wireless && !name.to_ascii_lowercase().contains("lightspeed") {
        candidates.push(format!("{name} LIGHTSPEED"));
        candidates.push(format!("{brand} {name} LIGHTSPEED"));
    }

    if name.contains('-') {
        let spaced = name.replace('-', " ").split_whitespace().collect::<Vec<_>>().join(" ");
        if !spaced.is_empty() {
            candidates.push(spaced.clone());
            candidates.push(format!("{brand} {spaced}"));
        }
    }

    if name.contains(' ') || name.contains('-') {
        let compact: String = name.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
        if !compact.is_empty() {
            candidates.push(compact);
        }
    }

    let mut out: Vec<String> = Vec::new();
    for c in candidates {
        let key = c.to_ascii_lowercase();
        if seen.insert(key) {
            out.push(c);
        }
    }
    out.sort_by(|a, b| a.to_ascii_lowercase().cmp(&b.to_ascii_lowercase()).then_with(|| a.cmp(b)));
    out
}

fn build_variant(d: &Device) -> VariantEntry {
    let mut usb_ids: Vec<String> = d.product_ids.iter().map(|id| format!("{:04x}:{id:04x}", d.vendor_id)).collect();
    usb_ids.sort();
    usb_ids.dedup();

    let wireless_id = d.wireless_id.map(|id| format!("{id:04x}"));
    let bluetooth_id = d.bluetooth_id.map(|id| format!("{:04x}:{id:04x}", d.vendor_id));

    let mut transports: Vec<&'static str> = Vec::new();
    if !usb_ids.is_empty() {
        transports.push("usb");
    }
    if wireless_id.is_some() {
        transports.push("lightspeed_receiver");
    }
    if bluetooth_id.is_some() {
        transports.push("bluetooth");
    }
    transports.sort_unstable();

    VariantEntry {
        usb_ids,
        wireless_id,
        bluetooth_id,
        transports,
        linux: linux_access(d.access),
        level: d.level,
        confirmed_by: variant_confirmed_by(d),
        feature_evidence: feature_evidence(d),
        note: docs::note(d),
    }
}

pub fn render(devices: &[Device]) -> String {
    let mut grouped: BTreeMap<(String, String, &'static str, String), Vec<&Device>> = BTreeMap::new();
    let mut all_usb_ids: BTreeSet<String> = BTreeSet::new();
    let mut brands: BTreeSet<&'static str> = BTreeSet::new();

    for d in devices {
        brands.insert(d.brand);
        for id in d.product_ids.iter().chain(&d.bluetooth_id) {
            all_usb_ids.insert(format!("{:04x}:{id:04x}", d.vendor_id));
        }
        let key = (d.brand.to_ascii_lowercase(), d.name.to_ascii_lowercase(), d.brand, d.name.clone());
        grouped.entry(key).or_default().push(d);
    }

    let mut models: Vec<ModelEntry> = Vec::with_capacity(grouped.len());
    for ((_, _, brand, name), group) in grouped {
        let page = catalog::page(brand, &name);
        let id = page.strip_prefix("devices/").unwrap_or(&page).strip_suffix(".html").unwrap_or(&page).to_owned();

        let mut variant_pairs: Vec<(&Device, VariantEntry)> =
            group.into_iter().map(|d| (d, build_variant(d))).collect();
        variant_pairs.sort_by(|(da, va), (db, vb)| {
            va.usb_ids
                .cmp(&vb.usb_ids)
                .then_with(|| va.wireless_id.cmp(&vb.wireless_id))
                .then_with(|| va.bluetooth_id.cmp(&vb.bluetooth_id))
                .then_with(|| da.family.cmp(db.family))
                .then_with(|| level_rank(vb.level).cmp(&level_rank(va.level)))
        });

        let kind = variant_pairs[0].0.kind;
        let family = variant_pairs[0].0.family;
        let summary_level =
            variant_pairs.iter().map(|(_, v)| v.level).max_by_key(|&l| level_rank(l)).unwrap_or(Level::Recognized);

        let mut ids: BTreeSet<String> = BTreeSet::new();
        let mut has_lightspeed_wireless = false;
        for (d, v) in &variant_pairs {
            for u in &v.usb_ids {
                ids.insert(u.clone());
            }
            if let Some(w) = d.wireless_id {
                has_lightspeed_wireless = true;
                ids.insert(format!("{w:04x}"));
                ids.insert(format!("{:04x}:{w:04x}", d.vendor_id));
            }
            if let Some(bt) = d.bluetooth_id {
                ids.insert(format!("{bt:04x}"));
                ids.insert(format!("{:04x}:{bt:04x}", d.vendor_id));
            }
        }

        let aliases = build_aliases(brand, &name, has_lightspeed_wireless);
        let variants = variant_pairs.into_iter().map(|(_, v)| v).collect();

        models.push(ModelEntry {
            id,
            brand,
            full_name: format!("{brand} {name}"),
            name,
            aliases,
            kind,
            family,
            page,
            level: summary_level,
            ids: ids.into_iter().collect(),
            variants,
        });
    }

    let index = SearchIndex {
        schema_version: SCHEMA_VERSION,
        about: "Unified PeriHub device catalog search index, generated from the driver tables (cargo xtask index).",
        counts: Counts {
            models: models.len(),
            records: devices.len(),
            usb_ids: all_usb_ids.len(),
            brands: brands.len(),
        },
        models,
    };
    serde_json::to_string_pretty(&index).unwrap() + "\n"
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;
    use crate::catalog;

    #[test]
    fn reversing_devices_produces_byte_identical_index() {
        let devices = catalog::devices();
        let mut reversed = devices.clone();
        reversed.reverse();
        assert_eq!(render(&devices), render(&reversed));
    }

    #[test]
    fn key_models_preserve_variant_levels_confirmations_and_transports() {
        let devices = catalog::devices();
        let parsed: Value = serde_json::from_str(&render(&devices)).unwrap();
        assert_eq!(parsed["schema_version"], 1);
        let models = parsed["models"].as_array().unwrap();

        let by_id = |id: &str| models.iter().find(|m| m["id"] == id).unwrap_or_else(|| panic!("missing {id}"));

        // 1. Logitech G502 HERO
        let g502 = by_id("logitech-g502-hero");
        assert_eq!(g502["level"], "supported");
        assert_eq!(g502["variants"].as_array().unwrap().len(), 1);
        assert_eq!(g502["variants"][0]["usb_ids"], serde_json::json!(["046d:c08b"]));
        assert_eq!(g502["variants"][0]["transports"], serde_json::json!(["usb"]));
        assert_eq!(g502["variants"][0]["linux"]["open_by_default"], true);
        assert_eq!(g502["variants"][0]["confirmed_by"]["maintainer"], true);
        assert_eq!(g502["variants"][0]["confirmed_by"]["confirmed_ids"], serde_json::json!(["046d:c08b"]));
        assert_eq!(g502["variants"][0]["feature_evidence"]["persistence_after_replug"], "confirmed");

        // 2. Logitech G213 Prodigy
        let g213 = by_id("logitech-g213-prodigy");
        assert_eq!(g213["level"], "supported");
        assert_eq!(g213["variants"][0]["linux"]["kind"], "closed");
        assert_eq!(g213["variants"][0]["linux"]["open_by_default"], false);
        assert_eq!(g213["variants"][0]["confirmed_by"]["login"], "4lexjm");
        assert_eq!(g213["variants"][0]["confirmed_by"]["issue"], 232);
        assert_eq!(g213["variants"][0]["feature_evidence"]["read"], "not_applicable");
        assert_eq!(g213["variants"][0]["feature_evidence"]["write_observed"], "confirmed");
        assert_eq!(g213["variants"][0]["feature_evidence"]["readback"], "not_applicable");

        // 3. Logitech G604 (Bluetooth + LIGHTSPEED receiver)
        let g604 = by_id("logitech-g604");
        assert_eq!(g604["level"], "by_memory_format");
        assert!(g604["aliases"].as_array().unwrap().iter().any(|a| a == "G604 LIGHTSPEED"));
        assert_eq!(g604["variants"][0]["usb_ids"], serde_json::json!([]));
        assert_eq!(g604["variants"][0]["wireless_id"], "4085");
        assert_eq!(g604["variants"][0]["bluetooth_id"], "046d:b024");
        assert_eq!(g604["variants"][0]["transports"], serde_json::json!(["bluetooth", "lightspeed_receiver"]));
        assert_eq!(g604["variants"][0]["linux"]["open_by_default"], false);
        assert_eq!(g604["variants"][0]["confirmed_by"]["login"], "ilyonfly");
        assert_eq!(g604["variants"][0]["confirmed_by"]["issue"], 43);
        assert_eq!(g604["variants"][0]["confirmed_by"]["confirmed_ids"], serde_json::json!(["046d:b024"]));

        // A wireless-only mouse confirmed through its receiver (issue #363).
        let g305 = by_id("logitech-g305");
        assert_eq!(g305["level"], "by_memory_format");
        assert_eq!(g305["variants"][0]["confirmed_by"]["issue"], 363);
        assert_eq!(g305["variants"][0]["confirmed_by"]["confirmed_ids"], serde_json::json!(["046d:4074"]));
        assert_eq!(g305["variants"][0]["feature_evidence"]["persistence_after_replug"], "confirmed");
        // One with a cable: the report speaks for the id it has through the receiver.
        let superlight = by_id("logitech-g-pro-x-superlight");
        assert_eq!(superlight["variants"][0]["confirmed_by"]["confirmed_ids"], serde_json::json!(["046d:4093"]));

        // 4. Razer DeathAdder V3 Pro (Wired): 00b6 supported vs 00c2 experimental
        let da_wired = by_id("razer-deathadder-v3-pro-wired");
        assert_eq!(da_wired["level"], "supported");
        let wv = da_wired["variants"].as_array().unwrap();
        assert_eq!(wv.len(), 2);
        assert_eq!(wv[0]["usb_ids"], serde_json::json!(["1532:00b6"]));
        assert_eq!(wv[0]["level"], "supported");
        assert_eq!(wv[0]["confirmed_by"]["login"], "radulescubg");
        assert_eq!(wv[0]["confirmed_by"]["issue"], 299);
        assert_eq!(wv[0]["confirmed_by"]["confirmed_ids"], serde_json::json!(["1532:00b6"]));
        assert_eq!(wv[1]["usb_ids"], serde_json::json!(["1532:00c2"]));
        assert_eq!(wv[1]["level"], "experimental");
        assert!(wv[1].get("confirmed_by").is_none());

        // 5. Razer DeathAdder V3 Pro (Wireless): 00b7 supported vs 00c3 experimental
        let da_wireless = by_id("razer-deathadder-v3-pro-wireless");
        assert_eq!(da_wireless["level"], "supported");
        let wlv = da_wireless["variants"].as_array().unwrap();
        assert_eq!(wlv.len(), 2);
        assert_eq!(wlv[0]["usb_ids"], serde_json::json!(["1532:00b7"]));
        assert_eq!(wlv[0]["level"], "supported");
        assert_eq!(wlv[0]["confirmed_by"]["login"], "radulescubg");
        assert_eq!(wlv[0]["confirmed_by"]["issue"], 327);
        assert_eq!(wlv[0]["confirmed_by"]["confirmed_ids"], serde_json::json!(["1532:00b7"]));
        assert_eq!(wlv[1]["usb_ids"], serde_json::json!(["1532:00c3"]));
        assert_eq!(wlv[1]["level"], "experimental");
        assert!(wlv[1].get("confirmed_by").is_none());
    }
}
