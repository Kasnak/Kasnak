//! Design aids for the converted fonts (ignored tests; output under
//! `$CARGO_TARGET_DIR/font-sheets/`, never in the repository):
//!
//! - `kasfont_try`: convert `KASNAK_TTF` (a .ttf / .otf path) with the default user settings
//!   and render its sample sheets;
//! - `kasfont_sheets`: render the sample sheets of every converted built-in font (or only
//!   `KASNAK_FONT`).
//!
//! `cargo test -p kasnak-text kasfont_try -- --ignored --nocapture`

use std::path::PathBuf;
use std::sync::Arc;

use kasnak_core::{
    Design, FontRef, GlyphStitch, Object, Point, Rgb, Shape, StitchCmd, StitchKind, StitchPattern, TextAlign,
    TextSpec, Thread,
    defaults::{fabric_by_id, machine_by_id},
};

use crate::expand_text_with_assets;

pub(crate) fn out_dir() -> PathBuf {
    let base = std::env::var("CARGO_TARGET_DIR").unwrap_or_else(|_| "target".into());
    let dir = PathBuf::from(base).join("font-sheets");
    std::fs::create_dir_all(&dir).expect("create font-sheets dir");
    dir
}

/// Stitches of a text object (glyph objects joined by jumps) and the glyph objects.
pub(crate) fn stitch_text(
    spec: TextSpec,
    assets: &dyn Fn(&str) -> Option<Arc<Vec<u8>>>,
) -> (StitchPattern, Vec<Object>) {
    let object = Object::new(Shape::Text(spec), StitchKind::default(), 0);
    let design = Design::new();
    let machine = machine_by_id(&design.settings.machine).expect("machine");
    let fabric = fabric_by_id(&design.settings.fabric).expect("fabric");
    let ctx = kasnak_stitch::GenContext { fabric: &fabric, machine: &machine };
    let glyphs = expand_text_with_assets(&object, 2, assets).expect("expand");
    let mut all: Vec<StitchCmd> = Vec::new();
    for g in &glyphs {
        let s = match kasnak_stitch::generate_with(g, &ctx, 2) {
            Ok(s) => s,
            Err(e) => {
                println!("  generate failed for {}: {e}", g.name);
                continue;
            }
        };
        if let Some(entry) = s.entry() {
            if all.is_empty() {
                all.push(StitchCmd::jump(entry));
            } else {
                all.push(StitchCmd::new(entry.x, entry.y, kasnak_core::CmdKind::Trim));
                all.push(StitchCmd::jump(entry));
            }
        }
        all.extend(s.stitches);
    }
    let pattern = StitchPattern {
        commands: all,
        threads: vec![Thread::new(Rgb::new(30, 30, 40), "Black")],
        name: String::new(),
    };
    (pattern, glyphs)
}

/// Realistic render of a text at `px_per_mm`.
pub(crate) fn render(pattern: &StitchPattern, px_per_mm: f64) -> Vec<u8> {
    let b = pattern.bounds();
    let w = ((b.width() + 6.0) * px_per_mm).clamp(64.0, 6000.0) as u32;
    let h = ((b.height() + 6.0) * px_per_mm).clamp(64.0, 6000.0) as u32;
    let opts = kasnak_render::RenderOptions {
        width_px: w,
        height_px: h,
        background: Some(Rgb::new(250, 248, 240)),
        realistic: true,
        show_jumps: false,
        padding_px: 8,
        colorway: None,
    };
    kasnak_render::render_png(pattern, &opts).expect("render")
}

/// A minimal RGBA canvas for the column map.
struct Canvas {
    w: usize,
    h: usize,
    px: Vec<u8>,
    scale: f64,
    origin: Point,
}

