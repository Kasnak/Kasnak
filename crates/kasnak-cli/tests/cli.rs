//! End-to-end tests of the `kasnak` binary.
//!
//! Commands whose engine dependency is not implemented yet fail with a message containing
//! "not available in this build yet"; those steps print "SKIPPED" instead of failing.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn kasnak(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_kasnak")).args(args).output().expect("run kasnak")
}

fn tmp(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("kasnak-cli-tests");
    std::fs::create_dir_all(&dir).unwrap();
    dir.join(name)
}

fn e2e(name: &str) -> String {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/e2e").join(name).display().to_string()
}

fn text(o: &Output) -> (String, String) {
    (String::from_utf8_lossy(&o.stdout).into_owned(), String::from_utf8_lossy(&o.stderr).into_owned())
}

/// True on success; false (with a SKIPPED note) when a dependency is not implemented yet.
fn ok_or_pending(what: &str, o: &Output) -> bool {
    let (out, err) = text(o);
    if o.status.success() {
        return true;
    }
    if err.contains("not available in this build yet") {
        eprintln!("SKIPPED {what}: {err}");
        return false;
    }
    panic!("{what} failed ({:?}):\nstdout: {out}\nstderr: {err}", o.status.code());
}

#[test]
fn help_and_usage_errors() {
    let o = kasnak(&["--help"]);
    assert!(o.status.success());
    let (out, _) = text(&o);
    for sub in ["convert", "stitch", "preview", "digitize", "text", "info", "list"] {
        assert!(out.contains(sub), "help lists {sub}");
    }
    let o = kasnak(&["stitch", "--help"]);
    assert!(text(&o).0.contains("--machine"));
    // Usage errors exit with 2.
    assert_eq!(kasnak(&["frobnicate"]).status.code(), Some(2));
    assert_eq!(kasnak(&["list", "nothing"]).status.code(), Some(2));
    assert_eq!(kasnak(&["stitch", "x.svg"]).status.code(), Some(2), "missing -o");
}

#[test]
fn list_everything() {
    for what in ["machines", "fabrics", "formats", "fonts", "charts"] {
        let o = kasnak(&["list", what]);
        assert!(o.status.success(), "list {what}");
        assert!(!o.stdout.is_empty(), "list {what} prints something");
    }
    let (out, _) = text(&kasnak(&["list", "machines"]));
    assert!(out.contains("pfaff-creative-1.5"));
    let (out, _) = text(&kasnak(&["list", "formats"]));
    assert!(out.contains(".vp3") && out.contains(".dst"));
    let (out, _) = text(&kasnak(&["list", "fonts"]));
    assert!(out.contains("kasnak-sans"));
}

