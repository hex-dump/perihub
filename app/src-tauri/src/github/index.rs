//! Deterministic candidate lookup index for optimized GitHub report routing.
//!
//! Maps SHA-256 hashes of normalized `model_key` and `alias_key` values to sorted candidate issue
//! numbers, with a snapshot `since` timestamp so production only fetches changes since the snapshot
//! plus live individual issue lookups for candidates not present in the delta.
//!
//! Privacy: the index stores only SHA-256 digests, issue numbers, a version, and a UTC timestamp —
//! never titles, bodies, usernames, USB IDs, device names, or tokens.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde::{Deserialize, Serialize};
use sha2::Digest as _;

use super::matching;

pub const INDEX_VERSION: u32 = 1;

/// Bundled deterministic candidate lookup index (`github/index.json`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CandidateIndex {
    pub v: u32,
    pub since: String,
    pub models: BTreeMap<String, Vec<u64>>,
    pub aliases: BTreeMap<String, Vec<u64>>,
}

/// SHA-256 digest of a normalized key string.
pub fn key_hash(key: &str) -> [u8; 32] {
    let mut hasher = sha2::Sha256::new();
    hasher.update(key.as_bytes());
    hasher.finalize().into()
}

/// Lowercase 64-character hex SHA-256 digest of a normalized key string.
pub fn key_hash_hex(key: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let digest = key_hash(key);
    let mut out = String::with_capacity(64);
    for b in digest {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

/// Validates an exact ISO 8601 UTC timestamp (`YYYY-MM-DDTHH:MM:SSZ`).
pub fn is_valid_iso_utc(ts: &str) -> bool {
    let b = ts.as_bytes();
    if b.len() != 20 {
        return false;
    }
    if b[4] != b'-' || b[7] != b'-' || b[10] != b'T' || b[13] != b':' || b[16] != b':' || b[19] != b'Z' {
        return false;
    }
    let parse = |range: std::ops::Range<usize>| -> Option<u32> {
        let slice = &b[range];
        if !slice.iter().all(u8::is_ascii_digit) {
            return None;
        }
        std::str::from_utf8(slice).ok()?.parse().ok()
    };
    let (Some(year), Some(month), Some(day), Some(hour), Some(minute), Some(second)) =
        (parse(0..4), parse(5..7), parse(8..10), parse(11..13), parse(14..16), parse(17..19))
    else {
        return false;
    };
    if year < 1970 || !(1..=12).contains(&month) || hour > 23 || minute > 59 || second > 59 {
        return false;
    }
    let is_leap = (year.is_multiple_of(4) && !year.is_multiple_of(100)) || year.is_multiple_of(400);
    let max_day = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap => 29,
        2 => 28,
        _ => return false,
    };
    (1..=max_day).contains(&day)
}

fn is_valid_hex_sha256(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn valid_bucket_map(map: &BTreeMap<String, Vec<u64>>) -> bool {
    map.iter().all(|(k, nums)| is_valid_hex_sha256(k) && nums.iter().all(|&n| n > 0))
}

impl CandidateIndex {
    /// Parses and strictly validates a bundled JSON snapshot. Returns `None` on any invalid data
    /// so callers can safely fall back to exhaustive listing.
    pub fn parse(json: &str) -> Option<Self> {
        let index: Self = serde_json::from_str(json).ok()?;
        if index.v != INDEX_VERSION || !is_valid_iso_utc(&index.since) {
            return None;
        }
        if !valid_bucket_map(&index.models) || !valid_bucket_map(&index.aliases) {
            return None;
        }
        Some(index)
    }

    /// Returns all candidate issue numbers that could match `identity` under the authoritative matcher.
    pub fn candidates(&self, identity: &matching::ReportIdentity) -> BTreeSet<u64> {
        let mut out = BTreeSet::new();
        let model_digest = key_hash_hex(&identity.model_key);
        if let Some(nums) = self.models.get(&model_digest) {
            out.extend(nums.iter().copied());
        }
        if identity.can_alias_match()
            && let Some(alias) = identity.alias_key.as_deref()
        {
            let alias_digest = key_hash_hex(alias);
            if let Some(nums) = self.aliases.get(&alias_digest) {
                out.extend(nums.iter().copied());
            }
        }
        out
    }

    /// Builds a deterministic candidate index from repository issues using the authoritative parser.
    /// Includes ALL parseable non-PR issues (open, closed, locked, duplicate) to prevent false negatives.
    #[cfg(test)]
    pub fn build(issues: &[matching::RepoIssue], since: &str) -> Result<Self, String> {
        if !is_valid_iso_utc(since) {
            return Err(format!("invalid ISO UTC timestamp for since: `{since}`"));
        }
        let mut models: BTreeMap<String, BTreeSet<u64>> = BTreeMap::new();
        let mut aliases: BTreeMap<String, BTreeSet<u64>> = BTreeMap::new();

        for issue in issues {
            if issue.number == 0 || issue.is_pull_request() {
                continue;
            }
            let body = issue.body.as_deref().unwrap_or("");
            let Some(identity) = matching::parse_report_identity(&issue.title, body, true) else {
                continue;
            };
            models.entry(key_hash_hex(&identity.model_key)).or_default().insert(issue.number);
            if identity.can_alias_match()
                && let Some(alias) = identity.alias_key.as_deref()
            {
                aliases.entry(key_hash_hex(alias)).or_default().insert(issue.number);
            }
        }

        Ok(Self {
            v: INDEX_VERSION,
            since: since.to_string(),
            models: models.into_iter().map(|(k, v)| (k, v.into_iter().collect())).collect(),
            aliases: aliases.into_iter().map(|(k, v)| (k, v.into_iter().collect())).collect(),
        })
    }
}

/// Minimal in-memory session cache of recently created/reused issue numbers keyed only by SHA-256
/// digests of normalized model/alias keys. Guards against GitHub list eventual consistency when two
/// distinct reports for the same device are submitted in the same session; every cached number is
/// verified live before routing.
#[derive(Default)]
pub struct SessionCandidates {
    models: HashMap<[u8; 32], Vec<u64>>,
    aliases: HashMap<[u8; 32], Vec<u64>>,
}

impl SessionCandidates {
    pub fn record(&mut self, identity: &matching::ReportIdentity, issue_number: u64) {
        if issue_number == 0 {
            return;
        }
        let entry = self.models.entry(key_hash(&identity.model_key)).or_default();
        if !entry.contains(&issue_number) {
            entry.push(issue_number);
        }
        if identity.can_alias_match()
            && let Some(alias) = identity.alias_key.as_deref()
        {
            let alias_entry = self.aliases.entry(key_hash(alias)).or_default();
            if !alias_entry.contains(&issue_number) {
                alias_entry.push(issue_number);
            }
        }
    }

    pub fn candidates(&self, identity: &matching::ReportIdentity) -> BTreeSet<u64> {
        let mut out = BTreeSet::new();
        if let Some(nums) = self.models.get(&key_hash(&identity.model_key)) {
            out.extend(nums.iter().copied());
        }
        if identity.can_alias_match()
            && let Some(alias) = identity.alias_key.as_deref()
            && let Some(nums) = self.aliases.get(&key_hash(alias))
        {
            out.extend(nums.iter().copied());
        }
        out
    }

    pub fn clear(&mut self) {
        self.models.clear();
        self.aliases.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn iso_utc_validation_accepts_valid_and_rejects_malformed() {
        for valid in ["1970-01-01T00:00:00Z", "2024-02-29T23:59:59Z", "2026-12-30T15:30:00Z"] {
            assert!(is_valid_iso_utc(valid), "expected valid: {valid}");
        }
        for invalid in [
            "",
            "2026-12-30",
            "2026-12-30T15:30:00+00:00",
            "2026-12-30T15:30:00.000Z",
            "2025-02-29T00:00:00Z",
            "2026-13-01T00:00:00Z",
            "2026-00-01T00:00:00Z",
            "2026-12-32T00:00:00Z",
            "2026-12-30T24:00:00Z",
            "1969-12-31T23:59:59Z",
            "2026-12-30T00:00:00Z&page=2",
        ] {
            assert!(!is_valid_iso_utc(invalid), "expected invalid: {invalid}");
        }
    }

    #[test]
    fn bundled_index_is_valid_and_private() {
        let raw = include_str!("index.json");
        let parsed = CandidateIndex::parse(raw).expect("bundled github/index.json must be valid");
        assert_eq!(parsed.v, INDEX_VERSION);
        assert!(!parsed.models.is_empty());
        assert!(is_valid_iso_utc(&parsed.since));
        for forbidden in ["ghu_", "ghr_", "title", "body", "username", "046d:", "1532:"] {
            assert!(!raw.contains(forbidden), "index.json must not contain {forbidden}");
        }
    }

    #[test]
    fn invalid_snapshots_fail_parse() {
        let valid_hash = key_hash_hex("logitech g502 hero");
        assert!(CandidateIndex::parse("not json").is_none());
        assert!(CandidateIndex::parse(r#"{"v":2,"since":"2026-12-30T00:00:00Z","models":{},"aliases":{}}"#).is_none());
        assert!(CandidateIndex::parse(r#"{"v":1,"since":"bad-date","models":{},"aliases":{}}"#).is_none());
        assert!(
            CandidateIndex::parse(r#"{"v":1,"since":"2026-12-30T00:00:00Z","models":{"nothex":[1]},"aliases":{}}"#)
                .is_none()
        );
        assert!(
            CandidateIndex::parse(&format!(
                r#"{{"v":1,"since":"2026-12-30T00:00:00Z","models":{{"{valid_hash}":[0]}},"aliases":{{}}}}"#
            ))
            .is_none()
        );
    }

    #[test]
    fn build_index_respects_aliases_excludes_prs_and_matches_full_matcher_parity() {
        let issue = |number: u64, title: &str, body: &str, state: &str, pr: bool, dup: bool| matching::RepoIssue {
            number,
            title: title.to_string(),
            body: Some(body.to_string()),
            state: state.to_string(),
            locked: false,
            state_reason: dup.then(|| "duplicate".to_string()),
            pull_request: pr.then(|| serde_json::json!({})),
            labels: Vec::new(),
        };
        let req = |model: &str, kind: &str, usb: &str, brand: &str| {
            format!(
                "### Device model\n\n{model}\n\n### Device type\n\n{kind}\n\n### USB ID (vendor:product)\n\n{usb}\n\n<!-- perihub:report\n{{\"v\":1,\"form\":\"request\",\"usb\":\"{usb}\",\"receiver\":null,\"slot\":null,\"kind\":\"{}\",\"brand\":\"{brand}\",\"name\":\"{model}\"}}\n-->",
                kind.to_ascii_lowercase()
            )
        };
        let issues = vec![
            issue(
                1,
                "Device request: Razer Viper V3 Pro",
                &req("Razer Viper V3 Pro", "Mouse", "1532:00c1", "Razer"),
                "open",
                true,
                false,
            ),
            issue(
                85,
                "Device request: Razer Viper V3 Pro",
                &req("Razer Viper V3 Pro", "Mouse", "1532:00c1", "Razer"),
                "open",
                false,
                false,
            ),
            issue(
                538,
                "Device request: Razer Viper V3 Pro (Wireless)",
                &req("Razer Viper V3 Pro (Wireless)", "Mouse", "1532:00c1", "Razer"),
                "closed",
                false,
                true,
            ),
            issue(
                516,
                "Device request: T-Dagger Bora",
                &req("T-Dagger Bora", "Keyboard", "258a:013b", "SinoWealth"),
                "open",
                false,
                false,
            ),
        ];

        let idx = CandidateIndex::build(&issues, "2026-12-30T00:00:00Z").unwrap();
        // PR #1 is excluded; #85, #538 (even closed/duplicate), and #516 are indexed.
        assert!(!idx.models.values().any(|v| v.contains(&1)));
        assert!(idx.models.values().any(|v| v.contains(&85)));
        assert!(idx.models.values().any(|v| v.contains(&538)));
        assert!(idx.models.values().any(|v| v.contains(&516)));
        // Shared OEM USB #516 is NOT added to aliases.
        assert!(!idx.aliases.values().any(|v| v.contains(&516)));
        // Both #85 and #538 are under the shared alias hash for "razer viper v3 pro".
        let alias_bucket = idx.aliases.get(&key_hash_hex("razer viper v3 pro")).unwrap();
        assert_eq!(alias_bucket, &vec![85, 538]);

        // Parity check on every parseable non-PR issue.
        verify_parity(&issues, &idx);
    }

    fn verify_parity(issues: &[matching::RepoIssue], index: &CandidateIndex) -> (usize, usize, usize) {
        let by_number: HashMap<u64, &matching::RepoIssue> =
            issues.iter().filter(|i| !i.is_pull_request()).map(|i| (i.number, i)).collect();

        let mut checked = 0usize;
        let mut total_candidates = 0usize;
        let mut max_candidates = 0usize;

        for issue in issues {
            if issue.is_pull_request() {
                continue;
            }
            let body = issue.body.as_deref().unwrap_or("");
            let Some(target) = matching::parse_report_identity(&issue.title, body, true) else {
                continue;
            };
            checked += 1;

            let candidate_nums = index.candidates(&target);
            total_candidates += candidate_nums.len();
            max_candidates = max_candidates.max(candidate_nums.len());

            // 1. Every non-PR issue that `identities_match` matches must be in the candidate set.
            for other in issues {
                if other.is_pull_request() {
                    continue;
                }
                let other_body = other.body.as_deref().unwrap_or("");
                if let Some(other_id) = matching::parse_report_identity(&other.title, other_body, true)
                    && matching::identities_match(&target, &other_id)
                {
                    assert!(
                        candidate_nums.contains(&other.number),
                        "false negative: issue #{} matched #{} under full matcher but was missing from candidate set {:?}",
                        issue.number,
                        other.number,
                        candidate_nums
                    );
                }
            }

            // 2. Running the authoritative matcher on candidate issues must match the full issue list.
            let candidate_issues: Vec<matching::RepoIssue> =
                candidate_nums.iter().filter_map(|n| by_number.get(n).map(|&i| i.clone())).collect();
            let full_decision = matching::match_repository_issues(&target, issues);
            let indexed_decision = matching::match_repository_issues(&target, &candidate_issues);
            assert_eq!(
                indexed_decision, full_decision,
                "parity mismatch for issue #{}: indexed={indexed_decision:?}, full={full_decision:?}",
                issue.number
            );
        }

        (checked, total_candidates, max_candidates)
    }

    /// Generates `app/src-tauri/src/github/index.json` from a local JSON capture of repository issues
    /// and verifies 100% parity between indexed lookup and full-list matching on every parseable report.
    ///
    /// Usage:
    /// `PH_ISSUES=/abs/path/to/issues.json PH_SINCE=2026-12-30T00:00:00Z cargo test -p perihub-app -- --ignored --nocapture generate_github_candidate_index`
    #[test]
    #[ignore]
    fn generate_github_candidate_index() {
        let issues_path = std::env::var("PH_ISSUES")
            .expect("set PH_ISSUES to the absolute path of a JSON array of repository issues");
        assert!(Path::new(&issues_path).is_absolute(), "PH_ISSUES must be an absolute path: {issues_path}");

        let since = std::env::var("PH_SINCE")
            .expect("set PH_SINCE to an ISO 8601 UTC timestamp (YYYY-MM-DDTHH:MM:SSZ) just BEFORE capture");
        assert!(is_valid_iso_utc(&since), "PH_SINCE must be valid ISO 8601 UTC (YYYY-MM-DDTHH:MM:SSZ): {since}");

        let raw = std::fs::read_to_string(&issues_path)
            .unwrap_or_else(|e| panic!("failed to read PH_ISSUES at {issues_path}: {e}"));
        let issues: Vec<matching::RepoIssue> =
            serde_json::from_str(&raw).unwrap_or_else(|e| panic!("failed to parse PH_ISSUES JSON array: {e}"));

        let non_pr_count = issues.iter().filter(|i| !i.is_pull_request()).count();
        let index = CandidateIndex::build(&issues, &since).expect("failed to build candidate index");

        let (checked, total_candidates, max_candidates) = verify_parity(&issues, &index);
        let avg_candidates = if checked > 0 { total_candidates as f64 / checked as f64 } else { 0.0 };

        let mut serialized = serde_json::to_string_pretty(&index).expect("failed to serialize index");
        serialized.push('\n');
        assert_eq!(CandidateIndex::parse(&serialized), Some(index.clone()), "serialized index failed round-trip");

        let out_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/github/index.json");
        std::fs::write(&out_path, &serialized)
            .unwrap_or_else(|e| panic!("failed to write {}: {e}", out_path.display()));

        eprintln!(
            "Wrote {} ({} bytes): since={}, total_items={}, non_pr={}, parseable_checked={}, model_keys={}, alias_keys={}, avg_candidates={:.2}, max_candidates={}, parity=OK (0 mismatches)",
            out_path.display(),
            serialized.len(),
            since,
            issues.len(),
            non_pr_count,
            checked,
            index.models.len(),
            index.aliases.len(),
            avg_candidates,
            max_candidates
        );
    }
}
