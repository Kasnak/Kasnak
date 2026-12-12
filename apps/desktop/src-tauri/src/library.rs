//! Desktop host services of wave K3 (D-52): the design library (`HostApi.library`, LB-01…LB-05),
//! removable drives for "Save to USB stick" (MC-05), revealing files (OU-14) and picking
//! folders.
//!
//! ## Safety: only what the user chose
//! - Watched folders are added only through the native folder dialog shown here
//!   ([`library_add_folder`]); the list is kept in `settings.json` (`host.libraryFolders`).
//!   Removing a folder only forgets it.
//! - Scanning, thumbnails, opening, batch conversion and contact sheets read only files inside
//!   watched folders ([`LibraryRoots::check`]); nothing in a watched folder is ever changed.
//! - Batch conversion writes next to each original or into the folder the user gave, and
//!   **never overwrites** an existing file: `rose.dst` exists → `rose (2).dst` ([`free_path`]).
//! - Scans skip hidden folders and symbolic links, stop at depth 32 and 200,000 files, and
//!   read at most 64 MB per file.
//!
//! ## Progress
//! `library_scan` and `library_convert` take a `task` id and emit `kasnak://progress`
//! (`{ task, done, total }`, at most every 100 ms plus the final count).

use crate::framing::{base_name, frame, rfc3339_utc};
use crate::host::{set_setting, setting};
use crate::session::{CmdResult, Documents, blocking};
use kasnak_core::{CmdKind, MachineProfile, StitchPattern, Thread};
use kasnak_engine::{Engine, Format, MachineImportOptions, RenderOptions, ThreadChart};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant, UNIX_EPOCH};
use tauri::ipc::Response;
use tauri::{AppHandle, Emitter, Manager};

/// Settings key of the watched folders (JSON array of paths, as the dialog returned them).
pub const FOLDERS_SETTING: &str = "host.libraryFolders";

/// Settings key of the recent designs (D-73): designs opened or saved here, newest first. Kept by
/// this side only (read_file / write_file / library_open), never taken from the page.
pub const RECENT_SETTING: &str = "library.recent";
const MAX_RECENT: usize = 30;
/// Event carrying `{ task, done, total }` of a scan or conversion.
pub const PROGRESS_EVENT: &str = "kasnak://progress";
/// Largest number of files one scan lists.
pub const MAX_LIBRARY_FILES: usize = 200_000;
/// Deepest folder level a scan enters.
pub const MAX_DEPTH: usize = 32;
/// Largest design file the library reads (bigger files are listed with an error).
pub const MAX_DESIGN_BYTES: u64 = 64 * 1024 * 1024;
/// Most designs on one contact sheet.
pub const MAX_CONTACT_SHEET: usize = 2_000;
/// Thumbnail size range (px).
pub const THUMBNAIL_PX: (u32, u32) = (32, 1024);

/// `LibraryEntry` of `@kasnak/engine-api`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LibraryEntry {
    pub path: String,
    pub name: String,
    /// Lower-case extension without dot.
    pub ext: String,
    pub size_bytes: u64,
    /// RFC 3339.
    pub modified: String,
    pub width_mm: Option<f64>,
    pub height_mm: Option<f64>,
    pub stitch_count: Option<u64>,
    pub color_count: Option<u32>,
    pub threads: Vec<Thread>,
    pub machine: Option<String>,
    pub hoop: Option<String>,
    pub error: Option<String>,
}

/// `ConvertResult` of `@kasnak/engine-api`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConvertResult {
    pub path: String,
    pub output: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
struct Progress<'a> {
    task: &'a str,
    done: usize,
    total: usize,
}

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

// ----- files and folders -----------------------------------------------------------------

/// Lower-case extension of a file name ("" when none).
pub fn extension_of(name: &str) -> String {
    match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => ext.to_ascii_lowercase(),
        _ => String::new(),
    }
}

/// File name without its extension.
pub fn stem_of(name: &str) -> &str {
    match name.rsplit_once('.') {
        Some((stem, _)) if !stem.is_empty() => stem,
        _ => name,
    }
}

/// Is `name` a design the library lists: `.kas` or a machine format Kasnak reads (including
/// Barudan `.u00`…`.u99`)?
pub fn is_design_file(name: &str) -> bool {
    let ext = extension_of(name);
    ext == "kas"
        || Format::from_extension(&ext).is_some()
        || (ext.len() == 3 && ext.starts_with('u') && ext[1..].bytes().all(|b| b.is_ascii_digit()))
}

/// Every design file under `folder` (recursive; hidden folders, symbolic links and anything past
/// [`MAX_DEPTH`] / [`MAX_LIBRARY_FILES`] are skipped), sorted by path.
pub fn walk(folder: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![(folder.to_path_buf(), 0usize)];
    while let Some((dir, depth)) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            let Ok(kind) = entry.file_type() else { continue };
            let name = entry.file_name().to_string_lossy().into_owned();
            if kind.is_symlink() {
                continue;
            }
            if kind.is_dir() {
                if depth < MAX_DEPTH && !name.starts_with('.') && !name.starts_with('$') {
                    stack.push((entry.path(), depth + 1));
                }
            } else if kind.is_file() && is_design_file(&name) {
                out.push(entry.path());
                if out.len() >= MAX_LIBRARY_FILES {
                    out.sort();
                    return out;
                }
            }
        }
    }
    out.sort();
    out
}

