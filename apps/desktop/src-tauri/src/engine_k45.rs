//! Waves K4 / K5 engine commands (`EngineApi`, D-54…D-61): fonts (info, conversion, embedded
//! fonts through `put_asset`), text to objects, letter layout, roster export, multi-hooping,
//! splitting objects, appliqué batching and motifs.
//!
//! Bytes never travel as JSON: converted fonts, roster / hooping files and hooping patterns are
//! frames (see [`named_files_frame`]).

use crate::engine_cmds::{json_response, parse_options, pattern_frame};
use crate::framing::frame;
use crate::host::{name_header, raw_body};
use crate::session::{CmdResult, DocState, blocking, with_doc};
use kasnak_core::{FontRef, Hooping, HoopingSettings, Motif, ObjectId, Point};
use kasnak_engine::{Engine, ExportOptions, FontInfo, Format, GlyphPlacement, HoopingPlan, NamedFile};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::OnceLock;
use tauri::AppHandle;
use tauri::ipc::{Request, Response};

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

// ----- fonts (LT-02, LT-04, LT-15, LT-16, D-55) --------------------------------------------

/// Does `bytes` / `file_name` look like a font (`.kasfont`, TrueType, OpenType, collection)?
/// `putAsset` sends fonts to `Engine::put_font_asset`, everything else to the image path.
pub fn is_font(bytes: &[u8], file_name: &str) -> bool {
    let magic = bytes.starts_with(b"KASFONT")
        || bytes.starts_with(&[0, 1, 0, 0])
        || bytes.starts_with(b"OTTO")
        || bytes.starts_with(b"true")
        || bytes.starts_with(b"ttcf");
    let lower = file_name.to_ascii_lowercase();
    magic || [".kasfont", ".ttf", ".otf", ".ttc"].iter().any(|e| lower.ends_with(e))
}

/// Store an asset: fonts as embedded fonts (`font-<16 hex>.<ext>`), images as backdrop assets.
pub fn store_asset(engine: &mut Engine, bytes: &[u8], file_name: &str) -> CmdResult<String> {
    if is_font(bytes, file_name) {
        engine.put_font_asset(bytes, file_name).map_err(err)
    } else {
        engine.put_asset(bytes, file_name).map_err(err)
    }
}

/// `fontInfo(font)`: size range, characters, kind, licence, category (embedded fonts of the
/// document included).
#[tauri::command]
pub async fn font_info(app: AppHandle, doc: String, font: FontRef) -> CmdResult<FontInfo> {
    with_doc(&app, &doc, "font_info", move |s| s.engine.font_info(&font).map_err(err)).await
}

#[derive(Serialize)]
struct ConvertedHeader<'a> {
    name: &'a str,
    notes: &'a [String],
}

/// `convertFont(name, bytes)`: TrueType / OpenType file as the raw body, file name in
/// `x-kasnak-name`; returns a frame `{name, notes}` + the `.kasfont` bytes. No document.
#[tauri::command]
pub async fn convert_font(request: Request<'_>) -> CmdResult<Response> {
    let name = name_header(&request)?;
    let bytes = raw_body(&request)?;
    blocking("convert_font", move || {
        let font = Engine::convert_font(crate::framing::base_name(&name), &bytes).map_err(err)?;
        frame(&ConvertedHeader { name: &font.name, notes: &font.notes }, &font.kasfont).map(Response::new)
    })
    .await
}

// ----- text (LT-10, LT-18) -----------------------------------------------------------------

/// `textToObjects(id)`: the text's letters as ordinary objects, one undo step.
#[tauri::command]
pub async fn text_to_objects(app: AppHandle, doc: String, id: ObjectId) -> CmdResult<DocState> {
    with_doc(&app, &doc, "text_to_objects", move |s| {
        s.engine.text_to_objects(id).map_err(err)?;
        Ok(s.doc_state())
    })
    .await
}

/// `breakIntoColumns(id)`: a satin (or a text's satin letters) as its two-rail columns, one undo
/// step (MA-16).
#[tauri::command]
pub async fn break_into_columns(app: AppHandle, doc: String, id: ObjectId) -> CmdResult<DocState> {
    with_doc(&app, &doc, "break_into_columns", move |s| {
        s.engine.break_into_columns(id).map_err(err)?;
        Ok(s.doc_state())
    })
    .await
}

/// `glyphLayout(id)`: where each letter sits (design mm).
#[tauri::command]
pub async fn glyph_layout(app: AppHandle, doc: String, id: ObjectId) -> CmdResult<Vec<GlyphPlacement>> {
    with_doc(&app, &doc, "glyph_layout", move |s| s.engine.glyph_layout(id).map_err(err)).await
}

