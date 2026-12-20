//! Tests of the converted built-in fonts, embedded fonts and `convert_font`.

use std::sync::Arc;

use kasnak_core::{Error, FontRef, GlyphStitch, Object, Shape, StitchKind, TextAlign, TextSpec};

use super::registry;
use crate::{builtin_font_names, convert_font, expand_text_with_assets, font_asset_name};

fn text_object(text: &str, font: FontRef, h: f64, stitch: GlyphStitch) -> Object {
    let spec = TextSpec {
        text: text.into(),
        font,
        height_mm: h,
        glyph_stitch: stitch,
        align: TextAlign::Left,
        ..TextSpec::default()
    };
    Object::new(Shape::Text(spec), StitchKind::default(), 0)
}

fn no_assets(_: &str) -> Option<Arc<Vec<u8>>> {
    None
}

/// Characters a converted built-in font may lack (rare letters not in its source font).
#[cfg(not(feature = "external-fonts"))] // needs the compiled-in fonts
fn allowed_missing(name: &str) -> &'static str {
    match name {
        "kasnak-small" => "ŊŋŦŧ",
        "kasnak-line-script" => "¤¦²³µ¹¼½¾",
        "kasnak-bubble" => "ďĐđģĦħľŊŋťŦŧ",
        _ => "",
    }
}

#[test]
fn font_list_keeps_the_original_fonts_first() {
    let names = builtin_font_names();
    assert_eq!(names[0], kasnak_core::DEFAULT_BUILTIN_FONT);
    assert_eq!(names[1], "kasnak-block");
    assert_eq!(names.len(), 2 + registry::FONTS.len());
    assert!(registry::FONTS.len() >= 6);
    let mut sorted = names.clone();
    sorted.sort();
    sorted.dedup();
    assert_eq!(sorted.len(), names.len(), "unique names");
    // The original stroke fonts are never shadowed by a converted font.
    for f in registry::FONTS {
        assert!(crate::builtin::font(f.name).is_none(), "{}", f.name);
    }
}

/// The characters of a font a test looks at: all, or every 41st Chinese character and Korean
/// syllable of the large fonts (D-112).
#[cfg(not(feature = "external-fonts"))]
fn sampled(f: &registry::Builtin) -> Vec<char> {
    let chars = registry::font(f.name).unwrap_or_else(|| panic!("{} does not load", f.name)).chars();
    let mut n = 0;
    let pick = |c: &char| {
        n += usize::from(*c >= '\u{3400}');
        *c < '\u{3400}' || n % 41 == 0
    };
    if f.on_demand { chars.into_iter().filter(pick).collect() } else { chars }
}

#[cfg(not(feature = "external-fonts"))] // needs the compiled-in fonts
#[test]
fn converted_fonts_load_and_cover_latin_and_turkish() {
    for f in registry::FONTS.iter().filter(|f| !f.on_demand) {
        let font = registry::font(f.name).unwrap_or_else(|| panic!("{} does not load", f.name));
        assert!(!font.license.is_empty() && font.license.starts_with("SIL OFL 1.1"), "{}", f.name);
        assert!(!font.source.is_empty());
        let chars = crate::builtin_font_chars(f.name).expect("chars");
        assert_eq!(chars, font.chars());
        for c in super::latin::required_chars() {
            if !allowed_missing(f.name).contains(c) {
                assert!(chars.contains(&c), "{} lacks {c:?}", f.name);
            }
        }
        for c in "çÇğĞıİöÖşŞüÜâÂîÎûÛ".chars() {
            assert!(font.glyph(c).is_some(), "{} lacks {c}", f.name);
        }
        let s = font.style;
        assert!(s.min_height_mm > 0.0 && s.max_height_mm > s.min_height_mm, "{}: {s:?}", f.name);
        // Name lookup is case-insensitive.
        assert!(registry::font(&f.name.to_uppercase()).is_some());
    }
}

/// Every glyph expands, in satin and in running-stitch mode, with finite geometry, and the
/// satin columns are real columns (two rails).
#[cfg(not(feature = "external-fonts"))] // needs the compiled-in fonts
#[test]
fn every_glyph_expands() {
    for f in registry::FONTS {
        let font = registry::font(f.name).unwrap();
        let all: String = sampled(f).into_iter().filter(|c| !c.is_whitespace()).collect();
        for (h, stitch) in [(15.0, GlyphStitch::Auto), (3.0, GlyphStitch::Auto), (15.0, GlyphStitch::Run)] {
            let o = text_object(&all, FontRef::Builtin { name: f.name.into() }, h, stitch);
            let glyphs = expand_text_with_assets(&o, 2, &no_assets).unwrap();
            assert!(glyphs.len() >= all.chars().count(), "{} at {h} mm", f.name);
            for g in &glyphs {
                match &g.shape {
                    Shape::Column { rail_a, rail_b, rungs } => {
                        assert!(h >= font.style.run_below_mm && stitch != GlyphStitch::Run);
                        assert!(matches!(g.stitch, StitchKind::Satin(_)));
                        let (a, b) = (rail_a.flatten(0.1), rail_b.flatten(0.1));
                        assert!(!a.is_empty() && !b.is_empty());
                        assert!(
                            a.iter().chain(&b).flat_map(|p| &p.points).all(|p| p.is_finite()),
                            "{}",
                            g.name
                        );
                        assert!(rungs.iter().flatten().all(|p| p.is_finite()));
                    }
                    Shape::Path { path } => {
                        assert!(
                            path.flatten(0.1).iter().flat_map(|p| &p.points).all(|p| p.is_finite()),
                            "{}",
                            g.name
                        );
                    }
                    other => panic!("unexpected shape {other:?}"),
                }
            }
            if stitch == GlyphStitch::Run || h < font.style.run_below_mm {
                assert!(
                    glyphs.iter().all(|g| !matches!(g.shape, Shape::Column { .. })),
                    "{} run mode",
                    f.name
                );
            }
        }
    }
}

