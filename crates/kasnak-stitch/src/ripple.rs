//! Ripple fill (MA-12): open running-stitch rows that follow the outline inward, `spacing`
//! apart, or one spiral. The fabric shows between the rows (quilting-like backgrounds).
//!
//! Reuses the contour machinery (`contour::levels`, `contour::spiral_path`): ring 0 lies on the
//! outline, every further ring one `spacing` inside the previous one.
//! - **Spiral** (when every level is one region without holes): one continuous path, no travel.
//! - **Rings** otherwise: each ring a closed running-stitch loop, started at its point nearest
//!   the needle; the next ring is always the nearest one not sewn yet. Reaching a neighbouring
//!   ring takes one short stitch straight onto it (the ring starts there and sews over its own
//!   start); any other gap is crossed by a short travel run inside the shape
//!   (`fill::append_hidden`), a jump only when no route stays inside.
//!
//! No underlay by default (`Underlay::Auto` = none, as for the other light area kinds); no
//! jumps inside the object where a route exists, so the planner's one lock at the start and
//! one at the end are all it needs.

use crate::common::{CORNER_DEG, DIRECT_GAP, Env, Link, Linker, Plan, num};
use crate::shape::Geo;
use kasnak_core::{Point, Result, RippleParams, Underlay};
use kasnak_geom::polyline::{ring_length, ring_start_near};
use kasnak_geom::{PointGrid, Polygon, densify, resample};

/// Ripple generator entry point.
pub(crate) fn generate(
    geo: &Geo,
    p: &RippleParams,
    u: &Underlay,
    entry: Option<Point>,
    exit: Option<Point>,
    env: &Env,
) -> Result<Plan> {
    let spacing = num(p.spacing, 0.5, 50.0, 3.0);
    let length = env.stitch_len(p.stitch_length, 2.5);
    let repeats = crate::run::normalise_repeats(p.repeats);
    let travel = env.travel_len();
    crate::area::generate(geo, u, entry, exit, env, 0.0, |polys, start| {
        Ok(ripple(polys, spacing, length, p.spiral, repeats, start, travel))
    })
}

/// The ripple rows of `polys`, starting near `start` (empty when the shape is too complex for
/// the contour work budget; the caller then runs around the outline).
fn ripple(
    polys: &[Polygon],
    spacing: f64,
    length: f64,
    spiral: bool,
    repeats: usize,
    start: Option<Point>,
    travel: f64,
) -> Plan {
    let Some(lv) = crate::contour::levels(polys, spacing, 0.0) else { return Plan::new() };
    if lv.is_empty() {
        return Plan::new();
    }
    if spiral && lv.iter().all(|l| l.len() == 1 && l[0].holes.is_empty()) {
        let rings: Vec<Vec<Point>> = lv.iter().map(|l| l[0].outer.clone()).collect();
        let path = crate::contour::spiral_path(&rings, start, (length / 3.0).clamp(0.2, 1.0));
        return Plan::single(crate::run::bean(&resample(&path, false, length, CORNER_DEG), repeats));
    }
    // Inner slivers where offsets pinch off are not worth a row; the outline always is.
    let min_len = (2.0 * spacing).max(1.5);
    let rings: Vec<&[Point]> = lv
        .iter()
        .enumerate()
        .flat_map(|(k, l)| l.iter().flat_map(|p| p.rings()).map(move |r| (k, r)))
        .filter(|(k, r)| r.len() >= 3 && (*k == 0 || ring_length(r) >= min_len))
        .map(|(_, r)| r)
        .collect();
    // Points every half spacing along each ring: "nearest ring not sewn yet".
    let samples: Vec<Vec<Point>> = rings.iter().map(|r| densify(r, true, spacing / 2.0)).collect();
    let mut grid: PointGrid<usize> = PointGrid::new(
        samples.iter().enumerate().flat_map(|(i, v)| v.iter().map(move |p| (*p, i))).collect(),
    );
    let linker = Linker::new(polys);
    let mut used = vec![false; rings.len()];
    let mut plan = Plan::new();
    let mut cur = start;
    for _ in 0..rings.len() {
        let next = match cur {
            Some(p) => grid.nearest_k(p, 1, |j| !used[j]).first().map(|x| x.2),
            None => (0..rings.len()).find(|&j| !used[j]),
        };
        let Some(i) = next else { break };
        used[i] = true;
        for q in &samples[i] {
            grid.remove(*q, i);
        }
        let ring = match cur {
            Some(p) => ring_start_near(rings[i], p),
            None => rings[i].to_vec(),
        };
        let pts = crate::run::bean(&crate::run::run_points(&ring, true, length), repeats);
        let Some(&first) = pts.first() else { continue };
        let step = plan.end().map(|a| (a, a.dist(first)));
        cur = pts.last().copied();
        match step {
            None => plan.push(Link::Jump, pts),
            // A neighbouring ring: one short stitch onto it.
            Some((a, d)) if d <= 1.5 * spacing + DIRECT_GAP && linker.inside(a, first) => {
                plan.push(Link::Stitch, pts)
            }
            Some(_) => crate::fill::append_hidden(&mut plan, Plan::single(pts), polys, travel),
        }
    }
    plan
}

#[cfg(test)]
mod tests {
    use crate::{GenContext, generate};
    use kasnak_core::defaults::{builtin_fabrics, builtin_machines};
    use kasnak_core::{CmdKind, Object, ObjectStitches, Path, Point, RippleParams, Shape, StitchKind};
    use kasnak_geom::polygons_from_rings;

