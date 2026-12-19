//! Polyline measurements and queries: lengths, arc-length parametrisation, projections,
//! distances, segment intersection and small clean-up helpers.
//!
//! Conventions: a *ring* is a closed polyline whose first point is **not** repeated at the
//! end (same as [`kasnak_core::Polyline`]). Angles are radians unless the name says `_deg`.

use kasnak_core::fmath::KMath as _;
use kasnak_core::{Point, Rect};

/// Length of an open polyline.
pub fn length(points: &[Point]) -> f64 {
    points.windows(2).map(|w| w[0].dist(w[1])).sum()
}

/// Length of a closed ring (includes the closing segment).
pub fn ring_length(points: &[Point]) -> f64 {
    if points.len() < 2 {
        return 0.0;
    }
    length(points) + points[points.len() - 1].dist(points[0])
}

/// Signed area of a ring (shoelace). Positive = clockwise on screen (Y down), which is the
/// orientation Kasnak uses for **outer** rings; holes are negative.
pub fn signed_area(ring: &[Point]) -> f64 {
    let n = ring.len();
    if n < 3 {
        return 0.0;
    }
    // Translate to the first point for numerical stability with large coordinates.
    let o = ring[0];
    let mut a = 0.0;
    for i in 1..n - 1 {
        let p = ring[i] - o;
        let q = ring[i + 1] - o;
        a += p.cross(q);
    }
    a * 0.5
}

/// Area centroid of a ring (falls back to the vertex average for degenerate rings).
pub fn ring_centroid(ring: &[Point]) -> Point {
    let n = ring.len();
    if n == 0 {
        return Point::ZERO;
    }
    let o = ring[0];
    let mut a = 0.0;
    let mut c = Point::ZERO;
    for i in 1..n.saturating_sub(1) {
        let p = ring[i] - o;
        let q = ring[i + 1] - o;
        let cr = p.cross(q);
        a += cr;
        c += (p + q) * cr;
    }
    if a.abs() < 1e-12 {
        let s = ring.iter().fold(Point::ZERO, |acc, p| acc + *p);
        return s * (1.0 / n as f64);
    }
    o + c * (1.0 / (3.0 * a))
}

/// Bounding box of points.
pub fn bounds(points: &[Point]) -> Rect {
    Rect::from_points(points.iter().copied())
}

/// Closest point on segment `a`–`b` to `p`, and its parameter `t` in `[0, 1]`.
pub fn closest_point_on_segment(p: Point, a: Point, b: Point) -> (Point, f64) {
    let d = b - a;
    let l2 = d.dot(d);
    if l2 <= 1e-24 {
        return (a, 0.0);
    }
    let t = ((p - a).dot(d) / l2).clamp(0.0, 1.0);
    (a + d * t, t)
}

/// Distance from `p` to segment `a`–`b`.
pub fn dist_point_segment(p: Point, a: Point, b: Point) -> f64 {
    closest_point_on_segment(p, a, b).0.dist(p)
}

/// Result of projecting a point onto a polyline.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Projection {
    /// Closest point on the polyline.
    pub point: Point,
    /// Distance from the query point.
    pub dist: f64,
    /// Index of the segment (`points[segment]` → `points[segment + 1]`, wrapping for rings).
    pub segment: usize,
    /// Parameter on that segment in `[0, 1]`.
    pub t: f64,
    /// Arc length from the first point to the projected point.
    pub s: f64,
}

/// Project `p` onto a polyline (closed = ring). `None` for an empty polyline.
pub fn project(p: Point, points: &[Point], closed: bool) -> Option<Projection> {
    let n = points.len();
    if n == 0 {
        return None;
    }
    if n == 1 {
        return Some(Projection { point: points[0], dist: points[0].dist(p), segment: 0, t: 0.0, s: 0.0 });
    }
    let segs = if closed { n } else { n - 1 };
    let mut best: Option<Projection> = None;
    let mut acc = 0.0;
    for i in 0..segs {
        let a = points[i];
        let b = points[(i + 1) % n];
        let (q, t) = closest_point_on_segment(p, a, b);
        let d = q.dist(p);
        let seg_len = a.dist(b);
        if best.is_none_or(|bp| d < bp.dist) {
            best = Some(Projection { point: q, dist: d, segment: i, t, s: acc + t * seg_len });
        }
        acc += seg_len;
    }
    best
}