/// Satin lettering of every converted font sews (stitch generation succeeds) and connected
/// letters need few jumps.
#[cfg(not(feature = "external-fonts"))] // needs the compiled-in fonts
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn sample_text_sews() {
    use kasnak_core::{
        Design,
        defaults::{fabric_by_id, machine_by_id},
    };
    let design = Design::new();
    let machine = machine_by_id(&design.settings.machine).unwrap();
    let fabric = fabric_by_id(&design.settings.fabric).unwrap();
    let ctx = kasnak_stitch::GenContext { fabric: &fabric, machine: &machine };
    for f in registry::FONTS {
        let o =
            text_object("Kasnak Ağaç İş", FontRef::Builtin { name: f.name.into() }, 20.0, GlyphStitch::Auto);
        let glyphs = expand_text_with_assets(&o, 2, &no_assets).unwrap();
        let mut stitches = 0;
        for g in &glyphs {
            let s = kasnak_stitch::generate_with(g, &ctx, 2)
                .unwrap_or_else(|e| panic!("{} {}: {e}", f.name, g.name));
            stitches += s.stitches.len();
        }
        assert!(stitches > 500, "{}: {stitches} stitches", f.name);
    }
}

#[cfg(not(feature = "external-fonts"))] // needs the compiled-in fonts
#[test]
fn cluster_char_ranges_follow_the_line() {
    let o =
        text_object("a\u{301}b c", FontRef::Builtin { name: "kasnak-serif".into() }, 10.0, GlyphStitch::Auto);
    let Shape::Text(spec) = &o.shape else { unreachable!() };
    let font = registry::font("kasnak-serif").unwrap();
    let lines =
        super::sew::shape_lines(font, &spec.text, spec, &o.underlay, kasnak_core::defaults::DEFAULTS_VERSION);
    let ranges: Vec<_> = lines[0].iter().map(|g| g.chars.clone()).collect();
    assert_eq!(ranges, vec![0..2, 2..3, 3..4, 4..5]);
    // a + combining acute = the precomposed á.
    assert_eq!(lines[0][0].label, "a\u{301}");
    assert!(!lines[0][0].parts.is_empty());
}

#[cfg(not(feature = "external-fonts"))] // needs the compiled-in fonts
#[test]
fn embedded_kasfont_sews_like_the_builtin() {
    let f = &registry::FONTS[0];
    let bytes = Arc::new(f.bytes.to_vec());
    let assets = move |name: &str| (name == "font-1.kasfont").then(|| bytes.clone());
    let a = text_object("Ağaç", FontRef::Builtin { name: f.name.into() }, 20.0, GlyphStitch::Auto);
    let b =
        text_object("Ağaç", FontRef::Embedded { asset: "font-1.kasfont".into() }, 20.0, GlyphStitch::Auto);
    let ga = expand_text_with_assets(&a, 2, &assets).unwrap();
    let gb = expand_text_with_assets(&b, 2, &assets).unwrap();
    assert_eq!(ga.len(), gb.len());
    for (x, y) in ga.iter().zip(&gb) {
        assert_eq!(x.shape, y.shape);
        assert_eq!(x.stitch, y.stitch);
        assert_eq!(x.name, y.name);
    }
    let info =
        crate::info::font_info_with_assets(&FontRef::Embedded { asset: "font-1.kasfont".into() }, &assets)
            .unwrap();
    assert_eq!(info.name, f.name);
    assert_eq!(info.kind, crate::info::FontKind::Stroke);
}

#[cfg(not(feature = "external-fonts"))] // needs the compiled-in fonts
#[test]
fn embedded_font_errors() {
    let o = text_object("A", FontRef::Embedded { asset: "missing.kasfont".into() }, 10.0, GlyphStitch::Auto);
    assert!(matches!(expand_text_with_assets(&o, 2, &no_assets), Err(Error::Invalid(_))));
    // Older entry points never see assets.
    assert!(crate::expand_text(&o).is_err());
    let junk = Arc::new(b"definitely not a font".to_vec());
    let assets = move |_: &str| Some(junk.clone());
    assert!(matches!(expand_text_with_assets(&o, 2, &assets), Err(Error::Parse(_))));
    // Broken .kasfont bytes are an error too, never a panic.
    let mut broken = registry::FONTS[0].bytes[..200].to_vec();
    broken.extend_from_slice(&[0xff; 16]);
    let broken = Arc::new(broken);
    let assets = move |_: &str| Some(broken.clone());
    assert!(expand_text_with_assets(&o, 2, &assets).is_err());
}

