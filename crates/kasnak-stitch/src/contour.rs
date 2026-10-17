//! Contour and spiral fill (PLAN.md §6.5).
//!
//! Rings are inward offsets of the outline by `k · spacing` (always offset from the
//! original outline, so errors do not accumulate; round joins). Ring 0 lies on the outline
//! (pushed out by the fabric's pull compensation).
//!
//! - **Spiral** (when every level is a single polygon without holes): consecutive rings are
//!   blended into one continuous path — at fraction `t` of ring `k` the path is
//!   `lerp(ring_k(t), ring_k+1(t), t)` (rings aligned at their start points).
//! - **Concentric** otherwise: rings sewn as loops in depth-first order of the containment
//!   tree, connected by short stitches (or jumps when the link would leave the shape).
//! - `inward = false` sews the same path in reverse (centre outwards).

use crate::common::{CORNER_DEG, Env, Link, Linker, MAX_POINTS, Plan, num};
use crate::fill::outline_run;
use crate::shape::{Geo, open_lines, polygons_of};
use crate::underlay;
use kasnak_core::{ContourParams, Error, Point, Result, Underlay};
use kasnak_geom::polyline::{dist_point_polyline, ring_start_near};
use kasnak_geom::{
    ArcPolyline, JoinStyle, Polygon, densify, offset_valid, principal_axis, resample, simplify_polygons,
};

/// Upper bound on offset levels.
const MAX_LEVELS: usize = 20_000;

fn levels(polys: &[Polygon], spacing: f64, outward: f64) -> Vec<Vec<Polygon>> {
    let mut out = Vec::new();
    // Clean once; every level is offset from the same (valid) outline, so errors never
    // accumulate and the fast path can be used.
    let base = simplify_polygons(polys);
    for k in 0..MAX_LEVELS {
        let d = outward - k as f64 * spacing;
        let lv = if d.abs() < 1e-9 { base.clone() } else { offset_valid(&base, d, JoinStyle::Round) };
        if lv.is_empty() {
            break;
        }
        out.push(lv);
    }
    out
}

/// Spiral through aligned rings: ring 0 (the outline) is sewn completely, then every turn
/// blends ring `k` into ring `k + 1` (matched by monotone nearest-point projection), and
/// the innermost ring is sewn completely.
fn spiral_path(rings: &[Vec<Point>], start: Option<Point>, step: f64) -> Vec<Point> {
    let mut aligned: Vec<Vec<Point>> = Vec::with_capacity(rings.len());
    for (k, r) in rings.iter().enumerate() {
        let dense = densify(r, true, step);
        let anchor =
            if k == 0 { start } else { aligned.last().and_then(|p: &Vec<Point>| p.first().copied()) };
        aligned.push(match anchor {
            Some(a) => ring_start_near(&dense, a),
            None => dense,
        });
    }
    let mut path: Vec<Point> = Vec::new();
    let full = |r: &Vec<Point>, path: &mut Vec<Point>| {
        path.extend_from_slice(r);
        path.push(r[0]);
    };
    let Some(first) = aligned.first() else { return path };
    full(first, &mut path);
    for k in 1..aligned.len() {
        if k + 1 == aligned.len() {
            full(&aligned[k], &mut path);
            break;
        }
        let a = &aligned[k];
        let next = &aligned[k + 1];
        let b = ArcPolyline::new(next, true);
        let lb = b.length();
        let bp = b.points(); // closed: last point repeats the first
        let bc = b.cumulative();
        let nb = bp.len();
        let ca = ArcPolyline::new(a, true);
        let la = ca.length();
        // Forward-only search window along the next ring (never jumps across narrow parts).
        let window = 10 + ((lb / la.max(1e-9)) * 3.0).ceil() as usize;
        let mut j = 0usize;
        let mut last_s = 0.0f64;
        for (i, q) in a.iter().enumerate() {
            let t = if la > 0.0 { ca.cumulative()[i] / la } else { 0.0 };
            let hi = (j + window).min(nb.saturating_sub(1));
            let mut best = (f64::INFINITY, bc[j.min(nb - 1)], j);
            for m in j..hi {
                let (pt, tt) = kasnak_geom::polyline::closest_point_on_segment(*q, bp[m], bp[m + 1]);
                let d = pt.dist(*q);
                if d < best.0 {
                    best = (d, bc[m] + tt * (bc[m + 1] - bc[m]), m);
                } else if d > best.0 + 2.0 {
                    break; // moving away along the ring
                }
            }
            // Monotone, and keep pace so the turn ends at the next ring's start.
            let s = best.1.max(last_s).max(lb * ((t - 0.1) / 0.9)).min(lb);
            j = best.2;
            while j + 2 < nb && bc[j + 1] < s {
                j += 1;
            }
            last_s = s;
            let seg = bc[j + 1] - bc[j];
            let u = if seg > 0.0 { ((s - bc[j]) / seg).clamp(0.0, 1.0) } else { 0.0 };
            path.push(q.lerp(bp[j].lerp(bp[j + 1], u), t));
        }
    }
    path
}

