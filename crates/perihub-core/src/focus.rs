//! Which app is in focus, for app profiles. Only the app's identifier is read, never window titles.
//!
//! Linux: Hyprland's event socket; on KDE Plasma a KWin script of PeriHub's own ([`kwin`]); on
//! GNOME, PeriHub's own Shell extension ([`gnome`]). Other desktops do not tell apps which window
//! is focused.
//! Windows: the executable of the foreground window, checked twice a second.

use std::thread;

use serde::Serialize;

#[cfg(target_os = "linux")]
mod gnome;
#[cfg(target_os = "linux")]
mod kwin;

/// Whether the focused app can be detected here.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FocusSupport {
    Supported {
        desktop: &'static str,
    },
    Unsupported {
        reason: &'static str,
    },
    /// Possible after a one-time step the user starts with a button labelled `action`, see [`setup`].
    Setup {
        desktop: &'static str,
        reason: &'static str,
        action: &'static str,
    },
    /// Possible after the user runs `command` outside the sandbox (GNOME in the Flatpak, which may
    /// not install the extension itself) and logs in again.
    HostCommand {
        desktop: &'static str,
        reason: &'static str,
        command: String,
    },
}

pub fn support() -> FocusSupport {
    #[cfg(target_os = "linux")]
    if hyprland::socket_dir().is_none() {
        if let Some(support) = kwin::support() {
            return support;
        }
        if gnome::detected() {
            return gnome::support();
        }
        return FocusSupport::Unsupported {
            reason: "On Linux, detecting the app in focus works on Hyprland, KDE Plasma and GNOME only for now.",
        };
    }
    FocusSupport::Supported { desktop: if cfg!(windows) { "Windows" } else { "Hyprland" } }
}

/// The app in focus.
#[derive(Clone, PartialEq, Eq)]
pub struct Focus {
    /// Its identifier, in lowercase: the window class on Linux, the executable name on Windows.
    pub app: String,
    /// Windows: where its program is, because two may share a file name. Only to match the folder of a rule: never
    /// logged nor given to the interface.
    pub(crate) path: Option<String>,
}

impl Focus {
    /// The program at this Windows path.
    #[cfg(any(windows, test))]
    pub(crate) fn at(path: &str) -> Self {
        let path = crate::apps::plain(path);
        Self { app: path.rsplit('\\').next().unwrap_or_default().to_string(), path: Some(path) }
    }
}

impl From<String> for Focus {
    fn from(app: String) -> Self {
        Self { app, path: None }
    }
}

/// Starts watching in the background. `on_change` gets the app in focus. Returns `false` if not supported.
pub fn watch(#[allow(unused_mut)] mut on_change: impl FnMut(Option<Focus>) + Send + 'static) -> bool {
    #[cfg(target_os = "linux")]
    let on_change = move |app: Option<String>| on_change(app.map(Focus::from));
    #[cfg(target_os = "linux")]
    let run: Box<dyn FnOnce() + Send> = if let Some(dir) = hyprland::socket_dir() {
        Box::new(move || hyprland::run(dir, on_change))
    } else if kwin::on_plasma() {
        return kwin::watch(on_change);
    } else if gnome::detected() {
        Box::new(move || gnome::run(on_change))
    } else {
        return false;
    };
    #[cfg(windows)]
    let run = move || windows::run(on_change);
    thread::Builder::new().name("perihub-focus".into()).spawn(run).is_ok()
}

#[cfg(windows)]
pub use windows::open_programs;

/// Undoes what watching left on the desktop (the KWin script), when PeriHub quits. Nothing to undo
/// elsewhere: GNOME's extension stays installed, it is the user's.
pub fn stop() {
    #[cfg(target_os = "linux")]
    kwin::stop();
}

/// Runs the one-time step a [`FocusSupport::Setup`] offers. Returns what to tell the user.
pub fn setup() -> Result<String, String> {
    #[cfg(target_os = "linux")]
    if hyprland::socket_dir().is_none() && gnome::detected() {
        return gnome::setup();
    }
    Err("Nothing needs to be set up here.".into())
}

#[cfg(target_os = "linux")]
pub(crate) mod hyprland {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::os::unix::net::UnixStream;
    use std::path::{Path, PathBuf};
    use std::thread;
    use std::time::Duration;

    const RETRY: Duration = Duration::from_secs(3);

    pub fn socket_dir() -> Option<PathBuf> {
        let signature = std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE")?;
        let runtime = std::env::var_os("XDG_RUNTIME_DIR")?;
        Some(PathBuf::from(runtime).join("hypr").join(signature))
    }

    fn app_id(class: &str) -> Option<String> {
        let class = class.trim();
        (!class.is_empty()).then(|| class.to_lowercase())
    }

