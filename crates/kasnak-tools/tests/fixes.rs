//! `run_validation fixes: true` (calls that clear the problems, ready for `batch`), imported stitches to
//! objects, and the name of a thread that comes with a new object.

use kasnak_core::{
    Command, Design, FillParams, Object, Path, Point, SatinParams, Shape, StitchKind, TextSpec,
};
use kasnak_engine::{Engine, Format};
use kasnak_tools::{ToolOptions, ToolOutput, call};
use serde_json::{Value, json};

const OPTS: ToolOptions = ToolOptions { vision: true, files: false };

fn run(e: &mut Engine, tool: &str, args: Value) -> ToolOutput {
    call(e, &[], tool, &args, &OPTS).unwrap_or_else(|err| panic!("{tool} {args}: {err}"))
}

fn result(e: &mut Engine, tool: &str, args: Value) -> Value {
    serde_json::from_str(&run(e, tool, args).text).unwrap()
}

fn rect(name: &str, x: f64, y: f64, w: f64, h: f64, stitch: StitchKind) -> Object {
    Object::new(Shape::Path { path: Path::rect(x, y, w, h) }, stitch, 0).with_name(name)
}

/// Off the hoop's middle, a fill too thin for a fill, a satin too thin for a satin, tiny lettering.
fn sick() -> Engine {
    let mut d = Design::new();
    let line = Path::polyline(&[Point::new(0.0, 0.0), Point::new(0.0, 20.0)], false);
    let satin = StitchKind::Satin(SatinParams { width: 0.4, ..Default::default() });
    let small = TextSpec { text: "ab".into(), height_mm: 3.0, ..Default::default() };
    d.objects = vec![
        rect("Block", 40.0, 0.0, 12.0, 12.0, StitchKind::Fill(FillParams::default())),
        rect("Thin", 10.0, 0.0, 1.0, 20.0, StitchKind::Fill(FillParams::default())),
        Object::new(Shape::Path { path: line }, satin, 0).with_name("Hair"),
        Object::new(Shape::Text(small), StitchKind::Satin(SatinParams::default()), 0).with_name("Small"),
    ];
    Engine::with_design(d)
}

#[test]
fn fixes_run_as_one_batch_and_leave_what_they_promise() {
    let mut e = sick();
    let revision = e.revision();
    let plain = result(&mut e, "run_validation", json!({}));
    assert!(plain["fixes"].is_null(), "only when asked: {plain}");
    let found = run(&mut e, "run_validation", json!({"fixes": true}));
    assert!(found.command.is_none());
    assert_eq!(e.revision(), revision, "a check changes nothing");
    let found: Value = serde_json::from_str(&found.text).unwrap();
    let steps = found["fixes"].as_array().unwrap();
    let left = found["left_after_fixes"].as_array().unwrap().len();
    assert!(steps.len() >= 2, "{found}");
    assert!((left as u64) < plain["count"].as_u64().unwrap(), "{found}");

    run(&mut e, "batch", json!({"steps": steps}));
    assert_eq!(e.revision(), revision + 1, "one undo step");
    let after = result(&mut e, "run_validation", json!({}));
    assert_eq!(after["count"], left, "as promised: {after}");
}

/// Letters over a knockdown base: the pile where two strokes cross gets lower, but stays over six layers.
#[test]
fn a_stack_that_only_gets_lower_is_still_worth_it() {
    let mut e = Engine::with_design(Design::new());
    run(&mut e, "add_text", json!({"text": "Elif", "height_mm": 25, "font": "kasnak-script"}));
    run(&mut e, "shape_objects", json!({"op": "knockdown"}));
    let before = e.thread_stacks().unwrap()[0].most;
    let found = result(&mut e, "run_validation", json!({"fixes": true}));
    assert!(found["fixes"].to_string().contains("reduce_thread_stacks"), "{found}");
    run(&mut e, "batch", json!({"steps": found["fixes"]}));
    assert!(e.thread_stacks().unwrap().first().is_none_or(|s| s.most < before));
}

#[test]
fn a_locked_object_is_left_alone() {
    let mut e = sick();
    for mut object in e.design().objects.clone() {
        object.locked = true;
        e.apply(Command::UpdateObject { object }).unwrap();
    }
    let found = result(&mut e, "run_validation", json!({"fixes": true}));
    let steps = found["fixes"].as_array().unwrap();
    assert!(steps.iter().all(|s| s["tool"] == "set_design_settings"), "{found}");
}

#[test]
fn imported_stitches_become_objects() {
    let mut source = Engine::with_design(Design::new());
    let fill = rect("Block", -10.0, -10.0, 20.0, 20.0, StitchKind::Fill(FillParams::default()));
    source.apply(Command::AddObject { object: fill, index: None }).unwrap();
    let dst = source.export(Format::Dst).unwrap();

    let mut e = Engine::with_design(Design::new());
    e.import_machine_file("old.dst", &dst).unwrap();
    let imported = e.design().clone();
    // The refusal names the way out.
    let refused = call(&mut e, &[], "set_stitch_type", &json!({"ids": ["all"], "type": "satin"}), &OPTS)
        .unwrap_err()
        .to_string();
    assert!(refused.contains("stitches_to_objects"), "{refused}");

    run(&mut e, "shape_objects", json!({"op": "stitches_to_objects"}));
    assert!(e.design().objects.iter().any(|o| matches!(o.stitch, StitchKind::Fill(_))));
    assert!(e.undo());
    assert_eq!(*e.design(), imported, "one undo step");

    let mut none = sick();
    let err = call(&mut none, &[], "shape_objects", &json!({"op": "stitches_to_objects"}), &OPTS);
    assert!(err.unwrap_err().to_string().contains("nothing to convert"));
}

#[test]
fn a_new_thread_is_not_named_after_the_object() {
    let mut e = Engine::with_design(Design::new());
    run(&mut e, "add_text", json!({"text": "Elif", "name": "Name", "color": "#1b3a6b"}));
    let thread = e.design().palette.last().unwrap();
    assert_eq!((thread.color.to_hex().as_str(), thread.name.as_str()), ("#1b3a6b", "#1b3a6b"));
}

#[test]
fn a_design_without_problems_has_nothing_to_fix() {
    let found = result(&mut Engine::with_design(Design::new()), "run_validation", json!({"fixes": true}));
    assert_eq!((&found["count"], &found["note"]), (&json!(0), &json!("nothing to fix")), "{found}");
}

/// Many objects with the same problem get one call, not one each; a locked one among them is left out.
#[test]
fn the_same_problem_is_one_call() {
    let mut e = Engine::with_design(Design::new());
    for i in 0..12 {
        let mut o = rect("Thin", f64::from(i) * 5.0, 0.0, 0.8, 10.0, StitchKind::Fill(FillParams::default()));
        o.locked = i == 0;
        e.apply(Command::AddObject { object: o, index: None }).unwrap();
    }
    let found = result(&mut e, "run_validation", json!({"fixes": true}));
    let to_satin: Vec<&Value> =
        found["fixes"].as_array().unwrap().iter().filter(|s| s["tool"] == "set_stitch_type").collect();
    assert_eq!(to_satin.len(), 1, "{found}");
    assert_eq!(to_satin[0]["args"]["ids"].as_array().unwrap().len(), 11, "{found}");
}
