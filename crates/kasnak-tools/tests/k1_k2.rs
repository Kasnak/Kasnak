//! Waves K1 / K2 (D-42…D-48): every new tool and parameter on a real `Engine` — the result,
//! exactly one undo step per call, the undo label, and the returned command replaying exactly.

use kasnak_core::defaults::DEFAULTS_VERSION;
use kasnak_core::{
    Affine, Anchor, AppliqueCover, AppliqueParams, Command, Connector, CornerStyle, Design, Error,
    FillParams, Group, GuideOrientation, HoopShape, LockStyle, Object, ObjectId, OpenPattern, Path, Point,
    RunParams, RunStyle, SatinParams, Shape, StitchKind,
};
use kasnak_engine::Engine;
use kasnak_tools::summary::{object_bounds, resolve_object};
use kasnak_tools::{ToolOptions, ToolOutput, call, definitions, design_context, instructions};
use serde_json::{Value, json};

const OPTS: ToolOptions = ToolOptions { vision: false, files: false };

fn rect(name: &str, x: f64, y: f64, w: f64, h: f64, thread: usize) -> Object {
    Object::new(Shape::Path { path: Path::rect(x, y, w, h) }, StitchKind::Fill(FillParams::default()), thread)
        .with_name(name)
}

fn line(name: &str, pts: &[(f64, f64)]) -> Object {
    let pts: Vec<Point> = pts.iter().map(|(x, y)| Point::new(*x, *y)).collect();
    Object::new(Shape::Path { path: Path::polyline(&pts, false) }, StitchKind::Run(RunParams::default()), 0)
        .with_name(name)
}

fn design(objects: Vec<Object>) -> Design {
    let mut d = Design::new();
    d.objects = objects;
    d
}

fn run(e: &mut Engine, name: &str, args: Value) -> kasnak_core::Result<ToolOutput> {
    call(e, &[], name, &args, &OPTS)
}

fn result(out: &ToolOutput) -> Value {
    serde_json::from_str(&out.text).expect("tool text is JSON")
}

/// Run a mutating tool on a copy of `d` and check: one apply (revision + 1), the returned
/// command replays to the same design, one undo restores `d`, nothing more to undo, and the
/// undo label is the command's label. Returns the engine after the call and the output.
fn one_step(d: &Design, name: &str, args: Value) -> (Engine, ToolOutput) {
    let mut e = Engine::with_design(d.clone());
    let rev = e.revision();
    let out = run(&mut e, name, args.clone()).unwrap_or_else(|err| panic!("{name} {args}: {err}"));
    let cmd = out.command.clone().unwrap_or_else(|| panic!("{name} {args}: no command"));
    assert_eq!(e.revision(), rev + 1, "{name}: exactly one apply");
    assert!(!out.changes.is_empty(), "{name}: change lines");
    let label = e.undo_label().map(str::to_string).expect("undo label");
    assert_eq!(label, cmd.label(), "{name}: undo label is the command label");
    assert!(!label.is_empty() && label.chars().count() <= 81, "{name}: clear label '{label}'");
    let mut replay = d.clone();
    kasnak_engine::apply_command(&mut replay, cmd).unwrap();
    assert_eq!(&replay, e.design(), "{name}: returned command reproduces the change");
    let after = e.design().clone();
    assert!(e.undo(), "{name}");
    assert_eq!(e.design(), d, "{name}: one undo restores the design");
    assert!(!e.can_undo(), "{name}: only one undo step");
    assert!(e.redo());
    assert_eq!(e.design(), &after);
    (e, out)
}

fn obj(e: &Engine, id: ObjectId) -> Object {
    e.design().object(id).cloned().unwrap_or_else(|| panic!("object {id} is gone"))
}

fn id_of(e: &Engine, short: &str) -> ObjectId {
    resolve_object(e.design(), short).unwrap()
}

// ----- definitions, guide, context ----------------------------------------------------------

#[test]
fn new_tools_are_defined_for_every_client() {
    let defs = definitions(&OPTS);
    for name in ["shape_objects", "edit_groups", "edit_guides", "edit_palette"] {
        let d = defs.iter().find(|d| d.name == name).unwrap_or_else(|| panic!("{name} missing"));
        assert!(!d.read_only, "{name}");
        assert_eq!(d.input_schema["required"], json!(["op"]), "{name}");
    }
    assert!(defs.iter().find(|d| d.name == "shape_objects").unwrap().destructive);
    let params = &defs.iter().find(|d| d.name == "set_params").unwrap().input_schema["properties"]["params"];
    for key in [
        "style",
        "passes",
        "auto_spacing",
        "pull_comp_sides",
        "push_comp",
        "corner",
        "layers",
        "along",
        "keep_long",
        "random_offset",
        "rough_edge",
        "density_profile",
        "cover",
        "cut_line",
        "lock_style",
        "tie_off_style",
        "tie_off_length",
        "tie_off_count",
        "cell",
        "coverage",
        "pattern",
        "trapunto",
        "connector",
        "remove_overlaps",
        "angle_lines",
        "visible",
        "locked",
    ] {
        assert!(params["properties"][key].is_object(), "set_params lacks {key}");
    }
    let types = &defs.iter().find(|d| d.name == "set_stitch_type").unwrap().input_schema["properties"]["type"]
        ["enum"];
    for t in ["stipple", "cross", "open_fill", "knockdown", "blanket", "open_zigzag"] {
        assert!(types.as_array().unwrap().contains(&json!(t)), "{t}");
    }
    // The tool list stays small: related operations share a tool (wave Z, D-66, added nine; defaults v6
    // added reduce_thread_stacks; canvas comments added list_comments, add_comment and resolve_comment).
    assert!(definitions(&ToolOptions { vision: true, files: true }).len() <= 48);
}

#[test]
fn guide_and_context_know_the_new_capabilities() {
    let g = instructions();
    for needle in [
        "shape_objects",
        "edit_groups",
        "edit_guides",
        "edit_palette",
        "custom_hoop",
        "stipple",
        "connector",
        "copies",
        "TOP",
    ] {
        assert!(g.contains(needle), "instructions miss {needle}");
    }
    let mut d = design(vec![rect("Leaf", 0.0, 0.0, 10.0, 10.0, 0)]);
    let leaf = d.objects[0].id;
    d.settings.custom_hoop = Some(kasnak_core::Hoop {
        shape: HoopShape::Oval,
        ..kasnak_core::Hoop::new("user-1", "Magnetic 5x7", 130.0, 180.0)
    });
    d.settings.hoop = Some("user-1".into());
    d.settings.defaults_version = 1;
    d.settings.start = Anchor::Centre;
    d.groups.push(Group {
        id: ObjectId::new_v4(),
        name: "Petals".into(),
        parent: None,
        members: vec![leaf],
        collapsed: false,
    });
    d.guides.push(kasnak_core::Guide { orientation: GuideOrientation::Vertical, position: 12.5 });
    let ctx = design_context(&d, &[]);
    for needle in [
        "Magnetic 5x7",
        "130 × 180 mm, oval",
        "update_defaults",
        "starts at hoop centre",
        "'Petals'",
        "vertical x=12.5",
        "\"group\":\"Petals\"",
    ] {
        assert!(ctx.contains(needle), "context misses {needle}: {ctx}");
    }
}

