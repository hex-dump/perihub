//! Commands called by the interface. Device operations can take a few seconds,
//! so they run off the main thread to avoid freezing the window.

use perihub_core::apex::{KeyBinding, keys};
use perihub_core::color::Rgb;
use perihub_core::config::{AppProfiles, BackupEntry, KeyboardConfig, LightingPreset};
use perihub_core::corsair::device::CorsairInfo;
use perihub_core::effects::KeyboardLighting;
use perihub_core::focus::{self, FocusSupport};
use perihub_core::g300::{G300Info, G300Settings};
use perihub_core::hidpp::buttons::ButtonRule;
use perihub_core::hidpp::controls::{ControlChange, ControlsWanted};
use perihub_core::hidpp::gkeys::GKeySettings;
use perihub_core::hidpp::host::Look;
use perihub_core::hidpp::light_memory::LightMemory;
use perihub_core::hidpp::profile::{LedEffect, ProfileSettings};
use perihub_core::keyboard::{Keymap, KeymapRestore};
use perihub_core::logitech::{LightMemoryLive, LogitechLive};
use perihub_core::mouse::{MouseLive, MouseRestore, MouseState};
use perihub_core::peripheral::{BlindValue, PeripheralInfo, Settings};
use perihub_core::writes::WriteEntry;
use perihub_core::{DeviceStatus, Error};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::AppState;

type CmdResult<T> = Result<T, String>;

/// The links of the Support and Community entries in the bar, the GitHub Discussions feedback link, and the public pages the Game
/// lighting page points to (SteelSeries' support articles on quitting and uninstalling GG, and the GameSense SDK).
const SUPPORT_URLS: &[&str] = &[
    "https://buymeacoffee.com/hexdump1",
    "https://github.com/hex-dump/perihub",
    "https://github.com/hex-dump/perihub/discussions",
    "https://github.com/hex-dump/perihub/issues",
    "https://discord.gg/ZPCj57N6VP",
    "https://support.steelseries.com/hc/en-us/articles/42674673521037-Not-seeing-your-device-in-Engine",
    "https://support.steelseries.com/hc/en-us/articles/15253527314829-How-To-Fix-SteelSeries-GG-Not-Opening",
    "https://github.com/SteelSeries/gamesense-sdk/blob/master/doc/api/sending-game-events.md",
];

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> perihub_core::Result<T> + Send + 'static) -> CmdResult<T> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())?.map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_status(state: State<'_, AppState>) -> DeviceStatus {
    state.manager.status()
}

/// The connected devices PeriHub does not know, for a device request.
#[tauri::command]
pub fn devices_for_report(state: State<'_, AppState>) -> Vec<perihub_core::report_devices::ReportDevice> {
    state.manager.report_devices()
}

// ---- Keyboard ----

