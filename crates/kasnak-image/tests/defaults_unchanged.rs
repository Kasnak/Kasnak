//! Regression guard: with the wave-K1 image options at their defaults (no crop, no
//! brightness / contrast / sharpen, no thread chart, region mode `fill`), `auto_digitize` and
//! `digitize_region` must produce what they produced before those options existed (the owner
//! tuned the digitizer on his own test images).
//!
//! The expected output lives in `tests/golden/defaults.txt`: per case the threads and, per
//! object, its kind, name, thread, sub-path / node / rung counts, bounds and main stitch
//! parameters. Counts and names must match exactly; numbers within 0.02 (so a last-bit
//! difference in a platform's math library cannot fail the test). It was recorded from the code
//! *before* the K1 options, then re-recorded only for deliberate output changes, each checked to
//! touch nothing else: fills tuck about 0.9 mm (stitched) under satin borders instead of
//! reaching the border's centre (PLAN D-48; shape reach 0.7 mm, then 0.55 mm after the §11
//! measurement) — fill outlines next to borders only; satin columns are cut where they are
//! ≥ 7 mm wide in a tight turn (§11.2) — no PNG sample has such a part; where three or more
//! colors meet only the nearest fill tucks under each spot (one tuck per spot) — the yellow face and
//! the cheeks of `cartoon_face.png` meet under the ends of the smile (bounds unchanged, 3-color
//! stacking 17.5 → 16.6 mm²). Re-record only on
//! purpose: `KASNAK_BLESS=1 cargo test -p kasnak-image --test defaults_unchanged`.

use kasnak_core::{Object, Path, Rect, Shape, StitchKind, Thread};
use kasnak_image::{AutoDigitizeOptions, RegionMode, auto_digitize, digitize_region};
use std::fmt::Write as _;
use std::path::PathBuf;

fn samples_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/samples/images")
}

fn golden_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/defaults.txt")
}

fn path_counts(p: &Path) -> (usize, usize) {
    (p.subpaths.len(), p.subpaths.iter().map(|s| s.nodes.len()).sum())
}

fn describe(out: &mut String, result: kasnak_core::Result<(Vec<Object>, Vec<Thread>)>) {
    let (objects, threads) = match result {
        Ok(r) => r,
        Err(e) => {
            let _ = writeln!(out, "E {e}");
            return;
        }
    };
    for t in &threads {
        let _ = writeln!(
            out,
            "T {} {} | {} | {}",
            t.color.to_hex(),
            t.name,
            t.brand.as_deref().unwrap_or("-"),
            t.code.as_deref().unwrap_or("-")
        );
    }
    for o in &objects {
        let (kind, (subs, nodes), rungs, bounds) = match &o.shape {
            Shape::Path { path } => ("path", path_counts(path), 0, path.bounds()),
            Shape::Column { rail_a, rail_b, rungs } => {
                let (sa, na) = path_counts(rail_a);
                let (sb, nb) = path_counts(rail_b);
                ("column", (sa + sb, na + nb), rungs.len(), rail_a.bounds().union(&rail_b.bounds()))
            }
            _ => ("other", (0, 0), 0, Rect::EMPTY),
        };
        let stitch = match &o.stitch {
            StitchKind::Fill(f) => format!("fill {:.2}", f.angle_deg),
            StitchKind::Satin(s) => format!("satin {:.2} {}", s.width, s.centre_line),
            StitchKind::Run(r) => format!("run {:.3} {}", r.length, r.repeats),
            other => format!("{other:?}").split(['(', ' ', '{']).next().unwrap_or("?").to_string(),
        };
        let _ = writeln!(
            out,
            "O {kind} {stitch} t{} s{subs} n{nodes} r{rungs} {:.3} {:.3} {:.3} {:.3} | {}",
            o.thread, bounds.min.x, bounds.min.y, bounds.max.x, bounds.max.y, o.name
        );
    }
}

/// The recorded cases: (case name, output description).
fn cases() -> Vec<(String, String)> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(samples_dir())
        .expect("sample images")
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            let ext = p.extension().and_then(|x| x.to_str()).unwrap_or("").to_ascii_lowercase();
            // PNG only: lossless, so every platform decodes the same pixels (JPEG decoders may use
            // different SIMD paths).
            ext == "png"
        })
        .collect();
    files.sort();
    let option_sets = [
        ("default", AutoDigitizeOptions::default()),
        (
            "auto-colors detail-1 outlines",
            AutoDigitizeOptions { max_colors: 0, detail: 1.0, outlines: true, ..Default::default() },
        ),
    ];
    let mut out = Vec::new();
    for f in &files {
        let name = f.file_name().unwrap().to_string_lossy().into_owned();
        let bytes = std::fs::read(f).unwrap();
        for (label, o) in &option_sets {
            let mut d = String::new();
            describe(&mut d, auto_digitize(&bytes, o));
            out.push((format!("auto {name} {label}"), d));
        }
        for click in [(60, 60), (200, 200), (300, 300)] {
            let mut d = String::new();
            describe(&mut d, digitize_region(&bytes, click, 0.1, &AutoDigitizeOptions::default(), 0.0));
            out.push((format!("region {name} {},{}", click.0, click.1), d));
        }
    }
    out
}

fn render(cases: &[(String, String)]) -> String {
    let mut s = String::new();
    for (name, d) in cases {
        let _ = write!(s, "== {name}\n{d}");
    }
    s
}

