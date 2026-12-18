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
//!
//! Wave K2 (D-45): [`FillFx`] adds random row offsets, rough row ends and gradient density;
//! two or more angle lines fill the shape in the straightened coordinates of their direction
//! field (`common::Warp`, curved rows).

use kasnak_core::fmath::KMath as _;
use crate::common::{
    CORNER_DEG, Env, Link, Linker, MAX_POINTS, ObjFx, Plan, Profile, ROUGH_MAX_FRACTION, Rough, Warp,
    line_angle, mean_line_angle, num, unit,
};
use crate::fill_k5::FillK5;
use crate::shape::{Geo, Line, open_lines, polygons_of};
use crate::underlay;
use kasnak_core::{Error, FillParams, Point, Result, Underlay};
use kasnak_geom::polygon::{all_rings, rotate_polygons};
use kasnak_geom::{
    ArcPolyline, Frame, JoinStyle, PointGrid, Polygon, ScanRow, SegmentIndex, offset_valid, resample,
    scan_rows,
};

/// Travel on top of sewn stitches longer than this (mm) is replaced by a jump (PLAN §6.4:
/// no visible travel on top; about the length of the row ends a travel has to pass).
pub(crate) const MAX_VISIBLE: f64 = 1.0;
/// Weight of visible travel in route scores.
pub(crate) const VISIBLE_WEIGHT: f64 = 4.0;
/// Number of nearest candidate entries evaluated with full routing.
const ROUTE_CANDIDATES: usize = 8;
/// Next-cell entries evaluated by the one-step lookahead.
const LOOKAHEAD: usize = 3;
/// Weight of the lookahead cost.
const LOOKAHEAD_WEIGHT: f64 = 0.7;
/// Cell counts up to this are ordered by a beam search instead of greedily.
pub(crate) const BEAM_MAX_CELLS: usize = 24;
/// Beam width and candidates per state of that search.
pub(crate) const BEAM_WIDTH: usize = 32;
const BEAM_CANDIDATES: usize = 8;
/// Base cost of a jump in route scores (mm-equivalent): a jump usually means a trim with
/// tie-off / tie-in locks, worth several seconds of sewing (≈ 60 mm of travel).
pub(crate) const JUMP_COST: f64 = 60.0;

/// Fill parameters resolved for one fill pass (top or underlay).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct FillSpec {
    /// Row direction (radians).
    pub angle: f64,
    /// Distance between adjacent rows (half the `FillParams::spacing`, PLAN D-33).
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
    /// Defaults v5 (wave Z, D-66): travel reaches the inset outline only inside the shape
    /// ([`Router::strict_joins`]), and a top fill ends next to its exit ([`split_for_exit`]).
    pub v5: bool,
    /// Direction (radians) of the straight rows sewn later over this layer (underlay under a
    /// tatami top): its hidden travel crosses them ([`cross_rows`]).
    pub cover: Option<f64>,
    /// Defaults v7 (D-103): avoid seams between cells ([`RouteSpec::seams`]); top fills only.
    pub seams: bool,
}

impl FillSpec {
    /// Top-fill spec from the object parameters, fabric and machine.
    pub fn top(p: &FillParams, env: &Env) -> FillSpec {
        FillSpec {
            angle: num(p.angle_deg, -1e6, 1e6, 45.0).to_radians(),
            // D-33: `spacing` is between rows sewn in the same direction; adjacent rows are
            // half of it.
            spacing: (num(p.spacing, 0.1, 20.0, 0.4) * env.spacing_factor / 2.0).max(0.05),
            length: env.stitch_len(p.stitch_length, 3.5),
            stagger: (p.stagger as u32).clamp(1, 16),
            pull_comp: num(p.pull_comp, -1.0, 5.0, 0.2) + env.pull_add,
            min_segment: num(p.min_segment, 0.0, 10.0, 0.5),
            travel_inset: num(p.travel_inset, 0.0, 10.0, 0.4),
            min_stitch: env.min_stitch,
            travel_len: env.travel_len(),
            hidden: false,
            v5: env.version >= 5,
            cover: None,
            seams: env.version >= SEAM_VERSION,
        }
    }
}

/// Wave-K2 effects of a tatami top fill (D-45). [`FillFx::NONE`] is the legacy fill.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct FillFx {
    /// FS-02: random row offset, 0..1 of a stitch length.
    pub random_offset: f64,
    /// DE-01: rough row ends (side A = row ends on the left looking along the rows).
    pub rough: Option<Rough>,
    /// FS-17: spacing factor from the first row (0) to the last (1).
    pub profile: Option<Profile>,
    pub seed: u64,
    /// FS-07…FS-09 (D-60): needle lines (in the coordinates of the polygons being filled);
    /// needle points align along them. `None` = the regular grid.
    pub needles: Option<std::rc::Rc<Vec<Vec<Point>>>>,
}

impl FillFx {
    pub const NONE: FillFx =
        FillFx { random_offset: 0.0, rough: None, profile: None, seed: 0, needles: None };

    pub fn of(p: &FillParams, seed: u64) -> FillFx {
        FillFx {
            random_offset: num(p.random_offset, 0.0, 1.0, 0.0),
            rough: Rough::new(p.rough_edge.as_ref(), seed),
            profile: Profile::new(p.density_profile.as_ref()),
            seed,
            needles: None,
        }
    }
}

