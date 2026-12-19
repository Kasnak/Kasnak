//! Shaping commands (PLAN D-46; tool catalogue AR-09…AR-16, IN-15, IN-16): pure geometry on
//! design paths, used by `EngineApi.geometry` in the front ends. Nothing here touches a
//! document: the UI applies the results with ordinary commands (one undo step per action).
//!
//! ## Conventions
//! - Paths are in design mm. Closed subpaths are areas under the **even-odd** rule (holes are
//!   subpaths inside other subpaths); open subpaths are lines.
//! - Curves are flattened with [`FLATTEN_TOLERANCE`] (0.05 mm) for the operations. Results of
//!   area operations are clean enough to digitize straight away (PLAN D-47): corner nodes
//!   only, no nodes closer than [`NODE_GAP`], no collinear nodes, no islands or holes smaller
//!   than [`MIN_ISLAND_AREA`] or thinner than [`SLIVER_WIDTH`], and oriented like
//!   `Path::rect`: outer outlines clockwise on screen (positive signed area, Y down), each
//!   followed by its holes (counter-clockwise). [`simplify`] is the exception: it returns
//!   curves.
//! - Robustness: non-finite or out-of-range nodes (beyond ±10⁷ mm) are dropped, degenerate
//!   subpaths disappear, self-intersections are resolved by the even-odd rule. Empty input
//!   gives an empty result; input that flattens to more than [`MAX_POINTS`] points and
//!   invalid parameters (NaN, negative overlap, …) give `Error::Invalid`. Nothing panics.
//! - Booleans and offsets run on the integer overlay engine of `i_overlay` through
//!   `kasnak-geom` (two 2,000-node paths combine in a few milliseconds).
//!
//! See `docs/engine/engine.md` ("Shaping") for the behaviour of each command.

use kasnak_core::fmath::KMath as _;
use kasnak_core::{Error, NodeKind, Path, PathNode, Point, Result, SubPath};
use kasnak_geom::polygon::valid_point;
use kasnak_geom::polyline::{dist_point_segment, signed_area, turn_angle};
use kasnak_geom::{Polygon, SegmentIndex, polygons_from_rings};
use serde::{Deserialize, Serialize};

/// Flattening tolerance of curves for the shaping operations (mm).
pub const FLATTEN_TOLERANCE: f64 = 0.05;

/// Largest number of points a call may flatten its input paths into.
pub const MAX_POINTS: usize = 2_000_000;

/// Largest accepted offset distance and overlap (mm).
pub const MAX_DISTANCE: f64 = 1000.0;

/// Smallest and largest tolerance of [`simplify`] (mm); values outside are clamped.
pub const SIMPLIFY_TOLERANCE_RANGE: (f64, f64) = (0.001, 50.0);

/// Islands and holes of area results smaller than this are dropped (mm²): they cannot be
/// sewn (PLAN D-47: results must be clean enough to digitize straight away).
pub const MIN_ISLAND_AREA: f64 = 0.3;

/// Islands and holes of area results whose mean width (2 × area / perimeter) is below this
/// are slivers and are dropped (mm).
pub const SLIVER_WIDTH: f64 = 0.1;

/// Nodes of area results closer than this to the previous node are merged (mm).
pub const NODE_GAP: f64 = 0.01;

/// Rings and lines are simplified within this (Douglas–Peucker, mm) before offsets: the
/// overlay cost of an offset grows quickly with the number of short edges, and 0.02 mm is
/// well inside the flattening tolerance.
const OFFSET_PRESIMPLIFY: f64 = 0.02;

/// Points closer than this are the same point in input clean-up (mm).
const SAME_POINT: f64 = 1e-9;

/// Nodes of area results closer than this to the line through their neighbours are dropped (mm).
const COLLINEAR: f64 = 1e-3;

/// Boolean operation of [`boolean`]. Serialised in snake_case (`"union"`, `"subtract"`, …).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BoolOp {
    /// `a ∪ b` (weld, AR-09).
    Union,
    /// `a \ b` (AR-10; the UI swaps the operands for "back minus front").
    Subtract,
    /// `a ∩ b` (AR-11).
    Intersect,
    /// Areas covered by exactly one of `a` and `b`.
    Xor,
}

/// Corner style of [`offset`]. Serialised in snake_case. Default: round.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JoinStyle {
    /// Rounded corners; open lines get round caps.
    #[default]
    Round,
    /// Sharp corners (corners sharper than ~17° are clipped); open lines get square caps.
    Miter,
    /// Cut-off corners; open lines get butt caps (flat at the end points).
    Bevel,
}

impl From<JoinStyle> for kasnak_geom::JoinStyle {
    fn from(j: JoinStyle) -> Self {
        match j {
            JoinStyle::Round => kasnak_geom::JoinStyle::Round,
            JoinStyle::Miter => kasnak_geom::JoinStyle::Miter,
            JoinStyle::Bevel => kasnak_geom::JoinStyle::Bevel,
        }
    }
}

// ----- public operations ----------------------------------------------------------------

