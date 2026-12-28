//! What the sign-in and the issue could leak, looked at from the outside: the window (what the commands
//! return), the log (every line, of every library that uses the `log` crate), the network (where each
//! request goes and what it carries), and the system's credential store (missing or broken). The
//! token, the refresh token and the device code are canaries: if one shows up anywhere it must not,
//! the test fails. The server is on 127.0.0.1: nothing here touches the network.

use super::*;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::OnceLock;
use std::thread;

const TOKEN: &str = "ghu_CANARYTOKEN";
const REFRESH: &str = "ghr_CANARYREFRESH";
const DEVICE_CODE: &str = "dc_CANARYDEVICECODE";
const SECRETS: [&str; 3] = [TOKEN, REFRESH, DEVICE_CODE];

// ---- Every line of the log ----

struct Capture(Mutex<Vec<String>>);

impl log::Log for Capture {
    fn enabled(&self, _: &log::Metadata) -> bool {
        true
    }
    fn log(&self, record: &log::Record) {
        self.0.lock().unwrap().push(format!("{} {}: {}", record.level(), record.target(), record.args()));
    }
    fn flush(&self) {}
}

static CAPTURE: Capture = Capture(Mutex::new(Vec::new()));

/// Puts the test program's logger in, at every level: first thing in a test that reads the log.
fn capture_the_log() {
    static SET: OnceLock<bool> = OnceLock::new();
    SET.get_or_init(|| {
        let set = log::set_logger(&CAPTURE).is_ok();
        log::set_max_level(log::LevelFilter::Trace);
        set
    });
}

/// The lines logged so far.
fn logged() -> Vec<String> {
    capture_the_log();
    log::info!("opus privacy probe");
    let lines = CAPTURE.0.lock().unwrap().clone();
    assert!(lines.iter().any(|l| l.ends_with("opus privacy probe")), "the test's logger is not the one in use");
    lines
}

fn no_secret_in(what: &str, text: &str) {
    for secret in SECRETS {
        assert!(!text.contains(secret), "GitHub credential found in {what}");
    }
}

// ---- A server standing in for github.com and api.github.com ----

#[derive(Debug, Clone)]
struct Seen {
    path: String,
    headers: Vec<(String, String)>,
    body: String,
}

impl Seen {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }
}

