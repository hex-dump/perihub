//! LED maps: which key each LED of a keyboard's per-key lighting sits under.
//!
//! Many keyboards share one controller id (a GMMK TKL, a full-size Redragon and an Ajazz all answer as
//! `320f:5064`), and the order of their LEDs is not the same on all of them. A map is a small JSON file that names
//! the key under each LED. PeriHub ships a few (the `data/led-maps` folder, converted from the maps in OpenRGB and
//! OpenEVision), the user picks one for a keyboard, or edits one into a map of their own, and can export it as text
//! to send in an issue so that it joins the shipped ones.
//!
//! The choice is kept in the settings file by the keyboard's key (`vvvv:pppp`, as every other per-device setting
//! of PeriHub): PeriHub does not tell two keyboards with the same id apart. A map only names keys on the page and
//! in the drawing: it never changes what is sent to a keyboard.
//!
//! The format is described in `docs/led-maps.md`. Everything here is written from that description.

use std::sync::OnceLock;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::config::AppConfig;
use crate::peripheral::KeyAction;

/// The version of the file format.
pub const FORMAT: u32 = 1;
/// A map file is a few kilobytes: a bigger text is not one.
pub const MAX_BYTES: usize = 64 * 1024;
/// The most maps of their own a user may keep.
pub const MAX_USER_MAPS: usize = 64;
const MAX_NAME: usize = 80;
const MAX_NOTES: usize = 600;
const MAX_ID: usize = 48;
const MAX_CONTROLLERS: usize = 16;

/// The family of keyboards that has maps: EVision controllers.
pub const EVISION: &str = "evision";
/// The shipped map every EVision keyboard uses until another is picked.
pub const EVISION_DEFAULT: &str = "evision-default";

/// The keyboard sizes, as the interface names them.
pub const SIZES: [&str; 6] = ["60", "65", "75", "tkl", "96", "100"];
/// The physical layouts; "mixed" names the keys of both ANSI and ISO.
pub const LAYOUTS: [&str; 5] = ["ansi", "iso", "jis", "abnt", "mixed"];

/// What a family's LED matrix looks like: LEDs in all, and LEDs in a row.
fn shape(family: &str) -> Option<(usize, usize)> {
    match family {
        EVISION => Some((126, 21)),
        _ => None,
    }
}

/// What is under one LED.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LedKey {
    /// A key by its HID usage on the keyboard page (04 to a4, and the modifiers e0 to e7). 0: no key.
    Usage(u8),
    /// The Fn key, which has no usage.
    Fn,
}

impl Serialize for LedKey {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            LedKey::Usage(u) => s.serialize_u8(*u),
            LedKey::Fn => s.serialize_str("fn"),
        }
    }
}

impl<'de> Deserialize<'de> for LedKey {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        match Value::deserialize(d)? {
            Value::Number(n) => n
                .as_u64()
                .and_then(|u| u8::try_from(u).ok())
                .map(LedKey::Usage)
                .ok_or_else(|| D::Error::custom(format!("{n} is not a key usage (0 to 255)"))),
            Value::String(s) if s == "fn" => Ok(LedKey::Fn),
            other => Err(D::Error::custom(format!("{other} is neither a key usage nor \"fn\""))),
        }
    }
}

/// A map: the key under each LED of one family of keyboards.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LedMap {
    /// [`FORMAT`].
    pub format: u32,
    /// The family of controllers it is for ([`EVISION`]).
    pub family: String,
    /// Letters, digits and hyphens: what the choice for a keyboard is kept under.
    pub id: String,
    /// What the interface lists it as, such as "Glorious GMMK TKL (ANSI)".
    pub name: String,
    /// One of [`SIZES`].
    pub size: String,
    /// One of [`LAYOUTS`].
    pub layout: String,
    /// The USB ids ("vvvv:pppp", lower case) it is meant for; empty: any keyboard of the family.
    #[serde(default)]
    pub controllers: Vec<String>,
    /// Checked on a keyboard of this kind (by a tester's report).
    #[serde(default)]
    pub verified: bool,
    /// Where it comes from and what it is worth, shown with the page.
    #[serde(default)]
    pub notes: String,
    /// LEDs in a row of the matrix.
    pub columns: u8,
    /// The rows of the matrix, top to bottom: LED `row * columns + column`.
    pub keys: Vec<Vec<LedKey>>,
}

