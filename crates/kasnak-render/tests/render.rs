//! Integration tests for PNG rendering.
//!
//! Set `KASNAK_RENDER_OUT=<dir>` to also write the rendered images for visual inspection.

use kasnak_core::{CmdKind, Point, Rect, Rgb, StitchCmd, StitchPattern, Thread};
use kasnak_render::{RenderOptions, encode_png, render_png, render_rgba, render_rgba_region};

const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";

fn cmd(x: f64, y: f64, kind: CmdKind) -> StitchCmd {
    StitchCmd::new(x, y, kind)
}

/// A satin column along an arc (zig-zag between an inner and an outer rail).
fn satin_arc(out: &mut Vec<StitchCmd>, cx: f64, cy: f64, r_in: f64, r_out: f64, a0: f64, a1: f64) {
    let mid = (r_in + r_out) / 2.0;
    let steps = ((a1 - a0).abs() * mid / 0.4).ceil() as usize;
    for i in 0..=steps {
        let a = a0 + (a1 - a0) * i as f64 / steps as f64;
        let r = if i % 2 == 0 { r_in } else { r_out };
        out.push(cmd(cx + r * a.cos(), cy + r * a.sin(), CmdKind::Stitch));
    }
}

/// Tatami-like fill of a rectangle with rows at `angle` (radians), 0.4 mm apart.
fn fill_rect(out: &mut Vec<StitchCmd>, x0: f64, y0: f64, w: f64, h: f64, angle: f64) {
    let (s, c) = angle.sin_cos();
    let (cx, cy) = (x0 + w / 2.0, y0 + h / 2.0);
    let half = (w * w + h * h).sqrt() / 2.0;
    let mut row = 0;
    let mut v = -half;
    while v <= half {
        // Points along the row direction, clipped to the rectangle.
        let mut pts = Vec::new();
        let mut u = -half;
        let offset = (row % 4) as f64 * 0.9;
        u += offset;
        while u <= half {
            let x = cx + u * c - v * s;
            let y = cy + u * s + v * c;
            if x >= x0 && x <= x0 + w && y >= y0 && y <= y0 + h {
                pts.push((x, y));
            }
            u += 3.5;
        }
        if row % 2 == 1 {
            pts.reverse();
        }
        for (x, y) in pts {
            out.push(cmd(x, y, CmdKind::Stitch));
        }
        v += 0.4;
        row += 1;
    }
}

fn sample_pattern() -> StitchPattern {
    let mut c = Vec::new();
    c.push(cmd(-20.0, -10.0, CmdKind::Jump));
    fill_rect(&mut c, -20.0, -10.0, 25.0, 18.0, 0.6);
    c.push(cmd(0.0, 0.0, CmdKind::Trim));
    c.push(cmd(0.0, 0.0, CmdKind::ColorChange));
    c.push(cmd(15.0, 0.0, CmdKind::Jump));
    satin_arc(&mut c, 15.0, 5.0, 6.0, 10.0, -1.4, 2.6);
    c.push(cmd(0.0, 0.0, CmdKind::Trim));
    c.push(cmd(0.0, 0.0, CmdKind::ColorChange));
    c.push(cmd(-15.0, 12.0, CmdKind::Jump));
    for i in 0..=120 {
        let a = i as f64 / 120.0 * std::f64::consts::TAU;
        c.push(cmd(-15.0 + 8.0 * a.cos(), 12.0 + 4.0 * a.sin(), CmdKind::Stitch));
    }
    c.push(cmd(-5.0, 18.0, CmdKind::Stitch));
    c.push(cmd(0.0, 0.0, CmdKind::End));
    StitchPattern {
        commands: c,
        threads: vec![
            Thread::new(Rgb::new(0x00, 0x47, 0xab), "Blue"),
            Thread::new(Rgb::new(0xff, 0xcd, 0x00), "Yellow"),
            Thread::new(Rgb::new(0xc8, 0x10, 0x2e), "Red"),
        ],
        name: "sample".into(),
    }
}

fn maybe_write(name: &str, png: &[u8]) {
    if let Ok(dir) = std::env::var("KASNAK_RENDER_OUT") {
        let _ = std::fs::write(std::path::Path::new(&dir).join(name), png);
    }
}

/// Width and height from the IHDR chunk, plus the PNG color type.
fn png_info(png: &[u8]) -> (u32, u32, u8) {
    assert!(png.starts_with(PNG_SIGNATURE));
    assert_eq!(&png[12..16], b"IHDR");
    let w = u32::from_be_bytes(png[16..20].try_into().unwrap());
    let h = u32::from_be_bytes(png[20..24].try_into().unwrap());
    (w, h, png[25])
}

