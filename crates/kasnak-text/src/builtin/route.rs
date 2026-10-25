//! Sewing route inside one glyph: stroke order, stroke direction and hidden travel.
//!
//! A satin column with the lettering underlay goes out along its centre line (underlay)
//! and comes back with the top stitches, so it **returns** to its start; a running stitch
//! (or a column without a returning underlay) ends at the **far** end. The router knows
//! this "parity" and searches the order and direction of the strokes that need the fewest
//! pen-up moves. Where the next stroke does not start where the pen is, the pen may
//! *travel* along the centre lines of strokes that are sewn **later** (their satin covers
//! the travel run), found with a shortest path on the stroke network. Only parts that are
//! really detached (accents, dots) are left to jumps.
//!
//! The search is an exact dynamic programme over (sewn set, last stroke, direction), so
//! it is limited to [`MAX_ROUTED_STROKES`] strokes (glyphs have at most about eight).

use std::collections::{BinaryHeap, HashMap};

use kasnak_core::Point;

use super::dsl::Stroke;

/// Glyphs with more strokes skip the exact search (they are split and routed depth-first).
pub(crate) const MAX_ROUTED_STROKES: usize = 12;
/// Split glyphs with at most this many pieces are also searched exactly.
const MAX_EXACT_PIECES: usize = 9;
/// Points closer than this (font units) are the same node of the stroke network.
const NODE_TOL: f64 = 4.0;
/// Cost of a pen-up move between strokes (jump / trim), in font units.
const JUMP_COST: f64 = 1000.0;
/// Cost factor of hidden travel length.
const TRAVEL_WEIGHT: f64 = 0.5;
/// Preference for entering a glyph near its bottom-left and leaving near its bottom-right.
const START_WEIGHT: f64 = 0.1;
const END_WEIGHT: f64 = 0.05;

/// Where a stroke's stitching ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Parity {
    /// Back at its start (satin over a centre-run underlay; every closed loop).
    Return,
    /// At its other end (running stitch; satin with a non-returning underlay).
    Far,
}

/// One stroke in sewing order.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Step {
    pub stroke: usize,
    /// Sew the stroke from its end towards its start.
    pub reversed: bool,
    /// Hidden travel (font units) from the previous step's exit to this stroke's entry,
    /// along strokes not sewn yet. Empty: the pen is already there, or a jump is needed.
    pub travel: Vec<Point>,
}

/// The sewing route of a glyph.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Route {
    /// Steps refer to `split.strokes` when the strokes had to be split, else to the glyph's.
    pub steps: Vec<Step>,
    pub split: Option<Split>,
}

/// Strokes split at junctions / crossings, with their end extensions.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Split {
    pub strokes: Vec<Stroke>,
    pub ext: Vec<[f64; 2]>,
    /// Index of the original stroke every piece was cut from.
    pub origin: Vec<usize>,
}

/// How the route of a glyph was found: enough to rebuild it exactly without the search
/// (stored in `.kasfont` files, so the first use of a converted font is fast).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RoutePlan {
    /// Strokes in authored order (no route found).
    Authored,
    /// Exact search over the whole strokes: `(stroke, reversed)` in sewing order.
    Whole(Vec<(usize, bool)>),
    /// Strokes split at junctions, exact search over the pieces.
    SplitSearch(Vec<(usize, bool)>),
    /// Strokes split at junctions, depth-first walk.
    SplitWalk,
}

impl Route {
    /// Authored order and direction, no travel.
    fn authored(n: usize) -> Route {
        Route {
            steps: (0..n).map(|stroke| Step { stroke, reversed: false, travel: Vec::new() }).collect(),
            split: None,
        }
    }
}

struct Edge {
    a: usize,
    b: usize,
    stroke: usize,
    len: f64,
    /// Polyline from node `a` to node `b`.
    pts: Vec<Point>,
}

