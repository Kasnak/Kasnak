//! Main window chrome: creation, title, close confirmation.
//!
//! - **Title.** The shared UI keeps `document.title` up to date (`• name — Kasnak`, with its
//!   own dirty marker and localized "Untitled"). The window is created with a
//!   document-title handler that mirrors it to the native title bar. Until the page sets a
//!   title of its own, the Rust side shows `name — Kasnak` / `*name — Kasnak`
//!   ([`crate::session::refresh_chrome`]).
//! - **Closing.** A close request is held and the page is asked whether it has unsaved
//!   changes by dispatching a cancelable `beforeunload` event — the same handler the UI uses
//!   in browsers. The page answers through `close_probe_reply`; with unsaved changes a native
//!   "Discard and close / Cancel" dialog appears. If the page does not answer within
//!   [`PROBE_TIMEOUT`] (hung or crashed webview), the engine-side dirty flags of all documents decide.

use crate::session::Documents;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;
use tauri::{AppHandle, Manager, WebviewWindow, WebviewWindowBuilder, WindowEvent};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

/// Label of the editor window (see `tauri.conf.json`).
pub const MAIN: &str = "main";
/// How long the page gets to answer the unsaved-changes probe.
pub const PROBE_TIMEOUT: Duration = Duration::from_secs(2);

/// Pending close request (managed state).
#[derive(Default)]
pub struct CloseState {
    next: AtomicU64,
    pending: Mutex<Option<u64>>,
}

/// Create the main window from its `tauri.conf.json` entry (`"create": false`) with the
/// document-title mirror attached.
pub fn create_main_window(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    let config = app
        .config()
        .app
        .windows
        .iter()
        .find(|w| w.label == MAIN)
        .cloned()
        .ok_or_else(|| tauri::Error::WindowNotFound)?;
    let builder = WebviewWindowBuilder::from_config(app, &config)?
        .on_document_title_changed(|window, title| mirror_document_title(&window, &title));
    // D-71: on Windows Kasnak draws its own title bar (tabs, window buttons). The window keeps
    // its shadow, rounded corners and edge resizing; the title still names it in the taskbar.
    #[cfg(windows)]
    let builder = builder.decorations(false).shadow(true);
    builder.build()
}

/// Whether a document title comes from the app (and not a URL placeholder during loads or the
/// static `<title>` of index.html).
pub fn is_app_title(title: &str) -> bool {
    let t = title.trim();
    t != "Kasnak" && t.ends_with("Kasnak") && !t.contains("://")
}

fn mirror_document_title(window: &WebviewWindow, title: &str) {
    if !is_app_title(title) {
        return;
    }
    window.state::<Documents>().set_page_title(window, title.trim());
}

/// Script that asks the page for unsaved changes and answers via `close_probe_reply`.
fn probe_script(request: u64) -> String {
    format!(
        r#"(function () {{
  var dirty = false;
  try {{
    var ev = new Event('beforeunload', {{ cancelable: true }});
    dirty = !window.dispatchEvent(ev) || ev.defaultPrevented;
  }} catch (e) {{}}
  try {{
    window.__TAURI_INTERNALS__.invoke('close_probe_reply', {{ request: {request}, dirty: dirty }});
  }} catch (e) {{}}
}})();"#
    )
}

/// Window event hook: hold close requests of the main window until the probe is answered.
pub fn on_window_event(window: &tauri::Window, event: &WindowEvent) {
    #[cfg(target_os = "ios")]
    if let WindowEvent::Resized(size) = event {
        crate::mobile::hide_status_bar(window.app_handle(), size.width > size.height);
    }
    let WindowEvent::CloseRequested { api, .. } = event else { return };
    if window.label() != MAIN {
        return;
    }
    api.prevent_close();
    let app = window.app_handle().clone();
    let state = app.state::<CloseState>();
    let request = state.next.fetch_add(1, Ordering::Relaxed) + 1;
    *state.pending.lock().unwrap_or_else(PoisonError::into_inner) = Some(request);
    let asked = app.get_webview_window(MAIN).is_some_and(|w| w.eval(probe_script(request)).is_ok());
    debug_log(&format!("close request {request}: probe sent = {asked}"));
    std::thread::spawn(move || {
        if asked {
            std::thread::sleep(PROBE_TIMEOUT);
        }
        let dirty = app.state::<Documents>().any_dirty();
        resolve_close(&app, request, dirty, "engine fallback");
    });
}

/// Answer of the page to the unsaved-changes probe.
#[tauri::command]
pub fn close_probe_reply(app: AppHandle, request: u64, dirty: bool) {
    resolve_close(&app, request, dirty, "page");
}

/// Finish close request `request` (first answer wins): close, or ask first when dirty.
fn resolve_close(app: &AppHandle, request: u64, dirty: bool, source: &str) {
    {
        let state = app.state::<CloseState>();
        let mut pending = state.pending.lock().unwrap_or_else(PoisonError::into_inner);
        if *pending != Some(request) {
            return;
        }
        *pending = None;
    }
    debug_log(&format!("close request {request}: unsaved changes = {dirty} (answered by {source})"));
    let Some(window) = app.get_webview_window(MAIN) else { return };
    if !dirty {
        let _ = window.destroy();
        return;
    }
    let target = window.clone();
    let dialog = app
        .dialog()
        .message("The design has unsaved changes. Close Kasnak and discard them?")
        .title("Unsaved changes")
        .kind(MessageDialogKind::Warning)
        .buttons(MessageDialogButtons::OkCancelCustom("Discard and close".into(), "Cancel".into()));
    #[cfg(desktop)]
    let dialog = dialog.parent(&window);
    dialog.show(move |discard| {
        if discard {
            let _ = target.destroy();
        }
    });
}

/// Close-flow trace in debug builds (visible in the `tauri dev` terminal).
fn debug_log(message: &str) {
    if cfg!(debug_assertions) {
        eprintln!("[kasnak window] {message}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_titles() {
        assert!(is_app_title("• rose — Kasnak"));
        assert!(is_app_title("Untitled — Kasnak"));
        assert!(!is_app_title("Kasnak"));
        assert!(!is_app_title("http://localhost:1420/"));
        assert!(!is_app_title("localhost:1420"));
    }

    #[test]
    fn probe_script_mentions_request() {
        let s = probe_script(42);
        assert!(s.contains("request: 42"));
        assert!(s.contains("close_probe_reply"));
        assert!(s.contains("beforeunload"));
    }
}