#[test]
fn png_has_signature_and_requested_size() {
    let p = sample_pattern();
    for (w, h) in [(800, 800), (320, 200), (64, 300), (1, 1)] {
        for realistic in [false, true] {
            let opts = RenderOptions { width_px: w, height_px: h, realistic, ..Default::default() };
            let png = render_png(&p, &opts).unwrap();
            let (pw, ph, color_type) = png_info(&png);
            assert_eq!((pw, ph), (w, h));
            assert_eq!(color_type, 2, "opaque background → RGB");
            maybe_write(&format!("sample_{w}x{h}_{}.png", if realistic { "real" } else { "flat" }), &png);
        }
    }
    let opts = RenderOptions { show_jumps: true, realistic: false, ..Default::default() };
    maybe_write("sample_jumps_flat.png", &render_png(&p, &opts).unwrap());
    let opts = RenderOptions { width_px: 1600, height_px: 1000, show_jumps: true, ..Default::default() };
    maybe_write("sample_jumps_real.png", &render_png(&p, &opts).unwrap());
}

#[test]
fn transparent_vs_background() {
    let p = sample_pattern();
    let transparent = RenderOptions { background: None, ..Default::default() };
    let img = render_rgba(&p, &transparent).unwrap();
    assert_eq!(img.pixel(0, 0), Some([0, 0, 0, 0]));
    assert!(img.data.chunks(4).any(|px| px[3] == 255), "stitches are opaque");
    let png = render_png(&p, &transparent).unwrap();
    assert_eq!(png_info(&png).2, 6, "RGBA");
    maybe_write("sample_transparent.png", &png);

    let bg = RenderOptions { background: Some(Rgb::new(10, 200, 30)), ..Default::default() };
    let img = render_rgba(&p, &bg).unwrap();
    assert_eq!(img.pixel(0, 0), Some([10, 200, 30, 255]));
    assert_eq!(img.pixel(799, 799), Some([10, 200, 30, 255]));
    assert!(img.data.chunks(4).all(|px| px[3] == 255));
}

#[test]
fn flat_colors_follow_color_blocks() {
    let p = sample_pattern();
    let opts = RenderOptions { realistic: false, background: None, padding_px: 0, ..Default::default() };
    let img = render_rgba(&p, &opts).unwrap();
    // The centre of the fill rectangle (blue) and a point of the satin arc (yellow).
    let at = |x: f64, y: f64| {
        let (px, py) = img.to_px(kasnak_core::Point::new(x, y));
        img.pixel(px as u32, py as u32).unwrap()
    };
    // Midpoint of a stitch in the middle of the fill.
    let fill: Vec<_> = p.commands.iter().take_while(|c| c.kind != CmdKind::Trim).skip(1).collect();
    let (s0, s1) = (fill[fill.len() / 2], fill[fill.len() / 2 + 1]);
    assert_eq!(at((s0.x + s1.x) / 2.0, (s0.y + s1.y) / 2.0), [0x00, 0x47, 0xab, 255]);
    // Midpoint of a satin stitch (second color block).
    let satin: Vec<_> = p
        .commands
        .iter()
        .skip_while(|c| c.kind != CmdKind::ColorChange)
        .skip(2)
        .take_while(|c| c.kind == CmdKind::Stitch)
        .collect();
    let (s0, s1) = (satin[10], satin[11]);
    assert_eq!(at((s0.x + s1.x) / 2.0, (s0.y + s1.y) / 2.0), [0xff, 0xcd, 0x00, 255]);
    // Outside everything.
    assert_eq!(at(25.0, -10.0)[3], 0);
}

#[test]
fn deterministic_output() {
    let p = sample_pattern();
    for realistic in [false, true] {
        let opts = RenderOptions { realistic, show_jumps: true, ..Default::default() };
        assert_eq!(render_png(&p, &opts).unwrap(), render_png(&p, &opts).unwrap());
    }
}

#[test]
fn jumps_are_hidden_unless_requested() {
    // Two stitches far apart connected by a jump.
    let p = StitchPattern {
        commands: vec![
            cmd(0.0, 0.0, CmdKind::Stitch),
            cmd(2.0, 0.0, CmdKind::Stitch),
            cmd(50.0, 0.0, CmdKind::Jump),
            cmd(50.0, 0.0, CmdKind::Stitch),
            cmd(52.0, 0.0, CmdKind::Stitch),
        ],
        threads: vec![Thread::new(Rgb::new(0, 0, 0), "Black")],
        name: String::new(),
    };
    let mk = |show_jumps| RenderOptions {
        show_jumps,
        realistic: false,
        background: None,
        width_px: 520,
        height_px: 100,
        padding_px: 0,
        colorway: None,
    };
    let hidden = render_rgba(&p, &mk(false)).unwrap();
    let shown = render_rgba(&p, &mk(true)).unwrap();
    let mid = |img: &kasnak_render::RgbaImage| {
        let (x, y) = img.to_px(kasnak_core::Point::new(26.0, 0.0));
        (x as i64 - 30..x as i64 + 30).filter(|&px| img.pixel(px as u32, y as u32).unwrap()[3] > 0).count()
    };
    assert_eq!(mid(&hidden), 0, "jump is not drawn");
    let n = mid(&shown);
    assert!(n > 10 && n < 60, "dashed: some pixels on, some off ({n})");
}

