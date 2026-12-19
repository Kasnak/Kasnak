//! # kasnak-wasm
//!
//! WebAssembly bindings of the Kasnak engine for **Kasnak Web** (the lite edition, PLAN.md §10),
//! owned by the **web team**. The `.wasm` built from this crate runs inside a Web Worker; the
//! TypeScript adapter `@kasnak/engine-wasm` turns it into the shared `EngineApi`.
//!
//! ## Design
//! - One [`WasmEngine`] handle wraps a [`kasnak_engine::Engine`]. Each `EngineApi` engine call
//!   has one method (camelCase in JS).
//! - Structured data crosses the boundary as **JSON strings** (the serde JSON of the Rust types,
//!   which `packages/engine-api/src/types.ts` mirrors); binary data as `Uint8Array`.
//! - Planned patterns use one framed buffer (see [`frame_pattern`]): header + the 12-byte/command
//!   stitch buffer of `docs/contracts.md` + the threads JSON, so a pattern is one copy out of
//!   wasm memory and one transfer to the main thread.
//! - Errors become JS `Error` exceptions whose `name` tells the kind (`LimitError`,
//!   `ParseError`, `InvalidInputError`, `UnsupportedError`, ...) and whose `message` is readable.
//! - Web lite limits (objects/stitches) are enforced on `apply` only for changes that *grow* a
//!   design beyond a limit; opening files is never limited (see [`EngineCore::apply_json`]).
//! - A panic aborts the wasm instance (wasm32 has no unwinding). The panic message is kept for
//!   [`last_panic`] and logged with `console.error`; the worker then reports a fatal error and
//!   the adapter restarts the worker.
//!
//! Everything except the thin wasm-bindgen layer lives in [`EngineCore`] and is unit-tested
//! natively (`cargo test -p kasnak-wasm`).
//!
//! - Waves K1 / K2 (D-46): `geometry*` methods (pure shaping, JSON paths) and `densityGrid`
//!   (binary frame, see [`frame_density`]).
//! - Wave K3 (D-49…D-53): `openFile` / `exportMachine` take import / export options; `report`
//!   (request JSON + logo and mock-up bytes), `exportVector`, `importVector`, `setUserCharts`,
//!   `lastImportReport`, `parseThreadChart`, `conversionTable`, `upgradeDefaults` (see `k3.rs`).
//! - Waves K4 / K5 (D-54…D-61): fonts (`fontInfo`, `convertFont`, fonts through `putAsset`),
//!   `textToObjects`, `breakIntoColumns` (MA-16), `glyphLayout`, `exportRoster`, `hoopingPlan`, `hoopingPattern`,
//!   `exportHoopings`, `splitObjectAt`, `batchApplique`, `builtinMotifs`, `motifFromObject`
//!   (see `k45.rs`; file lists as [`frame_files`]).
//! - Wave Z (D-66): `simplifyDesign`, `makeSwatches` (both pure), `measure`, `cuts` (see `z.rs`).
//! - D-118: `convertStitches` (pure; see `z.rs`).
//! - Final look (D-96): `topPattern` (the top stitching, a pattern frame).
//! - Built-in fonts (D-63): the wasm32 build does not compile the converted built-in fonts in
//!   (kasnak-text `external-fonts`); the worker registers the `.kasfont` files with
//!   `registerBuiltinFont` before it reports ready (`builtinFontFiles`, `missingBuiltinFonts`).
//!
//! ## Limits / known gaps
//! - Auto-digitize, click-to-digitize and the colour preview (`previewColors`) are not exported
//!   (desktop only, PLAN.md D-23; keeps the image pipeline out of the `.wasm`).

mod core;
mod k3;
mod k45;
mod shaping;
#[cfg(test)]
mod tests;
mod tools;
mod z;

pub use crate::core::{
    DocState, EngineCore, Limits, PATTERN_FRAME_VERSION, PATTERN_HEADER_LEN, PATTERN_MAGIC, WebError,
    WebResult, decode_frame, frame_pattern,
};
pub use crate::k45::{frame_bytes, frame_files, is_font};
pub use crate::shaping::frame_density;
pub use crate::tools::{WebToolOutput, base64_encode, parse_tool_options};

