//! Crop, brightness / contrast / sharpen (AD-03, AD-04) and thread-chart matching (AD-05) in
//! `auto_digitize`, and the color preview.

mod support;

use kasnak_core::{Object, Point, Rgb, Shape, StitchKind, Thread};
use kasnak_image::{AutoDigitizeOptions, CropRect, auto_digitize, preview_colors};
use support::*;

/// Closed outlines of an object's area (fills and satin shapes; columns as rail polygons).
fn areas(o: &Object) -> Vec<Vec<Point>> {
    match (&o.shape, &o.stitch) {
        (Shape::Path { path }, StitchKind::Fill(_)) => {
            path.flatten(0.05).into_iter().map(|p| p.points).collect()
        }
        (Shape::Path { path }, StitchKind::Satin(s)) if !s.centre_line => {
            path.flatten(0.05).into_iter().filter(|p| p.closed).map(|p| p.points).collect()
        }
        (Shape::Column { rail_a, rail_b, .. }, _) => {
            let a: Vec<Point> = rail_a.flatten(0.05).into_iter().flat_map(|p| p.points).collect();
            let mut b: Vec<Point> = rail_b.flatten(0.05).into_iter().flat_map(|p| p.points).collect();
            b.reverse();
            vec![a.into_iter().chain(b).collect()]
        }
        _ => Vec::new(),
    }
}

fn inside(rings: &[Vec<Point>], x: f64, y: f64) -> bool {
    let mut c = false;
    for r in rings {
        let n = r.len();
        for i in 0..n {
            let (a, b) = (r[i], r[(i + 1) % n]);
            if (a.y > y) != (b.y > y) && x < a.x + (y - a.y) / (b.y - a.y) * (b.x - a.x) {
                c = !c;
            }
        }
    }
    c
}

/// Thread of the top-most area object at every cell of a `cell`-mm grid over
/// `[-half_w, half_w] × [-half_h, half_h]` (None = no area there).
fn raster(objects: &[Object], half_w: f64, half_h: f64, cell: f64) -> Vec<Option<usize>> {
    let shapes: Vec<(Vec<Vec<Point>>, usize)> =
        objects.iter().map(|o| (areas(o), o.thread)).filter(|(a, _)| !a.is_empty()).collect();
    let (nx, ny) = ((2.0 * half_w / cell) as usize, (2.0 * half_h / cell) as usize);
    let mut out = Vec::with_capacity(nx * ny);
    for j in 0..ny {
        for i in 0..nx {
            let (x, y) = (-half_w + (i as f64 + 0.5) * cell, -half_h + (j as f64 + 0.5) * cell);
            out.push(shapes.iter().rev().find(|(a, _)| inside(a, x, y)).map(|(_, c)| *c));
        }
    }
    out
}

fn de(a: Rgb, b: Rgb) -> f64 {
    kasnak_threads::ciede2000(a, b)
}

/// Segmentation agreement of `b` with the reference `a` (thread labels per cell): every thread
/// of `b` is mapped to the reference thread it overlaps most; the result is the share of cells
/// covered in either where the mapped labels agree. Also the mean color error (ΔE00) of the
/// mapped threads, weighted by cells.
fn agreement(a: &[Option<usize>], ta: &[Thread], b: &[Option<usize>], tb: &[Thread]) -> (f64, f64) {
    let mut overlap = vec![vec![0usize; ta.len() + 1]; tb.len()];
    for (x, y) in a.iter().zip(b) {
        if let Some(q) = y {
            overlap[*q][x.unwrap_or(ta.len())] += 1;
        }
    }
    let map: Vec<Option<usize>> = overlap
        .iter()
        .map(|row| {
            let (best, _) = row.iter().enumerate().max_by_key(|(i, n)| (**n, std::cmp::Reverse(*i))).unwrap();
            (best < ta.len()).then_some(best)
        })
        .collect();
    let (mut ok, mut any, mut err, mut n_err) = (0usize, 0usize, 0.0, 0usize);
    for (x, y) in a.iter().zip(b) {
        let mapped = y.and_then(|q| map[q]);
        if x.is_none() && y.is_none() {
            continue;
        }
        any += 1;
        if mapped.is_some() && mapped == *x {
            ok += 1;
            let (p, q) = (x.unwrap(), y.unwrap());
            err += de(ta[p].color, tb[q].color);
            n_err += 1;
        }
    }
    (ok as f64 / any.max(1) as f64, err / n_err.max(1) as f64)
}

