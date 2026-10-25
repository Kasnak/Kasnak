//! Tests of the wave K4 lettering features: per-letter overrides (LT-10), border, shadow and
//! alternating threads (LT-17), vertical text (LT-19), letter order (LT-14) and outline satin
//! columns (LT-24).

use super::*;
use kasnak_core::{
    Baseline, BorderStitch, FontRef, GlyphOverride, GlyphStitch, LetterOrder, Path, Point, Rect,
    ShadowStitch, TextAlign, TextBorder, TextShadow,
};

fn text_object(spec: TextSpec) -> Object {
    Object::new(Shape::Text(spec), StitchKind::default(), 2)
}

fn spec(text: &str) -> TextSpec {
    TextSpec { text: text.into(), align: TextAlign::Left, ..TextSpec::default() }
}

fn expand_v(spec: TextSpec, v: u32) -> Vec<Object> {
    expand_text_with(&text_object(spec), v).expect("expand")
}

fn expand2(spec: TextSpec) -> Vec<Object> {
    expand_v(spec, 2)
}

fn is_travel(o: &Object) -> bool {
    o.name.ends_with(TRAVEL_SUFFIX)
}

fn bounds_of(objects: &[&Object]) -> Rect {
    objects.iter().fold(Rect::EMPTY, |r, o| match &o.shape {
        Shape::Path { path } => r.union(&path.bounds()),
        Shape::Column { rail_a, rail_b, .. } => r.union(&rail_a.bounds()).union(&rail_b.bounds()),
        _ => r,
    })
}

fn named<'a>(objects: &'a [Object], label: &str) -> Vec<&'a Object> {
    let name = format!("Text \"{label}\"");
    objects.iter().filter(|o| o.name == name).collect()
}

fn letters_in_order(objects: &[Object]) -> String {
    let mut s = String::new();
    let mut last = String::new();
    for o in objects.iter().filter(|o| !is_travel(o)) {
        if o.name != last {
            if let Some(l) = o.name.strip_prefix("Text \"").and_then(|r| r.strip_suffix('"')) {
                s.push_str(l);
            }
            last = o.name.clone();
        }
    }
    s
}

fn shapes_close(a: &Object, b: &Object, tol: f64) -> bool {
    let pts = |o: &Object| -> Vec<Point> {
        match &o.shape {
            Shape::Path { path } => path.flatten(0.01).into_iter().flat_map(|p| p.points).collect(),
            _ => Vec::new(),
        }
    };
    let (pa, pb) = (pts(a), pts(b));
    pa.len() == pb.len() && pa.iter().zip(&pb).all(|(p, q)| p.dist(*q) < tol)
}

// ---- LT-10 per-letter overrides -------------------------------------------------------------

#[test]
fn override_moves_only_its_letter() {
    let plain = expand2(spec("ABC"));
    let moved = expand2(TextSpec {
        glyph_overrides: vec![GlyphOverride {
            index: 1,
            offset: Point::new(2.0, -3.0),
            ..Default::default()
        }],
        ..spec("ABC")
    });
    let (pb, mb) = (bounds_of(&named(&plain, "B")), bounds_of(&named(&moved, "B")));
    assert!(
        (mb.min.x - pb.min.x - 2.0).abs() < 1e-6 && (mb.min.y - pb.min.y + 3.0).abs() < 1e-6,
        "{pb:?} {mb:?}"
    );
    for l in ["A", "C"] {
        let (p, m) = (named(&plain, l), named(&moved, l));
        assert_eq!(p.len(), m.len());
        assert!(p.iter().zip(&m).all(|(a, b)| shapes_close(a, b, 1e-9)), "{l} must not move");
    }
}

#[test]
fn neutral_override_changes_nothing() {
    let plain = expand2(spec("Kasnak"));
    let neutral = expand2(TextSpec {
        glyph_overrides: vec![GlyphOverride { index: 2, ..Default::default() }],
        letter_order: LetterOrder::Auto,
        ..spec("Kasnak")
    });
    assert_eq!(plain.len(), neutral.len());
    for (a, b) in plain.iter().zip(&neutral) {
        assert_eq!(a.name, b.name);
        assert_eq!(a.stitch, b.stitch);
        assert!(shapes_close(a, b, 1e-9));
    }
}

