//! Sending a test report or a device request to GitHub from the app, as the user, with one click.
//!
//! PeriHub signs in through a GitHub App (not an OAuth App) with the device flow: GitHub gives a short
//! code, the user types it on github.com/login/device, and PeriHub gets a user access token. The app is
//! installed only on hex-dump/perihub with "Issues: read and write" (and the "Metadata: read" every app
//! has), so the token can do no more than open issues there, as the user (docs/github-app.md). PeriHub asks
//! for the token restricted to that one repository as well (`repository_id`).
//!
//! Facts from GitHub's documentation, checked on 2026-12-12:
//! - "Generating a user access token for a GitHub App", device flow: POST /login/device/code with
//!   `client_id`, then POST /login/oauth/access_token with `client_id`, `device_code` and `grant_type`
//!   `urn:ietf:params:oauth:grant-type:device_code`, no client secret. Errors: authorization_pending,
//!   slow_down ("5 extra seconds are added to the minimum interval", and the answer carries the new one),
//!   expired_token, unsupported_grant_type, incorrect_client_credentials, incorrect_device_code,
//!   access_denied, device_flow_disabled. The token expires after 8 hours (`expires_in` 28800) and comes
//!   with a refresh token valid 6 months, unless the app turned expiry off.
//! - "Refreshing user access tokens": `client_secret` is "Required unless the user access token was
//!   generated using the device flow", so PeriHub refreshes without one; a refused refresh
//!   (`bad_refresh_token`) means signing in again.
//! - "Create an issue" (REST): 201 created, 403 forbidden, 404, 410 "issues are disabled", 422 validation
//!   failed or spammed, 503; labels and assignees "are silently dropped" without push access, so none
//!   are sent (the triage bot labels the issue).
//!
//! Seen on github.com on 2026-12-12 (curl): an unknown `client_id` gets 404 `{"error":"Not Found"}` from
//! both endpoints; the errors of the token endpoint come with status 200; `slow_down` answered
//! `"interval":10`, then 15.
//!
//! The token is kept in the system's credential store (Secret Service on Linux, Credential Manager on
//! Windows), never in a file, a log line or a report. When that store cannot be reached the token lives in
//! memory for this session only. It never reaches the window: the window only learns whether there is one.

use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::State;

mod daily;
mod index;
mod matching;

/// Bundled deterministic candidate lookup index used in production to avoid downloading all issues.
const BUNDLED_INDEX: &str = include_str!("github/index.json");

/// Written in its place until the maintainer registers the GitHub App (docs/github-app.md): with it,
/// PeriHub offers only the forms, as before. A build can also take the id from PERIHUB_GITHUB_CLIENT_ID.
const PLACEHOLDER_CLIENT_ID: &str = "REPLACE_WITH_THE_GITHUB_APP_CLIENT_ID";

/// The client id of PeriHub's GitHub App ("Iv23li…", shown on the app's settings page). It is public: the
/// device flow needs no client secret, and none is in PeriHub.
pub const CLIENT_ID: &str = match option_env!("PERIHUB_GITHUB_CLIENT_ID") {
    Some(id) => id,
    None => "Iv23li1VCTftyK8zF9Vj",
};

/// The repository the issues go to.
const REPOSITORY: &str = "hex-dump/perihub";
/// Its id (`gh api repos/hex-dump/perihub --jq .id`, 2026-12-12): the token is asked for that repository only.
const REPOSITORY_ID: u64 = 1_423_676_290;
/// The page where the user types the code. Opened from this constant, not from GitHub's answer.
const DEVICE_PAGE: &str = "https://github.com/login/device";
/// Where a user sees and revokes the apps they authorized.
const APPLICATIONS_PAGE: &str = "https://github.com/settings/applications";
const API_VERSION: &str = "2026-03-10";
const DEVICE_GRANT: &str = "urn:ietf:params:oauth:grant-type:device_code";
/// GitHub's limit for the body of an issue, in characters.
pub const MAX_BODY: usize = 65_536;
/// The hardcoded GitHub REST API origin (used to gate production-only daily index refresh).
const GITHUB_API: &str = "https://api.github.com";
/// Maximum number of concurrent individual issue GETs when verifying multiple candidates.
const MAX_CONCURRENT_CANDIDATE_GETS: usize = 4;
/// Maximum issues requested per page from GitHub's REST API.
const ISSUES_PER_PAGE: usize = 100;
/// Safety cap on paginated issue listing so a misbehaving server cannot loop forever.
const MAX_ISSUE_PAGES: usize = 100;
/// A token this close to its end is refreshed first.
const EXPIRY_MARGIN: u64 = 60;
/// Network failures in a row, while waiting for the user, before giving up.
const TRANSIENT_LIMIT: u32 = 3;
/// Where the sign-in is kept in the system's credential store.
const VAULT_SERVICE: &str = "io.github.hex_dump.perihub";
const VAULT_ACCOUNT: &str = "github";

/// An error for the window: a code it words in the user's language, and what GitHub or the system said
/// (never a token).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GithubError {
    pub code: &'static str,
    pub detail: String,
}

impl GithubError {
    fn new(code: &'static str, detail: impl Into<String>) -> Self {
        GithubError { code, detail: detail.into() }
    }
    fn not_configured(detail: impl Into<String>) -> Self {
        Self::new("not_configured", detail)
    }
    fn network(detail: impl Into<String>) -> Self {
        Self::new("network", detail)
    }
    fn signed_out(detail: impl Into<String>) -> Self {
        Self::new("signed_out", detail)
    }
    fn github(detail: impl Into<String>) -> Self {
        Self::new("github", detail)
    }
    /// The error without any of `secrets` in what it says: an answer that repeats one (a proxy that echoes
    /// the request, a server that quotes the code it refused) must not take it to the window or the log.
    fn without(mut self, secrets: &[&str]) -> Self {
        for secret in secrets.iter().filter(|s| s.len() >= 8) {
            self.detail = self.detail.replace(secret, "[hidden]");
        }
        self
    }
}

/// GitHub's address for the sign-in and for the API: other ones only in tests.
#[derive(Clone)]
pub struct Endpoints {
    pub login: String,
    pub api: String,
}

impl Default for Endpoints {
    fn default() -> Self {
        Endpoints { login: "https://github.com".into(), api: GITHUB_API.into() }
    }
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// A user access token, with what renews it. Its Debug output hides both tokens.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Token {
    access: String,
    /// Unix seconds; None for a token that does not expire.
    expires_at: Option<u64>,
    refresh: Option<String>,
    refresh_expires_at: Option<u64>,
}

impl std::fmt::Debug for Token {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Token")
            .field("access", &"[hidden]")
            .field("expires_at", &self.expires_at)
            .field("refresh", &self.refresh.as_ref().map(|_| "[hidden]"))
            .field("refresh_expires_at", &self.refresh_expires_at)
            .finish()
    }
}

