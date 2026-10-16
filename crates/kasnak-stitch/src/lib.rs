//! # kasnak-stitch
//!
//! Stitch generators (owned by the **stitch team**): running / bean, satin (rails and
//! auto from closed shapes), tatami fill with routing, contour / spiral fill, applique,
//! manual and imported stitches, plus underlay, pull compensation, short stitches and
//! long-stitch splitting. See `PLAN.md` §6.
//!
//! ## Frozen public API (do not change signatures without the PM)
//! - [`GenContext`]
//! - [`generate`]

use kasnak_core::{
    CmdKind, FabricProfile, MachineProfile, Object, ObjectStitches, Result, Shape, StitchCmd,
    StitchKind,
};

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
/// - only `Stitch`, `Jump` and `Trim` commands;
/// - no lock stitches (the planner adds them);
/// - honour `object.entry` / `object.exit` when set;
/// - every stitch length within `[machine.min_stitch, machine.max_stitch]` where possible.
///
/// `Shape::Text` objects are expanded by the engine (via `kasnak-text`) before calling this;
/// passing one here returns `Error::Unsupported`.
pub fn generate(object: &Object, ctx: &GenContext) -> Result<ObjectStitches> {
    // PLACEHOLDER (PM skeleton): naive running stitch along the outline so the rest of the
    // system has something to show. The stitch team replaces this.
    let _ = ctx;
    let mut out = Vec::new();
    match &object.shape {
        Shape::Path { path } => {
            for poly in path.transform(&object.transform).flatten(0.05) {
                let mut pts = poly.points.clone();
                if poly.closed && !pts.is_empty() {
                    pts.push(pts[0]);
                }
                let mut first = true;
                for w in pts.windows(2) {
                    let (a, b) = (w[0], w[1]);
                    if first {
                        out.push(StitchCmd::stitch(a));
                        first = false;
                    }
                    let n = (a.dist(b) / 2.5).ceil().max(1.0) as usize;
                    for i in 1..=n {
                        out.push(StitchCmd::stitch(a.lerp(b, i as f64 / n as f64)));
                    }
                }
            }
        }
        Shape::Points { points } => {
            out.extend(points.iter().map(|p| StitchCmd::stitch(object.transform.apply(*p))));
        }
        Shape::Stitches { stitches } => {
            out.extend(stitches.iter().filter(|c| matches!(c.kind, CmdKind::Stitch | CmdKind::Jump | CmdKind::Trim)).map(|c| {
                let p = object.transform.apply(c.pos());
                StitchCmd::new(p.x, p.y, c.kind)
            }));
        }
        Shape::Column { rail_a, rail_b, .. } => {
            let a = rail_a.transform(&object.transform).flatten(0.05);
            let b = rail_b.transform(&object.transform).flatten(0.05);
            if let (Some(a), Some(b)) = (a.first(), b.first()) {
                let n = a.points.len().min(b.points.len());
                for i in 0..n {
                    out.push(StitchCmd::stitch(a.points[i]));
                    out.push(StitchCmd::stitch(b.points[i]));
                }
            }
        }
        Shape::Text(_) => {
            return Err(kasnak_core::Error::Unsupported("text must be expanded by the engine".into()));
        }
    }
    let _ = matches!(object.stitch, StitchKind::Run(_));
    Ok(ObjectStitches::new(object.id, out))
}