// ----- K2 parameters through set_params / set_stitch_type ----------------------------------

#[test]
fn k2_parameters_are_one_step_each() {
    let mut satin = rect("Border", -20.0, -3.0, 40.0, 6.0, 0);
    satin.stitch = StitchKind::Satin(SatinParams::default());
    let mut app = rect("Patch", 0.0, 0.0, 30.0, 30.0, 1);
    app.stitch = StitchKind::Applique(AppliqueParams::default());
    let fill = rect("Leaf", 0.0, 0.0, 30.0, 20.0, 2);
    let stem = line("Stem", &[(0.0, 0.0), (20.0, 5.0), (40.0, 0.0)]);
    let d = design(vec![satin, app, fill, stem]);
    let [satin, app, fill, stem] = [0, 1, 2, 3].map(|i| d.objects[i].id);

    let (e, out) = one_step(
        &d,
        "set_params",
        json!({"ids": [stem.to_string()], "params": {"style": "blanket", "tooth_length": 3, "passes": 2}}),
    );
    let StitchKind::Run(r) = obj(&e, stem).stitch else { panic!() };
    assert_eq!(r.style, RunStyle::Blanket { tooth_length: 3.0, spacing: 2.5, flip: false });
    assert_eq!(r.passes, 2);
    assert!(out.changes[0].contains("style plain → blanket"), "{:?}", out.changes);

    let (e, _) = one_step(
        &d,
        "set_params",
        json!({"ids": ["Border"], "params": {
            "auto_spacing": false, "pull_comp_sides": [0.1, 0.3], "push_comp": 0.25, "corner": "cap", "layers": 3,
            "along": true, "keep_long": true, "rough_edge": {}, "density_profile": [[0, 1], [1, 3]]
        }}),
    );
    let StitchKind::Satin(p) = obj(&e, satin).stitch else { panic!() };
    assert!(!p.auto_spacing && p.along && p.keep_long);
    assert_eq!(
        (p.pull_comp_sides, p.push_comp, p.corner, p.layers),
        (Some([0.1, 0.3]), Some(0.25), CornerStyle::Cap, 3)
    );
    assert_eq!(p.rough_edge, Some(kasnak_core::RoughEdge::default()));
    assert_eq!(p.density_profile.unwrap().stops.len(), 2);

    let (e, _) = one_step(
        &d,
        "set_params",
        json!({"ids": ["Leaf"], "params": {"random_offset": "40%", "rough_edge": {"amount": 2, "sides": "a"}, "density_profile": "light_middle"}}),
    );
    let StitchKind::Fill(p) = obj(&e, fill).stitch else { panic!() };
    assert_eq!(p.random_offset, 0.4);
    assert_eq!(p.rough_edge.unwrap().amount, 2.0);
    assert_eq!(p.density_profile.unwrap().stops.len(), 3);

    let (e, _) = one_step(
        &d,
        "set_params",
        json!({"ids": ["Patch"], "params": {"cover": "blanket", "cut_line": true}}),
    );
    let StitchKind::Applique(p) = obj(&e, app).stitch else { panic!() };
    assert_eq!((p.cover, p.cut_line), (AppliqueCover::Blanket, true));

    // Object keys and lock stitches on every object.
    let (e, out) = one_step(
        &d,
        "set_params",
        json!({"ids": ["Leaf"], "params": {
            "connector": "stop", "remove_overlaps": true, "angle_lines": [[0, 0, 30, 20], [0, 20, 30, 0]],
            "lock_style": "triangle", "tie_off_style": "run_back", "tie_off_count": 3, "name": "Big leaf"
        }}),
    );
    let o = obj(&e, fill);
    assert_eq!((o.connector, o.remove_overlaps, o.angle_lines.len()), (Connector::Stop, Some(true), 2));
    assert_eq!(
        (o.locks.style, o.locks.tie_off_style, o.locks.tie_off_count),
        (LockStyle::Triangle, Some(LockStyle::RunBack), Some(3))
    );
    assert_eq!(o.name, "Big leaf");
    assert!(out.changes[0].contains("connector auto → stop"), "{:?}", out.changes);
    // Angle lines only on closed fill / satin / contour shapes.
    let mut e = Engine::with_design(d.clone());
    let err = run(&mut e, "set_params", json!({"ids": ["Stem"], "params": {"angle_lines": [[0, 0, 1, 1]]}}))
        .unwrap_err();
    assert!(err.to_string().contains("angle lines work on"), "{err}");
    assert_eq!(e.design(), &d);
}

#[test]
fn angle_lines_follow_the_transform_and_clear() {
    let mut leaf = rect("Leaf", 0.0, 0.0, 20.0, 10.0, 0);
    leaf.transform = Affine::translate(50.0, 0.0);
    let d = design(vec![leaf]);
    let id = d.objects[0].id;
    let (e, _) =
        one_step(&d, "set_params", json!({"ids": ["Leaf"], "params": {"angle_lines": [[50, 0, 70, 10]]}}));
    assert_eq!(
        obj(&e, id).angle_lines,
        vec![[Point::new(0.0, 0.0), Point::new(20.0, 10.0)]],
        "stored in shape coordinates"
    );
    let shown = result(
        &run(&mut Engine::with_design(e.design().clone()), "get_object", json!({"id": "Leaf"})).unwrap(),
    );
    assert_eq!(shown["angle_lines"], json!([[50.0, 0.0, 70.0, 10.0]]), "shown in design mm");
    let (e2, out) =
        one_step(e.design(), "set_params", json!({"ids": ["Leaf"], "params": {"angle_lines": []}}));
    assert!(obj(&e2, id).angle_lines.is_empty());
    assert!(out.changes[0].contains("cleared"));
}

