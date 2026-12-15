//! D-45 regression guard: text objects that do not use the wave K4 fields (overrides,
//! border, shadow, alternating threads, vertical text, letter order, placeholder) must expand
//! **exactly** as before wave K4, for both generation defaults versions.
//!
//! `golden/expand_k3.txt` holds one fingerprint per case, recorded with the wave K3 code:
//! the case key, an FNV-1a hash of the `Debug` form of every glyph object (ids zeroed) and
//! a hash of the same text with every number rounded to 1e-6, plus the object count. The exact
//! hash is compared on Windows (where it was recorded; other platforms' `libm` may differ in
//! the last bit), the rounded hash everywhere. System font cases are keyed by a hash of the
//! font file, so they only run where the same font file is installed.
//!
//! Re-record (only when an intended change is approved by the PM):
//! `KASNAK_WRITE_GOLDEN=1 cargo test -p kasnak-text write_golden -- --ignored`.

use super::*;
use kasnak_core::{
    Affine, Baseline, FontRef, GlyphStitch, LockSettings, ObjectId, Path, PathNode, Point, SubPath,
    TextAlign, Underlay, UnderlayKind, UnderlayLayer,
};

const GOLDEN: &str = "src/golden/expand_k3.txt";

fn fnv(s: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.bytes() {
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
        let starts_number =
            c.is_ascii_digit() || (c == '-' && bytes.get(i + 1).is_some_and(|b| b.is_ascii_digit()));
        // Do not split identifiers that contain digits (e.g. `Cubic2`).
        let prev_ident = i > 0 && ((bytes[i - 1] as char).is_ascii_alphanumeric() || bytes[i - 1] == b'_');
        if starts_number && !prev_ident {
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
            if tok.contains(['.', 'e', 'E'])
                && let Ok(v) = tok.parse::<f64>()
            {
                let r = (v * 1e6).round() / 1e6;
                let r = if r == 0.0 { 0.0 } else { r };
                out.push_str(&format!("{r:.6}"));
            } else {
                out.push_str(tok);
            }
            i = j;
        } else {
            out.push(c);
            i += 1;
        }
    }
    out
}

fn fingerprint(objects: &[Object]) -> (u64, u64) {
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
    (fnv(&text), fnv(&rounded(&text)))
}

const TEXTS: &[&str] = &[
    "Kasnak",
    "Ağaç 2026",
    "AVWMKXYZ",
    "The quick brown fox\njumps over",
    "çÇğĞıİöÖşŞüÜ",
    "Hello, World! 123",
    "e\u{0301}x\u{0308}",
    "a\tb",
    "O0%°&@",
    "  spaced  out ",
    "¿¡€£₺…",
    "Line1\n\nLine3",
    "BEH8kfx#",
];

fn curve_path() -> Path {
    let mut a = PathNode::corner(Point::new(-40.0, 10.0));
    a.h_out = Some(Point::new(-20.0, -20.0));
    let mut b = PathNode::corner(Point::new(40.0, 10.0));
    b.h_in = Some(Point::new(20.0, -20.0));
    Path { subpaths: vec![SubPath { nodes: vec![a, b], closed: false }] }
}

/// Text settings varied one or two at a time around the defaults.
/// A named text setting and a tweak of the text object.
type Config = (String, TextSpec, fn(&mut Object));

fn configs() -> Vec<Config> {
    fn none(_: &mut Object) {}
    fn underlay_none(o: &mut Object) {
        o.underlay = Underlay::None;
    }
    fn underlay_manual(o: &mut Object) {
        o.underlay = Underlay::Manual {
            layers: vec![UnderlayLayer {
                kind: UnderlayKind::ZigZag,
                spacing: 1.5,
                stitch_length: 2.0,
                inset: 0.3,
                angle_offset_deg: 90.0,
                ..Default::default()
            }],
        };
    }
    fn object_settings(o: &mut Object) {
        o.transform = Affine::rotate(0.3).then(&Affine::translate(5.0, -3.0));
        o.locks = LockSettings { tie_in: false, count: 2, ..LockSettings::default() };
        o.visible = false;
        o.thread = 4;
    }
    let base = TextSpec::default();
    let mut v: Vec<Config> = vec![
        ("default".into(), base.clone(), none),
        ("h4".into(), TextSpec { height_mm: 4.0, ..base.clone() }, none),
        ("h25".into(), TextSpec { height_mm: 25.0, ..base.clone() }, none),
        ("h100w2".into(), TextSpec { height_mm: 100.0, weight: 2.0, ..base.clone() }, none),
        ("run".into(), TextSpec { glyph_stitch: GlyphStitch::Run, ..base.clone() }, none),
        ("satin".into(), TextSpec { glyph_stitch: GlyphStitch::Satin, height_mm: 4.0, ..base.clone() }, none),
        ("fill".into(), TextSpec { glyph_stitch: GlyphStitch::Fill, ..base.clone() }, none),
        ("w0.7".into(), TextSpec { weight: 0.7, ..base.clone() }, none),
        ("w1.6".into(), TextSpec { weight: 1.6, height_mm: 18.0, ..base.clone() }, none),
        ("left".into(), TextSpec { align: TextAlign::Left, ..base.clone() }, none),
        ("right".into(), TextSpec { align: TextAlign::Right, ..base.clone() }, none),
        ("spacing".into(), TextSpec { letter_spacing: 1.5, line_spacing: 2.0, ..base.clone() }, none),
        ("tight".into(), TextSpec { letter_spacing: -0.5, ..base.clone() }, none),
        (
            "arc_cw".into(),
            TextSpec { baseline: Baseline::Arc { radius: 40.0, clockwise: true }, ..base.clone() },
            none,
        ),
        (
            "arc_ccw".into(),
            TextSpec {
                baseline: Baseline::Arc { radius: 40.0, clockwise: false },
                align: TextAlign::Left,
                ..base.clone()
            },
            none,
        ),
        ("circle".into(), TextSpec { baseline: Baseline::Circle { radius: 30.0 }, ..base.clone() }, none),
        ("path".into(), TextSpec { baseline: Baseline::Path { path: curve_path() }, ..base.clone() }, none),
        (
            "path_rect_right".into(),
            TextSpec {
                baseline: Baseline::Path { path: Path::rect(-20.0, -20.0, 40.0, 40.0) },
                align: TextAlign::Right,
                ..base.clone()
            },
            none,
        ),
        ("angle30".into(), TextSpec { angle_deg: Some(30.0), ..base.clone() }, none),
        (
            "angle_circle".into(),
            TextSpec { angle_deg: Some(-15.0), baseline: Baseline::Circle { radius: 25.0 }, ..base.clone() },
            none,
        ),
        ("underlay_none".into(), base.clone(), underlay_none),
        ("underlay_manual".into(), TextSpec { height_mm: 30.0, ..base.clone() }, underlay_manual),
        ("object".into(), base.clone(), object_settings),
    ];
    v.shrink_to_fit();
    v
}

