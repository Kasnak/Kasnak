//! Branch units (SQ-09) and redwork routes (SQ-10), D-61.
//!
//! `Design::branches` groups objects into units that sew as one routed piece while staying
//! separate, editable objects. The planner:
//!
//! 1. **Splits units per colour block.** Only members in the same colour block (consecutive
//!    objects of one thread) are routed together; members of other threads or blocks form their
//!    own sub-units (a unit never adds a colour change).
//! 2. **Gathers** the members of a sub-unit so they sew one after another, unless that would
//!    change the layering: a non-member that overlaps a later member and is overlapped by an
//!    earlier one stays between them (the sub-unit is split there).
//! 3. **Orders** the members (nearest neighbour + 2-opt, overlapping members keep their order;
//!    open runs may be reversed) and connects them with hidden travel: the D-40 routes through
//!    areas, with a longer allowed detour inside a unit, and travel **along the run lines** of
//!    the unit (over their own needle holes, so the travel hides in the line, which is sewn
//!    before or after it). Only when neither exists the usual jump / trim rule applies.
//! 4. **Redwork** (`BranchUnit::redwork`): the plain single-pass running-stitch members of the
//!    sub-unit are joined into one graph (shared and touching ends, T-junctions within
//!    [`JOIN_MM`], crossings) and sewn as one closed walk per connected piece that **ends where
//!    it started**: odd junctions are paired by shortest paths (greedy), those paths are sewn
//!    twice over the same needle holes (the doubled pass hides in the line), and an Euler
//!    circuit visits every line. Each piece starts at the point nearest to where the machine
//!    is. Other members of a redwork unit are routed as in a branch unit.
//!
//! The planner keeps a unit plan only when it has no more trims than planning the same objects
//! separately (`plan_impl` guard), so units never cost trims.

use kasnak_core::{Design, ObjectId, Point};
use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap};

/// Ends of lines closer than this to another line are joined (T-junctions, touching ends; mm).
pub const JOIN_MM: f64 = 0.8;
/// Longest travel along the run lines of a unit (mm).
pub const RUN_ROUTE_MAX_MM: f64 = 100.0;
/// Longest travel along run lines relative to the straight distance (with at least 25 mm).
pub const RUN_ROUTE_DETOUR: f64 = 4.0;

/// Unit index (into `design.branches`) of every listed object; the first listing wins.
pub(crate) fn unit_map(design: &Design) -> HashMap<ObjectId, usize> {
    let mut map = HashMap::new();
    for (u, unit) in design.branches.iter().enumerate() {
        for m in &unit.members {
            map.entry(*m).or_insert(u);
        }
    }
    map
}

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

/// Uniform hash grid of point / segment ids.
struct Grid {
    cell: f64,
    map: HashMap<(i64, i64), Vec<usize>>,
}

impl Grid {
    fn new(cell: f64) -> Grid {
        Grid { cell, map: HashMap::new() }
    }
    fn key(&self, p: Point) -> (i64, i64) {
        ((p.x / self.cell).floor() as i64, (p.y / self.cell).floor() as i64)
    }
    fn insert_point(&mut self, p: Point, id: usize) {
        let k = self.key(p);
        self.map.entry(k).or_default().push(id);
    }
    fn insert_segment(&mut self, a: Point, b: Point, id: usize) {
        let (ka, kb) = (self.key(a), self.key(b));
        for x in ka.0.min(kb.0)..=ka.0.max(kb.0) {
            for y in ka.1.min(kb.1)..=ka.1.max(kb.1) {
                self.map.entry((x, y)).or_default().push(id);
            }
        }
    }
    /// Ids in the cells within `r` of `p`.
    fn near(&self, p: Point, r: f64, out: &mut Vec<usize>) {
        out.clear();
        let (k0, k1) = (self.key(Point::new(p.x - r, p.y - r)), self.key(Point::new(p.x + r, p.y + r)));
        for x in k0.0..=k1.0 {
            for y in k0.1..=k1.1 {
                if let Some(v) = self.map.get(&(x, y)) {
                    out.extend_from_slice(v);
                }
            }
        }
        out.sort_unstable();
        out.dedup();
    }
}

