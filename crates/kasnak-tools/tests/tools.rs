//! Tests of the public kasnak-tools API on a real `Engine`.

use kasnak_core::{
    Command, Design, Error, FillParams, GlyphStitch, Object, ObjectId, Path, Point, RunParams, SatinParams,
    Shape, StitchKind,
};
use kasnak_engine::Engine;
use kasnak_tools::{ToolOptions, ToolOutput, call, definitions, design_context, instructions};
use serde_json::{Value, json};

const OPTS: ToolOptions = ToolOptions { vision: true, files: false };

fn design() -> (Design, ObjectId, ObjectId) {
    let mut d = Design::new();
    let leaf = Object::new(
        Shape::Path { path: Path::rect(-10.0, -5.0, 20.0, 10.0) },
        StitchKind::Fill(FillParams::default()),
        4,
    )
    .with_name("Leaf 1");
    let stem = Object::new(
        Shape::Path { path: Path::polyline(&[Point::new(0.0, 5.0), Point::new(0.0, 25.0)], false) },
        StitchKind::Run(RunParams::default()),
        0,
    )
    .with_name("Stem");
    let ids = (leaf.id, stem.id);
    d.objects.push(leaf);
    d.objects.push(stem);
    (d, ids.0, ids.1)
}

fn run(e: &mut Engine, sel: &[ObjectId], name: &str, args: Value) -> kasnak_core::Result<ToolOutput> {
    call(e, sel, name, &args, &OPTS)
}

fn ok(e: &mut Engine, sel: &[ObjectId], name: &str, args: Value) -> ToolOutput {
    run(e, sel, name, args.clone()).unwrap_or_else(|err| panic!("{name} {args}: {err}"))
}

fn result(out: &ToolOutput) -> Value {
    serde_json::from_str(&out.text).expect("tool text is JSON")
}

fn stitch(e: &Engine, id: ObjectId) -> StitchKind {
    e.design().object(id).unwrap().stitch.clone()
}

// ----- definitions ------------------------------------------------------------------------

fn check_schema(tool: &str, path: &str, s: &Value) {
    let t = s.get("type").and_then(Value::as_str).unwrap_or_else(|| panic!("{tool}{path}: missing type"));
    assert!(
        ["object", "array", "string", "number", "integer", "boolean"].contains(&t),
        "{tool}{path}: bad type {t}"
    );
    for key in s.as_object().unwrap().keys() {
        assert!(
            [
                "type",
                "description",
                "properties",
                "required",
                "items",
                "enum",
                "minimum",
                "maximum",
                "nullable"
            ]
            .contains(&key.as_str()),
            "{tool}{path}: unsupported keyword {key}"
        );
    }
    if let Some(e) = s.get("enum") {
        assert!(e.as_array().unwrap().iter().all(Value::is_string), "{tool}{path}: enum must be strings");
    }
    match t {
        "object" => {
            let props = s
                .get("properties")
                .and_then(Value::as_object)
                .unwrap_or_else(|| panic!("{tool}{path}: object without properties"));
            for (k, v) in props {
                check_schema(tool, &format!("{path}.{k}"), v);
            }
            if let Some(req) = s.get("required") {
                for r in req.as_array().unwrap() {
                    assert!(
                        props.contains_key(r.as_str().unwrap()),
                        "{tool}{path}: required {r} not in properties"
                    );
                }
            }
        }
        "array" => check_schema(
            tool,
            &format!("{path}[]"),
            s.get("items").unwrap_or_else(|| panic!("{tool}{path}: array without items")),
        ),
        _ => {}
    }
}

#[test]
fn every_tool_has_a_valid_schema_and_unique_name() {
    for options in [
        ToolOptions { vision: false, files: false },
        ToolOptions { vision: true, files: false },
        ToolOptions { vision: true, files: true },
    ] {
        let defs = definitions(&options);
        let mut names: Vec<&str> = defs.iter().map(|d| d.name.as_str()).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), defs.len(), "duplicate tool names");
        for d in &defs {
            assert!(d.name.chars().all(|c| c.is_ascii_lowercase() || c == '_'), "{}", d.name);
            assert!(!d.title.is_empty() && !d.description.is_empty(), "{}", d.name);
            assert_eq!(d.input_schema["type"], "object", "{}", d.name);
            check_schema(&d.name, "", &d.input_schema);
            assert!(!(d.read_only && d.destructive), "{}", d.name);
            let json = serde_json::to_value(d).unwrap();
            assert!(json.get("input_schema").is_some());
        }
        let has = |n: &str| defs.iter().any(|d| d.name == n);
        assert_eq!(has("render_preview"), options.vision);
        assert_eq!(has("open_file"), options.files);
        assert_eq!(has("save_design"), options.files);
        for n in ["delete_objects", "new_design"] {
            assert!(defs.iter().find(|d| d.name == n).unwrap().destructive, "{n}");
        }
        for n in ["list_objects", "get_object", "get_design", "get_stats", "run_validation", "list_catalog"] {
            assert!(defs.iter().find(|d| d.name == n).unwrap().read_only, "{n}");
        }
    }
}

