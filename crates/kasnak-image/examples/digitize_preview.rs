//! Visual review tool for auto-digitizing: digitizes an image and writes an SVG and a PNG
//! preview of the resulting objects (never commit the outputs).
//!
//! ```text
//! cargo run -p kasnak-image --release --example digitize_preview -- <image> [options]
//! cargo run -p kasnak-image --release --example digitize_preview -- --synthetic [options]
//! cargo run -p kasnak-image --release --example digitize_preview -- --write-samples <dir>
//!
//! options: --width MM  --colors N  --detail D  --min-region MM2  --outlines  --keep-bg  --out DIR
//!          --brightness B  --contrast C  --sharpen S  --chart ID
//! cargo run -p kasnak-image --release --example digitize_preview -- --write-messy <dir>
//! (writes "messy" JPEG versions of the synthetic logos: faded, blurred, noisy, q30)
//! ```
//! Default output directory: `<workspace>/target-image/auto-digitize/`.

#[path = "../tests/support/mod.rs"]
mod support;

use image::{Rgba, RgbaImage};
use kasnak_core::{Object, Path, Point, Rect, Shape, StitchKind, Thread};
use kasnak_image::{AutoDigitizeOptions, analyze_image, auto_digitize};
use std::path::PathBuf;
use std::time::Instant;
use support::*;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut opts = AutoDigitizeOptions::default();
    let mut scale = 8.0;
    let mut out_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("target-image")
        .join("auto-digitize");
    let mut inputs: Vec<(String, Vec<u8>)> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        let mut val = || {
            i += 1;
            args.get(i).cloned().unwrap_or_default()
        };
        match a {
            "--width" => opts.width_mm = val().parse().expect("width"),
            "--colors" => opts.max_colors = val().parse().expect("colors"),
            "--detail" => opts.detail = val().parse().expect("detail"),
            "--min-region" => opts.min_region_mm2 = val().parse().expect("min region"),
            "--outlines" => opts.outlines = true,
            "--keep-bg" => opts.remove_background = false,
            "--scale" => scale = val().parse().expect("px per mm"),
            "--line-art" => {
                opts.line_art = serde_json::from_str(&format!("\"{}\"", val())).expect("auto|on|off")
            }
            "--style" => opts.style = serde_json::from_str(&format!("\"{}\"", val())).expect("style"),
            "--brightness" => opts.brightness = val().parse().expect("brightness"),
            "--contrast" => opts.contrast = val().parse().expect("contrast"),
            "--sharpen" => opts.sharpen = val().parse().expect("sharpen"),
            "--chart" => opts.thread_chart = Some(val()),
            "--write-messy" => {
                let dir = PathBuf::from(val());
                std::fs::create_dir_all(&dir).expect("create dir");
                for (name, c) in
                    [("messy_complex_logo.jpg", complex_logo(800)), ("messy_badge_logo.jpg", badge_logo(800))]
                {
                    std::fs::write(dir.join(name), messy(&c, 0.45, 2, 7, 30)).expect("write");
                    println!("wrote {}", dir.join(name).display());
                }
                return;
            }
            "--out" => out_dir = PathBuf::from(val()),
            "--synthetic" => inputs.extend(synthetic()),
            "--stress" => inputs.push(("photo_like.jpg".to_string(), photo_like(1200, 900).jpeg(85))),
            "--write-samples" => {
                let dir = PathBuf::from(val());
                std::fs::create_dir_all(&dir).expect("create sample dir");
                for (name, bytes) in synthetic() {
                    std::fs::write(dir.join(&name), bytes).expect("write sample");
                    println!("wrote {}", dir.join(&name).display());
                }
                return;
            }
            path => {
                let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("read {path}: {e}"));
                let name = PathBuf::from(path)
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                inputs.push((name, bytes));
            }
        }
        i += 1;
    }
    if inputs.is_empty() {
        eprintln!(
            "usage: digitize_preview <image>|--synthetic|--write-samples DIR [--width MM] [--colors N] [--detail D] [--outlines] [--keep-bg] [--out DIR]"
        );
        std::process::exit(2);
    }
    std::fs::create_dir_all(&out_dir).expect("create output dir");
    for (name, bytes) in inputs {
        let stem = name.rsplit_once('.').map(|(s, _)| s.to_string()).unwrap_or(name.clone());
        if let Ok(info) = analyze_image(&bytes) {
            println!(
                "== {name}: {}x{} px, bg {:?}, transparency {}, suggested {} colors {:?}",
                info.width_px,
                info.height_px,
                info.background.map(|c| c.to_hex()),
                info.has_transparency,
                info.suggested_colors,
                info.palette.iter().map(|c| c.to_hex()).collect::<Vec<_>>()
            );
        }
        let t = Instant::now();
        match auto_digitize(&bytes, &opts) {
            Ok((objects, threads)) => {
                let ms = t.elapsed().as_secs_f64() * 1000.0;
                let b = bounds(&objects);
                println!(
                    "   {} objects, {} threads in {ms:.0} ms, size {:.1} x {:.1} mm, centre ({:.2}, {:.2})",
                    objects.len(),
                    threads.len(),
                    b.width(),
                    b.height(),
                    b.center().x,
                    b.center().y
                );
                for (k, o) in objects.iter().enumerate() {
                    let Some(path) = display_path(o) else { continue };
                    let nodes: usize = path.subpaths.iter().map(|s| s.nodes.len()).sum();
                    let flat_len: f64 = path.flatten(0.05).iter().map(|p| p.length()).sum();
                    let bb = path.bounds();
                    let extra = format!("len {flat_len:.1} bbox {:.1}x{:.1} ", bb.width(), bb.height())
                        + &match &o.stitch {
                            StitchKind::Fill(f) => format!("angle {}", f.angle_deg),
                            StitchKind::Satin(s) => format!("width {}", s.width),
                            StitchKind::Run(r) => format!("repeats {}", r.repeats),
                            _ => String::new(),
                        };
                    println!(
                        "   {k:3} {:<20} thread {} ({}) subpaths {} nodes {nodes} {extra}",
                        o.name,
                        o.thread,
                        threads[o.thread].color,
                        path.subpaths.len()
                    );
                }
                std::fs::write(out_dir.join(format!("{stem}.svg")), svg(&objects, &threads))
                    .expect("write svg");
                render_png(&objects, &threads, scale)
                    .save(out_dir.join(format!("{stem}.preview.png")))
                    .expect("png");
                std::fs::write(
                    out_dir.join(format!("{stem}.src.{}", name.rsplit('.').next().unwrap_or("png"))),
                    &bytes,
                )
                .expect("write source");
            }
            Err(e) => println!("   error: {e}"),
        }
    }
    println!("output: {}", out_dir.display());
}

