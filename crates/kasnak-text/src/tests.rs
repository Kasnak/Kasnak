//! Crate-level tests of `expand_text` and the built-in fonts.

use kasnak_core::fmath::KMath as _;
use super::*;
use kasnak_core::{
    Affine, Baseline, FontRef, GlyphStitch, LockSettings, Path, Point, Rect, TextAlign, Underlay,
    UnderlayKind, UnderlayLayer,
};

fn text_object(spec: TextSpec) -> Object {
    Object::new(Shape::Text(spec), StitchKind::default(), 2)
}

fn spec(text: &str) -> TextSpec {
    TextSpec { text: text.into(), align: TextAlign::Left, ..TextSpec::default() }
}

fn is_travel(o: &Object) -> bool {
    o.name.ends_with(TRAVEL_SUFFIX)
}

/// All objects, travel runs included.
fn expand_all(spec: TextSpec) -> Vec<Object> {
    expand_text(&text_object(spec)).expect("expand_text")
}

/// Stroke / glyph objects only (hidden travel runs removed).
fn expand(spec: TextSpec) -> Vec<Object> {
    expand_all(spec).into_iter().filter(|o| !is_travel(o)).collect()
}

fn path_of(o: &Object) -> &Path {
    match &o.shape {
        Shape::Path { path } => path,
        other => panic!("expected a path, got {other:?}"),
    }
}

fn bounds(objects: &[Object]) -> Rect {
    objects.iter().fold(Rect::EMPTY, |r, o| r.union(&path_of(o).bounds()))
}

fn sans() -> &'static builtin::StrokeFont {
    builtin::font("kasnak-sans").expect("default font")
}

/// Every original built-in stroke font, with its name (the converted embroidery fonts of
/// wave K4 are tested in `fonts/`).
fn all_fonts() -> Vec<(String, &'static builtin::StrokeFont)> {
    let fonts: Vec<_> =
        builtin_font_names().into_iter().filter_map(|n| builtin::font(&n).map(|f| (n, f))).collect();
    assert!(fonts.len() >= 2, "kasnak-sans and kasnak-block are listed");
    fonts
}

// ---- built-in font sanity ---------------------------------------------------------------

#[test]
fn fonts_build_without_errors() {
    assert_eq!(builtin_font_names()[0], kasnak_core::DEFAULT_BUILTIN_FONT);
    assert!(builtin_font_names().contains(&"kasnak-block".to_string()));
    for (name, font) in all_fonts() {
        assert!(font.build_errors.is_empty(), "{name}: {:#?}", font.build_errors);
        assert!(builtin_font_chars(&name.to_uppercase()).is_some());
    }
    assert!(builtin_font_chars("nope").is_none());
}

#[test]
fn every_glyph_is_sane() {
    for (name, font) in all_fonts() {
        let m = font.metrics;
        for c in font.chars() {
            let g = font.glyph(c).unwrap();
            assert!(g.advance > 0.0 && g.advance < 1200.0, "{name} {c:?} advance {}", g.advance);
            if c.is_whitespace() {
                assert!(g.strokes.is_empty(), "{name} {c:?} should be blank");
                continue;
            }
            assert!(!g.strokes.is_empty(), "{name} {c:?} has no strokes");
            assert_eq!(g.ext.len(), g.strokes.len());
            for (s, ext) in g.strokes.iter().zip(&g.ext) {
                assert!(!s.segs.is_empty(), "{name} {c:?} has an empty stroke");
                assert!(
                    ext.iter().all(|e| e.is_finite() && (0.0..=0.5).contains(e)),
                    "{name} {c:?} ext {ext:?}"
                );
                for p in s.flatten(1.0) {
                    assert!(p.is_finite(), "{name} {c:?} has a non-finite point");
                    assert!(
                        p.x >= -60.0 && p.x <= g.advance + 60.0,
                        "{name} {c:?} x {} outside 0..{} (+-60)",
                        p.x,
                        g.advance
                    );
                    assert!(
                        p.y >= m.descender - 40.0 && p.y <= 1050.0,
                        "{name} {c:?} y {} outside the em box",
                        p.y
                    );
                }
            }
        }
    }
}

#[test]
fn printable_ascii_is_covered() {
    for (name, font) in all_fonts() {
        for c in ' '..='~' {
            assert!(font.glyph(c).is_some(), "{name}: missing {c:?}");
        }
    }
}