#[test]
fn locked_objects_unlock_and_show_all() {
    let mut a = rect("A", 0.0, 0.0, 10.0, 10.0, 0);
    a.locked = true;
    let mut b = rect("B", 20.0, 0.0, 10.0, 10.0, 0);
    b.visible = false;
    let d = design(vec![a, b]);
    let mut e = Engine::with_design(d.clone());
    let err = run(&mut e, "set_params", json!({"ids": ["A"], "params": {"spacing": 0.3}})).unwrap_err();
    assert!(err.to_string().contains("locked: false"), "{err}");
    let (e, _) =
        one_step(&d, "set_params", json!({"ids": ["all"], "params": {"locked": false, "visible": true}}));
    assert!(e.design().objects.iter().all(|o| o.visible && !o.locked));
    // "Show all" also reaches locked objects (it does not edit them), as in the app.
    let (e, _) = one_step(&d, "set_params", json!({"ids": ["all"], "params": {"visible": true}}));
    assert!(e.design().objects.iter().all(|o| o.visible));
    assert!(e.design().objects[0].locked, "still locked");
    let mut e = Engine::with_design(d.clone());
    assert!(
        run(&mut e, "set_params", json!({"ids": ["A"], "params": {"visible": false, "spacing": 0.3}}))
            .is_err()
    );
}

#[test]
fn new_stitch_kinds_presets_and_copied_settings() {
    let d = design(vec![rect("Area", 0.0, 0.0, 30.0, 30.0, 0), line("Line", &[(0.0, 40.0), (30.0, 40.0)])]);
    let (area, ln) = (d.objects[0].id, d.objects[1].id);
    for (t, check) in [
        ("stipple", (|k: &StitchKind| matches!(k, StitchKind::Stipple(_))) as fn(&StitchKind) -> bool),
        ("cross", |k| matches!(k, StitchKind::Cross(_))),
        ("open_fill", |k| matches!(k, StitchKind::OpenFill(p) if p.pattern == OpenPattern::Zigzag)),
        ("knockdown", |k| matches!(k, StitchKind::OpenFill(p) if p.pattern == OpenPattern::Grid)),
    ] {
        let (e, out) = one_step(&d, "set_stitch_type", json!({"ids": ["Area"], "type": t}));
        assert!(check(&obj(&e, area).stitch), "{t}: {:?}", obj(&e, area).stitch);
        assert!(out.changes[0].contains("fill →"), "{t}: {:?}", out.changes);
    }
    let (e, _) = one_step(
        &d,
        "set_stitch_type",
        json!({"ids": ["Line"], "type": "stem", "params": {"stem_width": 2}}),
    );
    assert!(matches!(
        obj(&e, ln).stitch,
        StitchKind::Run(RunParams { style: RunStyle::Stem { width: 2.0 }, .. })
    ));
    let (e, _) = one_step(&d, "set_stitch_type", json!({"ids": ["Line"], "type": "open_zigzag"}));
    let StitchKind::Satin(p) = obj(&e, ln).stitch else { panic!() };
    assert_eq!((p.spacing, p.auto_spacing), (2.0, false));
    let mut e = Engine::with_design(d.clone());
    let err = run(&mut e, "set_stitch_type", json!({"ids": ["Line"], "type": "stipple"})).unwrap_err();
    assert!(err.to_string().contains("closed shape"), "{err}");

    // "Paste stitch settings": the line cannot take fill settings and is skipped.
    let mut src = rect("Source", 50.0, 0.0, 10.0, 10.0, 0);
    src.stitch = StitchKind::Cross(kasnak_core::CrossParams { cell: 4.0, ..Default::default() });
    src.connector = Connector::Trim;
    src.remove_overlaps = Some(true);
    let mut d2 = d.clone();
    d2.objects.push(src);
    let (e, out) = one_step(&d2, "set_stitch_type", json!({"ids": ["Area", "Line"], "from": "Source"}));
    let o = obj(&e, area);
    assert!(matches!(o.stitch, StitchKind::Cross(p) if p.cell == 4.0));
    assert_eq!((o.connector, o.remove_overlaps), (Connector::Trim, Some(true)));
    assert!(result(&out)["skipped"][0].as_str().unwrap().contains("'Line'"));
    assert!(out.changes[0].contains("stitch settings of 'Source'"), "{:?}", out.changes);
}

// ----- shaping --------------------------------------------------------------------------------

fn two_overlapping() -> Design {
    // "Bottom" is sewn first, "Top" last (on top).
    design(vec![rect("Bottom", 0.0, 0.0, 20.0, 20.0, 0), rect("Top", 10.0, 10.0, 20.0, 20.0, 1)])
}

fn area(e: &Engine, id: ObjectId) -> f64 {
    let o = obj(e, id);
    let Shape::Path { path } = &o.shape else { panic!() };
    path.transform(&o.transform).flatten(0.05).iter().map(|p| p.signed_area()).sum::<f64>().abs()
}

#[test]
fn weld_intersect_and_combine_keep_the_top_object() {
    let d = two_overlapping();
    let (bottom, top) = (d.objects[0].id, d.objects[1].id);
    let (e, out) = one_step(&d, "shape_objects", json!({"op": "weld", "ids": ["Bottom", "Top"]}));
    assert_eq!(e.undo_label(), Some("Weld 2 shapes"));
    assert!(e.design().object(bottom).is_none());
    assert_eq!(obj(&e, top).thread, 1, "the top object keeps its settings");
    assert!((area(&e, top) - 700.0).abs() < 0.5, "{}", area(&e, top));
    assert_eq!(result(&out)["kept"].as_str().unwrap().len(), 8);

    let (e, _) = one_step(&d, "shape_objects", json!({"op": "intersect", "ids": ["Bottom", "Top"]}));
    assert!((area(&e, top) - 100.0).abs() < 0.5);
    let (e, _) = one_step(&d, "shape_objects", json!({"op": "combine", "ids": ["Bottom", "Top"]}));
    let Shape::Path { path } = &obj(&e, top).shape else { panic!() };
    assert_eq!(path.subpaths.len(), 2);
    assert_eq!(e.design().objects.len(), 1);

    // Not overlapping → a clear error, nothing applied.
    let far = design(vec![rect("A", 0.0, 0.0, 5.0, 5.0, 0), rect("B", 50.0, 50.0, 5.0, 5.0, 0)]);
    let mut e = Engine::with_design(far.clone());
    let err = run(&mut e, "shape_objects", json!({"op": "intersect", "ids": ["A", "B"]})).unwrap_err();
    assert!(err.to_string().contains("do not overlap"), "{err}");
    assert_eq!(e.design(), &far);
}