fn synthetic() -> Vec<(String, Vec<u8>)> {
    let mut v = Vec::new();
    let mut c = Canvas::new(400, 400, WHITE);
    c.fill(&circle(200.0, 200.0, 150.0), RED);
    v.push(("red_circle.png".to_string(), c.png()));
    let mut c = Canvas::new(400, 400, WHITE);
    c.fill(&ring(200.0, 200.0, 90.0, 150.0), BLUE);
    v.push(("blue_ring.png".to_string(), c.png()));
    v.push(("badge_logo.png".to_string(), badge_logo(500).png()));
    v.push(("badge_logo.jpg".to_string(), badge_logo(500).jpeg(70)));
    v.push(("complex_logo.png".to_string(), complex_logo(800).png()));
    v.push(("complex_logo.jpg".to_string(), complex_logo(800).jpeg(80)));
    let mut c = Canvas::new(600, 300, WHITE);
    c.fill(&stroke(50.0, 80.0, 550.0, 80.0, 15.0), BLACK);
    c.fill(&polyline_stroke(vec![(50.0, 200.0), (200.0, 260.0), (350.0, 170.0), (550.0, 230.0)], 4.0), BLACK);
    v.push(("lines.png".to_string(), c.png()));
    let mut c = Canvas::new(300, 300, CLEAR);
    let heart: Vec<(f64, f64)> = (0..200)
        .map(|i| {
            let t = i as f64 / 200.0 * std::f64::consts::TAU;
            let x = 16.0 * t.sin().powi(3);
            let y = 13.0 * t.cos() - 5.0 * (2.0 * t).cos() - 2.0 * (3.0 * t).cos() - (4.0 * t).cos();
            (150.0 + x * 8.0, 140.0 - y * 8.0)
        })
        .collect();
    c.fill(&polygon(heart), RED);
    c.fill(&circle(110.0, 110.0, 20.0), WHITE);
    v.push(("transparent_heart.png".to_string(), c.png()));
    v.push(("cartoon_face.png".to_string(), cartoon_face(600).png()));
    v.push(("letters.png".to_string(), letters().png()));
    v
}

