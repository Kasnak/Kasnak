//! Outline → embroidery strokes: the centre lines of a glyph's strokes with their width
//! profile, found on the skeleton (medial axis) of the filled outline.
//!
//! 1. **Skeleton** of each connected part (`kasnak_geom::skeleton`, a fine grid: about a
//!    twelfth of the typical stroke width per cell).
//! 2. **Clean-up**: spurs into corners (short leaf branches ending in a point) are removed;
//!    nodes of degree two are merged.
//! 3. **Junctions**: at every junction the two branches that continue each other best
//!    (largest angle, at least `pair_min_deg`) become one stroke passing through; the other
//!    branches end at the junction (on the body of the through stroke, so the joint analysis
//!    of the stroke fonts leaves them unextended: the through column covers them).
//! 4. **Chains** of branches become strokes; closed chains are loops (o, 0). Positions and
//!    widths (`2 × skeleton radius`) are smoothed; strokes are split at sharp corners.
//! 5. **Free ends** are extended along their direction up to the outline, with the width
//!    measured across the shape on the way, so square, round and slanted terminals keep their
//!    shape.
//! 6. **Check**: if the strokes do not cover the part well (or overshoot it), the part is
//!    kept as a fill area instead.
//!
//! Coordinates are `.kasfont` units (cap height 700, Y up).

use std::collections::HashMap;

use kasnak_core::Point;
use kasnak_geom::{Polygon, SegmentIndex, SkeletonOptions, skeleton};

/// Conversion settings (tuned per built-in font; defaults for user fonts).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Params {
    /// Skeleton grid cell as a fraction of the part's width estimate.
    pub cell_ratio: f64,
    /// Turning angle (degrees) above which a stroke is split into two (a corner).
    pub corner_deg: f64,
    /// Smallest angle (degrees) between two branches that continue through a junction.
    pub pair_min_deg: f64,
    /// Leaf branches shorter than this many junction radii that end in a point are spurs.
    pub spur_ratio: f64,
    /// Smoothing window of centre lines as a fraction of the local width.
    pub smooth: f64,
    /// Parts whose strokes cover less than this fraction (or overshoot more) become fills.
    pub min_coverage: f64,
    /// Force one width (font units) for every stroke: monoline fonts and the small-text font.
    pub monoline: Option<f64>,
    /// Multiply measured widths (fine weight tuning).
    pub width_scale: f64,
    /// Narrowest stroke width (font units); thinner strokes (hairlines) are widened.
    pub min_width: f64,
}

impl Default for Params {
    fn default() -> Self {
        Params {
            cell_ratio: 1.0 / 12.0,
            corner_deg: 52.0,
            pair_min_deg: 120.0,
            spur_ratio: 2.4,
            smooth: 0.6,
            min_coverage: 0.72,
            monoline: None,
            width_scale: 1.0,
            min_width: 0.0,
        }
    }
}

/// A stroke before curve fitting: centre polyline with the width at every point.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RawStroke {
    pub pts: Vec<Point>,
    pub widths: Vec<f64>,
    pub closed: bool,
    /// Free ends (extended to the outline here); other ends are joints.
    pub free: [bool; 2],
}

/// Result for one glyph.
#[derive(Debug, Clone, Default)]
pub(crate) struct Strokified {
    pub strokes: Vec<RawStroke>,
    /// Parts kept as fill areas.
    pub areas: Vec<Polygon>,
    /// Parts that became areas, with the reason (for the conversion notes).
    pub problems: Vec<String>,
}

// ---------------------------------------------------------------------------------------
// Graph
// ---------------------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct Br {
    a: usize,
    b: usize,
    pts: Vec<Point>,
    r: Vec<f64>,
}

impl Br {
    fn len(&self) -> f64 {
        self.pts.windows(2).map(|w| w[0].dist(w[1])).sum()
    }
    fn reversed(&self) -> Br {
        let mut pts = self.pts.clone();
        pts.reverse();
        let mut r = self.r.clone();
        r.reverse();
        Br { a: self.b, b: self.a, pts, r }
    }
}

#[derive(Debug, Clone, Default)]
struct Graph {
    pos: Vec<Point>,
    rad: Vec<f64>,
    brs: Vec<Option<Br>>,
}

impl Graph {
    fn degree(&self, n: usize) -> usize {
        self.brs.iter().flatten().map(|b| usize::from(b.a == n) + usize::from(b.b == n)).sum()
    }

    fn live(&self) -> impl Iterator<Item = (usize, &Br)> {
        self.brs.iter().enumerate().filter_map(|(i, b)| b.as_ref().map(|b| (i, b)))
    }

    /// Remove spurs: leaf branches at a junction that are short and end in a point (radius at
    /// the tip well below the junction's), or very short.
    fn prune(&mut self, ratio: f64, cell: f64) {
        for _ in 0..200 {
            let mut best: Option<(usize, f64)> = None;
            for (i, b) in self.live() {
                let (da, db) = (self.degree(b.a), self.degree(b.b));
                let (junction, tip) = if da == 1 && db >= 3 {
                    (b.b, b.a)
                } else if db == 1 && da >= 3 {
                    (b.a, b.b)
                } else {
                    continue;
                };
                let rj = self.rad[junction].max(cell);
                let len = b.len();
                let pointed = self.rad[tip] < 0.5 * rj;
                let spur = len < 1.0 * rj + cell || (pointed && len < ratio * rj);
                if spur && best.is_none_or(|(_, l)| len < l) {
                    best = Some((i, len));
                }
            }
            let Some((i, _)) = best else { break };
            self.brs[i] = None;
            self.merge();
        }
        self.merge();
    }

