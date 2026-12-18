//! Stipple / meander fill (FS-12): one wandering line that fills a closed shape with roughly
//! even spacing, never crosses itself and respects holes. Random choices are seeded from the
//! object id, so an object always sews the same way.
//!
//! Algorithm (spanning-tree coverage on a cell grid, written for Kasnak):
//! 1. **Cells.** A square grid of cells `spacing` wide is laid over the shape in a frame
//!    rotated by a random angle, with a random offset. A cell is *usable* when its centre is
//!    inside the shape and at least `MARGIN × spacing` from the outline; the line runs from
//!    cell centre to cell centre, so neighbouring parts of the line are one cell apart.
//! 2. **Tree loop.** Blocks of 2 × 2 usable cells are joined by a random spanning tree
//!    (Kruskal over shuffled block adjacencies). The loop around the tree visits every cell
//!    of every block exactly once: a closed, non-crossing line.
//! 3. **Growth.** The loop grows into the remaining usable cells (near the outline, narrow
//!    parts) by inserting *dominoes* — two adjacent free cells beside a loop edge — in random
//!    order. Remaining free 2 × 2 blocks start new loops, which grow the same way.
//! 4. **Joining.** Loops that touch are merged by exchanging two parallel edges (no extra
//!    stitches). Loops separated by a narrow neck are joined by a corridor through the neck,
//!    sewn out and back on the same cells. Only true islands (no corridor of at most
//!    [`MAX_CORRIDOR`] cells) are joined by jumps.
//! 5. **Shape.** The cell-centre path is rounded by two corner-cutting passes (never across
//!    the outline; corridors and joints stay exact), resampled at `stitch_length` (corners
//!    kept) and sewn `repeats` times per stitch (bean) when asked.
//!
//! Entry: the line starts at the cell nearest the entry (with a short stitch from the entry
//! when that stays inside). The loop ends next to where it started; with only an exit pinned
//! the line is generated from the exit and reversed. Shapes too thin for a 2 × 2 block get a
//! run around the outline instead.

use kasnak_core::fmath::KMath as _;
use crate::common::{Env, Link, Linker, MAX_POINTS, Plan, num};
use crate::rng::Rng;
use crate::run::{Style, normalise_repeats, styled_points};
use crate::shape::Geo;
use kasnak_core::{Error, Point, Result, StippleParams, Underlay};
use kasnak_geom::polygon::rotate_polygons;
use kasnak_geom::polyline::{segment_intersection, turn_angle};
use kasnak_geom::{Frame, Polygon, SegmentIndex, scan_rows};
use std::collections::HashMap;

/// Minimum distance of the line from the outline, as a fraction of the spacing.
const MARGIN: f64 = 0.45;
/// Corridors (narrow necks) may pass cells this close to the outline (fraction of spacing).
const CORRIDOR_MARGIN: f64 = 0.12;
/// Longest corridor (cells) sewn out and back to reach a loop behind a narrow neck.
const MAX_CORRIDOR: usize = 30;
/// At most this many corridors per object (each costs a breadth-first search).
const MAX_CORRIDORS: usize = 64;
/// Upper bound on grid cells (protects memory and time; about 5 × 5 m at 2.5 mm).
const MAX_CELLS: usize = 4_000_000;
/// Salt of the stipple random sequence.
const SALT: u64 = 0x5354_4950_504c_4531;
/// "No cell".
const NONE: u32 = u32::MAX;

/// Cell classes.
const OUTSIDE: u8 = 0;
/// Inside, closer to the outline than the margin: only corridors pass here.
const PASSABLE: u8 = 1;
/// Usable, within one spacing of the outline (edges need a crossing test).
const NEAR: u8 = 2;
/// Usable, farther than one spacing from the outline (edges never cross it).
const FAR: u8 = 3;

/// Stipple generator entry point.
pub(crate) fn generate(
    geo: &Geo,
    p: &StippleParams,
    u: &Underlay,
    entry: Option<Point>,
    exit: Option<Point>,
    env: &Env,
    seed: u64,
) -> Result<Plan> {
    let spacing = num(p.spacing, 0.8, 50.0, 2.5);
    let length = env.stitch_len(p.stitch_length, 2.0);
    let repeats = normalise_repeats(p.repeats);
    let style = Style::resolve(&p.style, repeats);
    crate::area::generate(geo, u, entry, exit, env, 0.0, |polys, start| {
        stipple(polys, spacing, length, &style, start, seed, env.min_stitch)
    })
}

/// Union-find over loop ids.
struct Dsu {
    parent: Vec<u32>,
    size: Vec<usize>,
}

impl Dsu {
    fn new(sizes: Vec<usize>) -> Dsu {
        Dsu { parent: (0..sizes.len() as u32).collect(), size: sizes }
    }

    fn find(&mut self, mut x: u32) -> u32 {
        while self.parent[x as usize] != x {
            let p = self.parent[x as usize];
            self.parent[x as usize] = self.parent[p as usize];
            x = p;
        }
        x
    }

    fn union(&mut self, a: u32, b: u32) -> u32 {
        let (a, b) = (self.find(a), self.find(b));
        if a == b {
            return a;
        }
        let (big, small) = if self.size[a as usize] >= self.size[b as usize] { (a, b) } else { (b, a) };
        self.parent[small as usize] = big;
        self.size[big as usize] += self.size[small as usize];
        big
    }
}

/// The cell grid and the loops on it (`next` / `prev` per cell, `NONE` when free).
struct Grid<'a> {
    nx: usize,
    ny: usize,
    h: f64,
    frame: Frame,
    /// Local centre of cell (0, 0).
    c0: Point,
    class: Vec<u8>,
    next: Vec<u32>,
    prev: Vec<u32>,
    index: &'a SegmentIndex,
}

