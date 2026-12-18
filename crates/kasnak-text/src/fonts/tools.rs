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
    stitch_text_v(spec, assets, 2)
}

/// [`stitch_text`] with generation defaults `version`.
pub(crate) fn stitch_text_v(
    spec: TextSpec,
    assets: &dyn Fn(&str) -> Option<Arc<Vec<u8>>>,
    version: u32,
) -> (StitchPattern, Vec<Object>) {
    let object = Object::new(Shape::Text(spec), StitchKind::default(), 0);
    let design = Design::new();
    let machine = machine_by_id(&design.settings.machine).expect("machine");
    let fabric = fabric_by_id(&design.settings.fabric).expect("fabric");
    let ctx = kasnak_stitch::GenContext { fabric: &fabric, machine: &machine };
    let glyphs = expand_text_with_assets(&object, version, assets).expect("expand");
    let mut all: Vec<StitchCmd> = Vec::new();
    for g in &glyphs {
        let s = match kasnak_stitch::generate_with(g, &ctx, version) {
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
            "density" => p.density = Some(v),
            "crowded" => p.crowded = v > 0.0,
            "width_scale" => p.width_scale = v,
            other => panic!("unknown parameter {other}"),
        }
    }
    p
}

/// A number from the environment, or `default`.
fn num(name: &str, default: f64) -> f64 {
    std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(default)
}

/// Convert only `KASNAK_CHARS` of `KASNAK_TTF` (settings from `KASNAK_P`) and render them at
/// `KASNAK_H` mm (default 40), `KASNAK_ZOOM` pixels per mm: `glyphs.png` and `glyphs-map.png`.
#[test]
#[ignore]
fn kasfont_glyphs() {
    let path = std::env::var("KASNAK_TTF").expect("KASNAK_TTF");
    let chars = std::env::var("KASNAK_CHARS").expect("KASNAK_CHARS");
    let bytes = std::fs::read(&path).expect("read font");
    let mut opts = crate::convert::Options::user(&path);
    opts.chars = chars.chars().collect();
    // `KASNAK_RECIPE`: exactly as that built-in font is made.
    if let Ok(name) = std::env::var("KASNAK_RECIPE") {
        let r = super::recipes::RECIPES.iter().find(|r| r.name == name).expect("recipe");
        // The height of the characters comes from all of them, as in the build.
        opts.body = r.chars();
        (opts.params, opts.east_asian) = ((r.params)(), !r.sets.is_empty());
    }
    opts.params = params_from_env(opts.params);
    let (data, notes) = crate::convert::convert_with(&bytes, &opts).expect("convert");
    for n in &notes {
        println!("  - {n}");
    }
    let h = num("KASNAK_H", 40.0);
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
        height_mm: h,
        align: TextAlign::Left,
        letter_spacing: 3.0,
        ..TextSpec::default()
    };
    let zoom = num("KASNAK_ZOOM", 5.0);
    let (pat, glyphs) = stitch_text_v(spec, &assets, Design::new().settings.defaults_version);
    std::fs::write(out_dir().join("glyphs.png"), render(&pat, zoom)).unwrap();
    std::fs::write(out_dir().join("glyphs-map.png"), column_map(&glyphs, zoom)).unwrap();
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

/// Planned cuts (trims before the last needle drop) inside one letter: the letter alone, its
/// glyph objects joined by jumps as `kasnak_engine::generate_object` does, planned with the
/// current defaults.
pub(crate) fn letter_cuts(text: &str, font: &str, h: f64) -> (usize, Vec<String>) {
    use kasnak_core::{CmdKind, ObjectStitches};
    let spec = TextSpec {
        text: text.into(),
        font: FontRef::Builtin { name: font.into() },
        height_mm: h,
        align: TextAlign::Left,
        ..TextSpec::default()
    };
    let object = Object::new(Shape::Text(spec), StitchKind::default(), 0);
    let mut design = Design::new();
    design.objects.push(object.clone());
    let version = design.settings.defaults_version;
    let machine = machine_by_id(&design.settings.machine).expect("machine");
    let fabric = fabric_by_id(&design.settings.fabric).expect("fabric");
    let ctx = kasnak_stitch::GenContext { fabric: &fabric, machine: &machine };
    let mut all: Vec<StitchCmd> = Vec::new();
    let mut gaps = Vec::new();
    let glyphs = expand_text_with_assets(&object, version, &|_| None).expect("expand");
    let mut prev_exit: Option<(Point, String)> = None;
    for g in &glyphs {
        let s = kasnak_stitch::generate_with(g, &ctx, version).expect("generate");
        if let Some(entry) = s.entry() {
            if let Some((exit, name)) = &prev_exit {
                let d = exit.dist(entry);
                if d > 1.0 {
                    gaps.push(format!("{d:.1} mm {name} -> {}", g.name));
                }
            }
            if !all.is_empty() {
                all.push(StitchCmd::jump(entry));
            }
        }
        all.extend(s.stitches.iter().copied());
        if let Some(last) = s.stitches.iter().rev().find(|c| c.is_move()) {
            prev_exit = Some((last.pos(), g.name.clone()));
        }
    }
    let os = ObjectStitches::new(object.id, all);
    let p =
        kasnak_plan::plan(&design, &[&os], &kasnak_plan::PlanContext { machine: &machine, fabric: &fabric })
            .expect("plan");
    let last = p.commands.iter().rposition(|c| c.kind == CmdKind::Stitch).unwrap_or(0);
    (p.commands[..last].iter().filter(|c| c.kind == CmdKind::Trim).count(), gaps)
}

/// Pangram of the K4 benchmark (29 letters, docs/quality/reference-metrics.md §13.2).
pub(crate) const PANGRAM: &str = "Sphinx of black quartz, judge my vow";

