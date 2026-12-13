//! End-to-end tests of `auto_digitize` / `analyze_image` on synthetic images drawn in code.

mod support;

use kasnak_core::{Error, Object, Path, Rect, Rgb, Shape, StitchKind, Thread};
use kasnak_image::{AutoDigitizeOptions, analyze_image, auto_digitize};
use support::*;

fn opts(width_mm: f64) -> AutoDigitizeOptions {
    AutoDigitizeOptions { width_mm, ..AutoDigitizeOptions::default() }
}

fn digitize(bytes: &[u8], o: &AutoDigitizeOptions) -> (Vec<Object>, Vec<Thread>) {
    auto_digitize(bytes, o).expect("auto_digitize")
}

fn path_of(o: &Object) -> &Path {
    match &o.shape {
        Shape::Path { path } => path,
        other => panic!("expected a path, got {other:?}"),
    }
}

fn is_column(o: &Object) -> bool {
    matches!(o.shape, Shape::Column { .. })
}

fn bounds(objects: &[Object]) -> Rect {
    // Satin centre lines (open, or closed with `centre_line`): the column extends half its
    // width around the path. Columns: both rails.
    objects.iter().fold(Rect::EMPTY, |r, o| {
        if let Shape::Column { rail_a, rail_b, .. } = &o.shape {
            return r.union(&rail_a.bounds()).union(&rail_b.bounds());
        }
        let b = path_of(o).bounds();
        match &o.stitch {
            StitchKind::Satin(s) if s.centre_line || !path_of(o).is_closed() => {
                r.union(&b.inflate(s.width / 2.0))
            }
            _ => r.union(&b),
        }
    })
}

/// Signed areas of the flattened subpaths (positive = clockwise on screen).
fn subpath_areas(p: &Path) -> Vec<f64> {
    p.flatten(0.01).iter().map(|pl| pl.signed_area()).collect()
}

fn open_length(p: &Path) -> f64 {
    p.flatten(0.01).iter().map(|pl| pl.length()).sum()
}

fn color_close(a: Rgb, b: [u8; 4], tol: i32) -> bool {
    (a.r as i32 - b[0] as i32).abs() <= tol
        && (a.g as i32 - b[1] as i32).abs() <= tol
        && (a.b as i32 - b[2] as i32).abs() <= tol
}

fn is_fill(o: &Object) -> bool {
    matches!(o.stitch, StitchKind::Fill(_))
}

fn check_invariants(objects: &[Object], threads: &[Thread]) {
    assert!(!objects.is_empty());
    for o in objects {
        assert!(o.thread < threads.len(), "thread index out of range");
        if let Shape::Column { rail_a, rail_b, rungs } = &o.shape {
            assert!(matches!(o.stitch, StitchKind::Satin(_)), "columns are satin");
            for rail in [rail_a, rail_b] {
                assert_eq!(rail.subpaths.len(), 1, "one subpath per rail");
                assert!(rail.subpaths[0].nodes.len() >= 2);
                assert!(rail.subpaths[0].nodes.iter().all(|n| n.p.is_finite()));
            }
            assert_eq!(
                rail_a.subpaths[0].closed, rail_b.subpaths[0].closed,
                "rails both open or both closed"
            );
            assert!(rungs.iter().all(|r| r[0].is_finite() && r[1].is_finite()));
            continue;
        }
        let p = path_of(o);
        assert!(!p.is_empty());
        for sp in &p.subpaths {
            for n in &sp.nodes {
                assert!(n.p.is_finite());
            }
        }
        match o.stitch {
            StitchKind::Satin(ref s) if s.centre_line || p.subpaths.iter().all(|s| !s.closed) => {
                assert_eq!(p.subpaths.len(), 1, "a satin centre line is one subpath");
                assert!(s.centre_line, "satin lines are marked centre_line");
            }
            StitchKind::Fill(_) | StitchKind::Satin(_) => {
                assert!(p.is_closed(), "fill/satin paths are closed");
                let areas = subpath_areas(p);
                assert!(areas[0] > 0.0, "outer ring first and clockwise: {areas:?}");
            }
            StitchKind::Run(_) => {}
            ref other => panic!("unexpected stitch kind {other:?}"),
        }
    }
    // Every thread is used.
    for t in 0..threads.len() {
        assert!(objects.iter().any(|o| o.thread == t), "unused thread {t}");
    }
}

#[test]
fn red_circle_on_white_gives_one_fill_of_the_right_size() {
    let mut c = Canvas::new(400, 400, WHITE);
    c.fill(&circle(200.0, 200.0, 150.0), RED);
    let (objects, threads) = digitize(&c.png(), &opts(60.0));
    check_invariants(&objects, &threads);
    assert_eq!(objects.len(), 1, "{objects:#?}");
    assert_eq!(threads.len(), 1);
    assert!(is_fill(&objects[0]));
    assert!(color_close(threads[0].color, RED, 6), "{:?}", threads[0].color);
    assert_eq!(threads[0].name, "Red");
    let b = bounds(&objects);
    assert!((b.width() - 60.0).abs() < 0.6, "width {}", b.width());
    assert!((b.height() - 60.0).abs() < 0.9, "height {}", b.height());
    assert!(b.center().x.abs() < 0.3 && b.center().y.abs() < 0.3, "centre {:?}", b.center());
    let p = path_of(&objects[0]);
    assert_eq!(p.subpaths.len(), 1);
    let area = subpath_areas(p)[0];
    let expected = std::f64::consts::PI * 30.0 * 30.0;
    assert!((area - expected).abs() / expected < 0.03, "area {area} vs {expected}");
}

#[test]
fn ring_keeps_its_hole() {
    let mut c = Canvas::new(400, 400, WHITE);
    c.fill(&ring(200.0, 200.0, 90.0, 150.0), BLUE);
    let (objects, threads) = digitize(&c.png(), &opts(60.0));
    check_invariants(&objects, &threads);
    assert_eq!(objects.len(), 1);
    let p = path_of(&objects[0]);
    assert_eq!(p.subpaths.len(), 2, "outer ring + hole");
    let areas = subpath_areas(p);
    assert!(areas[0] > 0.0 && areas[1] < 0.0, "hole winds counter-clockwise: {areas:?}");
    // Hole radius 90 px of 150 px -> 18 mm at 60 mm width.
    let hole = -areas[1];
    let expected = std::f64::consts::PI * 18.0 * 18.0;
    assert!((hole - expected).abs() / expected < 0.04, "hole {hole} vs {expected}");
}

