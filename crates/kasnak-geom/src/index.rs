//! Uniform-grid spatial index over line segments: segment/ray intersection queries,
//! "is this segment inside the shape" tests and nearest-boundary-point queries.

use crate::polygon::{Polygon, valid_point};
use crate::polyline::{closest_point_on_segment, segment_intersection};
use kasnak_core::Point;

/// Maximum grid cells per axis.
const MAX_DIM: usize = 512;

/// Spatial index of segments on a uniform grid.
#[derive(Debug, Clone, Default)]
pub struct SegmentIndex {
    segs: Vec<(Point, Point)>,
    origin: Point,
    cell: f64,
    nx: usize,
    ny: usize,
    /// CSR layout: ids of cell `c` are `ids[start[c]..start[c + 1]]`.
    start: Vec<u32>,
    ids: Vec<u32>,
}

/// A crossing found by [`SegmentIndex::crossings`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Crossing {
    /// Parameter along the query segment (0 = start, 1 = end).
    pub t: f64,
    /// The crossing point.
    pub point: Point,
    /// Index of the indexed segment.
    pub segment: usize,
}

impl SegmentIndex {
    /// Index the given segments (non-finite segments are ignored).
    pub fn new(segments: Vec<(Point, Point)>) -> Self {
        let segs: Vec<(Point, Point)> =
            segments.into_iter().filter(|(a, b)| valid_point(*a) && valid_point(*b)).collect();
        if segs.is_empty() {
            return SegmentIndex::default();
        }
        let mut min = Point::new(f64::INFINITY, f64::INFINITY);
        let mut max = Point::new(f64::NEG_INFINITY, f64::NEG_INFINITY);
        let mut total = 0.0;
        for (a, b) in &segs {
            for p in [a, b] {
                min.x = min.x.min(p.x);
                min.y = min.y.min(p.y);
                max.x = max.x.max(p.x);
                max.y = max.y.max(p.y);
            }
            total += a.dist(*b);
        }
        let w = (max.x - min.x).max(1e-9);
        let h = (max.y - min.y).max(1e-9);
        let mean = total / segs.len() as f64;
        let mut cell = mean.max((w * h / segs.len() as f64).sqrt()).max(1e-6);
        cell = cell.max(w / MAX_DIM as f64).max(h / MAX_DIM as f64);
        let nx = ((w / cell).floor() as usize + 1).min(MAX_DIM);
        let ny = ((h / cell).floor() as usize + 1).min(MAX_DIM);
        let mut idx = SegmentIndex { segs, origin: min, cell, nx, ny, start: Vec::new(), ids: Vec::new() };
        // Two passes: count, then fill (CSR).
        let mut counts = vec![0u32; nx * ny];
        for (a, b) in &idx.segs {
            idx.visit_cells(*a, *b, |c| counts[c] += 1);
        }
        let mut start = Vec::with_capacity(nx * ny + 1);
        let mut acc = 0u32;
        start.push(0);
        for c in &counts {
            acc += c;
            start.push(acc);
        }
        let mut fill = start.clone();
        let mut ids = vec![0u32; acc as usize];
        for (i, (a, b)) in idx.segs.iter().enumerate() {
            idx.visit_cells(*a, *b, |c| {
                ids[fill[c] as usize] = i as u32;
                fill[c] += 1;
            });
        }
        idx.start = start;
        idx.ids = ids;
        idx
    }

    /// Index all ring edges of polygons.
    pub fn from_polygons(polys: &[Polygon]) -> Self {
        let mut segs = Vec::new();
        for p in polys {
            for r in p.rings() {
                push_ring(&mut segs, r);
            }
        }
        SegmentIndex::new(segs)
    }

    /// Index the edges of closed rings.
    pub fn from_rings(rings: &[&[Point]]) -> Self {
        let mut segs = Vec::new();
        for r in rings {
            push_ring(&mut segs, r);
        }
        SegmentIndex::new(segs)
    }

    /// Number of indexed segments.
    pub fn len(&self) -> usize {
        self.segs.len()
    }

    /// True if nothing is indexed.
    pub fn is_empty(&self) -> bool {
        self.segs.is_empty()
    }

    /// Segment by index.
    pub fn segment(&self, i: usize) -> (Point, Point) {
        self.segs[i]
    }

    fn cell_of(&self, p: Point) -> (i64, i64) {
        (
            ((p.x - self.origin.x) / self.cell).floor() as i64,
            ((p.y - self.origin.y) / self.cell).floor() as i64,
        )
    }