/// Boolean operation between the areas of `a` and `b` (their closed subpaths, even-odd).
/// Open subpaths have no area and are ignored (use [`offset`] or `Engine::outline_of` to turn
/// lines into areas first). The result may hold several islands with holes.
pub fn boolean(op: BoolOp, a: &Path, b: &Path) -> Result<Path> {
    let mut budget = 0;
    let pa = areas(&flatten_path(a, FLATTEN_TOLERANCE, &mut budget)?);
    let pb = areas(&flatten_path(b, FLATTEN_TOLERANCE, &mut budget)?);
    let geo = match op {
        BoolOp::Union => kasnak_geom::BoolOp::Union,
        BoolOp::Subtract => kasnak_geom::BoolOp::Difference,
        BoolOp::Intersect => kasnak_geom::BoolOp::Intersection,
        BoolOp::Xor => kasnak_geom::BoolOp::Xor,
    };
    Ok(polygons_to_path(&kasnak_geom::boolean(&pa, &pb, geo)))
}

/// Grow (`distance > 0`) or shrink (`distance < 0`) the areas of `path` by `distance` mm.
/// Open subpaths become stroke outlines `2 × |distance|` wide (caps follow `join`: round,
/// square or butt) and are merged with the areas. A shrink can split an area into pieces or
/// remove it. `distance` = 0 returns the cleaned areas. Errors: non-finite distance, or
/// `|distance|` > [`MAX_DISTANCE`].
pub fn offset(path: &Path, distance: f64, join: JoinStyle) -> Result<Path> {
    check_distance("offset distance", distance, true)?;
    let mut budget = 0;
    let flat = flatten_path(path, FLATTEN_TOLERANCE, &mut budget)?;
    let geo_join = join.into();
    let base = areas(&flat);
    let grown = if distance.abs() < 1e-9 {
        base
    } else {
        kasnak_geom::stroke::offset_polygons(&presimplified(&base), distance, geo_join, FLATTEN_TOLERANCE)
    };
    let lines: Vec<Vec<Point>> =
        flat.lines.iter().map(|l| kasnak_geom::simplify(l, OFFSET_PRESIMPLIFY)).collect();
    let strokes =
        kasnak_geom::stroke::stroke(&lines, false, 2.0 * distance.abs(), geo_join, FLATTEN_TOLERANCE);
    Ok(polygons_to_path(&merge(grown, strokes)))
}

/// Fewer nodes within `tolerance` mm (IN-15). Each subpath is flattened, split at its corners
/// (sharp turns) and every stretch between corners is replaced by whichever needs fewer
/// nodes: a polyline (Douglas–Peucker) or a chain of cubic Béziers fitted by least squares
/// (smooth nodes inside the chain, corner nodes at corners). The result never deviates more
/// than `tolerance` from the input; a subpath that would not get fewer nodes is returned
/// unchanged. Degenerate subpaths (no length / no area) are removed. `tolerance` is clamped
/// to [`SIMPLIFY_TOLERANCE_RANGE`]; NaN or negative values are an error.
pub fn simplify(path: &Path, tolerance: f64) -> Result<Path> {
    if !tolerance.is_finite() || tolerance < 0.0 {
        return Err(Error::Invalid(format!(
            "simplify tolerance must be a positive number of mm, got {tolerance}"
        )));
    }
    let tol = tolerance.clamp(SIMPLIFY_TOLERANCE_RANGE.0, SIMPLIFY_TOLERANCE_RANGE.1);
    let clean = sanitize_path(path);
    let mut budget = 0;
    let mut out = Path::new();
    for sp in &clean.subpaths {
        if let Some(s) = simplify_subpath(sp, tol, &mut budget)? {
            out.subpaths.push(s);
        }
    }
    Ok(out)
}

/// Separate islands (AR-14, IN-16): one path per outer outline with its own holes (even-odd
/// nesting), in reading order (top to bottom, then left to right), followed by every open
/// subpath as a path of its own (in input order). When the closed subpaths do not cross or
/// touch each other, the original nodes (curves included) are kept and only re-oriented;
/// otherwise the islands are computed with the even-odd rule on the flattened rings.
pub fn break_apart(path: &Path) -> Result<Vec<Path>> {
    let clean = sanitize_path(path);
    let mut budget = 0;
    let mut closed: Vec<(SubPath, Vec<Point>)> = Vec::new();
    let mut open: Vec<SubPath> = Vec::new();
    for sp in clean.subpaths {
        let flat = flatten_subpath(&sp, FLATTEN_TOLERANCE, &mut budget)?;
        if sp.closed {
            if flat.len() >= 3 && signed_area(&flat).abs() > 1e-9 {
                closed.push((sp, flat));
            }
        } else if flat.len() >= 2 {
            open.push(sp);
        }
    }
    let mut out = match nest_rings(&closed) {
        Some(pieces) => pieces,
        None => {
            let rings: Vec<Vec<Point>> = closed.into_iter().map(|(_, r)| r).collect();
            let mut polys = clean_polygons(&polygons_from_rings(&rings));
            sort_reading_order(&mut polys);
            polys.iter().map(|p| polygons_to_path(std::slice::from_ref(p))).collect()
        }
    };
    out.extend(open.into_iter().map(|sp| Path { subpaths: vec![sp] }));
    Ok(out)
}

