//! Identifying PeriHub device reports (device requests and test reports) so submissions for the
//! same retail device model reuse one issue instead of creating duplicates.
//!
//! Pure parsing and matching only: no network, no state, no secrets.

use std::collections::HashMap;

use serde::Deserialize;

/// What kind of peripheral a report is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReportKind {
    Mouse,
    Keyboard,
    Receiver,
    Other,
}

impl ReportKind {
    fn parse(raw: &str) -> Option<Self> {
        let lower = raw.trim().to_ascii_lowercase();
        let first = lower.split(|c: char| !c.is_ascii_alphabetic()).next().unwrap_or("");
        match first {
            "mouse" | "trackball" => Some(Self::Mouse),
            "keyboard" | "numpad" | "keypad" => Some(Self::Keyboard),
            "receiver" | "dongle" => Some(Self::Receiver),
            "other" | "headset" => Some(Self::Other),
            _ => None,
        }
    }

    fn compatible(a: Option<Self>, b: Option<Self>) -> bool {
        match (a, b) {
            (Some(Self::Other), _) | (_, Some(Self::Other)) => true,
            (Some(x), Some(y)) => x == y,
            _ => true,
        }
    }
}

/// The canonical device identity extracted from a PeriHub report or repository issue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReportIdentity {
    /// Exact normalized lowercase retail model key (e.g. `"logitech g502 hero"`).
    pub model_key: String,
    /// Human-readable model name for error messages.
    pub display_model: String,
    pub kind: Option<ReportKind>,
}

/// Minimal representation of a GitHub repository issue from REST `GET /repos/{owner}/{repo}/issues`.
#[derive(Debug, Clone, Deserialize)]
pub struct RepoIssue {
    pub number: u64,
    pub title: String,
    #[serde(default)]
    pub body: Option<String>,
    pub state: String,
    #[serde(default)]
    pub locked: bool,
    #[serde(default)]
    pub state_reason: Option<String>,
    #[serde(default)]
    pub pull_request: Option<serde_json::Value>,
    #[serde(default)]
    pub labels: Vec<RepoLabel>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RepoLabel {
    pub name: String,
}

impl RepoIssue {
    pub fn is_pull_request(&self) -> bool {
        self.pull_request.is_some()
    }

    pub fn is_duplicate(&self) -> bool {
        if self.state_reason.as_deref().is_some_and(|r| r.eq_ignore_ascii_case("duplicate")) {
            return true;
        }
        self.labels.iter().any(|l| l.name.trim().eq_ignore_ascii_case("duplicate"))
    }

    pub fn is_open(&self) -> bool {
        self.state.eq_ignore_ascii_case("open")
    }
}

/// What matching an outgoing report against the repository's issues decided.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MatchDecision {
    /// No matching issue exists after an exhaustive listing: create a new issue.
    CreateNew,
    /// Reuse this unlocked issue by posting a comment on it.
    CommentOn(u64),
    /// Fail closed with an actionable `rejected` reason.
    Reject(String),
}

/// The JSON payload inside `<!-- perihub:report\n{...}\n-->`.
#[derive(Debug, Deserialize)]
struct MachineReportBlock {
    #[serde(default)]
    form: Option<String>,
    #[serde(default)]
    answers: HashMap<String, String>,
    #[serde(default)]
    usb: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    kind: Option<String>,
    #[serde(default)]
    brand: Option<String>,
}

/// Extracts the `<!-- perihub:report ... -->` JSON block from a report or issue body.
fn parse_machine_block(body: &str) -> Option<MachineReportBlock> {
    let start = body.find("<!-- perihub:report")?;
    let after_marker = &body[start + "<!-- perihub:report".len()..];
    let newline = after_marker.find('\n')?;
    let after_newline = &after_marker[newline + 1..];
    let end = after_newline.find("-->")?;
    let json = after_newline[..end].trim();
    let block: MachineReportBlock = serde_json::from_str(json).ok()?;
    if let Some(form) = block.form.as_deref()
        && !matches!(form, "request" | "test")
    {
        return None;
    }
    Some(block)
}