    /// Merge nodes of degree two that join two different branches.
    fn merge(&mut self) {
        loop {
            let mut done = true;
            for n in 0..self.pos.len() {
                let ids: Vec<usize> =
                    self.live().filter(|(_, b)| b.a == n || b.b == n).map(|(i, _)| i).collect();
                if ids.len() != 2 || self.degree(n) != 2 {
                    continue;
                }
                let (i, j) = (ids[0], ids[1]);
                let (Some(b1), Some(b2)) = (self.brs[i].clone(), self.brs[j].clone()) else { continue };
                let b1 = if b1.b == n { b1 } else { b1.reversed() };
                let b2 = if b2.a == n { b2 } else { b2.reversed() };
                let mut pts = b1.pts;
                pts.extend_from_slice(&b2.pts[1..]);
                let mut r = b1.r;
                r.extend_from_slice(&b2.r[1..]);
                self.brs[i] = Some(Br { a: b1.a, b: b2.b, pts, r });
                self.brs[j] = None;
                done = false;
                break;
            }
            if done {
                break;
            }
        }
    }
}

fn graph_of(polys: &[Polygon], cell: f64) -> Graph {
    let sk = skeleton(polys, &SkeletonOptions { cell, max_cells: 600_000, prune_ratio: 1.4 });
    let mut g = Graph {
        pos: sk.nodes.iter().map(|n| n.pos).collect(),
        rad: sk.nodes.iter().map(|n| n.radius).collect(),
        brs: Vec::new(),
    };
    for b in sk.branches {
        if b.points.len() >= 2 {
            g.brs.push(Some(Br { a: b.a, b: b.b, pts: b.points, r: b.radii }));
        }
    }
    g
}

// ---------------------------------------------------------------------------------------
// Chains
// ---------------------------------------------------------------------------------------

/// Point at arc distance `d` from the start of `pts` (clamped).
fn point_along(pts: &[Point], d: f64) -> Point {
    let mut acc = 0.0;
    for w in pts.windows(2) {
        let l = w[0].dist(w[1]);
        if acc + l >= d {
            let t = if l > 1e-12 { (d - acc) / l } else { 0.0 };
            return w[0].lerp(w[1], t);
        }
        acc += l;
    }
    pts[pts.len() - 1]
}

#[derive(Debug, Clone)]
struct Chain {
    pts: Vec<Point>,
    r: Vec<f64>,
    closed: bool,
    /// Ends that are leaves of the skeleton (free stroke ends).
    free: [bool; 2],
}

/// Half-end id: `2 · branch + (0 = a end, 1 = b end)`.
fn chains(g: &Graph, pair_min_deg: f64, cell: f64) -> Vec<Chain> {
    // Pair half-ends at every node.
    let mut partner: HashMap<usize, usize> = HashMap::new();
    let pair_min = pair_min_deg.to_radians();
    for n in 0..g.pos.len() {
        let ends: Vec<(usize, Point)> = g
            .live()
            .flat_map(|(i, b)| {
                let mut v = Vec::new();
                let probe = |pts: &[Point]| {
                    let len: f64 = pts.windows(2).map(|w| w[0].dist(w[1])).sum();
                    let d = (1.5 * g.rad[n]).max(3.0 * cell).min(0.5 * len);
                    (point_along(pts, d.max(1e-6)) - g.pos[n]).normalized()
                };
                if b.a == n {
                    v.push((2 * i, probe(&b.pts)));
                }
                if b.b == n {
                    let rev: Vec<Point> = b.pts.iter().rev().copied().collect();
                    v.push((2 * i + 1, probe(&rev)));
                }
                v
            })
            .collect();
        if ends.len() == 2 {
            // A cycle through a degree-2 node, or a smooth continuation.
            partner.insert(ends[0].0, ends[1].0);
            partner.insert(ends[1].0, ends[0].0);
            continue;
        }
        let mut free: Vec<(usize, Point)> = ends;
        while free.len() >= 2 {
            let mut best: Option<(f64, usize, usize)> = None;
            for x in 0..free.len() {
                for y in x + 1..free.len() {
                    let ang = free[x].1.dot(free[y].1).clamp(-1.0, 1.0).acos();
                    if best.is_none_or(|b| ang > b.0) {
                        best = Some((ang, x, y));
                    }
                }
            }
            let Some((ang, x, y)) = best else { break };
            if ang < pair_min {
                break;
            }
            partner.insert(free[x].0, free[y].0);
            partner.insert(free[y].0, free[x].0);
            free.remove(y);
            free.remove(x);
        }
    }

    let nbr = g.brs.len();
    let mut used = vec![false; nbr];
    let mut out = Vec::new();
    for start in 0..nbr {
        if used[start] || g.brs[start].is_none() {
            continue;
        }
        // Walk backwards from the a end of `start` to the first branch of the chain.
        let mut first = (start, 0usize); // (branch, end we enter at)
        let mut guard = 0;
        while let Some(&p) = partner.get(&(2 * first.0 + first.1)) {
            let (j, e) = (p / 2, p % 2);
            if j == start || guard > nbr {
                break;
            }
            first = (j, 1 - e);
            guard += 1;
        }
        // Walk forwards.
        let mut pts: Vec<Point> = Vec::new();
        let mut r: Vec<f64> = Vec::new();
        let mut cur = first;
        let mut closed = false;
        let first_node;
        {
            let b = g.brs[cur.0].as_ref().expect("live branch");
            first_node = if cur.1 == 0 { b.a } else { b.b };
        }
        let mut last_node = first_node;
        for _ in 0..=nbr {
            if used[cur.0] {
                break;
            }
            used[cur.0] = true;
            let b = g.brs[cur.0].as_ref().expect("live branch");
            let b = if cur.1 == 0 { b.clone() } else { b.reversed() };
            let skip = usize::from(!pts.is_empty());
            pts.extend_from_slice(&b.pts[skip.min(b.pts.len())..]);
            r.extend_from_slice(&b.r[skip.min(b.r.len())..]);
            last_node = b.b;
            let far = 2 * cur.0 + (1 - cur.1);
            match partner.get(&far) {
                Some(&p) => {
                    let (j, e) = (p / 2, p % 2);
                    if used[j] {
                        closed = j == first.0 && e == first.1;
                        break;
                    }
                    cur = (j, e);
                }
                None => break,
            }
        }
        if pts.len() < 2 {
            continue;
        }
        if closed && pts.len() > 2 && pts[0].dist(pts[pts.len() - 1]) < 1e-9 {
            pts.pop();
            r.pop();
        }
        let free = [!closed && g.degree(first_node) == 1, !closed && g.degree(last_node) == 1];
        out.push(Chain { pts, r, closed, free });
    }
    out
}

