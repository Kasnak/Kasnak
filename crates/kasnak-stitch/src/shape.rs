//! Shape preparation: apply the object transform, flatten Beziers, sanitise points and
//! classify subpaths (PLAN.md §5.4 step 1).

use crate::common::FLATTEN_TOL;
use kasnak_core::{CmdKind, Error, Object, Path, Point, Rect, Result, Shape, StitchCmd};
use kasnak_geom::boolean::simplify_rings;
use kasnak_geom::polyline::sanitize;
use kasnak_geom::{FillRule, Polygon, polygons_from_rings};

/// Largest accepted coordinate after the transform (mm).
const MAX_ABS: f64 = 1.0e6;
/// Largest accepted shape extent (mm).
const MAX_EXTENT: f64 = 10_000.0;
/// Open subpaths whose ends are closer than this are treated as closed (mm).
const CLOSE_GAP: f64 = 0.05;

/// A flattened subpath in design coordinates.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Line {
    pub points: Vec<Point>,
    pub closed: bool,
}

/// Prepared geometry of an object.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Geo {
    /// Paths and point lists.
    Lines(Vec<Line>),
    /// Satin column rails (same direction not guaranteed) and rungs.
    Column { a: Vec<Point>, b: Vec<Point>, rungs: Vec<[Point; 2]>, closed: bool },
    /// Imported stitches (transform applied, only Stitch / Jump / Trim).
    Stitches(Vec<StitchCmd>),
}

fn check_points<'a>(pts: impl Iterator<Item = &'a Point>) -> Result<()> {
    let mut r = Rect::EMPTY;
    for p in pts {
        if p.x.abs() > MAX_ABS || p.y.abs() > MAX_ABS {
            return Err(Error::Invalid("coordinates out of range".into()));
        }
        r.include(*p);
    }
    if !r.is_empty() && (r.width() > MAX_EXTENT || r.height() > MAX_EXTENT) {
        return Err(Error::Invalid("shape is larger than 10 m".into()));
    }
    Ok(())
}

/// Sum of absolute triangle-fan areas: zero only for collinear rings (unlike the signed
/// area, which also vanishes for a symmetric bow-tie).
fn abs_fan_area(pts: &[Point]) -> f64 {
    let o = pts[0];
    pts.windows(2).map(|w| (w[0] - o).cross(w[1] - o).abs() * 0.5).sum()
}

fn flatten_lines(path: &Path, obj: &Object) -> Vec<Line> {
    path.transform(&obj.transform)
        .flatten(FLATTEN_TOL)
        .into_iter()
        .filter_map(|pl| {
            let mut closed = pl.closed;
            let mut pts = sanitize(&pl.points, closed, 1e-6);
            if !closed && pts.len() > 2 && pts[0].dist(pts[pts.len() - 1]) <= CLOSE_GAP {
                pts.pop();
                closed = true;
            }
            if closed && (pts.len() < 3 || abs_fan_area(&pts) < 1e-6) {
                // Degenerate closed shape: sew it as an open line.
                closed = false;
            }
            if pts.is_empty() { None } else { Some(Line { points: pts, closed }) }
        })
        .collect()
}

fn first_rail(path: &Path, obj: &Object) -> (Vec<Point>, bool) {
    flatten_lines(path, obj)
        .into_iter()
        .max_by(|a, b| {
            kasnak_geom::polyline::length(&a.points).total_cmp(&kasnak_geom::polyline::length(&b.points))
        })
        .map(|l| (l.points, l.closed))
        .unwrap_or_default()
}