/// Parses GitHub issue-form `### Heading` sections from a markdown body.
fn parse_sections(body: &str) -> HashMap<String, String> {
    let mut sections = HashMap::new();
    let mut current: Option<String> = None;
    let mut lines: Vec<&str> = Vec::new();
    let mut in_html_block = false;

    let flush = |sections: &mut HashMap<String, String>, current: &mut Option<String>, lines: &mut Vec<&str>| {
        if let Some(heading) = current.take() {
            let value = clean_section(&lines.join("\n"));
            if !value.is_empty() {
                sections.insert(heading, value);
            }
        }
        lines.clear();
    };

    for line in body.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("<!-- perihub:report") {
            in_html_block = true;
            continue;
        }
        if in_html_block {
            if trimmed.contains("-->") {
                in_html_block = false;
            }
            continue;
        }
        if let Some(heading) = trimmed.strip_prefix("### ") {
            flush(&mut sections, &mut current, &mut lines);
            current = Some(heading.trim().to_ascii_lowercase());
        } else if current.is_some() {
            lines.push(line);
        }
    }
    flush(&mut sections, &mut current, &mut lines);
    sections
}

fn clean_section(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.eq_ignore_ascii_case("_no response_")
        || trimmed.eq_ignore_ascii_case("no response")
    {
        return String::new();
    }
    // Unwrap a single outer fenced code block (```text ... ``` or ````text ... ````).
    let mut lines: Vec<&str> = trimmed.lines().collect();
    if lines.len() >= 2 {
        let first = lines[0].trim();
        let last = lines[lines.len() - 1].trim();
        let fence_len = first.bytes().take_while(|&b| b == b'`').count();
        if fence_len >= 3 && last.len() == fence_len && last.bytes().all(|b| b == b'`') {
            lines.remove(lines.len() - 1);
            lines.remove(0);
            return lines.join("\n").trim().to_string();
        }
    }
    trimmed.to_string()
}

/// Extracts a model name from standard PeriHub report titles:
/// - `Device request: <model>`
/// - `<model> test report`
/// - `Test report: <model>`
fn parse_title_model(title: &str) -> Option<String> {
    let t = title.trim();
    let lower = t.to_ascii_lowercase();
    if lower.starts_with("device request:") {
        let rest = t["device request:".len()..].trim();
        return (!rest.is_empty()).then(|| rest.to_string());
    }
    if lower.starts_with("test report:") {
        let rest = t["test report:".len()..].trim();
        return (!rest.is_empty()).then(|| rest.to_string());
    }
    if lower.ends_with(" test report") {
        let head = t[..t.len() - " test report".len()].trim();
        return (!head.is_empty()).then(|| head.to_string());
    }
    None
}

/// Extracts USB ID (`xxxx:yyyy`), model name, and kind from PeriHub report text
/// (`### Test report` or `### What PeriHub saw` from `testReport.ts`).
struct LegacyReportText {
    usb: Option<String>,
    model: Option<String>,
    kind: Option<ReportKind>,
}

fn parse_report_text(text: &str) -> LegacyReportText {
    let mut usb = None;
    let mut model = None;
    let mut receiver_model = None;
    let mut kind = None;

    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if usb.is_none()
            && let Some(id) = extract_usb_id(line)
        {
            usb = Some(id);
        }
        if kind.is_none()
            && let Some(rest) = strip_prefix_ci(line, "kind:")
        {
            kind = ReportKind::parse(rest);
        }
        if model.is_none() {
            if let Some(rest) = strip_prefix_ci(line, "mouse:") {
                if kind.is_none() {
                    kind = Some(ReportKind::Mouse);
                }
                model = clean_report_line_model(rest);
            } else if let Some(rest) = strip_prefix_ci(line, "device:") {
                if !rest.to_ascii_lowercase().starts_with("usb id") {
                    if kind.is_none() {
                        kind = extract_parenthesized_kind(rest);
                    }
                    model = clean_report_line_model(rest);
                }
            } else if let Some(rest) = parse_slot_model(line) {
                model = Some(rest);
            }
        }
        if receiver_model.is_none()
            && let Some(rest) = strip_prefix_ci(line, "receiver:")
        {
            receiver_model = clean_report_line_model(rest);
        }
    }

    if model.is_none() && receiver_model.is_some() {
        model = receiver_model;
        if kind.is_none() {
            kind = Some(ReportKind::Receiver);
        }
    }

    LegacyReportText { usb, model, kind }
}

fn strip_prefix_ci<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    if s.get(..prefix.len())?.eq_ignore_ascii_case(prefix) { Some(s[prefix.len()..].trim()) } else { None }
}

