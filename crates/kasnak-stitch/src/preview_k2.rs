//! Visual check of the wave-K2 stitch types (stitch-b): renders PNGs of run styles, appliqué
//! covers, stipple, cross-stitch and open fills.
//!
//! ```text
//! CARGO_TARGET_DIR=... cargo test -p kasnak-stitch --lib render_k2_previews -- --ignored
//! ```
//! Output: `$CARGO_TARGET_DIR/preview-k2/*.png` (never commit). Stitches blue, jumps red,
//! trims red dots, stops blue dots, outline grey.

use crate::tests_k2::{case_objects, gap_stats, gen_obj};
use kasnak_core::{CmdKind, ObjectStitches, Point, Rect, Shape};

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
        let mut last = (i64::MIN, i64::MIN);
        for i in 0..=n {
            let t = i as f64 / n as f64;
            let (ix, iy) = ((x0 + (x1 - x0) * t).round() as i64, (y0 + (y1 - y0) * t).round() as i64);
            if (ix, iy) != last {
                self.blend(ix, iy, c, alpha);
                last = (ix, iy);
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
        // Stored (uncompressed) deflate blocks.
        let mut z = vec![0x78, 0x01];
        let blocks: Vec<&[u8]> = raw.chunks(65_535).collect();
        for (i, b) in blocks.iter().enumerate() {
            z.push(u8::from(i + 1 == blocks.len()));
            let len = b.len() as u16;
            z.extend_from_slice(&len.to_le_bytes());
            z.extend_from_slice(&(!len).to_le_bytes());
            z.extend_from_slice(b);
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

fn outline(shape: &Shape) -> Vec<Vec<Point>> {
    match shape {
        Shape::Path { path } => path
            .flatten(0.05)
            .into_iter()
            .map(|pl| {
                let mut v = pl.points.clone();
                if pl.closed && !v.is_empty() {
                    v.push(v[0]);
                }
                v
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// Render stitches over the shape outline.
pub(crate) fn render(shape: &Shape, s: &ObjectStitches, px_per_mm: f64) -> Vec<u8> {
    let mut view = Rect::EMPTY;
    for l in outline(shape) {
        for q in l {
            view.include(q);
        }
    }
    for c in &s.stitches {
        view.include(c.pos());
    }
    let view = view.inflate(2.0);
    let w = (view.width() * px_per_mm).ceil() as usize + 1;
    let h = (view.height() * px_per_mm).ceil() as usize + 1;
    let mut cv = Canvas::new(w, h, px_per_mm, view.min);
    for line in outline(shape) {
        for seg in line.windows(2) {
            cv.line(seg[0], seg[1], [0.65, 0.65, 0.65], 1.0);
        }
    }
    let mut last: Option<Point> = None;
    for c in &s.stitches {
        match c.kind {
            CmdKind::Stitch => {
                if let Some(l) = last {
                    cv.line(l, c.pos(), [0.1, 0.2, 0.7], 0.75);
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
            CmdKind::Stitch if px_per_mm >= 12.0 => cv.dot(c.pos(), 1, [0.0, 0.0, 0.0]),
            CmdKind::Trim => cv.dot(c.pos(), 4, [0.9, 0.1, 0.1]),
            CmdKind::Stop => cv.dot(c.pos(), 5, [0.1, 0.4, 0.95]),
            _ => {}
        }
    }
    if let (Some(e), Some(x)) = (s.entry(), s.exit()) {
        cv.dot(e, 4, [0.1, 0.7, 0.2]);
        cv.dot(x, 3, [0.95, 0.45, 0.05]);
    }
    cv.png()
}

#[test]
#[ignore]
fn render_k2_previews() {
    let base = std::env::var("CARGO_TARGET_DIR").unwrap_or_else(|_| "target".into());
    let dir = format!("{base}/preview-k2");
    std::fs::create_dir_all(&dir).expect("create preview dir");
    let only = std::env::var("K2_ONLY").unwrap_or_default();
    for (name, obj, ppm) in case_objects() {
        if !only.is_empty() && !name.contains(&only) {
            continue;
        }
        match gen_obj(&obj) {
            Ok(s) => {
                let file = format!("{dir}/{name}.png");
                std::fs::write(&file, render(&obj.shape, &s, ppm)).expect("write png");
                println!("{name}: {} commands -> {file}", s.stitches.len());
                if name.starts_with("stipple") {
                    let (mean, p95, max, len) = gap_stats(&obj, &s, 1.0);
                    println!("    gaps mean {mean:.2} p95 {p95:.2} max {max:.2} mm, line {len:.0} mm");
                }
            }
            Err(e) => println!("{name}: ERROR {e}"),
        }
    }
}