/// Network of stroke centre lines: nodes at stroke ends, junctions and crossings.
struct Network {
    nodes: Vec<Point>,
    edges: Vec<Edge>,
    adj: Vec<Vec<usize>>,
    /// Start and end node of every stroke.
    ends: Vec<[usize; 2]>,
    /// Interior arc lengths (on `flatten(1.0)`) of every stroke where other strokes join or
    /// cross it: the places where it can be split.
    cuts: Vec<Vec<f64>>,
}

fn cumulative(poly: &[Point]) -> Vec<f64> {
    let mut acc = 0.0;
    let mut out = Vec::with_capacity(poly.len());
    out.push(0.0);
    for w in poly.windows(2) {
        acc += w[0].dist(w[1]);
        out.push(acc);
    }
    out
}

/// Closest point of a polyline: (distance, arc length, point).
fn project(poly: &[Point], cum: &[f64], p: Point) -> Option<(f64, f64, Point)> {
    let mut best: Option<(f64, f64, Point)> = None;
    for (i, w) in poly.windows(2).enumerate() {
        let d = w[1] - w[0];
        let len2 = d.dot(d);
        let t = if len2 > 1e-12 { ((p - w[0]).dot(d) / len2).clamp(0.0, 1.0) } else { 0.0 };
        let q = w[0] + d * t;
        let dist = q.dist(p);
        if best.is_none_or(|b| dist < b.0) {
            best = Some((dist, cum[i] + (cum[i + 1] - cum[i]) * t, q));
        }
    }
    best
}

/// Points of `poly` between arc lengths `u0 < u1` (end points interpolated).
fn slice(poly: &[Point], cum: &[f64], u0: f64, u1: f64) -> Vec<Point> {
    let at = |u: f64| -> Point {
        let i = cum.partition_point(|&c| c <= u).clamp(1, poly.len() - 1);
        let seg = cum[i] - cum[i - 1];
        let t = if seg > 1e-12 { ((u - cum[i - 1]) / seg).clamp(0.0, 1.0) } else { 0.0 };
        poly[i - 1].lerp(poly[i], t)
    };
    let mut out = vec![at(u0)];
    for (i, &c) in cum.iter().enumerate() {
        if c > u0 + 1e-9 && c < u1 - 1e-9 {
            out.push(poly[i]);
        }
    }
    out.push(at(u1));
    out
}

/// Intersections of two polylines: arc lengths on the first one with the points.
fn crossings(pa: &[Point], ca: &[f64], pb: &[Point]) -> Vec<(f64, Point)> {
    let mut out = Vec::new();
    for (i, a) in pa.windows(2).enumerate() {
        let r = a[1] - a[0];
        for b in pb.windows(2) {
            let s = b[1] - b[0];
            let den = r.cross(s);
            if den.abs() < 1e-12 {
                continue;
            }
            let qp = b[0] - a[0];
            let t = qp.cross(s) / den;
            let u = qp.cross(r) / den;
            if (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u) {
                out.push((ca[i] + (ca[i + 1] - ca[i]) * t, a[0] + r * t));
            }
        }
    }
    out
}