#[test]
fn trims_and_color_changes_break_the_line() {
    let p = StitchPattern {
        commands: vec![
            cmd(0.0, 0.0, CmdKind::Stitch),
            cmd(10.0, 0.0, CmdKind::Stitch),
            cmd(10.0, 0.0, CmdKind::Trim),
            cmd(10.0, 20.0, CmdKind::Stitch),
            cmd(20.0, 20.0, CmdKind::Stitch),
            cmd(20.0, 20.0, CmdKind::ColorChange),
            cmd(20.0, 0.0, CmdKind::Stitch),
            cmd(30.0, 0.0, CmdKind::Stitch),
        ],
        threads: vec![Thread::new(Rgb::new(0, 0, 0), "a"), Thread::new(Rgb::new(255, 0, 0), "b")],
        name: String::new(),
    };
    let opts = RenderOptions { realistic: false, background: None, padding_px: 10, ..Default::default() };
    let img = render_rgba(&p, &opts).unwrap();
    let at = |x: f64, y: f64| {
        let (px, py) = img.to_px(kasnak_core::Point::new(x, y));
        img.pixel(px as u32, py as u32).unwrap()
    };
    assert_eq!(at(10.0, 10.0)[3], 0, "no thread across the trim");
    assert_eq!(at(20.0, 10.0)[3], 0, "no thread across the color change");
    assert_eq!(at(5.0, 0.0), [0, 0, 0, 255]);
    assert_eq!(at(25.0, 0.0), [255, 0, 0, 255]);
}

#[test]
fn empty_and_degenerate_patterns_do_not_panic() {
    let opts = RenderOptions::default();
    let empty = StitchPattern::default();
    let png = render_png(&empty, &opts).unwrap();
    assert_eq!(png_info(&png).0, 800);
    let img = render_rgba(&empty, &RenderOptions { background: None, ..opts.clone() }).unwrap();
    assert!(img.data.iter().all(|&b| b == 0));

    let cases = vec![
        vec![cmd(1.0, 1.0, CmdKind::Stitch)],
        vec![cmd(1.0, 1.0, CmdKind::Stitch), cmd(1.0, 1.0, CmdKind::Stitch)],
        vec![cmd(0.0, 0.0, CmdKind::Stitch), cmd(0.0, 50.0, CmdKind::Stitch)],
        vec![cmd(f64::NAN, 0.0, CmdKind::Stitch), cmd(f64::INFINITY, 1.0, CmdKind::Stitch)],
        vec![
            cmd(1e300, -1e300, CmdKind::Stitch),
            cmd(0.0, 0.0, CmdKind::Stitch),
            cmd(1.0, 0.0, CmdKind::Stitch),
        ],
        vec![cmd(0.0, 0.0, CmdKind::ColorChange); 20],
        vec![cmd(0.0, 0.0, CmdKind::Jump), cmd(5.0, 5.0, CmdKind::Jump), cmd(0.0, 0.0, CmdKind::End)],
    ];
    for commands in cases {
        let p = StitchPattern { commands, threads: vec![], name: String::new() };
        for realistic in [false, true] {
            for show_jumps in [false, true] {
                let o = RenderOptions {
                    realistic,
                    show_jumps,
                    width_px: 64,
                    height_px: 48,
                    ..Default::default()
                };
                let png = render_png(&p, &o).unwrap();
                assert_eq!(png_info(&png).0, 64);
            }
        }
    }
}

#[test]
fn invalid_sizes_are_errors() {
    let p = sample_pattern();
    for (w, h) in [(0, 10), (10, 0), (20_000, 10), (10_000, 10_000)] {
        let o = RenderOptions { width_px: w, height_px: h, ..Default::default() };
        assert!(render_png(&p, &o).is_err(), "{w}x{h}");
    }
    // Padding larger than the image still renders.
    let o = RenderOptions { width_px: 50, height_px: 50, padding_px: 100, ..Default::default() };
    assert_eq!(png_info(&render_png(&p, &o).unwrap()).0, 50);
}

#[test]
fn encode_png_validates_buffer() {
    let img = kasnak_render::RgbaImage {
        width: 2,
        height: 2,
        data: vec![0; 15],
        px_per_mm: 1.0,
        origin_px: (0.0, 0.0),
    };
    assert!(encode_png(&img).is_err());
}

