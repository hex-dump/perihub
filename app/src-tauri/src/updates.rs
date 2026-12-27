//! Updates on Windows. PeriHub asks GitHub for the latest release shortly after starting and then
//! once a day, and tells about a newer version in the tray and in the interface. As soon as it
//! finds one it downloads the installer into its cache folder and checks its signature, so that
//! "Update and restart" starts it at once; nothing is installed before that click. The installer
//! closes PeriHub and starts the new version, with its window (from the version after 0.7.0: the
//! installer is started by the version being replaced). On Windows, Scoop and the Microsoft Store update
//! their own packages: nothing is checked there. On Linux the AUR package updates with the system, but a
//! .deb, a .rpm, an AppImage or a Flatpak installed from a file never would: they get the same check
//! (the same `latest.json`, the same setting, nothing else is sent) and only a notice with a link to the
//! release page. Nothing is downloaded or installed (see [`notice_kind`]).

use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_updater::{Update, UpdaterExt};

use crate::AppState;

/// The package manager that installed PeriHub and updates it, if any. Scoop unpacks the installer
/// instead of running it and writes `manifest.json` and `install.json` next to the app: the
/// installer that PeriHub would run installs a second copy, outside Scoop. The Microsoft Store
/// updates its package itself.
pub fn package_manager() -> Option<&'static str> {
    static MANAGER: OnceLock<Option<&'static str>> = OnceLock::new();
    *MANAGER.get_or_init(|| {
        if crate::store::packaged() {
            return Some("Microsoft Store");
        }
        let exe = std::env::current_exe().ok()?;
        (cfg!(windows) && unpacked_by_scoop(exe.parent()?)).then_some("Scoop")
    })
}

fn unpacked_by_scoop(dir: &std::path::Path) -> bool {
    dir.join("manifest.json").is_file() && dir.join("install.json").is_file()
}

/// This build can update itself.
pub fn supported() -> bool {
    cfg!(windows) && package_manager().is_none()
}

/// How a Linux copy of PeriHub that nothing updates was installed: the release's files have no
/// repository behind them, so these copies stay on the version they were installed with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PackageKind {
    Deb,
    Rpm,
    Appimage,
    Flatpak,
}

/// What decides the [`PackageKind`], read from the system (see [`kind_from`]).
#[cfg_attr(not(target_os = "linux"), allow(dead_code))] // used on Linux and by the tests
struct InstallFacts<'a> {
    /// Running inside a Flatpak sandbox.
    flatpak: bool,
    /// Started from an AppImage (the `APPIMAGE` variable the AppImage runtime sets).
    appimage: bool,
    /// The program is where the packages put it (see [`in_package_path`]).
    in_usr: bool,
    /// The contents of /etc/os-release.
    os_release: &'a str,
}

/// The `ID` and `ID_LIKE` words of an os-release file.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))] // used on Linux and by the tests
fn os_ids(os_release: &str) -> Vec<String> {
    os_release
        .lines()
        .filter_map(|line| line.strip_prefix("ID_LIKE=").or_else(|| line.strip_prefix("ID=")))
        .flat_map(|value| {
            value
                .trim()
                .trim_matches(|c| c == '"' || c == '\'')
                .split_whitespace()
                .map(str::to_lowercase)
                .collect::<Vec<_>>()
        })
        .collect()
}

/// Which package a copy came from. The program at /usr/bin/perihub on a Debian-like system is the .deb, on
/// a Fedora- or SUSE-like one the .rpm; on any other system (Arch's package comes from the AUR, which
/// updates it) and for a copy anywhere else, under /usr/local too, nothing is guessed.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))] // used on Linux and by the tests
fn kind_from(facts: &InstallFacts) -> Option<PackageKind> {
    if facts.flatpak {
        return Some(PackageKind::Flatpak);
    }
    if facts.appimage {
        return Some(PackageKind::Appimage);
    }
    if !facts.in_usr {
        return None;
    }
    let ids = os_ids(facts.os_release);
    let has = |names: &[&str]| ids.iter().any(|id| names.contains(&id.as_str()));
    if has(&["debian", "ubuntu"]) {
        Some(PackageKind::Deb)
    } else if has(&["fedora", "rhel", "centos", "suse", "opensuse", "opensuse-leap", "opensuse-tumbleweed", "sles"]) {
        Some(PackageKind::Rpm)
    } else {
        None
    }
}

