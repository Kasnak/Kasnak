//! Satin columns (PLAN.md §6.3).
//!
//! Every satin source is first turned into a [`Column`]: a dense list of corresponding
//! point pairs `(a[i], b[i])` across the column. Sources:
//! - `Shape::Column` rails (+ rungs): sections between rungs mapped by normalised arc length;
//! - an open path: centre line offset by ±width/2 (mitred, folds clamped);
//! - a closed path ("auto columns"): a ring with one hole → outer/hole rails; a stroke-like
//!   shape → rails split at the ends of its skeleton, rungs perpendicular to the skeleton;
//!   else "scan satin": monotone cells of stitches across the principal axis. Candidates
//!   that would stitch along the shape (branched letters) are rejected; such pieces are
//!   filled with tatami instead.
//!
//! [`satin_stitches`] then samples the column every `SatinOpts::spacing` (the advance per
//! stitch: half the `SatinParams::spacing`, PLAN D-33) **along its centre line**, alternates
//! sides, applies pull compensation, short stitches on tight curves and split satin above
//! the split width. A fixed `angle_deg` re-samples columns with [`fixed_angle_column`] and
//! sews closed shapes as fixed-angle scan satin.
//!
//! Wave K2 (D-45): [`SatinFx`] / [`SatinStyle`] add automatic spacing, per-side pull
//! compensation, rough edges, gradient density, raised passes and rows along the column;
//! [`trim_column`] does push compensation, [`centre_line_columns`] corner styles, and angle
//! lines steer closed shapes through `common::Warp`. With the legacy values every path is
//! the pre-wave code (bit-identical output).
//!
//! Wave Z (D-66): lean ([`leaned_column`]), the straight zig-zag ([`straight_positions`]) and
//! the S-stitch / open zig-zag tops ([`s_stitch`], [`top_opts`]). At their defaults (lean 0,
//! `SatinZigzag::Auto` or `Even`, `SatinTop::Plain`) none of them runs.
//!
//! Defaults v5 (wave Z, D-66): closed areas that automatic satin would sew as tatami or as
//! several columns (branched letters, imported glyph outlines) are sewn like outline-font
//! lettering ([`lettering_plan`], [`crate::lettering::lettering_columns`], LT-24): columns along the
//! skeleton joined inside the area with hidden travel. Fill travel never reaches the inset
//! outline across bare cloth (`fill::Router::strict_joins`).

