//! D-64 (K4/K5 benchmark): joined running-stitch lettering, hollow-outline lettering
//! (`GlyphStitch::Outline`) and the glyph memo. End to end with `kasnak-stitch` + `kasnak-plan`
//! like the engine (`review_tests::plan_like_engine`).

use super::*;
use crate::review_tests::{lettering_metrics, plan_like_engine, stitch_length_stats};
use kasnak_core::{FontRef, GlyphStitch, Point};

const B_TEXT: &str = "HAPPY HALLOWEEN";
const B_LETTERS: f64 = 14.0;

fn b_spec(font: FontRef, gs: GlyphStitch) -> TextSpec {
    TextSpec { text: B_TEXT.into(), font, height_mm: 14.0, glyph_stitch: gs, ..TextSpec::default() }
}

fn test_fonts() -> Vec<FontRef> {
    let mut f: Vec<FontRef> = ["kasnak-sans", "kasnak-serif", "kasnak-script", "kasnak-condensed"]
        .iter()
        .map(|n| FontRef::Builtin { name: (*n).into() })
        .collect();
    #[cfg(not(target_arch = "wasm32"))]
    if system_font_families().iter().any(|g| g == "Arial") {
        f.push(FontRef::System { family: "Arial".into(), bold: false, italic: false });
    }
    f
}

fn is_travel(o: &Object) -> bool {
    o.name.ends_with(TRAVEL_SUFFIX)
}

fn points(o: &Object) -> Vec<Point> {
    match &o.shape {
        Shape::Path { path } => path.subpaths.iter().flat_map(|s| s.nodes.iter().map(|n| n.p)).collect(),
        _ => Vec::new(),
    }
}

#[test]
fn run_lettering_v4_needs_few_connectors() {
    for font in test_fonts() {
        let (_, old) = plan_like_engine(&b_spec(font.clone(), GlyphStitch::Run), 3);
        let (_, new) = plan_like_engine(&b_spec(font.clone(), GlyphStitch::Run), 4);
        let (c_old, ..) = lettering_metrics(&old);
        let (c_new, ..) = lettering_metrics(&new);
        assert!(c_old as f64 / B_LETTERS > 0.9, "{font:?}: v3 cut every gap ({c_old})");
        assert!(c_new as f64 / B_LETTERS <= 0.55, "{font:?}: {c_new} connectors for 14 letters");
    }
}

/// Every travel needle point lies on the letters' own lines or on the baseline band.
fn assert_travel_hidden_or_on_baseline(objects: &[Object], h: f64) {
    let letters: Vec<Vec<Point>> = objects
        .iter()
        .filter(|o| !is_travel(o))
        .flat_map(|o| match &o.shape {
            Shape::Path { path } => path
                .flatten(0.01)
                .into_iter()
                .map(|mut pl| {
                    if pl.closed && !pl.points.is_empty() {
                        pl.points.push(pl.points[0]);
                    }
                    pl.points
                })
                .collect(),
            _ => Vec::new(),
        })
        .filter(|p: &Vec<Point>| p.len() >= 2)
        .collect();
    let on_letter = |p: Point| {
        letters
            .iter()
            .any(|l| l.windows(2).any(|w| kasnak_geom::polyline::dist_point_segment(p, w[0], w[1]) < 0.05))
    };
    let band = (crate::join::BASELINE_BAND * h).max(0.6);
    for o in objects.iter().filter(|o| is_travel(o) && matches!(o.stitch, StitchKind::Manual)) {
        for p in points(o) {
            assert!(on_letter(p) || p.y >= -band - 1e-6, "{}: travel point {p:?} is on bare fabric", o.name);
        }
    }
}

#[test]
fn joins_run_along_the_letters_and_the_baseline() {
    for font in test_fonts() {
        for gs in [GlyphStitch::Run, GlyphStitch::Outline] {
            let s = TextSpec { align: kasnak_core::TextAlign::Left, ..b_spec(font.clone(), gs) };
            let objects =
                expand_text_with(&Object::new(Shape::Text(s), StitchKind::default(), 0), 4).unwrap();
            assert_travel_hidden_or_on_baseline(&objects, 14.0);
        }
    }
}

#[test]
fn hollow_outline_lettering() {
    for font in test_fonts() {
        let spec = b_spec(font.clone(), GlyphStitch::Outline);
        let (objects, pattern) = plan_like_engine(&spec, 4);
        let step = crate::hollow::outline_stitch_mm(14.0);
        let letters: Vec<&Object> = objects.iter().filter(|o| !is_travel(o)).collect();
        assert!(letters.len() >= 14, "{font:?}");
        for o in &letters {
            assert!(matches!(o.stitch, StitchKind::Manual), "{font:?} {}", o.name);
            let pts = points(o);
            // Closed: a piece ends where it starts; no stitch longer than the outline step
            // (bridges and corners are split to it).
            assert!(pts[0].dist(pts[pts.len() - 1]) < 1e-9, "{font:?} {} is not closed", o.name);
            assert!(
                pts.windows(2).all(|w| w[0].dist(w[1]) <= crate::hollow::MAX_STITCH_FACTOR * step + 1e-6),
                "{font:?} {}",
                o.name
            );
        }
        let (connectors, _, _, reuse) = lettering_metrics(&pattern);
        // Stitches near the nominal length (reference B: median 1.53, p10 0.92 mm).
        let (median, p10, _) = stitch_length_stats(&pattern);
        // (Serif ends 0.88 mm tall at 14 mm keep the serif font's p10 at 0.90: guard with 0.85.)
        assert!(median >= 1.35 && p10 >= 0.85, "{font:?}: median {median:.2}, p10 {p10:.2}");
        assert!(connectors as f64 / B_LETTERS <= 0.55, "{font:?}: {connectors} connectors");
        assert!(reuse >= 0.45, "{font:?}: both passes share the holes ({reuse})");
    }
    // Any version: the style is new (no gate).
    let spec = b_spec(FontRef::Builtin { name: "kasnak-sans".into() }, GlyphStitch::Outline);
    let o = Object::new(Shape::Text(spec), StitchKind::default(), 0);
    assert_eq!(expand_text_with(&o, 1).unwrap().len(), expand_text_with(&o, 4).unwrap().len());
}

#[cfg(not(feature = "external-fonts"))] // needs the compiled-in fonts
#[test]
fn glyph_memo_is_pure_and_fast() {
    let spec = TextSpec {
        text: "KASNAK EMBROIDERY 2026".into(),
        font: FontRef::Builtin { name: "kasnak-slab".into() },
        // A size no other test uses, so the first expansion misses the memo.
        height_mm: 10.37,
        ..TextSpec::default()
    };
    let o = Object::new(Shape::Text(spec), StitchKind::default(), 0);
    let t = std::time::Instant::now();
    let first = expand_text_with(&o, 2).unwrap();
    let cold = t.elapsed();
    let t = std::time::Instant::now();
    let again = expand_text_with(&o, 2).unwrap();
    let warm = t.elapsed();
    assert_eq!(first.len(), again.len());
    for (a, b) in first.iter().zip(&again) {
        assert_eq!((&a.shape, &a.stitch, &a.underlay, &a.name), (&b.shape, &b.stitch, &b.underlay, &b.name));
    }
    assert!(warm * 3 < cold.max(std::time::Duration::from_millis(3)), "memo hit {warm:?} vs {cold:?}");
}
