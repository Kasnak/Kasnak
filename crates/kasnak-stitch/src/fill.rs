//! Tatami (step) fill (PLAN.md §6.4).
//!
//! 1. Rotate the polygons by `-angle` so rows are horizontal.
//! 2. Scan rows every `spacing` on a global grid; drop spans shorter than `min_segment`.
//! 3. Boustrophedon decomposition: consecutive rows whose spans overlap one-to-one form a
//!    *cell*; every split / merge starts new cells.
//! 4. Each cell is sewn back and forth. Needle points lie on a global grid
//!    `x = k·length + (row mod stagger)·length / stagger`, plus the exact row ends extended
//!    by the pull compensation (limited so neighbouring spans never overlap).
//! 5. Routing: greedy choice of the next cell and its entry corner. Cells are connected by
//!    travel runs either straight inside the shape or along the boundary inset by
//!    `travel_inset`; candidate routes are scored by length plus a penalty for travel that
//!    lies on already sewn cells (visible). Jumps (with trims when long) are used only when
//!    no route exists or the best one would stay visible for more than 3 mm.
//! 6. Rotate back.

use crate::common::{CORNER_DEG, Env, Link, Linker, MAX_POINTS, Plan, num};
use crate::shape::{Geo, open_lines, polygons_of};
use crate::underlay;
use kasnak_core::{Error, FillParams, Point, Result, Underlay};
use kasnak_geom::polygon::{all_rings, rotate_polygons};
use kasnak_geom::{ArcPolyline, Frame, Polygon, ScanRow, SegmentIndex, inset, resample, scan_rows};

/// Travel on top of sewn stitches longer than this (mm) is replaced by a jump (PLAN §6.4:
/// no visible travel on top; about the length of the row ends a travel has to pass).
const MAX_VISIBLE: f64 = 1.0;
/// Weight of visible travel in route scores.
const VISIBLE_WEIGHT: f64 = 4.0;
/// Number of nearest candidate entries evaluated with full routing.
const ROUTE_CANDIDATES: usize = 8;
/// Next-cell entries evaluated by the one-step lookahead.
const LOOKAHEAD: usize = 3;
/// Weight of the lookahead cost.
const LOOKAHEAD_WEIGHT: f64 = 0.7;
/// Base cost of a jump in route scores (mm-equivalent).
const JUMP_COST: f64 = 20.0;

/// Fill parameters resolved for one fill pass (top or underlay).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct FillSpec {
    /// Row direction (radians).
    pub angle: f64,
    pub spacing: f64,
    pub length: f64,
    pub stagger: u32,
    pub pull_comp: f64,
    pub min_segment: f64,
    pub travel_inset: f64,
    pub min_stitch: f64,
    pub travel_len: f64,
    /// Travel is hidden under later layers (underlay): no visibility penalty or limit.
    pub hidden: bool,
}

impl FillSpec {
    /// Top-fill spec from the object parameters, fabric and machine.
    pub fn top(p: &FillParams, env: &Env) -> FillSpec {
        FillSpec {
            angle: num(p.angle_deg, -1e6, 1e6, 45.0).to_radians(),
            spacing: (num(p.spacing, 0.1, 20.0, 0.4) * env.spacing_factor).max(0.1),
            length: env.stitch_len(p.stitch_length, 3.5),
            stagger: (p.stagger as u32).clamp(1, 16),
            pull_comp: num(p.pull_comp, -1.0, 5.0, 0.2) + env.pull_add,
            min_segment: num(p.min_segment, 0.0, 10.0, 0.5),
            travel_inset: num(p.travel_inset, 0.0, 10.0, 0.4),
            min_stitch: env.min_stitch,
            travel_len: env.travel_len(),
            hidden: false,
        }
    }
}

/// One row span inside a cell (local, rotated coordinates).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct RowSpan {
    pub k: i64,
    pub y: f64,
    pub x0: f64,
    pub x1: f64,
    /// Pull compensation applied at the left / right end.
    pub c0: f64,
    pub c1: f64,
}

