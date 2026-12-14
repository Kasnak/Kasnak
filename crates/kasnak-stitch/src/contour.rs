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
use kasnak_core::{ContourParams, Error, FillParams, Point, Result, Underlay};
use kasnak_geom::polyline::{dist_point_polyline, ring_start_near, signed_area};
use kasnak_geom::{
    ArcPolyline, JoinStyle, PointGrid, Polygon, SegmentIndex, densify, offset_valid, principal_axis,
    resample, simplify_polygons, simplify_ring,
};

/// Upper bound on offset levels.
const MAX_LEVELS: usize = 20_000;
/// Work budget of `levels`: vertices offset by boolean offsets (≈ 1.3–4.3 µs each in
/// release; vertex insets count a quarter), summed over all levels
/// Above it the shape is filled with tatami instead (best effort, documented).
const CONTOUR_WORK_BUDGET: usize = 60_000;

/// Tolerance for thinning offset rings between levels (mm): incremental offsets would
/// otherwise accumulate join vertices level after level.
const THIN_TOL: f64 = 0.002;

fn thin(polys: Vec<Polygon>) -> Vec<Polygon> {
    polys
        .into_iter()
        .map(|p| Polygon {
            outer: simplify_ring(&p.outer, THIN_TOL),
            holes: p.holes.iter().map(|h| simplify_ring(h, THIN_TOL)).filter(|h| h.len() >= 3).collect(),
        })
        .filter(|p| p.outer.len() >= 3)
        .collect()
}

/// Inset of a region without holes by moving every vertex (mitred), when that is still a
/// valid ring: no edge turned round, no self-intersection, smaller area. Much cheaper than a
/// boolean offset for the many levels of smooth shapes; `None` → use the exact offset.
fn fast_inset(region: &Polygon, d: f64) -> Option<Polygon> {
    let ring = &region.outer;
    let n = ring.len();
    if !region.holes.is_empty() || n < 3 {
        return None;
    }
    // A positive offset moves outer rings (positive area) inwards.
    let r = kasnak_geom::offset_ring(ring, d, 2.0);
    let (a0, a1) = (signed_area(ring), signed_area(&r));
    if !(a1 > 0.0 && a1 < a0) || r.iter().any(|p| !p.is_finite()) {
        return None;
    }
    for i in 0..n {
        let j = (i + 1) % n;
        if (r[j] - r[i]).dot(ring[j] - ring[i]) <= 0.0 {
            return None; // an edge collapsed
        }
    }
    let segs: Vec<(Point, Point)> = (0..n).map(|i| (r[i], r[(i + 1) % n])).collect();
    let idx = SegmentIndex::new(segs.clone());
    for (i, &(a, b)) in segs.iter().enumerate() {
        // Crossings other than the shared end points of neighbouring edges.
        if idx.crossings(a, b).iter().any(|c| {
            let adjacent = c.segment == (i + 1) % n || c.segment == (i + n - 1) % n;
            c.segment != i && !(adjacent && (c.t < 1e-9 || c.t > 1.0 - 1e-9))
        }) {
            return None;
        }
    }
    Some(Polygon { outer: r, holes: Vec::new() })
}

