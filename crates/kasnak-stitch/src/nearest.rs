//! Nearest-segment queries on a uniform grid, answering exactly as
//! [`kasnak_geom::SegmentIndex::nearest`] (same grid, same cells, same visiting order, same
//! arithmetic, so the same point, distance and segment, ties included) but faster: the rings
//! of cells around the query are walked without allocating and without visiting the cells
//! outside the grid one by one. Fill routing asks this many times from far away (bridges
//! between outline rings).

use kasnak_core::Point;
use kasnak_geom::polygon::valid_point;
use kasnak_geom::polyline::closest_point_on_segment;

/// Maximum grid cells per axis (as SegmentIndex).
const MAX_DIM: usize = 512;

/// Grid of segments built exactly like `SegmentIndex::new`.
#[derive(Debug, Clone, Default)]
pub(crate) struct SegGrid {
    segs: Vec<(Point, Point)>,
    origin: Point,
    cell: f64,
    nx: usize,
    ny: usize,
    start: Vec<u32>,
    ids: Vec<u32>,
}

impl SegGrid {
    pub(crate) fn new(segments: Vec<(Point, Point)>) -> SegGrid {
        let segs: Vec<(Point, Point)> =
            segments.into_iter().filter(|(a, b)| valid_point(*a) && valid_point(*b)).collect();
        if segs.is_empty() {
            return SegGrid::default();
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
        let mut g = SegGrid { segs, origin: min, cell, nx, ny, start: Vec::new(), ids: Vec::new() };
        let mut counts = vec![0u32; nx * ny];
        for (a, b) in &g.segs {
            g.visit_cells(*a, *b, |c| counts[c] += 1);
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
        for (i, (a, b)) in g.segs.iter().enumerate() {
            g.visit_cells(*a, *b, |c| {
                ids[fill[c] as usize] = i as u32;
                fill[c] += 1;
            });
        }
        g.start = start;
        g.ids = ids;
        g
    }

    fn cell_of(&self, p: Point) -> (i64, i64) {
        (
            ((p.x - self.origin.x) / self.cell).floor() as i64,
            ((p.y - self.origin.y) / self.cell).floor() as i64,
        )
    }

    /// The grid cells the segment a–b passes through (as `SegmentIndex::visit_cells`).
    fn visit_cells(&self, a: Point, b: Point, mut f: impl FnMut(usize)) {
        if self.nx == 0 {
            return;
        }
        let gx1 = self.origin.x + self.nx as f64 * self.cell;
        let gy1 = self.origin.y + self.ny as f64 * self.cell;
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

    /// Closest point on any segment within `max_dist`: `(point, distance, segment)`, as
    /// `SegmentIndex::nearest` (the reference the tree below is tested against).
    #[cfg(test)]
    pub(crate) fn nearest(&self, p: Point, max_dist: f64) -> Option<(Point, f64, usize)> {
        if self.segs.is_empty() || !p.is_finite() {
            return None;
        }
        let (nx, ny) = (self.nx as i64, self.ny as i64);
        let (cx, cy) = self.cell_of(p);
        let cx = cx.clamp(0, nx - 1);
        let cy = cy.clamp(0, ny - 1);
        let mut best: Option<(Point, f64, usize)> = None;
        let max_r = nx.max(ny);
        let cell_min =
            Point::new(self.origin.x + cx as f64 * self.cell, self.origin.y + cy as f64 * self.cell);
        let outside = (cell_min.x - p.x).max(p.x - (cell_min.x + self.cell)).max(0.0)
            + (cell_min.y - p.y).max(p.y - (cell_min.y + self.cell)).max(0.0);
        // A segment whose box lies farther than the best found so far (with a margin far above
        // rounding) cannot hold a strictly nearer point: skipping it changes nothing.
        let beyond = |lo: Point, hi: Point, best: &Option<(Point, f64, usize)>| -> bool {
            best.is_some_and(|b| {
                let dx = (lo.x - p.x).max(p.x - hi.x).max(0.0);
                let dy = (lo.y - p.y).max(p.y - hi.y).max(0.0);
                dx * dx + dy * dy > b.1 * b.1 * (1.0 + 1e-9) + 1e-18
            })
        };
        let visit = |x: i64, y: i64, best: &mut Option<(Point, f64, usize)>| {
            let c = y as usize * self.nx + x as usize;
            for &i in &self.ids[self.start[c] as usize..self.start[c + 1] as usize] {
                let (a, b) = self.segs[i as usize];
                if beyond(
                    Point::new(a.x.min(b.x), a.y.min(b.y)),
                    Point::new(a.x.max(b.x), a.y.max(b.y)),
                    best,
                ) {
                    continue;
                }
                let (q, _) = closest_point_on_segment(p, a, b);
                let d = q.dist(p);
                if d <= max_dist && best.is_none_or(|bb| d < bb.1) {
                    *best = Some((q, d, i as usize));
                }
            }
        };
        for r in 0..=max_r {
            if r == 0 {
                visit(cx, cy, &mut best);
            } else {
                // The cells at Chebyshev distance r in \`SegmentIndex\`'s order, those outside
                // the grid left out: first the rows y = cy ∓ r column by column, then the
                // columns x = cx ∓ r row by row.
                let (top, bottom) = (cy - r, cy + r);
                let (top_in, bottom_in) = ((0..ny).contains(&top), (0..ny).contains(&bottom));
                if top_in || bottom_in {
                    for x in (cx - r).max(0)..=(cx + r).min(nx - 1) {
                        if top_in {
                            visit(x, top, &mut best);
                        }
                        if bottom_in {
                            visit(x, bottom, &mut best);
                        }
                    }
                }
                let (left, right) = (cx - r, cx + r);
                let (left_in, right_in) = ((0..nx).contains(&left), (0..nx).contains(&right));
                if left_in || right_in {
                    for y in (cy - r + 1).max(0)..(cy + r).min(ny) {
                        if left_in {
                            visit(left, y, &mut best);
                        }
                        if right_in {
                            visit(right, y, &mut best);
                        }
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

impl SegGrid {
    /// The order in which `nearest` from `p` meets segment `i` first: (ring of cells, place
    /// in that ring, place in the cell). Only compared between segments.
    fn rank(&self, p: Point, i: usize) -> (i64, i64, usize) {
        let (nx, ny) = (self.nx as i64, self.ny as i64);
        let (cx, cy) = self.cell_of(p);
        let (cx, cy) = (cx.clamp(0, nx - 1), cy.clamp(0, ny - 1));
        let (a, b) = self.segs[i];
        let mut best = (i64::MAX, i64::MAX, usize::MAX);
        self.visit_cells(a, b, |c| {
            let (x, y) = ((c % self.nx) as i64, (c / self.nx) as i64);
            let r = (x - cx).abs().max((y - cy).abs());
            // Place in ring r as `nearest` walks it (rows first, column by column, top
            // before bottom; then the side columns row by row, left before right).
            let pos = if r == 0 {
                0
            } else if y == cy - r || y == cy + r {
                2 * (x - (cx - r)) + i64::from(y == cy + r)
            } else {
                2 * (2 * r + 1) + 2 * (y - (cy - r + 1)) + i64::from(x == cx + r)
            };
            let k = self.ids[self.start[c] as usize..self.start[c + 1] as usize]
                .iter()
                .position(|&j| j as usize == i)
                .unwrap_or(usize::MAX);
            best = best.min((r, pos, k));
        });
        best
    }
}

/// Nearest-segment queries answering exactly as [`SegGrid::nearest`] (and so as
/// `SegmentIndex::nearest`): the nearest segment is found through a tree of bounding boxes
/// over runs of consecutive segments (a ring's segments lie next to each other, so few boxes
/// are opened); equally near segments are ordered as the grid would meet them.
#[derive(Debug, Clone, Default)]
pub(crate) struct NearestTree {
    grid: SegGrid,
    nodes: Vec<Node>,
}

/// A box over the segments `lo..hi` and its two halves (none for a leaf).
#[derive(Debug, Clone, Copy)]
struct Node {
    min: Point,
    max: Point,
    lo: usize,
    hi: usize,
    kids: Option<(usize, usize)>,
}

impl NearestTree {
    const LEAF: usize = 4;

    pub(crate) fn new(segments: Vec<(Point, Point)>) -> NearestTree {
        let grid = SegGrid::new(segments);
        let mut t = NearestTree { grid, nodes: Vec::new() };
        if !t.grid.segs.is_empty() {
            t.build(0, t.grid.segs.len());
        }
        t
    }

    fn build(&mut self, lo: usize, hi: usize) -> usize {
        let mut min = Point::new(f64::INFINITY, f64::INFINITY);
        let mut max = Point::new(f64::NEG_INFINITY, f64::NEG_INFINITY);
        for &(a, b) in &self.grid.segs[lo..hi] {
            min = Point::new(min.x.min(a.x).min(b.x), min.y.min(a.y).min(b.y));
            max = Point::new(max.x.max(a.x).max(b.x), max.y.max(a.y).max(b.y));
        }
        let id = self.nodes.len();
        self.nodes.push(Node { min, max, lo, hi, kids: None });
        if hi - lo > Self::LEAF {
            let mid = lo + (hi - lo) / 2;
            let l = self.build(lo, mid);
            let r = self.build(mid, hi);
            self.nodes[id].kids = Some((l, r));
        }
        id
    }

    /// As `SegGrid::nearest`.
    pub(crate) fn nearest(&self, p: Point, max_dist: f64) -> Option<(Point, f64, usize)> {
        if self.grid.segs.is_empty() || !p.is_finite() {
            return None;
        }
        let box_d2 = |n: &Node| {
            let dx = (n.min.x - p.x).max(p.x - n.max.x).max(0.0);
            let dy = (n.min.y - p.y).max(p.y - n.max.y).max(0.0);
            dx * dx + dy * dy
        };
        let mut best = f64::INFINITY;
        let mut hits: Vec<(Point, f64, usize)> = Vec::new();
        let mut stack = vec![0usize];
        while let Some(k) = stack.pop() {
            let n = self.nodes[k];
            // Nothing in a box farther than the best so far can come as near (the margin, far
            // above rounding, keeps every exact tie).
            if box_d2(&n) > best * best * (1.0 + 1e-9) + 1e-18 {
                continue;
            }
            match n.kids {
                Some((l, r)) => {
                    // Nearer box first (popped last pushed).
                    if box_d2(&self.nodes[l]) <= box_d2(&self.nodes[r]) {
                        stack.push(r);
                        stack.push(l);
                    } else {
                        stack.push(l);
                        stack.push(r);
                    }
                }
                None => {
                    for (k, &(sa, sb)) in self.grid.segs[n.lo..n.hi].iter().enumerate() {
                        let i = n.lo + k;
                        let (q, _) = closest_point_on_segment(p, sa, sb);
                        let d = q.dist(p);
                        if d > max_dist || d > best {
                            continue;
                        }
                        if d < best {
                            best = d;
                            hits.clear();
                        }
                        hits.push((q, d, i));
                    }
                }
            }
        }
        match hits.len() {
            0 => None,
            1 => Some(hits[0]),
            _ => hits.into_iter().min_by_key(|h| self.grid.rank(p, h.2)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kasnak_geom::SegmentIndex;

    #[test]
    fn answers_exactly_as_the_segment_index() {
        // Rings of several sizes; query points inside, near and far outside their grids.
        let ring = |cx: f64, cy: f64, rx: f64, ry: f64, n: usize| -> Vec<(Point, Point)> {
            let pts: Vec<Point> = (0..n)
                .map(|k| {
                    let a = k as f64 / n as f64 * std::f64::consts::TAU;
                    Point::new(cx + rx * a.cos(), cy + ry * a.sin())
                })
                .collect();
            (0..n).map(|i| (pts[i], pts[(i + 1) % n])).collect()
        };
        let sets = [
            ring(0.0, 0.0, 30.0, 30.0, 180),
            ring(-12.0, 0.0, 6.0, 6.0, 72),
            ring(5.0, 3.0, 40.0, 3.0, 64),
            vec![
                (Point::new(0.0, 0.0), Point::new(10.0, 0.0)),
                (Point::new(10.0, 0.0), Point::new(10.0, 0.0)),
            ],
            // A polygon with collinear and repeated vertices (exact ties).
            vec![
                (Point::new(0.0, 0.0), Point::new(4.0, 0.0)),
                (Point::new(4.0, 0.0), Point::new(4.0, 4.0)),
                (Point::new(4.0, 4.0), Point::new(0.0, 4.0)),
                (Point::new(0.0, 4.0), Point::new(0.0, 0.0)),
            ],
        ];
        let mut checked = 0;
        for segs in sets {
            let a = SegmentIndex::new(segs.clone());
            let b = SegGrid::new(segs.clone());
            let t = NearestTree::new(segs);
            for k in 0..4000u64 {
                let u = crate::common::unit(11, k, 0) * 200.0 - 100.0;
                let v = crate::common::unit(11, k, 1) * 200.0 - 100.0;
                // Some points on the grid lines and at the centre of the squares.
                let p = if k % 7 == 0 { Point::new(u.round(), v.round()) } else { Point::new(u, v) };
                for max_dist in [f64::INFINITY, 5.0, 60.0] {
                    let (x, y) = (a.nearest(p, max_dist), b.nearest(p, max_dist));
                    let z = t.nearest(p, max_dist);
                    assert_eq!(format!("{y:?}"), format!("{z:?}"), "tree p {p:?} max {max_dist}");
                    let same = match (x, y) {
                        (None, None) => true,
                        (Some(x), Some(y)) => {
                            x.0.x.to_bits() == y.0.x.to_bits()
                                && x.0.y.to_bits() == y.0.y.to_bits()
                                && x.1.to_bits() == y.1.to_bits()
                                && x.2 == y.2
                        }
                        _ => false,
                    };
                    assert!(same, "p {p:?} max {max_dist}: {x:?} vs {y:?}");
                    checked += 1;
                }
            }
        }
        assert_eq!(checked, 5 * 4000 * 3);
    }
}