impl Grid<'_> {
    fn id(&self, i: i64, j: i64) -> Option<u32> {
        (i >= 0 && j >= 0 && (i as usize) < self.nx && (j as usize) < self.ny)
            .then(|| (j as usize * self.nx + i as usize) as u32)
    }

    fn ij(&self, c: u32) -> (i64, i64) {
        ((c as usize % self.nx) as i64, (c as usize / self.nx) as i64)
    }

    fn pos(&self, c: u32) -> Point {
        let (i, j) = self.ij(c);
        self.frame.to_world(self.c0 + Point::new(i as f64 * self.h, j as f64 * self.h))
    }

    fn usable(&self, c: u32) -> bool {
        self.class[c as usize] >= NEAR
    }

    fn free(&self, c: u32) -> bool {
        self.next[c as usize] == NONE
    }

    /// The straight stitch between two neighbouring cells stays inside the shape.
    fn clean(&self, a: u32, b: u32) -> bool {
        self.class[a as usize] == FAR
            || self.class[b as usize] == FAR
            || !self.index.crosses(self.pos(a), self.pos(b), 1e-9)
    }

    fn link(&mut self, a: u32, b: u32) {
        self.next[a as usize] = b;
        self.prev[b as usize] = a;
    }

    /// Reverse the direction of the loop through `x`.
    fn reverse_loop(&mut self, x: u32) {
        let mut cells = vec![x];
        let mut c = self.next[x as usize];
        while c != x && c != NONE && cells.len() <= self.next.len() {
            cells.push(c);
            c = self.next[c as usize];
        }
        for c in cells {
            let c = c as usize;
            std::mem::swap(&mut self.next[c], &mut self.prev[c]);
        }
    }

    /// Grow loops by inserting dominoes beside the edges `u → next[u]` taken from `stack`.
    fn grow(&mut self, stack: &mut Vec<u32>, rng: &mut Rng) {
        while let Some(u) = stack.pop() {
            let w = self.next[u as usize];
            if w == NONE {
                continue;
            }
            let ((ui, uj), (wi, wj)) = (self.ij(u), self.ij(w));
            let (di, dj) = (wi - ui, wj - uj);
            let mut perps = [(-dj, di), (dj, -di)];
            if rng.below(2) == 1 {
                perps.swap(0, 1);
            }
            for (pi, pj) in perps {
                let (Some(s1), Some(s2)) = (self.id(ui + pi, uj + pj), self.id(wi + pi, wj + pj)) else {
                    continue;
                };
                if self.usable(s1)
                    && self.usable(s2)
                    && self.free(s1)
                    && self.free(s2)
                    && self.clean(u, s1)
                    && self.clean(s1, s2)
                    && self.clean(s2, w)
                {
                    self.link(u, s1);
                    self.link(s1, s2);
                    self.link(s2, w);
                    let mut new = [u, s1, s2];
                    rng.shuffle(&mut new);
                    stack.extend_from_slice(&new);
                    break;
                }
            }
        }
    }
}

/// Classify every cell (scan rows in the grid frame give the inside test, the segment index
/// the distance to the outline).
fn classify(local: &[Polygon], grid: &mut Grid, phase_y: f64, j0: i64) {
    let h = grid.h;
    let rows = scan_rows(local, h, phase_y);
    let margin = MARGIN * h;
    let relaxed = CORRIDOR_MARGIN * h;
    for row in rows {
        let j = row.index - j0;
        if j < 0 || j as usize >= grid.ny {
            continue;
        }
        for &(x0, x1) in &row.spans {
            let i_lo = ((x0 - grid.c0.x) / h).ceil().max(0.0) as i64;
            let i_hi = ((x1 - grid.c0.x) / h).floor().min(grid.nx as f64 - 1.0) as i64;
            for i in i_lo..=i_hi {
                let Some(c) = grid.id(i, j) else { continue };
                let p = grid.pos(c);
                grid.class[c as usize] = match grid.index.nearest(p, h) {
                    None => FAR,
                    Some((_, d, _)) if d >= margin => NEAR,
                    Some((_, d, _)) if d >= relaxed => PASSABLE,
                    _ => OUTSIDE,
                };
            }
        }
    }
}

/// Build the spanning-tree loops over 2 × 2 blocks of usable cells.
fn tree_loops(grid: &mut Grid, rng: &mut Rng) {
    let (mx, my) = (grid.nx / 2, grid.ny / 2);
    let gnx = grid.nx;
    let block = |i: usize, j: usize| -> [u32; 4] {
        let tl = (2 * j * gnx + 2 * i) as u32;
        let tr = tl + 1;
        let bl = tl + gnx as u32;
        let br = bl + 1;
        [tl, tr, br, bl]
    };
    let active: Vec<bool> = (0..mx * my)
        .map(|k| {
            let [tl, tr, br, bl] = block(k % mx, k / mx);
            [tl, tr, br, bl].iter().all(|&c| grid.usable(c))
                && grid.clean(tl, tr)
                && grid.clean(tr, br)
                && grid.clean(br, bl)
                && grid.clean(bl, tl)
        })
        .collect();
    // Candidate tree edges: (block, neighbour, horizontal).
    let mut edges: Vec<(u32, u32, bool)> = Vec::new();
    for j in 0..my {
        for i in 0..mx {
            let k = j * mx + i;
            if !active[k] {
                continue;
            }
            let [_, tr, br, bl] = block(i, j);
            if i + 1 < mx && active[k + 1] {
                let [ntl, _, _, nbl] = block(i + 1, j);
                if grid.clean(tr, ntl) && grid.clean(br, nbl) {
                    edges.push((k as u32, (k + 1) as u32, true));
                }
            }
            if j + 1 < my && active[k + mx] {
                let [ntl, ntr, _, _] = block(i, j + 1);
                if grid.clean(bl, ntl) && grid.clean(br, ntr) {
                    edges.push((k as u32, (k + mx) as u32, false));
                }
            }
        }
    }
    rng.shuffle(&mut edges);
    let mut dsu = Dsu::new(vec![1; mx * my]);
    // open[k] bits: 1 right, 2 down, 4 left, 8 up.
    let mut open = vec![0u8; mx * my];
    let mut extra: Vec<(u32, u32)> = Vec::new();
    for (a, b, horizontal) in edges {
        if dsu.find(a) == dsu.find(b) {
            continue;
        }
        dsu.union(a, b);
        let (ai, aj) = (a as usize % mx, a as usize / mx);
        let (bi, bj) = (b as usize % mx, b as usize / mx);
        let [_, tr, br, bl] = block(ai, aj);
        let [ntl, ntr, _, nbl] = block(bi, bj);
        if horizontal {
            open[a as usize] |= 1;
            open[b as usize] |= 4;
            extra.push((tr, ntl));
            extra.push((br, nbl));
        } else {
            open[a as usize] |= 2;
            open[b as usize] |= 8;
            extra.push((bl, ntl));
            extra.push((br, ntr));
        }
    }
    // Undirected loop edges, then orient each loop.
    let mut nb = vec![[NONE; 2]; grid.nx * grid.ny];
    let mut add = |a: u32, b: u32| {
        for (x, y) in [(a, b), (b, a)] {
            let e = &mut nb[x as usize];
            if e[0] == NONE {
                e[0] = y;
            } else {
                e[1] = y;
            }
        }
    };
    for k in 0..mx * my {
        if !active[k] {
            continue;
        }
        let [tl, tr, br, bl] = block(k % mx, k / mx);
        let o = open[k];
        if o & 8 == 0 {
            add(tl, tr);
        }
        if o & 1 == 0 {
            add(tr, br);
        }
        if o & 2 == 0 {
            add(br, bl);
        }
        if o & 4 == 0 {
            add(bl, tl);
        }
    }
    for (a, b) in extra {
        add(a, b);
    }
    for c in 0..nb.len() as u32 {
        if nb[c as usize][1] == NONE || grid.next[c as usize] != NONE {
            continue;
        }
        let (mut a, mut b) = (c, nb[c as usize][0]);
        let mut guard = 0usize;
        loop {
            grid.link(a, b);
            let e = nb[b as usize];
            let n2 = if e[0] == a { e[1] } else { e[0] };
            a = b;
            b = n2;
            guard += 1;
            if a == c || b == NONE || guard > nb.len() {
                break;
            }
        }
    }
}

