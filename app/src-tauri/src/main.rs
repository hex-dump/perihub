// No console window on Windows in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod autostart;
mod battery;
mod clipboard;
mod commands;
#[cfg(target_os = "linux")]
mod flatpak;
mod game_lighting;
mod github;
mod key_access;
mod led_map_files;
mod logfile;
mod macro_files;
mod qmk_access;
mod quick;
mod save_test;
mod soft_macros;
mod store;
#[cfg(target_os = "linux")]
mod system_theme;
mod test_builds;
mod tray_support;
mod tray_text;
mod unifying_access;
mod updates;
mod usb_record;
mod window;

use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use perihub_core::Manager;
use perihub_core::app_profiles::AppProfileEngine;
use perihub_core::config::{self, AppConfig, DeviceLock};
use perihub_core::game_lighting::{GameLighting, ManagerLights};
use perihub_core::softmacro::SoftMacroEngine;
use tauri::{AppHandle, Emitter, Manager as _, RunEvent, WindowEvent};

pub struct AppState {
    pub manager: Manager,
    pub config: Mutex<AppConfig>,
    /// Set when config.json could not be read: shown to the user (see `app_config_problem`).
    pub config_problem: Option<String>,
    pub profiles: Arc<AppProfileEngine>,
    pub soft: Arc<SoftMacroEngine>,
    pub game_lighting: Arc<GameLighting>,
    /// Keeps perihub-cli away from the devices while the app runs.
    _devices: Option<DeviceLock>,
}

/// Starts following the focused app; the interface gets an event at every change.
pub fn watch_focus(app: &AppHandle, profiles: &Arc<AppProfileEngine>) {
    let handle = app.clone();
    profiles.watch_focus(move |focused| {
        let _ = handle.emit("focus-changed", focused);
    });
}

/// Argument passed by autostart: start hidden in the system tray.
pub const HIDDEN_ARG: &str = "--hidden";
/// Argument the Windows installer passes when it starts PeriHub after an update (see updates.rs).
pub const AFTER_UPDATE_ARG: &str = "--after-update";

/// Whether PeriHub starts in the tray without its window. After an update the window comes back
/// even with "Always start hidden" on: the update was started from the window or the tray, and
/// a PeriHub that stayed hidden would look as if the update had not finished.
fn starts_hidden(args: &[String], start_hidden_setting: bool) -> bool {
    if args.iter().any(|a| a == AFTER_UPDATE_ARG) {
        return false;
    }
    start_hidden_setting || args.iter().any(|a| a == HIDDEN_ARG)
}

/// How long PeriHub waits at start for another process that uses the devices.
const LOCK_WAIT: Duration = Duration::from_secs(30);

/// Launching PeriHub again shows the window of the copy that runs.
fn single_instance() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    let builder = tauri_plugin_single_instance::Builder::new().callback(|app, args, _cwd| {
        if args.iter().any(|a| a == HIDDEN_ARG) {
            log::info!("PeriHub started again by autostart: it stays in the tray");
        } else {
            log::info!("PeriHub started again: showing its window");
            window::show(app, None);
        }
    });
    #[cfg(target_os = "linux")]
    if let Some(id) = flatpak::single_instance_id(flatpak::active()) {
        return builder.dbus_id(id).build();
    }
    builder.build()
}

/// Another process still uses the devices: two at once would mix their requests, so this copy says so and ends.
fn give_up(app: &AppHandle) -> ! {
    use tauri_plugin_notification::NotificationExt;
    log::error!("another PeriHub or perihub-cli still uses the devices after {} s: closing", LOCK_WAIT.as_secs());
    let words = tray_text::words();
    match app.notification().builder().title(words.busy_title).body(words.busy_body).show() {
        // It is sent from another thread.
        Ok(()) => std::thread::sleep(Duration::from_secs(2)),
        Err(error) => log::warn!("cannot show a notification: {error}"),
    }
    app.cleanup_before_exit();
    std::process::exit(1);
}

