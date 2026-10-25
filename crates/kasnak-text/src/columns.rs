//! Satin columns for outline fonts (LT-24) and for shadow areas (LT-17).
//!
//! A glyph outline (TrueType / OpenType) is a set of closed areas. Automatic satin of a
//! closed path cannot follow branches, so before LT-24 branched letters (A E K T a e k …)
//! were filled. Here every branched area is split into satin **columns** along its skeleton,
//! the way a digitizer would draw them:
//!
//! 1. **Skeleton** (`kasnak_geom::skeleton`): nodes (ends, junctions) and branches with the
//!    local stroke radius.
//! 2. **Joins.** At every junction the two branches that continue each other best (angle
//!    ≥ [`THROUGH_MIN_DEG`]) form one column running *through* the junction; the others
//!    end at it (a "T": cut `r_J − overlap` from the junction centre, so they tuck under
//!    the through column). Chains of joined branches become columns; closed chains (bowls)
//!    become satin rings.
//! 3. **Corners.** A column whose centre line turns by more than [`CORNER_SPLIT_DEG`] (L, V,
//!    the bowls of B, the apex of A) is split there; both pieces are extended along their
//!    direction to the outline so the corner is covered twice (overlap, no gap).
//! 4. **Rails.** The centre line is resampled; at every sample rays perpendicular to it
//!    find the outline on both sides (capped at the local stroke radius, so columns do not
//!    flow into a branch that leaves on that side). Rungs every ~1 mm keep the stitches
//!    perpendicular to the stroke. Leaf ends are extended to the outline.
//! 5. **Stitch choice per column** (width = median rail distance): below
//!    [`RUN_BELOW_MM`] a running stitch along the centre (hairlines); up to
//!    [`MIN_COLUMN_MM`] widened to it (5 mm caps stay legible); above
//!    `AUTO_SATIN_MAX_WIDTH_MM` tatami fill of the column area (blobs) unless satin was
//!    requested explicitly; otherwise satin (`Shape::Column`).
//! 6. **Route** inside the letter: an exact search over (sewn set, needle position) for up
//!    to [`MAX_EXACT_ROUTE`] columns (greedy above) picks order, direction and whether each
//!    column ends back at its start (lettering underlay out, satin back) or at the far end
//!    (edge-run underlay). Between columns the needle travels hidden along the centre lines
//!    of columns **not sewn yet** (`Text "A" (travel)` runs); otherwise it jumps.
//!
//! Plain strokes and rings (no junction: l I C S o O D) keep the closed-path auto satin of
//! the stitch generator, exactly as before. If a decomposition covers less than
//! [`MIN_COVERAGE`] of the area, the area falls back to the old choice (fill / auto satin).

use std::collections::HashMap;
use std::hash::{Hash, Hasher};

use kasnak_core::{
    FillParams, GlyphStitch, Path, Point, RunParams, SatinParams, StitchKind, SubPath, TextSpec, Underlay,
    UnderlayKind,
};
use kasnak_geom::polyline::ArcPolyline;
use kasnak_geom::{Polygon, Skeleton, SkeletonOptions};

use crate::info::MIN_COLUMN_MM;
use crate::layout::{ColumnRails, Part, ShapedLine};
use crate::outline::{AUTO_SATIN_MAX_WIDTH_MM, GLYPH_FILL_ANGLE_DEG, TINY_OUTLINE_TEXT_MM};
use crate::stroke::{lettering_underlay, run_length};

/// Strokes narrower than this (mm) are sewn as a running stitch along their centre.
pub const RUN_BELOW_MM: f64 = 0.45;
/// Two branches meeting at a junction form one column through it when the angle between
/// them is at least this (degrees).
pub const THROUGH_MIN_DEG: f64 = 110.0;
/// Columns are split where their centre line turns by more than this (degrees).
pub const CORNER_SPLIT_DEG: f64 = 55.0;
/// Below this share of the area covered by the columns the area falls back to fill.
pub const MIN_COVERAGE: f64 = 0.85;
/// Largest number of columns routed exactly (more: greedy nearest choice).
pub const MAX_EXACT_ROUTE: usize = 8;
/// Shadow pieces narrower than this (mm) are dropped.
const MIN_PIECE_WIDTH: f64 = 0.3;
/// Stitch length of hidden travel runs (mm), as for the built-in fonts.
const TRAVEL_STITCH_MM: f64 = 1.5;
/// Penalty of a jump (needle moves without a hidden path) in route costs.
const JUMP_COST: f64 = 1000.0;

/// Column decompositions computed during one expansion, by outline and settings.
#[derive(Default)]
pub(crate) struct Cache {
    map: HashMap<u64, Vec<Part>>,
}

/// Settings of one decomposition.
#[derive(Clone, Copy)]
struct Style<'a> {
    /// Satin requested explicitly (wide columns stay satin).
    explicit_satin: bool,
    pull_comp: f64,
    run_length: f64,
    fill_angle: f64,
    underlay: &'a Underlay,
    /// Keep the closed-path auto satin for plain strokes and rings (glyphs).
    keep_simple: bool,
}

fn hash_path(h: &mut impl Hasher, path: &Path) {
    for s in &path.subpaths {
        s.closed.hash(h);
        for n in &s.nodes {
            for p in [Some(n.p), n.h_in, n.h_out].into_iter().flatten() {
                p.x.to_bits().hash(h);
                p.y.to_bits().hash(h);
            }
        }
    }
}

fn style_for<'a>(spec: &TextSpec, underlay: &'a Underlay, explicit_satin: bool) -> Style<'a> {
    Style {
        explicit_satin,
        pull_comp: (0.2 + 0.3 * (spec.weight - 1.0)).clamp(0.0, 1.0),
        run_length: run_length(spec.height_mm),
        fill_angle: GLYPH_FILL_ANGLE_DEG,
        underlay,
        keep_simple: true,
    }
}

/// Replace the parts of outline-font glyphs by satin columns (LT-24): `GlyphStitch::Auto`
/// at [`TINY_OUTLINE_TEXT_MM`] and above, and explicit `Satin`. Fill and run choices, tiny
/// text and stroke fonts are left alone.
pub(crate) fn apply(lines: &mut [ShapedLine], spec: &TextSpec, underlay: &Underlay, cache: &mut Cache) {
    let explicit = match spec.glyph_stitch {
        GlyphStitch::Auto if spec.height_mm >= TINY_OUTLINE_TEXT_MM => false,
        GlyphStitch::Satin => true,
        _ => return,
    };
    let style = style_for(spec, underlay, explicit);
    for glyph in lines.iter_mut().flatten() {
        let Some(outline) = &glyph.outline else { continue };
        let mut h = std::collections::hash_map::DefaultHasher::new();
        hash_path(&mut h, outline);
        spec.height_mm.to_bits().hash(&mut h);
        spec.weight.to_bits().hash(&mut h);
        explicit.hash(&mut h);
        format!("{underlay:?}").hash(&mut h);
        let key = h.finish();
        if let Some(parts) = cache.map.get(&key) {
            glyph.parts = parts.clone();
            continue;
        }
        let polys = kasnak_geom::polygons_from_path(outline, 0.02);
        let old = std::mem::take(&mut glyph.parts);
        let parts = area_parts_with(&polys, &style).unwrap_or(old);
        cache.map.insert(key, parts.clone());
        glyph.parts = parts;
    }
}