/// Graph of the needle lines of a unit's runs: nodes are needle points (plus junction points),
/// edges are stitches (plus short joins between touching lines).
#[derive(Debug, Clone, Default)]
pub(crate) struct LineGraph {
    pub pts: Vec<Point>,
    /// `(a, b, length)`.
    edges: Vec<(usize, usize, f64)>,
    /// `adj[n]` = `(neighbour, edge)`.
    adj: Vec<Vec<(usize, usize)>>,
}

impl LineGraph {
    /// Build from needle polylines. Points closer than `snap` merge into one node; a line end
    /// within [`JOIN_MM`] of another line joins it (at a node or by splitting the stitch, never
    /// leaving a piece shorter than `snap`); crossing stitches are split at the crossing.
    pub fn new(lines: &[Vec<Point>], snap: f64) -> LineGraph {
        let snap = snap.max(0.05);
        let mut g = LineGraph::default();
        let mut node_grid = Grid::new(snap.max(0.25));
        let mut near: Vec<usize> = Vec::new();
        // ---- nodes (snapped) ------------------------------------------------------------
        let add_node = |g: &mut LineGraph, grid: &mut Grid, near: &mut Vec<usize>, p: Point| -> usize {
            grid.near(p, snap, near);
            if let Some(&n) = near.iter().find(|&&n| g.pts[n].dist(p) < snap) {
                return n;
            }
            g.pts.push(p);
            g.adj.push(Vec::new());
            let id = g.pts.len() - 1;
            grid.insert_point(p, id);
            id
        };
        let mut segs: Vec<(usize, usize)> = Vec::new();
        let mut ends: Vec<usize> = Vec::new();
        for line in lines {
            let ids: Vec<usize> = line
                .iter()
                .filter(|p| p.is_finite())
                .map(|&p| add_node(&mut g, &mut node_grid, &mut near, p))
                .collect();
            if ids.len() < 2 {
                continue;
            }
            ends.push(ids[0]);
            ends.push(ids[ids.len() - 1]);
            for w in ids.windows(2) {
                if w[0] != w[1] {
                    segs.push((w[0], w[1]));
                }
            }
        }
        if segs.is_empty() {
            return g;
        }
        let linked: std::collections::HashSet<(usize, usize)> =
            segs.iter().map(|&(a, b)| (a.min(b), a.max(b))).collect();
        // ---- splits: crossings and T-junctions -----------------------------------------
        let mut seg_grid = Grid::new(2.0);
        for (i, &(a, b)) in segs.iter().enumerate() {
            seg_grid.insert_segment(g.pts[a], g.pts[b], i);
        }
        // Split parameters per segment: (t, point).
        let mut splits: Vec<Vec<(f64, Point)>> = vec![Vec::new(); segs.len()];
        // Extra join edges (node, point to become a node).
        let mut joins: Vec<(usize, Point)> = Vec::new();
        let interior = |a: Point, b: Point, t: f64| {
            let len = a.dist(b);
            t * len >= snap && (1.0 - t) * len >= snap
        };
        for (i, &(a, b)) in segs.iter().enumerate() {
            let (pa, pb) = (g.pts[a], g.pts[b]);
            let mid = pa.lerp(pb, 0.5);
            seg_grid.near(mid, pa.dist(pb) / 2.0 + 0.01, &mut near);
            for &j in near.iter().filter(|&&j| j > i) {
                let (c, d) = segs[j];
                if a == c || a == d || b == c || b == d {
                    continue;
                }
                let (pc, pd) = (g.pts[c], g.pts[d]);
                if let Some((t, u)) = intersect(pa, pb, pc, pd)
                    && interior(pa, pb, t)
                    && interior(pc, pd, u)
                {
                    let x = pa.lerp(pb, t);
                    splits[i].push((t, x));
                    splits[j].push((u, x));
                }
            }
        }
        // A needle point lying on another line's stitch (a line crossing through a needle hole
        // of another, or touching it): split that stitch there.
        for v in 0..g.pts.len() {
            let p = g.pts[v];
            seg_grid.near(p, snap, &mut near);
            for &j in &near {
                let (c, d) = segs[j];
                if c == v || d == v {
                    continue;
                }
                let (pc, pd) = (g.pts[c], g.pts[d]);
                let (t, dist) = project(p, pc, pd);
                if dist < snap && interior(pc, pd, t) {
                    splits[j].push((t, p));
                }
            }
        }
        ends.sort_unstable();
        ends.dedup();
        for &e in &ends {
            let p = g.pts[e];
            // Already joined to another line at a shared node? Then nothing to do.
            seg_grid.near(p, JOIN_MM, &mut near);
            let mut best: Option<(f64, usize, f64)> = None;
            for &j in &near {
                let (c, d) = segs[j];
                if c == e || d == e {
                    continue;
                }
                let (pc, pd) = (g.pts[c], g.pts[d]);
                let (t, dist) = project(p, pc, pd);
                if dist <= JOIN_MM && best.is_none_or(|b| dist < b.0) {
                    best = Some((dist, j, t));
                }
            }
            if let Some((dist, j, t)) = best {
                let (c, d) = segs[j];
                let (pc, pd) = (g.pts[c], g.pts[d]);
                if dist < snap && interior(pc, pd, t) {
                    // Split at the end itself above.
                } else if interior(pc, pd, t) {
                    let x = pc.lerp(pd, t);
                    splits[j].push((t, x));
                    if dist >= 1e-9 {
                        joins.push((e, x));
                    }
                } else {
                    // Near an end of that stitch: join the two nodes.
                    let n = if t < 0.5 { c } else { d };
                    if n != e && g.pts[n].dist(p) <= JOIN_MM && !linked.contains(&(e.min(n), e.max(n))) {
                        joins.push((e, g.pts[n]));
                    }
                }
            }
        }
        // ---- edges ----------------------------------------------------------------------
        for (i, &(a, b)) in segs.iter().enumerate() {
            let mut cuts = std::mem::take(&mut splits[i]);
            cuts.sort_by(|x, y| x.0.total_cmp(&y.0));
            let mut prev = a;
            for (_, x) in cuts {
                let n = add_node(&mut g, &mut node_grid, &mut near, x);
                if n != prev {
                    g.add_edge(prev, n);
                    prev = n;
                }
            }
            if prev != b {
                g.add_edge(prev, b);
            }
        }
        for (e, x) in joins {
            let n = add_node(&mut g, &mut node_grid, &mut near, x);
            if n != e && !g.adj[e].iter().any(|&(m, _)| m == n) {
                g.add_edge(e, n);
            }
        }
        g
    }

