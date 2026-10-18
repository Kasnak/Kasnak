//! Synthetic test images drawn in code (anti-aliased with 4×4 supersampling).
//! Shared by the integration tests and the `digitize_preview` example.
#![allow(dead_code)]

use image::{ImageFormat, RgbaImage};
use std::io::Cursor;

/// An inside test over pixel coordinates plus its bounding box.
pub struct Shape {
    pub bbox: (f64, f64, f64, f64),
    pub inside: Box<dyn Fn(f64, f64) -> bool>,
}

pub fn circle(cx: f64, cy: f64, r: f64) -> Shape {
    Shape {
        bbox: (cx - r, cy - r, cx + r, cy + r),
        inside: Box::new(move |x, y| (x - cx).hypot(y - cy) <= r),
    }
}

pub fn ring(cx: f64, cy: f64, r_in: f64, r_out: f64) -> Shape {
    Shape {
        bbox: (cx - r_out, cy - r_out, cx + r_out, cy + r_out),
        inside: Box::new(move |x, y| {
            let d = (x - cx).hypot(y - cy);
            d <= r_out && d >= r_in
        }),
    }
}

pub fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Shape {
    Shape { bbox: (x0, y0, x1, y1), inside: Box::new(move |x, y| x >= x0 && x <= x1 && y >= y0 && y <= y1) }
}

/// Even-odd polygon.
pub fn polygon(pts: Vec<(f64, f64)>) -> Shape {
    let bbox = pts.iter().fold((f64::MAX, f64::MAX, f64::MIN, f64::MIN), |b, p| {
        (b.0.min(p.0), b.1.min(p.1), b.2.max(p.0), b.3.max(p.1))
    });
    Shape {
        bbox,
        inside: Box::new(move |x, y| {
            let mut c = false;
            let n = pts.len();
            for i in 0..n {
                let (ax, ay) = pts[i];
                let (bx, by) = pts[(i + 1) % n];
                if (ay > y) != (by > y) && x < ax + (y - ay) / (by - ay) * (bx - ax) {
                    c = !c;
                }
            }
            c
        }),
    }
}

/// Capsule (thick line segment with round caps).
pub fn stroke(ax: f64, ay: f64, bx: f64, by: f64, half_width: f64) -> Shape {
    Shape {
        bbox: (
            ax.min(bx) - half_width,
            ay.min(by) - half_width,
            ax.max(bx) + half_width,
            ay.max(by) + half_width,
        ),
        inside: Box::new(move |x, y| {
            let (dx, dy) = (bx - ax, by - ay);
            let l2 = dx * dx + dy * dy;
            let t = if l2 > 0.0 { (((x - ax) * dx + (y - ay) * dy) / l2).clamp(0.0, 1.0) } else { 0.0 };
            (x - ax - dx * t).hypot(y - ay - dy * t) <= half_width
        }),
    }
}

/// Polyline stroke made of capsules.
pub fn polyline_stroke(pts: Vec<(f64, f64)>, half_width: f64) -> Shape {
    let segs: Vec<Shape> =
        pts.windows(2).map(|w| stroke(w[0].0, w[0].1, w[1].0, w[1].1, half_width)).collect();
    let bbox = segs.iter().fold((f64::MAX, f64::MAX, f64::MIN, f64::MIN), |b, s| {
        (b.0.min(s.bbox.0), b.1.min(s.bbox.1), b.2.max(s.bbox.2), b.3.max(s.bbox.3))
    });
    Shape { bbox, inside: Box::new(move |x, y| segs.iter().any(|s| (s.inside)(x, y))) }
}

pub fn star(cx: f64, cy: f64, r_out: f64, r_in: f64, points: usize) -> Shape {
    let pts = (0..points * 2)
        .map(|i| {
            let a = i as f64 * std::f64::consts::PI / points as f64 - std::f64::consts::FRAC_PI_2;
            let r = if i % 2 == 0 { r_out } else { r_in };
            (cx + r * a.cos(), cy + r * a.sin())
        })
        .collect();
    polygon(pts)
}

pub struct Canvas {
    pub img: RgbaImage,
}

impl Canvas {
    pub fn new(w: u32, h: u32, bg: [u8; 4]) -> Self {
        Canvas { img: RgbaImage::from_pixel(w, h, image::Rgba(bg)) }
    }

    /// Paint `shape` with `color` ("over" compositing, anti-aliased edges).
    pub fn fill(&mut self, shape: &Shape, color: [u8; 4]) -> &mut Self {
        let (w, h) = (self.img.width() as i64, self.img.height() as i64);
        let x0 = (shape.bbox.0.floor() as i64 - 1).clamp(0, w);
        let y0 = (shape.bbox.1.floor() as i64 - 1).clamp(0, h);
        let x1 = (shape.bbox.2.ceil() as i64 + 1).clamp(0, w);
        let y1 = (shape.bbox.3.ceil() as i64 + 1).clamp(0, h);
        for y in y0..y1 {
            for x in x0..x1 {
                let mut n = 0;
                for sy in 0..4 {
                    for sx in 0..4 {
                        if (shape.inside)(
                            x as f64 + (sx as f64 + 0.5) / 4.0,
                            y as f64 + (sy as f64 + 0.5) / 4.0,
                        ) {
                            n += 1;
                        }
                    }
                }
                if n == 0 {
                    continue;
                }
                let a = n as f64 / 16.0 * color[3] as f64 / 255.0;
                let d = self.img.get_pixel_mut(x as u32, y as u32);
                let da = d[3] as f64 / 255.0;
                let oa = a + da * (1.0 - a);
                for c in 0..3 {
                    let v = if oa > 0.0 {
                        (color[c] as f64 * a + d[c] as f64 * da * (1.0 - a)) / oa
                    } else {
                        0.0
                    };
                    d[c] = v.round().clamp(0.0, 255.0) as u8;
                }
                d[3] = (oa * 255.0).round() as u8;
            }
        }
        self
    }

