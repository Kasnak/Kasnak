//! Satin columns (PLAN.md §6.3).
//!
//! Every satin source is first turned into a [`Column`]: a dense list of corresponding
//! point pairs `(a[i], b[i])` across the column. Sources:
//! - `Shape::Column` rails (+ rungs): sections between rungs mapped by normalised arc length;
//! - an open path: centre line offset by ±width/2 (mitred, folds clamped);
//! - a closed path ("auto columns"): a ring with one hole → outer/hole rails; a stroke-like
//!   shape → rails split at the ends of its skeleton, rungs perpendicular to the skeleton;
//!   anything else → "scan satin": monotone cells of stitches perpendicular to the principal
//!   axis (never fails for a valid shape).
//!
//! [`satin_stitches`] then samples the column every `spacing` mm **along its centre line**,
//! alternates sides, applies pull compensation, short stitches on tight curves and split
//! satin above the split width.

use crate::common::{CORNER_DEG, Env, Link, MAX_POINTS, Plan, gap_link, num};
use crate::shape::{Geo, Line, polygons_of};
use crate::underlay;
use kasnak_core::{Point, SatinParams, Underlay, UnderlayLayer};
use kasnak_geom::polyline::{self, ArcPolyline, project, ring_start_near, sanitize, signed_area};
use kasnak_geom::skeleton::{SkeletonOptions, skeleton};
use kasnak_geom::{Frame, Polygon, SegmentIndex, offset_polyline, offset_ring, principal_axis, scan_rows};

/// Sampling step of the dense pair list (mm).
const PAIR_STEP: f64 = 0.25;
/// Cap on dense pairs per column.
const MAX_PAIRS: f64 = 400_000.0;
/// Short stitches start when the inner side is denser than this ratio of the outer side.
const SHORT_RATIO: f64 = 0.6;
/// Short stitches reach this fraction of the full stitch.
const SHORT_FRACTION: f64 = 0.6;
/// Below this crowding ratio (fans around sharp inner corners) every other *full* inner
/// stitch is also shortened, to this fraction.
const SEVERE_RATIO: f64 = 0.3;
const SEVERE_FRACTION: f64 = 0.8;
/// Minimum progress as a fraction of the faster rail's advance (keeps fans dense outside).
const RAIL_PROGRESS: f64 = 0.75;

/// A satin column as corresponding point pairs.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Column {
    pub a: Vec<Point>,
    pub b: Vec<Point>,
    /// Closed columns loop back to pair 0.
    pub closed: bool,
}

impl Column {
    pub fn len(&self) -> usize {
        self.a.len().min(self.b.len())
    }

    pub fn centre(&self) -> Vec<Point> {
        self.a.iter().zip(&self.b).map(|(a, b)| a.lerp(*b, 0.5)).collect()
    }

    pub fn widths(&self) -> Vec<f64> {
        self.a.iter().zip(&self.b).map(|(a, b)| a.dist(*b)).collect()
    }

    pub fn median_width(&self) -> f64 {
        let mut w = self.widths();
        if w.is_empty() {
            return 0.0;
        }
        w.sort_by(f64::total_cmp);
        w[w.len() / 2]
    }

    /// Same column sewn in the other direction (closed columns keep pair 0 as the start).
    pub fn reversed(&self) -> Column {
        let rev = |v: &Vec<Point>| -> Vec<Point> {
            if self.closed && !v.is_empty() {
                std::iter::once(v[0]).chain(v[1..].iter().rev().copied()).collect()
            } else {
                v.iter().rev().copied().collect()
            }
        };
        Column { a: rev(&self.a), b: rev(&self.b), closed: self.closed }
    }

    /// Same column with the sides exchanged (the zig-zag starts on the other rail).
    pub fn swapped(&self) -> Column {
        Column { a: self.b.clone(), b: self.a.clone(), closed: self.closed }
    }

    /// Closed column starting at pair `start`.
    pub fn rotated(&self, start: usize) -> Column {
        Column {
            a: polyline::rotate_ring(&self.a, start),
            b: polyline::rotate_ring(&self.b, start),
            closed: self.closed,
        }
    }

    /// Index of the pair whose centre is nearest to `p`.
    pub fn nearest_pair(&self, p: Point) -> usize {
        self.centre()
            .iter()
            .enumerate()
            .min_by(|x, y| x.1.dist_sq(p).total_cmp(&y.1.dist_sq(p)))
            .map_or(0, |(i, _)| i)
    }

    /// Move both sides towards each other by `d` (collapsing to the centre when narrower).
    pub fn inset(&self, d: f64) -> Column {
        let mut a = Vec::with_capacity(self.len());
        let mut b = Vec::with_capacity(self.len());
        for (pa, pb) in self.a.iter().zip(&self.b) {
            let w = pa.dist(*pb);
            let t = if w > 2.0 * d && w > 0.0 { d / w } else { 0.5 };
            a.push(pa.lerp(*pb, t));
            b.push(pb.lerp(*pa, t));
        }
        Column { a, b, closed: self.closed }
    }

    /// Area covered by the quads between consecutive pairs.
    pub fn quad_area(&self) -> f64 {
        let n = self.len();
        let segs = if self.closed { n } else { n.saturating_sub(1) };
        (0..segs)
            .map(|i| {
                let j = (i + 1) % n;
                signed_area(&[self.a[i], self.a[j], self.b[j], self.b[i]]).abs()
            })
            .sum()
    }