/// Split overlapping areas into adjoining pieces (AR-12). `paths` are in sewing order, so the
/// **last is on top**. The result has the same length and order: `result[i]` is the part of
/// `paths[i]` not covered by any later path, extended `overlap` mm under the paths on top of
/// it (so the pieces still interlock after the fabric pulls; the covering area is shrunk by
/// `overlap` before it is cut away, so thin parts on top narrower than `2 × overlap` do not
/// cut). A path that nothing covers is returned with its original nodes (closed subpaths
/// only); a fully covered one gives an empty path. Use [`break_apart`] to separate islands.
/// Open subpaths are ignored. Errors: `overlap` negative, non-finite or > [`MAX_DISTANCE`].
pub fn divide(paths: &[Path], overlap: f64) -> Result<Vec<Path>> {
    check_distance("overlap", overlap, false)?;
    let mut budget = 0;
    let mut all = Vec::with_capacity(paths.len());
    for p in paths {
        all.push(areas(&flatten_path(p, FLATTEN_TOLERANCE, &mut budget)?));
    }
    let mut out = vec![Path::new(); paths.len()];
    let mut cover: Vec<Polygon> = Vec::new();
    for i in (0..paths.len()).rev() {
        let area = &all[i];
        let cut = if cover.is_empty() || overlap <= 0.0 {
            cover.clone()
        } else {
            kasnak_geom::stroke::offset_polygons(
                &presimplified(&cover),
                -overlap,
                kasnak_geom::JoinStyle::Miter,
                FLATTEN_TOLERANCE,
            )
        };
        let piece = if !cut.is_empty()
            && !area.is_empty()
            && bounds_overlap(&kasnak_geom::polygon::bounds(&cut), &kasnak_geom::polygon::bounds(area))
        {
            let rest = kasnak_geom::difference(area, &cut);
            let lost = kasnak_geom::polygon::area(area) - kasnak_geom::polygon::area(&rest);
            (lost > 1e-9).then_some(rest)
        } else {
            None
        };
        out[i] = if let Some(rest) = piece {
            polygons_to_path(&rest)
        } else if area.is_empty() {
            Path::new()
        } else {
            closed_only(&sanitize_path(&paths[i]))
        };
        if !area.is_empty() {
            cover = if cover.is_empty() { area.clone() } else { kasnak_geom::union(&cover, area) };
        }
    }
    Ok(out)
}

/// Cut `path` along the polyline `line` (AR-15). Areas (closed subpaths) are split where the
/// line crosses them completely; every resulting piece (island with its holes) is a path,
/// and neighbouring pieces overlap by `overlap` mm (half on each side of the cut). Open
/// subpaths are split at every crossing with the line; each piece is a path. Pieces are in
/// reading order, areas first. When the line cuts nothing, the result is the (cleaned) input
/// as its only element. Errors: fewer than two valid line points; `overlap` negative,
/// non-finite or > [`MAX_DISTANCE`].
pub fn knife(path: &Path, line: &[Point], overlap: f64) -> Result<Vec<Path>> {
    check_distance("overlap", overlap, false)?;
    let mut cutter: Vec<Point> = Vec::with_capacity(line.len());
    for &p in line.iter().filter(|p| valid_point(**p)) {
        if cutter.last().is_none_or(|q| q.dist(p) > SAME_POINT) {
            cutter.push(p);
        }
    }
    if cutter.len() < 2 {
        return Err(Error::Invalid("the knife line needs at least two different points".into()));
    }
    let clean = sanitize_path(path);
    let mut budget = 0;
    let closed = closed_only(&clean);
    let region = areas(&flatten_path(&closed, FLATTEN_TOLERANCE, &mut budget)?);
    let mut out: Vec<Path> = Vec::new();
    let mut cut_any = false;

    if !region.is_empty() {
        match cut_areas(&region, &cutter, overlap) {
            Some(pieces) => {
                cut_any = true;
                out.extend(pieces.iter().map(|p| polygons_to_path(std::slice::from_ref(p))));
            }
            None => out.push(closed),
        }
    }
    let index = SegmentIndex::new(cutter.windows(2).map(|w| (w[0], w[1])).collect());
    for sp in clean.subpaths.iter().filter(|s| !s.closed) {
        let pts = flatten_subpath(sp, FLATTEN_TOLERANCE, &mut budget)?;
        let pieces = if pts.len() >= 2 { cut_line(&pts, &index) } else { Vec::new() };
        if pieces.len() > 1 {
            cut_any = true;
            out.extend(pieces.iter().map(|p| Path::polyline(p, false)));
        } else {
            out.push(Path { subpaths: vec![sp.clone()] });
        }
    }
    if !cut_any {
        return Ok(if clean.is_empty() { Vec::new() } else { vec![clean] });
    }
    out.retain(|p| !p.is_empty());
    Ok(out)
}

// ----- input clean-up and flattening ----------------------------------------------------

fn check_distance(what: &str, d: f64, signed: bool) -> Result<()> {
    if !d.is_finite() {
        return Err(Error::Invalid(format!("{what} must be a finite number of mm, got {d}")));
    }
    if !signed && d < 0.0 {
        return Err(Error::Invalid(format!("{what} must not be negative, got {d} mm")));
    }
    if d.abs() > MAX_DISTANCE {
        return Err(Error::Invalid(format!("{what} of {d} mm is too large (at most {MAX_DISTANCE} mm)")));
    }
    Ok(())
}

/// The path without invalid nodes and handles, repeated nodes or empty subpaths. Handles
/// that coincide with their node are removed. Open subpaths need two nodes, closed ones two
/// (with curves) or three.
pub(crate) fn sanitize_path(path: &Path) -> Path {
    Path { subpaths: path.subpaths.iter().filter_map(sanitize_subpath).collect() }
}

