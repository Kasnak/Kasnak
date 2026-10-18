//! Cross-stitch fill (FS-13): one X per grid cell inside the shape.
//!
//! - **Grid.** Square cells of `cell` mm, aligned to the design origin (`design_grid`, so
//!   neighbouring objects share one grid) or to the object's bounds. A cell gets a cross when at
//!   least `coverage` of its area lies inside the shape (measured exactly along 8 scan lines
//!   per cell row; `coverage` 0 = any overlap).
//! - **Leg order.** Like hand cross-stitch every X has its bottom leg "/" (bottom-left to
//!   top-right) sewn before its top leg "\" (top-left to bottom-right), so all top legs lie the
//!   same way.
//! - **`repeats` = 1 (single legs):** the "/" legs of neighbouring cells line up into
//!   diagonal lines, so the whole bottom layer is sewn as diagonal lines (the first sweep starts
//!   at an extreme diagonal), then the top layer the same way along the other diagonal.
//! - **Hidden travel.** Between lines (and rows) the needle moves only along leg positions
//!   that stitches sewn later lie on: half arms (corner → centre) of cells whose top leg is not
//!   sewn yet, or the whole top leg of a finished cell (no needle in its centre). The shortest
//!   such route is found over corners and cell centres; usually it is the two half arms
//!   through the centre of the next line's first cell. Where no covered route exists (e.g. a
//!   row inset by two cells from the finished row above) the route may step along the outer
//!   edge of the cross field (heavily penalised). Only separate islands are joined by jumps.
//! - **`repeats` = 2 (double legs):** sewn row by row like hand work. Along each run of
//!   neighbouring cells the needle goes out sewing the bottom legs and comes back sewing the top
//!   legs; the travel between legs runs through each cell's centre along its own arms, so every
//!   arm is sewn exactly twice, the top leg is always last and no stitch lies outside the X's.
//!   A run starts and ends at the same corner; rows are joined by hidden travel.
//!
//! The pinned entry chooses the start; an exit is not honoured (reversing the sewing order
//! would put the bottom legs on top). Underlay `Auto` = none.

use crate::common::{DIRECT_GAP, Env, Link, MAX_POINTS, Plan, num};
use kasnak_core::{CrossParams, Error, Point, Result, Underlay};
use kasnak_geom::{PointGrid, Polygon, scan_rows};
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

/// Sub-rows per cell row used to measure coverage.
const SUBROWS: i64 = 8;
/// Upper bound on grid cells in the object's bounds.
const MAX_CELLS: usize = 4_000_000;
/// Search budget of one hidden-travel route (nodes = corners and cell centres).
const MAX_ROUTE_NODES: usize = 400_000;
/// Route weight of one step along the field's outer edge (a half arm weighs 1): visible, so
/// only used where no covered route exists.
const EDGE_WEIGHT: u32 = 6;

/// Cross-stitch generator entry point.
pub(crate) fn generate(
    geo: &crate::shape::Geo,
    p: &CrossParams,
    u: &Underlay,
    entry: Option<Point>,
    exit: Option<Point>,
    env: &Env,
) -> Result<Plan> {
    let cell = num(p.cell, 1.0, 25.0, 2.5);
    let coverage = num(p.coverage, 0.0, 1.0, 0.5);
    let double = p.repeats >= 2;
    let design_grid = p.design_grid;
    // Reversing would sew the top legs first: start near the exit instead of ending there.
    let start = entry.or(exit);
    crate::area::generate(geo, u, start, None, env, 0.0, |polys, start| {
        let field = Field::new(polys, cell, coverage, design_grid)?;
        if field.count == 0 {
            return Ok(Plan::new());
        }
        let per_cell = if double { 6.0 } else { 2.5 };
        if field.count as f64 * per_cell > MAX_POINTS {
            return Err(Error::Invalid("cross-stitch would need too many stitches".into()));
        }
        Ok(if double { field.rows(start) } else { field.diagonals(start) })
    })
}