/// The layout the system types with, for the keys drawn on the keyboards' pages. Read as the user,
/// without opening any device.
#[tauri::command]
pub async fn kb_system_layout() -> CmdResult<Option<perihub_core::kblayout::SystemLayout>> {
    tauri::async_runtime::spawn_blocking(perihub_core::kblayout::system).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub fn kb_get_config(state: State<'_, AppState>) -> KeyboardConfig {
    state.config.lock().unwrap().keyboard.clone()
}

/// Saves the keyboard settings (also while it is unplugged: they are applied when it is connected).
pub(crate) fn update_keyboard_config(state: &AppState, change: impl FnOnce(&mut KeyboardConfig)) -> CmdResult<()> {
    let mut config = state.config.lock().unwrap();
    change(&mut config.keyboard);
    state.manager.set_keyboard_config(config.keyboard.clone());
    config.save().map_err(|e| e.to_string())
}

/// Every command that changes a device starts here: in read-only mode it is refused before
/// anything is saved or sent. The core refuses the writes too, under every command.
fn writes_allowed() -> CmdResult<()> {
    perihub_core::writes::refuse_if_read_only().map_err(|e| e.to_string())
}

fn ignore_disconnected(result: perihub_core::Result<()>) -> perihub_core::Result<()> {
    match result {
        Err(Error::NotConnected) => Ok(()),
        other => other,
    }
}

#[tauri::command]
pub async fn kb_set_lighting(state: State<'_, AppState>, lighting: KeyboardLighting) -> CmdResult<()> {
    writes_allowed()?;
    update_keyboard_config(&state, |c| c.lighting = lighting.clone())?;
    let manager = state.manager.clone();
    blocking(move || ignore_disconnected(manager.keyboard().and_then(|k| k.call(move |k| k.set_lighting(lighting)))))
        .await?;
    state.profiles.lighting_reset();
    Ok(())
}

#[tauri::command]
pub async fn kb_set_brightness(state: State<'_, AppState>, level: u8) -> CmdResult<()> {
    writes_allowed()?;
    update_keyboard_config(&state, |c| c.brightness = level)?;
    let manager = state.manager.clone();
    blocking(move || ignore_disconnected(manager.keyboard().and_then(|k| k.call(move |k| k.set_brightness(level)))))
        .await
}

/// Reads the brightness from the keyboard. If the user changed it with SteelSeries + F11/F12,
/// the saved value follows, so it is not undone when the keyboard is plugged in again.
#[tauri::command]
pub async fn kb_read_brightness(state: State<'_, AppState>) -> CmdResult<u8> {
    let manager = state.manager.clone();
    let level = blocking(move || manager.keyboard()?.call(|k| k.brightness())).await?;
    if state.config.lock().unwrap().keyboard.brightness != level {
        update_keyboard_config(&state, |c| c.brightness = level)?;
    }
    Ok(level)
}

#[tauri::command]
pub async fn kb_get_keymap(state: State<'_, AppState>) -> CmdResult<Keymap> {
    let manager = state.manager.clone();
    blocking(move || manager.keyboard()?.call(|k| k.keymap())).await
}

#[derive(Debug, Deserialize)]
pub struct KeyChange {
    layer: u8,
    source: u8,
    binding: KeyBinding,
}

#[tauri::command]
pub async fn kb_apply_keymap(state: State<'_, AppState>, changes: Vec<KeyChange>) -> CmdResult<Keymap> {
    writes_allowed()?;
    let changes: Vec<_> = changes.into_iter().map(|c| (c.layer, c.source, c.binding)).collect();
    let manager = state.manager.clone();
    let keymap = blocking(move || manager.keyboard()?.call(move |k| k.apply_keymap(&changes))).await;
    // A key may now start a software macro, or no longer.
    state.soft.watch_keyboard(state.manager.keyboard_triggers());
    keymap
}

#[tauri::command]
pub async fn kb_reset_keymap(state: State<'_, AppState>) -> CmdResult<Keymap> {
    writes_allowed()?;
    let manager = state.manager.clone();
    let keymap = blocking(move || manager.keyboard()?.call(|k| k.reset_keymap())).await;
    state.soft.watch_keyboard(state.manager.keyboard_triggers());
    keymap
}

#[tauri::command]
pub async fn kb_backups(state: State<'_, AppState>) -> CmdResult<Vec<BackupEntry>> {
    let manager = state.manager.clone();
    blocking(move || manager.keyboard()?.call(|k| Ok(k.backups()))).await
}

#[tauri::command]
pub async fn kb_restore_backup(state: State<'_, AppState>, id: String) -> CmdResult<KeymapRestore> {
    writes_allowed()?;
    let manager = state.manager.clone();
    let restored = blocking(move || manager.keyboard()?.call(move |k| k.restore_backup(&id))).await;
    state.soft.watch_keyboard(state.manager.keyboard_triggers());
    restored
}

#[derive(Serialize)]
pub struct KeyCatalog {
    targets: &'static [keys::KeyInfo],
    sources: Vec<u8>,
}

#[tauri::command]
pub fn kb_key_catalog() -> KeyCatalog {
    KeyCatalog { targets: keys::TARGET_KEYS, sources: (0..=255u8).filter(|&u| keys::is_remappable_source(u)).collect() }
}

#[tauri::command]
pub fn kb_get_presets(state: State<'_, AppState>) -> Vec<LightingPreset> {
    state.config.lock().unwrap().lighting_presets.clone()
}

/// Saves the presets and the rules, and passes them to the app profiles.
fn save_profiles(state: &AppState, change: impl FnOnce(&mut Vec<LightingPreset>, &mut AppProfiles)) -> CmdResult<()> {
    let mut config = state.config.lock().unwrap();
    let config = &mut *config;
    change(&mut config.lighting_presets, &mut config.app_profiles);
    config.save().map_err(|e| e.to_string())?;
    // Applying may talk to the devices: not on the thread that runs the window.
    let (engine, profiles, presets) =
        (state.profiles.clone(), config.app_profiles.clone(), config.lighting_presets.clone());
    std::thread::spawn(move || engine.set_profiles(profiles, presets));
    Ok(())
}

/// Saves a lighting under a name, replacing a preset with the same name.
#[tauri::command]
pub fn kb_save_preset(
    state: State<'_, AppState>,
    name: String,
    lighting: KeyboardLighting,
) -> CmdResult<Vec<LightingPreset>> {
    let name = name.trim().to_string();
    if name.is_empty() {
        return Err("the preset needs a name".into());
    }
    save_profiles(&state, |presets, _| match presets.iter_mut().find(|p| p.name == name) {
        Some(preset) => preset.lighting = lighting,
        None => presets.push(LightingPreset { name, lighting }),
    })?;
    Ok(kb_get_presets(state))
}

/// Deletes a preset; rules that used it keep the keyboard as it is.
#[tauri::command]
pub fn kb_delete_preset(state: State<'_, AppState>, name: String) -> CmdResult<Vec<LightingPreset>> {
    save_profiles(&state, |presets, profiles| {
        presets.retain(|p| p.name != name);
        for rule in profiles.rules.iter_mut().filter(|r| r.lighting.as_ref() == Some(&name)) {
            rule.lighting = None;
        }
    })?;
    Ok(kb_get_presets(state))
}

// ---- Mouse ----

#[tauri::command]
pub async fn mouse_get_state(state: State<'_, AppState>) -> CmdResult<MouseState> {
    let manager = state.manager.clone();
    blocking(move || manager.mouse()?.call(|m| m.state())).await
}

#[tauri::command]
pub async fn mouse_factory_settings(state: State<'_, AppState>, number: u8) -> CmdResult<ProfileSettings> {
    let manager = state.manager.clone();
    blocking(move || manager.mouse()?.call(move |m| m.factory_settings(number))).await
}

/// Active profile and DPI, read again while the mouse page is open: the mouse's buttons change them.
#[tauri::command]
pub async fn mouse_live(state: State<'_, AppState>) -> CmdResult<MouseLive> {
    let manager = state.manager.clone();
    blocking(move || manager.mouse()?.call(|m| m.live())).await
}

/// Live RGB colour of the logo LED on a wired G502 HERO, read-only.
#[tauri::command]
pub async fn mouse_live_logo_rgb(state: State<'_, AppState>) -> CmdResult<Option<Rgb>> {
    let manager = state.manager.clone();
    blocking(move || manager.mouse()?.call(|m| m.live_logo_rgb())).await
}

/// Battery and DPI of a device PeriHub knows by its features, in `slot` of the receiver `receiver_id`.
#[tauri::command]
pub async fn logitech_live(state: State<'_, AppState>, receiver_id: u16, slot: u8) -> CmdResult<LogitechLive> {
    let manager = state.manager.clone();
    blocking(move || manager.logitech(receiver_id, slot)?.call(|d| d.live())).await
}

/// Sets the DPI of a device PeriHub knows by its features (experimental), and keeps it to set it
/// again every time the device connects.
#[tauri::command]
pub async fn logitech_set_dpi(state: State<'_, AppState>, receiver_id: u16, slot: u8, dpi: u16) -> CmdResult<()> {
    writes_allowed()?;
    let manager = state.manager.clone();
    let key = blocking(move || manager.logitech(receiver_id, slot)?.call(move |d| d.set_dpi(dpi))).await?;
    save_logitech_dpi(&state, key, Some(dpi))
}

/// Puts the device's own default DPI back, and stops setting one.
#[tauri::command]
pub async fn logitech_reset_dpi(state: State<'_, AppState>, receiver_id: u16, slot: u8) -> CmdResult<()> {
    writes_allowed()?;
    let manager = state.manager.clone();
    let key = blocking(move || manager.logitech(receiver_id, slot)?.call(|d| d.reset_dpi())).await?;
    save_logitech_dpi(&state, key, None)
}

/// Changes one of the wheels or buttons of a device PeriHub knows by its features (experimental), and keeps
/// everything changed on it to set it again every time the device connects.
#[tauri::command]
pub async fn logitech_set_control(
    state: State<'_, AppState>,
    receiver_id: u16,
    slot: u8,
    change: ControlChange,
) -> CmdResult<()> {
    writes_allowed()?;
    let manager = state.manager.clone();
    let (key, wanted) =
        blocking(move || manager.logitech(receiver_id, slot)?.call(move |d| d.set_control(change))).await?;
    save_logitech_controls(&state, key, wanted)
}

/// Gives the buttons of a device PeriHub knows by its features the actions `rules` (experimental), replacing those it
/// had: PeriHub takes those buttons and does the actions while it runs, every time the device connects. An action
/// for a given app needs PeriHub to follow the app in focus, which starts here.
#[tauri::command]
pub async fn logitech_set_actions(
    app: AppHandle,
    state: State<'_, AppState>,
    receiver_id: u16,
    slot: u8,
    rules: Vec<ButtonRule>,
) -> CmdResult<()> {
    writes_allowed()?;
    if rules.iter().any(|r| r.app.is_some()) {
        crate::watch_focus(&app, &state.profiles);
    }
    let manager = state.manager.clone();
    let (key, wanted) =
        blocking(move || manager.logitech(receiver_id, slot)?.call(move |d| d.set_actions(rules))).await?;
    save_logitech_controls(&state, key, wanted)
}

/// Puts back what the wheels and buttons PeriHub changed were when the device connected, and stops setting
/// them.
#[tauri::command]
pub async fn logitech_reset_controls(state: State<'_, AppState>, receiver_id: u16, slot: u8) -> CmdResult<()> {
    writes_allowed()?;
    let manager = state.manager.clone();
    let (key, failed) = blocking(move || manager.logitech(receiver_id, slot)?.call(|d| d.reset_controls())).await?;
    if !failed.is_empty() {
        return Err(format!("could not put back: {}", failed.join("; ")));
    }
    save_logitech_controls(&state, key, ControlsWanted::default())
}

/// Takes the lights of a keyboard PeriHub knows by its features over (host mode, experimental) and
/// shows `look`, or shows it if PeriHub drives them already. The look and the wish are saved in the
/// settings: PeriHub takes the lights with it every time the keyboard connects, at every start too,
/// until the user gives them back.
#[tauri::command]
pub async fn logitech_drive_lights(
    app: AppHandle,
    state: State<'_, AppState>,
    receiver_id: u16,
    slot: u8,
    look: Look,
) -> CmdResult<()> {
    writes_allowed()?;
    let manager = state.manager.clone();
    let kept = look.clone();
    let key = blocking(move || manager.logitech(receiver_id, slot)?.call(move |d| d.drive_lights(look))).await?;
    state.manager.set_logitech_look(key.clone(), Some(kept.clone()));
    crate::window::refresh_menu(&app);
    let mut config = state.config.lock().unwrap();
    if !config.logitech_drive.contains(&key) {
        config.logitech_drive.push(key.clone());
    }
    config.logitech_looks.insert(key, kept);
    config.save().map_err(|e| e.to_string())
}

/// Gives the keyboard its own lights back, and stops taking them when it connects.
#[tauri::command]
pub async fn logitech_give_back_lights(
    app: AppHandle,
    state: State<'_, AppState>,
    receiver_id: u16,
    slot: u8,
) -> CmdResult<()> {
    let manager = state.manager.clone();
    let key = blocking(move || manager.logitech(receiver_id, slot)?.call(|d| d.give_back_lights())).await?;
    state.manager.set_logitech_look(key.clone(), None);
    crate::window::refresh_menu(&app);
    let mut config = state.config.lock().unwrap();
    config.logitech_drive.retain(|k| *k != key);
    config.save().map_err(|e| e.to_string())
}

/// Sets what the G keys, M keys and MR key of a keyboard PeriHub knows by its features run, and whether
/// PeriHub gets them (experimental). Saved in the settings: PeriHub gets them every time the keyboard
/// connects, at every start too, until the user turns it off. Turning them on is refused by the core in
/// read-only mode; turning them off only gives them back.
#[tauri::command]
pub async fn logitech_set_gkeys(
    state: State<'_, AppState>,
    receiver_id: u16,
    slot: u8,
    settings: GKeySettings,
) -> CmdResult<()> {
    let manager = state.manager.clone();
    let kept = settings.clone();
    let key = blocking(move || manager.logitech(receiver_id, slot)?.call(move |d| d.set_gkeys(settings))).await?;
    let mut config = state.config.lock().unwrap();
    config.logitech_gkeys.insert(key, kept);
    state.manager.set_logitech_gkeys(config.logitech_gkeys.clone());
    config.save().map_err(|e| e.to_string())
}

/// Sets the brightness of a keyboard's lights (experimental); the keyboard keeps it, as with its key.
#[tauri::command]
pub async fn logitech_set_brightness(
    state: State<'_, AppState>,
    receiver_id: u16,
    slot: u8,
    value: u16,
) -> CmdResult<()> {
    writes_allowed()?;
    let manager = state.manager.clone();
    blocking(move || manager.logitech(receiver_id, slot)?.call(move |d| d.set_brightness(value))).await
}

/// Saves a keyboard's startup and shutdown effects and light timers to its own memory (experimental). Read back,
/// and undone unless kept.
#[tauri::command]
pub async fn logitech_save_light_memory(
    state: State<'_, AppState>,
    receiver_id: u16,
    slot: u8,
    change: LightMemory,
) -> CmdResult<LightMemoryLive> {
    writes_allowed()?;
    let manager = state.manager.clone();
    blocking(move || manager.logitech(receiver_id, slot)?.call(move |d| d.save_light_memory(change))).await
}

/// The user keeps what a keyboard saved to its lighting memory: the core stops counting down to undo it. `false`: it was
/// undone already.
#[tauri::command]
pub async fn logitech_keep_light_memory(state: State<'_, AppState>, receiver_id: u16, slot: u8) -> CmdResult<bool> {
    let manager = state.manager.clone();
    blocking(move || manager.logitech(receiver_id, slot)?.call(|d| Ok(d.keep_light_memory()))).await
}

/// Puts back what a keyboard kept of its lighting before the saves that were not kept.
#[tauri::command]
pub async fn logitech_undo_light_memory(
    state: State<'_, AppState>,
    receiver_id: u16,
    slot: u8,
) -> CmdResult<LightMemoryLive> {
    writes_allowed()?;
    let manager = state.manager.clone();
    blocking(move || manager.logitech(receiver_id, slot)?.call(|d| d.undo_light_memory())).await
}

/// Turns a keyboard with a raw HID collection on or off as a VIA keyboard ("vvvv:pppp"). PeriHub
/// opens it, or closes it, at its next look at the devices.
#[tauri::command]
pub fn qmk_set_enabled(state: State<'_, AppState>, key: String, on: bool) -> CmdResult<()> {
    let mut config = state.config.lock().unwrap();
    config.qmk_keyboards.retain(|k| *k != key);
    if on {
        config.qmk_keyboards.push(key.clone());
    }
    state.manager.set_qmk_enabled(&key, on);
    config.save().map_err(|e| e.to_string())
}

// ---- LED maps (see `perihub_core::ledmap`): which key each LED of a keyboard's per-key lighting is under. They only
// name keys on the page, and are kept in PeriHub's settings; nothing is sent to a keyboard. ----

fn led_map_device(key: &str) -> CmdResult<()> {
    if perihub_core::ledmap::is_device_key(key) { Ok(()) } else { Err(format!("\"{key}\" is not a keyboard's USB id")) }
}

/// The LED maps to offer for a keyboard ("vvvv:pppp"), and the one used.
#[tauri::command]
pub fn led_maps(state: State<'_, AppState>, key: String) -> CmdResult<perihub_core::ledmap::Choices> {
    led_map_device(&key)?;
    let config = state.config.lock().unwrap();
    perihub_core::ledmap::choices(perihub_core::ledmap::EVISION, &key, &config)
        .ok_or_else(|| "no LED maps here".to_string())
}

/// A map in full, shipped or the user's own, to show it in the editor.
#[tauri::command]
pub fn led_map_get(state: State<'_, AppState>, id: String) -> CmdResult<perihub_core::ledmap::LedMap> {
    let config = state.config.lock().unwrap();
    perihub_core::ledmap::find(perihub_core::ledmap::EVISION, &id, &config)
        .map(|(map, _)| map)
        .ok_or_else(|| format!("there is no LED map \"{id}\""))
}

/// Picks the map a keyboard is named by, or none (the default). The page shows it at its next reading.
#[tauri::command]
pub fn led_map_select(state: State<'_, AppState>, key: String, id: Option<String>) -> CmdResult<()> {
    led_map_device(&key)?;
    let mut config = state.config.lock().unwrap();
    perihub_core::ledmap::choose(&mut config, perihub_core::ledmap::EVISION, &key, id.as_deref())?;
    config.save().map_err(|e| e.to_string())
}

/// Keeps a map of the user's own (checked first) and picks it for the keyboard. Returns it as kept: its id may be new.
#[tauri::command]
pub fn led_map_save(
    state: State<'_, AppState>,
    key: String,
    map: perihub_core::ledmap::LedMap,
) -> CmdResult<perihub_core::ledmap::LedMap> {
    led_map_device(&key)?;
    let mut config = state.config.lock().unwrap();
    let saved = perihub_core::ledmap::save_user(&mut config, map)?;
    perihub_core::ledmap::choose(&mut config, perihub_core::ledmap::EVISION, &key, Some(&saved.id))?;
    config.save().map_err(|e| e.to_string())?;
    Ok(saved)
}

/// Deletes a map of the user's own.
#[tauri::command]
pub fn led_map_delete(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    let mut config = state.config.lock().unwrap();
    perihub_core::ledmap::delete_user(&mut config, &id);
    config.save().map_err(|e| e.to_string())
}

/// Reads a map from text the user pasted, checked, without keeping it.
#[tauri::command]
pub fn led_map_parse(text: String) -> CmdResult<perihub_core::ledmap::LedMap> {
    perihub_core::ledmap::LedMap::parse(&text)
}

/// A map as the text to send in an issue, checked first.
#[tauri::command]
pub fn led_map_text(map: perihub_core::ledmap::LedMap) -> CmdResult<String> {
    map.validate()?;
    Ok(map.to_json())
}

fn save_logitech_controls(state: &AppState, key: String, wanted: ControlsWanted) -> CmdResult<()> {
    let mut config = state.config.lock().unwrap();
    if wanted.is_empty() {
        config.logitech_controls.remove(&key);
    } else {
        config.logitech_controls.insert(key.clone(), wanted.clone());
    }
    state.manager.set_logitech_controls(key, wanted);
    config.save().map_err(|e| e.to_string())
}

/// Saves what changed in the kept wheel and button settings as devices connected. On its own thread: the listener of
/// the device thread calls it, and a command may hold the settings while it waits for a device.
pub(crate) fn save_refreshed_controls(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        // Not there yet while PeriHub starts: called again once it is.
        let Some(state) = app.try_state::<AppState>() else { return };
        let mut config = state.config.lock().unwrap();
        let mut changed = false;
        for refreshed in state.manager.take_refreshed_controls() {
            changed |= refreshed.store(&mut config.logitech_controls);
        }
        if changed && let Err(error) = config.save() {
            log::warn!("saving the devices' own wheel and button settings: {error}");
        }
    });
}

