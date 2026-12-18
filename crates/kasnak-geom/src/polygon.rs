//! Polygons with holes.
//!
//! Winding convention (normalised by every constructor in this crate): **outer rings have a
//! positive** [`signed_area`](crate::polyline::signed_area) (clockwise on screen with Y down),
//! **holes are negative**. Rings never repeat their first point.

use kasnak_core::fmath::KMath as _;
use crate::polyline::{self, Projection};
use kasnak_core::{Affine, Path, Point, Polyline, Rect};

/// Largest accepted absolute coordinate (mm). Points beyond it are treated as invalid.
pub const MAX_COORD: f64 = 1.0e7;

/// A polygon: one outer ring and any number of holes.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Polygon {
    /// Outer boundary (positive signed area).
    pub outer: Vec<Point>,
    /// Holes (negative signed area), each strictly inside `outer`.
    pub holes: Vec<Vec<Point>>,
}

impl Polygon {
    /// Polygon from rings as given (call [`Polygon::normalize_winding`] if unsure).
    pub fn new(outer: Vec<Point>, holes: Vec<Vec<Point>>) -> Self {
        Polygon { outer, holes }
    }

    /// Polygon without holes, winding normalised.
    pub fn from_ring(ring: Vec<Point>) -> Self {
        let mut p = Polygon { outer: ring, holes: Vec::new() };
        p.normalize_winding();
        p
    }

    /// All rings: outer first, then holes.
    pub fn rings(&self) -> impl Iterator<Item = &[Point]> + '_ {
        std::iter::once(self.outer.as_slice()).chain(self.holes.iter().map(|h| h.as_slice()))
    }

    /// Number of vertices in all rings.
    pub fn vertex_count(&self) -> usize {
        self.rings().map(|r| r.len()).sum()
    }

    /// Make the outer ring positive and holes negative.
    pub fn normalize_winding(&mut self) {
        if polyline::signed_area(&self.outer) < 0.0 {
            self.outer.reverse();
        }
        for h in &mut self.holes {
            if polyline::signed_area(h) > 0.0 {
                h.reverse();
            }
        }
    }

    /// Net area (outer minus holes), always ≥ 0 for valid polygons.
    pub fn area(&self) -> f64 {
        polyline::signed_area(&self.outer).abs()
            - self.holes.iter().map(|h| polyline::signed_area(h).abs()).sum::<f64>()
    }

    /// Total boundary length (outer + holes).
    pub fn perimeter(&self) -> f64 {
        self.rings().map(polyline::ring_length).sum()
    }

    /// Bounding box (of the outer ring).
    pub fn bounds(&self) -> Rect {
        polyline::bounds(&self.outer)
    }

    /// Even-odd point-in-polygon test over all rings. Points exactly on the boundary may
    /// go either way.
    pub fn contains(&self, p: Point) -> bool {
        let mut inside = false;
        for r in self.rings() {
            if point_in_ring(r, p) {
                inside = !inside;
            }
        }
        inside
    }

    /// Closest boundary point: `(ring index, projection)`; ring 0 is the outer ring.
    pub fn closest_boundary_point(&self, p: Point) -> Option<(usize, Projection)> {
        let mut best: Option<(usize, Projection)> = None;
        for (i, r) in self.rings().enumerate() {
            if let Some(pr) = polyline::project(p, r, true)
                && best.is_none_or(|(_, b)| pr.dist < b.dist)
            {
                best = Some((i, pr));
            }
        }
        best
    }

    /// Distance from `p` to the boundary (`f64::INFINITY` for an empty polygon).
    pub fn boundary_distance(&self, p: Point) -> f64 {
        self.closest_boundary_point(p).map_or(f64::INFINITY, |(_, pr)| pr.dist)
    }

    /// Apply an affine transform (winding re-normalised, so mirroring is fine).
    pub fn transformed(&self, t: &Affine) -> Polygon {
        let mut p = Polygon {
            outer: self.outer.iter().map(|q| t.apply(*q)).collect(),
            holes: self.holes.iter().map(|h| h.iter().map(|q| t.apply(*q)).collect()).collect(),
        };
        p.normalize_winding();
        p
    }

    /// Rotate around the origin by `angle` radians (positive = clockwise on screen).
    pub fn rotated(&self, angle: f64) -> Polygon {
        let (s, c) = angle.k_sin_cos();
        let rot = |q: &Point| Point::new(q.x * c - q.y * s, q.x * s + q.y * c);
        Polygon {
            outer: self.outer.iter().map(rot).collect(),
            holes: self.holes.iter().map(|h| h.iter().map(rot).collect()).collect(),
        }
    }

    /// True if every coordinate is finite and within [`MAX_COORD`].
    pub fn is_valid_range(&self) -> bool {
        self.rings().all(|r| r.iter().all(|p| valid_point(*p)))
    }
}

