//! Overlapping / partial appliqué (AP-06): `Engine::batch_applique`.
//!
//! One undo step ("Batch appliqué") over the selected appliqué objects (closed shapes; others
//! in the selection are ignored, at least two are needed):
//!
//! 1. **Overlaps resolved.** In sewing order (later = on top), every piece loses the part that
//!    later pieces cover, keeping [`APPLIQUE_OVERLAP_MM`] under them so no gap opens
//!    (`shaping::divide`, in design mm; the shape is mapped back through the object's transform,
//!    so its settings are unchanged). A piece nothing covers keeps its exact shape; a piece that
//!    is covered completely is left as it is.
//! 2. **Stages batched.** The pieces form one branch unit (`Design::branches`, replacing any
//!    unit they were in). The planner sews such a unit stage by stage — every placement line,
//!    **one** stop, every tack-down, **one** stop, every cover — and drops a lower piece's
//!    cover where an upper piece hides it, so only visible edges are covered (see
//!    `docs/engine/planning.md`). Pieces of different threads are batched per thread; the
//!    planner keeps the batch only when it saves production time.
//!
//! The objects stay ordinary, editable appliqués; removing the unit restores separate sewing.

use crate::{Engine, shaping};
use kasnak_core::{BranchUnit, Command, Design, Error, GroupId, ObjectId, Path, Result, Shape, StitchKind};

/// How far a lower appliqué piece reaches under an upper one (mm).
pub const APPLIQUE_OVERLAP_MM: f64 = 1.0;

/// The batch command for `ids` (see the module docs).
pub(crate) fn batch_applique_command(design: &Design, ids: &[ObjectId]) -> Result<Command> {
    let members: Vec<&kasnak_core::Object> = design
        .objects
        .iter()
        .filter(|o| {
            ids.contains(&o.id)
                && matches!(o.stitch, StitchKind::Applique(_))
                && matches!(&o.shape, Shape::Path { path } if path.is_closed())
        })
        .collect();
    if members.len() < 2 {
        return Err(Error::Invalid("select at least two appliqué objects with closed shapes".into()));
    }
    let paths: Vec<Path> = members
        .iter()
        .map(|o| match &o.shape {
            Shape::Path { path } => path.transform(&o.transform),
            _ => Path::new(),
        })
        .collect();
    let pieces = shaping::divide(&paths, APPLIQUE_OVERLAP_MM)?;
    let mut commands = Vec::new();
    for ((o, piece), original) in members.iter().zip(pieces).zip(&paths) {
        if piece.is_empty() || piece == shaping::sanitize_path(original) {
            continue;
        }
        let Some(inverse) = o.transform.inverse() else { continue };
        let mut updated = (*o).clone();
        updated.shape = Shape::Path { path: piece.transform(&inverse) };
        commands.push(Command::UpdateObject { object: updated });
    }
    let member_ids: Vec<ObjectId> = members.iter().map(|o| o.id).collect();
    let mut branches: Vec<BranchUnit> = design.branches.clone();
    for b in &mut branches {
        b.members.retain(|m| !member_ids.contains(m));
    }
    branches.retain(|b| !b.members.is_empty());
    branches.push(BranchUnit { id: GroupId::new_v4(), members: member_ids, redwork: false });
    commands.push(Command::SetBranches { branches });
    Ok(Command::Batch { commands, label: "Batch appliqué".into() })
}

impl Engine {
    /// Resolve overlapping appliqués and batch their stages (AP-06; see `applique_batch.rs`).
    /// One undo step.
    pub fn batch_applique(&mut self, ids: &[ObjectId]) -> Result<()> {
        let _maths = self.maths();
        let cmd = batch_applique_command(&self.design_arc(), ids)?;
        self.apply(cmd)
    }
}
