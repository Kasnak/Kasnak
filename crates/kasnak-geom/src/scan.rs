//! Scanline intersection: horizontal rows through polygons (even-odd), optionally in a
//! rotated frame for angled fills.
//!
//! Rows lie at `y = (index + phase) * spacing` on a **global** grid (independent of the
//! shape's position), so neighbouring objects with the same spacing share row positions.

use kasnak_core::fmath::KMath as _;
use crate::polygon::{Polygon, rotate_polygons};
use kasnak_core::Point;

/// Maximum number of rows a single scan may produce (protects against absurd spacing).
pub const MAX_ROWS: i64 = 2_000_000;

/// One scan row and the spans `(x0, x1)` (x0 < x1, sorted) where it is inside the shape.
#[derive(Debug, Clone, PartialEq)]
pub struct ScanRow {
    /// Global row index (`y = (index + phase) * spacing`).
    pub index: i64,
    /// Row position.
    pub y: f64,
    /// Inside spans, sorted by `x0`.
    pub spans: Vec<(f64, f64)>,
}

/// A rotated coordinate frame: `to_local` rotates by `-angle`, `to_world` by `+angle`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    cos: f64,
    sin: f64,
}

impl Frame {
    /// Frame whose local x axis points along `angle` (radians, clockwise on screen).
    pub fn new(angle: f64) -> Self {
        let a = if angle.is_finite() { angle } else { 0.0 };
        Frame { cos: a.k_cos(), sin: a.k_sin() }
    }

    /// World → local.
    pub fn to_local(&self, p: Point) -> Point {
        Point::new(p.x * self.cos + p.y * self.sin, -p.x * self.sin + p.y * self.cos)
    }

    /// Local → world.
    pub fn to_world(&self, p: Point) -> Point {
        Point::new(p.x * self.cos - p.y * self.sin, p.x * self.sin + p.y * self.cos)
    }

    /// Unit direction of the local x axis in world coordinates.
    pub fn axis(&self) -> Point {
        Point::new(self.cos, self.sin)
    }

    /// Rotation angle of the frame (radians).
    pub fn angle(&self) -> f64 {
        self.sin.k_atan2(self.cos)
    }
}

/// Horizontal scan rows through `polys` (even-odd over all rings).
///
/// Only rows with at least one span are returned, ordered by index. Returns an empty list
/// for invalid spacing or when more than [`MAX_ROWS`] rows would be needed.
pub fn scan_rows(polys: &[Polygon], spacing: f64, phase: f64) -> Vec<ScanRow> {
    if !spacing.is_finite() || spacing <= 0.0 || !phase.is_finite() {
        return Vec::new();
    }
    let mut edges: Vec<(Point, Point)> = Vec::new();
    let mut ymin = f64::INFINITY;
    let mut ymax = f64::NEG_INFINITY;
    for poly in polys {
        for ring in poly.rings() {
            let n = ring.len();
            if n < 3 {
                continue;
            }
            for i in 0..n {
                let a = ring[i];
                let b = ring[(i + 1) % n];
                if !a.is_finite() || !b.is_finite() || a.y == b.y {
                    continue;
                }
                ymin = ymin.min(a.y.min(b.y));
                ymax = ymax.max(a.y.max(b.y));
                edges.push((a, b));
            }
        }
    }
    if edges.is_empty() {
        return Vec::new();
    }
    let k0 = (ymin / spacing - phase).ceil() as i64;
    let k1 = (ymax / spacing - phase).floor() as i64;
    if k1 < k0 || k1 - k0 + 1 > MAX_ROWS {
        return Vec::new();
    }
    let nrows = (k1 - k0 + 1) as usize;
    let mut crossings: Vec<Vec<f64>> = vec![Vec::new(); nrows];
    let row_y = |k: i64| (k as f64 + phase) * spacing;
    for (a, b) in edges {
        let (lo, hi) = if a.y < b.y { (a.y, b.y) } else { (b.y, a.y) };
        // Half-open rule: rows with lo <= y < hi.
        let mut ks = (lo / spacing - phase).ceil() as i64 - 1;
        ks = ks.max(k0);
        while ks <= k1 && row_y(ks) < lo {
            ks += 1;
        }
        let mut k = ks;
        let inv = (b.x - a.x) / (b.y - a.y);
        while k <= k1 {
            let y = row_y(k);
            if y >= hi {
                break;
            }
            let x = a.x + (y - a.y) * inv;
            crossings[(k - k0) as usize].push(x);
            k += 1;
        }
    }
    let mut rows = Vec::new();
    for (i, mut xs) in crossings.into_iter().enumerate() {
        if xs.len() < 2 {
            continue;
        }
        xs.sort_by(f64::total_cmp);
        let mut spans = Vec::with_capacity(xs.len() / 2);
        for pair in xs.as_chunks::<2>().0 {
            if pair[1] - pair[0] > 1e-12 {
                spans.push((pair[0], pair[1]));
            }
        }
        if !spans.is_empty() {
            let k = k0 + i as i64;
            rows.push(ScanRow { index: k, y: row_y(k), spans });
        }
    }
    rows
}