impl Token {
    fn usable(&self, now: u64) -> bool {
        self.expires_at.is_none_or(|end| now + EXPIRY_MARGIN < end)
    }
    fn renewable(&self, now: u64) -> bool {
        self.refresh.is_some() && self.refresh_expires_at.is_none_or(|end| now + EXPIRY_MARGIN < end)
    }
}

/// The answer of the token endpoint, for a device code or a refresh.
#[derive(Deserialize, Default)]
struct TokenAnswer {
    access_token: Option<String>,
    expires_in: Option<u64>,
    refresh_token: Option<String>,
    refresh_token_expires_in: Option<u64>,
    error: Option<String>,
    error_description: Option<String>,
    interval: Option<u64>,
}

impl TokenAnswer {
    fn token(&self, now: u64) -> Option<Token> {
        let access = self.access_token.clone().filter(|t| !t.is_empty())?;
        Some(Token {
            access,
            expires_at: self.expires_in.map(|s| now + s),
            refresh: self.refresh_token.clone().filter(|t| !t.is_empty()),
            refresh_expires_at: self.refresh_token_expires_in.map(|s| now + s),
        })
    }
    fn said(&self) -> String {
        let error = self.error.clone().unwrap_or_default();
        match &self.error_description {
            Some(d) if !d.is_empty() => format!("{error}: {d}"),
            _ => error,
        }
    }
}

/// An error of the sign-in endpoints that is not about waiting.
fn sign_in_error(error: &str, said: String) -> GithubError {
    match error {
        "expired_token" | "incorrect_device_code" => GithubError::new("expired", said),
        "access_denied" => GithubError::new("denied", said),
        // The app is missing, its id is wrong, or its device flow is off: the maintainer's side.
        "device_flow_disabled" | "incorrect_client_credentials" | "Not Found" => GithubError::not_configured(said),
        _ => GithubError::github(said),
    }
}

/// What GitHub gives to start a sign-in.
#[derive(Debug, Clone, PartialEq, Deserialize)]
struct DeviceCode {
    device_code: String,
    user_code: String,
    verification_uri: String,
    expires_in: u64,
    interval: u64,
}

/// The answer to POST /login/device/code.
fn device_code_outcome(status: u16, body: &str) -> Result<DeviceCode, GithubError> {
    if status >= 500 {
        return Err(GithubError::github(format!("GitHub answered {status}")));
    }
    if status == 200
        && let Ok(code) = serde_json::from_str::<DeviceCode>(body)
    {
        return Ok(code);
    }
    let answer: TokenAnswer = serde_json::from_str(body).unwrap_or_default();
    match answer.error.as_deref() {
        Some(error) => Err(sign_in_error(error, answer.said())),
        None if status == 404 => Err(GithubError::not_configured("404")),
        None => Err(GithubError::github(format!("GitHub answered {status}"))),
    }
}

/// One answer while waiting for the user to type the code.
#[derive(Debug, PartialEq)]
enum Poll {
    /// Not typed yet: ask again after the interval.
    Pending,
    /// Asked too often: ask again after this many seconds.
    SlowDown(u64),
    Done(Token),
    /// GitHub could not answer this time (5xx): ask again.
    Transient(String),
    Fail(GithubError),
}

/// The answer to POST /login/oauth/access_token while waiting. `interval`: the one in use, in seconds.
fn poll_outcome(status: u16, body: &str, interval: u64, now: u64) -> Poll {
    let answer: TokenAnswer = match serde_json::from_str(body) {
        Ok(a) => a,
        Err(_) if status >= 500 || status == 429 => return Poll::Transient(format!("GitHub answered {status}")),
        Err(_) => return Poll::Fail(GithubError::github(format!("GitHub answered {status}"))),
    };
    if let Some(token) = answer.token(now) {
        return Poll::Done(token);
    }
    match answer.error.as_deref() {
        Some("authorization_pending") => Poll::Pending,
        Some("slow_down") => Poll::SlowDown(answer.interval.unwrap_or(interval + 5)),
        Some(error) => Poll::Fail(sign_in_error(error, answer.said())),
        None if status >= 500 || status == 429 => Poll::Transient(format!("GitHub answered {status}")),
        None => Poll::Fail(GithubError::github(format!("GitHub answered {status}"))),
    }
}

/// The answer to a refresh: a new token, or the sign-in is over.
fn refresh_outcome(status: u16, body: &str, now: u64) -> Result<Token, GithubError> {
    if status >= 500 {
        return Err(GithubError::github(format!("GitHub answered {status}")));
    }
    let answer: TokenAnswer = serde_json::from_str(body).unwrap_or_default();
    if let Some(token) = answer.token(now) {
        return Ok(token);
    }
    match answer.error.as_deref() {
        Some("incorrect_client_credentials" | "Not Found") => Err(GithubError::not_configured(answer.said())),
        // bad_refresh_token and anything else: the user signs in again.
        Some(_) => Err(GithubError::signed_out(answer.said())),
        None => Err(GithubError::signed_out(format!("GitHub answered {status}"))),
    }
}

/// The issue made.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CreatedIssue {
    pub number: u64,
    pub url: String,
}

/// The result of submitting a report: either a comment on an existing issue or a new issue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SubmittedReport {
    pub number: u64,
    pub url: String,
    pub commented: bool,
}

/// GitHub's own words in an error of the REST API: its message and the details of a 422.
fn api_message(body: &str) -> String {
    #[derive(Deserialize)]
    struct Detail {
        message: Option<String>,
        field: Option<String>,
        code: Option<String>,
    }
    #[derive(Deserialize)]
    struct Answer {
        message: Option<String>,
        #[serde(default)]
        errors: Vec<Detail>,
    }
    let Ok(answer) = serde_json::from_str::<Answer>(body) else { return String::new() };
    let details: Vec<String> = answer
        .errors
        .iter()
        .map(|d| {
            d.message.clone().unwrap_or_else(|| {
                [d.field.as_deref(), d.code.as_deref()].into_iter().flatten().collect::<Vec<_>>().join(" ")
            })
        })
        .filter(|d| !d.is_empty())
        .collect();
    let message = answer.message.unwrap_or_default();
    if details.is_empty() { message } else { format!("{message} ({})", details.join("; ")) }
}