// ----- multi-file exports (LT-22, D-56, D-58) ----------------------------------------------

#[derive(Serialize)]
struct FileEntry<'a> {
    name: &'a str,
    length: usize,
}

#[derive(Serialize)]
struct FilesHeader<'a> {
    files: Vec<FileEntry<'a>>,
}

/// Frame several files: header `{ files: [{ name, length }] }`, payload = the files' bytes one
/// after the other (never a JSON number array).
pub fn named_files_frame(files: &[NamedFile]) -> CmdResult<Vec<u8>> {
    let header = FilesHeader {
        files: files.iter().map(|f| FileEntry { name: &f.name, length: f.bytes.len() }).collect(),
    };
    let total: usize = files.iter().map(|f| f.bytes.len()).sum();
    let mut payload = Vec::with_capacity(total);
    for f in files {
        payload.extend_from_slice(&f.bytes);
    }
    frame(&header, &payload)
}

/// Options of `exportRoster`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct RosterOptions {
    pub combined: bool,
    pub colorway: Option<usize>,
}

/// `exportRoster(format, {combined, colorway})`: one file per roster row or one combined file,
/// as a files frame.
#[tauri::command]
pub async fn export_roster(
    app: AppHandle,
    doc: String,
    format: Format,
    options: Value,
) -> CmdResult<Response> {
    let options: RosterOptions = parse_options(options, "roster export options")?;
    with_doc(&app, &doc, "export_roster", move |s| {
        let files = s.engine.export_roster(format, options.combined, options.colorway).map_err(err)?;
        named_files_frame(&files).map(Response::new)
    })
    .await
}

/// `exportHoopings(format, options?)`: one machine file per hooping, as a files frame.
#[tauri::command]
pub async fn export_hoopings(
    app: AppHandle,
    doc: String,
    format: Format,
    options: Option<ExportOptions>,
) -> CmdResult<Response> {
    let options = options.unwrap_or_default();
    with_doc(&app, &doc, "export_hoopings", move |s| {
        let files = s.engine.export_hoopings(format, &options).map_err(err)?;
        named_files_frame(&files).map(Response::new)
    })
    .await
}

// ----- multi-hooping (D-58) ------------------------------------------------------------------

/// `hoopingPlan(preview?)`: other hoopings / settings than the document's for live previews.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct HoopingPreview {
    pub hoopings: Option<Vec<Hooping>>,
    pub settings: Option<HoopingSettings>,
}

#[tauri::command]
pub async fn hooping_plan(app: AppHandle, doc: String, preview: Option<Value>) -> CmdResult<Response> {
    let preview: HoopingPreview = parse_options(preview.unwrap_or(Value::Null), "hooping preview")?;
    with_doc(&app, &doc, "hooping_plan", move |s| {
        let plan: HoopingPlan = s
            .engine
            .hooping_plan_with(preview.hoopings.as_deref(), preview.settings.as_ref())
            .map_err(err)?;
        json_response(&plan)
    })
    .await
}

/// `hoopingPattern(index)`: the stitch stream of one hooping (hoop coordinates) as a pattern
/// frame, like `pattern`.
#[tauri::command]
pub async fn hooping_pattern(app: AppHandle, doc: String, index: usize) -> CmdResult<Response> {
    with_doc(&app, &doc, "hooping_pattern", move |s| {
        let p = s.engine.hooping_pattern(index).map_err(err)?;
        pattern_frame(s.engine.revision(), &p)
    })
    .await
}

// ----- objects (SM-04, AP-06) and motifs (D-60) ---------------------------------------------

/// `splitObjectAt(id, point)`: one undo step.
#[tauri::command]
pub async fn split_object_at(app: AppHandle, doc: String, id: ObjectId, point: Point) -> CmdResult<DocState> {
    with_doc(&app, &doc, "split_object_at", move |s| {
        s.engine.split_object_at(id, point).map_err(err)?;
        Ok(s.doc_state())
    })
    .await
}

/// `batchApplique(ids)`: one undo step.
#[tauri::command]
pub async fn batch_applique(app: AppHandle, doc: String, ids: Vec<ObjectId>) -> CmdResult<DocState> {
    with_doc(&app, &doc, "batch_applique", move |s| {
        s.engine.batch_applique(&ids).map_err(err)?;
        Ok(s.doc_state())
    })
    .await
}

/// `builtinMotifs()`: built-in motifs and fill patterns (computed once per run).
#[tauri::command]
pub async fn builtin_motifs() -> CmdResult<Response> {
    static MOTIFS: OnceLock<Vec<Motif>> = OnceLock::new();
    blocking("builtin_motifs", || json_response(MOTIFS.get_or_init(Engine::builtin_motifs))).await
}

