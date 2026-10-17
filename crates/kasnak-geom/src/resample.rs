//! Arc-length resampling that keeps sharp corners as exact points.
//!
//! A polyline is split at its *break points* (sharp corners, the end points of open
//! polylines and vertex 0 of rings). Every span between two break points is divided into
//! `n = max(1, round(span_length / step))` equal parts, so all samples of a span have the
//! same length and the corners are hit exactly.

use crate::polyline::turn_angle;
use kasnak_core::Point;

/// Default corner threshold (degrees of direction change).
pub const DEFAULT_CORNER_ANGLE_DEG: f64 = 30.0;

/// Arc length over which several small direction changes are merged into one corner (mm).
const CORNER_CLUSTER_LEN: f64 = 0.4;

/// Upper bound on generated samples (protects against absurd `step` values).
const MAX_SAMPLES: f64 = 5_000_000.0;

/// Mark the vertices where the path turns by more than `angle_deg`.
///
/// Small direction changes that happen within ~0.4 mm (e.g. a tiny fillet flattened into a
/// few segments) are summed, and the vertex with the largest turn in such a cluster is
/// marked. End points of open polylines are not marked.
pub fn corner_flags(points: &[Point], closed: bool, angle_deg: f64) -> Vec<bool> {
    let n = points.len();
    let mut flags = vec![false; n];
    if n < 3 {
        return flags;
    }
    let thr = angle_deg.to_radians();
    let turn = |i: usize| -> f64 {
        if closed {
            turn_angle(points[(i + n - 1) % n], points[i], points[(i + 1) % n])
        } else if i == 0 || i == n - 1 {
            0.0
        } else {
            turn_angle(points[i - 1], points[i], points[i + 1])
        }
    };
    let turns: Vec<f64> = (0..n).map(turn).collect();
    for i in 0..n {
        if turns[i] > thr {
            flags[i] = true;
        }
    }
    // Cluster pass: sum consecutive turns of the same sign within a short arc length.
    let sign = |i: usize| -> f64 {
        let (a, b, c) = if closed {
            (points[(i + n - 1) % n], points[i], points[(i + 1) % n])
        } else if i == 0 || i == n - 1 {
            return 0.0;
        } else {
            (points[i - 1], points[i], points[i + 1])
        };
        (b - a).cross(c - b).signum()
    };
    let mut i = 0;
    while i < n {
        if turns[i] < 1e-3 || flags[i] {
            i += 1;
            continue;
        }
        let s = sign(i);
        let mut sum = turns[i];
        let mut best = i;
        let mut j = i;
        let mut span = 0.0;
        while j + 1 < n {
            let seg = points[j].dist(points[j + 1]);
            if span + seg > CORNER_CLUSTER_LEN || flags[j + 1] || turns[j + 1] < 1e-3 || sign(j + 1) != s {
                break;
            }
            span += seg;
            j += 1;
            sum += turns[j];
            if turns[j] > turns[best] {
                best = j;
            }
        }
        if sum > thr && j > i {
            flags[best] = true;
        }
        i = j + 1;
    }
    flags
}

/// Resample a polyline every `step` mm along its arc length, keeping corners sharper than
/// `corner_angle_deg` as exact points.
///
/// - Open polylines: the result starts at the first and ends at the last point.
/// - Rings (`closed`): vertex 0 is always kept; the result does **not** repeat the first
///   point at the end (rotate the ring first to choose where sewing starts).
/// - Degenerate input (`step <= 0`, NaN, fewer than 2 points) returns the finite input points.
pub fn resample(points: &[Point], closed: bool, step: f64, corner_angle_deg: f64) -> Vec<Point> {
    let pts: Vec<Point> = points.iter().copied().filter(|p| p.is_finite()).collect();
    let n = pts.len();
    if n < 2 || !step.is_finite() || step <= 0.0 {
        return pts;
    }
    let total = if closed { crate::polyline::ring_length(&pts) } else { crate::polyline::length(&pts) };
    let step = if total / step > MAX_SAMPLES { total / MAX_SAMPLES } else { step };
    let mut flags = corner_flags(&pts, closed, corner_angle_deg);
    flags[0] = true;
    if !closed {
        flags[n - 1] = true;
    }
    // Vertex sequence including the closing vertex for rings.
    let seq: Vec<Point> =
        if closed { pts.iter().copied().chain(std::iter::once(pts[0])).collect() } else { pts };
    let m = seq.len();
    let is_break = |i: usize| -> bool { if closed && i == m - 1 { true } else { flags[i] } };
    let mut out = vec![seq[0]];
    let mut start = 0usize;
    while start < m - 1 {
        let mut end = start + 1;
        while end < m - 1 && !is_break(end) {
            end += 1;
        }
        sample_span(&seq[start..=end], step, &mut out);
        start = end;
    }
    if closed && out.len() > 1 {
        out.pop(); // the closing point equals the first point
    }
    out
}