#[test]
fn two_color_logo_layers_star_over_disc() {
    let bytes = badge_logo(500).png();
    let (objects, threads) = digitize(&bytes, &opts(80.0));
    check_invariants(&objects, &threads);
    assert_eq!(objects.len(), 2, "{objects:#?}");
    assert_eq!(threads.len(), 2);
    // The big navy disc is sewn first, the star on top.
    assert!(color_close(threads[objects[0].thread].color, NAVY, 8));
    assert!(color_close(threads[objects[1].thread].color, ORANGE, 8));
    assert!(objects.iter().all(is_fill));
    // The disc has a hole under the star, made smaller by the overlap (no gap).
    let disc = path_of(&objects[0]);
    assert_eq!(disc.subpaths.len(), 2);
    let star_area = subpath_areas(path_of(&objects[1]))[0];
    let hole_area = -subpath_areas(disc)[1];
    assert!(hole_area < star_area * 0.97, "hole {hole_area} must be smaller than star {star_area}");
    assert!(hole_area > star_area * 0.6);
}

/// Even-odd point-in-polygon test on flattened subpaths.
fn contains(polys: &[kasnak_core::Polyline], x: f64, y: f64) -> bool {
    let mut inside = false;
    for pl in polys {
        let n = pl.points.len();
        for i in 0..n {
            let (a, b) = (pl.points[i], pl.points[(i + 1) % n]);
            if (a.y > y) != (b.y > y) && x < a.x + (y - a.y) / (b.y - a.y) * (b.x - a.x) {
                inside = !inside;
            }
        }
    }
    inside
}

#[test]
fn neighbouring_fills_leave_no_gaps() {
    // Disc of radius 0.42 * 500 px = 210 px -> 40 mm radius at 80 mm width.
    let (objects, _) = digitize(&badge_logo(500).png(), &opts(80.0));
    let flat: Vec<Vec<kasnak_core::Polyline>> = objects.iter().map(|o| path_of(o).flatten(0.02)).collect();
    let mut checked = 0;
    for iy in -195..=195 {
        for ix in -195..=195 {
            let (x, y) = (ix as f64 * 0.2, iy as f64 * 0.2);
            if x.hypot(y) < 39.4 {
                assert!(flat.iter().any(|p| contains(p, x, y)), "gap at ({x:.2}, {y:.2})");
                checked += 1;
            }
        }
    }
    assert!(checked > 100_000, "{checked}");
}

/// Distance from a point to a polyline.
fn dist_to_polyline(pl: &kasnak_core::Polyline, x: f64, y: f64) -> f64 {
    let p = kasnak_core::Point::new(x, y);
    let n = pl.points.len();
    let closing = if pl.closed && n > 2 { vec![pl.points[n - 1], pl.points[0]] } else { Vec::new() };
    pl.points
        .windows(2)
        .chain(closing.windows(2))
        .map(|w| {
            let (a, b) = (w[0], w[1]);
            let ab = b - a;
            let t = if ab.dot(ab) > 0.0 { ((p - a).dot(ab) / ab.dot(ab)).clamp(0.0, 1.0) } else { 0.0 };
            p.dist(a + ab * t)
        })
        .fold(f64::INFINITY, f64::min)
}

/// QA regression: a 1 mm dark outline around a fill must cover the fill edge — no fill
/// visible outside the outline and no bare gap between fill and outline (also at the 45°
/// points where tatami rows run tangent to the circle).
#[test]
fn outline_covers_fill_edge_without_gaps_or_overhang() {
    // Black disc r = 270 px with a yellow disc r = 261 px: a 9 px (1.0 mm at 60 mm) outline
    // whose centre line has radius 265.5 px = 29.5 mm.
    let mut c = Canvas::new(600, 600, WHITE);
    c.fill(&circle(300.0, 300.0, 270.0), BLACK);
    c.fill(&circle(300.0, 300.0, 261.0), YELLOW);
    let (objects, threads) = digitize(&c.png(), &opts(60.0));
    check_invariants(&objects, &threads);
    assert_eq!(objects.len(), 2, "{objects:#?}");
    let fill = &objects[0];
    assert!(is_fill(fill) && color_close(threads[fill.thread].color, YELLOW, 8));
    let line = &objects[1];
    let StitchKind::Satin(sp) = &line.stitch else { panic!("outline must be a satin line: {line:#?}") };
    let w = sp.width;
    assert!((0.9..=1.2).contains(&w), "satin width {w}");
    let lp = path_of(line);
    assert_eq!(lp.subpaths.len(), 1);
    // A ring outline is a closed path sewn as a seamless satin border loop (`centre_line`),
    // not a closed shape filled with columns; the first point is not repeated.
    assert!(lp.subpaths[0].closed, "ring outline is a closed centre line");
    assert!(sp.centre_line, "closed satin line must set centre_line");
    let nodes = &lp.subpaths[0].nodes;
    assert!(nodes[0].p.dist(nodes[nodes.len() - 1].p) > 0.05, "first point must not be repeated");
    let centre = lp.flatten(0.01).remove(0);
    for q in &centre.points {
        assert!((q.length() - 29.5).abs() < 0.25, "centre line off: r = {}", q.length());
    }
    // The fill edge lies under the satin column with margin, at every angle: it neither stops
    // short of the outline (bare gap) nor sticks out beyond it.
    let fill_outer = path_of(fill).flatten(0.01).remove(0);
    let mut worst: f64 = 0.0;
    for q in &fill_outer.points {
        let d = dist_to_polyline(&centre, q.x, q.y);
        worst = worst.max(d);
        assert!(d < w / 2.0 - 0.1, "fill edge not under the outline at {q:?}: {d:.3} mm from its centre");
        assert!(q.length() < 30.0 - 0.1, "fill sticks out beyond the outline at {q:?}");
    }
    assert!(worst > 0.0);
    // Area check on a grid: everything up to the outline centre is covered by the fill or the
    // satin (a gap between the two would show bare fabric).
    let fill_flat = path_of(fill).flatten(0.02);
    for iy in -150..=150 {
        for ix in -150..=150 {
            let (x, y) = (ix as f64 * 0.2, iy as f64 * 0.2);
            if x.hypot(y) < 29.6 {
                let covered = contains(&fill_flat, x, y) || dist_to_polyline(&centre, x, y) < w / 2.0 - 0.05;
                assert!(covered, "bare spot at ({x:.1}, {y:.1})");
            }
        }
    }
}