use kasnak_core::fmath::KMath as _;
use crate::common::{
    ALONG_LENGTH, ALONG_STAGGER, CORNER_DEG, Env, INNER_MIN_SPACING, INNER_THIN_WIDTH, Link, MAX_POINTS,
    PUSH_MAX_FRACTION, Plan, Profile, RAIL_PROGRESS_V2, RAISED_INSET, RAISED_MAX_INSET, RAISED_SPACING,
    ROUGH_MAX_FRACTION, Rough, SEVERE_FRACTION_V2, SHORT_FRACTION_V2, SPLIT_STAGGER_V2, Warp,
    ZIGZAG_SPLIT_V2, auto_spacing_factor, gap_link, num,
};
use crate::shape::{Geo, Line, polygons_of};
use crate::underlay;
use kasnak_core::{
    CornerStyle, Point, SatinParams, SatinTop, SatinZigzag, Underlay, UnderlayKind, UnderlayLayer,
};
use kasnak_geom::polyline::{self, ArcPolyline, project, ring_start_near, sanitize, signed_area};
use kasnak_geom::skeleton::{SkeletonOptions, skeleton};
use kasnak_geom::{
    Frame, PointGrid, Polygon, SegmentIndex, offset_polyline, offset_ring, principal_axis, scan_rows,
};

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

    /// The column without `ends` mm (along its centre) at its start and end; `None` when nothing
    /// longer than it is wide is left. Closed columns have no ends.
    pub fn without_ends(self, ends: [f64; 2]) -> Option<Column> {
        if self.closed || ends == [0.0; 2] {
            return Some(self);
        }
        let mut cum = vec![0.0];
        for w in self.centre().windows(2) {
            cum.push(cum[cum.len() - 1] + w[0].dist(w[1]));
        }
        let (s0, s1) = (ends[0], cum[cum.len() - 1] - ends[1]);
        if s1 - s0 <= self.median_width() {
            return None;
        }
        let cut = |rail: &[Point]| -> Vec<Point> {
            let at = |s: f64| {
                let i = cum.partition_point(|&c| c < s).clamp(1, cum.len() - 1);
                let len = cum[i] - cum[i - 1];
                rail[i - 1]
                    .lerp(rail[i], if len > 0.0 { ((s - cum[i - 1]) / len).clamp(0.0, 1.0) } else { 0.0 })
            };
            let inner = cum.iter().zip(rail).filter(|(c, _)| **c > s0 && **c < s1).map(|(_, p)| *p);
            std::iter::once(at(s0)).chain(inner).chain(std::iter::once(at(s1))).collect()
        };
        Some(Column { a: cut(&self.a), b: cut(&self.b), closed: false })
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

/// Do the rungs, in order along rail `a`, run backwards along rail `b`? `None` without a clear answer.
fn rungs_run_backwards(a: &[Point], b: &[Point], rungs: &[[Point; 2]], closed: bool) -> Option<bool> {
    let (pa, pb) = (ArcPolyline::new(a, closed), ArcPolyline::new(b, closed));
    let mut at: Vec<(f64, f64)> =
        rungs.iter().filter_map(|r| Some((pa.project(r[0])?.s, pb.project(r[1])?.s))).collect();
    at.sort_by(|x, y| x.0.total_cmp(&y.0));
    let votes: i32 = at.windows(2).map(|w| if w[1].1 > w[0].1 { 1 } else { -1 }).sum();
    (votes != 0).then_some(votes < 0)
}

/// Column from two rails (any direction) and optional rungs. `by_rungs`: the rungs say which way rail
/// `b` runs (`SatinParams::centre_line`), else the distances between the rails' ends.
pub(crate) fn from_rails(
    a: &[Point],
    b: &[Point],
    rungs: &[[Point; 2]],
    closed: bool,
    by_rungs: bool,
) -> Option<Column> {
    let a = sanitize(a, closed, 1e-6);
    let mut b = sanitize(b, closed, 1e-6);
    let closed = closed && a.len() >= 3 && b.len() >= 3;
    if a.len() < 2 || b.len() < 2 {
        return None;
    }
    let backwards = if by_rungs { rungs_run_backwards(&a, &b, rungs, closed) } else { None };
    if closed {
        if backwards.unwrap_or(signed_area(&a).signum() != signed_area(&b).signum()) {
            b.reverse();
        }
        // The rung at the start of rail `a`, when the rungs are to be trusted (a column that crosses itself,
        // like an 8, has other parts of rail `b` nearby).
        let first =
            rungs.iter().filter(|_| by_rungs).min_by(|x, y| x[0].dist(a[0]).total_cmp(&y[0].dist(a[0])));
        b = ring_start_near(&b, first.map_or(a[0], |r| r[1]));
    } else {
        let same = a[0].dist(b[0]) + a[a.len() - 1].dist(b[b.len() - 1]);
        let cross = a[0].dist(b[b.len() - 1]) + a[a.len() - 1].dist(b[0]);
        if backwards.unwrap_or(cross < same) {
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

/// Column along a centre line with the given width.
pub(crate) fn from_centre_line(centre: &[Point], width: f64, closed: bool) -> Option<Column> {
    let c = sanitize(centre, closed, 1e-6);
    let closed = closed && c.len() >= 3;
    if c.len() < 2 {
        return None;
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
            let d = half * (th / 2.0).k_tan();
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

/// A column and whether its start / end is a free end of the source line (push
/// compensation applies there; corner joins of split lines are not free).
pub(crate) type EndedColumn = (Column, [bool; 2]);

/// Geometry of a styled corner (EF-14) at vertex `i` of a sanitised centre line.
#[derive(Debug, Clone, Copy)]
struct StyledCorner {
    /// Turn angle (radians).
    theta: f64,
    /// `half · tan(θ/2)`: distance from the vertex to where the inner rails meet.
    zone: f64,
}

/// Corners of a centre line that get a corner style: turns of 30° up to `max_deg` whose
/// corner zone fits into both neighbouring segments.
fn styled_corners(c: &[Point], half: f64, closed: bool, max_deg: f64) -> Vec<Option<StyledCorner>> {
    let n = c.len();
    let seg_len = |i: usize| c[i].dist(c[(i + 1) % n]);
    (0..n)
        .map(|i| {
            if n < 3 || (!closed && (i == 0 || i == n - 1)) {
                return None;
            }
            let th = polyline::turn_angle(c[(i + n - 1) % n], c[i], c[(i + 1) % n]);
            if !(CORNER_DEG.to_radians()..=max_deg.to_radians()).contains(&th) {
                return None;
            }
            let zone = half * (th / 2.0).k_tan();
            let room = seg_len((i + n - 1) % n).min(seg_len(i));
            (zone.is_finite() && zone <= 0.45 * room).then_some(StyledCorner { theta: th, zone })
        })
        .collect()
}

/// Column(s) along a centre line with a corner style (EF-14).
///
/// - `Fan`: [`from_centre_line`] (the legacy behaviour).
/// - `Mitre`: one column; at styled corners the stitches stay perpendicular to their leg
///   and meet on the mitre line (inner corner point → outer corner point), so the outer
///   corner is sharp.
/// - `Cap` / `Overlap`: the line is split into one column per leg at styled corners, each
///   with square ends; the leg after a corner always starts level with the outer corner
///   point, so it covers the corner (and the short join between the legs). With `Overlap`
///   the leg before the corner also runs on to the outer corner point (both legs cover it).
///   With `Cap` the leg before a right-angle corner (90° ± 1°) stops where the other leg
///   begins (a butt joint, no double layer); square ends cannot butt without a gap at other
///   angles, so those corners overlap.
///
/// Mitres apply to turns of 30°–[`CORNER_STYLE_MAX_DEG`], caps and overlaps to turns of
/// 30°–90° (square ends of sharper turns would stick out of the line); other corners (and
/// corners too close to the next one) keep the fan.
pub(crate) fn centre_line_columns(
    centre: &[Point],
    width: f64,
    closed: bool,
    style: CornerStyle,
) -> Vec<EndedColumn> {
    let free = [!closed, !closed];
    let fan = || from_centre_line(centre, width, closed).map(|c| (c, free)).into_iter().collect::<Vec<_>>();
    if style == CornerStyle::Fan {
        return fan();
    }
    let c = sanitize(centre, closed, 1e-6);
    let closed = closed && c.len() >= 3;
    if c.len() < 2 {
        return Vec::new();
    }
    let half = width.max(0.0) / 2.0;
    let max_deg = if style == CornerStyle::Mitre { crate::common::CORNER_STYLE_MAX_DEG } else { 90.5 };
    let corners = styled_corners(&c, half, closed, max_deg);
    if half <= 0.0 || corners.iter().all(Option::is_none) {
        return fan();
    }
    match style {
        CornerStyle::Mitre => {
            mitred_column(&c, half, closed, &corners).map(|col| (col, free)).into_iter().collect()
        }
        _ => split_legs(&c, width, closed, &corners, style == CornerStyle::Overlap),
    }
}

/// Cap / overlap corners: one column per leg between styled corners.
fn split_legs(
    c: &[Point],
    width: f64,
    closed: bool,
    corners: &[Option<StyledCorner>],
    overlap: bool,
) -> Vec<EndedColumn> {
    let n = c.len();
    // Legs as vertex index lists from styled corner to styled corner (open lines also from
    // the first and to the last vertex, which are never styled).
    let mut legs: Vec<Vec<usize>> = Vec::new();
    if closed {
        let styled: Vec<usize> = (0..n).filter(|&i| corners[i].is_some()).collect();
        for t in 0..styled.len() {
            let (from, to) = (styled[t], styled[(t + 1) % styled.len()]);
            let mut leg = vec![from];
            let mut i = from;
            loop {
                i = (i + 1) % n;
                leg.push(i);
                if i == to || leg.len() > n + 1 {
                    break;
                }
            }
            legs.push(leg);
        }
    } else {
        let mut cur = vec![0];
        for (i, corner) in corners.iter().enumerate().take(n).skip(1) {
            cur.push(i);
            if corner.is_some() {
                legs.push(std::mem::take(&mut cur));
                cur.push(i);
            }
        }
        legs.push(cur);
    }
    legs.retain(|l| l.len() >= 2);
    let nl = legs.len();
    let mut out = Vec::with_capacity(nl);
    for (k, leg) in legs.iter().enumerate() {
        let mut pts: Vec<Point> = leg.iter().map(|&i| c[i]).collect();
        let m = pts.len();
        let (start_corner, end_corner) = (corners[leg[0]], corners[leg[m - 1]]);
        // Leg after a corner: start level with the outer corner point (it covers the corner).
        if let Some(sc) = start_corner {
            let u = (pts[1] - pts[0]).normalized();
            pts[0] -= u * sc.zone;
        }
        // Leg before a corner: run on to the outer corner point (overlap), or stop where the
        // other leg begins (cap at a right angle).
        if let Some(ec) = end_corner {
            let u = (pts[m - 1] - pts[m - 2]).normalized();
            let right = (ec.theta - std::f64::consts::FRAC_PI_2).abs() <= 1f64.to_radians();
            let e = if !overlap && right { -ec.zone } else { ec.zone };
            pts[m - 1] += u * e;
        }
        if let Some(col) = from_centre_line(&pts, width, false) {
            out.push((col, [!closed && k == 0, !closed && k + 1 == nl]));
        }
    }
    out
}

/// Mitred corners: like [`from_centre_line`], but at styled corners the stitches stay
/// perpendicular to their leg up to the mitre line instead of fanning.
fn mitred_column(c: &[Point], half: f64, closed: bool, corners: &[Option<StyledCorner>]) -> Option<Column> {
    let n = c.len();
    let (ma, mb) = if closed {
        (offset_ring(c, half, 2.0), offset_ring(c, -half, 2.0))
    } else {
        (offset_polyline(c, half, 2.0), offset_polyline(c, -half, 2.0))
    };
    let segs = if closed { n } else { n - 1 };
    let seg_len = |i: usize| c[i].dist(c[(i + 1) % n]);
    // Fan corners (not styled) keep the legacy corner zone.
    let corner = CORNER_DEG.to_radians();
    let zone: Vec<f64> = (0..n)
        .map(|i| {
            if let Some(sc) = corners[i] {
                return sc.zone;
            }
            if !closed && (i == 0 || i == n - 1) {
                return 0.0;
            }
            let th = polyline::turn_angle(c[(i + n - 1) % n], c[i], c[(i + 1) % n]);
            if th < corner {
                return 0.0;
            }
            let d = half * (th / 2.0).k_tan();
            d.min(0.45 * seg_len((i + n - 1) % n).min(seg_len(i))).max(0.0)
        })
        .collect();
    let total = if closed { polyline::ring_length(c) } else { polyline::length(c) };
    let step = PAIR_STEP.max(total / MAX_PAIRS);
    let mut a = Vec::with_capacity(n);
    let mut b = Vec::with_capacity(n);
    let mut cc = Vec::with_capacity(n);
    // Pairs inside a mitre zone are exempt from the fold clamp.
    let mut mitre = Vec::with_capacity(n);
    // Pair at offset `s` along the leg direction `u` from corner vertex `v`, its inner end on
    // the mitre line (inner corner point → outer corner point); `before`: the leg leading
    // into the corner; `inner_a`: the inner side is rail A.
    let mitre_pair = |v: Point, u: Point, s: f64, sc: &StyledCorner, before: bool, inner_a: bool| {
        let n_in = if inner_a { u.perp() } else { -u.perp() };
        let outer = v + u * s - n_in * half;
        let cot = 1.0 / (sc.theta / 2.0).k_tan();
        let across = (s.abs() * cot).min(half) * s.signum();
        let inner = if before { v + u * s - n_in * across } else { v + u * s + n_in * across };
        if inner_a { (inner, outer) } else { (outer, inner) }
    };
    for i in 0..segs {
        let j = (i + 1) % n;
        let l = seg_len(i);
        if l < 1e-12 {
            continue;
        }
        let u = (c[j] - c[i]) * (1.0 / l);
        let nn = u.perp();
        // Start: the second half of a mitre zone (leg after the corner), else the vertex pair.
        match corners[i] {
            Some(sc) => {
                let u_prev = (c[i] - c[(i + n - 1) % n]).normalized();
                let inner_a = u_prev.perp().dot(u) > 0.0;
                let k = ((2.0 * sc.zone / step).ceil() as usize).max(1);
                for m in 1..k {
                    let s = -sc.zone + 2.0 * sc.zone * m as f64 / k as f64;
                    let (pa, pb) = mitre_pair(c[i], u, s, &sc, false, inner_a);
                    a.push(pa);
                    b.push(pb);
                    cc.push(c[i] + u * s);
                    mitre.push(true);
                }
            }
            None => {
                a.push(ma[i]);
                b.push(mb[i]);
                cc.push(c[i]);
                mitre.push(false);
            }
        }
        // Perpendicular stitches between the corner zones.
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
                mitre.push(false);
            }
        }
        // End: the first half of a mitre zone (leg before the corner), up to the outer point.
        if let Some(sc) = corners[j] {
            let u_next = (c[(j + 1) % n] - c[j]).normalized();
            let inner_a = u.perp().dot(u_next) > 0.0;
            let k = ((2.0 * sc.zone / step).ceil() as usize).max(1);
            for m in 1..=k {
                let s = -sc.zone + 2.0 * sc.zone * m as f64 / k as f64;
                let (pa, pb) = mitre_pair(c[j], u, s, &sc, true, inner_a);
                a.push(pa);
                b.push(pb);
                cc.push(c[j] + u * s);
                mitre.push(true);
            }
        }
    }
    if !closed {
        a.push(ma[n - 1]);
        b.push(mb[n - 1]);
        cc.push(c[n - 1]);
        mitre.push(false);
    }
    for rail in [&mut a, &mut b] {
        for i in 1..rail.len().min(cc.len()) {
            if !mitre[i] && !mitre[i - 1] && (rail[i] - rail[i - 1]).dot(cc[i] - cc[i - 1]) < 0.0 {
                rail[i] = rail[i - 1];
            }
        }
    }
    (a.len() >= 2).then_some(Column { a, b, closed })
}

/// In fixed-angle mode a stitch keeps at least this angle to the column's centre line
/// (degrees), i.e. it is never more than 70° off perpendicular.
pub(crate) const FIXED_MIN_ANGLE_DEG: f64 = 20.0;
/// Where the column crosses the stitch angle, the clamped lean flips sides only once the
/// column is this much (degrees) past it (hysteresis against wiggles).
const FIXED_FLIP_DEG: f64 = 3.0;
/// Perpendicular step of the extra lines that cover the corner of an open column end.
const FIXED_END_STEP: f64 = PAIR_STEP / 2.0;

/// A stitch line of a fixed-angle column: ends on rail A and B and their rail parameters.
type FixedLine = (Point, Point, f64, f64);

/// Per centre point: smoothed column tangent and fixed-angle stitch direction (zero where
/// the tangent is undefined). The direction is `angle` itself unless that is within 20° of
/// the column; there it is clamped to 20° on the side it leans to (flipping where the
/// column crosses `angle`).
fn fixed_directions(col: &Column, centre: &[Point], angle: f64) -> Vec<(Point, Point)> {
    let n = centre.len();
    let cp = ArcPolyline::new(centre, col.closed);
    let cum = cp.cumulative();
    // Light smoothing only: a wide window tilts the tangent on tight curves (the chord of an
    // S-bend through its inflection is not parallel to it).
    let h = 1.5 * PAIR_STEP;
    let u = Point::new(angle.k_cos(), angle.k_sin());
    let lim = FIXED_MIN_ANGLE_DEG.to_radians();
    let hyst = FIXED_FLIP_DEG.to_radians();
    let (pi, half_pi) = (std::f64::consts::PI, std::f64::consts::FRAC_PI_2);
    let tangents: Vec<Point> = (0..n).map(|i| cp.smooth_tangent_at(cum[i], h)).collect();
    // Angle of the stitch line relative to the column direction, in (-90°, 90°].
    let psi_of = |t: Point| -> f64 {
        let mut psi = u.dot(t.perp()).k_atan2(u.dot(t));
        if psi > half_pi {
            psi -= pi;
        } else if psi <= -half_pi {
            psi += pi;
        }
        psi
    };
    let next_lean = |lean: f64, psi: f64| -> f64 {
        if psi.abs() >= lim {
            psi.signum()
        } else if psi.signum() != lean && psi.abs() > hyst {
            -lean
        } else {
            lean
        }
    };
    let valid = || tangents.iter().filter(|t| **t != Point::ZERO);
    let mut lean = valid().next().map_or(1.0, |t| psi_of(*t).signum());
    if col.closed {
        // The lean at the start of a loop is the one its end arrives with.
        for t in valid() {
            lean = next_lean(lean, psi_of(*t));
        }
    }
    tangents
        .iter()
        .map(|&t| {
            if t == Point::ZERO {
                return (t, Point::ZERO);
            }
            let psi = psi_of(t);
            lean = next_lean(lean, psi);
            let rel = if psi.abs() >= lim { psi } else { lean * lim };
            (t, t * rel.k_cos() + t.perp() * rel.k_sin())
        })
        .collect()
}

/// Re-sample a column for a fixed stitch angle. Through the centre points stitch lines are
/// cast and clipped by the column outline (rails, plus the end caps of open columns): along
/// `angle`, or 20° to the column where it runs within 20° of `angle` (see
/// [`fixed_directions`]). Open columns get extra lines through their end caps so the
/// corners behind the first / beyond the last line are covered.
///
/// A line is dropped when it does not reach from one rail to the other (e.g. across the
/// outer corner of a bend), is much longer than the local width allows, or would take an
/// end backwards along the outline — so lines never cross. The gaps are filled with pairs
/// interpolated along the outline or, where those would leave the column, fan around one
/// point or break the skew limit, with the column's own pairs (the gap is widened until
/// that fits, within a work budget). Results are memoised for the swapped column.
pub(crate) fn fixed_angle_column(col: &Column, angle: f64) -> Column {
    // The same column is re-sampled for both sides (`swapped`) while sequencing: remember
    // the last few results.
    thread_local! {
        // Keyed on the maths too (D-120): (portable, angle, input, output).
        static MEMO: std::cell::RefCell<Vec<(bool, f64, Column, Column)>> = const { std::cell::RefCell::new(Vec::new()) };
    }
    let portable = kasnak_core::fmath::portable();
    let hit = MEMO.with(|m| {
        m.borrow().iter().find_map(|(p, a, input, out)| {
            if *p != portable || a.to_bits() != angle.to_bits() || input.closed != col.closed {
                None
            } else if input.a == col.a && input.b == col.b {
                Some(out.clone())
            } else if input.a == col.b && input.b == col.a {
                Some(out.swapped())
            } else {
                None
            }
        })
    });
    if let Some(out) = hit {
        return out;
    }
    let out = resample_fixed(col, angle);
    // Only moderate columns are kept (memory stays a few MB).
    if col.len() > 20_000 {
        return out;
    }
    MEMO.with(|m| {
        let mut m = m.borrow_mut();
        if m.len() >= 4 {
            m.remove(0);
        }
        m.push((portable, angle, col.clone(), out.clone()));
    });
    out
}

/// [`fixed_angle_column`] without the memo.
fn resample_fixed(col: &Column, angle: f64) -> Column {
    let n = col.len();
    if n < 2 || !angle.is_finite() || !col.a.iter().chain(&col.b).all(|p| p.is_finite()) {
        return col.clone();
    }
    let closed = col.closed;
    let (ra, rb) = (&col.a[..n], &col.b[..n]);
    let centre = col.centre();
    let td = fixed_directions(col, &centre, angle);
    // Outline segments tagged (side, arc length at the segment start): 0 = rail A,
    // 1 = rail B, 2 = start cap, 3 = end cap.
    let mut segs: Vec<(Point, Point)> = Vec::with_capacity(2 * n + 2);
    let mut info: Vec<(u8, f64)> = Vec::with_capacity(2 * n + 2);
    let mut rail_len = [0.0f64; 2];
    for (k, side) in [ra, rb].into_iter().enumerate() {
        let mut s = 0.0;
        for j in 0..if closed { n } else { n - 1 } {
            let (p, q) = (side[j], side[(j + 1) % n]);
            segs.push((p, q));
            info.push((k as u8, s));
            s += p.dist(q);
        }
        rail_len[k] = s;
    }
    if !closed {
        segs.push((ra[0], rb[0]));
        info.push((2, 0.0));
        segs.push((ra[n - 1], rb[n - 1]));
        info.push((3, 0.0));
    }
    // Each side's path along the outline: its rail, extended over both caps of an open
    // column (parameter 0 = the rail's first point).
    let paths: [ArcPolyline; 2] = if closed {
        [ArcPolyline::new(ra, true), ArcPolyline::new(rb, true)]
    } else {
        let ext = |r: &[Point], o: &[Point]| -> Vec<Point> {
            std::iter::once(o[0]).chain(r.iter().copied()).chain(std::iter::once(o[n - 1])).collect()
        };
        [ArcPolyline::new(&ext(ra, rb), false), ArcPolyline::new(&ext(rb, ra), false)]
    };
    let cap0 = ra[0].dist(rb[0]);
    let origin = if closed { 0.0 } else { cap0 };
    let point_on = |side: usize, s: f64| -> Point {
        let len = rail_len[side];
        let s = if closed && len > 0.0 { s.rem_euclid(len) } else { s + origin };
        paths[side].point_at(s)
    };
    let idx = SegmentIndex::new(segs);
    let lim_sin = FIXED_MIN_ANGLE_DEG.to_radians().k_sin();
    // Outline parameter of a hit expected on side `want`.
    let param = |h: &(f64, Point, usize), want: usize| -> Option<f64> {
        let (side, s0) = *info.get(h.2)?;
        let rail = if want == 0 { ra } else { rb };
        match side {
            2 => Some(-h.1.dist(rail[0])),
            3 => Some(rail_len[want] + h.1.dist(rail[n - 1])),
            s if usize::from(s) == want => Some(s0 + idx.segment(h.2).0.dist(h.1)),
            _ => None,
        }
    };
    // The stitch line through `c` along `d` (pointing to rail A). A line much longer than it
    // would be in a straight column of width `w` (it runs on into a bend) is rejected.
    let cast = |c: Point, d: Point, t: Point, w: f64| -> Option<FixedLine> {
        let reach = 0.75 * w / t.cross(d).abs().max(lim_sin) + 0.5;
        let ha = idx.ray_hit(c, d, 1e-9, reach)?;
        let hb = idx.ray_hit(c, -d, 1e-9, reach)?;
        let (sa, sb) = (param(&ha, 0)?, param(&hb, 1)?);
        let (ka, kb) = (info[ha.2].0, info[hb.2].0);
        if ka >= 2 && ka == kb {
            return None;
        }
        Some((ha.1, hb.1, sa, sb))
    };
    let widths = col.widths();
    let orient = |d: Point, i: usize| if (ra[i] - rb[i]).dot(d) < 0.0 { -d } else { d };
    // Extra lines through the cap of pair `i` between its middle and the corner left
    // uncovered: behind the first line (start) or beyond the last line (end).
    let cap_sweep = |lines: &mut Vec<FixedLine>, i: usize, start: bool| {
        let (t, d) = td[i];
        if t == Point::ZERO || d == Point::ZERO {
            return;
        }
        let d = orient(d, i);
        let (c, fwd) = (centre[i], d.cross(t));
        for corner in [ra[i], rb[i]] {
            let side = d.cross(corner - c);
            let uncovered = if start { side * fwd < 0.0 } else { side * fwd > 0.0 };
            if !uncovered || side.abs() < 0.02 {
                continue;
            }
            let k = ((side.abs() / FIXED_END_STEP).ceil() as usize).clamp(1, 400);
            let inward = if start { t * 1e-3 } else { t * -1e-3 };
            for j in 0..k {
                // Start: corner → middle (exclusive); end: middle (exclusive) → corner.
                let p = if start {
                    corner.lerp(c, j as f64 / k as f64)
                } else {
                    c.lerp(corner, (j + 1) as f64 / k as f64)
                };
                if let Some(l) = cast(p + inward, d, t, widths[i]) {
                    lines.push(l);
                }
            }
        }
    };
    let mut lines: Vec<FixedLine> = Vec::with_capacity(n + 64);
    if !closed {
        cap_sweep(&mut lines, 0, true);
    }
    // A line about every 2 pair steps along the centre (the gaps are interpolated).
    let mut since = f64::INFINITY;
    for i in 0..n {
        if i > 0 {
            since += centre[i].dist(centre[i - 1]);
        }
        let (t, d) = td[i];
        let end = !closed && (i == 0 || i == n - 1);
        if d == Point::ZERO || (since < 2.0 * PAIR_STEP - 1e-9 && !end) {
            continue;
        }
        let mut c = centre[i];
        if end {
            // Start just inside the column end so the line is clipped by the end cap.
            let other = if i == 0 { centre[1] } else { centre[n - 2] };
            let dd = c.dist(other);
            if dd > 1e-9 {
                c = c.lerp(other, (1e-3 / dd).min(0.5));
            }
        }
        if let Some(l) = cast(c, orient(d, i), t, widths[i]) {
            lines.push(l);
            since = 0.0;
        }
    }
    if !closed {
        cap_sweep(&mut lines, n - 1, false);
    }
    // Keep only lines that advance on both sides (outline parameters unwrapped around
    // closed rails), so no two lines cross.
    let unwrap = |s: f64, last: f64, len: f64| -> f64 {
        if !closed || len <= 0.0 {
            return s;
        }
        let mut delta = s - last.rem_euclid(len);
        if delta > len / 2.0 {
            delta -= len;
        } else if delta < -len / 2.0 {
            delta += len;
        }
        last + delta
    };
    const EPS: f64 = 1e-6;
    let mut kept: Vec<FixedLine> = Vec::with_capacity(lines.len());
    for (pa, pb, sa, sb) in lines {
        let Some(&(_, _, la, lb)) = kept.last() else {
            kept.push((pa, pb, sa, sb));
            continue;
        };
        let (ua, ub) = (unwrap(sa, la, rail_len[0]), unwrap(sb, lb, rail_len[1]));
        if ua >= la - EPS && ub >= lb - EPS {
            kept.push((pa, pb, ua, ub));
        }
    }
    if kept.len() < 2 {
        return col.clone();
    }
    if closed {
        // The loop closes onto its first line: later lines must not pass it.
        let (a0, b0, sa0, sb0) = kept[0];
        let (enda, endb) = (sa0 + rail_len[0], sb0 + rail_len[1]);
        kept.retain(|l| l.2 <= enda + EPS && l.3 <= endb + EPS);
        kept.push((a0, b0, enda, endb));
    }
    // The column's own pairs (outline parameters; closed rails unrolled over four turns).
    let rail_cum = |side: &[Point]| -> Vec<f64> {
        let mut c = Vec::with_capacity(n);
        let mut s = 0.0;
        for i in 0..n {
            if i > 0 {
                s += side[i - 1].dist(side[i]);
            }
            c.push(s);
        }
        c
    };
    let (cum_a, cum_b) = (rail_cum(ra), rail_cum(rb));
    let turns: &[f64] = if closed { &[-1.0, 0.0, 1.0, 2.0] } else { &[0.0] };
    let native: Vec<(f64, f64, usize)> = turns
        .iter()
        .flat_map(|&k| (0..n).map(move |i| (i, k)))
        .map(|(i, k)| (cum_a[i] + k * rail_len[0], cum_b[i] + k * rail_len[1], i))
        .collect();
    // Fill the gaps between consecutive lines: the column's own pairs that lie between them
    // on both sides, joined by pairs interpolated along the outline. Where that would send a
    // line out of the column (fans on tight curves, the lean flipping) or fan around one
    // point, the gap is widened by dropping lines on both sides until it fits.
    //
    // Pairs interpolated along the outline from `l` to `nx` (exclusive). False if they fan
    // around one side (it barely moves while the other sweeps more than a column width).
    let w_med = col.median_width();
    let fan_sweep = w_med.max(1.0);
    let step = |l: &FixedLine, nx: &FixedLine, out: &mut Vec<FixedLine>| -> bool {
        let (da, db) = (nx.2 - l.2, nx.3 - l.3);
        let m = ((da.max(db) / PAIR_STEP).ceil()).clamp(1.0, 4000.0) as usize;
        for j in 1..m {
            let t = j as f64 / m as f64;
            out.push((
                if da > EPS { point_on(0, l.2 + da * t) } else { l.0 },
                if db > EPS { point_on(1, l.3 + db * t) } else { l.1 },
                l.2 + da * t,
                l.3 + db * t,
            ));
        }
        let (lo, hi) = (da.min(db), da.max(db));
        hi <= fan_sweep || lo >= 0.25 * hi
    };
    // A gap is filled either directly (both ends interpolated along the outline: the lines
    // rotate evenly) or through the column's own pairs that lie between the two lines on
    // both sides (needed on tight curves, where direct lines would leave the column).
    let fill = |l: &FixedLine, nx: &FixedLine, own: bool, out: &mut Vec<FixedLine>| -> bool {
        if !own || (nx.2 - l.2).max(nx.3 - l.3) <= 2.0 * PAIR_STEP {
            return step(l, nx, out);
        }
        // Both parameter sequences of the own pairs are increasing: the pairs strictly
        // between the two lines on both sides form one run.
        let i0 =
            native.partition_point(|p| p.0 <= l.2 + EPS).max(native.partition_point(|p| p.1 <= l.3 + EPS));
        let i1 =
            native.partition_point(|p| p.0 < nx.2 - EPS).min(native.partition_point(|p| p.1 < nx.3 - EPS));
        let mut prev = *l;
        let mut ok = true;
        for &(sa, sb, i) in native.get(i0..i1).unwrap_or(&[]) {
            let cur = (ra[i], rb[i], sa, sb);
            ok &= step(&prev, &cur, out);
            out.push(cur);
            prev = cur;
        }
        ok & step(&prev, nx, out)
    };
    // The pair a line belongs to: the centre point nearest to its middle.
    let centre_grid: PointGrid<usize> = PointGrid::new(centre.iter().copied().zip(0..).collect());
    let pair_of = |l: &FixedLine| -> usize {
        centre_grid.nearest_k(l.0.lerp(l.1, 0.5), 1, |_| true).first().map_or(0, |x| x.2)
    };
    // Skew of a line: |sin| of its angle to the column direction at pair `i` (1 where
    // undefined).
    let min_sin = (FIXED_MIN_ANGLE_DEG - 2.0).to_radians().k_sin();
    let skew_at = |l: &FixedLine, i: usize| -> f64 {
        let (t, d) = (td[i].0, (l.1 - l.0).normalized());
        if d == Point::ZERO || t == Point::ZERO { 1.0 } else { t.cross(d).abs() }
    };
    // A filled-in line stays inside (it crosses no outline, and its middle joins the centre
    // point of its pair) and is not more skewed than the limit or the lines around it.
    let valid = |l: &FixedLine| -> bool {
        let (p, q) = (l.0, l.1);
        if p.dist(q) < 0.05 {
            return true;
        }
        let i = pair_of(l);
        !idx.crosses(p, q, 0.02)
            && !idx.crosses(p.lerp(q, 0.5), centre[i], 1e-6)
            && (p.dist(q) < 0.5 * w_med || skew_at(l, i) >= min_sin)
    };
    // How a gap fits (`Some(own pairs?)`): the lines advance, do not fan around one point,
    // stay inside and keep the skew limit.
    let fits = |l: &FixedLine, nx: &FixedLine, buf: &mut Vec<FixedLine>| -> Option<bool> {
        if nx.2 < l.2 - EPS || nx.3 < l.3 - EPS {
            return None;
        }
        if (nx.2 - l.2).max(nx.3 - l.3) <= 8.0 * PAIR_STEP {
            return Some(false); // neighbouring lines: what lies between them is inside
        }
        [false, true].into_iter().find(|&own| {
            buf.clear();
            // Every other line (and the last): neighbours 0.25 mm apart behave alike. Coarse
            // to fine, so a gap that does not fit is usually rejected after a few checks.
            fill(l, nx, own, buf)
                && [(0, 8), (4, 8), (2, 4)]
                    .iter()
                    .all(|&(from, by)| (from..buf.len()).step_by(by).all(|k| valid(&buf[k])))
                && buf.last().is_none_or(valid)
        })
    };
    // Widening stops once the gap spans this much outline on a side. Open columns can fall
    // back to their own end pairs (the caps) as the first / last line.
    let span_limit = 8.0 * w_med + 3.0;
    let cap_start: FixedLine = (ra[0], rb[0], 0.0, 0.0);
    let cap_end: FixedLine = (ra[n - 1], rb[n - 1], rail_len[0], rail_len[1]);
    // Chosen lines, each with how the gap before it is filled.
    let mut chosen: Vec<(FixedLine, bool)> = vec![(kept[0], true)];
    let mut buf: Vec<FixedLine> = Vec::new();
    // Work budget for widening (lines checked), so long columns stay near-linear.
    let mut budget = 6 * kept.len() + 1_000;
    let mut j = 1;
    while j < kept.len() {
        let mut nx = kept[j];
        let mut own = fits(&chosen[chosen.len() - 1].0, &nx, &mut buf);
        if own.is_none() && budget > 0 {
            // Drop lines alternately before and after the gap, in growing steps, until it
            // fits (closed columns keep their first line, and the last one closes the loop).
            let (mut lo, mut hi, mut turn) = (chosen.len() - 1, j, 0u32);
            let (mut cap0, mut cap1) = (false, false);
            loop {
                let l = if cap0 { cap_start } else { chosen[lo].0 };
                let r = if cap1 { cap_end } else { kept[hi] };
                let can_lo = !cap0 && (lo > 0 || !closed);
                let can_hi = !cap1 && (hi + 1 < kept.len() || !closed);
                if budget == 0 || (!can_lo && !can_hi) || (r.2 - l.2).max(r.3 - l.3) > span_limit {
                    break; // keep the gap as it is
                }
                let stride = 1usize << (turn / 2).min(10);
                if (turn % 2 == 0 && can_lo) || !can_hi {
                    if lo > 0 {
                        lo = lo.saturating_sub(stride);
                    } else {
                        cap0 = true;
                    }
                } else if hi + 1 < kept.len() {
                    hi = (hi + stride).min(kept.len() - 1);
                } else {
                    cap1 = true;
                }
                turn += 1;
                let l = if cap0 { cap_start } else { chosen[lo].0 };
                let r = if cap1 { cap_end } else { kept[hi] };
                let fit = fits(&l, &r, &mut buf);
                budget = budget.saturating_sub(buf.len() + 1);
                if let Some(o) = fit {
                    chosen.truncate(lo + 1);
                    if cap0 {
                        chosen[0].0 = cap_start;
                    }
                    (j, nx, own) = (hi, r, Some(o));
                    break;
                }
            }
        }
        chosen.push((nx, own.unwrap_or(true)));
        j += 1;
    }
    let mut out: Vec<FixedLine> = Vec::with_capacity(kept.len() * 2);
    for w in chosen.windows(2) {
        let (l, (nx, own)) = (&w[0].0, &w[1]);
        out.push(*l);
        let _ = fill(l, nx, *own, &mut out);
    }
    if let Some((last, _)) = chosen.last()
        && !closed
    {
        // Closed columns drop the repeated first line.
        out.push(*last);
    }
    if out.len() < 2 {
        return col.clone();
    }
    Column { a: out.iter().map(|x| x.0).collect(), b: out.iter().map(|x| x.1).collect(), closed }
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
    /// Fixed stitch angle (radians): columns are re-sampled so every pair lies on a line at
    /// this angle (see [`fixed_angle_column`]); short stitches only in fans.
    pub angle: Option<f64>,
    /// The pairs are already parallel lines (fixed-angle scan cells): progress is measured
    /// perpendicular to them; short stitches only in fans.
    pub parallel: bool,
    /// Wave Z lean (radians, 0 = square): applied to automatic-angle columns by
    /// [`leaned_column`] in [`column_sequence_fx`]; [`top_opts`] sets 0 for a fixed angle.
    pub lean: f64,
    /// Wave Z zig-zag stepping. `Auto` (Kasnak's pattern up to 0.2.0): the sample positions
    /// are spread evenly along the column's progress and needle `k` lies on rail A (even `k`)
    /// or B (odd `k`) at position `k` — so every leg, over and back, advances one step
    /// (half the same-rail spacing) and both slant equally from the square line. That *is*
    /// `Even`, so `Even` runs the same code (identical output). `Straight`: see
    /// [`straight_positions`].
    pub zigzag: SatinZigzag,
    /// Wave Z top pattern: `SStitch` runs [`s_stitch`]; `Zigzag` only changes the spacing
    /// (resolved in [`top_opts`]) and sews like `Plain` here.
    pub top: SatinTop,
}

impl SatinOpts {
    /// Plain zig-zag (underlay, tack-down): no compensation, no short stitches, no split.
    pub fn zigzag(spacing: f64, env: &Env) -> SatinOpts {
        SatinOpts {
            spacing,
            pull_abs: 0.0,
            pull_frac: 0.0,
            short_stitches: false,
            // D-48: long underlay legs are split (reference ~3.7 mm pieces).
            split_len: if env.v2() { ZIGZAG_SPLIT_V2.max(env.min_stitch * 2.0) } else { f64::INFINITY },
            min_stitch: env.min_stitch,
            phase: 0.0,
            angle: None,
            parallel: false,
            lean: 0.0,
            zigzag: SatinZigzag::Auto,
            top: SatinTop::Plain,
        }
    }
}

/// Cumulative "progress" along a column (`len + 1` entries for closed columns): the
/// centre-line advance, but at least `RAIL_PROGRESS ×` the faster rail's advance across
/// the stitch direction, so the outer side of fans and tight turns stays dense. Rail
/// motion along the stitch direction (a flat column end opening up) does not count.
fn centre_cumulative(col: &Column, fixed: bool) -> Vec<f64> {
    centre_cumulative_with(col, fixed, RAIL_PROGRESS)
}

/// [`centre_cumulative`] with a given minimum share of the faster rail's advance.
fn centre_cumulative_with(col: &Column, fixed: bool, rail_progress: f64) -> Vec<f64> {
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
        // Parallel stitch lines: the centre's progress is the distance between the lines.
        let centre = if fixed { across(c[j] - c[i]) } else { dc };
        centre.max(rail_progress * rail)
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

/// Wave-K2 effects on top satin stitches (D-45). [`SatinFx::NONE`] gives exactly the
/// legacy output.
#[derive(Clone, Copy)]
pub(crate) struct SatinFx<'a> {
    /// EF-09: the advance is multiplied by [`auto_spacing_factor`] of each stitch's length.
    pub auto_spacing: bool,
    /// EF-07: absolute pull compensation per side `[A, B]` (replaces `SatinOpts::pull_abs`).
    pub pull_sides: Option<[f64; 2]>,
    /// DE-01: rough edges.
    pub rough: Option<Rough>,
    /// FS-17: spacing factor at a point of the column (its own start-to-end position).
    pub density: Option<&'a dyn Fn(Point) -> f64>,
    /// The column's sides are exchanged relative to the object's rails (side A = `col.b`).
    pub swapped: bool,
    /// Defaults v2 (D-48): staggered split points and 78 % short stitches.
    pub v2: bool,
}

impl SatinFx<'_> {
    pub const NONE: SatinFx<'static> = SatinFx {
        auto_spacing: false,
        pull_sides: None,
        rough: None,
        density: None,
        swapped: false,
        v2: false,
    };

    /// No effects, defaults version of `env`.
    pub fn plain(env: &Env) -> SatinFx<'static> {
        SatinFx { v2: env.v2(), ..SatinFx::NONE }
    }

    /// Same effects for the column with its sides exchanged.
    pub fn flipped(&self) -> Self {
        SatinFx { swapped: !self.swapped, ..*self }
    }
}

/// Sample positions (progress) with a spacing that varies per pair: `o.spacing ×` the
/// auto-spacing factor of the pair's length `×` the density factor at its centre. The
/// count is chosen so the largest gap is at most the local spacing (rounded up), closed
/// columns get an even count (they end where they start).
fn weighted_positions(col: &Column, cum: &[f64], o: &SatinOpts, fx: &SatinFx) -> Vec<f64> {
    let m = col.len();
    let base = o.spacing.max(0.05);
    let mult: Vec<f64> = (0..m)
        .map(|i| {
            let mut f = 1.0;
            if fx.auto_spacing {
                // At the stitch length (needle to needle), as measured on the reference.
                let w = col.a[i].dist(col.b[i]);
                let comp = |p: f64| (p + o.pull_frac * w).max(-0.45 * w);
                let (pa, pb) = fx.pull_sides.map_or((o.pull_abs, o.pull_abs), |s| (s[0], s[1]));
                f *= auto_spacing_factor(w + comp(pa) + comp(pb));
            }
            if let Some(d) = fx.density {
                f *= d(col.a[i].lerp(col.b[i], 0.5));
            }
            if f.is_finite() { f.clamp(0.25, 40.0) } else { 1.0 }
        })
        .collect();
    let mut ucum = Vec::with_capacity(cum.len());
    ucum.push(0.0);
    for i in 0..cum.len() - 1 {
        let j = (i + 1) % m;
        let sigma = base * 0.5 * (mult[i] + mult[j]);
        ucum.push(ucum[i] + (cum[i + 1] - cum[i]).max(0.0) / sigma);
    }
    let total = cum[cum.len() - 1];
    let total_u = ucum[ucum.len() - 1];
    let mut n = (total_u.ceil().max(0.0) as usize).min(MAX_POINTS as usize);
    if col.closed {
        n = n.max(4);
        if n % 2 == 1 {
            n += 1;
        }
    } else {
        n = n.max(1);
    }
    let du = total_u / n as f64;
    let phase = o.phase.clamp(0.0, 0.999);
    // Progress at u (monotone inverse of `ucum`).
    let s_of = |u: f64| -> f64 {
        let i = ucum.partition_point(|x| *x <= u).saturating_sub(1).min(ucum.len() - 2);
        let seg = ucum[i + 1] - ucum[i];
        let t = if seg > 0.0 { ((u - ucum[i]) / seg).clamp(0.0, 1.0) } else { 0.0 };
        cum[i] + (cum[i + 1] - cum[i]) * t
    };
    let mut pos: Vec<f64> = Vec::with_capacity(n + 2);
    if col.closed {
        for k in 0..n {
            pos.push(s_of((k as f64 + phase) * du));
        }
    } else {
        let mut k = 0usize;
        loop {
            let u = (k as f64 + phase) * du;
            if u >= total_u - 1e-9 || k > n + 1 {
                break;
            }
            pos.push(s_of(u));
            k += 1;
        }
        pos.push(total);
    }
    pos
}

/// Push compensation (EF-08): an open column shortened by `d0` at its start and `d1` at its
/// end (measured along its progress, each at most [`PUSH_MAX_FRACTION`] of its length).
pub(crate) fn trim_column(col: &Column, d0: f64, d1: f64) -> Column {
    let (d0, d1) =
        (if d0.is_finite() { d0.max(0.0) } else { 0.0 }, if d1.is_finite() { d1.max(0.0) } else { 0.0 });
    if col.closed || col.len() < 2 || (d0 <= 0.0 && d1 <= 0.0) {
        return col.clone();
    }
    let cum = centre_cumulative(col, false);
    let total = cum[cum.len() - 1];
    if total.is_nan() || total <= 1e-6 {
        return col.clone();
    }
    let cap = PUSH_MAX_FRACTION * total;
    let (s0, s1) = (d0.min(cap), total - d1.min(cap));
    let mut a = Vec::with_capacity(col.len());
    let mut b = Vec::with_capacity(col.len());
    if s0 > 0.0 {
        let (pa, pb) = pair_at(col, &cum, s0);
        a.push(pa);
        b.push(pb);
    }
    for (i, &c) in cum.iter().enumerate().take(col.len()) {
        let keep_start = if s0 > 0.0 { c > s0 + 1e-9 } else { true };
        let keep_end = if s1 < total { c < s1 - 1e-9 } else { true };
        if keep_start && keep_end {
            a.push(col.a[i]);
            b.push(col.b[i]);
        }
    }
    if s1 < total {
        let (pa, pb) = pair_at(col, &cum, s1);
        a.push(pa);
        b.push(pb);
    }
    if a.len() < 2 {
        return col.clone();
    }
    Column { a, b, closed: false }
}

/// Gradient density (FS-17) of one column: the factor at a point is the profile at the
/// point's position along the column's centre line (its own start = 0, end = 1), so the
/// gradient stays put when the column is sewn backwards or re-sampled for a fixed angle.
pub(crate) struct ColumnProfile<'p> {
    idx: SegmentIndex,
    cum: Vec<f64>,
    total: f64,
    profile: &'p Profile,
}

