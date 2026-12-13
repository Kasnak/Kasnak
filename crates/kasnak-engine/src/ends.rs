//! Entry and exit points of auto-digitized objects (defaults v6): two objects of one thread
//! sewn one after the other meet where they come closest, so the planner joins them with a
//! direct stitch or a short hidden run instead of a long connection that shows or costs a cut.

use crate::outline::object_area;
use kasnak_core::{Object, Point, Shape, StitchKind};

/// Designs from this `defaults_version` on get the pinned ends.
pub(crate) const VERSION: u32 = 6;

/// Pin `entry` / `exit` where unset on fills and satins: an object's entry is its outline point
/// closest to the object sewn before it in the same thread, its exit the point closest to the
/// one sewn after it. Runs are left free (the planner turns them round), as are other kinds.
pub(crate) fn pin_ends(objects: &mut [Object]) {
    let rings: Vec<Vec<Vec<Point>>> = objects
        .iter()
        .map(|o| {
            let mut budget = 0;
            let polys = object_area(o, 0, &mut budget, None).unwrap_or_default();
            polys.iter().flat_map(|p| p.rings().map(<[Point]>::to_vec)).collect()
        })
        .collect();
    let pinnable = |o: &Object| {
        matches!(o.stitch, StitchKind::Fill(_) | StitchKind::Satin(_)) && !matches!(o.shape, Shape::Text(_))
    };
    for k in 1..objects.len() {
        if objects[k].thread != objects[k - 1].thread {
            continue;
        }
        let Some((a, b)) = closest(&rings[k - 1], &rings[k]) else { continue };
        if pinnable(&objects[k - 1]) && objects[k - 1].exit.is_none() {
            objects[k - 1].exit = Some(a);
        }
        if pinnable(&objects[k]) && objects[k].entry.is_none() {
            objects[k].entry = Some(b);
        }
    }
}

/// Closest point of segment `a b` to `p`.
fn project(p: Point, a: Point, b: Point) -> Point {
    let d = b - a;
    let l2 = d.dot(d);
    let t = if l2 > 0.0 { ((p - a).dot(d) / l2).clamp(0.0, 1.0) } else { 0.0 };
    a + d * t
}

/// The closest pair of points (one on rings `a`, one on rings `b`).
// shortcut: brute force over vertices and segments; fine for traced regions (hundreds of
// nodes), use a segment grid if objects with many thousands of nodes make it slow.
fn closest(a: &[Vec<Point>], b: &[Vec<Point>]) -> Option<(Point, Point)> {
    let mut best: Option<(f64, Point, Point)> = None;
    let mut look = |from: &[Vec<Point>], to: &[Vec<Point>], swap: bool| {
        for p in from.iter().flatten() {
            for ring in to {
                for i in 0..ring.len() {
                    let q = project(*p, ring[i], ring[(i + 1) % ring.len()]);
                    let d = p.dist(q);
                    if best.is_none_or(|b| d < b.0) {
                        best = Some(if swap { (d, q, *p) } else { (d, *p, q) });
                    }
                }
            }
        }
    };
    look(a, b, false);
    look(b, a, true);
    best.filter(|b| b.0.is_finite()).map(|b| (b.1, b.2))
}

#[cfg(test)]
mod tests {
    use super::*;
    use kasnak_core::{FillParams, Path};

    fn square(x: f64, thread: usize) -> Object {
        let shape = Shape::Path { path: Path::rect(x, 0.0, 4.0, 4.0) };
        Object::new(shape, StitchKind::Fill(FillParams::default()), thread)
    }

    #[test]
    fn neighbours_of_one_thread_meet_where_they_come_closest() {
        // Three squares in a row; the middle one is another thread.
        let mut objects = vec![square(0.0, 0), square(5.0, 0), square(10.0, 1)];
        objects[1].entry = Some(Point::new(9.0, 4.0)); // pinned by the user: kept
        pin_ends(&mut objects);
        let exit = objects[0].exit.expect("exit towards the next square");
        assert!((exit.x - 4.0).abs() < 1e-9, "{exit:?}");
        assert_eq!(objects[1].entry, Some(Point::new(9.0, 4.0)));
        assert_eq!(objects[0].entry, None, "nothing before it");
        assert_eq!(objects[1].exit, None, "the next object is another thread");
        assert_eq!(objects[2].entry, None);
    }
}