#[test]
fn override_rotates_and_scales_around_the_letter() {
    let h = 10.0;
    let plain = expand2(spec("HIH"));
    let rotated = expand2(TextSpec {
        glyph_overrides: vec![GlyphOverride { index: 1, rotation_deg: 90.0, ..Default::default() }],
        ..spec("HIH")
    });
    let (p, r) = (bounds_of(&named(&plain, "I")), bounds_of(&named(&rotated, "I")));
    // The I stands on its side, centred on the letter cell's middle at half cap height.
    assert!(r.width() > r.height() * 2.0, "{r:?}");
    assert!((r.center().y + h / 2.0).abs() < 0.2, "{r:?}");
    assert!((r.center().x - p.center().x).abs() < 0.3, "{p:?} {r:?}");

    let scaled = expand2(TextSpec {
        glyph_overrides: vec![GlyphOverride { index: 1, scale: 2.0, ..Default::default() }],
        ..spec("HIH")
    });
    let s = bounds_of(&named(&scaled, "I"));
    assert!((s.height() - 2.0 * h).abs() < 0.05, "scaled I is {} mm tall", s.height());
    assert!(s.max.y.abs() < 0.05, "it still stands on the baseline");
    assert!((s.center().x - p.center().x).abs() < 0.05);
    // Re-shaped at 20 mm: the satin column is as wide as a 20 mm letter's.
    let width = |os: &[&Object]| match &os[0].stitch {
        StitchKind::Satin(p) => p.width,
        other => panic!("{other:?}"),
    };
    let w20 = width(&named(&expand2(TextSpec { height_mm: 20.0, ..spec("I") }), "I"));
    assert!((width(&named(&scaled, "I")) - w20).abs() < 1e-9);
}

#[test]
fn override_thread_and_indices_skip_newlines() {
    let objs = expand2(TextSpec {
        glyph_overrides: vec![GlyphOverride { index: 2, thread: Some(9), ..Default::default() }],
        ..spec("AB\nCD")
    });
    for o in &objs {
        let want = if o.name.contains("\"C\"") { 9 } else { 2 };
        assert_eq!(o.thread, want, "{}", o.name);
    }
}

#[test]
fn override_offsets_follow_curved_baselines() {
    let base = TextSpec { baseline: Baseline::Circle { radius: 30.0 }, ..spec("ABCDEFGH") };
    let plain = expand2(base.clone());
    let moved = expand2(TextSpec {
        glyph_overrides: vec![GlyphOverride {
            index: 5,
            offset: Point::new(0.0, -2.0),
            ..Default::default()
        }],
        ..base
    });
    // "Up" in the letter frame is away from the circle centre.
    let (p, m) = (bounds_of(&named(&plain, "F")).center(), bounds_of(&named(&moved, "F")).center());
    assert!((m.dist(Point::ZERO) - p.dist(Point::ZERO) - 2.0).abs() < 0.05, "{p:?} {m:?}");
}

#[test]
fn invalid_overrides_are_errors() {
    for o in [
        GlyphOverride { scale: 0.0, ..Default::default() },
        GlyphOverride { scale: f64::NAN, ..Default::default() },
        GlyphOverride { offset: Point::new(f64::INFINITY, 0.0), ..Default::default() },
        GlyphOverride { rotation_deg: f64::NAN, ..Default::default() },
    ] {
        let s = TextSpec { glyph_overrides: vec![o], ..spec("A") };
        assert!(expand_text(&text_object(s)).is_err());
    }
}

// ---- LT-17 alternating threads, border, shadow -------------------------------------------------