#[test]
fn turkish_and_latin1_letters_are_covered() {
    for (name, font) in all_fonts() {
        for c in "çÇğĞıİöÖşŞüÜ".chars() {
            assert!(font.glyph(c).is_some(), "{name}: missing Turkish {c:?}");
        }
        for c in "áàâäãåéèêëíìîïóòôõúùûñýÿßÁÀÂÄÃÅÉÈÊËÍÌÎÏÓÒÔÕÚÙÛÑÝØø€£₺".chars()
        {
            assert!(font.glyph(c).is_some(), "{name}: missing {c:?}");
        }
        // Accented letters have more strokes than their base and keep its advance.
        let (i, dotless) = (font.glyph('i').unwrap(), font.glyph('ı').unwrap());
        assert_eq!(i.strokes.len(), dotless.strokes.len() + 1);
        assert_eq!(i.advance, dotless.advance);
        assert_eq!(font.glyph('İ').unwrap().strokes.len(), 2);
        // Accents sit above the letter.
        let top = font.glyph('Ğ').unwrap().top();
        assert!(top > font.metrics.cap_height + 100.0, "{name}: {top}");
    }
}

#[test]
fn turkish_text_expands_without_boxes() {
    let text = "Çiğdem Işık Şüheda Öztürk İzmir";
    for (name, font) in all_fonts() {
        let s = TextSpec { font: FontRef::Builtin { name: name.clone() }, ..spec(text) };
        let objects = expand(s);
        // One object per stroke (piece) of each letter's own glyph: no fallback boxes.
        let pieces = |c: char| {
            let g = font.glyph(c).expect("covered");
            g.route(builtin::Parity::Return).split.as_ref().map_or(g.strokes.len(), |s| s.strokes.len())
        };
        let expected: usize = text.chars().filter(|c| !c.is_whitespace()).map(pieces).sum();
        assert_eq!(objects.len(), expected, "{name}");
        let names: Vec<&str> = objects.iter().map(|o| o.name.as_str()).collect();
        assert!(names.contains(&"Text \"ğ\"") && names.contains(&"Text \"İ\""));
        assert!(objects.iter().all(|o| matches!(o.stitch, StitchKind::Satin(_))));
    }
}

#[test]
fn unknown_characters_draw_a_box() {
    let objects = expand(spec("☃"));
    assert_eq!(objects.len(), 4);
    assert!(objects.iter().all(|o| o.name == "Text \"☃\""));
    // Lone combining marks and control characters never panic.
    expand(spec("\u{0301}a\u{0308}\u{0007}\u{200B}\t\u{FFFF}"));
}

#[test]
fn combining_marks_attach_to_their_letter() {
    let precomposed = expand(spec("é"));
    let decomposed = expand(spec("e\u{0301}"));
    assert_eq!(precomposed.len(), decomposed.len());
    let (a, b) = (bounds(&precomposed), bounds(&decomposed));
    assert!(a.min.dist(b.min) < 1e-9 && a.max.dist(b.max) < 1e-9);
}

// ---- expand_text basics ------------------------------------------------------------------

#[test]
fn empty_text_gives_no_objects() {
    assert!(expand(spec("")).is_empty());
    assert!(expand(spec("  \n \t")).is_empty());
    // Even with a font that cannot be resolved.
    let s = TextSpec {
        font: FontRef::System { family: "No Such Font 123".into(), bold: false, italic: false },
        ..spec("")
    };
    assert!(expand(s).is_empty());
}

#[test]
fn errors_are_reported_not_panics() {
    let not_text =
        Object::new(Shape::Path { path: Path::rect(0.0, 0.0, 1.0, 1.0) }, StitchKind::default(), 0);
    assert!(matches!(expand_text(&not_text), Err(Error::Invalid(_))));
    for h in [0.0, -5.0, f64::NAN, f64::INFINITY] {
        let o = text_object(TextSpec { height_mm: h, ..spec("A") });
        assert!(expand_text(&o).is_err(), "height {h}");
    }
    let o = text_object(TextSpec { weight: 0.0, ..spec("A") });
    assert!(expand_text(&o).is_err());
    let o = text_object(TextSpec { font: FontRef::Builtin { name: "kasnak-nope".into() }, ..spec("A") });
    assert!(matches!(expand_text(&o), Err(Error::Invalid(_))));
    // Embedded fonts need the design assets (`expand_text_with_assets`).
    let o = text_object(TextSpec { font: FontRef::Embedded { asset: "x.ttf".into() }, ..spec("A") });
    assert!(matches!(expand_text(&o), Err(Error::Invalid(_) | Error::Unsupported(_))));
    let o = text_object(TextSpec {
        font: FontRef::System { family: "No Such Font 123".into(), bold: false, italic: false },
        ..spec("A")
    });
    assert!(expand_text(&o).is_err());
    let o = text_object(TextSpec { baseline: Baseline::Path { path: Path::default() }, ..spec("A") });
    assert!(expand_text(&o).is_err());
}