fn parse_slot_model(line: &str) -> Option<String> {
    let lower = line.to_ascii_lowercase();
    if !(lower.starts_with("slot ") || lower.starts_with("device index ")) {
        return None;
    }
    let (_, rest) = line.split_once(':')?;
    let before_hidpp = rest.split(", HID++").next().unwrap_or(rest).trim();
    if before_hidpp.is_empty() || before_hidpp.eq_ignore_ascii_case("name not read") {
        return None;
    }
    Some(before_hidpp.to_string())
}

fn extract_parenthesized_kind(rest: &str) -> Option<ReportKind> {
    let open = rest.find('(')?;
    let close = rest[open + 1..].find(')')?;
    ReportKind::parse(&rest[open + 1..open + 1 + close])
}

fn clean_report_line_model(rest: &str) -> Option<String> {
    let before_usb = rest.split(", USB ID").next().unwrap_or(rest);
    let before_paren = before_usb.split('(').next().unwrap_or(before_usb);
    let trimmed = before_paren.trim().trim_end_matches(',').trim();
    if trimmed.is_empty() { None } else { Some(trimmed.to_string()) }
}

/// Finds a `xxxx:yyyy` hex USB vendor:product ID in a line.
fn extract_usb_id(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    if bytes.len() < 9 {
        return None;
    }
    for i in 0..=bytes.len() - 9 {
        if bytes[i + 4] == b':'
            && bytes[i..i + 4].iter().all(u8::is_ascii_hexdigit)
            && bytes[i + 5..i + 9].iter().all(u8::is_ascii_hexdigit)
        {
            let before_ok = i == 0 || !bytes[i - 1].is_ascii_alphanumeric();
            let after_ok = i + 9 == bytes.len() || !bytes[i + 9].is_ascii_alphanumeric();
            if before_ok && after_ok {
                return Some(text[i..i + 9].to_ascii_lowercase());
            }
        }
    }
    None
}

/// Same vendor-to-brand map as `VENDOR_BRANDS` in `app/src/lib/machineReport.ts`.
fn brand_from_usb(usb: &str) -> Option<&'static str> {
    let vid = usb.trim().split(':').next()?.to_ascii_lowercase();
    match vid.as_str() {
        "046d" => Some("Logitech"),
        "1038" => Some("SteelSeries"),
        "1b1c" => Some("Corsair"),
        "1532" => Some("Razer"),
        "0b05" => Some("ASUS"),
        _ => None,
    }
}

/// Words that by themselves (even with a brand name) describe only a generic USB interface,
/// receiver, or OEM bridge — never a concrete retail device model.
const GENERIC_TOKENS: &[&str] = &[
    "usb",
    "hid",
    "compliant",
    "2",
    "4g",
    "4ghz",
    "24g",
    "wireless",
    "wired",
    "bluetooth",
    "bt",
    "ble",
    "rf",
    "optical",
    "laser",
    "gaming",
    "mechanical",
    "standard",
    "generic",
    "composite",
    "input",
    "peripheral",
    "device",
    "mouse",
    "keyboard",
    "keypad",
    "receiver",
    "dongle",
    "adapter",
    "controller",
    "headset",
    "other",
    "unnamed",
    "unknown",
    "vendor",
    "oem",
    "compx",
    "cx",
    "sinowealth",
    "sino",
    "wealth",
    "system",
    "devices",
    "ite",
    "inc",
    "yjx",
    "rongyuan",
    "artery",
    "evision",
    "instant",
    "mosart",
    "yichip",
    "corp",
    "ltd",
    "electronics",
    "technology",
    "rgb",
    "telink",
    "nordic",
    "semiconductor",
    "holtek",
    "sonix",
    "pixart",
    "emc",
    "realtek",
    "by",
    "tech",
];

const KNOWN_BRANDS: &[&str] = &["logitech", "logi", "corsair", "razer", "steelseries", "asus"];