/// Concentric rings in depth-first order of their *lineage*: every ring's parent is the
/// nearest ring of the previous level, so rings growing from the outline and rings growing
/// from a hole form separate chains that are sewn one after the other with short links.
fn concentric(
    levels: &[Vec<Polygon>],
    length: f64,
    spacing: f64,
    start: Option<Point>,
    linker: &Linker,
) -> Plan {
    // Inner slivers (where offsets pinch off) are not worth a jump; the outline always is.
    let min_len = (3.0 * spacing).max(1.5);
    let rings: Vec<Vec<&[Point]>> = levels
        .iter()
        .enumerate()
        .map(|(k, lv)| {
            lv.iter()
                .flat_map(|p| p.rings())
                .filter(|r| r.len() >= 2 && (k == 0 || kasnak_geom::polyline::ring_length(r) >= min_len))
                .collect()
        })
        .collect();
    let mut children: Vec<Vec<Vec<usize>>> = rings.iter().map(|r| vec![Vec::new(); r.len()]).collect();
    for k in 1..rings.len() {
        for (j, r) in rings[k].iter().enumerate() {
            let probe = r[0];
            let parent = (0..rings[k - 1].len()).min_by(|&a, &b| {
                dist_point_polyline(probe, rings[k - 1][a], true).total_cmp(&dist_point_polyline(
                    probe,
                    rings[k - 1][b],
                    true,
                ))
            });
            if let Some(pi) = parent {
                children[k - 1][pi].push(j);
            }
        }
    }
    let mut plan = Plan::new();
    let mut cur = start;
    let nearest_first = |items: &mut Vec<(usize, usize)>, cur: Option<Point>| {
        if let Some(p) = cur {
            // Sorted so the nearest is popped first.
            items.sort_by(|a, b| {
                let da = dist_point_polyline(p, rings[a.0][a.1], true);
                let db = dist_point_polyline(p, rings[b.0][b.1], true);
                db.total_cmp(&da)
            });
        } else {
            items.reverse();
        }
    };
    let mut stack: Vec<(usize, usize)> = (0..rings.first().map_or(0, |r| r.len())).map(|j| (0, j)).collect();
    nearest_first(&mut stack, cur);
    while let Some((k, j)) = stack.pop() {
        let ring = rings[k][j];
        let r = match cur {
            Some(p) => ring_start_near(ring, p),
            None => ring.to_vec(),
        };
        let pts = crate::run::run_points(&r, true, length);
        let link = match (plan.end(), pts.first()) {
            (Some(a), Some(b)) => linker.link(a, *b, 2.0 * spacing + 1.0),
            _ => Link::Jump,
        };
        cur = pts.last().copied();
        plan.push(link, pts);
        if k + 1 < rings.len() {
            let mut kids: Vec<(usize, usize)> = children[k][j].iter().map(|&c| (k + 1, c)).collect();
            nearest_first(&mut kids, cur);
            stack.extend(kids);
        }
    }
    plan
}

/// Resolved contour parameters.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ContourSpec {
    pub spacing: f64,
    pub length: f64,
    pub spiral: bool,
    pub inward: bool,
    /// Outward push of ring 0 (fabric pull compensation, mm).
    pub outward: f64,
}