/// A free output path in `dir`: `stem.ext`, else `stem (2).ext`, `stem (3).ext`, …
pub fn free_path(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    let first = dir.join(format!("{stem}.{ext}"));
    if !first.exists() {
        return first;
    }
    (2..10_000)
        .map(|n| dir.join(format!("{stem} ({n}).{ext}")))
        .find(|p| !p.exists())
        .unwrap_or_else(|| dir.join(format!("{stem} ({}).{ext}", std::process::id())))
}

fn read_design(path: &Path) -> CmdResult<Vec<u8>> {
    let meta = std::fs::metadata(path).map_err(|e| format!("cannot open the file: {e}"))?;
    if !meta.is_file() {
        return Err("not a file".into());
    }
    if meta.len() > MAX_DESIGN_BYTES {
        return Err(format!("the file is too large ({} MB)", meta.len() / 1_048_576));
    }
    std::fs::read(path).map_err(|e| format!("cannot read the file: {e}"))
}

/// Watched folders, canonicalised, for the "only inside watched folders" checks.
pub struct LibraryRoots {
    roots: Vec<PathBuf>,
    /// Single files allowed besides the folders: the recent designs (D-73).
    files: Vec<PathBuf>,
}

impl LibraryRoots {
    pub fn new(folders: &[String]) -> Self {
        LibraryRoots {
            roots: folders.iter().filter_map(|f| std::fs::canonicalize(f).ok()).collect(),
            files: Vec::new(),
        }
    }

    /// Also allow these files (the recent designs).
    pub fn with_files(mut self, files: &[String]) -> Self {
        self.files = files.iter().filter_map(|f| std::fs::canonicalize(f).ok()).collect();
        self
    }

    /// `path` (an existing file or folder) lies inside a watched folder.
    pub fn check(&self, path: &str) -> CmdResult<PathBuf> {
        let p = std::fs::canonicalize(path).map_err(|e| format!("cannot open {}: {e}", base_name(path)))?;
        if self.roots.iter().any(|r| p.starts_with(r)) || self.files.contains(&p) {
            Ok(PathBuf::from(path))
        } else {
            Err(format!("{} is not in a library folder", base_name(path)))
        }
    }
}

// ----- reading designs -------------------------------------------------------------------

/// Width and height of the needle drops (valid `Stitch` commands up to the first `End`; the
/// same rule as `kasnak_render::needle_bounds`).
pub fn needle_size(pattern: &StitchPattern) -> Option<(f64, f64)> {
    let mut b: Option<(f64, f64, f64, f64)> = None;
    for c in &pattern.commands {
        if c.kind == CmdKind::End {
            break;
        }
        if c.kind != CmdKind::Stitch || !c.x.is_finite() || !c.y.is_finite() {
            continue;
        }
        let (x, y) = (c.x, c.y);
        b = Some(match b {
            None => (x, y, x, y),
            Some((a, b0, c0, d)) => (a.min(x), b0.min(y), c0.max(x), d.max(y)),
        });
    }
    b.map(|(x0, y0, x1, y1)| ((x1 - x0).max(0.0), (y1 - y0).max(0.0)))
}

fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

/// Fill the design numbers of `entry` from the file bytes: `.kas` metadata (never the whole
/// design), else the machine file's stitches.
pub fn describe(entry: &mut LibraryEntry, bytes: &[u8]) {
    if entry.ext == "kas" {
        match kasnak_file::read_metadata(bytes) {
            Ok(m) => {
                entry.width_mm = m.width_mm;
                entry.height_mm = m.height_mm;
                entry.stitch_count = m.stitch_count;
                entry.color_count = m.color_count;
                entry.threads = m.threads.unwrap_or_default();
                entry.machine = m.machine;
                entry.hoop = m.hoop;
            }
            Err(e) => entry.error = Some(e.to_string()),
        }
        return;
    }
    match kasnak_formats::read_any(bytes, Some(&entry.name_with_ext())) {
        Ok((_, pattern)) => {
            let stitches = pattern.stitch_count() as u64;
            if let Some((w, h)) = needle_size(&pattern) {
                entry.width_mm = Some(round3(w));
                entry.height_mm = Some(round3(h));
            }
            entry.stitch_count = Some(stitches);
            entry.color_count = Some(if stitches == 0 { 0 } else { pattern.color_change_count() as u32 + 1 });
            entry.threads = pattern.threads;
        }
        Err(e) => entry.error = Some(e.to_string()),
    }
}

impl LibraryEntry {
    fn name_with_ext(&self) -> String {
        if self.ext.is_empty() { self.name.clone() } else { format!("{}.{}", self.name, self.ext) }
    }
}

/// The library entry of one file (errors are part of the entry, never a failure).
pub fn read_entry(path: &Path) -> LibraryEntry {
    let file_name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let meta = std::fs::metadata(path).ok();
    let modified = meta
        .as_ref()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| rfc3339_utc(d.as_secs()))
        .unwrap_or_default();
    let mut entry = LibraryEntry {
        path: path.display().to_string(),
        name: stem_of(&file_name).to_string(),
        ext: extension_of(&file_name),
        size_bytes: meta.as_ref().map(|m| m.len()).unwrap_or(0),
        modified,
        width_mm: None,
        height_mm: None,
        stitch_count: None,
        color_count: None,
        threads: Vec::new(),
        machine: None,
        hoop: None,
        error: None,
    };
    match read_design(path) {
        Ok(bytes) => describe(&mut entry, &bytes),
        Err(e) => entry.error = Some(e),
    }
    entry
}

