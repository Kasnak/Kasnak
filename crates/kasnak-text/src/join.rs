//! Connections between running-stitch letters (D-64): fewer cuts in run and hollow-outline
//! lettering.
//!
//! Satin letters cover their own travel, but running-stitch letters are thin lines, so before
//! D-64 every letter gap was a jump and a cut. Now, between consecutive letters (and the
//! detached pieces of a letter, e.g. the dot of an i) sewn in the same thread:
//!
//! 1. the needle runs back along the letter it has just sewn (over its own stitches, hidden)
//!    to the point `P` from which the next letter is reached best;
//! 2. it crosses the gap to `Q` on the next letter in one short run along the baseline (the only
//!    stitches on bare fabric; `P` and `Q` lie within [`BASELINE_BAND`] × the cap height of the
//!    baseline, so letters are never joined across their middle);
//! 3. it runs along the next letter's lines (sewn over later, hidden) to that letter's start —
//!    or, for a hollow piece, the piece simply starts at `Q`.
//!
//! `P` and `Q` minimise `0.25 · (retrace + forward) + 2 · crossing + 1.0 · (height of P and Q
//! above the baseline)`, so crossings stay short and low (on the baseline, as a digitizer would
//! join script-less lettering). A gap whose shortest crossing exceeds [`MAX_CROSSING_MM`] is
//! left to the planner (jump and cut).
//!
//! Hollow pieces are materialised here (`hollow::materialise`) with the start chosen by the
//! connection; retracing a hollow piece reuses its needle points.

use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap};

use kasnak_core::{Affine, Object, Path, Point, Shape, StitchKind, Underlay};

/// Longest crossing between two letters that is sewn; longer gaps are cut (D-64).
pub const MAX_CROSSING_MM: f64 = 10.0;
/// Crossing points lie at most this fraction of the cap height above the baseline.
pub const BASELINE_BAND: f64 = 0.12;
/// Spacing of graph nodes along letter lines (mm).
const NODE_STEP: f64 = 0.5;
/// Cost per mm a crossing point lies above the baseline (crossings stay low).
const HEIGHT_COST: f64 = 1.0;
/// Stitch length of hidden travel along letter lines (mm).
const TRAVEL_STITCH_MM: f64 = 1.5;

/// One sewing unit: a running-stitch letter (its objects) or a hollow piece.
pub(crate) struct Unit {
    /// Objects in sewing order (text-local); for a hollow piece, one placeholder object whose
    /// path holds the rings.
    pub objects: Vec<Object>,
    /// `Some(passes)`: the unit is an unmaterialised hollow piece.
    pub hollow: Option<u8>,
    /// Letter frame (origin on the baseline, y down) → text-local.
    pub frame: Affine,
    /// Stitch length of crossings into this unit (mm).
    pub step: f64,
    /// Running-stitch lettering that may be connected.
    pub joinable: bool,
    /// Crossings start and end at most this high above the baseline (mm): letters are joined
    /// along the baseline only, never across their middle.
    pub band: f64,
}

#[derive(PartialEq)]
struct Item(f64, usize);
impl Eq for Item {}
impl PartialOrd for Item {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Item {
    fn cmp(&self, o: &Self) -> Ordering {
        o.0.total_cmp(&self.0)
    }
}

/// Points of a unit's lines as a graph.
struct Graph {
    pts: Vec<Point>,
    adj: Vec<Vec<usize>>,
}

impl Graph {
    fn new() -> Graph {
        Graph { pts: Vec::new(), adj: Vec::new() }
    }

    /// Node at `p` (merged with an existing node closer than 0.02 mm).
    fn node(&mut self, p: Point, grid: &mut HashMap<(i64, i64), Vec<usize>>) -> usize {
        let key = ((p.x / 0.02).round() as i64, (p.y / 0.02).round() as i64);
        for dx in -1..=1 {
            for dy in -1..=1 {
                if let Some(ids) = grid.get(&(key.0 + dx, key.1 + dy)) {
                    for &i in ids {
                        if self.pts[i].dist(p) < 0.02 {
                            return i;
                        }
                    }
                }
            }
        }
        self.pts.push(p);
        self.adj.push(Vec::new());
        let i = self.pts.len() - 1;
        grid.entry(key).or_default().push(i);
        i
    }

