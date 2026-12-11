//! Lets games that speak GameSense find PeriHub, when the user asks for it and SteelSeries GG is not there.
//!
//! A GameSense game looks for the server in `coreProps.json`, a small JSON file SteelSeries Engine writes when it
//! starts, with the server's address under `address` (host and port). SteelSeries' public SDK documentation gives
//! its place: `%PROGRAMDATA%/SteelSeries/SteelSeries Engine 3/coreProps.json` on Windows. Games on Linux run under
//! Proton, so the same path sits in each Proton prefix: `<prefix>/drive_c/ProgramData/…`.
//!
//! **PeriHub only ever writes or removes a file of its own**, one that carries the marker below. A file that has
//! none (GG's, a user's, another program's) is left as it is, and so is the folder of an installed GG: PeriHub
//! never takes over GG's discovery file. [`super::allow::gamesense_allowed`] says when PeriHub may write at all.

use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::{Value, json};

use crate::error::Result;

pub const FILE_NAME: &str = "coreProps.json";
/// What a file of PeriHub's says under `perihub`: how PeriHub knows the file is its own.
const MARKER: &str = "PeriHub game lighting";
const FOLDERS: [&str; 2] = ["SteelSeries", "SteelSeries Engine 3"];
/// A discovery file is a few dozen bytes: a bigger one is not read.
const MAX_FILE: u64 = 4096;

/// What PeriHub's file says.
pub fn core_props_text(port: u16) -> String {
    let text = json!({
        "address": format!("127.0.0.1:{port}"),
        "perihub": format!("{MARKER}: written by PeriHub so that games that speak GameSense find it. Safe to delete."),
    });
    format!("{}\n", serde_json::to_string_pretty(&text).unwrap_or_default())
}

/// A file, as far as PeriHub can tell.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Found {
    Missing,
    /// PeriHub's own, naming this port.
    Ours(Option<u16>),
    /// Anything else: not touched.
    Foreign,
}

fn inspect(file: &Path) -> Found {
    match fs::symlink_metadata(file) {
        Ok(meta) if meta.is_file() && meta.len() <= MAX_FILE => {
            let Ok(text) = fs::read_to_string(file) else { return Found::Foreign };
            let Ok(json) = serde_json::from_str::<Value>(&text) else { return Found::Foreign };
            if !json["perihub"].as_str().is_some_and(|m| m.starts_with(MARKER)) {
                return Found::Foreign;
            }
            let port = json["address"].as_str().and_then(|a| a.rsplit(':').next()).and_then(|p| p.parse().ok());
            Found::Ours(port)
        }
        Err(e) if e.kind() == ErrorKind::NotFound => Found::Missing,
        _ => Found::Foreign,
    }
}

/// A place where a game may look for the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub file: PathBuf,
}

fn target_under(program_data: &Path) -> Target {
    Target { file: FOLDERS.iter().fold(program_data.to_path_buf(), |p, f| p.join(f)).join(FILE_NAME) }
}

/// The place on Windows: the ProgramData folder.
fn windows_targets() -> Vec<Target> {
    let data = std::env::var_os("ProgramData").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"));
    vec![target_under(&data)]
}

/// The Proton prefixes of the Steam libraries that exist: `steamapps/compatdata/<app id>/pfx` with a `drive_c`.
fn proton_targets(libraries: &[PathBuf]) -> Vec<Target> {
    let mut targets = Vec::new();
    for library in libraries {
        let Ok(entries) = fs::read_dir(library.join("steamapps").join("compatdata")) else { continue };
        let mut prefixes: Vec<PathBuf> =
            entries.flatten().map(|e| e.path().join("pfx")).filter(|pfx| pfx.join("drive_c").is_dir()).collect();
        prefixes.sort();
        targets.extend(prefixes.into_iter().map(|pfx| target_under(&pfx.join("drive_c").join("ProgramData"))));
    }
    targets
}

