//! Approximate skeleton (medial axis) of polygons.
//!
//! Raster approach, robust for any valid input:
//! 1. rasterise the shape on a grid (cell ≈ width / 8, at most ~300k cells);
//! 2. exact Euclidean distance transform (separable lower-envelope algorithm) → local radius;
//! 3. Zhang–Suen thinning, then removal of redundant "staircase" pixels;
//! 4. pixel graph → nodes (end points, junctions) and branches (pixel chains);
//! 5. prune short leaf branches (spurs from boundary noise), merge degree-2 nodes, smooth.
//!
//! Accuracy is about one grid cell. The skeleton is good for finding column ends, the
//! centre line of strokes and stroke widths (`2 × radius`).

use crate::polygon::{Polygon, bounds as polys_bounds};
use crate::scan::scan_rows;
use kasnak_core::Point;
use std::collections::BinaryHeap;

/// Skeleton options.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SkeletonOptions {
    /// Grid cell size (mm); `0` = automatic (`width_estimate / 8`).
    pub cell: f64,
    /// Upper bound on the number of grid cells (the cell grows to respect it).
    pub max_cells: usize,
    /// Leaf branches shorter than `prune_ratio × junction radius` are removed.
    pub prune_ratio: f64,
}

impl Default for SkeletonOptions {
    fn default() -> Self {
        SkeletonOptions { cell: 0.0, max_cells: 300_000, prune_ratio: 1.6 }
    }
}

/// A skeleton node: an end point (degree 1) or a junction (degree ≥ 3); degree-2 nodes
/// only exist on pure cycles.
#[derive(Debug, Clone, PartialEq)]
pub struct SkeletonNode {
    pub pos: Point,
    /// Distance to the boundary (mm).
    pub radius: f64,
    pub degree: usize,
}

/// A chain of skeleton points between two nodes (`a` → `b`, inclusive of the node points).
#[derive(Debug, Clone, PartialEq)]
pub struct SkeletonBranch {
    pub a: usize,
    pub b: usize,
    pub points: Vec<Point>,
    /// Distance to the boundary at each point (mm).
    pub radii: Vec<f64>,
}

impl SkeletonBranch {
    /// Length of the branch.
    pub fn length(&self) -> f64 {
        crate::polyline::length(&self.points)
    }
}

/// A path through the skeleton (e.g. the longest one) with radii.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SkeletonPath {
    pub points: Vec<Point>,
    pub radii: Vec<f64>,
}

impl SkeletonPath {
    /// Length of the path.
    pub fn length(&self) -> f64 {
        crate::polyline::length(&self.points)
    }

    /// Mean stroke width (`2 × mean radius`).
    pub fn mean_width(&self) -> f64 {
        if self.radii.is_empty() {
            return 0.0;
        }
        2.0 * self.radii.iter().sum::<f64>() / self.radii.len() as f64
    }
}

/// Skeleton graph.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Skeleton {
    pub nodes: Vec<SkeletonNode>,
    pub branches: Vec<SkeletonBranch>,
    /// Grid cell size used (mm).
    pub cell: f64,
}

impl Skeleton {
    /// True if no branch was found.
    pub fn is_empty(&self) -> bool {
        self.branches.is_empty()
    }

    /// Sum of branch lengths.
    pub fn total_length(&self) -> f64 {
        self.branches.iter().map(|b| b.length()).sum()
    }

    /// Largest radius on the skeleton (≈ half the maximum stroke width).
    pub fn max_radius(&self) -> f64 {
        self.branches.iter().flat_map(|b| b.radii.iter().copied()).fold(0.0, f64::max)
    }