/// Offset rings for a contour fill, or `None` when the work budget (vertices offset, summed
/// over all levels) is exceeded.
pub(crate) fn levels(polys: &[Polygon], spacing: f64, outward: f64) -> Option<Vec<Vec<Polygon>>> {
    let mut out: Vec<Vec<Polygon>> = Vec::new();
    let base = simplify_polygons(polys);
    let l0 = if outward > 1e-9 { offset_valid(&base, outward, JoinStyle::Round) } else { base };
    if l0.is_empty() {
        return Some(out);
    }
    out.push(l0.clone());
    let mut work = 0usize;
    // Incremental insets: each region of the previous level shrinks by one spacing on its
    // own (disjoint regions never interact). Offsetting the original outline by k·spacing
    // instead makes every level's overlay grow with the number of merging holes.
    let mut cur: Vec<Polygon> = l0;
    for _ in 1..MAX_LEVELS {
        let mut lv = Vec::new();
        let mut next = Vec::new();
        for region in &cur {
            let one = std::slice::from_ref(region);
            let fast = fast_inset(region, spacing);
            // Boolean offsets cost about 4× a vertex inset per vertex.
            work += region.vertex_count() / if fast.is_some() { 4 } else { 1 };
            if work > CONTOUR_WORK_BUDGET {
                return None;
            }
            let pcs = match fast {
                Some(p) => thin(vec![p]),
                None => thin(offset_valid(one, -spacing, JoinStyle::Round)),
            };
            if pcs.is_empty() {
                // The region vanishes: the band left in its middle can be almost two
                // spacings wide, so add a ring half a spacing in ("half level") if it fits.
                lv.extend(thin(offset_valid(one, -spacing / 2.0, JoinStyle::Round)));
            }
            next.extend(pcs.iter().cloned());
            lv.extend(pcs);
        }
        if lv.is_empty() {
            break;
        }
        out.push(lv);
        cur = next;
        if cur.is_empty() {
            break;
        }
    }
    Some(out)
}

