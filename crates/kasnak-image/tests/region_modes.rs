//! Click-to-digitize modes (IN-20) and thread-chart matching of a clicked region (AD-05).

mod support;

use kasnak_core::{Object, Path, Point, Shape, StitchKind};
use kasnak_image::{AutoDigitizeOptions, RegionMode, digitize_region};
use support::*;

fn mode(m: RegionMode) -> AutoDigitizeOptions {
    AutoDigitizeOptions { region_mode: m, ..AutoDigitizeOptions::default() }
}

fn path_of(o: &Object) -> &Path {
    match &o.shape {
        Shape::Path { path } => path,
        other => panic!("expected a path, got {other:?}"),
    }
}

/// Flattened points of every sub-path of a path object.
fn flat(o: &Object) -> Vec<Vec<Point>> {
    path_of(o).flatten(0.01).into_iter().map(|p| p.points).collect()
}

/// Sum of absolute turning angles (degrees) along a polyline (closed: including the wrap).
fn total_turn(pts: &[Point], closed: bool) -> f64 {
    let n = pts.len();
    let mut sum = 0.0;
    let range = if closed { 0..n } else { 1..n.saturating_sub(1) };
    for i in range {
        let a = pts[(i + n - 1) % n];
        let b = pts[i];
        let c = pts[(i + 1) % n];
        let (u, v) = ((b.x - a.x, b.y - a.y), (c.x - b.x, c.y - b.y));
        if u.0.hypot(u.1) < 1e-9 || v.0.hypot(v.1) < 1e-9 {
            continue;
        }
        sum += (u.0 * v.1 - u.1 * v.0).atan2(u.0 * v.0 + u.1 * v.1).abs();
    }
    sum.to_degrees()
}