/// Sew an arbitrary area (shadows): satin columns for narrow pieces, tatami for wide ones,
/// running stitch for hairlines; pieces narrower than 0.3 mm are dropped.
pub(crate) fn area_parts(
    region: &[Polygon],
    spec: &TextSpec,
    underlay: &Underlay,
    _cache: &mut Cache,
) -> Vec<Part> {
    let mut style = style_for(spec, underlay, false);
    style.keep_simple = false;
    if let Some(a) = spec.angle_deg {
        style.fill_angle = a;
    }
    let pieces: Vec<Polygon> = region
        .iter()
        .filter(|p| {
            p.area() > 0.05 && kasnak_geom::width_estimate(std::slice::from_ref(*p)) >= MIN_PIECE_WIDTH
        })
        .cloned()
        .collect();
    area_parts_with(&pieces, &style).unwrap_or_default()
}

/// Parts for a set of polygons (each sewn on its own, left to right). `None` if nothing
/// could be built for an area that needs columns (callers keep the old parts).
fn area_parts_with(polys: &[Polygon], style: &Style) -> Option<Vec<Part>> {
    let mut order: Vec<&Polygon> = polys.iter().filter(|p| p.area() > 1e-6).collect();
    order.sort_by(|a, b| a.bounds().min.x.total_cmp(&b.bounds().min.x));
    let mut parts = Vec::new();
    for poly in order {
        parts.extend(polygon_parts(poly, style));
    }
    if parts.is_empty() && !polys.is_empty() { None } else { Some(parts) }
}

fn polygon_path(poly: &Polygon) -> Path {
    let mut path = Path::default();
    for r in poly.rings() {
        path.subpaths.push(SubPath { nodes: Path::polyline(r, true).subpaths.remove(0).nodes, closed: true });
    }
    path
}

fn satin(style: &Style) -> StitchKind {
    StitchKind::Satin(SatinParams { pull_comp: style.pull_comp, ..SatinParams::default() })
}

fn fill(style: &Style) -> StitchKind {
    StitchKind::Fill(FillParams {
        angle_deg: style.fill_angle,
        pull_comp: style.pull_comp,
        ..FillParams::default()
    })
}

/// The old (pre-LT-24) choice for one area: auto satin for strokes up to the satin limit
/// (or explicit satin), fill otherwise.
fn fallback(poly: &Polygon, style: &Style) -> Vec<Part> {
    let path = polygon_path(poly);
    let w = kasnak_geom::width_estimate(std::slice::from_ref(poly));
    if style.explicit_satin || (style.keep_simple && w <= AUTO_SATIN_MAX_WIDTH_MM) {
        vec![Part::new(path, satin(style))]
    } else {
        vec![Part::new(path, fill(style))]
    }
}

/// Parts of one connected area.
fn polygon_parts(poly: &Polygon, style: &Style) -> Vec<Part> {
    let w_est = kasnak_geom::width_estimate(std::slice::from_ref(poly));
    if !(w_est.is_finite() && w_est > 0.0) {
        return Vec::new();
    }
    // Prune ourselves: the generic pruning removes short arms (the cross-bar of t, f).
    let opts = SkeletonOptions {
        // Shadow pieces (no glyph fallback) use a coarser grid: they are many and simple.
        cell: (w_est / if style.keep_simple { 10.0 } else { 6.0 }).clamp(0.01, 1.0),
        prune_ratio: 0.0,
        ..SkeletonOptions::default()
    };
    let mut sk = kasnak_geom::skeleton(std::slice::from_ref(poly), &opts);
    prune_spurs(&mut sk);
    if sk.is_empty() {
        // A dot: auto satin (glyphs) or a small fill (shadows).
        return if style.keep_simple {
            fallback(poly, style)
        } else {
            vec![Part::new(polygon_path(poly), fill(style))]
        };
    }
    let junctions = sk.nodes.iter().filter(|n| n.degree >= 3).count();
    let ends = sk.nodes.iter().filter(|n| n.degree == 1).count();
    let simple = junctions == 0 && ends == if poly.holes.is_empty() { 2 } else { 0 } && poly.holes.len() <= 1;
    // Plain strokes and rings keep the auto satin unless they turn a sharp corner (L, V).
    match decompose(poly, &sk, style, simple && style.keep_simple) {
        Some(parts) => parts,
        None if style.keep_simple => fallback(poly, style),
        None => vec![Part::new(polygon_path(poly), fill(style))],
    }
}

// ---- chains ---------------------------------------------------------------------------------

/// How a column end meets the rest of the letter.
#[derive(Debug, Clone, Copy, PartialEq)]
enum End {
    /// A free stroke end: extended to the outline.
    Leaf,
    /// Ends at junction `hub` (index into the hub list) under a through column.
    Tee(usize),
    /// Split at a corner (hub = the corner point): extended along its direction.
    Corner(usize),
}

#[derive(Debug, Clone)]
struct Chain {
    pts: Vec<Point>,
    radii: Vec<f64>,
    closed: bool,
    start: End,
    end: End,
    /// Hubs the chain passes through (junctions joined through), by point index.
    through: Vec<(usize, usize)>,
}

/// Direction leaving node `at` along branch `b` (from its start if `from_start`).
fn leaving_dir(sk: &Skeleton, b: usize, from_start: bool) -> Point {
    let br = &sk.branches[b];
    let pts: Vec<Point> =
        if from_start { br.points.clone() } else { br.points.iter().rev().copied().collect() };
    let node = if from_start { br.a } else { br.b };
    let r = sk.nodes[node].radius;
    let len = kasnak_geom::polyline::length(&pts);
    let d = (1.5 * r).max(0.3).min(len * 0.5).max(1e-6);
    let arc = ArcPolyline::new(&pts, false);
    (arc.point_at(d) - pts[0]).normalized()
}

