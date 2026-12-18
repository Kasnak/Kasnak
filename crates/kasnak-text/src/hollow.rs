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
//! ## Needle points of a ring
//! The ring is measured on a dense copy (every 0.1 mm, original vertices kept). Corners turning more than
//! [`HARD_CORNER_DEG`] within ±0.25 mm get a needle point exactly (two such corners closer than
//! 0.3 mm become one point half-way); between them a dynamic programme picks the points that
//! keep every stitch within [`OUTLINE_FIDELITY_MM`] (0.15 mm) of the outline and at most
//! [`MAX_STITCH_FACTOR`] × the nominal length, minimising `Σ ((length − nominal) / nominal)²`:
//! stitches are as long and as even as the outline allows, gentle curves are spread evenly and
//! gentler corners (above [`CORNER_DEG`]) attract a point. Spans between hard corners shorter
//! than 0.65 × the nominal length are merged when the outline allows it.
//!
//! Pieces stay *unmaterialised* (`Part::hollow = Some(passes)`, rings of needle points as
//! closed subpaths, outer ring first) until the expansion knows the sewing order; then
//! [`materialise`] turns them into one `StitchKind::Manual` path (needle points exactly as
//! listed).

use kasnak_core::fmath::KMath as _;
use kasnak_core::{Path, Point, StitchKind, SubPath, TextSpec};
use kasnak_geom::stroke::stroke;
use kasnak_geom::{JoinStyle, Polygon};

use crate::layout::Part;

/// Passes of `GlyphStitch::Outline` (out and back in the same holes).
pub const OUTLINE_PASSES: u8 = 2;
/// A point of an outline is a corner when the outline turns by more
/// than this within ±[`CORNER_WINDOW_MM`] of it.
pub const CORNER_DEG: f64 = 28.0;
/// Corners turning more than this (degrees: serif tips, the apex of A) always get a needle
/// point exactly on them; gentler corners (above [`CORNER_DEG`]) attract one
/// ([`SOFT_CORNER_BONUS`]) and the fidelity bound keeps them within 0.15 mm.
pub const HARD_CORNER_DEG: f64 = 100.0;
/// Cost bonus for a stitch ending on a gentler corner (it then lands on it when that costs
/// little in stitch length).
const SOFT_CORNER_BONUS: f64 = 0.01;
/// Half-window over which the turn of a corner is measured (mm): gentle curves turn far less
/// over it, so their points are spread evenly instead.
const CORNER_WINDOW_MM: f64 = 0.25;
/// Spacing of the dense copy of a ring that corners and spans are measured on (mm).
const DENSE_MM: f64 = 0.1;
/// Largest distance (mm) between a stitch and the true outline (chords on curves, skipped
/// tiny details).
pub const OUTLINE_FIDELITY_MM: f64 = 0.145;
/// Stitches may run up to this factor over the nominal length to keep spans even.
pub const MAX_STITCH_FACTOR: f64 = 1.25;
/// Flattening tolerance of letter areas (mm).
const AREA_TOL: f64 = 0.005;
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

/// A closed ring resampled every ~[`DENSE_MM`] along its length (original vertices kept).
#[cfg(test)]
fn dense_ring(ring: &[Point]) -> Vec<Point> {
    dense_ring_flagged(ring).0
}

/// [`dense_ring`] with a flag per point: `true` for the ring's own vertices. Between two
/// flagged points the dense points lie on one straight edge.
fn dense_ring_flagged(ring: &[Point]) -> (Vec<Point>, Vec<bool>) {
    let n = ring.len();
    let mut out: Vec<Point> = Vec::with_capacity(n * 4);
    let mut flags: Vec<bool> = Vec::with_capacity(n * 4);
    for i in 0..n {
        let (a, b) = (ring[i], ring[(i + 1) % n]);
        let k = ((a.dist(b) / DENSE_MM).ceil() as usize).max(1);
        for t in 0..k {
            let p = a.lerp(b, t as f64 / k as f64);
            // Same as `Vec::dedup_by(|a, b| a.dist(*b) < 1e-9)`: a repeat of the point kept
            // last is dropped (its vertex flag goes to the kept point).
            if let Some(&last) = out.last()
                && p.dist(last) < 1e-9
            {
                if t == 0
                    && let Some(fl) = flags.last_mut()
                {
                    *fl = true;
                }
                continue;
            }
            out.push(p);
            flags.push(t == 0);
        }
    }
    (out, flags)
}

