//! Motif and pattern library (D-60): the built-in motifs and fill patterns (original Kasnak
//! artwork, drawn here in code), user motifs made from run objects, and the lookup used by the
//! motif generators and patterned fills.
//!
//! ## Conventions
//! - **Motifs** (`MotifKind::Motif`) are line drawings in a unit box: `x` 0..1 is one motif
//!   length along the line, `y` runs across it (Y down: negative `y` = left of the sewing
//!   direction, "above" a line drawn left to right). Built-in run motifs are one continuous
//!   sewing line from `(0, 0)` to `(1, 0)` (on the base line), so motifs chain without jumps;
//!   their height stays within `|y| ≤ 0.7`.
//! - **Patterns** (`MotifKind::Pattern`) are lines in one square tile (`x`, `y` in 0..1) that
//!   repeat seamlessly; a patterned fill aligns its needle points along these lines (FS-07).
//!
//! Every drawing below was designed for Kasnak (coordinates chosen by hand, no clip-art or
//! product library was used).

use crate::common::num;
use kasnak_core::fmath::KMath as _;
use kasnak_core::{Error, Motif, MotifKind, Object, Path, PathNode, Point, Result, Shape, SubPath};

/// Description of a motif for pickers and previews; the JSON shape of the TypeScript
/// `MotifInfo` (`id`, `name`, `kind`, `path`), identical to [`Motif`].
pub type MotifInfo = Motif;

/// Prefix of built-in motif ids.
pub const BUILTIN_PREFIX: &str = "builtin:";

/// Largest number of flattened points accepted in one motif drawing.
const MAX_MOTIF_POINTS: usize = 20_000;

// ---------------------------------------------------------------------------------------
// Drawing helper
// ---------------------------------------------------------------------------------------

/// Small path builder in unit coordinates (angles in degrees, clockwise on screen).
struct Pen {
    subpaths: Vec<SubPath>,
    cur: Vec<PathNode>,
}

impl Pen {
    fn new() -> Pen {
        Pen { subpaths: Vec::new(), cur: Vec::new() }
    }

    fn flush(&mut self, closed: bool) {
        if !self.cur.is_empty() {
            self.subpaths.push(SubPath { nodes: std::mem::take(&mut self.cur), closed });
        }
    }

    /// Start a new subpath at `(x, y)`.
    fn m(&mut self, x: f64, y: f64) -> &mut Pen {
        self.flush(false);
        self.cur.push(PathNode::corner(Point::new(x, y)));
        self
    }

    fn l(&mut self, x: f64, y: f64) -> &mut Pen {
        self.cur.push(PathNode::corner(Point::new(x, y)));
        self
    }

    /// Line through several points.
    fn ls(&mut self, pts: &[(f64, f64)]) -> &mut Pen {
        for &(x, y) in pts {
            self.l(x, y);
        }
        self
    }

    /// Cubic Bezier to `(x, y)` with control points `(x1, y1)`, `(x2, y2)`.
    fn c(&mut self, x1: f64, y1: f64, x2: f64, y2: f64, x: f64, y: f64) -> &mut Pen {
        if let Some(last) = self.cur.last_mut() {
            last.h_out = Some(Point::new(x1, y1));
        }
        self.cur.push(PathNode {
            p: Point::new(x, y),
            h_in: Some(Point::new(x2, y2)),
            h_out: None,
            kind: Default::default(),
        });
        self
    }

    /// Circular arc around `(cx, cy)` from angle `a0` to `a1` (degrees, either direction);
    /// starts with a line to the arc's first point when the pen is elsewhere.
    fn arc(&mut self, cx: f64, cy: f64, r: f64, a0: f64, a1: f64) -> &mut Pen {
        let at = |a: f64| {
            let a = a.to_radians();
            Point::new(cx + r * a.k_cos(), cy + r * a.k_sin())
        };
        let start = at(a0);
        if self.cur.last().is_none_or(|n| n.p.dist(start) > 1e-9) {
            self.cur.push(PathNode::corner(start));
        }
        let pieces = ((a1 - a0).abs() / 90.0).ceil().max(1.0) as usize;
        let step = (a1 - a0) / pieces as f64;
        for i in 0..pieces {
            let (b0, b1) = (a0 + step * i as f64, a0 + step * (i + 1) as f64);
            let k = 4.0 / 3.0 * (step.to_radians() / 4.0).k_tan() * r;
            let tan = |a: f64| {
                let a = a.to_radians();
                Point::new(-a.k_sin(), a.k_cos())
            };
            let (p0, p3) = (at(b0), at(b1));
            let c1 = p0 + tan(b0) * k;
            let c2 = p3 - tan(b1) * k;
            self.c(c1.x, c1.y, c2.x, c2.y, p3.x, p3.y);
        }
        self
    }

