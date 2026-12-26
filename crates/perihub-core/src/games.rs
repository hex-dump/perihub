//! Suggests app ids for the games installed on this computer, to prefill App profiles rules.
//!
//! Read only: it parses the launchers' own files (Steam, Epic Games Launcher, Lutris, Heroic) and
//! lists folders. On Windows it also reads two registry values to find where Steam is installed. It
//! does not use the network and never looks at running processes. The app id is what focus
//! detection reports: the executable name on Windows, the window class on Linux. A game's window
//! class cannot be known without running it, so each game says whether the id is certain.

use std::collections::{HashSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::apps::AppKind;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct InstalledGame {
    pub name: String,
    /// "Steam", "Epic", "Lutris" or "Heroic"; empty when no launcher lists it.
    pub launcher: String,
    /// What to put in the rule: the executable name (Windows) or the window class (Linux).
    pub app: String,
    /// False when the id is a best guess that may need correcting.
    pub certain: bool,
    /// Why the id is not certain, in plain words.
    pub note: Option<String>,
    pub kind: AppKind,
    /// The program's file, when it is known: its icon is read from it.
    pub exe: Option<PathBuf>,
    /// The game's own folder on Windows: any program inside it is the game.
    pub folder: Option<PathBuf>,
}

/// Where to look. Separate from the real folders so the tests can use a fake home.
#[derive(Default)]
struct Places {
    windows: bool,
    home: Option<PathBuf>,
    /// Roaming app data on Windows (Heroic).
    appdata: Option<PathBuf>,
    /// Program Files folders on Windows (Steam).
    program_files: Vec<PathBuf>,
    /// Where the registry says Steam is installed (Windows).
    steam_dirs: Vec<PathBuf>,
    /// ProgramData on Windows (the Epic Games Launcher keeps its manifests there).
    program_data: Option<PathBuf>,
}

/// The games found, sorted by name. Never fails: a launcher that is not installed gives nothing.
pub fn installed_games() -> Vec<InstalledGame> {
    find(&real_places())
}

/// This computer's own folders.
fn real_places() -> Places {
    let windows = cfg!(windows);
    let mut places = Places { windows, home: dirs::home_dir(), appdata: dirs::config_dir(), ..Places::default() };
    if windows {
        places.program_files = ["ProgramFiles(x86)", "ProgramFiles"]
            .iter()
            .filter_map(|v| std::env::var_os(v).map(PathBuf::from))
            .chain([PathBuf::from(r"C:\Program Files (x86)"), PathBuf::from(r"C:\Program Files")])
            .collect();
        places.steam_dirs = steam_registry();
        places.program_data = ["ProgramData", "ALLUSERSPROFILE"]
            .iter()
            .find_map(|v| std::env::var_os(v).filter(|p| !p.is_empty()).map(PathBuf::from))
            .or_else(|| Some(PathBuf::from(r"C:\ProgramData")));
    }
    places
}

fn find(places: &Places) -> Vec<InstalledGame> {
    let mut games = steam(places);
    games.extend(epic(places));
    games.extend(lutris(places));
    games.extend(heroic(places));
    games.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then(a.launcher.cmp(&b.launcher)));
    games
}

// ---- Steam ----

fn steam_roots(places: &Places) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if places.windows {
        // The registry first: Steam can be installed anywhere. Then the default folders.
        roots.extend(places.steam_dirs.iter().cloned());
        roots.extend(places.program_files.iter().map(|p| p.join("Steam")));
    } else if let Some(home) = &places.home {
        roots.push(home.join(".steam/steam"));
        roots.push(home.join(".local/share/Steam"));
        roots.push(home.join(".var/app/com.valvesoftware.Steam/.local/share/Steam"));
    }
    roots
}

/// Tools that Steam lists next to the games.
fn steam_tool(appid: &str, name: &str) -> bool {
    appid == "228980"
        || name.starts_with("Proton")
        || name.starts_with("Steam Linux Runtime")
        || name.starts_with("Steamworks Common")
}

/// The Steam library folders that exist, by their real path, each once.
fn steam_library_dirs(places: &Places) -> Vec<PathBuf> {
    // Folders by their real path, so the usual symlinks to one Steam folder count once.
    let mut libraries: Vec<PathBuf> = Vec::new();
    let mut add = |p: PathBuf| {
        if let Ok(real) = fs::canonicalize(&p)
            && !libraries.contains(&real)
        {
            libraries.push(real);
        }
    };
    for root in steam_roots(places) {
        if !root.join("steamapps").is_dir() {
            continue;
        }
        add(root.clone());
        if let Ok(text) = fs::read_to_string(root.join("steamapps/libraryfolders.vdf")) {
            for path in library_paths(&text) {
                add(PathBuf::from(path));
            }
        }
    }
    libraries
}

/// The Steam library folders of this computer (read only, like [`installed_games`]): where a game's own
/// folder is, for what has to be put next to a game's files.
pub fn steam_libraries() -> Vec<PathBuf> {
    steam_library_dirs(&real_places())
}

/// The small square picture Steam keeps of a game: <id>/<hash>.jpg, or <id>_icon.jpg in an older Steam.
pub(crate) fn steam_icon(appid: &str) -> Option<Vec<u8>> {
    steam_icon_in(&real_places(), appid)
}

fn steam_icon_in(places: &Places, appid: &str) -> Option<Vec<u8>> {
    if appid.is_empty() || !appid.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let is_hash = |p: &Path| {
        p.extension().is_some_and(|e| e == "jpg")
            && p.file_stem()
                .and_then(|s| s.to_str())
                .is_some_and(|s| s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit()))
    };
    steam_roots(places).into_iter().find_map(|root| {
        let cache = root.join("appcache/librarycache");
        let pictures = fs::read_dir(cache.join(appid)).into_iter().flatten().flatten().map(|e| e.path());
        let icon = pictures.into_iter().find(|p| is_hash(p));
        fs::read(icon.unwrap_or_else(|| cache.join(format!("{appid}_icon.jpg")))).ok()
    })
}