    pub fn start_mid(&self) -> Point {
        self.a[0].lerp(self.b[0], 0.5)
    }

    pub fn end_mid(&self) -> Point {
        let n = self.len();
        if self.closed { self.start_mid() } else { self.a[n - 1].lerp(self.b[n - 1], 0.5) }
    }
}

/// Column from two rails (any direction) and optional rungs.
pub(crate) fn from_rails(a: &[Point], b: &[Point], rungs: &[[Point; 2]], closed: bool) -> Option<Column> {
    let a = sanitize(a, closed, 1e-6);
    let mut b = sanitize(b, closed, 1e-6);
    let closed = closed && a.len() >= 3 && b.len() >= 3;
    if a.len() < 2 || b.len() < 2 {
        return None;
    }
    if closed {
        if signed_area(&a).signum() != signed_area(&b).signum() {
            b.reverse();
        }
        b = ring_start_near(&b, a[0]);
    } else {
        let same = a[0].dist(b[0]) + a[a.len() - 1].dist(b[b.len() - 1]);
        let cross = a[0].dist(b[b.len() - 1]) + a[a.len() - 1].dist(b[0]);
        if cross < same {
            b.reverse();
        }
    }
    let pa = ArcPolyline::new(&a, closed);
    let pb = ArcPolyline::new(&b, closed);
    let (la, lb) = (pa.length(), pb.length());
    if la + lb <= 1e-9 || !(la + lb).is_finite() {
        return None;
    }
    // Knots: (arc length on A, arc length on B).
    let mut rk: Vec<(f64, f64)> = rungs
        .iter()
        .filter(|r| r[0].is_finite() && r[1].is_finite())
        .filter_map(|r| {
            let (a0, b1) = (pa.project(r[0])?, pb.project(r[1])?);
            let (a1, b0) = (pa.project(r[1])?, pb.project(r[0])?);
            Some(if a0.dist + b1.dist <= a1.dist + b0.dist { (a0.s, b1.s) } else { (a1.s, b0.s) })
        })
        .collect();
    rk.sort_by(|x, y| x.0.total_cmp(&y.0));
    let mut knots = vec![(0.0, 0.0)];
    for (sa, sb) in rk {
        let (la0, lb0) = knots[knots.len() - 1];
        if sa > la0 + 1e-6 && sb > lb0 + 1e-6 && sa < la - 1e-6 && sb < lb - 1e-6 {
            knots.push((sa, sb));
        }
    }
    knots.push((la, lb));
    let step = PAIR_STEP.max((la + lb) / MAX_PAIRS);
    let (ca, cb) = (pa.cumulative(), pb.cumulative());
    let mut out_a = Vec::new();
    let mut out_b = Vec::new();
    for w in knots.windows(2) {
        let ((sa0, sb0), (sa1, sb1)) = (w[0], w[1]);
        let (da, db) = (sa1 - sa0, sb1 - sb0);
        let n = ((da.max(db) / step).ceil() as usize).max(1);
        let mut ts: Vec<f64> = (0..=n).map(|k| k as f64 / n as f64).collect();
        if da > 1e-12 {
            ts.extend(ca.iter().filter(|&&s| s > sa0 && s < sa1).map(|&s| (s - sa0) / da));
        }
        if db > 1e-12 {
            ts.extend(cb.iter().filter(|&&s| s > sb0 && s < sb1).map(|&s| (s - sb0) / db));
        }
        ts.sort_by(f64::total_cmp);
        ts.dedup_by(|x, y| (*x - *y).abs() < 1e-9);
        for (k, t) in ts.iter().enumerate() {
            if k == 0 && !out_a.is_empty() {
                continue;
            }
            out_a.push(pa.point_at(sa0 + t * da));
            out_b.push(pb.point_at(sb0 + t * db));
        }
    }
    if closed && out_a.len() > 2 {
        out_a.pop();
        out_b.pop();
    }
    Some(Column { a: out_a, b: out_b, closed })
}

/// Clamp rail points that move backwards relative to the centre line (inner side of curves
/// tighter than the half width).
fn unfold(rail: &mut [Point], centre: &[Point]) {
    for i in 1..rail.len().min(centre.len()) {
        if (rail[i] - rail[i - 1]).dot(centre[i] - centre[i - 1]) < 0.0 {
            rail[i] = rail[i - 1];
        }
    }
}

/// Where a closed loop should start (its seam): unchanged unless vertex 0 is a sharp corner,
/// in which case the loop starts in the middle of its longest segment (a corner fan at the
/// seam would put extra penetrations into one hole).
fn seam_start(ring: &[Point]) -> Vec<Point> {
    let n = ring.len();
    let th = polyline::turn_angle(ring[n - 1], ring[0], ring[1]);
    if th < CORNER_DEG.to_radians() {
        return ring.to_vec();
    }
    let longest =
        (0..n).max_by(|&i, &j| ring[i].dist(ring[(i + 1) % n]).total_cmp(&ring[j].dist(ring[(j + 1) % n])));
    match longest {
        Some(i) => {
            let mid = ring[i].lerp(ring[(i + 1) % n], 0.5);
            ring_start_near(ring, mid)
        }
        None => ring.to_vec(),
    }
}

