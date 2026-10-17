//! Centre lines of thin regions: Zhang–Suen thinning, redundant-pixel cleanup, skeleton graph
//! extraction with spur pruning, and an Euler trail (Chinese-postman style: odd nodes are
//! paired by duplicating shortest paths) so one continuous run covers every branch.

use crate::distance::LocalMask;
use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// 8-neighbour offsets in the order P2..P9 (N, NE, E, SE, S, SW, W, NW).
const NB: [(isize, isize); 8] = [(0, -1), (1, -1), (1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1)];

fn neighbours(m: &LocalMask, x: isize, y: isize) -> [bool; 8] {
    let mut n = [false; 8];
    for (k, (dx, dy)) in NB.iter().enumerate() {
        n[k] = m.get(x + dx, y + dy);
    }
    n
}

/// Zhang–Suen thinning (in place).
pub(crate) fn thin(m: &mut LocalMask) {
    let (w, h) = (m.w as isize, m.h as isize);
    let mut del = Vec::new();
    loop {
        let mut changed = false;
        for step in 0..2 {
            del.clear();
            for y in 0..h {
                for x in 0..w {
                    if !m.get(x, y) {
                        continue;
                    }
                    let p = neighbours(m, x, y);
                    let b = p.iter().filter(|&&v| v).count();
                    if !(2..=6).contains(&b) {
                        continue;
                    }
                    let a = (0..8).filter(|&k| !p[k] && p[(k + 1) % 8]).count();
                    if a != 1 {
                        continue;
                    }
                    let (n, e, s, wv) = (p[0], p[2], p[4], p[6]);
                    let ok = if step == 0 {
                        !(n && e && s) && !(e && s && wv)
                    } else {
                        !(n && e && wv) && !(n && s && wv)
                    };
                    if ok {
                        del.push((y * w + x) as usize);
                    }
                }
            }
            for &i in &del {
                m.data[i] = false;
            }
            changed |= !del.is_empty();
        }
        if !changed {
            break;
        }
    }
    // Remove redundant staircase pixels (simple points with ≥ 3 neighbours) so the skeleton
    // is 8-thin and has no false junctions.
    for y in 0..h {
        for x in 0..w {
            if !m.get(x, y) {
                continue;
            }
            let p = neighbours(m, x, y);
            if p.iter().filter(|&&v| v).count() < 3 {
                continue;
            }
            // Yokoi connectivity number for 8-connectivity; x1 = E, counter-clockwise.
            let xs = [p[2], p[1], p[0], p[7], p[6], p[5], p[4], p[3]];
            let inv = |k: usize| !xs[k % 8] as u8;
            let n8: u8 = [0usize, 2, 4, 6].iter().map(|&k| inv(k) - inv(k) * inv(k + 1) * inv(k + 2)).sum();
            if n8 == 1 {
                m.data[(y * w + x) as usize] = false;
            }
        }
    }
}

/// A centre line: points (working-image pixels) and whether it is closed.
pub(crate) type Trail = (Vec<(f64, f64)>, bool);

/// An Euler trail as edge traversals `(edge index, forward?)` plus whether it is closed.
type EdgeTrail = (Vec<(usize, bool)>, bool);

/// An edge of the skeleton graph: pixel chain between two nodes.
struct Edge {
    a: usize,
    b: usize,
    pts: Vec<(isize, isize)>,
    len: f64,
}

fn chain_len(pts: &[(isize, isize)]) -> f64 {
    pts.windows(2).map(|w| (((w[1].0 - w[0].0).pow(2) + (w[1].1 - w[0].1).pow(2)) as f64).sqrt()).sum()
}

/// Follow a chain of degree-2 skeleton pixels from node pixel `start` through `first` until
/// a node pixel is reached (or the chain returns to `start`).
fn walk(
    m: &LocalMask,
    node_of: &[usize],
    visited: &mut [bool],
    start: (isize, isize),
    first: (isize, isize),
) -> Vec<(isize, isize)> {
    let idx = |x: isize, y: isize| (y * m.w as isize + x) as usize;
    let mut pts = vec![start, first];
    let (mut prev, mut cur) = (start, first);
    loop {
        if node_of[idx(cur.0, cur.1)] != usize::MAX {
            break;
        }
        visited[idx(cur.0, cur.1)] = true;
        let mut next = None;
        for (dx, dy) in NB {
            let q = (cur.0 + dx, cur.1 + dy);
            if q == prev || !m.get(q.0, q.1) {
                continue;
            }
            let qi = idx(q.0, q.1);
            // Unvisited chain pixels, or a node pixel (preferred: it ends the edge).
            if (node_of[qi] != usize::MAX || !visited[qi]) && (next.is_none() || node_of[qi] != usize::MAX) {
                next = Some(q);
            }
        }
        match next {
            Some(q) => {
                pts.push(q);
                prev = cur;
                cur = q;
                if q == start {
                    break;
                }
            }
            None => break,
        }
    }
    pts
}

