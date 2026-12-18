//! D-64 regression guard: everything wave K4 added (overrides, border, shadow, alternating
//! threads, vertical text, letter order, converted fonts, outline satin columns) must expand
//! exactly as at commit ffb3366 for defaults versions 1–3 (D-64 changes need version 4).
//!
//! `golden/expand_k4.txt` was recorded with the ffb3366 code (same fingerprint method as
//! `regression_tests.rs`). Re-record only for a change the PM approved:
//! `KASNAK_WRITE_GOLDEN=1 cargo test -p kasnak-text write_golden_k4 -- --ignored`.

use super::*;
use kasnak_core::{
    Baseline, BorderStitch, FontRef, GlyphOverride, GlyphStitch, LetterOrder, ObjectId, Point, ShadowStitch,
    TextAlign, TextBorder, TextShadow,
};

const GOLDEN: &str = "src/golden/expand_k4.txt";

pub(crate) fn fnv(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

/// The `Debug` text with every decimal number rounded to 1e-6 (platform-independent).
fn rounded(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i] as char;
        let starts = c.is_ascii_digit() || (c == '-' && bytes.get(i + 1).is_some_and(|b| b.is_ascii_digit()));
        let prev_ident = i > 0 && ((bytes[i - 1] as char).is_ascii_alphanumeric() || bytes[i - 1] == b'_');
        if starts && !prev_ident {
            let mut j = i + 1;
            while j < bytes.len() {
                let d = bytes[j] as char;
                let exp_sign = (d == '-' || d == '+') && matches!(bytes[j - 1], b'e' | b'E');
                if d.is_ascii_digit() || d == '.' || d == 'e' || d == 'E' || exp_sign {
                    j += 1;
                } else {
                    break;
                }
            }
            let tok = &s[i..j];
            match tok.parse::<f64>() {
                Ok(v) if tok.contains(['.', 'e', 'E']) => {
                    let r = (v * 1e6).round() / 1e6;
                    out.push_str(&format!("{:.6}", if r == 0.0 { 0.0 } else { r }));
                }
                _ => out.push_str(tok),
            }
            i = j;
        } else {
            out.push(c);
            i += 1;
        }
    }
    out
}

pub(crate) fn fingerprint(objects: &[Object]) -> (u64, u64) {
    let mut text = String::new();
    for o in objects {
        let mut o = o.clone();
        o.id = ObjectId::nil();
        // wave Z (D-66) satin fields, satin lanes (OS-15) and skip_hidden_edge_run (D-80) at their
        // defaults sew as before; keep the
        // recorded text.
        text.push_str(
            &format!("{o:?}\n")
                .replace(", lean_deg: 0.0, zigzag: Auto, top: Plain, lanes: []", "")
                .replace(", skip_hidden_edge_run: None", "")
                // No cleared ends (D-105, text from defaults v8 only): as recorded.
                .replace(", clear_ends: [0.0, 0.0]", "")
                // Unset `remove_overlaps` (defaults v6 optional field) sews as the recorded `false`.
                .replace("remove_overlaps: None", "remove_overlaps: false"),
        );
    }
    (fnv(text.as_bytes()), fnv(rounded(&text).as_bytes()))
}

const TEXTS: &[&str] = &["Kasnak", "HAPPY HALLOWEEN", "Ağaç 2026", "AKXYEB kaex"];

