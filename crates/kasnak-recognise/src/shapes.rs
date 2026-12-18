//! The shapes behind the stitches: satin rails and rungs, fill cells, running lines.

use crate::trace::{Measure, Node, Pass, SAME, Span, median};
use kasnak_core::{Point, Rect};
use kasnak_geom::{ArcPolyline, Polygon};

/// A satin column read from a span.
#[derive(Debug, Clone)]
pub(crate) struct Satin {
    pub rail_a: Vec<Point>,
    pub rail_b: Vec<Point>,
    pub rungs: Vec<[Point; 2]>,
    /// The needle points' outline (for what this column covers).
    pub area: Polygon,
}

/// A satin stitch on rail A at `sa` may sit this far (mm, along rail B) from where the pairing
/// between rungs puts it, or this share of the column width, whichever is larger.
const RUNG_TOL: f64 = 0.3;
const RUNG_TOL_WIDTH: f64 = 0.08;
/// Most rungs one column gets.
const MAX_RUNGS: usize = 200;
/// A rail point is a shortened stitch when the column is this much narrower there than at both
/// neighbours on the same rail.
const SHORT_RATIO: f64 = 0.9;

/// Satin column of a span: needle points alternate between the rails. `pull` per side is taken
/// off each stitch, so Kasnak, adding it back, sews where the file did.
pub(crate) fn satin(n: &[Node], passes: &[Pass], span: &Span, pull: f64) -> Option<Satin> {
    let rows: Vec<&Pass> = span.rows.iter().map(|&i| &passes[i]).collect();
    let lens: Vec<f64> = rows.iter().map(|r| r.len(n)).collect();
    let cut = |k: usize| pull.clamp(0.0, 0.25 * lens[k]);
    // Rail entries: (needle point, point with the pull taken off, width there, row whose stitch ends there).
    let mut sides: [Vec<(Point, Point, f64, usize)>; 2] = [Vec::new(), Vec::new()];
    let (s0, u0) = (rows[0].start(n), rows[0].dir(n));
    sides[0].push((s0, s0 + u0 * cut(0), lens[0], 0));
    for (k, r) in rows.iter().enumerate() {
        let e = r.end(n);
        let w = 0.5 * (lens[k] + lens.get(k + 1).copied().unwrap_or(lens[k]));
        sides[(k + 1) % 2].push((e, e - r.dir(n) * cut(k), w, k));
    }
    let area = {
        let mut ring: Vec<Point> = sides[0].iter().map(|e| e.0).collect();
        ring.extend(sides[1].iter().rev().map(|e| e.0));
        Polygon::from_ring(ring)
    };
    // Shortened stitches on the inside of curves do not reach the rail: leave their points out.
    // `index`: the rail point of every entry (`None` when left out).
    let mut rails: [Vec<Point>; 2] = [Vec::new(), Vec::new()];
    let mut index: [Vec<Option<usize>>; 2] = [Vec::new(), Vec::new()];
    for (side, entries) in sides.iter().enumerate() {
        for (i, e) in entries.iter().enumerate() {
            let dip =
                i > 0 && i + 1 < entries.len() && e.2 < SHORT_RATIO * entries[i - 1].2.min(entries[i + 1].2);
            if dip {
                index[side].push(None);
                continue;
            }
            if rails[side].last().is_none_or(|q: &Point| q.dist(e.1) > SAME) {
                rails[side].push(e.1);
            }
            index[side].push(Some(rails[side].len() - 1));
        }
    }
    let [rail_a, rail_b] = rails;
    if rail_a.len() < 2 || rail_b.len() < 2 {
        return None;
    }
    // Each stitch's ends on the rails, known from the sewing order (row k starts at entry k / 2 of
    // side k % 2 and ends at entry (k + 1) / 2 of the other side): no nearest-point search, which
    // picks the wrong end where a column comes back over its own start.
    let at: Vec<(usize, usize, f64)> = (0..rows.len())
        .filter_map(|k| {
            let (start, end) = (index[k % 2][k / 2], index[(k + 1) % 2][k.div_ceil(2)]);
            let (a, b) = if k % 2 == 0 { (start?, end?) } else { (end?, start?) };
            Some((a, b, lens[k]))
        })
        .collect();
    let rungs = rungs(&rail_a, &rail_b, &at);
    Some(Satin { rail_a, rail_b, rungs, area })
}