impl Network {
    fn build(strokes: &[Stroke]) -> Network {
        let polys: Vec<Vec<Point>> = strokes.iter().map(|s| s.flatten(1.0)).collect();
        let cums: Vec<Vec<f64>> = polys.iter().map(|p| cumulative(p)).collect();
        // Key points (arc length, point) along every stroke.
        let mut keys: Vec<Vec<(f64, Point)>> = polys
            .iter()
            .zip(&cums)
            .map(|(p, c)| vec![(0.0, p[0]), (c[c.len() - 1], p[p.len() - 1])])
            .collect();
        for k in 0..strokes.len() {
            if polys[k].len() < 2 {
                continue;
            }
            for m in 0..strokes.len() {
                if m == k || polys[m].len() < 2 {
                    continue;
                }
                for end in [polys[m][0], polys[m][polys[m].len() - 1]] {
                    if let Some((d, u, q)) = project(&polys[k], &cums[k], end)
                        && d <= NODE_TOL
                    {
                        keys[k].push((u, q));
                    }
                }
                keys[k].extend(crossings(&polys[k], &cums[k], &polys[m]));
            }
        }
        let mut nodes: Vec<Point> = Vec::new();
        let node_of = |p: Point, nodes: &mut Vec<Point>| -> usize {
            if let Some(i) = nodes.iter().position(|n| n.dist(p) <= NODE_TOL) {
                i
            } else {
                nodes.push(p);
                nodes.len() - 1
            }
        };
        let mut edges = Vec::new();
        let mut ends = Vec::with_capacity(strokes.len());
        let mut cuts = Vec::with_capacity(strokes.len());
        for (k, poly) in polys.iter().enumerate() {
            let start = node_of(poly[0], &mut nodes);
            let end = node_of(poly[poly.len() - 1], &mut nodes);
            ends.push([start, end]);
            let mut stroke_cuts: Vec<f64> = Vec::new();
            if poly.len() < 2 {
                cuts.push(stroke_cuts);
                continue;
            }
            let total = cums[k][cums[k].len() - 1];
            let mut ks = std::mem::take(&mut keys[k]);
            ks.sort_by(|a, b| a.0.total_cmp(&b.0));
            let tagged: Vec<(f64, usize)> = ks.iter().map(|&(u, p)| (u, node_of(p, &mut nodes))).collect();
            let mut prev = tagged[0];
            for &(u, n) in &tagged[1..] {
                if n != prev.1 && u - prev.0 > 1e-6 {
                    edges.push(Edge {
                        a: prev.1,
                        b: n,
                        stroke: k,
                        len: u - prev.0,
                        pts: slice(poly, &cums[k], prev.0, u),
                    });
                    prev = (u, n);
                } else if n == prev.1 {
                    prev = (u, n);
                }
                // Interior nodes: where the stroke could be split.
                if u > NODE_TOL
                    && u < total - NODE_TOL
                    && n != start
                    && n != end
                    && stroke_cuts.last().is_none_or(|&c| u - c > NODE_TOL)
                {
                    stroke_cuts.push(u);
                }
            }
            cuts.push(stroke_cuts);
        }
        let mut adj = vec![Vec::new(); nodes.len()];
        for (i, e) in edges.iter().enumerate() {
            adj[e.a].push(i);
            adj[e.b].push(i);
        }
        Network { nodes, edges, adj, ends, cuts }
    }

    /// Shortest path between two nodes using only edges of strokes in `allowed` (bit set).
    fn travel(&self, from: usize, to: usize, allowed: u32) -> Option<(f64, Vec<Point>)> {
        #[derive(PartialEq)]
        struct Item(f64, usize);
        impl Eq for Item {}
        impl PartialOrd for Item {
            fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> {
                Some(self.cmp(o))
            }
        }
        impl Ord for Item {
            fn cmp(&self, o: &Self) -> std::cmp::Ordering {
                o.0.total_cmp(&self.0)
            }
        }
        let n = self.nodes.len();
        let mut dist = vec![f64::INFINITY; n];
        let mut via: Vec<Option<usize>> = vec![None; n];
        let mut heap = BinaryHeap::new();
        dist[from] = 0.0;
        heap.push(Item(0.0, from));
        while let Some(Item(d, v)) = heap.pop() {
            if d > dist[v] {
                continue;
            }
            if v == to {
                break;
            }
            for &ei in &self.adj[v] {
                let e = &self.edges[ei];
                if allowed & (1 << e.stroke) == 0 {
                    continue;
                }
                let w = if e.a == v { e.b } else { e.a };
                let nd = d + e.len;
                if nd < dist[w] {
                    dist[w] = nd;
                    via[w] = Some(ei);
                    heap.push(Item(nd, w));
                }
            }
        }
        if !dist[to].is_finite() {
            return None;
        }
        // Rebuild the polyline from `from` to `to`.
        let mut pieces: Vec<Vec<Point>> = Vec::new();
        let mut v = to;
        while v != from {
            let ei = via[v]?;
            let e = &self.edges[ei];
            let mut pts = e.pts.clone();
            if e.a == v {
                // Stored a -> b and we arrived at `v` = a: walk it b -> a.
                pts.reverse();
                v = e.b;
            } else {
                v = e.a;
            }
            pieces.push(pts);
        }
        let mut out: Vec<Point> = Vec::new();
        for piece in pieces.into_iter().rev() {
            for p in piece {
                if out.last().is_none_or(|q| q.dist(p) > 1e-9) {
                    out.push(p);
                }
            }
        }
        Some((dist[to], out))
    }
}