fn sanitize_subpath(sp: &SubPath) -> Option<SubPath> {
    let handle = |h: Option<Point>, p: Point| h.filter(|h| valid_point(*h) && h.dist(p) > SAME_POINT);
    let mut nodes: Vec<PathNode> = Vec::with_capacity(sp.nodes.len());
    for n in sp.nodes.iter().filter(|n| valid_point(n.p)) {
        let node = PathNode { p: n.p, h_in: handle(n.h_in, n.p), h_out: handle(n.h_out, n.p), kind: n.kind };
        match nodes.last_mut() {
            Some(last) if last.p.dist(node.p) <= SAME_POINT => {
                // A zero-length segment: merge the two nodes.
                last.h_out = node.h_out;
                last.kind = NodeKind::Corner;
            }
            _ => nodes.push(node),
        }
    }
    if sp.closed
        && nodes.len() > 1
        && nodes[0].p.dist(nodes[nodes.len() - 1].p) <= SAME_POINT
        && let Some(last) = nodes.pop()
    {
        nodes[0].h_in = last.h_in;
        nodes[0].kind = NodeKind::Corner;
    }
    let curved = nodes.iter().any(|n| n.h_in.is_some() || n.h_out.is_some());
    let enough = if sp.closed { nodes.len() >= 3 || (nodes.len() == 2 && curved) } else { nodes.len() >= 2 };
    enough.then_some(SubPath { nodes, closed: sp.closed })
}

/// Closed subpaths of a path.
fn closed_only(path: &Path) -> Path {
    Path { subpaths: path.subpaths.iter().filter(|s| s.closed).cloned().collect() }
}

/// A flattened path: closed subpaths as rings (first point not repeated), open ones as lines.
#[derive(Debug, Clone, Default)]
pub(crate) struct FlatPath {
    pub rings: Vec<Vec<Point>>,
    pub lines: Vec<Vec<Point>>,
}

/// Flatten `path` (sanitised first) with `tolerance`; `budget` counts the points of the whole
/// call and fails beyond [`MAX_POINTS`].
pub(crate) fn flatten_path(path: &Path, tolerance: f64, budget: &mut usize) -> Result<FlatPath> {
    let mut flat = FlatPath::default();
    for sp in path.subpaths.iter().filter_map(sanitize_subpath) {
        let pts = flatten_subpath(&sp, tolerance, budget)?;
        if sp.closed {
            if pts.len() >= 3 {
                flat.rings.push(pts);
            }
        } else if pts.len() >= 2 {
            flat.lines.push(pts);
        }
    }
    Ok(flat)
}

fn cubic_point(p0: Point, c1: Point, c2: Point, p3: Point, t: f64) -> Point {
    let s = 1.0 - t;
    p0 * (s * s * s) + c1 * (3.0 * s * s * t) + c2 * (3.0 * s * t * t) + p3 * (t * t * t)
}

/// Flatten one (sanitised) subpath. Cubic segments are cut into the number of uniform pieces
/// given by Wang's bound for the tolerance (at most 4096 per segment); repeated points are
/// removed and a closed subpath does not repeat its first point.
pub(crate) fn flatten_subpath(sp: &SubPath, tolerance: f64, budget: &mut usize) -> Result<Vec<Point>> {
    let n = sp.nodes.len();
    if n == 0 {
        return Ok(Vec::new());
    }
    let tol = tolerance.max(1e-4);
    let mut pts = vec![sp.nodes[0].p];
    let segs = if sp.closed && n > 1 { n } else { n - 1 };
    for i in 0..segs {
        let a = &sp.nodes[i];
        let b = &sp.nodes[(i + 1) % n];
        if a.h_out.is_none() && b.h_in.is_none() {
            pts.push(b.p);
        } else {
            let (p0, c1, c2, p3) = (a.p, a.h_out.unwrap_or(a.p), b.h_in.unwrap_or(b.p), b.p);
            let dd = (p0 - c1 * 2.0 + c2).length().max((c1 - c2 * 2.0 + p3).length());
            let k = (0.75 * dd / tol).sqrt().ceil().clamp(1.0, 4096.0) as usize;
            for j in 1..=k {
                pts.push(cubic_point(p0, c1, c2, p3, j as f64 / k as f64));
            }
        }
        if *budget + pts.len() > MAX_POINTS {
            return Err(too_complex());
        }
    }
    *budget += pts.len();
    pts.dedup_by(|a, b| a.dist(*b) <= SAME_POINT);
    if sp.closed {
        while pts.len() > 1 && pts[0].dist(pts[pts.len() - 1]) <= SAME_POINT {
            pts.pop();
        }
    }
    Ok(pts)
}

fn too_complex() -> Error {
    Error::Invalid(format!("the shape is too complex (more than {MAX_POINTS} points after flattening)"))
}

/// Areas of the closed rings (even-odd).
pub(crate) fn areas(flat: &FlatPath) -> Vec<Polygon> {
    if flat.rings.is_empty() { Vec::new() } else { polygons_from_rings(&flat.rings) }
}

/// Polygons with every ring simplified within [`OFFSET_PRESIMPLIFY`] (the offset cleans up
/// any self-intersection this may create).
fn presimplified(polys: &[Polygon]) -> Vec<Polygon> {
    polys
        .iter()
        .map(|p| {
            Polygon::new(
                kasnak_geom::simplify_ring(&p.outer, OFFSET_PRESIMPLIFY),
                p.holes.iter().map(|h| kasnak_geom::simplify_ring(h, OFFSET_PRESIMPLIFY)).collect(),
            )
        })
        .collect()
}

/// Union of two polygon sets, skipping the overlay when one is empty.
pub(crate) fn merge(a: Vec<Polygon>, b: Vec<Polygon>) -> Vec<Polygon> {
    match (a.is_empty(), b.is_empty()) {
        (true, _) => b,
        (_, true) => a,
        _ => kasnak_geom::union(&a, &b),
    }
}