/// Seed new loops on free 2 × 2 blocks of usable cells (any alignment) and grow them.
fn seed_loops(grid: &mut Grid, rng: &mut Rng) {
    for j in 0..grid.ny.saturating_sub(1) as i64 {
        for i in 0..grid.nx.saturating_sub(1) as i64 {
            let (Some(a), Some(b), Some(c), Some(d)) =
                (grid.id(i, j), grid.id(i + 1, j), grid.id(i + 1, j + 1), grid.id(i, j + 1))
            else {
                continue;
            };
            let ok = [a, b, c, d].iter().all(|&x| grid.usable(x) && grid.free(x))
                && grid.clean(a, b)
                && grid.clean(b, c)
                && grid.clean(c, d)
                && grid.clean(d, a);
            if ok {
                grid.link(a, b);
                grid.link(b, c);
                grid.link(c, d);
                grid.link(d, a);
                let mut stack = vec![a, b, c, d];
                rng.shuffle(&mut stack);
                grid.grow(&mut stack, rng);
            }
        }
    }
}

/// Label loops: `loop_of[cell]` and the loops' sizes.
fn label_loops(grid: &Grid) -> (Vec<u32>, Vec<usize>, Vec<u32>) {
    let mut loop_of = vec![NONE; grid.next.len()];
    let mut sizes = Vec::new();
    let mut starts = Vec::new();
    for c in 0..grid.next.len() as u32 {
        if grid.next[c as usize] == NONE || loop_of[c as usize] != NONE {
            continue;
        }
        let id = sizes.len() as u32;
        let mut n = 0usize;
        let mut x = c;
        loop {
            loop_of[x as usize] = id;
            n += 1;
            x = grid.next[x as usize];
            if x == c || x == NONE || n > grid.next.len() {
                break;
            }
        }
        sizes.push(n);
        starts.push(c);
    }
    (loop_of, sizes, starts)
}

/// Merge touching loops by exchanging parallel edges.
fn merge_touching(grid: &mut Grid, loop_of: &[u32], dsu: &mut Dsu) {
    for u in 0..grid.next.len() as u32 {
        let w = grid.next[u as usize];
        if w == NONE {
            continue;
        }
        let ((ui, uj), (wi, wj)) = (grid.ij(u), grid.ij(w));
        let (di, dj) = (wi - ui, wj - uj);
        for (pi, pj) in [(-dj, di), (dj, -di)] {
            let (Some(v), Some(v2)) = (grid.id(ui + pi, uj + pj), grid.id(wi + pi, wj + pj)) else {
                continue;
            };
            if grid.free(v) || grid.free(v2) {
                continue;
            }
            let ra = dsu.find(loop_of[u as usize]);
            let rb = dsu.find(loop_of[v as usize]);
            if ra == rb || rb != dsu.find(loop_of[v2 as usize]) {
                continue;
            }
            let anti = grid.next[v2 as usize] == v;
            let para = grid.next[v as usize] == v2;
            if !(anti || para) || !grid.clean(u, v) || !grid.clean(w, v2) {
                continue;
            }
            if anti {
                grid.link(u, v);
                grid.link(v2, w);
            } else if dsu.size[ra as usize] <= dsu.size[rb as usize] {
                grid.reverse_loop(u); // now w → u
                grid.link(w, v2);
                grid.link(v, u);
            } else {
                grid.reverse_loop(v); // now v2 → v
                grid.link(u, v);
                grid.link(v2, w);
            }
            dsu.union(ra, rb);
            break;
        }
    }
}

/// A corridor from a cell of one loop (`from`) through free cells to a cell of another loop
/// (`to`), sewn out and back.
struct Corridor {
    from: u32,
    path: Vec<u32>,
    to: u32,
}

/// Breadth-first search from the cells of the loops in `group` through free passable cells
/// to the nearest cell of another loop (at most [`MAX_CORRIDOR`] steps).
fn find_corridor(
    grid: &Grid,
    loop_of: &[u32],
    dsu: &mut Dsu,
    group: &[bool],
    blocked: &[bool],
    parent: &mut [u32],
) -> Option<Corridor> {
    parent.fill(NONE);
    let mut frontier: Vec<u32> = Vec::new();
    for c in 0..grid.next.len() as u32 {
        if grid.next[c as usize] != NONE && group[dsu.find(loop_of[c as usize]) as usize] {
            parent[c as usize] = c;
            frontier.push(c);
        }
    }
    for _ in 0..=MAX_CORRIDOR {
        let mut next_frontier = Vec::new();
        for &a in &frontier {
            let (ai, aj) = grid.ij(a);
            for (di, dj) in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
                let Some(b) = grid.id(ai + di, aj + dj) else { continue };
                if parent[b as usize] != NONE || !grid.clean(a, b) {
                    continue;
                }
                if !grid.free(b) {
                    if group[dsu.find(loop_of[b as usize]) as usize] {
                        continue;
                    }
                    // Reached another loop: rebuild the path (excluding both ends).
                    let mut path = Vec::new();
                    let mut x = a;
                    while parent[x as usize] != x {
                        path.push(x);
                        x = parent[x as usize];
                    }
                    path.reverse();
                    return Some(Corridor { from: x, path, to: b });
                }
                if grid.class[b as usize] < PASSABLE || blocked[b as usize] {
                    continue;
                }
                parent[b as usize] = a;
                next_frontier.push(b);
            }
        }
        if next_frontier.is_empty() {
            break;
        }
        frontier = next_frontier;
    }
    None
}

/// Cell sequence of a loop from `start` back to `start`, with corridors to attached loops
/// spliced in (out, around the attached loop, back). `fixed` marks joints and corridors.
fn emit(
    grid: &Grid,
    start: u32,
    attached: &HashMap<u32, Vec<usize>>,
    corridors: &[Corridor],
    out: &mut Vec<(u32, bool)>,
    depth: usize,
) {
    out.push((start, true));
    let mut x = start;
    let mut guard = 0usize;
    loop {
        if depth < MAX_CORRIDORS + 2
            && let Some(list) = attached.get(&x)
        {
            for &k in list {
                let c = &corridors[k];
                out.extend(c.path.iter().map(|&p| (p, true)));
                emit(grid, c.to, attached, corridors, out, depth + 1);
                out.extend(c.path.iter().rev().map(|&p| (p, true)));
                out.push((x, true));
            }
        }
        x = grid.next[x as usize];
        guard += 1;
        if x == start || x == NONE || guard > grid.next.len() {
            out.push((start, true));
            break;
        }
        out.push((x, false));
    }
}

