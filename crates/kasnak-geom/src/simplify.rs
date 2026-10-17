//! Douglas–Peucker polyline simplification (iterative, no recursion).

use crate::polyline::dist_point_segment;
use kasnak_core::Point;

/// Simplify an open polyline: the result keeps the end points and every point needed so
/// that no removed point is farther than `tolerance` from the simplified line.
pub fn simplify(points: &[Point], tolerance: f64) -> Vec<Point> {
    let n = points.len();
    if n < 3 || tolerance.is_nan() || tolerance <= 0.0 {
        return points.to_vec();
    }
    let keep = dp_flags(points, tolerance);
    points.iter().zip(keep).filter(|(_, k)| *k).map(|(p, _)| *p).collect()
}

/// Simplify a ring (no repeated first point). Vertex 0 is always kept; the farthest vertex
/// from it splits the ring into two open chains that are simplified independently.
pub fn simplify_ring(ring: &[Point], tolerance: f64) -> Vec<Point> {
    let n = ring.len();
    if n < 4 || tolerance.is_nan() || tolerance <= 0.0 {
        return ring.to_vec();
    }
    let far =
        (1..n).max_by(|&a, &b| ring[0].dist_sq(ring[a]).total_cmp(&ring[0].dist_sq(ring[b]))).unwrap_or(1);
    let first: Vec<Point> = ring[..=far].to_vec();
    let second: Vec<Point> = ring[far..].iter().copied().chain(std::iter::once(ring[0])).collect();
    let mut out = simplify(&first, tolerance);
    let s2 = simplify(&second, tolerance);
    out.extend_from_slice(&s2[1..s2.len() - 1]);
    out
}

fn dp_flags(points: &[Point], tol: f64) -> Vec<bool> {
    let n = points.len();
    let mut keep = vec![false; n];
    keep[0] = true;
    keep[n - 1] = true;
    let mut stack = vec![(0usize, n - 1)];
    while let Some((a, b)) = stack.pop() {
        if b <= a + 1 {
            continue;
        }
        let mut best = a;
        let mut best_d = -1.0;
        for i in a + 1..b {
            let d = dist_point_segment(points[i], points[a], points[b]);
            if d > best_d {
                best_d = d;
                best = i;
            }
        }
        if best_d > tol {
            keep[best] = true;
            stack.push((a, best));
            stack.push((best, b));
        }
    }
    keep
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    #[test]
    fn removes_collinear_points() {
        let pts: Vec<Point> = (0..=10).map(|i| p(i as f64, 0.0)).collect();
        assert_eq!(simplify(&pts, 0.01), vec![p(0., 0.), p(10., 0.)]);
    }

    #[test]
    fn keeps_significant_points() {
        let pts = [p(0., 0.), p(5., 0.1), p(10., 0.), p(10., 10.)];
        assert_eq!(simplify(&pts, 0.2), vec![p(0., 0.), p(10., 0.), p(10., 10.)]);
        assert_eq!(simplify(&pts, 0.05).len(), 4);
    }

    #[test]
    fn ring_simplification() {
        let mut ring = Vec::new();
        for i in 0..10 {
            ring.push(p(i as f64, 0.0));
        }
        for i in 0..10 {
            ring.push(p(10.0, i as f64));
        }
        ring.push(p(10.0, 10.0));
        ring.push(p(0.0, 10.0));
        let s = simplify_ring(&ring, 0.01);
        assert_eq!(s.len(), 4, "{s:?}");
    }
}