    /// Visit every grid cell the segment a–b passes through (clipped to the grid).
    fn visit_cells(&self, a: Point, b: Point, mut f: impl FnMut(usize)) {
        if self.nx == 0 {
            return;
        }
        let gx1 = self.origin.x + self.nx as f64 * self.cell;
        let gy1 = self.origin.y + self.ny as f64 * self.cell;
        // Liang–Barsky clip to the grid rectangle.
        let d = b - a;
        let mut t0: f64 = 0.0;
        let mut t1: f64 = 1.0;
        for (p, q) in
            [(-d.x, a.x - self.origin.x), (d.x, gx1 - a.x), (-d.y, a.y - self.origin.y), (d.y, gy1 - a.y)]
        {
            if p.abs() < 1e-300 {
                if q < 0.0 {
                    return;
                }
            } else {
                let r = q / p;
                if p < 0.0 {
                    t0 = t0.max(r);
                } else {
                    t1 = t1.min(r);
                }
            }
        }
        if t0 > t1 {
            return;
        }
        let pa = a + d * t0;
        let pb = a + d * t1;
        let clamp = |(cx, cy): (i64, i64)| -> (i64, i64) {
            (cx.clamp(0, self.nx as i64 - 1), cy.clamp(0, self.ny as i64 - 1))
        };
        let (mut cx, mut cy) = clamp(self.cell_of(pa));
        let (ex, ey) = clamp(self.cell_of(pb));
        let dd = pb - pa;
        let step_x: i64 = if dd.x > 0.0 { 1 } else { -1 };
        let step_y: i64 = if dd.y > 0.0 { 1 } else { -1 };
        let next_boundary =
            |c: i64, step: i64, o: f64| o + (c + if step > 0 { 1 } else { 0 }) as f64 * self.cell;
        let mut t_max_x = if dd.x.abs() < 1e-300 {
            f64::INFINITY
        } else {
            (next_boundary(cx, step_x, self.origin.x) - pa.x) / dd.x
        };
        let mut t_max_y = if dd.y.abs() < 1e-300 {
            f64::INFINITY
        } else {
            (next_boundary(cy, step_y, self.origin.y) - pa.y) / dd.y
        };
        let t_dx = if dd.x.abs() < 1e-300 { f64::INFINITY } else { self.cell / dd.x.abs() };
        let t_dy = if dd.y.abs() < 1e-300 { f64::INFINITY } else { self.cell / dd.y.abs() };
        let max_steps = self.nx + self.ny + 4;
        for _ in 0..max_steps {
            f(cy as usize * self.nx + cx as usize);
            if cx == ex && cy == ey {
                break;
            }
            if t_max_x < t_max_y {
                cx += step_x;
                t_max_x += t_dx;
            } else {
                cy += step_y;
                t_max_y += t_dy;
            }
            if cx < 0 || cy < 0 || cx >= self.nx as i64 || cy >= self.ny as i64 {
                break;
            }
        }
    }

    fn candidates(&self, a: Point, b: Point) -> Vec<u32> {
        let mut out = Vec::new();
        self.visit_cells(a, b, |c| {
            out.extend_from_slice(&self.ids[self.start[c] as usize..self.start[c + 1] as usize]);
        });
        out.sort_unstable();
        out.dedup();
        out
    }

    /// All crossings of segment a–b with indexed segments, sorted by `t`.
    pub fn crossings(&self, a: Point, b: Point) -> Vec<Crossing> {
        if self.is_empty() || !a.is_finite() || !b.is_finite() {
            return Vec::new();
        }
        let mut out: Vec<Crossing> = self
            .candidates(a, b)
            .into_iter()
            .filter_map(|i| {
                let (c, d) = self.segs[i as usize];
                segment_intersection(a, b, c, d).map(|(t, _)| Crossing {
                    t,
                    point: a.lerp(b, t),
                    segment: i as usize,
                })
            })
            .collect();
        out.sort_by(|x, y| x.t.total_cmp(&y.t));
        out
    }

    /// True if segment a–b crosses an indexed segment strictly between its end points
    /// (crossings within `eps` mm of either end are ignored).
    pub fn crosses(&self, a: Point, b: Point, eps: f64) -> bool {
        let len = a.dist(b);
        if len <= 2.0 * eps {
            return false;
        }
        let te = eps / len;
        self.crossings(a, b).iter().any(|c| c.t > te && c.t < 1.0 - te)
    }

    /// First crossing of the ray `origin + dir * t` (t in `(min_t, max_dist]`, `dir`
    /// normalised internally): `(distance, point, segment)`.
    pub fn ray_hit(
        &self,
        origin: Point,
        dir: Point,
        min_dist: f64,
        max_dist: f64,
    ) -> Option<(f64, Point, usize)> {
        let d = dir.normalized();
        if d == Point::ZERO || max_dist.is_nan() || max_dist <= 0.0 {
            return None;
        }
        let end = origin + d * max_dist;
        self.crossings(origin, end)
            .into_iter()
            .map(|c| (c.t * max_dist, c.point, c.segment))
            .find(|(dist, _, _)| *dist > min_dist)
    }

