//! Fabric under the stitches (AP-07): appliqué pieces drawn as filled regions after the
//! background and before every stitch, so the cover stitches frame the fabric like the sewn
//! piece.
//!
//! - **Coverage:** even-odd scanline fill of the outline rings (inner rings are holes) with 4
//!   sub-rows per pixel and exact horizontal coverage, then a small box blur (≈ 0.08 mm) for a
//!   soft cut edge.
//! - **Depth:** a faint shadow (offset 0.12 / 0.18 mm towards the bottom-right, blurred 0.3 mm)
//!   and a slightly darker rim make the piece read as a layer of cloth on the ground fabric.
//! - **Plain colours** get a plain-weave texture (yarns ≈ 0.5 mm, rounded shading, warp and weft
//!   alternating) that fades out when yarns get smaller than ~2 px, plus a faint grain.
//! - **Photos / prints** are tiled every `size_mm` (square tiles from the image's centre
//!   square, like the canvas layer), resampled once per region to the output scale.
//!
//! With no regions nothing is drawn and renders stay byte-identical.

use crate::canvas::Canvas;
use kasnak_core::{Point, Rgb};
use std::sync::Arc;

/// Default tile size of fabric photos (mm), as on the canvas (`AppliqueFabricLayer`).
pub const FABRIC_TILE_MM: f64 = 40.0;
/// Colour of a fabric whose photo is missing or unreadable (light linen, as on the canvas).
pub const FABRIC_FALLBACK: Rgb = Rgb::new(0xd9, 0xc7, 0xa7);

const SUB: usize = 4;
const FEATHER_MM: f64 = 0.08;
const SHADOW_OFFSET_MM: (f64, f64) = (0.12, 0.18);
const SHADOW_BLUR_MM: f64 = 0.3;
const SHADOW_ALPHA: f32 = 0.22;
const RIM_DARKEN: f32 = 0.22;
const YARN_MM: f64 = 0.5;
const WEAVE_AMPLITUDE: f32 = 0.11;
const GRAIN_AMPLITUDE: f32 = 0.018;
/// Regions with more outline points than this are skipped (corrupt input guard).
const MAX_POINTS: usize = 500_000;
/// Largest side of a tile after resampling (pixels).
const MAX_TILE_PX: f64 = 2048.0;

/// A decoded fabric image: straight RGBA8, row-major.
#[derive(Debug, Clone, PartialEq)]
pub struct FabricTile {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// `width × height × 4` bytes.
    pub rgba: Vec<u8>,
}

impl FabricTile {
    /// A tile from straight RGBA8 pixels; `None` when the buffer does not match the size.
    pub fn new(width: u32, height: u32, rgba: Vec<u8>) -> Option<FabricTile> {
        (width > 0 && height > 0 && rgba.len() == width as usize * height as usize * 4)
            .then_some(FabricTile { width, height, rgba })
    }

    /// The centre square of a decoded photo, area-averaged down to at most `max_side` pixels
    /// (keeps cached tiles small; renders resample again to their own scale).
    pub fn square(width: u32, height: u32, rgba: Vec<u8>, max_side: u32) -> Option<FabricTile> {
        let full = FabricTile::new(width, height, rgba)?;
        let side = width.min(height);
        let n = side.min(max_side.max(2));
        if n == width && n == height {
            return Some(full);
        }
        let px = resample_square(&full, n as usize);
        let rgba = px.iter().flat_map(|p| p.map(|v| (v * 255.0 + 0.5).clamp(0.0, 255.0) as u8)).collect();
        FabricTile::new(n, n, rgba)
    }
}

/// How a fabric region is filled.
#[derive(Debug, Clone, PartialEq)]
pub enum FabricFill {
    /// Plain fabric of this colour, with a light woven texture.
    Color(Rgb),
    /// A photo or print, tiled every `size_mm` in both directions (the image's centre square).
    Tile {
        /// The decoded image.
        tile: Arc<FabricTile>,
        /// Side of one tile on the fabric (mm); see [`FABRIC_TILE_MM`].
        size_mm: f64,
    },
}