struct Quality {
    agreement: f64,
    color_error: f64,
    threads: usize,
    objects: usize,
}

fn quality(reference: &(Vec<Object>, Vec<Thread>), bytes: &[u8], o: &AutoDigitizeOptions) -> Quality {
    let (objects, threads) = auto_digitize(bytes, o).unwrap();
    let a = raster(&reference.0, 45.0, 45.0, 0.5);
    let b = raster(&objects, 45.0, 45.0, 0.5);
    let (agreement, color_error) = agreement(&a, &reference.1, &b, &threads);
    Quality { agreement, color_error, threads: threads.len(), objects: objects.len() }
}

#[test]
#[ignore = "experiment: prints quality numbers for messy artwork, run with --release -- --ignored --nocapture"]
fn messy_artwork_experiment() {
    let width = |w| AutoDigitizeOptions { width_mm: w, max_colors: 0, ..Default::default() };
    for (name, clean, settings) in [
        ("complex logo", complex_logo(600), [(0.45, 2, 7, 30), (0.3, 1, 5, 40), (0.55, 3, 9, 25)]),
        ("badge logo", badge_logo(600), [(0.45, 2, 7, 30), (0.3, 1, 5, 40), (0.55, 3, 9, 25)]),
        ("cartoon face", cartoon_face_like(600), [(0.45, 2, 7, 30), (0.3, 1, 5, 40), (0.55, 3, 9, 25)]),
    ] {
        let reference = auto_digitize(&clean.png(), &width(80.0)).unwrap();
        println!("== {name}: clean {} threads, {} objects", reference.1.len(), reference.0.len());
        for (fade, blur, noise, q) in settings {
            let bytes = messy(&clean, fade, blur, noise, q);
            for (colors, b, c, s) in [
                (0, 0.0, 0.0, 0.0),
                (0, 0.0, 0.3, 0.0),
                (0, 0.0, 0.5, 0.5),
                (0, 0.0, 0.0, 0.7),
                (reference.1.len(), 0.0, 0.0, 0.0),
                (reference.1.len(), 0.0, 0.3, 0.0),
                (reference.1.len(), 0.0, 0.5, 0.0),
                (reference.1.len(), 0.0, 0.3, 0.5),
                (reference.1.len(), 0.0, 0.5, 0.5),
                (reference.1.len(), 0.0, 0.0, 0.7),
                (reference.1.len(), -0.2, 0.3, 0.5),
            ] {
                let o = AutoDigitizeOptions {
                    brightness: b,
                    contrast: c,
                    sharpen: s,
                    max_colors: colors,
                    ..width(80.0)
                };
                let r = quality(&reference, &bytes, &o);
                println!(
                    "  fade {fade} blur {blur} noise {noise} q{q:>2} | colors {colors:>2} b {b:>4} c {c:>3} s {s:>3} | agreement {:.3} dE {:>4.1} threads {} objects {}",
                    r.agreement, r.color_error, r.threads, r.objects
                );
            }
        }
    }
}