/// A boustrophedon cell: spans of consecutive rows, one per row.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Cell {
    pub spans: Vec<RowSpan>,
}

/// Decompose scan rows into monotone cells.
pub(crate) fn build_cells(rows: &[ScanRow], min_len: f64, pull_comp: f64) -> Vec<Cell> {
    let mut cells: Vec<Cell> = Vec::new();
    let mut prev: Vec<(RowSpan, usize)> = Vec::new();
    let mut prev_k: Option<i64> = None;
    for row in rows {
        let spans: Vec<(f64, f64)> = row.spans.iter().copied().filter(|s| s.1 - s.0 >= min_len).collect();
        if spans.is_empty() {
            prev.clear();
            prev_k = None;
            continue;
        }
        let m = spans.len();
        let cur: Vec<RowSpan> = (0..m)
            .map(|i| {
                let (x0, x1) = spans[i];
                let (c0, c1) = if pull_comp >= 0.0 {
                    // Never extend into the gap beyond its middle (neighbouring spans).
                    let c0 = if i == 0 {
                        pull_comp
                    } else {
                        pull_comp.min(((x0 - spans[i - 1].1) / 2.0 - 0.05).max(0.0))
                    };
                    let c1 = if i + 1 == m {
                        pull_comp
                    } else {
                        pull_comp.min(((spans[i + 1].0 - x1) / 2.0 - 0.05).max(0.0))
                    };
                    (c0, c1)
                } else {
                    // Negative compensation shortens rows, at most by a quarter per side.
                    let c = pull_comp.max(-(x1 - x0) * 0.25);
                    (c, c)
                };
                RowSpan { k: row.index, y: row.y, x0, x1, c0, c1 }
            })
            .collect();
        let mut assigned = vec![usize::MAX; m];
        if prev_k == Some(row.index - 1) && !prev.is_empty() {
            let mut up: Vec<Vec<usize>> = vec![Vec::new(); m];
            let mut down = vec![0usize; prev.len()];
            let (mut i, mut j) = (0, 0);
            while i < prev.len() && j < m {
                let (p, c) = (&prev[i].0, &cur[j]);
                if p.x0.max(c.x0) < p.x1.min(c.x1) {
                    up[j].push(i);
                    down[i] += 1;
                }
                if p.x1 < c.x1 {
                    i += 1;
                } else {
                    j += 1;
                }
            }
            for j in 0..m {
                if up[j].len() == 1 && down[up[j][0]] == 1 {
                    assigned[j] = prev[up[j][0]].1;
                }
            }
        }
        let mut next_prev = Vec::with_capacity(m);
        for j in 0..m {
            let id = if assigned[j] == usize::MAX {
                cells.push(Cell::default());
                cells.len() - 1
            } else {
                assigned[j]
            };
            cells[id].spans.push(cur[j]);
            next_prev.push((cur[j], id));
        }
        prev = next_prev;
        prev_k = Some(row.index);
    }
    cells
}

impl RowSpan {
    fn left(&self) -> Point {
        Point::new(self.x0 - self.c0, self.y)
    }

    fn right(&self) -> Point {
        Point::new(self.x1 + self.c1, self.y)
    }
}

/// Entry and exit points of a cell for an orientation (local coordinates).
fn cell_ends(cell: &Cell, rev: bool, left: bool) -> (Point, Point) {
    let m = cell.spans.len();
    let first = if rev { &cell.spans[m - 1] } else { &cell.spans[0] };
    let last = if rev { &cell.spans[0] } else { &cell.spans[m - 1] };
    let entry = if left { first.left() } else { first.right() };
    let last_l2r = if (m - 1).is_multiple_of(2) { left } else { !left };
    let exit = if last_l2r { last.right() } else { last.left() };
    (entry, exit)
}