    fn add_edge(&mut self, a: usize, b: usize) -> usize {
        let len = self.pts[a].dist(self.pts[b]);
        self.edges.push((a, b, len));
        let id = self.edges.len() - 1;
        self.adj[a].push((b, id));
        self.adj[b].push((a, id));
        id
    }

    pub fn is_empty(&self) -> bool {
        self.edges.is_empty()
    }

    /// Nearest node to `p` within `max` mm.
    fn nearest(&self, p: Point, max: f64, keep: impl Fn(usize) -> bool) -> Option<usize> {
        let mut best: Option<(f64, usize)> = None;
        for (n, q) in self.pts.iter().enumerate() {
            if !keep(n) || self.adj[n].is_empty() {
                continue;
            }
            let d = q.dist(p);
            if d <= max && best.is_none_or(|b| d < b.0) {
                best = Some((d, n));
            }
        }
        best.map(|b| b.1)
    }

    /// Shortest paths from `src` (Dijkstra, stops beyond `limit`): distances and predecessor
    /// edges.
    fn dijkstra(&self, src: usize, limit: f64, target: Option<usize>) -> (Vec<f64>, Vec<usize>) {
        let n = self.pts.len();
        let mut dist = vec![f64::INFINITY; n];
        let mut pred = vec![usize::MAX; n];
        dist[src] = 0.0;
        let mut heap = BinaryHeap::new();
        heap.push(Open(0.0, src));
        while let Some(Open(d, u)) = heap.pop() {
            if d > dist[u] + 1e-12 {
                continue;
            }
            if Some(u) == target || d > limit {
                break;
            }
            for &(v, e) in &self.adj[u] {
                let nd = d + self.edges[e].2;
                if nd < dist[v] {
                    dist[v] = nd;
                    pred[v] = e;
                    heap.push(Open(nd, v));
                }
            }
        }
        (dist, pred)
    }

