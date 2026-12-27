//! cargo xtask add-model: adds a read-only (or safe default) model to a regular driver table.
//!
//!   cargo xtask add-model <family> <vvvv:pppp> --name "<Model Name>" [--issue <N>] [--source "<Source>"] [--dry-run]
//!
//! It validates the lowercase USB id, refuses ids PeriHub already knows or empty names, inserts a
//! formatted entry into the driver's `MODELS` table, adds a line under "### New devices" in
//! `CHANGELOG.md`, and runs `cargo xtask gen` (unless `--dry-run`, which prints what would change
//! without writing any file).

use std::fs;

use crate::catalog::{self, Device};
use crate::confirm;

const CHANGELOG_PATH: &str = "CHANGELOG.md";
const ISSUES_URL: &str = "https://github.com/hex-dump/perihub/issues/";
const MODELS_ANCHOR: &str = "pub const MODELS: &[Model] = &[";
const USAGE: &str = "usage: cargo xtask add-model <family> <vvvv:pppp> --name \"<Model Name>\" [--issue <N>] [--source \"<Source>\"] [--dry-run]";

/// How `add-model` describes a supported driver family.
#[derive(Debug, Clone, Copy)]
pub struct FamilySpec {
    pub key: &'static str,
    pub path: &'static str,
    pub brand: &'static str,
    /// When the driver's constructor helper hardcodes a vendor id, require this exact id.
    pub fixed_vendor: Option<u16>,
    /// Short note for the CHANGELOG entry and summary output.
    pub level_note: &'static str,
}

pub const FAMILIES: &[FamilySpec] = &[
    FamilySpec {
        key: "evision",
        path: "crates/perihub-core/src/peripheral/evision.rs",
        brand: "EVision",
        fixed_vendor: None,
        level_note: "read only",
    },
    FamilySpec {
        key: "wraith",
        path: "crates/perihub-core/src/peripheral/wraith.rs",
        brand: "Artery",
        fixed_vendor: None,
        level_note: "read only",
    },
    FamilySpec {
        key: "yjx",
        path: "crates/perihub-core/src/peripheral/yjx.rs",
        brand: "YJX",
        fixed_vendor: None,
        level_note: "read only",
    },
    FamilySpec {
        key: "sinowealth",
        path: "crates/perihub-core/src/peripheral/sinowealth_receiver.rs",
        brand: "SinoWealth",
        fixed_vendor: None,
        level_note: "read only",
    },
    FamilySpec {
        key: "sinowealth-keyboard",
        path: "crates/perihub-core/src/peripheral/sinowealth_keyboard.rs",
        brand: "SinoWealth",
        fixed_vendor: None,
        level_note: "read only",
    },
    FamilySpec {
        key: "attack-shark",
        path: "crates/perihub-core/src/peripheral/attack_shark.rs",
        brand: "Attack Shark",
        fixed_vendor: None,
        level_note: "experimental",
    },
    FamilySpec {
        key: "mchose",
        path: "crates/perihub-core/src/peripheral/mchose.rs",
        brand: "MCHOSE",
        fixed_vendor: None,
        level_note: "read only",
    },
    FamilySpec {
        key: "asus",
        path: "crates/perihub-core/src/peripheral/asus.rs",
        brand: "ASUS",
        fixed_vendor: Some(0x0B05),
        level_note: "read only (unsettled layout and DPI)",
    },
    FamilySpec {
        key: "pulsar",
        path: "crates/perihub-core/src/peripheral/pulsar.rs",
        brand: "Pulsar",
        fixed_vendor: Some(0x3710),
        level_note: "experimental",
    },
    FamilySpec {
        key: "corsair-legacy",
        path: "crates/perihub-core/src/peripheral/corsair_legacy.rs",
        brand: "Corsair",
        fixed_vendor: Some(0x1B1C),
        level_note: "read only",
    },
    FamilySpec {
        key: "steelseries-apex",
        path: "crates/perihub-core/src/peripheral/steelseries_apex.rs",
        brand: "SteelSeries",
        fixed_vendor: Some(0x1038),
        level_note: "experimental",
    },
];