#[test]
fn objects_copy_text_settings() {
    let mut obj = text_object(spec("AB"));
    obj.transform = Affine::translate(5.0, 7.0).then(&Affine::rotate(0.3));
    obj.locks = LockSettings { count: 5, ..LockSettings::default() };
    obj.underlay = Underlay::Manual {
        layers: vec![UnderlayLayer { kind: UnderlayKind::ZigZag, ..UnderlayLayer::default() }],
    };
    obj.visible = false;
    let objects = expand_text(&obj).unwrap();
    assert!(!objects.is_empty());
    let mut ids = std::collections::HashSet::new();
    for o in &objects {
        assert_eq!(o.thread, 2);
        assert_eq!(o.transform, obj.transform);
        assert!(!o.visible);
        assert_ne!(o.id, obj.id);
        assert!(ids.insert(o.id), "ids must be unique");
        assert!(o.name.starts_with("Text \"A\"") || o.name.starts_with("Text \"B\""));
        // Built-in strokes are open centre lines.
        assert!(!path_of(o).is_closed());
        if is_travel(o) {
            // Hidden travel: plain run, no locks, no underlay.
            assert!(matches!(o.stitch, StitchKind::Run(_)));
            assert!(!o.locks.tie_in && !o.locks.tie_off);
            assert_eq!(o.underlay, Underlay::None);
        } else {
            assert_eq!(o.locks, obj.locks);
            // An explicit underlay is kept.
            assert_eq!(o.underlay, obj.underlay);
        }
    }
    // Automatic underlay becomes the lettering underlay (centre run below 1.5 mm).
    let objects = expand(TextSpec { height_mm: 10.0, ..spec("H") });
    for o in &objects {
        let Underlay::Manual { layers } = &o.underlay else { panic!("{:?}", o.underlay) };
        assert_eq!(layers.len(), 1);
        assert_eq!(layers[0].kind, UnderlayKind::CenterRun);
    }
}

#[test]
fn stitch_choice_for_builtin_font() {
    // Normal size: satin with the derived width.
    let objects = expand(TextSpec { height_mm: 20.0, ..spec("H") });
    for o in &objects {
        match &o.stitch {
            StitchKind::Satin(p) => assert!((p.width - 2.6).abs() < 1e-9, "{}", p.width),
            other => panic!("{other:?}"),
        }
    }
    // Heavier weight: wider column.
    let objects = expand(TextSpec { height_mm: 20.0, weight: 1.5, ..spec("H") });
    assert!(
        matches!(&objects[0].stitch, StitchKind::Satin(p) if (p.width - 3.6).abs() < 1e-9),
        "capped at 18 %"
    );
    // Tiny auto text: bean run. Fill falls back to satin (stroke fonts have no areas).
    let objects = expand(TextSpec { height_mm: 4.0, ..spec("H") });
    assert!(matches!(&objects[0].stitch, StitchKind::Run(r) if r.repeats == 3));
    let objects = expand(TextSpec { glyph_stitch: GlyphStitch::Fill, ..spec("H") });
    assert!(matches!(&objects[0].stitch, StitchKind::Satin(_)));
    let objects = expand(TextSpec { glyph_stitch: GlyphStitch::Run, ..spec("H") });
    assert!(matches!(&objects[0].stitch, StitchKind::Run(r) if r.repeats == 1));
}

// ---- layout --------------------------------------------------------------------------------

#[test]
fn stems_span_exactly_the_cap_height() {
    for h in [6.0, 10.0, 25.0] {
        let b = bounds(&expand(TextSpec { height_mm: h, ..spec("HIL") }));
        assert!((b.min.y + h).abs() < 1e-9, "top {} for h {h}", b.min.y);
        assert!(b.max.y.abs() < 1e-9, "baseline {} for h {h}", b.max.y);
    }
    // Running stitch text uses the bare skeleton.
    let b = bounds(&expand(TextSpec { height_mm: 10.0, glyph_stitch: GlyphStitch::Run, ..spec("H") }));
    assert!((b.height() - 10.0).abs() < 1e-9);
}

fn line_width(text: &str, s: TextSpec) -> f64 {
    let lines = stroke::shape_lines(sans(), text, &s, &kasnak_core::Underlay::Auto, true);
    layout::pen_positions(&lines[0], s.letter_spacing, TextAlign::Left).1
}

