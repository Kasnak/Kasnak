//! Stitch parameters for each stitch type, underlay and lock stitches.
//!
//! All structs use `#[serde(default)]`, so missing fields in files get their default value
//! (forward and backward compatibility). Defaults are starting values from `PLAN.md` §6
//! and will be tuned with real sew-outs.

use serde::{Deserialize, Serialize};

/// The stitch type of an object, with its parameters.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum StitchKind {
    /// Running stitch along the path (bean stitch when `repeats == 3`).
    Run(RunParams),
    /// Satin column. Shape: `Shape::Column` (two rails), a closed `Shape::Path` (auto
    /// columns) or an open `Shape::Path` (centre line, column width = `SatinParams::width`).
    Satin(SatinParams),
    /// Tatami (step) fill of a closed path.
    Fill(FillParams),
    /// Contour or spiral fill of a closed path.
    Contour(ContourParams),
    /// Applique sequence on a closed path.
    Applique(AppliqueParams),
    /// Stitch exactly at the points of `Shape::Points`.
    Manual,
    /// Stitches imported from a machine file (`Shape::Stitches`); sewn as-is.
    Imported,
}

impl Default for StitchKind {
    fn default() -> Self {
        StitchKind::Run(RunParams::default())
    }
}

impl StitchKind {
    /// Short machine-readable name: "run", "satin", ...
    pub fn name(&self) -> &'static str {
        match self {
            StitchKind::Run(_) => "run",
            StitchKind::Satin(_) => "satin",
            StitchKind::Fill(_) => "fill",
            StitchKind::Contour(_) => "contour",
            StitchKind::Applique(_) => "applique",
            StitchKind::Manual => "manual",
            StitchKind::Imported => "imported",
        }
    }
}

/// Running / bean stitch.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RunParams {
    /// Stitch length in mm.
    pub length: f64,
    /// 1 = single run, 3 = bean (forward-back-forward). Other odd numbers allowed.
    pub repeats: u8,
}

impl Default for RunParams {
    fn default() -> Self {
        RunParams { length: 2.5, repeats: 1 }
    }
}

/// Satin column.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SatinParams {
    /// Satin density (mm), measured the industry way (PLAN.md D-33): distance between needle
    /// points on the **same** rail, so consecutive stitches are `spacing / 2` apart.
    pub spacing: f64,
    /// Pull compensation added on each side (mm).
    pub pull_comp: f64,
    /// Extra pull compensation as a fraction of the column width (0.1 = +10 %).
    pub pull_comp_percent: f64,
    /// Shorten every other stitch on the inside of tight curves.
    pub short_stitches: bool,
    /// Columns wider than this (mm) are sewn as split satin.
    pub split_width: f64,
    /// Column width (mm) when the path is used as the column's centre line ("satin line"):
    /// always for **open** paths, and for closed paths when `centre_line` is true.
    /// Ignored for `Shape::Column`.
    pub width: f64,
    /// Treat a **closed** path as a centre line too (a satin border loop of `width`), instead
    /// of filling the closed shape with automatic satin columns. Open paths are always
    /// centre lines. Default `false`.
    pub centre_line: bool,
    /// Stitch angle mode. `None` = **automatic**: each stitch runs across the column and the
    /// stitches turn with the shape. `Some(a)` = **fixed angle**: every top stitch is parallel,
    /// at `a` degrees (direction of the stitch line itself; 0 = horizontal, positive =
    /// clockwise on screen — the same convention as `FillParams::angle_deg`). Applies to every
    /// satin source: closed shapes, centre lines / border loops and `Shape::Column` rails.
    pub angle_deg: Option<f64>,
}

impl Default for SatinParams {
    fn default() -> Self {
        SatinParams {
            spacing: 0.4,
            pull_comp: 0.2,
            pull_comp_percent: 0.0,
            short_stitches: true,
            split_width: 7.0,
            width: 3.0,
            centre_line: false,
            angle_deg: None,
        }
    }
}

