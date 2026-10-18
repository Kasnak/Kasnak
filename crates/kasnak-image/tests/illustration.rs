//! Illustrations: line art separated before color reduction, contours, color blocks.
//! Synthetic images only.

mod support;

use kasnak_core::{Object, Path, Rgb, Shape, StitchKind, Thread};
use kasnak_image::{AutoDigitizeOptions, DigitizeStyle, LineArtMode, OutlineStyle, auto_digitize};
use support::*;

fn path_of(o: &Object) -> &Path {
    match &o.shape {
        Shape::Path { path } => path,
        other => panic!("expected a path, got {other:?}"),
    }
}

fn is_run(o: &Object) -> bool {
    matches!(o.stitch, StitchKind::Run(_))
}

fn is_fill(o: &Object) -> bool {
    matches!(o.stitch, StitchKind::Fill(_))
}

fn length(o: &Object) -> f64 {
    path_of(o).flatten(0.02).iter().map(|p| p.length()).sum()
}

/// Color blocks in sewing order (thread changes + 1).
fn blocks(objects: &[Object]) -> usize {
    let mut n = 0;
    let mut last = None;
    for o in objects {
        if Some(o.thread) != last {
            n += 1;
            last = Some(o.thread);
        }
    }
    n
}

fn dark(t: &Thread) -> bool {
    let c = t.color;
    (c.r as u32 + c.g as u32 + c.b as u32) < 150
}

const SKIN: [u8; 4] = [253, 214, 170, 255];

/// A cartoon face: skin disc, thin black outline (6 px of 600), eyes and mouth as thin black
/// strokes, two pink cheeks.
fn cartoon(size: u32, line: f64) -> Canvas {
    let s = size as f64;
    let mut c = Canvas::new(size, size, WHITE);
    c.fill(&circle(s / 2.0, s / 2.0, s * 0.42), SKIN);
    c.fill(&ring(s / 2.0, s / 2.0, s * 0.42 - line, s * 0.42), BLACK);
    for ex in [0.37, 0.63] {
        let pts: Vec<(f64, f64)> = (0..=24)
            .map(|k| {
                let a = k as f64 / 24.0 * std::f64::consts::TAU;
                (s * ex + s * 0.06 * a.cos(), s * 0.42 + s * 0.04 * a.sin())
            })
            .collect();
        c.fill(&polyline_stroke(pts, line * 0.5), BLACK);
    }
    let mouth: Vec<(f64, f64)> = (0..=20)
        .map(|k| {
            let a = std::f64::consts::PI * (0.2 + 0.6 * k as f64 / 20.0);
            (s / 2.0 + s * 0.18 * a.cos(), s * 0.55 + s * 0.12 * a.sin())
        })
        .collect();
    c.fill(&polyline_stroke(mouth, line * 0.5), BLACK);
    c.fill(&circle(s * 0.3, s * 0.6, s * 0.05), [240, 130, 140, 255]);
    c.fill(&circle(s * 0.7, s * 0.6, s * 0.05), [240, 130, 140, 255]);
    c
}

fn illustration(width_mm: f64) -> AutoDigitizeOptions {
    AutoDigitizeOptions {
        width_mm,
        max_colors: 8,
        detail: 0.8,
        style: DigitizeStyle::Illustration,
        ..AutoDigitizeOptions::default()
    }
}

