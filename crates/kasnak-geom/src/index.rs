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
            idx.visit_cells(*a, *b, |c, _| {
                counts[c] += 1;
                true
            });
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
            idx.visit_cells(*a, *b, |c, _| {
                ids[fill[c] as usize] = i as u32;
                fill[c] += 1;
                true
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

    /// Visit the grid cells the segment a–b passes through (clipped to the grid), in order:
    /// `f(cell, t)` gets the parameter along a–b where the segment leaves the cell and
    /// returns false to stop.
    fn visit_cells(&self, a: Point, b: Point, mut f: impl FnMut(usize, f64) -> bool) {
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
            let t_exit =
                if cx == ex && cy == ey { 1.0 } else { t0 + t_max_x.min(t_max_y).min(1.0) * (t1 - t0) };
            if !f(cy as usize * self.nx + cx as usize, t_exit) || (cx == ex && cy == ey) {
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
        self.visit_cells(a, b, |c, _| {
            out.extend_from_slice(&self.ids[self.start[c] as usize..self.start[c + 1] as usize]);
            true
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

    /// Even-odd point-in-shape test over the indexed segments (which must form closed rings):
    /// parity of the crossings of a ray from `p` to beyond the index bounds. The ray is
    /// slightly tilted so it practically never passes exactly through a vertex. Cost is
    /// proportional to the grid cells along the ray, not to the number of rings.
    pub fn point_inside(&self, p: Point) -> bool {
        if self.is_empty() || !p.is_finite() {
            return false;
        }
        let x_end = self.origin.x + (self.nx as f64 + 1.0) * self.cell;
        if p.x > x_end {
            return false;
        }
        let len = x_end - p.x + self.cell;
        let end = Point::new(p.x + len, p.y + len * 1.234_567e-7);
        let mut ids = self.candidates(p, end);
        ids.retain(|&i| {
            let (c, d) = self.segs[i as usize];
            segment_intersection(p, end, c, d).is_some_and(|(t, u)| t > 0.0 && (0.0..1.0).contains(&u))
        });
        ids.len() % 2 == 1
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
        if self.is_empty() || !origin.is_finite() || !end.is_finite() {
            return None;
        }
        // Walk the cells in order and stop once the nearest hit lies within the cells seen.
        let mut best: Option<(f64, usize)> = None;
        self.visit_cells(origin, end, |c, t_exit| {
            for &i in &self.ids[self.start[c] as usize..self.start[c + 1] as usize] {
                let (p, q) = self.segs[i as usize];
                if let Some((t, _)) = segment_intersection(origin, end, p, q)
                    && t * max_dist > min_dist
                    && best.is_none_or(|b| t < b.0)
                {
                    best = Some((t, i as usize));
                }
            }
            best.is_none_or(|b| b.0 > t_exit)
        });
        best.map(|(t, i)| (t * max_dist, origin.lerp(end, t), i))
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

/// Uniform grid of tagged points for k-nearest queries, with removal. Used to keep greedy
/// ordering loops (next cell / column / ring) near-linear.
#[derive(Debug, Clone)]
pub struct PointGrid<T> {
    origin: Point,
    cell: f64,
    nx: usize,
    ny: usize,
    cells: Vec<Vec<(Point, T)>>,
    len: usize,
}

impl<T: Copy + PartialEq> PointGrid<T> {
    /// Build from tagged points (non-finite points are ignored).
    pub fn new(items: Vec<(Point, T)>) -> Self {
        let items: Vec<(Point, T)> = items.into_iter().filter(|(p, _)| valid_point(*p)).collect();
        let mut min = Point::new(f64::INFINITY, f64::INFINITY);
        let mut max = Point::new(f64::NEG_INFINITY, f64::NEG_INFINITY);
        for (p, _) in &items {
            min.x = min.x.min(p.x);
            min.y = min.y.min(p.y);
            max.x = max.x.max(p.x);
            max.y = max.y.max(p.y);
        }
        if items.is_empty() {
            return PointGrid {
                origin: Point::ZERO,
                cell: 1.0,
                nx: 1,
                ny: 1,
                cells: vec![Vec::new()],
                len: 0,
            };
        }
        let w = (max.x - min.x).max(1e-9);
        let h = (max.y - min.y).max(1e-9);
        let mut cell = (w * h / items.len() as f64 * 2.0).sqrt().max(1e-6);
        cell = cell.max(w / 1024.0).max(h / 1024.0);
        let nx = ((w / cell).floor() as usize + 1).min(1024);
        let ny = ((h / cell).floor() as usize + 1).min(1024);
        let mut grid = PointGrid { origin: min, cell, nx, ny, cells: vec![Vec::new(); nx * ny], len: 0 };
        for (p, t) in items {
            let c = grid.cell_index(p);
            grid.cells[c].push((p, t));
            grid.len += 1;
        }
        grid
    }

    fn cell_xy(&self, p: Point) -> (i64, i64) {
        let cx = ((p.x - self.origin.x) / self.cell).floor() as i64;
        let cy = ((p.y - self.origin.y) / self.cell).floor() as i64;
        (cx.clamp(0, self.nx as i64 - 1), cy.clamp(0, self.ny as i64 - 1))
    }

    fn cell_index(&self, p: Point) -> usize {
        let (x, y) = self.cell_xy(p);
        y as usize * self.nx + x as usize
    }

    /// Number of points.
    pub fn len(&self) -> usize {
        self.len
    }

    /// True if empty.
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Remove one occurrence of `(p, tag)`; returns whether it was found.
    pub fn remove(&mut self, p: Point, tag: T) -> bool {
        if !valid_point(p) {
            return false;
        }
        let c = self.cell_index(p);
        if let Some(i) = self.cells[c].iter().position(|(q, t)| *t == tag && q.dist_sq(p) < 1e-18) {
            self.cells[c].swap_remove(i);
            self.len -= 1;
            return true;
        }
        false
    }

    /// Up to `k` nearest points accepted by `keep`, sorted by distance: `(distance, point, tag)`.
    pub fn nearest_k(&self, p: Point, k: usize, keep: impl Fn(T) -> bool) -> Vec<(f64, Point, T)> {
        let mut found: Vec<(f64, Point, T)> = Vec::new();
        if k == 0 || self.len == 0 || !p.is_finite() {
            return found;
        }
        let (cx, cy) = self.cell_xy(p);
        // Distance from p to its (clamped) start cell, for points outside the grid.
        let cmin = Point::new(self.origin.x + cx as f64 * self.cell, self.origin.y + cy as f64 * self.cell);
        let outside = (cmin.x - p.x).max(p.x - (cmin.x + self.cell)).max(0.0)
            + (cmin.y - p.y).max(p.y - (cmin.y + self.cell)).max(0.0);
        let max_r = self.nx.max(self.ny) as i64;
        for r in 0..=max_r {
            let mut visit = |x: i64, y: i64| {
                if x < 0 || y < 0 || x >= self.nx as i64 || y >= self.ny as i64 {
                    return;
                }
                for (q, t) in &self.cells[y as usize * self.nx + x as usize] {
                    if keep(*t) {
                        found.push((q.dist(p), *q, *t));
                    }
                }
            };
            if r == 0 {
                visit(cx, cy);
            } else {
                for x in cx - r..=cx + r {
                    visit(x, cy - r);
                    visit(x, cy + r);
                }
                for y in cy - r + 1..cy + r {
                    visit(cx - r, y);
                    visit(cx + r, y);
                }
            }
            if found.len() >= k {
                found.sort_by(|a, b| a.0.total_cmp(&b.0));
                found.truncate(k.max(1) * 4);
                // Everything within r cells (minus the outside offset) has been seen.
                if found[k - 1].0 <= (r as f64) * self.cell - outside {
                    break;
                }
            }
        }
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        found.truncate(k);
        found
    }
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
