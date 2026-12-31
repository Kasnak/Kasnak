//! `render_preview`: zoom, the layer view, the fabric colour and the machine file read back; and
//! `export_design` saying what is in the file it wrote.

use kasnak_core::{Design, FillParams, Object, Path, Rgb, Shape, StitchKind, Thread};
use kasnak_engine::Engine;
use kasnak_tools::{ToolOptions, call};
use serde_json::{Value, json};

const OPTS: ToolOptions = ToolOptions { vision: true, files: false };

fn square(name: &str, x: f64, thread: usize) -> Object {
    let shape = Shape::Path { path: Path::rect(x, -5.0, 10.0, 10.0) };
    Object::new(shape, StitchKind::Fill(FillParams::default()), thread).with_name(name)
}

/// Two squares 80 mm apart, red and blue.
fn engine() -> Engine {
    let mut d = Design::new();
    d.palette = vec![
        Thread::new(Rgb::from_hex("#c8102e").unwrap(), "Red"),
        Thread::new(Rgb::from_hex("#0047ab").unwrap(), "Blue"),
    ];
    d.objects = vec![square("Left", -50.0, 0), square("Right", 40.0, 1)];
    Engine::with_design(d)
}

fn run(e: &mut Engine, tool: &str, args: Value) -> (Value, Vec<u8>) {
    let out = call(e, &[], tool, &args, &OPTS).unwrap_or_else(|err| panic!("{tool} {args}: {err}"));
    assert!(out.command.is_none(), "{tool} changes nothing");
    (serde_json::from_str(&out.text).unwrap(), out.image_png.unwrap_or_default())
}

fn numbers(v: &Value) -> Vec<f64> {
    v.as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect()
}

#[test]
fn zoom_shows_only_the_asked_part() {
    let mut e = engine();
    let (whole, _) = run(&mut e, "render_preview", json!({"size_px": 256}));
    let shown = numbers(&whole["shown_mm"]);
    assert!(shown[0] < -50.0 && shown[2] > 50.0, "{whole}");

    let (zoomed, png) = run(&mut e, "render_preview", json!({"size_px": 256, "ids": ["Right"]}));
    let shown = numbers(&zoomed["shown_mm"]);
    assert!(
        shown[0] > 30.0 && shown[0] < 38.5 && shown[2] > 51.5,
        "the object with 2 mm around it: {zoomed}"
    );
    assert!(zoomed["px_per_mm"].as_f64() > whole["px_per_mm"].as_f64());

    // The corners of a region in any order give the same picture.
    let part = |r: Value| json!({"size_px": 256, "region": r});
    let (_, a) = run(&mut e, "render_preview", part(json!([38, -7, 52, 7])));
    let (_, b) = run(&mut e, "render_preview", part(json!([52, 7, 38, -7])));
    assert_eq!(a, b);
    assert_ne!(a, run(&mut e, "render_preview", part(json!([-52, -7, -38, 7]))).1, "the other square");
    assert!(!png.is_empty());
}

#[test]
fn layers_say_how_thick_it_is_and_where() {
    let mut e = engine();
    let mut top = square("Top", 40.0, 0);
    top.stitch = StitchKind::Fill(FillParams { angle_deg: 90.0, ..Default::default() });
    e.apply(kasnak_core::Command::AddObject { object: top, index: None }).unwrap();
    let (all, _) = run(&mut e, "render_preview", json!({"view": "layers", "size_px": 256}));
    let at = numbers(&all["layers"]["most_at"]);
    assert!((40.0..50.0).contains(&at[0]) && (-5.0..5.0).contains(&at[1]), "on the two squares: {all}");
    let left = run(&mut e, "render_preview", json!({"view": "layers", "ids": ["Left"], "size_px": 256})).0;
    assert!(left["layers"]["most"].as_u64() < all["layers"]["most"].as_u64(), "{left} {all}");
    assert_eq!(all["layers"]["legend"].as_object().unwrap().len(), 6);
}

#[test]
fn the_picture_has_the_fabric_colour() {
    let mut e = engine();
    let (_, white) = run(&mut e, "render_preview", json!({"size_px": 256}));
    let mut settings = e.design().settings.clone();
    settings.fabric_color = Rgb::from_hex("#1b3a6b");
    e.apply(kasnak_core::Command::SetSettings { settings }).unwrap();
    assert_ne!(run(&mut e, "render_preview", json!({"size_px": 256})).1, white);
}

#[test]
fn machine_files_are_read_back() {
    let mut e = engine();
    let (stats, _) = run(&mut e, "get_stats", json!({}));
    for format in ["pes", "dst"] {
        let (drawn, png) = run(&mut e, "render_preview", json!({"format": format, "size_px": 256}));
        let (export, _) = run(&mut e, "export_design", json!({"format": format}));
        assert_eq!(drawn["file"], export["read_back"], "{format}");
        let file = &export["read_back"];
        assert_eq!(file["color_changes"], 1, "{format}: {file}");
        assert!((file["size_mm"][0].as_f64().unwrap() - stats["width_mm"].as_f64().unwrap()).abs() < 0.5);
        assert!(!png.is_empty());
        if format == "dst" {
            assert_eq!(file["thread_order"], json!(["Red #c8102e", "Blue #0047ab"]), "{file}");
        } else {
            assert_eq!(file["colors"].as_array().unwrap().len(), 2, "{file}");
        }
    }
}

#[test]
fn wrong_arguments_say_what_is_right() {
    let mut e = engine();
    for (args, expected) in [
        (json!({"region": [1, 2, 3]}), "[x0, y0, x1, y1]"),
        (json!({"region": [1e9, 0, 2e9, 5]}), "region"),
        (json!({"region": [0, 0, 5, 5], "ids": ["Left"]}), "not both"),
        (json!({"view": "xray"}), "layers"),
        (json!({"format": "png"}), "dst, pes"),
        (json!({"format": "pes", "ids": ["Left"]}), "region"),
    ] {
        let text = call(&mut e, &[], "render_preview", &args, &OPTS).map(|o| o.text).unwrap_err().to_string();
        assert!(text.contains(expected), "{args}: {text}");
    }
}
