//! Offsets: robust polygon offsetting (inset / outset, always valid output) and simple
//! vertex-preserving offsets of open polylines and rings (used for satin rails).

use crate::boolean::{io_to_polys, polys_to_io, simplify_polygons};
use crate::polygon::Polygon;
use i_overlay::core::fill_rule::FillRule as IoFill;
use i_overlay::float::simplify::SimplifyShape;
use i_overlay::mesh::float::outline::offset::OutlineOffset;
use i_overlay::mesh::float::style::{LineJoin, OutlineStyle};
use kasnak_core::Point;

/// Corner style of polygon offsets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum JoinStyle {
    /// Sharp corners (very sharp corners, below ~17°, are clipped).
    #[default]
    Miter,
    /// Rounded corners.
    Round,
    /// Cut-off corners.
    Bevel,
}

/// Largest accepted offset distance (mm).
const MAX_OFFSET: f64 = 1.0e6;

/// Offset polygons by `delta` mm: positive grows (outset), negative shrinks (inset).
///
/// The result is always a valid set of polygons (possibly empty when an inset consumes the
/// whole shape, possibly split into several pieces). Input polygons may overlap or be
/// slightly invalid; they are cleaned first.
pub fn offset(polys: &[Polygon], delta: f64, join: JoinStyle) -> Vec<Polygon> {
    let clean = simplify_polygons(polys);
    if clean.is_empty() || !delta.is_finite() || delta.abs() < 1e-9 {
        return clean;
    }
    let out = outline(&clean, delta, join);
    // The outline engine already returns valid shapes; one more pass removes slivers.
    io_to_polys(out.simplify_shape(IoFill::NonZero))
}

/// Faster [`offset`] for input that is already valid (e.g. returned by this crate's
/// constructors, booleans or offsets): skips the input clean-up and the final sliver pass.
/// Invalid input gives unspecified (but never panicking) results.
pub fn offset_valid(polys: &[Polygon], delta: f64, join: JoinStyle) -> Vec<Polygon> {
    if polys.is_empty() || !delta.is_finite() || delta.abs() < 1e-9 {
        return polys.to_vec();
    }
    io_to_polys(outline(polys, delta, join))
}

fn outline(polys: &[Polygon], delta: f64, join: JoinStyle) -> Vec<Vec<Vec<[f64; 2]>>> {
    let delta = delta.clamp(-MAX_OFFSET, MAX_OFFSET);
    let shapes = polys_to_io(polys);
    if shapes.is_empty() {
        return Vec::new();
    }
    let join = match join {
        JoinStyle::Miter => LineJoin::Miter(0.3),
        JoinStyle::Round => LineJoin::Round(0.15),
        JoinStyle::Bevel => LineJoin::Bevel,
    };
    let style = OutlineStyle::new(delta).line_join(join);
    shapes.outline(&style)
}

/// Shrink polygons by `d` mm (miter joins). Same as `offset(polys, -d, JoinStyle::Miter)`.
pub fn inset(polys: &[Polygon], d: f64) -> Vec<Polygon> {
    offset(polys, -d, JoinStyle::Miter)
}

/// Unit direction of each segment of a polyline, reusing neighbouring directions for
/// degenerate (zero-length) segments.
fn segment_dirs(points: &[Point], closed: bool) -> Vec<Point> {
    let n = points.len();
    let segs = if closed { n } else { n.saturating_sub(1) };
    let mut dirs: Vec<Point> = (0..segs).map(|i| (points[(i + 1) % n] - points[i]).normalized()).collect();
    // Forward fill, then backward fill.
    let mut last = Point::ZERO;
    for d in dirs.iter_mut() {
        if *d == Point::ZERO {
            *d = last;
        } else {
            last = *d;
        }
    }
    let mut next = Point::ZERO;
    for d in dirs.iter_mut().rev() {
        if *d == Point::ZERO {
            *d = next;
        } else {
            next = *d;
        }
    }
    if closed && dirs.contains(&Point::ZERO) {
        let any = dirs.iter().copied().find(|d| *d != Point::ZERO).unwrap_or(Point::new(1.0, 0.0));
        for d in dirs.iter_mut() {
            if *d == Point::ZERO {
                *d = any;
            }
        }
    }
    dirs
}

fn miter_point(p: Point, d_in: Point, d_out: Point, dist: f64, miter_limit: f64) -> Point {
    let n_in = d_in.perp();
    let n_out = d_out.perp();
    let m = (n_in + n_out).normalized();
    if m == Point::ZERO {
        // 180° reversal: offset along the incoming normal.
        return p + n_in * dist;
    }
    let cos_half = m.dot(n_in).max(1e-9);
    let scale = (1.0 / cos_half).min(miter_limit.max(1.0));
    p + m * (dist * scale)
}