/// A piece of fabric under the stitches (an appliqué piece, AP-07).
#[derive(Debug, Clone, PartialEq)]
pub struct FabricRegion {
    /// Closed outline rings in design mm; overlapping rings follow the even-odd rule (holes).
    pub rings: Vec<Vec<Point>>,
    /// Colour or photo of the fabric.
    pub fill: FabricFill,
}

/// Paint `regions` (in order) onto the canvas; `scale` px/mm, `origin` = pixel of (0, 0).
pub(crate) fn paint(canvas: &mut Canvas, regions: &[FabricRegion], scale: f64, origin: (f64, f64)) {
    for r in regions {
        paint_region(canvas, r, scale, origin);
    }
}

fn paint_region(canvas: &mut Canvas, region: &FabricRegion, scale: f64, origin: (f64, f64)) {
    if !(scale.is_finite() && scale > 0.0) {
        return;
    }
    let total: usize = region.rings.iter().map(Vec::len).sum();
    if total > MAX_POINTS {
        return;
    }
    // Rings in pixels (valid points only, at least 3 per ring).
    let rings: Vec<Vec<(f64, f64)>> = region
        .rings
        .iter()
        .map(|ring| {
            ring.iter()
                .filter(|p| p.x.is_finite() && p.y.is_finite() && p.x.abs() < 1e4 && p.y.abs() < 1e4)
                .map(|p| (origin.0 + p.x * scale, origin.1 + p.y * scale))
                .collect::<Vec<_>>()
        })
        .filter(|r| r.len() >= 3)
        .collect();
    if rings.is_empty() {
        return;
    }
    let feather = ((FEATHER_MM * scale).round() as usize).min(6);
    let blur = ((SHADOW_BLUR_MM * scale).round() as usize).clamp(1, 24);
    let off = (
        (SHADOW_OFFSET_MM.0 * scale).round().max(1.0) as isize,
        (SHADOW_OFFSET_MM.1 * scale).round().max(1.0) as isize,
    );
    let margin = (blur + feather + 2) as f64 + off.0.max(off.1) as f64;
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for &(x, y) in rings.iter().flatten() {
        x0 = x0.min(x);
        y0 = y0.min(y);
        x1 = x1.max(x);
        y1 = y1.max(y);
    }
    let bx0 = ((x0 - margin).floor().max(0.0)) as usize;
    let by0 = ((y0 - margin).floor().max(0.0)) as usize;
    let bx1 = ((x1 + margin).ceil().min(canvas.w as f64)) as usize;
    let by1 = ((y1 + margin).ceil().min(canvas.h as f64)) as usize;
    if bx0 >= bx1 || by0 >= by1 {
        return;
    }
    let (w, h) = (bx1 - bx0, by1 - by0);
    let cover = coverage(&rings, bx0 as f64, by0 as f64, w, h);
    let mut piece = cover.clone();
    box_blur(&mut piece, w, h, feather);
    let mut soft = cover;
    box_blur(&mut soft, w, h, blur);

    // Shadow (outside the piece only shows where the fabric does not cover it).
    for y in 0..h {
        let sy = y as isize - off.1;
        if sy < 0 || sy >= h as isize {
            continue;
        }
        for x in 0..w {
            let sx = x as isize - off.0;
            if sx < 0 || sx >= w as isize {
                continue;
            }
            let a = soft[sy as usize * w + sx as usize] * SHADOW_ALPHA;
            if a > 0.002 {
                canvas.blend_at(bx0 + x, by0 + y, [0.0; 3], a);
            }
        }
    }

    // The fabric itself.
    let fill = Filler::new(&region.fill, scale);
    let fade = ((YARN_MM * scale - 2.0) / 3.0).clamp(0.0, 1.0) as f32;
    for y in 0..h {
        let py = by0 + y;
        let y_mm = (py as f64 + 0.5 - origin.1) / scale;
        for x in 0..w {
            let a = piece[y * w + x];
            if a <= 0.002 {
                continue;
            }
            let px = bx0 + x;
            let x_mm = (px as f64 + 0.5 - origin.0) / scale;
            let (rgb, ta) = fill.sample(x_mm, y_mm, px, py, fade);
            // Darker rim near the cut edge (soft < 1 close to the outline).
            let rim = (1.0 - soft[y * w + x]).clamp(0.0, 1.0);
            let k = 1.0 - RIM_DARKEN * rim;
            canvas.blend_at(px, py, rgb.map(|c| (c * k).clamp(0.0, 1.0)), a.min(1.0) * ta);
        }
    }
}

