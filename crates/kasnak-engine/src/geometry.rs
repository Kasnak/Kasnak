//! Geometry helpers for outlines, hit-testing and validation. Point-in-polygon and distance
//! queries delegate to `kasnak-geom`.

use kasnak_core::{CmdKind, Object, Point, Polyline, Rect, Result, Shape, StitchCmd, StitchKind};

/// Flattening tolerance for editing outlines (mm).
pub(crate) const OUTLINE_TOLERANCE: f64 = 0.05;

/// Outlines of an object in design coordinates (transform applied).
///
/// - path → flattened subpaths; column → both rails; points → one open polyline;
/// - stitches → open polylines split at jumps / trims;
/// - text → glyph shapes from `kasnak_text::expand_text`, flattened with the transform.
pub(crate) fn object_outlines(object: &Object) -> Result<Vec<Polyline>> {
    object_outlines_with(object, None)
}

/// [`object_outlines`] with the engine's assets (embedded fonts). Envelopes (D-54) are applied:
/// the outlines show the warped shape.
pub(crate) fn object_outlines_with(
    object: &Object,
    assets: Option<&crate::text_ops::Assets>,
) -> Result<Vec<Polyline>> {
    outlines_inner(object, 0, assets)
}

fn outlines_inner(
    object: &Object,
    depth: u32,
    assets: Option<&crate::text_ops::Assets>,
) -> Result<Vec<Polyline>> {
    let sewn = crate::envelope::effective(object)?;
    let object: &Object = &sewn;
    let t = &object.transform;
    Ok(match &object.shape {
        Shape::Path { path } => path.transform(t).flatten(OUTLINE_TOLERANCE),
        Shape::Column { rail_a, rail_b, .. } => {
            let mut v = rail_a.transform(t).flatten(OUTLINE_TOLERANCE);
            v.extend(rail_b.transform(t).flatten(OUTLINE_TOLERANCE));
            v
        }
        Shape::Points { points } => {
            let pts: Vec<Point> = points.iter().map(|p| t.apply(*p)).filter(|p| p.is_finite()).collect();
            if pts.is_empty() { Vec::new() } else { vec![Polyline { points: pts, closed: false }] }
        }
        Shape::Stitches { stitches } => stitch_polylines(stitches.iter().map(|c| {
            let p = t.apply(c.pos());
            StitchCmd::new(p.x, p.y, c.kind)
        })),
        Shape::Text(_) => {
            if depth > 0 {
                return Ok(Vec::new());
            }
            let glyphs = crate::text_ops::expand(object, 1, assets)?;
            let mut v = Vec::new();
            for g in &glyphs {
                v.extend(outlines_inner(g, depth + 1, assets)?);
            }
            v
        }
    })
}

/// Split a command stream into open polylines at jumps / trims / stops.
pub(crate) fn stitch_polylines(cmds: impl IntoIterator<Item = StitchCmd>) -> Vec<Polyline> {
    let mut out = Vec::new();
    let mut cur: Vec<Point> = Vec::new();
    for c in cmds {
        if !(c.x.is_finite() && c.y.is_finite()) {
            continue;
        }
        match c.kind {
            CmdKind::Stitch => cur.push(c.pos()),
            CmdKind::Jump => {
                if !cur.is_empty() {
                    out.push(Polyline { points: std::mem::take(&mut cur), closed: false });
                }
                cur.push(c.pos());
            }
            _ => {
                if cur.len() > 1 {
                    out.push(Polyline { points: std::mem::take(&mut cur), closed: false });
                } else {
                    cur.clear();
                }
            }
        }
    }
    if !cur.is_empty() {
        out.push(Polyline { points: cur, closed: false });
    }
    out.retain(|p| !p.points.is_empty());
    out
}

/// Bounds of a set of polylines.
pub(crate) fn polylines_bounds(polys: &[Polyline]) -> Rect {
    Rect::from_points(polys.iter().flat_map(|p| p.points.iter().copied()))
}

/// Distance from `p` to segment `a`–`b`.
pub(crate) fn dist_to_segment(p: Point, a: Point, b: Point) -> f64 {
    kasnak_geom::polyline::dist_point_segment(p, a, b)
}

/// Minimum distance from `p` to the polylines (closing segments included).
pub(crate) fn dist_to_polylines(p: Point, polys: &[Polyline]) -> f64 {
    polys
        .iter()
        .filter(|poly| !poly.points.is_empty())
        .map(|poly| kasnak_geom::polyline::dist_point_polyline(p, &poly.points, poly.closed))
        .fold(f64::INFINITY, f64::min)
}

/// Even-odd point-in-polygon over all rings (every polyline treated as closed).
pub(crate) fn point_in_rings(p: Point, rings: &[Polyline]) -> bool {
    rings.iter().filter(|r| kasnak_geom::point_in_ring(&r.points, p)).count() % 2 == 1
}