#[test]
fn subtract_both_ways_and_divide() {
    let d = two_overlapping();
    let (bottom, top) = (d.objects[0].id, d.objects[1].id);
    let (e, _) = one_step(&d, "shape_objects", json!({"op": "subtract", "ids": ["Bottom", "Top"]}));
    assert!((area(&e, bottom) - 300.0).abs() < 0.5 && (area(&e, top) - 400.0).abs() < 0.5);
    let (e, _) = one_step(&d, "shape_objects", json!({"op": "subtract_back", "ids": ["Bottom", "Top"]}));
    assert!((area(&e, bottom) - 400.0).abs() < 0.5 && (area(&e, top) - 300.0).abs() < 0.5);
    let (e, out) =
        one_step(&d, "shape_objects", json!({"op": "divide", "ids": ["Bottom", "Top"], "overlap": 0}));
    assert!((area(&e, bottom) - 300.0).abs() < 0.5, "{}", area(&e, bottom));
    assert!(out.changes[0].contains("adjoining"));
    // A transformed object gets its result in its own frame.
    let mut moved = two_overlapping();
    let bottom = moved.objects[0].id;
    moved.objects[0].transform = Affine::translate(5.0, 0.0).then(&Affine::scale(1.0, 1.0));
    let (e, _) = one_step(&moved, "shape_objects", json!({"op": "subtract", "ids": ["Bottom", "Top"]}));
    assert_eq!(obj(&e, bottom).transform, moved.objects[0].transform);
    assert!((area(&e, bottom) - 250.0).abs() < 0.5, "{}", area(&e, bottom));
}

#[test]
fn break_apart_holes_close_simplify() {
    // Two islands in one object, inside a group.
    let mut two = rect("Two", 0.0, 0.0, 10.0, 10.0, 0);
    let Shape::Path { path } = &mut two.shape else { panic!() };
    path.subpaths.extend(Path::rect(20.0, 0.0, 10.0, 10.0).subpaths);
    let gid = ObjectId::new_v4();
    let mut d = design(vec![two]);
    d.groups.push(Group {
        id: gid,
        name: "G".into(),
        parent: None,
        members: vec![d.objects[0].id],
        collapsed: false,
    });
    let (e, out) = one_step(&d, "shape_objects", json!({"op": "break_apart", "ids": ["Two"]}));
    assert_eq!(e.design().objects.len(), 2);
    assert_eq!(e.design().groups[0].members.len(), 2, "the piece joins the group");
    assert_eq!(e.design().objects[1].name, "Two 2");
    assert_eq!(result(&out)["added"].as_array().unwrap().len(), 1);

    // A shape with a hole: remove it, or fill it as a new object.
    let mut ring = rect("Frame", 0.0, 0.0, 30.0, 30.0, 0);
    let Shape::Path { path } = &mut ring.shape else { panic!() };
    let mut hole = Path::rect(10.0, 10.0, 10.0, 10.0).subpaths.remove(0);
    hole.nodes.reverse();
    path.subpaths.push(hole);
    let d = design(vec![ring]);
    let frame = d.objects[0].id;
    let (e, _) = one_step(&d, "shape_objects", json!({"op": "remove_holes", "ids": ["Frame"]}));
    let Shape::Path { path } = &obj(&e, frame).shape else { panic!() };
    assert_eq!(path.subpaths.len(), 1);
    let (e, _) =
        one_step(&d, "shape_objects", json!({"op": "fill_holes", "ids": ["Frame"], "color": "#ff0000"}));
    assert_eq!(e.design().objects.len(), 2);
    assert_eq!(e.design().objects[1].name, "Hole fill");
    assert_eq!(e.design().palette[e.design().objects[1].thread].color.to_hex(), "#ff0000");
    let (e, _) = one_step(&d, "shape_objects", json!({"op": "fill_holes", "ids": ["Frame"], "overlap": 0.5}));
    assert!((area(&e, e.design().objects[1].id) - 100.0).abs() > 10.0, "grown by the overlap");

    // Close an open line (a satin line keeps its border look) and simplify a dense outline.
    let mut open = line("Open", &[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0)]);
    open.stitch = StitchKind::Satin(SatinParams::default());
    let pts: Vec<Point> = (0..400)
        .map(|i| {
            let a = i as f64 / 400.0 * std::f64::consts::TAU;
            Point::new(20.0 * a.cos(), 20.0 * a.sin())
        })
        .collect();
    let dense = Object::new(
        Shape::Path { path: Path::polyline(&pts, true) },
        StitchKind::Fill(FillParams::default()),
        0,
    )
    .with_name("Dense");
    let d = design(vec![open, dense]);
    let (e, _) = one_step(&d, "shape_objects", json!({"op": "close_path", "ids": ["Open"], "smooth": true}));
    let o = obj(&e, d.objects[0].id);
    assert!(matches!(&o.shape, Shape::Path { path } if path.is_closed()));
    assert!(matches!(o.stitch, StitchKind::Satin(p) if p.centre_line));
    let (e, out) =
        one_step(&d, "shape_objects", json!({"op": "simplify", "ids": ["Dense"], "tolerance": 0.2}));
    let Shape::Path { path } = &obj(&e, d.objects[1].id).shape else { panic!() };
    assert!(path.subpaths[0].nodes.len() < 40, "{}", path.subpaths[0].nodes.len());
    assert!(e.undo_label().unwrap().contains("→"), "{:?}", out.changes);
}

#[test]
fn outline_knife_and_knockdown() {
    let d = two_overlapping();
    for (style, check) in [
        (
            "run",
            (|k: &StitchKind| matches!(k, StitchKind::Run(p) if p.repeats == 1)) as fn(&StitchKind) -> bool,
        ),
        ("bean", |k| matches!(k, StitchKind::Run(p) if p.repeats == 3)),
        ("satin", |k| matches!(k, StitchKind::Satin(p) if p.centre_line && p.width == 3.0)),
        ("ring", |k| matches!(k, StitchKind::Fill(_))),
    ] {
        let (e, out) = one_step(
            &d,
            "shape_objects",
            json!({"op": "outline", "ids": ["Bottom", "Top"], "style": style, "distance": 2, "width": 3}),
        );
        let id = id_of(&e, result(&out)["id"].as_str().unwrap());
        assert_eq!(e.design().object_index(id), Some(2), "{style}: sewn after the objects");
        assert!(check(&obj(&e, id).stitch), "{style}");
        let b = object_bounds(&obj(&e, id));
        assert!(b.min.x < -1.9 && b.max.x > 31.9, "{style}: 2 mm around: {b:?}");
        assert_ne!(obj(&e, id).thread, 1, "{style}: a contrasting thread");
    }

    let (e, out) =
        one_step(&d, "shape_objects", json!({"op": "knife", "ids": ["Bottom"], "line": [[5, -5], [5, 25]]}));
    assert_eq!(e.design().objects.len(), 3);
    assert_eq!(e.design().objects[0].name, "Bottom 1");
    assert_eq!(e.design().objects[1].name, "Bottom 2");
    assert_eq!(e.design().objects[2].name, "Top", "the pieces keep the place in the sewing order");
    assert!(out.changes[0].contains("cut into 2 pieces"));
    // Without ids every crossed object is cut.
    let (e, _) = one_step(&d, "shape_objects", json!({"op": "knife", "line": [-5, 15, 35, 15]}));
    assert_eq!(e.design().objects.len(), 4);

    let (e, out) = one_step(&d, "shape_objects", json!({"op": "knockdown"}));
    let k = &e.design().objects[0];
    assert!(matches!(&k.stitch, StitchKind::OpenFill(p) if p.pattern == OpenPattern::Grid), "sewn first");
    let b = object_bounds(k);
    assert!(b.min.x < -1.9 && b.max.y > 31.9, "{b:?}");
    assert!(out.changes[0].contains("knockdown"));
    // The knockdown thread is the palette thread closest to the fabric colour.
    let (e, _) = one_step(&d, "shape_objects", json!({"op": "knockdown", "fabric_color": "#000000"}));
    let p = &e.design().palette;
    let darkest = (0..p.len())
        .min_by_key(|i| p[*i].color.r as u32 + p[*i].color.g as u32 + p[*i].color.b as u32)
        .unwrap();
    assert_eq!(e.design().objects[0].thread, darkest);
}