/// A thumbnail of a design: the `.kas` thumbnail (512 px JPEG) or stored preview PNG when
/// present, else a render of its stitches (PNG, transparent background) at `size_px`.
pub fn thumbnail(file_name: &str, bytes: &[u8], size_px: u32) -> Option<Vec<u8>> {
    let size = size_px.clamp(THUMBNAIL_PX.0, THUMBNAIL_PX.1);
    if extension_of(file_name) == "kas" {
        if let Some(jpeg) = kasnak_file::read_thumbnail_jpeg(bytes) {
            return Some(jpeg);
        }
        if let Some(png) = kasnak_file::kas_thumbnail(bytes) {
            return Some(png);
        }
    }
    let mut engine = Engine::new();
    engine.import_file(file_name, bytes).ok()?;
    let options = RenderOptions {
        width_px: size,
        height_px: size,
        background: None,
        padding_px: (size / 32).max(2),
        ..Default::default()
    };
    engine.render_png(&options).ok()
}

/// Convert one file for batch conversion (LB-03): read, convert with
/// `kasnak_engine::convert_file_with`, write next to the original or into `out_dir`, never over
/// an existing file.
pub fn convert_path(
    path: &Path,
    format: Format,
    machine: &MachineProfile,
    import: &MachineImportOptions,
    user_charts: &[ThreadChart],
    out_dir: Option<&Path>,
) -> ConvertResult {
    let shown = path.display().to_string();
    let run = || -> CmdResult<String> {
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let bytes = read_design(path)?;
        let data = kasnak_engine::convert_file_with(&name, &bytes, format, machine, import, user_charts)
            .map_err(err)?;
        let dir = match out_dir {
            Some(d) => d.to_path_buf(),
            None => path.parent().map(Path::to_path_buf).ok_or("the file has no folder")?,
        };
        std::fs::create_dir_all(&dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
        let target = free_path(&dir, stem_of(&name), format.extension());
        crate::host::write_atomic(&target, &data)
            .map_err(|e| format!("cannot save {}: {e}", target.display()))?;
        Ok(target.display().to_string())
    };
    match run() {
        Ok(output) => ConvertResult { path: shown, output: Some(output), error: None },
        Err(e) => ConvertResult { path: shown, output: None, error: Some(e) },
    }
}

/// Run `work(i)` for `0..n` on a few threads (results in input order), reporting progress.
fn parallel<T: Send, F: Fn(usize) -> T + Sync>(
    n: usize,
    mut progress: impl FnMut(usize, usize),
    work: F,
) -> Vec<T> {
    let threads = std::thread::available_parallelism().map(|p| p.get()).unwrap_or(2).clamp(1, 4);
    let next = AtomicUsize::new(0);
    let done = AtomicUsize::new(0);
    let results: Mutex<Vec<(usize, T)>> = Mutex::new(Vec::with_capacity(n));
    std::thread::scope(|scope| {
        for _ in 0..threads.min(n.max(1)) {
            scope.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    if i >= n {
                        break;
                    }
                    let r = work(i);
                    results.lock().unwrap_or_else(PoisonError::into_inner).push((i, r));
                    done.fetch_add(1, Ordering::Relaxed);
                }
            });
        }
        // The calling thread reports progress while the workers run.
        let mut last = usize::MAX;
        loop {
            let d = done.load(Ordering::Relaxed);
            if d != last {
                progress(d, n);
                last = d;
            }
            if d >= n {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    });
    let mut results = results.into_inner().unwrap_or_else(PoisonError::into_inner);
    results.sort_by_key(|(i, _)| *i);
    results.into_iter().map(|(_, r)| r).collect()
}

fn emitter(app: &AppHandle, task: Option<String>) -> impl FnMut(usize, usize) + use<> {
    let app = app.clone();
    let mut last = Instant::now() - Duration::from_secs(1);
    move |done, total| {
        let Some(task) = task.as_deref() else { return };
        if done < total && last.elapsed() < Duration::from_millis(100) {
            return;
        }
        last = Instant::now();
        let _ = app.emit(PROGRESS_EVENT, Progress { task, done, total });
    }
}

// ----- watched folders -------------------------------------------------------------------

/// The watched folders (as the dialog returned them).
pub fn folders(app: &AppHandle) -> Vec<String> {
    setting(app, FOLDERS_SETTING)
        .and_then(|v| serde_json::from_value::<Vec<String>>(v).ok())
        .unwrap_or_default()
}

/// What the library may read: the watched folders and the recent designs.
fn library_roots(app: &AppHandle) -> LibraryRoots {
    LibraryRoots::new(&folders(app)).with_files(&recent(app))
}

/// The recent designs (D-73), newest first.
pub fn recent(app: &AppHandle) -> Vec<String> {
    setting(app, RECENT_SETTING)
        .and_then(|v| serde_json::from_value::<Vec<String>>(v).ok())
        .unwrap_or_default()
}

/// `list` with `path` first: no duplicate, at most [`MAX_RECENT`] entries.
pub fn push_recent(mut list: Vec<String>, path: &str) -> Vec<String> {
    list.retain(|p| !same_folder(p, path));
    list.insert(0, path.to_string());
    list.truncate(MAX_RECENT);
    list
}

/// Remember a design the user opened or saved (other files are ignored); never fails the caller.
pub fn note_recent(app: &AppHandle, path: &Path) {
    let s = path.display().to_string();
    if !is_design_file(base_name(&s)) {
        return;
    }
    if let Ok(v) = serde_json::to_value(push_recent(recent(app), &s)) {
        let _ = set_setting(app, RECENT_SETTING, v);
    }
}