// ---------------------------------------------------------------------------------------
// Smoothing, corners, ends
// ---------------------------------------------------------------------------------------

/// Resample a chain at roughly `step` spacing (keeps the ends; closed chains wrap).
fn resample(c: &Chain, step: f64) -> Chain {
    let n = c.pts.len();
    let segs = if c.closed { n } else { n - 1 };
    let mut cum = vec![0.0];
    for i in 0..segs {
        let l = c.pts[i].dist(c.pts[(i + 1) % n]);
        cum.push(cum[i] + l);
    }
    let total = cum[segs];
    if total < 1e-9 {
        return c.clone();
    }
    let m = ((total / step).ceil() as usize).max(1);
    let count = if c.closed { m } else { m + 1 };
    let mut pts = Vec::with_capacity(count);
    let mut r = Vec::with_capacity(count);
    let mut i = 0;
    for j in 0..count {
        let s = total * j as f64 / m as f64;
        while i + 1 < segs && cum[i + 1] < s {
            i += 1;
        }
        let l = (cum[i + 1] - cum[i]).max(1e-12);
        let t = ((s - cum[i]) / l).clamp(0.0, 1.0);
        let (a, b) = (c.pts[i], c.pts[(i + 1) % n]);
        pts.push(a.lerp(b, t));
        r.push(c.r[i] + (c.r[(i + 1) % n] - c.r[i]) * t);
    }
    Chain { pts, r, closed: c.closed, free: c.free }
}

/// Moving average with a window of `half` points on each side (ends fixed on open chains).
fn smooth_points(pts: &[Point], closed: bool, half: usize) -> Vec<Point> {
    let n = pts.len();
    if half == 0 || n < 3 {
        return pts.to_vec();
    }
    (0..n)
        .map(|i| {
            if !closed && (i == 0 || i == n - 1) {
                return pts[i];
            }
            let h = if closed { half } else { half.min(i).min(n - 1 - i) };
            let mut acc = Point::ZERO;
            let mut k = 0.0;
            for d in -(h as i64)..=(h as i64) {
                let j = (i as i64 + d).rem_euclid(n as i64) as usize;
                acc += pts[j];
                k += 1.0;
            }
            acc * (1.0 / k)
        })
        .collect()
}

fn smooth_values(v: &[f64], closed: bool, half: usize) -> Vec<f64> {
    let n = v.len();
    if half == 0 || n < 3 {
        return v.to_vec();
    }
    // Median of 5 first (kills single-cell spikes), then a moving average.
    let med: Vec<f64> = (0..n)
        .map(|i| {
            let mut w: Vec<f64> = (-2i64..=2)
                .filter_map(|d| {
                    let j = i as i64 + d;
                    if closed {
                        Some(v[j.rem_euclid(n as i64) as usize])
                    } else {
                        (0..n as i64).contains(&j).then(|| v[j as usize])
                    }
                })
                .collect();
            w.sort_by(f64::total_cmp);
            w[w.len() / 2]
        })
        .collect();
    (0..n)
        .map(|i| {
            let h = if closed { half } else { half.min(i).min(n - 1 - i) };
            let mut acc = 0.0;
            for d in -(h as i64)..=(h as i64) {
                acc += med[(i as i64 + d).rem_euclid(n as i64) as usize];
            }
            acc / (2 * h + 1) as f64
        })
        .collect()
}