/// Cuts inside letters per font and size: `cargo test -p kasnak-text --release kasfont_cuts
/// -- --ignored --nocapture` (`KASNAK_FONT` = one font, `KASNAK_VERBOSE` = list the cuts).
#[test]
#[ignore]
fn kasfont_cuts() {
    let only = std::env::var("KASNAK_FONT").ok();
    let verbose = std::env::var("KASNAK_VERBOSE").is_ok();
    let mut fonts: Vec<&str> = vec!["kasnak-sans", "kasnak-block"];
    fonts.extend(super::registry::FONTS.iter().map(|f| f.name));
    for font in fonts {
        if only.as_deref().is_some_and(|o| o != font) {
            continue;
        }
        let mut line = format!("{font:<18}");
        for h in [10.0, 14.0, 25.0] {
            let mut total = 0;
            let mut detail = Vec::new();
            for c in PANGRAM.chars().filter(|c| c.is_alphabetic()) {
                let (n, gaps) = letter_cuts(&c.to_string(), font, h);
                total += n;
                if n > 0 {
                    detail.push(format!("{c}:{n} [{}]", gaps.join("; ")));
                }
            }
            line.push_str(&format!(" {h:>4} mm: {total:>2}"));
            if verbose && !detail.is_empty() {
                line.push_str(&format!("\n      {}\n   ", detail.join("\n      ")));
            }
        }
        println!("{line}");
    }
}

/// Stroke ends of built-in glyphs and how far they are from the other strokes (design aid):
/// `KASNAK_FONT`, `KASNAK_CHARS`.
#[test]
#[ignore]
fn kasfont_joints() {
    let font = super::registry::font(&std::env::var("KASNAK_FONT").expect("KASNAK_FONT")).expect("font");
    for c in std::env::var("KASNAK_CHARS").expect("KASNAK_CHARS").chars() {
        let Some(g) = font.glyph(c) else { continue };
        println!("{c:?}: {} strokes", g.glyph.strokes.len());
        let polys: Vec<Vec<Point>> = g.glyph.strokes.iter().map(|s| s.flatten(0.5)).collect();
        for (i, s) in g.glyph.strokes.iter().enumerate() {
            for (e, p) in [(0, s.start), (1, s.end())] {
                let mut best = (f64::INFINITY, usize::MAX);
                for (j, poly) in polys.iter().enumerate() {
                    if j == i {
                        continue;
                    }
                    for w in poly.windows(2) {
                        let (q, _) = kasnak_geom::polyline::closest_point_on_segment(p, w[0], w[1]);
                        if q.dist(p) < best.0 {
                            best = (q.dist(p), j);
                        }
                    }
                }
                println!(
                    "  stroke {i} end {e} at ({:.0},{:.0}) ext {:?}: nearest stroke {} at {:.1} units, width {:.0}",
                    p.x,
                    p.y,
                    s.ext[e],
                    best.1,
                    best.0,
                    g.profiles[i].at(p)
                );
            }
        }
    }
}

/// Joint ends (automatic extension) that are not on another stroke: the router treats their
/// strokes as separate parts, which costs a cut (design aid).
#[test]
#[ignore]
fn kasfont_dangling() {
    for f in super::registry::FONTS {
        let font = super::registry::font(f.name).expect("font");
        let mut list = String::new();
        let mut n = 0;
        for c in font.chars() {
            let g = font.glyph(c).unwrap();
            let polys: Vec<Vec<Point>> = g.glyph.strokes.iter().map(|s| s.flatten(0.5)).collect();
            for (i, s) in g.glyph.strokes.iter().enumerate() {
                if s.is_loop(4.0) {
                    continue;
                }
                for (e, p) in [(0, s.start), (1, s.end())] {
                    if s.ext[e].is_some() {
                        continue;
                    }
                    let d = polys
                        .iter()
                        .enumerate()
                        .filter(|(j, _)| *j != i)
                        .flat_map(|(_, poly)| {
                            poly.windows(2).map(|w| {
                                kasnak_geom::polyline::closest_point_on_segment(p, w[0], w[1]).0.dist(p)
                            })
                        })
                        .fold(f64::INFINITY, f64::min);
                    if d > 4.0 {
                        n += 1;
                        list.push_str(&format!("{c}({d:.0}) "));
                    }
                }
            }
        }
        println!("{}: {n} dangling joints: {list}", f.name);
    }
}

/// Connected letters of the converted fonts sew without cuts inside them (K4 benchmark,
/// docs/quality/reference-metrics.md §13.7 item 6); detached dots cost at most one each.
#[cfg(not(feature = "external-fonts"))] // needs the compiled-in fonts
#[test]
fn converted_letters_sew_without_inner_cuts() {
    for font in ["kasnak-script", "kasnak-brush", "kasnak-serif", "kasnak-geometric"] {
        for h in [10.0, 25.0] {
            for c in "uwqadghkmnbBERW".chars() {
                let (n, gaps) = letter_cuts(&c.to_string(), font, h);
                assert_eq!(n, 0, "{font} {c:?} at {h} mm: {n} cuts {gaps:?}");
            }
            for c in "ij".chars() {
                assert!(letter_cuts(&c.to_string(), font, h).0 <= 1, "{font} {c:?} at {h} mm");
            }
        }
    }
}