impl Network {
    /// Number of separate parts (strokes that touch or cross are one part).
    fn components(&self) -> usize {
        fn find(p: &mut [usize], mut x: usize) -> usize {
            while p[x] != x {
                p[x] = p[p[x]];
                x = p[x];
            }
            x
        }
        let mut parent: Vec<usize> = (0..self.nodes.len()).collect();
        let pairs = self.edges.iter().map(|e| (e.a, e.b)).chain(self.ends.iter().map(|[a, b]| (*a, *b)));
        for (a, b) in pairs {
            let (ra, rb) = (find(&mut parent, a), find(&mut parent, b));
            parent[ra] = rb;
        }
        let mut roots: Vec<usize> = self.ends.iter().map(|[a, _]| find(&mut parent, *a)).collect();
        roots.sort_unstable();
        roots.dedup();
        roots.len()
    }
}

/// Entry / exit nodes of the strokes of one network for one parity.
struct Ends<'a> {
    net: &'a Network,
    loops: Vec<bool>,
    parity: Parity,
}

impl Ends<'_> {
    fn entry(&self, k: usize, rev: bool) -> usize {
        self.net.ends[k][usize::from(rev)]
    }

    fn exit(&self, k: usize, rev: bool) -> usize {
        if self.loops[k] || self.parity == Parity::Return {
            self.entry(k, rev)
        } else {
            self.net.ends[k][usize::from(!rev)]
        }
    }

    fn dirs(&self, k: usize) -> &'static [bool] {
        if self.loops[k] { &[false] } else { &[false, true] }
    }
}

/// Exact search of order and direction (dynamic programme over sewn sets).
fn dp_order(ends: &Ends, advance: f64) -> Option<Vec<(usize, bool)>> {
    let net = ends.net;
    let n = net.ends.len();
    if n == 0 || n > MAX_ROUTED_STROKES {
        return None;
    }
    let full: u32 = (1u32 << n) - 1;
    let end_ref = Point::new(advance, 0.0);
    let mut cost: HashMap<(u32, usize, bool), f64> = HashMap::new();
    let mut back: HashMap<(u32, usize, bool), (u32, usize, bool)> = HashMap::new();
    let mut travel_cache: HashMap<(usize, usize, u32), Option<f64>> = HashMap::new();
    for k in 0..n {
        for &rev in ends.dirs(k) {
            cost.insert((1 << k, k, rev), START_WEIGHT * net.nodes[ends.entry(k, rev)].dist(Point::ZERO));
        }
    }
    let mut masks: Vec<u32> = (1..=full).collect();
    masks.sort_by_key(|m| m.count_ones());
    let mut connect = |x: usize, e: usize, allowed: u32| -> f64 {
        if x == e {
            return 0.0;
        }
        let t = travel_cache.entry((x, e, allowed)).or_insert_with(|| net.travel(x, e, allowed).map(|t| t.0));
        match t {
            Some(len) => TRAVEL_WEIGHT * *len,
            None => JUMP_COST + net.nodes[x].dist(net.nodes[e]),
        }
    };
    for &mask in &masks {
        for i in 0..n {
            if mask & (1 << i) == 0 {
                continue;
            }
            for &ri in ends.dirs(i) {
                let Some(&c0) = cost.get(&(mask, i, ri)) else { continue };
                let x = ends.exit(i, ri);
                let allowed = full & !mask;
                for j in 0..n {
                    if mask & (1 << j) != 0 {
                        continue;
                    }
                    for &rj in ends.dirs(j) {
                        let c = c0 + connect(x, ends.entry(j, rj), allowed);
                        let key = (mask | (1 << j), j, rj);
                        if cost.get(&key).is_none_or(|&old| c < old - 1e-9) {
                            cost.insert(key, c);
                            back.insert(key, (mask, i, ri));
                        }
                    }
                }
            }
        }
    }
    let mut best: Option<((u32, usize, bool), f64)> = None;
    for k in 0..n {
        for &rev in ends.dirs(k) {
            if let Some(&c) = cost.get(&(full, k, rev)) {
                let c = c + END_WEIGHT * net.nodes[ends.exit(k, rev)].dist(end_ref);
                if best.is_none_or(|b| c < b.1 - 1e-9) {
                    best = Some(((full, k, rev), c));
                }
            }
        }
    }
    let (mut state, _) = best?;
    let mut order: Vec<(usize, bool)> = vec![(state.1, state.2)];
    while let Some(&prev) = back.get(&state) {
        order.push((prev.1, prev.2));
        state = prev;
    }
    order.reverse();
    Some(order)
}

