//! Tests of wave Z (D-66) test swatches: `Engine::make_swatches`.

use super::*;
use crate::swatches::{SwatchOptions, SwatchParam};
use kasnak_core::{FillParams, Path, RunParams, SatinParams, TextSpec};

fn engine_with(objects: Vec<Object>) -> Engine {
    let mut e = Engine::new();
    let commands = objects.into_iter().map(|object| Command::AddObject { object, index: None }).collect();
    e.apply(Command::Batch { commands, label: "test".into() }).unwrap();
    e
}

fn satin_line() -> Object {
    let path = Path::polyline(&[Point::new(-20.0, 0.0), Point::new(0.0, 0.0)], false);
    Object::new(Shape::Path { path }, StitchKind::Satin(SatinParams { width: 3.0, ..Default::default() }), 0)
}

fn fill(x: f64, y: f64) -> Object {
    Object::new(Shape::Path { path: Path::rect(x, y, 10.0, 8.0) }, StitchKind::Fill(FillParams::default()), 1)
}

fn opts(param: SwatchParam, from: f64, to: f64, steps: u32) -> SwatchOptions {
    SwatchOptions { param, from, to, steps, columns: None, gap_mm: None, labels: None }
}

fn added(cmds: &[Command]) -> Vec<Object> {
    cmds.iter()
        .map(|c| match c {
            Command::AddObject { object, index: None } => object.clone(),
            other => panic!("only AddObject expected: {other:?}"),
        })
        .collect()
}

fn bounds_of(e: &mut Engine, id: ObjectId) -> Rect {
    e.object_bounds().unwrap().into_iter().find(|(i, _)| *i == id).map(|(_, b)| b).unwrap()
}

#[test]
fn swatches_step_the_setting_and_carry_labels() {
    let line = satin_line();
    let id = line.id;
    let mut e = engine_with(vec![line, fill(-30.0, 5.0)]);
    let revision = e.revision();
    // One column: the grid fits right of the design in the default hoop.
    let cmds = e
        .make_swatches(id, SwatchOptions { columns: Some(1), ..opts(SwatchParam::Spacing, 0.3, 0.5, 5) })
        .unwrap();
    assert_eq!(e.revision(), revision, "pure: the design is unchanged");
    let objs = added(&cmds);
    assert_eq!(objs.len(), 10, "5 copies + 5 labels");
    let copies: Vec<&Object> = objs.iter().step_by(2).collect();
    let labels: Vec<&Object> = objs.iter().skip(1).step_by(2).collect();
    let expect = [0.3, 0.35, 0.4, 0.45, 0.5];
    for (c, v) in copies.iter().zip(expect) {
        let StitchKind::Satin(s) = &c.stitch else { panic!("satin copy") };
        assert!((s.spacing - v).abs() < 1e-12, "{} vs {v}", s.spacing);
        assert!(c.id != id && matches!(c.shape, Shape::Path { .. }));
    }
    for (l, text) in labels.iter().zip(["0.3", "0.35", "0.4", "0.45", "0.5"]) {
        let Shape::Text(spec) = &l.shape else { panic!("text label") };
        assert_eq!(spec.text, text);
        assert_eq!(spec.glyph_stitch, kasnak_core::GlyphStitch::Run);
        assert!(
            matches!(l.stitch, StitchKind::Run(_))
                && matches!(spec.font, kasnak_core::FontRef::Builtin { .. })
        );
    }
    // Applied: everything sews; copies sit right of the design, each label under its copy.
    let design_right = e.object_bounds().unwrap().iter().map(|(_, b)| b.max.x).fold(f64::MIN, f64::max);
    e.apply(Command::Batch { commands: cmds, label: "Swatches".into() }).unwrap();
    assert!(e.failed_objects().is_empty(), "{:?}", e.failed_objects());
    for pair in objs.chunks(2) {
        let (cb, lb) = (bounds_of(&mut e, pair[0].id), bounds_of(&mut e, pair[1].id));
        assert!(cb.min.x > design_right, "{cb:?} right of {design_right}");
        assert!(lb.min.y > cb.max.y - 0.5, "label {lb:?} under copy {cb:?}");
        assert!((lb.center().x - cb.center().x).abs() < 1.0, "label centred: {lb:?} {cb:?}");
        assert!(lb.height() < 5.0, "small label: {lb:?}");
    }
}