fn build_chains(sk: &Skeleton, hubs: &mut Vec<(Point, f64)>) -> Vec<Chain> {
    let nb = sk.branches.len();
    // Ends at every node: (branch, at start?).
    let mut at_node: Vec<Vec<(usize, bool)>> = vec![Vec::new(); sk.nodes.len()];
    for (i, b) in sk.branches.iter().enumerate() {
        at_node[b.a].push((i, true));
        at_node[b.b].push((i, false));
    }
    // Pair the straightest continuations at junctions.
    let mut partner: HashMap<(usize, bool), (usize, bool)> = HashMap::new();
    let mut hub_of_node: HashMap<usize, usize> = HashMap::new();
    for (n, ends) in at_node.iter().enumerate() {
        if ends.len() < 3 {
            continue;
        }
        hub_of_node.insert(n, hubs.len());
        hubs.push((sk.nodes[n].pos, sk.nodes[n].radius));
        let dirs: Vec<Point> = ends.iter().map(|&(b, s)| leaving_dir(sk, b, s)).collect();
        let mut cands: Vec<(f64, usize, usize)> = Vec::new();
        for i in 0..ends.len() {
            for j in i + 1..ends.len() {
                let ang = dirs[i].dot(dirs[j]).clamp(-1.0, 1.0).acos().to_degrees();
                if ang >= THROUGH_MIN_DEG {
                    cands.push((ang, i, j));
                }
            }
        }
        cands.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut used = vec![false; ends.len()];
        for (_, i, j) in cands {
            if !used[i] && !used[j] {
                used[i] = true;
                used[j] = true;
                partner.insert(ends[i], ends[j]);
                partner.insert(ends[j], ends[i]);
            }
        }
    }
    let node_of = |(b, s): (usize, bool)| if s { sk.branches[b].a } else { sk.branches[b].b };
    let end_kind = |e: (usize, bool)| -> End {
        let n = node_of(e);
        match hub_of_node.get(&n) {
            Some(&h) => End::Tee(h),
            None => End::Leaf,
        }
    };
    let mut visited = vec![false; nb];
    let mut chains = Vec::new();
    // Walk from an end entering branch `b` at its start (`s`) or end.
    let walk = |start: (usize, bool), visited: &mut Vec<bool>| -> Chain {
        let mut pts: Vec<Point> = Vec::new();
        let mut radii: Vec<f64> = Vec::new();
        let mut through = Vec::new();
        let mut cur = start;
        let mut closed = false;
        let last_end;
        loop {
            let (b, s) = cur;
            visited[b] = true;
            let br = &sk.branches[b];
            let (p, r): (Vec<Point>, Vec<f64>) = if s {
                (br.points.clone(), br.radii.clone())
            } else {
                (br.points.iter().rev().copied().collect(), br.radii.iter().rev().copied().collect())
            };
            let skip = usize::from(!pts.is_empty());
            pts.extend_from_slice(&p[skip..]);
            radii.extend_from_slice(&r[skip..]);
            let far = (b, !s);
            match partner.get(&far) {
                Some(&next) if next == start => {
                    closed = true;
                    if let Some(&h) = hub_of_node.get(&node_of(far)) {
                        through.push((h, 0));
                    }
                    last_end = far;
                    break;
                }
                Some(&next) if !visited[next.0] => {
                    if let Some(&h) = hub_of_node.get(&node_of(far)) {
                        through.push((h, pts.len() - 1));
                    }
                    cur = next;
                }
                _ => {
                    last_end = far;
                    break;
                }
            }
        }
        if closed && pts.len() > 2 && pts[0].dist(pts[pts.len() - 1]) < 1e-9 {
            pts.pop();
            radii.pop();
        }
        Chain { pts, radii, closed, start: end_kind(start), end: end_kind(last_end), through }
    };
    // Open chains start at ends without a partner.
    for b in 0..nb {
        for s in [true, false] {
            if !visited[b] && !partner.contains_key(&(b, s)) {
                let c = walk((b, s), &mut visited);
                chains.push(c);
            }
        }
    }
    // What is left are closed chains (loops of joined branches).
    for b in 0..nb {
        if !visited[b] {
            let c = walk((b, true), &mut visited);
            chains.push(c);
        }
    }
    chains.retain(|c| c.pts.len() >= 2);
    chains
}

/// Uniform resampling of a chain (centre and radii) at about `step`, lightly smoothed.
fn resample_chain(c: &Chain, step: f64) -> (Vec<Point>, Vec<f64>) {
    let arc = ArcPolyline::new(&c.pts, c.closed);
    let len = arc.length();
    let n = ((len / step).ceil() as usize).max(1);
    let count = if c.closed { n } else { n + 1 };
    let radius_at = |s: f64| -> f64 {
        let (i, t) = arc.locate(s);
        let j = (i + 1) % c.radii.len().max(1);
        let ri = c.radii.get(i).copied().unwrap_or(0.0);
        let rj = c.radii.get(j).copied().unwrap_or(ri);
        ri + (rj - ri) * t
    };
    let mut pts: Vec<Point> = (0..count).map(|k| arc.point_at(len * k as f64 / n as f64)).collect();
    let radii: Vec<f64> = (0..count).map(|k| radius_at(len * k as f64 / n as f64)).collect();
    // Moving average (window ±2), ends fixed on open chains.
    for _ in 0..2 {
        let src = pts.clone();
        let m = src.len();
        for i in 0..m {
            if !c.closed && (i == 0 || i + 1 == m) {
                continue;
            }
            let at = |k: isize| -> Point {
                let k = if c.closed {
                    k.rem_euclid(m as isize) as usize
                } else {
                    k.clamp(0, m as isize - 1) as usize
                };
                src[k]
            };
            let i = i as isize;
            pts[i as usize] = (at(i - 2) + at(i - 1) + at(i) + at(i + 1) + at(i + 2)) * 0.2;
        }
    }
    (pts, radii)
}

/// Turning angle (degrees) at sample `i` over a window of `w` samples.
fn turn_at(pts: &[Point], i: usize, w: usize, closed: bool) -> f64 {
    let n = pts.len();
    let get = |k: isize| -> Option<Point> {
        if closed {
            Some(pts[k.rem_euclid(n as isize) as usize])
        } else if k >= 0 && (k as usize) < n {
            Some(pts[k as usize])
        } else {
            None
        }
    };
    let (Some(a), Some(b), Some(c)) =
        (get(i as isize - w as isize), get(i as isize), get(i as isize + w as isize))
    else {
        return 0.0;
    };
    let (d1, d2) = ((b - a).normalized(), (c - b).normalized());
    if d1 == Point::ZERO || d2 == Point::ZERO {
        return 0.0;
    }
    d1.dot(d2).clamp(-1.0, 1.0).acos().to_degrees()
}

/// A column ready for routing.
#[derive(Debug, Clone)]
struct Piece {
    centre: Vec<Point>,
    closed: bool,
    /// Forward part (sewn from `centre[0]`).
    part: Part,
    /// Rail data to reverse the part.
    kind: PieceKind,
    width: f64,
    start: End,
    end: End,
    through: Vec<(usize, usize)>,
}

#[derive(Debug, Clone)]
enum PieceKind {
    Column { a: Vec<Point>, b: Vec<Point>, rung_every: usize },
    Run,
    Fill,
}

fn ray_hit(rings: &[&[Point]], o: Point, d: Point) -> f64 {
    let mut best = f64::INFINITY;
    for ring in rings {
        let n = ring.len();
        for i in 0..n {
            let a = ring[i];
            let e = ring[(i + 1) % n] - a;
            let den = d.cross(e);
            if den.abs() < 1e-12 {
                continue;
            }
            let w = a - o;
            let t = w.cross(e) / den;
            let u = w.cross(d) / den;
            if t > 1e-7 && (-1e-9..=1.0 + 1e-9).contains(&u) && t < best {
                best = t;
            }
        }
    }
    best
}

