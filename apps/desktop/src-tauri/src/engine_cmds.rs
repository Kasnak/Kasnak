//! Engine commands (`EngineApi` over Tauri IPC).
//!
//! Command names match the `EngineApi` methods in snake_case. JSON arguments/results mirror
//! `@kasnak/engine-api`; stitch data travels as binary (`tauri::ipc::Response`), see
//! [`crate::framing`]. All work runs on blocking worker threads via [`with_session`].

use crate::framing::{STITCH_RECORD_BYTES, base_name, frame};
use crate::host::{name_header, options_header, raw_body};
use crate::session::{CmdResult, DocState, blocking, with_session};
use kasnak_core::{Command, MachineProfile, ObjectId, Point, Polyline, Rect, StitchPattern};
use kasnak_engine::{
    AutoDigitizeOptions, DesignStats, Engine, FontList, Format, RenderOptions, SvgImportOptions, ThreadChart,
    Warning, encode_commands,
};
use serde::Serialize;
use serde_json::{Map, Value};
use std::sync::OnceLock;
use tauri::AppHandle;
use tauri::ipc::{Request, Response};

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

/// JSON result serialised on the worker thread (avoids cloning large designs).
fn json_response<T: Serialize + ?Sized>(value: &T) -> CmdResult<Response> {
    serde_json::to_string(value).map(Response::new).map_err(err)
}

#[derive(Serialize)]
struct PatternHeader<'a> {
    revision: u64,
    threads: &'a [kasnak_core::Thread],
    commands: usize,
}

/// Frame a planned pattern: `{revision, threads, commands}` header + 12-byte records.
fn pattern_frame(revision: u64, pattern: &StitchPattern) -> CmdResult<Response> {
    let records = encode_commands(&pattern.commands);
    debug_assert_eq!(records.len() % STITCH_RECORD_BYTES, 0);
    let header = PatternHeader { revision, threads: &pattern.threads, commands: pattern.commands.len() };
    frame(&header, &records).map(Response::new)
}

// ----- document --------------------------------------------------------------------------

#[tauri::command]
pub async fn state(app: AppHandle) -> CmdResult<DocState> {
    with_session(&app, "state", |s| Ok(s.doc_state())).await
}

#[tauri::command]
pub async fn design(app: AppHandle) -> CmdResult<Response> {
    with_session(&app, "design", |s| json_response(s.engine.design())).await
}

#[tauri::command]
pub async fn new_design(app: AppHandle) -> CmdResult<DocState> {
    with_session(&app, "new_design", |s| {
        s.engine.new_design();
        s.document_replaced(None);
        Ok(s.doc_state())
    })
    .await
}

#[tauri::command]
pub async fn apply(app: AppHandle, command: Command) -> CmdResult<DocState> {
    with_session(&app, "apply", move |s| {
        s.engine.apply(command).map_err(err)?;
        Ok(s.doc_state())
    })
    .await
}

#[tauri::command]
pub async fn undo(app: AppHandle) -> CmdResult<DocState> {
    with_session(&app, "undo", |s| {
        s.engine.undo();
        Ok(s.doc_state())
    })
    .await
}

#[tauri::command]
pub async fn redo(app: AppHandle) -> CmdResult<DocState> {
    with_session(&app, "redo", |s| {
        s.engine.redo();
        Ok(s.doc_state())
    })
    .await
}

#[tauri::command]
pub async fn auto_sequence(app: AppHandle) -> CmdResult<DocState> {
    with_session(&app, "auto_sequence", |s| {
        s.engine.auto_sequence().map_err(err)?;
        Ok(s.doc_state())
    })
    .await
}

/// Record that the `.kas` bytes of `revision` (latest `save_kas` when null) were written to
/// a file named `name` (clears the dirty marker).
#[tauri::command]
pub async fn mark_saved(app: AppHandle, revision: Option<u64>, name: Option<String>) -> CmdResult<DocState> {
    with_session(&app, "mark_saved", move |s| {
        s.mark_saved(revision, name.map(|n| base_name(&n).to_string()));
        Ok(s.doc_state())
    })
    .await
}

// ----- stitches & analysis ---------------------------------------------------------------