/// Steps (with travel along strokes not sewn yet) for a given order.
fn steps_for(ends: &Ends, order: &[(usize, bool)]) -> Vec<Step> {
    let n = ends.net.ends.len();
    let mut steps = Vec::with_capacity(order.len());
    let mut sewn: u32 = 0;
    let mut pen: Option<usize> = None;
    for &(k, rev) in order {
        let e = ends.entry(k, rev);
        let travel = match pen {
            Some(x) if x != e && n <= MAX_ROUTED_STROKES => {
                let full: u32 = (1u32 << n) - 1;
                ends.net.travel(x, e, full & !sewn).map(|(_, pts)| pts).unwrap_or_default()
            }
            _ => Vec::new(),
        };
        steps.push(Step { stroke: k, reversed: rev, travel });
        if k < 32 {
            sewn |= 1 << k;
        }
        pen = Some(ends.exit(k, rev));
    }
    steps
}

/// Depth-first route over strokes split at every junction: each connected part is sewn
/// without a pen-up move (travel goes out and back along strokes that are sewn later).
fn dfs_steps(ends: &Ends, strokes: &[Stroke]) -> Vec<Step> {
    struct Walk<'a, 'b> {
        ends: &'a Ends<'b>,
        polys: Vec<Vec<Point>>,
        incident: Vec<Vec<usize>>,
        done: Vec<bool>,
        pending: Vec<Point>,
        steps: Vec<Step>,
    }
    impl Walk<'_, '_> {
        fn other(&self, k: usize, v: usize) -> usize {
            let [a, b] = self.ends.net.ends[k];
            if a == v { b } else { a }
        }
        fn travel(&mut self, k: usize, from: usize) {
            let forward = self.ends.net.ends[k][0] == from;
            let pts: Vec<Point> =
                if forward { self.polys[k].clone() } else { self.polys[k].iter().rev().copied().collect() };
            for p in pts {
                if self.pending.last().is_none_or(|q| q.dist(p) > 1e-9) {
                    self.pending.push(p);
                }
            }
        }
        fn sew(&mut self, k: usize, from: usize) {
            let reversed = self.ends.net.ends[k][0] != from;
            self.steps.push(Step { stroke: k, reversed, travel: std::mem::take(&mut self.pending) });
        }
        fn open_at(&self, v: usize) -> bool {
            self.incident[v].iter().any(|&k| !self.done[k])
        }
        fn visit(&mut self, v: usize) {
            while let Some(k) = self.incident[v].iter().copied().find(|&k| !self.done[k]) {
                self.done[k] = true;
                if self.ends.loops[k] {
                    self.sew(k, v);
                    continue;
                }
                let w = self.other(k, v);
                let leaf = !self.open_at(w);
                match (self.ends.parity, leaf) {
                    (Parity::Return, true) => self.sew(k, v),
                    (Parity::Return, false) => {
                        self.travel(k, v);
                        self.visit(w);
                        self.travel(k, w);
                        self.sew(k, v);
                    }
                    (Parity::Far, true) => {
                        self.travel(k, v);
                        self.sew(k, w);
                    }
                    (Parity::Far, false) => {
                        self.travel(k, v);
                        self.visit(w);
                        self.sew(k, w);
                    }
                }
            }
        }
    }
    let net = ends.net;
    let mut incident = vec![Vec::new(); net.nodes.len()];
    for (k, [a, b]) in net.ends.iter().enumerate() {
        incident[*a].push(k);
        if b != a {
            incident[*b].push(k);
        }
    }
    // Leftmost strokes first.
    let left = |k: usize| net.ends[k].iter().map(|&n| net.nodes[n].x).fold(f64::INFINITY, f64::min);
    for list in &mut incident {
        list.sort_by(|&p, &q| left(p).total_cmp(&left(q)));
    }
    let mut walk = Walk {
        ends,
        polys: strokes.iter().map(|s| s.flatten(1.0)).collect(),
        incident,
        done: vec![false; net.ends.len()],
        pending: Vec::new(),
        steps: Vec::new(),
    };
    // Each part starts at its bottom-left node.
    let score = |v: usize| net.nodes[v].x + 0.3 * net.nodes[v].y;
    while let Some(v) =
        (0..net.nodes.len()).filter(|&v| walk.open_at(v)).min_by(|&a, &b| score(a).total_cmp(&score(b)))
    {
        walk.pending.clear();
        walk.visit(v);
    }
    walk.steps
}

