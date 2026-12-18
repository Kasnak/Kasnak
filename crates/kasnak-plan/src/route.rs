//! Hidden travel routing between same-thread objects.
//!
//! A connection between two objects of the same color block (or a trim inside one object) may
//! be sewn as a travel run when there is a path that stays inside areas that hide it: areas of
//! objects sewn **later** (any thread; their stitches will cover the travel) or areas already
//! sewn **in the current color block** (the same thread, so the travel blends into them).
//! Coverage comes from the objects' own stitches: every stitch segment of an *area* object
//! (fill, satin, contour, applique, text) marks the cells of a 0.5 mm grid it crosses with the
//! object's sewing index; the grid keeps the largest index, so "covered by an object of the
//! current block or a later one" is `last_cover[cell] >= block_start`.
//!
//! The path must stay one cell (≈ 0.5 mm) inside that region (only the cells next to the
//! entry and exit may be on its edge). A straight path may be up to `MAX_STRAIGHT_MM` long; a
//! path with a detour must not be longer than `min(MAX_DETOUR × straight distance,
//! MAX_ROUTE_MM)`. It is found with A* on the grid,
//! straightened by line of sight and then sewn with stitches of at most
//! [`crate::TRAVEL_STITCH_MAX`].
//!
//! Defaults v5 (D-67): cells record the sewing position of the last needle drop over them
//! (`per_point`), so "hidden" means under stitching sewn after the travel. The path still stays
//! inside the colour block's stitched area; a limited length may run over cells the block has
//! already sewn (exposed, weighted in the search), see [`CoverGrid::route_within`].
//!
//! Defaults v6: [`CoverGrid::with_cells`] with `fine` (0.25 mm cells, each stitch marked as a
//! thread 0.4 mm wide, the end slack kept at 1 mm).

use kasnak_core::fmath::KMath as _;
use kasnak_core::{Point, Rect};
use std::cmp::Ordering;
use std::collections::BinaryHeap;

/// Longest routed travel relative to the straight distance.
pub const MAX_DETOUR: f64 = 2.5;
/// Longest routed travel with a detour (mm).
pub const MAX_ROUTE_MM: f64 = 25.0;
/// Longest straight hidden travel (mm).
pub const MAX_STRAIGHT_MM: f64 = 50.0;
/// Longest routed travel with a detour under defaults v5 (mm, D-67).
pub const V5_ROUTE_MM: f64 = 100.0;
/// Longest routed travel relative to the straight distance under defaults v5 (D-67).
pub const V5_DETOUR: f64 = 8.0;
/// Extra cost of travel over an exposed cell, per mm (D-67): a hidden path up to this many
/// times longer is preferred to an exposed one.
const EXPOSED_COST: f64 = 10.0;
/// Grid cell size (mm); also the inset of the travel from uncovered areas.
const CELL: f64 = 0.5;
/// Cells around the entry / exit that may lie on the edge of the covered region.
const END_SLACK: i64 = 2;
/// Grid cell size under defaults v6 (mm), the same slack around the ends (mm) and the half
/// width of a thread marked as cover (mm).
const FINE_CELL: f64 = 0.25;
const END_SLACK_MM: f64 = 1.0;
const THREAD_MM: f64 = 0.2;
/// Largest grid (cells); larger designs use coarser cells.
const MAX_CELLS: f64 = 4.0e6;

/// Coverage grid of the area objects of a plan.
pub(crate) struct CoverGrid {
    origin: Point,
    cell: f64,
    nx: usize,
    ny: usize,
    /// Largest sewing index of an area object whose stitches cross the cell (-1: none).
    last: Vec<i32>,
    /// Cells around the entry / exit that may lie on the edge of the covered region.
    slack: i64,
}

impl CoverGrid {
    /// Build from `(sewing index, needle chunks)` of every area object. `bounds` must contain
    /// all needle points of the plan. With `per_point` (defaults v5, D-67) the index is the
    /// sewing position of the object's first needle drop and every later drop counts one up, so
    /// a cell records when it is last stitched over, not only by which object.
    #[cfg(test)]
    pub fn new<'a>(
        bounds: Rect,
        areas: impl IntoIterator<Item = (usize, &'a [Vec<Point>])>,
        per_point: bool,
    ) -> Option<CoverGrid> {
        Self::with_cells(bounds, areas, per_point, false)
    }

