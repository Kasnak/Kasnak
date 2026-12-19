//! Shape measures: centroid, principal axis (area moments), convex hull, oriented bounds
//! and width estimates.

use crate::polygon::Polygon;
use crate::scan::Frame;
use kasnak_core::Point;
use kasnak_core::fmath::KMath as _;

/// Principal axis of a shape from its second area moments.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PrincipalAxis {
    /// Area centroid.
    pub centroid: Point,
    /// Direction of the major axis (radians, in `(-π/2, π/2]`).
    pub angle: f64,
    /// Standard deviation of the area along the major axis (mm).
    pub major: f64,
    /// Standard deviation of the area along the minor axis (mm).
    pub minor: f64,
}

impl PrincipalAxis {
    /// Unit vector along the major axis.
    pub fn direction(&self) -> Point {
        Point::new(self.angle.k_cos(), self.angle.k_sin())
    }

    /// `major / minor` (∞ for a line-like shape).
    pub fn elongation(&self) -> f64 {
        if self.minor <= 1e-12 { f64::INFINITY } else { self.major / self.minor }
    }
}

/// Area, centroid and central second moments `(area, centroid, var_x, var_y, cov_xy)`.
fn moments(polys: &[Polygon]) -> Option<(f64, Point, f64, f64, f64)> {
    let o = polys.iter().find_map(|p| p.outer.first().copied())?;
    let (mut a, mut cx, mut cy, mut ixx, mut iyy, mut ixy) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    for poly in polys {
        for ring in poly.rings() {
            let n = ring.len();
            if n < 3 {
                continue;
            }
            for i in 0..n {
                let p = ring[i] - o;
                let q = ring[(i + 1) % n] - o;
                let cr = p.x * q.y - q.x * p.y;
                a += cr / 2.0;
                cx += (p.x + q.x) * cr / 6.0;
                cy += (p.y + q.y) * cr / 6.0;
                ixx += (p.x * p.x + p.x * q.x + q.x * q.x) * cr / 12.0;
                iyy += (p.y * p.y + p.y * q.y + q.y * q.y) * cr / 12.0;
                ixy += (p.x * q.y + 2.0 * p.x * p.y + 2.0 * q.x * q.y + q.x * p.y) * cr / 24.0;
            }
        }
    }
    if !a.is_finite() || a.abs() <= 1e-12 {
        return None;
    }
    let mx = cx / a;
    let my = cy / a;
    let vx = (ixx / a - mx * mx).max(0.0);
    let vy = (iyy / a - my * my).max(0.0);
    let cxy = ixy / a - mx * my;
    Some((a, o + Point::new(mx, my), vx, vy, cxy))
}

/// Area centroid of polygons (holes subtract).
pub fn centroid(polys: &[Polygon]) -> Option<Point> {
    moments(polys).map(|m| m.1)
}

/// Principal axis from the area moments; `None` for zero-area input.
pub fn principal_axis(polys: &[Polygon]) -> Option<PrincipalAxis> {
    let (_, c, vx, vy, cxy) = moments(polys)?;
    Some(axis_from_cov(c, vx, vy, cxy))
}

/// Principal axis of a point cloud (vertex-based; useful for polylines).
pub fn principal_axis_points(points: &[Point]) -> Option<PrincipalAxis> {
    let pts: Vec<Point> = points.iter().copied().filter(|p| p.is_finite()).collect();
    if pts.is_empty() {
        return None;
    }
    let n = pts.len() as f64;
    let c = pts.iter().fold(Point::ZERO, |a, p| a + *p) * (1.0 / n);
    let (mut vx, mut vy, mut cxy) = (0.0, 0.0, 0.0);
    for p in &pts {
        let d = *p - c;
        vx += d.x * d.x;
        vy += d.y * d.y;
        cxy += d.x * d.y;
    }
    Some(axis_from_cov(c, vx / n, vy / n, cxy / n))
}

fn axis_from_cov(c: Point, vx: f64, vy: f64, cxy: f64) -> PrincipalAxis {
    let angle = 0.5 * (2.0 * cxy).k_atan2(vx - vy);
    let mean = (vx + vy) / 2.0;
    let dif = (((vx - vy) / 2.0).powi(2) + cxy * cxy).sqrt();
    PrincipalAxis {
        centroid: c,
        angle: if angle.is_finite() { angle } else { 0.0 },
        major: (mean + dif).max(0.0).sqrt(),
        minor: (mean - dif).max(0.0).sqrt(),
    }
}

/// Convex hull (Andrew's monotone chain), positive winding, no repeated point.
pub fn convex_hull(points: &[Point]) -> Vec<Point> {
    let mut pts: Vec<Point> = points.iter().copied().filter(|p| p.is_finite()).collect();
    pts.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    pts.dedup_by(|a, b| a.dist(*b) < 1e-12);
    if pts.len() < 3 {
        return pts;
    }
    let cross = |o: Point, a: Point, b: Point| (a - o).cross(b - o);
    let mut lower: Vec<Point> = Vec::new();
    for &p in &pts {
        while lower.len() >= 2 && cross(lower[lower.len() - 2], lower[lower.len() - 1], p) <= 0.0 {
            lower.pop();
        }
        lower.push(p);
    }
    let mut upper: Vec<Point> = Vec::new();
    for &p in pts.iter().rev() {
        while upper.len() >= 2 && cross(upper[upper.len() - 2], upper[upper.len() - 1], p) <= 0.0 {
            upper.pop();
        }
        upper.push(p);
    }
    lower.pop();
    upper.pop();
    lower.extend(upper);
    if crate::polyline::signed_area(&lower) < 0.0 {
        lower.reverse();
    }
    lower
}