/// Rungs that keep the file's stitch angles: start with the rails' ends paired, then add the
/// stitch that the pairing between rungs misses most, until every stitch is within tolerance.
/// Always at least two (they tell Kasnak which way rail B runs). `at`: each stitch's rail points
/// (indices into rails A and B) and its length.
fn rungs(rail_a: &[Point], rail_b: &[Point], at: &[(usize, usize, f64)]) -> Vec<[Point; 2]> {
    let (pa, pb) = (ArcPolyline::new(rail_a, false), ArcPolyline::new(rail_b, false));
    let (la, lb) = (pa.length(), pb.length());
    // The two stitches at a point of rail A lean forward and back by half the spacing (the
    // zig-zag): their mean is the pairing across the column.
    let mut paired: Vec<(usize, f64, f64, usize)> = Vec::new();
    for &(a, b, w) in at {
        match paired.last_mut() {
            Some(last) if last.0 == a => {
                last.1 += pb.cumulative()[b];
                last.2 += w;
                last.3 += 1;
            }
            _ => paired.push((a, pb.cumulative()[b], w, 1)),
        }
    }
    let at: Vec<(f64, f64, f64)> =
        paired.iter().map(|&(a, sb, w, k)| (pa.cumulative()[a], sb / k as f64, w / k as f64)).collect();
    let mut knots: Vec<(f64, f64)> = vec![(0.0, 0.0), (la, lb)];
    let mut chosen: Vec<(f64, f64)> = Vec::new();
    let add = |knots: &mut Vec<(f64, f64)>, chosen: &mut Vec<(f64, f64)>, k: (f64, f64)| -> bool {
        let i = knots.partition_point(|x| x.0 < k.0);
        if i == 0 || i >= knots.len() {
            return false;
        }
        let (lo, hi) = (knots[i - 1], knots[i]);
        if k.0 <= lo.0 + 1e-6 || k.0 >= hi.0 - 1e-6 || k.1 <= lo.1 + 1e-6 || k.1 >= hi.1 - 1e-6 {
            return false;
        }
        knots.insert(i, k);
        chosen.push(k);
        true
    };
    let mut tried = vec![false; at.len()];
    while chosen.len() < MAX_RUNGS {
        let worst = at
            .iter()
            .enumerate()
            .filter(|(i, _)| !tried[*i])
            .map(|(i, &(sa, sb, w))| {
                let j = knots.partition_point(|x| x.0 < sa).clamp(1, knots.len() - 1);
                let (lo, hi) = (knots[j - 1], knots[j]);
                let t = if hi.0 - lo.0 > 1e-9 { (sa - lo.0) / (hi.0 - lo.0) } else { 0.0 };
                let err = (lo.1 + t * (hi.1 - lo.1) - sb).abs() / RUNG_TOL.max(RUNG_TOL_WIDTH * w);
                (i, err)
            })
            .max_by(|x, y| x.1.total_cmp(&y.1));
        let Some((i, err)) = worst else { break };
        if err <= 1.0 {
            break;
        }
        tried[i] = true;
        add(&mut knots, &mut chosen, (at[i].0, at[i].1));
    }
    // At least two, spread along the column.
    for f in [0.33, 0.67, 0.5, 0.2, 0.8] {
        if chosen.len() >= 2 || at.is_empty() {
            break;
        }
        let i = ((at.len() - 1) as f64 * f).round() as usize;
        add(&mut knots, &mut chosen, (at[i].0, at[i].1));
    }
    chosen.sort_by(|x, y| x.0.total_cmp(&y.0));
    chosen.into_iter().map(|(sa, sb)| [pa.point_at(sa), pb.point_at(sb)]).collect()
}

/// One cell of a fill: rows side by side, each a straight line across the shape.
#[derive(Debug, Clone)]
pub(crate) struct Cell {
    /// Outline with the pull compensation taken off the row ends.
    pub area: Polygon,
    /// Median length of whole stitches inside rows (`None`: every row is one stitch).
    pub stitch: Option<f64>,
    pub bounds: Rect,
}

/// Fill cell of a span. Rows are measured in a frame where they run along x.
pub(crate) fn cell(n: &[Node], passes: &[Pass], span: &Span, m: &Measure, pull: f64) -> Option<Cell> {
    let mut rows: Vec<(f64, f64, f64)> = Vec::new();
    let mut stitches = Vec::new();
    for &i in &span.rows {
        let p = &passes[i];
        let pts: Vec<Point> = (p.a..=p.b).map(|k| n[k].p.rotate(-m.axis)).collect();
        let y = median(pts.iter().map(|q| q.y).collect())?;
        // The row's ends are its turn points, shared with the rows before and after it.
        let (x0, x1) =
            pts.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), q| (a.min(q.x), b.max(q.x)));
        if x1 - x0 < 1e-6 {
            continue;
        }
        let c = pull.clamp(0.0, 0.25 * (x1 - x0));
        rows.push((y, x0 + c, x1 - c));
        if p.b >= p.a + 3 {
            stitches.extend((p.a + 2..p.b).map(|k| n[k].p.dist(n[k - 1].p)));
        }
    }
    if rows.len() < 2 {
        return None;
    }
    rows.sort_by(|x, y| x.0.total_cmp(&y.0));
    let h = 0.5 * m.gap;
    let (first, last) = (rows[0], rows[rows.len() - 1]);
    let mut ring = vec![Point::new(first.1, first.0 - h)];
    ring.extend(rows.iter().map(|r| Point::new(r.1, r.0)));
    ring.push(Point::new(last.1, last.0 + h));
    ring.push(Point::new(last.2, last.0 + h));
    ring.extend(rows.iter().rev().map(|r| Point::new(r.2, r.0)));
    ring.push(Point::new(first.2, first.0 - h));
    let ring: Vec<Point> = ring.into_iter().map(|q| q.rotate(m.axis)).collect();
    let area = Polygon::from_ring(ring);
    Some(Cell { bounds: area.bounds(), area, stitch: median(stitches) })
}

/// A running line: its needle points, closed when it ends where it started around an area (a
/// line sewn out and back stays open).
pub(crate) fn run_line(mut pts: Vec<Point>, stitch: f64) -> (Vec<Point>, bool) {
    let len = kasnak_geom::polyline::length(&pts);
    if pts.len() >= 4
        && len >= 3.0 * stitch
        && kasnak_geom::polyline::signed_area(&pts).abs() >= stitch * stitch
    {
        let gap = pts[0].dist(pts[pts.len() - 1]);
        if gap <= SAME {
            pts.pop();
            return (pts, true);
        }
        if gap <= 0.6 * stitch {
            return (pts, true);
        }
    }
    (pts, false)
}
