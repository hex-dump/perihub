//! The sign-in and the issue against answers written from GitHub's documentation and from what github.com
//! answered (see the top of github.rs): pure functions first, then the whole flow against a small HTTP
//! server on 127.0.0.1 standing in for github.com and api.github.com.

use super::*;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::thread;

const NOW: u64 = 1_800_000_000;

#[test]
fn waiting_answers() {
    let pending = r#"{"error":"authorization_pending","error_description":"The authorization request is still pending.","error_uri":"https://docs.github.com"}"#;
    assert_eq!(poll_outcome(200, pending, 5, NOW), Poll::Pending);
    // As github.com answered on 2026-12-12: the new interval is in the answer.
    let slow = r#"{"error":"slow_down","error_description":"Too many requests have been made in the same timeframe.","interval":10}"#;
    assert_eq!(poll_outcome(200, slow, 5, NOW), Poll::SlowDown(10));
    // Without it, the documented 5 seconds more.
    assert_eq!(poll_outcome(200, r#"{"error":"slow_down"}"#, 10, NOW), Poll::SlowDown(15));
    assert_eq!(poll_outcome(502, "<html>bad gateway</html>", 5, NOW), Poll::Transient("GitHub answered 502".into()));
}

#[test]
fn sign_in_failures() {
    let fail = |body: &str| match poll_outcome(200, body, 5, NOW) {
        Poll::Fail(e) => e.code,
        other => panic!("{other:?}"),
    };
    assert_eq!(fail(r#"{"error":"expired_token","error_description":"This 'device_code' has expired."}"#), "expired");
    assert_eq!(fail(r#"{"error":"incorrect_device_code"}"#), "expired");
    assert_eq!(
        fail(r#"{"error":"access_denied","error_description":"The authorization request was denied."}"#),
        "denied"
    );
    assert_eq!(fail(r#"{"error":"device_flow_disabled"}"#), "not_configured");
    assert_eq!(fail(r#"{"error":"incorrect_client_credentials"}"#), "not_configured");
    assert_eq!(fail(r#"{"error":"unsupported_grant_type"}"#), "github");
    // An unknown client id, as github.com answered it.
    match poll_outcome(404, r#"{"error":"Not Found"}"#, 5, NOW) {
        Poll::Fail(e) => assert_eq!(e.code, "not_configured"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_token_and_its_end() {
    let body = r#"{"access_token":"ghu_abc","expires_in":28800,"refresh_token":"ghr_def","refresh_token_expires_in":15897600,"token_type":"bearer","scope":""}"#;
    let Poll::Done(token) = poll_outcome(200, body, 5, NOW) else { panic!() };
    assert_eq!(token.access, "ghu_abc");
    assert_eq!(token.expires_at, Some(NOW + 28800));
    assert_eq!(token.refresh.as_deref(), Some("ghr_def"));
    assert!(token.usable(NOW));
    assert!(!token.usable(NOW + 28800 - 30));
    assert!(token.renewable(NOW + 28800));
    assert!(!token.renewable(NOW + 15897600));
    // An app with expiry turned off: no end, nothing to renew it with.
    let Poll::Done(lasting) = poll_outcome(200, r#"{"access_token":"ghu_x","token_type":"bearer","scope":""}"#, 5, NOW)
    else {
        panic!()
    };
    assert!(lasting.usable(u64::MAX - EXPIRY_MARGIN - 1));
    assert!(!lasting.renewable(NOW));
}

#[test]
fn a_token_never_shows_in_debug_output() {
    let token = Token {
        access: "ghu_secret".into(),
        expires_at: Some(1),
        refresh: Some("ghr_secret".into()),
        refresh_expires_at: None,
    };
    let shown = format!("{token:?}");
    assert!(!shown.contains("secret"), "{shown}");
}

#[test]
fn device_code_answers() {
    // As github.com answered on 2026-12-12 (the device code shortened).
    let body = r#"{"device_code":"3584d83530557fdd1f46af8289938c8ef79f9dc5","user_code":"8376-607B","verification_uri":"https://github.com/login/device","expires_in":899,"interval":5}"#;
    let code = device_code_outcome(200, body).unwrap();
    assert_eq!(code.user_code, "8376-607B");
    assert_eq!((code.expires_in, code.interval), (899, 5));
    assert_eq!(device_code_outcome(404, r#"{"error":"Not Found"}"#).unwrap_err().code, "not_configured");
    assert_eq!(device_code_outcome(200, r#"{"error":"device_flow_disabled"}"#).unwrap_err().code, "not_configured");
    assert_eq!(device_code_outcome(503, "").unwrap_err().code, "github");
}

#[test]
fn refresh_answers() {
    let fresh = refresh_outcome(200, r#"{"access_token":"ghu_new","expires_in":28800,"refresh_token":"ghr_new","refresh_token_expires_in":15897600}"#, NOW).unwrap();
    assert_eq!(fresh.access, "ghu_new");
    let gone = refresh_outcome(
        200,
        r#"{"error":"bad_refresh_token","error_description":"The refresh token passed is incorrect or expired."}"#,
        NOW,
    );
    assert_eq!(gone.unwrap_err().code, "signed_out");
    assert_eq!(refresh_outcome(500, "", NOW).unwrap_err().code, "github");
}

#[test]
fn issue_answers() {
    let made =
        issue_outcome(201, r#"{"number":312,"html_url":"https://github.com/hex-dump/perihub/issues/312","title":"x"}"#)
            .unwrap();
    assert_eq!(made, CreatedIssue { number: 312, url: "https://github.com/hex-dump/perihub/issues/312".into() });
    // The address is PeriHub's own, whatever the answer says.
    let odd = issue_outcome(201, r#"{"number":5,"html_url":"https://example.com/x"}"#).unwrap();
    assert_eq!(odd.url, "https://github.com/hex-dump/perihub/issues/5");
    let code = |status, body| issue_outcome(status, body).unwrap_err();
    // As api.github.com answered without a token on 2026-12-12.
    let e = code(
        401,
        r#"{"message":"Requires authentication","documentation_url":"https://docs.github.com/rest","status":"401"}"#,
    );
    assert_eq!((e.code, e.detail.as_str()), ("signed_out", "Requires authentication (401)"));
    assert_eq!(code(403, r#"{"message":"Resource not accessible by integration"}"#).code, "forbidden");
    assert_eq!(code(404, r#"{"message":"Not Found"}"#).code, "not_installed");
    assert_eq!(code(410, r#"{"message":"Issues are disabled for this repo"}"#).code, "issues_off");
    let e = code(
        422,
        r#"{"message":"Validation Failed","errors":[{"resource":"Issue","code":"custom","field":"body","message":"body is too long (maximum is 65536 characters)"}]}"#,
    );
    assert_eq!(e.code, "rejected");
    assert_eq!(e.detail, "Validation Failed (body is too long (maximum is 65536 characters)) (422)");
    assert_eq!(code(503, "").detail, "GitHub answered 503");
}

// ---- The whole flow, against a server standing in for GitHub ----

#[derive(Default)]
struct MemoryVault {
    secret: Mutex<Option<String>>,
    broken: bool,
}

impl Vault for MemoryVault {
    fn load(&self) -> Result<Option<String>, String> {
        if self.broken {
            return Err("no Secret Service".into());
        }
        Ok(self.secret.lock().unwrap().clone())
    }
    fn save(&self, secret: &str) -> Result<(), String> {
        if self.broken {
            return Err("no Secret Service".into());
        }
        *self.secret.lock().unwrap() = Some(secret.to_string());
        Ok(())
    }
    fn delete(&self) -> Result<(), String> {
        *self.secret.lock().unwrap() = None;
        Ok(())
    }
}

#[derive(Debug, Clone)]
struct Request {
    path: String,
    headers: Vec<(String, String)>,
    body: String,
}

impl Request {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }
    fn form(&self) -> HashMap<String, String> {
        url::form_urlencoded::parse(self.body.as_bytes()).into_owned().collect()
    }
}

/// Answers each request with the next answer of the list, and records the requests.
fn server(answers: Vec<(u16, &'static str)>) -> (Endpoints, Arc<Mutex<Vec<Request>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let record = seen.clone();
    thread::spawn(move || {
        for (status, body) in answers {
            let Ok((stream, _)) = listener.accept() else { return };
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let path = line.split_whitespace().nth(1).unwrap_or("").to_string();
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
            record.lock().unwrap().push(Request { path, headers, body: String::from_utf8(bytes).unwrap() });
            let mut stream = stream;
            let _ = write!(
                stream,
                "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    (Endpoints { login: address.clone(), api: address }, seen)
}

fn github(endpoints: Endpoints, vault: Arc<MemoryVault>) -> Github {
    Github::with("Iv23liTest", endpoints, vault)
}

const CODE: &str = r#"{"device_code":"dc_1234","user_code":"WDJB-MJHT","verification_uri":"https://github.com/login/device","expires_in":900,"interval":0}"#;
const PENDING: &str = r#"{"error":"authorization_pending"}"#;
const SLOW: &str = r#"{"error":"slow_down","interval":0}"#;
const TOKEN: &str = r#"{"access_token":"ghu_one","expires_in":28800,"refresh_token":"ghr_one","refresh_token_expires_in":15897600,"token_type":"bearer","scope":""}"#;
const MADE: &str = r#"{"number":42,"html_url":"https://github.com/hex-dump/perihub/issues/42"}"#;

#[test]
fn signs_in_then_opens_the_issue() {
    let (endpoints, seen) = server(vec![(200, CODE), (200, PENDING), (200, SLOW), (200, TOKEN), (201, MADE)]);
    let vault = Arc::new(MemoryVault::default());
    let gh = github(endpoints, vault.clone());
    tauri::async_runtime::block_on(async {
        assert_eq!(gh.status().await, Status { configured: true, signed_in: false, remembered: false });
        let start = gh.sign_in_start().await.unwrap();
        assert_eq!(start.user_code, "WDJB-MJHT");
        assert_eq!(start.verification_uri, "https://github.com/login/device");
        gh.sign_in_wait().await.unwrap();
        assert_eq!(gh.status().await, Status { configured: true, signed_in: true, remembered: true });
        let made = gh.create_issue("Test report: ASUS ROG Keris", "### Device type\n\nMouse").await.unwrap();
        assert_eq!(made.number, 42);
    });
    let seen = seen.lock().unwrap();
    assert_eq!(seen[0].path, "/login/device/code");
    assert_eq!(seen[0].form(), HashMap::from([("client_id".into(), "Iv23liTest".into())]));
    assert_eq!(seen[0].header("accept"), Some("application/json"));
    for poll in &seen[1..4] {
        assert_eq!(poll.path, "/login/oauth/access_token");
        let form = poll.form();
        assert_eq!(form["grant_type"], DEVICE_GRANT);
        assert_eq!(form["device_code"], "dc_1234");
        assert_eq!(form["repository_id"], "1423676290");
        assert!(!form.contains_key("client_secret"));
    }
    let issue = &seen[4];
    assert_eq!(issue.path, "/repos/hex-dump/perihub/issues");
    assert_eq!(issue.header("authorization"), Some("Bearer ghu_one"));
    assert_eq!(issue.header("x-github-api-version"), Some(API_VERSION));
    assert!(issue.header("user-agent").unwrap().starts_with("PeriHub/"));
    let sent: serde_json::Value = serde_json::from_str(&issue.body).unwrap();
    // Only a title and a body: no labels, nobody assigned.
    assert_eq!(sent, serde_json::json!({ "title": "Test report: ASUS ROG Keris", "body": "### Device type\n\nMouse" }));
    // The vault holds the token; a new session finds it there.
    assert!(vault.secret.lock().unwrap().as_deref().unwrap().contains("ghu_one"));
}

#[test]
fn a_revoked_token_signs_the_user_out() {
    let (endpoints, seen) = server(vec![(401, r#"{"message":"Bad credentials","status":"401"}"#)]);
    let vault = Arc::new(MemoryVault::default());
    let kept = Token { access: "ghu_old".into(), expires_at: None, refresh: None, refresh_expires_at: None };
    *vault.secret.lock().unwrap() = Some(serde_json::to_string(&kept).unwrap());
    let gh = github(endpoints, vault.clone());
    tauri::async_runtime::block_on(async {
        assert!(gh.status().await.signed_in);
        let e = gh.create_issue("t", "b").await.unwrap_err();
        assert_eq!((e.code, e.detail.as_str()), ("signed_out", "Bad credentials (401)"));
        assert!(!gh.status().await.signed_in);
    });
    assert_eq!(seen.lock().unwrap()[0].header("authorization"), Some("Bearer ghu_old"));
    assert_eq!(*vault.secret.lock().unwrap(), None);
}

#[test]
fn an_expired_token_is_refreshed_without_a_client_secret() {
    let (endpoints, seen) = server(vec![
        (
            200,
            r#"{"access_token":"ghu_two","expires_in":28800,"refresh_token":"ghr_two","refresh_token_expires_in":15897600}"#,
        ),
        (201, MADE),
    ]);
    let vault = Arc::new(MemoryVault::default());
    let old = Token {
        access: "ghu_one".into(),
        expires_at: Some(now() - 10),
        refresh: Some("ghr_one".into()),
        refresh_expires_at: Some(now() + 1000),
    };
    *vault.secret.lock().unwrap() = Some(serde_json::to_string(&old).unwrap());
    let gh = github(endpoints, vault.clone());
    tauri::async_runtime::block_on(async { gh.create_issue("t", "b").await.unwrap() });
    let seen = seen.lock().unwrap();
    let form = seen[0].form();
    assert_eq!(form["grant_type"], "refresh_token");
    assert_eq!(form["refresh_token"], "ghr_one");
    assert_eq!(form["client_id"], "Iv23liTest");
    assert!(!form.contains_key("client_secret"));
    assert_eq!(seen[1].header("authorization"), Some("Bearer ghu_two"));
    assert!(vault.secret.lock().unwrap().as_deref().unwrap().contains("ghu_two"));
}

#[test]
fn a_refused_refresh_signs_the_user_out() {
    let (endpoints, _) = server(vec![(200, r#"{"error":"bad_refresh_token"}"#)]);
    let vault = Arc::new(MemoryVault::default());
    let old = Token {
        access: "ghu_one".into(),
        expires_at: Some(now() - 10),
        refresh: Some("ghr_one".into()),
        refresh_expires_at: None,
    };
    *vault.secret.lock().unwrap() = Some(serde_json::to_string(&old).unwrap());
    let gh = github(endpoints, vault.clone());
    let e = tauri::async_runtime::block_on(async { gh.create_issue("t", "b").await.unwrap_err() });
    assert_eq!(e.code, "signed_out");
    assert_eq!(*vault.secret.lock().unwrap(), None);
}

#[test]
fn the_user_refuses_or_waits_too_long() {
    for (answer, code) in [(r#"{"error":"access_denied"}"#, "denied"), (r#"{"error":"expired_token"}"#, "expired")] {
        let (endpoints, _) = server(vec![(200, CODE), (200, PENDING), (200, answer)]);
        let vault = Arc::new(MemoryVault::default());
        let gh = github(endpoints, vault.clone());
        let e = tauri::async_runtime::block_on(async {
            gh.sign_in_start().await.unwrap();
            gh.sign_in_wait().await.unwrap_err()
        });
        assert_eq!(e.code, code);
        assert_eq!(*vault.secret.lock().unwrap(), None);
    }
}

#[test]
fn github_down_while_waiting_gives_up_after_a_few_tries() {
    let (endpoints, seen) = server(vec![(200, CODE), (502, "bad gateway"), (503, ""), (502, "")]);
    let gh = github(endpoints, Arc::new(MemoryVault::default()));
    let e = tauri::async_runtime::block_on(async {
        gh.sign_in_start().await.unwrap();
        gh.sign_in_wait().await.unwrap_err()
    });
    assert_eq!(e.code, "network");
    assert_eq!(seen.lock().unwrap().len(), 4);
}

#[test]
fn a_cancelled_sign_in_stops_waiting() {
    let (endpoints, _) = server(vec![(
        200,
        r#"{"device_code":"d","user_code":"AAAA-BBBB","verification_uri":"https://github.com/login/device","expires_in":900,"interval":1}"#,
    )]);
    let gh = Arc::new(github(endpoints, Arc::new(MemoryVault::default())));
    tauri::async_runtime::block_on(async { gh.sign_in_start().await.unwrap() });
    let waiting = gh.clone();
    let wait = thread::spawn(move || tauri::async_runtime::block_on(async { waiting.sign_in_wait().await }));
    thread::sleep(Duration::from_millis(100));
    gh.sign_in_cancel();
    assert_eq!(wait.join().unwrap().unwrap_err().code, "cancelled");
}

#[test]
fn no_network() {
    // A port nobody listens on.
    let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let address = format!("http://127.0.0.1:{port}");
    let gh = github(Endpoints { login: address.clone(), api: address }, Arc::new(MemoryVault::default()));
    let e = tauri::async_runtime::block_on(async { gh.sign_in_start().await.unwrap_err() });
    assert_eq!(e.code, "network");
}

#[test]
fn a_body_too_long_for_github_is_not_sent() {
    // No answers: nothing may reach the server.
    let (endpoints, seen) = server(vec![]);
    let gh = github(endpoints, Arc::new(MemoryVault::default()));
    let e =
        tauri::async_runtime::block_on(async { gh.create_issue("t", &"é".repeat(MAX_BODY + 1)).await.unwrap_err() });
    assert_eq!(e.code, "too_long");
    // Characters, not bytes: 65536 two-byte characters still fit.
    let e = tauri::async_runtime::block_on(async { gh.create_issue("t", &"é".repeat(MAX_BODY)).await.unwrap_err() });
    assert_eq!(e.code, "signed_out");
    assert!(seen.lock().unwrap().is_empty());
}

#[test]
fn without_the_client_id_nothing_is_asked() {
    let (endpoints, seen) = server(vec![]);
    let gh = Github::with(PLACEHOLDER_CLIENT_ID, endpoints, Arc::new(MemoryVault::default()));
    tauri::async_runtime::block_on(async {
        assert_eq!(gh.status().await, Status { configured: false, signed_in: false, remembered: false });
        assert_eq!(gh.sign_in_start().await.unwrap_err().code, "not_configured");
        assert_eq!(gh.create_issue("t", "b").await.unwrap_err().code, "not_configured");
    });
    assert!(seen.lock().unwrap().is_empty());
}

#[test]
fn without_a_credential_store_the_sign_in_lasts_the_session() {
    let (endpoints, _) = server(vec![(200, CODE), (200, TOKEN)]);
    let vault = Arc::new(MemoryVault { broken: true, ..Default::default() });
    let gh = github(endpoints, vault);
    let status = tauri::async_runtime::block_on(async {
        gh.sign_in_start().await.unwrap();
        gh.sign_in_wait().await.unwrap();
        gh.status().await
    });
    assert_eq!(status, Status { configured: true, signed_in: true, remembered: false });
}

#[test]
fn signing_out_forgets_the_token() {
    let vault = Arc::new(MemoryVault::default());
    let kept = Token { access: "ghu_x".into(), expires_at: None, refresh: None, refresh_expires_at: None };
    *vault.secret.lock().unwrap() = Some(serde_json::to_string(&kept).unwrap());
    let gh = github(Endpoints::default(), vault.clone());
    tauri::async_runtime::block_on(async {
        assert!(gh.status().await.signed_in);
        gh.sign_out().await.unwrap();
        assert!(!gh.status().await.signed_in);
    });
    assert_eq!(*vault.secret.lock().unwrap(), None);
}

#[test]
fn issue_digest_separates_title_and_body() {
    assert_eq!(issue_digest("same", "body"), issue_digest("same", "body"));
    assert_ne!(issue_digest("a", "bc"), issue_digest("ab", "c"));
    assert_ne!(issue_digest("a\0b", "c"), issue_digest("a", "b\0c"));
}

fn signed_in_vault() -> Arc<MemoryVault> {
    let vault = Arc::new(MemoryVault::default());
    let kept = Token { access: "ghu_one".into(), expires_at: None, refresh: None, refresh_expires_at: None };
    *vault.secret.lock().unwrap() = Some(serde_json::to_string(&kept).unwrap());
    vault
}

#[test]
fn repeated_identical_issue_returns_existing_without_second_post() {
    let made_other = r#"{"number":43,"html_url":"https://github.com/hex-dump/perihub/issues/43"}"#;
    let (endpoints, seen) = server(vec![(201, MADE), (201, made_other)]);
    let gh = github(endpoints, signed_in_vault());
    let (first, second) = tauri::async_runtime::block_on(async {
        let first = gh.create_issue("Test report: Keris", "body").await.unwrap();
        let second = gh.create_issue("Test report: Keris", "body").await.unwrap();
        (first, second)
    });
    assert_eq!(first.number, 42);
    assert_eq!(second, first);
    assert_eq!(seen.lock().unwrap().len(), 1);
}

#[test]
fn concurrent_identical_issues_send_one_post_and_share_the_result() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let (entered_tx, entered_rx) = std::sync::mpsc::channel();
    let (release_tx, release_rx) = std::sync::mpsc::channel();
    let count = Arc::new(AtomicU64::new(0));
    let seen_count = count.clone();
    thread::spawn(move || {
        while let Ok((stream, _)) = listener.accept() {
            let n = seen_count.fetch_add(1, Ordering::SeqCst) + 1;
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let mut length = 0usize;
            loop {
                let mut h = String::new();
                reader.read_line(&mut h).unwrap();
                let h = h.trim_end();
                if h.is_empty() {
                    break;
                }
                if let Some((name, val)) = h.split_once(':')
                    && name.trim().eq_ignore_ascii_case("content-length")
                {
                    length = val.trim().parse().unwrap_or(0);
                }
            }
            let mut bytes = vec![0; length];
            reader.read_exact(&mut bytes).unwrap();
            if n == 1 {
                let _ = entered_tx.send(());
                let _ = release_rx.recv();
            }
            let body = if n == 1 { MADE } else { r#"{"number":99}"# };
            let mut stream = stream;
            let _ = write!(
                stream,
                "HTTP/1.1 201 X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    let gh = Arc::new(github(Endpoints { login: address.clone(), api: address }, signed_in_vault()));
    let (first, second) = tauri::async_runtime::block_on(async {
        let gh1 = gh.clone();
        let h1 = tauri::async_runtime::spawn(async move { gh1.create_issue("Test report", "same body").await });
        entered_rx.recv().unwrap();
        let gh2 = gh.clone();
        let h2 = tauri::async_runtime::spawn(async move { gh2.create_issue("Test report", "same body").await });
        // Give the second task a moment to attach to the in-flight watch channel before releasing the HTTP answer.
        tokio::time::sleep(Duration::from_millis(20)).await;
        release_tx.send(()).unwrap();
        (h1.await.unwrap().unwrap(), h2.await.unwrap().unwrap())
    });
    assert_eq!(first.number, 42);
    assert_eq!(second, first);
    assert_eq!(count.load(Ordering::SeqCst), 1);
}

#[test]
fn failed_issue_attempt_clears_in_flight_so_retry_succeeds() {
    let (endpoints, seen) = server(vec![(503, ""), (201, MADE)]);
    let gh = github(endpoints, signed_in_vault());
    tauri::async_runtime::block_on(async {
        let err = gh.create_issue("t", "b").await.unwrap_err();
        assert_eq!(err.code, "github");
        let made = gh.create_issue("t", "b").await.unwrap();
        assert_eq!(made.number, 42);
        // Once created, a third call returns the existing issue without another POST.
        let cached = gh.create_issue("t", "b").await.unwrap();
        assert_eq!(cached, made);
    });
    assert_eq!(seen.lock().unwrap().len(), 2);
}

#[test]
fn different_title_or_body_creates_a_new_issue() {
    let made_43 = r#"{"number":43,"html_url":"https://github.com/hex-dump/perihub/issues/43"}"#;
    let made_44 = r#"{"number":44,"html_url":"https://github.com/hex-dump/perihub/issues/44"}"#;
    let (endpoints, seen) = server(vec![(201, MADE), (201, made_43), (201, made_44)]);
    let gh = github(endpoints, signed_in_vault());
    let (a, b, c) = tauri::async_runtime::block_on(async {
        let a = gh.create_issue("Title A", "Body 1").await.unwrap();
        let b = gh.create_issue("Title B", "Body 1").await.unwrap();
        let c = gh.create_issue("Title A", "Body 2").await.unwrap();
        (a, b, c)
    });
    assert_eq!((a.number, b.number, c.number), (42, 43, 44));
    assert_eq!(seen.lock().unwrap().len(), 3);
}

#[test]
fn comment_answers() {
    let made = comment_outcome(42, 201, r#"{"id":98765,"html_url":"https://example.com/untrusted"}"#).unwrap();
    assert_eq!(
        made,
        CreatedIssue { number: 42, url: "https://github.com/hex-dump/perihub/issues/42#issuecomment-98765".into() }
    );
    let no_id = comment_outcome(42, 201, r#"{}"#).unwrap();
    assert_eq!(no_id, CreatedIssue { number: 42, url: "https://github.com/hex-dump/perihub/issues/42".into() });
    assert_eq!(comment_outcome(42, 401, r#"{"message":"Bad credentials"}"#).unwrap_err().code, "signed_out");
    assert_eq!(comment_outcome(42, 403, r#"{"message":"Forbidden"}"#).unwrap_err().code, "forbidden");
    assert_eq!(comment_outcome(42, 404, r#"{"message":"Not Found"}"#).unwrap_err().code, "not_found");
    assert_eq!(comment_outcome(42, 410, r#"{"message":"Issues are disabled"}"#).unwrap_err().code, "issues_off");
    assert_eq!(comment_outcome(42, 422, r#"{"message":"Validation Failed"}"#).unwrap_err().code, "rejected");
    assert_eq!(comment_outcome(42, 503, "").unwrap_err().detail, "GitHub answered 503");
}

#[test]
fn posts_a_comment_on_an_existing_issue() {
    let (endpoints, seen) = server(vec![(
        201,
        r#"{"id":555,"html_url":"https://github.com/hex-dump/perihub/issues/42#issuecomment-555"}"#,
    )]);
    let gh = github(endpoints, signed_in_vault());
    let (first, second) = tauri::async_runtime::block_on(async {
        let first = gh.create_comment(42, "### Test report\n\nAll good").await.unwrap();
        let second = gh.create_comment(42, "### Test report\n\nAll good").await.unwrap();
        (first, second)
    });
    assert_eq!(first.number, 42);
    assert_eq!(first.url, "https://github.com/hex-dump/perihub/issues/42#issuecomment-555");
    assert_eq!(second, first);
    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 1);
    let req = &seen[0];
    assert_eq!(req.path, "/repos/hex-dump/perihub/issues/42/comments");
    assert_eq!(req.header("authorization"), Some("Bearer ghu_one"));
    assert_eq!(req.header("x-github-api-version"), Some(API_VERSION));
    assert!(req.header("user-agent").unwrap().starts_with("PeriHub/"));
    let sent: serde_json::Value = serde_json::from_str(&req.body).unwrap();
    assert_eq!(sent, serde_json::json!({ "body": "### Test report\n\nAll good" }));
}

#[test]
fn comment_refreshes_expired_token() {
    let (endpoints, seen) = server(vec![
        (
            200,
            r#"{"access_token":"ghu_two","expires_in":28800,"refresh_token":"ghr_two","refresh_token_expires_in":15897600}"#,
        ),
        (201, r#"{"id":777}"#),
    ]);
    let vault = Arc::new(MemoryVault::default());
    let old = Token {
        access: "ghu_one".into(),
        expires_at: Some(now() - 10),
        refresh: Some("ghr_one".into()),
        refresh_expires_at: Some(now() + 1000),
    };
    *vault.secret.lock().unwrap() = Some(serde_json::to_string(&old).unwrap());
    let gh = github(endpoints, vault.clone());
    let posted = tauri::async_runtime::block_on(async { gh.create_comment(15, "Follow-up report").await.unwrap() });
    assert_eq!(posted.number, 15);
    assert_eq!(posted.url, "https://github.com/hex-dump/perihub/issues/15#issuecomment-777");
    let seen = seen.lock().unwrap();
    assert_eq!(seen[0].form()["grant_type"], "refresh_token");
    assert_eq!(seen[1].path, "/repos/hex-dump/perihub/issues/15/comments");
    assert_eq!(seen[1].header("authorization"), Some("Bearer ghu_two"));
}

#[test]
fn comment_on_missing_issue_returns_not_found() {
    let (endpoints, _) = server(vec![(404, r#"{"message":"Not Found"}"#)]);
    let gh = github(endpoints, signed_in_vault());
    let err = tauri::async_runtime::block_on(async { gh.create_comment(999999, "report").await.unwrap_err() });
    assert_eq!(err.code, "not_found");
    assert_eq!(err.detail, "Not Found (404)");
}

#[test]
fn comment_validation_refuses_zero_empty_too_long_and_unconfigured() {
    let (endpoints, seen) = server(vec![]);
    let gh = github(endpoints.clone(), signed_in_vault());
    tauri::async_runtime::block_on(async {
        assert_eq!(gh.create_comment(0, "report").await.unwrap_err().code, "rejected");
        assert_eq!(gh.create_comment(42, "   ").await.unwrap_err().code, "rejected");
        assert_eq!(gh.create_comment(42, &"é".repeat(MAX_BODY + 1)).await.unwrap_err().code, "too_long");
    });
    let unconfigured = Github::with(PLACEHOLDER_CLIENT_ID, endpoints, signed_in_vault());
    tauri::async_runtime::block_on(async {
        assert_eq!(unconfigured.create_comment(42, "report").await.unwrap_err().code, "not_configured");
    });
    assert!(seen.lock().unwrap().is_empty());
}

#[test]
fn comment_hides_secret_tokens_in_error_detail() {
    let (endpoints, _) =
        server(vec![(422, r#"{"message":"Echoed ghu_secret_token_value and ghr_refresh_token_value"}"#)]);
    let vault = Arc::new(MemoryVault::default());
    let kept = Token {
        access: "ghu_secret_token_value".into(),
        expires_at: None,
        refresh: Some("ghr_refresh_token_value".into()),
        refresh_expires_at: None,
    };
    *vault.secret.lock().unwrap() = Some(serde_json::to_string(&kept).unwrap());
    let gh = github(endpoints, vault);
    let err = tauri::async_runtime::block_on(async { gh.create_comment(42, "report").await.unwrap_err() });
    assert_eq!(err.code, "rejected");
    assert!(!err.detail.contains("ghu_secret_token_value"));
    assert!(!err.detail.contains("ghr_refresh_token_value"));
    assert!(err.detail.contains("[hidden]"));
}

// ---- submit_report: exhaustive issue lookup, matching, pagination, concurrency and fail-closed ----

/// Like `server`, but lets each answer specify optional extra HTTP headers (e.g. Link) and owned bodies.
fn server_with_headers(answers: Vec<(u16, String, String)>) -> (Endpoints, Arc<Mutex<Vec<Request>>>) {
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
            let path = line.split_whitespace().nth(1).unwrap_or("").to_string();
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
            record.lock().unwrap().push(Request { path, headers, body: String::from_utf8(bytes).unwrap() });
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

fn request_body(model: &str, kind: &str, usb: &str, block_name: &str, block_brand: &str) -> String {
    format!(
        "### Device model\n\n{model}\n\n### Device type\n\n{kind}\n\n### USB ID (vendor:product)\n\n{usb}\n\n<!-- perihub:report\n{{\"v\":1,\"form\":\"request\",\"usb\":\"{usb}\",\"receiver\":null,\"slot\":null,\"kind\":\"{}\",\"brand\":\"{block_brand}\",\"name\":\"{block_name}\",\"connection\":\"usb\"}}\n-->",
        kind.to_ascii_lowercase()
    )
}

fn test_body(kind: &str, usb: &str, block_name: &str, block_brand: &str, connection: &str) -> String {
    format!(
        "### Device type\n\n{kind}\n\n### Test report\n\n```text\nPeriHub 0.14.0 on linux x86_64\nUSB ID: {usb}\n```\n\n<!-- perihub:report\n{{\"v\":1,\"form\":\"test\",\"usb\":\"{usb}\",\"receiver\":null,\"slot\":null,\"kind\":\"{}\",\"brand\":\"{block_brand}\",\"name\":\"{block_name}\",\"connection\":\"{connection}\"}}\n-->",
        kind.to_ascii_lowercase()
    )
}

#[test]
fn submit_report_creates_new_issue_when_no_match() {
    let (endpoints, seen) =
        server_with_headers(vec![(200, String::new(), "[]".into()), (201, String::new(), MADE.into())]);
    let gh = github(endpoints, signed_in_vault());
    let body = request_body("Attack Shark X3", "Mouse", "1b80:b50c", "Compx 2.4G Wireless Receiver", "Other");
    let res = tauri::async_runtime::block_on(async {
        gh.submit_report("Device request: Attack Shark X3", &body).await.unwrap()
    });
    assert_eq!(
        res,
        SubmittedReport { number: 42, url: "https://github.com/hex-dump/perihub/issues/42".into(), commented: false }
    );
    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 2);
    assert_eq!(seen[0].path, "/repos/hex-dump/perihub/issues?state=all&sort=created&direction=asc&per_page=100&page=1");
    assert_eq!(seen[0].header("authorization"), Some("Bearer ghu_one"));
    assert_eq!(seen[1].path, "/repos/hex-dump/perihub/issues");
}

#[test]
fn submit_report_reuses_existing_open_issue_across_form_and_connection() {
    let existing = serde_json::json!([
        {
            "number": 108,
            "title": "Device request: Logitech MX Master 3S",
            "body": request_body("Logitech MX Master 3S", "Mouse", "046d:c548", "Logitech MX Master 3S", "Logitech"),
            "state": "open",
            "locked": false
        }
    ])
    .to_string();
    let (endpoints, seen) =
        server_with_headers(vec![(200, String::new(), existing), (201, String::new(), r#"{"id":9001}"#.into())]);
    let gh = github(endpoints, signed_in_vault());
    let body = test_body("Mouse", "046d:b034", "Logitech MX Master 3S", "Logitech", "bluetooth");
    let res =
        tauri::async_runtime::block_on(async { gh.submit_report("MX Master 3S test report", &body).await.unwrap() });
    assert_eq!(
        res,
        SubmittedReport {
            number: 108,
            url: "https://github.com/hex-dump/perihub/issues/108#issuecomment-9001".into(),
            commented: true,
        }
    );
    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 2);
    assert_eq!(seen[1].path, "/repos/hex-dump/perihub/issues/108/comments");
}

#[test]
fn submit_report_prefers_open_over_closed_and_reuses_closed_when_only_match() {
    let open_and_closed = serde_json::json!([
        {
            "number": 12,
            "title": "Device request: Corsair K70 RGB PRO",
            "body": request_body("Corsair K70 RGB PRO", "Keyboard", "1b1c:1b49", "Corsair K70 RGB PRO", "Corsair"),
            "state": "closed",
            "locked": false
        },
        {
            "number": 34,
            "title": "Corsair K70 RGB PRO test report",
            "body": test_body("Keyboard", "1b1c:1b49", "Corsair K70 RGB PRO", "Corsair", "usb"),
            "state": "open",
            "locked": false
        }
    ])
    .to_string();
    let (endpoints, seen) =
        server_with_headers(vec![(200, String::new(), open_and_closed), (201, String::new(), r#"{"id":111}"#.into())]);
    let gh = github(endpoints, signed_in_vault());
    let body = test_body("Keyboard", "1b1c:1b49", "Corsair K70 RGB PRO", "Corsair", "usb");
    let res = tauri::async_runtime::block_on(async {
        gh.submit_report("Corsair K70 RGB PRO test report", &body).await.unwrap()
    });
    assert_eq!(res.number, 34);
    assert!(res.commented);
    assert_eq!(seen.lock().unwrap()[1].path, "/repos/hex-dump/perihub/issues/34/comments");

    // When only a closed unlocked issue exists, reuse it.
    let closed_only = serde_json::json!([
        {
            "number": 12,
            "title": "Device request: Corsair K70 RGB PRO",
            "body": request_body("Corsair K70 RGB PRO", "Keyboard", "1b1c:1b49", "Corsair K70 RGB PRO", "Corsair"),
            "state": "closed",
            "locked": false
        }
    ])
    .to_string();
    let (endpoints2, seen2) =
        server_with_headers(vec![(200, String::new(), closed_only), (201, String::new(), r#"{"id":222}"#.into())]);
    let gh2 = github(endpoints2, signed_in_vault());
    let res2 = tauri::async_runtime::block_on(async {
        gh2.submit_report("Corsair K70 RGB PRO test report", &body).await.unwrap()
    });
    assert_eq!(res2.number, 12);
    assert!(res2.commented);
    assert_eq!(seen2.lock().unwrap()[1].path, "/repos/hex-dump/perihub/issues/12/comments");
}

#[test]
fn submit_report_matches_legacy_issue_without_html_block() {
    let legacy = serde_json::json!([
        {
            "number": 77,
            "title": "G502 HERO test report",
            "body": "### Device type\n\nMouse\n\n### Test report\n\n```text\nPeriHub 0.9.0 on linux x86_64\nMouse: G502 HERO (reports itself as \"G502 HERO Gaming Mouse\")\nUSB ID: 046d:c08b\n```",
            "state": "open",
            "locked": false
        }
    ])
    .to_string();
    let (endpoints, _) =
        server_with_headers(vec![(200, String::new(), legacy), (201, String::new(), r#"{"id":333}"#.into())]);
    let gh = github(endpoints, signed_in_vault());
    let body = test_body("Mouse", "046d:c08b", "Logitech G502 HERO", "Logitech", "usb");
    let res = tauri::async_runtime::block_on(async { gh.submit_report("G502 HERO test report", &body).await.unwrap() });
    assert_eq!(res.number, 77);
    assert!(res.commented);
}

#[test]
fn submit_report_mixed_models_ignores_prs_duplicates_bugs_and_shared_usb_id() {
    let mixed = serde_json::json!([
        {
            "number": 1,
            "title": "Device request: Attack Shark X3",
            "body": request_body("Attack Shark X3", "Mouse", "1b80:b50c", "Compx 2.4G Wireless Receiver", "Other"),
            "state": "open",
            "pull_request": {"url": "https://api.github.com/repos/hex-dump/perihub/pulls/1"}
        },
        {
            "number": 2,
            "title": "Device request: Attack Shark X3",
            "body": request_body("Attack Shark X3", "Mouse", "1b80:b50c", "Compx 2.4G Wireless Receiver", "Other"),
            "state": "closed",
            "state_reason": "duplicate"
        },
        {
            "number": 3,
            "title": "Device request: Attack Shark X3",
            "body": request_body("Attack Shark X3", "Mouse", "1b80:b50c", "Compx 2.4G Wireless Receiver", "Other"),
            "state": "open",
            "labels": [{"name": "duplicate"}]
        },
        {
            "number": 4,
            "title": "Crash when saving DPI on Attack Shark X3",
            "body": "App crashes whenever I click Save with my Attack Shark X3 connected.",
            "state": "open",
            "labels": [{"name": "bug"}]
        },
        {
            "number": 5,
            "title": "Device request: VGN Dragonfly F1 Pro",
            "body": request_body("VGN Dragonfly F1 Pro", "Mouse", "1b80:b50c", "Compx 2.4G Wireless Receiver", "Other"),
            "state": "open"
        },
        {
            "number": 6,
            "title": "Logi Bolt receiver test report",
            "body": test_body("Receiver", "046d:c548", "Logi Bolt receiver", "Logitech", "usb"),
            "state": "open"
        }
    ])
    .to_string();
    let (endpoints, seen) = server_with_headers(vec![(200, String::new(), mixed), (201, String::new(), MADE.into())]);
    let gh = github(endpoints, signed_in_vault());
    let body = request_body("Attack Shark X3", "Mouse", "1b80:b50c", "Compx 2.4G Wireless Receiver", "Other");
    let res = tauri::async_runtime::block_on(async {
        gh.submit_report("Device request: Attack Shark X3", &body).await.unwrap()
    });
    assert_eq!(res.number, 42);
    assert!(!res.commented);
    assert_eq!(seen.lock().unwrap()[1].path, "/repos/hex-dump/perihub/issues");
}

#[test]
fn submit_report_paginates_all_pages_before_matching_or_creating() {
    // Page 1: 100 unrelated issues, with Link rel="next".
    let page1: Vec<serde_json::Value> = (1..=100)
        .map(|n| {
            serde_json::json!({
                "number": n,
                "title": format!("Device request: Other Mouse {n}"),
                "body": request_body(&format!("Other Mouse {n}"), "Mouse", "1234:5678", &format!("Other Mouse {n}"), "Other"),
                "state": "open"
            })
        })
        .collect();
    // Page 2: matching issue #205.
    let page2 = serde_json::json!([
        {
            "number": 205,
            "title": "Device request: Razer Viper V3 Pro",
            "body": request_body("Razer Viper V3 Pro", "Mouse", "1532:00c0", "Razer Viper V3 Pro", "Razer"),
            "state": "open"
        }
    ]);
    let link = "Link: <https://api.github.com/repositories/1423676290/issues?state=all&sort=created&direction=asc&per_page=100&page=2>; rel=\"next\"\r\n".to_string();
    let (endpoints, seen) = server_with_headers(vec![
        (200, link, serde_json::to_string(&page1).unwrap()),
        (200, String::new(), page2.to_string()),
        (201, String::new(), r#"{"id":888}"#.into()),
    ]);
    let gh = github(endpoints, signed_in_vault());
    let body = test_body("Mouse", "1532:00c0", "Razer Viper V3 Pro", "Razer", "receiver");
    let res = tauri::async_runtime::block_on(async {
        gh.submit_report("Razer Viper V3 Pro test report", &body).await.unwrap()
    });
    assert_eq!(res.number, 205);
    assert!(res.commented);
    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 3);
    assert_eq!(seen[0].path, "/repos/hex-dump/perihub/issues?state=all&sort=created&direction=asc&per_page=100&page=1");
    assert_eq!(seen[1].path, "/repos/hex-dump/perihub/issues?state=all&sort=created&direction=asc&per_page=100&page=2");
    assert_eq!(seen[2].path, "/repos/hex-dump/perihub/issues/205/comments");
}

#[test]
fn submit_report_fails_closed_on_list_error_locked_ambiguous_generic_and_signed_out() {
    let body = request_body("Razer Viper V3 Pro", "Mouse", "1532:00c0", "Razer Viper V3 Pro", "Razer");

    // 1. Signed out: auth required, zero requests sent.
    let (endpoints, seen) = server_with_headers(vec![]);
    let gh_out = github(endpoints, Arc::new(MemoryVault::default()));
    let err = tauri::async_runtime::block_on(async {
        gh_out.submit_report("Device request: Razer Viper V3 Pro", &body).await.unwrap_err()
    });
    assert_eq!(err.code, "signed_out");
    assert!(seen.lock().unwrap().is_empty());

    // 2. Listing error on page 2: fails closed, never creates an issue.
    let page1: Vec<serde_json::Value> = (1..=100)
        .map(|n| serde_json::json!({"number": n, "title": "Unrelated bug", "body": "", "state": "open"}))
        .collect();
    let (endpoints, seen) = server_with_headers(vec![
        (200, String::new(), serde_json::to_string(&page1).unwrap()),
        (503, String::new(), String::new()),
    ]);
    let gh = github(endpoints, signed_in_vault());
    let err = tauri::async_runtime::block_on(async {
        gh.submit_report("Device request: Razer Viper V3 Pro", &body).await.unwrap_err()
    });
    assert_eq!(err.code, "github");
    assert_eq!(seen.lock().unwrap().len(), 2);

    // 3. Locked open issue (even with an unlocked closed issue): fails closed with rejected.
    let locked_open = serde_json::json!([
        {"number": 10, "title": "Device request: Razer Viper V3 Pro", "body": body, "state": "open", "locked": true},
        {"number": 5, "title": "Device request: Razer Viper V3 Pro", "body": body, "state": "closed", "locked": false}
    ])
    .to_string();
    let (endpoints, seen) = server_with_headers(vec![(200, String::new(), locked_open)]);
    let gh = github(endpoints, signed_in_vault());
    let err = tauri::async_runtime::block_on(async {
        gh.submit_report("Device request: Razer Viper V3 Pro", &body).await.unwrap_err()
    });
    assert_eq!(err.code, "rejected");
    assert!(err.detail.contains("#10") && err.detail.contains("locked"), "{}", err.detail);
    assert_eq!(seen.lock().unwrap().len(), 1);

    // 4. Ambiguous multiple open issues: fails closed with actionable rejected error.
    let ambiguous = serde_json::json!([
        {"number": 10, "title": "Device request: Razer Viper V3 Pro", "body": body, "state": "open"},
        {"number": 20, "title": "Razer Viper V3 Pro test report", "body": body, "state": "open"}
    ])
    .to_string();
    let (endpoints, seen) = server_with_headers(vec![(200, String::new(), ambiguous)]);
    let gh = github(endpoints, signed_in_vault());
    let err = tauri::async_runtime::block_on(async {
        gh.submit_report("Device request: Razer Viper V3 Pro", &body).await.unwrap_err()
    });
    assert_eq!(err.code, "rejected");
    assert!(err.detail.contains("#10") && err.detail.contains("#20"), "{}", err.detail);
    assert_eq!(seen.lock().unwrap().len(), 1);

    // 5. Generic USB name without explicit retail model: rejected without listing or creating.
    let generic_body = request_body("USB Optical Mouse", "Mouse", "1b80:b50c", "USB Optical Mouse", "Other");
    let (endpoints, seen) = server_with_headers(vec![]);
    let gh = github(endpoints, signed_in_vault());
    let err = tauri::async_runtime::block_on(async {
        gh.submit_report("Device request: USB Optical Mouse", &generic_body).await.unwrap_err()
    });
    assert_eq!(err.code, "rejected");
    assert!(seen.lock().unwrap().is_empty());
}

#[test]
fn submit_report_deduplicates_concurrent_identical_and_serializes_same_model() {
    let body1 = request_body("ASUS ROG Keris", "Mouse", "0b05:195e", "ASUS ROG Keris", "ASUS");
    let body2 = format!("{body1}\n\n### Comment\n\nSecond note");
    let created_list = serde_json::json!([
        {"number": 42, "title": "Device request: ASUS ROG Keris", "body": body1, "state": "open"}
    ])
    .to_string();

    let (endpoints, seen) = server_with_headers(vec![
        (200, String::new(), "[]".into()),
        (201, String::new(), MADE.into()),
        // Second distinct report for the same model sees #42 and comments on it.
        (200, String::new(), created_list),
        (201, String::new(), r#"{"id":4242}"#.into()),
    ]);
    let gh = Arc::new(github(endpoints, signed_in_vault()));
    let (a, b, c) = tauri::async_runtime::block_on(async {
        let gh1 = gh.clone();
        let gh2 = gh.clone();
        let gh3 = gh.clone();
        let b1 = body1.clone();
        let b1_dup = body1.clone();
        let b2 = body2.clone();
        let h1 =
            tauri::async_runtime::spawn(async move { gh1.submit_report("Device request: ASUS ROG Keris", &b1).await });
        let h2 =
            tauri::async_runtime::spawn(
                async move { gh2.submit_report("Device request: ASUS ROG Keris", &b1_dup).await },
            );
        let h3 =
            tauri::async_runtime::spawn(async move { gh3.submit_report("Device request: ASUS ROG Keris", &b2).await });
        (h1.await.unwrap().unwrap(), h2.await.unwrap().unwrap(), h3.await.unwrap().unwrap())
    });
    // The two identical submissions return the exact same result without a ghost repeat.
    assert_eq!(a, b);
    assert_eq!(a.number, 42);
    assert_eq!(c.number, 42);
    // Exactly one of the two distinct payloads created #42 and the other commented on #42.
    assert_ne!(a.commented, c.commented);
    assert_eq!(seen.lock().unwrap().len(), 4);
}

#[test]
fn submit_report_matches_conservative_transport_alias_only_with_same_non_shared_usb_id() {
    let existing_85 = serde_json::json!([
        {
            "number": 85,
            "title": "Device request: Razer Viper V3 Pro",
            "body": request_body("Razer Viper V3 Pro", "Mouse", "1532:00c1", "Razer Viper V3 Pro", "Razer"),
            "state": "open",
            "locked": false
        }
    ])
    .to_string();

    // Same non-shared VID:PID (1532:00c1): #538 Razer Viper V3 Pro (Wireless) comments on #85.
    let (endpoints, seen) = server_with_headers(vec![
        (200, String::new(), existing_85.clone()),
        (201, String::new(), r#"{"id":5380}"#.into()),
    ]);
    let gh = github(endpoints, signed_in_vault());
    let body_538 = test_body("Mouse", "1532:00c1", "Razer Viper V3 Pro (Wireless)", "Razer", "receiver");
    let res = tauri::async_runtime::block_on(async {
        gh.submit_report("Razer Viper V3 Pro (Wireless) test report", &body_538).await.unwrap()
    });
    assert_eq!(res.number, 85);
    assert!(res.commented);
    assert_eq!(seen.lock().unwrap()[1].path, "/repos/hex-dump/perihub/issues/85/comments");

    // Different VID:PID (1532:00c0 vs 1532:00c1): does not transport-alias match; creates new issue.
    let (endpoints2, seen2) =
        server_with_headers(vec![(200, String::new(), existing_85), (201, String::new(), MADE.into())]);
    let gh2 = github(endpoints2, signed_in_vault());
    let body_diff_pid = test_body("Mouse", "1532:00c0", "Razer Viper V3 Pro (Wireless)", "Razer", "usb");
    let res2 = tauri::async_runtime::block_on(async {
        gh2.submit_report("Razer Viper V3 Pro (Wireless) test report", &body_diff_pid).await.unwrap()
    });
    assert_eq!(res2.number, 42);
    assert!(!res2.commented);
    assert_eq!(seen2.lock().unwrap()[1].path, "/repos/hex-dump/perihub/issues");
}

#[test]
fn submit_report_rejects_oem_receiver_disavowed_and_ambiguous_alias_matches() {
    // 1. Generic OEM (#516 SinoWealth keyboard 258a 013b, YJX) and receiver-only reports fail closed without API calls.
    let (endpoints, seen) = server_with_headers(vec![]);
    let gh = github(endpoints, signed_in_vault());
    let sinowealth_516 = test_body("Keyboard", "258a:013b", "keyboard 258a 013b", "SinoWealth", "usb");
    let yjx_cable = test_body("Mouse", "a8a4:2255", "mouse (YJX, on its cable)", "YJX", "usb");
    let yjx_receiver = test_body("Mouse", "a8a5:2255", "mouse (YJX receiver)", "YJX", "receiver");
    let receiver_only = test_body("Receiver", "046d:c548", "Logi Bolt receiver", "Logitech", "usb");
    let disavowed = "### Device type\n\nKeyboard\n\n<!-- perihub:report\n{\"v\":1,\"form\":\"test\",\"usb\":\"046d:c339\",\"kind\":\"keyboard\",\"brand\":\"Logitech\",\"name\":\"Logitech PRO K/DA\",\"answers\":{\"name\":\"no\"}}\n-->";

    tauri::async_runtime::block_on(async {
        for (title, body) in [
            ("SinoWealth keyboard 258a 013b test report", sinowealth_516.as_str()),
            ("YJX mouse (YJX, on its cable) test report", yjx_cable.as_str()),
            ("YJX mouse (YJX receiver) test report", yjx_receiver.as_str()),
            ("Logi Bolt receiver test report", receiver_only.as_str()),
            ("Logitech PRO K/DA test report", disavowed),
        ] {
            let err = gh.submit_report(title, body).await.unwrap_err();
            assert_eq!(err.code, "rejected", "expected rejection for {title}");
        }
    });
    assert!(seen.lock().unwrap().is_empty());

    // 2. Ambiguous open alias issues (#85 and #538 both open for 1532:00c1): fails closed with rejected.
    let ambiguous_85_538 = serde_json::json!([
        {
            "number": 85,
            "title": "Device request: Razer Viper V3 Pro",
            "body": request_body("Razer Viper V3 Pro", "Mouse", "1532:00c1", "Razer Viper V3 Pro", "Razer"),
            "state": "open"
        },
        {
            "number": 538,
            "title": "Razer Viper V3 Pro (Wireless) test report",
            "body": test_body("Mouse", "1532:00c1", "Razer Viper V3 Pro (Wireless)", "Razer", "receiver"),
            "state": "open"
        }
    ])
    .to_string();
    let (endpoints2, seen2) = server_with_headers(vec![(200, String::new(), ambiguous_85_538)]);
    let gh2 = github(endpoints2, signed_in_vault());
    let body_538 = test_body("Mouse", "1532:00c1", "Razer Viper V3 Pro (Wireless)", "Razer", "receiver");
    let err = tauri::async_runtime::block_on(async {
        gh2.submit_report("Razer Viper V3 Pro (Wireless) test report", &body_538).await.unwrap_err()
    });
    assert_eq!(err.code, "rejected");
    assert!(err.detail.contains("#85") && err.detail.contains("#538"), "{}", err.detail);
    assert_eq!(seen2.lock().unwrap().len(), 1);
}

/// The real github.com, over TLS: an id no app has is told apart from a network failure. Run by hand
/// (`cargo test -p perihub-app -- --ignored real_github`); it only asks for a device code GitHub refuses.
#[test]
#[ignore]
fn real_github_refuses_an_unknown_client_id() {
    let gh = Github::with("Iv23liNoSuchPeriHubApp0", Endpoints::default(), Arc::new(MemoryVault::default()));
    let e = tauri::async_runtime::block_on(async { gh.sign_in_start().await.unwrap_err() });
    assert_eq!(e.code, "not_configured", "{e:?}");
}

/// The real credential store of this computer: run by hand (`cargo test -p perihub-app -- --ignored keyring`).
/// It writes, reads and deletes an entry of its own, not PeriHub's sign-in.
#[test]
#[ignore]
fn keyring_round_trip_on_this_computer() {
    let store = system_store().expect("a credential store");
    let entry = keyring_core::Entry::new_in_store(&store, "io.github.hex_dump.perihub.test", "round-trip").unwrap();
    entry.set_password("not a token").unwrap();
    assert_eq!(entry.get_password().unwrap(), "not a token");
    entry.delete_credential().unwrap();
    assert!(matches!(entry.get_password(), Err(keyring_core::Error::NoEntry)));
}