/// The answer to POST /repos/{owner}/{repo}/issues.
fn issue_outcome(status: u16, body: &str) -> Result<CreatedIssue, GithubError> {
    let said = || {
        let m = api_message(body);
        if m.is_empty() { format!("GitHub answered {status}") } else { format!("{m} ({status})") }
    };
    match status {
        201 => {
            #[derive(Deserialize)]
            struct Made {
                number: u64,
            }
            let made: Made =
                serde_json::from_str(body).map_err(|_| GithubError::github("GitHub's answer has no issue number"))?;
            // The address is made here: nothing from the answer is opened.
            Ok(CreatedIssue { number: made.number, url: issue_url(made.number) })
        }
        401 => Err(GithubError::signed_out(said())),
        403 => Err(GithubError::new("forbidden", said())),
        // A user token sees only what the app is installed on: no installation, or a token for another repository.
        404 => Err(GithubError::new("not_installed", said())),
        410 => Err(GithubError::new("issues_off", said())),
        422 => Err(GithubError::new("rejected", said())),
        _ => Err(GithubError::github(said())),
    }
}

/// The answer to POST /repos/{owner}/{repo}/issues/{issue_number}/comments.
fn comment_outcome(issue_number: u64, status: u16, body: &str) -> Result<CreatedIssue, GithubError> {
    let said = || {
        let m = api_message(body);
        if m.is_empty() { format!("GitHub answered {status}") } else { format!("{m} ({status})") }
    };
    match status {
        201 => {
            #[derive(Deserialize)]
            struct Made {
                id: Option<u64>,
            }
            let id = serde_json::from_str::<Made>(body).ok().and_then(|m| m.id);
            // The address is made here: nothing from the answer is opened.
            let url = match id {
                Some(id) => format!("{}#issuecomment-{id}", issue_url(issue_number)),
                None => issue_url(issue_number),
            };
            Ok(CreatedIssue { number: issue_number, url })
        }
        401 => Err(GithubError::signed_out(said())),
        403 => Err(GithubError::new("forbidden", said())),
        // On the comments endpoint, 404 means the issue does not exist or cannot be reached.
        404 => Err(GithubError::new("not_found", said())),
        410 => Err(GithubError::new("issues_off", said())),
        422 => Err(GithubError::new("rejected", said())),
        _ => Err(GithubError::github(said())),
    }
}

fn issue_url(number: u64) -> String {
    format!("https://github.com/{REPOSITORY}/issues/{number}")
}

/// The answer to GET /repos/{owner}/{repo}/issues.
fn list_issues_outcome(status: u16, body: &str) -> Result<Vec<matching::RepoIssue>, GithubError> {
    let said = || {
        let m = api_message(body);
        if m.is_empty() { format!("GitHub answered {status}") } else { format!("{m} ({status})") }
    };
    match status {
        200 => {
            let issues = serde_json::from_str::<Vec<matching::RepoIssue>>(body)
                .map_err(|_| GithubError::github("GitHub's issue list could not be read"))?;
            if issues.iter().any(|i| i.number == 0) {
                return Err(GithubError::github("GitHub's issue list contained an invalid issue number"));
            }
            Ok(issues)
        }
        401 => Err(GithubError::signed_out(said())),
        403 => Err(GithubError::new("forbidden", said())),
        404 => Err(GithubError::new("not_installed", said())),
        410 => Err(GithubError::new("issues_off", said())),
        422 => Err(GithubError::new("rejected", said())),
        _ => Err(GithubError::github(said())),
    }
}

/// The answer to GET /repos/{owner}/{repo}/issues/{issue_number}.
/// Returns `Ok(None)` on an ambiguous 404/410 (deleted/transferred issue vs permission loss or
/// disabled issues) so the caller rechecks via a complete paginated list, and fails closed on any
/// other error or mismatched issue number.
fn get_issue_outcome(
    expected_number: u64,
    status: u16,
    body: &str,
) -> Result<Option<matching::RepoIssue>, GithubError> {
    let said = || {
        let m = api_message(body);
        if m.is_empty() { format!("GitHub answered {status}") } else { format!("{m} ({status})") }
    };
    match status {
        200 => {
            let issue = serde_json::from_str::<matching::RepoIssue>(body)
                .map_err(|_| GithubError::github("GitHub's issue could not be read"))?;
            if issue.number != expected_number {
                return Err(GithubError::github("GitHub returned an unexpected issue number"));
            }
            Ok(Some(issue))
        }
        404 | 410 => Ok(None),
        401 => Err(GithubError::signed_out(said())),
        403 => Err(GithubError::new("forbidden", said())),
        422 => Err(GithubError::new("rejected", said())),
        _ => Err(GithubError::github(said())),
    }
}

/// Whether another page of repository issues should be fetched. Never follows URLs from the Link header:
/// only inspects whether `rel="next"` is advertised, or falls back to page fullness when no Link header is sent.
fn has_next_page(link_header: Option<&str>, item_count: usize) -> bool {
    if let Some(link) = link_header {
        return link.split(',').any(|part| {
            part.split(';').skip(1).any(|param| {
                let p = param.trim();
                p.eq_ignore_ascii_case("rel=\"next\"") || p.eq_ignore_ascii_case("rel=next")
            })
        });
    }
    item_count >= ISSUES_PER_PAGE
}

/// Where the sign-in is kept between sessions.
pub trait Vault: Send + Sync {
    fn load(&self) -> Result<Option<String>, String>;
    fn save(&self, secret: &str) -> Result<(), String>;
    fn delete(&self) -> Result<(), String>;
}

/// The system's credential store.
pub struct SystemVault;

impl SystemVault {
    fn entry() -> Result<keyring_core::Entry, String> {
        static STORE: Mutex<Option<Arc<keyring_core::CredentialStore>>> = Mutex::new(None);
        let mut store = STORE.lock().unwrap_or_else(|e| e.into_inner());
        if store.is_none() {
            *store = Some(system_store()?);
        }
        let store = store.as_ref().expect("set above");
        #[cfg(target_os = "linux")]
        let modifiers = HashMap::from([("label", "PeriHub: GitHub sign-in")]);
        #[cfg(not(target_os = "linux"))]
        let modifiers: HashMap<&str, &str> = HashMap::new();
        keyring_core::Entry::new_in_store_with_modifiers(store, VAULT_SERVICE, VAULT_ACCOUNT, &modifiers)
            .map_err(|e| e.to_string())
    }
}

#[cfg(target_os = "linux")]
fn system_store() -> Result<Arc<keyring_core::CredentialStore>, String> {
    let store: Arc<keyring_core::CredentialStore> =
        zbus_secret_service_keyring_store::Store::new().map_err(|e| e.to_string())?;
    Ok(store)
}

#[cfg(windows)]
fn system_store() -> Result<Arc<keyring_core::CredentialStore>, String> {
    let store: Arc<keyring_core::CredentialStore> =
        windows_native_keyring_store::Store::new().map_err(|e| e.to_string())?;
    Ok(store)
}

#[cfg(not(any(target_os = "linux", windows)))]
fn system_store() -> Result<Arc<keyring_core::CredentialStore>, String> {
    Err("no credential store on this system".into())
}

