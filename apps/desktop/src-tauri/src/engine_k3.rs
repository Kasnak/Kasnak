//! Wave K3 engine commands (`EngineApi`, D-49…D-53): printable reports, vector export and
//! import, user thread charts, chart files and conversion tables, the import report of the
//! last machine file, "Update to current defaults" and the colour preview with user charts.
//!
//! Binary data never travels as JSON: the report's logo and mock-up arrive in one framed raw
//! body (see [`report_parts`]), PDFs / SVG / DXF bytes leave as raw responses.

use crate::engine_cmds::parse_options;
use crate::framing::{base_name, split_frame};
use crate::host::{doc_header, name_header, options_header, raw_body};
use crate::session::{CmdResult, DocState, Documents, blocking, with_doc};
use kasnak_core::ObjectId;
use kasnak_engine::{
    ColorPreview, ConversionRow, Engine, ImportReport, ImportedChart, ReportRequest, SvgImportOptions,
    ThreadChart, VectorExportOptions,
};
use serde::Deserialize;
use std::sync::Arc;
use tauri::ipc::{Request, Response};
use tauri::{AppHandle, Manager};

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

/// An engine without a document holding the session's user charts, for document-free calls
/// (colour preview, conversion tables) so they never wait for a document lock.
pub fn charts_engine(charts: &Arc<Vec<ThreadChart>>) -> Engine {
    let mut engine = Engine::new();
    if !charts.is_empty() {
        engine.set_user_charts(charts.as_ref().clone());
    }
    engine
}

// ----- reports (OU-04…OU-07, D-50) -------------------------------------------------------

/// Header of the framed `report` request body.
#[derive(Debug, Deserialize)]
struct ReportHeader {
    #[serde(default)]
    request: serde_json::Value,
    /// Byte length of the logo at the start of the payload; `None` = no logo.
    #[serde(default)]
    logo: Option<usize>,
    /// Byte length of the mock-up after the logo; `None` = no mock-up.
    #[serde(default)]
    mockup: Option<usize>,
}

/// A parsed `report` request: the JSON request and the two optional images.
#[derive(Debug)]
pub struct ReportParts<'a> {
    pub request: ReportRequest,
    pub logo: Option<&'a [u8]>,
    pub mockup: Option<&'a [u8]>,
}

/// Split the `report` request body: a KSF1 frame whose JSON header is
/// `{ request: ReportRequest, logo: bytes | null, mockup: bytes | null }` and whose payload is
/// the logo bytes followed by the mock-up bytes (PNG / JPEG).
pub fn report_parts(body: &[u8]) -> CmdResult<ReportParts<'_>> {
    let (header, payload) = split_frame(body).ok_or("bad report request: not a Kasnak frame")?;
    let header: ReportHeader =
        serde_json::from_str(header).map_err(|e| format!("bad report request: {e}"))?;
    let request: ReportRequest = parse_options(header.request, "report request")?;
    let logo_len = header.logo.unwrap_or(0);
    let mockup_len = header.mockup.unwrap_or(0);
    if logo_len.checked_add(mockup_len) != Some(payload.len()) {
        return Err(format!(
            "bad report request: {} payload bytes for a {logo_len}-byte logo and a {mockup_len}-byte mock-up",
            payload.len()
        ));
    }
    let (logo, mockup) = payload.split_at(logo_len);
    Ok(ReportParts { request, logo: header.logo.map(|_| logo), mockup: header.mockup.map(|_| mockup) })
}

/// `report(request)`: framed raw body (see [`report_parts`]) with the document in
/// `x-kasnak-doc`; returns the PDF bytes.
#[tauri::command]
pub async fn report(app: AppHandle, request: Request<'_>) -> CmdResult<Response> {
    let doc = doc_header(&request)?;
    let body = raw_body(&request)?;
    with_doc(&app, &doc, "report", move |s| {
        let parts = report_parts(&body)?;
        s.engine.report(&parts.request, parts.logo, parts.mockup).map(Response::new).map_err(err)
    })
    .await
}

// ----- vector files (OU-11, AP-05, IO-02, IO-03) -------------------------------------------

/// `exportVector(options)`: SVG / DXF bytes.
#[tauri::command]
pub async fn export_vector(app: AppHandle, doc: String, options: serde_json::Value) -> CmdResult<Response> {
    let options: VectorExportOptions = parse_options(options, "vector export options")?;
    with_doc(&app, &doc, "export_vector", move |s| {
        s.engine.export_vector(&options).map(Response::new).map_err(err)
    })
    .await
}