impl Canvas {
    fn new(min: Point, max: Point, scale: f64) -> Canvas {
        let w = (((max.x - min.x) + 4.0) * scale).clamp(16.0, 6000.0) as usize;
        let h = (((max.y - min.y) + 4.0) * scale).clamp(16.0, 6000.0) as usize;
        Canvas { w, h, px: vec![255; w * h * 4], scale, origin: Point::new(min.x - 2.0, min.y - 2.0) }
    }
    fn to_px(&self, p: Point) -> (f64, f64) {
        ((p.x - self.origin.x) * self.scale, (p.y - self.origin.y) * self.scale)
    }
    fn blend(&mut self, x: usize, y: usize, c: [u8; 3], a: f64) {
        if x >= self.w || y >= self.h {
            return;
        }
        let i = (y * self.w + x) * 4;
        for (px, &ck) in self.px[i..i + 3].iter_mut().zip(&c) {
            let v = f64::from(*px) * (1.0 - a) + f64::from(ck) * a;
            *px = v.round() as u8;
        }
    }
    /// Even-odd fill of rings.
    fn fill(&mut self, rings: &[Vec<Point>], c: [u8; 3], a: f64) {
        let rings: Vec<Vec<(f64, f64)>> =
            rings.iter().map(|r| r.iter().map(|&p| self.to_px(p)).collect()).collect();
        for y in 0..self.h {
            let yc = y as f64 + 0.5;
            let mut xs: Vec<f64> = Vec::new();
            for r in &rings {
                let n = r.len();
                for i in 0..n {
                    let (a0, b0) = (r[i], r[(i + 1) % n]);
                    if (a0.1 <= yc) != (b0.1 <= yc) {
                        xs.push(a0.0 + (yc - a0.1) * (b0.0 - a0.0) / (b0.1 - a0.1));
                    }
                }
            }
            xs.sort_by(f64::total_cmp);
            for pair in xs.chunks(2) {
                if pair.len() < 2 {
                    continue;
                }
                let (x0, x1) = (pair[0].max(0.0) as usize, pair[1].min(self.w as f64) as usize);
                for x in x0..x1 {
                    self.blend(x, y, c, a);
                }
            }
        }
    }
    fn line(&mut self, p: Point, q: Point, c: [u8; 3]) {
        let (a, b) = (self.to_px(p), self.to_px(q));
        let n = ((b.0 - a.0).abs().max((b.1 - a.1).abs()).ceil() as usize).max(1);
        for i in 0..=n {
            let t = i as f64 / n as f64;
            let (x, y) = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
            if x >= 0.0 && y >= 0.0 {
                self.blend(x as usize, y as usize, c, 1.0);
            }
        }
    }
    fn png(&self) -> Vec<u8> {
        let img = kasnak_render::RgbaImage {
            width: self.w as u32,
            height: self.h as u32,
            data: self.px.clone(),
            px_per_mm: self.scale,
            origin_px: (0.0, 0.0),
        };
        kasnak_render::encode_png(&img).expect("png")
    }
}

const COLORS: [[u8; 3]; 6] =
    [[70, 130, 220], [230, 120, 60], [60, 170, 90], [200, 70, 160], [150, 120, 40], [40, 160, 170]];

/// Column map: every satin column filled in its own colour, rails outlined, travel in red,
/// fills in grey.
pub(crate) fn column_map(glyphs: &[Object], px_per_mm: f64) -> Vec<u8> {
    let mut min = Point::new(f64::INFINITY, f64::INFINITY);
    let mut max = Point::new(f64::NEG_INFINITY, f64::NEG_INFINITY);
    let polys: Vec<Vec<Point>> = glyphs
        .iter()
        .flat_map(|g| match &g.shape {
            Shape::Column { rail_a, rail_b, .. } => {
                vec![
                    rail_a.flatten(0.05).into_iter().flat_map(|p| p.points).collect(),
                    rail_b.flatten(0.05).into_iter().flat_map(|p| p.points).collect(),
                ]
            }
            Shape::Path { path } => path.flatten(0.05).into_iter().map(|p| p.points).collect(),
            _ => vec![],
        })
        .collect();
    for p in polys.iter().flatten() {
        min = Point::new(min.x.min(p.x), min.y.min(p.y));
        max = Point::new(max.x.max(p.x), max.y.max(p.y));
    }
    if !min.x.is_finite() {
        return Vec::new();
    }
    let mut cv = Canvas::new(min, max, px_per_mm);
    let mut k = 0;
    for g in glyphs {
        match &g.shape {
            Shape::Column { rail_a, rail_b, rungs } => {
                let a: Vec<Point> = rail_a.flatten(0.05).into_iter().flat_map(|p| p.points).collect();
                let b: Vec<Point> = rail_b.flatten(0.05).into_iter().flat_map(|p| p.points).collect();
                let color = COLORS[k % COLORS.len()];
                k += 1;
                if rail_a.is_closed() {
                    cv.fill(&[a.clone(), b.clone()], color, 0.45);
                } else {
                    let mut ring = a.clone();
                    ring.extend(b.iter().rev());
                    cv.fill(&[ring], color, 0.45);
                }
                for w in a.windows(2).chain(b.windows(2)) {
                    cv.line(w[0], w[1], [20, 20, 20]);
                }
                for r in rungs.iter().step_by(3) {
                    cv.line(r[0], r[1], [120, 120, 120]);
                }
            }
            Shape::Path { path } => {
                let rings: Vec<Vec<Point>> = path.flatten(0.05).into_iter().map(|p| p.points).collect();
                let travel = g.name.ends_with(crate::TRAVEL_SUFFIX);
                if matches!(g.stitch, StitchKind::Fill(_)) {
                    cv.fill(&rings, [120, 120, 120], 0.5);
                }
                let c = if travel { [220, 30, 30] } else { [30, 30, 30] };
                for r in &rings {
                    for w in r.windows(2) {
                        cv.line(w[0], w[1], c);
                    }
                }
            }
            _ => {}
        }
    }
    cv.png()
}

