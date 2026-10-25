//! Envelopes for any object (LT-11, AR-21, D-54).
//!
//! `Object::envelope` maps the shape's bounding box (its **frame**, in shape coordinates,
//! before `transform`) onto the area between two cubic Bézier curves. The warp itself is
//! `kasnak_geom::warp`; this module decides what is warped:
//!
//! - **paths** — every subpath, curves and straight lines subdivided adaptively so they bend
//!   smoothly (0.05 mm in design units: the tolerance is divided by the transform's largest
//!   stretch);
//! - **columns** — both rails and the rungs' end points;
//! - **points** and **imported stitches** — every needle position (stitches stay straight
//!   between them, as threads do);
//! - **text** — after expansion: every glyph, border and shadow object, all with one frame
//!   (the bounds of all expanded glyph shapes), so letters bend along the envelope;
//! - shape-coordinate stitch data: angle lines, and the fill's radial centre, guide curves,
//!   stamps and split lines.
//!
//! The frame of a shape is the bounds of its outline flattened at [`FRAME_TOLERANCE`]
//! (paths: all subpaths; columns: both rails and the rungs; points / stitches: the positions;
//! text: all expanded glyph shapes). The warp happens before stitch generation, so outlines,
//! hit tests, bounds and stitches all show the warped shape. An identity envelope (or
//! `None`) changes nothing — the object is used as it is, bit for bit.

use kasnak_core::{Error, Object, Path, Point, Rect, Result, Shape, StitchCmd, StitchKind};
use kasnak_geom::warp::{EnvelopeMap, WARP_TOLERANCE_MM, is_identity};
use std::borrow::Cow;

/// Flattening tolerance of the frame computation (mm, shape units).
pub const FRAME_TOLERANCE: f64 = 0.01;

/// Does `o` have an envelope that changes its shape (not `None`, not the identity)?
pub(crate) fn warps(o: &Object) -> bool {
    o.envelope.as_ref().is_some_and(|e| !is_identity(&e.top, &e.bottom))
}

/// Largest stretch of the object's transform (its largest singular value).
fn max_stretch(o: &Object) -> f64 {
    let [a, b, c, d, _, _] = o.transform.0;
    let sum = a * a + b * b + c * c + d * d;
    let det = a * d - b * c;
    let s = ((sum + (sum * sum - 4.0 * det * det).max(0.0).sqrt()) * 0.5).sqrt();
    if s.is_finite() { s } else { 0.0 }
}

/// Warp tolerance in the object's shape units (0.05 mm after the transform).
pub(crate) fn tolerance(o: &Object) -> f64 {
    let s = max_stretch(o);
    if s > 1e-9 { WARP_TOLERANCE_MM / s } else { WARP_TOLERANCE_MM }
}

fn include_path(r: &mut Rect, path: &Path) {
    for line in path.flatten(FRAME_TOLERANCE) {
        for p in line.points {
            if p.is_finite() {
                r.include(p);
            }
        }
    }
}

/// Frame of a shape (shape coordinates; empty for text, whose frame comes from its glyphs).
pub fn shape_frame(shape: &Shape) -> Rect {
    let mut r = Rect::EMPTY;
    match shape {
        Shape::Path { path } => include_path(&mut r, path),
        Shape::Column { rail_a, rail_b, rungs } => {
            include_path(&mut r, rail_a);
            include_path(&mut r, rail_b);
            for p in rungs.iter().flatten().filter(|p| p.is_finite()) {
                r.include(*p);
            }
        }
        Shape::Points { points } => {
            for p in points.iter().filter(|p| p.is_finite()) {
                r.include(*p);
            }
        }
        Shape::Stitches { stitches } => {
            for c in stitches.iter().filter(|c| c.x.is_finite() && c.y.is_finite()) {
                r.include(c.pos());
            }
        }
        Shape::Text(_) => {}
    }
    r
}

