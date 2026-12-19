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

use kasnak_core::fmath::KMath as _;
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
    /// Leaf branches shorter than this many junction radii are spurs whatever their tip.
    pub short_spur: f64,
    /// Smoothing window of centre lines as a fraction of the local width.
    pub smooth: f64,
    /// Parts whose strokes cover less than this fraction (or overshoot more) become fills.
    pub min_coverage: f64,
    /// Force one width (font units) for every stroke: monoline fonts and the small-text font.
    pub monoline: Option<f64>,
    /// Satin from the thin weight of a font (East Asian fonts, with `monoline` as the widest
    /// stroke): the share of the space between neighbouring strokes a stroke may fill, see
    /// [`thin_to_satin`].
    pub density: Option<f64>,
    /// For fonts with many short strokes close together (East Asian brush and serif fonts):
    /// corners between short strokes are found, short ticks across a stroke are kept and the
    /// width of a tip is measured across the shape.
    pub crowded: bool,
    /// How closely the fitted curves and widths follow the outline, relative to the default (larger =
    /// smaller file).
    pub fit: f64,
    /// Multiply measured widths (fine weight tuning).
    pub width_scale: f64,
    /// Narrowest stroke width (font units); thinner strokes (hairlines) are widened.
    pub min_width: f64,
    /// The glyph's left and right edge (x, font units) where it joins its neighbours (Arabic letters,
    /// the Devanagari headline, D-117): a short branch that runs to one of them is a joining stroke,
    /// not a spur.
    pub edges: Option<(f64, f64)>,
}