/// Extract centre-line polylines of a (thinned) skeleton mask, pruning spurs shorter than
/// `spur_px`. Returns `(points in working-image pixel coordinates, closed)` per connected
/// component, each a single continuous trail covering every branch. `None` when the skeleton
/// is too branched to be a sensible line (more than [`MAX_ODD_NODES`] branch ends).
pub(crate) fn trails(m: &LocalMask, spur_px: f64) -> Option<Vec<Trail>> {
    let (w, h) = (m.w as isize, m.h as isize);
    let idx = |x: isize, y: isize| (y * w + x) as usize;
    let deg = |x: isize, y: isize| neighbours(m, x, y).iter().filter(|&&v| v).count();
    // Node pixels (degree != 2), clustered by 8-adjacency.
    let mut node_of = vec![usize::MAX; m.w * m.h];
    let mut nodes = 0usize;
    for y in 0..h {
        for x in 0..w {
            if !m.get(x, y) || deg(x, y) == 2 || node_of[idx(x, y)] != usize::MAX {
                continue;
            }
            let id = nodes;
            nodes += 1;
            let mut stack = vec![(x, y)];
            node_of[idx(x, y)] = id;
            while let Some((cx, cy)) = stack.pop() {
                for (dx, dy) in NB {
                    let (nx, ny) = (cx + dx, cy + dy);
                    if m.get(nx, ny) && deg(nx, ny) != 2 && node_of[idx(nx, ny)] == usize::MAX {
                        node_of[idx(nx, ny)] = id;
                        stack.push((nx, ny));
                    }
                }
            }
        }
    }
    let mut visited = vec![false; m.w * m.h];
    let mut edges: Vec<Edge> = Vec::new();
    for y in 0..h {
        for x in 0..w {
            let n0 = node_of[idx(x, y)];
            if !m.get(x, y) || n0 == usize::MAX {
                continue;
            }
            for (dx, dy) in NB {
                let q = (x + dx, y + dy);
                if !m.get(q.0, q.1) {
                    continue;
                }
                let qi = idx(q.0, q.1);
                if node_of[qi] != usize::MAX || visited[qi] {
                    continue;
                }
                let pts = walk(m, &node_of, &mut visited, (x, y), q);
                let last = *pts.last().unwrap_or(&(x, y));
                let b = node_of[idx(last.0, last.1)];
                if b == usize::MAX {
                    continue; // dead end inside a chain (should not happen)
                }
                let len = chain_len(&pts);
                edges.push(Edge { a: n0, b, pts, len });
            }
        }
    }
    // Pure cycles without nodes.
    for y in 0..h {
        for x in 0..w {
            if !m.get(x, y) || visited[idx(x, y)] || node_of[idx(x, y)] != usize::MAX {
                continue;
            }
            let id = nodes;
            nodes += 1;
            node_of[idx(x, y)] = id;
            let first = NB.iter().map(|(dx, dy)| (x + dx, y + dy)).find(|q| m.get(q.0, q.1));
            if let Some(q) = first {
                let pts = walk(m, &node_of, &mut visited, (x, y), q);
                let len = chain_len(&pts);
                edges.push(Edge { a: id, b: id, pts, len });
            }
            visited[idx(x, y)] = true;
        }
    }
    // Prune short spurs (endpoint ↔ junction).
    let mut degree = vec![0usize; nodes];
    for e in &edges {
        degree[e.a] += 1;
        degree[e.b] += 1;
    }
    let mut alive = vec![true; edges.len()];
    for (i, e) in edges.iter().enumerate() {
        if e.a != e.b
            && e.len < spur_px
            && ((degree[e.a] == 1 && degree[e.b] >= 3) || (degree[e.b] == 1 && degree[e.a] >= 3))
        {
            alive[i] = false;
            degree[e.a] -= 1;
            degree[e.b] -= 1;
        }
    }
    let edges: Vec<Edge> = edges.into_iter().zip(alive).filter(|(_, a)| *a).map(|(e, _)| e).collect();
    let off = |p: (isize, isize)| (m.x0 as f64 + p.0 as f64 + 0.5, m.y0 as f64 + p.1 as f64 + 0.5);
    if edges.is_empty() {
        // A blob thinned to a point or a tiny cluster: no line.
        return Some(Vec::new());
    }
    Some(
        euler_trails(nodes, &edges)?
            .into_iter()
            .map(|(seq, closed)| {
                let mut pts: Vec<(f64, f64)> = Vec::new();
                for (ei, fwd) in seq {
                    let e = &edges[ei];
                    let chain: Vec<(isize, isize)> =
                        if fwd { e.pts.clone() } else { e.pts.iter().rev().copied().collect() };
                    for p in chain {
                        let q = off(p);
                        if pts.last() != Some(&q) {
                            pts.push(q);
                        }
                    }
                }
                if closed && pts.len() > 1 && pts.first() == pts.last() {
                    pts.pop();
                }
                (pts, closed)
            })
            .filter(|(p, _)| p.len() >= 2)
            .collect(),
    )
}

