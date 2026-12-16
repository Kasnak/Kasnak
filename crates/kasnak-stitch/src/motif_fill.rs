//! Motif fill (FS-10) and motif column (FS-11), D-60.
//!
//! **Motif fill** (closed shapes, holes allowed):
//! 1. Rows `spacing_y` apart at `angle_deg` on a global lattice; on each row motifs are
//!    centred every `spacing_x` (every other row shifted by `row_offset × spacing_x`), joined by
//!    a running stitch along the row — each row is one motif run along a straight line.
//! 2. Each row is clipped to the shape inset by [`CLIP_MARGIN`]: parts outside are cut at the
//!    outline, so partial motifs end cleanly on it; pieces shorter than
//!    `max(1.5 mm, size / 4)` are dropped.
//! 3. Pieces are sewn greedily from the needle position: the next piece is the cheapest to
//!    reach — a direct stitch (≤ 1 mm), a walk along the inset outline (pieces end on it; up
//!    to [`WALK_MAX`] row spacings), or a jump (cost 60 + 3 × distance). Rows thus chain along
//!    the outline like an open fill; jumps remain only between separate parts of the shape.
//! 4. Every piece is traced into needle points like a motif run (stitches ≤ 2 mm within 0.1 mm
//!    of the drawing, never below the machine minimum); `repeats` 3 = bean.
//!
//! Open subpaths of the shape are sewn as motif runs (motif length `size`, gaps
//! `spacing_x − size`). `Underlay::Auto` = none (light decorative fill); manual layers are
//! sewn first (shared frame of the light area kinds).
//!
//! **Motif column** (`Shape::Column`): motifs follow the column one after another, each scaled
//! uniformly so the drawing fills the local column width (88 %, bending with the rails); gaps
//! `max(0, spacing_x − size)`, spread evenly; the line between motifs runs along the column
//! where the drawing's base line falls.

use crate::common::{CORNER_DEG, DIRECT_GAP, Env, Link, Plan, num};
use crate::motif::Drawing;
use crate::motif_run::{RunSpec, trace};
use crate::shape::{Geo, Line, open_lines, polygons_of};
use kasnak_core::{MotifFillParams, Point, Result, Underlay};
use kasnak_geom::polygon::{all_rings, rotate_polygons};
use kasnak_geom::{ArcPolyline, Frame, JoinStyle, PointGrid, Polygon, SegmentIndex, offset_valid, resample};

/// Motif lines stay this far inside the outline (mm).
pub(crate) const CLIP_MARGIN: f64 = 0.2;
/// Longest walk along the outline between two pieces, in row spacings (at least 10 mm).
pub(crate) const WALK_MAX: f64 = 3.0;
/// Cost of a jump when choosing the next piece (mm-equivalent; a jump usually means a trim).
const JUMP_COST: f64 = 60.0;
/// Piece ends evaluated per step.
const CANDIDATES: usize = 8;
/// Share of the column width a motif fills.
const COLUMN_FILL: f64 = 0.88;

/// Resolved motif-fill parameters.
#[derive(Debug, Clone, Copy)]
struct Spec {
    size: f64,
    sx: f64,
    sy: f64,
    row_offset: f64,
    angle: f64,
    run: RunSpec,
}

impl Spec {
    fn new(p: &MotifFillParams, env: &Env) -> Spec {
        let size = num(p.size, 1.0, 500.0, 6.0);
        let sx = num(p.spacing_x, 0.5, 1000.0, 8.0).max(0.5 * size);
        let sy = num(p.spacing_y, 0.5, 1000.0, 8.0);
        let run = RunSpec::new(
            &kasnak_core::MotifRunParams {
                motif: String::new(),
                size,
                spacing: (sx - size).max(0.0),
                flip: false,
                alternate: false,
                repeats: p.repeats,
            },
            env,
        );
        Spec {
            size,
            sx,
            sy,
            row_offset: num(p.row_offset, 0.0, 1.0, 0.5),
            angle: num(p.angle_deg, -1e6, 1e6, 0.0).to_radians(),
            run,
        }
    }
}