#[test]
fn large_pattern_renders_in_reasonable_time() {
    // 300k stitches of fill (release builds must stay well under 1 s; debug builds are slower).
    let mut c = Vec::with_capacity(300_000);
    let mut row = 0;
    while c.len() < 300_000 {
        let y = row as f64 * 0.4;
        for i in 0..100 {
            let x = if row % 2 == 0 { i as f64 * 3.0 } else { 297.0 - i as f64 * 3.0 };
            c.push(cmd(x, y, CmdKind::Stitch));
        }
        row += 1;
    }
    let p = StitchPattern {
        commands: c,
        threads: vec![Thread::new(Rgb::new(30, 120, 200), "x")],
        name: String::new(),
    };
    let start = std::time::Instant::now();
    let png = render_png(&p, &RenderOptions::default()).unwrap();
    let elapsed = start.elapsed();
    assert_eq!(png_info(&png).0, 800);
    eprintln!("300k stitches realistic 800x800: {elapsed:?}");
    assert!(elapsed.as_secs_f64() < 20.0, "{elapsed:?}");

    // Large output (≈ 8 px/mm): far more pixels per stitch.
    let opts = RenderOptions { width_px: 2400, height_px: 2400, ..Default::default() };
    let start = std::time::Instant::now();
    render_png(&p, &opts).unwrap();
    eprintln!("300k stitches realistic 2400x2400: {:?}", start.elapsed());
    let flat = RenderOptions { realistic: false, ..opts };
    let start = std::time::Instant::now();
    render_png(&p, &flat).unwrap();
    eprintln!("300k stitches flat 2400x2400: {:?}", start.elapsed());
}

/// Horizontal tatami rows (stitch length 3.5 mm, spacing 0.4 mm, staggered).
fn tatami(out: &mut Vec<StitchCmd>, x0: f64, y0: f64, w: f64, h: f64) {
    let rows = (h / 0.4) as usize;
    for r in 0..=rows {
        let y = y0 + r as f64 * 0.4;
        let mut xs = vec![x0];
        let mut x = x0 + 0.875 * (r % 4) as f64 + 0.5;
        while x < x0 + w {
            xs.push(x);
            x += 3.5;
        }
        xs.push(x0 + w);
        if r % 2 == 1 {
            xs.reverse();
        }
        out.extend(xs.into_iter().map(|x| cmd(x, y, CmdKind::Stitch)));
    }
}

/// Satin column along a sine wave.
fn satin_wave(out: &mut Vec<StitchCmd>, x0: f64, y0: f64, len: f64, width: f64) {
    let n = (len / 0.2) as usize;
    for i in 0..=n {
        let t = i as f64 * 0.2;
        let (cx, cy) = (x0 + t, y0 + 4.0 * (t / 8.0).sin());
        let slope = 0.5 * (t / 8.0).cos();
        let norm = (1.0 + slope * slope).sqrt();
        let (nx, ny) = (-slope / norm, 1.0 / norm);
        let side = if i % 2 == 0 { -0.5 } else { 0.5 };
        out.push(cmd(cx + nx * width * side, cy + ny * width * side, CmdKind::Stitch));
    }
}

#[test]
fn visual_samples() {
    let mut c = vec![cmd(0.0, 0.0, CmdKind::Jump)];
    tatami(&mut c, 0.0, 0.0, 30.0, 20.0);
    c.push(cmd(30.0, 20.0, CmdKind::Trim));
    c.push(cmd(30.0, 20.0, CmdKind::ColorChange));
    c.push(cmd(-5.0, 10.0, CmdKind::Jump));
    satin_wave(&mut c, -5.0, 10.0, 40.0, 5.0);
    c.push(cmd(0.0, 0.0, CmdKind::End));
    let p = StitchPattern {
        commands: c,
        threads: vec![
            Thread::new(Rgb::new(0x00, 0x84, 0x3d), "Green"),
            Thread::new(Rgb::new(0xf5, 0xf5, 0xf0), "White"),
        ],
        name: String::new(),
    };
    let opts = RenderOptions {
        width_px: 1200,
        height_px: 900,
        background: Some(Rgb::new(60, 60, 70)),
        ..Default::default()
    };
    let png = render_png(&p, &opts).unwrap();
    assert_eq!(png_info(&png).0, 1200);
    maybe_write("visual_realistic.png", &png);
    maybe_write(
        "visual_flat.png",
        &render_png(&p, &RenderOptions { realistic: false, ..opts.clone() }).unwrap(),
    );
    let small = RenderOptions { width_px: 128, height_px: 128, padding_px: 4, ..opts };
    maybe_write("visual_thumb.png", &render_png(&p, &small).unwrap());
}

/// `n` stitches at pseudo-random positions inside a `size` mm square (deterministic).
fn tiny_cloud(n: usize, size: f64) -> StitchPattern {
    let mut state: u64 = 0x2545_F491_4F6C_DD1D;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 11) as f64 / (1u64 << 53) as f64
    };
    let commands = (0..n).map(|_| cmd(next() * size, next() * size, CmdKind::Stitch)).collect();
    StitchPattern { commands, threads: vec![Thread::new(Rgb::new(200, 30, 60), "r")], name: String::new() }
}

