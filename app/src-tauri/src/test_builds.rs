//! Direct download of active test builds from the rolling `test-builds` prerelease, without
//! requiring a GitHub sign-in.
//!
//! Only the hardcoded GitHub release URLs are ever contacted. Every downloaded file is written
//! atomically (`.part` then rename) into the user's Downloads folder, checked against the SHA-256
//! listed in `test-builds-manifest.json`, and recorded in an in-memory whitelist so `test_builds_open`
//! can only open files downloaded in this session. Nothing is ever executed automatically.

use std::collections::HashSet;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use sha2::Digest as _;
use tauri::State;

pub const MANIFEST_URL: &str =
    "https://github.com/hex-dump/perihub/releases/download/test-builds/test-builds-manifest.json";
pub const DOWNLOAD_PREFIX: &str = "https://github.com/hex-dump/perihub/releases/download/test-builds/";
pub const RELEASE_PAGE_URL: &str = "https://github.com/hex-dump/perihub/releases/tag/test-builds";

const MANIFEST_SCHEMA_VERSION: u32 = 1;
const MAX_MANIFEST_BYTES: usize = 2 * 1024 * 1024;
const MAX_ASSET_BYTES: u64 = 512 * 1024 * 1024;

static PART_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TestBuildAsset {
    pub name: String,
    pub kind: String,
    pub url: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TestBuildEntry {
    pub branch: String,
    pub commit: String,
    pub built_at: String,
    #[serde(default)]
    pub issues: Vec<u64>,
    #[serde(default)]
    pub usb_ids: Vec<String>,
    #[serde(default)]
    pub run_url: String,
    #[serde(default)]
    pub assets: Vec<TestBuildAsset>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
struct Manifest {
    v: u32,
    #[serde(default)]
    builds: Vec<TestBuildEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TestBuildsList {
    pub builds: Vec<TestBuildEntry>,
    pub os: &'static str,
    pub package_kind: Option<crate::updates::PackageKind>,
    pub store_packaged: bool,
    pub flatpak: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DownloadedBuild {
    pub path: String,
    pub filename: String,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum OpenAction {
    Folder(PathBuf),
    Installer(PathBuf),
}

pub struct TestBuilds {
    manifest_url: String,
    download_prefix: String,
    download_dir_override: Option<PathBuf>,
    client: Option<reqwest::Client>,
    downloaded: Mutex<HashSet<PathBuf>>,
}

impl TestBuilds {
    pub fn new() -> Self {
        Self::build(MANIFEST_URL.into(), DOWNLOAD_PREFIX.into(), None, false)
    }

    fn build(
        manifest_url: String,
        download_prefix: String,
        download_dir_override: Option<PathBuf>,
        allow_loopback_http: bool,
    ) -> Self {
        // Match github.rs: reqwest uses rustls without a default provider compiled in.
        if rustls::crypto::CryptoProvider::get_default().is_none() {
            #[allow(deprecated)]
            let _ = rustls::crypto::ring::default_provider().install_default();
        }
        let redirect = reqwest::redirect::Policy::custom(move |attempt| {
            if attempt.previous().len() >= 5 {
                return attempt.error("too many redirects");
            }
            let url = attempt.url();
            let allowed = url.scheme() == "https"
                || (allow_loopback_http && url.scheme() == "http" && url.host_str() == Some("127.0.0.1"));
            if allowed { attempt.follow() } else { attempt.error("refused redirect to a non-HTTPS address") }
        });
        let client = reqwest::Client::builder()
            .redirect(redirect)
            .user_agent(concat!("PeriHub/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(Duration::from_secs(15))
            .timeout(Duration::from_secs(180))
            .build()
            .ok();
        TestBuilds {
            manifest_url,
            download_prefix,
            download_dir_override,
            client,
            downloaded: Mutex::new(HashSet::new()),
        }
    }

    fn client(&self) -> Result<&reqwest::Client, String> {
        self.client.as_ref().ok_or_else(|| "HTTP client unavailable".to_string())
    }

    fn lock_downloaded(&self) -> std::sync::MutexGuard<'_, HashSet<PathBuf>> {
        self.downloaded.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn target_dir(&self) -> PathBuf {
        if let Some(dir) = &self.download_dir_override {
            return dir.clone();
        }
        dirs::download_dir()
            .or_else(|| dirs::home_dir().map(|h| h.join("Downloads")))
            .unwrap_or_else(|| std::env::temp_dir().join("perihub-test-builds"))
    }

    async fn fetch_manifest_raw(&self) -> Result<Option<String>, String> {
        let mut response = self
            .client()?
            .get(&self.manifest_url)
            .header("Accept", "application/json")
            .send()
            .await
            .map_err(|e| format!("could not reach GitHub: {}", e.without_url()))?;
        let status = response.status();
        if status.as_u16() == 404 {
            return Ok(None);
        }
        if !status.is_success() {
            return Err(format!("GitHub answered {}", status.as_u16()));
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|e| format!("download failed: {}", e.without_url()))? {
            if bytes.len().saturating_add(chunk.len()) > MAX_MANIFEST_BYTES {
                return Err("test builds manifest is too large".into());
            }
            bytes.extend_from_slice(&chunk);
        }
        let body = String::from_utf8(bytes).map_err(|_| "test builds manifest is not valid UTF-8".to_string())?;
        Ok(Some(body))
    }

    pub async fn list(&self) -> Result<TestBuildsList, String> {
        let builds = match self.fetch_manifest_raw().await? {
            None => Vec::new(),
            Some(body) => parse_manifest_filtered(&body, &self.download_prefix)?,
        };
        Ok(TestBuildsList {
            builds,
            os: std::env::consts::OS,
            package_kind: crate::updates::notice_kind(),
            store_packaged: crate::store::packaged(),
            flatpak: is_flatpak(),
        })
    }

    pub async fn download(&self, branch: &str, asset_name: &str) -> Result<DownloadedBuild, String> {
        if !is_safe_filename(asset_name) {
            return Err("invalid test build file name".into());
        }
        let raw =
            self.fetch_manifest_raw().await?.ok_or_else(|| "no test builds are published right now".to_string())?;
        let manifest = parse_manifest_strict(&raw)?;
        let asset = find_asset(&manifest, branch, asset_name)
            .ok_or_else(|| "test build file was not found in the manifest".to_string())?;
        validate_asset(asset, &self.download_prefix)?;

        let dir = self.target_dir();
        std::fs::create_dir_all(&dir).map_err(|e| format!("cannot create download folder {}: {e}", dir.display()))?;
        let final_path = dir.join(&asset.name);
        let nonce = PART_COUNTER.fetch_add(1, Ordering::Relaxed);
        let partial_path = dir.join(format!("{}.{}.{nonce}.part", asset.name, std::process::id()));

        let download_result = self.download_to_part(asset, &partial_path).await;
        if let Err(err) = download_result {
            let _ = std::fs::remove_file(&partial_path);
            return Err(err);
        }

        if let Err(err) = std::fs::rename(&partial_path, &final_path) {
            let _ = std::fs::remove_file(&partial_path);
            return Err(format!("cannot save {}: {err}", final_path.display()));
        }

        let canonical = std::fs::canonicalize(&final_path).unwrap_or_else(|_| final_path.clone());
        let sha256 = asset.sha256.to_ascii_lowercase();
        let path_str = canonical.display().to_string();
        self.lock_downloaded().insert(canonical);
        Ok(DownloadedBuild { path: path_str, filename: asset.name.clone(), sha256 })
    }

    async fn download_to_part(&self, asset: &TestBuildAsset, partial_path: &Path) -> Result<(), String> {
        let mut response =
            self.client()?.get(&asset.url).send().await.map_err(|e| format!("download failed: {}", e.without_url()))?;
        let status = response.status();
        if !status.is_success() {
            return Err(format!("GitHub answered {}", status.as_u16()));
        }
        let mut file = std::fs::File::create(partial_path)
            .map_err(|e| format!("cannot create {}: {e}", partial_path.display()))?;
        let mut hasher = sha2::Sha256::new();
        let mut total: u64 = 0;
        while let Some(chunk) = response.chunk().await.map_err(|e| format!("download failed: {}", e.without_url()))? {
            total = total.checked_add(chunk.len() as u64).ok_or_else(|| "file size overflow".to_string())?;
            if total > MAX_ASSET_BYTES {
                return Err("test build file exceeds the maximum allowed size".into());
            }
            if asset.size > 0 && total > asset.size {
                return Err("downloaded file is larger than listed in the manifest".into());
            }
            file.write_all(&chunk).map_err(|e| format!("cannot write {}: {e}", partial_path.display()))?;
            hasher.update(&chunk);
        }
        file.flush().map_err(|e| format!("cannot finish writing {}: {e}", partial_path.display()))?;
        drop(file);

        if asset.size > 0 && total != asset.size {
            return Err(format!("downloaded size ({total} bytes) does not match manifest ({} bytes)", asset.size));
        }
        let actual = hex_lower(&hasher.finalize());
        if !actual.eq_ignore_ascii_case(&asset.sha256) {
            return Err(format!("SHA-256 mismatch: expected {}, got {actual}", asset.sha256.to_ascii_lowercase()));
        }
        Ok(())
    }

    fn resolve_open(&self, path: &str, run_installer: bool, is_windows: bool) -> Result<OpenAction, String> {
        let candidate = PathBuf::from(path);
        let allowed = self.lock_downloaded();
        let matched = allowed.get(&candidate).cloned().or_else(|| {
            let canonical = std::fs::canonicalize(&candidate).ok()?;
            allowed.get(&canonical).cloned()
        });
        let Some(whitelisted) = matched else {
            return Err("refused to open a file that was not downloaded by PeriHub in this session".into());
        };
        drop(allowed);

        if !whitelisted.is_file() {
            return Err("the downloaded file no longer exists".into());
        }
        let is_exe = whitelisted.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("exe"));
        if run_installer && is_windows && is_exe {
            Ok(OpenAction::Installer(whitelisted))
        } else {
            let parent =
                whitelisted.parent().ok_or_else(|| "cannot determine download folder".to_string())?.to_path_buf();
            Ok(OpenAction::Folder(parent))
        }
    }
}

impl Default for TestBuilds {
    fn default() -> Self {
        Self::new()
    }
}

fn is_flatpak() -> bool {
    #[cfg(target_os = "linux")]
    {
        crate::flatpak::active()
    }
    #[cfg(not(target_os = "linux"))]
    {
        false
    }
}

fn hex_lower(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(DIGITS[(b >> 4) as usize] as char);
        out.push(DIGITS[(b & 0x0f) as usize] as char);
    }
    out
}

pub fn is_safe_filename(name: &str) -> bool {
    if name.is_empty() || name.len() > 200 || name == "." || name == ".." || name.contains("..") {
        return false;
    }
    if name.starts_with('.') || name.ends_with(['.', ' ']) {
        return false;
    }
    name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
}

pub fn is_valid_sha256(digest: &str) -> bool {
    digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit())
}

pub fn is_trusted_asset_url(url: &str, expected_prefix: &str, asset_name: &str) -> bool {
    is_safe_filename(asset_name)
        && url.starts_with(expected_prefix)
        && url.len() == expected_prefix.len() + asset_name.len()
        && &url[expected_prefix.len()..] == asset_name
}

fn validate_asset(asset: &TestBuildAsset, expected_prefix: &str) -> Result<(), String> {
    if !is_safe_filename(&asset.name) {
        return Err("invalid test build file name in manifest".into());
    }
    if !is_valid_sha256(&asset.sha256) {
        return Err("invalid SHA-256 checksum in manifest".into());
    }
    if !is_trusted_asset_url(&asset.url, expected_prefix, &asset.name) {
        return Err("refused untrusted download URL in manifest".into());
    }
    Ok(())
}

fn parse_manifest_strict(body: &str) -> Result<Manifest, String> {
    let manifest: Manifest =
        serde_json::from_str(body).map_err(|e| format!("could not read test builds manifest: {e}"))?;
    if manifest.v != MANIFEST_SCHEMA_VERSION {
        return Err(format!("unsupported test builds manifest version {}", manifest.v));
    }
    Ok(manifest)
}

fn parse_manifest_filtered(body: &str, expected_prefix: &str) -> Result<Vec<TestBuildEntry>, String> {
    let manifest = parse_manifest_strict(body)?;
    Ok(manifest
        .builds
        .into_iter()
        .map(|mut build| {
            build.assets.retain(|asset| validate_asset(asset, expected_prefix).is_ok());
            build
        })
        .collect())
}

fn find_asset<'a>(manifest: &'a Manifest, branch: &str, asset_name: &str) -> Option<&'a TestBuildAsset> {
    manifest.builds.iter().find(|b| b.branch == branch).and_then(|b| b.assets.iter().find(|a| a.name == asset_name))
}

fn open_folder(dir: &Path) -> Result<(), String> {
    let program = if cfg!(windows) { "explorer" } else { "xdg-open" };
    let mut child = std::process::Command::new(program)
        .arg(dir)
        .spawn()
        .map_err(|e| format!("cannot open {}: {e}", dir.display()))?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

#[tauri::command]
pub async fn test_builds_list(state: State<'_, TestBuilds>) -> Result<TestBuildsList, String> {
    state.list().await
}

#[tauri::command]
pub async fn test_builds_download(
    state: State<'_, TestBuilds>,
    branch: String,
    asset_name: String,
) -> Result<DownloadedBuild, String> {
    state.download(&branch, &asset_name).await
}

#[tauri::command]
pub fn test_builds_open(state: State<'_, TestBuilds>, path: String, run_installer: bool) -> Result<(), String> {
    match state.resolve_open(&path, run_installer, cfg!(windows))? {
        OpenAction::Installer(exe) => {
            perihub_core::softmacro::inject::open_target(&exe.display().to_string()).map_err(|e| e.to_string())
        }
        OpenAction::Folder(dir) => open_folder(&dir),
    }
}

#[tauri::command]
pub fn test_builds_open_release() -> Result<(), String> {
    perihub_core::softmacro::inject::open_target(RELEASE_PAGE_URL).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::thread;

    static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

    struct TempDir(PathBuf);
    impl TempDir {
        fn new() -> Self {
            let n = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!("perihub-test-builds-unit-{}-{n}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            TempDir(dir)
        }
        fn path(&self) -> &Path {
            &self.0
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn sha256_hex(data: &[u8]) -> String {
        hex_lower(&sha2::Sha256::digest(data))
    }

    fn spawn_server(routes: Vec<(String, u16, Vec<u8>)>) -> (String, thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let base = format!("http://{addr}");
        let routes = Arc::new(routes);
        let handle = thread::spawn(move || {
            for stream in listener.incoming().take(routes.len().max(1)) {
                let Ok(mut stream) = stream else { break };
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                let path = req.lines().next().and_then(|l| l.split_whitespace().nth(1)).unwrap_or("");
                let (status, body) = routes
                    .iter()
                    .find(|(p, _, _)| p == path)
                    .map(|(_, s, b)| (*s, b.clone()))
                    .unwrap_or((404, b"not found".to_vec()));
                let reason = match status {
                    200 => "OK",
                    404 => "Not Found",
                    500 => "Internal Server Error",
                    _ => "Error",
                };
                let header = format!(
                    "HTTP/1.1 {status} {reason}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(header.as_bytes());
                let _ = stream.write_all(&body);
                let _ = stream.flush();
            }
        });
        (base, handle)
    }

    fn manifest_json(prefix: &str, name: &str, url: &str, size: usize, sha256: &str) -> Vec<u8> {
        serde_json::json!({
            "v": 1,
            "updated_at": "2026-12-26T12:00:00Z",
            "builds": [
                {
                    "branch": "test/asus-miku-509",
                    "commit": "abcdef1234567890abcdef1234567890abcdef12",
                    "built_at": "2026-12-26T12:00:00Z",
                    "issues": [509],
                    "usb_ids": ["0b05:1c56"],
                    "run_url": "https://github.com/hex-dump/perihub/actions/runs/42",
                    "assets": [
                        {
                            "name": name,
                            "kind": "windows-nsis",
                            "url": url,
                            "size": size,
                            "sha256": sha256,
                        },
                        {
                            "name": "evil.exe",
                            "kind": "windows-nsis",
                            "url": format!("https://evil.example/{prefix}"),
                            "size": 10,
                            "sha256": sha256,
                        }
                    ]
                }
            ]
        })
        .to_string()
        .into_bytes()
    }

    #[test]
    fn filename_and_url_validation_block_traversal_and_untrusted_hosts() {
        for bad in ["", ".", "..", "../a.exe", "a/b.exe", "a\\b.exe", "C:a.exe", ".hidden", "a.exe ", "a\nb.exe"] {
            assert!(!is_safe_filename(bad), "should reject {bad:?}");
        }
        assert!(is_safe_filename("perihub-test-fix-abcdef1-x64-setup.exe"));
        assert!(is_trusted_asset_url(
            "https://github.com/hex-dump/perihub/releases/download/test-builds/a.exe",
            DOWNLOAD_PREFIX,
            "a.exe"
        ));
        assert!(!is_trusted_asset_url(
            "https://github.com/hex-dump/perihub/releases/download/test-builds/a.exe?x=1",
            DOWNLOAD_PREFIX,
            "a.exe"
        ));
        assert!(!is_trusted_asset_url("https://example.com/a.exe", DOWNLOAD_PREFIX, "a.exe"));
        assert!(!is_trusted_asset_url(
            "https://github.com/hex-dump/perihub/releases/download/test-builds/other.exe",
            DOWNLOAD_PREFIX,
            "a.exe"
        ));
    }

    #[test]
    fn manifest_parser_filters_untrusted_assets_and_rejects_bad_schema() {
        let sha = sha256_hex(b"ok");
        let raw = String::from_utf8(manifest_json(
            "x",
            "perihub-test-a-abcdef1-x64-setup.exe",
            &format!("{DOWNLOAD_PREFIX}perihub-test-a-abcdef1-x64-setup.exe"),
            2,
            &sha,
        ))
        .unwrap();
        let builds = parse_manifest_filtered(&raw, DOWNLOAD_PREFIX).unwrap();
        assert_eq!(builds.len(), 1);
        assert_eq!(builds[0].assets.len(), 1);
        assert_eq!(builds[0].assets[0].name, "perihub-test-a-abcdef1-x64-setup.exe");
        assert!(parse_manifest_filtered(r#"{"v":2,"builds":[]}"#, DOWNLOAD_PREFIX).is_err());
    }

    #[test]
    fn list_returns_empty_on_404_and_errors_on_500() {
        tauri::async_runtime::block_on(async {
            let (base, handle) = spawn_server(vec![("/test-builds-manifest.json".into(), 404, b"".to_vec())]);
            let tb = TestBuilds::build(format!("{base}/test-builds-manifest.json"), format!("{base}/"), None, true);
            let list = tb.list().await.unwrap();
            assert!(list.builds.is_empty());
            handle.join().unwrap();

            let (base, handle) = spawn_server(vec![("/test-builds-manifest.json".into(), 500, b"boom".to_vec())]);
            let tb = TestBuilds::build(format!("{base}/test-builds-manifest.json"), format!("{base}/"), None, true);
            assert!(tb.list().await.unwrap_err().contains("500"));
            handle.join().unwrap();
        });
    }

    #[test]
    fn download_blocks_traversal_and_untrusted_urls() {
        tauri::async_runtime::block_on(async {
            let tmp = TempDir::new();
            let sha = sha256_hex(b"hello");
            let manifest = manifest_json(
                "evil.exe",
                "perihub-test-a-abcdef1-x64-setup.exe",
                "https://evil.example/perihub-test-a-abcdef1-x64-setup.exe",
                5,
                &sha,
            );
            let (base, handle) = spawn_server(vec![("/m.json".into(), 200, manifest)]);
            let tb =
                TestBuilds::build(format!("{base}/m.json"), format!("{base}/"), Some(tmp.path().to_path_buf()), true);
            assert!(tb.download("test/asus-miku-509", "../evil.exe").await.is_err());
            assert!(tb.download("test/asus-miku-509", "a/b.exe").await.is_err());
            let err = tb.download("test/asus-miku-509", "perihub-test-a-abcdef1-x64-setup.exe").await.unwrap_err();
            assert!(err.contains("untrusted"), "{err}");
            handle.join().unwrap();
        });
    }

    #[test]
    fn download_verifies_sha256_atomically_and_whitelists_for_open() {
        tauri::async_runtime::block_on(async {
            let tmp = TempDir::new();
            let payload = b"installer-bytes-12345".to_vec();
            let sha = sha256_hex(&payload);
            let name = "perihub-test-asus-miku-509-abcdef1-x64-setup.exe";
            let (listener_base, handle) = {
                let listener = TcpListener::bind("127.0.0.1:0").unwrap();
                let addr = listener.local_addr().unwrap();
                let base = format!("http://{addr}");
                let manifest = manifest_json("x", name, &format!("{base}/{name}"), payload.len(), &sha);
                let payload_clone = payload.clone();
                let name_owned = name.to_string();
                let h = thread::spawn(move || {
                    for _ in 0..2 {
                        let (mut stream, _) = listener.accept().unwrap();
                        let mut buf = [0u8; 4096];
                        let n = stream.read(&mut buf).unwrap_or(0);
                        let req = String::from_utf8_lossy(&buf[..n]);
                        let path = req.lines().next().and_then(|l| l.split_whitespace().nth(1)).unwrap_or("");
                        let body = if path == "/m.json" {
                            manifest.clone()
                        } else if path == format!("/{name_owned}") {
                            payload_clone.clone()
                        } else {
                            Vec::new()
                        };
                        let header =
                            format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                        stream.write_all(header.as_bytes()).unwrap();
                        stream.write_all(&body).unwrap();
                    }
                });
                (base, h)
            };

            let tb = TestBuilds::build(
                format!("{listener_base}/m.json"),
                format!("{listener_base}/"),
                Some(tmp.path().to_path_buf()),
                true,
            );
            let done = tb.download("test/asus-miku-509", name).await.unwrap();
            assert_eq!(done.filename, name);
            assert_eq!(done.sha256, sha);
            assert_eq!(std::fs::read(&done.path).unwrap(), payload);
            // No .part file left behind.
            let entries: Vec<_> = std::fs::read_dir(tmp.path())
                .unwrap()
                .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .collect();
            assert_eq!(entries, vec![name]);

            // Whitelist checks:
            assert!(tb.resolve_open("/tmp/not-downloaded.exe", false, false).is_err());
            assert_eq!(
                tb.resolve_open(&done.path, false, true).unwrap(),
                OpenAction::Folder(std::fs::canonicalize(tmp.path()).unwrap())
            );
            // Installer runs only on Windows when explicitly asked.
            assert_eq!(
                tb.resolve_open(&done.path, true, false).unwrap(),
                OpenAction::Folder(std::fs::canonicalize(tmp.path()).unwrap())
            );
            assert_eq!(
                tb.resolve_open(&done.path, true, true).unwrap(),
                OpenAction::Installer(PathBuf::from(&done.path))
            );
            handle.join().unwrap();
        });
    }

    #[test]
    fn download_deletes_file_and_skips_whitelist_on_sha256_mismatch() {
        tauri::async_runtime::block_on(async {
            let tmp = TempDir::new();
            let payload = b"corrupted-bytes".to_vec();
            let wrong_sha = sha256_hex(b"expected-different-bytes");
            let name = "perihub-test-asus-miku-509-abcdef1-x64-setup.exe";
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let addr = listener.local_addr().unwrap();
            let base = format!("http://{addr}");
            let manifest = manifest_json("x", name, &format!("{base}/{name}"), payload.len(), &wrong_sha);
            let payload_clone = payload.clone();
            let h = thread::spawn(move || {
                for _ in 0..2 {
                    let (mut stream, _) = listener.accept().unwrap();
                    let mut buf = [0u8; 4096];
                    let n = stream.read(&mut buf).unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let path = req.lines().next().and_then(|l| l.split_whitespace().nth(1)).unwrap_or("");
                    let body = if path == "/m.json" { manifest.clone() } else { payload_clone.clone() };
                    let header =
                        format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                    stream.write_all(header.as_bytes()).unwrap();
                    stream.write_all(&body).unwrap();
                }
            });

            let tb =
                TestBuilds::build(format!("{base}/m.json"), format!("{base}/"), Some(tmp.path().to_path_buf()), true);
            let err = tb.download("test/asus-miku-509", name).await.unwrap_err();
            assert!(err.contains("SHA-256 mismatch"), "{err}");
            assert_eq!(std::fs::read_dir(tmp.path()).unwrap().count(), 0);
            assert!(tb.resolve_open(&tmp.path().join(name).display().to_string(), false, true).is_err());
            h.join().unwrap();
        });
    }
}
