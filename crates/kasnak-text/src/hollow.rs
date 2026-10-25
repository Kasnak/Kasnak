//! Hollow lettering (D-64): letters sewn as running stitches along their edges.
//!
//! - **`GlyphStitch::Outline`** (every font kind): the area of each letter (built-in and
//!   converted stroke fonts: their satin columns; TrueType / OpenType: the glyph contours) is
//!   outlined. Every ring (outer edge and counters) is sewn **twice in the same needle holes**,
//!   stitch length `clamp(0.11 · h, 1.2, 2.0)` mm ([`outline_stitch_mm`]).
//! - **Outline-font running stitch from defaults v4**: the same structure with one pass.
//!
//! A *hollow piece* is one connected area of a letter. Its counters are joined to the outer
//! edge by the shortest bridge (sewn out and back over the same holes, a short tick across
//! the stroke), so a piece sews in one go: around the outer edge with a detour into every
//! counter (each counter sewn `passes` times), then round the outer edge again for the second
//! pass. It starts and ends at the same point of the outer edge, chosen by the letter
//! connections (`join.rs`) so the needle arrives from the previous letter with the shortest
//! crossing.
//!
//! Pieces stay *unmaterialised* (`Part::hollow = Some(passes)`, rings of needle points as
//! closed subpaths, outer ring first) until the expansion knows the sewing order; then
//! [`materialise`] turns them into one `StitchKind::Manual` path (needle points exactly as
//! listed).

use kasnak_core::{Path, Point, StitchKind, SubPath, TextSpec};
use kasnak_geom::stroke::stroke;
use kasnak_geom::{JoinStyle, Polygon};

use crate::layout::Part;

/// Passes of `GlyphStitch::Outline` (out and back in the same holes).
pub const OUTLINE_PASSES: u8 = 2;
/// Corners sharper than this (degrees of turn) keep a needle point (`kasnak_geom::resample`).
const CORNER_DEG: f64 = 30.0;
/// Flattening tolerance of letter areas (mm).
const AREA_TOL: f64 = 0.03;
/// Width of the line a running stitch covers (mm), for areas of run parts.
const RUN_AREA_WIDTH: f64 = 0.5;
const BEAN_AREA_WIDTH: f64 = 0.8;
/// Rings with a smaller area (mm²) are dropped.
const MIN_RING_AREA: f64 = 0.05;

/// Stitch length of hollow-outline lettering: `clamp(0.11 · h, 1.2, 2.0)` mm (reference: 1.5 mm
/// at 14 mm caps).
pub fn outline_stitch_mm(height_mm: f64) -> f64 {
    (0.11 * height_mm).clamp(1.2, 2.0)
}

/// The area covered by a part (its own coordinates): satin strokes stroked at their width
/// with butt ends, closed satin / fill outlines and columns as areas, runs as thin lines.
pub(crate) fn part_area(
    path: &Path,
    stitch: &StitchKind,
    column: Option<(&Path, &Path)>,
    tol: f64,
) -> Vec<Polygon> {
    if let Some((rail_a, rail_b)) = column {
        let a = rail_a.flatten(tol);
        let b = rail_b.flatten(tol);
        let (Some(a), Some(b)) = (a.first(), b.first()) else { return Vec::new() };
        if a.closed && b.closed {
            return kasnak_geom::polygons_from_rings(&[a.points.clone(), b.points.clone()]);
        }
        let mut ring = a.points.clone();
        ring.extend(b.points.iter().rev().copied());
        return kasnak_geom::boolean::simplify_rings(&[ring], kasnak_geom::FillRule::NonZero);
    }
    let lines = || -> (Vec<Vec<Point>>, Vec<Vec<Point>>) {
        let mut open = Vec::new();
        let mut rings = Vec::new();
        for pl in path.flatten(tol) {
            if pl.closed { rings.push(pl.points) } else { open.push(pl.points) }
        }
        (open, rings)
    };
    match stitch {
        StitchKind::Satin(p) if p.centre_line || !path.is_closed() => {
            let (open, rings) = lines();
            let w = p.width.max(0.1);
            let mut polys = stroke(&open, false, w, JoinStyle::Bevel, tol);
            polys.extend(stroke(&rings, true, w, JoinStyle::Round, tol));
            polys
        }
        StitchKind::Run(r) if !path.is_closed() => {
            let (open, _) = lines();
            let w = if r.repeats > 1 { BEAN_AREA_WIDTH } else { RUN_AREA_WIDTH };
            stroke(&open, false, w, JoinStyle::Round, tol)
        }
        StitchKind::Manual if !path.is_closed() => {
            let (open, _) = lines();
            stroke(&open, false, RUN_AREA_WIDTH, JoinStyle::Round, tol)
        }
        _ if path.is_closed() => kasnak_geom::polygons_from_path(path, tol),
        _ => {
            let (open, rings) = lines();
            let mut polys = stroke(&open, false, RUN_AREA_WIDTH, JoinStyle::Round, tol);
            polys.extend(stroke(&rings, true, RUN_AREA_WIDTH, JoinStyle::Round, tol));
            polys
        }
    }
}

