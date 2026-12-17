//! "Record the official software" on the Send a report page: a USB recording of what the device's
//! official software sends it (see `perihub_core::usbcap`), turned into text for the device
//! request. Nothing is sent anywhere: the text goes into the request the user sends themselves.

use std::sync::{Arc, Mutex};

use perihub_core::usbcap::record::{self, Event, Events, Recording, Request};
use perihub_core::usbcap::{Step, summarize};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};

/// The recording under way, and the user's steps once it is stopped.
#[derive(Default)]
pub struct UsbRecorder {
    current: Mutex<Option<Recording>>,
    steps: Mutex<Vec<Step>>,
}

/// What the interface is told, as the "usb-record" event.
#[derive(Serialize, Clone)]
struct Progress {
    /// status, recording, cleanup, done, cancelled, failed or ended.
    state: &'static str,
    text: String,
}

#[derive(Serialize)]
pub struct RecorderInfo {
    available: bool,
    reason: Option<String>,
    /// Why, as a code the window can word in the user's language: "store" (PeriHub from the Microsoft
    /// Store) or "unavailable" (the system lacks what the recording needs; `reason` says what, in English).
    /// `None` when it is available. The old window ignores it and shows `reason`.
    reason_code: Option<&'static str>,
    /// "USBPcap" or "usbmon".
    tool: &'static str,
    windows: bool,
    /// An earlier recording left USBPcap installed (Windows).
    leftover: bool,
}

/// Why PeriHub from the Microsoft Store does not record: it would install USBPcap, a driver that is
/// not Microsoft's, and the Store's policies (10.2.4) do not allow that.
const NOT_FROM_STORE: &str = "PeriHub from the Microsoft Store cannot install the USB capture driver a recording needs. \
     PeriHub from its website (hex-dump.github.io/perihub) can record";

#[tauri::command]
pub fn usb_record_info() -> RecorderInfo {
    info(crate::store::packaged(), record::unavailable, record::leftover)
}

/// What the window is told. From the Microsoft Store package nothing of the recorder is asked, not even
/// whether a driver is left over: `unavailable` and `leftover` are not called.
fn info(packaged: bool, unavailable: impl FnOnce() -> Option<String>, leftover: impl FnOnce() -> bool) -> RecorderInfo {
    if packaged {
        return RecorderInfo {
            available: false,
            reason: Some(NOT_FROM_STORE.into()),
            reason_code: Some("store"),
            tool: record::TOOL,
            windows: cfg!(windows),
            leftover: false,
        };
    }
    let reason = unavailable();
    RecorderInfo {
        available: reason.is_none(),
        reason_code: reason.as_ref().map(|_| "unavailable"),
        reason,
        tool: record::TOOL,
        windows: cfg!(windows),
        leftover: leftover(),
    }
}

/// The refusal of every command that would start a recording, or clean up after one, in the Store package.
fn refuse_in_store(packaged: bool) -> Result<(), String> {
    if packaged { Err(NOT_FROM_STORE.into()) } else { Ok(()) }
}

/// A report descriptor of the device, as the Send a report page has it.
#[derive(Deserialize)]
pub struct Descriptor {
    interface: i32,
    hex: Option<String>,
}

#[derive(Deserialize)]
pub struct StepMark {
    at_ms: i64,
    name: String,
}

fn from_hex(hex: &str) -> Option<Vec<u8>> {
    (0..hex.len() / 2).map(|i| u8::from_str_radix(hex.get(2 * i..2 * i + 2)?, 16).ok()).collect()
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn events(app: &AppHandle) -> Events {
    let app = app.clone();
    Arc::new(move |event| {
        let emit = |state: &'static str, text: String| {
            let _ = app.emit("usb-record", Progress { state, text });
        };
        let recorder = app.state::<UsbRecorder>();
        match event {
            Event::Status(text) => emit("status", text),
            Event::Recording => emit("recording", String::new()),
            Event::Cleanup(text) => emit("cleanup", text),
            Event::Finished(recorded) => {
                let steps = std::mem::take(&mut *lock(&recorder.steps));
                let summary = summarize(recorded.link, &recorded.frames, &recorded.target, &steps, recorded.source);
                let mut text = summary.text;
                if recorded.cut {
                    text.push_str("\n(The recording was too large: its end is missing.)");
                }
                log::info!("USB recording finished: {} transfers kept", summary.transfers);
                *lock(&recorder.current) = None;
                emit("done", text);
            }
            Event::Cancelled => {
                *lock(&recorder.current) = None;
                emit("cancelled", String::new());
            }
            Event::Failed(error) => {
                log::warn!("USB recording: {error}");
                *lock(&recorder.current) = None;
                emit("failed", error);
            }
            Event::Ended => {
                *lock(&recorder.current) = None;
                emit("ended", String::new());
            }
        }
    })
}