#[test]
fn alternating_threads_group_by_colour() {
    let objs = expand2(TextSpec { alternate_threads: vec![3, 7], ..spec("AB CD") });
    let thread_of = |l: &str| named(&objs, l)[0].thread;
    assert_eq!((thread_of("A"), thread_of("B"), thread_of("C"), thread_of("D")), (3, 7, 3, 7));
    // One colour block per thread: A C then B D.
    assert_eq!(letters_in_order(&objs), "ACBD");
    let changes = objs.windows(2).filter(|w| w[0].thread != w[1].thread).count();
    assert_eq!(changes, 1);
    // An override wins over the alternation.
    let objs = expand2(TextSpec {
        alternate_threads: vec![3, 7],
        glyph_overrides: vec![GlyphOverride { index: 0, thread: Some(1), ..Default::default() }],
        ..spec("ABC")
    });
    assert_eq!(named(&objs, "A")[0].thread, 1);
    assert_eq!(named(&objs, "B")[0].thread, 7);
    assert_eq!(named(&objs, "C")[0].thread, 3);
}

fn min_distance_to(objs: &[&Object], p: Point) -> f64 {
    objs.iter()
        .flat_map(|o| effects::object_area(o))
        .map(|poly| if poly.contains(p) { 0.0 } else { poly.boundary_distance(p) })
        .fold(f64::INFINITY, f64::min)
}

#[test]
fn border_surrounds_the_letters_at_the_offset() {
    for (stitch, width) in [(BorderStitch::Run, 0.0), (BorderStitch::Bean, 0.0), (BorderStitch::Satin, 1.5)] {
        let border = TextBorder { stitch, width, offset: 1.0, thread: Some(4) };
        let objs = expand2(TextSpec { border: Some(border), height_mm: 15.0, ..spec("Kasnak") });
        let n_border = objs.iter().filter(|o| o.name.ends_with(BORDER_SUFFIX)).count();
        assert!(n_border >= 1, "{stitch:?}");
        // Border objects come last and use the border thread.
        assert!(
            objs[objs.len() - n_border..].iter().all(|o| o.name.ends_with(BORDER_SUFFIX) && o.thread == 4)
        );
        let letters: Vec<&Object> =
            objs.iter().filter(|o| !o.name.ends_with(BORDER_SUFFIX) && !is_travel(o)).collect();
        let outer = objs.iter().find(|o| o.name.ends_with(BORDER_SUFFIX)).unwrap();
        let Shape::Path { path } = &outer.shape else { panic!() };
        assert!(path.is_closed());
        // Every border point is offset (+ half the satin width) away from the letters.
        let want = 1.0 + width / 2.0;
        for pl in path.flatten(0.05) {
            for p in pl.points.iter().step_by(7) {
                let d = min_distance_to(&letters, *p);
                assert!((d - want).abs() < 0.15, "{stitch:?}: border point {p:?} is {d} mm from the letters");
            }
        }
        // The border rings enclose all letters.
        let b = bounds_of(&objs.iter().filter(|o| o.name.ends_with(BORDER_SUFFIX)).collect::<Vec<_>>());
        let l = bounds_of(&letters);
        assert!(b.min.x < l.min.x && b.max.x > l.max.x && b.min.y < l.min.y && b.max.y > l.max.y);
        if stitch == BorderStitch::Satin {
            assert!(
                matches!(&outer.stitch, StitchKind::Satin(s) if s.centre_line && (s.width - 1.5).abs() < 1e-9)
            );
        }
    }
}

#[test]
fn shadow_is_sewn_first_behind_the_letters() {
    for stitch in [ShadowStitch::Fill, ShadowStitch::Run] {
        let shadow = TextShadow { offset: Point::new(1.0, 1.0), stitch, thread: Some(6) };
        let objs = expand2(TextSpec { shadow: Some(shadow), height_mm: 20.0, ..spec("HOT") });
        let n = objs
            .iter()
            .take_while(|o| o.name.ends_with(SHADOW_SUFFIX) || o.name.contains(SHADOW_SUFFIX))
            .count();
        assert!(n >= 1, "{stitch:?}: shadow objects first");
        assert!(objs[..n].iter().all(|o| o.thread == 6));
        assert!(objs[n..].iter().all(|o| !o.name.contains(SHADOW_SUFFIX)));
        // The shadow lies outside the letters (down-right of them).
        let letters: Vec<&Object> = objs[n..].iter().filter(|o| !is_travel(o)).collect();
        let lb = bounds_of(&letters);
        let sb = bounds_of(&objs[..n].iter().collect::<Vec<_>>());
        assert!(sb.max.x > lb.max.x + 0.5 && sb.max.y > lb.max.y + 0.5, "{lb:?} {sb:?}");
        if stitch == ShadowStitch::Fill {
            // Narrow shadow pieces (1 mm) are satin columns, never fills.
            assert!(objs[..n].iter().all(|o| !matches!(o.stitch, StitchKind::Fill(_))), "{:#?}", &objs[..n]);
        }
    }
}