/// Offset an **open** polyline by `dist` (positive = towards [`Point::perp`], i.e. the right
/// side when walking the line on screen). The result has exactly one point per input point
/// (miter joins, miter length limited to `miter_limit × dist`), so `result[i]` corresponds
/// to `points[i]`. Inner sides of tight curves may fold; callers that need a clean rail
/// should clamp backwards moves.
pub fn offset_polyline(points: &[Point], dist: f64, miter_limit: f64) -> Vec<Point> {
    let n = points.len();
    if n < 2 {
        return points.to_vec();
    }
    let dirs = segment_dirs(points, false);
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let d_in = if i == 0 { dirs[0] } else { dirs[i - 1] };
        let d_out = if i == n - 1 { dirs[n - 2] } else { dirs[i] };
        out.push(miter_point(points[i], d_in, d_out, dist, miter_limit));
    }
    out
}

/// Vertex-preserving offset of a ring (see [`offset_polyline`]). A positive `dist` moves
/// towards `perp()` of each edge, which for Kasnak's outer winding (positive area,
/// clockwise on screen) is the **inside**. May self-intersect; use [`offset`] when a valid
/// polygon is required.
pub fn offset_ring(ring: &[Point], dist: f64, miter_limit: f64) -> Vec<Point> {
    let n = ring.len();
    if n < 3 {
        return ring.to_vec();
    }
    let dirs = segment_dirs(ring, true);
    (0..n).map(|i| miter_point(ring[i], dirs[(i + n - 1) % n], dirs[i], dist, miter_limit)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::polygon::area;
    use crate::polyline::signed_area;

    fn rect(x: f64, y: f64, w: f64, h: f64) -> Polygon {
        Polygon::from_ring(vec![
            Point::new(x, y),
            Point::new(x + w, y),
            Point::new(x + w, y + h),
            Point::new(x, y + h),
        ])
    }

    #[test]
    fn inset_and_outset_rect() {
        let r = [rect(0., 0., 10., 6.)];
        let i = inset(&r, 1.0);
        assert!((area(&i) - 8.0 * 4.0).abs() < 1e-3, "{}", area(&i));
        let o = offset(&r, 1.0, JoinStyle::Miter);
        assert!((area(&o) - 12.0 * 8.0).abs() < 1e-3, "{}", area(&o));
        let o = offset(&r, 1.0, JoinStyle::Round);
        let expect = 60.0 + 2.0 * 16.0 + std::f64::consts::PI;
        assert!((area(&o) - expect).abs() < 0.05, "{}", area(&o));
    }

    #[test]
    fn inset_consumes_shape() {
        assert!(inset(&[rect(0., 0., 2., 2.)], 1.5).is_empty());
    }

    #[test]
    fn inset_splits_dumbbell() {
        // Two squares connected by a thin bar.
        let ring = vec![
            Point::new(0., 0.),
            Point::new(4., 0.),
            Point::new(4., 1.8),
            Point::new(6., 1.8),
            Point::new(6., 0.),
            Point::new(10., 0.),
            Point::new(10., 4.),
            Point::new(6., 4.),
            Point::new(6., 2.2),
            Point::new(4., 2.2),
            Point::new(4., 4.),
            Point::new(0., 4.),
        ];
        let p = [Polygon::from_ring(ring)];
        let i = inset(&p, 0.5);
        assert_eq!(i.len(), 2);
    }

    #[test]
    fn hole_grows_on_inset() {
        let mut p = rect(0., 0., 10., 10.);
        let mut hole = vec![Point::new(4., 4.), Point::new(6., 4.), Point::new(6., 6.), Point::new(4., 6.)];
        if signed_area(&hole) > 0.0 {
            hole.reverse();
        }
        p.holes.push(hole);
        let i = inset(&[p], 1.0);
        assert_eq!(i.len(), 1);
        assert!((i[0].area() - (64.0 - 16.0)).abs() < 1e-3, "{}", i[0].area());
    }

    #[test]
    fn polyline_offset_is_vertex_aligned() {
        let line = [Point::new(0., 0.), Point::new(10., 0.), Point::new(10., 10.)];
        let o = offset_polyline(&line, 1.0, 4.0);
        assert_eq!(o.len(), 3);
        // perp of (1,0) is (0,1): offset to +y.
        assert!(o[0].dist(Point::new(0.0, 1.0)) < 1e-9);
        assert!(o[1].dist(Point::new(9.0, 1.0)) < 1e-9, "{:?}", o[1]);
        assert!(o[2].dist(Point::new(9.0, 10.0)) < 1e-9);
    }

    #[test]
    fn ring_offset_moves_inside_for_outer_rings() {
        let r = rect(0., 0., 10., 10.);
        let o = offset_ring(&r.outer, 1.0, 4.0);
        let inner = Polygon::from_ring(o);
        assert!((inner.area() - 64.0).abs() < 1e-9);
    }
}
