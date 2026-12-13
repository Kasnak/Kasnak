//! Wave Z (D-66): strict arguments, terse answers, batch with references and rollback, and the
//! review / simplify / swatch / hidden-issue / check-limit tools.

use kasnak_core::{Design, Error, FillParams, Object, Path, Shape, StitchKind};
use kasnak_engine::Engine;
use kasnak_tools::{ToolOptions, ToolOutput, call, definitions};
use serde_json::{Value, json};

const OPTS: ToolOptions = ToolOptions { vision: false, files: false };

fn fill(x: f64, w: f64, thread: usize, name: &str) -> Object {
    Object::new(
        Shape::Path { path: Path::rect(x, -w / 2.0, w, w) },
        StitchKind::Fill(FillParams::default()),
        thread,
    )
    .with_name(name)
}

/// Two 20 mm fills in different threads and a 1.5 mm fill (too small to sew well).
fn engine() -> Engine {
    let mut d = Design::new();
    d.objects = vec![fill(-30.0, 20.0, 0, "Left"), fill(10.0, 20.0, 1, "Right"), fill(0.0, 1.5, 0, "Dot")];
    d.settings.sew_as_listed = Some(true); // the dot keeps its own colour block
    Engine::with_design(d)
}

fn run(e: &mut Engine, name: &str, args: Value) -> kasnak_core::Result<ToolOutput> {
    call(e, &[], name, &args, &OPTS)
}

fn ok(e: &mut Engine, name: &str, args: Value) -> Value {
    let out = run(e, name, args.clone()).unwrap_or_else(|err| panic!("{name} {args}: {err}"));
    serde_json::from_str(&out.text).unwrap()
}

fn err(e: &mut Engine, name: &str, args: Value) -> String {
    match run(e, name, args.clone()) {
        Err(Error::Invalid(m)) => m,
        other => panic!("{name} {args} should fail: {other:?}"),
    }
}

fn codes(v: &Value, key: &str) -> Vec<String> {
    v[key].as_array().unwrap().iter().map(|w| w["code"].as_str().unwrap().to_string()).collect()
}

#[test]
fn unknown_arguments_are_refused_with_the_list() {
    let mut e = engine();
    let before = e.design().clone();
    let m = err(&mut e, "import_svg", json!({"svg": "<svg/>", "widht_mm": 50}));
    assert!(m.contains("`widht_mm`") && m.contains("width_mm") && m.contains("svg"), "{m}");
    let m = err(&mut e, "add_shape", json!({"shape": "rect", "colour": "#ff0000"}));
    assert!(m.contains("`colour`") && m.contains("color"), "{m}");
    // Read-only tools do not take terse.
    assert!(err(&mut e, "get_stats", json!({"terse": true})).contains("`terse`"));
    assert_eq!(e.design(), &before);
    // Accepted aliases and set_params' flat parameters still work.
    ok(&mut e, "set_params", json!({"id": "Left", "spacing": 0.5}));
    ok(&mut e, "edit_guides", json!({"operation": "add", "orientation": "vertical", "position": 3}));
    assert!(
        err(&mut e, "set_params", json!({"ids": ["Left"], "params": {"spacing": 0.5}, "speling": 1}))
            .contains("`speling`")
    );
}

#[test]
fn every_tool_declares_read_only_and_mutating_tools_take_terse() {
    let defs = definitions(&ToolOptions { vision: true, files: true });
    for d in &defs {
        let terse = d.input_schema["properties"].get("terse").is_some();
        let writes_files = matches!(d.name.as_str(), "export_design" | "save_design");
        assert_eq!(terse, !d.read_only && !writes_files, "{}", d.name);
    }
    let ro = |n: &str| defs.iter().find(|d| d.name == n).unwrap().read_only;
    assert!(ro("review_design") && ro("run_validation"));
    assert!(!ro("batch") && !ro("simplify_design") && !ro("hide_issue") && !ro("set_check_limits"));
}

#[test]
fn terse_answers_added_ids_and_new_problems_only() {
    let mut e = engine();
    let v = ok(
        &mut e,
        "add_shape",
        json!({"shape": "rect", "width": 1.5, "x": 40, "name": "Speck", "terse": true}),
    );
    assert_eq!(v["ok"], true);
    assert_eq!(v["changed"], true);
    assert_eq!(v["added_names"], json!(["Speck"]));
    let added = v["added"][0].as_str().unwrap();
    assert!(e.design().objects.iter().any(|o| o.id.simple().to_string().starts_with(added)));
    // Only the speck's problem is new (the dot's was there before).
    assert_eq!(codes(&v, "new_issues"), ["fill_too_small"]);
    assert!(v["new_issues"][0]["object"].as_str().unwrap() == added);
    assert!(v.get("id").is_none() && v.get("notes").is_none());
    // Nothing changed: still terse.
    let v = ok(&mut e, "set_params", json!({"ids": ["Speck"], "params": {"spacing": 0.4}, "terse": "true"}));
    assert_eq!(v["changed"], false);
    assert_eq!(v["added"], json!([]));
}