    /// [`CoverGrid::new`]; `fine` (defaults v6) uses [`FINE_CELL`] cells and marks the cells a
    /// thread [`THREAD_MM`] wide lies on, so travel also fits under narrow satins.
    pub fn with_cells<'a>(
        bounds: Rect,
        areas: impl IntoIterator<Item = (usize, &'a [Vec<Point>])>,
        per_point: bool,
        fine: bool,
    ) -> Option<CoverGrid> {
        if bounds.is_empty() || !bounds.min.is_finite() || !bounds.max.is_finite() {
            return None;
        }
        let b = bounds.inflate(2.0);
        let mut cell = if fine { FINE_CELL } else { CELL };
        while (b.width() / cell + 1.0) * (b.height() / cell + 1.0) > MAX_CELLS {
            cell *= 2.0;
        }
        let nx = (b.width() / cell).ceil() as usize + 1;
        let ny = (b.height() / cell).ceil() as usize + 1;
        let slack = if fine { (END_SLACK_MM / cell).round().max(1.0) as i64 } else { END_SLACK };
        let mut g = CoverGrid { origin: b.min, cell, nx, ny, last: vec![-1; nx * ny], slack };
        let r = if fine { THREAD_MM } else { 0.0 };
        for (index, chunks) in areas {
            let mut k = index.min(i32::MAX as usize) as i32;
            let step = i32::from(per_point);
            for chunk in chunks {
                if let Some(&p) = chunk.first() {
                    g.stamp(p, r, k);
                }
                for w in chunk.windows(2) {
                    k = k.saturating_add(step);
                    let len = w[0].dist(w[1]);
                    if !(len.is_finite() && len <= 15.0) {
                        continue;
                    }
                    let n = (len / cell).ceil().max(1.0) as usize;
                    for s in 1..=n {
                        g.stamp(w[0].lerp(w[1], s as f64 / n as f64), r, k);
                    }
                }
                k = k.saturating_add(step);
            }
        }
        Some(g)
    }

    /// Mark the cell of `p` and, with a radius, the cells a thread around `p` lies on.
    fn stamp(&mut self, p: Point, r: f64, k: i32) {
        self.mark(p, k);
        if r > 0.0 {
            for d in [Point::new(r, 0.0), Point::new(-r, 0.0), Point::new(0.0, r), Point::new(0.0, -r)] {
                self.mark(p + d, k);
            }
        }
    }

    fn cell_of(&self, p: Point) -> (i64, i64) {
        (
            ((p.x - self.origin.x) / self.cell).floor() as i64,
            ((p.y - self.origin.y) / self.cell).floor() as i64,
        )
    }

    fn index(&self, c: (i64, i64)) -> Option<usize> {
        (c.0 >= 0 && c.1 >= 0 && (c.0 as usize) < self.nx && (c.1 as usize) < self.ny)
            .then(|| c.1 as usize * self.nx + c.0 as usize)
    }

    fn center(&self, c: (i64, i64)) -> Point {
        Point::new(
            self.origin.x + (c.0 as f64 + 0.5) * self.cell,
            self.origin.y + (c.1 as f64 + 0.5) * self.cell,
        )
    }

    fn mark(&mut self, p: Point, k: i32) {
        if let Some(i) = self.index(self.cell_of(p)) {
            self.last[i] = self.last[i].max(k);
        }
    }

    /// Covered by the object with sewing index `from` or a later one.
    fn covered(&self, c: (i64, i64), from: i32) -> bool {
        self.index(c).is_some_and(|i| self.last[i] >= from)
    }

    /// Covered with a one-cell margin.
    fn inner(&self, c: (i64, i64), from: i32) -> bool {
        (-1..=1).all(|dy| (-1..=1).all(|dx| self.covered((c.0 + dx, c.1 + dy), from)))
    }

    /// May the travel pass through cell `c`? `from = (hidden, edge)`: the cell (with a one-cell
    /// margin, except next to the ends) must be covered from `edge` on.
    fn passable(&self, c: (i64, i64), from: (i32, i32), a: (i64, i64), b: (i64, i64)) -> bool {
        if c == a || c == b {
            return true;
        }
        let near = |e: (i64, i64)| (c.0 - e.0).abs().max((c.1 - e.1).abs()) <= self.slack;
        if near(a) || near(b) { self.covered(c, from.1) } else { self.inner(c, from.1) }
    }

