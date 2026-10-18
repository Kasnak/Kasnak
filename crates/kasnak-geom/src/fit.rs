//! Least-squares fitting of cubic Bézier curves to densely sampled points.
//!
//! The method follows Philip J. Schneider, "An Algorithm for Automatically Fitting Digitized
//! Curves" (Graphics Gems, 1990): chord-length parameters, a least-squares solve for the two
//! handle lengths along fixed end tangents, a few Newton–Raphson re-parameterisation steps,
//! and a split at the worst point (with a shared centre tangent, so the pieces join
//! smoothly) when the error is still too large. Written from the published description.
//!
//! Errors are measured at the samples, so the samples must be dense compared to the
//! tolerance (the shaping code resamples to about one tolerance between points).

use kasnak_core::Point;

/// A cubic Bézier segment: start, first handle, second handle, end.
pub type Cubic = [Point; 4];

/// Re-parameterisation steps tried before a range is split.
const MAX_ITERATIONS: usize = 16;

/// Fit a chain of cubic Béziers through `points`, an open polyline sampled densely along a
/// smooth curve. `t0` is the unit tangent at the first point and `t1` at the last point, both
/// in the direction of travel (zero vectors are replaced by chord directions). Every sample
/// lies within `tolerance` mm of the chain (measured at the fitted parameters); consecutive
/// cubics share their end point and a common tangent there (G1 continuity).
///
/// Returns an empty vector for fewer than two distinct points or a non-positive tolerance.
pub fn fit_cubics(points: &[Point], t0: Point, t1: Point, tolerance: f64) -> Vec<Cubic> {
    fit_impl(points, t0, t1, tolerance, usize::MAX, usize::MAX).unwrap_or_default()
}

/// [`fit_cubics`] that gives up (`None`) when the chain would need more than `max_pieces`
/// cubics, or when the work grows far beyond `O(n log n)` (pathological noise). Callers use
/// it to compare a curve fit with a cheaper alternative, e.g. a polyline of `max_pieces`
/// segments.
pub fn fit_cubics_within(
    points: &[Point],
    t0: Point,
    t1: Point,
    tolerance: f64,
    max_pieces: usize,
) -> Option<Vec<Cubic>> {
    let n = points.len();
    let budget = n.saturating_mul(400).saturating_add(200_000);
    fit_impl(points, t0, t1, tolerance, max_pieces, budget)
}

fn fit_impl(
    points: &[Point],
    t0: Point,
    t1: Point,
    tolerance: f64,
    max_pieces: usize,
    max_work: usize,
) -> Option<Vec<Cubic>> {
    let pts: Vec<Point> = {
        let mut v: Vec<Point> = Vec::with_capacity(points.len());
        for &p in points.iter().filter(|p| p.is_finite()) {
            if v.last().is_none_or(|q| q.dist(p) > 1e-12) {
                v.push(p);
            }
        }
        v
    };
    if pts.len() < 2 || tolerance.is_nan() || tolerance <= 0.0 || !tolerance.is_finite() {
        return Some(Vec::new());
    }
    let n = pts.len();
    let t0 = unit_or(t0, pts[1] - pts[0]);
    let t1 = unit_or(t1, pts[n - 1] - pts[n - 2]);
    let tol_sq = tolerance * tolerance;
    let cum = chord_lengths(&pts);
    let reach = 2.0 * tolerance;
    let mut out = Vec::new();
    let mut work = 0usize;
    // Depth-first over ranges, left before right, so the output is in order.
    let mut stack = vec![(0usize, n - 1, t0, t1)];
    while let Some((a, b, ta, tb)) = stack.pop() {
        work = work.saturating_add((b - a + 1) * (MAX_ITERATIONS + 1));
        if work > max_work {
            return None;
        }
        match fit_range(&pts[a..=b], ta, tb, tol_sq) {
            Ok(c) => {
                out.push(c);
                if out.len() > max_pieces {
                    return None;
                }
            }
            Err(split) => {
                // Every pending range yields at least one piece.
                if out.len() + stack.len() + 2 > max_pieces {
                    return None;
                }
                let s = a + split;
                let tc = centre_tangent(&pts, &cum, s, reach);
                stack.push((s, b, tc, tb));
                stack.push((a, s, ta, tc));
            }
        }
    }
    Some(out)
}

fn unit_or(v: Point, fallback: Point) -> Point {
    let u = v.normalized();
    if u != Point::ZERO && u.is_finite() { u } else { fallback.normalized() }
}

/// Tangent (direction of travel) at interior sample `i`: the chord between the points
/// `reach` before and after it along the polyline (`cum` = cumulative lengths), so noise and
/// pixel steps shorter than the reach do not tilt it.
fn centre_tangent(pts: &[Point], cum: &[f64], i: usize, reach: f64) -> Point {
    let at = |s: f64| -> Point {
        let s = s.clamp(0.0, cum[cum.len() - 1]);
        let k = cum.partition_point(|&c| c < s).clamp(1, cum.len() - 1);
        let seg = cum[k] - cum[k - 1];
        if seg <= 0.0 { pts[k] } else { pts[k - 1].lerp(pts[k], (s - cum[k - 1]) / seg) }
    };
    let t = (at(cum[i] + reach) - at(cum[i] - reach)).normalized();
    if t != Point::ZERO && t.is_finite() {
        return t;
    }
    let prev = pts[i.saturating_sub(1)];
    let next = pts[(i + 1).min(pts.len() - 1)];
    let t = (next - prev).normalized();
    if t != Point::ZERO { t } else { (pts[i] - prev).normalized() }
}