/// Build the pieces of one decomposed area, or `None` if it does not work out (or, with
/// `only_corners`, if no column has a corner to split at).
fn decompose(poly: &Polygon, sk: &Skeleton, style: &Style, only_corners: bool) -> Option<Vec<Part>> {
    let rings: Vec<&[Point]> = poly.rings().collect();
    let mut hubs: Vec<(Point, f64)> = Vec::new();
    let chains = build_chains(sk, &mut hubs);
    if chains.is_empty() {
        return None;
    }
    let cell = sk.cell.max(0.01);
    // Junction hubs (corner hubs are appended per chain below).
    let junctions = hubs.len();
    let mut pieces: Vec<Piece> = Vec::new();
    let mut any_cut = false;
    for chain in &chains {
        let median_r = {
            let mut r = chain.radii.clone();
            r.sort_by(f64::total_cmp);
            r[r.len() / 2].max(cell)
        };
        let step = (median_r * 0.5).clamp(0.08, 0.35);
        let (mut pts, mut radii) = resample_chain(chain, step);
        if pts.len() < 2 {
            continue;
        }
        // Radii inside junction zones come from the joined area: interpolate across them.
        let zone: Vec<bool> =
            pts.iter().map(|p| hubs[..junctions].iter().any(|&(h, r)| p.dist(h) < 1.25 * r + cell)).collect();
        smooth_zone_radii(&mut radii, &zone, chain.closed, median_r);
        // Tee ends tuck under the through column.
        if !chain.closed {
            trim_tee(&mut pts, &mut radii, chain.start, &hubs, true);
            trim_tee(&mut pts, &mut radii, chain.end, &hubs, false);
            if pts.len() < 2 {
                continue;
            }
        }
        // Corner splits.
        let window = ((median_r * 1.2 / step).round() as usize).max(2);
        let mut cuts: Vec<usize> = Vec::new();
        let n = pts.len();
        let lo = if chain.closed { 0 } else { window };
        let hi = if chain.closed { n } else { n.saturating_sub(window) };
        let mut i = lo;
        // A corner turns sharply within a short distance; a smooth curve (bowls) turns about
        // twice as much over twice the distance.
        let is_corner = |i: usize| {
            let t = turn_at(&pts, i, window, chain.closed);
            t > CORNER_SPLIT_DEG && t > 0.75 * turn_at(&pts, i, 2 * window, chain.closed)
        };
        while i < hi {
            if is_corner(i) {
                // Local maximum of the turn.
                let mut best = (turn_at(&pts, i, window, chain.closed), i);
                let mut j = i + 1;
                while j < hi && is_corner(j) {
                    let tj = turn_at(&pts, j, window, chain.closed);
                    if tj > best.0 {
                        best = (tj, j);
                    }
                    j += 1;
                }
                cuts.push(best.1);
                i = j + window;
            } else {
                i += 1;
            }
        }
        any_cut |= !cuts.is_empty();
        let segments = split_at(&pts, &radii, chain, &cuts, &mut hubs);
        for (sp, sr, closed, start, end, through) in segments {
            if let Some(p) =
                make_piece(&rings, sp, sr, closed, start, end, through, &hubs, junctions, style, cell)
            {
                pieces.push(p);
            }
        }
    }
    if pieces.is_empty() || (only_corners && !any_cut) {
        return None;
    }
    // Coverage check (glyphs only: shadow pieces have no better fallback).
    if !style.keep_simple {
        return Some(route(pieces, &hubs, style, poly));
    }
    let covered: Vec<Polygon> = pieces.iter().flat_map(piece_area).collect();
    let inter =
        kasnak_geom::intersection(&kasnak_geom::simplify_polygons(&covered), std::slice::from_ref(poly));
    let ratio = kasnak_geom::polygon::area(&inter) / poly.area().max(1e-9);
    if ratio < MIN_COVERAGE {
        return None;
    }
    Some(route(pieces, &hubs, style, poly))
}

/// Remove skeleton spurs: leaf branches at a junction shorter than 1.6 × the junction
/// radius, unless they are real arms (at least 1.2 × the junction radius long and still
/// ≥ 0.55 × its radius wide 40 % of the way from their tip; a spur into a convex corner
/// narrows linearly to nothing). Then merge degree-2 nodes, like `kasnak_geom::skeleton`.
fn prune_spurs(sk: &mut Skeleton) {
    let degree = |sk: &Skeleton| -> Vec<usize> {
        let mut d = vec![0; sk.nodes.len()];
        for b in &sk.branches {
            d[b.a] += 1;
            d[b.b] += 1;
        }
        d
    };
    for _ in 0..10_000 {
        let deg = degree(sk);
        let mut best: Option<(usize, f64)> = None;
        if sk.branches.len() > 1 {
            for (i, b) in sk.branches.iter().enumerate() {
                let (da, db) = (deg[b.a], deg[b.b]);
                if !((da == 1 && db >= 3) || (db == 1 && da >= 3)) {
                    continue;
                }
                let junction = if da == 1 { b.b } else { b.a };
                let rj = sk.nodes[junction].radius;
                let len = b.length();
                if len >= 1.6 * rj + 2.0 * sk.cell {
                    continue;
                }
                // Radius 40 % of the way from the tip.
                let n = b.radii.len();
                let k = ((n as f64 - 1.0) * 0.4).round() as usize;
                let r40 = if da == 1 { b.radii[k.min(n - 1)] } else { b.radii[(n - 1).saturating_sub(k)] };
                let arm = len >= 1.2 * rj && r40 >= 0.55 * rj;
                if !arm && best.is_none_or(|(_, l)| len < l) {
                    best = Some((i, len));
                }
            }
        }
        if let Some((i, _)) = best {
            sk.branches.swap_remove(i);
            continue;
        }
        // Merge one degree-2 node joining two different branches.
        let deg = degree(sk);
        let mut merged = false;
        for (ni, &d) in deg.iter().enumerate() {
            if d != 2 {
                continue;
            }
            let ids: Vec<usize> = sk
                .branches
                .iter()
                .enumerate()
                .filter(|(_, b)| b.a == ni || b.b == ni)
                .map(|(i, _)| i)
                .collect();
            if ids.len() != 2 {
                continue;
            }
            let (i, j) = (ids[0], ids[1]);
            let mut b1 = sk.branches[i].clone();
            let mut b2 = sk.branches[j].clone();
            if b1.b != ni {
                b1.points.reverse();
                b1.radii.reverse();
                std::mem::swap(&mut b1.a, &mut b1.b);
            }
            if b2.a != ni {
                b2.points.reverse();
                b2.radii.reverse();
                std::mem::swap(&mut b2.a, &mut b2.b);
            }
            b1.points.extend_from_slice(&b2.points[1..]);
            b1.radii.extend_from_slice(&b2.radii[1..]);
            b1.b = b2.b;
            let (hi, lo) = if i > j { (i, j) } else { (j, i) };
            sk.branches.swap_remove(hi);
            sk.branches[lo] = b1;
            merged = true;
            break;
        }
        if !merged {
            break;
        }
    }
    let deg = degree(sk);
    for (n, d) in sk.nodes.iter_mut().zip(deg) {
        n.degree = d;
    }
}