fn save_folders(app: &AppHandle, list: &[String]) -> CmdResult<()> {
    set_setting(app, FOLDERS_SETTING, serde_json::to_value(list).map_err(err)?)
}

/// Same folder (case-insensitive drive paths, any separator, no trailing separator).
pub fn same_folder(a: &str, b: &str) -> bool {
    let norm = |p: &str| {
        let s = p.replace('\\', "/");
        let s = s.trim_end_matches('/').to_string();
        if s.len() >= 2 && s.as_bytes()[1] == b':' { s.to_ascii_lowercase() } else { s }
    };
    norm(a) == norm(b)
}

fn pick_folder_dialog(app: &AppHandle, title: Option<String>) -> Option<PathBuf> {
    use tauri_plugin_dialog::DialogExt;
    let mut dialog = app.dialog().file();
    if let Some(t) = title.filter(|t| !t.trim().is_empty()) {
        dialog = dialog.set_title(t);
    }
    if let Some(window) = app.get_webview_window(crate::window::MAIN) {
        dialog = dialog.set_parent(&window);
    }
    dialog.blocking_pick_folder().and_then(|p| p.into_path().ok())
}

#[tauri::command]
pub async fn library_folders(app: AppHandle) -> CmdResult<Vec<String>> {
    blocking("library_folders", move || Ok(folders(&app))).await
}

/// Ask for a folder (native dialog) and watch it; `null` = cancelled. Returns the folder.
#[tauri::command]
pub async fn library_add_folder(app: AppHandle, title: Option<String>) -> CmdResult<Option<String>> {
    blocking("library_add_folder", move || {
        let Some(path) = pick_folder_dialog(&app, title) else { return Ok(None) };
        let path = path.display().to_string();
        let mut list = folders(&app);
        if !list.iter().any(|f| same_folder(f, &path)) {
            list.push(path.clone());
            save_folders(&app, &list)?;
        }
        Ok(Some(path))
    })
    .await
}

/// The recent designs that still exist, as `LibraryEntry[]` JSON (D-73).
#[tauri::command]
pub async fn library_recent(app: AppHandle) -> CmdResult<Response> {
    blocking("library_recent", move || {
        let files: Vec<PathBuf> =
            recent(&app).into_iter().map(PathBuf::from).filter(|p| p.is_file()).collect();
        let entries = parallel(files.len(), |_, _| {}, |i| read_entry(&files[i]));
        serde_json::to_string(&entries).map(Response::new).map_err(err)
    })
    .await
}

/// Watch the folder of a recent design without the folder dialog (D-73): the user chose that
/// folder when they opened or saved the design there. Any other folder is refused.
#[tauri::command]
pub async fn library_add_recent_folder(app: AppHandle, path: String) -> CmdResult<Option<String>> {
    blocking("library_add_recent_folder", move || {
        let of_recent = recent(&app)
            .iter()
            .any(|r| Path::new(r).parent().is_some_and(|d| same_folder(&d.display().to_string(), &path)));
        if !of_recent || !Path::new(&path).is_dir() {
            return Err(format!("{} is not the folder of a recent design", base_name(&path)));
        }
        let mut list = folders(&app);
        if !list.iter().any(|f| same_folder(f, &path)) {
            list.push(path.clone());
            save_folders(&app, &list)?;
        }
        Ok(Some(path))
    })
    .await
}

/// Stop watching a folder (its files are not touched).
#[tauri::command]
pub async fn library_remove_folder(app: AppHandle, path: String) -> CmdResult<()> {
    blocking("library_remove_folder", move || {
        let mut list = folders(&app);
        list.retain(|f| !same_folder(f, &path));
        save_folders(&app, &list)
    })
    .await
}

/// Scan every watched folder (or the watched folder `folder`), recursively. Returns
/// `LibraryEntry[]` JSON; progress as `kasnak://progress` events of `task`.
#[tauri::command]
pub async fn library_scan(
    app: AppHandle,
    folder: Option<String>,
    task: Option<String>,
) -> CmdResult<Response> {
    blocking("library_scan", move || {
        let watched = folders(&app);
        let roots: Vec<String> = match folder {
            Some(f) => {
                LibraryRoots::new(&watched).check(&f)?;
                vec![f]
            }
            None => watched,
        };
        let mut files: Vec<PathBuf> = Vec::new();
        for root in &roots {
            files.extend(walk(Path::new(root)));
            if files.len() >= MAX_LIBRARY_FILES {
                files.truncate(MAX_LIBRARY_FILES);
                break;
            }
        }
        let entries = parallel(files.len(), emitter(&app, task), |i| read_entry(&files[i]));
        serde_json::to_string(&entries).map(Response::new).map_err(err)
    })
    .await
}

/// Thumbnail of a library file (JPEG or PNG bytes; an empty response = none).
#[tauri::command]
pub async fn library_thumbnail(app: AppHandle, path: String, size_px: Option<u32>) -> CmdResult<Response> {
    blocking("library_thumbnail", move || {
        let p = library_roots(&app).check(&path)?;
        let bytes = read_design(&p)?;
        Ok(Response::new(thumbnail(base_name(&path), &bytes, size_px.unwrap_or(256)).unwrap_or_default()))
    })
    .await
}

/// A library file for opening in a tab: frame `{name, path}` + file bytes.
#[tauri::command]
pub async fn library_open(app: AppHandle, path: String) -> CmdResult<Response> {
    blocking("library_open", move || {
        let p = library_roots(&app).check(&path)?;
        let bytes = read_design(&p)?;
        note_recent(&app, &p);
        let header = serde_json::json!({ "name": base_name(&path), "path": path });
        frame(&header, &bytes).map(Response::new)
    })
    .await
}

