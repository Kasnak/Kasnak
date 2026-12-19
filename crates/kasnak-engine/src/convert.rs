//! Stitches to objects (D-118): `Engine::convert_stitches`.
//!
//! Objects imported from a machine file (`Shape::Stitches`, `StitchKind::Imported`) become satin
//! columns, fills and running lines (`kasnak-recognise`) with Kasnak's own parameters, so resizing
//! and other changes recalculate the stitches with correct density. Each original stays in the
//! design, hidden, right before what it became, until the user deletes it; what could not be
//! recognised stays as stitches. Nothing changes until the user asks (D-31).
//!
//! Pure, like "Simplify design": returns the commands (apply them as one batch, one undo step)
//! and what was found.

use crate::{Engine, fabric_of, shaping};
use kasnak_core::fmath::KMath as _;
use kasnak_core::{
    Affine, Command, Connector, FillParams, FunctionPin, Object, ObjectId, Path, Point, Result, RunParams,
    SatinParams, Shape, StitchKind,
};
use kasnak_recognise::{Found, Options, Report, recognise};
use serde::{Deserialize, Serialize};

/// Undo label of the conversion.
pub const CONVERT_STITCHES_LABEL: &str = "Convert to objects";

/// Rails, outlines and lines follow the needle points this closely (mm).
const SMOOTH: f64 = 0.1;

/// What [`Engine::convert_stitches`] would do.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ConvertStitchesResult {
    /// Imported objects that would be converted.
    pub objects: usize,
    /// What was found in them, together.
    pub report: Report,
    /// Apply as one batch; empty when there is nothing to convert.
    pub commands: Vec<Command>,
}

/// Can `o` be converted? Visible, unlocked, unwarped imported stitches that are sewn (not a guide).
pub fn convertible(o: &Object) -> bool {
    o.visible
        && !o.locked
        && !o.guide
        && o.envelope.is_none()
        && matches!(o.stitch, StitchKind::Imported)
        && matches!(o.shape, Shape::Stitches { .. })
}

impl Engine {
    /// The commands that turn imported stitches into objects (`ids` empty = every imported
    /// object that can be converted), and what was found. Changes nothing. An object in which
    /// nothing is recognised is left alone.
    pub fn convert_stitches(&mut self, ids: &[ObjectId]) -> Result<ConvertStitchesResult> {
        let design = self.design_arc();
        let fabric = fabric_of(&design);
        let opts = Options {
            satin_pull: SatinParams::default().pull_comp + fabric.pull_comp_add,
            fill_pull: FillParams::default().pull_comp + fabric.pull_comp_add,
            spacing_factor: fabric.spacing_factor,
        };
        let mut out = ConvertStitchesResult::default();
        // From the last object, so the insert positions of earlier ones stay valid.
        for (index, o) in design.objects.iter().enumerate().rev() {
            if !convertible(o) || !(ids.is_empty() || ids.contains(&o.id)) {
                continue;
            }
            let Shape::Stitches { stitches } = &o.shape else { continue };
            let found = recognise(stitches, &opts);
            // Nothing may be lost: an object that cannot take every piece is left as it is.
            let Some(mut made) = found
                .found
                .iter()
                .zip(&found.cut_after)
                .map(|(f, &cut)| {
                    // Where the file cut the thread, Kasnak cuts too (not a travel run it might choose).
                    object_of(f, o).map(|mut m| {
                        if cut {
                            m.connector = Connector::Trim;
                        }
                        m
                    })
                })
                .collect::<Option<Vec<Object>>>()
            else {
                continue;
            };
            if made.iter().all(|m| matches!(m.stitch, StitchKind::Imported)) {
                continue;
            }
            give_pins(&mut made, &o.pins);
            out.objects += 1;
            out.report += found.report;
            let mut original = o.clone();
            original.visible = false;
            out.commands.push(Command::UpdateObject { object: original });
            out.commands.extend(
                made.into_iter()
                    .enumerate()
                    .map(|(k, object)| Command::AddObject { object, index: Some(index + 1 + k) }),
            );
        }
        Ok(out)
    }
}