#[test]
fn shaping_skips_and_explains() {
    let mut d = two_overlapping();
    d.objects[1].locked = true;
    d.objects.push(line("Line", &[(0.0, 0.0), (5.0, 5.0)]));
    let mut e = Engine::with_design(d.clone());
    let err =
        run(&mut e, "shape_objects", json!({"op": "weld", "ids": ["Bottom", "Top", "Line"]})).unwrap_err();
    let msg = err.to_string();
    assert!(msg.contains("'Top' is locked") && msg.contains("open line"), "{msg}");
    for args in [
        json!({"op": "explode", "ids": ["Bottom"]}),
        json!({}),
        json!({"op": "knife", "line": [[0, 0]]}),
        json!({"op": "knife", "ids": ["Bottom"], "line": [[50, 50], [60, 60]]}),
        json!({"op": "outline", "ids": ["Bottom"], "style": "zigzag"}),
        json!({"op": "remove_holes", "ids": ["Bottom"]}),
        json!({"op": "break_apart", "ids": ["Bottom"]}),
    ] {
        let err = run(&mut e, "shape_objects", args.clone()).expect_err(&format!("{args}"));
        assert!(matches!(err, Error::Invalid(_)));
    }
    assert_eq!(e.design(), &d);
    assert!(!e.can_undo());
}

// ----- groups, guides, palette ----------------------------------------------------------------

#[test]
fn groups_group_nest_rename_hide_lock_ungroup() {
    let d = design(vec![
        rect("A", 0.0, 0.0, 5.0, 5.0, 0),
        rect("B", 10.0, 0.0, 5.0, 5.0, 0),
        rect("C", 20.0, 0.0, 5.0, 5.0, 0),
    ]);
    let ids: Vec<ObjectId> = d.objects.iter().map(|o| o.id).collect();
    let (e, out) =
        one_step(&d, "edit_groups", json!({"op": "group", "ids": ["A", "B", "C"], "name": "Flowers"}));
    assert_eq!(e.undo_label(), Some("Group 'Flowers' (3 items)"));
    let g = &e.design().groups[0];
    assert_eq!((g.name.as_str(), g.members.clone()), ("Flowers", ids.clone()));
    assert_eq!(e.design().objects, d.objects, "groups never change the sewing order");
    assert_eq!(result(&out)["group"].as_str().unwrap().len(), 8);

    // A sub-group inside the group that already holds them.
    let grouped = e.design().clone();
    let (e, _) = one_step(&grouped, "edit_groups", json!({"op": "group", "ids": ["A", "B"]}));
    let inner = e.design().groups.iter().find(|g| g.name == "Group 1").unwrap();
    assert_eq!(inner.parent, Some(grouped.groups[0].id));
    assert_eq!(inner.members, ids[..2].to_vec());
    let nested = e.design().clone();
    // Ungroup the inner group: its objects go back to the outer group.
    let (e, _) = one_step(&nested, "edit_groups", json!({"op": "ungroup", "group": "Group 1"}));
    assert_eq!(e.design().groups.len(), 1);
    assert_eq!(e.design().groups[0].members.len(), 3);

    let (e, _) =
        one_step(&grouped, "edit_groups", json!({"op": "rename", "group": "flowers", "name": "Roses"}));
    assert_eq!(e.design().groups[0].name, "Roses");
    let (e, out) = one_step(&grouped, "edit_groups", json!({"op": "hide", "group": "Flowers"}));
    assert!(e.design().objects.iter().all(|o| !o.visible));
    assert!(out.changes[0].contains("Hide group 'Flowers'"));
    let (e, _) = one_step(&grouped, "edit_groups", json!({"op": "lock", "ids": ["B"]}));
    assert!(e.design().objects.iter().all(|o| o.locked), "the group of the given objects");
    let (e, _) = one_step(&grouped, "edit_groups", json!({"op": "collapse", "group": "Flowers"}));
    assert!(e.design().groups[0].collapsed);
    let (e, _) = one_step(&grouped, "edit_groups", json!({"op": "ungroup", "ids": ["A"]}));
    assert!(e.design().groups.is_empty());

    let list = result(&run(&mut Engine::with_design(grouped.clone()), "list_objects", json!({})).unwrap());
    assert_eq!(list["groups"][0]["name"], "Flowers");
    assert_eq!(list["objects"][0]["group"], "Flowers");

    let mut e = Engine::with_design(grouped.clone());
    for args in [
        json!({"op": "group", "ids": ["A", "B", "C"]}),
        json!({"op": "rename", "group": "Nope", "name": "X"}),
        json!({"op": "rename", "group": "Flowers"}),
        json!({"op": "dance"}),
    ] {
        assert!(run(&mut e, "edit_groups", args.clone()).is_err(), "{args}");
    }
    assert_eq!(e.design(), &grouped);
}