#[test]
fn file_tools_cannot_be_called_without_files_option() {
    let (d, _, _) = design();
    let mut e = Engine::with_design(d);
    for name in ["open_file", "save_design"] {
        let err = run(&mut e, &[], name, json!({"path": "x.kas"})).unwrap_err();
        assert!(err.to_string().contains("unknown tool"), "{err}");
    }
    let err = run(&mut e, &[], "export_design", json!({"format": "kas", "path": "x.kas"})).unwrap_err();
    // Strict arguments (wave Z): without file tools export_design has no `path`.
    assert!(err.to_string().contains("does not take `path`"), "{err}");
}

#[test]
fn guide_and_context() {
    let g = instructions();
    for needle in
        ["hoop", "DOWN", "satin", "centre_line", "FIXED", "run_validation", "export_design", "list_objects"]
    {
        assert!(g.contains(needle), "instructions miss {needle}");
    }
    let (d, leaf, _) = design();
    let ctx = design_context(&d, &[leaf]);
    assert!(ctx.contains("Leaf 1") && ctx.contains("Selection"), "{ctx}");
}

// ----- one undo step per mutating call ----------------------------------------------------

const SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="40mm" height="20mm" viewBox="0 0 40 20"><rect x="2" y="2" width="36" height="16" fill="#ff0000"/></svg>"##;

#[test]
fn every_mutating_tool_is_exactly_one_undo_step() {
    let (d, leaf, stem) = design();
    let leaf_s = leaf.to_string();
    let stem_s = stem.to_string();
    let mut renamed = d.object(leaf).unwrap().clone();
    renamed.name = "Renamed".into();
    let cases: Vec<(&str, Value)> = vec![
        ("set_stitch_type", json!({"ids": [leaf_s], "type": "satin"})),
        ("set_params", json!({"ids": [leaf_s], "params": {"spacing": 0.3}})),
        ("set_thread", json!({"ids": [leaf_s, stem_s], "color": "#123456", "name": "Navy"})),
        ("reorder", json!({"id": stem_s, "position": 1})),
        ("add_text", json!({"text": "Hi", "color": "#00ff00"})),
        ("add_shape", json!({"shape": "star", "width": 20, "color": "#abcdef"})),
        ("transform", json!({"ids": [leaf_s, stem_s], "dx": 3, "rotate_deg": 30, "pivot": "group"})),
        ("delete_objects", json!({"ids": [leaf_s]})),
        ("set_design_settings", json!({"name": "Logo", "fabric": "woven-cotton", "travel_threshold": 3})),
        ("import_svg", json!({"svg": SVG, "width_mm": 30})),
        ("apply_command", json!({"command": {"type": "update_object", "object": renamed}})),
        ("new_design", json!({"name": "Fresh"})),
    ];
    for (name, args) in cases {
        let mut e = Engine::with_design(d.clone());
        let rev = e.revision();
        let out = ok(&mut e, &[leaf], name, args);
        let cmd = out.command.clone().unwrap_or_else(|| panic!("{name}: no command"));
        assert_eq!(e.revision(), rev + 1, "{name}: exactly one apply");
        assert!(!out.changes.is_empty(), "{name}: change lines");
        let mut replay = d.clone();
        kasnak_engine::apply_command(&mut replay, cmd).unwrap();
        assert_eq!(&replay, e.design(), "{name}: returned command reproduces the change");
        assert!(e.undo(), "{name}");
        assert_eq!(e.design(), &d, "{name}: one undo restores the design");
        assert!(!e.can_undo(), "{name}: only one undo step");
    }
}