impl Vault for SystemVault {
    fn load(&self) -> Result<Option<String>, String> {
        match Self::entry()?.get_password() {
            Ok(secret) => Ok(Some(secret)),
            Err(keyring_core::Error::NoEntry) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }
    fn save(&self, secret: &str) -> Result<(), String> {
        Self::entry()?.set_password(secret).map_err(|e| e.to_string())
    }
    fn delete(&self) -> Result<(), String> {
        match Self::entry()?.delete_credential() {
            Ok(()) | Err(keyring_core::Error::NoEntry) => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    }
}

/// A sign-in waiting for the user to type the code.
struct Pending {
    id: u64,
    device_code: String,
    interval: u64,
    deadline: Instant,
}

/// The sign-in as the window sees it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Status {
    /// This build has the GitHub App's client id.
    pub configured: bool,
    pub signed_in: bool,
    /// The sign-in is in the system's credential store, not only in memory for this session.
    pub remembered: bool,
}

/// What the window shows to start a sign-in.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SignInStart {
    pub user_code: String,
    pub verification_uri: String,
    pub expires_in: u64,
}

#[derive(Default)]
struct Session {
    /// The vault was read (or written, or emptied) in this session.
    loaded: bool,
    token: Option<Token>,
    remembered: bool,
}

type IssueDigest = [u8; 32];
type IssueResult = Result<CreatedIssue, GithubError>;

/// In-memory digest of an issue's title and body, used to deduplicate repeated or overlapping sends
/// in this session without keeping report contents in memory.
fn issue_digest(title: &str, body: &str) -> IssueDigest {
    use sha2::Digest as _;
    let mut hasher = sha2::Sha256::new();
    hasher.update((title.len() as u64).to_le_bytes());
    hasher.update(title.as_bytes());
    hasher.update((body.len() as u64).to_le_bytes());
    hasher.update(body.as_bytes());
    hasher.finalize().into()
}

/// In-memory digest of a comment's target issue and body, kept in its own map so it can never collide
/// with an issue submission.
fn comment_digest(issue_number: u64, body: &str) -> IssueDigest {
    use sha2::Digest as _;
    let mut hasher = sha2::Sha256::new();
    hasher.update(issue_number.to_le_bytes());
    hasher.update((body.len() as u64).to_le_bytes());
    hasher.update(body.as_bytes());
    hasher.finalize().into()
}

enum Submission {
    InFlight(tokio::sync::watch::Receiver<Option<IssueResult>>),
    Created(CreatedIssue),
}

/// Removes an in-flight entry if the future is cancelled before `finish` runs, before dropping `tx`
/// so waiting callers see a clean map when they wake up.
struct InFlightGuard<'a> {
    submissions: &'a Mutex<HashMap<IssueDigest, Submission>>,
    digest: IssueDigest,
    tx: Option<tokio::sync::watch::Sender<Option<IssueResult>>>,
}

impl InFlightGuard<'_> {
    fn finish(mut self, outcome: &IssueResult) {
        {
            let mut map = self.submissions.lock().unwrap_or_else(|e| e.into_inner());
            match outcome {
                Ok(issue) => {
                    map.insert(self.digest, Submission::Created(issue.clone()));
                }
                Err(_) => {
                    map.remove(&self.digest);
                }
            }
        }
        if let Some(tx) = self.tx.take() {
            let _ = tx.send(Some(outcome.clone()));
        }
    }
}

impl Drop for InFlightGuard<'_> {
    fn drop(&mut self) {
        if self.tx.is_some() {
            let mut map = self.submissions.lock().unwrap_or_else(|e| e.into_inner());
            if matches!(map.get(&self.digest), Some(Submission::InFlight(_))) {
                map.remove(&self.digest);
            }
        }
    }
}

pub struct Github {
    client_id: String,
    endpoints: Endpoints,
    client: Option<reqwest::Client>,
    vault: Arc<dyn Vault>,
    session: Mutex<Session>,
    pending: Mutex<Option<Pending>>,
    /// In-memory only: SHA-256 digests of issues currently being sent or already created in this session.
    submissions: Mutex<HashMap<IssueDigest, Submission>>,
    /// In-memory only: SHA-256 digests of comments currently being sent or already posted in this session.
    comment_submissions: Mutex<HashMap<IssueDigest, Submission>>,
    /// Serializes `submit_report` so concurrent submissions cannot race to create duplicate issues.
    submit_lock: tokio::sync::Mutex<()>,
    /// In-memory only: SHA-256 digests of reports already submitted in this session.
    submitted_reports: Mutex<HashMap<IssueDigest, SubmittedReport>>,
    /// Optional bundled candidate lookup index for optimized delta + live-candidate routing.
    candidate_index: Option<index::CandidateIndex>,
    /// In-memory only: SHA-256 key digests to issue numbers created/reused in this session.
    session_candidates: Mutex<index::SessionCandidates>,
    /// Bumped by each new sign-in, a cancel and a sign-out: an older wait then ends.
    sign_ins: AtomicU64,
}

impl Github {
    pub fn new() -> Self {
        let mut gh = Self::with(CLIENT_ID, Endpoints::default(), Arc::new(SystemVault));
        gh.candidate_index = index::CandidateIndex::parse(BUNDLED_INDEX);
        if gh.candidate_index.is_none() {
            log::warn!("GitHub: bundled candidate index is invalid; falling back to full issue listing");
        }
        gh
    }

    pub fn with(client_id: &str, endpoints: Endpoints, vault: Arc<dyn Vault>) -> Self {
        // reqwest is built without a crypto provider, as the updater uses it: the same one (ring) is set, as the
        // updater sets it. rustls 0.23.48 deprecates it for lacking post-quantum key exchange; the other provider
        // (aws-lc-rs) would add a C library to the build, for these few requests to GitHub.
        if rustls::crypto::CryptoProvider::get_default().is_none() {
            #[allow(deprecated)]
            let _ = rustls::crypto::ring::default_provider().install_default();
        }
        let client = reqwest::Client::builder()
            // Creating an issue is not idempotent. Never replay a POST, even on a 307/308.
            .retry(reqwest::retry::never())
            .redirect(reqwest::redirect::Policy::none())
            .user_agent(concat!("PeriHub/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(Duration::from_secs(15))
            .timeout(Duration::from_secs(60))
            .build()
            .ok();
        Github {
            client_id: client_id.to_string(),
            endpoints,
            client,
            vault,
            session: Mutex::new(Session::default()),
            pending: Mutex::new(None),
            submissions: Mutex::new(HashMap::new()),
            comment_submissions: Mutex::new(HashMap::new()),
            submit_lock: tokio::sync::Mutex::new(()),
            submitted_reports: Mutex::new(HashMap::new()),
            candidate_index: None,
            session_candidates: Mutex::new(index::SessionCandidates::default()),
            sign_ins: AtomicU64::new(0),
        }
    }

    fn configured(&self) -> bool {
        !self.client_id.is_empty() && self.client_id != PLACEHOLDER_CLIENT_ID
    }

    fn session(&self) -> std::sync::MutexGuard<'_, Session> {
        self.session.lock().unwrap_or_else(|e| e.into_inner())
    }

    async fn vault_call<T: Send + 'static>(
        &self,
        work: impl FnOnce(&dyn Vault) -> Result<T, String> + Send + 'static,
    ) -> Result<T, String> {
        let vault = self.vault.clone();
        // D-Bus or the Credential Manager may take a moment (or show an unlock prompt): not on the runtime's threads.
        tauri::async_runtime::spawn_blocking(move || work(vault.as_ref())).await.map_err(|e| e.to_string())?
    }