    fn close(&mut self) -> &mut Pen {
        self.flush(true);
        self
    }

    fn path(&mut self) -> Path {
        self.flush(false);
        Path { subpaths: std::mem::take(&mut self.subpaths) }
    }
}

fn polar(c: (f64, f64), r: f64, deg: f64) -> (f64, f64) {
    let a = deg.to_radians();
    (c.0 + r * a.k_cos(), c.1 + r * a.k_sin())
}

/// Petal-like loop from the ring point at `b0` to the ring point at `b1` around `c` (ring
/// radius `rc`), bulging towards direction `a` with control points at radius `reach`, `±spread`
/// degrees off `a`.
fn petal(pen: &mut Pen, c: (f64, f64), rc: f64, b1: f64, a: f64, reach: f64, spread: f64) {
    let c1 = polar(c, reach, a - spread);
    let c2 = polar(c, reach, a + spread);
    let p3 = polar(c, rc, b1);
    pen.c(c1.0, c1.1, c2.0, c2.1, p3.0, p3.1);
}

// ---------------------------------------------------------------------------------------
// Built-in run motifs (original artwork)
// ---------------------------------------------------------------------------------------

fn leaf() -> Path {
    Pen::new()
        .m(0.0, 0.0)
        .l(0.08, 0.0)
        .c(0.25, -0.30, 0.72, -0.16, 0.92, 0.0)
        .c(0.72, 0.16, 0.25, 0.30, 0.08, 0.0)
        .l(0.92, 0.0)
        .l(1.0, 0.0)
        .path()
}

fn heart() -> Path {
    Pen::new()
        .m(0.0, 0.0)
        .l(0.5, 0.0)
        .c(0.62, -0.10, 0.85, -0.25, 0.85, -0.42)
        .c(0.85, -0.55, 0.77, -0.62, 0.68, -0.62)
        .c(0.58, -0.62, 0.52, -0.56, 0.5, -0.50)
        .c(0.48, -0.56, 0.42, -0.62, 0.32, -0.62)
        .c(0.23, -0.62, 0.15, -0.55, 0.15, -0.42)
        .c(0.15, -0.25, 0.38, -0.10, 0.5, 0.0)
        .l(1.0, 0.0)
        .path()
}

fn star() -> Path {
    // Five points, standing on the line with the two lower tips; outline once, then the line
    // continues under the star.
    let c = (0.5, -0.307);
    let tip = |deg: f64| polar(c, 0.38, deg - 90.0);
    let inner = |deg: f64| polar(c, 0.145, deg - 90.0);
    let mut pen = Pen::new();
    pen.m(0.0, 0.0);
    let order = [
        tip(216.0),
        inner(252.0),
        tip(288.0),
        inner(324.0),
        tip(0.0),
        inner(36.0),
        tip(72.0),
        inner(108.0),
        tip(144.0),
        inner(180.0),
        tip(216.0),
        tip(144.0),
    ];
    pen.ls(&order).l(1.0, 0.0);
    pen.path()
}

fn wave() -> Path {
    Pen::new().m(0.0, 0.0).c(0.12, -0.42, 0.38, -0.42, 0.5, 0.0).c(0.62, 0.42, 0.88, 0.42, 1.0, 0.0).path()
}

fn scallop() -> Path {
    Pen::new().m(0.0, 0.0).arc(0.5, 0.0, 0.5, 180.0, 360.0).path()
}

fn vine() -> Path {
    Pen::new()
        .m(0.0, 0.0)
        .c(0.06, -0.20, 0.14, -0.27, 0.25, -0.27)
        .c(0.27, -0.40, 0.33, -0.50, 0.42, -0.55)
        .c(0.43, -0.44, 0.36, -0.32, 0.25, -0.27)
        .c(0.36, -0.27, 0.44, -0.20, 0.5, 0.0)
        .c(0.56, 0.20, 0.64, 0.27, 0.75, 0.27)
        .c(0.77, 0.40, 0.83, 0.50, 0.92, 0.55)
        .c(0.93, 0.44, 0.86, 0.32, 0.75, 0.27)
        .c(0.86, 0.27, 0.94, 0.20, 1.0, 0.0)
        .path()
}

fn flower() -> Path {
    // Six petals around a small centre ring; the line enters at the ring's left point and
    // leaves at its right point (a short stamen line across the centre).
    let c = (0.5, 0.0);
    let rc = 0.09;
    let mut pen = Pen::new();
    pen.m(0.0, 0.0).l(c.0 - rc, 0.0);
    for (b1, a) in
        [(240.0, 210.0), (300.0, 270.0), (360.0, 330.0), (60.0, 30.0), (120.0, 90.0), (180.0, 150.0)]
    {
        petal(&mut pen, c, rc, b1, a, 0.52, 20.0);
    }
    pen.l(c.0 + rc, 0.0).l(1.0, 0.0);
    pen.path()
}