fn steam(places: &Places) -> Vec<InstalledGame> {
    let libraries = steam_library_dirs(places);

    let mut seen = HashSet::new();
    let mut games = Vec::new();
    for library in libraries {
        let steamapps = library.join("steamapps");
        let Ok(entries) = fs::read_dir(&steamapps) else { continue };
        let mut manifests: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with("appmanifest_") && n.ends_with(".acf"))
            })
            .collect();
        manifests.sort();
        for manifest in manifests {
            let Ok(text) = fs::read_to_string(&manifest) else { continue };
            let Some((appid, name, installdir)) = parse_manifest(&text) else { continue };
            if steam_tool(&appid, &name) || !seen.insert(appid.clone()) {
                continue;
            }
            let game = if places.windows {
                // No folder name: looking in "common" would show another game's program.
                (!installdir.is_empty())
                    .then(|| steamapps.join("common").join(&installdir))
                    .and_then(|f| steam_windows(&name, &f))
            } else {
                Some(steam_linux(&name, &appid, &steamapps))
            };
            games.extend(game);
        }
    }
    games
}

/// Steam starts Windows games through Proton, which sets the window class to steam_app_<id>.
/// Proton keeps a folder for the game once it has run, so that folder tells which games use it.
fn steam_linux(name: &str, appid: &str, steamapps: &Path) -> InstalledGame {
    let proton = steamapps.join("compatdata").join(appid).is_dir();
    InstalledGame {
        name: name.to_string(),
        launcher: "Steam".into(),
        app: format!("steam_app_{appid}"),
        certain: proton,
        note: (!proton).then(|| {
            "No Proton folder for this game yet. If it is a native Linux game, its window class can be different: \
             start it and check \"App in focus\"."
                .into()
        }),
        kind: AppKind::Game,
        exe: None,
        folder: None,
    }
}

/// On Windows the manifest does not name the executable: take it from the game's folder.
fn steam_windows(name: &str, folder: &Path) -> Option<InstalledGame> {
    let (exe, certain) = game_exe(folder)?;
    Some(InstalledGame {
        name: name.to_string(),
        launcher: "Steam".into(),
        app: exe.file_name()?.to_string_lossy().into_owned(),
        certain,
        note: (!certain).then(|| "Several programs in the game's folder: this is the biggest one.".into()),
        kind: AppKind::Game,
        exe: Some(exe),
        folder: Some(folder.to_path_buf()),
    })
}

/// Names (lowercase, part of) of programs that are not the game: uninstallers, crash reporters,
/// redistributable installers, anti-cheat services, browser helpers.
const NOT_THE_GAME: [&str; 19] = [
    "unins",
    "crashhandler",
    "crashreport",
    "crashpad",
    "crashsender",
    "unitycrash",
    "redist",
    "dxsetup",
    "dotnet",
    "vc_",
    "easyanticheat",
    "beservice",
    "battleye",
    "ue4prereq",
    "ueprereq",
    "cefsubprocess",
    "notification_helper",
    "installer",
    "setup.exe",
];

/// Folders that only hold installers and helpers.
const NOT_GAME_FOLDERS: [&str; 5] = ["redist", "directx", "dotnet", "installer", "prereq"];

/// How deep below the game's folder to look: Unreal games keep the real program in
/// <Name>/Binaries/Win64, and some put all of it one folder deeper.
const EXE_DEPTH: usize = 4;

/// Every program of a game's folder that may be the game: (size, file, is an Unreal
/// "-Win64-Shipping" program). The game's folder is searched down to [`EXE_DEPTH`] levels, the nearest first, so
/// that a big folder deep down never uses up the budget before the programs above it are seen.
fn exes_in(folder: &Path) -> Vec<(u64, PathBuf, bool)> {
    let mut out = Vec::new();
    let mut budget = 20_000;
    let mut folders = VecDeque::from([(folder.to_path_buf(), 0)]);
    while let Some((dir, depth)) = folders.pop_front() {
        let Ok(entries) = fs::read_dir(dir) else { continue };
        let mut entries: Vec<_> = entries.flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            if budget == 0 {
                return out;
            }
            budget -= 1;
            let lower = e.file_name().to_string_lossy().to_lowercase();
            let Ok(kind) = e.file_type() else { continue };
            if kind.is_dir() {
                if depth < EXE_DEPTH && !NOT_GAME_FOLDERS.iter().any(|s| lower.contains(s)) {
                    folders.push_back((e.path(), depth + 1));
                }
            } else if lower.ends_with(".exe") && !NOT_THE_GAME.iter().any(|s| lower.contains(s)) {
                let shipping = lower.ends_with("-shipping.exe");
                out.push((e.metadata().map(|m| m.len()).unwrap_or(0), e.path(), shipping));
            }
        }
    }
    out
}

/// Whether this file (lowercase) is an uninstaller or another helper, by its name.
#[cfg(any(windows, test))]
pub(crate) fn not_the_program(file: &str) -> bool {
    NOT_THE_GAME.iter().any(|s| file.contains(s))
}

/// The program of an installed game, from its folder, and whether it is the only candidate.
/// Unreal games start from a small program in the folder that starts the real one in
/// Binaries/Win64, which is the one with the window: that one is preferred.
pub(crate) fn game_exe(folder: &Path) -> Option<(PathBuf, bool)> {
    let mut exes = exes_in(folder);
    if exes.iter().any(|e| e.2) {
        exes.retain(|e| e.2);
    }
    exes.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.file_name().cmp(&b.1.file_name())));
    let mut seen = HashSet::new();
    exes.retain(|e| seen.insert(e.1.file_name().map(|n| n.to_ascii_lowercase())));
    let certain = exes.len() == 1;
    exes.into_iter().next().map(|e| (e.1, certain))
}

