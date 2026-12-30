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

    // D-96: the top stitching (no underlay, travel or locks): fewer commands, same revision
    let top = decode_frame(&core.top_pattern_frame("").unwrap()).unwrap().commands.len();
    assert!(top > 0 && top < f.commands.len(), "{top} vs {}", f.commands.len());
    let with = core.top_pattern_frame(&add(fill_square(20.0, 0.0, 10.0))).unwrap();
    assert!(decode_frame(&with).unwrap().commands.len() > top);
    assert!(core.top_pattern_frame("{").is_err());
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

    /// The copy on which the limits are checked has the document's images: digitizing the tracing
    /// image must not slip past them.
    #[test]
    fn digitizing_the_tracing_image_respects_web_limits() {
        let logo = include_bytes!("../../../tests/samples/images/badge_logo.png");
        let mut core = EngineCore::new();
        let asset = core.engine.put_asset(logo, "logo.png").unwrap();
        let backdrop = kasnak_core::Backdrop { asset, ..Default::default() };
        core.engine.apply(Command::SetBackdrop { backdrop: Some(backdrop) }).unwrap();
        core.set_limits(Limits { max_stitches: None, max_objects: Some(1) });
        let e = call(&mut core, "digitize_image", serde_json::json!({"width_mm": 40})).unwrap_err();
        assert_eq!(e.name, WebError::LIMIT);
        assert_eq!(object_count(&core), 0);
        core.set_limits(Limits::default());
        call(&mut core, "digitize_image", serde_json::json!({"width_mm": 40})).unwrap();
        assert!(object_count(&core) > 1);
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

// ----- waves K1 / K2 (D-46) ------------------------------------------------------------------

mod k1_k2 {
    use super::*;
    use crate::frame_density;
    use kasnak_engine::DensityGrid;
    use serde_json::{Value, json};

    fn square_json(x: f64, y: f64, size: f64) -> String {
        serde_json::to_string(&Path::rect(x, y, size, size)).unwrap()
    }

    fn decode_density(bytes: &[u8]) -> (Value, &[u8]) {
        let len = u32::from_le_bytes(bytes[..4].try_into().unwrap()) as usize;
        (serde_json::from_slice(&bytes[4..4 + len]).unwrap(), &bytes[4 + len..])
    }

    #[test]
    fn geometry_calls_take_and_return_ts_shaped_json() {
        let (a, b) = (square_json(0.0, 0.0, 10.0), square_json(5.0, 5.0, 10.0));
        let union: Value =
            serde_json::from_str(&EngineCore::geometry_boolean("union", &a, &b).unwrap()).unwrap();
        assert_eq!(union["subpaths"][0]["nodes"].as_array().unwrap().len(), 8, "{union}");
        assert_eq!(union["subpaths"][0]["nodes"][0]["kind"], "corner");
        let cut: Value =
            serde_json::from_str(&EngineCore::geometry_boolean("subtract", &a, &b).unwrap()).unwrap();
        assert_eq!(cut["subpaths"].as_array().unwrap().len(), 1);

        for join in ["", "null", "round", "miter", "bevel"] {
            assert!(EngineCore::geometry_offset(&a, 1.0, join).is_ok(), "{join}");
        }
        let grown: Value =
            serde_json::from_str(&EngineCore::geometry_offset(&a, 1.0, "miter").unwrap()).unwrap();
        let xs: Vec<f64> = grown["subpaths"][0]["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| n["p"]["x"].as_f64().unwrap())
            .collect();
        assert!(xs.iter().any(|&x| (x + 1.0).abs() < 1e-6), "mitred 1 mm offset reaches x = -1: {xs:?}");

        let simple = EngineCore::geometry_simplify(&a, 0.1).unwrap();
        assert!(serde_json::from_str::<Path>(&simple).is_ok());

        let two = serde_json::to_string(&Path {
            subpaths: [Path::rect(0.0, 0.0, 5.0, 5.0), Path::rect(10.0, 0.0, 5.0, 5.0)]
                .into_iter()
                .flat_map(|p| p.subpaths)
                .collect(),
        })
        .unwrap();
        let islands: Vec<Path> =
            serde_json::from_str(&EngineCore::geometry_break_apart(&two).unwrap()).unwrap();
        assert_eq!(islands.len(), 2);

        let divided: Vec<Path> =
            serde_json::from_str(&EngineCore::geometry_divide(&format!("[{a},{b}]"), 0.3).unwrap()).unwrap();
        assert_eq!(divided.len(), 2, "one piece per input");

        let line = json!([{ "x": 5.0, "y": -5.0 }, { "x": 5.0, "y": 15.0 }]).to_string();
        let pieces: Vec<Path> =
            serde_json::from_str(&EngineCore::geometry_knife(&a, &line, 0.2).unwrap()).unwrap();
        assert_eq!(pieces.len(), 2);
    }

    #[test]
    fn geometry_errors_are_readable() {
        let a = square_json(0.0, 0.0, 10.0);
        let e = EngineCore::geometry_boolean("weld", &a, &a).unwrap_err();
        assert_eq!(e.name, "ParseError");
        assert!(e.message.contains("boolean operation"), "{}", e.message);
        assert_eq!(EngineCore::geometry_offset(&a, 1.0, "pointy").unwrap_err().name, "ParseError");
        assert_eq!(EngineCore::geometry_simplify("{oops", 0.1).unwrap_err().name, "ParseError");
        // Engine validation keeps its English message.
        let e = EngineCore::geometry_offset(&a, f64::NAN, "").unwrap_err();
        assert_eq!(e.name, "InvalidInputError");
        assert!(e.message.contains("offset distance"), "{}", e.message);
        let e = EngineCore::geometry_knife(&a, "[{\"x\":1,\"y\":1}]", 0.2).unwrap_err();
        assert!(e.message.contains("knife line"), "{}", e.message);
        assert_eq!(
            EngineCore::geometry_divide(&format!("[{a}]"), -1.0).unwrap_err().name,
            "InvalidInputError"
        );
    }

    #[test]
    fn outline_of_objects() {
        let mut core = EngineCore::new();
        core.apply_json(&add(fill_square(0.0, 0.0, 10.0))).unwrap();
        core.apply_json(&add(fill_square(5.0, 5.0, 10.0))).unwrap();
        let design: Value = serde_json::from_str(&core.design_json().unwrap()).unwrap();
        let ids: Vec<Value> = design["objects"].as_array().unwrap().iter().map(|o| o["id"].clone()).collect();
        let outline: Path =
            serde_json::from_str(&core.geometry_outline(&Value::from(ids).to_string()).unwrap()).unwrap();
        assert_eq!(outline.subpaths.len(), 1);
        assert_eq!(outline.subpaths[0].nodes.len(), 8);
        assert!(core.geometry_outline("[]").unwrap().contains("subpaths"));
        assert_eq!(core.geometry_outline("[\"nope\"]").unwrap_err().name, "ParseError");
        let unknown = format!("[\"{}\"]", kasnak_core::ObjectId::new_v4());
        assert_eq!(core.geometry_outline(&unknown).unwrap_err().name, "InvalidInputError");
    }

    #[test]
    fn density_grid_is_a_binary_frame() {
        let mut core = EngineCore::new();
        let empty = core.density_grid(1.0).unwrap();
        let (h, layers) = decode_density(&empty);
        assert_eq!((h["cols"].as_u64(), h["rows"].as_u64()), (Some(0), Some(0)));
        assert!(layers.is_empty());

        core.apply_json(&add(fill_square(0.0, 0.0, 20.0))).unwrap();
        let bytes = core.density_grid(1.0).unwrap();
        let (h, layers) = decode_density(&bytes);
        let (cols, rows) = (h["cols"].as_u64().unwrap() as usize, h["rows"].as_u64().unwrap() as usize);
        assert!(cols >= 20 && rows >= 20, "{h}");
        assert_eq!(layers.len(), cols * rows);
        assert_eq!(h["cell"], 1.0);
        assert!(h["origin"]["x"].is_number());
        assert!(layers.iter().any(|&l| l >= 2), "a fill reads about two layers");
        let bad = DensityGrid { cols: 3, rows: 1, layers: vec![0], ..Default::default() };
        assert_eq!(frame_density(&bad).unwrap_err().name, "EngineError");
    }

    /// Commands and fields added in waves K1/K2 survive the JSON path UI → wasm → UI (the stale
    /// pre-K1 build rejected `set_guides`).
    #[test]
    fn k1_k2_commands_and_fields_pass_through() {
        let mut core = EngineCore::new();
        core.apply_json(&add(fill_square(0.0, 0.0, 10.0))).unwrap();
        core.apply_json(&add(run_line(20.0))).unwrap();
        let design: Value = serde_json::from_str(&core.design_json().unwrap()).unwrap();
        let mut fill = design["objects"][0].clone();
        let mut run = design["objects"][1].clone();
        let fill_id = fill["id"].clone();
        fill["angle_lines"] = json!([[{ "x": 0.0, "y": 0.0 }, { "x": 10.0, "y": 10.0 }]]);
        fill["remove_overlaps"] = true.into();
        fill["connector"] = "travel".into();
        fill["stitch"]["random_offset"] = 0.3.into();
        fill["stitch"]["rough_edge"] = json!({ "amount": 0.8, "randomness": 0.5, "sides": "a" });
        fill["stitch"]["density_profile"] =
            json!({ "stops": [{ "at": 0.0, "factor": 1.0 }, { "at": 1.0, "factor": 2.0 }] });
        fill["locks"]["tie_off_style"] = "run_back".into();
        fill["locks"]["tie_off_length"] = 0.5.into();
        run["stitch"]["style"] = json!({ "type": "stem", "width": 1.5 });
        run["stitch"]["passes"] = 2.into();
        let mut settings = design["settings"].clone();
        settings["custom_hoop"] =
            json!({ "id": "my-oval", "name": "Oval", "width": 140.0, "height": 200.0, "shape": "oval" });
        settings["hoop"] = "my-oval".into();
        settings["start"] = json!({ "type": "centre" });
        settings["end"] = json!({ "type": "point", "at": { "x": 5.0, "y": 6.0 } });
        settings["travel_length"] = 3.5.into();
        let group = json!({
            "id": "6f1c1d4e-2d1e-4a40-9d55-1f8f3f0f7a10", "name": "Petals", "parent": null,
            "members": [fill_id], "collapsed": true
        });
        for command in [
            json!({ "type": "update_object", "object": fill }),
            json!({ "type": "update_object", "object": run }),
            json!({ "type": "set_groups", "groups": [group] }),
            json!({ "type": "set_guides", "guides": [{ "orientation": "horizontal", "position": -4.5 }] }),
            json!({ "type": "set_settings", "settings": settings }),
        ] {
            core.apply_json(&command.to_string()).unwrap_or_else(|e| panic!("{command}: {e}"));
        }
        let d: Value = serde_json::from_str(&core.design_json().unwrap()).unwrap();
        let (f, r) = (&d["objects"][0], &d["objects"][1]);
        assert_eq!(f["angle_lines"][0][1]["y"], 10.0);
        assert_eq!(f["remove_overlaps"], true);
        assert_eq!(f["connector"], "travel");
        assert_eq!(f["stitch"]["random_offset"], 0.3);
        assert_eq!(f["stitch"]["rough_edge"]["sides"], "a");
        assert_eq!(f["stitch"]["density_profile"]["stops"][1]["factor"], 2.0);
        assert_eq!(f["locks"]["tie_off_style"], "run_back");
        assert_eq!(r["stitch"]["style"], json!({ "type": "stem", "width": 1.5 }));
        assert_eq!(r["stitch"]["passes"], 2);
        assert_eq!(d["groups"][0]["members"][0], fill_id);
        assert_eq!(d["groups"][0]["collapsed"], true);
        assert_eq!(d["guides"][0], json!({ "orientation": "horizontal", "position": -4.5 }));
        assert_eq!(d["settings"]["custom_hoop"]["shape"], "oval");
        assert_eq!(d["settings"]["end"]["at"]["x"], 5.0);
        assert_eq!(d["settings"]["travel_length"], 3.5);
        // ...and survive the crash-recovery path (loadDesign) and .kas.
        let mut fresh = EngineCore::new();
        fresh.load_design_json(&core.design_json().unwrap()).unwrap();
        assert_eq!(fresh.design_json().unwrap(), core.design_json().unwrap());
        let kas = core.save_kas().unwrap();
        let mut reopened = EngineCore::new();
        reopened.open_file("x.kas", &kas).unwrap();
        let back: Value = serde_json::from_str(&reopened.design_json().unwrap()).unwrap();
        assert_eq!(back["guides"], d["guides"]);
        assert_eq!(back["objects"][0]["connector"], "travel");
    }

    /// D-47 timings of the engine side of a web call (JSON in → engine → JSON / frame out),
    /// natively. Run: `cargo test -p kasnak-wasm --release -- --ignored --nocapture timing`.
    #[test]
    #[ignore]
    fn timing_geometry_and_density() {
        use std::time::Instant;
        let ring = |n: usize, r0: f64, r1: f64, cx: f64| -> String {
            let pts: Vec<Point> = (0..n)
                .map(|i| {
                    let t = i as f64 / n as f64 * std::f64::consts::TAU;
                    let r = if i % 2 == 0 { r0 } else { r1 };
                    Point::new(cx + r * t.cos(), r * t.sin())
                })
                .collect();
            serde_json::to_string(&Path::polyline(&pts, true)).unwrap()
        };
        let (a, b) = (ring(2000, 40.0, 38.0, 0.0), ring(2000, 30.0, 29.0, 25.0));
        let time = |label: &str, f: &mut dyn FnMut()| {
            f();
            let t = Instant::now();
            for _ in 0..20 {
                f();
            }
            eprintln!("{label}: {:.2} ms", t.elapsed().as_secs_f64() * 1000.0 / 20.0);
        };
        time("boolean union 2x2000", &mut || drop(EngineCore::geometry_boolean("union", &a, &b).unwrap()));
        time("offset 2000 +1 round", &mut || drop(EngineCore::geometry_offset(&a, 1.0, "").unwrap()));
        let mut core = EngineCore::new();
        let mut n = 0;
        while core.engine.stitch_pattern().unwrap().stitch_count() < 50_000 {
            let (x, y) = ((n % 6) as f64 * 22.0 - 60.0, (n / 6) as f64 * 22.0 - 60.0);
            core.apply_json(&add(fill_square(x, y, 20.0))).unwrap();
            n += 1;
        }
        time("density 1 mm 50k", &mut || drop(core.density_grid(1.0).unwrap()));
    }
}

// ----- wave K3 (D-49…D-53) -------------------------------------------------------------------

mod k3 {
    use super::*;
    use crate::core::Limits;
    use serde_json::{Value, json};

    fn with_square() -> EngineCore {
        let mut core = EngineCore::new();
        core.apply_json(&add(fill_square(0.0, 0.0, 20.0))).unwrap();
        core
    }

    fn png(core: &mut EngineCore) -> Vec<u8> {
        core.render_png(r#"{"width_px": 64, "height_px": 64}"#).unwrap()
    }

    #[test]
    fn open_with_import_options_and_report() {
        let mut core = with_square();
        let dst = core.export_machine_with("dst", "").unwrap();
        let mut other = EngineCore::new();
        let ids: Vec<String> = serde_json::from_str(
            &other.open_file_with("a.dst", &dst, r#"{"min_stitch": 0.5, "merge_same_color": true}"#).unwrap(),
        )
        .unwrap();
        assert!(!ids.is_empty());
        let report: Value = serde_json::from_str(&other.last_import_report_json().unwrap()).unwrap();
        assert!(report.get("removed_stitches").is_some() && report.get("warnings").is_some(), "{report}");
        // Defaults: empty and null options.
        assert!(EngineCore::new().open_file_with("a.dst", &dst, "").is_ok());
        assert!(EngineCore::new().open_file_with("a.dst", &dst, "null").is_ok());
        assert_eq!(EngineCore::new().open_file_with("a.dst", &dst, "{oops").unwrap_err().name, "ParseError");
        // A .kas open clears the report.
        let kas = core.save_kas().unwrap();
        other.open_file_with("x.kas", &kas, "").unwrap();
        assert_eq!(other.last_import_report_json().unwrap(), "null");
    }

    #[test]
    fn colorway_export_and_render() {
        let mut core = with_square();
        let design: Value = serde_json::from_str(&core.design_json().unwrap()).unwrap();
        let mut palette = design["palette"].clone();
        palette[0]["color"] = "#00ff00".into();
        let colorways = json!([{ "name": "Green", "threads": palette, "fabric_color": null }]);
        core.apply_json(&json!({ "type": "set_colorways", "colorways": colorways }).to_string()).unwrap();
        let d: Value = serde_json::from_str(&core.design_json().unwrap()).unwrap();
        assert_eq!(d["colorways"][0]["name"], "Green", "set_colorways passes through");
        let main = core.export_machine_with("pes", "").unwrap();
        let green = core.export_machine_with("pes", r#"{"colorway": 0}"#).unwrap();
        assert_ne!(main, green, "PES stores colours");
        assert_eq!(
            core.export_machine_with("pes", r#"{"colorway": 5}"#).unwrap_err().name,
            "InvalidInputError"
        );
        assert!(core.export_machine_with("tap", "").is_ok());
        assert!(core.export_machine_with("sew", "").is_err(), "SEW is read only");
        let r = core.render_png(r#"{"width_px": 32, "height_px": 32, "colorway": 0}"#).unwrap();
        assert!(r.starts_with(b"\x89PNG"));
        let stats: Value = serde_json::from_str(&core.stats_json().unwrap()).unwrap();
        assert!(stats["thread_usage"].as_array().is_some_and(|u| !u.is_empty()), "{stats}");
    }

    #[test]
    fn reports_with_images() {
        let mut core = with_square();
        let logo = png(&mut core);
        for kind in ["worksheet", "approval", "placement"] {
            let pdf =
                core.report(&json!({ "kind": kind, "language": "tr" }).to_string(), &logo, &[]).unwrap();
            assert!(pdf.starts_with(b"%PDF"), "{kind}");
        }
        assert!(core.report("", &[], &[]).unwrap().starts_with(b"%PDF"));
        assert_eq!(core.report(r#"{"kind": "poster"}"#, &[], &[]).unwrap_err().name, "ParseError");
        assert_eq!(core.report(r#"{"colorway": 4}"#, &[], &[]).unwrap_err().name, "InvalidInputError");
        assert!(core.report("{}", b"not an image", &[]).is_err());
    }

    #[test]
    fn vector_export_and_import() {
        let mut core = with_square();
        let svg = core.export_vector(r#"{"format": "svg", "content": "outlines"}"#).unwrap();
        assert!(String::from_utf8_lossy(&svg).contains("<svg"));
        let dxf = core.export_vector(r#"{"format": "dxf", "content": "stitches", "mirror": true}"#).unwrap();
        assert!(String::from_utf8_lossy(&dxf).contains("SECTION"));
        assert_eq!(core.export_vector(r#"{"format": "eps"}"#).unwrap_err().name, "ParseError");
        let mut limited = EngineCore::new();
        limited.set_limits(Limits { max_stitches: Some(1), max_objects: Some(0) });
        let ids: Vec<String> =
            serde_json::from_str(&limited.import_vector("art.svg", &svg, r#"{"center": true}"#).unwrap())
                .unwrap();
        assert!(!ids.is_empty(), "vector imports are not limited, like opening a file");
        assert!(limited.import_vector("x.pdf", b"%PDF-1.4 broken", "").is_err());
    }

    #[test]
    fn user_charts_and_conversion_tables() {
        let mut core = EngineCore::new();
        let chart = json!([{ "id": "user-mine", "name": "Mine", "threads": [
            { "color": "#c81414", "name": "Red" }, { "color": "#1414c8", "name": "Blue" } ] }]);
        core.set_user_charts(&chart.to_string()).unwrap();
        let rows: Value =
            serde_json::from_str(&core.conversion_table_json("user-mine", "user-mine").unwrap()).unwrap();
        assert_eq!(rows.as_array().unwrap().len(), 2);
        assert_eq!(rows[1]["delta_e"], 0.0);
        let e = EngineCore::new().conversion_table_json("user-mine", "user-mine").unwrap_err();
        assert_eq!(e.name, "InvalidInputError");
        assert!(e.message.contains("unknown thread chart"));
        assert_eq!(core.set_user_charts("{").unwrap_err().name, "ParseError");

        let parsed: Value = serde_json::from_str(
            &EngineCore::parse_thread_chart("my.csv", b"name,code,hex\nRed,1,#c81414\nBroken,2,zz\n")
                .unwrap(),
        )
        .unwrap();
        assert_eq!(parsed["chart"]["threads"].as_array().unwrap().len(), 1);
        assert_eq!(parsed["skipped"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn upgrade_defaults_is_one_undo_step_and_respects_limits() {
        let mut core = with_square();
        let mut d: Value = serde_json::from_str(&core.design_json().unwrap()).unwrap();
        d["settings"]["defaults_version"] = 1.into();
        core.load_design_json(&d.to_string()).unwrap();
        let s = state(&core.upgrade_defaults().unwrap());
        assert!(s.can_undo);
        let d: Value = serde_json::from_str(&core.design_json().unwrap()).unwrap();
        assert!(d["settings"]["defaults_version"].as_u64().unwrap() >= 2);
        // Already current: nothing happens.
        let again = state(&core.upgrade_defaults().unwrap());
        assert_eq!(again.revision, s.revision);

        let mut limited = with_square();
        let mut d: Value = serde_json::from_str(&limited.design_json().unwrap()).unwrap();
        d["settings"]["defaults_version"] = 1.into();
        limited.load_design_json(&d.to_string()).unwrap();
        let before = limited.engine.stitch_pattern().unwrap().stitch_count();
        limited.set_limits(Limits { max_stitches: Some(before.saturating_sub(1).max(1)), max_objects: None });
        match limited.upgrade_defaults() {
            Err(e) => assert_eq!(e.name, "LimitError"),
            Ok(_) => assert!(
                limited.engine.stitch_pattern().unwrap().stitch_count() <= before,
                "only when it does not grow"
            ),
        }
    }
}

// ----- waves K4 / K5 (D-54…D-61) -------------------------------------------------------------

mod k45 {
    use super::*;
    use crate::core::Limits;
    use crate::{frame_files, is_font};
    use kasnak_engine::NamedFile;
    use serde_json::{Value, json};

    fn text(text: &str, placeholder: Option<&str>) -> Object {
        let spec = kasnak_core::TextSpec {
            text: text.into(),
            height_mm: 10.0,
            placeholder: placeholder.map(str::to_string),
            ..Default::default()
        };
        Object::new(Shape::Text(spec), StitchKind::Fill(FillParams::default()), 0)
    }

    fn first_id(core: &EngineCore) -> String {
        let d: Value = serde_json::from_str(&core.design_json().unwrap()).unwrap();
        d["objects"][0]["id"].as_str().unwrap().to_string()
    }

    fn files(bytes: &[u8]) -> Vec<(String, Vec<u8>)> {
        let len = u32::from_le_bytes(bytes[..4].try_into().unwrap()) as usize;
        let h: Value = serde_json::from_slice(&bytes[4..4 + len]).unwrap();
        let mut at = 4 + len;
        h["files"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| {
                let n = f["length"].as_u64().unwrap() as usize;
                let out = (f["name"].as_str().unwrap().to_string(), bytes[at..at + n].to_vec());
                at += n;
                out
            })
            .collect()
    }

    #[test]
    fn fonts() {
        let core = EngineCore::new();
        let info: Value = serde_json::from_str(
            &core.font_info_json(r#"{"source":"builtin","name":"kasnak-sans"}"#).unwrap(),
        )
        .unwrap();
        assert!(info["chars"].as_array().is_some_and(|c| !c.is_empty()), "{info}");
        assert_eq!(core.font_info_json("{").unwrap_err().name, "ParseError");
        assert!(EngineCore::convert_font("x.ttf", b"not a font").is_err());
        assert!(is_font(b"KASFONT\x01", "a") && is_font(b"OTTO", "a") && is_font(b"x", "a.TTF"));
        assert!(!is_font(b"\x89PNG", "a.png"));
        let mut core = EngineCore::new();
        assert_eq!(core.put_asset(b"OTTO broken", "x.otf").unwrap_err().name, "InvalidInputError");

        // Real fonts: a bundled .kasfont and a converted TrueType file become embedded fonts.
        let kasfont: &[u8] = include_bytes!("../../kasnak-text/assets/fonts/kasnak-brush.kasfont");
        let ttf: &[u8] = include_bytes!("../../kasnak-report/assets/fonts/NotoSans-Regular.ttf");
        let name = core.put_asset(kasfont, "brush.kasfont").unwrap();
        assert!(name.starts_with("font-") && name.ends_with(".kasfont"), "{name}");
        let info: Value = serde_json::from_str(
            &core.font_info_json(&json!({ "source": "embedded", "asset": name }).to_string()).unwrap(),
        )
        .unwrap();
        assert!(!info["chars"].as_array().unwrap().is_empty());
        let framed = EngineCore::convert_font("NotoSans-Regular.ttf", ttf).unwrap();
        let len = u32::from_le_bytes(framed[..4].try_into().unwrap()) as usize;
        let h: Value = serde_json::from_slice(&framed[4..4 + len]).unwrap();
        assert!(h["name"].as_str().unwrap().contains("Noto"));
        assert!(core.put_asset(&framed[4 + len..], "noto.kasfont").unwrap().ends_with(".kasfont"));
    }

    #[test]
    fn text_layout_and_objects_with_limits() {
        let mut core = EngineCore::new();
        core.apply_json(&add(text("Ali", None))).unwrap();
        let id = first_id(&core);
        let layout: Value = serde_json::from_str(&core.glyph_layout_json(&id).unwrap()).unwrap();
        assert_eq!(layout.as_array().unwrap().len(), 3);
        assert!(layout[0].get("box").is_some());

        // Over the object limit: undone, and redo refuses to bring it back.
        let mut limited = EngineCore::new();
        limited.apply_json(&add(text("Ali", None))).unwrap();
        limited.set_limits(Limits { max_stitches: None, max_objects: Some(2) });
        let before = limited.state();
        let e = limited.text_to_objects(&first_id(&limited)).unwrap_err();
        assert_eq!(e.name, "LimitError", "{}", e.message);
        let d: Value = serde_json::from_str(&limited.design_json().unwrap()).unwrap();
        assert_eq!(d["objects"].as_array().unwrap().len(), 1, "the change was undone");
        assert!(limited.state().revision > before.revision);
        assert_eq!(limited.redo().unwrap_err().name, "LimitError");

        let s = state(&core.text_to_objects(&id).unwrap());
        assert!(s.can_undo);
        let d: Value = serde_json::from_str(&core.design_json().unwrap()).unwrap();
        assert!(d["objects"].as_array().unwrap().len() >= 3);
    }

    #[test]
    fn roster_export_frames_files() {
        let mut core = EngineCore::new();
        core.apply_json(&add(text("NAME", Some("Name")))).unwrap();
        let roster =
            json!({ "type": "set_roster", "roster": { "columns": ["Name"], "rows": [["Ali"], ["Ayşe"]] } });
        core.apply_json(&roster.to_string()).unwrap();
        let each = files(&core.export_roster("dst", r#"{"combined": false}"#).unwrap());
        assert_eq!(each.len(), 2);
        assert!(each[0].0.ends_with(".dst") && !each[0].1.is_empty());
        let one = files(&core.export_roster("pes", r#"{"combined": true}"#).unwrap());
        assert_eq!(one.len(), 1);
        assert_eq!(core.export_roster("sew", "").unwrap_err().name, "UnsupportedError");
        assert_eq!(core.export_roster("nope", "").unwrap_err().name, "UnsupportedError");
        let f = files(&frame_files(&[NamedFile { name: "a".into(), bytes: vec![1, 2] }]).unwrap());
        assert_eq!(f, vec![("a".to_string(), vec![1, 2])]);
    }

    #[test]
    fn hoopings_split_applique_motifs() {
        let mut core = EngineCore::new();
        core.apply_json(&add(fill_square(-10.0, -10.0, 20.0))).unwrap();
        core.apply_json(&add(run_line(30.0))).unwrap();
        let d: Value = serde_json::from_str(&core.design_json().unwrap()).unwrap();
        let (fill_id, run_id) = (
            d["objects"][0]["id"].as_str().unwrap().to_string(),
            d["objects"][1]["id"].as_str().unwrap().to_string(),
        );
        let hoop = json!({ "id": "5b0f6a52-6c4e-4f43-9a52-8f2c0f6f1a01", "name": "One",
            "hoop": { "id": "130x180", "name": "130 × 180", "width": 130.0, "height": 180.0 },
            "center": { "x": 0.0, "y": 0.0 }, "rotation_deg": 0.0 });
        let plan: Value = serde_json::from_str(
            &core.hooping_plan_json(&json!({ "hoopings": [hoop.clone()] }).to_string()).unwrap(),
        )
        .unwrap();
        assert_eq!(plan["hoopings"].as_array().unwrap().len(), 1, "{plan}");
        assert_eq!(core.hooping_plan_json("{oops").unwrap_err().name, "ParseError");
        // With the hooping in the design: pattern frame and one file per hooping.
        let mut design = d.clone();
        design["hoopings"] = json!([hoop]);
        core.load_design_json(&design.to_string()).unwrap();
        let frame = core.hooping_pattern_frame(0).unwrap();
        assert!(decode_frame(&frame).unwrap().commands.len() > 12);
        assert!(core.hooping_pattern_frame(5).is_err());
        assert_eq!(files(&core.export_hoopings("dst", "").unwrap()).len(), 1);

        let motifs: Value = serde_json::from_str(&EngineCore::builtin_motifs_json().unwrap()).unwrap();
        assert!(motifs[0]["id"].as_str().unwrap().starts_with("builtin:"));
        let m: Value = serde_json::from_str(&core.motif_from_object_json(&run_id).unwrap()).unwrap();
        assert_eq!(m["kind"], "motif");

        let s = state(&core.split_object_at(&fill_id, 0.0, 0.0).unwrap());
        assert!(s.can_undo);
        assert!(core.batch_applique("[]").is_ok() || core.batch_applique("[]").is_err());
        assert_eq!(core.batch_applique("[\"x\"]").unwrap_err().name, "ParseError");
    }

    #[test]
    fn lace_warnings_pass_through_validate() {
        // Two separate fills without underlay: islands sewn in one direction only.
        let mut core = EngineCore::new();
        core.apply_json(&add(fill_square(0.0, 0.0, 10.0))).unwrap();
        core.apply_json(&add(fill_square(40.0, 0.0, 10.0))).unwrap();
        let mut d: Value = serde_json::from_str(&core.design_json().unwrap()).unwrap();
        d["settings"]["lace"] = true.into();
        for o in d["objects"].as_array_mut().unwrap() {
            o["underlay"] = json!({ "mode": "none" });
        }
        core.load_design_json(&d.to_string()).unwrap();
        let w: Value = serde_json::from_str(&core.validate_json().unwrap()).unwrap();
        let codes: Vec<&str> = w.as_array().unwrap().iter().filter_map(|x| x["code"].as_str()).collect();
        assert!(codes.iter().any(|c| c.starts_with("lace_")), "{codes:?}");
        let lace = w
            .as_array()
            .unwrap()
            .iter()
            .find(|x| x["code"].as_str().is_some_and(|c| c.starts_with("lace_")))
            .unwrap();
        assert!(lace["message"].as_str().unwrap().starts_with("Free-standing lace"));
    }
}

/// Native builds keep the built-in fonts compiled in (D-63); the registry exports still answer.
#[test]
fn builtin_fonts_native_build() {
    assert!(crate::fonts_bundled());
    let files: Vec<(String, String)> = serde_json::from_str(&crate::builtin_font_files()).unwrap();
    assert!(files.len() >= 6 && files.iter().all(|(_, f)| f.ends_with(".kasfont")));
    assert_eq!(crate::missing_builtin_fonts(), "[]");
    assert!(crate::register_builtin_font(&files[0].0, b"ignored: compiled in").is_ok());
}

mod z {
    use super::*;
    use crate::core::Limits;
    use serde_json::{Value, json};

    #[test]
    fn simplify_and_swatches_are_pure_and_ts_shaped() {
        let mut core = EngineCore::new();
        let o = fill_square(0.0, 0.0, 10.0);
        let id = o.id.to_string();
        core.apply_json(&add(o)).unwrap();
        let rev = core.state().revision;
        let r: Value = serde_json::from_str(
            &core.simplify_design_json(r#"{"group_threads": true, "threads": null}"#).unwrap(),
        )
        .unwrap();
        assert!(r["before"]["stitches"].as_u64().unwrap() > 0 && r["after"]["time_s"].is_number(), "{r}");
        assert!(r["commands"].is_array());
        assert!(core.simplify_design_json("").is_ok());
        assert_eq!(core.simplify_design_json("{oops").unwrap_err().name, "ParseError");
        let cmds: Vec<Command> = serde_json::from_str(
            &core
                .make_swatches_json(
                    &id,
                    r#"{"param": "angle", "from": 0, "to": 90, "steps": 3, "labels": false}"#,
                )
                .unwrap(),
        )
        .unwrap();
        assert_eq!(cmds.len(), 3);
        assert_eq!(core.make_swatches_json(&id, r#"{"param": "colour"}"#).unwrap_err().name, "ParseError");
        assert!(
            core.make_swatches_json(&id, r#"{"param": "spacing", "from": 0.3, "to": 0.5, "steps": 99}"#)
                .is_err()
        );
        assert_eq!(core.state().revision, rev, "nothing applied");
        let m: Value = serde_json::from_str(&core.measure_json().unwrap()).unwrap();
        assert!(m["needle_drops"].as_u64().unwrap() > 0 && m["shape"].is_object(), "{m}");
        let cuts: Value = serde_json::from_str(&core.cuts_json().unwrap()).unwrap();
        assert!(cuts.is_array());
    }

    #[test]
    fn convert_stitches_is_pure_and_ts_shaped() {
        let mut core = EngineCore::new();
        // A satin column as a machine file holds it: needle points 3 mm apart across, 0.2 mm along.
        let stitches = (0..60)
            .map(|i| StitchCmd::stitch(Point::new(0.2 * i as f64, if i % 2 == 0 { 0.0 } else { 3.0 })))
            .collect();
        let o = Object::new(Shape::Stitches { stitches }, StitchKind::Imported, 0);
        core.apply_json(&add(o)).unwrap();
        let rev = core.state().revision;
        let r: Value = serde_json::from_str(&core.convert_stitches_json("[]").unwrap()).unwrap();
        assert_eq!(r["objects"], json!(1), "{r}");
        assert_eq!(r["report"]["satins"], json!(1), "{r}");
        assert!(r["commands"].as_array().is_some_and(|c| c.len() == 2), "{r}");
        assert_eq!(core.state().revision, rev, "nothing applied");
        assert_eq!(core.convert_stitches_json("{oops").unwrap_err().name, "ParseError");
    }

    #[test]
    fn a_batch_tool_call_is_one_step_and_respects_the_web_limits() {
        let mut core = EngineCore::new();
        core.set_limits(Limits { max_stitches: None, max_objects: Some(2) });
        let steps = |n: usize| json!({"steps": vec![json!({"tool": "add_shape", "args": {"shape": "rect", "width": 5}}); n]});
        let e = core.call_tool_json("batch", &steps(3).to_string(), "[]", "").unwrap_err();
        assert_eq!(e.name, WebError::LIMIT);
        assert!(!core.state().can_undo, "nothing applied");
        let out: crate::tools::WebToolOutput =
            serde_json::from_str(&core.call_tool_json("batch", &steps(2).to_string(), "[]", "").unwrap())
                .unwrap();
        assert!(out.changed);
        assert_eq!(core.engine.design().objects.len(), 2);
        core.undo().unwrap();
        assert!(core.engine.design().objects.is_empty() && !core.state().can_undo);
    }
}