fn arrow() -> Path {
    Pen::new()
        .m(0.0, 0.0)
        .ls(&[(0.85, 0.0), (0.62, -0.24), (0.85, 0.0), (0.62, 0.24), (0.85, 0.0), (1.0, 0.0)])
        .path()
}

fn diamond() -> Path {
    Pen::new()
        .m(0.0, 0.0)
        .ls(&[(0.12, 0.0), (0.5, -0.34), (0.88, 0.0), (0.5, 0.34), (0.12, 0.0), (0.88, 0.0), (1.0, 0.0)])
        .path()
}

fn meander() -> Path {
    // A square key: up, across, down, back in, up, and out down to the line (never crossing).
    Pen::new()
        .m(0.0, 0.0)
        .ls(&[
            (0.0, -0.48),
            (0.72, -0.48),
            (0.72, -0.16),
            (0.30, -0.16),
            (0.30, -0.32),
            (0.15, -0.32),
            (0.15, 0.0),
            (1.0, 0.0),
        ])
        .path()
}

fn zigzag() -> Path {
    Pen::new().m(0.0, 0.0).ls(&[(0.25, -0.35), (0.75, 0.35), (1.0, 0.0)]).path()
}

fn crenel() -> Path {
    Pen::new().m(0.0, 0.0).ls(&[(0.25, 0.0), (0.25, -0.4), (0.75, -0.4), (0.75, 0.0), (1.0, 0.0)]).path()
}

fn circle() -> Path {
    Pen::new().m(0.0, 0.0).l(0.5, 0.0).arc(0.5, -0.32, 0.32, 90.0, 450.0).l(1.0, 0.0).path()
}

fn lp() -> Path {
    Pen::new()
        .m(0.0, 0.0)
        .c(0.30, 0.02, 0.66, -0.10, 0.64, -0.36)
        .c(0.62, -0.58, 0.30, -0.56, 0.32, -0.34)
        .c(0.34, -0.12, 0.68, 0.0, 1.0, 0.0)
        .path()
}

fn tulip() -> Path {
    Pen::new()
        .m(0.0, 0.0)
        .l(0.5, 0.0)
        .l(0.5, -0.22)
        .c(0.38, -0.22, 0.30, -0.36, 0.32, -0.66)
        .ls(&[(0.41, -0.52), (0.5, -0.70), (0.59, -0.52), (0.68, -0.66)])
        .c(0.70, -0.36, 0.62, -0.22, 0.5, -0.22)
        .l(0.5, 0.0)
        .l(1.0, 0.0)
        .path()
}

fn fern() -> Path {
    Pen::new()
        .m(0.0, 0.0)
        .ls(&[(0.2, 0.0), (0.42, -0.32), (0.2, 0.0), (0.6, 0.0), (0.82, 0.32), (0.6, 0.0), (1.0, 0.0)])
        .path()
}

fn cross() -> Path {
    Pen::new()
        .m(0.0, 0.0)
        .ls(&[
            (0.5, 0.0),
            (0.75, -0.25),
            (0.25, 0.25),
            (0.5, 0.0),
            (0.25, -0.25),
            (0.75, 0.25),
            (0.5, 0.0),
            (1.0, 0.0),
        ])
        .path()
}

fn snowflake() -> Path {
    // Six arms with diamond heads from a small centre ring.
    let c = (0.5, 0.0);
    let rc = 0.07;
    let mut pen = Pen::new();
    pen.m(0.0, 0.0);
    let ring = |pen: &mut Pen, deg: f64| {
        let q = polar(c, rc, deg);
        pen.l(q.0, q.1);
    };
    ring(&mut pen, 180.0);
    let arm = |pen: &mut Pen, a: f64| {
        let pts = [
            polar(c, 0.22, a),
            polar(c, 0.30, a - 14.0),
            polar(c, 0.40, a),
            polar(c, 0.30, a + 14.0),
            polar(c, 0.22, a),
            polar(c, rc, a),
        ];
        pen.ls(&pts);
    };
    for a in [210.0, 270.0, 330.0] {
        ring(&mut pen, a);
        arm(&mut pen, a);
    }
    ring(&mut pen, 360.0);
    for a in [390.0, 450.0, 510.0] {
        ring(&mut pen, a);
        arm(&mut pen, a);
    }
    ring(&mut pen, 540.0);
    pen.l(c.0 + rc, 0.0).l(1.0, 0.0);
    pen.path()
}