/// Options of `library.convert`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ConvertOptions {
    pub out_dir: Option<String>,
    pub machine: Option<String>,
    pub import: Option<MachineImportOptions>,
}

/// The machine profile for a conversion: a built-in by id, else the active document's own
/// machine when it has that id (a user machine, OU-03); none = the active document's machine.
fn resolve_machine(app: &AppHandle, id: Option<&str>) -> CmdResult<MachineProfile> {
    if let Some(id) = id.filter(|i| !i.trim().is_empty())
        && let Some(m) = Engine::machines().into_iter().find(|m| m.id == id)
    {
        return Ok(m);
    }
    let doc = app.state::<Documents>().active();
    let session = doc.session.lock().unwrap_or_else(PoisonError::into_inner);
    let machine = session.engine.machine();
    match id.filter(|i| !i.trim().is_empty()) {
        Some(id) if machine.id != id => Err(format!("unknown machine profile \"{id}\"")),
        _ => Ok(machine),
    }
}

/// Batch-convert library files to `format` (LB-03); progress as `kasnak://progress` of `task`.
#[tauri::command]
pub async fn library_convert(
    app: AppHandle,
    paths: Vec<String>,
    format: Format,
    options: Option<ConvertOptions>,
    task: Option<String>,
) -> CmdResult<Vec<ConvertResult>> {
    if !format.can_write() {
        return Err(format!("Kasnak cannot write {} files", format.display_name()));
    }
    blocking("library_convert", move || {
        let options = options.unwrap_or_default();
        let machine = resolve_machine(&app, options.machine.as_deref())?;
        let import = options.import.clone().unwrap_or_default();
        let charts = app.state::<Documents>().user_charts();
        let out_dir = options.out_dir.as_deref().map(str::trim).filter(|d| !d.is_empty()).map(PathBuf::from);
        if let Some(d) = &out_dir
            && !d.is_absolute()
        {
            return Err(format!("not an absolute folder: {}", d.display()));
        }
        let roots = library_roots(&app);
        Ok(parallel(paths.len(), emitter(&app, task), |i| match roots.check(&paths[i]) {
            Ok(p) => convert_path(&p, format, &machine, &import, &charts, out_dir.as_deref()),
            Err(e) => ConvertResult { path: paths[i].clone(), output: None, error: Some(e) },
        }))
    })
    .await
}

/// PDF contact sheet of library files (LB-04); `options`: `{ page, language }` (+ the other
/// `ContactOptions` members). Letter paper prints sizes in inches unless `units` is given.
#[tauri::command]
pub async fn library_contact_sheet(
    app: AppHandle,
    paths: Vec<String>,
    options: Option<Value>,
) -> CmdResult<Response> {
    if paths.len() > MAX_CONTACT_SHEET {
        return Err(format!("a contact sheet holds at most {MAX_CONTACT_SHEET} designs"));
    }
    let options = contact_options(options.unwrap_or(Value::Null))?;
    blocking("library_contact_sheet", move || {
        let roots = library_roots(&app);
        let entries = parallel(paths.len(), |_, _| {}, |i| contact_entry(&roots, &paths[i]));
        kasnak_report::contact_sheet(&entries, &options).map(Response::new).map_err(err)
    })
    .await
}

/// `ContactOptions` from the UI's options; Letter paper defaults to inches.
pub fn contact_options(options: Value) -> CmdResult<kasnak_report::ContactOptions> {
    let has_units = options.get("units").is_some_and(|u| !u.is_null());
    let mut o: kasnak_report::ContactOptions =
        crate::engine_cmds::parse_options(options, "contact sheet options")?;
    if !has_units && o.page == kasnak_report::PageSize::Letter {
        o.units = kasnak_report::Units::Inch;
    }
    Ok(o)
}

/// One contact-sheet entry: the library numbers and a 256 px thumbnail (errors printed).
pub fn contact_entry(roots: &LibraryRoots, path: &str) -> kasnak_report::ContactEntry {
    let file_name = base_name(path).to_string();
    let mut entry = kasnak_report::ContactEntry {
        name: stem_of(&file_name).to_string(),
        ext: extension_of(&file_name),
        ..Default::default()
    };
    let bytes = match roots.check(path).and_then(|p| read_design(&p)) {
        Ok(b) => b,
        Err(e) => {
            entry.error = Some(e);
            return entry;
        }
    };
    let mut e = LibraryEntry {
        path: path.to_string(),
        name: entry.name.clone(),
        ext: entry.ext.clone(),
        size_bytes: bytes.len() as u64,
        modified: String::new(),
        width_mm: None,
        height_mm: None,
        stitch_count: None,
        color_count: None,
        threads: Vec::new(),
        machine: None,
        hoop: None,
        error: None,
    };
    describe(&mut e, &bytes);
    entry.width_mm = e.width_mm;
    entry.height_mm = e.height_mm;
    entry.stitch_count = e.stitch_count;
    entry.color_count = e.color_count;
    entry.threads = e.threads;
    entry.error = e.error;
    if entry.error.is_none() {
        entry.thumbnail = thumbnail(&file_name, &bytes, 256);
    }
    entry
}

// ----- other host services ---------------------------------------------------------------

