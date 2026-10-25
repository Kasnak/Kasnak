//! Waves K4 / K5 (D-54…D-61): lettering effects, roster, text to objects, font facts, hoopings,
//! basting, guides, linked copies, branching / redwork, styles, pins, split, appliqué batching
//! and fabric, motifs, fill options and lace — schemas, value round trips, and end-to-end calls
//! on the engine (exactly one undo step, its label, and the returned command replaying exactly).

use kasnak_core::{
    AppliqueParams, Design, FillParams, Hoop, LinkKind, Object, OpenPattern, Path, Point, Rgb, RunParams,
    Shape, StitchKind, TextSpec, Thread,
};
use kasnak_engine::Engine;
use kasnak_tools::{ToolDef, ToolOptions, ToolOutput, call, definitions, design_context, instructions};
use serde_json::{Value, json};

const OPTS: ToolOptions = ToolOptions { vision: true, files: false };

fn rect(name: &str, x: f64, y: f64, w: f64, h: f64, thread: usize) -> Object {
    Object::new(Shape::Path { path: Path::rect(x, y, w, h) }, StitchKind::Fill(FillParams::default()), thread)
        .with_name(name)
}

fn line(name: &str, a: Point, b: Point) -> Object {
    Object::new(
        Shape::Path { path: Path::polyline(&[a, b], false) },
        StitchKind::Run(RunParams::default()),
        0,
    )
    .with_name(name)
}

fn text(name: &str, s: &str) -> Object {
    let spec = TextSpec { text: s.into(), height_mm: 12.0, ..Default::default() };
    Object::new(Shape::Text(spec), StitchKind::Satin(Default::default()), 0).with_name(name)
}

fn design(objects: Vec<Object>) -> Design {
    let mut d = Design::new();
    d.palette = vec![
        Thread::new(Rgb::from_hex("#c8102e").unwrap(), "Red"),
        Thread::new(Rgb::from_hex("#0047ab").unwrap(), "Blue"),
        Thread::new(Rgb::from_hex("#ffcd00").unwrap(), "Yellow"),
    ];
    d.objects = objects;
    d
}

fn run(e: &mut Engine, name: &str, args: Value) -> kasnak_core::Result<ToolOutput> {
    call(e, &[], name, &args, &OPTS)
}

fn result(out: &ToolOutput) -> Value {
    serde_json::from_str(&out.text).expect("tool text is JSON")
}

/// One apply, exact replay, one undo restores, nothing more to undo, label = command label.
fn one_step(d: &Design, name: &str, args: Value) -> (Engine, ToolOutput) {
    let mut e = Engine::with_design(d.clone());
    let rev = e.revision();
    let out = run(&mut e, name, args.clone()).unwrap_or_else(|err| panic!("{name} {args}: {err}"));
    let cmd = out.command.clone().unwrap_or_else(|| panic!("{name} {args}: no command"));
    assert_eq!(e.revision(), rev + 1, "{name}: exactly one apply");
    assert!(!out.changes.is_empty(), "{name}: change lines");
    assert_eq!(e.undo_label().map(str::to_string), Some(cmd.label()), "{name}: undo label");
    let mut replay = d.clone();
    kasnak_engine::apply_command(&mut replay, cmd).unwrap();
    assert_eq!(&replay, e.design(), "{name}: returned command reproduces the change");
    assert!(e.undo());
    assert_eq!(e.design(), d, "{name}: one undo restores the design");
    assert!(!e.can_undo(), "{name}: only one undo step");
    assert!(e.redo());
    (e, out)
}

/// The call fails and changes nothing.
fn refused(d: &Design, name: &str, args: Value) -> String {
    let mut e = Engine::with_design(d.clone());
    let err = run(&mut e, name, args.clone()).err().unwrap_or_else(|| panic!("{name} {args} should fail"));
    assert_eq!(e.design(), d, "{name}: nothing applied on error");
    assert!(!e.can_undo());
    err.to_string()
}

