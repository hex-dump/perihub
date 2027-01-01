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
            (Some(Self::Receiver), Some(Self::Receiver)) => true,
            (Some(Self::Receiver), _) | (_, Some(Self::Receiver)) => false,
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
    /// Conservative base key with trailing transport/category qualifiers stripped, used only
    /// when both reports share the same non-shared, non-OEM, non-receiver USB VID:PID.
    pub alias_key: Option<String>,
    /// Normalized lowercase USB ID (`"xxxx:yyyy"`), if present.
    pub usb: Option<String>,
    /// Whether the report describes a device behind a multi-slot wireless receiver.
    pub via_receiver: bool,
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
    receiver: Option<String>,
    #[serde(default)]
    slot: Option<u64>,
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
    via_receiver: bool,
}

fn parse_report_text(text: &str) -> LegacyReportText {
    let mut usb = None;
    let mut model = None;
    let mut receiver_model = None;
    let mut kind = None;
    let mut via_receiver = false;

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
                via_receiver = true;
                model = Some(rest);
            }
        }
        if receiver_model.is_none()
            && let Some(rest) = strip_prefix_ci(line, "receiver:")
        {
            via_receiver = true;
            receiver_model = clean_report_line_model(rest);
        }
    }

    if model.is_none() && receiver_model.is_some() {
        model = receiver_model;
        if kind.is_none() {
            kind = Some(ReportKind::Receiver);
        }
    }

    LegacyReportText { usb, model, kind, via_receiver }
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
    "ghz",
    "24g",
    "24ghz",
    "2g4",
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
    "transceiver",
    "adapter",
    "controller",
    "headset",
    "other",
    "unnamed",
    "unknown",
    "vendor",
    "vid",
    "pid",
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

const KNOWN_BRANDS: &[&str] = &["logitech", "logi", "corsair", "razer", "steelseries", "asus", "mchose"];

/// Controller / OEM vendor names that are never retail peripheral brands and must not be
/// prepended to a user-entered retail model name.
const OEM_BRANDS: &[&str] = &[
    "other",
    "unknown",
    "generic",
    "standard",
    "sinowealth",
    "sino wealth",
    "yjx",
    "evision",
    "compx",
    "cx",
    "artery",
    "instant",
    "mosart",
    "yichip",
    "telink",
    "nordic",
    "holtek",
    "sonix",
    "pixart",
    "realtek",
    "rongyuan",
    "ite",
    "emc",
];

/// USB vendor IDs belonging to shared OEM controllers or white-label bridges whose VID:PIDs
/// are reused across many unrelated retail models and brands.
const SHARED_OEM_VIDS: &[&str] = &[
    "258a", // SinoWealth (e.g. #516 keyboard 258a:013b, 258a:010c, receiver 258a:002f)
    "a8a5", // YJX receiver (a8a5:2255)
    "a8a4", // YJX wired (a8a4:2255)
    "320f", // EVision / Sonix
    "0c45", // Microdia / Sonix / EVision
    "1b80", // Compx / Afatech
    "248a", // Maxxter / Telink / Compx 2.4G
    "1ea7", // Generic / Compx 2.4G
    "3554", // Compx 2.4G wireless mice
    "2e3c", // Artery
    "3837", // MCHOSE shared receiver
    "30fa", // Instant Microelectronics
    "1d57", // Xenta / generic 2.4G
    "093a", // PixArt
    "275d", // Generic optical mouse
    "04d9", // Holtek
    "1a2c", // China Resource Semico
    "25a7", // Areson / generic 2.4G
    "2ea8", // Generic OEM
    "048d", // ITE Tech
    "0e8f", // GreenAsia
    "3151", // Yichip
];

/// Specific multi-device wireless receiver VID:PIDs from retail brands that are shared across
/// multiple distinct models and must never be used for transport-alias matching.
const SHARED_RECEIVER_USB_IDS: &[&str] = &[
    "0b05:1ace", // ASUS ROG Omni Receiver
    "1532:00b3", // Razer HyperPolling Wireless Dongle
    "1b1c:1ba6", // Corsair SLIPSTREAM WIRELESS USB Receiver
    "1b1c:1bdc", // Corsair SLIPSTREAM WIRELESS USB Receiver
    "1b1c:2b00", // Corsair SLIPSTREAM WIRELESS USB Receiver
];

fn is_oem_brand(brand: &str) -> bool {
    let lower = brand.trim().to_ascii_lowercase();
    lower.is_empty() || OEM_BRANDS.contains(&lower.as_str())
}