/// Row positions of a gradient density (FS-17): adjacent rows `spacing × factor` apart,
/// the factor running from the first row (`y0`) to the last (`y1`).
fn profile_rows(y0: f64, y1: f64, spacing: f64, profile: &Profile) -> Vec<f64> {
    let h = y1 - y0;
    if h.is_nan() || h <= 0.0 || spacing.is_nan() || spacing <= 0.0 {
        return Vec::new();
    }
    // Integrate 1 / local spacing on a fine grid, then place rows at u = k + ½.
    let samples = ((h / (spacing * 0.25)).ceil() as usize).clamp(16, 2_000_000);
    let du_dy = |y: f64| 1.0 / (spacing * profile.at((y - y0) / h));
    let mut ys = Vec::new();
    let (mut u, mut target) = (0.0, 0.5);
    let dy = h / samples as f64;
    for i in 0..samples {
        let ya = y0 + i as f64 * dy;
        let g = du_dy(ya + 0.5 * dy);
        let next = u + g * dy;
        while target < next && ys.len() < 4_000_000 {
            ys.push(ya + (target - u) / g);
            target += 1.0;
        }
        u = next;
    }
    ys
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

/// A cell end must be at least this much nearer the exit than every cell's first and last row
/// for [`split_for_exit`] to split (mm).
const EXIT_SPLIT_GAIN: f64 = 1.5;

/// Defaults v5 (wave Z, D-66): a fill with an exit (the next object's start) ends where its
/// routing ends, and the travel from there to the exit was sewn on top of finished rows. When a
/// row inside a cell ends much nearer the exit than any cell's first or last row, that cell is
/// split there: the halves meet at the exit, so one of them can end next to it, and the move
/// between the halves runs under rows sewn afterwards (the router prefers hidden travel).
fn split_for_exit(cells: &mut Vec<Cell>, x: Point) {
    let end_dist = |s: &RowSpan| Point::new(s.x0, s.y).dist(x).min(Point::new(s.x1, s.y).dist(x));
    let ends = cells
        .iter()
        .flat_map(|c| [c.spans.first(), c.spans.last()])
        .flatten()
        .map(end_dist)
        .fold(f64::INFINITY, f64::min);
    // (distance, cell, split after row k): the halves end at rows k and k + 1.
    let mut best: Option<(f64, usize, usize)> = None;
    for (ci, c) in cells.iter().enumerate() {
        for k in 0..c.spans.len().saturating_sub(1) {
            let d = end_dist(&c.spans[k]).min(end_dist(&c.spans[k + 1]));
            if best.is_none_or(|b| d < b.0) {
                best = Some((d, ci, k));
            }
        }
    }
    if let Some((d, ci, k)) = best
        && d + EXIT_SPLIT_GAIN < ends
    {
        let tail = cells[ci].spans.split_off(k + 1);
        cells.push(Cell { spans: tail });
    }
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

/// Needle points of one row (local), from one end to the other, with an optional random
/// row offset (FS-02): the stagger offset plus `random_offset × (u − ½) × length`, `u`
/// seeded per row. With `needles` (D-60, local frame) needle points are also placed where
/// the needle lines cross the row (`fill_k5::needle_xs`).
fn row_points_fx(
    span: &RowSpan,
    l2r: bool,
    spec: &FillSpec,
    fx: &FillFx,
    needles: Option<&SegmentIndex>,
    out: &mut Vec<Point>,
) {
    let xs = span.x0 - span.c0;
    let xe = span.x1 + span.c1;
    let len = spec.length.max(0.1);
    let st = spec.stagger.max(1) as i64;
    let mut off = span.k.rem_euclid(st) as f64 / st as f64 * len;
    if fx.random_offset > 0.0 {
        off += fx.random_offset * (unit(fx.seed, 0x7261_6e64, span.k as u64) - 0.5) * len;
    }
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
    if let Some(idx) = needles {
        let forced = crate::fill_k5::needle_xs(idx, span.y, xs, xe, gap);
        if !forced.is_empty() {
            grid = crate::fill_k5::merge_needles(&grid, &forced, gap);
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
pub(crate) fn cell_points(
    cell: &Cell,
    rev: bool,
    left: bool,
    spec: &FillSpec,
    fx: &FillFx,
    needles: Option<&SegmentIndex>,
) -> Vec<Point> {
    let mut out = Vec::new();
    let m = cell.spans.len();
    for i in 0..m {
        let span = if rev { &cell.spans[m - 1 - i] } else { &cell.spans[i] };
        let l2r = if i % 2 == 0 { left } else { !left };
        row_points_fx(span, l2r, spec, fx, needles, &mut out);
    }
    out
}

/// Which cell covers a local point (rows indexed by k).
struct Coverage {
    k0: i64,
    spacing: f64,
    rows: Vec<Vec<(f64, f64, usize)>>,
    /// Row positions when the rows are not on the uniform grid (gradient density): sorted
    /// `(y, k)`.
    ys: Option<Vec<(f64, i64)>>,
    /// Rows searched on each side when the nearest row does not cover a point
    /// ([`RouteExtras::rows_around`]).
    around: i64,
    /// `(scale, from)`: at least `scale / x` rows on each side where `x ≥ from`
    /// ([`RouteExtras::rows_around_x`]).
    around_x: (f64, f64),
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
        for row in &mut rows {
            row.sort_by(|a, b| a.0.total_cmp(&b.0));
        }
        let uniform = cells.iter().flat_map(|c| c.spans.iter()).all(|s| {
            let y = (s.k as f64 + 0.5) * spacing;
            (s.y - y).abs() <= 1e-6 * (1.0 + y.abs())
        });
        let ys = (!uniform).then(|| {
            let mut v: Vec<(f64, i64)> =
                cells.iter().flat_map(|c| c.spans.iter().map(|s| (s.y, s.k))).collect();
            v.sort_by(|a, b| a.0.total_cmp(&b.0));
            v.dedup_by(|a, b| a.1 == b.1);
            v
        });
        Coverage { k0, spacing, rows, ys, around: 0, around_x: (0.0, 0.0) }
    }

    /// Row index nearest to `y`.
    fn row_of(&self, y: f64) -> i64 {
        match &self.ys {
            None => (y / self.spacing - 0.5).round() as i64,
            Some(v) => {
                let i = v.partition_point(|r| r.0 < y);
                let below = i.checked_sub(1).and_then(|j| v.get(j));
                match (below, v.get(i)) {
                    (Some(a), Some(b)) => {
                        if y - a.0 <= b.0 - y {
                            a.1
                        } else {
                            b.1
                        }
                    }
                    (Some(a), None) => a.1,
                    (None, Some(b)) => b.1,
                    (None, None) => 0,
                }
            }
        }
    }

    fn cell_at(&self, p: Point) -> Option<usize> {
        let k = self.row_of(p.y);
        let found = self.cell_in_row(k, p);
        let (scale, from) = self.around_x;
        let around = if scale > 0.0 && p.x >= from {
            self.around.max((scale / p.x.max(0.1)).ceil().min(512.0) as i64)
        } else {
            self.around
        };
        if found.is_some() || around == 0 {
            return found;
        }
        (1..=around).find_map(|d| self.cell_in_row(k - d, p).or_else(|| self.cell_in_row(k + d, p)))
    }

    fn cell_in_row(&self, k: i64, p: Point) -> Option<usize> {
        let row = self.rows.get(usize::try_from(k - self.k0).ok()?)?;
        // Spans are sorted and disjoint: binary search for the last span starting before p.
        let i = row.partition_point(|(a, _, _)| *a - 0.05 <= p.x);
        row[..i].last().filter(|(_, b, _)| p.x <= b + 0.05).map(|r| r.2)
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

    /// The samples of [`Self::visible_len`] along `path` as runs `(step, cell, count)`, so
    /// the visible length for any sewn state is summed without new lookups (same samples,
    /// same order of additions).
    fn profile(&self, from: Point, path: &[Point]) -> Vec<(f64, Option<usize>, u32)> {
        let mut runs: Vec<(f64, Option<usize>, u32)> = Vec::new();
        let mut a = from;
        for &b in path {
            let d = a.dist(b);
            let n = (d / 0.5).ceil().max(1.0) as usize;
            let step = d / n as f64;
            for k in 0..n {
                let q = a.lerp(b, (k as f64 + 0.5) / n as f64);
                let cell = self.cell_at(q);
                match runs.last_mut() {
                    Some(r) if r.0.to_bits() == step.to_bits() && r.1 == cell => r.2 += 1,
                    _ => runs.push((step, cell, 1)),
                }
            }
            a = b;
        }
        runs
    }

    /// [`Self::visible_len`] from a [`Self::profile`].
    fn visible_from(runs: &[(f64, Option<usize>, u32)], sewn: &[bool]) -> f64 {
        let mut vis = 0.0;
        for &(step, cell, count) in runs {
            if !cell.is_some_and(|c| !sewn[c]) {
                for _ in 0..count {
                    vis += step;
                }
            }
        }
        vis
    }
}

/// Candidate travel routes between two points with their lengths and coverage profiles.
type RouteProfiles = std::rc::Rc<Vec<(Vec<Point>, f64, Vec<(f64, Option<usize>, u32)>)>>;
/// Route candidates already evaluated in one routing pass, keyed by the end points' bits.
type RouteCache = std::cell::RefCell<std::collections::HashMap<[u64; 4], RouteProfiles>>;

/// Join tolerance of [`Router::strict_joins`] (mm): pull compensation and travel inset.
const JOIN_TOL: f64 = 0.5;

/// Travel routing inside the (local) shape.
pub(crate) struct Router {
    index: SegmentIndex,
    rings: Vec<ArcPolyline>,
    ring_indices: Vec<crate::nearest::NearestTree>,
    /// Allow routes that bridge between different rings (costly; disabled for huge inputs).
    pub(crate) bridges: bool,
    /// Crossings this close to a route's ends are ignored by the straight-route test (row ends
    /// lie up to the pull compensation outside the outline).
    pub(crate) end_tol: f64,
    ring_index: crate::nearest::NearestTree,
    seg_owner: Vec<(usize, usize)>,
    /// The outline rings themselves (fallback when the travel inset splits the shape).
    raw_rings: Vec<ArcPolyline>,
    /// Segment of `index` → (raw ring, segment in ring).
    raw_owner: Vec<(usize, usize)>,
    /// Defaults v5 (wave Z, D-66): a route along the inset outline must reach it, and leave
    /// it, inside the shape. A point in a part too thin for the inset can be nearest to the
    /// inset ring of another island (a neighbouring letter); the straight join to it then
    /// crossed bare cloth, up to 3 mm outside the shape (outline lettering, wave Z
    /// benchmark). Such routes fall back to walks along the outline itself, or a jump.
    pub(crate) strict_joins: bool,
}

impl Router {
    pub(crate) fn new(polys: &[Polygon], travel_inset: f64) -> Router {
        let mut travel = if travel_inset > 1e-6 {
            // Input polygons are valid (resolved by the overlay), so the fast path applies.
            offset_valid(polys, -travel_inset, JoinStyle::Bevel)
        } else {
            Vec::new()
        };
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
            ring_indices.push(crate::nearest::NearestTree::new(own));
        }
        Router {
            index: SegmentIndex::from_polygons(polys),
            bridges: true,
            end_tol: 1e-6,
            rings,
            ring_indices,
            ring_index: crate::nearest::NearestTree::new(segs),
            seg_owner: owner,
            raw_rings: all_rings(polys)
                .into_iter()
                .filter(|r| r.len() >= 2)
                .map(|r| ArcPolyline::new(r, true))
                .collect(),
            raw_owner: all_rings(polys)
                .into_iter()
                .filter(|r| r.len() >= 2)
                .enumerate()
                .flat_map(|(ri, r)| (0..r.len()).map(move |i| (ri, i)))
                .collect(),
            strict_joins: false,
        }
    }

    pub(crate) fn inside(&self, a: Point, b: Point) -> bool {
        !self.index.crosses(a, b, self.end_tol) && self.index.point_inside(a.lerp(b, 0.5))
    }

    /// The straight join a–b stays inside the shape or within [`JOIN_TOL`] of its outline
    /// (row ends lie up to the pull compensation outside), sampled every 0.2 mm.
    fn join_inside(&self, a: Point, b: Point) -> bool {
        let n = (a.dist(b) / 0.2).ceil().min(10_000.0) as usize;
        (1..n).all(|k| {
            let p = a.lerp(b, k as f64 / n as f64);
            self.index.point_inside(p) || self.index.nearest(p, JOIN_TOL).is_some()
        })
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
    /// (e.g. from the outline to a hole's boundary). Excludes `a`, ends at `b`. Routes longer
    /// than `max_len` are not built.
    fn bridge(
        &self,
        b: Point,
        from: (usize, f64),
        to: (usize, f64, Point),
        max_len: f64,
    ) -> Option<Vec<Point>> {
        let (ra, sa) = from;
        let (rb, sb, qb) = to;
        let ring_a = &self.rings[ra];
        let ring_b = &self.rings[rb];
        let (la, lb) = (ring_a.length(), ring_b.length());
        let ring_dist = |s0: f64, s1: f64, l: f64| {
            let d = (s1 - s0).rem_euclid(l);
            d.min(l - d)
        };
        // Only sample the part of ring A within reach.
        let reach = max_len.min(la / 2.0);
        let n = ((2.0 * reach / 2.0).ceil() as usize).clamp(4, 24);
        let mut cands: Vec<(f64, f64, Point, f64, Point)> = Vec::with_capacity(n + 1);
        for k in 0..=n {
            let s = sa - reach + 2.0 * reach * k as f64 / n as f64;
            let p = ring_a.point_at(s);
            let Some((q, d, seg)) = self.ring_indices[rb].nearest(p, max_len) else { continue };
            let sq = ring_b.cumulative()[seg] + ring_b.points()[seg].dist(q);
            let cost = ring_dist(sa, s, la) + d + ring_dist(sq, sb, lb);
            if cost <= max_len {
                cands.push((cost, s.rem_euclid(la), p, sq, q));
            }
        }
        cands.sort_by(|x, y| x.0.total_cmp(&y.0));
        let (_, s, p, sq, _) = cands.into_iter().take(6).find(|c| self.inside(c.2, c.4))?;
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

    /// Candidate travel paths from `a` to `b` (each excludes `a` and ends at `b`); routes
    /// longer than `max_len` are skipped (they could never beat a jump).
    pub(crate) fn candidates(&self, a: Point, b: Point, max_len: f64) -> Vec<Vec<Point>> {
        self.candidates_with(a, b, max_len, self.bridges)
    }

    /// [`Self::candidates`] with or without bridges between rings.
    pub(crate) fn candidates_with(&self, a: Point, b: Point, max_len: f64, bridges: bool) -> Vec<Vec<Point>> {
        let mut out = Vec::new();
        if a.dist(b) < 1e-9 {
            out.push(vec![b]);
            return out;
        }
        let straight = self.inside(a, b);
        if straight {
            out.push(vec![b]);
        }
        let (Some((ra, sa, qa)), Some((rb, sb, qb))) = (self.ring_proj(a), self.ring_proj(b)) else {
            return out;
        };
        let ends = a.dist(qa) + b.dist(qb);
        let joined = !self.strict_joins || (self.join_inside(a, qa) && self.join_inside(qb, b));
        if !joined {
            // The nearest inset ring is reached across bare cloth: no ring route.
        } else if ra == rb {
            let ring = &self.rings[ra];
            let l = ring.length();
            let fwd_len = (sb - sa).rem_euclid(l);
            for (forward, len) in [(true, fwd_len), (false, l - fwd_len)] {
                if len + ends > max_len {
                    continue;
                }
                let mut path = if forward {
                    ring.sub_path(sa, sb)
                } else {
                    let mut v = ring.sub_path(sb, sa);
                    v.reverse();
                    v
                };
                if path.first().is_some_and(|f| f.dist(qa) > 1e-6) {
                    path.insert(0, qa);
                }
                if path.last().is_some_and(|l| l.dist(qb) > 1e-6) {
                    path.push(qb);
                }
                path.push(b);
                out.push(path);
            }
        } else if !straight
            && bridges
            && let Some(mut path) = self.bridge(b, (ra, sa), (rb, sb, qb), max_len - ends)
        {
            if path.first().is_some_and(|f| f.dist(qa) > 1e-6) {
                path.insert(0, qa);
            }
            out.push(path);
        }
        if out.is_empty() {
            out = self.raw_walks(a, b, max_len);
        }
        out
    }

    /// Walks along the outline itself (both directions) when both points are nearest to
    /// the same outline ring; used when the inset travel rings offer no route.
    fn raw_walks(&self, a: Point, b: Point, max_len: f64) -> Vec<Vec<Point>> {
        let proj = |p: Point| -> Option<(usize, f64, Point)> {
            let (q, _, seg) = self.index.nearest(p, f64::INFINITY)?;
            let (r, i) = *self.raw_owner.get(seg)?;
            let ring = self.raw_rings.get(r)?;
            Some((r, ring.cumulative()[i] + ring.points()[i].dist(q), q))
        };
        let (Some((ra, sa, qa)), Some((rb, sb, qb))) = (proj(a), proj(b)) else { return Vec::new() };
        if ra != rb {
            return Vec::new();
        }
        let ring = &self.raw_rings[ra];
        let l = ring.length();
        let fwd = (sb - sa).rem_euclid(l);
        let mut out = Vec::new();
        for (forward, len) in [(true, fwd), (false, l - fwd)] {
            if len + a.dist(qa) + b.dist(qb) > max_len {
                continue;
            }
            let mut path = if forward {
                ring.sub_path(sa, sb)
            } else {
                let mut v = ring.sub_path(sb, sa);
                v.reverse();
                v
            };
            path.push(b);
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
        // A route longer than a jump's cost can never be chosen.
        let max_len = JUMP_COST + 3.0 * a.dist(b);
        for path in self.candidates(a, b, max_len) {
            let len = kasnak_geom::polyline::length(&path) + a.dist(path[0]);
            if best.as_ref().is_some_and(|bb| len >= bb.1) {
                continue; // cannot beat the best even without visible travel
            }
            let vis = if hidden { 0.0 } else { cov.visible_len(a, &path, sewn) };
            let cost = len + VISIBLE_WEIGHT * vis;
            if best.as_ref().is_none_or(|bb| cost < bb.1) {
                best = Some((path, cost, vis));
            }
        }
        best
    }

    /// [`Self::best`] with the candidates and their coverage profiles memoised in `cache`
    /// (the order search evaluates the same connections under many sewn states). Same
    /// result as `best`.
    fn best_cached(
        &self,
        a: Point,
        b: Point,
        cov: &Coverage,
        sewn: &[bool],
        hidden: bool,
        cache: &RouteCache,
    ) -> Option<(Vec<Point>, f64, f64)> {
        let key = [a.x.to_bits(), a.y.to_bits(), b.x.to_bits(), b.y.to_bits()];
        let found = cache.borrow().get(&key).cloned();
        let profiles = match found {
            Some(p) => p,
            None => {
                let max_len = JUMP_COST + 3.0 * a.dist(b);
                let list: Vec<_> = self
                    .candidates(a, b, max_len)
                    .into_iter()
                    .map(|path| {
                        let len = kasnak_geom::polyline::length(&path) + a.dist(path[0]);
                        let runs = if hidden { Vec::new() } else { cov.profile(a, &path) };
                        (path, len, runs)
                    })
                    .collect();
                let p = std::rc::Rc::new(list);
                cache.borrow_mut().insert(key, p.clone());
                p
            }
        };
        let mut best: Option<(usize, f64, f64)> = None;
        for (i, (_, len, runs)) in profiles.iter().enumerate() {
            let len = *len;
            if best.as_ref().is_some_and(|bb| len >= bb.1) {
                continue;
            }
            let vis = if hidden { 0.0 } else { Coverage::visible_from(runs, sewn) };
            let cost = len + VISIBLE_WEIGHT * vis;
            if best.as_ref().is_none_or(|bb| cost < bb.1) {
                best = Some((i, cost, vis));
            }
        }
        best.map(|(i, cost, vis)| (profiles[i].0.clone(), cost, vis))
    }
}

/// A routing decision: (cost, cell, reversed rows, start at the left end, travel route).
type Choice = (f64, usize, usize, Option<Vec<Point>>);

/// How far the segment a–b strays outside the shape (0 when it stays inside), sampled.
fn outside_depth(a: Point, b: Point, router: &Router) -> f64 {
    // Fast path (long satin stitches): no boundary crossing and an inside middle.
    if !router.index.crosses(a, b, 0.05) && router.index.point_inside(a.lerp(b, 0.5)) {
        return 0.0;
    }
    let n = ((a.dist(b) / 0.25).ceil() as usize).clamp(1, 400);
    let mut worst: f64 = 0.0;
    for k in 1..n {
        let q = a.lerp(b, k as f64 / n as f64);
        if !router.index.point_inside(q) {
            let d = router.index.nearest(q, f64::INFINITY).map_or(0.0, |x| x.1);
            worst = worst.max(d);
        }
    }
    worst
}

/// Row-to-row connections inside a cell are straight stitches between row ends; on a concave
/// boundary with wide row spacing (underlay) they cut outside the shape. Those are replaced
/// by a walk along the inset outline.
pub(crate) fn repair_connections(pts: &[Point], router: &Router, rs: &RouteSpec) -> Vec<Point> {
    let mut out: Vec<Point> = Vec::with_capacity(pts.len());
    for &p in pts {
        if let Some(&prev) = out.last()
            && (p.y - prev.y).abs() > 1e-9
            && prev.dist(p) > 1.0
            && outside_depth(prev, p, router) > rs.outside_tol
        {
            let best =
                router.candidates(prev, p, f64::INFINITY).into_iter().filter(|path| path.len() > 1).min_by(
                    |x, y| kasnak_geom::polyline::length(x).total_cmp(&kasnak_geom::polyline::length(y)),
                );
            if let Some(path) = best {
                let mut walk = travel_stitches(prev, &path, rs.travel_len);
                walk.pop(); // `p` itself is pushed below
                out.extend(walk);
            }
        }
        out.push(p);
    }
    out
}

/// Resample a travel path (from `a`) into stitches; excludes `a`.
pub(crate) fn travel_stitches(a: Point, path: &[Point], len: f64) -> Vec<Point> {
    let mut pts = Vec::with_capacity(path.len() + 1);
    pts.push(a);
    pts.extend_from_slice(path);
    let r = resample(&pts, false, len, CORNER_DEG);
    r.into_iter().skip(1).collect()
}

/// Tatami fill of polygons. Returns an empty plan when no row survives (shape thinner
/// than the row spacing); callers fall back to a run.
pub(crate) fn tatami(polys: &[Polygon], spec: &FillSpec, entry: Option<Point>, exit: Option<Point>) -> Plan {
    tatami_fx(polys, spec, entry, exit, &FillFx::NONE)
}

/// [`tatami`] with the wave-K2 effects (random row offset, rough row ends, gradient density).
pub(crate) fn tatami_fx(
    polys: &[Polygon],
    spec: &FillSpec,
    entry: Option<Point>,
    exit: Option<Point>,
    fx: &FillFx,
) -> Plan {
    let frame = Frame::new(spec.angle);
    let local = rotate_polygons(polys, -spec.angle);
    let rows = match &fx.profile {
        Some(profile) => {
            let b = kasnak_geom::polygon::bounds(&local);
            if b.is_empty() {
                Vec::new()
            } else {
                kasnak_geom::scan::scan_rows_at(
                    &local,
                    &profile_rows(b.min.y, b.max.y, spec.spacing, profile),
                )
            }
        }
        None => scan_rows(&local, spec.spacing, 0.5),
    };
    let mut cells = build_cells(&rows, spec.min_segment, spec.pull_comp);
    if cells.is_empty() {
        return Plan::new();
    }
    if spec.v5
        && !spec.hidden
        && let Some(x) = exit
    {
        split_for_exit(&mut cells, frame.to_local(x));
    }
    if let Some(r) = &fx.rough {
        // DE-01: shorten row ends inward (side A = left ends, B = right ends).
        for span in cells.iter_mut().flat_map(|c| c.spans.iter_mut()) {
            let cap = ROUGH_MAX_FRACTION * (span.x1 - span.x0);
            span.c0 -= r.depth(0, span.k).min(cap);
            span.c1 -= r.depth(1, span.k).min(cap);
        }
    }
    let needles = fx.needles.as_ref().map(|lines| crate::fill_k5::needle_index(lines, |p| frame.to_local(p)));
    let variants: Vec<Variants> = cells
        .iter()
        .map(|c| ORIENTS.map(|(rev, left)| cell_points(c, rev, left, spec, fx, needles.as_ref())))
        .collect();
    let rs = RouteSpec {
        spacing: spec.spacing,
        travel_inset: spec.travel_inset,
        travel_len: spec.travel_len,
        hidden: spec.hidden,
        outside_tol: spec.pull_comp.max(0.0) + 0.15,
        v5: spec.v5,
        cover: spec.cover.map(|c| c - spec.angle),
        seams: spec.seams && !spec.hidden,
    };
    let entry_l = entry.map(|p| frame.to_local(p));
    let exit_l = exit.map(|p| frame.to_local(p));
    route_cells(&local, &cells, &variants, &rs, entry_l, exit_l).map(|p| frame.to_world(p))
}

/// Routing parameters for [`route_cells`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct RouteSpec {
    /// Row spacing of the cells (for the coverage lookup).
    pub spacing: f64,
    pub travel_inset: f64,
    pub travel_len: f64,
    /// Travel is hidden under later layers (underlay): no visibility penalty or limit.
    pub hidden: bool,
    /// Connections inside a cell that leave the shape by more than this (mm) are rerouted
    /// along the inset outline (row ends lie up to the pull compensation outside).
    pub outside_tol: f64,
    /// Defaults v5 (wave Z, D-66): [`Router::strict_joins`], and the travel to the exit counts
    /// like any other travel (it is sewn only when hidden; the route prefers ending at the exit).
    pub v5: bool,
    /// Direction (radians, local frame) of straight rows sewn later over these cells: hidden
    /// travel crosses them ([`cross_rows`]).
    pub cover: Option<f64>,
    /// Defaults v7 (D-103): a cell sewn after a neighbour it shares a split line with starts at
    /// that line instead of ending there ([`SEAM_WEIGHT`]).
    pub seams: bool,
}

/// Cost (mm of travel) per mm of split line along which a cell would end beside rows already
/// sewn: its last row stays uncovered there and shows as a light seam along the rows. A seam
/// over 6 mm outweighs a trim (`JUMP_COST`); shorter lines hardly show.
const SEAM_WEIGHT: f64 = 10.0;
/// Defaults version from which top fills avoid such seams ([`RouteSpec::seams`]).
pub(crate) const SEAM_VERSION: u32 = 7;

/// For every cell, the cells across its first row (`[0]`, the row before it) and across its last
/// row (`[1]`, the row after it), with the length of the split line they share (local frame).
fn cell_sides(cells: &[Cell]) -> Vec<[Vec<(usize, f64)>; 2]> {
    let mut by_first: std::collections::HashMap<i64, Vec<usize>> = Default::default();
    for (i, c) in cells.iter().enumerate() {
        if let Some(s) = c.spans.first() {
            by_first.entry(s.k).or_default().push(i);
        }
    }
    let shared = |a: &RowSpan, b: &RowSpan| (a.x1.min(b.x1) - a.x0.max(b.x0)).max(0.0);
    let mut sides: Vec<[Vec<(usize, f64)>; 2]> = vec![Default::default(); cells.len()];
    for (i, c) in cells.iter().enumerate() {
        let Some(last) = c.spans.last() else { continue };
        for &j in by_first.get(&(last.k + 1)).into_iter().flatten() {
            let len = shared(last, &cells[j].spans[0]);
            if len > 0.0 {
                sides[i][1].push((j, len));
                sides[j][0].push((i, len));
            }
        }
    }
    sides
}

/// The needle points of a cell for each orientation of [`ORIENTS`] (local coordinates).
pub(crate) type Variants = [Vec<Point>; 4];

/// Cell orientations: (rows reversed, start at the left end).
pub(crate) const ORIENTS: [(bool, bool); 4] = [(false, true), (false, false), (true, true), (true, false)];

/// Options of [`route_cells_in`] (the defaults are [`route_cells`]).
#[derive(Clone, Copy, Default)]
pub(crate) struct RouteExtras {
    /// Rows searched on each side of the nearest one when deciding whether a travel point
    /// lies on unsewn rows (rows of different lengths side by side, e.g. radial spokes).
    pub rows_around: i64,
    /// Straight travel may end up to this far beyond the outline (row ends extended by the
    /// pull compensation); 0 = the strict test of [`route_cells`].
    pub end_tol: f64,
    /// Rows converging towards `x = 0` (radial spokes, `x` = distance from the centre):
    /// `(scale, from)`: where `x ≥ from`, at least `scale / x` rows are searched on each
    /// side. `(0, 0)` = off.
    pub rows_around_x: (f64, f64),
}

/// Sew cells (in the rotated local frame where rows are horizontal): greedy choice of the
/// next cell and orientation with a one-step lookahead, connected by hidden travel or jumps.
pub(crate) fn route_cells(
    local: &[Polygon],
    cells: &[Cell],
    variants: &[Variants],
    rs: &RouteSpec,
    entry: Option<Point>,
    exit: Option<Point>,
) -> Plan {
    route_cells_in(local, cells, variants, rs, entry, exit, &RouteExtras::default())
}

/// [`route_cells`] with options (a router built beforehand for `local` gives the same
/// results).
pub(crate) fn route_cells_in(
    local: &[Polygon],
    cells: &[Cell],
    variants: &[Variants],
    rs: &RouteSpec,
    entry: Option<Point>,
    exit: Option<Point>,
    ex: &RouteExtras,
) -> Plan {
    let n = cells.len().min(variants.len());
    let mut plan = Plan::new();
    if n == 0 {
        return plan;
    }
    let ends = |c: usize, v: usize| -> Option<(Point, Point)> {
        let pts = &variants[c][v];
        Some((*pts.first()?, *pts.last()?))
    };
    let mut cov = Coverage::new(&cells[..n], rs.spacing);
    cov.around = ex.rows_around.clamp(0, 64);
    cov.around_x = ex.rows_around_x;
    let mut router = Router::new(local, rs.travel_inset);
    router.strict_joins = rs.v5;
    // Work budget: many cells (e.g. self-intersecting scribbles) get a cheaper search so the
    // total effort stays near-linear: fewer candidates, shallower lookahead, no bridges.
    let (route_k, look_k) = if n > 1000 {
        (3, 1)
    } else if n > 300 {
        (4, 2)
    } else {
        (ROUTE_CANDIDATES, LOOKAHEAD)
    };
    router.bridges = n <= 200 && router.rings.len() <= 100;
    if ex.end_tol > 1e-6 {
        router.end_tol = ex.end_tol;
    }
    let clamp_inside = |p: Point| -> Point {
        if router.index.point_inside(p) {
            p
        } else {
            router.index.nearest(p, f64::INFINITY).map_or(p, |q| q.0)
        }
    };
    let entry_l = entry.map(clamp_inside);
    let exit_l = exit.map(clamp_inside);
    let reserved = match exit_l {
        Some(e) if n > 1 => (0..n).min_by(|&i, &j| {
            let d = |c: usize| {
                (0..4).filter_map(|v| ends(c, v)).map(|(_, x)| x.dist(e)).fold(f64::INFINITY, f64::min)
            };
            d(i).total_cmp(&d(j))
        }),
        _ => None,
    };
    let mut sewn = vec![false; n];
    let mut cur: Option<Point> = entry_l;
    if let Some(e) = entry_l {
        plan.push(Link::Jump, vec![e]);
    }
    // Spatial index of the entries of all unsewn cells (keeps the loop near-linear).
    let mut grid: PointGrid<(usize, usize)> = PointGrid::new(
        (0..n).flat_map(|c| (0..4).filter_map(move |v| ends(c, v).map(|e| (e.0, (c, v))))).collect(),
    );
    // Top-most cell first when there is no entry point.
    let first_cell = (0..n).filter(|&c| Some(c) != reserved || n == 1).min_by(|&a, &b| {
        let (sa, sb) = (&cells[a].spans[0], &cells[b].spans[0]);
        sa.k.cmp(&sb.k).then(sa.x0.total_cmp(&sb.x0))
    });
    // Cost of reaching `en` from `from`: a travel route, or a jump (penalised).
    let cache: RouteCache = Default::default();
    let route_cost = |from: Point, en: Point, sewn: &[bool]| -> (f64, Option<Vec<Point>>) {
        match router.best_cached(from, en, &cov, sewn, rs.hidden, &cache) {
            Some((path, cost, vis)) if vis <= MAX_VISIBLE => (cost, Some(path)),
            _ => (JUMP_COST + 3.0 * from.dist(en), None),
        }
    };
    // Cost of ending at `ex`: the travel to the exit. From v5 it is costed like any travel on
    // top of finished rows (a jump when more than MAX_VISIBLE of it would show).
    let all_sewn = vec![true; n];
    let exit_cost = |ex: Point| -> f64 {
        match exit_l {
            None => 0.0,
            Some(x) if !rs.v5 || ex.dist(x) <= 1.0 => ex.dist(x),
            Some(x) => route_cost(ex, x, &all_sewn).0,
        }
    };
    // Seam cost of sewing cell `c` in orientation `v` after the cells in `sewn`: it ends at its
    // first row when the rows are reversed, else at its last.
    let sides = if rs.seams { cell_sides(&cells[..n]) } else { Vec::new() };
    let seam = |c: usize, v: usize, sewn: &[bool]| -> f64 {
        let Some(side) = sides.get(c) else { return 0.0 };
        let end = if ORIENTS[v].0 { 0 } else { 1 };
        SEAM_WEIGHT * side[end].iter().filter(|(d, _)| sewn[*d]).map(|(_, len)| len).sum::<f64>()
    };
    // One-step lookahead: cheapest connection from `from` to one of the next cells
    // (`skip` is the candidate cell itself; `left` = unsewn cells after it).
    let lookahead =
        |grid: &PointGrid<(usize, usize)>, from: Point, sewn: &[bool], skip: usize, left: usize| -> f64 {
            if left == 0 {
                return 0.0;
            }
            let only_reserved = left == 1 && reserved.is_some_and(|r| !sewn[r] && r != skip);
            grid.nearest_k(from, look_k, |(c, _)| c != skip && (Some(c) != reserved || only_reserved))
                .into_iter()
                .map(|(_, en, _)| route_cost(from, en, sewn).0)
                .fold(f64::INFINITY, f64::min)
        };
    // Small cell counts: plan the whole order with a beam search (fewer jumps than greedy:
    // e.g. the arms of a star are chained so travel always runs under unsewn rows).
    let fast = FAST_ROUTING.with(|f| f.get());
    let planned: Option<Vec<(usize, usize)>> = (!fast && n > 1 && n <= BEAM_MAX_CELLS).then(|| {
        #[derive(Clone)]
        struct State {
            cost: f64,
            sewn: Vec<bool>,
            cur: Option<Point>,
            seq: Vec<(usize, usize)>,
        }
        let mut beam = vec![State { cost: 0.0, sewn: vec![false; n], cur: entry_l, seq: Vec::new() }];
        for step in 0..n {
            let last_step = step + 1 == n;
            let mut next: Vec<State> = Vec::new();
            for st in &beam {
                let mut cands: Vec<(f64, usize, usize)> = (0..n)
                    .filter(|&c| !st.sewn[c])
                    .flat_map(|c| (0..4).map(move |v| (c, v)))
                    .filter_map(|(c, v)| {
                        ends(c, v)
                            .map(|(en, _)| (st.cur.map_or(0.0, |p| p.dist(en)) + seam(c, v, &st.sewn), c, v))
                    })
                    .collect();
                if st.cur.is_some() {
                    cands.sort_by(|a, b| a.0.total_cmp(&b.0));
                    cands.truncate(BEAM_CANDIDATES);
                }
                for (_, c, v) in cands {
                    let Some((en, ex)) = ends(c, v) else { continue };
                    let mut cost = st.cost
                        + st.cur.map_or(0.0, |p| route_cost(p, en, &st.sewn).0)
                        + seam(c, v, &st.sewn);
                    if last_step {
                        cost += exit_cost(ex);
                    }
                    let mut ns = st.clone();
                    ns.cost = cost;
                    ns.sewn[c] = true;
                    ns.cur = Some(ex);
                    ns.seq.push((c, v));
                    next.push(ns);
                }
            }
            next.sort_by(|a, b| a.cost.total_cmp(&b.cost));
            // Keep the cheapest state per (sewn set, last cell / variant).
            let mut seen = std::collections::HashSet::new();
            next.retain(|s| {
                let mask: u64 =
                    s.sewn.iter().enumerate().filter(|(_, b)| **b).fold(0, |m, (i, _)| m | (1u64 << i));
                seen.insert((mask, s.seq.last().copied()))
            });
            // The first step keeps every start; later steps keep the best few.
            if step > 0 {
                next.truncate(BEAM_WIDTH);
            }
            beam = next;
        }
        beam.into_iter().next().map(|s| s.seq).unwrap_or_default()
    });
    let mut unsewn = n;
    for step in 0..n {
        let last_step = unsewn == 1;
        let candidates: Vec<(usize, usize)> = match (&planned, cur) {
            (Some(order), _) => match order.get(step) {
                Some(&cv) => vec![cv],
                None => break,
            },
            (None, None) => match first_cell {
                Some(c) => vec![(c, 0), (c, 1)],
                None => break,
            },
            (None, Some(p)) => {
                let k = if last_step && exit_l.is_some() { 4 } else { route_k };
                let mut near: Vec<(usize, usize)> = grid
                    .nearest_k(p, k, |(c, _)| Some(c) != reserved || last_step)
                    .into_iter()
                    .map(|(_, _, t)| t)
                    .collect();
                // A cell that would end on a seam is also tried the other way round.
                for i in 0..near.len() {
                    let (c, v) = near[i];
                    if seam(c, v, &sewn) > 0.0 {
                        for w in (0..4).filter(|&w| ORIENTS[w].0 != ORIENTS[v].0) {
                            if !near.contains(&(c, w)) {
                                near.push((c, w));
                            }
                        }
                    }
                }
                near
            }
        };
        let mut chosen: Option<Choice> = None;
        for (c, v) in candidates {
            let Some((en, ex)) = ends(c, v) else { continue };
            let (mut cost, route) = match cur {
                Some(p) => route_cost(p, en, &sewn),
                None => (0.0, None),
            };
            cost += seam(c, v, &sewn);
            if planned.is_none() {
                if last_step {
                    cost += exit_cost(ex);
                } else {
                    sewn[c] = true;
                    cost += LOOKAHEAD_WEIGHT * lookahead(&grid, ex, &sewn, c, unsewn - 1);
                    sewn[c] = false;
                }
            }
            if chosen.as_ref().is_none_or(|ch| cost < ch.0) {
                chosen = Some((cost, c, v, route));
            }
        }
        let Some((_, c, v, route)) = chosen else { break };
        let pts = repair_connections(&variants[c][v], &router, rs);
        match (cur, route) {
            (Some(p), Some(path)) => {
                let path = match rs.cover {
                    Some(c) => cross_rows(p, &path, c, &router, rs.travel_len),
                    None => path,
                };
                let mut all = travel_stitches(p, &path, rs.travel_len);
                if all.last().is_some_and(|l| pts.first().is_some_and(|f| l.dist(*f) < 1e-9)) {
                    all.pop();
                }
                all.extend(pts);
                plan.push(Link::Stitch, all);
            }
            _ => plan.push(Link::Jump, pts),
        }
        sewn[c] = true;
        unsewn -= 1;
        for w in 0..4 {
            if let Some((en, _)) = ends(c, w) {
                grid.remove(en, (c, w));
            }
        }
        cur = ends(c, v).map(|e| e.1).or(cur);
    }
    if let (Some(x), Some(p)) = (exit_l, cur)
        && p.dist(x) > 1.0
        && let Some((path, _, vis)) = router.best(p, x, &cov, &sewn, rs.hidden)
        // v5: no travel on top of finished rows; the fill ends here instead.
        && (!rs.v5 || vis <= MAX_VISIBLE)
    {
        let path = match rs.cover {
            Some(c) => cross_rows(p, &path, c, &router, rs.travel_len),
            None => path,
        };
        plan.push(Link::Stitch, travel_stitches(p, &path, rs.travel_len));
    }
    plan
}

/// Hidden travel within this angle of the rows covering it lies between two rows instead of
/// being crossed and tacked down by them, and can show between them (light thread on a face).
const MIN_CROSS_DEG: f64 = 30.0;
/// Legs of hidden travel up to this long (mm) stay straight whatever their angle: about one
/// travel stitch, held down by its own needle holes.
const MAX_PARALLEL_LEG: f64 = 4.0;
/// Teeth that replace a leg along the rows cross them at least this steeply: margin over
/// [`MIN_CROSS_DEG`] for rows that are offset or bend a little.
const TOOTH_CROSS_DEG: f64 = 45.0;
/// Defaults version from which hidden travel under rows crosses them ([`append_under_rows`]);
/// designs made earlier sew byte-identically (D-31).
pub(crate) const CROSS_ROWS_VERSION: u32 = 7;

/// Append `next` to `plan` when the connection will be covered by later stitches (underlay →
/// underlay / top): a straight stitch if it stays inside `polys`, else travel along the
/// outline, else a jump.
pub(crate) fn append_hidden(plan: &mut Plan, next: Plan, polys: &[Polygon], travel_len: f64) {
    append_under_rows(plan, next, polys, travel_len, None);
}

/// [`append_hidden`] under rows along `rows` (radians) when known: legs of the connection that
/// would lie between those rows are sewn as teeth across them ([`cross_rows`]).
pub(crate) fn append_under_rows(
    plan: &mut Plan,
    next: Plan,
    polys: &[Polygon],
    travel_len: f64,
    rows: Option<f64>,
) {
    let (Some(a), Some(b)) = (plan.end(), next.start()) else {
        plan.append(next, Link::Jump);
        return;
    };
    let router = Router::new(polys, 0.0);
    let straight = a.dist(b) <= crate::common::DIRECT_GAP || router.inside(a, b);
    let path = if straight {
        Some(vec![b])
    } else {
        router
            .candidates(a, b, f64::INFINITY)
            .into_iter()
            .min_by(|x, y| kasnak_geom::polyline::length(x).total_cmp(&kasnak_geom::polyline::length(y)))
    };
    let Some(mut path) = path else {
        plan.append(next, Link::Jump);
        return;
    };
    if let Some(angle) = rows {
        path = cross_rows(a, &path, angle, &router, travel_len);
    }
    // A straight connection stays one direct stitch (split by post-processing).
    if !straight || path.len() > 1 {
        let mut walk = travel_stitches(a, &path, travel_len);
        walk.pop(); // `b` is the first point of `next`
        plan.push(Link::Stitch, walk);
    }
    plan.append(next, Link::Stitch);
}

/// `path` (from `a`, as [`Router::candidates`]) with every leg longer than
/// [`MAX_PARALLEL_LEG`] that runs within [`MIN_CROSS_DEG`] of rows along `angle` replaced by
/// teeth crossing the rows at [`TOOTH_CROSS_DEG`] or more, legs at most `travel_len` long. Each
/// tooth goes to whichever side of the leg keeps it inside the shape (holes included); a tooth
/// that fits on neither side stays straight.
fn cross_rows(a: Point, path: &[Point], angle: f64, router: &Router, travel_len: f64) -> Vec<Point> {
    let frame = Frame::new(angle);
    let normal = frame.axis().perp();
    let min_tan = MIN_CROSS_DEG.to_radians().k_tan();
    let tooth_tan = TOOTH_CROSS_DEG.to_radians().k_tan();
    let mut out = Vec::with_capacity(path.len());
    let mut s = a;
    for &e in path {
        let d = frame.to_local(e - s);
        let (along, across) = (d.x.abs(), d.y.abs());
        if s.dist(e) > MAX_PARALLEL_LEG && across < min_tan * along {
            // Per leg of a tooth: advance `u` along the rows, apex `rise · u` off the leg; the
            // leg's own drift `slope · u` makes one side steeper and the other shallower.
            let slope = across / along;
            let rise = tooth_tan + slope;
            let u_max = travel_len / (1.0 + (rise + slope).powi(2)).sqrt();
            let teeth = (along / (2.0 * u_max)).ceil().max(1.0) as usize;
            let h = rise * along / (2 * teeth) as f64;
            for j in 0..teeth {
                let p0 = s.lerp(e, j as f64 / teeth as f64);
                let p1 = if j + 1 == teeth { e } else { s.lerp(e, (j + 1) as f64 / teeth as f64) };
                let mid = p0.lerp(p1, 0.5);
                let apex = [h, -h]
                    .into_iter()
                    .map(|o| mid + normal * o)
                    .find(|&q| router.inside(p0, q) && router.inside(q, p1));
                out.extend(apex);
                out.push(p1);
            }
        } else {
            out.push(e);
        }
        s = e;
    }
    out
}

/// Replace jumps of a finished plan by travel that the stitches sewn after it cover: candidate
/// routes inside `polys` (straight, along the outline inset by `travel_inset`, bridges between
/// rings) are kept when at most `MAX_VISIBLE` mm of them lies farther than `cover` mm from
/// every later stitch. Jumps up to `max_jump` mm long are tried.
pub(crate) fn hide_jumps(
    plan: Plan,
    polys: &[Polygon],
    travel_inset: f64,
    travel_len: f64,
    cover: f64,
    max_jump: f64,
) -> Plan {
    let pieces = plan.pieces;
    let jumps: Vec<usize> = (1..pieces.len())
        .filter(|&i| matches!(&pieces[i], crate::common::Piece::Path { link: Link::Jump, .. }))
        .collect();
    if jumps.is_empty() {
        return Plan { pieces };
    }
    let router = Router::new(polys, travel_inset);
    let mut out = Plan::new();
    for (i, piece) in pieces.iter().enumerate() {
        let crate::common::Piece::Path { link, points } = piece else {
            out.push_stop();
            continue;
        };
        if *link == Link::Jump
            && jumps.contains(&i)
            && let (Some(a), Some(&b)) = (out.end(), points.first())
            && a.dist(b) <= max_jump
        {
            // Stitches sewn after this point.
            let mut later: Vec<(Point, Point)> = Vec::new();
            let mut prev: Option<Point> = None;
            for p in &pieces[i..] {
                if let crate::common::Piece::Path { link: l, points: pts } = p {
                    for (j, &q) in pts.iter().enumerate() {
                        if let Some(r) = prev
                            && (j > 0 || *l == Link::Stitch)
                        {
                            later.push((r, q));
                        }
                        prev = Some(q);
                    }
                }
            }
            let index = SegmentIndex::new(later);
            let hidden = |route: &[Point]| -> bool {
                let mut vis = 0.0;
                let mut s = a;
                for &e in route {
                    let d = s.dist(e);
                    let n = (d / 0.4).ceil().max(1.0) as usize;
                    for k in 0..n {
                        let q = s.lerp(e, (k as f64 + 0.5) / n as f64);
                        if index.nearest(q, cover).is_none() {
                            vis += d / n as f64;
                            if vis > MAX_VISIBLE {
                                return false;
                            }
                        }
                    }
                    s = e;
                }
                true
            };
            let mut cands = router.candidates(a, b, 2.0 * a.dist(b) + 30.0);
            cands.sort_by(|x, y| {
                kasnak_geom::polyline::length(x).total_cmp(&kasnak_geom::polyline::length(y))
            });
            let best = cands.into_iter().find(|r| hidden(r));
            if let Some(route) = best {
                let mut walk = travel_stitches(a, &route, travel_len);
                if walk.last().is_some_and(|l| l.dist(b) < 1e-9) {
                    walk.pop();
                }
                out.push(Link::Stitch, walk);
                out.push(Link::Stitch, points.clone());
                continue;
            }
        }
        out.push(*link, points.clone());
    }
    out
}

/// The same plan with every jump between its pieces replaced by hidden travel where a route
/// inside `polys` exists ([`append_hidden`]); for layers that later stitches cover completely.
pub(crate) fn rejoin_hidden(plan: Plan, polys: &[Polygon], travel_len: f64) -> Plan {
    let mut router: Option<Router> = None;
    let mut out = Plan::new();
    for piece in plan.pieces {
        match piece {
            crate::common::Piece::Stop => out.push_stop(),
            crate::common::Piece::Path { link: Link::Jump, points } if !out.is_empty() => {
                // As `append_hidden`, with one router for all joins.
                let (Some(a), Some(&b)) = (out.end(), points.first()) else {
                    out.push(Link::Jump, points);
                    continue;
                };
                let r = router.get_or_insert_with(|| Router::new(polys, 0.0));
                if a.dist(b) <= crate::common::DIRECT_GAP || r.inside(a, b) {
                    out.push(Link::Stitch, points);
                    continue;
                }
                let best = r.candidates(a, b, f64::INFINITY).into_iter().min_by(|x, y| {
                    kasnak_geom::polyline::length(x).total_cmp(&kasnak_geom::polyline::length(y))
                });
                match best {
                    Some(path) => {
                        let mut walk = travel_stitches(a, &path, travel_len);
                        walk.pop(); // `b` is the first point of `points`
                        out.push(Link::Stitch, walk);
                        out.push(Link::Stitch, points);
                    }
                    None => out.push(Link::Jump, points),
                }
            }
            crate::common::Piece::Path { link, points } => out.push(link, points),
        }
    }
    out
}

thread_local! {
    /// Set while a layer whose travel is hidden anyway is routed with the plain greedy order
    /// ([`FastRouting`]).
    static FAST_ROUTING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// While alive, cell routing skips the beam search over small cell counts (greedy order with
/// lookahead only). Used for the underlay of radial fills, whose joins are hidden afterwards.
pub(crate) struct FastRouting(bool);

impl FastRouting {
    pub fn on() -> FastRouting {
        FastRouting(FAST_ROUTING.with(|f| f.replace(true)))
    }
}

impl Drop for FastRouting {
    fn drop(&mut self) {
        FAST_ROUTING.with(|f| f.set(self.0));
    }
}

/// Run around every ring of the polygons (fallback for shapes too thin to fill, and the
/// edge-run underlay). Rings start near the current position; the last ring starts near
/// `exit` when given.
pub(crate) fn outline_run(polys: &[Polygon], length: f64, entry: Option<Point>, exit: Option<Point>) -> Plan {
    outline_run_where(polys, length, entry, exit, &|_| true)
}

/// [`outline_run`] around the rings for which `keep` is true.
pub(crate) fn outline_run_where(
    polys: &[Polygon],
    length: f64,
    entry: Option<Point>,
    exit: Option<Point>,
    keep: &dyn Fn(&[Point]) -> bool,
) -> Plan {
    let rings: Vec<&[Point]> = all_rings(polys).into_iter().filter(|r| r.len() >= 2 && keep(r)).collect();
    let linker = Linker::new(polys);
    let mut plan = Plan::new();
    let mut cur = entry;
    let order = crate::common::order_rings(&rings, entry);
    let n = order.len();
    for (step, &i) in order.iter().enumerate() {
        let last = step + 1 == n;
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
#[allow(clippy::too_many_arguments)]
pub(crate) fn generate(
    geo: &Geo,
    p: &FillParams,
    u: &Underlay,
    entry: Option<Point>,
    exit: Option<Point>,
    env: &Env,
    ofx: &ObjFx,
    k5: &FillK5,
) -> Result<Plan> {
    let lines = geo.as_lines();
    let polys = polygons_of(&lines)?;
    generate_resolved(&polys, &open_lines(&lines), p, u, entry, exit, env, ofx, k5)
}

/// [`generate`] for polygons already resolved by [`polygons_of`] (contour fallback).
#[allow(clippy::too_many_arguments)]
pub(crate) fn generate_resolved(
    polys: &[Polygon],
    open: &[Line],
    p: &FillParams,
    u: &Underlay,
    entry: Option<Point>,
    exit: Option<Point>,
    env: &Env,
    ofx: &ObjFx,
    k5: &FillK5,
) -> Result<Plan> {
    let mut spec = FillSpec::top(p, env);
    // IN-09: one angle line sets the row direction; with two or more the rows follow their
    // blended direction field (curved rows), or the mean direction if the field folds.
    // FS-06 (D-60): guide curves win over angle lines; FS-05: a radial centre wins over both.
    let lines = &ofx.angle_lines;
    let guided = k5.radial.is_none() && !k5.guides.is_empty() && !polys.is_empty();
    let warp = if guided {
        match crate::fill_k5::guide_field(&k5.guides) {
            Some((segs, mean)) => {
                spec.angle = mean.y.k_atan2(mean.x);
                // A straight field (every segment within 0.5° of the mean) needs no map.
                let straight = segs.iter().all(|(_, d)| d.dot(mean) > 0.5f64.to_radians().k_cos());
                if straight { None } else { Warp::new_oriented(polys, segs, mean) }
            }
            None => None,
        }
    } else if lines.len() >= 2 && !polys.is_empty() && k5.radial.is_none() {
        Warp::new(polys, lines)
    } else {
        None
    };
    if !guided {
        match lines.len() {
            0 => {}
            1 => spec.angle = line_angle(&lines[0]),
            _ => spec.angle = mean_line_angle(lines),
        }
    }
    let mut fx = FillFx::of(p, ofx.seed);
    let needles = if k5.is_none() { None } else { k5.needles(polys) };
    let mut plan = Plan::new();
    if !polys.is_empty() {
        let area = kasnak_geom::polygon::area(polys);
        if area / (spec.spacing * spec.length) > MAX_POINTS {
            return Err(Error::Invalid("fill would need too many stitches".into()));
        }
        let top = match (&warp, k5.radial) {
            (_, Some(c)) => {
                fx.needles = needles.map(std::rc::Rc::new);
                // Gradient density does not apply to rays.
                fx.profile = None;
                crate::fill_k5::radial(polys, c, &spec, &fx, entry, exit)
            }
            (Some(w), None) => {
                let uv = w.map_polys(polys);
                let spec_uv = FillSpec { angle: 0.0, spacing: spec.spacing * w.row_scale, ..spec };
                let to_uv = |q: Point| w.to_uv(q);
                fx.needles = needles.map(|lines| {
                    std::rc::Rc::new(
                        lines
                            .iter()
                            .map(|l| kasnak_geom::densify(l, false, 0.5).into_iter().map(to_uv).collect())
                            .collect(),
                    )
                });
                w.map_plan(tatami_fx(&uv, &spec_uv, entry.map(to_uv), exit.map(to_uv), &fx), 0.1)
            }
            (None, None) => {
                fx.needles = needles.map(std::rc::Rc::new);
                tatami_fx(polys, &spec, entry, exit, &fx)
            }
        };
        let top = if top.is_empty() { outline_run(polys, spec.length.min(2.5), entry, exit) } else { top };
        // D-48: light fills (open rows) get at most an edge run.
        let light = num(p.spacing, 0.1, 20.0, 0.4) >= crate::common::LIGHT_FILL_SPACING;
        let layers = underlay::resolve(u, || underlay::auto_fill(env.strength, polys, env.v2(), light));
        // No edge run along outlines that objects sewn later cover (`skip_hidden_edge_run`).
        let hidden = k5.hidden.as_deref();
        // Hidden travel crosses straight top rows; curved rows and rays have no one direction.
        let rows = (warp.is_none() && k5.radial.is_none() && env.version >= CROSS_ROWS_VERSION)
            .then_some(spec.angle);
        let mut ul = if k5.radial.is_some() {
            let _fast = FastRouting::on();
            underlay::area_layers(polys, &layers, spec.angle, entry, top.start(), env, hidden, rows)
        } else {
            underlay::area_layers(polys, &layers, spec.angle, entry, top.start(), env, hidden, rows)
        };
        if k5.radial.is_some() {
            // Radial fills (D-60): the top covers all of the underlay, so its pieces (edge runs
            // around holes, separate row cells) are joined by hidden travel instead of trims.
            ul = rejoin_hidden(ul, polys, env.travel_len());
        }
        if ul.is_empty() {
            plan = top;
        } else {
            plan = ul;
            append_under_rows(&mut plan, top, polys, env.travel_len(), rows);
        }
    }
    if !open.is_empty() {
        let run = crate::run::run_lines(open, env.stitch_len(2.5, 2.5), 1, plan.end().or(entry), None);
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
            v5: false,
            cover: None,
            seams: false,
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
        row_points_fx(
            &RowSpan { k: 1, y: 0.6, x0: 0.0, x1: 20.0, c0: 0.0, c1: 0.0 },
            true,
            &s,
            &FillFx::NONE,
            None,
            &mut a,
        );
        let mut b = Vec::new();
        row_points_fx(
            &RowSpan { k: 1, y: 0.6, x0: 3.3, x1: 30.0, c0: 0.0, c1: 0.0 },
            false,
            &s,
            &FillFx::NONE,
            None,
            &mut b,
        );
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
            outer.push(p(20.0 * a.k_cos(), 20.0 * a.k_sin()));
            inner.push(p(8.0 * a.k_cos(), 8.0 * a.k_sin()));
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

    #[test]
    fn v5_ends_next_to_the_exit_without_travel_on_finished_rows() {
        // Rows top to bottom; the exit halfway down the right edge. v4 travels there on top of
        // the finished rows; v5 splits the cell at the exit row and ends next to it.
        let polys = polygons_from_rings(&[vec![p(0., 0.), p(20., 0.), p(20., 10.), p(0., 10.)]]);
        let (entry, exit) = (p(0.0, 0.0), p(20.0, 5.0));
        let old = tatami(&polys, &spec(0.0), Some(entry), Some(exit));
        assert!(old.end().unwrap().dist(exit) < 1.0, "v4 reaches the exit by travel");
        let new = tatami(&polys, &FillSpec { v5: true, ..spec(0.0) }, Some(entry), Some(exit));
        assert!(new.end().unwrap().dist(exit) < 1.0, "{:?}", new.end());
        // No stitch of the last 4 mm runs along the rows' direction across finished rows: the
        // fill ends on a row end.
        let pts: Vec<Point> = new
            .pieces
            .iter()
            .flat_map(|pc| match pc {
                crate::common::Piece::Path { points, .. } => points.clone(),
                _ => Vec::new(),
            })
            .collect();
        let last = pts[pts.len() - 1];
        assert!((last.x - 20.0).abs() < 0.6, "ends on the right edge: {last:?}");
        assert_ne!(old.pieces, new.pieces);
    }

    fn needle_points(plan: &Plan) -> Vec<Point> {
        plan.pieces
            .iter()
            .flat_map(|pc| match pc {
                crate::common::Piece::Path { points, .. } => points.clone(),
                _ => Vec::new(),
            })
            .collect()
    }

    /// Needle points from `a` to `b` of the hidden join between a layer ending at `a` and one
    /// starting at `b` (2.5 mm travel).
    fn joined(a: Point, b: Point, polys: &[Polygon], rows: Option<f64>) -> Vec<Point> {
        let mut plan = Plan::single(vec![a]);
        append_under_rows(&mut plan, Plan::single(vec![b]), polys, 2.5, rows);
        needle_points(&plan)
    }

    /// Every stitch of a hidden join stays inside `polys` (never across a hole), is a travel
    /// stitch (at most 2.5 mm), and crosses rows along `angle` at [`MIN_CROSS_DEG`] or more
    /// unless it runs on the outline, under the row ends.
    fn assert_crosses_rows(pts: &[Point], polys: &[Polygon], angle: f64) {
        let router = Router::new(polys, 0.0);
        let on_outline = |q: Point| router.index.nearest(q, 1e-6).is_some();
        let frame = Frame::new(angle);
        for w in pts.windows(2) {
            let (s, e) = (w[0], w[1]);
            let outline = on_outline(s) && on_outline(e) && on_outline(s.lerp(e, 0.5));
            assert!(outline || router.inside(s, e), "{s:?} -> {e:?} leaves the shape");
            assert!(s.dist(e) <= 2.5 + 1e-6, "{s:?} -> {e:?} is {:.2} mm", s.dist(e));
            let d = frame.to_local(e - s);
            let deg = d.y.abs().k_atan2(d.x.abs()).to_degrees();
            assert!(outline || deg >= MIN_CROSS_DEG, "{s:?} -> {e:?} lies {deg:.1}° off the rows");
        }
    }

    /// Longest run of consecutive stitches within [`MIN_CROSS_DEG`] of rows along `angle` (mm).
    fn longest_run_along(pts: &[Point], angle: f64) -> f64 {
        let frame = Frame::new(angle);
        let (mut run, mut best) = (0.0_f64, 0.0_f64);
        for w in pts.windows(2) {
            let d = frame.to_local(w[1] - w[0]);
            run = if d.y.abs() < MIN_CROSS_DEG.to_radians().k_tan() * d.x.abs() {
                run + w[0].dist(w[1])
            } else {
                0.0
            };
            best = best.max(run);
        }
        best
    }

    #[test]
    fn hidden_join_along_the_rows_crosses_them() {
        // The reported face: the join from the underlay to the top runs 45 mm at 90° under top
        // rows at 79°. Without the rows it is one straight stitch lying between two rows.
        let polys = polygons_from_rings(&[vec![p(0., 0.), p(60., 0.), p(60., 60.), p(0., 60.)]]);
        let rows = 79f64.to_radians();
        let (a, b) = (p(30.0, 5.0), p(30.0, 50.0));
        assert_eq!(joined(a, b, &polys, None), vec![a, b]);
        let new = joined(a, b, &polys, Some(rows));
        assert_eq!((new[0], new[new.len() - 1]), (a, b));
        assert_crosses_rows(&new, &polys, rows);
        // Short and small: about 1.5 × the straight length, travel stitches of 2.5 mm at most.
        let len: f64 = new.windows(2).map(|w| w[0].dist(w[1])).sum();
        assert!(len < 1.6 * a.dist(b), "{len:.1} mm");
        // Joins that cross the rows already, or are short, stay one direct stitch.
        assert_eq!(joined(p(10.0, 30.0), p(50.0, 26.0), &polys, Some(rows)).len(), 2);
        assert_eq!(joined(p(30.0, 30.0), p(30.5, 33.5), &polys, Some(rows)).len(), 2);
    }

    #[test]
    fn hidden_join_keeps_clear_of_a_hole() {
        // The straight join runs along the rows 0.8 mm below a hole: every tooth goes the other
        // way.
        let polys = polygons_from_rings(&[
            vec![p(0., 0.), p(60., 0.), p(60., 20.), p(0., 20.)],
            vec![p(15., 10.8), p(45., 10.8), p(45., 18.), p(15., 18.)],
        ]);
        let new = joined(p(2.0, 10.0), p(58.0, 10.0), &polys, Some(0.0));
        assert!(new.len() > 10, "{new:?}");
        assert_crosses_rows(&new, &polys, 0.0);
        assert!(new.iter().all(|q| !(q.x > 15.0 && q.x < 45.0 && q.y > 10.8)), "{new:?}");
    }

    #[test]
    fn hidden_join_round_a_concave_corner_crosses_the_rows() {
        // L shape, rows along y: the join goes round the inner corner along the outline; the
        // bottom edge crosses the rows, the left edge runs along them and gets teeth inside.
        let polys = polygons_from_rings(&[vec![
            p(0., 0.),
            p(40., 0.),
            p(40., 10.),
            p(10., 10.),
            p(10., 40.),
            p(0., 40.),
        ]]);
        let rows = std::f64::consts::FRAC_PI_2;
        let (a, b) = (p(34.0, 0.0), p(0.0, 34.0));
        let old = joined(a, b, &polys, None);
        assert!(longest_run_along(&old, rows) > 30.0);
        let new = joined(a, b, &polys, Some(rows));
        assert_eq!((new[0], new[new.len() - 1]), (a, b));
        assert_crosses_rows(&new, &polys, rows);
        assert!(longest_run_along(&new, rows) < MAX_PARALLEL_LEG);
    }

    #[test]
    fn underlay_travel_crosses_the_top_rows() {
        // Underlay rows along x under top rows along y. Its travel from the entry corner to the
        // far end of the rows (or on to the exit) runs along the top rows unless told about them.
        let polys = polygons_from_rings(&[vec![p(0., 0.), p(30., 0.), p(30., 30.), p(0., 30.)]]);
        let ul = FillSpec { spacing: 2.0, hidden: true, ..spec(0.0) };
        let (entry, exit) = (Some(p(0.0, 0.0)), Some(p(28.0, 1.0)));
        let rows = std::f64::consts::FRAC_PI_2;
        let old = needle_points(&tatami(&polys, &ul, entry, exit));
        assert!(longest_run_along(&old, rows) > 20.0, "{:.1}", longest_run_along(&old, rows));
        let new = needle_points(&tatami(&polys, &FillSpec { cover: Some(rows), ..ul }, entry, exit));
        assert!(longest_run_along(&new, rows) < MAX_PARALLEL_LEG, "{:.1}", longest_run_along(&new, rows));
        assert!(new.iter().all(|q| q.x > -0.01 && q.x < 30.01 && q.y > -0.01 && q.y < 30.01), "{new:?}");
    }

    /// Length (mm) of rows sewn after every row beside them (rows along x, `spacing` apart): a
    /// cell ending beside finished rows leaves its last row uncovered there, a light seam.
    fn seam_len(plan: &Plan, spacing: f64) -> f64 {
        // Rows: runs of needle points at one y, in sewing order.
        let mut rows: Vec<(f64, f64, f64)> = Vec::new();
        let pts = needle_points(plan);
        let mut i = 0;
        while i < pts.len() {
            let mut j = i + 1;
            while j < pts.len() && (pts[j].y - pts[i].y).abs() < 1e-9 {
                j += 1;
            }
            let (lo, hi) = pts[i..j]
                .iter()
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), q| (a.min(q.x), b.max(q.x)));
            if hi - lo > 0.5 {
                rows.push((pts[i].y, lo, hi));
            }
            i = j;
        }
        let mut seam = 0.0;
        for (r, &(y, lo, hi)) in rows.iter().enumerate() {
            let beside = |dir: f64| {
                let near: Vec<usize> = (0..rows.len())
                    .filter(|&o| {
                        (rows[o].0 - (y + dir * spacing)).abs() < 1e-6
                            && rows[o].1.max(lo) < rows[o].2.min(hi)
                    })
                    .collect();
                !near.is_empty() && near.iter().all(|&o| o < r)
            };
            if beside(1.0) && beside(-1.0) {
                seam += hi - lo;
            }
        }
        seam
    }

    #[test]
    fn cells_meet_without_a_seam() {
        // A hole splits the rows into a cell below it, one on each side and one above. Without
        // seam avoidance a side cell ends beside rows sewn before it (an uncovered row, a light
        // line along the rows); with it every cell starts at the split lines it shares with
        // finished cells, at no extra jump.
        let polys = polygons_from_rings(&[
            vec![p(0., 0.), p(40., 0.), p(40., 30.), p(0., 30.)],
            vec![p(15., 10.), p(25., 10.), p(25., 20.), p(15., 20.)],
        ]);
        let jumps = |plan: &Plan| {
            plan.pieces
                .iter()
                .filter(|pc| matches!(pc, crate::common::Piece::Path { link: Link::Jump, .. }))
                .count()
        };
        for entry in [None, Some(p(0.0, 0.0)), Some(p(40.0, 30.0))] {
            let old = tatami(&polys, &spec(0.0), entry, None);
            let new = tatami(&polys, &FillSpec { seams: true, ..spec(0.0) }, entry, None);
            assert!(seam_len(&old, 0.4) > 10.0, "{entry:?}: {:.1}", seam_len(&old, 0.4));
            assert_eq!(seam_len(&new, 0.4), 0.0, "{entry:?}");
            assert!(jumps(&new) <= jumps(&old), "{entry:?}");
        }
    }
}