#[test]
fn auto_sequence_is_at_most_one_step() {
    let (mut d, _, _) = design();
    // Same color objects split by another color: auto-sequence may group them.
    let mut third = d.objects[0].clone();
    third.id = ObjectId::new_v4();
    third.name = "Leaf 2".into();
    d.objects.push(third);
    let mut e = Engine::with_design(d.clone());
    let rev = e.revision();
    match run(&mut e, &[], "auto_sequence", json!({})) {
        Ok(out) => match out.command {
            Some(cmd) => {
                assert_eq!(e.revision(), rev + 1);
                let mut replay = d.clone();
                kasnak_engine::apply_command(&mut replay, cmd).unwrap();
                assert_eq!(&replay, e.design());
            }
            None => assert_eq!(e.revision(), rev),
        },
        Err(err) => {
            assert!(matches!(err, Error::Invalid(_)));
            assert_eq!(e.design(), &d);
        }
    }
}

#[test]
fn undo_and_redo_tools() {
    let (d, leaf, _) = design();
    let mut e = Engine::with_design(d.clone());
    assert!(run(&mut e, &[], "undo", json!({})).is_err(), "nothing to undo");
    ok(&mut e, &[leaf], "set_stitch_type", json!({"type": "satin"}));
    let after = e.design().clone();
    let out = ok(&mut e, &[], "undo", json!({}));
    assert!(out.command.is_none());
    assert_eq!(e.design(), &d);
    assert_eq!(result(&out)["undone"], "'Leaf 1': fill → satin");
    ok(&mut e, &[], "redo", json!({}));
    assert_eq!(e.design(), &after);
    assert!(run(&mut e, &[], "redo", json!({})).is_err());
}

#[test]
fn read_only_tools_change_nothing() {
    let (d, leaf, _) = design();
    let args = |name: &str| match name {
        "get_object" => json!({"id": "Leaf 1"}),
        "list_catalog" => json!({"kind": "machines"}),
        "export_design" => json!({"format": "dst"}),
        _ => json!({}),
    };
    for def in definitions(&OPTS).into_iter().filter(|t| t.read_only) {
        let mut e = Engine::with_design(d.clone());
        let rev = e.revision();
        let res = run(&mut e, &[leaf], &def.name, args(&def.name));
        if let Ok(out) = &res {
            assert!(out.command.is_none(), "{}", def.name);
            assert!(serde_json::from_str::<Value>(&out.text).is_ok(), "{}", def.name);
        }
        assert_eq!(e.revision(), rev, "{} changed the revision", def.name);
        assert_eq!(e.design(), &d, "{}", def.name);
        assert!(!e.can_undo(), "{}", def.name);
    }
    for kind in ["machines", "fabrics", "fonts", "thread_charts", "formats"] {
        let mut e = Engine::with_design(d.clone());
        let out = ok(&mut e, &[], "list_catalog", json!({"kind": kind}));
        assert!(out.text.len() > 10, "{kind}");
    }
}

// ----- tool behaviour (ported from the assistant) -----------------------------------------

#[test]
fn set_stitch_type_on_selection() {
    let (d, leaf, _) = design();
    let mut e = Engine::with_design(d);
    let out = ok(&mut e, &[leaf], "set_stitch_type", json!({"type": "satin"}));
    assert!(matches!(stitch(&e, leaf), StitchKind::Satin(_)));
    assert_eq!(out.changes, ["'Leaf 1': fill → satin"]);
    assert_eq!(e.undo_label(), Some("'Leaf 1': fill → satin"));
}