/// What the interface needs to know about a map without its keys.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LedMapInfo {
    pub id: String,
    pub name: String,
    pub size: String,
    pub layout: String,
    pub verified: bool,
    /// One of the user's own maps, not a shipped one.
    pub user: bool,
    /// The user picked it for this keyboard (it is not the default).
    pub chosen: bool,
}

fn is_id(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= MAX_ID
        && text.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !text.starts_with('-')
        && !text.ends_with('-')
}

/// Whether text is a keyboard's key, "vvvv:pppp" in lower case.
pub fn is_device_key(text: &str) -> bool {
    is_usb_id(text)
}

fn is_usb_id(text: &str) -> bool {
    let valid = |part: &str| part.len() == 4 && part.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    text.split_once(':').is_some_and(|(vendor, product)| valid(vendor) && valid(product))
}

fn is_usage(usage: u8) -> bool {
    matches!(usage, 0x04..=0xA4 | 0xE0..=0xE7)
}

/// An id made of a name: lower case letters and digits, one hyphen between words.
pub fn slug(name: &str) -> String {
    let mut id = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            id.push(c.to_ascii_lowercase());
        } else if !id.is_empty() && !id.ends_with('-') {
            id.push('-');
        }
    }
    let id = id.trim_end_matches('-');
    id.chars().take(MAX_ID).collect::<String>().trim_end_matches('-').to_string()
}

impl LedMap {
    /// Reads a map from text and checks it, for a file or a text pasted by the user.
    pub fn parse(text: &str) -> std::result::Result<Self, String> {
        if text.len() > MAX_BYTES {
            return Err(format!("this is too big to be an LED map ({} bytes, at most {MAX_BYTES})", text.len()));
        }
        let map: Self = serde_json::from_str(text).map_err(|e| format!("this is not an LED map: {e}"))?;
        map.validate()?;
        Ok(map)
    }

    /// Whether the map is well formed for its family: names, shape, and keys that exist, each at most once.
    pub fn validate(&self) -> std::result::Result<(), String> {
        if self.format != FORMAT {
            return Err(format!(
                "this LED map has format {}, and this version of PeriHub reads format {FORMAT}",
                self.format
            ));
        }
        let (leds, columns) = shape(&self.family).ok_or_else(|| format!("unknown family \"{}\"", self.family))?;
        if !is_id(&self.id) {
            return Err(format!(
                "the id \"{}\" must be 1 to {MAX_ID} lower case letters, digits and hyphens, not starting or ending with a hyphen",
                self.id
            ));
        }
        let name = self.name.trim();
        if name.is_empty() || name.chars().count() > MAX_NAME || name.chars().any(char::is_control) {
            return Err(format!("the name must be 1 to {MAX_NAME} characters on one line"));
        }
        if self.notes.chars().count() > MAX_NOTES || self.notes.chars().any(|c| c.is_control() && c != '\n') {
            return Err(format!("the notes must be at most {MAX_NOTES} characters"));
        }
        if !SIZES.contains(&self.size.as_str()) {
            return Err(format!("the size \"{}\" is not one of {}", self.size, SIZES.join(", ")));
        }
        if !LAYOUTS.contains(&self.layout.as_str()) {
            return Err(format!("the layout \"{}\" is not one of {}", self.layout, LAYOUTS.join(", ")));
        }
        if self.controllers.len() > MAX_CONTROLLERS {
            return Err(format!("at most {MAX_CONTROLLERS} controller ids are listed"));
        }
        if let Some(bad) = self.controllers.iter().find(|c| !is_usb_id(c)) {
            return Err(format!("\"{bad}\" is not a USB id such as 320f:5064 (lower case)"));
        }
        if usize::from(self.columns) != columns {
            return Err(format!(
                "{} keyboards have {columns} LEDs in a row, this map says {}",
                self.family, self.columns
            ));
        }
        if let Some((i, row)) = self.keys.iter().enumerate().find(|(_, row)| row.len() != columns) {
            return Err(format!("row {} has {} LEDs, not {columns}", i + 1, row.len()));
        }
        let count: usize = self.keys.iter().map(Vec::len).sum();
        if count != leds {
            return Err(format!("{} keyboards have {leds} LEDs, this map has {count}", self.family));
        }
        let mut seen: [Option<usize>; 256] = [None; 256];
        let mut fn_at = None;
        for (led, key) in self.keys.iter().flatten().enumerate() {
            match *key {
                LedKey::Usage(0) => {}
                LedKey::Usage(u) if !is_usage(u) => {
                    return Err(format!("LED {} has {u}, which is not the usage of a key", led + 1));
                }
                LedKey::Usage(u) => {
                    if let Some(first) = seen[usize::from(u)] {
                        return Err(format!("usage {u} is on LED {} and on LED {}", first + 1, led + 1));
                    }
                    seen[usize::from(u)] = Some(led);
                }
                LedKey::Fn => {
                    if let Some(first) = fn_at {
                        return Err(format!("\"fn\" is on LED {} and on LED {}", first + 1, led + 1));
                    }
                    fn_at = Some(led);
                }
            }
        }
        Ok(())
    }

