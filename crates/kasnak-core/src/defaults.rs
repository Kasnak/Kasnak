//! Built-in defaults: palette, machine profiles and fabric profiles.
//!
//! Values are starting points (PLAN.md §6, §7.3, §12.2) and will be tuned with sew-outs.
//! Hoop sizes are common nominal sewing-field sizes; verify against machine manuals.

use crate::profile::{FabricProfile, MachineProfile, UnderlayStrength};
use crate::thread::{Rgb, Thread};
use std::sync::OnceLock;

/// Version of the generation defaults (PLAN.md D-31). Bump when tuning changes how existing
/// designs would sew; designs record the version they were made with
/// (`DesignSettings::defaults_version`) so engines can keep old designs stable.
pub const DEFAULTS_VERSION: u32 = 10;

/// First defaults version whose objects remove the stitching hidden under objects sewn later
/// unless they say otherwise (`Object::removes_overlaps`, `Object::skips_hidden_edge_run`).
pub const HIDDEN_STITCHING_VERSION: u32 = 6;

// Version history:
// 1 — first defaults (D-31).
// 2 — wave K2 (D-45): new satin objects use automatic spacing and automatic push
//     compensation. Older designs keep their saved values (fields missing in old files load
//     with the old behaviour), so they sew exactly as before. Generators also tune split satin,
//     short stitches, underlay, travel and locks for version 2 (D-48).
// 3 — wave K4 (D-62): TrueType / OpenType lettering sews as satin columns split along the
//     letter skeleton instead of fills (LT-24). Older designs keep their lettering until the
//     user updates them (D-53).
// 4 — K4/K5 benchmark (D-64): lettering quality to the reference — run lettering returns along
//     its strokes instead of jumping between letters, hollow-outline (double-pass) lettering for
//     every font, fewer cuts inside script letters. Older designs keep their lettering until the
//     user updates them (D-53).
// 5 — Wave Z connectors (D-67): no thread left lying and travel out of sight. Every jump that
//     is not cut is sewn: a direct stitch up to 1 mm, hidden travel under stitching sewn after it
//     (inside the part about to be sewn or under later stitching), else a travel stitch locked on
//     both sides when the gap is too short to cut, else a locked cut. Older designs plan as before.
// 6 — travel out of sight on busy designs: at most 1.25 × the travel threshold of a hidden travel
//     may show (was 2 ×), travel also hides under narrow satins and along run lines still to be
//     sewn, otherwise the thread is cut; auto-digitize pins the entry / exit of neighbouring
//     objects of one thread where they meet. Older designs plan as before.
//     Also in 6 — hidden stitching (owner rule, no spot over 6 thread layers): an object that does not set
//     `remove_overlaps` / `skip_hidden_edge_run` loses its stitching (and its fill's edge run)
//     under objects sewn later, whatever made it (drawn, imported, AI tools, auto-digitize);
//     shading (gradient density, two-colour blends) stays whole and shows through; scraps left by
//     the cut under 1.5 mm² go. Older designs sew as before until the user updates them.
//     Also in 6 — colour grouping (Zigzag head-to-head): the planner joins same-thread colour blocks where nothing sewn
//     between them overlaps them (`DesignSettings::sew_as_listed` unset = grouped). Older designs sew
//     in list order until the user turns grouping on.
// 7 — tatami fills without seams or hidden lines (D-103): travel hidden under straight rows
//     crosses them in short teeth instead of lying between two of them, and a cell of a fill sewn
//     after a neighbour it shares a split line with starts at that line, so its last row is not
//     left uncovered beside finished rows (a light line along the rows). Older designs sew as
//     before until the user updates them.
// 8 — lettering joints (D-105): the halves of a stroke cut at a crossing just meet instead of lying
//     over each other, edge underlay stays out of joints, and hidden travel between strokes makes no
//     0.1 mm stitch. Older designs sew as before until the user updates them.
// 9 — crossing strokes of letters (D-113): in converted fonts a stroke that crosses itself or comes back
//     to its own start (script `8`, serif `ð`) sews along its curve instead of as a fan from one point,
//     and the move from one part of a letter to the next (an accent) is cut or hidden instead of sewn
//     across open cloth. Older designs sew as before until the user updates them.
// 10 — the same stitches everywhere (D-120): generation, planning and export use the portable
//     maths of `fmath` (the pure-Rust `libm`) instead of the system's, so a design sews the same
//     on Windows, macOS, Linux and in the web edition. Older designs keep the system's maths and
//     sew as before on the system that opens them, until the user updates them.

