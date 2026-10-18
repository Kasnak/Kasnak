//! Machine and fabric profiles.

use serde::{Deserialize, Serialize};

/// A hoop (sewing field) size.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Hoop {
    pub id: String,
    pub name: String,
    /// Sewable width (mm).
    pub width: f64,
    /// Sewable height (mm).
    pub height: f64,
    /// Shape of the sewing field (HO-03). Default rectangle.
    #[serde(default, skip_serializing_if = "HoopShape::is_rect")]
    pub shape: HoopShape,
}

impl Hoop {
    pub fn new(id: &str, name: &str, width: f64, height: f64) -> Self {
        Hoop { id: id.into(), name: name.into(), width, height, shape: HoopShape::Rect }
    }
}

/// Shape of a hoop's sewing field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HoopShape {
    /// Rectangle `width × height` centred on the origin.
    #[default]
    Rect,
    /// Ellipse (circle when width = height) inscribed in `width × height`.
    Oval,
}

impl HoopShape {
    pub fn is_rect(&self) -> bool {
        matches!(self, HoopShape::Rect)
    }
}

/// How the machine changes thread.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ColorChangeMode {
    /// Single-needle machine: stops and the user rethreads.
    #[default]
    Stop,
    /// Multi-needle machine: switches needle automatically.
    NeedleChange,
}

/// How trims are encoded for this machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum TrimMode {
    /// The format has an explicit trim command.
    #[default]
    Command,
    /// Trims are expressed as `count` consecutive jumps (common for DST).
    Jumps { count: u8 },
    /// The machine cannot trim; trims are dropped (jumps remain).
    None,
}

/// A target machine: limits, behaviours and hoops.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MachineProfile {
    pub id: String,
    pub brand: String,
    pub model: String,
    /// Supported file extensions, preferred first (e.g. `["vp3"]`).
    pub formats: Vec<String>,
    pub needles: u8,
    pub trimmer: bool,
    pub color_change: ColorChangeMode,
    pub trim_mode: TrimMode,
    /// Longest stitch the machine sews well (mm); longer stitches are split.
    pub max_stitch: f64,
    /// Stitches shorter than this are removed or merged (mm).
    pub min_stitch: f64,
    /// Longest single frame move the format/machine allows (mm); longer moves are split.
    pub max_jump: f64,
    /// Jumps at least this long get a trim (mm).
    pub trim_threshold: f64,
    pub hoops: Vec<Hoop>,
    /// Free-form notes (e.g. "hoop sizes unverified").
    #[serde(default)]
    pub notes: String,
}

/// How much underlay a fabric needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnderlayStrength {
    Light,
    #[default]
    Standard,
    Strong,
}

/// A fabric profile adjusts stitch parameters automatically.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FabricProfile {
    pub id: String,
    pub name: String,
    /// Multiplies row/stitch spacing: > 1.0 means less dense.
    pub spacing_factor: f64,
    /// Added to pull compensation (mm per side).
    pub pull_comp_add: f64,
    pub underlay: UnderlayStrength,
    /// Stabiliser / topping advice shown to the user.
    #[serde(default)]
    pub notes: String,
    /// Sewn on a cap frame: centre-out, bottom-up order, no reordering within colour blocks.
    /// User fabrics made from the cap profile keep it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cap: bool,
}