#[test]
fn swatch_grid_columns_gap_and_no_labels() {
    let f = fill(0.0, 0.0);
    let id = f.id;
    let mut e = engine_with(vec![f]);
    let o = SwatchOptions {
        columns: Some(2),
        gap_mm: Some(3.0),
        labels: Some(false),
        ..opts(SwatchParam::Angle, 0.0, 90.0, 4)
    };
    let cmds = e.make_swatches(id, o).unwrap();
    let objs = added(&cmds);
    assert_eq!(objs.len(), 4, "no labels");
    let angles: Vec<f64> = objs
        .iter()
        .map(|o| if let StitchKind::Fill(p) = &o.stitch { p.angle_deg } else { f64::NAN })
        .collect();
    assert_eq!(angles, vec![0.0, 30.0, 60.0, 90.0]);
    // 2 × 2 grid with 3 mm between the sewn copies; columns share their centre line.
    e.apply(Command::Batch { commands: cmds, label: "Swatches".into() }).unwrap();
    let b: Vec<Rect> = objs.iter().map(|o| bounds_of(&mut e, o.id)).collect();
    let tol = 0.05;
    assert!(b[1].min.x - b[0].max.x >= 3.0 - tol && b[3].min.x - b[2].max.x >= 3.0 - tol, "{b:?}");
    assert!(b[2].min.y - b[0].max.y >= 3.0 - tol && b[3].min.y - b[1].max.y >= 3.0 - tol, "{b:?}");
    assert!(
        (b[0].center().x - b[2].center().x).abs() < tol && (b[0].min.y - b[1].min.y).abs() < tol,
        "{b:?}"
    );
}

#[test]
fn swatches_go_below_when_the_hoop_is_too_narrow() {
    let e = Engine::new();
    let half = e.hoop().expect("default hoop").width / 2.0;
    // A fill reaching the hoop's right edge: no room on the right.
    let f = fill(half - 12.0, -20.0);
    let id = f.id;
    let mut e = engine_with(vec![f]);
    let cmds = e.make_swatches(id, opts(SwatchParam::Spacing, 0.3, 0.6, 3)).unwrap();
    let objs = added(&cmds);
    e.apply(Command::Batch { commands: cmds, label: "Swatches".into() }).unwrap();
    for o in objs.iter().step_by(2) {
        let b = bounds_of(&mut e, o.id);
        assert!(b.min.y > -12.0 + 4.0, "below the design (ends at y −12): {b:?}");
    }
}

#[test]
fn swatches_refuse_what_does_not_apply() {
    let line = satin_line();
    let closed = Object::new(
        Shape::Path { path: Path::rect(0.0, 0.0, 20.0, 4.0) },
        StitchKind::Satin(SatinParams::default()),
        0,
    );
    let fixed = Object::new(
        Shape::Path { path: Path::polyline(&[Point::new(0.0, 10.0), Point::new(20.0, 10.0)], false) },
        StitchKind::Satin(SatinParams { angle_deg: Some(30.0), ..Default::default() }),
        0,
    );
    let run = Object::new(
        Shape::Path { path: Path::polyline(&[Point::new(0.0, 20.0), Point::new(20.0, 20.0)], false) },
        StitchKind::Run(RunParams::default()),
        0,
    );
    let text = Object::new(
        Shape::Text(TextSpec { text: "A".into(), ..Default::default() }),
        StitchKind::Satin(SatinParams::default()),
        0,
    );
    let f = fill(30.0, 0.0);
    let ids = [line.id, closed.id, fixed.id, run.id, text.id, f.id];
    let e = engine_with(vec![line, closed, fixed, run, text, f]);
    let err = |id, p, steps| e.make_swatches(id, opts(p, 1.0, 2.0, steps)).unwrap_err().to_string();
    assert!(err(ids[5], SwatchParam::Lean, 3).contains("lean"), "lean on a fill");
    assert!(err(ids[5], SwatchParam::Width, 3).contains("width"));
    assert!(err(ids[3], SwatchParam::Spacing, 3).contains("running stitch"));
    assert!(
        err(ids[1], SwatchParam::Width, 3).contains("satin lines"),
        "closed satin takes its width from its shape"
    );
    assert!(err(ids[2], SwatchParam::Lean, 3).contains("fixed stitch angle"));
    assert!(err(ids[4], SwatchParam::Spacing, 3).contains("text"));
    assert!(err(ids[0], SwatchParam::Spacing, 1).contains("2–25"));
    assert!(err(ids[0], SwatchParam::Spacing, 26).contains("2–25"));
    assert!(e.make_swatches(ObjectId::new_v4(), opts(SwatchParam::Spacing, 1.0, 2.0, 3)).is_err());
    // What applies works.
    for (id, p) in [
        (ids[0], SwatchParam::Lean),
        (ids[0], SwatchParam::Width),
        (ids[3], SwatchParam::StitchLength),
        (ids[5], SwatchParam::PullComp),
    ] {
        assert_eq!(e.make_swatches(id, opts(p, 1.0, 2.0, 3)).unwrap().len(), 6, "{p:?}");
    }
}