/// Minimum distance from `p` to the thread segments of a command stream (consecutive
/// stitches) and its needle points.
pub(crate) fn dist_to_stitches(p: Point, cmds: &[StitchCmd]) -> f64 {
    let mut best = f64::INFINITY;
    let mut prev: Option<Point> = None;
    for c in cmds {
        match c.kind {
            CmdKind::Stitch => {
                let q = c.pos();
                best = best.min(match prev {
                    Some(a) => dist_to_segment(p, a, q),
                    None => p.dist(q),
                });
                prev = Some(q);
            }
            CmdKind::Jump => prev = None,
            _ => prev = None,
        }
    }
    best
}

/// Flattened rails of a column in design coordinates, and whether both rails are closed
/// (a satin ring, e.g. a closed SVG stroke).
fn column_rails(object: &Object) -> Option<(Vec<Polyline>, Vec<Polyline>, bool)> {
    let Shape::Column { rail_a, rail_b, .. } = &object.shape else { return None };
    let t = &object.transform;
    let a = rail_a.transform(t).flatten(OUTLINE_TOLERANCE);
    let b = rail_b.transform(t).flatten(OUTLINE_TOLERANCE);
    if a.iter().all(|p| p.points.is_empty()) || b.iter().all(|p| p.points.is_empty()) {
        return None;
    }
    let closed = a.iter().chain(&b).all(|p| p.closed);
    Some((a, b, closed))
}

/// The area of a satin column as even-odd rings in design coordinates: one polygon (rail A
/// forward, rail B backward) for open rails, or both rails as rings for closed rails.
pub(crate) fn column_rings(object: &Object) -> Vec<Polyline> {
    let Some((a, b, closed)) = column_rails(object) else { return Vec::new() };
    if closed {
        return a.into_iter().chain(b).filter(|p| p.points.len() >= 3).collect();
    }
    let mut pts: Vec<Point> = a.into_iter().flat_map(|p| p.points).collect();
    pts.extend(b.into_iter().flat_map(|p| p.points).rev());
    vec![Polyline { points: pts, closed: true }]
}

/// Half the column width when a satin path is used as the column's centre line (open paths,
/// and closed paths with `SatinParams::centre_line`), in design units.
pub(crate) fn satin_half_width(object: &Object) -> Option<f64> {
    match (&object.shape, &object.stitch) {
        (Shape::Path { path }, StitchKind::Satin(sp)) if !path.is_closed() || sp.centre_line => {
            let w = if sp.width.is_finite() { sp.width.max(0.0) } else { 0.0 };
            Some(w * transform_scale(object) / 2.0)
        }
        _ => None,
    }
}

/// Is the object drawn as an area (filled)? Closed paths with an area stitch type (not satin
/// centre-line loops), and satin columns.
pub(crate) fn is_area(object: &Object) -> bool {
    match &object.shape {
        Shape::Path { path } => {
            satin_half_width(object).is_none()
                && path.is_closed()
                && matches!(
                    object.stitch,
                    StitchKind::Fill(_)
                        | StitchKind::Satin(_)
                        | StitchKind::Contour(_)
                        | StitchKind::Applique(_)
                )
        }
        Shape::Column { .. } => true,
        _ => false,
    }
}

/// Mean linear scale of an affine transform.
pub(crate) fn transform_scale(object: &Object) -> f64 {
    let s = object.transform.determinant().abs().sqrt();
    if s.is_finite() && s > 0.0 { s } else { 1.0 }
}

/// Point at normalised arc length `t` (0..1) along an open polyline.
fn at_fraction(pts: &[Point], cum: &[f64], t: f64) -> Point {
    let total = *cum.last().unwrap_or(&0.0);
    if pts.len() < 2 || total <= 0.0 {
        return pts.first().copied().unwrap_or(Point::ZERO);
    }
    let target = t.clamp(0.0, 1.0) * total;
    let i = cum.partition_point(|&c| c < target).clamp(1, pts.len() - 1);
    let seg = cum[i] - cum[i - 1];
    let f = if seg > 0.0 { (target - cum[i - 1]) / seg } else { 0.0 };
    pts[i - 1].lerp(pts[i], f)
}

fn cumulative(pts: &[Point]) -> Vec<f64> {
    let mut cum = Vec::with_capacity(pts.len());
    let mut acc = 0.0;
    for (i, p) in pts.iter().enumerate() {
        if i > 0 {
            acc += pts[i - 1].dist(*p);
        }
        cum.push(acc);
    }
    cum
}

/// Widest distance between the two rails of a column: sampled by normalised arc length for
/// open rails, largest inscribed circle of the ring for closed rails.
pub(crate) fn column_width(object: &Object) -> Option<f64> {
    let (a, b, closed) = column_rails(object)?;
    if closed {
        return Some(max_inscribed_diameter(&column_rings(object)));
    }
    let a: Vec<Point> = a.into_iter().flat_map(|p| p.points).collect();
    let b: Vec<Point> = b.into_iter().flat_map(|p| p.points).collect();
    let (ca, cb) = (cumulative(&a), cumulative(&b));
    let mut w: f64 = 0.0;
    for k in 0..=64 {
        let f = k as f64 / 64.0;
        w = w.max(at_fraction(&a, &ca, f).dist(at_fraction(&b, &cb, f)));
    }
    Some(w)
}

