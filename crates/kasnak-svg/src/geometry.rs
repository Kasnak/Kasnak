//! Polygon helpers used to analyse filled shapes: rings, containment, fill-rule resolution
//! and area moments.

use kasnak_core::{Point, Rect};

/// A closed polygon (flattened subpath).
#[derive(Debug, Clone)]
pub(crate) struct Ring {
    pub pts: Vec<Point>,
    /// Signed area (positive = clockwise on screen, Y down).
    pub area: f64,
    pub perimeter: f64,
    pub bbox: Rect,
}

impl Ring {
    pub fn new(pts: Vec<Point>) -> Ring {
        let n = pts.len();
        let mut area = 0.0;
        let mut perimeter = 0.0;
        for i in 0..n {
            let p = pts[i];
            let q = pts[(i + 1) % n];
            area += p.x * q.y - q.x * p.y;
            perimeter += p.dist(q);
        }
        let bbox = Rect::from_points(pts.iter().copied());
        Ring { pts, area: area * 0.5, perimeter, bbox }
    }

    /// Even-odd point-in-polygon test (ray casting).
    pub fn contains(&self, p: Point) -> bool {
        if !self.bbox.contains(p) {
            return false;
        }
        let n = self.pts.len();
        let mut inside = false;
        let mut j = n - 1;
        for i in 0..n {
            let (a, b) = (self.pts[i], self.pts[j]);
            if (a.y > p.y) != (b.y > p.y) {
                let x = a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x);
                if p.x < x {
                    inside = !inside;
                }
            }
            j = i;
        }
        inside
    }

    /// Up to `max` vertices spread evenly over the ring.
    fn samples(&self, max: usize) -> impl Iterator<Item = Point> + '_ {
        let n = self.pts.len();
        let step = n.div_ceil(max).max(1);
        self.pts.iter().step_by(step).copied()
    }

    fn sign(&self) -> i32 {
        if self.area >= 0.0 { 1 } else { -1 }
    }
}

fn bbox_contains(outer: &Rect, inner: &Rect) -> bool {
    inner.min.x >= outer.min.x
        && inner.min.y >= outer.min.y
        && inner.max.x <= outer.max.x
        && inner.max.y <= outer.max.y
}

fn bbox_overlaps(a: &Rect, b: &Rect) -> bool {
    a.min.x <= b.max.x && b.min.x <= a.max.x && a.min.y <= b.max.y && b.min.y <= a.max.y
}

/// Number of sample vertices used for containment tests.
const SAMPLES: usize = 64;

/// How many sample vertices of `a` lie inside / outside `b`.
fn count_inside(a: &Ring, b: &Ring) -> (usize, usize) {
    let (mut inside, mut outside) = (0, 0);
    for p in a.samples(SAMPLES) {
        if b.contains(p) {
            inside += 1;
        } else {
            outside += 1;
        }
    }
    (inside, outside)
}

/// Containment structure of a set of rings.
#[derive(Debug, Clone, Default)]
pub(crate) struct Nesting {
    /// `containers[i]` = indices of rings that contain ring `i`.
    pub containers: Vec<Vec<usize>>,
    /// Pairs of rings whose outlines cross each other.
    pub crossing: Vec<(usize, usize)>,
}

/// Analyse which rings contain which (by sample vertices; rings are assumed not to cross —
/// crossing pairs are reported separately).
pub(crate) fn nesting(rings: &[Ring]) -> Nesting {
    let n = rings.len();
    let mut out = Nesting { containers: vec![Vec::new(); n], crossing: Vec::new() };
    for i in 0..n {
        for j in i + 1..n {
            let (a, b) = (&rings[i], &rings[j]);
            if !bbox_overlaps(&a.bbox, &b.bbox) {
                continue;
            }
            let (a_in, a_out) = count_inside(a, b);
            let (b_in, b_out) = count_inside(b, a);
            let a_partial = a_in > 0 && a_out > 0;
            let b_partial = b_in > 0 && b_out > 0;
            if a_partial || b_partial {
                out.crossing.push((i, j));
            } else if a_in > 0 && bbox_contains(&b.bbox, &a.bbox) {
                out.containers[i].push(j);
            } else if b_in > 0 && bbox_contains(&a.bbox, &b.bbox) {
                out.containers[j].push(i);
            } else if a_in > 0 || b_in > 0 {
                out.crossing.push((i, j));
            }
        }
    }
    out
}