/// Even-odd coverage (0..1) of the rings over the pixel box at (`bx`, `by`), `w × h` pixels.
fn coverage(rings: &[Vec<(f64, f64)>], bx: f64, by: f64, w: usize, h: usize) -> Vec<f32> {
    // Edges (top point first), sorted by top y.
    let mut edges: Vec<[f64; 4]> = Vec::new();
    for ring in rings {
        for i in 0..ring.len() {
            let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
            if (a.1 - b.1).abs() < 1e-12 {
                continue;
            }
            let (t, u) = if a.1 < b.1 { (a, b) } else { (b, a) };
            edges.push([t.0 - bx, t.1 - by, u.0 - bx, u.1 - by]);
        }
    }
    edges.sort_by(|p, q| p[1].total_cmp(&q[1]));
    let mut out = vec![0f32; w * h];
    let mut active: Vec<usize> = Vec::new();
    let mut next = 0;
    let mut xs: Vec<f64> = Vec::new();
    let step = 1.0 / SUB as f32;
    for row in 0..h {
        for s in 0..SUB {
            let ys = row as f64 + (s as f64 + 0.5) / SUB as f64;
            while next < edges.len() && edges[next][1] <= ys {
                active.push(next);
                next += 1;
            }
            active.retain(|&e| edges[e][3] > ys);
            xs.clear();
            for &e in &active {
                let [xa, ya, xb, yb] = edges[e];
                if ys >= ya && ys < yb {
                    xs.push(xa + (ys - ya) * (xb - xa) / (yb - ya));
                }
            }
            xs.sort_by(f64::total_cmp);
            let line = &mut out[row * w..(row + 1) * w];
            for pair in xs.as_chunks::<2>().0 {
                span(line, pair[0], pair[1], step);
            }
        }
    }
    out
}

/// Add `weight × covered fraction` of [a, b) to the pixels of one row.
fn span(line: &mut [f32], a: f64, b: f64, weight: f32) {
    let w = line.len() as f64;
    let (a, b) = (a.clamp(0.0, w), b.clamp(0.0, w));
    if b <= a {
        return;
    }
    let (ia, ib) = (a.floor() as usize, b.floor() as usize);
    if ia == ib {
        line[ia.min(line.len() - 1)] += weight * (b - a) as f32;
        return;
    }
    line[ia] += weight * (ia as f64 + 1.0 - a) as f32;
    let end = ib.min(line.len());
    for v in &mut line[ia + 1..end] {
        *v += weight;
    }
    if ib < line.len() {
        line[ib] += weight * (b - ib as f64) as f32;
    }
}

/// Separable box blur of radius `r` (zero outside).
fn box_blur(m: &mut [f32], w: usize, h: usize, r: usize) {
    if r == 0 {
        return;
    }
    let norm = 1.0 / (2 * r + 1) as f32;
    let mut tmp = vec![0f32; w.max(h)];
    for y in 0..h {
        let row = &mut m[y * w..(y + 1) * w];
        blur_line(row, &mut tmp[..w], r, norm);
    }
    let mut col = vec![0f32; h];
    for x in 0..w {
        for y in 0..h {
            col[y] = m[y * w + x];
        }
        blur_line(&mut col, &mut tmp[..h], r, norm);
        for y in 0..h {
            m[y * w + x] = col[y];
        }
    }
}