/// Whether the program is where the official .deb and .rpm put it.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))] // used on Linux and by the tests
fn in_package_path(exe: &std::path::Path) -> bool {
    // Exactly that file: under /usr/local, or anywhere else under /usr, it was put there by hand (a
    // `make install`, a tarball), and no package update applies to it. Linux names the program of a
    // process "… (deleted)" once a package update replaced its file while it runs.
    let exe = exe.to_str().map(|e| e.strip_suffix(" (deleted)").unwrap_or(e));
    exe == Some("/usr/bin/perihub")
}

/// Whether this process is the AppImage's own program, from what the AppImage runtime sets.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))] // used on Linux and by the tests
fn from_appimage(
    appimage: Option<&std::ffi::OsStr>,
    appdir: Option<&std::ffi::OsStr>,
    exe: Option<&std::path::Path>,
) -> bool {
    if appimage.is_none_or(|v| v.is_empty()) {
        return false;
    }
    // Every program an AppImage starts inherits its variables, PeriHub's .deb too when it is started from
    // a terminal of another AppImage: this one is the AppImage only when its program is inside its mount.
    match (appdir.filter(|d| !d.is_empty()), exe) {
        (Some(dir), Some(exe)) => exe.starts_with(dir),
        _ => true,
    }
}

/// How this copy was installed, if it is one that does not update itself and can only be told about
/// a new version: always `None` on Windows and macOS.
pub fn notice_kind() -> Option<PackageKind> {
    #[cfg(target_os = "linux")]
    {
        static KIND: OnceLock<Option<PackageKind>> = OnceLock::new();
        *KIND.get_or_init(|| {
            let os_release = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
            let exe = std::env::current_exe().ok();
            kind_from(&InstallFacts {
                flatpak: crate::flatpak::active(),
                appimage: from_appimage(
                    std::env::var_os("APPIMAGE").as_deref(),
                    std::env::var_os("APPDIR").as_deref(),
                    exe.as_deref(),
                ),
                in_usr: exe.as_deref().is_some_and(in_package_path),
                os_release: &os_release,
            })
        })
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}

const FIRST_CHECK: Duration = Duration::from_secs(10);
const CHECK_EVERY: Duration = Duration::from_secs(24 * 60 * 60);
/// The installer's NSIS option that starts PeriHub after installing it (see `checker`).
const START_AFTER_INSTALL: &str = "/R";

#[derive(Clone, PartialEq, Serialize)]
pub struct UpdateInfo {
    version: String,
    /// Set when this copy cannot install the update, only tell about it: how it was installed.
    notice: Option<PackageKind>,
}

impl UpdateInfo {
    fn of(update: &Update) -> Self {
        // Only a copy that cannot install updates gets a notice.
        let notice = if supported() { None } else { notice_kind() };
        UpdateInfo { version: update.version.clone(), notice }
    }
}

/// How far the download of the installer has gone, for the interface.
#[derive(Clone, Serialize)]
struct Progress {
    received: u64,
    total: Option<u64>,
}

/// Newer version found by the last check, if any, with what is needed to install it.
#[derive(Default)]
pub struct Available {
    /// PeriHub was started by the installer of an update: the window says so once.
    just_updated: Mutex<bool>,
    info: Mutex<Option<UpdateInfo>>,
    /// The update itself, so that installing it does not ask GitHub again.
    update: Mutex<Option<Update>>,
    /// Held while the installer is being downloaded: an install waits for a download on its way.
    downloading: tauri::async_runtime::Mutex<()>,
}

/// Asks GitHub for the latest release. The installer runs silently (`installMode` "quiet" in
/// tauri.conf.json): no installer window, PeriHub says what happens before and after. The installer
/// is a per-user one, so it needs no administrator rights. It runs with the plugin's own restart turned
/// off and `/R /ARGS --after-update` instead: the plugin would start PeriHub again with the
/// arguments it had, and a copy that autostart started with `--hidden` would come back without
/// its window, as if the update had not finished. Tauri's NSIS template starts PeriHub with what
/// follows `/ARGS` (`${GetOptions} $CMDLINE "/ARGS"`, as the plugin's own restart does), and
/// `--after-update` brings the window back even with "Always start hidden" on (see main.rs).
async fn find(app: &AppHandle) -> Result<Option<Update>, String> {
    if let Some(manager) = package_manager() {
        return Err(format!("PeriHub was installed with {manager}: update it from there"));
    }
    if !supported() && notice_kind().is_none() {
        return Err("on Linux, updates come from your packages".into());
    }
    let mut builder = app.updater_builder();
    if supported() {
        builder = builder.restart_after_install(false).installer_args([
            START_AFTER_INSTALL,
            "/ARGS",
            crate::AFTER_UPDATE_ARG,
        ]);
    }
    // Without installer arguments for a copy that only gets the notice: the update is never run.
    let updater = builder.build().map_err(|e| e.to_string())?;
    updater.check().await.map_err(|e| format!("cannot check for updates: {e}"))
}

/// Where the installer of `version` waits once downloaded.
fn installer_path(app: &AppHandle, version: &str) -> Option<PathBuf> {
    let dir = app.path().app_cache_dir().ok()?.join("updates");
    Some(dir.join(format!("PeriHub_{version}_update.bin")))
}

/// Downloads the installer of `update` and checks its signature, unless it is already in the cache
/// folder; installers of other versions are removed. Returns where it is.
async fn download(app: &AppHandle, update: &Update) -> Result<PathBuf, String> {
    let available = app.state::<Available>();
    let _downloading = available.downloading.lock().await;
    let path = installer_path(app, &update.version).ok_or("no cache folder")?;
    if let Ok(bytes) = std::fs::read(&path) {
        if update.verify(&bytes).is_ok() {
            return Ok(path);
        }
        log::warn!("the downloaded installer of PeriHub {} does not match its signature", update.version);
    }
    let dir = path.parent().ok_or("no cache folder")?;
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let _ = std::fs::remove_file(entry.path());
        }
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let (mut received, mut shown) = (0u64, u64::MAX);
    let bytes = update
        .download(
            |chunk, total| {
                received += chunk as u64;
                // About a hundred events for the whole download.
                let step = total.map_or(256 * 1024, |t| (t / 100).max(1));
                if received / step != shown {
                    shown = received / step;
                    let _ = app.emit("update-progress", Progress { received, total });
                }
            },
            || {},
        )
        .await
        .map_err(|e| format!("download failed: {e}"))?;
    let partial = path.with_extension("part");
    std::fs::write(&partial, &bytes)
        .and_then(|()| std::fs::rename(&partial, &path))
        .map_err(|e| format!("cannot save the installer: {e}"))?;
    log::info!("PeriHub {} downloaded, ready to install", update.version);
    Ok(path)
}

