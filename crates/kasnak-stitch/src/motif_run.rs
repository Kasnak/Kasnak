//! Motif run (OS-09, D-60): small motifs repeated along a line, plus the stitch tracer shared
//! by every motif generator.
//!
//! 1. The line is split at corners sharper than [`MOTIF_CORNER_DEG`]; every span gets its
//!    own whole number of motifs, so no motif is bent around a corner. Next to a corner each
//!    span keeps a margin `h · cot(α / 2)` (`h` = how far the motif reaches across the line,
//!    `α` = the corner's inner angle), so motifs of neighbouring spans never cross the corner
//!    bisector and never overlap.
//! 2. On each span `n = ⌊(U + gap) / (size + gap)⌋` motifs are spread evenly (`U` = usable
//!    length): each sits centred in a slot of `U / n`, the rest of the slot is sewn as a plain
//!    run along the line, so closed lines without corners get perfectly even motifs.
//! 3. A motif is bent along the line (points offset along the smoothed normal); where the line
//!    turns so tightly that bending would fold the motif (curve radius below twice its
//!    reach), the motif is placed rigidly on the chord instead.
//! 4. The resulting polyline is traced into needle points ([`trace`]): corners kept, equal
//!    stitches of at most [`MOTIF_STITCH`] mm that stay within [`MOTIF_TOL`] mm of the
//!    drawing and are never shorter than [`MOTIF_MIN_STITCH`] (or the machine minimum).
//! 5. `repeats` 3 = bean along everything; `flip` mirrors the motifs across the line,
//!    `alternate` mirrors every other one.
//!
//! Lines are sewn in order (closed lines start at the corner nearest the needle, open lines
//! are reversed when the entry is nearer their end), joined like plain runs.

use crate::common::{CORNER_DEG, DIRECT_GAP, Env, Plan, gap_link, num};
use crate::motif::Drawing;
use crate::shape::Line;
use kasnak_core::Point;
use kasnak_core::fmath::KMath as _;
use kasnak_geom::ArcPolyline;
use kasnak_geom::polyline::turn_angle;

/// Corners sharper than this (degrees) split a line into spans with their own motifs.
pub(crate) const MOTIF_CORNER_DEG: f64 = 40.0;
/// Longest stitch of motif drawings and the line between them (mm).
pub(crate) const MOTIF_STITCH: f64 = 2.0;
/// Largest distance of a stitch from the drawn curve (mm).
pub(crate) const MOTIF_TOL: f64 = 0.1;
/// Shortest stitch of motif drawings (mm; the machine minimum when that is larger).
pub(crate) const MOTIF_MIN_STITCH: f64 = 0.5;

/// Resolved motif-run parameters.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct RunSpec {
    /// Motif length along the line (mm).
    pub size: f64,
    /// Smallest gap between motifs (mm).
    pub gap: f64,
    pub flip: bool,
    pub alternate: bool,
    /// Normalised repeats (1 = run, 3 = bean).
    pub repeats: usize,
    pub max_len: f64,
    pub min_len: f64,
    pub tol: f64,
}

impl RunSpec {
    pub fn new(p: &kasnak_core::MotifRunParams, env: &Env) -> RunSpec {
        RunSpec {
            size: num(p.size, 1.0, 500.0, 6.0),
            gap: num(p.spacing, 0.0, 500.0, 1.0),
            flip: p.flip,
            alternate: p.alternate,
            repeats: crate::run::normalise_repeats(p.repeats),
            max_len: env.stitch_len(MOTIF_STITCH, MOTIF_STITCH),
            min_len: env.min_stitch.max(MOTIF_MIN_STITCH),
            tol: MOTIF_TOL,
        }
    }
}

