//! The open document: the engine plus desktop bookkeeping (file name, saved state).
//!
//! The engine lives in a `Mutex` shared through [`DocHandle`]. Every engine call runs on a
//! blocking worker thread ([`with_session`]) so the UI thread and the async runtime never wait
//! on stitch generation or planning. After each call the window title (design name + dirty
//! marker) and the dirty flag used by the close-confirmation are refreshed.

use kasnak_core::Design;
use kasnak_engine::Engine;
use serde::Serialize;
use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::time::Instant;
use tauri::{AppHandle, Manager};

/// Result type of every command: errors are readable strings for the UI.
pub type CmdResult<T> = Result<T, String>;

/// Undo/redo state returned by every document operation (`DocState` in `@kasnak/engine-api`).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DocState {
    pub revision: u64,
    pub can_undo: bool,
    pub can_redo: bool,
    pub undo_label: Option<String>,
    pub redo_label: Option<String>,
}

/// A design snapshot identified by engine revision and `Arc` identity.
#[derive(Debug, Clone)]
struct Snapshot {
    revision: u64,
    design: Weak<Design>,
}

impl Snapshot {
    fn of(engine: &Engine) -> Self {
        Snapshot { revision: engine.revision(), design: Arc::downgrade(&engine.design_arc()) }
    }

    /// Same document state as the engine's current one. Revisions catch every change; the
    /// `Arc` identity additionally recognises "undo back to the saved state".
    fn matches(&self, engine: &Engine) -> bool {
        self.revision == engine.revision()
            || std::ptr::eq(self.design.as_ptr(), Arc::as_ptr(&engine.design_arc()))
    }
}

/// Engine + desktop document bookkeeping.
pub struct Session {
    pub engine: Engine,
    /// File name (with extension) of the `.kas` the document was opened from or saved to.
    file_name: Option<String>,
    saved: Snapshot,
    /// Recent `save_kas` snapshots, so `mark_saved(revision)` can mark exactly what was written.
    pending_saves: VecDeque<Snapshot>,
}

impl Session {
    pub fn new(engine: Engine) -> Self {
        let saved = Snapshot::of(&engine);
        Session { engine, file_name: None, saved, pending_saves: VecDeque::new() }
    }

    pub fn doc_state(&self) -> DocState {
        let e = &self.engine;
        DocState {
            revision: e.revision(),
            can_undo: e.can_undo(),
            can_redo: e.can_redo(),
            undo_label: e.undo_label().map(str::to_owned),
            redo_label: e.redo_label().map(str::to_owned),
        }
    }

    /// The document was replaced by a file (`.kas` open) or a new design: clean state.
    pub fn document_replaced(&mut self, file_name: Option<String>) {
        self.file_name = file_name;
        self.saved = Snapshot::of(&self.engine);
        self.pending_saves.clear();
    }

    /// Remember the snapshot written by `save_kas`; returns its revision.
    pub fn record_save(&mut self) -> u64 {
        let snap = Snapshot::of(&self.engine);
        let rev = snap.revision;
        self.pending_saves.retain(|s| s.revision != rev);
        self.pending_saves.push_back(snap);
        while self.pending_saves.len() > 8 {
            self.pending_saves.pop_front();
        }
        rev
    }

    /// The `.kas` bytes of `revision` (or the latest `save_kas` when `None`) were written to
    /// `file_name`.
    pub fn mark_saved(&mut self, revision: Option<u64>, file_name: Option<String>) {
        let snap = match revision {
            Some(r) => self.pending_saves.iter().find(|s| s.revision == r).cloned(),
            None => self.pending_saves.back().cloned(),
        };
        self.saved = snap.unwrap_or_else(|| Snapshot {
            revision: revision.unwrap_or_else(|| self.engine.revision()),
            design: Weak::new(),
        });
        if let Some(name) = file_name.filter(|n| !n.trim().is_empty()) {
            self.file_name = Some(name);
        }
    }

    /// Unsaved changes exist.
    pub fn is_dirty(&self) -> bool {
        !self.saved.matches(&self.engine)
    }

    /// Display name: file stem, else the design name, else "Untitled".
    pub fn display_name(&self) -> String {
        if let Some(f) = &self.file_name {
            let stem = f.rsplit_once('.').map(|(s, _)| s).unwrap_or(f);
            if !stem.is_empty() {
                return stem.to_string();
            }
        }
        let meta = self.engine.design().meta.name.trim();
        if meta.is_empty() { "Untitled".to_string() } else { meta.to_string() }
    }

    /// Window title: `*name — Kasnak` when dirty.
    pub fn title(&self) -> String {
        let mark = if self.is_dirty() { "*" } else { "" };
        format!("{mark}{} — Kasnak", self.display_name())
    }
}

/// Managed state: the shared session plus cheap mirrors for the UI thread.
pub struct DocHandle {
    pub session: Arc<Mutex<Session>>,
    /// Mirrors `Session::is_dirty` so the close handler never waits for the engine lock.
    pub dirty: Arc<AtomicBool>,
    /// The page sets its own `document.title` (mirrored by [`crate::window`]); from then on the
    /// Rust-side title is no longer applied.
    pub ui_owns_title: AtomicBool,
    last_title: Mutex<String>,
}

impl DocHandle {
    pub fn new(session: Session) -> Self {
        DocHandle {
            session: Arc::new(Mutex::new(session)),
            dirty: Arc::new(AtomicBool::new(false)),
            ui_owns_title: AtomicBool::new(false),
            last_title: Mutex::new(String::new()),
        }
    }