/// Cartoon-like test art: yellow face, thick black outline, eyes, smile, cheeks.
fn cartoon_face_like(size: u32) -> Canvas {
    let s = size as f64;
    let mut c = Canvas::new(size, size, WHITE);
    c.fill(&circle(s / 2.0, s / 2.0, s * 0.45), BLACK);
    c.fill(&circle(s / 2.0, s / 2.0, s * 0.43), YELLOW);
    c.fill(&circle(s * 0.36, s * 0.4, s * 0.05), BLACK);
    c.fill(&circle(s * 0.64, s * 0.4, s * 0.05), BLACK);
    let smile: Vec<(f64, f64)> = (0..=20)
        .map(|i| {
            let a = std::f64::consts::PI * (0.15 + 0.7 * i as f64 / 20.0);
            (s / 2.0 + s * 0.25 * a.cos(), s * 0.52 + s * 0.2 * a.sin())
        })
        .collect();
    c.fill(&polyline_stroke(smile, s * 0.015), BLACK);
    c.fill(&circle(s * 0.25, s * 0.6, s * 0.06), [240, 120, 120, 255]);
    c.fill(&circle(s * 0.75, s * 0.6, s * 0.06), [240, 120, 120, 255]);
    c
}

#[test]
fn contrast_restores_faded_colors_of_messy_artwork() {
    // A logo printed, faded towards grey paper, blurred and saved as a q30 JPEG; the user picks
    // the color count, then lowers brightness a little, raises contrast and sharpens.
    for (clean, colors) in [(complex_logo(600), 4), (badge_logo(600), 2)] {
        let plain = AutoDigitizeOptions { max_colors: colors, ..Default::default() };
        let reference = auto_digitize(&clean.png(), &plain).unwrap();
        let bytes = messy(&clean, 0.45, 2, 7, 30);
        let adjusted = AutoDigitizeOptions { brightness: -0.2, contrast: 0.3, sharpen: 0.5, ..plain.clone() };
        let (a, b) = (quality(&reference, &bytes, &plain), quality(&reference, &bytes, &adjusted));
        eprintln!(
            "messy ({colors} colors): agreement {:.3} -> {:.3}, color error dE00 {:.1} -> {:.1}, objects {} -> {}",
            a.agreement, b.agreement, a.color_error, b.color_error, a.objects, b.objects
        );
        assert!(b.color_error < 0.7 * a.color_error, "colors closer to the original artwork");
        assert!(b.agreement > a.agreement - 0.02, "shapes as good as before");
        assert!(b.objects <= a.objects + 3, "no extra fragments");
        assert_eq!(b.threads, colors);
    }
}

#[test]
fn auto_color_count_is_not_raised_by_contrast() {
    let bytes = messy(&cartoon_face_like(600), 0.45, 2, 7, 30);
    let auto = AutoDigitizeOptions { max_colors: 0, ..Default::default() };
    let (_, t0) = auto_digitize(&bytes, &auto).unwrap();
    let (_, t1) = auto_digitize(&bytes, &AutoDigitizeOptions { contrast: 0.3, ..auto }).unwrap();
    assert_eq!(t0.len(), t1.len(), "{t0:?} vs {t1:?}");
}

#[test]
fn crop_digitizes_only_the_selected_part() {
    // Red disc left, blue square right; cropping to the right half leaves only blue.
    let mut c = Canvas::new(600, 300, WHITE);
    c.fill(&circle(150.0, 150.0, 100.0), RED);
    c.fill(&rect(380.0, 60.0, 560.0, 240.0), BLUE);
    let o = AutoDigitizeOptions {
        width_mm: 60.0,
        crop: Some(CropRect { x: 300.0, y: 0.0, width: 300.0, height: 300.0 }),
        ..Default::default()
    };
    let (objects, threads) = auto_digitize(&c.png(), &o).unwrap();
    assert_eq!(threads.len(), 1, "{threads:?}");
    assert!(de(threads[0].color, Rgb::new(30, 70, 200)) < 5.0);
    let b = objects.iter().fold(kasnak_core::Rect::EMPTY, |r, o| match &o.shape {
        Shape::Path { path } => r.union(&path.bounds()),
        _ => r,
    });
    assert!((b.width() - 60.0).abs() < 0.5 && (b.height() - 60.0).abs() < 0.5, "{b:?}");
    // A crop outside the image or of zero size is an error; a crop covering the whole image
    // changes nothing.
    let bad = |x, w| AutoDigitizeOptions {
        crop: Some(CropRect { x, y: 0.0, width: w, height: 10.0 }),
        ..o.clone()
    };
    assert!(auto_digitize(&c.png(), &bad(700.0, 50.0)).is_err());
    assert!(auto_digitize(&c.png(), &bad(10.0, 0.0)).is_err());
    let whole = AutoDigitizeOptions {
        crop: Some(CropRect { x: 0.0, y: 0.0, width: 600.0, height: 300.0 }),
        ..o.clone()
    };
    let plain = AutoDigitizeOptions { crop: None, ..o };
    let (a, ta) = auto_digitize(&c.png(), &whole).unwrap();
    let (b2, tb) = auto_digitize(&c.png(), &plain).unwrap();
    assert_eq!(ta, tb);
    assert_eq!(a.len(), b2.len());
}