    /// Edges of the shortest path ending at `to` (from the Dijkstra source), in path order.
    fn path_edges(&self, pred: &[usize], to: usize) -> Vec<usize> {
        let mut out = Vec::new();
        let mut v = to;
        let mut guard = 0;
        while pred[v] != usize::MAX && guard <= self.edges.len() {
            let e = pred[v];
            out.push(e);
            let (a, b, _) = self.edges[e];
            v = if a == v { b } else { a };
            guard += 1;
        }
        out.reverse();
        out
    }

    /// Travel from `p` to `q` along the lines: `[p, nodes…, q]`, or `None` when `p` or `q` is
    /// not within [`JOIN_MM`] of a line, they are not connected, or the way is longer than
    /// `limit` mm.
    pub fn route(&self, p: Point, q: Point, limit: f64) -> Option<Vec<Point>> {
        let a = self.nearest(p, JOIN_MM, |_| true)?;
        let b = self.nearest(q, JOIN_MM, |_| true)?;
        let budget = limit - self.pts[a].dist(p) - self.pts[b].dist(q);
        if budget < 0.0 {
            return None;
        }
        let (dist, pred) = self.dijkstra(a, budget, Some(b));
        if dist[b] > budget {
            return None;
        }
        let mut out = vec![p];
        let mut v = a;
        if self.pts[a].dist(p) > 1e-9 {
            out.push(self.pts[a]);
        }
        for e in self.path_edges(&pred, b) {
            let (x, y, _) = self.edges[e];
            v = if x == v { y } else { x };
            out.push(self.pts[v]);
        }
        if out.last().is_none_or(|l| l.dist(q) > 1e-9) {
            out.push(q);
        }
        Some(out)
    }

    /// One closed walk per connected piece covering every edge (Chinese postman with greedy
    /// pairing of odd nodes), as node indices; the walk's first node is repeated at its end.
    pub fn circuits(&self) -> Vec<Vec<usize>> {
        let n = self.pts.len();
        // Components (union-find over edges).
        let mut parent: Vec<usize> = (0..n).collect();
        fn find(p: &mut [usize], mut x: usize) -> usize {
            while p[x] != x {
                p[x] = p[p[x]];
                x = p[x];
            }
            x
        }
        for &(a, b, _) in &self.edges {
            let (ra, rb) = (find(&mut parent, a), find(&mut parent, b));
            if ra != rb {
                parent[ra] = rb;
            }
        }
        // Multigraph edge list (original + duplicates).
        let mut multi: Vec<(usize, usize)> = self.edges.iter().map(|&(a, b, _)| (a, b)).collect();
        // Odd nodes per component, paired greedily by graph distance.
        let mut odd_by_comp: HashMap<usize, Vec<usize>> = HashMap::new();
        for (v, nbrs) in self.adj.iter().enumerate().take(n) {
            if nbrs.len() % 2 == 1 {
                let r = find(&mut parent, v);
                odd_by_comp.entry(r).or_default().push(v);
            }
        }
        let mut comps: Vec<(usize, Vec<usize>)> = odd_by_comp.into_iter().collect();
        comps.sort_by_key(|c| c.0);
        for (_, odd) in comps {
            let k = odd.len();
            let mut pairs: Vec<(f64, usize, usize)> = Vec::with_capacity(k * k / 2);
            let mut preds: Vec<Vec<usize>> = Vec::with_capacity(k);
            for i in 0..k {
                let (dist, pred) = self.dijkstra(odd[i], f64::INFINITY, None);
                for j in i + 1..k {
                    if dist[odd[j]].is_finite() {
                        pairs.push((dist[odd[j]], i, j));
                    }
                }
                preds.push(pred);
            }
            pairs.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)).then(x.2.cmp(&y.2)));
            let mut matched = vec![false; k];
            for (_, i, j) in pairs {
                if matched[i] || matched[j] {
                    continue;
                }
                matched[i] = true;
                matched[j] = true;
                for e in self.path_edges(&preds[i], odd[j]) {
                    let (a, b, _) = self.edges[e];
                    multi.push((a, b));
                }
            }
        }
        // Euler circuits (Hierholzer) per component.
        let mut madj: Vec<Vec<(usize, usize)>> = vec![Vec::new(); n];
        for (e, &(a, b)) in multi.iter().enumerate() {
            madj[a].push((b, e));
            madj[b].push((a, e));
        }
        let mut used = vec![false; multi.len()];
        let mut next = vec![0usize; n];
        let mut out = Vec::new();
        for start in 0..n {
            if madj[start].is_empty() || madj[start].iter().all(|&(_, e)| used[e]) {
                continue;
            }
            let mut stack = vec![start];
            let mut walk: Vec<usize> = Vec::new();
            while let Some(&v) = stack.last() {
                let mut moved = false;
                while next[v] < madj[v].len() {
                    let (w, e) = madj[v][next[v]];
                    next[v] += 1;
                    if !used[e] {
                        used[e] = true;
                        stack.push(w);
                        moved = true;
                        break;
                    }
                }
                if !moved {
                    walk.push(v);
                    stack.pop();
                }
            }
            walk.reverse();
            if walk.len() >= 2 {
                out.push(walk);
            }
        }
        out
    }
}