/// Column along a centre line with the given width.
pub(crate) fn from_centre_line(centre: &[Point], width: f64, closed: bool) -> Option<Column> {
    let mut c = sanitize(centre, closed, 1e-6);
    let closed = closed && c.len() >= 3;
    if c.len() < 2 {
        return None;
    }
    if closed {
        c = seam_start(&c);
    }
    let half = width.max(0.0) / 2.0;
    // Mitred pairs at the vertices.
    let (ma, mb) = if closed {
        (offset_ring(&c, half, 2.0), offset_ring(&c, -half, 2.0))
    } else {
        (offset_polyline(&c, half, 2.0), offset_polyline(&c, -half, 2.0))
    };
    let n = c.len();
    let segs = if closed { n } else { n - 1 };
    let seg_len = |i: usize| c[i].dist(c[(i + 1) % n]);
    // Corner zones: around a sharp vertex the stitches fan from the last perpendicular
    // stitch (where the inner offset lines meet) to the mitre and back.
    let corner = CORNER_DEG.to_radians();
    let zone: Vec<f64> = (0..n)
        .map(|i| {
            if !closed && (i == 0 || i == n - 1) {
                return 0.0;
            }
            let th = polyline::turn_angle(c[(i + n - 1) % n], c[i], c[(i + 1) % n]);
            if th < corner {
                return 0.0;
            }
            let d = half * (th / 2.0).tan();
            d.min(0.45 * seg_len((i + n - 1) % n).min(seg_len(i))).max(0.0)
        })
        .collect();
    let total = if closed { polyline::ring_length(&c) } else { polyline::length(&c) };
    let step = PAIR_STEP.max(total / MAX_PAIRS);
    let mut a = Vec::with_capacity(n);
    let mut b = Vec::with_capacity(n);
    let mut cc = Vec::with_capacity(n);
    for i in 0..segs {
        let j = (i + 1) % n;
        a.push(ma[i]);
        b.push(mb[i]);
        cc.push(c[i]);
        let l = seg_len(i);
        if l < 1e-12 {
            continue;
        }
        // Perpendicular stitches between the corner zones.
        let u = (c[j] - c[i]) * (1.0 / l);
        let nn = u.perp();
        let (s0, s1) = (zone[i], l - zone[j]);
        if s1 > s0 {
            let k = (((s1 - s0) / step).ceil() as usize).max(1);
            for m in 0..=k {
                let s = s0 + (s1 - s0) * m as f64 / k as f64;
                if s <= 1e-9 || s >= l - 1e-9 {
                    continue;
                }
                let q = c[i] + u * s;
                a.push(q + nn * half);
                b.push(q - nn * half);
                cc.push(q);
            }
        }
    }
    if !closed {
        a.push(ma[n - 1]);
        b.push(mb[n - 1]);
        cc.push(c[n - 1]);
    }
    unfold(&mut a, &cc);
    unfold(&mut b, &cc);
    Some(Column { a, b, closed })
}

/// Options for [`satin_stitches`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct SatinOpts {
    /// Advance of each stitch along the centre line (mm).
    pub spacing: f64,
    /// Pull compensation per side (mm).
    pub pull_abs: f64,
    /// Pull compensation per side as a fraction of the local width.
    pub pull_frac: f64,
    pub short_stitches: bool,
    /// Stitches longer than this are split (staggered); `INFINITY` disables.
    pub split_len: f64,
    pub min_stitch: f64,
    /// Shift of the sample positions in units of the spacing (0..1).
    pub phase: f64,
}

impl SatinOpts {
    /// Plain zig-zag (underlay, tack-down): no compensation, no short stitches, no split.
    pub fn zigzag(spacing: f64, env: &Env) -> SatinOpts {
        SatinOpts {
            spacing,
            pull_abs: 0.0,
            pull_frac: 0.0,
            short_stitches: false,
            split_len: f64::INFINITY,
            min_stitch: env.min_stitch,
            phase: 0.0,
        }
    }
}

/// Cumulative "progress" along a column (`len + 1` entries for closed columns): the
/// centre-line advance, but at least `RAIL_PROGRESS ×` the faster rail's advance across
/// the stitch direction, so the outer side of fans and tight turns stays dense. Rail
/// motion along the stitch direction (a flat column end opening up) does not count.
fn centre_cumulative(col: &Column) -> Vec<f64> {
    let c = col.centre();
    let n = c.len();
    let mut cum = Vec::with_capacity(n + 1);
    let mut acc = 0.0;
    cum.push(0.0);
    let step = |i: usize, j: usize| -> f64 {
        let dc = c[i].dist(c[j]);
        let u = (col.b[i] - col.a[i]).normalized();
        if u == Point::ZERO {
            return dc;
        }
        let across = |d: Point| (d - u * d.dot(u)).length();
        let rail = across(col.a[j] - col.a[i]).max(across(col.b[j] - col.b[i]));
        dc.max(RAIL_PROGRESS * rail)
    };
    for i in 1..n {
        acc += step(i - 1, i);
        cum.push(acc);
    }
    if col.closed && n > 1 {
        acc += step(n - 1, 0);
        cum.push(acc);
    }
    cum
}

