//! Which devices a generated block lists: `razer`, `Razer:experimental`, `pulsar+nordic`…
//!
//! A selector is one or more groups joined by `+`. A group is words joined by `:`, and takes the
//! devices that match every word: a family (`razer`, `logitech-onboard`), a brand (`Cooler Master`),
//! a level (`supported`, `experimental`, `read-only`, `by-memory-format`, `recognized`), a kind
//! (`mouse`, `keyboard`, `receiver`), a model's name (`G502 HERO`), `cable` (it has a USB id of its own),
//! `wireless` (it is reached through a LIGHTSPEED receiver), `colour` (a Razer mouse that takes one colour) or
//! `battery` (a Razer mouse whose battery is read). `all` takes every device.

use perihub_core::peripheral::Protocol;

use crate::catalog::{Device, Kind, Level, Source};

fn matches(device: &Device, word: &str) -> bool {
    match word {
        "all" => true,
        "supported" => device.level == Level::Supported,
        "experimental" => device.level == Level::Experimental,
        "read-only" => device.level == Level::ReadOnly,
        "by-memory-format" => device.level == Level::ByMemoryFormat,
        "recognized" => device.level == Level::Recognized,
        "mouse" => device.kind == Kind::Mouse,
        "keyboard" => device.kind == Kind::Keyboard,
        "receiver" => device.kind == Kind::Receiver,
        "cable" => !device.product_ids.is_empty(),
        "wireless" => device.wireless_id.is_some(),
        "colour" => {
            matches!(device.model, Source::Peripheral(m) if matches!(m.protocol, Protocol::Razer(p) if p.frame.is_some()))
        }
        "battery" => {
            matches!(device.model, Source::Peripheral(m) if matches!(m.protocol, Protocol::Razer(p) if p.battery.is_some()))
        }
        _ => device.family == word || device.brand == word || device.name == word,
    }
}

/// The devices a selector takes, in the order of the tables. It must take at least one: a selector
/// that takes none is a typo, or a family that was renamed.
pub fn select<'a>(devices: &'a [Device], selector: &str) -> Vec<&'a Device> {
    let groups: Vec<Vec<&str>> = selector.split('+').map(|g| g.split(':').map(str::trim).collect()).collect();
    for word in groups.iter().flatten() {
        assert!(devices.iter().any(|d| matches(d, word)), "selector {selector:?}: nothing is {word:?}");
    }
    // A model with two ids at different levels (the DeathAdder V3 Pro (Wired), 00b6 confirmed and 00c2 not) is
    // listed once, at its best level: a group asking for a lower level leaves it out.
    const LOWER: [&str; 4] = ["experimental", "read-only", "by-memory-format", "recognized"];
    let supported =
        |d: &Device| devices.iter().any(|o| o.level == Level::Supported && o.brand == d.brand && o.name == d.name);
    let found: Vec<&Device> = devices
        .iter()
        .filter(|d| {
            groups
                .iter()
                .any(|g| g.iter().all(|w| matches(d, w)) && !(g.iter().any(|w| LOWER.contains(w)) && supported(d)))
        })
        .collect();
    assert!(!found.is_empty(), "selector {selector:?} takes no device");
    found
}

/// The names of the devices a selector takes, each once.
pub fn names<'a>(devices: &'a [Device], selector: &str) -> Vec<&'a str> {
    let mut names: Vec<&str> = Vec::new();
    for d in select(devices, selector) {
        if !names.contains(&d.name.as_str()) {
            names.push(&d.name);
        }
    }
    names
}

/// The `(brand, name)` pairs of the devices a selector takes, each once.
pub fn models<'a>(devices: &'a [Device], selector: &str) -> Vec<(&'a str, &'a str)> {
    let mut models: Vec<(&str, &str)> = Vec::new();
    for d in select(devices, selector) {
        let pair = (d.brand, d.name.as_str());
        if !models.contains(&pair) {
            models.push(pair);
        }
    }
    models
}

/// How many brands the devices a selector takes belong to.
pub fn brands(devices: &[Device], selector: &str) -> usize {
    let mut brands: Vec<&str> = select(devices, selector).into_iter().map(|d| d.brand).collect();
    brands.sort_unstable();
    brands.dedup();
    brands.len()
}

/// Fills every generated block of a file. A block starts with `<!-- generated: KIND SELECTOR -->`
/// and ends with `<!-- end generated -->`. `render` gets the kind, the selector and the indentation
/// of the line the block starts on, and returns what goes between the markers.
pub fn fill(text: &str, path: &str, render: impl Fn(&str, &str, &str) -> String) -> String {
    const START: &str = "<!-- generated: ";
    const END: &str = "<!-- end generated -->";
    let mut out = String::new();
    let mut rest = text;
    while let Some(i) = rest.find(START) {
        let close = i + rest[i..].find("-->").unwrap_or_else(|| panic!("{path}: unclosed marker")) + 3;
        let spec = rest[i + START.len()..close - 3].trim();
        let (kind, selector) =
            spec.split_once(' ').unwrap_or_else(|| panic!("{path}: marker {spec:?} needs a kind and a selector"));
        let end = close + rest[close..].find(END).unwrap_or_else(|| panic!("{path}: {spec:?} has no end marker"));
        let line_start = rest[..i].rfind('\n').map_or(0, |n| n + 1);
        let indent: String = rest[line_start..i].chars().take_while(|c| c.is_whitespace()).collect();
        out.push_str(&rest[..close]);
        out.push_str(&render(kind, selector, &indent));
        rest = &rest[end..];
    }
    out + rest
}

/// Lines between the markers of a block that spans lines.
pub fn block(lines: impl IntoIterator<Item = String>, indent: &str) -> String {
    let mut out = String::from("\n");
    for line in lines {
        out.push_str(indent);
        out.push_str(&line);
        out.push('\n');
    }
    out + indent
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_model_confirmed_by_one_of_its_ids_is_listed_only_as_supported() {
        // The DeathAdder V3 Pro (Wired) has two ids: 00b6 confirmed, 00c2 not.
        let devices = crate::catalog::devices_with(&|vendor, product| (vendor, product) == (0x1532, 0x00b6));
        let name = "DeathAdder V3 Pro (Wired)";
        assert!(names(&devices, "Razer:supported").contains(&name));
        assert!(!names(&devices, "Razer:experimental").contains(&name));
        assert!(names(&devices, "Razer").contains(&name));
        // Without the confirmation it stays experimental.
        let devices = crate::catalog::devices_with(&|_, _| false);
        assert!(names(&devices, "Razer:experimental").contains(&name));
    }
}
