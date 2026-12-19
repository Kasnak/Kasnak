//! Hoop sewing fields placed on a design (multi-hooping D-58, basting HO-10).
//!
//! A [`Field`] is the sewing field of a hoop (rectangle or ellipse, `HoopShape`) placed on the
//! design with its centre and a clockwise rotation, in design millimetres. It answers the
//! questions the multi-hoop split and the basting run need: is a needle drop inside, where does
//! a stitch segment enter and leave the field, and what are a point's coordinates in the hoop's
//! own frame (machine files of a hooping are written relative to the hoop centre).

use kasnak_core::fmath::KMath as _;
use kasnak_core::{Hoop, HoopShape, Point, Rect};

/// A hoop sewing field placed on the design.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Field {
    /// Hoop centre (design mm).
    pub center: Point,
    /// Rotation in radians, positive = clockwise on screen (the `Affine::rotate` convention).
    pub rotation: f64,
    /// Half of the usable width / height (mm).
    pub half_w: f64,
    pub half_h: f64,
    /// Elliptic field inscribed in `2·half_w × 2·half_h`.
    pub oval: bool,
    cos: f64,
    sin: f64,
}

impl Field {
    /// The sewing field of `hoop` centred at `center` and rotated clockwise by `rotation_deg`.
    /// `None` when the hoop size or the placement is not usable (non-finite, ≤ 0).
    pub fn new(hoop: &Hoop, center: Point, rotation_deg: f64) -> Option<Field> {
        let ok = |v: f64| v.is_finite() && v > 0.0;
        if !ok(hoop.width) || !ok(hoop.height) || !center.is_finite() {
            return None;
        }
        let rot = if rotation_deg.is_finite() { rotation_deg.to_radians() } else { 0.0 };
        Some(Field::from_parts(
            center,
            rot,
            hoop.width / 2.0,
            hoop.height / 2.0,
            hoop.shape == HoopShape::Oval,
        ))
    }

    fn from_parts(center: Point, rotation: f64, half_w: f64, half_h: f64, oval: bool) -> Field {
        let (sin, cos) = rotation.k_sin_cos();
        Field { center, rotation, half_w, half_h, oval, cos, sin }
    }

    /// The field shrunk by `d` mm on every side (never below zero size). An ellipse is scaled
    /// so that every point of the new boundary is at least `d` from the old one.
    pub fn inset(&self, d: f64) -> Field {
        let d = if d.is_finite() { d.max(0.0) } else { 0.0 };
        let (w, h) = if self.oval {
            let m = self.half_w.min(self.half_h);
            let s = if m > 0.0 { (1.0 - d / m).max(0.0) } else { 0.0 };
            (self.half_w * s, self.half_h * s)
        } else {
            ((self.half_w - d).max(0.0), (self.half_h - d).max(0.0))
        };
        Field::from_parts(self.center, self.rotation, w, h, self.oval)
    }

    /// The same field in its own frame (centre at the origin, no rotation).
    pub fn at_origin(&self) -> Field {
        Field::from_parts(Point::ZERO, 0.0, self.half_w, self.half_h, self.oval)
    }

    /// Design coordinates → hoop frame (origin at the hoop centre, axes of the hoop).
    pub fn local(&self, p: Point) -> Point {
        let d = Point::new(p.x - self.center.x, p.y - self.center.y);
        Point::new(self.cos * d.x + self.sin * d.y, -self.sin * d.x + self.cos * d.y)
    }

    /// Hoop frame → design coordinates.
    pub fn design(&self, q: Point) -> Point {
        Point::new(
            self.center.x + self.cos * q.x - self.sin * q.y,
            self.center.y + self.sin * q.x + self.cos * q.y,
        )
    }

    /// Is `p` (design mm) inside the field (boundary included)?
    pub fn contains(&self, p: Point) -> bool {
        if !p.is_finite() {
            return false;
        }
        self.contains_local(self.local(p))
    }

    fn contains_local(&self, q: Point) -> bool {
        if self.oval {
            if self.half_w <= 0.0 || self.half_h <= 0.0 {
                return false;
            }
            let (u, v) = (q.x / self.half_w, q.y / self.half_h);
            u * u + v * v <= 1.0 + 1e-12
        } else {
            q.x.abs() <= self.half_w + 1e-9 && q.y.abs() <= self.half_h + 1e-9
        }
    }

    /// The part of segment `a → b` inside the field as a parameter interval `(t0, t1)`
    /// (`0 ≤ t0 ≤ t1 ≤ 1`), or `None` when the segment misses the field. Fields are convex, so
    /// there is at most one interval.
    pub fn clip_segment(&self, a: Point, b: Point) -> Option<(f64, f64)> {
        let (p, q) = (self.local(a), self.local(b));
        let d = Point::new(q.x - p.x, q.y - p.y);
        if self.oval {
            if self.half_w <= 0.0 || self.half_h <= 0.0 {
                return None;
            }
            let (px, py) = (p.x / self.half_w, p.y / self.half_h);
            let (dx, dy) = (d.x / self.half_w, d.y / self.half_h);
            let qa = dx * dx + dy * dy;
            let qb = 2.0 * (px * dx + py * dy);
            let qc = px * px + py * py - 1.0;
            if qa < 1e-18 {
                return (qc <= 1e-12).then_some((0.0, 1.0));
            }
            let disc = qb * qb - 4.0 * qa * qc;
            if disc < 0.0 {
                return None;
            }
            let s = disc.sqrt();
            let t0 = ((-qb - s) / (2.0 * qa)).max(0.0);
            let t1 = ((-qb + s) / (2.0 * qa)).min(1.0);
            (t0 <= t1).then_some((t0, t1))
        } else {
            // Liang–Barsky.
            let mut t0: f64 = 0.0;
            let mut t1: f64 = 1.0;
            for (pp, qq) in [
                (-d.x, p.x + self.half_w),
                (d.x, self.half_w - p.x),
                (-d.y, p.y + self.half_h),
                (d.y, self.half_h - p.y),
            ] {
                if pp.abs() < 1e-18 {
                    if qq < -1e-9 {
                        return None;
                    }
                } else {
                    let r = qq / pp;
                    if pp < 0.0 {
                        t0 = t0.max(r);
                    } else {
                        t1 = t1.min(r);
                    }
                }
            }
            (t0 <= t1).then_some((t0.clamp(0.0, 1.0), t1.clamp(0.0, 1.0)))
        }
    }

