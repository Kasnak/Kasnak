//! Engine commands (`EngineApi` over Tauri IPC).
//!
//! Command names match the `EngineApi` methods in snake_case. JSON arguments/results mirror
//! `@kasnak/engine-api`; stitch data travels as binary (`tauri::ipc::Response`), see
//! [`crate::framing`]. All work runs on blocking worker threads via [`with_doc`]; every document command takes the document id (`doc`, or the
//! `x-kasnak-doc` header for raw-body requests).

use crate::framing::{STITCH_RECORD_BYTES, base_name, frame};
use crate::host::{doc_header, name_header, options_header, raw_body};
use crate::session::{CmdResult, DocState, Documents, blocking, with_doc};
use kasnak_core::{Command, MachineProfile, ObjectId, Point, Polyline, Rect, StitchPattern};
use kasnak_engine::{
    AutoDigitizeOptions, DesignStats, Engine, FontList, Format, RenderOptions, SvgImportOptions, ThreadChart,
    Warning, encode_commands,
};
use serde::Serialize;
use serde_json::{Map, Value};
use std::sync::OnceLock;
use tauri::ipc::{Request, Response};
use tauri::{AppHandle, Manager};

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
pub async fn state(app: AppHandle, doc: String) -> CmdResult<DocState> {
    with_doc(&app, &doc, "state", |s| Ok(s.doc_state())).await
}

#[tauri::command]
pub async fn design(app: AppHandle, doc: String) -> CmdResult<Response> {
    with_doc(&app, &doc, "design", |s| json_response(s.engine.design())).await
}

#[tauri::command]
pub async fn new_design(app: AppHandle, doc: String) -> CmdResult<DocState> {
    with_doc(&app, &doc, "new_design", |s| {
        s.engine.new_design();
        s.document_replaced(None);
        Ok(s.doc_state())
    })
    .await
}

#[tauri::command]
pub async fn apply(app: AppHandle, doc: String, command: Command) -> CmdResult<DocState> {
    with_doc(&app, &doc, "apply", move |s| {
        s.engine.apply(command).map_err(err)?;
        Ok(s.doc_state())
    })
    .await
}

#[tauri::command]
pub async fn undo(app: AppHandle, doc: String) -> CmdResult<DocState> {
    with_doc(&app, &doc, "undo", |s| {
        s.engine.undo();
        Ok(s.doc_state())
    })
    .await
}

#[tauri::command]
pub async fn redo(app: AppHandle, doc: String) -> CmdResult<DocState> {
    with_doc(&app, &doc, "redo", |s| {
        s.engine.redo();
        Ok(s.doc_state())
    })
    .await
}

#[tauri::command]
pub async fn auto_sequence(app: AppHandle, doc: String) -> CmdResult<DocState> {
    with_doc(&app, &doc, "auto_sequence", |s| {
        s.engine.auto_sequence().map_err(err)?;
        Ok(s.doc_state())
    })
    .await
}

/// Record that the `.kas` bytes of `revision` (latest `save_kas` when null) were written to
/// a file named `name` (clears the dirty marker).
#[tauri::command]
pub async fn mark_saved(
    app: AppHandle,
    doc: String,
    revision: Option<u64>,
    name: Option<String>,
) -> CmdResult<DocState> {
    with_doc(&app, &doc, "mark_saved", move |s| {
        s.mark_saved(revision, name.map(|n| base_name(&n).to_string()));
        Ok(s.doc_state())
    })
    .await
}

// ----- stitches & analysis ---------------------------------------------------------------

/// Planned pattern frame (see [`crate::framing`]).
#[tauri::command]
pub async fn pattern(app: AppHandle, doc: String) -> CmdResult<Response> {
    with_doc(&app, &doc, "pattern", |s| {
        let p = s.engine.stitch_pattern().map_err(err)?;
        pattern_frame(s.engine.revision(), &p)
    })
    .await
}

/// Pattern frame as it would be after `command` (document unchanged).
#[tauri::command]
pub async fn preview_pattern(app: AppHandle, doc: String, command: Command) -> CmdResult<Response> {
    with_doc(&app, &doc, "preview_pattern", move |s| {
        let p = s.engine.preview_pattern(command).map_err(err)?;
        pattern_frame(s.engine.revision(), &p)
    })
    .await
}

/// One object's stitches: bare 12-byte records (color block 0).
#[tauri::command]
pub async fn object_stitches(app: AppHandle, doc: String, id: ObjectId) -> CmdResult<Response> {
    with_doc(&app, &doc, "object_stitches", move |s| {
        s.engine.object_buffer(id).map(Response::new).map_err(err)
    })
    .await
}

#[tauri::command]
pub async fn object_outlines(app: AppHandle, doc: String, id: ObjectId) -> CmdResult<Vec<Polyline>> {
    with_doc(&app, &doc, "object_outlines", move |s| s.engine.object_outlines(id).map_err(err)).await
}