/// The selected cells on the grid `x = x0 + i·c`, `y = y0 + j·c`.
struct Field {
    x0: f64,
    y0: f64,
    c: f64,
    /// Cell index range covered by `sel` (`i0..i0 + nx`, `j0..j0 + ny`).
    i0: i64,
    j0: i64,
    nx: i64,
    ny: i64,
    sel: Vec<bool>,
    count: usize,
}

/// A grid corner `(i, j)` = point `(x0 + i·c, y0 + j·c)`.
type Corner = (i64, i64);

impl Field {
    fn new(polys: &[Polygon], c: f64, coverage: f64, design_grid: bool) -> Result<Field> {
        let b = kasnak_geom::polygon::bounds(polys);
        let (x0, y0) = if design_grid { (0.0, 0.0) } else { (b.min.x, b.min.y) };
        let i0 = ((b.min.x - x0) / c).floor() as i64;
        let j0 = ((b.min.y - y0) / c).floor() as i64;
        let nx = ((b.max.x - x0) / c).floor() as i64 - i0 + 1;
        let ny = ((b.max.y - y0) / c).floor() as i64 - j0 + 1;
        if nx <= 0 || ny <= 0 || (nx as usize).saturating_mul(ny as usize) > MAX_CELLS {
            return Err(Error::Invalid("cross-stitch would need too many stitches".into()));
        }
        // Inside fraction of every cell, from SUBROWS scan lines per cell row.
        let s = c / SUBROWS as f64;
        let q = y0 / s + 0.5;
        let phase = q - q.floor();
        let mut frac = vec![0.0f64; (nx * ny) as usize];
        for row in scan_rows(polys, s, phase) {
            let k = row.index - q.floor() as i64; // sub-row index relative to y0
            let j = k.div_euclid(SUBROWS) - j0;
            if j < 0 || j >= ny {
                continue;
            }
            for &(xa, xb) in &row.spans {
                let ia = ((xa - x0) / c).floor() as i64;
                let ib = ((xb - x0) / c).floor() as i64;
                for i in ia.max(i0)..=ib.min(i0 + nx - 1) {
                    let lo = xa.max(x0 + i as f64 * c);
                    let hi = xb.min(x0 + (i + 1) as f64 * c);
                    if hi > lo {
                        frac[(j * nx + (i - i0)) as usize] += (hi - lo) / (c * SUBROWS as f64);
                    }
                }
            }
        }
        let sel: Vec<bool> =
            frac.iter().map(|&f| if coverage <= 1e-6 { f > 1e-9 } else { f >= coverage - 1e-9 }).collect();
        let count = sel.iter().filter(|&&s| s).count();
        Ok(Field { x0, y0, c, i0, j0, nx, ny, sel, count })
    }

    fn selected(&self, i: i64, j: i64) -> bool {
        let (a, b) = (i - self.i0, j - self.j0);
        a >= 0 && b >= 0 && a < self.nx && b < self.ny && self.sel[(b * self.nx + a) as usize]
    }

    fn pt(&self, k: Corner) -> Point {
        Point::new(self.x0 + k.0 as f64 * self.c, self.y0 + k.1 as f64 * self.c)
    }

    fn centre(&self, i: i64, j: i64) -> Point {
        Point::new(self.x0 + (i as f64 + 0.5) * self.c, self.y0 + (j as f64 + 0.5) * self.c)
    }

    /// Index of cell `(i, j)` in `sel` (None outside the grid).
    fn cell_index(&self, i: i64, j: i64) -> Option<usize> {
        let (a, b) = (i - self.i0, j - self.j0);
        (a >= 0 && b >= 0 && a < self.nx && b < self.ny).then(|| (b * self.nx + a) as usize)
    }

    /// Point of a node in doubled coordinates (even = corner, odd = cell centre).
    fn node_pt(&self, n: Corner) -> Point {
        Point::new(self.x0 + n.0 as f64 * self.c / 2.0, self.y0 + n.1 as f64 * self.c / 2.0)
    }