fn blur_line(v: &mut [f32], tmp: &mut [f32], r: usize, norm: f32) {
    let n = v.len();
    let mut sum = 0f32;
    for &x in v.iter().take(r.min(n)) {
        sum += x;
    }
    for i in 0..n {
        if i + r < n {
            sum += v[i + r];
        }
        if i > r {
            sum -= v[i - r - 1];
        }
        tmp[i] = sum * norm;
    }
    v.copy_from_slice(tmp);
}

/// Samples the fabric colour at a point.
enum Filler {
    Plain([f32; 3]),
    Tile { px: Vec<[f32; 4]>, n: usize, size_mm: f64 },
}

/// Shading profile of a round yarn across its width (sin(πt), mean ≈ 2/π).
fn yarn(t: f64) -> f32 {
    (std::f64::consts::PI * t).sin() as f32
}

impl Filler {
    fn new(fill: &FabricFill, scale: f64) -> Filler {
        match fill {
            FabricFill::Color(c) => Filler::Plain([c.r, c.g, c.b].map(|v| f32::from(v) / 255.0)),
            FabricFill::Tile { tile, size_mm } => {
                let size = if size_mm.is_finite() && *size_mm > 0.1 { *size_mm } else { FABRIC_TILE_MM };
                let n = (size * scale).round().clamp(2.0, MAX_TILE_PX) as usize;
                Filler::Tile { px: resample_square(tile, n), n, size_mm: size }
            }
        }
    }

    fn sample(&self, x_mm: f64, y_mm: f64, px: usize, py: usize, fade: f32) -> ([f32; 3], f32) {
        match self {
            Filler::Plain(c) => {
                let (u, v) = (x_mm / YARN_MM, y_mm / YARN_MM);
                // Plain weave: warp (vertical) over weft (horizontal) on alternate cells.
                let warp_on_top = (u.floor() as i64 + v.floor() as i64).rem_euclid(2) == 0;
                let s = if warp_on_top { yarn(u - u.floor()) } else { yarn(v - v.floor()) };
                let weave = 1.0 + WEAVE_AMPLITUDE * fade * (s - 0.637);
                let grain = 1.0 + GRAIN_AMPLITUDE * (hash(px, py) - 0.5) * 2.0;
                (c.map(|v| (v * weave * grain).clamp(0.0, 1.0)), 1.0)
            }
            Filler::Tile { px: t, n, size_mm } => {
                let fx = (x_mm / size_mm).rem_euclid(1.0);
                let fy = (y_mm / size_mm).rem_euclid(1.0);
                let ix = ((fx * *n as f64) as usize).min(n - 1);
                let iy = ((fy * *n as f64) as usize).min(n - 1);
                let p = t[iy * n + ix];
                ([p[0], p[1], p[2]], p[3])
            }
        }
    }
}

/// Deterministic per-pixel noise in 0..1.
fn hash(x: usize, y: usize) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    (h & 0xFFFF) as f32 / 65535.0
}