/// `importVector(name, bytes, options)`: raw body, file name in `x-kasnak-name`, partial
/// `SvgImportOptions` in `x-kasnak-options`, document in `x-kasnak-doc`. One undo step.
#[tauri::command]
pub async fn import_vector(app: AppHandle, request: Request<'_>) -> CmdResult<Vec<ObjectId>> {
    let doc = doc_header(&request)?;
    let name = name_header(&request)?;
    let options: SvgImportOptions = parse_options(options_header(&request)?, "vector import options")?;
    let bytes = raw_body(&request)?;
    with_doc(&app, &doc, "import_vector", move |s| {
        s.engine.import_vector(base_name(&name), &bytes, &options).map_err(err)
    })
    .await
}

// ----- user thread charts (CO-05, CO-06, D-51) ----------------------------------------------

/// `setUserCharts(charts)`: the user's charts for the whole session — every open document
/// (scratch documents included) and every document opened later, plus the document-free calls.
#[tauri::command]
pub async fn set_user_charts(app: AppHandle, charts: Vec<ThreadChart>) -> CmdResult<()> {
    blocking("set_user_charts", move || {
        let docs = app.state::<Documents>();
        let charts = docs.set_user_charts(charts);
        // One document at a time: never two locks held at once.
        for entry in docs.all() {
            let mut session = entry.session.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            session.engine.set_user_charts(charts.as_ref().clone());
        }
        Ok(())
    })
    .await
}

/// `parseThreadChart(name, bytes)`: raw body, file name in `x-kasnak-name`. Pure.
#[tauri::command]
pub async fn parse_thread_chart(request: Request<'_>) -> CmdResult<ImportedChart> {
    let name = name_header(&request)?;
    let bytes = raw_body(&request)?;
    blocking("parse_thread_chart", move || Engine::parse_thread_chart(base_name(&name), &bytes).map_err(err))
        .await
}

/// `conversionTable(fromId, toId)`: built-in charts first, then the session's user charts.
#[tauri::command]
pub async fn conversion_table(
    app: AppHandle,
    from_id: String,
    to_id: String,
) -> CmdResult<Vec<ConversionRow>> {
    let charts = app.state::<Documents>().user_charts();
    blocking("conversion_table", move || {
        charts_engine(&charts).conversion_table(&from_id, &to_id).map_err(err)
    })
    .await
}

/// Colour preview with the session's user charts (`previewColors`, see
/// `engine_cmds::preview_colors`).
pub fn preview_with_charts(
    charts: &Arc<Vec<ThreadChart>>,
    image: &[u8],
    options: &kasnak_engine::AutoDigitizeOptions,
) -> CmdResult<ColorPreview> {
    charts_engine(charts).preview_colors_with_user_charts(image, options).map_err(err)
}

// ----- import report, defaults -------------------------------------------------------------

/// `lastImportReport()`: what the import options changed when the last machine file was
/// opened in this document; `null` otherwise.
#[tauri::command]
pub async fn last_import_report(app: AppHandle, doc: String) -> CmdResult<Option<ImportReport>> {
    with_doc(&app, &doc, "last_import_report", |s| Ok(s.engine.last_import_report())).await
}

/// `upgradeDefaults()`: "Update to current defaults" (D-53), one undo step (none when the
/// design is already current).
#[tauri::command]
pub async fn upgrade_defaults(app: AppHandle, doc: String) -> CmdResult<DocState> {
    with_doc(&app, &doc, "upgrade_defaults", |s| {
        s.engine.upgrade_defaults().map_err(err)?;
        Ok(s.doc_state())
    })
    .await
}