#[test]
fn widths_spacing_and_kerning() {
    let base = spec("");
    let h = line_width("H", base.clone());
    assert!((line_width("HHH", base.clone()) - 3.0 * h).abs() < 1e-9);
    let spaced = TextSpec { letter_spacing: 1.5, ..base.clone() };
    assert!((line_width("HHH", spaced) - (3.0 * h + 3.0)).abs() < 1e-9);
    // Kerning pulls A and V together.
    let separate = line_width("A", base.clone()) + line_width("V", base.clone());
    assert!(line_width("AV", base.clone()) < separate - 0.3);
    assert!(line_width("To", base.clone()) < line_width("T", base.clone()) + line_width("o", base.clone()));
    // Accented letters kern like their base.
    assert!((line_width("ÁV", base.clone()) - line_width("AV", base)).abs() < 1e-9);
}

#[test]
fn alignment_moves_the_anchor() {
    let left = bounds(&expand(TextSpec { align: TextAlign::Left, ..spec("HOH") }));
    let center = bounds(&expand(TextSpec { align: TextAlign::Center, ..spec("HOH") }));
    let right = bounds(&expand(TextSpec { align: TextAlign::Right, ..spec("HOH") }));
    let w = line_width("HOH", spec(""));
    assert!(left.min.x >= 0.0 && left.max.x <= w + 1e-9);
    assert!(center.center().x.abs() < 0.05, "centre {}", center.center().x);
    assert!(right.max.x <= 1e-9 && right.min.x >= -w);
    assert!((left.min.x - center.min.x - w / 2.0).abs() < 1e-9);
}

#[test]
fn multiple_lines_stack_downwards() {
    let one = bounds(&expand(spec("HH")));
    let s = TextSpec { line_spacing: 1.5, height_mm: 10.0, ..spec("HH\nHH\r\nHH") };
    let objects = expand(s);
    let b = bounds(&objects);
    assert!((b.max.y - 30.0).abs() < 1e-9, "{b:?}");
    assert!((b.min.y - one.min.y).abs() < 1e-9);
    assert!((b.width() - one.width()).abs() < 1e-9);
    // Centre alignment centres every line on x = 0.
    let objects = expand(TextSpec { align: TextAlign::Center, ..spec("H\nHHHH") });
    let line2: Vec<Object> = objects.iter().filter(|o| path_of(o).bounds().min.y > 1.0).cloned().collect();
    assert!(bounds(&line2).center().x.abs() < 1e-6);
}

/// Bottom and top of every `I` stem (it sits exactly at its glyph's centre). The stem may be
/// sewn either way: `key` is smaller at the bottom end.
fn stem_ends(objects: &[Object], key: impl Fn(Point) -> f64) -> Vec<(Point, Point)> {
    objects
        .iter()
        .map(|o| {
            let n = &path_of(o).subpaths[0].nodes;
            let (a, b) = (n[0].p, n[n.len() - 1].p);
            if key(a) <= key(b) { (a, b) } else { (b, a) }
        })
        .collect()
}

#[test]
fn circle_baseline_places_glyphs_on_the_radius() {
    let r = 40.0;
    let h = 10.0;
    let objects = expand(TextSpec {
        height_mm: h,
        baseline: Baseline::Circle { radius: r },
        align: TextAlign::Center,
        ..spec("IIIII")
    });
    assert_eq!(objects.len(), 5);
    for (bottom, top) in stem_ends(&objects, |p| p.length()) {
        assert!((bottom.length() - r).abs() < 1e-6, "bottom at {}", bottom.length());
        assert!((top.length() - (r + h)).abs() < 1e-6, "top at {}", top.length());
    }
    // Centred text is centred at 12 o'clock; reading clockwise means x grows.
    let ends = stem_ends(&objects, |p| p.length());
    assert!(ends[2].0.x.abs() < 1e-9 && ends[2].0.y < 0.0);
    assert!(ends[0].0.x < 0.0 && ends[4].0.x > 0.0);
}

#[test]
fn arc_baselines_top_and_bottom() {
    let r = 50.0;
    let h = 8.0;
    let top = expand(TextSpec {
        height_mm: h,
        baseline: Baseline::Arc { radius: r, clockwise: true },
        align: TextAlign::Center,
        ..spec("III")
    });
    let centre = Point::new(0.0, r);
    for (bottom, tip) in stem_ends(&top, |p| p.dist(centre)) {
        assert!((bottom.dist(centre) - r).abs() < 1e-6);
        assert!((tip.dist(centre) - (r + h)).abs() < 1e-6, "glyphs point outwards");
    }
    // The middle glyph's baseline is at the origin.
    assert!(stem_ends(&top, |p| p.dist(Point::new(0.0, r)))[1].0.length() < 1e-6);

    let bottom = expand(TextSpec {
        height_mm: h,
        baseline: Baseline::Arc { radius: r, clockwise: false },
        align: TextAlign::Center,
        ..spec("III")
    });
    let centre = Point::new(0.0, -r);
    let ends = stem_ends(&bottom, |p| -p.dist(centre));
    for (b, tip) in &ends {
        assert!((b.dist(centre) - r).abs() < 1e-6);
        assert!((tip.dist(centre) - (r - h)).abs() < 1e-6, "glyphs point to the centre");
    }
    // Reads left to right along the bottom: the ends curve upwards.
    assert!(ends[0].0.x < ends[2].0.x && ends[0].0.y < 0.0 && ends[2].0.y < 0.0);

    // A second line on a top arc goes inside; too many lines for the radius is an error.
    let o =
        text_object(TextSpec { height_mm: 10.0, baseline: Baseline::Circle { radius: 5.0 }, ..spec("I\nI") });
    assert!(expand_text(&o).is_err());
}

