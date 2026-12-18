//! Property-style tests on deterministic pseudo-random polygons.

use kasnak_core::fmath::KMath as _;
use crate::polygon::{Polygon, area, boundary_distance, contains, polygons_from_rings};
use crate::polyline::{dist_point_polyline, length};
use crate::{JoinStyle, corner_flags, difference, intersection, offset, resample, scan_rows, union};
use kasnak_core::Point;

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }

    fn range(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.next()
    }
}

/// Star-shaped random ring around `c`.
fn random_ring(rng: &mut Rng, c: Point, base: f64) -> Vec<Point> {
    let n = 5 + (rng.next() * 30.0) as usize;
    (0..n)
        .map(|i| {
            let a = i as f64 / n as f64 * std::f64::consts::TAU;
            let r = base * rng.range(0.4, 1.0);
            Point::new(c.x + r * a.k_cos(), c.y + r * a.k_sin())
        })
        .collect()
}

fn random_polys(rng: &mut Rng) -> Vec<Polygon> {
    let c = Point::new(rng.range(-50.0, 50.0), rng.range(-50.0, 50.0));
    let base = rng.range(3.0, 30.0);
    let mut rings = vec![random_ring(rng, c, base)];
    if rng.next() < 0.4 {
        // A small hole near the centre.
        rings.push(random_ring(rng, c, base * 0.25));
    }
    polygons_from_rings(&rings)
}

#[test]
fn inset_stays_inside_at_distance() {
    let mut rng = Rng(1);
    for case in 0..60 {
        let polys = random_polys(&mut rng);
        let d = rng.range(0.2, 2.0);
        let ins = offset(&polys, -d, JoinStyle::Miter);
        assert!(area(&ins) <= area(&polys) + 1e-6, "case {case}");
        for p in &ins {
            for r in p.rings() {
                for &q in r {
                    assert!(contains(&polys, q), "case {case}: {q:?} outside");
                    let bd = boundary_distance(&polys, q);
                    assert!(bd >= d - 0.02, "case {case}: {q:?} only {bd} from the boundary (d = {d})");
                }
            }
        }
    }
}

#[test]
fn outset_contains_original() {
    let mut rng = Rng(2);
    for case in 0..60 {
        let polys = random_polys(&mut rng);
        let d = rng.range(0.2, 2.0);
        for join in [JoinStyle::Miter, JoinStyle::Round, JoinStyle::Bevel] {
            let out = offset(&polys, d, join);
            assert!(area(&out) >= area(&polys) - 1e-6, "case {case}");
            for p in &polys {
                for &q in &p.outer {
                    assert!(contains(&out, q) || boundary_distance(&out, q) < 1e-3, "case {case} {join:?}");
                }
            }
            for p in &out {
                for &q in &p.outer {
                    // Mitre corners may reach further; round / bevel stay within d.
                    let bd = boundary_distance(&polys, q);
                    if join != JoinStyle::Miter {
                        assert!(bd <= d + 0.02, "case {case} {join:?}: {bd}");
                    }
                }
            }
        }
    }
}

#[test]
fn boolean_area_identities() {
    let mut rng = Rng(3);
    for case in 0..60 {
        let a = random_polys(&mut rng);
        let mut b = random_polys(&mut rng);
        // Move b near a so they overlap often.
        if let (Some(pa), Some(pb)) = (a.first(), b.first().cloned()) {
            let shift = pa.outer[0] - pb.outer[0];
            b = b.iter().map(|p| p.transformed(&kasnak_core::Affine::translate(shift.x, shift.y))).collect();
        }
        let (aa, ab) = (area(&a), area(&b));
        let ai = area(&intersection(&a, &b));
        let au = area(&union(&a, &b));
        let ad = area(&difference(&a, &b));
        let tol = 1e-6 * (aa + ab).max(1.0);
        assert!((au - (aa + ab - ai)).abs() < tol, "case {case}: union");
        assert!((ad - (aa - ai)).abs() < tol, "case {case}: difference");
        assert!(ai <= aa.min(ab) + tol);
    }
}

#[test]
fn scan_rows_measure_area() {
    let mut rng = Rng(4);
    for case in 0..40 {
        let polys = random_polys(&mut rng);
        let spacing = rng.range(0.2, 1.0);
        let rows = scan_rows(&polys, spacing, 0.5);
        let covered: f64 = rows.iter().flat_map(|r| r.spans.iter()).map(|s| (s.1 - s.0) * spacing).sum();
        let a = area(&polys);
        let per = crate::polygon::perimeter(&polys);
        assert!((covered - a).abs() <= per * spacing, "case {case}: {covered} vs {a}");
        // Span midpoints are inside.
        for r in &rows {
            for s in &r.spans {
                assert!(contains(&polys, Point::new((s.0 + s.1) / 2.0, r.y)), "case {case}");
            }
        }
    }
}