// ----- results --------------------------------------------------------------------------

/// Ring for a result: nodes closer than [`NODE_GAP`] merged, nodes within [`COLLINEAR`] of the
/// line through their neighbours (and spikes folding back on themselves) removed.
fn clean_ring(ring: &[Point]) -> Vec<Point> {
    let redundant = |a: Point, b: Point, c: Point| dist_point_segment(b, a, c) <= COLLINEAR;
    let mut st: Vec<Point> = Vec::with_capacity(ring.len());
    for &p in ring {
        if st.last().is_some_and(|q| q.dist(p) <= NODE_GAP) {
            continue;
        }
        while st.len() >= 2 && redundant(st[st.len() - 2], st[st.len() - 1], p) {
            st.pop();
        }
        if st.last().is_some_and(|q| q.dist(p) <= NODE_GAP) {
            continue;
        }
        st.push(p);
    }
    // Wrap-around: the closing point and the first point.
    loop {
        let n = st.len();
        if n < 3 {
            break;
        }
        if st[n - 1].dist(st[0]) <= NODE_GAP || redundant(st[n - 2], st[n - 1], st[0]) {
            st.pop();
        } else if redundant(st[n - 1], st[0], st[1]) {
            st.remove(0);
        } else {
            break;
        }
    }
    st
}

/// Is an island or hole worth keeping (large enough and not a sliver)?
fn substantial(area: f64, perimeter: f64) -> bool {
    area >= MIN_ISLAND_AREA && 2.0 * area >= SLIVER_WIDTH * perimeter
}

/// A polygon cleaned for output: rings cleaned and oriented (outer positive = clockwise on
/// screen, holes negative), tiny or sliver holes filled; `None` when the island itself is
/// tiny or a sliver.
fn clean_polygon(poly: &Polygon) -> Option<Polygon> {
    let mut outer = clean_ring(&poly.outer);
    if outer.len() < 3 {
        return None;
    }
    if signed_area(&outer) < 0.0 {
        outer.reverse();
    }
    let mut holes = Vec::new();
    for h in &poly.holes {
        let mut hole = clean_ring(h);
        if hole.len() < 3 || !substantial(signed_area(&hole).abs(), kasnak_geom::polyline::ring_length(&hole))
        {
            continue;
        }
        if signed_area(&hole) > 0.0 {
            hole.reverse();
        }
        holes.push(hole);
    }
    let p = Polygon::new(outer, holes);
    substantial(p.area(), p.perimeter()).then_some(p)
}

/// Clean result polygons (see [`clean_polygon`]), order kept.
pub(crate) fn clean_polygons(polys: &[Polygon]) -> Vec<Polygon> {
    polys.iter().filter_map(clean_polygon).collect()
}

/// Paths from polygons: cleaned (see [`clean_polygon`]), one closed corner-node subpath per
/// ring, outer ring first, polygons in the given order.
pub(crate) fn polygons_to_path(polys: &[Polygon]) -> Path {
    let ring_path =
        |r: &[Point]| SubPath { nodes: r.iter().copied().map(PathNode::corner).collect(), closed: true };
    let mut subpaths = Vec::new();
    for p in clean_polygons(polys) {
        subpaths.push(ring_path(&p.outer));
        subpaths.extend(p.holes.iter().map(|h| ring_path(h)));
    }
    Path { subpaths }
}

/// Sort polygons top to bottom, then left to right (by bounding box).
fn sort_reading_order(polys: &mut [Polygon]) {
    polys.sort_by(|a, b| {
        let (ba, bb) = (a.bounds(), b.bounds());
        ba.min.y.total_cmp(&bb.min.y).then(ba.min.x.total_cmp(&bb.min.x))
    });
}

fn bounds_overlap(a: &kasnak_core::Rect, b: &kasnak_core::Rect) -> bool {
    !a.is_empty()
        && !b.is_empty()
        && a.min.x <= b.max.x
        && b.min.x <= a.max.x
        && a.min.y <= b.max.y
        && b.min.y <= a.max.y
}

/// Reverse the direction of a subpath (handles swap sides).
fn reversed(sp: &SubPath) -> SubPath {
    SubPath {
        nodes: sp
            .nodes
            .iter()
            .rev()
            .map(|n| PathNode { p: n.p, h_in: n.h_out, h_out: n.h_in, kind: n.kind })
            .collect(),
        closed: sp.closed,
    }
}

// ----- break apart ----------------------------------------------------------------------