#[test]
fn path_baseline_follows_the_path() {
    // Along the x axis the path baseline matches straight left-aligned text.
    let straight = expand(spec("HAT"));
    let along = expand(TextSpec {
        baseline: Baseline::Path { path: Path::polyline(&[Point::ZERO, Point::new(200.0, 0.0)], false) },
        ..spec("HAT")
    });
    assert_eq!(straight.len(), along.len());
    for (a, b) in straight.iter().zip(&along) {
        let (ba, bb) = (path_of(a).bounds(), path_of(b).bounds());
        assert!(ba.min.dist(bb.min) < 1e-6 && ba.max.dist(bb.max) < 1e-6);
    }
    // Along a downward vertical path, glyphs are rotated by 90 degrees.
    let path = Path::polyline(&[Point::ZERO, Point::new(0.0, 100.0)], false);
    let objects = expand(TextSpec { height_mm: 10.0, baseline: Baseline::Path { path }, ..spec("III") });
    for (bottom, top) in stem_ends(&objects, |p| p.x) {
        assert!(bottom.x.abs() < 1e-6, "baseline on the path");
        assert!((top.x - 10.0).abs() < 1e-6, "up = +x after rotating by 90 degrees");
        assert!(bottom.y > 0.0 && bottom.y < 100.0);
    }
    // Centre alignment centres the text on the path's middle.
    let path = Path::polyline(&[Point::ZERO, Point::new(100.0, 0.0)], false);
    let objects =
        expand(TextSpec { baseline: Baseline::Path { path }, align: TextAlign::Center, ..spec("HOH") });
    assert!((bounds(&objects).center().x - 50.0).abs() < 0.05);
}

// ---- system fonts --------------------------------------------------------------------------

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn system_font_outlines() {
    let families = system_font_families();
    let mut sorted = families.clone();
    sorted.sort_by_key(|a| a.to_lowercase());
    sorted.dedup();
    assert_eq!(families.len(), sorted.len(), "families are de-duplicated");
    let Some(family) = ["Arial", "Segoe UI", "DejaVu Sans", "Liberation Sans", "Helvetica", "Noto Sans"]
        .into_iter()
        .find(|f| families.iter().any(|g| g == f))
    else {
        eprintln!("no common system font found; skipping the system font test");
        return;
    };
    let font = FontRef::System { family: family.to_string(), bold: false, italic: false };
    let h = 20.0;
    let objects = expand(TextSpec { font: font.clone(), height_mm: h, ..spec("H") });
    assert_eq!(objects.len(), 1);
    let b = path_of(&objects[0]).bounds();
    assert!((b.height() - h).abs() < h * 0.03, "{family}: H is {} mm tall", b.height());
    assert!(b.max.y.abs() < 0.1, "H sits on the baseline");
    assert!(path_of(&objects[0]).is_closed());
    assert!(
        matches!(objects[0].stitch, StitchKind::Fill(_)),
        "H has junctions: auto satin cannot follow them"
    );
    // Simple columns (no branches) and plain rings stay satin; branched letters are filled.
    for c in ["I", "l", "o", "O", "C", "S"] {
        let g = expand(TextSpec { font: font.clone(), height_mm: h, ..spec(c) });
        assert!(matches!(g[0].stitch, StitchKind::Satin(_)), "{family} {c} should be satin");
    }
    for c in ["E", "A", "K", "k", "T", "B", "8"] {
        let g = expand(TextSpec { font: font.clone(), height_mm: h, ..spec(c) });
        assert!(matches!(g[0].stitch, StitchKind::Fill(_)), "{family} {c} should be filled");
    }

    // Holes are subpaths; Turkish text shapes; big letters become fills; tiny ones runs.
    let o = expand(TextSpec { font: font.clone(), height_mm: h, ..spec("o") });
    assert_eq!(path_of(&o[0]).subpaths.len(), 2);
    let tr = expand(TextSpec { font: font.clone(), ..spec("Çiğdem ışık") });
    assert!(tr.iter().any(|o| o.name == "Text \"ğ\""));
    let big = expand(TextSpec { font: font.clone(), height_mm: 120.0, ..spec("O") });
    assert!(matches!(big[0].stitch, StitchKind::Fill(_)));
    let tiny = expand(TextSpec { font: font.clone(), height_mm: 3.0, ..spec("O") });
    assert!(matches!(tiny[0].stitch, StitchKind::Run(_)));
    // Family names are matched case-insensitively; bold/italic resolve to something usable.
    let lower = FontRef::System { family: family.to_lowercase(), bold: true, italic: true };
    assert_eq!(expand(TextSpec { font: lower, ..spec("Ab") }).len(), 2);

    // Stitch angle: default fill angle without an angle, the given angle with one; satin
    // glyphs get fixed-angle satin; runs are untouched.
    assert!(
        matches!(&big[0].stitch, StitchKind::Fill(f) if (f.angle_deg - GLYPH_FILL_ANGLE_DEG).abs() < 1e-9)
    );
    let angled = |text: &str, h: f64| {
        expand(TextSpec { font: font.clone(), height_mm: h, angle_deg: Some(-20.0), ..spec(text) })
    };
    assert!(
        matches!(&angled("O", 120.0)[0].stitch, StitchKind::Fill(f) if (f.angle_deg - 160.0).abs() < 1e-9)
    );
    assert!(matches!(&angled("I", h)[0].stitch, StitchKind::Satin(s) if s.angle_deg == Some(160.0)));
    let upright = expand(TextSpec { font: font.clone(), height_mm: h, ..spec("I") });
    assert!(matches!(&upright[0].stitch, StitchKind::Satin(s) if s.angle_deg.is_none()));
    assert!(matches!(&angled("O", 3.0)[0].stitch, StitchKind::Run(_)));
}