fn teardrop() -> Path {
    Pen::new()
        .m(0.0, 0.0)
        .l(0.5, 0.0)
        .c(0.78, 0.0, 0.74, -0.32, 0.5, -0.64)
        .c(0.26, -0.32, 0.22, 0.0, 0.5, 0.0)
        .l(1.0, 0.0)
        .path()
}

fn clover() -> Path {
    // Three round lobes on a short stem.
    let j = (0.5, -0.30);
    let rc = 0.05;
    let mut pen = Pen::new();
    pen.m(0.0, 0.0).l(0.5, 0.0).l(0.5, j.1 + rc);
    for (b1, a) in [(210.0, 150.0), (330.0, 270.0), (450.0, 390.0)] {
        petal(&mut pen, j, rc, b1, a, 0.36, 38.0);
    }
    pen.l(0.5, 0.0).l(1.0, 0.0);
    pen.path()
}

// ---------------------------------------------------------------------------------------
// Built-in fill patterns (tiles, original artwork)
// ---------------------------------------------------------------------------------------

type Seg = (Point, Point);

fn seg(a: (f64, f64), b: (f64, f64)) -> Seg {
    (Point::new(a.0, a.1), Point::new(b.0, b.1))
}

/// Path of straight segments (one subpath each).
fn segs_path(segs: &[Seg]) -> Path {
    let mut pen = Pen::new();
    for (a, b) in segs {
        pen.m(a.x, a.y).l(b.x, b.y);
    }
    pen.path()
}

/// Clip a segment to the unit tile `[0, 1]²` (Liang–Barsky).
fn clip_unit(s: Seg) -> Option<Seg> {
    let (a, b) = s;
    let d = b - a;
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    for (p, q) in [(-d.x, a.x), (d.x, 1.0 - a.x), (-d.y, a.y), (d.y, 1.0 - a.y)] {
        if p.abs() < 1e-15 {
            if q < 0.0 {
                return None;
            }
        } else {
            let r = q / p;
            if p < 0.0 {
                t0 = t0.max(r);
            } else {
                t1 = t1.min(r);
            }
        }
    }
    (t1 - t0 > 1e-9).then(|| (a.lerp(b, t0), a.lerp(b, t1)))
}

/// Segments of a repeating line set clipped into one tile: every segment is shifted by whole
/// tiles in both directions and clipped (so lines crossing the tile edges continue seamlessly).
fn tiled(segs: &[Seg]) -> Vec<Seg> {
    let mut out: Vec<Seg> = Vec::new();
    for &(a, b) in segs {
        for dy in -2..=2 {
            for dx in -2..=2 {
                let off = Point::new(dx as f64, dy as f64);
                if let Some(c) = clip_unit((a + off, b + off)) {
                    let dup = out.iter().any(|o| {
                        (o.0.dist(c.0) < 1e-9 && o.1.dist(c.1) < 1e-9)
                            || (o.0.dist(c.1) < 1e-9 && o.1.dist(c.0) < 1e-9)
                    });
                    if !dup {
                        out.push(c);
                    }
                }
            }
        }
    }
    out
}

fn pat_diamond() -> Path {
    segs_path(&[seg((0.0, 0.0), (1.0, 1.0)), seg((1.0, 0.0), (0.0, 1.0))])
}

fn pat_brick() -> Path {
    segs_path(&[
        seg((0.0, 0.0), (1.0, 0.0)),
        seg((0.0, 0.5), (1.0, 0.5)),
        seg((0.5, 0.0), (0.5, 0.5)),
        seg((0.0, 0.5), (0.0, 1.0)),
    ])
}

fn pat_wave() -> Path {
    Pen::new().m(0.0, 0.5).c(0.12, 0.29, 0.38, 0.29, 0.5, 0.5).c(0.62, 0.71, 0.88, 0.71, 1.0, 0.5).path()
}

fn pat_basket() -> Path {
    segs_path(&[
        seg((0.0, 0.0), (1.0, 0.0)),
        seg((0.0, 0.5), (1.0, 0.5)),
        seg((0.0, 0.0), (0.0, 1.0)),
        seg((0.5, 0.0), (0.5, 1.0)),
        seg((0.0, 0.25), (0.5, 0.25)),
        seg((0.5, 0.75), (1.0, 0.75)),
        seg((0.75, 0.0), (0.75, 0.5)),
        seg((0.25, 0.5), (0.25, 1.0)),
    ])
}

fn pat_scale() -> Path {
    Pen::new()
        .m(0.0, 0.0)
        .arc(0.5, 0.0, 0.5, 180.0, 0.0)
        .m(0.0, 1.0)
        .arc(0.0, 0.5, 0.5, 90.0, 0.0)
        .arc(1.0, 0.5, 0.5, 180.0, 90.0)
        .path()
}

