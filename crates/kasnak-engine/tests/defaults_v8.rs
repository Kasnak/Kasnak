//! Defaults v8 (PLAN.md D-105): where strokes of a letter cross or meet, the thread no longer piles
//! up and hidden travel makes no tiny stitches. Text saved at v7 sews byte-identically.

use kasnak_core::{
    Affine, CmdKind, Design, FontRef, GlyphStitch, Object, SatinParams, Shape, StitchCmd, StitchKind,
    TextSpec,
};
use kasnak_engine::Engine;

fn text_at(version: u32, font: &str, stitch: GlyphStitch, height_mm: f64, text: &str) -> Engine {
    let spec = TextSpec {
        text: text.into(),
        height_mm,
        glyph_stitch: stitch,
        font: FontRef::Builtin { name: font.into() },
        ..TextSpec::default()
    };
    let mut d = Design::new();
    d.settings.defaults_version = version;
    d.objects = vec![Object::new(Shape::Text(spec), StitchKind::Satin(SatinParams::default()), 0)];
    Engine::with_design(d)
}

fn commands(e: &mut Engine) -> Vec<StitchCmd> {
    e.stitch_pattern().unwrap().commands.clone()
}

/// FNV-1a over the planned commands (kind and position to 0.1 µm).
fn digest(e: &mut Engine) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for c in commands(e) {
        let p = c.pos();
        for v in [c.kind as i64, (p.x * 1e4).round() as i64, (p.y * 1e4).round() as i64] {
            for b in v.to_le_bytes() {
                h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
            }
        }
    }
    h
}

/// Most thread layers of a letter on a 1 mm cell (0 when none is over the cap), wherever it lies on
/// the grid.
fn most_layers(version: u32, height_mm: f64, letter: &str) -> f32 {
    let mut most = 0f32;
    for k in 0..16 {
        let mut d = text_at(version, "kasnak-sans", GlyphStitch::Satin, height_mm, letter).design().clone();
        d.objects[0].transform = Affine::translate(f64::from(k % 4) * 0.25, f64::from(k / 4) * 0.25);
        let stacks = Engine::with_design(d).thread_stacks().unwrap();
        most = stacks.iter().map(|s| s.most).fold(most, f32::max);
    }
    most
}

/// (font, stitch, digest) of "txHKaf" at 12 mm in v7, captured on Windows before defaults v8. Other
/// systems can give slightly different floating-point results (Linux does for the fills in
/// `defaults_v7.rs`), so only Windows compares with them.
const V7: &[(&str, GlyphStitch, u64)] = &[
    ("kasnak-sans", GlyphStitch::Satin, 0xb06f_4385_44dc_f6e9),
    ("kasnak-serif", GlyphStitch::Satin, 0x1da5_966b_d029_64aa),
    ("kasnak-line", GlyphStitch::Run, 0x8cae_9cc4_37c8_4482),
];

#[test]
fn v7_text_sews_byte_identically() {
    for &(font, stitch, hash) in V7 {
        let got = digest(&mut text_at(7, font, stitch, 12.0, "txHKaf"));
        if cfg!(windows) {
            assert_eq!(got, hash, "{font}: {got:#x}");
        }
        assert_ne!(
            digest(&mut text_at(8, font, stitch, 12.0, "txHKaf")),
            got,
            "{font}: v8 sews it differently"
        );
    }
}

#[test]
fn crossing_strokes_do_not_pile_up() {
    for h in [10.0, 12.0, 30.0] {
        for letter in ["t", "f", "x", "X", "H"] {
            let [old, new] = [7, 8].map(|v| most_layers(v, h, letter));
            assert!(old > 7.5, "{letter} at {h} mm: the fault this guards against ({old})");
            assert!(new < 8.7 && new < old - 1.0, "{letter} at {h} mm: {old} → {new}");
        }
    }
}

#[test]
fn running_letters_have_no_tiny_stitches() {
    let short = |version: u32, font: &str| -> usize {
        [8.0, 12.0, 20.0]
            .iter()
            .map(|&h| {
                let c = commands(&mut text_at(version, font, GlyphStitch::Run, h, "Kasnak hmnpbdr"));
                c.windows(2)
                    .filter(|w| {
                        w.iter().all(|c| c.kind == CmdKind::Stitch) && w[0].pos().dist(w[1].pos()) < 0.295
                    })
                    .count()
            })
            .sum()
    };
    for font in ["kasnak-line", "kasnak-line-geometric", "kasnak-line-hand"] {
        assert!(short(7, font) > 0, "{font}: the fault this guards against");
        assert_eq!(short(8, font), 0, "{font}");
    }
}
