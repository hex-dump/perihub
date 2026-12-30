//! Focused mock HTTP tests for phase 9.4 optimized GitHub report routing:
//! bundled candidate index + `since` delta + live individual issue verification + session cache.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::thread;

use super::index::key_hash_hex;
use super::*;

const SINCE: &str = "2026-12-30T00:00:00Z";
const MADE_42: &str = r#"{"number":42,"html_url":"https://github.com/hex-dump/perihub/issues/42"}"#;

impl Github {
    fn with_index(mut self, index_json: &str) -> Self {
        self.candidate_index = index::CandidateIndex::parse(index_json);
        self
    }
}

#[derive(Default)]
struct MemoryVault {
    secret: Mutex<Option<String>>,
}

impl Vault for MemoryVault {
    fn load(&self) -> Result<Option<String>, String> {
        Ok(self.secret.lock().unwrap().clone())
    }
    fn save(&self, secret: &str) -> Result<(), String> {
        *self.secret.lock().unwrap() = Some(secret.to_string());
        Ok(())
    }
    fn delete(&self) -> Result<(), String> {
        *self.secret.lock().unwrap() = None;
        Ok(())
    }
}

fn signed_in_vault() -> Arc<MemoryVault> {
    let vault = Arc::new(MemoryVault::default());
    let kept = Token {
        access: "ghu_opt_secret_token".into(),
        expires_at: None,
        refresh: Some("ghr_opt_refresh_token".into()),
        refresh_expires_at: None,
    };
    *vault.secret.lock().unwrap() = Some(serde_json::to_string(&kept).unwrap());
    vault
}

#[derive(Debug, Clone)]
struct SeenReq {
    method: String,
    path: String,
    headers: Vec<(String, String)>,
}

impl SeenReq {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }
}

