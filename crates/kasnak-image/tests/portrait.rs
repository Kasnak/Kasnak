//! Portrait (faceless) style: the model on a generated picture (feature `portrait-model`), and a
//! clear error without the model. The pipeline stages after the model are unit-tested on a
//! synthetic class map (`src/portrait.rs`).

use kasnak_image::{AutoDigitizeOptions, DigitizeStyle, auto_digitize, preview_colors};

/// A selfie-like head and shoulders on a light wall: shaded skin with eyes and a mouth, dark
/// hair around the face, a neck and a red top across the bottom.
fn person_png() -> Vec<u8> {
    let (w, h) = (300u32, 400u32);
    let img = image::RgbImage::from_fn(w, h, |x, y| {
        let (x, y) = (x as f64, y as f64);
        let e = |cx: f64, cy: f64, rx: f64, ry: f64| ((x - cx) / rx).powi(2) + ((y - cy) / ry).powi(2);
        let shade = |c: [f64; 3], k: f64| image::Rgb(c.map(|v| (v * k).clamp(0.0, 255.0) as u8));
        // Light from the upper left.
        let light = 1.05 - 0.25 * ((x - 100.0) / 300.0 + (y - 80.0) / 400.0);
        let face = e(150.0, 165.0, 62.0, 82.0);
        let hair = e(150.0, 150.0, 84.0, 110.0);
        let shoulders = e(150.0, 420.0, 170.0, 110.0);
        let neck = (122.0..178.0).contains(&x) && (220.0..320.0).contains(&y);
        if face <= 1.0 {
            if e(126.0, 150.0, 10.0, 6.0) <= 1.0 || e(174.0, 150.0, 10.0, 6.0) <= 1.0 {
                return shade([60.0, 40.0, 35.0], 1.0);
            }
            if e(150.0, 205.0, 18.0, 6.0) <= 1.0 {
                return shade([170.0, 80.0, 80.0], 1.0);
            }
            return shade([226.0, 180.0, 150.0], light * (1.0 - 0.15 * face));
        }
        if hair <= 1.0 && y < 230.0 {
            return shade([50.0, 35.0, 28.0], 0.9 + 0.2 * (1.0 - hair));
        }
        if shoulders <= 1.0 {
            return shade([200.0, 45.0, 50.0], light * (1.0 - 0.2 * shoulders));
        }
        if neck {
            return shade([210.0, 160.0, 132.0], light * 0.92);
        }
        shade([232.0, 230.0, 224.0], 1.0 - 0.05 * (y / 400.0))
    });
    let mut png = Vec::new();
    img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    png
}

fn portrait() -> AutoDigitizeOptions {
    AutoDigitizeOptions {
        style: DigitizeStyle::Portrait,
        max_colors: 0,
        height_mm: Some(90.0),
        ..Default::default()
    }
}

#[cfg(not(feature = "portrait-model"))]
#[test]
fn portrait_needs_the_model() {
    let png = person_png();
    for err in [
        auto_digitize(&png, &portrait()).unwrap_err().to_string(),
        preview_colors(&png, &portrait()).unwrap_err().to_string(),
    ] {
        assert!(err.contains("Portrait") && err.contains("desktop app"), "{err}");
    }
}

#[cfg(feature = "portrait-model")]
#[test]
fn model_finds_the_person() {
    use std::collections::BTreeSet;
    let png = person_png();
    let t = std::time::Instant::now();
    let classes = kasnak_image::portrait_classes(&png).unwrap();
    let elapsed = t.elapsed();
    assert_eq!(classes.len(), 256 * 256);
    let present: BTreeSet<u8> = classes.iter().copied().collect();
    assert!(present.iter().all(|&c| c < 6), "{present:?}");
    let mut hist = [0usize; 6];
    for &c in &classes {
        hist[c as usize] += 1;
    }
    eprintln!("classes {hist:?}");
    // The wall is background; a person fills a good part of the frame, with skin and clothes.
    assert_eq!(classes[5 * 256 + 5], 0);
    assert!(hist[0] < classes.len() * 85 / 100, "{hist:?}");
    assert!(hist[2] + hist[3] > 0 && hist[4] > 0, "{hist:?}");
    eprintln!("portrait model: {elapsed:?} (load and first run)");
    assert!(elapsed.as_secs() < 30);

    let (objects, threads) = auto_digitize(&png, &portrait()).unwrap();
    assert!(!objects.is_empty() && threads.len() <= 7, "{threads:?}");
    let ys: Vec<f64> = objects
        .iter()
        .filter_map(|o| match &o.shape {
            kasnak_core::Shape::Path { path } => {
                Some(path.subpaths.iter().flat_map(|s| s.nodes.iter().map(|n| n.p.y)))
            }
            _ => None,
        })
        .flatten()
        .collect();
    let height = ys.iter().copied().fold(f64::MIN, f64::max) - ys.iter().copied().fold(f64::MAX, f64::min);
    assert!((height - 90.0).abs() < 3.0, "height {height}");
    let p = preview_colors(&png, &portrait()).unwrap();
    assert!(
        p.palette.len() >= 3 && p.width_px < p.height_px,
        "{:?} {}x{}",
        p.palette,
        p.width_px,
        p.height_px
    );
}

#[test]
fn portrait_option_names_match_the_typescript_contract() {
    // packages/engine-api/src/types.ts: style 'portrait', height_mm.
    let o: AutoDigitizeOptions = serde_json::from_str(r#"{"style":"portrait","height_mm":90}"#).unwrap();
    assert_eq!((o.style, o.height_mm), (DigitizeStyle::Portrait, Some(90.0)));
    let o: AutoDigitizeOptions = serde_json::from_str(r#"{"height_mm":null}"#).unwrap();
    assert_eq!(o, AutoDigitizeOptions::default());
}
