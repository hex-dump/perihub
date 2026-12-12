//! Notifications and tray entries for the battery of wireless devices. The values come from what
//! the drivers read anyway (see perihub_core::battery): this adds no reads to any device.

use std::sync::mpsc;

use perihub_core::battery::{self, Alert, Entry, Tracker};
use tauri::AppHandle;
use tauri::Manager as _;
use tauri_plugin_notification::NotificationExt;

use crate::tray_text::{Words, fill};

/// Starts listening. Call it after the app state exists.
pub fn start(app: AppHandle) {
    let (tx, rx) = mpsc::channel::<Vec<Entry>>();
    // The listener runs on a device's thread and only hands the values over: showing a
    // notification can take a moment.
    battery::watch(move |entries| {
        let _ = tx.send(entries.to_vec());
    });
    let spawned = std::thread::Builder::new().name("perihub-battery".into()).spawn(move || {
        let mut tracker = Tracker::default();
        let mut shown = Vec::<String>::new();
        while let Ok(mut entries) = rx.recv() {
            while let Ok(newer) = rx.try_recv() {
                entries = newer;
            }
            let lines: Vec<String> = entries.iter().map(Entry::line).collect();
            if lines != shown {
                crate::window::set_batteries(&app, entries.clone());
                shown = lines;
            }
            let alerts = app.state::<crate::AppState>().config.lock().unwrap().battery;
            for entry in &entries {
                if let Some(alert) = tracker.update(entry, &alerts) {
                    let (title, body) = message(entry, alert, crate::tray_text::words());
                    if let Err(error) = app.notification().builder().title(title).body(body).show() {
                        log::warn!("cannot show a notification: {error}");
                    }
                }
            }
        }
    });
    if let Err(error) = spawned {
        log::warn!("cannot start the battery thread: {error}");
    }
}

/// What a device's battery says in the tray: "Mouse name: 80%", with "(charging)" or "(full)" after it.
pub fn line(entry: &Entry, words: &Words) -> String {
    let state = if entry.full {
        format!(" ({})", words.full)
    } else if entry.charging {
        format!(" ({})", words.charging)
    } else {
        String::new()
    };
    format!("{}: {}%{state}", entry.name, entry.percent)
}

fn message(entry: &Entry, alert: Alert, words: &Words) -> (String, String) {
    let name = entry.name.as_str();
    match alert {
        Alert::Low => {
            (fill(words.low_title, &[("name", name)]), fill(words.low_body, &[("percent", &entry.percent.to_string())]))
        }
        Alert::Full => (fill(words.full_title, &[("name", name)]), words.full_body.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(percent: u8) -> Entry {
        Entry { id: "mouse:1".into(), name: "G502".into(), percent, charging: false, full: false }
    }

    #[test]
    fn the_messages_are_short_and_plain() {
        let english = crate::tray_text::words_of(crate::tray_text::Language::En);
        assert_eq!(
            message(&entry(14), Alert::Low, english),
            ("G502 battery is low".to_string(), "14% left. Charge it soon.".to_string())
        );
        assert_eq!(message(&entry(100), Alert::Full, english).0, "G502 is fully charged");
    }

    #[test]
    fn the_tray_line_follows_the_language() {
        use crate::tray_text::{Language, words_of};
        let mut charging = entry(80);
        charging.charging = true;
        // In English it is what the core says.
        assert_eq!(line(&charging, words_of(Language::En)), charging.line());
        assert_eq!(line(&charging, words_of(Language::De)), "G502: 80% (wird geladen)");
        assert_eq!(line(&entry(80), words_of(Language::De)), "G502: 80%");
    }
}
