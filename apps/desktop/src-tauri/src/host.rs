//! Host services (`HostApi`): file I/O by path, settings, autosave + crash recovery, files
//! opened by the OS while the app runs, URLs.
//!
//! Dialogs run in the webview (`@tauri-apps/plugin-dialog`); these commands only read and
//! write the paths the user picked.
//!
//! ## Autosave and crash recovery (one autosave per open document, PLAN.md D-39)
//! Each running instance owns a *session* in `<app data>/sessions/`: an exclusively locked
//! marker file `<sid>.lock` plus a folder `<sid>/` holding one autosave per document,
//! `<docKey>.kas` + `<docKey>.json` (`{savedAt, name, docKey}`; `docKey` = the document id,
//! `default` when the UI passes none). A clean exit deletes the marker and the folder. At
//! startup every marker that can be locked belongs to a dead (crashed) instance: its autosaves
//! move to `<app data>/recovery/` and are offered by `take_recovery` / `take_recoveries` until
//! `clear_recovery(docKey)`. Several instances can run at the same time without stealing each
//! other's autosaves.
//!
//! ## Files opened while the app runs
//! A second launch (single-instance plugin) or a macOS open-document event queues paths with
//! [`queue_open_files`], which emits `kasnak://open-files`; the page then collects them with
//! `take_open_files` (also once when it subscribes, for files that arrived earlier).

use crate::framing::{frame, now_rfc3339, percent_decode};
use crate::session::{CmdResult, blocking};
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use tauri::ipc::{InvokeBody, Request, Response};
use tauri::{AppHandle, Emitter, Manager};

/// Largest file `read_file` accepts (embroidery and image files are far smaller).
pub const MAX_READ_BYTES: u64 = 512 * 1024 * 1024;
/// Header carrying a percent-encoded file name or path.
pub const NAME_HEADER: &str = "x-kasnak-name";
/// Header carrying a percent-encoded JSON value (options).
pub const OPTIONS_HEADER: &str = "x-kasnak-options";
/// Header carrying a document id (raw-body requests) or an autosave `docKey`.
pub const DOC_HEADER: &str = "x-kasnak-doc";
/// Event telling the page that files are waiting in `take_open_files`.
pub const OPEN_FILES_EVENT: &str = "kasnak://open-files";
/// Autosave key used when the UI passes none (single-document UIs).
pub const DEFAULT_DOC_KEY: &str = "default";

/// Paths and the live session marker of this instance.
pub struct HostState {
    config_dir: PathBuf,
    store: AutosaveStore,
    /// Exclusively locked while the app runs; the lock vanishes with the process.
    marker: Mutex<Option<File>>,
    /// Serialises read-modify-write of `settings.json`.
    settings_lock: Mutex<()>,
    /// File the app was launched with; handed out once by `startup_file`.
    startup: Mutex<Option<PathBuf>>,
    /// Files the OS asked the running app to open, waiting for the page.
    open_queue: Mutex<Vec<PathBuf>>,
    /// The previous run did not exit cleanly (a session marker was left behind; crash notice, MA-15).
    pub unclean_exit: bool,
}

impl HostState {
    /// Create directories, register this instance and collect autosaves of crashed instances.
    pub fn init(app: &AppHandle) -> Result<Self, String> {
        let paths = app.path();
        let config_dir = paths.app_config_dir().map_err(|e| e.to_string())?;
        let data_dir = paths.app_data_dir().map_err(|e| e.to_string())?;
        let sessions_dir = data_dir.join("sessions");
        let recovery_dir = data_dir.join("recovery");
        for d in [&config_dir, &sessions_dir, &recovery_dir] {
            fs::create_dir_all(d).map_err(|e| format!("cannot create {}: {e}", d.display()))?;
        }
        let unclean_exit = collect_crashed_sessions(&sessions_dir, &recovery_dir);
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let session_id = format!("{}-{nanos:x}", std::process::id());
        let marker = OpenOptions::new()
            .create(true)
            .truncate(true)
            .write(true)
            .open(sessions_dir.join(format!("{session_id}.lock")))
            .ok()
            .filter(|f| f.try_lock().is_ok());
        Ok(HostState {
            config_dir,
            store: AutosaveStore { sessions_dir, recovery_dir, session_id },
            marker: Mutex::new(marker),
            settings_lock: Mutex::new(()),
            startup: Mutex::new(startup_file_arg(std::env::args_os().skip(1))),
            open_queue: Mutex::new(Vec::new()),
            unclean_exit,
        })
    }

