//! Built-in defaults: palette, machine profiles and fabric profiles.
//!
//! Values are starting points (PLAN.md §6, §7.3, §12.2) and will be tuned with sew-outs.
//! Hoop sizes are common nominal sewing-field sizes; verify against machine manuals.

use crate::profile::{ColorChangeMode, FabricProfile, Hoop, MachineProfile, TrimMode, UnderlayStrength};
use crate::thread::{Rgb, Thread};

/// Version of the generation defaults (PLAN.md D-31). Bump when tuning changes how existing
/// designs would sew; designs record the version they were made with
/// (`DesignSettings::defaults_version`) so engines can keep old designs stable.
pub const DEFAULTS_VERSION: u32 = 6;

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

#[allow(clippy::too_many_arguments)] // private table-builder; a struct literal per profile would be noisier
fn machine(
    id: &str,
    brand: &str,
    model: &str,
    formats: &[&str],
    needles: u8,
    color_change: ColorChangeMode,
    trim_mode: TrimMode,
    max_jump: f64,
    hoops: Vec<Hoop>,
    notes: &str,
) -> MachineProfile {
    MachineProfile {
        id: id.into(),
        brand: brand.into(),
        model: model.into(),
        formats: formats.iter().map(|s| s.to_string()).collect(),
        needles,
        trimmer: !matches!(trim_mode, TrimMode::None),
        color_change,
        trim_mode,
        max_stitch: 7.0,
        min_stitch: 0.3,
        max_jump,
        trim_threshold: 2.0,
        hoops,
        notes: notes.into(),
        check_limits: None,
    }
}

/// Built-in machine profiles. The first entry is the default for new designs.
pub fn builtin_machines() -> Vec<MachineProfile> {
    vec![
        machine(
            "generic-vp3",
            "Generic",
            "Pfaff / Husqvarna Viking (VP3)",
            &["vp3"],
            1,
            ColorChangeMode::Stop,
            TrimMode::Command,
            60.0, // VP3 long moves: files from other software use single moves up to ~52 mm
            vec![
                Hoop::new("100x100", "100 × 100 mm", 100.0, 100.0),
                Hoop::new("120x115", "120 × 115 mm", 120.0, 115.0),
                Hoop::new("240x150", "240 × 150 mm", 240.0, 150.0),
                Hoop::new("260x200", "260 × 200 mm", 260.0, 200.0),
            ],
            "",
        ),
        machine(
            "pfaff-creative-1.5",
            "Pfaff",
            "Creative 1.5",
            &["vp3"],
            1,
            ColorChangeMode::Stop,
            TrimMode::Command,
            60.0,
            vec![
                Hoop::new("creative-120x115", "creative 120 × 115", 120.0, 115.0),
                Hoop::new("creative-240x150", "creative 240 × 150", 240.0, 150.0),
            ],
            "Hoop sizes not yet confirmed for this machine; check your machine manual.",
        ),
        // Hoops as included with the machine per the PFAFF / Singer product listing (2026-12).
        machine(
            "pfaff-creative-icon-2",
            "Pfaff",
            "creative icon 2",
            &["vp3"],
            1,
            ColorChangeMode::Stop,
            TrimMode::Command,
            60.0,
            vec![
                Hoop::new("creative-120x120", "creative 120 Square Hoop 120 × 120", 120.0, 120.0),
                Hoop::new("creative-260x200", "creative Elite Hoop 260 × 200", 260.0, 200.0),
                Hoop::new("creative-360x260", "creative Supreme Hoop 360 × 260", 360.0, 260.0),
                Hoop::new("creative-360x350", "creative Grand Dream Hoop 360 × 350", 360.0, 350.0),
            ],
            "",
        ),
        machine(
            "generic-dst",
            "Generic",
            "Tajima-compatible multi-needle (DST)",
            &["dst"],
            12,
            ColorChangeMode::NeedleChange,
            TrimMode::Jumps { count: 3 },
            12.1,
            vec![
                Hoop::new("cap", "Cap 70 × 140 mm", 140.0, 70.0),
                Hoop::new("12cm", "12 cm round", 120.0, 120.0),
                Hoop::new("15cm", "15 cm round", 150.0, 150.0),
                Hoop::new("30x30", "300 × 300 mm", 300.0, 300.0),
                Hoop::new("36x50", "360 × 500 mm", 360.0, 500.0),
            ],
            "",
        ),
        machine(
            "generic-pes",
            "Generic",
            "Brother / Baby Lock (PES)",
            &["pes"],
            1,
            ColorChangeMode::Stop,
            TrimMode::Command,
            12.7,
            vec![
                Hoop::new("100x100", "100 × 100 mm", 100.0, 100.0),
                Hoop::new("130x180", "130 × 180 mm", 130.0, 180.0),
                Hoop::new("160x260", "160 × 260 mm", 160.0, 260.0),
                Hoop::new("200x300", "200 × 300 mm", 200.0, 300.0),
            ],
            "",
        ),
        machine(
            "generic-jef",
            "Generic",
            "Janome (JEF)",
            &["jef"],
            1,
            ColorChangeMode::Stop,
            TrimMode::Command,
            12.7,
            vec![
                Hoop::new("sq14", "SQ14 140 × 140 mm", 140.0, 140.0),
                Hoop::new("rec10", "RE10 100 × 40 mm", 100.0, 40.0),
                Hoop::new("sq20", "SQ20 200 × 200 mm", 200.0, 200.0),
                Hoop::new("re28", "RE28 280 × 200 mm", 280.0, 200.0),
            ],
            "",
        ),
        machine(
            "generic-exp",
            "Generic",
            "Melco / Bernina (EXP)",
            &["exp"],
            1,
            ColorChangeMode::Stop,
            TrimMode::Command,
            12.7,
            vec![
                Hoop::new("medium", "Medium 130 × 100 mm", 130.0, 100.0),
                Hoop::new("large", "Large 255 × 145 mm", 255.0, 145.0),
            ],
            "",
        ),
    ]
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
    builtin_machines().into_iter().find(|m| m.id == id)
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