/// Lines of the sample sheet: (text, cap height mm).
pub(crate) const SHEET: &[(&str, f64)] = &[
    ("ABCDEFGHIJKLM", 20.0),
    ("NOPQRSTUVWXYZ", 20.0),
    ("abcdefghijklm", 20.0),
    ("nopqrstuvwxyz", 20.0),
    ("0123456789 &?!.,:;'\"()-/@#%*+=", 14.0),
    ("ÇĞİÖŞÜ çğıöşü ÂÎÛ âîû", 16.0),
    ("ÀÁÄÅÆÑØ ßàáäåæñøÿ ĀăĄćČďĐęĚĺŁńŘŚšŤŮűŹżž €£¥©®™«»", 12.0),
];

pub(crate) const SMALL: &[(&str, f64)] = &[
    ("Kasnak Nakış Atölyesi 2026", 10.0),
    ("Kasnak Nakış Atölyesi 2026", 7.0),
    ("Kasnak Nakış Atölyesi 2026", 5.0),
    ("Kasnak Nakış Atölyesi 2026", 4.0),
];

/// Render all sheets of a font into `dir` with file names starting `stem`.
pub(crate) fn sheets(stem: &str, font: &FontRef, assets: &dyn Fn(&str) -> Option<Arc<Vec<u8>>>) {
    let dir = out_dir();
    let spec = |text: &str, h: f64| TextSpec {
        text: text.into(),
        font: font.clone(),
        height_mm: h,
        align: TextAlign::Left,
        glyph_stitch: GlyphStitch::Auto,
        ..TextSpec::default()
    };
    for (i, &(text, h)) in SHEET.iter().enumerate() {
        let (pat, glyphs) = stitch_text(spec(text, h), assets);
        std::fs::write(dir.join(format!("{stem}-{i}.png")), render(&pat, 6.0)).unwrap();
        std::fs::write(dir.join(format!("{stem}-{i}-map.png")), column_map(&glyphs, 6.0)).unwrap();
    }
    for (i, &(text, h)) in SMALL.iter().enumerate() {
        let (pat, _) = stitch_text(spec(text, h), assets);
        std::fs::write(dir.join(format!("{stem}-small{i}.png")), render(&pat, 14.0)).unwrap();
    }
}

#[test]
#[ignore]
fn kasfont_try() {
    let path = std::env::var("KASNAK_TTF").expect("set KASNAK_TTF to a .ttf / .otf file");
    let bytes = std::fs::read(&path).expect("read font");
    let t = std::time::Instant::now();
    let conv = crate::convert_font(&path, &bytes).expect("convert");
    println!("converted {} in {:.1} s: {} bytes", conv.name, t.elapsed().as_secs_f64(), conv.kasfont.len());
    for n in &conv.notes {
        println!("  - {n}");
    }
    let stem = std::env::var("KASNAK_STEM").unwrap_or_else(|_| "try".into());
    std::fs::write(out_dir().join(format!("{stem}.kasfont")), &conv.kasfont).unwrap();
    let data = Arc::new(conv.kasfont);
    let assets = move |name: &str| (name == "font.kasfont").then(|| data.clone());
    sheets(&stem, &FontRef::Embedded { asset: "font.kasfont".into() }, &assets);
}

