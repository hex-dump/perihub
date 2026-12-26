//! The icon the user chose for an app, shown by PeriHub and, on Windows, by the app's shortcuts on the desktop.
//!
//! Each app has a folder with its icon and a copy of every shortcut as it was, to put them back.

use std::fs;
use std::path::{Path, PathBuf};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::config::config_dir;
use crate::error::{Error, Result};

/// The page sends every picture in this size, the biggest an .ico file has.
const SIZE: u32 = 256;

/// The shortcuts on the desktop that changed with the icon, and those Windows did not let change, by name.
#[derive(Debug, Default, PartialEq, Serialize)]
pub struct IconChange {
    pub shortcuts: Vec<String>,
    pub refused: Vec<String>,
}

fn root() -> PathBuf {
    config_dir().join("icons")
}

/// The app's folder. Its name comes from the page, so it can only be the name of one folder.
fn folder(app: &str) -> Option<PathBuf> {
    let name = app.trim().to_lowercase();
    let safe = !name.is_empty() && !name.starts_with('.') && !name.contains(['/', '\\', ':', '\0']);
    safe.then(|| root().join(name))
}

fn icons_in(folder: &Path) -> Vec<PathBuf> {
    let files = fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.path());
    files.filter(|p| p.extension().is_some_and(|x| x == "ico")).collect()
}

/// The icon chosen for this app.
pub fn of(app: &str) -> Option<PathBuf> {
    icons_in(&folder(app)?).pop()
}

/// The apps with an icon of their own, in lowercase.
pub fn apps() -> Vec<String> {
    let folders = fs::read_dir(root()).into_iter().flatten().flatten();
    folders.filter(|e| !icons_in(&e.path()).is_empty()).map(|e| e.file_name().to_string_lossy().into_owned()).collect()
}

/// Gives an app this picture, a PNG of 256 by 256 in base64, or its own icon back.
pub fn set(app: &str, exe: Option<&str>, names: &[String], picture: Option<&str>) -> Result<IconChange> {
    let folder = folder(app).ok_or_else(|| Error::Invalid(format!("not the name of an app: {app}")))?;
    let desktops = desktops();
    match picture {
        Some(png) => {
            let png = STANDARD.decode(png).map_err(|e| Error::Invalid(format!("not a picture: {e}")))?;
            choose(&folder, &desktops, exe, names, &png)
        }
        None => put_back(&folder, &desktops),
    }
}

fn desktops() -> Vec<PathBuf> {
    if !cfg!(windows) || cfg!(test) {
        return Vec::new();
    }
    let everyone = std::env::var_os("PUBLIC").map(|p| PathBuf::from(p).join("Desktop"));
    [dirs::desktop_dir(), everyone].into_iter().flatten().collect()
}

fn choose(folder: &Path, desktops: &[PathBuf], exe: Option<&str>, names: &[String], png: &[u8]) -> Result<IconChange> {
    let side = |at: usize| png.get(at..at + 4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]));
    if !png.starts_with(b"\x89PNG\r\n\x1a\n") || side(16) != Some(SIZE) || side(20) != Some(SIZE) {
        return Err(Error::Invalid("the picture is not a PNG of 256 by 256".into()));
    }
    // Named after what is in it: Windows keeps showing the old picture of a file that changed.
    let hash: String = Sha256::digest(png).iter().take(8).map(|b| format!("{b:02x}")).collect();
    let icon = folder.join(format!("{hash}.ico"));
    fs::create_dir_all(folder)?;
    // A side of 0 stands for 256.
    fs::write(&icon, crate::app_icons::ico(&[0, 0, 0, 0, 1, 0, 32, 0], png))?;

    let mut change = IconChange::default();
    for (i, desktop) in desktops.iter().enumerate() {
        for shortcut in fs::read_dir(desktop).into_iter().flatten().flatten().map(|e| e.path()) {
            if !opens(&shortcut, exe, names) {
                continue;
            }
            let name = shortcut.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            match give(&shortcut, &icon, &folder.join("before").join(i.to_string())) {
                Ok(()) => change.shortcuts.push(name),
                Err(error) => {
                    log::warn!("the icon of a desktop shortcut was not changed: {error}");
                    change.refused.push(name);
                }
            }
        }
    }
    for old in icons_in(folder).iter().filter(|p| **p != icon) {
        let _ = fs::remove_file(old);
    }
    Ok(change)
}

