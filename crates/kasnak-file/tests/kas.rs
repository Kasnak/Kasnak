//! Integration tests for `.kas` files.

use kasnak_core::{
    Affine, CmdKind, Design, Error, FillParams, Object, Path, Point, RunParams, SatinParams, Shape,
    StitchCmd, StitchKind, TextSpec, Thread, Underlay,
};
use kasnak_file::{
    KAS_VERSION, Limits, kas_thumbnail, load_kas, load_kas_file, load_kas_file_with_limits, read_manifest,
    read_preview, save_kas, save_kas_with_extras,
};
use serde_json::{Value, json};
use std::io::{Cursor, Write};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

/// A minimal valid PNG (1×1 transparent pixel).
const PNG_1X1: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52, 0x00,
    0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00,
    0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00, 0x01, 0x00, 0x00, 0x05, 0x00, 0x01,
    0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];

fn sample_design() -> Design {
    let mut d = Design::new();
    d.meta.name = "Test — ünïcödé ✓".into();
    d.meta.author = "io team".into();
    d.meta.created = Some("2026-10-17T10:00:00Z".into());
    d.settings.thread_chart = Some("madeira-polyneon".into());
    d.settings.trim_threshold = Some(3.5);
    d.palette.push(Thread {
        color: kasnak_core::Rgb::new(1, 2, 3),
        name: "Custom".into(),
        brand: Some("Brand".into()),
        code: Some("1234".into()),
    });
    let mut fill = Object::new(
        Shape::Path { path: Path::ellipse(0.0, 0.0, 20.0, 10.0) },
        StitchKind::Fill(FillParams { angle_deg: 30.0, ..Default::default() }),
        2,
    )
    .with_name("Ellipse");
    fill.transform = Affine::rotate(0.3);
    fill.entry = Some(Point::new(-20.0, 0.0));
    fill.underlay = Underlay::None;
    d.objects.push(fill);
    d.objects.push(
        Object::new(
            Shape::Path { path: Path::polyline(&[Point::new(0.0, 0.0), Point::new(10.0, 5.0)], false) },
            StitchKind::Satin(SatinParams { width: 2.5, ..Default::default() }),
            3,
        )
        .with_name("Satin line"),
    );
    d.objects.push(Object::new(
        Shape::Column {
            rail_a: Path::polyline(&[Point::new(0.0, 0.0), Point::new(10.0, 0.0)], false),
            rail_b: Path::polyline(&[Point::new(0.0, 3.0), Point::new(10.0, 3.0)], false),
            rungs: vec![[Point::new(5.0, 0.0), Point::new(5.0, 3.0)]],
        },
        StitchKind::Satin(SatinParams::default()),
        0,
    ));
    d.objects.push(Object::new(
        Shape::Text(TextSpec { text: "Hi\nthere".into(), ..Default::default() }),
        StitchKind::Satin(SatinParams::default()),
        1,
    ));
    d.objects.push(Object::new(
        Shape::Stitches {
            stitches: vec![
                StitchCmd::new(0.0, 0.0, CmdKind::Jump),
                StitchCmd::new(1.0, 1.0, CmdKind::Stitch),
                StitchCmd::new(1.0, 1.0, CmdKind::Trim),
            ],
        },
        StitchKind::Imported,
        4,
    ));
    d.objects.push(Object::new(
        Shape::Points { points: vec![Point::new(0.1, 0.2), Point::new(-3.0, 4.5)] },
        StitchKind::Run(RunParams { length: 2.0, repeats: 3, ..Default::default() }),
        5,
    ));
    d
}

fn make_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zw = ZipWriter::new(Cursor::new(Vec::new()));
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, data) in entries {
        zw.start_file(*name, opts).unwrap();
        zw.write_all(data).unwrap();
    }
    zw.finish().unwrap().into_inner()
}

fn manifest(version: u32, min_reader: Option<u32>) -> Vec<u8> {
    let mut m = json!({"format": "kasnak-design", "version": version, "app": "kasnak 9.9.9"});
    if let Some(r) = min_reader {
        m["min_reader_version"] = json!(r);
    }
    serde_json::to_vec(&m).unwrap()
}