#[test]
fn resample_properties() {
    let mut rng = Rng(5);
    for case in 0..80 {
        let n = 2 + (rng.next() * 20.0) as usize;
        let pts: Vec<Point> =
            (0..n).map(|_| Point::new(rng.range(-20.0, 20.0), rng.range(-20.0, 20.0))).collect();
        let closed = rng.next() < 0.5 && n >= 3;
        let step = rng.range(0.5, 5.0);
        let r = resample(&pts, closed, step, 30.0);
        // On the polyline.
        for q in &r {
            assert!(dist_point_polyline(*q, &pts, closed) < 1e-9, "case {case}");
        }
        // Corners kept exactly; open ends preserved.
        let flags = corner_flags(&pts, closed, 30.0);
        for (i, f) in flags.iter().enumerate() {
            if *f {
                assert!(r.iter().any(|q| q.dist(pts[i]) < 1e-9), "case {case}: corner {i} lost");
            }
        }
        if !closed {
            assert_eq!(r[0], pts[0]);
            assert_eq!(r[r.len() - 1], pts[n - 1]);
        }
        // No sample farther apart than 1.5 × step (spans are divided evenly).
        let mut seq = r.clone();
        if closed {
            seq.push(r[0]);
        }
        for w in seq.windows(2) {
            assert!(w[0].dist(w[1]) <= 1.5 * step + 1e-9, "case {case}: {} > {step}", w[0].dist(w[1]));
        }
        assert!(length(&seq) <= length(&pts) + if closed { pts[n - 1].dist(pts[0]) } else { 0.0 } + 1e-6);
    }
}

#[test]
fn point_grid_matches_brute_force() {
    use crate::index::PointGrid;
    let mut rng = Rng(6);
    let pts: Vec<(Point, usize)> =
        (0..500).map(|i| (Point::new(rng.range(-30.0, 30.0), rng.range(-10.0, 10.0)), i)).collect();
    let mut grid = PointGrid::new(pts.clone());
    let mut alive = vec![true; pts.len()];
    for round in 0..200 {
        let q = Point::new(rng.range(-50.0, 50.0), rng.range(-30.0, 30.0));
        let k = 1 + round % 5;
        let got = grid.nearest_k(q, k, |t| t % 7 != 0);
        let mut want: Vec<(f64, usize)> =
            pts.iter().filter(|(_, t)| alive[*t] && t % 7 != 0).map(|(p, t)| (p.dist(q), *t)).collect();
        want.sort_by(|a, b| a.0.total_cmp(&b.0));
        want.truncate(k);
        assert_eq!(got.len(), want.len());
        for (g, w) in got.iter().zip(&want) {
            assert!((g.0 - w.0).abs() < 1e-12, "round {round}");
        }
        // Remove the nearest one.
        if let Some(&(_, p, t)) = got.first() {
            assert!(grid.remove(p, t));
            alive[t] = false;
        }
    }
}

#[test]
fn polygon_index_matches_linear_contains() {
    let mut rng = Rng(7);
    let mut polys = Vec::new();
    for _ in 0..40 {
        let c = Point::new(rng.range(-100.0, 100.0), rng.range(-100.0, 100.0));
        let r = rng.range(2.0, 15.0);
        polys.extend(polygons_from_rings(&[random_ring(&mut rng, c, r)]));
    }
    let idx = crate::polygon::PolygonIndex::new(&polys);
    for _ in 0..2000 {
        let q = Point::new(rng.range(-120.0, 120.0), rng.range(-120.0, 120.0));
        assert_eq!(idx.contains(&polys, q), contains(&polys, q), "{q:?}");
    }
}

#[test]
fn segment_index_point_inside_matches_polygons() {
    let mut rng = Rng(8);
    for case in 0..20 {
        let polys = random_polys(&mut rng);
        let idx = crate::SegmentIndex::from_polygons(&polys);
        let b = crate::polygon::bounds(&polys);
        let mut mismatches = 0;
        for _ in 0..500 {
            let q =
                Point::new(rng.range(b.min.x - 2.0, b.max.x + 2.0), rng.range(b.min.y - 2.0, b.max.y + 2.0));
            if idx.point_inside(q) != contains(&polys, q)
                && crate::polygon::boundary_distance(&polys, q) > 1e-6
            {
                mismatches += 1;
            }
        }
        assert_eq!(mismatches, 0, "case {case}");
    }
}