pub(crate) fn save_logitech_dpi(state: &AppState, key: String, dpi: Option<u16>) -> CmdResult<()> {
    let mut config = state.config.lock().unwrap();
    match dpi {
        Some(dpi) => config.logitech_dpi.insert(key.clone(), dpi),
        None => config.logitech_dpi.remove(&key),
    };
    state.manager.set_logitech_dpi(key, dpi);
    config.save().map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn mouse_save_profile(
    state: State<'_, AppState>,
    number: u8,
    settings: ProfileSettings,
) -> CmdResult<MouseState> {
    writes_allowed()?;
    let manager = state.manager.clone();
    blocking(move || manager.mouse()?.call(move |m| m.save_profile(number, &settings))).await
}

#[tauri::command]
pub async fn mouse_restore_factory(state: State<'_, AppState>, number: u8) -> CmdResult<MouseState> {
    writes_allowed()?;
    let manager = state.manager.clone();
    blocking(move || manager.mouse()?.call(move |m| m.restore_factory_profile(number))).await
}

#[tauri::command]
pub async fn mouse_backups(state: State<'_, AppState>) -> CmdResult<Vec<BackupEntry>> {
    let manager = state.manager.clone();
    blocking(move || manager.mouse()?.call(|m| Ok(m.backups()))).await
}

#[tauri::command]
pub async fn mouse_restore_backup(state: State<'_, AppState>, id: String) -> CmdResult<MouseRestore> {
    writes_allowed()?;
    let manager = state.manager.clone();
    blocking(move || manager.mouse()?.call(move |m| m.restore_backup(&id))).await
}

#[tauri::command]
pub async fn mouse_set_profile_enabled(state: State<'_, AppState>, number: u8, enabled: bool) -> CmdResult<MouseState> {
    writes_allowed()?;
    let manager = state.manager.clone();
    blocking(move || manager.mouse()?.call(move |m| m.set_profile_enabled(number, enabled))).await
}

#[tauri::command]
pub async fn mouse_set_active_profile(state: State<'_, AppState>, number: u8) -> CmdResult<MouseState> {
    writes_allowed()?;
    let manager = state.manager.clone();
    blocking(move || {
        manager.mouse()?.call(move |m| {
            m.set_active_profile(number)?;
            m.state()
        })
    })
    .await
}

#[tauri::command]
pub async fn mouse_preview_dpi(state: State<'_, AppState>, dpi: u16) -> CmdResult<()> {
    writes_allowed()?;
    let manager = state.manager.clone();
    blocking(move || manager.mouse()?.call(move |m| m.preview_dpi(dpi))).await
}

#[tauri::command]
pub async fn mouse_preview_led(state: State<'_, AppState>, zone: u8, effect: LedEffect) -> CmdResult<()> {
    writes_allowed()?;
    let manager = state.manager.clone();
    blocking(move || manager.mouse()?.call(move |m| m.preview_led(zone, &effect))).await
}

/// "Turn off experimental lighting" in the tray menu: every Corsair device back to its own settings,
/// and every Logitech keyboard whose lights PeriHub drives back to its own lights, no longer taken
/// when it connects.
pub fn turn_off_experimental(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        app.state::<AppState>().manager.release_corsair();
        app.state::<AppState>().manager.release_peripherals();
        app.state::<AppState>().manager.release_logitech(true);
        {
            let state = app.state::<AppState>();
            let mut config = state.config.lock().unwrap();
            config.logitech_drive.clear();
            if let Err(e) = config.save() {
                log::warn!("saving the settings failed: {e}");
            }
        }
        crate::window::refresh_menu(&app);
        corsair_changed(&app);
    });
}