pub fn family_spec(key: &str) -> Result<&'static FamilySpec, String> {
    FAMILIES.iter().find(|f| f.key == key).ok_or_else(|| {
        let supported: Vec<&str> = FAMILIES.iter().map(|f| f.key).collect();
        format!("unknown family {key:?}; supported families: {}", supported.join(", "))
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub family: String,
    pub vendor_id: u16,
    pub product_id: u16,
    pub name: String,
    pub issue: Option<u32>,
    pub source: Option<String>,
    pub dry_run: bool,
}

impl Request {
    pub fn usb_id(&self) -> String {
        format!("{:04x}:{:04x}", self.vendor_id, self.product_id)
    }
}

/// Validates a strictly lowercase `vvvv:pppp` USB id.
pub fn parse_usb_id(text: &str) -> Result<(u16, u16), String> {
    let err = || format!("USB id {text:?} must be lowercase hex vvvv:pppp (e.g. 320f:505b)");
    let (v, p) = text.split_once(':').ok_or_else(err)?;
    let parse_part = |s: &str| {
        if s.len() != 4 || !s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
            return None;
        }
        u16::from_str_radix(s, 16).ok()
    };
    Ok((parse_part(v).ok_or_else(err)?, parse_part(p).ok_or_else(err)?))
}

pub fn validate_name(name: &str) -> Result<String, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("--name must not be empty".into());
    }
    if trimmed.chars().any(|c| c.is_control()) {
        return Err("--name must not contain control characters or newlines".into());
    }
    Ok(trimmed.to_string())
}

pub fn parse(args: &[String]) -> Result<Request, String> {
    let mut positionals = Vec::new();
    let mut name = None;
    let mut issue = None;
    let mut source = None;
    let mut dry_run = false;

    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--name" => name = Some(it.next().ok_or("--name needs a model name")?.clone()),
            "--issue" => {
                let raw = it.next().ok_or("--issue needs a positive number")?;
                let n: u32 = raw
                    .parse()
                    .ok()
                    .filter(|&n| n > 0)
                    .ok_or_else(|| format!("--issue must be a positive number: {raw:?}"))?;
                issue = Some(n);
            }
            "--source" => {
                let raw = it.next().ok_or("--source needs a value")?;
                let trimmed = raw.trim();
                if trimmed.is_empty() {
                    return Err("--source must not be empty".into());
                }
                if trimmed.chars().any(|c| c.is_control()) {
                    return Err("--source must not contain control characters or newlines".into());
                }
                source = Some(trimmed.to_string());
            }
            "--dry-run" => dry_run = true,
            other if other.starts_with('-') => return Err(format!("unknown option {other:?}\n{USAGE}")),
            other => positionals.push(other.to_string()),
        }
    }

    let [family, raw_id] = positionals.as_slice() else {
        return Err(USAGE.into());
    };
    let spec = family_spec(family)?;
    let (vendor_id, product_id) = parse_usb_id(raw_id)?;
    if let Some(expected) = spec.fixed_vendor
        && vendor_id != expected
    {
        return Err(format!("family {family:?} only uses vendor id {expected:04x}, got {vendor_id:04x}"));
    }
    let name = validate_name(name.as_deref().ok_or_else(|| format!("--name is required\n{USAGE}"))?)?;
    Ok(Request { family: family.clone(), vendor_id, product_id, name, issue, source, dry_run })
}

/// Checks that `(vendor_id, product_id)` is not already in the catalogue.
pub fn check_not_duplicate(vendor_id: u16, product_id: u16, devices: &[Device]) -> Result<(), String> {
    if let Some(existing) = devices.iter().find(|d| {
        d.vendor_id == vendor_id
            && (d.product_ids.contains(&product_id)
                || d.wireless_id == Some(product_id)
                || d.bluetooth_id == Some(product_id))
    }) {
        return Err(format!(
            "{vendor_id:04x}:{product_id:04x} is already in the catalogue ({} {})",
            existing.brand, existing.name
        ));
    }
    Ok(())
}