    /// Clean exit: delete this session's autosaves, release and delete the marker.
    pub fn clean_exit(&self) {
        self.store.forget_all_own();
        if let Some(f) = self.marker.lock().unwrap_or_else(PoisonError::into_inner).take() {
            let _ = f.unlock();
            drop(f);
        }
        let _ = fs::remove_file(self.store.sessions_dir.join(format!("{}.lock", self.store.session_id)));
    }

    pub fn config_dir(&self) -> &Path {
        &self.config_dir
    }
}

/// First argument that names an existing file (file associations pass the document path as
/// an argument on Windows and Linux); options starting with `-` are ignored.
pub fn startup_file_arg(args: impl IntoIterator<Item = std::ffi::OsString>) -> Option<PathBuf> {
    file_args(args, None).into_iter().next()
}

/// Every argument that names an existing file; relative paths are resolved against `cwd`.
pub fn file_args(args: impl IntoIterator<Item = std::ffi::OsString>, cwd: Option<&Path>) -> Vec<PathBuf> {
    args.into_iter()
        .map(PathBuf::from)
        .filter(|p| !p.to_string_lossy().starts_with('-'))
        .map(|p| match cwd {
            Some(dir) if p.is_relative() => dir.join(p),
            _ => p,
        })
        .filter(|p| p.is_file())
        .collect()
}