/// The first time the window is closed, a notification says that PeriHub is still running (the
/// README says so, but few read it), and how to quit. Not repeated: the flag is saved.
fn tell_it_keeps_running(app: &AppHandle) {
    use tauri_plugin_notification::NotificationExt;
    let state = app.state::<AppState>();
    let mut config = state.config.lock().unwrap();
    if config.close_hint_shown {
        return;
    }
    let words = tray_text::words();
    let shown = app.notification().builder().title(words.still_title).body(words.still_body).show();
    match shown {
        Ok(()) => {
            config.close_hint_shown = true;
            if let Err(error) = config.save() {
                log::warn!("cannot save the settings: {error}");
            }
        }
        Err(error) => log::warn!("cannot show a notification: {error}"),
    }
}

fn main() {
    // Started as administrator by a USB recording (Windows): the helper's work, then nothing else.
    #[cfg(windows)]
    {
        let args: Vec<String> = std::env::args().collect();
        if args.get(1).map(String::as_str) == Some(perihub_core::usbcap::record::HELPER_ARG) {
            std::process::exit(perihub_core::usbcap::record::helper_main(&args[2..]));
        }
    }
    // PeriHub's own messages at info level, other libraries only when something goes wrong. Times to the
    // millisecond, to line a device's problem up with what was sent to it (issue #124).
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn,perihub=info,perihub_core=info"))
        .format_timestamp_millis()
        .target(env_logger::Target::Pipe(Box::new(logfile::LogWriter::open())))
        .init();
    // A panic in a device's thread or in game lighting goes to the log file too, so test reports show it.
    perihub_core::sync::log_panics();
    let mut args: Vec<String> = std::env::args().collect();
    // From the Microsoft Store package, the startup task starts PeriHub at sign-in without arguments.
    if store::started_by_startup_task() {
        args.push(HIDDEN_ARG.to_string());
    }

    tauri::Builder::default()
        // Launching a second time brings the already open window to the front, except autostart's
        // launch, which comes after Windows has reopened a PeriHub left open at sign-out. The second
        // copy closes before `setup`, so only the copy that stays logs its start.
        .plugin(single_instance())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec![HIDDEN_ARG]),
        ))
        .setup(move |app| {
            match option_env!("PERIHUB_BUILD") {
                Some(build) => log::info!(
                    "PeriHub {} (test build {build}) on {} {}",
                    env!("CARGO_PKG_VERSION"),
                    std::env::consts::OS,
                    std::env::consts::ARCH
                ),
                None => log::info!(
                    "PeriHub {} on {} {}",
                    env!("CARGO_PKG_VERSION"),
                    std::env::consts::OS,
                    std::env::consts::ARCH
                ),
            }
            if args.iter().any(|a| a == AFTER_UPDATE_ARG) {
                log::info!("started by the update, with its window");
            }
            // Autostart: the HKLM entry goes to HKCU, old entries get quoted (see autostart.rs).
            autostart::startup(app.handle());
            autostart::restart_hidden();
            let loaded = AppConfig::load_checked();
            let config_problem = loaded.problem.map(|p| p.message());
            let config = loaded.config;
            // The tray speaks the language the window showed last (see tray_text.rs).
            if let Some(language) = config.language.as_deref().and_then(tray_text::Language::from_code) {
                tray_text::set_language(language);
            }
            let devices = match config::try_lock_devices() {
                Ok(Some(lock)) => Some(lock),
                // perihub-cli is running: its commands take a few seconds.
                Ok(None) => {
                    log::info!("waiting for perihub-cli to finish before opening the devices");
                    match config::lock_devices(LOCK_WAIT) {
                        Ok(None) => give_up(app.handle()),
                        Ok(lock) => lock,
                        Err(e) => {
                            log::warn!("device lock: {e}");
                            None
                        }
                    }
                }
                Err(e) => {
                    log::warn!("device lock: {e}");
                    None
                }
            };
            // Before any device is opened: read-only mode applies from the first report.
            perihub_core::writes::set_read_only(config.read_only);
            let handle = app.handle().clone();
            // Unfinished save tests: their old values go back as their devices show up, with or without a window.
            app.manage(save_test::SaveTests::start(app.handle().clone()));
            // The device listener starts before the app profiles exist: they are set right after.
            let profiles_slot = Arc::new(OnceLock::<Arc<AppProfileEngine>>::new());
            let soft_slot = Arc::new(OnceLock::<(Arc<SoftMacroEngine>, Manager)>::new());
            let lighting_slot = Arc::new(OnceLock::<std::sync::Weak<GameLighting>>::new());
            let (slot, soft_listener, lighting_listener) =
                (profiles_slot.clone(), soft_slot.clone(), lighting_slot.clone());
            let manager = Manager::start(
                config.keyboard.clone(),
                // The interface asks whether to keep every save to a mouse whose memory format is untested.
                true,
                config.logitech_dpi.clone(),
                config.logitech_controls.clone(),
                config.logitech_looks.clone(),
                config.logitech_drive.clone(),
                config.qmk_keyboards.clone(),
                config.uses,
                Box::new(move |status| {
                    if let Some(profiles) = slot.get() {
                        profiles.devices_changed(status);
                    }
                    if let Some(lighting) = lighting_listener.get().and_then(std::sync::Weak::upgrade) {
                        lighting.devices_changed();
                    }
                    if let Some((soft, manager)) = soft_listener.get() {
                        soft.watch_mouse(manager.mouse_id());
                        soft.watch_keyboard(manager.keyboard_triggers());
                    }
                    if let Some(tests) = handle.try_state::<save_test::SaveTests>() {
                        tests.wake(std::time::Duration::ZERO);
                    }
                    commands::save_refreshed_controls(&handle);
                    let _ = handle.emit("devices-changed", status);
                    // The tray's quick actions follow the connected devices.
                    quick::refresh_mouse_choices(&handle);
                    window::refresh_menu(&handle);
                }),
            );
            let soft = SoftMacroEngine::new(config.software_macros.clone());
            let _ = soft_slot.set((soft.clone(), manager.clone()));
            // The G keys of Logitech keyboards run software macros (see perihub_core::hidpp::gkeys).
            manager.set_logitech_gkeys(config.logitech_gkeys.clone());
            let macros = soft.clone();
            manager.set_gkey_handler(Arc::new(move |key| macros.press(key)));
            soft.watch_mouse(manager.mouse_id());
            soft.watch_keyboard(manager.keyboard_triggers());
            let profiles =
                AppProfileEngine::new(manager.clone(), config.app_profiles.clone(), config.lighting_presets.clone());
            let _ = profiles_slot.set(profiles.clone());
            profiles.devices_changed(&manager.status());
            // Buttons with an action for a given app need the app in focus too.
            let app_actions = config.logitech_controls.values().any(|w| w.actions.iter().any(|r| r.app.is_some()));
            if config.app_profiles.enabled || app_actions {
                watch_focus(app.handle(), &profiles);
            }
            let game_lighting = GameLighting::new(ManagerLights::new(manager.clone()), config.game_lighting.clone());
            let _ = lighting_slot.set(Arc::downgrade(&game_lighting));
            let start_hidden = starts_hidden(&args, config.start_hidden);
            app.manage(AppState {
                manager,
                config: Mutex::new(config),
                config_problem,
                profiles,
                soft,
                game_lighting,
                _devices: devices,
            });
            commands::save_refreshed_controls(app.handle());
            // The devices found so far: a test PeriHub left unfinished goes back now.
            app.state::<save_test::SaveTests>().wake(std::time::Duration::ZERO);

            app.manage(updates::Available::default());
            app.manage(test_builds::TestBuilds::new());
            app.manage(usb_record::UsbRecorder::default());
            app.manage(github::Github::new());
            if args.iter().any(|a| a == AFTER_UPDATE_ARG) {
                app.state::<updates::Available>().started_by_update();
            }
            tray_support::detect();
            window::build_tray(app.handle())?;
            battery::start(app.handle().clone());
            updates::watch(app.handle().clone());
            // `perihub-cli app ...` talks to the app here, since the CLI cannot open devices the app holds.
            let quick_app = app.handle().clone();
            if let Err(error) = perihub_core::quick::serve(move |action| quick::run_from_cli(&quick_app, action)) {
                log::warn!("quick actions from perihub-cli are not available: {error}");
            }
            quick::refresh_mouse_choices(app.handle());

            // The window opens with the system's theme, and the interface follows it as it changes.
            #[cfg(target_os = "linux")]
            system_theme::watch(app.handle().clone());

            // Started hidden (autostart), PeriHub creates no window until it is opened.
            // Without a tray a hidden PeriHub could not be brought back.
            if !start_hidden || !tray_support::available() {
                window::show(app.handle(), None);
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { .. } = event {
                if tray_support::available() {
                    tell_it_keeps_running(window.app_handle());
                } else {
                    // No tray to come back from: closing the window quits (on its own thread, as quitting waits for macros).
                    let app = window.app_handle().clone();
                    std::thread::spawn(move || window::quit(&app));
                }
            }
            // Closing the window destroys it (see window.rs). A DPI or LED preview the interface
            // could not cancel goes back to the saved settings.
            if let WindowEvent::Destroyed = event {
                // A USB recording ends with its window (USBPcap is removed all the same).
                usb_record::cancel_on_close(window.app_handle());
                // A save test running in it is over: the value it noted goes back now, not when the window is
                // opened again.
                window.state::<save_test::SaveTests>().window_closed();
                let manager = window.state::<AppState>().manager.clone();
                std::thread::spawn(move || {
                    if let Ok(mouse) = manager.mouse() {
                        // A request in doubt ends first: the preview still goes back.
                        mouse.settle(std::time::Duration::from_secs(5));
                        let _ = mouse.call(|m| m.revert_preview_if_any());
                    }
                });
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_status,
            commands::devices_for_report,
            commands::kb_get_config,
            commands::kb_system_layout,
            commands::kb_set_lighting,
            commands::kb_set_brightness,
            commands::kb_read_brightness,
            commands::kb_get_keymap,
            commands::kb_apply_keymap,
            commands::kb_reset_keymap,
            commands::kb_backups,
            commands::kb_restore_backup,
            commands::kb_key_catalog,
            commands::kb_get_presets,
            commands::kb_save_preset,
            commands::kb_delete_preset,
            key_access::kb_key_access,
            key_access::kb_grant_key_access,
            key_access::kb_revoke_key_access,
            qmk_access::qmk_access,
            qmk_access::qmk_grant_access,
            qmk_access::qmk_revoke_access,
            commands::qmk_set_enabled,
            unifying_access::unifying_access,
            unifying_access::unifying_grant_access,
            unifying_access::unifying_revoke_access,
            commands::mouse_get_state,
            commands::mouse_factory_settings,
            commands::mouse_live,
            commands::mouse_live_logo_rgb,
            commands::logitech_live,
            commands::logitech_set_dpi,
            commands::logitech_reset_dpi,
            commands::logitech_set_control,
            commands::logitech_set_actions,
            commands::logitech_reset_controls,
            commands::logitech_drive_lights,
            commands::logitech_give_back_lights,
            commands::logitech_set_brightness,
            commands::logitech_save_light_memory,
            commands::logitech_keep_light_memory,
            commands::logitech_undo_light_memory,
            commands::logitech_set_gkeys,
            commands::mouse_save_profile,
            commands::mouse_restore_factory,
            commands::mouse_backups,
            commands::mouse_restore_backup,
            commands::mouse_set_profile_enabled,
            commands::mouse_set_active_profile,
            commands::mouse_preview_dpi,
            commands::mouse_preview_led,
            commands::mouse_revert_preview,
            commands::mouse_undo_last_write,
            commands::mouse_keep_changes,
            commands::g300_info,
            commands::g300_save,
            commands::g300_keep_changes,
            commands::g300_undo_last_write,
            commands::peripheral_info,
            commands::peripheral_change,
            commands::peripheral_keep_changes,
            commands::peripheral_undo,
            commands::peripheral_set_blind,
            commands::peripheral_put_back_blind,
            commands::led_maps,
            commands::led_map_get,
            commands::led_map_select,
            commands::led_map_save,
            commands::led_map_delete,
            commands::led_map_parse,
            commands::led_map_text,
            commands::corsair_set_lighting,
            commands::corsair_lighting_off,
            commands::corsair_keep_lighting,
            commands::corsair_set_dpi,
            commands::corsair_set_polling_rate,
            commands::corsair_keep_settings,
            commands::corsair_undo_settings,
            commands::corsair_other_programs,
            commands::profiles_get,
            commands::profiles_set,
            commands::profiles_setup_focus,
            commands::apps_installed,
            commands::app_choose,
            commands::app_choose_folder,
            commands::apps_open,
            commands::app_set_icon,
            commands::apps_seen,
            commands::app_icons,
            game_lighting::game_lighting_get,
            game_lighting::game_lighting_status,
            game_lighting::game_lighting_set,
            game_lighting::game_lighting_install,
            game_lighting::game_lighting_remove,
            game_lighting::game_lighting_preview,
            commands::app_get_settings,
            commands::app_set_settings,
            commands::app_quit,
            tray_text::app_set_language,
            commands::app_log_interface_error,
            commands::app_read_only,
            commands::app_config_problem,
            commands::app_set_read_only,
            commands::app_set_uses,
            commands::app_write_log,
            commands::app_clear_write_log,
            commands::app_open_log_folder,
            clipboard::app_copy_text,
            commands::app_open_support_link,
            commands::app_open_release_notes,
            soft_macros::soft_get,
            soft_macros::soft_save,
            soft_macros::soft_delete,
            soft_macros::soft_stop_all,
            soft_macros::soft_grant_access,
            soft_macros::soft_revoke_access,
            led_map_files::led_map_export,
            led_map_files::led_map_import,
            macro_files::macro_export,
            macro_files::macro_import,
            updates::update_check,
            updates::update_available,
            updates::update_install,
            updates::update_just_installed,
            test_builds::test_builds_list,
            test_builds::test_builds_download,
            test_builds::test_builds_open,
            test_builds::test_builds_open_release,
            usb_record::usb_record_info,
            usb_record::usb_record_start,
            usb_record::usb_record_stop,
            usb_record::usb_record_cancel,
            usb_record::usb_record_clean_leftover,
            usb_record::report_save_file,
            github::github_status,
            github::github_sign_in_start,
            github::github_sign_in_wait,
            github::github_sign_in_cancel,
            github::github_sign_out,
            github::github_submit_report,
            github::github_open,
            github::github_open_issue,
            save_test::save_test_begin,
            save_test::save_test_end,
            save_test::save_test_note,
            save_test::save_test_drop,
            save_test::save_test_restore,
            save_test::save_test_import,
            save_test::save_test_window_open,
            save_test::save_test_results,
        ])
        .build(tauri::generate_context!())
        .expect("failed to start PeriHub")
        .run(|app, event| match event {
            // Without windows PeriHub keeps running in the tray; Quit sets an exit code.
            RunEvent::ExitRequested { code: None, api, .. } => api.prevent_exit(),
            RunEvent::Exit => {
                if let Some(state) = app.try_state::<AppState>() {
                    state.game_lighting.shutdown();
                    // Nothing left to do after Quit, which did it already: this is for an exit the system asked for.
                    state.manager.release_peripherals();
                }
                perihub_core::focus::stop();
                perihub_core::quick::stop();
            }
            _ => {}
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        std::iter::once("perihub.exe").chain(list.iter().copied()).map(String::from).collect()
    }

    #[test]
    fn the_window_comes_back_after_an_update_even_with_start_hidden_on() {
        assert!(!starts_hidden(&args(&[]), false));
        assert!(starts_hidden(&args(&[]), true));
        assert!(starts_hidden(&args(&[HIDDEN_ARG]), false));
        assert!(!starts_hidden(&args(&[AFTER_UPDATE_ARG]), true));
        assert!(!starts_hidden(&args(&[AFTER_UPDATE_ARG, HIDDEN_ARG]), true));
    }
}