#[test]
fn round_trip_keeps_the_design() {
    let d = sample_design();
    let bytes = save_kas(&d, None).unwrap();
    assert!(bytes.starts_with(b"PK\x03\x04"), "zip container");
    let back = load_kas(&bytes).unwrap();
    assert_eq!(back, d);
    // Saving the loaded design again gives the same design.
    assert_eq!(load_kas(&save_kas(&back, None).unwrap()).unwrap(), d);
}

#[test]
fn round_trip_empty_and_default_designs() {
    for d in [Design::new(), Design { palette: vec![], ..Design::new() }] {
        assert_eq!(load_kas(&save_kas(&d, None).unwrap()).unwrap(), d);
    }
}

#[test]
fn manifest_is_written_first_and_uncompressed() {
    let bytes = save_kas(&sample_design(), None).unwrap();
    // Local header of the first entry: name at offset 30.
    assert_eq!(&bytes[30..43], b"manifest.json");
    let head = String::from_utf8_lossy(&bytes[..300]);
    assert!(head.contains("\"format\": \"kasnak-design\""), "{head}");
    let m = read_manifest(&bytes).unwrap();
    assert_eq!(m.format, "kasnak-design");
    assert_eq!(m.version, KAS_VERSION);
    assert!(m.app.starts_with("kasnak "));
    let created = m.created.expect("native builds have a clock");
    assert!(created.ends_with('Z') && created.len() == 20, "{created}");
}

#[test]
fn preview_is_stored_and_returned() {
    let d = sample_design();
    let bytes = save_kas(&d, Some(PNG_1X1)).unwrap();
    assert_eq!(read_preview(&bytes).as_deref(), Some(PNG_1X1));
    assert_eq!(kas_thumbnail(&bytes).as_deref(), Some(PNG_1X1));
    let f = load_kas_file(&bytes).unwrap();
    assert_eq!(f.preview_png.as_deref(), Some(PNG_1X1));
    assert_eq!(f.design, d);

    // No preview.
    let none = save_kas(&d, None).unwrap();
    assert_eq!(read_preview(&none), None);
    assert_eq!(kas_thumbnail(&none), None);

    // Not a PNG: left out instead of failing the save.
    let bad = save_kas(&d, Some(b"definitely not a png")).unwrap();
    assert_eq!(read_preview(&bad), None);
    assert_eq!(load_kas(&bad).unwrap(), d);

    // Garbage input.
    assert_eq!(read_preview(b"garbage"), None);
    assert_eq!(kas_thumbnail(&[]), None);
}