/// Motif fill / motif column generator entry point.
pub(crate) fn generate(
    geo: &Geo,
    p: &MotifFillParams,
    u: &Underlay,
    drawing: &Drawing,
    entry: Option<Point>,
    exit: Option<Point>,
    env: &Env,
) -> Result<Plan> {
    let spec = Spec::new(p, env);
    if let Geo::Column { a, b, rungs, closed } = geo
        && let Some(col) = crate::satin::from_rails(a, b, rungs, *closed, false)
    {
        return Ok(column(&col, &spec, drawing, entry, exit));
    }
    let lines = geo.as_lines();
    let polys = polygons_of(&lines)?;
    let open = open_lines(&lines);
    let mut plan = Plan::new();
    if !polys.is_empty() {
        let closed: Vec<Line> = lines.iter().filter(|l| l.closed).cloned().collect();
        let area = kasnak_geom::polygon::area(&polys);
        let per_motif: usize = drawing.lines.iter().map(|l| l.len()).sum::<usize>() + 8;
        if area / (spec.sx * spec.sy) * per_motif as f64 > crate::common::MAX_POINTS {
            return Err(kasnak_core::Error::Invalid("motif fill would need too many stitches".into()));
        }
        plan =
            crate::area::generate(&Geo::Lines(closed), u, entry, exit, env, spec.angle, |polys, start| {
                Ok(fill(polys, &spec, drawing, start))
            })?;
    }
    if !open.is_empty() {
        let run = crate::motif_run::generate(&open, &spec.run, drawing, plan.end().or(entry), None);
        plan.append(run, Link::Jump);
    }
    Ok(plan)
}

/// Clip a polyline to the inside of the indexed rings: the inside parts, cut exactly at the
/// outline.
pub(crate) fn clip_polyline(poly: &[Point], index: &SegmentIndex) -> Vec<Vec<Point>> {
    let mut pieces: Vec<Vec<Point>> = Vec::new();
    let mut cur: Vec<Point> = Vec::new();
    let Some(&first) = poly.first() else { return pieces };
    let mut inside = index.point_inside(first);
    if inside {
        cur.push(first);
    }
    for w in poly.windows(2) {
        let (a, b) = (w[0], w[1]);
        let xs = index.crossings(a, b);
        if xs.is_empty() {
            if inside {
                cur.push(b);
            }
            continue;
        }
        let mut ts: Vec<f64> = vec![0.0];
        ts.extend(xs.iter().map(|c| c.t.clamp(0.0, 1.0)));
        ts.push(1.0);
        ts.dedup_by(|x, y| (*x - *y).abs() < 1e-12);
        // Classify every part between crossings by its middle (robust at vertices).
        for k in 0..ts.len() - 1 {
            let (t0, t1) = (ts[k], ts[k + 1]);
            let mid = index.point_inside(a.lerp(b, 0.5 * (t0 + t1)));
            if mid {
                if cur.is_empty() {
                    cur.push(a.lerp(b, t0));
                }
                cur.push(a.lerp(b, t1));
            } else if cur.len() >= 2 {
                pieces.push(std::mem::take(&mut cur));
            } else {
                cur.clear();
            }
            inside = mid;
        }
    }
    if inside && cur.len() >= 2 {
        pieces.push(cur);
    }
    pieces
}

/// Walks along the rings of a shape between points on (or near) them.
pub(crate) struct RingWalker {
    index: SegmentIndex,
    rings: Vec<ArcPolyline>,
    owner: Vec<(usize, usize)>,
}

impl RingWalker {
    pub fn new(polys: &[Polygon]) -> RingWalker {
        let rings: Vec<&[Point]> = all_rings(polys).into_iter().filter(|r| r.len() >= 2).collect();
        RingWalker {
            index: SegmentIndex::from_rings(&rings),
            owner: rings.iter().enumerate().flat_map(|(ri, r)| (0..r.len()).map(move |i| (ri, i))).collect(),
            rings: rings.iter().map(|r| ArcPolyline::new(r, true)).collect(),
        }
    }

    /// The shorter walk along the ring nearest to both points (each within `near` of it):
    /// `(path ending at b, length)`.
    pub fn walk(&self, a: Point, b: Point, near: f64) -> Option<(Vec<Point>, f64)> {
        let proj = |p: Point| -> Option<(usize, f64, Point, f64)> {
            let (q, d, seg) = self.index.nearest(p, near)?;
            let (r, i) = *self.owner.get(seg)?;
            let ring = &self.rings[r];
            Some((r, ring.cumulative()[i] + ring.points()[i].dist(q), q, d))
        };
        let (ra, sa, qa, da) = proj(a)?;
        let (rb, sb, _, db) = proj(b)?;
        if ra != rb {
            return None;
        }
        let ring = &self.rings[ra];
        let l = ring.length();
        let fwd = (sb - sa).rem_euclid(l);
        let mut path = if fwd <= l - fwd {
            ring.sub_path(sa, sb)
        } else {
            let mut v = ring.sub_path(sb, sa);
            v.reverse();
            v
        };
        if path.first().is_none_or(|f| f.dist(qa) > 1e-9) {
            path.insert(0, qa);
        }
        if path.last().is_none_or(|x| x.dist(b) > 1e-9) {
            path.push(b);
        }
        Some((path, da + fwd.min(l - fwd) + db))
    }
}