/// Returns `true` when `usb` (`"xxxx:yyyy"`) is a shared OEM controller, multi-device wireless
/// receiver, or placeholder ID rather than a single device's dedicated VID:PID.
fn is_shared_or_oem_usb_id(usb: &str) -> bool {
    let Some((vid, pid)) = usb.split_once(':') else {
        return true;
    };
    if vid == "0000" || pid == "0000" || vid == "ffff" || pid == "ffff" {
        return true;
    }
    if SHARED_OEM_VIDS.contains(&vid) {
        return true;
    }
    // Logitech c5xx PIDs are wireless receivers (Unifying, Bolt, Nano, LIGHTSPEED).
    if vid == "046d" && pid.starts_with("c5") {
        return true;
    }
    SHARED_RECEIVER_USB_IDS.contains(&usb)
}

fn is_hex4(s: &str) -> bool {
    s.len() == 4 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

fn has_hex_letter(s: &str) -> bool {
    s.bytes().any(|b| matches!(b, b'a'..=b'f' | b'A'..=b'F'))
}

fn has_concrete_model_token(non_brand_tokens: &[&str], usb: Option<&str>) -> bool {
    let usb_parts = usb.and_then(|u| u.split_once(':'));
    let mut is_ignored = vec![false; non_brand_tokens.len()];
    for i in 0..non_brand_tokens.len().saturating_sub(1) {
        let a = non_brand_tokens[i];
        let b = non_brand_tokens[i + 1];
        if is_hex4(a) && is_hex4(b) && (has_hex_letter(a) || has_hex_letter(b)) {
            is_ignored[i] = true;
            is_ignored[i + 1] = true;
        }
        if matches!(a, "vid" | "pid") && is_hex4(b.strip_prefix("0x").unwrap_or(b)) {
            is_ignored[i] = true;
            is_ignored[i + 1] = true;
        }
    }
    for i in 0..non_brand_tokens.len().saturating_sub(2) {
        if non_brand_tokens[i] == "2"
            && non_brand_tokens[i + 1] == "4"
            && matches!(non_brand_tokens[i + 2], "ghz" | "g")
        {
            is_ignored[i] = true;
            is_ignored[i + 1] = true;
            is_ignored[i + 2] = true;
        }
    }
    non_brand_tokens.iter().enumerate().any(|(i, &tok)| {
        if GENERIC_TOKENS.contains(&tok) || is_ignored[i] {
            return false;
        }
        if let Some((vid, pid)) = usb_parts
            && (tok == vid || tok == pid)
        {
            return false;
        }
        true
    })
}

fn is_receiver_name(raw: &str) -> bool {
    let cleaned = strip_metadata_parens(raw).replace(['®', '™', '℠'], "");
    let tokens: Vec<String> = cleaned
        .split(|c: char| !c.is_alphanumeric() && c != '+')
        .filter(|t| !t.is_empty())
        .map(|t| t.to_ascii_lowercase())
        .collect();
    if tokens.iter().any(|t| matches!(t.as_str(), "receiver" | "dongle" | "transceiver")) {
        return true;
    }
    let joined = tokens.join(" ");
    matches!(joined.as_str(), "logi bolt" | "logitech bolt" | "unifying" | "logitech unifying" | "logi unifying")
}

/// Strips trailing parenthetical metadata like `(USB)`, `(Bluetooth)`, `(not opened)`, `(mouse)`.
/// Intentionally preserves `(Wireless)` so distinct wireless retail models are not conflated
/// without a matching non-shared VID:PID.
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
                | "on its cable"
        ) || inner.starts_with("reports itself as")
            || inner.starts_with("receiver ")
            || inner.ends_with(" receiver")
            || inner.ends_with(" dongle")
            || inner.ends_with(", on its cable");
        if is_meta {
            s.truncate(open);
            s = s.trim_end().to_string();
        } else {
            break;
        }
    }
    s
}