/// `{ [id]: Rect }`.
#[tauri::command]
pub async fn object_bounds(app: AppHandle, doc: String) -> CmdResult<Map<String, Value>> {
    with_doc(&app, &doc, "object_bounds", |s| {
        let mut map = Map::new();
        for (id, rect) in s.engine.object_bounds().map_err(err)? {
            map.insert(id.to_string(), serde_json::to_value(rect).map_err(err)?);
        }
        Ok(map)
    })
    .await
}

#[tauri::command]
pub async fn hit_test(
    app: AppHandle,
    doc: String,
    point: Point,
    tolerance: f64,
) -> CmdResult<Option<ObjectId>> {
    with_doc(&app, &doc, "hit_test", move |s| s.engine.hit_test(point, tolerance).map_err(err)).await
}

#[tauri::command]
pub async fn objects_in_rect(app: AppHandle, doc: String, rect: Rect) -> CmdResult<Vec<ObjectId>> {
    with_doc(&app, &doc, "objects_in_rect", move |s| s.engine.objects_in_rect(rect).map_err(err)).await
}

#[tauri::command]
pub async fn stats(app: AppHandle, doc: String) -> CmdResult<DesignStats> {
    with_doc(&app, &doc, "stats", |s| s.engine.stats().map_err(err)).await
}