/// Corner indices of a dense ring: the outline turns by more than [`CORNER_DEG`] within
/// ±[`CORNER_WINDOW_MM`], keeping the sharpest point of each turn.
fn corners(d: &[Point]) -> Vec<(usize, f64)> {
    let n = d.len();
    let k = ((CORNER_WINDOW_MM / DENSE_MM).round() as usize).clamp(1, n / 4 + 1);
    let turn = |i: usize| -> f64 {
        let (a, b, c) = (d[(i + n - k) % n], d[i], d[(i + k) % n]);
        let (u, v) = ((b - a).normalized(), (c - b).normalized());
        if u == Point::ZERO || v == Point::ZERO {
            0.0
        } else {
            u.dot(v).clamp(-1.0, 1.0).k_acos().to_degrees()
        }
    };
    let turns: Vec<f64> = (0..n).map(turn).collect();
    let mut out = Vec::new();
    for i in 0..n {
        if turns[i] <= CORNER_DEG {
            continue;
        }
        // Local maximum within the window (ties: the first).
        let is_max = (1..=k).all(|j| turns[i] >= turns[(i + j) % n] && turns[i] > turns[(i + n - j) % n]);
        if is_max {
            out.push((i, turns[i]));
        }
    }
    out
}

/// Corners closer together than 2 × [`OUTLINE_FIDELITY_MM`] along the outline (the two ends
/// of a serif step, a notch where strokes meet) become one needle point half-way between
/// them: every point of the short stretch stays within the fidelity bound of it.
fn collapse_close_corners(cum: &[f64], cs: &mut Vec<usize>) {
    let mut i = 0;
    while i + 1 < cs.len() {
        if cum[cs[i + 1]] - cum[cs[i]] < 2.0 * OUTLINE_FIDELITY_MM {
            let target = (cum[cs[i]] + cum[cs[i + 1]]) / 2.0;
            let mid = (cs[i]..=cs[i + 1])
                .min_by(|&x, &y| (cum[x] - target).abs().total_cmp(&(cum[y] - target).abs()));
            cs[i] = mid.unwrap_or(cs[i]);
            cs.remove(i + 1);
        } else {
            i += 1;
        }
    }
}

/// Largest distance of the dense points `d[a..=b]` (cyclic) from the chords between the
/// needle points `pts` placed at the given dense indices.
fn chord_error(d: &[Point], idx: &[usize]) -> (f64, usize) {
    let n = d.len();
    let mut worst = (0.0, idx.first().copied().unwrap_or(0));
    for w in idx.windows(2) {
        let (i0, i1) = (w[0], w[1]);
        let (a, b) = (d[i0 % n], d[i1 % n]);
        for j in i0..i1 {
            let e = kasnak_geom::polyline::dist_point_segment(d[j % n], a, b);
            if e > worst.0 {
                worst = (e, j);
            }
        }
    }
    worst
}

/// Evenly spaced dense indices of span `d[a..=b]` (both ends included): stitches of about
/// `step`, at most [`MAX_STITCH_FACTOR`] × `step`.
fn even_indices(cum: &[f64], n: usize, a: usize, b: usize, step: f64) -> Vec<usize> {
    let at = |i: usize| cum[i % n] + if i >= n { cum[n] } else { 0.0 };
    let len = at(b) - at(a);
    let mut count = ((len / step).round() as usize).max(1);
    while len / count as f64 > MAX_STITCH_FACTOR * step {
        count += 1;
    }
    let mut idx = vec![a];
    let mut j = a;
    for t in 1..count {
        let target = at(a) + len * t as f64 / count as f64;
        while j + 1 < b && at(j + 1) <= target {
            j += 1;
        }
        let pick = if j < b && (at(j + 1) - target) < (target - at(j)) { j + 1 } else { j };
        if pick > *idx.last().unwrap_or(&a) && pick < b {
            idx.push(pick);
        }
    }
    idx.push(b);
    idx
}