// ---- Logitech G300 ----

/// The G300's profiles, with the active profile and DPI level read again now.
#[tauri::command]
pub async fn g300_info(state: State<'_, AppState>) -> CmdResult<G300Info> {
    let manager = state.manager.clone();
    blocking(move || manager.g300()?.call(|g| g.info())).await
}

/// Saves a G300 profile. Undone unless kept.
#[tauri::command]
pub async fn g300_save(state: State<'_, AppState>, number: u8, settings: G300Settings) -> CmdResult<G300Info> {
    writes_allowed()?;
    let manager = state.manager.clone();
    blocking(move || manager.g300()?.call(move |g| g.save(number, &settings))).await
}

/// The user keeps a save to the G300: the core stops counting down to undo it. `false`: it was undone already.
#[tauri::command]
pub async fn g300_keep_changes(state: State<'_, AppState>) -> CmdResult<bool> {
    let manager = state.manager.clone();
    blocking(move || manager.g300()?.call(|g| Ok(g.keep_changes()))).await
}

/// Puts back the G300 profiles saved before the last save.
#[tauri::command]
pub async fn g300_undo_last_write(state: State<'_, AppState>) -> CmdResult<G300Info> {
    writes_allowed()?;
    let manager = state.manager.clone();
    blocking(move || manager.g300()?.call(|g| g.undo_last_write())).await
}

// ---- Mice and keyboards of other brands (experimental) ----

/// Keeps the status the interface shows in step with a device of another brand.
pub(crate) fn peripheral_changed(app: &AppHandle, info: &PeripheralInfo) {
    let manager = &app.state::<AppState>().manager;
    manager.peripheral_changed(info);
    // "Turn off experimental lighting" is in the tray menu while PeriHub holds the device.
    if info.takes_over {
        crate::window::refresh_menu(app);
    }
    let _ = app.emit("devices-changed", manager.status());
}

/// A device of another brand, read again now.
#[tauri::command]
pub async fn peripheral_info(app: AppHandle, key: String) -> CmdResult<PeripheralInfo> {
    let manager = app.state::<AppState>().manager.clone();
    let info = blocking(move || manager.peripheral(&key)?.call(|p| p.info())).await?;
    peripheral_changed(&app, &info);
    Ok(info)
}

/// Changes a device of another brand (experimental), and saves to its memory if `save`. Undone
/// unless kept.
#[tauri::command]
pub async fn peripheral_change(
    app: AppHandle,
    key: String,
    settings: Settings,
    save: bool,
    profile: Option<u8>,
) -> CmdResult<PeripheralInfo> {
    writes_allowed()?;
    let manager = app.state::<AppState>().manager.clone();
    let worker = manager.peripheral(&key).map_err(|e| e.to_string())?;
    let result = blocking(move || worker.call(move |p| p.change(&settings, save, profile))).await;
    // Also after an error: the change may have been undone, and what the device shows changed.
    let manager = app.state::<AppState>().manager.clone();
    if let Ok(info) = blocking(move || manager.peripheral(&key)?.call(|p| Ok(p.info.clone()))).await {
        peripheral_changed(&app, &info);
    }
    result
}

/// Sends one setting to a device of another brand that cannot report its settings (experimental).
/// Unless the device keeps the setting and PeriHub remembers it (the lighting effect of a Razer keyboard: see
/// [`peripheral_put_back_blind`]), nothing is saved to its memory, and nothing can be undone but by unplugging it.
#[tauri::command]
pub async fn peripheral_set_blind(
    app: AppHandle,
    key: String,
    id: String,
    value: BlindValue,
) -> CmdResult<PeripheralInfo> {
    writes_allowed()?;
    let manager = app.state::<AppState>().manager.clone();
    let result = blocking({
        let key = key.clone();
        move || manager.peripheral(&key)?.call(move |p| p.set_blind(&id, &value))
    })
    .await;
    refresh_after_send(&app, key).await;
    result
}

/// Sends a setting of a device of another brand that PeriHub remembers (the lighting effect of a Razer keyboard) again
/// as it was before the last change PeriHub made to it. Only what PeriHub itself sent can be put back.
#[tauri::command]
pub async fn peripheral_put_back_blind(app: AppHandle, key: String, id: String) -> CmdResult<PeripheralInfo> {
    writes_allowed()?;
    let manager = app.state::<AppState>().manager.clone();
    let result = blocking({
        let key = key.clone();
        move || manager.peripheral(&key)?.call(move |p| p.put_back_blind(&id))
    })
    .await;
    refresh_after_send(&app, key).await;
    result
}

/// Tells the interface what the device shows after a setting was sent to it, also when the device refused it: what it
/// answered is kept for the test report.
async fn refresh_after_send(app: &AppHandle, key: String) {
    let manager = app.state::<AppState>().manager.clone();
    if let Ok(info) = blocking(move || manager.peripheral(&key)?.call(|p| Ok(p.info.clone()))).await {
        peripheral_changed(app, &info);
    }
}

/// The user keeps a change to a device of another brand: the core stops counting down to undo it. `false`: it was undone
/// already.
#[tauri::command]
pub async fn peripheral_keep_changes(app: AppHandle, key: String) -> CmdResult<bool> {
    let manager = app.state::<AppState>().manager.clone();
    let (kept, info) =
        blocking(move || manager.peripheral(&key)?.call(|p| Ok((p.keep_changes(), p.info.clone())))).await?;
    peripheral_changed(&app, &info);
    Ok(kept)
}

/// Puts back the settings from before the last change to a device of another brand.
#[tauri::command]
pub async fn peripheral_undo(app: AppHandle, key: String) -> CmdResult<PeripheralInfo> {
    writes_allowed()?;
    let manager = app.state::<AppState>().manager.clone();
    let result = blocking({
        let key = key.clone();
        move || manager.peripheral(&key)?.call(|p| p.undo_last_change())
    })
    .await;
    refresh_after_send(&app, key).await;
    result
}