#[cfg(not(feature = "external-fonts"))] // needs the compiled-in fonts
#[test]
fn builtin_facts_report_licence_and_sizes() {
    for f in registry::FONTS {
        let info = crate::info::font_info(&FontRef::Builtin { name: f.name.into() }).unwrap();
        assert_eq!(info.name, f.name);
        assert_eq!(info.kind, crate::info::FontKind::Stroke);
        assert!(info.license.as_deref().is_some_and(|l| l.starts_with("SIL OFL 1.1")));
        assert!(info.min_height_mm < info.max_height_mm);
    }
    assert_eq!(registry::font("kasnak-small").unwrap().style.min_height_mm, 4.0);
}

#[cfg(not(feature = "external-fonts"))] // needs the compiled-in fonts
#[test]
fn every_builtin_font_has_a_category() {
    use crate::info::FontCategory;
    let cat = |n: &str| crate::info::font_info(&FontRef::Builtin { name: n.into() }).unwrap().category;
    assert_eq!(cat("kasnak-sans"), Some(FontCategory::Sans));
    assert_eq!(cat("kasnak-block"), Some(FontCategory::Block));
    assert_eq!(cat("kasnak-script"), Some(FontCategory::Script));
    assert_eq!(cat("kasnak-serif"), Some(FontCategory::Serif));
    assert_eq!(cat("kasnak-small"), Some(FontCategory::Small));
    for n in builtin_font_names() {
        assert!(cat(&n).is_some(), "{n}");
    }
}