// ---- stitch angle --------------------------------------------------------------------------

fn satin_angle(o: &Object) -> Option<f64> {
    match &o.stitch {
        StitchKind::Satin(s) => s.angle_deg,
        other => panic!("satin expected, got {other:?}"),
    }
}

#[test]
fn no_angle_keeps_automatic_satin() {
    for (name, _) in all_fonts() {
        let objects = expand(TextSpec { font: FontRef::Builtin { name }, ..spec("Kasnak ğ 8") });
        assert!(objects.iter().all(|o| satin_angle(o).is_none()));
    }
    // Runs never get an angle.
    let tiny = expand(TextSpec { height_mm: 3.0, angle_deg: Some(30.0), ..spec("ab") });
    assert!(tiny.iter().all(|o| matches!(o.stitch, StitchKind::Run(_))));
}

#[test]
fn angle_passes_through_on_a_straight_baseline() {
    for (a, expected) in
        [(30.0, 30.0), (0.0, 0.0), (-30.0, 150.0), (200.0, 20.0), (180.0, 0.0), (-1e-15, 0.0)]
    {
        let objects = expand(TextSpec { angle_deg: Some(a), ..spec("Hello\nWorld") });
        assert!(!objects.is_empty());
        for o in &objects {
            let got = satin_angle(o).expect("fixed-angle satin");
            assert!((got - expected).abs() < 1e-9, "angle {a}: got {got}");
            assert!((0.0..180.0).contains(&got));
        }
    }
    let bad = text_object(TextSpec { angle_deg: Some(f64::NAN), ..spec("A") });
    assert!(expand_text(&bad).is_err());
}

#[test]
fn angle_rotates_with_glyphs_on_a_circle() {
    // Angle 0 = horizontal in each glyph's frame, i.e. perpendicular to the upright stem of
    // an `I`, which points away from the circle's centre.
    let objects = expand(TextSpec {
        baseline: Baseline::Circle { radius: 40.0 },
        align: TextAlign::Center,
        angle_deg: Some(0.0),
        ..spec("IIIII")
    });
    let mut angles = Vec::new();
    for (o, (bottom, top)) in objects.iter().zip(stem_ends(&objects, |p| p.length())) {
        let a = satin_angle(o).expect("fixed-angle satin");
        assert!((0.0..180.0).contains(&a));
        let stitch = Point::new(a.to_radians().k_cos(), a.to_radians().k_sin());
        let stem = (top - bottom).normalized();
        assert!(stitch.dot(stem).abs() < 1e-9, "stitch {a} deg not across the stem");
        angles.push(a);
    }
    // The middle glyph is upright; its neighbours are rotated symmetrically.
    assert!(angles[2].abs() < 1e-9 || (angles[2] - 180.0).abs() < 1e-9);
    assert!((angles[1] + angles[3] - 180.0).abs() < 1e-6, "{angles:?}");
    assert!(angles[3] > 0.0 && angles[3] < 90.0, "{angles:?}");
    // Same text on a straight baseline keeps the angle unchanged.
    let straight = expand(TextSpec { angle_deg: Some(0.0), ..spec("IIIII") });
    assert!(straight.iter().all(|o| satin_angle(o) == Some(0.0)));
}