/// Where to put the file on this computer. Heroic, Lutris and Bottles prefixes are not looked for.
pub fn targets() -> Vec<Target> {
    if cfg!(windows) { windows_targets() } else { proton_targets(&crate::games::steam_libraries()) }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FileState {
    /// PeriHub's file is there and names PeriHub's address.
    Written,
    Removed,
    /// Another file or folder is there (GG's, for one): left alone.
    Foreign,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FileReport {
    pub path: String,
    pub state: FileState,
    pub error: Option<String>,
}

/// What was done, for the page: each place with what came of it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Report {
    pub files: Vec<FileReport>,
}

fn report(file: &Path, state: FileState, error: Option<String>) -> FileReport {
    FileReport { path: file.display().to_string(), state, error }
}

/// The folder SteelSeries Engine would have: PeriHub's file must be the only thing in it.
fn engine_folder_is_others(file: &Path) -> bool {
    let Some(folder) = file.parent() else { return false };
    fs::read_dir(folder).is_ok_and(|entries| entries.flatten().any(|e| e.file_name() != FILE_NAME))
}

/// Whether this folder holds nothing but PeriHub's file: it is not a GG that was installed.
pub fn only_ours(folder: &Path) -> bool {
    let Ok(entries) = fs::read_dir(folder) else { return false };
    let names: Vec<_> = entries.flatten().map(|e| e.file_name()).collect();
    names.len() == 1 && names[0] == FILE_NAME && inspect(&folder.join(FILE_NAME)) != Found::Foreign
}

fn write_new(file: &Path, text: &str) -> Result<()> {
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
    }
    let mut out = fs::OpenOptions::new().write(true).create_new(true).open(file)?;
    out.write_all(text.as_bytes())?;
    Ok(())
}

fn put(target: &Target, port: u16) -> FileReport {
    let file = &target.file;
    let text = core_props_text(port);
    let result = match inspect(file) {
        Found::Foreign => return report(file, FileState::Foreign, None),
        Found::Ours(Some(found)) if found == port => return report(file, FileState::Written, None),
        // PeriHub's own, with another port: made again.
        Found::Ours(_) => fs::remove_file(file).map_err(Into::into).and_then(|()| write_new(file, &text)),
        Found::Missing => {
            if engine_folder_is_others(file) {
                // A folder with other things in it is an Engine's (or a user's): not for PeriHub to add to.
                return report(file, FileState::Foreign, None);
            }
            write_new(file, &text)
        }
    };
    match result {
        Ok(()) => report(file, FileState::Written, None),
        Err(e) => report(file, FileState::Failed, Some(e.to_string())),
    }
}

fn take(target: &Target) -> Option<FileReport> {
    let file = &target.file;
    if !matches!(inspect(file), Found::Ours(_)) {
        return None;
    }
    if let Err(e) = fs::remove_file(file) {
        return Some(report(file, FileState::Failed, Some(e.to_string())));
    }
    // The folders PeriHub made go with the file, when nothing else is in them.
    let mut folder = file.parent();
    for _ in 0..FOLDERS.len() {
        let Some(dir) = folder else { break };
        if fs::remove_dir(dir).is_err() {
            break;
        }
        folder = dir.parent();
    }
    Some(report(file, FileState::Removed, None))
}

/// Puts PeriHub's file in each place for `port`, or (`None`) removes PeriHub's file from each place. A file that is
/// not PeriHub's is never touched.
fn sync_in(targets: &[Target], port: Option<u16>) -> Report {
    let files = match port {
        Some(port) => targets.iter().map(|t| put(t, port)).collect(),
        None => targets.iter().filter_map(take).collect(),
    };
    Report { files }
}