/// Prepare an object's geometry. `Shape::Text` → `Error::Unsupported`; an empty shape →
/// `Error::Invalid`.
pub(crate) fn prepare(obj: &Object) -> Result<Geo> {
    if obj.transform.0.iter().any(|v| !v.is_finite()) {
        return Err(Error::Invalid("non-finite transform".into()));
    }
    let geo = match &obj.shape {
        Shape::Text(_) => return Err(Error::Unsupported("text must be expanded by the engine".into())),
        Shape::Path { path } => Geo::Lines(flatten_lines(path, obj)),
        Shape::Points { points } => {
            let pts: Vec<Point> =
                points.iter().map(|p| obj.transform.apply(*p)).filter(|p| p.is_finite()).collect();
            Geo::Lines(if pts.is_empty() { vec![] } else { vec![Line { points: pts, closed: false }] })
        }
        Shape::Column { rail_a, rail_b, rungs } => {
            let (a, ca) = first_rail(rail_a, obj);
            let (b, cb) = first_rail(rail_b, obj);
            let rungs: Vec<[Point; 2]> = rungs
                .iter()
                .map(|r| [obj.transform.apply(r[0]), obj.transform.apply(r[1])])
                .filter(|r| r[0].is_finite() && r[1].is_finite())
                .collect();
            if a.is_empty() && b.is_empty() {
                Geo::Lines(vec![])
            } else if a.len() < 2 || b.len() < 2 {
                // A single usable rail: treat it as a centre line.
                let (pts, closed) = if a.len() >= b.len() { (a, ca) } else { (b, cb) };
                Geo::Lines(vec![Line { points: pts, closed }])
            } else {
                Geo::Column { a, b, rungs, closed: ca && cb }
            }
        }
        Shape::Stitches { stitches } => Geo::Stitches(
            stitches
                .iter()
                .filter(|c| matches!(c.kind, CmdKind::Stitch | CmdKind::Jump | CmdKind::Trim))
                .map(|c| {
                    let p = obj.transform.apply(c.pos());
                    StitchCmd::new(p.x, p.y, c.kind)
                })
                .filter(|c| c.x.is_finite() && c.y.is_finite())
                .collect(),
        ),
    };
    match &geo {
        Geo::Lines(lines) => {
            if lines.is_empty() {
                return Err(Error::Invalid("empty shape".into()));
            }
            check_points(lines.iter().flat_map(|l| l.points.iter()))?;
        }
        Geo::Column { a, b, rungs, .. } => {
            check_points(a.iter().chain(b.iter()).chain(rungs.iter().flat_map(|r| r.iter())))?;
        }
        Geo::Stitches(s) => {
            if !s.iter().any(|c| c.kind == CmdKind::Stitch) {
                return Err(Error::Invalid("no stitches".into()));
            }
            let pts: Vec<Point> = s.iter().map(|c| c.pos()).collect();
            check_points(pts.iter())?;
        }
    }
    Ok(geo)
}

impl Geo {
    /// The geometry as lines: a column becomes its closed outline (or two rings for closed
    /// rails), imported stitches become open lines split at jumps.
    pub fn as_lines(&self) -> Vec<Line> {
        match self {
            Geo::Lines(l) => l.clone(),
            Geo::Column { a, b, closed, .. } => {
                if *closed {
                    vec![Line { points: a.clone(), closed: true }, Line { points: b.clone(), closed: true }]
                } else {
                    let same = a[0].dist(b[0]) + a[a.len() - 1].dist(b[b.len() - 1]);
                    let cross = a[0].dist(b[b.len() - 1]) + a[a.len() - 1].dist(b[0]);
                    let mut ring = a.clone();
                    if same <= cross {
                        ring.extend(b.iter().rev());
                    } else {
                        ring.extend(b.iter());
                    }
                    let ring = sanitize(&ring, true, 1e-6);
                    let closed = ring.len() >= 3 && abs_fan_area(&ring) > 1e-6;
                    vec![Line { points: ring, closed }]
                }
            }
            Geo::Stitches(cmds) => {
                let mut lines = Vec::new();
                let mut cur: Vec<Point> = Vec::new();
                for c in cmds {
                    match c.kind {
                        CmdKind::Stitch => cur.push(c.pos()),
                        _ => {
                            if !cur.is_empty() {
                                lines.push(Line { points: std::mem::take(&mut cur), closed: false });
                            }
                            if c.kind == CmdKind::Jump {
                                cur.push(c.pos());
                            }
                        }
                    }
                }
                if !cur.is_empty() {
                    lines.push(Line { points: cur, closed: false });
                }
                lines
            }
        }
    }
}

/// Pieces smaller than this (mm²) are dropped: far below one stitch, they only cost time
/// (self-intersecting scribbles produce thousands of slivers). The largest piece is always kept.
const MIN_PIECE_AREA: f64 = 0.1;
/// Upper bound on pieces per object after dropping slivers.
pub(crate) const MAX_PIECES: usize = 5000;

/// Shapes whose outlines cross themselves more often than this are rejected: resolving them
/// alone costs about 0.5 s (≈ 2.3 µs per crossing) and the result is thousands of pieces.
pub(crate) const MAX_CROSSINGS: usize = 120_000;
/// Above this many crossings the even-odd pieces would exceed [`MAX_PIECES`] anyway (pieces ≈
/// crossings / 2, most of them slivers): resolve with the non-zero rule directly.
const NONZERO_CROSSINGS: usize = 60_000;