#[test]
fn heavy_weight_keeps_dots_and_accents_apart() {
    for weight in [0.7, 1.0, 1.4, 2.5] {
        for text in ["i", "ö", "Ğ"] {
            let objects = expand(TextSpec { height_mm: 12.0, weight, ..spec(text) });
            let StitchKind::Satin(p) = &objects[0].stitch else { panic!("satin expected") };
            // Accent strokes lie entirely above 70 % of the cap height.
            let (mark, letter): (Vec<Object>, Vec<Object>) =
                objects.iter().cloned().partition(|o| path_of(o).bounds().max.y < -12.0 * 0.7);
            assert_eq!(mark.len(), if text == "ö" { 2 } else { 1 });
            let (letter, mark) = (&letter[..], &mark[..]);
            // Curved parts (the o and G bowls, the breve) reach half a stroke past their centre line.
            let curves = match text {
                "i" => 0.0,
                "ö" => 0.5,
                _ => 1.0,
            };
            let gap = bounds(letter).min.y - bounds(mark).max.y - curves * p.width;
            assert!(gap > 0.4, "{text} at weight {weight}: accent gap {gap:.2} mm");
        }
    }
}

#[test]
fn acute_vertices_are_bevelled() {
    let a = sans().glyph('A').unwrap();
    // Legs meeting at the apex are extended less than a square cap.
    assert!(a.ext[0][1] > 0.2 && a.ext[0][1] < 0.45, "{:?}", a.ext);
    assert_eq!(a.ext[0][1], a.ext[1][0]);
    // The apex reaches (about) the cap line: centre-line top within half a stroke of it.
    let objects = expand(TextSpec { height_mm: 10.0, ..spec("A") });
    let StitchKind::Satin(p) = &objects[0].stitch else { panic!() };
    let top = bounds(&objects).min.y;
    assert!(top < -10.0 + p.width * 0.5 && top > -10.0 - p.width * 0.1, "apex at {top}");
}

/// Design aid: `cargo test -p kasnak-text report_sewing_jumps -- --ignored --nocapture`
/// lists the pen-up distance inside every glyph (font units), longest first.
#[test]
#[ignore]
fn report_sewing_jumps() {
    let font = sans();
    let mut rows: Vec<(f64, char, usize)> = font
        .chars()
        .into_iter()
        .map(|c| {
            let g = font.glyph(c).unwrap();
            let jumps: f64 = g.strokes.windows(2).map(|w| w[0].end().dist(w[1].start)).sum();
            (jumps, c, g.strokes.len())
        })
        .collect();
    rows.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (jumps, c, n) in rows.iter().take(40) {
        println!("{c:?}: {n} strokes, jumps {jumps:.0}");
    }
}

/// Satin loops are closed paths with `centre_line`; every other stroke is an open path whose
/// ends are apart (`kasnak-stitch` would close it and fill it with auto satin otherwise).
#[test]
fn satin_loops_are_closed_centre_lines() {
    for (name, font) in all_fonts() {
        let text: String = font.chars().into_iter().filter(|c| !c.is_whitespace()).collect();
        for h in [5.0, 12.0, 40.0] {
            let s = TextSpec {
                font: FontRef::Builtin { name: name.clone() },
                height_mm: h,
                glyph_stitch: GlyphStitch::Satin,
                ..spec(&text)
            };
            for o in expand(s) {
                let StitchKind::Satin(p) = &o.stitch else { panic!("{name} {}: satin expected", o.name) };
                let sub = &path_of(&o).subpaths[0];
                if sub.closed {
                    // Loops (O, 0, rings) are closed border lines, never filled areas.
                    assert!(p.centre_line, "{name} {}: closed satin must be a centre line", o.name);
                } else {
                    // `kasnak-stitch` closes open paths whose ends are closer than 0.05 mm.
                    let (a, b) = (sub.nodes[0].p, sub.nodes[sub.nodes.len() - 1].p);
                    assert!(a.dist(b) > 0.2, "{name} {} at {h} mm: ends {:.3} mm apart", o.name, a.dist(b));
                    assert!(!p.centre_line);
                }
            }
        }
    }
    let o = expand(TextSpec { height_mm: 20.0, ..spec("O") });
    assert_eq!(o.len(), 1);
    assert!(path_of(&o[0]).is_closed());
    assert!(matches!(&o[0].stitch, StitchKind::Satin(p) if p.centre_line));
    // In running-stitch mode the loop is a closed run.
    let o = expand(TextSpec { height_mm: 20.0, glyph_stitch: GlyphStitch::Run, ..spec("0") });
    assert!(path_of(&o[0]).is_closed() && matches!(o[0].stitch, StitchKind::Run(_)));
}