/// Show a file or folder in the system file manager (`HostApi.revealPath`, `library.reveal`).
#[tauri::command]
pub async fn reveal_path(app: AppHandle, path: String) -> CmdResult<()> {
    blocking("reveal_path", move || {
        use tauri_plugin_opener::OpenerExt;
        let p = PathBuf::from(&path);
        if !p.is_absolute() || !p.exists() {
            return Err(format!("{} does not exist", base_name(&path)));
        }
        app.opener().reveal_item_in_dir(&p).map_err(|e| format!("cannot show {}: {e}", base_name(&path)))
    })
    .await
}

/// Let the user choose a folder (`HostApi.pickFolder`); `null` = cancelled.
#[tauri::command]
pub async fn pick_folder(app: AppHandle, title: Option<String>) -> CmdResult<Option<String>> {
    blocking("pick_folder", move || Ok(pick_folder_dialog(&app, title).map(|p| p.display().to_string())))
        .await
}

/// A removable drive (`HostApi.removableDrives`).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Drive {
    pub path: String,
    pub label: String,
}

/// Removable drives with media (USB sticks, memory cards).
#[tauri::command]
pub async fn removable_drives() -> CmdResult<Vec<Drive>> {
    blocking("removable_drives", || Ok(drives::removable())).await
}

#[cfg(windows)]
mod drives {
    use super::Drive;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetLogicalDrives() -> u32;
        fn GetDriveTypeW(root: *const u16) -> u32;
        fn GetVolumeInformationW(
            root: *const u16,
            name: *mut u16,
            name_len: u32,
            serial: *mut u32,
            max_component: *mut u32,
            flags: *mut u32,
            fs_name: *mut u16,
            fs_name_len: u32,
        ) -> i32;
        fn SetThreadErrorMode(mode: u32, old: *mut u32) -> i32;
    }

    const DRIVE_REMOVABLE: u32 = 2;
    /// No "insert a disk" system dialogs for empty card readers.
    const SEM_FAILCRITICALERRORS: u32 = 0x0001;

    pub fn removable() -> Vec<Drive> {
        let mut out = Vec::new();
        let mut old = 0u32;
        // SAFETY: plain Win32 calls with valid pointers to local, NUL-terminated buffers.
        unsafe {
            SetThreadErrorMode(SEM_FAILCRITICALERRORS, &mut old);
            let mask = GetLogicalDrives();
            for i in 0..26u32 {
                if mask & (1 << i) == 0 {
                    continue;
                }
                let letter = char::from(b'A' + i as u8);
                let root: Vec<u16> = format!("{letter}:\\").encode_utf16().chain(Some(0)).collect();
                if GetDriveTypeW(root.as_ptr()) != DRIVE_REMOVABLE {
                    continue;
                }
                let mut name = [0u16; 261];
                let ok = GetVolumeInformationW(
                    root.as_ptr(),
                    name.as_mut_ptr(),
                    name.len() as u32,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    0,
                );
                if ok == 0 {
                    continue; // no media
                }
                let len = name.iter().position(|&c| c == 0).unwrap_or(name.len());
                let label = String::from_utf16_lossy(&name[..len]);
                let label = if label.trim().is_empty() {
                    format!("{letter}:")
                } else {
                    format!("{} ({letter}:)", label.trim())
                };
                out.push(Drive { path: format!("{letter}:\\"), label });
            }
            SetThreadErrorMode(old, std::ptr::null_mut());
        }
        out
    }
}

#[cfg(target_os = "macos")]
mod drives {
    use super::Drive;