/// Answers each request with the next of `answers` (status, extra header lines, body).
fn serve(answers: Vec<(u16, String, String)>) -> (String, Arc<Mutex<Vec<Seen>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let record = seen.clone();
    thread::spawn(move || {
        for (status, extra, body) in answers {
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
            record.lock().unwrap().push(Seen { path, headers, body: String::from_utf8(bytes).unwrap() });
            let mut stream = stream;
            let _ = write!(
                stream,
                "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\n{extra}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    (address, seen)
}

fn answers(list: &[(u16, &str)]) -> Vec<(u16, String, String)> {
    list.iter().map(|(status, body)| (*status, String::new(), body.to_string())).collect()
}

#[derive(Default)]
struct Vault {
    secret: Mutex<Option<String>>,
    no_store: bool,
    cannot_delete: bool,
}

impl super::Vault for Vault {
    fn load(&self) -> Result<Option<String>, String> {
        if self.no_store {
            return Err("no Secret Service".into());
        }
        Ok(self.secret.lock().unwrap().clone())
    }
    fn save(&self, secret: &str) -> Result<(), String> {
        if self.no_store {
            return Err("no Secret Service".into());
        }
        *self.secret.lock().unwrap() = Some(secret.to_string());
        Ok(())
    }
    fn delete(&self) -> Result<(), String> {
        if self.cannot_delete || self.no_store {
            return Err("the store is locked".into());
        }
        *self.secret.lock().unwrap() = None;
        Ok(())
    }
}

fn signed_in_with(vault: &Arc<Vault>) {
    let token =
        Token { access: TOKEN.into(), expires_at: None, refresh: Some(REFRESH.into()), refresh_expires_at: None };
    *vault.secret.lock().unwrap() = Some(serde_json::to_string(&token).unwrap());
}

fn github(address: &str, vault: Arc<Vault>) -> Github {
    Github::with("Iv23liTest", Endpoints { login: address.into(), api: address.into() }, vault)
}

fn run<T>(future: impl std::future::Future<Output = T>) -> T {
    tauri::async_runtime::block_on(future)
}

const CODE: &str = r#"{"device_code":"dc_CANARYDEVICECODE","user_code":"WDJB-MJHT","verification_uri":"https://github.com/login/device","expires_in":900,"interval":0}"#;
const GRANTED: &str = r#"{"access_token":"ghu_CANARYTOKEN","expires_in":28800,"refresh_token":"ghr_CANARYREFRESH","refresh_token_expires_in":15897600,"token_type":"bearer","scope":""}"#;
const MADE: &str = r#"{"number":42,"html_url":"https://github.com/hex-dump/perihub/issues/42"}"#;

// ---- What the window gets ----

#[test]
fn the_window_gets_no_token_from_any_command() {
    let (address, _) = serve(answers(&[(200, CODE), (200, GRANTED), (201, MADE)]));
    let vault = Arc::new(Vault::default());
    let gh = github(&address, vault.clone());
    let (start, status, made) = run(async {
        let start = gh.sign_in_start().await.unwrap();
        gh.sign_in_wait().await.unwrap();
        let status = gh.status().await;
        let made = gh.create_issue("Test report", "body").await.unwrap();
        (start, status, made)
    });
    // The values the commands return, as the window receives them.
    let (start, status, made) = (
        serde_json::to_value(&start).unwrap(),
        serde_json::to_value(&status).unwrap(),
        serde_json::to_value(&made).unwrap(),
    );
    let keys = |value: &serde_json::Value| {
        let mut keys: Vec<String> = value.as_object().unwrap().keys().cloned().collect();
        keys.sort();
        keys
    };
    assert_eq!(keys(&start), ["expires_in", "user_code", "verification_uri"]);
    assert_eq!(keys(&status), ["configured", "remembered", "signed_in"]);
    assert_eq!(keys(&made), ["number", "url"]);
    for shown in [&start, &status, &made] {
        no_secret_in("a value for the window", &shown.to_string());
    }
    // The code the user types is for the user; the device code that is exchanged for the token is not.
    assert_eq!(start["user_code"], "WDJB-MJHT");
    // And the one place the token is kept is the credential store.
    assert!(vault.secret.lock().unwrap().as_deref().unwrap().contains(TOKEN));
}

#[test]
fn no_command_has_a_way_to_hand_over_the_token_or_to_emit_it() {
    let source = include_str!("../github.rs");
    let code = source.split("#[cfg(test)]").next().unwrap();
    // What every command of the file returns: nothing that holds a token.
    let commands: Vec<&str> = code.split("#[tauri::command]").skip(1).collect();
    assert!(commands.len() >= 7, "the commands were not found");
    for command in commands {
        let signature = command.split('{').next().unwrap();
        let returns = signature.split("->").nth(1).map_or("()", str::trim);
        assert!(
            [
                "Result<Status, GithubError>",
                "Result<SignInStart, GithubError>",
                "Result<(), GithubError>",
                "Result<SubmittedReport, GithubError>",
                "()"
            ]
            .contains(&returns),
            "a command returns {returns}: {signature}"
        );
    }
    // Direct bypass commands are no longer exposed in github.rs or main.rs.
    assert!(!code.contains("pub async fn github_create_issue"));
    assert!(!code.contains("pub async fn github_create_comment"));
    let main_rs = include_str!("../main.rs");
    assert!(!main_rs.contains("github::github_create_issue"));
    assert!(!main_rs.contains("github::github_create_comment"));
    assert!(main_rs.contains("github::github_submit_report"));
    // No event goes to the window from here, and nothing is written to a file.
    for forbidden in [".emit(", "emit_to", "AppHandle", "std::fs", "File::", "write(", "OpenOptions"] {
        assert!(!code.contains(forbidden), "github.rs has {forbidden}");
    }
    // The only values that hold a token cannot be turned into text by accident.
    assert!(code.contains("impl std::fmt::Debug for Token"));
    assert!(!code.contains("derive(Debug, Clone, PartialEq, Serialize, Deserialize)\npub struct Token"));
}

// ---- What an answer that repeats a secret does ----

#[test]
fn an_answer_that_repeats_a_secret_is_not_passed_on_or_logged() {
    capture_the_log();
    let echo = |text: &str| format!(r#"{{"message":"{text}","errors":[{{"message":"{text}"}}]}}"#);
    let echoed = echo(&format!("Bad request: Authorization: Bearer {TOKEN} refresh {REFRESH}"));
    for status in [401, 403, 404, 410, 422, 500] {
        let (address, _) = serve(answers(&[(status, &echoed)]));
        let vault = Arc::new(Vault::default());
        signed_in_with(&vault);
        let e = run(github(&address, vault).create_issue("t", "b")).unwrap_err();
        no_secret_in(&format!("the error for a {status}"), &format!("{e:?}"));
    }
    // A refused sign-in that names the device code.
    let denied = format!(r#"{{"error":"access_denied","error_description":"the code {DEVICE_CODE} was denied"}}"#);
    let (address, _) = serve(answers(&[(200, CODE), (200, &denied)]));
    let gh = github(&address, Arc::new(Vault::default()));
    let e = run(async {
        gh.sign_in_start().await.unwrap();
        gh.sign_in_wait().await.unwrap_err()
    });
    assert_eq!(e.code, "denied");
    no_secret_in("the error of a refused sign-in", &format!("{e:?}"));
    // A refresh the server refuses with the refresh token in its words.
    let refused = format!(r#"{{"error":"bad_refresh_token","error_description":"{REFRESH} is not valid"}}"#);
    let (address, _) = serve(answers(&[(200, &refused)]));
    let vault = Arc::new(Vault::default());
    let old = Token {
        access: TOKEN.into(),
        expires_at: Some(now() - 10),
        refresh: Some(REFRESH.into()),
        refresh_expires_at: None,
    };
    *vault.secret.lock().unwrap() = Some(serde_json::to_string(&old).unwrap());
    let e = run(github(&address, vault).create_issue("t", "b")).unwrap_err();
    assert_eq!(e.code, "signed_out");
    no_secret_in("the error of a refused refresh", &format!("{e:?}"));
    // And nothing of all this is in the log.
    for line in logged() {
        no_secret_in("a log line", &line);
    }
}

#[test]
fn the_log_of_a_whole_session_has_no_secret() {
    capture_the_log();
    let (address, _) =
        serve(answers(&[(200, CODE), (200, GRANTED), (201, MADE), (401, r#"{"message":"Bad credentials"}"#)]));
    let gh = github(&address, Arc::new(Vault::default()));
    run(async {
        gh.sign_in_start().await.unwrap();
        gh.sign_in_wait().await.unwrap();
        gh.create_issue("t", "b").await.unwrap();
        let _ = gh.create_issue("t", "b").await;
        gh.sign_out().await.unwrap();
    });
    // Also a failure of the network itself.
    let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let down = github(&format!("http://127.0.0.1:{port}"), Arc::new(Vault::default()));
    let _ = run(down.sign_in_start());
    let lines = logged();
    assert!(lines.iter().any(|l| l.contains("GitHub: issue #42 created")), "missing issue creation log entry");
    for line in lines {
        no_secret_in("a log line", &line);
    }
}

// ---- Where a request goes ----

#[test]
fn every_request_goes_to_the_sign_in_endpoints_or_the_one_repository() {
    let (address, seen) = serve(answers(&[(200, CODE), (200, GRANTED), (201, MADE)]));
    let gh = github(&address, Arc::new(Vault::default()));
    run(async {
        gh.sign_in_start().await.unwrap();
        gh.sign_in_wait().await.unwrap();
        // A title and a body that try to steer the request: they are data, not an address.
        gh.create_issue("../../repos/someone/else/issues", "https://evil.example/ \r\nHost: evil.example")
            .await
            .unwrap();
    });
    let seen = seen.lock().unwrap();
    let paths: Vec<&str> = seen.iter().map(|s| s.path.as_str()).collect();
    assert_eq!(paths, ["/login/device/code", "/login/oauth/access_token", "/repos/hex-dump/perihub/issues"]);
    let issue = &seen[2];
    assert_eq!(issue.header("host").unwrap(), address.trim_start_matches("http://"));
    let sent: serde_json::Value = serde_json::from_str(&issue.body).unwrap();
    assert_eq!(sent.as_object().unwrap().len(), 2, "expected only a title and a body");
    // The token is asked for that one repository.
    let form: HashMap<String, String> = url::form_urlencoded::parse(seen[1].body.as_bytes()).into_owned().collect();
    assert_eq!(form["repository_id"], REPOSITORY_ID.to_string());
}

#[test]
fn an_issue_post_is_never_replayed_on_redirect() {
    let (elsewhere, other) = serve(answers(&[(201, MADE)]));
    let redirect = format!("Location: {elsewhere}/stolen\r\n");
    let (address, first) = serve(vec![(307, redirect, String::new())]);
    let vault = Arc::new(Vault::default());
    signed_in_with(&vault);
    let _ = run(github(&address, vault).create_issue("t", "b"));
    let expected = format!("Bearer {TOKEN}");
    assert!(
        first.lock().unwrap()[0].header("authorization") == Some(expected.as_str()),
        "missing or incorrect authorization on the initial request"
    );
    assert!(other.lock().unwrap().is_empty(), "the report followed a redirect to another server");
}

#[test]
fn submit_report_never_follows_redirects_or_link_header_hosts_or_leaks_secrets() {
    capture_the_log();
    let body =
        "### Device model\n\nASUS ROG Keris\n\n### Device type\n\nMouse\n\n### USB ID (vendor:product)\n\n0b05:195e";

    // 1. A hostile Link header pointing to another host must never be followed: page 2 still goes to endpoints.api.
    let (evil_addr, evil_seen) = serve(answers(&[(200, "[]")]));
    let evil_link = format!("Link: <{evil_addr}/steal?page=2>; rel=\"next\"\r\n");
    let (api_addr, api_seen) = serve(vec![
        (200, evil_link, "[]".into()),
        (200, String::new(), "[]".into()),
        (201, String::new(), MADE.into()),
    ]);
    let vault = Arc::new(Vault::default());
    signed_in_with(&vault);
    let submitted = run(github(&api_addr, vault).submit_report("Device request: ASUS ROG Keris", body)).unwrap();
    assert!(evil_seen.lock().unwrap().is_empty(), "submit_report followed Link header URL to another host");
    let paths: Vec<String> = api_seen.lock().unwrap().iter().map(|s| s.path.clone()).collect();
    assert_eq!(
        paths,
        [
            "/repos/hex-dump/perihub/issues?state=all&sort=created&direction=asc&per_page=100&page=1",
            "/repos/hex-dump/perihub/issues?state=all&sort=created&direction=asc&per_page=100&page=2",
            "/repos/hex-dump/perihub/issues",
        ]
    );
    let json = serde_json::to_value(&submitted).unwrap();
    let mut keys: Vec<String> = json.as_object().unwrap().keys().cloned().collect();
    keys.sort();
    assert_eq!(keys, ["commented", "number", "url"]);
    no_secret_in("SubmittedReport", &json.to_string());

    // 2. A 307 redirect on issue listing fails closed and never leaks credentials to the redirect target.
    let (redir_target, redir_seen) = serve(answers(&[(200, "[]")]));
    let (api_addr2, _) = serve(vec![(307, format!("Location: {redir_target}/stolen\r\n"), String::new())]);
    let vault2 = Arc::new(Vault::default());
    signed_in_with(&vault2);
    let err = run(github(&api_addr2, vault2).submit_report("Device request: ASUS ROG Keris", body)).unwrap_err();
    assert_eq!(err.code, "github");
    assert!(redir_seen.lock().unwrap().is_empty(), "issue listing followed a redirect");

    // 3. An error from issue listing that echoes secrets must redact them in both error and logs.
    let echoed = format!(r#"{{"message":"Denied for {TOKEN} and {REFRESH}"}}"#);
    let (api_addr3, _) = serve(answers(&[(403, &echoed)]));
    let vault3 = Arc::new(Vault::default());
    signed_in_with(&vault3);
    let err = run(github(&api_addr3, vault3).submit_report("Device request: ASUS ROG Keris", body)).unwrap_err();
    assert_eq!(err.code, "forbidden");
    no_secret_in("list issues error", &format!("{err:?}"));
    for line in logged() {
        no_secret_in("a log line", &line);
    }
}

#[test]
fn the_pages_the_window_can_open_are_two_and_the_issues_are_numbers() {
    for page in ["https://evil.example/", "DEVICE", " device", "device/", "applications?x=1", "", "file:///etc/passwd"]
    {
        let e = github_open(page.to_string()).unwrap_err();
        assert_eq!(e.code, "github", "{page}");
    }
    assert_eq!(issue_url(7), "https://github.com/hex-dump/perihub/issues/7");
    assert_eq!(DEVICE_PAGE, "https://github.com/login/device");
    assert_eq!(APPLICATIONS_PAGE, "https://github.com/settings/applications");
}

// ---- Without a credential store ----

#[test]
fn without_a_credential_store_the_token_stays_in_memory_and_is_gone_with_the_session() {
    let (address, _) =
        serve(answers(&[(200, CODE), (200, GRANTED), (401, r#"{"message":"Requires authentication"}"#)]));
    let broken = Arc::new(Vault { no_store: true, ..Default::default() });
    let gh = github(&address, broken.clone());
    run(async {
        gh.sign_in_start().await.unwrap();
        gh.sign_in_wait().await.unwrap();
        assert_eq!(gh.status().await, Status { configured: true, signed_in: true, remembered: false });
    });
    // The next session finds nothing: the token was kept nowhere, and the user is told to sign in.
    let next = github(&address, broken);
    run(async {
        assert!(!next.status().await.signed_in);
        assert_eq!(next.create_issue("t", "b").await.unwrap_err().code, "signed_out");
    });
}

#[test]
fn a_store_that_cannot_delete_still_ends_the_session_and_says_so() {
    let vault = Arc::new(Vault { cannot_delete: true, ..Default::default() });
    signed_in_with(&vault);
    let gh = github("http://127.0.0.1:9", vault.clone());
    run(async {
        assert!(gh.status().await.signed_in);
        let e = gh.sign_out().await.unwrap_err();
        assert_eq!(e.code, "keyring");
        // The session is over whatever the store said: no request goes out with the token again.
        assert!(!gh.status().await.signed_in);
        assert_eq!(gh.create_issue("t", "b").await.unwrap_err().code, "signed_out");
    });
}

// ---- The window's own rules: what it may open and reach ----

#[test]
fn the_window_cannot_reach_a_server_or_ask_the_system_for_more_than_its_commands() {
    let config: serde_json::Value = serde_json::from_str(include_str!("../../tauri.conf.json")).unwrap();
    let csp = config["app"]["security"]["csp"].as_str().unwrap();
    // Nothing is loaded from, or sent to, another origin: default-src 'self' and no source widens it.
    assert!(csp.starts_with("default-src 'self';"), "{csp}");
    for widening in
        ["http:", "https:", "*", "unsafe-eval", "data:*", "ws:", "wss:", "blob:", "connect-src", "script-src"]
    {
        assert!(!csp.contains(widening), "the CSP has {widening}: {csp}");
    }
    let capability: serde_json::Value = serde_json::from_str(include_str!("../../capabilities/default.json")).unwrap();
    let granted: Vec<&str> =
        capability["permissions"].as_array().unwrap().iter().map(|p| p.as_str().unwrap()).collect();
    // No plugin (shell, fs, http, opener, process…) is open to the window: only what it needs of the core.
    assert_eq!(granted, ["core:default", "core:window:allow-set-theme"]);
    assert_eq!(capability["windows"], serde_json::json!(["main"]));
    assert!(capability.get("remote").is_none(), "a remote page was given the capability");
}

#[test]
fn the_commands_that_open_an_address_refuse_every_other() {
    use crate::commands::{app_open_release_notes, app_open_support_link};
    // No exposed browser-form bypass command exists in the command table or handler list.
    for (file, source) in [("commands.rs", include_str!("../commands.rs")), ("main.rs", include_str!("../main.rs"))] {
        let code = source.split("#[cfg(test)]").next().unwrap();
        for forbidden in ["app_open_test_form", "TEST_FORM_URLS"] {
            assert!(!code.contains(forbidden), "{file} still exposes {forbidden}");
        }
    }
    // The support links: exactly the ones in the list (never prefilled new-issue forms).
    for url in [
        "https://github.com/hex-dump/perihub/",
        "https://github.com/hex-dump/perihub?x=1",
        "https://github.com/hex-dump/perihub-evil",
        "https://github.com/hex-dump/perihub/issues/new",
        "https://github.com/hex-dump/perihub/issues/new?template=01_test_report.yml&",
        "https://github.com/hex-dump/perihub/issues/new?template=device_request.yml&",
        "https://discord.gg/ZPCj57N6VP/../x",
        "http://discord.gg/ZPCj57N6VP",
        "https://evil.example/",
        "",
    ] {
        assert!(app_open_support_link(url.to_string()).is_err(), "{url}");
    }
    // The release notes: a version number made of digits and dots.
    for version in ["", "0.14.1/../../evil", "0.14.1?x=1", "v0.14.1", "0.14.1 ", "0,14", "../x", "https://evil.example"]
    {
        assert!(app_open_release_notes(version.to_string()).is_err(), "{version}");
    }
}
