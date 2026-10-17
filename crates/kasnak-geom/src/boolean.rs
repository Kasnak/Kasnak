//! Boolean operations on polygons (union, intersection, difference, xor) and ring
//! clean-up, built on the robust integer overlay engine of `i_overlay` (MIT/Apache-2.0).
//!
//! All inputs are sanitised first (non-finite or out-of-range points removed, rings with
//! fewer than 3 points dropped), so these functions never panic; outputs are valid
//! polygons with normalised winding (outer positive, holes negative).

use crate::polygon::{Polygon, valid_point};
use crate::polyline;
use i_overlay::core::fill_rule::FillRule as IoFill;
use i_overlay::core::overlay_rule::OverlayRule;
use i_overlay::float::simplify::SimplifyShape;
use i_overlay::float::single::SingleFloatOverlay;
use kasnak_core::Point;

/// How overlapping / nested rings are interpreted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FillRule {
    /// A point is inside if a ray from it crosses the boundary an odd number of times.
    #[default]
    EvenOdd,
    /// A point is inside if the winding number is non-zero.
    NonZero,
}

impl From<FillRule> for IoFill {
    fn from(f: FillRule) -> Self {
        match f {
            FillRule::EvenOdd => IoFill::EvenOdd,
            FillRule::NonZero => IoFill::NonZero,
        }
    }
}

/// Boolean operation kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoolOp {
    Union,
    Intersection,
    /// `a` minus `b`.
    Difference,
    Xor,
}

/// Minimum area (mm²) of an output polygon; smaller pieces are dropped.
pub const MIN_POLYGON_AREA: f64 = 1e-6;

pub(crate) type IoContour = Vec<[f64; 2]>;
pub(crate) type IoShape = Vec<IoContour>;

pub(crate) fn ring_to_io(r: &[Point]) -> Option<IoContour> {
    let clean = polyline::sanitize(r, true, 0.0);
    let c: IoContour = clean.iter().filter(|p| valid_point(**p)).map(|p| [p.x, p.y]).collect();
    if c.len() < 3 { None } else { Some(c) }
}

pub(crate) fn polys_to_io(polys: &[Polygon]) -> Vec<IoShape> {
    polys
        .iter()
        .filter_map(|p| {
            let outer = ring_to_io(&p.outer)?;
            let mut shape = vec![outer];
            shape.extend(p.holes.iter().filter_map(|h| ring_to_io(h)));
            Some(shape)
        })
        .collect()
}

pub(crate) fn io_to_polys(shapes: Vec<IoShape>) -> Vec<Polygon> {
    let mut out = Vec::with_capacity(shapes.len());
    for shape in shapes {
        let mut rings =
            shape.into_iter().map(|c| c.into_iter().map(|[x, y]| Point::new(x, y)).collect::<Vec<_>>());
        let Some(outer) = rings.next() else { continue };
        if outer.len() < 3 {
            continue;
        }
        let holes: Vec<Vec<Point>> = rings
            .filter(|h| h.len() >= 3 && polyline::signed_area(h).abs() > MIN_POLYGON_AREA * 0.01)
            .collect();
        let mut p = Polygon::new(outer, holes);
        p.normalize_winding();
        if p.area() > MIN_POLYGON_AREA {
            out.push(p);
        }
    }
    out
}

/// Turn arbitrary rings into valid polygons with the given fill rule.
pub fn simplify_rings(rings: &[Vec<Point>], rule: FillRule) -> Vec<Polygon> {
    let contours: Vec<IoContour> = rings.iter().filter_map(|r| ring_to_io(r)).collect();
    if contours.is_empty() {
        return Vec::new();
    }
    io_to_polys(contours.simplify_shape(rule.into()))
}

/// Make a set of (possibly overlapping) polygons valid: overlapping polygons are merged
/// (non-zero rule on normalised windings), self-intersections resolved.
pub fn simplify_polygons(polys: &[Polygon]) -> Vec<Polygon> {
    let mut normalised: Vec<Polygon> = polys.to_vec();
    for p in &mut normalised {
        p.normalize_winding();
    }
    let shapes = polys_to_io(&normalised);
    if shapes.is_empty() {
        return Vec::new();
    }
    io_to_polys(shapes.simplify_shape(IoFill::NonZero))
}

/// Boolean operation between two polygon sets.
pub fn boolean(a: &[Polygon], b: &[Polygon], op: BoolOp) -> Vec<Polygon> {
    let mut an: Vec<Polygon> = a.to_vec();
    let mut bn: Vec<Polygon> = b.to_vec();
    an.iter_mut().for_each(|p| p.normalize_winding());
    bn.iter_mut().for_each(|p| p.normalize_winding());
    let sa = polys_to_io(&an);
    let sb = polys_to_io(&bn);
    if sa.is_empty() && sb.is_empty() {
        return Vec::new();
    }
    let rule = match op {
        BoolOp::Union => OverlayRule::Union,
        BoolOp::Intersection => OverlayRule::Intersect,
        BoolOp::Difference => OverlayRule::Difference,
        BoolOp::Xor => OverlayRule::Xor,
    };
    io_to_polys(sa.overlay(&sb, rule, IoFill::NonZero))
}

/// `a ∪ b`.
pub fn union(a: &[Polygon], b: &[Polygon]) -> Vec<Polygon> {
    boolean(a, b, BoolOp::Union)
}

/// `a ∩ b`.
pub fn intersection(a: &[Polygon], b: &[Polygon]) -> Vec<Polygon> {
    boolean(a, b, BoolOp::Intersection)
}

/// `a \ b`.
pub fn difference(a: &[Polygon], b: &[Polygon]) -> Vec<Polygon> {
    boolean(a, b, BoolOp::Difference)
}

/// `a △ b`.
pub fn xor(a: &[Polygon], b: &[Polygon]) -> Vec<Polygon> {
    boolean(a, b, BoolOp::Xor)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::polygon::area;

    fn rect(x: f64, y: f64, w: f64, h: f64) -> Polygon {
        Polygon::from_ring(vec![
            Point::new(x, y),
            Point::new(x + w, y),
            Point::new(x + w, y + h),
            Point::new(x, y + h),
        ])
    }

    #[test]
    fn basic_booleans() {
        let a = [rect(0., 0., 4., 4.)];
        let b = [rect(2., 2., 4., 4.)];
        assert!((area(&union(&a, &b)) - 28.0).abs() < 1e-6);
        assert!((area(&intersection(&a, &b)) - 4.0).abs() < 1e-6);
        assert!((area(&difference(&a, &b)) - 12.0).abs() < 1e-6);
        assert!((area(&xor(&a, &b)) - 24.0).abs() < 1e-6);
    }

    #[test]
    fn difference_creates_hole() {
        let a = [rect(0., 0., 10., 10.)];
        let b = [rect(3., 3., 2., 2.)];
        let d = difference(&a, &b);
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].holes.len(), 1);
        assert!(polyline::signed_area(&d[0].holes[0]) < 0.0);
    }

    #[test]
    fn empty_and_invalid_inputs() {
        assert!(union(&[], &[]).is_empty());
        let bad = Polygon::new(vec![Point::new(f64::NAN, 0.0), Point::new(1e300, 1.0)], vec![]);
        assert!(union(std::slice::from_ref(&bad), &[]).is_empty());
        assert!(simplify_polygons(&[bad]).is_empty());
    }

    #[test]
    fn overlapping_polygons_merge() {
        let s = simplify_polygons(&[rect(0., 0., 4., 4.), rect(2., 0., 4., 4.)]);
        assert_eq!(s.len(), 1);
        assert!((area(&s) - 24.0).abs() < 1e-6);
    }
}
