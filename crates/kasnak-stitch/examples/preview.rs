//! Visual sanity check: renders generated stitches of test shapes to SVG files.
//!
//! ```text
//! cargo run -p kasnak-stitch --example preview -- [out_dir]
//! ```
//! Default output: `target-stitch/preview/` (never commit the outputs). Open `index.html`.
//! Stitches are drawn in the thread colour, jumps as dashed red lines, trims as red
//! crosses, stops as blue circles, the shape outline in light grey, the entry point green
//! and the exit point orange.

use kasnak_core::defaults::{builtin_fabrics, builtin_machines};
use kasnak_core::{
    AppliqueParams, CmdKind, ContourParams, CornerStyle, DensityProfile, DensityStop, EdgeSides, FillParams,
    Object, Path, PathNode, Point, Rect, RoughEdge, RunParams, SatinParams, Shape, StitchKind, SubPath,
    Underlay,
};
use kasnak_stitch::{GenContext, generate};
use std::fmt::Write as _;

fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

fn star(r1: f64, r2: f64, n: usize) -> Path {
    let pts: Vec<Point> = (0..2 * n)
        .map(|i| {
            let a = i as f64 / (2 * n) as f64 * std::f64::consts::TAU - std::f64::consts::FRAC_PI_2;
            let r = if i % 2 == 0 { r1 } else { r2 };
            p(r * a.cos(), r * a.sin())
        })
        .collect();
    Path::polyline(&pts, true)
}

fn arc_band(r_out: f64, r_in: f64, a0: f64, a1: f64) -> Path {
    let mut pts = Vec::new();
    let n = 48;
    for i in 0..=n {
        let a = a0 + (a1 - a0) * i as f64 / n as f64;
        pts.push(p(r_out * a.cos(), r_out * a.sin()));
    }
    for i in (0..=n).rev() {
        let a = a0 + (a1 - a0) * i as f64 / n as f64;
        pts.push(p(r_in * a.cos(), r_in * a.sin()));
    }
    Path::polyline(&pts, true)
}

fn curve() -> Path {
    Path {
        subpaths: vec![SubPath {
            nodes: vec![
                PathNode { p: p(-15., 0.), h_in: None, h_out: Some(p(-5., -20.)), kind: Default::default() },
                PathNode { p: p(15., 0.), h_in: Some(p(5., 20.)), h_out: None, kind: Default::default() },
            ],
            closed: false,
        }],
    }
}