/// Indices of sharp corners of a chain: places where the direction turns by at least
/// `corner_deg` within about one stroke width while the centre line before and after is
/// much straighter (so round letters, whose curvature is spread out, have no corners).
fn corners(pts: &[Point], r: &[f64], closed: bool, corner_deg: f64, cell: f64) -> Vec<usize> {
    let n = pts.len();
    if n < 5 {
        return Vec::new();
    }
    let cum: Vec<f64> = std::iter::once(0.0)
        .chain(pts.windows(2).scan(0.0, |acc, w| {
            *acc += w[0].dist(w[1]);
            Some(*acc)
        }))
        .collect();
    let open_len = cum[n - 1];
    let total = open_len + if closed { pts[n - 1].dist(pts[0]) } else { 0.0 };
    let at = |s: f64| -> Point {
        let s = if closed { s.rem_euclid(total) } else { s.clamp(0.0, open_len) };
        let i = cum.partition_point(|&c| c <= s).clamp(1, n);
        if i >= n {
            if !closed {
                return pts[n - 1];
            }
            let l = pts[n - 1].dist(pts[0]).max(1e-12);
            return pts[n - 1].lerp(pts[0], ((s - cum[n - 1]) / l).clamp(0.0, 1.0));
        }
        let (a, b) = (pts[i - 1], pts[i]);
        let l = (cum[i] - cum[i - 1]).max(1e-12);
        a.lerp(b, ((s - cum[i - 1]) / l).clamp(0.0, 1.0))
    };
    let inside = |s: f64| closed || (0.0..=open_len).contains(&s);
    // Direction of the chord from s0 to s1, if both lie on the chain and it is not tiny.
    let chord = |s0: f64, s1: f64| -> Option<Point> {
        if !inside(s0) || !inside(s1) {
            return None;
        }
        let d = at(s1) - at(s0);
        (d.length() > 0.4 * (s1 - s0).abs()).then(|| d.normalized())
    };
    let angle = |a: Option<Point>, b: Option<Point>| -> f64 {
        match (a, b) {
            (Some(a), Some(b)) => a.dot(b).clamp(-1.0, 1.0).acos(),
            _ => 0.0,
        }
    };
    let lim = corner_deg.to_radians();
    let mut turn = vec![0.0f64; n];
    for i in 0..n {
        let s = cum[i];
        let h = r[i].max(3.0 * cell);
        let before = chord(s - 2.0 * h, s - h);
        let after = chord(s + h, s + 2.0 * h);
        let (Some(_), Some(_)) = (before, after) else { continue };
        let tc = angle(before, after);
        if tc < lim {
            continue;
        }
        let tl = angle(chord(s - 4.0 * h, s - 3.0 * h), before);
        let tr = angle(after, chord(s + 3.0 * h, s + 4.0 * h));
        if tc >= 2.2 * tl.max(tr) {
            turn[i] = tc;
        }
    }
    let mut out = Vec::new();
    for i in 0..n {
        if turn[i] <= 0.0 {
            continue;
        }
        let h = 2.0 * r[i].max(3.0 * cell);
        let is_max = (0..n).all(|j| {
            let d = if closed {
                let x = (cum[i] - cum[j]).abs();
                x.min(total - x)
            } else {
                (cum[i] - cum[j]).abs()
            };
            d > h || turn[j] < turn[i] || (turn[j] == turn[i] && j >= i)
        });
        if is_max {
            out.push(i);
        }
    }
    out
}

/// Extend a free end along its direction up to the outline, measuring the width across the
/// shape on the way. `pts` / `w` end at the free end; returns the extension points.
fn extend_end(pts: &[Point], w: &[f64], index: &SegmentIndex, cell: f64) -> (Vec<Point>, Vec<f64>) {
    let n = pts.len();
    let e = pts[n - 1];
    // Typical width near the end (the skeleton radius shrinks right at the tip).
    let w_end = {
        let k = n.saturating_sub(6);
        let mut v: Vec<f64> = w[k..n.saturating_sub(1).max(k + 1).min(n)].to_vec();
        if v.is_empty() {
            v.push(w[n - 1]);
        }
        v.sort_by(f64::total_cmp);
        v[v.len() / 2].max(2.0 * cell)
    };
    let back = point_along(&pts.iter().rev().copied().collect::<Vec<_>>(), (0.6 * w_end).max(2.0 * cell));
    let t = (e - back).normalized();
    if t.length() < 0.5 {
        return (Vec::new(), Vec::new());
    }
    let reach = index.ray_hit(e, t, 0.0, 4.0 * w_end).map(|h| h.0).unwrap_or(0.5 * w_end);
    let inset = (0.04 * w_end).clamp(0.4, 2.5);
    let d = reach - inset;
    if d <= 0.5 {
        return (Vec::new(), Vec::new());
    }
    let nrm = Point::new(-t.y, t.x);
    let step = (w_end / 6.0).max(cell);
    let k = (d / step).ceil() as usize;
    let mut ep = Vec::with_capacity(k);
    let mut ew = Vec::with_capacity(k);
    for j in 1..=k {
        let s = (j as f64 * step).min(d);
        let q = e + t * s;
        let side = |dir: Point| index.ray_hit(q, dir, 0.0, 1.5 * w_end).map(|h| h.0).unwrap_or(0.0);
        let (l, r) = (side(nrm), side(-nrm));
        let shift = ((l - r) / 2.0).clamp(-0.25 * w_end, 0.25 * w_end);
        let width = (l + r).clamp(0.3 * w_end, 1.3 * w_end);
        ep.push(q + nrm * shift);
        ew.push(width);
    }
    (ep, ew)
}