/// The motif rows over the polygons, sewn piece by piece.
fn fill(polys: &[Polygon], spec: &Spec, d: &Drawing, start: Option<Point>) -> Plan {
    let frame = Frame::new(spec.angle);
    let local = rotate_polygons(polys, -spec.angle);
    let mut clip = offset_valid(&local, -CLIP_MARGIN, JoinStyle::Round);
    if clip.is_empty() {
        clip = local.clone();
    }
    let b = kasnak_geom::polygon::bounds(&clip);
    if b.is_empty() {
        return Plan::new();
    }
    let index = SegmentIndex::from_polygons(&clip);
    let (size, sx, sy) = (spec.size, spec.sx, spec.sy);
    let (ylo, yhi) = (d.ymin.min(0.0) * size, d.ymax.max(0.0) * size);
    let k0 = ((b.min.y - yhi) / sy).floor() as i64;
    let k1 = ((b.max.y - ylo) / sy).ceil() as i64;
    let min_piece = (0.25 * size).max(1.5);
    let mut pieces: Vec<Vec<Point>> = Vec::new();
    for k in k0..=k1.min(k0 + 2_000_000) {
        let y = k as f64 * sy;
        let off = if k.rem_euclid(2) == 1 { spec.row_offset * sx } else { 0.0 };
        let m0 = ((b.min.x - size - off) / sx).floor() as i64;
        let m1 = ((b.max.x + size - off) / sx).ceil() as i64;
        let mut row: Vec<Point> = vec![Point::new(b.min.x - 1.0, y)];
        for m in m0..=m1.min(m0 + 1_000_000) {
            let x0 = m as f64 * sx + off - size / 2.0;
            row.push(Point::new(x0, y));
            for line in &d.lines {
                row.extend(line.iter().map(|q| Point::new(x0 + q.x * size, y + q.y * size)));
            }
            row.push(Point::new(x0 + size, y));
        }
        row.push(Point::new(b.max.x + 1.0, y));
        row.dedup_by(|a, b| a.dist(*b) < 1e-9);
        for piece in clip_polyline(&row, &index) {
            if kasnak_geom::polyline::length(&piece) >= min_piece {
                pieces.push(piece);
            }
        }
    }
    let walker = RingWalker::new(&clip);
    let start_l = start.map(|p| frame.to_local(p));
    route_pieces(&pieces, &walker, start_l, WALK_MAX * sy.max(10.0 / WALK_MAX), &spec.run)
        .map(|p| frame.to_world(p))
}