/// First use of a converted font in a cold process (D-64 budget 50 ms): decoding, expansion
/// (sewing order + columns) and stitch generation of a 20-letter line at 10 mm. Run once per
/// font, each in its own process: `KASNAK_FONT=kasnak-serif cargo test -p kasnak-text --release
/// kasfont_first_use -- --ignored --nocapture`.
#[test]
#[ignore]
fn kasfont_first_use() {
    let name = std::env::var("KASNAK_FONT").expect("KASNAK_FONT");
    let t = std::time::Instant::now();
    let font = super::registry::font(&name).expect("font");
    let decode = t.elapsed().as_secs_f64() * 1e3;
    let spec = TextSpec {
        text: "KASNAK EMBROIDERY 2026".into(),
        font: FontRef::Builtin { name: name.clone() },
        height_mm: 10.0,
        align: TextAlign::Left,
        ..TextSpec::default()
    };
    let object = Object::new(Shape::Text(spec), StitchKind::default(), 0);
    let design = Design::new();
    let version = design.settings.defaults_version;
    let t = std::time::Instant::now();
    let glyphs = expand_text_with_assets(&object, version, &|_| None).expect("expand");
    let expand = t.elapsed().as_secs_f64() * 1e3;
    let machine = machine_by_id(&design.settings.machine).expect("machine");
    let fabric = fabric_by_id(&design.settings.fabric).expect("fabric");
    let ctx = kasnak_stitch::GenContext { fabric: &fabric, machine: &machine };
    let t = std::time::Instant::now();
    let mut n = 0;
    for g in &glyphs {
        n += kasnak_stitch::generate_with(g, &ctx, version).expect("generate").stitches.len();
    }
    let generate = t.elapsed().as_secs_f64() * 1e3;
    println!(
        "{name}: decode {decode:.1} ms, expand {expand:.1} ms, generate {generate:.1} ms, total {:.1} ms ({} objects, {n} stitches, {} glyphs)",
        decode + expand + generate,
        glyphs.len(),
        font.chars().len()
    );
}

/// Where the first expansion of a converted font spends its time (design aid).
#[test]
#[ignore]
fn kasfont_first_use_parts() {
    let name = std::env::var("KASNAK_FONT").expect("KASNAK_FONT");
    let t = std::time::Instant::now();
    let font = super::registry::font(&name).expect("font");
    let decode = t.elapsed().as_secs_f64() * 1e3;
    let t = std::time::Instant::now();
    for c in "KASNAKEMBROIDERY2026".chars() {
        if let Some(g) = font.glyph(c) {
            let _ = g.glyph.route(crate::builtin::Parity::Return);
        }
    }
    let routes = t.elapsed().as_secs_f64() * 1e3;
    let spec = TextSpec {
        text: "KASNAK EMBROIDERY 2026".into(),
        font: FontRef::Builtin { name: name.clone() },
        height_mm: 10.0,
        align: TextAlign::Left,
        ..TextSpec::default()
    };
    let object = Object::new(Shape::Text(spec), StitchKind::default(), 0);
    let t = std::time::Instant::now();
    let _ = expand_text_with_assets(&object, 4, &|_| None).expect("expand");
    let rest = t.elapsed().as_secs_f64() * 1e3;
    println!("{name}: decode {decode:.1} ms, routes {routes:.1} ms, rest of expand {rest:.1} ms");
}

/// Font triage: convert every `KASNAK_TTFS` font (`;`-separated paths) with the built-in
/// settings (`KASNAK_P` overrides) and print the converter's notes (size range, letters built or
/// missing, parts filled instead of satin).
#[test]
#[ignore]
fn kasfont_triage() {
    let paths = std::env::var("KASNAK_TTFS").expect("KASNAK_TTFS");
    for path in paths.split(';').filter(|s| !s.is_empty()) {
        let bytes = std::fs::read(path).expect("read font");
        let mut opts = crate::convert::Options::user(path);
        opts.chars = super::recipes::builtin_chars();
        opts.params =
            params_from_env(crate::convert::strokify::Params { width_scale: 0.92, ..Default::default() });
        let t = std::time::Instant::now();
        match crate::convert::convert_with(&bytes, &opts) {
            Ok((data, notes)) => {
                println!("{path}: {} ({:.1} s)", data.name, t.elapsed().as_secs_f64());
                for n in notes.iter().skip(1) {
                    println!("  - {n}");
                }
            }
            Err(e) => println!("{path}: {e}"),
        }
    }
}

/// Letters, digits and the Turkish letters checked by [`kasfont_gate`].
const GATE_CHARS: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789ÇĞİÖŞÜçğıöşü";

/// Separate pieces of a glyph (strokes and areas that touch, within `tol` font units).
fn glyph_pieces(kg: &super::model::KGlyph, tol: f64) -> usize {
    let mut lines: Vec<Vec<Point>> = kg.glyph.strokes.iter().map(|s| s.flatten(1.0)).collect();
    lines.extend(kg.areas.iter().filter_map(|a| a.first().cloned()));
    let near = |a: &[Point], b: &[Point]| {
        a.iter().any(|&p| {
            b.windows(2)
                .any(|w| kasnak_geom::polyline::closest_point_on_segment(p, w[0], w[1]).0.dist(p) < tol)
        })
    };
    let mut group: Vec<usize> = (0..lines.len()).collect();
    fn root(g: &mut [usize], i: usize) -> usize {
        let mut r = i;
        while g[r] != r {
            r = g[r];
        }
        g[i] = r;
        r
    }
    for i in 0..lines.len() {
        for j in i + 1..lines.len() {
            if near(&lines[i], &lines[j]) || near(&lines[j], &lines[i]) {
                let (a, b) = (root(&mut group, i), root(&mut group, j));
                group[a] = b;
            }
        }
    }
    (0..lines.len()).filter(|&i| root(&mut group, i) == i).count()
}