    /// Asks Hyprland's command socket, e.g. `j/devices`, and returns its JSON reply.
    pub(crate) fn request(dir: &Path, command: &str) -> Option<serde_json::Value> {
        let mut stream = UnixStream::connect(dir.join(".socket.sock")).ok()?;
        stream.write_all(command.as_bytes()).ok()?;
        let mut reply = String::new();
        stream.read_to_string(&mut reply).ok()?;
        serde_json::from_str(&reply).ok()
    }

    /// Class of the window focused right now, asked on the command socket.
    fn current(dir: &Path) -> Option<String> {
        let window = request(dir, "j/activewindow")?;
        app_id(window.get("class")?.as_str()?)
    }

    /// Parses an `activewindow>>CLASS,TITLE` event (the class has no commas, the title may).
    pub fn parse_event(line: &str) -> Option<Option<String>> {
        let rest = line.strip_prefix("activewindow>>")?;
        Some(app_id(rest.split(',').next().unwrap_or("")))
    }

    pub fn run(dir: PathBuf, mut on_change: impl FnMut(Option<String>)) {
        loop {
            if let Ok(events) = UnixStream::connect(dir.join(".socket2.sock")) {
                on_change(current(&dir));
                for line in BufReader::new(events).lines() {
                    let Ok(line) = line else { break };
                    if let Some(app) = parse_event(&line) {
                        on_change(app);
                    }
                }
            }
            // Hyprland is restarting, or the socket went away: try again later.
            thread::sleep(RETRY);
        }
    }

    #[cfg(test)]
    mod tests {
        use super::parse_event;

        #[test]
        fn parses_active_window_events() {
            assert_eq!(
                parse_event("activewindow>>Steam_App_730,Counter-Strike 2, live"),
                Some(Some("steam_app_730".into()))
            );
            assert_eq!(parse_event("activewindow>>,"), Some(None));
            assert_eq!(parse_event("activewindowv2>>5589200da7c0"), None);
            assert_eq!(parse_event("windowtitle>>5589200da7c0"), None);
        }
    }
}

#[cfg(windows)]
mod windows {
    use std::thread;
    use std::time::Duration;

    use windows_sys::Win32::Foundation::{CloseHandle, HWND};
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GW_OWNER, GetForegroundWindow, GetWindow, GetWindowTextLengthW, GetWindowThreadProcessId,
        IsWindowVisible,
    };
    use windows_sys::core::BOOL;

    use super::Focus;

    const POLL: Duration = Duration::from_millis(500);

    /// The program of a window.
    fn program_of(window: HWND) -> Option<String> {
        // SAFETY: plain Win32 calls; the buffer and its length are passed together and the
        // process handle is closed before returning.
        unsafe {
            if window.is_null() {
                return None;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(window, &mut pid);
            if pid == 0 {
                return None;
            }
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if process.is_null() {
                return None;
            }
            // 32768 is the longest path Windows has: a game in a deep folder does not fit in MAX_PATH.
            let mut path = vec![0u16; 32768];
            let mut len = path.len() as u32;
            let ok = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, path.as_mut_ptr(), &mut len);
            CloseHandle(process);
            if ok == 0 {
                return None;
            }
            Some(String::from_utf16_lossy(&path[..len as usize]))
        }
    }

    /// The foreground window's executable, e.g. `cs2.exe`.
    fn foreground_exe() -> Option<Focus> {
        // SAFETY: a call without arguments.
        let path = program_of(unsafe { GetForegroundWindow() })?;
        let focus = Focus::at(&path);
        crate::app_icons::saw(&focus.app, &path);
        Some(focus)
    }

    /// The files of the programs with a window open now, except those of Windows itself, from the one used last.
    pub fn open_programs() -> Vec<String> {
        unsafe extern "system" fn each(window: HWND, out: isize) -> BOOL {
            // SAFETY: `out` is the list below, alive during the call; the window is only asked about.
            unsafe {
                let shown = IsWindowVisible(window) != 0 && GetWindowTextLengthW(window) > 0;
                if shown && GetWindow(window, GW_OWNER).is_null() {
                    (*(out as *mut Vec<HWND>)).push(window);
                }
            }
            1
        }
        let mut windows: Vec<HWND> = Vec::new();
        // SAFETY: the callback is only used during the call.
        unsafe { EnumWindows(Some(each), &raw mut windows as isize) };
        let system = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        let mut programs: Vec<String> = Vec::new();
        for path in windows.into_iter().filter_map(program_of) {
            if !crate::apps::inside(&path, &system) && !programs.contains(&path) {
                programs.push(path);
            }
        }
        programs
    }

    pub fn run(mut on_change: impl FnMut(Option<Focus>)) {
        let mut last = None;
        loop {
            let app = foreground_exe();
            if app != last {
                on_change(app.clone());
                last = app;
            }
            thread::sleep(POLL);
        }
    }
}