/// One rounding pass: cut every free (not fixed) corner at a quarter of its two segments,
/// unless the cut would cross the outline.
fn round_corners(pts: &[Point], fixed: &[bool], index: &SegmentIndex, near: f64) -> (Vec<Point>, Vec<bool>) {
    let n = pts.len();
    let mut out = Vec::with_capacity(n * 2);
    let mut fx = Vec::with_capacity(n * 2);
    for i in 0..n {
        let b = pts[i];
        if fixed[i] || i == 0 || i + 1 == n {
            out.push(b);
            fx.push(fixed[i] || i == 0 || i + 1 == n);
            continue;
        }
        let (a, c) = (pts[i - 1], pts[i + 1]);
        if turn_angle(a, b, c) < 1e-3 {
            out.push(b);
            fx.push(false);
            continue;
        }
        let q = b + (a - b) * 0.25;
        let r = b + (c - b) * 0.25;
        if index.nearest(b, near).is_some() && index.crosses(q, r, 1e-9) {
            out.push(b);
            fx.push(false);
        } else {
            out.push(q);
            out.push(r);
            fx.push(false);
            fx.push(false);
        }
    }
    (out, fx)
}

/// Smooth random bend of the cell path before relaxing (breaks up the grid's straight runs).
/// The displacement is a sum of three plane waves, at most `WARP_AMP` spacings, faded out
/// within one spacing of the outline; its gradient stays below 0.8, so the warp is one-to-one
/// and cannot make the line cross itself.
struct Warp {
    waves: [(Point, Point, f64, f64); 3],
}

/// Largest warp displacement (fraction of the spacing).
const WARP_AMP: f64 = 0.25;

impl Warp {
    fn new(rng: &mut Rng, h: f64) -> Warp {
        let wave = |rng: &mut Rng| {
            let a = rng.range(0.0, std::f64::consts::TAU);
            let b = rng.range(0.0, std::f64::consts::TAU);
            let lambda = rng.range(3.0, 6.0) * h;
            let k = Point::new(a.k_cos(), a.k_sin()) * (std::f64::consts::TAU / lambda);
            (k, Point::new(b.k_cos(), b.k_sin()), rng.range(0.0, std::f64::consts::TAU), WARP_AMP * h / 3.0)
        };
        Warp { waves: [wave(rng), wave(rng), wave(rng)] }
    }

    fn apply(&self, p: Point, index: &SegmentIndex) -> Point {
        let mut d = Point::ZERO;
        for (k, dir, phase, amp) in &self.waves {
            d += *dir * (amp * (k.dot(p) + phase).k_sin());
        }
        let h = self.waves[0].3 * 3.0 / WARP_AMP;
        let fade = index.nearest(p, h).map_or(1.0, |r| (r.1 / h).clamp(0.0, 1.0));
        p + d * fade
    }
}

/// Uniform bucket grid over points (rebuilt every relaxation sweep), stored cell by cell so a
/// 3 × 3 neighbourhood is three contiguous runs; positions are copied in the same order.
struct Buckets {
    origin: Point,
    cell: f64,
    nx: usize,
    ny: usize,
    start: Vec<u32>,
    idx: Vec<u32>,
    pos: Vec<Point>,
}

impl Buckets {
    fn new(pts: &[Point], cell: f64) -> Buckets {
        let mut min = Point::new(f64::INFINITY, f64::INFINITY);
        let mut max = Point::new(f64::NEG_INFINITY, f64::NEG_INFINITY);
        for p in pts {
            min = Point::new(min.x.min(p.x), min.y.min(p.y));
            max = Point::new(max.x.max(p.x), max.y.max(p.y));
        }
        if pts.is_empty() {
            min = Point::ZERO;
            max = Point::ZERO;
        }
        // Never fewer than the requested cell size (3 × 3 cells must cover `cell` around p).
        let cell = cell.max((max.x - min.x) / 4000.0).max((max.y - min.y) / 4000.0).max(1e-9);
        let nx = ((max.x - min.x) / cell).floor() as usize + 1;
        let ny = ((max.y - min.y) / cell).floor() as usize + 1;
        let mut b = Buckets {
            origin: min,
            cell,
            nx,
            ny,
            start: vec![0; nx * ny + 1],
            idx: vec![0; pts.len()],
            pos: vec![Point::ZERO; pts.len()],
        };
        let cells: Vec<u32> = pts.iter().map(|p| b.cell_of(*p) as u32).collect();
        for &c in &cells {
            b.start[c as usize + 1] += 1;
        }
        for k in 0..nx * ny {
            b.start[k + 1] += b.start[k];
        }
        let mut fill = b.start.clone();
        for (i, &c) in cells.iter().enumerate() {
            let at = fill[c as usize] as usize;
            fill[c as usize] += 1;
            b.idx[at] = i as u32;
            b.pos[at] = pts[i];
        }
        b
    }

    fn cell_xy(&self, p: Point) -> (usize, usize) {
        let x = ((p.x - self.origin.x) / self.cell).floor().clamp(0.0, (self.nx - 1) as f64) as usize;
        let y = ((p.y - self.origin.y) / self.cell).floor().clamp(0.0, (self.ny - 1) as f64) as usize;
        (x, y)
    }

    fn cell_of(&self, p: Point) -> usize {
        let (x, y) = self.cell_xy(p);
        y * self.nx + x
    }

    /// Visit the points in the 3 × 3 cells around `p` (everything within `cell` of `p`) with
    /// their positions when the grid was built.
    fn near(&self, p: Point, mut f: impl FnMut(usize, Point)) {
        let (cx, cy) = self.cell_xy(p);
        let (x0, x1) = (cx.saturating_sub(1), (cx + 1).min(self.nx - 1));
        for y in cy.saturating_sub(1)..=(cy + 1).min(self.ny - 1) {
            let a = self.start[y * self.nx + x0] as usize;
            let b = self.start[y * self.nx + x1 + 1] as usize;
            for k in a..b {
                f(self.idx[k] as usize, self.pos[k]);
            }
        }
    }
}

/// Relaxation settings (lengths as fractions of the spacing).
#[derive(Debug, Clone, Copy)]
struct Tune {
    steps: usize,
    /// Other parts of the line closer than `sigma` repel (strength `repel`).
    sigma: f64,
    repel: f64,
    /// Points within `skip` positions along the line do not repel each other.
    skip: usize,
    /// Shrink-free fairing (alternating ± pull towards the neighbours' midpoint) per step.
    fair: f64,
    /// The outline repels closer than `edge_gap` and attracts up to `edge_reach`.
    edge_gap: f64,
    edge_reach: f64,
    edge: f64,
    /// Pull towards uncovered usable places within 1.5 spacings.
    void: f64,
    /// Random wander per step.
    noise: f64,
    /// Largest move per step.
    step_max: f64,
    /// Points never move closer to the outline than this.
    edge_min: f64,
    /// Point distance along the line: insert above / remove below.
    seg_max: f64,
    seg_min: f64,
    /// Final steps with fairing only (removes the small-scale wander).
    smooth_steps: usize,
    smooth: f64,
}