    /// The token of this session, read from the vault the first time.
    async fn token(&self) -> Option<Token> {
        if self.session().loaded {
            return self.session().token.clone();
        }
        let loaded = self.vault_call(|v| v.load()).await;
        let mut session = self.session();
        if !session.loaded {
            session.loaded = true;
            match loaded {
                Ok(Some(secret)) => {
                    session.token = serde_json::from_str(&secret).ok();
                    session.remembered = session.token.is_some();
                }
                Ok(None) => {}
                Err(e) => log::warn!("GitHub sign-in: the system's credential store cannot be read: {e}"),
            }
        }
        session.token.clone()
    }

    /// Keeps a new token, in the vault if it can.
    async fn keep(&self, token: Token) {
        let secret = serde_json::to_string(&token).unwrap_or_default();
        {
            let mut session = self.session();
            session.loaded = true;
            session.token = Some(token);
            session.remembered = false;
        }
        match self.vault_call(move |v| v.save(&secret)).await {
            Ok(()) => self.session().remembered = true,
            Err(e) => {
                log::warn!("GitHub sign-in kept for this session only: the system's credential store refused it: {e}")
            }
        }
    }

    /// Forgets the token, here and in the vault.
    async fn forget(&self) -> Result<(), String> {
        {
            let mut session = self.session();
            session.loaded = true;
            session.token = None;
            session.remembered = false;
        }
        self.submitted_reports.lock().unwrap_or_else(|e| e.into_inner()).clear();
        self.session_candidates.lock().unwrap_or_else(|e| e.into_inner()).clear();
        self.vault_call(|v| v.delete()).await
    }

    async fn post(&self, url: &str, request: reqwest::RequestBuilder) -> Result<(u16, String), GithubError> {
        let response = request.send().await.map_err(|e| {
            log::info!("GitHub: no answer from {url}: {e}");
            GithubError::network(e.without_url().to_string())
        })?;
        let status = response.status().as_u16();
        let body = response.text().await.map_err(|e| GithubError::network(e.without_url().to_string()))?;
        Ok((status, body))
    }

    async fn get(
        &self,
        url: &str,
        request: reqwest::RequestBuilder,
    ) -> Result<(u16, Option<String>, String), GithubError> {
        let response = request.send().await.map_err(|e| {
            log::info!("GitHub: no answer from {url}: {e}");
            GithubError::network(e.without_url().to_string())
        })?;
        let status = response.status().as_u16();
        let link = response.headers().get("link").and_then(|v| v.to_str().ok()).map(String::from);
        let body = response.text().await.map_err(|e| GithubError::network(e.without_url().to_string()))?;
        Ok((status, link, body))
    }

    async fn post_form(&self, path: &str, fields: &[(&str, &str)]) -> Result<(u16, String), GithubError> {
        let url = format!("{}{path}", self.endpoints.login);
        let body = url::form_urlencoded::Serializer::new(String::new()).extend_pairs(fields).finish();
        let request = self
            .client
            .as_ref()
            .ok_or_else(|| GithubError::network("HTTP client unavailable"))?
            .post(&url)
            .header("Accept", "application/json")
            .header("Content-Type", "application/x-www-form-urlencoded")
            .body(body);
        self.post(&url, request).await
    }

    pub async fn status(&self) -> Status {
        let signed_in = self.configured() && self.token().await.is_some();
        Status { configured: self.configured(), signed_in, remembered: signed_in && self.session().remembered }
    }

    /// Asks GitHub for a code for the user to type. A sign-in already waiting is replaced.
    pub async fn sign_in_start(&self) -> Result<SignInStart, GithubError> {
        if !self.configured() {
            return Err(GithubError::not_configured("no client id in this build"));
        }
        let id = self.sign_ins.fetch_add(1, Ordering::SeqCst) + 1;
        let (status, body) = self.post_form("/login/device/code", &[("client_id", &self.client_id)]).await?;
        let code = device_code_outcome(status, &body)?;
        if self.sign_ins.load(Ordering::SeqCst) != id {
            return Err(GithubError::new("cancelled", ""));
        }
        *self.pending.lock().unwrap_or_else(|e| e.into_inner()) = Some(Pending {
            id,
            device_code: code.device_code,
            interval: code.interval.max(1),
            deadline: Instant::now() + Duration::from_secs(code.expires_in),
        });
        Ok(SignInStart { user_code: code.user_code, verification_uri: DEVICE_PAGE.into(), expires_in: code.expires_in })
    }

    /// Waits until the user typed the code (or refused, or it expired), and keeps the token.
    pub async fn sign_in_wait(&self) -> Result<(), GithubError> {
        let (id, device_code, mut interval, deadline) = {
            let pending = self.pending.lock().unwrap_or_else(|e| e.into_inner());
            let p = pending.as_ref().ok_or_else(|| GithubError::new("cancelled", "no sign-in started"))?;
            (p.id, p.device_code.clone(), p.interval, p.deadline)
        };
        let repository = REPOSITORY_ID.to_string();
        let mut transient = 0;
        loop {
            tokio::time::sleep(Duration::from_secs(interval)).await;
            if self.sign_ins.load(Ordering::SeqCst) != id {
                return Err(GithubError::new("cancelled", ""));
            }
            if Instant::now() >= deadline {
                self.end_pending(id);
                return Err(GithubError::new("expired", "the code expired"));
            }
            let answer = self
                .post_form(
                    "/login/oauth/access_token",
                    &[
                        ("client_id", &self.client_id),
                        ("device_code", &device_code),
                        ("grant_type", DEVICE_GRANT),
                        ("repository_id", &repository),
                    ],
                )
                .await;
            let poll = match answer {
                Ok((status, body)) => poll_outcome(status, &body, interval, now()),
                Err(e) => Poll::Transient(e.detail),
            };
            match poll {
                Poll::Pending => transient = 0,
                Poll::SlowDown(next) => {
                    transient = 0;
                    interval = next.max(interval);
                }
                Poll::Transient(said) => {
                    transient += 1;
                    if transient >= TRANSIENT_LIMIT {
                        self.end_pending(id);
                        return Err(GithubError::network(said));
                    }
                }
                Poll::Done(token) => {
                    self.end_pending(id);
                    if self.sign_ins.load(Ordering::SeqCst) != id {
                        return Err(GithubError::new("cancelled", ""));
                    }
                    self.keep(token).await;
                    return Ok(());
                }
                Poll::Fail(e) => {
                    self.end_pending(id);
                    return Err(e.without(&[&device_code]));
                }
            }
        }
    }