/// Parameters `(t, u)` of the proper crossing of segments `a b` and `c d`.
fn intersect(a: Point, b: Point, c: Point, d: Point) -> Option<(f64, f64)> {
    let r = b - a;
    let s = d - c;
    let den = r.cross(s);
    if den.abs() < 1e-12 {
        return None;
    }
    let t = (c - a).cross(s) / den;
    let u = (c - a).cross(r) / den;
    ((0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u)).then_some((t, u))
}

/// Projection parameter of `p` on segment `a b` (clamped) and the distance.
fn project(p: Point, a: Point, b: Point) -> (f64, f64) {
    let d = b - a;
    let l2 = d.dot(d);
    let t = if l2 > 0.0 { ((p - a).dot(d) / l2).clamp(0.0, 1.0) } else { 0.0 };
    (t, a.lerp(b, t).dist(p))
}

/// A redwork route: the circuits of a line graph as needle points, ready to be rooted.
#[derive(Debug, Clone)]
pub(crate) struct Redwork {
    /// One closed walk per connected piece (first point repeated at the end).
    pub circuits: Vec<Vec<Point>>,
}

impl Redwork {
    pub fn new(lines: &[Vec<Point>], snap: f64) -> Option<Redwork> {
        let g = LineGraph::new(lines, snap);
        if g.is_empty() {
            return None;
        }
        let circuits: Vec<Vec<Point>> = g
            .circuits()
            .into_iter()
            .map(|w| w.into_iter().map(|v| g.pts[v]).collect::<Vec<Point>>())
            .filter(|c: &Vec<Point>| c.len() >= 2)
            .collect();
        (!circuits.is_empty()).then_some(Redwork { circuits })
    }

    /// The circuits in sewing order from `from`: nearest piece first, each rotated to start (and
    /// end) at its needle point nearest to the current position.
    pub fn rooted(&self, from: Point) -> Vec<Vec<Point>> {
        let mut left: Vec<usize> = (0..self.circuits.len()).collect();
        let mut pos = from;
        let mut out = Vec::with_capacity(left.len());
        while !left.is_empty() {
            let mut best = (f64::INFINITY, 0usize, 0usize);
            for (li, &c) in left.iter().enumerate() {
                let walk = &self.circuits[c];
                for (k, p) in walk[..walk.len() - 1].iter().enumerate() {
                    let d = p.dist(pos);
                    if d < best.0 {
                        best = (d, li, k);
                    }
                }
            }
            let c = left.swap_remove(best.1);
            let walk = &self.circuits[c];
            let body = &walk[..walk.len() - 1];
            let k = best.2;
            let mut r: Vec<Point> = body[k..].iter().chain(body[..k].iter()).copied().collect();
            r.push(body[k]);
            pos = body[k];
            out.push(r);
        }
        out
    }