    /// The longest path through the skeleton (approximate diameter by a double sweep of
    /// Dijkstra; exact for trees).
    pub fn longest_path(&self) -> Option<SkeletonPath> {
        if self.branches.is_empty() {
            return None;
        }
        let n = self.nodes.len();
        let mut adj: Vec<Vec<(usize, usize)>> = vec![Vec::new(); n]; // (neighbour, branch)
        for (i, b) in self.branches.iter().enumerate() {
            adj[b.a].push((b.b, i));
            if b.a != b.b {
                adj[b.b].push((b.a, i));
            }
        }
        let lens: Vec<f64> = self.branches.iter().map(|b| b.length()).collect();
        let start = self.branches[0].a;
        let (d0, _) = dijkstra(&adj, &lens, start);
        let u = farthest(&d0)?;
        let (d1, prev) = dijkstra(&adj, &lens, u);
        let v = farthest(&d1)?;
        if u == v {
            // A single cycle or a lone loop: return the longest branch.
            let b = self.branches.iter().max_by(|x, y| x.length().total_cmp(&y.length()))?;
            return Some(SkeletonPath { points: b.points.clone(), radii: b.radii.clone() });
        }
        // Reconstruct v -> u, then reverse.
        let mut chain: Vec<(usize, usize)> = Vec::new(); // (branch, from node)
        let mut cur = v;
        let mut guard = 0;
        while cur != u && guard <= self.branches.len() {
            let (p, bi) = prev[cur]?;
            chain.push((bi, p));
            cur = p;
            guard += 1;
        }
        chain.reverse();
        let mut path = SkeletonPath::default();
        for (bi, from) in chain {
            let b = &self.branches[bi];
            let forward = b.a == from;
            let (pts, rs): (Vec<Point>, Vec<f64>) = if forward {
                (b.points.clone(), b.radii.clone())
            } else {
                (b.points.iter().rev().copied().collect(), b.radii.iter().rev().copied().collect())
            };
            let skip = usize::from(!path.points.is_empty());
            path.points.extend_from_slice(&pts[skip..]);
            path.radii.extend_from_slice(&rs[skip..]);
        }
        Some(path)
    }
}

fn farthest(d: &[f64]) -> Option<usize> {
    d.iter().enumerate().filter(|(_, x)| x.is_finite()).max_by(|a, b| a.1.total_cmp(b.1)).map(|(i, _)| i)
}