// ---- Corsair mice and keyboards (experimental) ----

/// Tells the interface and the tray menu that a Corsair device's lighting changed.
fn corsair_changed(app: &AppHandle) {
    crate::window::refresh_menu(app);
    let _ = app.emit("devices-changed", app.state::<AppState>().manager.status());
}

/// The programs running now that drive Corsair devices, such as "Corsair iCUE": the lighting is refused while one runs, so
/// the save test asks before it starts. Empty in a Flatpak, which cannot see them.
#[tauri::command]
pub async fn corsair_other_programs() -> CmdResult<Vec<&'static str>> {
    blocking(|| Ok(perihub_core::conflicts::corsair_programs_running())).await
}

#[tauri::command]
pub async fn corsair_set_lighting(app: AppHandle, product_id: u16, color: Rgb) -> CmdResult<CorsairInfo> {
    writes_allowed()?;
    let manager = app.state::<AppState>().manager.clone();
    let result = blocking({
        let manager = manager.clone();
        move || manager.corsair(product_id)?.call(move |m| m.set_lighting(color))
    })
    .await;
    // On error the device was given back: the status shows it either way.
    if let Ok(worker) = manager.corsair(product_id)
        && let Ok(info) = worker.call(|m| Ok(m.info()))
    {
        manager.corsair_changed(&info);
    }
    corsair_changed(&app);
    result
}

/// The user checked that the mouse still works: the core stops counting down to give it back. `false`: it was
/// given back already.
#[tauri::command]
pub async fn corsair_keep_lighting(app: AppHandle, product_id: u16) -> CmdResult<bool> {
    let manager = app.state::<AppState>().manager.clone();
    let kept = blocking(move || {
        let (kept, info) = manager.corsair(product_id)?.call(|m| Ok((m.keep_lighting(), m.info())))?;
        if !kept {
            manager.corsair_changed(&info);
        }
        Ok(kept)
    })
    .await?;
    // The device turned the lighting off by itself: the status still shows it on.
    if !kept {
        corsair_changed(&app);
    }
    Ok(kept)
}

#[tauri::command]
pub async fn corsair_lighting_off(app: AppHandle, product_id: u16) -> CmdResult<()> {
    writes_allowed()?;
    let manager = app.state::<AppState>().manager.clone();
    blocking(move || {
        let info = manager.corsair(product_id)?.call(|m| m.turn_off_lighting())?;
        manager.corsair_changed(&info);
        Ok(())
    })
    .await?;
    corsair_changed(&app);
    Ok(())
}

/// Sets the DPI of a Corsair Bragi mouse (experimental): backed up, read back, and undone unless kept.
#[tauri::command]
pub async fn corsair_set_dpi(app: AppHandle, product_id: u16, dpi: u16) -> CmdResult<CorsairInfo> {
    writes_allowed()?;
    let manager = app.state::<AppState>().manager.clone();
    let result = blocking(move || {
        let worker = manager.corsair(product_id)?;
        let res = worker.call(move |m| m.set_dpi(dpi));
        match &res {
            Ok(info) => manager.corsair_changed(info),
            Err(_) => {
                if let Ok(info) = worker.call(|m| Ok(m.info())) {
                    manager.corsair_changed(&info);
                }
            }
        }
        res
    })
    .await;
    corsair_changed(&app);
    result
}

/// Sets the USB-cable polling rate of a Corsair Bragi mouse (experimental): backed up, read back
/// (or confirmed after USB reconnect), and undone unless kept.
#[tauri::command]
pub async fn corsair_set_polling_rate(app: AppHandle, product_id: u16, hz: u16) -> CmdResult<CorsairInfo> {
    writes_allowed()?;
    let manager = app.state::<AppState>().manager.clone();
    let result = blocking(move || {
        let worker = manager.corsair(product_id)?;
        let res = worker.call(move |m| m.set_polling_rate(hz));
        match &res {
            Ok(info) => manager.corsair_changed(info),
            Err(_) => {
                if let Ok(info) = worker.call(|m| Ok(m.info())) {
                    manager.corsair_changed(&info);
                }
            }
        }
        res
    })
    .await;
    corsair_changed(&app);
    result
}

/// The user checked that the Corsair mouse still works after a DPI or polling rate change and keeps it.
/// `false`: PeriHub already started undoing it.
#[tauri::command]
pub async fn corsair_keep_settings(app: AppHandle, product_id: u16) -> CmdResult<bool> {
    let manager = app.state::<AppState>().manager.clone();
    let kept = blocking(move || {
        let (kept, info) = manager.corsair(product_id)?.call(|m| Ok((m.keep_settings(), m.info())))?;
        manager.corsair_changed(&info);
        Ok(kept)
    })
    .await?;
    corsair_changed(&app);
    Ok(kept)
}

/// Undoes the last unconfirmed experimental DPI or polling rate change on a Corsair Bragi mouse.
#[tauri::command]
pub async fn corsair_undo_settings(app: AppHandle, product_id: u16) -> CmdResult<CorsairInfo> {
    writes_allowed()?;
    let manager = app.state::<AppState>().manager.clone();
    let result = blocking(move || {
        let worker = manager.corsair(product_id)?;
        let res = worker.call(|m| m.undo_settings());
        match &res {
            Ok(info) => manager.corsair_changed(info),
            Err(_) => {
                if let Ok(info) = worker.call(|m| Ok(m.info())) {
                    manager.corsair_changed(&info);
                }
            }
        }
        res
    })
    .await;
    corsair_changed(&app);
    result
}

/// The user keeps an experimental save: the core stops counting down to undo it. `false`: it was undone already.
#[tauri::command]
pub async fn mouse_keep_changes(state: State<'_, AppState>) -> CmdResult<bool> {
    let manager = state.manager.clone();
    blocking(move || manager.mouse()?.call(|m| Ok(m.keep_changes()))).await
}

/// Puts back the mouse memory saved before the last write (the "Keep these changes?" countdown).
#[tauri::command]
pub async fn mouse_undo_last_write(state: State<'_, AppState>) -> CmdResult<MouseRestore> {
    writes_allowed()?;
    let manager = state.manager.clone();
    blocking(move || manager.mouse()?.call(|m| m.undo_last_write())).await
}

#[tauri::command]
pub async fn mouse_revert_preview(state: State<'_, AppState>) -> CmdResult<()> {
    writes_allowed()?;
    let manager = state.manager.clone();
    blocking(move || ignore_disconnected(manager.mouse().and_then(|m| m.call(|m| m.revert_preview())))).await
}

// ---- App profiles ----

#[derive(Serialize)]
pub struct ProfilesInfo {
    support: FocusSupport,
    focused: Option<String>,
    recent: Vec<String>,
    profiles: AppProfiles,
    presets: Vec<String>,
    /// When each rule last gave the mouse its profile, by its app in lowercase.
    activated: std::collections::HashMap<String, u64>,
    /// The apps with an icon the user chose, in lowercase.
    custom_icons: Vec<String>,
}

/// App profiles and the focused app. Opening the page starts following the focused app,
/// so it can be shown while setting up the rules.
/// Off the main thread: on KDE asking whether the focused app can be detected takes up to 5 seconds, and a command
/// that is not async would freeze the window and the tray meanwhile.
#[tauri::command]
pub async fn profiles_get(app: AppHandle) -> CmdResult<ProfilesInfo> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        crate::watch_focus(&app, &state.profiles);
        // Asked before the settings are locked, so that the other commands that need them do not wait for it.
        let support = focus::support();
        let config = state.config.lock().unwrap();
        for rule in &config.app_profiles.rules {
            if let Some(path) = &rule.path {
                perihub_core::app_icons::installed_at(&rule.app, std::path::Path::new(path));
            }
        }
        ProfilesInfo {
            support,
            focused: state.profiles.focused(),
            recent: state.profiles.recent_apps(),
            profiles: config.app_profiles.clone(),
            presets: config.lighting_presets.iter().map(|p| p.name.clone()).collect(),
            activated: state.profiles.activated(),
            custom_icons: perihub_core::custom_icons::apps(),
        }
    })
    .await
    .map_err(|e| e.to_string())
}

/// The games and programs installed on this computer and those in the folders the user chose, for suggesting rules
/// (see [`perihub_core::apps`]).
#[tauri::command]
pub async fn apps_installed(folders: Vec<String>) -> CmdResult<Vec<perihub_core::games::InstalledGame>> {
    blocking(move || Ok(perihub_core::apps::installed(&folders))).await
}