/// Computes a conservative base key by stripping trailing transport and generic device-category
/// qualifiers (e.g. `"wireless"`, `"2.4ghz"`, `"gaming mouse"`). Real model variants (`pro`,
/// `se`, `mini`, `v2`, `v3`, `+`, `hyperspeed`, `lightspeed`, etc.) and brands are preserved.
fn compute_alias_key(tokens: &[String], brand_lower: Option<&str>, usb: Option<&str>) -> Option<String> {
    let mut trimmed = tokens.to_vec();
    loop {
        let len = trimmed.len();
        if len >= 3
            && trimmed[len - 3] == "2"
            && trimmed[len - 2] == "4"
            && matches!(trimmed[len - 1].as_str(), "ghz" | "g")
        {
            trimmed.truncate(len - 3);
            continue;
        }
        if len >= 2 && trimmed[len - 2] == "2" && matches!(trimmed[len - 1].as_str(), "4g" | "4ghz") {
            trimmed.truncate(len - 2);
            continue;
        }
        if len >= 2 && trimmed[len - 2] == "usb" && trimmed[len - 1] == "cable" {
            trimmed.truncate(len - 2);
            continue;
        }
        if let Some(last) = trimmed.last().map(String::as_str)
            && matches!(
                last,
                "wireless"
                    | "wired"
                    | "usb"
                    | "bluetooth"
                    | "bt"
                    | "ble"
                    | "rf"
                    | "24g"
                    | "24ghz"
                    | "2g4"
                    | "mouse"
                    | "keyboard"
                    | "keypad"
                    | "numpad"
                    | "gaming"
                    | "optical"
                    | "laser"
                    | "mechanical"
            )
        {
            trimmed.pop();
            continue;
        }
        break;
    }

    let non_brand: Vec<&str> = trimmed
        .iter()
        .skip_while(|t| brand_lower.is_some_and(|b| t.as_str() == b) || KNOWN_BRANDS.contains(&t.as_str()))
        .map(String::as_str)
        .collect();
    if non_brand.is_empty() || !has_concrete_model_token(&non_brand, usb) {
        return None;
    }
    Some(trimmed.join(" "))
}

/// Normalizes a candidate retail model name. Returns `None` if the name is empty, receiver-only,
/// or generic/OEM.
fn normalize_model(
    raw: &str,
    brand: Option<&str>,
    kind: Option<ReportKind>,
    usb: Option<&str>,
) -> Option<(String, Option<String>, String)> {
    if kind == Some(ReportKind::Receiver) {
        return None;
    }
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
    if (tokens.len() == 2 && tokens[0] == "slot" && tokens[1].bytes().all(|b| b.is_ascii_digit()))
        || (tokens.len() == 3
            && tokens[0] == "device"
            && tokens[1] == "index"
            && tokens[2].bytes().all(|b| b.is_ascii_digit()))
    {
        return None;
    }

    // A receiver/dongle string is never a concrete retail peripheral model.
    if is_receiver_name(&display) {
        return None;
    }

    // Check whether there is at least one non-generic, non-brand, non-USB-ID token.
    let brand_lower = brand.filter(|b| !is_oem_brand(b)).map(|b| b.to_ascii_lowercase());
    let non_brand_tokens: Vec<&str> = tokens
        .iter()
        .skip_while(|t| brand_lower.as_deref().is_some_and(|b| t.as_str() == b) || KNOWN_BRANDS.contains(&t.as_str()))
        .map(String::as_str)
        .collect();

    let extracted_usb = extract_usb_id(&display);
    if non_brand_tokens.is_empty()
        || !has_concrete_model_token(&non_brand_tokens, usb)
        || extracted_usb.as_deref().is_some_and(|u| !has_concrete_model_token(&non_brand_tokens, Some(u)))
    {
        return None;
    }

    // Prepend known brand when omitted (e.g. legacy "G502 HERO test report" with USB ID 046d:c08b
    // matches "Logitech G502 HERO"), and canonicalize leading "logi" -> "logitech".
    if let Some(b) = brand_lower.as_deref() {
        if b == "logitech" && tokens[0] == "logi" {
            tokens[0] = "logitech".to_string();
        } else if tokens[0] != b && !KNOWN_BRANDS.contains(&tokens[0].as_str()) {
            tokens.insert(0, b.to_string());
        }
    }

    let alias_key = compute_alias_key(&tokens, brand_lower.as_deref(), usb);
    Some((tokens.join(" "), alias_key, display))
}

