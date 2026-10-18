//! Lock stitches (tie-in / tie-off), PLAN.md §6.8.
//!
//! Lock stitches are placed **on the object's own stitch path**: starting at the anchor (the
//! entry for a tie-in, the exit for a tie-off) they go back and forth along the path for
//! `length` mm. Walking along the path (instead of along one segment) keeps them inside the
//! object even when the first segment is shorter than the lock length. Every lock stitch, and
//! the stitch from the last lock point back onto the path, is at least the machine's minimum
//! stitch length: the lock point is moved further along the path when needed, and path points
//! that the lock already covers are skipped.

use kasnak_core::{LockSettings, LockStyle, Point};

/// Point at arc length `dist` along `path` (clamped to the end).
#[cfg(test)]
pub(crate) fn point_along(path: &[Point], dist: f64) -> Point {
    let mut left = dist.max(0.0);
    for w in path.windows(2) {
        let seg = w[0].dist(w[1]);
        if seg >= left && seg > 0.0 {
            return w[0].lerp(w[1], left / seg);
        }
        left -= seg;
    }
    path.last().copied().unwrap_or(Point::ZERO)
}

/// Lock stitches planned for a path that starts at the anchor `path[0]`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Lock {
    /// Needle positions after the anchor (the needle is already at the anchor).
    pub points: Vec<Point>,
    /// Index of the first path point to sew after the locks (a tie-in continues there). Path
    /// points before it are covered by the lock stitches. `1` when the locks end at the anchor.
    pub resume: usize,
}

impl Lock {
    fn none() -> Lock {
        Lock { points: Vec::new(), resume: 1 }
    }
}

/// Lock stitches for a path starting at the anchor `path[0]`; `min_len` is the shortest
/// allowed stitch. No locks when disabled or when the path is too short to hold them.
///
/// - `BackAndForth`: `count` stitches alternating between lock point A and the anchor, where A
///   is `length` mm along the path (further if A would be closer than `min_len` to the anchor).
/// - `Triangle`: cycles A → C → anchor, where C lies half a lock length forward and half a lock
///   length to the side the path turns to (the object's interior). A sequence never ends at C.
///   On a straight path there is no interior side, so it falls back to back-and-forth (never
///   outside the object).
pub(crate) fn lock_points(path: &[Point], locks: &LockSettings, min_len: f64) -> Lock {
    if locks.style == LockStyle::None || locks.count == 0 || path.len() < 2 {
        return Lock::none();
    }
    let min_len = if min_len.is_finite() { min_len.max(0.05) } else { 0.05 };
    let length = if locks.length.is_finite() { locks.length.clamp(0.1, 5.0) } else { 0.7 };
    if locks.style == LockStyle::RunBack {
        return run_back(path, locks.count as usize, length, min_len);
    }
    // Straight distance A must keep from the anchor (triangle sides are ~0.7 of it).
    let triangle = locks.style == LockStyle::Triangle;
    let need = if triangle { min_len / 0.7 } else { min_len };
    let length = length.max(need);

    // Walk to arc length `length`, then on until A is at least `need` from the anchor.
    let anchor = path[0];
    let limit = 4.0 * length;
    let mut walked = 0.0;
    let mut found: Option<(Point, usize)> = None; // (A, index of the next path point after A)
    for i in 0..path.len() - 1 {
        let (p, q) = (path[i], path[i + 1]);
        let seg = p.dist(q);
        if walked + seg >= length && seg > 0.0 {
            let t = ((length - walked).max(0.0) / seg).min(1.0);
            let cand = p.lerp(q, t);
            if cand.dist(anchor) >= need {
                found = Some((cand, i + 1));
                break;
            }
            if q.dist(anchor) >= need {
                found = Some((q, i + 2));
                break;
            }
        }
        walked += seg;
        if walked > limit {
            break;
        }
    }
    let Some((a, mut next)) = found else { return Lock::none() };
    // Skip path points the lock already covers (they would give stitches shorter than allowed).
    while next < path.len() && path[next].dist(a) < min_len {
        next += 1;
    }
    let count = locks.count as usize;
    let back_and_forth =
        |a: Point| -> Vec<Point> { (0..count).map(|i| if i % 2 == 0 { a } else { anchor }).collect() };
    let points = match locks.style {
        LockStyle::None => Vec::new(),
        LockStyle::BackAndForth | LockStyle::RunBack => back_and_forth(a),
        LockStyle::Triangle => {
            let d = (a - anchor).normalized();
            let l = a.dist(anchor);
            // Which side does the path turn to? (Look far enough to cross a satin column.)
            let mut side = 0.0;
            let mut walked = 0.0;
            for w in path.windows(2) {
                if walked > (4.0 * l).max(12.0) {
                    break;
                }
                let c = d.cross(w[1] - anchor);
                if c.abs() > 0.05 * l {
                    side = c.signum();
                    break;
                }
                walked += w[0].dist(w[1]);
            }
            if side == 0.0 || d == Point::ZERO {
                back_and_forth(a)
            } else {
                let c = anchor + d * (0.5 * l) + d.perp() * (side * 0.5 * l);
                let cycle = [a, c, anchor];
                let mut pts: Vec<Point> = (0..count).map(|i| cycle[i % 3]).collect();
                if count % 3 == 2 {
                    pts.push(anchor);
                }
                pts
            }
        }
    };
    let resume = if points.last() == Some(&a) { next } else { 1 };
    Lock { points, resume }
}