fn obj(e: &Engine, name: &str) -> Object {
    e.design().objects.iter().find(|o| o.name == name).cloned().unwrap_or_else(|| panic!("no {name}"))
}

// ----- schemas ---------------------------------------------------------------------------------

#[test]
fn k45_schemas_round_trip_and_cover_the_contract() {
    let defs = definitions(&ToolOptions { vision: true, files: true });
    // Serialised tool definitions read back unchanged (MCP tools/list, kasnak-ai, WebMCP).
    let text = serde_json::to_string(&defs).unwrap();
    let back: Vec<ToolDef> = serde_json::from_str(&text).unwrap();
    assert_eq!(back, defs);
    let find = |n: &str| defs.iter().find(|d| d.name == n).unwrap_or_else(|| panic!("no tool {n}"));
    for n in ["edit_hoopings", "edit_roster", "edit_links", "edit_styles", "edit_motifs"] {
        let d = find(n);
        assert!(!d.read_only && d.description.chars().count() < 700, "{n}: short description");
        assert_eq!(d.input_schema["required"], json!(["op"]), "{n}");
    }
    let params = &find("set_params").input_schema["properties"]["params"]["properties"];
    for key in [
        "vertical",
        "letter_order",
        "placeholder",
        "alternate_threads",
        "border",
        "shadow",
        "glyph_overrides",
        "guide",
        "envelope",
        "pins",
        "radial_centre",
        "guide_curves",
        "texture",
        "stamps",
        "split_lines",
        "fabric",
        "motif",
        "size",
        "spacing_x",
        "spacing_y",
        "row_offset",
        "alternate",
    ] {
        assert!(params[key].is_object(), "set_params lacks {key}");
    }
    assert_eq!(params["envelope"]["enum"].as_array().unwrap().len(), 12);
    let has = |tool: &str, prop: &str, v: &str| {
        let e = &find(tool).input_schema["properties"][prop]["enum"];
        assert!(e.as_array().is_some_and(|a| a.contains(&json!(v))), "{tool}.{prop} lacks {v}");
    };
    for t in ["lattice", "motif_run", "motif_fill"] {
        has("set_stitch_type", "type", t);
        has("add_shape", "stitch", t);
    }
    for op in ["text_to_objects", "split_at", "batch_applique", "stamp"] {
        has("shape_objects", "op", op);
    }
    for op in ["branch", "redwork", "unbranch"] {
        has("edit_groups", "op", op);
    }
    for k in ["motifs", "styles", "envelopes"] {
        has("list_catalog", "kind", k);
    }
    has("export_design", "roster", "combined");
    has("set_design_settings", "basting", "before_first_stop");
    for (tool, prop) in [
        ("set_design_settings", "hooping"),
        ("set_design_settings", "lace"),
        ("set_design_settings", "basting_margin"),
        ("export_design", "hoopings"),
        ("render_preview", "hooping"),
        ("list_catalog", "font"),
        ("add_text", "params"),
    ] {
        assert!(find(tool).input_schema["properties"][prop].is_object(), "{tool} lacks {prop}");
    }
    let g = instructions();
    for needle in ["edit_hoopings", "edit_roster", "edit_links", "lattice", "lace_island", "motif_run"] {
        assert!(g.contains(needle), "guide lacks {needle}");
    }
}

// ----- lettering -------------------------------------------------------------------------------

