//! Commands for the Game lighting page.

use perihub_core::config::GameLightingConfig;
use perihub_core::game_lighting::install::{self, CfgPlan};
use perihub_core::game_lighting::{Game, Status, allow, gamesense, gg_now, new_token};
use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::AppState;

type CmdResult<T> = Result<T, String>;

#[derive(Serialize)]
pub struct Info {
    config: GameLightingConfig,
    status: Status,
    plans: Vec<CfgPlan>,
}

async fn blocking<T: Send + 'static>(
    app: AppHandle,
    f: impl FnOnce(&AppState) -> CmdResult<T> + Send + 'static,
) -> CmdResult<T> {
    tauri::async_runtime::spawn_blocking(move || f(&app.state::<AppState>())).await.map_err(|e| e.to_string())?
}

fn info(state: &AppState, mut config: GameLightingConfig) -> Info {
    let plans = install::plans(config.port, &config.token);
    config.token.clear();
    Info { status: state.game_lighting.status(), config, plans }
}

#[tauri::command]
pub async fn game_lighting_get(app: AppHandle) -> CmdResult<Info> {
    blocking(app, |state| {
        let config = state.config.lock().unwrap().game_lighting.clone();
        Ok(info(state, config))
    })
    .await
}

#[tauri::command]
pub async fn game_lighting_status(app: AppHandle) -> CmdResult<Status> {
    blocking(app, |state| Ok(state.game_lighting.status())).await
}

#[tauri::command]
pub async fn game_lighting_set(app: AppHandle, config: GameLightingConfig) -> CmdResult<Info> {
    if config.port < 1024 {
        return Err("Choose a port between 1024 and 65535.".into());
    }
    if !config.gamesense.is_empty() && !gamesense::valid_id(&config.gamesense) {
        return Err("Use up to 64 uppercase letters, digits, hyphens or underscores for the GameSense ID.".into());
    }
    blocking(app, move |state| {
        let mut saved = state.config.lock().unwrap();
        // Games that speak GameSense are only let in while SteelSeries GG or Engine is neither installed nor running:
        // a game that finds PeriHub's address would not look for GG. Turning the switch off is always allowed, and a
        // switch that was already on stays on (it pauses by itself while GG is there).
        if config.gamesense_all && !saved.game_lighting.gamesense_all && !allow::gamesense_allowed(gg_now()) {
            return Err("SteelSeries GG or Engine is installed or running: close it, or uninstall it, before games that speak GameSense can talk to PeriHub.".into());
        }
        let mut next = saved.clone();
        let token = if config.enabled && saved.game_lighting.token.is_empty() {
            new_token().map_err(|e| e.to_string())?
        } else {
            saved.game_lighting.token.clone()
        };
        let wanted = GameLightingConfig { token, ..config };
        next.game_lighting = wanted.clone();
        next.save().map_err(|e| e.to_string())?;
        *saved = next;
        state.game_lighting.set_config(wanted.clone());
        drop(saved);
        Ok(info(state, wanted))
    })
    .await
}

#[tauri::command]
pub async fn game_lighting_install(app: AppHandle, game: Game, shown: String) -> CmdResult<Info> {
    blocking(app, move |state| {
        let saved = state.config.lock().unwrap();
        let config = saved.game_lighting.clone();
        if !config.enabled
            || config.token.is_empty()
            || !match game {
                Game::Cs2 => config.cs2,
                Game::Dota2 => config.dota2,
                Game::GameSense => false,
            }
        {
            return Err("Enable game lighting and select this game before installing its configuration.".into());
        }
        install::install(game, config.port, &config.token, &shown).map_err(|e| e.to_string())?;
        drop(saved);
        Ok(info(state, config))
    })
    .await
}

#[tauri::command]
pub async fn game_lighting_remove(app: AppHandle, game: Game, shown: String) -> CmdResult<Info> {
    blocking(app, move |state| {
        let saved = state.config.lock().unwrap();
        install::remove(game, &shown).map_err(|e| e.to_string())?;
        let config = saved.game_lighting.clone();
        drop(saved);
        Ok(info(state, config))
    })
    .await
}

#[tauri::command]
pub async fn game_lighting_preview(app: AppHandle) -> CmdResult<()> {
    blocking(app, |state| state.game_lighting.preview().map_err(|e| e.to_string())).await
}
