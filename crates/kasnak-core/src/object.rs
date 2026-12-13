//! Embroidery objects: a shape plus stitch settings.

use crate::geom::{Affine, Point};
use crate::params::{LockSettings, StitchKind, Underlay};
use crate::path::Path;
use crate::stitch::StitchCmd;
use serde::{Deserialize, Serialize};

/// Stable object identifier.
pub type ObjectId = uuid::Uuid;

/// Geometry of an object.
// Text carries its whole lettering spec inline (wave K4 grew it); boxing it would change every
// `Shape::Text(spec)` match across the crates for a size that does not matter here.
#[allow(clippy::large_enum_variant)]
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
    // ----- wave K4 (D-54). All default to "no effect", so older text sews as before. -----
    /// Per-letter adjustments (LT-10); the text stays editable. Missing = none.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub glyph_overrides: Vec<GlyphOverride>,
    /// Border around the lettering (LT-17). `None` = no border.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub border: Option<TextBorder>,
    /// Drop shadow behind the lettering (LT-17). `None` = no shadow.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shadow: Option<TextShadow>,
    /// Palette indices cycled letter by letter (LT-17 alternating colours); empty = every letter
    /// uses the object's thread.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub alternate_threads: Vec<usize>,
    /// Stack the letters top to bottom (LT-19).
    #[serde(skip_serializing_if = "is_false")]
    pub vertical: bool,
    /// Order in which letters are sewn (LT-14). `Auto` = today's routing.
    #[serde(skip_serializing_if = "LetterOrder::is_auto")]
    pub letter_order: LetterOrder,
    /// Marks this text as a personalisation field (LT-22, D-56): the name of a roster column.
    /// The text itself is the preview value.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub placeholder: Option<String>,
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
            glyph_overrides: Vec::new(),
            border: None,
            shadow: None,
            alternate_threads: Vec::new(),
            vertical: false,
            letter_order: LetterOrder::Auto,
            placeholder: None,
        }
    }
}

/// A per-letter adjustment of a text object (LT-10).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GlyphOverride {
    /// Letter index: position in `text` counting characters, `\n` excluded.
    pub index: usize,
    /// Move in the letter's own frame (mm; x along the baseline, y down).
    pub offset: Point,
    /// Extra rotation around the letter's centre (degrees, clockwise positive).
    pub rotation_deg: f64,
    /// Size factor around the letter's baseline centre (1 = unchanged).
    pub scale: f64,
    /// Palette index for this letter; `None` = the object's (or alternating) thread.
    pub thread: Option<usize>,
}

impl Default for GlyphOverride {
    fn default() -> Self {
        GlyphOverride { index: 0, offset: Point::ZERO, rotation_deg: 0.0, scale: 1.0, thread: None }
    }
}

/// Stitch of a lettering border or shadow outline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BorderStitch {
    /// Running stitch.
    #[default]
    Run,
    /// Triple run.
    Bean,
    /// Satin border of `width`.
    Satin,
}

/// Border around lettering (LT-17): the union of the letters grown by `offset`, sewn after
/// them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TextBorder {
    pub stitch: BorderStitch,
    /// Satin width (mm); ignored for runs.
    pub width: f64,
    /// Distance from the letters (mm).
    pub offset: f64,
    /// Palette index; `None` = the object's thread.
    pub thread: Option<usize>,
}

impl Default for TextBorder {
    fn default() -> Self {
        TextBorder { stitch: BorderStitch::Satin, width: 1.5, offset: 1.0, thread: None }
    }
}

/// How a shadow is sewn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShadowStitch {
    /// Tatami fill of the shifted letters (minus the letters themselves).
    #[default]
    Fill,
    /// Running outline of the shifted letters.
    Run,
}

/// Drop shadow behind lettering (LT-17), sewn before the letters.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TextShadow {
    /// Shift of the shadow (mm, y down).
    pub offset: Point,
    pub stitch: ShadowStitch,
    /// Palette index; `None` = the object's thread.
    pub thread: Option<usize>,
}

impl Default for TextShadow {
    fn default() -> Self {
        TextShadow { offset: Point::new(0.8, 0.8), stitch: ShadowStitch::Fill, thread: None }
    }
}

/// Order in which letters of a text object are sewn (LT-14).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LetterOrder {
    /// Kasnak's routing (fewest jumps).
    #[default]
    Auto,
    /// Strictly left to right (or top to bottom when vertical).
    LeftToRight,
    /// From the middle letter outwards, alternating sides (caps and stretchy fabric).
    CentreOut,
}

impl LetterOrder {
    pub fn is_auto(&self) -> bool {
        matches!(self, LetterOrder::Auto)
    }
}

/// Name of the built-in font used by default (always available, also on the web).
pub const DEFAULT_BUILTIN_FONT: &str = "kasnak-sans";
/// The built-in font made for small lettering (4–14 mm): offered, and picked for new text, below
/// the range of the chosen font.
pub const SMALL_TEXT_FONT: &str = "kasnak-small";