/// Cartoon style: yellow face with a black outline, eyes and a smile.
fn cartoon_face(size: u32) -> Canvas {
    let s = size as f64;
    let mut c = Canvas::new(size, size, WHITE);
    c.fill(&circle(s / 2.0, s / 2.0, s * 0.45), BLACK);
    c.fill(&circle(s / 2.0, s / 2.0, s * 0.435), YELLOW);
    c.fill(&circle(s * 0.36, s * 0.4, s * 0.05), BLACK);
    c.fill(&circle(s * 0.64, s * 0.4, s * 0.05), BLACK);
    let smile: Vec<(f64, f64)> = (0..=20)
        .map(|i| {
            let a = std::f64::consts::PI * (0.15 + 0.7 * i as f64 / 20.0);
            (s / 2.0 + s * 0.25 * a.cos(), s * 0.52 + s * 0.2 * a.sin())
        })
        .collect();
    c.fill(&polyline_stroke(smile, s * 0.012), BLACK);
    c.fill(&circle(s * 0.25, s * 0.6, s * 0.06), [240, 120, 120, 255]);
    c.fill(&circle(s * 0.75, s * 0.6, s * 0.06), [240, 120, 120, 255]);
    c
}

/// Letter-like strokes ("KA" with a bar) in two colors.
fn letters() -> Canvas {
    let mut c = Canvas::new(700, 300, WHITE);
    let hw = 14.0;
    // K
    c.fill(&stroke(60.0, 40.0, 60.0, 260.0, hw), NAVY);
    c.fill(&stroke(60.0, 160.0, 200.0, 40.0, hw), NAVY);
    c.fill(&stroke(95.0, 130.0, 200.0, 260.0, hw), NAVY);
    // A
    c.fill(&stroke(250.0, 260.0, 330.0, 40.0, hw), NAVY);
    c.fill(&stroke(330.0, 40.0, 410.0, 260.0, hw), NAVY);
    c.fill(&stroke(282.0, 180.0, 378.0, 180.0, hw * 0.8), NAVY);
    // Underline and a dot
    c.fill(&rect(460.0, 200.0, 660.0, 260.0), RED);
    c.fill(&circle(560.0, 100.0, 60.0), RED);
    c
}

/// A busy, photo-like image: smooth gradients, noise and soft shapes.
fn photo_like(w: u32, h: u32) -> Canvas {
    let mut c = Canvas::new(w, h, WHITE);
    let mut seed = 0x1234_5678u32;
    for y in 0..h {
        for x in 0..w {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let n = (seed % 21) as f64 - 10.0;
            let fx = x as f64 / w as f64;
            let fy = y as f64 / h as f64;
            let r = 120.0 + 100.0 * (fx * 6.0).sin() + n;
            let g = 140.0 + 80.0 * (fy * 5.0 + fx * 2.0).cos() + n;
            let b = 160.0 + 70.0 * ((fx - fy) * 4.0).sin() + n;
            c.img.put_pixel(
                x,
                y,
                image::Rgba([
                    r.clamp(0.0, 255.0) as u8,
                    g.clamp(0.0, 255.0) as u8,
                    b.clamp(0.0, 255.0) as u8,
                    255,
                ]),
            );
        }
    }
    let (wf, hf) = (w as f64, h as f64);
    c.fill(&circle(wf * 0.3, hf * 0.4, hf * 0.2), [200, 60, 40, 255]);
    c.fill(&star(wf * 0.7, hf * 0.6, hf * 0.25, hf * 0.1, 7), [20, 40, 120, 255]);
    c
}

/// Outline to draw for an object: its path, or for a satin column the area between the rails.
fn display_path(o: &Object) -> Option<Path> {
    match &o.shape {
        Shape::Path { path } => Some(path.clone()),
        Shape::Column { rail_a, rail_b, .. } => {
            let a = rail_a.flatten(0.02).into_iter().next()?;
            let b = rail_b.flatten(0.02).into_iter().next()?;
            if a.closed && b.closed {
                let mut p = Path::polyline(&a.points, true);
                p.subpaths.extend(Path::polyline(&b.points, true).subpaths);
                Some(p)
            } else {
                let mut pts = a.points;
                pts.extend(b.points.into_iter().rev());
                Some(Path::polyline(&pts, true))
            }
        }
        _ => None,
    }
}