/// Parses a PeriHub report identity from an issue or outgoing submission.
///
/// When `require_report_markers` is `true` (used for existing repository issues), unrelated issues
/// such as ordinary bug reports are ignored unless they carry a PeriHub HTML report block,
/// standard PeriHub form headings, or a PeriHub report title.
pub fn parse_report_identity(title: &str, body: &str, require_report_markers: bool) -> Option<ReportIdentity> {
    let block = parse_machine_block(body);
    let sections = parse_sections(body);
    let explicit_model = sections.get("device model").map(String::as_str);
    let disavowed_name = block.as_ref().and_then(|b| b.answers.get("name")).is_some_and(|a| a == "no");
    // A reporter can explicitly disavow the detected name (e.g. #365).
    // Never trust a disavowed detected name on either existing issues or outgoing reports;
    // only an explicit `### Device model` that differs from the disavowed `block.name` is valid.
    if disavowed_name && explicit_model.is_none() {
        return None;
    }
    let title_model = parse_title_model(title);

    let has_form_heading =
        explicit_model.is_some() || sections.contains_key("test report") || sections.contains_key("what perihub saw");

    if require_report_markers && block.is_none() && !has_form_heading && title_model.is_none() {
        return None;
    }

    let report_text = sections
        .get("test report")
        .or_else(|| sections.get("what perihub saw"))
        .map(|s| parse_report_text(s))
        .unwrap_or_else(|| parse_report_text(body));

    let section_kind = sections.get("device type").and_then(|s| ReportKind::parse(s));
    let block_kind = block.as_ref().and_then(|b| b.kind.as_deref()).and_then(ReportKind::parse);
    let receiver_only = block_kind == Some(ReportKind::Receiver)
        || section_kind == Some(ReportKind::Receiver)
        || (block.is_none() && report_text.kind == Some(ReportKind::Receiver))
        || block.as_ref().is_some_and(|b| b.slot.is_none() && b.name.as_deref().is_some_and(is_receiver_name));

    let kind = if receiver_only {
        section_kind.filter(|&k| k != ReportKind::Receiver)
    } else {
        section_kind.or(block_kind).or(report_text.kind)
    };

    if receiver_only && explicit_model.is_none() {
        return None;
    }

    let usb = block
        .as_ref()
        .and_then(|b| b.usb.as_deref())
        .and_then(extract_usb_id)
        .or_else(|| sections.get("usb id (vendor:product)").and_then(|s| extract_usb_id(s)))
        .or(report_text.usb);

    let via_receiver = receiver_only
        || block
            .as_ref()
            .is_some_and(|b| b.receiver.as_deref().is_some_and(|r| !r.trim().is_empty()) || b.slot.is_some())
        || report_text.via_receiver;

    let brand = block
        .as_ref()
        .and_then(|b| b.brand.as_deref())
        .filter(|b| !is_oem_brand(b))
        .or_else(|| usb.as_deref().and_then(brand_from_usb));

    // When `### Device model` is explicitly provided, never fall back to detected/title/report text
    // if the explicit value is invalid, receiver-only, generic, or repeats a disavowed `block.name`.
    if let Some(raw) = explicit_model {
        let (model_key, alias_key, display_model) = normalize_model(raw, brand, kind, usb.as_deref())?;
        if disavowed_name && let Some(disavowed_raw) = block.as_ref().and_then(|b| b.name.as_deref()) {
            if raw.trim().eq_ignore_ascii_case(disavowed_raw.trim()) {
                return None;
            }
            if let Some((disavowed_key, _, _)) = normalize_model(disavowed_raw, brand, kind, usb.as_deref())
                && disavowed_key == model_key
            {
                return None;
            }
        }
        if receiver_only {
            return Some(ReportIdentity {
                model_key,
                alias_key: None,
                usb: None,
                via_receiver: true,
                display_model,
                kind,
            });
        }
        return Some(ReportIdentity { model_key, alias_key, usb, via_receiver, display_model, kind });
    }

    // Priority (when no explicit `### Device model` was provided):
    // 1. PeriHub HTML block `name` (authoritative for test reports and non-generic requests).
    // 2. Report title (`Device request: ...` or `... test report`).
    // 3. Legacy report body lines (`Mouse: ...`, `Device: ...`, `Slot N: ...`).
    let candidates =
        [block.as_ref().and_then(|b| b.name.as_deref()), title_model.as_deref(), report_text.model.as_deref()];

    for raw in candidates.into_iter().flatten() {
        if let Some((model_key, alias_key, display_model)) = normalize_model(raw, brand, kind, usb.as_deref()) {
            return Some(ReportIdentity { model_key, alias_key, usb, via_receiver, display_model, kind });
        }
    }

    None
}

impl ReportIdentity {
    /// Whether this identity is eligible for conservative transport-alias matching
    /// (non-receiver, non-shared/non-OEM dedicated USB VID:PID, and an `alias_key`).
    pub fn can_alias_match(&self) -> bool {
        !self.via_receiver
            && !matches!(self.kind, Some(ReportKind::Receiver))
            && self.usb.as_deref().is_some_and(|u| !is_shared_or_oem_usb_id(u))
            && self.alias_key.is_some()
    }
}