/// Fit one cubic to `pts` (at least two points), or return the index to split at.
fn fit_range(pts: &[Point], t0: Point, t1: Point, tol_sq: f64) -> Result<Cubic, usize> {
    let n = pts.len();
    let (p0, p3) = (pts[0], pts[n - 1]);
    let chord = p0.dist(p3);
    if n == 2 {
        let d = chord / 3.0;
        return Ok([p0, p0 + t0 * d, p3 - t1 * d, p3]);
    }
    let mut u = chord_parameters(pts);
    let mut cubic = handles(pts, &u, t0, t1);
    let (mut err, mut split) = max_error(pts, &cubic, &u);
    if err <= tol_sq {
        return Ok(cubic);
    }
    // Close enough to improve by re-parameterising (Newton steps are cheap; a split adds a node).
    if err <= (tol_sq * 16.0).max(p0.dist_sq(p3) * 0.01) {
        for _ in 0..MAX_ITERATIONS {
            u = reparameterize(pts, &u, &cubic);
            cubic = handles(pts, &u, t0, t1);
            (err, split) = max_error(pts, &cubic, &u);
            if err <= tol_sq {
                return Ok(cubic);
            }
        }
    }
    Err(split.clamp(1, n - 2))
}

/// Cumulative chord lengths (starting at 0).
fn chord_lengths(pts: &[Point]) -> Vec<f64> {
    let mut u = Vec::with_capacity(pts.len());
    let mut acc = 0.0;
    u.push(0.0);
    for w in pts.windows(2) {
        acc += w[0].dist(w[1]);
        u.push(acc);
    }
    u
}

/// Normalised cumulative chord lengths (0 … 1).
fn chord_parameters(pts: &[Point]) -> Vec<f64> {
    let mut u = chord_lengths(pts);
    let total = u[u.len() - 1];
    if total > 0.0 {
        for x in &mut u {
            *x /= total;
        }
    }
    u
}

fn bernstein(t: f64) -> [f64; 4] {
    let s = 1.0 - t;
    [s * s * s, 3.0 * t * s * s, 3.0 * t * t * s, t * t * t]
}

fn eval(c: &Cubic, t: f64) -> Point {
    let b = bernstein(t);
    c[0] * b[0] + c[1] * b[1] + c[2] * b[2] + c[3] * b[3]
}

/// First derivative.
fn eval_d1(c: &Cubic, t: f64) -> Point {
    let s = 1.0 - t;
    (c[1] - c[0]) * (3.0 * s * s) + (c[2] - c[1]) * (6.0 * s * t) + (c[3] - c[2]) * (3.0 * t * t)
}

/// Second derivative.
fn eval_d2(c: &Cubic, t: f64) -> Point {
    (c[2] - c[1] * 2.0 + c[0]) * (6.0 * (1.0 - t)) + (c[3] - c[2] * 2.0 + c[1]) * (6.0 * t)
}

/// Least-squares handle lengths along the fixed tangents (falls back to a third of the
/// chord when the system is degenerate or the lengths are implausible).
fn handles(pts: &[Point], u: &[f64], t0: Point, t1: Point) -> Cubic {
    let n = pts.len();
    let (p0, p3) = (pts[0], pts[n - 1]);
    let (mut c11, mut c12, mut c22, mut x1, mut x2) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for (p, &t) in pts.iter().zip(u) {
        let b = bernstein(t);
        let a1 = t0 * b[1];
        let a2 = t1 * (-b[2]);
        let rest = *p - (p0 * (b[0] + b[1]) + p3 * (b[2] + b[3]));
        c11 += a1.dot(a1);
        c12 += a1.dot(a2);
        c22 += a2.dot(a2);
        x1 += a1.dot(rest);
        x2 += a2.dot(rest);
    }
    let det = c11 * c22 - c12 * c12;
    let chord = p0.dist(p3);
    let (mut l1, mut l2) = if det.abs() > 1e-12 * (c11 * c22).max(1e-300) {
        ((x1 * c22 - c12 * x2) / det, (c11 * x2 - c12 * x1) / det)
    } else {
        (f64::NAN, f64::NAN)
    };
    let eps = 1e-6 * chord.max(1e-9);
    let plausible = |l: f64| l.is_finite() && l > eps && l < 3.0 * chord.max(1e-9);
    if !plausible(l1) || !plausible(l2) {
        l1 = chord / 3.0;
        l2 = chord / 3.0;
    }
    [p0, p0 + t0 * l1, p3 - t1 * l2, p3]
}