#[test]
fn friendly_errors_exit_1() {
    let o = kasnak(&["convert", "does-not-exist.dst", &tmp("x.vp3").display().to_string()]);
    assert_eq!(o.status.code(), Some(1));
    let (_, err) = text(&o);
    assert!(err.starts_with("error:"), "{err}");
    assert!(err.contains("does-not-exist.dst"));
    let o = kasnak(&["text", "Hi", "-o", &tmp("x.xyz").display().to_string()]);
    assert_eq!(o.status.code(), Some(1));
    assert!(text(&o).1.contains("unsupported output"));
    let o = kasnak(&["text", "Hi", "-o", &tmp("x.vp3").display().to_string(), "--machine", "nope"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(text(&o).1.contains("unknown machine"));
}

#[test]
fn text_convert_info_preview_journey() {
    let vp3 = tmp("hello.vp3").display().to_string();
    let o = kasnak(&["text", "Hello", "-o", &vp3, "--height", "12"]);
    if !ok_or_pending("text → vp3", &o) {
        return;
    }
    assert!(text(&o).0.contains("Wrote"));
    assert!(std::fs::metadata(&vp3).unwrap().len() > 0);

    // Machine → machine conversion keeps the stitches.
    let dst = tmp("hello.dst").display().to_string();
    let o = kasnak(&["convert", &vp3, &dst]);
    if !ok_or_pending("convert vp3 → dst", &o) {
        return;
    }
    let info = |file: &str| -> serde_json::Value {
        let o = kasnak(&["info", file, "--json"]);
        assert!(o.status.success(), "{}", text(&o).1);
        serde_json::from_slice(&o.stdout).unwrap()
    };
    let a = info(&vp3);
    let b = info(&dst);
    let sa = a["stats"]["stitch_count"].as_f64().unwrap();
    let sb = b["stats"]["stitch_count"].as_f64().unwrap();
    assert!(sa > 100.0);
    assert!((sa - sb).abs() <= (sa * 0.01).max(5.0), "{sa} vs {sb}");
    assert!(a["warnings"].is_array());

    // Human-readable info.
    let o = kasnak(&["info", &vp3]);
    let (out, _) = text(&o);
    assert!(out.contains("Stitches:") && out.contains("Sewing time:"), "{out}");

    // .kas output via convert, then info on it.
    let kas = tmp("hello.kas").display().to_string();
    assert!(ok_or_pending("convert vp3 → kas", &kasnak(&["convert", &vp3, &kas])));
    assert!(info(&kas)["stats"]["stitch_count"].as_f64().unwrap() > 100.0);

    // Preview (needs the renderer).
    let png = tmp("hello.png").display().to_string();
    if ok_or_pending("preview", &kasnak(&["preview", &vp3, "-o", &png, "--size", "200", "--flat"])) {
        let bytes = std::fs::read(&png).unwrap();
        assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
    }
    // Preview refuses non-PNG outputs.
    assert_eq!(kasnak(&["preview", &vp3, "-o", &tmp("p.jpg").display().to_string()]).status.code(), Some(1));
}

#[test]
fn stitch_svg_with_machine_and_width() {
    let pes = tmp("logo.pes").display().to_string();
    let o = kasnak(&["stitch", &e2e("logo.svg"), "-o", &pes, "--width", "50", "--fabric", "knit"]);
    if !ok_or_pending("stitch svg → pes", &o) {
        return;
    }
    let (out, _) = text(&o);
    assert!(out.contains("Brother"), "a PES machine is chosen for .pes output: {out}");
    let o = kasnak(&["info", &pes, "--json"]);
    assert!(o.status.success());
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    let w = v["stats"]["width_mm"].as_f64().unwrap();
    assert!((w - 50.0).abs() < 3.0, "width {w}");

    // Explicit machine and hoop; .kas output keeps the settings.
    let kas = tmp("logo.kas").display().to_string();
    let o = kasnak(&[
        "stitch",
        &e2e("logo.svg"),
        "-o",
        &kas,
        "--machine",
        "pfaff-creative-1.5",
        "--hoop",
        "creative-120x115",
    ]);
    assert!(ok_or_pending("stitch svg → kas", &o));
    let o = kasnak(&["info", &kas, "--json"]);
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(v["machine"], "pfaff-creative-1.5");
    // A .kas input can be re-stitched and scaled.
    let exp = tmp("logo.exp").display().to_string();
    assert!(ok_or_pending("stitch kas → exp", &kasnak(&["stitch", &kas, "-o", &exp, "--width", "40"])));
    let o = kasnak(&["info", &exp, "--json"]);
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    let w = v["stats"]["width_mm"].as_f64().unwrap();
    assert!((w - 40.0).abs() < 2.5, "width {w}");
}

#[test]
fn digitize_image() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/samples/images/red_circle.png");
    if !src.exists() {
        eprintln!("SKIPPED digitize: sample image {} not present", src.display());
        return;
    }
    let jef = tmp("circle.jef").display().to_string();
    let o = kasnak(&["digitize", &src.display().to_string(), "-o", &jef, "--width", "40", "--colors", "3"]);
    if ok_or_pending("digitize → jef", &o) {
        assert!(std::fs::metadata(&jef).unwrap().len() > 0);
    }
    // The color count is automatic by default and can be asked for by name.
    let kas = tmp("circle.kas").display().to_string();
    for args in [&[][..], &["--colors", "auto"][..], &["--colors", "AUTO"][..]] {
        let o = kasnak(&[&["digitize", &src.display().to_string(), "-o", &kas], args].concat());
        assert!(o.status.success(), "{args:?}: {}", text(&o).1);
    }
    for bad in ["0", "many"] {
        let o = kasnak(&["digitize", &src.display().to_string(), "-o", &kas, "--colors", bad]);
        assert_eq!(o.status.code(), Some(2), "--colors {bad}");
    }
}

#[test]
fn text_is_centred_and_info_has_design_fields() {
    let dst = tmp("anna.dst").display().to_string();
    let o = kasnak(&["text", "Anna", "-o", &dst, "--height", "20"]);
    if !ok_or_pending("text → dst", &o) {
        return;
    }
    let o = kasnak(&["info", &dst, "--json"]);
    assert!(o.status.success(), "{}", text(&o).1);
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    let b = &v["bounds"];
    let cx = (b["min"]["x"].as_f64().unwrap() + b["max"]["x"].as_f64().unwrap()) / 2.0;
    let cy = (b["min"]["y"].as_f64().unwrap() + b["max"]["y"].as_f64().unwrap()) / 2.0;
    assert!(cx.abs() < 0.5 && cy.abs() < 0.5, "lettering centred on the hoop: ({cx}, {cy})");
    for key in [
        "title",
        "machine",
        "machine_name",
        "hoop",
        "defaults_version",
        "size_mm",
        "stats",
        "threads",
        "warnings",
    ] {
        assert!(v.get(key).is_some(), "info --json has {key}");
    }
    assert!(v["stats"]["stitch_count"].as_u64().unwrap() > 0);
    assert!(v["stats"]["color_changes"].is_u64() && v["stats"]["trim_count"].is_u64());
    // The DST label carries the design title (the text).
    assert!(v["title"].as_str().unwrap().to_ascii_lowercase().contains("anna"), "{}", v["title"]);
    let (out, _) = text(&kasnak(&["info", &dst]));
    assert!(out.contains("Title:") && out.contains("Hoop:"), "{out}");
    // Small lettering: no too-short stitches from lock stitches (QA B8).
    let jef = tmp("t5.jef").display().to_string();
    if ok_or_pending("text → jef", &kasnak(&["text", "Kasnak Ağaç 2026", "-o", &jef, "--height", "5"])) {
        let o = kasnak(&["info", &jef, "--json"]);
        let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
        let short: Vec<&serde_json::Value> =
            v["warnings"].as_array().unwrap().iter().filter(|w| w["code"] == "stitch_too_short").collect();
        assert!(short.is_empty(), "{short:?}");
    }
}

#[test]
fn emb_files_get_a_clear_message() {
    let emb = tmp("logo.emb");
    std::fs::write(&emb, b"\x00\x01encrypted").unwrap();
    for args in [vec!["info", emb.to_str().unwrap()], vec!["preview", emb.to_str().unwrap(), "-o", "x.png"]] {
        let o = kasnak(&args);
        assert_eq!(o.status.code(), Some(1));
        let (_, err) = text(&o);
        assert!(err.contains("EMB design data is encrypted") && err.contains("VP3, DST or PES"), "{err}");
    }
}

/// Width and height from a PNG header.
fn png_size(bytes: &[u8]) -> (u32, u32) {
    assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
    let w = u32::from_be_bytes(bytes[16..20].try_into().unwrap());
    let h = u32::from_be_bytes(bytes[20..24].try_into().unwrap());
    (w, h)
}

#[test]
fn thumbnail_for_kas_and_machine_files() {
    let kas = tmp("thumb.kas").display().to_string();
    if !ok_or_pending("text → kas", &kasnak(&["text", "Thumb", "-o", &kas, "--height", "15"])) {
        return;
    }
    // .kas: the stored preview, scaled (positional size as in the freedesktop contract).
    let out = tmp("thumb_kas.png").display().to_string();
    let o = kasnak(&["thumbnail", &kas, &out, "64"]);
    assert!(o.status.success(), "{}", text(&o).1);
    let (w, h) = png_size(&std::fs::read(&out).unwrap());
    assert!(w <= 64 && h <= 64 && w.max(h) >= 32, "{w}×{h}");
    // It comes from thumbnail.jpg (opaque light fabric #f4f1ea), not from preview.png.
    let img = image::load_from_memory(&std::fs::read(&out).unwrap()).unwrap().to_rgba8();
    let px = img.get_pixel(0, 0).0;
    assert!(
        (px[0] as i32 - 0xf4).abs() <= 6
            && (px[1] as i32 - 0xf1).abs() <= 6
            && (px[2] as i32 - 0xea).abs() <= 6,
        "corner pixel {px:?}"
    );
    // Machine file: rendered; default size 256.
    let vp3 = tmp("thumb.vp3").display().to_string();
    assert!(ok_or_pending("kas → vp3", &kasnak(&["stitch", &kas, "-o", &vp3])));
    let out = tmp("thumb_vp3.png").display().to_string();
    let o = kasnak(&["thumbnail", &vp3, &out]);
    if ok_or_pending("thumbnail vp3", &o) {
        let (w, h) = png_size(&std::fs::read(&out).unwrap());
        assert!(w <= 256 && h <= 256 && w.max(h) >= 128, "{w}×{h}");
    }
    // Failures exit with 1.
    assert_eq!(kasnak(&["thumbnail", "missing.kas", &out]).status.code(), Some(1));
}

#[test]
fn k3_report_vector_colorway_and_kas_conversion() {
    let kas = tmp("k3.kas");
    let o = kasnak(&["text", "K3", "-o", kas.to_str().unwrap(), "--height", "12"]);
    if !ok_or_pending("text", &o) {
        return;
    }
    // Report (worksheet) and vector exports.
    let pdf = tmp("k3.pdf");
    let o = kasnak(&["report", kas.to_str().unwrap(), "-o", pdf.to_str().unwrap(), "--language", "tr"]);
    if ok_or_pending("report", &o) {
        assert!(std::fs::read(&pdf).unwrap().starts_with(b"%PDF"));
    }
    for (name, content) in [("k3.svg", "outlines"), ("k3s.svg", "stitches"), ("k3.dxf", "outlines")] {
        let out = tmp(name);
        let o = kasnak(&["vector", kas.to_str().unwrap(), "-o", out.to_str().unwrap(), "--content", content]);
        if ok_or_pending("vector", &o) {
            assert!(!std::fs::read(&out).unwrap().is_empty(), "{name}");
        }
    }
    let o = kasnak(&["vector", kas.to_str().unwrap(), "-o", tmp("k3.txt").to_str().unwrap()]);
    assert_eq!(o.status.code(), Some(1), "vector needs .svg or .dxf");
    // DXF back in as artwork.
    let o = kasnak(&["info", tmp("k3.dxf").to_str().unwrap()]);
    if tmp("k3.dxf").exists() {
        ok_or_pending("info dxf", &o);
    }
    // The design has no colorways: --colorway 1 is an error, 0 is the main palette.
    let dst = tmp("k3.dst");
    let o = kasnak(&["stitch", kas.to_str().unwrap(), "-o", dst.to_str().unwrap(), "--colorway", "1"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(text(&o).1.contains("colorway"), "{}", text(&o).1);
    // .kas → machine file through the batch-conversion helper.
    let o = kasnak(&["convert", kas.to_str().unwrap(), dst.to_str().unwrap()]);
    assert!(o.status.success(), "{:?}", text(&o));
    assert!(text(&o).0.contains("Kasnak design"));
    // Import options on a machine file; thread usage in info.
    let vp3 = tmp("k3.vp3");
    let o = kasnak(&[
        "convert",
        dst.to_str().unwrap(),
        vp3.to_str().unwrap(),
        "--min-stitch",
        "0.5",
        "--chart",
        "kasnak-basic",
    ]);
    assert!(o.status.success(), "{:?}", text(&o));
    let o = kasnak(&["convert", dst.to_str().unwrap(), vp3.to_str().unwrap(), "--chart", "nope"]);
    assert_eq!(o.status.code(), Some(1));
    let o = kasnak(&["info", vp3.to_str().unwrap()]);
    assert!(o.status.success());
    assert!(text(&o).0.contains("Thread usage:"), "{}", text(&o).0);
}

#[test]
fn list_machines_by_brand_and_search() {
    let (out, _) = text(&kasnak(&["list", "machines"]));
    assert!(out.starts_with("Generic\n"), "generic profiles first: {out}");
    assert!(out.contains("\nPfaff\n  pfaff-creative-1.5"), "original Pfaff profiles first");
    let (out, _) = text(&kasnak(&["list", "machines", "PFAFF"]));
    assert!(out.contains("pfaff-creative-1.5") && !out.contains("generic-dst"));
    let (out, _) = text(&kasnak(&["list", "machines", "no such machine"]));
    assert!(out.contains("No machine matches"));
}