#[cfg(windows)]
fn steam_registry() -> Vec<PathBuf> {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    [
        (HKEY_CURRENT_USER, r"Software\Valve\Steam", "SteamPath"),
        (HKEY_LOCAL_MACHINE, r"SOFTWARE\WOW6432Node\Valve\Steam", "InstallPath"),
        (HKEY_LOCAL_MACHINE, r"SOFTWARE\Valve\Steam", "InstallPath"),
    ]
    .into_iter()
    .filter_map(|(root, key, value)| registry_string(root, key, value))
    .map(|p| PathBuf::from(p.replace('/', "\\")))
    .collect()
}

#[cfg(not(windows))]
fn steam_registry() -> Vec<PathBuf> {
    Vec::new()
}

/// A text value of the registry, or None when it is missing or not text.
#[cfg(windows)]
pub(crate) fn registry_string(
    root: windows_sys::Win32::System::Registry::HKEY,
    key: &str,
    value: &str,
) -> Option<String> {
    use windows_sys::Win32::System::Registry::{RRF_RT_REG_SZ, RegGetValueW};
    let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
    let (key, value) = (wide(key), wide(value));
    let mut bytes = 0u32;
    // SAFETY: the strings end with a zero; the first call only asks for the size, the second
    // gets a buffer of exactly that many bytes (rounded up to whole u16).
    unsafe {
        let status = RegGetValueW(
            root,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut bytes,
        );
        if status != 0 || !(2..=64 * 1024).contains(&bytes) {
            return None;
        }
        let mut buf = vec![0u16; (bytes as usize).div_ceil(2)];
        let status = RegGetValueW(
            root,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buf.as_mut_ptr().cast(),
            &mut bytes,
        );
        if status != 0 {
            return None;
        }
        let len = (bytes as usize / 2).min(buf.len());
        let text = String::from_utf16_lossy(&buf[..len]);
        let text = text.trim_end_matches('\0').trim();
        (!text.is_empty()).then(|| text.to_string())
    }
}

/// The names of the keys inside a key of the registry; none when it is missing.
#[cfg(windows)]
pub(crate) fn registry_keys(root: windows_sys::Win32::System::Registry::HKEY, key: &str) -> Vec<String> {
    use windows_sys::Win32::System::Registry::{KEY_READ, RegCloseKey, RegEnumKeyExW, RegOpenKeyExW};
    let key: Vec<u16> = key.encode_utf16().chain([0]).collect();
    let mut open = std::ptr::null_mut();
    let mut names = Vec::new();
    // SAFETY: the key's name ends with a zero, the buffer is passed with its length (a key's name has 255 characters
    // at most) and the key is closed before returning.
    unsafe {
        if RegOpenKeyExW(root, key.as_ptr(), 0, KEY_READ, &mut open) != 0 {
            return names;
        }
        for index in 0.. {
            let mut name = [0u16; 256];
            let mut len = name.len() as u32;
            let none = std::ptr::null_mut();
            let status = RegEnumKeyExW(
                open,
                index,
                name.as_mut_ptr(),
                &mut len,
                std::ptr::null(),
                none,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            );
            if status != 0 {
                break;
            }
            names.push(String::from_utf16_lossy(&name[..len as usize]));
        }
        RegCloseKey(open);
    }
    names
}

// ---- Epic Games Launcher (Windows) ----

/// The games of the Epic Games Launcher: it writes one JSON file per installed item in
/// <ProgramData>\Epic\EpicGamesLauncher\Data\Manifests, named *.item.
fn epic(places: &Places) -> Vec<InstalledGame> {
    let Some(data) = places.program_data.as_ref().filter(|_| places.windows) else { return Vec::new() };
    let dir = data.join("Epic").join("EpicGamesLauncher").join("Data").join("Manifests");
    let Ok(entries) = fs::read_dir(&dir) else { return Vec::new() };
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("item")))
        .collect();
    files.sort();
    files.iter().filter_map(|f| read_json(f)).filter_map(|v| parse_epic(&v)).collect()
}

/// One Epic manifest. DLC, unfinished installs and items without a program give nothing.
fn parse_epic(v: &serde_json::Value) -> Option<InstalledGame> {
    if v.get("bIsIncompleteInstall").and_then(|b| b.as_bool()) == Some(true) {
        return None;
    }
    let app_name = str_of(v, "AppName").unwrap_or_default();
    // Add-ons name the game they belong to.
    if str_of(v, "MainGameAppName").is_some_and(|main| main != app_name) {
        return None;
    }
    let name = str_of(v, "DisplayName").or(Some(app_name).filter(|n| !n.is_empty()))?;
    let launch = str_of(v, "LaunchExecutable").and_then(file_name);
    // The launcher knows the name of the program with the game's window, when the game says so.
    let window = str_of(v, "MainWindowProcessName").and_then(file_name);
    let launch_name = window.clone().or(launch.clone())?;
    let mut app = launch_name;
    let folder = str_of(v, "InstallLocation").map(PathBuf::from);
    let mut exe = folder.as_ref().zip(str_of(v, "LaunchExecutable")).map(|(f, e)| f.join(e));
    let mut certain = true;
    let mut note = None;
    if window.is_none()
        && let Some(folder) = &folder
    {
        // Unreal games start from a small program that starts the real one, which has the window.
        let mut shipping: Vec<(u64, PathBuf, bool)> = exes_in(folder).into_iter().filter(|e| e.2).collect();
        shipping.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        let name = |p: &Path| p.file_name().map(|n| n.to_string_lossy().into_owned());
        let already = shipping.iter().any(|e| name(&e.1).is_some_and(|n| n.eq_ignore_ascii_case(&app)));
        if !already
            && let Some(first) = shipping.first()
            && let Some(first_name) = name(&first.1)
        {
            app = first_name;
            exe = Some(first.1.clone());
            if shipping.len() > 1 {
                certain = false;
                note = Some("Several programs in the game's folder: this is the biggest one.".to_string());
            }
        }
    }
    Some(InstalledGame {
        name: name.to_string(),
        launcher: "Epic".into(),
        app,
        certain,
        note,
        kind: AppKind::Game,
        exe,
        folder,
    })
}

// ---- Valve's text format (VDF / ACF) ----

#[derive(Debug, PartialEq)]
enum Vdf {
    Text(String),
    Map(Vec<(String, Vdf)>),
}