/// Pair at centre-line arc length `s`. Plateaus (centre not moving while the rails do,
/// e.g. flat column ends) resolve to the widest pair.
fn pair_at(col: &Column, cum: &[f64], s: f64) -> (Point, Point) {
    let n = col.len();
    let total = cum[cum.len() - 1];
    let idx = |i: usize| i % n;
    if s <= 0.0 {
        let i = cum.partition_point(|x| *x <= 0.0).saturating_sub(1);
        return (col.a[idx(i)], col.b[idx(i)]);
    }
    if s >= total {
        let i = cum.partition_point(|x| *x < total).min(cum.len() - 1);
        return (col.a[idx(i)], col.b[idx(i)]);
    }
    let i = cum.partition_point(|x| *x <= s).saturating_sub(1).min(cum.len() - 2);
    let j = i + 1;
    let seg = cum[j] - cum[i];
    let t = if seg > 0.0 { (s - cum[i]) / seg } else { 0.0 };
    (col.a[idx(i)].lerp(col.a[idx(j)], t), col.b[idx(i)].lerp(col.b[idx(j)], t))
}

/// Needle points of a satin column: A, B, A, B, ... starting at pair 0.
pub(crate) fn satin_stitches(col: &Column, o: &SatinOpts) -> Vec<Point> {
    let m = col.len();
    if m == 0 {
        return Vec::new();
    }
    if m == 1 {
        return vec![col.a[0], col.b[0]];
    }
    let cum = centre_cumulative(col);
    let total = cum[cum.len() - 1];
    let spacing = o.spacing.max(0.05);
    let mut n = ((total / spacing).ceil() as usize).min(MAX_POINTS as usize);
    if col.closed {
        n = n.max(4);
        if n % 2 == 1 {
            n += 1;
        }
    } else {
        n = n.max(1);
    }
    let d = total / n as f64;
    let phase = o.phase.clamp(0.0, 0.999);
    let mut pos: Vec<f64> = Vec::with_capacity(n + 2);
    if col.closed {
        for k in 0..n {
            pos.push((k as f64 + phase) * d);
        }
    } else {
        let mut k = 0usize;
        loop {
            let s = (k as f64 + phase) * d;
            if s >= total - 1e-9 || k > n + 1 {
                break;
            }
            pos.push(s);
            k += 1;
        }
        pos.push(total);
    }
    let pairs: Vec<(Point, Point)> = pos.iter().map(|&s| pair_at(col, &cum, s)).collect();
    let np = pairs.len();
    let mut needles: Vec<Point> = Vec::with_capacity(np + 1);
    for (k, &(pa, pb)) in pairs.iter().enumerate() {
        let on_a = k % 2 == 0;
        let (side, other) = if on_a { (pa, pb) } else { (pb, pa) };
        let w = side.dist(other);
        let dir = (side - other).normalized();
        let comp = (o.pull_abs + o.pull_frac * w).max(-0.45 * w);
        let mut needle = side + dir * comp;
        if o.short_stitches && w > (4.0 * o.min_stitch).max(1.0) {
            let prev = if k > 0 {
                Some(pairs[k - 1])
            } else if col.closed {
                Some(pairs[np - 1])
            } else {
                None
            };
            let next = if k + 1 < np {
                Some(pairs[k + 1])
            } else if col.closed {
                Some(pairs[0])
            } else {
                None
            };
            if let (Some(p0), Some(p1)) = (prev, next) {
                let (s0, s1, t0, t1) = if on_a { (p0.0, p1.0, p0.1, p1.1) } else { (p0.1, p1.1, p0.0, p1.0) };
                let d_side = s0.dist(s1);
                let d_other = t0.dist(t1);
                if d_other > 1e-9 && d_side < SHORT_RATIO * d_other {
                    // Pattern over the points of this side: full, short, (severe: 80 %), short.
                    let frac = match (k / 2) % 4 {
                        1 | 3 => SHORT_FRACTION,
                        2 if d_side < SEVERE_RATIO * d_other => SEVERE_FRACTION,
                        _ => 1.0,
                    };
                    if frac < 1.0 {
                        needle = other.lerp(side, frac);
                    }
                }
            }
        }
        needles.push(needle);
    }
    if col.closed && !needles.is_empty() {
        needles.push(needles[0]);
    }
    // Split satin.
    if !o.split_len.is_finite() || o.split_len <= 0.0 {
        return needles;
    }
    let mut out = Vec::with_capacity(needles.len() * 2);
    out.push(needles[0]);
    for k in 1..needles.len() {
        let (p, q) = (needles[k - 1], needles[k]);
        let len = p.dist(q);
        if len > o.split_len {
            let parts = (len / o.split_len).ceil().min(1000.0) as usize;
            if k % 2 == 0 {
                for j in 1..parts {
                    out.push(p.lerp(q, j as f64 / parts as f64));
                }
            } else {
                for j in 1..=parts {
                    out.push(p.lerp(q, (j as f64 - 0.5) / parts as f64));
                }
            }
        }
        out.push(q);
    }
    out
}

// ---------------------------------------------------------------------------------------
// Auto columns from closed shapes
// ---------------------------------------------------------------------------------------

/// Accept a column if it covers the polygon area well and its stitches lie inside.
fn column_fits(col: &Column, poly: &Polygon) -> bool {
    let area = poly.area();
    if area.is_nan() || area <= 1e-9 || col.len() < 2 {
        return false;
    }
    let ratio = col.quad_area() / area;
    if !(0.85..=1.15).contains(&ratio) {
        return false;
    }
    let n = col.len();
    let step = (n / 200).max(1);
    let mut outside = 0usize;
    let mut total = 0usize;
    for i in (0..n).step_by(step) {
        let w = col.a[i].dist(col.b[i]);
        if w < 0.05 {
            continue;
        }
        total += 1;
        let mid = col.a[i].lerp(col.b[i], 0.5);
        // Pairs along a flat column end have their midpoint on the boundary itself.
        if !poly.contains(mid) && poly.boundary_distance(mid) > 0.05 {
            outside += 1;
        }
    }
    total == 0 || (outside as f64) < 0.05 * total as f64 + 1.0
}