    /// Total thread length of the route (mm).
    #[cfg(test)]
    pub fn length(&self) -> f64 {
        self.circuits.iter().map(|c| c.windows(2).map(|w| w[0].dist(w[1])).sum::<f64>()).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(a: Point, b: Point, step: f64) -> Vec<Point> {
        let n = (a.dist(b) / step).ceil().max(1.0) as usize;
        (0..=n).map(|k| a.lerp(b, k as f64 / n as f64)).collect()
    }

    fn p(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    #[test]
    fn star_of_lines_is_one_closed_walk_with_doubled_spokes() {
        // Three spokes meeting at the centre (a "Y"): every end is odd, so two spokes are sewn
        // twice and the walk returns to its start.
        let lines = vec![
            line(p(0.0, 0.0), p(10.0, 0.0), 2.0),
            line(p(0.0, 0.0), p(-5.0, 8.0), 2.0),
            line(p(0.0, 0.0), p(-5.0, -8.0), 2.0),
        ];
        let r = Redwork::new(&lines, 0.3).unwrap();
        assert_eq!(r.circuits.len(), 1);
        let c = &r.circuits[0];
        assert_eq!(c.first(), c.last());
        let single: f64 = lines.iter().map(|l| l.windows(2).map(|w| w[0].dist(w[1])).sum::<f64>()).sum();
        // Every spoke ends free, so each is sewn out and back: twice the line length.
        assert!((r.length() - 2.0 * single).abs() < 1e-6, "{}", r.length());
        // Every stitch is a stitch of the lines (no new needle holes).
        for w in c.windows(2) {
            assert!(w[0].dist(w[1]) <= 2.0 + 1e-9);
        }
    }

    #[test]
    fn t_junction_and_crossing_are_joined() {
        // A horizontal line, a vertical line ending 0.5 mm above it, and a diagonal crossing it.
        let lines = vec![
            line(p(0.0, 0.0), p(20.0, 0.0), 2.5),
            line(p(9.0, -10.0), p(9.0, -0.5), 2.5),
            line(p(14.0, -6.0), p(18.0, 6.0), 2.5),
        ];
        let r = Redwork::new(&lines, 0.3).unwrap();
        assert_eq!(r.circuits.len(), 1, "joined into one piece");
        let rooted = r.rooted(p(20.0, 0.0));
        assert_eq!(rooted.len(), 1);
        assert_eq!(rooted[0].first(), rooted[0].last());
        assert!(rooted[0][0].dist(p(20.0, 0.0)) < 1e-9);
    }

    #[test]
    fn route_follows_the_lines() {
        let lines = vec![line(p(0.0, 0.0), p(10.0, 0.0), 2.0), line(p(10.0, 0.0), p(10.0, 10.0), 2.0)];
        let g = LineGraph::new(&lines, 0.3);
        let r = g.route(p(0.0, 0.0), p(10.0, 10.0), 100.0).unwrap();
        let len: f64 = r.windows(2).map(|w| w[0].dist(w[1])).sum();
        assert!((len - 20.0).abs() < 1e-9);
        assert!(g.route(p(0.0, 0.0), p(10.0, 10.0), 15.0).is_none(), "longer than the limit");
        assert!(g.route(p(0.0, 5.0), p(10.0, 10.0), 100.0).is_none(), "start off the lines");
    }

    #[test]
    fn separate_pieces_give_separate_circuits() {
        let lines = vec![line(p(0.0, 0.0), p(10.0, 0.0), 2.0), line(p(0.0, 20.0), p(10.0, 20.0), 2.0)];
        let r = Redwork::new(&lines, 0.3).unwrap();
        assert_eq!(r.circuits.len(), 2);
        let rooted = r.rooted(p(11.0, 21.0));
        assert!(rooted[0][0].dist(p(10.0, 20.0)) < 1e-9, "nearest piece first");
    }
}
