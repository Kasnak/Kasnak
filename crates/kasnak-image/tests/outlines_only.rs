//! Trace to vector outlines only (AD-06): the same region shapes as guide objects.

mod support;

use kasnak_core::{Object, Path, Point, Shape, StitchKind};
use kasnak_image::{AutoDigitizeOptions, auto_digitize};
use support::*;

fn outlines(width_mm: f64) -> AutoDigitizeOptions {
    AutoDigitizeOptions { width_mm, outlines_only: true, ..AutoDigitizeOptions::default() }
}

fn path_of(o: &Object) -> &Path {
    match &o.shape {
        Shape::Path { path } => path,
        other => panic!("expected a path, got {other:?}"),
    }
}

#[test]
fn option_defaults_to_off() {
    let o: AutoDigitizeOptions = serde_json::from_str("{}").unwrap();
    assert!(!o.outlines_only);
    let on: AutoDigitizeOptions = serde_json::from_str(r#"{"outlines_only":true}"#).unwrap();
    assert!(on.outlines_only);
    let v = serde_json::to_value(AutoDigitizeOptions::default()).unwrap();
    assert_eq!(v["outlines_only"], serde_json::json!(false), "same name as in types.ts");
}

#[test]
fn every_region_becomes_a_guide_outline_in_its_color() {
    let bytes = complex_logo(600).png();
    let (stitched, stitched_threads) = auto_digitize(&bytes, &AutoDigitizeOptions::default()).unwrap();
    let (objects, threads) = auto_digitize(&bytes, &outlines(80.0)).unwrap();
    assert!(objects.iter().all(|o| o.guide), "guides only, never stitched");
    assert!(stitched.iter().all(|o| !o.guide), "default output has no guides");
    // The same colors as the stitched digitization.
    let mut a: Vec<_> = threads.iter().map(|t| t.color).collect();
    let mut b: Vec<_> = stitched_threads.iter().map(|t| t.color).collect();
    a.sort_by_key(|c| (c.r, c.g, c.b));
    b.sort_by_key(|c| (c.r, c.g, c.b));
    assert_eq!(a, b);
    for o in &objects {
        assert!(o.name.ends_with("outline") || o.name.ends_with("line"), "{}", o.name);
        let p = path_of(o);
        if matches!(o.stitch, StitchKind::Fill(_)) {
            assert!(p.subpaths.iter().all(|s| s.closed), "{}: closed outlines", o.name);
        }
    }
    // Same overall size and place as the stitched design.
    let bounds = |objs: &[Object]| {
        objs.iter().fold(kasnak_core::Rect::EMPTY, |r, o| match &o.shape {
            Shape::Path { path } => r.union(&path.bounds()),
            Shape::Column { rail_a, rail_b, .. } => r.union(&rail_a.bounds()).union(&rail_b.bounds()),
            _ => r,
        })
    };
    let (bo, bs) = (bounds(&objects), bounds(&stitched));
    assert!((bo.width() - 80.0).abs() < 0.5, "{bo:?}");
    assert!((bo.center().x - bs.center().x).abs() < 0.5 && (bo.center().y - bs.center().y).abs() < 0.5);
}

#[test]
fn outlines_are_smooth_and_follow_the_edge() {
    // Red disc r = 150 px on white, 60 mm wide: the outline is a 30 mm circle at the origin.
    let mut c = Canvas::new(400, 400, WHITE);
    c.fill(&circle(200.0, 200.0, 150.0), RED);
    let (objects, threads) = auto_digitize(&c.png(), &outlines(60.0)).unwrap();
    assert_eq!((objects.len(), threads.len()), (1, 1), "{objects:#?}");
    let p = path_of(&objects[0]);
    assert_eq!(p.subpaths.len(), 1);
    let pts: Vec<Point> = p.flatten(0.01).into_iter().flat_map(|pl| pl.points).collect();
    let err = pts.iter().map(|q| (q.length() - 30.0).abs()).fold(0.0, f64::max);
    assert!(err < 0.1, "max deviation from the circle {err} mm");
    // No staircase: few Bezier nodes and no back-and-forth turning.
    // About one node per 3 mm of a 188 mm circle (0.1 mm tolerance), not one per pixel.
    assert!(p.subpaths[0].nodes.len() <= 70, "{} nodes", p.subpaths[0].nodes.len());
    let n = pts.len();
    let turn: f64 = (0..n)
        .map(|i| {
            let (a, b, c) = (pts[(i + n - 1) % n], pts[i], pts[(i + 1) % n]);
            let (u, v) = ((b.x - a.x, b.y - a.y), (c.x - b.x, c.y - b.y));
            (u.0 * v.1 - u.1 * v.0).atan2(u.0 * v.0 + u.1 * v.1).abs()
        })
        .sum::<f64>()
        .to_degrees();
    assert!((turn - 360.0).abs() < 5.0, "total turning {turn}°");
}

#[test]
fn touching_regions_share_their_edge_and_holes_are_kept() {
    // Blue square with a hole, a red square touching it on the right.
    let mut c = Canvas::new(500, 300, WHITE);
    c.fill(&rect(40.0, 40.0, 250.0, 260.0), BLUE);
    c.fill(&rect(110.0, 110.0, 180.0, 190.0), WHITE);
    c.fill(&rect(250.0, 40.0, 460.0, 260.0), RED);
    let (objects, threads) = auto_digitize(&c.png(), &outlines(42.0)).unwrap();
    assert_eq!((objects.len(), threads.len()), (2, 2), "{objects:#?}");
    let blue =
        objects.iter().find(|o| path_of(o).subpaths.len() == 2).expect("the blue square keeps its hole");
    let red = objects.iter().find(|o| path_of(o).subpaths.len() == 1).unwrap();
    // 0.1 mm per px: the shared edge is at x = 250 px for both.
    let (bb, br) = (path_of(blue).bounds(), path_of(red).bounds());
    assert!((bb.max.x - br.min.x).abs() < 0.1, "{bb:?} {br:?}");
}

#[test]
fn line_art_becomes_guide_centre_lines() {
    let bytes =
        std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/samples/images/cartoon_face.png"))
            .unwrap();
    let (objects, _) = auto_digitize(&bytes, &outlines(80.0)).unwrap();
    assert!(objects.iter().all(|o| o.guide));
    assert!(objects.iter().any(|o| matches!(o.stitch, StitchKind::Fill(_))), "region outlines");
    // No satin columns: every guide is a plain path.
    assert!(objects.iter().all(|o| matches!(o.shape, Shape::Path { .. })));
}
