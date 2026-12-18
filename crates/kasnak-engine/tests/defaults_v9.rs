//! Defaults v9 (PLAN.md D-113): in converted fonts a stroke that crosses itself or comes back to its
//! own start sews along its curve, not as a fan from one point, and moves between the parts of a letter
//! are cut or hidden. Text saved at v8 sews byte-identically, faults included.

use kasnak_core::{CmdKind, Design, FontRef, GlyphStitch, Object, SatinParams, Shape, StitchKind, TextSpec};
use kasnak_engine::Engine;

fn text_at(version: u32, font: &str, stitch: GlyphStitch, text: &str) -> Engine {
    let spec = TextSpec {
        text: text.into(),
        height_mm: 20.0,
        glyph_stitch: stitch,
        font: FontRef::Builtin { name: font.into() },
        ..TextSpec::default()
    };
    let mut d = Design::new();
    d.settings.defaults_version = version;
    d.objects = vec![Object::new(Shape::Text(spec), StitchKind::Satin(SatinParams::default()), 0)];
    Engine::with_design(d)
}

/// FNV-1a over the planned commands (kind and position to 0.1 µm).
fn digest(e: &mut Engine) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for c in &e.stitch_pattern().unwrap().commands {
        let p = c.pos();
        for v in [c.kind as i64, (p.x * 1e4).round() as i64, (p.y * 1e4).round() as i64] {
            for b in v.to_le_bytes() {
                h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
            }
        }
    }
    h
}

/// Area (mm²) under more thread layers than the cap of 6.
fn piled_area(version: u32, font: &str, letter: &str) -> f64 {
    let stacks = text_at(version, font, GlyphStitch::Auto, letter).thread_stacks().unwrap();
    stacks.iter().map(|s| s.area_mm2).sum()
}

/// (font, stitch, text, digest) in v8, captured on Windows before defaults v9. Other systems can give
/// slightly different floating-point results (Linux does for the fills in `defaults_v7.rs`), so
/// only Windows compares with them.
const V8: &[(&str, GlyphStitch, &str, u64)] = &[
    ("kasnak-script", GlyphStitch::Auto, "1985 My", 0x2922_d128_099b_2aea),
    ("kasnak-serif", GlyphStitch::Auto, "ðĞ", 0x5a1c_8f1d_2596_6553),
    ("kasnak-bubble", GlyphStitch::Auto, "ð™", 0xbc7c_9637_5f5b_2b58),
    ("kasnak-line", GlyphStitch::Auto, "ţŃ", 0x9052_a41f_b576_6312),
    ("kasnak-script", GlyphStitch::Run, "M8", 0x7724_3cc9_620b_1b0a),
];

#[test]
fn v8_text_sews_byte_identically() {
    for &(font, stitch, text, hash) in V8 {
        // v9 first: letters kept from one version must not be used for the other.
        let new = digest(&mut text_at(9, font, stitch, text));
        let old = digest(&mut text_at(8, font, stitch, text));
        if cfg!(windows) {
            assert_eq!(old, hash, "{font} {text}: {old:#x}");
        }
        assert_ne!(new, old, "{font} {text}: v9 sews it differently");
    }
}

#[test]
fn strokes_that_cross_themselves_do_not_sew_as_a_fan() {
    for (font, letter) in [("kasnak-script", "8"), ("kasnak-serif", "ð"), ("kasnak-bubble", "ð")] {
        let [old, new] = [8, 9].map(|v| piled_area(v, font, letter));
        assert!(old > 40.0, "{font} {letter}: the fault this guards against ({old})");
        assert!(new < 10.0, "{font} {letter}: {old} → {new} mm²");
    }
}

#[test]
fn moves_inside_a_letter_are_cut() {
    for (font, letter) in [("kasnak-script", "M"), ("kasnak-serif", "Ğ"), ("kasnak-line", "Ń")] {
        let cuts = |version: u32| {
            let mut e = text_at(version, font, GlyphStitch::Auto, letter);
            e.stitch_pattern().unwrap().commands.iter().filter(|c| c.kind == CmdKind::Trim).count()
        };
        assert_eq!(cuts(9), cuts(8) + 1, "{font} {letter}");
    }
}

#[test]
fn update_to_current_defaults_brings_the_open_8() {
    let mut e = text_at(8, "kasnak-script", GlyphStitch::Auto, "8");
    let old = digest(&mut e);
    e.upgrade_defaults().unwrap();
    let updated = digest(&mut e);
    assert_ne!(updated, old);
    assert_eq!(updated, digest(&mut text_at(9, "kasnak-script", GlyphStitch::Auto, "8")));
}