/// Asks for a folder to look for programs in, or returns nothing if the dialog was cancelled.
#[tauri::command]
pub async fn app_choose_folder(app: AppHandle) -> CmdResult<Option<String>> {
    use tauri_plugin_dialog::{DialogExt, FilePath};
    let picked = blocking(move || Ok(app.dialog().file().blocking_pick_folder())).await?;
    let folder = picked.map(FilePath::into_path).transpose().map_err(|e| e.to_string())?;
    Ok(folder.map(|f| f.to_string_lossy().into_owned()))
}

/// The folder of a program that is there.
#[cfg(any(windows, test))]
fn folder_of(program: &str) -> Option<std::path::PathBuf> {
    // Neither Explorer nor the file dialog takes the long form of a path.
    let program = std::path::Path::new(program.strip_prefix(r"\\?\").unwrap_or(program));
    if program.is_file() { program.parent().map(Into::into) } else { None }
}

/// Asks for a program's file, first in the folder of the program `beside`, and returns it as an installed app, or
/// nothing if the dialog was cancelled. The file is not opened, only its icon is read. Windows only: elsewhere an app is known by its window, not by its file.
#[cfg(windows)]
#[tauri::command]
pub async fn app_choose(
    app: AppHandle,
    beside: Option<String>,
) -> CmdResult<Option<perihub_core::games::InstalledGame>> {
    use tauri_plugin_dialog::{DialogExt, FilePath};
    let mut dialog = app.dialog().file().add_filter("*.exe", &["exe"]);
    if let Some(folder) = beside.as_deref().and_then(folder_of) {
        dialog = dialog.set_directory(folder);
    }
    let picked = blocking(move || Ok(dialog.blocking_pick_file())).await?;
    let Some(path) = picked.map(FilePath::into_path).transpose().map_err(|e| e.to_string())? else {
        return Ok(None);
    };
    let chosen = perihub_core::apps::chosen(&path.to_string_lossy());
    perihub_core::app_icons::installed_at(&chosen.app, &path);
    Ok(Some(chosen))
}

#[cfg(not(windows))]
#[tauri::command]
pub async fn app_choose() -> CmdResult<Option<perihub_core::games::InstalledGame>> {
    Ok(None)
}

/// What is known of programs seen in focus, by their file name; those never seen are left out.
#[tauri::command]
pub fn apps_seen(apps: Vec<String>) -> Vec<perihub_core::games::InstalledGame> {
    #[cfg(windows)]
    return apps
        .iter()
        .filter_map(|app| Some(perihub_core::apps::chosen(&perihub_core::app_icons::path_of(app)?.to_string_lossy())))
        .collect();
    #[cfg(not(windows))]
    {
        let _ = apps;
        Vec::new()
    }
}

/// The programs with a window open now, by their name. Windows only.
#[tauri::command]
pub async fn apps_open() -> CmdResult<Vec<perihub_core::games::InstalledGame>> {
    #[cfg(windows)]
    return blocking(|| Ok(focus::open_programs().iter().map(|p| perihub_core::apps::chosen(p)).collect())).await;
    #[cfg(not(windows))]
    Ok(Vec::new())
}

/// Gives an app the icon the user chose, a PNG in base64, or its own back with nothing. Only PeriHub shows it.
#[tauri::command]
pub async fn app_set_icon(app: String, picture: Option<String>) -> CmdResult<()> {
    blocking(move || perihub_core::custom_icons::set(&app, picture.as_deref())).await
}

/// The icons of these apps, for the rules of App profiles; an app without one is left out.
#[tauri::command]
pub async fn app_icons(apps: Vec<String>) -> CmdResult<std::collections::HashMap<String, String>> {
    blocking(move || Ok(perihub_core::app_icons::app_icons(&apps))).await
}

/// The one-time step that makes detecting the focused app possible (on GNOME: installing and
/// enabling PeriHub's Shell extension). Returns what to tell the user.
#[tauri::command]
pub async fn profiles_setup_focus(app: AppHandle) -> CmdResult<String> {
    let message = tauri::async_runtime::spawn_blocking(focus::setup).await.map_err(|e| e.to_string())??;
    if let Some(state) = app.try_state::<AppState>() {
        crate::watch_focus(&app, &state.profiles);
    }
    Ok(message)
}

#[tauri::command]
pub fn profiles_set(app: AppHandle, state: State<'_, AppState>, mut profiles: AppProfiles) -> CmdResult<()> {
    // Kept with the rule, so that it has its icon after a restart too.
    for rule in profiles.rules.iter_mut().filter(|r| r.path.is_none()) {
        rule.path = perihub_core::app_icons::path_of(&rule.app).map(|p| p.to_string_lossy().into_owned());
    }
    save_profiles(&state, |_, current| *current = profiles)?;
    crate::watch_focus(&app, &state.profiles);
    Ok(())
}

// ---- App ----

#[derive(Debug, Serialize, Deserialize)]
pub struct AppSettings {
    start_hidden: bool,
    autostart: bool,
    check_updates: bool,
    /// Notifications about the battery of wireless devices.
    #[serde(default)]
    battery: perihub_core::battery::BatteryAlerts,
    /// This build can update itself (Windows): read only.
    #[serde(default)]
    updates_supported: bool,
    /// The package manager that installed PeriHub and updates it, such as Scoop: read only.
    #[serde(default)]
    package_manager: Option<String>,
    /// How a Linux copy that cannot update itself was installed (deb, rpm, appimage, flatpak): it only
    /// gets a notice about new versions. Read only.
    #[serde(default)]
    update_notice: Option<crate::updates::PackageKind>,
    /// Folder of the log file: read only.
    #[serde(default)]
    log_dir: String,
    /// Folder of the settings and backups: read only.
    #[serde(default)]
    config_dir: String,
    /// Operating system and architecture, for test reports: read only.
    #[serde(default)]
    system: String,
    /// The branch and commit of a test build ("test/x@abc1234"), `None` in a release: read only.
    #[serde(default)]
    build: Option<String>,
    /// Why "close to tray" is unavailable (the desktop has no tray), `None` when it works: read only.
    #[serde(default)]
    no_tray_reason: Option<String>,
}

#[tauri::command]
pub fn app_get_settings(app: AppHandle, state: State<'_, AppState>) -> AppSettings {
    let config = state.config.lock().unwrap();
    AppSettings {
        start_hidden: config.start_hidden,
        autostart: crate::autostart::is_enabled(&app),
        check_updates: config.check_updates,
        battery: config.battery,
        updates_supported: crate::updates::supported(),
        package_manager: crate::updates::package_manager().map(String::from),
        update_notice: crate::updates::notice_kind(),
        log_dir: crate::store::shown_path(&crate::logfile::dir()).display().to_string(),
        config_dir: crate::store::shown_path(&perihub_core::config::config_dir()).display().to_string(),
        system: format!("{} {}", std::env::consts::OS, std::env::consts::ARCH),
        build: option_env!("PERIHUB_BUILD").map(String::from),
        no_tray_reason: crate::tray_support::unavailable_reason(),
    }
}

#[tauri::command]
pub fn app_set_settings(app: AppHandle, state: State<'_, AppState>, settings: AppSettings) -> CmdResult<AppSettings> {
    let autostart = crate::autostart::is_enabled(&app);
    apply_settings(
        &settings,
        autostart,
        |on| crate::autostart::set_enabled(&app, on),
        |start_hidden, check_updates, battery| {
            let mut config = state.config.lock().unwrap();
            config.start_hidden = start_hidden;
            config.check_updates = check_updates;
            config.battery = battery;
            config.save().map_err(|e| e.to_string())
        },
    )?;
    Ok(app_get_settings(app, state))
}

/// Autostart is asked of the system only when it changes, and a system that refuses it (a Flatpak on a desktop without
/// the Background portal) does not keep the other settings from being saved.
fn apply_settings(
    settings: &AppSettings,
    autostart: bool,
    set_autostart: impl FnOnce(bool) -> Result<(), String>,
    save: impl FnOnce(bool, bool, perihub_core::battery::BatteryAlerts) -> Result<(), String>,
) -> CmdResult<()> {
    let autostart = if settings.autostart == autostart { Ok(()) } else { set_autostart(settings.autostart) };
    let battery = perihub_core::battery::BatteryAlerts {
        low_percent: settings.battery.low_percent.clamp(1, 100),
        ..settings.battery
    };
    save(settings.start_hidden, settings.check_updates, battery)?;
    autostart.map_err(|e| format!("autostart: {e}"))
}

/// Why the settings file was not used at start-up, if it was not (see `AppConfig::load_checked`).
#[tauri::command]
pub fn app_config_problem(state: State<'_, AppState>) -> Option<String> {
    state.config_problem.clone()
}

#[tauri::command]
pub fn app_read_only() -> bool {
    perihub_core::writes::read_only()
}

/// Turns read-only mode on or off, from the settings or the tray, at once for every device, and
/// keeps it for the next start. Before it goes on, Corsair devices with experimental lighting are
/// given back to their own settings, and Logitech keyboards their own lights: afterwards nothing
/// could be sent to do it.
pub fn set_read_only(app: &AppHandle, on: bool) -> CmdResult<()> {
    let state = app.state::<AppState>();
    if on && !perihub_core::writes::read_only() {
        state.game_lighting.suspend(true);
        state.manager.release_corsair();
        state.manager.release_peripherals();
        state.manager.release_logitech_for_read_only();
    }
    perihub_core::writes::set_read_only(on);
    if !on {
        state.game_lighting.suspend(false);
        // A save test's old value it held back goes back now.
        app.state::<crate::save_test::SaveTests>().read_only_off();
        // And the rule of the app in focus, which was not applied while it was on.
        state.profiles.read_only_off();
    }
    let saved = {
        let mut config = state.config.lock().unwrap();
        config.read_only = on;
        config.save().map_err(|e| e.to_string())
    };
    crate::window::refresh_menu(app);
    let _ = app.emit("read-only-changed", on);
    let _ = app.emit("devices-changed", state.manager.status());
    saved
}

#[tauri::command]
pub async fn app_set_read_only(app: AppHandle, on: bool) -> CmdResult<bool> {
    let handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || set_read_only(&handle, on)).await.map_err(|e| e.to_string())??;
    Ok(perihub_core::writes::read_only())
}

/// The kinds of device PeriHub is used with. One turned off is closed at the next detection pass.
#[tauri::command]
pub fn app_set_uses(app: AppHandle, uses: perihub_core::config::DeviceUses) -> CmdResult<()> {
    let state = app.state::<AppState>();
    {
        let mut config = state.config.lock().unwrap();
        let before = std::mem::replace(&mut config.uses, uses);
        if let Err(e) = config.save() {
            config.uses = before;
            return Err(e.to_string());
        }
    }
    state.manager.set_uses(uses);
    let _ = app.emit("devices-changed", state.manager.status());
    Ok(())
}

/// The writes sent to the devices in this session, and those refused, oldest first.
#[tauri::command]
pub fn app_write_log() -> Vec<WriteEntry> {
    perihub_core::writes::entries()
}

#[tauri::command]
pub fn app_clear_write_log() {
    perihub_core::writes::clear();
}

/// Opens the folder of the log file in the file manager, to attach it to a bug report.
#[tauri::command]
pub fn app_open_log_folder() -> CmdResult<()> {
    // Explorer is outside the Microsoft Store package: it opens the folder where the files really are.
    let dir = crate::store::shown_path(&crate::logfile::dir());
    let program = if cfg!(windows) { "explorer" } else { "xdg-open" };
    std::process::Command::new(program)
        .arg(&dir)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("cannot open {}: {e}", dir.display()))
}

