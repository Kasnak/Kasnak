//! Wave K3 (D-49…D-53): colorways, palette tools, needle map, thread usage, exports / reports,
//! import options, user charts, conversion tables, custom machines and reverse direction — the
//! result, exactly one undo step per edit, the label, and the returned command replaying exactly.

use kasnak_core::{
    AppliqueParams, Colorway, Command, Design, Error, FillParams, Object, ObjectId, Path, Point, Rgb,
    RunParams, SatinParams, Shape, StitchKind, Thread,
};
use kasnak_engine::{Engine, ThreadChart};
use kasnak_tools::{ToolOptions, ToolOutput, call, definitions, design_context, instructions};
use serde_json::{Value, json};

const OPTS: ToolOptions = ToolOptions { vision: true, files: false };

fn rect(name: &str, x: f64, w: f64, thread: usize) -> Object {
    Object::new(
        Shape::Path { path: Path::rect(x, 0.0, w, 10.0) },
        StitchKind::Fill(FillParams::default()),
        thread,
    )
    .with_name(name)
}

fn t(hex: &str, name: &str) -> Thread {
    Thread::new(Rgb::from_hex(hex).unwrap(), name)
}

/// Red, Blue, Red (two blocks of Red), a palette of four (Green unused).
fn design() -> Design {
    let mut d = Design::new();
    d.palette =
        vec![t("#c8102e", "Red"), t("#0047ab", "Blue"), t("#00843d", "Green"), t("#ffcd00", "Yellow")];
    d.objects = vec![
        rect("A", 0.0, 10.0, 0),
        rect("B", 20.0, 10.0, 1),
        rect("C", 40.0, 10.0, 0),
        rect("D", 60.0, 10.0, 3),
    ];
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

fn with_colorway(mut d: Design) -> Design {
    d.colorways.push(Colorway {
        name: "Navy".into(),
        threads: vec![None, Some(t("#000080", "Navy"))],
        fabric_color: None,
    });
    d
}

// ----- definitions and guide ------------------------------------------------------------------

#[test]
fn k3_tools_are_defined() {
    let defs = definitions(&ToolOptions { vision: true, files: true });
    assert_eq!(defs.len(), 44, "{:?}", defs.iter().map(|d| &d.name).collect::<Vec<_>>());
    let has = |tool: &str, prop: &str| {
        defs.iter().find(|d| d.name == tool).unwrap().input_schema["properties"][prop].is_object()
    };
    for (tool, prop) in [
        ("edit_colorways", "threads"),
        ("edit_palette", "needles"),
        ("edit_palette", "loaded"),
        ("get_stats", "quantity"),
        ("export_design", "colorway"),
        ("export_design", "report"),
        ("export_design", "content"),
        ("open_file", "merge_same_color"),
        ("list_catalog", "to"),
        ("set_design_settings", "custom_machine"),
        ("set_design_settings", "fabric_color"),
        ("render_preview", "colorway"),
    ] {
        assert!(has(tool, prop), "{tool}.{prop}");
    }
    let g = instructions();
    for needle in ["edit_colorways", "suggest_needles", "shopping list", "worksheet", "custom_machine"] {
        assert!(g.contains(needle), "instructions miss {needle}");
    }
    let mut d = with_colorway(design());
    d.settings.needles = vec![1, 2];
    d.settings.fabric_color = Some(Rgb::new(10, 10, 10));
    let ctx = design_context(&d, &[]);
    for needle in [
        "0 'Navy' (1 thread changed)",
        "Needle map (palette index→needle): 0→1, 1→2",
        "fabric colour #0a0a0a",
    ] {
        assert!(ctx.contains(needle), "context misses {needle}: {ctx}");
    }
}

// ----- colorways ------------------------------------------------------------------------------

#[test]
fn colorway_ops_are_one_step_each() {
    let d = design();
    let (e, out) = one_step(&d, "edit_colorways", json!({"op": "add"}));
    assert_eq!(e.design().colorways[0].name, "Colourway 1");
    assert_eq!(e.undo_label(), Some("Add colourway 'Colourway 1'"));
    assert_eq!(result(&out)["colorway"], 0);

    // "Make a <chart> colourway": the used threads converted to the chart.
    let (e, out) = one_step(&d, "edit_colorways", json!({"op": "add", "chart": "kasnak-basic"}));
    let cw = &e.design().colorways[0];
    assert!(out.changes[0].contains("converted to"), "{:?}", out.changes);
    assert!(
        cw.threads.len() <= 4 && cw.threads.get(2).cloned().flatten().is_none(),
        "unused Green untouched"
    );

    let d1 = with_colorway(design());
    let (e, _) = one_step(&d1, "edit_colorways", json!({"op": "duplicate", "colorway": "navy"}));
    assert_eq!(e.design().colorways[1].name, "Navy copy");
    let (e, _) = one_step(&d1, "edit_colorways", json!({"op": "rename", "colorway": 0, "name": "Night"}));
    assert_eq!(e.design().colorways[0].name, "Night");
    let (e, out) = one_step(
        &d1,
        "edit_colorways",
        json!({"op": "set_threads", "colorway": "Navy", "threads": [
            {"palette_index": 0, "color": "#ffffff", "name": "White"}, {"palette_index": 1, "color": null}
        ]}),
    );
    let cw = &e.design().colorways[0];
    assert_eq!(cw.threads, vec![Some(t("#ffffff", "White"))], "slot 1 back to the main thread");
    assert_eq!(e.undo_label(), Some("Colourway threads (2)"));
    assert!(out.changes[0].contains("1: back to Blue"));
    let (e, _) = one_step(
        &d1,
        "edit_colorways",
        json!({"op": "set_fabric", "colorway": 0, "fabric_color": "#000000"}),
    );
    assert_eq!(e.design().colorways[0].fabric_color, Some(Rgb::new(0, 0, 0)));
    let (e, _) = one_step(&d1, "edit_colorways", json!({"op": "set_fabric", "fabric_color": "#ffffff"}));
    assert_eq!(
        e.design().settings.fabric_color,
        Some(Rgb::new(255, 255, 255)),
        "no colorway = the main fabric"
    );
    let (e, _) = one_step(&d1, "edit_colorways", json!({"op": "make_main", "colorway": 0}));
    assert_eq!(e.design().palette[1], t("#000080", "Navy"));
    assert_eq!(
        e.design().colorways[0].threads,
        vec![None, Some(t("#0047ab", "Blue"))],
        "the old palette is the colorway"
    );
    assert_eq!(e.undo_label(), Some("Make colourway 'Navy' the main colours"));
    let mut d2 = d1.clone();
    d2.colorways.push(Colorway { name: "Two".into(), ..Default::default() });
    let (e, _) = one_step(&d2, "edit_colorways", json!({"op": "move", "colorway": "Two", "to": 0}));
    assert_eq!(e.design().colorways[0].name, "Two");
    let (e, _) = one_step(&d1, "edit_colorways", json!({"op": "delete", "colorway": 0}));
    assert!(e.design().colorways.is_empty());
    assert_eq!(e.undo_label(), Some("Delete colourway 'Navy'"));

    let mut e = Engine::with_design(d1.clone());
    for args in [
        json!({"op": "rename", "colorway": 5, "name": "x"}),
        json!({"op": "rename", "colorway": "Nope", "name": "x"}),
        json!({"op": "set_threads", "colorway": 0, "threads": [{"palette_index": 9, "color": "#000000"}]}),
        json!({"op": "add", "chart": "no-such-chart"}),
        json!({"op": "paint"}),
    ] {
        let err = run(&mut e, "edit_colorways", args.clone()).expect_err(&format!("{args}"));
        assert!(matches!(err, Error::Invalid(_)));
    }
    assert_eq!(e.design(), &d1);
}

#[test]
fn colorways_and_needles_follow_palette_changes() {
    let mut d = with_colorway(design());
    d.colorways[0].threads = vec![None, Some(t("#000080", "Navy")), None, Some(t("#ffffff", "White"))];
    d.settings.machine = "generic-dst".into();
    d.settings.needles = vec![1, 2, 3, 4];
    // Removing unused Green (slot 2) moves Yellow 3 → 2: the colorway and needles follow.
    let (e, _) = one_step(&d, "edit_palette", json!({"op": "remove_unused"}));
    let s = e.design();
    assert_eq!(s.palette.len(), 3);
    assert_eq!(s.colorways[0].threads, vec![None, Some(t("#000080", "Navy")), Some(t("#ffffff", "White"))]);
    assert_eq!(s.settings.needles, vec![1, 2, 4]);
    assert_eq!(
        s.colorway_palette(Some(0))[s.objects[3].thread],
        t("#ffffff", "White"),
        "D stays white in Navy"
    );
}

// ----- palette tools: split, shuffle, convert, needles ----------------------------------------

#[test]
fn split_shuffle_convert() {
    let mut d = with_colorway(design());
    d.settings.machine = "generic-dst".into();
    d.settings.needles = vec![1, 2];
    let c = d.objects[2].id;
    // Default: the later colour block of Red (object C) gets the copy.
    let (e, out) = one_step(&d, "edit_palette", json!({"op": "split", "palette_index": 0}));
    let s = e.design();
    assert_eq!(s.palette.len(), 5);
    assert_eq!(s.palette[1], s.palette[0]);
    assert_eq!(s.object(c).unwrap().thread, 1);
    assert_eq!(s.objects[1].thread, 2, "Blue moved up one slot");
    assert_eq!(s.colorways[0].threads, vec![None, None, Some(t("#000080", "Navy"))]);
    assert_eq!(s.settings.needles, vec![1, 1, 2], "the copy keeps the needle");
    assert_eq!(e.undo_label(), Some("Split thread"));
    assert_eq!(result(&out)["new_palette_index"], 1);
    let mut e2 = Engine::with_design(d.clone());
    assert!(
        run(&mut e2, "edit_palette", json!({"op": "split", "palette_index": 1})).is_err(),
        "one object only"
    );

    let (e, _) = one_step(&d, "edit_palette", json!({"op": "shuffle"}));
    let (old, new) = (&d.palette, &e.design().palette);
    for slot in [0, 1, 3] {
        assert_ne!(old[slot], new[slot], "every used colour changes");
    }
    assert_eq!(old[2], new[2], "unused Green stays");
    assert_eq!(e.undo_label(), Some("Shuffle colours"));
    let (e, _) = one_step(&d, "edit_palette", json!({"op": "shuffle", "colorway": "Navy"}));
    assert_eq!(e.design().palette, d.palette, "a colorway shuffle keeps the palette");

    let (e, out) = one_step(&d, "edit_palette", json!({"op": "convert", "chart": "kasnak-basic"}));
    assert_eq!(e.design().settings.thread_chart.as_deref(), Some("kasnak-basic"));
    assert!(e.undo_label().unwrap().starts_with("Convert threads to "), "{:?}", out.changes);
    let (e, _) =
        one_step(&d, "edit_palette", json!({"op": "convert", "chart": "kasnak-basic", "colorway": 0}));
    assert_eq!(e.design().palette, d.palette);
}

#[test]
fn needle_map_set_and_suggest() {
    let mut d = design();
    let mut e = Engine::with_design(d.clone());
    let err = run(&mut e, "edit_palette", json!({"op": "needles", "needles": [1, 2]})).unwrap_err();
    assert!(err.to_string().contains("multi-needle"), "{err}");
    d.settings.machine = "generic-dst".into();
    let (e, _) = one_step(&d, "edit_palette", json!({"op": "needles", "needles": [3, 1, 0, 2]}));
    assert_eq!(e.design().settings.needles, vec![3, 1, 0, 2]);
    assert_eq!(e.undo_label(), Some("Needle map"));
    let (e, _) = one_step(
        &d,
        "edit_palette",
        json!({"op": "needles", "needles": [{"palette_index": 1, "needle": 5}]}),
    );
    assert_eq!(e.design().settings.needles, vec![0, 5]);
    // Blue is already on needle 4: it stays; Red and Yellow go to the empty needles.
    let (e, out) = one_step(
        &d,
        "edit_palette",
        json!({"op": "suggest_needles", "loaded": [null, null, "#00ff00", "#0047ab"]}),
    );
    let n = &e.design().settings.needles;
    assert_eq!(n[1], 4, "Blue kept");
    assert!(n[0] > 0 && n[3] > 0 && n[0] != n[3] && n[0] != 4);
    assert_eq!(result(&out)["plan"]["kept"], 1);
    let out = run(
        &mut Engine::with_design(d.clone()),
        "edit_palette",
        json!({"op": "suggest_needles", "apply": false}),
    )
    .unwrap();
    assert!(out.command.is_none(), "apply false = only the plan");
    assert!(
        run(&mut Engine::with_design(d.clone()), "edit_palette", json!({"op": "needles", "needles": [13]}))
            .is_err()
    );
}

// ----- design settings: custom machine, fabric colour -----------------------------------------

#[test]
fn custom_machine_and_fabric_colour() {
    let d = design();
    let (e, out) = one_step(
        &d,
        "set_design_settings",
        json!({"custom_machine": {"brand": "Acme", "model": "Six", "needles": 6, "formats": ["dst", "pes"], "max_stitch": 80,
            "hoops": [{"name": "Big", "width": 200, "height": 300}]}, "fabric_color": "#112233"}),
    );
    let s = &e.design().settings;
    let m = s.custom_machine.clone().unwrap();
    assert!(m.id.starts_with("user-"));
    assert_eq!((s.machine.as_str(), m.needles, m.max_stitch), (m.id.as_str(), 6, 50.0));
    assert_eq!(s.hoop.as_deref(), Some("200x300"), "a hoop of the new machine");
    assert_eq!(s.fabric_color, Some(Rgb::new(0x11, 0x22, 0x33)));
    assert!(result(&out)["notes"].to_string().contains("max_stitch"));
    assert_eq!(e.machine().needles, 6, "the engine uses the custom machine");
    let cat = result(
        &run(&mut Engine::with_design(e.design().clone()), "list_catalog", json!({"kind": "machines"}))
            .unwrap(),
    );
    assert!(
        cat["machines"].as_array().unwrap().iter().any(|m| m["custom"] == true && m["name"] == "Acme Six")
    );
    assert!(design_context(e.design(), &[]).contains("custom \"Acme Six\", 6 needles"));
    let with = e.design().clone();
    let (e, _) = one_step(&with, "set_design_settings", json!({"machine": "generic-dst"}));
    assert_eq!(e.design().settings.machine, "generic-dst");
    let (e2, _) = one_step(e.design(), "set_design_settings", json!({"machine": "Acme Six"}));
    assert_eq!(e2.design().settings.machine, m.id, "selected again by name");
    let (e, _) = one_step(&with, "set_design_settings", json!({"custom_machine": null}));
    assert!(e.design().settings.custom_machine.is_none());
    assert_eq!(e.design().settings.machine, kasnak_core::DesignSettings::default().machine);
    let mut e = Engine::with_design(d.clone());
    assert!(run(&mut e, "set_design_settings", json!({"custom_machine": {"formats": ["svg"]}})).is_err());
    assert!(
        run(&mut e, "set_design_settings", json!({"custom_machine": {"hoops": [{"width": 5, "height": 5}]}}))
            .is_err()
    );
    assert!(run(&mut e, "set_design_settings", json!({"fabric_color": "beige"})).is_err());
    assert_eq!(e.design(), &d);
}

// ----- reverse direction ----------------------------------------------------------------------

#[test]
fn reverse_lines_columns_and_areas() {
    let line = Object::new(
        Shape::Path {
            path: Path::polyline(
                &[Point::new(0.0, 0.0), Point::new(10.0, 0.0), Point::new(20.0, 5.0)],
                false,
            ),
        },
        StitchKind::Run(RunParams::default()),
        0,
    )
    .with_name("Line");
    let mut pinned = rect("Pinned", 0.0, 20.0, 0);
    pinned.entry = Some(Point::new(0.0, 0.0));
    pinned.exit = Some(Point::new(20.0, 10.0));
    let area = rect("Area", 40.0, 20.0, 0);
    let mut d = Design::new();
    d.objects = vec![line, pinned, area];
    let (e, out) = one_step(&d, "shape_objects", json!({"op": "reverse", "ids": ["Line", "Pinned", "Area"]}));
    let s = e.design();
    let Shape::Path { path } = &s.objects[0].shape else { panic!() };
    assert_eq!(path.subpaths[0].nodes[0].p, Point::new(20.0, 5.0));
    assert_eq!(
        (s.objects[1].entry, s.objects[1].exit),
        (Some(Point::new(20.0, 10.0)), Some(Point::new(0.0, 0.0)))
    );
    assert_eq!(s.objects[1].shape, d.objects[1].shape, "a pinned area keeps its path");
    assert!(
        s.objects[2].entry.is_some() && s.objects[2].exit.is_some(),
        "an area gets pins from its stitches"
    );
    assert_eq!(e.undo_label(), Some("Reverse sewing direction (3 objects)"));
    assert_eq!(out.changes.len(), 3);
}

// ----- statistics, exports, reports -----------------------------------------------------------

#[test]
fn thread_usage_and_shopping_list() {
    let d = with_colorway(design());
    let mut e = Engine::with_design(d.clone());
    let v = result(&run(&mut e, "get_stats", json!({})).unwrap());
    let rows = v["thread_usage"].as_array().unwrap();
    assert_eq!(rows.len(), 3, "Red, Blue, Yellow: {rows:?}");
    assert!(rows.iter().all(|r| r["top_m"].as_f64().unwrap() > 0.0 && r["bobbin_m"].as_f64().unwrap() > 0.0));
    assert!(v.get("shopping_list").is_none());
    let v = result(
        &run(&mut e, "get_stats", json!({"colorway": "Navy", "quantity": 50, "cone_m": 500, "waste": "20%"}))
            .unwrap(),
    );
    assert_eq!(v["colorway"], "Navy");
    assert!(v["thread_usage"].as_array().unwrap().iter().any(|r| r["name"] == "Navy"));
    let list = &v["shopping_list"];
    assert_eq!((list["quantity"].as_f64(), list["waste"].as_f64()), (Some(50.0), Some(0.2)));
    assert!(list["threads"].as_array().unwrap().iter().all(|l| l["cones"].as_u64().unwrap() >= 1));
    assert_eq!(e.design(), &d, "read-only");
}

#[test]
fn exports_in_colorways_vectors_and_reports() {
    let mut d = with_colorway(design());
    d.settings.machine = "generic-pes".into();
    let mut e = Engine::with_design(d.clone());
    let main = result(&run(&mut e, "export_design", json!({"format": "pes"})).unwrap());
    let navy = result(&run(&mut e, "export_design", json!({"format": "pes", "colorway": "Navy"})).unwrap());
    assert_ne!(main["base64"], navy["base64"], "the colorway's threads are written");
    assert!(navy["file_name"].as_str().unwrap().ends_with("Navy.pes"));
    for (format, content) in [("svg", "outlines"), ("svg", "stitches"), ("dxf", "outlines")] {
        let v = result(
            &run(&mut e, "export_design", json!({"format": format, "content": content, "mirror": true}))
                .unwrap(),
        );
        assert!(v["size_bytes"].as_u64().unwrap() > 0, "{format} {content}");
        assert_eq!(v["content"], content);
    }
    let err =
        run(&mut e, "export_design", json!({"format": "svg", "content": "applique_pieces"})).unwrap_err();
    assert!(matches!(err, Error::Invalid(_)), "no appliqué objects");
    let v = result(
        &run(&mut e, "export_design", json!({"format": "pdf", "report": "worksheet", "colorway": 0}))
            .unwrap(),
    );
    assert_eq!(v["format"], "pdf");
    assert!(v.get("base64").is_none() && v["note"].as_str().unwrap().contains("Print"));
    assert!(v["pages"].as_u64().unwrap() >= 1);
    for kind in ["approval", "placement"] {
        let v = result(
            &run(
                &mut e,
                "export_design",
                json!({"format": "pdf", "report": kind, "page": "letter", "language": "tr"}),
            )
            .unwrap(),
        );
        assert!(v["size_bytes"].as_u64().unwrap() > 1000, "{kind}");
    }
    assert!(run(&mut e, "export_design", json!({"format": "pdf", "report": "poster"})).is_err());
    assert!(run(&mut e, "export_design", json!({"format": "pes", "colorway": 3})).is_err());
    assert_eq!(e.design(), &d, "exports change nothing");
    assert!(!e.can_undo());
    // Appliqué cut pieces when there is an appliqué.
    let mut a = d.clone();
    a.objects[0].stitch = StitchKind::Applique(AppliqueParams::default());
    let mut e = Engine::with_design(a);
    let v = result(
        &run(&mut e, "export_design", json!({"format": "dxf", "content": "applique_pieces"})).unwrap(),
    );
    assert!(v["size_bytes"].as_u64().unwrap() > 0);
    // The preview renders a colorway too.
    let out = run(&mut e, "render_preview", json!({"colorway": "Navy", "size_px": 256})).unwrap();
    assert!(out.image_png.is_some());
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn reports_and_vectors_to_files_and_import_options() {
    let files = ToolOptions { vision: false, files: true };
    let dir = std::env::temp_dir().join(format!("kasnak-tools-k3-{}", ObjectId::new_v4().simple()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut d = design();
    d.settings.machine = "generic-dst".into();
    let mut e = Engine::with_design(d.clone());
    let pdf = dir.join("sheet.pdf");
    let v = call(
        &mut e,
        &[],
        "export_design",
        &json!({"format": "pdf", "report": "approval", "customer": "Ada", "path": pdf.to_string_lossy()}),
        &files,
    )
    .unwrap();
    assert!(std::fs::read(&pdf).unwrap().starts_with(b"%PDF"), "{}", v.text);
    let svg = dir.join("cut.svg");
    call(&mut e, &[], "export_design", &json!({"format": "svg", "path": svg.to_string_lossy()}), &files)
        .unwrap();
    assert!(std::fs::read_to_string(&svg).unwrap().contains("<svg"));
    // A machine file opened with import options: one step, and the report.
    let dst = dir.join("two_reds.dst");
    call(&mut e, &[], "export_design", &json!({"format": "dst", "path": dst.to_string_lossy()}), &files)
        .unwrap();
    let mut other = Engine::new();
    let before = other.design().clone();
    let out = call(
        &mut other,
        &[],
        "open_file",
        &json!({"path": dst.to_string_lossy(), "min_stitch": 0.5, "merge_same_color": true, "thread_chart": "kasnak-basic"}),
        &files,
    )
    .unwrap();
    let v = result(&out);
    assert!(v["import_report"].is_object(), "{v}");
    assert!(out.command.is_some());
    assert!(other.undo());
    assert_eq!(other.design(), &before);
    let err = call(
        &mut other,
        &[],
        "open_file",
        &json!({"path": dst.to_string_lossy(), "thread_chart": "nope"}),
        &files,
    )
    .unwrap_err();
    assert!(err.to_string().contains("unknown thread chart"), "{err}");
    std::fs::remove_dir_all(&dir).ok();
}

// ----- charts ------------------------------------------------------------------------------------

#[test]
fn user_charts_and_conversion_tables() {
    let d = design();
    let mut e = Engine::with_design(d.clone());
    e.set_user_charts(vec![ThreadChart {
        id: "user-my-stash".into(),
        name: "My stash".into(),
        threads: vec![t("#cc0000", "Stash red"), t("#0000aa", "Stash blue"), t("#ffff00", "Stash yellow")],
    }]);
    let v = result(&run(&mut e, "list_catalog", json!({"kind": "thread_charts"})).unwrap());
    assert!(
        v["thread_charts"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["id"] == "user-my-stash" && c["user"] == true)
    );
    let v = result(
        &run(&mut e, "list_catalog", json!({"kind": "thread_charts", "chart": "user-my-stash"})).unwrap(),
    );
    assert_eq!(v["total"], 3);
    let v =
        result(&run(&mut e, "list_catalog", json!({"kind": "conversion", "to": "user-my-stash"})).unwrap());
    let rows = v["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 3, "the used threads");
    assert_eq!(rows[0]["to"]["name"], "Stash red");
    let v = result(
        &run(
            &mut e,
            "list_catalog",
            json!({"kind": "conversion", "from": "kasnak-basic", "to": "user-my-stash"}),
        )
        .unwrap(),
    );
    assert!(!v["rows"].as_array().unwrap().is_empty());
    assert!(run(&mut e, "list_catalog", json!({"kind": "conversion", "to": "nope"})).is_err());
    // A user chart works for convert and as the design's chart.
    let out = run(&mut e, "edit_palette", json!({"op": "convert", "chart": "user-my-stash"})).unwrap();
    assert!(out.command.is_some());
    assert_eq!(e.design().palette[0].name, "Stash red");
    run(&mut e, "set_design_settings", json!({"thread_chart": "user-my-stash"})).unwrap();
}

#[test]
fn a_k3_session_replays_as_one_batch() {
    let mut d = design();
    d.settings.machine = "generic-dst".into();
    let mut e = Engine::with_design(d.clone());
    let mut commands: Vec<Command> = Vec::new();
    for (name, args) in [
        ("edit_colorways", json!({"op": "add", "name": "Navy"})),
        (
            "edit_colorways",
            json!({"op": "set_threads", "colorway": "Navy", "threads": [{"palette_index": 1, "color": "#000080"}]}),
        ),
        ("edit_palette", json!({"op": "suggest_needles"})),
        ("edit_palette", json!({"op": "split", "palette_index": 0})),
        ("edit_palette", json!({"op": "remove_unused"})),
        ("edit_colorways", json!({"op": "make_main", "colorway": 0})),
        ("set_design_settings", json!({"fabric_color": "#ffffff"})),
    ] {
        let out = run(&mut e, name, args.clone()).unwrap_or_else(|err| panic!("{name} {args}: {err}"));
        commands.extend(out.command);
    }
    let mut replay = d.clone();
    kasnak_engine::apply_command(&mut replay, Command::Batch { commands, label: "AI".into() }).unwrap();
    assert_eq!(&replay, e.design());
    // The colorway and the needle map survived every palette change consistently.
    let s = e.design();
    assert_eq!(s.colorways.len(), 1);
    assert_eq!(s.settings.needles.len(), s.palette.len().min(s.settings.needles.len()));
}

#[test]
fn dst_export_of_a_colorway_with_satin() {
    // DST has no colours: a colorway export still writes the same stitches.
    let mut d = with_colorway(design());
    d.objects[0].stitch = StitchKind::Satin(SatinParams::default());
    let mut e = Engine::with_design(d);
    assert!(run(&mut e, "export_design", json!({"format": "dst", "colorway": 0})).is_ok());
}
