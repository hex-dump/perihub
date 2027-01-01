//! Optional fetch of a newer daily publicly generated candidate index from GitHub.
//!
//! Fetches the fixed `report-index` snapshot anonymously (no token, no user/device data, no
//! redirects, 3s timeout, 512 KiB body cap, no logging) and falls back to `None` on any error or
//! validation failure so callers can continue using the bundled index.

use std::collections::HashSet;
use std::time::Duration;

use super::index::{self, CandidateIndex};

const DAILY_INDEX_URL: &str = "https://api.github.com/repos/hex-dump/perihub/contents/v1/index.json?ref=report-index";
const RAW_ACCEPT: &str = "application/vnd.github.raw+json";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(3);
const MAX_BODY_BYTES: usize = 512 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct UtcTimestamp {
    year: u32,
    month: u8,
    day: u8,
    hour: u8,
    minute: u8,
    second: u8,
}

impl UtcTimestamp {
    fn new(year: u32, month: u8, day: u8, hour: u8, minute: u8, second: u8) -> Option<Self> {
        if year < 1970 || !(1..=12).contains(&month) || hour > 23 || minute > 59 || second > 59 {
            return None;
        }
        let is_leap = (year.is_multiple_of(4) && !year.is_multiple_of(100)) || year.is_multiple_of(400);
        let max_day = match month {
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            4 | 6 | 9 | 11 => 30,
            2 if is_leap => 29,
            2 => 28,
            _ => return None,
        };
        if !(1..=max_day).contains(&day) {
            return None;
        }
        Some(Self { year, month, day, hour, minute, second })
    }
}

fn parse_ascii_digits(s: &str) -> Option<u32> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

fn parse_iso_utc(ts: &str) -> Option<UtcTimestamp> {
    if !index::is_valid_iso_utc(ts) {
        return None;
    }
    UtcTimestamp::new(
        parse_ascii_digits(&ts[0..4])?,
        parse_ascii_digits(&ts[5..7])? as u8,
        parse_ascii_digits(&ts[8..10])? as u8,
        parse_ascii_digits(&ts[11..13])? as u8,
        parse_ascii_digits(&ts[14..16])? as u8,
        parse_ascii_digits(&ts[17..19])? as u8,
    )
}

/// Parses an RFC 9110 IMF-fixdate HTTP `Date` header (e.g. `Wed, 30 Dec 2026 15:04:01 GMT`).
fn parse_http_date(header: &str) -> Option<UtcTimestamp> {
    let s = header.trim();
    if !s.is_ascii() || s.len() != 29 {
        return None;
    }
    let weekday = &s[0..3];
    if !matches!(weekday, "Mon" | "Tue" | "Wed" | "Thu" | "Fri" | "Sat" | "Sun") {
        return None;
    }
    let b = s.as_bytes();
    if &s[3..5] != ", " || b[7] != b' ' || b[11] != b' ' || b[16] != b' ' || b[19] != b':' || b[22] != b':' {
        return None;
    }
    if &s[25..29] != " GMT" {
        return None;
    }
    let month = match &s[8..11] {
        "Jan" => 1,
        "Feb" => 2,
        "Mar" => 3,
        "Apr" => 4,
        "May" => 5,
        "Jun" => 6,
        "Jul" => 7,
        "Aug" => 8,
        "Sep" => 9,
        "Oct" => 10,
        "Nov" => 11,
        "Dec" => 12,
        _ => return None,
    };
    UtcTimestamp::new(
        parse_ascii_digits(&s[12..16])?,
        month,
        parse_ascii_digits(&s[5..7])? as u8,
        parse_ascii_digits(&s[17..19])? as u8,
        parse_ascii_digits(&s[20..22])? as u8,
        parse_ascii_digits(&s[23..25])? as u8,
    )
}

fn indexed_numbers(index: &CandidateIndex) -> HashSet<u64> {
    index.models.values().chain(index.aliases.values()).flat_map(|nums| nums.iter().copied()).collect()
}

fn validate_candidate(body: &str, server_date: &str, bundled: &CandidateIndex) -> Option<CandidateIndex> {
    let bundled_ts = parse_iso_utc(&bundled.since)?;
    let server_ts = parse_http_date(server_date)?;
    let candidate = CandidateIndex::parse(body)?;
    if candidate.v != bundled.v {
        return None;
    }
    let candidate_ts = parse_iso_utc(&candidate.since)?;
    if candidate_ts <= bundled_ts || candidate_ts > server_ts {
        return None;
    }
    let candidate_nums = indexed_numbers(&candidate);
    if candidate_nums.is_empty() {
        return None;
    }
    let bundled_nums = indexed_numbers(bundled);
    if !bundled_nums.is_subset(&candidate_nums) {
        return None;
    }
    Some(candidate)
}