    fn gen_ripple(path: Path, p: RippleParams) -> ObjectStitches {
        let o = Object::new(Shape::Path { path }, StitchKind::Ripple(p), 0);
        let (f, m) = (builtin_fabrics().remove(0), builtin_machines().remove(0));
        generate(&o, &GenContext { fabric: &f, machine: &m }).unwrap()
    }

    fn circle(r: f64) -> Path {
        Path::ellipse(50.0, 50.0, r, r)
    }

    /// Distances from the centre where the stitching crosses the ray from (50, 50) to the left,
    /// outermost first.
    fn crossings(s: &ObjectStitches) -> Vec<f64> {
        let pts: Vec<Point> =
            s.stitches.iter().filter(|c| c.kind == CmdKind::Stitch).map(|c| c.pos()).collect();
        let mut xs: Vec<f64> = pts
            .windows(2)
            .filter(|w| (w[0].y - 50.0) * (w[1].y - 50.0) < 0.0 || (w[1].y == 50.0 && w[0].y != 50.0))
            .map(|w| w[0].x + (50.0 - w[0].y) / (w[1].y - w[0].y) * (w[1].x - w[0].x))
            .filter(|x| *x < 50.0)
            .map(|x| 50.0 - x)
            .collect();
        xs.sort_by(|a, b| b.total_cmp(a));
        xs.dedup_by(|a, b| (*a - *b).abs() < 0.05);
        xs
    }

    /// Every stitch at most the machine maximum, and the stitching stays inside the shape.
    fn check_lengths_and_inside(s: &ObjectStitches, path: &Path) {
        let max = builtin_machines().remove(0).max_stitch;
        let rings: Vec<Vec<Point>> = path.flatten(0.02).into_iter().map(|p| p.points).collect();
        let polys = polygons_from_rings(&rings);
        let mut prev: Option<Point> = None;
        for c in &s.stitches {
            match c.kind {
                CmdKind::Stitch => {
                    let q = c.pos();
                    if let Some(a) = prev {
                        assert!(a.dist(q) <= max + 1e-6, "stitch of {} mm", a.dist(q));
                        let m = a.lerp(q, 0.5);
                        let inside = kasnak_geom::polygon::contains(&polys, m)
                            || kasnak_geom::polygon::boundary_distance(&polys, m) < 0.05;
                        assert!(inside, "stitch {a:?} → {q:?} leaves the shape");
                    }
                    prev = Some(q);
                }
                _ => prev = None,
            }
        }
    }

    #[test]
    fn rings_are_spacing_apart() {
        let s = gen_ripple(circle(20.0), RippleParams::default());
        let x = crossings(&s);
        println!("ripple rings, 40 mm disc: {} stitches, rings at {x:.1?}", s.stitch_count());
        // Rings at 20, 17, 14 … mm from the centre.
        assert!(x.len() >= 6, "{x:?}");
        for (k, r) in x.iter().enumerate() {
            assert!((r - (20.0 - 3.0 * k as f64)).abs() < 0.25, "ring {k} at {r}: {x:?}");
        }
        assert_eq!(s.stitches.iter().filter(|c| c.kind == CmdKind::Jump).count(), 0);
        check_lengths_and_inside(&s, &circle(20.0));
    }

    #[test]
    fn spiral_turns_are_spacing_apart() {
        let s = gen_ripple(circle(20.0), RippleParams { spiral: true, ..Default::default() });
        println!("ripple spiral, 40 mm disc: {} stitches", s.stitch_count());
        assert_eq!(s.stitches.iter().filter(|c| c.kind != CmdKind::Stitch).count(), 0, "one path");
        // Turns 3 mm apart (the centre may end in a half turn, as contour spirals do).
        let x: Vec<f64> = crossings(&s).into_iter().filter(|r| *r >= 3.0).collect();
        assert!(x.len() >= 6, "{x:?}");
        for w in x.windows(2) {
            let gap = w[0] - w[1];
            assert!((2.5..=3.5).contains(&gap), "turn gap {gap}: {x:?}");
        }
        check_lengths_and_inside(&s, &circle(20.0));
    }

    #[test]
    fn triple_run_sews_every_stitch_three_times() {
        let one = gen_ripple(circle(10.0), RippleParams::default());
        let three = gen_ripple(circle(10.0), RippleParams { repeats: 3, ..Default::default() });
        let (n1, n3) = (one.stitch_count() as f64, three.stitch_count() as f64);
        assert!((n3 / n1 - 3.0).abs() < 0.2, "{n1} → {n3}");
    }

    #[test]
    fn travel_stays_inside_holes_and_necks() {
        // A frame with a hole and two lobes joined by a neck: rings in several chains.
        let mut frame = Path::rect(0.0, 0.0, 60.0, 40.0);
        frame.subpaths.extend(Path::rect(20.0, 12.0, 20.0, 16.0).subpaths.into_iter().map(|mut s| {
            s.nodes.reverse();
            s
        }));
        let dumbbell = Path::polyline(
            &[
                Point::new(0., 0.),
                Point::new(30., 0.),
                Point::new(30., 12.),
                Point::new(45., 12.),
                Point::new(45., 0.),
                Point::new(75., 0.),
                Point::new(75., 30.),
                Point::new(45., 30.),
                Point::new(45., 18.),
                Point::new(30., 18.),
                Point::new(30., 30.),
                Point::new(0., 30.),
            ],
            true,
        );
        for (path, spiral) in [(frame.clone(), false), (dumbbell.clone(), false), (dumbbell, true)] {
            let s = gen_ripple(path.clone(), RippleParams { spiral, ..Default::default() });
            check_lengths_and_inside(&s, &path);
            assert!(s.stitch_count() > 100);
            assert_eq!(s.stitches.iter().filter(|c| c.kind == CmdKind::Trim).count(), 0);
        }
    }
}