#[test]
fn invalid_calls_return_errors_and_change_nothing() {
    let (d, leaf, stem) = design();
    let mut e = Engine::with_design(d.clone());
    let l = leaf.to_string();
    let cases = [
        ("set_stitch_type", json!({"type": "satin"})),
        ("set_stitch_type", json!({"ids": [stem.to_string()], "type": "fill"})),
        ("set_stitch_type", json!({"ids": ["nope"], "type": "satin"})),
        ("set_params", json!({"ids": [l], "params": {"bogus": 1}})),
        ("set_params", json!({"ids": [l], "params": {"spacing": "dense"}})),
        ("set_params", json!({"ids": [l], "params": {"angle_deg": null}})),
        ("set_thread", json!({"ids": [l], "palette_index": 99})),
        ("set_thread", json!({"ids": [l], "color": "rød"})),
        ("reorder", json!({"order": [l.clone(), l.clone()]})),
        ("reorder", json!({"move": "sideways", "ids": [l.clone()]})),
        ("transform", json!({"ids": [l], "scale": 0})),
        ("add_shape", json!({"shape": "blob"})),
        ("add_shape", json!({"shape": "line", "stitch": "fill"})),
        ("add_text", json!({"text": ""})),
        ("set_design_settings", json!({"machine": "no-such-machine"})),
        ("set_design_settings", json!({"hoop": "999x999"})),
        ("list_catalog", json!({"kind": "planets"})),
        ("import_svg", json!({"svg": "not svg"})),
        ("apply_command", json!({"command": {"type": "explode"}})),
        ("apply_command", json!({"command": {"type": "remove_objects", "ids": "x"}})),
        ("export_design", json!({"format": "docx"})),
        ("get_object", json!({"id": "nope"})),
        ("no_such_tool", json!({})),
    ];
    for (name, args) in &cases {
        let err = run(&mut e, &[], name, args.clone()).expect_err(&format!("{name} {args} should fail"));
        let Error::Invalid(msg) = &err else { panic!("{name}: {err:?}") };
        assert!(!msg.is_empty());
    }
    let err = call(&mut e, &[], "render_preview", &json!({}), &ToolOptions::default()).unwrap_err();
    assert!(err.to_string().contains("unknown tool"));
    let err = run(&mut e, &[], "set_params", Value::String("{oops".into())).unwrap_err();
    assert!(err.to_string().contains("JSON object"));
    assert_eq!(e.design(), &d, "failed calls must not change the design");
    assert!(!e.can_undo());
}

#[test]
fn apply_command_validates_the_result() {
    let (d, leaf, _) = design();
    let mut e = Engine::with_design(d.clone());
    let mut bad = d.object(leaf).unwrap().clone();
    bad.thread = 500;
    let err = run(&mut e, &[], "apply_command", json!({"command": {"type": "update_object", "object": bad}}))
        .unwrap_err();
    assert!(err.to_string().contains("thread 500"), "{err}");
    // A JSON string is accepted too.
    let cmd = json!({"type": "set_meta", "meta": {"name": "From string"}}).to_string();
    let out = ok(&mut e, &[], "apply_command", json!({"command": cmd}));
    assert_eq!(e.design().meta.name, "From string");
    assert!(out.changes[0].contains("design info changed"), "{:?}", out.changes);
    assert_eq!(e.design().objects, d.objects);
}

#[test]
fn get_design_roundtrips() {
    let (d, leaf, _) = design();
    let mut e = Engine::with_design(d.clone());
    let out = ok(&mut e, &[], "get_design", json!({}));
    let back: Design = serde_json::from_value(result(&out)["design"].clone()).unwrap();
    assert_eq!(back, d);
    let out = ok(&mut e, &[], "get_design", json!({"id": "Leaf 1"}));
    let o: Object = serde_json::from_value(result(&out)["object"].clone()).unwrap();
    assert_eq!(o.id, leaf);
}

#[test]
fn design_settings_and_catalog() {
    let (d, _, _) = design();
    let mut e = Engine::with_design(d);
    let machines = result(&ok(&mut e, &[], "list_catalog", json!({"kind": "machines"})));
    let m = machines["machines"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| !m["hoops"].as_array().unwrap().is_empty())
        .unwrap();
    let hoop = m["hoops"][0]["id"].as_str().unwrap().to_string();
    let machine = m["id"].as_str().unwrap().to_string();
    let out = ok(
        &mut e,
        &[],
        "set_design_settings",
        json!({"machine": machine, "hoop": hoop, "trim_threshold": 3}),
    );
    assert_eq!(e.design().settings.machine, machine);
    assert_eq!(e.design().settings.hoop.as_deref(), Some(hoop.as_str()));
    assert_eq!(e.design().settings.trim_threshold, Some(3.0));
    assert!(out.changes.len() >= 2);
    ok(&mut e, &[], "set_design_settings", json!({"hoop": null, "trim_threshold": null}));
    assert_eq!(e.design().settings.hoop, None);
    assert_eq!(e.design().settings.trim_threshold, None);
    let charts = result(&ok(&mut e, &[], "list_catalog", json!({"kind": "thread_charts"})));
    let chart = charts["thread_charts"][0]["id"].as_str().unwrap().to_string();
    let threads = result(&ok(&mut e, &[], "list_catalog", json!({"kind": "thread_charts", "chart": chart})));
    assert!(threads["threads"].as_array().is_some_and(|t| !t.is_empty()));
}