/// Conversion settings from `KASNAK_P` (`key=value,...`, keys = `Params` fields).
pub(crate) fn params_from_env(mut p: crate::convert::strokify::Params) -> crate::convert::strokify::Params {
    for kv in std::env::var("KASNAK_P").unwrap_or_default().split(',').filter(|s| !s.is_empty()) {
        let Some((k, v)) = kv.split_once('=') else { continue };
        let v: f64 = v.trim().parse().expect("number");
        match k.trim() {
            "cell_ratio" => p.cell_ratio = v,
            "corner_deg" => p.corner_deg = v,
            "pair_min_deg" => p.pair_min_deg = v,
            "spur_ratio" => p.spur_ratio = v,
            "short_spur" => p.short_spur = v,
            "smooth" => p.smooth = v,
            "min_coverage" => p.min_coverage = v,
            "monoline" => p.monoline = Some(v),
            "width_scale" => p.width_scale = v,
            other => panic!("unknown parameter {other}"),
        }
    }
    p
}

/// Convert only `KASNAK_CHARS` of `KASNAK_TTF` (settings from `KASNAK_P`) and render them at
/// 40 mm: `glyphs.png` and `glyphs-map.png`.
#[test]
#[ignore]
fn kasfont_glyphs() {
    let path = std::env::var("KASNAK_TTF").expect("KASNAK_TTF");
    let chars = std::env::var("KASNAK_CHARS").expect("KASNAK_CHARS");
    let bytes = std::fs::read(&path).expect("read font");
    let mut opts = crate::convert::Options::user(&path);
    opts.chars = chars.chars().collect();
    opts.params = params_from_env(opts.params);
    let (data, notes) = crate::convert::convert_with(&bytes, &opts).expect("convert");
    for n in &notes {
        println!("  - {n}");
    }
    let face = rustybuzz::ttf_parser::Face::parse(&bytes, 0).unwrap();
    if std::env::var("KASNAK_SKEL").is_ok() {
        let src = crate::convert::debug_source(&bytes);
        for c in opts.chars.iter() {
            println!("{c:?}: rings {:?}", crate::convert::debug_rings(&bytes, *c));
            let polys = src(*c);
            println!(
                "  merged: {:?}",
                polys.iter().map(|p| (p.outer.len(), p.holes.len(), p.area().round())).collect::<Vec<_>>()
            );
            println!(
                "{c:?}:
{}",
                crate::convert::strokify::debug_skeleton(&polys, &opts.params)
            );
        }
    }
    for g in &data.glyphs {
        let ys: Vec<i32> = g
            .strokes
            .iter()
            .flat_map(|s| {
                std::iter::once(s.start[1]).chain(s.segs.iter().map(|x| match x {
                    super::kasfont::SegData::Line(p) | super::kasfont::SegData::Cubic(_, _, p) => p[1],
                }))
            })
            .collect();
        let bb = face.glyph_index(g.ch).and_then(|id| face.glyph_bounding_box(id));
        println!(
            "  {:?}: {} strokes, {} areas, {} components, stroke y {:?}..{:?}, source bbox y {:?}",
            g.ch,
            g.strokes.len(),
            g.areas.len(),
            g.components.len(),
            ys.iter().min(),
            ys.iter().max(),
            bb.map(|b| (b.y_min, b.y_max))
        );
    }
    let data = Arc::new(super::kasfont::encode(&data));
    let assets = move |_: &str| Some(data.clone());
    let spec = TextSpec {
        text: chars,
        font: FontRef::Embedded { asset: "f".into() },
        height_mm: 40.0,
        align: TextAlign::Left,
        letter_spacing: 3.0,
        ..TextSpec::default()
    };
    let (pat, glyphs) = stitch_text(spec, &assets);
    std::fs::write(out_dir().join("glyphs.png"), render(&pat, 5.0)).unwrap();
    std::fs::write(out_dir().join("glyphs-map.png"), column_map(&glyphs, 5.0)).unwrap();
}

/// Print the facts of the converted built-in fonts (for the docs).
#[test]
#[ignore]
fn kasfont_facts() {
    for f in super::registry::FONTS {
        let i = crate::font_info(&FontRef::Builtin { name: f.name.into() }).unwrap();
        println!(
            "{}: {:?} {}–{} mm, {} chars, {} bytes",
            i.name,
            i.category,
            i.min_height_mm,
            i.max_height_mm,
            i.chars.len(),
            f.bytes.len()
        );
    }
}