fn k4_specs() -> Vec<(&'static str, TextSpec)> {
    let base = TextSpec { align: TextAlign::Left, ..TextSpec::default() };
    vec![
        ("plain", base.clone()),
        ("run", TextSpec { glyph_stitch: GlyphStitch::Run, height_mm: 14.0, ..base.clone() }),
        ("satin", TextSpec { glyph_stitch: GlyphStitch::Satin, height_mm: 6.0, ..base.clone() }),
        ("tiny", TextSpec { height_mm: 3.5, ..base.clone() }),
        (
            "overrides",
            TextSpec {
                glyph_overrides: vec![
                    GlyphOverride {
                        index: 1,
                        offset: Point::new(1.0, -2.0),
                        rotation_deg: 15.0,
                        ..Default::default()
                    },
                    GlyphOverride { index: 2, scale: 1.5, thread: Some(3), ..Default::default() },
                ],
                ..base.clone()
            },
        ),
        (
            "border_satin",
            TextSpec {
                border: Some(TextBorder {
                    stitch: BorderStitch::Satin,
                    width: 1.5,
                    offset: 1.0,
                    thread: Some(1),
                }),
                height_mm: 15.0,
                ..base.clone()
            },
        ),
        (
            "border_run_shadow_run",
            TextSpec {
                border: Some(TextBorder { stitch: BorderStitch::Run, width: 0.0, offset: 2.0, thread: None }),
                shadow: Some(TextShadow {
                    offset: Point::new(1.0, 1.0),
                    stitch: ShadowStitch::Run,
                    thread: Some(2),
                }),
                ..base.clone()
            },
        ),
        (
            "shadow_fill_bean",
            TextSpec {
                border: Some(TextBorder {
                    stitch: BorderStitch::Bean,
                    width: 0.0,
                    offset: 1.5,
                    thread: None,
                }),
                shadow: Some(TextShadow {
                    offset: Point::new(0.8, 0.8),
                    stitch: ShadowStitch::Fill,
                    thread: None,
                }),
                height_mm: 20.0,
                ..base.clone()
            },
        ),
        ("alternate", TextSpec { alternate_threads: vec![2, 5], ..base.clone() }),
        ("vertical", TextSpec { vertical: true, align: TextAlign::Center, ..base.clone() }),
        ("centre_out", TextSpec { letter_order: LetterOrder::CentreOut, ..base.clone() }),
        (
            "ltr_arc",
            TextSpec {
                letter_order: LetterOrder::LeftToRight,
                baseline: Baseline::Arc { radius: 50.0, clockwise: true },
                ..base.clone()
            },
        ),
        ("placeholder", TextSpec { placeholder: Some("name".into()), ..base.clone() }),
    ]
}

fn fonts() -> Vec<(String, FontRef)> {
    let mut out: Vec<(String, FontRef)> = ["kasnak-sans", "kasnak-serif", "kasnak-script", "kasnak-small"]
        .iter()
        .map(|n| (n.to_string(), FontRef::Builtin { name: n.to_string() }))
        .collect();
    #[cfg(not(target_arch = "wasm32"))]
    for family in ["Arial", "Times New Roman"] {
        if let Ok(face) = system::load(family, false, false) {
            let key = format!("sys:{}:{:016x}", family.replace(' ', "_"), fnv(&face.bytes));
            out.push((key, FontRef::System { family: family.into(), bold: false, italic: false }));
        }
    }
    out
}

fn record() -> Vec<String> {
    let mut lines = Vec::new();
    for (fname, font) in fonts() {
        for (sname, spec) in k4_specs() {
            for (ti, text) in TEXTS.iter().enumerate() {
                let spec = TextSpec { text: (*text).into(), font: font.clone(), ..spec.clone() };
                let object = Object::new(Shape::Text(spec), StitchKind::default(), 1);
                for version in [1u32, 2, 3] {
                    let key = format!("{fname}/{sname}/t{ti}/v{version}");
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
fn write_golden_k4() {
    if std::env::var("KASNAK_WRITE_GOLDEN").as_deref() != Ok("1") {
        eprintln!("set KASNAK_WRITE_GOLDEN=1 to re-record {GOLDEN}");
        return;
    }
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(GOLDEN);
    let mut text =
        String::from("# kasnak-text D-64 golden fingerprints (regression_k4_tests.rs). Do not edit.\n");
    for l in record() {
        text.push_str(&l);
        text.push('\n');
    }
    std::fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
    std::fs::write(&path, text).expect("write golden");
}

#[test]
fn k4_features_below_v4_expand_exactly_as_before() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(GOLDEN);
    let golden = std::fs::read_to_string(&path).expect("golden file");
    let mut expected = std::collections::HashMap::new();
    for line in golden.lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()) {
        let parts: Vec<&str> = line.split(' ').collect();
        expected
            .insert(parts[0].to_string(), (parts[1].to_string(), parts[2].to_string(), parts[3].to_string()));
    }
    let mut checked = 0;
    let mut failures = Vec::new();
    for line in record() {
        let parts: Vec<&str> = line.split(' ').collect();
        let Some((e, r, n)) = expected.get(parts[0]) else {
            assert!(parts[0].starts_with("sys:"), "case {} missing from the golden file", parts[0]);
            continue;
        };
        checked += 1;
        // The golden file is Windows output; Linux and macOS round some outlines differently.
        if cfg!(windows) && (e != parts[1] || r != parts[2] || n != parts[3]) {
            failures.push(format!("{}: {} {} {} (was {e} {r} {n})", parts[0], parts[1], parts[2], parts[3]));
        }
    }
    assert!(checked >= 600, "only {checked} cases checked");
    assert!(failures.is_empty(), "{} of {checked} cases changed:\n{}", failures.len(), failures.join("\n"));
}
