//! Host services (`HostApi`): file I/O by path, settings, autosave + crash recovery, URLs.
//!
//! Dialogs run in the webview (`@tauri-apps/plugin-dialog`); these commands only read and
//! write the paths the user picked.
//!
//! ## Autosave and crash recovery
//! Each running instance owns a *session* in `<app data>/sessions/`: an exclusively locked
//! marker file `<id>.lock` plus its autosave `<id>.kas` / `<id>.json`. On a clean exit the
//! instance deletes its marker and autosave. At startup every marker that can be locked
//! belongs to a dead (crashed) instance: its autosave is moved to `<app data>/recovery/`
//! and offered once by `take_recovery`. Several instances can run at the same time without
//! stealing each other's autosaves.

use crate::framing::{base_name, frame, now_rfc3339, percent_decode};
use crate::session::{CmdResult, blocking};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use tauri::ipc::{InvokeBody, Request, Response};
use tauri::{AppHandle, Manager};

/// Largest file `read_file` accepts (embroidery and image files are far smaller).
const MAX_READ_BYTES: u64 = 512 * 1024 * 1024;
/// Header carrying a percent-encoded file name or path.
pub const NAME_HEADER: &str = "x-kasnak-name";
/// Header carrying a percent-encoded JSON value (options).
pub const OPTIONS_HEADER: &str = "x-kasnak-options";

/// Paths and the live session marker of this instance.
pub struct HostState {
    config_dir: PathBuf,
    sessions_dir: PathBuf,
    recovery_dir: PathBuf,
    session_id: String,
    /// Exclusively locked while the app runs; the lock vanishes with the process.
    marker: Mutex<Option<File>>,
    /// Serialises read-modify-write of `settings.json`.
    settings_lock: Mutex<()>,
    /// File the app was launched with; handed out once by `startup_file`.
    startup: Mutex<Option<PathBuf>>,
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
        collect_crashed_sessions(&sessions_dir, &recovery_dir);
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
            sessions_dir,
            recovery_dir,
            session_id,
            marker: Mutex::new(marker),
            settings_lock: Mutex::new(()),
            startup: Mutex::new(startup_file_arg(std::env::args_os().skip(1))),
        })
    }

    fn autosave_paths(&self) -> (PathBuf, PathBuf) {
        let base = self.sessions_dir.join(&self.session_id);
        (base.with_extension("kas"), base.with_extension("json"))
    }

    /// Clean exit: release and delete the marker and this session's autosave.
    pub fn clean_exit(&self) {
        let (kas, meta) = self.autosave_paths();
        let _ = fs::remove_file(kas);
        let _ = fs::remove_file(meta);
        if let Some(f) = self.marker.lock().unwrap_or_else(PoisonError::into_inner).take() {
            let _ = f.unlock();
            drop(f);
        }
        let _ = fs::remove_file(self.sessions_dir.join(format!("{}.lock", self.session_id)));
    }

    pub fn config_dir(&self) -> &Path {
        &self.config_dir
    }
}

/// First argument that names an existing file (file associations pass the document path as
/// an argument on Windows and Linux); options starting with `-` are ignored.
pub fn startup_file_arg(args: impl IntoIterator<Item = std::ffi::OsString>) -> Option<PathBuf> {
    args.into_iter().map(PathBuf::from).find(|p| !p.to_string_lossy().starts_with('-') && p.is_file())
}