fn pat_chevron() -> Path {
    Pen::new().m(0.0, 0.0).ls(&[(0.5, 0.5), (1.0, 0.0)]).m(0.0, 0.5).ls(&[(0.5, 1.0), (1.0, 0.5)]).path()
}

fn pat_circle() -> Path {
    let mut pen = Pen::new();
    pen.m(0.85, 0.5).arc(0.5, 0.5, 0.35, 0.0, 360.0).close();
    pen.path()
}

fn pat_cross_hatch() -> Path {
    segs_path(&[
        seg((0.0, 0.0), (1.0, 0.0)),
        seg((0.0, 0.5), (1.0, 0.5)),
        seg((0.0, 0.0), (0.0, 1.0)),
        seg((0.5, 0.0), (0.5, 1.0)),
    ])
}

fn pat_honeycomb() -> Path {
    // Pointy-top hexagons, two per row, rows 0.5 apart (15 % taller than regular so two rows
    // fill the square tile).
    let rho = 0.5 / 3f64.sqrt();
    let sy = 0.5 / (1.5 * rho);
    let mut segs = Vec::new();
    for row in -1..=3i32 {
        for i in -1..=3i32 {
            let cx = i as f64 * 0.5 + if row.rem_euclid(2) == 0 { 0.25 } else { 0.0 };
            let cy = row as f64 * 0.5;
            let v: Vec<(f64, f64)> = (0..6)
                .map(|k| {
                    let a = (-90.0 + 60.0 * k as f64).to_radians();
                    (cx + rho * a.k_cos(), cy + rho * a.k_sin() * sy)
                })
                .collect();
            for k in 0..6 {
                segs.push(seg(v[k], v[(k + 1) % 6]));
            }
        }
    }
    segs_path(&tiled(&segs))
}

fn pat_stripe() -> Path {
    segs_path(&[seg((0.0, 0.0), (1.0, 1.0)), seg((0.0, 0.5), (0.5, 1.0)), seg((0.5, 0.0), (1.0, 0.5))])
}

fn pat_herringbone() -> Path {
    let segs = [
        seg((0.0, 0.5), (0.5, 0.0)),
        seg((0.0, 1.0), (0.5, 0.5)),
        seg((0.5, 0.25), (1.0, 0.75)),
        seg((0.5, -0.25), (1.0, 0.25)),
        seg((0.5, 0.0), (0.5, 1.0)),
        seg((0.0, 0.0), (0.0, 1.0)),
    ];
    segs_path(&tiled(&segs))
}

fn pat_rings() -> Path {
    let mut pen = Pen::new();
    pen.m(1.0, 0.5).arc(0.5, 0.5, 0.5, 0.0, 360.0).close();
    pen.m(0.5, 0.0).arc(0.0, 0.0, 0.5, 0.0, 90.0);
    pen.m(1.0, 0.5).arc(1.0, 0.0, 0.5, 90.0, 180.0);
    pen.m(0.5, 1.0).arc(1.0, 1.0, 0.5, 180.0, 270.0);
    pen.m(0.0, 0.5).arc(0.0, 1.0, 0.5, 270.0, 360.0);
    pen.path()
}

/// The built-in library: (name, display name, kind, drawing).
/// A library entry: (name, display name, kind, drawing).
type LibEntry = (&'static str, &'static str, MotifKind, fn() -> Path);

fn library() -> Vec<LibEntry> {
    use MotifKind::{Motif as M, Pattern as P};
    vec![
        ("leaf", "Leaf", M, leaf),
        ("heart", "Heart", M, heart),
        ("star", "Star", M, star),
        ("wave", "Wave", M, wave),
        ("scallop", "Scallop", M, scallop),
        ("vine", "Vine", M, vine),
        ("flower", "Flower", M, flower),
        ("arrow", "Arrow", M, arrow),
        ("diamond", "Diamond", M, diamond),
        ("meander", "Meander", M, meander),
        ("zigzag", "Zigzag", M, zigzag),
        ("crenel", "Crenel", M, crenel),
        ("circle", "Circle", M, circle),
        ("loop", "Loop", M, lp),
        ("tulip", "Tulip", M, tulip),
        ("fern", "Fern", M, fern),
        ("cross", "Cross", M, cross),
        ("snowflake", "Snowflake", M, snowflake),
        ("teardrop", "Teardrop", M, teardrop),
        ("clover", "Clover", M, clover),
        ("diamond", "Diamond lattice", P, pat_diamond),
        ("brick", "Brick", P, pat_brick),
        ("wave", "Waves", P, pat_wave),
        ("basket", "Basket weave", P, pat_basket),
        ("scale", "Scales", P, pat_scale),
        ("chevron", "Chevron", P, pat_chevron),
        ("circle", "Circles", P, pat_circle),
        ("cross_hatch", "Cross-hatch", P, pat_cross_hatch),
        ("honeycomb", "Honeycomb", P, pat_honeycomb),
        ("stripe", "Stripes", P, pat_stripe),
        ("herringbone", "Herringbone", P, pat_herringbone),
        ("rings", "Rings", P, pat_rings),
    ]
}