fn same_line(a: &str, b: &str) -> bool {
    let (ta, tb): (Vec<&str>, Vec<&str>) = (a.split(' ').collect(), b.split(' ').collect());
    ta.len() == tb.len()
        && ta.iter().zip(&tb).all(|(x, y)| match (x.parse::<f64>(), y.parse::<f64>()) {
            (Ok(p), Ok(q)) => (p - q).abs() <= 0.02,
            _ => x == y,
        })
}

#[test]
fn default_options_reproduce_the_recorded_output() {
    let now = render(&cases());
    if std::env::var_os("KASNAK_BLESS").is_some() {
        std::fs::create_dir_all(golden_path().parent().unwrap()).unwrap();
        std::fs::write(golden_path(), &now).unwrap();
        return;
    }
    let golden = std::fs::read_to_string(golden_path()).expect("tests/golden/defaults.txt");
    let golden = golden.replace("\r\n", "\n");
    let (g, n): (Vec<&str>, Vec<&str>) = (golden.lines().collect(), now.lines().collect());
    let mut case = "";
    for (i, (a, b)) in g.iter().zip(&n).enumerate() {
        if let Some(c) = a.strip_prefix("== ") {
            case = c;
        }
        assert!(same_line(a, b), "line {}, case {case}:\n  recorded: {a}\n  now:      {b}", i + 1);
    }
    assert_eq!(g.len(), n.len(), "number of lines differs");
}

fn strip_ids(objects: &[Object]) -> String {
    let v: Vec<serde_json::Value> = objects
        .iter()
        .map(|o| {
            let mut j = serde_json::to_value(o).unwrap();
            j.as_object_mut().unwrap().remove("id");
            j
        })
        .collect();
    serde_json::to_string(&v).unwrap()
}

#[test]
fn explicit_neutral_values_change_nothing() {
    // The new fields spelled out with their "unchanged" values (as a front end may send them),
    // a crop of the whole image and an empty chart id give exactly the default output.
    let json = r#"{"crop":null,"brightness":0,"contrast":-0.0,"sharpen":0,"thread_chart":null,"region_mode":"fill"}"#;
    let explicit: AutoDigitizeOptions = serde_json::from_str(json).unwrap();
    assert_eq!(explicit, AutoDigitizeOptions::default());
    for name in ["complex_logo.png", "cartoon_face.png"] {
        let bytes = std::fs::read(samples_dir().join(name)).unwrap();
        let img = image::load_from_memory(&bytes).unwrap();
        let neutral = AutoDigitizeOptions {
            crop: Some(kasnak_image::CropRect {
                x: 0.0,
                y: 0.0,
                width: img.width() as f64,
                height: img.height() as f64,
            }),
            thread_chart: Some(String::new()),
            ..explicit.clone()
        };
        let (a, ta) = auto_digitize(&bytes, &AutoDigitizeOptions::default()).unwrap();
        let (b, tb) = auto_digitize(&bytes, &neutral).unwrap();
        assert_eq!(ta, tb, "{name}");
        assert_eq!(strip_ids(&a), strip_ids(&b), "{name}");
        let (c, tc) = digitize_region(&bytes, (200, 200), 0.1, &AutoDigitizeOptions::default(), 0.0).unwrap();
        let (d, td) = digitize_region(&bytes, (200, 200), 0.1, &neutral, 0.0).unwrap();
        assert_eq!((tc, strip_ids(&c)), (td, strip_ids(&d)), "{name}: digitize_region ignores the crop");
    }
}

#[test]
fn wave_k1_option_names_match_the_typescript_contract() {
    // packages/engine-api/src/types.ts: AutoDigitizeOptions, RegionMode, ColorPreview.
    let o: AutoDigitizeOptions = serde_json::from_str(
        r#"{"crop":{"x":1.5,"y":2,"width":30,"height":40},"brightness":0.25,"contrast":-0.5,
            "sharpen":0.75,"thread_chart":"brother-pec","region_mode":"centre_run"}"#,
    )
    .unwrap();
    assert_eq!(o.crop, Some(kasnak_image::CropRect { x: 1.5, y: 2.0, width: 30.0, height: 40.0 }));
    assert_eq!((o.brightness, o.contrast, o.sharpen), (0.25, -0.5, 0.75));
    assert_eq!(o.thread_chart.as_deref(), Some("brother-pec"));
    assert_eq!(o.region_mode, RegionMode::CentreRun);
    for (mode, name) in [
        (RegionMode::Fill, "fill"),
        (RegionMode::Satin, "satin"),
        (RegionMode::CentreRun, "centre_run"),
        (RegionMode::OutlineRun, "outline_run"),
    ] {
        assert_eq!(serde_json::to_value(mode).unwrap(), serde_json::json!(name));
    }
    let v = serde_json::to_value(AutoDigitizeOptions::default()).unwrap();
    for key in ["crop", "brightness", "contrast", "sharpen", "thread_chart", "region_mode"] {
        assert!(v.get(key).is_some(), "{key}");
    }
    let p = kasnak_image::ColorPreview {
        png: vec![1, 2],
        width_px: 3,
        height_px: 4,
        palette: vec!["#112233".into()],
        thread_names: vec![],
    };
    let j = serde_json::to_value(&p).unwrap();
    let mut keys: Vec<&str> = j.as_object().unwrap().keys().map(|k| k.as_str()).collect();
    keys.sort();
    assert_eq!(keys, ["height_px", "palette", "png", "thread_names", "width_px"]);
}