/// An open font that ships with Kasnak (Noto Sans subset of the report crate, SIL OFL).
fn noto() -> Option<Vec<u8>> {
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../kasnak-report/assets/fonts/NotoSans-Regular.ttf");
    std::fs::read(p).ok()
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn convert_font_makes_an_embroidery_font() {
    let Some(ttf) = noto() else {
        eprintln!("Noto Sans not found, skipped");
        return;
    };
    let conv = convert_font("NotoSans-Regular.ttf", &ttf).unwrap();
    assert_eq!(conv.notes[0], crate::convert::LICENCE_NOTE);
    assert!(conv.name.starts_with("Noto Sans"), "{}", conv.name);
    assert!(conv.notes.iter().any(|n| n.contains("Recommended capital height")));
    assert_eq!(font_asset_name(&conv.kasfont).as_deref(), Some(conv.name.as_str()));
    assert_eq!(font_asset_name(&ttf).as_deref(), Some(conv.name.as_str()));
    assert!(font_asset_name(b"nope").is_none());
    // The .kasfont sews as an embedded font, Turkish included, with satin columns.
    let bytes = Arc::new(conv.kasfont.clone());
    let assets = move |_: &str| Some(bytes.clone());
    let font = super::load_kasfont(&conv.kasfont).unwrap();
    for c in "AaÇçĞğİıÖöŞşÜü0123456789".chars() {
        assert!(font.glyph(c).is_some(), "{c}");
    }
    let o = text_object(
        "Nakış Ağacı",
        FontRef::Embedded { asset: "noto.kasfont".into() },
        20.0,
        GlyphStitch::Auto,
    );
    let glyphs = expand_text_with_assets(&o, 2, &assets).unwrap();
    let columns = glyphs.iter().filter(|g| matches!(g.shape, Shape::Column { .. })).count();
    let fills = glyphs.iter().filter(|g| matches!(g.stitch, StitchKind::Fill(_))).count();
    assert!(columns >= 10 && fills == 0, "{columns} columns, {fills} fills");
    // The same font file embedded as TrueType sews as an outline font.
    let raw = Arc::new(ttf.clone());
    let assets = move |_: &str| Some(raw.clone());
    let o = text_object("Ağ", FontRef::Embedded { asset: "noto.ttf".into() }, 20.0, GlyphStitch::Auto);
    let glyphs = expand_text_with_assets(&o, 2, &assets).unwrap();
    assert!(!glyphs.is_empty());
    let info =
        crate::info::font_info_with_assets(&FontRef::Embedded { asset: "noto.ttf".into() }, &assets).unwrap();
    assert_eq!(info.kind, crate::info::FontKind::Outline);
    assert!(info.license.is_none());
    // Noto Sans says it is a sans in its OS/2 table (or nothing): the converted font keeps that.
    let detected = crate::fonts::detect_category(&rustybuzz::ttf_parser::Face::parse(&ttf, 0).unwrap());
    assert_eq!(info.category, Some(detected));
    assert!(matches!(detected, crate::info::FontCategory::Sans | crate::info::FontCategory::Other));
    let kas = crate::info::font_info_with_assets(&FontRef::Embedded { asset: "x".into() }, &move |_| {
        Some(Arc::new(conv.kasfont.clone()))
    })
    .unwrap();
    assert_eq!(kas.category, Some(detected));
}

#[test]
fn convert_font_rejects_bad_input() {
    assert!(matches!(convert_font("x.ttf", b"garbage"), Err(Error::Parse(_))));
    assert!(convert_font("x.ttf", &[]).is_err());
    // A .kasfont is not a TrueType font.
    assert!(convert_font("x.kasfont", registry::FONTS[0].bytes).is_err());
}

/// The registry API of the default build: fonts compiled in, the file list matches the assets.
#[cfg(not(feature = "external-fonts"))]
#[test]
fn builtin_font_registry_in_the_default_build() {
    const { assert!(crate::BUILTIN_FONTS_BUNDLED) };
    let mut files = crate::builtin_font_files();
    files.extend(crate::on_demand_font_files());
    assert_eq!(files.len(), registry::FONTS.len());
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/fonts");
    for (name, file) in &files {
        let bytes = std::fs::read(dir.join(file)).unwrap_or_else(|e| panic!("{file}: {e}"));
        let f = registry::FONTS.iter().find(|f| f.name == *name).unwrap();
        assert_eq!(bytes, f.bytes, "{file} is the compiled-in font");
        // Registering a compiled-in font keeps it.
        assert!(crate::register_builtin_font(name, b"broken").is_ok());
    }
    assert!(crate::missing_builtin_fonts().is_empty() && crate::take_wanted_fonts().is_empty());
    let e = crate::register_builtin_font("no-such-font", &[]).unwrap_err();
    assert!(e.to_string().contains("unknown built-in font"), "{e}");
}

/// The web build (`--features external-fonts`): no font until the host registers it. Run alone:
/// `cargo test -p kasnak-text --features external-fonts external_fonts`.
#[cfg(feature = "external-fonts")]
#[test]
fn external_fonts_are_registered_at_run_time() {
    const { assert!(!crate::BUILTIN_FONTS_BUNDLED) };
    let names: Vec<&str> = crate::builtin_font_files().iter().map(|(n, _)| *n).collect();
    assert_eq!(crate::missing_builtin_fonts(), names);
    assert!(registry::font("kasnak-script").is_none());
    let text = text_object("Ab", FontRef::Builtin { name: "kasnak-script".into() }, 10.0, GlyphStitch::Auto);
    assert!(expand_text_with_assets(&text, kasnak_core::defaults::DEFAULTS_VERSION, &no_assets).is_err());
    assert!(crate::register_builtin_font("kasnak-script", b"KASFONT broken").is_err());
    assert!(registry::font("kasnak-script").is_none(), "a failed registration leaves no font");
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/fonts");
    for (name, file) in crate::builtin_font_files() {
        crate::register_builtin_font(name, &std::fs::read(dir.join(file)).unwrap()).unwrap();
    }
    assert!(crate::missing_builtin_fonts().is_empty());
    assert!(expand_text_with_assets(&text, kasnak_core::defaults::DEFAULTS_VERSION, &no_assets).is_ok());

    // A large font is asked for by the first text that uses it, and works once it is there.
    let text =
        text_object("愛", FontRef::Builtin { name: "kasnak-japanese".into() }, 20.0, GlyphStitch::Auto);
    let e = expand_text_with_assets(&text, 8, &no_assets).unwrap_err();
    assert!(e.to_string().contains("not loaded"), "{e}");
    assert_eq!(crate::take_wanted_fonts(), ["kasnak-japanese"]);
    assert!(crate::take_wanted_fonts().is_empty());
    crate::register_builtin_font(
        "kasnak-japanese",
        &std::fs::read(dir.join("kasnak-japanese.kasfont")).unwrap(),
    )
    .unwrap();
    assert!(!expand_text_with_assets(&text, 8, &no_assets).unwrap().is_empty());
    assert!(crate::take_wanted_fonts().is_empty());
}

#[cfg(not(feature = "external-fonts"))] // needs the compiled-in fonts
mod east_asian {
    use super::*;
    use kasnak_core::Rect;

    fn expand(text: &str, font: &str, vertical: bool) -> Vec<Object> {
        let mut o = text_object(text, FontRef::Builtin { name: font.into() }, 20.0, GlyphStitch::Satin);
        if let Shape::Text(t) = &mut o.shape {
            t.vertical = vertical;
        }
        expand_text_with_assets(&o, 8, &no_assets).unwrap()
    }

    /// Ink of the letter `c`.
    fn ink(objects: &[Object], c: char) -> Rect {
        let name = format!("Text \"{c}\"");
        objects.iter().filter(|o| o.name == name).fold(Rect::EMPTY, |b, o| match &o.shape {
            Shape::Column { rail_a, rail_b, .. } => b.union(&rail_a.bounds()).union(&rail_b.bounds()),
            Shape::Path { path } => b.union(&path.bounds()),
            _ => b,
        })
    }

    const WORDS: &[(&str, &str)] = &[
        ("kasnak-chinese-simplified", "永国爱龙刺绣福寿春。，！？"),
        ("kasnak-chinese-simplified-brush", "永国爱龙刺绣福寿春"),
        ("kasnak-chinese-traditional", "永國愛龍刺繡福壽春。，！？ㄅㄆㄇ"),
        ("kasnak-chinese-traditional-kai", "永國愛龍刺繡福壽春"),
        ("kasnak-japanese", "永国愛竜刺繍さくらカタカナ々ー。、「」ー"),
        ("kasnak-japanese-brush", "永国愛竜刺繍さくらカタカナ々ー。、「」ー"),
        ("kasnak-korean", "한국어자수사랑ㅋㅎ"),
        ("kasnak-korean-serif", "한국어자수사랑"),
        ("kasnak-korean-pen", "한국어자수사랑"),
    ];

    #[test]
    fn fonts_have_their_characters_and_latin() {
        let east_asian = registry::FONTS
            .iter()
            .filter(|f| f.on_demand && registry::font(f.name).is_some_and(|k| k.cell().is_some()))
            .count();
        assert_eq!(WORDS.len(), east_asian);
        for &(name, words) in WORDS {
            let font = registry::font(name).unwrap_or_else(|| panic!("{name} does not load"));
            for c in words.chars().chain("KASNAKkasnak0123456789".chars()) {
                assert!(font.glyph(c).is_some(), "{name} lacks {c}");
            }
            assert!(font.license.starts_with("SIL OFL 1.1"));
            assert!(font.cell().is_some_and(|c| (770.0..=900.0).contains(&c)), "{name}: {:?}", font.cell());
        }
        assert!(registry::font("kasnak-script").unwrap().cell().is_none());
    }

    /// The letter height is the height of the characters (a full one like 国 or 랑).
    #[test]
    fn characters_are_as_tall_as_the_letter_height() {
        for (name, c) in [
            ("kasnak-chinese-simplified", '国'),
            ("kasnak-chinese-traditional", '國'),
            ("kasnak-japanese", '国'),
            ("kasnak-korean", '랑'),
        ] {
            let b = ink(&expand(&c.to_string(), name, false), c);
            assert!((b.height() - 20.0).abs() < 1.6 && b.max.y.abs() < 1.2, "{name} {c}: {b:?}");
        }
    }

    /// Crowded characters get thinner columns, so their strokes stay apart.
    #[test]
    fn crowded_characters_are_thinner() {
        let width = |font: &str, c: char| {
            let g = registry::font(font).unwrap().glyph(c).unwrap();
            g.profiles[0].at(g.glyph.strokes[0].start)
        };
        let han = |c| width("kasnak-chinese-traditional", c);
        assert!(han('鬱') < 0.75 * han('一'), "{} {}", han('鬱'), han('一'));
        // A line that turns back on itself is not crowded: all kana are equally bold.
        for c in "そてりるろんあのアロ".chars() {
            assert_eq!(width("kasnak-japanese", c), width("kasnak-japanese", 'い'), "{c}");
        }
    }

    /// Vertical text: square cells, a comma in the corner of its cell, brackets and the long vowel
    /// mark turned, and the second line on the left of the first.
    #[test]
    fn vertical_text_is_set_as_in_print() {
        let font = registry::font("kasnak-japanese").unwrap();
        let cell = font.cell().unwrap() * 20.0 / 700.0;
        let o = expand("国、一ー\n大", "kasnak-japanese", true);
        let (top, comma, one, mark, next) =
            (ink(&o, '国'), ink(&o, '、'), ink(&o, '一'), ink(&o, 'ー'), ink(&o, '大'));
        assert!(comma.center().x > 0.1 * cell && comma.center().y < 1.5 * cell, "{comma:?}");
        assert!((one.center().y - 2.0 * cell - 10.0).abs() < 2.5, "{one:?} cell {cell}");
        assert!(one.width() > 3.0 * one.height() && mark.height() > 3.0 * mark.width(), "{one:?} {mark:?}");
        assert!(next.center().x < top.center().x - 20.0, "{next:?}");
        // Horizontal text keeps the normal forms.
        let flat = ink(&expand("ー", "kasnak-japanese", false), 'ー');
        assert!(flat.width() > 3.0 * flat.height(), "{flat:?}");
    }

    #[test]
    fn a_font_is_found_for_the_text() {
        let font = crate::font_for_script;
        assert_eq!(font("Anna & Öykü 2026"), None);
        assert_eq!(font("愛してる"), Some("kasnak-japanese"));
        assert_eq!(font("사랑 LOVE"), Some("kasnak-korean"));
        assert_eq!(font("爱"), Some("kasnak-chinese-simplified"));
        assert_eq!(font("愛與和平"), Some("kasnak-chinese-traditional"));
        assert_eq!(font("刺繍"), Some("kasnak-japanese"));
        assert_eq!(font("بسم الله"), Some("kasnak-arabic"));
        assert_eq!(font("שלום"), Some("kasnak-hebrew"));
        assert_eq!(font("สวัสดี"), Some("kasnak-thai"));
        assert_eq!(font("नमस्ते"), Some("kasnak-hindi"));
    }
}

/// The sewing routes stored in the built-in fonts give exactly the routes the search finds:
/// every glyph, both parities (D-64: first use reads the routes instead of searching).
#[cfg(not(feature = "external-fonts"))] // needs the compiled-in fonts
#[test]
fn stored_routes_equal_searched_routes() {
    use crate::builtin::Parity;
    for f in registry::FONTS {
        if f.bytes.is_empty() {
            continue; // fonts loaded at run time (external-fonts builds)
        }
        let data = super::kasfont::decode(f.bytes).unwrap();
        assert!(!data.routes.is_empty(), "{}: no stored routes", f.name);
        let stored: std::collections::HashMap<char, _> =
            data.routes.iter().map(|(c, p)| (*c, p.clone())).collect();
        let font = super::model::KasFont::from_bytes(f.bytes).unwrap();
        // The search takes long for characters of a dozen strokes: a few of them are enough.
        let step = if f.on_demand { 7 } else { 1 };
        // Fonts with shaping rules (D-117) sew the glyphs they store by glyph id.
        let chars: Vec<char> = if data.layout.is_some() {
            data.glyphs.iter().map(|g| g.ch).filter(|&c| super::kasfont::is_private(c)).collect()
        } else {
            sampled(f)
        };
        for c in chars.into_iter().rev().step_by(step) {
            let g = &font.any_glyph(c).unwrap().glyph;
            let plans = stored.get(&c);
            assert_eq!(
                plans.is_some(),
                g.strokes.len() >= 3,
                "{} {c:?}: {} strokes",
                f.name,
                g.strokes.len()
            );
            for parity in [Parity::Return, Parity::Far] {
                let searched = crate::builtin::route::route(&g.strokes, parity, g.advance);
                assert_eq!(g.route(parity), &searched, "{} {c:?} {parity:?}", f.name);
                if let Some(p) = plans {
                    let plan = p[parity as usize].as_ref().expect("plan");
                    assert_eq!(
                        crate::builtin::route::replay(&g.strokes, parity, plan).as_ref(),
                        Some(&searched)
                    );
                }
            }
        }
    }
}

/// A stored plan that does not fit the glyph (a damaged file) is ignored: the route is searched.
#[cfg(not(feature = "external-fonts"))] // needs the compiled-in fonts
#[test]
fn damaged_route_plans_fall_back_to_the_search() {
    use crate::builtin::{Parity, RoutePlan};
    let font = registry::font("kasnak-serif").unwrap();
    let src = &font.glyph('H').unwrap().glyph;
    let g = crate::builtin::Glyph::new(src.advance, src.strokes.clone());
    let searched = crate::builtin::route::route(&g.strokes, Parity::Return, g.advance);
    for bad in [
        RoutePlan::Whole(vec![(0, false)]),
        RoutePlan::Whole(vec![(99, false); 3]),
        RoutePlan::SplitSearch(vec![(0, false), (0, true)]),
    ] {
        let g = crate::builtin::Glyph::new(g.advance, g.strokes.clone()).with_plans([Some(bad), None]);
        assert_eq!(g.route(Parity::Return), &searched);
    }
}

/// D-115, a deliberate exception to D-31: text saved with letters a font lacked sewed empty boxes (the text panel
/// warned about them); it now sews those letters, so the rest of such a line moves.
#[cfg(not(feature = "external-fonts"))] // needs the compiled-in fonts
#[test]
fn letters_that_were_boxes_are_sewn_now() {
    let shapes = |font: &str, text: &str| {
        let o = text_object(text, FontRef::Builtin { name: font.into() }, 10.0, GlyphStitch::Satin);
        let v = kasnak_core::Design::new().settings.defaults_version;
        expand_text_with_assets(&o, v, &no_assets)
            .expect("expand")
            .into_iter()
            .map(|g| g.shape)
            .collect::<Vec<_>>()
    };
    for (font, text) in [
        ("kasnak-sans", "П"),
        ("kasnak-block", "Ж"),
        ("kasnak-script", "№"),
        ("kasnak-geometric", "ở"),
        ("kasnak-round-display", "λ"),
        ("kasnak-japanese", "Ж"),
    ] {
        // U+E000 (private use) has no glyph in any font: the box.
        assert_ne!(shapes(font, text), shapes(font, "\u{E000}"), "{font}: {text} is a box");
    }
}

/// Arabic (D-117): the fonts keep their shaping rules; letters join and read from the right.
#[cfg(not(feature = "external-fonts"))] // needs the compiled-in fonts
mod arabic {
    use super::*;

    const FONTS: [&str; 2] = ["kasnak-arabic", "kasnak-arabic-kufi"];

    /// Letters of one line that sew something (drawing order, left to right) by their text.
    fn letters(text: &str, font: &str) -> Vec<String> {
        let o = text_object(text, FontRef::Builtin { name: font.into() }, 20.0, GlyphStitch::Auto);
        let Shape::Text(spec) = &o.shape else { unreachable!() };
        let f = registry::font(font).unwrap();
        let lines = super::super::sew::shape_lines(
            f,
            text,
            spec,
            &o.underlay,
            kasnak_core::defaults::DEFAULTS_VERSION,
        );
        // Letters that sew nothing are left out (the empty alef of the kufi lam-alef), spaces kept.
        lines[0]
            .iter()
            .filter(|g| !g.parts.is_empty() || g.label.trim().is_empty())
            .map(|g| g.label.clone())
            .collect()
    }

    #[test]
    fn arabic_fonts_shape_join_and_read_from_the_right() {
        for name in FONTS {
            let font = registry::font(name).unwrap_or_else(|| panic!("{name} does not load"));
            assert!(
                font.layout().is_some() && font.license.starts_with("SIL OFL 1.1") && font.cell().is_none()
            );
            for c in "ابتثجحخدذرزسشصضطظعغفقكلمنهويءآأإةى پچژگکیہے ٠١٢٣٤٥٦٧٨٩ ۰۱۲ 0123456789".chars()
            {
                assert!(c.is_whitespace() || font.glyph(c).is_some(), "{name} lacks {c}");
            }
            // Joined letters are one; the first letter is on the right.
            assert_eq!(letters("محمد", name), ["محمد"], "{name}");
            assert_eq!(letters("ب ج", name), ["ج", " ", "ب"], "{name}");
            // Lam and alef become one letter; numbers keep their order.
            assert_eq!(letters("لا", name), ["لا"], "{name}");
            let l = letters("عام 2026", name);
            // The alef never joins the letter after it.
            assert_eq!(l, ["2", "0", "2", "6", " ", "م", "عا"], "{name}");
        }
        assert_eq!(crate::font_for_script("شكرا"), Some("kasnak-arabic"));
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn joined_words_sew_without_cuts() {
        for name in FONTS {
            for h in [14.0, 25.0] {
                assert_eq!(crate::sew_tests::trims("محمد", h, name, GlyphStitch::Auto), 0, "{name} {h}");
            }
        }
    }
}

/// Every built-in font file reads and writes back byte for byte: the optional sections (routes, median width of
/// D-115, shaping rules of D-117) neither change nor drop anything of a file (D-31).
#[cfg(not(feature = "external-fonts"))] // needs the compiled-in fonts
#[test]
fn builtin_font_files_round_trip() {
    for f in registry::FONTS {
        let data = super::kasfont::decode(f.bytes).unwrap_or_else(|e| panic!("{}: {e}", f.name));
        assert!(super::kasfont::encode(&data) == f.bytes, "{} changes when read and written back", f.name);
    }
}

/// Hebrew (D-117): letters read from the right, points stay with their letter, a Latin word keeps its order.
#[cfg(not(feature = "external-fonts"))] // needs the compiled-in fonts
#[test]
fn hebrew_reads_from_the_right() {
    for name in ["kasnak-hebrew", "kasnak-hebrew-serif"] {
        let font = registry::font(name).unwrap_or_else(|| panic!("{name} does not load"));
        assert!(font.layout().is_some() && font.license.starts_with("SIL OFL 1.1"));
        for c in "אבגדהוזחטיכךלמםנןסעפףצץקרשת0123456789".chars() {
            assert!(font.glyph(c).is_some(), "{name} lacks {c}");
        }
        let o = text_object("x", FontRef::Builtin { name: name.into() }, 20.0, GlyphStitch::Auto);
        let Shape::Text(spec) = &o.shape else { unreachable!() };
        let letters = |text: &str| -> Vec<String> {
            let lines = super::sew::shape_lines(
                font,
                text,
                spec,
                &o.underlay,
                kasnak_core::defaults::DEFAULTS_VERSION,
            );
            lines[0].iter().map(|g| g.label.clone()).collect()
        };
        assert_eq!(letters("שלום"), ["ם", "ו", "ל", "ש"], "{name}");
        // Points are part of their letter.
        assert_eq!(letters("שָׁלוֹם"), ["ם", "וֹ", "ל", "שָׁ"], "{name}");
        // The brackets around a Latin word are mirrored: "(Ali) בוט" on the cloth.
        assert_eq!(letters("טוב (Ali)"), [")", "A", "l", "i", "(", " ", "ב", "ו", "ט"], "{name}");
    }
    assert_eq!(crate::font_for_script("שלום"), Some("kasnak-hebrew"));
}

/// D-120: the letters prepared once per process are kept apart for the two maths modes. A design
/// at defaults v10 (portable maths) and an older one (the system's) opened in one session each get
/// letters analysed with their own maths, whichever came first.
#[test]
fn prepared_letters_are_kept_per_maths_mode() {
    use crate::builtin::{self, Parity, analyse_ends};
    use kasnak_core::fmath::Scope;

    let same = |a: &[[f64; 2]], b: &[[f64; 2]]| {
        a.len() == b.len()
            && a.iter()
                .zip(b)
                .all(|(x, y)| x[0].to_bits() == y[0].to_bits() && x[1].to_bits() == y[1].to_bits())
    };
    for portable in [true, false, true] {
        let _maths = Scope::set(portable);
        // The stroke fonts drawn in code: one font per mode, analysed in that mode.
        for name in [kasnak_core::DEFAULT_BUILTIN_FONT, builtin::BLOCK_FONT] {
            let font = builtin::font(name).unwrap();
            let other = {
                let _other = Scope::set(!portable);
                builtin::font(name).unwrap()
            };
            assert!(!std::ptr::eq(font, other), "{name}: one copy for both maths modes");
            for c in ['a', 'R', '8'] {
                let g = font.glyph(c).unwrap();
                assert!(same(&g.ext, &analyse_ends(&g.strokes)), "{name} {c}: ends analysed in another mode");
            }
        }
        // A converted font: its letters are prepared per mode, routes included.
        let font = registry::font("kasnak-script").unwrap();
        for c in ['a', 'R', '8'] {
            let g = font.glyph(c).unwrap();
            let other = {
                let _other = Scope::set(!portable);
                font.glyph(c).unwrap()
            };
            assert!(!std::ptr::eq(g, other), "kasnak-script {c}: one prepared letter for both maths modes");
            assert!(
                same(&g.glyph.ext, &analyse_ends(&g.glyph.strokes)),
                "kasnak-script {c}: ends analysed in another mode"
            );
            let route = g.glyph.route(Parity::Far) as *const _;
            let other_route = {
                let _other = Scope::set(!portable);
                g.glyph.route(Parity::Far) as *const _
            };
            assert!(
                !std::ptr::eq(route, other_route),
                "kasnak-script {c}: one cached route for both maths modes"
            );
        }
    }
}

/// Thai (D-117): marks stack on their consonant, a cluster is one letter, the text reads left to right.
#[cfg(not(feature = "external-fonts"))] // needs the compiled-in fonts
#[test]
fn thai_marks_stay_with_their_consonant() {
    for name in ["kasnak-thai", "kasnak-thai-looped"] {
        let font = registry::font(name).unwrap_or_else(|| panic!("{name} does not load"));
        assert!(font.layout().is_some() && font.license.starts_with("SIL OFL 1.1"));
        for c in "กขคฆงจฉชซญฎฏฐฑฒณดตถทธนบปผฝพฟภมยรลวศษสหฬอฮะาำิีึืุูเแโใไๅ่้๊๋์๐๑๒๓๔๕๖๗๘๙".chars()
        {
            assert!(font.glyph(c).is_some(), "{name} lacks {c}");
        }
        let o = text_object("x", FontRef::Builtin { name: name.into() }, 20.0, GlyphStitch::Auto);
        let Shape::Text(spec) = &o.shape else { unreachable!() };
        let letters = |text: &str| -> Vec<String> {
            let lines = super::sew::shape_lines(
                font,
                text,
                spec,
                &o.underlay,
                kasnak_core::defaults::DEFAULTS_VERSION,
            );
            lines[0].iter().map(|g| g.label.clone()).collect()
        };
        assert_eq!(letters("สวัสดี"), ["ส", "วั", "ส", "ดี"], "{name}");
        // Two marks on one consonant, and sara am (its ring goes above, its tail after the consonant).
        assert_eq!(letters("ปี่น้ำ"), ["ปี่", "น้ำ"], "{name}");
    }
}

/// Devanagari (D-117): conjuncts and the vowel sign before its consonant come from the font; the headline joins a
/// word, so it is one piece sewn without a cut.
#[cfg(not(feature = "external-fonts"))] // needs the compiled-in fonts
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn devanagari_words_are_one_piece() {
    for name in ["kasnak-hindi", "kasnak-hindi-bold"] {
        let font = registry::font(name).unwrap_or_else(|| panic!("{name} does not load"));
        assert!(font.layout().is_some() && font.license.starts_with("SIL OFL 1.1"));
        for c in "अआइईउऊएऐओऔकखगघङचछजझञटठडढणतथदधनपफबभमयरलवशषसहािीुूृेैोौंःँ्०१२३४५६७८९".chars()
        {
            assert!(font.glyph(c).is_some(), "{name} lacks {c}");
        }
        let o = text_object("x", FontRef::Builtin { name: name.into() }, 20.0, GlyphStitch::Auto);
        let Shape::Text(spec) = &o.shape else { unreachable!() };
        let letters = |text: &str| -> Vec<String> {
            let lines = super::sew::shape_lines(
                font,
                text,
                spec,
                &o.underlay,
                kasnak_core::defaults::DEFAULTS_VERSION,
            );
            lines[0].iter().map(|g| g.label.clone()).collect()
        };
        assert_eq!(letters("नमस्ते हिन्दी"), ["नमस्ते", " ", "हिन्दी"], "{name}");
        for word in ["नमस्ते", "हिन्दी", "प्रेम"] {
            assert_eq!(crate::sew_tests::trims(word, 14.0, name, GlyphStitch::Auto), 0, "{name} {word}");
        }
    }
}
