//! Wave Z engine commands (D-66): "Simplify design", test swatches, stitch measurement and cuts.
//! Simplify and swatches are pure: they return commands the UI applies as one `batch` (one undo
//! step); measure and cuts read the planned stitches (kasnak-measure).

use crate::engine_cmds::parse_options;
use crate::session::{CmdResult, with_doc};
use kasnak_core::{Command, ObjectId};
use kasnak_engine::{ConvertStitchesResult, SimplifyOptions, SimplifyResult, SwatchOptions};
use kasnak_measure::{CutInfo, StitchMetrics};
use serde_json::Value;
use tauri::AppHandle;

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

/// `simplifyDesign(options)`: the commands and the totals before / after; nothing is applied.
#[tauri::command]
pub async fn simplify_design(app: AppHandle, doc: String, options: Value) -> CmdResult<SimplifyResult> {
    let options: SimplifyOptions = parse_options(options, "simplify options")?;
    with_doc(&app, &doc, "simplify_design", move |s| s.engine.simplify_design(&options).map_err(err)).await
}

/// `convertStitches(ids)` (D-118): imported stitches `ids` (empty = all) as objects; nothing is applied.
#[tauri::command]
pub async fn convert_stitches(
    app: AppHandle,
    doc: String,
    ids: Vec<ObjectId>,
) -> CmdResult<ConvertStitchesResult> {
    with_doc(&app, &doc, "convert_stitches", move |s| s.engine.convert_stitches(&ids).map_err(err)).await
}

/// `makeSwatches(id, options)`: the `AddObject` commands of the swatches; nothing is applied.
#[tauri::command]
pub async fn make_swatches(
    app: AppHandle,
    doc: String,
    id: ObjectId,
    options: Value,
) -> CmdResult<Vec<Command>> {
    let options: SwatchOptions = parse_options(options, "swatch options")?;
    with_doc(&app, &doc, "make_swatches", move |s| s.engine.make_swatches(id, options).map_err(err)).await
}

/// `measure()`: stitch-quality numbers of the planned stitches, with the design and machine so
/// the shape-aware and machine numbers are filled (kasnak-measure).
#[tauri::command]
pub async fn measure(app: AppHandle, doc: String) -> CmdResult<StitchMetrics> {
    with_doc(&app, &doc, "measure", move |s| {
        let p = s.engine.stitch_pattern().map_err(err)?;
        Ok(kasnak_measure::measure(&p, Some(s.engine.design()), Some(&s.engine.machine())))
    })
    .await
}

/// `cuts()`: every trim of the planned stitches with where and why.
#[tauri::command]
pub async fn cuts(app: AppHandle, doc: String) -> CmdResult<Vec<CutInfo>> {
    with_doc(&app, &doc, "cuts", move |s| {
        let p = s.engine.stitch_pattern().map_err(err)?;
        Ok(kasnak_measure::cuts(&p, Some(s.engine.design()), Some(&s.engine.machine())))
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use kasnak_core::{Design, FillParams, Object, Path, Shape, StitchKind};
    use kasnak_engine::Engine;
    use serde_json::json;

    #[test]
    fn options_parse_as_the_engine_api_sends_them() {
        let o: SimplifyOptions =
            parse_options(json!({"threads": 3, "min_detail_mm": null, "unite": "same_type"}), "x").unwrap();
        assert_eq!(o.threads, Some(3));
        assert!(!o.group_threads);
        let _: SimplifyOptions = parse_options(Value::Null, "x").unwrap();
        let s: SwatchOptions =
            parse_options(json!({"param": "spacing", "from": 0.3, "to": 0.6, "steps": 4}), "x").unwrap();
        assert_eq!(s.steps, 4);
        assert!(parse_options::<SwatchOptions>(json!({"param": "colour"}), "x").is_err());

        let mut d = Design::new();
        let o = Object::new(
            Shape::Path { path: Path::rect(-5.0, -5.0, 10.0, 10.0) },
            StitchKind::Fill(FillParams::default()),
            0,
        );
        let id = o.id;
        d.objects.push(o);
        let mut e = Engine::with_design(d);
        assert_eq!(e.make_swatches(id, s).unwrap().len(), 8, "copy + label each");
        let r = e.simplify_design(&SimplifyOptions { group_threads: true, ..Default::default() }).unwrap();
        assert!(r.before.stitches > 0);
        let p = e.stitch_pattern().unwrap();
        let m = kasnak_measure::measure(&p, Some(e.design()), Some(&e.machine()));
        assert!(m.needle_drops > 0 && m.shape.is_some(), "the design fills the shape-aware numbers");
        assert!(
            kasnak_measure::cuts(&p, Some(e.design()), Some(&e.machine()))
                .iter()
                .all(|c| c.at < p.commands.len())
        );
    }
}