// ---------------------------------------------------------------------------------------
// Coverage check
// ---------------------------------------------------------------------------------------

/// Fraction of the part covered by the stroke columns, and fraction of the column edges
/// lying inside the (slightly grown) part.
fn coverage(poly: &Polygon, strokes: &[RawStroke], grid: f64, tol: f64) -> (f64, f64) {
    let b = poly.bounds();
    let (mut inside, mut covered) = (0usize, 0usize);
    let mut y = b.min.y + grid / 2.0;
    while y < b.max.y {
        let mut x = b.min.x + grid / 2.0;
        while x < b.max.x {
            let p = Point::new(x, y);
            if poly.contains(p) {
                inside += 1;
                if strokes.iter().any(|s| covers(s, p, tol)) {
                    covered += 1;
                }
            }
            x += grid;
        }
        y += grid;
    }
    let recall = if inside == 0 { 1.0 } else { covered as f64 / inside as f64 };
    let (mut edge, mut ok) = (0usize, 0usize);
    for s in strokes {
        let n = s.pts.len();
        for i in 0..n {
            let prev = if i > 0 { s.pts[i - 1] } else { s.pts[i] };
            let next = if i + 1 < n { s.pts[i + 1] } else { s.pts[i] };
            let t = (next - prev).normalized();
            if t.length() < 0.5 {
                continue;
            }
            let nrm = Point::new(-t.y, t.x);
            for side in [1.0, -1.0] {
                let q = s.pts[i] + nrm * (side * s.widths[i] / 2.0);
                edge += 1;
                if poly.contains(q) || poly.boundary_distance(q) <= tol {
                    ok += 1;
                }
            }
        }
    }
    let precision = if edge == 0 { 1.0 } else { ok as f64 / edge as f64 };
    (recall, precision)
}

fn covers(s: &RawStroke, p: Point, tol: f64) -> bool {
    let n = s.pts.len();
    let segs = if s.closed { n } else { n.saturating_sub(1) };
    if n == 1 {
        return s.pts[0].dist(p) <= s.widths[0] / 2.0 + tol;
    }
    for i in 0..segs {
        let (a, b) = (s.pts[i], s.pts[(i + 1) % n]);
        let d = b - a;
        let l2 = d.dot(d);
        let t = if l2 > 1e-12 { ((p - a).dot(d) / l2).clamp(0.0, 1.0) } else { 0.0 };
        let w = s.widths[i] + (s.widths[(i + 1) % n] - s.widths[i]) * t;
        if (a + d * t).dist(p) <= w / 2.0 + tol {
            return true;
        }
    }
    false
}

// ---------------------------------------------------------------------------------------
// Entry point
// ---------------------------------------------------------------------------------------

/// A stroke across a small blob (dot, period): along its principal axis (vertical when it
/// is round), from outline to outline.
fn blob_stroke(poly: &Polygon, index: &SegmentIndex, cell: f64) -> Option<RawStroke> {
    let c = kasnak_geom::centroid(std::slice::from_ref(poly))?;
    let ax = kasnak_geom::principal_axis(std::slice::from_ref(poly))?;
    let dir = if ax.elongation() < 1.15 { Point::new(0.0, 1.0) } else { ax.direction() };
    let size = poly.bounds().width().max(poly.bounds().height());
    let fwd = index.ray_hit(c, dir, 0.0, 2.0 * size)?.0;
    let bwd = index.ray_hit(c, -dir, 0.0, 2.0 * size)?.0;
    let (a, b) = (c - dir * bwd, c + dir * fwd);
    let len = a.dist(b);
    let inset = (0.04 * len).clamp(0.4, 2.5);
    let nrm = Point::new(-dir.y, dir.x);
    let k = ((len / cell.max(len / 40.0)).ceil() as usize).max(2);
    let (mut pts, mut widths) = (Vec::new(), Vec::new());
    for j in 0..=k {
        let s = inset + (len - 2.0 * inset) * j as f64 / k as f64;
        let q = a + dir * s;
        let l = index.ray_hit(q, nrm, 0.0, 2.0 * size).map(|h| h.0).unwrap_or(0.0);
        let r = index.ray_hit(q, -nrm, 0.0, 2.0 * size).map(|h| h.0).unwrap_or(0.0);
        pts.push(q + nrm * ((l - r) / 2.0));
        widths.push(l + r);
    }
    let wmax = widths.iter().copied().fold(0.0, f64::max);
    for w in &mut widths {
        *w = w.max(0.3 * wmax);
    }
    Some(RawStroke { pts, widths, closed: false, free: [true, true] })
}