#[test]
fn border_and_shadow_on_outline_fills_and_runs() {
    // Tiny running-stitch text still gets a border around it.
    let objs = expand2(TextSpec {
        height_mm: 4.0,
        border: Some(TextBorder { stitch: BorderStitch::Run, offset: 0.8, ..Default::default() }),
        ..spec("abc")
    });
    assert!(objs.iter().any(|o| o.name.ends_with(BORDER_SUFFIX)));
}

#[test]
fn border_and_shadow_are_fast() {
    let text = "The quick brown fox jumps over the lazy dog 012345";
    assert_eq!(text.chars().count(), 50);
    let s = TextSpec {
        border: Some(TextBorder::default()),
        shadow: Some(TextShadow::default()),
        height_mm: 12.0,
        ..spec(text)
    };
    let time = |s: &TextSpec| {
        let o = text_object(s.clone());
        expand_text_with(&o, 2).unwrap();
        let t = std::time::Instant::now();
        let runs = 3;
        for _ in 0..runs {
            expand_text_with(&o, 2).unwrap();
        }
        t.elapsed().as_secs_f64() * 1000.0 / runs as f64
    };
    let ms = time(&s);
    let plain = time(&spec(text));
    let border = time(&TextSpec { shadow: None, ..s.clone() });
    let shadow = time(&TextSpec { border: None, ..s.clone() });
    eprintln!(
        "50 letters: plain {plain:.1} ms, border {border:.1} ms, shadow {shadow:.1} ms, both {ms:.1} ms per expansion"
    );
    // The 50 ms budget is for release builds; debug builds are several times slower.
    assert!(ms < 1000.0, "{ms} ms");
}

// ---- LT-19 vertical, LT-14 order ----------------------------------------------------------------

#[test]
fn vertical_text_stacks_centred_letters() {
    let h = 10.0;
    let objs = expand2(TextSpec { vertical: true, ..spec("HIL") });
    let (a, i, w) =
        (bounds_of(&named(&objs, "H")), bounds_of(&named(&objs, "I")), bounds_of(&named(&objs, "L")));
    for b in [a, i, w] {
        assert!(b.center().x.abs() < 1e-6, "centred on the axis: {b:?}");
    }
    let step = VERTICAL_LETTER_STEP * h;
    assert!((a.min.y - 0.0).abs() < 0.05, "left alignment = column top at the origin: {a:?}");
    assert!(
        (i.max.y - a.max.y - step).abs() < 0.05 && (w.max.y - i.max.y - step).abs() < 0.05,
        "{a:?} {i:?} {w:?}"
    );
    // Centre alignment centres the column; the letter spacing is added to the step.
    let objs =
        expand2(TextSpec { vertical: true, align: TextAlign::Center, letter_spacing: 2.0, ..spec("HIL") });
    let all = bounds_of(&objs.iter().collect::<Vec<_>>());
    assert!(all.center().y.abs() < 0.3, "{all:?}");
    let (a2, i2) = (bounds_of(&named(&objs, "H")), bounds_of(&named(&objs, "I")));
    assert!((i2.max.y - a2.max.y - step - 2.0).abs() < 0.05);
    // A second line is the next column to the right.
    let objs = expand2(TextSpec { vertical: true, ..spec("A\nB") });
    let (a3, b3) = (bounds_of(&named(&objs, "A")), bounds_of(&named(&objs, "B")));
    assert!((b3.center().x - a3.center().x - 1.3 * h).abs() < 1e-6);
}

