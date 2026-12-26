//! The icon of a game or app, for the page of App profiles, as a `data:` address the window can show.
//!
//! Read only. On Windows it is the icon inside the program's own file, opened as data: nothing of it runs. A
//! Steam game on Linux has the small picture Steam keeps on disk. It does not use the network.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;

use crate::games;

/// Where the programs seen in focus are, by lowercase file name: a game that no launcher lists has an icon too.
/// Installed programs are here by their whole path as well, because two may share a file name.
static SEEN: Mutex<Option<HashMap<String, PathBuf>>> = Mutex::new(None);

#[cfg(windows)]
pub(crate) fn saw(app: &str, path: &str) {
    if let Ok(mut seen) = SEEN.lock() {
        seen.get_or_insert_default().insert(app.to_string(), PathBuf::from(path));
    }
}

/// Where an app that may not have been in focus yet is, from the installed programs or from its rule.
pub fn installed_at(app: &str, path: &Path) {
    if let Ok(mut seen) = SEEN.lock() {
        seen.get_or_insert_default().entry(app.trim().to_lowercase()).or_insert_with(|| path.to_path_buf());
    }
}

/// Where this app is, as last seen.
pub fn path_of(app: &str) -> Option<PathBuf> {
    SEEN.lock().ok()?.as_ref()?.get(&app.trim().to_lowercase()).cloned()
}

/// The icons found for these apps (as the rules name them, or the whole path of an installed one); an app without one
/// is left out. The installed programs are looked for once at most: an app that is not among them never repeats it.
pub fn app_icons(apps: &[String]) -> HashMap<String, String> {
    if cfg!(windows) && apps.iter().any(|a| path_of(a).is_none()) {
        static LOOKED: OnceLock<()> = OnceLock::new();
        LOOKED.get_or_init(|| drop(crate::apps::installed(&[])));
    }
    apps.iter()
        .filter_map(|app| {
            // The user gives an icon to a program by its name, wherever it is.
            let name = app.rsplit(['/', '\\']).next().unwrap_or(app);
            let chosen = crate::custom_icons::of(name).and_then(|icon| std::fs::read(icon).ok());
            let (kind, bytes) = match chosen {
                Some(icon) => ("x-icon", icon),
                None => match app.trim().to_lowercase().strip_prefix("steam_app_") {
                    Some(id) => ("jpeg", games::steam_icon(id)?),
                    None => ("x-icon", program_icon(&path_of(app)?)?),
                },
            };
            Some((app.clone(), format!("data:image/{kind};base64,{}", STANDARD.encode(bytes))))
        })
        .collect()
}

#[cfg(not(windows))]
fn program_icon(_: &std::path::Path) -> Option<Vec<u8>> {
    None
}

