//! Stroke outlines of polylines and polygon offsets whose round joins and caps follow a chord
//! tolerance (used by the engine's shaping commands: offsets, outlines of run lines and satin
//! lines). Built on the integer overlay engine of `i_overlay` (MIT/Apache-2.0).
//!
//! Every function sanitises its input (non-finite / out-of-range points and repeated points
//! are dropped) and never panics; outputs are valid polygons with Kasnak's winding (outer
//! rings positive, holes negative).

use kasnak_core::fmath::KMath as _;
use crate::boolean::{IoContour, io_to_polys, polys_to_io, simplify_polygons, union};
use crate::offset::JoinStyle;
use crate::polygon::{Polygon, valid_point};
use i_overlay::core::fill_rule::FillRule as IoFill;
use i_overlay::float::simplify::SimplifyShape;
use i_overlay::mesh::float::outline::offset::OutlineOffset;
use i_overlay::mesh::float::stroke::offset::StrokeOffset;
use i_overlay::mesh::float::style::{LineCap, LineJoin, OutlineStyle, StrokeStyle};
use kasnak_core::Point;
use std::f64::consts::PI;

/// Largest accepted offset distance or stroke half-width (mm).
pub const MAX_STROKE: f64 = 1.0e5;

/// Smallest chord tolerance used for round joins and caps (mm).
const MIN_TOLERANCE: f64 = 1e-4;

/// Angle step (radians) of a round join or cap of `radius` whose chords stay within
/// `tolerance` of the true arc, limited to the range `i_overlay` accepts (π/100 … π/4).
pub fn arc_step(radius: f64, tolerance: f64) -> f64 {
    let r = radius.abs();
    let tol = if tolerance.is_finite() { tolerance.max(MIN_TOLERANCE) } else { 0.05 };
    if !r.is_finite() || r <= tol {
        return 0.25 * PI;
    }
    (2.0 * (1.0 - tol / r).k_acos()).clamp(0.01 * PI, 0.25 * PI)
}

fn io_join(join: JoinStyle, radius: f64, tolerance: f64) -> LineJoin<f64> {
    match join {
        // Same limit as `offset::offset`: corners sharper than ~17° are clipped.
        JoinStyle::Miter => LineJoin::Miter(0.3),
        JoinStyle::Round => LineJoin::Round(arc_step(radius, tolerance)),
        JoinStyle::Bevel => LineJoin::Bevel,
    }
}

/// Offset polygons by `delta` mm (positive grows, negative shrinks), like
/// [`crate::offset::offset`], but round joins are approximated within `tolerance` mm whatever
/// the distance. Input may overlap or be slightly invalid (it is cleaned first); the result is
/// always valid and may be empty or split into several pieces. `delta` is limited to
/// ±[`MAX_STROKE`]; a non-finite or (nearly) zero `delta` returns the cleaned input.
pub fn offset_polygons(polys: &[Polygon], delta: f64, join: JoinStyle, tolerance: f64) -> Vec<Polygon> {
    let clean = simplify_polygons(polys);
    if clean.is_empty() || !delta.is_finite() || delta.abs() < 1e-9 {
        return clean;
    }
    let delta = delta.clamp(-MAX_STROKE, MAX_STROKE);
    let shapes = polys_to_io(&clean);
    if shapes.is_empty() {
        return Vec::new();
    }
    let style = OutlineStyle::new(delta).line_join(io_join(join, delta, tolerance));
    let out = shapes.outline(&style);
    io_to_polys(out.simplify_shape(IoFill::NonZero))
}

/// Clean polyline for `i_overlay`: valid points only, no repeated consecutive points (and for
/// rings no closing duplicate). `None` when fewer than `min` points remain.
fn clean_line(points: &[Point], closed: bool, min: usize) -> Option<IoContour> {
    let mut out: IoContour = Vec::with_capacity(points.len());
    for p in points.iter().filter(|p| valid_point(**p)) {
        if out.last().is_some_and(|q| (q[0] - p.x).k_hypot(q[1] - p.y) <= 1e-9) {
            continue;
        }
        out.push([p.x, p.y]);
    }
    if closed {
        while out.len() > 1 {
            let (a, b) = (out[0], out[out.len() - 1]);
            if (a[0] - b[0]).k_hypot(a[1] - b[1]) <= 1e-9 {
                out.pop();
            } else {
                break;
            }
        }
    }
    (out.len() >= min).then_some(out)
}