fn shapes() -> Vec<(&'static str, Shape)> {
    let mut ring = Path::ellipse(0.0, 0.0, 18.0, 14.0);
    ring.subpaths.extend(Path::ellipse(0.0, 0.0, 9.0, 6.0).subpaths);
    let mut frame = Path::rect(-18.0, -14.0, 36.0, 28.0);
    frame.subpaths.extend(Path::rect(-14.0, -10.0, 28.0, 20.0).subpaths);
    vec![
        ("rect", Shape::Path { path: Path::rect(-15.0, -10.0, 30.0, 20.0) }),
        ("ellipse", Shape::Path { path: Path::ellipse(0.0, 0.0, 16.0, 10.0) }),
        ("star", Shape::Path { path: star(20.0, 8.0, 5) }),
        (
            "l_shape",
            Shape::Path {
                path: Path::polyline(
                    &[p(-12., -15.), p(13., -15.), p(13., -7.), p(-4., -7.), p(-4., 15.), p(-12., 15.)],
                    true,
                ),
            },
        ),
        ("ring", Shape::Path { path: ring }),
        ("frame", Shape::Path { path: frame }),
        ("thin_bar", Shape::Path { path: Path::rect(-20.0, -0.6, 40.0, 1.2) }),
        ("bar", Shape::Path { path: Path::rect(-20.0, -2.0, 40.0, 4.0) }),
        ("c_stroke", Shape::Path { path: arc_band(15.0, 11.0, 0.6, 5.7) }),
        ("tiny", Shape::Path { path: Path::rect(-0.5, -0.5, 1.0, 1.0) }),
        (
            "bowtie",
            Shape::Path {
                path: Path::polyline(&[p(-10., -7.5), p(10., 7.5), p(10., -7.5), p(-10., 7.5)], true),
            },
        ),
        ("open_curve", Shape::Path { path: curve() }),
        ("s_stroke", Shape::Path { path: s_stroke(4.0) }),
        ("s_wide", Shape::Path { path: s_stroke(10.0) }),
        ("logo_ring", Shape::Path { path: logo_ring() }),
        ("qa_star", Shape::Path { path: qa_star() }),
        (
            "letter_e",
            Shape::Path {
                path: Path::polyline(
                    &[
                        p(0., 0.),
                        p(14., 0.),
                        p(14., 3.),
                        p(3., 3.),
                        p(3., 8.5),
                        p(11., 8.5),
                        p(11., 11.5),
                        p(3., 11.5),
                        p(3., 17.),
                        p(14., 17.),
                        p(14., 20.),
                        p(0., 20.),
                    ],
                    true,
                ),
            },
        ),
        (
            "zigzag_line",
            Shape::Path {
                path: Path::polyline(&[p(-18., 8.), p(-8., -8.), p(2., 8.), p(12., -8.), p(18., 0.)], false),
            },
        ),
        (
            "column",
            Shape::Column {
                rail_a: Path::polyline(&[p(-18., -6.), p(0., -10.), p(18., -2.)], false),
                rail_b: Path::polyline(&[p(-18., 0.), p(0., -3.), p(16., 4.)], false),
                rungs: vec![],
            },
        ),
    ]
}

fn kinds() -> Vec<(&'static str, StitchKind, Underlay)> {
    vec![
        ("run", StitchKind::Run(RunParams::default()), Underlay::Auto),
        (
            "bean",
            StitchKind::Run(RunParams { length: 2.0, repeats: 3, ..Default::default() }),
            Underlay::Auto,
        ),
        ("satin", StitchKind::Satin(SatinParams::default()), Underlay::None),
        ("satin_underlay", StitchKind::Satin(SatinParams::default()), Underlay::Auto),
        ("fill45", StitchKind::Fill(FillParams::default()), Underlay::None),
        (
            "fill0",
            StitchKind::Fill(FillParams { angle_deg: 0.0, spacing: 0.8, ..Default::default() }),
            Underlay::None,
        ),
        (
            "fill_underlay",
            StitchKind::Fill(FillParams { spacing: 1.2, ..Default::default() }),
            Underlay::Auto,
        ),
        (
            "contour_spiral",
            StitchKind::Contour(ContourParams { spacing: 0.8, ..Default::default() }),
            Underlay::None,
        ),
        ("contour_fine", StitchKind::Contour(ContourParams::default()), Underlay::None),
        ("fill_auto", StitchKind::Fill(FillParams::default()), Underlay::Auto),
        ("fill_top", StitchKind::Fill(FillParams::default()), Underlay::None),
        (
            "satin_a30",
            StitchKind::Satin(SatinParams { angle_deg: Some(30.0), ..Default::default() }),
            Underlay::None,
        ),
        (
            "satin_a30_loop",
            StitchKind::Satin(SatinParams { angle_deg: Some(30.0), centre_line: true, ..Default::default() }),
            Underlay::None,
        ),
        (
            "satin_a0_ul",
            StitchKind::Satin(SatinParams { angle_deg: Some(0.0), ..Default::default() }),
            Underlay::Auto,
        ),
        (
            "contour_rings",
            StitchKind::Contour(ContourParams { spacing: 0.8, spiral: false, ..Default::default() }),
            Underlay::None,
        ),
        ("applique", StitchKind::Applique(AppliqueParams::default()), Underlay::Auto),
        ("manual", StitchKind::Manual, Underlay::Auto),
    ]
    .into_iter()
    .chain(k2_kinds())
    .collect()
}