/// Needle points of a ring at about `step` mm (corners kept), as a closed subpath.
fn ring_subpath(ring: &[Point], step: f64) -> Option<SubPath> {
    let pts = kasnak_geom::resample(ring, true, step, CORNER_DEG);
    let pts: Vec<Point> = pts.into_iter().filter(|p| p.is_finite()).collect();
    // No stitch longer than `step` (resampling may round the count down).
    let mut pts: Vec<Point> = (0..pts.len())
        .flat_map(|i| {
            let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
            let k = ((a.dist(b) / step).ceil() as usize).max(1);
            (0..k).map(move |t| a.lerp(b, t as f64 / k as f64))
        })
        .collect();
    pts.dedup_by(|a, b| a.dist(*b) < 1e-6);
    while pts.len() > 1 && pts[0].dist(pts[pts.len() - 1]) < 1e-6 {
        pts.pop();
    }
    (pts.len() >= 3).then(|| SubPath {
        nodes: pts.into_iter().map(kasnak_core::PathNode::corner).collect(),
        closed: true,
    })
}

/// Hollow pieces (unmaterialised, see the module docs) of the area `polys`.
pub(crate) fn pieces_of(polys: &[Polygon], step: f64, passes: u8) -> Vec<Part> {
    let mut polys: Vec<&Polygon> = polys.iter().filter(|p| p.area() > MIN_RING_AREA).collect();
    polys.sort_by(|a, b| a.bounds().min.x.total_cmp(&b.bounds().min.x));
    let mut out = Vec::new();
    for p in polys {
        let Some(outer) = ring_subpath(&p.outer, step) else { continue };
        let mut subpaths = vec![outer];
        for h in &p.holes {
            if kasnak_geom::polyline::signed_area(h).abs() > MIN_RING_AREA
                && let Some(s) = ring_subpath(h, step)
            {
                subpaths.push(s);
            }
        }
        let mut part = Part::new(Path { subpaths }, StitchKind::Manual);
        part.hollow = Some(passes.max(1));
        out.push(part);
    }
    out
}

/// Hollow pieces of a glyph whose parts were built as satin (stroke fonts) or areas
/// (outline fonts): the union of their areas, outlined with `passes` passes.
pub(crate) fn from_parts(parts: &[Part], spec: &TextSpec, passes: u8) -> Vec<Part> {
    let areas: Vec<Polygon> = parts
        .iter()
        .filter(|p| !p.travel)
        .flat_map(|p| {
            part_area(&p.path, &p.stitch, p.column.as_ref().map(|c| (&c.rail_a, &c.rail_b)), AREA_TOL)
        })
        .collect();
    if areas.is_empty() {
        return Vec::new();
    }
    let union = kasnak_geom::simplify_polygons(&areas);
    pieces_of(&union, outline_stitch_mm(spec.height_mm), passes)
}