/// The area covered by stroking `lines` with a pen of total `width` mm (half on each side).
///
/// - `closed = false`: open polylines; their ends get caps matching `join` (round → round
///   caps, miter → square caps reaching `width / 2` past the end, bevel → butt caps).
/// - `closed = true`: every polyline is a ring (no caps); the result has the ring's inside
///   as a hole when the ring is wider than the stroke.
///
/// Overlapping strokes are merged. Round joins / caps stay within `tolerance` mm of the
/// true arc. A non-positive or non-finite width gives an empty result; the width is limited
/// to 2 × [`MAX_STROKE`].
pub fn stroke(
    lines: &[Vec<Point>],
    closed: bool,
    width: f64,
    join: JoinStyle,
    tolerance: f64,
) -> Vec<Polygon> {
    if !width.is_finite() || width <= 1e-9 {
        return Vec::new();
    }
    let width = width.min(2.0 * MAX_STROKE);
    let paths: Vec<IoContour> =
        lines.iter().filter_map(|l| clean_line(l, closed, if closed { 3 } else { 2 })).collect();
    if paths.is_empty() {
        return Vec::new();
    }
    let radius = width / 2.0;
    let cap = match join {
        JoinStyle::Round => LineCap::Round(arc_step(radius, tolerance)),
        JoinStyle::Miter => LineCap::Square,
        JoinStyle::Bevel => LineCap::Butt,
    };
    let style = StrokeStyle::new(width)
        .line_join(io_join(join, radius, tolerance))
        .start_cap(cap.clone())
        .end_cap(cap);
    let out = paths.stroke(style, closed);
    io_to_polys(out.simplify_shape(IoFill::NonZero))
}

/// [`stroke`] of a mix of open polylines and rings, merged into one set of polygons.
pub fn stroke_mixed(
    open: &[Vec<Point>],
    rings: &[Vec<Point>],
    width: f64,
    join: JoinStyle,
    tolerance: f64,
) -> Vec<Polygon> {
    let a = stroke(open, false, width, join, tolerance);
    let b = stroke(rings, true, width, join, tolerance);
    match (a.is_empty(), b.is_empty()) {
        (true, _) => b,
        (_, true) => a,
        _ => union(&a, &b),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::polygon::area;

    fn p(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    #[test]
    fn open_line_caps() {
        let line = vec![vec![p(0., 0.), p(10., 0.)]];
        let butt = stroke(&line, false, 2.0, JoinStyle::Bevel, 0.01);
        assert!((area(&butt) - 20.0).abs() < 1e-3, "{}", area(&butt));
        let square = stroke(&line, false, 2.0, JoinStyle::Miter, 0.01);
        assert!((area(&square) - 24.0).abs() < 1e-3, "{}", area(&square));
        let round = stroke(&line, false, 2.0, JoinStyle::Round, 0.001);
        assert!((area(&round) - (20.0 + PI)).abs() < 0.02, "{}", area(&round));
    }

    #[test]
    fn ring_stroke_has_hole() {
        let ring = vec![vec![p(0., 0.), p(10., 0.), p(10., 10.), p(0., 10.)]];
        let s = stroke(&ring, true, 2.0, JoinStyle::Miter, 0.01);
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].holes.len(), 1);
        assert!((area(&s) - (144.0 - 64.0)).abs() < 1e-3, "{}", area(&s));
    }

    #[test]
    fn round_offset_follows_tolerance() {
        let sq = Polygon::from_ring(vec![p(0., 0.), p(10., 0.), p(10., 10.), p(0., 10.)]);
        let o = offset_polygons(&[sq], 20.0, JoinStyle::Round, 0.01);
        let expect = 100.0 + 4.0 * 10.0 * 20.0 + PI * 400.0;
        // Chords cut off up to 2/3 × tolerance × perimeter of the round parts.
        assert!((area(&o) - expect).abs() < 1.0, "{} vs {expect}", area(&o));
        // All outline points within tolerance of the true rounded square.
        for q in &o[0].outer {
            let dx = (q.x - 5.0).abs() - 5.0;
            let dy = (q.y - 5.0).abs() - 5.0;
            let d = if dx > 0.0 && dy > 0.0 { dx.k_hypot(dy) } else { dx.max(dy) };
            assert!((20.0 - 0.011..=20.0 + 1e-6).contains(&d), "{d}");
        }
    }

    #[test]
    fn degenerate_input() {
        assert!(stroke(&[], false, 1.0, JoinStyle::Round, 0.05).is_empty());
        assert!(stroke(&[vec![p(1., 1.)]], false, 1.0, JoinStyle::Round, 0.05).is_empty());
        assert!(stroke(&[vec![p(0., 0.), p(1., 0.)]], false, f64::NAN, JoinStyle::Round, 0.05).is_empty());
        assert!(
            stroke(&[vec![p(f64::NAN, 0.), p(1e300, 0.)]], false, 1.0, JoinStyle::Round, 0.05).is_empty()
        );
        assert!(offset_polygons(&[], 1.0, JoinStyle::Round, 0.05).is_empty());
        let sq = Polygon::from_ring(vec![p(0., 0.), p(1., 0.), p(1., 1.), p(0., 1.)]);
        assert!(offset_polygons(&[sq], -2.0, JoinStyle::Miter, 0.05).is_empty());
        assert_eq!(arc_step(0.0, 0.05), 0.25 * PI);
        assert!(arc_step(100.0, 0.01) < 0.05);
    }
}