/// Built-in motifs and fill patterns (D-60, original Kasnak artwork): 20 run motifs and 12
/// fill patterns. Ids are `"builtin:<name>"`; a pattern whose name is also a motif name is
/// listed under the same id with `kind: pattern` (lookups pick the kind the parameter needs).
pub fn builtin_motifs() -> Vec<MotifInfo> {
    library()
        .into_iter()
        .map(|(id, name, kind, draw)| Motif {
            id: format!("{BUILTIN_PREFIX}{id}"),
            name: name.into(),
            kind,
            path: draw(),
        })
        .collect()
}

/// A built-in drawing by id and preferred kind (falls back to the other kind).
fn builtin(id: &str, want: MotifKind) -> Option<(MotifKind, Path)> {
    let name = id.strip_prefix(BUILTIN_PREFIX)?;
    let lib = library();
    let pick = |k: MotifKind| lib.iter().find(|e| e.0 == name && e.2 == k).map(|e| (e.2, (e.3)()));
    let other = if want == MotifKind::Motif { MotifKind::Pattern } else { MotifKind::Motif };
    pick(want).or_else(|| pick(other))
}

// ---------------------------------------------------------------------------------------
// User motifs
// ---------------------------------------------------------------------------------------

/// Normalise lines into a motif (EngineApi.motifFromObject): the lines (design coordinates)
/// are flattened, ordered so the drawing runs from left to right (each line starts at the end
/// nearest to where the previous one stopped) and scaled uniformly:
/// - `MotifKind::Motif`: `x` spans 0..1 (one motif length; for a drawing much taller than
///   wide, the height is 4 × the length) and `y` is centred on 0;
/// - `MotifKind::Pattern`: the larger extent spans 0..1, the drawing starts at `(0, 0)`.
///
/// Errors: `Error::Invalid` when there is nothing to draw (no line with length) or the
/// drawing is too complex (more than 20 000 points).
pub fn motif_from_paths(paths: &[Path], kind: MotifKind, id: &str, name: &str) -> Result<Motif> {
    let mut lines: Vec<(Vec<Point>, bool)> = Vec::new();
    for path in paths {
        for pl in path.flatten(crate::common::FLATTEN_TOL) {
            let pts = kasnak_geom::polyline::sanitize(&pl.points, pl.closed, 1e-6);
            if pts.iter().any(|p| !p.is_finite() || p.x.abs() > 1e6 || p.y.abs() > 1e6) {
                return Err(Error::Invalid("motif coordinates out of range".into()));
            }
            if pts.len() >= 2 {
                lines.push((pts, pl.closed && pl.points.len() >= 3));
            }
        }
    }
    motif_from_lines(lines, kind, id, name)
}

/// [`motif_from_paths`] for an object: its shape with the transform applied (paths, point
/// lists, column rails or imported stitches split at jumps). The motif's name defaults to
/// the object's name.
pub fn motif_from_object(object: &Object, kind: MotifKind, id: &str, name: &str) -> Result<Motif> {
    let t = &object.transform;
    let name = if name.is_empty() { object.name.as_str() } else { name };
    let paths: Vec<Path> = match &object.shape {
        Shape::Path { path } => vec![path.transform(t)],
        Shape::Points { points } => {
            vec![Path::polyline(&points.iter().map(|p| t.apply(*p)).collect::<Vec<_>>(), false)]
        }
        Shape::Column { rail_a, rail_b, .. } => vec![rail_a.transform(t), rail_b.transform(t)],
        Shape::Stitches { stitches } => {
            let mut out = Vec::new();
            let mut cur: Vec<Point> = Vec::new();
            for c in stitches {
                match c.kind {
                    kasnak_core::CmdKind::Stitch => cur.push(t.apply(c.pos())),
                    _ => {
                        if cur.len() >= 2 {
                            out.push(Path::polyline(&cur, false));
                        }
                        cur.clear();
                        if c.kind == kasnak_core::CmdKind::Jump {
                            cur.push(t.apply(c.pos()));
                        }
                    }
                }
            }
            if cur.len() >= 2 {
                out.push(Path::polyline(&cur, false));
            }
            out
        }
        Shape::Text(_) => return Err(Error::Unsupported("convert the text to objects first".into())),
    };
    motif_from_paths(&paths, kind, id, name)
}