impl Vdf {
    fn get(&self, key: &str) -> Option<&Vdf> {
        match self {
            Vdf::Map(items) => items.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v),
            Vdf::Text(_) => None,
        }
    }

    fn text(&self, key: &str) -> Option<&str> {
        match self.get(key)? {
            Vdf::Text(t) => Some(t),
            Vdf::Map(_) => None,
        }
    }
}

enum Token {
    Text(String),
    Open,
    Close,
}

fn tokens(src: &str) -> Vec<Token> {
    let mut out = Vec::new();
    let mut chars = src.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '{' => out.push(Token::Open),
            '}' => out.push(Token::Close),
            '"' => {
                let mut s = String::new();
                while let Some(c) = chars.next() {
                    match c {
                        '"' => break,
                        '\\' => match chars.next() {
                            Some('n') => s.push('\n'),
                            Some('t') => s.push('\t'),
                            Some(other) => s.push(other),
                            None => break,
                        },
                        c => s.push(c),
                    }
                }
                out.push(Token::Text(s));
            }
            '/' if chars.peek() == Some(&'/') => {
                for c in chars.by_ref() {
                    if c == '\n' {
                        break;
                    }
                }
            }
            _ => {}
        }
    }
    out
}

/// Parses the top level of a file: a list of "key" value or "key" { ... } entries.
fn parse_vdf(src: &str) -> Vdf {
    let toks = tokens(src);
    let mut pos = 0;
    Vdf::Map(parse_entries(&toks, &mut pos, 0))
}

fn parse_entries(toks: &[Token], pos: &mut usize, depth: usize) -> Vec<(String, Vdf)> {
    let mut items = Vec::new();
    while *pos < toks.len() {
        match &toks[*pos] {
            Token::Close => {
                *pos += 1;
                return items;
            }
            Token::Open => *pos += 1,
            Token::Text(key) => {
                *pos += 1;
                match toks.get(*pos) {
                    Some(Token::Text(value)) => {
                        items.push((key.clone(), Vdf::Text(value.clone())));
                        *pos += 1;
                    }
                    // A file cannot make the parser recurse without limit.
                    Some(Token::Open) if depth < 16 => {
                        *pos += 1;
                        items.push((key.clone(), Vdf::Map(parse_entries(toks, pos, depth + 1))));
                    }
                    _ => {}
                }
            }
        }
    }
    items
}

/// The extra library folders of libraryfolders.vdf, in both its old and new layout.
fn library_paths(src: &str) -> Vec<String> {
    let Vdf::Map(top) = parse_vdf(src) else { return Vec::new() };
    let Some((_, Vdf::Map(folders))) = top.iter().find(|(k, _)| k.eq_ignore_ascii_case("libraryfolders")) else {
        return Vec::new();
    };
    folders
        .iter()
        .filter(|(k, _)| k.chars().all(|c| c.is_ascii_digit()))
        .filter_map(|(_, v)| match v {
            Vdf::Map(_) => v.text("path").map(str::to_string),
            Vdf::Text(t) => Some(t.clone()),
        })
        .collect()
}

/// App id, name and install folder of an appmanifest file.
fn parse_manifest(src: &str) -> Option<(String, String, String)> {
    let state = parse_vdf(src);
    let state = state.get("AppState")?;
    let appid = state.text("appid")?;
    if appid.is_empty() || !appid.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let name = state.text("name").filter(|n| !n.is_empty())?;
    let dir = state.text("installdir").unwrap_or_default();
    // The folder name is joined to a path: never let it leave the library.
    if dir.contains("..") || dir.contains('/') || dir.contains('\\') {
        return Some((appid.into(), name.into(), String::new()));
    }
    Some((appid.into(), name.into(), dir.into()))
}

// ---- Lutris ----

fn lutris(places: &Places) -> Vec<InstalledGame> {
    let Some(home) = places.home.as_ref().filter(|_| !places.windows) else { return Vec::new() };
    let mut games = Vec::new();
    for dir in [home.join(".config/lutris/games"), home.join(".var/app/net.lutris.Lutris/config/lutris/games")] {
        let Ok(entries) = fs::read_dir(&dir) else { continue };
        let mut files: Vec<PathBuf> =
            entries.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "yml")).collect();
        files.sort();
        for file in files {
            let Ok(text) = fs::read_to_string(&file) else { continue };
            let stem = file.file_stem().and_then(|s| s.to_str()).unwrap_or_default();
            games.extend(parse_lutris(&text, stem));
        }
    }
    games
}

/// One Lutris game file (games/<slug>-<number>.yml). Only the few plain "key: value" lines that
/// matter are read, so a full YAML parser is not needed.
fn parse_lutris(src: &str, file_stem: &str) -> Option<InstalledGame> {
    let (mut name, mut runner, mut exe, mut section) = (None, None, None, "");
    for line in src.lines() {
        let line = line.trim_end();
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        let indented = line.starts_with(' ');
        let Some((key, value)) = line.trim().split_once(':') else { continue };
        let value = unquote(value.trim());
        if !indented {
            section = if value.is_empty() { key } else { "" };
            match key {
                "name" => name = Some(value),
                "runner" => runner = Some(value),
                _ => {}
            }
        } else if section == "game" && (key == "exe" || (key == "main_file" && exe.is_none())) {
            exe = Some(value);
        }
    }
    let runner = runner.unwrap_or_default();
    // Steam games come from Steam itself.
    if runner == "steam" {
        return None;
    }
    let exe = exe.filter(|e| !e.is_empty())?;
    let app = file_name(&exe)?;
    let name = name.filter(|n| !n.is_empty()).unwrap_or_else(|| name_from_slug(file_stem));
    let wine = matches!(runner.as_str(), "wine" | "dxvk" | "proton") || app.to_lowercase().ends_with(".exe");
    Some(InstalledGame {
        name,
        launcher: "Lutris".into(),
        app,
        certain: false,
        note: Some(if wine {
            "Games run with Wine usually show the executable name as their window class.".into()
        } else {
            "Native games choose their own window class: start the game and check \"App in focus\".".into()
        }),
        kind: AppKind::Game,
        exe: None,
        folder: None,
    })
}

