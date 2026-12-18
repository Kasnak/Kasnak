//! [`Engine::outline_of`]: the area covered by objects, as one even-odd path (AR-16 offsets
//! and borders around a selection, and the shaping commands on objects that are not plain
//! closed paths). See `docs/engine/engine.md` ("Shaping").

use crate::Engine;
use crate::geometry::{stitch_polylines, transform_scale};
use crate::shaping::{self, FLATTEN_TOLERANCE};
use kasnak_core::{Error, Object, ObjectId, Path, Point, Result, RunStyle, Shape, StitchCmd, StitchKind};
use kasnak_geom::polygon::valid_point;
use kasnak_geom::{JoinStyle, Polygon, polygons_from_rings};

/// Width of the band an open running-stitch line covers (mm).
pub(crate) const RUN_LINE_WIDTH: f64 = 0.5;

impl Engine {
    /// The area covered by the objects `ids` (visible or not) as one closed path in design mm,
    /// transforms applied: outer outlines with their holes (even-odd), corner nodes, cleaned
    /// like every shaping result (see [`crate::shaping`]).
    ///
    /// - closed paths: the area inside their outline (whatever the stitch type);
    /// - columns: the area between the two rails (both rings for closed rails);
    /// - satin lines (open paths, or closed paths with `centre_line`): a band of the satin
    ///   width (× the transform's scale) along the line, round ends;
    /// - open run lines and other open paths, manual points and imported stitches: a
    ///   0.5 mm band (stem stitches: their band width if wider);
    /// - text: the areas of its glyphs (expanded with `kasnak_text::expand_text`);
    /// - guides (OS-13) like any object; envelopes (D-54) on the warped shape.
    ///
    /// Everything is merged into one union. Unknown ids are an error; no ids give an empty
    /// path.
    pub fn outline_of(&mut self, ids: &[ObjectId]) -> Result<Path> {
        let _maths = self.maths();
        let design = self.design.clone();
        let mut budget = 0usize;
        let mut polys: Vec<Polygon> = Vec::new();
        for id in ids {
            let o = design.object(*id).ok_or_else(|| Error::Invalid(format!("no object {id}")))?;
            polys.extend(object_area(o, 0, &mut budget, Some(&self.assets))?);
        }
        let merged = if polys.is_empty() { polys } else { kasnak_geom::simplify_polygons(&polys) };
        Ok(shaping::polygons_to_path(&merged))
    }
}

/// Area covered by one object in design coordinates.
pub(crate) fn object_area(
    o: &Object,
    depth: u32,
    budget: &mut usize,
    assets: Option<&crate::text_ops::Assets>,
) -> Result<Vec<Polygon>> {
    // Envelopes (D-54): the warped shape.
    let sewn = crate::envelope::effective(o)?;
    let o: &Object = &sewn;
    let t = &o.transform;
    Ok(match &o.shape {
        Shape::Path { path } => {
            let flat = shaping::flatten_path(&path.transform(t), FLATTEN_TOLERANCE, budget)?;
            match &o.stitch {
                StitchKind::Satin(sp) if !path.is_closed() || sp.centre_line => {
                    let width =
                        if sp.width.is_finite() { sp.width.max(0.0) } else { 0.0 } * transform_scale(o);
                    kasnak_geom::stroke::stroke_mixed(
                        &flat.lines,
                        &flat.rings,
                        width.max(RUN_LINE_WIDTH),
                        JoinStyle::Round,
                        FLATTEN_TOLERANCE,
                    )
                }
                stitch => {
                    let lines = band(&flat.lines, line_width(o, stitch));
                    shaping::merge(shaping::areas(&flat), lines)
                }
            }
        }
        Shape::Column { rail_a, rail_b, .. } => {
            column_area(&rail_a.transform(t), &rail_b.transform(t), budget)?
        }
        Shape::Points { points } => {
            let pts: Vec<Point> = points.iter().map(|p| t.apply(*p)).filter(|p| valid_point(*p)).collect();
            count(budget, pts.len())?;
            band(&[pts], RUN_LINE_WIDTH)
        }
        Shape::Stitches { stitches } => {
            count(budget, stitches.len())?;
            let lines: Vec<Vec<Point>> = stitch_polylines(stitches.iter().map(|c| {
                let p = t.apply(c.pos());
                StitchCmd::new(p.x, p.y, c.kind)
            }))
            .into_iter()
            .map(|p| p.points)
            .collect();
            band(&lines, RUN_LINE_WIDTH)
        }
        Shape::Text(_) => {
            if depth > 0 {
                return Ok(Vec::new());
            }
            let mut v = Vec::new();
            for g in &crate::text_ops::expand(o, 1, assets)? {
                v.extend(object_area(g, depth + 1, budget, assets)?);
            }
            v
        }
    })
}

fn count(budget: &mut usize, n: usize) -> Result<()> {
    *budget += n;
    if *budget > shaping::MAX_POINTS {
        return Err(Error::Invalid(format!(
            "the selection is too complex (more than {} points)",
            shaping::MAX_POINTS
        )));
    }
    Ok(())
}

/// Width of the band an open line of this object covers.
fn line_width(o: &Object, stitch: &StitchKind) -> f64 {
    match stitch {
        StitchKind::Run(r) => match r.style {
            RunStyle::Stem { width } if width.is_finite() => (width * transform_scale(o)).max(RUN_LINE_WIDTH),
            _ => RUN_LINE_WIDTH,
        },
        _ => RUN_LINE_WIDTH,
    }
}

/// Round-ended band of `width` along open lines.
fn band(lines: &[Vec<Point>], width: f64) -> Vec<Polygon> {
    kasnak_geom::stroke::stroke(lines, false, width, JoinStyle::Round, FLATTEN_TOLERANCE)
}

/// All flattened points of a path, subpath after subpath, and whether every subpath is closed.
fn rail_points(rail: &Path, budget: &mut usize) -> Result<(Vec<Vec<Point>>, bool)> {
    let clean = shaping::sanitize_path(rail);
    let mut parts = Vec::new();
    for sp in &clean.subpaths {
        let pts = shaping::flatten_subpath(sp, FLATTEN_TOLERANCE, budget)?;
        if pts.len() >= 2 {
            parts.push(pts);
        }
    }
    let closed = !clean.subpaths.is_empty() && clean.subpaths.iter().all(|s| s.closed);
    Ok((parts, closed))
}

/// The area between the two rails of a column: both rails as even-odd rings when they are
/// closed (a satin ring), else one ring along rail A and back along rail B (B is reversed
/// first when it was drawn the other way).
fn column_area(a: &Path, b: &Path, budget: &mut usize) -> Result<Vec<Polygon>> {
    let (pa, ca) = rail_points(a, budget)?;
    let (pb, cb) = rail_points(b, budget)?;
    if pa.is_empty() || pb.is_empty() {
        return Ok(Vec::new());
    }
    if ca && cb {
        let rings: Vec<Vec<Point>> = pa.into_iter().chain(pb).filter(|r| r.len() >= 3).collect();
        return Ok(polygons_from_rings(&rings));
    }
    let a: Vec<Point> = pa.concat();
    let mut b: Vec<Point> = pb.concat();
    let (a0, a1, b0, b1) = (a[0], a[a.len() - 1], b[0], b[b.len() - 1]);
    if a0.dist(b1) + a1.dist(b0) < a0.dist(b0) + a1.dist(b1) {
        b.reverse();
    }
    let mut ring = a;
    ring.extend(b.into_iter().rev());
    Ok(polygons_from_rings(&[ring]))
}