fn motif_from_lines(
    mut lines: Vec<(Vec<Point>, bool)>,
    kind: MotifKind,
    id: &str,
    name: &str,
) -> Result<Motif> {
    let total: usize = lines.iter().map(|l| l.0.len()).sum();
    if total > MAX_MOTIF_POINTS {
        return Err(Error::Invalid("motif drawing is too complex".into()));
    }
    let mut r = kasnak_core::Rect::EMPTY;
    for (pts, _) in &lines {
        for p in pts {
            r.include(*p);
        }
    }
    if lines.is_empty() || r.is_empty() || r.width().max(r.height()) < 1e-6 {
        return Err(Error::Invalid("motif has no lines".into()));
    }
    // Order: start with the line end nearest the left edge, then always the nearest end.
    let mut ordered: Vec<(Vec<Point>, bool)> = Vec::with_capacity(lines.len());
    let mut cur = Point::new(r.min.x, r.min.y + r.height() / 2.0);
    while !lines.is_empty() {
        let mut best = (f64::INFINITY, 0usize, false);
        for (i, (pts, closed)) in lines.iter().enumerate() {
            let ends: Vec<(Point, bool)> = if *closed {
                pts.iter().map(|p| (*p, false)).collect()
            } else {
                vec![(pts[0], false), (pts[pts.len() - 1], true)]
            };
            for (q, rev) in ends {
                let d = q.dist(cur);
                if d < best.0 {
                    best = (d, i, rev);
                }
            }
        }
        let (mut pts, closed) = lines.remove(best.1);
        if closed {
            pts = kasnak_geom::polyline::ring_start_near(&pts, cur);
        } else if best.2 {
            pts.reverse();
        }
        cur = if closed { pts[0] } else { pts[pts.len() - 1] };
        ordered.push((pts, closed));
    }
    let (scale, origin) = match kind {
        MotifKind::Motif => {
            let len = r.width().max(r.height() / 4.0);
            (1.0 / len, Point::new(r.min.x - (len - r.width()) / 2.0, r.min.y + r.height() / 2.0))
        }
        MotifKind::Pattern => (1.0 / r.width().max(r.height()), r.min),
    };
    let subpaths = ordered
        .into_iter()
        .map(|(pts, closed)| {
            let unit: Vec<Point> = pts.iter().map(|p| (*p - origin) * scale).collect();
            let unit = if closed {
                kasnak_geom::simplify_ring(&unit, 1e-4)
            } else {
                kasnak_geom::simplify(&unit, 1e-4)
            };
            SubPath { nodes: unit.into_iter().map(PathNode::corner).collect(), closed }
        })
        .collect();
    Ok(Motif { id: id.into(), name: name.into(), kind, path: Path { subpaths } })
}

/// Motif ids an object's stitch parameters reference (motif run / fill motif, texture
/// pattern), e.g. to key a stitch cache on the design motifs it uses.
pub fn motif_refs(object: &Object) -> Vec<&str> {
    match &object.stitch {
        kasnak_core::StitchKind::MotifRun(p) => vec![p.motif.as_str()],
        kasnak_core::StitchKind::MotifFill(p) => vec![p.motif.as_str()],
        kasnak_core::StitchKind::Fill(p) => p.texture.iter().map(|t| t.pattern.as_str()).collect(),
        _ => Vec::new(),
    }
}

// ---------------------------------------------------------------------------------------
// Lookup for the generators
// ---------------------------------------------------------------------------------------

/// A motif drawing resolved for generation: open polylines in unit coordinates (closed
/// subpaths end at their first point again), in sewing order.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Drawing {
    pub lines: Vec<Vec<Point>>,
    /// Extent across (`y` range) and along (`x` range).
    pub ymin: f64,
    pub ymax: f64,
    pub xmin: f64,
    pub xmax: f64,
}