fn smooth_zone_radii(radii: &mut [f64], zone: &[bool], closed: bool, fallback: f64) {
    let n = radii.len();
    if zone.iter().all(|&z| z) {
        radii.iter_mut().for_each(|r| *r = fallback);
        return;
    }
    let src = radii.to_vec();
    for i in 0..n {
        if !zone[i] {
            continue;
        }
        let find = |dir: isize| -> Option<(usize, f64)> {
            let mut k = i as isize;
            for steps in 1..=n {
                k += dir;
                let idx = if closed {
                    k.rem_euclid(n as isize) as usize
                } else if k < 0 || k >= n as isize {
                    return None;
                } else {
                    k as usize
                };
                if !zone[idx] {
                    return Some((steps, src[idx]));
                }
            }
            None
        };
        radii[i] = match (find(-1), find(1)) {
            (Some((da, ra)), Some((db, rb))) => ra + (rb - ra) * da as f64 / (da + db) as f64,
            (Some((_, r)), None) | (None, Some((_, r))) => r,
            (None, None) => fallback,
        };
    }
}

/// Cut a Tee end back so it ends `r_J − overlap` from the junction centre.
fn trim_tee(pts: &mut Vec<Point>, radii: &mut Vec<f64>, end: End, hubs: &[(Point, f64)], at_start: bool) {
    let End::Tee(h) = end else { return };
    let (hub, r) = hubs[h];
    let keep = (r - (0.3 * r).min(0.35)).max(0.0);
    if at_start {
        while pts.len() > 2 && pts[1].dist(hub) < keep {
            pts.remove(0);
            radii.remove(0);
        }
    } else {
        while pts.len() > 2 && pts[pts.len() - 2].dist(hub) < keep {
            pts.pop();
            radii.pop();
        }
    }
}

type Segment = (Vec<Point>, Vec<f64>, bool, End, End, Vec<(usize, usize)>);

/// Split a resampled chain at corner samples; corners become hubs.
fn split_at(
    pts: &[Point],
    radii: &[f64],
    chain: &Chain,
    cuts: &[usize],
    hubs: &mut Vec<(Point, f64)>,
) -> Vec<Segment> {
    // Map the chain's through hubs onto the resampled points.
    let all_through: Vec<(usize, usize)> = chain
        .through
        .iter()
        .filter_map(|&(h, _)| {
            let hub = hubs[h].0;
            let (k, d) = (0..pts.len()).map(|k| (k, pts[k].dist(hub))).min_by(|a, b| a.1.total_cmp(&b.1))?;
            (d < 2.0 * hubs[h].1 + 0.5).then_some((h, k))
        })
        .collect();
    if cuts.is_empty() {
        return vec![(pts.to_vec(), radii.to_vec(), chain.closed, chain.start, chain.end, all_through)];
    }
    let corner_hubs: Vec<usize> = cuts
        .iter()
        .map(|&k| {
            hubs.push((pts[k], radii[k]));
            hubs.len() - 1
        })
        .collect();
    let mut out = Vec::new();
    if chain.closed {
        let n = pts.len();
        for (j, &k) in cuts.iter().enumerate() {
            let next = cuts[(j + 1) % cuts.len()];
            let mut idx = Vec::new();
            let mut m = k;
            loop {
                idx.push(m);
                if m == next && idx.len() > 1 {
                    break;
                }
                m = (m + 1) % n;
                if idx.len() > n + 1 {
                    break;
                }
            }
            let sp: Vec<Point> = idx.iter().map(|&m| pts[m]).collect();
            let sr: Vec<f64> = idx.iter().map(|&m| radii[m]).collect();
            let th: Vec<(usize, usize)> = all_through
                .iter()
                .copied()
                .filter_map(|(h, at)| idx.iter().position(|&m| m == at).map(|p| (h, p)))
                .collect();
            out.push((
                sp,
                sr,
                false,
                End::Corner(corner_hubs[j]),
                End::Corner(corner_hubs[(j + 1) % cuts.len()]),
                th,
            ));
        }
    } else {
        let mut bounds = vec![0];
        bounds.extend_from_slice(cuts);
        bounds.push(pts.len() - 1);
        for j in 0..bounds.len() - 1 {
            let (a, b) = (bounds[j], bounds[j + 1]);
            let start = if j == 0 { chain.start } else { End::Corner(corner_hubs[j - 1]) };
            let end = if j + 2 == bounds.len() { chain.end } else { End::Corner(corner_hubs[j]) };
            let th = all_through
                .iter()
                .filter(|&&(_, at)| at >= a && at <= b)
                .map(|&(h, at)| (h, at - a))
                .collect();
            out.push((pts[a..=b].to_vec(), radii[a..=b].to_vec(), false, start, end, th));
        }
    }
    out
}