    /// Closest point on any indexed segment within `max_dist`: `(point, distance, segment)`.
    pub fn nearest(&self, p: Point, max_dist: f64) -> Option<(Point, f64, usize)> {
        if self.is_empty() || !p.is_finite() {
            return None;
        }
        let (cx, cy) = self.cell_of(p);
        let cx = cx.clamp(0, self.nx as i64 - 1);
        let cy = cy.clamp(0, self.ny as i64 - 1);
        let mut best: Option<(Point, f64, usize)> = None;
        let max_r = self.nx.max(self.ny) as i64;
        // Distance from p to the clamped start cell (p may lie outside the grid).
        let cell_min =
            Point::new(self.origin.x + cx as f64 * self.cell, self.origin.y + cy as f64 * self.cell);
        let outside = (cell_min.x - p.x).max(p.x - (cell_min.x + self.cell)).max(0.0)
            + (cell_min.y - p.y).max(p.y - (cell_min.y + self.cell)).max(0.0);
        for r in 0..=max_r {
            for (x, y) in ring_cells(cx, cy, r) {
                if x < 0 || y < 0 || x >= self.nx as i64 || y >= self.ny as i64 {
                    continue;
                }
                let c = y as usize * self.nx + x as usize;
                for &i in &self.ids[self.start[c] as usize..self.start[c + 1] as usize] {
                    let (a, b) = self.segs[i as usize];
                    let (q, _) = closest_point_on_segment(p, a, b);
                    let d = q.dist(p);
                    if d <= max_dist && best.is_none_or(|bb| d < bb.1) {
                        best = Some((q, d, i as usize));
                    }
                }
            }
            if let Some(b) = best
                && b.1 <= r as f64 * self.cell
            {
                break;
            }
            if (r as f64 - 1.0) * self.cell > max_dist + outside {
                break;
            }
        }
        best
    }
}

fn push_ring(segs: &mut Vec<(Point, Point)>, r: &[Point]) {
    let n = r.len();
    if n < 2 {
        return;
    }
    for i in 0..n {
        segs.push((r[i], r[(i + 1) % n]));
    }
}

/// Cells at Chebyshev distance exactly `r` from (cx, cy).
fn ring_cells(cx: i64, cy: i64, r: i64) -> Vec<(i64, i64)> {
    if r == 0 {
        return vec![(cx, cy)];
    }
    let mut v = Vec::with_capacity((8 * r) as usize);
    for x in cx - r..=cx + r {
        v.push((x, cy - r));
        v.push((x, cy + r));
    }
    for y in cy - r + 1..cy + r {
        v.push((cx - r, y));
        v.push((cx + r, y));
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::polygon::polygons_from_rings;

    fn p(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    fn brute_nearest(segs: &[(Point, Point)], q: Point) -> f64 {
        segs.iter().map(|(a, b)| closest_point_on_segment(q, *a, *b).0.dist(q)).fold(f64::INFINITY, f64::min)
    }

    #[test]
    fn crossings_and_rays() {
        let polys = polygons_from_rings(&[
            vec![p(0., 0.), p(10., 0.), p(10., 10.), p(0., 10.)],
            vec![p(4., 4.), p(6., 4.), p(6., 6.), p(4., 6.)],
        ]);
        let idx = SegmentIndex::from_polygons(&polys);
        assert_eq!(idx.len(), 8);
        let c = idx.crossings(p(-1.0, 5.0), p(11.0, 5.0));
        assert_eq!(c.len(), 4);
        assert!((c[0].point.x - 0.0).abs() < 1e-9 && (c[3].point.x - 10.0).abs() < 1e-9);
        assert!(idx.crosses(p(1.0, 5.0), p(9.0, 5.0), 1e-6));
        assert!(!idx.crosses(p(1.0, 1.0), p(9.0, 1.0), 1e-6));
        let hit = idx.ray_hit(p(5.0, 1.0), p(0.0, 1.0), 1e-9, 100.0).unwrap();
        assert!((hit.0 - 3.0).abs() < 1e-9);
        assert!(idx.ray_hit(p(5.0, 1.0), p(0.0, 0.0), 0.0, 100.0).is_none());
    }

    #[test]
    fn nearest_matches_brute_force() {
        // Deterministic pseudo-random polygon (star).
        let mut ring = Vec::new();
        for i in 0..200 {
            let a = i as f64 / 200.0 * std::f64::consts::TAU;
            let r = if i % 2 == 0 { 20.0 } else { 9.0 + (i % 7) as f64 };
            ring.push(p(r * a.cos(), r * a.sin()));
        }
        let mut segs = Vec::new();
        push_ring(&mut segs, &ring);
        let idx = SegmentIndex::new(segs.clone());
        let mut seed = 12345u64;
        for _ in 0..300 {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            let x = ((seed >> 11) as f64 / (1u64 << 53) as f64) * 60.0 - 30.0;
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            let y = ((seed >> 11) as f64 / (1u64 << 53) as f64) * 60.0 - 30.0;
            let q = p(x, y);
            let got = idx.nearest(q, f64::INFINITY).unwrap().1;
            let want = brute_nearest(&segs, q);
            assert!((got - want).abs() < 1e-9, "{q:?}: {got} vs {want}");
        }
    }

    #[test]
    fn empty_index() {
        let idx = SegmentIndex::new(vec![]);
        assert!(idx.crossings(p(0., 0.), p(1., 1.)).is_empty());
        assert!(idx.nearest(p(0., 0.), 10.0).is_none());
        let idx = SegmentIndex::new(vec![(p(f64::NAN, 0.0), p(1.0, 1.0))]);
        assert!(idx.is_empty());
    }
}