    pub fn png(&self) -> Vec<u8> {
        let mut out = Vec::new();
        self.img.write_to(&mut Cursor::new(&mut out), ImageFormat::Png).expect("png encode");
        out
    }

    pub fn jpeg(&self, quality: u8) -> Vec<u8> {
        let rgb = image::DynamicImage::ImageRgba8(self.img.clone()).to_rgb8();
        let mut out = Vec::new();
        let enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality);
        rgb.write_with_encoder(enc).expect("jpeg encode");
        out
    }
}

pub const WHITE: [u8; 4] = [255, 255, 255, 255];
pub const CLEAR: [u8; 4] = [0, 0, 0, 0];
pub const RED: [u8; 4] = [220, 30, 30, 255];
pub const BLUE: [u8; 4] = [30, 70, 200, 255];
pub const NAVY: [u8; 4] = [20, 30, 90, 255];
pub const ORANGE: [u8; 4] = [245, 140, 20, 255];
pub const GREEN: [u8; 4] = [30, 150, 60, 255];
pub const BLACK: [u8; 4] = [15, 15, 15, 255];
pub const YELLOW: [u8; 4] = [250, 215, 30, 255];

/// A typical two-color badge logo: navy disc, orange star, at `size`×`size`.
pub fn badge_logo(size: u32) -> Canvas {
    let s = size as f64;
    let mut c = Canvas::new(size, size, WHITE);
    c.fill(&circle(s / 2.0, s / 2.0, s * 0.42), NAVY);
    c.fill(&star(s / 2.0, s / 2.0, s * 0.3, s * 0.13, 5), ORANGE);
    c
}

/// A busier multi-element logo: shapes, a ring, satin-like strokes and hairlines.
pub fn complex_logo(size: u32) -> Canvas {
    let s = size as f64;
    let mut c = Canvas::new(size, size, WHITE);
    c.fill(&ring(s * 0.5, s * 0.5, s * 0.40, s * 0.46), NAVY);
    c.fill(&circle(s * 0.5, s * 0.5, s * 0.36), YELLOW);
    c.fill(&star(s * 0.5, s * 0.42, s * 0.2, s * 0.09, 5), RED);
    c.fill(&rect(s * 0.24, s * 0.62, s * 0.76, s * 0.74), GREEN);
    c.fill(&stroke(s * 0.3, s * 0.80, s * 0.7, s * 0.80, s * 0.012), NAVY);
    c.fill(
        &polyline_stroke(
            vec![
                (s * 0.3, s * 0.68),
                (s * 0.4, s * 0.66),
                (s * 0.5, s * 0.70),
                (s * 0.6, s * 0.66),
                (s * 0.7, s * 0.68),
            ],
            s * 0.004,
        ),
        WHITE,
    );
    c
}

/// "Messy" artwork: the canvas washed out towards a warm grey paper (`fade` 0..1), blurred
/// (box blur of radius `blur` px, twice), with ±`noise` levels of deterministic noise, saved
/// as a low-quality JPEG — like a phone photo of a printed logo.
pub fn messy(c: &Canvas, fade: f64, blur: u32, noise: i32, quality: u8) -> Vec<u8> {
    let (w, h) = (c.img.width(), c.img.height());
    let paper = [228.0, 222.0, 205.0];
    let mut px: Vec<[f64; 3]> = c
        .img
        .pixels()
        .map(|p| {
            let mut o = [0.0; 3];
            for k in 0..3 {
                o[k] = p[k] as f64 * (1.0 - fade) + paper[k] * fade;
            }
            o
        })
        .collect();
    for _ in 0..2 {
        px = box_blur(&px, w as usize, h as usize, blur as usize);
    }
    let mut seed = 0x9E37_79B9u32;
    let mut out = Canvas::new(w, h, WHITE);
    for (i, p) in px.iter().enumerate() {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        let n = (seed % (2 * noise as u32 + 1)) as f64 - noise as f64;
        let v = |k: usize| (p[k] + n).round().clamp(0.0, 255.0) as u8;
        out.img.put_pixel(i as u32 % w, i as u32 / w, image::Rgba([v(0), v(1), v(2), 255]));
    }
    out.jpeg(quality)
}

fn box_blur(px: &[[f64; 3]], w: usize, h: usize, r: usize) -> Vec<[f64; 3]> {
    if r == 0 {
        return px.to_vec();
    }
    let pass = |src: &[[f64; 3]], horizontal: bool| -> Vec<[f64; 3]> {
        let mut out = vec![[0.0; 3]; w * h];
        for y in 0..h {
            for x in 0..w {
                let mut acc = [0.0; 3];
                let mut n = 0.0;
                for d in -(r as isize)..=(r as isize) {
                    let (xx, yy) =
                        if horizontal { (x as isize + d, y as isize) } else { (x as isize, y as isize + d) };
                    if xx < 0 || yy < 0 || xx >= w as isize || yy >= h as isize {
                        continue;
                    }
                    let q = src[yy as usize * w + xx as usize];
                    for k in 0..3 {
                        acc[k] += q[k];
                    }
                    n += 1.0;
                }
                out[y * w + x] = [acc[0] / n, acc[1] / n, acc[2] / n];
            }
        }
        out
    };
    let tmp = pass(px, true);
    pass(&tmp, false)
}