fn rust_str(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

/// Renders the Rust `MODELS` entry for `req`, matching each driver table's existing style.
pub fn render_entry(req: &Request) -> Result<String, String> {
    let v = format!("{:04X}", req.vendor_id);
    let p = format!("{:04X}", req.product_id);
    let name = rust_str(&req.name);
    let entry = match req.family.as_str() {
        "evision" => format!("    keyboard(0x{v}, &[0x{p}], \"{name}\", READ),"),
        "wraith" => format!(
            "    Model {{\n        vendor_id: 0x{v},\n        product_ids: &[0x{p}],\n        brand: \"Artery\",\n        name: \"{name}\",\n        kind: Kind::Keyboard,\n        interface: Some(2),\n        usage_page: Some(0xFF1B),\n        protocol: Protocol::Wraith(Params::READ),\n    }},"
        ),
        "yjx" => {
            let receiver = req.vendor_id == 0xA8A5;
            format!(
                "    Model {{\n        vendor_id: 0x{v},\n        product_ids: &[0x{p}],\n        brand: \"YJX\",\n        name: \"{name}\",\n        kind: Kind::Mouse,\n        interface: Some(2),\n        usage_page: Some(0xFF01),\n        protocol: Protocol::Yjx(Params {{ receiver: {receiver} }}),\n    }},"
            )
        }
        "sinowealth" => format!(
            "    Model {{\n        vendor_id: 0x{v},\n        product_ids: &[0x{p}],\n        brand: \"SinoWealth\",\n        name: \"{name}\",\n        kind: Kind::Mouse,\n        interface: Some(1),\n        usage_page: Some(0xFF00),\n        protocol: Protocol::SinowealthReceiver,\n    }},"
        ),
        "sinowealth-keyboard" => format!(
            "    Model {{\n        vendor_id: 0x{v},\n        product_ids: &[0x{p}],\n        brand: \"SinoWealth\",\n        name: \"{name}\",\n        kind: Kind::Keyboard,\n        interface: Some(INTERFACE),\n        usage_page: Some(USAGE_PAGE),\n        protocol: Protocol::SinowealthKeyboard,\n    }},"
        ),
        "attack-shark" => format!(
            "    Model {{\n        vendor_id: 0x{v},\n        product_ids: &[0x{p}],\n        brand: \"Attack Shark\",\n        name: \"{name}\",\n        kind: Kind::Mouse,\n        interface: Some(2),\n        usage_page: Some(0x000B),\n        protocol: Protocol::AttackShark,\n    }},"
        ),
        "mchose" => format!(
            "    Model {{\n        vendor_id: 0x{v},\n        product_ids: &[0x{p}],\n        brand: \"MCHOSE\",\n        name: \"{name}\",\n        kind: Kind::Mouse,\n        interface: None,\n        usage_page: Some(0xFF01),\n        protocol: Protocol::Mchose,\n    }},"
        ),
        "asus" => format!(
            "    mouse(&[0x{p}], \"{name}\", None, params(1, 2, (100, 8000, 100), 0, 6, DPI_UNSETTLED | LAYOUT_UNSETTLED)),"
        ),
        "pulsar" => format!("    pulsar(&[0x{p}], \"{name}\", SONIX_5),"),
        "corsair-legacy" => format!(
            "    model(&[0x{p}], Params {{ product_id: 0x{p}, name: \"{name}\", read_only: true, layout: false }}),"
        ),
        "steelseries-apex" => format!("    apex(&[0x{p}], \"{name}\", GEN1),"),
        other => return Err(format!("unknown family {other:?}")),
    };
    Ok(entry)
}

/// Inserts `entry` at the end of `pub const MODELS: &[Model] = &[...];`, keeping formatting clean
/// for both multi-line and single-line tables.
pub fn insert_model(source: &str, entry: &str) -> Result<String, String> {
    let start = source.find(MODELS_ANCHOR).ok_or_else(|| format!("driver table has no {MODELS_ANCHOR:?}"))?;
    let body_start = start + MODELS_ANCHOR.len();
    let bytes = source.as_bytes();
    let mut i = body_start;
    let mut depth = 1usize;
    let mut in_string = false;
    let mut in_line_comment = false;
    let mut block_comment_depth = 0usize;

    while i < bytes.len() && depth > 0 {
        let b = bytes[i];
        let next = bytes.get(i + 1).copied();
        if in_line_comment {
            if b == b'\n' {
                in_line_comment = false;
            }
            i += 1;
            continue;
        }
        if block_comment_depth > 0 {
            if b == b'/' && next == Some(b'*') {
                block_comment_depth += 1;
                i += 2;
            } else if b == b'*' && next == Some(b'/') {
                block_comment_depth -= 1;
                i += 2;
            } else {
                i += 1;
            }
            continue;
        }
        if in_string {
            if b == b'\\' {
                i += 2;
                continue;
            }
            if b == b'"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        match (b, next) {
            (b'/', Some(b'/')) => {
                in_line_comment = true;
                i += 2;
            }
            (b'/', Some(b'*')) => {
                block_comment_depth = 1;
                i += 2;
            }
            (b'"', _) => {
                in_string = true;
                i += 1;
            }
            (b'[', _) => {
                depth += 1;
                i += 1;
            }
            (b']', _) => {
                depth -= 1;
                if depth == 0 {
                    break;
                }
                i += 1;
            }
            _ => i += 1,
        }
    }

    if depth != 0 {
        return Err("the MODELS table does not close with ']'".into());
    }

    let close = i;
    let inner = &source[body_start..close];
    if !inner.contains('\n') {
        // Expand single-line tables such as `pub const MODELS: &[Model] = &[Model { ... }];`
        // or `pub const MODELS: &[Model] = &[model(...), model(...)];` into multi-line layout.
        let trimmed = inner.trim();
        let existing = if trimmed.is_empty() {
            String::new()
        } else {
            let mut items = split_top_level(trimmed);
            for item in &mut items {
                *item = item.trim().to_string();
            }
            let mut block = String::new();
            for item in items.into_iter().filter(|s| !s.is_empty()) {
                block.push_str("    ");
                block.push_str(&item);
                block.push_str(",\n");
            }
            block
        };
        return Ok(format!("{}\n{existing}{entry}\n{}", &source[..body_start], &source[close..]));
    }

    let head = source[..close].trim_end();
    let comma = if head.ends_with(',') || source[body_start..close].trim().is_empty() { "" } else { "," };
    if !inner.starts_with('\n') && !inner.trim().is_empty() {
        // Expand `pub const MODELS: &[Model] = &[Model {\n...\n}];` onto its own lines.
        let indented = inner
            .trim_end()
            .lines()
            .map(|l| if l.is_empty() { String::new() } else { format!("    {l}") })
            .collect::<Vec<_>>()
            .join("\n");
        return Ok(format!("{}\n{indented}{comma}\n{entry}\n{}", &source[..body_start], &source[close..]));
    }
    Ok(format!("{head}{comma}\n{entry}\n{}", &source[close..]))
}

/// Splits a comma-separated list at depth 0 (outside `()`, `[]`, `{}` and strings).
fn split_top_level(text: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut start = 0;
    let mut depth = 0usize;
    let mut in_string = false;
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if in_string {
            if b == b'\\' {
                i += 2;
                continue;
            }
            if b == b'"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        match b {
            b'"' => in_string = true,
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth = depth.saturating_sub(1),
            b',' if depth == 0 => {
                parts.push(text[start..i].to_string());
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    if start < text.len() {
        parts.push(text[start..].to_string());
    }
    parts
}

/// Formats the CHANGELOG line under `## Unreleased` -> `### New devices`.
pub fn changelog_line(req: &Request, spec: &FamilySpec) -> String {
    let id = req.usb_id();
    let mut refs = Vec::new();
    if let Some(issue) = req.issue {
        refs.push(format!("[#{issue}]({ISSUES_URL}{issue})"));
    }
    if let Some(source) = &req.source {
        refs.push(format!("source: {source}"));
    }
    let meta = if refs.is_empty() { String::new() } else { format!(" ({})", refs.join(", ")) };
    format!("- **{} {} (`{id}`), {}{meta}**: added to `{}`.", spec.brand, req.name, spec.level_note, spec.path)
}

pub fn run(args: &[String]) -> Result<(), String> {
    let req = parse(args)?;
    let spec = family_spec(&req.family)?;
    check_not_duplicate(req.vendor_id, req.product_id, &catalog::devices())?;

    let entry = render_entry(&req)?;
    let log_line = changelog_line(&req, spec);
    let root = crate::root();
    let read = |path: &str| {
        fs::read_to_string(root.join(path)).map(|s| s.replace("\r\n", "\n")).map_err(|e| format!("{path}: {e}"))
    };
    let old_driver = read(spec.path)?;
    let new_driver = insert_model(&old_driver, &entry)?;
    let old_log = read(CHANGELOG_PATH)?;
    let new_log = confirm::add_changelog_line(&old_log, &log_line)?;

    if req.dry_run {
        println!("Dry run: no files written and cargo xtask gen not executed.");
        println!("Family: {} ({})", spec.key, spec.brand);
        println!("USB ID: {}", req.usb_id());
        println!("Name:   {}", req.name);
        println!("Level:  {}", spec.level_note);
        println!("Driver: {}", spec.path);
        println!("Entry:\n{entry}");
        println!("CHANGELOG line:\n{log_line}");
        return Ok(());
    }

    fs::write(root.join(spec.path), new_driver).map_err(|e| format!("{}: {e}", spec.path))?;
    fs::write(root.join(CHANGELOG_PATH), new_log).map_err(|e| format!("{CHANGELOG_PATH}: {e}"))?;
    confirm::regenerate()?;
    println!(
        "added {} {} ({}, {}) to {} and {}; generated files updated",
        spec.brand,
        req.name,
        req.usb_id(),
        spec.level_note,
        spec.path,
        CHANGELOG_PATH
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn parses_valid_and_rejects_invalid_arguments() {
        let req = parse(&args(&[
            "evision",
            "320f:5199",
            "--name",
            "Test Board",
            "--issue",
            "512",
            "--source",
            "device report",
            "--dry-run",
        ]))
        .unwrap();
        assert_eq!(req.family, "evision");
        assert_eq!(req.vendor_id, 0x320F);
        assert_eq!(req.product_id, 0x5199);
        assert_eq!(req.name, "Test Board");
        assert_eq!(req.issue, Some(512));
        assert_eq!(req.source.as_deref(), Some("device report"));
        assert!(req.dry_run);

        for bad in [
            // Missing flags or positionals
            &["evision", "320f:5199"][..],
            &["evision", "--name", "X"],
            &["evision", "320f:5199", "--name", ""],
            &["evision", "320f:5199", "--name", "   "],
            // Uppercase / malformed USB ID
            &["evision", "320F:5199", "--name", "X"],
            &["evision", "320f:519", "--name", "X"],
            &["evision", "0x320f:5199", "--name", "X"],
            &["evision", "320f-5199", "--name", "X"],
            // Invalid family or vendor mismatch for fixed-vendor helper families
            &["unknown", "1234:5678", "--name", "X"],
            &["asus", "1234:5678", "--name", "X"],
            &["pulsar", "1234:5678", "--name", "X"],
            &["corsair-legacy", "1234:5678", "--name", "X"],
            &["steelseries-apex", "1234:5678", "--name", "X"],
            // Bad issue / source / option
            &["evision", "320f:5199", "--name", "X", "--issue", "0"],
            &["evision", "320f:5199", "--name", "X", "--issue", "abc"],
            &["evision", "320f:5199", "--name", "X", "--source", "  "],
            &["evision", "320f:5199", "--name", "X", "--bogus"],
        ] {
            assert!(parse(&args(bad)).is_err(), "expected error for {bad:?}");
        }
    }

    #[test]
    fn rejects_duplicate_usb_ids_in_catalogue() {
        let devices = catalog::devices();
        let existing = devices.iter().find(|d| !d.product_ids.is_empty()).unwrap();
        let err = check_not_duplicate(existing.vendor_id, existing.product_ids[0], &devices).unwrap_err();
        assert!(err.contains("already in the catalogue"), "{err}");
        assert!(check_not_duplicate(0xDEAD, 0xBEEF, &devices).is_ok());
    }

    #[test]
    fn inserts_into_all_supported_real_driver_tables() {
        let samples = [
            ("evision", "320f:5199", "Test EVision"),
            ("wraith", "2e3c:c399", "Test W669"),
            ("yjx", "a8a5:2299", "Test YJX"),
            ("sinowealth", "258a:0099", "Test SW Receiver"),
            ("sinowealth-keyboard", "258a:0199", "Test SW Keyboard"),
            ("attack-shark", "1d57:fa99", "Test X99"),
            ("mchose", "3837:1099", "Test M99"),
            ("asus", "0b05:1f99", "Test ROG"),
            ("pulsar", "3710:3499", "Test Pulsar"),
            ("corsair-legacy", "1b1c:1b99", "Test K99"),
            ("steelseries-apex", "1038:1699", "Test Apex"),
        ];
        for (family, id, name) in samples {
            let req = parse(&args(&[family, id, "--name", name])).unwrap();
            let spec = family_spec(family).unwrap();
            let source = fs::read_to_string(crate::root().join(spec.path)).unwrap().replace("\r\n", "\n");
            let entry = render_entry(&req).unwrap();
            let updated = insert_model(&source, &entry).unwrap_or_else(|e| panic!("{family}: {e}"));
            assert!(updated.contains(&entry), "{family}: missing entry:\n{entry}");
            assert!(updated.len() > source.len(), "{family}: file did not grow");
            // Ensure we kept all closing syntax and didn't eat the bracket or semicolon.
            assert!(updated.contains("];"), "{family}: missing table closing ];");
        }
    }

    #[test]
    fn handles_single_line_and_multiline_tables_and_comments() {
        let single_struct =
            "pub const MODELS: &[Model] = &[Model {\n    vendor_id: 0x0001,\n    product_ids: &[0x0002],\n}];\n";
        let out = insert_model(single_struct, "    Model { vendor_id: 0x0001, product_ids: &[0x0003] },").unwrap();
        assert!(out.contains("pub const MODELS: &[Model] = &[\n"));
        assert!(out.contains("    Model { vendor_id: 0x0001, product_ids: &[0x0003] },\n];\n"));

        let single_calls = "pub const MODELS: &[Model] = &[model(&[A], P1), model(&[B], P2)];\n";
        let out = insert_model(single_calls, "    model(&[C], P3),").unwrap();
        assert_eq!(
            out,
            "pub const MODELS: &[Model] = &[\n    model(&[A], P1),\n    model(&[B], P2),\n    model(&[C], P3),\n];\n"
        );

        let with_comment = "pub const MODELS: &[Model] = &[\n    // fake ]\n    a(&[0x01]),\n];\n";
        let out = insert_model(with_comment, "    b(&[0x02]),").unwrap();
        assert!(out.ends_with("    a(&[0x01]),\n    b(&[0x02]),\n];\n"));
    }

    #[test]
    fn updates_changelog_under_unreleased_new_devices() {
        let req =
            parse(&args(&["evision", "320f:5199", "--name", "Test Board", "--issue", "512", "--source", "USB report"]))
                .unwrap();
        let spec = family_spec("evision").unwrap();
        let line = changelog_line(&req, spec);
        assert_eq!(
            line,
            "- **EVision Test Board (`320f:5199`), read only ([#512](https://github.com/hex-dump/perihub/issues/512), source: USB report)**: added to `crates/perihub-core/src/peripheral/evision.rs`."
        );
        let log = "# Changelog\n\n## Unreleased\n\n### Added\n- Something.\n\n## 1.0.0 — 2026-12-01\n";
        let updated = confirm::add_changelog_line(log, &line).unwrap();
        assert!(updated.contains("### New devices\n- **EVision Test Board"), "{updated}");
        assert!(updated.contains("\n\n### Added\n- Something."), "{updated}");
    }

    #[test]
    fn dry_run_does_not_modify_files() {
        let spec = family_spec("evision").unwrap();
        let driver_before = fs::read_to_string(crate::root().join(spec.path)).unwrap();
        let log_before = fs::read_to_string(crate::root().join(CHANGELOG_PATH)).unwrap();
        run(&args(&["evision", "320f:5fff", "--name", "Dry Run Board", "--dry-run"])).unwrap();
        let driver_after = fs::read_to_string(crate::root().join(spec.path)).unwrap();
        let log_after = fs::read_to_string(crate::root().join(CHANGELOG_PATH)).unwrap();
        assert_eq!(driver_before, driver_after);
        assert_eq!(log_before, log_after);
    }
}