/// Pen-up moves of a route: steps that neither start where the pen is nor travel there.
fn count_jumps(ends: &Ends, steps: &[Step]) -> usize {
    let mut count = 0;
    let mut pen: Option<usize> = None;
    for s in steps {
        let entry = ends.entry(s.stroke, s.reversed);
        if pen.is_some_and(|p| p != entry) && s.travel.is_empty() {
            count += 1;
        }
        pen = Some(ends.exit(s.stroke, s.reversed));
    }
    count
}

fn ends_for<'a>(net: &'a Network, strokes: &[Stroke], parity: Parity) -> Ends<'a> {
    Ends { net, loops: strokes.iter().map(|s| s.is_loop(NODE_TOL)).collect(), parity }
}

/// Best route for a glyph's strokes. Closed loops always return to their start.
///
/// 1. Exact search over the strokes as drawn. If it needs no more pen-up moves than the
///    glyph has separate parts minus one, it is used.
/// 2. Otherwise the strokes are split where other strokes join or cross them (an `H` made
///    of columns that return to their start cannot be sewn in one go without splitting its
///    stems) and routed again: exactly for few pieces, and depth-first, which needs one
///    pen-up move per separate part. The best route wins (ties keep the unsplit strokes).
pub(crate) fn route(strokes: &[Stroke], parity: Parity, advance: f64) -> Route {
    route_planned(strokes, parity, advance).0
}

/// The strokes split where others join or cross them, with the stroke each piece came from.
fn split_strokes(strokes: &[Stroke], net: &Network) -> (Vec<Stroke>, Vec<usize>) {
    let mut origin: Vec<usize> = Vec::new();
    let mut pieces: Vec<Stroke> = Vec::new();
    for (i, (s, cuts)) in strokes.iter().zip(&net.cuts).enumerate() {
        let p = s.split_at(cuts);
        origin.extend(std::iter::repeat_n(i, p.len()));
        pieces.extend(p);
    }
    (pieces, origin)
}

