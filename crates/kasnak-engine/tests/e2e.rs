//! End-to-end journeys through the public engine API (inputs in `tests/e2e/`).
//!
//! These tests use the real implementations of every engine crate. While a dependency still
//! returns `Error::NotImplemented`, the affected journey prints a clear "SKIPPED" message and
//! returns; every other error fails the test.

use kasnak_engine::core::{
    Command, Error, FillParams, LockSettings, Object, Path, Point, RunParams, SatinParams, Shape, StitchKind,
    StitchPattern, TextSpec,
};
use kasnak_engine::{AutoDigitizeOptions, Engine, Format, Severity, SvgImportOptions};

fn e2e_dir() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/e2e")
}

/// `Ok(Some(v))`, `Ok(None)` when not implemented yet (prints why), panics on other errors.
fn pending<T>(what: &str, r: Result<T, Error>) -> Option<T> {
    match r {
        Ok(v) => Some(v),
        Err(Error::NotImplemented(dep)) => {
            eprintln!("SKIPPED {what}: dependency not implemented yet ({dep})");
            None
        }
        Err(e) => panic!("{what} failed: {e}"),
    }
}

/// A design built through commands: rect fill + satin border + run + text.
fn build_design(e: &mut Engine) {
    let fill = Object::new(
        Shape::Path { path: Path::rect(-30.0, -20.0, 60.0, 40.0) },
        StitchKind::Fill(FillParams::default()),
        2,
    )
    .with_name("Background");
    // Satin border: open centre line around the rectangle.
    let border_pts = [
        Point::new(-30.0, -20.0),
        Point::new(30.0, -20.0),
        Point::new(30.0, 20.0),
        Point::new(-30.0, 20.0),
        Point::new(-30.0, -20.0),
    ];
    let border = Object::new(
        Shape::Path { path: Path::polyline(&border_pts, false) },
        StitchKind::Satin(SatinParams { width: 2.5, ..Default::default() }),
        3,
    )
    .with_name("Border");
    let run = Object::new(
        Shape::Path { path: Path::polyline(&[Point::new(-25.0, 12.0), Point::new(25.0, 12.0)], false) },
        StitchKind::Run(RunParams { length: 2.5, repeats: 3, ..Default::default() }),
        0,
    )
    .with_name("Line");
    let text = Object::new(
        Shape::Text(TextSpec { text: "Kasnak".into(), height_mm: 9.0, ..Default::default() }),
        StitchKind::Satin(SatinParams::default()),
        1,
    )
    .with_name("Title");
    e.apply(Command::Batch {
        commands: [fill, border, run, text]
            .into_iter()
            .map(|object| Command::AddObject { object, index: None })
            .collect(),
        label: "Build".into(),
    })
    .unwrap();
    // Make the white text visible on the fill: dark thread.
    let mut palette = e.design().palette.clone();
    palette[1] = palette[0].clone();
    palette[1].name = "Black text".into();
    palette[1].color = kasnak_engine::core::Rgb::new(20, 20, 30);
    e.apply(Command::SetPalette { palette }).unwrap();
}

/// Export `pattern` as every format, re-import each file and compare.
fn export_reimport_all(e: &mut Engine, journey: &str) {
    let pattern = e.stitch_pattern().unwrap();
    for format in Format::ALL {
        let what = format!("{journey}: export {}", format.extension());
        let Some(bytes) = pending(&what, e.export(format)) else { continue };
        assert!(!bytes.is_empty(), "{what}: empty file");
        let mut back = Engine::new();
        let name = format!("roundtrip.{}", format.extension());
        let what = format!("{journey}: re-import {}", format.extension());
        let Some(ids) = pending(&what, back.import_machine_file(&name, &bytes)) else { continue };
        assert!(!ids.is_empty(), "{what}: no objects");
        let again = back.stitch_pattern().unwrap();
        compare_patterns(&what, &pattern, &again);
    }
}