use std::sync::Mutex;
use wasm_bindgen::prelude::*;

type JsResult<T> = Result<T, JsValue>;

/// Convert a [`WebError`] into a JS `Error` with `name` set.
fn js_error(e: WebError) -> JsValue {
    let err = js_sys::Error::new(&e.message);
    err.set_name(e.name);
    err.into()
}

fn js<T>(r: WebResult<T>) -> JsResult<T> {
    r.map_err(js_error)
}

static LAST_PANIC: Mutex<Option<String>> = Mutex::new(None);

/// Message of the last Rust panic in this instance, if any (the instance is unusable after it).
#[wasm_bindgen(js_name = lastPanic)]
pub fn last_panic() -> Option<String> {
    LAST_PANIC.lock().ok().and_then(|g| g.clone())
}

/// Testing only: panic inside the module, to exercise the worker's crash recovery.
#[wasm_bindgen(js_name = debugPanic)]
pub fn debug_panic() {
    panic!("debug panic requested (crash-recovery test)");
}

/// Version of this crate (the Kasnak version).
#[wasm_bindgen(js_name = engineVersion)]
pub fn engine_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

// ----- built-in fonts (D-63) ---------------------------------------------------------------
// The web build does not compile the converted built-in fonts in: the worker fetches the
// `.kasfont` files next to the `.wasm` and registers them before it reports ready.

/// Whether the built-in fonts are compiled into this module (native builds: yes; web: no).
#[wasm_bindgen(js_name = fontsBundled)]
pub fn fonts_bundled() -> bool {
    kasnak_text::BUILTIN_FONTS_BUNDLED
}

/// `[[name, file], …]` JSON: the built-in font files the host must register.
#[wasm_bindgen(js_name = builtinFontFiles)]
pub fn builtin_font_files() -> String {
    serde_json::to_string(&kasnak_text::builtin_font_files()).unwrap_or_else(|_| "[]".into())
}

/// Register the `.kasfont` file of built-in font `name` (all engines of this module use it).
#[wasm_bindgen(js_name = registerBuiltinFont)]
pub fn register_builtin_font(name: &str, bytes: &[u8]) -> JsResult<()> {
    js(kasnak_text::register_builtin_font(name, bytes).map_err(WebError::from))
}

/// `string[]` JSON: built-in fonts not available yet.
#[wasm_bindgen(js_name = missingBuiltinFonts)]
pub fn missing_builtin_fonts() -> String {
    serde_json::to_string(&kasnak_text::missing_builtin_fonts()).unwrap_or_else(|_| "[]".into())
}

/// `[[name, file], …]` JSON: the large fonts (Chinese, Japanese, Korean) the host loads when a text
/// asks for one.
#[wasm_bindgen(js_name = onDemandFontFiles)]
pub fn on_demand_font_files() -> String {
    serde_json::to_string(&kasnak_text::on_demand_font_files()).unwrap_or_else(|_| "[]".into())
}

/// `string[]` JSON: large fonts asked for since the last call and not registered yet.
#[wasm_bindgen(js_name = takeWantedFonts)]
pub fn take_wanted_fonts() -> String {
    serde_json::to_string(&kasnak_text::take_wanted_fonts()).unwrap_or_else(|_| "[]".into())
}

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = console, js_name = error)]
    fn console_error(s: &str);
}

/// Runs once when the module is instantiated: install a panic hook that records the message
/// for [`last_panic`] and logs it (wasm32 aborts on panic, so this is all we get).
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen(start)]
fn start() {
    std::panic::set_hook(Box::new(|info| {
        let msg = info.to_string();
        if let Ok(mut g) = LAST_PANIC.lock() {
            *g = Some(msg.clone());
        }
        console_error(&format!("kasnak-wasm panicked: {msg}"));
    }));
}