/// Queue files the OS asked the running app to open, notify the page and bring the window up.
pub fn queue_open_files(app: &AppHandle, files: Vec<PathBuf>) {
    if files.is_empty() {
        return;
    }
    if let Some(host) = app.try_state::<HostState>() {
        host.open_queue.lock().unwrap_or_else(PoisonError::into_inner).extend(files);
    }
    let _ = app.emit(OPEN_FILES_EVENT, ());
    if let Some(w) = app.get_webview_window(crate::window::MAIN) {
        #[cfg(desktop)]
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

// ----- autosave storage ------------------------------------------------------------------

/// Metadata stored next to an autosave / recovery `.kas`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutosaveMeta {
    pub saved_at: String,
    pub name: String,
    #[serde(default)]
    pub doc_key: String,
}

/// File layout of autosaves and recovery snapshots (see the module docs).
pub struct AutosaveStore {
    sessions_dir: PathBuf,
    recovery_dir: PathBuf,
    session_id: String,
}

/// A `docKey` is used in file names: 1–64 ASCII letters, digits, `-` or `_`.
pub fn check_doc_key(key: &str) -> CmdResult<()> {
    let ok = !key.is_empty()
        && key.len() <= 64
        && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if ok { Ok(()) } else { Err(format!("invalid document key {key:?}")) }
}

impl AutosaveStore {
    fn own_dir(&self) -> PathBuf {
        self.sessions_dir.join(&self.session_id)
    }

    /// Write (replace) the autosave of `doc_key`.
    pub fn write(&self, doc_key: &str, name: &str, kas: &[u8]) -> CmdResult<()> {
        check_doc_key(doc_key)?;
        let dir = self.own_dir();
        fs::create_dir_all(&dir).map_err(|e| format!("autosave failed: {e}"))?;
        write_atomic(&dir.join(format!("{doc_key}.kas")), kas)
            .map_err(|e| format!("autosave failed: {e}"))?;
        let meta =
            AutosaveMeta { saved_at: now_rfc3339(), name: name.to_string(), doc_key: doc_key.to_string() };
        let json = serde_json::to_vec(&meta).map_err(|e| e.to_string())?;
        write_atomic(&dir.join(format!("{doc_key}.json")), &json).map_err(|e| format!("autosave failed: {e}"))
    }

    /// Delete this session's autosave of `doc_key`.
    pub fn forget(&self, doc_key: &str) {
        if check_doc_key(doc_key).is_err() {
            return;
        }
        let dir = self.own_dir();
        let _ = fs::remove_file(dir.join(format!("{doc_key}.kas")));
        let _ = fs::remove_file(dir.join(format!("{doc_key}.json")));
    }

    /// Delete every autosave of this session.
    pub fn forget_all_own(&self) {
        let _ = fs::remove_dir_all(self.own_dir());
    }

    /// Recovery snapshots, newest first.
    pub fn recoveries(&self) -> Vec<(AutosaveMeta, PathBuf)> {
        let mut out = Vec::new();
        let Ok(entries) = fs::read_dir(&self.recovery_dir) else { return out };
        for entry in entries.flatten() {
            let kas = entry.path();
            if kas.extension().and_then(|e| e.to_str()) != Some("kas") {
                continue;
            }
            let stem = kas.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            let mut meta = fs::read(kas.with_extension("json"))
                .ok()
                .and_then(|b| serde_json::from_slice::<AutosaveMeta>(&b).ok())
                .unwrap_or_else(|| AutosaveMeta {
                    saved_at: String::new(),
                    name: String::new(),
                    doc_key: String::new(),
                });
            if meta.doc_key.is_empty() {
                // Older layout: the file stem identifies the snapshot.
                meta.doc_key = stem.rsplit_once("--").map_or(stem.clone(), |(_, k)| k.to_string());
            }
            out.push((meta, kas));
        }
        out.sort_by(|a, b| b.0.saved_at.cmp(&a.0.saved_at));
        out
    }

    /// Forget recovery snapshots and this session's autosaves: of `doc_key`, or all of them.
    pub fn clear(&self, doc_key: Option<&str>) {
        match doc_key {
            None => {
                if let Ok(entries) = fs::read_dir(&self.recovery_dir) {
                    for entry in entries.flatten() {
                        let _ = fs::remove_file(entry.path());
                    }
                }
                self.forget_all_own();
            }
            Some(key) => {
                for (meta, kas) in self.recoveries() {
                    if meta.doc_key == key {
                        let _ = fs::remove_file(kas.with_extension("json"));
                        let _ = fs::remove_file(kas);
                    }
                }
                self.forget(key);
            }
        }
    }
}

/// Move autosaves of instances that did not exit cleanly into the recovery folder
/// (`<sid>--<docKey>.kas/.json`). True when there was one.
fn collect_crashed_sessions(sessions_dir: &Path, recovery_dir: &Path) -> bool {
    let mut found = false;
    let Ok(entries) = fs::read_dir(sessions_dir) else { return found };
    for entry in entries.flatten() {
        let lock = entry.path();
        if lock.extension().and_then(|e| e.to_str()) != Some("lock") {
            continue;
        }
        let Ok(file) = OpenOptions::new().write(true).open(&lock) else { continue };
        if file.try_lock().is_err() {
            continue; // another instance is alive
        }
        let _ = file.unlock();
        drop(file);
        found = true;
        let Some(sid) = lock.file_stem().map(|s| s.to_string_lossy().into_owned()) else { continue };
        let move_pair = |kas: &Path, doc_key: &str| {
            if kas.is_file() {
                let target = recovery_dir.join(format!("{sid}--{doc_key}"));
                let _ = fs::rename(kas, target.with_extension("kas"));
                let _ = fs::rename(kas.with_extension("json"), target.with_extension("json"));
            }
        };
        // Older single-autosave layout: <sid>.kas / <sid>.json.
        move_pair(&lock.with_extension("kas"), DEFAULT_DOC_KEY);
        let _ = fs::remove_file(lock.with_extension("kas"));
        let _ = fs::remove_file(lock.with_extension("json"));
        // Per-document layout: <sid>/<docKey>.kas.
        let dir = sessions_dir.join(&sid);
        if let Ok(docs) = fs::read_dir(&dir) {
            for doc in docs.flatten() {
                let kas = doc.path();
                if kas.extension().and_then(|e| e.to_str()) == Some("kas")
                    && let Some(key) = kas.file_stem().map(|s| s.to_string_lossy().into_owned())
                {
                    move_pair(&kas, &key);
                }
            }
        }
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_file(&lock);
    }
    found
}

/// Write `bytes` to `path` through a temporary sibling + rename, so a crash never leaves a
/// half-written file behind. Falls back to a direct write when the folder refuses temp files.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let file_name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let tmp = path.with_file_name(format!(".{file_name}.kasnak-tmp"));
    let attempt = (|| {
        let mut f = File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, path)
    })();
    match attempt {
        Ok(()) => Ok(()),
        Err(_) => {
            let _ = fs::remove_file(&tmp);
            fs::write(path, bytes)
        }
    }
}