#[test]
fn tiny_extents_are_not_magnified_without_bound() {
    // Regression: 2,000 stitches inside 0.2 mm used to take > 30 s (thread hundreds of px wide).
    for (n, limit_s) in [(2_000, 2.0), (20_000, 8.0)] {
        let p = tiny_cloud(n, 0.2);
        for realistic in [true, false] {
            let opts = RenderOptions { realistic, ..Default::default() };
            let start = std::time::Instant::now();
            let img = render_rgba(&p, &opts).unwrap();
            let png = encode_png(&img).unwrap();
            let elapsed = start.elapsed().as_secs_f64();
            eprintln!("{n} stitches in 0.2 mm, realistic={realistic}: {elapsed:.3} s");
            assert!(elapsed < limit_s, "{n} stitches took {elapsed:.1} s");
            assert_eq!(png_info(&png).0, 800, "output size unchanged");
            assert!(img.px_per_mm <= kasnak_render::MAX_PX_PER_MM);
            // Drawn small in the middle; the corners stay background.
            assert_eq!(img.pixel(5, 5), Some([255, 255, 255, 255]));
            let (cx, cy) = img.to_px(kasnak_core::Point::new(0.1, 0.1));
            assert_ne!(img.pixel(cx as u32, cy as u32), Some([255, 255, 255, 255]));
        }
    }
    // A single stitch / a single point also stays at the capped scale.
    let one = StitchPattern { commands: vec![cmd(1.0, 1.0, CmdKind::Stitch)], ..tiny_cloud(0, 0.0) };
    let img = render_rgba(&one, &RenderOptions::default()).unwrap();
    assert_eq!(img.px_per_mm, kasnak_render::MAX_PX_PER_MM);
}

#[test]
fn thumbnail_is_a_512_jpeg_on_fabric() {
    use kasnak_render::{
        THUMBNAIL_BACKGROUND, THUMBNAIL_SIZE_PX, render_thumbnail_jpeg, render_thumbnail_rgba,
    };
    let p = sample_pattern();
    let img = render_thumbnail_rgba(&p);
    assert_eq!((img.width, img.height), (THUMBNAIL_SIZE_PX, THUMBNAIL_SIZE_PX));
    let bg = THUMBNAIL_BACKGROUND;
    assert_eq!(img.pixel(1, 1), Some([bg.r, bg.g, bg.b, 255]), "opaque fabric background");
    assert!(img.data.as_chunks::<4>().0.iter().all(|p| p[3] == 255));

    let jpeg = render_thumbnail_jpeg(&p).unwrap();
    assert!(jpeg.starts_with(&[0xFF, 0xD8, 0xFF]) && jpeg.ends_with(&[0xFF, 0xD9]));
    assert!(jpeg.len() < 200_000, "{} bytes", jpeg.len());
    maybe_write("thumbnail.jpg", &jpeg);

    // Decodes with an independent decoder, at the right size and close to the source pixels.
    let mut dec = jpeg_decoder::Decoder::new(&jpeg[..]);
    let pixels = dec.decode().unwrap();
    let info = dec.info().unwrap();
    assert_eq!((info.width, info.height), (512, 512));
    assert_eq!(info.pixel_format, jpeg_decoder::PixelFormat::RGB24);
    let mut err = 0u64;
    for (i, src) in img.data.as_chunks::<4>().0.iter().enumerate() {
        for c in 0..3 {
            err += (i64::from(src[c]) - i64::from(pixels[i * 3 + c])).unsigned_abs();
        }
    }
    let mean = err as f64 / (512.0 * 512.0 * 3.0);
    assert!(mean < 4.0, "mean absolute error {mean}");

    // Empty pattern: plain fabric, still a valid JPEG.
    let empty = render_thumbnail_jpeg(&StitchPattern::default()).unwrap();
    let px = jpeg_decoder::Decoder::new(&empty[..]).decode().unwrap();
    assert!((i32::from(px[0]) - i32::from(bg.r)).abs() <= 2);
}

#[test]
fn jpeg_encoder_handles_odd_sizes_and_qualities() {
    use kasnak_render::{RgbaImage, encode_jpeg};
    for (w, h) in [(1u32, 1u32), (7, 13), (17, 16), (33, 9), (100, 1)] {
        let data: Vec<u8> = (0..w * h)
            .flat_map(|i| {
                [
                    (i * 7 % 256) as u8,
                    (i * 13 % 256) as u8,
                    (i * 29 % 256) as u8,
                    if i % 3 == 0 { 0 } else { 255 },
                ]
            })
            .collect();
        let img = RgbaImage { width: w, height: h, data, px_per_mm: 1.0, origin_px: (0.0, 0.0) };
        for q in [1u8, 50, 85, 100] {
            let jpeg = encode_jpeg(&img, q).unwrap();
            let mut dec = jpeg_decoder::Decoder::new(&jpeg[..]);
            let px = dec.decode().unwrap();
            let info = dec.info().unwrap();
            assert_eq!((u32::from(info.width), u32::from(info.height)), (w, h), "q={q}");
            assert_eq!(px.len(), (w * h * 3) as usize);
        }
    }
    let bad = RgbaImage { width: 2, height: 2, data: vec![0; 3], px_per_mm: 1.0, origin_px: (0.0, 0.0) };
    assert!(encode_jpeg(&bad, 85).is_err());
}