impl<'p> ColumnProfile<'p> {
    pub fn new(col: &Column, profile: &'p Profile) -> Self {
        let c = col.centre();
        let n = c.len();
        let segs = if col.closed { n } else { n.saturating_sub(1) };
        let mut cum = Vec::with_capacity(segs + 1);
        let mut acc = 0.0;
        let mut list = Vec::with_capacity(segs);
        for i in 0..segs {
            let (p, q) = (c[i], c[(i + 1) % n]);
            cum.push(acc);
            acc += p.dist(q);
            list.push((p, q));
        }
        ColumnProfile { idx: SegmentIndex::new(list), cum, total: acc, profile }
    }

    pub fn factor(&self, p: Point) -> f64 {
        if self.total.is_nan() || self.total <= 0.0 {
            return self.profile.at(0.0);
        }
        match self.idx.nearest(p, f64::INFINITY) {
            Some((q, _, seg)) => {
                let s = self.cum.get(seg).copied().unwrap_or(0.0) + self.idx.segment(seg).0.dist(q);
                self.profile.at(s / self.total)
            }
            None => 1.0,
        }
    }
}

/// Fractions across a column (0 = its rail A, 1 = rail B) of rows sewn **along** it (OS-12):
/// adjacent rows `step` apart in a column of width `w`, the gradient profile (if any)
/// spreading them from the object's side A (`t = 0`) to side B.
fn along_fractions(w: f64, step: f64, profile: Option<&Profile>, swapped: bool) -> Vec<f64> {
    const SAMPLES: usize = 64;
    let f = |t: f64| -> f64 {
        match profile {
            Some(p) => p.at(if swapped { 1.0 - t } else { t }),
            None => 1.0,
        }
    };
    let mut ucum = Vec::with_capacity(SAMPLES + 1);
    ucum.push(0.0);
    for k in 0..SAMPLES {
        let t = (k as f64 + 0.5) / SAMPLES as f64;
        ucum.push(ucum[k] + w / SAMPLES as f64 / (step * f(t)));
    }
    let total_u = ucum[SAMPLES];
    let rows = (total_u.round().max(1.0) as usize).min(4000);
    (0..rows)
        .map(|r| {
            let u = (r as f64 + 0.5) * total_u / rows as f64;
            let i = ucum.partition_point(|x| *x <= u).saturating_sub(1).min(SAMPLES - 1);
            let seg = ucum[i + 1] - ucum[i];
            let t = if seg > 0.0 { (u - ucum[i]) / seg } else { 0.0 };
            ((i as f64 + t) / SAMPLES as f64).clamp(0.0, 1.0)
        })
        .collect()
}