    /// Hidden travel from corner `from` to the nearest corner in `targets`: a shortest path
    /// along leg positions that later stitches cover. Half arms (corner → centre) may be used in
    /// cells whose top leg is not sewn yet (`top_done`); a finished cell may only be crossed
    /// along its whole top leg (no needle in its centre). Returns the path's points (without
    /// `from`, ending at the target) and the target corner.
    fn hidden_route(
        &self,
        from: Corner,
        targets: &HashMap<Corner, Vec<(usize, bool)>>,
        top_done: &[bool],
    ) -> Option<(Vec<Point>, Corner)> {
        let start = (2 * from.0, 2 * from.1);
        let mut dist: HashMap<Corner, (u32, Corner)> = HashMap::new();
        let mut heap = BinaryHeap::new();
        dist.insert(start, (0, start));
        heap.push(Reverse((0u32, start)));
        let mut explored = 0usize;
        while let Some(Reverse((d, n))) = heap.pop() {
            if dist.get(&n).is_some_and(|x| x.0 < d) {
                continue;
            }
            explored += 1;
            if explored > MAX_ROUTE_NODES {
                return None;
            }
            let corner = n.0 % 2 == 0;
            if corner && n != start {
                let k = (n.0 / 2, n.1 / 2);
                if targets.get(&k).is_some_and(|v| !v.is_empty()) {
                    let mut path = vec![n];
                    let mut x = n;
                    while dist[&x].1 != x {
                        x = dist[&x].1;
                        if x != start {
                            path.push(x);
                        }
                    }
                    path.reverse();
                    return Some((path.into_iter().map(|q| self.node_pt(q)).collect(), k));
                }
            }
            let mut relax = |m: Corner, w: u32, heap: &mut BinaryHeap<Reverse<(u32, Corner)>>| {
                let nd = d + w;
                if dist.get(&m).is_none_or(|x| nd < x.0) {
                    dist.insert(m, (nd, n));
                    heap.push(Reverse((nd, m)));
                }
            };
            for (dx, dy) in [(1, 1), (1, -1), (-1, 1), (-1, -1)] {
                let m = (n.0 + dx, n.1 + dy);
                if corner {
                    // m is the centre of cell ((m.0 - 1) / 2, (m.1 - 1) / 2).
                    let (i, j) = ((m.0 - 1).div_euclid(2), (m.1 - 1).div_euclid(2));
                    let Some(ci) = self.cell_index(i, j).filter(|&ci| self.sel[ci]) else { continue };
                    if !top_done[ci] {
                        relax(m, 1, &mut heap);
                    } else if dx == dy {
                        relax((n.0 + 2 * dx, n.1 + 2 * dy), 2, &mut heap);
                    }
                } else {
                    relax(m, 1, &mut heap); // centre → one of its corners
                }
            }
            if corner {
                // Last resort: along the outer edge of the field.
                let k = (n.0 / 2, n.1 / 2);
                for e in [(k.0 + 1, k.1), (k.0 - 1, k.1), (k.0, k.1 + 1), (k.0, k.1 - 1)] {
                    if self.boundary_edge(k, e) {
                        relax((2 * e.0, 2 * e.1), EDGE_WEIGHT, &mut heap);
                    }
                }
            }
        }
        None
    }

    /// Is the grid edge between two neighbouring corners on the outer edge of the field
    /// (exactly one of the two cells beside it has a cross)?
    fn boundary_edge(&self, a: Corner, b: Corner) -> bool {
        let (i, j) = (a.0.min(b.0), a.1.min(b.1));
        let (s1, s2) = if a.1 == b.1 {
            (self.selected(i, j - 1), self.selected(i, j)) // horizontal: cells above / below
        } else {
            (self.selected(i - 1, j), self.selected(i, j)) // vertical: cells left / right
        };
        s1 != s2
    }