const TUNE: Tune = Tune {
    steps: 40,
    sigma: 0.95,
    repel: 0.15,
    skip: 2,
    fair: 0.05,
    edge_gap: 0.45,
    edge_reach: 1.0,
    edge: 0.1,
    void: 0.03,
    noise: 0.04,
    step_max: 0.08,
    edge_min: 0.35,
    seg_max: 0.6,
    seg_min: 0.25,
    smooth_steps: 6,
    smooth: 0.3,
};

/// The relaxation settings; test builds accept `K2_<NAME>` environment overrides for tuning.
fn tune() -> Tune {
    #[allow(unused_mut)]
    let mut t = TUNE;
    #[cfg(test)]
    {
        let get =
            |k: &str, d: f64| std::env::var(format!("K2_{k}")).ok().and_then(|v| v.parse().ok()).unwrap_or(d);
        t.steps = get("STEPS", t.steps as f64) as usize;
        t.sigma = get("SIGMA", t.sigma);
        t.repel = get("REPEL", t.repel);
        t.skip = get("SKIP", t.skip as f64) as usize;
        t.fair = get("FAIR", t.fair);
        t.edge_gap = get("EDGE_GAP", t.edge_gap);
        t.edge_reach = get("EDGE_REACH", t.edge_reach);
        t.edge = get("EDGE", t.edge);
        t.void = get("VOID", t.void);
        t.noise = get("NOISE", t.noise);
        t.step_max = get("STEP_MAX", t.step_max);
        t.edge_min = get("EDGE_MIN", t.edge_min);
        t.seg_max = get("SEG_MAX", t.seg_max);
        t.seg_min = get("SEG_MIN", t.seg_min);
        t.smooth_steps = get("SMOOTH_STEPS", t.smooth_steps as f64) as usize;
        t.smooth = get("SMOOTH", t.smooth);
    }
    t
}

/// Coarse grid (cells of half a spacing) over the shape: distance of each cell centre to the
/// outline (capped), and which usable places the line does not cover yet ("voids").
struct Field {
    origin: Point,
    cell: f64,
    nx: usize,
    ny: usize,
    /// Distance of the cell centre to the outline (capped at `cap`), negative outside.
    dist: Vec<f64>,
    usable: Vec<bool>,
    void: Vec<bool>,
    /// Cells within three cells of a void (where `nearest_void` can find something).
    near_void: Vec<bool>,
}

impl Field {
    fn new(index: &SegmentIndex, h: f64) -> Field {
        let cell = 0.5 * h;
        let cap = 3.0 * h;
        let mut min = Point::new(f64::INFINITY, f64::INFINITY);
        let mut max = Point::new(f64::NEG_INFINITY, f64::NEG_INFINITY);
        for k in 0..index.len() {
            let (a, b) = index.segment(k);
            for q in [a, b] {
                min = Point::new(min.x.min(q.x), min.y.min(q.y));
                max = Point::new(max.x.max(q.x), max.y.max(q.y));
            }
        }
        let nx = (((max.x - min.x) / cell).ceil() as usize + 1).clamp(1, 8192);
        let ny = (((max.y - min.y) / cell).ceil() as usize + 1).clamp(1, 8192);
        let mut dist = vec![-1.0; nx * ny];
        let mut usable = vec![false; nx * ny];
        for j in 0..ny {
            for i in 0..nx {
                let c = Point::new(min.x + (i as f64 + 0.5) * cell, min.y + (j as f64 + 0.5) * cell);
                if index.point_inside(c) {
                    let d = index.nearest(c, cap).map_or(cap, |r| r.1);
                    dist[j * nx + i] = d;
                    usable[j * nx + i] = d >= 0.5 * h;
                }
            }
        }
        Field {
            origin: min,
            cell,
            nx,
            ny,
            dist,
            void: usable.clone(),
            near_void: vec![true; nx * ny],
            usable,
        }
    }

    fn xy(&self, p: Point) -> (i64, i64) {
        (
            ((p.x - self.origin.x) / self.cell).floor() as i64,
            ((p.y - self.origin.y) / self.cell).floor() as i64,
        )
    }

    fn at(&self, i: i64, j: i64) -> Option<usize> {
        (i >= 0 && j >= 0 && (i as usize) < self.nx && (j as usize) < self.ny)
            .then(|| j as usize * self.nx + i as usize)
    }

    /// A lower bound of the distance from `p` to the outline (negative: unknown / outside).
    fn clearance(&self, p: Point) -> f64 {
        let (i, j) = self.xy(p);
        match self.at(i, j) {
            Some(k) if self.dist[k] >= 0.0 => self.dist[k] - self.cell * std::f64::consts::FRAC_1_SQRT_2,
            _ => -1.0,
        }
    }

    /// Mark everything within about one spacing (two cells) of a line point as covered.
    fn refresh(&mut self, pts: &[Point]) {
        self.void.copy_from_slice(&self.usable);
        for p in pts {
            let (ci, cj) = self.xy(*p);
            for j in cj - 2..=cj + 2 {
                for i in ci - 2..=ci + 2 {
                    if let Some(k) = self.at(i, j) {
                        self.void[k] = false;
                    }
                }
            }
        }
        self.near_void.fill(false);
        for k in 0..self.void.len() {
            if !self.void[k] {
                continue;
            }
            let (ci, cj) = ((k % self.nx) as i64, (k / self.nx) as i64);
            for j in cj - 3..=cj + 3 {
                for i in ci - 3..=ci + 3 {
                    if let Some(m) = self.at(i, j) {
                        self.near_void[m] = true;
                    }
                }
            }
        }
    }

    /// Nearest void cell centre within three cells (1.5 spacings) of `p`.
    fn nearest_void(&self, p: Point) -> Option<Point> {
        let (ci, cj) = self.xy(p);
        if self.at(ci, cj).is_none_or(|k| !self.near_void[k]) {
            return None;
        }
        let mut best: Option<(f64, Point)> = None;
        for j in cj - 3..=cj + 3 {
            for i in ci - 3..=ci + 3 {
                if let Some(k) = self.at(i, j)
                    && self.void[k]
                {
                    let c = Point::new(
                        self.origin.x + (i as f64 + 0.5) * self.cell,
                        self.origin.y + (j as f64 + 0.5) * self.cell,
                    );
                    let d = c.dist(p);
                    if best.is_none_or(|b| d < b.0) {
                        best = Some((d, c));
                    }
                }
            }
        }
        best.map(|b| b.1)
    }
}

/// Cached outline information of one relaxation point: a lower bound of its distance to the
/// outline and, when that bound came from an exact query, the nearest outline point.
#[derive(Debug, Clone, Copy)]
struct EdgeInfo {
    lb: f64,
    near: Option<Point>,
}