    /// The key under each LED, in the LED order: what the keyboard's page names its LEDs by.
    pub fn keys(&self) -> Vec<Option<KeyAction>> {
        self.keys
            .iter()
            .flatten()
            .map(|key| match *key {
                LedKey::Usage(0) => None,
                LedKey::Usage(u) if u >= 0xE0 => Some(KeyAction::Modifier { bit: 1 << (u - 0xE0) }),
                LedKey::Usage(usage) => Some(KeyAction::Key { usage }),
                LedKey::Fn => Some(KeyAction::Fn),
            })
            .collect()
    }

    pub fn info(&self, user: bool, chosen: bool) -> LedMapInfo {
        LedMapInfo {
            id: self.id.clone(),
            name: self.name.clone(),
            size: self.size.clone(),
            layout: self.layout.clone(),
            verified: self.verified,
            user,
            chosen,
        }
    }

    /// The map as text, in the one form shipped files and exports have: a line a field, a line a row.
    pub fn to_json(&self) -> String {
        let text = |s: &str| serde_json::to_string(s).expect("a string is JSON");
        let rows: Vec<String> = self
            .keys
            .iter()
            .map(|row| {
                let keys: Vec<String> = row
                    .iter()
                    .map(|k| match k {
                        LedKey::Usage(u) => u.to_string(),
                        LedKey::Fn => "\"fn\"".to_string(),
                    })
                    .collect();
                format!("    [{}]", keys.join(", "))
            })
            .collect();
        let controllers: Vec<String> = self.controllers.iter().map(|c| text(c)).collect();
        format!(
            "{{\n  \"format\": {},\n  \"family\": {},\n  \"id\": {},\n  \"name\": {},\n  \"size\": {},\n  \"layout\": {},\n  \"controllers\": [{}],\n  \"verified\": {},\n  \"notes\": {},\n  \"columns\": {},\n  \"keys\": [\n{}\n  ]\n}}\n",
            self.format,
            text(&self.family),
            text(&self.id),
            text(&self.name),
            text(&self.size),
            text(&self.layout),
            controllers.join(", "),
            self.verified,
            text(&self.notes),
            self.columns,
            rows.join(",\n"),
        )
    }

    /// Whether the map is meant for this keyboard: it lists its id, or lists none.
    pub fn fits(&self, device: &str) -> bool {
        self.controllers.is_empty() || self.controllers.iter().any(|c| c == device)
    }
}

/// The shipped maps, in the order they are listed: each is a file of `data/led-maps`.
const SHIPPED_FILES: [&str; 7] = [
    include_str!("../data/led-maps/evision-default.json"),
    include_str!("../data/led-maps/evision-full-ansi.json"),
    include_str!("../data/led-maps/evision-full-iso.json"),
    include_str!("../data/led-maps/evision-tkl-ansi.json"),
    include_str!("../data/led-maps/evision-tkl-iso.json"),
    include_str!("../data/led-maps/evision-gmmk-tkl-rgb.json"),
    include_str!("../data/led-maps/evision-blank.json"),
];