/// Wave-K2 effects (D-45). Kinds ending in `_lines` get two angle lines (IN-09).
fn k2_kinds() -> Vec<(&'static str, StitchKind, Underlay)> {
    let sat = |p: SatinParams| StitchKind::Satin(p);
    let grad = Some(DensityProfile {
        stops: vec![DensityStop { at: 0.0, factor: 1.0 }, DensityStop { at: 1.0, factor: 4.0 }],
    });
    let rough = Some(RoughEdge::default());
    let legacy = SatinParams { auto_spacing: false, push_comp: Some(0.0), ..Default::default() };
    vec![
        ("satin_legacy", sat(legacy.clone()), Underlay::None),
        ("satin_rough", sat(SatinParams { rough_edge: rough.clone(), ..Default::default() }), Underlay::None),
        (
            "satin_rough_a",
            sat(SatinParams {
                rough_edge: Some(RoughEdge { sides: EdgeSides::A, randomness: 0.0, ..Default::default() }),
                ..Default::default()
            }),
            Underlay::None,
        ),
        (
            "satin_grad",
            sat(SatinParams { density_profile: grad.clone(), ..Default::default() }),
            Underlay::None,
        ),
        (
            "satin_mitre",
            sat(SatinParams { corner: CornerStyle::Mitre, ..Default::default() }),
            Underlay::None,
        ),
        ("satin_cap", sat(SatinParams { corner: CornerStyle::Cap, ..Default::default() }), Underlay::None),
        (
            "satin_overlap",
            sat(SatinParams { corner: CornerStyle::Overlap, ..Default::default() }),
            Underlay::None,
        ),
        (
            "satin_mitre_loop",
            sat(SatinParams {
                corner: CornerStyle::Mitre,
                centre_line: true,
                width: 4.0,
                ..Default::default()
            }),
            Underlay::None,
        ),
        (
            "satin_cap_loop",
            sat(SatinParams {
                corner: CornerStyle::Cap,
                centre_line: true,
                width: 4.0,
                ..Default::default()
            }),
            Underlay::None,
        ),
        ("satin_raised", sat(SatinParams { layers: 3, ..Default::default() }), Underlay::Auto),
        ("satin_along", sat(SatinParams { along: true, ..Default::default() }), Underlay::None),
        (
            "satin_pull_sides",
            sat(SatinParams { pull_comp_sides: Some([0.8, 0.0]), ..Default::default() }),
            Underlay::None,
        ),
        (
            "satin_a30_grad",
            sat(SatinParams { angle_deg: Some(30.0), density_profile: grad.clone(), ..Default::default() }),
            Underlay::None,
        ),
        ("satin_lines", sat(SatinParams::default()), Underlay::None),
        (
            "fill_random",
            StitchKind::Fill(FillParams { random_offset: 1.0, ..Default::default() }),
            Underlay::None,
        ),
        (
            "fill_rough",
            StitchKind::Fill(FillParams { rough_edge: rough, ..Default::default() }),
            Underlay::None,
        ),
        (
            "fill_grad",
            StitchKind::Fill(FillParams { density_profile: grad, ..Default::default() }),
            Underlay::None,
        ),
        ("fill_lines", StitchKind::Fill(FillParams::default()), Underlay::None),
        ("fill_lines_ul", StitchKind::Fill(FillParams::default()), Underlay::Auto),
    ]
}

/// Two angle lines across the shape's bounds for `*_lines*` kinds: 20° on the left, 110° on
/// the right.
fn angle_lines_for(kname: &str, shape: &Shape) -> Vec<[Point; 2]> {
    if !kname.contains("_lines") {
        return Vec::new();
    }
    let b = match shape {
        Shape::Path { path } => path.bounds(),
        _ => return Vec::new(),
    };
    let line = |cx: f64, cy: f64, deg: f64| {
        let d =
            Point::new(deg.to_radians().cos(), deg.to_radians().sin()) * (0.3 * b.height().max(b.width()));
        [Point::new(cx, cy) - d, Point::new(cx, cy) + d]
    };
    let cy = b.center().y;
    vec![line(b.min.x + 0.2 * b.width(), cy, 20.0), line(b.min.x + 0.8 * b.width(), cy, 110.0)]
}