/// True if `p` is finite and within [`MAX_COORD`].
pub fn valid_point(p: Point) -> bool {
    p.is_finite() && p.x.abs() <= MAX_COORD && p.y.abs() <= MAX_COORD
}

/// Crossing-number point-in-ring test (half-open rule, so shared vertices count once).
pub fn point_in_ring(ring: &[Point], p: Point) -> bool {
    let n = ring.len();
    if n < 3 {
        return false;
    }
    let mut inside = false;
    let mut j = n - 1;
    for i in 0..n {
        let a = ring[i];
        let b = ring[j];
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

/// Build valid polygons from arbitrary rings using the **even-odd** rule: nested rings
/// alternate between outer boundaries and holes, self-intersections are resolved
/// (a bow-tie becomes two triangles), degenerate rings are dropped.
pub fn polygons_from_rings(rings: &[Vec<Point>]) -> Vec<Polygon> {
    crate::boolean::simplify_rings(rings, crate::boolean::FillRule::EvenOdd)
}

/// [`polygons_from_rings`] for flattened polylines; every polyline is treated as closed.
pub fn polygons_from_polylines(polys: &[Polyline]) -> Vec<Polygon> {
    let rings: Vec<Vec<Point>> = polys.iter().map(|p| p.points.clone()).collect();
    polygons_from_rings(&rings)
}

/// Polygons from the **closed** subpaths of a path (flattened with `tolerance` mm), even-odd.
pub fn polygons_from_path(path: &Path, tolerance: f64) -> Vec<Polygon> {
    let rings: Vec<Vec<Point>> =
        path.flatten(tolerance).into_iter().filter(|p| p.closed).map(|p| p.points).collect();
    polygons_from_rings(&rings)
}

/// Bounding-box grid over a set of polygons for fast containment queries (the free
/// function [`contains`] is linear in the number of polygons).
#[derive(Debug, Clone, Default)]
pub struct PolygonIndex {
    origin: Point,
    cell: f64,
    nx: usize,
    ny: usize,
    cells: Vec<Vec<u32>>,
    bounds: Vec<Rect>,
}

impl PolygonIndex {
    /// Index the bounding boxes of `polys` (the same slice must be passed to `contains`).
    pub fn new(polys: &[Polygon]) -> Self {
        let bounds: Vec<Rect> = polys.iter().map(|p| p.bounds()).collect();
        let all = bounds.iter().fold(Rect::EMPTY, |r, b| r.union(b));
        if all.is_empty() || !all.min.is_finite() || !all.max.is_finite() {
            return PolygonIndex { bounds, ..Default::default() };
        }
        let w = all.width().max(1e-9);
        let h = all.height().max(1e-9);
        let n = polys.len().max(1) as f64;
        let mut cell = (w * h / n).sqrt().max(1e-6);
        cell = cell.max(w / 256.0).max(h / 256.0);
        let nx = ((w / cell).floor() as usize + 1).min(256);
        let ny = ((h / cell).floor() as usize + 1).min(256);
        let mut cells = vec![Vec::new(); nx * ny];
        for (i, b) in bounds.iter().enumerate() {
            if b.is_empty() {
                continue;
            }
            let x0 = (((b.min.x - all.min.x) / cell).floor() as usize).min(nx - 1);
            let x1 = (((b.max.x - all.min.x) / cell).floor() as usize).min(nx - 1);
            let y0 = (((b.min.y - all.min.y) / cell).floor() as usize).min(ny - 1);
            let y1 = (((b.max.y - all.min.y) / cell).floor() as usize).min(ny - 1);
            for y in y0..=y1 {
                for x in x0..=x1 {
                    cells[y * nx + x].push(i as u32);
                }
            }
        }
        PolygonIndex { origin: all.min, cell, nx, ny, cells, bounds }
    }

    /// Index of an indexed polygon containing `p` (the first found), if any.
    pub fn locate(&self, polys: &[Polygon], p: Point) -> Option<usize> {
        if self.cells.is_empty() || !p.is_finite() {
            return None;
        }
        let fx = ((p.x - self.origin.x) / self.cell).floor();
        let fy = ((p.y - self.origin.y) / self.cell).floor();
        if fx < 0.0 || fy < 0.0 || fx >= self.nx as f64 || fy >= self.ny as f64 {
            return None;
        }
        self.cells[fy as usize * self.nx + fx as usize]
            .iter()
            .map(|&i| i as usize)
            .find(|&i| self.bounds[i].contains(p) && polys.get(i).is_some_and(|poly| poly.contains(p)))
    }

    /// Even-odd containment over the indexed polygons.
    pub fn contains(&self, polys: &[Polygon], p: Point) -> bool {
        if self.cells.is_empty() || !p.is_finite() {
            return false;
        }
        let fx = ((p.x - self.origin.x) / self.cell).floor();
        let fy = ((p.y - self.origin.y) / self.cell).floor();
        if fx < 0.0 || fy < 0.0 || fx >= self.nx as f64 || fy >= self.ny as f64 {
            return false;
        }
        self.cells[fy as usize * self.nx + fx as usize].iter().any(|&i| {
            let i = i as usize;
            self.bounds[i].contains(p) && polys.get(i).is_some_and(|poly| poly.contains(p))
        })
    }
}

/// Even-odd containment over a set of polygons.
pub fn contains(polys: &[Polygon], p: Point) -> bool {
    polys.iter().any(|q| q.bounds().contains(p) && q.contains(p))
}

/// Sum of net areas.
pub fn area(polys: &[Polygon]) -> f64 {
    polys.iter().map(|p| p.area()).sum()
}

/// Sum of perimeters.
pub fn perimeter(polys: &[Polygon]) -> f64 {
    polys.iter().map(|p| p.perimeter()).sum()
}

/// Union of all bounding boxes.
pub fn bounds(polys: &[Polygon]) -> Rect {
    polys.iter().fold(Rect::EMPTY, |r, p| r.union(&p.bounds()))
}

/// Distance from `p` to the nearest boundary of any polygon.
pub fn boundary_distance(polys: &[Polygon], p: Point) -> f64 {
    polys.iter().map(|q| q.boundary_distance(p)).fold(f64::INFINITY, f64::min)
}

/// Rotate all polygons around the origin by `angle` radians.
pub fn rotate_polygons(polys: &[Polygon], angle: f64) -> Vec<Polygon> {
    polys.iter().map(|p| p.rotated(angle)).collect()
}

/// All rings of all polygons (outer and holes).
pub fn all_rings(polys: &[Polygon]) -> Vec<&[Point]> {
    polys.iter().flat_map(|p| p.rings()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    fn sq(x: f64, y: f64, s: f64) -> Vec<Point> {
        vec![p(x, y), p(x + s, y), p(x + s, y + s), p(x, y + s)]
    }

    #[test]
    fn even_odd_nesting() {
        // Outer square, hole, island inside the hole.
        let rings = vec![sq(0., 0., 10.), sq(2., 2., 6.), sq(4., 4., 2.)];
        let polys = polygons_from_rings(&rings);
        assert_eq!(polys.len(), 2);
        let total = area(&polys);
        assert!((total - (100.0 - 36.0 + 4.0)).abs() < 1e-6, "{total}");
        for poly in &polys {
            assert!(polyline::signed_area(&poly.outer) > 0.0);
            for h in &poly.holes {
                assert!(polyline::signed_area(h) < 0.0);
            }
        }
        assert!(contains(&polys, p(1.0, 1.0)));
        assert!(!contains(&polys, p(3.0, 3.0)));
        assert!(contains(&polys, p(5.0, 5.0)));
        assert!(!contains(&polys, p(11.0, 5.0)));
    }

    #[test]
    fn bowtie_is_split() {
        let bow = vec![vec![p(0., 0.), p(10., 10.), p(10., 0.), p(0., 10.)]];
        let polys = polygons_from_rings(&bow);
        assert_eq!(polys.len(), 2);
        assert!((area(&polys) - 50.0).abs() < 1e-6);
    }

    #[test]
    fn degenerate_rings_dropped() {
        let rings = vec![vec![p(0., 0.), p(1., 1.), p(2., 2.)], vec![p(f64::NAN, 0.0), p(1., 0.)], vec![]];
        assert!(polygons_from_rings(&rings).is_empty());
    }

    #[test]
    fn reversed_input_is_normalised() {
        let mut r = sq(0., 0., 4.);
        r.reverse();
        let polys = polygons_from_rings(&[r]);
        assert_eq!(polys.len(), 1);
        assert!(polyline::signed_area(&polys[0].outer) > 0.0);
        assert!((polys[0].perimeter() - 16.0).abs() < 1e-6);
        assert!((polys[0].boundary_distance(p(1.0, 2.0)) - 1.0).abs() < 1e-6);
    }
}