    /// Mark the cells of a line / run as having their top leg sewn.
    fn mark_done(&self, cells: impl Iterator<Item = (i64, i64)>, top_done: &mut [bool]) {
        for (i, j) in cells {
            if let Some(ci) = self.cell_index(i, j) {
                top_done[ci] = true;
            }
        }
    }

    /// Choose the next piece to sew: by hidden travel from the current corner, or (no route,
    /// or no position yet) the end nearest to `near` reached by a jump.
    fn next_piece(
        &self,
        cur: Option<Corner>,
        near: Option<Point>,
        ends: &HashMap<Corner, Vec<(usize, bool)>>,
        grid: &PointGrid<(u32, bool)>,
        top_done: &[bool],
    ) -> Option<(usize, bool, Option<Vec<Point>>)> {
        if let Some(a) = cur {
            if let Some(&(k, rev)) = ends.get(&a).and_then(|v| v.first()) {
                return Some((k, rev, Some(Vec::new())));
            }
            if let Some((route, b)) = self.hidden_route(a, ends, top_done) {
                let &(k, rev) = ends.get(&b)?.first()?;
                return Some((k, rev, Some(route)));
            }
        }
        let p = near.or_else(|| cur.map(|a| self.pt(a)))?;
        grid.nearest_k(p, 1, |_| true).first().map(|x| (x.2.0 as usize, x.2.1, None))
    }

    /// Sew pieces (each a corner sequence that can be sewn forwards or backwards — or, for
    /// runs, a start corner), linking them by hidden travel or jumps.
    #[allow(clippy::too_many_arguments)]
    fn sew_pieces(
        &self,
        starts: &[[Corner; 2]],
        first: Option<(usize, bool)>,
        plan: &mut Plan,
        cur: &mut Option<Corner>,
        near: Option<Point>,
        top_done: &mut [bool],
        mut emit: impl FnMut(usize, bool, &mut Vec<Point>, &mut [bool]) -> Corner,
    ) {
        let mut ends: HashMap<Corner, Vec<(usize, bool)>> = HashMap::new();
        let mut items = Vec::with_capacity(starts.len() * 2);
        for (k, s) in starts.iter().enumerate() {
            for (rev, &c) in [false, true].into_iter().zip(s.iter()) {
                ends.entry(c).or_default().push((k, rev));
                items.push((self.pt(c), (k as u32, rev)));
            }
        }
        let mut grid = PointGrid::new(items);
        let mut near = near;
        for step in 0..starts.len() {
            let pick = match (step, first) {
                (0, Some((k, rev))) => Some((k, rev, None)),
                _ => self.next_piece(*cur, near, &ends, &grid, top_done),
            };
            let Some((k, rev, route)) = pick else { break };
            for (r, &c) in [false, true].into_iter().zip(starts[k].iter()) {
                if let Some(v) = ends.get_mut(&c) {
                    v.retain(|&x| x != (k, r));
                }
                grid.remove(self.pt(c), (k as u32, r));
            }
            let s = starts[k][usize::from(rev)];
            let mut pts: Vec<Point> = match &route {
                Some(r) => r.clone(),
                None => vec![self.pt(s)],
            };
            let end = emit(k, rev, &mut pts, top_done);
            let link = match (route.is_some(), plan.end()) {
                (true, _) => Link::Stitch,
                (false, Some(e)) if e.dist(pts[0]) <= DIRECT_GAP => Link::Stitch,
                _ => Link::Jump,
            };
            plan.push(link, pts);
            *cur = Some(end);
            near = None;
        }
    }