/// Organic look: evolve the line like a growing thread — kept about one spacing from other
/// parts of itself and half a spacing from the outline, pulled into uncovered places, smoothed
/// without shrinking and wandering a little at random — while keeping the point spacing along
/// it (so it can grow into free space, e.g. narrow arms the cell grid could not reach). Every
/// accepted move keeps the line simple. Fixed points (start, corridors, joints) stay put.
/// Returns `None` if the result crosses itself anyway (the caller keeps the unrelaxed line).
fn relax(
    pts: &[Point],
    fixed: &[bool],
    index: &SegmentIndex,
    h: f64,
    rng: &mut Rng,
) -> Option<(Vec<Point>, Vec<bool>)> {
    let t = tune();
    let mut p: Vec<Point> = Vec::with_capacity(pts.len() * 2);
    let mut fx: Vec<bool> = Vec::with_capacity(pts.len() * 2);
    // Start with points about half the insertion length apart (corridors stay as they are).
    for i in 0..pts.len() {
        if i > 0 && !(fixed[i - 1] && fixed[i]) {
            let (a, b) = (pts[i - 1], pts[i]);
            let k = (a.dist(b) / (0.5 * t.seg_max * h)).ceil().clamp(1.0, 64.0) as usize;
            for s in 1..k {
                p.push(a.lerp(b, s as f64 / k as f64));
                fx.push(false);
            }
        }
        p.push(pts[i]);
        fx.push(fixed[i]);
    }
    let limit = (p.len() * 4).max(64);
    let sigma = t.sigma * h;
    let step_max = t.step_max * h;
    // A move can only create a crossing with a vertex within one segment plus one step of
    // the moved point (`need`; plus one step because neighbours move during a sweep). The
    // bucket grids are built once per sweep, so they are widened by one more step.
    let need = (t.seg_max + 3.0 * t.step_max) * h;
    let check_cell = need + step_max;
    // The repulsion sweep sees every vertex within sigma - step: enough to skip the check.
    let can_skip = sigma - step_max >= need;
    let edge_reach = t.edge_reach * h;
    let gap = t.edge_gap * h;
    let edge_min = t.edge_min * h;
    // Outline distances are queried every `REFRESH` sweeps and tracked as lower bounds.
    const REFRESH: usize = 3;
    let query_reach = edge_reach + (REFRESH as f64 + 1.0) * step_max;
    let mut field = Field::new(index, h);
    let probe = |field: &Field, q: Point| -> EdgeInfo {
        let c = field.clearance(q);
        if c >= query_reach {
            return EdgeInfo { lb: c, near: None };
        }
        match index.nearest(q, query_reach) {
            Some((e, d, _)) => EdgeInfo { lb: d, near: Some(e) },
            None => EdgeInfo { lb: query_reach, near: None },
        }
    };
    let mut edge: Vec<EdgeInfo> = Vec::new();
    for step in 0..t.steps + t.smooth_steps {
        let smoothing = step >= t.steps;
        if t.void > 0.0 && step % 4 == 0 && !smoothing {
            field.refresh(&p);
        }
        if step % REFRESH == 0 || edge.len() != p.len() {
            edge = p.iter().map(|&q| probe(&field, q)).collect();
        }
        let n = p.len();
        let buckets = Buckets::new(&p, sigma);
        let checks = Buckets::new(&p, check_cell);
        // Shrink-free fairing: alternate a positive and a slightly larger negative step.
        let sign = if step % 2 == 0 { 1.0 } else { -1.04 };
        // Sequential updates (alternating direction): every accepted move keeps the line
        // simple, so the result never crosses itself.
        for k in 1..n.saturating_sub(1) {
            let i = if step % 2 == 0 { k } else { n - 1 - k };
            if fx[i] {
                continue;
            }
            let q = p[i];
            let lap = (p[i - 1] + p[i + 1]) * 0.5 - q;
            // Nearest vertex at least three positions away, within the repulsion radius.
            let mut near_other = f64::INFINITY;
            let mut rep = Point::ZERO;
            buckets.near(q, |j, pj| {
                let gap = j.abs_diff(i);
                if gap <= 1 {
                    return;
                }
                let d2 = q.dist_sq(pj);
                if gap >= 3 && d2 < near_other {
                    near_other = d2;
                }
                if !smoothing && gap > t.skip && d2 < sigma * sigma && d2 > 1e-18 {
                    let d = d2.sqrt();
                    rep += (q - pj) * ((1.0 - d / sigma) * t.repel / d);
                }
            });
            let near_other = near_other.sqrt();
            let mut f = if smoothing {
                lap * (t.smooth * sign)
            } else {
                let mut f = lap * (t.fair * sign) + rep * h;
                if let Some(e) = edge[i].near {
                    let d = q.dist(e);
                    if d < edge_reach && d > 1e-9 {
                        let w = if d < gap {
                            1.0 - d / gap
                        } else {
                            -0.5 * (d - gap) / (edge_reach - gap).max(1e-9)
                        };
                        f += (q - e) * (w * t.edge * h / d);
                    }
                }
                if t.void > 0.0
                    && let Some(v) = field.nearest_void(q)
                {
                    let d = v.dist(q);
                    if d > 1e-9 {
                        f += (v - q) * (t.void * h / d);
                    }
                }
                f + Point::new(rng.signed(), rng.signed()) * (t.noise * h)
            };
            let mut len = f.length();
            if len > step_max {
                f = f * (step_max / len);
                len = step_max;
            }
            let np = q + f;
            // Stay at least `edge_min` from the outline. A step shorter than `edge_min` that
            // ends that far from it cannot have crossed it, so no inside test is needed.
            let clear = edge[i].lb - len >= edge_min || index.nearest(np, edge_min).is_none();
            let simple = if can_skip && near_other > need {
                local_ok(&p, i, np)
            } else {
                change_ok(&p, i, Some(np), &checks)
            };
            if clear && simple {
                p[i] = np;
                edge[i].lb = (edge[i].lb - len).max(edge_min);
            }
        }
        // Keep the spacing along the line: split long segments, drop crowded points (only
        // when the shortcut keeps the line simple; never two in a row).
        let checks = Buckets::new(&p, check_cell);
        let mut np: Vec<Point> = Vec::with_capacity(n + n / 8);
        let mut nf: Vec<bool> = Vec::with_capacity(n + n / 8);
        let mut ne: Vec<EdgeInfo> = Vec::with_capacity(n + n / 8);
        let mut dropped = false;
        for i in 0..n {
            if let Some(&last) = np.last() {
                let d = last.dist(p[i]);
                if d < t.seg_min * h
                    && !fx[i]
                    && i + 1 < n
                    && !dropped
                    && !nf[nf.len() - 1]
                    && change_ok(&p, i, None, &checks)
                {
                    dropped = true;
                    continue;
                }
                if d > t.seg_max * h && np.len() + n - i < limit && !(fx[i] && nf[nf.len() - 1]) {
                    let prev = ne[ne.len() - 1];
                    np.push(last.lerp(p[i], 0.5));
                    nf.push(false);
                    ne.push(EdgeInfo { lb: prev.lb.min(edge[i].lb) - 0.5 * d, near: None });
                }
            }
            dropped = false;
            np.push(p[i]);
            nf.push(fx[i]);
            ne.push(edge[i]);
        }
        p = np;
        fx = nf;
        edge = ne;
    }
    if crosses_itself(&p) { None } else { Some((p, fx)) }
}