#[test]
fn thread_chart_threads_come_from_the_chart() {
    let bytes = complex_logo(500).png();
    for chart in ["kasnak-basic", "kasnak-extended", "brother-pec", "janome-jef"] {
        let o =
            AutoDigitizeOptions { thread_chart: Some(chart.into()), outlines: true, ..Default::default() };
        let (objects, threads) = auto_digitize(&bytes, &o).unwrap();
        let card = kasnak_threads::chart_by_id(chart).unwrap().threads;
        for t in &threads {
            assert!(card.contains(t), "{chart}: {t:?} is not a chart thread");
        }
        let mut colors: Vec<Rgb> = threads.iter().map(|t| t.color).collect();
        colors.sort_by_key(|c| (c.r, c.g, c.b));
        colors.dedup();
        assert_eq!(colors.len(), threads.len(), "{chart}: one thread per chart entry");
        assert!(objects.iter().all(|o| o.thread < threads.len()));
        // The red star gets a red thread of the chart.
        assert!(threads.iter().any(|t| de(t.color, Rgb::new(220, 30, 30)) < 25.0), "{chart}: {threads:?}");
    }
    let e = auto_digitize(
        &bytes,
        &AutoDigitizeOptions { thread_chart: Some("madeira".into()), ..Default::default() },
    )
    .unwrap_err();
    assert!(e.to_string().contains("unknown thread chart"), "{e}");
    // An empty id means no chart.
    let none = AutoDigitizeOptions { thread_chart: Some(String::new()), ..Default::default() };
    assert_eq!(
        auto_digitize(&bytes, &none).unwrap().1,
        auto_digitize(&bytes, &AutoDigitizeOptions::default()).unwrap().1
    );
}

#[test]
fn chart_matching_picks_the_ciede2000_nearest_thread() {
    // Flat colors on white: each digitized thread must be the chart entry with the smallest
    // CIEDE2000 distance to the artwork color (kasnak-extended uses plain CIEDE2000).
    let colors = [[200, 40, 60, 255], [40, 120, 70, 255], [240, 200, 40, 255], [90, 60, 160, 255]];
    let mut c = Canvas::new(800, 240, WHITE);
    for (i, col) in colors.iter().enumerate() {
        c.fill(&rect(20.0 + 195.0 * i as f64, 40.0, 180.0 + 195.0 * i as f64, 200.0), *col);
    }
    let o = AutoDigitizeOptions {
        thread_chart: Some("kasnak-extended".into()),
        max_colors: 4,
        ..Default::default()
    };
    let (_, threads) = auto_digitize(&c.png(), &o).unwrap();
    let card = kasnak_threads::extended_palette();
    assert_eq!(threads.len(), 4);
    for col in colors {
        let rgb = Rgb::new(col[0], col[1], col[2]);
        let best = &card[kasnak_threads::nearest_thread(rgb, &card).unwrap()];
        assert!(threads.contains(best), "{rgb:?}: expected {best:?} in {threads:?}");
    }
}