#[test]
fn text_effects_round_trip() {
    let d = design(vec![text("Name", "Ada\nLi")]);
    let args = json!({"ids": ["Name"], "params": {
        "border": {"stitch": "bean", "offset": 1.5, "thread": 1},
        "shadow": {"offset": [1, 1], "thread": 2},
        "vertical": true,
        "letter_order": "center_out",
        "alternate_threads": [0, 1],
        "glyph_overrides": [{"index": 4, "rotation_deg": 10, "scale": 1.2, "offset": [0, -1]}],
        "envelope": "arch_up",
        "placeholder": "name",
    }});
    let (e, _) = one_step(&d, "set_params", args);
    let o = obj(&e, "Name");
    let Shape::Text(t) = &o.shape else { panic!("text") };
    assert!(t.vertical);
    assert_eq!(serde_json::to_value(t.letter_order).unwrap(), "centre_out");
    assert_eq!(t.alternate_threads, vec![0, 1]);
    let b = t.border.as_ref().unwrap();
    assert_eq!((serde_json::to_value(b.stitch).unwrap(), b.offset, b.thread), (json!("bean"), 1.5, Some(1)));
    assert_eq!(t.shadow.as_ref().unwrap().thread, Some(2));
    assert_eq!((t.glyph_overrides[0].index, t.glyph_overrides[0].scale), (4, 1.2));
    assert_eq!(t.placeholder.as_deref(), Some("name"));
    assert_eq!(o.envelope.as_ref().unwrap().preset, "arch_up");
    // get_object shows the values back as set.
    let mut e2 = e;
    let got = result(&run(&mut e2, "get_object", json!({"id": "Name"})).unwrap());
    let s = got.to_string();
    assert!(s.contains("arch_up") && s.contains("centre_out"), "{s}");
    // Removing effects with null, and the letter override reset.
    let after = e2.design().clone();
    let (e3, _) = one_step(
        &after,
        "set_params",
        json!({"ids": ["Name"], "params": {"border": null, "shadow": null, "envelope": null, "glyph_overrides": []}}),
    );
    let o = obj(&e3, "Name");
    let Shape::Text(t) = &o.shape else { panic!("text") };
    assert!(t.border.is_none() && t.shadow.is_none() && t.glyph_overrides.is_empty() && o.envelope.is_none());
    // Bad references are refused: a thread the palette lacks, a letter the text lacks.
    assert!(
        refused(&d, "set_params", json!({"ids": ["Name"], "params": {"alternate_threads": [0, 7]}}))
            .contains("thread 7")
    );
    assert!(
        refused(&d, "set_params", json!({"ids": ["Name"], "params": {"glyph_overrides": [{"index": 5}]}}))
            .contains("index")
    );
    assert!(
        refused(&d, "set_params", json!({"ids": ["Name"], "params": {"envelope": "spiral"}}))
            .contains("arch_up")
    );
}

#[test]
fn add_text_with_effects_and_font_facts() {
    let d = design(vec![]);
    let (e, out) = one_step(
        &d,
        "add_text",
        json!({"text": "TEAM", "height_mm": 200, "params": {"envelope": "bridge", "border": {}, "placeholder": "name"}}),
    );
    let o = &e.design().objects[0];
    assert_eq!(o.envelope.as_ref().unwrap().preset, "bridge");
    assert!(
        matches!(&o.shape, Shape::Text(t) if t.border.is_some() && t.placeholder.as_deref() == Some("name"))
    );
    // 200 mm is outside the default font's recommended range: a note says so.
    assert!(result(&out)["notes"].to_string().contains("recommended range"), "{}", out.text);
    let mut e = e;
    let info = result(&run(&mut e, "list_catalog", json!({"kind": "fonts", "font": "kasnak-sans"})).unwrap());
    assert!(info["height_mm"]["min"].as_f64().unwrap() > 0.0, "{info}");
    assert!(info["char_count"].as_u64().unwrap() > 26);
    assert!(run(&mut e, "list_catalog", json!({"kind": "fonts", "font": "No Such Font"})).is_err());
    let env = result(&run(&mut e, "list_catalog", json!({"kind": "envelopes"})).unwrap());
    assert_eq!(env["envelopes"].as_array().unwrap().len(), 12);
}