/// Needle points along one row of an along-column: stitches of `len` with the grid shifted
/// by `offset × len` (stagger), corners sharper than 30° kept, no stitch shorter than `gap`
/// at the ends or corners. Closed rows return to their start.
fn along_row(line: &[Point], closed: bool, len: f64, offset: f64, gap: f64) -> Vec<Point> {
    let ap = ArcPolyline::new(line, closed);
    let total = ap.length();
    if total.is_nan() || total <= 1e-9 || line.is_empty() {
        return line.first().copied().into_iter().collect();
    }
    let flags = kasnak_geom::corner_flags(line, closed, CORNER_DEG);
    let cum = ap.cumulative();
    let mut fixed: Vec<f64> = vec![0.0];
    fixed
        .extend((0..line.len()).filter(|&i| flags.get(i).copied().unwrap_or(false) && i > 0).map(|i| cum[i]));
    fixed.push(total);
    fixed.sort_by(f64::total_cmp);
    fixed.dedup_by(|x, y| (*x - *y).abs() < 1e-9);
    let mut out: Vec<f64> = Vec::new();
    for w in fixed.windows(2) {
        let (s0, s1) = (w[0], w[1]);
        out.push(s0);
        let mut k = ((s0 - offset * len) / len).floor() as i64 + 1;
        let mut guard = 0;
        loop {
            let s = offset * len + k as f64 * len;
            if s >= s1 - gap || guard > 100_000 {
                break;
            }
            if s > s0 + gap {
                out.push(s);
            }
            k += 1;
            guard += 1;
        }
    }
    out.push(total);
    out.into_iter().map(|s| ap.point_at(if closed && s >= total { 0.0 } else { s })).collect()
}

/// Rows along a column (OS-12): rows `o.spacing` apart following the rails, sewn back and
/// forth (open columns) or as concentric loops (closed columns), stitches of
/// [`ALONG_LENGTH`] staggered row to row.
fn along_rows(col: &Column, o: &SatinOpts, fx: &SatinFx, profile: Option<&Profile>, env: &Env) -> Vec<Point> {
    let n = col.len();
    if n < 2 {
        return col.a.iter().take(1).copied().collect();
    }
    let fr = along_fractions(col.median_width(), o.spacing.max(0.05), profile, fx.swapped);
    let len = env.stitch_len(ALONG_LENGTH, ALONG_LENGTH);
    let gap = env.min_stitch.max(0.25 * len);
    let mut out: Vec<Point> = Vec::new();
    for (r, &f) in fr.iter().enumerate() {
        let line: Vec<Point> = col.a.iter().zip(&col.b).map(|(a, b)| a.lerp(*b, f)).collect();
        let line = sanitize(&line, col.closed, 1e-6);
        if line.is_empty() {
            continue;
        }
        let offset = (r as u32 % ALONG_STAGGER) as f64 / ALONG_STAGGER as f64;
        let closed = col.closed && line.len() >= 3;
        let mut pts = along_row(&line, closed, len, offset, gap);
        if !col.closed && r % 2 == 1 {
            pts.reverse();
        }
        out.extend(pts);
    }
    out
}

/// Number of passes from one end of an open column to the other in its top stitches.
fn top_passes(col: &Column, o: &SatinOpts, style: &SatinStyle) -> usize {
    if style.along {
        along_fractions(col.median_width(), o.spacing.max(0.05), style.profile.as_ref(), false).len()
    } else {
        1 + usize::from(style.padding)
    }
}

/// Per-object wave-K2 settings of a satin (D-45), resolved once. [`SatinStyle::LEGACY`]
/// sews exactly like before the wave.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SatinStyle {
    pub auto_spacing: bool,
    /// Absolute pull compensation per side `[A, B]` (fabric included).
    pub pull_sides: Option<[f64; 2]>,
    pub rough: Option<Rough>,
    pub profile: Option<Profile>,
    /// Raised satin: padding passes below the top (`layers − 1`).
    pub padding: u8,
    /// Rows along the column (OS-12).
    pub along: bool,
    /// Joins between columns up to this long are sewn as a direct stitch (legs of capped /
    /// overlapped corners, where the join lies under the next leg); 0 = default linking.
    pub join: f64,
}

impl SatinStyle {
    pub const LEGACY: SatinStyle = SatinStyle {
        auto_spacing: false,
        pull_sides: None,
        rough: None,
        profile: None,
        padding: 0,
        along: false,
        join: 0.0,
    };
}

/// Needle points of a satin column: A, B, A, B, ... starting at pair 0.
pub(crate) fn satin_stitches(col: &Column, o: &SatinOpts) -> Vec<Point> {
    satin_stitches_fx(col, o, &SatinFx::NONE)
}