/// Quality gate of the converted built-in fonts (`KASNAK_FONT` = comma-separated names, else
/// all): every letter, digit and Turkish letter at 8 and 15 mm with the current defaults —
/// glyph present, no filled parts, cuts beyond one per detached piece, needle points outside
/// the source outline (needs `KASNAK_FONT_PKGS`, as `build_builtin_fonts`), satin widths — and
/// sample sheets `gate-<font>-<h>.png` in `$CARGO_TARGET_DIR/font-sheets/`.
#[test]
#[ignore]
fn kasfont_gate() {
    use kasnak_core::CmdKind;
    let only = std::env::var("KASNAK_FONT").ok();
    let pkgs = std::env::var("KASNAK_FONT_PKGS").ok().map(PathBuf::from);
    let wanted = |n: &str| only.as_deref().is_none_or(|o| o.split(',').any(|x| x.trim() == n));
    for f in super::registry::FONTS.iter().filter(|f| wanted(f.name)) {
        let font = super::registry::font(f.name).expect("font");
        let recipe = super::recipes::RECIPES.iter().find(|r| r.name == f.name);
        let source = match (recipe, &pkgs) {
            (Some(r), Some(p)) if !r.file.ends_with(".svg") => {
                std::fs::read(p.join(r.package).join(r.file)).ok()
            }
            _ => None,
        };
        let outline = source.as_deref().map(crate::convert::debug_source);
        let s = font.style;
        println!(
            "{}: {:.1}-{:.0} mm, running stitch below {:.1} mm, min width {:.2} mm",
            f.name, s.min_height_mm, s.max_height_mm, s.run_below_mm, s.min_width_mm
        );
        let tol = font.median_width;
        for h in [8.0, 15.0] {
            let scale = h / f64::from(super::kasfont::CAP);
            let (mut missing, mut fills, mut extra) = (String::new(), String::new(), Vec::new());
            let (mut out_n, mut out_max, mut out_where) = (0usize, 0.0f64, String::new());
            let mut widths: Vec<f64> = Vec::new();
            for c in GATE_CHARS.chars() {
                let Some(kg) = font.glyph(c) else {
                    missing.push(c);
                    continue;
                };
                if !kg.areas.is_empty() {
                    fills.push(c);
                }
                let pieces = glyph_pieces(kg, (tol * 0.6).max(8.0));
                let (cuts, _) = letter_cuts(&c.to_string(), f.name, h);
                if cuts + 1 > pieces {
                    extra.push(format!("{c}:{cuts}/{pieces}"));
                }
                let spec = TextSpec {
                    text: c.to_string(),
                    font: FontRef::Builtin { name: f.name.into() },
                    height_mm: h,
                    align: TextAlign::Left,
                    ..TextSpec::default()
                };
                let (pat, glyphs) = stitch_text_v(spec, &|_| None, Design::new().settings.defaults_version);
                for g in &glyphs {
                    if let Shape::Column { rail_a, rail_b, .. } = &g.shape {
                        let a: Vec<Point> = rail_a.flatten(0.05).into_iter().flat_map(|p| p.points).collect();
                        let b: Vec<Point> = rail_b.flatten(0.05).into_iter().flat_map(|p| p.points).collect();
                        for (p, q) in a.iter().zip(&b) {
                            widths.push(p.dist(*q));
                        }
                    }
                }
                let Some(src) = &outline else { continue };
                let polys = src(c);
                if polys.is_empty() {
                    continue;
                }
                let mut worst = 0.0f64;
                for cmd in pat.commands.iter().filter(|c| c.kind == CmdKind::Stitch) {
                    let q = Point::new(cmd.x / scale, -cmd.y / scale);
                    if kasnak_geom::polygon::contains(&polys, q) {
                        continue;
                    }
                    let d = polys
                        .iter()
                        .flat_map(|p| std::iter::once(&p.outer).chain(&p.holes))
                        .flat_map(|r| {
                            r.iter().zip(r.iter().cycle().skip(1)).map(|(&a, &b)| {
                                kasnak_geom::polyline::closest_point_on_segment(q, a, b).0.dist(q)
                            })
                        })
                        .fold(f64::INFINITY, f64::min)
                        * scale;
                    worst = worst.max(d);
                    if d > 0.5 {
                        out_n += 1;
                    }
                }
                if worst > out_max {
                    out_max = worst;
                }
                if worst > 0.5 {
                    out_where.push_str(&format!("{c}({worst:.2}) "));
                }
            }
            println!(
                "  {h:>4} mm: missing [{missing}] filled [{fills}] extra cuts {:?} | satin widths {} | outside: {}",
                extra,
                satin_widths(widths),
                if outline.is_some() {
                    format!("max {out_max:.2} mm, {out_n} points > 0.5 mm {out_where}")
                } else {
                    "n/a".into()
                }
            );
            let lines =
                "ABCDEFGHIJKLM\nNOPQRSTUVWXYZ\nabcdefghijklm\nnopqrstuvwxyz\n0123456789 ÇĞİÖŞÜ çğıöşü";
            let spec = TextSpec {
                text: lines.into(),
                font: FontRef::Builtin { name: f.name.into() },
                height_mm: h,
                align: TextAlign::Left,
                ..TextSpec::default()
            };
            let (pat, _) = stitch_text_v(spec, &|_| None, Design::new().settings.defaults_version);
            let png = render(&pat, if h < 10.0 { 14.0 } else { 9.0 });
            std::fs::write(out_dir().join(format!("gate-{}-{h:.0}.png", f.name)), png).unwrap();
        }
    }
}

/// 5th percentile, median and largest satin width (column tips taper to nothing).
fn satin_widths(mut w: Vec<f64>) -> String {
    if w.is_empty() {
        return "none (running stitch)".into();
    }
    w.sort_by(f64::total_cmp);
    let at = |q: f64| w[((w.len() - 1) as f64 * q).round() as usize];
    format!("p5 {:.2} / median {:.2} / max {:.2} mm", at(0.05), at(0.5), at(1.0))
}