/// A smooth path through `points` (curves where the points follow one); the points as they are
/// when that fails (too many points, a ring without area).
fn smooth(points: &[Point], closed: bool) -> Option<Path> {
    let raw = Path::polyline(points, closed);
    shaping::simplify(&raw, SMOOTH)
        .ok()
        .filter(|p| !p.is_empty())
        .or_else(|| (points.len() >= 2).then_some(raw))
}

/// An angle measured in the stitches' own coordinates, as Kasnak reads it: after `t` (degrees,
/// in (-90, 90]).
fn turned(deg: f64, t: &Affine) -> f64 {
    let v = t.apply_vector(Point::new(deg.to_radians().k_cos(), deg.to_radians().k_sin()));
    let mut d = v.y.k_atan2(v.x).to_degrees();
    if d > 90.0 {
        d -= 180.0;
    } else if d <= -90.0 {
        d += 180.0;
    }
    (d * 10.0).round() / 10.0
}

/// Each pin of the original goes to the new object whose stitching it lies nearest to.
fn give_pins(made: &mut [Object], pins: &[FunctionPin]) {
    for pin in pins {
        let near =
            made.iter().enumerate().map(|(k, o)| (k, distance(o, pin.at))).min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((k, _)) = near {
            made[k].pins.push(pin.clone());
        }
    }
}

/// Distance (design coordinates) from `p` to the nearest point of `o`'s shape.
fn distance(o: &Object, p: Point) -> f64 {
    let points: Vec<Point> = match &o.shape {
        Shape::Stitches { stitches } => stitches.iter().map(|c| c.pos()).collect(),
        Shape::Path { path } => path.flatten(0.1).into_iter().flat_map(|l| l.points).collect(),
        Shape::Column { rail_a, rail_b, .. } => {
            [rail_a, rail_b].iter().flat_map(|r| r.flatten(0.1)).flat_map(|l| l.points).collect()
        }
        _ => Vec::new(),
    };
    points.into_iter().map(|q| o.transform.apply(q).dist(p)).fold(f64::INFINITY, f64::min)
}

/// The object for one thing found in `src`'s stitches (same thread and transform).
fn object_of(f: &Found, src: &Object) -> Option<Object> {
    let (shape, stitch) = match f {
        Found::Satin { rail_a, rail_b, rungs, spacing, angle_deg } => (
            Shape::Column {
                rail_a: smooth(rail_a, false)?,
                rail_b: smooth(rail_b, false)?,
                rungs: rungs.clone(),
            },
            StitchKind::Satin(SatinParams {
                spacing: *spacing,
                auto_spacing: false,
                // The rungs say which way rail B runs.
                centre_line: rungs.len() >= 2,
                angle_deg: angle_deg.map(|a| turned(a, &src.transform)),
                // The file's column ends already sit where the thread should end.
                push_comp: Some(0.0),
                ..SatinParams::default()
            }),
        ),
        Found::Fill { outline, angle_deg, spacing, stitch_length } => (
            Shape::Path {
                path: {
                    let raw = shaping::polygons_to_path(outline);
                    shaping::simplify(&raw, SMOOTH).ok().filter(|p| !p.is_empty()).unwrap_or(raw)
                },
            },
            StitchKind::Fill(FillParams {
                angle_deg: turned(*angle_deg, &src.transform),
                spacing: *spacing,
                stitch_length: *stitch_length,
                ..FillParams::default()
            }),
        ),
        Found::Run { path, closed, length, repeats } => (
            Shape::Path { path: smooth(path, *closed)? },
            StitchKind::Run(RunParams { length: *length, repeats: *repeats, ..RunParams::default() }),
        ),
        Found::Stitches { stitches } => {
            let mut o =
                Object::new(Shape::Stitches { stitches: stitches.clone() }, StitchKind::Imported, src.thread)
                    .with_name(src.name.clone());
            // Kasnak ties these off and cuts after them, as it does for every object it sews.
            o.transform = src.transform;
            return Some(o);
        }
    };
    if shape_is_empty(&shape) {
        return None;
    }
    let mut o = Object::new(shape, stitch, src.thread);
    o.transform = src.transform;
    Some(o)
}

fn shape_is_empty(shape: &Shape) -> bool {
    match shape {
        Shape::Path { path } => path.is_empty(),
        Shape::Column { rail_a, rail_b, .. } => rail_a.is_empty() || rail_b.is_empty(),
        _ => false,
    }
}