    /// Volumes under `/Volumes` except the start-up disk (a link to `/`).
    pub fn removable() -> Vec<Drive> {
        let Ok(entries) = std::fs::read_dir("/Volumes") else { return Vec::new() };
        let mut out: Vec<Drive> = entries
            .flatten()
            .filter(|e| {
                std::fs::canonicalize(e.path()).map(|p| p != std::path::Path::new("/")).unwrap_or(false)
            })
            .map(|e| Drive {
                path: e.path().display().to_string(),
                label: e.file_name().to_string_lossy().into_owned(),
            })
            .collect();
        out.sort_by(|a, b| a.label.cmp(&b.label));
        out
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
mod drives {
    use super::Drive;

    /// Mounted media under `/media/<user>`, `/run/media/<user>` and `/media`.
    pub fn removable() -> Vec<Drive> {
        let user = std::env::var("USER").unwrap_or_default();
        let mut out = Vec::new();
        for base in [format!("/media/{user}"), format!("/run/media/{user}"), "/media".to_string()] {
            let Ok(entries) = std::fs::read_dir(&base) else { continue };
            for e in entries.flatten() {
                let p = e.path();
                if p.is_dir()
                    && e.file_name().to_string_lossy() != user
                    && !out.iter().any(|d: &Drive| d.path == p.display().to_string())
                {
                    out.push(Drive {
                        path: p.display().to_string(),
                        label: e.file_name().to_string_lossy().into_owned(),
                    });
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kasnak_core::{Command, FillParams, Object, Path as KPath, Shape, StitchKind};

    fn temp_dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("kasnak-library-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn design_files(dir: &Path) -> (PathBuf, PathBuf) {
        let mut e = Engine::new();
        let o = Object::new(
            Shape::Path { path: KPath::rect(0.0, 0.0, 20.0, 10.0) },
            StitchKind::Fill(FillParams::default()),
            0,
        );
        e.apply(Command::AddObject { object: o, index: None }).unwrap();
        let kas = dir.join("rose.kas");
        std::fs::write(&kas, e.save_kas().unwrap()).unwrap();
        let dst = dir.join("sub").join("tulip.dst");
        std::fs::create_dir_all(dst.parent().unwrap()).unwrap();
        std::fs::write(&dst, e.export(Format::Dst).unwrap()).unwrap();
        (kas, dst)
    }

    #[test]
    fn design_file_names() {
        for ok in ["a.kas", "B.DST", "c.vp3", "d.pes", "e.jef", "f.exp", "g.tap", "h.sew", "i.u01", "j.U07"] {
            assert!(is_design_file(ok), "{ok}");
        }
        for no in ["a.svg", "b.png", "kas", ".kas", "c.u1x", "d.emb"] {
            assert!(!is_design_file(no), "{no}");
        }
        assert_eq!(stem_of("a.b.kas"), "a.b");
        assert_eq!(extension_of("A.DST"), "dst");
    }

    #[test]
    fn walk_and_read_entries() {
        let d = temp_dir("walk");
        let (kas, dst) = design_files(&d);
        std::fs::create_dir_all(d.join(".hidden")).unwrap();
        std::fs::write(d.join(".hidden").join("x.dst"), b"").unwrap();
        std::fs::write(d.join("notes.txt"), b"x").unwrap();
        std::fs::write(d.join("broken.pes"), b"#PES0001 garbage").unwrap();
        let files = walk(&d);
        let names: Vec<String> =
            files.iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
        assert_eq!(names.len(), 3, "{names:?}");
        assert!(files.contains(&kas) && files.contains(&dst));

        let k = read_entry(&kas);
        assert_eq!((k.name.as_str(), k.ext.as_str()), ("rose", "kas"));
        assert!(k.error.is_none(), "{:?}", k.error);
        assert!(k.stitch_count.unwrap() > 100);
        assert!((k.width_mm.unwrap() - 20.0).abs() < 1.5, "{:?}", k.width_mm);
        assert!(!k.threads.is_empty() && k.machine.is_some());
        assert!(k.modified.ends_with('Z') && k.size_bytes > 0);

        let t = read_entry(&dst);
        assert!(t.error.is_none(), "{:?}", t.error);
        assert_eq!(t.color_count, Some(1));
        assert!((t.height_mm.unwrap() - 10.0).abs() < 1.5);
        let v = serde_json::to_value(&t).unwrap();
        for key in [
            "path",
            "name",
            "ext",
            "size_bytes",
            "modified",
            "width_mm",
            "stitch_count",
            "color_count",
            "threads",
            "machine",
            "hoop",
            "error",
        ] {
            assert!(v.get(key).is_some(), "{key}");
        }
        let b = read_entry(&d.join("broken.pes"));
        assert!(b.error.is_some());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn thumbnails_and_contact_sheet() {
        let d = temp_dir("thumb");
        let (kas, dst) = design_files(&d);
        let kb = std::fs::read(&kas).unwrap();
        let jpeg = thumbnail("rose.kas", &kb, 256).unwrap();
        assert!(jpeg.starts_with(&[0xFF, 0xD8]), "the .kas thumbnail");
        let db = std::fs::read(&dst).unwrap();
        let png = thumbnail("tulip.dst", &db, 128).unwrap();
        assert!(png.starts_with(b"\x89PNG"), "a rendered machine file");
        assert!(thumbnail("x.dst", b"nope", 64).is_none());

        let roots = LibraryRoots::new(&[d.display().to_string()]);
        let paths = [kas.display().to_string(), dst.display().to_string(), "C:\\nowhere\\x.dst".to_string()];
        let entries: Vec<_> = paths.iter().map(|p| contact_entry(&roots, p)).collect();
        assert!(entries[0].thumbnail.is_some() && entries[1].thumbnail.is_some());
        assert!(entries[2].error.is_some());
        let options = contact_options(serde_json::json!({ "page": "letter", "language": "tr" })).unwrap();
        assert_eq!(options.units, kasnak_report::Units::Inch);
        assert_eq!(contact_options(Value::Null).unwrap().units, kasnak_report::Units::Mm);
        let pdf = kasnak_report::contact_sheet(&entries, &options).unwrap();
        assert!(pdf.starts_with(b"%PDF"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn conversion_never_overwrites_and_stays_in_library() {
        let d = temp_dir("convert");
        let (kas, dst) = design_files(&d);
        let machine = Engine::machines().remove(0);
        let import = MachineImportOptions::default();
        // .kas → dst next to it.
        let r = convert_path(&kas, Format::Dst, &machine, &import, &[], None);
        assert!(r.error.is_none(), "{:?}", r.error);
        assert_eq!(PathBuf::from(r.output.unwrap()), d.join("rose.dst"));
        // Again: a free name, the first output is kept.
        let r = convert_path(&kas, Format::Dst, &machine, &import, &[], None);
        assert_eq!(PathBuf::from(r.output.unwrap()), d.join("rose (2).dst"));
        // dst → dst next to itself never replaces the original.
        let original = std::fs::read(&dst).unwrap();
        let r = convert_path(&dst, Format::Dst, &machine, &import, &[], None);
        assert_eq!(PathBuf::from(r.output.unwrap()), dst.with_file_name("tulip (2).dst"));
        assert_eq!(std::fs::read(&dst).unwrap(), original);
        // Into a new folder.
        let out = d.join("out").join("deep");
        let r = convert_path(&dst, Format::Pes, &machine, &import, &[], Some(&out));
        assert_eq!(PathBuf::from(r.output.unwrap()), out.join("tulip.pes"));
        // A broken file is a per-file error.
        std::fs::write(d.join("bad.dst"), b"xx").unwrap();
        assert!(convert_path(&d.join("bad.dst"), Format::Dst, &machine, &import, &[], None).error.is_some());

        // Library roots: inside yes, outside no.
        let roots = LibraryRoots::new(&[d.join("sub").display().to_string()]);
        assert!(roots.check(&dst.display().to_string()).is_ok());
        assert!(roots.check(&kas.display().to_string()).unwrap_err().contains("not in a library folder"));
        assert!(roots.check("Z:\\definitely\\missing.dst").is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn recent_list_is_newest_first_without_duplicates() {
        let mut list = Vec::new();
        for p in ["C:\\d\\a.kas", "C:\\d\\b.vp3", "c:/d/a.kas"] {
            list = push_recent(list, p);
        }
        // the same file under another spelling moves to the front instead of repeating
        assert_eq!(list, vec!["c:/d/a.kas".to_string(), "C:\\d\\b.vp3".to_string()]);
        let many = (0..40).fold(Vec::new(), |l, i| push_recent(l, &format!("C:/d/{i}.kas")));
        assert_eq!(many.len(), MAX_RECENT);
        assert_eq!(many[0], "C:/d/39.kas");
    }

    #[test]
    fn recent_files_are_readable_but_not_their_neighbours() {
        let d = std::env::temp_dir().join(format!("kasnak-lib-recent-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let mine = d.join("mine.kas");
        let other = d.join("other.kas");
        std::fs::write(&mine, b"x").unwrap();
        std::fs::write(&other, b"x").unwrap();
        let roots = LibraryRoots::new(&[]).with_files(&[mine.display().to_string()]);
        assert!(roots.check(&mine.display().to_string()).is_ok());
        assert!(
            roots.check(&other.display().to_string()).is_err(),
            "only the recent file itself, not its folder"
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn parallel_keeps_order_and_reports_progress() {
        let mut seen = Vec::new();
        let r = parallel(50, |d, t| seen.push((d, t)), |i| i * 2);
        assert_eq!(r, (0..50).map(|i| i * 2).collect::<Vec<_>>());
        assert_eq!(seen.last(), Some(&(50, 50)));
        assert!(parallel(0, |_, _| {}, |i| i).is_empty());
    }

    #[test]
    fn folder_identity() {
        assert!(same_folder("C:\\Designs\\", "c:/designs"));
        assert!(!same_folder("/home/a", "/home/A"));
        let free = free_path(&std::env::temp_dir(), "kasnak-surely-free-name", "dst");
        assert!(free.ends_with("kasnak-surely-free-name.dst"));
    }

    #[test]
    fn needle_size_ignores_jumps() {
        let p = StitchPattern {
            commands: vec![
                kasnak_core::StitchCmd::new(0.0, 0.0, CmdKind::Stitch),
                kasnak_core::StitchCmd::new(100.0, 100.0, CmdKind::Jump),
                kasnak_core::StitchCmd::new(10.0, 5.0, CmdKind::Stitch),
                kasnak_core::StitchCmd::new(0.0, 0.0, CmdKind::End),
                kasnak_core::StitchCmd::new(500.0, 500.0, CmdKind::Stitch),
            ],
            ..Default::default()
        };
        assert_eq!(needle_size(&p), Some((10.0, 5.0)));
        assert_eq!(needle_size(&StitchPattern::default()), None);
    }

    /// D-47 timings of the library (release): scan of 300 files, thumbnails, contact sheet.
    /// Run: `cargo test -p kasnak-desktop --release --lib -- --ignored --nocapture library_timing`.
    #[test]
    #[ignore]
    fn library_timing() {
        let d = temp_dir("timing");
        let (kas, dst) = design_files(&d);
        let (kb, db) = (std::fs::read(&kas).unwrap(), std::fs::read(&dst).unwrap());
        for i in 0..150 {
            std::fs::write(d.join(format!("k{i}.kas")), &kb).unwrap();
            std::fs::write(d.join(format!("m{i}.dst")), &db).unwrap();
        }
        let t = Instant::now();
        let files = walk(&d);
        let entries = parallel(files.len(), |_, _| {}, |i| read_entry(&files[i]));
        eprintln!("scan {} files: {:.1} ms", entries.len(), t.elapsed().as_secs_f64() * 1000.0);
        let t = Instant::now();
        for _ in 0..20 {
            thumbnail("rose.kas", &kb, 256).unwrap();
        }
        eprintln!(".kas thumbnail: {:.2} ms", t.elapsed().as_secs_f64() * 50.0);
        let t = Instant::now();
        for _ in 0..20 {
            thumbnail("tulip.dst", &db, 256).unwrap();
        }
        eprintln!("rendered machine-file thumbnail 256 px: {:.2} ms", t.elapsed().as_secs_f64() * 50.0);
        let roots = LibraryRoots::new(&[d.display().to_string()]);
        let paths: Vec<String> = files.iter().take(24).map(|p| p.display().to_string()).collect();
        let t = Instant::now();
        let entries = parallel(paths.len(), |_, _| {}, |i| contact_entry(&roots, &paths[i]));
        let pdf = kasnak_report::contact_sheet(&entries, &kasnak_report::ContactOptions::default()).unwrap();
        eprintln!(
            "contact sheet of 24: {:.1} ms, {} KB",
            t.elapsed().as_secs_f64() * 1000.0,
            pdf.len() / 1024
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn removable_drives_do_not_fail() {
        for d in drives::removable() {
            assert!(!d.path.is_empty() && !d.label.is_empty());
        }
    }
}