/// Which font a text object uses.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "source", rename_all = "snake_case")]
pub enum FontRef {
    /// A font shipped inside Kasnak (`kasnak-text` built-in stroke fonts, original work,
    /// AGPL). Available on every platform including the web edition.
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
    /// Hollow letters (D-64): both edges of every stroke as closed running stitches, sewn twice
    /// (out and back), for every font kind. Wave K4 benchmark; never in older files.
    Outline,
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
    /// destructive: the shape is kept and the cut is redone on every regeneration. `None` (missing)
    /// = the design's default, see [`Object::removes_overlaps`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remove_overlaps: Option<bool>,
    /// Fills: leave the edge-run underlay out around outline rings that objects sewn **later**
    /// mostly cover (the edge is hidden and the later object brings its own foundation, so the
    /// run only piles thread on thread). Computed on every regeneration. `None` (missing) = the
    /// design's default, see [`Object::skips_hidden_edge_run`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skip_hidden_edge_run: Option<bool>,
    /// How the machine gets from this object to the next one (SQ-06). `Auto` = the planner
    /// decides from the design thresholds (D-40).
    #[serde(default, skip_serializing_if = "Connector::is_auto")]
    pub connector: Connector,
    /// A guide (OS-13, D-54): shown, printed on worksheets and exported as vector outlines, but
    /// never stitched (planning, export and stats skip it).
    #[serde(default, skip_serializing_if = "is_false")]
    pub guide: bool,
    /// Warp of the object's shape (LT-11, AR-21, D-54), applied in shape coordinates before
    /// `transform`. `None` = no warp.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub envelope: Option<Envelope>,
    /// Machine functions pinned to points of this object's stitching (SM-03, D-61); they survive
    /// regeneration.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pins: Vec<FunctionPin>,
}

/// An envelope (LT-11, AR-21, D-54): the shape's bounding box (shape coordinates, before
/// `transform`) is mapped onto the area between two cubic Bézier curves. Control points are in
/// normalised box coordinates: x 0 = left … 1 = right, y 0 = top … 1 = bottom. A point at
/// (u, v) of the box goes to `lerp(top(u), bottom(u), v)`. The identity envelope is a straight
/// top edge at y 0 and bottom edge at y 1.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Envelope {
    /// Top curve, left to right.
    pub top: [Point; 4],
    /// Bottom curve, left to right.
    pub bottom: [Point; 4],
    /// Preset the curves came from (UI label such as "arch_up"; informational).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub preset: String,
}

impl Default for Envelope {
    fn default() -> Self {
        let edge = |y: f64| {
            [Point::new(0.0, y), Point::new(1.0 / 3.0, y), Point::new(2.0 / 3.0, y), Point::new(1.0, y)]
        };
        Envelope { top: edge(0.0), bottom: edge(1.0), preset: String::new() }
    }
}

/// A machine function pinned to a point of an object's stitching (SM-03).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FunctionPin {
    /// Design coordinates (mm); the function goes after the object's stitch nearest to it.
    pub at: Point,
    pub kind: PinKind,
}

/// Machine function of a [`FunctionPin`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PinKind {
    /// Tie off and trim, then continue (jump) from the next stitch.
    Trim,
    /// Tie off and stop the machine, then continue.
    Stop,
    /// Add lock stitches only.
    TieOff,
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
            remove_overlaps: None,
            skip_hidden_edge_run: None,
            connector: Connector::Auto,
            guide: false,
            envelope: None,
            pins: Vec::new(),
        }
    }

    pub fn with_name(mut self, name: impl Into<String>) -> Self {
        self.name = name.into();
        self
    }

    /// Shading meant to show through what it lies on or under: a fill or satin with a gradient
    /// density (FS-17; two-colour blends, FS-18, are two of them on one shape).
    pub fn shows_through(&self) -> bool {
        let gradient =
            |d: &Option<crate::params::DensityProfile>| d.as_ref().is_some_and(|d| d.stops.len() >= 2);
        match &self.stitch {
            StitchKind::Fill(p) => gradient(&p.density_profile),
            StitchKind::Satin(p) => gradient(&p.density_profile),
            _ => false,
        }
    }

    /// Does the object lose its stitching under objects sewn later (EF-20)? Its own
    /// `remove_overlaps` when set; else on in designs from [`HIDDEN_STITCHING_VERSION`] on,
    /// except for shading ([`Object::shows_through`]), and off in older designs (D-45).
    ///
    /// [`HIDDEN_STITCHING_VERSION`]: crate::defaults::HIDDEN_STITCHING_VERSION
    pub fn removes_overlaps(&self, defaults_version: u32) -> bool {
        self.remove_overlaps.unwrap_or_else(|| self.hides_by_default(defaults_version))
    }

    /// Does a fill leave out its edge run under objects sewn later? Its own
    /// `skip_hidden_edge_run` when set; else as [`Object::removes_overlaps`] decides by default.
    pub fn skips_hidden_edge_run(&self, defaults_version: u32) -> bool {
        self.skip_hidden_edge_run.unwrap_or_else(|| self.hides_by_default(defaults_version))
    }

    fn hides_by_default(&self, defaults_version: u32) -> bool {
        defaults_version >= crate::defaults::HIDDEN_STITCHING_VERSION && !self.shows_through()
    }
}