/// Contour rings for polygons (top stitches only).
pub(crate) fn contour_plan(
    polys: &[Polygon],
    spec: &ContourSpec,
    entry: Option<Point>,
    exit: Option<Point>,
) -> Plan {
    let ContourSpec { spacing, length, spiral, inward, outward } = *spec;
    let lv = levels(polys, spacing, outward.max(0.0));
    if lv.is_empty() {
        return Plan::new();
    }
    let start = if inward { entry } else { exit };
    let simple = lv.iter().all(|l| l.len() == 1 && l[0].holes.is_empty());
    let plan = if spiral && simple {
        let rings: Vec<Vec<Point>> = lv.iter().map(|l| l[0].outer.clone()).collect();
        let path = spiral_path(&rings, start, (length / 5.0).clamp(0.2, 0.5));
        Plan::single(resample(&path, false, length, CORNER_DEG))
    } else {
        let all: Vec<Polygon> = lv[0].clone();
        let linker = Linker::new(&all);
        concentric(&lv, length, spacing, start, &linker)
    };
    if inward { plan } else { plan.reversed() }
}

/// Contour generator entry point.
pub(crate) fn generate(
    geo: &Geo,
    p: &ContourParams,
    u: &Underlay,
    entry: Option<Point>,
    exit: Option<Point>,
    env: &Env,
) -> Result<Plan> {
    let lines = geo.as_lines();
    let polys = polygons_of(&lines);
    let open = open_lines(&lines);
    let spacing = (num(p.spacing, 0.1, 20.0, 0.4) * env.spacing_factor).max(0.1);
    let length = env.stitch_len(p.stitch_length, 2.5);
    let mut plan = Plan::new();
    if !polys.is_empty() {
        let area = kasnak_geom::polygon::area(&polys);
        if area / (spacing * length) > MAX_POINTS {
            return Err(Error::Invalid("contour fill would need too many stitches".into()));
        }
        let spec = ContourSpec { spacing, length, spiral: p.spiral, inward: p.inward, outward: env.pull_add };
        let top = contour_plan(&polys, &spec, entry, exit);
        let top = if top.is_empty() { outline_run(&polys, length, entry, exit) } else { top };
        let layers = underlay::resolve(u, || underlay::auto_contour(env.strength, &polys));
        let angle = principal_axis(&polys).map_or(0.0, |a| a.angle);
        let ul = underlay::area_layers(&polys, &layers, angle, entry, top.start(), env);
        if ul.is_empty() {
            plan = top;
        } else {
            let link = match (ul.end(), top.start()) {
                (Some(a), Some(b)) => Linker::new(&polys).link(a, b, 15.0),
                _ => Link::Jump,
            };
            plan = ul;
            plan.append(top, link);
        }
    }
    if !open.is_empty() {
        let run = crate::run::run_lines(&open, length, 1, plan.end().or(entry), None);
        plan.append(run, Link::Jump);
    }
    Ok(plan)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::Piece;
    use kasnak_geom::polygons_from_rings;

    fn p(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    fn spec(inward: bool) -> ContourSpec {
        ContourSpec { spacing: 0.5, length: 2.0, spiral: true, inward, outward: 0.0 }
    }

    fn pts(plan: &Plan) -> Vec<Point> {
        plan.pieces
            .iter()
            .flat_map(|pc| match pc {
                Piece::Path { points, .. } => points.clone(),
                Piece::Stop => vec![],
            })
            .collect()
    }

    #[test]
    fn spiral_square_is_one_path() {
        let polys = polygons_from_rings(&[vec![p(0., 0.), p(10., 0.), p(10., 10.), p(0., 10.)]]);
        let plan = contour_plan(&polys, &spec(true), None, None);
        assert_eq!(plan.pieces.len(), 1);
        let v = pts(&plan);
        assert!(v.len() > 100);
        // Ends near the centre.
        assert!(plan.end().unwrap().dist(p(5.0, 5.0)) < 1.5, "{:?}", plan.end());
        let out = contour_plan(&polys, &spec(false), None, None);
        assert!(out.start().unwrap().dist(p(5.0, 5.0)) < 1.5);
    }

    #[test]
    fn concentric_with_hole() {
        let polys = polygons_from_rings(&[
            vec![p(0., 0.), p(20., 0.), p(20., 20.), p(0., 20.)],
            vec![p(8., 8.), p(12., 8.), p(12., 12.), p(8., 12.)],
        ]);
        let plan = contour_plan(&polys, &spec(true), None, None);
        let jumps =
            plan.pieces.iter().filter(|pc| matches!(pc, Piece::Path { link: Link::Jump, .. })).count();
        assert!(jumps < 10, "{jumps}");
        assert!(pts(&plan).len() > 200);
    }
}