    /// Apply a title set by the page; from now on the page owns the title. Serialised with
    /// [`refresh_chrome`] so a Rust-side title never overwrites a newer page title.
    pub fn set_page_title(&self, window: &tauri::WebviewWindow, title: &str) {
        let mut last = self.last_title.lock().unwrap_or_else(PoisonError::into_inner);
        self.ui_owns_title.store(true, Ordering::Relaxed);
        if window.set_title(title).is_ok() {
            *last = title.to_string();
        }
    }
}

/// Refresh the dirty mirror and, until the page owns the title, the main window title.
pub fn refresh_chrome(app: &AppHandle, session: &Session) {
    let handle = app.state::<DocHandle>();
    handle.dirty.store(session.is_dirty(), Ordering::Relaxed);
    let title = session.title();
    let mut last = handle.last_title.lock().unwrap_or_else(PoisonError::into_inner);
    if !handle.ui_owns_title.load(Ordering::Relaxed)
        && *last != title
        && let Some(w) = app.get_webview_window(crate::window::MAIN)
        && w.set_title(&title).is_ok()
    {
        *last = title;
    }
}

/// Text of a caught panic payload.
pub fn panic_message(payload: Box<dyn std::any::Any + Send>) -> String {
    let msg = payload
        .downcast_ref::<&str>()
        .map(|s| s.to_string())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "unknown panic".into());
    format!("internal error: {msg}")
}

/// Run `f` with exclusive access to the session on a blocking worker thread.
/// Panics inside the engine are turned into errors (the session stays usable).
pub async fn with_session<R, F>(app: &AppHandle, name: &'static str, f: F) -> CmdResult<R>
where
    R: Send + 'static,
    F: FnOnce(&mut Session) -> CmdResult<R> + Send + 'static,
{
    let session = app.state::<DocHandle>().session.clone();
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let started = Instant::now();
        let mut guard = session.lock().unwrap_or_else(PoisonError::into_inner);
        let result =
            catch_unwind(AssertUnwindSafe(|| f(&mut guard))).unwrap_or_else(|p| Err(panic_message(p)));
        refresh_chrome(&app, &guard);
        drop(guard);
        log_call(name, started, result.as_ref().err());
        result
    })
    .await
    .map_err(|e| format!("internal error: {e}"))?
}

/// Run a session-independent blocking job (catalogs, file I/O, keychain) off the async runtime.
pub async fn blocking<R, F>(name: &'static str, f: F) -> CmdResult<R>
where
    R: Send + 'static,
    F: FnOnce() -> CmdResult<R> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(move || {
        let started = Instant::now();
        let result = catch_unwind(AssertUnwindSafe(f)).unwrap_or_else(|p| Err(panic_message(p)));
        log_call(name, started, result.as_ref().err());
        result
    })
    .await
    .map_err(|e| format!("internal error: {e}"))?
}

/// Debug builds log every IPC call to stderr (visible in `tauri dev`).
pub fn log_call(name: &str, started: Instant, err: Option<&String>) {
    if cfg!(debug_assertions) {
        let ms = started.elapsed().as_secs_f64() * 1000.0;
        match err {
            None => eprintln!("[kasnak ipc] {name} ok ({ms:.1} ms)"),
            Some(e) => eprintln!("[kasnak ipc] {name} FAILED ({ms:.1} ms): {e}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kasnak_core::{Command, DesignMeta};

    fn rename(s: &mut Session, name: &str) {
        let meta = DesignMeta { name: name.into(), ..s.engine.design().meta.clone() };
        s.engine.apply(Command::SetMeta { meta }).unwrap();
    }

    #[test]
    fn new_session_is_clean_and_untitled() {
        let s = Session::new(Engine::new());
        assert!(!s.is_dirty());
        assert_eq!(s.title(), "Untitled — Kasnak");
    }

    #[test]
    fn edits_dirty_and_undo_back_to_saved_is_clean() {
        let mut s = Session::new(Engine::new());
        rename(&mut s, "Rose");
        assert!(s.is_dirty());
        assert_eq!(s.title(), "*Rose — Kasnak");
        let rev = s.record_save();
        s.mark_saved(Some(rev), Some("rose.kas".into()));
        assert!(!s.is_dirty());
        assert_eq!(s.title(), "rose — Kasnak");
        rename(&mut s, "Tulip");
        assert!(s.is_dirty());
        assert!(s.engine.undo());
        assert!(!s.is_dirty(), "undo back to the saved snapshot is clean");
    }

    #[test]
    fn mark_saved_uses_the_snapshot_that_was_written() {
        let mut s = Session::new(Engine::new());
        rename(&mut s, "A");
        let rev = s.record_save();
        rename(&mut s, "B"); // edited while the save dialog was open
        s.mark_saved(Some(rev), Some("a.kas".into()));
        assert!(s.is_dirty());
        assert!(s.engine.undo());
        assert!(!s.is_dirty());
    }

    #[test]
    fn document_replaced_is_clean() {
        let mut s = Session::new(Engine::new());
        rename(&mut s, "A");
        s.engine.new_design();
        s.document_replaced(Some("x.kas".into()));
        assert!(!s.is_dirty());
        assert_eq!(s.display_name(), "x");
    }

    #[test]
    fn doc_state_serializes_camel_case() {
        let s = Session::new(Engine::new());
        let v = serde_json::to_value(s.doc_state()).unwrap();
        assert!(v.get("canUndo").is_some());
        assert!(v.get("undoLabel").is_some());
        assert!(v.get("revision").is_some());
    }
}