/// Tatami fill.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FillParams {
    /// Row direction in degrees (0 = horizontal rows, positive = clockwise on screen).
    pub angle_deg: f64,
    /// Fill density (mm), measured the industry way (PLAN.md D-33): distance between rows sewn
    /// in the **same** direction, so adjacent rows are `spacing / 2` apart.
    pub spacing: f64,
    /// Stitch length along a row (mm).
    pub stitch_length: f64,
    /// Row-to-row needle offset pattern repeats every `stagger` rows (offset = length / stagger).
    pub stagger: u8,
    /// Pull compensation at row ends (mm).
    pub pull_comp: f64,
    /// Row segments shorter than this are dropped (mm).
    pub min_segment: f64,
    /// Inset of travel runs from the outline (mm).
    pub travel_inset: f64,
}

impl Default for FillParams {
    fn default() -> Self {
        FillParams {
            angle_deg: 45.0,
            spacing: 0.4,
            stitch_length: 4.0,
            stagger: 4,
            pull_comp: 0.2,
            min_segment: 0.5,
            travel_inset: 0.4,
        }
    }
}

/// Contour / spiral fill.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ContourParams {
    /// Distance between rings (mm).
    pub spacing: f64,
    /// Stitch length along each ring (mm).
    pub stitch_length: f64,
    /// Connect rings into one continuous spiral.
    pub spiral: bool,
    /// Sew from the outline inward (true) or from the centre outward (false).
    pub inward: bool,
}

impl Default for ContourParams {
    fn default() -> Self {
        ContourParams { spacing: 0.4, stitch_length: 2.5, spiral: true, inward: true }
    }
}

/// Applique: placement line, stop, tack-down, optional stop, cover satin.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppliqueParams {
    /// Width of the zig-zag tack-down (mm).
    pub tack_down_width: f64,
    /// Width of the cover satin (mm).
    pub cover_width: f64,
    /// Spacing of the cover satin (mm).
    pub cover_spacing: f64,
    /// Insert machine stops after the placement line and after the tack-down.
    pub stops: bool,
}

impl Default for AppliqueParams {
    fn default() -> Self {
        AppliqueParams { tack_down_width: 1.5, cover_width: 3.0, cover_spacing: 0.4, stops: true }
    }
}

/// Underlay settings of an object.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum Underlay {
    /// The engine picks underlay from the object type, width and fabric (PLAN.md §6.6).
    #[default]
    Auto,
    /// No underlay.
    None,
    /// Explicit underlay layers, sewn in order.
    Manual { layers: Vec<UnderlayLayer> },
}

/// Kind of underlay layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnderlayKind {
    #[default]
    CenterRun,
    EdgeRun,
    ZigZag,
    DoubleZigZag,
    Tatami,
}

/// One underlay layer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UnderlayLayer {
    pub kind: UnderlayKind,
    /// Row / zig-zag spacing (mm).
    pub spacing: f64,
    /// Stitch length (mm).
    pub stitch_length: f64,
    /// Distance inside the outline (mm).
    pub inset: f64,
    /// Angle relative to the top stitches (degrees); used by tatami underlay.
    pub angle_offset_deg: f64,
}

impl Default for UnderlayLayer {
    fn default() -> Self {
        UnderlayLayer {
            kind: UnderlayKind::CenterRun,
            spacing: 2.0,
            stitch_length: 2.5,
            inset: 0.4,
            angle_offset_deg: 90.0,
        }
    }
}

/// Shape of lock (tie-in / tie-off) stitches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LockStyle {
    #[default]
    BackAndForth,
    Triangle,
    None,
}

/// Lock stitch settings of an object.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LockSettings {
    /// Add lock stitches when starting after a trim / color change.
    pub tie_in: bool,
    /// Add lock stitches before a trim / color change / end.
    pub tie_off: bool,
    pub style: LockStyle,
    /// Length of each lock stitch (mm).
    pub length: f64,
    /// Number of lock stitches.
    pub count: u8,
}

impl Default for LockSettings {
    fn default() -> Self {
        LockSettings { tie_in: true, tie_off: true, style: LockStyle::BackAndForth, length: 0.7, count: 3 }
    }
}