impl Drawing {
    fn new(path: &Path, tol: f64) -> Result<Drawing> {
        let mut lines = Vec::new();
        let mut count = 0usize;
        let (mut ymin, mut ymax, mut xmin, mut xmax) =
            (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
        for pl in path.flatten(tol) {
            let mut pts: Vec<Point> = pl.points.into_iter().filter(|p| p.is_finite()).collect();
            if pts.iter().any(|p| p.x.abs() > 100.0 || p.y.abs() > 100.0) {
                return Err(Error::Invalid(
                    "motif drawing is not normalised (coordinates beyond ±100)".into(),
                ));
            }
            if pl.closed && pts.len() >= 3 {
                pts.push(pts[0]);
            }
            pts.dedup_by(|a, b| a.dist(*b) < 1e-12);
            count += pts.len();
            if count > MAX_MOTIF_POINTS {
                return Err(Error::Invalid("motif drawing is too complex".into()));
            }
            for p in &pts {
                ymin = ymin.min(p.y);
                ymax = ymax.max(p.y);
                xmin = xmin.min(p.x);
                xmax = xmax.max(p.x);
            }
            if pts.len() >= 2 {
                lines.push(pts);
            }
        }
        if lines.is_empty() {
            return Err(Error::Invalid("motif has no lines".into()));
        }
        Ok(Drawing { lines, ymin, ymax, xmin, xmax })
    }

    /// The largest distance of the drawing from its base line (`y = 0`).
    pub fn reach(&self) -> f64 {
        self.ymin.abs().max(self.ymax.abs())
    }
}

/// Find a motif by id: built-in ids (`"builtin:…"`) from the library (the entry of kind
/// `want` first), others in the design's motifs. Curves are flattened for a motif of `size`
/// mm (0.01 mm accuracy).
pub(crate) fn resolve(id: &str, want: MotifKind, design: &[Motif], size: f64) -> Result<Drawing> {
    let tol = (0.01 / num(size, 0.1, 1e4, 6.0)).clamp(1e-4, 0.01);
    if id.starts_with(BUILTIN_PREFIX) {
        let (_, path) =
            builtin(id, want).ok_or_else(|| Error::Invalid(format!("unknown built-in motif '{id}'")))?;
        return Drawing::new(&path, tol);
    }
    let m =
        design.iter().find(|m| m.id == id).ok_or_else(|| Error::Invalid(format!("unknown motif '{id}'")))?;
    Drawing::new(&m.path, tol)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn library_has_twenty_motifs_and_twelve_patterns() {
        let all = builtin_motifs();
        let motifs = all.iter().filter(|m| m.kind == MotifKind::Motif).count();
        let patterns = all.iter().filter(|m| m.kind == MotifKind::Pattern).count();
        assert_eq!((motifs, patterns), (20, 12));
        for m in &all {
            assert!(m.id.starts_with(BUILTIN_PREFIX));
            let d = resolve(&m.id, m.kind, &[], 6.0).unwrap_or_else(|e| panic!("{}: {e}", m.id));
            match m.kind {
                MotifKind::Motif => {
                    // One continuous line from (0, 0) to (1, 0).
                    assert_eq!(d.lines.len(), 1, "{}", m.id);
                    let l = &d.lines[0];
                    assert!(l[0].dist(Point::new(0.0, 0.0)) < 1e-9, "{} starts at {:?}", m.id, l[0]);
                    assert!(
                        l[l.len() - 1].dist(Point::new(1.0, 0.0)) < 1e-9,
                        "{} ends at {:?}",
                        m.id,
                        l[l.len() - 1]
                    );
                    assert!(d.reach() <= 0.71, "{} reach {}", m.id, d.reach());
                    assert!(d.xmin >= -1e-9 && d.xmax <= 1.0 + 1e-9, "{}", m.id);
                }
                MotifKind::Pattern => {
                    assert!(
                        d.xmin >= -1e-9 && d.xmax <= 1.0 + 1e-9 && d.ymin >= -1e-9 && d.ymax <= 1.0 + 1e-9,
                        "{}",
                        m.id
                    );
                }
            }
        }
        // Ids are unique per kind.
        let mut keys: Vec<(String, bool)> =
            all.iter().map(|m| (m.id.clone(), m.kind == MotifKind::Motif)).collect();
        keys.sort();
        keys.dedup();
        assert_eq!(keys.len(), all.len());
    }

    #[test]
    fn user_motif_is_normalised() {
        let path =
            Path::polyline(&[Point::new(10.0, 20.0), Point::new(14.0, 18.0), Point::new(18.0, 20.0)], false);
        let m = motif_from_paths(&[path], MotifKind::Motif, "m1", "Hill").unwrap();
        let d = resolve("m1", MotifKind::Motif, std::slice::from_ref(&m), 6.0).unwrap();
        assert!((d.xmin - 0.0).abs() < 1e-9 && (d.xmax - 1.0).abs() < 1e-9);
        assert!((d.ymin + d.ymax).abs() < 1e-9, "centred: {} {}", d.ymin, d.ymax);
        assert!((d.ymax - d.ymin - 0.25).abs() < 1e-9);
        let p = motif_from_paths(&[Path::rect(5.0, 5.0, 4.0, 2.0)], MotifKind::Pattern, "p1", "").unwrap();
        let d = resolve("p1", MotifKind::Pattern, &[p], 6.0).unwrap();
        assert!(d.xmin.abs() < 1e-9 && (d.xmax - 1.0).abs() < 1e-9 && (d.ymax - 0.5).abs() < 1e-9);
        assert!(motif_from_paths(&[Path::new()], MotifKind::Motif, "x", "").is_err());
        assert!(resolve("nope", MotifKind::Motif, &[], 6.0).is_err());
        assert!(resolve("builtin:nope", MotifKind::Motif, &[], 6.0).is_err());
    }
}