/// Changes the icon of a shortcut, after a copy of it as it was before the first change.
fn give(shortcut: &Path, icon: &Path, before: &Path) -> Result<()> {
    let copy = before.join(shortcut.file_name().unwrap_or_default());
    let first = !is_ours(shortcut);
    if first {
        fs::create_dir_all(before)?;
        fs::copy(shortcut, &copy)?;
    }
    let done = shell::set_icon(shortcut, icon);
    if done.is_err() && first {
        let _ = fs::remove_file(&copy);
    }
    done
}

fn put_back(folder: &Path, desktops: &[PathBuf]) -> Result<IconChange> {
    let mut change = IconChange::default();
    for (i, desktop) in desktops.iter().enumerate() {
        for copy in fs::read_dir(folder.join("before").join(i.to_string())).into_iter().flatten().flatten() {
            let shortcut = desktop.join(copy.file_name());
            // One the user deleted or changed since is left as it is.
            if is_ours(&shortcut) {
                fs::copy(copy.path(), &shortcut)?;
                shell::changed(&shortcut);
                change.shortcuts.push(shortcut.file_stem().unwrap_or_default().to_string_lossy().into_owned());
            }
        }
    }
    // Only once no shortcut needs it.
    if folder.exists() {
        fs::remove_dir_all(folder)?;
    }
    Ok(change)
}

/// The shortcut shows an icon PeriHub gave it.
fn is_ours(shortcut: &Path) -> bool {
    let icon = shell::icon_of(shortcut).unwrap_or_default().to_lowercase();
    icon.starts_with(&root().to_string_lossy().to_lowercase())
}

