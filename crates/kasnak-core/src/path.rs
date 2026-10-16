//! Editable vector paths.
//!
//! Paths use an editor-friendly *node* representation (like most vector editors): each node
//! has a position and optional incoming/outgoing Bezier handles (absolute coordinates).
//! The segment between node `i` and node `i+1` is a cubic Bezier
//! `(p_i, h_out_i or p_i, h_in_{i+1} or p_{i+1}, p_{i+1})`; when both handles are absent it is
//! a straight line. A closed subpath also has a segment from the last node back to the first.

use crate::geom::{Affine, Point, Rect};
use serde::{Deserialize, Serialize};

/// How handles of a node behave when edited in the UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NodeKind {
    /// Handles move independently.
    #[default]
    Corner,
    /// Handles stay collinear.
    Smooth,
    /// Handles stay collinear and equal length.
    Symmetric,
}

/// One node of a subpath.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PathNode {
    /// Node position.
    pub p: Point,
    /// Incoming handle (absolute position), if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub h_in: Option<Point>,
    /// Outgoing handle (absolute position), if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub h_out: Option<Point>,
    #[serde(default)]
    pub kind: NodeKind,
}

impl PathNode {
    pub fn corner(p: Point) -> Self {
        PathNode { p, h_in: None, h_out: None, kind: NodeKind::Corner }
    }
}

/// A connected sequence of nodes, optionally closed.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SubPath {
    pub nodes: Vec<PathNode>,
    #[serde(default)]
    pub closed: bool,
}

/// A flattened subpath: straight line segments only.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Polyline {
    pub points: Vec<Point>,
    /// If true, there is an implicit segment from the last point back to the first.
    /// The first point is **not** repeated at the end.
    pub closed: bool,
}

impl Polyline {
    /// Total length including the closing segment.
    pub fn length(&self) -> f64 {
        let mut len: f64 = self.points.windows(2).map(|w| w[0].dist(w[1])).sum();
        if self.closed && self.points.len() > 1 {
            len += self.points[self.points.len() - 1].dist(self.points[0]);
        }
        len
    }

    /// Signed area (shoelace). Positive = clockwise on screen (Y down). Zero for open lines.
    pub fn signed_area(&self) -> f64 {
        if !self.closed || self.points.len() < 3 {
            return 0.0;
        }
        let n = self.points.len();
        let mut a = 0.0;
        for i in 0..n {
            let p = self.points[i];
            let q = self.points[(i + 1) % n];
            a += p.x * q.y - q.x * p.y;
        }
        a * 0.5
    }
}

/// A vector path made of one or more subpaths. For filled shapes, holes are subpaths
/// inside other subpaths (even-odd interpretation by default).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Path {
    pub subpaths: Vec<SubPath>,
}

/// Bezier circle approximation constant.
const KAPPA: f64 = 0.552_284_749_830_793_4;

impl Path {
    pub fn new() -> Self {
        Path::default()
    }

    /// Straight-line path through `points`.
    pub fn polyline(points: &[Point], closed: bool) -> Self {
        Path {
            subpaths: vec![SubPath {
                nodes: points.iter().copied().map(PathNode::corner).collect(),
                closed,
            }],
        }
    }

    /// Axis-aligned rectangle (clockwise on screen).
    pub fn rect(x: f64, y: f64, w: f64, h: f64) -> Self {
        Path::polyline(
            &[Point::new(x, y), Point::new(x + w, y), Point::new(x + w, y + h), Point::new(x, y + h)],
            true,
        )
    }

    /// Ellipse made of four cubic Beziers.
    pub fn ellipse(cx: f64, cy: f64, rx: f64, ry: f64) -> Self {
        let kx = rx * KAPPA;
        let ky = ry * KAPPA;
        let n = |p: Point, hin: Point, hout: Point| PathNode {
            p,
            h_in: Some(hin),
            h_out: Some(hout),
            kind: NodeKind::Symmetric,
        };
        let right = Point::new(cx + rx, cy);
        let bottom = Point::new(cx, cy + ry);
        let left = Point::new(cx - rx, cy);
        let top = Point::new(cx, cy - ry);
        Path {
            subpaths: vec![SubPath {
                nodes: vec![
                    n(right, Point::new(cx + rx, cy - ky), Point::new(cx + rx, cy + ky)),
                    n(bottom, Point::new(cx + kx, cy + ry), Point::new(cx - kx, cy + ry)),
                    n(left, Point::new(cx - rx, cy + ky), Point::new(cx - rx, cy - ky)),
                    n(top, Point::new(cx - kx, cy - ry), Point::new(cx + kx, cy - ry)),
                ],
                closed: true,
            }],
        }
    }

    /// True if the path has at least one subpath and all subpaths are closed.
    pub fn is_closed(&self) -> bool {
        !self.subpaths.is_empty() && self.subpaths.iter().all(|s| s.closed)
    }