#[test]
fn params_are_clamped_and_aliased() {
    let (d, leaf, _) = design();
    let mut e = Engine::with_design(d);
    let out =
        ok(&mut e, &[leaf], "set_params", json!({"params": {"density": 0.1, "angle": -30, "length": "4"}}));
    let StitchKind::Fill(p) = stitch(&e, leaf) else { panic!() };
    assert_eq!(p.spacing, 0.25);
    assert_eq!(p.angle_deg, 330.0);
    assert_eq!(p.stitch_length, 4.0);
    assert!(result(&out)["notes"][0].as_str().unwrap().contains("spacing"));
}

#[test]
fn sewing_positions_and_flat_params() {
    let (d, leaf, _) = design();
    let mut e = Engine::with_design(d);
    ok(&mut e, &[], "set_params", json!({"ids": [1], "spacing": 0.5, "params": null}));
    let StitchKind::Fill(p) = stitch(&e, leaf) else { panic!() };
    assert_eq!(p.spacing, 0.5);
    assert!(run(&mut e, &[], "set_params", json!({"ids": [9], "params": {"spacing": 0.5}})).is_err());
}

#[test]
fn thread_reuse_and_add() {
    let (d, leaf, stem) = design();
    let mut e = Engine::with_design(d.clone());
    let red = d.palette[2].color.to_hex();
    ok(&mut e, &[], "set_thread", json!({"ids": [leaf.to_string()], "color": red}));
    assert_eq!(e.design().object(leaf).unwrap().thread, 2);
    assert_eq!(e.design().palette.len(), d.palette.len());
    ok(&mut e, &[], "set_thread", json!({"ids": [stem.to_string()], "color": "#123456", "name": "Navy"}));
    assert_eq!(e.design().palette.len(), d.palette.len() + 1);
    assert_eq!(e.design().palette.last().unwrap().name, "Navy");
    assert_eq!(e.design().object(stem).unwrap().thread, d.palette.len());
}

#[test]
fn shapes_text_transform_reorder_delete_replay() {
    let (d, leaf, stem) = design();
    let mut e = Engine::with_design(d.clone());
    let mut commands: Vec<Command> = Vec::new();
    let mut step = |e: &mut Engine, name: &str, args: Value| {
        let out = ok(e, &[], name, args);
        commands.extend(out.command);
    };
    for shape in ["rect", "ellipse", "polygon", "star", "line"] {
        step(&mut e, "add_shape", json!({"shape": shape, "width": 20, "x": 5, "y": -5}));
    }
    step(
        &mut e,
        "add_shape",
        json!({"shape": "line", "points": [[0,0],[10,5],[20,0]], "stitch": "satin", "params": {"width": 2}}),
    );
    step(&mut e, "add_text", json!({"text": "Hi", "height_mm": 12, "color": "#00ff00", "baseline": "arc"}));
    step(&mut e, "transform", json!({"ids": [leaf.to_string()], "dx": 5, "rotate_deg": 90}));
    let b = kasnak_tools::summary::object_bounds(e.design().object(leaf).unwrap());
    assert!((b.width() - 10.0).abs() < 1e-6 && (b.height() - 20.0).abs() < 1e-6, "{b:?}");
    assert!((b.center().x - 5.0).abs() < 1e-6);
    step(&mut e, "reorder", json!({"id": stem.to_string(), "position": 1}));
    assert_eq!(e.design().objects[0].id, stem);
    step(&mut e, "delete_objects", json!({"ids": ["Leaf 1"]}));
    assert!(e.design().object(leaf).is_none());
    assert_eq!(commands.len(), 10);
    let mut replay = d.clone();
    kasnak_engine::apply_command(&mut replay, Command::Batch { commands, label: "x".into() }).unwrap();
    assert_eq!(&replay, e.design());
}