#[test]
fn guides_add_move_remove_clear_centre() {
    let d = design(vec![]);
    let (e, _) =
        one_step(&d, "edit_guides", json!({"op": "add", "orientation": "vertical", "position": 12.5}));
    assert_eq!(e.design().guides[0].orientation, GuideOrientation::Vertical);
    assert_eq!(e.undo_label(), Some("Add vertical guide x = 12.5 mm"));
    let (e, _) = one_step(&d, "edit_guides", json!({"op": "centre"}));
    assert_eq!(e.design().guides.len(), 2);
    let with = e.design().clone();
    let (e, _) = one_step(
        &with,
        "edit_guides",
        json!({"op": "move", "orientation": "horizontal", "position": 0.4, "to": -20}),
    );
    assert!(e.design().guides.iter().any(|g| g.position == -20.0));
    let (e, _) =
        one_step(&with, "edit_guides", json!({"op": "remove", "orientation": "vertical", "position": 0}));
    assert_eq!(e.design().guides.len(), 1);
    let (e, _) = one_step(&with, "edit_guides", json!({"op": "clear"}));
    assert!(e.design().guides.is_empty());
    let mut e = Engine::with_design(with.clone());
    assert!(
        run(&mut e, "edit_guides", json!({"op": "remove", "orientation": "vertical", "position": 50}))
            .is_err()
    );
    assert!(
        run(&mut e, "edit_guides", json!({"op": "add", "orientation": "diagonal", "position": 1})).is_err()
    );
    assert_eq!(e.design(), &with);
}

#[test]
fn palette_remove_unused_update_add() {
    let d = design(vec![rect("A", 0.0, 0.0, 5.0, 5.0, 3), rect("B", 10.0, 0.0, 5.0, 5.0, 7)]);
    let (e, out) = one_step(&d, "edit_palette", json!({"op": "remove_unused"}));
    assert_eq!(e.design().palette.len(), 2);
    assert_eq!(e.design().palette[e.design().objects[0].thread], d.palette[3], "objects remapped");
    assert_eq!(e.design().palette[e.design().objects[1].thread], d.palette[7]);
    assert!(out.changes[0].starts_with("Removed 8 unused threads"));
    let (e, _) = one_step(
        &d,
        "edit_palette",
        json!({"op": "update", "palette_index": 3, "color": "#123456", "name": "Navy"}),
    );
    assert_eq!(
        (e.design().palette[3].name.as_str(), e.design().palette[3].color.to_hex()),
        ("Navy", "#123456".to_string())
    );
    let (e, _) = one_step(&d, "edit_palette", json!({"op": "add", "color": "#abcdef", "name": "Sky"}));
    assert_eq!(e.design().palette.len(), d.palette.len() + 1);
}

// ----- sewing order, transform, shapes --------------------------------------------------------

#[test]
fn reorder_moves_blocks_and_click_order() {
    let d = design(vec![
        rect("A", 0.0, 0.0, 5.0, 5.0, 0),
        rect("B", 0.0, 0.0, 5.0, 5.0, 1),
        rect("C", 0.0, 0.0, 5.0, 5.0, 1),
        rect("D", 0.0, 0.0, 5.0, 5.0, 2),
    ]);
    let names = |e: &Engine| e.design().objects.iter().map(|o| o.name.clone()).collect::<Vec<_>>().join("");
    let (e, _) = one_step(&d, "reorder", json!({"move": "forward", "ids": ["A"]}));
    assert_eq!(names(&e), "BACD");
    assert_eq!(e.undo_label(), Some("Sew 1 object one step later"));
    let (e, _) = one_step(&d, "reorder", json!({"move": "backward", "ids": ["D"]}));
    assert_eq!(names(&e), "ABDC");
    let (e, _) = one_step(&d, "reorder", json!({"move": "end", "ids": ["A", "B"]}));
    assert_eq!(names(&e), "CDAB");
    let (e, _) = one_step(&d, "reorder", json!({"move": "start", "ids": ["C"], "blocks": true}));
    assert_eq!(names(&e), "BCAD", "the whole colour block B C moves");
    let (e, _) = one_step(&d, "reorder", json!({"order": ["D", "B"]}));
    assert_eq!(names(&e), "ADBC", "click order starts where the earliest of them was");
    let out =
        run(&mut Engine::with_design(d.clone()), "reorder", json!({"move": "start", "ids": ["A"]})).unwrap();
    assert!(out.command.is_none(), "already first: nothing applied");
}

#[test]
fn transform_copies_match_mirror_line_and_center() {
    let mut d = design(vec![rect("A", 0.0, 0.0, 10.0, 10.0, 0), rect("B", 20.0, 0.0, 20.0, 5.0, 1)]);
    let (a, b) = (d.objects[0].id, d.objects[1].id);
    d.groups.push(Group {
        id: ObjectId::new_v4(),
        name: "G".into(),
        parent: None,
        members: vec![a],
        collapsed: false,
    });

    // Duplicate (default 3 mm offset) and step and repeat; groups are copied.
    let (e, out) = one_step(&d, "transform", json!({"ids": ["A"], "copies": 1}));
    assert_eq!(e.design().objects.len(), 3);
    let copy = &e.design().objects[1];
    assert_eq!(copy.name, "A");
    assert!((object_bounds(copy).min.x - 3.0).abs() < 1e-9);
    assert_eq!(e.design().groups.len(), 2, "the copy gets its own copy of the group");
    assert!(out.changes[0].starts_with("Duplicated 'A'"));
    let (e, out) = one_step(&d, "transform", json!({"ids": ["A"], "copies": 3, "dx": 12}));
    assert_eq!(e.design().objects.len(), 5);
    assert!(
        (object_bounds(&e.design().objects[3]).min.x - 36.0).abs() < 1e-9,
        "the 3rd copy moved 3 × 12 mm"
    );
    assert_eq!(result(&out)["copies"].as_array().unwrap().len(), 3);
    assert_eq!(e.undo_label(), Some("Step and repeat: 3 copies of 'A' (each moved by (12, 0) mm)"));

    // Make the same size as the reference (the last id).
    let (e, _) = one_step(&d, "transform", json!({"ids": ["A", "B"], "match": "size"}));
    let ba = object_bounds(&obj(&e, a));
    assert!((ba.width() - 20.0).abs() < 1e-9 && (ba.height() - 5.0).abs() < 1e-9, "{ba:?}");
    assert_eq!(e.undo_label(), Some("Make same size"));
    assert_eq!(obj(&e, b), d.objects[1]);

    // Mirror across a vertical line at x = 50.
    let (e, _) = one_step(&d, "transform", json!({"ids": ["A"], "mirror_line": [50, 0, 50, 10]}));
    let m = object_bounds(&obj(&e, a));
    assert!((m.min.x - 90.0).abs() < 1e-9 && (m.max.x - 100.0).abs() < 1e-9, "{m:?}");

    // Rotate to fit: 90° about the group centre, then centred in the hoop.
    let (e, _) = one_step(
        &d,
        "transform",
        json!({"ids": ["all"], "rotate_deg": 90, "pivot": "group", "center": true}),
    );
    let all = e.design().objects.iter().fold(kasnak_core::Rect::EMPTY, |r, o| r.union(&object_bounds(o)));
    assert!(all.center().x.abs() < 1e-9 && all.center().y.abs() < 1e-9, "{all:?}");
    assert!((all.width() - 10.0).abs() < 1e-6 && (all.height() - 40.0).abs() < 1e-6, "{all:?}");

    let mut e = Engine::with_design(d.clone());
    assert!(run(&mut e, "transform", json!({"ids": ["A"], "copies": 0})).is_err());
    assert!(run(&mut e, "transform", json!({"ids": ["A"], "copies": 2, "center": true})).is_err());
    assert!(run(&mut e, "transform", json!({"ids": ["A"], "match": "depth"})).is_err());
    assert!(run(&mut e, "transform", json!({"ids": ["A"], "mirror_line": [1, 1, 1, 1]})).is_err());
    assert_eq!(e.design(), &d);
}