#[test]
fn thin_outlines_become_runs_and_the_skin_fill_is_complete_under_them() {
    // 600 px -> 504 px of content = 80 mm: 6 px lines are ~0.95 mm, 4 px ~0.6 mm.
    let (objects, threads) = auto_digitize(&cartoon(600, 4.0).png(), &illustration(80.0)).unwrap();
    // Lines: dark runs, sewn after every fill.
    let lines: Vec<usize> =
        (0..objects.len()).filter(|&i| is_run(&objects[i]) && dark(&threads[objects[i].thread])).collect();
    assert!(!lines.is_empty(), "outlines as runs: {objects:#?}");
    let last_fill = (0..objects.len()).filter(|&i| is_fill(&objects[i])).max().unwrap();
    assert!(lines.iter().all(|&i| i > last_fill), "line art is sewn last");
    let line_mm: f64 = lines.iter().map(|&i| length(&objects[i])).sum();
    // Face outline (2π · 33.6 mm ≈ 211 mm) + two eyes (≈ 2 × 30 mm) + mouth (≈ 30 mm).
    assert!(line_mm > 220.0 && line_mm < 400.0, "line length {line_mm}");
    // Skin: one fill without holes from the eye / mouth outlines (they were in-painted), and
    // reaching the outline's centre (no gap under the line).
    let skin: Vec<&Object> = objects
        .iter()
        .filter(|o| {
            is_fill(o) && {
                let c = threads[o.thread].color;
                (c.r as i32 - 253).abs() < 15 && (c.g as i32 - 214).abs() < 20
            }
        })
        .collect();
    assert_eq!(skin.len(), 1, "one skin fill: {skin:#?}");
    let sp = path_of(skin[0]);
    assert_eq!(sp.subpaths.len(), 3, "outer ring + the two cheeks only (eyes and mouth are lines)");
    let outer = sp.flatten(0.02).remove(0);
    let r_line = (0.42 * 600.0 - 2.0) * 80.0 / 504.0; // outline centre radius in mm
    for p in &outer.points {
        assert!((p.length() - r_line).abs() < 0.45, "skin edge at the outline centre: r = {}", p.length());
    }
    // Few color blocks: skin, cheeks, black.
    assert!(
        blocks(&objects) <= threads.len() + 1,
        "{} blocks for {} threads",
        blocks(&objects),
        threads.len()
    );
}

#[test]
fn big_dark_blob_is_a_fill_and_thin_dark_lines_are_runs() {
    let mut c = Canvas::new(700, 400, WHITE);
    c.fill(&rect(40.0, 60.0, 300.0, 340.0), BLACK); // 260 x 280 px blob
    for k in 0..6 {
        let y = 80.0 + k as f64 * 45.0;
        c.fill(
            &polyline_stroke(vec![(360.0, y), (450.0, y + 20.0), (540.0, y), (640.0, y + 20.0)], 2.0),
            BLACK,
        );
    }
    let o = AutoDigitizeOptions { line_art: LineArtMode::On, ..illustration(100.0) };
    let (objects, threads) = auto_digitize(&c.png(), &o).unwrap();
    assert_eq!(threads.len(), 1, "{threads:?}");
    let fills: Vec<&Object> = objects.iter().filter(|o| is_fill(o)).collect();
    assert_eq!(fills.len(), 1, "the blob is one fill: {objects:#?}");
    let b = path_of(fills[0]).bounds();
    assert!(b.width() > 35.0 && b.height() > 38.0, "blob size {b:?}");
    let runs: Vec<&Object> = objects.iter().filter(|o| is_run(o)).collect();
    assert_eq!(runs.len(), 6, "six zig-zag lines as runs");
    assert!(objects.iter().all(|o| !matches!(o.shape, Shape::Column { .. })), "no columns");
}

#[test]
fn contours_are_one_contrasting_block_and_shared_edges_are_stitched_once() {
    // Red | blue squares sharing an edge, 400 px = 40 mm wide.
    let mut c = Canvas::new(440, 240, WHITE);
    c.fill(&rect(20.0, 20.0, 220.0, 220.0), RED);
    c.fill(&rect(220.0, 20.0, 420.0, 220.0), BLUE);
    let o = AutoDigitizeOptions { width_mm: 40.0, outlines: true, ..AutoDigitizeOptions::default() };
    let (objects, threads) = auto_digitize(&c.png(), &o).unwrap();
    let contours: Vec<usize> = (0..objects.len()).filter(|&i| objects[i].name.ends_with("contour")).collect();
    assert!(!contours.is_empty(), "{objects:#?}");
    // One thread for all contours, contrasting (#1b1b1b by default), sewn last as one block.
    let t = objects[contours[0]].thread;
    assert!(contours.iter().all(|&i| objects[i].thread == t));
    assert_eq!(threads[t].color, Rgb::new(0x1b, 0x1b, 0x1b));
    assert!(objects.iter().filter(|o| !o.name.ends_with("contour")).all(|o| o.thread != t));
    assert_eq!(*contours.last().unwrap(), objects.len() - 1);
    assert_eq!(contours.len(), contours.last().unwrap() - contours[0] + 1, "contiguous block");
    assert!(matches!(&objects[contours[0]].stitch, StitchKind::Run(r) if r.repeats == 3), "bean by default");
    // Outer rectangle 2 × (40 + 20) = 120 mm + the shared edge once (20 mm).
    let total: f64 = contours.iter().map(|&i| length(&objects[i])).sum();
    assert!((total - 140.0).abs() < 8.0, "contour length {total} (shared edge once)");

    // Satin contour of the requested width and color.
    let o = AutoDigitizeOptions {
        outline_style: OutlineStyle::Satin,
        outline_width_mm: 1.2,
        outline_color: Some(Rgb::new(0, 0, 128)),
        ..o
    };
    let (objects, threads) = auto_digitize(&c.png(), &o).unwrap();
    let c0 = objects.iter().find(|o| o.name.ends_with("contour")).unwrap();
    assert!(matches!(&c0.stitch, StitchKind::Satin(s) if s.centre_line && (s.width - 1.2).abs() < 1e-9));
    assert_eq!(threads[c0.thread].color, Rgb::new(0, 0, 128));
}