/// Needle points of one row (local), from one end to the other.
fn row_points(span: &RowSpan, l2r: bool, spec: &FillSpec, out: &mut Vec<Point>) {
    let xs = span.x0 - span.c0;
    let xe = span.x1 + span.c1;
    let len = spec.length.max(0.1);
    let st = spec.stagger.max(1) as i64;
    let off = span.k.rem_euclid(st) as f64 / st as f64 * len;
    let gap = spec.min_stitch.max(0.25 * len);
    let (lo, hi) = (xs + gap, xe - gap);
    let mut grid: Vec<f64> = Vec::new();
    if hi > lo {
        let m0 = ((lo - off) / len).ceil() as i64;
        let m1 = ((hi - off) / len).floor() as i64;
        if m1 >= m0 && m1 - m0 < 10_000_000 {
            grid.extend((m0..=m1).map(|m| off + m as f64 * len));
        }
    }
    let y = span.y;
    if l2r {
        out.push(Point::new(xs, y));
        out.extend(grid.iter().map(|&x| Point::new(x, y)));
        out.push(Point::new(xe, y));
    } else {
        out.push(Point::new(xe, y));
        out.extend(grid.iter().rev().map(|&x| Point::new(x, y)));
        out.push(Point::new(xs, y));
    }
}

/// All needle points of a cell for an orientation (local).
fn cell_points(cell: &Cell, rev: bool, left: bool, spec: &FillSpec) -> Vec<Point> {
    let mut out = Vec::new();
    let m = cell.spans.len();
    for i in 0..m {
        let span = if rev { &cell.spans[m - 1 - i] } else { &cell.spans[i] };
        let l2r = if i % 2 == 0 { left } else { !left };
        row_points(span, l2r, spec, &mut out);
    }
    out
}

/// Which cell covers a local point (rows indexed by k).
struct Coverage {
    k0: i64,
    spacing: f64,
    rows: Vec<Vec<(f64, f64, usize)>>,
}

impl Coverage {
    fn new(cells: &[Cell], spacing: f64) -> Coverage {
        let k0 = cells.iter().flat_map(|c| c.spans.iter().map(|s| s.k)).min().unwrap_or(0);
        let k1 = cells.iter().flat_map(|c| c.spans.iter().map(|s| s.k)).max().unwrap_or(0);
        let mut rows = vec![Vec::new(); (k1 - k0 + 1).max(0) as usize];
        for (id, c) in cells.iter().enumerate() {
            for s in &c.spans {
                rows[(s.k - k0) as usize].push((s.x0 - s.c0.max(0.0), s.x1 + s.c1.max(0.0), id));
            }
        }
        Coverage { k0, spacing, rows }
    }

    fn cell_at(&self, p: Point) -> Option<usize> {
        let k = (p.y / self.spacing - 0.5).round() as i64;
        let row = self.rows.get(usize::try_from(k - self.k0).ok()?)?;
        row.iter().find(|(a, b, _)| p.x >= a - 0.05 && p.x <= b + 0.05).map(|r| r.2)
    }

    /// Length of `path` (starting at `from`) that lies outside unsewn cells.
    fn visible_len(&self, from: Point, path: &[Point], sewn: &[bool]) -> f64 {
        let mut vis = 0.0;
        let mut a = from;
        for &b in path {
            let d = a.dist(b);
            let n = (d / 0.5).ceil().max(1.0) as usize;
            let step = d / n as f64;
            for k in 0..n {
                let q = a.lerp(b, (k as f64 + 0.5) / n as f64);
                let covered = self.cell_at(q).is_some_and(|c| !sewn[c]);
                if !covered {
                    vis += step;
                }
            }
            a = b;
        }
        vis
    }
}

/// Travel routing inside the (local) shape.
struct Router<'a> {
    polys: &'a [Polygon],
    index: SegmentIndex,
    rings: Vec<ArcPolyline>,
    ring_indices: Vec<SegmentIndex>,
    ring_index: SegmentIndex,
    seg_owner: Vec<(usize, usize)>,
}