#[test]
fn batch_resolves_references_and_is_one_undo_step() {
    let mut e = engine();
    let before = e.design().clone();
    let out = run(
        &mut e,
        "batch",
        json!({"steps": [
            {"tool": "add_shape", "args": {"shape": "ellipse", "width": 12, "name": "Sun"}},
            {"tool": "set_thread", "args": {"ids": ["$0.added.0"], "color": "#ffcc00", "name": "Gold"}},
            {"tool": "add_text", "args": {"text": "$$5", "height_mm": 8, "y": 30}},
            {"tool": "transform", "args": {"ids": ["$0.id", "$2.added.0"], "dx": 5}},
        ]}),
    )
    .unwrap();
    let v: Value = serde_json::from_str(&out.text).unwrap();
    assert_eq!(v["steps"].as_array().unwrap().len(), 4);
    let d = e.design();
    let sun = d.objects.iter().find(|o| o.name == "Sun").unwrap();
    assert_eq!(d.palette[sun.thread].name, "Gold");
    let text = d.objects.iter().find_map(|o| match &o.shape {
        Shape::Text(t) => Some(t.text.clone()),
        _ => None,
    });
    assert_eq!(text.as_deref(), Some("$5"));
    assert!(out.command.is_some());
    assert!(e.undo());
    assert_eq!(e.design(), &before, "one undo step undoes the whole batch");
    assert!(!e.can_undo());
}

#[test]
fn a_failing_step_applies_nothing_and_is_named() {
    let mut e = engine();
    let before = e.design().clone();
    let m = err(
        &mut e,
        "batch",
        json!({"steps": [
            {"tool": "add_shape", "args": {"shape": "rect"}},
            {"tool": "set_params", "args": {"ids": ["$0.added.0"], "params": {"spacing": "dense"}}},
        ]}),
    );
    assert!(m.starts_with("step 1 (set_params)") && m.contains("nothing was applied"), "{m}");
    assert_eq!(e.design(), &before);
    assert!(!e.can_undo());
    for (steps, part) in [
        (
            json!([{"tool": "add_shape", "args": {"shape": "rect"}}, {"tool": "undo"}]),
            "cannot run inside batch",
        ),
        (
            json!([{"tool": "set_thread", "args": {"ids": ["$1.added.0"], "palette_index": 0}}]),
            "has not run yet",
        ),
        (
            json!([{"tool": "add_shape", "args": {"shape": "rect"}}, {"tool": "delete_objects", "args": {"ids": ["$0.nope"]}}]),
            "no `nope`",
        ),
        (json!([{"tool": "add_shape", "args": {"shape": "rect", "widht": 3}}]), "`widht`"),
        (json!([{"tool": "add_shape", "arguments": {}}]), "only `tool` and `args`"),
    ] {
        let m = err(&mut e, "batch", json!({"steps": steps}));
        assert!(m.contains(part), "{m}");
    }
    assert_eq!(e.design(), &before);
    // A terse batch answers like any terse call.
    let v = ok(
        &mut e,
        "batch",
        json!({"terse": true, "steps": [{"tool": "add_shape", "args": {"shape": "star"}}]}),
    );
    assert_eq!(v["added"].as_array().unwrap().len(), 1);
    assert!(v.get("steps").is_none());
}

#[test]
fn simplify_dry_run_changes_nothing_and_the_real_run_is_one_step() {
    let mut e = engine();
    let before = e.design().clone();
    let v = ok(&mut e, "simplify_design", json!({"threads": 1, "dry_run": true}));
    assert_eq!(v["dry_run"], true);
    assert_eq!(v["before"]["threads"], 2);
    assert_eq!(v["after"]["threads"], 1);
    assert_eq!(e.design(), &before);
    assert!(!e.can_undo());
    ok(&mut e, "simplify_design", json!({"threads": 1, "min_detail_mm": 1.8}));
    assert_eq!(e.design().objects.len(), 2, "the dot is removed");
    assert!(e.design().objects.iter().all(|o| o.thread == e.design().objects[0].thread));
    assert_eq!(e.undo_label(), Some("Simplify design"));
    assert!(err(&mut e, "simplify_design", json!({})).contains("at least one"));
}