/// Move autosaves of instances that did not exit cleanly into the recovery folder.
fn collect_crashed_sessions(sessions_dir: &Path, recovery_dir: &Path) {
    let Ok(entries) = fs::read_dir(sessions_dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("lock") {
            continue;
        }
        let Ok(file) = OpenOptions::new().write(true).open(&path) else { continue };
        if file.try_lock().is_err() {
            continue; // another instance is alive
        }
        let _ = file.unlock();
        drop(file);
        let kas = path.with_extension("kas");
        let meta = path.with_extension("json");
        if kas.is_file()
            && let Some(stem) = path.file_stem()
        {
            let target = recovery_dir.join(stem);
            let _ = fs::rename(&kas, target.with_extension("kas"));
            let _ = fs::rename(&meta, target.with_extension("json"));
        }
        let _ = fs::remove_file(&kas);
        let _ = fs::remove_file(&meta);
        let _ = fs::remove_file(&path);
    }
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

fn header(request: &Request<'_>, name: &str) -> CmdResult<String> {
    let raw = request
        .headers()
        .get(name)
        .ok_or_else(|| format!("missing request header {name}"))?
        .to_str()
        .map_err(|_| format!("request header {name} is not ASCII"))?;
    percent_decode(raw)
}

/// Raw request body bytes (copied, so the work can move to a blocking thread).
pub fn raw_body(request: &Request<'_>) -> CmdResult<Vec<u8>> {
    match request.body() {
        InvokeBody::Raw(bytes) => Ok(bytes.clone()),
        InvokeBody::Json(_) => Err("expected a binary request body".into()),
    }
}

/// Decoded `x-kasnak-name` header.
pub fn name_header(request: &Request<'_>) -> CmdResult<String> {
    header(request, NAME_HEADER)
}

/// Decoded `x-kasnak-options` header (JSON); `{}` when absent.
pub fn options_header(request: &Request<'_>) -> CmdResult<Value> {
    if request.headers().get(OPTIONS_HEADER).is_none() {
        return Ok(Value::Object(Map::new()));
    }
    let text = header(request, OPTIONS_HEADER)?;
    serde_json::from_str(&text).map_err(|e| format!("bad options: {e}"))
}

fn absolute_path(path: &str) -> CmdResult<PathBuf> {
    let p = PathBuf::from(path);
    if path.trim().is_empty() || !p.is_absolute() {
        return Err(format!("not an absolute path: {path}"));
    }
    Ok(p)
}

// ----- commands --------------------------------------------------------------------------

/// Read a file chosen in an open dialog.
#[tauri::command]
pub async fn read_file(path: String) -> CmdResult<Response> {
    blocking("read_file", move || {
        let p = absolute_path(&path)?;
        let meta = fs::metadata(&p).map_err(|e| format!("cannot open {}: {e}", base_name(&path)))?;
        if !meta.is_file() {
            return Err(format!("{} is not a file", base_name(&path)));
        }
        if meta.len() > MAX_READ_BYTES {
            return Err(format!("{} is too large ({} MB)", base_name(&path), meta.len() / 1_048_576));
        }
        let bytes = fs::read(&p).map_err(|e| format!("cannot read {}: {e}", base_name(&path)))?;
        Ok(Response::new(bytes))
    })
    .await
}

/// Write the raw request body to the path in the `x-kasnak-name` header.
#[tauri::command]
pub async fn write_file(request: Request<'_>) -> CmdResult<()> {
    let path = name_header(&request)?;
    let bytes = raw_body(&request)?;
    blocking("write_file", move || {
        let p = absolute_path(&path)?;
        write_atomic(&p, &bytes).map_err(|e| format!("cannot save {}: {e}", base_name(&path)))
    })
    .await
}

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

/// One persistent setting (`null` when unset).
#[tauri::command]
pub async fn load_setting(app: AppHandle, key: String) -> CmdResult<Option<Value>> {
    check_key(&key)?;
    blocking("load_setting", move || {
        let host = app.state::<HostState>();
        let _guard = host.settings_lock.lock().unwrap_or_else(PoisonError::into_inner);
        Ok(read_settings(&settings_path(&host)).remove(&key))
    })
    .await
}

/// Store one persistent setting (`null` removes it).
#[tauri::command]
pub async fn save_setting(app: AppHandle, key: String, value: Value) -> CmdResult<()> {
    check_key(&key)?;
    blocking("save_setting", move || {
        let host = app.state::<HostState>();
        let _guard = host.settings_lock.lock().unwrap_or_else(PoisonError::into_inner);
        let path = settings_path(&host);
        let mut all = read_settings(&path);
        if value.is_null() {
            all.remove(&key);
        } else {
            all.insert(key, value);
        }
        let text = serde_json::to_vec_pretty(&Value::Object(all)).map_err(|e| e.to_string())?;
        write_atomic(&path, &text).map_err(|e| format!("cannot save settings: {e}"))
    })
    .await
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AutosaveMeta {
    saved_at: String,
    name: String,
}

/// Store an autosave snapshot (`.kas` body; design name in `x-kasnak-name`).
#[tauri::command]
pub async fn autosave(app: AppHandle, request: Request<'_>) -> CmdResult<()> {
    let name = name_header(&request).unwrap_or_default();
    let bytes = raw_body(&request)?;
    blocking("autosave", move || {
        let host = app.state::<HostState>();
        let (kas, meta) = host.autosave_paths();
        write_atomic(&kas, &bytes).map_err(|e| format!("autosave failed: {e}"))?;
        let m = AutosaveMeta { saved_at: now_rfc3339(), name };
        let json = serde_json::to_vec(&m).map_err(|e| e.to_string())?;
        write_atomic(&meta, &json).map_err(|e| format!("autosave failed: {e}"))
    })
    .await
}

/// Newest autosave left by a crashed session, as a frame (`{savedAt, name}` + `.kas` bytes);
/// an empty response when there is none.
#[tauri::command]
pub async fn take_recovery(app: AppHandle) -> CmdResult<Response> {
    blocking("take_recovery", move || {
        let host = app.state::<HostState>();
        let mut best: Option<(AutosaveMeta, PathBuf)> = None;
        if let Ok(entries) = fs::read_dir(&host.recovery_dir) {
            for entry in entries.flatten() {
                let kas = entry.path();
                if kas.extension().and_then(|e| e.to_str()) != Some("kas") {
                    continue;
                }
                let meta = fs::read(kas.with_extension("json"))
                    .ok()
                    .and_then(|b| serde_json::from_slice::<AutosaveMeta>(&b).ok())
                    .unwrap_or_else(|| AutosaveMeta { saved_at: String::new(), name: String::new() });
                if best.as_ref().is_none_or(|(m, _)| meta.saved_at > m.saved_at) {
                    best = Some((meta, kas));
                }
            }
        }
        let Some((meta, kas)) = best else { return Ok(Response::new(Vec::new())) };
        let bytes = fs::read(&kas).map_err(|e| format!("cannot read recovery file: {e}"))?;
        Ok(Response::new(frame(&meta, &bytes)?))
    })
    .await
}

/// Forget recovery snapshots and this session's autosave.
#[tauri::command]
pub async fn clear_recovery(app: AppHandle) -> CmdResult<()> {
    blocking("clear_recovery", move || {
        let host = app.state::<HostState>();
        if let Ok(entries) = fs::read_dir(&host.recovery_dir) {
            for entry in entries.flatten() {
                let _ = fs::remove_file(entry.path());
            }
        }
        let (kas, meta) = host.autosave_paths();
        let _ = fs::remove_file(kas);
        let _ = fs::remove_file(meta);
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
        let shown = path.display().to_string();
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let size = fs::metadata(&path).map_err(|e| format!("cannot open {name}: {e}"))?.len();
        if size > MAX_READ_BYTES {
            return Err(format!("{name} is too large ({} MB)", size / 1_048_576));
        }
        let bytes = fs::read(&path).map_err(|e| format!("cannot read {name}: {e}"))?;
        frame(&StartupHeader { name, path: shown }, &bytes).map(Response::new)
    })
    .await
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

    fn temp_dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("kasnak-desktop-test-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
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
    fn crashed_session_autosave_moves_to_recovery() {
        let d = temp_dir("crash");
        let sessions = d.join("sessions");
        let recovery = d.join("recovery");
        fs::create_dir_all(&sessions).unwrap();
        fs::create_dir_all(&recovery).unwrap();
        // A dead session: marker not locked by anyone.
        fs::write(sessions.join("dead.lock"), b"").unwrap();
        fs::write(sessions.join("dead.kas"), b"kas").unwrap();
        fs::write(sessions.join("dead.json"), br#"{"savedAt":"2026-10-17T06:00:00Z","name":"Rose"}"#)
            .unwrap();
        // A live session: marker held by an open, locked handle.
        let live = OpenOptions::new()
            .create(true)
            .truncate(true)
            .write(true)
            .open(sessions.join("live.lock"))
            .unwrap();
        live.try_lock().unwrap();
        fs::write(sessions.join("live.kas"), b"live").unwrap();

        collect_crashed_sessions(&sessions, &recovery);

        assert_eq!(fs::read(recovery.join("dead.kas")).unwrap(), b"kas");
        assert!(recovery.join("dead.json").is_file());
        assert!(!sessions.join("dead.lock").exists());
        assert!(sessions.join("live.kas").is_file(), "live sessions are untouched");
        drop(live);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn startup_argument_is_the_first_existing_file() {
        let d = temp_dir("startup");
        let kas = d.join("gül.kas");
        fs::write(&kas, b"PK").unwrap();
        let args = |v: &[&std::path::Path]| v.iter().map(|p| p.as_os_str().to_owned()).collect::<Vec<_>>();
        let missing = d.join("missing.kas");
        let flag = std::path::Path::new("--flag");
        assert_eq!(startup_file_arg(args(&[flag, &missing, &kas])), Some(kas.clone()));
        assert_eq!(startup_file_arg(args(&[&d])), None, "directories are not documents");
        assert_eq!(startup_file_arg(Vec::new()), None);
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