fn hex(h: &str) -> Rgb {
    let v = u32::from_str_radix(h.trim_start_matches('#'), 16).unwrap();
    Rgb::new((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

#[test]
fn preview_shows_the_reduced_colors() {
    let bytes = complex_logo(900).png();
    let o = AutoDigitizeOptions::default();
    let p = preview_colors(&bytes, &o).unwrap();
    assert!(p.width_px.max(p.height_px) <= 512 && p.width_px as usize * p.height_px as usize <= 200_000);
    assert_eq!(p.width_px, p.height_px, "square image, square preview");
    let img = image::load_from_memory(&p.png).unwrap().to_rgba8();
    assert_eq!((img.width(), img.height()), (p.width_px, p.height_px));
    assert_eq!(img.get_pixel(2, 2)[3], 0, "background is transparent");
    // The palette holds the colors auto_digitize returns, largest area first (the yellow
    // disc). At the preview resolution the 0.8 mm white hairline on the green bar is not merged
    // into the page background as it is at full resolution, so it may add one color.
    let (_, threads) = auto_digitize(&bytes, &o).unwrap();
    assert!(p.palette.len() <= threads.len() + 1, "{:?} vs {threads:?}", p.palette);
    for t in &threads {
        assert!(p.palette.iter().any(|h| de(hex(h), t.color) < 4.0), "{t:?} in {:?}", p.palette);
    }
    assert!(de(hex(&p.palette[0]), Rgb::new(250, 215, 30)) < 6.0, "{:?}", p.palette);
    assert!(p.thread_names.is_empty());
    // Every opaque pixel has one of the palette colors.
    let pal: Vec<Rgb> = p.palette.iter().map(|h| hex(h)).collect();
    assert!(img.pixels().filter(|q| q[3] > 0).all(|q| pal.contains(&Rgb::new(q[0], q[1], q[2]))));
    // With a chart: thread colors and names, in palette order.
    let pc = preview_colors(
        &bytes,
        &AutoDigitizeOptions { thread_chart: Some("brother-pec".into()), ..o.clone() },
    )
    .unwrap();
    let pec = kasnak_threads::pec_palette();
    assert_eq!(pc.thread_names.len(), pc.palette.len());
    for (h, name) in pc.palette.iter().zip(&pc.thread_names) {
        assert!(pec.iter().any(|t| &t.name == name && &t.color.to_hex() == h), "{h} {name}");
    }
    // Crop: the preview has the crop's aspect ratio.
    let cropped = AutoDigitizeOptions {
        crop: Some(CropRect { x: 0.0, y: 0.0, width: 900.0, height: 450.0 }),
        ..o.clone()
    };
    let pr = preview_colors(&bytes, &cropped).unwrap();
    assert!((pr.width_px as i64 - 2 * pr.height_px as i64).abs() <= 1, "{}x{}", pr.width_px, pr.height_px);
    // Errors as in auto_digitize; the same call twice gives the same result (cache).
    assert!(preview_colors(b"nope", &o).is_err());
    assert_eq!(preview_colors(&bytes, &o).unwrap(), p);
}

#[test]
fn preview_follows_the_adjustment_sliders() {
    let bytes = messy(&badge_logo(800), 0.45, 2, 7, 30);
    let o = AutoDigitizeOptions { max_colors: 2, ..Default::default() };
    let before = preview_colors(&bytes, &o).unwrap();
    let after = preview_colors(&bytes, &AutoDigitizeOptions { contrast: 0.4, ..o.clone() }).unwrap();
    assert_eq!((before.width_px, before.height_px), (after.width_px, after.height_px));
    // The faded navy gets darker and more saturated, like in auto_digitize.
    let navy = |p: &kasnak_image::ColorPreview| {
        p.palette.iter().map(|h| hex(h)).min_by_key(|c| c.r as u32 + c.g as u32 + c.b as u32).unwrap()
    };
    let (n0, n1) = (navy(&before), navy(&after));
    let truth = Rgb::new(20, 30, 90);
    assert!(de(n1, truth) < de(n0, truth) - 5.0, "{n0:?} -> {n1:?}");
    let (_, t) = auto_digitize(&bytes, &AutoDigitizeOptions { contrast: 0.4, ..o }).unwrap();
    assert!(t.iter().any(|t| de(t.color, n1) < 6.0), "preview {n1:?} vs digitized {t:?}");
}

#[test]
#[ignore = "timing; run with --release -- --ignored --nocapture"]
fn timing_preview_2000px_slider_drag_under_150_ms() {
    // A 2000 px JPEG; the first call decodes, then a contrast slider is dragged.
    let bytes = messy(&complex_logo(2000), 0.3, 1, 5, 60);
    let o = AutoDigitizeOptions::default();
    let t = std::time::Instant::now();
    preview_colors(&bytes, &o).unwrap();
    let first = t.elapsed().as_secs_f64() * 1000.0;
    let mut times: Vec<f64> = (1..=10)
        .map(|k| {
            let t = std::time::Instant::now();
            preview_colors(
                &bytes,
                &AutoDigitizeOptions { contrast: 0.03 * k as f64, sharpen: 0.3, ..o.clone() },
            )
            .unwrap();
            t.elapsed().as_secs_f64() * 1000.0
        })
        .collect();
    times.sort_by(f64::total_cmp);
    println!(
        "preview 2000 px: first {first:.0} ms, slider median {:.0} ms, max {:.0} ms",
        times[5], times[9]
    );
    assert!(times[5] < 150.0, "{times:?}");
}

#[test]
fn user_charts_merge_colors_before_segmentation() {
    // Two touching reds and a blue bar; the user's chart has one red and one blue cone.
    let mut c = Canvas::new(600, 300, WHITE);
    c.fill(&rect(40.0, 40.0, 300.0, 260.0), [225, 30, 35, 255]);
    c.fill(&rect(300.0, 40.0, 560.0, 260.0), [170, 20, 30, 255]);
    c.fill(&rect(40.0, 270.0, 560.0, 290.0), [30, 70, 200, 255]);
    let bytes = c.png();
    let user = kasnak_image::ThreadChart {
        id: "my-cones".into(),
        name: "My cones".into(),
        threads: vec![
            Thread {
                color: Rgb::new(200, 25, 30),
                name: "Cone red".into(),
                brand: Some("Shop".into()),
                code: Some("7".into()),
            },
            Thread {
                color: Rgb::new(25, 60, 190),
                name: "Cone blue".into(),
                brand: Some("Shop".into()),
                code: Some("9".into()),
            },
        ],
    };
    // The options' id is ignored when a chart is given.
    let o = AutoDigitizeOptions {
        width_mm: 60.0,
        thread_chart: Some("not-a-chart".into()),
        ..Default::default()
    };
    let (objects, threads) = kasnak_image::auto_digitize_with_chart(&bytes, &o, Some(&user)).unwrap();
    assert_eq!(threads.len(), 2, "{threads:?}");
    assert!(threads.iter().all(|t| user.threads.contains(t)));
    let red = threads.iter().position(|t| t.name == "Cone red").unwrap();
    assert_eq!(
        objects.iter().filter(|o| o.thread == red).count(),
        1,
        "both reds are one region: {objects:#?}"
    );
    let plain = AutoDigitizeOptions { thread_chart: None, ..o.clone() };
    let (objects0, _) = auto_digitize(&bytes, &plain).unwrap();
    assert!(objects0.len() > objects.len(), "without the chart the reds are two regions");
    assert!(auto_digitize(&bytes, &o).is_err(), "the unknown id is an error without a chart");
    // Preview and click-to-digitize with the same chart.
    let p = kasnak_image::preview_colors_with_chart(&bytes, &o, Some(&user)).unwrap();
    assert_eq!(p.thread_names, ["Cone red", "Cone blue"]);
    assert_eq!(p.palette, ["#c8191e", "#193cbe"]);
    let (_, t) =
        kasnak_image::digitize_region_with_chart(&bytes, (100, 100), 0.1, &o, 12.0, Some(&user)).unwrap();
    assert_eq!(t, [user.threads[0].clone()]);
}