impl Default for Params {
    fn default() -> Self {
        Params {
            cell_ratio: 1.0 / 12.0,
            corner_deg: 52.0,
            pair_min_deg: 120.0,
            spur_ratio: 2.4,
            short_spur: 1.0,
            smooth: 0.6,
            min_coverage: 0.72,
            monoline: None,
            density: None,
            crowded: false,
            fit: 1.0,
            width_scale: 1.0,
            min_width: 0.0,
            edges: None,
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
    fn prune(&mut self, ratio: f64, short: f64, cell: f64, crowded: bool, edges: Option<(f64, f64)>) {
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
                let pointed = self.rad[tip] < 0.25 * rj;
                // Short stubs that end as wide as the junction are real stroke ends (the top of
                // an M stem); tiny or pointed ones are corner spurs.
                let stub = self.rad[tip] >= 0.8 * rj;
                // A tick across a stroke ends about as wide as it is; a spur into a corner does not.
                let tick = crowded && self.rad[tip] >= 0.5 * rj;
                let x = self.pos[tip].x;
                let joining = edges.is_some_and(|(a, b)| (x - a).abs().min((x - b).abs()) <= rj + 2.0 * cell);
                let spur = !joining
                    && (len < if tick { 0.3 } else { 0.5 } * rj + cell
                        || (!stub && !tick && len < short * rj + cell)
                        || (pointed && len < ratio * rj));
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

    /// Contract short bridges between two junctions into one junction: thinning splits an X
    /// crossing into two junctions joined by a short branch, which would pair the arms wrongly.
    fn collapse_bridges(&mut self) {
        loop {
            let bridge = self.live().find(|(_, b)| {
                b.a != b.b
                    && self.degree(b.a) >= 3
                    && self.degree(b.b) >= 3
                    && b.len() < 1.2 * self.rad[b.a].max(self.rad[b.b])
            });
            let Some((i, b)) = bridge else { break };
            let (keep, gone) = (b.a, b.b);
            let mid = (self.pos[keep] + self.pos[gone]) * 0.5;
            self.brs[i] = None;
            self.pos[keep] = mid;
            self.rad[keep] = self.rad[keep].max(self.rad[gone]);
            for br in self.brs.iter_mut().flatten() {
                // The junction point of each branch moves to the merged node.
                if br.a == gone || br.a == keep {
                    br.a = keep;
                    br.pts[0] = mid;
                }
                if br.b == gone || br.b == keep {
                    br.b = keep;
                    let k = br.pts.len() - 1;
                    br.pts[k] = mid;
                }
            }
        }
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
    let sk = skeleton(polys, &SkeletonOptions { cell, max_cells: 600_000, prune_ratio: 0.8 });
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
                    let ang = free[x].1.dot(free[y].1).clamp(-1.0, 1.0).k_acos();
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
            (Some(a), Some(b)) => a.dot(b).clamp(-1.0, 1.0).k_acos(),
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
fn extend_end(
    pts: &[Point],
    w: &[f64],
    index: &SegmentIndex,
    cell: f64,
    centred: bool,
) -> (Vec<Point>, Vec<f64>) {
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
        // Centred: the column keeps its own centre line and never grows (corner extensions);
        // else it follows the shape across (terminals).
        let (shift, width) = if centred {
            (0.0, (2.0 * l.min(r)).clamp(0.3 * w_end, w_end))
        } else {
            (((l - r) / 2.0).clamp(-0.25 * w_end, 0.25 * w_end), (l + r).clamp(0.3 * w_end, 1.3 * w_end))
        };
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

/// The area a stroke's column covers (rails around the centre line).
fn capsule(s: &RawStroke) -> Option<Polygon> {
    let n = s.pts.len();
    if n < 2 {
        return None;
    }
    let mut a = Vec::with_capacity(n);
    let mut b = Vec::with_capacity(n);
    for i in 0..n {
        let prev = if i > 0 {
            s.pts[i - 1]
        } else if s.closed {
            s.pts[n - 1]
        } else {
            s.pts[i]
        };
        let next = if i + 1 < n {
            s.pts[i + 1]
        } else if s.closed {
            s.pts[0]
        } else {
            s.pts[i]
        };
        let t = (next - prev).normalized();
        if t.length() < 0.5 {
            continue;
        }
        let nrm = Point::new(-t.y, t.x) * (s.widths[i] / 2.0);
        a.push(s.pts[i] + nrm);
        b.push(s.pts[i] - nrm);
    }
    if a.len() < 2 {
        return None;
    }
    let mut p = if s.closed {
        Polygon::new(a, vec![b])
    } else {
        b.reverse();
        a.extend(b);
        Polygon::new(a, Vec::new())
    };
    p.normalize_winding();
    Some(p)
}

/// Columns for the parts of a shape the strokes leave uncovered (an arm the skeleton lost at
/// a crossing): each sizeable leftover, grown into the neighbouring columns so they overlap,
/// gets its own strokes.
fn residual_strokes(poly: &Polygon, strokes: &[RawStroke], p: &Params) -> Vec<RawStroke> {
    let caps: Vec<Polygon> = strokes.iter().filter_map(capsule).collect();
    if caps.is_empty() {
        return Vec::new();
    }
    let covered = kasnak_geom::union(&caps, &[]);
    let rest = kasnak_geom::difference(std::slice::from_ref(poly), &covered);
    let west = kasnak_geom::width_estimate(std::slice::from_ref(poly)).max(1.0);
    let mut out = Vec::new();
    for r in rest {
        if r.area() < 0.05 * poly.area()
            || kasnak_geom::width_estimate(std::slice::from_ref(&r)) < 0.25 * west
        {
            continue;
        }
        let grown = kasnak_geom::offset(std::slice::from_ref(&r), 0.35 * west, kasnak_geom::JoinStyle::Round);
        for g in kasnak_geom::intersection(&grown, std::slice::from_ref(poly)) {
            let one = std::slice::from_ref(&g);
            let idx = SegmentIndex::from_polygons(one);
            let w = kasnak_geom::width_estimate(one).max(1.0);
            out.extend(skeleton_strokes(one, &idx, (w * p.cell_ratio).clamp(0.8, 6.0), w, p).0);
        }
    }
    out
}

/// Strokes along the skeleton of one part computed on a grid of `cell`: the strokes (empty
/// when the skeleton is too short to be a stroke), the skeleton length and largest radius.
fn skeleton_strokes(
    part: &[Polygon],
    index: &SegmentIndex,
    cell: f64,
    west: f64,
    p: &Params,
) -> (Vec<RawStroke>, f64, f64) {
    let mut g = graph_of(part, cell);
    g.prune(p.spur_ratio, p.short_spur, cell, p.crowded, p.edges);
    g.collapse_bridges();
    let total: f64 = g.live().map(|(_, b)| b.len()).sum();
    let rmax = g.rad.iter().copied().fold(0.0, f64::max).max(west / 2.0);
    let mut strokes: Vec<RawStroke> = Vec::new();
    if total >= 1.2 * rmax {
        for ch in chains(&g, p.pair_min_deg, cell) {
            strokes.extend(chain_strokes(ch, index, cell, p));
        }
        straighten_joints(&mut strokes, cell);
        extend_corner_ends(&mut strokes, index, cell);
        snap_joints(&mut strokes, cell);
    }
    (strokes, total, rmax)
}

/// Strokes of one glyph (all its parts). `polys` are the glyph's overlap-free polygons.
pub(crate) fn strokify(polys: &[Polygon], raw: &[Polygon], p: &Params) -> Strokified {
    let mut out = Strokified::default();
    for poly in polys {
        let part = std::slice::from_ref(poly);
        let index = SegmentIndex::from_polygons(part);
        let west = kasnak_geom::width_estimate(part).max(1.0);
        let cell = (west * p.cell_ratio).clamp(0.8, 6.0);
        let tol = (0.12 * west).max(1.5);
        let grid = (west / 5.0).clamp(2.0, 12.0);
        let passes = |recall: f64, precision: f64| {
            p.monoline.is_some() || (recall >= p.min_coverage && precision >= p.min_coverage)
        };
        // Score a candidate (after the final widths); keep the best. Earlier candidates win
        // ties and near-ties.
        let mut best: Option<(f64, f64, f64, Vec<RawStroke>)> = None;
        let consider = |mut strokes: Vec<RawStroke>, best: &mut Option<(f64, f64, f64, Vec<RawStroke>)>| {
            if strokes.is_empty() {
                return;
            }
            for s in &mut strokes {
                if p.crowded && s.closed {
                    keep_hole(s);
                }
                for w in &mut s.widths {
                    *w = match p.monoline {
                        Some(m) => m,
                        None => (*w * p.width_scale).max(p.min_width),
                    };
                }
            }
            let (recall, precision) = coverage(poly, &strokes, grid, tol);
            let score = recall.min(precision);
            if best.as_ref().is_none_or(|b| score > b.0 + 0.05) {
                *best = Some((score, recall, precision, strokes));
            }
        };
        // Candidates: strokes along the skeleton; for small parts (dots, commas) one stroke
        // across the part; if neither covers the part, the skeleton on a finer and a coarser
        // grid (crossings like × can come out of the thinning differently).
        let (strokes, total, rmax) = skeleton_strokes(part, &index, cell, west, p);
        let primary = strokes.clone();
        consider(strokes, &mut best);
        if (total < 4.0 * rmax || best.as_ref().is_none_or(|b| !passes(b.1, b.2)))
            && let Some(s) = blob_stroke(poly, &index, cell)
        {
            consider(vec![s], &mut best);
        }
        // Overlapping strokes as drawn by the font (× of fonts made from variable masters):
        // each contour on its own, the columns crossing.
        let drawn: Vec<&Polygon> = raw
            .iter()
            .filter(|r| kasnak_geom::centroid(std::slice::from_ref(*r)).is_some_and(|c| poly.contains(c)))
            .collect();
        if poly.holes.is_empty() && drawn.len() >= 2 && best.as_ref().is_none_or(|b| !passes(b.1, b.2)) {
            let mut strokes = Vec::new();
            for r in drawn {
                let one = std::slice::from_ref(r);
                let idx = SegmentIndex::from_polygons(one);
                let w = kasnak_geom::width_estimate(one).max(1.0);
                strokes.extend(skeleton_strokes(one, &idx, (w * p.cell_ratio).clamp(0.8, 6.0), w, p).0);
            }
            snap_joints(&mut strokes, cell);
            consider(strokes, &mut best);
        }
        for f in [0.55, 1.6] {
            if best.as_ref().is_some_and(|b| passes(b.1, b.2)) {
                break;
            }
            let (strokes, _, _) = skeleton_strokes(part, &index, (cell * f).clamp(0.6, 9.0), west, p);
            consider(strokes, &mut best);
        }
        // Thinning on a grid struggles with diagonal crossings (× at 45°): the shape turned by
        // 22.5°, its strokes turned back.
        if best.as_ref().is_none_or(|b| !passes(b.1, b.2)) {
            let ang = 22.5f64.to_radians();
            let turned = poly.rotated(ang);
            let one = std::slice::from_ref(&turned);
            let idx = SegmentIndex::from_polygons(one);
            let (mut strokes, _, _) = skeleton_strokes(one, &idx, cell, west, p);
            let (sn, cs) = (-ang).k_sin_cos();
            for st in &mut strokes {
                for q in &mut st.pts {
                    *q = Point::new(q.x * cs - q.y * sn, q.x * sn + q.y * cs);
                }
            }
            consider(strokes, &mut best);
        }
        if !primary.is_empty() && best.as_ref().is_none_or(|b| !passes(b.1, b.2)) {
            let mut s = primary.clone();
            s.extend(residual_strokes(poly, &primary, p));
            snap_joints(&mut s, cell);
            consider(s, &mut best);
        }
        match best {
            Some((_, recall, precision, strokes)) if passes(recall, precision) => out.strokes.extend(strokes),
            other => {
                let (recall, precision) = other.map_or((0.0, 1.0), |b| (b.1, b.2));
                out.problems.push(format!(
                    "columns cover {:.0} %, overshoot {:.0} %",
                    recall * 100.0,
                    (1.0 - precision) * 100.0
                ));
                out.areas.push(poly.clone());
            }
        }
    }
    if let (Some(width), Some(density)) = (p.monoline, p.density) {
        thin_to_satin(&mut out.strokes, polys, width, density);
    }
    out
}

/// A ring drawn with a thick brush keeps a hole that stays open in thread: at least 45 % of the
/// distance across its centre line.
fn keep_hole(s: &mut RawStroke) {
    let n = s.pts.len();
    let across = |a: f64| {
        let t = Point::new(a.k_cos(), a.k_sin());
        let (lo, hi) = s
            .pts
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), p| (l.min(p.dot(t)), h.max(p.dot(t))));
        hi - lo
    };
    let narrow =
        (0..12).map(|k| across(f64::from(k) * std::f64::consts::PI / 12.0)).fold(f64::INFINITY, f64::min);
    let mean = s.widths.iter().sum::<f64>() / n.max(1) as f64;
    let scale = (0.55 * narrow / mean.max(1e-9)).min(1.0);
    for w in &mut s.widths {
        *w *= scale;
    }
}

/// Turn the centre lines of a thin font (outline `polys`) into satin columns at most `width`
/// wide, as a digitizer would:
/// - the last bit of a free end, where the centre line of a thin stroke runs into a corner of its
///   end, runs on in the stroke's own direction to the outline;
/// - dots become squares of the stroke width;
/// - crowded characters get narrower strokes: `density` × the distance between neighbouring
///   strokes (its 15th percentile; never over 0.62 × the 4th), one width for the whole character;
/// - small rings keep a hole.
fn thin_to_satin(strokes: &mut [RawStroke], polys: &[Polygon], width: f64, density: f64) {
    const STEP: f64 = 8.0;
    let thin = kasnak_geom::width_estimate(polys).max(1.0);
    let index = SegmentIndex::from_polygons(polys);
    let length = |p: &[Point]| -> f64 { p.windows(2).map(|w| w[0].dist(w[1])).sum() };
    for s in strokes.iter_mut().filter(|s| !s.closed) {
        for end in [0, 1] {
            if !s.free[end] || length(&s.pts) < 6.0 * thin {
                continue;
            }
            if end == 1 {
                s.pts.reverse();
            }
            let cut = 1.5 * thin;
            let (a, b) = (point_along(&s.pts, cut), point_along(&s.pts, 3.0 * cut));
            let mut acc = 0.0;
            let mut keep = 1;
            while keep + 1 < s.pts.len() {
                acc += s.pts[keep].dist(s.pts[keep - 1]);
                if acc > cut {
                    break;
                }
                keep += 1;
            }
            let t = (a - b).normalized();
            let reach = index.ray_hit(a, t, 0.0, 10.0 * thin).map_or(cut, |h| h.0);
            s.pts.splice(..keep, [a + t * reach, a]);
            if end == 1 {
                s.pts.reverse();
            }
        }
    }
    // Distance from every stroke to its neighbours, straight across.
    let lines: Vec<Vec<Point>> = strokes
        .iter()
        .map(|s| {
            let mut pts = s.pts.clone();
            if s.closed {
                pts.push(s.pts[0]);
            }
            let n = (length(&pts) / STEP).ceil().max(1.0);
            let total = length(&pts);
            (0..=n as usize).map(|i| point_along(&pts, total * i as f64 / n)).collect()
        })
        .collect();
    let mut gaps: Vec<f64> = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        for (k, w) in line.windows(2).enumerate() {
            let (m, t) = ((w[0] + w[1]) * 0.5, (w[1] - w[0]).normalized());
            let mut near = f64::INFINITY;
            for (j, other) in lines.iter().enumerate() {
                for (l, v) in other.windows(2).enumerate() {
                    if i == j && l.abs_diff(k) < 6 {
                        continue;
                    }
                    let d = v[1] - v[0];
                    // Only strokes running alongside (within 10°): one that crosses, joins or turns back (て) is
                    // no neighbour.
                    if d.normalized().dot(t).abs() < 0.985 {
                        continue;
                    }
                    let (a, b) = ((v[0] - m).dot(t), (v[1] - m).dot(t));
                    if a.min(b) <= 0.0 && a.max(b) >= 0.0 {
                        let across = v[0].lerp(v[1], if (b - a).abs() > 1e-9 { -a / (b - a) } else { 0.0 });
                        near = near.min(across.dist(m));
                    }
                }
            }
            // Pieces of one line (a stroke cut at a joint) are no neighbours either.
            gaps.push(if near < thin { f64::INFINITY } else { near });
        }
    }
    gaps.sort_by(f64::total_cmp);
    let at = |q: f64| gaps.get((gaps.len() as f64 * q) as usize).copied().unwrap_or(f64::INFINITY);
    let w = (density * at(0.15)).min(0.62 * at(0.04)).clamp(0.45 * width, width);
    for s in strokes {
        let len = length(&s.pts);
        let ring = if s.closed { (len / std::f64::consts::PI * 0.36).min(w) } else { w };
        if !s.closed && s.free == [true, true] && len < w {
            let (a, b) = (s.pts[0], s.pts[s.pts.len() - 1]);
            let t = if len > 0.4 * w { (b - a).normalized() } else { Point::new(0.0, 1.0) };
            let c = (a + b) * 0.5;
            s.pts = vec![c - t * (w / 2.0), c, c + t * (w / 2.0)];
        }
        s.widths = vec![ring; s.pts.len()];
    }
}

/// True if a stroke runs vertically or horizontally (within 10°) just before its end.
fn axis_aligned_end(s: &RawStroke, end: usize, cell: f64) -> bool {
    let pts: Vec<Point> = if end == 1 { s.pts.iter().rev().copied().collect() } else { s.pts.clone() };
    let w = end_width(s, end);
    let d = (pts[0] - point_along(&pts, (1.5 * w).max(3.0 * cell))).normalized();
    let lim = 10f64.to_radians().k_sin();
    d.length() > 0.5 && (d.x.abs() < lim || d.y.abs() < lim)
}

/// Where two strokes meet at a corner and the shape goes on well past the joint (the top of
/// an M whose diagonals join the stems low, a pointed apex), the stroke pointing into that
/// material is extended up to the outline like a free end; the other stroke then ends on its
/// body.
fn extend_corner_ends(strokes: &mut [RawStroke], index: &SegmentIndex, cell: f64) {
    let ends: Vec<[Point; 2]> = strokes.iter().map(|s| [s.pts[0], s.pts[s.pts.len() - 1]]).collect();
    let n = strokes.len();
    let joint = |s: &RawStroke, e: usize| !s.closed && !s.free[e] && s.pts.len() >= 3;
    let reach = |s: &RawStroke, e: usize| -> f64 {
        let pts: Vec<Point> = if e == 1 { s.pts.clone() } else { s.pts.iter().rev().copied().collect() };
        let m = pts.len();
        let back = point_along(&pts.iter().rev().copied().collect::<Vec<_>>(), (2.0 * cell).max(1.0));
        let t = (pts[m - 1] - back).normalized();
        if t.length() < 0.5 {
            return 0.0;
        }
        let w = end_width(s, e);
        index.ray_hit(pts[m - 1], t, 0.0, 6.0 * w).map_or(0.0, |h| h.0) / w.max(1e-9)
    };
    let mut seen = vec![[false; 2]; n];
    for i in 0..n {
        for e in 0..2 {
            if seen[i][e] || !joint(&strokes[i], e) {
                continue;
            }
            seen[i][e] = true;
            let c = ends[i][e];
            let Some((j, f)) = (0..n).flat_map(|j| [(j, 0usize), (j, 1usize)]).find(|&(j, f)| {
                (j, f) != (i, e)
                    && joint(&strokes[j], f)
                    && ends[j][f].dist(c) < (0.3 * end_width(&strokes[i], e)).max(0.5)
            }) else {
                continue;
            };
            seen[j][f] = true;
            let (ri, rj) = (reach(&strokes[i], e), reach(&strokes[j], f));
            // Prefer the stroke that is vertical or horizontal (a stem), else the one reaching
            // further into the remaining material.
            let (ai, aj) = (axis_aligned_end(&strokes[i], e, cell), axis_aligned_end(&strokes[j], f, cell));
            let (k, end) = if ai != aj {
                if ai { (i, e) } else { (j, f) }
            } else if ri >= rj {
                (i, e)
            } else {
                (j, f)
            };
            if ri.max(rj) < 0.9 {
                continue;
            }
            let s = &mut strokes[k];
            if end == 0 {
                s.pts.reverse();
                s.widths.reverse();
            }
            let (ep, ew) = extend_end(&s.pts, &s.widths, index, cell, true);
            s.pts.extend(ep);
            s.widths.extend(ew);
            if end == 0 {
                s.pts.reverse();
                s.widths.reverse();
            }
            s.free[end] = true;
        }
    }
}

/// A piece of a chain: points, widths, free ends, closed.
type Piece = (Vec<Point>, Vec<f64>, [bool; 2], bool);

/// Corners of a chain between straight runs, also short ones: the vertices of its simplified
/// polyline that turn by `corner_deg` where the outline has a corner too (a round turn stays one
/// stroke).
fn polyline_corners(ch: &Chain, rmed: f64, corner_deg: f64, index: &SegmentIndex) -> Vec<usize> {
    fn rec(p: &[Point], a: usize, b: usize, tol: f64, out: &mut Vec<usize>) {
        let far = (a + 1..b)
            .map(|i| (kasnak_geom::polyline::closest_point_on_segment(p[i], p[a], p[b]).0.dist(p[i]), i))
            .fold((0.0, a), |m, x| if x.0 > m.0 { x } else { m });
        if far.0 > tol {
            rec(p, a, far.1, tol, out);
            out.push(far.1);
            rec(p, far.1, b, tol, out);
        }
    }
    let n = ch.pts.len();
    // A closed chain is opened at its point farthest from the middle: a corner, if it has any.
    let mid = ch.pts.iter().fold(Point::ZERO, |a, &p| a + p) * (1.0 / n as f64);
    let first = if ch.closed {
        (0..n).max_by(|&a, &b| ch.pts[a].dist(mid).total_cmp(&ch.pts[b].dist(mid))).unwrap_or(0)
    } else {
        0
    };
    let count = n + usize::from(ch.closed);
    let pts: Vec<Point> = (0..count).map(|i| ch.pts[(first + i) % n]).collect();
    let mut v = vec![0];
    if ch.closed {
        let far = (0..n).max_by(|&a, &b| pts[a].dist(pts[0]).total_cmp(&pts[b].dist(pts[0]))).unwrap_or(0);
        rec(&pts, 0, far, 0.4 * rmed, &mut v);
        v.push(far);
        rec(&pts, far, n, 0.4 * rmed, &mut v);
    } else {
        rec(&pts, 0, count - 1, 0.4 * rmed, &mut v);
    }
    v.push(count - 1);
    let m = v.len();
    let mut out = Vec::new();
    // How far the outline reaches past the turn, in radii (1 = round): a ring is round unless it is clearly
    // angular.
    let sharp = if ch.closed { 1.42 } else { 1.15 };
    // A corner at chain point `at` between the runs a → b and c → d?
    let corner = |[a, b]: [usize; 2], [c, d]: [usize; 2], at: usize| {
        let (u, w) = (pts[b] - pts[a], pts[d] - pts[c]);
        let (short, turn) =
            (u.length().min(w.length()), u.normalized().dot(w.normalized()).clamp(-1.0, 1.0).k_acos());
        let side = (u.normalized() - w.normalized()).normalized();
        short >= 0.9 * rmed
            && turn >= corner_deg.to_radians()
            && index
                .ray_hit(pts[at], side, 0.0, 6.0 * rmed)
                .is_some_and(|h| h.0 > sharp * ch.r[(first + at) % n])
    };
    let prev = |k: usize| v[if k == 0 { m - 2 } else { k - 1 }];
    let mut k = usize::from(!ch.closed);
    while k + 1 < m {
        if corner([prev(k), v[k]], [v[k], v[k + 1]], v[k]) {
            out.push((first + v[k]) % n);
        } else if k + 2 < m && pts[v[k]].dist(pts[v[k + 1]]) < 2.4 * rmed {
            // The centre line often cuts a corner in two half turns.
            let at = (v[k] + v[k + 1]) / 2;
            if corner([prev(k), v[k]], [v[k + 1], v[k + 2]], at) {
                out.push((first + at) % n);
                k += 1;
            }
        }
        k += 1;
    }
    out.sort_unstable();
    out.dedup();
    // One corner on a ring is where the pen started, not a corner.
    if ch.closed && out.len() < 2 { Vec::new() } else { out }
}

/// Drop the last points of a free end where the skeleton radius shrinks towards the tip or the
/// centre line bends into a corner of the end: the extension goes on in the stroke's direction and
/// measures the width across the shape instead.
fn drop_tip(pts: &mut Vec<Point>, ws: &mut Vec<f64>) {
    let mid = ws[ws.len() / 2];
    let back: Vec<Point> = pts.iter().rev().copied().collect();
    let (a, b) = (point_along(&back, 0.5 * mid), point_along(&back, 1.5 * mid));
    let bend = (back[0] - a).normalized().dot((a - b).normalized());
    let bent = bend < 35f64.to_radians().k_cos() && a.dist(b) > 0.8 * mid;
    let mut full = 0.0f64;
    let mut d = 0.0;
    for i in (1..pts.len()).rev() {
        full = full.max(ws[i]);
        d += pts[i].dist(pts[i - 1]);
        if d > mid {
            break;
        }
    }
    let mut cut = 0.0;
    while pts.len() > 3 && (cut < 0.7 * mid && ws[ws.len() - 1] < 0.9 * full || bent && cut < 0.5 * mid) {
        cut += pts[pts.len() - 1].dist(pts[pts.len() - 2]);
        pts.pop();
        ws.pop();
    }
}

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
    let r = smooth_values(&ch.r, ch.closed, half.min(4));
    let mut widths: Vec<f64> = r.iter().map(|&x| 2.0 * x).collect();
    let (pts, cut) = if p.crowded {
        let cut = polyline_corners(&ch, rmed, p.corner_deg, index);
        // The pieces are smoothed one by one below, so the corners stay sharp.
        (if cut.is_empty() { smooth_points(&ch.pts, ch.closed, half) } else { ch.pts.clone() }, cut)
    } else {
        let pts = smooth_points(&ch.pts, ch.closed, half);
        let cut = corners(&pts, &r, ch.closed, p.corner_deg, cell);
        (pts, cut)
    };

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
        if p.crowded && !cut.is_empty() {
            pts = smooth_points(&pts, false, half);
        }
        if free[1] {
            if p.crowded {
                drop_tip(&mut pts, &mut ws);
            }
            let (ep, ew) = extend_end(&pts, &ws, index, cell, false);
            pts.extend(ep);
            ws.extend(ew);
        }
        if free[0] {
            pts.reverse();
            ws.reverse();
            if p.crowded {
                drop_tip(&mut pts, &mut ws);
            }
            let (ep, ew) = extend_end(&pts, &ws, index, cell, false);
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

/// Replace the last `a` of a stroke end that joins another stroke's body (a T-joint) by the
/// stroke's own curve continued (constant curvature, measured just before) towards the joint
/// point `c`, so arcs (n, a, d) flow into the stem instead of bending at its edge. The tail
/// ends at the closest approach to `c`, then at `c` (inside the other column).
fn retail_curved(s: &mut RawStroke, end: usize, a: f64, c: Point, cell: f64) {
    let pts: Vec<Point> = if end == 1 { s.pts.iter().rev().copied().collect() } else { s.pts.clone() };
    let len: f64 = pts.windows(2).map(|w| w[0].dist(w[1])).sum();
    if len < 2.6 * a {
        return;
    }
    let (q0, q1, q2) = (point_along(&pts, a), point_along(&pts, 1.75 * a), point_along(&pts, 2.5 * a));
    let (u, v) = (q1 - q2, q0 - q1);
    let denom = u.length() * v.length() * (q0 - q2).length();
    if denom < 1e-9 {
        return;
    }
    let kappa = (2.0 * u.cross(v) / denom).clamp(-1.0 / (1.2 * a), 1.0 / (1.2 * a));
    let step = cell.max(1.0);
    let mut dir = v.normalized();
    // Direction at q0: half a step of turning past the chord q1 → q0.
    let half = kappa * v.length() / 2.0;
    dir =
        Point::new(dir.x * half.k_cos() - dir.y * half.k_sin(), dir.x * half.k_sin() + dir.y * half.k_cos());
    let mut tail = Vec::new();
    let mut p = q0;
    let mut best = p.dist(c);
    for _ in 0..((3.0 * a / step).ceil() as usize) {
        let ang = kappa * step;
        dir =
            Point::new(dir.x * ang.k_cos() - dir.y * ang.k_sin(), dir.x * ang.k_sin() + dir.y * ang.k_cos());
        let q = p + dir * step;
        let d = q.dist(c);
        if d >= best {
            break;
        }
        best = d;
        p = q;
        tail.push(q);
    }
    let w_end = end_width(s, end);
    if best > 0.3 * w_end || tail.is_empty() {
        tail.push(c);
    }
    // Rebuild the end: original points up to q0, then the tail.
    if end == 0 {
        s.pts.reverse();
        s.widths.reverse();
    }
    let x = tail.pop().unwrap_or(c);
    retail(s, 1, a, q0);
    let w = s.widths[s.widths.len() - 1];
    for q in tail {
        s.pts.push(q);
        s.widths.push(w);
    }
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
                    if den.abs() > 15f64.to_radians().k_sin() {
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
                            // Nearly parallel (or diverging) lines: both end at the middle of
                            // their projections, so they stay joined.
                            let m = (project(pi, di) + project(pj, dj)) * 0.5;
                            retail(&mut strokes[i], end, ai, m);
                            retail(&mut strokes[j], e, aj, m);
                        }
                    }
                }
                None => retail_curved(&mut strokes[i], end, ai, c, cell),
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
            let reach = (0.6 * end_width(&strokes[i], end)).max(3.0 * cell).max(6.0);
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
        let s = strokify(&polys(&[rect(0.0, 0.0, 100.0, 700.0)]), &[], &Params::default());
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
        let s = strokify(&t, &[], &Params::default());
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
                Point::new(300.0 + 300.0 * a.k_cos(), 350.0 + 350.0 * a.k_sin())
            })
            .collect();
        let hole: Vec<Point> = (0..64)
            .map(|i| {
                let a = i as f64 / 64.0 * std::f64::consts::TAU;
                Point::new(300.0 + 220.0 * a.k_cos(), 350.0 + 270.0 * a.k_sin())
            })
            .collect();
        ring.reverse();
        let s = strokify(&polys(&[ring, hole]), &[], &Params::default());
        assert!(s.areas.is_empty(), "{:?}", s.problems);
        assert_eq!(s.strokes.len(), 1);
        assert!(s.strokes[0].closed);
        let w = s.strokes[0].widths.iter().sum::<f64>() / s.strokes[0].widths.len() as f64;
        assert!((w - 80.0).abs() < 12.0, "{w}");
    }

    #[test]
    fn an_l_is_split_at_its_corner() {
        let l = polys(&[rect(0.0, 0.0, 100.0, 700.0), rect(0.0, 0.0, 450.0, 100.0)]);
        let s = strokify(&l, &[], &Params::default());
        assert_eq!(s.strokes.len(), 2, "{:#?}", s.strokes);
        assert!(s.strokes.iter().all(|st| st.free.iter().filter(|&&f| f).count() == 1));
    }

    #[test]
    fn a_dot_is_a_short_stroke() {
        let dot: Vec<Point> = (0..48)
            .map(|i| {
                let a = i as f64 / 48.0 * std::f64::consts::TAU;
                Point::new(100.0 + 60.0 * a.k_cos(), 600.0 + 60.0 * a.k_sin())
            })
            .collect();
        let s = strokify(&polys(&[dot]), &[], &Params::default());
        assert_eq!(s.strokes.len(), 1, "{:?}", s.problems);
        let w = s.strokes[0].widths.iter().copied().fold(0.0, f64::max);
        assert!(w > 100.0, "{w}");
    }
}

