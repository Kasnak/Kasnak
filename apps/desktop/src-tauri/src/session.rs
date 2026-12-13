//! Open documents (tabs, PLAN.md D-39): each one an engine plus desktop bookkeeping (file name,
//! saved state), registered in [`Documents`].
//!
//! Each document has its own `Mutex<Session>`. Every engine call runs on a blocking worker
//! thread ([`with_doc`]) so the UI thread and the async runtime never wait
//! on stitch generation or planning. After each call the window title (design name + dirty
//! marker) and the dirty flag used by the close-confirmation are refreshed.

use kasnak_core::Design;
use kasnak_engine::{Engine, ThreadChart};
use serde::Serialize;
use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError, RwLock, Weak};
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

/// One open document (a tab, PLAN.md D-39): its own engine, undo history and saved state.
pub struct DocEntry {
    /// Stable id (UUID), also the autosave `docKey`.
    pub id: String,
    pub session: Mutex<Session>,
    /// Mirrors `Session::is_dirty` so the close handler never waits for an engine lock.
    pub dirty: AtomicBool,
    /// The document has been shown as a tab (activated at least once; the first document always).
    /// Documents that never were are the UI's scratch documents (import previews, insert from the
    /// library, error explanations): they are not listed for re-attaching after a webview reload,
    /// never become the active document by fallback and never ask to be saved on close.
    pub tab: AtomicBool,
}

impl DocEntry {
    fn new(id: String, tab: bool, user_charts: &[ThreadChart]) -> Arc<Self> {
        let mut engine = Engine::new();
        if !user_charts.is_empty() {
            engine.set_user_charts(user_charts.to_vec());
        }
        Arc::new(DocEntry {
            id,
            session: Mutex::new(Session::new(engine)),
            dirty: AtomicBool::new(false),
            tab: AtomicBool::new(tab),
        })
    }

    /// Shown as a tab at least once (see [`DocEntry::tab`]).
    pub fn is_tab(&self) -> bool {
        self.tab.load(Ordering::Relaxed)
    }
}

/// Managed state: every open document, the active one, and the window title bookkeeping.
///
/// Locking: the document list is behind a short-lived `RwLock`; each document has its own
/// `Mutex<Session>`, so a heavy regeneration in one tab never blocks another.
pub struct Documents {
    docs: RwLock<Vec<Arc<DocEntry>>>,
    active: Mutex<String>,
    /// The page sets its own `document.title` (mirrored by [`crate::window`]); from then on the
    /// Rust-side title is no longer applied.
    pub ui_owns_title: AtomicBool,
    last_title: Mutex<String>,
    /// The user's own thread charts (CO-05, D-51): session-wide, given to every document's
    /// engine (also documents opened later) and to document-free calls (colour preview,
    /// conversion tables, batch conversion).
    user_charts: RwLock<Arc<Vec<ThreadChart>>>,
}

/// A new document id.
pub fn new_document_id() -> String {
    kasnak_core::ObjectId::new_v4().to_string()
}

impl Default for Documents {
    fn default() -> Self {
        Self::new()
    }
}

impl Documents {
    /// One empty document, active.
    pub fn new() -> Self {
        let first = DocEntry::new(new_document_id(), true, &[]);
        Documents {
            active: Mutex::new(first.id.clone()),
            docs: RwLock::new(vec![first]),
            ui_owns_title: AtomicBool::new(false),
            last_title: Mutex::new(String::new()),
            user_charts: RwLock::new(Arc::new(Vec::new())),
        }
    }

