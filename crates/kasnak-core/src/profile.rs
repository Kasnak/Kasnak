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
    /// Built-in list (MA-01): `Some(true)` = comes with the machine, `Some(false)` = sold
    /// separately, `None` = unknown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub included: Option<bool>,
    /// An older built-in size kept so designs that chose it still open (not confirmed for the
    /// machine); listed last.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub legacy: bool,
}

impl Hoop {
    pub fn new(id: &str, name: &str, width: f64, height: f64) -> Self {
        Hoop {
            id: id.into(),
            name: name.into(),
            width,
            height,
            shape: HoopShape::Rect,
            included: None,
            legacy: false,
        }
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
    /// Where design checks draw the line for this machine or shop (wave Z, D-66). `None` =
    /// Kasnak's built-in limits. Travels with the profile (`.kasmachine` import / export), so a
    /// shop can hand its limits to whoever digitizes for it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check_limits: Option<CheckLimits>,
    /// Machine class of the built-in list (MA-01): `home`, `home-multi`, `commercial` or
    /// `industrial`. A string, so a class added later never stops a file from loading.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class: Option<String>,
    /// Sewing heads (multi-head machines). `None` = one / unknown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heads: Option<u16>,
    /// Top speed from the maker's specifications (stitches per minute).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speed: Option<u32>,
    /// A cap frame is available for the machine.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cap: bool,
    /// Public pages the specifications come from.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<String>,
    /// The specifications could not be confirmed from the maker's pages (shown as unverified).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unverified: bool,
}

/// Thresholds of the design checks (wave Z, D-66), all in mm unless noted. Every field `None`
/// = the built-in value. Limits only decide what validation reports and what "Fix" offers;
/// they never change a stitch.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CheckLimits {
    /// Satin columns narrower than this are warned about.
    pub narrowest_satin: Option<f64>,
    /// Satin columns wider than this are warned about (built in: the object's split width).
    pub widest_satin: Option<f64>,
    /// Fills smaller than this in both directions are warned about.
    pub smallest_fill: Option<f64>,
    /// Fills narrower than this somewhere are warned about.
    pub narrowest_fill: Option<f64>,
    /// Lettering with a cap height below this is warned about.
    pub smallest_letters: Option<f64>,
    /// Gaps between stitched areas narrower than this are warned about.
    pub narrowest_gap: Option<f64>,
    /// Jumps longer than this without a trim are warned about.
    pub longest_uncut_jump: Option<f64>,
    /// Stitching between two trims shorter than this (too short for a trimmer to catch).
    pub shortest_piece_between_cuts: Option<f64>,
    /// Thread coverage limit (mm of thread per mm², see `DENSITY_LIMIT` in validation).
    pub density: Option<f64>,
    /// Room kept free at the hoop's edge.
    pub hoop_margin: Option<f64>,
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