/// True if `order` sews every one of the strokes of `ends` exactly once, loops forwards.
fn valid_order(ends: &Ends, order: &[(usize, bool)]) -> bool {
    let n = ends.net.ends.len();
    let mut seen = vec![false; n];
    order.len() == n
        && n <= MAX_ROUTED_STROKES.max(MAX_EXACT_PIECES)
        && order
            .iter()
            .all(|&(k, rev)| k < n && !std::mem::replace(&mut seen[k], true) && !(rev && ends.loops[k]))
}

/// Rebuild the route described by `plan` (exactly what [`route`] returns when it finds that
/// plan). `None` when the plan does not fit the strokes (a damaged file): search instead.
pub(crate) fn replay(strokes: &[Stroke], parity: Parity, plan: &RoutePlan) -> Option<Route> {
    if strokes.is_empty() {
        return matches!(plan, RoutePlan::Authored).then(Route::default);
    }
    let net = Network::build(strokes);
    match plan {
        RoutePlan::Authored => Some(Route::authored(strokes.len())),
        RoutePlan::Whole(order) => {
            let ends = ends_for(&net, strokes, parity);
            valid_order(&ends, order).then(|| Route { steps: steps_for(&ends, order), split: None })
        }
        RoutePlan::SplitSearch(_) | RoutePlan::SplitWalk => {
            let (pieces, origin) = split_strokes(strokes, &net);
            let piece_net = Network::build(&pieces);
            let piece_ends = ends_for(&piece_net, &pieces, parity);
            let steps = match plan {
                RoutePlan::SplitSearch(order) => {
                    if !valid_order(&piece_ends, order) {
                        return None;
                    }
                    steps_for(&piece_ends, order)
                }
                _ => dfs_steps(&piece_ends, &pieces),
            };
            let ext = super::analyse_ends(&pieces);
            Some(Route { steps, split: Some(Split { strokes: pieces, ext, origin }) })
        }
    }
}

/// [`route`] and the plan it found.
pub(crate) fn route_planned(strokes: &[Stroke], parity: Parity, advance: f64) -> (Route, RoutePlan) {
    if strokes.is_empty() {
        return (Route::default(), RoutePlan::Authored);
    }
    let net = Network::build(strokes);
    let parts = net.components();
    let ends = ends_for(&net, strokes, parity);
    let whole_order = dp_order(&ends, advance);
    let whole = whole_order.as_ref().map(|order| steps_for(&ends, order));
    let whole_jumps = whole.as_ref().map(|s| count_jumps(&ends, s));
    if let (Some(steps), Some(j), Some(order)) = (&whole, whole_jumps, &whole_order)
        && j < parts
    {
        return (Route { steps: steps.clone(), split: None }, RoutePlan::Whole(order.clone()));
    }

    // Split at junctions and crossings.
    let (pieces, origin) = split_strokes(strokes, &net);
    let piece_net = Network::build(&pieces);
    let piece_ends = ends_for(&piece_net, &pieces, parity);
    let mut candidates: Vec<(Vec<Step>, RoutePlan)> =
        vec![(dfs_steps(&piece_ends, &pieces), RoutePlan::SplitWalk)];
    if pieces.len() <= MAX_EXACT_PIECES
        && let Some(order) = dp_order(&piece_ends, advance)
    {
        candidates.push((steps_for(&piece_ends, &order), RoutePlan::SplitSearch(order)));
    }
    // Fewest jumps, then least travel.
    let (best, best_plan) = candidates
        .into_iter()
        .min_by_key(|(s, _)| (count_jumps(&piece_ends, s), s.iter().map(|st| st.travel.len()).sum::<usize>()))
        .unwrap_or((Vec::new(), RoutePlan::SplitWalk));
    let split_jumps = count_jumps(&piece_ends, &best);
    match (whole, whole_jumps, whole_order) {
        (Some(steps), Some(j), Some(order)) if j <= split_jumps => {
            (Route { steps, split: None }, RoutePlan::Whole(order))
        }
        (None, _, _) if best.is_empty() => (Route::authored(strokes.len()), RoutePlan::Authored),
        _ => {
            let ext = super::analyse_ends(&pieces);
            (Route { steps: best, split: Some(Split { strokes: pieces, ext, origin }) }, best_plan)
        }
    }
}