// ----- request helpers -------------------------------------------------------------------

fn header(request: &Request<'_>, name: &str) -> CmdResult<String> {
    let raw = request
        .headers()
        .get(name)
        .ok_or_else(|| format!("missing request header {name}"))?
        .to_str()
        .map_err(|_| format!("request header {name} is not ASCII"))?;
    percent_decode(raw)
}

/// Raw request body bytes (copied, so the work can move to a blocking thread). Android's web view
/// cannot send raw bodies: `ipc.ts` sends `{ base64 }` there.
pub fn raw_body(request: &Request<'_>) -> CmdResult<Vec<u8>> {
    match request.body() {
        InvokeBody::Raw(bytes) => Ok(bytes.clone()),
        InvokeBody::Json(json) => json_bytes(json),
    }
}

fn json_bytes(json: &Value) -> CmdResult<Vec<u8>> {
    let text = json.get("base64").and_then(|v| v.as_str()).ok_or("expected a binary request body")?;
    base64::engine::general_purpose::STANDARD.decode(text).map_err(|e| format!("invalid request body: {e}"))
}

/// Decoded `x-kasnak-name` header.
pub fn name_header(request: &Request<'_>) -> CmdResult<String> {
    header(request, NAME_HEADER)
}

/// Decoded `x-kasnak-doc` header (document id).
pub fn doc_header(request: &Request<'_>) -> CmdResult<String> {
    header(request, DOC_HEADER)
}

/// Decoded `x-kasnak-options` header (JSON); `{}` when absent.
pub fn options_header(request: &Request<'_>) -> CmdResult<Value> {
    if request.headers().get(OPTIONS_HEADER).is_none() {
        return Ok(Value::Object(Map::new()));
    }
    let text = header(request, OPTIONS_HEADER)?;
    serde_json::from_str(&text).map_err(|e| format!("bad options: {e}"))
}

#[cfg(desktop)]
fn absolute_path(path: &str) -> CmdResult<PathBuf> {
    let p = PathBuf::from(path);
    if path.trim().is_empty() || !p.is_absolute() {
        return Err(format!("not an absolute path: {path}"));
    }
    Ok(p)
}

/// Read a whole file with the size limit used by `read_file`.
fn read_limited(path: &Path) -> CmdResult<Vec<u8>> {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let meta = fs::metadata(path).map_err(|e| format!("cannot open {name}: {e}"))?;
    if !meta.is_file() {
        return Err(format!("{name} is not a file"));
    }
    if meta.len() > MAX_READ_BYTES {
        return Err(format!("{name} is too large ({} MB)", meta.len() / 1_048_576));
    }
    fs::read(path).map_err(|e| format!("cannot read {name}: {e}"))
}

