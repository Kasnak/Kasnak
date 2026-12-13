//! Portrait (faceless) benchmark on real photos (not run by default; the photos are never
//! committed). For every `.jpg` / `.jpeg` / `.png` in `$KASNAK_PORTRAIT_BENCH/photos`: auto-digitize
//! with the Portrait style through the engine (layer cap included), then write to
//! `$KASNAK_PORTRAIT_BENCH/out`: `<name>.png` (realistic stitch preview), `<name>.kas`,
//! `<name>.flat.png` (flat threads), `<name>.classes.png` (the model's classes) and `contact.png` (every photo next to its preview).
//! Prints inference ms (model only), total ms (the whole auto-digitize), threads, stitches and the
//! most thread layers in a 1 mm cell.
//!
//! `KASNAK_PORTRAIT_SHEET_SKIP` (';'-separated file stems) leaves photos out of the contact sheet
//! (their numbers are still printed).
//!
//! `KASNAK_PORTRAIT_BENCH=D:/KasnakBench/portrait cargo test -p kasnak-engine --features portrait-model --release --test portrait_bench -- --ignored --nocapture`
#![cfg(feature = "portrait-model")]

use image::{Rgba, RgbaImage, imageops};
use kasnak_engine::core::Rgb;
use kasnak_engine::{AutoDigitizeOptions, Engine, RenderOptions};
use std::path::PathBuf;
use std::time::Instant;

const CELL: (u32, u32) = (300, 400);

fn fit(img: &RgbaImage) -> RgbaImage {
    let s = (CELL.0 as f64 / img.width() as f64).min(CELL.1 as f64 / img.height() as f64);
    let (w, h) = (((img.width() as f64 * s) as u32).max(1), ((img.height() as f64 * s) as u32).max(1));
    imageops::resize(img, w, h, imageops::FilterType::Triangle)
}

#[test]
#[ignore]
fn portrait_bench() {
    let Ok(dir) = std::env::var("KASNAK_PORTRAIT_BENCH") else {
        eprintln!("set KASNAK_PORTRAIT_BENCH to a folder with photos/ (out/ is written)");
        return;
    };
    let dir = PathBuf::from(dir);
    let out = dir.join("out");
    std::fs::create_dir_all(&out).unwrap();
    let mut photos: Vec<PathBuf> = std::fs::read_dir(dir.join("photos"))
        .unwrap()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.extension().is_some_and(|e| {
                ["jpg", "jpeg", "png"].contains(&e.to_ascii_lowercase().to_str().unwrap_or(""))
            })
        })
        .collect();
    photos.sort();
    // Model load (once per process).
    let t = Instant::now();
    let warm = image::RgbImage::from_pixel(64, 64, image::Rgb([200, 200, 200]));
    let mut png = Vec::new();
    warm.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    kasnak_image::portrait_classes(&png).unwrap();
    println!("model load + first run: {} ms", t.elapsed().as_millis());
    println!("| photo | inference ms | total ms | threads | stitches | layer max | 7+ spots |");
    println!("|---|---:|---:|---:|---:|---:|---:|");
    let mut pairs: Vec<(RgbaImage, RgbaImage)> = Vec::new();
    let skip: Vec<String> = std::env::var("KASNAK_PORTRAIT_SHEET_SKIP")
        .unwrap_or_default()
        .split(';')
        .map(|s| s.trim().to_string())
        .collect();
    for path in &photos {
        let name = path.file_stem().unwrap().to_string_lossy().to_string();
        let bytes = std::fs::read(path).unwrap();
        let mut e = Engine::new();
        let options = AutoDigitizeOptions {
            style: kasnak_image::DigitizeStyle::Portrait,
            max_colors: 0,
            height_mm: Some(90.0),
            ..Default::default()
        };
        let t = Instant::now();
        let result = e.auto_digitize(&bytes, &options);
        let total = t.elapsed().as_millis();
        if let Err(err) = result {
            println!("| {name} | – | {total} | error: {err} | | | |");
            continue;
        }
        let t = Instant::now();
        let classes = kasnak_image::portrait_classes(&bytes).unwrap();
        let t_classes = t.elapsed().as_millis();
        let t = Instant::now();
        let (w, h, rgba) = kasnak_image::decode_rgba(&bytes).unwrap();
        let t_decode = t.elapsed().as_millis();
        let stats = e.stats().unwrap();
        let layers = e.density_grid(1.0).unwrap().layers.iter().copied().max().unwrap_or(0);
        let spots = e.thread_stacks().unwrap().len();
        println!(
            "| {name} | {} | {total} | {} | {} | {layers} | {spots} |",
            t_classes.saturating_sub(t_decode),
            stats.distinct_threads,
            stats.stitch_count
        );
        std::fs::write(out.join(format!("{name}.kas")), e.save_kas().unwrap()).unwrap();
        let preview = e
            .render_png(&RenderOptions {
                width_px: 3 * CELL.0,
                height_px: 3 * CELL.1,
                background: Some(Rgb::new(250, 248, 244)),
                realistic: true,
                padding_px: 24,
                ..Default::default()
            })
            .unwrap();
        std::fs::write(out.join(format!("{name}.png")), &preview).unwrap();
        // Flat threads: tells colour areas from the realistic render's thread sheen.
        let flat = RenderOptions {
            width_px: 3 * CELL.0,
            height_px: 3 * CELL.1,
            realistic: false,
            padding_px: 24,
            ..Default::default()
        };
        std::fs::write(out.join(format!("{name}.flat.png")), e.render_png(&flat).unwrap()).unwrap();
        // The model's classes, coloured.
        let palette =
            [[245, 245, 245], [40, 30, 25], [230, 180, 150], [250, 210, 120], [60, 110, 200], [200, 60, 160]];
        let side = (classes.len() as f64).sqrt() as u32;
        let cls_img = RgbaImage::from_fn(side, side, |x, y| {
            let c = palette[classes[(y * side + x) as usize] as usize % 6];
            Rgba([c[0], c[1], c[2], 255])
        });
        let cls_img = imageops::resize(
            &cls_img,
            w.min(4 * side),
            (h as f64 * w.min(4 * side) as f64 / w as f64) as u32,
            imageops::FilterType::Nearest,
        );
        cls_img.save(out.join(format!("{name}.classes.png"))).unwrap();
        let photo = RgbaImage::from_raw(w, h, rgba).unwrap();
        if !skip.iter().any(|s| s == &name) {
            pairs.push((fit(&photo), fit(&image::load_from_memory(&preview).unwrap().to_rgba8())));
        }
    }
    // Contact sheet: three photo + preview pairs per row.
    let cols = 3u32;
    let rows = (pairs.len() as u32).div_ceil(cols).max(1);
    let mut sheet = RgbaImage::from_pixel(cols * 2 * CELL.0, rows * CELL.1, Rgba([255, 255, 255, 255]));
    for (k, (photo, preview)) in pairs.iter().enumerate() {
        let (cx, cy) = ((k as u32 % cols) * 2 * CELL.0, (k as u32 / cols) * CELL.1);
        imageops::overlay(
            &mut sheet,
            photo,
            (cx + (CELL.0 - photo.width()) / 2) as i64,
            (cy + (CELL.1 - photo.height()) / 2) as i64,
        );
        imageops::overlay(
            &mut sheet,
            preview,
            (cx + CELL.0 + (CELL.0 - preview.width()) / 2) as i64,
            (cy + (CELL.1 - preview.height()) / 2) as i64,
        );
    }
    sheet.save(out.join("contact.png")).unwrap();
    println!("contact sheet: {}", out.join("contact.png").display());
}