/// Async, and on a thread of its own: Windows's administrator prompt waits for the user.
#[tauri::command]
pub async fn usb_record_start(
    app: AppHandle,
    vendor_id: u16,
    product_id: u16,
    product: Option<String>,
    descriptors: Vec<Descriptor>,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || start(&app, vendor_id, product_id, product, descriptors))
        .await
        .map_err(|e| e.to_string())?
}

fn start(
    app: &AppHandle,
    vendor_id: u16,
    product_id: u16,
    product: Option<String>,
    descriptors: Vec<Descriptor>,
) -> Result<(), String> {
    refuse_in_store(crate::store::packaged())?;
    let state = app.state::<UsbRecorder>();
    let mut current = lock(&state.current);
    if current.is_some() {
        return Err("a recording is already under way".into());
    }
    let report_descriptors = descriptors
        .iter()
        .filter_map(|d| Some((u8::try_from(d.interface).ok()?, from_hex(d.hex.as_deref()?)?)))
        .collect();
    let request = Request { vendor_id, product_id, product, report_descriptors };
    lock(&state.steps).clear();
    log::info!("USB recording of {vendor_id:04x}:{product_id:04x} asked");
    *current = Some(record::start(request, events(app))?);
    Ok(())
}

/// Ends the recording and keeps it; `steps` are the user's steps with the times they started.
#[tauri::command]
pub fn usb_record_stop(state: State<'_, UsbRecorder>, steps: Vec<StepMark>) -> Result<(), String> {
    *lock(&state.steps) = steps.into_iter().map(|s| Step { at_ms: s.at_ms, name: s.name }).collect();
    match lock(&state.current).as_ref() {
        Some(recording) => {
            recording.stop();
            Ok(())
        }
        None => Err("no recording is under way".into()),
    }
}

/// Async: while the administrator prompt of a start is open, the start holds the recording.
#[tauri::command]
pub async fn usb_record_cancel(app: AppHandle) {
    let _ = tauri::async_runtime::spawn_blocking(move || {
        if let Some(recording) = lock(&app.state::<UsbRecorder>().current).as_ref() {
            recording.cancel();
        }
    })
    .await;
}

/// Ends a recording when its window is closed: nobody can go through its steps any more. Never waits
/// (a start may be holding the recording while Windows's administrator prompt is open).
pub fn cancel_on_close(app: &AppHandle) {
    if let Ok(current) = app.state::<UsbRecorder>().current.try_lock()
        && let Some(recording) = current.as_ref()
    {
        recording.cancel();
    }
}