fn bounds(objects: &[Object]) -> Rect {
    objects.iter().fold(Rect::EMPTY, |r, o| {
        let Some(path) = display_path(o) else { return r };
        // Satin centre-line paths: the column extends half its width around them.
        match &o.stitch {
            StitchKind::Satin(s)
                if matches!(o.shape, Shape::Path { .. }) && (s.centre_line || !path.is_closed()) =>
            {
                r.union(&path.bounds().inflate(s.width / 2.0))
            }
            _ => r.union(&path.bounds()),
        }
    })
}

fn svg_path(path: &Path) -> String {
    let mut d = String::new();
    for sp in &path.subpaths {
        let n = sp.nodes.len();
        if n == 0 {
            continue;
        }
        d += &format!("M{:.3} {:.3}", sp.nodes[0].p.x, sp.nodes[0].p.y);
        let count = if sp.closed { n } else { n - 1 };
        for i in 0..count {
            let a = &sp.nodes[i];
            let b = &sp.nodes[(i + 1) % n];
            if a.h_out.is_none() && b.h_in.is_none() {
                d += &format!("L{:.3} {:.3}", b.p.x, b.p.y);
            } else {
                let c1 = a.h_out.unwrap_or(a.p);
                let c2 = b.h_in.unwrap_or(b.p);
                d += &format!("C{:.3} {:.3} {:.3} {:.3} {:.3} {:.3}", c1.x, c1.y, c2.x, c2.y, b.p.x, b.p.y);
            }
        }
        if sp.closed {
            d += "Z";
        }
    }
    d
}

fn svg(objects: &[Object], threads: &[Thread]) -> String {
    let b = bounds(objects).inflate(2.0);
    let mut s = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"{:.2} {:.2} {:.2} {:.2}\" width=\"{:.0}mm\" height=\"{:.0}mm\">\n<rect x=\"{:.2}\" y=\"{:.2}\" width=\"{:.2}\" height=\"{:.2}\" fill=\"#eeeeee\"/>\n",
        b.min.x,
        b.min.y,
        b.width(),
        b.height(),
        b.width(),
        b.height(),
        b.min.x,
        b.min.y,
        b.width(),
        b.height()
    );
    for o in objects {
        let Some(path) = display_path(o) else { continue };
        let path = &path;
        let color = threads[o.thread].color.to_hex();
        let d = svg_path(path);
        match &o.stitch {
            StitchKind::Satin(sp) if sp.centre_line || !path.is_closed() => {
                s += &format!(
                    "<path d=\"{d}\" fill=\"none\" stroke=\"{color}\" stroke-width=\"{}\" stroke-linejoin=\"round\"><title>{}</title></path>
",
                    sp.width, o.name
                )
            }
            StitchKind::Run(_) => {
                s += &format!(
                    "<path d=\"{d}\" fill=\"none\" stroke=\"{color}\" stroke-width=\"0.35\"><title>{}</title></path>\n",
                    o.name
                )
            }
            _ => {
                s += &format!(
                    "<path d=\"{d}\" fill=\"{color}\" fill-rule=\"evenodd\" stroke=\"#000\" stroke-opacity=\"0.35\" stroke-width=\"0.08\"><title>{}</title></path>\n",
                    o.name
                )
            }
        }
    }
    s += "</svg>\n";
    s
}