/// Approximate largest inscribed circle diameter of an even-odd region (grid search).
pub(crate) fn max_inscribed_diameter(rings: &[Polyline]) -> f64 {
    let b = polylines_bounds(rings);
    if b.is_empty() {
        return 0.0;
    }
    let size = b.width().max(b.height());
    let step = (size / 48.0).max(0.05);
    let closed: Vec<Polyline> =
        rings.iter().map(|r| Polyline { points: r.points.clone(), closed: true }).collect();
    let mut best: f64 = 0.0;
    let mut y = b.min.y + step * 0.5;
    while y < b.max.y {
        let mut x = b.min.x + step * 0.5;
        while x < b.max.x {
            let p = Point::new(x, y);
            if point_in_rings(p, rings) {
                best = best.max(dist_to_polylines(p, &closed));
            }
            x += step;
        }
        y += step;
    }
    2.0 * best
}

#[cfg(test)]
mod tests {
    use super::*;
    use kasnak_core::{Affine, FillParams, Path, RunParams};

    #[test]
    fn pip_even_odd_with_hole() {
        let outer = Polyline {
            points: vec![
                Point::new(0.0, 0.0),
                Point::new(10.0, 0.0),
                Point::new(10.0, 10.0),
                Point::new(0.0, 10.0),
            ],
            closed: true,
        };
        let hole = Polyline {
            points: vec![
                Point::new(3.0, 3.0),
                Point::new(7.0, 3.0),
                Point::new(7.0, 7.0),
                Point::new(3.0, 7.0),
            ],
            closed: true,
        };
        let rings = [outer, hole];
        assert!(point_in_rings(Point::new(1.0, 1.0), &rings));
        assert!(!point_in_rings(Point::new(5.0, 5.0), &rings));
        assert!(!point_in_rings(Point::new(11.0, 5.0), &rings));
    }

    #[test]
    fn outlines_apply_transform() {
        let mut o = Object::new(
            Shape::Path { path: Path::rect(0.0, 0.0, 10.0, 5.0) },
            StitchKind::Fill(FillParams::default()),
            0,
        );
        o.transform = Affine::translate(100.0, 50.0);
        let out = object_outlines(&o).unwrap();
        assert_eq!(out.len(), 1);
        let b = polylines_bounds(&out);
        assert_eq!(b.min, Point::new(100.0, 50.0));
        assert_eq!(b.max, Point::new(110.0, 55.0));
        assert!(is_area(&o));
        o.stitch = StitchKind::Run(RunParams::default());
        assert!(!is_area(&o));
    }

    #[test]
    fn stitch_polylines_split_at_jumps() {
        let cmds = vec![
            StitchCmd::stitch(Point::new(0.0, 0.0)),
            StitchCmd::stitch(Point::new(1.0, 0.0)),
            StitchCmd::new(1.0, 0.0, CmdKind::Trim),
            StitchCmd::jump(Point::new(5.0, 0.0)),
            StitchCmd::stitch(Point::new(6.0, 0.0)),
        ];
        let polys = stitch_polylines(cmds);
        assert_eq!(polys.len(), 2);
        assert_eq!(polys[1].points, vec![Point::new(5.0, 0.0), Point::new(6.0, 0.0)]);
    }

    #[test]
    fn widths() {
        let o = Object::new(
            Shape::Column {
                rail_a: Path::polyline(&[Point::new(0.0, 0.0), Point::new(20.0, 0.0)], false),
                rail_b: Path::polyline(&[Point::new(0.0, 4.0), Point::new(20.0, 8.0)], false),
                rungs: vec![],
            },
            StitchKind::Satin(Default::default()),
            0,
        );
        assert!((column_width(&o).unwrap() - 8.0).abs() < 1e-9);
        let rings = column_rings(&o);
        assert_eq!(rings.len(), 1);
        assert!(point_in_rings(Point::new(10.0, 2.0), &rings));
        // Closed rails: a satin ring (outer r = 10, inner r = 7).
        let ring = Object::new(
            Shape::Column {
                rail_a: Path::ellipse(0.0, 0.0, 10.0, 10.0),
                rail_b: Path::ellipse(0.0, 0.0, 7.0, 7.0),
                rungs: vec![],
            },
            StitchKind::Satin(Default::default()),
            0,
        );
        let rings = column_rings(&ring);
        assert_eq!(rings.len(), 2);
        assert!(point_in_rings(Point::new(8.5, 0.0), &rings));
        assert!(!point_in_rings(Point::new(0.0, 0.0), &rings), "hole");
        assert!(!point_in_rings(Point::new(11.0, 0.0), &rings));
        let w = column_width(&ring).unwrap();
        assert!((w - 3.0).abs() < 0.6, "{w}");
        let rect = Path::rect(0.0, 0.0, 30.0, 6.0).flatten(0.05);
        let d = max_inscribed_diameter(&rect);
        assert!((d - 6.0).abs() < 0.8, "{d}");
    }
}
