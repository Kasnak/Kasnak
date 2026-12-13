//! Engine commands (`EngineApi` over Tauri IPC).
//!
//! Command names match the `EngineApi` methods in snake_case. JSON arguments/results mirror
//! `@kasnak/engine-api`; stitch data travels as binary (`tauri::ipc::Response`), see
//! [`crate::framing`]. All work runs on blocking worker threads via [`with_doc`]; every document command takes the document id (`doc`, or the
//! `x-kasnak-doc` header for raw-body requests).

use crate::framing::{STITCH_RECORD_BYTES, base_name, frame};
use crate::host::{doc_header, name_header, options_header, raw_body};
use crate::session::{CmdResult, DocState, Documents, blocking, with_doc};
use kasnak_core::{Command, MachineProfile, ObjectId, Path, Point, Polyline, Rect, StitchPattern};
use kasnak_engine::shaping::{self, BoolOp, JoinStyle};
use kasnak_engine::{
    AutoDigitizeOptions, ColorPreview, DensityGrid, DesignStats, Engine, ExportOptions, FontList, Format,
    MachineImportOptions, RenderOptions, SvgImportOptions, ThreadChart, Warning, encode_commands,
};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::sync::OnceLock;
use tauri::ipc::{Request, Response};
use tauri::{AppHandle, Manager};

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

/// JSON result serialised on the worker thread (avoids cloning large designs).
pub(crate) fn json_response<T: Serialize + ?Sized>(value: &T) -> CmdResult<Response> {
    serde_json::to_string(value).map(Response::new).map_err(err)
}

#[derive(Serialize)]
struct PatternHeader<'a> {
    revision: u64,
    threads: &'a [kasnak_core::Thread],
    commands: usize,
}