    /// Outline of the field in design coordinates (an ellipse as an inscribed polygon of
    /// `segments` sides, so it never leaves the field).
    pub fn outline(&self, segments: usize) -> Vec<Point> {
        let local: Vec<Point> = if self.oval {
            let n = segments.max(8);
            (0..n)
                .map(|k| {
                    let a = std::f64::consts::TAU * k as f64 / n as f64;
                    Point::new(self.half_w * a.k_cos(), self.half_h * a.k_sin())
                })
                .collect()
        } else {
            vec![
                Point::new(-self.half_w, -self.half_h),
                Point::new(self.half_w, -self.half_h),
                Point::new(self.half_w, self.half_h),
                Point::new(-self.half_w, self.half_h),
            ]
        };
        local.into_iter().map(|q| self.design(q)).collect()
    }

    /// Bounds of the field in design coordinates.
    pub fn bounds(&self) -> Rect {
        Rect::from_points(self.outline(64))
    }

    /// Area of the field (mm²).
    pub fn area(&self) -> f64 {
        if self.oval {
            std::f64::consts::PI * self.half_w * self.half_h
        } else {
            4.0 * self.half_w * self.half_h
        }
    }
}

/// The hoop a design is sewn in, as the planner sees it: the design's user hoop when
/// `settings.hoop` is its id (and its size is usable), else the machine hoop with that id, else
/// the machine's first hoop (the engine's rule for validation). `None` for machines without
/// hoops.
pub(crate) fn design_hoop(
    design: &kasnak_core::Design,
    machine: &kasnak_core::MachineProfile,
) -> Option<Hoop> {
    let s = &design.settings;
    let usable = |h: &Hoop| h.width.is_finite() && h.width > 0.0 && h.height.is_finite() && h.height > 0.0;
    let selected = s.hoop.as_ref();
    let found = match s.custom_hoop.as_ref().filter(|c| Some(&c.id) == selected) {
        Some(c) => Some(c).filter(|c| usable(c)),
        None => selected.and_then(|id| machine.hoops.iter().find(|h| &h.id == id)),
    };
    found.or_else(|| machine.hoops.first()).filter(|h| usable(h)).cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hoop(w: f64, h: f64, oval: bool) -> Hoop {
        let mut x = Hoop::new("h", "h", w, h);
        if oval {
            x.shape = HoopShape::Oval;
        }
        x
    }

    #[test]
    fn rotated_rect_field() {
        let f = Field::new(&hoop(100.0, 40.0, false), Point::new(10.0, 5.0), 90.0).unwrap();
        // Rotated by 90°: the long side is vertical.
        assert!(f.contains(Point::new(10.0, 5.0 + 49.0)));
        assert!(!f.contains(Point::new(10.0 + 49.0, 5.0)));
        let q = Point::new(3.0, -7.0);
        let back = f.local(f.design(q));
        assert!(back.dist(q) < 1e-9);
        // Clip a horizontal segment through the centre: |x - 10| ≤ 20.
        let (t0, t1) = f.clip_segment(Point::new(-90.0, 5.0), Point::new(110.0, 5.0)).unwrap();
        assert!((t0 - 0.4).abs() < 1e-9 && (t1 - 0.6).abs() < 1e-9, "{t0} {t1}");
        assert!(f.clip_segment(Point::new(40.0, -100.0), Point::new(40.0, 100.0)).is_none());
    }

    #[test]
    fn oval_field_clip_and_inset() {
        let f = Field::new(&hoop(100.0, 60.0, true), Point::ZERO, 0.0).unwrap();
        assert!(f.contains(Point::new(49.9, 0.0)));
        assert!(!f.contains(Point::new(45.0, 25.0)));
        let (t0, t1) = f.clip_segment(Point::new(-100.0, 0.0), Point::new(100.0, 0.0)).unwrap();
        assert!((t0 - 0.25).abs() < 1e-9 && (t1 - 0.75).abs() < 1e-9);
        let g = f.inset(2.0);
        for p in g.outline(256) {
            // Every point of the inset outline is at least 2 mm inside.
            let mut min = f64::INFINITY;
            for q in f.outline(4096) {
                min = min.min(p.dist(q));
            }
            assert!(min >= 2.0 - 0.01, "{min}");
        }
        assert!(Field::new(&hoop(0.0, 10.0, false), Point::ZERO, 0.0).is_none());
    }
}