/// Remembers the result of a check; a version not seen before is announced in the tray and to
/// the interface, if it is open, and its installer is downloaded (not for a copy that only gets a
/// notice: it keeps no update to install). A check in the background also tells with a system
/// notification (see [`notify`]); "Check now" does not, its answer is already on the screen.
fn found(app: &AppHandle, update: Option<Update>, background: bool) {
    let state = app.state::<Available>();
    let info = update.as_ref().map(UpdateInfo::of);
    let installs = supported();
    let new = {
        let mut available = state.info.lock().unwrap();
        let new = info.is_some() && *available != info;
        *available = info.clone();
        new
    };
    *state.update.lock().unwrap() = update.clone().filter(|_| installs);
    if let (true, Some(info), Some(update)) = (new, info, update) {
        log::info!("PeriHub {} is available", info.version);
        crate::window::show_update(app, &info.version);
        let _ = app.emit("update-available", &info);
        notify(app, &info, background);
        if !installs {
            return;
        }
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            if let Err(error) = download(&app, &update).await {
                log::warn!("PeriHub {}: {error}", update.version);
            }
        });
    }
}

/// What the notification about a new version says: how to install it, or where to find it for a
/// copy that only gets a notice.
fn notification(info: &UpdateInfo, words: &crate::tray_text::Words) -> (String, String) {
    let title = crate::tray_text::fill(words.update_title, &[("version", &info.version)]);
    let body = if info.notice.is_some() { words.update_notice_body } else { words.update_body };
    (title, body.to_string())
}