/// How well the sewn letters match the drawing of the source font: converts every character of
/// `KASNAK_SET` (a text file) from `KASNAK_TTF` (settings from `KASNAK_P`), expands each at
/// `KASNAK_H` mm (default 25) and compares the sewn area with the outline on a 90 × 90 grid.
/// Prints the distribution of the overlap (intersection / union) and the worst characters.
#[test]
#[ignore]
fn kasfont_census() {
    let path = std::env::var("KASNAK_TTF").expect("KASNAK_TTF");
    let bytes = std::fs::read(&path).expect("read font");
    let set = std::fs::read_to_string(std::env::var("KASNAK_SET").expect("KASNAK_SET")).expect("set");
    let every = num("KASNAK_EVERY", 1.0) as usize;
    let h = num("KASNAK_H", 25.0);
    let chars: Vec<char> = set.chars().filter(|c| !c.is_whitespace()).step_by(every).collect();
    let mut opts = crate::convert::Options::user(&path);
    opts.params =
        params_from_env(crate::convert::strokify::Params { width_scale: 0.92, ..Default::default() });
    let t = std::time::Instant::now();
    let workers = std::thread::available_parallelism().map_or(4, |n| n.get());
    let mut rows: Vec<(f64, f64, f64, char, usize)> = Vec::new();
    let (mut size, mut filled, mut rings, mut parts) = (0usize, String::new(), 0usize, 0usize);
    std::thread::scope(|s| {
        let jobs: Vec<_> = chars
            .chunks(chars.len().div_ceil(workers).max(1))
            .map(|chunk| {
                let (opts, bytes) = (&opts, &bytes);
                s.spawn(move || {
                    let opts = crate::convert::Options { chars: chunk.to_vec(), ..opts.clone() };
                    let Ok((data, _)) = crate::convert::convert_with(bytes, &opts) else {
                        return Default::default();
                    };
                    let src = crate::convert::debug_source(bytes);
                    let encoded = super::kasfont::encode(&data);
                    let size = encoded.len();
                    let encoded = Arc::new(encoded);
                    let assets = move |_: &str| Some(encoded.clone());
                    let mut rows = Vec::new();
                    let (mut filled, mut rings, mut parts) = (String::new(), 0, 0);
                    for g in &data.glyphs {
                        let polys = src(g.ch);
                        if polys.is_empty() {
                            continue;
                        }
                        rings +=
                            crate::convert::debug_rings(bytes, g.ch).iter().filter(|a| **a < 0.0).count();
                        parts += polys.len();
                        if !g.areas.is_empty() {
                            filled.push(g.ch);
                        }
                        if opts.params.density.is_some() {
                            let (recall, precision, lost) = centre_line_match(&g.strokes, &polys);
                            let w = g.strokes.first().and_then(|s| s.widths.first()).map_or(0, |k| k.1);
                            rows.push((recall.min(precision), lost, f64::from(w), g.ch, g.strokes.len()));
                            continue;
                        }
                        let spec = TextSpec {
                            text: g.ch.to_string(),
                            font: FontRef::Embedded { asset: "f".into() },
                            height_mm: h,
                            align: TextAlign::Left,
                            ..TextSpec::default()
                        };
                        let object = Object::new(Shape::Text(spec), StitchKind::default(), 0);
                        let objects = expand_text_with_assets(&object, 8, &assets).expect("expand");
                        let (recall, precision, iou) =
                            sewn_overlap(&objects, &polys, h / f64::from(super::kasfont::CAP));
                        rows.push((iou, recall, precision, g.ch, g.strokes.len()));
                    }
                    (rows, size, filled, rings, parts)
                })
            })
            .collect();
        for j in jobs {
            let (r, b, f, o, p) = j.join().expect("worker");
            rows.extend(r);
            size += b;
            filled.push_str(&f);
            rings += o;
            parts += p;
        }
    });
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    let at = |q: f64| rows[((rows.len() - 1) as f64 * q) as usize].0;
    println!(
        "{path}: {} of {} characters in {:.1} s, {} bytes each, {:.1} strokes, {:.2} contours per part; \
overlap p1 {:.3} p5 {:.3} p25 {:.3} median {:.3}; filled {} [{}]",
        rows.len(),
        chars.len(),
        t.elapsed().as_secs_f64(),
        size / rows.len().max(1),
        rows.iter().map(|r| r.4).sum::<usize>() as f64 / rows.len() as f64,
        rings as f64 / parts.max(1) as f64,
        at(0.01),
        at(0.05),
        at(0.25),
        at(0.5),
        filled.chars().count(),
        filled.chars().take(40).collect::<String>()
    );
    println!("  worst: {}", rows.iter().take(40).map(|r| r.3).collect::<String>());
    if opts.params.density.is_some() {
        let mut by_loss = rows.clone();
        by_loss.sort_by(|a, b| b.1.total_cmp(&a.1));
        let list: Vec<String> = by_loss.iter().take(30).map(|r| format!("{}{:.1}", r.3, r.1)).collect();
        println!("  longest lost piece (stroke widths): {}", list.join(" "));
        let mut w: Vec<f64> = rows.iter().map(|r| r.2).collect();
        w.sort_by(f64::total_cmp);
        let q = |q: f64| w[((w.len() - 1) as f64 * q) as usize];
        println!("  widths p1 {} p10 {} median {} p90 {}", q(0.01), q(0.1), q(0.5), q(0.9));
    }
}

/// A thin font's outline against the centre lines made from it: the share of the outline's area
/// near a centre line, the share of the centre lines inside the outline, and the size of the
/// largest piece of outline without a centre line, in stroke widths.
fn centre_line_match(
    strokes: &[super::kasfont::StrokeData],
    polys: &[kasnak_geom::Polygon],
) -> (f64, f64, f64) {
    use super::kasfont::SegData;
    let thin = kasnak_geom::width_estimate(polys).max(1.0);
    let pt = |p: [i32; 2]| Point::new(f64::from(p[0]), f64::from(p[1]));
    let lines: Vec<Vec<Point>> = strokes
        .iter()
        .map(|s| {
            let mut path = kasnak_core::SubPath {
                nodes: vec![kasnak_core::PathNode::corner(pt(s.start))],
                closed: false,
            };
            for seg in &s.segs {
                match *seg {
                    SegData::Line(p) => path.nodes.push(kasnak_core::PathNode::corner(pt(p))),
                    SegData::Cubic(a, b, p) => {
                        if let Some(n) = path.nodes.last_mut() {
                            n.h_out = Some(pt(a));
                        }
                        let mut n = kasnak_core::PathNode::corner(pt(p));
                        n.h_in = Some(pt(b));
                        path.nodes.push(n);
                    }
                }
            }
            let p = kasnak_core::Path { subpaths: vec![path] };
            p.flatten(0.5).into_iter().flat_map(|l| l.points).collect()
        })
        .collect();
    let near = |q: Point| {
        lines
            .iter()
            .flat_map(|l| l.windows(2))
            .map(|w| kasnak_geom::polyline::closest_point_on_segment(q, w[0], w[1]).0.dist(q))
            .fold(f64::INFINITY, f64::min)
    };
    let (mut all, mut hit, mut lost) = (0usize, 0usize, 0.0f64);
    for p in polys {
        let b = p.bounds();
        let step = thin / 2.0;
        let (nx, ny) = ((b.width() / step) as usize + 1, (b.height() / step) as usize + 1);
        for i in 0..nx * ny {
            let q = b.min + Point::new(((i % nx) as f64 + 0.5) * step, ((i / nx) as f64 + 0.5) * step);
            if p.contains(q) {
                let d = near(q);
                all += 1;
                hit += usize::from(d <= 0.8 * thin);
                lost = lost.max(d / thin);
            }
        }
    }
    let (mut n, mut inside) = (0usize, 0usize);
    for l in &lines {
        for q in kasnak_geom::densify(l, false, thin / 2.0) {
            n += 1;
            inside +=
                usize::from(polys.iter().any(|p| p.contains(q) || p.boundary_distance(q) <= 0.5 * thin));
        }
    }
    (hit as f64 / all.max(1) as f64, inside as f64 / n.max(1) as f64, lost)
}