#[test]
fn rounded_rectangles_and_rings() {
    let d = design(vec![]);
    let (e, _) =
        one_step(&d, "add_shape", json!({"shape": "rect", "width": 40, "height": 20, "corner_radius": 5}));
    let o = &e.design().objects[0];
    let Shape::Path { path } = &o.shape else { panic!() };
    assert_eq!(path.subpaths[0].nodes.len(), 8);
    let b = object_bounds(o);
    assert!((b.width() - 40.0).abs() < 1e-9 && (b.height() - 20.0).abs() < 1e-9);
    let (e, out) =
        one_step(&d, "add_shape", json!({"shape": "ring", "width": 50, "band": 6, "color": "#00ff00"}));
    let o = &e.design().objects[0];
    let Shape::Column { rail_a, rail_b, rungs } = &o.shape else { panic!("{:?}", o.shape) };
    assert!(rail_a.is_closed() && rail_b.is_closed());
    assert_eq!(rungs.len(), 8);
    assert!((rail_b.bounds().width() - 38.0).abs() < 1e-9);
    assert!(matches!(o.stitch, StitchKind::Satin(_)));
    assert!(out.changes.iter().any(|c| c.contains("band 6 mm")));
    assert!(run(&mut Engine::new(), "add_shape", json!({"shape": "ring", "stitch": "fill"})).is_err());
}

#[test]
fn select_same_thread_stitch_size() {
    let mut d = design(vec![
        rect("A", 0.0, 0.0, 10.0, 10.0, 1),
        rect("B", 20.0, 0.0, 11.0, 10.5, 1),
        rect("C", 40.0, 0.0, 30.0, 10.0, 2),
        line("L", &[(0.0, 0.0), (10.0, 0.0)]),
    ]);
    d.objects[1].locked = true;
    let mut e = Engine::with_design(d.clone());
    let same = |e: &mut Engine, args: Value| {
        let v = result(&run(e, "list_objects", args).unwrap());
        v["objects"]
            .as_array()
            .unwrap()
            .iter()
            .map(|o| o["name"].as_str().unwrap().to_string())
            .collect::<Vec<_>>()
    };
    assert_eq!(same(&mut e, json!({"same": "thread", "like": ["A"]})), ["A"], "locked B is not selectable");
    d.objects[1].locked = false;
    let mut e = Engine::with_design(d.clone());
    assert_eq!(same(&mut e, json!({"same": "thread", "like": ["A"]})), ["A", "B"]);
    assert_eq!(same(&mut e, json!({"same": "stitch", "like": ["A"]})), ["A", "B", "C"]);
    assert_eq!(same(&mut e, json!({"same": "size", "like": ["A"]})), ["A", "B"]);
    let v =
        result(&call(&mut e, &[d.objects[3].id], "list_objects", &json!({"same": "stitch"}), &OPTS).unwrap());
    assert_eq!(v["count"], 1, "the selection is the default reference");
    assert!(run(&mut e, "list_objects", json!({"same": "mood", "like": ["A"]})).is_err());
}

// ----- design settings ------------------------------------------------------------------------

#[test]
fn custom_hoops_survive_machine_changes() {
    let d = design(vec![rect("A", 0.0, 0.0, 10.0, 10.0, 0)]);
    let (e, out) = one_step(
        &d,
        "set_design_settings",
        json!({"custom_hoop": {"name": "Magnetic 5x7", "width": 130, "height": 180, "shape": "oval"}}),
    );
    let s = &e.design().settings;
    let hoop = s.custom_hoop.clone().unwrap();
    assert!(hoop.id.starts_with("user-"));
    assert_eq!((hoop.shape, s.hoop.as_deref()), (HoopShape::Oval, Some(hoop.id.as_str())));
    assert!(out.changes[0].contains("Magnetic 5x7 (130 × 180 mm, oval)"), "{:?}", out.changes);
    let with = e.design().clone();

    // Another machine: the custom hoop stays selected.
    let machines = kasnak_engine::Engine::machines();
    let other = machines.iter().find(|m| m.id != with.settings.machine).unwrap().id.clone();
    let (e, _) = one_step(&with, "set_design_settings", json!({"machine": other}));
    assert_eq!(e.design().settings.hoop.as_deref(), Some(hoop.id.as_str()));
    // A machine hoop, then back to the custom hoop by its name.
    let m = machines.iter().find(|m| m.id == with.settings.machine && !m.hoops.is_empty());
    if let Some(m) = m {
        let (e, _) = one_step(&with, "set_design_settings", json!({"hoop": m.hoops[0].id}));
        assert_eq!(e.design().settings.hoop.as_deref(), Some(m.hoops[0].id.as_str()));
        assert!(e.design().settings.custom_hoop.is_some(), "the copy stays in the design");
        let (e2, _) = one_step(e.design(), "set_design_settings", json!({"hoop": "magnetic 5x7"}));
        assert_eq!(e2.design().settings.hoop.as_deref(), Some(hoop.id.as_str()));
    }
    let cat = result(
        &run(&mut Engine::with_design(with.clone()), "list_catalog", json!({"kind": "machines"})).unwrap(),
    );
    assert_eq!(cat["current"]["custom_hoop"]["name"], "Magnetic 5x7");
    assert!(design_context(&with, &[]).contains("Magnetic 5x7"));
    let (e, _) = one_step(&with, "set_design_settings", json!({"custom_hoop": null}));
    assert!(e.design().settings.custom_hoop.is_none() && e.design().settings.hoop.is_none());
    let mut e = Engine::with_design(with.clone());
    assert!(run(&mut e, "set_design_settings", json!({"custom_hoop": {"width": 5, "height": 100}})).is_err());
    assert!(
        run(
            &mut e,
            "set_design_settings",
            json!({"custom_hoop": {"width": 100, "height": 100, "shape": "star"}})
        )
        .is_err()
    );
    assert_eq!(e.design(), &with);
}