/// Ring-shaped polygon (one hole): rails = outer ring and hole.
fn ring_column(poly: &Polygon) -> Option<Column> {
    let outer = &poly.outer;
    let mut hole = poly.holes.first()?.clone();
    hole.reverse(); // same orientation as the outer ring
    let hole = ring_start_near(&hole, outer[0]);
    let ah = ArcPolyline::new(&hole, true);
    let l = ah.length();
    let n = ((l / 1.0).ceil() as usize).clamp(8, 4000);
    let rungs: Vec<[Point; 2]> = (1..n)
        .filter_map(|k| {
            let h = ah.point_at(l * k as f64 / n as f64);
            project(h, outer, true).map(|pr| [pr.point, h])
        })
        .collect();
    from_rails(outer, &hole, &rungs, true)
}

/// Stroke-like polygon without holes: rails split at the skeleton ends.
fn skeleton_column(poly: &Polygon, spacing: f64) -> Option<Column> {
    let sk = skeleton(std::slice::from_ref(poly), &SkeletonOptions::default());
    let path = sk.longest_path()?;
    let spine_len = path.length();
    let max_r = path.radii.iter().copied().fold(0.0, f64::max).max(sk.cell);
    if spine_len < 1.0 * max_r || path.points.len() < 2 {
        return None; // blob, not a column
    }
    if sk.total_length() > 1.25 * spine_len + 4.0 * sk.cell {
        return None; // significant side branches
    }
    let outer = &poly.outer;
    let idx = SegmentIndex::from_rings(&[outer.as_slice()]);
    let sp = ArcPolyline::new(&path.points, false);
    let l = sp.length();
    let end_dir = |at_start: bool| -> (Point, Point) {
        let back = (max_r * 1.5).min(l / 3.0);
        if at_start {
            let e = sp.point_at(0.0);
            (e, (e - sp.point_at(back)).normalized())
        } else {
            let e = sp.point_at(l);
            (e, (e - sp.point_at(l - back)).normalized())
        }
    };
    let extend = |at_start: bool| -> Option<Point> {
        let (e, d) = end_dir(at_start);
        if let Some((_, hit, _)) = idx.ray_hit(e, d, 0.0, 6.0 * max_r + 2.0) {
            return Some(hit);
        }
        idx.nearest(e, f64::INFINITY).map(|n| n.0)
    };
    let e0 = extend(true)?;
    let e1 = extend(false)?;
    let ring = ArcPolyline::new(outer, true);
    let rl = ring.length();
    let s0 = ring.project(e0)?.s;
    let s1 = ring.project(e1)?.s;
    let gap = (s1 - s0).rem_euclid(rl);
    if gap < 1e-3 || rl - gap < 1e-3 {
        return None;
    }
    let rail1 = ring.sub_path(s0, s1);
    let mut rail2 = ring.sub_path(s1, s0);
    rail2.reverse();
    // Rungs perpendicular to the spine.
    let seg =
        |r: &[Point]| -> SegmentIndex { SegmentIndex::new(r.windows(2).map(|w| (w[0], w[1])).collect()) };
    let (i1, i2) = (seg(&rail1), seg(&rail2));
    let step = (2.0 * spacing).max(0.5).min(l / 4.0).max(1e-3);
    let reach = 4.0 * max_r + 1.0;
    let mut rungs = Vec::new();
    let mut s = step / 2.0;
    while s < l {
        let q = sp.point_at(s);
        let t = sp.smooth_tangent_at(s, max_r.max(2.0 * sk.cell));
        let nrm = t.perp();
        let hit = |ix: &SegmentIndex| -> Option<(Point, f64)> {
            let plus = ix.ray_hit(q, nrm, 0.0, reach).map(|h| (h.1, h.0));
            let minus = ix.ray_hit(q, -nrm, 0.0, reach).map(|h| (h.1, -h.0));
            match (plus, minus) {
                (Some(p), Some(m)) => Some(if p.1.abs() <= m.1.abs() { p } else { m }),
                (p, m) => p.or(m),
            }
        };
        if let (Some(h1), Some(h2)) = (hit(&i1), hit(&i2))
            && h1.1.signum() != h2.1.signum()
        {
            rungs.push([h1.0, h2.0]);
        }
        s += step;
    }
    from_rails(&rail1, &rail2, &rungs, false)
}

/// "Scan satin": stitches perpendicular to the principal axis, grouped in monotone cells.
fn scan_columns(poly: &Polygon, spacing: f64) -> Vec<Column> {
    let polys = std::slice::from_ref(poly);
    let axis = principal_axis(polys).map_or(0.0, |a| a.angle);
    let row_angle = axis + std::f64::consts::FRAC_PI_2;
    let frame = Frame::new(row_angle);
    let local = kasnak_geom::polygon::rotate_polygons(polys, -row_angle);
    let step = (spacing / 2.0).max(0.05);
    let rows = scan_rows(&local, step, 0.5);
    let cells = crate::fill::build_cells(&rows, 0.0, 0.0);
    cells
        .into_iter()
        .map(|cell| Column {
            a: cell.spans.iter().map(|s| frame.to_world(Point::new(s.x0, s.y))).collect(),
            b: cell.spans.iter().map(|s| frame.to_world(Point::new(s.x1, s.y))).collect(),
            closed: false,
        })
        .collect()
}