    fn link(&mut self, a: usize, b: usize) {
        if a != b && !self.adj[a].contains(&b) {
            self.adj[a].push(b);
            self.adj[b].push(a);
        }
    }

    /// Add a polyline, with nodes about every [`NODE_STEP`] (or exactly at its points).
    fn add_line(
        &mut self,
        pts: &[Point],
        closed: bool,
        dense: bool,
        grid: &mut HashMap<(i64, i64), Vec<usize>>,
    ) {
        let mut seq: Vec<Point> = Vec::new();
        let n = pts.len();
        let segs = if closed { n } else { n.saturating_sub(1) };
        for i in 0..segs {
            let (a, b) = (pts[i], pts[(i + 1) % n]);
            let k = if dense { ((a.dist(b) / NODE_STEP).ceil() as usize).max(1) } else { 1 };
            for j in 0..k {
                seq.push(a.lerp(b, j as f64 / k as f64));
            }
        }
        if !closed && let Some(&l) = pts.last() {
            seq.push(l);
        }
        let ids: Vec<usize> = seq.iter().map(|&p| self.node(p, grid)).collect();
        for w in ids.windows(2) {
            self.link(w[0], w[1]);
        }
        if closed && ids.len() > 2 {
            self.link(ids[ids.len() - 1], ids[0]);
        }
    }

    fn nearest(&self, p: Point) -> Option<usize> {
        (0..self.pts.len()).min_by(|&a, &b| self.pts[a].dist_sq(p).total_cmp(&self.pts[b].dist_sq(p)))
    }

    /// Distances and back pointers from `src`.
    fn dijkstra(&self, src: usize) -> (Vec<f64>, Vec<usize>) {
        let n = self.pts.len();
        let mut dist = vec![f64::INFINITY; n];
        let mut prev = vec![usize::MAX; n];
        let mut heap = BinaryHeap::new();
        dist[src] = 0.0;
        heap.push(Item(0.0, src));
        while let Some(Item(d, u)) = heap.pop() {
            if d > dist[u] {
                continue;
            }
            for &v in &self.adj[u] {
                let nd = d + self.pts[u].dist(self.pts[v]);
                if nd < dist[v] {
                    dist[v] = nd;
                    prev[v] = u;
                    heap.push(Item(nd, v));
                }
            }
        }
        (dist, prev)
    }