/// Largest squared distance between a sample and its curve point, and where.
fn max_error(pts: &[Point], c: &Cubic, u: &[f64]) -> (f64, usize) {
    let mut best = (0.0, pts.len() / 2);
    for (i, (p, &t)) in pts.iter().zip(u).enumerate().skip(1).take(pts.len().saturating_sub(2)) {
        let d = eval(c, t).dist_sq(*p);
        if d > best.0 {
            best = (d, i);
        }
    }
    best
}

/// One Newton–Raphson step towards the closest curve point for every sample.
fn reparameterize(pts: &[Point], u: &[f64], c: &Cubic) -> Vec<f64> {
    pts.iter()
        .zip(u)
        .map(|(p, &t)| {
            let d = eval(c, t) - *p;
            let d1 = eval_d1(c, t);
            let d2 = eval_d2(c, t);
            let num = d.dot(d1);
            let den = d1.dot(d1) + d.dot(d2);
            if den.abs() < 1e-12 || !den.is_finite() {
                t
            } else {
                let next = t - num / den;
                if next.is_finite() { next.clamp(0.0, 1.0) } else { t }
            }
        })
        .collect()
}

/// Largest distance of the handles of `c` from its chord, and whether both handles project
/// inside the chord (then the cubic is a straight segment within that distance).
pub fn straightness(c: &Cubic) -> (f64, bool) {
    let d = c[3] - c[0];
    let len = d.length();
    if len < 1e-12 {
        return (c[1].dist(c[0]).max(c[2].dist(c[0])), false);
    }
    let dir = d * (1.0 / len);
    let off = |q: Point| (q - c[0]).cross(dir).abs();
    let along = |q: Point| (q - c[0]).dot(dir);
    let inside = (0.0..=len).contains(&along(c[1])) && (0.0..=len).contains(&along(c[2]));
    (off(c[1]).max(off(c[2])), inside)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::polyline::dist_point_polyline;

    fn sample(c: &Cubic, n: usize) -> Vec<Point> {
        (0..=n).map(|i| eval(c, i as f64 / n as f64)).collect()
    }

    /// Largest distance from the samples to the fitted chain (dense check).
    fn chain_error(pts: &[Point], chain: &[Cubic]) -> f64 {
        let dense: Vec<Point> = chain.iter().flat_map(|c| sample(c, 200)).collect();
        pts.iter().map(|p| dist_point_polyline(*p, &dense, false)).fold(0.0, f64::max)
    }

    #[test]
    fn recovers_a_single_cubic() {
        let c: Cubic = [Point::new(0., 0.), Point::new(3., 6.), Point::new(9., 6.), Point::new(12., 0.)];
        let pts = sample(&c, 60);
        let t0 = (c[1] - c[0]).normalized();
        let t1 = (c[3] - c[2]).normalized();
        let fit = fit_cubics(&pts, t0, t1, 0.01);
        assert!(!fit.is_empty() && fit.len() <= 2, "{fit:?}");
        assert!(chain_error(&pts, &fit) < 0.01);
    }

    #[test]
    fn quarter_circles_need_few_pieces() {
        let pts: Vec<Point> = (0..=400)
            .map(|i| {
                let a = i as f64 / 400.0 * std::f64::consts::PI;
                Point::new(10.0 * a.cos(), 10.0 * a.sin())
            })
            .collect();
        let fit = fit_cubics(&pts, Point::new(0., 1.), Point::new(0., -1.), 0.02);
        assert!(fit.len() >= 2 && fit.len() <= 4, "{}", fit.len());
        assert!(chain_error(&pts, &fit) < 0.03);
        // G1 joins: handles on both sides of each joint are collinear.
        for w in fit.windows(2) {
            let a = (w[0][3] - w[0][2]).normalized();
            let b = (w[1][1] - w[1][0]).normalized();
            assert!(a.cross(b).abs() < 1e-9 && a.dot(b) > 0.0);
        }
    }

    #[test]
    fn noisy_and_degenerate_input() {
        assert!(fit_cubics(&[], Point::ZERO, Point::ZERO, 0.1).is_empty());
        assert!(fit_cubics(&[Point::new(1., 1.); 5], Point::ZERO, Point::ZERO, 0.1).is_empty());
        let two = fit_cubics(&[Point::new(0., 0.), Point::new(5., 0.)], Point::ZERO, Point::ZERO, 0.1);
        assert_eq!(two.len(), 1);
        assert_eq!(straightness(&two[0]), (0.0, true));
        // Zigzag noise must still be followed within tolerance.
        let pts: Vec<Point> =
            (0..200).map(|i| Point::new(i as f64 * 0.1, if i % 2 == 0 { 0.0 } else { 0.3 })).collect();
        let fit = fit_cubics(&pts, Point::new(1., 0.), Point::new(1., 0.), 0.05);
        assert!(!fit.is_empty());
        assert!(chain_error(&pts, &fit) < 0.06);
        let nan = [Point::new(f64::NAN, 0.), Point::new(0., 0.), Point::new(1., 1.)];
        assert_eq!(fit_cubics(&nan, Point::ZERO, Point::ZERO, 0.1).len(), 1);
    }
}