/// Columns for one closed polygon (never empty for a polygon with area).
pub(crate) fn auto_columns(poly: &Polygon, spacing: f64) -> Vec<Column> {
    if poly.holes.len() == 1
        && let Some(c) = ring_column(poly)
        && column_fits(&c, poly)
    {
        return vec![c];
    }
    if poly.holes.is_empty()
        && let Some(c) = skeleton_column(poly, spacing)
        && column_fits(&c, poly)
    {
        return vec![c];
    }
    scan_columns(poly, spacing)
}

// ---------------------------------------------------------------------------------------
// Generator
// ---------------------------------------------------------------------------------------

/// Top-stitch options from the parameters, fabric and machine.
pub(crate) fn top_opts(p: &SatinParams, env: &Env) -> SatinOpts {
    SatinOpts {
        spacing: (num(p.spacing, 0.1, 10.0, 0.4) * env.spacing_factor).max(0.1),
        pull_abs: num(p.pull_comp, -2.0, 5.0, 0.2) + env.pull_add,
        pull_frac: num(p.pull_comp_percent, 0.0, 2.0, 0.0) / 2.0,
        short_stitches: p.short_stitches,
        split_len: num(p.split_width, 1.0, 100.0, 7.0).min(env.max_stitch),
        min_stitch: env.min_stitch,
        phase: 0.0,
    }
}

/// All columns of a satin object's geometry, plus lines that could not become columns.
///
/// Open lines are always centre lines of `width`. Closed lines are filled with automatic
/// columns, or — with `centre_line` — sewn as a closed border loop of `width` along the line.
pub(crate) fn columns_of(geo: &Geo, width: f64, spacing: f64, centre_line: bool) -> (Vec<Column>, Vec<Line>) {
    let mut cols = Vec::new();
    let mut leftovers = Vec::new();
    match geo {
        Geo::Column { a, b, rungs, closed } => match from_rails(a, b, rungs, *closed) {
            Some(c) => cols.push(c),
            None => leftovers.extend(geo.as_lines()),
        },
        _ => {
            let lines = geo.as_lines();
            if !centre_line {
                for poly in polygons_of(&lines) {
                    cols.extend(auto_columns(&poly, spacing));
                }
            }
            for l in lines.iter().filter(|l| centre_line || !l.closed) {
                match from_centre_line(&l.points, width, l.closed) {
                    Some(c) => cols.push(c),
                    None => leftovers.push(l.clone()),
                }
            }
        }
    }
    cols.retain(|c| c.len() > 0);
    (cols, leftovers)
}

/// Underlay layers + top satin of one column, starting at its pair 0.
pub(crate) fn column_sequence(
    col: &Column,
    layers: &[UnderlayLayer],
    o: &SatinOpts,
    env: &Env,
) -> Vec<Point> {
    let mut pts: Vec<Point> = Vec::new();
    let mut c = col.clone();
    let push = |v: Vec<Point>, pts: &mut Vec<Point>| {
        let skip = usize::from(pts.last().is_some_and(|l| v.first().is_some_and(|f| f.dist(*l) < 1e-9)));
        pts.extend_from_slice(&v[skip.min(v.len())..]);
    };
    for layer in layers {
        let (lp, flips) = underlay::column_layer(&c, layer, env);
        push(lp, &mut pts);
        if flips && !c.closed {
            c = c.reversed();
        }
    }
    push(satin_stitches(&c, o), &mut pts);
    pts
}

/// Does the sequence of `layers` + top end at the far end of an open column?
fn ends_far(layers: &[UnderlayLayer]) -> bool {
    let passes = layers.iter().filter(|l| underlay::is_pass(l.kind)).count() + 1;
    passes % 2 == 1
}