#[test]
fn thick_line_is_satin_and_thin_line_is_run() {
    // Content spans x = 35..565 (530 px, caps included) -> 50 mm.
    let mut c = Canvas::new(600, 300, WHITE);
    c.fill(&stroke(50.0, 80.0, 550.0, 80.0, 15.0), BLACK); // 30 px ≈ 2.8 mm wide
    c.fill(&stroke(65.0, 220.0, 535.0, 220.0, 4.0), BLACK); // 8 px ≈ 0.75 mm wide
    let (objects, threads) = digitize(&c.png(), &opts(50.0));
    check_invariants(&objects, &threads);
    assert_eq!(threads.len(), 1);
    // The bar is one satin column (rails along both edges); its round caps may leave a small
    // fill under the column ends. The thin line is a run.
    let columns: Vec<&Object> = objects.iter().filter(|o| is_column(o)).collect();
    assert_eq!(columns.len(), 1, "{objects:#?}");
    let runs: Vec<&Object> = objects.iter().filter(|o| matches!(o.stitch, StitchKind::Run(_))).collect();
    assert_eq!(runs.len(), 1, "{objects:#?}");
    let fills: f64 =
        objects.iter().filter(|o| is_fill(o)).map(|o| subpath_areas(path_of(o)).iter().sum::<f64>()).sum();
    assert!(fills < 0.1 * 2.83 * 50.0, "only small cap fills: {fills} mm²");
    assert_eq!(objects.len(), 2 + objects.iter().filter(|o| is_fill(o)).count());
    let satin = columns[0];
    let run = runs[0];
    if let StitchKind::Satin(s) = &satin.stitch {
        assert!((s.width - 2.83).abs() < 0.4, "satin width {}", s.width);
    }
    if let Shape::Column { rail_a, rail_b, rungs } = &satin.shape {
        // Rails along the top and bottom edges, about 2.8 mm apart in the middle.
        let mid_y = |p: &Path| {
            let pl = p.flatten(0.01).remove(0);
            pl.points.iter().min_by(|a, b| a.x.abs().total_cmp(&b.x.abs())).unwrap().y
        };
        let (ya, yb) = (mid_y(rail_a), mid_y(rail_b));
        assert!(((ya - yb).abs() - 2.83).abs() < 0.4, "rails on both edges: {ya} {yb}");
        assert!(!rungs.is_empty());
    }
    let rp = path_of(run);
    assert_eq!(rp.subpaths.len(), 1);
    assert!(!rp.subpaths[0].closed, "centre line is open");
    let len = open_length(rp);
    // Centre line between the cap centres: 470 px.
    let expected = 470.0 * 50.0 / 530.0;
    assert!((len - expected).abs() < 1.5, "run length {len} vs {expected}");
    // Satin before the run is not required, but the run must lie on the line's centre.
    let b = rp.bounds();
    assert!(b.height() < 1.0, "run is straight: {b:?}");
}

#[test]
fn transparent_png_uses_alpha_as_background() {
    let mut c = Canvas::new(300, 200, CLEAR);
    c.fill(&rect(50.0, 40.0, 250.0, 160.0), GREEN);
    for remove_background in [true, false] {
        let o = AutoDigitizeOptions { remove_background, ..opts(40.0) };
        let (objects, threads) = digitize(&c.png(), &o);
        check_invariants(&objects, &threads);
        assert_eq!(objects.len(), 1, "remove_background={remove_background}");
        let b = bounds(&objects);
        assert!((b.width() - 40.0).abs() < 0.5, "{b:?}");
        assert!((b.height() - 24.0).abs() < 0.5, "{b:?}");
        assert!(color_close(threads[0].color, GREEN, 6));
    }
}

#[test]
fn anti_aliased_edges_do_not_create_extra_colors() {
    // Touching red and blue shapes with soft edges, on white.
    let mut c = Canvas::new(500, 400, WHITE);
    c.fill(&circle(180.0, 200.0, 140.0), RED);
    c.fill(&polygon(vec![(250.0, 60.0), (470.0, 120.0), (430.0, 360.0), (240.0, 300.0)]), BLUE);
    c.fill(&ring(330.0, 210.0, 40.0, 60.0), YELLOW);
    let o = AutoDigitizeOptions { max_colors: 8, ..opts(70.0) };
    for (label, bytes) in [("png", c.png()), ("jpeg", c.jpeg(75))] {
        let (objects, threads) = digitize(&bytes, &o);
        check_invariants(&objects, &threads);
        assert_eq!(threads.len(), 3, "{label}: {threads:?}");
        for t in &threads {
            assert!(
                color_close(t.color, RED, 12)
                    || color_close(t.color, BLUE, 12)
                    || color_close(t.color, YELLOW, 12),
                "{label}: unexpected color {:?}",
                t.color
            );
        }
    }
}

#[test]
fn max_colors_is_respected() {
    let colors = [RED, BLUE, GREEN, YELLOW, ORANGE, NAVY];
    let mut c = Canvas::new(600, 200, WHITE);
    for (i, col) in colors.iter().enumerate() {
        let x = 20.0 + i as f64 * 95.0;
        c.fill(&rect(x, 20.0, x + 85.0, 180.0), *col);
    }
    let bytes = c.png();
    for max in [1, 3, 6, 12] {
        let (objects, threads) = digitize(&bytes, &AutoDigitizeOptions { max_colors: max, ..opts(100.0) });
        check_invariants(&objects, &threads);
        assert!(threads.len() <= max, "max {max}: {} threads", threads.len());
        if max >= 6 {
            assert_eq!(threads.len(), 6);
        }
    }
}