/// The shipped maps. A file that does not parse is left out and logged (a test keeps that from happening).
pub fn shipped() -> &'static [LedMap] {
    static MAPS: OnceLock<Vec<LedMap>> = OnceLock::new();
    MAPS.get_or_init(|| {
        SHIPPED_FILES
            .iter()
            .filter_map(|text| match LedMap::parse(text) {
                Ok(map) => Some(map),
                Err(e) => {
                    log::error!("a shipped LED map is not valid: {e}");
                    None
                }
            })
            .collect()
    })
}

/// The map a family uses until another is picked.
pub fn default_map(family: &str) -> Option<&'static LedMap> {
    let id = match family {
        EVISION => EVISION_DEFAULT,
        _ => return None,
    };
    shipped().iter().find(|m| m.id == id)
}

/// A map the user can pick for a keyboard.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Entry {
    #[serde(flatten)]
    pub info: LedMapInfo,
    /// Meant for this keyboard's id, or for any of the family.
    pub fits: bool,
}

/// What the page needs to offer the choice.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Choices {
    pub family: String,
    /// The shipped maps, then the user's own.
    pub maps: Vec<Entry>,
    /// What the user picked for this keyboard; none: the default is used.
    pub selected: Option<String>,
    /// What is used: the picked map, or the default when none is picked or the picked one is gone.
    pub effective: String,
}

/// The map used for a keyboard.
#[derive(Debug, Clone)]
pub struct Resolved {
    pub map: LedMap,
    pub user: bool,
    /// The user picked it.
    pub chosen: bool,
    /// The id the user picked, which is no longer there (a map of their own that was deleted).
    pub missing: Option<String>,
}

impl Resolved {
    pub fn info(&self) -> LedMapInfo {
        self.map.info(self.user, self.chosen)
    }
}

/// Finds a map by id: the shipped ones, then the user's own. Maps of another family are not found.
pub fn find(family: &str, id: &str, config: &AppConfig) -> Option<(LedMap, bool)> {
    if let Some(map) = shipped().iter().find(|m| m.family == family && m.id == id) {
        return Some((map.clone(), false));
    }
    config
        .user_led_maps
        .iter()
        .find(|m| m.family == family && m.id == id && m.validate().is_ok())
        .map(|m| (m.clone(), true))
}

/// The map to name a keyboard's LEDs by: what the user picked for it, or the family's default.
pub fn resolve(family: &str, device: &str, config: &AppConfig) -> Option<Resolved> {
    let default = || default_map(family).cloned();
    let picked = config.led_map_choices.get(device);
    if let Some(id) = picked {
        if let Some((map, user)) = find(family, id, config) {
            return Some(Resolved { map, user, chosen: true, missing: None });
        }
        return Some(Resolved { map: default()?, user: false, chosen: false, missing: Some(id.clone()) });
    }
    Some(Resolved { map: default()?, user: false, chosen: false, missing: None })
}

/// The maps to offer for a keyboard, and which one is used.
pub fn choices(family: &str, device: &str, config: &AppConfig) -> Option<Choices> {
    let resolved = resolve(family, device, config)?;
    let selected = config.led_map_choices.get(device).cloned();
    let chosen = |id: &str| selected.as_deref() == Some(id);
    let maps = shipped()
        .iter()
        .filter(|m| m.family == family)
        .map(|m| (m, false))
        .chain(config.user_led_maps.iter().filter(|m| m.family == family && m.validate().is_ok()).map(|m| (m, true)))
        .map(|(m, user)| Entry { info: m.info(user, chosen(&m.id)), fits: m.fits(device) })
        .collect();
    Some(Choices { family: family.to_string(), maps, selected, effective: resolved.map.id })
}

/// Picks a map for a keyboard, or none (the default again).
pub fn choose(config: &mut AppConfig, family: &str, device: &str, id: Option<&str>) -> std::result::Result<(), String> {
    match id {
        None => {
            config.led_map_choices.remove(device);
        }
        Some(id) => {
            find(family, id, config).ok_or_else(|| format!("there is no LED map \"{id}\""))?;
            config.led_map_choices.insert(device.to_string(), id.to_string());
        }
    }
    Ok(())
}