const CELL: f64 = 50.0;
const COLS: usize = 4;

fn outline(shape: &Shape) -> Vec<Vec<Point>> {
    match shape {
        Shape::Path { path } => path
            .flatten(0.05)
            .into_iter()
            .map(|l| if l.closed { close(l.points) } else { l.points })
            .collect(),
        Shape::Column { rail_a, rail_b, .. } => {
            rail_a.flatten(0.05).into_iter().chain(rail_b.flatten(0.05)).map(|l| l.points).collect()
        }
        _ => vec![],
    }
}

fn close(mut v: Vec<Point>) -> Vec<Point> {
    if let Some(f) = v.first().copied() {
        v.push(f);
    }
    v
}

// ---------------------------------------------------------------------------------------
// Minimal PNG output (uncompressed deflate) for quick inspection without a browser.
// ---------------------------------------------------------------------------------------

struct Canvas {
    w: usize,
    h: usize,
    px: Vec<[f32; 3]>,
    scale: f64,
    origin: Point,
}

impl Canvas {
    fn new(w: usize, h: usize, scale: f64, origin: Point) -> Canvas {
        Canvas { w, h, px: vec![[1.0; 3]; w * h], scale, origin }
    }

    fn to_px(&self, q: Point) -> (f64, f64) {
        ((q.x - self.origin.x) * self.scale, (q.y - self.origin.y) * self.scale)
    }

    fn blend(&mut self, x: i64, y: i64, c: [f32; 3], a: f32) {
        if x < 0 || y < 0 || x as usize >= self.w || y as usize >= self.h {
            return;
        }
        let p = &mut self.px[y as usize * self.w + x as usize];
        for k in 0..3 {
            p[k] = p[k] * (1.0 - a) + c[k] * a;
        }
    }

    fn line(&mut self, a: Point, b: Point, c: [f32; 3], alpha: f32) {
        let (x0, y0) = self.to_px(a);
        let (x1, y1) = self.to_px(b);
        let n = ((x1 - x0).abs().max((y1 - y0).abs()).ceil() as usize).clamp(1, 100_000);
        let mut last_px = (i64::MIN, i64::MIN);
        for i in 0..=n {
            let t = i as f64 / n as f64;
            let x = x0 + (x1 - x0) * t;
            let y = y0 + (y1 - y0) * t;
            let (ix, iy) = (x.round() as i64, y.round() as i64);
            if (ix, iy) != last_px {
                self.blend(ix, iy, c, alpha);
                last_px = (ix, iy);
            }
        }
    }

    fn dot(&mut self, q: Point, r: i64, c: [f32; 3]) {
        let (x, y) = self.to_px(q);
        for dy in -r..=r {
            for dx in -r..=r {
                if dx * dx + dy * dy <= r * r {
                    self.blend(x.round() as i64 + dx, y.round() as i64 + dy, c, 1.0);
                }
            }
        }
    }

    fn png(&self) -> Vec<u8> {
        let mut raw = Vec::with_capacity((self.w * 3 + 1) * self.h);
        for y in 0..self.h {
            raw.push(0);
            for x in 0..self.w {
                for k in 0..3 {
                    raw.push((self.px[y * self.w + x][k].clamp(0.0, 1.0) * 255.0) as u8);
                }
            }
        }
        let mut z = vec![0x78, 0x01];
        let chunks: Vec<&[u8]> = raw.chunks(65_535).collect();
        for (i, ch) in chunks.iter().enumerate() {
            z.push(u8::from(i + 1 == chunks.len()));
            let len = ch.len() as u16;
            z.extend_from_slice(&len.to_le_bytes());
            z.extend_from_slice(&(!len).to_le_bytes());
            z.extend_from_slice(ch);
        }
        let (mut s1, mut s2) = (1u32, 0u32);
        for &b in &raw {
            s1 = (s1 + b as u32) % 65_521;
            s2 = (s2 + s1) % 65_521;
        }
        z.extend_from_slice(&((s2 << 16) | s1).to_be_bytes());
        let mut out = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        let mut ihdr = Vec::new();
        ihdr.extend_from_slice(&(self.w as u32).to_be_bytes());
        ihdr.extend_from_slice(&(self.h as u32).to_be_bytes());
        ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
        chunk(&mut out, b"IHDR", &ihdr);
        chunk(&mut out, b"IDAT", &z);
        chunk(&mut out, b"IEND", &[]);
        out
    }
}