/// The envelope map of `o` on `frame`: `Ok(None)` when nothing is warped (no envelope, the
/// identity, or a frame without area or length), an error for unusable control points.
fn map_of(o: &Object, frame: Rect) -> Result<Option<EnvelopeMap>> {
    let Some(env) = o.envelope.as_ref().filter(|e| !is_identity(&e.top, &e.bottom)) else {
        return Ok(None);
    };
    if !env.top.iter().chain(&env.bottom).all(|p| p.is_finite()) {
        return Err(Error::Invalid("the envelope has control points that are not numbers".into()));
    }
    Ok(EnvelopeMap::new(env.top, env.bottom, frame))
}

fn warp_point(m: &EnvelopeMap, p: Point) -> Point {
    if p.is_finite() { m.apply(p) } else { p }
}

/// `shape` warped by `m` (text is returned unchanged).
fn warp_shape(shape: &Shape, m: &EnvelopeMap, tol: f64) -> Shape {
    match shape {
        Shape::Path { path } => Shape::Path { path: m.warp_path(path, tol) },
        Shape::Column { rail_a, rail_b, rungs } => Shape::Column {
            rail_a: m.warp_path(rail_a, tol),
            rail_b: m.warp_path(rail_b, tol),
            rungs: rungs.iter().map(|r| [warp_point(m, r[0]), warp_point(m, r[1])]).collect(),
        },
        Shape::Points { points } => {
            Shape::Points { points: points.iter().map(|p| warp_point(m, *p)).collect() }
        }
        Shape::Stitches { stitches } => Shape::Stitches {
            stitches: stitches
                .iter()
                .map(|c| {
                    let p = warp_point(m, c.pos());
                    StitchCmd::new(p.x, p.y, c.kind)
                })
                .collect(),
        },
        Shape::Text(spec) => Shape::Text(spec.clone()),
    }
}

/// Warp the object's shape-coordinate data besides the shape: angle lines and fill guides.
fn warp_extras(o: &mut Object, m: &EnvelopeMap, tol: f64) {
    for l in &mut o.angle_lines {
        *l = [warp_point(m, l[0]), warp_point(m, l[1])];
    }
    if let StitchKind::Fill(f) = &mut o.stitch {
        if let Some(c) = &mut f.radial_centre {
            *c = warp_point(m, *c);
        }
        for p in f.guide_curves.iter_mut().chain(&mut f.stamps).chain(&mut f.split_lines) {
            *p = m.warp_path(p, tol);
        }
    }
}

/// `o` with its envelope applied to the shape and removed (`envelope = None`); `None` when
/// nothing is warped. Text objects are not warped here (their glyphs are, see
/// [`warp_glyphs`]).
pub(crate) fn warped(o: &Object) -> Result<Option<Object>> {
    if !warps(o) || matches!(o.shape, Shape::Text(_)) {
        return Ok(None);
    }
    let Some(m) = map_of(o, shape_frame(&o.shape))? else { return Ok(None) };
    let tol = tolerance(o);
    let mut out = o.clone();
    out.shape = warp_shape(&o.shape, &m, tol);
    warp_extras(&mut out, &m, tol);
    out.envelope = None;
    Ok(Some(out))
}

/// The object as it is sewn: warped by its envelope when it has one (text: unchanged).
pub(crate) fn effective(o: &Object) -> Result<Cow<'_, Object>> {
    Ok(match warped(o)? {
        Some(w) => Cow::Owned(w),
        None => Cow::Borrowed(o),
    })
}

/// Warp the expanded glyph objects of text object `text` (all in the text's local
/// coordinates) with the text's envelope. The frame is the bounds of all glyph shapes.
pub(crate) fn warp_glyphs(text: &Object, glyphs: &mut [Object]) -> Result<()> {
    let Some(m) = glyph_map(text, glyphs)? else { return Ok(()) };
    let tol = tolerance(text);
    for g in glyphs.iter_mut() {
        g.shape = warp_shape(&g.shape, &m, tol);
        warp_extras(g, &m, tol);
        g.envelope = None;
    }
    Ok(())
}

