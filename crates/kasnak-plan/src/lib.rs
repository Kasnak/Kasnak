//! # kasnak-plan
//!
//! Design-level planning (owned by the **engine team**): connects per-object stitches in
//! sewing order with direct stitches / travel runs / jumps / trims, adds lock stitches, emits
//! color changes and stops, and proposes an automatic sewing order. See `PLAN.md` §6.8–6.10
//! and `docs/engine/planning.md`.
//!
//! ## Frozen public API (do not change signatures without the PM)
//! - [`PlanContext`], [`plan`], [`auto_sequence`]
//!
//! ## Planning rules (summary)
//! - Same thread, gap ≤ [`DIRECT_STITCH_MAX`] (1 mm): direct stitch.
//! - Same thread, gap ≤ `design.settings.travel_threshold`: travel run (stitches ≤
//!   [`travel_length`], i.e. `design.settings.travel_length` clamped to the machine; default
//!   [`TRAVEL_STITCH_MAX`]).
//! - Per-object connectors (SQ-06, `Object::connector`): `Trim` always ties off and trims,
//!   `Travel` never trims (hidden run where possible, else a visible straight run), `Stop` ties
//!   off and pauses (`Stop`, not a colour change); a thread change overrides them. Reordering
//!   within colour blocks keeps the successor of an object with an explicit connector.
//! - Start / end anchors (SQ-11, `design.settings.{start, end}`): a move from a start point to
//!   the first stitch, and a move back to the hoop centre or a point after the final trim.
//! - Locks (D-48): `back_and_forth`, `triangle`, `run_back` (steps along the path and back over
//!   the same holes); the tie-off may have its own shape (`LockSettings::tie_off_settings`).
//! - Designs that leave all of these at their defaults plan bit for bit as before (D-45).
//! - Otherwise a jump; when the gap ≥ the trim threshold ([`trim_threshold`]) the thread is
//!   tied off and trimmed (trim only if the machine has a trimmer) and the next object starts
//!   with a tie-in.
//! - Thread change: tie-off, trim (trimmer only), `ColorChange`, jump, tie-in. `Stop` is never
//!   used for thread changes; generator `Stop`s (applique) are kept with tie-off / trim before
//!   and tie-in after.
//! - Open running-stitch objects without pinned entry/exit are reversed when that shortens
//!   the connections (same needle holes, same look).
//! - Output never contains non-finite positions, zero-length stitches or zero-length jumps;
//!   long jumps are left to the format writers (`MachineProfile::max_jump`).
//!
//! ## Limits
//! Short travel runs (≤ the travel threshold) are straight lines; longer ones are routed only
//! through areas sewn later or in the current colour block (`route.rs`). The auto-sequencer's
//! overlap test is conservative (shared 0.5 mm grid cells), so adjacent objects whose stitches
//! touch keep their relative order.
//!
//! ## Wave K5 (D-58, D-61)
//! - **Basting** (HO-10, `settings.basting`, single-hoop designs): a rounded rectangle
//!   `basting_margin` mm around the needle drops, inside the hoop, sewn first in its own colour
//!   block (`first`) or followed by a stop (`before_first_stop`); see `extras.rs`.
//! - **Extras** for multi-hoop export ([`plan_with_extras`]): registration marks before / after
//!   the objects and a per-hooping basting run.
//! - **Function pins** (SM-03, `Object::pins`): trims, stops and tie-offs after the needle drop
//!   nearest each pin (`pins.rs`).
//! - **Branch units** (SQ-09, SQ-10, `Design::branches`): members sew as one routed unit;
//!   redwork units become one closed route (`units.rs`). A unit plan is kept only when it has
//!   no more trims than planning the members separately.
//! - Designs without these features plan bit for bit as before (D-45).
//!
//! ## Defaults v5 (D-67): no thread left lying, travel out of sight
//! Designs with `settings.defaults_version` ≥ 5 (all new designs); older designs plan bit for
//! bit as before. Every same-thread connection without an explicit connector — between objects
//! and every plain jump inside an object (imported stitches excepted) — is one of:
//! 1. a **direct stitch** when the gap is at most [`DIRECT_STITCH_MAX`];
//! 2. **hidden travel**: a path under stitching sewn *after* it — inside the part or object about
//!    to be sewn, or under later stitching (any thread) — staying a cell (0.5 mm) inside the colour
//!    block's stitched area. Coverage is tracked per needle drop, not per object, so travel never
//!    counts stitching already sewn as cover; at most 2 × `travel_threshold` mm of the path may lie
//!    on stitching of the block already sewn (the least exposed path is preferred). Detours up to
//!    [`V5_ROUTE_MM`] mm and [`V5_DETOUR`] × the straight distance;
//! 3. a **locked travel stitch** (tie-off, straight travel, tie-in) when there is no hidden way and
//!    the gap is at most `travel_threshold` or shorter than the trim threshold (too short to cut);
//! 4. otherwise a **locked cut** (tie-off, trim, jump, tie-in; without a trimmer the locked jump is
//!    cut by hand).
//!
//! So no jump is ever left uncut and unlocked on the fabric. `travel_threshold` keeps its meaning
//! (the longest connection sewn across the cloth instead of cut); what changes is that such a
//! travel is tried hidden first and, when it shows, is locked on both sides, and that short
//! generator jumps inside objects follow the same rules instead of staying uncut.
//!
//! ## Defaults v6: travel shows only when it is short
//! Designs with `settings.defaults_version` ≥ 6; older designs plan bit for bit as before. The
//! rules of v5 stay, with three changes to hidden travel (step 2):
//! - at most 1.25 × `travel_threshold` of a hidden path may show (v5: 2 ×), on stitching of any
//!   colour sewn before it (v5 allowed the same: its block test compared an item index with
//!   sewing positions); the rest runs under stitching still to come;
//! - the cover grid has 0.25 mm cells and marks the cells a thread lies on, so travel also hides
//!   under narrow satins;
//! - when the grid has no way, travel may run along run lines of the block and of later blocks
//!   (`units::LineGraph`): under a line still to be sewn, or doubling a line of the same thread.
//!
//! Short straight travel (step 3) and cuts (step 4) are unchanged. Auto-digitize also pins the
//! entry / exit of neighbouring fills and satins of one thread where they come closest
//! (`kasnak-engine`), so many joins become direct stitches.
//!
//! ## Defaults v6: colour grouping
//! When `settings.groups_colors()` (defaults 6 unless "sew exactly as listed",
//! `settings.sew_as_listed`), [`plan`] and [`color_blocks`] first join same-thread colour blocks
//! where layering allows (`sequence::group_colors`): an object never moves past an earlier one it
//! overlaps or one of its own thread, objects with explicit connectors or pins stay in place, and
//! the listed order is kept unless a colour change is saved. Older designs plan as before.