/// Sew several columns: greedy nearest order, best orientation, underlay first.
pub(crate) fn sequence_columns(
    cols: &[Column],
    layers_for: &dyn Fn(&Column) -> Vec<UnderlayLayer>,
    o: &SatinOpts,
    entry: Option<Point>,
    exit: Option<Point>,
    env: &Env,
) -> Plan {
    let n = cols.len();
    let mut plan = Plan::new();
    if n == 0 {
        return plan;
    }
    let layers: Vec<Vec<UnderlayLayer>> = cols.iter().map(layers_for).collect();
    let reserved = match exit {
        Some(e) if n > 1 => (0..n).min_by(|&i, &j| {
            let d = |k: usize| cols[k].start_mid().dist(e).min(cols[k].end_mid().dist(e));
            d(i).total_cmp(&d(j))
        }),
        _ => None,
    };
    let mut used = vec![false; n];
    let mut cur = entry;
    for step in 0..n {
        let last_step = step + 1 == n;
        let mut best: Option<(f64, usize, bool)> = None; // (cost, column, reversed)
        for i in 0..n {
            if used[i] || (Some(i) == reserved && !last_step) {
                continue;
            }
            let c = &cols[i];
            let far = ends_far(&layers[i]);
            for rev in [false, true] {
                if c.closed && rev {
                    continue;
                }
                let (s, e) = if rev { (c.end_mid(), c.start_mid()) } else { (c.start_mid(), c.end_mid()) };
                let end = if c.closed || !far { s } else { e };
                let mut cost = cur.map_or(0.0, |p| if c.closed { 0.0 } else { p.dist(s) });
                if c.closed {
                    cost += cur.map_or(0.0, |p| c.centre()[c.nearest_pair(p)].dist(p));
                }
                if last_step {
                    if let Some(x) = exit {
                        cost += if c.closed { 0.0 } else { end.dist(x) };
                    }
                } else {
                    // Lookahead: prefer ending near the remaining columns.
                    let dist_to = |j: usize| cols[j].start_mid().dist(end).min(cols[j].end_mid().dist(end));
                    let free = (0..n).filter(|&j| j != i && !used[j] && Some(j) != reserved).map(dist_to);
                    let mut next = free.fold(f64::INFINITY, f64::min);
                    if !next.is_finite() {
                        next = reserved.filter(|&r| r != i && !used[r]).map_or(0.0, dist_to);
                    }
                    cost += 0.7 * next;
                }
                if best.is_none_or(|b| cost < b.0) {
                    best = Some((cost, i, rev));
                }
            }
        }
        let Some((_, i, rev)) = best else { break };
        used[i] = true;
        let mut col = if rev { cols[i].reversed() } else { cols[i].clone() };
        if col.closed
            && let Some(p) = cur.or(if last_step { exit } else { None })
        {
            col = col.rotated(col.nearest_pair(p));
        }
        // Start on the side nearest the current position (and end near a pinned exit).
        let seq = {
            let s1 = column_sequence(&col, &layers[i], o, env);
            let s2 = column_sequence(&col.swapped(), &layers[i], o, env);
            let score = |s: &Vec<Point>| -> f64 {
                let (Some(f), Some(l)) = (s.first(), s.last()) else { return f64::INFINITY };
                cur.map_or(0.0, |p| p.dist(*f))
                    + if last_step { exit.map_or(0.0, |x| x.dist(*l)) } else { 0.0 }
            };
            if score(&s2) + 1e-9 < score(&s1) { s2 } else { s1 }
        };
        if seq.is_empty() {
            continue;
        }
        let link = if plan.is_empty() { Link::Jump } else { gap_link(plan.end(), seq[0]) };
        cur = seq.last().copied();
        plan.push(link, seq);
    }
    plan
}

/// Satin generator entry point.
pub(crate) fn generate(
    geo: &Geo,
    p: &SatinParams,
    u: &Underlay,
    entry: Option<Point>,
    exit: Option<Point>,
    env: &Env,
) -> Plan {
    let o = top_opts(p, env);
    let width = num(p.width, 0.1, 50.0, 3.0);
    let (cols, leftovers) = columns_of(geo, width, o.spacing, p.centre_line);
    let strength = env.strength;
    let layers_for = |c: &Column| -> Vec<UnderlayLayer> {
        underlay::resolve(u, || underlay::auto_column(c.median_width(), strength))
    };
    let mut plan = sequence_columns(&cols, &layers_for, &o, entry, exit, env);
    if !leftovers.is_empty() {
        // Single points or degenerate rails: sew them as a run so nothing is lost.
        let run = crate::run::run_lines(&leftovers, env.stitch_len(2.5, 2.5), 1, plan.end().or(entry), None);
        plan.append(run, Link::Jump);
    }
    plan
}

#[cfg(test)]
mod tests {
    use super::*;
    use kasnak_geom::polygons_from_rings;