/// Pen-up moves of a route for these strokes (test helper).
#[cfg(test)]
pub(crate) fn jumps(strokes: &[Stroke], parity: Parity, r: &Route) -> usize {
    let s = r.split.as_ref().map_or(strokes, |sp| &sp.strokes[..]);
    let net = Network::build(s);
    count_jumps(&ends_for(&net, s, parity), &r.steps)
}

/// Separate parts of a set of strokes (test helper).
#[cfg(test)]
pub(crate) fn parts(strokes: &[Stroke]) -> usize {
    Network::build(strokes).components()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::builtin::dsl::parse;

    fn route_of(src: &str, parity: Parity) -> (Vec<Stroke>, Route) {
        let strokes = parse(src).unwrap();
        let r = route(&strokes, parity, 600.0);
        (strokes, r)
    }

    #[test]
    fn e_needs_no_jumps_with_returning_columns() {
        let (s, r) = route_of(
            "M 80,370 L 400,370 ; M 450,700 L 80,700 ; M 80,700 L 80,0 ; M 80,0 L 460,0",
            Parity::Return,
        );
        assert_eq!(r.steps.len(), 4);
        assert_eq!(jumps(&s, Parity::Return, &r), 0, "{r:#?}");
        // The travel runs along the stem, so the stem is sewn after them.
        let stem = r.steps.iter().position(|s| s.stroke == 2).unwrap();
        let last_travel = r.steps.iter().rposition(|s| !s.travel.is_empty()).unwrap();
        assert!(stem >= last_travel, "{r:#?}");
    }

    #[test]
    fn travel_follows_unsewn_strokes_only() {
        let (s, r) = route_of("M 0,0 L 0,700 ; M 0,350 L 300,350 ; M 0,700 L 300,700", Parity::Return);
        assert_eq!(jumps(&s, Parity::Return, &r), 0);
        let mut sewn = Vec::new();
        for step in &r.steps {
            for p in &step.travel {
                // Every travel point lies on a stroke that is not sewn yet.
                let on_unsewn = s.iter().enumerate().any(|(k, st)| {
                    !sewn.contains(&k)
                        && st.flatten(1.0).windows(2).any(|w| {
                            let d = w[1] - w[0];
                            let t = ((*p - w[0]).dot(d) / d.dot(d)).clamp(0.0, 1.0);
                            (w[0] + d * t).dist(*p) < 1e-6
                        })
                });
                assert!(on_unsewn, "travel point {p:?} not under a later stroke");
            }
            sewn.push(step.stroke);
        }
    }

    #[test]
    fn far_parity_chains_strokes() {
        // Z as a running stitch: one continuous path.
        let (s, r) = route_of("M 60,700 L 500,700 ; M 500,700 L 60,0 ; M 60,0 L 500,0", Parity::Far);
        assert_eq!(jumps(&s, Parity::Far, &r), 0);
        assert!(r.steps.iter().all(|st| st.travel.is_empty()));
    }

    #[test]
    fn detached_parts_need_one_jump_each() {
        // i: stem + dot.
        let (s, r) = route_of("M 75,500 L 75,0 ; M 75,680 L 75,710", Parity::Return);
        assert_eq!(jumps(&s, Parity::Return, &r), 1);
        let (s, r) = route_of("M 0,0 L 0,500 ; M -90,680 L -90,710 ; M 90,680 L 90,710", Parity::Return);
        assert_eq!(jumps(&s, Parity::Return, &r), 2);
    }
}