/// Needle points of one span `d[a..=b]` (cyclic indices, `b > a`), chosen by dynamic
/// programming over the dense points: every stitch at most [`MAX_STITCH_FACTOR`] × `step`
/// long and within [`OUTLINE_FIDELITY_MM`] of the outline, minimising
/// `Σ ((length − step) / step)²` — stitches as close to the nominal length and as even as the
/// outline allows (short ones only where the outline needs them). Returns dense indices
/// without the span's end.
fn span_points(d: &[Point], vertex: &[bool], a: usize, b: usize, step: f64, soft: &[usize]) -> Vec<usize> {
    let n = d.len();
    let q: Vec<Point> = (a..=b).map(|i| d[i % n]).collect();
    let m = q.len() - 1;
    if m == 0 {
        return vec![a];
    }
    // Nearest ring vertex strictly before each point: a chord `j`–`i` with no vertex in
    // between lies on one straight edge (no fidelity test needed).
    let mut prev_vertex = vec![usize::MAX; m + 1];
    let mut last = usize::MAX;
    for k in 0..=m {
        prev_vertex[k] = last;
        if vertex[(a + k) % n] {
            last = k;
        }
    }
    let max_len = MAX_STITCH_FACTOR * step;
    let max_len2 = max_len * max_len;
    let mut best = vec![f64::INFINITY; m + 1];
    let mut from = vec![0usize; m + 1];
    best[0] = 0.0;
    for i in 1..=m {
        let bonus = if i < m && soft.contains(&((a + i) % n)) { SOFT_CORNER_BONUS } else { 0.0 };
        // Walk back from i while the stitch stays short enough and on the outline.
        let mut j = i - 1;
        loop {
            // `len > max_len` decided on squared lengths away from the bound (same decision).
            let e = q[j] - q[i];
            let len2 = e.dot(e);
            let too_long = if (len2 - max_len2).abs() <= max_len2 * 1e-9 {
                q[j].dist(q[i]) > max_len
            } else {
                len2 > max_len2
            };
            if too_long && j + 1 < i {
                break;
            }
            let straight = prev_vertex[i] == usize::MAX || prev_vertex[i] <= j;
            let (beyond, on_outline) = if straight { (false, true) } else { chord_test(&q, j, i) };
            if beyond {
                break; // reaching further back only cuts the outline more
            }
            if on_outline && best[j].is_finite() {
                let len = q[j].dist(q[i]);
                let c = best[j] + ((len - step) / step).powi(2) - bonus;
                if c < best[i] {
                    best[i] = c;
                    from[i] = j;
                }
            }
            if j == 0 {
                break;
            }
            j -= 1;
        }
    }
    let mut idx = Vec::new();
    let mut k = from[m];
    while k > 0 {
        idx.push(a + k);
        k = from[k];
    }
    idx.push(a);
    idx.reverse();
    idx
}

/// For the chord `q[j]`–`q[i]`: (the points between leave it by more than 2 ×
/// [`OUTLINE_FIDELITY_MM`], they all stay within [`OUTLINE_FIDELITY_MM`]). Exactly the decisions
/// of comparing `max dist_point_segment` over `q[j + 1..i]` with the two bounds, but squared
/// distances decide unless the largest is within 1e-9 of a bound; then the exact distances
/// (`hypot`) decide, as before (D-64 first-use speed; output identical).
fn chord_test(q: &[Point], j: usize, i: usize) -> (bool, bool) {
    const EPS: f64 = 1e-9;
    let f1 = OUTLINE_FIDELITY_MM * OUTLINE_FIDELITY_MM;
    let f2 = 4.0 * f1;
    let (a, b) = (q[j], q[i]);
    let d = b - a;
    let l2 = d.dot(d);
    let mut max_s: f64 = 0.0;
    let exact = |a: Point, b: Point| {
        let dev = q[j + 1..i]
            .iter()
            .map(|&p| kasnak_geom::polyline::dist_point_segment(p, a, b))
            .fold(0.0, f64::max);
        (dev > 2.0 * OUTLINE_FIDELITY_MM, dev <= OUTLINE_FIDELITY_MM)
    };
    if l2 <= 1e-12 {
        return exact(a, b);
    }
    let inv = 1.0 / l2;
    for &p in &q[j + 1..i] {
        // Squared distance to the segment (line distance where the projection falls inside);
        // within ~1e-15 of the exact value, far inside the EPS band.
        let w = p - a;
        let along = w.dot(d);
        let sq = if along <= 0.0 {
            w.dot(w)
        } else if along >= l2 {
            let e = p - b;
            e.dot(e)
        } else {
            let c = w.cross(d);
            c * c * inv
        };
        if sq > f2 * (1.0 + EPS) {
            return (true, false);
        }
        max_s = max_s.max(sq);
    }
    // Only the largest distance decides; near a bound, decide with the exact distances.
    let borderline = (max_s - f2).abs() <= f2 * EPS || (max_s - f1).abs() <= f1 * EPS;
    if !borderline {
        return (false, max_s < f1);
    }
    // Close to a bound: decide with the exact distances.
    exact(a, b)
}

/// Spans between corners shorter than this fraction of the stitch length are merged when the
/// outline allows it (tiny serif steps, flattening facets).
const SHORT_SPAN: f64 = 0.65;