/// Append samples of one span (excluding its first point, including its last point).
fn sample_span(span: &[Point], step: f64, out: &mut Vec<Point>) {
    let len: f64 = crate::polyline::length(span);
    let last = span[span.len() - 1];
    if len <= 1e-12 {
        if out.last().is_none_or(|q| q.dist(last) > 1e-12) {
            out.push(last);
        }
        return;
    }
    let n = ((len / step).round() as usize).max(1);
    let d = len / n as f64;
    let mut seg = 0usize;
    let mut seg_start = 0.0;
    for k in 1..n {
        let target = d * k as f64;
        while seg + 1 < span.len() - 1 && seg_start + span[seg].dist(span[seg + 1]) < target {
            seg_start += span[seg].dist(span[seg + 1]);
            seg += 1;
        }
        let sl = span[seg].dist(span[seg + 1]);
        let t = if sl > 0.0 { ((target - seg_start) / sl).clamp(0.0, 1.0) } else { 0.0 };
        out.push(span[seg].lerp(span[seg + 1], t));
    }
    out.push(last);
}

/// Insert points so that no segment is longer than `max_len`, keeping every original point.
pub fn densify(points: &[Point], closed: bool, max_len: f64) -> Vec<Point> {
    let n = points.len();
    if n < 2 || !max_len.is_finite() || max_len <= 0.0 {
        return points.to_vec();
    }
    let segs = if closed { n } else { n - 1 };
    let total = if closed { crate::polyline::ring_length(points) } else { crate::polyline::length(points) };
    let max_len = if total / max_len > MAX_SAMPLES { total / MAX_SAMPLES } else { max_len };
    let mut out = Vec::with_capacity(n);
    for i in 0..segs {
        let a = points[i];
        let b = points[(i + 1) % n];
        out.push(a);
        let k = (a.dist(b) / max_len).ceil() as usize;
        for j in 1..k {
            out.push(a.lerp(b, j as f64 / k as f64));
        }
    }
    if !closed {
        out.push(points[n - 1]);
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
    fn keeps_corners_and_equal_spacing() {
        let line = [p(0., 0.), p(10., 0.), p(10., 5.)];
        let r = resample(&line, false, 2.5, 30.0);
        assert!(r.contains(&p(10.0, 0.0)), "{r:?}");
        assert_eq!(r.first(), Some(&p(0.0, 0.0)));
        assert_eq!(r.last(), Some(&p(10.0, 5.0)));
        assert_eq!(r.len(), 1 + 4 + 2);
        for w in r.windows(2) {
            assert!(w[0].dist(w[1]) <= 2.5 + 1e-9);
        }
    }

    #[test]
    fn ring_resample() {
        let sq = [p(0., 0.), p(4., 0.), p(4., 4.), p(0., 4.)];
        let r = resample(&sq, true, 1.0, 30.0);
        assert_eq!(r.len(), 16);
        for c in &sq {
            assert!(r.contains(c));
        }
    }

    #[test]
    fn smooth_curve_has_no_corners() {
        let circle: Vec<Point> = (0..100)
            .map(|i| {
                let a = i as f64 / 100.0 * std::f64::consts::TAU;
                p(10.0 * a.cos(), 10.0 * a.sin())
            })
            .collect();
        assert!(corner_flags(&circle, true, 30.0).iter().all(|f| !f));
        let r = resample(&circle, true, 2.0, 30.0);
        let l = crate::polyline::ring_length(&circle);
        assert_eq!(r.len(), (l / 2.0).round() as usize);
    }

    #[test]
    fn clustered_corner_detected() {
        // 90° corner made of three 30°-ish turns within 0.2 mm.
        let pts = [p(0., 0.), p(5., 0.), p(5.07, 0.03), p(5.1, 0.1), p(5.1, 5.0)];
        let f = corner_flags(&pts, false, 30.0);
        assert!(f.iter().any(|&x| x), "{f:?}");
    }

    #[test]
    fn degenerate_inputs() {
        assert!(resample(&[], false, 1.0, 30.0).is_empty());
        assert_eq!(resample(&[p(1., 1.)], false, 1.0, 30.0).len(), 1);
        assert_eq!(resample(&[p(0., 0.), p(1., 0.)], false, f64::NAN, 30.0).len(), 2);
        let d = densify(&[p(0., 0.), p(1., 0.)], false, 0.25);
        assert_eq!(d.len(), 5);
    }
}