impl<'a> Router<'a> {
    fn new(polys: &'a [Polygon], travel_inset: f64) -> Router<'a> {
        let mut travel = if travel_inset > 1e-6 { inset(polys, travel_inset) } else { Vec::new() };
        if travel.is_empty() {
            travel = polys.to_vec();
        }
        let mut rings = Vec::new();
        let mut ring_indices = Vec::new();
        let mut segs = Vec::new();
        let mut owner = Vec::new();
        for r in all_rings(&travel) {
            if r.len() < 2 {
                continue;
            }
            let ri = rings.len();
            let mut own = Vec::with_capacity(r.len());
            for i in 0..r.len() {
                let s = (r[i], r[(i + 1) % r.len()]);
                segs.push(s);
                own.push(s);
                owner.push((ri, i));
            }
            rings.push(ArcPolyline::new(r, true));
            ring_indices.push(SegmentIndex::new(own));
        }
        Router {
            polys,
            index: SegmentIndex::from_polygons(polys),
            rings,
            ring_indices,
            ring_index: SegmentIndex::new(segs),
            seg_owner: owner,
        }
    }

    fn inside(&self, a: Point, b: Point) -> bool {
        !self.index.crosses(a, b, 1e-6) && kasnak_geom::polygon::contains(self.polys, a.lerp(b, 0.5))
    }

    fn ring_proj(&self, p: Point) -> Option<(usize, f64, Point)> {
        let (q, _, seg) = self.ring_index.nearest(p, f64::INFINITY)?;
        let (r, i) = *self.seg_owner.get(seg)?;
        let ring = &self.rings[r];
        let s = ring.cumulative()[i] + ring.points()[i].dist(q);
        Some((r, s, q))
    }

    /// The shorter way along ring `r` from arc length `s0` to `s1` (inclusive end points).
    fn walk(&self, r: usize, s0: f64, s1: f64) -> Vec<Point> {
        let ring = &self.rings[r];
        let l = ring.length();
        let fwd = (s1 - s0).rem_euclid(l);
        if fwd <= l - fwd {
            ring.sub_path(s0, s1)
        } else {
            let mut v = ring.sub_path(s1, s0);
            v.reverse();
            v
        }
    }

    /// Route between two different rings with one straight bridge inside the shape
    /// (e.g. from the outline to a hole's boundary). Excludes `a`, ends at `b`.
    fn bridge(&self, b: Point, from: (usize, f64), to: (usize, f64, Point)) -> Option<Vec<Point>> {
        let (ra, sa) = from;
        let (rb, sb, qb) = to;
        let ring_a = &self.rings[ra];
        let ring_b = &self.rings[rb];
        let (la, lb) = (ring_a.length(), ring_b.length());
        let ring_dist = |s0: f64, s1: f64, l: f64| {
            let d = (s1 - s0).rem_euclid(l);
            d.min(l - d)
        };
        let n = ((la / 2.0).ceil() as usize).clamp(8, 200);
        let mut cands: Vec<(f64, f64, Point, f64, Point)> = Vec::with_capacity(n);
        for k in 0..n {
            let s = la * k as f64 / n as f64;
            let p = ring_a.point_at(s);
            let Some((q, d, seg)) = self.ring_indices[rb].nearest(p, f64::INFINITY) else { continue };
            let sq = ring_b.cumulative()[seg] + ring_b.points()[seg].dist(q);
            let cost = ring_dist(sa, s, la) + d + ring_dist(sq, sb, lb);
            cands.push((cost, s, p, sq, q));
        }
        cands.sort_by(|x, y| x.0.total_cmp(&y.0));
        let (_, s, p, sq, _) = cands.into_iter().take(12).find(|c| self.inside(c.2, c.4))?;
        let mut path = self.walk(ra, sa, s);
        if path.last().is_none_or(|l| l.dist(p) > 1e-9) {
            path.push(p);
        }
        path.extend(self.walk(rb, sq, sb));
        if path.last().is_none_or(|l| l.dist(qb) > 1e-6) {
            path.push(qb);
        }
        path.push(b);
        Some(path)
    }

    /// Candidate travel paths from `a` to `b` (each excludes `a` and ends at `b`).
    fn candidates(&self, a: Point, b: Point) -> Vec<Vec<Point>> {
        let mut out = Vec::new();
        if a.dist(b) < 1e-9 {
            out.push(vec![b]);
            return out;
        }
        if self.inside(a, b) {
            out.push(vec![b]);
        }
        let (Some((ra, sa, qa)), Some((rb, sb, qb))) = (self.ring_proj(a), self.ring_proj(b)) else {
            return out;
        };
        if ra == rb {
            let ring = &self.rings[ra];
            let fwd = ring.sub_path(sa, sb);
            let mut bwd = ring.sub_path(sb, sa);
            bwd.reverse();
            for mut path in [fwd, bwd] {
                if path.first().is_some_and(|f| f.dist(qa) > 1e-6) {
                    path.insert(0, qa);
                }
                if path.last().is_some_and(|l| l.dist(qb) > 1e-6) {
                    path.push(qb);
                }
                path.push(b);
                out.push(path);
            }
        } else if let Some(mut path) = self.bridge(b, (ra, sa), (rb, sb, qb)) {
            if path.first().is_some_and(|f| f.dist(qa) > 1e-6) {
                path.insert(0, qa);
            }
            out.push(path);
        }
        out
    }

    /// Best route: `(path, cost, visible)`.
    fn best(
        &self,
        a: Point,
        b: Point,
        cov: &Coverage,
        sewn: &[bool],
        hidden: bool,
    ) -> Option<(Vec<Point>, f64, f64)> {
        let mut best: Option<(Vec<Point>, f64, f64)> = None;
        for path in self.candidates(a, b) {
            let len = kasnak_geom::polyline::length(&path) + a.dist(path[0]);
            let vis = if hidden { 0.0 } else { cov.visible_len(a, &path, sewn) };
            let cost = len + VISIBLE_WEIGHT * vis;
            if best.as_ref().is_none_or(|bb| cost < bb.1) {
                best = Some((path, cost, vis));
            }
        }
        best
    }
}

/// A routing decision: (cost, cell, reversed rows, start at the left end, travel route).
type Choice = (f64, usize, bool, bool, Option<Vec<Point>>);

/// Resample a travel path (from `a`) into stitches; excludes `a`.
fn travel_stitches(a: Point, path: &[Point], len: f64) -> Vec<Point> {
    let mut pts = Vec::with_capacity(path.len() + 1);
    pts.push(a);
    pts.extend_from_slice(path);
    let r = resample(&pts, false, len, CORNER_DEG);
    r.into_iter().skip(1).collect()
}

/// Tatami fill of polygons. Returns an empty plan when no row survives (shape thinner
/// than the row spacing); callers fall back to a run.
pub(crate) fn tatami(polys: &[Polygon], spec: &FillSpec, entry: Option<Point>, exit: Option<Point>) -> Plan {
    let frame = Frame::new(spec.angle);
    let local = rotate_polygons(polys, -spec.angle);
    let rows = scan_rows(&local, spec.spacing, 0.5);
    let cells = build_cells(&rows, spec.min_segment, spec.pull_comp);
    if cells.is_empty() {
        return Plan::new();
    }
    let cov = Coverage::new(&cells, spec.spacing);
    let router = Router::new(&local, spec.travel_inset);
    let clamp_inside = |p: Point| -> Point {
        if kasnak_geom::polygon::contains(&local, p) {
            p
        } else {
            router.index.nearest(p, f64::INFINITY).map_or(p, |n| n.0)
        }
    };
    let entry_l = entry.map(|p| clamp_inside(frame.to_local(p)));
    let exit_l = exit.map(|p| clamp_inside(frame.to_local(p)));
    let n = cells.len();
    let reserved = match exit_l {
        Some(e) if n > 1 => (0..n).min_by(|&i, &j| {
            let d = |c: usize| {
                [(false, false), (false, true), (true, false), (true, true)]
                    .iter()
                    .map(|&(r, l)| cell_ends(&cells[c], r, l).1.dist(e))
                    .fold(f64::INFINITY, f64::min)
            };
            d(i).total_cmp(&d(j))
        }),
        _ => None,
    };
    let mut sewn = vec![false; n];
    let mut plan = Plan::new();
    let mut cur: Option<Point> = entry_l;
    if let Some(e) = entry_l {
        plan.push(Link::Jump, vec![e]);
    }
    const ORIENTS: [(bool, bool); 4] = [(false, true), (false, false), (true, true), (true, false)];
    // Cost of reaching `en` from `from`: a travel route, or a jump (penalised).
    let route_cost = |from: Point, en: Point, sewn: &[bool]| -> (f64, Option<Vec<Point>>) {
        match router.best(from, en, &cov, sewn, spec.hidden) {
            Some((path, cost, vis)) if vis <= MAX_VISIBLE => (cost, Some(path)),
            _ => (JUMP_COST + 3.0 * from.dist(en), None),
        }
    };
    // Nearest `k` cell entries from `from` among `pool`.
    let nearest_entries = |from: Point, pool: &[usize], k: usize| -> Vec<(f64, usize, bool, bool)> {
        let mut v: Vec<(f64, usize, bool, bool)> = pool
            .iter()
            .flat_map(|&c| ORIENTS.iter().map(move |&(r, l)| (c, r, l)))
            .map(|(c, r, l)| (from.dist(cell_ends(&cells[c], r, l).0), c, r, l))
            .collect();
        v.sort_by(|a, b| a.0.total_cmp(&b.0));
        v.truncate(k);
        v
    };
    // One-step lookahead: cheapest connection from `from` to one of the next cells.
    let lookahead = |from: Point, sewn: &[bool]| -> f64 {
        let rem: Vec<usize> = (0..n).filter(|&c| !sewn[c]).collect();
        if rem.is_empty() {
            return 0.0;
        }
        let free: Vec<usize> = rem.iter().copied().filter(|&c| Some(c) != reserved).collect();
        let pool = if free.is_empty() { rem } else { free };
        nearest_entries(from, &pool, LOOKAHEAD)
            .into_iter()
            .map(|(_, c, r, l)| route_cost(from, cell_ends(&cells[c], r, l).0, sewn).0)
            .fold(f64::INFINITY, f64::min)
    };
    for step in 0..n {
        let last_step = step + 1 == n;
        let allowed: Vec<usize> =
            (0..n).filter(|&c| !sewn[c] && (Some(c) != reserved || last_step)).collect();
        let candidates: Vec<(f64, usize, bool, bool)> = match cur {
            None => {
                // Start at the top-most cell (either end of its first row).
                let Some(c) = allowed.iter().copied().min_by(|&a, &b| {
                    let (sa, sb) = (&cells[a].spans[0], &cells[b].spans[0]);
                    sa.k.cmp(&sb.k).then(sa.x0.total_cmp(&sb.x0))
                }) else {
                    break;
                };
                vec![(0.0, c, false, true), (0.0, c, false, false)]
            }
            Some(p) => {
                if last_step && exit_l.is_some() {
                    // Consider every orientation of the last cell (exit matters).
                    nearest_entries(p, &allowed, 4)
                } else {
                    nearest_entries(p, &allowed, ROUTE_CANDIDATES)
                }
            }
        };
        // (cost, cell, rev, left, route)
        let mut chosen: Option<Choice> = None;
        for (_, c, rev, left) in candidates {
            let (en, ex) = cell_ends(&cells[c], rev, left);
            let (mut cost, route) = match cur {
                Some(p) => route_cost(p, en, &sewn),
                None => (0.0, None),
            };
            if last_step {
                cost += exit_l.map_or(0.0, |x| ex.dist(x));
            } else {
                sewn[c] = true;
                cost += LOOKAHEAD_WEIGHT * lookahead(ex, &sewn);
                sewn[c] = false;
            }
            if chosen.as_ref().is_none_or(|ch| cost < ch.0) {
                chosen = Some((cost, c, rev, left, route));
            }
        }
        let Some((_, c, rev, left, route)) = chosen else { break };
        let pts = cell_points(&cells[c], rev, left, spec);
        match (cur, route) {
            (Some(p), Some(path)) => {
                let mut all = travel_stitches(p, &path, spec.travel_len);
                if all.last().is_some_and(|l| pts.first().is_some_and(|f| l.dist(*f) < 1e-9)) {
                    all.pop();
                }
                all.extend(pts);
                plan.push(Link::Stitch, all);
            }
            _ => plan.push(Link::Jump, pts),
        }
        sewn[c] = true;
        cur = Some(cell_ends(&cells[c], rev, left).1);
    }
    if let (Some(x), Some(p)) = (exit_l, cur)
        && p.dist(x) > 1.0
        && let Some((path, _, _)) = router.best(p, x, &cov, &sewn, spec.hidden)
    {
        plan.push(Link::Stitch, travel_stitches(p, &path, spec.travel_len));
    }
    plan.map(|p| frame.to_world(p))
}

/// Run around every ring of the polygons (fallback for shapes too thin to fill, and the
/// edge-run underlay). Rings start near the current position; the last ring starts near
/// `exit` when given.
pub(crate) fn outline_run(polys: &[Polygon], length: f64, entry: Option<Point>, exit: Option<Point>) -> Plan {
    let rings: Vec<&[Point]> = all_rings(polys).into_iter().filter(|r| r.len() >= 2).collect();
    let linker = Linker::new(polys);
    let mut plan = Plan::new();
    let mut cur = entry;
    let mut used = vec![false; rings.len()];
    for step in 0..rings.len() {
        let last = step + 1 == rings.len();
        let pick = (0..rings.len()).filter(|&i| !used[i]).min_by(|&a, &b| {
            let d = |i: usize| {
                cur.map_or(i as f64, |p| kasnak_geom::polyline::dist_point_polyline(p, rings[i], true))
            };
            d(a).total_cmp(&d(b))
        });
        let Some(i) = pick else { break };
        used[i] = true;
        let anchor = if last { exit.or(cur) } else { cur };
        let ring = match anchor {
            Some(p) => kasnak_geom::polyline::ring_start_near(rings[i], p),
            None => rings[i].to_vec(),
        };
        let pts = crate::run::run_points(&ring, true, length);
        let link = match (plan.end(), pts.first()) {
            (Some(a), Some(b)) => linker.link(a, *b, 20.0),
            _ => Link::Jump,
        };
        cur = pts.last().copied();
        plan.push(link, pts);
    }
    plan
}

/// Fill generator entry point.
pub(crate) fn generate(
    geo: &Geo,
    p: &FillParams,
    u: &Underlay,
    entry: Option<Point>,
    exit: Option<Point>,
    env: &Env,
) -> Result<Plan> {
    let lines = geo.as_lines();
    let polys = polygons_of(&lines);
    let open = open_lines(&lines);
    let spec = FillSpec::top(p, env);
    let mut plan = Plan::new();
    if !polys.is_empty() {
        let area = kasnak_geom::polygon::area(&polys);
        if area / (spec.spacing * spec.length) > MAX_POINTS {
            return Err(Error::Invalid("fill would need too many stitches".into()));
        }
        let top = tatami(&polys, &spec, entry, exit);
        let top = if top.is_empty() { outline_run(&polys, spec.length.min(2.5), entry, exit) } else { top };
        let layers = underlay::resolve(u, || underlay::auto_fill(env.strength, &polys));
        let ul = underlay::area_layers(&polys, &layers, spec.angle, entry, top.start(), env);
        if ul.is_empty() {
            plan = top;
        } else {
            let linker = Linker::new(&polys);
            let link = match (ul.end(), top.start()) {
                (Some(a), Some(b)) => linker.link(a, b, 15.0),
                _ => Link::Jump,
            };
            plan = ul;
            plan.append(top, link);
        }
    }
    if !open.is_empty() {
        let run = crate::run::run_lines(&open, env.stitch_len(2.5, 2.5), 1, plan.end().or(entry), None);
        plan.append(run, Link::Jump);
    }
    Ok(plan)
}

#[cfg(test)]
mod tests {
    use super::*;
    use kasnak_geom::polygons_from_rings;