    fn p(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    fn env() -> Env {
        Env {
            min_stitch: 0.3,
            max_stitch: 7.0,
            trim_threshold: 2.0,
            spacing_factor: 1.0,
            pull_add: 0.0,
            strength: kasnak_core::UnderlayStrength::Standard,
        }
    }

    fn opts() -> SatinOpts {
        SatinOpts {
            spacing: 0.4,
            pull_abs: 0.0,
            pull_frac: 0.0,
            short_stitches: false,
            split_len: f64::INFINITY,
            min_stitch: 0.3,
            phase: 0.0,
        }
    }

    #[test]
    fn rails_zigzag_alternates() {
        let col = from_rails(&[p(0., 0.), p(10., 0.)], &[p(0., 3.), p(10., 3.)], &[], false).unwrap();
        let pts = satin_stitches(&col, &opts());
        assert_eq!(pts.len(), 26);
        for (k, q) in pts.iter().enumerate() {
            let expect_y = if k % 2 == 0 { 0.0 } else { 3.0 };
            assert!((q.y - expect_y).abs() < 1e-9, "{k}: {q:?}");
        }
        // Spacing along the centre.
        for w in pts.windows(2) {
            assert!(((w[1].x - w[0].x) - 0.4).abs() < 1e-9);
        }
    }

    #[test]
    fn reversed_rail_is_detected() {
        let col = from_rails(&[p(0., 0.), p(10., 0.)], &[p(10., 3.), p(0., 3.)], &[], false).unwrap();
        assert!(col.a[0].dist(p(0., 0.)) < 1e-9 && col.b[0].dist(p(0., 3.)) < 1e-9);
    }

    #[test]
    fn rungs_control_angle() {
        // Rail B is shifted; a rung pairs (5,0) with (8,3).
        let col =
            from_rails(&[p(0., 0.), p(10., 0.)], &[p(0., 3.), p(10., 3.)], &[[p(5., 0.), p(8., 3.)]], false)
                .unwrap();
        let i = col.a.iter().position(|q| q.dist(p(5.0, 0.0)) < 1e-9).unwrap();
        assert!(col.b[i].dist(p(8.0, 3.0)) < 1e-9);
    }

    #[test]
    fn pull_comp_widens() {
        let col = from_rails(&[p(0., 0.), p(10., 0.)], &[p(0., 3.), p(10., 3.)], &[], false).unwrap();
        let o = SatinOpts { pull_abs: 0.2, pull_frac: 0.05, ..opts() };
        let pts = satin_stitches(&col, &o);
        assert!((pts[0].y - (-0.2 - 0.15)).abs() < 1e-9);
        assert!((pts[1].y - (3.35)).abs() < 1e-9);
    }

    #[test]
    fn split_satin_limits_length() {
        let col = from_rails(&[p(0., 0.), p(10., 0.)], &[p(0., 10.), p(10., 10.)], &[], false).unwrap();
        let o = SatinOpts { split_len: 7.0, ..opts() };
        let pts = satin_stitches(&col, &o);
        for w in pts.windows(2) {
            assert!(w[0].dist(w[1]) <= 7.0 + 1e-9);
        }
    }

    #[test]
    fn centre_line_column_width() {
        let col = from_centre_line(&[p(0., 0.), p(20., 0.), p(20., 20.)], 4.0, false).unwrap();
        let w = col.median_width();
        assert!((w - 4.0).abs() < 1e-6, "{w}");
        // Stitches on the straight parts are perpendicular to the centre line.
        for (a, b) in col.a.iter().zip(&col.b) {
            let mid = a.lerp(*b, 0.5);
            if mid.x < 17.0 {
                assert!((a.x - b.x).abs() < 1e-9, "{a:?} {b:?}");
            }
            if mid.y > 3.0 {
                assert!((a.y - b.y).abs() < 1e-9, "{a:?} {b:?}");
            }
        }
    }

    #[test]
    fn short_stitches_on_tight_curve() {
        // Ring column with small inner radius.
        let mut outer = Vec::new();
        let mut inner = Vec::new();
        for i in 0..90 {
            let a = i as f64 / 90.0 * std::f64::consts::TAU;
            outer.push(p(6.0 * a.cos(), 6.0 * a.sin()));
            inner.push(p(1.5 * a.cos(), 1.5 * a.sin()));
        }
        let col = from_rails(&outer, &inner, &[], true).unwrap();
        let o = SatinOpts { short_stitches: true, ..opts() };
        let pts = satin_stitches(&col, &o);
        let short =
            pts.iter().filter(|q| (q.length() - 1.5).abs() > 0.2 && (q.length() - 6.0).abs() > 0.2).count();
        assert!(short > 5, "{short}");
    }

    #[test]
    fn auto_columns_bar_ring_and_blob() {
        let bar = polygons_from_rings(&[vec![p(0., 0.), p(30., 0.), p(30., 3.), p(0., 3.)]]);
        let cols = auto_columns(&bar[0], 0.4);
        assert_eq!(cols.len(), 1);
        // Stitches across the bar: widths ≈ 3.
        let w = cols[0].median_width();
        assert!((w - 3.0).abs() < 0.3, "{w}");

        let mut outer = Vec::new();
        let mut inner = Vec::new();
        for i in 0..120 {
            let a = i as f64 / 120.0 * std::f64::consts::TAU;
            outer.push(p(20.0 * a.cos(), 20.0 * a.sin()));
            inner.push(p(17.0 * a.cos(), 17.0 * a.sin()));
        }
        let ring = polygons_from_rings(&[outer, inner]);
        let cols = auto_columns(&ring[0], 0.4);
        assert_eq!(cols.len(), 1);
        assert!(cols[0].closed);

        let mut circle = Vec::new();
        for i in 0..120 {
            let a = i as f64 / 120.0 * std::f64::consts::TAU;
            circle.push(p(8.0 * a.cos(), 8.0 * a.sin()));
        }
        let blob = polygons_from_rings(&[circle]);
        let cols = auto_columns(&blob[0], 0.4);
        assert!(!cols.is_empty());
        let area: f64 = cols.iter().map(|c| c.quad_area()).sum();
        assert!((area / blob[0].area() - 1.0).abs() < 0.1, "{area}");
    }

    #[test]
    fn curved_stroke_uses_skeleton() {
        // Half annulus ("C" stroke), 3 mm wide.
        let mut ring = Vec::new();
        for i in 0..=60 {
            let a = std::f64::consts::PI * i as f64 / 60.0;
            ring.push(p(15.0 * a.cos(), 15.0 * a.sin()));
        }
        for i in (0..=60).rev() {
            let a = std::f64::consts::PI * i as f64 / 60.0;
            ring.push(p(12.0 * a.cos(), 12.0 * a.sin()));
        }
        let polys = polygons_from_rings(&[ring]);
        let cols = auto_columns(&polys[0], 0.4);
        assert_eq!(cols.len(), 1, "expected a single skeleton column");
        let w = cols[0].median_width();
        assert!((w - 3.0).abs() < 0.4, "{w}");
        let _ = env();
    }
}
