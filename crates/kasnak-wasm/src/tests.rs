//! Native unit tests of the binding logic ([`EngineCore`], framing, limits).

use crate::core::{DocState, EngineCore, Limits, WebError, decode_frame, frame_pattern};
use kasnak_core::{
    CmdKind, Command, FillParams, Object, Path, Point, RunParams, Shape, StitchCmd, StitchKind,
    StitchPattern, Thread,
};

fn fill_square(x: f64, y: f64, size: f64) -> Object {
    Object::new(
        Shape::Path { path: Path::rect(x, y, size, size) },
        StitchKind::Fill(FillParams::default()),
        0,
    )
}

fn run_line(len: f64) -> Object {
    Object::new(
        Shape::Path { path: Path::polyline(&[Point::new(0.0, 0.0), Point::new(len, 0.0)], false) },
        StitchKind::Run(RunParams::default()),
        0,
    )
}

fn add(o: Object) -> String {
    serde_json::to_string(&Command::AddObject { object: o, index: None }).unwrap()
}

fn state(json: &str) -> DocState {
    serde_json::from_str(json).unwrap()
}

#[test]
fn doc_state_is_camel_case() {
    let core = EngineCore::new();
    let v: serde_json::Value = serde_json::from_str(&core.state_json().unwrap()).unwrap();
    for key in ["revision", "canUndo", "canRedo", "undoLabel", "redoLabel"] {
        assert!(v.get(key).is_some(), "missing {key} in {v}");
    }
    assert_eq!(v["canUndo"], false);
    assert!(v["undoLabel"].is_null());
}

#[test]
fn apply_undo_redo_revisions() {
    let mut core = EngineCore::new();
    let r0 = core.state().revision;
    let s1 = state(&core.apply_json(&add(fill_square(0.0, 0.0, 10.0))).unwrap());
    assert!(s1.revision > r0);
    assert!(s1.can_undo && !s1.can_redo);
    assert!(s1.undo_label.is_some());
    let s2 = state(&core.undo().unwrap());
    assert!(s2.revision > s1.revision && s2.can_redo);
    let s3 = state(&core.redo().unwrap());
    assert!(s3.revision > s2.revision);
    let design: serde_json::Value = serde_json::from_str(&core.design_json().unwrap()).unwrap();
    assert_eq!(design["objects"].as_array().unwrap().len(), 1);
    let s4 = state(&core.new_design().unwrap());
    assert!(!s4.can_undo);
}

#[test]
fn load_design_restores_document_without_history_or_limits() {
    let mut core = EngineCore::new();
    core.apply_json(&add(fill_square(0.0, 0.0, 10.0))).unwrap();
    core.apply_json(&add(run_line(20.0))).unwrap();
    let json = core.design_json().unwrap();

    let mut fresh = EngineCore::new();
    fresh.set_limits(Limits { max_stitches: Some(1), max_objects: Some(1) });
    let s = state(&fresh.load_design_json(&json).unwrap());
    assert!(!s.can_undo && !s.can_redo);
    assert_eq!(fresh.design_json().unwrap(), json);
    assert_eq!(fresh.limits().max_objects, Some(1), "limits survive the reload");
    assert!(decode_frame(&fresh.pattern_frame().unwrap()).is_ok());
    assert_eq!(fresh.load_design_json("{oops").unwrap_err().name, "ParseError");
}

#[test]
fn bad_input_gives_readable_errors() {
    let mut core = EngineCore::new();
    let e = core.apply_json("{not json").unwrap_err();
    assert_eq!(e.name, "ParseError");
    assert!(e.message.contains("command"), "{e}");
    let e = core.object_stitches("nope").unwrap_err();
    assert_eq!(e.name, "ParseError");
    let e = core.object_stitches("00000000-0000-4000-8000-000000000000").unwrap_err();
    assert_eq!(e.name, "InvalidInputError");
    let e = core.export_machine("xyz").unwrap_err();
    assert_eq!(e.name, "UnsupportedError");
    let e = core.open_file("notes.txt", b"hello").unwrap_err();
    assert_eq!(e.name, "UnsupportedError");
}