#[test]
fn letter_orders() {
    let auto = expand2(spec("ABCDE"));
    assert_eq!(letters_in_order(&auto), "ABCDE");
    let ltr = expand2(TextSpec { letter_order: LetterOrder::LeftToRight, ..spec("ABCDE") });
    assert_eq!(letters_in_order(&ltr), "ABCDE");
    let co = expand2(TextSpec { letter_order: LetterOrder::CentreOut, ..spec("ABCDE") });
    assert_eq!(letters_in_order(&co), "CBDAE");
    // Inside a letter the route and its hidden travel stay intact.
    let e_auto: Vec<&Object> = auto.iter().filter(|o| o.name.contains("\"E\"")).collect();
    let e_co: Vec<&Object> = co.iter().filter(|o| o.name.contains("\"E\"")).collect();
    assert_eq!(e_auto.len(), e_co.len());
    assert!(e_auto.iter().zip(&e_co).all(|(a, b)| shapes_close(a, b, 1e-9)));
    // Left to right follows positions: a letter moved left of its neighbour is sewn first.
    let moved = expand2(TextSpec {
        letter_order: LetterOrder::LeftToRight,
        glyph_overrides: vec![GlyphOverride {
            index: 2,
            offset: Point::new(-25.0, 0.0),
            ..Default::default()
        }],
        ..spec("ABC")
    });
    assert_eq!(letters_in_order(&moved), "CAB");
    // Vertical text: top to bottom.
    let v = expand2(TextSpec { vertical: true, letter_order: LetterOrder::CentreOut, ..spec("ABC") });
    assert_eq!(letters_in_order(&v), "BAC");
}

// ---- LT-24 outline satin columns -------------------------------------------------------------------