/// The program's first icon, which is the one Explorer shows, as an .ico file.
#[cfg(windows)]
fn program_icon(path: &std::path::Path) -> Option<Vec<u8>> {
    use std::os::windows::ffi::OsStrExt;

    use windows_sys::Win32::Foundation::{FreeLibrary, HMODULE};
    use windows_sys::Win32::System::LibraryLoader::{
        EnumResourceNamesW, FindResourceW, LOAD_LIBRARY_AS_DATAFILE, LOAD_LIBRARY_AS_IMAGE_RESOURCE, LoadLibraryExW,
        LoadResource, LockResource, SizeofResource,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{RT_GROUP_ICON, RT_ICON};
    use windows_sys::core::PCWSTR;

    /// A copy of one resource.
    unsafe fn resource(module: HMODULE, name: PCWSTR, kind: PCWSTR) -> Option<Vec<u8>> {
        // SAFETY: the module is open; the pointer is valid for the size Windows gives for it until it is closed.
        unsafe {
            let found = FindResourceW(module, name, kind);
            if found.is_null() {
                return None;
            }
            let data = LockResource(LoadResource(module, found)).cast::<u8>();
            let size = SizeofResource(module, found) as usize;
            (!data.is_null()).then(|| std::slice::from_raw_parts(data, size).to_vec())
        }
    }

    unsafe extern "system" fn first(module: HMODULE, kind: PCWSTR, name: PCWSTR, out: isize) -> i32 {
        // SAFETY: `out` is the `group` below, alive during the call; the name is valid during this callback.
        unsafe { *(out as *mut Option<Vec<u8>>) = resource(module, name, kind) };
        0
    }

    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: the path ends with a zero, and the file is opened as data and closed once its icon is copied.
    unsafe {
        let module = LoadLibraryExW(
            wide.as_ptr(),
            std::ptr::null_mut(),
            LOAD_LIBRARY_AS_DATAFILE | LOAD_LIBRARY_AS_IMAGE_RESOURCE,
        );
        if module.is_null() {
            return None;
        }
        let mut group: Option<Vec<u8>> = None;
        EnumResourceNamesW(module, RT_GROUP_ICON, Some(first), &raw mut group as isize);
        let icon = group.as_deref().and_then(best).and_then(|entry| {
            let id = u16::from_le_bytes([entry[12], entry[13]]);
            Some(ico(entry, &resource(module, id as usize as PCWSTR, RT_ICON)?))
        });
        FreeLibrary(module);
        icon
    }
}

/// The size of one picture in the list of a program's icon.
#[cfg(any(windows, test))]
const ENTRY: usize = 14;

/// The picture to show at 40 pixels: the smallest of 48 or more, else the biggest; then the most colours.
#[cfg(any(windows, test))]
fn best(group: &[u8]) -> Option<&[u8; ENTRY]> {
    let count = u16::from_le_bytes([*group.get(4)?, *group.get(5)?]) as usize;
    group[6..].as_chunks::<ENTRY>().0.iter().take(count).min_by_key(|e| {
        // A width of 0 stands for 256.
        let width = if e[0] == 0 { 256 } else { i32::from(e[0]) };
        let bits = i32::from(u16::from_le_bytes([e[6], e[7]]));
        (width < 48, if width < 48 { -width } else { width }, -bits)
    })
}

/// An .ico file with one picture: the entry of the program's list, with the place of the picture for its id.
pub(crate) fn ico(entry: &[u8], picture: &[u8]) -> Vec<u8> {
    let mut file = vec![0, 0, 1, 0, 1, 0];
    file.extend_from_slice(&entry[..8]);
    file.extend_from_slice(&(picture.len() as u32).to_le_bytes());
    file.extend_from_slice(&22u32.to_le_bytes());
    file.extend_from_slice(picture);
    file
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(width: u8, bits: u8, id: u8) -> [u8; ENTRY] {
        [width, width, 0, 0, 1, 0, bits, 0, 9, 0, 0, 0, id, 0]
    }

    fn group(entries: &[[u8; ENTRY]]) -> Vec<u8> {
        [&[0, 0, 1, 0, entries.len() as u8, 0], entries.concat().as_slice()].concat()
    }

    #[test]
    fn takes_the_picture_that_fits_the_page() {
        let id = |entries: &[[u8; ENTRY]]| best(&group(entries)).map(|e| e[12]);
        assert_eq!(id(&[entry(16, 32, 1), entry(0, 32, 2), entry(48, 8, 3), entry(48, 32, 4)]), Some(4));
        assert_eq!(id(&[entry(16, 32, 1), entry(32, 32, 2)]), Some(2));
        assert_eq!(id(&[entry(32, 32, 1), entry(0, 32, 2)]), Some(2));
        assert_eq!(id(&[]), None);
        assert_eq!(best(&[0, 0, 1]), None);
        assert_eq!(best(&[0, 0, 1, 0, 9, 0, 1]), None);
    }

    #[test]
    fn writes_an_ico_file() {
        let file = ico(&entry(48, 32, 7), &[1, 2, 3]);
        assert_eq!(&file[..14], [0, 0, 1, 0, 1, 0, 48, 48, 0, 0, 1, 0, 32, 0]);
        assert_eq!(&file[14..], [3, 0, 0, 0, 22, 0, 0, 0, 1, 2, 3]);
    }

    #[test]
    fn programs_that_share_a_file_name_keep_their_own_place() {
        for path in [r"C:\One\shared-name.exe", r"C:\Two\shared-name.exe"] {
            installed_at("shared-name.exe", Path::new(path));
            installed_at(path, Path::new(path));
        }
        let place = |app: &str| path_of(app).unwrap();
        assert_eq!(place("Shared-Name.exe"), Path::new(r"C:\One\shared-name.exe"));
        assert_eq!(place(r"C:\Two\Shared-Name.exe"), Path::new(r"C:\Two\shared-name.exe"));
    }

    #[test]
    #[cfg(windows)]
    fn reads_the_icon_of_a_program_seen_in_focus() {
        let explorer = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("explorer.exe");
        saw("explorer.exe", explorer.to_str().unwrap());
        let icons = app_icons(&["Explorer.exe".into()]);
        assert!(icons["Explorer.exe"].starts_with("data:image/x-icon;base64,AAABAAEA"));
        assert_eq!(program_icon(&explorer.with_file_name("win.ini")), None);
    }
}