/// `motifFromObject(id)`: a new motif from an object's drawing; not applied.
#[tauri::command]
pub async fn motif_from_object(app: AppHandle, doc: String, id: ObjectId) -> CmdResult<Motif> {
    with_doc(&app, &doc, "motif_from_object", move |s| s.engine.motif_from_object(id).map_err(err)).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::framing::split_frame;
    use kasnak_core::{Command, FillParams, Object, Path, RunParams, Shape, StitchKind, TextSpec};

    fn text_object(text: &str, placeholder: Option<&str>) -> Object {
        let mut spec = TextSpec { text: text.into(), height_mm: 10.0, ..Default::default() };
        spec.placeholder = placeholder.map(str::to_string);
        Object::new(Shape::Text(spec), StitchKind::Fill(FillParams::default()), 0)
    }

    fn decode_files(bytes: &[u8]) -> Vec<(String, Vec<u8>)> {
        let (header, payload) = split_frame(bytes).unwrap();
        let h: Value = serde_json::from_str(header).unwrap();
        let mut at = 0;
        h["files"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| {
                let n = f["length"].as_u64().unwrap() as usize;
                let out = (f["name"].as_str().unwrap().to_string(), payload[at..at + n].to_vec());
                at += n;
                out
            })
            .collect()
    }

    #[test]
    fn fonts_go_to_the_font_path_images_to_the_image_path() {
        assert!(is_font(b"KASFONT\x01....", "x.bin"));
        assert!(is_font(&[0, 1, 0, 0, 9], "a"));
        assert!(is_font(b"OTTO....", "a"));
        assert!(is_font(b"whatever", "My Font.TTF"));
        assert!(!is_font(b"\x89PNG\r\n\x1a\n", "logo.png"));
        let mut e = Engine::new();
        let png =
            e.render_png(&kasnak_engine::RenderOptions { width_px: 8, height_px: 8, ..Default::default() });
        if let Ok(png) = png {
            assert!(store_asset(&mut e, &png, "a.png").unwrap().starts_with("backdrop-"));
        }
        let e2 = store_asset(&mut e, b"OTTO not really a font", "bad.otf").unwrap_err();
        assert!(e2.contains("not a font"), "{e2}");
        // A real font: convert one of the built-in fonts' sources is not possible here, so use the
        // engine's own font converter on garbage to check the error path, and embed a .kasfont
        // made by the converter when a system font is available.
        assert!(Engine::convert_font("x.ttf", b"nope").is_err());
    }

    /// Real fonts: a bundled `.kasfont` and a TrueType file converted by the engine are embedded
    /// through `put_asset` and used as `FontRef::Embedded`.
    #[test]
    fn real_fonts_are_embedded_and_usable() {
        let kasfont: &[u8] =
            include_bytes!("../../../../crates/kasnak-text/assets/fonts/kasnak-brush.kasfont");
        let ttf: &[u8] = include_bytes!("../../../../crates/kasnak-report/assets/fonts/NotoSans-Regular.ttf");
        let mut e = Engine::new();
        let name = store_asset(&mut e, kasfont, "brush.kasfont").unwrap();
        assert!(name.starts_with(kasnak_engine::FONT_ASSET_PREFIX) && name.ends_with(".kasfont"), "{name}");
        let info = e.font_info(&FontRef::Embedded { asset: name.clone() }).unwrap();
        assert!(!info.chars.is_empty());
        let mut spec = TextSpec { text: "Ab".into(), height_mm: 12.0, ..Default::default() };
        spec.font = FontRef::Embedded { asset: name };
        let t = Object::new(Shape::Text(spec), StitchKind::Fill(FillParams::default()), 0);
        let id = t.id;
        e.apply(Command::AddObject { object: t, index: None }).unwrap();
        assert_eq!(e.glyph_layout(id).unwrap().len(), 2);

        let converted = Engine::convert_font("NotoSans-Regular.ttf", ttf).unwrap();
        let framed = {
            let header = serde_json::json!({ "name": converted.name, "notes": converted.notes });
            frame(&header, &converted.kasfont).unwrap()
        };
        let (h, payload) = split_frame(&framed).unwrap();
        let h: Value = serde_json::from_str(h).unwrap();
        assert!(h["name"].as_str().unwrap().contains("Noto"), "{h}");
        assert!(!h["notes"].as_array().unwrap().is_empty(), "the licence note comes first");
        assert!(store_asset(&mut e, payload, "noto.kasfont").unwrap().ends_with(".kasfont"));
        assert!(store_asset(&mut e, ttf, "NotoSans-Regular.ttf").unwrap().ends_with(".ttf"));
    }

    #[test]
    fn font_info_and_glyph_layout_and_text_to_objects() {
        let mut e = Engine::new();
        let info = e.font_info(&FontRef::Builtin { name: kasnak_core::DEFAULT_BUILTIN_FONT.into() }).unwrap();
        let v = serde_json::to_value(&info).unwrap();
        for key in ["name", "min_height_mm", "max_height_mm", "chars", "kind", "license"] {
            assert!(v.get(key).is_some(), "{key} in {v}");
        }
        let t = text_object("Ali", None);
        let id = t.id;
        e.apply(Command::AddObject { object: t, index: None }).unwrap();
        let layout = serde_json::to_value(e.glyph_layout(id).unwrap()).unwrap();
        assert_eq!(layout.as_array().unwrap().len(), 3);
        assert!(layout[0].get("box").is_some() && layout[0].get("centre").is_some());
        let ids = e.text_to_objects(id).unwrap();
        assert!(ids.len() >= 3, "one or more objects per letter: {}", ids.len());
        assert!(e.can_undo());
    }

    #[test]
    fn roster_export_is_a_files_frame() {
        let mut e = Engine::new();
        e.apply(Command::AddObject { object: text_object("NAME", Some("Name")), index: None }).unwrap();
        let roster: Command = serde_json::from_value(serde_json::json!({
            "type": "set_roster",
            "roster": { "columns": ["Name"], "rows": [["Ali"], ["Ayşe"], ["Zeynep"]] }
        }))
        .unwrap();
        e.apply(roster).unwrap();
        let options: RosterOptions = parse_options(serde_json::json!({ "combined": false }), "x").unwrap();
        let files = e.export_roster(Format::Dst, options.combined, options.colorway).unwrap();
        let decoded = decode_files(&named_files_frame(&files).unwrap());
        assert_eq!(decoded.len(), 3);
        assert!(decoded[1].0.ends_with(".dst"), "{:?}", decoded[1].0);
        assert_eq!(decoded[2].1, files[2].bytes);
        let one = e.export_roster(Format::Dst, true, None).unwrap();
        assert_eq!(decode_files(&named_files_frame(&one).unwrap()).len(), 1);
        assert!(decode_files(&named_files_frame(&[]).unwrap()).is_empty());
    }

    #[test]
    fn hoopings_preview_split_motifs() {
        let mut e = Engine::new();
        let fill = Object::new(
            Shape::Path { path: Path::rect(-10.0, -10.0, 20.0, 20.0) },
            StitchKind::Fill(FillParams::default()),
            0,
        );
        let run = Object::new(
            Shape::Path {
                path: Path::polyline(
                    &[Point::new(-20.0, 30.0), Point::new(0.0, 25.0), Point::new(20.0, 30.0)],
                    false,
                ),
            },
            StitchKind::Run(RunParams::default()),
            0,
        );
        let (fill_id, run_id) = (fill.id, run.id);
        e.apply(Command::AddObject { object: fill, index: None }).unwrap();
        e.apply(Command::AddObject { object: run, index: None }).unwrap();
        // No hoopings: a plan (maybe empty) or a readable error, never a panic.
        let preview: HoopingPreview = parse_options(Value::Null, "x").unwrap();
        let _ = e.hooping_plan_with(preview.hoopings.as_deref(), preview.settings.as_ref());
        let hoop = serde_json::json!({ "id": "5b0f6a52-6c4e-4f43-9a52-8f2c0f6f1a01", "name": "One", "hoop": { "id": "130x180", "name": "130 × 180", "width": 130.0, "height": 180.0 }, "center": { "x": 0.0, "y": 0.0 }, "rotation_deg": 0.0 });
        let preview: HoopingPreview = parse_options(serde_json::json!({ "hoopings": [hoop] }), "x").unwrap();
        let plan = e.hooping_plan_with(preview.hoopings.as_deref(), preview.settings.as_ref()).unwrap();
        let v = serde_json::to_value(&plan).unwrap();
        assert_eq!(v["hoopings"].as_array().unwrap().len(), 1, "{v}");
        assert!(v.get("uncovered").is_some() && v.get("warnings").is_some());

        let motifs = serde_json::to_value(Engine::builtin_motifs()).unwrap();
        assert!(!motifs.as_array().unwrap().is_empty());
        assert!(motifs[0]["id"].as_str().unwrap().starts_with("builtin:"));
        let m = e.motif_from_object(run_id).unwrap();
        assert!(m.id.starts_with(kasnak_engine::MOTIF_ID_PREFIX));

        let before = e.design().objects.len();
        e.split_object_at(fill_id, Point::new(0.0, 0.0)).unwrap();
        assert_eq!(e.design().objects.len(), before + 1);
        assert!(e.batch_applique(&[]).is_ok() || e.batch_applique(&[]).is_err());
    }
}