/// Strokes of one glyph (all its parts). `polys` are the glyph's overlap-free polygons.
pub(crate) fn strokify(polys: &[Polygon], p: &Params) -> Strokified {
    let mut out = Strokified::default();
    for poly in polys {
        let part = std::slice::from_ref(poly);
        let index = SegmentIndex::from_polygons(part);
        let west = kasnak_geom::width_estimate(part).max(1.0);
        let cell = (west * p.cell_ratio).clamp(0.8, 6.0);
        let mut g = graph_of(part, cell);
        g.prune(p.spur_ratio, cell);
        let total: f64 = g.live().map(|(_, b)| b.len()).sum();
        let rmax = g.rad.iter().copied().fold(0.0, f64::max).max(west / 2.0);
        let mut strokes: Vec<RawStroke> = Vec::new();
        if total < 1.2 * rmax {
            if let Some(s) = blob_stroke(poly, &index, cell) {
                strokes.push(s);
            }
        } else {
            for ch in chains(&g, p.pair_min_deg, cell) {
                strokes.extend(chain_strokes(ch, &index, cell, p));
            }
            straighten_joints(&mut strokes, cell);
            snap_joints(&mut strokes, cell);
        }
        for s in &mut strokes {
            for w in &mut s.widths {
                *w = match p.monoline {
                    Some(m) => m,
                    None => (*w * p.width_scale).max(p.min_width),
                };
            }
        }
        let tol = (0.12 * west).max(1.5);
        let (recall, precision) = coverage(poly, &strokes, (west / 5.0).clamp(2.0, 12.0), tol);
        if strokes.is_empty()
            || (p.monoline.is_none() && (recall < p.min_coverage || precision < p.min_coverage))
        {
            out.problems.push(format!(
                "columns cover {:.0} %, overshoot {:.0} %",
                recall * 100.0,
                (1.0 - precision) * 100.0
            ));
            out.areas.push(poly.clone());
        } else {
            out.strokes.extend(strokes);
        }
    }
    out
}

/// A piece of a chain: points, widths, free ends, closed.
type Piece = (Vec<Point>, Vec<f64>, [bool; 2], bool);

/// Smooth a chain, split it at corners and extend its free ends.
fn chain_strokes(ch: Chain, index: &SegmentIndex, cell: f64, p: &Params) -> Vec<RawStroke> {
    let step = cell.max(1.0);
    let ch = resample(&ch, step);
    if ch.pts.len() < 2 {
        return Vec::new();
    }
    let rmed = {
        let mut v = ch.r.clone();
        v.sort_by(f64::total_cmp);
        v[v.len() / 2]
    };
    let half = ((p.smooth * 2.0 * rmed / step).round() as usize).clamp(1, 12);
    let pts = smooth_points(&ch.pts, ch.closed, half);
    let r = smooth_values(&ch.r, ch.closed, half.min(4));
    let mut widths: Vec<f64> = r.iter().map(|&x| 2.0 * x).collect();
    let cut = corners(&pts, &r, ch.closed, p.corner_deg, cell);

    // Split into pieces at corners.
    let mut pieces: Vec<Piece> = Vec::new();
    if cut.is_empty() {
        pieces.push((pts, std::mem::take(&mut widths), ch.free, ch.closed));
    } else if ch.closed {
        let n = pts.len();
        for (k, &c0) in cut.iter().enumerate() {
            let c1 = cut[(k + 1) % cut.len()];
            let mut idx: Vec<usize> = Vec::new();
            let mut i = c0;
            loop {
                idx.push(i);
                if i == c1 && idx.len() > 1 {
                    break;
                }
                i = (i + 1) % n;
                if idx.len() > n + 1 {
                    break;
                }
            }
            pieces.push((
                idx.iter().map(|&i| pts[i]).collect(),
                idx.iter().map(|&i| widths[i]).collect(),
                [false, false],
                false,
            ));
        }
    } else {
        let mut bounds = vec![0];
        bounds.extend(cut.iter().copied());
        bounds.push(pts.len() - 1);
        for (k, w) in bounds.windows(2).enumerate() {
            let (a, b) = (w[0], w[1]);
            if b <= a {
                continue;
            }
            let free = [k == 0 && ch.free[0], k + 2 == bounds.len() && ch.free[1]];
            pieces.push((pts[a..=b].to_vec(), widths[a..=b].to_vec(), free, false));
        }
    }

    let mut out = Vec::new();
    for (mut pts, mut ws, free, closed) in pieces {
        if pts.len() < 2 {
            continue;
        }
        if free[1] {
            let (ep, ew) = extend_end(&pts, &ws, index, cell);
            pts.extend(ep);
            ws.extend(ew);
        }
        if free[0] {
            pts.reverse();
            ws.reverse();
            let (ep, ew) = extend_end(&pts, &ws, index, cell);
            pts.extend(ep);
            ws.extend(ew);
            pts.reverse();
            ws.reverse();
        }
        out.push(RawStroke { pts, widths: ws, closed, free });
    }
    out
}