/// The pattern with moves to a far start point and a far end point (SQ-11), as the planner
/// writes them: jumps only, no needle drop at the anchors.
fn with_far_anchors(p: &StitchPattern) -> StitchPattern {
    let mut q = p.clone();
    q.commands.insert(0, cmd(-180.0, 150.0, CmdKind::Jump));
    q.commands.insert(1, cmd(p.commands[0].x, p.commands[0].y, CmdKind::Jump));
    let last = *p.commands.last().unwrap();
    q.commands.push(cmd(last.x, last.y, CmdKind::Trim));
    q.commands.push(cmd(220.0, -160.0, CmdKind::Jump));
    q.commands.push(cmd(220.0, -160.0, CmdKind::End));
    q
}

#[test]
fn needle_bounds_ignore_jumps_and_anchors() {
    let p = sample_pattern();
    let q = with_far_anchors(&p);
    assert_eq!(kasnak_render::needle_bounds(&q), kasnak_render::needle_bounds(&p));
    let odd = StitchPattern {
        commands: vec![
            cmd(-90.0, -90.0, CmdKind::Jump),
            cmd(1.0, 2.0, CmdKind::Stitch),
            cmd(f64::NAN, 5.0, CmdKind::Stitch),
            cmd(1e9, 5.0, CmdKind::Stitch),
            cmd(4.0, 6.0, CmdKind::Stitch),
            cmd(90.0, 90.0, CmdKind::Jump),
            cmd(90.0, 90.0, CmdKind::End),
            cmd(50.0, 50.0, CmdKind::Stitch),
        ],
        threads: vec![],
        name: String::new(),
    };
    let b = kasnak_render::needle_bounds(&odd);
    assert_eq!((b.min.x, b.min.y, b.max.x, b.max.y), (1.0, 2.0, 4.0, 6.0));
    assert!(kasnak_render::needle_bounds(&StitchPattern::default()).is_empty());
}

#[test]
fn far_anchors_do_not_change_renders_or_thumbnails() {
    let p = sample_pattern();
    let q = with_far_anchors(&p);
    for realistic in [false, true] {
        let opts = RenderOptions { realistic, width_px: 300, height_px: 240, ..Default::default() };
        assert_eq!(render_rgba(&q, &opts).unwrap(), render_rgba(&p, &opts).unwrap(), "realistic={realistic}");
        // Shown jumps are drawn, but the frame still fits the needle drops only.
        let shown = RenderOptions { show_jumps: true, ..opts };
        let (a, b) = (render_rgba(&q, &shown).unwrap(), render_rgba(&p, &shown).unwrap());
        assert_eq!((a.px_per_mm, a.origin_px), (b.px_per_mm, b.origin_px));
    }
    assert_eq!(kasnak_render::render_thumbnail_rgba(&q), kasnak_render::render_thumbnail_rgba(&p));
}

// ----- AP-07: fabric under the stitches -----------------------------------------------------

use kasnak_render::{FabricFill, FabricRegion, FabricTile, render_rgba_with_fabrics};
use std::sync::Arc;

fn ring(cx: f64, cy: f64, r: f64, n: usize) -> Vec<Point> {
    (0..n)
        .map(|i| {
            let a = i as f64 / n as f64 * std::f64::consts::TAU;
            Point::new(cx + r * a.cos(), cy + r * a.sin())
        })
        .collect()
}

fn square(x0: f64, y0: f64, s: f64) -> Vec<Point> {
    vec![Point::new(x0, y0), Point::new(x0 + s, y0), Point::new(x0 + s, y0 + s), Point::new(x0, y0 + s)]
}

/// A satin ring (appliqué cover) around (cx, cy) with radius r.
fn cover_ring(out: &mut Vec<StitchCmd>, cx: f64, cy: f64, r: f64) {
    let n = (std::f64::consts::TAU * r / 0.4) as usize;
    for i in 0..=n {
        let a = i as f64 / n as f64 * std::f64::consts::TAU;
        let rr = if i % 2 == 0 { r - 1.5 } else { r + 1.5 };
        out.push(cmd(cx + rr * a.cos(), cy + rr * a.sin(), CmdKind::Stitch));
    }
}

