//! Puts the cfg file that makes a game send its state to PeriHub into the game's folder.
//!
//! Counter-Strike 2 reads `gamestate_integration_*.cfg` files from its `cfg` folder, Dota 2 from
//! `cfg/gamestate_integration`. PeriHub finds the game through the Steam library folders, shows the path, and writes the
//! file only when the user says so. It only ever writes or removes the one file named below, and only if that
//! file is PeriHub's own (it starts with [`MARKER`]).

use std::fs;
use std::io::{ErrorKind, Write};
use std::path::PathBuf;

use serde::Serialize;

use super::state::Game;
use crate::error::{Error, Result};

pub const FILE_NAME: &str = "gamestate_integration_perihub.cfg";
/// The first thing in a cfg file of PeriHub's.
const MARKER: &str = "\"PeriHub game lighting\"";

/// What the cfg file of a game says.
pub fn cfg_text(game: Game, port: u16, token: &str) -> String {
    let data: &[&str] = match game {
        Game::Cs2 => &["provider", "map", "round", "player_id", "player_state", "player_weapons", "phase_countdowns"],
        Game::Dota2 => &["provider", "map", "player", "hero", "abilities"],
        Game::GameSense => return String::new(),
    };
    let mut text = format!(
        "{MARKER}\n{{\n\t\"uri\" \"http://127.0.0.1:{port}\"\n\t\"timeout\" \"5.0\"\n\t\"buffer\" \"0.1\"\n\t\"throttle\" \"0.1\"\n\t\"heartbeat\" \"10.0\"\n\t\"auth\"\n\t{{\n\t\t\"token\" \"{token}\"\n\t}}\n\t\"data\"\n\t{{\n"
    );
    for key in data {
        text.push_str(&format!("\t\t\"{key}\" \"1\"\n"));
    }
    text.push_str("\t}\n}\n");
    text
}