/// Even sampling of span `d[a..=b]` at about `step` stays within [`OUTLINE_FIDELITY_MM`].
fn even_ok(d: &[Point], cum: &[f64], a: usize, b: usize, step: f64) -> bool {
    chord_error(d, &even_indices(cum, d.len(), a, b, step)).0 <= OUTLINE_FIDELITY_MM
}

/// Drop corners that only make short stitches: for the shortest span below [`SHORT_SPAN`] ×
/// `step`, remove its gentler end corner if the merged span still sews within
/// [`OUTLINE_FIDELITY_MM`] of the outline at the full stitch length.
fn merge_short_spans(d: &[Point], cum: &[f64], cs: &mut Vec<usize>, step: f64) {
    let n = d.len();
    let turn_at = |i: usize| -> f64 {
        let k = ((CORNER_WINDOW_MM / DENSE_MM).round() as usize).clamp(1, n / 4 + 1);
        let (a, b, c) = (d[(i + n - k) % n], d[i], d[(i + k) % n]);
        let (u, v) = ((b - a).normalized(), (c - b).normalized());
        if u == Point::ZERO || v == Point::ZERO { 0.0 } else { u.dot(v).clamp(-1.0, 1.0).k_acos() }
    };
    let span_len = |cs: &[usize], j: usize| -> f64 {
        let (a, b) = (cs[j], if j + 1 < cs.len() { cs[j + 1] } else { cs[0] + n });
        cum[b % n] + if b >= n { cum[n] } else { 0.0 } - cum[a]
    };
    let mut fixed: Vec<usize> = Vec::new(); // corners that must stay
    for _ in 0..cs.len() * 2 {
        if cs.len() < 3 {
            return;
        }
        let m = cs.len();
        let Some(j) = (0..m)
            .filter(|&j| span_len(cs, j) < SHORT_SPAN * step)
            .filter(|&j| !(fixed.contains(&cs[j]) && fixed.contains(&cs[(j + 1) % m])))
            .min_by(|&x, &y| span_len(cs, x).total_cmp(&span_len(cs, y)))
        else {
            return;
        };
        let (ca, cb) = (j, (j + 1) % m);
        let mut order = [ca, cb];
        if turn_at(cs[cb]) < turn_at(cs[ca]) {
            order.swap(0, 1);
        }
        let mut merged = false;
        for &k in &order {
            if fixed.contains(&cs[k]) {
                continue;
            }
            // The span from the corner before `k` to the corner after it.
            let prev = cs[(k + m - 1) % m];
            let next = cs[(k + 1) % m];
            let (a, b) = if next > prev { (prev, next) } else { (prev, next + n) };
            if even_ok(d, cum, a, b, step) {
                cs.remove(k);
                merged = true;
                break;
            }
        }
        if !merged {
            fixed.push(cs[ca]);
            fixed.push(cs[cb]);
        }
    }
}

/// Needle points of a ring (stitches about `step` long, corners kept, gentle curves evenly
/// spread, within [`OUTLINE_FIDELITY_MM`] of the outline), as a closed subpath.
fn ring_subpath(ring: &[Point], step: f64) -> Option<SubPath> {
    let ring: Vec<Point> = ring.iter().copied().filter(|p| p.is_finite()).collect();
    if ring.len() < 3 {
        return None;
    }
    let (d, vertex) = dense_ring_flagged(&ring);
    let n = d.len();
    if n < 3 {
        return None;
    }
    let mut cum = Vec::with_capacity(n + 1);
    cum.push(0.0);
    for i in 0..n {
        cum.push(cum[i] + d[i].dist(d[(i + 1) % n]));
    }
    // Sharp corners get a needle point exactly; gentler ones only attract one (the fidelity
    // bound keeps every stitch on the outline anyway).
    let all = corners(&d);
    let mut cs: Vec<usize> = all.iter().filter(|c| c.1 >= HARD_CORNER_DEG).map(|c| c.0).collect();
    let soft: Vec<usize> = all.iter().filter(|c| c.1 < HARD_CORNER_DEG).map(|c| c.0).collect();
    collapse_close_corners(&cum, &mut cs);
    merge_short_spans(&d, &cum, &mut cs, step);
    if cs.is_empty() {
        cs.push(all.iter().max_by(|x, y| x.1.total_cmp(&y.1)).map_or(0, |c| c.0));
    }
    let mut idx: Vec<usize> = Vec::new();
    for (j, &a) in cs.iter().enumerate() {
        let b = if j + 1 < cs.len() { cs[j + 1] } else { cs[0] + n };
        idx.extend(span_points(&d, &vertex, a, b, step, &soft));
    }
    let mut pts: Vec<Point> = idx.into_iter().map(|i| d[i % n]).collect();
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
    #[cfg(test)]
    let t0 = std::time::Instant::now();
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
    #[cfg(test)]
    prof::add(0, t0);
    #[cfg(test)]
    let t1 = std::time::Instant::now();
    let out = pieces_of(&union, outline_stitch_mm(spec.height_mm), passes);
    #[cfg(test)]
    prof::add(1, t1);
    out
}