/// The engine handle exported to JS.
#[wasm_bindgen]
pub struct WasmEngine {
    core: EngineCore,
}

impl Default for WasmEngine {
    fn default() -> Self {
        WasmEngine::new()
    }
}

#[wasm_bindgen]
impl WasmEngine {
    /// Engine with an empty design and no limits.
    #[wasm_bindgen(constructor)]
    pub fn new() -> WasmEngine {
        WasmEngine { core: EngineCore::new() }
    }

    /// Web lite limits; `undefined` = unlimited.
    #[wasm_bindgen(js_name = setLimits)]
    pub fn set_limits(&mut self, max_stitches: Option<u32>, max_objects: Option<u32>) {
        self.core.set_limits(Limits {
            max_stitches: max_stitches.map(|n| n as usize),
            max_objects: max_objects.map(|n| n as usize),
        });
    }

    // ----- document --------------------------------------------------------------------

    /// `DocState` JSON.
    pub fn state(&self) -> JsResult<String> {
        js(self.core.state_json())
    }

    /// `Design` JSON.
    pub fn design(&self) -> JsResult<String> {
        js(self.core.design_json())
    }

    /// New empty design; `DocState` JSON.
    #[wasm_bindgen(js_name = newDesign)]
    pub fn new_design(&mut self) -> JsResult<String> {
        js(self.core.new_design())
    }

    /// Replace the document with a `Design` (JSON), clearing history (crash recovery);
    /// `DocState` JSON.
    #[wasm_bindgen(js_name = loadDesign)]
    pub fn load_design(&mut self, design: &str) -> JsResult<String> {
        js(self.core.load_design_json(design))
    }

    /// Apply a `Command` (JSON) as one undo step; `DocState` JSON.
    pub fn apply(&mut self, command: &str) -> JsResult<String> {
        js(self.core.apply_json(command))
    }

    pub fn undo(&mut self) -> JsResult<String> {
        js(self.core.undo())
    }

    pub fn redo(&mut self) -> JsResult<String> {
        js(self.core.redo())
    }

    #[wasm_bindgen(js_name = autoSequence)]
    pub fn auto_sequence(&mut self) -> JsResult<String> {
        js(self.core.auto_sequence())
    }

    // ----- stitches & analysis ---------------------------------------------------------

    /// Planned pattern as a frame (see [`frame_pattern`]).
    pub fn pattern(&mut self) -> JsResult<Vec<u8>> {
        js(self.core.pattern_frame())
    }

    /// Pattern after `command` (JSON) without changing the document, as a frame.
    #[wasm_bindgen(js_name = previewPattern)]
    pub fn preview_pattern(&mut self, command: &str) -> JsResult<Vec<u8>> {
        js(self.core.preview_pattern_frame(command))
    }

    /// The stitching the finished piece shows (D-96), as a frame; `command` JSON or empty.
    #[wasm_bindgen(js_name = topPattern)]
    pub fn top_pattern(&mut self, command: &str) -> JsResult<Vec<u8>> {
        js(self.core.top_pattern_frame(command))
    }

    /// One object's stitch buffer (12 bytes/command, color block 0).
    #[wasm_bindgen(js_name = objectStitches)]
    pub fn object_stitches(&mut self, id: &str) -> JsResult<Vec<u8>> {
        js(self.core.object_stitches(id))
    }

    /// `Polyline[]` JSON.
    #[wasm_bindgen(js_name = objectOutlines)]
    pub fn object_outlines(&mut self, id: &str) -> JsResult<String> {
        js(self.core.object_outlines_json(id))
    }

    /// `Record<ObjectId, Rect>` JSON.
    #[wasm_bindgen(js_name = objectBounds)]
    pub fn object_bounds(&mut self) -> JsResult<String> {
        js(self.core.object_bounds_json())
    }

    /// `ObjectId | null` JSON.
    #[wasm_bindgen(js_name = hitTest)]
    pub fn hit_test(&mut self, x: f64, y: f64, tolerance: f64) -> JsResult<String> {
        js(self.core.hit_test_json(x, y, tolerance))
    }