    fn list(&self) -> std::sync::RwLockReadGuard<'_, Vec<Arc<DocEntry>>> {
        self.docs.read().unwrap_or_else(PoisonError::into_inner)
    }

    /// The document `id`.
    pub fn get(&self, id: &str) -> CmdResult<Arc<DocEntry>> {
        self.list().iter().find(|d| d.id == id).cloned().ok_or_else(|| format!("unknown document {id}"))
    }

    /// Ids in opening order (scratch documents included).
    pub fn ids(&self) -> Vec<String> {
        self.list().iter().map(|d| d.id.clone()).collect()
    }

    /// Ids of the documents shown as tabs, in opening order (no scratch documents).
    pub fn tab_ids(&self) -> Vec<String> {
        self.list().iter().filter(|d| d.is_tab()).map(|d| d.id.clone()).collect()
    }

    /// Every open document (scratch documents included).
    pub fn all(&self) -> Vec<Arc<DocEntry>> {
        self.list().clone()
    }

    pub fn active_id(&self) -> String {
        self.active.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// The active document (falls back to the first tab, then the first document).
    pub fn active(&self) -> Arc<DocEntry> {
        let id = self.active_id();
        let docs = self.list();
        docs.iter()
            .find(|d| d.id == id)
            .or_else(|| docs.iter().find(|d| d.is_tab()))
            .or_else(|| docs.first())
            .cloned()
            .expect("at least one document is open")
    }

    /// Open a new empty document (not activated; a scratch document until it is), with the
    /// session's user charts.
    pub fn create(&self) -> Arc<DocEntry> {
        let doc = DocEntry::new(new_document_id(), false, &self.user_charts());
        self.docs.write().unwrap_or_else(PoisonError::into_inner).push(doc.clone());
        doc
    }

    /// Make `id` the active document (it is a tab from now on).
    pub fn activate(&self, id: &str) -> CmdResult<Arc<DocEntry>> {
        let doc = self.get(id)?;
        doc.tab.store(true, Ordering::Relaxed);
        *self.active.lock().unwrap_or_else(PoisonError::into_inner) = doc.id.clone();
        Ok(doc)
    }

    /// Close `id`. The last open document cannot be closed. Closing the active document
    /// activates the first remaining tab (else the first remaining document).
    pub fn close(&self, id: &str) -> CmdResult<()> {
        let mut docs = self.docs.write().unwrap_or_else(PoisonError::into_inner);
        let index = docs.iter().position(|d| d.id == id).ok_or_else(|| format!("unknown document {id}"))?;
        if docs.len() == 1 {
            return Err("the last open document cannot be closed".into());
        }
        docs.remove(index);
        let mut active = self.active.lock().unwrap_or_else(PoisonError::into_inner);
        if *active == id {
            *active = docs.iter().find(|d| d.is_tab()).unwrap_or(&docs[0]).id.clone();
        }
        Ok(())
    }

    /// Any tab has unsaved changes (engine-side view; scratch documents never count).
    pub fn any_dirty(&self) -> bool {
        self.list().iter().any(|d| d.is_tab() && d.dirty.load(Ordering::Relaxed))
    }

    /// The session's user thread charts (CO-05).
    pub fn user_charts(&self) -> Arc<Vec<ThreadChart>> {
        self.user_charts.read().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// Replace the session's user thread charts. Open documents are updated by the caller
    /// ([`crate::engine_k3::set_user_charts`]); documents opened later get them at creation.
    pub fn set_user_charts(&self, charts: Vec<ThreadChart>) -> Arc<Vec<ThreadChart>> {
        let charts = Arc::new(charts);
        *self.user_charts.write().unwrap_or_else(PoisonError::into_inner) = charts.clone();
        charts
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

/// Refresh `doc`'s dirty mirror and, while the page does not own the title and `doc` is the
/// active document, the main window title.
pub fn refresh_chrome(app: &AppHandle, doc: &DocEntry, session: &Session) {
    doc.dirty.store(session.is_dirty(), Ordering::Relaxed);
    let docs = app.state::<Documents>();
    if docs.ui_owns_title.load(Ordering::Relaxed) || docs.active_id() != doc.id {
        return;
    }
    let title = session.title();
    let mut last = docs.last_title.lock().unwrap_or_else(PoisonError::into_inner);
    if !docs.ui_owns_title.load(Ordering::Relaxed)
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

/// Run `f` with exclusive access to one document's session on a blocking worker thread.
/// Only that document is locked. Panics inside the engine are turned into errors.
pub async fn with_doc<R, F>(app: &AppHandle, doc: &str, name: &'static str, f: F) -> CmdResult<R>
where
    R: Send + 'static,
    F: FnOnce(&mut Session) -> CmdResult<R> + Send + 'static,
{
    let entry = app.state::<Documents>().get(doc)?;
    run_locked(app, entry, name, f).await
}

/// Like [`with_doc`] for the active document (AI assistant, MCP).
pub async fn with_active<R, F>(app: &AppHandle, name: &'static str, f: F) -> CmdResult<R>
where
    R: Send + 'static,
    F: FnOnce(&mut Session) -> CmdResult<R> + Send + 'static,
{
    let entry = app.state::<Documents>().active();
    run_locked(app, entry, name, f).await
}

async fn run_locked<R, F>(app: &AppHandle, entry: Arc<DocEntry>, name: &'static str, f: F) -> CmdResult<R>
where
    R: Send + 'static,
    F: FnOnce(&mut Session) -> CmdResult<R> + Send + 'static,
{
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let started = Instant::now();
        let mut guard = entry.session.lock().unwrap_or_else(PoisonError::into_inner);
        let result =
            catch_unwind(AssertUnwindSafe(|| f(&mut guard))).unwrap_or_else(|p| Err(panic_message(p)));
        refresh_chrome(&app, &entry, &guard);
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

/// Debug builds log every IPC call to stderr (visible in `tauri dev`); failures also go to the
/// crash log's recent lines (MA-15).
pub fn log_call(name: &str, started: Instant, err: Option<&String>) {
    if let Some(e) = err {
        crate::crash::note(format!("{name} failed: {e}"));
    }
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

#[cfg(test)]
mod registry_tests {
    use super::*;

    #[test]
    fn documents_create_activate_close() {
        let docs = Documents::new();
        let first = docs.active_id();
        assert_eq!(docs.ids(), vec![first.clone()]);
        assert!(docs.close(&first).is_err(), "the last document stays open");

        let second = docs.create();
        assert_eq!(docs.ids(), vec![first.clone(), second.id.clone()]);
        assert_eq!(docs.active_id(), first, "create does not activate");
        docs.activate(&second.id).unwrap();
        assert_eq!(docs.active().id, second.id);
        assert!(docs.activate("nope").is_err());

        docs.close(&second.id).unwrap();
        assert_eq!(docs.active().id, first, "closing the active document activates another");
        assert!(docs.get(&second.id).is_err());
    }

    /// The UI's scratch documents (import previews, library insert, error explanations) are never
    /// activated: they are not re-attached as tabs, never become active by fallback and never
    /// ask to be saved.
    #[test]
    fn scratch_documents_stay_out_of_the_tabs() {
        let docs = Documents::new();
        let first = docs.active_id();
        let scratch = docs.create();
        let tab = docs.create();
        docs.activate(&tab.id).unwrap();
        assert_eq!(docs.tab_ids(), vec![first.clone(), tab.id.clone()]);
        assert_eq!(docs.ids().len(), 3);
        let list = crate::engine_cmds::document_list_of(&docs);
        assert_eq!(list.documents, vec![first.clone(), tab.id.clone()]);
        assert_eq!(list.active, tab.id);
        // A dirty scratch document never blocks closing the window.
        scratch.dirty.store(true, Ordering::Relaxed);
        assert!(!docs.any_dirty());
        tab.dirty.store(true, Ordering::Relaxed);
        assert!(docs.any_dirty());
        // Closing the active tab falls back to a tab, not to the (earlier) scratch document.
        docs.close(&first).unwrap();
        let third = docs.create();
        docs.activate(&third.id).unwrap();
        docs.close(&third.id).unwrap();
        assert_eq!(docs.active().id, tab.id);
        assert_eq!(crate::engine_cmds::document_list_of(&docs).documents, vec![tab.id.clone()]);
    }

    #[test]
    fn user_charts_reach_new_documents() {
        let docs = Documents::new();
        let chart = ThreadChart {
            id: "user-a".into(),
            name: "A".into(),
            threads: vec![kasnak_core::Thread::default()],
        };
        docs.set_user_charts(vec![chart]);
        let d = docs.create();
        let s = d.session.lock().unwrap();
        assert_eq!(s.engine.user_charts().len(), 1);
        assert_eq!(docs.user_charts()[0].id, "user-a");
    }

    #[test]
    fn documents_are_independent() {
        let docs = Documents::new();
        let a = docs.active();
        let b = docs.create();
        {
            let mut s = a.session.lock().unwrap();
            let meta = kasnak_core::DesignMeta { name: "A".into(), ..s.engine.design().meta.clone() };
            s.engine.apply(kasnak_core::Command::SetMeta { meta }).unwrap();
            a.dirty.store(s.is_dirty(), Ordering::Relaxed);
        }
        // Another document's lock is free while `a` is held.
        let _held = a.session.lock().unwrap();
        let s = b.session.try_lock().expect("documents lock independently");
        assert_ne!(s.engine.design().meta.name, "A", "edits stay in their own document");
        assert!(docs.any_dirty());
    }
}