/// More branch ends than this: not a line (callers fall back to a fill).
pub(crate) const MAX_ODD_NODES: usize = 64;

/// Shortest-path predecessors: `(edge, previous node)` per node.
type Pred = Vec<Option<(usize, usize)>>;

/// Euler trail per connected component; odd-degree nodes are paired greedily (closest
/// first) and the shortest path between each pair is traversed twice. Returns the edge
/// sequence (edge index, forward?) and whether the trail is closed; `None` when a component
/// has more than [`MAX_ODD_NODES`] odd nodes.
fn euler_trails(nodes: usize, edges: &[Edge]) -> Option<Vec<EdgeTrail>> {
    // Adjacency: (edge index, other node, forward?)
    let mut adj: Vec<Vec<(usize, usize, bool)>> = vec![Vec::new(); nodes];
    for (i, e) in edges.iter().enumerate() {
        adj[e.a].push((i, e.b, true));
        adj[e.b].push((i, e.a, false));
    }
    // Components.
    let mut comp = vec![usize::MAX; nodes];
    let mut comps: Vec<Vec<usize>> = Vec::new();
    for s in 0..nodes {
        if comp[s] != usize::MAX || adj[s].is_empty() {
            continue;
        }
        let c = comps.len();
        let mut list = vec![s];
        comp[s] = c;
        let mut k = 0;
        while k < list.len() {
            let v = list[k];
            k += 1;
            for &(_, u, _) in &adj[v] {
                if comp[u] == usize::MAX {
                    comp[u] = c;
                    list.push(u);
                }
            }
        }
        comps.push(list);
    }
    let dijkstra = |src: usize| -> (Vec<f64>, Pred) {
        let mut dist = vec![f64::INFINITY; nodes];
        let mut pred: Pred = vec![None; nodes];
        dist[src] = 0.0;
        let mut heap = BinaryHeap::new();
        heap.push(Reverse((0u64, src)));
        while let Some(Reverse((dk, v))) = heap.pop() {
            let d = f64::from_bits(dk);
            if d > dist[v] {
                continue;
            }
            for &(e, u, _) in &adj[v] {
                let nd = d + edges[e].len;
                if nd < dist[u] {
                    dist[u] = nd;
                    pred[u] = Some((e, v));
                    heap.push(Reverse((nd.to_bits(), u)));
                }
            }
        }
        (dist, pred)
    };
    let mut out = Vec::new();
    for list in comps {
        // Multigraph edge multiset for this component (edge index, copies).
        let mut extra: Vec<usize> = Vec::new();
        let mut odd: Vec<usize> = list.iter().copied().filter(|&v| adj[v].len() % 2 == 1).collect();
        if odd.len() > MAX_ODD_NODES {
            return None;
        }
        if odd.len() > 2 {
            // Shortest paths from every odd node (computed once), then greedy matching of the
            // closest pairs until two nodes remain: the trail's start and end.
            let runs: Vec<(Vec<f64>, Pred)> = odd.iter().map(|&a| dijkstra(a)).collect();
            let mut pairs: Vec<(f64, usize, usize)> = Vec::new();
            for (i, (dist, _)) in runs.iter().enumerate() {
                for (j, &b) in odd.iter().enumerate().skip(i + 1) {
                    if dist[b].is_finite() {
                        pairs.push((dist[b], i, j));
                    }
                }
            }
            pairs.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)).then(x.2.cmp(&y.2)));
            let mut matched = vec![false; odd.len()];
            let mut left = odd.len();
            for (_, i, j) in pairs {
                if left <= 2 {
                    break;
                }
                if matched[i] || matched[j] {
                    continue;
                }
                matched[i] = true;
                matched[j] = true;
                left -= 2;
                let (a, pred) = (odd[i], &runs[i].1);
                let mut v = odd[j];
                while v != a {
                    let Some((e, p)) = pred[v] else { break };
                    extra.push(e);
                    v = p;
                }
            }
            odd = odd.iter().zip(&matched).filter(|(_, m)| !**m).map(|(&v, _)| v).collect();
        }
        // Build the multigraph adjacency (original + duplicated edges).
        let mut madj: Vec<Vec<(usize, usize, usize, bool)>> = vec![Vec::new(); nodes]; // (slot, edge, other, fwd)
        let mut slots: Vec<usize> = Vec::new();
        let add = |e: usize, slots: &mut Vec<usize>, madj: &mut Vec<Vec<(usize, usize, usize, bool)>>| {
            let s = slots.len();
            slots.push(e);
            madj[edges[e].a].push((s, e, edges[e].b, true));
            madj[edges[e].b].push((s, e, edges[e].a, false));
        };
        for &v in &list {
            for &(e, _, fwd) in &adj[v] {
                if fwd {
                    add(e, &mut slots, &mut madj);
                }
            }
        }
        for &e in &extra {
            add(e, &mut slots, &mut madj);
        }
        let closed = odd.is_empty();
        let start = if closed { list[0] } else { odd[0].min(odd[odd.len() - 1]) };
        // Hierholzer.
        let mut used = vec![false; slots.len()];
        let mut ptr = vec![0usize; nodes];
        let mut stack: Vec<(usize, Option<(usize, bool)>)> = vec![(start, None)];
        let mut seq: Vec<(usize, bool)> = Vec::new();
        while let Some(&(v, via)) = stack.last() {
            while ptr[v] < madj[v].len() && used[madj[v][ptr[v]].0] {
                ptr[v] += 1;
            }
            if ptr[v] < madj[v].len() {
                let (s, e, u, fwd) = madj[v][ptr[v]];
                used[s] = true;
                stack.push((u, Some((e, fwd))));
            } else {
                stack.pop();
                if let Some(t) = via {
                    seq.push(t);
                }
            }
        }
        seq.reverse();
        out.push((seq, closed));
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mask(w: usize, h: usize, f: impl Fn(usize, usize) -> bool) -> LocalMask {
        let mut data = vec![false; w * h];
        for y in 0..h {
            for x in 0..w {
                data[y * w + x] = f(x, y);
            }
        }
        LocalMask { x0: 0, y0: 0, w, h, data }
    }

    #[test]
    fn thick_line_thins_to_one_open_trail() {
        let mut m = mask(40, 9, |x, y| (3..=36).contains(&x) && (2..=6).contains(&y));
        thin(&mut m);
        let t = trails(&m, 4.0).unwrap();
        assert_eq!(t.len(), 1);
        let (pts, closed) = &t[0];
        assert!(!closed);
        let len: f64 =
            pts.windows(2).map(|w| ((w[1].0 - w[0].0).powi(2) + (w[1].1 - w[0].1).powi(2)).sqrt()).sum();
        assert!(len > 25.0 && len < 36.0, "{len}");
        assert!(pts.iter().all(|p| (p.1 - 4.5).abs() <= 1.0));
    }

    #[test]
    fn heavily_branched_skeleton_is_not_a_line() {
        // A comb: spine with 80 teeth (more than MAX_ODD_NODES branch ends).
        let mut m = mask(330, 21, |x, y| {
            (y == 10 && (2..=327).contains(&x))
                || (x % 4 == 2 && (2..=18).contains(&y) && (4..=326).contains(&x))
        });
        thin(&mut m);
        assert!(trails(&m, 2.0).is_none());
    }

    #[test]
    fn ring_gives_closed_trail() {
        let mut m = mask(30, 30, |x, y| {
            let d = ((x as f64 - 14.5).powi(2) + (y as f64 - 14.5).powi(2)).sqrt();
            (9.0..=11.5).contains(&d)
        });
        thin(&mut m);
        let t = trails(&m, 3.0).unwrap();
        assert_eq!(t.len(), 1);
        assert!(t[0].1, "ring should be closed");
    }

    #[test]
    fn t_shape_is_covered_by_one_trail() {
        // Horizontal bar with a vertical stem: three branches, one trail retracing one branch.
        let mut m =
            mask(41, 30, |x, y| (y == 5 && (2..=38).contains(&x)) || (x == 20 && (5..=27).contains(&y)));
        thin(&mut m);
        let t = trails(&m, 2.0).unwrap();
        assert_eq!(t.len(), 1);
        let (pts, closed) = &t[0];
        assert!(!closed);
        let len: f64 =
            pts.windows(2).map(|w| ((w[1].0 - w[0].0).powi(2) + (w[1].1 - w[0].1).powi(2)).sqrt()).sum();
        // 36 + 22 + one branch twice (shortest: 18 or 22).
        assert!(len > 70.0 && len < 85.0, "{len}");
    }
}