fn mock_server(answers: Vec<(u16, String, String)>) -> (Endpoints, Arc<Mutex<Vec<SeenReq>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let record = seen.clone();
    thread::spawn(move || {
        for (status, extra_headers, body) in answers {
            let Ok((stream, _)) = listener.accept() else { return };
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let mut parts = line.split_whitespace();
            let method = parts.next().unwrap_or("").to_string();
            let path = parts.next().unwrap_or("").to_string();
            let mut headers = Vec::new();
            loop {
                let mut h = String::new();
                reader.read_line(&mut h).unwrap();
                let h = h.trim_end();
                if h.is_empty() {
                    break;
                }
                if let Some((n, v)) = h.split_once(':') {
                    headers.push((n.trim().to_string(), v.trim().to_string()));
                }
            }
            let length = headers
                .iter()
                .find(|(n, _)| n.eq_ignore_ascii_case("content-length"))
                .map(|(_, v)| v.parse().unwrap())
                .unwrap_or(0);
            let mut bytes = vec![0; length];
            reader.read_exact(&mut bytes).unwrap();
            record.lock().unwrap().push(SeenReq { method, path, headers });
            let mut stream = stream;
            let _ = write!(
                stream,
                "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\n{extra_headers}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    (Endpoints { login: address.clone(), api: address }, seen)
}

fn request_body(model: &str, kind: &str, usb: &str, block_brand: &str) -> String {
    format!(
        "### Device model\n\n{model}\n\n### Device type\n\n{kind}\n\n### USB ID (vendor:product)\n\n{usb}\n\n<!-- perihub:report\n{{\"v\":1,\"form\":\"request\",\"usb\":\"{usb}\",\"receiver\":null,\"slot\":null,\"kind\":\"{}\",\"brand\":\"{block_brand}\",\"name\":\"{model}\"}}\n-->",
        kind.to_ascii_lowercase()
    )
}

fn test_body(kind: &str, usb: &str, block_name: &str, block_brand: &str, connection: &str) -> String {
    format!(
        "### Device type\n\n{kind}\n\n### Test report\n\n```text\nPeriHub 0.14.0 on linux x86_64\nUSB ID: {usb}\n```\n\n<!-- perihub:report\n{{\"v\":1,\"form\":\"test\",\"usb\":\"{usb}\",\"receiver\":null,\"slot\":null,\"kind\":\"{}\",\"brand\":\"{block_brand}\",\"name\":\"{block_name}\",\"connection\":\"{connection}\"}}\n-->",
        kind.to_ascii_lowercase()
    )
}

fn make_index_json(models: &[(&str, &[u64])], aliases: &[(&str, &[u64])]) -> String {
    let mut m = serde_json::Map::new();
    for (key, nums) in models {
        m.insert(key_hash_hex(key), serde_json::json!(nums));
    }
    let mut a = serde_json::Map::new();
    for (key, nums) in aliases {
        a.insert(key_hash_hex(key), serde_json::json!(nums));
    }
    serde_json::json!({ "v": 1, "since": SINCE, "models": m, "aliases": a }).to_string()
}

#[test]
fn optimized_first_send_new_model_only_queries_delta_since_snapshot() {
    let idx = make_index_json(&[("logitech g502 hero", &[77])], &[]);
    let (endpoints, seen) = mock_server(vec![(200, String::new(), "[]".into()), (201, String::new(), MADE_42.into())]);
    let gh = Github::with("Iv23liTest", endpoints, signed_in_vault()).with_index(&idx);
    let body = request_body("ASUS ROG Keris", "Mouse", "0b05:195e", "ASUS");
    let res = tauri::async_runtime::block_on(async {
        gh.submit_report("Device request: ASUS ROG Keris", &body).await.unwrap()
    });
    assert_eq!(res.number, 42);
    assert!(!res.commented);
    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 2);
    assert_eq!(
        seen[0].path,
        format!(
            "/repos/hex-dump/perihub/issues?state=all&since={SINCE}&sort=created&direction=asc&per_page=100&page=1"
        )
    );
    assert_eq!(seen[0].header("authorization"), Some("Bearer ghu_opt_secret_token"));
    assert_eq!(seen[1].method, "POST");
    assert_eq!(seen[1].path, "/repos/hex-dump/perihub/issues");
}

#[test]
fn optimized_path_verifies_candidate_live_and_handles_network_error_and_mismatch() {
    let idx = make_index_json(&[("razer viper v3 pro", &[85])], &[]);
    let body = request_body("Razer Viper V3 Pro", "Mouse", "1532:00c1", "Razer");

    // 1. Delta failure -> fails closed, never creates.
    let (endpoints, seen) = mock_server(vec![(503, String::new(), String::new())]);
    let gh = Github::with("Iv23liTest", endpoints, signed_in_vault()).with_index(&idx);
    let err = tauri::async_runtime::block_on(async {
        gh.submit_report("Device request: Razer Viper V3 Pro", &body).await.unwrap_err()
    });
    assert_eq!(err.code, "github");
    assert_eq!(seen.lock().unwrap().len(), 1);

    // 2. Live candidate GET failure (503) -> fails closed, never creates.
    let (endpoints2, seen2) = mock_server(vec![(200, String::new(), "[]".into()), (503, String::new(), String::new())]);
    let gh2 = Github::with("Iv23liTest", endpoints2, signed_in_vault()).with_index(&idx);
    let err2 = tauri::async_runtime::block_on(async {
        gh2.submit_report("Device request: Razer Viper V3 Pro", &body).await.unwrap_err()
    });
    assert_eq!(err2.code, "github");
    let reqs2 = seen2.lock().unwrap();
    assert_eq!(reqs2.len(), 2);
    assert_eq!(reqs2[1].path, "/repos/hex-dump/perihub/issues/85");

    // 3. Live candidate GET returns mismatched issue number -> fails closed, never creates.
    let wrong_num = serde_json::json!({
        "number": 999,
        "title": "Device request: Razer Viper V3 Pro",
        "body": body,
        "state": "open"
    })
    .to_string();
    let (endpoints3, seen3) = mock_server(vec![(200, String::new(), "[]".into()), (200, String::new(), wrong_num)]);
    let gh3 = Github::with("Iv23liTest", endpoints3, signed_in_vault()).with_index(&idx);
    let err3 = tauri::async_runtime::block_on(async {
        gh3.submit_report("Device request: Razer Viper V3 Pro", &body).await.unwrap_err()
    });
    assert_eq!(err3.code, "github");
    assert_eq!(seen3.lock().unwrap().len(), 2);

    // 4. Live candidate GET returns 403 echoing secrets -> fails closed and redacts token.
    let echoed = r#"{"message":"Forbidden for ghu_opt_secret_token and ghr_opt_refresh_token"}"#;
    let (endpoints4, _) = mock_server(vec![(200, String::new(), "[]".into()), (403, String::new(), echoed.into())]);
    let gh4 = Github::with("Iv23liTest", endpoints4, signed_in_vault()).with_index(&idx);
    let err4 = tauri::async_runtime::block_on(async {
        gh4.submit_report("Device request: Razer Viper V3 Pro", &body).await.unwrap_err()
    });
    assert_eq!(err4.code, "forbidden");
    assert!(!err4.detail.contains("ghu_opt_secret_token"));
    assert!(!err4.detail.contains("ghr_opt_refresh_token"));
    assert!(err4.detail.contains("[hidden]"));

    // 5. Live candidate GET returns 404 (ambiguous deleted/permission) -> rechecks full list first.
    let (endpoints5, seen5) = mock_server(vec![
        (200, String::new(), "[]".into()),
        (404, String::new(), r#"{"message":"Not Found"}"#.into()),
        (200, String::new(), "[]".into()),
        (201, String::new(), MADE_42.into()),
    ]);
    let gh5 = Github::with("Iv23liTest", endpoints5, signed_in_vault()).with_index(&idx);
    let res5 = tauri::async_runtime::block_on(async {
        gh5.submit_report("Device request: Razer Viper V3 Pro", &body).await.unwrap()
    });
    assert_eq!(res5.number, 42);
    assert!(!res5.commented);
    let reqs5 = seen5.lock().unwrap();
    assert_eq!(reqs5.len(), 4);
    assert_eq!(reqs5[1].path, "/repos/hex-dump/perihub/issues/85");
    assert_eq!(
        reqs5[2].path,
        "/repos/hex-dump/perihub/issues?state=all&sort=created&direction=asc&per_page=100&page=1"
    );
    assert_eq!(reqs5[3].path, "/repos/hex-dump/perihub/issues");
}

#[test]
fn candidate_404_and_410_recheck_full_list_or_fail_closed_never_create_blindly() {
    let idx = make_index_json(&[("razer viper v3 pro", &[85])], &[]);
    let body = request_body("Razer Viper V3 Pro", "Mouse", "1532:00c1", "Razer");

    // 1. Candidate 404 where full list finds another matching issue #99 -> comments on #99.
    let existing_99 = serde_json::json!([{
        "number": 99,
        "title": "Device request: Razer Viper V3 Pro",
        "body": body,
        "state": "open"
    }])
    .to_string();
    let (endpoints1, seen1) = mock_server(vec![
        (200, String::new(), "[]".into()),
        (404, String::new(), r#"{"message":"Not Found"}"#.into()),
        (200, String::new(), existing_99),
        (201, String::new(), r#"{"id":9900}"#.into()),
    ]);
    let gh1 = Github::with("Iv23liTest", endpoints1, signed_in_vault()).with_index(&idx);
    let res1 = tauri::async_runtime::block_on(async {
        gh1.submit_report("Device request: Razer Viper V3 Pro", &body).await.unwrap()
    });
    assert_eq!(res1.number, 99);
    assert!(res1.commented);
    let reqs1 = seen1.lock().unwrap();
    assert_eq!(
        reqs1[2].path,
        "/repos/hex-dump/perihub/issues?state=all&sort=created&direction=asc&per_page=100&page=1"
    );
    assert_eq!(reqs1[3].path, "/repos/hex-dump/perihub/issues/99/comments");

    // 2. Candidate 404 where repo access is missing -> full list returns 404 -> fails closed.
    let (endpoints2, seen2) = mock_server(vec![
        (200, String::new(), "[]".into()),
        (404, String::new(), r#"{"message":"Not Found"}"#.into()),
        (404, String::new(), r#"{"message":"Not Found"}"#.into()),
    ]);
    let gh2 = Github::with("Iv23liTest", endpoints2, signed_in_vault()).with_index(&idx);
    let err2 = tauri::async_runtime::block_on(async {
        gh2.submit_report("Device request: Razer Viper V3 Pro", &body).await.unwrap_err()
    });
    assert_eq!(err2.code, "not_installed");
    assert_eq!(seen2.lock().unwrap().len(), 3);

    // 3. Candidate 410 where issues are disabled -> full list returns 410 -> fails closed.
    let (endpoints3, seen3) = mock_server(vec![
        (200, String::new(), "[]".into()),
        (410, String::new(), r#"{"message":"Issues are disabled"}"#.into()),
        (410, String::new(), r#"{"message":"Issues are disabled"}"#.into()),
    ]);
    let gh3 = Github::with("Iv23liTest", endpoints3, signed_in_vault()).with_index(&idx);
    let err3 = tauri::async_runtime::block_on(async {
        gh3.submit_report("Device request: Razer Viper V3 Pro", &body).await.unwrap_err()
    });
    assert_eq!(err3.code, "issues_off");
    assert_eq!(seen3.lock().unwrap().len(), 3);

    // 4. Candidate 410 where only that issue is gone and full list succeeds empty -> creates new issue.
    let (endpoints4, seen4) = mock_server(vec![
        (200, String::new(), "[]".into()),
        (410, String::new(), r#"{"message":"Gone"}"#.into()),
        (200, String::new(), "[]".into()),
        (201, String::new(), MADE_42.into()),
    ]);
    let gh4 = Github::with("Iv23liTest", endpoints4, signed_in_vault()).with_index(&idx);
    let res4 = tauri::async_runtime::block_on(async {
        gh4.submit_report("Device request: Razer Viper V3 Pro", &body).await.unwrap()
    });
    assert_eq!(res4.number, 42);
    assert!(!res4.commented);
    assert_eq!(seen4.lock().unwrap().len(), 4);
}

#[test]
fn optimized_path_rejects_duplicate_pages_and_malformed_or_missing_responses() {
    let idx = make_index_json(&[("razer viper v3 pro", &[85])], &[]);
    let body = request_body("Razer Viper V3 Pro", "Mouse", "1532:00c1", "Razer");

    // 1. Duplicate delta page (page 2 repeats page 1 issue) -> fails closed, never creates.
    let page = serde_json::json!([{
        "number": 10,
        "title": "Unrelated bug",
        "body": "",
        "state": "open"
    }])
    .to_string();
    let link = "Link: <https://api.github.com/repos/hex-dump/perihub/issues?page=2>; rel=\"next\"\r\n".to_string();
    let (endpoints1, seen1) = mock_server(vec![(200, link, page.clone()), (200, String::new(), page)]);
    let gh1 = Github::with("Iv23liTest", endpoints1, signed_in_vault()).with_index(&idx);
    let err1 = tauri::async_runtime::block_on(async {
        gh1.submit_report("Device request: Razer Viper V3 Pro", &body).await.unwrap_err()
    });
    assert_eq!(err1.code, "github");
    assert_eq!(seen1.lock().unwrap().len(), 2);

    // 2. Malformed JSON in delta -> fails closed, never creates.
    let (endpoints2, seen2) = mock_server(vec![(200, String::new(), "{malformed".into())]);
    let gh2 = Github::with("Iv23liTest", endpoints2, signed_in_vault()).with_index(&idx);
    let err2 = tauri::async_runtime::block_on(async {
        gh2.submit_report("Device request: Razer Viper V3 Pro", &body).await.unwrap_err()
    });
    assert_eq!(err2.code, "github");
    assert_eq!(seen2.lock().unwrap().len(), 1);

    // 3. Malformed/incomplete JSON in live candidate GET -> fails closed, never creates.
    let (endpoints3, seen3) =
        mock_server(vec![(200, String::new(), "[]".into()), (200, String::new(), r#"{"number":85}"#.into())]);
    let gh3 = Github::with("Iv23liTest", endpoints3, signed_in_vault()).with_index(&idx);
    let err3 = tauri::async_runtime::block_on(async {
        gh3.submit_report("Device request: Razer Viper V3 Pro", &body).await.unwrap_err()
    });
    assert_eq!(err3.code, "github");
    assert_eq!(seen3.lock().unwrap().len(), 2);

    // 4. Missing response (connection dropped without HTTP status) on candidate GET -> fails closed.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    thread::spawn(move || {
        // First request: empty delta.
        if let Ok((mut stream, _)) = listener.accept() {
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            while reader.read_line(&mut line).unwrap_or(0) > 0 {
                if line == "\r\n" || line == "\n" {
                    break;
                }
                line.clear();
            }
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n[]"
            );
        }
        // Second request: accept and immediately drop without sending a response.
        let _ = listener.accept();
    });
    let gh4 = Github::with("Iv23liTest", Endpoints { login: address.clone(), api: address }, signed_in_vault())
        .with_index(&idx);
    let err4 = tauri::async_runtime::block_on(async {
        gh4.submit_report("Device request: Razer Viper V3 Pro", &body).await.unwrap_err()
    });
    assert_eq!(err4.code, "network");
}

#[test]
fn optimized_path_verifies_multiple_candidates_with_bounded_concurrency() {
    let idx = make_index_json(&[("corsair k70 rgb pro", &[11, 12, 13, 14, 15])], &[]);
    let body = request_body("Corsair K70 RGB PRO", "Keyboard", "1b1c:1b49", "Corsair");
    let renamed_body = request_body("Corsair K100 RGB", "Keyboard", "1b1c:1b7c", "Corsair");

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let record = seen.clone();
    let match_body = body.clone();
    thread::spawn(move || {
        // Expect 1 delta + 5 candidate GETs + 1 POST comment = 7 requests.
        for _ in 0..7 {
            let Ok((mut stream, _)) = listener.accept() else { return };
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let mut parts = line.split_whitespace();
            let method = parts.next().unwrap_or("").to_string();
            let path = parts.next().unwrap_or("").to_string();
            let mut length = 0usize;
            loop {
                let mut h = String::new();
                reader.read_line(&mut h).unwrap();
                let h = h.trim_end();
                if h.is_empty() {
                    break;
                }
                if let Some((n, v)) = h.split_once(':')
                    && n.trim().eq_ignore_ascii_case("content-length")
                {
                    length = v.trim().parse().unwrap_or(0);
                }
            }
            let mut bytes = vec![0; length];
            reader.read_exact(&mut bytes).unwrap();
            record.lock().unwrap().push((method.clone(), path.clone()));

            let (status, resp_body) = if path.starts_with("/repos/hex-dump/perihub/issues?") {
                (200, "[]".to_string())
            } else if path == "/repos/hex-dump/perihub/issues/14" {
                (
                    200,
                    serde_json::json!({
                        "number": 14,
                        "title": "Device request: Corsair K70 RGB PRO",
                        "body": match_body,
                        "state": "open",
                        "locked": false
                    })
                    .to_string(),
                )
            } else if let Some(num_str) = path.strip_prefix("/repos/hex-dump/perihub/issues/")
                && let Ok(num) = num_str.parse::<u64>()
            {
                (
                    200,
                    serde_json::json!({
                        "number": num,
                        "title": "Device request: Corsair K100 RGB",
                        "body": renamed_body,
                        "state": "closed",
                        "locked": false
                    })
                    .to_string(),
                )
            } else if method == "POST" && path == "/repos/hex-dump/perihub/issues/14/comments" {
                (201, r#"{"id":1400}"#.to_string())
            } else {
                (500, String::new())
            };
            let _ = write!(
                stream,
                "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{resp_body}",
                resp_body.len()
            );
        }
    });

    let gh = Github::with("Iv23liTest", Endpoints { login: address.clone(), api: address }, signed_in_vault())
        .with_index(&idx);
    let res = tauri::async_runtime::block_on(async {
        gh.submit_report("Device request: Corsair K70 RGB PRO", &body).await.unwrap()
    });
    assert_eq!(res.number, 14);
    assert!(res.commented);
    let reqs = seen.lock().unwrap();
    assert_eq!(reqs.len(), 7);
    assert_eq!(reqs[6], ("POST".into(), "/repos/hex-dump/perihub/issues/14/comments".into()));
}

#[test]
fn optimized_path_handles_rename_reopen_lock_and_changed_in_delta() {
    let body = request_body("Corsair K70 RGB PRO", "Keyboard", "1b1c:1b49", "Corsair");

    // 1. Renamed candidate: #85 was indexed for Corsair K70 RGB PRO, live GET reveals it was renamed.
    let idx_rename = make_index_json(&[("corsair k70 rgb pro", &[85])], &[]);
    let renamed_85 = serde_json::json!({
        "number": 85,
        "title": "Device request: Corsair K100 RGB",
        "body": request_body("Corsair K100 RGB", "Keyboard", "1b1c:1b7c", "Corsair"),
        "state": "open"
    })
    .to_string();
    let (endpoints, seen) = mock_server(vec![
        (200, String::new(), "[]".into()),
        (200, String::new(), renamed_85),
        (201, String::new(), MADE_42.into()),
    ]);
    let gh = Github::with("Iv23liTest", endpoints, signed_in_vault()).with_index(&idx_rename);
    let res = tauri::async_runtime::block_on(async {
        gh.submit_report("Device request: Corsair K70 RGB PRO", &body).await.unwrap()
    });
    assert_eq!(res.number, 42);
    assert!(!res.commented);
    assert_eq!(seen.lock().unwrap()[1].path, "/repos/hex-dump/perihub/issues/85");

    // 2. Reopened in delta + closed candidate fetched live: #12 reopened in delta (no individual GET),
    //    #34 fetched live as closed -> prefers reopened #12.
    let idx_reopen = make_index_json(&[("corsair k70 rgb pro", &[12, 34])], &[]);
    let delta_reopened_12 = serde_json::json!([{
        "number": 12,
        "title": "Device request: Corsair K70 RGB PRO",
        "body": body,
        "state": "open",
        "locked": false
    }])
    .to_string();
    let live_closed_34 = serde_json::json!({
        "number": 34,
        "title": "Device request: Corsair K70 RGB PRO",
        "body": body,
        "state": "closed",
        "locked": false
    })
    .to_string();
    let (endpoints2, seen2) = mock_server(vec![
        (200, String::new(), delta_reopened_12),
        (200, String::new(), live_closed_34),
        (201, String::new(), r#"{"id":1200}"#.into()),
    ]);
    let gh2 = Github::with("Iv23liTest", endpoints2, signed_in_vault()).with_index(&idx_reopen);
    let res2 = tauri::async_runtime::block_on(async {
        gh2.submit_report("Device request: Corsair K70 RGB PRO", &body).await.unwrap()
    });
    assert_eq!(res2.number, 12);
    assert!(res2.commented);
    let reqs2 = seen2.lock().unwrap();
    assert_eq!(reqs2.len(), 3);
    assert_eq!(reqs2[1].path, "/repos/hex-dump/perihub/issues/34");
    assert_eq!(reqs2[2].path, "/repos/hex-dump/perihub/issues/12/comments");

    // 3. Locked candidate fetched live -> fails closed with rejected.
    let live_locked_85 = serde_json::json!({
        "number": 85,
        "title": "Device request: Corsair K70 RGB PRO",
        "body": body,
        "state": "open",
        "locked": true
    })
    .to_string();
    let (endpoints3, seen3) =
        mock_server(vec![(200, String::new(), "[]".into()), (200, String::new(), live_locked_85)]);
    let gh3 = Github::with("Iv23liTest", endpoints3, signed_in_vault()).with_index(&idx_rename);
    let err3 = tauri::async_runtime::block_on(async {
        gh3.submit_report("Device request: Corsair K70 RGB PRO", &body).await.unwrap_err()
    });
    assert_eq!(err3.code, "rejected");
    assert!(err3.detail.contains("#85") && err3.detail.contains("locked"));
    assert_eq!(seen3.lock().unwrap().len(), 2);
}

#[test]
fn optimized_path_respects_alias_for_dedicated_usb_and_skips_alias_for_shared_usb() {
    // 1. Dedicated USB (1532:00c1): outgoing "Razer Viper V3 Pro (Wireless)" finds #85 via alias index.
    let idx = make_index_json(
        &[("razer viper v3 pro", &[85]), ("t dagger bora", &[516])],
        &[("razer viper v3 pro", &[85]), ("t dagger bora", &[999])],
    );
    let live_85 = serde_json::json!({
        "number": 85,
        "title": "Device request: Razer Viper V3 Pro",
        "body": request_body("Razer Viper V3 Pro", "Mouse", "1532:00c1", "Razer"),
        "state": "open"
    })
    .to_string();
    let (endpoints, seen) = mock_server(vec![
        (200, String::new(), "[]".into()),
        (200, String::new(), live_85),
        (201, String::new(), r#"{"id":8500}"#.into()),
    ]);
    let gh = Github::with("Iv23liTest", endpoints, signed_in_vault()).with_index(&idx);
    let wireless_body = test_body("Mouse", "1532:00c1", "Razer Viper V3 Pro (Wireless)", "Razer", "receiver");
    let res = tauri::async_runtime::block_on(async {
        gh.submit_report("Razer Viper V3 Pro (Wireless) test report", &wireless_body).await.unwrap()
    });
    assert_eq!(res.number, 85);
    assert!(res.commented);
    assert_eq!(seen.lock().unwrap()[1].path, "/repos/hex-dump/perihub/issues/85");

    // 2. Shared OEM USB (258a:013b): outgoing "T-Dagger Bora (Wireless)" does NOT query alias bucket #999
    //    and does not alias-match #516.
    let (endpoints2, seen2) =
        mock_server(vec![(200, String::new(), "[]".into()), (201, String::new(), MADE_42.into())]);
    let gh2 = Github::with("Iv23liTest", endpoints2, signed_in_vault()).with_index(&idx);
    let shared_body = test_body("Keyboard", "258a:013b", "T-Dagger Bora (Wireless)", "SinoWealth", "usb");
    let res2 = tauri::async_runtime::block_on(async {
        gh2.submit_report("T-Dagger Bora (Wireless) test report", &shared_body).await.unwrap()
    });
    assert_eq!(res2.number, 42);
    assert!(!res2.commented);
    let reqs2 = seen2.lock().unwrap();
    assert_eq!(reqs2.len(), 2, "must not issue GET /issues/999 for shared OEM USB");
}

#[test]
fn simultaneous_distinct_sends_reuse_created_issue_via_live_session_cache_when_delta_lags() {
    let idx = make_index_json(&[], &[]);
    let body1 = request_body("ASUS ROG Keris", "Mouse", "0b05:195e", "ASUS");
    let body2 = format!("{body1}\n\n### Extra\n\nSecond distinct report");
    let live_42 = serde_json::json!({
        "number": 42,
        "title": "Device request: ASUS ROG Keris",
        "body": body1,
        "state": "open",
        "locked": false
    })
    .to_string();

    // Report 1: delta [] -> POST /issues -> #42.
    // Report 2 (serialized by submit_lock): delta STILL [] (GitHub eventual consistency lag)
    //   -> live GET /issues/42 from session cache -> POST /issues/42/comments!
    let (endpoints, seen) = mock_server(vec![
        (200, String::new(), "[]".into()),
        (201, String::new(), MADE_42.into()),
        (200, String::new(), "[]".into()),
        (200, String::new(), live_42),
        (201, String::new(), r#"{"id":4201}"#.into()),
    ]);
    let gh = Arc::new(Github::with("Iv23liTest", endpoints, signed_in_vault()).with_index(&idx));
    let (r1, r2) = tauri::async_runtime::block_on(async {
        let gh1 = gh.clone();
        let gh2 = gh.clone();
        let b1 = body1.clone();
        let b2 = body2.clone();
        let h1 =
            tauri::async_runtime::spawn(async move { gh1.submit_report("Device request: ASUS ROG Keris", &b1).await });
        let h2 =
            tauri::async_runtime::spawn(async move { gh2.submit_report("Device request: ASUS ROG Keris", &b2).await });
        (h1.await.unwrap().unwrap(), h2.await.unwrap().unwrap())
    });
    assert_eq!(r1.number, 42);
    assert_eq!(r2.number, 42);
    assert_ne!(r1.commented, r2.commented);
    let reqs = seen.lock().unwrap();
    assert_eq!(reqs.len(), 5);
    assert_eq!(reqs[3].path, "/repos/hex-dump/perihub/issues/42");
    assert_eq!(reqs[4].path, "/repos/hex-dump/perihub/issues/42/comments");
}

#[test]
fn invalid_snapshot_falls_back_to_original_exhaustive_lookup() {
    let (endpoints, seen) = mock_server(vec![(200, String::new(), "[]".into()), (201, String::new(), MADE_42.into())]);
    let gh = Github::with("Iv23liTest", endpoints, signed_in_vault()).with_index("{invalid json");
    let body = request_body("ASUS ROG Keris", "Mouse", "0b05:195e", "ASUS");
    let res = tauri::async_runtime::block_on(async {
        gh.submit_report("Device request: ASUS ROG Keris", &body).await.unwrap()
    });
    assert_eq!(res.number, 42);
    let reqs = seen.lock().unwrap();
    assert_eq!(
        reqs[0].path, "/repos/hex-dump/perihub/issues?state=all&sort=created&direction=asc&per_page=100&page=1",
        "invalid snapshot must fall back to exhaustive listing without since="
    );
}