/// The shortcut is the app's: it has its name, or opens its program with nothing else.
fn opens(shortcut: &Path, exe: Option<&str>, names: &[String]) -> bool {
    let plain = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>();
    let link = shortcut.extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk"));
    if !link && !shortcut.extension().is_some_and(|x| x.eq_ignore_ascii_case("url")) {
        return false;
    }
    let name = plain(&shortcut.file_stem().unwrap_or_default().to_string_lossy());
    if !name.is_empty() && names.iter().any(|n| plain(n) == name) {
        return true;
    }
    let Some(exe) = exe.filter(|_| link) else { return false };
    // A browser's shortcuts to web apps open it with arguments, and are not the browser.
    fs::read(shortcut).ok().and_then(|data| crate::apps::shortcut(&data)).is_some_and(|(target, arguments)| {
        arguments.is_empty() && target.eq_ignore_ascii_case(exe.strip_prefix(r"\\?\").unwrap_or(exe))
    })
}

#[cfg(windows)]
mod shell {
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;

    use windows::Win32::Foundation::RPC_E_CHANGED_MODE;
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize, IPersistFile,
        STGM_READ, STGM_READWRITE,
    };
    use windows::Win32::UI::Shell::{IShellLinkW, SHCNE_UPDATEITEM, SHCNF_PATHW, SHChangeNotify, ShellLink};
    use windows::core::{HSTRING, Interface, PCWSTR};
    use windows_sys::Win32::System::WindowsProgramming::WritePrivateProfileStringW;

    use crate::error::{Error, Result};

    fn is_link(shortcut: &Path) -> bool {
        shortcut.extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk"))
    }

    fn wide(text: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
        text.as_ref().encode_wide().chain([0]).collect()
    }

    /// Opens a .lnk file with Windows' own code and does something with it.
    fn with_link<T>(
        shortcut: &Path,
        writing: bool,
        act: impl FnOnce(&IShellLinkW, &IPersistFile) -> windows::core::Result<T>,
    ) -> Result<T> {
        // SAFETY: COM is started on this thread for these calls and ended after its objects are gone.
        unsafe {
            let started = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let done = (|| {
                if started != RPC_E_CHANGED_MODE {
                    started.ok()?;
                }
                let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
                let file: IPersistFile = link.cast()?;
                file.Load(&HSTRING::from(shortcut), if writing { STGM_READWRITE } else { STGM_READ })?;
                act(&link, &file)
            })();
            if started.is_ok() {
                CoUninitialize();
            }
            done.map_err(|e| Error::Io(e.into()))
        }
    }

    pub fn icon_of(shortcut: &Path) -> Option<String> {
        if !is_link(shortcut) {
            let text = std::fs::read(shortcut).ok()?;
            let text = String::from_utf8_lossy(&text);
            return text.lines().find_map(|l| Some(l.strip_prefix("IconFile=")?.trim().to_string()));
        }
        with_link(shortcut, false, |link, _| {
            let mut path = [0u16; 1024];
            // SAFETY: the buffer goes with its length.
            unsafe { link.GetIconLocation(&mut path, &mut 0)? };
            Ok(String::from_utf16_lossy(path.split(|c| *c == 0).next().unwrap_or_default()))
        })
        .ok()
    }

    pub fn set_icon(shortcut: &Path, icon: &Path) -> Result<()> {
        if is_link(shortcut) {
            // SAFETY: the strings live during the calls; no name keeps the file it was opened from.
            with_link(shortcut, true, |link, file| unsafe {
                link.SetIconLocation(&HSTRING::from(icon), 0)?;
                file.Save(PCWSTR::null(), true)
            })?;
        } else {
            let (section, file) = (wide("InternetShortcut"), wide(shortcut));
            for (key, value) in [(wide("IconFile"), wide(icon)), (wide("IconIndex"), wide("0"))] {
                // SAFETY: every string ends with a zero and lives during the call.
                if unsafe { WritePrivateProfileStringW(section.as_ptr(), key.as_ptr(), value.as_ptr(), file.as_ptr()) }
                    == 0
                {
                    return Err(std::io::Error::last_os_error().into());
                }
            }
        }
        changed(shortcut);
        Ok(())
    }

    /// Tells the desktop to draw the shortcut again.
    pub fn changed(shortcut: &Path) {
        let path = wide(shortcut);
        // SAFETY: the path ends with a zero and lives during the call.
        unsafe { SHChangeNotify(SHCNE_UPDATEITEM, SHCNF_PATHW, Some(path.as_ptr().cast()), None) };
    }
}

/// Elsewhere there are no shortcuts to change: [`desktops`] is empty.
#[cfg(not(windows))]
mod shell {
    use std::path::Path;

    pub fn icon_of(_: &Path) -> Option<String> {
        None
    }
    pub fn set_icon(_: &Path, _: &Path) -> crate::error::Result<()> {
        Ok(())
    }
    pub fn changed(_: &Path) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(side: u32, last: u8) -> Vec<u8> {
        let side = side.to_be_bytes();
        [b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".as_slice(), &side, &side, &[last]].concat()
    }

    fn text(side: u32, last: u8) -> String {
        STANDARD.encode(png(side, last))
    }

    #[test]
    fn keeps_one_icon_for_each_app_and_forgets_it() {
        assert!(set("Game.exe", None, &[], Some(&text(256, 1))).is_ok());
        let first = of("game.exe").unwrap();
        set("game.exe", None, &[], Some(&text(256, 2))).unwrap();
        assert_ne!(of("GAME.exe").unwrap(), first);
        assert!(!first.exists());
        assert_eq!(apps(), ["game.exe"]);
        assert!(crate::app_icons::app_icons(&["Game.exe".into()])["Game.exe"].starts_with("data:image/x-icon"));
        set("game.exe", None, &[], None).unwrap();
        assert_eq!(of("game.exe"), None);
        assert!(apps().is_empty());
        // Neither another kind of picture nor a name that leaves the folder.
        assert!(set("game.exe", None, &[], Some(&text(64, 1))).is_err());
        assert!(set("game.exe", None, &[], Some("TVo=")).is_err());
        for name in ["", "..", "../x", r"..\x", "C:x"] {
            assert!(set(name, None, &[], None).is_err(), "{name}");
        }
    }

    #[test]
    #[cfg(windows)]
    fn changes_the_shortcuts_of_the_app_only_and_puts_them_back() {
        use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, IPersistFile};
        use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
        use windows::core::{HSTRING, Interface};

        let desktop = config_dir().join("desktop");
        fs::create_dir_all(&desktop).unwrap();
        let exe = std::env::current_exe().unwrap();
        let link = |name: &str, arguments: &str| {
            let path = desktop.join(name);
            // SAFETY: plain calls on objects of this thread.
            unsafe {
                let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
                let link: IShellLinkW = windows::Win32::System::Com::CoCreateInstance(
                    &ShellLink,
                    None,
                    windows::Win32::System::Com::CLSCTX_INPROC_SERVER,
                )
                .unwrap();
                link.SetPath(&HSTRING::from(exe.as_path())).unwrap();
                link.SetArguments(&HSTRING::from(arguments)).unwrap();
                link.cast::<IPersistFile>().unwrap().Save(&HSTRING::from(path.as_path()), true).unwrap();
            }
            path
        };
        let mine = link("Something else™.lnk", "");
        let web_app = link("Web app.lnk", "--app-id=1");
        let steam = desktop.join("Batman™ Arkham Knight.url");
        fs::write(&steam, "[InternetShortcut]\r\nURL=steam://rungameid/1\r\nIconFile=C:\\old.ico\r\nIconIndex=3\r\n")
            .unwrap();
        let before = [&mine, &web_app, &steam].map(|p| fs::read(p).unwrap());

        let app = folder("game.exe").unwrap();
        let desktops = [desktop.clone()];
        let names = ["Batman: Arkham Knight".to_string()];
        for last in [1, 2] {
            let change = choose(&app, &desktops, exe.to_str(), &names, &png(256, last)).unwrap();
            assert_eq!(change.shortcuts.len(), 2);
            assert!(change.refused.is_empty());
        }
        let icon = of("game.exe").unwrap().to_string_lossy().to_lowercase();
        for path in [&mine, &steam] {
            assert_eq!(shell::icon_of(path).unwrap().to_lowercase(), icon);
        }
        // It still opens the same.
        let target = crate::apps::shortcut(&fs::read(&mine).unwrap()).unwrap().0;
        assert!(target.eq_ignore_ascii_case(exe.to_str().unwrap()));
        assert!(fs::read_to_string(&steam).unwrap().contains("URL=steam://rungameid/1"));
        assert_eq!(fs::read(&web_app).unwrap(), before[1]);

        assert_eq!(put_back(&app, &desktops).unwrap().shortcuts.len(), 2);
        assert_eq!([&mine, &web_app, &steam].map(|p| fs::read(p).unwrap()), before);
        assert!(!app.exists());
    }

    #[test]
    #[cfg(windows)]
    fn says_which_shortcut_could_not_change() {
        let desktop = config_dir().join("desktop");
        fs::create_dir_all(&desktop).unwrap();
        let locked = desktop.join("Game.url");
        fs::write(&locked, "[InternetShortcut]\r\nURL=x\r\n").unwrap();
        let mut rights = fs::metadata(&locked).unwrap().permissions();
        rights.set_readonly(true);
        fs::set_permissions(&locked, rights).unwrap();
        let app = folder("game.exe").unwrap();
        let change = choose(&app, &[desktop], None, &["Game".into()], &png(256, 1)).unwrap();
        assert_eq!(change, IconChange { shortcuts: vec![], refused: vec!["Game".into()] });
        assert!(of("game.exe").is_some());
        assert_eq!(fs::read_dir(app.join("before").join("0")).unwrap().count(), 0);
    }
}