/// Which rings are real boundaries under the **nonzero** fill rule (for non-crossing rings).
///
/// Just inside ring `i` the winding number is the sum of the orientations of all rings that
/// contain it plus its own; just outside it lacks its own. The ring is a boundary only if
/// exactly one of the two sides is filled. Keeping only boundary rings makes the even-odd
/// interpretation of the result equal to the nonzero interpretation of the input.
pub(crate) fn nonzero_boundaries(rings: &[Ring], nest: &Nesting) -> Vec<bool> {
    (0..rings.len())
        .map(|i| {
            let w_in: i32 =
                rings[i].sign() + nest.containers[i].iter().map(|&j| rings[j].sign()).sum::<i32>();
            let w_out = w_in - rings[i].sign();
            (w_in != 0) != (w_out != 0)
        })
        .collect()
}

/// True if two kept rings with the same orientation cross: their overlap is filled under
/// nonzero but would become a hole under even-odd.
pub(crate) fn has_same_direction_overlap(rings: &[Ring], nest: &Nesting, keep: &[bool]) -> bool {
    nest.crossing.iter().any(|&(i, j)| keep[i] && keep[j] && rings[i].sign() == rings[j].sign())
}

/// Depth of each kept ring among the kept rings (0 = outermost).
pub(crate) fn depths(nest: &Nesting, keep: &[bool]) -> Vec<usize> {
    nest.containers.iter().map(|c| c.iter().filter(|&&j| keep[j]).count()).collect()
}

/// Group kept rings into islands: each even-depth ring with the odd-depth rings directly
/// inside it (its holes).
pub(crate) fn islands(rings: &[Ring], nest: &Nesting, keep: &[bool], depth: &[usize]) -> Vec<Vec<usize>> {
    let mut groups: Vec<Vec<usize>> = Vec::new();
    let mut group_of = vec![usize::MAX; rings.len()];
    for i in 0..rings.len() {
        if keep[i] && depth[i].is_multiple_of(2) {
            group_of[i] = groups.len();
            groups.push(vec![i]);
        }
    }
    for i in 0..rings.len() {
        if !keep[i] || depth[i].is_multiple_of(2) {
            continue;
        }
        // Parent: the containing kept ring one level up (smallest such ring).
        let parent = nest.containers[i]
            .iter()
            .copied()
            .filter(|&j| keep[j] && depth[j] + 1 == depth[i])
            .min_by(|&a, &b| rings[a].area.abs().total_cmp(&rings[b].area.abs()));
        match parent.map(|p| group_of[p]) {
            Some(g) if g != usize::MAX => groups[g].push(i),
            _ => {
                groups.push(vec![i]);
            }
        }
    }
    groups
}

/// Area moments of a region made of rings (`factor` = +1 for outer rings, −1 for holes).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Moments {
    /// Net area (mm²).
    pub area: f64,
    /// Centroid.
    pub centroid: Point,
    /// Variances and covariance of the area distribution.
    pub var_x: f64,
    pub var_y: f64,
    pub cov_xy: f64,
}

impl Moments {
    /// Direction of the long axis in degrees (`atan2(dy, dx)` in Y-down coordinates, so
    /// positive = clockwise on screen) and the ratio of the principal axis lengths (≥ 1).
    pub fn principal_axis(&self) -> (f64, f64) {
        let angle = 0.5 * (2.0 * self.cov_xy).atan2(self.var_x - self.var_y);
        let mean = 0.5 * (self.var_x + self.var_y);
        let d = (0.25 * (self.var_x - self.var_y).powi(2) + self.cov_xy * self.cov_xy).sqrt();
        let (l1, l2) = (mean + d, (mean - d).max(1e-12));
        (angle.to_degrees(), (l1 / l2).max(1.0).sqrt())
    }
}