/// Generate a motif run along all lines.
pub(crate) fn generate(
    lines: &[Line],
    spec: &RunSpec,
    drawing: &Drawing,
    entry: Option<Point>,
    exit: Option<Point>,
) -> Plan {
    let mut plan = Plan::new();
    let mut cur: Option<Point> = entry;
    let n = lines.len();
    for (i, line) in lines.iter().enumerate() {
        if line.points.len() < 2 {
            continue;
        }
        let start_near = if i == 0 { entry.or(cur) } else { cur };
        let end_near = if i + 1 == n { exit } else { None };
        let closed = line.closed && line.points.len() >= 3;
        let mut seq = if closed {
            let ring = ring_start(&line.points, start_near.or(end_near));
            let dense = motif_polyline(&ring, true, spec, drawing);
            crate::run::bean(&trace(&dense, spec.max_len, spec.min_len, spec.tol), spec.repeats)
        } else {
            let dense = motif_polyline(&line.points, false, spec, drawing);
            let seq = crate::run::bean(&trace(&dense, spec.max_len, spec.min_len, spec.tol), spec.repeats);
            let (first, last) = (seq[0], seq[seq.len() - 1]);
            let reverse = if i == 0 {
                match (start_near, end_near) {
                    (Some(s), _) => s.dist(last) < s.dist(first),
                    (None, Some(e)) => e.dist(first) < e.dist(last),
                    (None, None) => false,
                }
            } else {
                cur.is_some_and(|c| c.dist(last) + 1e-9 < c.dist(first) && c.dist(last) <= DIRECT_GAP)
            };
            let mut seq = seq;
            if reverse {
                seq.reverse();
            }
            seq
        };
        if seq.is_empty() {
            continue;
        }
        let link = if plan.is_empty() { crate::common::Link::Jump } else { gap_link(plan.end(), seq[0]) };
        if link == crate::common::Link::Stitch && plan.end().is_some_and(|e| e.dist(seq[0]) < 1e-9) {
            seq.remove(0);
        }
        cur = seq.last().copied().or(cur);
        plan.push(link, seq);
    }
    plan
}

/// Turn angle (radians) and side (+1 = turning right on screen) at each vertex of a ring.
fn ring_turns(ring: &[Point]) -> Vec<(f64, f64)> {
    let n = ring.len();
    (0..n)
        .map(|i| {
            let (a, b, c) = (ring[(i + n - 1) % n], ring[i], ring[(i + 1) % n]);
            let side = if (b - a).cross(c - b) >= 0.0 { 1.0 } else { -1.0 };
            (turn_angle(a, b, c), side)
        })
        .collect()
}

/// A closed ring rotated to start at its corner nearest `near` (corners keep motifs from
/// straddling the seam), else at the point nearest `near`.
fn ring_start(ring: &[Point], near: Option<Point>) -> Vec<Point> {
    let limit = MOTIF_CORNER_DEG.to_radians();
    let turns = ring_turns(ring);
    let corners: Vec<usize> = (0..ring.len()).filter(|&i| turns[i].0 > limit).collect();
    let target = near.unwrap_or(ring[0]);
    match corners.iter().min_by(|&&a, &&b| ring[a].dist(target).total_cmp(&ring[b].dist(target))) {
        Some(&i) => kasnak_geom::polyline::rotate_ring(ring, i),
        None if near.is_some() => kasnak_geom::polyline::ring_start_near(ring, target),
        None => ring.to_vec(),
    }
}

/// The dense polyline of a motif run along one line (closed lines return to their start):
/// base line between the motifs and the mapped motif drawings.
pub(crate) fn motif_polyline(base: &[Point], closed: bool, spec: &RunSpec, d: &Drawing) -> Vec<Point> {
    let base = kasnak_geom::polyline::sanitize(base, closed, 1e-6);
    if base.len() < 2 {
        return base;
    }
    let mut pts = base.clone();
    if closed {
        pts.push(pts[0]);
    }
    let arc = ArcPolyline::new(&pts, false);
    let total = arc.length();
    let cum = arc.cumulative().to_vec();
    let limit = MOTIF_CORNER_DEG.to_radians();
    // Corners: (arc position, turn angle) — closed rings start at a corner when they have one.
    let n = pts.len();
    let mut corners: Vec<(f64, f64)> = Vec::new();
    for i in 1..n - 1 {
        let th = turn_angle(pts[i - 1], pts[i], pts[i + 1]);
        if th > limit {
            corners.push((cum[i], th));
        }
    }
    let start_turn = if closed { turn_angle(pts[n - 2], pts[0], pts[1]) } else { 0.0 };
    let reach = d.reach() * spec.size;
    let margin = |th: f64| -> f64 {
        if th <= limit {
            return 0.0;
        }
        // Inner angle α = π − θ; keep motifs on their side of the corner bisector.
        let half = ((std::f64::consts::PI - th) / 2.0).max(1e-3);
        reach / half.k_tan()
    };
    let mut breaks: Vec<(f64, f64)> = vec![(0.0, start_turn)];
    breaks.extend(corners.iter().copied());
    breaks.push((total, start_turn));
    // Motif positions (arc position of each motif start).
    let mut starts: Vec<f64> = Vec::new();
    for w in breaks.windows(2) {
        let (a, ta) = w[0];
        let (b, tb) = w[1];
        let (ma, mb) = (margin(ta), margin(tb));
        let u = b - a - ma - mb;
        if u.is_nan() || u < spec.size {
            continue;
        }
        let count = (((u + spec.gap) / (spec.size + spec.gap)).floor() as usize).clamp(1, 1_000_000);
        let slot = u / count as f64;
        for k in 0..count {
            starts.push(a + ma + k as f64 * slot + (slot - spec.size) / 2.0);
        }
    }
    let mut out: Vec<Point> = Vec::with_capacity(pts.len() + starts.len() * 64);
    let mut cursor = 0.0;
    for (k, &s0) in starts.iter().enumerate() {
        let base_part = arc.sub_path(cursor, s0);
        push_all(&mut out, &base_part);
        let mut sign = if spec.flip { -1.0 } else { 1.0 };
        if spec.alternate && k % 2 == 1 {
            sign = -sign;
        }
        map_motif(&arc, &cum, &pts, s0, spec.size, sign, d, &mut out);
        cursor = s0 + spec.size;
    }
    push_all(&mut out, &arc.sub_path(cursor, total));
    if closed && let Some(&f) = out.first() {
        // End exactly where the ring started.
        if out.last().is_some_and(|l| l.dist(f) > 1e-9) {
            out.push(f);
        }
    }
    out
}