#[test]
fn roster_and_roster_export() {
    let mut t = text("Field", "Name");
    if let Shape::Text(s) = &mut t.shape {
        s.placeholder = Some("name".into());
    }
    let d = design(vec![t]);
    let (e, _) = one_step(&d, "edit_roster", json!({"op": "set", "rows": [["Ada"], ["Grace"], ["Linus"]]}));
    let r = e.design().roster.clone().unwrap();
    assert_eq!((r.columns.clone(), r.rows.len()), (vec!["name".to_string()], 3));
    let d2 = e.design().clone();
    let (e2, _) = one_step(&d2, "edit_roster", json!({"op": "remove_rows", "indices": [2]}));
    assert_eq!(
        e2.design().roster.as_ref().unwrap().rows,
        vec![vec!["Ada".to_string()], vec!["Linus".to_string()]]
    );
    let (e3, _) = one_step(&d2, "edit_roster", json!({"op": "add_rows", "rows": [["Tim"]]}));
    assert_eq!(e3.design().roster.as_ref().unwrap().rows.len(), 4);
    // Exports: one file per name, or one combined file.
    let mut e = e;
    let per = result(&run(&mut e, "export_design", json!({"format": "dst", "roster": "per_name"})).unwrap());
    assert_eq!(per["count"], 3, "{per}");
    assert!(per["files"][0]["base64"].is_string());
    let one = result(&run(&mut e, "export_design", json!({"format": "dst", "roster": "combined"})).unwrap());
    assert_eq!(one["count"], 1);
    assert!(run(&mut e, "export_design", json!({"format": "svg", "roster": "combined"})).is_err());
    assert!(design_context(e.design(), &[]).contains("Roster"));
    // Columns without a field are pointed out; clear removes the roster.
    let (_, out) = one_step(
        &d2,
        "edit_roster",
        json!({"op": "set", "columns": ["name", "number"], "rows": [["Ada", "10"]]}),
    );
    assert!(out.text.contains("number"), "{}", out.text);
    let (e4, _) = one_step(&d2, "edit_roster", json!({"op": "clear"}));
    assert!(e4.design().roster.is_none());
}

#[test]
fn text_to_objects_split_and_batch_applique() {
    let d = design(vec![text("Word", "AB")]);
    let (e, out) = one_step(&d, "shape_objects", json!({"op": "text_to_objects", "ids": ["Word"]}));
    assert_eq!(out.command.as_ref().unwrap().label(), kasnak_engine::TEXT_TO_OBJECTS_LABEL);
    // One object per letter part, all in one new group.
    assert!(e.design().objects.len() >= 2);
    assert_eq!(e.design().groups.len(), 1);
    assert_eq!(e.design().groups[0].members.len(), e.design().objects.len());
    assert!(e.design().objects.iter().all(|o| !matches!(o.shape, Shape::Text(_))));
    // Split a running line at a point of its stitching.
    let d = design(vec![line("L", Point::new(-20.0, 0.0), Point::new(20.0, 0.0))]);
    let (e, out) = one_step(&d, "shape_objects", json!({"op": "split_at", "ids": ["L"], "point": [0, 0]}));
    assert_eq!(e.design().objects.len(), 2);
    assert!(result(&out)["second_part"].is_string());
    // Batch two overlapping appliqués.
    let mut a = rect("A1", 0.0, 0.0, 30.0, 30.0, 0);
    a.stitch = StitchKind::Applique(AppliqueParams::default());
    let mut b = rect("A2", 20.0, 0.0, 30.0, 30.0, 1);
    b.stitch = StitchKind::Applique(AppliqueParams::default());
    let d = design(vec![a, b]);
    let (e, _) = one_step(&d, "shape_objects", json!({"op": "batch_applique", "ids": ["A1", "A2"]}));
    assert_eq!(e.design().branches.len(), 1, "batched appliqués sew as one unit");
    assert!(
        refused(
            &design(vec![text("T", "A")]),
            "shape_objects",
            json!({"op": "batch_applique", "ids": ["T"]})
        )
        .contains("two")
    );
}

