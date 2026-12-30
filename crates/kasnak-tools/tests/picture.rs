//! `digitize_image`: the three sources of the picture, one exact undo step, and errors that say
//! what to do next.

use base64::Engine as _;
use kasnak_core::{Backdrop, Design};
use kasnak_engine::Engine;
use kasnak_tools::{ToolOptions, ToolOutput, call, definitions};
use serde_json::{Value, json};

const NO_FILES: ToolOptions = ToolOptions { vision: true, files: false };
const FILES: ToolOptions = ToolOptions { vision: true, files: true };
const LOGO: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/samples/images/badge_logo.png");

fn logo() -> Vec<u8> {
    std::fs::read(LOGO).unwrap()
}

fn run(e: &mut Engine, args: Value, options: &ToolOptions) -> kasnak_core::Result<ToolOutput> {
    call(e, &[], "digitize_image", &args, options)
}

fn error(e: &mut Engine, args: Value, options: &ToolOptions) -> String {
    let before = e.revision();
    let text = run(e, args, options).unwrap_err().to_string();
    assert_eq!(e.revision(), before, "nothing is applied on an error");
    text
}

/// A design with the logo as its tracing image.
fn traced() -> Engine {
    let mut e = Engine::with_design(Design::new());
    let asset = e.put_asset(&logo(), "logo.png").unwrap();
    let mut d = e.design().clone();
    d.backdrop = Some(Backdrop { asset: asset.clone(), ..Default::default() });
    let mut e = Engine::with_design(d);
    assert_eq!(e.put_asset(&logo(), "logo.png").unwrap(), asset);
    e
}

#[test]
fn a_picture_becomes_objects_in_one_undo_step() {
    let mut e = Engine::with_design(Design::new());
    let before = e.design().clone();
    let revision = e.revision();
    let data = base64::engine::general_purpose::STANDARD.encode(logo());
    let args =
        json!({"image_base64": format!("data:image/png;base64,{data}"), "width_mm": 60, "style": "logo"});
    let out = run(&mut e, args, &NO_FILES).unwrap();
    let r: Value = serde_json::from_str(&out.text).unwrap();
    assert_eq!(r["added"].as_array().unwrap().len(), e.design().objects.len(), "{r}");
    assert!(r["threads"].as_array().unwrap().len() >= 2, "{r}");
    assert!((r["size_mm"][0].as_f64().unwrap() - 60.0).abs() < 2.0, "{r}");
    assert_eq!(r["spots_over_6_thread_layers"], 0, "{r}");

    assert_eq!(e.revision(), revision + 1);
    let mut replay = before.clone();
    kasnak_engine::apply_command(&mut replay, out.command.unwrap()).unwrap();
    assert_eq!(&replay, e.design(), "the returned command reproduces the change");
    assert!(e.undo());
    assert_eq!(e.design(), &before);
    assert!(!e.can_undo());
}

#[test]
fn without_a_source_it_takes_the_tracing_image_also_in_a_batch() {
    let mut e = traced();
    run(&mut e, json!({"width_mm": 50}), &NO_FILES).unwrap();
    let direct = e.design().objects.len();
    assert!(direct > 0);
    let mut e = traced();
    let steps = json!({"steps": [{"tool": "digitize_image", "args": {"width_mm": 50}}]});
    call(&mut e, &[], "batch", &steps, &NO_FILES).unwrap();
    assert_eq!(e.design().objects.len(), direct);
}

#[test]
fn files_are_read_only_where_file_tools_are_on() {
    let mut e = Engine::with_design(Design::new());
    run(&mut e, json!({"path": LOGO, "width_mm": 50}), &FILES).unwrap();
    assert!(!e.design().objects.is_empty());
    // A picture is not a design: the error names the tool that takes it.
    let text = call(&mut e, &[], "open_file", &json!({"path": LOGO}), &FILES).unwrap_err().to_string();
    assert!(text.contains("digitize_image"), "{text}");

    let text = error(&mut e, json!({"path": LOGO}), &NO_FILES);
    assert!(text.contains("path"), "{text}");
    let def = |o| definitions(o).into_iter().find(|d| d.name == "digitize_image").unwrap();
    assert!(def(&FILES).input_schema["properties"]["path"].is_object());
    assert!(def(&NO_FILES).input_schema["properties"]["path"].is_null());
}

#[test]
fn errors_say_what_to_do() {
    let mut e = Engine::with_design(Design::new());
    for (args, expected) in [
        (json!({}), "tracing image"),
        (json!({"image_base64": "no picture!"}), "base64"),
        (json!({"image_base64": "aGVsbG8="}), "could not digitize"),
        (json!({"style": "photograph"}), "portrait"),
        (json!({"crop": [1, 2]}), "[x, y, width, height]"),
        (json!({"thread_chart": "nope"}), "nope"),
        (json!({"colors": 3}), "max_colors"),
    ] {
        let text = error(&mut e, args.clone(), &NO_FILES);
        assert!(text.contains(expected), "{args}: {text}");
    }
}