/// The needle points of a hollow piece (rings as in [`pieces_of`], already placed), starting
/// and ending at outer point `start`.
pub(crate) fn materialise(rings: &[Vec<Point>], passes: u8, start: usize, step: f64) -> Vec<Point> {
    let Some(outer) = rings.first() else { return Vec::new() };
    let n = outer.len();
    if n == 0 {
        return Vec::new();
    }
    let start = start % n;
    // Bridges: each counter joins the outer edge at its nearest pair of points.
    let mut bridges: Vec<(usize, usize, usize)> = Vec::new(); // (outer index, hole, hole index)
    for (k, hole) in rings.iter().enumerate().skip(1) {
        let mut best = (f64::INFINITY, 0, 0);
        for (i, &o) in outer.iter().enumerate() {
            for (j, &q) in hole.iter().enumerate() {
                let d = o.dist_sq(q);
                if d < best.0 {
                    best = (d, i, j);
                }
            }
        }
        if best.0.is_finite() {
            bridges.push((best.1, k, best.2));
        }
    }
    let passes = passes.max(1) as usize;
    let mut pts: Vec<Point> = Vec::with_capacity(n * passes + 16);
    let bridge = |a: Point, b: Point| -> Vec<Point> {
        let k = ((a.dist(b) / step).ceil() as usize).max(1);
        (1..k).map(|t| a.lerp(b, t as f64 / k as f64)).collect()
    };
    for t in 0..=n {
        let i = (start + t) % n;
        pts.push(outer[i]);
        if t == n {
            break;
        }
        for &(oi, k, hj) in bridges.iter().filter(|b| b.0 == i) {
            let hole = &rings[k];
            let m = hole.len();
            let across = bridge(outer[oi], hole[hj]);
            pts.extend(across.iter().copied());
            for _ in 0..passes {
                for s in 0..m {
                    pts.push(hole[(hj + s) % m]);
                }
            }
            pts.push(hole[hj]);
            pts.extend(across.iter().rev().copied());
            pts.push(outer[oi]);
        }
    }
    for _ in 1..passes {
        for t in 1..=n {
            pts.push(outer[(start + t) % n]);
        }
    }
    pts.dedup_by(|a, b| a.dist(*b) < 1e-9);
    pts
}

/// Outline-font running stitch from defaults v4 (D-64): every glyph whose parts are all
/// running stitch (`GlyphStitch::Run`, tiny automatic text) sews its contours as hollow pieces
/// in one pass, counters joined by bridges, so a letter needs no cut inside.
pub(crate) fn apply_run(lines: &mut [crate::layout::ShapedLine], spec: &TextSpec) {
    let step = crate::stroke::run_length(spec.height_mm);
    for g in lines.iter_mut().flatten() {
        let Some(outline) = &g.outline else { continue };
        let all_runs = !g.parts.is_empty()
            && g.parts.iter().all(|p| p.hollow.is_none() && matches!(p.stitch, StitchKind::Run(_)));
        if !all_runs {
            continue;
        }
        let polys = kasnak_geom::polygons_from_path(outline, AREA_TOL);
        let pieces = pieces_of(&kasnak_geom::simplify_polygons(&polys), step, 1);
        if !pieces.is_empty() {
            g.parts = pieces;
        }
    }
}

/// The rings of an unmaterialised hollow piece's path.
pub(crate) fn rings_of(path: &Path) -> Vec<Vec<Point>> {
    path.subpaths.iter().map(|s| s.nodes.iter().map(|n| n.p).collect()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(x: f64, y: f64, s: f64, clockwise: bool) -> Vec<Point> {
        let mut v =
            vec![Point::new(x, y), Point::new(x + s, y), Point::new(x + s, y + s), Point::new(x, y + s)];
        if !clockwise {
            v.reverse();
        }
        v
    }

    #[test]
    fn stitch_length_rule() {
        assert!((outline_stitch_mm(14.0) - 1.54).abs() < 1e-9);
        assert_eq!(outline_stitch_mm(5.0), 1.2);
        assert_eq!(outline_stitch_mm(40.0), 2.0);
    }

    #[test]
    fn a_ring_with_a_counter_sews_in_one_go_twice_in_the_same_holes() {
        let poly = Polygon::new(square(0.0, 0.0, 10.0, true), vec![square(3.0, 3.0, 4.0, false)]);
        let pieces = pieces_of(&[poly], 1.5, 2);
        assert_eq!(pieces.len(), 1);
        let rings = rings_of(&pieces[0].path);
        assert_eq!(rings.len(), 2);
        let pts = materialise(&rings, 2, 0, 1.5);
        // Starts and ends at the same point; every stitch at most a stitch length (+ bridge).
        assert!(pts[0].dist(pts[pts.len() - 1]) < 1e-9);
        assert!(pts.windows(2).all(|w| w[0].dist(w[1]) <= 1.5 + 1e-6), "{pts:?}");
        // Needle holes: every point of the outer ring is used at least twice.
        let holes = |p: Point| pts.iter().filter(|q| q.dist(p) < 1e-9).count();
        assert!(rings[0].iter().all(|&p| holes(p) >= 2));
        assert!(rings[1].iter().all(|&p| holes(p) >= 2));
        // Distinct holes are about half of the stitches (both passes share them).
        let mut distinct: Vec<Point> = Vec::new();
        for p in &pts {
            if !distinct.iter().any(|q| q.dist(*p) < 1e-9) {
                distinct.push(*p);
            }
        }
        assert!((distinct.len() as f64) < 0.56 * pts.len() as f64, "{} of {}", distinct.len(), pts.len());
    }
}