/// Number of proper crossings between the edges of all rings, counting stops once it exceeds
/// `limit` (cheap upper-bounded estimate of the self-intersection work).
fn count_crossings(rings: &[Vec<Point>], limit: usize) -> usize {
    let mut segs = Vec::new();
    for r in rings {
        let n = r.len();
        for i in 0..n {
            segs.push((r[i], r[(i + 1) % n]));
        }
    }
    let idx = kasnak_geom::SegmentIndex::new(segs.clone());
    let mut twice = 0usize;
    for (a, b) in &segs {
        twice += idx.crossings(*a, *b).iter().filter(|c| c.t > 1e-9 && c.t < 1.0 - 1e-9).count();
        if twice / 2 > limit {
            break;
        }
    }
    twice / 2
}

fn drop_slivers(mut polys: Vec<Polygon>) -> Vec<Polygon> {
    if polys.len() > 1 {
        let largest = polys.iter().map(|p| p.area()).fold(0.0, f64::max);
        polys.retain(|p| {
            let a = p.area();
            a >= MIN_PIECE_AREA || a >= largest
        });
    }
    polys
}

/// Even-odd polygons from the closed lines, without slivers.
///
/// A heavily self-intersecting outline (scribble) can resolve into thousands of pieces with
/// the even-odd rule; above [`MAX_PIECES`] the non-zero rule is used instead (overlapping
/// loops merge into solid regions). If even that is too complex, `Error::Invalid`.
pub(crate) fn polygons_of(lines: &[Line]) -> Result<Vec<Polygon>> {
    let rings: Vec<Vec<Point>> = lines.iter().filter(|l| l.closed).map(|l| l.points.clone()).collect();
    if rings.is_empty() {
        return Ok(Vec::new());
    }
    let crossings = count_crossings(&rings, MAX_CROSSINGS);
    if crossings > MAX_CROSSINGS {
        return Err(Error::Invalid(format!(
            "shape is too complex: more than {MAX_CROSSINGS} self-intersections"
        )));
    }
    let mut polys = if crossings > NONZERO_CROSSINGS {
        drop_slivers(simplify_rings(&rings, FillRule::NonZero))
    } else {
        drop_slivers(polygons_from_rings(&rings))
    };
    if polys.len() > MAX_PIECES {
        polys = drop_slivers(simplify_rings(&rings, FillRule::NonZero));
    }
    if polys.len() > MAX_PIECES {
        return Err(Error::Invalid(format!(
            "shape is too complex: {} separate pieces after resolving self-intersections",
            polys.len()
        )));
    }
    Ok(polys)
}

/// The open lines (and closed lines that produced no area).
pub(crate) fn open_lines(lines: &[Line]) -> Vec<Line> {
    lines.iter().filter(|l| !l.closed).cloned().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use kasnak_core::{Affine, StitchKind};

    #[test]
    fn prepare_applies_transform_and_detects_closing() {
        let path = Path::polyline(
            &[Point::new(0., 0.), Point::new(10., 0.), Point::new(10., 10.), Point::new(0., 0.0)],
            false,
        );
        let mut obj = Object::new(Shape::Path { path }, StitchKind::default(), 0);
        obj.transform = Affine::translate(5.0, 0.0);
        let Geo::Lines(lines) = prepare(&obj).unwrap() else { panic!() };
        assert_eq!(lines.len(), 1);
        assert!(lines[0].closed);
        assert_eq!(lines[0].points[0], Point::new(5.0, 0.0));
    }

    #[test]
    fn prepare_rejects_bad_input() {
        let obj = Object::new(Shape::Path { path: Path::new() }, StitchKind::default(), 0);
        assert!(prepare(&obj).is_err());
        let path = Path::polyline(&[Point::new(0., 0.), Point::new(1e7, 0.)], false);
        let obj = Object::new(Shape::Path { path }, StitchKind::default(), 0);
        assert!(prepare(&obj).is_err());
        let mut obj = Object::new(Shape::Path { path: Path::rect(0., 0., 1., 1.) }, StitchKind::default(), 0);
        obj.transform = Affine([f64::NAN, 0.0, 0.0, 1.0, 0.0, 0.0]);
        assert!(prepare(&obj).is_err());
    }
}