/// Planned pattern frame (see [`crate::framing`]).
#[tauri::command]
pub async fn pattern(app: AppHandle) -> CmdResult<Response> {
    with_session(&app, "pattern", |s| {
        let p = s.engine.stitch_pattern().map_err(err)?;
        pattern_frame(s.engine.revision(), &p)
    })
    .await
}

/// Pattern frame as it would be after `command` (document unchanged).
#[tauri::command]
pub async fn preview_pattern(app: AppHandle, command: Command) -> CmdResult<Response> {
    with_session(&app, "preview_pattern", move |s| {
        let p = s.engine.preview_pattern(command).map_err(err)?;
        pattern_frame(s.engine.revision(), &p)
    })
    .await
}

/// One object's stitches: bare 12-byte records (color block 0).
#[tauri::command]
pub async fn object_stitches(app: AppHandle, id: ObjectId) -> CmdResult<Response> {
    with_session(&app, "object_stitches", move |s| s.engine.object_buffer(id).map(Response::new).map_err(err))
        .await
}

#[tauri::command]
pub async fn object_outlines(app: AppHandle, id: ObjectId) -> CmdResult<Vec<Polyline>> {
    with_session(&app, "object_outlines", move |s| s.engine.object_outlines(id).map_err(err)).await
}

/// `{ [id]: Rect }`.
#[tauri::command]
pub async fn object_bounds(app: AppHandle) -> CmdResult<Map<String, Value>> {
    with_session(&app, "object_bounds", |s| {
        let mut map = Map::new();
        for (id, rect) in s.engine.object_bounds().map_err(err)? {
            map.insert(id.to_string(), serde_json::to_value(rect).map_err(err)?);
        }
        Ok(map)
    })
    .await
}

#[tauri::command]
pub async fn hit_test(app: AppHandle, point: Point, tolerance: f64) -> CmdResult<Option<ObjectId>> {
    with_session(&app, "hit_test", move |s| s.engine.hit_test(point, tolerance).map_err(err)).await
}

#[tauri::command]
pub async fn objects_in_rect(app: AppHandle, rect: Rect) -> CmdResult<Vec<ObjectId>> {
    with_session(&app, "objects_in_rect", move |s| s.engine.objects_in_rect(rect).map_err(err)).await
}

#[tauri::command]
pub async fn stats(app: AppHandle) -> CmdResult<DesignStats> {
    with_session(&app, "stats", |s| s.engine.stats().map_err(err)).await
}

#[tauri::command]
pub async fn validate(app: AppHandle) -> CmdResult<Vec<Warning>> {
    with_session(&app, "validate", |s| s.engine.validate().map_err(err)).await
}

// ----- catalogs --------------------------------------------------------------------------

#[tauri::command]
pub async fn machines() -> CmdResult<Vec<MachineProfile>> {
    blocking("machines", || Ok(Engine::machines())).await
}

#[tauri::command]
pub async fn fabrics() -> CmdResult<Vec<kasnak_core::FabricProfile>> {
    blocking("fabrics", || Ok(Engine::fabrics())).await
}

#[tauri::command]
pub async fn thread_charts() -> CmdResult<Response> {
    static CHARTS: OnceLock<Vec<ThreadChart>> = OnceLock::new();
    blocking("thread_charts", || json_response(CHARTS.get_or_init(Engine::thread_charts))).await
}

static FONTS: OnceLock<FontList> = OnceLock::new();

/// Font list (system fonts are enumerated once per run).
pub fn font_list() -> &'static FontList {
    FONTS.get_or_init(Engine::fonts)
}

#[tauri::command]
pub async fn fonts() -> CmdResult<FontList> {
    blocking("fonts", || Ok(font_list().clone())).await
}

// ----- files -----------------------------------------------------------------------------

/// Open or import a file: raw bytes in the body, file name in `x-kasnak-name`.
/// `.kas` replaces the document; `.svg` and machine files are added.
#[tauri::command]
pub async fn open_file(app: AppHandle, request: Request<'_>) -> CmdResult<Vec<ObjectId>> {
    let name = name_header(&request)?;
    let bytes = raw_body(&request)?;
    with_session(&app, "open_file", move |s| open_bytes(s, &name, &bytes)).await
}