mod extras;
mod field;
mod locks;
mod pins;
mod planner;
mod prepare;
mod route;
mod sequence;
mod units;

use kasnak_core::{Design, FabricProfile, MachineProfile, ObjectId, ObjectStitches, Result, StitchPattern};

pub use extras::{
    BASTING_FIELD_CLEARANCE, BASTING_MAX_RADIUS, BASTING_STITCH, BastingRun, MARK_ARM, MARK_STITCH,
    PlanExtras, basting_ring, crosshair,
};
pub use field::Field;
pub use planner::{
    DIRECT_STITCH_MAX, PlanOptions, TRAVEL_STITCH_MAX, color_blocks, travel_length, travel_threshold,
    trim_threshold,
};
pub use planner::{UNIT_DETOUR, UNIT_ROUTE_MM};
pub use route::{MAX_DETOUR, MAX_ROUTE_MM, MAX_STRAIGHT_MM, V5_DETOUR, V5_ROUTE_MM};
pub use units::{JOIN_MM, RUN_ROUTE_DETOUR, RUN_ROUTE_MAX_MM};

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
/// one thread per color block (consecutive objects with the same thread share a block), and
/// the stream ends with `End` (empty input gives an empty pattern).
pub fn plan(design: &Design, objects: &[&ObjectStitches], ctx: &PlanContext) -> Result<StitchPattern> {
    planner::plan_impl(design, objects, ctx, &PlanOptions::for_design(design), None)
}

/// [`plan`] with explicit options (hidden travel routing, reordering within color blocks).
pub fn plan_with(
    design: &Design,
    objects: &[&ObjectStitches],
    ctx: &PlanContext,
    options: &PlanOptions,
) -> Result<StitchPattern> {
    planner::plan_impl(design, objects, ctx, options, None)
}

/// [`plan_with`] with planner-made runs (multi-hoop export, D-58): registration marks before
/// and after the objects and a basting run. The design's own `settings.basting` is not used
/// (the extras decide); empty extras plan exactly as [`plan_with`] without basting.
pub fn plan_with_extras(
    design: &Design,
    objects: &[&ObjectStitches],
    ctx: &PlanContext,
    options: &PlanOptions,
    extras: &PlanExtras,
) -> Result<StitchPattern> {
    planner::plan_impl(design, objects, ctx, options, Some(extras))
}

/// Propose a sewing order that minimises color changes and travel while respecting layering.
/// Returns all object ids of `design` in the proposed order. Objects that are invisible or
/// have no entry in `objects` keep their index; only the others are permuted.
pub fn auto_sequence(design: &Design, objects: &[&ObjectStitches]) -> Vec<ObjectId> {
    sequence::auto_sequence_impl(design, objects)
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_k2;
#[cfg(test)]
mod tests_k5;
#[cfg(test)]
mod tests_v5;
#[cfg(test)]
mod tests_v6;