/// Moments of a region given as rings with ±1 factors (holes −1). `None` for empty regions.
pub(crate) fn moments(parts: &[(&Ring, f64)]) -> Option<Moments> {
    // Shift coordinates near the origin for numerical stability.
    let origin = parts.first()?.0.bbox.center();
    let (mut a, mut sx, mut sy, mut sxx, mut syy, mut sxy) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    for (ring, factor) in parts {
        // Orient every ring positively, then apply the outer/hole factor.
        let f = factor * if ring.area >= 0.0 { 1.0 } else { -1.0 };
        let n = ring.pts.len();
        for i in 0..n {
            let p = ring.pts[i] - origin;
            let q = ring.pts[(i + 1) % n] - origin;
            let c = p.x * q.y - q.x * p.y;
            a += f * c / 2.0;
            sx += f * (p.x + q.x) * c / 6.0;
            sy += f * (p.y + q.y) * c / 6.0;
            sxx += f * (p.x * p.x + p.x * q.x + q.x * q.x) * c / 12.0;
            syy += f * (p.y * p.y + p.y * q.y + q.y * q.y) * c / 12.0;
            sxy += f * (p.x * q.y + 2.0 * p.x * p.y + 2.0 * q.x * q.y + q.x * p.y) * c / 24.0;
        }
    }
    if a.abs() < 1e-12 || !a.is_finite() {
        return None;
    }
    let (cx, cy) = (sx / a, sy / a);
    Some(Moments {
        area: a.abs(),
        centroid: Point::new(cx + origin.x, cy + origin.y),
        var_x: sxx / a - cx * cx,
        var_y: syy / a - cy * cy,
        cov_xy: sxy / a - cx * cy,
    })
}

/// Distance from `p` to the nearest edge of `ring`.
fn distance_to_edges(ring: &Ring, p: Point) -> f64 {
    let n = ring.pts.len();
    let mut best = f64::INFINITY;
    for i in 0..n {
        let a = ring.pts[i];
        let b = ring.pts[(i + 1) % n];
        let ab = b - a;
        let len2 = ab.dot(ab);
        let t = if len2 > 0.0 { ((p - a).dot(ab) / len2).clamp(0.0, 1.0) } else { 0.0 };
        best = best.min(p.dist_sq(a + ab * t));
    }
    best.sqrt()
}

/// Approximate radius of the largest circle inside `ring` (grid search with local
/// refinement; `resolution` is the grid spacing in mm, coarsened to at most ~4000 samples).
pub(crate) fn max_inscribed_radius(ring: &Ring, resolution: f64) -> f64 {
    let b = ring.bbox;
    if b.is_empty() || ring.pts.len() < 3 {
        return 0.0;
    }
    let area = b.width() * b.height();
    let step = resolution.max((area / 4000.0).sqrt()).max(1e-3);
    let (mut best, mut best_p) = (0.0f64, b.center());
    let mut y = b.min.y + step / 2.0;
    while y < b.max.y {
        let mut x = b.min.x + step / 2.0;
        while x < b.max.x {
            let p = Point::new(x, y);
            if ring.contains(p) {
                let d = distance_to_edges(ring, p);
                if d > best {
                    best = d;
                    best_p = p;
                }
            }
            x += step;
        }
        y += step;
    }
    // Hill-climb around the best sample.
    let mut h = step / 2.0;
    for _ in 0..12 {
        let mut improved = false;
        for (dx, dy) in [(h, 0.0), (-h, 0.0), (0.0, h), (0.0, -h), (h, h), (-h, -h), (h, -h), (-h, h)] {
            let p = Point::new(best_p.x + dx, best_p.y + dy);
            if ring.contains(p) {
                let d = distance_to_edges(ring, p);
                if d > best {
                    best = d;
                    best_p = p;
                    improved = true;
                }
            }
        }
        if !improved {
            h /= 2.0;
        }
    }
    best
}

