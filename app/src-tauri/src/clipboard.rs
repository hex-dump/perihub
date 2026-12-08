//! The system clipboard, for the "Copy report" buttons.
//!
//! WebKitGTK refuses `navigator.clipboard.writeText` ("The request is not allowed by the user agent
//! or the platform in the current context", issue #40) in some setups, a click or not. On Linux the
//! text is put on the clipboard from here instead, with the GTK clipboard the window already uses:
//! it follows whatever the session has (Wayland or X11) and adds no new library. Elsewhere the
//! interface keeps using the browser's own clipboard, which works in WebView2 and WKWebView.

/// Puts `text` on the clipboard. An error says why not; the interface then tries the browser's way.
#[tauri::command]
pub async fn app_copy_text(app: tauri::AppHandle, text: String) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        let (tx, rx) = std::sync::mpsc::channel();
        app.run_on_main_thread(move || {
            let clipboard = gtk::Clipboard::get(&gtk::gdk::SELECTION_CLIPBOARD);
            clipboard.set_text(&text);
            // Asks the clipboard manager of the session, if there is one, to keep the text after
            // PeriHub is closed.
            clipboard.store();
            let _ = tx.send(());
        })
        .map_err(|e| e.to_string())?;
        tauri::async_runtime::spawn_blocking(move || rx.recv_timeout(std::time::Duration::from_secs(5)))
            .await
            .map_err(|e| e.to_string())?
            .map_err(|_| "the clipboard did not answer".to_string())
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (app, text);
        Err("the browser's clipboard is used on this system".to_string())
    }
}