fn object_for(spec: TextSpec, text: &str, font: FontRef, tweak: fn(&mut Object)) -> Object {
    let spec = TextSpec { text: text.into(), font, ..spec };
    let mut o = Object::new(Shape::Text(spec), StitchKind::default(), 1);
    tweak(&mut o);
    o
}

/// Every case: (key, object). Built-in fonts always; system fonts when installed (keyed by
/// a hash of their font file).
fn cases() -> Vec<(String, Object)> {
    let mut out = Vec::new();
    for font in ["kasnak-sans", "kasnak-block"] {
        for (cname, spec, tweak) in configs() {
            for (ti, text) in TEXTS.iter().enumerate() {
                let f = FontRef::Builtin { name: font.into() };
                out.push((format!("{font}/{cname}/t{ti}"), object_for(spec.clone(), text, f, tweak)));
            }
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    for family in ["Arial", "Segoe UI", "DejaVu Sans", "Times New Roman"] {
        let Ok(face) = system::load(family, false, false) else { continue };
        let key = format!("sys:{}:{:016x}", family.replace(' ', "_"), fnv_bytes(&face.bytes));
        for (cname, spec, tweak) in configs() {
            for (ti, text) in TEXTS.iter().enumerate().filter(|(i, _)| i % 2 == 0) {
                let f = FontRef::System { family: family.into(), bold: false, italic: false };
                out.push((format!("{key}/{cname}/t{ti}"), object_for(spec.clone(), text, f, tweak)));
            }
        }
    }
    out
}

#[cfg(not(target_arch = "wasm32"))]
fn fnv_bytes(b: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &x in b {
        h ^= u64::from(x);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

fn record() -> Vec<String> {
    let mut lines = Vec::new();
    for (key, object) in cases() {
        for version in [1u32, 2] {
            match expand_text_with(&object, version) {
                Ok(objects) => {
                    let (exact, round) = fingerprint(&objects);
                    lines.push(format!("{key}/v{version} {exact:016x} {round:016x} {}", objects.len()));
                }
                // Errors are behaviour too: the same input must keep failing the same way.
                Err(e) => {
                    let h = fnv(&format!("{e:?}"));
                    lines.push(format!("{key}/v{version} {h:016x} {h:016x} err"));
                }
            }
        }
    }
    lines
}

/// Writes the golden file (design aid; run only for an approved change of the output).
#[test]
#[ignore]
fn write_golden() {
    if std::env::var("KASNAK_WRITE_GOLDEN").as_deref() != Ok("1") {
        eprintln!("set KASNAK_WRITE_GOLDEN=1 to re-record {GOLDEN}");
        return;
    }
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(GOLDEN);
    let mut text = String::from(
        "# kasnak-text D-45 golden fingerprints (see src/regression_tests.rs). Do not edit by hand.\n",
    );
    for l in record() {
        text.push_str(&l);
        text.push('\n');
    }
    std::fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
    std::fs::write(&path, text).expect("write golden");
}

#[test]
fn text_without_k4_fields_expands_exactly_as_before() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(GOLDEN);
    let golden = std::fs::read_to_string(&path).expect("golden file");
    let mut expected = std::collections::HashMap::new();
    for line in golden.lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()) {
        let mut it = line.split(' ');
        let (Some(key), Some(exact), Some(round), Some(n)) = (it.next(), it.next(), it.next(), it.next())
        else {
            panic!("bad golden line {line:?}");
        };
        expected.insert(key.to_string(), (exact.to_string(), round.to_string(), n.to_string()));
    }
    let mut checked = 0usize;
    let mut failures = Vec::new();
    for line in record() {
        let mut it = line.split(' ');
        let (key, exact, round, n) =
            (it.next().unwrap(), it.next().unwrap(), it.next().unwrap(), it.next().unwrap());
        let Some((e, r, en)) = expected.get(key) else {
            // A system font file this golden was not recorded with: nothing to compare.
            assert!(key.starts_with("sys:"), "case {key} missing from the golden file");
            continue;
        };
        checked += 1;
        let exact_ok = !cfg!(windows) || e == exact;
        if !exact_ok || r != round || en != n {
            failures.push(format!(
                "{key}: objects {n} (was {en}), exact {exact} (was {e}), rounded {round} (was {r})"
            ));
        }
    }
    assert!(checked >= 1000, "only {checked} cases checked");
    assert!(failures.is_empty(), "{} of {checked} cases changed:\n{}", failures.len(), failures.join("\n"));
}