/// Strips trailing parenthetical metadata like `(USB)`, `(Bluetooth)`, `(not opened)`, `(mouse)`.
fn strip_metadata_parens(raw: &str) -> String {
    let mut s = raw.trim().to_string();
    while let Some(open) = s.rfind('(') {
        if !s.ends_with(')') {
            break;
        }
        let inner = s[open + 1..s.len() - 1].trim().to_ascii_lowercase();
        let is_meta = matches!(
            inner.as_str(),
            "usb"
                | "usb cable"
                | "wired"
                | "bluetooth"
                | "bt"
                | "ble"
                | "receiver"
                | "wireless receiver"
                | "dongle"
                | "mouse"
                | "keyboard"
                | "other"
                | "not opened"
                | "experimental"
                | "read-only"
        ) || inner.starts_with("reports itself as");
        if is_meta {
            s.truncate(open);
            s = s.trim_end().to_string();
        } else {
            break;
        }
    }
    s
}

/// Normalizes a candidate retail model name. Returns `None` if the name is empty or generic.
fn normalize_model(raw: &str, brand: Option<&str>, kind: Option<ReportKind>) -> Option<(String, String)> {
    let cleaned = strip_metadata_parens(raw).replace(['®', '™', '℠'], "");
    let display = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    if display.is_empty() {
        return None;
    }

    let mut tokens: Vec<String> = display
        .split(|c: char| !c.is_alphanumeric() && c != '+')
        .filter(|t| !t.is_empty())
        .map(|t| t.to_ascii_lowercase())
        .collect();
    if tokens.is_empty() {
        return None;
    }

    // Reject obvious placeholder values.
    let joined = tokens.join(" ");
    if matches!(
        joined.as_str(),
        "unnamed device" | "unknown" | "unknown device" | "no response" | "n a" | "none" | "name not read"
    ) {
        return None;
    }

    // For a mouse or keyboard, a receiver/dongle string is not the device's retail model.
    if matches!(kind, Some(ReportKind::Mouse | ReportKind::Keyboard))
        && tokens.last().is_some_and(|t| t == "receiver" || t == "dongle")
    {
        return None;
    }

    // Check whether there is at least one non-generic, non-brand token.
    let brand_lower = brand.filter(|b| !b.eq_ignore_ascii_case("other")).map(|b| b.to_ascii_lowercase());
    let non_brand_tokens: Vec<&str> = tokens
        .iter()
        .skip_while(|t| brand_lower.as_deref().is_some_and(|b| t.as_str() == b) || KNOWN_BRANDS.contains(&t.as_str()))
        .map(String::as_str)
        .collect();

    if non_brand_tokens.is_empty() {
        return None;
    }

    if non_brand_tokens.iter().all(|t| GENERIC_TOKENS.contains(t)) {
        return None;
    }

    // Prepend known brand when omitted (e.g. legacy "G502 HERO test report" with USB ID 046d:c08b
    // matches "Logitech G502 HERO").
    if let Some(b) = brand_lower {
        let already_branded = tokens[0] == b || (b == "logitech" && tokens[0] == "logi");
        if !already_branded {
            tokens.insert(0, b);
        }
    }

    Some((tokens.join(" "), display))
}

/// Parses a PeriHub report identity from an issue or outgoing submission.
///
/// When `require_report_markers` is `true` (used for existing repository issues), unrelated issues
/// such as ordinary bug reports are ignored unless they carry a PeriHub HTML report block,
/// standard PeriHub form headings, or a PeriHub report title.
pub fn parse_report_identity(title: &str, body: &str, require_report_markers: bool) -> Option<ReportIdentity> {
    let block = parse_machine_block(body);
    // A reporter can explicitly disavow the detected name (e.g. #365).
    // Do not use that issue as the destination for someone else's device.
    if require_report_markers && block.as_ref().and_then(|b| b.answers.get("name")).is_some_and(|a| a == "no") {
        return None;
    }
    let sections = parse_sections(body);
    let title_model = parse_title_model(title);

    let has_form_heading = sections.contains_key("device model")
        || sections.contains_key("test report")
        || sections.contains_key("what perihub saw");

    if require_report_markers && block.is_none() && !has_form_heading && title_model.is_none() {
        return None;
    }

    let report_text = sections
        .get("test report")
        .or_else(|| sections.get("what perihub saw"))
        .map(|s| parse_report_text(s))
        .unwrap_or_else(|| parse_report_text(body));

    let kind = sections
        .get("device type")
        .and_then(|s| ReportKind::parse(s))
        .or_else(|| block.as_ref().and_then(|b| b.kind.as_deref()).and_then(ReportKind::parse))
        .or(report_text.kind);

    let usb = block
        .as_ref()
        .and_then(|b| b.usb.as_deref())
        .and_then(extract_usb_id)
        .or_else(|| sections.get("usb id (vendor:product)").and_then(|s| extract_usb_id(s)))
        .or(report_text.usb);

    let brand = block
        .as_ref()
        .and_then(|b| b.brand.as_deref())
        .filter(|b| !b.trim().is_empty() && !b.eq_ignore_ascii_case("other"))
        .or_else(|| usb.as_deref().and_then(brand_from_usb));

    // Priority:
    // 1. Explicit `### Device model` (overrides generic USB names in device requests).
    // 2. PeriHub HTML block `name` (authoritative for test reports and non-generic requests).
    // 3. Report title (`Device request: ...` or `... test report`).
    // 4. Legacy report body lines (`Mouse: ...`, `Device: ...`, `Slot N: ...`).
    let candidates = [
        sections.get("device model").map(String::as_str),
        block.as_ref().and_then(|b| b.name.as_deref()),
        title_model.as_deref(),
        report_text.model.as_deref(),
    ];

    for raw in candidates.into_iter().flatten() {
        if let Some((model_key, display_model)) = normalize_model(raw, brand, kind) {
            return Some(ReportIdentity { model_key, display_model, kind });
        }
    }

    None
}