fn compare_patterns(what: &str, a: &StitchPattern, b: &StitchPattern) {
    let (sa, sb) = (a.stitch_count() as f64, b.stitch_count() as f64);
    let tol = (sa * 0.01).max(5.0);
    assert!((sa - sb).abs() <= tol, "{what}: stitch count {sb} vs exported {sa}");
    assert_eq!(a.color_change_count(), b.color_change_count(), "{what}: color changes");
    let (ba, bb) = (a.bounds(), b.bounds());
    for (x, y) in [(ba.min, bb.min), (ba.max, bb.max)] {
        assert!(x.dist(y) <= 0.5, "{what}: bounds {ba:?} vs {bb:?}");
    }
}

#[test]
fn journey_commands_stats_validate_export_reimport_kas() {
    let mut e = Engine::new();
    build_design(&mut e);
    assert_eq!(e.design().objects.len(), 4);
    assert_eq!(e.undo_label(), Some("Change threads"));

    let failed = e.failed_objects();
    for (id, msg) in &failed {
        let name = &e.design().object(*id).unwrap().name;
        // Only "not implemented" dependencies may fail here.
        assert!(msg.contains("not implemented"), "object {name} failed: {msg}");
        eprintln!("SKIPPED object {name}: {msg}");
    }

    let stats = e.stats().unwrap();
    assert!(stats.stitch_count > 1000, "{stats:?}");
    assert_eq!(stats.object_count, 4);
    // Defaults v6: the background's pull compensation no longer sticks out from under the satin.
    assert!(stats.width_mm >= 59.5 && stats.width_mm < 70.0, "{stats:?}");
    assert!(stats.height_mm >= 40.0 && stats.height_mm < 50.0, "{stats:?}");
    assert!(stats.estimated_seconds > stats.stitch_count as f64 * 60.0 / 1000.0);
    assert_eq!(stats.thread_count, 4 - failed.len(), "one color block per object");

    let warnings = e.validate().unwrap();
    let errors: Vec<_> = warnings
        .iter()
        .filter(|w| w.severity == Severity::Error && !w.message.contains("not implemented"))
        .collect();
    assert!(errors.is_empty(), "unexpected validation errors: {errors:#?}");

    export_reimport_all(&mut e, "built design");

    // .kas save → load equality.
    let bytes = e.save_kas().unwrap();
    let mut loaded = Engine::new();
    loaded.load_kas(&bytes).unwrap();
    assert_eq!(loaded.design().objects, e.design().objects);
    assert_eq!(loaded.design().palette, e.design().palette);
    assert_eq!(loaded.design().settings, e.design().settings);
    assert_eq!(loaded.design().meta.name, e.design().meta.name);
    assert_eq!(loaded.stitch_pattern().unwrap().commands, e.stitch_pattern().unwrap().commands);
    // import_file opens .kas files too.
    let mut via_import = Engine::new();
    let ids = via_import.import_file("design.kas", &bytes).unwrap();
    assert_eq!(ids.len(), 4);
}

#[test]
fn journey_svg_import_export() {
    let svg = std::fs::read_to_string(e2e_dir().join("logo.svg")).unwrap();
    let mut e = Engine::new();
    let options = SvgImportOptions { target_width_mm: Some(60.0), center: true };
    let Some(ids) = pending("SVG import", e.import_svg(&svg, &options)) else { return };
    assert!(ids.len() >= 4, "expected the 4 shapes, got {}", ids.len());
    assert_eq!(e.undo_label(), Some("Import SVG"));
    assert!(e.failed_objects().is_empty(), "{:?}", e.failed_objects());
    let stats = e.stats().unwrap();
    assert!(stats.stitch_count > 500);
    assert!((stats.width_mm - 60.0).abs() < 3.0, "width {}", stats.width_mm);
    assert!(stats.thread_count >= 4);
    // Centered on the origin (= hoop centre).
    let b = e.stitch_pattern().unwrap().bounds();
    assert!(b.center().dist(Point::ZERO) < 3.0, "{b:?}");
    export_reimport_all(&mut e, "svg");
    // One undo removes the whole import.
    assert!(e.undo());
    assert!(e.design().objects.is_empty());
}

