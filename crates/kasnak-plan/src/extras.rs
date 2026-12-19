//! Runs the planner sews besides the design's objects (D-58): the basting run (HO-10) and the
//! registration marks of multi-hoop designs (HO-09, HO-11).
//!
//! - **Basting** is a rounded rectangle `margin` mm outside the needle-drop bounds (corner radius
//!   = the margin, at most [`BASTING_MAX_RADIUS`]), sewn with stitches of about
//!   [`BASTING_STITCH`] mm (shorter on the corner arcs). It never leaves the hoop: a side that
//!   would is pulled in (the margin shrinks on that side; ellipses shrink it uniformly).
//! - **Registration marks** are small crosshairs ([`crosshair`]): a horizontal and a vertical
//!   arm of [`MARK_ARM`] mm each side of the centre, sewn as one run (arms doubled back over
//!   their own needle holes).

use crate::field::Field;
use kasnak_core::fmath::KMath as _;
use kasnak_core::{Basting, Point, Rect};

/// Basting stitch length (mm).
pub const BASTING_STITCH: f64 = 4.0;
/// Largest corner radius of the basting rectangle (mm).
pub const BASTING_MAX_RADIUS: f64 = 10.0;
/// Distance the basting keeps from the hoop's sewing-field edge (mm).
pub const BASTING_FIELD_CLEARANCE: f64 = 1.0;
/// Arm length of a registration crosshair from its centre (mm).
pub const MARK_ARM: f64 = 3.0;
/// Stitch length of registration marks (mm).
pub const MARK_STITCH: f64 = 1.5;

/// A basting run to sew and when (see [`PlanExtras::basting`]).
#[derive(Debug, Clone, PartialEq)]
pub struct BastingRun {
    /// `First` (own colour block in the first block's thread, then a colour change) or
    /// `BeforeFirstStop` (in the first block's thread, then a stop). `Off` sews nothing.
    pub when: Basting,
    /// Needle points of the closed loop (first point not repeated).
    pub ring: Vec<Point>,
}

/// Extra runs for [`crate::plan_with_extras`] (multi-hoop export, D-58).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PlanExtras {
    /// Runs sewn before everything else, in the thread of the first colour block (registration
    /// marks of a later hooping, sewn over the marks the previous hooping left).
    pub lead: Vec<Vec<Point>>,
    /// Runs sewn after everything else, in the thread of the last colour block (marks for the
    /// next hooping).
    pub tail: Vec<Vec<Point>>,
    /// Basting run, sewn after `lead` and before the objects. `None` = no basting (the
    /// design's own `settings.basting` is ignored when extras are given).
    pub basting: Option<BastingRun>,
}

impl PlanExtras {
    pub fn is_empty(&self) -> bool {
        self.lead.is_empty() && self.tail.is_empty() && self.basting.is_none()
    }
}

/// Points along `a → b` (start excluded, end included) with stitches of at most `max`.
fn split_segment(a: Point, b: Point, max: f64, out: &mut Vec<Point>) {
    let n = (a.dist(b) / max).ceil().max(1.0) as usize;
    for k in 1..=n {
        out.push(a.lerp(b, k as f64 / n as f64));
    }
}

