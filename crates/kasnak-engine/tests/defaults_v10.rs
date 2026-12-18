//! Defaults v10 (PLAN.md D-120): a design made at v10 sews the same on Windows, macOS, Linux and
//! in the web edition, because generation, planning and export use the portable maths
//! (`kasnak_core::fmath`). The digests below are pinned once and checked on every system (the
//! older version tests check Windows only: their stitches depend on the system's maths).

use kasnak_core::{CmdKind, Design, FontRef, GlyphStitch, Object, SatinParams, Shape, StitchKind, TextSpec};
use kasnak_engine::Engine;

/// A QA design (a v1 file) loaded as if it had been saved at defaults `version`.
fn qa_at(name: &str, version: u32) -> Engine {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/qa/designs").join(name);
    let json = std::fs::read_to_string(path).unwrap();
    let json =
        json.replacen("\"settings\": {", &format!("\"settings\": {{ \"defaults_version\": {version},"), 1);
    let mut e = Engine::new();
    e.load_kas(json.as_bytes()).unwrap();
    assert_eq!(e.design().settings.defaults_version, version, "{name}");
    e
}

/// One text object in a built-in font at defaults `version`.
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

/// (commands, FNV-1a over the planned commands: kind and position to 0.1 µm).
fn digest(e: &mut Engine) -> (usize, u64) {
    let pattern = e.stitch_pattern().unwrap();
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut eat = |v: i64| {
        for b in v.to_le_bytes() {
            h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
        }
    };
    for c in &pattern.commands {
        eat(match c.kind {
            CmdKind::Stitch => 1,
            CmdKind::Jump => 2,
            CmdKind::Trim => 3,
            CmdKind::ColorChange => 4,
            CmdKind::Stop => 5,
            CmdKind::End => 6,
        });
        let p = c.pos();
        eat((p.x * 1e4).round() as i64);
        eat((p.y * 1e4).round() as i64);
    }
    (pattern.commands.len(), h)
}

/// (QA design, commands, digest) at v10. Chosen from the designs whose stitches differed between
/// Windows, Linux and macOS before v10 (fills, contours, planning), plus satin and lettering.
const V10_QA: &[(&str, usize, u64)] = &[
    ("contour_star.kas", 2192, 0x0ee8_cc84_b808_31ea),
    ("contour_circle_spiral.kas", 2587, 0x75bc_fac1_ec05_86c2),
    ("fill_9holes.kas", 7801, 0x0460_bb69_b87b_7102),
    ("fill_comb_45.kas", 4199, 0x89f3_d83b_8c69_b86b),
    ("fill_holes.kas", 3914, 0x246b_f0f7_f0e6_069c),
    ("fill_bez_ellipse.kas", 2987, 0x3c42_8ac9_f682_086f),
    ("plan_same_color_spread.kas", 3143, 0x3755_6b31_333c_bfbd),
    ("val_density_4_layers.kas", 1133, 0xd55a_77e7_d509_324f),
    ("satin_s_curve_w3.kas", 495, 0xe45e_498f_7d3f_80a8),
    ("satin_widths.kas", 2651, 0x951c_bf70_a0d7_2fb3),
    ("column_arch.kas", 396, 0x98cb_3c82_b24c_7e54),
    ("applique_star.kas", 1390, 0x9037_fc5f_d5a0_86f3),
    ("auto_banana.kas", 476, 0x95ec_6790_b501_59e6),
    ("text_circle_kasnak-sans.kas", 1761, 0x8b80_5d9f_cc0b_a086),
    ("text_multiline.kas", 1908, 0x83ba_a3a5_d46c_10b2),
];

/// (font, stitch, text, commands, digest) at v10.
const V10_TEXT: &[(&str, GlyphStitch, &str, usize, u64)] = &[
    ("kasnak-script", GlyphStitch::Auto, "1985 My", 2479, 0x1464_6ea2_b498_6b09),
    ("kasnak-serif", GlyphStitch::Auto, "ðĞ Kasnak", 3806, 0x1945_74a6_bb0f_15be),
    ("kasnak-geometric", GlyphStitch::Auto, "Kasnak", 1979, 0xfea6_6448_d924_3018),
    ("kasnak-line", GlyphStitch::Run, "ţŃ", 148, 0x1b60_f410_cfb9_705f),
    ("kasnak-japanese", GlyphStitch::Auto, "ありがとう", 1650, 0x03f0_9fd4_249c_7f4e),
    ("kasnak-korean", GlyphStitch::Auto, "감사합니다", 1963, 0x9f21_65da_94c1_3b1c),
];

#[test]
fn v10_designs_sew_the_same_on_every_system() {
    let mut wrong = Vec::new();
    for &(name, n, hash) in V10_QA {
        let got = digest(&mut qa_at(name, 10));
        if got != (n, hash) {
            wrong.push(format!("(\"{name}\", {}, {:#018x}),", got.0, got.1));
        }
    }
    for &(font, stitch, text, n, hash) in V10_TEXT {
        let got = digest(&mut text_at(10, font, stitch, text));
        if got != (n, hash) {
            wrong.push(format!(
                "(\"{font}\", GlyphStitch::{stitch:?}, \"{text}\", {}, {:#018x}),",
                got.0, got.1
            ));
        }
    }
    assert!(wrong.is_empty(), "v10 stitches changed on this system (D-120):\n{}", wrong.join("\n"));
}

/// v10 really switches the maths: on Windows this fill sews differently at v9 (system maths) and
/// v10 (portable). Other systems may happen to agree, so only Windows checks it.
#[cfg(windows)]
#[test]
fn v9_keeps_the_system_maths() {
    assert_ne!(digest(&mut qa_at("fill_comb_45.kas", 9)), digest(&mut qa_at("fill_comb_45.kas", 10)));
}