#[test]
fn text_objects_and_locked_objects() {
    let (mut d, leaf, _) = design();
    d.objects[0].locked = true;
    let mut e = Engine::with_design(d);
    let err = run(&mut e, &[leaf], "set_stitch_type", json!({"type": "satin"})).unwrap_err();
    assert!(err.to_string().contains("locked"));
    let out = ok(&mut e, &[], "add_text", json!({"text": "Ali", "weight": 1.0}));
    let id = result(&out)["id"].as_str().unwrap().to_string();
    ok(
        &mut e,
        &[],
        "set_params",
        json!({"ids": [id.clone()], "params": {"weight": 1.6, "glyph_stitch": "fill"}}),
    );
    let oid = kasnak_tools::summary::resolve_object(e.design(), &id).unwrap();
    let obj = e.design().object(oid).unwrap();
    let Shape::Text(t) = &obj.shape else { panic!() };
    assert_eq!(t.weight, 1.6);
    assert_eq!(t.glyph_stitch, GlyphStitch::Fill);
    assert!(matches!(obj.stitch, StitchKind::Fill(_)));
}

#[test]
fn small_lettering_uses_kasnak_small() {
    let small = kasnak_core::FontRef::Builtin { name: kasnak_core::SMALL_TEXT_FONT.into() };
    let font_of = |e: &Engine, id: &str| {
        let oid = kasnak_tools::summary::resolve_object(e.design(), id).unwrap();
        let Shape::Text(t) = &e.design().object(oid).unwrap().shape else { panic!() };
        t.font.clone()
    };
    let mut e = Engine::new();
    // New text below the default font's range starts in Kasnak Small, and says so.
    let out = result(&ok(&mut e, &[], "add_text", json!({"text": "Ağaç", "height_mm": 5})));
    let id = out["id"].as_str().unwrap().to_string();
    assert_eq!(font_of(&e, &id), small);
    assert!(out["notes"].to_string().contains(kasnak_core::SMALL_TEXT_FONT), "{out}");
    // In range, or a font asked for: as given.
    let at10 = result(&ok(&mut e, &[], "add_text", json!({"text": "Ağaç", "height_mm": 10})));
    assert_eq!(font_of(&e, at10["id"].as_str().unwrap()), kasnak_core::FontRef::default());
    // Chinese, Japanese and Korean text gets a font that has its characters, and says so (D-112).
    let korean = result(&ok(&mut e, &[], "add_text", json!({"text": "사랑", "height_mm": 15})));
    let font = kasnak_core::FontRef::Builtin { name: "kasnak-korean".into() };
    assert_eq!(font_of(&e, korean["id"].as_str().unwrap()), font);
    assert!(korean["notes"].to_string().contains("kasnak-korean"), "{korean}");
    // Hebrew text gets its font and the line spacing its marks need (D-117).
    let hebrew = result(&ok(&mut e, &[], "add_text", json!({"text": "שלום\nעולם", "height_mm": 15})));
    let oid = kasnak_tools::summary::resolve_object(e.design(), hebrew["id"].as_str().unwrap()).unwrap();
    let Shape::Text(t) = &e.design().object(oid).unwrap().shape else { panic!() };
    assert_eq!(t.font, kasnak_core::FontRef::Builtin { name: "kasnak-hebrew".into() });
    assert_eq!(t.line_spacing, 1.7);
    let thai = result(&ok(&mut e, &[], "add_text", json!({"text": "สวัสดี", "height_mm": 15})));
    let oid = kasnak_tools::summary::resolve_object(e.design(), thai["id"].as_str().unwrap()).unwrap();
    let Shape::Text(t) = &e.design().object(oid).unwrap().shape else { panic!() };
    assert_eq!(
        (t.font.clone(), t.line_spacing),
        (kasnak_core::FontRef::Builtin { name: "kasnak-thai".into() }, 2.4)
    );
    let sans =
        result(&ok(&mut e, &[], "add_text", json!({"text": "Ağaç", "height_mm": 5, "font": "kasnak-sans"})));
    let sans = sans["id"].as_str().unwrap().to_string();
    assert_eq!(font_of(&e, &sans), kasnak_core::FontRef::default());
    // The check names the one-step fix, which works.
    let v = result(&ok(&mut e, &[], "run_validation", json!({})));
    let issue =
        v["warnings"].as_array().unwrap().iter().find(|w| w["code"] == "text_below_font_range").unwrap();
    assert_eq!(issue["object"], json!(sans));
    assert!(issue["fix"].as_str().unwrap().contains("font \"kasnak-small\""), "{issue}");
    ok(&mut e, &[], "set_params", json!({"ids": [sans.clone()], "params": {"font": "kasnak-small"}}));
    assert_eq!(font_of(&e, &sans), small);
    assert!(
        run(&mut e, &[], "set_params", json!({"ids": [sans], "params": {"font": "no-such-font"}})).is_err()
    );
}

