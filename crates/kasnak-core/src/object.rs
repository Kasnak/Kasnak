//! Embroidery objects: a shape plus stitch settings.

use crate::geom::{Affine, Point};
use crate::params::{LockSettings, StitchKind, Underlay};
use crate::path::Path;
use crate::stitch::StitchCmd;
use serde::{Deserialize, Serialize};

/// Stable object identifier.
pub type ObjectId = uuid::Uuid;

/// Geometry of an object.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Shape {
    /// Any vector path. Closed paths can be filled; open paths are used for runs.
    Path { path: Path },
    /// Satin column defined by two rails. Rails run in the same direction.
    /// Optional rungs pair a point on rail A with a point on rail B to control stitch angles.
    /// Two **closed** rails (one inside the other) describe a satin **ring** (e.g. a circle
    /// border); this is the way to get a ring, since a closed satin `Path` means auto columns.
    Column {
        rail_a: Path,
        rail_b: Path,
        #[serde(default)]
        rungs: Vec<[Point; 2]>,
    },
    /// Explicit needle positions (manual stitching).
    Points { points: Vec<Point> },
    /// Text; expanded to glyph objects by `kasnak-text`.
    Text(TextSpec),
    /// Stitches imported from a machine file: absolute positions (mm) with
    /// `Stitch`, `Jump` and `Trim` commands only.
    Stitches { stitches: Vec<StitchCmd> },
}

impl Default for Shape {
    fn default() -> Self {
        Shape::Path { path: Path::default() }
    }
}

/// A text object.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TextSpec {
    /// The text. `\n` starts a new line.
    pub text: String,
    pub font: FontRef,
    /// Height of capital letters (mm).
    pub height_mm: f64,
    /// Extra space between letters (mm, may be negative).
    pub letter_spacing: f64,
    /// Line distance as a factor of `height_mm`.
    pub line_spacing: f64,
    pub baseline: Baseline,
    pub align: TextAlign,
    /// How glyphs are stitched.
    pub glyph_stitch: GlyphStitch,
    /// Stroke weight multiplier: 1.0 = normal, > 1.0 = bolder (wider satin / more pull comp).
    pub weight: f64,
    /// Stitch angle for the glyphs (degrees, same convention as `FillParams::angle_deg`),
    /// measured in each glyph's own frame so it follows arc/circle/path baselines.
    /// `None` = automatic (fill glyphs at the default angle, satin glyphs turn with the
    /// strokes). `Some(a)` = fill glyphs use rows at `a`; satin glyphs use fixed-angle satin.
    pub angle_deg: Option<f64>,
}

impl Default for TextSpec {
    fn default() -> Self {
        TextSpec {
            text: String::new(),
            font: FontRef::default(),
            height_mm: 10.0,
            letter_spacing: 0.0,
            line_spacing: 1.3,
            baseline: Baseline::Straight,
            align: TextAlign::Center,
            glyph_stitch: GlyphStitch::Auto,
            weight: 1.0,
            angle_deg: None,
        }
    }
}

/// Name of the built-in font used by default (always available, also on the web).
pub const DEFAULT_BUILTIN_FONT: &str = "kasnak-sans";

/// Which font a text object uses.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "source", rename_all = "snake_case")]
pub enum FontRef {
    /// A font shipped inside Kasnak (`kasnak-text` built-in stroke fonts, original work,
    /// GPL). Available on every platform including the web edition.
    Builtin { name: String },
    /// A font installed on the user's system, resolved by family name.
    System {
        family: String,
        #[serde(default)]
        bold: bool,
        #[serde(default)]
        italic: bool,
    },
    /// A font embedded in the design file's assets (by asset name).
    Embedded { asset: String },
}

impl Default for FontRef {
    fn default() -> Self {
        FontRef::Builtin { name: DEFAULT_BUILTIN_FONT.into() }
    }
}

/// Text baseline.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Baseline {
    #[default]
    Straight,
    /// Arc with the given radius (mm); text sits on top of the arc unless `clockwise` is false.
    Arc {
        radius: f64,
        #[serde(default = "default_true")]
        clockwise: bool,
    },
    /// Full circle with the given radius (mm).
    Circle { radius: f64 },
    /// Any path.
    Path { path: Path },
}

fn default_true() -> bool {
    true
}

/// Horizontal text alignment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextAlign {
    Left,
    #[default]
    Center,
    Right,
}

/// How glyphs of a text object are stitched.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GlyphStitch {
    /// Satin for narrow strokes, fill for wide areas, run for tiny text.
    #[default]
    Auto,
    Satin,
    Fill,
    Run,
}

/// An embroidery object.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Object {
    pub id: ObjectId,
    #[serde(default)]
    pub name: String,
    /// Index into `Design::palette`.
    pub thread: usize,
    pub shape: Shape,
    /// Applied to the shape before stitching.
    #[serde(default, skip_serializing_if = "Affine::is_identity")]
    pub transform: Affine,
    pub stitch: StitchKind,
    #[serde(default)]
    pub underlay: Underlay,
    #[serde(default)]
    pub locks: LockSettings,
    /// Optional pinned entry point (design coordinates, mm).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entry: Option<Point>,
    /// Optional pinned exit point (design coordinates, mm).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit: Option<Point>,
    #[serde(default = "default_true")]
    pub visible: bool,
    #[serde(default)]
    pub locked: bool,
    /// User stitch-direction lines across a closed fill / satin shape (IN-09, D-45), in the
    /// shape's own coordinates (before `transform`), each from one side of the shape to the
    /// other. With two or more lines the generator blends the stitch angle between them;
    /// with one line it acts as a fixed angle. Ignored by other stitch types.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub angle_lines: Vec<[Point; 2]>,
    /// Remove this object's stitching where objects sewn **later** cover it (EF-20). Non-
    /// destructive: the shape is kept and the cut is redone on every regeneration.
    #[serde(default, skip_serializing_if = "is_false")]
    pub remove_overlaps: bool,
    /// How the machine gets from this object to the next one (SQ-06). `Auto` = the planner
    /// decides from the design thresholds (D-40).
    #[serde(default, skip_serializing_if = "Connector::is_auto")]
    pub connector: Connector,
}

fn is_false(b: &bool) -> bool {
    !*b
}

/// Connection from an object to the next one in sewing order (SQ-06).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Connector {
    /// Planner decides (hidden travel, jump or trim by distance and colour).
    #[default]
    Auto,
    /// Always tie off and trim after this object.
    Trim,
    /// Always connect with a travel run (no trim), even over long distances.
    Travel,
    /// Tie off and stop the machine after this object (e.g. to add appliqué fabric or foam).
    Stop,
}

impl Connector {
    pub fn is_auto(&self) -> bool {
        matches!(self, Connector::Auto)
    }
}

impl Object {
    /// New object with a fresh random id and default settings.
    pub fn new(shape: Shape, stitch: StitchKind, thread: usize) -> Self {
        Object {
            id: uuid::Uuid::new_v4(),
            name: String::new(),
            thread,
            shape,
            transform: Affine::IDENTITY,
            stitch,
            underlay: Underlay::Auto,
            locks: LockSettings::default(),
            entry: None,
            exit: None,
            visible: true,
            locked: false,
            angle_lines: Vec::new(),
            remove_overlaps: false,
            connector: Connector::Auto,
        }
    }

    pub fn with_name(mut self, name: impl Into<String>) -> Self {
        self.name = name.into();
        self
    }
}