/// Width and length of the rectangle with the same area and perimeter, if one exists
/// (`None` for compact shapes such as circles and squares-ish blobs where no thin rectangle
/// matches). For a thin stroke-like region of any curvature this is ≈ its stroke width and
/// centre-line length.
pub(crate) fn equivalent_rectangle(area: f64, perimeter: f64) -> Option<(f64, f64)> {
    let half = perimeter / 2.0;
    let disc = half * half - 4.0 * area;
    if disc < 0.0 || area <= 0.0 {
        return None;
    }
    let w = (half - disc.sqrt()) / 2.0;
    let l = half - w;
    (w > 0.0).then_some((w, l))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f64, y: f64, w: f64, h: f64, clockwise: bool) -> Ring {
        let mut pts =
            vec![Point::new(x, y), Point::new(x + w, y), Point::new(x + w, y + h), Point::new(x, y + h)];
        if !clockwise {
            pts.reverse();
        }
        Ring::new(pts)
    }

    #[test]
    fn ring_basics() {
        let r = rect(0.0, 0.0, 10.0, 5.0, true);
        assert_eq!(r.area, 50.0);
        assert_eq!(r.perimeter, 30.0);
        assert!(r.contains(Point::new(5.0, 2.5)));
        assert!(!r.contains(Point::new(11.0, 2.5)));
        assert_eq!(rect(0.0, 0.0, 10.0, 5.0, false).area, -50.0);
    }

    #[test]
    fn nonzero_same_direction_inner_ring_is_not_a_hole() {
        let rings = vec![rect(0.0, 0.0, 10.0, 10.0, true), rect(3.0, 3.0, 4.0, 4.0, true)];
        let nest = nesting(&rings);
        assert_eq!(nest.containers[1], vec![0]);
        assert_eq!(nonzero_boundaries(&rings, &nest), vec![true, false]);
        // Opposite direction: a real hole.
        let rings = vec![rect(0.0, 0.0, 10.0, 10.0, true), rect(3.0, 3.0, 4.0, 4.0, false)];
        assert_eq!(nonzero_boundaries(&rings, &nesting(&rings)), vec![true, true]);
    }

    #[test]
    fn crossing_and_islands() {
        let rings = vec![rect(0.0, 0.0, 10.0, 10.0, true), rect(5.0, 5.0, 10.0, 10.0, true)];
        let nest = nesting(&rings);
        assert_eq!(nest.crossing, vec![(0, 1)]);
        let keep = vec![true, true];
        assert!(has_same_direction_overlap(&rings, &nest, &keep));
        let d = depths(&nest, &keep);
        assert_eq!(islands(&rings, &nest, &keep, &d), vec![vec![0], vec![1]]);

        // Outer with hole and an island inside the hole.
        let rings = vec![
            rect(0.0, 0.0, 30.0, 30.0, true),
            rect(5.0, 5.0, 20.0, 20.0, false),
            rect(10.0, 10.0, 10.0, 10.0, true),
        ];
        let nest = nesting(&rings);
        let keep = vec![true; 3];
        let d = depths(&nest, &keep);
        assert_eq!(d, vec![0, 1, 2]);
        assert_eq!(islands(&rings, &nest, &keep, &d), vec![vec![0, 1], vec![2]]);
    }

    #[test]
    fn moments_of_rectangles() {
        let r = rect(0.0, 0.0, 20.0, 2.0, true);
        let m = moments(&[(&r, 1.0)]).unwrap();
        assert!((m.area - 40.0).abs() < 1e-9);
        assert!(m.centroid.dist(Point::new(10.0, 1.0)) < 1e-9);
        assert!((m.var_x - 400.0 / 12.0).abs() < 1e-9);
        let (angle, ratio) = m.principal_axis();
        assert!(angle.abs() < 1e-6, "{angle}");
        assert!((ratio - 10.0).abs() < 1e-6, "{ratio}");

        // Rotated 30° (clockwise on screen).
        let (s, c) = 30f64.to_radians().sin_cos();
        let pts = r.pts.iter().map(|p| Point::new(p.x * c - p.y * s, p.x * s + p.y * c)).collect();
        let (angle, _) = moments(&[(&Ring::new(pts), 1.0)]).unwrap().principal_axis();
        assert!((angle - 30.0).abs() < 1e-6, "{angle}");

        // A hole reduces the area.
        let outer = rect(0.0, 0.0, 10.0, 10.0, true);
        let hole = rect(2.0, 2.0, 6.0, 6.0, true);
        let m = moments(&[(&outer, 1.0), (&hole, -1.0)]).unwrap();
        assert!((m.area - 64.0).abs() < 1e-9);
        assert!(m.centroid.dist(Point::new(5.0, 5.0)) < 1e-9);
    }

    #[test]
    fn equivalent_rectangles() {
        let (w, l) = equivalent_rectangle(30.0, 2.0 * (3.0 + 10.0)).unwrap();
        assert!((w - 3.0).abs() < 1e-9 && (l - 10.0).abs() < 1e-9);
        let (w, l) = equivalent_rectangle(100.0, 40.0).unwrap(); // square
        assert!((w - 10.0).abs() < 1e-9 && (l - 10.0).abs() < 1e-9);
        let r = 5.0f64;
        assert!(equivalent_rectangle(std::f64::consts::PI * r * r, std::f64::consts::TAU * r).is_none());
    }
}