/// Keeps a map of the user's own, checked: a new id when the map's is a shipped one or empty, the same id replaces
/// the user's map of that id. Returns the map as kept.
pub fn save_user(config: &mut AppConfig, mut map: LedMap) -> std::result::Result<LedMap, String> {
    if map.id.is_empty() || shipped().iter().any(|m| m.id == map.id) {
        let base = match slug(&map.name) {
            s if s.is_empty() => "my-map".to_string(),
            s => s,
        };
        let taken = |id: &str| shipped().iter().any(|m| m.id == id) || config.user_led_maps.iter().any(|m| m.id == id);
        let mut id = format!("my-{base}");
        id.truncate(MAX_ID);
        let id = id.trim_end_matches('-').to_string();
        let mut candidate = id.clone();
        let mut n = 2;
        while taken(&candidate) {
            let suffix = format!("-{n}");
            let keep = MAX_ID - suffix.len();
            candidate = format!("{}{suffix}", id.chars().take(keep).collect::<String>().trim_end_matches('-'));
            n += 1;
        }
        map.id = candidate;
    }
    map.name = map.name.trim().to_string();
    // A map of the user's own is not a tester-checked one, whatever the text says.
    map.verified = false;
    map.validate()?;
    match config.user_led_maps.iter().position(|m| m.id == map.id) {
        Some(at) => config.user_led_maps[at] = map.clone(),
        None if config.user_led_maps.len() >= MAX_USER_MAPS => {
            return Err(format!("at most {MAX_USER_MAPS} maps of your own are kept: delete one first"));
        }
        None => config.user_led_maps.push(map.clone()),
    }
    Ok(map)
}