/// `v` inside or on the triangle `a b c` (degenerate triangles contain nothing).
fn in_triangle(v: Point, a: Point, b: Point, c: Point) -> bool {
    let area = (b - a).cross(c - a);
    if area.abs() < 1e-18 {
        return false;
    }
    let d1 = (b - a).cross(v - a) * area.signum();
    let d2 = (c - b).cross(v - b) * area.signum();
    let d3 = (a - c).cross(v - c) * area.signum();
    d1 >= 0.0 && d2 >= 0.0 && d3 >= 0.0
}

/// Would moving point `i` to `to` (or removing it when `to` is `None`) keep the polyline
/// simple? The new segment(s) must not touch any segment they do not share a vertex with,
/// and the area swept by the change must contain no other vertex. `buckets` must index `p`
/// with a cell of at least the longest segment plus the move.
fn change_ok(p: &[Point], i: usize, to: Option<Point>, buckets: &Buckets) -> bool {
    let n = p.len();
    if i == 0 || i + 1 >= n {
        return false;
    }
    let (a, q, b) = (p[i - 1], p[i], p[i + 1]);
    // New segments with the vertex indices they connect (`usize::MAX` = the moved point).
    let new_segs: Vec<(Point, Point, usize, usize)> = match to {
        Some(t) => vec![(a, t, i - 1, i), (t, b, i, i + 1)],
        None => vec![(a, b, i - 1, i + 1)],
    };
    let mut ok = true;
    buckets.near(q, |j, _| {
        if !ok {
            return;
        }
        if j + 1 < i || j > i + 1 {
            let v = p[j];
            let swept = match to {
                Some(t) => in_triangle(v, a, q, t) || in_triangle(v, q, t, b),
                None => in_triangle(v, a, q, b),
            };
            if swept {
                ok = false;
                return;
            }
        }
        // Segments (j-1, j) and (j, j+1).
        for s in [j.wrapping_sub(1), j] {
            if s >= n - 1 || s == i - 1 || s == i {
                continue; // the segments being replaced
            }
            let (c, d) = (p[s], p[s + 1]);
            for &(x, y, u, w) in &new_segs {
                if s == u || s + 1 == u || s == w || s + 1 == w {
                    continue; // shares a vertex
                }
                if segment_intersection(x, y, c, d).is_some() {
                    ok = false;
                    return;
                }
            }
        }
    });
    ok
}

/// [`change_ok`] for a move of point `i` to `to` when every vertex three or more positions
/// away is out of reach: only vertices i ± 2 and the segments touching them can interfere.
fn local_ok(p: &[Point], i: usize, to: Point) -> bool {
    let n = p.len();
    if i == 0 || i + 1 >= n {
        return false;
    }
    let (a, q, b) = (p[i - 1], p[i], p[i + 1]);
    for j in [i.wrapping_sub(2), i + 2] {
        if j < n && (in_triangle(p[j], a, q, to) || in_triangle(p[j], q, to, b)) {
            return false;
        }
    }
    let hit =
        |s: usize, x: Point, y: Point| s + 1 < n && segment_intersection(x, y, p[s], p[s + 1]).is_some();
    // (i-3, i-2) and (i+2, i+3) against both new segments; (i-2, i-1) against the second,
    // (i+1, i+2) against the first (the others share a vertex).
    if i >= 3 && (hit(i - 3, a, to) || hit(i - 3, to, b)) {
        return false;
    }
    if i >= 2 && hit(i - 2, to, b) {
        return false;
    }
    if hit(i + 1, a, to) {
        return false;
    }
    !(hit(i + 2, a, to) || hit(i + 2, to, b))
}

/// True if two non-adjacent segments of the polyline cross (touching end points and
/// collinear overlaps such as corridors sewn out and back do not count).
pub(crate) fn crosses_itself(pts: &[Point]) -> bool {
    if pts.len() < 4 {
        return false;
    }
    let segs: Vec<(Point, Point)> = pts.windows(2).map(|w| (w[0], w[1])).collect();
    let idx = SegmentIndex::new(segs.clone());
    segs.iter().enumerate().any(|(i, (a, b))| {
        idx.crossings(*a, *b).iter().any(|c| {
            let (s0, s1) = segs[c.segment];
            // Nearly parallel pairs are overlaps (corridors sewn out and back), not crossings.
            let par = (*b - *a).cross(s1 - s0).abs() <= 1e-9 * a.dist(*b) * s0.dist(s1);
            !par && c.segment.abs_diff(i) > 1 && c.t > 1e-6 && c.t < 1.0 - 1e-6 && {
                let u = kasnak_geom::polyline::closest_point_on_segment(c.point, s0, s1).1;
                u > 1e-6 && u < 1.0 - 1e-6
            }
        })
    })
}

