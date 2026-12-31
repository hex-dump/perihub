//! The games and programs installed on this computer, sorted into kinds, to choose what App profiles follow.
//!
//! Read only, like [`crate::games`], whose games come first. On Windows it adds the games Windows itself has
//! recognized (the list its Game Bar keeps in the registry), which are not tied to a launcher, and the programs of
//! the Start menu. Nothing is run and the network is not used.

use serde::{Deserialize, Serialize};

use crate::games::InstalledGame;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AppKind {
    Game,
    Office,
    Design,
    Code,
    Internet,
    /// Also a kind written by a newer version.
    #[default]
    #[serde(other)]
    Other,
}

/// Programs by the start of their file name (lowercase).
const KINDS: [(AppKind, &[&str]); 4] = [
    (
        AppKind::Office,
        &[
            "winword",
            "excel",
            "powerpnt",
            "outlook",
            "olk",
            "onenote",
            "msaccess",
            "mspub",
            "visio",
            "winproj",
            "soffice",
            "swriter",
            "scalc",
            "simpress",
            "sdraw",
            "sbase",
            "smath",
            "wps",
            "acrobat",
            "acrord",
            "okular",
            "sumatrapdf",
            "foxit",
            "obsidian",
            "notion",
            "evernote",
            "joplin",
            "onlyoffice",
            "desktopeditors",
        ],
    ),
    (
        AppKind::Design,
        &[
            "photoshop",
            "illustrator",
            "indesign",
            "afterfx",
            "adobe ",
            "lightroom",
            "affinity",
            "designer",
            "photo",
            "publisher",
            "figma",
            "gimp",
            "inkscape",
            "krita",
            "blender",
            "blockbench",
            "aseprite",
            "maya",
            "3dsmax",
            "cinema 4d",
            "zbrush",
            "sketchup",
            "acad",
            "sldworks",
            "fusion360",
            "freecad",
            "resolve",
            "vegas",
            "capcut",
            "kdenlive",
            "shotcut",
            "obs64",
            "obs32",
            "obs",
            "streamlabs",
            "audacity",
            "reaper",
            "fl64",
            "ableton",
            "canva",
            "paintdotnet",
            "mspaint",
        ],
    ),
    (
        AppKind::Code,
        &[
            "code",
            "vscodium",
            "cursor",
            "windsurf",
            "antigravity",
            "qoder",
            "devenv",
            "sublime_text",
            "notepad++",
            "idea",
            "pycharm",
            "webstorm",
            "phpstorm",
            "rider",
            "clion",
            "goland",
            "rustrover",
            "datagrip",
            "studio64",
            "eclipse",
            "netbeans",
            "zed",
            "windowsterminal",
            "powershell",
            "pwsh",
            "cmd",
            "git-bash",
            "git-cmd",
            "git-gui",
            "docker",
            "postman",
            "cmake-gui",
            "dbeaver",
        ],
    ),
    (
        AppKind::Internet,
        &[
            "chrome",
            "firefox",
            "msedge",
            "brave",
            "opera",
            "vivaldi",
            "librewolf",
            "zen",
            "arc",
            "tor",
            "discord",
            "vesktop",
            "telegram",
            "whatsapp",
            "slack",
            "signal",
            "zoom",
            "teams",
            "ms-teams",
            "skype",
            "thunderbird",
            "spotify",
        ],
    ),
];

/// The kind of a program that is not a known game, from its file name. The whole name or, for a name long enough to
/// say something, its start: "photoshop beta.exe", not "coder.exe".
pub fn kind_of(app: &str) -> AppKind {
    let app = app.to_lowercase();
    let name = app.strip_suffix(".exe").unwrap_or(&app);
    let is = |known: &&str| name == *known || (known.len() > 5 && name.starts_with(known));
    KINDS.iter().find(|(_, known)| known.iter().any(is)).map_or(AppKind::Other, |(kind, _)| *kind)
}