// ----- settings --------------------------------------------------------------------------

fn settings_path(host: &HostState) -> PathBuf {
    host.config_dir().join("settings.json")
}

fn read_settings(path: &Path) -> Map<String, Value> {
    fs::read(path)
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .and_then(|v| match v {
            Value::Object(m) => Some(m),
            _ => None,
        })
        .unwrap_or_default()
}

fn check_key(key: &str) -> CmdResult<()> {
    if key.is_empty() || key.len() > 128 {
        return Err("setting keys must be 1–128 characters".into());
    }
    Ok(())
}

/// Read one setting (blocking; for Rust-side users such as MCP).
pub fn setting(app: &AppHandle, key: &str) -> Option<Value> {
    let host = app.state::<HostState>();
    let _guard = host.settings_lock.lock().unwrap_or_else(PoisonError::into_inner);
    read_settings(&settings_path(&host)).remove(key)
}

/// Store one setting (`null` removes it; blocking).
pub fn set_setting(app: &AppHandle, key: &str, value: Value) -> CmdResult<()> {
    check_key(key)?;
    let host = app.state::<HostState>();
    let _guard = host.settings_lock.lock().unwrap_or_else(PoisonError::into_inner);
    let path = settings_path(&host);
    let mut all = read_settings(&path);
    if value.is_null() {
        all.remove(key);
    } else {
        all.insert(key.to_string(), value);
    }
    let text = serde_json::to_vec_pretty(&Value::Object(all)).map_err(|e| e.to_string())?;
    write_atomic(&path, &text).map_err(|e| format!("cannot save settings: {e}"))
}

/// Delete this session's autosave of a closed document.
pub fn forget_autosave(app: &AppHandle, doc_key: &str) {
    if let Some(host) = app.try_state::<HostState>() {
        host.store.forget(doc_key);
    }
}

// ----- commands --------------------------------------------------------------------------

/// Read a file chosen in an open dialog.
#[tauri::command]
pub async fn read_file(app: AppHandle, path: String) -> CmdResult<Response> {
    #[cfg(mobile)]
    return blocking("read_file", move || Ok(Response::new(crate::mobile::read(&app, &path)?))).await;
    #[cfg(desktop)]
    blocking("read_file", move || {
        let p = absolute_path(&path)?;
        let bytes = read_limited(&p)?;
        // D-73: designs the user opens show in the library's recent list.
        crate::library::note_recent(&app, &p);
        Ok(Response::new(bytes))
    })
    .await
}

/// Write the raw request body to the path in the `x-kasnak-name` header (`host.saveFile` after
/// its dialog, and `HostApi.writeFile` for paths the user chose earlier: files next to an
/// export, a folder on a USB stick). Missing parent folders are created.
#[tauri::command]
pub async fn write_file(app: AppHandle, request: Request<'_>) -> CmdResult<()> {
    let path = name_header(&request)?;
    let bytes = raw_body(&request)?;
    #[cfg(mobile)]
    return blocking("write_file", move || crate::mobile::write(&app, &path, &bytes)).await;
    #[cfg(desktop)]
    blocking("write_file", move || {
        let p = absolute_path(&path)?;
        if p.file_name().is_none() {
            return Err(format!("not a file path: {path}"));
        }
        if let Some(dir) = p.parent()
            && !dir.exists()
        {
            fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
        }
        write_atomic(&p, &bytes)
            .map_err(|e| format!("cannot save {}: {e}", crate::framing::base_name(&path)))?;
        // D-73: saved designs show in the library's recent list (exports are not designs here).
        if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("kas")) {
            crate::library::note_recent(&app, &p);
        }
        Ok(())
    })
    .await
}