    /// Islands of the field: cells touching at least at a corner belong together (hidden
    /// travel can pass a shared corner). Returns the island of every cell (`u32::MAX` = none)
    /// and the number of islands.
    fn islands(&self) -> (Vec<u32>, usize) {
        let mut id = vec![u32::MAX; self.sel.len()];
        let mut n = 0u32;
        for start in 0..self.sel.len() {
            if !self.sel[start] || id[start] != u32::MAX {
                continue;
            }
            let mut stack = vec![start];
            id[start] = n;
            while let Some(k) = stack.pop() {
                let (i, j) = (k as i64 % self.nx + self.i0, k as i64 / self.nx + self.j0);
                for (di, dj) in [(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)] {
                    if let Some(m) = self.cell_index(i + di, j + dj)
                        && self.sel[m]
                        && id[m] == u32::MAX
                    {
                        id[m] = n;
                        stack.push(m);
                    }
                }
            }
            n += 1;
        }
        (id, n as usize)
    }

    /// Single legs, island by island: the "/" layer, then the "\" layer, each as diagonal
    /// lines.
    fn diagonals(&self, start: Option<Point>) -> Plan {
        let mut plan = Plan::new();
        let mut cur: Option<Corner> = None;
        let mut top_done = vec![false; self.sel.len()];
        let (island, count) = self.islands();
        let mut left = vec![true; count];
        for _ in 0..count {
            // Next island: the one with a cell nearest to the needle (or the entry).
            let here = cur.map(|c| self.pt(c)).or(start);
            let mut best: Option<(f64, u32)> = None;
            for (k, &isl) in island.iter().enumerate() {
                if isl == u32::MAX || !left[isl as usize] {
                    continue;
                }
                let (i, j) = (k as i64 % self.nx + self.i0, k as i64 / self.nx + self.j0);
                let d = here.map_or((j * self.nx + i) as f64, |p| p.dist(self.centre(i, j)));
                if best.is_none_or(|b| d < b.0) {
                    best = Some((d, isl));
                }
            }
            let Some((_, isl)) = best else { break };
            left[isl as usize] = false;
            let keep = |i: i64, j: i64| self.cell_index(i, j).is_some_and(|k| island[k] == isl);
            let near = cur.map(|c| self.pt(c)).or(start);
            self.island_layers(&keep, near, &mut plan, &mut cur, &mut top_done);
        }
        plan
    }

    /// Both layers of one island.
    fn island_layers(
        &self,
        keep: &dyn Fn(i64, i64) -> bool,
        near: Option<Point>,
        plan: &mut Plan,
        cur: &mut Option<Corner>,
        top_done: &mut [bool],
    ) {
        for top in [false, true] {
            let lines = self.diagonal_lines(top, keep);
            if lines.is_empty() {
                continue;
            }
            let corners: Vec<Vec<Corner>> = lines.iter().map(|l| Self::line_corners(l, top)).collect();
            let starts: Vec<[Corner; 2]> = corners.iter().map(|c| [c[0], c[c.len() - 1]]).collect();
            // The bottom layer starts at an extreme diagonal (the one nearest to the needle),
            // so its sweep never has to come back for the other side.
            let first = if top {
                None
            } else {
                let last = lines.len() - 1;
                let cand = [(0, false), (0, true), (last, false), (last, true)];
                cand.into_iter().min_by(|a, b| {
                    let d = |x: &(usize, bool)| {
                        near.map_or(0.0, |p| p.dist(self.pt(starts[x.0][usize::from(x.1)])))
                    };
                    d(a).total_cmp(&d(b))
                })
            };
            self.sew_pieces(&starts, first, plan, cur, near, top_done, |k, rev, pts, done| {
                let c = &corners[k];
                let seq: Vec<Corner> = if rev { c.iter().rev().copied().collect() } else { c.clone() };
                pts.extend(seq[1..].iter().map(|&q| self.pt(q)));
                if top {
                    self.mark_done(lines[k].iter().copied(), done);
                }
                seq[seq.len() - 1]
            });
        }
    }