/// Decides whether to comment on an existing issue, create a new issue, or fail closed.
pub fn match_repository_issues(target: &ReportIdentity, issues: &[RepoIssue]) -> MatchDecision {
    let mut open_matches: Vec<&RepoIssue> = Vec::new();
    let mut closed_matches: Vec<&RepoIssue> = Vec::new();

    for issue in issues {
        if issue.is_pull_request() || issue.is_duplicate() {
            continue;
        }
        let body = issue.body.as_deref().unwrap_or("");
        let Some(candidate) = parse_report_identity(&issue.title, body, true) else {
            continue;
        };
        if candidate.model_key != target.model_key {
            continue;
        }
        if !ReportKind::compatible(target.kind, candidate.kind) {
            continue;
        }
        if issue.is_open() {
            open_matches.push(issue);
        } else {
            closed_matches.push(issue);
        }
    }

    if open_matches.len() == 1 {
        let issue = open_matches[0];
        if issue.locked {
            return MatchDecision::Reject(format!(
                "existing issue #{} for {} is locked and cannot accept new reports",
                issue.number, target.display_model
            ));
        }
        return MatchDecision::CommentOn(issue.number);
    }

    if open_matches.len() > 1 {
        let nums = format_issue_numbers(&open_matches);
        return MatchDecision::Reject(format!(
            "multiple open issues match {} ({nums}); open one of them on GitHub to add your report",
            target.display_model
        ));
    }

    if closed_matches.len() == 1 {
        let issue = closed_matches[0];
        if issue.locked {
            return MatchDecision::Reject(format!(
                "existing closed issue #{} for {} is locked and cannot accept new reports",
                issue.number, target.display_model
            ));
        }
        return MatchDecision::CommentOn(issue.number);
    }

    if closed_matches.len() > 1 {
        let nums = format_issue_numbers(&closed_matches);
        return MatchDecision::Reject(format!(
            "multiple closed issues match {} ({nums}); open one of them on GitHub to add your report",
            target.display_model
        ));
    }

    MatchDecision::CreateNew
}

fn format_issue_numbers(issues: &[&RepoIssue]) -> String {
    let mut nums: Vec<u64> = issues.iter().map(|i| i.number).collect();
    nums.sort_unstable();
    nums.into_iter().map(|n| format!("#{n}")).collect::<Vec<_>>().join(", ")
}

#[test]
fn report_identity_handles_unicode_lines_and_preserves_variant_suffixes() {
    for title in
        ["Device request: Sino Wealth USB Keyboard", "Device request: (Standard system devices) USB OPTICAL MOUSE"]
    {
        assert!(parse_report_identity(title, "", true).is_none());
    }
    assert!(
        parse_report_identity(
            "Logitech PRO K/DA test report",
            "<!-- perihub:report\n{\"answers\":{\"name\":\"no\"}}\n-->",
            true
        )
        .is_none()
    );
    let identity = |title| parse_report_identity(title, "DPI 你好 приёмник", true).unwrap().model_key;
    assert_ne!(identity("Razer Viper V3 test report"), identity("Razer Viper V3+ test report"));
    assert_ne!(identity("键盘 ABC test report"), identity("键盘 XYZ test report"));
}