    /// Path from the Dijkstra source to `to` (source first).
    fn path(&self, prev: &[usize], to: usize) -> Vec<Point> {
        let mut out = vec![self.pts[to]];
        let mut cur = to;
        let mut guard = 0;
        while prev[cur] != usize::MAX && guard <= self.pts.len() {
            cur = prev[cur];
            out.push(self.pts[cur]);
            guard += 1;
        }
        out.reverse();
        out
    }
}

/// Rings of a hollow unit's placeholder object.
fn rings(u: &Unit) -> Vec<Vec<Point>> {
    match u.objects.first().map(|o| &o.shape) {
        Some(Shape::Path { path }) => crate::hollow::rings_of(path),
        _ => Vec::new(),
    }
}

/// Lines (polylines, closed?) of a running-stitch unit.
fn lines(u: &Unit) -> Vec<(Vec<Point>, bool)> {
    let mut out = Vec::new();
    for o in &u.objects {
        if let Shape::Path { path } = &o.shape {
            for pl in path.flatten(0.05) {
                if pl.points.len() >= 2 {
                    out.push((pl.points, pl.closed));
                }
            }
        }
    }
    out
}

/// Where the needle leaves a running-stitch unit: the end of its last line (a closed line
/// ends at its start).
fn exit_of(u: &Unit) -> Option<Point> {
    let o = u.objects.last()?;
    let Shape::Path { path } = &o.shape else { return None };
    let sp = path.subpaths.last()?;
    if sp.closed { sp.nodes.first().map(|n| n.p) } else { sp.nodes.last().map(|n| n.p) }
}

fn entry_of(u: &Unit) -> Option<Point> {
    let o = u.objects.first()?;
    let Shape::Path { path } = &o.shape else { return None };
    path.subpaths.first()?.nodes.first().map(|n| n.p)
}

/// Height above a unit's baseline (mm, ≥ 0); `inv` maps text-local to the letter frame.
fn height(inv: &Affine, p: Point) -> f64 {
    (-inv.apply(p).y).max(0.0)
}

/// Default start of a hollow piece: the outer point lowest and furthest left in its frame.
fn default_start(outer: &[Point], frame: &Affine) -> usize {
    let inv = frame.inverse().unwrap_or(Affine::IDENTITY);
    (0..outer.len())
        .min_by(|&a, &b| {
            let (pa, pb) = (inv.apply(outer[a]), inv.apply(outer[b]));
            (pa.x - 2.0 * pa.y).total_cmp(&(pb.x - 2.0 * pb.y))
        })
        .unwrap_or(0)
}

/// Resample a polyline so no stitch is longer than `step` (corners kept).
fn stitches_along(pts: &[Point], step: f64) -> Vec<Point> {
    if pts.len() < 2 {
        return pts.to_vec();
    }
    let mut out = kasnak_geom::resample(pts, false, step, 30.0);
    out.dedup_by(|a, b| a.dist(*b) < 1e-6);
    out
}

/// A connection from unit `a` (needle at `exit`) to unit `b`: travel points and, for a hollow
/// `b`, the outer index it starts at.
fn connection(
    a: &Unit,
    exit: Point,
    a_outer: Option<&[Point]>,
    b: &Unit,
) -> Option<(Vec<Point>, Option<usize>)> {
    // Graph of `a` and distances from its exit.
    let mut ga = Graph::new();
    let mut grid = HashMap::new();
    match a_outer {
        Some(outer) => ga.add_line(outer, true, false, &mut grid),
        None => {
            for (l, closed) in lines(a) {
                ga.add_line(&l, closed, true, &mut grid);
            }
        }
    }
    let e = ga.nearest(exit)?;
    let (da, pa) = ga.dijkstra(e);
    // Candidates on `b`: (point, forward distance, node / outer index).
    let b_rings = (b.hollow.is_some()).then(|| rings(b));
    let mut gb = Graph::new();
    let mut grid_b = HashMap::new();
    let (cands, pb): (Vec<(Point, f64, usize)>, Vec<usize>) = match &b_rings {
        Some(r) => {
            let outer = r.first()?;
            (outer.iter().enumerate().map(|(i, &p)| (p, 0.0, i)).collect(), Vec::new())
        }
        None => {
            for (l, closed) in lines(b) {
                gb.add_line(&l, closed, true, &mut grid_b);
            }
            let s = gb.nearest(entry_of(b)?)?;
            let (d, p) = gb.dijkstra(s);
            ((0..gb.pts.len()).filter(|&i| d[i].is_finite()).map(|i| (gb.pts[i], d[i], i)).collect(), p)
        }
    };
    let (inv_a, inv_b) =
        (a.frame.inverse().unwrap_or(Affine::IDENTITY), b.frame.inverse().unwrap_or(Affine::IDENTITY));
    let hb: Vec<f64> = cands.iter().map(|c| height(&inv_b, c.0)).collect();
    let mut best: Option<(f64, usize, usize)> = None;
    for (i, &p) in ga.pts.iter().enumerate() {
        if !da[i].is_finite() {
            continue;
        }
        let ha = height(&inv_a, p);
        if ha > a.band {
            continue;
        }
        let base = 0.25 * da[i] + HEIGHT_COST * ha;
        for (k, &(q, fwd, _)) in cands.iter().enumerate() {
            let cross = p.dist(q);
            if cross > MAX_CROSSING_MM || hb[k] > b.band {
                continue;
            }
            let c = base + 0.25 * fwd + 2.0 * cross + HEIGHT_COST * hb[k];
            if best.is_none_or(|b| c < b.0) {
                best = Some((c, i, k));
            }
        }
    }
    let (_, i, k) = best?;
    let (q, _, node) = cands[k];
    // Back along `a` (its own holes for a hollow piece), across, then along `b`.
    let back = ga.path(&pa, i);
    let mut pts: Vec<Point> = if a_outer.is_some() { back } else { stitches_along(&back, TRAVEL_STITCH_MM) };
    let p = *pts.last()?;
    let n = ((p.dist(q) / (crate::hollow::MAX_STITCH_FACTOR * b.step)).ceil() as usize).max(1);
    for t in 1..=n {
        pts.push(p.lerp(q, t as f64 / n as f64));
    }
    let start = match &b_rings {
        Some(_) => Some(node),
        None => {
            let mut fwd = gb.path(&pb, node);
            fwd.reverse();
            let fwd = stitches_along(&fwd, TRAVEL_STITCH_MM);
            pts.extend(fwd.into_iter().skip(1));
            None
        }
    };
    pts.dedup_by(|a, b| a.dist(*b) < 1e-6);
    Some((pts, start))
}

/// Connect the units (in sewing order) and materialise hollow pieces. `travel` builds a
/// travel object from needle points and the label of the unit it leads to.
pub(crate) fn connect(units: Vec<Unit>, travel: &dyn Fn(Vec<Point>, &Object) -> Object) -> Vec<Object> {
    let mut out = Vec::new();
    let mut next_start: Option<usize> = None;
    for k in 0..units.len() {
        let u = &units[k];
        let start = next_start.take();
        // Materialise this unit and note where the needle leaves it.
        let (exit, outer) = match u.hollow {
            Some(passes) => {
                let r = rings(u);
                let Some(outer) = r.first().cloned() else { continue };
                let s = start.unwrap_or_else(|| default_start(&outer, &u.frame));
                let pts = crate::hollow::materialise(&r, passes, s, u.step);
                let mut o = u.objects[0].clone();
                o.shape = Shape::Path { path: Path::polyline(&pts, false) };
                o.stitch = StitchKind::Manual;
                out.push(o);
                (outer.get(s % outer.len().max(1)).copied(), Some(outer))
            }
            None => {
                out.extend(u.objects.iter().cloned());
                (exit_of(u), None)
            }
        };
        let Some(next) = units.get(k + 1) else { break };
        let same_thread = u.objects.last().map(|o| o.thread) == next.objects.first().map(|o| o.thread);
        if !(u.joinable && next.joinable && same_thread) {
            continue;
        }
        let Some(exit) = exit else { continue };
        if let Some((pts, s)) = connection(u, exit, outer.as_deref(), next)
            && pts.len() >= 2
            && let Some(first) = next.objects.first()
        {
            out.push(travel(pts, first));
            next_start = s;
        }
    }
    out
}

/// A hidden travel object through `pts` (manual needle points), settings from `like`.
pub(crate) fn travel_object(pts: Vec<Point>, like: &Object) -> Object {
    let label = like.name.trim_end_matches(crate::TRAVEL_SUFFIX).trim_end();
    let mut o =
        Object::new(Shape::Path { path: Path::polyline(&pts, false) }, StitchKind::Manual, like.thread)
            .with_name(format!("{label} {}", crate::TRAVEL_SUFFIX));
    o.transform = like.transform;
    o.underlay = Underlay::None;
    o.locks = like.locks.clone();
    o.locks.tie_in = false;
    o.locks.tie_off = false;
    o.visible = like.visible;
    o
}