fn unquote(v: &str) -> String {
    let v = v.trim();
    for q in ['"', '\''] {
        if let Some(inner) = v.strip_prefix(q).and_then(|v| v.strip_suffix(q)) {
            return inner.to_string();
        }
    }
    v.to_string()
}

/// "the-witcher-3-1612345678" becomes "The Witcher 3".
fn name_from_slug(stem: &str) -> String {
    let (base, last) = stem.rsplit_once('-').unwrap_or((stem, ""));
    let base = if !last.is_empty() && last.chars().all(|c| c.is_ascii_digit()) { base } else { stem };
    base.split(['-', '_'])
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut c = w.chars();
            c.next().map(|f| f.to_uppercase().chain(c).collect::<String>()).unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The last part of a path written with either kind of slash.
fn file_name(path: &str) -> Option<String> {
    path.rsplit(['/', '\\']).next().filter(|n| !n.is_empty()).map(str::to_string)
}

// ---- Heroic ----

fn heroic_dirs(places: &Places) -> Vec<PathBuf> {
    if places.windows {
        places.appdata.iter().map(|a| a.join("heroic")).collect()
    } else if let Some(home) = &places.home {
        vec![home.join(".config/heroic"), home.join(".var/app/com.heroicgameslauncher.hgl/config/heroic")]
    } else {
        Vec::new()
    }
}

fn read_json(path: &Path) -> Option<serde_json::Value> {
    // Library files are small; a huge file is not one of Heroic's.
    if fs::metadata(path).ok()?.len() > 64 * 1024 * 1024 {
        return None;
    }
    // Some launchers write a byte order mark first.
    let text = fs::read_to_string(path).ok()?;
    serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()
}

fn str_of<'a>(v: &'a serde_json::Value, key: &str) -> Option<&'a str> {
    v.get(key)?.as_str().filter(|s| !s.is_empty())
}

fn heroic(places: &Places) -> Vec<InstalledGame> {
    let mut games = Vec::new();
    for dir in heroic_dirs(places) {
        // Epic (legendary): a map of app name to the installed game.
        if let Some(v) = read_json(&dir.join("legendaryConfig/legendary/installed.json"))
            && let Some(map) = v.as_object()
        {
            for (key, g) in map {
                let folder = Path::new(str_of(g, "install_path").unwrap_or_default());
                let exe = str_of(g, "executable").map(|e| folder.join(e));
                let title = str_of(g, "title").unwrap_or(key);
                games.extend(heroic_game(places, title, exe, str_of(g, "platform")));
            }
        }
        // GOG: installed.json lists folders; names are in the library cache, and the program is
        // named by the game's own goggame-*.info file.
        if let Some(v) = read_json(&dir.join("gog_store/installed.json")) {
            let titles = read_json(&dir.join("store_cache/gog_library.json"));
            for g in v.get("installed").and_then(|i| i.as_array()).into_iter().flatten() {
                let (Some(id), Some(path)) = (str_of(g, "appName"), str_of(g, "install_path")) else { continue };
                let title = titles
                    .as_ref()
                    .and_then(|t| t.get("games")?.as_array()?.iter().find(|x| str_of(x, "app_name") == Some(id)))
                    .and_then(|x| str_of(x, "title"))
                    .unwrap_or(id);
                games.extend(heroic_game(places, title, gog_executable(Path::new(path)), str_of(g, "platform")));
            }
        }
        // Games added by hand.
        if let Some(v) = read_json(&dir.join("sideload_apps/library.json")) {
            for g in v.get("games").and_then(|i| i.as_array()).into_iter().flatten() {
                if g.get("is_installed").and_then(|b| b.as_bool()) == Some(false) {
                    continue;
                }
                let install = g.get("install").unwrap_or(g);
                let exe = str_of(install, "executable").map(PathBuf::from);
                let title = str_of(g, "title").or(str_of(g, "app_name")).unwrap_or_default();
                games.extend(heroic_game(places, title, exe, str_of(install, "platform")));
            }
        }
    }
    let mut seen = HashSet::new();
    games.retain(|g| seen.insert((g.name.clone(), g.app.to_lowercase())));
    games
}

fn gog_executable(install: &Path) -> Option<PathBuf> {
    let mut infos: Vec<PathBuf> = fs::read_dir(install)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("goggame-") && n.ends_with(".info"))
        })
        .collect();
    infos.sort();
    let info = read_json(infos.first()?)?;
    let tasks = info.get("playTasks")?.as_array()?;
    let task = tasks.iter().find(|t| t.get("isPrimary").and_then(|p| p.as_bool()) == Some(true)).or(tasks.first())?;
    str_of(task, "path").map(|p| install.join(p))
}