/// Fetches a newer daily candidate index if available and valid, or returns `None` to fall back.
pub(super) async fn newer_index(client: &reqwest::Client, bundled: &CandidateIndex) -> Option<CandidateIndex> {
    fetch_newer_index(client, DAILY_INDEX_URL, bundled, REQUEST_TIMEOUT).await
}

async fn fetch_newer_index(
    client: &reqwest::Client,
    url: &str,
    bundled: &CandidateIndex,
    timeout: Duration,
) -> Option<CandidateIndex> {
    tokio::time::timeout(timeout, async {
        let mut response = client
            .get(url)
            .header("Accept", RAW_ACCEPT)
            .header("X-GitHub-Api-Version", super::API_VERSION)
            .timeout(timeout)
            .send()
            .await
            .ok()?;
        if response.status().as_u16() != 200 {
            return None;
        }
        let server_date = response.headers().get("date")?.to_str().ok()?.to_string();
        if response.content_length().is_some_and(|len| len > MAX_BODY_BYTES as u64) {
            return None;
        }
        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await.ok()? {
            if body.len().saturating_add(chunk.len()) > MAX_BODY_BYTES {
                return None;
            }
            body.extend_from_slice(&chunk);
        }
        let text = std::str::from_utf8(&body).ok()?;
        validate_candidate(text, &server_date, bundled)
    })
    .await
    .ok()
    .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};
    use std::thread;

    const SERVER_DATE: &str = "Wed, 30 Dec 2026 15:00:00 GMT";

    fn sample_index(since: &str, model_nums: &[u64], alias_nums: &[u64]) -> CandidateIndex {
        let mut models = BTreeMap::new();
        if !model_nums.is_empty() {
            models.insert(index::key_hash_hex("logitech g502 hero"), model_nums.to_vec());
        }
        let mut aliases = BTreeMap::new();
        if !alias_nums.is_empty() {
            aliases.insert(index::key_hash_hex("g502 hero"), alias_nums.to_vec());
        }
        CandidateIndex { v: index::INDEX_VERSION, since: since.to_string(), models, aliases }
    }

    fn test_client() -> reqwest::Client {
        if rustls::crypto::CryptoProvider::get_default().is_none() {
            #[allow(deprecated)]
            let _ = rustls::crypto::ring::default_provider().install_default();
        }
        reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).build().unwrap()
    }

    type RequestHeaders = Arc<Mutex<Vec<(String, String)>>>;

    fn serve_once(raw_response: Vec<u8>, delay: Duration) -> (String, RequestHeaders) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!(
            "http://{}/repos/hex-dump/perihub/contents/v1/index.json?ref=report-index",
            listener.local_addr().unwrap()
        );
        let seen_headers = Arc::new(Mutex::new(Vec::new()));
        let record = seen_headers.clone();
        thread::spawn(move || {
            let Ok((mut stream, _)) = listener.accept() else { return };
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            let _ = reader.read_line(&mut line);
            loop {
                let mut h = String::new();
                if reader.read_line(&mut h).unwrap_or(0) == 0 {
                    break;
                }
                let h = h.trim_end();
                if h.is_empty() {
                    break;
                }
                if let Some((k, v)) = h.split_once(':') {
                    record.lock().unwrap().push((k.trim().to_string(), v.trim().to_string()));
                }
            }
            if !delay.is_zero() {
                thread::sleep(delay);
            }
            let _ = stream.write_all(&raw_response);
        });
        (url, seen_headers)
    }

    #[test]
    fn http_date_parsing_accepts_valid_and_rejects_invalid() {
        assert_eq!(
            parse_http_date("Wed, 30 Dec 2026 15:04:01 GMT"),
            Some(UtcTimestamp { year: 2026, month: 12, day: 30, hour: 15, minute: 4, second: 1 })
        );
        assert!(parse_http_date("Thu, 29 Feb 2024 00:00:00 GMT").is_some());
        for bad in [
            "",
            "2026-12-30T15:04:01Z",
            "Wed, 30 Dec 2026 15:04:01 UTC",
            "Foo, 30 Dec 2026 15:04:01 GMT",
            "Sat, 29 Feb 2025 00:00:00 GMT",
            "Wed, 30 Dec 2026 24:00:00 GMT",
            "Wed, 30 Foo 2026 15:04:01 GMT",
        ] {
            assert!(parse_http_date(bad).is_none(), "expected invalid: {bad}");
        }
    }

    #[test]
    fn validate_candidate_enforces_version_freshness_future_and_completeness() {
        let bundled = sample_index("2026-12-29T00:00:00Z", &[10, 20], &[30]);
        let valid_newer = sample_index("2026-12-30T12:00:00Z", &[10, 20, 40], &[30]);
        let valid_json = serde_json::to_string(&valid_newer).unwrap();
        assert_eq!(validate_candidate(&valid_json, SERVER_DATE, &bundled), Some(valid_newer));

        // Same or older timestamp -> rejected.
        let same_ts = serde_json::to_string(&sample_index("2026-12-29T00:00:00Z", &[10, 20, 30], &[])).unwrap();
        assert!(validate_candidate(&same_ts, SERVER_DATE, &bundled).is_none());
        let older_ts = serde_json::to_string(&sample_index("2026-12-28T23:59:59Z", &[10, 20, 30], &[])).unwrap();
        assert!(validate_candidate(&older_ts, SERVER_DATE, &bundled).is_none());

        // Future timestamp relative to GitHub Date header -> rejected.
        let future_ts = serde_json::to_string(&sample_index("2026-12-30T15:00:01Z", &[10, 20, 30], &[])).unwrap();
        assert!(validate_candidate(&future_ts, SERVER_DATE, &bundled).is_none());

        // Missing a bundled issue number -> rejected.
        let incomplete = serde_json::to_string(&sample_index("2026-12-30T12:00:00Z", &[10, 20, 40], &[])).unwrap();
        assert!(validate_candidate(&incomplete, SERVER_DATE, &bundled).is_none());

        // Empty candidate index -> rejected even when bundled is empty placeholder.
        let empty_bundled = sample_index("2026-12-29T00:00:00Z", &[], &[]);
        let empty_cand = serde_json::to_string(&sample_index("2026-12-30T12:00:00Z", &[], &[])).unwrap();
        assert!(validate_candidate(&empty_cand, SERVER_DATE, &empty_bundled).is_none());

        // Version mismatch -> rejected.
        let mut wrong_v = sample_index("2026-12-30T12:00:00Z", &[10, 20, 30], &[]);
        wrong_v.v = index::INDEX_VERSION + 1;
        assert!(validate_candidate(&serde_json::to_string(&wrong_v).unwrap(), SERVER_DATE, &bundled).is_none());
    }

    #[test]
    fn fetch_sends_anonymous_raw_request_and_accepts_valid_response() {
        let bundled = sample_index("2026-12-29T00:00:00Z", &[10], &[]);
        let newer = sample_index("2026-12-30T12:00:00Z", &[10, 20], &[]);
        let body = serde_json::to_string(&newer).unwrap();
        let raw = format!(
            "HTTP/1.1 200 OK\r\nDate: {SERVER_DATE}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        let (url, headers) = serve_once(raw.into_bytes(), Duration::ZERO);
        let client = test_client();

        let got = tauri::async_runtime::block_on(fetch_newer_index(&client, &url, &bundled, Duration::from_secs(2)));
        assert_eq!(got, Some(newer));

        let headers = headers.lock().unwrap();
        assert!(headers.iter().any(|(k, v)| k.eq_ignore_ascii_case("accept") && v == RAW_ACCEPT));
        assert!(
            headers
                .iter()
                .any(|(k, v)| k.eq_ignore_ascii_case("x-github-api-version") && v == super::super::API_VERSION)
        );
        assert!(!headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("authorization")));
    }

    #[test]
    fn fetch_falls_back_on_redirect_missing_date_oversized_body_and_timeout() {
        let bundled = sample_index("2026-12-29T00:00:00Z", &[10], &[]);
        let client = test_client();

        // 302 redirect -> rejected (no redirects followed).
        let (url, _) = serve_once(
            format!("HTTP/1.1 302 Found\r\nDate: {SERVER_DATE}\r\nLocation: http://127.0.0.1/other\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                .into_bytes(),
            Duration::ZERO,
        );
        assert!(
            tauri::async_runtime::block_on(fetch_newer_index(&client, &url, &bundled, Duration::from_secs(2)))
                .is_none()
        );

        // Missing Date header -> rejected.
        let newer = serde_json::to_string(&sample_index("2026-12-30T12:00:00Z", &[10, 20], &[])).unwrap();
        let (url, _) = serve_once(
            format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{newer}", newer.len())
                .into_bytes(),
            Duration::ZERO,
        );
        assert!(
            tauri::async_runtime::block_on(fetch_newer_index(&client, &url, &bundled, Duration::from_secs(2)))
                .is_none()
        );

        // Streaming body exceeding 512 KiB without Content-Length -> rejected.
        let mut oversized = format!("HTTP/1.1 200 OK\r\nDate: {SERVER_DATE}\r\nConnection: close\r\n\r\n").into_bytes();
        oversized.extend(std::iter::repeat_n(b' ', MAX_BODY_BYTES + 1));
        let (url, _) = serve_once(oversized, Duration::ZERO);
        assert!(
            tauri::async_runtime::block_on(fetch_newer_index(&client, &url, &bundled, Duration::from_secs(2)))
                .is_none()
        );

        // Timeout -> rejected.
        let (url, _) = serve_once(
            format!(
                "HTTP/1.1 200 OK\r\nDate: {SERVER_DATE}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{newer}",
                newer.len()
            )
            .into_bytes(),
            Duration::from_millis(250),
        );
        assert!(
            tauri::async_runtime::block_on(fetch_newer_index(&client, &url, &bundled, Duration::from_millis(50)))
                .is_none()
        );
    }
}