/// The stitches of a built-in font (`KASNAK_FONT`) against its columns: sews every character (every
/// `KASNAK_EVERY`-th, or only those in `KASNAK_CHARS`) at `KASNAK_H` mm (default 20) and prints those with the largest
/// share of thread outside the columns and fills, where a column was sewn differently from how it was drawn.
#[test]
#[ignore]
fn kasfont_sewn() {
    let name = std::env::var("KASNAK_FONT").expect("KASNAK_FONT");
    let h = num("KASNAK_H", 20.0);
    let only = std::env::var("KASNAK_CHARS").ok();
    let chars: Vec<char> = super::registry::font(&name)
        .expect("font")
        .chars()
        .into_iter()
        .filter(|c| !c.is_whitespace() && only.as_ref().is_none_or(|o| o.contains(*c)))
        .step_by(num("KASNAK_EVERY", 1.0) as usize)
        .collect();
    let workers = std::thread::available_parallelism().map_or(4, |n| n.get());
    let mut rows: Vec<(f64, char)> = std::thread::scope(|s| {
        let jobs: Vec<_> = chars
            .chunks(chars.len().div_ceil(workers).max(1))
            .map(|chunk| {
                let name = &name;
                s.spawn(move || chunk.iter().map(|&c| (thread_outside(name, c, h), c)).collect::<Vec<_>>())
            })
            .collect();
        jobs.into_iter().flat_map(|j| j.join().expect("worker")).collect()
    });
    rows.sort_by(|a, b| b.0.total_cmp(&a.0));
    let over = |q: f64| rows.iter().filter(|r| r.0 > q).count();
    println!(
        "{name} at {h} mm: {} characters, thread outside over 5 %: {}, over 10 %: {}, over 20 %: {}",
        rows.len(),
        over(0.05),
        over(0.1),
        over(0.2)
    );
    let list: Vec<String> = rows.iter().take(30).map(|r| format!("{}{:.0}", r.1, r.0 * 100.0)).collect();
    println!("  worst (%): {}", list.join(" "));
}

/// Share of the thread of one character that lies outside its columns and fills (0.3 mm allowed for
/// pull compensation).
fn thread_outside(font: &str, c: char, h: f64) -> f64 {
    let spec = TextSpec {
        text: c.to_string(),
        font: FontRef::Builtin { name: font.into() },
        height_mm: h,
        align: TextAlign::Left,
        ..TextSpec::default()
    };
    let (pattern, objects) = stitch_text_v(spec, &|_| None, Design::new().settings.defaults_version);
    let shapes = column_pieces(&objects);
    let (mut all, mut out) = (0usize, 0usize);
    for w in pattern.commands.windows(2) {
        if w.iter().any(|c| c.kind != kasnak_core::CmdKind::Stitch) {
            continue;
        }
        let (a, b) = (w[0].pos(), w[1].pos());
        let n = (a.dist(b) / 0.3).ceil().max(1.0) as usize;
        for k in 0..n {
            let p = a.lerp(b, (k as f64 + 0.5) / n as f64);
            let near = |(r, b): &(Vec<Point>, kasnak_core::Rect)| {
                p.x > b.min.x - 0.3
                    && p.x < b.max.x + 0.3
                    && p.y > b.min.y - 0.3
                    && p.y < b.max.y + 0.3
                    && (kasnak_geom::point_in_ring(r, p)
                        || r.iter().zip(r.iter().cycle().skip(1)).any(|(&a, &b)| {
                            kasnak_geom::polyline::closest_point_on_segment(p, a, b).0.dist(p) < 0.3
                        }))
            };
            all += 1;
            out += usize::from(!shapes.iter().any(near));
        }
    }
    out as f64 / all.max(1) as f64
}

/// The columns of glyph objects as quadrilaterals along their rails (curved rails never cancel out),
/// and other shapes as rings, each with its bounding box.
fn column_pieces(objects: &[Object]) -> Vec<(Vec<Point>, kasnak_core::Rect)> {
    let pts = |p: &kasnak_core::Path| -> Vec<Point> {
        p.flatten(0.05).into_iter().flat_map(|p| p.points).collect()
    };
    objects
        .iter()
        .filter(|o| !o.name.ends_with(crate::TRAVEL_SUFFIX))
        .flat_map(|o| match &o.shape {
            Shape::Column { rail_a, rail_b, .. } => {
                let (a, b) = (pts(rail_a), pts(rail_b));
                let n = a.len().min(b.len());
                (1..n).map(|i| vec![a[i - 1], a[i], b[i], b[i - 1]]).collect::<Vec<_>>()
            }
            Shape::Path { path } => path.flatten(0.05).into_iter().map(|p| p.points).collect(),
            _ => Vec::new(),
        })
        .map(|r| {
            let b = kasnak_core::Rect::from_points(r.iter().copied());
            (r, b)
        })
        .collect()
}