/// Opens one of the links of the Support and Community entries in the browser. Those exact addresses only.
#[tauri::command]
pub fn app_open_support_link(url: String) -> CmdResult<()> {
    if !SUPPORT_URLS.contains(&url.as_str()) {
        return Err("not a PeriHub support link".to_string());
    }
    perihub_core::softmacro::inject::open_target(&url).map_err(|e| e.to_string())
}

/// Opens the release notes of a version on GitHub, the link of the "What's new" dialog. A version number only.
#[tauri::command]
pub fn app_open_release_notes(version: String) -> CmdResult<()> {
    if version.is_empty() || !version.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return Err("not a version number".to_string());
    }
    perihub_core::softmacro::inject::open_target(&format!(
        "https://github.com/hex-dump/perihub/releases/tag/v{version}"
    ))
    .map_err(|e| e.to_string())
}

/// An error in the window's own code, into the log file: a page that stops changing leaves nothing
/// else behind to look at (issue #40). Cut short, on one line.
#[tauri::command]
pub fn app_log_interface_error(message: String) {
    let line: String = message.chars().take(2000).map(|c| if c.is_control() { ' ' } else { c }).collect();
    log::error!("interface: {line}");
}

#[tauri::command]
pub fn app_quit(app: AppHandle) {
    crate::window::quit(&app);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_are_saved_when_the_system_refuses_autostart() {
        let settings = |autostart: bool| -> AppSettings {
            serde_json::from_value(serde_json::json!({
                "start_hidden": true, "autostart": autostart, "check_updates": false
            }))
            .unwrap()
        };
        let refused = |_| Err("no Background portal".to_string());
        let mut saved = Vec::new();
        // Another setting changed: autostart is not touched.
        apply_settings(&settings(false), false, refused, |hidden, updates, _| {
            saved.push((hidden, updates));
            Ok(())
        })
        .unwrap();
        // Autostart changed too: the error is told and the rest is saved.
        let error = apply_settings(&settings(true), false, refused, |hidden, updates, _| {
            saved.push((hidden, updates));
            Ok(())
        })
        .unwrap_err();
        assert_eq!(error, "autostart: no Background portal");
        assert_eq!(saved, [(true, false), (true, false)]);

        let mut asked = None;
        let accepted = |on| {
            asked = Some(on);
            Ok(())
        };
        apply_settings(&settings(true), false, accepted, |_, _, _| Ok(())).unwrap();
        assert_eq!(asked, Some(true));
    }

    /// The commands that send changes to a device.
    const WRITES: &[&str] = &[
        "kb_set_lighting",
        "kb_set_brightness",
        "kb_apply_keymap",
        "kb_reset_keymap",
        "kb_restore_backup",
        "logitech_set_dpi",
        "logitech_reset_dpi",
        "logitech_set_control",
        "logitech_set_actions",
        "logitech_reset_controls",
        "logitech_drive_lights",
        "logitech_set_brightness",
        "logitech_save_light_memory",
        "logitech_undo_light_memory",
        "mouse_save_profile",
        "mouse_restore_factory",
        "mouse_restore_backup",
        "mouse_set_profile_enabled",
        "mouse_set_active_profile",
        "mouse_preview_dpi",
        "mouse_preview_led",
        "g300_save",
        "g300_undo_last_write",
        "peripheral_change",
        "peripheral_set_blind",
        "peripheral_put_back_blind",
        "peripheral_undo",
        "corsair_set_lighting",
        "corsair_lighting_off",
        "corsair_set_dpi",
        "corsair_set_polling_rate",
        "corsair_undo_settings",
        "mouse_undo_last_write",
        "mouse_revert_preview",
    ];
    /// The commands that only read the devices, or change PeriHub's own settings (an app profile
    /// does not apply in read-only mode, see `AppProfileEngine`).
    const OTHERS: &[&str] = &[
        "get_status",
        "app_log_interface_error",
        "devices_for_report",
        "kb_get_config",
        "kb_read_brightness",
        "kb_get_keymap",
        "kb_backups",
        "kb_key_catalog",
        "kb_get_presets",
        "kb_save_preset",
        "kb_delete_preset",
        "kb_system_layout",
        "mouse_get_state",
        "mouse_factory_settings",
        "mouse_live",
        "mouse_live_logo_rgb",
        "logitech_live",
        // Without host mode it only stops PeriHub taking the lights; giving them back is refused by
        // the core in read-only mode, and the app gives them back before read-only mode goes on.
        "logitech_give_back_lights",
        // Turning the G keys on is refused by the core in read-only mode; off only gives them back.
        "logitech_set_gkeys",
        // Only stops the countdown that would undo a save.
        "logitech_keep_light_memory",
        "qmk_set_enabled",
        // Only PeriHub's own settings: which key each LED of a keyboard is named after. Nothing is sent to a device.
        "led_maps",
        "led_map_get",
        "led_map_select",
        "led_map_save",
        "led_map_delete",
        "led_map_parse",
        "led_map_text",
        "mouse_backups",
        "g300_info",
        "g300_keep_changes",
        "peripheral_info",
        "peripheral_keep_changes",
        "corsair_keep_lighting",
        "corsair_keep_settings",
        "corsair_other_programs",
        "mouse_keep_changes",
        "profiles_get",
        "profiles_setup_focus",
        "profiles_set",
        "app_get_settings",
        "app_set_settings",
        "app_read_only",
        "app_config_problem",
        "app_set_read_only",
        "app_set_uses",
        "app_write_log",
        "app_clear_write_log",
        "app_open_log_folder",
        "app_open_support_link",
        "app_open_release_notes",
        "app_quit",
        "apps_installed",
        "app_choose",
        "app_choose_folder",
        "apps_open",
        "app_set_icon",
        "apps_seen",
        "app_icons",
    ];

    #[test]
    fn a_program_is_shown_in_its_folder_only_while_it_is_there() {
        let program = std::env::current_exe().unwrap();
        let plain = program.to_string_lossy().trim_start_matches(r"\\?\").to_string();
        let folder = std::path::Path::new(&plain).parent().map(Into::into);
        assert_eq!(folder_of(&plain), folder);
        assert_eq!(folder_of(&format!(r"\\?\{plain}")), folder);
        assert_eq!(folder_of(&format!("{plain}.gone")), None);
    }

    /// The commands of this file, with their bodies.
    fn commands() -> Vec<(String, String)> {
        // Windows checkouts may have CRLF line endings.
        let source = include_str!("commands.rs").replace("\r\n", "\n");
        let source = &source[..source.find(concat!("#[cfg(test)]\nmod ", "tests")).unwrap()];
        source
            .split(concat!("#[tauri", "::command]"))
            .skip(1)
            .map(|chunk| {
                let name = chunk[chunk.find("fn ").unwrap() + 3..].split('(').next().unwrap().to_string();
                (name, chunk[chunk.find('{').unwrap() + 1..].to_string())
            })
            .collect()
    }

    #[test]
    fn every_command_that_changes_a_device_is_refused_first_in_read_only_mode() {
        let commands = commands();
        assert!(commands.len() >= WRITES.len() + OTHERS.len());
        for (name, body) in &commands {
            if WRITES.contains(&name.as_str()) {
                assert!(
                    body.trim_start().starts_with("writes_allowed()?;"),
                    "{name} must start with writes_allowed()?"
                );
            } else {
                assert!(
                    OTHERS.contains(&name.as_str()),
                    "{name} is new: add it to WRITES (and start it with writes_allowed()?) if it changes a device, or to OTHERS"
                );
            }
        }
    }

    /// The rows of `KNOWN_ERRORS` in app/src/lib/api.ts: the words of each pattern, in lowercase, and the key it gives.
    /// The patterns are read as lists of words: one with anything else in it makes this reader say so.
    fn known_errors() -> Vec<(Vec<String>, String)> {
        let api = include_str!("../../src/lib/api.ts").replace("\r\n", "\n");
        let start =
            api.find("const KNOWN_ERRORS").expect("KNOWN_ERRORS is not in app/src/lib/api.ts: update this reader");
        let table = &api[start..];
        let table = &table[..table.find("\n];").expect("the end of KNOWN_ERRORS was not found: update this reader")];
        let rows: Vec<_> = table
            .lines()
            .filter_map(|line| {
                let (pattern, rest) = line.trim().strip_prefix("[/")?.split_once("/i, \"")?;
                let key = rest.split('"').next()?;
                assert!(
                    !pattern.contains(['\\', '[', ']', '(', ')', '{', '}', '^', '$', '.', '*', '+', '?']),
                    "{pattern}: this reader knows words and | only: update it"
                );
                Some((pattern.split('|').map(str::to_lowercase).collect(), key.to_string()))
            })
            .collect();
        assert!(rows.len() >= 8, "only {} rows of KNOWN_ERRORS were read: update this reader", rows.len());
        rows
    }

    /// The key api.ts gives an error text: PeriHub's own advice about the udev rule is shown as it is, then the first
    /// row whose words the text has. `None`: the text is shown as the backend said it.
    fn key_of(rows: &[(Vec<String>, String)], text: &str) -> Option<String> {
        let text = text.to_lowercase();
        if text.contains("udev rule") {
            return None;
        }
        rows.iter().find(|(words, _)| words.iter().any(|w| text.contains(w.as_str()))).map(|(_, key)| key.clone())
    }

    /// Each error of the core that the window has a message for reaches it, and the others are shown as they are.
    /// (The texts themselves are pinned in the core's tests/opus_regress_error_texts.rs.)
    #[test]
    fn the_errors_of_the_core_reach_the_message_of_the_interface_that_is_meant_for_them() {
        use perihub_core::error::HidppErrorCode;
        let rows = known_errors();
        let cases: Vec<(Error, Option<&str>)> = vec![
            (Error::ReadOnly, Some("shell.error.readOnly")),
            (Error::Unreachable, Some("shell.error.asleep")),
            (Error::Timeout, Some("shell.error.timeout")),
            (Error::NotConnected, Some("shell.error.notConnected")),
            (Error::OtherDevice, Some("shell.error.differentDevice")),
            (Error::Hidpp(HidppErrorCode(0x08)), Some("shell.error.busy")),
            // Shown as they are: nothing the window could say about them in a few words.
            (Error::InUse, None),
            (Error::Hidpp(HidppErrorCode(0x02)), None),
            (Error::Hidpp(HidppErrorCode(0x09)), None),
            (Error::FeatureMissing(0x8100), None),
            (Error::Protocol("a short answer".into()), None),
            (Error::Invalid("profile 7".into()), None),
        ];
        for (error, key) in cases {
            assert_eq!(key_of(&rows, &error.to_string()).as_deref(), key, "{error}");
        }
        // The command wraps nothing: what the window gets is the text of the error (see `blocking`).
        let _flag = read_only_flag();
        assert_eq!(writes_allowed(), Ok(()));
        assert_eq!(Error::ReadOnly.to_string(), "Read-only mode is on");
    }

    /// What the table of api.ts should do and does not today (see the report of the audit): a text goes to the
    /// message of whatever its words say, and some say another thing than what happened. Run with `--ignored`.
    #[test]
    fn the_texts_that_reach_a_message_that_says_another_thing() {
        let rows = known_errors();
        let advice_to_try_again = [
            "shell.error.timeout",
            "shell.error.busy",
            "shell.error.busyOther",
            "shell.error.asleep",
            "shell.error.notConnected",
        ];
        // A file of PeriHub's own (settings, backups) that cannot be written is no device that PeriHub may not open.
        let file = "file error: Permission denied (os error 13)";
        assert_ne!(key_of(&rows, file).as_deref(), Some("shell.error.permission"), "{file}");
        // A save whose undo failed too: "try again" is the one thing that must not be said.
        for undo_failed in [
            "unexpected response from the device: the device did not respond in time. Putting the backup back failed too (the device did not respond in time): try Backups…, or Logitech G HUB.",
            "unexpected response from the device: HID error: hidapi error: Device or resource busy. Putting the backup back failed too (device not connected): try Backups…, or Logitech G HUB.",
        ] {
            let key = key_of(&rows, undo_failed);
            assert!(key.as_deref().is_none_or(|k| !advice_to_try_again.contains(&k)), "{undo_failed}: {key:?}");
        }
        // A request that may still finish on the device, or an earlier one that is still running: not "try again".
        for in_doubt in [
            "the device did not respond in time, and the request may still finish on it: the save",
            "the device is still finishing an earlier request that did not respond in time: the save",
        ] {
            let key = key_of(&rows, in_doubt);
            assert!(key.as_deref().is_none_or(|k| !advice_to_try_again.contains(&k)), "{in_doubt}: {key:?}");
        }
    }

    /// Read-only mode is one flag for the whole process and the tests run side by side: whoever reads or sets it holds this.
    fn read_only_flag() -> std::sync::MutexGuard<'static, ()> {
        static FLAG: std::sync::Mutex<()> = std::sync::Mutex::new(());
        FLAG.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    #[test]
    fn writes_are_refused_with_a_clear_message_in_read_only_mode() {
        let _flag = read_only_flag();
        perihub_core::writes::set_read_only(true);
        assert_eq!(writes_allowed(), Err("Read-only mode is on".to_string()));
        perihub_core::writes::set_read_only(false);
        assert_eq!(writes_allowed(), Ok(()));
    }
}