#[test]
fn frame_round_trip() {
    let pattern = StitchPattern {
        commands: vec![
            StitchCmd::new(1.0, 2.0, CmdKind::Stitch),
            StitchCmd::new(3.0, 4.0, CmdKind::ColorChange),
            StitchCmd::new(5.0, 6.0, CmdKind::Stitch),
            StitchCmd::new(5.0, 6.0, CmdKind::End),
        ],
        threads: vec![
            Thread { name: "Red".into(), ..Thread::default() },
            Thread { name: "Blue".into(), ..Thread::default() },
        ],
        name: String::new(),
    };
    let rev = (7u64 << 32) | 42;
    let bytes = frame_pattern(rev, &pattern).unwrap();
    let f = decode_frame(&bytes).unwrap();
    assert_eq!(f.revision, rev);
    assert_eq!(f.commands.len(), 4 * 12);
    assert_eq!(f.commands, kasnak_engine::encode_commands(&pattern.commands).as_slice());
    // third command: block 1, kind 0
    let flags = u32::from_le_bytes(f.commands[32..36].try_into().unwrap());
    assert_eq!(flags, 1 << 8);
    let threads: Vec<Thread> = serde_json::from_str(f.threads_json).unwrap();
    assert_eq!(threads.len(), 2);
    assert_eq!(threads[1].name, "Blue");
    // corrupted frames are rejected
    assert!(decode_frame(&bytes[..bytes.len() - 1]).is_err());
    let mut bad = bytes.clone();
    bad[0] = b'X';
    assert!(decode_frame(&bad).is_err());
}

#[test]
fn pattern_preview_and_analysis() {
    let mut core = EngineCore::new();
    let sq = fill_square(-5.0, -5.0, 10.0);
    let id = sq.id;
    core.apply_json(&add(sq)).unwrap();
    let rev = core.state().revision;

    let bytes = core.pattern_frame().unwrap();
    let f = decode_frame(&bytes).unwrap();
    assert_eq!(f.revision, rev);
    assert!(!f.commands.is_empty());
    let threads: Vec<Thread> = serde_json::from_str(f.threads_json).unwrap();
    assert!(!threads.is_empty());

    // preview does not change the document
    let preview = core.preview_pattern_frame(&add(fill_square(20.0, 0.0, 10.0))).unwrap();
    let pf = decode_frame(&preview).unwrap();
    assert_eq!(pf.revision, rev);
    assert!(pf.commands.len() > f.commands.len());
    assert_eq!(core.state().revision, rev);

    let obj = core.object_stitches(&id.to_string()).unwrap();
    assert!(!obj.is_empty() && obj.len().is_multiple_of(12));

    let stats: serde_json::Value = serde_json::from_str(&core.stats_json().unwrap()).unwrap();
    assert_eq!(stats["object_count"], 1);
    assert!(stats["stitch_count"].as_u64().unwrap() > 0);

    let bounds: serde_json::Value = serde_json::from_str(&core.object_bounds_json().unwrap()).unwrap();
    assert!(bounds.get(id.to_string()).is_some(), "{bounds}");

    let hit: Option<String> = serde_json::from_str(&core.hit_test_json(0.0, 0.0, 0.5).unwrap()).unwrap();
    assert_eq!(hit, Some(id.to_string()));
    let miss: Option<String> = serde_json::from_str(&core.hit_test_json(100.0, 100.0, 0.5).unwrap()).unwrap();
    assert_eq!(miss, None);

    let inside: Vec<String> =
        serde_json::from_str(&core.objects_in_rect_json(-20.0, -20.0, 20.0, 20.0).unwrap()).unwrap();
    assert_eq!(inside, vec![id.to_string()]);

    let outlines: serde_json::Value =
        serde_json::from_str(&core.object_outlines_json(&id.to_string()).unwrap()).unwrap();
    assert!(outlines.is_array());

    let warnings: serde_json::Value = serde_json::from_str(&core.validate_json().unwrap()).unwrap();
    assert!(warnings.is_array());
}

/// Unwrap a result, or end the test early when a dependency (another team's crate) still
/// returns `NotImplemented` for this feature.
macro_rules! ok_or_skip {
    ($e:expr) => {
        match $e {
            Ok(v) => v,
            Err(e) if e.name == "NotImplementedError" => {
                eprintln!("skipped (dependency not implemented yet): {e}");
                return;
            }
            Err(e) => panic!("{e}"),
        }
    };
}

fn two_objects() -> EngineCore {
    let mut core = EngineCore::new();
    core.apply_json(&add(fill_square(0.0, 0.0, 12.0))).unwrap();
    core.apply_json(&add(run_line(30.0))).unwrap();
    core
}

