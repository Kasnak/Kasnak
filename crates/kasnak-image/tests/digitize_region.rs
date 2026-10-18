//! Click-to-digitize (`digitize_region`) on synthetic images.

mod support;

use kasnak_core::{Object, Path, Rect, Shape, StitchKind};
use kasnak_image::{AutoDigitizeOptions, digitize_region};
use support::*;

fn bounds(objects: &[Object]) -> Rect {
    objects.iter().fold(Rect::EMPTY, |r, o| match &o.shape {
        Shape::Path { path } => r.union(&path.bounds()),
        Shape::Column { rail_a, rail_b, .. } => r.union(&rail_a.bounds()).union(&rail_b.bounds()),
        _ => r,
    })
}

fn path_of(o: &Object) -> &Path {
    match &o.shape {
        Shape::Path { path } => path,
        other => panic!("expected a path, got {other:?}"),
    }
}

fn opts() -> AutoDigitizeOptions {
    AutoDigitizeOptions::default()
}

#[test]
fn click_selects_one_region_in_image_pixel_space() {
    // Red ring (centre 150,120; radii 30..110 px, 8 mm wide: a fill) and a blue square.
    let mut c = Canvas::new(400, 300, WHITE);
    c.fill(&ring(150.0, 120.0, 30.0, 110.0), RED);
    c.fill(&rect(300.0, 50.0, 380.0, 130.0), BLUE);
    let (objects, threads) = digitize_region(&c.png(), (150, 30), 0.1, &opts(), 12.0).unwrap();
    assert_eq!(threads.len(), 1);
    let col = threads[0].color;
    assert!((col.r as i32 - 220).abs() < 10 && col.g < 50 && col.b < 50, "{col:?}");
    assert_eq!(objects.len(), 1, "{objects:#?}");
    assert!(matches!(objects[0].stitch, StitchKind::Fill(_)));
    let p = path_of(&objects[0]);
    assert_eq!(p.subpaths.len(), 2, "the ring's hole is kept");
    // Image pixel space × 0.1 mm, top-left at the origin: x 40..260 px -> 4..26 mm.
    let b = bounds(&objects);
    assert!((b.min.x - 4.0).abs() < 0.15 && (b.max.x - 26.0).abs() < 0.15, "{b:?}");
    assert!((b.min.y - 1.0).abs() < 0.15 && (b.max.y - 23.0).abs() < 0.15, "{b:?}");
    // Area with the anti-aliased edge included: π (11² − 3²).
    let area: f64 = p.flatten(0.01).iter().map(|pl| pl.signed_area()).sum();
    let expected = std::f64::consts::PI * (121.0 - 9.0);
    assert!((area - expected).abs() / expected < 0.03, "area {area} vs {expected}");
}

#[test]
fn tolerance_decides_how_far_the_selection_reaches() {
    // Two touching rectangles in similar reds (ΔE ≈ 15) on white.
    let mut c = Canvas::new(300, 200, WHITE);
    c.fill(&rect(20.0, 20.0, 150.0, 180.0), [220, 30, 30, 255]);
    c.fill(&rect(150.0, 20.0, 280.0, 180.0), [185, 20, 25, 255]);
    let bytes = c.png();
    let (narrow, _) = digitize_region(&bytes, (60, 100), 0.2, &opts(), 8.0).unwrap();
    let (wide, _) = digitize_region(&bytes, (60, 100), 0.2, &opts(), 40.0).unwrap();
    let (bn, bw) = (bounds(&narrow), bounds(&wide));
    assert!((bn.max.x - 30.0).abs() < 0.3, "narrow stops at the colour edge: {bn:?}");
    assert!((bw.max.x - 56.0).abs() < 0.3, "wide takes both: {bw:?}");
    // Non-positive tolerance means the default (12): like the narrow one here.
    let (def, _) = digitize_region(&bytes, (60, 100), 0.2, &opts(), 0.0).unwrap();
    assert!((bounds(&def).max.x - 30.0).abs() < 0.3);
}

#[test]
fn clicked_line_art_becomes_satin_columns() {
    // A black ring with two horns, clicked on the ring.
    let mut c = Canvas::new(500, 500, WHITE);
    c.fill(&ring(250.0, 290.0, 160.0, 172.0), BLACK);
    c.fill(&stroke(200.0, 130.0, 170.0, 30.0, 8.0), BLACK);
    c.fill(&stroke(300.0, 130.0, 330.0, 30.0, 8.0), BLACK);
    let (objects, threads) = digitize_region(&c.png(), (250, 455), 0.15, &opts(), 12.0).unwrap();
    assert_eq!(threads.len(), 1);
    let cols = objects.iter().filter(|o| matches!(o.shape, Shape::Column { .. })).count();
    assert!(cols >= 3, "ring and horns as satin columns: {cols} of {}", objects.len());
    let b = bounds(&objects);
    assert!((b.max.y - 462.0 * 0.15).abs() < 0.3, "{b:?}");
}

#[test]
fn bad_clicks_and_arguments_are_errors() {
    let mut c = Canvas::new(100, 100, CLEAR);
    c.fill(&circle(50.0, 50.0, 30.0), GREEN);
    let bytes = c.png();
    assert!(digitize_region(&bytes, (50, 50), 0.1, &opts(), 12.0).is_ok());
    assert!(digitize_region(&bytes, (500, 50), 0.1, &opts(), 12.0).is_err(), "outside the image");
    assert!(digitize_region(&bytes, (2, 2), 0.1, &opts(), 12.0).is_err(), "transparent pixel");
    for mm in [0.0, -1.0, f64::NAN] {
        assert!(digitize_region(&bytes, (50, 50), mm, &opts(), 12.0).is_err(), "mm_per_px {mm}");
    }
    assert!(digitize_region(b"not an image", (0, 0), 0.1, &opts(), 12.0).is_err());
}

#[test]
fn clicked_region_gets_a_contour_when_asked() {
    // Red disc r = 100 px at 0.1 mm/px: contour ≈ 2π · 10 mm ≈ 62.8 mm in the contour thread.
    let mut c = Canvas::new(300, 300, WHITE);
    c.fill(&circle(150.0, 150.0, 100.0), RED);
    let o = AutoDigitizeOptions { outlines: true, ..opts() };
    let (objects, threads) = digitize_region(&c.png(), (150, 150), 0.1, &o, 12.0).unwrap();
    assert_eq!(threads.len(), 2, "{threads:?}");
    let last = objects.last().unwrap();
    assert!(last.name.ends_with("contour"), "{objects:#?}");
    assert_eq!(threads[last.thread].color, kasnak_core::Rgb::new(0x1b, 0x1b, 0x1b));
    let len: f64 = objects
        .iter()
        .filter(|o| o.name.ends_with("contour"))
        .map(|o| path_of(o).flatten(0.02).iter().map(|p| p.length()).sum::<f64>())
        .sum();
    assert!((len - 62.8).abs() < 3.0, "{len}");
}