fn push_all(out: &mut Vec<Point>, pts: &[Point]) {
    for &p in pts {
        if out.last().is_none_or(|l| l.dist(p) > 1e-9) {
            out.push(p);
        }
    }
}

/// Map one motif onto `[s0, s0 + size]` of the base line: bent along it, or rigid on the
/// chord where the line turns too tightly for the motif's reach.
#[allow(clippy::too_many_arguments)]
fn map_motif(
    arc: &ArcPolyline,
    cum: &[f64],
    pts: &[Point],
    s0: f64,
    size: f64,
    sign: f64,
    d: &Drawing,
    out: &mut Vec<Point>,
) {
    let s1 = s0 + size;
    // Total turning inside the motif's span.
    let i0 = cum.partition_point(|&c| c <= s0);
    let i1 = cum.partition_point(|&c| c < s1);
    let mut turning = 0.0;
    for i in i0.max(1)..i1.min(pts.len() - 1) {
        turning += turn_angle(pts[i - 1], pts[i], pts[i + 1]);
    }
    let reach = d.reach() * size;
    let rigid = turning > 1e-9 && reach > 0.5 * size / turning;
    let h = 0.2 * size;
    let (a, b) = (arc.point_at(s0), arc.point_at(s1));
    let chord = b - a;
    let clen = chord.length();
    let u = if clen > 1e-9 { chord * (1.0 / clen) } else { arc.tangent_at(s0) };
    let nrm_r = Point::new(-u.y, u.x);
    for line in &d.lines {
        for q in line {
            let y = q.y * sign * size;
            let p = if rigid || clen <= 1e-9 {
                a + u * (q.x * clen) + nrm_r * y
            } else {
                let s = s0 + q.x * size;
                let t = arc.smooth_tangent_at(s.clamp(0.0, arc.length()), h);
                let base = if (0.0..=arc.length()).contains(&s) {
                    arc.point_at(s)
                } else {
                    // Slightly outside the line (drawings may extend past 0..1): extrapolate.
                    let e = if s < 0.0 { 0.0 } else { arc.length() };
                    arc.point_at(e) + arc.tangent_at(e) * (s - e)
                };
                base + Point::new(-t.y, t.x) * y
            };
            if out.last().is_none_or(|l| l.dist(p) > 1e-9) {
                out.push(p);
            }
        }
    }
}