fn strip_ids(objects: &[Object]) -> String {
    let v: Vec<serde_json::Value> = objects
        .iter()
        .map(|o| {
            let mut j = serde_json::to_value(o).unwrap();
            j.as_object_mut().unwrap().remove("id");
            j
        })
        .collect();
    serde_json::to_string(&v).unwrap()
}

#[test]
fn output_is_deterministic() {
    let bytes = complex_logo(500).jpeg(85);
    let o = AutoDigitizeOptions { outlines: true, ..opts(90.0) };
    let (a, ta) = digitize(&bytes, &o);
    let (b, tb) = digitize(&bytes, &o);
    assert_eq!(ta, tb);
    assert_eq!(strip_ids(&a), strip_ids(&b));
}

#[test]
fn garbage_and_truncated_input_are_errors() {
    assert!(auto_digitize(&[], &opts(50.0)).is_err());
    assert!(auto_digitize(b"definitely not an image", &opts(50.0)).is_err());
    let mut noise = vec![0u8; 4096];
    let mut x = 12345u32;
    for b in &mut noise {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        *b = x as u8;
    }
    assert!(auto_digitize(&noise, &opts(50.0)).is_err());
    let png = badge_logo(200).png();
    for cut in [8, 40, png.len() / 2, png.len() - 20] {
        assert!(auto_digitize(&png[..cut], &opts(50.0)).is_err(), "truncated at {cut}");
    }
    let jpg = badge_logo(200).jpeg(80);
    // A truncated JPEG may still decode partially (grey bottom); it must never panic.
    let _ = auto_digitize(&jpg[..jpg.len() / 2], &opts(50.0));
    assert!(analyze_image(b"GIF89a").is_err());
}

fn encode(c: &Canvas, format: image::ImageFormat) -> Vec<u8> {
    let mut out = Vec::new();
    let img = image::DynamicImage::ImageRgba8(c.img.clone());
    let img =
        if format == image::ImageFormat::Bmp { image::DynamicImage::ImageRgb8(img.to_rgb8()) } else { img };
    img.write_to(&mut std::io::Cursor::new(&mut out), format).expect("encode");
    out
}

#[test]
fn every_supported_format_decodes() {
    use image::ImageFormat;
    let c = badge_logo(240);
    for format in [ImageFormat::Png, ImageFormat::Bmp, ImageFormat::Gif, ImageFormat::WebP] {
        let (objects, threads) = digitize(&encode(&c, format), &opts(50.0));
        check_invariants(&objects, &threads);
        assert_eq!(objects.len(), 2, "{format:?}");
        assert_eq!(threads.len(), 2, "{format:?}");
    }
    let (objects, _) = digitize(&c.jpeg(85), &opts(50.0));
    assert_eq!(objects.len(), 2, "jpeg");
}

#[test]
fn corrupted_files_never_panic() {
    let mut c = Canvas::new(64, 64, WHITE);
    c.fill(&circle(32.0, 32.0, 24.0), RED);
    c.fill(&rect(26.0, 10.0, 38.0, 54.0), BLUE);
    let originals = [
        c.png(),
        c.jpeg(80),
        encode(&c, image::ImageFormat::Gif),
        encode(&c, image::ImageFormat::Bmp),
        encode(&c, image::ImageFormat::WebP),
    ];
    let mut x = 0x9E37_79B9u32;
    let mut rnd = move || {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        x
    };
    let o = opts(30.0);
    for orig in &originals {
        for _ in 0..20 {
            let mut bytes = orig.clone();
            for _ in 0..1 + rnd() % 8 {
                let i = rnd() as usize % bytes.len();
                bytes[i] = rnd() as u8;
            }
            if rnd() % 4 == 0 {
                let cut = rnd() as usize % bytes.len();
                bytes.truncate(cut.max(1));
            }
            // Ok or Err are both fine; a panic fails the test.
            let _ = auto_digitize(&bytes, &o);
            let _ = analyze_image(&bytes);
        }
    }
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

/// A PNG with a valid IHDR for the given size, one tiny IDAT and IEND.
fn png_header_only(w: u32, h: u32) -> Vec<u8> {
    let mut out = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    let mut chunk = |kind: &[u8; 4], data: &[u8]| {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let mut c = kind.to_vec();
        c.extend_from_slice(data);
        out.extend_from_slice(&c);
        out.extend_from_slice(&crc32(&c).to_be_bytes());
    };
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&w.to_be_bytes());
    ihdr.extend_from_slice(&h.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]); // 8-bit RGBA
    chunk(b"IHDR", &ihdr);
    chunk(b"IDAT", &[0x78, 0x9C, 0x03, 0x00, 0x00, 0x00, 0x00, 0x01]);
    chunk(b"IEND", &[]);
    out
}

#[test]
fn huge_dimensions_are_rejected_before_allocation() {
    for (w, h) in [(100_000, 100_000), (20_000, 20_000), (1, 2_000_000_000)] {
        let bytes = png_header_only(w, h);
        let t = std::time::Instant::now();
        match auto_digitize(&bytes, &opts(50.0)) {
            Err(Error::Invalid(msg)) => assert!(msg.contains("too large"), "{msg}"),
            other => panic!("{w}x{h}: expected Invalid(too large), got {other:?}"),
        }
        assert!(t.elapsed().as_secs_f64() < 1.0);
        assert!(analyze_image(&bytes).is_err());
    }
    // GIF logical screen 65535 x 65535.
    let gif = [b'G', b'I', b'F', b'8', b'9', b'a', 0xFF, 0xFF, 0xFF, 0xFF, 0, 0, 0, 0x3B];
    assert!(auto_digitize(&gif, &opts(50.0)).is_err());
}

#[test]
fn blank_image_and_bad_options_are_errors() {
    let c = Canvas::new(200, 200, WHITE);
    assert!(matches!(auto_digitize(&c.png(), &opts(50.0)), Err(Error::Invalid(_))));
    let bytes = badge_logo(100).png();
    for w in [0.0, -5.0, f64::NAN, f64::INFINITY] {
        assert!(auto_digitize(&bytes, &opts(w)).is_err(), "width {w}");
    }
    // Out-of-range detail / min region are clamped, not errors.
    let o = AutoDigitizeOptions { detail: 7.0, min_region_mm2: f64::NAN, max_colors: 0, ..opts(40.0) };
    let (objects, threads) = digitize(&bytes, &o);
    check_invariants(&objects, &threads);
}