#[test]
fn journey_image_digitize_export() {
    let png = test_png(240, 160);
    let mut e = Engine::new();
    let options = AutoDigitizeOptions { width_mm: 60.0, max_colors: 4, ..Default::default() };
    let Some(ids) = pending("auto-digitize", e.auto_digitize(&png, &options)) else { return };
    assert!(!ids.is_empty());
    assert_eq!(e.undo_label(), Some("Auto-digitize image"));
    let stats = e.stats().unwrap();
    assert!(stats.stitch_count > 300, "{stats:?}");
    assert!(stats.width_mm <= 62.0, "{stats:?}");
    assert!(stats.thread_count >= 2, "{stats:?}");
    export_reimport_all(&mut e, "digitized image");
}

#[test]
fn journey_machine_file_convert_and_edit() {
    // A machine file opened, recolored and exported in another format (PLAN §9.2 journey 4).
    let mut src = Engine::new();
    build_design(&mut src);
    let Some(dst) = pending("export dst", src.export(Format::Dst)) else { return };
    let mut e = Engine::new();
    let Some(ids) = pending("import dst", e.import_file("design.dst", &dst)) else { return };
    assert!(!ids.is_empty());
    for id in &ids {
        let o = e.design().object(*id).unwrap();
        assert!(matches!(o.stitch, StitchKind::Imported));
        assert_eq!(o.locks, LockSettings { tie_in: false, tie_off: false, ..o.locks.clone() });
    }
    let before = e.stitch_pattern().unwrap();
    // Recolor the first block.
    let mut palette = e.design().palette.clone();
    let t = e.design().object(ids[0]).unwrap().thread;
    palette[t].color = kasnak_engine::core::Rgb::new(10, 200, 10);
    e.apply(Command::SetPalette { palette }).unwrap();
    let after = e.stitch_pattern().unwrap();
    assert_eq!(before.commands, after.commands, "recoloring does not change stitches");
    assert_eq!(after.threads[0].color, kasnak_engine::core::Rgb::new(10, 200, 10));
    if let Some(jef) = pending("export jef", e.export(Format::Jef)) {
        let mut back = Engine::new();
        if pending("import jef", back.import_machine_file("x.jef", &jef)).is_some() {
            compare_patterns("dst → jef", &after, &back.stitch_pattern().unwrap());
        }
    }
}

// ----- a tiny PNG writer for the digitize journey (stored deflate, no dependencies) -------

fn test_png(w: u32, h: u32) -> Vec<u8> {
    let mut raw = Vec::with_capacity(((w * 3 + 1) * h) as usize);
    for y in 0..h {
        raw.push(0); // filter: none
        for x in 0..w {
            let (fx, fy) = (x as f64, y as f64);
            let in_rect = (20.0..120.0).contains(&fx) && (30.0..130.0).contains(&fy);
            let in_circle = (fx - 170.0).powi(2) + (fy - 80.0).powi(2) < 50.0f64.powi(2);
            let rgb = if in_circle {
                [0, 71, 171]
            } else if in_rect {
                [200, 16, 46]
            } else {
                [255, 255, 255]
            };
            raw.extend_from_slice(&rgb);
        }
    }
    let mut png = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&w.to_be_bytes());
    ihdr.extend_from_slice(&h.to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    chunk(&mut png, b"IHDR", &ihdr);
    chunk(&mut png, b"IDAT", &zlib_stored(&raw));
    chunk(&mut png, b"IEND", &[]);
    png
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let mut c = kind.to_vec();
    c.extend_from_slice(data);
    out.extend_from_slice(&c);
    out.extend_from_slice(&crc32(&c).to_be_bytes());
}

fn zlib_stored(data: &[u8]) -> Vec<u8> {
    let mut out = vec![0x78, 0x01];
    let blocks: Vec<&[u8]> = data.chunks(65_535).collect();
    for (i, b) in blocks.iter().enumerate() {
        out.push(if i + 1 == blocks.len() { 1 } else { 0 });
        let len = b.len() as u16;
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&(!len).to_le_bytes());
        out.extend_from_slice(b);
    }
    let (mut a, mut s) = (1u32, 0u32);
    for &byte in data {
        a = (a + byte as u32) % 65_521;
        s = (s + a) % 65_521;
    }
    out.extend_from_slice(&((s << 16) | a).to_be_bytes());
    out
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    !crc
}