    /// Travel through cell `c` would show: it is not covered from `hidden` on (only possible
    /// when `hidden > edge`, D-67). The end cells never count.
    fn exposed(&self, c: (i64, i64), from: (i32, i32), a: (i64, i64), b: (i64, i64)) -> bool {
        c != a && c != b && !self.covered(c, from.0)
    }

    /// Is the straight segment p → q passable (sampled every quarter cell)?
    fn segment_ok(&self, p: Point, q: Point, from: (i32, i32), a: (i64, i64), b: (i64, i64)) -> bool {
        let n = (p.dist(q) / (self.cell * 0.25)).ceil().max(1.0) as usize;
        (0..=n).all(|s| self.passable(self.cell_of(p.lerp(q, s as f64 / n as f64)), from, a, b))
    }

    /// Length of p → q (mm) over exposed cells (sampled every quarter cell).
    fn exposure(&self, p: Point, q: Point, from: (i32, i32), a: (i64, i64), b: (i64, i64)) -> f64 {
        if from.0 <= from.1 {
            return 0.0;
        }
        let n = (p.dist(q) / (self.cell * 0.25)).ceil().max(1.0) as usize;
        let hits =
            (0..=n).filter(|&s| self.exposed(self.cell_of(p.lerp(q, s as f64 / n as f64)), from, a, b));
        p.dist(q) * hits.count() as f64 / (n + 1) as f64
    }

    /// A hidden travel path from `p` to `q` through areas of objects with sewing index `from` or
    /// later (a polyline starting at `p` and ending at `q`), or `None`.
    #[cfg(test)]
    pub fn route(&self, p: Point, q: Point, from: usize) -> Option<Vec<Point>> {
        self.route_within(p, q, (from, from), MAX_ROUTE_MM, MAX_DETOUR, 0.0)
    }

    /// [`CoverGrid::route`] with other detour limits: a path with a detour may be at most
    /// `min(detour × straight distance, max_route)` long (branch units allow longer ones).
    ///
    /// `from = (hidden, edge)`: the path stays (with a margin) inside cells covered from `edge`
    /// on; at most `max_exposed` mm of it may run over cells not covered from `hidden` on. With
    /// `hidden == edge` (defaults v1–v4) nothing is exposed. Defaults v5 (D-67) use `hidden` =
    /// the next needle drop (travel hides under stitching sewn after it) and `edge` = the colour
    /// block, so up to `max_exposed` mm may lie on stitching of the block already sewn; among
    /// paths within the limits the least exposed is preferred.
    pub fn route_within(
        &self,
        p: Point,
        q: Point,
        from: (usize, usize),
        max_route: f64,
        detour: f64,
        max_exposed: f64,
    ) -> Option<Vec<Point>> {
        let straight = p.dist(q);
        if !(straight.is_finite() && straight > 0.0) {
            return None;
        }
        if straight > MAX_STRAIGHT_MM {
            return None;
        }
        let from = (from.0.min(i32::MAX as usize) as i32, from.1.min(i32::MAX as usize) as i32);
        let (a, b) = (self.cell_of(p), self.cell_of(q));
        self.index(a)?;
        self.index(b)?;
        // Straight line first (cheap; allowed up to MAX_STRAIGHT_MM).
        let mut best: Option<(f64, Vec<Point>)> = None;
        if self.segment_ok(p, q, from, a, b) {
            let e = self.exposure(p, q, from, a, b);
            if e == 0.0 {
                return Some(vec![p, q]);
            }
            best = (e <= max_exposed).then(|| (e, vec![p, q]));
        }
        // Detours only for short connections.
        if straight > max_route {
            return best.map(|b| b.1);
        }
        let limit = (detour * straight).min(max_route);
        let Some(cells) = self.astar(a, b, from, limit, max_exposed) else { return best.map(|b| b.1) };
        // Line-of-sight simplification over the cell centres, keeping p and q exact.
        let mut pts: Vec<Point> = Vec::with_capacity(cells.len() + 2);
        pts.push(p);
        pts.extend(cells[1..cells.len().saturating_sub(1)].iter().map(|&c| self.center(c)));
        pts.push(q);
        // Greedy forward: extend each straight piece while it stays passable and no more exposed
        // than the cell path it replaces.
        let mut out = vec![p];
        let mut exposed = 0.0;
        let mut i = 0;
        while i + 1 < pts.len() {
            let mut j = i + 1;
            let mut along = self.exposure(pts[i], pts[j], from, a, b);
            while j + 1 < pts.len() && self.segment_ok(pts[i], pts[j + 1], from, a, b) {
                let steps = along + self.exposure(pts[j], pts[j + 1], from, a, b);
                if self.exposure(pts[i], pts[j + 1], from, a, b) > steps + 1e-9 {
                    break;
                }
                along = steps;
                j += 1;
            }
            exposed += self.exposure(pts[i], pts[j], from, a, b);
            out.push(pts[j]);
            i = j;
        }
        let len: f64 = out.windows(2).map(|w| w[0].dist(w[1])).sum();
        if len > limit + 1e-9 || exposed > max_exposed + 1e-9 {
            return best.map(|b| b.1);
        }
        match best {
            Some((e, line)) if e <= exposed => Some(line),
            _ => Some(out),
        }
    }