/// Group closed subpaths into islands by nesting when no two rings cross or touch (and no ring
/// crosses itself). `None` when they do.
fn nest_rings(closed: &[(SubPath, Vec<Point>)]) -> Option<Vec<Path>> {
    if closed.is_empty() {
        return Some(Vec::new());
    }
    // Every segment with its ring and index; any contact other than between neighbouring
    // segments of the same ring means the rings are not simply nested.
    let mut segs = Vec::new();
    let mut owner = Vec::new();
    for (r, (_, ring)) in closed.iter().enumerate() {
        let n = ring.len();
        for i in 0..n {
            segs.push((ring[i], ring[(i + 1) % n]));
            owner.push((r, i, n));
        }
    }
    let index = SegmentIndex::new(segs.clone());
    if index.len() != segs.len() {
        return None;
    }
    for (k, (a, b)) in segs.iter().enumerate() {
        let (r, i, n) = owner[k];
        for c in index.crossings(*a, *b) {
            if c.segment == k {
                continue;
            }
            let (r2, j, _) = owner[c.segment];
            let neighbours = r2 == r && (j == (i + 1) % n || i == (j + 1) % n);
            if !neighbours {
                return None;
            }
        }
    }
    // Nesting depth by containment (rings do not touch, so any vertex decides).
    let bounds: Vec<kasnak_core::Rect> =
        closed.iter().map(|(_, r)| kasnak_geom::polyline::bounds(r)).collect();
    let area: Vec<f64> = closed.iter().map(|(_, r)| signed_area(r).abs()).collect();
    let m = closed.len();
    let mut parents: Vec<Vec<usize>> = vec![Vec::new(); m];
    for i in 0..m {
        for j in 0..m {
            if i == j || area[j] <= area[i] {
                continue;
            }
            let (bi, bj) = (bounds[i], bounds[j]);
            if bi.min.x < bj.min.x || bi.min.y < bj.min.y || bi.max.x > bj.max.x || bi.max.y > bj.max.y {
                continue;
            }
            if kasnak_geom::point_in_ring(&closed[j].1, closed[i].1[0]) {
                parents[i].push(j);
            }
        }
    }
    let depth: Vec<usize> = parents.iter().map(|p| p.len()).collect();
    let mut islands: Vec<(usize, Vec<usize>)> =
        (0..m).filter(|&i| depth[i].is_multiple_of(2)).map(|i| (i, Vec::new())).collect();
    for i in (0..m).filter(|&i| !depth[i].is_multiple_of(2)) {
        // The innermost container is the island this hole belongs to.
        if let Some(&parent) = parents[i].iter().max_by_key(|&&j| depth[j])
            && let Some(island) = islands.iter_mut().find(|(o, _)| *o == parent)
        {
            island.1.push(i);
        }
    }
    islands.sort_by(|(a, _), (b, _)| {
        bounds[*a].min.y.total_cmp(&bounds[*b].min.y).then(bounds[*a].min.x.total_cmp(&bounds[*b].min.x))
    });
    let oriented = |i: usize, outer: bool| {
        let (sp, ring) = &closed[i];
        let positive = signed_area(ring) > 0.0;
        if positive == outer { sp.clone() } else { reversed(sp) }
    };
    let perimeter = |i: usize| kasnak_geom::polyline::ring_length(&closed[i].1);
    Some(
        islands
            .into_iter()
            .filter_map(|(o, holes)| {
                // Tiny or sliver holes are filled, tiny or sliver islands dropped (D-47).
                let holes: Vec<usize> =
                    holes.into_iter().filter(|&h| substantial(area[h], perimeter(h))).collect();
                let net = area[o] - holes.iter().map(|&h| area[h]).sum::<f64>();
                let perim = perimeter(o) + holes.iter().map(|&h| perimeter(h)).sum::<f64>();
                if !substantial(net, perim) {
                    return None;
                }
                let mut subpaths = vec![oriented(o, true)];
                subpaths.extend(holes.into_iter().map(|h| oriented(h, false)));
                Some(Path { subpaths })
            })
            .collect(),
    )
}

// ----- knife ----------------------------------------------------------------------------

/// Pieces of `region` cut along `line`, overlapping by `overlap`; `None` when the line does
/// not separate anything.
fn cut_areas(region: &[Polygon], line: &[Point], overlap: f64) -> Option<Vec<Polygon>> {
    let b = kasnak_geom::polygon::bounds(region).union(&kasnak_geom::polyline::bounds(line));
    let diag = b.width().k_hypot(b.height());
    // Half-width of the cutting band: far above the overlay's integer resolution, far below
    // anything visible.
    let eps = (diag * 1e-6).max(1e-4);
    let band =
        kasnak_geom::stroke::stroke(&[line.to_vec()], false, 2.0 * eps, kasnak_geom::JoinStyle::Miter, eps);
    if band.is_empty() {
        return None;
    }
    let parts = kasnak_geom::difference(region, &band);
    if parts.len() <= region.len() {
        return None;
    }
    // Grow every part back over the band — exactly to the knife line, which also closes the
    // slits of partial cuts — plus half the overlap, but never outside the original area.
    let grow = eps + overlap / 2.0;
    let mut pieces: Vec<Polygon> = parts
        .iter()
        .filter_map(|q| {
            let grown = kasnak_geom::stroke::offset_polygons(
                std::slice::from_ref(q),
                grow,
                kasnak_geom::JoinStyle::Miter,
                FLATTEN_TOLERANCE,
            );
            let clipped = kasnak_geom::intersection(&grown, region);
            clipped.into_iter().max_by(|a, b| a.area().total_cmp(&b.area()))
        })
        .filter_map(|p| clean_polygon(&p))
        .collect();
    if pieces.len() <= clean_polygons(region).len() {
        return None;
    }
    sort_reading_order(&mut pieces);
    Some(pieces)
}

/// Split an open polyline at its crossings with the indexed knife segments.
fn cut_line(pts: &[Point], knife: &SegmentIndex) -> Vec<Vec<Point>> {
    let mut out: Vec<Vec<Point>> = Vec::new();
    let mut cur: Vec<Point> = vec![pts[0]];
    for w in pts.windows(2) {
        let (a, b) = (w[0], w[1]);
        for c in knife.crossings(a, b) {
            let p = c.point;
            if cur.last().is_some_and(|q| q.dist(p) <= 1e-6) {
                // Crossing at the piece start (a vertex already split there).
                if cur.len() == 1 {
                    continue;
                }
                if let Some(last) = cur.last_mut() {
                    *last = p;
                }
            } else {
                cur.push(p);
            }
            out.push(std::mem::replace(&mut cur, vec![p]));
        }
        if cur.last().is_none_or(|q| q.dist(b) > SAME_POINT) {
            cur.push(b);
        }
    }
    out.push(cur);
    out.retain(|p| p.len() >= 2 && kasnak_geom::polyline::length(p) > 1e-6);
    out
}

