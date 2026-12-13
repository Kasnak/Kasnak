//! Ripple fill (MA-12) and "break into columns" (MA-16) through the agent tools: the stitch type
//! with its parameters, and the shape operation as one undo step.

use kasnak_core::{Design, FillParams, Object, Path, Point, RippleParams, SatinParams, Shape, StitchKind};
use kasnak_engine::Engine;
use kasnak_tools::{ToolOptions, ToolOutput, call};
use serde_json::{Value, json};

const OPTS: ToolOptions = ToolOptions { vision: true, files: false };

fn design() -> Design {
    let mut d = Design::new();
    let patch = Object::new(
        Shape::Path { path: Path::rect(0.0, 0.0, 40.0, 30.0) },
        StitchKind::Fill(FillParams::default()),
        0,
    );
    let mut ring = Path::ellipse(70.0, 20.0, 15.0, 15.0);
    ring.subpaths.extend(Path::ellipse(70.0, 20.0, 11.0, 11.0).subpaths);
    ring.subpaths.extend(
        Path::polyline(
            &[Point::new(0.0, 40.0), Point::new(40.0, 46.0), Point::new(40.0, 50.0), Point::new(0.0, 44.0)],
            true,
        )
        .subpaths,
    );
    let satin = Object::new(Shape::Path { path: ring }, StitchKind::Satin(SatinParams::default()), 0);
    d.objects = vec![patch.with_name("Patch"), satin.with_name("Badge")];
    d
}

fn run(e: &mut Engine, name: &str, args: Value) -> kasnak_core::Result<ToolOutput> {
    call(e, &[], name, &args, &OPTS)
}

fn obj(e: &Engine, name: &str) -> Object {
    e.design().objects.iter().find(|o| o.name == name).cloned().unwrap()
}

/// The call succeeds as one undo step.
fn one_step(e: &mut Engine, name: &str, args: Value) {
    let rev = e.revision();
    run(e, name, args.clone()).unwrap_or_else(|err| panic!("{name} {args}: {err}"));
    assert_eq!(e.revision(), rev + 1, "{name}: exactly one apply");
}

#[test]
fn ripple_is_a_stitch_type_with_its_parameters() {
    let mut e = Engine::with_design(design());
    one_step(&mut e, "set_stitch_type", json!({"ids": ["Patch"], "type": "ripple"}));
    assert_eq!(obj(&e, "Patch").stitch, StitchKind::Ripple(RippleParams::default()));
    one_step(
        &mut e,
        "set_params",
        json!({"ids": ["Patch"], "params": {"spacing": 4, "spiral": true, "passes": 3, "length": 2}}),
    );
    assert_eq!(
        obj(&e, "Patch").stitch,
        StitchKind::Ripple(RippleParams { spacing: 4.0, stitch_length: 2.0, spiral: true, repeats: 3 })
    );
    // Clamped like every other parameter; the summary lists them.
    run(&mut e, "set_params", json!({"ids": ["Patch"], "params": {"spacing": 99}})).unwrap();
    let StitchKind::Ripple(p) = obj(&e, "Patch").stitch else { panic!("not ripple") };
    assert_eq!(p.spacing, 15.0);
    let out = run(&mut e, "list_objects", json!({})).unwrap();
    assert!(out.text.contains("ripple"), "{}", out.text);
    assert!(e.object_stitches(obj(&e, "Patch").id).unwrap().stitch_count() > 50);
    // The spiral preset.
    let mut e = Engine::with_design(design());
    one_step(&mut e, "set_stitch_type", json!({"ids": ["Patch"], "type": "ripple_spiral"}));
    assert!(matches!(obj(&e, "Patch").stitch, StitchKind::Ripple(RippleParams { spiral: true, .. })));
}

#[test]
fn break_into_columns_is_one_step() {
    let mut e = Engine::with_design(design());
    let before = e.object_stitches(obj(&e, "Badge").id).unwrap().stitch_count();
    one_step(&mut e, "shape_objects", json!({"op": "break_into_columns", "ids": ["Badge"]}));
    let d = e.design().clone();
    assert_eq!(d.objects[0].name, "Patch");
    let cols: Vec<&Object> = d.objects[1..].iter().collect();
    assert_eq!(cols.len(), 2, "a ring and a bar");
    assert!(cols.iter().all(|o| matches!(o.shape, Shape::Column { .. }) && o.thread == 0));
    let after: usize = cols.iter().map(|o| e.object_stitches(o.id).unwrap().stitch_count()).sum();
    assert!((after as f64 / before as f64 - 1.0).abs() < 0.02, "{before} → {after}");
    assert_eq!(e.undo_label(), Some(kasnak_engine::BREAK_INTO_COLUMNS_LABEL));
    // A fill is not satin.
    let err =
        run(&mut e, "shape_objects", json!({"op": "break_into_columns", "ids": ["Patch"]})).unwrap_err();
    assert!(err.to_string().contains("satin"), "{err}");
}