    /// Shortest 8-connected cell path from `a` to `b` no longer than `limit` (mm); an exposed
    /// cell costs [`EXPOSED_COST`] times its length (D-67).
    fn astar(
        &self,
        a: (i64, i64),
        b: (i64, i64),
        from: (i32, i32),
        limit: f64,
        max_exposed: f64,
    ) -> Option<Vec<(i64, i64)>> {
        #[derive(PartialEq)]
        struct Open(f64, usize);
        impl Eq for Open {}
        impl Ord for Open {
            fn cmp(&self, o: &Self) -> Ordering {
                o.0.total_cmp(&self.0).then(o.1.cmp(&self.1))
            }
        }
        impl PartialOrd for Open {
            fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
                Some(self.cmp(o))
            }
        }
        // Search window: cells within `limit` of both ends (an ellipse's bounding box).
        let r = (limit / self.cell).ceil() as i64 + 1;
        let x0 = a.0.min(b.0) - r;
        let y0 = a.1.min(b.1) - r;
        let w = (a.0.max(b.0) + r - x0 + 1) as usize;
        let h = (a.1.max(b.1) + r - y0 + 1) as usize;
        if w * h > 4_000_000 {
            return None;
        }
        let local = |c: (i64, i64)| -> Option<usize> {
            let (x, y) = (c.0 - x0, c.1 - y0);
            (x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h).then(|| y as usize * w + x as usize)
        };
        let cell_at = |i: usize| ((i % w) as i64 + x0, (i / w) as i64 + y0);
        let heur = |c: (i64, i64)| (((c.0 - b.0) as f64).k_hypot((c.1 - b.1) as f64)) * self.cell;
        // Passability per window cell, computed once (0 unknown, 1 passable, 2 blocked,
        // 3 passable but exposed).
        let mut pass = vec![0u8; w * h];
        let mut state = |c: (i64, i64)| -> u8 {
            match local(c) {
                None => 2,
                Some(k) => {
                    if pass[k] == 0 {
                        pass[k] = match (self.passable(c, from, a, b), self.exposed(c, from, a, b)) {
                            (false, _) => 2,
                            (true, false) => 1,
                            (true, true) => 3,
                        };
                    }
                    pass[k]
                }
            }
        };
        let mut g = vec![f64::INFINITY; w * h];
        let mut parent = vec![usize::MAX; w * h];
        let start = local(a)?;
        let goal = local(b)?;
        g[start] = 0.0;
        let mut open = BinaryHeap::new();
        open.push(Open(heur(a), start));
        let mut expanded = 0usize;
        while let Some(Open(f, i)) = open.pop() {
            if i == goal {
                let mut path = vec![b];
                let mut k = goal;
                while k != start {
                    k = parent[k];
                    path.push(cell_at(k));
                }
                path.reverse();
                return Some(path);
            }
            if f > limit + EXPOSED_COST * max_exposed + 1e-9 {
                return None;
            }
            let c = cell_at(i);
            if f > g[i] + heur(c) + 1e-9 {
                continue; // stale entry
            }
            expanded += 1;
            if expanded > 400_000 {
                return None;
            }
            for dy in -1..=1i64 {
                for dx in -1..=1i64 {
                    if dx == 0 && dy == 0 {
                        continue;
                    }
                    let n = (c.0 + dx, c.1 + dy);
                    let Some(j) = local(n) else { continue };
                    let here = state(n);
                    if here == 2 {
                        continue;
                    }
                    // Diagonal moves must not cut a blocked corner.
                    if dx != 0 && dy != 0 && (state((c.0 + dx, c.1)) == 2 || state((c.0, c.1 + dy)) == 2) {
                        continue;
                    }
                    let step = if dx != 0 && dy != 0 { std::f64::consts::SQRT_2 } else { 1.0 } * self.cell;
                    let step = if here == 3 { step * (1.0 + EXPOSED_COST) } else { step };
                    let ng = g[i] + step;
                    if ng < g[j] {
                        g[j] = ng;
                        parent[j] = i;
                        open.push(Open(ng + heur(n), j));
                    }
                }
            }
        }
        None
    }
}