/// Sew pieces (polylines that end on the outline) greedily: the cheapest piece end next —
/// direct stitch, walk along the outline up to `walk_max` mm, or a jump.
pub(crate) fn route_pieces(
    pieces: &[Vec<Point>],
    walker: &RingWalker,
    start: Option<Point>,
    walk_max: f64,
    run: &RunSpec,
) -> Plan {
    let mut plan = Plan::new();
    let n = pieces.len();
    if n == 0 {
        return plan;
    }
    let near = CLIP_MARGIN + 0.3;
    let mut grid: PointGrid<(u32, bool)> = PointGrid::new(
        pieces
            .iter()
            .enumerate()
            .flat_map(|(i, p)| [(p[0], (i as u32, false)), (p[p.len() - 1], (i as u32, true))])
            .collect(),
    );
    let mut done = vec![false; n];
    let mut cur = start;
    for _ in 0..n {
        let cands: Vec<(u32, bool)> = match cur {
            Some(p) => {
                grid.nearest_k(p, CANDIDATES, |(i, _)| !done[i as usize]).into_iter().map(|x| x.2).collect()
            }
            None => {
                // Top-most, then left-most piece start.
                let first = (0..n).min_by(|&a, &b| {
                    let (pa, pb) = (pieces[a][0], pieces[b][0]);
                    pa.y.total_cmp(&pb.y).then(pa.x.total_cmp(&pb.x))
                });
                first.map(|i| vec![(i as u32, false)]).unwrap_or_default()
            }
        };
        let mut best: Option<(f64, usize, bool, Option<Vec<Point>>)> = None;
        for (i, rev) in cands {
            let piece = &pieces[i as usize];
            let en = if rev { piece[piece.len() - 1] } else { piece[0] };
            let (cost, route) = match cur {
                None => (0.0, None),
                Some(p) => {
                    let d = p.dist(en);
                    if d <= DIRECT_GAP {
                        (d, Some(vec![en]))
                    } else {
                        let jump = JUMP_COST + 3.0 * d;
                        match walker.walk(p, en, near) {
                            Some((path, len)) if len <= walk_max && len < jump => (len, Some(path)),
                            _ => (jump, None),
                        }
                    }
                }
            };
            if best.as_ref().is_none_or(|b| cost < b.0) {
                best = Some((cost, i as usize, rev, route));
            }
        }
        let Some((_, i, rev, route)) = best else { break };
        done[i] = true;
        let piece = &pieces[i];
        grid.remove(piece[0], (i as u32, false));
        grid.remove(piece[piece.len() - 1], (i as u32, true));
        let mut pts = piece.clone();
        if rev {
            pts.reverse();
        }
        let sewn = crate::run::bean(&trace(&pts, run.max_len, run.min_len, run.tol), run.repeats);
        match (cur, route) {
            (Some(p), Some(path)) if !plan.is_empty() => {
                let mut walk = vec![p];
                walk.extend(path);
                let mut all: Vec<Point> =
                    resample(&walk, false, run.max_len, CORNER_DEG).into_iter().skip(1).collect();
                if all.last().is_some_and(|l| l.dist(sewn[0]) < 1e-9) {
                    all.pop();
                }
                all.extend(sewn);
                plan.push(Link::Stitch, all);
            }
            _ => plan.push(Link::Jump, sewn),
        }
        cur = plan.end();
    }
    plan
}