    fn end_pending(&self, id: u64) {
        let mut pending = self.pending.lock().unwrap_or_else(|e| e.into_inner());
        if pending.as_ref().is_some_and(|p| p.id == id) {
            *pending = None;
        }
    }

    pub fn sign_in_cancel(&self) {
        self.sign_ins.fetch_add(1, Ordering::SeqCst);
        *self.pending.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }

    pub async fn sign_out(&self) -> Result<(), GithubError> {
        self.sign_in_cancel();
        self.forget().await.map_err(|e| GithubError::new("keyring", e))
    }

    /// A token that works now: refreshed if it ran out (no client secret: it came from the device flow).
    async fn fresh_token(&self) -> Result<Token, GithubError> {
        let token = self.token().await.ok_or_else(|| GithubError::signed_out("not signed in"))?;
        let at = now();
        if token.usable(at) {
            return Ok(token);
        }
        if !token.renewable(at) {
            let _ = self.forget().await;
            return Err(GithubError::signed_out("the sign-in ran out"));
        }
        let refresh = token.refresh.clone().unwrap_or_default();
        let (status, body) = self
            .post_form(
                "/login/oauth/access_token",
                &[("client_id", &self.client_id), ("grant_type", "refresh_token"), ("refresh_token", &refresh)],
            )
            .await?;
        match refresh_outcome(status, &body, now()) {
            Ok(fresh) => {
                self.keep(fresh.clone()).await;
                Ok(fresh)
            }
            Err(e) => {
                let e = e.without(&[&refresh, &token.access]);
                if e.code == "signed_out" {
                    let _ = self.forget().await;
                }
                Err(e)
            }
        }
    }

    /// Opens the issue as the signed-in user. Identical `(title, body)` calls in the same session share an
    /// in-flight request or return the issue already created, without sending a duplicate POST to GitHub.
    pub async fn create_issue(&self, title: &str, body: &str) -> Result<CreatedIssue, GithubError> {
        if !self.configured() {
            return Err(GithubError::not_configured("no client id in this build"));
        }
        let length = body.chars().count();
        if length > MAX_BODY {
            return Err(GithubError::new("too_long", format!("{length} characters, GitHub takes {MAX_BODY}")));
        }
        if title.trim().is_empty() {
            return Err(GithubError::new("rejected", "the issue has no title"));
        }
        let digest = issue_digest(title, body);
        let guard = loop {
            let waiter = {
                let mut submissions = self.submissions.lock().unwrap_or_else(|e| e.into_inner());
                match submissions.get(&digest) {
                    Some(Submission::Created(issue)) => {
                        log::info!("GitHub: issue #{} already created in this session", issue.number);
                        return Ok(issue.clone());
                    }
                    Some(Submission::InFlight(rx)) => Some(rx.clone()),
                    None => {
                        let (tx, rx) = tokio::sync::watch::channel(None);
                        submissions.insert(digest, Submission::InFlight(rx));
                        break InFlightGuard { submissions: &self.submissions, digest, tx: Some(tx) };
                    }
                }
            };
            if let Some(mut rx) = waiter {
                loop {
                    if let Some(result) = rx.borrow().clone() {
                        return result;
                    }
                    let closed = rx.changed().await.is_err();
                    if let Some(result) = rx.borrow().clone() {
                        return result;
                    }
                    if closed {
                        break;
                    }
                }
            }
        };
        let outcome = self.send_issue(title, body).await;
        guard.finish(&outcome);
        outcome
    }

    async fn send_issue(&self, title: &str, body: &str) -> Result<CreatedIssue, GithubError> {
        let token = self.fresh_token().await?;
        let url = format!("{}/repos/{REPOSITORY}/issues", self.endpoints.api);
        let payload = serde_json::json!({ "title": title, "body": body });
        let request = self
            .client
            .as_ref()
            .ok_or_else(|| GithubError::network("HTTP client unavailable"))?
            .post(&url)
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", API_VERSION)
            .header("Content-Type", "application/json")
            .bearer_auth(&token.access)
            .body(payload.to_string());
        let (status, answer) = self.post(&url, request).await?;
        let outcome = issue_outcome(status, &answer)
            .map_err(|e| e.without(&[&token.access, token.refresh.as_deref().unwrap_or_default()]));
        match &outcome {
            Ok(issue) => log::info!("GitHub: issue #{} created", issue.number),
            Err(e) => {
                log::info!("GitHub: the issue was not created ({}: {})", e.code, e.detail);
                // Revoked or expired on GitHub's side: the next try signs in again.
                if e.code == "signed_out" {
                    let _ = self.forget().await;
                }
            }
        }
        outcome
    }

    /// Posts a comment on an existing issue as the signed-in user. Identical `(issue_number, body)` calls
    /// in the same session share an in-flight request or return the comment already posted.
    pub async fn create_comment(&self, issue_number: u64, body: &str) -> Result<CreatedIssue, GithubError> {
        if !self.configured() {
            return Err(GithubError::not_configured("no client id in this build"));
        }
        if issue_number == 0 {
            return Err(GithubError::new("rejected", "invalid issue number"));
        }
        let length = body.chars().count();
        if length > MAX_BODY {
            return Err(GithubError::new("too_long", format!("{length} characters, GitHub takes {MAX_BODY}")));
        }
        if body.trim().is_empty() {
            return Err(GithubError::new("rejected", "the comment has no body"));
        }
        let digest = comment_digest(issue_number, body);
        let guard = loop {
            let waiter = {
                let mut submissions = self.comment_submissions.lock().unwrap_or_else(|e| e.into_inner());
                match submissions.get(&digest) {
                    Some(Submission::Created(comment)) => {
                        log::info!("GitHub: comment on issue #{} already posted in this session", comment.number);
                        return Ok(comment.clone());
                    }
                    Some(Submission::InFlight(rx)) => Some(rx.clone()),
                    None => {
                        let (tx, rx) = tokio::sync::watch::channel(None);
                        submissions.insert(digest, Submission::InFlight(rx));
                        break InFlightGuard { submissions: &self.comment_submissions, digest, tx: Some(tx) };
                    }
                }
            };
            if let Some(mut rx) = waiter {
                loop {
                    if let Some(result) = rx.borrow().clone() {
                        return result;
                    }
                    let closed = rx.changed().await.is_err();
                    if let Some(result) = rx.borrow().clone() {
                        return result;
                    }
                    if closed {
                        break;
                    }
                }
            }
        };
        let outcome = self.send_comment(issue_number, body).await;
        guard.finish(&outcome);
        outcome
    }