/// Points for sewing a travel polyline: every segment split into stitches of at most `max`
/// (the start point is excluded; the end point is included). Corners are kept, except corners
/// closer than `min` to the previous point (they would give too-short stitches).
pub(crate) fn travel_stitches(path: &[Point], max: f64, min: f64) -> Vec<Point> {
    let mut corners: Vec<Point> = Vec::with_capacity(path.len());
    for (k, &p) in path.iter().enumerate() {
        let last = k + 1 == path.len();
        match corners.last() {
            Some(&q) if !last && p.dist(q) < min => {}
            Some(&q) if last && p.dist(q) < min && corners.len() > 1 => {
                corners.pop();
                corners.push(p);
            }
            _ => corners.push(p),
        }
    }
    let mut out = Vec::new();
    for w in corners.windows(2) {
        let n = (w[0].dist(w[1]) / max).ceil().max(1.0) as usize;
        for s in 1..=n {
            out.push(w[0].lerp(w[1], s as f64 / n as f64));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<Vec<Point>> {
        // A dense fill: rows every 0.3 mm, stitches of at most 2.5 mm.
        let mut v = Vec::new();
        let mut y = y0;
        while y <= y1 {
            let n = ((x1 - x0) / 2.5).ceil().max(1.0) as usize;
            v.push((0..=n).map(|k| Point::new(x0 + (x1 - x0) * k as f64 / n as f64, y)).collect());
            y += 0.3;
        }
        v
    }

    #[test]
    fn routes_through_later_areas_only() {
        // Object 0 (left square) and 1 (right square) are 10 mm apart; object 2 is a large
        // fill covering both and the gap; object 3 covers a different place.
        let a = rows(0.0, 0.0, 5.0, 5.0);
        let b = rows(15.0, 0.0, 20.0, 5.0);
        let cover = rows(-2.0, -2.0, 22.0, 7.0);
        let bounds = Rect::new(Point::new(-5.0, -5.0), Point::new(25.0, 10.0));
        let g = CoverGrid::new(bounds, [(0, a.as_slice()), (1, b.as_slice()), (2, cover.as_slice())], false)
            .unwrap();
        let p = Point::new(5.0, 2.5);
        let q = Point::new(15.0, 2.5);
        let path = g.route(p, q, 0).expect("covered by object 2 later");
        assert_eq!(path.first(), Some(&p));
        assert_eq!(path.last(), Some(&q));
        // Without the later cover there is no hidden route.
        let g = CoverGrid::new(bounds, [(0, a.as_slice()), (1, b.as_slice())], false).unwrap();
        assert!(g.route(p, q, 0).is_none());
        // A cover sewn *before* object 0 does not hide anything.
        let g = CoverGrid::new(bounds, [(0, cover.as_slice()), (1, a.as_slice()), (2, b.as_slice())], false)
            .unwrap();
        assert!(g.route(p, q, 1).is_none());
    }

    #[test]
    fn detours_around_holes_within_limits() {
        // A later U-shaped cover: the direct line crosses the uncovered notch (x 4..10, y > 4).
        let mut cover = rows(0.0, 0.0, 14.0, 4.0); // bottom bar
        cover.extend(rows(0.0, 4.0, 4.0, 10.0)); // left arm
        cover.extend(rows(10.0, 4.0, 14.0, 10.0)); // right arm
        let bounds = Rect::new(Point::new(-5.0, -5.0), Point::new(25.0, 15.0));
        let g = CoverGrid::new(bounds, [(1, cover.as_slice())], false).unwrap();
        let p = Point::new(2.0, 9.0);
        let q = Point::new(12.0, 9.0);
        let path = g.route(p, q, 0).expect("around the U");
        let len: f64 = path.windows(2).map(|w| w[0].dist(w[1])).sum();
        assert!(len > 15.0 && len <= 25.0 + 1e-9, "{len}");
        for w in path.windows(2) {
            for s in 0..=20 {
                let m = w[0].lerp(w[1], s as f64 / 20.0);
                assert!(m.y <= 4.6 || m.x <= 4.6 || m.x >= 9.4, "{m:?} in the notch");
            }
        }
        // A deeper U needs a 34 mm detour: refused (limit min(2.5 × 16, 25) mm).
        let mut deep = rows(0.0, 0.0, 20.0, 4.0);
        deep.extend(rows(0.0, 4.0, 4.0, 12.0));
        deep.extend(rows(16.0, 4.0, 20.0, 12.0));
        let g = CoverGrid::new(bounds, [(1, deep.as_slice())], false).unwrap();
        assert!(g.route(Point::new(2.0, 11.0), Point::new(18.0, 11.0), 0).is_none());
    }

    #[test]
    fn per_point_coverage_hides_only_under_later_needle_drops() {
        // One area sewn row by row from y = 0 up to y = 10 (9 drops per row); the next needle
        // drop is the first of the row at y = 5.1 (row 17).
        let area = rows(0.0, 0.0, 20.0, 10.0);
        let bounds = Rect::new(Point::new(-5.0, -5.0), Point::new(25.0, 15.0));
        let g = CoverGrid::new(bounds, [(0, area.as_slice())], true).unwrap();
        let now = 17 * 9;
        // Inside the part still to be sewn: hidden, nothing exposed.
        let path = g.route_within(Point::new(5.0, 6.0), Point::new(15.0, 9.0), (now, 0), 25.0, 2.5, 0.0);
        assert!(path.is_some());
        // Across the rows already sewn: refused, unless 4 mm may lie on them.
        let (p, q) = (Point::new(10.0, 2.0), Point::new(10.0, 8.0));
        assert!(g.route_within(p, q, (now, 0), 25.0, 2.5, 0.0).is_none());
        assert!(g.route_within(p, q, (now, 0), 25.0, 2.5, 4.0).is_some());
        assert!(g.route_within(p, q, (now, 0), 25.0, 2.5, 1.0).is_none());
        // One index for both (defaults v1–v4): the whole object counts as cover.
        let g = CoverGrid::new(bounds, [(0, area.as_slice())], false).unwrap();
        assert_eq!(g.route(p, q, 0), Some(vec![p, q]));
    }

    #[test]
    fn hidden_detour_preferred_to_exposed_line() {
        // A later U-shaped area (index 1) whose notch was filled earlier in the block (index 0).
        let mut cover = rows(0.0, 0.0, 14.0, 4.0);
        cover.extend(rows(0.0, 4.0, 4.0, 10.0));
        cover.extend(rows(10.0, 4.0, 14.0, 10.0));
        let notch = rows(4.0, 4.0, 10.0, 10.0);
        let bounds = Rect::new(Point::new(-5.0, -5.0), Point::new(25.0, 15.0));
        let g = CoverGrid::new(bounds, [(0, notch.as_slice()), (1, cover.as_slice())], false).unwrap();
        let (p, q) = (Point::new(2.0, 9.0), Point::new(12.0, 9.0));
        // Around the U (hidden) rather than across the sewn notch (about 6 mm exposed).
        let path = g.route_within(p, q, (1, 0), 25.0, 2.5, 10.0).unwrap();
        assert!(path.len() > 2 && path.iter().all(|m| m.y <= 4.6 || m.x <= 4.6 || m.x >= 9.4), "{path:?}");
        // Detour not allowed: the exposed line, if exposure may be that long.
        assert_eq!(g.route_within(p, q, (1, 0), 12.0, 2.5, 10.0), Some(vec![p, q]));
        assert_eq!(g.route_within(p, q, (1, 0), 12.0, 2.5, 2.0), None);
    }

    #[test]
    fn travel_stitch_points() {
        let path = [Point::new(0.0, 0.0), Point::new(6.0, 0.0), Point::new(6.0, 0.1), Point::new(6.0, 5.0)];
        let pts = travel_stitches(&path, 2.5, 0.3);
        assert_eq!(pts.last(), Some(&Point::new(6.0, 5.0)));
        let mut prev = Point::ZERO;
        for p in &pts {
            let d = prev.dist(*p);
            assert!((0.3 - 1e-9..=2.5 + 1e-9).contains(&d), "{d}");
            prev = *p;
        }
    }
}