/// Frame a planned pattern: `{revision, threads, commands}` header + 12-byte records.
pub(crate) fn pattern_frame(revision: u64, pattern: &StitchPattern) -> CmdResult<Response> {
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

/// The stitching the finished piece shows (D-96: no underlay, travel or locks), as a pattern
/// frame; `command` (optional) as in `preview_pattern`. Document unchanged.
#[tauri::command]
pub async fn top_pattern(app: AppHandle, doc: String, command: Option<Command>) -> CmdResult<Response> {
    with_doc(&app, &doc, "top_pattern", move |s| {
        let p = s.engine.top_pattern(command).map_err(err)?;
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

/// Open or import a file: raw bytes in the body, file name in `x-kasnak-name`, optional
/// machine-file import options (`MachineImportOptions` JSON, IO-07) in `x-kasnak-options`.
/// `.kas` replaces the document; `.svg`, vector files and machine files are added.
#[tauri::command]
pub async fn open_file(app: AppHandle, request: Request<'_>) -> CmdResult<Vec<ObjectId>> {
    let doc = doc_header(&request)?;
    let name = name_header(&request)?;
    let options = parse_options::<MachineImportOptions>(options_header(&request)?, "import options")?;
    let bytes = raw_body(&request)?;
    with_doc(&app, &doc, "open_file", move |s| open_bytes_with(s, &name, &bytes, &options)).await
}

/// Partial options JSON (`null` / missing = defaults) of a `#[serde(default)]` options type.
pub fn parse_options<T: DeserializeOwned>(options: Value, what: &str) -> CmdResult<T> {
    let options = match options {
        Value::Null => Value::Object(Map::new()),
        v => v,
    };
    serde_json::from_value(options).map_err(|e| format!("bad {what}: {e}"))
}

/// Open or import `bytes` named `name` (`.kas` replaces the document and resets the saved state).
pub fn open_bytes(s: &mut crate::session::Session, name: &str, bytes: &[u8]) -> CmdResult<Vec<ObjectId>> {
    open_bytes_with(s, name, bytes, &MachineImportOptions::default())
}

/// [`open_bytes`] with machine-file import options (IO-07).
pub fn open_bytes_with(
    s: &mut crate::session::Session,
    name: &str,
    bytes: &[u8],
    options: &MachineImportOptions,
) -> CmdResult<Vec<ObjectId>> {
    let file_name = base_name(name).to_string();
    let ids = s.engine.import_file_with(&file_name, bytes, options).map_err(err)?;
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

/// Machine file of the design; `options.colorway` (K3, D-49) writes a colorway.
#[tauri::command]
pub async fn export_machine(
    app: AppHandle,
    doc: String,
    format: Format,
    options: Option<ExportOptions>,
) -> CmdResult<Response> {
    let options = options.unwrap_or_default();
    with_doc(&app, &doc, "export_machine", move |s| {
        s.engine.export_with(format, &options).map(Response::new).map_err(err)
    })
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
    let options = digitize_options(options_header(&request)?)?;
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

/// The documents to show as tabs: never the UI's scratch documents (never activated), so a
/// webview reload does not re-attach an import preview as a tab.
pub fn document_list_of(docs: &Documents) -> DocumentList {
    let active = docs.active().id.clone();
    let mut documents = docs.tab_ids();
    if !documents.contains(&active) {
        documents.insert(0, active.clone());
    }
    DocumentList { documents, active }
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
    // Fonts (K4, D-55: .kasfont, TrueType, OpenType) become embedded fonts, images backdrop assets.
    with_doc(&app, &doc, "put_asset", move |s| {
        crate::engine_k45::store_asset(&mut s.engine, &bytes, base_name(&name))
    })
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

// ----- geometry (EngineApi.geometry, D-46): pure shaping calls, nothing changes --------------
//
// Arguments arrive as one JSON **raw body** (`{op, a, b}`, `{path, distance, join}`, …) and are
// parsed straight into typed structs on the worker thread: Tauri's JSON arguments would first
// become a `serde_json::Value` tree, which costs several milliseconds for a 2,000-node path.
// Results are JSON text serialised on the worker thread. Engine errors come back as their
// English `Display` text.

/// A numeric argument that may arrive as `null`: JS serialises `NaN` / `±Infinity` as `null`,
/// so `None` is passed on as NaN and the engine answers with its own message.
fn number(value: Option<f64>) -> f64 {
    value.unwrap_or(f64::NAN)
}

/// Serialise an engine result (or its error text) as a JSON response.
pub fn geometry_json<T: Serialize>(result: kasnak_core::Result<T>) -> CmdResult<Response> {
    json_response(&result.map_err(err)?)
}

/// Parse a geometry request body (JSON text) into its typed arguments.
pub fn geometry_args<A: DeserializeOwned>(body: &[u8]) -> CmdResult<A> {
    serde_json::from_slice(body).map_err(|e| format!("bad geometry arguments: {e}"))
}

/// Run a pure shaping call on a blocking worker: parse `body`, call `f`, serialise the result.
async fn geometry_call<A, T, F>(name: &'static str, body: Vec<u8>, f: F) -> CmdResult<Response>
where
    A: DeserializeOwned,
    T: Serialize,
    F: FnOnce(A) -> kasnak_core::Result<T> + Send + 'static,
{
    blocking(name, move || geometry_json(f(geometry_args::<A>(&body)?))).await
}

/// `geometry.boolean` body.
#[derive(Deserialize)]
pub struct BooleanArgs {
    pub op: BoolOp,
    pub a: Path,
    pub b: Path,
}

/// `geometry.offset` body (`join` null / missing = round).
#[derive(Deserialize)]
pub struct OffsetArgs {
    pub path: Path,
    pub distance: Option<f64>,
    pub join: Option<JoinStyle>,
}

/// `geometry.simplify` body.
#[derive(Deserialize)]
pub struct SimplifyArgs {
    pub path: Path,
    pub tolerance: Option<f64>,
}

/// `geometry.breakApart` body.
#[derive(Deserialize)]
pub struct PathArgs {
    pub path: Path,
}

/// `geometry.divide` body.
#[derive(Deserialize)]
pub struct DivideArgs {
    pub paths: Vec<Path>,
    pub overlap: Option<f64>,
}

/// `geometry.knife` body.
#[derive(Deserialize)]
pub struct KnifeArgs {
    pub path: Path,
    pub line: Vec<Point>,
    pub overlap: Option<f64>,
}

/// `geometry.outline(ids)`: the area covered by objects of document `doc` (one path).
#[tauri::command]
pub async fn geometry_outline(app: AppHandle, doc: String, ids: Vec<ObjectId>) -> CmdResult<Response> {
    with_doc(&app, &doc, "geometry_outline", move |s| geometry_json(s.engine.outline_of(&ids))).await
}

/// `geometry.boolean(op, a, b)`: raw JSON body `{op, a, b}` → `Path`.
#[tauri::command]
pub async fn geometry_boolean(request: Request<'_>) -> CmdResult<Response> {
    let body = raw_body(&request)?;
    geometry_call("geometry_boolean", body, |a: BooleanArgs| shaping::boolean(a.op, &a.a, &a.b)).await
}

/// `geometry.offset(path, distance, join?)`: raw JSON body `{path, distance, join}` → `Path`.
#[tauri::command]
pub async fn geometry_offset(request: Request<'_>) -> CmdResult<Response> {
    let body = raw_body(&request)?;
    geometry_call("geometry_offset", body, |a: OffsetArgs| {
        shaping::offset(&a.path, number(a.distance), a.join.unwrap_or_default())
    })
    .await
}

/// `geometry.simplify(path, tolerance)`: raw JSON body `{path, tolerance}` → `Path`.
#[tauri::command]
pub async fn geometry_simplify(request: Request<'_>) -> CmdResult<Response> {
    let body = raw_body(&request)?;
    geometry_call("geometry_simplify", body, |a: SimplifyArgs| {
        shaping::simplify(&a.path, number(a.tolerance))
    })
    .await
}

/// `geometry.breakApart(path)`: raw JSON body `{path}` → `Path[]`.
#[tauri::command]
pub async fn geometry_break_apart(request: Request<'_>) -> CmdResult<Response> {
    let body = raw_body(&request)?;
    geometry_call("geometry_break_apart", body, |a: PathArgs| shaping::break_apart(&a.path)).await
}

/// `geometry.divide(paths, overlap)`: raw JSON body `{paths, overlap}` → `Path[]` (one per input).
#[tauri::command]
pub async fn geometry_divide(request: Request<'_>) -> CmdResult<Response> {
    let body = raw_body(&request)?;
    geometry_call("geometry_divide", body, |a: DivideArgs| shaping::divide(&a.paths, number(a.overlap))).await
}

/// `geometry.knife(path, line, overlap)`: raw JSON body `{path, line, overlap}` → `Path[]`.
#[tauri::command]
pub async fn geometry_knife(request: Request<'_>) -> CmdResult<Response> {
    let body = raw_body(&request)?;
    geometry_call("geometry_knife", body, |a: KnifeArgs| shaping::knife(&a.path, &a.line, number(a.overlap)))
        .await
}

// ----- density map (EngineApi.densityGrid, CV-23) and colour preview (AD-04) ----------------

#[derive(Serialize)]
struct DensityHeader {
    origin: Point,
    cell: f64,
    cols: u32,
    rows: u32,
}

/// Frame a density grid: `{origin, cell, cols, rows}` header + `cols × rows` layer bytes
/// (row-major), so the layers never travel as a JSON number array.
pub fn density_frame(grid: &DensityGrid) -> CmdResult<Vec<u8>> {
    let cells = grid.cols as usize * grid.rows as usize;
    if grid.layers.len() != cells {
        return Err(format!("density grid has {} layers for {cells} cells", grid.layers.len()));
    }
    let header = DensityHeader { origin: grid.origin, cell: grid.cell, cols: grid.cols, rows: grid.rows };
    frame(&header, &grid.layers)
}

/// `densityGrid(cell)`: thread layers of document `doc` on a grid of `cell` mm, as a frame
/// (see [`density_frame`]).
#[tauri::command]
pub async fn density_grid(app: AppHandle, doc: String, cell: Option<f64>) -> CmdResult<Response> {
    with_doc(&app, &doc, "density_grid", move |s| {
        let grid = s.engine.density_grid(number(cell)).map_err(err)?;
        density_frame(&grid).map(Response::new)
    })
    .await
}

#[derive(Serialize)]
struct ColorPreviewHeader<'a> {
    width_px: u32,
    height_px: u32,
    palette: &'a [String],
    thread_names: &'a [String],
}

/// Frame a colour preview: `{width_px, height_px, palette, thread_names}` header + PNG bytes.
pub fn color_preview_frame(preview: &ColorPreview) -> CmdResult<Vec<u8>> {
    let header = ColorPreviewHeader {
        width_px: preview.width_px,
        height_px: preview.height_px,
        palette: &preview.palette,
        thread_names: &preview.thread_names,
    };
    frame(&header, &preview.png)
}

/// Partial `AutoDigitizeOptions` JSON (`null` = defaults).
pub fn digitize_options(options: Value) -> CmdResult<AutoDigitizeOptions> {
    let options = match options {
        Value::Null => Value::Object(Map::new()),
        v => v,
    };
    serde_json::from_value(options).map_err(|e| format!("bad auto-digitize options: {e}"))
}

/// `previewColors(image, options)`: raw image bytes in the body, partial `AutoDigitizeOptions`
/// JSON in `x-kasnak-options`; returns a frame (see [`color_preview_frame`]). Uses the
/// session's user charts (`preview_colors_with_user_charts`, D-51) but no document, so it never
/// waits for an engine lock.
#[tauri::command]
pub async fn preview_colors(app: AppHandle, request: Request<'_>) -> CmdResult<Response> {
    let bytes = raw_body(&request)?;
    let options = digitize_options(options_header(&request)?)?;
    let charts = app.state::<Documents>().user_charts();
    blocking("preview_colors", move || {
        let preview = crate::engine_k3::preview_with_charts(&charts, &bytes, &options)?;
        color_preview_frame(&preview).map(Response::new)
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

    // ----- waves K1 / K2 ------------------------------------------------------------------

    use kasnak_core::{FillParams, Object, Shape, StitchKind};

    fn json(resp: Response) -> Value {
        match tauri::ipc::IpcResponse::body(resp).unwrap() {
            tauri::ipc::InvokeResponseBody::Json(json) => serde_json::from_str(&json).unwrap(),
            tauri::ipc::InvokeResponseBody::Raw(_) => panic!("expected a JSON body"),
        }
    }

    fn fill_square(x: f64, y: f64, size: f64) -> Object {
        Object::new(
            Shape::Path { path: Path::rect(x, y, size, size) },
            StitchKind::Fill(FillParams::default()),
            0,
        )
    }

    #[test]
    fn geometry_results_are_ts_shaped_json_and_errors_are_engine_text() {
        // Arguments exactly as the TS adapter sends them.
        let a: Path =
            serde_json::from_value(serde_json::to_value(Path::rect(0.0, 0.0, 10.0, 10.0)).unwrap()).unwrap();
        let b = Path::rect(5.0, 5.0, 10.0, 10.0);
        let op: BoolOp = serde_json::from_value(serde_json::json!("union")).unwrap();
        let v = json(geometry_json(shaping::boolean(op, &a, &b)).unwrap());
        let nodes = v["subpaths"][0]["nodes"].as_array().unwrap();
        assert_eq!(nodes.len(), 8, "L-shaped union of two squares: {v}");
        assert_eq!(nodes[0]["kind"], "corner");
        assert!(nodes[0]["p"]["x"].is_number() && v["subpaths"][0]["closed"] == true);

        let pieces = json(geometry_json(shaping::break_apart(&Path::rect(0.0, 0.0, 1.0, 1.0))).unwrap());
        assert_eq!(pieces.as_array().unwrap().len(), 1);
        let join: JoinStyle = serde_json::from_value(serde_json::json!("miter")).unwrap();
        assert!(geometry_json(shaping::offset(&a, 1.0, join)).is_ok());

        // NaN arrives as null from JS and reaches the engine, which explains the problem.
        let e =
            geometry_json(shaping::offset(&a, number(None), JoinStyle::Round)).err().expect("NaN distance");
        assert!(e.starts_with("invalid input:") && e.contains("offset distance"), "{e}");
        let e =
            geometry_json(shaping::knife(&a, &[Point::new(1.0, 1.0)], 0.2)).err().expect("one-point knife");
        assert!(e.contains("knife line"), "{e}");
    }

    /// Request bodies exactly as `desktopGeometry` in the TS adapter encodes them.
    #[test]
    fn geometry_bodies_parse_into_typed_arguments() {
        let sq = serde_json::to_value(Path::rect(0.0, 0.0, 10.0, 10.0)).unwrap();
        let body = |v: Value| v.to_string().into_bytes();
        let b: BooleanArgs =
            geometry_args(&body(serde_json::json!({ "op": "xor", "a": sq, "b": sq }))).unwrap();
        assert_eq!(b.op, BoolOp::Xor);
        let o: OffsetArgs = geometry_args(&body(serde_json::json!({ "path": sq, "distance": 2.5 }))).unwrap();
        assert_eq!((o.distance, o.join), (Some(2.5), None), "missing join = default (round)");
        // JSON.stringify(NaN) = null: the engine sees NaN and explains.
        let o: OffsetArgs =
            geometry_args(&body(serde_json::json!({ "path": sq, "distance": null, "join": "bevel" })))
                .unwrap();
        assert_eq!(o.join, Some(JoinStyle::Bevel));
        let e = geometry_json(shaping::offset(&o.path, number(o.distance), o.join.unwrap_or_default()))
            .err()
            .expect("NaN distance");
        assert!(e.contains("offset distance"), "{e}");
        let s: SimplifyArgs =
            geometry_args(&body(serde_json::json!({ "path": sq, "tolerance": 0.2 }))).unwrap();
        assert_eq!(s.tolerance, Some(0.2));
        let d: DivideArgs =
            geometry_args(&body(serde_json::json!({ "paths": [sq, sq], "overlap": 0.3 }))).unwrap();
        assert_eq!(d.paths.len(), 2);
        let k: KnifeArgs = geometry_args(&body(
            serde_json::json!({ "path": sq, "line": [{ "x": 0, "y": 5 }, { "x": 10, "y": 5 }], "overlap": 0.2 }),
        ))
        .unwrap();
        assert_eq!(k.line.len(), 2);
        let pieces = json(geometry_json(shaping::knife(&k.path, &k.line, number(k.overlap))).unwrap());
        assert_eq!(pieces.as_array().unwrap().len(), 2);
        // Bad bodies are readable errors.
        let e = geometry_args::<BooleanArgs>(b"{\"op\":\"weld\"}").err().expect("unknown op");
        assert!(e.starts_with("bad geometry arguments:") && e.contains("weld"), "{e}");
        assert!(geometry_args::<PathArgs>(b"not json").is_err());
    }

    #[test]
    fn density_grid_travels_as_a_binary_frame() {
        let mut engine = Engine::new();
        engine.apply(Command::AddObject { object: fill_square(0.0, 0.0, 20.0), index: None }).unwrap();
        let grid = engine.density_grid(1.0).unwrap();
        assert!(grid.cols > 0 && grid.rows > 0);
        let bytes = density_frame(&grid).unwrap();
        let (header, layers) = split_frame(&bytes).unwrap();
        let h: Value = serde_json::from_str(header).unwrap();
        assert_eq!(h["cols"], grid.cols);
        assert_eq!(h["rows"], grid.rows);
        assert_eq!(h["cell"], grid.cell);
        assert_eq!(h["origin"]["x"], grid.origin.x);
        assert_eq!(layers, grid.layers.as_slice());
        assert!(layers.iter().any(|&l| l >= 2), "a fill reads about two layers");
        // Empty design: empty grid, still a valid frame.
        let empty = Engine::new().density_grid(1.0).unwrap();
        let empty_bytes = density_frame(&empty).unwrap();
        let (_, layers) = split_frame(&empty_bytes).unwrap();
        assert!(layers.is_empty());
        let bad = DensityGrid { cols: 2, rows: 2, layers: vec![1], ..Default::default() };
        assert!(density_frame(&bad).is_err());
    }

    #[test]
    fn color_preview_png_is_binary_and_options_pass_through() {
        // A real PNG from the engine's own renderer: a filled square on white.
        let mut engine = Engine::new();
        engine.apply(Command::AddObject { object: fill_square(0.0, 0.0, 30.0), index: None }).unwrap();
        let png = engine
            .render_png(&RenderOptions { width_px: 120, height_px: 120, ..Default::default() })
            .unwrap();
        let options = digitize_options(serde_json::json!({
            "max_colors": 2,
            "crop": { "x": 0, "y": 0, "width": 100, "height": 120 },
            "brightness": 0.1,
            "contrast": 0.2,
            "sharpen": 0.3,
            "thread_chart": null,
            "region_mode": "outline_run",
            "some_future_field": true
        }))
        .unwrap();
        assert_eq!(options.max_colors, 2);
        assert_eq!(options.crop.map(|c| c.width), Some(100.0));
        assert_eq!((options.brightness, options.contrast, options.sharpen), (0.1, 0.2, 0.3));
        assert_eq!(options.region_mode, kasnak_engine::RegionMode::OutlineRun);
        assert_eq!(digitize_options(Value::Null).unwrap(), AutoDigitizeOptions::default());
        assert!(digitize_options(serde_json::json!({ "region_mode": "bogus" })).is_err());

        let preview = Engine::preview_colors(&png, &options).unwrap();
        let bytes = color_preview_frame(&preview).unwrap();
        let (header, payload) = split_frame(&bytes).unwrap();
        let h: Value = serde_json::from_str(header).unwrap();
        assert_eq!(h["width_px"], preview.width_px);
        assert_eq!(h["palette"].as_array().unwrap().len(), preview.palette.len());
        assert!(h.get("png").is_none(), "the PNG never travels as a JSON number array");
        assert_eq!(&payload[1..4], b"PNG");
        assert_eq!(payload, preview.png.as_slice());
        // Thread-chart matching and region modes pass through region_options too.
        let (o, _) =
            region_options(serde_json::json!({ "region_mode": "satin", "thread_chart": "x" })).unwrap();
        assert_eq!(o.region_mode, kasnak_engine::RegionMode::Satin);
        assert_eq!(o.thread_chart.as_deref(), Some("x"));
    }

    /// Commands and fields added in waves K1/K2 survive the JSON path UI → Rust → UI.
    #[test]
    fn k1_k2_commands_and_fields_pass_through() {
        let mut engine = Engine::new();
        let square = fill_square(0.0, 0.0, 10.0);
        let id = square.id;
        engine.apply(Command::AddObject { object: square.clone(), index: None }).unwrap();
        let mut object = serde_json::to_value(&square).unwrap();
        object["angle_lines"] = serde_json::json!([[{ "x": 0.0, "y": 0.0 }, { "x": 10.0, "y": 10.0 }]]);
        object["remove_overlaps"] = true.into();
        object["connector"] = "trim".into();
        object["stitch"]["random_offset"] = 0.25.into();
        let group = serde_json::json!({
            "id": "6f1c1d4e-2d1e-4a40-9d55-1f8f3f0f7a10", "name": "Petals", "parent": null,
            "members": [id.to_string()], "collapsed": true
        });
        let mut settings = serde_json::to_value(&engine.design().settings).unwrap();
        settings["custom_hoop"] = serde_json::json!({ "id": "my-oval", "name": "Oval", "width": 140.0, "height": 200.0, "shape": "oval" });
        settings["hoop"] = "my-oval".into();
        settings["start"] = serde_json::json!({ "type": "centre" });
        settings["end"] = serde_json::json!({ "type": "point", "at": { "x": 5.0, "y": 6.0 } });
        settings["travel_length"] = 3.5.into();
        for command in [
            serde_json::json!({ "type": "update_object", "object": object }),
            serde_json::json!({ "type": "set_groups", "groups": [group] }),
            serde_json::json!({ "type": "set_guides", "guides": [{ "orientation": "vertical", "position": 12.5 }] }),
            serde_json::json!({ "type": "set_settings", "settings": settings }),
        ] {
            let cmd: Command =
                serde_json::from_value(command.clone()).unwrap_or_else(|e| panic!("{command}: {e}"));
            engine.apply(cmd).unwrap();
        }
        let design = serde_json::to_value(engine.design()).unwrap();
        let o = &design["objects"][0];
        assert_eq!(o["angle_lines"][0][1]["x"], 10.0);
        assert_eq!(o["remove_overlaps"], true);
        assert_eq!(o["connector"], "trim");
        assert_eq!(o["stitch"]["random_offset"], 0.25);
        assert_eq!(design["groups"][0]["name"], "Petals");
        assert_eq!(design["groups"][0]["members"][0], id.to_string());
        assert_eq!(design["guides"][0], serde_json::json!({ "orientation": "vertical", "position": 12.5 }));
        assert_eq!(design["settings"]["custom_hoop"]["shape"], "oval");
        assert_eq!(design["settings"]["start"]["type"], "centre");
        assert_eq!(design["settings"]["end"]["at"]["y"], 6.0);
        assert_eq!(design["settings"]["travel_length"], 3.5);
    }

    /// D-47 timings of the Rust half of the IPC round trip (argument JSON → engine → result
    /// JSON / frame). Run: `cargo test -p kasnak-desktop --release -- --ignored --nocapture timing`.
    #[test]
    #[ignore]
    fn timing_geometry_and_density() {
        use std::time::Instant;
        // 2,000-node closed shapes: a smooth circle, a smooth 8-petal flower and a worst-case
        // saw-tooth (a sharp corner at every node); B overlaps A, shifted right.
        let shape = |kind: &str, n: usize, scale: f64, cx: f64| -> Path {
            let pts: Vec<Point> = (0..n)
                .map(|i| {
                    let t = i as f64 / n as f64 * std::f64::consts::TAU;
                    let r = match kind {
                        "circle" => 40.0,
                        "flower" => 32.0 + 8.0 * (8.0 * t).cos(),
                        _ => {
                            if i % 2 == 0 {
                                40.0
                            } else {
                                38.0
                            }
                        }
                    } * scale;
                    Point::new(cx + r * t.cos(), r * t.sin())
                })
                .collect();
            Path::polyline(&pts, true)
        };
        let time = |label: &str, f: &mut dyn FnMut()| {
            f();
            let n = 20;
            let t = Instant::now();
            for _ in 0..n {
                f();
            }
            eprintln!("{label}: {:.2} ms", t.elapsed().as_secs_f64() * 1000.0 / n as f64);
        };
        // Body text → typed arguments → engine → result JSON text, exactly as the commands do
        // (the JS side adds JSON.stringify / JSON.parse of the same text and the transfer).
        fn run<A: DeserializeOwned, T: Serialize>(body: &str, f: impl FnOnce(A) -> kasnak_core::Result<T>) {
            let _ = geometry_json(f(geometry_args::<A>(body.as_bytes()).unwrap())).unwrap();
        }
        for kind in ["circle", "flower", "sawtooth"] {
            let (a, b) = (shape(kind, 2000, 1.0, 0.0), shape(kind, 2000, 0.75, 25.0));
            let union = serde_json::json!({ "op": "union", "a": a, "b": b }).to_string();
            let subtract = serde_json::json!({ "op": "subtract", "a": a, "b": b }).to_string();
            let grow = serde_json::json!({ "path": a, "distance": 1.0, "join": null }).to_string();
            let shrink = serde_json::json!({ "path": a, "distance": -1.0, "join": "miter" }).to_string();
            let simplify = serde_json::json!({ "path": a, "tolerance": 0.1 }).to_string();
            let single = serde_json::json!({ "path": a }).to_string();
            let divide = serde_json::json!({ "paths": [a, b], "overlap": 0.3 }).to_string();
            let line = [Point::new(-50.0, 1.0), Point::new(50.0, 2.0)];
            let knife = serde_json::json!({ "path": a, "line": line, "overlap": 0.3 }).to_string();
            eprintln!("--- {kind} (2,000 nodes, {} KB per path)", single.len() / 1024);
            time("  JSON only (parse one path + serialise it)", &mut || {
                run(&single, |x: PathArgs| Ok(x.path))
            });
            time("  boolean union", &mut || run(&union, |x: BooleanArgs| shaping::boolean(x.op, &x.a, &x.b)));
            time("  boolean subtract", &mut || {
                run(&subtract, |x: BooleanArgs| shaping::boolean(x.op, &x.a, &x.b))
            });
            let offset =
                |x: OffsetArgs| shaping::offset(&x.path, number(x.distance), x.join.unwrap_or_default());
            time("  offset +1 mm round", &mut || run(&grow, offset));
            time("  offset -1 mm miter", &mut || run(&shrink, offset));
            time("  simplify 0.1 mm", &mut || {
                run(&simplify, |x: SimplifyArgs| shaping::simplify(&x.path, 0.1))
            });
            time("  break apart", &mut || run(&single, |x: PathArgs| shaping::break_apart(&x.path)));
            time("  divide 0.3 mm", &mut || run(&divide, |x: DivideArgs| shaping::divide(&x.paths, 0.3)));
            time("  knife 0.3 mm", &mut || run(&knife, |x: KnifeArgs| shaping::knife(&x.path, &x.line, 0.3)));
        }

        // ~50k stitches: a grid of fills.
        let mut engine = Engine::new();
        let mut objects = 0;
        while engine.stitch_pattern().unwrap().stitch_count() < 50_000 {
            let (x, y) = ((objects % 6) as f64 * 22.0 - 60.0, (objects / 6) as f64 * 22.0 - 60.0);
            engine.apply(Command::AddObject { object: fill_square(x, y, 20.0), index: None }).unwrap();
            objects += 1;
        }
        let stitches = engine.stitch_pattern().unwrap().stitch_count();
        time(&format!("density grid 1 mm, {stitches} stitches, {objects} objects (frame)"), &mut || {
            let grid = engine.density_grid(1.0).unwrap();
            let _ = density_frame(&grid).unwrap();
        });
        time(&format!("density grid 0.5 mm, {stitches} stitches (frame)"), &mut || {
            let grid = engine.density_grid(0.5).unwrap();
            let _ = density_frame(&grid).unwrap();
        });
    }
}