/// [`sync_in`] for the places of this computer.
pub fn sync(port: Option<u16>) -> Report {
    sync_in(&targets(), port)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("perihub-disc-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn the_file_names_the_address_and_carries_the_marker() {
        let text = core_props_text(38247);
        let json: Value = serde_json::from_str(&text).unwrap();
        // The key games read, as the SteelSeries documentation describes it.
        assert_eq!(json["address"], "127.0.0.1:38247");
        assert!(json["perihub"].as_str().unwrap().starts_with(MARKER));
    }

    #[test]
    fn it_writes_in_the_documented_place_and_removes_only_its_own_file_and_folders() {
        let data = temp("write");
        let target = target_under(&data);
        assert!(target.file.ends_with("SteelSeries/SteelSeries Engine 3/coreProps.json"));
        let on = sync_in(std::slice::from_ref(&target), Some(1234));
        assert_eq!(on.files[0].state, FileState::Written);
        assert_eq!(inspect(&target.file), Found::Ours(Some(1234)));
        // The same port again changes nothing; another port is written over PeriHub's own file.
        assert_eq!(sync_in(std::slice::from_ref(&target), Some(1234)).files[0].state, FileState::Written);
        sync_in(std::slice::from_ref(&target), Some(5678));
        assert_eq!(inspect(&target.file), Found::Ours(Some(5678)));
        assert!(only_ours(target.file.parent().unwrap()));
        let off = sync_in(std::slice::from_ref(&target), None);
        assert_eq!(off.files[0].state, FileState::Removed);
        assert!(!target.file.exists());
        assert!(!data.join("SteelSeries").exists(), "the folders PeriHub made go with the file");
        // Nothing left to remove: nothing reported.
        assert!(sync_in(std::slice::from_ref(&target), None).files.is_empty());
        fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn a_file_that_is_not_perihubs_is_never_touched() {
        let data = temp("foreign");
        let target = target_under(&data);
        fs::create_dir_all(target.file.parent().unwrap()).unwrap();
        // What Engine writes: an address and other things, no marker.
        let engines = r#"{"address": "127.0.0.1:51248", "encrypted_address": "127.0.0.1:51249"}"#;
        fs::write(&target.file, engines).unwrap();
        assert_eq!(sync_in(std::slice::from_ref(&target), Some(1234)).files[0].state, FileState::Foreign);
        assert!(sync_in(std::slice::from_ref(&target), None).files.is_empty());
        assert_eq!(fs::read_to_string(&target.file).unwrap(), engines);
        // Text that is not JSON, or JSON that is not an object, is not PeriHub's either.
        for other in ["not json", "[1, 2]", "{\"perihub\": 3}", ""] {
            fs::write(&target.file, other).unwrap();
            assert_eq!(inspect(&target.file), Found::Foreign, "{other}");
        }
        assert!(!only_ours(target.file.parent().unwrap()));
        fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn a_folder_with_other_files_in_it_is_an_engines_and_gets_nothing() {
        let data = temp("engine");
        let target = target_under(&data);
        let folder = target.file.parent().unwrap().to_path_buf();
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("db.sqlite"), "x").unwrap();
        assert_eq!(sync_in(std::slice::from_ref(&target), Some(1234)).files[0].state, FileState::Foreign);
        assert!(!target.file.exists());
        fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn an_engine_that_replaced_the_file_keeps_it_when_perihub_lets_go() {
        let data = temp("replaced");
        let target = target_under(&data);
        sync_in(std::slice::from_ref(&target), Some(1234));
        // GG starts and writes its own file over it.
        fs::write(&target.file, r#"{"address": "127.0.0.1:51248"}"#).unwrap();
        assert!(sync_in(std::slice::from_ref(&target), None).files.is_empty());
        assert!(fs::read_to_string(&target.file).unwrap().contains("51248"));
        fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn proton_prefixes_are_found_in_each_steam_library() {
        let lib = temp("proton");
        for app in ["730", "570"] {
            fs::create_dir_all(lib.join("steamapps/compatdata").join(app).join("pfx/drive_c")).unwrap();
        }
        // A prefix that never ran a game has no drive_c; a library without compatdata gives nothing.
        fs::create_dir_all(lib.join("steamapps/compatdata/999/pfx")).unwrap();
        let other = temp("proton-empty");
        let targets = proton_targets(&[lib.clone(), other.clone()]);
        assert_eq!(targets.len(), 2);
        assert!(
            targets[0].file.ends_with("570/pfx/drive_c/ProgramData/SteelSeries/SteelSeries Engine 3/coreProps.json")
        );
        let on = sync_in(&targets, Some(38247));
        assert!(on.files.iter().all(|f| f.state == FileState::Written));
        assert!(!lib.join("steamapps/compatdata/999/pfx/drive_c").exists());
        let off = sync_in(&targets, None);
        assert_eq!(off.files.len(), 2);
        assert!(lib.join("steamapps/compatdata/730/pfx/drive_c").is_dir());
        assert!(!lib.join("steamapps/compatdata/730/pfx/drive_c/ProgramData/SteelSeries").exists());
        fs::remove_dir_all(lib).unwrap();
        fs::remove_dir_all(other).unwrap();
    }

    #[test]
    fn a_symlink_is_not_followed_or_removed() {
        #[cfg(unix)]
        {
            let data = temp("link");
            let target = target_under(&data);
            fs::create_dir_all(target.file.parent().unwrap()).unwrap();
            let real = data.join("real.json");
            fs::write(&real, core_props_text(1)).unwrap();
            std::os::unix::fs::symlink(&real, &target.file).unwrap();
            assert_eq!(inspect(&target.file), Found::Foreign);
            assert_eq!(sync_in(std::slice::from_ref(&target), Some(2)).files[0].state, FileState::Foreign);
            assert!(sync_in(std::slice::from_ref(&target), None).files.is_empty());
            assert!(real.exists());
            fs::remove_dir_all(data).unwrap();
        }
    }
}