// ---- sewing route --------------------------------------------------------------------------

/// Every glyph of every built-in font is routed with at most one pen-up move per separate
/// part (connected letters: none), for satin (columns return to their start) and running
/// stitch (strokes end at the far end).
#[test]
fn glyph_routes_need_no_jumps_inside_connected_parts() {
    use builtin::{Parity, route};
    for (name, font) in all_fonts() {
        for c in font.chars() {
            let g = font.glyph(c).unwrap();
            if g.strokes.is_empty() {
                continue;
            }
            let parts = route::parts(&g.strokes);
            for parity in [Parity::Return, Parity::Far] {
                let r = g.route(parity);
                let n = r.split.as_ref().map_or(g.strokes.len(), |s| s.strokes.len());
                let mut seen: Vec<usize> = r.steps.iter().map(|s| s.stroke).collect();
                seen.sort_unstable();
                assert_eq!(seen, (0..n).collect::<Vec<_>>(), "{name} {c:?}: every stroke exactly once");
                let jumps = route::jumps(&g.strokes, parity, r);
                assert!(jumps < parts, "{name} {c:?} {parity:?}: {jumps} jumps for {parts} parts");
            }
        }
    }
    // Connected letters are one part; ö has three.
    let f = sans();
    for c in "EMWAHKBRTXY#".chars() {
        assert_eq!(route::parts(&f.glyph(c).unwrap().strokes), 1, "{c}");
    }
    assert_eq!(route::parts(&f.glyph('ö').unwrap().strokes), 3);
    // Cedillas touch their letter in both styles.
    for (name, font) in all_fonts() {
        for c in "çÇşŞ".chars() {
            assert_eq!(route::parts(&font.glyph(c).unwrap().strokes), 1, "{name} {c}");
        }
    }
}

/// Inside a glyph, every object starts where the previous one left the needle (travel runs
/// bridge the gaps), except where a separate part (accent, dot) begins.
#[test]
fn glyph_objects_connect_without_gaps() {
    use builtin::route;
    for (name, font) in all_fonts() {
        for c in "EMWAHKBRSTXYgkmw8#".chars() {
            let objs = expand_all(TextSpec {
                font: FontRef::Builtin { name: name.clone() },
                height_mm: 10.0,
                ..spec(&c.to_string())
            });
            assert_eq!(route::parts(&font.glyph(c).unwrap().strokes), 1, "{name} {c}");
            // Satin columns return to their start (centre-run underlay at 10 mm).
            let mut pen: Option<Point> = None;
            for o in &objs {
                let sub = &path_of(o).subpaths[0];
                let first = sub.nodes[0].p;
                if let Some(p) = pen {
                    // Directly joined strokes differ only by their end extensions (< 1 width).
                    assert!(
                        p.dist(first) <= 1.3 + 1e-6,
                        "{name} {c:?}: {} starts {:.2} mm away",
                        o.name,
                        p.dist(first)
                    );
                }
                pen = Some(if is_travel(o) { sub.nodes[sub.nodes.len() - 1].p } else { first });
            }
        }
    }
}

/// Design aid: `cargo test -p kasnak-text report_route_times -- --ignored --nocapture`.
#[test]
#[ignore]
fn report_route_times() {
    use builtin::{Parity, route};
    let mut rows = Vec::new();
    for (name, font) in all_fonts() {
        for c in font.chars() {
            let g = font.glyph(c).unwrap();
            for parity in [Parity::Return, Parity::Far] {
                let t = std::time::Instant::now();
                let r = route::route(&g.strokes, parity, g.advance);
                rows.push((
                    t.elapsed().as_secs_f64() * 1000.0,
                    name.clone(),
                    c,
                    parity,
                    g.strokes.len(),
                    r.split.map(|s| s.strokes.len()),
                ));
            }
        }
    }
    rows.sort_by(|a, b| b.0.total_cmp(&a.0));
    let total: f64 = rows.iter().map(|r| r.0).sum();
    println!("total {total:.0} ms");
    for r in rows.iter().take(15) {
        println!("{:.1} ms {} {:?} {:?} strokes {} split {:?}", r.0, r.1, r.2, r.3, r.4, r.5);
    }
}