/// Extend an open centre line at its start (`at_start`) along its direction to the outline
/// (at most `limit`).
fn extend_end(
    pts: &mut Vec<Point>,
    radii: &mut Vec<f64>,
    rings: &[&[Point]],
    at_start: bool,
    limit: f64,
    step: f64,
) {
    let n = pts.len();
    if n < 2 {
        return;
    }
    let (end, inner) = if at_start {
        let k = (n - 1).min(((limit / step).ceil() as usize).max(1));
        (pts[0], pts[k])
    } else {
        let k = (n - 1).saturating_sub(((limit / step).ceil() as usize).max(1));
        (pts[n - 1], pts[k])
    };
    let dir = (end - inner).normalized();
    if dir == Point::ZERO {
        return;
    }
    let hit = ray_hit(rings, end, dir);
    let reach = (hit - 0.03).min(limit);
    if !reach.is_finite() || reach <= step * 0.25 {
        return;
    }
    let r = if at_start { radii[0] } else { radii[n - 1] };
    let k = (reach / step).ceil() as usize;
    for i in 1..=k {
        let p = end + dir * (reach * i as f64 / k as f64);
        if at_start {
            pts.insert(0, p);
            radii.insert(0, r);
        } else {
            pts.push(p);
            radii.push(r);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn make_piece(
    rings: &[&[Point]],
    mut pts: Vec<Point>,
    mut radii: Vec<f64>,
    closed: bool,
    start: End,
    end: End,
    mut through: Vec<(usize, usize)>,
    hubs: &[(Point, f64)],
    junctions: usize,
    style: &Style,
    cell: f64,
) -> Option<Piece> {
    let median_r = {
        let mut r = radii.clone();
        r.sort_by(f64::total_cmp);
        *r.get(r.len() / 2)?
    };
    let step = (median_r * 0.5).clamp(0.08, 0.35);
    if !closed {
        let ext = |e: End| -> Option<f64> {
            match e {
                End::Leaf => Some(4.0 * median_r + 1.0),
                End::Corner(h) => Some(2.0 * hubs[h].1 + 2.0 * cell),
                End::Tee(_) => None,
            }
        };
        if let Some(l) = ext(start) {
            let before = pts.len();
            extend_end(&mut pts, &mut radii, rings, true, l, step);
            let added = pts.len() - before;
            for t in &mut through {
                t.1 += added;
            }
        }
        if let Some(l) = ext(end) {
            extend_end(&mut pts, &mut radii, rings, false, l, step);
        }
    }
    let n = pts.len();
    if n < 2 {
        return None;
    }
    let arc = ArcPolyline::new(&pts, closed);
    let length = arc.length();
    if length < 0.05 {
        return None;
    }
    // Rails by rays perpendicular to the centre.
    let mut dl = Vec::with_capacity(n);
    let mut dr = Vec::with_capacity(n);
    let mut normals = Vec::with_capacity(n);
    let cum = arc.cumulative().to_vec();
    for i in 0..n {
        let t = arc.smooth_tangent_at(cum[i], (median_r * 0.8).max(step));
        let nrm = t.perp();
        // Inside a junction the column keeps its own width (no bulge into the branch that
        // leaves there, which would fan the stitches); elsewhere it follows the outline.
        let in_zone = hubs[..junctions].iter().any(|&(h, r)| pts[i].dist(h) < 1.25 * r + cell);
        let cap = if in_zone { 1.05 * radii[i] } else { 1.3 * radii[i] + cell };
        dl.push(ray_hit(rings, pts[i], nrm).min(cap));
        dr.push(ray_hit(rings, pts[i], nrm * -1.0).min(cap));
        normals.push(nrm);
    }
    let med3 = |v: &[f64]| -> Vec<f64> {
        (0..v.len())
            .map(|i| {
                let a = v[i.saturating_sub(1)];
                let c = v[(i + 1).min(v.len() - 1)];
                let mut w = [a, v[i], c];
                w.sort_by(f64::total_cmp);
                w[1]
            })
            .collect()
    };
    let (dl, dr) = (med3(&dl), med3(&dr));
    let mut widths: Vec<f64> = dl.iter().zip(&dr).map(|(a, b)| a + b).collect();
    widths.sort_by(f64::total_cmp);
    let width = widths[widths.len() / 2];
    if !width.is_finite() || width < 1e-3 {
        return None;
    }
    // Column area outline (also the area of a fill piece).
    let rail = |sign: f64, d: &[f64]| -> Vec<Point> {
        (0..n).map(|i| pts[i] + normals[i] * (sign * d[i])).collect()
    };
    let mut a = rail(1.0, &dl);
    let mut b = rail(-1.0, &dr);
    if (RUN_BELOW_MM..MIN_COLUMN_MM).contains(&width) {
        // Widen thin columns symmetrically to the minimum.
        for i in 0..n {
            let w = dl[i] + dr[i];
            if w < MIN_COLUMN_MM {
                let extra = (MIN_COLUMN_MM - w) / 2.0;
                a[i] += normals[i] * extra;
                b[i] -= normals[i] * extra;
            }
        }
    }
    let outline = if closed {
        let mut p = Path::polyline(&a, true);
        p.subpaths.extend(Path::polyline(&b, true).subpaths);
        p
    } else {
        let mut ring = a.clone();
        ring.extend(b.iter().rev().copied());
        Path::polyline(&ring, true)
    };
    let (kind, part) = if width < RUN_BELOW_MM {
        let run = StitchKind::Run(RunParams { length: style.run_length, repeats: 1, ..RunParams::default() });
        (PieceKind::Run, Part::new(Path::polyline(&pts, closed), run))
    } else if width > AUTO_SATIN_MAX_WIDTH_MM && !style.explicit_satin {
        (PieceKind::Fill, Part::new(outline, fill(style)))
    } else {
        let rung_every = ((1.0 / step).round() as usize).max(1);
        let rails = column_rails(&a, &b, closed, rung_every);
        let mut p = Part::new(outline, satin(style));
        p.column = Some(rails);
        (PieceKind::Column { a, b, rung_every }, p)
    };
    Some(Piece { centre: pts, closed, part, kind, width, start, end, through })
}

fn column_rails(a: &[Point], b: &[Point], closed: bool, every: usize) -> ColumnRails {
    let n = a.len().min(b.len());
    let mut rungs: Vec<[Point; 2]> = (0..n).step_by(every.max(1)).map(|i| [a[i], b[i]]).collect();
    if !closed && n > 1 && !(n - 1).is_multiple_of(every.max(1)) {
        rungs.push([a[n - 1], b[n - 1]]);
    }
    let mk = |v: &[Point]| {
        let mut p = Path::polyline(v, closed);
        if let Some(s) = p.subpaths.first_mut() {
            s.nodes.dedup_by(|x, y| x.p.dist(y.p) < 1e-9);
        }
        p
    };
    ColumnRails { rail_a: mk(&a[..n]), rail_b: mk(&b[..n]), rungs }
}

fn piece_area(p: &Piece) -> Vec<Polygon> {
    match &p.kind {
        PieceKind::Run => Vec::new(),
        _ => kasnak_geom::polygons_from_path(&p.part.path, 0.02),
    }
}

// ---- route -------------------------------------------------------------------------------------

/// One way of sewing a piece: start at `centre[0]` (or the end if `reversed`), finish at
/// the start (`returns`) or at the far end.
#[derive(Debug, Clone)]
struct Variant {
    underlay: Option<Underlay>,
    returns: bool,
}

fn variants(piece: &Piece, underlay: &Underlay) -> Vec<Variant> {
    match piece.kind {
        PieceKind::Column { .. } if !piece.closed => match underlay {
            Underlay::Auto => {
                let (layers, _) = lettering_underlay(&Underlay::Auto, piece.width);
                let far = match &layers {
                    Some(Underlay::Manual { layers }) => {
                        let rest: Vec<_> =
                            layers.iter().filter(|l| l.kind != UnderlayKind::CenterRun).cloned().collect();
                        if rest.is_empty() { Underlay::None } else { Underlay::Manual { layers: rest } }
                    }
                    _ => Underlay::None,
                };
                vec![
                    Variant { underlay: layers, returns: true },
                    Variant { underlay: Some(far), returns: false },
                ]
            }
            other => {
                let (_, parity) = lettering_underlay(other, piece.width);
                vec![Variant { underlay: None, returns: parity == crate::builtin::Parity::Return }]
            }
        },
        // Rings return to their start; runs and fills end far (fills: approximately).
        _ => vec![Variant { underlay: None, returns: piece.closed }],
    }
}

/// Travel network: nodes 2i / 2i+1 = start / end of piece i, then one node per hub, then
/// stations where pieces pass hubs.
struct Net {
    nodes: Vec<Point>,
    /// (from, to, length, owner pieces bitmask, geometry from → to)
    edges: Vec<(usize, usize, f64, u64, Vec<Point>)>,
}

fn build_net(pieces: &[Piece], hubs: &[(Point, f64)]) -> Net {
    let k = pieces.len();
    let mut nodes: Vec<Point> = Vec::with_capacity(2 * k + hubs.len());
    for p in pieces {
        nodes.push(p.centre[0]);
        nodes.push(if p.closed { p.centre[0] } else { p.centre[p.centre.len() - 1] });
    }
    let hub0 = nodes.len();
    nodes.extend(hubs.iter().map(|h| h.0));
    let mut edges = Vec::new();
    // Pieces passing a hub, for the owners of hub connectors.
    let mut through_mask = vec![0u64; hubs.len()];
    for (i, p) in pieces.iter().enumerate() {
        for &(h, _) in &p.through {
            through_mask[h] |= 1 << i;
        }
    }
    for (i, p) in pieces.iter().enumerate() {
        let bit = 1u64 << i;
        // Stations along the piece.
        let mut stations: Vec<(usize, usize)> = vec![(0, 2 * i)];
        for &(h, at) in &p.through {
            let at = at.min(p.centre.len() - 1);
            let s = nodes.len();
            nodes.push(p.centre[at]);
            let d = p.centre[at].dist(hubs[h].0);
            edges.push((s, hub0 + h, d, bit | through_mask[h], vec![p.centre[at], hubs[h].0]));
            stations.push((at, s));
        }
        let last = if p.closed { p.centre.len() } else { p.centre.len() - 1 };
        stations.push((last, 2 * i + 1));
        stations.sort_by_key(|s| s.0);
        for w in stations.windows(2) {
            let ((a, na), (b, nb)) = (w[0], w[1]);
            let geo: Vec<Point> = (a..=b).map(|m| p.centre[m % p.centre.len()]).collect();
            let len = kasnak_geom::polyline::length(&geo);
            edges.push((na, nb, len, bit, geo));
        }
        // Ends at hubs.
        for (node, e) in [(2 * i, p.start), (2 * i + 1, p.end)] {
            if let End::Tee(h) | End::Corner(h) = e {
                let d = nodes[node].dist(hubs[h].0);
                edges.push((node, hub0 + h, d, bit | through_mask[h], vec![nodes[node], hubs[h].0]));
            }
        }
    }
    Net { nodes, edges }
}

/// Distances and back pointers (node, edge) of shortest paths.
type Paths = (Vec<f64>, Vec<Option<(usize, usize)>>);
/// Route search state: (sewn pieces, needle node).
type State = (u64, usize);
/// A route step: (piece, reversed, variant).
type Step = (usize, bool, usize);

/// Shortest hidden paths from `from` using edges owned by an unsewn piece.
fn hidden_paths(net: &Net, from: usize, unsewn: u64) -> Paths {
    let n = net.nodes.len();
    let mut dist = vec![f64::INFINITY; n];
    let mut prev: Vec<Option<(usize, usize)>> = vec![None; n];
    let mut done = vec![false; n];
    dist[from] = 0.0;
    for _ in 0..n {
        let Some(u) =
            (0..n).filter(|&i| !done[i] && dist[i].is_finite()).min_by(|&a, &b| dist[a].total_cmp(&dist[b]))
        else {
            break;
        };
        done[u] = true;
        for (ei, e) in net.edges.iter().enumerate() {
            if e.3 & unsewn == 0 {
                continue;
            }
            let v = if e.0 == u {
                e.1
            } else if e.1 == u {
                e.0
            } else {
                continue;
            };
            let nd = dist[u] + e.2;
            if nd < dist[v] {
                dist[v] = nd;
                prev[v] = Some((u, ei));
            }
        }
    }
    (dist, prev)
}

fn path_points(net: &Net, prev: &[Option<(usize, usize)>], from: usize, to: usize) -> Vec<Point> {
    let mut chain: Vec<Vec<Point>> = Vec::new();
    let mut cur = to;
    let mut guard = 0;
    while cur != from && guard < net.nodes.len() + 1 {
        let Some((u, ei)) = prev[cur] else { return Vec::new() };
        let e = &net.edges[ei];
        let mut g = e.4.clone();
        if e.0 != u {
            g.reverse();
        }
        chain.push(g);
        cur = u;
        guard += 1;
    }
    chain.reverse();
    let mut pts: Vec<Point> = Vec::new();
    for g in chain {
        for p in g {
            if pts.last().is_none_or(|q: &Point| q.dist(p) > 1e-6) {
                pts.push(p);
            }
        }
    }
    pts
}

/// Order, direction and parity of the pieces; hidden travel between them.
fn route(pieces: Vec<Piece>, hubs: &[(Point, f64)], style: &Style, poly: &Polygon) -> Vec<Part> {
    let k = pieces.len();
    if k == 0 {
        return Vec::new();
    }
    let net = build_net(&pieces, hubs);
    let vars: Vec<Vec<Variant>> = pieces.iter().map(|p| variants(p, style.underlay)).collect();
    let bounds = poly.bounds();
    let start_cost = |p: Point| 0.05 * ((p.x - bounds.min.x) + (bounds.max.y - p.y));
    let end_cost = |p: Point| 0.05 * ((bounds.max.x - p.x) + (bounds.max.y - p.y));
    let all: u64 = if k >= 64 { u64::MAX } else { (1u64 << k) - 1 };

    // Cost of moving from node `from` to node `to` with `unsewn` pieces.
    let mut memo: HashMap<(usize, u64), Paths> = HashMap::new();
    let mut move_cost = |from: usize, to: usize, unsewn: u64| -> f64 {
        let direct = net.nodes[from].dist(net.nodes[to]);
        let (dist, _) = memo.entry((from, unsewn)).or_insert_with(|| hidden_paths(&net, from, unsewn));
        let hidden = dist[to] * 0.5;
        let jump = if direct < 0.3 { direct * 2.0 } else { JUMP_COST + direct };
        hidden.min(jump)
    };
    // Steps: (piece, reversed, variant).
    let steps: Vec<(usize, bool, usize)> = if k <= MAX_EXACT_ROUTE {
        // dp[mask][pos] = best cost; pos = node index where the needle is (or usize::MAX).
        let mut best: HashMap<State, (f64, Option<State>, Step)> = HashMap::new();
        let mut frontier: Vec<(u64, usize)> = Vec::new();
        for (i, p) in pieces.iter().enumerate() {
            for rev in [false, true] {
                if rev && p.closed {
                    continue;
                }
                for (vi, v) in vars[i].iter().enumerate() {
                    let (s, e) = if rev { (2 * i + 1, 2 * i) } else { (2 * i, 2 * i + 1) };
                    let pos = if v.returns { s } else { e };
                    let cost = start_cost(net.nodes[s]);
                    let key = (1u64 << i, pos);
                    if best.get(&key).is_none_or(|b| cost < b.0) {
                        best.insert(key, (cost, None, (i, rev, vi)));
                        frontier.push(key);
                    }
                }
            }
        }
        for _ in 1..k {
            let mut next: Vec<(u64, usize)> = Vec::new();
            frontier.sort_unstable();
            frontier.dedup();
            for &(mask, pos) in &frontier {
                let base = best[&(mask, pos)].0;
                let unsewn = all & !mask;
                for (i, p) in pieces.iter().enumerate() {
                    if mask & (1 << i) != 0 {
                        continue;
                    }
                    for rev in [false, true] {
                        if rev && p.closed {
                            continue;
                        }
                        let (s, e) = if rev { (2 * i + 1, 2 * i) } else { (2 * i, 2 * i + 1) };
                        let mv = move_cost(pos, s, unsewn);
                        for (vi, v) in vars[i].iter().enumerate() {
                            let npos = if v.returns { s } else { e };
                            let key = (mask | (1 << i), npos);
                            let cost = base + mv;
                            if best.get(&key).is_none_or(|b| cost < b.0) {
                                best.insert(key, (cost, Some((mask, pos)), (i, rev, vi)));
                                next.push(key);
                            }
                        }
                    }
                }
            }
            frontier = next;
        }
        let end = best
            .iter()
            .filter(|((m, _), _)| *m == all)
            .min_by(|a, b| {
                (a.1.0 + end_cost(net.nodes[a.0.1])).total_cmp(&(b.1.0 + end_cost(net.nodes[b.0.1])))
            })
            .map(|(key, _)| *key);
        let mut steps = Vec::new();
        let mut cur = end;
        while let Some(key) = cur {
            let (_, prev, step) = best[&key];
            steps.push(step);
            cur = prev;
        }
        steps.reverse();
        steps
    } else {
        // Greedy: cheapest next piece from where the needle is.
        let mut steps = Vec::new();
        let mut mask = 0u64;
        let mut pos: Option<usize> = None;
        while steps.len() < k {
            let unsewn = all & !mask;
            let mut pick: Option<(f64, usize, bool, usize, usize)> = None;
            for (i, p) in pieces.iter().enumerate() {
                if mask & (1 << i) != 0 {
                    continue;
                }
                for rev in [false, true] {
                    if rev && p.closed {
                        continue;
                    }
                    let (s, e) = if rev { (2 * i + 1, 2 * i) } else { (2 * i, 2 * i + 1) };
                    let c = match pos {
                        Some(from) => move_cost(from, s, unsewn),
                        None => start_cost(net.nodes[s]),
                    };
                    for (vi, v) in vars[i].iter().enumerate() {
                        let npos = if v.returns { s } else { e };
                        if pick.is_none_or(|b| c < b.0) {
                            pick = Some((c, i, rev, vi, npos));
                        }
                    }
                }
            }
            let Some((_, i, rev, vi, npos)) = pick else { break };
            steps.push((i, rev, vi));
            mask |= 1 << i;
            pos = Some(npos);
        }
        steps
    };

    // Emit parts with hidden travel.
    let mut out = Vec::new();
    let mut mask = 0u64;
    let mut pos: Option<usize> = None;
    for (i, rev, vi) in steps {
        let p = &pieces[i];
        let v = &vars[i][vi];
        let (s, e) = if rev { (2 * i + 1, 2 * i) } else { (2 * i, 2 * i + 1) };
        if let Some(from) = pos {
            let unsewn = all & !mask;
            let (dist, prev) = hidden_paths(&net, from, unsewn);
            let direct = net.nodes[from].dist(net.nodes[s]);
            if dist[s].is_finite() && dist[s] * 0.5 < JUMP_COST + direct && dist[s] > 0.1 {
                let pts = path_points(&net, &prev, from, s);
                if pts.len() >= 2 {
                    out.push(Part {
                        path: Path::polyline(&pts, false),
                        stitch: StitchKind::Run(RunParams {
                            length: TRAVEL_STITCH_MM,
                            repeats: 1,
                            ..RunParams::default()
                        }),
                        underlay: Some(Underlay::None),
                        travel: true,
                        column: None,
                        hollow: None,
                    });
                }
            }
        }
        let mut part = if rev { reversed(p) } else { p.part.clone() };
        if v.underlay.is_some() {
            part.underlay = v.underlay.clone();
        }
        out.push(part);
        mask |= 1 << i;
        pos = Some(if v.returns { s } else { e });
    }
    out
}

/// The piece sewn from its other end.
fn reversed(p: &Piece) -> Part {
    match &p.kind {
        PieceKind::Column { a, b, rung_every } => {
            let ra: Vec<Point> = a.iter().rev().copied().collect();
            let rb: Vec<Point> = b.iter().rev().copied().collect();
            let mut part = p.part.clone();
            part.column = Some(column_rails(&ra, &rb, p.closed, *rung_every));
            part
        }
        PieceKind::Run => {
            let rev: Vec<Point> = p.centre.iter().rev().copied().collect();
            Part { path: Path::polyline(&rev, p.closed), ..p.part.clone() }
        }
        PieceKind::Fill => p.part.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kasnak_core::Shape;

    fn poly(pts: &[(f64, f64)]) -> Polygon {
        Polygon::from_ring(pts.iter().map(|&(x, y)| Point::new(x, y)).collect())
    }

    fn style(u: &Underlay) -> Style<'_> {
        Style {
            explicit_satin: false,
            pull_comp: 0.2,
            run_length: 2.0,
            fill_angle: 45.0,
            underlay: u,
            keep_simple: true,
        }
    }

    fn columns(parts: &[Part]) -> usize {
        parts.iter().filter(|p| p.column.is_some()).count()
    }

    #[test]
    fn t_becomes_two_columns() {
        // T: bar 20 x 2, stem 2 x 18.
        let t = poly(&[
            (0.0, 0.0),
            (20.0, 0.0),
            (20.0, 2.0),
            (11.0, 2.0),
            (11.0, 20.0),
            (9.0, 20.0),
            (9.0, 2.0),
            (0.0, 2.0),
        ]);
        let u = Underlay::Auto;
        let parts = polygon_parts(&t, &style(&u));
        assert_eq!(columns(&parts), 2, "{parts:#?}");
        // Columns about 2 mm wide.
        for p in parts.iter().filter(|p| p.column.is_some()) {
            let c = p.column.as_ref().unwrap();
            let mut w: Vec<f64> = c.rungs.iter().map(|r| r[0].dist(r[1])).collect();
            w.sort_by(f64::total_cmp);
            assert!((w[w.len() / 2] - 2.0).abs() < 0.3, "{w:?}");
        }
        let _ = Shape::default();
    }

    #[test]
    fn x_becomes_two_crossing_columns() {
        let w = 1.0;
        let a: Vec<Point> = vec![Point::new(0.0, 0.0), Point::new(20.0, 20.0)];
        let b: Vec<Point> = vec![Point::new(20.0, 0.0), Point::new(0.0, 20.0)];
        let polys = kasnak_geom::stroke::stroke(&[a, b], false, 2.0 * w, kasnak_geom::JoinStyle::Bevel, 0.01);
        assert_eq!(polys.len(), 1);
        let u = Underlay::Auto;
        let parts = polygon_parts(&polys[0], &style(&u));
        assert_eq!(columns(&parts), 2, "{parts:#?}");
        // No jumps needed: hidden travel joins them.
        let travels = parts.iter().filter(|p| p.travel).count();
        assert!(travels <= 1);
    }
}