/// Time spent building hollow outlines (tests only; summed over threads): 0 = area union, 1 =
/// ring sampling.
#[cfg(test)]
pub(crate) mod prof {
    use std::sync::atomic::{AtomicU64, Ordering};
    pub(crate) static NS: [AtomicU64; 2] = [AtomicU64::new(0), AtomicU64::new(0)];
    pub(crate) fn add(i: usize, t: std::time::Instant) {
        NS[i].fetch_add(t.elapsed().as_nanos() as u64, Ordering::Relaxed);
    }
    pub(crate) fn ms(i: usize) -> f64 {
        NS[i].load(Ordering::Relaxed) as f64 / 1e6
    }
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
        let k = ((a.dist(b) / (MAX_STITCH_FACTOR * step)).ceil() as usize).max(1);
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

/// Design aid for tests: corners before / after merging and span lengths of a ring.
#[cfg(test)]
pub(crate) fn ring_debug(ring: &[Point], step: f64) -> (usize, usize, Vec<f64>) {
    let d = dense_ring(ring);
    let n = d.len();
    let mut cum = vec![0.0];
    for i in 0..n {
        cum.push(cum[i] + d[i].dist(d[(i + 1) % n]));
    }
    let mut cs: Vec<usize> =
        corners(&d).into_iter().filter(|c| c.1 >= HARD_CORNER_DEG).map(|c| c.0).collect();
    let before = cs.len();
    collapse_close_corners(&cum, &mut cs);
    merge_short_spans(&d, &cum, &mut cs, step);
    let spans = (0..cs.len())
        .map(|j| {
            let (a, b) = (cs[j], if j + 1 < cs.len() { cs[j + 1] } else { cs[0] + n });
            cum[b % n] + if b >= n { cum[n] } else { 0.0 } - cum[a]
        })
        .collect();
    (before, cs.len(), spans)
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

    /// Needle points on the outline, every outline point within the fidelity bound of the
    /// stitches, stitches near the nominal length.
    #[test]
    fn rings_keep_long_even_stitches_on_the_outline() {
        let circle: Vec<Point> = (0..400)
            .map(|k| {
                let a = k as f64 / 400.0 * std::f64::consts::TAU;
                Point::new(5.0 * a.k_cos(), 5.0 * a.k_sin())
            })
            .collect();
        let notched = vec![
            Point::new(0.0, 0.0),
            Point::new(10.0, 0.0),
            Point::new(10.0, 4.0),
            Point::new(9.9, 4.05),
            Point::new(10.0, 4.1),
            Point::new(10.0, 10.0),
            Point::new(0.0, 10.0),
        ];
        for ring in [circle, square(0.0, 0.0, 10.0, true), notched] {
            let step = 1.54;
            let sp = ring_subpath(&ring, step).expect("ring");
            let pts: Vec<Point> = sp.nodes.iter().map(|n| n.p).collect();
            let m = pts.len();
            let mut lens: Vec<f64> = (0..m).map(|i| pts[i].dist(pts[(i + 1) % m])).collect();
            assert!(lens.iter().all(|&l| l <= MAX_STITCH_FACTOR * step + 1e-9), "{lens:?}");
            let dense = dense_ring(&ring);
            let to_stitches = |p: Point| {
                (0..m)
                    .map(|i| kasnak_geom::polyline::dist_point_segment(p, pts[i], pts[(i + 1) % m]))
                    .fold(f64::INFINITY, f64::min)
            };
            assert!(dense.iter().all(|&p| to_stitches(p) <= OUTLINE_FIDELITY_MM + 1e-9));
            assert!(pts.iter().all(|&p| kasnak_geom::polyline::dist_point_polyline(p, &ring, true) < 1e-9));
            lens.sort_by(f64::total_cmp);
            assert!(lens[lens.len() / 2] >= 0.9 * step, "median {}", lens[lens.len() / 2]);
            assert!(lens[lens.len() / 10] >= 0.6 * step, "p10 {}", lens[lens.len() / 10]);
        }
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
        assert!(pts.windows(2).all(|w| w[0].dist(w[1]) <= MAX_STITCH_FACTOR * 1.5 + 1e-6), "{pts:?}");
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