/// Distance from `p` to a polyline (`f64::INFINITY` if empty).
pub fn dist_point_polyline(p: Point, points: &[Point], closed: bool) -> f64 {
    project(p, points, closed).map_or(f64::INFINITY, |pr| pr.dist)
}

/// Absolute turning angle (radians, `0..=π`) at `b` for the path `a → b → c`.
/// Returns 0 if a segment is degenerate.
pub fn turn_angle(a: Point, b: Point, c: Point) -> f64 {
    let u = b - a;
    let v = c - b;
    let lu = u.length();
    let lv = v.length();
    if lu < 1e-12 || lv < 1e-12 {
        return 0.0;
    }
    let cos = (u.dot(v) / (lu * lv)).clamp(-1.0, 1.0);
    cos.k_acos()
}

/// Intersection of segments `a`–`b` and `c`–`d`: parameters `(t, u)` with
/// `a + t (b - a) == c + u (d - c)`, both in `[0, 1]`. Parallel segments return `None`.
pub fn segment_intersection(a: Point, b: Point, c: Point, d: Point) -> Option<(f64, f64)> {
    let r = b - a;
    let s = d - c;
    let den = r.cross(s);
    if den.abs() < 1e-18 {
        return None;
    }
    let qp = c - a;
    let t = qp.cross(s) / den;
    let u = qp.cross(r) / den;
    if (-1e-12..=1.0 + 1e-12).contains(&t) && (-1e-12..=1.0 + 1e-12).contains(&u) {
        Some((t.clamp(0.0, 1.0), u.clamp(0.0, 1.0)))
    } else {
        None
    }
}

/// Remove non-finite points and consecutive points closer than `eps`.
/// For rings (`closed`), also drops a last point that duplicates the first.
pub fn sanitize(points: &[Point], closed: bool, eps: f64) -> Vec<Point> {
    let mut out: Vec<Point> = Vec::with_capacity(points.len());
    for &p in points {
        if !p.is_finite() {
            continue;
        }
        if out.last().is_some_and(|q| q.dist(p) <= eps) {
            continue;
        }
        out.push(p);
    }
    if closed {
        while out.len() > 1 && out[0].dist(out[out.len() - 1]) <= eps {
            out.pop();
        }
    }
    out
}

/// Rotate a ring so that it starts at vertex `start`.
pub fn rotate_ring(ring: &[Point], start: usize) -> Vec<Point> {
    if ring.is_empty() {
        return Vec::new();
    }
    let s = start % ring.len();
    ring[s..].iter().chain(ring[..s].iter()).copied().collect()
}

/// Rotate a ring so that it starts at the point closest to `p`; the closest point is
/// inserted as a new vertex if it lies inside a segment.
pub fn ring_start_near(ring: &[Point], p: Point) -> Vec<Point> {
    let Some(pr) = project(p, ring, true) else { return Vec::new() };
    let n = ring.len();
    let mut out = Vec::with_capacity(n + 1);
    let i = pr.segment;
    let a = ring[i];
    let b = ring[(i + 1) % n];
    let start_new = pr.point.dist(a) > 1e-9 && pr.point.dist(b) > 1e-9;
    if start_new {
        out.push(pr.point);
        for k in 1..=n {
            out.push(ring[(i + k) % n]);
        }
    } else {
        let s = if pr.point.dist(a) <= 1e-9 { i } else { (i + 1) % n };
        out.extend(rotate_ring(ring, s));
    }
    out
}

/// A polyline with precomputed cumulative arc lengths for fast point/tangent queries.
///
/// For closed polylines the first point is appended internally so the closing segment is
/// part of the parametrisation; `s` wraps around.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ArcPolyline {
    pts: Vec<Point>,
    cum: Vec<f64>,
    closed: bool,
}

impl ArcPolyline {
    /// Build from points (closed = ring without repeated first point).
    pub fn new(points: &[Point], closed: bool) -> Self {
        let mut pts: Vec<Point> = points.to_vec();
        if closed && pts.len() > 1 {
            pts.push(pts[0]);
        }
        let mut cum = Vec::with_capacity(pts.len());
        let mut acc = 0.0;
        for (i, p) in pts.iter().enumerate() {
            if i > 0 {
                acc += pts[i - 1].dist(*p);
            }
            cum.push(acc);
        }
        ArcPolyline { pts, cum, closed }
    }