#[test]
fn legacy_plain_json_is_accepted() {
    let d = sample_design();
    let legacy = serde_json::to_vec_pretty(&d).unwrap();
    assert_eq!(load_kas(&legacy).unwrap(), d);
    let f = load_kas_file(&legacy).unwrap();
    assert!(f.legacy_json);
    assert_eq!(f.manifest.version, 0);
    // UTF-8 BOM and leading whitespace.
    let mut bom = b"\xEF\xBB\xBF \n".to_vec();
    bom.extend_from_slice(&legacy);
    assert_eq!(load_kas(&bom).unwrap(), d);
    // Minimal legacy file: missing members get defaults.
    let minimal = load_kas(br#"{"objects": []}"#).unwrap();
    assert!(minimal.objects.is_empty());
}

#[test]
fn garbage_and_corrupted_inputs_are_errors() {
    let cases: Vec<Vec<u8>> = vec![
        vec![],
        b"hello world".to_vec(),
        b"{".to_vec(),
        b"{\"foo\": 1}".to_vec(),
        b"[1, 2, 3]".to_vec(),
        b"{\"objects\": 5}".to_vec(),
        b"PK\x03\x04".to_vec(),
        b"PK\x05\x06".to_vec(),
        vec![0u8; 1000],
        b"\x89PNG\r\n\x1a\n".to_vec(),
    ];
    for c in &cases {
        assert!(load_kas(c).is_err(), "should fail: {:?}", String::from_utf8_lossy(c));
        assert!(load_kas_file(c).is_err());
    }
}

#[test]
fn truncated_and_bit_flipped_files_never_panic() {
    let bytes = save_kas(&sample_design(), Some(PNG_1X1)).unwrap();
    for len in (0..bytes.len()).step_by(7) {
        let _ = load_kas(&bytes[..len]);
        let _ = read_manifest(&bytes[..len]);
        let _ = kas_thumbnail(&bytes[..len]);
    }
    // Deterministic pseudo-random bit flips (xorshift).
    let mut state: u64 = 0x9E37_79B9_7F4A_7C15;
    for _ in 0..2000 {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        let mut copy = bytes.clone();
        let pos = (state % copy.len() as u64) as usize;
        copy[pos] ^= 1 << (state >> 61);
        let _ = load_kas_file(&copy);
        let _ = read_preview(&copy);
    }
}

#[test]
fn zip_without_design_or_with_bad_json_fails() {
    let no_design = make_zip(&[("manifest.json", &manifest(1, None))]);
    let err = load_kas(&no_design).unwrap_err();
    assert!(err.to_string().contains("design.json"), "{err}");

    let bad_json = make_zip(&[("manifest.json", &manifest(1, None)), ("design.json", b"{\"objects\": [")]);
    assert!(matches!(load_kas(&bad_json), Err(Error::Parse(_))));

    let bad_manifest = make_zip(&[("manifest.json", b"[]"), ("design.json", b"{}")]);
    assert!(load_kas(&bad_manifest).is_err());

    let wrong_format =
        make_zip(&[("manifest.json", br#"{"format":"other","version":1}"#), ("design.json", b"{}")]);
    assert!(load_kas(&wrong_format).is_err());
}

#[test]
fn zip_without_manifest_is_read_leniently() {
    let d = sample_design();
    let z = make_zip(&[("design.json", &serde_json::to_vec(&d).unwrap())]);
    assert_eq!(load_kas(&z).unwrap(), d);
}

#[test]
fn version_handling() {
    let d = sample_design();
    let design = serde_json::to_vec(&d).unwrap();

    let newer = make_zip(&[("manifest.json", &manifest(KAS_VERSION + 1, None)), ("design.json", &design)]);
    let err = load_kas(&newer).unwrap_err();
    assert!(matches!(err, Error::Unsupported(_)), "{err}");
    let msg = err.to_string();
    assert!(msg.contains("newer") || msg.contains("update"), "{msg}");
    assert!(msg.contains("kasnak 9.9.9"), "{msg}");

    // Newer but declared readable by this version: opened.
    let compatible = make_zip(&[
        ("manifest.json", &manifest(KAS_VERSION + 1, Some(KAS_VERSION))),
        ("design.json", &design),
    ]);
    assert_eq!(load_kas(&compatible).unwrap(), d);

    let zero = make_zip(&[("manifest.json", &manifest(0, None)), ("design.json", &design)]);
    assert!(load_kas(&zero).is_err());

    let current = make_zip(&[("manifest.json", &manifest(KAS_VERSION, None)), ("design.json", &design)]);
    assert_eq!(load_kas(&current).unwrap(), d);
}

#[test]
fn zip_bomb_entries_are_rejected() {
    // 8 MB of zeros compresses to a few KB.
    let big = vec![b' '; 8 * 1024 * 1024];
    let z = make_zip(&[("manifest.json", &manifest(1, None)), ("design.json", &big)]);
    assert!(z.len() < 100_000, "{}", z.len());
    let limits = Limits { max_design_bytes: 1024 * 1024, ..Limits::default() };
    let err = load_kas_file_with_limits(&z, &limits).unwrap_err();
    assert!(err.to_string().contains("zip bomb"), "{err}");

    let total = Limits { max_total_bytes: 4 * 1024 * 1024, ..Limits::default() };
    let assets = make_zip(&[
        ("manifest.json", &manifest(1, None)),
        ("design.json", b"{}"),
        ("assets/a.bin", &big[..3_000_000]),
        ("assets/b.bin", &big[..3_000_000]),
    ]);
    assert!(load_kas_file_with_limits(&assets, &total).is_err());

    // Default limit for other entries (64 MB) with a real 65 MB entry.
    let huge = vec![0u8; 65 * 1024 * 1024];
    let z =
        make_zip(&[("manifest.json", &manifest(1, None)), ("design.json", b"{}"), ("assets/huge", &huge)]);
    assert!(load_kas_file(&z).is_err());
    // `load_kas` does not need assets and skips them without decompressing.
    assert!(load_kas(&z).is_ok());
}

#[test]
fn lying_size_headers_are_caught() {
    let big = vec![b'x'; 2 * 1024 * 1024];
    let mut z = make_zip(&[("manifest.json", &manifest(1, None)), ("design.json", &big)]);
    // Patch every declared uncompressed size of 2 MiB (local + central headers) to 10 bytes.
    let declared = (big.len() as u32).to_le_bytes();
    let mut patched = 0;
    for i in 0..z.len() - 4 {
        if z[i..i + 4] == declared {
            z[i..i + 4].copy_from_slice(&10u32.to_le_bytes());
            patched += 1;
        }
    }
    assert!(patched >= 2);
    let limits = Limits { max_design_bytes: 1024 * 1024, ..Limits::default() };
    assert!(load_kas_file_with_limits(&z, &limits).is_err());
}

#[test]
fn too_many_entries() {
    let names: Vec<String> = (0..50).map(|i| format!("assets/{i}")).collect();
    let mut entries: Vec<(&str, &[u8])> = vec![("design.json", b"{}")];
    entries.extend(names.iter().map(|n| (n.as_str(), &b"x"[..])));
    let z = make_zip(&entries);
    let limits = Limits { max_entries: 20, ..Limits::default() };
    assert!(load_kas_file_with_limits(&z, &limits).is_err());
    assert!(load_kas_file(&z).is_ok());
}

#[test]
fn unknown_fields_and_entries_survive_load_save() {
    let d = sample_design();
    let mut raw: Value = serde_json::to_value(&d).unwrap();
    raw["future_root"] = json!({"x": 1});
    raw["meta"]["license"] = json!("CC-BY");
    raw["settings"]["hoop_rotation"] = json!(90);
    raw["palette"][0]["lab"] = json!([10.0, 0.0, 0.0]);
    raw["objects"][0]["glow"] = json!(true);
    raw["objects"][0]["stitch"]["randomize"] = json!(0.2);
    raw["objects"][1]["shape"]["path"]["subpaths"][0]["nodes"][0]["pressure"] = json!(0.5);
    let id0 = d.objects[0].id.to_string();
    let id1 = d.objects[1].id.to_string();

    let mut man: Value = serde_json::from_slice(&manifest(KAS_VERSION + 1, Some(KAS_VERSION))).unwrap();
    man["generator_info"] = json!({"plugin": "x"});
    let file = make_zip(&[
        ("manifest.json", &serde_json::to_vec(&man).unwrap()),
        ("design.json", &serde_json::to_vec(&raw).unwrap()),
        ("assets/font.ttf", b"FONTDATA"),
        ("cache/stitches.bin", b"stale"),
    ]);

    let loaded = load_kas_file(&file).unwrap();
    assert_eq!(loaded.design, d);
    let mut paths = loaded.extras.unknown_field_paths();
    paths.sort();
    let mut expected = vec![
        "future_root".to_string(),
        "meta.license".into(),
        "settings.hoop_rotation".into(),
        "palette[0].lab".into(),
        format!("objects[{id0}].glow"),
        format!("objects[{id0}].stitch.randomize"),
        format!("objects[{id1}].shape.path.subpaths[0].nodes[0].pressure"),
    ];
    expected.sort();
    assert_eq!(paths, expected);
    assert_eq!(loaded.extras.entries, vec![("assets/font.ttf".to_string(), b"FONTDATA".to_vec())]);

    // Unchanged save: the design JSON is identical to the original raw JSON.
    let saved = save_kas_with_extras(&loaded.design, None, &loaded.extras).unwrap();
    let again = load_kas_file(&saved).unwrap();
    assert_eq!(again.design, d);
    assert_eq!(again.extras.unknown_field_paths().len(), expected.len());
    assert_eq!(again.extras.entries, loaded.extras.entries);
    assert_eq!(again.extras.manifest_extra().get("generator_info"), Some(&json!({"plugin": "x"})));
    assert_eq!(again.manifest.version, KAS_VERSION);

    // Edited: object 0 moved to the end and its stitch type changed; object 1 deleted.
    let mut edited = loaded.design.clone();
    let mut first = edited.objects.remove(0);
    first.stitch = StitchKind::Satin(SatinParams::default());
    edited.objects.remove(0);
    edited.objects.push(first);
    let saved = save_kas_with_extras(&edited, None, &loaded.extras).unwrap();
    let reloaded = load_kas_file(&saved).unwrap();
    assert_eq!(reloaded.design, edited);
    let paths = reloaded.extras.unknown_field_paths();
    assert!(paths.contains(&format!("objects[{id0}].glow")), "{paths:?}");
    assert!(!paths.iter().any(|p| p.contains("randomize")), "stitch type changed: {paths:?}");
    assert!(!paths.iter().any(|p| p.contains("pressure")), "object deleted: {paths:?}");
    assert!(paths.contains(&"future_root".to_string()));

    // The frozen API drops unknown data but still loads the design.
    let plain = save_kas(&load_kas(&file).unwrap(), None).unwrap();
    assert!(!load_kas_file(&plain).unwrap().extras.has_unknown_fields());
}

#[test]
fn legacy_json_with_unknown_fields() {
    let mut raw = serde_json::to_value(sample_design()).unwrap();
    raw["experimental"] = json!([1, 2]);
    let f = load_kas_file(&serde_json::to_vec(&raw).unwrap()).unwrap();
    assert_eq!(f.extras.unknown_field_paths(), vec!["experimental".to_string()]);
    let saved = save_kas_with_extras(&f.design, None, &f.extras).unwrap();
    assert!(read_manifest(&saved).is_ok());
    assert_eq!(load_kas_file(&saved).unwrap().extras.unknown_field_paths(), vec!["experimental".to_string()]);
}

#[test]
fn crc_mismatch_is_detected() {
    // Store design.json uncompressed so a flipped byte still "decompresses".
    let d = sample_design();
    let json = serde_json::to_vec_pretty(&d).unwrap();
    let mut zw = ZipWriter::new(Cursor::new(Vec::new()));
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    zw.start_file("manifest.json", stored).unwrap();
    zw.write_all(&manifest(1, None)).unwrap();
    zw.start_file("design.json", stored).unwrap();
    zw.write_all(&json).unwrap();
    let mut z = zw.finish().unwrap().into_inner();
    assert_eq!(load_kas(&z).unwrap(), d);
    // Change one space of the pretty-printed JSON into a tab: still valid JSON, wrong CRC.
    let start = z.windows(json.len()).position(|w| w == json.as_slice()).unwrap();
    let off = start + json.iter().position(|&c| c == b' ').unwrap();
    z[off] = b'\t';
    let err = load_kas(&z).unwrap_err();
    assert!(err.to_string().contains("corrupted"), "{err}");
}

#[test]
fn non_finite_numbers_are_refused_on_save() {
    let mut d = sample_design();
    d.objects.push(Object::new(
        Shape::Points { points: vec![Point::new(f64::NAN, 1.0)] },
        StitchKind::Manual,
        0,
    ));
    let err = save_kas(&d, None).unwrap_err();
    assert!(matches!(err, Error::Invalid(_)), "{err}");
    d.objects.pop();
    d.settings.travel_threshold = f64::INFINITY;
    assert!(save_kas(&d, None).is_err());
}

#[test]
fn metadata_is_written_and_read_without_the_design() {
    use kasnak_core::{Rgb, StitchPattern};
    use kasnak_file::{DEFAULTS_VERSION, KasExtras, KasMetadata, read_metadata, save_kas_with_metadata};
    let d = sample_design();
    let mut red = Thread::new(Rgb::new(200, 0, 0), "Red");
    red.brand = Some("Isacord 40".into());
    red.code = Some("1902".into());
    let pattern = StitchPattern {
        commands: vec![
            StitchCmd::new(0.0, 0.0, CmdKind::Stitch),
            StitchCmd::new(40.0, 25.0, CmdKind::Stitch),
            StitchCmd::new(40.0, 25.0, CmdKind::Trim),
            StitchCmd::new(40.0, 25.0, CmdKind::ColorChange),
            StitchCmd::new(5.0, 5.0, CmdKind::Stitch),
        ],
        threads: vec![red.clone(), Thread::new(Rgb::new(0, 0, 200), "Blue")],
        name: String::new(),
    };
    let bytes = save_kas_with_metadata(&d, None, &KasExtras::default(), &KasMetadata::from_pattern(&pattern))
        .unwrap();
    let m = read_metadata(&bytes).unwrap();
    assert_eq!(m.title.as_deref(), Some(d.meta.name.as_str()));
    assert_eq!(m.author.as_deref(), Some("io team"));
    assert_eq!(m.machine.as_deref(), Some(d.settings.machine.as_str()));
    assert_eq!(m.hoop, None);
    assert_eq!(m.fabric.as_deref(), Some(d.settings.fabric.as_str()));
    assert_eq!((m.width_mm, m.height_mm), (Some(40.0), Some(25.0)));
    assert_eq!((m.stitch_count, m.color_count, m.trim_count), (Some(3), Some(2), Some(1)));
    let threads = m.threads.clone().unwrap();
    assert_eq!(threads[0], red, "brand and code kept");
    assert_eq!(m.app_version.as_deref(), Some(env!("CARGO_PKG_VERSION")));
    assert_eq!(m.defaults_version, Some(DEFAULTS_VERSION));
    assert_eq!(load_kas_file(&bytes).unwrap().metadata(), m);
    assert_eq!(load_kas(&bytes).unwrap(), d);

    // The frozen save writes the design-derived members only.
    let plain = read_metadata(&save_kas(&d, None).unwrap()).unwrap();
    assert_eq!(plain.title, m.title);
    assert_eq!(plain.stitch_count, None);
    assert_eq!(plain.defaults_version, Some(DEFAULTS_VERSION));

    // read_metadata never touches design.json (here: not even valid JSON).
    let man = String::from_utf8(read_manifest_bytes(&bytes)).unwrap();
    let broken = make_zip(&[("manifest.json", man.as_bytes()), ("design.json", b"{ not json")]);
    assert_eq!(read_metadata(&broken).unwrap(), m);
    assert!(load_kas(&broken).is_err());
    assert!(read_metadata(b"garbage").is_err());
}

/// The raw manifest.json of a .kas file.
fn read_manifest_bytes(kas: &[u8]) -> Vec<u8> {
    let mut z = zip::ZipArchive::new(Cursor::new(kas)).unwrap();
    let mut f = z.by_name("manifest.json").unwrap();
    let mut out = Vec::new();
    std::io::Read::read_to_end(&mut f, &mut out).unwrap();
    out
}

#[test]
fn metadata_is_optional_and_lenient() {
    use kasnak_file::{KasMetadata, read_metadata, save_kas_with_metadata};
    let d = sample_design();
    let design = serde_json::to_vec(&d).unwrap();
    // design.json written before `settings.defaults_version` existed.
    let mut old_json: Value = serde_json::to_value(&d).unwrap();
    old_json["settings"].as_object_mut().unwrap().remove("defaults_version");
    let old_design = serde_json::to_vec(&old_json).unwrap();

    // Older file: no metadata, no generation in the design → generation 1, for both loaders.
    let old = make_zip(&[("manifest.json", &manifest(1, None)), ("design.json", &old_design)]);
    assert_eq!(read_metadata(&old).unwrap(), KasMetadata::default());
    let f = load_kas_file(&old).unwrap();
    assert_eq!(f.defaults_version(), 1, "files without the field are generation 1");
    assert_eq!(load_kas(&old).unwrap().settings.defaults_version, 1);
    assert_eq!(load_kas(&old_design).unwrap().settings.defaults_version, 1, "legacy JSON");
    let resaved = save_kas_with_extras(&f.design, None, &f.extras).unwrap();
    assert_eq!(read_metadata(&resaved).unwrap().defaults_version, Some(1));

    // No generation in the design but one in the manifest summary: the summary's is used.
    let mut m: Value = serde_json::from_slice(&manifest(1, None)).unwrap();
    m["metadata"] = json!({ "defaults_version": 3, "stitch_count": "lots", "future_member": [1] });
    let gen3 = make_zip(&[("manifest.json", &serde_json::to_vec(&m).unwrap()), ("design.json", &old_design)]);
    let f = load_kas_file(&gen3).unwrap();
    assert_eq!(f.defaults_version(), 3);
    assert_eq!(load_kas(&gen3).unwrap().settings.defaults_version, 3);
    let meta = f.metadata();
    assert_eq!(meta.stitch_count, None, "malformed member ignored");
    assert!(meta.extra.contains_key("future_member"));
    let resaved = read_metadata(&save_kas_with_extras(&f.design, None, &f.extras).unwrap()).unwrap();
    assert_eq!(resaved.defaults_version, Some(3), "kept through load → save");
    assert!(resaved.extra.is_empty(), "stale unknown summary members are not written back");

    // The design's own value is the source of truth (the summary only mirrors it).
    let mut d5 = d.clone();
    d5.settings.defaults_version = 5;
    let stale = KasMetadata { defaults_version: Some(2), ..Default::default() };
    let b = save_kas_with_metadata(&d5, None, &f.extras, &stale).unwrap();
    assert_eq!(read_metadata(&b).unwrap().defaults_version, Some(5));
    assert_eq!(load_kas(&b).unwrap().settings.defaults_version, 5);

    // A metadata section of the wrong type does not prevent opening the design.
    m["metadata"] = json!("garbage");
    let odd = make_zip(&[("manifest.json", &serde_json::to_vec(&m).unwrap()), ("design.json", &design)]);
    assert_eq!(load_kas(&odd).unwrap(), d);
    assert_eq!(read_metadata(&odd).unwrap(), KasMetadata::default());
}

/// Width and height from a baseline JPEG's SOF0 segment.
fn jpeg_size(jpeg: &[u8]) -> Option<(u16, u16)> {
    let mut i = 2;
    while i + 9 < jpeg.len() {
        if jpeg[i] != 0xFF {
            return None;
        }
        let marker = jpeg[i + 1];
        let len = u16::from_be_bytes([jpeg[i + 2], jpeg[i + 3]]) as usize;
        if marker == 0xC0 {
            let h = u16::from_be_bytes([jpeg[i + 5], jpeg[i + 6]]);
            let w = u16::from_be_bytes([jpeg[i + 7], jpeg[i + 8]]);
            return Some((w, h));
        }
        i += 2 + len;
    }
    None
}

#[test]
fn thumbnail_jpeg_is_stored_after_the_manifest() {
    use kasnak_core::{Rgb, StitchPattern};
    use kasnak_file::{KasSave, THUMBNAIL_ENTRY, read_thumbnail_jpeg, save_kas_with};
    let d = sample_design();
    let pattern = StitchPattern {
        commands: (0..200)
            .map(|i| StitchCmd::new((i % 20) as f64, (i / 20) as f64 * 0.4, CmdKind::Stitch))
            .collect(),
        threads: vec![Thread::new(Rgb::new(0, 71, 171), "Blue")],
        name: String::new(),
    };
    let jpeg = kasnak_render::render_thumbnail_jpeg(&pattern).unwrap();
    let bytes = save_kas_with(
        &d,
        &KasSave { thumbnail_jpeg: Some(&jpeg), preview_png: Some(PNG_1X1), ..KasSave::default() },
    )
    .unwrap();

    let thumb = read_thumbnail_jpeg(&bytes).unwrap();
    assert_eq!(thumb, jpeg);
    assert!(thumb.starts_with(&[0xFF, 0xD8, 0xFF]));
    assert_eq!(jpeg_size(&thumb), Some((512, 512)));

    // Second entry, stored (uncompressed), so shell extensions can copy it out directly.
    let mut z = zip::ZipArchive::new(Cursor::new(&bytes[..])).unwrap();
    let name = |i| z.name_for_index(i).unwrap().unwrap().into_owned();
    assert_eq!(name(0), "manifest.json");
    assert_eq!(name(1), THUMBNAIL_ENTRY);
    let entry = z.by_name(THUMBNAIL_ENTRY).unwrap();
    assert_eq!(entry.compression(), CompressionMethod::Stored);
    assert_eq!(entry.compressed_size(), jpeg.len() as u64);
    drop(entry);
    let pos = bytes.windows(jpeg.len().min(64)).position(|w| w == &jpeg[..64]).unwrap();
    assert!(pos < 4096, "right after the small manifest (offset {pos})");

    let f = load_kas_file(&bytes).unwrap();
    assert_eq!(f.thumbnail_jpeg.as_deref(), Some(jpeg.as_slice()));
    assert_eq!(f.preview_png.as_deref(), Some(PNG_1X1), "preview.png is kept as is");
    assert_eq!(f.design, d);
    assert!(f.extras.entries.is_empty(), "the thumbnail is not an unknown entry");
    // Not carried over implicitly: a re-save without a fresh thumbnail has none.
    let resaved = save_kas_with_extras(&f.design, None, &f.extras).unwrap();
    assert_eq!(read_thumbnail_jpeg(&resaved), None);

    // Not a JPEG: left out. Files without one / garbage: None.
    let bad = save_kas_with(&d, &KasSave { thumbnail_jpeg: Some(b"nope"), ..KasSave::default() }).unwrap();
    assert_eq!(read_thumbnail_jpeg(&bad), None);
    assert_eq!(read_thumbnail_jpeg(&save_kas(&d, None).unwrap()), None);
    assert_eq!(read_thumbnail_jpeg(b"garbage"), None);
    assert_eq!(read_thumbnail_jpeg(&serde_json::to_vec(&d).unwrap()), None);
}

#[test]
fn read_thumbnail_jpeg_is_fast_on_large_files() {
    use kasnak_file::{KasSave, read_thumbnail_jpeg, save_kas_with};
    let mut d = sample_design();
    let points: Vec<Point> =
        (0..400_000).map(|i| Point::new(i as f64 * 0.001, (i % 997) as f64 * 0.013)).collect();
    d.objects.push(Object::new(Shape::Points { points }, StitchKind::Manual, 0));
    let jpeg = kasnak_render::render_thumbnail_jpeg(&kasnak_core::StitchPattern::default()).unwrap();
    let bytes = save_kas_with(&d, &KasSave { thumbnail_jpeg: Some(&jpeg), ..KasSave::default() }).unwrap();
    assert!(bytes.len() > 2_000_000, "{}", bytes.len());

    let start = std::time::Instant::now();
    for _ in 0..10 {
        assert_eq!(read_thumbnail_jpeg(&bytes).as_deref(), Some(jpeg.as_slice()));
    }
    let per_call = start.elapsed().as_secs_f64() / 10.0;
    let start = std::time::Instant::now();
    load_kas(&bytes).unwrap();
    let load = start.elapsed().as_secs_f64();
    eprintln!("read_thumbnail_jpeg {:.2} ms, load_kas {:.1} ms", per_call * 1000.0, load * 1000.0);
    assert!(per_call < 0.05, "{per_call} s");
    assert!(per_call * 20.0 < load, "much faster than loading the design");
}

/// `.kas` metadata size and the OS thumbnail use the needle drops only: moves to a far design
/// start / end point (SQ-11) change neither, and the size agrees with `kasnak_render`.
#[test]
fn metadata_and_thumbnail_ignore_anchor_moves() {
    use kasnak_core::StitchPattern;
    use kasnak_file::KasMetadata;
    let mut commands = Vec::new();
    for i in 0..=40 {
        let y = i as f64 * 0.5;
        commands.push(StitchCmd::new(if i % 2 == 0 { -12.0 } else { 18.0 }, y - 4.0, CmdKind::Stitch));
    }
    let plain = StitchPattern { commands, threads: vec![Thread::default()], name: String::new() };
    let mut anchored = plain.clone();
    anchored.commands.insert(0, StitchCmd::new(-90.0, 70.0, CmdKind::Jump));
    anchored.commands.insert(1, StitchCmd::new(-12.0, -4.0, CmdKind::Jump));
    anchored.commands.push(StitchCmd::new(18.0, 16.0, CmdKind::Trim));
    anchored.commands.push(StitchCmd::new(100.0, -80.0, CmdKind::Jump));
    anchored.commands.push(StitchCmd::new(100.0, -80.0, CmdKind::End));
    anchored.commands.push(StitchCmd::new(300.0, 300.0, CmdKind::Stitch)); // after End: ignored

    let (a, b) = (KasMetadata::from_pattern(&anchored), KasMetadata::from_pattern(&plain));
    assert_eq!((a.width_mm, a.height_mm), (Some(30.0), Some(20.0)));
    assert_eq!((a.width_mm, a.height_mm), (b.width_mm, b.height_mm));
    let r = kasnak_render::needle_bounds(&anchored);
    assert_eq!((a.width_mm, a.height_mm), (Some(r.width()), Some(r.height())));
    assert_eq!(
        kasnak_render::render_thumbnail_jpeg(&anchored).unwrap(),
        kasnak_render::render_thumbnail_jpeg(&plain).unwrap()
    );
}