#[test]
fn scattered_same_color_details_are_one_color_block_each() {
    // 6 × 6 dots in three interleaved colors with a thin black ring around each: every color
    // is sewn as one block (no overlap forces a color twice), the line art last.
    let colors = [[220, 40, 40, 255], [40, 160, 60, 255], [40, 80, 220, 255]];
    let mut c = Canvas::new(640, 640, WHITE);
    for gy in 0..6 {
        for gx in 0..6 {
            let (cx, cy) = (70.0 + gx as f64 * 100.0, 70.0 + gy as f64 * 100.0);
            c.fill(&circle(cx, cy, 34.0), colors[(gx + 2 * gy) % 3]);
            c.fill(&ring(cx, cy, 34.0, 37.0), BLACK);
        }
    }
    let (objects, threads) = auto_digitize(&c.png(), &illustration(90.0)).unwrap();
    assert_eq!(threads.len(), 4, "{threads:?}");
    assert_eq!(blocks(&objects), 4, "one block per color");
    assert!(dark(&threads[objects.last().unwrap().thread]), "line art last");
}

#[test]
fn auto_mode_detects_line_art_in_an_illustration() {
    // Lots of thin black strokes over colored areas: auto style picks the line-art path, so
    // the strokes become runs sewn last and the color areas stay whole.
    let mut c = Canvas::new(600, 600, WHITE);
    c.fill(&rect(40.0, 40.0, 300.0, 560.0), [250, 210, 60, 255]);
    c.fill(&rect(300.0, 40.0, 560.0, 560.0), [60, 120, 220, 255]);
    for k in 0..12 {
        let y = 60.0 + k as f64 * 42.0;
        c.fill(&polyline_stroke(vec![(60.0, y), (300.0, y + 15.0), (540.0, y)], 2.0), BLACK);
    }
    c.fill(&ring(300.0, 300.0, 255.0, 259.0), BLACK);
    let (objects, threads) =
        auto_digitize(&c.png(), &AutoDigitizeOptions { width_mm: 60.0, ..AutoDigitizeOptions::default() })
            .unwrap();
    // The strokes cross the ring and each other: one stroke network, so few but long runs.
    let line_mm: f64 = objects.iter().filter(|o| is_run(o) && dark(&threads[o.thread])).map(length).sum();
    // 12 strokes of ~55 mm + the ring (2π · 29.6 mm ≈ 186 mm) ≈ 850 mm.
    assert!(line_mm > 700.0 && line_mm < 1100.0, "strokes as runs: {line_mm} mm");
    // The two colour areas are one fill each (not cut into strips by the strokes).
    assert_eq!(objects.iter().filter(|o| is_fill(o)).count(), 2, "{objects:#?}");
    assert!(blocks(&objects) <= 3, "yellow, blue, black: {} blocks", blocks(&objects));
}

#[test]
fn small_eye_details_are_sewn_on_top_and_layered() {
    // A face (skin disc) with one eye: white 6 × 4 mm, gold iris ⌀ 2.4 mm, black pupil ⌀ 1 mm.
    // 500 px -> 50 mm, 0.1 mm per px.
    let mut c = Canvas::new(520, 520, [0, 0, 0, 0]);
    c.fill(&circle(260.0, 260.0, 250.0), SKIN);
    let eye = polygon(
        (0..48)
            .map(|k| k as f64 / 48.0 * std::f64::consts::TAU)
            .map(|a| (200.0 + 30.0 * a.cos(), 220.0 + 20.0 * a.sin()))
            .collect(),
    );
    c.fill(&eye, WHITE);
    c.fill(&circle(205.0, 220.0, 12.0), [220, 160, 30, 255]);
    c.fill(&circle(205.0, 220.0, 5.0), BLACK);
    let o = AutoDigitizeOptions { max_colors: 6, ..illustration(50.0) };
    let (objects, threads) = auto_digitize(&c.png(), &o).unwrap();
    let find = |pred: &dyn Fn(Rgb) -> bool| -> usize {
        objects.iter().position(|o| pred(threads[o.thread].color)).unwrap_or_else(|| panic!("{threads:?}"))
    };
    let skin = find(&|c| c.r > 240 && c.g > 190 && c.b < 200);
    let white = find(&|c| c.r > 240 && c.g > 240 && c.b > 240);
    let gold = find(&|c| c.r > 180 && c.g > 120 && c.g < 190 && c.b < 90);
    let pupil = find(&|c| c.r < 60 && c.g < 60 && c.b < 60);
    assert!(skin < white && white < gold && gold < pupil, "order {skin} {white} {gold} {pupil}");
    // The iris continues under the pupil (no hole), so its ring keeps its width.
    assert_eq!(path_of(&objects[gold]).subpaths.len(), 1);
    assert_eq!(blocks(&objects), threads.len(), "one block per color");
}