#[test]
fn keeping_the_background_adds_a_background_fill_first() {
    let mut c = Canvas::new(300, 300, WHITE);
    c.fill(&circle(150.0, 150.0, 80.0), RED);
    let o = AutoDigitizeOptions { remove_background: false, ..opts(60.0) };
    let (objects, threads) = digitize(&c.png(), &o);
    check_invariants(&objects, &threads);
    assert_eq!(objects.len(), 2, "{objects:#?}");
    assert_eq!(threads.len(), 2);
    assert!(color_close(threads[objects[0].thread].color, WHITE, 4), "background first");
    assert_eq!(path_of(&objects[0]).subpaths.len(), 2, "background has a hole for the circle");
    let b = bounds(&objects);
    assert!((b.width() - 60.0).abs() < 0.5 && (b.height() - 60.0).abs() < 0.5, "{b:?}");
}

#[test]
fn outlines_are_one_contrasting_contour_block_sewn_last() {
    let bytes = badge_logo(400).png();
    let o = AutoDigitizeOptions { outlines: true, ..opts(70.0) };
    let (objects, threads) = digitize(&bytes, &o);
    check_invariants(&objects, &threads);
    let fills: Vec<usize> = (0..objects.len()).filter(|&i| is_fill(&objects[i])).collect();
    let contours: Vec<usize> = (0..objects.len()).filter(|&i| objects[i].name.ends_with("contour")).collect();
    assert_eq!(fills.len(), 2);
    assert!(!contours.is_empty());
    // After every fill, in one thread of their own (the default #1b1b1b contrasts with both
    // the navy disc and the orange star), as bean stitches.
    assert!(contours.iter().all(|&r| fills.iter().all(|&f| f < r)));
    assert_eq!(threads.len(), 3);
    let t = objects[contours[0]].thread;
    assert!(contours.iter().all(|&i| objects[i].thread == t));
    assert_eq!(threads[t].color, Rgb::new(0x1b, 0x1b, 0x1b));
    assert!(contours.iter().all(|&i| matches!(&objects[i].stitch, StitchKind::Run(r) if r.repeats == 3)));
    // Silhouette (2π · 35 mm ≈ 220 mm) + the star's edge (10 × 17.5 mm), each once.
    let total: f64 = contours
        .iter()
        .map(|&i| path_of(&objects[i]).flatten(0.02).iter().map(|p| p.length()).sum::<f64>())
        .sum();
    assert!((total - 395.0).abs() < 35.0, "contour length {total}");
}

#[test]
fn small_detail_merges_and_larger_detail_survives() {
    let mut c = Canvas::new(400, 400, WHITE);
    c.fill(&rect(20.0, 20.0, 380.0, 380.0), BLUE);
    c.fill(&circle(100.0, 100.0, 3.0), RED); // ~0.7 mm² at 40 mm width: merged into blue
    c.fill(&circle(280.0, 280.0, 30.0), RED); // ~28 mm²: kept, sewn after the blue
    let (objects, threads) = digitize(&c.png(), &opts(40.0));
    check_invariants(&objects, &threads);
    assert_eq!(objects.len(), 2, "{objects:#?}");
    assert!(color_close(threads[objects[0].thread].color, BLUE, 8));
    assert!(color_close(threads[objects[1].thread].color, RED, 8));
    assert_eq!(path_of(&objects[0]).subpaths.len(), 2, "blue has one hole only");
}

#[test]
fn exif_orientation_is_applied() {
    // A wide 200x100 JPEG tagged "rotate 90° CW" (orientation 6) must come out tall.
    let mut c = Canvas::new(200, 100, WHITE);
    c.fill(&rect(10.0, 10.0, 190.0, 90.0), RED);
    let jpg = c.jpeg(90);
    assert_eq!(&jpg[..2], &[0xFF, 0xD8]);
    let tiff: Vec<u8> = vec![
        b'I', b'I', 42, 0, 8, 0, 0, 0, // header, IFD at 8
        1, 0, // one entry
        0x12, 0x01, 3, 0, 1, 0, 0, 0, 6, 0, 0, 0, // Orientation = 6
        0, 0, 0, 0, // no next IFD
    ];
    let mut app1 = b"Exif\0\0".to_vec();
    app1.extend_from_slice(&tiff);
    let mut tagged = vec![0xFF, 0xD8, 0xFF, 0xE1];
    tagged.extend_from_slice(&((app1.len() + 2) as u16).to_be_bytes());
    tagged.extend_from_slice(&app1);
    tagged.extend_from_slice(&jpg[2..]);
    let info = analyze_image(&tagged).unwrap();
    assert_eq!((info.width_px, info.height_px), (100, 200));
    let (objects, _) = digitize(&tagged, &opts(40.0));
    let b = bounds(&objects);
    assert!(b.height() > 1.8 * b.width(), "{b:?}");
}

#[test]
fn analyze_image_reports_size_background_and_colors() {
    let info = analyze_image(&badge_logo(300).png()).unwrap();
    assert_eq!((info.width_px, info.height_px), (300, 300));
    assert_eq!(info.background, Some(Rgb::new(255, 255, 255)));
    assert!(!info.has_transparency);
    assert_eq!(info.suggested_colors, 2, "{info:?}");
    assert_eq!(info.palette.len(), 2);
    assert!((info.content_width_px as i64 - 252).abs() <= 4, "{info:?}");
    let mut c = Canvas::new(100, 50, CLEAR);
    c.fill(&rect(10.0, 10.0, 90.0, 40.0), GREEN);
    let info = analyze_image(&c.png()).unwrap();
    assert!(info.has_transparency);
    assert_eq!(info.background, None);
    assert_eq!(info.suggested_colors, 1);
    let json = serde_json::to_string(&info).unwrap();
    assert!(json.contains("suggested_colors"));
}

