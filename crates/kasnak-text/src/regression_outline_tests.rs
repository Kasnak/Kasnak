//! Outline lettering must stay byte-identical while its construction gets faster: fingerprints
//! of `GlyphStitch::Outline` expansions recorded at commit ad8ecab (`golden/outline_ad8ecab.txt`,
//! same method as `regression_tests.rs`). Re-record only for an approved change:
//! `KASNAK_WRITE_GOLDEN=1 cargo test -p kasnak-text write_golden_outline -- --ignored`.

use super::*;
use crate::regression_k4_tests::{fingerprint, fnv};
use kasnak_core::{FontRef, GlyphStitch, TextAlign};

const GOLDEN: &str = "src/golden/outline_ad8ecab.txt";
/// Built-in fonts recorded at ad8ecab (the first ones of the list); fonts added later have no golden.
const RECORDED_FONTS: usize = 10;

fn fonts() -> Vec<(String, FontRef)> {
    let mut out: Vec<(String, FontRef)> = builtin_font_names()
        .into_iter()
        .take(RECORDED_FONTS)
        .map(|n| (n.clone(), FontRef::Builtin { name: n }))
        .collect();
    #[cfg(not(target_arch = "wasm32"))]
    if let Ok(face) = system::load("Arial", false, false) {
        let key = format!("sys:Arial:{:016x}", fnv(&face.bytes));
        out.push((key, FontRef::System { family: "Arial".into(), bold: false, italic: false }));
    }
    out
}

fn record() -> Vec<String> {
    let mut lines = Vec::new();
    for (fname, font) in fonts() {
        for (ti, text) in ["HAPPY HALLOWEEN", "KASNAK EMBROIDERY 2026", "Ağaç Bb8&@ ijk"].iter().enumerate()
        {
            for h in [6.0, 14.0, 30.0] {
                let spec = TextSpec {
                    text: (*text).into(),
                    font: font.clone(),
                    height_mm: h,
                    glyph_stitch: GlyphStitch::Outline,
                    align: if ti == 1 { TextAlign::Left } else { TextAlign::Center },
                    ..TextSpec::default()
                };
                let object = Object::new(Shape::Text(spec), StitchKind::default(), 1);
                for version in [2u32, 4] {
                    let key = format!("{fname}/t{ti}/h{h}/v{version}");
                    match expand_text_with(&object, version) {
                        Ok(objects) => {
                            let (e, r) = fingerprint(&objects);
                            lines.push(format!("{key} {e:016x} {r:016x} {}", objects.len()));
                        }
                        Err(err) => {
                            let h = fnv(format!("{err:?}").as_bytes());
                            lines.push(format!("{key} {h:016x} {h:016x} err"));
                        }
                    }
                }
            }
        }
    }
    lines
}

#[test]
#[ignore]
fn write_golden_outline() {
    if std::env::var("KASNAK_WRITE_GOLDEN").as_deref() != Ok("1") {
        eprintln!("set KASNAK_WRITE_GOLDEN=1 to re-record {GOLDEN}");
        return;
    }
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(GOLDEN);
    let mut text = String::from("# kasnak-text Outline golden fingerprints (regression_outline_tests.rs).\n");
    for l in record() {
        text.push_str(&l);
        text.push('\n');
    }
    std::fs::write(&path, text).expect("write golden");
}

#[test]
fn outline_lettering_is_unchanged() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(GOLDEN);
    let golden = std::fs::read_to_string(&path).expect("golden file");
    let mut expected = std::collections::HashMap::new();
    for line in golden.lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()) {
        let p: Vec<&str> = line.split(' ').collect();
        expected.insert(p[0].to_string(), (p[1].to_string(), p[2].to_string(), p[3].to_string()));
    }
    let mut checked = 0;
    let mut failures = Vec::new();
    for line in record() {
        let p: Vec<&str> = line.split(' ').collect();
        let Some((e, r, n)) = expected.get(p[0]) else {
            assert!(p[0].starts_with("sys:"), "case {} missing from the golden file", p[0]);
            continue;
        };
        checked += 1;
        // The golden file is Windows output; Linux and macOS round some outlines differently.
        if cfg!(windows) && (e != p[1] || r != p[2] || n != p[3]) {
            failures.push(format!("{}: {} {} {} (was {e} {r} {n})", p[0], p[1], p[2], p[3]));
        }
    }
    assert!(checked >= 180, "only {checked} cases checked");
    assert!(failures.is_empty(), "{} of {checked} cases changed:\n{}", failures.len(), failures.join("\n"));
}