/// Typical width near one end of a stroke (median of the last few samples).
fn end_width(s: &RawStroke, end: usize) -> f64 {
    let n = s.widths.len();
    let mut v: Vec<f64> =
        if end == 1 { s.widths[n.saturating_sub(6)..].to_vec() } else { s.widths[..6.min(n)].to_vec() };
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

/// Straight line through the part of a stroke just before one of its ends: a point at
/// distance `a` from the end and the direction towards the end.
fn end_line(s: &RawStroke, end: usize, cell: f64) -> Option<(Point, Point, f64)> {
    let pts: Vec<Point> = if end == 1 { s.pts.iter().rev().copied().collect() } else { s.pts.clone() };
    let len: f64 = pts.windows(2).map(|w| w[0].dist(w[1])).sum();
    let r = end_width(s, end) / 2.0;
    let a = r.min(0.35 * len);
    let b = (2.5 * r).min(0.8 * len);
    if b - a < 2.0 * cell {
        return None;
    }
    let (p1, p2) = (point_along(&pts, a), point_along(&pts, b));
    let d = (p1 - p2).normalized();
    (d.length() > 0.5).then_some((p1, d, a))
}

/// Replace the last `a` of a stroke end by a straight segment to `x`.
fn retail(s: &mut RawStroke, end: usize, a: f64, x: Point) {
    if end == 0 {
        s.pts.reverse();
        s.widths.reverse();
    }
    let mut acc = 0.0;
    let mut keep = s.pts.len();
    for i in (1..s.pts.len()).rev() {
        acc += s.pts[i].dist(s.pts[i - 1]);
        if acc >= a {
            keep = i;
            break;
        }
    }
    let keep = keep.max(1);
    let w = s.widths[keep - 1];
    s.pts.truncate(keep);
    s.widths.truncate(keep);
    s.pts.push(x);
    s.widths.push(w);
    if end == 0 {
        s.pts.reverse();
        s.widths.reverse();
    }
}

/// Make joint ends straight. On the skeleton a centre line bends towards a joint over about
/// one stroke width (around the inner corner of an L, into the junction of an n); the
/// columns would bend there too. Each joint end continues the direction its stroke has just
/// before; two strokes meeting at a corner end where those lines cross (like the centre
/// lines of the built-in stroke fonts), so the joint analysis can mitre or bevel them.
fn straighten_joints(strokes: &mut [RawStroke], cell: f64) {
    let ends: Vec<[Point; 2]> = strokes.iter().map(|s| [s.pts[0], s.pts[s.pts.len() - 1]]).collect();
    let mut done = vec![[false; 2]; strokes.len()];
    for i in 0..strokes.len() {
        for end in 0..2 {
            if done[i][end] || strokes[i].closed || strokes[i].free[end] || strokes[i].pts.len() < 3 {
                continue;
            }
            done[i][end] = true;
            let c = ends[i][end];
            let Some((pi, di, ai)) = end_line(&strokes[i], end, cell) else { continue };
            let ri = end_width(&strokes[i], end) / 2.0;
            let partner = (0..strokes.len()).flat_map(|j| [(j, 0usize), (j, 1usize)]).find(|&(j, e)| {
                (j, e) != (i, end)
                    && !done[j][e]
                    && !strokes[j].closed
                    && !strokes[j].free[e]
                    && ends[j][e].dist(c) < 0.5
            });
            let project = |p: Point, d: Point| p + d * (c - p).dot(d).max(0.0);
            match partner.and_then(|(j, e)| end_line(&strokes[j], e, cell).map(|l| (j, e, l))) {
                Some((j, e, (pj, dj, aj))) => {
                    done[j][e] = true;
                    let den = di.cross(dj);
                    let mut x = None;
                    if den.abs() > 15f64.to_radians().sin() {
                        let t = (pj - pi).cross(dj) / den;
                        let u = (pj - pi).cross(di) / den;
                        let q = pi + di * t;
                        if t > 0.0 && u > 0.0 && q.dist(c) < 2.5 * ri {
                            x = Some(q);
                        }
                    }
                    match x {
                        Some(q) => {
                            retail(&mut strokes[i], end, ai, q);
                            retail(&mut strokes[j], e, aj, q);
                        }
                        None => {
                            retail(&mut strokes[i], end, ai, project(pi, di));
                            retail(&mut strokes[j], e, aj, project(pj, dj));
                        }
                    }
                }
                None => retail(&mut strokes[i], end, ai, project(pi, di)),
            }
        }
    }
}

/// Move joint ends that lie near another stroke's centre line onto it, so the joint analysis
/// recognises them (T-junctions).
fn snap_joints(strokes: &mut [RawStroke], cell: f64) {
    let n = strokes.len();
    for i in 0..n {
        for end in 0..2 {
            if strokes[i].free[end] || strokes[i].closed {
                continue;
            }
            let k = if end == 0 { 0 } else { strokes[i].pts.len() - 1 };
            let p = strokes[i].pts[k];
            let reach = (0.3 * strokes[i].widths[k]).max(2.0 * cell);
            let mut best: Option<(f64, Point)> = None;
            for (j, s) in strokes.iter().enumerate() {
                if j == i {
                    continue;
                }
                let m = s.pts.len();
                let segs = if s.closed { m } else { m.saturating_sub(1) };
                for q in 0..segs {
                    let (a, b) = (s.pts[q], s.pts[(q + 1) % m]);
                    let (proj, _) = kasnak_geom::polyline::closest_point_on_segment(p, a, b);
                    let d = proj.dist(p);
                    if d <= reach && best.is_none_or(|x| d < x.0) {
                        best = Some((d, proj));
                    }
                }
            }
            if let Some((d, q)) = best
                && d > 1e-9
            {
                strokes[i].pts[k] = q;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<Point> {
        vec![Point::new(x0, y0), Point::new(x1, y0), Point::new(x1, y1), Point::new(x0, y1)]
    }

    fn polys(rings: &[Vec<Point>]) -> Vec<Polygon> {
        kasnak_geom::boolean::simplify_rings(rings, kasnak_geom::FillRule::NonZero)
    }

    #[test]
    fn a_bar_is_one_stroke_reaching_its_ends() {
        let s = strokify(&polys(&[rect(0.0, 0.0, 100.0, 700.0)]), &Params::default());
        assert!(s.areas.is_empty(), "{:?}", s.problems);
        assert_eq!(s.strokes.len(), 1, "{:#?}", s.strokes);
        let st = &s.strokes[0];
        let ys: Vec<f64> = st.pts.iter().map(|p| p.y).collect();
        let (lo, hi) =
            (ys.iter().copied().fold(f64::INFINITY, f64::min), ys.iter().copied().fold(0.0, f64::max));
        assert!(lo < 6.0 && hi > 694.0, "stroke spans the bar: {lo} {hi}");
        let mid = st.widths[st.widths.len() / 2];
        assert!((mid - 100.0).abs() < 8.0, "width {mid}");
        assert!(st.pts.iter().all(|p| (p.x - 50.0).abs() < 3.0));
    }

    #[test]
    fn a_t_has_a_through_bar_and_a_stem_ending_on_it() {
        let t = polys(&[rect(0.0, 600.0, 500.0, 700.0), rect(200.0, 0.0, 300.0, 650.0)]);
        let s = strokify(&t, &Params::default());
        assert!(s.areas.is_empty());
        assert_eq!(s.strokes.len(), 2, "{:#?}", s.strokes);
        let bar = s.strokes.iter().find(|st| st.free == [true, true]).expect("free bar");
        let stem = s.strokes.iter().find(|st| st.free != [true, true]).expect("stem");
        let xs: Vec<f64> = bar.pts.iter().map(|p| p.x).collect();
        assert!(xs.iter().copied().fold(f64::INFINITY, f64::min) < 8.0);
        assert!(xs.iter().copied().fold(0.0, f64::max) > 492.0);
        // The stem's joint end lies on the bar's centre line.
        let j = if stem.free[0] { stem.pts[stem.pts.len() - 1] } else { stem.pts[0] };
        assert!((j.y - 650.0).abs() < 6.0 && (j.x - 250.0).abs() < 6.0, "{j:?}");
    }

    #[test]
    fn a_ring_is_a_closed_stroke() {
        let mut ring: Vec<Point> = (0..64)
            .map(|i| {
                let a = i as f64 / 64.0 * std::f64::consts::TAU;
                Point::new(300.0 + 300.0 * a.cos(), 350.0 + 350.0 * a.sin())
            })
            .collect();
        let hole: Vec<Point> = (0..64)
            .map(|i| {
                let a = i as f64 / 64.0 * std::f64::consts::TAU;
                Point::new(300.0 + 220.0 * a.cos(), 350.0 + 270.0 * a.sin())
            })
            .collect();
        ring.reverse();
        let s = strokify(&polys(&[ring, hole]), &Params::default());
        assert!(s.areas.is_empty(), "{:?}", s.problems);
        assert_eq!(s.strokes.len(), 1);
        assert!(s.strokes[0].closed);
        let w = s.strokes[0].widths.iter().sum::<f64>() / s.strokes[0].widths.len() as f64;
        assert!((w - 80.0).abs() < 12.0, "{w}");
    }

    #[test]
    fn an_l_is_split_at_its_corner() {
        let l = polys(&[rect(0.0, 0.0, 100.0, 700.0), rect(0.0, 0.0, 450.0, 100.0)]);
        let s = strokify(&l, &Params::default());
        assert_eq!(s.strokes.len(), 2, "{:#?}", s.strokes);
        assert!(s.strokes.iter().all(|st| st.free.iter().filter(|&&f| f).count() == 1));
    }

    #[test]
    fn a_dot_is_a_short_stroke() {
        let dot: Vec<Point> = (0..48)
            .map(|i| {
                let a = i as f64 / 48.0 * std::f64::consts::TAU;
                Point::new(100.0 + 60.0 * a.cos(), 600.0 + 60.0 * a.sin())
            })
            .collect();
        let s = strokify(&polys(&[dot]), &Params::default());
        assert_eq!(s.strokes.len(), 1, "{:?}", s.problems);
        let w = s.strokes[0].widths.iter().copied().fold(0.0, f64::max);
        assert!(w > 100.0, "{w}");
    }
}
