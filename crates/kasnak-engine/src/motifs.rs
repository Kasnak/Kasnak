//! Motifs (OS-09, FS-07, FS-10, D-60): the built-in library and "save as motif".
//!
//! - [`Engine::builtin_motifs`] lists the original built-in motifs and fill patterns of
//!   `kasnak-stitch` (ids `"builtin:…"`), for pickers.
//! - [`Engine::motif_from_object`] turns an object's drawing into a new design motif (unit box,
//!   see `kasnak_stitch::motif_from_object`) with a fresh id `motif-<32 hex>` and the object's
//!   name. It is **not** applied: the caller adds it with `Command::SetMotifs` (one undo step)
//!   once the user confirms.

use crate::Engine;
use kasnak_core::{Error, Motif, MotifKind, ObjectId, Result};

/// Prefix of the ids of motifs made from objects.
pub const MOTIF_ID_PREFIX: &str = "motif-";

impl Engine {
    /// The built-in motifs and fill patterns (ids `"builtin:…"`; `MotifInfo` in
    /// `@kasnak/engine-api`, same JSON as `Motif`).
    pub fn builtin_motifs() -> Vec<Motif> {
        kasnak_stitch::builtin_motifs()
    }

    /// A new motif (kind `Motif`) from the drawing of object `id`, named after the object, with
    /// a fresh id `motif-<32 hex>`. Nothing changes in the design. Errors: unknown id, or an
    /// object without a usable drawing (from `kasnak_stitch::motif_from_object`).
    pub fn motif_from_object(&self, id: ObjectId) -> Result<Motif> {
        let _maths = self.maths();
        let object = self.design.object(id).ok_or_else(|| Error::Invalid(format!("no object {id}")))?;
        let new_id = format!("{MOTIF_ID_PREFIX}{}", ObjectId::new_v4().as_simple());
        kasnak_stitch::motif_from_object(object, MotifKind::Motif, &new_id, &object.name)
    }
}