/// Tapered curved horn: points along an arc, half width shrinking linearly to the tip.
fn horn(cx: f64, cy: f64, r: f64, a0: f64, a1: f64, half_base: f64) -> support::Shape {
    let n = 60;
    let mut left = Vec::new();
    let mut right = Vec::new();
    for k in 0..=n {
        let t = k as f64 / n as f64;
        let a = a0 + (a1 - a0) * t;
        let hw = half_base * (1.0 - t) + 0.5 * t;
        left.push((cx + (r + hw) * a.cos(), cy + (r + hw) * a.sin()));
        right.push((cx + (r - hw) * a.cos(), cy + (r - hw) * a.sin()));
    }
    right.reverse();
    left.extend(right);
    polygon(left)
}

fn column_widths(o: &Object) -> Vec<f64> {
    let Shape::Column { rail_a, rail_b, .. } = &o.shape else { return Vec::new() };
    let a = rail_a.flatten(0.02).remove(0);
    let b = rail_b.flatten(0.02).remove(0);
    // Pair by normalised arc length (as the satin generator does without rungs).
    let at = |pl: &kasnak_core::Polyline, t: f64| {
        let mut s = t * pl.length();
        for w in pl.points.windows(2) {
            let l = w[0].dist(w[1]);
            if s <= l {
                return w[0].lerp(w[1], if l > 0.0 { s / l } else { 0.0 });
            }
            s -= l;
        }
        pl.points[pl.points.len() - 1]
    };
    (1..20).map(|k| at(&a, k as f64 / 20.0).dist(at(&b, k as f64 / 20.0))).collect()
}

#[test]
fn ring_and_curved_horns_become_variable_width_satin_columns() {
    // Black ring (14 px) with two curved, tapered horns (base 22 px wide) rising from it.
    let mut c = Canvas::new(600, 600, WHITE);
    c.fill(&ring(300.0, 360.0, 200.0, 214.0), BLACK);
    c.fill(&horn(420.0, 260.0, 190.0, 3.3, 4.6, 11.0), BLACK);
    c.fill(&horn(560.0, 260.0, 190.0, 3.3, 4.4, 11.0), BLACK);
    let (objects, threads) = digitize(&c.png(), &opts(80.0));
    check_invariants(&objects, &threads);
    assert_eq!(threads.len(), 1);
    let cols: Vec<&Object> = objects.iter().filter(|o| is_column(o)).collect();
    assert!(cols.len() >= 3, "ring + two horns as columns: {}", cols.len());
    // The ring is one closed column of nearly constant width.
    let closed: Vec<&&Object> = cols
        .iter()
        .filter(|o| matches!(&o.shape, Shape::Column { rail_a, .. } if rail_a.subpaths[0].closed))
        .collect();
    assert_eq!(closed.len(), 1, "one closed ring column");
    // Horns: open columns whose width tapers (widest at least 3x the narrowest).
    let tapered = cols
        .iter()
        .filter(|o| {
            let w = column_widths(o);
            let (mn, mx) = w.iter().fold((f64::INFINITY, 0f64), |(a, b), &v| (a.min(v), b.max(v)));
            mx > 1.5 && mx >= 3.0 * mn
        })
        .count();
    assert!(tapered >= 2, "two tapered horn columns, got {tapered}");
    // Almost everything is satin: fills only for small junction leftovers.
    let fill_area: f64 =
        objects.iter().filter(|o| is_fill(o)).map(|o| subpath_areas(path_of(o)).iter().sum::<f64>()).sum();
    assert!(fill_area < 15.0, "junction fills {fill_area} mm²");
}

/// A goat-like composite on an off-white page: a red circle background, a white subject
/// overlapping it and extending beyond, all framed by black line art.
fn badge_with_subject() -> Canvas {
    let mut c = Canvas::new(700, 700, [247, 247, 247, 255]);
    c.fill(&circle(350.0, 400.0, 260.0), BLACK);
    c.fill(&circle(350.0, 400.0, 236.0), RED);
    let head = |grow: f64| {
        let pts = (0..120)
            .map(|k| {
                let a = k as f64 / 120.0 * std::f64::consts::TAU;
                (350.0 + (130.0 + grow) * a.cos(), 300.0 + (210.0 + grow) * a.sin())
            })
            .collect();
        polygon(pts)
    };
    c.fill(&head(22.0), BLACK);
    c.fill(&head(0.0), WHITE);
    c.fill(&circle(400.0, 260.0, 22.0), BLACK); // eye
    c
}

#[test]
fn layers_background_then_subject_then_line_art() {
    let (objects, threads) = digitize(&badge_with_subject().png(), &opts(90.0));
    check_invariants(&objects, &threads);
    assert_eq!(threads.len(), 3, "red, white and black: {threads:?}");
    let first =
        |pred: &dyn Fn(Rgb) -> bool| objects.iter().position(|o| pred(threads[o.thread].color)).unwrap();
    let last =
        |pred: &dyn Fn(Rgb) -> bool| objects.iter().rposition(|o| pred(threads[o.thread].color)).unwrap();
    let red = |c: Rgb| color_close(c, RED, 12);
    let white = |c: Rgb| color_close(c, WHITE, 6);
    let black = |c: Rgb| color_close(c, BLACK, 20);
    // The white subject on the off-white page is kept (not taken for background).
    assert!(objects.iter().any(|o| white(threads[o.thread].color)), "white subject kept");
    assert!(last(&red) < first(&white), "background circle before the subject");
    assert!(
        last(&white) < objects.iter().position(|o| is_column(o) && black(threads[o.thread].color)).unwrap()
    );
    // Black line art is satin columns, sewn last.
    assert!(objects.iter().filter(|o| is_column(o)).all(|o| black(threads[o.thread].color)));
    assert!(objects.iter().skip(first(&black)).all(|o| black(threads[o.thread].color)), "black last");
    // One fill angle for the whole design.
    let angles: Vec<f64> = objects
        .iter()
        .filter_map(|o| if let StitchKind::Fill(f) = &o.stitch { Some(f.angle_deg) } else { None })
        .collect();
    assert!(angles.len() >= 2);
    assert!(angles.iter().all(|&a| a == angles[0]), "single fill angle: {angles:?}");
}