/// `reduceThreadStacks(ids)`: the thread-layer cap over `ids` (empty = the whole design), one undo
/// step "Reduce thread stacks" (none when nothing changes).
#[tauri::command]
pub async fn reduce_thread_stacks(app: AppHandle, doc: String, ids: Vec<ObjectId>) -> CmdResult<DocState> {
    with_doc(&app, &doc, "reduce_thread_stacks", move |s| {
        s.engine.reduce_thread_stacks(&ids).map_err(err)?;
        Ok(s.doc_state())
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::framing::frame;
    use kasnak_core::{Command, FillParams, Object, Path, Shape, StitchKind, Thread};
    use kasnak_engine::RenderOptions;

    fn engine_with_square() -> Engine {
        let mut e = Engine::new();
        let o = Object::new(
            Shape::Path { path: Path::rect(0.0, 0.0, 20.0, 20.0) },
            StitchKind::Fill(FillParams::default()),
            0,
        );
        e.apply(Command::AddObject { object: o, index: None }).unwrap();
        e
    }

    fn png(e: &mut Engine) -> Vec<u8> {
        e.render_png(&RenderOptions { width_px: 64, height_px: 64, ..Default::default() }).unwrap()
    }

    #[test]
    fn report_body_splits_into_request_logo_and_mockup() {
        let mut e = engine_with_square();
        let logo = png(&mut e);
        let mockup = vec![0xFF, 0xD8, 0xFF, 0xE0];
        let mut payload = logo.clone();
        payload.extend_from_slice(&mockup);
        let header = serde_json::json!({
            "request": { "kind": "approval", "page": "letter", "language": "tr", "company": "Atölye",
                         "logo": [1, 2, 3], "sections": { "notes": false } },
            "logo": logo.len(), "mockup": mockup.len()
        });
        let body = frame(&header, &payload).unwrap();
        let parts = report_parts(&body).unwrap();
        assert_eq!(parts.logo, Some(logo.as_slice()));
        assert_eq!(parts.mockup, Some(mockup.as_slice()));
        let req = serde_json::to_value(&parts.request).unwrap();
        assert_eq!(req["kind"], "approval");
        assert_eq!(req["page"], "letter");
        assert_eq!(req["language"], "tr");
        assert_eq!(req["company"], "Atölye");

        // No images; null request = defaults.
        let body = frame(&serde_json::json!({ "request": null, "logo": null, "mockup": null }), &[]).unwrap();
        let parts = report_parts(&body).unwrap();
        assert!(parts.logo.is_none() && parts.mockup.is_none());
        // Wrong lengths and garbage are readable errors.
        let body = frame(&serde_json::json!({ "request": {}, "logo": 5 }), &[1, 2]).unwrap();
        assert!(report_parts(&body).unwrap_err().contains("payload bytes"));
        assert!(report_parts(b"not a frame").is_err());
        let body = frame(&serde_json::json!({ "request": { "kind": "poster" } }), &[]).unwrap();
        assert!(report_parts(&body).unwrap_err().starts_with("bad report request"));
    }

    #[test]
    fn engine_report_with_logo_is_a_pdf() {
        let mut e = engine_with_square();
        let logo = png(&mut e);
        let header =
            serde_json::json!({ "request": { "kind": "worksheet" }, "logo": logo.len(), "mockup": null });
        let body = frame(&header, &logo).unwrap();
        let parts = report_parts(&body).unwrap();
        let pdf = e.report(&parts.request, parts.logo, parts.mockup).unwrap();
        assert!(pdf.starts_with(b"%PDF"));
        // An out-of-range colorway is the engine's readable error.
        let req: ReportRequest = serde_json::from_value(serde_json::json!({ "colorway": 3 })).unwrap();
        assert!(e.report(&req, None, None).is_err());
    }

    #[test]
    fn vector_export_and_import_round_trip() {
        let mut e = engine_with_square();
        let options: VectorExportOptions =
            parse_options(serde_json::json!({ "format": "svg", "content": "outlines" }), "x").unwrap();
        let svg = e.export_vector(&options).unwrap();
        assert!(std::str::from_utf8(&svg).unwrap().contains("<svg"));
        let dxf: VectorExportOptions =
            parse_options(serde_json::json!({ "format": "dxf", "content": "stitches", "mirror": true }), "x")
                .unwrap();
        assert!(!e.export_vector(&dxf).unwrap().is_empty());
        let before = e.design().objects.len();
        let opts: SvgImportOptions = parse_options(serde_json::json!({ "center": true }), "x").unwrap();
        let ids = e.import_vector("back.svg", &svg, &opts).unwrap();
        assert!(!ids.is_empty());
        assert_eq!(e.design().objects.len(), before + ids.len());
        assert!(parse_options::<VectorExportOptions>(serde_json::json!({ "format": "eps" }), "x").is_err());
    }

    #[test]
    fn user_charts_reach_document_free_calls() {
        let chart = ThreadChart {
            id: "user-mine".into(),
            name: "Mine".into(),
            threads: vec![
                Thread {
                    color: kasnak_core::Rgb::new(200, 20, 20),
                    name: "Red".into(),
                    ..Default::default()
                },
                Thread {
                    color: kasnak_core::Rgb::new(20, 20, 200),
                    name: "Blue".into(),
                    ..Default::default()
                },
            ],
        };
        let charts = Arc::new(vec![chart]);
        let rows = charts_engine(&charts).conversion_table("user-mine", "user-mine").unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].delta_e, Some(0.0));
        let e = charts_engine(&Arc::new(Vec::new())).conversion_table("user-mine", "user-mine").unwrap_err();
        assert!(e.to_string().contains("unknown thread chart"), "{e}");

        // Preview with a user chart: palette from the chart.
        let mut d = engine_with_square();
        let image = png(&mut d);
        let options: kasnak_engine::AutoDigitizeOptions =
            parse_options(serde_json::json!({ "max_colors": 2, "thread_chart": "user-mine" }), "x").unwrap();
        let p = preview_with_charts(&charts, &image, &options).unwrap();
        assert!(!p.palette.is_empty());
        assert!(
            p.thread_names.iter().all(|n| n == "Red" || n == "Blue" || n.is_empty()),
            "{:?}",
            p.thread_names
        );
    }

    /// `set_colorways` and `DesignStats.thread_usage` pass through the JSON paths unchanged.
    #[test]
    fn colorways_and_thread_usage_pass_through() {
        let mut e = engine_with_square();
        let mut palette = serde_json::to_value(&e.design().palette).unwrap();
        palette[0]["color"] = "#00ff00".into();
        let cmd: Command = serde_json::from_value(serde_json::json!({
            "type": "set_colorways",
            "colorways": [{ "name": "Green", "threads": palette, "fabric_color": "#101010" }]
        }))
        .unwrap();
        e.apply(cmd).unwrap();
        let d = serde_json::to_value(e.design()).unwrap();
        assert_eq!(d["colorways"][0]["name"], "Green");
        assert_eq!(d["colorways"][0]["fabric_color"], "#101010");
        let stats = serde_json::to_value(e.stats().unwrap()).unwrap();
        let usage = stats["thread_usage"].as_array().unwrap();
        assert!(!usage.is_empty());
        for key in ["thread", "stitches", "top_m", "bobbin_m"] {
            assert!(usage[0].get(key).is_some(), "{key}");
        }
        let export: kasnak_engine::ExportOptions =
            parse_options(serde_json::json!({ "colorway": 0 }), "x").unwrap();
        let green = e.export_with(kasnak_engine::Format::Pes, &export).unwrap();
        assert_ne!(green, e.export(kasnak_engine::Format::Pes).unwrap());
        let png = e
            .render_png(
                &serde_json::from_value(
                    serde_json::json!({ "width_px": 32, "height_px": 32, "colorway": 0 }),
                )
                .unwrap(),
            )
            .unwrap();
        assert!(png.starts_with(b"\x89PNG"));
    }

    #[test]
    fn chart_files_parse_without_a_document() {
        let csv = b"name,code,hex\nRed,1001,#c81414\nBlue,1002,#1414c8\n";
        let chart = Engine::parse_thread_chart("my.csv", csv).unwrap();
        assert_eq!(chart.chart.threads.len(), 2);
        let v = serde_json::to_value(&chart).unwrap();
        assert!(v.get("skipped").is_some() && v.get("brand").is_some());
    }

    #[test]
    fn import_report_and_upgrade_defaults() {
        let mut e = engine_with_square();
        assert!(e.last_import_report().is_none());
        let dst = e.export(kasnak_engine::Format::Dst).unwrap();
        let options: kasnak_engine::MachineImportOptions =
            parse_options(serde_json::json!({ "min_stitch": 0.5, "merge_same_color": true }), "x").unwrap();
        let ids = e.import_file_with("a.dst", &dst, &options).unwrap();
        assert!(!ids.is_empty());
        let report = serde_json::to_value(e.last_import_report().unwrap()).unwrap();
        for key in ["removed_stitches", "merged_blocks", "mapped_threads", "max_delta_e", "warnings"] {
            assert!(report.get(key).is_some(), "{key} in {report}");
        }
        // Already current: no undo step.
        let mut fresh = Engine::new();
        fresh.upgrade_defaults().unwrap();
        assert!(!fresh.can_undo());
    }
}