/// Skeleton graph of a glyph before and after pruning (design aid).
#[cfg(test)]
pub(crate) fn debug_skeleton(polys: &[Polygon], p: &Params) -> String {
    use std::fmt::Write;
    let mut s = String::new();
    for poly in polys {
        let part = std::slice::from_ref(poly);
        let west = kasnak_geom::width_estimate(part).max(1.0);
        let cell = (west * p.cell_ratio).clamp(0.8, 6.0);
        let mut g = graph_of(part, cell);
        for stage in ["raw", "pruned"] {
            if stage == "pruned" {
                g.prune(p.spur_ratio, p.short_spur, cell, p.crowded, p.edges);
            }
            let _ = writeln!(s, "part (cell {cell:.1}, {stage}):");
            for (i, b) in g.live() {
                let _ = writeln!(
                    s,
                    "  br {i}: {} ({:.0},{:.0} r{:.0} deg{}) -> {} ({:.0},{:.0} r{:.0} deg{}) len {:.0}",
                    b.a,
                    g.pos[b.a].x,
                    g.pos[b.a].y,
                    g.rad[b.a],
                    g.degree(b.a),
                    b.b,
                    g.pos[b.b].x,
                    g.pos[b.b].y,
                    g.rad[b.b],
                    g.degree(b.b),
                    b.len()
                );
            }
        }
    }
    s
}

