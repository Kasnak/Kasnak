//! # kasnak-plan
//!
//! Design-level planning (owned by the **engine team**): connects per-object stitches in
//! sewing order with travel runs / jumps / trims, adds lock stitches, emits color changes
//! and stops, and proposes an automatic sewing order. See `PLAN.md` §6.8–6.10.
//!
//! ## Frozen public API (do not change signatures without the PM)
//! - [`PlanContext`], [`plan`], [`auto_sequence`]

use kasnak_core::{
    CmdKind, Design, FabricProfile, MachineProfile, ObjectId, ObjectStitches, Result, StitchCmd,
    StitchPattern,
};

/// Inputs for planning besides the design.
#[derive(Debug, Clone, Copy)]
pub struct PlanContext<'a> {
    pub machine: &'a MachineProfile,
    pub fabric: &'a FabricProfile,
}

/// Build the final stitch stream.
///
/// `objects[i]` are the generated stitches of the *visible* objects of `design`, in sewing
/// order (`objects[i].object` identifies the object). The result's `threads` list contains
/// one thread per color block.
pub fn plan(design: &Design, objects: &[&ObjectStitches], ctx: &PlanContext) -> Result<StitchPattern> {
    // PLACEHOLDER (PM skeleton): jump between objects, color change on thread change.
    let _ = ctx;
    let mut commands = Vec::new();
    let mut threads = Vec::new();
    let mut current: Option<usize> = None;
    for os in objects {
        let Some(obj) = design.object(os.object) else { continue };
        if os.is_empty() {
            continue;
        }
        if current != Some(obj.thread) {
            if current.is_some() {
                let last = commands.last().copied().unwrap_or(StitchCmd::new(0.0, 0.0, CmdKind::Stitch));
                commands.push(StitchCmd::new(last.x, last.y, CmdKind::Trim));
                commands.push(StitchCmd::new(last.x, last.y, CmdKind::ColorChange));
            }
            threads.push(design.thread_of(obj));
            current = Some(obj.thread);
        }
        if let Some(entry) = os.entry() {
            commands.push(StitchCmd::jump(entry));
        }
        commands.extend(os.stitches.iter().copied());
    }
    if let Some(last) = commands.last().copied() {
        commands.push(StitchCmd::new(last.x, last.y, CmdKind::End));
    }
    Ok(StitchPattern { commands, threads, name: design.meta.name.clone() })
}

/// Propose a sewing order that minimises color changes and travel while respecting layering.
/// Returns all object ids in the proposed order.
pub fn auto_sequence(design: &Design, objects: &[&ObjectStitches]) -> Vec<ObjectId> {
    // PLACEHOLDER: keep the current order.
    let _ = objects;
    design.objects.iter().map(|o| o.id).collect()
}