/// The game's folder for these files, if the game is installed in one of the libraries.
fn folder_in(libraries: &[PathBuf], game: Game) -> Option<PathBuf> {
    libraries.iter().find_map(|library| {
        let common = library.join("steamapps").join("common");
        match game {
            Game::Cs2 => Some(common.join("Counter-Strike Global Offensive/game/csgo/cfg")).filter(|p| p.is_dir()),
            Game::Dota2 => Some(common.join("dota 2 beta/game/dota/cfg"))
                .filter(|p| p.is_dir())
                .map(|p| p.join("gamestate_integration")),
            Game::GameSense => None,
        }
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CfgState {
    Missing,
    Current,
    Outdated,
    Foreign,
}

/// What PeriHub found for a GSI game, for the interface.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CfgPlan {
    pub game: Game,
    pub file: Option<String>,
    pub state: CfgState,
    /// Available for manual installation once the feature has generated a token.
    pub text: Option<String>,
}

fn file_state(file: &std::path::Path, text: Option<&str>) -> CfgState {
    match fs::symlink_metadata(file) {
        Ok(meta) if meta.is_file() && meta.len() <= 16 * 1024 => match fs::read_to_string(file) {
            Ok(found) if found.lines().next() == Some(MARKER) => {
                if Some(found.as_str()) == text {
                    CfgState::Current
                } else {
                    CfgState::Outdated
                }
            }
            _ => CfgState::Foreign,
        },
        Err(e) if e.kind() == ErrorKind::NotFound => CfgState::Missing,
        _ => CfgState::Foreign,
    }
}

fn plan_in(libraries: &[PathBuf], game: Game, port: u16, token: &str) -> CfgPlan {
    let text = (!token.is_empty()).then(|| cfg_text(game, port, token));
    let file = folder_in(libraries, game).map(|f| f.join(FILE_NAME));
    let state = file.as_ref().map_or(CfgState::Missing, |file| file_state(file, text.as_deref()));
    CfgPlan { game, file: file.map(|f| f.display().to_string()), state, text }
}

pub fn plans(port: u16, token: &str) -> Vec<CfgPlan> {
    let libraries = crate::games::steam_libraries();
    Game::ALL.into_iter().map(|game| plan_in(&libraries, game, port, token)).collect()
}

fn confirmed_path(libraries: &[PathBuf], game: Game, shown: &str) -> Result<PathBuf> {
    let file = folder_in(libraries, game)
        .ok_or_else(|| Error::Invalid(format!("{} was not found in your Steam libraries", game.name())))?
        .join(FILE_NAME);
    if file.to_str() != Some(shown) {
        return Err(Error::Invalid("the folder changed since it was shown: look at it again".into()));
    }
    Ok(file)
}

fn install_in(libraries: &[PathBuf], game: Game, port: u16, token: &str, shown: &str) -> Result<PathBuf> {
    let file = confirmed_path(libraries, game, shown)?;
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
    }
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let mut cfg = options.open(&file)?;
    cfg.write_all(cfg_text(game, port, token).as_bytes())?;
    Ok(file)
}

/// Creates PeriHub's cfg file at the agreed path. Existing paths are left untouched.
pub fn install(game: Game, port: u16, token: &str, shown: &str) -> Result<PathBuf> {
    install_in(&crate::games::steam_libraries(), game, port, token, shown)
}

fn remove_in(libraries: &[PathBuf], game: Game, shown: &str) -> Result<bool> {
    let file = confirmed_path(libraries, game, shown)?;
    match file_state(&file, None) {
        CfgState::Outdated => {
            fs::remove_file(&file)?;
            Ok(true)
        }
        CfgState::Missing => Ok(false),
        _ => Err(Error::Invalid(format!("{} is not PeriHub's: it was left alone", file.display()))),
    }
}

/// Removes only an owned configuration at the agreed path.
pub fn remove(game: Game, shown: &str) -> Result<bool> {
    remove_in(&crate::games::steam_libraries(), game, shown)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn library(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("perihub-gl-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("steamapps/common/Counter-Strike Global Offensive/game/csgo/cfg")).unwrap();
        fs::create_dir_all(dir.join("steamapps/common/dota 2 beta/game/dota/cfg")).unwrap();
        dir
    }

    #[test]
    fn the_cfg_names_the_listener_and_the_secret() {
        let text = cfg_text(Game::Cs2, 38247, "abc");
        assert!(text.starts_with(MARKER));
        assert!(text.contains("\"uri\" \"http://127.0.0.1:38247\""));
        assert!(text.contains("\"token\" \"abc\""));
        assert!(text.contains("\"player_state\" \"1\""));
        // The sections the events read: the weapon in hand, and the hero's abilities.
        assert!(text.contains("\"player_weapons\" \"1\""));
        let dota = cfg_text(Game::Dota2, 1, "t");
        assert!(dota.contains("\"hero\" \"1\""));
        assert!(dota.contains("\"abilities\" \"1\""));
        assert!(dota.contains("\"map\" \"1\""));
    }

    #[test]
    fn it_installs_after_being_shown_the_path_and_removes_only_its_own_file() {
        let lib = library("install");
        let libs = vec![lib.clone()];
        let plan = plan_in(&libs, Game::Cs2, 1234, "tok");
        let shown = plan.file.clone().unwrap();
        assert!(Path::new(&shown).ends_with("game/csgo/cfg/gamestate_integration_perihub.cfg"));
        assert_eq!(plan.state, CfgState::Missing);
        // A different path than the one shown is refused.
        assert!(install_in(&libs, Game::Cs2, 1234, "tok", "/elsewhere/x.cfg").is_err());
        install_in(&libs, Game::Cs2, 1234, "tok", &shown).unwrap();
        assert_eq!(plan_in(&libs, Game::Cs2, 1234, "tok").state, CfgState::Current);
        // A new secret makes the file out of date.
        assert_eq!(plan_in(&libs, Game::Cs2, 1234, "new").state, CfgState::Outdated);
        assert!(install_in(&libs, Game::Cs2, 1234, "new", &shown).is_err());
        assert!(remove_in(&libs, Game::Cs2, &shown).unwrap());
        install_in(&libs, Game::Cs2, 1234, "new", &shown).unwrap();
        assert!(remove_in(&libs, Game::Cs2, &shown).unwrap());
        assert!(!remove_in(&libs, Game::Cs2, &shown).unwrap());
        fs::remove_dir_all(lib).unwrap();
    }

    #[test]
    fn a_file_that_is_not_perihubs_is_never_touched() {
        let lib = library("foreign");
        let libs = vec![lib.clone()];
        let file = lib.join("steamapps/common/Counter-Strike Global Offensive/game/csgo/cfg").join(FILE_NAME);
        fs::write(&file, "something else").unwrap();
        let shown = file.display().to_string();
        assert!(install_in(&libs, Game::Cs2, 1, "t", &shown).is_err());
        assert!(remove_in(&libs, Game::Cs2, &shown).is_err());
        assert_eq!(fs::read_to_string(&file).unwrap(), "something else");
        fs::remove_dir_all(lib).unwrap();
    }

    #[test]
    fn dota_gets_its_own_folder_and_a_missing_game_is_not_found() {
        let lib = library("dota");
        let libs = vec![lib.clone()];
        let plan = plan_in(&libs, Game::Dota2, 1, "t");
        let shown = plan.file.clone().unwrap();
        assert!(Path::new(&shown).ends_with("game/dota/cfg/gamestate_integration/gamestate_integration_perihub.cfg"));
        install_in(&libs, Game::Dota2, 1, "t", &shown).unwrap();
        assert!(Path::new(&shown).is_file());
        assert!(plan_in(&[], Game::Cs2, 1, "t").file.is_none());
        assert!(install_in(&[], Game::Cs2, 1, "t", "x").is_err());
        fs::remove_dir_all(lib).unwrap();
    }
}