#[tauri::command]
pub async fn validate(app: AppHandle, doc: String) -> CmdResult<Vec<Warning>> {
    with_doc(&app, &doc, "validate", |s| s.engine.validate().map_err(err)).await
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
    let doc = doc_header(&request)?;
    let name = name_header(&request)?;
    let bytes = raw_body(&request)?;
    with_doc(&app, &doc, "open_file", move |s| open_bytes(s, &name, &bytes)).await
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
pub async fn save_kas(app: AppHandle, doc: String) -> CmdResult<Response> {
    with_doc(&app, &doc, "save_kas", |s| {
        let bytes = s.engine.save_kas().map_err(err)?;
        let revision = s.record_save();
        frame(&serde_json::json!({ "revision": revision }), &bytes).map(Response::new)
    })
    .await
}

#[tauri::command]
pub async fn export_machine(app: AppHandle, doc: String, format: Format) -> CmdResult<Response> {
    with_doc(&app, &doc, "export_machine", move |s| s.engine.export(format).map(Response::new).map_err(err))
        .await
}

#[tauri::command]
pub async fn render_png(app: AppHandle, doc: String, options: RenderOptions) -> CmdResult<Response> {
    with_doc(&app, &doc, "render_png", move |s| s.engine.render_png(&options).map(Response::new).map_err(err))
        .await
}

#[tauri::command]
pub async fn import_svg(
    app: AppHandle,
    doc: String,
    svg: String,
    options: SvgImportOptions,
) -> CmdResult<Vec<ObjectId>> {
    with_doc(&app, &doc, "import_svg", move |s| s.engine.import_svg(&svg, &options).map_err(err)).await
}

/// Auto-digitize: raw image bytes in the body, options JSON in `x-kasnak-options`.
#[tauri::command]
pub async fn auto_digitize(app: AppHandle, request: Request<'_>) -> CmdResult<Vec<ObjectId>> {
    let doc = doc_header(&request)?;
    let bytes = raw_body(&request)?;
    let options: AutoDigitizeOptions = serde_json::from_value(options_header(&request)?)
        .map_err(|e| format!("bad auto-digitize options: {e}"))?;
    with_doc(&app, &doc, "auto_digitize", move |s| s.engine.auto_digitize(&bytes, &options).map_err(err))
        .await
}

/// Image facts for the auto-digitize dialog (`EngineApi.analyzeImage`): raw image bytes in the
/// body. Does not touch the document, so it never waits for the engine lock.
#[tauri::command]
pub async fn analyze_image(request: Request<'_>) -> CmdResult<kasnak_image::ImageInfo> {
    let bytes = raw_body(&request)?;
    blocking("analyze_image", move || kasnak_image::analyze_image(&bytes).map_err(err)).await
}

// ----- documents / tabs (PLAN.md D-39) ---------------------------------------------------

/// Open documents and the active one.
#[derive(Debug, Clone, Serialize)]
pub struct DocumentList {
    pub documents: Vec<String>,
    pub active: String,
}

fn document_list_of(docs: &Documents) -> DocumentList {
    DocumentList { documents: docs.ids(), active: docs.active_id() }
}

#[tauri::command]
pub async fn document_list(app: AppHandle) -> CmdResult<DocumentList> {
    Ok(document_list_of(&app.state::<Documents>()))
}

/// A new, empty document (own engine and undo history); returns its id. Not activated.
#[tauri::command]
pub async fn create_document(app: AppHandle) -> CmdResult<String> {
    let doc = app.state::<Documents>().create();
    crate::session::log_call("create_document", std::time::Instant::now(), None);
    Ok(doc.id.clone())
}

/// `doc` became the active tab (AI assistant / MCP target, Rust-side window title).
#[tauri::command]
pub async fn activate_document(app: AppHandle, doc: String) -> CmdResult<()> {
    let entry = app.state::<Documents>().activate(&doc)?;
    let session = entry.session.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    crate::session::refresh_chrome(&app, &entry, &session);
    Ok(())
}

/// Close `doc` and free its engine (never the last open document). Its autosave goes too:
/// the UI only closes a tab after the user saved or discarded it.
#[tauri::command]
pub async fn close_document(app: AppHandle, doc: String) -> CmdResult<()> {
    app.state::<Documents>().close(&doc)?;
    crate::host::forget_autosave(&app, &doc);
    Ok(())
}

// ----- EMB preview (D-34) and design assets / tracing backdrop (D-36) --------------------

#[derive(Serialize)]
struct EmbHeader {
    title: Option<String>,
    author: Option<String>,
    subject: Option<String>,
    comments: Option<String>,
    created: Option<String>,
    modified: Option<String>,
    #[serde(rename = "hasPreview")]
    has_preview: bool,
}

/// EMB properties and preview (`EngineApi.readEmb`): raw file bytes in the body; returns a frame
/// `{title, author, subject, comments, created, modified, hasPreview}` + preview JPEG bytes.
/// Never touches a document.
#[tauri::command]
pub async fn read_emb(request: Request<'_>) -> CmdResult<Response> {
    let bytes = raw_body(&request)?;
    blocking("read_emb", move || {
        let info = Engine::read_emb(&bytes).map_err(err)?;
        let header = EmbHeader {
            title: info.title,
            author: info.author,
            subject: info.subject,
            comments: info.comments,
            created: info.created,
            modified: info.modified,
            has_preview: info.preview_jpeg.is_some(),
        };
        frame(&header, info.preview_jpeg.as_deref().unwrap_or_default()).map(Response::new)
    })
    .await
}

/// Store image bytes as a design asset (`EngineApi.putAsset`): raw body, file name in
/// `x-kasnak-name`, document in `x-kasnak-doc`. Returns the content-addressed asset name.
#[tauri::command]
pub async fn put_asset(app: AppHandle, request: Request<'_>) -> CmdResult<String> {
    let doc = doc_header(&request)?;
    let name = name_header(&request).unwrap_or_default();
    let bytes = raw_body(&request)?;
    with_doc(&app, &doc, "put_asset", move |s| s.engine.put_asset(&bytes, base_name(&name)).map_err(err))
        .await
}

/// An asset's bytes (`EngineApi.getAsset`).
#[tauri::command]
pub async fn get_asset(app: AppHandle, doc: String, name: String) -> CmdResult<Response> {
    with_doc(&app, &doc, "get_asset", move |s| {
        s.engine
            .asset(&name)
            .map(|b| Response::new(b.as_ref().clone()))
            .ok_or_else(|| format!("no asset {name}"))
    })
    .await
}

/// Split `digitizeBackdropRegion` options into `AutoDigitizeOptions` and the colour tolerance
/// (ΔE76; `kasnak_image::DEFAULT_REGION_TOLERANCE` when absent).
pub fn region_options(options: Value) -> CmdResult<(AutoDigitizeOptions, f64)> {
    let mut options = match options {
        Value::Object(map) => map,
        Value::Null => Map::new(),
        _ => return Err("options must be an object".into()),
    };
    let tolerance = match options.remove("tolerance") {
        None | Some(Value::Null) => kasnak_image::DEFAULT_REGION_TOLERANCE,
        Some(v) => v.as_f64().filter(|t| t.is_finite()).ok_or("tolerance must be a number")?,
    };
    let options: AutoDigitizeOptions = serde_json::from_value(Value::Object(options))
        .map_err(|e| format!("bad auto-digitize options: {e}"))?;
    Ok((options, tolerance))
}

/// Digitize the backdrop region around `point` (`EngineApi.digitizeBackdropRegion`). `options`
/// is a partial `AutoDigitizeOptions` plus an optional `tolerance`. One undo step.
#[tauri::command]
pub async fn digitize_backdrop_region(
    app: AppHandle,
    doc: String,
    point: Point,
    options: Value,
) -> CmdResult<Vec<ObjectId>> {
    let (options, tolerance) = region_options(options)?;
    with_doc(&app, &doc, "digitize_backdrop_region", move |s| {
        s.engine.digitize_backdrop_region(point, &options, tolerance).map_err(err)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::framing::split_frame;
    use kasnak_core::{CmdKind, StitchCmd, Thread};

    #[test]
    fn region_options_default_and_explicit_tolerance() {
        let (o, t) = region_options(serde_json::json!({ "max_colors": 3 })).unwrap();
        assert_eq!(t, kasnak_image::DEFAULT_REGION_TOLERANCE);
        assert_eq!(o.max_colors, 3);
        let (_, t) = region_options(serde_json::json!({ "tolerance": 20.5 })).unwrap();
        assert_eq!(t, 20.5);
        assert!(region_options(Value::Null).is_ok());
        assert!(region_options(serde_json::json!({ "tolerance": "x" })).is_err());
        assert!(region_options(serde_json::json!([1])).is_err());
    }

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