    async fn send_comment(&self, issue_number: u64, body: &str) -> Result<CreatedIssue, GithubError> {
        let token = self.fresh_token().await?;
        let url = format!("{}/repos/{REPOSITORY}/issues/{issue_number}/comments", self.endpoints.api);
        let payload = serde_json::json!({ "body": body });
        let request = self
            .client
            .as_ref()
            .ok_or_else(|| GithubError::network("HTTP client unavailable"))?
            .post(&url)
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", API_VERSION)
            .header("Content-Type", "application/json")
            .bearer_auth(&token.access)
            .body(payload.to_string());
        let (status, answer) = self.post(&url, request).await?;
        let outcome = comment_outcome(issue_number, status, &answer)
            .map_err(|e| e.without(&[&token.access, token.refresh.as_deref().unwrap_or_default()]));
        match &outcome {
            Ok(comment) => log::info!("GitHub: comment posted on issue #{}", comment.number),
            Err(e) => {
                log::info!("GitHub: the comment was not posted on #{issue_number} ({}: {})", e.code, e.detail);
                if e.code == "signed_out" {
                    let _ = self.forget().await;
                }
            }
        }
        outcome
    }

    /// Lists repository issues (`state=all`, `sort=created&direction=asc`, `per_page=100`, paginated)
    /// optionally filtered by `since`, using the authenticated non-redirect client. Never follows Link
    /// header URLs, rejects duplicate pages, and fails closed on any error.
    async fn list_repository_issues(
        &self,
        token: &Token,
        since: Option<&str>,
    ) -> Result<Vec<matching::RepoIssue>, GithubError> {
        let mut all: BTreeMap<u64, matching::RepoIssue> = BTreeMap::new();
        for page in 1..=MAX_ISSUE_PAGES {
            let url = match since {
                Some(ts) => format!(
                    "{}/repos/{REPOSITORY}/issues?state=all&since={ts}&sort=created&direction=asc&per_page={ISSUES_PER_PAGE}&page={page}",
                    self.endpoints.api
                ),
                None => format!(
                    "{}/repos/{REPOSITORY}/issues?state=all&sort=created&direction=asc&per_page={ISSUES_PER_PAGE}&page={page}",
                    self.endpoints.api
                ),
            };
            let request = self
                .client
                .as_ref()
                .ok_or_else(|| GithubError::network("HTTP client unavailable"))?
                .get(&url)
                .header("Accept", "application/vnd.github+json")
                .header("X-GitHub-Api-Version", API_VERSION)
                .bearer_auth(&token.access);
            let (status, link, answer) = self.get(&url, request).await?;
            let page_issues = list_issues_outcome(status, &answer)
                .map_err(|e| e.without(&[&token.access, token.refresh.as_deref().unwrap_or_default()]));
            match page_issues {
                Ok(issues) => {
                    let count = issues.len();
                    let mut added_new = false;
                    for issue in issues {
                        if all.insert(issue.number, issue).is_none() {
                            added_new = true;
                        }
                    }
                    if count > 0 && !added_new {
                        log::info!("GitHub: duplicate issue page {page} while listing repository issues");
                        return Err(GithubError::github("GitHub returned a duplicate issue page"));
                    }
                    if !has_next_page(link.as_deref(), count) {
                        return Ok(all.into_values().collect());
                    }
                }
                Err(e) => {
                    log::info!("GitHub: could not list repository issues ({}: {})", e.code, e.detail);
                    if e.code == "signed_out" {
                        let _ = self.forget().await;
                    }
                    return Err(e);
                }
            }
        }
        Err(GithubError::github("repository issue list exceeded pagination limit"))
    }

    /// Fetches a single live repository issue by number to verify its current state, title, body, and lock.
    /// Returns `Ok(None)` on an ambiguous 404/410 so the caller rechecks via a complete paginated list;
    /// fails closed on all other errors.
    async fn get_repository_issue(
        &self,
        token: &Token,
        number: u64,
    ) -> Result<Option<matching::RepoIssue>, GithubError> {
        let url = format!("{}/repos/{REPOSITORY}/issues/{number}", self.endpoints.api);
        let request = self
            .client
            .as_ref()
            .ok_or_else(|| GithubError::network("HTTP client unavailable"))?
            .get(&url)
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", API_VERSION)
            .bearer_auth(&token.access);
        let (status, _, answer) = self.get(&url, request).await?;
        let outcome = get_issue_outcome(number, status, &answer)
            .map_err(|e| e.without(&[&token.access, token.refresh.as_deref().unwrap_or_default()]));
        if let Err(e) = &outcome {
            log::info!("GitHub: could not fetch issue #{number} ({}: {})", e.code, e.detail);
            if e.code == "signed_out" {
                let _ = self.forget().await;
            }
        }
        outcome
    }

    /// Fetches live candidate issues with bounded concurrency (`MAX_CONCURRENT_CANDIDATE_GETS`)
    /// without spawning tasks. Returns `Ok(None)` if any candidate returned an ambiguous 404/410
    /// so the caller can fall back to an exhaustive issue listing, or `Err` to fail closed.
    async fn fetch_candidate_issues(
        &self,
        token: &Token,
        numbers: Vec<u64>,
    ) -> Result<Option<Vec<matching::RepoIssue>>, GithubError> {
        if numbers.is_empty() {
            return Ok(Some(Vec::new()));
        }
        if numbers.len() == 1 {
            return Ok(self.get_repository_issue(token, numbers[0]).await?.map(|issue| vec![issue]));
        }

        type CandidateFuture<'a> = std::pin::Pin<
            Box<dyn std::future::Future<Output = Result<Option<matching::RepoIssue>, GithubError>> + Send + 'a>,
        >;

        let mut pending = numbers.into_iter();
        let mut in_flight: Vec<CandidateFuture<'_>> = Vec::with_capacity(MAX_CONCURRENT_CANDIDATE_GETS);
        let mut fetched = Vec::new();

        std::future::poll_fn(|cx| {
            while in_flight.len() < MAX_CONCURRENT_CANDIDATE_GETS
                && let Some(num) = pending.next()
            {
                in_flight.push(Box::pin(self.get_repository_issue(token, num)));
            }
            let mut idx = 0;
            while idx < in_flight.len() {
                match in_flight[idx].as_mut().poll(cx) {
                    std::task::Poll::Ready(Ok(Some(issue))) => {
                        drop(in_flight.swap_remove(idx));
                        fetched.push(issue);
                        if let Some(num) = pending.next() {
                            in_flight.push(Box::pin(self.get_repository_issue(token, num)));
                        }
                    }
                    std::task::Poll::Ready(Ok(None)) => {
                        return std::task::Poll::Ready(Ok(None));
                    }
                    std::task::Poll::Ready(Err(e)) => {
                        return std::task::Poll::Ready(Err(e));
                    }
                    std::task::Poll::Pending => {
                        idx += 1;
                    }
                }
            }
            if in_flight.is_empty() {
                std::task::Poll::Ready(Ok(Some(std::mem::take(&mut fetched))))
            } else {
                std::task::Poll::Pending
            }
        })
        .await
    }

