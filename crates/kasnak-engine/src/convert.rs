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
use kasnak_core::{
    Command, FillParams, Object, ObjectId, Path, Point, Result, RunParams, SatinParams, Shape, StitchKind,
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

/// Can `o` be converted? Visible, unlocked, unwarped imported stitches.
pub fn convertible(o: &Object) -> bool {
    o.visible
        && !o.locked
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
            let made: Vec<Object> = found.found.iter().filter_map(|f| object_of(f, o)).collect();
            if made.iter().all(|m| matches!(m.stitch, StitchKind::Imported)) {
                continue;
            }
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

/// A smooth path through `points` (curves where the points follow one).
fn smooth(points: &[Point], closed: bool) -> Option<Path> {
    shaping::simplify(&Path::polyline(points, closed), SMOOTH).ok().filter(|p| !p.is_empty())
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
                angle_deg: *angle_deg,
                // The file's column ends already sit where the thread should end.
                push_comp: Some(0.0),
                ..SatinParams::default()
            }),
        ),
        Found::Fill { outline, angle_deg, spacing, stitch_length } => (
            Shape::Path {
                path: shaping::simplify(&shaping::polygons_to_path(outline), SMOOTH)
                    .ok()
                    .filter(|p| !p.is_empty())?,
            },
            StitchKind::Fill(FillParams {
                angle_deg: *angle_deg,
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
            o.locks = src.locks.clone();
            o.transform = src.transform;
            return Some(o);
        }
    };
    let mut o = Object::new(shape, stitch, src.thread);
    o.transform = src.transform;
    Some(o)
}