/// Distance from `p` to segment `a`–`b`.
fn seg_dist(p: Point, a: Point, b: Point) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let t = (((p.x - a.x) * dx + (p.y - a.y) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
    (p.x - a.x - dx * t).hypot(p.y - a.y - dy * t)
}

fn run_params(o: &Object) -> (f64, u8) {
    match &o.stitch {
        StitchKind::Run(r) => (r.length, r.repeats),
        other => panic!("expected a run, got {other:?}"),
    }
}

#[test]
fn fill_mode_is_the_default_and_unchanged() {
    let o: AutoDigitizeOptions = serde_json::from_str("{}").unwrap();
    assert_eq!(o.region_mode, RegionMode::Fill);
    let mut c = Canvas::new(300, 300, WHITE);
    c.fill(&circle(150.0, 150.0, 100.0), RED);
    let bytes = c.png();
    let (a, _) = digitize_region(&bytes, (150, 150), 0.1, &AutoDigitizeOptions::default(), 12.0).unwrap();
    let (b, _) = digitize_region(&bytes, (150, 150), 0.1, &mode(RegionMode::Fill), 12.0).unwrap();
    assert_eq!(a.len(), b.len());
    assert_eq!(path_of(&a[0]), path_of(&b[0]));
    assert!(matches!(a[0].stitch, StitchKind::Fill(_)));
}

#[test]
fn outline_run_follows_the_region_edge_smoothly() {
    // Red disc r = 100 px at 0.1 mm/px: the outline is a 10 mm circle around (15, 15) mm.
    let mut c = Canvas::new(300, 300, WHITE);
    c.fill(&circle(150.0, 150.0, 100.0), RED);
    let (objects, threads) =
        digitize_region(&c.png(), (150, 150), 0.1, &mode(RegionMode::OutlineRun), 12.0).unwrap();
    assert_eq!((objects.len(), threads.len()), (1, 1), "{objects:#?}");
    let (len, repeats) = run_params(&objects[0]);
    assert_eq!(repeats, 1);
    assert!((1.0..=2.5).contains(&len), "run length {len}");
    let rings = flat(&objects[0]);
    assert_eq!(rings.len(), 1);
    let centre = Point::new(15.0, 15.0);
    let err = rings[0].iter().map(|p| (p.dist(centre) - 10.0).abs()).fold(0.0, f64::max);
    // Within the path tolerance of the default detail (Douglas–Peucker 0.115 mm).
    assert!(err < 0.1, "max radial error {err} mm");
    // No jitter: the outline turns once around (360°) and nowhere back and forth.
    let turn = total_turn(&rings[0], true);
    eprintln!("outline run of a 10 mm circle: max radial error {err:.3} mm, total turning {turn:.1}°");
    assert!((turn - 360.0).abs() < 10.0, "total turning {turn}°");
}

#[test]
fn outline_run_keeps_holes_and_corners() {
    // Blue square ring: outer 40..260, inner 100..200 px.
    let mut c = Canvas::new(300, 300, WHITE);
    c.fill(&rect(40.0, 40.0, 260.0, 260.0), BLUE);
    c.fill(&rect(100.0, 100.0, 200.0, 200.0), WHITE);
    let (objects, _) = digitize_region(&c.png(), (60, 60), 0.1, &mode(RegionMode::OutlineRun), 12.0).unwrap();
    assert_eq!(objects.len(), 1);
    let p = path_of(&objects[0]);
    assert_eq!(p.subpaths.len(), 2, "outer edge and hole");
    // Corners stay sharp: every flattened point is within 0.06 mm of the square's edges.
    let rings = flat(&objects[0]);
    // Distance from q to the boundary of the square [lo, hi]².
    let on_square = |q: Point, lo: f64, hi: f64| {
        if (lo..=hi).contains(&q.x) && (lo..=hi).contains(&q.y) {
            (q.x - lo).min(hi - q.x).min(q.y - lo).min(hi - q.y)
        } else {
            let ox = (lo - q.x).max(q.x - hi).max(0.0);
            let oy = (lo - q.y).max(q.y - hi).max(0.0);
            ox.hypot(oy)
        }
    };
    for (ring, (lo, hi)) in rings.iter().zip([(4.0, 26.0), (10.0, 20.0)]) {
        let err = ring.iter().map(|&q| on_square(q, lo, hi)).fold(0.0, f64::max);
        eprintln!("outline run of a square {lo}..{hi} mm: max error {err:.3} mm");
        assert!(err < 0.06, "ring {lo}..{hi}: max error {err} mm");
    }
}

#[test]
fn centre_run_is_a_smooth_line_on_the_stroke_centre() {
    // A 3 mm wide stroke at about 27° (0.1 mm/px), 45 mm long.
    let (a, b) = ((40.0, 60.0), (440.0, 260.0));
    let mut c = Canvas::new(480, 320, WHITE);
    c.fill(&stroke(a.0, a.1, b.0, b.1, 15.0), BLACK);
    let (objects, threads) =
        digitize_region(&c.png(), (240, 160), 0.1, &mode(RegionMode::CentreRun), 12.0).unwrap();
    assert_eq!((objects.len(), threads.len()), (1, 1), "{objects:#?}");
    let (_, repeats) = run_params(&objects[0]);
    assert_eq!(repeats, 3, "a 3 mm stroke gets a bean run");
    let line = &flat(&objects[0])[0];
    let (pa, pb) = (Point::new(a.0 * 0.1, a.1 * 0.1), Point::new(b.0 * 0.1, b.1 * 0.1));
    let err = line.iter().map(|&p| seg_dist(p, pa, pb)).fold(0.0, f64::max);
    assert!(err < 0.1, "max distance from the true centre line {err} mm");
    // Straight: no staircase from the pixel skeleton.
    let turn = total_turn(line, false);
    assert!(turn < 3.0, "total turning {turn}°");
    let nodes = path_of(&objects[0]).subpaths[0].nodes.len();
    eprintln!("centre run of a 3 mm stroke: max error {err:.3} mm, turning {turn:.2}°, {nodes} nodes");
    assert!(nodes <= 4, "{nodes} nodes for a straight line");
    // It covers the stroke from end to end (minus about half the width at each round cap).
    let len: f64 = line.windows(2).map(|w| w[0].dist(w[1])).sum();
    assert!(len > 40.0 && len < 46.0, "length {len}");
}

#[test]
fn centre_run_of_a_ring_is_round() {
    // Ring 2 mm wide around radius 11 mm.
    let mut c = Canvas::new(300, 300, WHITE);
    c.fill(&ring(150.0, 150.0, 100.0, 120.0), GREEN);
    let (objects, _) = digitize_region(&c.png(), (150, 40), 0.1, &mode(RegionMode::CentreRun), 12.0).unwrap();
    assert_eq!(objects.len(), 1, "{objects:#?}");
    let line = &flat(&objects[0])[0];
    let centre = Point::new(15.0, 15.0);
    let err = line.iter().map(|p| (p.dist(centre) - 11.0).abs()).fold(0.0, f64::max);
    assert!(err < 0.12, "max radial error {err} mm");
    assert!(path_of(&objects[0]).subpaths[0].closed, "a ring gives a closed run");
    let turn = total_turn(line, true);
    eprintln!("centre run of a 2 mm ring (r 11 mm): max radial error {err:.3} mm, total turning {turn:.1}°");
    assert!((turn - 360.0).abs() < 10.0, "total turning {turn}°");
}

#[test]
fn centre_run_of_a_hairline_is_a_single_run_and_of_a_blob_an_error() {
    let mut c = Canvas::new(400, 300, WHITE);
    c.fill(&polyline_stroke(vec![(40.0, 80.0), (200.0, 120.0), (360.0, 60.0)], 2.0), BLACK);
    c.fill(&circle(200.0, 220.0, 50.0), RED);
    let bytes = c.png();
    let (objects, _) = digitize_region(&bytes, (200, 120), 0.1, &mode(RegionMode::CentreRun), 12.0).unwrap();
    assert_eq!(objects.len(), 1);
    assert_eq!(run_params(&objects[0]).1, 1, "a 0.4 mm line is a single run");
    let e = digitize_region(&bytes, (200, 220), 0.1, &mode(RegionMode::CentreRun), 12.0).unwrap_err();
    assert!(e.to_string().contains("centre line"), "{e}");
}

#[test]
fn satin_mode_turns_a_stroke_into_columns_of_its_width() {
    // A curved 3 mm stroke.
    let pts: Vec<(f64, f64)> = (0..=40)
        .map(|i| {
            let t = i as f64 / 40.0;
            (60.0 + 380.0 * t, 200.0 - 120.0 * (std::f64::consts::PI * t).sin())
        })
        .collect();
    let mut c = Canvas::new(500, 300, WHITE);
    c.fill(&polyline_stroke(pts, 15.0), NAVY);
    let (objects, threads) =
        digitize_region(&c.png(), (250, 80), 0.1, &mode(RegionMode::Satin), 12.0).unwrap();
    assert_eq!(threads.len(), 1);
    let cols: Vec<&Object> = objects.iter().filter(|o| matches!(o.shape, Shape::Column { .. })).collect();
    assert!(!cols.is_empty(), "{objects:#?}");
    assert!(objects.iter().all(|o| matches!(o.stitch, StitchKind::Satin(_)) || o.name.ends_with("fill")));
    for o in &cols {
        let StitchKind::Satin(s) = &o.stitch else { unreachable!() };
        assert!((s.width - 3.0).abs() <= 0.4, "column width {}", s.width);
    }
}

#[test]
fn satin_mode_makes_thin_lines_satin_lines_and_refuses_wide_areas() {
    let mut c = Canvas::new(500, 400, WHITE);
    // 0.6 mm line and a 25 mm disc (0.1 mm/px).
    c.fill(&polyline_stroke(vec![(40.0, 60.0), (250.0, 90.0), (460.0, 50.0)], 3.0), BLACK);
    c.fill(&circle(250.0, 260.0, 125.0), RED);
    let bytes = c.png();
    let (objects, _) = digitize_region(&bytes, (250, 89), 0.1, &mode(RegionMode::Satin), 12.0).unwrap();
    assert!(!objects.is_empty());
    for o in &objects {
        let StitchKind::Satin(s) = &o.stitch else { panic!("{o:#?}") };
        assert!(s.centre_line && s.width >= 0.8 && s.width <= 1.0, "{s:?}");
    }
    let e = digitize_region(&bytes, (250, 260), 0.1, &mode(RegionMode::Satin), 12.0).unwrap_err();
    assert!(e.to_string().contains("too wide for satin"), "{e}");
}

#[test]
fn satin_mode_on_a_small_dot_gives_a_closed_satin() {
    // A 5 mm dot: satin width, not a stroke.
    let mut c = Canvas::new(200, 200, WHITE);
    c.fill(&circle(100.0, 100.0, 25.0), ORANGE);
    let (objects, _) = digitize_region(&c.png(), (100, 100), 0.1, &mode(RegionMode::Satin), 12.0).unwrap();
    assert!(!objects.is_empty());
    assert!(objects.iter().all(|o| matches!(o.stitch, StitchKind::Satin(_))), "{objects:#?}");
}

#[test]
fn clicked_region_matches_a_thread_chart() {
    let mut c = Canvas::new(300, 300, WHITE);
    c.fill(&circle(150.0, 150.0, 100.0), RED);
    let o = AutoDigitizeOptions {
        thread_chart: Some("brother-pec".into()),
        outlines: true,
        ..Default::default()
    };
    let (_, threads) = digitize_region(&c.png(), (150, 150), 0.1, &o, 12.0).unwrap();
    assert_eq!(threads.len(), 2, "{threads:?}");
    let pec = kasnak_threads::pec_palette();
    for t in &threads {
        assert!(pec.contains(t), "{t:?} is a PEC thread");
        assert_eq!(t.brand.as_deref(), Some(kasnak_threads::PEC_BRAND));
    }
    assert_eq!(threads[0].name, "Red");
    let bad = AutoDigitizeOptions { thread_chart: Some("nope".into()), ..Default::default() };
    assert!(digitize_region(&c.png(), (150, 150), 0.1, &bad, 12.0).is_err());
}