// ----- layout ----------------------------------------------------------------------------------

#[test]
fn hoopings_auto_plan_preview_and_export() {
    let mut d = design(vec![rect("Wide", -140.0, -20.0, 280.0, 40.0, 0)]);
    d.settings.custom_hoop = Some(Hoop::new("user-h", "My hoop", 100.0, 100.0));
    d.settings.hoop = Some("user-h".into());
    let (e, out) = one_step(&d, "edit_hoopings", json!({"op": "auto"}));
    let n = e.design().hoopings.len();
    assert!(n >= 3, "a 280 mm design needs several 100 mm hoopings: {n}");
    let plan = result(&out);
    assert_eq!(plan["hoopings"].as_array().unwrap().len(), n);
    assert_eq!(plan["uncovered_areas"], 0, "{plan}");
    assert!(plan["hoopings"][0]["stitches"].as_u64().unwrap() > 0);
    let mut e = e;
    // Preview of one hooping and one file per hooping.
    let prev = run(&mut e, "render_preview", json!({"hooping": 1, "size_px": 256})).unwrap();
    assert!(prev.image_png.as_ref().is_some_and(|p| p.starts_with(b"\x89PNG")));
    let files = result(&run(&mut e, "export_design", json!({"format": "dst", "hoopings": true})).unwrap());
    assert_eq!(files["count"].as_u64().unwrap() as usize, n, "{files}");
    // Edits: update, remove, repeat, clear — each one step.
    let d2 = e.design().clone();
    let (e2, _) =
        one_step(&d2, "edit_hoopings", json!({"op": "update", "hooping": 1, "dx": 5, "rotation_deg": 90}));
    assert_eq!(e2.design().hoopings[0].rotation_deg, 90.0);
    let (e3, _) = one_step(&d2, "edit_hoopings", json!({"op": "remove", "hooping": 2}));
    assert_eq!(e3.design().hoopings.len(), n - 1);
    let (e4, _) = one_step(
        &d2,
        "edit_hoopings",
        json!({"op": "repeat", "hooping": 1, "count": 4, "direction": "down"}),
    );
    let h = &e4.design().hoopings;
    assert_eq!(h.len(), 4);
    assert!(
        (h[1].center.y - h[0].center.y - 88.0).abs() < 1e-6,
        "step = 100 − (2 mm overlap + 10 mm split room): {h:?}"
    );
    let (e5, _) = one_step(&d2, "edit_hoopings", json!({"op": "clear"}));
    assert!(e5.design().hoopings.is_empty());
    assert!(design_context(&d2, &[]).contains("Hoopings"));
    assert!(
        refused(&d2, "edit_hoopings", json!({"op": "remove", "hooping": 99})).contains("hooping must be")
    );
}

#[test]
fn basting_hooping_settings_and_lace() {
    let d = design(vec![rect("R", 0.0, 0.0, 20.0, 20.0, 0)]);
    let (e, out) = one_step(
        &d,
        "set_design_settings",
        json!({"basting": "before_first_stop", "basting_margin": 50, "hooping": {"overlap": 4, "registration_marks": false}, "lace": true}),
    );
    let s = &e.design().settings;
    assert_eq!(serde_json::to_value(s.basting).unwrap(), "before_first_stop");
    assert_eq!(s.basting_margin, 30.0, "clamped to the panel's range");
    assert_eq!((s.hooping.overlap, s.hooping.registration_marks), (4.0, false));
    assert!(s.lace);
    assert!(result(&out)["notes"].to_string().contains("basting_margin"), "{}", out.text);
}