/// Shortest run-back step the planner shortens to when the first segment is short (mm); the
/// reference uses 0.4–0.5 mm there.
const RUN_BACK_MIN_STEP: f64 = 0.4;

/// `RunBack` (D-48): `count` steps of `step` mm forward **along the path**, then back over the
/// same needle holes to the anchor (count 2: P1, P2, P1, anchor). When the first segment is too
/// short for the whole lock, the steps shrink so that it stays on that segment (down to
/// [`RUN_BACK_MIN_STEP`] and the machine minimum); otherwise they follow the path round the
/// corner. Every step is at least `min_len` long (a step that a fold brings closer walks on);
/// a path too short for even one step gets no lock. The sewing resumes at the first path point
/// after the anchor (the lock lies on the path and ends at the anchor).
fn run_back(path: &[Point], count: usize, step: f64, min_len: f64) -> Lock {
    let anchor = path[0];
    let mut step = step.max(min_len);
    let first = path[0].dist(path[1]);
    let floor = RUN_BACK_MIN_STEP.max(min_len).min(step);
    if first < count as f64 * step && first / count as f64 >= floor {
        step = first / count as f64;
    }
    // Cumulative arc length of the path (only as far as the lock can reach).
    let reach = 4.0 * step * count as f64 + 1.0;
    let mut cum = Vec::with_capacity(path.len().min(64));
    let mut total = 0.0;
    cum.push(0.0);
    for w in path.windows(2) {
        total += w[0].dist(w[1]);
        cum.push(total);
        if total > reach {
            break;
        }
    }
    let at = |s: f64| -> Point {
        let i = cum.partition_point(|&c| c < s).clamp(1, cum.len() - 1);
        let seg = cum[i] - cum[i - 1];
        if seg > 0.0 { path[i - 1].lerp(path[i], ((s - cum[i - 1]) / seg).clamp(0.0, 1.0)) } else { path[i] }
    };
    let mut forward: Vec<Point> = Vec::with_capacity(count);
    let (mut prev, mut walked) = (anchor, 0.0);
    for _ in 0..count {
        // Arc length `step` further (a shorter last step where the path ends); walk on (in
        // 0.05 mm steps, at most one more step) while a fold keeps the point closer than
        // `min_len` to the previous hole.
        let mut s = (walked + step).min(total);
        while s < total && at(s).dist(prev) < min_len && s < walked + 2.0 * step {
            s = (s + 0.05).min(total);
        }
        let p = at(s);
        if p.dist(prev) < min_len || p.dist(anchor) < min_len {
            break;
        }
        forward.push(p);
        prev = p;
        walked = s;
    }
    if forward.is_empty() {
        return Lock::none();
    }
    let mut points = forward.clone();
    points.extend(forward.iter().rev().skip(1).copied());
    points.push(anchor);
    Lock { points, resume: 1 }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn locks(style: LockStyle, count: u8, length: f64) -> LockSettings {
        LockSettings {
            tie_in: true,
            tie_off: true,
            style,
            length,
            count,
            tie_off_style: None,
            tie_off_length: None,
            tie_off_count: None,
        }
    }

    #[test]
    fn back_and_forth_on_path() {
        let path = [Point::new(0.0, 0.0), Point::new(3.0, 0.0)];
        let l = lock_points(&path, &locks(LockStyle::BackAndForth, 3, 0.7), 0.3);
        assert_eq!(l.points, vec![Point::new(0.7, 0.0), Point::new(0.0, 0.0), Point::new(0.7, 0.0)]);
        assert_eq!(l.resume, 1, "continue to the first path point ahead of the lock");
        let l = lock_points(&path, &locks(LockStyle::BackAndForth, 2, 0.7), 0.3);
        assert_eq!(l.points.last(), Some(&Point::new(0.0, 0.0)));
        assert_eq!(l.resume, 1);
        assert!((point_along(&path, 1.5).x - 1.5).abs() < 1e-12);
    }

    #[test]
    fn lock_walks_around_short_first_segment() {
        let path = [Point::new(0.0, 0.0), Point::new(0.3, 0.0), Point::new(0.3, 2.0)];
        let l = lock_points(&path, &locks(LockStyle::BackAndForth, 3, 0.7), 0.3);
        assert!(l.points[0].dist(Point::new(0.3, 0.4)) < 1e-9, "{:?}", l.points[0]);
        // Ends at A: the sewing resumes at (0.3, 2), not back at (0.3, 0).
        assert_eq!(l.resume, 2);
    }

    #[test]
    fn overshoot_never_leaves_short_stitches() {
        // QA B8: first segment 0.6 mm, then the path turns; a 0.7 mm lock lands 0.1 mm past the
        // first point. The sewing must not go back to it.
        let path =
            [Point::new(10.0, -0.4), Point::new(10.0, 0.2), Point::new(7.0, 0.2), Point::new(7.0, 3.0)];
        let l = lock_points(&path, &locks(LockStyle::BackAndForth, 3, 0.7), 0.3);
        let last = *l.points.last().unwrap();
        assert_eq!(l.resume, 2);
        assert!(last.dist(path[l.resume]) >= 0.3);
        let mut prev = path[0];
        for p in &l.points {
            assert!(prev.dist(*p) >= 0.3, "lock stitch {prev:?} → {p:?} too short");
            prev = *p;
        }
        // A point just after the lock point is skipped instead of giving a 0.1 mm stitch.
        let path = [Point::new(0.0, 0.0), Point::new(0.8, 0.0), Point::new(3.0, 0.0)];
        let l = lock_points(&path, &locks(LockStyle::BackAndForth, 3, 0.7), 0.3);
        assert_eq!(l.resume, 2);
    }

    #[test]
    fn sharp_turns_move_the_lock_point() {
        // The path folds back on itself: 0.7 mm along it is only 0.1 mm from the anchor.
        let path = [Point::new(0.0, 0.0), Point::new(0.4, 0.0), Point::new(0.1, 0.0), Point::new(0.1, 3.0)];
        let l = lock_points(&path, &locks(LockStyle::BackAndForth, 3, 0.7), 0.3);
        assert!(l.points[0].dist(Point::new(0.0, 0.0)) >= 0.3, "{:?}", l.points);
        // Too short to hold locks at all.
        let tiny = [Point::new(0.0, 0.0), Point::new(0.2, 0.0)];
        assert!(lock_points(&tiny, &locks(LockStyle::BackAndForth, 3, 0.7), 0.3).points.is_empty());
    }

    #[test]
    fn triangle_turns_inside_or_falls_back() {
        let zig = [Point::new(0.0, 0.0), Point::new(0.0, 3.0), Point::new(0.4, 0.0)];
        let l = lock_points(&zig, &locks(LockStyle::Triangle, 3, 0.7), 0.3);
        assert_eq!(l.points.len(), 3);
        // Side vertex lies toward +x (where the path continues); ends at the anchor.
        assert!(l.points[1].x > 0.0);
        assert_eq!(l.points[2], Point::new(0.0, 0.0));
        assert_eq!(l.resume, 1);
        // Never ends at the side vertex.
        let l = lock_points(&zig, &locks(LockStyle::Triangle, 2, 0.7), 0.3);
        assert_eq!(l.points.last(), Some(&Point::new(0.0, 0.0)));
        let straight = [Point::new(0.0, 0.0), Point::new(5.0, 0.0)];
        let l = lock_points(&straight, &locks(LockStyle::Triangle, 3, 0.7), 0.3);
        assert!(l.points.iter().all(|p| p.y.abs() < 1e-12));
    }

    #[test]
    fn run_back_walks_the_path_and_returns() {
        let p = Point::new;
        // Two 1 mm steps forward along the path, back over the same holes to the anchor.
        let path = [p(0.0, 0.0), p(5.0, 0.0)];
        let l = lock_points(&path, &locks(LockStyle::RunBack, 2, 1.0), 0.3);
        assert_eq!(l.points, vec![p(1.0, 0.0), p(2.0, 0.0), p(1.0, 0.0), p(0.0, 0.0)]);
        assert_eq!(l.resume, 1);
        // A short first segment: shorter steps that stay on it (as the reference does).
        let path = [p(0.0, 0.0), p(1.0, 0.0), p(1.0, 5.0)];
        let l = lock_points(&path, &locks(LockStyle::RunBack, 2, 1.0), 0.3);
        assert_eq!(l.points, vec![p(0.5, 0.0), p(1.0, 0.0), p(0.5, 0.0), p(0.0, 0.0)]);
        // Too short for steps of 0.4 mm: full steps round the corner, along the path.
        let path = [p(0.0, 0.0), p(0.6, 0.0), p(0.6, 5.0)];
        let l = lock_points(&path, &locks(LockStyle::RunBack, 2, 1.0), 0.3);
        assert!(l.points[0].dist(p(0.6, 0.4)) < 1e-9, "{:?}", l.points);
        assert!(l.points[1].dist(p(0.6, 1.4)) < 1e-9, "{:?}", l.points);
        assert_eq!(l.points.len(), 4);
        assert_eq!(l.points[3], p(0.0, 0.0));
        // A path that folds back: every step stays at least the minimum stitch long.
        let fold = [p(0.0, 0.0), p(0.5, 0.0), p(0.0, 0.05), p(0.0, 4.0)];
        let l = lock_points(&fold, &locks(LockStyle::RunBack, 2, 1.0), 0.3);
        assert_eq!(l.points.len(), 4, "{:?}", l.points);
        let mut prev = p(0.0, 0.0);
        for q in &l.points {
            assert!(prev.dist(*q) >= 0.3 - 1e-9, "{prev:?} → {q:?}");
            prev = *q;
        }
        // Too short for even one step; one step only.
        assert!(
            lock_points(&[p(0.0, 0.0), p(0.2, 0.0)], &locks(LockStyle::RunBack, 2, 1.0), 0.3)
                .points
                .is_empty()
        );
        let l = lock_points(&[p(0.0, 0.0), p(1.5, 0.0)], &locks(LockStyle::RunBack, 2, 1.0), 0.3);
        assert_eq!(l.points.len(), 4, "1.5 mm holds two 0.75 mm steps: {:?}", l.points);
        let l = lock_points(&[p(0.0, 0.0), p(0.7, 0.0)], &locks(LockStyle::RunBack, 2, 1.0), 0.3);
        assert_eq!(l.points, vec![p(0.7, 0.0), p(0.0, 0.0)], "one step");
    }

    #[test]
    fn disabled_or_degenerate() {
        let path = [Point::new(0.0, 0.0), Point::new(3.0, 0.0)];
        assert!(lock_points(&path, &locks(LockStyle::None, 3, 0.7), 0.3).points.is_empty());
        assert!(lock_points(&path, &locks(LockStyle::BackAndForth, 0, 0.7), 0.3).points.is_empty());
        let tiny = [Point::ZERO, Point::new(0.01, 0.0)];
        assert!(lock_points(&tiny, &locks(LockStyle::BackAndForth, 3, 0.7), 0.3).points.is_empty());
        let l = lock_points(&path, &locks(LockStyle::BackAndForth, 3, f64::NAN), f64::NAN);
        assert!(l.points.iter().all(|p| p.is_finite()));
        // Lock length below the machine minimum is raised to it.
        let l = lock_points(&path, &locks(LockStyle::BackAndForth, 3, 0.1), 0.3);
        assert!((l.points[0].x - 0.3).abs() < 1e-9);
    }
}