    /// Maximal runs of selected cells along the diagonals: "/" lines (`top` = false) run
    /// through cells with constant `i + j` from bottom-left to top-right, "\" lines through
    /// constant `i - j`. Each line is its list of cells in order (`i` increasing).
    fn diagonal_lines(&self, top: bool, keep: &dyn Fn(i64, i64) -> bool) -> Vec<Vec<(i64, i64)>> {
        let mut lines = Vec::new();
        let (i1, j1) = (self.i0 + self.nx - 1, self.j0 + self.ny - 1);
        let (dmin, dmax) = if top { (self.i0 - j1, i1 - self.j0) } else { (self.i0 + self.j0, i1 + j1) };
        for d in dmin..=dmax {
            let mut run: Vec<(i64, i64)> = Vec::new();
            for i in self.i0..=i1 {
                let j = if top { i - d } else { d - i };
                if j < self.j0 || j > j1 {
                    continue;
                }
                if self.selected(i, j) && keep(i, j) {
                    run.push((i, j));
                } else if !run.is_empty() {
                    lines.push(std::mem::take(&mut run));
                }
            }
            if !run.is_empty() {
                lines.push(run);
            }
        }
        lines
    }

    /// Corners of a diagonal line from its first to its last cell.
    fn line_corners(line: &[(i64, i64)], top: bool) -> Vec<Corner> {
        let mut v = Vec::with_capacity(line.len() + 1);
        for (k, &(i, j)) in line.iter().enumerate() {
            if top {
                if k == 0 {
                    v.push((i, j)); // TL
                }
                v.push((i + 1, j + 1)); // BR
            } else {
                if k == 0 {
                    v.push((i, j + 1)); // BL
                }
                v.push((i + 1, j)); // TR
            }
        }
        v
    }

    /// Double legs, row by row: each run of neighbouring cells is sewn out and back from one
    /// of its end corners (top-left of the first cell or bottom-right of the last) and ends
    /// where it started.
    fn rows(&self, start: Option<Point>) -> Plan {
        // Runs: (row, first column, last column).
        let mut runs: Vec<(i64, i64, i64)> = Vec::new();
        for j in self.j0..self.j0 + self.ny {
            let mut a: Option<i64> = None;
            for i in self.i0..=self.i0 + self.nx {
                let s = i < self.i0 + self.nx && self.selected(i, j);
                match (s, a) {
                    (true, None) => a = Some(i),
                    (false, Some(first)) => {
                        runs.push((j, first, i - 1));
                        a = None;
                    }
                    _ => {}
                }
            }
        }
        let mut plan = Plan::new();
        if runs.is_empty() {
            return plan;
        }
        let starts: Vec<[Corner; 2]> = runs.iter().map(|r| [(r.1, r.0), (r.2 + 1, r.0 + 1)]).collect();
        let first = match start {
            None => Some((0, false)),
            Some(_) => None,
        };
        let mut cur = None;
        let mut top_done = vec![false; self.sel.len()];
        self.sew_pieces(&starts, first, &mut plan, &mut cur, start, &mut top_done, |k, br, pts, done| {
            self.run_points(runs[k], br, pts);
            let (j, a, b) = runs[k];
            self.mark_done((a..=b).map(|i| (i, j)), done);
            starts[k][usize::from(br)]
        });
        plan
    }

    /// Needle points of one double-leg run after its start corner (see the module docs).
    fn run_points(&self, (j, a, b): (i64, i64, i64), from_br: bool, out: &mut Vec<Point>) {
        let tl = |i: i64| self.pt((i, j));
        let tr = |i: i64| self.pt((i + 1, j));
        let bl = |i: i64| self.pt((i, j + 1));
        let br = |i: i64| self.pt((i + 1, j + 1));
        let c = |i: i64| self.centre(i, j);
        if !from_br {
            for i in a..=b {
                out.extend([c(i), bl(i), tr(i)]);
            }
            for i in (a..=b).rev() {
                out.extend([c(i), br(i), tl(i)]);
            }
        } else {
            for i in (a..=b).rev() {
                out.extend([c(i), tr(i), bl(i)]);
            }
            for i in a..=b {
                out.extend([c(i), tl(i), br(i)]);
            }
        }
    }
}