    /// Total length.
    pub fn length(&self) -> f64 {
        self.cum.last().copied().unwrap_or(0.0)
    }

    /// True if the polyline is closed.
    pub fn is_closed(&self) -> bool {
        self.closed
    }

    /// Points (for closed polylines the first point is repeated at the end).
    pub fn points(&self) -> &[Point] {
        &self.pts
    }

    /// Cumulative arc length at each point of [`Self::points`].
    pub fn cumulative(&self) -> &[f64] {
        &self.cum
    }

    fn norm_s(&self, s: f64) -> f64 {
        let l = self.length();
        if !s.is_finite() {
            return 0.0;
        }
        if self.closed && l > 0.0 { s.rem_euclid(l) } else { s.clamp(0.0, l) }
    }

    /// Segment index and parameter at arc length `s`.
    pub fn locate(&self, s: f64) -> (usize, f64) {
        let n = self.pts.len();
        if n < 2 {
            return (0, 0.0);
        }
        let s = self.norm_s(s);
        // First index with cum > s.
        let idx = self.cum.partition_point(|&c| c <= s);
        let i = idx.saturating_sub(1).min(n - 2);
        let seg = self.cum[i + 1] - self.cum[i];
        let t = if seg > 0.0 { ((s - self.cum[i]) / seg).clamp(0.0, 1.0) } else { 0.0 };
        (i, t)
    }

    /// Point at arc length `s` (clamped for open, wrapped for closed polylines).
    pub fn point_at(&self, s: f64) -> Point {
        match self.pts.len() {
            0 => Point::ZERO,
            1 => self.pts[0],
            _ => {
                let (i, t) = self.locate(s);
                self.pts[i].lerp(self.pts[i + 1], t)
            }
        }
    }

    /// Unit tangent of the segment containing arc length `s` (zero for degenerate input).
    pub fn tangent_at(&self, s: f64) -> Point {
        if self.pts.len() < 2 {
            return Point::ZERO;
        }
        let (i, _) = self.locate(s);
        let mut d = (self.pts[i + 1] - self.pts[i]).normalized();
        if d == Point::ZERO {
            // Search neighbours for a non-degenerate segment.
            for k in 1..self.pts.len() {
                if i + k + 1 < self.pts.len() {
                    d = (self.pts[i + k + 1] - self.pts[i + k]).normalized();
                    if d != Point::ZERO {
                        break;
                    }
                }
                if i >= k {
                    d = (self.pts[i - k + 1] - self.pts[i - k]).normalized();
                    if d != Point::ZERO {
                        break;
                    }
                }
            }
        }
        d
    }

    /// Tangent averaged over the window `[s - h, s + h]` (clamped for open polylines).
    pub fn smooth_tangent_at(&self, s: f64, h: f64) -> Point {
        let l = self.length();
        if l <= 0.0 {
            return Point::ZERO;
        }
        let (s0, s1) = if self.closed { (s - h, s + h) } else { ((s - h).max(0.0), (s + h).min(l)) };
        let d = (self.point_at(s1) - self.point_at(s0)).normalized();
        if d == Point::ZERO { self.tangent_at(s) } else { d }
    }

    /// Project a point onto the polyline; `s` is the arc length of the projection.
    pub fn project(&self, p: Point) -> Option<Projection> {
        // pts already contains the closing point for closed polylines.
        project(p, &self.pts, false)
    }