/// Removes the USBPcap an unfinished recording left (Windows, one administrator prompt).
#[tauri::command]
pub async fn usb_record_clean_leftover(app: AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        refuse_in_store(crate::store::packaged())?;
        let state = app.state::<UsbRecorder>();
        let mut current = lock(&state.current);
        if current.is_some() {
            return Err("a recording is under way".to_string());
        }
        *current = Some(record::clean_leftover(events(&app))?);
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// The most a report file may hold: far more than any recording, and a stop for a page gone wrong.
const MAX_REPORT_FILE: usize = 16 * 1024 * 1024;

/// A file name made of letters, digits, dashes and underscores only.
fn file_name(name: &str) -> String {
    let name: String =
        name.chars().map(|c| if c.is_ascii_alphanumeric() || "-_".contains(c) { c } else { '_' }).collect();
    format!("{}.txt", name.trim_matches('_'))
}

/// Saves a device report (with its USB recording) to a text file the user chooses, to attach to the
/// request when the text is too long for one box on GitHub. Returns the path, or `None` if the
/// dialog was cancelled. Only this command touches the file: the interface gets no access to files.
#[tauri::command]
pub async fn report_save_file(app: AppHandle, text: String, name: String) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::{DialogExt, FilePath};
    if text.len() > MAX_REPORT_FILE {
        return Err("this report is too big to save".into());
    }
    let name = file_name(&name);
    let picked = tauri::async_runtime::spawn_blocking(move || {
        app.dialog()
            .file()
            .add_filter("Text file", &["txt"])
            .set_title(crate::tray_text::words().save_report)
            .set_file_name(name)
            .blocking_save_file()
    })
    .await
    .map_err(|e| e.to_string())?;
    let Some(path) = picked.map(FilePath::into_path).transpose().map_err(|e| e.to_string())? else { return Ok(None) };
    std::fs::write(&path, text).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    Ok(Some(path.display().to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_report_file_has_a_plain_name() {
        assert_eq!(file_name("perihub-report-320f-5075"), "perihub-report-320f-5075.txt");
        assert_eq!(file_name("../a b\\c"), "a_b_c.txt");
    }

    fn panics<T>() -> T {
        panic!("the Store package asked the recorder")
    }

    #[test]
    fn in_the_store_package_the_window_is_told_it_is_off_and_why_without_asking_the_recorder() {
        let info = info(true, panics, panics);
        let json = serde_json::to_value(&info).unwrap();
        assert_eq!(json["available"], false);
        assert_eq!(json["reason"], NOT_FROM_STORE);
        assert_eq!(json["reason_code"], "store");
        assert_eq!(json["leftover"], false);
        // The same fields as before, and the code: nothing the old window reads moved.
        let mut keys: Vec<&str> = json.as_object().unwrap().keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(keys, ["available", "leftover", "reason", "reason_code", "tool", "windows"]);
        // It says what is wrong and where the way out is.
        assert!(NOT_FROM_STORE.contains("Microsoft Store") && NOT_FROM_STORE.contains("hex-dump.github.io/perihub"));
    }

    #[test]
    fn outside_the_store_the_reason_is_the_systems_and_the_code_says_there_is_one() {
        let off =
            info(false, || Some("pkexec (polkit), which asks for the password, is not installed".into()), || false);
        let json = serde_json::to_value(&off).unwrap();
        assert_eq!((json["available"].clone(), json["reason_code"].clone()), (false.into(), "unavailable".into()));
        assert!(json["reason"].as_str().unwrap().contains("pkexec"));
        let on = serde_json::to_value(info(false, || None, || true)).unwrap();
        assert_eq!(
            (on["available"].clone(), on["reason"].clone(), on["reason_code"].clone()),
            (true.into(), serde_json::Value::Null, serde_json::Value::Null)
        );
        assert_eq!(on["leftover"], true);
    }

    #[test]
    fn every_command_that_starts_or_cleans_a_recording_refuses_in_the_store_first() {
        assert_eq!(refuse_in_store(true), Err(NOT_FROM_STORE.to_string()));
        assert_eq!(refuse_in_store(false), Ok(()));
        let source = include_str!("usb_record.rs");
        let code = source.split("#[cfg(test)]").next().unwrap();
        // The recorder is started or cleaned up in two places only, and each asks the refusal before it
        // takes the recording's state or runs anything.
        assert_eq!(code.matches("record::start(").count(), 1);
        assert_eq!(code.matches("record::clean_leftover(").count(), 1);
        for (call, state) in
            [("record::start(", "lock(&state.current)"), ("record::clean_leftover(", "lock(&state.current)")]
        {
            let at = code.find(call).unwrap();
            let function = &code[..at];
            let refusal = function.rfind("refuse_in_store(crate::store::packaged())?;").expect(call);
            let taken = function.rfind(state).expect(call);
            assert!(refusal < taken, "{call}: the state is taken before the Store is refused");
        }
    }

    #[test]
    fn descriptors_come_in_hex() {
        assert_eq!(from_hex("0501ff"), Some(vec![0x05, 0x01, 0xFF]));
        assert_eq!(from_hex(""), Some(vec![]));
        assert_eq!(from_hex("zz"), None);
    }
}