/// Recall, precision and intersection / union of the sewn area of glyph objects (at `scale` mm
/// per font unit) and the glyph's outline.
fn sewn_overlap(objects: &[Object], polys: &[kasnak_geom::Polygon], scale: f64) -> (f64, f64, f64) {
    let rings = column_pieces(objects);
    let bounds = kasnak_geom::polygon::bounds(polys);
    let (w, h) = (bounds.width() * 1.1, bounds.height() * 1.1);
    let origin = Point::new(bounds.min.x - w * 0.045, bounds.min.y - h * 0.045);
    const N: usize = 90;
    let (mut both, mut sewn_n, mut src_n) = (0usize, 0usize, 0usize);
    for i in 0..N * N {
        let q =
            origin + Point::new(w * ((i % N) as f64 + 0.5) / N as f64, h * ((i / N) as f64 + 0.5) / N as f64);
        let m = Point::new(q.x * scale, -q.y * scale);
        let sewn = rings.iter().any(|(r, b)| {
            m.x >= b.min.x
                && m.x <= b.max.x
                && m.y >= b.min.y
                && m.y <= b.max.y
                && kasnak_geom::point_in_ring(r, m)
        });
        let src = kasnak_geom::polygon::contains(polys, q);
        both += usize::from(sewn && src);
        sewn_n += usize::from(sewn);
        src_n += usize::from(src);
    }
    let union = (sewn_n + src_n - both).max(1) as f64;
    (both as f64 / src_n.max(1) as f64, both as f64 / sewn_n.max(1) as f64, both as f64 / union)
}

/// One picture of several lines of lettering for docs and pull requests: `KASNAK_LINES` = `font|text` per
/// line, lines separated by `;`, at `KASNAK_H` mm (default 12), written to `font-sheets/<KASNAK_STEM>.png`. A font
/// `file:<path>` is a `.kasfont` file (an older build of a font, for a picture before and after).
#[test]
#[ignore]
fn lettering_picture() {
    let h = num("KASNAK_H", 12.0);
    let (mut all, mut y) = (Vec::new(), 0.0);
    for line in std::env::var("KASNAK_LINES").expect("KASNAK_LINES").split(';') {
        let (font, text) = line.split_once('|').expect("font|text");
        let file = font.strip_prefix("file:").map(|p| Arc::new(std::fs::read(p).expect("font file")));
        let font = match file {
            Some(_) => FontRef::Embedded { asset: "font.kasfont".into() },
            None => FontRef::Builtin { name: font.trim().into() },
        };
        let assets = |name: &str| file.clone().filter(|_| name == "font.kasfont");
        let spec =
            TextSpec { text: text.into(), font, height_mm: h, align: TextAlign::Left, ..TextSpec::default() };
        let (pat, _) = stitch_text_v(spec, &assets, Design::new().settings.defaults_version);
        let b = pat.bounds();
        all.extend(pat.commands.iter().map(|c| StitchCmd::new(c.x - b.min.x, c.y - b.min.y + y, c.kind)));
        y += b.height() + h * 0.5;
    }
    let pattern = StitchPattern {
        commands: all,
        threads: vec![Thread::new(Rgb::new(30, 30, 40), "Black")],
        name: String::new(),
    };
    let stem = std::env::var("KASNAK_STEM").unwrap_or_else(|_| "picture".into());
    std::fs::write(out_dir().join(format!("{stem}.png")), render(&pattern, num("KASNAK_PX", 8.0))).unwrap();
}

/// Words of a built-in font sewn as the app sews them (D-117): `KASNAK_FONT`, `KASNAK_WORDS` (`|` between
/// words), `KASNAK_H` mm (default 20). Prints per word the cuts inside it, the share of thread outside its
/// columns (travel over open cloth) and writes `words-<font>-<n>.png`.
#[test]
#[ignore]
fn kasfont_words() {
    let font = std::env::var("KASNAK_FONT").expect("KASNAK_FONT");
    let words = std::env::var("KASNAK_WORDS").expect("KASNAK_WORDS");
    let h = num("KASNAK_H", 20.0);
    for (n, word) in words.split('|').enumerate() {
        let (cuts, outside, letters) = word_report(&font, word, h, Some(n));
        println!(
            "{word}: {letters} pieces, {cuts} cuts, thread outside the columns {:.1} %",
            outside * 100.0
        );
    }
}

/// Cuts inside a word, share of its thread outside its columns, number of separately sewn letters; with
/// `png`, its picture.
pub(crate) fn word_report(font: &str, word: &str, h: f64, png: Option<usize>) -> (usize, f64, usize) {
    let spec = TextSpec {
        text: word.into(),
        font: FontRef::Builtin { name: font.into() },
        height_mm: h,
        align: TextAlign::Left,
        ..TextSpec::default()
    };
    let object = Object::new(Shape::Text(spec.clone()), StitchKind::default(), 0);
    let objects = crate::expand_text(&object).expect("expand");
    // Letters sewn on their own: changes of the letter name in sewing order (travel belongs to its letter).
    let mut names: Vec<&str> = objects
        .iter()
        .map(|o| o.name.strip_suffix(crate::TRAVEL_SUFFIX).unwrap_or(&o.name).trim_end())
        .collect();
    names.dedup();
    let letters = names.len();
    if std::env::var("KASNAK_VERBOSE").is_ok() {
        let names: std::collections::BTreeSet<&str> = objects.iter().map(|o| o.name.as_str()).collect();
        println!("  {names:?}");
    }
    let pattern = crate::sew_tests::plan_text(spec);
    let shapes = column_pieces(&objects);
    let (mut all, mut out) = (0usize, 0usize);
    for w in pattern.commands.windows(2) {
        if w.iter().any(|c| c.kind != kasnak_core::CmdKind::Stitch) {
            continue;
        }
        let (a, b) = (w[0].pos(), w[1].pos());
        let n = (a.dist(b) / 0.3).ceil().max(1.0) as usize;
        for k in 0..n {
            let p = a.lerp(b, (k as f64 + 0.5) / n as f64);
            all += 1;
            out += usize::from(!shapes.iter().any(|(r, bb)| {
                bb.min.x - 0.3 < p.x
                    && p.x < bb.max.x + 0.3
                    && bb.min.y - 0.3 < p.y
                    && p.y < bb.max.y + 0.3
                    && (kasnak_geom::point_in_ring(r, p)
                        || r.iter().zip(r.iter().cycle().skip(1)).any(|(&a, &b)| {
                            kasnak_geom::polyline::closest_point_on_segment(p, a, b).0.dist(p) < 0.3
                        }))
            }));
        }
    }
    if let Some(n) = png {
        std::fs::write(out_dir().join(format!("words-{font}-{n}.png")), render(&pattern, 12.0)).unwrap();
    }
    (crate::sew_tests::inner_trims(&pattern), out as f64 / all.max(1) as f64, letters)
}