/// Returns `true` if `candidate` represents the same retail device as `target`.
///
/// Exact normalized retail model keys match across connections (e.g. USB vs Bluetooth vs receiver).
/// Conservative transport-alias matching (e.g. `Razer Viper V3 Pro` vs `Razer Viper V3 Pro (Wireless)`)
/// is only allowed when both reports carry the exact same non-shared, non-OEM, non-receiver VID:PID.
pub(crate) fn identities_match(target: &ReportIdentity, candidate: &ReportIdentity) -> bool {
    if !ReportKind::compatible(target.kind, candidate.kind) {
        return false;
    }
    if candidate.model_key == target.model_key {
        return true;
    }
    if target.via_receiver || candidate.via_receiver {
        return false;
    }
    if matches!(target.kind, Some(ReportKind::Receiver)) || matches!(candidate.kind, Some(ReportKind::Receiver)) {
        return false;
    }
    let (Some(target_usb), Some(candidate_usb)) = (target.usb.as_deref(), candidate.usb.as_deref()) else {
        return false;
    };
    if target_usb != candidate_usb || is_shared_or_oem_usb_id(target_usb) {
        return false;
    }
    match (target.alias_key.as_deref(), candidate.alias_key.as_deref()) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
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
        if !identities_match(target, &candidate) {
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
    for title in [
        "Device request: Sino Wealth USB Keyboard",
        "Device request: (Standard system devices) USB OPTICAL MOUSE",
        "SinoWealth keyboard 258a 013b test report",
        "SinoWealth keyboard 258a 010c test report",
        "SinoWealth wireless mouse 258a 002f test report",
        "YJX mouse (YJX receiver) test report",
        "YJX mouse (YJX, on its cable) test report",
        "EVision RGB keyboard 320f 505b test report",
        "MCHOSE mouse (receiver 100b) test report",
        "Logi Bolt receiver test report",
        "Razer HyperPolling Wireless Dongle test report",
    ] {
        assert!(parse_report_identity(title, "", true).is_none(), "should reject generic/receiver title: {title}");
    }
    assert!(
        parse_report_identity(
            "Logitech PRO K/DA test report",
            "<!-- perihub:report\n{\"answers\":{\"name\":\"no\"}}\n-->",
            true
        )
        .is_none()
    );
    assert!(
        parse_report_identity(
            "Logitech PRO K/DA test report",
            "<!-- perihub:report\n{\"name\":\"Logitech PRO K/DA\",\"answers\":{\"name\":\"no\"}}\n-->",
            false
        )
        .is_none()
    );
    let identity = |title| parse_report_identity(title, "DPI 你好 приёмник", true).unwrap().model_key;
    assert_ne!(identity("Razer Viper V3 test report"), identity("Razer Viper V3+ test report"));
    assert_ne!(identity("键盘 ABC test report"), identity("键盘 XYZ test report"));
}

#[test]
fn conservative_transport_alias_matching_rules() {
    let issue = |number: u64, title: &str, body: &str, state: &str, duplicate: bool| RepoIssue {
        number,
        title: title.to_string(),
        body: Some(body.to_string()),
        state: state.to_string(),
        locked: false,
        state_reason: duplicate.then(|| "duplicate".to_string()),
        pull_request: None,
        labels: Vec::new(),
    };
    let req = |model: &str, kind: &str, usb: &str, brand: &str| {
        format!(
            "### Device model\n\n{model}\n\n### Device type\n\n{kind}\n\n### USB ID (vendor:product)\n\n{usb}\n\n<!-- perihub:report\n{{\"v\":1,\"form\":\"request\",\"usb\":\"{usb}\",\"receiver\":null,\"slot\":null,\"kind\":\"{}\",\"brand\":\"{brand}\",\"name\":\"{model}\"}}\n-->",
            kind.to_ascii_lowercase()
        )
    };
    let test_rep = |name: &str, kind: &str, usb: &str, brand: &str, receiver: Option<&str>, slot: Option<u64>| {
        let rec_json = receiver.map_or("null".to_string(), |r| format!("\"{r}\""));
        let slot_json = slot.map_or("null".to_string(), |s| s.to_string());
        format!(
            "### Device type\n\n{kind}\n\n### Test report\n\n```text\nPeriHub 0.14.0 on linux x86_64\nUSB ID: {usb}\n```\n\n<!-- perihub:report\n{{\"v\":1,\"form\":\"test\",\"usb\":\"{usb}\",\"receiver\":{rec_json},\"slot\":{slot_json},\"kind\":\"{}\",\"brand\":\"{brand}\",\"name\":\"{name}\"}}\n-->",
            kind.to_ascii_lowercase()
        )
    };

    // #85 vs #538: Razer Viper V3 Pro vs Razer Viper V3 Pro (Wireless) on same non-shared USB 1532:00c1.
    let issue_85 = issue(
        85,
        "Device request: Razer Viper V3 Pro",
        &req("Razer Viper V3 Pro", "Mouse", "1532:00c1", "Razer"),
        "open",
        false,
    );
    let target_538 = parse_report_identity(
        "Razer Viper V3 Pro (Wireless) test report",
        &test_rep("Viper V3 Pro (Wireless)", "Mouse", "1532:00c1", "Razer", None, None),
        false,
    )
    .unwrap();
    assert_eq!(match_repository_issues(&target_538, std::slice::from_ref(&issue_85)), MatchDecision::CommentOn(85));

    // Symmetric direction: outgoing Razer Viper V3 Pro matches open #538 Razer Viper V3 Pro (Wireless).
    let issue_538 = issue(
        538,
        "Razer Viper V3 Pro (Wireless) test report",
        &test_rep("Razer Viper V3 Pro (Wireless)", "Mouse", "1532:00c1", "Razer", None, None),
        "open",
        false,
    );
    let target_85 = parse_report_identity(
        "Device request: Razer Viper V3 Pro",
        &req("Razer Viper V3 Pro", "Mouse", "1532:00c1", "Razer"),
        false,
    )
    .unwrap();
    assert_eq!(match_repository_issues(&target_85, std::slice::from_ref(&issue_538)), MatchDecision::CommentOn(538));

    // Ambiguity: both #85 and #538 open (neither duplicate) must reject with both numbers.
    match match_repository_issues(&target_538, &[issue_85.clone(), issue_538.clone()]) {
        MatchDecision::Reject(msg) => assert!(msg.contains("#85") && msg.contains("#538"), "{msg}"),
        other => panic!("expected Reject on ambiguous alias match, got {other:?}"),
    }

    // Once #538 is marked duplicate, matching resolves cleanly to #85.
    let dup_538 = issue(
        538,
        "Razer Viper V3 Pro (Wireless) test report",
        &test_rep("Razer Viper V3 Pro (Wireless)", "Mouse", "1532:00c1", "Razer", None, None),
        "closed",
        true,
    );
    assert_eq!(match_repository_issues(&target_538, &[issue_85.clone(), dup_538]), MatchDecision::CommentOn(85));

    // Different VID:PID must NOT transport-alias match (1532:00c0 vs 1532:00c1; Keris vs Keris Wireless).
    let target_538_diff_pid = parse_report_identity(
        "Razer Viper V3 Pro (Wireless) test report",
        &test_rep("Razer Viper V3 Pro (Wireless)", "Mouse", "1532:00c0", "Razer", None, None),
        false,
    )
    .unwrap();
    assert_eq!(
        match_repository_issues(&target_538_diff_pid, std::slice::from_ref(&issue_85)),
        MatchDecision::CreateNew
    );

    let keris_wired = issue(
        10,
        "Device request: ASUS ROG Keris",
        &req("ASUS ROG Keris", "Mouse", "0b05:195e", "ASUS"),
        "open",
        false,
    );
    let keris_wireless = parse_report_identity(
        "Device request: ASUS ROG Keris Wireless",
        &req("ASUS ROG Keris Wireless", "Mouse", "0b05:1960", "ASUS"),
        false,
    )
    .unwrap();
    assert_eq!(match_repository_issues(&keris_wireless, &[keris_wired]), MatchDecision::CreateNew);

    // Real variants (SE, HyperSpeed, LIGHTSPEED) and different brands must NEVER alias-match even on same VID:PID.
    let viper_se = parse_report_identity(
        "Razer Viper V3 Pro SE (Wireless) test report",
        &test_rep("Razer Viper V3 Pro SE (Wireless)", "Mouse", "1532:00c1", "Razer", None, None),
        false,
    )
    .unwrap();
    assert_eq!(match_repository_issues(&viper_se, std::slice::from_ref(&issue_85)), MatchDecision::CreateNew);

    let viper_hs = parse_report_identity(
        "Razer Viper V3 HyperSpeed test report",
        &test_rep("Razer Viper V3 HyperSpeed", "Mouse", "1532:00c1", "Razer", None, None),
        false,
    )
    .unwrap();
    assert_eq!(match_repository_issues(&viper_hs, std::slice::from_ref(&issue_85)), MatchDecision::CreateNew);

    let other_brand = parse_report_identity(
        "Device request: Corsair Viper V3 Pro (Wireless)",
        &req("Corsair Viper V3 Pro (Wireless)", "Mouse", "1532:00c1", "Corsair"),
        false,
    )
    .unwrap();
    assert_eq!(match_repository_issues(&other_brand, &[issue_85]), MatchDecision::CreateNew);

    // Shared receiver and shared OEM VID:PIDs must NEVER transport-alias match.
    for (model_a, model_b, kind, usb, brand, receiver, slot) in [
        (
            "Logitech MX Master 3S",
            "Logitech MX Master 3S (Wireless)",
            "Mouse",
            "046d:c548",
            "Logitech",
            Some("046d:c548"),
            Some(1),
        ),
        ("ASUS ROG Gladius III", "ASUS ROG Gladius III (Wireless)", "Mouse", "0b05:1ace", "ASUS", None, None),
        ("Razer Viper V3 Pro", "Razer Viper V3 Pro (Wireless)", "Mouse", "1532:00b3", "Razer", None, None),
        ("Corsair Dark Core", "Corsair Dark Core (Wireless)", "Mouse", "1b1c:1ba6", "Corsair", None, None),
        ("T-Dagger Bora", "T-Dagger Bora (Wireless)", "Keyboard", "258a:013b", "SinoWealth", None, None),
        ("MAMBASNAKE M3", "MAMBASNAKE M3 (Wireless)", "Mouse", "a8a5:2255", "YJX", None, None),
        ("Attack Shark X3", "Attack Shark X3 (Wireless)", "Mouse", "1b80:b50c", "Other", None, None),
    ] {
        let existing = issue(90, &format!("Device request: {model_a}"), &req(model_a, kind, usb, brand), "open", false);
        let target = parse_report_identity(
            &format!("{model_b} test report"),
            &test_rep(model_b, kind, usb, brand, receiver, slot),
            false,
        )
        .unwrap();
        assert_eq!(
            match_repository_issues(&target, &[existing]),
            MatchDecision::CreateNew,
            "shared/OEM USB {usb} must not alias-match {model_a} vs {model_b}"
        );
    }

    // Exact retail model still matches across connections (e.g. wired vs wireless PIDs) and without OEM prefix.
    let wired_viper = issue(
        86,
        "Device request: Razer Viper V3 Pro",
        &req("Razer Viper V3 Pro", "Mouse", "1532:00c0", "Razer"),
        "open",
        false,
    );
    assert_eq!(match_repository_issues(&target_85, &[wired_viper]), MatchDecision::CommentOn(86));

    let tdagger_oem_brand = issue(
        516,
        "Device request: T-Dagger Bora",
        &req("T-Dagger Bora", "Keyboard", "258a:013b", "SinoWealth"),
        "open",
        false,
    );
    let tdagger_other_brand = parse_report_identity(
        "Device request: T-Dagger Bora",
        &req("T-Dagger Bora", "Keyboard", "258a:013b", "Other"),
        false,
    )
    .unwrap();
    assert_eq!(match_repository_issues(&tdagger_other_brand, &[tdagger_oem_brand]), MatchDecision::CommentOn(516));
}

#[test]
fn retry_explicit_model_disavowed_and_receiver_only_rules() {
    let issue = |number: u64, title: &str, body: &str| RepoIssue {
        number,
        title: title.to_string(),
        body: Some(body.to_string()),
        state: "open".to_string(),
        locked: false,
        state_reason: None,
        pull_request: None,
        labels: Vec::new(),
    };

    // #40 (Logitech PRO K/DA) vs #365 (disavowed detected name without explicit model).
    let issue_40 = issue(
        40,
        "Logitech PRO K/DA test report",
        "<!-- perihub:report\n{\"v\":1,\"form\":\"test\",\"usb\":\"046d:c088\",\"kind\":\"mouse\",\"brand\":\"Logitech\",\"name\":\"Logitech PRO K/DA\"}\n-->",
    );
    let body_365 = "<!-- perihub:report\n{\"v\":1,\"form\":\"test\",\"usb\":\"046d:c088\",\"kind\":\"mouse\",\"brand\":\"Logitech\",\"name\":\"Logitech PRO K/DA\",\"answers\":{\"name\":\"no\"}}\n-->";
    assert!(parse_report_identity("Logitech PRO K/DA test report", body_365, true).is_none());
    assert!(parse_report_identity("Logitech PRO K/DA test report", body_365, false).is_none());

    // Disavowed name with explicit `### Device model` repeating the disavowed `block.name` is still rejected.
    let same_as_disavowed = format!("### Device model\n\nPRO K/DA\n\n{body_365}");
    assert!(parse_report_identity("Logitech PRO K/DA test report", &same_as_disavowed, true).is_none());
    assert!(parse_report_identity("Logitech PRO K/DA test report", &same_as_disavowed, false).is_none());

    // Disavowed name on an EXISTING issue with a different explicit retail model takes precedence and does not match #40.
    let corrected_existing = issue(
        366,
        "Logitech PRO K/DA test report",
        &format!("### Device model\n\nLogitech G Pro Wireless\n\n{body_365}"),
    );
    let target_pro_kda =
        parse_report_identity("Logitech PRO K/DA test report", issue_40.body.as_deref().unwrap(), false).unwrap();
    assert_eq!(
        match_repository_issues(&target_pro_kda, std::slice::from_ref(&corrected_existing)),
        MatchDecision::CreateNew
    );
    let target_g_pro = parse_report_identity(
        "Device request: Logitech G Pro Wireless",
        "### Device model\n\nLogitech G Pro Wireless\n\n### Device type\n\nMouse",
        false,
    )
    .unwrap();
    assert_eq!(match_repository_issues(&target_g_pro, &[issue_40, corrected_existing]), MatchDecision::CommentOn(366));

    // Receiver-only block + explicit concrete retail peripheral model matches only via exact retail name,
    // across connections, with no aliases and no receiver identity.
    let receiver_block = "<!-- perihub:report\n{\"v\":1,\"form\":\"test\",\"usb\":\"046d:c548\",\"receiver\":null,\"slot\":null,\"kind\":\"receiver\",\"brand\":\"Logitech\",\"name\":\"Logi Bolt receiver\"}\n-->";
    assert!(parse_report_identity("Logi Bolt receiver test report", receiver_block, false).is_none());

    let receiver_with_model_body = format!("### Device model\n\nLogitech MX Master 3S\n\n{receiver_block}");
    let receiver_target =
        parse_report_identity("Logi Bolt receiver test report", &receiver_with_model_body, false).unwrap();
    assert_eq!(receiver_target.model_key, "logitech mx master 3s");
    assert_eq!(receiver_target.alias_key, None);
    assert_eq!(receiver_target.usb, None);
    assert!(receiver_target.via_receiver);
    assert_eq!(receiver_target.kind, None);

    let mx_bt_issue = issue(
        201,
        "Device request: Logitech MX Master 3S",
        "### Device model\n\nLogitech MX Master 3S\n\n### Device type\n\nMouse\n\n### USB ID (vendor:product)\n\n046d:b034",
    );
    assert_eq!(match_repository_issues(&receiver_target, &[mx_bt_issue]), MatchDecision::CommentOn(201));

    let mx_wireless_alias_issue = issue(
        202,
        "Device request: Logitech MX Master 3S (Wireless)",
        "### Device model\n\nLogitech MX Master 3S (Wireless)\n\n### Device type\n\nMouse\n\n### USB ID (vendor:product)\n\n046d:c548",
    );
    assert_eq!(match_repository_issues(&receiver_target, &[mx_wireless_alias_issue]), MatchDecision::CreateNew);

    // Invalid explicit `### Device model` must fail closed and never fall back to block/title/report text.
    for invalid_model in [
        "USB Optical Mouse",
        "Logi Bolt receiver",
        "Logi Bolt",
        "Razer HyperPolling Wireless Dongle (2.4G)",
        "1234:5678",
        "VID_046D&PID_C548",
        "2.4 GHz Wireless Mouse",
        "Slot 1",
    ] {
        let body = format!(
            "### Device model\n\n{invalid_model}\n\n### Test report\n\n```text\nMouse: Logitech G502 HERO, USB ID 046d:c08b\n```\n\n<!-- perihub:report\n{{\"v\":1,\"form\":\"test\",\"usb\":\"046d:c08b\",\"kind\":\"mouse\",\"brand\":\"Logitech\",\"name\":\"Logitech G502 HERO\"}}\n-->"
        );
        assert!(
            parse_report_identity("Logitech G502 HERO test report", &body, false).is_none(),
            "invalid explicit model `{invalid_model}` must not fall back to report text"
        );
    }
}