/// The envelope map of text object `text` over its expanded (unwarped) `glyphs`: the frame is
/// the bounds of all glyph shapes. `None` when nothing is warped.
pub(crate) fn glyph_map(text: &Object, glyphs: &[Object]) -> Result<Option<EnvelopeMap>> {
    if !warps(text) || glyphs.is_empty() {
        return Ok(None);
    }
    let mut frame = Rect::EMPTY;
    for g in glyphs {
        frame = frame.union(&shape_frame(&g.shape));
    }
    map_of(text, frame)
}

#[cfg(test)]
mod tests {
    use super::*;
    use kasnak_core::{Affine, Envelope, RunParams, StitchKind};

    fn arch() -> Envelope {
        Envelope {
            top: [
                Point::new(0.0, 0.0),
                Point::new(1.0 / 3.0, -0.5),
                Point::new(2.0 / 3.0, -0.5),
                Point::new(1.0, 0.0),
            ],
            bottom: [
                Point::new(0.0, 1.0),
                Point::new(1.0 / 3.0, 0.5),
                Point::new(2.0 / 3.0, 0.5),
                Point::new(1.0, 1.0),
            ],
            preset: "arch_up".into(),
        }
    }

    #[test]
    fn identity_and_none_leave_the_object_alone() {
        let mut o = Object::new(
            Shape::Path { path: Path::rect(0.0, 0.0, 10.0, 5.0) },
            StitchKind::Run(RunParams::default()),
            0,
        );
        assert!(matches!(effective(&o).unwrap(), Cow::Borrowed(_)));
        o.envelope = Some(Envelope::default());
        assert!(!warps(&o));
        assert!(matches!(effective(&o).unwrap(), Cow::Borrowed(_)));
        o.envelope = Some(arch());
        assert!(warps(&o));
        let w = effective(&o).unwrap();
        assert!(w.envelope.is_none());
        assert_ne!(w.shape, o.shape);
    }

    #[test]
    fn every_shape_kind_is_warped() {
        let env = Some(arch());
        let shapes = [
            Shape::Column {
                rail_a: Path::polyline(&[Point::new(0.0, 0.0), Point::new(20.0, 0.0)], false),
                rail_b: Path::polyline(&[Point::new(0.0, 4.0), Point::new(20.0, 4.0)], false),
                rungs: vec![[Point::new(10.0, 0.0), Point::new(10.0, 4.0)]],
            },
            Shape::Points {
                points: vec![Point::new(0.0, 0.0), Point::new(10.0, 0.0), Point::new(20.0, 4.0)],
            },
            Shape::Stitches {
                stitches: vec![
                    StitchCmd::stitch(Point::new(0.0, 0.0)),
                    StitchCmd::stitch(Point::new(10.0, 0.0)),
                    StitchCmd::stitch(Point::new(20.0, 4.0)),
                ],
            },
        ];
        for shape in shapes {
            let mut o = Object::new(shape, StitchKind::Run(RunParams::default()), 0);
            o.envelope = env.clone();
            let w = warped(&o).unwrap().expect("warped");
            // The middle top point rises (arch).
            let frame = shape_frame(&w.shape);
            assert!(frame.min.y < -0.5, "{:?}", w.shape);
        }
    }

    #[test]
    fn tolerance_follows_the_transform() {
        let mut o = Object::new(Shape::Points { points: vec![] }, StitchKind::Run(RunParams::default()), 0);
        assert!((tolerance(&o) - WARP_TOLERANCE_MM).abs() < 1e-12);
        o.transform = Affine::scale(4.0, 4.0);
        assert!(tolerance(&o) < WARP_TOLERANCE_MM / 2.0);
    }

    #[test]
    fn bad_control_points_are_an_error() {
        let mut o = Object::new(
            Shape::Path { path: Path::rect(0.0, 0.0, 10.0, 5.0) },
            StitchKind::Run(RunParams::default()),
            0,
        );
        let mut e = arch();
        e.top[1].y = f64::INFINITY;
        o.envelope = Some(e);
        assert!(warped(&o).is_err());
    }
}