#[test]
fn fills_tuck_under_line_art_like_the_reference() {
    // Red disc r = 150 px framed by a black ring 150..180 px (6 mm wide). The content is
    // 360 px wide -> 72 mm, so 0.2 mm per px; the ring's inner edge is at 30 mm.
    let mut c = Canvas::new(400, 400, WHITE);
    c.fill(&circle(200.0, 200.0, 180.0), BLACK);
    c.fill(&circle(200.0, 200.0, 150.0), RED);
    let (objects, threads) = digitize(&c.png(), &opts(72.0));
    check_invariants(&objects, &threads);
    let fill = objects.iter().find(|o| is_fill(o) && color_close(threads[o.thread].color, RED, 12)).unwrap();
    let ring = objects.iter().find(|o| is_column(o)).expect("ring column");
    let StitchKind::Satin(sp) = &ring.stitch else { panic!() };
    let w = sp.width; // ≈ 6 mm
    assert!((w - 6.0).abs() < 0.8, "ring column width {w}");
    // The fill shape reaches 0.55 mm under the ring; stitched (pull compensation, row ends)
    // that is about 0.9 mm, like the professional reference (PLAN D-48).
    let edge = 150.0 * 0.2;
    for q in &path_of(fill).flatten(0.01)[0].points {
        let r = q.length();
        assert!((r - (edge + 0.55)).abs() < 0.25, "fill edge at r = {r}, expected {}", edge + 0.55);
    }
    // Sewing order: fill first, ring on top.
    assert!(
        objects.iter().position(|o| std::ptr::eq(o, fill))
            < objects.iter().position(|o| std::ptr::eq(o, ring))
    );
}

#[test]
fn sample_files_digitize() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/samples/images");
    let Ok(entries) = std::fs::read_dir(&dir) else {
        panic!("sample directory missing: {}", dir.display());
    };
    let mut n = 0;
    for e in entries.flatten() {
        let p = e.path();
        let ext = p.extension().and_then(|x| x.to_str()).unwrap_or("").to_ascii_lowercase();
        if !matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "bmp" | "gif") {
            continue;
        }
        let bytes = std::fs::read(&p).unwrap();
        let (objects, threads) =
            auto_digitize(&bytes, &opts(70.0)).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
        check_invariants(&objects, &threads);
        let b = bounds(&objects);
        assert!((b.width() - 70.0).abs() < 1.0, "{}: width {}", p.display(), b.width());
        n += 1;
    }
    assert!(n >= 5, "expected sample images in {}", dir.display());
}

#[test]
#[ignore = "timing; run with --release -- --ignored"]
fn timing_1000px_logo_under_two_seconds() {
    let bytes = complex_logo(1000).png();
    let o = AutoDigitizeOptions { detail: 1.0, ..opts(100.0) };
    let t = std::time::Instant::now();
    let (objects, _) = digitize(&bytes, &o);
    let secs = t.elapsed().as_secs_f64();
    println!("1000x1000 logo: {} objects in {secs:.3} s", objects.len());
    assert!(secs < 2.0, "{secs} s");
}

/// Black line art like a goat horn: a 4 mm stroke with a 90° bend of 10 mm radius where it
/// swells to 7.5 mm (inner / outer rail ratio there ≈ 0.45). 0.1 mm per px at 38 mm wide.
fn wide_tight_bend() -> Canvas {
    let mut c = Canvas::new(460, 480, WHITE);
    c.fill(&stroke(60.0, 100.0, 300.0, 100.0, 20.0), BLACK);
    c.fill(&stroke(400.0, 200.0, 400.0, 440.0, 20.0), BLACK);
    let n = 60;
    let edge = |outer: bool| -> Vec<(f64, f64)> {
        (0..=n)
            .map(|i| {
                let t = i as f64 / n as f64;
                let a = -std::f64::consts::FRAC_PI_2 * (1.0 - t);
                let hw = 20.0 + 17.5 * (std::f64::consts::PI * t).sin();
                let r = if outer { 100.0 + hw } else { 100.0 - hw };
                (300.0 + r * a.cos(), 200.0 + r * a.sin())
            })
            .collect()
    };
    let mut pts = edge(true);
    pts.extend(edge(false).into_iter().rev());
    c.fill(&polygon(pts), BLACK);
    c
}

#[test]
fn wide_tight_turns_of_line_art_are_filled_not_satin() {
    let (objects, threads) = digitize(&wide_tight_bend().png(), &opts(38.0));
    check_invariants(&objects, &threads);
    for o in &objects {
        let w = match &o.stitch {
            StitchKind::Satin(s) => s.width,
            _ => 0.0,
        };
        eprintln!("{} {:?} width {w:.2}", o.name, std::mem::discriminant(&o.shape));
    }
    let cols: Vec<&Object> = objects.iter().filter(|o| is_column(o)).collect();
    assert!(cols.len() >= 2, "the narrow sides stay satin columns: {objects:#?}");
    assert!(objects.iter().any(is_fill), "the wide turn is a fill");
    // Sewn continuously: piece, the turn patch (entered where the piece ends, left where the
    // next piece starts), piece — no jump between them.
    let k =
        objects.iter().position(|o| is_fill(o) && o.entry.is_some() && o.exit.is_some()).expect("turn patch");
    assert!(k > 0 && is_column(&objects[k - 1]) && objects.get(k + 1).is_some_and(is_column), "{objects:#?}");
    // No satin column part is 7 mm or wider any more.
    for o in &cols {
        let Shape::Column { rail_a, rail_b, .. } = &o.shape else { unreachable!() };
        let (a, b) = (&rail_a.flatten(0.05)[0].points, &rail_b.flatten(0.05)[0].points);
        let widest =
            a.iter().map(|p| b.iter().map(|q| p.dist(*q)).fold(f64::MAX, f64::min)).fold(0.0, f64::max);
        assert!(widest < 7.2, "column {} reaches {widest:.2} mm", o.name);
    }
}