/// Stipple the polygons; the line starts near `start`. The wandering centre line is built
/// first and then drawn with the run `style` (plain / bean today).
fn stipple(
    polys: &[Polygon],
    spacing: f64,
    length: f64,
    style: &Style,
    start: Option<Point>,
    seed: u64,
    min_stitch: f64,
) -> Result<Plan> {
    let area = kasnak_geom::polygon::area(polys);
    let repeats = match style {
        Style::Plain { repeats } => *repeats as f64,
        _ => 3.0,
    };
    if area / (spacing * length) * repeats > MAX_POINTS {
        return Err(Error::Invalid("stipple would need too many stitches".into()));
    }
    let mut rng = Rng::new(seed, SALT);
    let theta = rng.range(0.0, std::f64::consts::FRAC_PI_2);
    let frame = Frame::new(theta);
    let local = rotate_polygons(polys, -theta);
    let b = kasnak_geom::polygon::bounds(&local);
    if b.is_empty() {
        return Ok(Plan::new());
    }
    let h = spacing;
    // Cell centres on the lattice x = (m + px)·h, y = (k + py)·h (random offsets).
    let (px, py) = (rng.f64(), rng.f64());
    let i0 = (b.min.x / h - px).floor() as i64 - 1;
    let j0 = (b.min.y / h - py).floor() as i64 - 1;
    let i1 = (b.max.x / h - px).ceil() as i64 + 1;
    let j1 = (b.max.y / h - py).ceil() as i64 + 1;
    let (nx, ny) = ((i1 - i0 + 1).max(1) as usize, (j1 - j0 + 1).max(1) as usize);
    if nx.saturating_mul(ny) > MAX_CELLS {
        return Err(Error::Invalid("stipple would need too many stitches".into()));
    }
    let index = SegmentIndex::from_polygons(polys);
    let mut grid = Grid {
        nx,
        ny,
        h,
        frame,
        c0: Point::new((i0 as f64 + px) * h, (j0 as f64 + py) * h),
        class: vec![OUTSIDE; nx * ny],
        next: vec![NONE; nx * ny],
        prev: vec![NONE; nx * ny],
        index: &index,
    };
    // 1. Cells, 2. tree loops, 3. growth and extra loops.
    classify(&local, &mut grid, py, j0);
    tree_loops(&mut grid, &mut rng);
    let mut stack: Vec<u32> = (0..grid.next.len() as u32).filter(|&c| !grid.free(c)).collect();
    rng.shuffle(&mut stack);
    grid.grow(&mut stack, &mut rng);
    seed_loops(&mut grid, &mut rng);
    // 4. Joining.
    let (loop_of, sizes, starts) = label_loops(&grid);
    if sizes.is_empty() {
        return Ok(Plan::new());
    }
    let mut dsu = Dsu::new(sizes);
    merge_touching(&mut grid, &loop_of, &mut dsu);
    let n_loops = starts.len();
    let mut roots: Vec<u32> = (0..n_loops as u32).filter(|&l| dsu.find(l) == l).collect();
    let mut corridors: Vec<Corridor> = Vec::new();
    let mut attached: HashMap<u32, Vec<usize>> = HashMap::new();
    let mut blocked = vec![false; grid.next.len()];
    let mut parent = vec![NONE; grid.next.len()];
    let mut in_group = vec![false; n_loops];
    let mut cur = start;
    let linker = Linker::new(polys);
    let mut plan = Plan::new();
    while !roots.is_empty() {
        // Main loop of the next island: nearest to the current position (or the largest);
        // loops behind narrow necks join it through corridors.
        let (main, start_cell) = nearest_loop(&grid, &loop_of, &mut dsu, &roots, n_loops, cur);
        in_group.iter_mut().for_each(|g| *g = false);
        in_group[main as usize] = true;
        roots.retain(|&r| r != main);
        while corridors.len() < MAX_CORRIDORS && !roots.is_empty() {
            let Some(c) = find_corridor(&grid, &loop_of, &mut dsu, &in_group, &blocked, &mut parent) else {
                break;
            };
            let r = dsu.find(loop_of[c.to as usize]);
            in_group[r as usize] = true;
            roots.retain(|&x| x != r);
            for &p in &c.path {
                blocked[p as usize] = true;
            }
            attached.entry(c.from).or_default().push(corridors.len());
            corridors.push(c);
        }
        // 5. Shape: warp, round, relax.
        let mut seq: Vec<(u32, bool)> = Vec::new();
        emit(&grid, start_cell, &attached, &corridors, &mut seq, 0);
        let raw: Vec<Point> = seq.iter().map(|&(c, _)| grid.pos(c)).collect();
        let mut fixed: Vec<bool> = seq.iter().map(|&(_, f)| f).collect();
        let warp = Warp::new(&mut rng, h);
        // Every point is warped (fixed ones too): the warp is one-to-one only as a whole, and
        // identical points (corridors sewn out and back) stay identical.
        let mut pts: Vec<Point> = raw.iter().map(|&q| warp.apply(q, &index)).collect();
        for _ in 0..2 {
            (pts, fixed) = round_corners(&pts, &fixed, &index, h);
        }
        let raw_fixed: Vec<bool> = seq.iter().map(|&(_, f)| f).collect();
        let (mut line, mut line_fixed) = match relax(&pts, &fixed, &index, h, &mut rng) {
            Some(l) => l,
            None if !crosses_itself(&pts) => (pts, fixed),
            None => (raw, raw_fixed),
        };
        if line.len() < 2 {
            continue;
        }
        if plan.is_empty()
            && let Some(e) = start
            && e.dist(line[0]) > 1e-6
            && e.dist(line[0]) <= 3.0 * h
            && linker.inside(e, line[0])
        {
            line.insert(0, e);
            line_fixed.insert(0, true);
        }
        // 6. Draw the centre line in the run style.
        // Draw in parts split at the fixed points (joints, corridors), so a corridor sewn out
        // and back gets the same needle points both ways.
        let mut sewn: Vec<Point> = Vec::new();
        let mut from = 0;
        for i in 1..line.len() {
            if line_fixed[i] || i + 1 == line.len() {
                let part = styled_points(&line[from..=i], false, style, length, min_stitch, &mut rng);
                let skip =
                    usize::from(sewn.last().is_some_and(|l| part.first().is_some_and(|f| f.dist(*l) < 1e-9)));
                sewn.extend_from_slice(&part[skip.min(part.len())..]);
                from = i;
            }
        }
        if sewn.len() < 2 {
            continue;
        }
        let link = match plan.end() {
            Some(a) => linker.link(a, sewn[0], 2.0 * h),
            None => Link::Jump,
        };
        cur = sewn.last().copied();
        plan.push(link, sewn);
    }
    Ok(plan)
}

// The root (among `roots`) with a loop cell nearest to `p` (or the largest root when `p` is
/// unknown), and that cell.
fn nearest_loop(
    grid: &Grid,
    loop_of: &[u32],
    dsu: &mut Dsu,
    roots: &[u32],
    n_loops: usize,
    p: Option<Point>,
) -> (u32, u32) {
    let mut open = vec![false; n_loops];
    for &r in roots {
        open[r as usize] = true;
    }
    let mut best: Option<(f64, u32, u32)> = None;
    for c in 0..grid.next.len() as u32 {
        if grid.free(c) {
            continue;
        }
        let r = dsu.find(loop_of[c as usize]);
        if !open[r as usize] {
            continue;
        }
        let score = match p {
            Some(q) => grid.pos(c).dist(q),
            None => -(dsu.size[r as usize] as f64),
        };
        if best.is_none_or(|b| score < b.0) {
            best = Some((score, r, c));
        }
    }
    best.map_or((roots[0], 0), |b| (b.1, b.2))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crossing_detection() {
        let pts = vec![
            Point::new(0.0, 0.0),
            Point::new(1.0, 0.0),
            Point::new(2.0, 0.0),
            Point::new(2.0, 1.0),
            Point::new(1.0, 1.0),
            Point::new(1.0, -1.0),
        ];
        assert!(!crosses_itself(&pts)); // through a vertex only
        let pts3 = vec![
            Point::new(0.0, 0.0),
            Point::new(2.0, 0.0),
            Point::new(2.0, 1.0),
            Point::new(1.5, 1.0),
            Point::new(1.5, -1.0),
        ];
        assert!(crosses_itself(&pts3));
        let pts2 =
            vec![Point::new(0.0, 0.0), Point::new(1.0, 0.0), Point::new(2.0, 0.0), Point::new(3.0, 0.0)];
        assert!(!crosses_itself(&pts2));
    }
}