/// Like `write_file`, but never replaces a file (`HostApi.writeNewFile`: an export of several
/// formats into a chosen folder): `rose.pes` exists → `rose (2).pes`. Returns the path written.
#[cfg(desktop)]
#[tauri::command]
pub async fn write_new_file(request: Request<'_>) -> CmdResult<String> {
    let path = name_header(&request)?;
    let bytes = raw_body(&request)?;
    blocking("write_new_file", move || Ok(write_new(&absolute_path(&path)?, &bytes)?.display().to_string()))
        .await
}

/// Write `bytes` at `path`, or at the first free `stem (n).ext` beside it.
#[cfg(desktop)]
fn write_new(path: &Path, bytes: &[u8]) -> CmdResult<PathBuf> {
    let (Some(dir), Some(stem), Some(ext)) =
        (path.parent(), path.file_stem().and_then(|s| s.to_str()), path.extension().and_then(|e| e.to_str()))
    else {
        return Err(format!("not a file path: {}", path.display()));
    };
    fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let p = crate::library::free_path(dir, stem, ext);
    write_atomic(&p, bytes).map_err(|e| format!("cannot save {}: {e}", p.display()))?;
    Ok(p)
}

/// One persistent setting (`null` when unset).
#[tauri::command]
pub async fn load_setting(app: AppHandle, key: String) -> CmdResult<Option<Value>> {
    check_key(&key)?;
    blocking("load_setting", move || Ok(setting(&app, &key))).await
}

/// Store one persistent setting (`null` removes it).
#[tauri::command]
pub async fn save_setting(app: AppHandle, key: String, value: Value) -> CmdResult<()> {
    check_key(&key)?;
    blocking("save_setting", move || set_setting(&app, &key, value)).await
}

/// Store an autosave snapshot: `.kas` body, design name in `x-kasnak-name`, optional
/// `docKey` in `x-kasnak-doc` (one autosave per document).
#[tauri::command]
pub async fn autosave(app: AppHandle, request: Request<'_>) -> CmdResult<()> {
    let name = name_header(&request).unwrap_or_default();
    let doc_key = if request.headers().get(DOC_HEADER).is_some() {
        doc_header(&request)?
    } else {
        DEFAULT_DOC_KEY.to_string()
    };
    let bytes = raw_body(&request)?;
    blocking("autosave", move || app.state::<HostState>().store.write(&doc_key, &name, &bytes)).await
}