fn applique_pattern() -> StitchPattern {
    let mut c = Vec::new();
    cover_ring(&mut c, -20.0, 0.0, 14.0);
    c.push(cmd(0.0, 0.0, CmdKind::Trim));
    c.push(cmd(0.0, 0.0, CmdKind::ColorChange));
    cover_ring(&mut c, 20.0, 0.0, 14.0);
    c.push(cmd(0.0, 0.0, CmdKind::Trim));
    c.push(cmd(0.0, 0.0, CmdKind::ColorChange));
    for (x, y) in [(-6.0, 18.0), (6.0, 18.0), (6.0, 30.0), (-6.0, 30.0), (-6.0, 18.0)] {
        c.push(cmd(x, y, CmdKind::Stitch));
    }
    c.push(cmd(0.0, 0.0, CmdKind::End));
    StitchPattern {
        commands: c,
        threads: vec![
            Thread::new(Rgb::new(0x20, 0x20, 0x20), "Black"),
            Thread::new(Rgb::new(0x10, 0x30, 0x80), "Navy"),
            Thread::new(Rgb::new(0x80, 0x10, 0x10), "Maroon"),
        ],
        name: String::new(),
    }
}

fn checker_tile() -> Arc<FabricTile> {
    let mut rgba = Vec::new();
    for y in 0..64u32 {
        for x in 0..64u32 {
            let on = (x / 32 + y / 32) % 2 == 0;
            rgba.extend_from_slice(&if on { [250, 250, 250, 255] } else { [20, 140, 60, 255] });
        }
    }
    Arc::new(FabricTile::new(64, 64, rgba).unwrap())
}

fn fabrics() -> Vec<FabricRegion> {
    vec![
        // Red felt with a hole in the middle.
        FabricRegion {
            rings: vec![ring(-20.0, 0.0, 14.0, 180), ring(-20.0, 0.0, 4.0, 60)],
            fill: FabricFill::Color(Rgb::new(0xc8, 0x20, 0x30)),
        },
        // A printed fabric (checks tiled every 8 mm).
        FabricRegion {
            rings: vec![ring(20.0, 0.0, 14.0, 180)],
            fill: FabricFill::Tile { tile: checker_tile(), size_mm: 8.0 },
        },
        // A plain square.
        FabricRegion {
            rings: vec![square(-6.0, 18.0, 12.0)],
            fill: FabricFill::Color(Rgb::new(0xf0, 0xc0, 0x30)),
        },
    ]
}

#[test]
fn fabric_regions_lie_under_the_stitches() {
    let p = applique_pattern();
    let opts = RenderOptions {
        width_px: 900,
        height_px: 600,
        background: Some(Rgb::new(255, 255, 255)),
        ..Default::default()
    };
    let plain = render_rgba(&p, &opts).unwrap();
    // No regions: byte-identical to the plain render (also framed).
    assert_eq!(render_rgba_with_fabrics(&p, &opts, None, &[]).unwrap(), plain);
    let img = render_rgba_with_fabrics(&p, &opts, None, &fabrics()).unwrap();
    assert_eq!(
        (img.px_per_mm, img.origin_px),
        (plain.px_per_mm, plain.origin_px),
        "regions never change the framing"
    );
    let at = |x: f64, y: f64| {
        let (px, py) = img.to_px(Point::new(x, y));
        img.pixel(px as u32, py as u32).unwrap()
    };
    // Inside the felt (no stitches there): reddish fabric with a woven texture.
    let felt = at(-20.0, -8.0);
    assert!(felt[0] > 150 && felt[1] < 80 && felt[2] < 90, "felt {felt:?}");
    // The hole and the ground stay white.
    assert_eq!(at(-20.0, 0.0), [255, 255, 255, 255]);
    assert_eq!(at(0.0, -20.0), [255, 255, 255, 255]);
    // The print shows its two colours.
    let mut seen = (false, false);
    for i in 0..40 {
        let c = at(14.0 + i as f64 * 0.3, -2.0);
        seen.0 |= c[0] > 200 && c[1] > 200;
        seen.1 |= c[1] > 100 && c[0] < 80;
    }
    assert!(seen.0 && seen.1, "both tile colours appear");
    // Stitches cover the fabric: the cover ring stays thread-coloured.
    let cover = at(-20.0 + 14.0, 0.0);
    assert!(cover[0] < 120 && cover[1] < 120 && cover[2] < 120, "cover stitch on top {cover:?}");
    // The plain colour has texture: not every pixel is the same.
    let mut values = std::collections::HashSet::new();
    for i in 0..30 {
        values.insert(at(-2.0 + i as f64 * 0.13, 22.0));
    }
    assert!(values.len() > 3, "woven texture");
    // Deterministic.
    assert_eq!(img, render_rgba_with_fabrics(&p, &opts, None, &fabrics()).unwrap());
    maybe_write("fabric_realistic.png", &encode_png(&img).unwrap());
    let flat = RenderOptions { realistic: false, ..opts };
    maybe_write(
        "fabric_flat.png",
        &encode_png(&render_rgba_with_fabrics(&p, &flat, None, &fabrics()).unwrap()).unwrap(),
    );
    let thumb = kasnak_render::render_thumbnail_jpeg_with_fabrics(&p, &fabrics()).unwrap();
    maybe_write("fabric_thumbnail.jpg", &thumb);
    assert_eq!(
        kasnak_render::render_thumbnail_jpeg_with_fabrics(&p, &[]).unwrap(),
        kasnak_render::render_thumbnail_jpeg(&p).unwrap()
    );
}