/// Rasterise the objects: fills/satins even-odd filled (satins hatched), runs as lines,
/// object boundaries darkened.
fn render_png(objects: &[Object], threads: &[Thread], px_per_mm: f64) -> RgbaImage {
    let b = bounds(objects).inflate(2.0);
    let w = (b.width() * px_per_mm).ceil().max(1.0) as u32;
    let h = (b.height() * px_per_mm).ceil().max(1.0) as u32;
    let mut img = RgbaImage::from_pixel(w, h, Rgba([238, 238, 238, 255]));
    let map = |p: Point| ((p.x - b.min.x) * px_per_mm, (p.y - b.min.y) * px_per_mm);
    for o in objects {
        let Some(path) = display_path(o) else { continue };
        let path = &path;
        let c = threads[o.thread].color;
        let polys: Vec<Vec<(f64, f64)>> =
            path.flatten(0.02).into_iter().map(|pl| pl.points.into_iter().map(map).collect()).collect();
        let is_run = matches!(o.stitch, StitchKind::Run(_));
        let is_satin = matches!(o.stitch, StitchKind::Satin(_));
        // Open satin = centre line: draw the column as a thick line of its width.
        let line_r = match &o.stitch {
            StitchKind::Satin(sp) if sp.centre_line || !path.is_closed() => Some(sp.width / 2.0 * px_per_mm),
            _ => None,
        };
        if !is_run && line_r.is_none() {
            for y in 0..h {
                let fy = y as f64 + 0.5;
                let mut xs: Vec<f64> = Vec::new();
                for poly in &polys {
                    let n = poly.len();
                    for i in 0..n {
                        let (a, bb) = (poly[i], poly[(i + 1) % n]);
                        if (a.1 > fy) != (bb.1 > fy) {
                            xs.push(a.0 + (fy - a.1) / (bb.1 - a.1) * (bb.0 - a.0));
                        }
                    }
                }
                xs.sort_by(f64::total_cmp);
                for pair in xs.chunks(2) {
                    if pair.len() < 2 {
                        continue;
                    }
                    let x0 = pair[0].round().max(0.0) as u32;
                    let x1 = (pair[1].round() as u32).min(w);
                    for x in x0..x1 {
                        let hatch = is_satin && (x + y) % 6 < 2;
                        let k = if hatch { 0.75 } else { 1.0 };
                        img.put_pixel(
                            x,
                            y,
                            Rgba([
                                (c.r as f64 * k) as u8,
                                (c.g as f64 * k) as u8,
                                (c.b as f64 * k) as u8,
                                255,
                            ]),
                        );
                    }
                }
            }
        }
        // Satin columns: show the stitch direction (rails paired by normalised arc length).
        if let Shape::Column { rail_a, rail_b, .. } = &o.shape
            && let (Some(a), Some(b)) =
                (rail_a.flatten(0.02).into_iter().next(), rail_b.flatten(0.02).into_iter().next())
        {
            let at = |pl: &kasnak_core::Polyline, t: f64| -> Point {
                let total = pl.length().max(1e-9);
                let mut s = t * total;
                for w in pl.points.windows(2) {
                    let l = w[0].dist(w[1]);
                    if s <= l {
                        return w[0].lerp(w[1], if l > 0.0 { s / l } else { 0.0 });
                    }
                    s -= l;
                }
                pl.points[pl.points.len() - 1]
            };
            let n = (a.length().max(b.length()) / 1.0).ceil() as usize;
            let dark = if (c.r as u32 + c.g as u32 + c.b as u32) < 180 {
                Rgba([120, 120, 120, 255])
            } else {
                Rgba([(c.r as f64 * 0.6) as u8, (c.g as f64 * 0.6) as u8, (c.b as f64 * 0.6) as u8, 255])
            };
            for k in 0..=n {
                let t = k as f64 / n.max(1) as f64;
                draw_line(&mut img, map(at(&a, t)), map(at(&b, t)), 0.4, dark);
            }
        }
        let (lc, thick) = if let Some(r) = line_r {
            (Rgba([c.r, c.g, c.b, 255]), r)
        } else if is_run {
            (Rgba([c.r, c.g, c.b, 255]), 1.5)
        } else {
            (Rgba([(c.r as f64 * 0.5) as u8, (c.g as f64 * 0.5) as u8, (c.b as f64 * 0.5) as u8, 255]), 0.5)
        };
        for (pl, poly) in path.flatten(0.02).iter().zip(&polys) {
            let n = poly.len();
            let segs = if pl.closed { n } else { n.saturating_sub(1) };
            for i in 0..segs {
                draw_line(&mut img, poly[i], poly[(i + 1) % n], thick, lc);
            }
        }
    }
    img
}

fn draw_line(img: &mut RgbaImage, a: (f64, f64), b: (f64, f64), r: f64, c: Rgba<u8>) {
    let len = (b.0 - a.0).hypot(b.1 - a.1);
    let steps = (len * 2.0).ceil().max(1.0) as usize;
    let ri = r.ceil() as i64;
    for s in 0..=steps {
        let t = s as f64 / steps as f64;
        let (x, y) = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
        for dy in -ri..=ri {
            for dx in -ri..=ri {
                if ((dx * dx + dy * dy) as f64) <= r * r + 0.25 {
                    let (px, py) = (x as i64 + dx, y as i64 + dy);
                    if px >= 0 && py >= 0 && (px as u32) < img.width() && (py as u32) < img.height() {
                        img.put_pixel(px as u32, py as u32, c);
                    }
                }
            }
        }
    }
}
