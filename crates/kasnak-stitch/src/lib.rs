//! # kasnak-stitch
//!
//! Stitch generators (owned by the **stitch team**): running / bean, satin (rails and
//! auto from closed shapes), tatami fill with routing, contour / spiral fill, applique,
//! manual and imported stitches, plus underlay, pull compensation, short stitches and
//! long-stitch splitting. See `PLAN.md` §6 and `docs/engine/stitches.md`.
//!
//! ## Frozen public API (do not change signatures without the PM)
//! - [`GenContext`]
//! - [`generate`]
//!
//! ## Pipeline (per object)
//! 1. Shape preparation: apply `object.transform`, flatten Beziers (0.02 mm),
//!    drop non-finite points, close nearly-closed subpaths, reject empty / huge shapes.
//! 2. Resolve parameters: object params → fabric (`spacing × spacing_factor`,
//!    `pull comp + pull_comp_add`) → machine limits.
//! 3. Generate an intermediate plan (needle point paths linked by stitches or jumps, and
//!    stops): underlay first (ending near the top stitches' start), then the top stitches.
//! 4. Convert to commands (`Trim` before jumps ≥ the machine's trim threshold) and
//!    post-process: split stitches > `max_stitch`, merge stitches < `min_stitch` (corners
//!    kept), drop leading / trailing jumps and trims.
//!
//! ## Shape × stitch type matrix
//! | | `Path` closed | `Path` open | `Column` | `Points` | `Stitches` |
//! |---|---|---|---|---|---|
//! | Run | around | along | around the column outline | along | along (per jump-separated chunk) |
//! | Satin | auto columns | centre line, `width` | rails + rungs | centre line | centre line |
//! | Fill / Contour / Applique | area | run fallback | column outline as area | run fallback | run fallback |
//! | Manual | vertices (loop) | vertices | rail vertices | points | positions |
//! | Imported | like Manual | like Manual | like Manual | like Manual | as-is |
//!
//! `Shape::Text` always returns `Error::Unsupported` (the engine expands text first).

mod applique;
mod common;
mod contour;
mod fill;
mod post;
mod run;
mod satin;
mod shape;
mod underlay;

use common::{Env, Link, MAX_POINTS, Plan};
use kasnak_core::{
    CmdKind, Error, FabricProfile, MachineProfile, Object, ObjectStitches, Point, Result, StitchCmd,
    StitchKind,
};
use post::PostMode;
use shape::Geo;

/// Everything a generator needs besides the object itself.
#[derive(Debug, Clone, Copy)]
pub struct GenContext<'a> {
    pub fabric: &'a FabricProfile,
    pub machine: &'a MachineProfile,
}

/// Generate the stitches of one object (underlay + top stitches) in **design coordinates**
/// (the object's `transform` is applied).
///
/// Output rules (see `ObjectStitches`):
/// - only `Stitch`, `Jump`, `Trim` and (applique only) `Stop` commands;
/// - no lock stitches (the planner adds them);
/// - the first command is a `Stitch` at the entry point, the last a `Stitch` at the exit;
/// - honour `object.entry` / `object.exit` when set (where the stitch type allows);
/// - every stitch length within `[machine.min_stitch, machine.max_stitch]` where possible.
///
/// Errors: `Error::Unsupported` for `Shape::Text` (expanded by the engine first);
/// `Error::Invalid` for empty shapes, non-finite transforms, coordinates beyond 10⁶ mm,
/// shapes larger than 10 m, or objects that would need more than 3 million stitches.
pub fn generate(object: &Object, ctx: &GenContext) -> Result<ObjectStitches> {
    let env = Env::new(ctx);
    let geo = shape::prepare(object)?;
    let entry = object.entry.filter(|p| p.is_finite());
    let exit = object.exit.filter(|p| p.is_finite());
    let (plan, mode) = match &object.stitch {
        StitchKind::Run(p) => (run::generate(&geo.as_lines(), p, entry, exit, &env), PostMode::Generated),
        StitchKind::Satin(p) => {
            (satin::generate(&geo, p, &object.underlay, entry, exit, &env)?, PostMode::Generated)
        }
        StitchKind::Fill(p) => {
            (fill::generate(&geo, p, &object.underlay, entry, exit, &env)?, PostMode::Generated)
        }
        StitchKind::Contour(p) => {
            (contour::generate(&geo, p, &object.underlay, entry, exit, &env)?, PostMode::Generated)
        }
        StitchKind::Applique(p) => {
            (applique::generate(&geo, p, &object.underlay, entry, &env)?, PostMode::Generated)
        }
        // Wave K2 (D-45): generators are being added; until then these kinds report a clear
        // error and the object shows as "could not be stitched".
        StitchKind::Stipple(_) | StitchKind::Cross(_) | StitchKind::OpenFill(_) => {
            return Err(kasnak_core::Error::NotImplemented(object.stitch.name()));
        }
        StitchKind::Manual => (manual(&geo), PostMode::Manual),
        StitchKind::Imported => match &geo {
            Geo::Stitches(cmds) => {
                let out = post::finish(cmds.clone(), &env, PostMode::Imported);
                return finish(object, out);
            }
            _ => (manual(&geo), PostMode::Manual),
        },
    };
    if plan.point_count() as f64 > MAX_POINTS {
        return Err(Error::Invalid("object would need too many stitches".into()));
    }
    let cmds = post::finish(plan.to_cmds(env.trim_threshold), &env, mode);
    finish(object, cmds)
}

fn finish(object: &Object, cmds: Vec<StitchCmd>) -> Result<ObjectStitches> {
    if !cmds.iter().any(|c| c.kind == CmdKind::Stitch) {
        return Err(Error::Invalid("no stitches generated".into()));
    }
    Ok(ObjectStitches::new(object.id, cmds))
}

/// Manual stitching: needle points exactly at the shape's points.
fn manual(geo: &Geo) -> Plan {
    let mut plan = Plan::new();
    match geo {
        Geo::Stitches(cmds) => {
            let mut cur: Vec<Point> = Vec::new();
            for c in cmds {
                match c.kind {
                    CmdKind::Stitch => cur.push(c.pos()),
                    _ => {
                        if !cur.is_empty() {
                            plan.push(Link::Jump, std::mem::take(&mut cur));
                        }
                        if c.kind == CmdKind::Jump {
                            cur.push(c.pos());
                        }
                    }
                }
            }
            plan.push(Link::Jump, cur);
        }
        _ => {
            for line in geo.as_lines() {
                let mut pts = line.points.clone();
                if line.closed && pts.len() > 1 {
                    pts.push(pts[0]);
                }
                plan.push(Link::Jump, pts);
            }
        }
    }
    plan
}

#[cfg(test)]
mod tests;