#[test]
fn satin_angle_fixed_and_automatic() {
    let mut d = Design::new();
    let border = Object::new(
        Shape::Path { path: Path::rect(-20.0, -3.0, 40.0, 6.0) },
        StitchKind::Satin(SatinParams::default()),
        0,
    )
    .with_name("Border");
    let id = border.id;
    d.objects.push(border);
    let mut e = Engine::with_design(d);
    let angle = |e: &Engine| match stitch(e, id) {
        StitchKind::Satin(p) => p.angle_deg,
        other => panic!("{other:?}"),
    };
    let out = ok(&mut e, &[id], "set_params", json!({"params": {"angle_deg": 210}}));
    assert_eq!(angle(&e), Some(30.0), "normalised to [0, 180)");
    assert_eq!(out.changes, ["'Border': satin angle_deg automatic → 30°"]);
    ok(&mut e, &[id], "set_params", json!({"params": {"satin_angle": 179.97}}));
    assert_eq!(angle(&e), Some(0.0));
    let out = ok(&mut e, &[id], "set_params", json!({"params": {"angle_deg": null}}));
    assert_eq!(angle(&e), None);
    assert_eq!(out.changes, ["'Border': satin angle_deg 0° → automatic"]);
    let out = ok(&mut e, &[id], "set_params", json!({"params": {"angle": "auto"}}));
    assert!(out.command.is_none(), "already automatic: nothing applied");
    assert!(run(&mut e, &[id], "set_params", json!({"params": {"angle_deg": "steep"}})).is_err());
    ok(&mut e, &[id], "set_params", json!({"params": {"centre_line": true, "width": 2.5}}));
    let StitchKind::Satin(p) = stitch(&e, id) else { panic!() };
    assert!(p.centre_line && p.width == 2.5);
}

#[test]
fn text_glyph_angle() {
    let mut e = Engine::new();
    let out = ok(&mut e, &[], "add_text", json!({"text": "Ali", "angle_deg": 100, "glyph_stitch": "satin"}));
    assert!(out.changes[0].contains("stitch angle 100°"), "{:?}", out.changes);
    let id = result(&out)["id"].as_str().unwrap().to_string();
    let text_angle = |e: &Engine| {
        let o = e.design().object(kasnak_tools::summary::resolve_object(e.design(), &id).unwrap()).unwrap();
        let Shape::Text(t) = &o.shape else { panic!() };
        let StitchKind::Satin(p) = &o.stitch else { panic!() };
        assert_eq!(p.angle_deg, None, "text angle lives in the TextSpec");
        t.angle_deg
    };
    assert_eq!(text_angle(&e), Some(100.0));
    let out = ok(&mut e, &[], "set_params", json!({"ids": [id.clone()], "params": {"angle_deg": null}}));
    assert_eq!(text_angle(&e), None);
    assert!(out.changes[0].contains("angle_deg 100° → automatic"));
}