    /// `ObjectId[]` JSON.
    #[wasm_bindgen(js_name = objectsInRect)]
    pub fn objects_in_rect(&mut self, min_x: f64, min_y: f64, max_x: f64, max_y: f64) -> JsResult<String> {
        js(self.core.objects_in_rect_json(min_x, min_y, max_x, max_y))
    }

    /// `DesignStats` JSON.
    pub fn stats(&mut self) -> JsResult<String> {
        js(self.core.stats_json())
    }

    /// `Warning[]` JSON.
    pub fn validate(&mut self) -> JsResult<String> {
        js(self.core.validate_json())
    }

    // ----- catalogs --------------------------------------------------------------------

    /// `MachineProfile[]` JSON.
    pub fn machines(&self) -> JsResult<String> {
        js(EngineCore::machines_json())
    }

    /// `FabricProfile[]` JSON.
    pub fn fabrics(&self) -> JsResult<String> {
        js(EngineCore::fabrics_json())
    }

    /// `ThreadChart[]` JSON.
    #[wasm_bindgen(js_name = threadCharts)]
    pub fn thread_charts(&self) -> JsResult<String> {
        js(EngineCore::thread_charts_json())
    }

    /// `FontList` JSON (no system fonts on the web).
    pub fn fonts(&self) -> JsResult<String> {
        js(self.core.fonts_json())
    }

    // ----- files -----------------------------------------------------------------------

    /// Open/import a file by name with machine-file import options (`MachineImportOptions`
    /// JSON, empty = defaults); `ObjectId[]` JSON of the new objects.
    #[wasm_bindgen(js_name = openFile)]
    pub fn open_file(&mut self, file_name: &str, bytes: &[u8], options: &str) -> JsResult<String> {
        js(self.core.open_file_with(file_name, bytes, options))
    }

    /// The design as `.kas` bytes.
    #[wasm_bindgen(js_name = saveKas)]
    pub fn save_kas(&mut self) -> JsResult<Vec<u8>> {
        js(self.core.save_kas())
    }

    /// Machine file bytes; `format` is an extension such as `"dst"`, `options` `ExportOptions` JSON
    /// (`{ colorway }`; empty = main palette).
    #[wasm_bindgen(js_name = exportMachine)]
    pub fn export_machine(&mut self, format: &str, options: &str) -> JsResult<Vec<u8>> {
        js(self.core.export_machine_with(format, options))
    }

    /// PNG bytes; `options` is (partial) `RenderOptions` JSON.
    #[wasm_bindgen(js_name = renderPng)]
    pub fn render_png(&mut self, options: &str) -> JsResult<Vec<u8>> {
        js(self.core.render_png(options))
    }

    /// Import SVG text; `options` is (partial) `SvgImportOptions` JSON. `ObjectId[]` JSON.
    #[wasm_bindgen(js_name = importSvg)]
    pub fn import_svg(&mut self, svg: &str, options: &str) -> JsResult<String> {
        js(self.core.import_svg(svg, options))
    }

    // ----- assets (tracing backdrop, D-36) and EMB preview (D-34) ---------------------------

    /// Store image bytes as an asset; returns its content-addressed name (max 25 MB).
    #[wasm_bindgen(js_name = putAsset)]
    pub fn put_asset(&mut self, bytes: &[u8], file_name: &str) -> JsResult<String> {
        js(self.core.put_asset(bytes, file_name))
    }

    /// Bytes of a stored asset.
    #[wasm_bindgen(js_name = getAsset)]
    pub fn get_asset(&self, name: &str) -> JsResult<Vec<u8>> {
        js(self.core.get_asset(name))
    }

    /// EMB metadata + preview frame (see `EngineCore::read_emb`).
    #[wasm_bindgen(js_name = readEmb)]
    pub fn read_emb(&self, bytes: &[u8]) -> JsResult<Vec<u8>> {
        js(EngineCore::read_emb(bytes))
    }