/// Spiral through aligned rings: ring 0 (the outline) is sewn completely, then every turn
/// blends ring `k` into ring `k + 1` (matched by monotone nearest-point projection), and
/// the innermost ring is sewn completely.
pub(crate) fn spiral_path(rings: &[Vec<Point>], start: Option<Point>, step: f64) -> Vec<Point> {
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
                } else if d > best.0 + 2.0 * step {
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
/// Separate pieces (trees) are visited nearest-first from the current position.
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
    // Parent = nearest ring of the previous level (spatial index over its edges).
    let mut children: Vec<Vec<Vec<usize>>> = rings.iter().map(|r| vec![Vec::new(); r.len()]).collect();
    for k in 1..rings.len() {
        let mut segs = Vec::new();
        let mut owner = Vec::new();
        for (j, r) in rings[k - 1].iter().enumerate() {
            for i in 0..r.len() {
                segs.push((r[i], r[(i + 1) % r.len()]));
                owner.push(j);
            }
        }
        let idx = SegmentIndex::new(segs);
        for (j, r) in rings[k].iter().enumerate() {
            if let Some((_, _, seg)) = idx.nearest(r[0], f64::INFINITY)
                && let Some(&pi) = owner.get(seg)
            {
                children[k - 1][pi].push(j);
            }
        }
    }
    // Root rings, indexed by a few sample points each.
    let samples = |r: &[Point]| -> Vec<Point> {
        let step = (r.len() / 8).max(1);
        r.iter().step_by(step).copied().collect()
    };
    let roots = rings.first().map_or(0, |r| r.len());
    let root_pts: Vec<Vec<Point>> = (0..roots).map(|j| samples(rings[0][j])).collect();
    let mut root_grid: PointGrid<usize> = PointGrid::new(
        root_pts.iter().enumerate().flat_map(|(j, v)| v.iter().map(move |p| (*p, j))).collect(),
    );
    let mut root_used = vec![false; roots];
    let mut plan = Plan::new();
    let mut cur = start;
    for _ in 0..roots {
        let root = match cur {
            Some(p) => root_grid.nearest_k(p, 1, |j| !root_used[j]).first().map(|r| r.2),
            None => (0..roots).find(|&j| !root_used[j]),
        };
        let Some(root) = root else { break };
        root_used[root] = true;
        for q in &root_pts[root] {
            root_grid.remove(*q, root);
        }
        let mut stack: Vec<(usize, usize)> = vec![(0, root)];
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
                if let Some(p) = cur {
                    // Sorted so the nearest is popped first.
                    kids.sort_by(|a, b| {
                        let da = dist_point_polyline(p, rings[a.0][a.1], true);
                        let db = dist_point_polyline(p, rings[b.0][b.1], true);
                        db.total_cmp(&da)
                    });
                }
                stack.extend(kids);
            }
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
) -> Option<Plan> {
    let ContourSpec { spacing, length, spiral, inward, outward } = *spec;
    let lv = levels(polys, spacing, outward.max(0.0))?;
    if lv.is_empty() {
        return Some(Plan::new());
    }
    let start = if inward { entry } else { exit };
    let simple = lv.iter().all(|l| l.len() == 1 && l[0].holes.is_empty());
    let plan = if spiral && simple {
        let rings: Vec<Vec<Point>> = lv.iter().map(|l| l[0].outer.clone()).collect();
        let path = spiral_path(&rings, start, (length / 3.0).clamp(0.2, 1.0));
        Plan::single(resample(&path, false, length, CORNER_DEG))
    } else {
        let all: Vec<Polygon> = lv[0].clone();
        let linker = Linker::new(&all);
        concentric(&lv, length, spacing, start, &linker)
    };
    Some(if inward { plan } else { plan.reversed() })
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
    let polys = polygons_of(&lines)?;
    let open = open_lines(&lines);
    // Same convention as fill (D-33): adjacent rings are half of `spacing` apart.
    let spacing = (num(p.spacing, 0.1, 20.0, 0.4) * env.spacing_factor / 2.0).max(0.05);
    let length = env.stitch_len(p.stitch_length, 2.5);
    let mut plan = Plan::new();
    if !polys.is_empty() {
        let area = kasnak_geom::polygon::area(&polys);
        if area / (spacing * length) > MAX_POINTS {
            return Err(Error::Invalid("contour fill would need too many stitches".into()));
        }
        let spec = ContourSpec { spacing, length, spiral: p.spiral, inward: p.inward, outward: env.pull_add };
        // Work budget (see `levels`): too complex shapes (e.g. scribbles merged into pieces
        // with hundreds of holes) are filled with tatami instead.
        let Some(top) = contour_plan(&polys, &spec, entry, exit) else {
            let fp =
                FillParams { spacing: p.spacing, stitch_length: p.stitch_length, ..FillParams::default() };
            return crate::fill::generate_resolved(
                &polys,
                &open,
                &fp,
                u,
                entry,
                exit,
                env,
                &crate::common::ObjFx::default(),
                &crate::fill_k5::FillK5::default(),
            );
        };
        let top = if top.is_empty() { outline_run(&polys, length, entry, exit) } else { top };
        let layers = underlay::resolve(u, || underlay::auto_contour(env.strength, &polys));
        let angle = principal_axis(&polys).map_or(0.0, |a| a.angle);
        let ul = underlay::area_layers(&polys, &layers, angle, entry, top.start(), env, None, None);
        if ul.is_empty() {
            plan = top;
        } else {
            plan = ul;
            crate::fill::append_hidden(&mut plan, top, &polys, env.travel_len());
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
        let plan = contour_plan(&polys, &spec(true), None, None).unwrap();
        assert_eq!(plan.pieces.len(), 1);
        let v = pts(&plan);
        assert!(v.len() > 100);
        // Ends near the centre.
        assert!(plan.end().unwrap().dist(p(5.0, 5.0)) < 1.5, "{:?}", plan.end());
        let out = contour_plan(&polys, &spec(false), None, None).unwrap();
        assert!(out.start().unwrap().dist(p(5.0, 5.0)) < 1.5);
    }

    #[test]
    fn concentric_with_hole() {
        let polys = polygons_from_rings(&[
            vec![p(0., 0.), p(20., 0.), p(20., 20.), p(0., 20.)],
            vec![p(8., 8.), p(12., 8.), p(12., 12.), p(8., 12.)],
        ]);
        let plan = contour_plan(&polys, &spec(true), None, None).unwrap();
        let jumps =
            plan.pieces.iter().filter(|pc| matches!(pc, Piece::Path { link: Link::Jump, .. })).count();
        assert!(jumps < 10, "{jumps}");
        assert!(pts(&plan).len() > 200);
    }
}