    /// Resolves the live set of candidate issues for `identity`.
    /// When a valid index is active (optionally refreshed via `daily::newer_index` in production),
    /// fetches only changes since `index.since` plus live individual GETs for any candidate (from
    /// the index or same-session cache) not already present in the delta. If any candidate GET
    /// returns an ambiguous 404 or 410, rechecks via a complete paginated listing instead of
    /// assuming deletion, failing closed on any error. Falls back to an exhaustive issue listing
    /// when no valid index is available.
    async fn resolve_candidate_issues(
        &self,
        token: &Token,
        identity: &matching::ReportIdentity,
    ) -> Result<Vec<matching::RepoIssue>, GithubError> {
        let mut candidates = self.session_candidates.lock().unwrap_or_else(|e| e.into_inner()).candidates(identity);
        let refreshed_index = match (&self.candidate_index, self.client.as_ref()) {
            (Some(bundled), Some(client)) if self.endpoints.api == GITHUB_API => {
                daily::newer_index(client, bundled).await
            }
            _ => None,
        };
        let active_index = refreshed_index.as_ref().or(self.candidate_index.as_ref());

        let listed = match active_index {
            Some(idx) => {
                candidates.extend(idx.candidates(identity));
                self.list_repository_issues(token, Some(&idx.since)).await?
            }
            None => self.list_repository_issues(token, None).await?,
        };

        let mut merged: BTreeMap<u64, matching::RepoIssue> = BTreeMap::new();
        for issue in listed {
            merged.insert(issue.number, issue);
        }

        let missing: Vec<u64> = candidates.into_iter().filter(|num| !merged.contains_key(num)).collect();
        match self.fetch_candidate_issues(token, missing).await? {
            Some(fetched) => {
                for issue in fetched {
                    merged.insert(issue.number, issue);
                }
                Ok(merged.into_values().collect())
            }
            None => self.list_repository_issues(token, None).await,
        }
    }

    /// Submits a PeriHub device report: checks existing repository issues first (read-only)
    /// and comments on the matching issue for the same normalized retail model when one exists, or opens
    /// a new issue only after verifying no match exists.
    pub async fn submit_report(&self, title: &str, body: &str) -> Result<SubmittedReport, GithubError> {
        if !self.configured() {
            return Err(GithubError::not_configured("no client id in this build"));
        }
        let length = body.chars().count();
        if length > MAX_BODY {
            return Err(GithubError::new("too_long", format!("{length} characters, GitHub takes {MAX_BODY}")));
        }
        if title.trim().is_empty() {
            return Err(GithubError::new("rejected", "the report has no title"));
        }
        if body.trim().is_empty() {
            return Err(GithubError::new("rejected", "the report has no body"));
        }

        // Serialize concurrent submissions so overlapping sends cannot race to create duplicate issues.
        let _guard = self.submit_lock.lock().await;
        let token = self.fresh_token().await?;

        let digest = issue_digest(title, body);
        if let Some(existing) = self.submitted_reports.lock().unwrap_or_else(|e| e.into_inner()).get(&digest).cloned() {
            log::info!("GitHub: report for issue #{} already submitted in this session", existing.number);
            return Ok(existing);
        }

        let identity = matching::parse_report_identity(title, body, false).ok_or_else(|| {
            GithubError::new(
                "rejected",
                "cannot identify an exact device model for this report; enter the exact brand and model name before submitting",
            )
        })?;

        let issues = self.resolve_candidate_issues(&token, &identity).await?;
        let decision = matching::match_repository_issues(&identity, &issues);

        let submitted = match decision {
            matching::MatchDecision::CommentOn(number) => {
                let comment = self.create_comment(number, body).await?;
                SubmittedReport { number: comment.number, url: comment.url, commented: true }
            }
            matching::MatchDecision::CreateNew => {
                let issue = self.create_issue(title, body).await?;
                SubmittedReport { number: issue.number, url: issue.url, commented: false }
            }
            matching::MatchDecision::Reject(reason) => {
                return Err(GithubError::new("rejected", reason));
            }
        };

        self.session_candidates.lock().unwrap_or_else(|e| e.into_inner()).record(&identity, submitted.number);
        self.submitted_reports.lock().unwrap_or_else(|e| e.into_inner()).insert(digest, submitted.clone());
        Ok(submitted)
    }
}

// ---- Commands ----

#[tauri::command]
pub async fn github_status(github: State<'_, Github>) -> Result<Status, GithubError> {
    Ok(github.status().await)
}

#[tauri::command]
pub async fn github_sign_in_start(github: State<'_, Github>) -> Result<SignInStart, GithubError> {
    github.sign_in_start().await
}

#[tauri::command]
pub async fn github_sign_in_wait(github: State<'_, Github>) -> Result<(), GithubError> {
    github.sign_in_wait().await
}

#[tauri::command]
pub fn github_sign_in_cancel(github: State<'_, Github>) {
    github.sign_in_cancel();
}

#[tauri::command]
pub async fn github_sign_out(github: State<'_, Github>) -> Result<(), GithubError> {
    github.sign_out().await
}

#[tauri::command]
pub async fn github_submit_report(
    github: State<'_, Github>,
    title: String,
    body: String,
) -> Result<SubmittedReport, GithubError> {
    github.submit_report(&title, &body).await
}

/// Opens one of GitHub's pages for the sign-in: "device" (where the code is typed) or "applications" (where
/// the user revokes PeriHub's access). Those two only.
#[tauri::command]
pub fn github_open(page: String) -> Result<(), GithubError> {
    let url = match page.as_str() {
        "device" => DEVICE_PAGE,
        "applications" => APPLICATIONS_PAGE,
        _ => return Err(GithubError::github("not a GitHub sign-in page")),
    };
    perihub_core::softmacro::inject::open_target(url).map_err(|e| GithubError::github(e.to_string()))
}

/// Opens an issue of PeriHub's repository, by number.
#[tauri::command]
pub fn github_open_issue(number: u64) -> Result<(), GithubError> {
    perihub_core::softmacro::inject::open_target(&issue_url(number)).map_err(|e| GithubError::github(e.to_string()))
}

#[cfg(test)]
mod opus_privacy_tests;
#[cfg(test)]
mod routing_tests;
#[cfg(test)]
mod tests;