/// Deletes a map of the user's own, and the choices that named it. Shipped maps cannot be deleted.
pub fn delete_user(config: &mut AppConfig, id: &str) -> bool {
    let before = config.user_led_maps.len();
    config.user_led_maps.retain(|m| m.id != id);
    config.led_map_choices.retain(|_, picked| picked != id);
    config.user_led_maps.len() != before
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The files of the shipped folder, by name.
    fn files() -> Vec<(String, String)> {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("data/led-maps");
        let mut files: Vec<(String, String)> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|x| x == "json"))
            .map(|p| (p.file_stem().unwrap().to_string_lossy().into_owned(), std::fs::read_to_string(&p).unwrap()))
            .collect();
        files.sort();
        files
    }

    fn map() -> LedMap {
        default_map(EVISION).unwrap().clone()
    }

    fn usage_at(map: &mut LedMap, led: usize, key: LedKey) {
        map.keys[led / 21][led % 21] = key;
    }

    #[test]
    fn every_file_of_the_folder_is_shipped_valid_and_written_as_exports_are() {
        let files = files();
        assert_eq!(files.len(), SHIPPED_FILES.len(), "a map file that is not listed in SHIPPED_FILES");
        assert_eq!(shipped().len(), SHIPPED_FILES.len());
        for (name, text) in &files {
            let map = LedMap::parse(text).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(&map.id, name, "a file is named after its id");
            // A Windows checkout may turn the files' line ends into CRLF.
            assert_eq!(map.to_json(), text.replace("\r\n", "\n"), "{name} is not in the form exports have");
            assert!(shipped().contains(&map), "{name} is not listed");
            // Only a map a tester made on a keyboard of their own, and sent with a report, is verified.
            assert_eq!(map.verified, name == "evision-gmmk-tkl-rgb", "{name}");
        }
        let mut ids: Vec<&str> = shipped().iter().map(|m| m.id.as_str()).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), shipped().len());
        assert!(default_map(EVISION).is_some());
        assert_eq!(default_map("nothing"), None);
    }

    #[test]
    fn the_shipped_maps_agree_with_the_default_where_they_name_a_key() {
        let default = default_map(EVISION).unwrap().keys();
        // The GMMK TKL's map is a tester's own: its LEDs run down the columns, so it does not follow the full-size order.
        let own = ["evision-default", "evision-blank", "evision-gmmk-tkl-rgb"];
        for map in shipped().iter().filter(|m| !own.contains(&m.id.as_str())) {
            for (i, key) in map.keys().into_iter().enumerate() {
                if key.is_some() {
                    assert_eq!(key, default[i], "{} at LED {}", map.id, i + 1);
                }
            }
        }
        let by_id = |id: &str| shipped().iter().find(|m| m.id == id).unwrap().keys();
        let (ansi, iso) = (by_id("evision-full-ansi"), by_id("evision-full-iso"));
        // The three positions the sources do not agree on.
        assert_eq!((ansi[55].is_some(), ansi[75].is_some(), ansi[85].is_some()), (true, false, false));
        assert_eq!((iso[55].is_some(), iso[75].is_some(), iso[85].is_some()), (false, true, true));
        assert!(by_id("evision-tkl-ansi")[123].is_none(), "no keypad on a TKL");
        assert!(by_id("evision-blank").iter().all(Option::is_none));
        let tkl = shipped().iter().find(|m| m.id == "evision-tkl-ansi").unwrap();
        assert_eq!((tkl.size.as_str(), tkl.layout.as_str()), ("tkl", "ansi"));
    }

    #[test]
    fn the_gmmk_tkl_map_from_issue_218_names_the_87_keys_of_the_board_with_fn_in_place_of_a_right_win() {
        let map = shipped().iter().find(|m| m.id == "evision-gmmk-tkl-rgb").unwrap();
        assert_eq!(
            (map.size.as_str(), map.layout.as_str(), map.controllers.as_slice()),
            ("tkl", "ansi", ["320f:5064".to_string()].as_slice())
        );
        let keys = map.keys();
        assert_eq!(keys.iter().filter(|k| k.is_some()).count(), 87, "the 87 keys of an ANSI TKL, Fn among them");
        assert_eq!(keys[1], Some(KeyAction::Key { usage: 41 }), "Esc is LED 2");
        assert_eq!(keys[21 * 4 + 7], Some(KeyAction::Fn));
        assert_eq!(keys[21 * 3 + 6], Some(KeyAction::Modifier { bit: 0x02 }), "left Shift");
        assert!(map.fits("320f:5064") && !map.fits("320f:505b"));
    }

    #[test]
    fn keys_become_what_the_key_table_calls_them() {
        let mut m = map();
        usage_at(&mut m, 0, LedKey::Usage(0xE4));
        usage_at(&mut m, 1, LedKey::Usage(0x04));
        usage_at(&mut m, 2, LedKey::Usage(0));
        usage_at(&mut m, 3, LedKey::Fn);
        let keys = m.keys();
        assert_eq!(keys.len(), 126);
        assert_eq!(keys[0], Some(KeyAction::Modifier { bit: 0x10 }), "right Ctrl is usage e4");
        assert_eq!(keys[1], Some(KeyAction::Key { usage: 0x04 }));
        assert_eq!(keys[2], None);
        assert_eq!(keys[3], Some(KeyAction::Fn));
    }

    #[test]
    fn a_map_that_does_not_fit_is_refused_with_the_reason() {
        let ok = |m: &LedMap| LedMap::parse(&m.to_json()).map(|_| ());
        assert_eq!(ok(&map()), Ok(()));
        let refused = |change: &dyn Fn(&mut LedMap)| {
            let mut m = map();
            change(&mut m);
            LedMap::parse(&m.to_json()).unwrap_err()
        };
        assert!(refused(&|m| m.format = 2).contains("format 2"));
        assert!(refused(&|m| m.family = "razer".into()).contains("unknown family"));
        assert!(refused(&|m| m.id = "My Map".into()).contains("lower case"));
        assert!(refused(&|m| m.id = "-x".into()).contains("hyphen"));
        assert!(refused(&|m| m.name = "  ".into()).contains("name"));
        assert!(refused(&|m| m.name = "a\nb".into()).contains("name"));
        assert!(refused(&|m| m.notes = "x".repeat(MAX_NOTES + 1)).contains("notes"));
        assert!(refused(&|m| m.size = "huge".into()).contains("size"));
        assert!(refused(&|m| m.layout = "dvorak".into()).contains("layout"));
        assert!(refused(&|m| m.controllers = vec!["320F:5064".into()]).contains("USB id"));
        assert!(refused(&|m| m.controllers = vec!["320f:5064".into(); 17]).contains("at most"));
        assert!(refused(&|m| m.columns = 20).contains("21 LEDs in a row"));
        assert!(refused(&|m| m.keys[2].pop().map(drop).unwrap_or(())).contains("row 3 has 20"));
        assert!(refused(&|m| _ = m.keys.pop()).contains("126 LEDs"));
        assert!(refused(&|m| usage_at(m, 13, LedKey::Usage(3))).contains("not the usage of a key"));
        assert!(refused(&|m| usage_at(m, 13, LedKey::Usage(0xA5))).contains("not the usage of a key"));
        assert!(refused(&|m| usage_at(m, 13, LedKey::Usage(0x29))).contains("usage 41 is on LED 1 and on LED 14"));
        assert!(refused(&|m| usage_at(m, 13, LedKey::Fn)).contains("\"fn\" is on LED 14 and on LED 111"));
    }

    #[test]
    fn text_that_is_not_a_map_is_refused() {
        let good = map().to_json();
        assert!(LedMap::parse("").unwrap_err().contains("not an LED map"));
        assert!(LedMap::parse("[1, 2]").unwrap_err().contains("not an LED map"));
        assert!(
            LedMap::parse(&good.replace("\"verified\"", "\"extra\": 1, \"verified\""))
                .unwrap_err()
                .contains("unknown field")
        );
        assert!(LedMap::parse(&good.replacen("41,", "\"esc\",", 1)).unwrap_err().contains("neither a key usage nor"));
        assert!(LedMap::parse(&good.replacen("41,", "300,", 1)).unwrap_err().contains("not a key usage"));
        assert!(LedMap::parse(&good.replacen("41,", "-1,", 1)).unwrap_err().contains("not a key usage"));
        assert!(LedMap::parse(&" ".repeat(MAX_BYTES + 1)).unwrap_err().contains("too big"));
    }

    #[test]
    fn ids_come_from_names() {
        assert_eq!(slug("Glorious GMMK TKL (ANSI)"), "glorious-gmmk-tkl-ansi");
        assert_eq!(slug("  --Ünï ‑ 75% "), "n-75");
        assert_eq!(slug("???"), "");
        assert!(slug(&"ab ".repeat(40)).len() <= MAX_ID);
    }

    #[test]
    fn the_default_is_used_until_a_map_is_picked_for_the_keyboard() {
        let mut config = AppConfig::default();
        let r = resolve(EVISION, "320f:5064", &config).unwrap();
        assert_eq!((r.map.id.as_str(), r.chosen, r.user, r.missing.as_deref()), (EVISION_DEFAULT, false, false, None));
        choose(&mut config, EVISION, "320f:5064", Some("evision-tkl-ansi")).unwrap();
        let r = resolve(EVISION, "320f:5064", &config).unwrap();
        assert_eq!((r.map.id.as_str(), r.chosen), ("evision-tkl-ansi", true));
        // Another keyboard, another id: unchanged.
        assert_eq!(resolve(EVISION, "320f:5000", &config).unwrap().map.id, EVISION_DEFAULT);
        assert!(choose(&mut config, EVISION, "320f:5064", Some("nothing")).unwrap_err().contains("no LED map"));
        assert!(choose(&mut config, "razer", "1532:0001", Some("evision-tkl-ansi")).is_err(), "maps of another family");
        choose(&mut config, EVISION, "320f:5064", None).unwrap();
        assert_eq!(resolve(EVISION, "320f:5064", &config).unwrap().map.id, EVISION_DEFAULT);
        assert!(resolve("razer", "1532:0001", &config).is_none());
    }

    #[test]
    fn the_maps_offered_are_the_shipped_ones_then_the_users_with_the_ones_that_fit_marked() {
        let mut config = AppConfig::default();
        let mut mine = map();
        mine.id = String::new();
        mine.name = "My GMMK".into();
        mine.controllers = vec!["320f:5064".into()];
        let saved = save_user(&mut config, mine).unwrap();
        assert_eq!(saved.id, "my-my-gmmk");
        choose(&mut config, EVISION, "320f:5064", Some(&saved.id)).unwrap();
        let c = choices(EVISION, "320f:5064", &config).unwrap();
        assert_eq!(c.maps.len(), shipped().len() + 1);
        assert_eq!((c.selected.as_deref(), c.effective.as_str()), (Some("my-my-gmmk"), "my-my-gmmk"));
        let last = c.maps.last().unwrap();
        assert!(last.info.user && last.info.chosen && last.fits);
        assert!(c.maps.iter().filter(|m| !m.info.user).all(|m| m.fits), "shipped maps list the three ids");
        let other = choices(EVISION, "320f:505b", &config).unwrap();
        assert!(!other.maps.last().unwrap().fits, "listed for 320f:5064 only");
        assert_eq!(other.effective, EVISION_DEFAULT);
    }

    #[test]
    fn a_map_of_the_users_is_kept_replaced_and_deleted() {
        let mut config = AppConfig::default();
        let mut mine = map();
        mine.id = "evision-default".into();
        mine.name = "  Mine  ".into();
        mine.verified = true;
        let first = save_user(&mut config, mine.clone()).unwrap();
        assert_eq!(
            (first.id.as_str(), first.name.as_str(), first.verified),
            ("my-mine", "Mine", false),
            "a shipped id is not taken"
        );
        // The same id again replaces it; a name that gives the same id gets the next number.
        let mut edited = first.clone();
        usage_at(&mut edited, 13, LedKey::Usage(0));
        assert_eq!(save_user(&mut config, edited.clone()).unwrap().id, "my-mine");
        assert_eq!(config.user_led_maps, vec![edited]);
        mine.id = String::new();
        assert_eq!(save_user(&mut config, mine).unwrap().id, "my-mine-2");
        // An invalid map is not kept.
        let mut bad = map();
        bad.id = "x".into();
        bad.size = "huge".into();
        assert!(save_user(&mut config, bad).is_err());
        assert_eq!(config.user_led_maps.len(), 2);
        choose(&mut config, EVISION, "320f:5064", Some("my-mine")).unwrap();
        assert!(delete_user(&mut config, "my-mine"));
        assert!(config.led_map_choices.is_empty(), "the choice that named it goes too");
        assert!(!delete_user(&mut config, "evision-default"), "shipped maps stay");
        assert_eq!(shipped().len(), SHIPPED_FILES.len());
    }

    #[test]
    fn a_picked_map_that_is_gone_falls_back_to_the_default_and_says_so() {
        let mut config = AppConfig::default();
        config.led_map_choices.insert("320f:5064".into(), "my-lost-map".into());
        let r = resolve(EVISION, "320f:5064", &config).unwrap();
        assert_eq!((r.map.id.as_str(), r.chosen, r.missing.as_deref()), (EVISION_DEFAULT, false, Some("my-lost-map")));
        // A user map that was edited by hand into something invalid is not used either.
        let mut broken = map();
        broken.id = "my-broken".into();
        broken.size = "huge".into();
        config.user_led_maps.push(broken);
        config.led_map_choices.insert("320f:5064".into(), "my-broken".into());
        assert_eq!(resolve(EVISION, "320f:5064", &config).unwrap().missing.as_deref(), Some("my-broken"));
    }

    #[test]
    fn a_settings_file_from_before_the_maps_still_loads() {
        let config: AppConfig = serde_json::from_str("{\"version\": 1, \"start_hidden\": true}").unwrap();
        assert!(config.led_map_choices.is_empty() && config.user_led_maps.is_empty());
        let mut with = AppConfig::default();
        save_user(&mut with, map()).unwrap();
        choose(&mut with, EVISION, "320f:5064", Some("my-full-size-ansi-and-iso-keys-named-default")).unwrap();
        let back: AppConfig = serde_json::from_str(&serde_json::to_string(&with).unwrap()).unwrap();
        assert_eq!(back, with);
    }
}
