//! app/src/lib/devices.generated.json: the brands and models the app lists under Settings, grouped by
//! brand, each model once (a model with two USB ids is one model). Receivers are left out: they carry
//! the mice paired to them, which are listed.

use serde::Serialize;

use crate::catalog::{Device, Kind, Level};

pub const PATH: &str = "app/src/lib/devices.generated.json";

#[derive(Serialize)]
struct Catalog<'a> {
    /// What the file is, for whoever finds it.
    about: &'static str,
    /// In the order of the driver tables.
    brands: Vec<Brand<'a>>,
}

#[derive(Serialize)]
struct Brand<'a> {
    brand: &'a str,
    models: Vec<Model<'a>>,
}

#[derive(Serialize)]
struct Model<'a> {
    name: &'a str,
    kind: Kind,
    level: Level,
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

pub fn render(devices: &[Device]) -> String {
    let mut brands: Vec<Brand> = Vec::new();
    for d in devices.iter().filter(|d| d.kind != Kind::Receiver) {
        let i = match brands.iter().position(|b| b.brand == d.brand) {
            Some(i) => i,
            None => {
                brands.push(Brand { brand: d.brand, models: Vec::new() });
                brands.len() - 1
            }
        };
        let models = &mut brands[i].models;
        if let Some(existing) = models.iter_mut().find(|m| m.name == d.name) {
            if level_rank(d.level) > level_rank(existing.level) {
                existing.level = d.level;
            }
        } else {
            models.push(Model { name: &d.name, kind: d.kind, level: d.level });
        }
    }
    let catalog = Catalog {
        about: "Brands and models listed in Settings, generated from the driver tables (cargo xtask gen).",
        brands,
    };
    serde_json::to_string_pretty(&catalog).unwrap() + "\n"
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use serde::Deserialize;

    use super::*;
    use crate::catalog;

    #[derive(Deserialize)]
    struct ParsedCatalog {
        brands: Vec<ParsedBrand>,
    }

    #[derive(Deserialize)]
    struct ParsedBrand {
        brand: String,
        models: Vec<ParsedModel>,
    }

    #[derive(Deserialize)]
    struct ParsedModel {
        name: String,
        kind: String,
        level: String,
    }

    fn model_map(rendered: &str) -> BTreeMap<(String, String), (String, String)> {
        let parsed: ParsedCatalog = serde_json::from_str(rendered).unwrap();
        let mut map = BTreeMap::new();
        for b in parsed.brands {
            for m in b.models {
                assert!(
                    map.insert((b.brand.clone(), m.name.clone()), (m.kind, m.level)).is_none(),
                    "duplicate model ({}, {})",
                    b.brand,
                    m.name
                );
            }
        }
        map
    }

    #[test]
    fn reversing_device_rows_keeps_identical_model_levels() {
        let devices = catalog::devices();
        let mut reversed = devices.clone();
        reversed.reverse();

        let forward_map = model_map(&render(&devices));
        let reversed_map = model_map(&render(&reversed));
        assert_eq!(forward_map, reversed_map);

        // DeathAdder V3 Pro has both supported and experimental variants: must stay supported either way.
        assert_eq!(
            reversed_map.get(&("Razer".to_owned(), "DeathAdder V3 Pro (Wired)".to_owned())).map(|v| v.1.as_str()),
            Some("supported")
        );
        assert_eq!(
            reversed_map.get(&("Razer".to_owned(), "DeathAdder V3 Pro (Wireless)".to_owned())).map(|v| v.1.as_str()),
            Some("supported")
        );

        // For a single model's variants alone, reversing the slice produces byte-identical JSON.
        let da_wired: Vec<Device> =
            devices.into_iter().filter(|d| d.brand == "Razer" && d.name == "DeathAdder V3 Pro (Wired)").collect();
        assert_eq!(da_wired.len(), 2);
        let mut da_wired_rev = da_wired.clone();
        da_wired_rev.reverse();
        assert_eq!(render(&da_wired), render(&da_wired_rev));
    }
}