// ----- simplify -------------------------------------------------------------------------

/// A sharp turn: the chords to the points `support` mm before and after turn by more than this.
const CORNER_ANGLE: f64 = 35.0 * std::f64::consts::PI / 180.0;

/// Point on a polyline at arc length `s` (`cum` = cumulative lengths, closed rings wrap).
fn point_at(pts: &[Point], cum: &[f64], total: f64, closed: bool, s: f64) -> Point {
    let n = pts.len();
    let s = if closed && total > 0.0 { s.rem_euclid(total) } else { s.clamp(0.0, total) };
    // cum has n entries for open lines and n + 1 (closing segment) for rings.
    let i = cum.partition_point(|&c| c <= s).clamp(1, cum.len() - 1);
    let (a, b) = (pts[(i - 1) % n], pts[i % n]);
    let seg = cum[i] - cum[i - 1];
    if seg <= 0.0 { a } else { a.lerp(b, ((s - cum[i - 1]) / seg).clamp(0.0, 1.0)) }
}

fn cumulative(pts: &[Point], closed: bool) -> Vec<f64> {
    let n = pts.len();
    let mut cum = Vec::with_capacity(n + 1);
    let mut acc = 0.0;
    cum.push(0.0);
    for i in 1..n {
        acc += pts[i - 1].dist(pts[i]);
        cum.push(acc);
    }
    if closed && n > 1 {
        acc += pts[n - 1].dist(pts[0]);
        cum.push(acc);
    }
    cum
}

/// Insert points so that no segment is longer than `spacing` (original points are kept).
fn densify(pts: &[Point], closed: bool, spacing: f64, budget: &mut usize) -> Result<Vec<Point>> {
    let n = pts.len();
    let segs = if closed { n } else { n - 1 };
    let mut out = Vec::with_capacity(n);
    for i in 0..segs {
        let (a, b) = (pts[i], pts[(i + 1) % n]);
        out.push(a);
        let k = (a.dist(b) / spacing).ceil();
        if k > 1.0 {
            if *budget as f64 + out.len() as f64 + k > MAX_POINTS as f64 {
                return Err(too_complex());
            }
            let k = k as usize;
            for j in 1..k {
                out.push(a.lerp(b, j as f64 / k as f64));
            }
        }
    }
    if !closed {
        out.push(pts[n - 1]);
    }
    *budget += out.len();
    Ok(out)
}

/// Indices of the corners of a densified polyline (sorted). End points of open lines are not
/// included.
fn find_corners(pts: &[Point], closed: bool, support: f64) -> Vec<usize> {
    let n = pts.len();
    if n < 3 {
        return Vec::new();
    }
    let cum = cumulative(pts, closed);
    let total = *cum.last().unwrap_or(&0.0);
    let local = |i: usize| -> f64 {
        if !closed && (i == 0 || i == n - 1) {
            return 0.0;
        }
        turn_angle(pts[(i + n - 1) % n], pts[i], pts[(i + 1) % n])
    };
    let range = if closed { 0..n } else { 1..n - 1 };
    let chord: Vec<f64> = (0..n)
        .map(|i| {
            if !range.contains(&i) {
                return 0.0;
            }
            let a = point_at(pts, &cum, total, closed, cum[i] - support);
            let b = point_at(pts, &cum, total, closed, cum[i] + support);
            turn_angle(a, pts[i], b)
        })
        .collect();
    let cand: Vec<bool> = chord.iter().map(|&a| a > CORNER_ANGLE).collect();
    if !cand.iter().any(|&c| c) {
        return Vec::new();
    }
    // Groups of consecutive candidates (cyclic for rings).
    let mut groups: Vec<Vec<usize>> = Vec::new();
    if closed && cand.iter().all(|&c| c) {
        groups.push((0..n).collect());
    } else {
        let start = if closed { (0..n).find(|&i| !cand[i]).unwrap_or(0) } else { 0 };
        let mut cur: Vec<usize> = Vec::new();
        for k in 0..n {
            let i = (start + k) % n;
            if cand[i] {
                cur.push(i);
            } else if !cur.is_empty() {
                groups.push(std::mem::take(&mut cur));
            }
        }
        if !cur.is_empty() {
            groups.push(cur);
        }
    }
    let arc = |i: usize, j: usize| -> f64 {
        let d = (cum[i] - cum[j]).abs();
        if closed { d.min(total - d) } else { d }
    };
    let mut corners = Vec::new();
    for g in groups {
        // The sharpest vertex, then other sharp vertices at least `support` away.
        let mut order = g.clone();
        order.sort_by(|&a, &b| local(b).total_cmp(&local(a)).then(chord[b].total_cmp(&chord[a])));
        let mut picked: Vec<usize> = Vec::new();
        for i in order {
            if picked.is_empty()
                || (local(i) >= 60f64.to_radians() && picked.iter().all(|&j| arc(i, j) >= support))
            {
                picked.push(i);
            }
        }
        corners.extend(picked);
    }
    corners.sort_unstable();
    corners.dedup();
    corners
}