/// A path to compare: the long-path prefix Windows adds to a real path does not count, nor does the slash used.
pub(crate) fn plain(path: &str) -> String {
    let path = path.replace('/', "\\").to_lowercase();
    path.strip_prefix(r"\\?\").unwrap_or(&path).trim_end_matches('\\').to_string()
}

/// Whether a file is somewhere inside a folder.
pub(crate) fn inside(path: &str, folder: &str) -> bool {
    let folder = plain(folder);
    !folder.is_empty() && plain(path).strip_prefix(&folder).is_some_and(|rest| rest.starts_with('\\'))
}

/// How the name of a folder of games ends, in the languages of the interface.
#[cfg(any(windows, test))]
const GAMES: [&str; 9] = ["games", "juegos", "jogos", "jeux", "spiele", "giochi", "gry", "oyunlar", "游戏"];

/// A game's own folder and its name, when it is in one of the folders where games are kept: "Games" (also
/// "Epic Games", "GOG Games", ...) and Steam's "common".
#[cfg(any(windows, test))]
fn game_folder(path: &str) -> Option<(&str, &str)> {
    let mut start = 0;
    let mut parent = "";
    for part in path.split('\\') {
        let end = start + part.len();
        let lower = parent.to_lowercase();
        // The last part is the program itself: one straight in "Games" has no folder of its own.
        if (GAMES.iter().any(|g| lower.ends_with(g)) || lower == "common")
            && end < path.len()
            && !part.to_lowercase().starts_with("launcher")
        {
            return Some((&path[..end], part));
        }
        parent = part;
        start = end + 1;
    }
    None
}

#[cfg(any(windows, test))]
fn file_name(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

#[cfg(any(windows, test))]
fn stem(path: &str) -> &str {
    let name = file_name(path);
    name.len()
        .checked_sub(4)
        .and_then(|at| name.split_at_checked(at))
        .map_or(name, |(stem, end)| if end.eq_ignore_ascii_case(".exe") { stem } else { name })
}

#[cfg(any(windows, test))]
fn entry(name: &str, launcher: &str, kind: AppKind, path: &str, folder: Option<&str>) -> InstalledGame {
    InstalledGame {
        name: name.to_string(),
        launcher: launcher.to_string(),
        app: file_name(path).to_string(),
        certain: true,
        note: None,
        kind,
        exe: Some(path.into()),
        folder: folder.map(Into::into),
    }
}

/// Adds the games Windows knows and the programs of the Start menu (name and program) to the launchers' games,
/// each once. Two programs in different places may share a file name: both are listed.
#[cfg(any(windows, test))]
fn merge(found: &mut Vec<InstalledGame>, mut games: Vec<String>, mut programs: Vec<(String, String)>) {
    let known = |found: &[InstalledGame], path: &str| {
        found.iter().any(|g| {
            g.exe
                .as_ref()
                .map_or(g.app.eq_ignore_ascii_case(file_name(path)), |exe| plain(&exe.to_string_lossy()) == plain(path))
                || g.folder.as_ref().is_some_and(|f| inside(path, &f.to_string_lossy()))
        })
    };
    // The shortest name first: the game, not its variant for the anti-cheat; "OneNote", not one of its extras.
    games.sort_by_key(|p| (file_name(p).len(), p.to_lowercase()));
    programs.sort_by_key(|(name, _)| (name.len(), name.to_lowercase()));
    // The Start menu has a game's real name; its folder can only guess it.
    for (name, path) in &programs {
        if let Some((folder, _)) = game_folder(path)
            && !known(found, path)
        {
            found.push(entry(name, "", AppKind::Game, path, Some(folder)));
        }
    }
    for path in games {
        if !known(found, &path) {
            let (folder, name) = game_folder(&path).unzip();
            found.push(entry(name.unwrap_or(stem(&path)), "", AppKind::Game, &path, folder));
        }
    }
    for (name, path) in programs {
        if !known(found, &path) {
            found.push(entry(&name, "", kind_of(file_name(&path)), &path, None));
        }
    }
}

/// The programs of a folder the user chose, by name: those straight in it, and the main one of each folder inside. Of
/// a program chosen by its file, that one.
#[cfg(any(windows, test))]
fn in_folder(folder: &std::path::Path) -> Vec<(String, String)> {
    if folder.is_file() {
        let path = folder.to_string_lossy().into_owned();
        return vec![(chosen(&path).name, path)];
    }
    let mut found = Vec::new();
    // shortcut: at most 1000 entries, so that a whole drive does not take minutes; raise it if a library is bigger.
    for e in std::fs::read_dir(folder).into_iter().flatten().flatten().take(1000) {
        let path = e.path();
        let name = e.file_name().to_string_lossy().into_owned();
        let lower = name.to_lowercase();
        if e.file_type().is_ok_and(|t| t.is_dir()) {
            if let Some((exe, _)) = crate::games::game_exe(&path) {
                found.push((name, exe.to_string_lossy().into_owned()));
            }
        } else if lower.ends_with(".exe") && !crate::games::not_the_program(&lower) {
            found.push((stem(&name).to_string(), path.to_string_lossy().into_owned()));
        }
    }
    found
}

/// Everything found: the games and, on Windows, the other programs and those of the folders the user chose. Never
/// fails: what cannot be read gives nothing.
#[cfg_attr(not(windows), allow(unused_variables))]
pub fn installed(folders: &[String]) -> Vec<InstalledGame> {
    #[cfg(not(windows))]
    let found = crate::games::installed_games();
    #[cfg(windows)]
    let mut found = crate::games::installed_games();
    #[cfg(windows)]
    {
        merge(&mut found, windows::known_games(), windows::start_menu());
        merge(&mut found, Vec::new(), folders.iter().flat_map(|f| in_folder(std::path::Path::new(f))).collect());
    }
    for g in &found {
        if let Some(exe) = &g.exe {
            crate::app_icons::installed_at(&g.app, exe);
            crate::app_icons::installed_at(&exe.to_string_lossy(), exe);
        }
    }
    found
}

/// A program chosen by hand.
#[cfg(any(windows, test))]
pub fn chosen(path: &str) -> InstalledGame {
    let folder = game_folder(path);
    let kind = if folder.is_some() { AppKind::Game } else { kind_of(file_name(path)) };
    let name = folder.map_or(stem(path), |(_, name)| name);
    entry(name, "", kind, path, folder.map(|(folder, _)| folder))
}

/// What a shortcut (.lnk) opens: the program and its arguments. Only shortcuts to a file on this computer say it.
/// The layout is Microsoft's [MS-SHLLINK].
#[cfg(any(windows, test))]
fn shortcut(data: &[u8]) -> Option<(String, String)> {
    let u16_at = |at: usize| Some(u16::from_le_bytes(*data.get(at..)?.first_chunk()?));
    let u32_at = |at: usize| Some(u32::from_le_bytes(*data.get(at..)?.first_chunk()?) as usize);
    let wide = |bytes: &[u8]| {
        let units: Vec<u16> = bytes.as_chunks::<2>().0.iter().map(|b| u16::from_le_bytes(*b)).collect();
        String::from_utf16_lossy(units.split(|u| *u == 0).next().unwrap_or_default())
    };
    // shortcut: text that is not Unicode is read as Latin-1, so a path in another alphabet is not found; read it in
    // the system's code page if someone misses a program.
    let narrow = |bytes: &[u8]| bytes.iter().take_while(|b| **b != 0).map(|b| char::from(*b)).collect::<String>();

    if u32_at(0)? != 0x4c {
        return None;
    }
    let flags = u32_at(20)?;
    let mut at = 0x4c;
    if flags & 0x01 != 0 {
        at += 2 + usize::from(u16_at(at)?);
    }
    if flags & 0x02 == 0 {
        return None;
    }
    let info = data.get(at..at + u32_at(at)?)?;
    let part = |field: usize| info.get(u32_at(at + field)?..);
    if u32_at(at + 8)? & 0x01 == 0 {
        return None;
    }
    let target = if u32_at(at + 4)? >= 0x24 {
        wide(part(28)?) + &wide(part(32)?)
    } else {
        narrow(part(16)?) + &narrow(part(24)?)
    };
    at += info.len();
    // The name, the relative path and the working folder come before the arguments.
    let mut arguments = String::new();
    for flag in [0x04, 0x08, 0x10, 0x20] {
        if flags & flag != 0 {
            let unicode = flags & 0x80 != 0;
            let end = at + 2 + usize::from(u16_at(at)?) * if unicode { 2 } else { 1 };
            let text = data.get(at + 2..end)?;
            if flag == 0x20 {
                arguments = if unicode { wide(text) } else { narrow(text) };
            }
            at = end;
        }
    }
    Some((target, arguments))
}

/// The program a shortcut is for, or None for a document, an uninstaller or a part of Windows.
#[cfg(any(windows, test))]
fn program(name: &str, target: &str, arguments: &str, windows: &str) -> Option<String> {
    let lower = file_name(target).to_lowercase();
    if !lower.ends_with(".exe")
        || inside(target, windows)
        || name.to_lowercase().contains("uninstall")
        || crate::games::not_the_program(&lower)
        || ["updater", "errorreport"].iter().any(|s| lower.contains(s))
    {
        return None;
    }
    // Discord and others start from an updater, which is told the program to open.
    if lower == "update.exe" {
        let (_, app) = arguments.split_once("--processStart")?;
        let app = app.trim_start_matches(['=', ' ', '"']).split(['"', ' ']).next()?;
        let folder = target.strip_suffix(file_name(target))?;
        return app.to_lowercase().ends_with(".exe").then(|| format!("{folder}{app}"));
    }
    Some(target.to_string())
}

#[cfg(windows)]
mod windows {
    use std::fs;
    use std::path::{Path, PathBuf};

    use windows_sys::Win32::System::Registry::HKEY_CURRENT_USER;

    use crate::games::{registry_keys, registry_string};

    /// The games Windows has recognized while they ran, that are still installed.
    pub fn known_games() -> Vec<String> {
        const LIST: &str = r"System\GameConfigStore\Children";
        registry_keys(HKEY_CURRENT_USER, LIST)
            .iter()
            .filter_map(|key| registry_string(HKEY_CURRENT_USER, &format!(r"{LIST}\{key}"), "MatchedExeFullPath"))
            .filter(|path| Path::new(path).is_file())
            .collect()
    }

    pub fn start_menu() -> Vec<(String, String)> {
        let windows = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        let mut folders: Vec<(PathBuf, u8)> = ["ProgramData", "APPDATA"]
            .iter()
            .filter_map(std::env::var_os)
            .map(|v| (PathBuf::from(v).join(r"Microsoft\Windows\Start Menu\Programs"), 0))
            .collect();
        let mut found = Vec::new();
        while let Some((folder, depth)) = folders.pop() {
            for e in fs::read_dir(folder).into_iter().flatten().flatten() {
                let path = e.path();
                if e.file_type().is_ok_and(|t| t.is_dir()) {
                    if depth < 3 {
                        folders.push((path, depth + 1));
                    }
                } else if path.extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk"))
                    && let Some(name) = path.file_stem().map(|n| n.to_string_lossy().into_owned())
                    && let Some((target, arguments)) = fs::read(&path).ok().and_then(|data| super::shortcut(&data))
                    && Path::new(&target).is_file()
                    && let Some(program) = super::program(&name, &target, &arguments, &windows)
                {
                    // An updater's program is in a folder that changes with each version: its icon is the updater's.
                    if program != target {
                        crate::app_icons::installed_at(super::file_name(&program), Path::new(&target));
                        crate::app_icons::installed_at(&program, Path::new(&target));
                    }
                    found.push((name, program));
                }
            }
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sorts_programs_into_kinds() {
        for (app, kind) in [
            ("WINWORD.EXE", AppKind::Office),
            ("obs64.exe", AppKind::Design),
            ("Photoshop Beta.exe", AppKind::Design),
            ("Code.exe", AppKind::Code),
            ("coder.exe", AppKind::Other),
            ("firefox.exe", AppKind::Internet),
            ("whatever.exe", AppKind::Other),
        ] {
            assert_eq!(kind_of(app), kind, "{app}");
        }
    }

    #[test]
    fn a_kind_of_a_newer_version_is_other() {
        assert_eq!(serde_json::from_str::<AppKind>("\"music\"").unwrap(), AppKind::Other);
        assert_eq!(serde_json::to_string(&AppKind::Game).unwrap(), "\"game\"");
    }

    #[test]
    fn a_file_is_inside_its_folder_only() {
        assert!(inside(r"C:\Games\Rivals\Bin\game.exe", r"\\?\c:\games\rivals"));
        assert!(inside("c:/games/rivals/game.exe", r"C:\Games\Rivals\"));
        assert!(!inside(r"C:\Games\Rivals 2\game.exe", r"C:\Games\Rivals"));
        assert!(!inside(r"C:\Games\game.exe", ""));
    }

    #[test]
    fn each_program_once_with_its_best_name() {
        let launcher = entry("Rivals", "Steam", AppKind::Game, r"C:\S\common\R\Rivals.exe", Some(r"C:\S\common\R"));
        let mut found = vec![launcher];
        let s = String::from;
        merge(
            &mut found,
            vec![
                s(r"C:\S\common\R\Bin\Rivals-Win64-Shipping.exe"),
                s(r"C:\Epic Games\Fort\Bin\Fort_EAC.exe"),
                s(r"C:\Epic Games\Fort\Bin\Fort.exe"),
                s(r"D:\Games\Cyber 2077\bin\Cyber2077.exe"),
                s(r"C:\Tools\pad.exe"),
            ],
            vec![
                (s("Cyber Two"), s(r"D:\Games\Cyber 2077\bin\Cyber2077.exe")),
                (s("Notes (new)"), s(r"C:\Office\ONENOTE.EXE")),
                (s("OneNote"), s(r"C:\Office\ONENOTE.EXE")),
                (s("Word"), s(r"C:\Office\WINWORD.EXE")),
                (s("Epic Games Launcher"), s(r"C:\Epic Games\Launcher\EpicGamesLauncher.exe")),
                (s("Another program: Pad"), s(r"C:\Other\Pad.exe")),
                (s("Same pad"), s(r"c:/tools/PAD.exe")),
            ],
        );
        let rows: Vec<_> = found.iter().map(|g| (g.name.as_str(), g.app.as_str(), g.kind)).collect();
        assert_eq!(
            rows,
            [
                ("Rivals", "Rivals.exe", AppKind::Game),
                ("Cyber Two", "Cyber2077.exe", AppKind::Game),
                ("pad", "pad.exe", AppKind::Game),
                ("Fort", "Fort.exe", AppKind::Game),
                ("Word", "WINWORD.EXE", AppKind::Office),
                ("OneNote", "ONENOTE.EXE", AppKind::Office),
                ("Epic Games Launcher", "EpicGamesLauncher.exe", AppKind::Other),
                ("Another program: Pad", "Pad.exe", AppKind::Other),
            ]
        );
        assert_eq!(found[3].folder.as_deref(), Some(std::path::Path::new(r"C:\Epic Games\Fort")));
    }

    #[test]
    fn a_program_chosen_by_hand() {
        let game = chosen(r"D:\Games\Cyber 2077\bin\Cyber2077.exe");
        assert_eq!((game.name.as_str(), game.kind), ("Cyber 2077", AppKind::Game));
        let word = chosen(r"C:\Office\WINWORD.EXE");
        assert_eq!((word.name.as_str(), word.kind, word.folder), ("WINWORD", AppKind::Office, None));
        assert_eq!(chosen(r"C:\Games\loose.exe").folder, None);
    }

    #[test]
    fn a_folder_the_user_chose() {
        let root = std::env::temp_dir().join(format!("perihub-scan-{}", std::process::id()));
        for (file, size) in [
            ("Loose.exe", 1),
            ("unins000.exe", 1),
            ("Fort/bin/Fort.exe", 9),
            ("Fort/helper.exe", 1),
            ("Notes/a.txt", 1),
        ] {
            let path = root.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, vec![0; size]).unwrap();
        }
        let one = in_folder(&root.join("Loose.exe"));
        assert_eq!((one.len(), one[0].0.as_str()), (1, "Loose"));
        let mut found = in_folder(&root);
        std::fs::remove_dir_all(&root).unwrap();
        found.sort();
        let names: Vec<_> =
            found.iter().map(|(name, path)| (name.as_str(), path.ends_with(&format!("{name}.exe")))).collect();
        assert_eq!(names, [("Fort", true), ("Loose", true)]);
        assert!(in_folder(&root).is_empty());
        assert_eq!(chosen(r"D:\Juegos\Peak\PEAK.exe").kind, AppKind::Game);
    }

    /// A shortcut with a target, and a name before its arguments.
    fn link(target: &str, unicode: bool, arguments: &str) -> Vec<u8> {
        let wide = |s: &str| s.encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<u8>>();
        let mut data = vec![0u8; 0x4c];
        data[0] = 0x4c;
        data[20] = 0x01 | 0x02 | 0x04 | 0x20 | 0x80;
        data.extend([3, 0, 9, 9, 9]);
        let header: u32 = if unicode { 0x24 } else { 0x1c };
        let text = if unicode { [wide(target), vec![0, 0]].concat() } else { [target.as_bytes(), &[0]].concat() };
        let empty = header + text.len() as u32;
        let size = empty + 2;
        for v in [size, header, 1, 0, header, 0, empty] {
            data.extend(v.to_le_bytes());
        }
        if unicode {
            data.extend(header.to_le_bytes());
            data.extend(empty.to_le_bytes());
        }
        data.extend(text);
        data.extend([0, 0]);
        for s in ["Name", arguments] {
            data.extend((s.encode_utf16().count() as u16).to_le_bytes());
            data.extend(wide(s));
        }
        data
    }

    #[test]
    fn reads_what_a_shortcut_opens() {
        let target = r"C:\Apps\Diseño\app.exe";
        assert_eq!(shortcut(&link(target, true, "--new")), Some((target.into(), "--new".into())));
        let plain = r"C:\Apps\app.exe";
        assert_eq!(shortcut(&link(plain, false, "")), Some((plain.into(), String::new())));
        // Cut anywhere, it gives nothing and never panics.
        let whole = link(plain, true, "-x");
        for end in 0..whole.len() {
            assert_eq!(shortcut(&whole[..end]), None);
        }
    }

    #[test]
    fn keeps_programs_only() {
        let of = |name: &str, target: &str, arguments: &str| program(name, target, arguments, r"C:\Windows");
        assert_eq!(of("Word", r"C:\Office\WINWORD.EXE", "").as_deref(), Some(r"C:\Office\WINWORD.EXE"));
        assert_eq!(of("Read me", r"C:\App\readme.pdf", ""), None);
        assert_eq!(of("Uninstall App", r"C:\App\remove.exe", ""), None);
        assert_eq!(of("App", r"C:\App\unins000.exe", ""), None);
        assert_eq!(of("Prompt", r"C:\WINDOWS\system32\cmd.exe", "/k x"), None);
        let chat = r"C:\Chat\Update.exe";
        assert_eq!(of("Chat", chat, "--processStart Chat.exe").as_deref(), Some(r"C:\Chat\Chat.exe"));
        assert_eq!(of("Chat", chat, "--processStart=\"My.exe\" -a").as_deref(), Some(r"C:\Chat\My.exe"));
        assert_eq!(of("Chat", chat, ""), None);
    }
}