/// A small neutral starter palette for new designs.
pub fn default_palette() -> Vec<Thread> {
    [
        ("#1b1b1b", "Black"),
        ("#f5f5f0", "White"),
        ("#c8102e", "Red"),
        ("#0047ab", "Royal Blue"),
        ("#00843d", "Green"),
        ("#ffcd00", "Yellow"),
        ("#ff8200", "Orange"),
        ("#6d2077", "Purple"),
        ("#8b5a2b", "Brown"),
        ("#8a8d8f", "Grey"),
    ]
    .iter()
    .map(|(hex, name)| Thread::new(Rgb::from_hex(hex).expect("valid hex"), *name))
    .collect()
}

/// The built-in machine list (MA-01): `data/machines.json`, written by
/// `scripts/import-machines.mjs` from the researched list of makers' public specifications. The
/// first entries are the original built-in profiles, kept value for value so existing designs
/// sew the same (D-45, checked by `tests/machines.rs`).
fn machines() -> &'static [MachineProfile] {
    static MACHINES: OnceLock<Vec<MachineProfile>> = OnceLock::new();
    MACHINES.get_or_init(|| {
        serde_json::from_str(include_str!("../data/machines.json")).expect("data/machines.json is valid")
    })
}

/// Built-in machine profiles. The first entry is the default for new designs.
pub fn builtin_machines() -> Vec<MachineProfile> {
    machines().to_vec()
}

/// Built-in fabric profiles (PLAN.md §12.2). The first entry is the default.
pub fn builtin_fabrics() -> Vec<FabricProfile> {
    let f = |id: &str,
             name: &str,
             spacing_factor: f64,
             pull_comp_add: f64,
             underlay: UnderlayStrength,
             notes: &str| {
        FabricProfile {
            id: id.into(),
            name: name.into(),
            spacing_factor,
            pull_comp_add,
            underlay,
            notes: notes.into(),
            cap: id == "cap",
        }
    };
    use UnderlayStrength::*;
    vec![
        f("woven-cotton", "Woven cotton", 1.0, 0.0, Standard, "Tear-away stabiliser."),
        f("denim", "Denim / canvas / twill", 1.0, 0.0, Standard, "Tear-away or cut-away stabiliser."),
        f(
            "pique",
            "Piqué (polo shirt)",
            1.05,
            0.1,
            Standard,
            "Cut-away stabiliser; topping helps on coarse piqué.",
        ),
        f(
            "knit",
            "Jersey / T-shirt knit",
            1.1,
            0.2,
            Strong,
            "Cut-away stabiliser. Don't stretch the fabric in the hoop.",
        ),
        f("fleece", "Fleece / sweatshirt", 1.1, 0.2, Strong, "Cut-away stabiliser; water-soluble topping."),
        f("towel", "Towel / terry", 1.1, 0.2, Strong, "Water-soluble topping is essential."),
        f("felt", "Felt", 1.0, 0.05, Light, "Light tear-away or none."),
        f(
            "leather",
            "Leather / vinyl",
            1.25,
            0.0,
            Light,
            "Fewer, longer stitches; every needle hole is permanent.",
        ),
        f("cap", "Cap (structured)", 1.0, 0.15, Standard, "Sew from the centre outward and bottom up."),
    ]
}

/// Machine profile by id.
pub fn machine_by_id(id: &str) -> Option<MachineProfile> {
    machines().iter().find(|m| m.id == id).cloned()
}

/// Fabric profile by id.
pub fn fabric_by_id(id: &str) -> Option<FabricProfile> {
    builtin_fabrics().into_iter().find(|f| f.id == id)
}

/// Knockdown base for high-pile fabric (FS-16): a light open grid that flattens towel or
/// fleece pile under the design, without topping. The UI places it on an outline offset
/// around the selection (about 2 mm) and sews it first.
pub fn knockdown_params() -> crate::params::OpenFillParams {
    crate::params::OpenFillParams {
        pattern: crate::params::OpenPattern::Grid,
        angle_deg: 45.0,
        spacing: 2.0,
        stitch_length: 3.0,
        trapunto: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtins_are_consistent() {
        let m = builtin_machines();
        assert_eq!(m[0].id, crate::design::DesignSettings::default().machine);
        assert!(fabric_by_id(&crate::design::DesignSettings::default().fabric).is_some());
        assert!(machine_by_id("pfaff-creative-1.5").is_some());
        assert_eq!(default_palette().len(), 10);
    }
}