/// A rotated rectangle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OrientedRect {
    pub center: Point,
    /// Direction of the long side (radians).
    pub angle: f64,
    /// Half length along `angle`.
    pub half_length: f64,
    /// Half length perpendicular to `angle`.
    pub half_width: f64,
}

impl OrientedRect {
    /// The four corners (positive winding).
    pub fn corners(&self) -> [Point; 4] {
        let f = Frame::new(self.angle);
        let (l, w) = (self.half_length, self.half_width);
        [Point::new(-l, -w), Point::new(l, -w), Point::new(l, w), Point::new(-l, w)]
            .map(|p| self.center + f.to_world(p))
    }
}

/// Minimum-area bounding rectangle (rotating the convex hull's edges).
pub fn oriented_bounds(points: &[Point]) -> Option<OrientedRect> {
    let hull = convex_hull(points);
    if hull.is_empty() {
        return None;
    }
    if hull.len() < 3 {
        let a = hull[0];
        let b = *hull.last().unwrap_or(&a);
        let d = b - a;
        return Some(OrientedRect {
            center: a.lerp(b, 0.5),
            angle: if d.length() > 0.0 { d.y.k_atan2(d.x) } else { 0.0 },
            half_length: d.length() / 2.0,
            half_width: 0.0,
        });
    }
    let n = hull.len();
    let mut best: Option<(f64, OrientedRect)> = None;
    for i in 0..n {
        let e = hull[(i + 1) % n] - hull[i];
        if e.length() < 1e-12 {
            continue;
        }
        let f = Frame::new(e.y.k_atan2(e.x));
        let (mut x0, mut x1, mut y0, mut y1) =
            (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
        for p in &hull {
            let q = f.to_local(*p);
            x0 = x0.min(q.x);
            x1 = x1.max(q.x);
            y0 = y0.min(q.y);
            y1 = y1.max(q.y);
        }
        let area = (x1 - x0) * (y1 - y0);
        if best.as_ref().is_none_or(|(a, _)| area < *a) {
            let (angle, hl, hw) = if x1 - x0 >= y1 - y0 {
                (f.angle(), (x1 - x0) / 2.0, (y1 - y0) / 2.0)
            } else {
                (f.angle() + std::f64::consts::FRAC_PI_2, (y1 - y0) / 2.0, (x1 - x0) / 2.0)
            };
            let center = f.to_world(Point::new((x0 + x1) / 2.0, (y0 + y1) / 2.0));
            best = Some((area, OrientedRect { center, angle, half_length: hl, half_width: hw }));
        }
    }
    best.map(|b| b.1)
}

/// Mean width estimate `2 · area / perimeter` (exact for long thin bars; a circle of
/// diameter d gives d / 2).
pub fn width_estimate(polys: &[Polygon]) -> f64 {
    let a = crate::polygon::area(polys);
    let p = crate::polygon::perimeter(polys);
    if p > 0.0 { 2.0 * a / p } else { 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::polygon::polygons_from_rings;

    fn p(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    #[test]
    fn rect_axis() {
        let polys = polygons_from_rings(&[vec![p(0., 0.), p(20., 0.), p(20., 4.), p(0., 4.)]]);
        let ax = principal_axis(&polys).unwrap();
        assert!(ax.centroid.dist(p(10.0, 2.0)) < 1e-9);
        assert!(ax.angle.abs() < 1e-9);
        // Uniform distribution std dev = L / sqrt(12).
        assert!((ax.major - 20.0 / 12f64.sqrt()).abs() < 1e-9);
        assert!((ax.minor - 4.0 / 12f64.sqrt()).abs() < 1e-9);
        assert!((width_estimate(&polys) - 160.0 / 48.0).abs() < 1e-9);
    }

    #[test]
    fn rotated_rect_axis_and_obb() {
        let a = 0.5f64;
        let f = Frame::new(a);
        let ring: Vec<Point> =
            [p(-10., -2.), p(10., -2.), p(10., 2.), p(-10., 2.)].iter().map(|q| f.to_world(*q)).collect();
        let polys = polygons_from_rings(std::slice::from_ref(&ring));
        let ax = principal_axis(&polys).unwrap();
        assert!((ax.angle - a).abs() < 1e-9, "{}", ax.angle);
        let ob = oriented_bounds(&ring).unwrap();
        assert!((ob.half_length - 10.0).abs() < 1e-9 && (ob.half_width - 2.0).abs() < 1e-9);
        let d = (ob.angle - a).rem_euclid(std::f64::consts::PI);
        assert!(d < 1e-9 || (std::f64::consts::PI - d) < 1e-9);
    }

    #[test]
    fn hull() {
        let pts = [p(0., 0.), p(1., 1.), p(2., 0.), p(2., 2.), p(0., 2.), p(1., 0.5)];
        let h = convex_hull(&pts);
        assert_eq!(h.len(), 4);
        assert!(crate::polyline::signed_area(&h) > 0.0);
        assert!(convex_hull(&[]).is_empty());
    }

    #[test]
    fn degenerate() {
        assert!(principal_axis(&[]).is_none());
        let line = polygons_from_rings(&[vec![p(0., 0.), p(1., 0.), p(2., 0.)]]);
        assert!(principal_axis(&line).is_none());
        let pa = principal_axis_points(&[p(0., 0.), p(10., 10.)]).unwrap();
        assert!((pa.angle - std::f64::consts::FRAC_PI_4).abs() < 1e-9);
    }
}