/// Newest autosave left by a crashed session, as a frame (`{savedAt, name, docKey}` + `.kas`
/// bytes); an empty response when there is none.
#[tauri::command]
pub async fn take_recovery(app: AppHandle) -> CmdResult<Response> {
    blocking("take_recovery", move || {
        let Some((meta, kas)) = app.state::<HostState>().store.recoveries().into_iter().next() else {
            return Ok(Response::new(Vec::new()));
        };
        let bytes = fs::read(&kas).map_err(|e| format!("cannot read recovery file: {e}"))?;
        Ok(Response::new(frame(&meta, &bytes)?))
    })
    .await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RecoveryItem {
    #[serde(flatten)]
    meta: AutosaveMeta,
    offset: usize,
    length: usize,
}

/// Every autosave left by crashed sessions (newest first): a frame
/// `{items: [{savedAt, name, docKey, offset, length}]}` whose payload is the concatenated `.kas`
/// files (`offset`/`length` relative to the payload start).
#[tauri::command]
pub async fn take_recoveries(app: AppHandle) -> CmdResult<Response> {
    blocking("take_recoveries", move || {
        let mut items = Vec::new();
        let mut payload = Vec::new();
        for (meta, kas) in app.state::<HostState>().store.recoveries() {
            let Ok(bytes) = fs::read(&kas) else { continue };
            items.push(RecoveryItem { meta, offset: payload.len(), length: bytes.len() });
            payload.extend_from_slice(&bytes);
        }
        Ok(Response::new(frame(&serde_json::json!({ "items": items }), &payload)?))
    })
    .await
}

/// Forget recovery snapshots and this session's autosaves of `docKey` (all when omitted).
#[tauri::command]
pub async fn clear_recovery(app: AppHandle, doc_key: Option<String>) -> CmdResult<()> {
    if let Some(k) = &doc_key {
        check_doc_key(k)?;
    }
    blocking("clear_recovery", move || {
        app.state::<HostState>().store.clear(doc_key.as_deref());
        Ok(())
    })
    .await
}

#[derive(Debug, Clone, Serialize)]
struct StartupHeader {
    name: String,
    path: String,
}

/// The file the app was launched with (`HostApi.startupFile`), handed out **once**: a frame
/// `{name, path}` + file bytes, then an empty response. The UI opens it through its normal
/// open path, so name and path are kept for Save.
#[tauri::command]
pub async fn startup_file(app: AppHandle) -> CmdResult<Response> {
    let path = app.state::<HostState>().startup.lock().unwrap_or_else(PoisonError::into_inner).take();
    let Some(path) = path else { return Ok(Response::new(Vec::new())) };
    blocking("startup_file", move || {
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let bytes = read_limited(&path)?;
        frame(&StartupHeader { name, path: path.display().to_string() }, &bytes).map(Response::new)
    })
    .await
}

/// Paths of files the OS asked the running app to open since the last call
/// (`HostApi.onOpenFiles`); the page reads them with `read_file`.
#[tauri::command]
pub async fn take_open_files(app: AppHandle) -> CmdResult<Vec<String>> {
    let files = std::mem::take(
        &mut *app.state::<HostState>().open_queue.lock().unwrap_or_else(PoisonError::into_inner),
    );
    Ok(files.into_iter().map(|p| p.display().to_string()).collect())
}

/// Open an external `http(s)` or `mailto` URL in the system browser / mail client.
#[tauri::command]
pub async fn open_url(app: AppHandle, url: String) -> CmdResult<()> {
    use tauri_plugin_opener::OpenerExt;
    let lower = url.to_ascii_lowercase();
    if !(lower.starts_with("https://") || lower.starts_with("http://") || lower.starts_with("mailto:")) {
        return Err(format!("refusing to open {url}: only http(s) and mailto links are allowed"));
    }
    app.opener().open_url(url, None::<&str>).map_err(|e| format!("cannot open link: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes_from_androids_web_view() {
        assert_eq!(json_bytes(&serde_json::json!({ "base64": "UEsA/w==" })).unwrap(), [0x50, 0x4b, 0, 0xff]);
        assert!(json_bytes(&serde_json::json!({ "base64": "not base64" })).is_err());
        assert!(json_bytes(&serde_json::json!({ "path": "x" })).is_err());
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("kasnak-desktop-test-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn store(d: &Path, sid: &str) -> AutosaveStore {
        let s = AutosaveStore {
            sessions_dir: d.join("sessions"),
            recovery_dir: d.join("recovery"),
            session_id: sid.into(),
        };
        fs::create_dir_all(&s.sessions_dir).unwrap();
        fs::create_dir_all(&s.recovery_dir).unwrap();
        s
    }

    #[test]
    fn atomic_write_replaces_existing_file() {
        let d = temp_dir("atomic");
        let p = d.join("a.kas");
        write_atomic(&p, b"one").unwrap();
        write_atomic(&p, b"two").unwrap();
        assert_eq!(fs::read(&p).unwrap(), b"two");
        assert_eq!(fs::read_dir(&d).unwrap().count(), 1, "no temp files left behind");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn write_new_keeps_existing_files() {
        let d = temp_dir("write-new");
        let p = d.join("out").join("rose.pes");
        assert_eq!(write_new(&p, b"one").unwrap(), p);
        assert_eq!(write_new(&p, b"two").unwrap(), d.join("out").join("rose (2).pes"));
        assert_eq!(fs::read(&p).unwrap(), b"one");
        assert!(write_new(&d.join("noext"), b"x").is_err());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn per_document_autosaves_survive_a_crash_and_clear_by_key() {
        let d = temp_dir("crash");
        let dead = store(&d, "dead");
        dead.write("doc-a", "Rose", b"kas-a").unwrap();
        dead.write("doc-b", "Tulip", b"kas-b").unwrap();
        fs::write(dead.sessions_dir.join("dead.lock"), b"").unwrap(); // unlocked = crashed
        // Older single-autosave layout of another crashed session.
        fs::write(dead.sessions_dir.join("old.lock"), b"").unwrap();
        fs::write(dead.sessions_dir.join("old.kas"), b"kas-old").unwrap();
        fs::write(dead.sessions_dir.join("old.json"), br#"{"savedAt":"2026-01-01T00:00:00Z","name":"Old"}"#)
            .unwrap();
        // A live session: marker held by an open, locked handle.
        let live = store(&d, "live");
        live.write("doc-c", "Live", b"kas-c").unwrap();
        let lock = OpenOptions::new()
            .create(true)
            .truncate(true)
            .write(true)
            .open(live.sessions_dir.join("live.lock"))
            .unwrap();
        lock.try_lock().unwrap();

        assert!(collect_crashed_sessions(&live.sessions_dir, &live.recovery_dir), "dead sessions found");
        assert!(
            !collect_crashed_sessions(&live.sessions_dir, &live.recovery_dir),
            "only once; live ones do not count"
        );

        let rec = live.recoveries();
        let keys: Vec<&str> = rec.iter().map(|(m, _)| m.doc_key.as_str()).collect();
        assert_eq!(rec.len(), 3, "{keys:?}");
        assert!(keys.contains(&"doc-a") && keys.contains(&"doc-b") && keys.contains(&DEFAULT_DOC_KEY));
        assert!(live.own_dir().join("doc-c.kas").is_file(), "live sessions are untouched");
        assert!(!dead.own_dir().exists());

        live.clear(Some("doc-a"));
        let keys: Vec<String> = live.recoveries().into_iter().map(|(m, _)| m.doc_key).collect();
        assert!(!keys.contains(&"doc-a".to_string()) && keys.len() == 2);
        live.clear(Some("doc-c"));
        assert!(!live.own_dir().join("doc-c.kas").exists(), "own autosave of the key goes too");
        live.clear(None);
        assert!(live.recoveries().is_empty());
        drop(lock);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn doc_keys_are_file_name_safe() {
        assert!(check_doc_key("1b4e28ba-2fa1-11d2-883f-0016d3cca427").is_ok());
        assert!(check_doc_key(DEFAULT_DOC_KEY).is_ok());
        for bad in ["", "../x", "a/b", "a b", &"x".repeat(65)] {
            assert!(check_doc_key(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn startup_and_forwarded_file_arguments() {
        let d = temp_dir("startup");
        let kas = d.join("gül.kas");
        fs::write(&kas, b"PK").unwrap();
        let args = |v: &[&std::path::Path]| v.iter().map(|p| p.as_os_str().to_owned()).collect::<Vec<_>>();
        let missing = d.join("missing.kas");
        let flag = std::path::Path::new("--flag");
        assert_eq!(startup_file_arg(args(&[flag, &missing, &kas])), Some(kas.clone()));
        assert_eq!(startup_file_arg(args(&[&d])), None, "directories are not documents");
        assert_eq!(startup_file_arg(Vec::new()), None);
        // Second launch: relative paths resolve against the caller's working directory.
        let relative = std::path::Path::new("gül.kas");
        assert_eq!(file_args(args(&[relative]), Some(&d)), vec![kas.clone()]);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn settings_file_tolerates_garbage() {
        let d = temp_dir("settings");
        let p = d.join("settings.json");
        fs::write(&p, b"not json").unwrap();
        assert!(read_settings(&p).is_empty());
        fs::write(&p, br#"{"theme":"dark"}"#).unwrap();
        assert_eq!(read_settings(&p)["theme"], "dark");
        let _ = fs::remove_dir_all(&d);
    }
}