#[cfg(not(target_arch = "wasm32"))]
fn system_family() -> Option<String> {
    let fams = system_font_families();
    ["Arial", "Segoe UI", "DejaVu Sans", "Liberation Sans", "Helvetica", "Noto Sans"]
        .into_iter()
        .find(|f| fams.iter().any(|g| g == f))
        .map(String::from)
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn outline_branched_letters_become_satin_columns() {
    let Some(family) = system_family() else { return };
    let font = FontRef::System { family: family.clone(), bold: false, italic: false };
    for c in ["K", "X", "Y", "A", "T", "E", "H", "k", "x", "y", "t"] {
        let s = TextSpec { font: font.clone(), height_mm: 12.0, ..spec(c) };
        // Older designs keep the whole-glyph fill (D-45).
        let old = expand_v(s.clone(), 2);
        assert!(old.iter().all(|o| !matches!(o.shape, Shape::Column { .. })));
        let new = expand_v(s, OUTLINE_COLUMNS_VERSION);
        let cols = new.iter().filter(|o| matches!(o.shape, Shape::Column { .. })).count();
        // Branched letters become columns; letters whose skeleton is a plain stroke (short
        // cross-bars pruned, e.g. some t / y shapes) keep the closed-path auto satin.
        let plain_satin =
            new.iter().filter(|o| !is_travel(o)).all(|o| matches!(o.stitch, StitchKind::Satin(_)));
        assert!(cols >= 2 || plain_satin, "{family} {c}: {cols} columns");
        if ["K", "X", "A", "T", "E", "H"].contains(&c) {
            assert!(cols >= 2, "{family} {c}: {cols} columns");
        }
        assert!(new.iter().all(|o| !matches!(o.stitch, StitchKind::Fill(_))), "{family} {c}: no fill");
        for o in &new {
            if let Shape::Column { rail_a, rail_b, rungs } = &o.shape {
                assert!(!rail_a.is_empty() && !rail_b.is_empty() && rungs.len() >= 2);
                assert!(matches!(o.stitch, StitchKind::Satin(_)));
            }
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn outline_columns_at_5mm_stay_sewable() {
    let Some(family) = system_family() else { return };
    let font = FontRef::System { family, bold: false, italic: false };
    let objs =
        expand_v(TextSpec { font, height_mm: 5.0, ..spec("Kasnak AXY 2026") }, OUTLINE_COLUMNS_VERSION);
    for o in &objs {
        assert!(!matches!(o.stitch, StitchKind::Fill(_)), "no fills in thin strokes: {}", o.name);
        if let Shape::Column { rungs, .. } = &o.shape {
            let mut w: Vec<f64> = rungs.iter().map(|[a, b]| a.dist(*b)).collect();
            w.sort_by(f64::total_cmp);
            let median = w[w.len() / 2];
            assert!(median >= info::MIN_COLUMN_MM - 0.05, "{}: column {median} mm", o.name);
        }
    }
}

#[test]
fn placeholder_does_not_change_the_expansion() {
    let plain = expand2(spec("Ayşe"));
    let ph = expand2(TextSpec { placeholder: Some("name".into()), ..spec("Ayşe") });
    assert_eq!(plain.len(), ph.len());
    assert!(
        plain
            .iter()
            .zip(&ph)
            .all(|(a, b)| a.name == b.name && a.stitch == b.stitch && shapes_close(a, b, 1e-12))
    );
}

#[test]
fn empty_path_text_with_effects() {
    let s = TextSpec {
        border: Some(TextBorder::default()),
        shadow: Some(TextShadow::default()),
        alternate_threads: vec![1, 2],
        vertical: true,
        ..spec("   ")
    };
    assert!(expand2(s).is_empty());
    let _ = (Path::default(), GlyphStitch::Auto);
}

// ---- letter layout for the per-letter handles (LT-10) -------------------------------------------

#[test]
fn letter_layout_matches_the_expansion() {
    let h = 10.0;
    let plain = letter_layout(&text_object(spec("A BC"))).unwrap();
    assert_eq!(plain.iter().map(|l| l.index).collect::<Vec<_>>(), vec![0, 2, 3], "spaces have no handle");
    let objs = expand2(spec("A BC"));
    for (l, name) in plain.iter().zip(["A", "B", "C"]) {
        assert_eq!(l.angle_deg, 0.0);
        assert!(l.base.y.abs() < 1e-9 && (l.centre.y + h / 2.0).abs() < 1e-9 && l.centre.x == l.base.x);
        // The bounds, moved to the base, are the letter's ink.
        let ink = bounds_of(&named(&objs, name));
        assert!((l.bounds.min.x + l.base.x - ink.min.x).abs() < 1e-6, "{name}");
        assert!((l.bounds.max.y - ink.max.y).abs() < 1e-6 && (l.bounds.height() - ink.height()).abs() < 1e-6);
    }
    // With an override: the centre moves by the offset, the angle turns, the bounds grow.
    let o = GlyphOverride {
        index: 2,
        offset: Point::new(2.0, -3.0),
        rotation_deg: 30.0,
        scale: 2.0,
        ..Default::default()
    };
    let moved = letter_layout(&text_object(TextSpec { glyph_overrides: vec![o], ..spec("A BC") })).unwrap();
    let (p, m) = (&plain[1], &moved[1]);
    assert!((m.centre.x - p.centre.x - 2.0).abs() < 1e-9, "{p:?} {m:?}");
    assert!((m.centre.y - (p.centre.y - h / 2.0) + 3.0).abs() < 1e-9, "pivot at half the scaled cap height");
    assert!((m.angle_deg - 30.0).abs() < 1e-9);
    assert!((m.bounds.height() - 2.0 * h).abs() < 0.05 && m.bounds.max.y.abs() < 0.05, "{m:?}");
    // The base is the scale pivot, rotated about the centre.
    assert!((m.base.dist(m.centre) - h).abs() < 1e-9);
    // On a circle the angle follows the baseline.
    let circle = TextSpec { baseline: Baseline::Circle { radius: 30.0 }, ..spec("ABCDEFGH") };
    let lay = letter_layout(&text_object(circle)).unwrap();
    assert!(lay.windows(2).all(|w| w[1].angle_deg > w[0].angle_deg));
    assert!(lay.iter().all(|l| (l.base.dist(Point::ZERO) - 30.0).abs() < 1e-6));
}