    pub fn is_empty(&self) -> bool {
        self.subpaths.iter().all(|s| s.nodes.is_empty())
    }

    /// Apply an affine transform to every node and handle.
    pub fn transform(&self, t: &Affine) -> Path {
        Path {
            subpaths: self
                .subpaths
                .iter()
                .map(|s| SubPath {
                    nodes: s
                        .nodes
                        .iter()
                        .map(|n| PathNode {
                            p: t.apply(n.p),
                            h_in: n.h_in.map(|h| t.apply(h)),
                            h_out: n.h_out.map(|h| t.apply(h)),
                            kind: n.kind,
                        })
                        .collect(),
                    closed: s.closed,
                })
                .collect(),
        }
    }

    /// Iterate over every segment as cubic control points `(p0, c1, c2, p1, is_line)`.
    pub fn segments(&self) -> impl Iterator<Item = (Point, Point, Point, Point, bool)> + '_ {
        self.subpaths.iter().flat_map(|s| {
            let n = s.nodes.len();
            let count = if s.closed && n > 1 { n } else { n.saturating_sub(1) };
            (0..count).map(move |i| {
                let a = &s.nodes[i];
                let b = &s.nodes[(i + 1) % n];
                let c1 = a.h_out.unwrap_or(a.p);
                let c2 = b.h_in.unwrap_or(b.p);
                let is_line = a.h_out.is_none() && b.h_in.is_none();
                (a.p, c1, c2, b.p, is_line)
            })
        })
    }

    /// Flatten each subpath into a polyline. `tolerance` is the maximum distance (mm)
    /// between the curve and its approximation (0.02 is a good default for stitching).
    pub fn flatten(&self, tolerance: f64) -> Vec<Polyline> {
        let tol = tolerance.max(1e-4);
        self.subpaths
            .iter()
            .filter(|s| !s.nodes.is_empty())
            .map(|s| {
                let mut pts = vec![s.nodes[0].p];
                let n = s.nodes.len();
                let count = if s.closed && n > 1 { n } else { n - 1 };
                for i in 0..count {
                    let a = &s.nodes[i];
                    let b = &s.nodes[(i + 1) % n];
                    if a.h_out.is_none() && b.h_in.is_none() {
                        pts.push(b.p);
                    } else {
                        flatten_cubic(
                            a.p,
                            a.h_out.unwrap_or(a.p),
                            b.h_in.unwrap_or(b.p),
                            b.p,
                            tol,
                            0,
                            &mut pts,
                        );
                    }
                }
                if s.closed && pts.len() > 1 && pts[0].dist(pts[pts.len() - 1]) < 1e-9 {
                    pts.pop();
                }
                // Remove consecutive duplicates.
                pts.dedup_by(|a, b| a.dist(*b) < 1e-9);
                Polyline { points: pts, closed: s.closed }
            })
            .collect()
    }

    /// Bounding box of the flattened path.
    pub fn bounds(&self) -> Rect {
        Rect::from_points(self.flatten(0.05).into_iter().flat_map(|p| p.points))
    }
}

fn flatten_cubic(p0: Point, c1: Point, c2: Point, p1: Point, tol: f64, depth: u32, out: &mut Vec<Point>) {
    // Flatness: max distance of control points from the chord.
    let d = p1 - p0;
    let len = d.length();
    let flat = if len < 1e-12 {
        c1.dist(p0).max(c2.dist(p0))
    } else {
        ((c1 - p0).cross(d).abs()).max((c2 - p0).cross(d).abs()) / len
    };
    if flat <= tol || depth >= 18 {
        out.push(p1);
        return;
    }
    // de Casteljau split at t = 0.5
    let p01 = p0.lerp(c1, 0.5);
    let p12 = c1.lerp(c2, 0.5);
    let p23 = c2.lerp(p1, 0.5);
    let p012 = p01.lerp(p12, 0.5);
    let p123 = p12.lerp(p23, 0.5);
    let mid = p012.lerp(p123, 0.5);
    flatten_cubic(p0, p01, p012, mid, tol, depth + 1, out);
    flatten_cubic(mid, p123, p23, p1, tol, depth + 1, out);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rect_flattens_to_four_points() {
        let p = Path::rect(0.0, 0.0, 10.0, 5.0);
        let f = p.flatten(0.02);
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].points.len(), 4);
        assert!(f[0].closed);
        assert!((f[0].length() - 30.0).abs() < 1e-9);
    }

    #[test]
    fn ellipse_is_close_to_circle() {
        let p = Path::ellipse(0.0, 0.0, 10.0, 10.0);
        let f = p.flatten(0.01);
        for pt in &f[0].points {
            assert!((pt.length() - 10.0).abs() < 0.05, "{pt:?}");
        }
        let b = p.bounds();
        assert!((b.width() - 20.0).abs() < 0.05);
    }
}