/// Where neighbouring glyphs of `KASNAK_WORDS` meet (`KASNAK_FONT`): stroke ends near their common edge.
#[test]
#[ignore]
fn kasfont_join_ends() {
    let font = super::registry::font(&std::env::var("KASNAK_FONT").expect("KASNAK_FONT")).expect("font");
    let layout = font.layout().expect("shaping rules");
    let face = rustybuzz::Face::from_slice(&layout.tables, 0).expect("face");
    for word in std::env::var("KASNAK_WORDS").expect("KASNAK_WORDS").split('|') {
        let mut buf = rustybuzz::UnicodeBuffer::new();
        buf.push_str(word);
        buf.guess_segment_properties();
        let shaped = rustybuzz::shape(&face, &[], buf);
        let mut pen = 0.0;
        let mut prev: Option<(Vec<crate::builtin::Stroke>, f64)> = None;
        for (info, pos) in shaped.glyph_infos().iter().zip(shaped.glyph_positions()) {
            let at = Point::new(
                pen + f64::from(pos.x_offset) * layout.scale,
                f64::from(pos.y_offset) * layout.scale,
            );
            pen += f64::from(pos.x_advance) * layout.scale;
            if pos.x_advance == 0 {
                continue;
            }
            let Some(g) = font.glyph_by_id(info.glyph_id as u16) else { continue };
            let strokes: Vec<_> = g.glyph.strokes.iter().map(|s| s.map(&|p| p + at)).collect();
            if let Some((left, _)) = &prev {
                let edge = at.x;
                let near = |ss: &[crate::builtin::Stroke]| -> Vec<String> {
                    ss.iter()
                        .flat_map(|s| [(s.start, -s.start_tangent()), (s.end(), s.end_tangent())])
                        .filter(|(p, _)| (p.x - edge).abs() < 600.0)
                        .map(|(p, t)| {
                            format!(
                                "({:.0},{:.0} out {:.2},{:.2})",
                                p.x - edge,
                                p.y,
                                t.normalized().x,
                                t.normalized().y
                            )
                        })
                        .collect()
                };
                println!(
                    "{word} gid {} edge {edge:.0}: left ends {:?} right ends {:?} areas {} joins {:?}",
                    info.glyph_id,
                    near(left),
                    near(&strokes),
                    g.areas.len(),
                    super::model::join_ends(left, &strokes, edge)
                );
            }
            prev = Some((strokes, at.x));
        }
    }
}

/// One picture of several lines, each in its own built-in font (docs, pull requests): `KASNAK_LINES` =
/// `font:text|font:text…`, `KASNAK_H` mm (default 20), `KASNAK_ZOOM` pixels per mm (default 6), `KASNAK_GAP` lines apart in letter heights (1.9) →
/// `lines.png`.
#[test]
#[ignore]
fn kasfont_lines() {
    let h = num("KASNAK_H", 20.0);
    let mut all: Vec<kasnak_core::StitchCmd> = Vec::new();
    for (i, line) in std::env::var("KASNAK_LINES").expect("KASNAK_LINES").split('|').enumerate() {
        let (font, text) = line.split_once(':').expect("font:text");
        let p = crate::sew_tests::plan_text(TextSpec {
            text: text.into(),
            font: FontRef::Builtin { name: font.into() },
            height_mm: h,
            align: TextAlign::Right,
            ..TextSpec::default()
        });
        let dy = i as f64 * num("KASNAK_GAP", 1.9) * h;
        let mut cmds: Vec<_> =
            p.commands.into_iter().filter(|c| c.kind != kasnak_core::CmdKind::End).collect();
        for c in &mut cmds {
            c.y += dy;
        }
        if let Some(first) = cmds.first().copied() {
            all.push(kasnak_core::StitchCmd::new(first.x, first.y, kasnak_core::CmdKind::Trim));
        }
        all.extend(cmds);
    }
    let pattern = StitchPattern {
        commands: all,
        threads: vec![Thread::new(Rgb::new(30, 30, 40), "Black")],
        name: String::new(),
    };
    std::fs::write(out_dir().join("lines.png"), render(&pattern, num("KASNAK_ZOOM", 6.0))).unwrap();
}

/// Which of `KASNAK_CHARS` the built-in font `KASNAK_FONT` lacks (sewn as boxes).
#[test]
#[ignore]
fn kasfont_lacks() {
    let font = super::registry::font(&std::env::var("KASNAK_FONT").expect("KASNAK_FONT")).expect("font");
    let lacks: String = std::env::var("KASNAK_CHARS")
        .expect("KASNAK_CHARS")
        .chars()
        .filter(|&c| font.glyph(c).is_none())
        .collect();
    println!("lacks: {lacks:?}");
}