fn crc32(data: &[u8]) -> u32 {
    let mut c = 0xFFFF_FFFFu32;
    for &b in data {
        c ^= b as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
        }
    }
    !c
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let mut body = kind.to_vec();
    body.extend_from_slice(data);
    out.extend_from_slice(&body);
    out.extend_from_slice(&crc32(&body).to_be_bytes());
}

/// Render one object's stitches to a PNG (`px_per_mm` resolution, `view` in mm).
fn render_png(shape: &Shape, s: &kasnak_core::ObjectStitches, view: Rect, px_per_mm: f64) -> Vec<u8> {
    let w = (view.width() * px_per_mm).ceil() as usize + 1;
    let h = (view.height() * px_per_mm).ceil() as usize + 1;
    let mut cv = Canvas::new(w, h, px_per_mm, view.min);
    for line in outline(shape) {
        for seg in line.windows(2) {
            cv.line(seg[0], seg[1], [0.6, 0.6, 0.6], 1.0);
        }
    }
    let mut last: Option<Point> = None;
    for c in &s.stitches {
        match c.kind {
            CmdKind::Stitch => {
                if let Some(l) = last {
                    cv.line(l, c.pos(), [0.1, 0.25, 0.75], 0.7);
                }
            }
            CmdKind::Jump => {
                if let Some(l) = last {
                    cv.line(l, c.pos(), [0.9, 0.1, 0.1], 0.9);
                }
            }
            _ => {}
        }
        if c.is_move() {
            last = Some(c.pos());
        }
    }
    for c in &s.stitches {
        match c.kind {
            CmdKind::Stitch if px_per_mm >= 15.0 => cv.dot(c.pos(), 1, [0.0, 0.0, 0.0]),
            CmdKind::Trim => cv.dot(c.pos(), 4, [0.9, 0.1, 0.1]),
            CmdKind::Stop => cv.dot(c.pos(), 5, [0.1, 0.4, 0.95]),
            _ => {}
        }
    }
    if let (Some(e), Some(x)) = (s.entry(), s.exit()) {
        cv.dot(e, 5, [0.1, 0.7, 0.2]);
        cv.dot(x, 4, [0.95, 0.45, 0.05]);
    }
    cv.png()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() >= 4 && args[2] == "--png" {
        // preview <out_dir> --png <kind> <shape> [px_per_mm] [x0 y0 x1 y1]
        let out_dir = &args[1];
        std::fs::create_dir_all(out_dir).expect("create output dir");
        let machine = builtin_machines().remove(0);
        let fabric = builtin_fabrics().remove(0);
        let ctx = GenContext { fabric: &fabric, machine: &machine };
        let kname = &args[3];
        let sname = args.get(4).cloned().unwrap_or_default();
        let ppm: f64 = args.get(5).and_then(|v| v.parse().ok()).unwrap_or(12.0);
        let (_, kind, underlay) = kinds().into_iter().find(|k| k.0 == kname).expect("unknown kind");
        let (_, shape) = shapes().into_iter().find(|s| s.0 == sname).expect("unknown shape");
        let mut obj = Object::new(shape.clone(), kind, 0);
        obj.underlay = underlay;
        obj.angle_lines = angle_lines_for(kname, &shape);
        let s = generate(&obj, &ctx).expect("generate");
        let view = if args.len() >= 10 {
            let v: Vec<f64> = args[6..10].iter().map(|a| a.parse().unwrap_or(0.0)).collect();
            Rect::new(p(v[0], v[1]), p(v[2], v[3]))
        } else {
            s.bounds().inflate(2.0)
        };
        let file = format!("{out_dir}/{kname}_{sname}.png");
        std::fs::write(&file, render_png(&shape, &s, view, ppm)).expect("write png");
        println!(
            "{file}: {} stitches, {} jumps, {} trims",
            s.stitch_count(),
            s.stitches.iter().filter(|c| c.kind == CmdKind::Jump).count(),
            s.stitches.iter().filter(|c| c.kind == CmdKind::Trim).count()
        );
        return;
    }
    let out_dir = args.get(1).cloned().unwrap_or_else(|| "target-stitch/preview".to_string());
    std::fs::create_dir_all(&out_dir).expect("create output dir");
    let machine = builtin_machines().remove(0);
    let fabric = builtin_fabrics().remove(0);
    let ctx = GenContext { fabric: &fabric, machine: &machine };
    let shapes = shapes();
    let rows = shapes.len().div_ceil(COLS);
    let mut index = String::from(
        "<!doctype html><meta charset=utf-8><title>Kasnak stitch preview</title><body style='font-family:sans-serif'>",
    );
    for (kname, kind, underlay) in kinds() {
        let mut svg = String::new();
        let (w, h) = (COLS as f64 * CELL, rows as f64 * CELL);
        let _ = write!(
            svg,
            "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 {w} {h}' width='{}' height='{}' style='background:#fff'>",
            w * 8.0,
            h * 8.0
        );
        let mut total = 0usize;
        for (i, (sname, shape)) in shapes.iter().enumerate() {
            let ox = (i % COLS) as f64 * CELL + CELL / 2.0;
            let oy = (i / COLS) as f64 * CELL + CELL / 2.0;
            let mut obj = Object::new(shape.clone(), kind.clone(), 0);
            obj.underlay = underlay.clone();
            obj.angle_lines = angle_lines_for(kname, shape);
            let _ = write!(svg, "<g transform='translate({ox} {oy})'>");
            for line in outline(shape) {
                let pts: Vec<String> = line.iter().map(|q| format!("{:.3},{:.3}", q.x, q.y)).collect();
                let _ = write!(
                    svg,
                    "<polyline points='{}' fill='none' stroke='#ccc' stroke-width='0.15'/>",
                    pts.join(" ")
                );
            }
            match generate(&obj, &ctx) {
                Ok(s) => {
                    total += s.stitch_count();
                    let mut cur: Vec<Point> = Vec::new();
                    let mut last: Option<Point> = None;
                    let flush = |cur: &mut Vec<Point>, svg: &mut String| {
                        if cur.len() > 1 {
                            let pts: Vec<String> =
                                cur.iter().map(|q| format!("{:.3},{:.3}", q.x, q.y)).collect();
                            let _ = write!(
                                svg,
                                "<polyline points='{}' fill='none' stroke='#1d4ed8' stroke-opacity='0.75' stroke-width='0.12'/>",
                                pts.join(" ")
                            );
                        }
                        cur.clear();
                    };
                    for c in &s.stitches {
                        match c.kind {
                            CmdKind::Stitch => {
                                if cur.is_empty()
                                    && let Some(l) = last
                                {
                                    cur.push(l);
                                }
                                cur.push(c.pos());
                                let _ = write!(
                                    svg,
                                    "<circle cx='{:.3}' cy='{:.3}' r='0.08' fill='#000'/>",
                                    c.x, c.y
                                );
                            }
                            CmdKind::Jump => {
                                flush(&mut cur, &mut svg);
                                if let Some(l) = last {
                                    let _ = write!(
                                        svg,
                                        "<line x1='{:.3}' y1='{:.3}' x2='{:.3}' y2='{:.3}' stroke='#dc2626' stroke-width='0.15' stroke-dasharray='0.6 0.4'/>",
                                        l.x, l.y, c.x, c.y
                                    );
                                }
                            }
                            CmdKind::Trim => {
                                flush(&mut cur, &mut svg);
                                let _ = write!(
                                    svg,
                                    "<path d='M{} {}l1 1m0 -1l-1 1' stroke='#dc2626' stroke-width='0.2' transform='translate(-0.5 -0.5)'/>",
                                    c.x, c.y
                                );
                            }
                            CmdKind::Stop => {
                                flush(&mut cur, &mut svg);
                                let _ = write!(
                                    svg,
                                    "<circle cx='{}' cy='{}' r='1' fill='none' stroke='#2563eb' stroke-width='0.3'/>",
                                    c.x, c.y
                                );
                            }
                            _ => {}
                        }
                        if c.is_move() {
                            last = Some(c.pos());
                        }
                    }
                    flush(&mut cur, &mut svg);
                    if let (Some(e), Some(x)) = (s.entry(), s.exit()) {
                        let _ = write!(svg, "<circle cx='{}' cy='{}' r='0.6' fill='#16a34a'/>", e.x, e.y);
                        let _ = write!(svg, "<circle cx='{}' cy='{}' r='0.45' fill='#ea580c'/>", x.x, x.y);
                    }
                    let b: Rect = s.bounds();
                    let _ = write!(
                        svg,
                        "<text x='{}' y='{}' font-size='2.2' fill='#444'>{sname}: {} st, {} jumps, {} trims ({:.1}×{:.1})</text>",
                        -CELL / 2.0 + 1.0,
                        CELL / 2.0 - 1.5,
                        s.stitch_count(),
                        s.stitches.iter().filter(|c| c.kind == CmdKind::Jump).count(),
                        s.stitches.iter().filter(|c| c.kind == CmdKind::Trim).count(),
                        b.width(),
                        b.height()
                    );
                }
                Err(e) => {
                    let _ = write!(
                        svg,
                        "<text x='{}' y='0' font-size='2.5' fill='#dc2626'>{sname}: {e}</text>",
                        -CELL / 2.0 + 1.0
                    );
                }
            }
            svg.push_str("</g>");
        }
        svg.push_str("</svg>");
        let file = format!("{out_dir}/{kname}.svg");
        std::fs::write(&file, svg).expect("write svg");
        println!("{file}: {total} stitches");
        let _ =
            write!(index, "<h2>{kname}</h2><img src='{kname}.svg' style='width:100%;border:1px solid #ddd'>");
    }
    std::fs::write(format!("{out_dir}/index.html"), index).expect("write index");
}