#[test]
fn kas_round_trip() {
    let mut core = two_objects();
    let kas = ok_or_skip!(core.save_kas());
    assert!(!kas.is_empty());
    // .kas replaces the document and clears history
    let mut other = EngineCore::new();
    let ids: Vec<String> = serde_json::from_str(&ok_or_skip!(other.open_file("copy.KAS", &kas))).unwrap();
    assert_eq!(ids.len(), 2);
    assert!(!other.state().can_undo);
}

#[test]
fn render_png_partial_options() {
    let mut core = two_objects();
    let png = ok_or_skip!(core.render_png(r#"{"width_px": 64, "height_px": 64}"#));
    assert_eq!(&png[1..4], b"PNG");
    assert!(core.render_png("").is_ok());
    assert_eq!(core.render_png("{bad").unwrap_err().name, "ParseError");
}

#[test]
fn export_and_reopen_machine_file() {
    let mut core = two_objects();
    let dst = ok_or_skip!(core.export_machine("DST"));
    assert!(dst.len() > 512, "DST has a 512-byte header");
    // machine files are added as stitch objects (one undo step)
    let mut viewer = EngineCore::new();
    let ids: Vec<String> = serde_json::from_str(&ok_or_skip!(viewer.open_file("design.dst", &dst))).unwrap();
    assert!(!ids.is_empty());
    assert!(viewer.state().can_undo);
}

#[test]
fn svg_import() {
    let mut core = EngineCore::new();
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="40mm" height="20mm" viewBox="0 0 40 20">
        <rect x="2" y="2" width="16" height="16" fill="#cc0000"/>
        <circle cx="30" cy="10" r="8" fill="#0000cc"/></svg>"##;
    assert_eq!(core.import_svg(svg, "{bad").unwrap_err().name, "ParseError");
    let ids: Vec<String> =
        serde_json::from_str(&ok_or_skip!(core.import_svg(svg, r#"{"center": true}"#))).unwrap();
    assert!(!ids.is_empty());
    assert!(core.import_svg("<svg", "").is_err());
}

#[test]
fn catalogs_and_fonts() {
    let machines: serde_json::Value = serde_json::from_str(&EngineCore::machines_json().unwrap()).unwrap();
    assert!(!machines.as_array().unwrap().is_empty());
    let fabrics: serde_json::Value = serde_json::from_str(&EngineCore::fabrics_json().unwrap()).unwrap();
    assert!(!fabrics.as_array().unwrap().is_empty());
    let charts: serde_json::Value = serde_json::from_str(&EngineCore::thread_charts_json().unwrap()).unwrap();
    assert!(charts.is_array());
    let core = EngineCore::new();
    let fonts: serde_json::Value = serde_json::from_str(&core.fonts_json().unwrap()).unwrap();
    assert!(fonts["builtin"].is_array());
    assert_eq!(fonts["system"].as_array().unwrap().len(), 0);
}

#[test]
fn object_limit_refuses_growth_only() {
    let mut core = EngineCore::new();
    core.set_limits(Limits { max_stitches: None, max_objects: Some(2) });
    let a = fill_square(0.0, 0.0, 5.0);
    let a_id = a.id;
    core.apply_json(&add(a)).unwrap();
    core.apply_json(&add(fill_square(10.0, 0.0, 5.0))).unwrap();
    let rev = core.state().revision;
    let e = core.apply_json(&add(fill_square(20.0, 0.0, 5.0))).unwrap_err();
    assert_eq!(e.name, WebError::LIMIT);
    assert!(e.message.contains("up to 2 objects"), "{e}");
    assert_eq!(core.state().revision, rev, "refused change must not touch the document");

    // a batch that removes one and adds one keeps the count: allowed
    let batch = Command::Batch {
        commands: vec![
            Command::RemoveObjects { ids: vec![a_id] },
            Command::AddObject { object: fill_square(30.0, 0.0, 5.0), index: None },
        ],
        label: "Replace".into(),
    };
    core.apply_json(&serde_json::to_string(&batch).unwrap()).unwrap();

    // a design opened over the limit can still shrink and be edited
    core.set_limits(Limits { max_stitches: None, max_objects: Some(1) });
    let warnings = core.validate_json().unwrap();
    assert!(warnings.contains("web_object_limit"), "{warnings}");
    let ids: Vec<String> =
        serde_json::from_str::<serde_json::Value>(&core.design_json().unwrap()).unwrap()["objects"]
            .as_array()
            .unwrap()
            .iter()
            .map(|o| o["id"].as_str().unwrap().to_string())
            .collect();
    let remove = serde_json::json!({ "type": "remove_objects", "ids": [ids[0]] });
    core.apply_json(&remove.to_string()).unwrap();
}

#[test]
fn stitch_limit_refuses_growth_only() {
    let mut core = EngineCore::new();
    core.apply_json(&add(fill_square(0.0, 0.0, 20.0))).unwrap();
    let count =
        serde_json::from_str::<serde_json::Value>(&core.stats_json().unwrap()).unwrap()["stitch_count"]
            .as_u64()
            .unwrap() as usize;
    assert!(count > 10);
    // the current design is over the limit: viewing works, growth is refused
    core.set_limits(Limits { max_stitches: Some(count / 2), max_objects: None });
    let rev = core.state().revision;
    let e = core.apply_json(&add(fill_square(30.0, 0.0, 10.0))).unwrap_err();
    assert_eq!(e.name, WebError::LIMIT);
    assert!(e.message.contains("stitches"), "{e}");
    assert_eq!(core.state().revision, rev);
    assert!(core.validate_json().unwrap().contains("web_stitch_limit"));
    // non-stitch changes are fine
    let meta = serde_json::json!({ "type": "set_meta", "meta": { "name": "x", "author": "", "notes": "", "created": null, "modified": null } });
    core.apply_json(&meta.to_string()).unwrap();
    // under a generous limit everything works
    core.set_limits(Limits { max_stitches: Some(1_000_000), max_objects: None });
    core.apply_json(&add(fill_square(30.0, 0.0, 10.0))).unwrap();
}

#[test]
fn web_error_from_core_error() {
    let e: WebError = kasnak_core::Error::Parse("bad".into()).into();
    assert_eq!(e.name, "ParseError");
    assert_eq!(e.message, "parse error: bad");
    assert_eq!(e.to_string(), "ParseError: parse error: bad");
}

// ----- agent tools (WebMCP) ---------------------------------------------------------------

mod tools {
    use super::*;
    use crate::tools::{WebToolOutput, base64_encode, parse_tool_options};
    use kasnak_tools::ToolOutput;

    #[test]
    fn base64_vectors() {
        assert_eq!(base64_encode(b""), "");
        assert_eq!(base64_encode(b"f"), "Zg==");
        assert_eq!(base64_encode(b"fo"), "Zm8=");
        assert_eq!(base64_encode(b"foo"), "Zm9v");
        assert_eq!(base64_encode(b"foobar"), "Zm9vYmFy");
        assert_eq!(base64_encode(&[0xff, 0xfe, 0x00]), "//4A");
    }

    #[test]
    fn options_never_offer_file_tools() {
        let o = parse_tool_options(r#"{"vision": true, "files": true}"#).unwrap();
        assert!(o.vision && !o.files);
        assert!(!parse_tool_options("").unwrap().vision);
        assert_eq!(parse_tool_options("{bad").unwrap_err().name, "ParseError");
        let core = EngineCore::new();
        let with_files: serde_json::Value =
            serde_json::from_str(&core.tool_definitions_json(r#"{"vision": true, "files": true}"#).unwrap())
                .unwrap();
        let without: serde_json::Value =
            serde_json::from_str(&core.tool_definitions_json(r#"{"vision": true}"#).unwrap()).unwrap();
        assert!(with_files.is_array());
        assert_eq!(with_files, without);
    }

    #[test]
    fn unknown_tool_lists_available_tools() {
        let mut core = EngineCore::new();
        let e = core.call_tool_json("no_such_tool", "{}", "[]", "").unwrap_err();
        assert_eq!(e.name, "InvalidInputError");
        assert!(e.message.contains("unknown tool `no_such_tool`"), "{e}");
        assert_eq!(core.call_tool_json("x", "{bad", "[]", "").unwrap_err().name, "ParseError");
        assert_eq!(core.call_tool_json("x", "{}", "[\"nope\"]", "").unwrap_err().name, "ParseError");
    }

    /// Every read-only tool without required arguments runs and leaves the document unchanged
    /// (vacuous until kasnak-tools defines tools).
    #[test]
    fn read_only_tools_do_not_change_the_document() {
        let mut core = EngineCore::new();
        core.apply_json(&add(fill_square(0.0, 0.0, 10.0))).unwrap();
        let defs: Vec<kasnak_tools::ToolDef> =
            serde_json::from_str(&core.tool_definitions_json(r#"{"vision": true}"#).unwrap()).unwrap();
        for d in defs.iter().filter(|d| d.read_only) {
            let required = d.input_schema.get("required").and_then(|r| r.as_array()).map_or(0, |r| r.len());
            if required > 0 {
                continue;
            }
            let rev = core.state().revision;
            match core.call_tool_json(&d.name, "{}", "[]", r#"{"vision": true}"#) {
                Ok(json) => {
                    let out: WebToolOutput = serde_json::from_str(&json).unwrap();
                    assert!(!out.changed, "{} changed the document", d.name);
                    assert_eq!(out.revision, rev);
                }
                Err(e) => assert_ne!(e.name, "LimitError", "{}: {e}", d.name),
            }
            assert_eq!(core.state().revision, rev, "{}", d.name);
        }
    }

    /// A fake mutating tool: adds `object` with one command, like kasnak-tools does.
    fn adding_tool(object: Object) -> impl Fn(&mut kasnak_engine::Engine) -> kasnak_core::Result<ToolOutput> {
        move |engine| {
            let cmd = Command::AddObject { object: object.clone(), index: None };
            engine.apply(cmd.clone())?;
            Ok(ToolOutput { text: "added".into(), command: Some(cmd), ..Default::default() })
        }
    }

    #[test]
    fn mutating_tool_is_one_undo_step_on_the_live_engine() {
        let mut core = EngineCore::new();
        let rev = core.state().revision;
        let out = core.run_mutating(adding_tool(fill_square(0.0, 0.0, 10.0))).unwrap();
        assert_eq!(out.text, "added");
        let s = core.state();
        assert_eq!(s.revision, rev + 1, "exactly one apply on the live engine");
        assert_eq!(s.undo_label.as_deref(), Some("Add object"));
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&core.design_json().unwrap()).unwrap()["objects"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        core.undo().unwrap();
        assert!(!core.state().can_undo);
    }

    #[test]
    fn mutating_tool_respects_web_limits() {
        let mut core = EngineCore::new();
        core.set_limits(Limits { max_stitches: None, max_objects: Some(1) });
        core.run_mutating(adding_tool(fill_square(0.0, 0.0, 5.0))).unwrap();
        let rev = core.state().revision;
        let e = core.run_mutating(adding_tool(fill_square(10.0, 0.0, 5.0))).unwrap_err();
        assert_eq!(e.name, WebError::LIMIT);
        assert_eq!(core.state().revision, rev, "nothing applied");
    }

    #[test]
    fn tools_without_commands_run_on_the_live_engine() {
        let mut core = EngineCore::new();
        // changes the document but reports no command (contract violation): re-run live
        let sneaky = |engine: &mut kasnak_engine::Engine| {
            engine.apply(Command::AddObject { object: run_line(5.0), index: None })?;
            Ok(ToolOutput { text: "sneaky".into(), ..Default::default() })
        };
        let rev = core.state().revision;
        core.run_mutating(sneaky).unwrap();
        assert_eq!(core.state().revision, rev + 1);
        // no change at all: nothing happens
        let noop =
            |_: &mut kasnak_engine::Engine| Ok(ToolOutput { text: "noop".into(), ..Default::default() });
        core.run_mutating(noop).unwrap();
        assert_eq!(core.state().revision, rev + 1);
        // a failing tool applies nothing
        let failing = |_: &mut kasnak_engine::Engine| -> kasnak_core::Result<ToolOutput> {
            Err(kasnak_core::Error::Invalid("angle must be 0..180".into()))
        };
        let e = core.run_mutating(failing).unwrap_err();
        assert_eq!(e.name, "InvalidInputError");
        assert!(e.message.contains("angle must be"));
        assert_eq!(core.state().revision, rev + 1);
    }

    #[test]
    fn history_tools_work_on_the_live_engine_under_limits() {
        let mut core = EngineCore::new();
        core.set_limits(Limits { max_stitches: Some(30_000), max_objects: Some(50) });
        core.run_mutating(adding_tool(fill_square(0.0, 0.0, 5.0))).unwrap();
        let undo = |engine: &mut kasnak_engine::Engine| {
            engine.undo();
            Ok(ToolOutput { text: "undone".into(), ..Default::default() })
        };
        let rev = core.state().revision;
        core.run_mutating(undo).unwrap();
        assert!(core.state().revision > rev);
        assert!(!core.state().can_undo, "undo happened on the live history");
    }

    fn call(core: &mut EngineCore, name: &str, args: serde_json::Value) -> Result<WebToolOutput, WebError> {
        core.call_tool_json(name, &args.to_string(), "[]", r#"{"vision": true}"#)
            .map(|json| serde_json::from_str(&json).unwrap())
    }

    fn object_count(core: &EngineCore) -> usize {
        serde_json::from_str::<serde_json::Value>(&core.design_json().unwrap()).unwrap()["objects"]
            .as_array()
            .unwrap()
            .len()
    }

    /// The real kasnak-tools set through the web bridge (skipped while it has no tools).
    #[test]
    fn real_tools_through_the_bridge() {
        let mut core = EngineCore::new();
        core.set_limits(Limits { max_stitches: Some(30_000), max_objects: Some(1) });
        let defs = kasnak_tools::definitions(&parse_tool_options(r#"{"vision": true}"#).unwrap());
        let has = |n: &str| defs.iter().any(|d| d.name == n);
        if !has("add_shape") {
            eprintln!("skipped: kasnak-tools has no add_shape yet");
            return;
        }
        assert!(
            defs.iter().all(|d| d.name != "open_file" && d.name != "save_design"),
            "no file tools on the web"
        );

        // mutating: one undo step with the command's label
        let rev = core.state().revision;
        let out = call(
            &mut core,
            "add_shape",
            serde_json::json!({"shape": "ellipse", "width": 20, "stitch": "satin"}),
        )
        .unwrap();
        assert!(out.changed && out.command.is_some(), "{out:?}");
        assert_eq!(out.revision, rev + 1);
        assert_eq!(out.label.as_deref(), core.state().undo_label.as_deref());
        assert_eq!(object_count(&core), 1);

        // limits: a second object is refused and nothing changes
        let e = call(&mut core, "add_shape", serde_json::json!({"shape": "rect"})).unwrap_err();
        assert_eq!(e.name, WebError::LIMIT, "{e}");
        assert_eq!(core.state().revision, rev + 1);

        // bad arguments: a message for the model, nothing applied
        let e = call(&mut core, "add_shape", serde_json::json!({"shape": "blob"})).unwrap_err();
        assert!(!e.message.is_empty());
        assert_eq!(core.state().revision, rev + 1);

        // read-only tools
        let d = call(&mut core, "get_design", serde_json::json!({})).unwrap();
        assert!(!d.changed && !d.text.is_empty());
        if has("render_preview") {
            let p = call(&mut core, "render_preview", serde_json::json!({"size_px": 256})).unwrap();
            assert!(p.image_png_base64.as_deref().unwrap_or("").starts_with("iVBORw0K"), "PNG as base64");
            assert!(!p.changed);
        }
        if has("export_design") {
            let x = call(&mut core, "export_design", serde_json::json!({"format": "dst"})).unwrap();
            assert!(!x.changed && x.text.len() > 100, "base64 export: {}", &x.text[..x.text.len().min(120)]);
        }

        // undo / redo tools: no command, but the revision moves (→ document event)
        if has("undo") && has("redo") {
            let u = call(&mut core, "undo", serde_json::json!({})).unwrap();
            assert!(u.changed && u.command.is_none() && u.label.is_some(), "{u:?}");
            assert_eq!(object_count(&core), 0);
            let r = call(&mut core, "redo", serde_json::json!({})).unwrap();
            assert!(r.changed);
            assert_eq!(object_count(&core), 1);
        }
    }
}

#[test]
fn assets_and_emb() {
    let mut core = EngineCore::new();
    core.apply_json(&add(fill_square(0.0, 0.0, 10.0))).unwrap();
    let png = match core.render_png(r#"{"width_px": 32, "height_px": 32}"#) {
        Ok(p) => p,
        Err(e) if e.name == "NotImplementedError" => return,
        Err(e) => panic!("{e}"),
    };
    let name = core.put_asset(&png, "trace.png").unwrap();
    assert!(name.ends_with(".png"), "{name}");
    assert_eq!(core.put_asset(&png, "again.png").unwrap(), name, "content-addressed");
    assert_eq!(core.get_asset(&name).unwrap(), png);
    assert_eq!(core.get_asset("backdrop-nope.png").unwrap_err().name, "InvalidInputError");
    assert_eq!(core.put_asset(b"not an image", "x.png").unwrap_err().name, "InvalidInputError");
    // EMB: garbage is refused with a readable error (vendor design data is never read)
    let e = EngineCore::read_emb(b"definitely not an emb file").unwrap_err();
    assert!(!e.message.is_empty());
}