    // ----- geometry and density map (waves K1 / K2, D-46) -----------------------------------

    /// `Path` JSON: the area covered by the objects in `ids` (JSON array of object ids).
    #[wasm_bindgen(js_name = geometryOutline)]
    pub fn geometry_outline(&mut self, ids: &str) -> JsResult<String> {
        js(self.core.geometry_outline(ids))
    }

    /// `Path` JSON: `op` (`union` / `subtract` / `intersect` / `xor`) of two `Path` JSONs.
    #[wasm_bindgen(js_name = geometryBoolean)]
    pub fn geometry_boolean(&self, op: &str, a: &str, b: &str) -> JsResult<String> {
        js(EngineCore::geometry_boolean(op, a, b))
    }

    /// `Path` JSON: `path` grown (> 0) or shrunk (< 0); `join` = `round` / `miter` / `bevel` or
    /// empty for round.
    #[wasm_bindgen(js_name = geometryOffset)]
    pub fn geometry_offset(&self, path: &str, distance: f64, join: &str) -> JsResult<String> {
        js(EngineCore::geometry_offset(path, distance, join))
    }

    /// `Path` JSON with fewer nodes within `tolerance` mm.
    #[wasm_bindgen(js_name = geometrySimplify)]
    pub fn geometry_simplify(&self, path: &str, tolerance: f64) -> JsResult<String> {
        js(EngineCore::geometry_simplify(path, tolerance))
    }

    /// `Path[]` JSON: one path per island.
    #[wasm_bindgen(js_name = geometryBreakApart)]
    pub fn geometry_break_apart(&self, path: &str) -> JsResult<String> {
        js(EngineCore::geometry_break_apart(path))
    }

    /// `Path[]` JSON: `paths` (JSON array, last on top) split into adjoining pieces.
    #[wasm_bindgen(js_name = geometryDivide)]
    pub fn geometry_divide(&self, paths: &str, overlap: f64) -> JsResult<String> {
        js(EngineCore::geometry_divide(paths, overlap))
    }

    /// `Path[]` JSON: `path` cut along `line` (JSON array of points).
    #[wasm_bindgen(js_name = geometryKnife)]
    pub fn geometry_knife(&self, path: &str, line: &str, overlap: f64) -> JsResult<String> {
        js(EngineCore::geometry_knife(path, line, overlap))
    }

    /// Thread-layer grid of the planned design as a frame (see [`frame_density`]).
    #[wasm_bindgen(js_name = densityGrid)]
    pub fn density_grid(&mut self, cell: f64) -> JsResult<Vec<u8>> {
        js(self.core.density_grid(cell))
    }

    // ----- wave K3 (D-49…D-53) -------------------------------------------------------------

    /// PDF bytes of a report: `request` = `ReportRequest` JSON, `logo` / `mockup` = PNG / JPEG
    /// bytes (empty = none).
    pub fn report(&mut self, request: &str, logo: &[u8], mockup: &[u8]) -> JsResult<Vec<u8>> {
        js(self.core.report(request, logo, mockup))
    }

    /// SVG / DXF bytes; `options` = `VectorExportOptions` JSON.
    #[wasm_bindgen(js_name = exportVector)]
    pub fn export_vector(&mut self, options: &str) -> JsResult<Vec<u8>> {
        js(self.core.export_vector(options))
    }

    /// Import PDF / AI / DXF / SVG artwork; `ObjectId[]` JSON.
    #[wasm_bindgen(js_name = importVector)]
    pub fn import_vector(&mut self, file_name: &str, bytes: &[u8], options: &str) -> JsResult<String> {
        js(self.core.import_vector(file_name, bytes, options))
    }

    /// The user's thread charts (`ThreadChart[]` JSON).
    #[wasm_bindgen(js_name = setUserCharts)]
    pub fn set_user_charts(&mut self, charts: &str) -> JsResult<()> {
        js(self.core.set_user_charts(charts))
    }