/// Tells about a new version with a system notification, once per version: PeriHub starts with the
/// system and checks at every start, and the same news at every login would only be noise. With
/// `show` false (the user checked from Settings and sees the answer) the version only counts as told.
fn notify(app: &AppHandle, info: &UpdateInfo, show: bool) {
    use tauri_plugin_notification::NotificationExt;
    let state = app.state::<AppState>();
    let mut config = state.config.lock().unwrap();
    if config.update_notified.as_deref() == Some(info.version.as_str()) {
        return;
    }
    if show {
        let (title, body) = notification(info, crate::tray_text::words());
        if let Err(error) = app.notification().builder().title(title).body(body).show() {
            // Not marked as told: the next start tries again.
            log::warn!("cannot show a notification: {error}");
            return;
        }
    }
    config.update_notified = Some(info.version.clone());
    if let Err(error) = config.save() {
        log::warn!("cannot save the settings: {error}");
    }
}

/// Checks in the background, if the user did not turn it off in Settings.
pub fn watch(app: AppHandle) {
    if let Some(manager) = package_manager() {
        log::info!("installed with {manager}: updates come from it");
    }
    if let Some(kind) = notice_kind() {
        log::info!("installed as {kind:?}: PeriHub only tells about new versions");
    }
    if !supported() && notice_kind().is_none() {
        return;
    }
    // The installer of the version now running, downloaded before it was installed.
    if supported()
        && let Some(path) = installer_path(&app, &app.package_info().version.to_string())
    {
        let _ = std::fs::remove_file(path);
    }
    let spawned = thread::Builder::new().name("perihub-updates".into()).spawn(move || {
        thread::sleep(FIRST_CHECK);
        loop {
            if app.state::<AppState>().config.lock().unwrap().check_updates {
                match tauri::async_runtime::block_on(find(&app)) {
                    Ok(update) => found(&app, update, true),
                    Err(error) => log::warn!("{error}"),
                }
            }
            thread::sleep(CHECK_EVERY);
        }
    });
    if let Err(error) = spawned {
        log::warn!("update checks not started: {error}");
    }
}

/// Checks now ("Check now" in Settings).
#[tauri::command]
pub async fn update_check(app: AppHandle) -> Result<Option<UpdateInfo>, String> {
    let update = find(&app).await?;
    let info = update.as_ref().map(UpdateInfo::of);
    found(&app, update, false);
    Ok(info)
}

impl Available {
    /// Called at start when the installer of an update started PeriHub.
    pub fn started_by_update(&self) {
        *self.just_updated.lock().unwrap() = true;
    }
}

/// The version now running, the first time the window asks after an update installed it; then
/// nothing, so the message is shown once.
#[tauri::command]
pub fn update_just_installed(app: AppHandle, available: State<'_, Available>) -> Option<String> {
    std::mem::take(&mut *available.just_updated.lock().unwrap()).then(|| app.package_info().version.to_string())
}

/// Result of the last check, without asking GitHub again.
#[tauri::command]
pub fn update_available(available: State<'_, Available>) -> Option<UpdateInfo> {
    available.info.lock().unwrap().clone()
}