fn heroic_game(places: &Places, title: &str, exe: Option<PathBuf>, platform: Option<&str>) -> Option<InstalledGame> {
    let app = file_name(&exe.as_ref()?.to_string_lossy())?;
    if title.is_empty() {
        return None;
    }
    let windows_game =
        platform.is_none_or(|p| p.eq_ignore_ascii_case("windows")) && app.to_lowercase().ends_with(".exe");
    let (certain, note) = if places.windows {
        (true, None)
    } else if windows_game {
        (false, Some("Games run with Wine usually show the executable name as their window class.".to_string()))
    } else {
        (
            false,
            Some("Native games choose their own window class: start the game and check \"App in focus\".".to_string()),
        )
    };
    Some(InstalledGame {
        name: title.to_string(),
        launcher: "Heroic".into(),
        app,
        certain,
        note,
        kind: AppKind::Game,
        exe,
        folder: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("perihub-test-games-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        root
    }

    fn put(path: PathBuf, text: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn linux(home: &Path) -> Places {
        Places { home: Some(home.to_path_buf()), ..Places::default() }
    }

    const MANIFEST: &str = "\"AppState\"\n{\n\t\"appid\"\t\t\"1245620\"\n\t\"name\"\t\t\"ELDEN RING\"\n\t\"installdir\"\t\t\"ELDEN RING\"\n}\n";

    #[test]
    fn reads_both_library_layouts_and_comments() {
        let new = "\"libraryfolders\"\n{\n // c\n \"0\" { \"path\" \"/home/a/.local/share/Steam\" \"apps\" { \"1\" \"2\" } }\n \"1\" { \"path\" \"D:\\\\Games\\\\Steam\" }\n}";
        assert_eq!(library_paths(new), ["/home/a/.local/share/Steam", r"D:\Games\Steam"]);
        let old = "\"LibraryFolders\"\n{\n\"TimeNextStatsReport\" \"1\"\n\"1\" \"/mnt/games\"\n}";
        assert_eq!(library_paths(old), ["/mnt/games"]);
        assert!(library_paths("garbage {{{ \"a\"").is_empty());
    }

    #[test]
    fn manifest_needs_a_numeric_id_and_a_safe_folder() {
        assert_eq!(parse_manifest(MANIFEST), Some(("1245620".into(), "ELDEN RING".into(), "ELDEN RING".into())));
        assert_eq!(parse_manifest("\"AppState\" { \"appid\" \"x\" \"name\" \"n\" }"), None);
        let evil = "\"AppState\" { \"appid\" \"5\" \"name\" \"n\" \"installdir\" \"..\\\\..\" }";
        assert_eq!(parse_manifest(evil), Some(("5".into(), "n".into(), String::new())));
        // Deep nesting does not overflow the stack.
        let deep = "\"a\" {".repeat(10_000);
        let _ = parse_vdf(&deep);
    }

    #[test]
    #[cfg(unix)]
    fn steam_on_linux_marks_proton_games_certain() {
        let home = temp("steam-linux");
        let steam = home.join(".local/share/Steam");
        let extra = home.join("lib2");
        put(steam.join("steamapps/appmanifest_1245620.acf"), MANIFEST);
        fs::create_dir_all(steam.join("steamapps/compatdata/1245620")).unwrap();
        put(
            steam.join("steamapps/appmanifest_228980.acf"),
            "\"AppState\" { \"appid\" \"228980\" \"name\" \"Steamworks Common Redistributables\" }",
        );
        put(
            steam.join("steamapps/libraryfolders.vdf"),
            &format!(
                "\"libraryfolders\" {{ \"0\" {{ \"path\" \"{}\" }} \"1\" {{ \"path\" \"{}\" }} }}",
                steam.display(),
                extra.display()
            ),
        );
        put(
            extra.join("steamapps/appmanifest_730.acf"),
            "\"AppState\" { \"appid\" \"730\" \"name\" \"Counter-Strike 2\" \"installdir\" \"cs\" }",
        );
        // The usual symlink to the same Steam folder is not a second copy.
        fs::create_dir_all(home.join(".steam")).unwrap();
        std::os::unix::fs::symlink(&steam, home.join(".steam/steam")).unwrap();

        let games = find(&linux(&home));
        assert_eq!(games.len(), 2, "{games:?}");
        assert_eq!(
            (games[0].name.as_str(), games[0].app.as_str(), games[0].certain),
            ("Counter-Strike 2", "steam_app_730", false)
        );
        assert!(games[0].note.is_some());
        assert_eq!(
            (games[1].name.as_str(), games[1].app.as_str(), games[1].certain),
            ("ELDEN RING", "steam_app_1245620", true)
        );
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn steam_on_windows_takes_the_executable_from_the_folder() {
        let root = temp("steam-win");
        let steam = root.join("Steam");
        put(steam.join("steamapps/appmanifest_1245620.acf"), MANIFEST);
        let game = steam.join("steamapps/common/ELDEN RING");
        put(game.join("eldenring.exe"), "0123456789");
        put(game.join("unins000.exe"), "0123456789012345");
        let places = Places { windows: true, program_files: vec![root.clone()], ..Places::default() };
        let games = find(&places);
        assert_eq!(games.len(), 1);
        assert_eq!((games[0].app.as_str(), games[0].certain), ("eldenring.exe", true));
        assert!(games[0].exe.as_ref().is_some_and(|e| e.is_file()), "{games:?}");
        put(game.join("launcher.exe"), "0123456789012345678");
        let games = find(&places);
        assert_eq!((games[0].app.as_str(), games[0].certain), ("launcher.exe", false));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn steam_icon_in_both_layouts() {
        let root = temp("steam-icon");
        let cache = root.join("Steam/appcache/librarycache");
        put(cache.join("730/header.jpg"), "banner");
        put(cache.join("730/07b806ae95311ba727fd4783332f751aeaea92da.jpg"), "new");
        put(cache.join("570_icon.jpg"), "old");
        let places = Places { windows: true, program_files: vec![root.clone()], ..Places::default() };
        assert_eq!(steam_icon_in(&places, "730").as_deref(), Some(&b"new"[..]));
        assert_eq!(steam_icon_in(&places, "570").as_deref(), Some(&b"old"[..]));
        assert_eq!(steam_icon_in(&places, "440"), None);
        assert_eq!(steam_icon_in(&places, "../730"), None);
        assert_eq!(steam_icon_in(&places, ""), None);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn lutris_game_files() {
        let wine = "name: The Witcher 3\nrunner: wine\ngame:\n  exe: C:\\Games\\Witcher3\\bin\\x64\\witcher3.exe\n  prefix: /home/a/Games/w3\nwine:\n  version: ge\n";
        let g = parse_lutris(wine, "the-witcher-3-1600000000").unwrap();
        assert_eq!((g.name.as_str(), g.app.as_str(), g.certain), ("The Witcher 3", "witcher3.exe", false));
        // No name in the file: the slug is used. Steam games are left to Steam.
        let native = "runner: linux\ngame:\n  exe: '/opt/games/Super Game/start.sh'\n";
        let g = parse_lutris(native, "super-game-1700000000").unwrap();
        assert_eq!((g.name.as_str(), g.app.as_str()), ("Super Game", "start.sh"));
        assert!(parse_lutris("runner: steam\ngame:\n  appid: 5\n", "x-1").is_none());
        assert!(parse_lutris("runner: linux\ngame:\n  prefix: /x\n", "x-1").is_none());
    }

    #[test]
    fn heroic_libraries() {
        let home = temp("heroic");
        let dir = home.join(".config/heroic");
        put(
            dir.join("legendaryConfig/legendary/installed.json"),
            r#"{"Fortnite":{"title":"Fortnite","executable":"FortniteGame/Binaries/Win64/FortniteClient-Win64-Shipping.exe","platform":"Windows"},"x":{"title":"No exe"}}"#,
        );
        let gog = home.join("gog/Cyberpunk");
        put(gog.join("goggame-1.info"), r#"{"playTasks":[{"path":"bin/x64/Cyberpunk2077.exe","isPrimary":true}]}"#);
        put(
            dir.join("gog_store/installed.json"),
            &format!(
                r#"{{"installed":[{{"appName":"1","install_path":"{}","platform":"windows"}}]}}"#,
                gog.display().to_string().replace('\\', "\\\\")
            ),
        );
        put(dir.join("store_cache/gog_library.json"), r#"{"games":[{"app_name":"1","title":"Cyberpunk 2077"}]}"#);
        put(
            dir.join("sideload_apps/library.json"),
            r#"{"games":[{"app_name":"s","title":"Mine","is_installed":true,"install":{"executable":"/games/mine","platform":"linux"}},{"app_name":"t","title":"Gone","is_installed":false,"install":{"executable":"/g/gone.exe"}}]}"#,
        );
        put(dir.join("legendaryConfig/legendary/../../broken.json"), "{");
        let games = find(&linux(&home));
        let names: Vec<_> = games.iter().map(|g| (g.name.as_str(), g.app.as_str(), g.certain)).collect();
        assert_eq!(
            names,
            [
                ("Cyberpunk 2077", "Cyberpunk2077.exe", false),
                ("Fortnite", "FortniteClient-Win64-Shipping.exe", false),
                ("Mine", "mine", false),
            ]
        );
        let on_windows = Places { windows: true, appdata: Some(home.join(".config")), ..Places::default() };
        let games = find(&on_windows);
        assert_eq!(games.len(), 3);
        assert!(games.iter().all(|g| g.certain));
        let _ = fs::remove_dir_all(&home);
    }

    const LIBRARIES_NEW: &str = include_str!("../tests/fixtures/games/libraryfolders_new.vdf");
    const LIBRARIES_OLD: &str = include_str!("../tests/fixtures/games/libraryfolders_old.vdf");
    const CYBERPUNK: &str = include_str!("../tests/fixtures/games/appmanifest_1091500.acf");
    const EPIC_UNREAL: &str = include_str!("../tests/fixtures/games/epic_unreal.item");
    const EPIC_PLAIN: &str = include_str!("../tests/fixtures/games/epic_plain.item");
    const EPIC_DLC: &str = include_str!("../tests/fixtures/games/epic_dlc.item");
    const EPIC_UNFINISHED: &str = include_str!("../tests/fixtures/games/epic_unfinished.item");

    /// A path as it is written inside a JSON or VDF string (backslashes doubled).
    fn escaped(p: &Path) -> String {
        p.display().to_string().replace('\\', "\\\\")
    }

    #[test]
    fn windows_library_folders_in_both_layouts() {
        assert_eq!(
            library_paths(LIBRARIES_NEW),
            [r"C:\Program Files (x86)\Steam", r"D:\SteamLibrary", "E:/Steam Games"]
        );
        assert_eq!(library_paths(LIBRARIES_OLD), [r"D:\SteamLibrary", r"E:\Games\Steam Games"]);
        // Written by a Steam that does not double the backslashes.
        assert_eq!(library_paths("\"libraryfolders\" { \"1\" \"D:/Games\" }"), ["D:/Games"]);
    }

    #[test]
    fn windows_manifest_and_names() {
        assert_eq!(
            parse_manifest(CYBERPUNK),
            Some(("1091500".into(), "Cyberpunk 2077".into(), "Cyberpunk 2077".into()))
        );
        assert_eq!(
            file_name(r"C:\Games\Cyberpunk 2077\bin\x64\Cyberpunk2077.exe").as_deref(),
            Some("Cyberpunk2077.exe")
        );
        assert_eq!(file_name("Binaries/Win64/RocketThing.exe").as_deref(), Some("RocketThing.exe"));
        assert_eq!(file_name(r"Binaries\Win64\"), None);
    }

    #[test]
    fn steam_on_windows_in_a_registry_folder_with_a_second_library_and_a_nested_program() {
        let root = temp("steam-win-registry");
        // Steam is not in Program Files: only the registry says where it is.
        let steam = root.join("Apps/Valve Steam");
        let library = root.join("SteamLibrary");
        let vdf = LIBRARIES_NEW
            .replace(r"C:\\Program Files (x86)\\Steam", &escaped(&steam))
            .replace(r"D:\\SteamLibrary", &escaped(&library))
            .replace("E:/Steam Games", &escaped(&root.join("missing drive")));
        put(steam.join("steamapps/libraryfolders.vdf"), &vdf);
        put(
            steam.join("steamapps/appmanifest_228980.acf"),
            "\"AppState\" { \"appid\" \"228980\" \"name\" \"Steamworks Common Redistributables\" }",
        );
        put(library.join("steamapps/appmanifest_1091500.acf"), CYBERPUNK);
        let game = library.join("steamapps/common/Cyberpunk 2077");
        put(game.join("bin/x64/Cyberpunk2077.exe"), "0123456789");
        put(game.join("REDprelauncher.exe"), "01234567890123456789012345");
        put(game.join("_CommonRedist/vcredist_x64.exe"), "0123456789012345678901234567890123456789");
        put(game.join("bin/x64/crashreporter.exe"), "x");
        // An Unreal game: a small program in the folder, the real one deeper.
        put(
            library.join("steamapps/appmanifest_1.acf"),
            "\"AppState\" { \"appid\" \"1\" \"name\" \"Unreal Thing\" \"installdir\" \"UnrealThing\" }",
        );
        let unreal = library.join("steamapps/common/UnrealThing");
        put(unreal.join("Thing.exe"), "0123");
        put(unreal.join("Thing/Binaries/Win64/Thing-Win64-Shipping.exe"), "0123456789012345");
        // The same, one folder deeper (Marvel Rivals).
        put(
            library.join("steamapps/appmanifest_3.acf"),
            "\"AppState\" { \"appid\" \"3\" \"name\" \"Deep Thing\" \"installdir\" \"DeepThing\" }",
        );
        let deep = library.join("steamapps/common/DeepThing");
        put(deep.join("Deep_Launcher.exe"), "0123456789012345678901234567");
        put(deep.join("DeepGame/Deep/Binaries/Win64/Deep-Win64-Shipping.exe"), "0123");
        put(unreal.join("Engine/Binaries/Win64/CrashReportClient.exe"), "0123456789012345678901234567");
        // A manifest without a folder name never takes another game's program.
        put(library.join("steamapps/appmanifest_2.acf"), "\"AppState\" { \"appid\" \"2\" \"name\" \"No Folder\" }");

        let places = Places { windows: true, steam_dirs: vec![steam.clone(), steam.clone()], ..Places::default() };
        let games: Vec<_> = find(&places).into_iter().map(|g| (g.name, g.launcher, g.app, g.certain)).collect();
        let row = |n: &str, a: &str, c: bool| (n.to_string(), "Steam".to_string(), a.to_string(), c);
        assert_eq!(
            games,
            [
                // Two programs outside Redist folders: the bigger one, and not sure.
                row("Cyberpunk 2077", "REDprelauncher.exe", false),
                row("Deep Thing", "Deep-Win64-Shipping.exe", true),
                row("Unreal Thing", "Thing-Win64-Shipping.exe", true),
            ]
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn steam_on_windows_in_the_default_program_files_folder() {
        let root = temp("steam-win-default");
        let steam = root.join("Program Files (x86)/Steam");
        put(steam.join("steamapps/appmanifest_1091500.acf"), CYBERPUNK);
        put(steam.join("steamapps/common/Cyberpunk 2077/bin/x64/Cyberpunk2077.exe"), "0123456789");
        let places =
            Places { windows: true, program_files: vec![root.join("Program Files (x86)")], ..Places::default() };
        let games = find(&places);
        assert_eq!(games.len(), 1, "{games:?}");
        assert_eq!((games[0].app.as_str(), games[0].certain), ("Cyberpunk2077.exe", true));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn epic_manifests_of_the_launcher() {
        let root = temp("epic");
        let manifests = root.join("Epic/EpicGamesLauncher/Data/Manifests");
        let game = root.join("Games/Example Shooter");
        let item = |text: &str| text.replace("@DIR@", &escaped(&game));
        put(manifests.join("ABC123.item"), &item(EPIC_UNREAL));
        put(manifests.join("DEF456.item"), EPIC_PLAIN);
        put(manifests.join("GHI789.ITEM"), EPIC_DLC);
        put(manifests.join("JKL.item"), EPIC_UNFINISHED);
        put(manifests.join("broken.item"), "{");
        put(manifests.join("notes.txt"), EPIC_PLAIN);
        // The program of an Unreal game is not the one the manifest names.
        put(game.join("Example.exe"), "0123");
        put(game.join("Example/Binaries/Win64/Example-Win64-Shipping.exe"), "0123456789");
        put(game.join("Engine/Binaries/Win64/CrashReportClient.exe"), "0123456789012345678901234567");

        let places = Places { windows: true, program_data: Some(root.clone()), ..Places::default() };
        let games: Vec<_> = find(&places).into_iter().map(|g| (g.name, g.launcher, g.app, g.certain)).collect();
        let row = |n: &str, a: &str| (n.to_string(), "Epic".to_string(), a.to_string(), true);
        assert_eq!(
            games,
            [row("Example Shooter", "Example-Win64-Shipping.exe"), row("Rocket Thing", "RocketThing.exe")]
        );
        // Not Windows: the launcher's folder is not looked at.
        let elsewhere = Places { program_data: Some(root.clone()), ..Places::default() };
        assert!(find(&elsewhere).is_empty());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn epic_manifest_fields() {
        let json = |t: &str| serde_json::from_str::<serde_json::Value>(t.trim_start_matches('\u{feff}')).unwrap();
        let plain = parse_epic(&json(EPIC_PLAIN)).unwrap();
        assert_eq!((plain.name.as_str(), plain.app.as_str(), plain.certain), ("Rocket Thing", "RocketThing.exe", true));
        assert!(parse_epic(&json(EPIC_DLC)).is_none());
        assert!(parse_epic(&json(EPIC_UNFINISHED)).is_none());
        // The window's process, when the launcher knows it, wins.
        let named =
            r#"{"AppName":"a","DisplayName":"A","LaunchExecutable":"Stub.exe","MainWindowProcessName":"Real.exe"}"#;
        assert_eq!(parse_epic(&json(named)).unwrap().app, "Real.exe");
        // Nothing to start: nothing to suggest.
        assert!(parse_epic(&json(r#"{"AppName":"a","DisplayName":"A","LaunchExecutable":""}"#)).is_none());
        // No display name: the app name.
        assert_eq!(parse_epic(&json(r#"{"AppName":"a","LaunchExecutable":"x.exe"}"#)).unwrap().name, "a");
    }

    #[test]
    fn byte_order_mark_does_not_hide_a_json_file() {
        let dir = temp("bom");
        put(dir.join("a.json"), EPIC_PLAIN);
        assert!(EPIC_PLAIN.starts_with('\u{feff}'));
        assert!(read_json(&dir.join("a.json")).is_some());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn nothing_installed_gives_nothing() {
        let home = temp("empty");
        assert!(find(&linux(&home)).is_empty());
        let _ = fs::remove_dir_all(&home);
    }
}