    /// `ImportReport | null` JSON.
    #[wasm_bindgen(js_name = lastImportReport)]
    pub fn last_import_report(&self) -> JsResult<String> {
        js(self.core.last_import_report_json())
    }

    /// `ImportedChart` JSON of a CSV / `.kasthreads` file.
    #[wasm_bindgen(js_name = parseThreadChart)]
    pub fn parse_thread_chart(&self, file_name: &str, bytes: &[u8]) -> JsResult<String> {
        js(EngineCore::parse_thread_chart(file_name, bytes))
    }

    /// `ConversionRow[]` JSON.
    #[wasm_bindgen(js_name = conversionTable)]
    pub fn conversion_table(&self, from_id: &str, to_id: &str) -> JsResult<String> {
        js(self.core.conversion_table_json(from_id, to_id))
    }

    /// "Update to current defaults" (one undo step); `DocState` JSON.
    #[wasm_bindgen(js_name = upgradeDefaults)]
    pub fn upgrade_defaults(&mut self) -> JsResult<String> {
        js(self.core.upgrade_defaults())
    }

    /// "Reduce thread stacks" on `ids` (`ObjectId[]` JSON, empty = all; one undo step); `DocState` JSON.
    #[wasm_bindgen(js_name = reduceThreadStacks)]
    pub fn reduce_thread_stacks(&mut self, ids: &str) -> JsResult<String> {
        js(self.core.reduce_thread_stacks(ids))
    }

    // ----- waves K4 / K5 (D-54…D-61) ------------------------------------------------------

    /// A font was registered after the start: text is laid out again.
    #[wasm_bindgen(js_name = fontsLoaded)]
    pub fn fonts_loaded(&mut self) {
        self.core.engine.fonts_loaded();
    }

    /// `FontInfo` JSON of a `FontRef` (JSON).
    #[wasm_bindgen(js_name = fontInfo)]
    pub fn font_info(&self, font: &str) -> JsResult<String> {
        js(self.core.font_info_json(font))
    }

    /// Convert a TrueType / OpenType font: frame `{ name, notes }` + `.kasfont` bytes.
    #[wasm_bindgen(js_name = convertFont)]
    pub fn convert_font(&self, file_name: &str, bytes: &[u8]) -> JsResult<Vec<u8>> {
        js(EngineCore::convert_font(file_name, bytes))
    }

    /// Text to objects (one undo step); `DocState` JSON.
    #[wasm_bindgen(js_name = textToObjects)]
    pub fn text_to_objects(&mut self, id: &str) -> JsResult<String> {
        js(self.core.text_to_objects(id))
    }

    /// Break a satin into its columns (MA-16, one undo step); `DocState` JSON.
    #[wasm_bindgen(js_name = breakIntoColumns)]
    pub fn break_into_columns(&mut self, id: &str) -> JsResult<String> {
        js(self.core.break_into_columns(id))
    }

    /// `GlyphPlacement[]` JSON.
    #[wasm_bindgen(js_name = glyphLayout)]
    pub fn glyph_layout(&self, id: &str) -> JsResult<String> {
        js(self.core.glyph_layout_json(id))
    }

    /// Roster files (`{ combined, colorway }` JSON) as a files frame.
    #[wasm_bindgen(js_name = exportRoster)]
    pub fn export_roster(&mut self, format: &str, options: &str) -> JsResult<Vec<u8>> {
        js(self.core.export_roster(format, options))
    }

    /// One file per hooping (`ExportOptions` JSON) as a files frame.
    #[wasm_bindgen(js_name = exportHoopings)]
    pub fn export_hoopings(&mut self, format: &str, options: &str) -> JsResult<Vec<u8>> {
        js(self.core.export_hoopings(format, options))
    }

    /// `HoopingPlan` JSON; `preview` = `{ hoopings?, settings? }` JSON or empty.
    #[wasm_bindgen(js_name = hoopingPlan)]
    pub fn hooping_plan(&mut self, preview: &str) -> JsResult<String> {
        js(self.core.hooping_plan_json(preview))
    }