#[test]
fn custom_fabric_start_end_travel_and_defaults() {
    let mut d = design(vec![rect("A", 0.0, 0.0, 10.0, 10.0, 0)]);
    d.settings.defaults_version = 1;
    let (e, out) = one_step(
        &d,
        "set_design_settings",
        json!({"custom_fabric": {"name": "Thick towel", "based_on": "towel", "spacing_factor": 2, "underlay": "strong"}}),
    );
    let s = &e.design().settings;
    let f = s.custom_fabric.clone().unwrap();
    assert_eq!((s.fabric.as_str(), f.name.as_str(), f.spacing_factor), (f.id.as_str(), "Thick towel", 1.6));
    assert!(result(&out)["notes"][0].as_str().unwrap().contains("spacing_factor"));
    let cat = result(
        &run(&mut Engine::with_design(e.design().clone()), "list_catalog", json!({"kind": "fabrics"}))
            .unwrap(),
    );
    assert_eq!(cat["current_custom"], "Thick towel");

    let (e, out) = one_step(
        &d,
        "set_design_settings",
        json!({"start": "centre", "end": "10,-5", "travel_length": 3.5, "update_defaults": true, "author": "Ekrem"}),
    );
    let s = &e.design().settings;
    assert_eq!(s.start, Anchor::Centre);
    assert_eq!(s.end, Anchor::Point { at: Point::new(10.0, -5.0) });
    assert_eq!((s.travel_length, s.defaults_version), (3.5, DEFAULTS_VERSION));
    assert_eq!(e.design().meta.author, "Ekrem");
    assert!(out.changes.iter().any(|c| c.contains("Stitch defaults updated v1 → v")), "{:?}", out.changes);
    assert_eq!(e.undo_label(), Some("Update to current defaults (+4 more settings)"));
    let mut e = Engine::with_design(d.clone());
    assert!(run(&mut e, "set_design_settings", json!({"start": "somewhere"})).is_err());
    assert!(run(&mut e, "set_design_settings", json!({"fabric": "silk-of-dreams"})).is_err());
    assert_eq!(e.design(), &d);
}

#[test]
fn update_defaults_moves_untouched_values_and_keeps_edited_ones() {
    // D-53: a v1 design — one satin still at the v1 values, one the user edited.
    let v1_satin = SatinParams { auto_spacing: false, push_comp: Some(0.0), ..SatinParams::default() };
    let v1_locks = kasnak_core::LockSettings {
        style: LockStyle::BackAndForth,
        length: 0.7,
        count: 3,
        tie_off_style: None,
        tie_off_length: None,
        tie_off_count: None,
        ..Default::default()
    };
    let mut untouched = rect("Untouched", 0.0, 0.0, 5.0, 20.0, 0);
    untouched.stitch = StitchKind::Satin(v1_satin.clone());
    untouched.locks = v1_locks.clone();
    let mut edited = rect("Edited", 10.0, 0.0, 5.0, 20.0, 0);
    edited.stitch = StitchKind::Satin(SatinParams { spacing: 0.3, push_comp: Some(0.1), ..v1_satin });
    edited.locks = kasnak_core::LockSettings { count: 4, ..v1_locks };
    let mut d = design(vec![untouched, edited.clone()]);
    d.settings.defaults_version = 1;
    let (u, ed) = (d.objects[0].id, d.objects[1].id);

    let (e, out) = one_step(&d, "set_design_settings", json!({"update_defaults": true}));
    assert_eq!(e.undo_label(), Some("Update to current defaults"));
    assert_eq!(e.design().settings.defaults_version, DEFAULTS_VERSION);
    let StitchKind::Satin(p) = obj(&e, u).stitch else { panic!() };
    assert!(p.auto_spacing && p.push_comp.is_none(), "untouched values move to the new defaults");
    assert_eq!(obj(&e, u).locks.style, LockStyle::RunBack);
    assert_eq!(obj(&e, ed), edited, "edited values are kept");
    assert!(out.changes[0].contains("1 object with untouched values"), "{:?}", out.changes);
    // The same result as the core command the UI applies.
    let mut via_core = d.clone();
    for c in d.defaults_upgrade_commands() {
        kasnak_engine::apply_command(&mut via_core, c).unwrap();
    }
    assert_eq!(e.design(), &via_core);
    // Already current: nothing applied, a note.
    let out = run(
        &mut Engine::with_design(via_core.clone()),
        "set_design_settings",
        json!({"update_defaults": true}),
    )
    .unwrap();
    assert!(out.command.is_none() && result(&out)["notes"][0].as_str().unwrap().contains("already"));
}

#[test]
fn new_design_clears_groups_and_guides_in_one_step() {
    let mut d = design(vec![rect("A", 0.0, 0.0, 10.0, 10.0, 0)]);
    let a = d.objects[0].id;
    d.groups.push(Group {
        id: ObjectId::new_v4(),
        name: "G".into(),
        parent: None,
        members: vec![a],
        collapsed: false,
    });
    d.guides.push(kasnak_core::Guide { orientation: GuideOrientation::Horizontal, position: 3.0 });
    let (e, _) = one_step(&d, "new_design", json!({}));
    assert!(e.design().groups.is_empty() && e.design().guides.is_empty());
    let raw = json!({"type": "set_groups", "groups": []});
    let (e, out) = one_step(&d, "apply_command", json!({"command": raw}));
    assert!(e.design().groups.is_empty());
    assert!(out.changes[0].contains("groups changed"));
}

#[test]
fn every_new_call_replays_inside_one_batch() {
    // The assistant replays all calls of a turn as one batch on the user's design.
    let d = two_overlapping();
    let (bottom, top) = (d.objects[0].id, d.objects[1].id);
    let mut e = Engine::with_design(d.clone());
    let mut commands: Vec<Command> = Vec::new();
    for (name, args) in [
        ("edit_groups", json!({"op": "group", "ids": ["Bottom", "Top"]})),
        ("shape_objects", json!({"op": "outline", "ids": ["Bottom", "Top"]})),
        ("transform", json!({"ids": ["Top"], "copies": 2, "dx": 40})),
        ("edit_guides", json!({"op": "centre"})),
        ("reorder", json!({"move": "end", "ids": ["Bottom"]})),
        ("set_design_settings", json!({"custom_hoop": {"width": 100, "height": 100}})),
        ("shape_objects", json!({"op": "weld", "ids": [bottom.to_string(), top.to_string()]})),
        ("edit_palette", json!({"op": "remove_unused"})),
    ] {
        let out = run(&mut e, name, args.clone()).unwrap_or_else(|err| panic!("{name} {args}: {err}"));
        commands.extend(out.command);
    }
    let mut replay = d.clone();
    kasnak_engine::apply_command(&mut replay, Command::Batch { commands, label: "AI".into() }).unwrap();
    assert_eq!(&replay, e.design());
}