    /// The part of the polyline between arc lengths `s0` and `s1`, including all vertices
    /// in between. For closed polylines `s1 < s0` wraps around through the start.
    /// For open polylines `s1 < s0` returns the part reversed.
    pub fn sub_path(&self, s0: f64, s1: f64) -> Vec<Point> {
        let n = self.pts.len();
        if n == 0 {
            return Vec::new();
        }
        if n == 1 {
            return vec![self.pts[0]];
        }
        let l = self.length();
        if !self.closed && s1 < s0 {
            let mut v = self.sub_path(s1, s0);
            v.reverse();
            return v;
        }
        let a = self.norm_s(s0);
        let mut b = if self.closed { self.norm_s(s1) } else { s1.clamp(0.0, l) };
        if self.closed && b < a {
            b += l;
        }
        let mut out = vec![self.point_at(a)];
        // Vertices i (in `lo..n`) whose arc length + `off` lies strictly inside (a, b);
        // cumulative lengths are sorted, so this is two binary searches.
        let push_range = |lo: usize, off: f64, out: &mut Vec<Point>| {
            let i0 = self.cum.partition_point(|&c| c + off <= a + 1e-12).max(lo);
            let i1 = self.cum.partition_point(|&c| c + off < b - 1e-12);
            if i1 > i0 {
                out.extend_from_slice(&self.pts[i0..i1]);
            }
        };
        if self.closed {
            // Possibly wrapping once through the start.
            push_range(1, 0.0, &mut out);
            push_range(1, l, &mut out);
        } else {
            push_range(0, 0.0, &mut out);
        }
        let end = self.point_at(b);
        if out.last().is_none_or(|q| q.dist(end) > 1e-12) || out.len() == 1 {
            out.push(end);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    #[test]
    fn lengths_and_area() {
        let sq = [p(0., 0.), p(2., 0.), p(2., 2.), p(0., 2.)];
        assert!((length(&sq) - 6.0).abs() < 1e-12);
        assert!((ring_length(&sq) - 8.0).abs() < 1e-12);
        // (0,0)->(2,0)->(2,2) is clockwise on screen (Y down) -> positive.
        assert!((signed_area(&sq) - 4.0).abs() < 1e-12);
        let c = ring_centroid(&sq);
        assert!(c.dist(p(1.0, 1.0)) < 1e-12);
    }

    #[test]
    fn projection_and_distance() {
        let line = [p(0., 0.), p(10., 0.), p(10., 10.)];
        let pr = project(p(5.0, 3.0), &line, false).unwrap();
        assert!(pr.point.dist(p(5.0, 0.0)) < 1e-12);
        assert!((pr.s - 5.0).abs() < 1e-12);
        let pr = project(p(12.0, 5.0), &line, false).unwrap();
        assert!((pr.s - 15.0).abs() < 1e-12);
        assert!((dist_point_polyline(p(5.0, -2.0), &line, false) - 2.0).abs() < 1e-12);
        assert_eq!(project(p(0.0, 0.0), &[], false), None);
    }

    #[test]
    fn arc_polyline_queries() {
        let ring = [p(0., 0.), p(4., 0.), p(4., 4.), p(0., 4.)];
        let ap = ArcPolyline::new(&ring, true);
        assert!((ap.length() - 16.0).abs() < 1e-12);
        assert!(ap.point_at(2.0).dist(p(2.0, 0.0)) < 1e-12);
        assert!(ap.point_at(18.0).dist(p(2.0, 0.0)) < 1e-12);
        assert!(ap.point_at(-2.0).dist(p(0.0, 2.0)) < 1e-12);
        assert!(ap.tangent_at(5.0).dist(p(0.0, 1.0)) < 1e-12);
        let sub = ap.sub_path(14.0, 2.0);
        assert_eq!(sub, vec![p(0.0, 2.0), p(0.0, 0.0), p(2.0, 0.0)]);
        let open = ArcPolyline::new(&ring, false);
        let sub = open.sub_path(6.0, 2.0);
        assert_eq!(sub, vec![p(4.0, 2.0), p(4.0, 0.0), p(2.0, 0.0)]);
    }

    #[test]
    fn intersections() {
        let r = segment_intersection(p(0., 0.), p(2., 2.), p(0., 2.), p(2., 0.)).unwrap();
        assert!((r.0 - 0.5).abs() < 1e-12 && (r.1 - 0.5).abs() < 1e-12);
        assert!(segment_intersection(p(0., 0.), p(1., 0.), p(0., 1.), p(1., 1.)).is_none());
        assert!(segment_intersection(p(0., 0.), p(1., 0.), p(2., -1.), p(2., 1.)).is_none());
    }

    #[test]
    fn sanitize_and_rotate() {
        let pts = [p(0., 0.), p(0., 0.), p(f64::NAN, 1.0), p(1., 0.), p(0., 0.)];
        assert_eq!(sanitize(&pts, true, 1e-9), vec![p(0., 0.), p(1., 0.)]);
        let ring = [p(0., 0.), p(4., 0.), p(4., 4.), p(0., 4.)];
        let r = ring_start_near(&ring, p(2.0, -1.0));
        assert_eq!(r[0], p(2.0, 0.0));
        assert_eq!(r.len(), 5);
        assert!((turn_angle(p(0., 0.), p(1., 0.), p(1., 1.)) - std::f64::consts::FRAC_PI_2).abs() < 1e-12);
    }
}
