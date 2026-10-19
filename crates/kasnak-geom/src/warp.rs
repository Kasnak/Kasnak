//! Envelope warp (LT-11, AR-21, D-54; written by the engine team for `kasnak-engine`).
//!
//! An envelope maps a rectangular *frame* (an object's bounding box in its own shape
//! coordinates) onto the area between two cubic Bézier curves, `top` and `bottom`. The control
//! points are in normalised frame coordinates: x 0 = left … 1 = right, y 0 = top … 1 = bottom.
//! A point at normalised `(u, v)` of the frame goes to
//!
//! ```text
//! lerp(top(u), bottom(u), v)        top(u), bottom(u) = the Bézier curves at parameter u
//! ```
//!
//! and back to frame units. The identity envelope has straight edges at y 0 and y 1 with their
//! inner control points at x ⅓ and ⅔ (then `top(u) = (u, 0)` exactly). Points outside the
//! frame use the curves' polynomial continuation, so the map is smooth everywhere.
//!
//! **Degenerate frames.** A frame with no height (a horizontal line) or no width (a vertical
//! line) would erase the warp in that direction; the missing side is set to the other side's
//! length, centred on the line, so an arch still bends a straight line. A frame that is a
//! single point (or empty / non-finite) has no envelope map.
//!
//! **Curves.** A warped straight line is in general curved, so paths are warped by *adaptive
//! subdivision*: each segment (line or cubic) is split in its own parameter until the warped
//! curve stays within the tolerance of the chords (probed at ¼, ½ and ¾ of every piece, which
//! also catches S-shaped pieces whose middle lies on the chord). The result is a polyline
//! path of corner nodes; every original node is kept (warped), so corners stay corners.

use kasnak_core::{Path, PathNode, Point, Rect, SubPath};

/// Default warp tolerance (mm): the warped polylines stay within this distance of the exact
/// warped curves.
pub const WARP_TOLERANCE_MM: f64 = 0.05;

/// Deepest subdivision of one segment (at most 2¹² pieces).
const MAX_DEPTH: u32 = 12;

/// Smallest tolerance accepted (mm); smaller values are raised to it.
const MIN_TOLERANCE: f64 = 1e-4;

/// Control points of the identity envelope edges at `y`.
fn identity_edge(y: f64) -> [Point; 4] {
    [Point::new(0.0, y), Point::new(1.0 / 3.0, y), Point::new(2.0 / 3.0, y), Point::new(1.0, y)]
}

/// Is `(top, bottom)` the identity envelope (within 1e-12)? Such envelopes are skipped so the
/// result is bit-identical to no envelope.
pub fn is_identity(top: &[Point; 4], bottom: &[Point; 4]) -> bool {
    let same = |a: &[Point; 4], b: &[Point; 4]| a.iter().zip(b).all(|(p, q)| p.dist(*q) <= 1e-12);
    same(top, &identity_edge(0.0)) && same(bottom, &identity_edge(1.0))
}

/// Point of a cubic Bézier at parameter `t` (Bernstein form; `t` may lie outside 0..1).
pub fn cubic_point(c: &[Point; 4], t: f64) -> Point {
    let s = 1.0 - t;
    let (b0, b1, b2, b3) = (s * s * s, 3.0 * s * s * t, 3.0 * s * t * t, t * t * t);
    Point::new(
        b0 * c[0].x + b1 * c[1].x + b2 * c[2].x + b3 * c[3].x,
        b0 * c[0].y + b1 * c[1].y + b2 * c[2].y + b3 * c[3].y,
    )
}

/// An envelope bound to a frame: maps frame points to warped points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EnvelopeMap {
    top: [Point; 4],
    bottom: [Point; 4],
    /// Frame origin (top-left) and size, degenerate sides already widened.
    origin: Point,
    width: f64,
    height: f64,
}