    fn p(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    fn spec(angle: f64) -> FillSpec {
        FillSpec {
            angle,
            spacing: 0.4,
            length: 3.5,
            stagger: 4,
            pull_comp: 0.0,
            min_segment: 0.5,
            travel_inset: 0.4,
            min_stitch: 0.3,
            travel_len: 3.0,
            hidden: false,
        }
    }

    #[test]
    fn cells_of_u_shape() {
        // U shape: rows split into two spans in the upper part.
        let polys = polygons_from_rings(&[vec![
            p(0., 0.),
            p(4., 0.),
            p(4., 6.),
            p(6., 6.),
            p(6., 0.),
            p(10., 0.),
            p(10., 10.),
            p(0., 10.),
        ]]);
        let rows = scan_rows(&polys, 0.5, 0.5);
        let cells = build_cells(&rows, 0.1, 0.0);
        assert_eq!(cells.len(), 3, "{}", cells.len());
    }

    #[test]
    fn grid_is_global_and_staggered() {
        let s = spec(0.0);
        let mut a = Vec::new();
        row_points(&RowSpan { k: 1, y: 0.6, x0: 0.0, x1: 20.0, c0: 0.0, c1: 0.0 }, true, &s, &mut a);
        let mut b = Vec::new();
        row_points(&RowSpan { k: 1, y: 0.6, x0: 3.3, x1: 30.0, c0: 0.0, c1: 0.0 }, false, &s, &mut b);
        // Interior points of both rows lie on the same grid (offset 3.5/4).
        let off = 3.5 / 4.0;
        for q in a[1..a.len() - 1].iter().chain(b[1..b.len() - 1].iter()) {
            let m = (q.x - off) / 3.5;
            assert!((m - m.round()).abs() < 1e-9, "{q:?}");
        }
    }

    #[test]
    fn tatami_covers_square() {
        let polys = polygons_from_rings(&[vec![p(0., 0.), p(20., 0.), p(20., 20.), p(0., 20.)]]);
        let plan = tatami(&polys, &spec(0.3), None, None);
        let pts: Vec<Point> = plan
            .pieces
            .iter()
            .flat_map(|pc| match pc {
                crate::common::Piece::Path { points, .. } => points.clone(),
                _ => vec![],
            })
            .collect();
        assert!(pts.len() > 250, "{}", pts.len());
        // Every needle point is inside (or on) the square.
        for q in &pts {
            assert!(q.x > -0.01 && q.x < 20.01 && q.y > -0.01 && q.y < 20.01, "{q:?}");
        }
    }

    #[test]
    fn ring_with_hole_routes_without_many_jumps() {
        let mut outer = Vec::new();
        let mut inner = Vec::new();
        for i in 0..90 {
            let a = i as f64 / 90.0 * std::f64::consts::TAU;
            outer.push(p(20.0 * a.cos(), 20.0 * a.sin()));
            inner.push(p(8.0 * a.cos(), 8.0 * a.sin()));
        }
        let polys = polygons_from_rings(&[outer, inner]);
        let plan = tatami(&polys, &spec(0.0), None, None);
        let jumps = plan
            .pieces
            .iter()
            .filter(|pc| matches!(pc, crate::common::Piece::Path { link: Link::Jump, .. }))
            .count();
        assert!(jumps <= 2, "jumps: {jumps}");
    }

    #[test]
    fn honours_entry_and_exit() {
        let polys = polygons_from_rings(&[vec![p(0., 0.), p(20., 0.), p(20., 10.), p(0., 10.)]]);
        let entry = p(20.0, 10.0);
        let exit = p(0.0, 0.0);
        let plan = tatami(&polys, &spec(0.0), Some(entry), Some(exit));
        assert!(plan.start().unwrap().dist(entry) < 0.5);
        assert!(plan.end().unwrap().dist(exit) < 1.5, "{:?}", plan.end());
    }
}