/// Lettering-like open S stroke (two arcs of radius `r`).
fn s_stroke(r: f64) -> Path {
    let mut pts = Vec::new();
    for i in 0..=60 {
        let a = (-10.0f64).to_radians() - (260.0f64).to_radians() * i as f64 / 60.0;
        pts.push(p(r * a.cos(), -r + r * a.sin()));
    }
    for i in 1..=60 {
        let a = (-90.0f64).to_radians() + (260.0f64).to_radians() * i as f64 / 60.0;
        pts.push(p(r * a.cos(), r + r * a.sin()));
    }
    Path::polyline(&pts, false)
}

/// The red ring of `tests/samples/svg/logo_holes.svg` at 90 mm design width.
fn logo_ring() -> Path {
    let mut ring = Path::ellipse(0.0, 0.0, 14.705882352941178, 14.705882352941178);
    ring.subpaths.extend(Path::ellipse(0.0, 0.0, 8.823529411764707, 8.823529411764707).subpaths);
    ring
}

/// The 5-point star of `tests/qa/inputs/fill_star_internal_trims.kas`.
fn qa_star() -> Path {
    let pts: Vec<Point> = (0..10)
        .map(|i| {
            let a = i as f64 / 10.0 * std::f64::consts::TAU - std::f64::consts::FRAC_PI_2;
            let r = if i % 2 == 0 { 25.0 } else { 10.0 };
            p(r * a.cos(), r * a.sin())
        })
        .collect();
    Path::polyline(&pts, true)
}