/// Open or import `bytes` named `name` (`.kas` replaces the document and resets the saved state).
pub fn open_bytes(s: &mut crate::session::Session, name: &str, bytes: &[u8]) -> CmdResult<Vec<ObjectId>> {
    let file_name = base_name(name).to_string();
    let ids = s.engine.import_file(&file_name, bytes).map_err(err)?;
    if file_name.to_ascii_lowercase().ends_with(".kas") {
        s.document_replaced(Some(file_name));
    }
    Ok(ids)
}

/// `.kas` bytes as a frame: `{revision}` header + file bytes.
#[tauri::command]
pub async fn save_kas(app: AppHandle) -> CmdResult<Response> {
    with_session(&app, "save_kas", |s| {
        let bytes = s.engine.save_kas().map_err(err)?;
        let revision = s.record_save();
        frame(&serde_json::json!({ "revision": revision }), &bytes).map(Response::new)
    })
    .await
}

#[tauri::command]
pub async fn export_machine(app: AppHandle, format: Format) -> CmdResult<Response> {
    with_session(&app, "export_machine", move |s| s.engine.export(format).map(Response::new).map_err(err))
        .await
}

#[tauri::command]
pub async fn render_png(app: AppHandle, options: RenderOptions) -> CmdResult<Response> {
    with_session(&app, "render_png", move |s| s.engine.render_png(&options).map(Response::new).map_err(err))
        .await
}

#[tauri::command]
pub async fn import_svg(app: AppHandle, svg: String, options: SvgImportOptions) -> CmdResult<Vec<ObjectId>> {
    with_session(&app, "import_svg", move |s| s.engine.import_svg(&svg, &options).map_err(err)).await
}

/// Auto-digitize: raw image bytes in the body, options JSON in `x-kasnak-options`.
#[tauri::command]
pub async fn auto_digitize(app: AppHandle, request: Request<'_>) -> CmdResult<Vec<ObjectId>> {
    let bytes = raw_body(&request)?;
    let options: AutoDigitizeOptions = serde_json::from_value(options_header(&request)?)
        .map_err(|e| format!("bad auto-digitize options: {e}"))?;
    with_session(&app, "auto_digitize", move |s| s.engine.auto_digitize(&bytes, &options).map_err(err)).await
}

/// Image facts for the auto-digitize dialog (`EngineApi.analyzeImage`): raw image bytes in the
/// body. Does not touch the document, so it never waits for the engine lock.
#[tauri::command]
pub async fn analyze_image(request: Request<'_>) -> CmdResult<kasnak_image::ImageInfo> {
    let bytes = raw_body(&request)?;
    blocking("analyze_image", move || kasnak_image::analyze_image(&bytes).map_err(err)).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::framing::split_frame;
    use kasnak_core::{CmdKind, StitchCmd, Thread};

    #[test]
    fn pattern_frame_carries_threads_and_records() {
        let p = StitchPattern {
            threads: vec![Thread::default(), Thread::default()],
            commands: vec![
                StitchCmd::new(1.0, 2.0, CmdKind::Stitch),
                StitchCmd::new(1.0, 2.0, CmdKind::ColorChange),
                StitchCmd::new(3.0, 4.0, CmdKind::Stitch),
            ],
            ..Default::default()
        };
        let Ok(resp) = pattern_frame(5, &p) else { panic!("frame failed") };
        let body = tauri::ipc::IpcResponse::body(resp).unwrap();
        let tauri::ipc::InvokeResponseBody::Raw(bytes) = body else { panic!("expected raw body") };
        let (header, records) = split_frame(&bytes).unwrap();
        let h: Value = serde_json::from_str(header).unwrap();
        assert_eq!(h["revision"], 5);
        assert_eq!(h["commands"], 3);
        assert_eq!(h["threads"].as_array().unwrap().len(), 2);
        assert_eq!(records.len(), 3 * STITCH_RECORD_BYTES);
        // third record: color block 1, kind stitch
        let flags = u32::from_le_bytes(records[32..36].try_into().unwrap());
        assert_eq!(flags, 1 << 8);
    }
}