/// The tile's centre square resampled to `n × n` straight RGBA (0..1): area average when
/// shrinking, bilinear when enlarging.
fn resample_square(tile: &FabricTile, n: usize) -> Vec<[f32; 4]> {
    let (w, h) = (tile.width as usize, tile.height as usize);
    let side = w.min(h);
    let (ox, oy) = ((w - side) / 2, (h - side) / 2);
    let src = |x: usize, y: usize| {
        let i = ((oy + y) * w + ox + x) * 4;
        let p = &tile.rgba[i..i + 4];
        [p[0], p[1], p[2], p[3]].map(|v| f32::from(v) / 255.0)
    };
    let mut out = vec![[0f32; 4]; n * n];
    if side >= n {
        for y in 0..n {
            let (y0, y1) = (y * side / n, ((y + 1) * side / n).max(y * side / n + 1));
            for x in 0..n {
                let (x0, x1) = (x * side / n, ((x + 1) * side / n).max(x * side / n + 1));
                let mut acc = [0f32; 4];
                for sy in y0..y1.min(side) {
                    for sx in x0..x1.min(side) {
                        let p = src(sx, sy);
                        for k in 0..4 {
                            acc[k] += p[k];
                        }
                    }
                }
                let cnt = ((y1.min(side) - y0) * (x1.min(side) - x0)).max(1) as f32;
                out[y * n + x] = acc.map(|v| v / cnt);
            }
        }
    } else {
        let f = side as f64 / n as f64;
        for y in 0..n {
            let sy = ((y as f64 + 0.5) * f - 0.5).clamp(0.0, (side - 1) as f64);
            let (y0, ty) = (sy.floor() as usize, (sy - sy.floor()) as f32);
            let y1 = (y0 + 1).min(side - 1);
            for x in 0..n {
                let sx = ((x as f64 + 0.5) * f - 0.5).clamp(0.0, (side - 1) as f64);
                let (x0, tx) = (sx.floor() as usize, (sx - sx.floor()) as f32);
                let x1 = (x0 + 1).min(side - 1);
                let (a, b, c, d) = (src(x0, y0), src(x1, y0), src(x0, y1), src(x1, y1));
                let mut p = [0f32; 4];
                for k in 0..4 {
                    let top = a[k] + (b[k] - a[k]) * tx;
                    let bottom = c[k] + (d[k] - c[k]) * tx;
                    p[k] = top + (bottom - top) * ty;
                }
                out[y * n + x] = p;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coverage_of_a_square_with_a_hole() {
        let outer = vec![(2.0, 2.0), (12.0, 2.0), (12.0, 12.0), (2.0, 12.0)];
        let hole = vec![(5.0, 5.0), (9.0, 5.0), (9.0, 9.0), (5.0, 9.0)];
        let c = coverage(&[outer.clone(), hole], 0.0, 0.0, 14, 14);
        let at = |x: usize, y: usize| c[y * 14 + x];
        assert!((at(3, 3) - 1.0).abs() < 1e-6, "inside");
        assert!(at(6, 6).abs() < 1e-6, "hole");
        assert!(at(0, 0).abs() < 1e-6 && at(13, 13).abs() < 1e-6, "outside");
        let sum: f32 = c.iter().sum();
        assert!((sum - (100.0 - 16.0)).abs() < 0.01, "area {sum}");
        // Half-pixel edges get half coverage.
        let c = coverage(&[vec![(1.5, 1.0), (4.0, 1.0), (4.0, 3.0), (1.5, 3.0)]], 0.0, 0.0, 5, 4);
        assert!((c[5 + 1] - 0.5).abs() < 1e-5, "row 1, column 1");
        assert!((c[5 + 2] - 1.0).abs() < 1e-5, "row 1, column 2");
    }

    #[test]
    fn blur_keeps_the_total() {
        let mut m = vec![0f32; 100];
        m[55] = 1.0;
        box_blur(&mut m, 10, 10, 2);
        let s: f32 = m.iter().sum();
        assert!((s - 1.0).abs() < 1e-5);
        assert!(m[55] < 0.1 && m[55] > 0.0);
    }

    #[test]
    fn tiles_are_resampled_from_the_centre_square() {
        // 4 × 2 image: left half black, right half white; centre square = columns 1..3.
        let mut rgba = Vec::new();
        for _ in 0..2 {
            for x in 0..4 {
                let v = if x < 2 { 0 } else { 255 };
                rgba.extend_from_slice(&[v, v, v, 255]);
            }
        }
        let t = FabricTile::new(4, 2, rgba).unwrap();
        let r = resample_square(&t, 2);
        assert_eq!(r.len(), 4);
        assert!(r[0][0] < 0.01 && r[1][0] > 0.99);
        let big = resample_square(&t, 8);
        assert_eq!(big.len(), 64);
        assert!(FabricTile::new(2, 2, vec![0; 3]).is_none());
    }
}