#[derive(PartialEq)]
struct HeapItem(f64, usize);
impl Eq for HeapItem {}
impl PartialOrd for HeapItem {
    fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for HeapItem {
    fn cmp(&self, o: &Self) -> std::cmp::Ordering {
        o.0.total_cmp(&self.0)
    }
}

type Prev = Vec<Option<(usize, usize)>>;

fn dijkstra(adj: &[Vec<(usize, usize)>], lens: &[f64], s: usize) -> (Vec<f64>, Prev) {
    let n = adj.len();
    let mut d = vec![f64::INFINITY; n];
    let mut prev: Prev = vec![None; n];
    let mut heap = BinaryHeap::new();
    d[s] = 0.0;
    heap.push(HeapItem(0.0, s));
    while let Some(HeapItem(du, u)) = heap.pop() {
        if du > d[u] {
            continue;
        }
        for &(v, bi) in &adj[u] {
            let nd = du + lens[bi];
            if nd < d[v] {
                d[v] = nd;
                prev[v] = Some((u, bi));
                heap.push(HeapItem(nd, v));
            }
        }
    }
    (d, prev)
}

/// Compute the skeleton of polygons. Returns an empty skeleton for empty or degenerate
/// input (e.g. a shape thinner than one grid cell).
pub fn skeleton(polys: &[Polygon], opts: &SkeletonOptions) -> Skeleton {
    let b = polys_bounds(polys);
    if b.is_empty() || !b.min.is_finite() || !b.max.is_finite() {
        return Skeleton::default();
    }
    let w = b.width().max(1e-6);
    let h = b.height().max(1e-6);
    let mut cell = if opts.cell > 0.0 && opts.cell.is_finite() {
        opts.cell
    } else {
        (crate::axis::width_estimate(polys) / 8.0).max(0.01)
    };
    let max_cells = opts.max_cells.clamp(1_000, 50_000_000) as f64;
    while (w / cell + 3.0) * (h / cell + 3.0) > max_cells {
        cell *= 1.25;
    }
    let nx = (w / cell).ceil() as usize + 3;
    let ny = (h / cell).ceil() as usize + 3;
    let origin = Point::new(b.min.x - cell, b.min.y - cell);

    // 1. Rasterise (cell centres).
    let shifted: Vec<Polygon> = polys
        .iter()
        .map(|p| Polygon {
            outer: p.outer.iter().map(|q| *q - origin).collect(),
            holes: p.holes.iter().map(|hh| hh.iter().map(|q| *q - origin).collect()).collect(),
        })
        .collect();
    let mut mask = vec![0u8; nx * ny];
    for row in scan_rows(&shifted, cell, 0.5) {
        if row.index < 0 || row.index as usize >= ny {
            continue;
        }
        let j = row.index as usize;
        for (x0, x1) in row.spans {
            let i0 = (x0 / cell - 0.5).ceil().max(0.0) as usize;
            let i1 = ((x1 / cell - 0.5).floor()).min(nx as f64 - 1.0);
            if i1 < 0.0 {
                continue;
            }
            for i in i0..=(i1 as usize) {
                mask[j * nx + i] = 1;
            }
        }
    }
    if !mask.contains(&1) {
        return Skeleton { cell, ..Default::default() };
    }

    // 2. Distance transform (squared, in cells).
    let d2 = edt(&mask, nx, ny);
    let radius_at = |i: usize| -> f64 { ((d2[i].sqrt() - 0.5).max(0.5)) * cell };

    // 3. Thinning.
    let mut skel = mask.clone();
    zhang_suen(&mut skel, nx, ny);
    remove_staircase(&mut skel, nx, ny);

    // 4. Graph extraction.
    let to_mm = |i: usize| -> Point {
        let x = i % nx;
        let y = i / nx;
        Point::new(origin.x + (x as f64 + 0.5) * cell, origin.y + (y as f64 + 0.5) * cell)
    };
    let mut graph = extract_graph(&skel, nx, ny);
    if graph.branches.is_empty() && graph.node_pixels.is_empty() {
        return Skeleton { cell, ..Default::default() };
    }
    // Single isolated pixel(s): one node, no branch -> make a degenerate branch.
    let mut sk = Skeleton { cell, ..Default::default() };
    for np in &graph.node_pixels {
        let pos = np.iter().fold(Point::ZERO, |a, &i| a + to_mm(i)) * (1.0 / np.len().max(1) as f64);
        let radius = np.iter().map(|&i| radius_at(i)).fold(0.0, f64::max);
        sk.nodes.push(SkeletonNode { pos, radius, degree: 0 });
    }
    for br in graph.branches.drain(..) {
        let mut points = vec![sk.nodes[br.a].pos];
        let mut radii = vec![sk.nodes[br.a].radius];
        for &i in &br.pixels {
            points.push(to_mm(i));
            radii.push(radius_at(i));
        }
        points.push(sk.nodes[br.b].pos);
        radii.push(sk.nodes[br.b].radius);
        sk.branches.push(SkeletonBranch { a: br.a, b: br.b, points, radii });
    }
    if sk.branches.is_empty() {
        // Only isolated nodes: represent the largest as a zero-length branch.
        if let Some((i, _)) = sk.nodes.iter().enumerate().max_by(|a, b| a.1.radius.total_cmp(&b.1.radius)) {
            let n = sk.nodes[i].clone();
            sk.branches.push(SkeletonBranch { a: i, b: i, points: vec![n.pos], radii: vec![n.radius] });
        }
    }
    recompute_degrees(&mut sk);

    // 5. Prune and merge.
    prune(&mut sk, opts.prune_ratio.max(0.0), cell);
    for b in &mut sk.branches {
        smooth_branch(b);
    }
    sk
}

fn recompute_degrees(sk: &mut Skeleton) {
    for n in &mut sk.nodes {
        n.degree = 0;
    }
    for b in &sk.branches {
        sk.nodes[b.a].degree += 1;
        sk.nodes[b.b].degree += 1;
    }
}

fn prune(sk: &mut Skeleton, ratio: f64, cell: f64) {
    for _ in 0..1000 {
        recompute_degrees(sk);
        let mut removed = false;
        if sk.branches.len() > 1 {
            // Remove the shortest qualifying spur first (stable results).
            let mut best: Option<(usize, f64)> = None;
            for (i, b) in sk.branches.iter().enumerate() {
                let (da, db) = (sk.nodes[b.a].degree, sk.nodes[b.b].degree);
                let leaf_junction = (da == 1 && db >= 3) || (db == 1 && da >= 3);
                if !leaf_junction {
                    continue;
                }
                let junction = if da == 1 { b.b } else { b.a };
                let limit = ratio * sk.nodes[junction].radius + 2.0 * cell;
                let len = b.length();
                if len < limit && best.is_none_or(|(_, l)| len < l) {
                    best = Some((i, len));
                }
            }
            if let Some((i, _)) = best {
                sk.branches.swap_remove(i);
                removed = true;
            }
        }
        recompute_degrees(sk);
        // Merge degree-2 nodes that join two different branches.
        let mut merged = false;
        for ni in 0..sk.nodes.len() {
            if sk.nodes[ni].degree != 2 {
                continue;
            }
            let ids: Vec<usize> = sk
                .branches
                .iter()
                .enumerate()
                .filter(|(_, b)| b.a == ni || b.b == ni)
                .map(|(i, _)| i)
                .collect();
            if ids.len() != 2 {
                continue; // a self-loop
            }
            let (i, j) = (ids[0], ids[1]);
            let mut b1 = sk.branches[i].clone();
            let mut b2 = sk.branches[j].clone();
            if b1.b != ni {
                reverse_branch(&mut b1);
            }
            if b2.a != ni {
                reverse_branch(&mut b2);
            }
            b1.points.extend_from_slice(&b2.points[1..]);
            b1.radii.extend_from_slice(&b2.radii[1..]);
            b1.b = b2.b;
            let (hi, lo) = if i > j { (i, j) } else { (j, i) };
            sk.branches.swap_remove(hi);
            sk.branches[lo] = b1;
            merged = true;
            break;
        }
        if !removed && !merged {
            break;
        }
    }
    // Drop unused nodes and remap.
    recompute_degrees(sk);
    let mut map = vec![usize::MAX; sk.nodes.len()];
    let mut nodes = Vec::new();
    for (i, n) in sk.nodes.iter().enumerate() {
        if n.degree > 0 {
            map[i] = nodes.len();
            nodes.push(n.clone());
        }
    }
    for b in &mut sk.branches {
        b.a = map[b.a];
        b.b = map[b.b];
    }
    sk.nodes = nodes;
}

fn reverse_branch(b: &mut SkeletonBranch) {
    b.points.reverse();
    b.radii.reverse();
    std::mem::swap(&mut b.a, &mut b.b);
}

fn smooth_branch(b: &mut SkeletonBranch) {
    let n = b.points.len();
    if n < 5 {
        return;
    }
    let src = b.points.clone();
    for i in 2..n - 2 {
        b.points[i] = (src[i - 2] + src[i - 1] + src[i] + src[i + 1] + src[i + 2]) * 0.2;
    }
}

/// Squared Euclidean distance transform: distance (in cells) from each foreground cell to
/// the nearest background cell centre.
fn edt(mask: &[u8], nx: usize, ny: usize) -> Vec<f64> {
    const INF: f64 = 1e20;
    let mut f: Vec<f64> = mask.iter().map(|&m| if m == 1 { INF } else { 0.0 }).collect();
    let mut buf = vec![0.0; nx.max(ny)];
    let mut out = vec![0.0; nx.max(ny)];
    // Columns.
    for x in 0..nx {
        for y in 0..ny {
            buf[y] = f[y * nx + x];
        }
        dt1d(&buf[..ny], &mut out[..ny]);
        for y in 0..ny {
            f[y * nx + x] = out[y];
        }
    }
    // Rows.
    for y in 0..ny {
        buf[..nx].copy_from_slice(&f[y * nx..(y + 1) * nx]);
        dt1d(&buf[..nx], &mut out[..nx]);
        f[y * nx..(y + 1) * nx].copy_from_slice(&out[..nx]);
    }
    f
}

/// 1D squared distance transform (lower envelope of parabolas).
fn dt1d(f: &[f64], d: &mut [f64]) {
    let n = f.len();
    if n == 0 {
        return;
    }
    let mut v = vec![0usize; n];
    let mut z = vec![0.0f64; n + 1];
    let mut k = 0usize;
    z[0] = f64::NEG_INFINITY;
    z[1] = f64::INFINITY;
    let inter = |q: usize, p: usize| -> f64 {
        ((f[q] + (q * q) as f64) - (f[p] + (p * p) as f64)) / (2.0 * (q as f64 - p as f64))
    };
    for q in 1..n {
        let mut s = inter(q, v[k]);
        while s <= z[k] && k > 0 {
            k -= 1;
            s = inter(q, v[k]);
        }
        k += 1;
        v[k] = q;
        z[k] = s;
        z[k + 1] = f64::INFINITY;
    }
    k = 0;
    for (q, dq) in d.iter_mut().enumerate().take(n) {
        while z[k + 1] < q as f64 {
            k += 1;
        }
        let p = v[k];
        let dx = q as f64 - p as f64;
        *dq = dx * dx + f[p];
    }
}

/// Neighbour offsets P2..P9 (N, NE, E, SE, S, SW, W, NW) for Y-down grids.
const NB: [(i64, i64); 8] = [(0, -1), (1, -1), (1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1)];

fn neighbours(img: &[u8], nx: usize, ny: usize, i: usize) -> [u8; 8] {
    let x = (i % nx) as i64;
    let y = (i / nx) as i64;
    let mut out = [0u8; 8];
    for (k, (dx, dy)) in NB.iter().enumerate() {
        let (xx, yy) = (x + dx, y + dy);
        if xx >= 0 && yy >= 0 && (xx as usize) < nx && (yy as usize) < ny {
            out[k] = img[yy as usize * nx + xx as usize];
        }
    }
    out
}

fn zhang_suen(img: &mut [u8], nx: usize, ny: usize) {
    let mut fg: Vec<usize> = (0..img.len()).filter(|&i| img[i] == 1).collect();
    let mut del = Vec::new();
    for _ in 0..10_000 {
        let mut changed = false;
        for step in 0..2 {
            del.clear();
            for &i in &fg {
                let p = neighbours(img, nx, ny, i);
                let b: u8 = p.iter().sum();
                if !(2..=6).contains(&b) {
                    continue;
                }
                let a = (0..8).filter(|&k| p[k] == 0 && p[(k + 1) % 8] == 1).count();
                if a != 1 {
                    continue;
                }
                let (p2, p4, p6, p8) = (p[0], p[2], p[4], p[6]);
                let ok = if step == 0 {
                    p2 * p4 * p6 == 0 && p4 * p6 * p8 == 0
                } else {
                    p2 * p4 * p8 == 0 && p2 * p6 * p8 == 0
                };
                if ok {
                    del.push(i);
                }
            }
            if !del.is_empty() {
                changed = true;
                for &i in &del {
                    img[i] = 0;
                }
                fg.retain(|&i| img[i] == 1);
            }
        }
        if !changed {
            break;
        }
    }
}

/// Remove pixels whose removal keeps their neighbours 8-connected (and that are not end
/// points), leaving a strictly one-pixel-wide skeleton.
fn remove_staircase(img: &mut [u8], nx: usize, ny: usize) {
    let pixels: Vec<usize> = (0..img.len()).filter(|&i| img[i] == 1).collect();
    for i in pixels {
        let p = neighbours(img, nx, ny, i);
        let count: u8 = p.iter().sum();
        if count < 2 {
            continue;
        }
        if neighbour_components(&p) == 1 {
            img[i] = 0;
        }
    }
}

/// Number of 8-connected components among the set neighbours of a pixel (within the ring).
fn neighbour_components(p: &[u8; 8]) -> usize {
    let mut comp = [usize::MAX; 8];
    let mut c = 0;
    for s in 0..8 {
        if p[s] == 0 || comp[s] != usize::MAX {
            continue;
        }
        let mut stack = vec![s];
        comp[s] = c;
        while let Some(k) = stack.pop() {
            let (kx, ky) = NB[k];
            for (m, &(mx, my)) in NB.iter().enumerate() {
                if p[m] == 1 && comp[m] == usize::MAX && (kx - mx).abs() <= 1 && (ky - my).abs() <= 1 {
                    comp[m] = c;
                    stack.push(m);
                }
            }
        }
        c += 1;
    }
    c
}

struct RawBranch {
    a: usize,
    b: usize,
    pixels: Vec<usize>,
}

struct RawGraph {
    node_pixels: Vec<Vec<usize>>,
    branches: Vec<RawBranch>,
}

fn extract_graph(img: &[u8], nx: usize, ny: usize) -> RawGraph {
    let n = img.len();
    let nb_idx = |i: usize| -> Vec<usize> {
        let x = (i % nx) as i64;
        let y = (i / nx) as i64;
        let mut v = Vec::with_capacity(8);
        // 4-neighbours first, then diagonals.
        for &(dx, dy) in &[(0, -1), (1, 0), (0, 1), (-1, 0), (1, -1), (1, 1), (-1, 1), (-1, -1)] {
            let (xx, yy) = (x + dx, y + dy);
            if xx >= 0 && yy >= 0 && (xx as usize) < nx && (yy as usize) < ny {
                let j = yy as usize * nx + xx as usize;
                if img[j] == 1 {
                    v.push(j);
                }
            }
        }
        v
    };
    let mut node_of = vec![usize::MAX; n];
    let mut node_pixels: Vec<Vec<usize>> = Vec::new();
    let is_node_px: Vec<bool> = (0..n).map(|i| img[i] == 1 && nb_idx(i).len() != 2).collect();
    for i in 0..n {
        if !is_node_px[i] || node_of[i] != usize::MAX {
            continue;
        }
        let id = node_pixels.len();
        let mut cluster = vec![i];
        node_of[i] = id;
        let mut k = 0;
        while k < cluster.len() {
            for j in nb_idx(cluster[k]) {
                if is_node_px[j] && node_of[j] == usize::MAX {
                    node_of[j] = id;
                    cluster.push(j);
                }
            }
            k += 1;
        }
        node_pixels.push(cluster);
    }
    let mut visited = vec![false; n];
    let mut branches = Vec::new();
    let trace_from = |start_node: usize,
                      node_pixels: &mut Vec<Vec<usize>>,
                      node_of: &mut Vec<usize>,
                      visited: &mut Vec<bool>,
                      branches: &mut Vec<RawBranch>| {
        let pixels_of_node = node_pixels[start_node].clone();
        for &np in &pixels_of_node {
            for first in nb_idx(np) {
                if node_of[first] != usize::MAX || visited[first] {
                    continue;
                }
                let mut chain = vec![first];
                visited[first] = true;
                let mut prev = np;
                let mut cur = first;
                let mut end = None;
                for _ in 0..n {
                    let nbs = nb_idx(cur);
                    // Reached a node (other than stepping straight back)?
                    if let Some(&nn) = nbs.iter().find(|&&j| node_of[j] != usize::MAX && j != prev) {
                        end = Some(node_of[nn]);
                        break;
                    }
                    let next =
                        nbs.into_iter().find(|&j| j != prev && !visited[j] && node_of[j] == usize::MAX);
                    match next {
                        Some(j) => {
                            visited[j] = true;
                            chain.push(j);
                            prev = cur;
                            cur = j;
                        }
                        None => break,
                    }
                }
                let end = match end {
                    Some(e) => e,
                    None => {
                        // Dead end (or a loop that returned to its start through the start
                        // pixel): end at a new node on the last pixel unless it touches the start.
                        if nb_idx(cur).contains(&np) && chain.len() > 2 {
                            start_node
                        } else {
                            let last = chain.pop().unwrap_or(cur);
                            let id = node_pixels.len();
                            node_pixels.push(vec![last]);
                            node_of[last] = id;
                            id
                        }
                    }
                };
                branches.push(RawBranch { a: start_node, b: end, pixels: chain });
            }
        }
    };
    let initial_nodes = node_pixels.len();
    for s in 0..initial_nodes {
        trace_from(s, &mut node_pixels, &mut node_of, &mut visited, &mut branches);
    }
    // Pure cycles: no node pixels at all on them.
    for i in 0..n {
        if img[i] == 1 && !visited[i] && node_of[i] == usize::MAX {
            let id = node_pixels.len();
            node_pixels.push(vec![i]);
            node_of[i] = id;
            visited[i] = true;
            trace_from(id, &mut node_pixels, &mut node_of, &mut visited, &mut branches);
        }
    }
    RawGraph { node_pixels, branches }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::polygon::polygons_from_rings;

    fn p(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    #[test]
    fn bar_skeleton_is_centre_line() {
        let polys = polygons_from_rings(&[vec![p(0., 0.), p(30., 0.), p(30., 3.), p(0., 3.)]]);
        let sk = skeleton(&polys, &SkeletonOptions::default());
        let path = sk.longest_path().unwrap();
        assert!(path.length() > 22.0, "{}", path.length());
        for q in &path.points {
            assert!((q.y - 1.5).abs() < 0.5, "{q:?}");
        }
        let w = path.mean_width();
        assert!((w - 3.0).abs() < 0.8, "{w}");
    }

    #[test]
    fn ring_skeleton_is_cycle() {
        let mut outer = Vec::new();
        let mut inner = Vec::new();
        for i in 0..120 {
            let a = i as f64 / 120.0 * std::f64::consts::TAU;
            outer.push(p(20.0 * a.cos(), 20.0 * a.sin()));
            inner.push(p(16.0 * a.cos(), 16.0 * a.sin()));
        }
        let polys = polygons_from_rings(&[outer, inner]);
        let sk = skeleton(&polys, &SkeletonOptions::default());
        let total = sk.total_length();
        let expect = std::f64::consts::TAU * 18.0;
        assert!((total - expect).abs() < 0.1 * expect, "{total} vs {expect}");
        // No end points.
        assert!(sk.nodes.iter().all(|n| n.degree != 1), "{:?}", sk.nodes);
    }

    #[test]
    fn plus_shape_has_junction() {
        let ring = vec![
            p(-2., -15.),
            p(2., -15.),
            p(2., -2.),
            p(15., -2.),
            p(15., 2.),
            p(2., 2.),
            p(2., 15.),
            p(-2., 15.),
            p(-2., 2.),
            p(-15., 2.),
            p(-15., -2.),
            p(-2., -2.),
        ];
        let polys = polygons_from_rings(&[ring]);
        let sk = skeleton(&polys, &SkeletonOptions::default());
        let ends = sk.nodes.iter().filter(|n| n.degree == 1).count();
        assert_eq!(ends, 4, "{:?}", sk.nodes);
        let lp = sk.longest_path().unwrap();
        assert!(lp.length() > 22.0);
    }

    #[test]
    fn edt_matches_brute_force() {
        let nx = 9;
        let ny = 7;
        let mut mask = vec![0u8; nx * ny];
        for y in 1..6 {
            for x in 1..8 {
                if !(x == 4 && y == 3) {
                    mask[y * nx + x] = 1;
                }
            }
        }
        let d = edt(&mask, nx, ny);
        for (i, di) in d.iter().enumerate() {
            let (x, y) = ((i % nx) as f64, (i / nx) as f64);
            let mut best = f64::INFINITY;
            for (j, m) in mask.iter().enumerate() {
                if *m == 0 {
                    let (bx, by) = ((j % nx) as f64, (j / nx) as f64);
                    best = best.min((x - bx).powi(2) + (y - by).powi(2));
                }
            }
            assert!((di - best).abs() < 1e-9, "{i}: {di} vs {best}");
        }
    }

    #[test]
    fn degenerate_inputs() {
        assert!(skeleton(&[], &SkeletonOptions::default()).is_empty());
        // Tiny shape still gives something.
        let polys = polygons_from_rings(&[vec![p(0., 0.), p(0.5, 0.), p(0.5, 0.5), p(0., 0.5)]]);
        let sk = skeleton(&polys, &SkeletonOptions::default());
        assert!(sk.longest_path().is_some());
    }
}