/// [`satin_stitches`] with the wave-K2 effects.
pub(crate) fn satin_stitches_fx(col: &Column, o: &SatinOpts, fx: &SatinFx) -> Vec<Point> {
    let converted;
    let col = match o.angle {
        Some(a) => {
            converted = fixed_angle_column(col, a);
            &converted
        }
        None => col,
    };
    let fixed = o.angle.is_some() || o.parallel;
    let m = col.len();
    if m == 0 {
        return Vec::new();
    }
    if m == 1 {
        return vec![col.a[0], col.b[0]];
    }
    // D-48: the outer rail of curves stays within ~10 % of the centre spacing (reference
    // 5–10 %; v1 lets it open up to 1 / 0.75).
    let cum = if fx.v2 {
        centre_cumulative_with(col, fixed, RAIL_PROGRESS_V2)
    } else {
        centre_cumulative(col, fixed)
    };
    let pos: Vec<f64> = if fx.auto_spacing || fx.density.is_some() {
        weighted_positions(col, &cum, o, fx)
    } else {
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
        pos
    };
    let pos = if o.zigzag == SatinZigzag::Straight { straight_positions(&pos, col.closed) } else { pos };
    let pairs: Vec<(Point, Point)> = pos.iter().map(|&s| pair_at(col, &cum, s)).collect();
    let np = pairs.len();
    let mut needles: Vec<Point> = Vec::with_capacity(np + 1);
    // Edge points sewn so far on the object's side A / B (rough-edge pattern index).
    let mut edge_count = [0i64; 2];
    // v2 short stitches: share of points still owed per column side (error diffusion).
    let mut owed = [0.0f64; 2];
    for (k, &(pa, pb)) in pairs.iter().enumerate() {
        let on_a = k % 2 == 0;
        let (side, other) = if on_a { (pa, pb) } else { (pb, pa) };
        let w = side.dist(other);
        let dir = (side - other).normalized();
        // 0 = the object's side A, 1 = side B.
        let side_id = usize::from(on_a == fx.swapped);
        let pull = match fx.pull_sides {
            Some(s) => s[side_id],
            None => o.pull_abs,
        };
        let mut comp = (pull + o.pull_frac * w).max(-0.45 * w);
        if let Some(r) = fx.rough {
            let j = edge_count[side_id];
            edge_count[side_id] += 1;
            let depth = r.depth(side_id, j);
            if depth > 0.0 {
                comp = (comp - depth).max(-ROUGH_MAX_FRACTION * w).min(comp);
            }
        }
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
                // Fixed angle: only fans (lines pivoting on one rail) get short stitches.
                let crowded = if fixed { SEVERE_RATIO } else { SHORT_RATIO };
                // D-48: on wide columns whose inner rail would crowd below INNER_MIN_SPACING,
                // an evenly spread share of its points is shortened so the rail keeps about
                // that spacing (holes per mm); tight curves shorten at least one in four.
                let thin = if fx.v2 && !fixed && w >= INNER_THIN_WIDTH && d_side < d_other {
                    (1.0 - d_side / INNER_MIN_SPACING).clamp(0.0, 0.5)
                } else {
                    0.0
                };
                let tight = d_other > 1e-9 && d_side < crowded * d_other;
                if fx.v2 && !(tight && !fixed && d_side < SEVERE_RATIO * d_other) && (tight || thin > 0.0) {
                    let rate = if tight { thin.max(0.25) } else { thin };
                    let acc = &mut owed[k % 2];
                    *acc += rate;
                    if *acc >= 1.0 - 1e-9 {
                        *acc -= 1.0;
                        needle = other.lerp(side, SHORT_FRACTION_V2);
                    }
                } else if d_other > 1e-9 && d_side < crowded * d_other {
                    // Pattern over the points of this side: full, short, (severe: 80 %), short.
                    let (short, severe) = if fx.v2 {
                        (SHORT_FRACTION_V2, SEVERE_FRACTION_V2)
                    } else {
                        (SHORT_FRACTION, SEVERE_FRACTION)
                    };
                    let severe_zone = !fixed && d_side < SEVERE_RATIO * d_other;
                    let frac = if fx.v2 && !severe_zone {
                        // D-48: tight curves shorten one inner point in four (reference 8–16 %),
                        // so the inner band stays covered.
                        if (k / 2) % 4 == 2 { short } else { 1.0 }
                    } else {
                        match (k / 2) % 4 {
                            1 | 3 => short,
                            2 if severe_zone => severe,
                            _ => 1.0,
                        }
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
    if o.top == SatinTop::SStitch {
        needles = s_stitch(&needles, col, &pos, o);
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
            if fx.v2 {
                // D-48: `parts` pieces, split points staggered (no piece above the limit).
                let f = SPLIT_STAGGER_V2[k % SPLIT_STAGGER_V2.len()];
                let room = (o.split_len * (1.0 - 1e-9) * parts as f64 / len - 1.0).max(0.0);
                let shift = (2.0 * (f - 0.5)).clamp(-room, room);
                for j in 1..parts {
                    out.push(p.lerp(q, (j as f64 + shift) / parts as f64));
                }
            } else if k % 2 == 0 {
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

/// Largest lean (degrees) a satin accepts.
const LEAN_MAX_DEG: f64 = 60.0;
/// S-stitch: the inner needle points shift this fraction of the stitch along the column…
const S_SHIFT: f64 = 1.0 / 6.0;
/// …but at most this far (mm).
const S_MAX_SHIFT: f64 = 1.0;
/// S-stitch: stitches narrower than this (mm, or 3 × the minimum stitch) stay plain.
const S_MIN_WIDTH: f64 = 1.5;
/// S-stitch: offsets of the inner points' fractions, cycled stitch by stitch.
const S_STAGGER: [f64; 3] = [0.0, 0.05, -0.05];

/// `SatinZigzag::Straight` (wave Z): the evenly spread positions `pos` paired up so needle
/// `2j` (rail A) and needle `2j + 1` (rail B) share position `q_j = pos[2j]`. Each A → B
/// stitch is square across the column; the B → A stitch takes the whole step (two
/// positions, the same-rail spacing) to `q_{j+1}`. Needle points per rail stay the same-rail
/// spacing apart. Open columns also get a square stitch at their very end (`total`), so both
/// ends are square; closed columns keep their even count.
fn straight_positions(pos: &[f64], closed: bool) -> Vec<f64> {
    let mut q: Vec<f64> = pos.iter().step_by(2).copied().collect();
    if !closed && pos.len().is_multiple_of(2) {
        q.extend(pos.last());
    }
    q.iter().flat_map(|&s| [s, s]).collect()
}

/// Lean (wave Z, `SatinParams::lean_deg`): the column re-paired so each pair tilts `o.lean`
/// from square, the end on the **left of the sewing direction** (on screen, y down) ahead for
/// a positive lean — like italic writing on a column sewn left to right. Rail A's and rail B's
/// ends move `±w/2 · tan(lean)` of centre-line progress along their own rail, so needle points
/// stay on the rails (the spacing is still measured along the column). Which side is left is
/// taken from the geometry, so swapped or reversed columns lean the same way on screen.
///
/// Clamps: the along-offset is limited so a stitch with pull compensation and one step stays
/// within `max_len` (the machine maximum); open columns ramp from square at each end over a
/// distance of twice the offset (square ends, no point outside the column); each rail's
/// positions are kept in order, so stitches never cross.
fn leaned_column(col: &Column, o: &SatinOpts, max_len: f64) -> Column {
    let n = col.len();
    let tan = o.lean.k_tan();
    if n < 2 || !tan.is_finite() || tan == 0.0 {
        return col.clone();
    }
    let cum = centre_cumulative(col, false);
    let total = cum[cum.len() - 1];
    if total.is_nan() || total <= 1e-9 {
        return col.clone();
    }
    let c = col.centre();
    let segs = if col.closed { n } else { n - 1 };
    // Left of direction `d` on screen (y down) is `(d.y, -d.x)`.
    let left: f64 = (0..segs)
        .map(|i| {
            let d = c[(i + 1) % n] - c[i];
            (col.a[i] - col.b[i]).dot(Point::new(d.y, -d.x))
        })
        .sum();
    let sign = if left >= 0.0 { 1.0 } else { -1.0 };
    let mut sa = Vec::with_capacity(n);
    let mut sb = Vec::with_capacity(n);
    for ((a, b), &ci) in col.a.iter().zip(&col.b).zip(&cum).take(n) {
        let w = a.dist(*b);
        let wc = w + 2.0 * (o.pull_abs + o.pull_frac * w).max(0.0);
        let room = ((max_len * max_len - wc * wc).max(0.0).sqrt() - 1.5 * o.spacing).max(0.0);
        let mut t = 0.5 * (w * tan).clamp(-room, room);
        if !col.closed {
            let ramp = 0.5 * ci.min(total - ci).max(0.0);
            t = t.clamp(-ramp, ramp);
        }
        sa.push(ci + sign * t);
        sb.push(ci - sign * t);
    }
    for s in [&mut sa, &mut sb] {
        for i in 1..n {
            s[i] = s[i].max(s[i - 1]);
        }
    }
    let at = |s: f64| if col.closed { s.rem_euclid(total) } else { s.clamp(0.0, total) };
    Column {
        a: sa.iter().map(|&s| pair_at(col, &cum, at(s)).0).collect(),
        b: sb.iter().map(|&s| pair_at(col, &cum, at(s)).1).collect(),
        closed: col.closed,
    }
}

/// S-stitch (wave Z, `SatinTop::SStitch`). Every stitch across the column — ends `ea` on
/// rail A and `eb` on rail B, after compensation and short stitches — is sewn as three
/// stitches through two needle points inside the column: at `1/3 + e` and `2/3 + e` of the
/// way from `ea` to `eb`, shifted `h` **back** and `h` **forward** along the column, with
/// `h = min(|eb − ea| / 6, 1 mm)`. Each crossing is a flattened S; the stitch over and the
/// stitch back trace the same S (in opposite directions), so consecutive S's are translates
/// one step (`o.spacing`) apart and nest into each other: the column stays covered as densely
/// as plain satin, with a textured, hand-sewn look. `e` cycles 0, +0.05, −0.05 so the inner
/// needle points do not perforate one line. Open columns grow `h` from 0 at their ends (no
/// point behind the start or past the end); stitches narrower than [`S_MIN_WIDTH`] (or three
/// minimum stitches) stay plain. `needles` alternate A, B, … (`needles[k]` at progress
/// `pos[k]`; a closed column's last needle repeats the first).
fn s_stitch(needles: &[Point], col: &Column, pos: &[f64], o: &SatinOpts) -> Vec<Point> {
    let n = col.len();
    if needles.len() < 2 || n < 2 {
        return needles.to_vec();
    }
    // Forward = `sign · (B − A).perp()` (the column's sides keep one orientation).
    let c = col.centre();
    let segs = if col.closed { n } else { n - 1 };
    let fwd: f64 = (0..segs).map(|i| (col.b[i] - col.a[i]).perp().dot(c[(i + 1) % n] - c[i])).sum();
    let sign = if fwd >= 0.0 { 1.0 } else { -1.0 };
    let total = pos.last().copied().unwrap_or(0.0);
    let min_w = S_MIN_WIDTH.max(3.0 * o.min_stitch);
    let mut out = Vec::with_capacity(needles.len() * 3);
    out.push(needles[0]);
    for k in 1..needles.len() {
        let (p, q) = (needles[k - 1], needles[k]);
        // Needle `k` is on rail A for even `k`.
        let (ea, eb) = if k % 2 == 1 { (p, q) } else { (q, p) };
        let w = ea.dist(eb);
        let mut h = (S_SHIFT * w).min(S_MAX_SHIFT);
        if !col.closed && k < pos.len() {
            h = h.min(pos[k - 1].min(pos[k])).min(total - pos[k - 1].max(pos[k]));
        }
        if w >= min_w && h > 1e-6 {
            let v = (eb - ea).perp().normalized() * sign;
            let e = S_STAGGER[k % S_STAGGER.len()];
            let x1 = ea.lerp(eb, 1.0 / 3.0 + e) - v * h;
            let x2 = ea.lerp(eb, 2.0 / 3.0 + e) + v * h;
            if k % 2 == 1 {
                out.extend([x1, x2]);
            } else {
                out.extend([x2, x1]);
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
    from_rails(outer, &hole, &rungs, true, false)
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
    from_rails(&rail1, &rail2, &rungs, false, false)
}

/// "Scan satin": stitches along `row_angle`, grouped in monotone cells.
fn scan_columns(poly: &Polygon, spacing: f64, row_angle: f64) -> Vec<Column> {
    let polys = std::slice::from_ref(poly);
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

/// Stitches longer than this multiple of the shape's extent perpendicular to them (at their
/// midpoint) run *along* a stroke instead of across it.
const LENGTHWISE_RATIO: f64 = 2.0;
/// Columns with more than this fraction of lengthwise stitches are rejected.
const LENGTHWISE_MAX_FRACTION: f64 = 0.03;

/// True if too many stitches of the columns run along the shape (e.g. a scan satin over the
/// arm of an "E", or ring-column fans in the legs of an "A").
fn has_lengthwise_stitches(cols: &[Column], idx: &SegmentIndex) -> bool {
    let total: usize = cols.iter().map(|c| c.len()).sum();
    if total == 0 {
        return false;
    }
    let step = (total / 400).max(1);
    let (mut flagged, mut checked) = (0usize, 0usize);
    let mut k = 0usize;
    for c in cols {
        for i in 0..c.len() {
            k += 1;
            if !k.is_multiple_of(step) {
                continue;
            }
            let (a, b) = (c.a[i], c.b[i]);
            let len = a.dist(b);
            if len < 1.0 {
                continue;
            }
            checked += 1;
            // Extent of the shape across the stitch, at a few points along it (the smallest
            // counts: a stitch along an arm may pass a crossing arm at its midpoint).
            let n = (b - a).normalized().perp();
            let reach = 4.0 * len;
            let extent = [0.25, 0.5, 0.75]
                .iter()
                .map(|&t| {
                    let q = a.lerp(b, t);
                    let up = idx.ray_hit(q, n, 1e-9, reach).map_or(reach, |h| h.0);
                    let down = idx.ray_hit(q, -n, 1e-9, reach).map_or(reach, |h| h.0);
                    up + down
                })
                .fold(f64::INFINITY, f64::min);
            if len > LENGTHWISE_RATIO * extent {
                flagged += 1;
            }
        }
    }
    checked > 0 && flagged as f64 > LENGTHWISE_MAX_FRACTION * checked as f64
}

/// Result of the automatic column search for one polygon.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum AutoSatin {
    /// The columns, and whether their ends are ends of the shape (stroke-like skeleton
    /// columns) rather than joins between neighbouring columns.
    Columns(Vec<Column>, bool),
    /// No satin works without lengthwise stitches (branched shapes): fill it instead.
    Fill,
}

/// Columns for one closed polygon: ring column, skeleton column (if `allow_skeleton`), scan
/// satin across the principal axis, scan satin along it — the first that fits without
/// lengthwise stitches — else [`AutoSatin::Fill`].
pub(crate) fn auto_columns(poly: &Polygon, spacing: f64, allow_skeleton: bool) -> AutoSatin {
    let idx = SegmentIndex::from_polygons(std::slice::from_ref(poly));
    let ok = |cols: &[Column]| !cols.is_empty() && !has_lengthwise_stitches(cols, &idx);
    if poly.holes.len() == 1
        && let Some(c) = ring_column(poly)
        && column_fits(&c, poly)
        && ok(std::slice::from_ref(&c))
    {
        return AutoSatin::Columns(vec![c], false);
    }
    if allow_skeleton
        && poly.holes.is_empty()
        && let Some(c) = skeleton_column(poly, spacing)
        && column_fits(&c, poly)
        && ok(std::slice::from_ref(&c))
    {
        return AutoSatin::Columns(vec![c], true);
    }
    let axis = principal_axis(std::slice::from_ref(poly)).map_or(0.0, |a| a.angle);
    for row_angle in [axis + std::f64::consts::FRAC_PI_2, axis] {
        let cols = scan_columns(poly, spacing, row_angle);
        if ok(&cols) {
            return AutoSatin::Columns(cols, false);
        }
    }
    AutoSatin::Fill
}

// ---------------------------------------------------------------------------------------
// Generator
// ---------------------------------------------------------------------------------------

/// Top-stitch options from the parameters, fabric and machine.
///
/// `SatinTop::Zigzag` (wave Z) is an **open zig-zag at `spacing`**: consecutive stitches
/// advance the full `spacing` (needle points on one rail `2 × spacing` apart, twice as open
/// as the satin at the same value, D-33), and automatic spacing is off ([`satin_style`]),
/// so the typed value is the zig-zag's; everything else (compensation, short stitches,
/// split, underlay, lean) works as for the satin.
pub(crate) fn top_opts(p: &SatinParams, env: &Env) -> SatinOpts {
    let fixed = p.angle_deg.is_some_and(f64::is_finite);
    let advance = if p.top == SatinTop::Zigzag { 1.0 } else { 0.5 };
    SatinOpts {
        // D-33: needle points on the same rail are `spacing` apart; consecutive stitches
        // advance half of it.
        spacing: (num(p.spacing, 0.1, 10.0, 0.4) * env.spacing_factor * advance).max(0.05),
        pull_abs: num(p.pull_comp, -2.0, 5.0, 0.2) + env.pull_add,
        pull_frac: num(p.pull_comp_percent, 0.0, 2.0, 0.0) / 2.0,
        short_stitches: p.short_stitches,
        split_len: num(p.split_width, 1.0, 100.0, 7.0).min(env.max_stitch),
        min_stitch: env.min_stitch,
        phase: 0.0,
        // Non-finite angles fall back to automatic.
        angle: p.angle_deg.filter(|a| a.is_finite()).map(|a| a.to_radians()),
        parallel: false,
        // A fixed angle wins over the lean.
        lean: if fixed { 0.0 } else { num(p.lean_deg, -LEAN_MAX_DEG, LEAN_MAX_DEG, 0.0).to_radians() },
        zigzag: p.zigzag,
        top: p.top,
    }
}

/// The parts of a satin object: columns, closed pieces that need a fill (no satin without
/// lengthwise stitches), and lines that could not become columns.
#[derive(Debug, Clone, Default)]
pub(crate) struct SatinParts {
    pub cols: Vec<Column>,
    /// Per column: are its start / end free ends of the shape (push compensation applies)?
    pub ends: Vec<[bool; 2]>,
    pub fills: Vec<Polygon>,
    /// Closed pieces sewn as fixed-angle scan satin.
    pub fixed: Vec<Polygon>,
    pub leftovers: Vec<Line>,
    /// Defaults v5 (`lettering`): closed pieces automatic satin splits into several columns, with
    /// those columns and their free-end flag (lettering may sew them instead).
    pub multi: Vec<(Polygon, Vec<Column>, bool)>,
}

/// More pieces than this skip the (expensive) skeleton search.
const SKELETON_MAX_PIECES: usize = 64;

/// Split a satin object's geometry into parts.
///
/// Open lines are always centre lines of `width`. Closed lines are filled with automatic
/// columns, or — with `centre_line` — sewn as a closed border loop of `width` along the line.
///
/// `corner` styles the corners of centre lines (EF-14); columns are tagged with their free
/// ends (open rails, centre-line ends, stroke-like skeleton columns) for push compensation.
pub(crate) fn columns_of(
    geo: &Geo,
    width: f64,
    spacing: f64,
    centre_line: bool,
    fixed_angle: bool,
    corner: CornerStyle,
    lettering: bool,
) -> kasnak_core::Result<SatinParts> {
    let mut parts = SatinParts::default();
    match geo {
        Geo::Column { a, b, rungs, closed } => match from_rails(a, b, rungs, *closed, centre_line) {
            Some(c) => {
                let free = !c.closed;
                parts.cols.push(c);
                parts.ends.push([free, free]);
            }
            None => parts.leftovers.extend(geo.as_lines()),
        },
        _ => {
            let lines = geo.as_lines();
            if !centre_line {
                let polys = polygons_of(&lines)?;
                let allow_skeleton = polys.len() <= SKELETON_MAX_PIECES;
                if fixed_angle {
                    parts.fixed = polys;
                } else {
                    for poly in polys {
                        match auto_columns(&poly, spacing, allow_skeleton) {
                            AutoSatin::Columns(c, free) if lettering && c.len() > 1 => {
                                parts.multi.push((poly, c, free));
                            }
                            AutoSatin::Columns(c, free) => {
                                parts.ends.extend(c.iter().map(|c| [free && !c.closed; 2]));
                                parts.cols.extend(c);
                            }
                            AutoSatin::Fill => parts.fills.push(poly),
                        }
                    }
                }
            }
            for l in lines.iter().filter(|l| centre_line || !l.closed) {
                let cols = centre_line_columns(&l.points, width, l.closed, corner);
                if cols.is_empty() {
                    parts.leftovers.push(l.clone());
                }
                for (c, e) in cols {
                    parts.cols.push(c);
                    parts.ends.push(e);
                }
            }
        }
    }
    let keep: Vec<bool> = parts.cols.iter().map(|c| c.len() > 0).collect();
    let mut k = keep.iter();
    parts.cols.retain(|_| *k.next().unwrap_or(&false));
    let mut k = keep.iter();
    parts.ends.retain(|_| *k.next().unwrap_or(&false));
    Ok(parts)
}

/// Underlay layers + top satin of one column, starting at its pair 0. `top` is the column
/// already re-sampled for a fixed angle (same orientation as `col`), if any.
pub(crate) fn column_sequence(
    col: &Column,
    layers: &[UnderlayLayer],
    o: &SatinOpts,
    top: Option<&Column>,
    env: &Env,
) -> Vec<Point> {
    column_sequence_fx(col, layers, o, top, env, &SatinFx::plain(env), &SatinStyle::LEGACY)
}

/// [`column_sequence`] with the wave-K2 effects: `fx` for the top stitches, raised-satin
/// padding passes (each a lighter, narrower satin pass) between underlay and top, or rows
/// along the column instead of the top satin.
pub(crate) fn column_sequence_fx(
    col: &Column,
    layers: &[UnderlayLayer],
    o: &SatinOpts,
    top: Option<&Column>,
    env: &Env,
    fx: &SatinFx,
    style: &SatinStyle,
) -> Vec<Point> {
    let mut pts: Vec<Point> = Vec::new();
    let mut c = col.clone();
    let mut reversed = false;
    let push = |v: Vec<Point>, pts: &mut Vec<Point>| {
        let skip = usize::from(pts.last().is_some_and(|l| v.first().is_some_and(|f| f.dist(*l) < 1e-9)));
        pts.extend_from_slice(&v[skip.min(v.len())..]);
    };
    for layer in layers {
        let layer = if reversed { &underlay::turned(layer) } else { layer };
        let (lp, flips) = underlay::column_layer(&c, layer, o.angle, env);
        push(lp, &mut pts);
        if flips && !c.closed {
            c = c.reversed();
            reversed = !reversed;
        }
    }
    if style.along {
        push(along_rows(&c, o, fx, style.profile.as_ref(), env), &mut pts);
        return pts;
    }
    for j in 0..style.padding {
        let remaining = f64::from(style.padding - j);
        let po = SatinOpts {
            spacing: o.spacing * RAISED_SPACING,
            pull_abs: 0.0,
            pull_frac: 0.0,
            top: SatinTop::Plain,
            ..*o
        };
        let pass = match top {
            Some(t) => {
                let t = if reversed { t.reversed() } else { t.clone() };
                let d = (RAISED_INSET * remaining).min(RAISED_MAX_INSET * t.median_width());
                satin_stitches_fx(
                    &t.inset(d),
                    &SatinOpts { angle: None, parallel: true, ..po },
                    &SatinFx::plain(env),
                )
            }
            None => {
                let d = (RAISED_INSET * remaining).min(RAISED_MAX_INSET * c.median_width());
                satin_stitches_fx(&c.inset(d), &po, &SatinFx::plain(env))
            }
        };
        push(pass, &mut pts);
        if !c.closed {
            c = c.reversed();
            reversed = !reversed;
        }
    }
    let stitches = match top {
        Some(t) => {
            let t = if reversed { t.reversed() } else { t.clone() };
            satin_stitches_fx(&t, &SatinOpts { angle: None, parallel: true, ..*o }, fx)
        }
        None if o.lean != 0.0 => satin_stitches_fx(&leaned_column(&c, o, env.max_stitch), o, fx),
        None => satin_stitches_fx(&c, o, fx),
    };
    push(stitches, &mut pts);
    pts
}

/// Does the sequence of `layers` + `top` passes end at the far end of an open column?
fn ends_far(layers: &[UnderlayLayer], top: usize) -> bool {
    let passes = layers.iter().filter(|l| underlay::is_pass(l.kind)).count() + top;
    passes % 2 == 1
}

/// Sew several columns: greedy nearest order (spatially indexed, one-step lookahead), best
/// orientation, underlay first. `style` adds the wave-K2 effects (gradient density per
/// column, rough edges and per-side pull compensation tied to the object's sides, raised
/// passes, rows along the column).
pub(crate) fn sequence_columns(
    cols: &[Column],
    layers_for: &dyn Fn(&Column) -> Vec<UnderlayLayer>,
    o: &SatinOpts,
    style: &SatinStyle,
    entry: Option<Point>,
    exit: Option<Point>,
    env: &Env,
) -> Plan {
    sequence_columns_traced(cols, layers_for, o, style, entry, exit, env, &mut Vec::new())
}

/// How [`sequence_columns`] sewed one column: `(index, reversed, closed column started at pair,
/// sides swapped)`, in sewing order ("break into columns", MA-16).
pub(crate) type SewnColumn = (usize, bool, Option<usize>, bool);

/// [`sequence_columns`] that also reports how each column was sewn.
#[allow(clippy::too_many_arguments)]
pub(crate) fn sequence_columns_traced(
    cols: &[Column],
    layers_for: &dyn Fn(&Column) -> Vec<UnderlayLayer>,
    o: &SatinOpts,
    style: &SatinStyle,
    entry: Option<Point>,
    exit: Option<Point>,
    env: &Env,
    trace: &mut Vec<SewnColumn>,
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
    // Representative points: both ends of open columns, centre samples of closed loops.
    let reps: Vec<Vec<Point>> = cols
        .iter()
        .map(|c| {
            if c.closed {
                let ctr = c.centre();
                let step = (ctr.len() / 16).max(1);
                ctr.iter().step_by(step).copied().collect()
            } else {
                vec![c.start_mid(), c.end_mid()]
            }
        })
        .collect();
    let mut grid: PointGrid<usize> =
        PointGrid::new(reps.iter().enumerate().flat_map(|(i, r)| r.iter().map(move |p| (*p, i))).collect());
    let mut used = vec![false; n];
    let mut remaining = n;
    let mut cur = entry;
    for _ in 0..n {
        let last_step = remaining == 1;
        // Candidate columns: the nearest few (in drawing order when there is no position yet).
        let cands: Vec<usize> = match cur {
            None => (0..n).filter(|&i| !used[i] && (Some(i) != reserved || last_step)).take(1).collect(),
            Some(p) => {
                let mut v: Vec<usize> = Vec::new();
                for (_, _, i) in grid.nearest_k(p, 32, |i| !used[i] && (Some(i) != reserved || last_step)) {
                    if !v.contains(&i) {
                        v.push(i);
                    }
                    if v.len() == 8 {
                        break;
                    }
                }
                v
            }
        };
        let mut best: Option<(f64, usize, bool)> = None; // (cost, column, reversed)
        for i in cands {
            let c = &cols[i];
            let far = ends_far(&layers[i], top_passes(c, o, style));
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
                    let only_reserved = remaining == 2 && reserved.is_some_and(|r| r != i && !used[r]);
                    let next = grid
                        .nearest_k(end, 1, |j| j != i && !used[j] && (Some(j) != reserved || only_reserved))
                        .first()
                        .map_or(0.0, |x| x.0);
                    cost += 0.7 * next;
                }
                if best.is_none_or(|b| cost < b.0) {
                    best = Some((cost, i, rev));
                }
            }
        }
        let Some((_, i, rev)) = best else { break };
        used[i] = true;
        remaining -= 1;
        for p in &reps[i] {
            grid.remove(*p, i);
        }
        let mut col = if rev { cols[i].reversed() } else { cols[i].clone() };
        let turned: Vec<UnderlayLayer> =
            if rev { layers[i].iter().map(underlay::turned).collect() } else { Vec::new() };
        let under = if rev { &turned } else { &layers[i] };
        let mut rot = None;
        if col.closed
            && let Some(p) = cur.or(if last_step { exit } else { None })
        {
            let k = col.nearest_pair(p);
            col = col.rotated(k);
            rot = Some(k);
        }
        // Start on the side nearest the current position (and end near a pinned exit).
        let (swapped, seq) = {
            // Gradient density follows the column as drawn (not the sewing direction).
            let cprof = if style.along {
                None
            } else {
                style.profile.as_ref().map(|p| ColumnProfile::new(&cols[i], p))
            };
            let dens = |q: Point| cprof.as_ref().map_or(1.0, |cp| cp.factor(q));
            let fx = SatinFx {
                auto_spacing: style.auto_spacing && !style.along,
                pull_sides: style.pull_sides,
                rough: style.rough,
                density: if cprof.is_some() { Some(&dens) } else { None },
                swapped: false,
                v2: env.v2(),
            };
            // A fixed angle re-samples the column once for both sides.
            let top = o.angle.map(|a| fixed_angle_column(&col, a));
            let s1 = column_sequence_fx(&col, under, o, top.as_ref(), env, &fx, style);
            let s2 = column_sequence_fx(
                &col.swapped(),
                under,
                o,
                top.map(|t| t.swapped()).as_ref(),
                env,
                &fx.flipped(),
                style,
            );
            let score = |s: &Vec<Point>| -> f64 {
                let (Some(f), Some(l)) = (s.first(), s.last()) else { return f64::INFINITY };
                cur.map_or(0.0, |p| p.dist(*f))
                    + if last_step { exit.map_or(0.0, |x| x.dist(*l)) } else { 0.0 }
            };
            if score(&s2) + 1e-9 < score(&s1) { (true, s2) } else { (false, s1) }
        };
        if seq.is_empty() {
            continue;
        }
        trace.push((i, rev, rot, swapped));
        let link = match plan.end() {
            None => Link::Jump,
            // Legs of capped / overlapped corners: the join lies under the next leg.
            Some(e) if e.dist(seq[0]) <= style.join => Link::Stitch,
            e => gap_link(e, seq[0]),
        };
        cur = seq.last().copied();
        plan.push(link, seq);
    }
    plan
}

/// Fixed-angle "scan satin" over polygons: stitch lines along `angle`, `o.spacing` apart
/// (rows at `(k + phase) · spacing`), zig-zagging from boundary to boundary; holes and
/// concavities split the area into cells routed like a tatami fill (`hidden` = underlay).
///
/// `style` (top stitches only) adds the wave-K2 effects: with a varying spacing (auto
/// spacing, gradient density) the rows are scanned twice as fine and the stitches are
/// sampled from them; the gradient runs across the rows (first row = 0, last = 1); side A
/// is the left end of the rows (looking along `angle`).
#[allow(clippy::too_many_arguments)]
fn fixed_scan(
    polys: &[Polygon],
    angle: f64,
    o: &SatinOpts,
    hidden: bool,
    phase: f64,
    entry: Option<Point>,
    exit: Option<Point>,
    env: &Env,
    style: Option<&SatinStyle>,
) -> Plan {
    let frame = Frame::new(angle);
    let local = kasnak_geom::polygon::rotate_polygons(polys, -angle);
    let weighted = style.is_some_and(|s| s.auto_spacing || s.profile.is_some());
    let row_step = if weighted { o.spacing.max(0.05) / 2.0 } else { o.spacing.max(0.05) };
    let rows = scan_rows(&local, row_step, phase);
    let cells = crate::fill::build_cells(&rows, 0.0, 0.0);
    if cells.is_empty() {
        return Plan::new();
    }
    let (y0, y1) = (rows.first().map_or(0.0, |r| r.y), rows.last().map_or(0.0, |r| r.y));
    let dens = |q: Point| -> f64 {
        match style.and_then(|s| s.profile.as_ref()) {
            Some(p) if y1 > y0 => p.at((q.y - y0) / (y1 - y0)),
            Some(p) => p.at(0.0),
            None => 1.0,
        }
    };
    let fx = match style {
        Some(st) => SatinFx {
            auto_spacing: st.auto_spacing,
            pull_sides: st.pull_sides,
            rough: st.rough,
            density: if st.profile.is_some() { Some(&dens) } else { None },
            swapped: false,
            v2: env.v2(),
        },
        None => SatinFx::plain(env),
    };
    let lo = SatinOpts { angle: None, parallel: true, short_stitches: false, ..*o };
    let variants: Vec<crate::fill::Variants> = cells
        .iter()
        .map(|cell| {
            crate::fill::ORIENTS.map(|(rev, left)| {
                let mut a: Vec<Point> = cell.spans.iter().map(|s| Point::new(s.x0, s.y)).collect();
                let mut b: Vec<Point> = cell.spans.iter().map(|s| Point::new(s.x1, s.y)).collect();
                if rev {
                    a.reverse();
                    b.reverse();
                }
                if !left {
                    std::mem::swap(&mut a, &mut b);
                }
                let fx = if left { fx } else { fx.flipped() };
                satin_stitches_fx(&Column { a, b, closed: false }, &lo, &fx)
            })
        })
        .collect();
    let pull_max = style.and_then(|s| s.pull_sides).map_or(o.pull_abs, |p| p[0].max(p[1]));
    let rs = crate::fill::RouteSpec {
        spacing: row_step,
        travel_inset: 0.4,
        travel_len: env.travel_len(),
        hidden,
        outside_tol: pull_max.max(o.pull_abs).max(0.0) + 0.15,
        v5: env.version >= 5,
        // Hidden passes lie under the top, whose stitches run along the rows (local x).
        cover: (hidden && env.version >= crate::fill::CROSS_ROWS_VERSION).then_some(0.0),
        seams: false,
    };
    let entry_l = entry.map(|p| frame.to_local(p));
    let exit_l = exit.map(|p| frame.to_local(p));
    crate::fill::route_cells(&local, &cells, &variants, &rs, entry_l, exit_l).map(|p| frame.to_world(p))
}

/// Fixed-angle satin for closed shapes (`angle_deg` set, `centre_line` off): underlay, then
/// the fixed scan. Underlay runs go around the inset outline; zig-zag layers are sparse fixed
/// scans at the same angle.
#[allow(clippy::too_many_arguments)]
fn fixed_area(
    polys: &[Polygon],
    angle: f64,
    o: &SatinOpts,
    u: &Underlay,
    entry: Option<Point>,
    exit: Option<Point>,
    env: &Env,
    style: &SatinStyle,
    warp: Option<&Warp>,
) -> Plan {
    let legacy = *style == SatinStyle::LEGACY;
    let st = (!legacy).then_some(style);
    // Top (and raised passes): fixed scan along `angle`, or along the rows of the angle-line
    // field (scanned in its straightened coordinates and mapped back).
    let scan =
        |shape: &[Polygon], o: &SatinOpts, hidden: bool, e: Option<Point>, x: Option<Point>, st| match warp {
            Some(w) => {
                let to_uv = |q: Point| w.to_uv(q);
                let o = SatinOpts { spacing: o.spacing * w.row_scale, ..*o };
                let plan = fixed_scan(
                    &w.map_polys(shape),
                    0.0,
                    &o,
                    hidden,
                    0.5,
                    e.map(to_uv),
                    x.map(to_uv),
                    env,
                    st,
                );
                w.map_plan(plan, 0.25)
            }
            None => fixed_scan(shape, angle, o, hidden, 0.5, e, x, env, st),
        };
    let top = scan(polys, o, false, entry, exit, st);
    let top = if top.is_empty() { crate::fill::outline_run(polys, 2.5, entry, exit) } else { top };
    // Typical stitch length of the area decides the automatic underlay (as a column width).
    let local = kasnak_geom::polygon::rotate_polygons(polys, -angle);
    let mut lens: Vec<f64> =
        scan_rows(&local, 1.0, 0.5).iter().flat_map(|r| r.spans.iter().map(|s| s.1 - s.0)).collect();
    lens.sort_by(f64::total_cmp);
    let width = lens.get(lens.len() / 2).copied().unwrap_or(0.0);
    let layers = underlay::resolve(u, || underlay::auto_column(width, env.strength, env.v2()));
    let mut plans: Vec<Plan> = Vec::new();
    let mut next_start = top.start();
    // Hidden joins cross the top stitches (straight ones only, not along angle lines).
    let rows = (warp.is_none() && env.version >= crate::fill::CROSS_ROWS_VERSION).then_some(angle);
    // Raised satin: lighter, inset fixed scans between underlay and top (hidden travel).
    for j in (0..style.padding).rev() {
        let remaining = f64::from(style.padding - j);
        let d = (RAISED_INSET * remaining).min(RAISED_MAX_INSET * width);
        let shape = kasnak_geom::offset_valid(polys, -d, kasnak_geom::JoinStyle::Bevel);
        let po = SatinOpts {
            spacing: o.spacing * RAISED_SPACING,
            pull_abs: 0.0,
            pull_frac: 0.0,
            top: SatinTop::Plain,
            ..*o
        };
        let p = scan(&shape, &po, true, None, next_start, None);
        if !p.is_empty() {
            next_start = p.start();
            plans.push(p);
        }
    }
    for (i, layer) in layers.iter().enumerate().rev() {
        let l = underlay::sanitize(layer, env);
        let shape = if l.inset.abs() > 1e-9 {
            kasnak_geom::offset_valid(polys, -l.inset, kasnak_geom::JoinStyle::Bevel)
        } else {
            polys.to_vec()
        };
        if shape.is_empty() {
            continue;
        }
        let e = if i == 0 { entry } else { None };
        let zig = SatinOpts::zigzag(l.spacing, env);
        let p = match l.kind {
            UnderlayKind::CenterRun | UnderlayKind::EdgeRun => {
                crate::fill::outline_run(&shape, l.stitch_length, e, next_start)
            }
            UnderlayKind::ZigZag | UnderlayKind::Tatami => {
                fixed_scan(&shape, angle, &zig, true, 0.5, e, next_start, env, None)
            }
            UnderlayKind::DoubleZigZag => {
                let second = fixed_scan(&shape, angle, &zig, true, 0.0, None, next_start, env, None);
                let mut first = fixed_scan(&shape, angle, &zig, true, 0.5, e, second.start(), env, None);
                crate::fill::append_under_rows(&mut first, second, &shape, env.travel_len(), rows);
                first
            }
        };
        if !p.is_empty() {
            next_start = p.start();
            plans.push(p);
        }
    }
    plans.reverse();
    let mut plan = Plan::new();
    for p in plans {
        if plan.is_empty() {
            plan = p;
        } else {
            crate::fill::append_under_rows(&mut plan, p, polys, env.travel_len(), rows);
        }
    }
    if plan.is_empty() {
        return top;
    }
    crate::fill::append_under_rows(&mut plan, top, polys, env.travel_len(), rows);
    plan
}

/// The wave-K2 settings of a satin object (D-45), resolved and clamped.
pub(crate) fn satin_style(p: &SatinParams, env: &Env, seed: u64) -> SatinStyle {
    let side = |v: f64| num(v, -2.0, 5.0, 0.2) + env.pull_add;
    SatinStyle {
        // Wave Z: the open zig-zag sews at the typed spacing.
        auto_spacing: p.auto_spacing && p.top != SatinTop::Zigzag,
        pull_sides: p.pull_comp_sides.map(|s| [side(s[0]), side(s[1])]),
        rough: Rough::new(p.rough_edge.as_ref(), seed),
        profile: Profile::new(p.density_profile.as_ref()),
        padding: p.layers.clamp(1, crate::common::MAX_LAYERS) - 1,
        along: p.along,
        join: match p.corner {
            CornerStyle::Cap | CornerStyle::Overlap => 1.6 * num(p.width, 0.1, 50.0, 3.0),
            _ => 0.0,
        },
    }
}

/// Push compensation (EF-08) of one column in mm per free end: `Some(v)` as given (0 = off),
/// `None` = automatic from the column width and the fabric ([`crate::common::auto_push`]).
fn push_of(p: &SatinParams, col: &Column, env: &Env) -> f64 {
    match p.push_comp {
        Some(v) => num(v, 0.0, 5.0, 0.0),
        None => crate::common::auto_push(col.median_width(), env),
    }
}

/// Push compensation (EF-08) on the free ends of the columns.
pub(crate) fn push_free_ends(parts: &mut SatinParts, p: &SatinParams, env: &Env) {
    for (c, ends) in parts.cols.iter_mut().zip(&parts.ends) {
        if ends[0] || ends[1] {
            let d = push_of(p, c, env);
            if d > 0.0 {
                *c = trim_column(c, if ends[0] { d } else { 0.0 }, if ends[1] { d } else { 0.0 });
            }
        }
    }
}

/// Most lanes of a multicolour satin (OS-15); more are ignored.
pub(crate) const MAX_LANES: usize = 4;

/// The part of a column between the fractions `f0` and `f1` of its width (0 = side A).
pub(crate) fn lane_column(c: &Column, f0: f64, f1: f64) -> Column {
    // The outer lanes keep the rails exactly (a lerp to 1 can round).
    let side = |f: f64| match f {
        f if f <= 0.0 => c.a.clone(),
        f if f >= 1.0 => c.b.clone(),
        _ => c.a.iter().zip(&c.b).map(|(a, b)| a.lerp(*b, f)).collect(),
    };
    Column { a: side(f0), b: side(f1), closed: c.closed }
}

/// Multicolour satin (OS-15): the satin split across its width into `p.lanes` (at least 2),
/// one plan per lane `(palette slot, plan)`, lanes in order from side A. The underlay of every
/// whole column comes first, in the first lane's plan; each lane is satin between rails
/// interpolated across the column, with the object's top settings. Closed shapes become
/// automatic columns (no angle lines, no v5 lettering split); pieces that cannot be satin are
/// sewn in the first lane.
pub(crate) fn lanes(
    geo: &Geo,
    p: &SatinParams,
    u: &Underlay,
    entry: Option<Point>,
    exit: Option<Point>,
    env: &Env,
    ofx: &crate::common::ObjFx,
) -> kasnak_core::Result<Vec<(usize, Plan)>> {
    let lanes = &p.lanes[..p.lanes.len().min(MAX_LANES)];
    let shares: Vec<f64> = lanes.iter().map(|l| num(l.fraction, 0.0, 1e6, 0.0)).collect();
    let total: f64 = shares.iter().sum();
    // Lane boundaries across the column: 0 = side A, 1 = side B (equal lanes if no share is set).
    let mut cuts = vec![0.0];
    for (k, s) in shares.iter().enumerate() {
        let f = if total > 0.0 { cuts[k] + s / total } else { (k + 1) as f64 / lanes.len() as f64 };
        cuts.push(f.min(1.0));
    }
    // The last lane ends exactly on side B (no rounding gap).
    cuts[lanes.len()] = 1.0;
    let mut o = top_opts(p, env);
    if p.keep_long {
        o.split_len = num(p.split_width, 1.0, 100.0, 7.0);
    }
    let style = satin_style(p, env, ofx.seed);
    if style.along {
        o.angle = None;
    }
    let width = num(p.width, 0.1, 50.0, 3.0);
    let mut parts = columns_of(geo, width, o.spacing, p.centre_line, false, p.corner, false)?;
    push_free_ends(&mut parts, p, env);
    // Underlay of the whole columns, each started at its end nearest the current position.
    let mut under = Plan::new();
    for c in &parts.cols {
        let layers = underlay::resolve(u, || underlay::auto_column(c.median_width(), env.strength, env.v2()));
        let at = under.end().or(entry);
        let mut c = match at {
            Some(q) if !c.closed && c.end_mid().dist(q) < c.start_mid().dist(q) => c.reversed(),
            _ => c.clone(),
        };
        let mut pts: Vec<Point> = Vec::new();
        for layer in &layers {
            let (lp, flips) = underlay::column_layer(&c, layer, o.angle, env);
            pts.extend(lp);
            if flips && !c.closed {
                c = c.reversed();
            }
        }
        if let Some(&first) = pts.first() {
            under.push(gap_link(under.end(), first), pts);
        }
    }
    // The underlay ends inside a column; its own lane stitches cover the step to the top.
    let reach = parts.cols.iter().map(Column::median_width).fold(0.0, f64::max) + 1.0;
    let mut blocks: Vec<(usize, Plan)> = Vec::with_capacity(lanes.len());
    let mut at = under.end().or(entry);
    for (k, lane) in lanes.iter().enumerate() {
        let cols: Vec<Column> = parts.cols.iter().map(|c| lane_column(c, cuts[k], cuts[k + 1])).collect();
        let last = k + 1 == lanes.len();
        let top =
            sequence_columns(&cols, &|_| Vec::new(), &o, &style, at, if last { exit } else { None }, env);
        let plan = if k == 0 && !under.is_empty() {
            let mut first = std::mem::take(&mut under);
            let link = match (first.end(), top.start()) {
                (Some(a), Some(b)) if a.dist(b) <= reach => Link::Stitch,
                _ => Link::Jump,
            };
            first.append(top, link);
            first
        } else {
            top
        };
        at = plan.end().or(at);
        blocks.push((lane.thread, plan));
    }
    if let Some((_, first)) = blocks.first_mut() {
        if !parts.fills.is_empty() {
            let fill = fill_fallback(&parts.fills, &o, style.pull_sides, u, first.end().or(entry), None, env);
            let link = fill.start().map_or(Link::Jump, |b| gap_link(first.end(), b));
            first.append(fill, link);
        }
        if !parts.leftovers.is_empty() {
            let run = crate::run::run_lines(&parts.leftovers, env.stitch_len(2.5, 2.5), 1, first.end(), None);
            first.append(run, Link::Jump);
        }
    }
    Ok(blocks)
}

/// Satin generator entry point.
pub(crate) fn generate(
    geo: &Geo,
    p: &SatinParams,
    u: &Underlay,
    entry: Option<Point>,
    exit: Option<Point>,
    env: &Env,
    ofx: &crate::common::ObjFx,
) -> kasnak_core::Result<Plan> {
    let mut o = top_opts(p, env);
    if p.keep_long {
        // EF-13: only the split width splits satin; the machine splits longer stitches.
        o.split_len = num(p.split_width, 1.0, 100.0, 7.0);
    }
    let style = satin_style(p, env, ofx.seed);
    if style.along {
        // Rows along the column follow the rails: no stitch angle.
        o.angle = None;
    }
    // IN-09: user angle lines steer closed shapes (not centre lines or rails): one line is a
    // fixed angle; with two or more the stitches follow their blended direction field.
    let lines: &[[Point; 2]] = if p.centre_line || style.along { &[] } else { &ofx.angle_lines };
    let area_angle = match lines.len() {
        0 => o.angle,
        1 => Some(crate::common::line_angle(&lines[0])),
        _ => Some(crate::common::mean_line_angle(lines)),
    };
    let width = num(p.width, 0.1, 50.0, 3.0);
    let v5 = env.version >= 5;
    let mut parts = columns_of(geo, width, o.spacing, p.centre_line, area_angle.is_some(), p.corner, v5)?;
    // Defaults v5 (wave Z, D-66): closed areas automatic satin cannot follow in one column
    // (branched letters, imported glyph outlines) sew like outline-font lettering.
    let mut lettered: Vec<Plan> = Vec::new();
    if v5 {
        let mut lettering = |poly: &Polygon| match lettering_plan(poly, p, u, env, ofx) {
            Some(pl) if !pl.is_empty() => {
                lettered.push(pl);
                true
            }
            _ => false,
        };
        for (poly, cols, free) in std::mem::take(&mut parts.multi) {
            if !lettering(&poly) {
                for c in cols.into_iter().filter(|c| c.len() > 0) {
                    parts.ends.push([free && !c.closed; 2]);
                    parts.cols.push(c);
                }
            }
        }
        parts.fills.retain(|poly| !lettering(poly));
    }
    push_free_ends(&mut parts, p, env);
    let strength = env.strength;
    let layers_for = |c: &Column| -> Vec<UnderlayLayer> {
        underlay::resolve(u, || underlay::auto_column(c.median_width(), strength, env.v2()))
    };
    let mut plan = sequence_columns(&parts.cols, &layers_for, &o, &style, entry, exit, env);
    if let Some(angle) = area_angle
        && !parts.fixed.is_empty()
    {
        let warp = if lines.len() >= 2 { Warp::new(&parts.fixed, lines) } else { None };
        let area =
            fixed_area(&parts.fixed, angle, &o, u, plan.end().or(entry), exit, env, &style, warp.as_ref());
        let link = match (plan.end(), area.start()) {
            (Some(a), Some(b)) => crate::common::gap_link(Some(a), b),
            _ => Link::Jump,
        };
        plan.append(area, link);
    }
    // Lettered areas, nearest first.
    while !lettered.is_empty() {
        let at = plan.end().or(entry);
        let i = (0..lettered.len())
            .min_by(|&i, &j| {
                let d = |k: usize| at.zip(lettered[k].start()).map_or(0.0, |(a, b)| a.dist(b));
                d(i).total_cmp(&d(j))
            })
            .unwrap_or(0);
        let next = lettered.swap_remove(i);
        let link = next.start().map_or(Link::Jump, |b| crate::common::gap_link(plan.end(), b));
        plan.append(next, link);
    }
    if !parts.fills.is_empty() {
        let fill = fill_fallback(&parts.fills, &o, style.pull_sides, u, plan.end().or(entry), exit, env);
        let link = match (plan.end(), fill.start()) {
            (Some(a), Some(b)) => crate::common::gap_link(Some(a), b),
            _ => Link::Jump,
        };
        plan.append(fill, link);
    }
    if !parts.leftovers.is_empty() {
        // Single points or degenerate rails: sew them as a run so nothing is lost.
        let run =
            crate::run::run_lines(&parts.leftovers, env.stitch_len(2.5, 2.5), 1, plan.end().or(entry), None);
        plan.append(run, Link::Jump);
    }
    Ok(plan)
}

/// Longest direct stitch between two parts of a lettered area (mm), if it stays inside the area…
const LETTERING_JOIN_MM: f64 = 3.0;
/// …or within this distance of its outline (mm).
const LETTERING_JOIN_TOL: f64 = 0.5;

/// Defaults v5 (wave Z, D-66): one closed area that automatic satin cannot follow, sewn the way
/// outline-font lettering sews a glyph ([`crate::lettering::lettering_columns`], LT-24): satin columns
/// along its skeleton joined inside the area, in the lettering's order, with hidden travel
/// runs between them. Columns use the object's satin settings; the route's lettering
/// underlay replaces automatic underlay (explicit underlay is kept). `None` if the area does
/// not decompose (the caller keeps the old tatami fallback).
pub(crate) fn lettering_plan(
    poly: &Polygon,
    p: &SatinParams,
    u: &Underlay,
    env: &Env,
    ofx: &crate::common::ObjFx,
) -> Option<Plan> {
    use kasnak_core::{Object, StitchKind};
    let parts = crate::lettering::lettering_columns(poly, num(p.pull_comp, -2.0, 5.0, 0.2), u)?;
    // A join stays inside the letter (row ends lie up to the pull compensation outside).
    let inside = |a: Point, b: Point| {
        let n = (a.dist(b) / 0.2).ceil() as usize;
        (1..n).all(|k| {
            let q = a.lerp(b, k as f64 / n as f64);
            poly.contains(q) || poly.boundary_distance(q) <= LETTERING_JOIN_TOL
        })
    };
    let mut plan = Plan::new();
    for part in parts {
        let underlay = match (u, &part.underlay) {
            (Underlay::Auto, Some(lu)) => lu.clone(),
            _ => u.clone(),
        };
        let geo = crate::shape::prepare(&Object::new(part.shape(), part.stitch.clone(), 0)).ok()?;
        let at = plan.end();
        let sub = match (&geo, &part.stitch) {
            // No entry: the column starts where the route expects (as lettering glyphs do).
            (Geo::Column { .. }, StitchKind::Satin(_)) => {
                generate(&geo, p, &underlay, None, None, env, ofx).ok()?
            }
            (Geo::Lines(lines), StitchKind::Run(r)) => {
                crate::run::generate(lines, r, at, None, env, ofx.seed)
            }
            (Geo::Lines(lines), StitchKind::Fill(_)) => {
                let polys = polygons_of(lines).ok()?;
                let o = top_opts(p, env);
                fill_fallback(&polys, &o, None, &underlay, at, None, env)
            }
            _ => return None,
        };
        let Some(start) = sub.start() else { continue };
        let link = match at {
            Some(a) if a.dist(start) <= LETTERING_JOIN_MM && inside(a, start) => Link::Stitch,
            _ => crate::common::gap_link(at, start),
        };
        plan.append(sub, link);
    }
    Some(plan)
}

/// Tatami fill for closed pieces that cannot be sewn as satin without lengthwise stitches
/// (branched shapes): satin spacing and pull compensation, 45° rows, fill underlay.
fn fill_fallback(
    polys: &[Polygon],
    o: &SatinOpts,
    pull_sides: Option<[f64; 2]>,
    u: &Underlay,
    entry: Option<Point>,
    exit: Option<Point>,
    env: &Env,
) -> Plan {
    let spec = crate::fill::FillSpec {
        angle: 45f64.to_radians(),
        spacing: o.spacing,
        length: env.stitch_len(3.5, 3.5),
        stagger: 4,
        pull_comp: o.pull_abs,
        min_segment: 0.5,
        travel_inset: 0.4,
        min_stitch: env.min_stitch,
        travel_len: env.travel_len(),
        hidden: false,
        v5: env.version >= 5,
        cover: None,
        seams: env.version >= crate::fill::SEAM_VERSION,
    };
    let spec = match pull_sides {
        Some(s) => crate::fill::FillSpec { pull_comp: 0.5 * (s[0] + s[1]), ..spec },
        None => spec,
    };
    let top = crate::fill::tatami(polys, &spec, entry, exit);
    let top = if top.is_empty() { crate::fill::outline_run(polys, 2.5, entry, exit) } else { top };
    let layers = underlay::resolve(u, || underlay::auto_fill(env.strength, polys, env.v2(), false));
    let rows = (env.version >= crate::fill::CROSS_ROWS_VERSION).then_some(spec.angle);
    let ul = underlay::area_layers(polys, &layers, spec.angle, entry, top.start(), env, None, rows);
    if ul.is_empty() {
        return top;
    }
    let mut plan = ul;
    crate::fill::append_under_rows(&mut plan, top, polys, env.travel_len(), rows);
    plan
}

#[cfg(test)]
mod tests {
    use super::*;
    use kasnak_geom::polygons_from_rings;

    fn p(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    #[test]
    fn a_column_without_its_ends() {
        let c = || Column {
            a: vec![p(0.0, 0.0), p(5.0, 0.0), p(10.0, 0.0)],
            b: vec![p(0.0, 2.0), p(5.0, 2.0), p(10.0, 2.0)],
            closed: false,
        };
        let cut = c().without_ends([1.0, 3.0]).unwrap();
        assert_eq!(cut.a, vec![p(1.0, 0.0), p(5.0, 0.0), p(7.0, 0.0)]);
        assert_eq!(cut.b, vec![p(1.0, 2.0), p(5.0, 2.0), p(7.0, 2.0)]);
        assert_eq!(c().without_ends([0.0; 2]).unwrap().a, c().a, "nothing to leave out");
        assert!(c().without_ends([4.0, 4.5]).is_none(), "what is left is shorter than the column is wide");
    }

    fn env() -> Env {
        Env {
            min_stitch: 0.3,
            max_stitch: 7.0,
            trim_threshold: 2.0,
            spacing_factor: 1.0,
            pull_add: 0.0,
            strength: kasnak_core::UnderlayStrength::Standard,
            version: 1,
        }
    }

    fn cols_of(a: AutoSatin) -> Vec<Column> {
        match a {
            AutoSatin::Columns(c, _) => c,
            AutoSatin::Fill => panic!("expected columns"),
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
            angle: None,
            parallel: false,
            lean: 0.0,
            zigzag: SatinZigzag::Auto,
            top: SatinTop::Plain,
        }
    }

    /// A box drawn in one stroke: its end lies against its own start, so the rails' ends pair the wrong way
    /// round and every stitch would fan out from one corner. With `by_rungs` the rungs decide.
    #[test]
    fn a_column_that_comes_back_to_its_start_is_paired_by_its_rungs() {
        let outer = [p(0., 0.), p(0., 10.), p(10., 10.), p(10., 0.2), p(1., 0.2)];
        let inner = [p(2., 0.), p(2., 8.), p(8., 8.), p(8., 2.2), p(1., 2.2)];
        let rungs: Vec<[Point; 2]> = outer.iter().zip(&inner).map(|(&a, &b)| [a, b]).collect();
        let widest = |c: &Column| (0..c.len()).map(|i| c.a[i].dist(c.b[i])).fold(0.0, f64::max);
        let by_ends = from_rails(&outer, &inner, &rungs, false, false).unwrap();
        let by_rungs = from_rails(&outer, &inner, &rungs, false, true).unwrap();
        assert!(widest(&by_rungs) < 3.0, "{}", widest(&by_rungs));
        assert!(widest(&by_ends) > 6.0, "the fault this is for: {}", widest(&by_ends));
        // Rails drawn in opposite directions are still turned.
        let mut turned = inner;
        turned.reverse();
        assert!(widest(&from_rails(&outer, &turned, &rungs, false, true).unwrap()) < 3.0);
        // An 8: both loops of a rail cancel out, so its area says nothing about its direction.
        let line: Vec<Point> = (0..80)
            .map(|i| f64::from(i) * std::f64::consts::TAU / 80.0)
            .map(|t| p(5.0 * (2.0 * t).k_sin(), 11.0 * t.k_sin()))
            .collect();
        let side = |d: f64| -> Vec<Point> {
            (0..80)
                .map(|i| {
                    let t = (line[(i + 1) % 80] - line[(i + 79) % 80]).normalized();
                    line[i] + p(-t.y, t.x) * d
                })
                .collect()
        };
        let (left, right) = (side(1.0), side(-1.0));
        let rungs: Vec<[Point; 2]> = (0..80).step_by(4).map(|i| [left[i], right[i]]).collect();
        let eight = from_rails(&left, &right, &rungs, true, true).unwrap();
        assert!(eight.closed && widest(&eight) < 3.0, "{}", widest(&eight));
    }

    #[test]
    fn rails_zigzag_alternates() {
        let col = from_rails(&[p(0., 0.), p(10., 0.)], &[p(0., 3.), p(10., 3.)], &[], false, false).unwrap();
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
        let col = from_rails(&[p(0., 0.), p(10., 0.)], &[p(10., 3.), p(0., 3.)], &[], false, false).unwrap();
        assert!(col.a[0].dist(p(0., 0.)) < 1e-9 && col.b[0].dist(p(0., 3.)) < 1e-9);
    }

    #[test]
    fn rungs_control_angle() {
        // Rail B is shifted; a rung pairs (5,0) with (8,3).
        let col = from_rails(
            &[p(0., 0.), p(10., 0.)],
            &[p(0., 3.), p(10., 3.)],
            &[[p(5., 0.), p(8., 3.)]],
            false,
            false,
        )
        .unwrap();
        let i = col.a.iter().position(|q| q.dist(p(5.0, 0.0)) < 1e-9).unwrap();
        assert!(col.b[i].dist(p(8.0, 3.0)) < 1e-9);
    }

    #[test]
    fn pull_comp_widens() {
        let col = from_rails(&[p(0., 0.), p(10., 0.)], &[p(0., 3.), p(10., 3.)], &[], false, false).unwrap();
        let o = SatinOpts { pull_abs: 0.2, pull_frac: 0.05, ..opts() };
        let pts = satin_stitches(&col, &o);
        assert!((pts[0].y - (-0.2 - 0.15)).abs() < 1e-9);
        assert!((pts[1].y - (3.35)).abs() < 1e-9);
    }

    #[test]
    fn split_satin_limits_length() {
        let col =
            from_rails(&[p(0., 0.), p(10., 0.)], &[p(0., 10.), p(10., 10.)], &[], false, false).unwrap();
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
            outer.push(p(6.0 * a.k_cos(), 6.0 * a.k_sin()));
            inner.push(p(1.5 * a.k_cos(), 1.5 * a.k_sin()));
        }
        let col = from_rails(&outer, &inner, &[], true, false).unwrap();
        let o = SatinOpts { short_stitches: true, ..opts() };
        let pts = satin_stitches(&col, &o);
        let short =
            pts.iter().filter(|q| (q.length() - 1.5).abs() > 0.2 && (q.length() - 6.0).abs() > 0.2).count();
        assert!(short > 5, "{short}");
    }

    #[test]
    fn auto_columns_bar_ring_and_blob() {
        let bar = polygons_from_rings(&[vec![p(0., 0.), p(30., 0.), p(30., 3.), p(0., 3.)]]);
        let cols = cols_of(auto_columns(&bar[0], 0.4, true));
        assert_eq!(cols.len(), 1);
        // Stitches across the bar: widths ≈ 3.
        let w = cols[0].median_width();
        assert!((w - 3.0).abs() < 0.3, "{w}");

        let mut outer = Vec::new();
        let mut inner = Vec::new();
        for i in 0..120 {
            let a = i as f64 / 120.0 * std::f64::consts::TAU;
            outer.push(p(20.0 * a.k_cos(), 20.0 * a.k_sin()));
            inner.push(p(17.0 * a.k_cos(), 17.0 * a.k_sin()));
        }
        let ring = polygons_from_rings(&[outer, inner]);
        let cols = cols_of(auto_columns(&ring[0], 0.4, true));
        assert_eq!(cols.len(), 1);
        assert!(cols[0].closed);

        let mut circle = Vec::new();
        for i in 0..120 {
            let a = i as f64 / 120.0 * std::f64::consts::TAU;
            circle.push(p(8.0 * a.k_cos(), 8.0 * a.k_sin()));
        }
        let blob = polygons_from_rings(&[circle]);
        let cols = cols_of(auto_columns(&blob[0], 0.4, true));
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
            ring.push(p(15.0 * a.k_cos(), 15.0 * a.k_sin()));
        }
        for i in (0..=60).rev() {
            let a = std::f64::consts::PI * i as f64 / 60.0;
            ring.push(p(12.0 * a.k_cos(), 12.0 * a.k_sin()));
        }
        let polys = polygons_from_rings(&[ring]);
        let cols = cols_of(auto_columns(&polys[0], 0.4, true));
        assert_eq!(cols.len(), 1, "expected a single skeleton column");
        let w = cols[0].median_width();
        assert!((w - 3.0).abs() < 0.4, "{w}");
        let _ = env();
    }
}
