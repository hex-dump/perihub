//! PeriHub from the Microsoft Store: an MSIX package (packaging/msix) holding the same perihub.exe
//! as the installer, which finds out when it starts that it runs from a package. Then:
//! - the Store updates it, so PeriHub's own updater stays off (`updates::package_manager`);
//! - starting with Windows is the package's startup task, not a Run entry (`autostart`), and a
//!   start by that task is a start in the tray;
//! - the USB recorder is off: it installs a capture driver, which the Store does not allow
//!   (`usb_record`);
//! - Windows keeps the files PeriHub creates under AppData in the package's own folder, so the
//!   folders shown to the user are that one (`shown_path`).

use std::path::{Path, PathBuf};

/// The startup task's id in packaging/msix/AppxManifest.xml.in.
#[cfg(windows)]
const STARTUP_TASK: &str = "PeriHubStartup";

/// The package family name, such as `hex-dump.PeriHub_1a2b3c4d5e6f7`, when PeriHub runs from a package.
#[cfg(windows)]
fn family_name() -> Option<&'static str> {
    use std::sync::OnceLock;
    use windows_sys::Win32::Storage::Packaging::Appx::GetCurrentPackageFamilyName;

    // ERROR_INSUFFICIENT_BUFFER, with the length, from a package; APPMODEL_ERROR_NO_PACKAGE outside one.
    const ERROR_INSUFFICIENT_BUFFER: u32 = 122;
    static NAME: OnceLock<Option<String>> = OnceLock::new();
    NAME.get_or_init(|| {
        let mut len = 0u32;
        // SAFETY: a null buffer with length 0 only asks for the length.
        if unsafe { GetCurrentPackageFamilyName(&mut len, std::ptr::null_mut()) } != ERROR_INSUFFICIENT_BUFFER {
            return None;
        }
        let mut name = vec![0u16; len as usize];
        // SAFETY: the buffer holds `len` characters.
        if unsafe { GetCurrentPackageFamilyName(&mut len, name.as_mut_ptr()) } != 0 {
            return None;
        }
        let end = name.iter().position(|&c| c == 0).unwrap_or(name.len());
        Some(String::from_utf16_lossy(&name[..end]))
    })
    .as_deref()
}

/// PeriHub runs from its Microsoft Store package.
#[cfg(windows)]
pub fn packaged() -> bool {
    family_name().is_some()
}

#[cfg(not(windows))]
pub fn packaged() -> bool {
    false
}

/// Where a folder under AppData really is. Files a packaged app creates under AppData go to
/// `%LOCALAPPDATA%\Packages\<family>\LocalCache\Roaming` (or `Local`), and PeriHub sees them at the
/// usual path, but Explorer and the user do not. A folder left there by the installer's PeriHub
/// stays where it is, and so does its path.
#[cfg(windows)]
pub fn shown_path(path: &Path) -> PathBuf {
    let (Some(family), Some(roaming), Some(local)) = (family_name(), dirs::data_dir(), dirs::data_local_dir()) else {
        return path.to_path_buf();
    };
    let cache = local.join("Packages").join(family).join("LocalCache");
    if path.starts_with(&cache) {
        return path.to_path_buf();
    }
    for (base, name) in [(&roaming, "Roaming"), (&local, "Local")] {
        if let Ok(rest) = path.strip_prefix(base) {
            let private = cache.join(name).join(rest);
            if private.exists() {
                return private;
            }
        }
    }
    path.to_path_buf()
}

#[cfg(not(windows))]
pub fn shown_path(path: &Path) -> PathBuf {
    path.to_path_buf()
}

/// Runs `f` on a thread of its own: the waits on Windows Runtime operations stay off the main
/// thread, whose apartment they could block.
#[cfg(windows)]
fn on_own_thread<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    std::thread::spawn(f).join().ok()
}

#[cfg(windows)]
fn startup_task() -> windows::core::Result<windows::ApplicationModel::StartupTask> {
    windows::ApplicationModel::StartupTask::GetAsync(&windows::core::HSTRING::from(STARTUP_TASK))?.join()
}

/// Whether the package's startup task starts PeriHub at sign-in.
#[cfg(windows)]
pub fn startup_task_enabled() -> bool {
    use windows::ApplicationModel::StartupTaskState;

    on_own_thread(|| match startup_task().and_then(|task| task.State()) {
        Ok(state) => state == StartupTaskState::Enabled || state == StartupTaskState::EnabledByPolicy,
        Err(error) => {
            log::warn!("cannot read the startup task: {error}");
            false
        }
    })
    .unwrap_or(false)
}

/// Turns the package's startup task on or off. Windows does not let an app turn on again a task
/// the user turned off in Task Manager, nor change one a policy decides.
#[cfg(windows)]
pub fn set_startup_task(enabled: bool) -> Result<(), String> {
    use windows::ApplicationModel::StartupTaskState;

    on_own_thread(move || {
        let task = startup_task().map_err(|e| format!("cannot open the startup task: {e}"))?;
        let state = task.State().map_err(|e| e.to_string())?;
        if enabled {
            let state = task.RequestEnableAsync().and_then(|op| op.join()).map_err(|e| e.to_string())?;
            match state {
                StartupTaskState::Enabled | StartupTaskState::EnabledByPolicy => Ok(()),
                StartupTaskState::DisabledByUser => Err("it was turned off in Task Manager: turn PeriHub on again in \
                     Task Manager, Startup apps (or Settings, Apps, Startup)"
                    .into()),
                StartupTaskState::DisabledByPolicy => Err("a policy of this computer does not allow it".into()),
                other => Err(format!("Windows left it off (state {})", other.0)),
            }
        } else if state == StartupTaskState::EnabledByPolicy {
            Err("a policy of this computer starts PeriHub at sign-in".into())
        } else {
            task.Disable().map_err(|e| e.to_string())
        }
    })
    .unwrap_or_else(|| Err("the startup task could not be changed".into()))
}

/// Windows started PeriHub through the package's startup task, at sign-in: it starts in the tray,
/// as with `--hidden` (a startup task cannot pass arguments).
#[cfg(windows)]
pub fn started_by_startup_task() -> bool {
    use windows::ApplicationModel::Activation::ActivationKind;
    use windows::ApplicationModel::AppInstance;

    packaged()
        && on_own_thread(|| {
            AppInstance::GetActivatedEventArgs()
                .and_then(|args| args.Kind())
                .is_ok_and(|kind| kind == ActivationKind::StartupTask)
        })
        .unwrap_or(false)
}

#[cfg(not(windows))]
pub fn started_by_startup_task() -> bool {
    false
}
