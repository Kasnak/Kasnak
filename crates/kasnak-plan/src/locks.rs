//! Lock stitches (tie-in / tie-off), PLAN.md §6.8.
//!
//! Lock stitches are placed **on the object's own stitch path**: starting at the anchor (the
//! entry for a tie-in, the exit for a tie-off) they go back and forth along the path for
//! `length` mm. Walking along the path (instead of along one segment) keeps them inside the
//! object even when the first segment is shorter than the lock length.

use kasnak_core::{LockSettings, LockStyle, Point};

/// Paths shorter than this (mm) cannot hold lock stitches.
const MIN_LOCK_PATH: f64 = 0.05;

/// Point at arc length `dist` along `path` (clamped to the end).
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

fn path_length(path: &[Point], limit: f64) -> f64 {
    let mut len = 0.0;
    for w in path.windows(2) {
        len += w[0].dist(w[1]);
        if len >= limit {
            break;
        }
    }
    len
}

/// Lock stitch positions for a path starting at the anchor `path[0]` (the needle is already
/// at the anchor). Returns an empty list when locks are disabled or the path is too short.
///
/// - `BackAndForth`: `count` stitches alternating between the point at `length` along the path
///   and the anchor.
/// - `Triangle`: cycles anchor → A (at `length` along the path) → C → anchor, where C lies
///   half a lock length to the side the path turns to (the object's interior). On a straight
///   path there is no interior side, so it falls back to back-and-forth (never outside the
///   object).
pub(crate) fn lock_points(path: &[Point], locks: &LockSettings) -> Vec<Point> {
    if locks.style == LockStyle::None || locks.count == 0 || path.len() < 2 {
        return Vec::new();
    }
    let length = if locks.length.is_finite() { locks.length.clamp(0.1, 5.0) } else { 0.7 };
    let total = path_length(path, length);
    if total < MIN_LOCK_PATH {
        return Vec::new();
    }
    let l = length.min(total);
    let anchor = path[0];
    let a = point_along(path, l);
    let count = locks.count as usize;
    let back_and_forth = || (0..count).map(|i| if i % 2 == 0 { a } else { anchor }).collect::<Vec<_>>();
    match locks.style {
        LockStyle::None => Vec::new(),
        LockStyle::BackAndForth => back_and_forth(),
        LockStyle::Triangle => {
            let d = (a - anchor).normalized();
            if d == Point::ZERO {
                return back_and_forth();
            }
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
            if side == 0.0 {
                return back_and_forth();
            }
            let c = anchor + d * (0.5 * l) + d.perp() * (side * 0.5 * l);
            let cycle = [a, c, anchor];
            (0..count).map(|i| cycle[i % 3]).collect()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn locks(style: LockStyle, count: u8, length: f64) -> LockSettings {
        LockSettings { tie_in: true, tie_off: true, style, length, count }
    }

    #[test]
    fn back_and_forth_on_path() {
        let path = [Point::new(0.0, 0.0), Point::new(3.0, 0.0)];
        let pts = lock_points(&path, &locks(LockStyle::BackAndForth, 3, 0.7));
        assert_eq!(pts.len(), 3);
        assert!(pts[0].dist(Point::new(0.7, 0.0)) < 1e-9);
        assert!(pts[1].dist(Point::new(0.0, 0.0)) < 1e-9);
        assert!(pts[2].dist(Point::new(0.7, 0.0)) < 1e-9);
    }

    #[test]
    fn lock_walks_around_short_first_segment() {
        let path = [Point::new(0.0, 0.0), Point::new(0.3, 0.0), Point::new(0.3, 2.0)];
        let pts = lock_points(&path, &locks(LockStyle::BackAndForth, 2, 0.7));
        assert!(pts[0].dist(Point::new(0.3, 0.4)) < 1e-9, "{:?}", pts[0]);
    }

    #[test]
    fn triangle_turns_inside_or_falls_back() {
        let zig = [Point::new(0.0, 0.0), Point::new(0.0, 3.0), Point::new(0.4, 0.0)];
        let pts = lock_points(&zig, &locks(LockStyle::Triangle, 3, 0.7));
        assert_eq!(pts.len(), 3);
        // Side vertex lies toward +x (where the path continues).
        assert!(pts[1].x > 0.0);
        let straight = [Point::new(0.0, 0.0), Point::new(5.0, 0.0)];
        let pts = lock_points(&straight, &locks(LockStyle::Triangle, 3, 0.7));
        assert!(pts.iter().all(|p| p.y.abs() < 1e-12));
    }

    #[test]
    fn disabled_or_degenerate() {
        let path = [Point::new(0.0, 0.0), Point::new(3.0, 0.0)];
        assert!(lock_points(&path, &locks(LockStyle::None, 3, 0.7)).is_empty());
        assert!(lock_points(&path, &locks(LockStyle::BackAndForth, 0, 0.7)).is_empty());
        assert!(
            lock_points(&[Point::ZERO, Point::new(0.01, 0.0)], &locks(LockStyle::BackAndForth, 3, 0.7))
                .is_empty()
        );
        let pts = lock_points(&path, &locks(LockStyle::BackAndForth, 3, f64::NAN));
        assert!(pts.iter().all(|p| p.is_finite()));
    }
}