#[test]
fn hostile_fabric_regions_do_not_panic() {
    let p = applique_pattern();
    let opts = RenderOptions { width_px: 200, height_px: 120, ..Default::default() };
    let bad_tile = FabricFill::Tile { tile: checker_tile(), size_mm: f64::NAN };
    let regions = vec![
        FabricRegion { rings: vec![], fill: FabricFill::Color(Rgb::new(1, 2, 3)) },
        FabricRegion {
            rings: vec![vec![Point::new(0.0, 0.0), Point::new(1.0, 1.0)]],
            fill: FabricFill::Color(Rgb::new(1, 2, 3)),
        },
        FabricRegion { rings: vec![square(f64::NAN, 0.0, 5.0)], fill: bad_tile.clone() },
        FabricRegion { rings: vec![square(-1e6, -1e6, 2e6)], fill: bad_tile },
        FabricRegion { rings: vec![square(500.0, 500.0, 10.0)], fill: FabricFill::Color(Rgb::new(9, 9, 9)) },
        FabricRegion { rings: vec![square(-30.0, -30.0, 0.0)], fill: FabricFill::Color(Rgb::new(9, 9, 9)) },
    ];
    render_rgba_with_fabrics(&p, &opts, None, &regions).unwrap();
    render_rgba_with_fabrics(&StitchPattern::default(), &opts, None, &fabrics()).unwrap();
}

/// D-47 budget: a report picture (600 px: 76 mm at 200 dpi) of a 50k-stitch design with 3 fabric
/// patches; the fabric overhead is printed for a 1400 px picture too.
#[test]
fn three_fabric_patches_in_time() {
    let mut p = applique_pattern();
    // Bulk the design up to ~50k stitches inside the patches.
    let mut extra = Vec::new();
    while extra.len() < 50_000 {
        tatami(&mut extra, -30.0, -12.0, 60.0, 24.0);
    }
    let end = p.commands.pop().unwrap();
    p.commands.push(cmd(0.0, 0.0, CmdKind::Trim));
    p.commands.extend(extra);
    p.commands.push(end);
    for (w, h, budget) in [(600u32, 600u32, true), (1400, 1000, false)] {
        let opts = RenderOptions { width_px: w, height_px: h, ..Default::default() };
        let start = std::time::Instant::now();
        let plain = render_rgba(&p, &opts).unwrap();
        let t_plain = start.elapsed().as_secs_f64() * 1000.0;
        let start = std::time::Instant::now();
        let with = render_rgba_with_fabrics(&p, &opts, None, &fabrics()).unwrap();
        let t_fabric = start.elapsed().as_secs_f64() * 1000.0;
        eprintln!(
            "{} stitches, {w}×{h}: plain {t_plain:.0} ms, with 3 fabric patches {t_fabric:.0} ms",
            p.stitch_count()
        );
        assert_eq!(with.width, plain.width);
        if budget && !cfg!(debug_assertions) {
            assert!(t_fabric < 500.0, "{t_fabric:.0} ms");
        }
    }
}

/// A region is fitted exactly: the rest of the design neither shrinks the picture nor shows up in it.
#[test]
fn a_region_shows_only_its_part() {
    let pattern = sample_pattern();
    let options = RenderOptions { width_px: 200, height_px: 200, padding_px: 0, ..Default::default() };
    let whole = render_rgba(&pattern, &options).unwrap();
    let rect = |x0, y0, x1, y1| Rect::from_points([Point::new(x0, y0), Point::new(x1, y1)]);
    let part = render_rgba_region(&pattern, &options, rect(-10.0, -5.0, 0.0, 5.0), &[]).unwrap();
    assert!(part.px_per_mm > 3.0 * whole.px_per_mm, "{} against {}", part.px_per_mm, whole.px_per_mm);
    let (x, y) = part.to_px(Point::new(-5.0, 0.0));
    assert!(
        (x - 100.0).abs() < 1.0 && (y - 100.0).abs() < 1.0,
        "the region's centre is the picture's: {x} {y}"
    );
    assert!(part.data.as_chunks::<4>().0.iter().any(|p| *p != [255; 4]), "stitches in the part");
    let empty = render_rgba_region(&pattern, &options, rect(100.0, 100.0, 110.0, 110.0), &[]).unwrap();
    assert!(empty.data.iter().all(|b| *b == 255), "nothing is sewn there");
    for wrong in [Rect::EMPTY, rect(0.0, 0.0, 1e9, 5.0)] {
        assert!(render_rgba_region(&pattern, &options, wrong, &[]).is_err());
    }
}