#[test]
fn engine_backed_tools_answer() {
    let (d, leaf, _) = design();
    let mut e = Engine::with_design(d.clone());
    for name in ["get_stats", "run_validation", "render_preview"] {
        match run(&mut e, &[leaf], name, json!({})) {
            Ok(out) => {
                assert!(result(&out).is_object(), "{name}");
                if name == "render_preview" {
                    assert!(out.image_png.as_ref().is_some_and(|p| p.starts_with(b"\x89PNG")));
                }
            }
            Err(err) => assert!(matches!(err, Error::Invalid(_)), "{name}: {err:?}"),
        }
    }
    let out = ok(&mut e, &[], "export_design", json!({"format": "dst"}));
    let v = result(&out);
    use base64::Engine as _;
    let bytes = base64::engine::general_purpose::STANDARD.decode(v["base64"].as_str().unwrap()).unwrap();
    assert_eq!(bytes.len() as u64, v["size_bytes"].as_u64().unwrap());
    assert!(v["file_name"].as_str().unwrap().ends_with(".dst"));
    assert_eq!(e.design(), &d);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn file_tools_roundtrip() {
    let files = ToolOptions { vision: false, files: true };
    let dir = std::env::temp_dir().join(format!("kasnak-tools-test-{}", ObjectId::new_v4().simple()));
    std::fs::create_dir_all(&dir).unwrap();
    let kas = dir.join("design.kas");
    let kas_s = kas.to_string_lossy().to_string();
    let (d, leaf, _) = design();
    let mut e = Engine::with_design(d.clone());
    call(&mut e, &[], "save_design", &json!({"path": kas_s}), &files).unwrap();
    assert!(kas.exists());
    let err = call(&mut e, &[], "save_design", &json!({"path": kas_s}), &files).unwrap_err();
    assert!(err.to_string().contains("overwrite"), "{err}");
    call(&mut e, &[], "save_design", &json!({"path": kas_s, "overwrite": true}), &files).unwrap();
    assert!(
        call(&mut e, &[], "save_design", &json!({"path": dir.join("x.dst").to_string_lossy()}), &files)
            .is_err()
    );

    // Open into another document: one undo step, undo brings the old document back.
    let mut other = Engine::new();
    let before = other.design().clone();
    let out = call(&mut other, &[], "open_file", &json!({"path": kas_s}), &files).unwrap();
    assert!(out.command.is_some());
    assert_eq!(other.design().objects, d.objects);
    assert!(other.design().object(leaf).is_some());
    assert!(other.undo());
    assert_eq!(other.design(), &before);

    // SVG files are imported into the current design.
    let svg = dir.join("shape.svg");
    std::fs::write(&svg, SVG).unwrap();
    let out = call(&mut e, &[], "open_file", &json!({"path": svg.to_string_lossy()}), &files).unwrap();
    assert!(out.changes[0].contains("Imported"), "{:?}", out.changes);
    assert!(e.design().objects.len() > d.objects.len());

    let dst = dir.join("out.dst");
    let out =
        call(&mut e, &[], "export_design", &json!({"format": "dst", "path": dst.to_string_lossy()}), &files)
            .unwrap();
    assert!(dst.exists());
    assert!(!out.text.contains("base64"));
    assert!(
        call(&mut e, &[], "open_file", &json!({"path": dir.join("missing.kas").to_string_lossy()}), &files)
            .is_err()
    );
    std::fs::remove_dir_all(&dir).ok();
}

/// MA-01: the machine catalogue is listed by brand, searchable, and a machine can be chosen by
/// id, "brand model" or a model name; a custom hoop size works with it.
#[test]
fn machines_by_brand_and_model() {
    let (d, _, _) = design();
    let mut e = Engine::with_design(d);
    let all = result(&ok(&mut e, &[], "list_catalog", json!({"kind": "machines"})));
    let brands = all["brands"].as_array().unwrap();
    assert!(brands.iter().any(|b| b["brand"] == "Pfaff" && b["models"].as_u64() >= Some(2)), "{all}");
    assert!(
        all["machines"]
            .as_array()
            .unwrap()
            .iter()
            .all(|m| m["brand"] == "Generic" || m["id"] == all["current"]["machine"])
    );
    let pfaff = result(&ok(&mut e, &[], "list_catalog", json!({"kind": "machines", "brand": "pfaff"})));
    let ids: Vec<&str> =
        pfaff["machines"].as_array().unwrap().iter().map(|m| m["id"].as_str().unwrap()).collect();
    assert!(ids.contains(&"pfaff-creative-icon-2") && ids.iter().all(|i| i.starts_with("pfaff")), "{ids:?}");
    let found = result(&ok(&mut e, &[], "list_catalog", json!({"kind": "machines", "search": "icon 2"})));
    assert_eq!(found["machines"][0]["id"], "pfaff-creative-icon-2");
    assert_eq!(found["machines"][0]["class"], "home");
    ok(&mut e, &[], "set_design_settings", json!({"machine": "creative icon 2"}));
    assert_eq!(e.design().settings.machine, "pfaff-creative-icon-2");
    let err =
        run(&mut e, &[], "set_design_settings", json!({"machine": "creative 9"})).unwrap_err().to_string();
    assert!(err.contains("Similar: pfaff-creative") && err.len() < 1000, "{err}");
    ok(
        &mut e,
        &[],
        "set_design_settings",
        json!({"custom_hoop": {"name": "Big round", "width": 200, "height": 200, "shape": "round"}}),
    );
    let s = &e.design().settings;
    assert_eq!((s.machine.as_str(), s.custom_hoop.as_ref().unwrap().width), ("pfaff-creative-icon-2", 200.0));
    assert_eq!(e.hoop().unwrap().shape, kasnak_core::HoopShape::Oval);
}