/// Motifs along a satin column, scaled to its width.
fn column(
    col: &crate::satin::Column,
    spec: &Spec,
    d: &Drawing,
    entry: Option<Point>,
    exit: Option<Point>,
) -> Plan {
    let n = col.len();
    let mut a: Vec<Point> = col.a[..n].to_vec();
    let mut b: Vec<Point> = col.b[..n].to_vec();
    if col.closed {
        a.push(a[0]);
        b.push(b[0]);
    }
    let c: Vec<Point> = a.iter().zip(&b).map(|(p, q)| p.lerp(*q, 0.5)).collect();
    let mut cum = vec![0.0];
    for i in 1..c.len() {
        cum.push(cum[i - 1] + c[i - 1].dist(c[i]));
    }
    let total = cum[cum.len() - 1];
    if total < 1e-6 || !total.is_finite() {
        return Plan::new();
    }
    // Which rail is on the left of the column direction (motif "above" goes there)?
    let left_votes: f64 = (1..c.len())
        .map(|i| {
            let t = c[i] - c[i - 1];
            if t.cross(a[i] - c[i]) < 0.0 { 1.0 } else { -1.0 }
        })
        .sum();
    let (left, right) = if left_votes >= 0.0 { (&a, &b) } else { (&b, &a) };
    let pair = |s: f64| -> (Point, Point) {
        let s = s.clamp(0.0, total);
        let i = cum.partition_point(|x| *x <= s).saturating_sub(1).min(cum.len() - 2);
        let seg = cum[i + 1] - cum[i];
        let t = if seg > 0.0 { ((s - cum[i]) / seg).clamp(0.0, 1.0) } else { 0.0 };
        (left[i].lerp(left[i + 1], t), right[i].lerp(right[i + 1], t))
    };
    let width_at = |s: f64| {
        let (l, r) = pair(s);
        l.dist(r)
    };
    let span = d.ymax - d.ymin;
    let (ylo, yspan) = if span < 0.05 { (-0.5, 1.0) } else { (d.ymin, span) };
    let fit = |y: f64| 0.5 * (1.0 - COLUMN_FILL) + COLUMN_FILL * ((y - ylo) / yspan);
    let gap = (spec.sx - spec.size).max(0.0);
    // Motif lengths follow the local width (mean over the motif's own span).
    let len_at = |s: f64| -> f64 {
        let mut len = COLUMN_FILL * width_at(s) / yspan;
        for _ in 0..2 {
            let w = (0..=4).map(|k| width_at(s + len * k as f64 / 4.0)).sum::<f64>() / 5.0;
            len = COLUMN_FILL * w / yspan;
        }
        len
    };
    let min_len = 1.0;
    let mut placed: Vec<(f64, f64)> = Vec::new();
    let mut s = 0.0;
    while s < total && placed.len() < 1_000_000 {
        let len = len_at(s);
        if len < min_len {
            s += 0.5;
            continue;
        }
        if s + len > total + 1e-9 {
            break;
        }
        placed.push((s, len));
        s += len + gap;
    }
    // Spread the leftover evenly between (and, on open columns, around) the motifs.
    if let Some(&(ls, ll)) = placed.last() {
        let leftover = (total - (ls + ll)).max(0.0) + if col.closed { gap } else { 0.0 };
        let parts = if col.closed { placed.len() } else { placed.len() + 1 };
        let extra = leftover / parts as f64;
        for (k, m) in placed.iter_mut().enumerate() {
            m.0 += extra * if col.closed { k as f64 } else { (k + 1) as f64 };
        }
    }
    let base_f = fit(0.0f64.clamp(ylo, ylo + yspan));
    let mut out: Vec<Point> = Vec::new();
    let mut push = |p: Point| {
        if out.last().is_none_or(|l: &Point| l.dist(p) > 1e-9) {
            out.push(p);
        }
    };
    let base_between = |s0: f64, s1: f64, push: &mut dyn FnMut(Point)| {
        let (l, r) = pair(s0);
        push(l.lerp(r, base_f));
        for i in cum.partition_point(|x| *x <= s0)..cum.partition_point(|x| *x < s1) {
            push(left[i].lerp(right[i], base_f));
        }
        let (l, r) = pair(s1);
        push(l.lerp(r, base_f));
    };
    let mut cursor = 0.0;
    for &(s0, len) in &placed {
        base_between(cursor, s0, &mut push);
        for line in &d.lines {
            for q in line {
                let (l, r) = pair(s0 + (q.x - d.xmin.min(0.0)) * len);
                push(l.lerp(r, fit(q.y)));
            }
        }
        cursor = s0 + len;
    }
    base_between(cursor, total, &mut push);
    let mut needles =
        crate::run::bean(&trace(&out, spec.run.max_len, spec.run.min_len, spec.run.tol), spec.run.repeats);
    if needles.is_empty() {
        return Plan::new();
    }
    if col.closed {
        if let Some(e) = entry.or(exit) {
            // Start (and end) at the needle point nearest the pin.
            let body = &needles[..needles.len() - 1];
            let k = (0..body.len()).min_by(|&i, &j| body[i].dist(e).total_cmp(&body[j].dist(e))).unwrap_or(0);
            let mut rot: Vec<Point> = body[k..].iter().chain(body[..k].iter()).copied().collect();
            rot.push(rot[0]);
            needles = rot;
        }
    } else {
        let (f, l) = (needles[0], needles[needles.len() - 1]);
        let reverse = match (entry, exit) {
            (Some(e), _) => e.dist(l) < e.dist(f),
            (None, Some(x)) => x.dist(f) < x.dist(l),
            _ => false,
        };
        if reverse {
            needles.reverse();
        }
    }
    Plan::single(needles)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    #[test]
    fn clip_cuts_at_the_outline() {
        let polys = kasnak_geom::polygons_from_rings(&[vec![p(0., 0.), p(10., 0.), p(10., 10.), p(0., 10.)]]);
        let idx = SegmentIndex::from_polygons(&polys);
        let pieces =
            clip_polyline(&[p(-5., 5.), p(5., 5.), p(5., 15.), p(8., 15.), p(8., 5.), p(15., 5.)], &idx);
        assert_eq!(pieces.len(), 2, "{pieces:?}");
        assert!(pieces[0][0].dist(p(0., 5.)) < 1e-9);
        assert!(pieces[0].last().unwrap().dist(p(5., 10.)) < 1e-9);
        assert!(pieces[1][0].dist(p(8., 10.)) < 1e-9);
        assert!(pieces[1].last().unwrap().dist(p(10., 5.)) < 1e-9);
    }
}