#[cfg(test)]
mod crossing_tests {
    use super::*;

    fn bar(a: Point, b: Point, w: f64) -> Vec<Point> {
        let d = (b - a).normalized();
        let n = Point::new(-d.y, d.x) * (w / 2.0);
        vec![a + n, b + n, b - n, a - n]
    }

    /// An X of two crossing bars becomes two crossing columns that cover it.
    #[test]
    fn a_cross_is_two_columns() {
        let rings = vec![
            bar(Point::new(0.0, 0.0), Point::new(400.0, 500.0), 80.0),
            bar(Point::new(400.0, 0.0), Point::new(0.0, 500.0), 80.0),
        ];
        let polys = kasnak_geom::boolean::simplify_rings(&rings, kasnak_geom::FillRule::NonZero);
        let raw = kasnak_geom::skeleton(&polys, &SkeletonOptions { cell: 80.0 / 12.0, ..Default::default() });
        eprintln!(
            "raw skeleton: {} branches, degrees {:?}",
            raw.branches.len(),
            raw.nodes.iter().map(|n| n.degree).collect::<Vec<_>>()
        );
        let s = strokify(&polys, &[], &Params::default());
        assert!(s.areas.is_empty(), "{:?}", s.problems);
        let long = s.strokes.iter().filter(|st| {
            let len: f64 = st.pts.windows(2).map(|w| w[0].dist(w[1])).sum();
            len > 500.0
        });
        assert_eq!(long.count(), 2, "{:#?}", s.strokes.len());
    }
}