/// Needle points along a dense polyline (first and last point kept). Corners sharper than
/// `CORNER_DEG` become needle points (sharpest first, never closer than `min_len` to each
/// other); between them the stitches have equal length — as few as possible such that no
/// stitch is longer than `max_len` or strays more than `tol` from the line, and none shorter
/// than `min_len` unless the stretch itself is shorter.
pub(crate) fn trace(pts: &[Point], max_len: f64, min_len: f64, tol: f64) -> Vec<Point> {
    let mut p: Vec<Point> = Vec::with_capacity(pts.len());
    for &q in pts {
        if q.is_finite() && p.last().is_none_or(|l: &Point| l.dist(q) > 1e-9) {
            p.push(q);
        }
    }
    let n = p.len();
    if n < 2 {
        return p;
    }
    let mut cum = Vec::with_capacity(n);
    cum.push(0.0);
    for i in 1..n {
        cum.push(cum[i - 1] + p[i - 1].dist(p[i]));
    }
    let limit = CORNER_DEG.to_radians();
    let mut cands: Vec<(f64, usize)> =
        (1..n - 1).map(|i| (turn_angle(p[i - 1], p[i], p[i + 1]), i)).filter(|c| c.0 > limit).collect();
    cands.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    let mut breaks: Vec<usize> = vec![0, n - 1];
    for (_, i) in cands {
        let k = breaks.partition_point(|&b| cum[b] < cum[i]);
        let ok_prev = k == 0 || cum[i] - cum[breaks[k - 1]] >= min_len;
        let ok_next = k >= breaks.len() || cum[breaks[k]] - cum[i] >= min_len;
        if ok_prev && ok_next {
            breaks.insert(k, i);
        }
    }
    let at = |lo: usize, hi: usize, s: f64| -> Point {
        let j = (lo + cum[lo..=hi].partition_point(|&c| c <= s)).saturating_sub(1).clamp(lo, hi - 1);
        let seg = cum[j + 1] - cum[j];
        let t = if seg > 0.0 { ((s - cum[j]) / seg).clamp(0.0, 1.0) } else { 0.0 };
        p[j].lerp(p[j + 1], t)
    };
    // Equal stitches over [i0, i1] within the tolerance?
    let fits = |i0: usize, i1: usize, count: usize| -> bool {
        let len = cum[i1] - cum[i0];
        for k in 0..count {
            let (sa, sb) =
                (cum[i0] + len * k as f64 / count as f64, cum[i0] + len * (k + 1) as f64 / count as f64);
            let (a, b) = (at(i0, i1, sa), at(i0, i1, sb));
            let mut j = cum.partition_point(|&c| c <= sa).max(i0);
            while j < i1 && cum[j] < sb {
                if kasnak_geom::polyline::dist_point_segment(p[j], a, b) > tol {
                    return false;
                }
                j += 1;
            }
        }
        true
    };
    let mut out = vec![p[0]];
    // Stretches to sew: equal stitches when they fit; otherwise split at the point farthest from
    // the stretch's chord (straight parts keep long stitches, curves get short ones), and only
    // when no split is possible use more equal stitches.
    let mut stack: Vec<(usize, usize)> = breaks.windows(2).rev().map(|w| (w[0], w[1])).collect();
    while let Some((i0, i1)) = stack.pop() {
        let len = cum[i1] - cum[i0];
        let n_max = ((len / min_len).floor() as usize).clamp(1, 1_000_000);
        let mut count = ((len / max_len).ceil() as usize).clamp(1, n_max);
        if i1 > i0 + 1 && !fits(i0, i1, count) {
            let split = (i0 + 1..i1)
                .filter(|&j| cum[j] - cum[i0] >= min_len && cum[i1] - cum[j] >= min_len)
                .max_by(|&x, &y| {
                    let d = |j: usize| kasnak_geom::polyline::dist_point_segment(p[j], p[i0], p[i1]);
                    d(x).total_cmp(&d(y))
                });
            if let Some(j) = split {
                stack.push((j, i1));
                stack.push((i0, j));
                continue;
            }
            while count < n_max && !fits(i0, i1, count) {
                count += 1;
            }
        }
        for k in 1..count {
            out.push(at(i0, i1, cum[i0] + len * k as f64 / count as f64));
        }
        out.push(p[i1]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    #[test]
    fn trace_keeps_corners_and_limits() {
        let pts = vec![p(0., 0.), p(10., 0.), p(10., 5.)];
        let t = trace(&pts, 2.0, 0.5, 0.1);
        assert!(t.contains(&p(10., 0.)));
        assert_eq!(t[0], p(0., 0.));
        assert_eq!(*t.last().unwrap(), p(10., 5.));
        for w in t.windows(2) {
            let d = w[0].dist(w[1]);
            assert!((0.5 - 1e-9..=2.0 + 1e-9).contains(&d), "{d}");
        }
        // A circle of radius 1 needs short stitches to stay within 0.1 mm.
        let circle: Vec<Point> = (0..=200)
            .map(|i| i as f64 / 200.0 * std::f64::consts::TAU)
            .map(|a| p(a.k_cos(), a.k_sin()))
            .collect();
        let t = trace(&circle, 2.0, 0.5, 0.1);
        for w in t.windows(2) {
            let m = w[0].lerp(w[1], 0.5);
            assert!(1.0 - m.length() <= 0.1 + 1e-6, "{}", 1.0 - m.length());
            assert!(w[0].dist(w[1]) >= 0.5 - 1e-9);
        }
    }
}