#[test]
fn swatches_are_added_in_one_step() {
    let mut e = engine();
    let n = e.design().objects.len();
    let v = ok(
        &mut e,
        "make_swatches",
        json!({"id": "Left", "param": "spacing", "from": 0.3, "to": 0.6, "steps": 3}),
    );
    assert_eq!(v["added"].as_array().unwrap().len(), 6, "a copy and a label each");
    assert_eq!(e.design().objects.len(), n + 6);
    assert_eq!(e.undo_label(), Some("Make swatches"));
    assert!(
        err(
            &mut e,
            "make_swatches",
            json!({"id": "Left", "param": "colour", "from": 0, "to": 1, "steps": 3})
        )
        .contains("param")
    );
    assert!(
        err(
            &mut e,
            "make_swatches",
            json!({"id": "Left", "param": "spacing", "from": 0.3, "to": 0.6, "steps": 40})
        )
        .contains("steps")
    );
}

#[test]
fn hidden_issues_are_counted_apart_and_can_be_shown_again() {
    let mut e = engine();
    let v = ok(&mut e, "run_validation", json!({}));
    assert_eq!(v["hidden"], 0);
    assert!(
        err(&mut e, "hide_issue", json!({"code": "fill_too_small", "object": "Left"}))
            .contains("current problems")
    );
    ok(&mut e, "hide_issue", json!({"code": "fill_too_small", "object": "Dot"}));
    assert_eq!(e.design().hidden_issues.len(), 1);
    let v = ok(&mut e, "run_validation", json!({}));
    assert_eq!(v["hidden"], 1);
    let review = ok(&mut e, "review_design", json!({}));
    assert_eq!(review["hidden_issues"], 1);
    assert!(!codes(&review["issues"], "warning").contains(&"fill_too_small".to_string()));
    ok(&mut e, "unhide_issue", json!({"code": "fill_too_small", "object": "Dot"}));
    assert!(e.design().hidden_issues.is_empty());
    assert!(
        err(&mut e, "unhide_issue", json!({"code": "fill_too_small", "object": "Dot"}))
            .contains("not hidden")
    );
}

#[test]
fn check_limits_live_on_the_designs_machine() {
    let mut e = engine();
    let builtin = e.design().settings.machine.clone();
    let has = |e: &mut Engine| {
        codes(&ok(e, "run_validation", json!({})), "warnings").contains(&"fill_too_small".to_string())
    };
    assert!(has(&mut e));
    ok(&mut e, "set_check_limits", json!({"smallest_fill": 1.0}));
    let s = &e.design().settings;
    let m = s.custom_machine.clone().unwrap();
    assert_eq!(s.machine, m.id);
    assert_ne!(m.id, builtin);
    assert_eq!(m.check_limits.as_ref().unwrap().smallest_fill, Some(1.0));
    assert!(!has(&mut e));
    // The design's own machine is updated in place.
    ok(&mut e, "set_check_limits", json!({"smallest_fill": null, "density": 18}));
    let m2 = e.design().settings.custom_machine.clone().unwrap();
    assert_eq!(m2.id, m.id);
    assert_eq!(m2.check_limits.unwrap().density, Some(18.0));
    assert!(has(&mut e));
    assert!(err(&mut e, "set_check_limits", json!({})).contains("density 18"));
}

#[test]
fn review_reads_only() {
    let mut e = engine();
    let before = e.design().clone();
    let v = ok(&mut e, "review_design", json!({}));
    assert!(codes(&v["issues"], "warning").contains(&"fill_too_small".to_string()));
    assert!(v["stats"]["stitches"].as_u64().unwrap() > 0);
    assert_eq!(v["stats"]["colors"], 2);
    assert!(v["time_savers"].is_array());
    assert_eq!(e.design(), &before);
    assert!(!e.can_undo());
}

#[test]
fn measure_compares_with_an_earlier_result_and_lists_cuts() {
    let mut e = engine();
    let first = ok(&mut e, "measure_stitching", json!({}));
    let m = &first["metrics"];
    assert!(m["needle_drops"].as_u64().unwrap() > 0 && m["shape"].is_object(), "{m}");
    let same = ok(&mut e, "measure_stitching", json!({"before": first.clone()}));
    assert_eq!(same["verdict"], "same");
    // Without the last dot (its own colour block) the design sews with less of everything.
    ok(&mut e, "delete_objects", json!({"ids": ["Dot"]}));
    let after = ok(&mut e, "measure_stitching", json!({"before": first["metrics"].to_string()}));
    assert_eq!(after["verdict"], "better", "{}", after["changed"]);
    assert_eq!(after["changed"]["colour_changes"]["better"], true);
    assert!(err(&mut e, "measure_stitching", json!({"before": 3})).contains("earlier"));

    let cuts = ok(&mut e, "get_cuts", json!({}));
    let n = cuts["count"].as_u64().unwrap() as usize;
    assert_eq!(cuts["cuts"].as_array().unwrap().len(), n);
    let total: u64 = cuts["by_reason"].as_object().unwrap().values().map(|v| v.as_u64().unwrap()).sum();
    assert_eq!(total as usize, n);
    assert!(ok(&mut e, "review_design", json!({}))["metrics"]["needle_drops"].as_u64().unwrap() > 0);
}