#[test]
fn contours_cover_a_picture_with_many_junctions() {
    // A brick wall in three colors: every joint is a T junction (far more branch ends than a
    // single stroke network pairs up); every boundary still gets its contour.
    let colors = [RED, BLUE, GREEN];
    let (bw, bh) = (60.0, 30.0);
    let mut c = Canvas::new(640, 340, WHITE);
    for row in 0..10 {
        let off = if row % 2 == 0 { 0.0 } else { bw / 2.0 };
        for k in -1..11 {
            let x0 = (20.0 + off + k as f64 * bw).max(20.0);
            let x1 = (20.0 + off + (k + 1) as f64 * bw).min(620.0);
            if x1 <= x0 {
                continue;
            }
            let y0 = 20.0 + row as f64 * bh;
            c.fill(&rect(x0, y0, x1, y0 + bh), colors[((k + 3 * row) as usize + 3) % 3]);
        }
    }
    let o = AutoDigitizeOptions { width_mm: 60.0, outlines: true, ..AutoDigitizeOptions::default() };
    let (objects, _) = auto_digitize(&c.png(), &o).unwrap();
    let total: f64 = objects.iter().filter(|o| o.name.ends_with("contour")).map(length).sum();
    // Silhouette 2 × (60 + 30) = 180 mm; horizontal joints: half of each of the 9 joints
    // separates two colors (the other half is the same color above and below) = 270 mm;
    // vertical joints 10 rows × ~9.5 × 3 mm ≈ 285 mm: ≈ 735 mm.
    assert!(total > 650.0 && total < 820.0, "contour length {total}");
}

#[test]
fn options_serde_names_and_defaults() {
    let o: AutoDigitizeOptions = serde_json::from_str("{}").unwrap();
    assert_eq!(o.style, DigitizeStyle::Auto);
    assert_eq!(o.line_art, LineArtMode::Auto);
    assert!(!o.outlines);
    assert_eq!(o.outline_color, None);
    assert_eq!(o.outline_style, OutlineStyle::Bean);
    assert_eq!(o.outline_width_mm, 0.9);
    let o: AutoDigitizeOptions = serde_json::from_str(
        r##"{"style":"illustration","line_art":"off","outlines":true,"outline_color":"#102030",
            "outline_style":"satin","outline_width_mm":1.2}"##,
    )
    .unwrap();
    assert_eq!(o.style, DigitizeStyle::Illustration);
    assert_eq!(o.line_art, LineArtMode::Off);
    assert_eq!(o.outline_color, Some(Rgb::new(0x10, 0x20, 0x30)));
    assert_eq!(o.outline_style, OutlineStyle::Satin);
    for (s, v) in
        [("logo", DigitizeStyle::Logo), ("photo", DigitizeStyle::Photo), ("auto", DigitizeStyle::Auto)]
    {
        let o: AutoDigitizeOptions = serde_json::from_str(&format!(r#"{{"style":"{s}"}}"#)).unwrap();
        assert_eq!(o.style, v);
    }
    for (s, v) in [("run", OutlineStyle::Run), ("bean", OutlineStyle::Bean)] {
        let o: AutoDigitizeOptions = serde_json::from_str(&format!(r#"{{"outline_style":"{s}"}}"#)).unwrap();
        assert_eq!(o.outline_style, v);
    }
    let on: AutoDigitizeOptions = serde_json::from_str(r#"{"line_art":"on"}"#).unwrap();
    assert_eq!(on.line_art, LineArtMode::On);
}