/// Horizontal scan rows at the given positions (sorted ascending, e.g. a gradient density).
/// Row `i` gets `index = i`; rows without spans are left out. Invalid (non-finite) positions
/// are skipped; more than [`MAX_ROWS`] positions give an empty result.
pub fn scan_rows_at(polys: &[Polygon], ys: &[f64]) -> Vec<ScanRow> {
    if ys.len() as i64 > MAX_ROWS {
        return Vec::new();
    }
    let mut edges: Vec<(Point, Point)> = Vec::new();
    for poly in polys {
        for ring in poly.rings() {
            let n = ring.len();
            if n < 3 {
                continue;
            }
            for i in 0..n {
                let (a, b) = (ring[i], ring[(i + 1) % n]);
                if a.is_finite() && b.is_finite() && a.y != b.y {
                    edges.push((a, b));
                }
            }
        }
    }
    let mut crossings: Vec<Vec<f64>> = vec![Vec::new(); ys.len()];
    for (a, b) in edges {
        let (lo, hi) = if a.y < b.y { (a.y, b.y) } else { (b.y, a.y) };
        // Half-open rule: rows with lo <= y < hi.
        let k0 = ys.partition_point(|&y| y < lo);
        let inv = (b.x - a.x) / (b.y - a.y);
        for (k, &y) in ys.iter().enumerate().skip(k0) {
            if y.is_nan() || y >= hi {
                break;
            }
            if y.is_finite() {
                crossings[k].push(a.x + (y - a.y) * inv);
            }
        }
    }
    let mut rows = Vec::new();
    for (i, mut xs) in crossings.into_iter().enumerate() {
        if xs.len() < 2 {
            continue;
        }
        xs.sort_by(f64::total_cmp);
        let spans: Vec<(f64, f64)> =
            xs.as_chunks::<2>().0.iter().filter(|p| p[1] - p[0] > 1e-12).map(|p| (p[0], p[1])).collect();
        if !spans.is_empty() {
            rows.push(ScanRow { index: i as i64, y: ys[i], spans });
        }
    }
    rows
}

/// Scan rows in the frame rotated by `angle` (rows run along direction `angle`).
/// Row coordinates are local to [`Frame::new(angle)`]; map points back with
/// [`Frame::to_world`].
pub fn scan_rows_rotated(polys: &[Polygon], angle: f64, spacing: f64, phase: f64) -> Vec<ScanRow> {
    let rotated = rotate_polygons(polys, -angle);
    scan_rows(&rotated, spacing, phase)
}

/// Crossing x coordinates of all rings with the horizontal line `y` (half-open rule), sorted.
pub fn crossings_at_y(polys: &[Polygon], y: f64) -> Vec<f64> {
    let mut xs = Vec::new();
    for poly in polys {
        for ring in poly.rings() {
            let n = ring.len();
            for i in 0..n {
                let a = ring[i];
                let b = ring[(i + 1) % n];
                let (lo, hi) = if a.y < b.y { (a.y, b.y) } else { (b.y, a.y) };
                if a.y != b.y && y >= lo && y < hi {
                    xs.push(a.x + (y - a.y) * (b.x - a.x) / (b.y - a.y));
                }
            }
        }
    }
    xs.sort_by(f64::total_cmp);
    xs
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::polygon::polygons_from_rings;

    fn p(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    #[test]
    fn rect_rows() {
        let polys = polygons_from_rings(&[vec![p(0., 0.), p(10., 0.), p(10., 4.), p(0., 4.)]]);
        let rows = scan_rows(&polys, 1.0, 0.5);
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[0].index, 0);
        assert!((rows[0].y - 0.5).abs() < 1e-12);
        for r in &rows {
            assert_eq!(r.spans.len(), 1);
            assert!((r.spans[0].0 - 0.0).abs() < 1e-9 && (r.spans[0].1 - 10.0).abs() < 1e-9);
        }
    }

    #[test]
    fn hole_splits_rows() {
        let polys = polygons_from_rings(&[
            vec![p(0., 0.), p(10., 0.), p(10., 10.), p(0., 10.)],
            vec![p(3., 3.), p(7., 3.), p(7., 7.), p(3., 7.)],
        ]);
        let rows = scan_rows(&polys, 1.0, 0.5);
        let r5 = rows.iter().find(|r| r.index == 5).unwrap();
        assert_eq!(r5.spans.len(), 2);
        assert!((r5.spans[0].1 - 3.0).abs() < 1e-9 && (r5.spans[1].0 - 7.0).abs() < 1e-9);
    }

    #[test]
    fn rows_through_vertices_are_consistent() {
        // Diamond with vertices exactly on rows.
        let polys = polygons_from_rings(&[vec![p(0., -2.), p(2., 0.), p(0., 2.), p(-2., 0.)]]);
        let rows = scan_rows(&polys, 1.0, 0.0);
        for r in &rows {
            assert_eq!(r.spans.len(), 1, "{r:?}");
        }
    }

    #[test]
    fn rotated_frame_roundtrip() {
        let f = Frame::new(0.7);
        let q = p(3.0, -1.5);
        assert!(f.to_world(f.to_local(q)).dist(q) < 1e-12);
        let polys = polygons_from_rings(&[vec![p(0., 0.), p(10., 0.), p(10., 10.), p(0., 10.)]]);
        let rows = scan_rows_rotated(&polys, std::f64::consts::FRAC_PI_4, 0.5, 0.5);
        let total: f64 = rows.iter().flat_map(|r| r.spans.iter()).map(|s| s.1 - s.0).sum();
        // Covered area ≈ total span length × spacing.
        assert!((total * 0.5 - 100.0).abs() < 2.0, "{}", total * 0.5);
    }

    #[test]
    fn bad_spacing() {
        let polys = polygons_from_rings(&[vec![p(0., 0.), p(10., 0.), p(10., 10.)]]);
        assert!(scan_rows(&polys, 0.0, 0.0).is_empty());
        assert!(scan_rows(&polys, f64::NAN, 0.0).is_empty());
        assert!(scan_rows(&polys, 1e-9, 0.0).is_empty());
    }
}