/// Rounded rectangle `[x0, x1] × [y0, y1]` with corner radius `r` as needle points (stitches of
/// at most `stitch`, corner arcs with chords of at most 2 mm). Starts at the top-left end of
/// the top edge, clockwise on screen; the first point is not repeated.
fn rounded_rect(x0: f64, y0: f64, x1: f64, y1: f64, r: f64, stitch: f64) -> Vec<Point> {
    let r = r.max(0.0).min((x1 - x0) / 2.0).min((y1 - y0) / 2.0);
    // Corner centres and the start angle of each quarter arc (clockwise on screen, Y down).
    let corners = [
        (Point::new(x1 - r, y0 + r), -std::f64::consts::FRAC_PI_2), // top-right
        (Point::new(x1 - r, y1 - r), 0.0),                          // bottom-right
        (Point::new(x0 + r, y1 - r), std::f64::consts::FRAC_PI_2),  // bottom-left
        (Point::new(x0 + r, y0 + r), std::f64::consts::PI),         // top-left
    ];
    let start = Point::new(x0 + r, y0);
    let mut pts = vec![start];
    for (c, a0) in corners {
        let arc_start = Point::new(c.x + r * a0.k_cos(), c.y + r * a0.k_sin());
        split_segment(*pts.last().unwrap_or(&start), arc_start, stitch, &mut pts);
        if r > 1e-6 {
            let len = r * std::f64::consts::FRAC_PI_2;
            let n = (len / 2.0).ceil().max(2.0) as usize;
            for k in 1..=n {
                let a = a0 + std::f64::consts::FRAC_PI_2 * k as f64 / n as f64;
                pts.push(Point::new(c.x + r * a.k_cos(), c.y + r * a.k_sin()));
            }
        }
    }
    // Close back towards the start (the start itself is not repeated).
    let last = *pts.last().unwrap_or(&start);
    let mut tail = Vec::new();
    split_segment(last, start, stitch, &mut tail);
    tail.pop();
    pts.extend(tail);
    pts.dedup_by(|a, b| a.dist(*b) < 0.05);
    if pts.len() > 1 && pts[0].dist(pts[pts.len() - 1]) < 0.05 {
        pts.pop();
    }
    pts
}

