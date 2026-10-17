//! Running stitch and bean (triple) stitch along lines (PLAN.md §6.2).

use crate::common::{CORNER_DEG, Env, Link, Plan, gap_link};
use crate::shape::Line;
use kasnak_core::{Point, RunParams};
use kasnak_geom::polyline::ring_start_near;
use kasnak_geom::resample;

/// Number of passes per segment: 0 → 1, even counts are rounded up to the next odd
/// number, capped at 9.
pub(crate) fn normalise_repeats(r: u8) -> usize {
    let r = (r as usize).clamp(1, 9);
    if r.is_multiple_of(2) { r + 1 } else { r }
}

/// Resample a line every `length` mm keeping corners; closed lines return to the start.
pub(crate) fn run_points(points: &[Point], closed: bool, length: f64) -> Vec<Point> {
    let mut pts = resample(points, closed, length, CORNER_DEG);
    if closed && pts.len() > 1 {
        pts.push(pts[0]);
    }
    pts
}

/// Bean stitch: each segment sewn `repeats` times (forward, back, forward, ...).
pub(crate) fn bean(pts: &[Point], repeats: usize) -> Vec<Point> {
    if repeats <= 1 || pts.len() < 2 {
        return pts.to_vec();
    }
    let mut out = Vec::with_capacity(pts.len() * repeats);
    out.push(pts[0]);
    for w in pts.windows(2) {
        for k in 0..repeats {
            out.push(if k % 2 == 0 { w[1] } else { w[0] });
        }
    }
    out
}

/// Orient one line for sewing: closed lines start at the point nearest `start_near`
/// (or end there if only `end_near` is given); open lines are reversed when that brings
/// their start closer to `start_near` (or their end closer to `end_near`).
pub(crate) fn orient(line: &Line, start_near: Option<Point>, end_near: Option<Point>) -> Vec<Point> {
    let pts = &line.points;
    if pts.is_empty() {
        return Vec::new();
    }
    if line.closed {
        match start_near.or(end_near) {
            Some(p) => ring_start_near(pts, p),
            None => pts.clone(),
        }
    } else {
        let first = pts[0];
        let last = pts[pts.len() - 1];
        let reverse = match (start_near, end_near) {
            (Some(s), _) => s.dist(last) < s.dist(first),
            (None, Some(e)) => e.dist(first) < e.dist(last),
            (None, None) => false,
        };
        let mut v = pts.clone();
        if reverse {
            v.reverse();
        }
        v
    }
}

/// Generate running / bean stitches along all lines (given order, connected by direct
/// stitches when contiguous, else jumps).
pub(crate) fn generate(
    lines: &[Line],
    params: &RunParams,
    entry: Option<Point>,
    exit: Option<Point>,
    env: &Env,
) -> Plan {
    let length = env.stitch_len(params.length, 2.5);
    let repeats = normalise_repeats(params.repeats);
    run_lines(lines, length, repeats, entry, exit)
}

/// Shared implementation (also used as the fallback for area stitches on open paths).
pub(crate) fn run_lines(
    lines: &[Line],
    length: f64,
    repeats: usize,
    entry: Option<Point>,
    exit: Option<Point>,
) -> Plan {
    let mut plan = Plan::new();
    let mut cur: Option<Point> = entry;
    let n = lines.len();
    for (i, line) in lines.iter().enumerate() {
        let start_near = if i == 0 { entry.or(cur) } else { cur };
        let end_near = if i + 1 == n { exit } else { None };
        // For later open lines keep the drawn direction unless reversing removes a jump.
        let pts = if i > 0 && !line.closed {
            let first = line.points[0];
            let last = line.points[line.points.len() - 1];
            match cur {
                Some(c)
                    if c.dist(last) + 1e-9 < c.dist(first) && c.dist(last) <= crate::common::DIRECT_GAP =>
                {
                    line.points.iter().rev().copied().collect()
                }
                _ => line.points.clone(),
            }
        } else if line.closed || i == 0 {
            orient(line, start_near, if start_near.is_none() { end_near } else { None })
        } else {
            line.points.clone()
        };
        let mut sewn =
            if pts.len() == 1 { pts } else { bean(&run_points(&pts, line.closed, length), repeats) };
        if sewn.is_empty() {
            continue;
        }
        let link = if i == 0 { Link::Jump } else { gap_link(plan.end(), sewn[0]) };
        if link == Link::Stitch && plan.end().is_some_and(|e| e.dist(sewn[0]) < 1e-9) {
            sewn.remove(0);
        }
        cur = sewn.last().copied().or(cur);
        plan.push(link, sewn);
    }
    plan
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    #[test]
    fn repeats_are_odd() {
        assert_eq!(normalise_repeats(0), 1);
        assert_eq!(normalise_repeats(1), 1);
        assert_eq!(normalise_repeats(2), 3);
        assert_eq!(normalise_repeats(3), 3);
        assert_eq!(normalise_repeats(200), 9);
    }

    #[test]
    fn bean_pattern() {
        let b = bean(&[p(0., 0.), p(1., 0.), p(2., 0.)], 3);
        assert_eq!(b, vec![p(0., 0.), p(1., 0.), p(0., 0.), p(1., 0.), p(2., 0.), p(1., 0.), p(2., 0.)]);
    }

    #[test]
    fn closed_run_returns_to_start_and_honours_entry() {
        let line = Line { points: vec![p(0., 0.), p(10., 0.), p(10., 10.), p(0., 10.)], closed: true };
        let plan = run_lines(&[line], 2.5, 1, Some(p(10.0, 5.0)), None);
        assert_eq!(plan.start(), Some(p(10.0, 5.0)));
        assert_eq!(plan.end(), Some(p(10.0, 5.0)));
    }

    #[test]
    fn open_run_reversed_for_entry() {
        let line = Line { points: vec![p(0., 0.), p(10., 0.)], closed: false };
        let plan = run_lines(std::slice::from_ref(&line), 2.5, 1, Some(p(11.0, 0.0)), None);
        assert_eq!(plan.start(), Some(p(10.0, 0.0)));
        let plan = run_lines(&[line], 2.5, 1, None, Some(p(-1.0, 0.0)));
        assert_eq!(plan.end(), Some(p(0.0, 0.0)));
    }
}