impl EnvelopeMap {
    /// Map for the envelope curves `top` / `bottom` (normalised control points) on `frame`.
    /// `None` when a control point is not finite or the frame is empty, a single point or
    /// not finite (see the module docs for frames without width or height).
    pub fn new(top: [Point; 4], bottom: [Point; 4], frame: Rect) -> Option<EnvelopeMap> {
        if !top.iter().chain(&bottom).all(|p| p.is_finite()) {
            return None;
        }
        if frame.is_empty() || !frame.min.is_finite() || !frame.max.is_finite() {
            return None;
        }
        let (mut w, mut h) = (frame.width(), frame.height());
        let eps = 1e-9;
        if w <= eps && h <= eps {
            return None;
        }
        let c = frame.center();
        if h <= eps {
            h = w;
        }
        if w <= eps {
            w = h;
        }
        Some(EnvelopeMap {
            top,
            bottom,
            origin: Point::new(c.x - w * 0.5, c.y - h * 0.5),
            width: w,
            height: h,
        })
    }

    /// The (possibly widened) frame the envelope is mapped on.
    pub fn frame(&self) -> Rect {
        Rect::from_xywh(self.origin.x, self.origin.y, self.width, self.height)
    }

    /// Warp one point.
    pub fn apply(&self, p: Point) -> Point {
        let u = (p.x - self.origin.x) / self.width;
        let v = (p.y - self.origin.y) / self.height;
        let q = cubic_point(&self.top, u).lerp(cubic_point(&self.bottom, u), v);
        Point::new(self.origin.x + q.x * self.width, self.origin.y + q.y * self.height)
    }

    /// Warp a polyline (`closed` = ring, the first point not repeated): every point is kept
    /// (warped) and the segments between them are subdivided until the warped segments stay
    /// within `tolerance` mm of the chords.
    pub fn warp_polyline(&self, points: &[Point], closed: bool, tolerance: f64) -> Vec<Point> {
        let tol = tolerance.max(MIN_TOLERANCE);
        let mut out = Vec::with_capacity(points.len() * 2);
        let Some(&first) = points.first() else { return out };
        out.push(self.apply(first));
        let n = points.len();
        let count = if closed && n > 1 { n } else { n - 1 };
        for i in 0..count {
            let (a, b) = (points[i], points[(i + 1) % n]);
            self.segment(&|t| a.lerp(b, t), tol, &mut out);
        }
        if closed && n > 1 && out.len() > 1 {
            out.pop();
        }
        out
    }

    /// Warp a path: every subpath becomes a polyline subpath of corner nodes (original nodes
    /// kept, segments subdivided to `tolerance` mm). Closed subpaths stay closed.
    pub fn warp_path(&self, path: &Path, tolerance: f64) -> Path {
        let tol = tolerance.max(MIN_TOLERANCE);
        Path { subpaths: path.subpaths.iter().map(|s| self.warp_subpath(s, tol)).collect() }
    }

    fn warp_subpath(&self, s: &SubPath, tol: f64) -> SubPath {
        let n = s.nodes.len();
        if n == 0 {
            return SubPath { nodes: Vec::new(), closed: s.closed };
        }
        let mut pts = vec![self.apply(s.nodes[0].p)];
        let count = if s.closed && n > 1 { n } else { n - 1 };
        for i in 0..count {
            let a = &s.nodes[i];
            let b = &s.nodes[(i + 1) % n];
            if a.h_out.is_none() && b.h_in.is_none() {
                let (p, q) = (a.p, b.p);
                self.segment(&|t| p.lerp(q, t), tol, &mut pts);
            } else {
                let c = [a.p, a.h_out.unwrap_or(a.p), b.h_in.unwrap_or(b.p), b.p];
                self.segment(&|t| cubic_point(&c, t), tol, &mut pts);
            }
        }
        if s.closed && n > 1 && pts.len() > 1 {
            // The closing segment ended on the first node again.
            pts.pop();
        }
        SubPath { nodes: pts.into_iter().map(PathNode::corner).collect(), closed: s.closed }
    }

    /// Append the warped curve `curve(t)`, t in (0, 1], to `out` (whose last point is the
    /// warped `curve(0)`).
    fn segment(&self, curve: &dyn Fn(f64) -> Point, tol: f64, out: &mut Vec<Point>) {
        let f0 = self.apply(curve(0.0));
        let f1 = self.apply(curve(1.0));
        self.subdivide(curve, 0.0, 1.0, f0, f1, tol, 0, out);
    }