/// The basting loop around `bounds` (needle-drop bounds, in the frame where the rectangle is
/// axis aligned), `margin` mm outside, with stitches of at most `stitch` mm. When `field` is
/// given (same frame), the loop stays [`BASTING_FIELD_CLEARANCE`] inside it: rectangular fields
/// shrink the margin side by side, elliptic ones uniformly. Empty when `bounds` is empty.
pub fn basting_ring(bounds: Rect, margin: f64, stitch: f64, field: Option<&Field>) -> Vec<Point> {
    if bounds.is_empty() || !bounds.min.is_finite() || !bounds.max.is_finite() {
        return Vec::new();
    }
    let m = if margin.is_finite() { margin.clamp(0.0, 100.0) } else { 5.0 };
    let stitch = if stitch.is_finite() && stitch > 0.3 { stitch } else { BASTING_STITCH };
    let build = |l: f64, t: f64, r: f64, b: f64| {
        let radius = l.min(t).min(r).min(b).min(BASTING_MAX_RADIUS);
        rounded_rect(bounds.min.x - l, bounds.min.y - t, bounds.max.x + r, bounds.max.y + b, radius, stitch)
    };
    let Some(f) = field else { return build(m, m, m, m) };
    let inner = f.inset(BASTING_FIELD_CLEARANCE);
    if !inner.oval {
        // Room on each side between the design and the field (in the field's frame).
        let lo = inner.design(Point::new(-inner.half_w, -inner.half_h));
        let hi = inner.design(Point::new(inner.half_w, inner.half_h));
        let (fx0, fx1) = (lo.x.min(hi.x), lo.x.max(hi.x));
        let (fy0, fy1) = (lo.y.min(hi.y), lo.y.max(hi.y));
        let side = |room: f64| m.min(room.max(0.0));
        return build(
            side(bounds.min.x - fx0),
            side(bounds.min.y - fy0),
            side(fx1 - bounds.max.x),
            side(fy1 - bounds.max.y),
        );
    }
    let fits = |ring: &[Point]| ring.iter().all(|p| inner.contains(*p));
    let full = build(m, m, m, m);
    if fits(&full) {
        return full;
    }
    // Largest uniform margin that fits (bisection); a design wider than the field keeps 0.
    let (mut lo, mut hi) = (0.0, m);
    for _ in 0..20 {
        let mid = 0.5 * (lo + hi);
        if fits(&build(mid, mid, mid, mid)) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    build(lo, lo, lo, lo)
}

/// A registration crosshair at `at` as one run: left end → right end, back to the centre,
/// top end → bottom end (arms of [`MARK_ARM`] mm, stitches of [`MARK_STITCH`] mm).
pub fn crosshair(at: Point) -> Vec<Point> {
    let a = MARK_ARM;
    let s = MARK_STITCH;
    let p = |dx: f64, dy: f64| Point::new(at.x + dx, at.y + dy);
    let mut pts = vec![p(-a, 0.0)];
    split_segment(p(-a, 0.0), p(a, 0.0), s, &mut pts);
    split_segment(p(a, 0.0), p(0.0, 0.0), s, &mut pts);
    split_segment(p(0.0, 0.0), p(0.0, -a), s, &mut pts);
    split_segment(p(0.0, -a), p(0.0, a), s, &mut pts);
    pts
}

#[cfg(test)]
mod tests {
    use super::*;
    use kasnak_core::{Hoop, HoopShape};

    fn ring_ok(ring: &[Point], max: f64) {
        assert!(ring.len() >= 8);
        for k in 0..ring.len() {
            let d = ring[k].dist(ring[(k + 1) % ring.len()]);
            assert!(d <= max + 1e-6 && d > 0.04, "stitch {d}");
        }
    }

    #[test]
    fn basting_ring_is_a_rounded_rectangle_outside_the_bounds() {
        let b = Rect::new(Point::new(-20.0, -10.0), Point::new(20.0, 10.0));
        let ring = basting_ring(b, 5.0, 4.0, None);
        ring_ok(&ring, 4.0);
        let rb = Rect::from_points(ring.iter().copied());
        assert!((rb.min.x + 25.0).abs() < 1e-6 && (rb.max.y - 15.0).abs() < 1e-6, "{rb:?}");
        // Every point keeps the margin from the bounds (up to the corner arcs' chords).
        for p in &ring {
            let dx = (b.min.x - p.x).max(p.x - b.max.x).max(0.0);
            let dy = (b.min.y - p.y).max(p.y - b.max.y).max(0.0);
            assert!(dx.k_hypot(dy) >= 4.8, "{p:?}");
        }
        assert!(basting_ring(Rect::EMPTY, 5.0, 4.0, None).is_empty());
    }

    #[test]
    fn basting_ring_stays_in_the_hoop() {
        let hoop = Hoop::new("h", "h", 100.0, 100.0);
        let f = Field::new(&hoop, Point::ZERO, 0.0).unwrap();
        let b = Rect::new(Point::new(-46.0, -20.0), Point::new(30.0, 20.0));
        let ring = basting_ring(b, 5.0, 4.0, Some(&f));
        let inner = f.inset(BASTING_FIELD_CLEARANCE - 1e-6);
        assert!(ring.iter().all(|p| inner.contains(*p)));
        let rb = Rect::from_points(ring.iter().copied());
        assert!((rb.max.x - 35.0).abs() < 1e-6, "full margin where there is room");
        let mut oval = hoop.clone();
        oval.shape = HoopShape::Oval;
        let f = Field::new(&oval, Point::ZERO, 0.0).unwrap();
        let ring =
            basting_ring(Rect::new(Point::new(-30.0, -30.0), Point::new(30.0, 30.0)), 5.0, 4.0, Some(&f));
        let inner = f.inset(BASTING_FIELD_CLEARANCE - 1e-6);
        assert!(ring.iter().all(|p| inner.contains(*p)));
    }

    #[test]
    fn crosshair_shape() {
        let c = crosshair(Point::new(10.0, 10.0));
        let b = Rect::from_points(c.iter().copied());
        assert!((b.width() - 6.0).abs() < 1e-9 && (b.height() - 6.0).abs() < 1e-9);
        assert!(c.windows(2).all(|w| w[0].dist(w[1]) <= MARK_STITCH + 1e-9));
    }
}