/// Unit tangent at the start of `run` (direction of travel), estimated over `reach` mm.
fn start_tangent(run: &[Point], reach: f64) -> Point {
    let mut acc = 0.0;
    for w in run.windows(2) {
        acc += w[0].dist(w[1]);
        if acc >= reach {
            return (w[1] - run[0]).normalized();
        }
    }
    (run[run.len() - 1] - run[0]).normalized()
}

/// Simplified stretch between two corners.
enum Stretch {
    Lines(Vec<Point>),
    Curves(Vec<kasnak_geom::fit::Cubic>),
}

fn simplify_stretch(run: &[Point], t0: Option<Point>, t1: Option<Point>, tol: f64) -> Stretch {
    let lines = kasnak_geom::simplify(run, tol);
    let segments = lines.len().saturating_sub(1);
    if segments <= 1 || run.len() < 3 {
        return Stretch::Lines(lines);
    }
    let len = kasnak_geom::polyline::length(run);
    let reach = (2.0 * tol).min(len / 3.0);
    let t0 = t0.unwrap_or_else(|| start_tangent(run, reach));
    let t1 = t1.unwrap_or_else(|| {
        let rev: Vec<Point> = run.iter().rev().copied().collect();
        -start_tangent(&rev, reach)
    });
    match kasnak_geom::fit::fit_cubics_within(run, t0, t1, tol, segments - 1) {
        Some(c) if !c.is_empty() && c.len() < segments => Stretch::Curves(c),
        _ => Stretch::Lines(lines),
    }
}

fn simplify_subpath(sp: &SubPath, tol: f64, budget: &mut usize) -> Result<Option<SubPath>> {
    // Polylines flatten exactly; curves get a fifth of the tolerance.
    let curved = sp.nodes.iter().any(|n| n.h_in.is_some() || n.h_out.is_some());
    let ft = if curved { (tol * 0.2).clamp(0.001, FLATTEN_TOLERANCE) } else { 0.0 };
    let flat = flatten_subpath(sp, ft, budget)?;
    let closed = sp.closed;
    if closed && (flat.len() < 3 || signed_area(&flat).abs() <= 1e-9) {
        return Ok(None);
    }
    if !closed && (flat.len() < 2 || kasnak_geom::polyline::length(&flat) <= 1e-9) {
        return Ok(None);
    }
    // Errors are measured at the samples; keep a small margin for the curve between them.
    let fit_tol = 0.95 * tol - ft;
    let spacing = tol.clamp(0.02, 1.0);
    let pts = densify(&flat, closed, spacing, budget)?;
    let support = (3.0 * tol).max(2.0 * spacing);
    let corners = find_corners(&pts, closed, support);
    let n = pts.len();

    // Stretches between corners (with explicit tangents for a corner-free ring).
    let mut stretches: Vec<Stretch> = Vec::new();
    if closed && corners.is_empty() {
        let mut run = pts.clone();
        run.push(pts[0]);
        let t = (pts[1] - pts[n - 1]).normalized();
        stretches.push(simplify_stretch(&run, Some(t), Some(t), fit_tol));
    } else {
        let mut cuts = corners.clone();
        if !closed {
            if cuts.first() != Some(&0) {
                cuts.insert(0, 0);
            }
            if cuts.last() != Some(&(n - 1)) {
                cuts.push(n - 1);
            }
        }
        let count = if closed { cuts.len() } else { cuts.len() - 1 };
        for k in 0..count {
            let a = cuts[k];
            let b = if k + 1 < cuts.len() { cuts[k + 1] } else { cuts[0] + n };
            let run: Vec<Point> = (a..=b).map(|i| pts[i % n]).collect();
            stretches.push(simplify_stretch(&run, None, None, fit_tol));
        }
    }

    // Nodes.
    let mut nodes: Vec<PathNode> = Vec::new();
    let single_loop = closed && corners.is_empty();
    for st in &stretches {
        match st {
            Stretch::Lines(p) => {
                if nodes.is_empty() {
                    nodes.push(PathNode::corner(p[0]));
                }
                nodes.extend(p[1..].iter().map(|q| PathNode::corner(*q)));
            }
            Stretch::Curves(cs) => {
                if nodes.is_empty() {
                    nodes.push(PathNode::corner(cs[0][0]));
                }
                for (j, c) in cs.iter().enumerate() {
                    let (off, inside) = kasnak_geom::fit::straightness(c);
                    let straight = inside && off <= fit_tol * 0.1;
                    if !straight && let Some(last) = nodes.last_mut() {
                        last.h_out = Some(c[1]);
                    }
                    let smooth = j + 1 < cs.len();
                    nodes.push(PathNode {
                        p: c[3],
                        h_in: (!straight).then_some(c[2]),
                        h_out: None,
                        kind: if smooth { NodeKind::Smooth } else { NodeKind::Corner },
                    });
                }
            }
        }
    }
    if closed
        && nodes.len() > 1
        && let Some(last) = nodes.pop()
    {
        nodes[0].h_in = last.h_in;
        if single_loop && (nodes[0].h_in.is_some() || nodes[0].h_out.is_some()) {
            nodes[0].kind = NodeKind::Smooth;
        }
    }
    let candidate = SubPath { nodes, closed };
    let valid = match sanitize_subpath(&candidate) {
        Some(c) => c.nodes.len() == candidate.nodes.len(),
        None => false,
    };
    Ok(Some(if valid && candidate.nodes.len() < sp.nodes.len() { candidate } else { sp.clone() }))
}