#[test]
fn fills_leave_out_hidden_edge_runs() {
    // Fills grow under the objects sewn after them; their edge-run underlay stays off that
    // hidden outline. `remove_overlaps` stays unset: the design decides (on from defaults v6).
    let bytes = complex_logo(500).png();
    let (objects, _) = digitize(&bytes, &AutoDigitizeOptions { outlines: true, ..opts(90.0) });
    assert!(objects.iter().any(|o| matches!(o.stitch, StitchKind::Fill(_))));
    for o in &objects {
        assert_eq!(
            o.skip_hidden_edge_run,
            matches!(o.stitch, StitchKind::Fill(_)).then_some(true),
            "{}",
            o.name
        );
        assert_eq!(o.remove_overlaps, None);
    }
}

#[test]
fn where_three_colors_meet_there_is_no_gap() {
    // A disc cut into three sectors (red, blue, yellow) meeting at its centre: only one of the
    // fills sewn first tucks under the last one at each spot, and nothing is left bare.
    let mut c = Canvas::new(500, 500, WHITE);
    let sector = |a0: f64| {
        let mut pts = vec![(250.0, 250.0)];
        pts.extend((0..=40).map(|k| {
            let a = (a0 + 120.0 * k as f64 / 40.0).to_radians();
            (250.0 + 200.0 * a.cos(), 250.0 + 200.0 * a.sin())
        }));
        polygon(pts)
    };
    for (a0, col) in [(0.0, RED), (120.0, BLUE), (240.0, YELLOW)] {
        c.fill(&sector(a0), col);
    }
    let (objects, threads) = digitize(&c.png(), &opts(50.0));
    check_invariants(&objects, &threads);
    assert_eq!(threads.len(), 3);
    let flat: Vec<Vec<kasnak_core::Polyline>> = objects.iter().map(|o| path_of(o).flatten(0.01)).collect();
    // 0.1 mm per source pixel: the centre is at (0, 0).
    for iy in -40..=40 {
        for ix in -40..=40 {
            let (x, y) = (ix as f64 * 0.05, iy as f64 * 0.05);
            assert!(flat.iter().any(|p| contains(p, x, y)), "gap at ({x:.2}, {y:.2})");
        }
    }
}

#[test]
fn fills_on_both_sides_of_a_line_meet_under_it() {
    // Red | yellow line 0.8 mm wide | blue: both fills tuck under the line (sewn on top), but only
    // up to its centre line, not 0.25 mm past it into each other.
    let mut c = Canvas::new(600, 400, WHITE);
    c.fill(&rect(20.0, 20.0, 300.0, 380.0), RED);
    c.fill(&rect(300.0, 20.0, 580.0, 380.0), BLUE);
    c.fill(&rect(296.0, 20.0, 304.0, 380.0), YELLOW);
    let o = AutoDigitizeOptions { style: kasnak_image::DigitizeStyle::Logo, ..opts(56.0) };
    let (objects, threads) = digitize(&c.png(), &o);
    check_invariants(&objects, &threads);
    let fill_of = |k: [u8; 4]| {
        objects
            .iter()
            .find(|o| is_fill(o) && color_close(threads[o.thread].color, k, 10))
            .map(|o| path_of(o).flatten(0.01))
    };
    let (red, blue) = (fill_of(RED).expect("red fill"), fill_of(BLUE).expect("blue fill"));
    assert!(
        objects.iter().any(|o| color_close(threads[o.thread].color, YELLOW, 10) && !is_fill(o)),
        "{objects:#?}"
    );
    // 0.1 mm per source pixel, the line along x = 0; rows 10 mm long in the middle.
    let mut both = 0;
    let rows = 101;
    for iy in 0..rows {
        let y = -5.0 + iy as f64 * 0.1;
        for ix in -20..=20 {
            let x = ix as f64 * 0.05;
            if contains(&red, x, y) && contains(&blue, x, y) {
                both += 1;
            }
        }
    }
    let overlap_mm = both as f64 * 0.05 / rows as f64;
    assert!(overlap_mm < 0.15, "the fills overlap {overlap_mm:.2} mm under the line");
}

#[test]
fn a_capped_palette_keeps_the_pictures_own_colors() {
    // White, black and red (the goat's colors) at 2 colors: two of them, not a mean of red and
    // black.
    let mut c = Canvas::new(600, 300, CLEAR);
    // (The black frame is 4 mm wide: thinner it would be line art.)
    c.fill(&rect(10.0, 10.0, 590.0, 290.0), BLACK);
    c.fill(&rect(50.0, 50.0, 290.0, 250.0), WHITE);
    c.fill(&rect(310.0, 50.0, 550.0, 250.0), RED);
    let (objects, threads) = digitize(&c.png(), &AutoDigitizeOptions { max_colors: 2, ..opts(60.0) });
    check_invariants(&objects, &threads);
    assert_eq!(threads.len(), 2, "{threads:?}");
    for t in &threads {
        assert!(
            [WHITE, BLACK, RED].iter().any(|&k| color_close(t.color, k, 6)),
            "{:?} is not one of the picture's colors",
            t.color
        );
    }
}

#[test]
fn logos_merge_short_slivers_and_keep_long_thin_lines() {
    // On a green field: a short, thin, lighter sliver (0.5 × 6 mm) and a long, thin, darker
    // line (0.5 × 50 mm), both too close in color to the field to count as a contrast detail.
    let field = [60, 140, 60, 255];
    let line = [35, 105, 35, 255];
    let sliver = [95, 175, 95, 255];
    let mut c = Canvas::new(600, 400, WHITE);
    c.fill(&rect(20.0, 20.0, 580.0, 380.0), field);
    c.fill(&rect(50.0, 100.0, 550.0, 105.0), line);
    c.fill(&rect(200.0, 250.0, 260.0, 255.0), sliver);
    let o = AutoDigitizeOptions { max_colors: 6, style: kasnak_image::DigitizeStyle::Logo, ..opts(60.0) };
    let (objects, threads) = digitize(&c.png(), &o);
    check_invariants(&objects, &threads);
    let has = |k: [u8; 4]| threads.iter().any(|t| color_close(t.color, k, 10));
    assert!(has(line), "the long line stays: {threads:?}");
    assert!(!has(sliver), "the short sliver merges into the field: {threads:?}");
}