/// Installs the update found by the last check, with the installer already downloaded if it is
/// there: only without a check yet is GitHub asked again.
#[tauri::command]
pub async fn update_install(app: AppHandle) -> Result<(), String> {
    // A notice-only copy has nothing it may install: the new version comes from the release page.
    if !supported() {
        return Err(
            "this copy of PeriHub does not install updates: download the new version from its release page".into()
        );
    }
    let cached = app.state::<Available>().update.lock().unwrap().clone();
    let update = match cached {
        Some(update) => update,
        None => find(&app).await?.ok_or("PeriHub is already up to date")?,
    };
    let path = download(&app, &update).await?;
    let bytes = std::fs::read(&path).map_err(|e| format!("cannot read the installer: {e}"))?;
    log::info!("installing PeriHub {}", update.version);
    // The installer closes PeriHub without asking: give a Corsair mouse and a Logitech keyboard's
    // lights back first.
    let state = app.state::<crate::AppState>();
    let manager = state.manager.clone();
    let lighting = state.game_lighting.clone();
    let _ = tauri::async_runtime::spawn_blocking(move || {
        lighting.suspend(true);
        manager.release_corsair();
        manager.release_peripherals();
        manager.release_logitech(false);
    })
    .await;
    // The signature is checked again before the installer runs.
    if let Err(e) = update.install(bytes) {
        if !perihub_core::writes::read_only() {
            state.game_lighting.suspend(false);
        }
        return Err(format!("update failed: {e}"));
    }
    // On Windows the installer has already closed PeriHub; elsewhere start the new version.
    app.restart()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind(flatpak: bool, appimage: bool, in_usr: bool, os_release: &str) -> Option<PackageKind> {
        kind_from(&InstallFacts { flatpak, appimage, in_usr, os_release })
    }

    const DEBIAN: &str = "PRETTY_NAME=\"Debian GNU/Linux 12\"\nID=debian\nVERSION_ID=\"12\"\n";
    const MINT: &str = "NAME=\"Linux Mint\"\nID=linuxmint\nID_LIKE=\"ubuntu debian\"\n";
    const FEDORA: &str = "NAME=\"Fedora Linux\"\nID=fedora\nVERSION_ID=41\n";
    const TUMBLEWEED: &str = "ID=\"opensuse-tumbleweed\"\nID_LIKE=\"opensuse suse\"\n";
    const ARCH: &str = "NAME=\"CachyOS Linux\"\nID=cachyos\nID_LIKE=arch\n";

    #[test]
    fn a_package_under_usr_is_a_deb_or_an_rpm_by_the_system_it_runs_on() {
        assert_eq!(kind(false, false, true, DEBIAN), Some(PackageKind::Deb));
        assert_eq!(kind(false, false, true, MINT), Some(PackageKind::Deb));
        assert_eq!(kind(false, false, true, FEDORA), Some(PackageKind::Rpm));
        assert_eq!(kind(false, false, true, TUMBLEWEED), Some(PackageKind::Rpm));
    }

    #[test]
    fn what_a_package_manager_updates_gets_no_notice() {
        // The AUR package, and anything not under /usr (a build from the repository, a tarball).
        assert_eq!(kind(false, false, true, ARCH), None);
        assert_eq!(kind(false, false, true, ""), None);
        assert_eq!(kind(false, false, false, DEBIAN), None);
    }

    #[test]
    fn the_flatpak_and_the_appimage_are_known_by_how_they_run() {
        assert_eq!(kind(true, false, false, DEBIAN), Some(PackageKind::Flatpak));
        assert_eq!(kind(false, true, false, ARCH), Some(PackageKind::Appimage));
        // The AppImage runtime's own files are not under /usr of the system; on a Debian it still is the AppImage.
        assert_eq!(kind(false, true, true, DEBIAN), Some(PackageKind::Appimage));
    }

    fn path(text: &str) -> &std::path::Path {
        std::path::Path::new(text)
    }

    fn os(text: &str) -> Option<&std::ffi::OsStr> {
        Some(std::ffi::OsStr::new(text))
    }

    #[test]
    fn a_copy_somebody_put_under_usr_by_hand_is_not_the_package() {
        // Where the official .deb and .rpm put the program.
        assert!(in_package_path(path("/usr/bin/perihub")));
        // A "make install", a tarball unpacked in /usr/local, a copy in /usr/lib or /usr/share, a build in
        // a folder under /usr: nobody's package put them there, so no package update applies to them.
        for exe in [
            "/usr/local/bin/perihub",
            "/usr/local/perihub/perihub",
            "/usr/lib/perihub/perihub",
            "/usr/share/perihub/perihub",
            "/usr/src/perihub/target/release/perihub",
            "/usr/bin/other-name",
            "/usr/bin/perihub/perihub",
            "/usr/binperihub",
            "/home/someone/.local/bin/perihub",
            "/opt/perihub/perihub",
            "perihub",
        ] {
            assert!(!in_package_path(path(exe)), "{exe}");
            assert_eq!(kind(false, false, in_package_path(path(exe)), DEBIAN), None, "{exe}");
            assert_eq!(kind(false, false, in_package_path(path(exe)), FEDORA), None, "{exe}");
        }
    }

    /// Review: on Linux `current_exe` reads /proc/self/exe, which names a program that a package update replaced while it
    /// ran as "/usr/bin/perihub (deleted)". The kind is worked out on the first call (OnceLock), which for a PeriHub
    /// started hidden comes from the update check, 10 s after the start or later: the .deb that apt updated meanwhile is
    /// then taken for a copy put there by hand (the old `starts_with("/usr/")` matched it).
    #[test]
    fn review_the_package_program_replaced_while_it_runs_is_still_the_package() {
        assert!(in_package_path(path("/usr/bin/perihub (deleted)")));
    }

    #[test]
    fn an_appimage_is_the_program_inside_its_own_mount() {
        let mount = "/tmp/.mount_PeriHuAbCdEf";
        let inside = path("/tmp/.mount_PeriHuAbCdEf/usr/bin/perihub");
        assert!(from_appimage(os("/home/u/PeriHub.AppImage"), os(mount), Some(inside)));
        // The runtime of an older AppImage sets no APPDIR: APPIMAGE alone says it.
        assert!(from_appimage(os("/home/u/PeriHub.AppImage"), None, Some(inside)));
        assert!(from_appimage(os("/home/u/PeriHub.AppImage"), os(mount), None));
        // Not set, or empty.
        assert!(!from_appimage(None, os(mount), Some(inside)));
        assert!(!from_appimage(os(""), os(mount), Some(inside)));
        // PeriHub's .deb started from a terminal that another AppImage opened inherits that AppImage's
        // variables, but its program is not inside that mount: it is the .deb.
        let other = "/tmp/.mount_KittyXyZ123";
        assert!(!from_appimage(os("/home/u/Kitty.AppImage"), os(other), Some(path("/usr/bin/perihub"))));
        assert_eq!(
            kind(
                false,
                from_appimage(os("/home/u/Kitty.AppImage"), os(other), Some(path("/usr/bin/perihub"))),
                in_package_path(path("/usr/bin/perihub")),
                DEBIAN
            ),
            Some(PackageKind::Deb)
        );
        // A mount whose name only starts like the other one is not inside it.
        assert!(!from_appimage(os("/x.AppImage"), os("/tmp/.mount_A"), Some(path("/tmp/.mount_AB/usr/bin/perihub"))));
    }

    #[test]
    fn the_kind_is_sent_to_the_interface_in_lowercase() {
        let info = UpdateInfo { version: "0.13.0".into(), notice: Some(PackageKind::Appimage) };
        assert_eq!(serde_json::to_string(&info).unwrap(), r#"{"version":"0.13.0","notice":"appimage"}"#);
        let none = UpdateInfo { version: "0.13.0".into(), notice: None };
        assert_eq!(serde_json::to_string(&none).unwrap(), r#"{"version":"0.13.0","notice":null}"#);
    }

    #[test]
    fn scoop_install_is_recognized_by_its_files() {
        let dir = std::env::temp_dir().join(format!("perihub-scoop-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("perihub.exe"), b"").unwrap();
        std::fs::write(dir.join("manifest.json"), b"{}").unwrap();
        assert!(!unpacked_by_scoop(&dir));
        std::fs::write(dir.join("install.json"), b"{}").unwrap();
        assert!(unpacked_by_scoop(&dir));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_notification_says_how_to_get_the_new_version() {
        let words = crate::tray_text::words();
        let installs = UpdateInfo { version: "0.15.0".into(), notice: None };
        let (title, body) = notification(&installs, words);
        assert!(title.contains("0.15.0"), "{title}");
        assert_eq!(body, words.update_body);
        let notice = UpdateInfo { version: "0.15.0".into(), notice: Some(PackageKind::Deb) };
        assert_eq!(notification(&notice, words).1, words.update_notice_body);
    }
}