    /// One hooping's stitch stream (hoop coordinates) as a pattern frame.
    #[wasm_bindgen(js_name = hoopingPattern)]
    pub fn hooping_pattern(&mut self, index: u32) -> JsResult<Vec<u8>> {
        js(self.core.hooping_pattern_frame(index))
    }

    /// Split an object at the stitch nearest (`x`, `y`); `DocState` JSON.
    #[wasm_bindgen(js_name = splitObjectAt)]
    pub fn split_object_at(&mut self, id: &str, x: f64, y: f64) -> JsResult<String> {
        js(self.core.split_object_at(id, x, y))
    }

    /// Batch appliqués (`ObjectId[]` JSON); `DocState` JSON.
    #[wasm_bindgen(js_name = batchApplique)]
    pub fn batch_applique(&mut self, ids: &str) -> JsResult<String> {
        js(self.core.batch_applique(ids))
    }

    /// `MotifInfo[]` JSON.
    #[wasm_bindgen(js_name = builtinMotifs)]
    pub fn builtin_motifs(&self) -> JsResult<String> {
        js(EngineCore::builtin_motifs_json())
    }

    /// `Motif` JSON from an object's drawing; not applied.
    #[wasm_bindgen(js_name = motifFromObject)]
    pub fn motif_from_object(&self, id: &str) -> JsResult<String> {
        js(self.core.motif_from_object_json(id))
    }

    // ----- wave Z (D-66) --------------------------------------------------------------------

    /// `SimplifyResult` JSON (`SimplifyOptions` JSON); nothing is applied.
    #[wasm_bindgen(js_name = simplifyDesign)]
    pub fn simplify_design(&mut self, options: &str) -> JsResult<String> {
        js(self.core.simplify_design_json(options))
    }

    /// `ConvertStitchesResult` JSON (D-118): imported stitches `ids` (`ObjectId[]` JSON, empty = all) as
    /// objects; nothing is applied.
    #[wasm_bindgen(js_name = convertStitches)]
    pub fn convert_stitches(&mut self, ids: &str) -> JsResult<String> {
        js(self.core.convert_stitches_json(ids))
    }

    /// `Command[]` JSON of test swatches (`SwatchOptions` JSON); nothing is applied.
    #[wasm_bindgen(js_name = makeSwatches)]
    pub fn make_swatches(&self, id: &str, options: &str) -> JsResult<String> {
        js(self.core.make_swatches_json(id, options))
    }

    /// `StitchMetrics` JSON of the planned stitches (kasnak-measure).
    pub fn measure(&mut self) -> JsResult<String> {
        js(self.core.measure_json())
    }

    /// `CutInfo[]` JSON: every trim with where and why.
    pub fn cuts(&mut self) -> JsResult<String> {
        js(self.core.cuts_json())
    }

    // ----- agent tools (WebMCP, PLAN.md D-32) -----------------------------------------------

    /// `ToolDef[]` JSON (kasnak-tools); `options` is `{ "vision": bool }` (no file tools).
    #[wasm_bindgen(js_name = toolDefinitions)]
    pub fn tool_definitions(&self, options: &str) -> JsResult<String> {
        js(self.core.tool_definitions_json(options))
    }

    /// Agent guide text (MCP instructions).
    #[wasm_bindgen(js_name = toolInstructions)]
    pub fn tool_instructions(&self) -> String {
        EngineCore::tool_instructions()
    }

    /// Run a tool: `args` JSON object, `selection` JSON array of object ids, `options` as for
    /// `toolDefinitions`. Mutating tools are one undo step and respect the web limits.
    /// Returns `WebToolOutput` JSON (`text`, `image_png_base64`, `command`, `changes`,
    /// `changed`, `label`, `revision`).
    #[wasm_bindgen(js_name = callTool)]
    pub fn call_tool(&mut self, name: &str, args: &str, selection: &str, options: &str) -> JsResult<String> {
        js(self.core.call_tool_json(name, args, selection, options))
    }
}