#[test]
fn lace_warnings_have_positions() {
    let mut d = design(vec![
        line("Big", Point::new(-30.0, 0.0), Point::new(30.0, 0.0)),
        line("Island", Point::new(-5.0, 40.0), Point::new(5.0, 40.0)),
    ]);
    d.settings.lace = true;
    let mut e = Engine::with_design(d);
    let v = result(&run(&mut e, "run_validation", json!({})).unwrap());
    let lace: Vec<&Value> = v["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|w| w["code"].as_str().is_some_and(|c| c.starts_with("lace_")))
        .collect();
    assert!(!lace.is_empty(), "{v}");
    let w = lace.iter().find(|w| w["code"] == "lace_island").expect("an island");
    let p = w["position"].as_array().expect("position");
    assert!((p[1].as_f64().unwrap() - 40.0).abs() < 3.0, "{w}");
    assert!(w["fix"].as_str().unwrap().contains("lattice"));
}

#[test]
fn guide_pins_and_fill_options() {
    let d = design(vec![rect("F", 0.0, 0.0, 40.0, 20.0, 0), rect("Dot", 15.0, 5.0, 6.0, 6.0, 1)]);
    let (e, _) = one_step(
        &d,
        "set_params",
        json!({"ids": ["F"], "params": {
            "radial_centre": true,
            "guide_curves": [[[0, 0], [40, 10]]],
            "texture": {"pattern": "brick", "scale": 200},
            "split_lines": [[[20, 0], [20, 20]]],
            "pins": [{"at": [10, 10], "kind": "trim"}],
        }}),
    );
    let o = obj(&e, "F");
    let StitchKind::Fill(p) = &o.stitch else { panic!("fill") };
    assert_eq!(p.radial_centre, Some(Point::new(20.0, 10.0)));
    assert_eq!(p.guide_curves.len(), 1);
    let t = p.texture.as_ref().unwrap();
    assert_eq!((t.pattern.as_str(), t.scale), ("builtin:brick", 100.0));
    assert_eq!(p.split_lines.len(), 1);
    assert_eq!(o.pins.len(), 1);
    assert!(
        refused(&d, "set_params", json!({"ids": ["F"], "params": {"texture": {"pattern": "nope"}}}))
            .contains("unknown motif")
    );
    // Guide objects are never stitched.
    let (e, _) = one_step(&d, "set_params", json!({"ids": ["Dot"], "params": {"guide": true}}));
    assert!(obj(&e, "Dot").guide);
    assert!(design_context(e.design(), &[]).contains("\"guide\":true"));
    // Stamp: the small square is pressed into the fill and removed.
    let (e, _) = one_step(&d, "shape_objects", json!({"op": "stamp", "ids": ["F", "Dot"], "target": "F"}));
    let StitchKind::Fill(p) = &obj(&e, "F").stitch else { panic!("fill") };
    assert_eq!(p.stamps.len(), 1);
    assert_eq!(e.design().objects.len(), 1);
    // Appliqué fabric.
    let mut a = rect("Ap", 0.0, 0.0, 20.0, 20.0, 0);
    a.stitch = StitchKind::Applique(AppliqueParams::default());
    let (e, _) = one_step(
        &design(vec![a]),
        "set_params",
        json!({"ids": ["Ap"], "params": {"fabric": {"color": "#aa0000", "name": "red felt"}}}),
    );
    let StitchKind::Applique(p) = &obj(&e, "Ap").stitch else { panic!("applique") };
    assert_eq!(p.fabric.as_ref().unwrap().name, "red felt");
}

#[test]
fn linked_copies_follow_and_unlink() {
    let d = design(vec![rect("Leaf", 10.0, 0.0, 20.0, 10.0, 0)]);
    let (e, out) = one_step(&d, "edit_links", json!({"op": "mirror", "ids": ["Leaf"]}));
    assert_eq!(e.design().objects.len(), 2);
    let link = e.design().links[0].clone();
    assert!(
        matches!(link.kind, LinkKind::Mirror { centre, .. } if centre.x == 0.0),
        "drawn right of the centre: mirrored across it"
    );
    assert_eq!(result(&out)["copies"].as_array().unwrap().len(), 1);
    // An edit of the source reaches the copy.
    let d2 = e.design().clone();
    let (e2, _) = one_step(&d2, "set_params", json!({"ids": ["Leaf"], "params": {"spacing": 0.5}}));
    let copy = e2.design().object(link.copies[0]).unwrap().clone();
    assert!(matches!(copy.stitch, StitchKind::Fill(p) if (p.spacing - 0.5).abs() < 1e-9));
    // A copy edited on its own leaves the link.
    let (e3, out) =
        one_step(&d2, "set_params", json!({"ids": [link.copies[0].to_string()], "params": {"spacing": 0.6}}));
    assert!(e3.design().links.is_empty());
    assert!(out.changes.iter().any(|c| c.contains("unlinked")), "{:?}", out.changes);
    // Changing the kind of an existing link adds copies; unlink / remove copies.
    let (e4, _) = one_step(&d2, "edit_links", json!({"op": "wreath", "ids": ["Leaf"], "count": 4}));
    assert_eq!((e4.design().links.len(), e4.design().objects.len()), (1, 4));
    let (e5, _) = one_step(&d2, "edit_links", json!({"op": "update", "link": "Leaf", "axis": "both"}));
    assert_eq!(e5.design().objects.len(), 4);
    let (e6, _) = one_step(&d2, "edit_links", json!({"op": "unlink", "ids": ["Leaf"]}));
    assert!(e6.design().links.is_empty() && e6.design().objects.len() == 2);
    let (e7, _) = one_step(&d2, "edit_links", json!({"op": "remove_copies", "link": "Leaf"}));
    assert_eq!(e7.design().objects.len(), 1);
    let (e8, _) = one_step(&d2, "edit_links", json!({"op": "array", "ids": ["Leaf"], "rows": 2, "cols": 3}));
    assert_eq!(e8.design().objects.len(), 6);
    assert!(design_context(&d2, &[]).contains("Linked copies"));
}

#[test]
fn branching_styles_and_motifs() {
    let d = design(vec![
        line("L1", Point::new(0.0, 0.0), Point::new(20.0, 0.0)),
        line("L2", Point::new(20.0, 0.0), Point::new(20.0, 20.0)),
        rect("F", 30.0, 0.0, 20.0, 20.0, 1),
    ]);
    let (e, _) = one_step(&d, "edit_groups", json!({"op": "redwork", "ids": ["L1", "L2"]}));
    assert!(e.design().branches[0].redwork);
    let (e, _) = one_step(&d, "edit_groups", json!({"op": "branch", "ids": ["L1", "L2", "F"]}));
    assert_eq!(e.design().branches[0].members.len(), 3);
    let d2 = e.design().clone();
    let (e, _) = one_step(&d2, "edit_groups", json!({"op": "unbranch", "ids": ["L1", "L2"]}));
    assert!(e.design().branches.is_empty(), "a unit left with one member is dropped");
    assert!(refused(&d, "edit_groups", json!({"op": "redwork", "ids": ["F"]})).contains("running lines"));
    // Styles: save from one object, apply to another; starter styles by name.
    let (e, out) = one_step(&d, "edit_styles", json!({"op": "save", "ids": ["F"], "name": "Dense"}));
    assert_eq!(e.design().styles.len(), 1);
    assert_eq!(result(&out)["style"]["name"], "Dense");
    let mut e = e;
    run(&mut e, "set_stitch_type", json!({"ids": ["L1"], "type": "satin"})).unwrap();
    let d3 = e.design().clone();
    let (e, _) = one_step(&d3, "edit_styles", json!({"op": "apply", "style": "towel_fill", "ids": ["F"]}));
    assert!(matches!(obj(&e, "F").stitch, StitchKind::Fill(p) if (p.spacing - 0.36).abs() < 1e-9));
    let (e, _) = one_step(&d3, "edit_styles", json!({"op": "rename", "style": "Dense", "name": "Heavy"}));
    assert_eq!(e.design().styles[0].name, "Heavy");
    let (e, _) = one_step(&d3, "edit_styles", json!({"op": "delete", "style": "Dense"}));
    assert!(e.design().styles.is_empty());
    let mut e = e;
    let cat = result(&run(&mut e, "list_catalog", json!({"kind": "styles"})).unwrap());
    assert_eq!(cat["starter"].as_array().unwrap().len(), 5);
    // Motifs: a run line becomes a motif; motif kinds use it; a used motif is not removed.
    let (e, out) = one_step(&d, "edit_motifs", json!({"op": "from_object", "ids": ["L2"], "name": "Tick"}));
    let id = result(&out)["motif"]["id"].as_str().unwrap().to_string();
    assert_eq!(e.design().motifs.len(), 1);
    let d4 = e.design().clone();
    let (e, _) = one_step(
        &d4,
        "set_stitch_type",
        json!({"ids": ["L1"], "type": "motif_run", "params": {"motif": "Tick", "size": 8}}),
    );
    assert!(matches!(&obj(&e, "L1").stitch, StitchKind::MotifRun(p) if p.motif == id && p.size == 8.0));
    let d5 = e.design().clone();
    assert!(refused(&d5, "edit_motifs", json!({"op": "delete", "motif": "Tick"})).contains("used by"));
    let (e, _) = one_step(&d4, "edit_motifs", json!({"op": "delete", "motif": "Tick"}));
    assert!(e.design().motifs.is_empty());
    let (e, _) = one_step(&d, "edit_motifs", json!({"op": "from_object", "ids": ["L2"], "kind": "pattern"}));
    assert_eq!(e.design().motifs[0].kind, kasnak_core::MotifKind::Pattern);
    let mut e = e;
    let cat = result(&run(&mut e, "list_catalog", json!({"kind": "motifs"})).unwrap());
    assert!(cat["motifs"].as_array().unwrap().len() >= 20 && cat["patterns"].as_array().unwrap().len() >= 12);
    assert_eq!(cat["design"].as_array().unwrap().len(), 1);
}

#[test]
fn motif_kinds_and_lattice() {
    let d = design(vec![
        rect("F", 0.0, 0.0, 30.0, 30.0, 0),
        line("L", Point::new(0.0, 40.0), Point::new(40.0, 40.0)),
    ]);
    let (e, _) = one_step(
        &d,
        "set_stitch_type",
        json!({"ids": ["F"], "type": "motif_fill", "params": {"motif": "flower", "spacing": 9}}),
    );
    assert!(
        matches!(&obj(&e, "F").stitch, StitchKind::MotifFill(p) if p.motif == "builtin:flower" && p.spacing_x == 9.0 && p.spacing_y == 9.0)
    );
    let (e, _) = one_step(
        &d,
        "set_stitch_type",
        json!({"ids": ["L"], "type": "motif_run", "params": {"motif": "builtin:heart", "alternate": true}}),
    );
    assert!(
        matches!(&obj(&e, "L").stitch, StitchKind::MotifRun(p) if p.motif == "builtin:heart" && p.alternate)
    );
    assert!(refused(&d, "set_stitch_type", json!({"ids": ["L"], "type": "motif_fill"})).contains("closed"));
    assert!(
        refused(
            &d,
            "set_stitch_type",
            json!({"ids": ["L"], "type": "motif_run", "params": {"motif": "nope"}})
        )
        .contains("unknown motif")
    );
    let (e, _) = one_step(&d, "set_stitch_type", json!({"ids": ["F"], "type": "lattice"}));
    assert!(
        matches!(&obj(&e, "F").stitch, StitchKind::OpenFill(p) if p.pattern == OpenPattern::Lattice && p.spacing == 2.0)
    );
    // The new stitches generate.
    let mut e = e;
    assert!(result(&run(&mut e, "get_stats", json!({})).unwrap())["stitches"].as_u64().unwrap() > 0);
}