    #[allow(clippy::too_many_arguments)]
    fn subdivide(
        &self,
        curve: &dyn Fn(f64) -> Point,
        t0: f64,
        t1: f64,
        f0: Point,
        f1: Point,
        tol: f64,
        depth: u32,
        out: &mut Vec<Point>,
    ) {
        let dt = t1 - t0;
        let probe = |k: f64| self.apply(curve(t0 + dt * k));
        let fm = probe(0.5);
        let flat = depth >= MAX_DEPTH
            || !(f0.is_finite() && f1.is_finite() && fm.is_finite())
            || (chord_dist(fm, f0, f1) <= tol
                && chord_dist(probe(0.25), f0, f1) <= tol
                && chord_dist(probe(0.75), f0, f1) <= tol);
        if flat {
            out.push(f1);
            return;
        }
        let tm = t0 + dt * 0.5;
        self.subdivide(curve, t0, tm, f0, fm, tol, depth + 1, out);
        self.subdivide(curve, tm, t1, fm, f1, tol, depth + 1, out);
    }
}

/// Distance from `p` to segment `a`–`b`.
fn chord_dist(p: Point, a: Point, b: Point) -> f64 {
    crate::polyline::dist_point_segment(p, a, b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arch() -> ([Point; 4], [Point; 4]) {
        (
            [
                Point::new(0.0, 0.0),
                Point::new(1.0 / 3.0, -0.4),
                Point::new(2.0 / 3.0, -0.4),
                Point::new(1.0, 0.0),
            ],
            [
                Point::new(0.0, 1.0),
                Point::new(1.0 / 3.0, 0.6),
                Point::new(2.0 / 3.0, 0.6),
                Point::new(1.0, 1.0),
            ],
        )
    }

    #[test]
    fn identity_maps_points_onto_themselves() {
        let (t, b) = (identity_edge(0.0), identity_edge(1.0));
        assert!(is_identity(&t, &b));
        let m = EnvelopeMap::new(t, b, Rect::from_xywh(-5.0, 2.0, 40.0, 10.0)).unwrap();
        for p in [Point::new(-5.0, 2.0), Point::new(12.3, 7.7), Point::new(35.0, 12.0)] {
            assert!(m.apply(p).dist(p) < 1e-9, "{p:?}");
        }
        let (at, ab) = arch();
        assert!(!is_identity(&at, &ab));
    }

    #[test]
    fn corners_of_the_frame_follow_the_curve_ends() {
        let (t, b) = arch();
        let frame = Rect::from_xywh(10.0, 20.0, 100.0, 30.0);
        let m = EnvelopeMap::new(t, b, frame).unwrap();
        assert!(m.apply(Point::new(10.0, 20.0)).dist(Point::new(10.0, 20.0)) < 1e-9);
        assert!(m.apply(Point::new(110.0, 50.0)).dist(Point::new(110.0, 50.0)) < 1e-9);
        // Top middle rises by 0.75 · 0.4 · height (Bézier at u = ½).
        let top_mid = m.apply(Point::new(60.0, 20.0));
        assert!((top_mid.y - (20.0 - 0.3 * 30.0)).abs() < 1e-9, "{top_mid:?}");
        assert!((top_mid.x - 60.0).abs() < 1e-9);
    }

    #[test]
    fn straight_lines_become_smooth_curves_within_tolerance() {
        let (t, b) = arch();
        let frame = Rect::from_xywh(0.0, 0.0, 100.0, 20.0);
        let m = EnvelopeMap::new(t, b, frame).unwrap();
        let path = Path::polyline(&[Point::new(0.0, 10.0), Point::new(100.0, 10.0)], false);
        let w = m.warp_path(&path, WARP_TOLERANCE_MM);
        let pts: Vec<Point> = w.subpaths[0].nodes.iter().map(|n| n.p).collect();
        assert!(pts.len() > 10, "subdivided: {}", pts.len());
        assert_eq!(pts[0], m.apply(Point::new(0.0, 10.0)));
        assert_eq!(*pts.last().unwrap(), m.apply(Point::new(100.0, 10.0)));
        // Dense samples of the exact warped line stay within the tolerance of the polyline.
        for k in 0..=1000 {
            let exact = m.apply(Point::new(k as f64 * 0.1, 10.0));
            let d = crate::polyline::dist_point_polyline(exact, &pts, false);
            assert!(d <= WARP_TOLERANCE_MM + 1e-9, "{k}: {d}");
        }
    }

    #[test]
    fn closed_paths_stay_closed_and_keep_their_nodes() {
        let (t, b) = arch();
        let path = Path::rect(0.0, 0.0, 50.0, 10.0);
        let m = EnvelopeMap::new(t, b, Rect::from_xywh(0.0, 0.0, 50.0, 10.0)).unwrap();
        let w = m.warp_path(&path, WARP_TOLERANCE_MM);
        let sp = &w.subpaths[0];
        assert!(sp.closed);
        assert_ne!(sp.nodes.first().unwrap().p, sp.nodes.last().unwrap().p);
        for n in &path.subpaths[0].nodes {
            let q = m.apply(n.p);
            assert!(sp.nodes.iter().any(|m| m.p == q), "node {q:?} kept");
        }
        let ring = m.warp_polyline(
            &[Point::new(0.0, 0.0), Point::new(50.0, 0.0), Point::new(50.0, 10.0)],
            true,
            0.05,
        );
        assert!(ring.len() > 3 && ring[0] != *ring.last().unwrap());
    }

    #[test]
    fn curves_are_warped_too() {
        let (t, b) = arch();
        let path = Path::ellipse(25.0, 5.0, 25.0, 5.0);
        let m = EnvelopeMap::new(t, b, Rect::from_xywh(0.0, 0.0, 50.0, 10.0)).unwrap();
        let w = m.warp_path(&path, WARP_TOLERANCE_MM);
        let pts: Vec<Point> = w.subpaths[0].nodes.iter().map(|n| n.p).collect();
        for k in 0..400 {
            let a = k as f64 / 400.0 * std::f64::consts::TAU;
            let exact = m.apply(Point::new(25.0 + 25.0 * a.cos(), 5.0 + 5.0 * a.sin()));
            // Ellipse Béziers are within ~0.03 % of the true ellipse; allow for that.
            let d = crate::polyline::dist_point_polyline(exact, &pts, true);
            assert!(d <= WARP_TOLERANCE_MM + 0.02, "{k}: {d}");
        }
    }

    #[test]
    fn degenerate_frames() {
        let (t, b) = arch();
        assert!(EnvelopeMap::new(t, b, Rect::EMPTY).is_none());
        assert!(EnvelopeMap::new(t, b, Rect::from_xywh(1.0, 1.0, 0.0, 0.0)).is_none());
        let mut bad = t;
        bad[1].x = f64::NAN;
        assert!(EnvelopeMap::new(bad, b, Rect::from_xywh(0.0, 0.0, 1.0, 1.0)).is_none());
        // A horizontal line still bends: the frame gets the line's length as height.
        let m = EnvelopeMap::new(t, b, Rect::from_xywh(0.0, 5.0, 40.0, 0.0)).unwrap();
        assert!((m.frame().height() - 40.0).abs() < 1e-9);
        let mid = m.apply(Point::new(20.0, 5.0));
        let ends = m.apply(Point::new(0.0, 5.0));
        assert!(mid.y < ends.y - 1.0, "middle rises: {mid:?} vs {ends:?}");
    }

    #[test]
    fn empty_and_single_point_inputs() {
        let (t, b) = arch();
        let m = EnvelopeMap::new(t, b, Rect::from_xywh(0.0, 0.0, 10.0, 10.0)).unwrap();
        assert!(m.warp_polyline(&[], false, 0.05).is_empty());
        assert_eq!(m.warp_polyline(&[Point::new(5.0, 5.0)], false, 0.05).len(), 1);
        let p = Path { subpaths: vec![SubPath { nodes: vec![], closed: true }] };
        assert!(m.warp_path(&p, 0.05).subpaths[0].nodes.is_empty());
    }
}
