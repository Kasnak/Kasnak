//! Stitch parameters for each stitch type, underlay and lock stitches.
//!
//! All structs use `#[serde(default)]`, so missing fields in files get their default value
//! (forward and backward compatibility). Defaults are starting values from `PLAN.md` §6
//! and will be tuned with real sew-outs.

use crate::geom::Point;
use crate::path::Path;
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
    /// Stipple / meander: one random wandering line filling a closed path (D-45, wave K2).
    Stipple(StippleParams),
    /// Cross-stitch: X stitches on a grid inside a closed path (D-45, wave K2).
    Cross(CrossParams),
    /// Open (light, decorative) fill of a closed path: zigzag, comb, grid, … (D-45, wave K2).
    /// Also used for knockdown bases on high-pile fabric (`defaults::knockdown_params`).
    OpenFill(OpenFillParams),
    /// Motifs repeated along a line (OS-09, D-60).
    MotifRun(MotifRunParams),
    /// Motifs tiled over a closed shape or along a column (FS-10, FS-11, D-60).
    MotifFill(MotifFillParams),
    /// Tartan: woven-looking stripes of several threads over a closed shape, one colour block
    /// per thread (FS-20).
    Tartan(TartanParams),
    /// Ripple: open running-stitch rows following the outline inward, or one spiral; a light,
    /// decorative fill of a closed path (MA-12).
    Ripple(RippleParams),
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
            StitchKind::Stipple(_) => "stipple",
            StitchKind::Cross(_) => "cross",
            StitchKind::OpenFill(_) => "open_fill",
            StitchKind::MotifRun(_) => "motif_run",
            StitchKind::MotifFill(_) => "motif_fill",
            StitchKind::Tartan(_) => "tartan",
            StitchKind::Ripple(_) => "ripple",
            StitchKind::Manual => "manual",
            StitchKind::Imported => "imported",
        }
    }

    /// Palette slots sewn besides the object's thread: tartan stripes and multicolour satin
    /// lanes, in order (may repeat).
    pub fn extra_threads(&self) -> Vec<usize> {
        match self {
            StitchKind::Tartan(p) => p.sett.iter().map(|s| s.thread).collect(),
            StitchKind::Satin(p) => p.lanes.iter().map(|l| l.thread).collect(),
            _ => Vec::new(),
        }
    }
}

/// Running / bean stitch.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RunParams {
    /// Stitch length in mm. New objects: 2.0 (D-48); missing in a file = 2.5 (the v1 default).
    #[serde(default = "legacy_run_length")]
    pub length: f64,
    /// 1 = single run, 3 = bean (forward-back-forward). Other odd numbers allowed.
    pub repeats: u8,
    /// Look of the line (D-45). Default: plain running stitch.
    pub style: RunStyle,
    /// How many times the whole line is sewn (D-45, IN-11). Open lines alternate direction
    /// (forward, back, forward…) so an even count ends where it started; closed lines go round
    /// again in the same direction. Later passes reuse the first pass's needle points.
    /// Default 1.
    pub passes: u8,
}

impl Default for RunParams {
    fn default() -> Self {
        RunParams { length: 2.0, repeats: 1, style: RunStyle::Plain, passes: 1 }
    }
}

/// Look of a running-stitch line (D-45). Every variant follows the path; `RunParams::length`
/// is the base stitch length. Random variation is seeded from the object id so the output is
/// reproducible.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum RunStyle {
    /// Plain running stitch (bean when `repeats == 3`).
    #[default]
    Plain,
    /// Backstitch: hand-embroidery look; each stitch steps back over part of the previous one.
    Back,
    /// Stem stitch: overlapping slanted stitches forming a rope-like band.
    Stem {
        /// Band width (mm).
        #[serde(default = "default_stem_width")]
        width: f64,
    },
    /// Blanket / E-stitch: a base line with teeth on one side (classic appliqué edge).
    Blanket {
        /// Tooth length across the line (mm).
        #[serde(default = "default_tooth_length")]
        tooth_length: f64,
        /// Distance between teeth along the line (mm).
        #[serde(default = "default_tooth_spacing")]
        spacing: f64,
        /// Teeth on the other side of the line.
        #[serde(default)]
        flip: bool,
    },
    /// Alternating single and triple stitches: every `every`-th stitch is tripled.
    Alternating {
        #[serde(default = "default_alternate_every")]
        every: u8,
    },
    /// Hand-made look: stitch length and position vary randomly.
    Handmade {
        /// 0 = regular, 1 = very irregular.
        #[serde(default = "default_randomness")]
        randomness: f64,
    },
}

fn legacy_run_length() -> f64 {
    2.5
}
fn default_stem_width() -> f64 {
    1.2
}
fn default_tooth_length() -> f64 {
    2.5
}
fn default_tooth_spacing() -> f64 {
    2.5
}
fn default_alternate_every() -> u8 {
    2
}
fn default_randomness() -> f64 {
    0.5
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
    ///
    /// For a `Shape::Column`: its rungs say which way the second rail runs (a column made from a
    /// centre line, as lettering is), instead of the distances between the rails' ends, which
    /// mislead when the column comes back to its own start.
    pub centre_line: bool,
    /// Stitch angle mode. `None` = **automatic**: each stitch runs across the column and the
    /// stitches turn with the shape. `Some(a)` = **fixed angle**: every top stitch is parallel,
    /// at `a` degrees (direction of the stitch line itself; 0 = horizontal, positive =
    /// clockwise on screen — the same convention as `FillParams::angle_deg`). Applies to every
    /// satin source: closed shapes, centre lines / border loops and `Shape::Column` rails.
    pub angle_deg: Option<f64>,
    // ----- wave K2 (D-45). Fields missing in older files keep the old behaviour (field-level
    // serde defaults); `Default` gives the recommended values for new objects. -----
    /// Automatic spacing (EF-09, D-48): spacing follows the column width the way a
    /// professional reference does (docs/quality/reference-metrics.md §2.1) — **wide columns
    /// denser, narrow columns more open** (narrow columns would get stiff otherwise). `spacing`
    /// is the value for a column about 2.5 mm wide (needle to needle); the curve scales it from
    /// about 1.12× at 1 mm to 0.78× at 9 mm and wider. Missing in old files = `false`.
    #[serde(default)]
    pub auto_spacing: bool,
    /// Independent pull compensation per side (EF-07): `[rail A side, rail B side]` in mm,
    /// replacing `pull_comp` (the percentage still applies). `None` = both sides use `pull_comp`.
    #[serde(default)]
    pub pull_comp_sides: Option<[f64; 2]>,
    /// Push compensation (EF-08): shortens column ends that sew too long (mm). `None` =
    /// automatic from width and fabric. Missing in old files = `Some(0.0)` (off).
    #[serde(default = "legacy_push_comp")]
    pub push_comp: Option<f64>,
    /// Corner style of satin borders and centre lines (EF-14). Missing = `Fan` (old behaviour).
    #[serde(default)]
    pub corner: CornerStyle,
    /// Raised satin (OS-10): number of stacked satin passes. Default 1.
    #[serde(default = "one_u8")]
    pub layers: u8,
    /// Sew rows **along** the column (following the rails) instead of across it (OS-12).
    #[serde(default)]
    pub along: bool,
    /// Keep stitches longer than the machine maximum and let the machine split them (EF-13).
    /// Default false: Kasnak splits long satin evenly.
    #[serde(default)]
    pub keep_long: bool,
    /// Rough / fluffy edges (DE-01). `None` = clean edges.
    #[serde(default)]
    pub rough_edge: Option<RoughEdge>,
    /// Gradient density along the column (FS-17). `None` = even density.
    #[serde(default)]
    pub density_profile: Option<DensityProfile>,
    // ----- wave Z (D-66). Missing = old behaviour; the defaults are the old behaviour too. -----
    /// Lean (degrees): top stitches tilt this far from square across the column, positive =
    /// leaning forward in the sewing direction. A few degrees keeps stitches from sinking
    /// between a knit's rows; more shows a deliberate slant. 0 = square (old behaviour).
    /// Ignored when `angle_deg` fixes the angle.
    #[serde(default, skip_serializing_if = "is_default")]
    pub lean_deg: f64,
    /// How the zig-zag steps along the column (see `SatinZigzag`). Default `Auto` = old.
    #[serde(default, skip_serializing_if = "is_default")]
    pub zigzag: SatinZigzag,
    /// Top-stitch pattern (see `SatinTop`). Default `Plain` = old.
    #[serde(default, skip_serializing_if = "is_default")]
    pub top: SatinTop,
    /// Multicolour satin (OS-15): the column split across its width into lanes, from side A
    /// (rail A; for a centre line the right side, walking it on screen) to side B. Each lane is sewn as satin
    /// in its own thread, one colour block per thread; underlay stays under the whole column.
    /// Fewer than 2 lanes = one colour (old behaviour); more than 4 are ignored.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lanes: Vec<SatinLane>,
}

/// One lane of a multicolour satin (see `SatinParams::lanes`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SatinLane {
    /// Palette index.
    pub thread: usize,
    /// Share of the column width; the lanes' shares are normalised to sum to 1.
    pub fraction: f64,
}

/// Wave Z fields at their default are not written, so unchanged designs save as before.
fn is_default<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

/// How a satin's zig-zag advances along the column (wave Z, D-66).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SatinZigzag {
    /// Kasnak's pattern up to 0.2.0, byte-identical.
    #[default]
    Auto,
    /// Each step is shared between the stitch over and the stitch back, so both slant the
    /// same: clean edges on narrow stems and small lettering.
    Even,
    /// One stitch straight across, the next takes the whole step.
    Straight,
}

/// Top-stitch pattern of a satin (wave Z, D-66).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SatinTop {
    /// Plain satin (old behaviour).
    #[default]
    Plain,
    /// S-stitch: the needle crosses in short overlapping S-shaped steps (a textured,
    /// hand-sewn look; the column stays covered).
    SStitch,
    /// Open zig-zag top: the satin is sewn as an open zig-zag at `spacing` (light, decorative;
    /// cloth shows through).
    Zigzag,
}

fn legacy_push_comp() -> Option<f64> {
    Some(0.0)
}
fn one_u8() -> u8 {
    1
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
            auto_spacing: true,
            pull_comp_sides: None,
            push_comp: None,
            corner: CornerStyle::Fan,
            layers: 1,
            along: false,
            keep_long: false,
            rough_edge: None,
            density_profile: None,
            lean_deg: 0.0,
            zigzag: SatinZigzag::Auto,
            top: SatinTop::Plain,
            lanes: Vec::new(),
        }
    }
}

/// Corner style of satin borders (EF-14).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CornerStyle {
    /// Stitches fan around the inner corner point (Kasnak's original behaviour).
    #[default]
    Fan,
    /// Sharp mitred corner.
    Mitre,
    /// Square cap: the column ends and a new one starts across it.
    Cap,
    /// The two legs overlap at the corner.
    Overlap,
}

/// Rough / fluffy edge effect (DE-01). Random variation is seeded from the object id.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RoughEdge {
    /// Maximum inward shortening of edge stitches (mm).
    pub amount: f64,
    /// 0 = regular saw-tooth, 1 = fully random.
    pub randomness: f64,
    /// Which edges are rough.
    pub sides: EdgeSides,
}

impl Default for RoughEdge {
    fn default() -> Self {
        RoughEdge { amount: 1.5, randomness: 0.7, sides: EdgeSides::Both }
    }
}

/// Which edges an effect applies to: satin rail A / rail B sides, fill row starts / row ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EdgeSides {
    #[default]
    Both,
    A,
    B,
}

/// Gradient density (FS-17): spacing multipliers at positions along the stitch progression
/// (fill: across the rows, from the first row to the last; satin: from column start to end).
/// Between stops the factor is interpolated linearly; outside the first/last stop it is held.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DensityProfile {
    /// Sorted by `at`; at least 2 stops to have an effect.
    pub stops: Vec<DensityStop>,
}

/// One stop of a [`DensityProfile`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DensityStop {
    /// Position 0..=1.
    pub at: f64,
    /// Spacing multiplier (1 = the object's `spacing`, 4 = four times more open). Values
    /// below 0.5 are clamped by the generator.
    pub factor: f64,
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
    /// Random needle-point offset (FS-02): 0 = regular pattern, 1 = fully random within a
    /// stitch length. Seeded from the object id (reproducible). Default 0.
    pub random_offset: f64,
    /// Rough / fluffy edges (DE-01). `None` = clean edges.
    pub rough_edge: Option<RoughEdge>,
    /// Gradient density across the rows (FS-17). `None` = even density.
    pub density_profile: Option<DensityProfile>,
    // ----- wave K5 (D-60). All default to "no effect". Coordinates are shape coordinates. -----
    /// Radial fill (FS-05): rows radiate from this point instead of running at `angle_deg`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub radial_centre: Option<Point>,
    /// Curved / guided fill (FS-06): one or two guide curves the rows follow (more are ignored).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub guide_curves: Vec<Path>,
    /// Patterned (textured) fill (FS-07): needle points arranged to form a repeating pattern.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub texture: Option<FillTexture>,
    /// Embossed stamps (FS-08): outlines pressed into the fill as a texture.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub stamps: Vec<Path>,
    /// User split lines (FS-09): needle points align along these lines.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub split_lines: Vec<Path>,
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
            random_offset: 0.0,
            rough_edge: None,
            density_profile: None,
            radial_centre: None,
            guide_curves: Vec::new(),
            texture: None,
            stamps: Vec::new(),
            split_lines: Vec::new(),
        }
    }
}

/// A patterned fill (FS-07): a pattern from the built-in library (original Kasnak work) or a
/// pattern embedded in the design, tiled at `scale` and `angle_deg`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FillTexture {
    /// Pattern id ("builtin:…" or an id of `Design::motifs` with `kind` pattern).
    pub pattern: String,
    /// Tile size (mm).
    pub scale: f64,
    /// Tile rotation (degrees).
    pub angle_deg: f64,
}

impl Default for FillTexture {
    fn default() -> Self {
        FillTexture { pattern: "builtin:diamond".into(), scale: 6.0, angle_deg: 0.0 }
    }
}

/// Motif run (OS-09, D-60): small motifs repeated along the line.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MotifRunParams {
    /// Motif id ("builtin:…" or an id of `Design::motifs`).
    pub motif: String,
    /// Length of one motif along the line (mm); its height scales with it.
    pub size: f64,
    /// Gap between motifs (mm).
    pub spacing: f64,
    /// Mirror the motif across the line.
    pub flip: bool,
    /// Mirror every other motif (zigzag look).
    pub alternate: bool,
    /// 1 = single run, 3 = bean.
    pub repeats: u8,
}

impl Default for MotifRunParams {
    fn default() -> Self {
        MotifRunParams {
            motif: "builtin:leaf".into(),
            size: 6.0,
            spacing: 1.0,
            flip: false,
            alternate: false,
            repeats: 1,
        }
    }
}

/// Motif fill (FS-10, FS-11, D-60): motifs tiled over a closed shape (or scaled to a column's
/// width when the shape is a satin column).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MotifFillParams {
    pub motif: String,
    /// Motif size (mm).
    pub size: f64,
    /// Distance between motif centres across and along rows (mm).
    pub spacing_x: f64,
    pub spacing_y: f64,
    /// Shift of every other row (fraction of spacing_x, 0..1).
    pub row_offset: f64,
    /// Row direction (degrees).
    pub angle_deg: f64,
    /// 1 = single run, 3 = bean.
    pub repeats: u8,
}

impl Default for MotifFillParams {
    fn default() -> Self {
        MotifFillParams {
            motif: "builtin:flower".into(),
            size: 6.0,
            spacing_x: 8.0,
            spacing_y: 8.0,
            row_offset: 0.5,
            angle_deg: 0.0,
            repeats: 1,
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

/// Ripple fill (MA-12): open running-stitch rows that follow the outline inward, or one spiral.
/// The fabric shows between the rows. New kind: no older file has it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RippleParams {
    /// Distance between neighbouring rows (mm).
    pub spacing: f64,
    /// Stitch length along the rows (mm).
    pub stitch_length: f64,
    /// One continuous spiral instead of separate rings.
    pub spiral: bool,
    /// 1 = single run, 3 = triple run (each stitch forward, back, forward).
    pub repeats: u8,
}

impl Default for RippleParams {
    fn default() -> Self {
        RippleParams { spacing: 3.0, stitch_length: 2.5, spiral: false, repeats: 1 }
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
    /// Cover stitch (AP-03). Default satin.
    pub cover: AppliqueCover,
    /// Start with a cutting line on the appliqué fabric (hooped alone), then a stop (AP-04).
    pub cut_line: bool,
    /// The appliqué fabric for previews and worksheets (AP-07). `None` = not shown.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fabric: Option<AppliqueFabric>,
}

/// Appliqué fabric shown in realistic view, product preview and reports (AP-07).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AppliqueFabric {
    /// Plain fabric colour.
    pub color: Option<crate::thread::Rgb>,
    /// Fabric photo or print (asset name), tiled; wins over `color`.
    pub image: Option<String>,
    /// Name for worksheets ("red felt").
    pub name: String,
}

impl Default for AppliqueParams {
    fn default() -> Self {
        AppliqueParams {
            tack_down_width: 1.5,
            cover_width: 3.0,
            cover_spacing: 0.4,
            stops: true,
            cover: AppliqueCover::Satin,
            cut_line: false,
            fabric: None,
        }
    }
}

/// Cover (finishing) stitch of an appliqué (AP-03).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AppliqueCover {
    /// Satin border of `cover_width` / `cover_spacing`.
    #[default]
    Satin,
    /// Blanket stitch edge (teeth of `cover_width`).
    Blanket,
    /// Triple (bean) run along the edge.
    TripleRun,
    /// Raw edge: no cover, only the tack-down.
    None,
}

/// Stipple / meander fill (FS-12).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StippleParams {
    /// Typical distance between neighbouring parts of the wandering line (mm).
    pub spacing: f64,
    /// Stitch length (mm).
    pub stitch_length: f64,
    /// 1 = single run, 3 = bean.
    pub repeats: u8,
    /// Look of the wandering line (run, back, stem …; FS-12). Default plain.
    pub style: RunStyle,
}

impl Default for StippleParams {
    fn default() -> Self {
        StippleParams { spacing: 2.5, stitch_length: 2.0, repeats: 1, style: RunStyle::Plain }
    }
}

/// Cross-stitch fill (FS-13).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CrossParams {
    /// Grid cell size (mm); each cell inside the shape gets one X.
    pub cell: f64,
    /// How many times each arm is sewn (1 or 2).
    pub repeats: u8,
    /// Minimum fraction (0..1) of a cell that must lie inside the shape to get a cross.
    pub coverage: f64,
    /// Align the grid to the design origin (so neighbouring objects share one grid) instead of
    /// the object's own bounds.
    pub design_grid: bool,
}

impl Default for CrossParams {
    fn default() -> Self {
        CrossParams { cell: 2.5, repeats: 1, coverage: 0.5, design_grid: true }
    }
}

/// Open fill pattern (FS-14).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OpenPattern {
    /// Zigzag rows.
    #[default]
    Zigzag,
    /// Comb: parallel rows with short teeth.
    Comb,
    /// Parallel run lines.
    Parallel,
    /// Crossing run lines (grid); also the knockdown base.
    Grid,
    /// Loops along each row.
    Coil,
    /// Concentric rings following the outline.
    Concentric,
    /// Wavy "string" lines.
    String,
    /// Open lattice that holds free-standing lace together (SP-02, D-60).
    Lattice,
}

/// Open (light, decorative) fill (FS-14, FS-16).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OpenFillParams {
    pub pattern: OpenPattern,
    /// Row direction (degrees, same convention as `FillParams::angle_deg`).
    pub angle_deg: f64,
    /// Distance between pattern rows (mm).
    pub spacing: f64,
    /// Stitch length (mm).
    pub stitch_length: f64,
    /// Route connecting travel along the outline so nothing shows through (DE-03).
    pub trapunto: bool,
}

impl Default for OpenFillParams {
    fn default() -> Self {
        OpenFillParams {
            pattern: OpenPattern::Zigzag,
            angle_deg: 45.0,
            spacing: 2.0,
            stitch_length: 3.0,
            trapunto: false,
        }
    }
}

/// Tartan fill (FS-20): stripes of several threads in a repeating sett, sewn as warp rows at
/// `angle_deg` plus weft rows at 90° to them, each layer an open tatami. Every thread of the
/// sett is one colour block (its warp stripes, then its weft stripes), in the order the threads
/// first appear in the sett; where stripes cross, the later thread lies on top.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TartanParams {
    /// The stripes in order; the sett repeats across the shape in both directions. Empty = one
    /// stripe in the object's thread.
    pub sett: Vec<TartanStripe>,
    /// Mirror the sett at its last stripe: A B C → A B C B A … (a symmetric tartan).
    pub mirror: bool,
    /// Warp row direction in degrees (same convention as `FillParams::angle_deg`); the weft
    /// rows run at `angle_deg + 90`.
    pub angle_deg: f64,
    /// Density of each layer (warp, weft), measured like `FillParams::spacing`. Two crossing
    /// layers at 0.8 carry about as much thread as one solid fill at 0.4.
    pub spacing: f64,
    /// Stitch length along the rows (mm).
    pub stitch_length: f64,
}

impl Default for TartanParams {
    fn default() -> Self {
        TartanParams {
            sett: vec![
                TartanStripe { width: 6.0, thread: 0 },
                TartanStripe { width: 1.5, thread: 1 },
                TartanStripe { width: 3.0, thread: 2 },
            ],
            mirror: true,
            angle_deg: 0.0,
            spacing: 0.8,
            stitch_length: 3.0,
        }
    }
}

/// One stripe of a tartan sett.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TartanStripe {
    /// Stripe width (mm).
    pub width: f64,
    /// Palette index.
    pub thread: usize,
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
    /// Edge run and double zig-zag of a satin column: length (mm) left free at its start and end.
    /// Set by lettering where a stroke meets another one, whose stitching supports it there.
    #[serde(skip_serializing_if = "no_clear_ends")]
    pub clear_ends: [f64; 2],
}

fn no_clear_ends(v: &[f64; 2]) -> bool {
    *v == [0.0; 2]
}

impl Default for UnderlayLayer {
    fn default() -> Self {
        UnderlayLayer {
            kind: UnderlayKind::CenterRun,
            spacing: 2.0,
            stitch_length: 2.5,
            inset: 0.4,
            angle_offset_deg: 90.0,
            clear_ends: [0.0; 2],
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
    /// Walk `count` steps of `length` forward along the path, then back over the same needle
    /// holes to the anchor (D-48; the professional reference's tie-in).
    RunBack,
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
    /// Tie-off shape when it differs from the tie-in (D-48). `None` = same as `style` (files
    /// written before the field existed).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tie_off_style: Option<LockStyle>,
    /// Tie-off stitch length (mm); `None` = `length`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tie_off_length: Option<f64>,
    /// Tie-off stitch count; `None` = `count`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tie_off_count: Option<u8>,
}

impl LockSettings {
    /// Effective tie-off settings as a plain `LockSettings` (style, length and count of the
    /// tie-off; flags copied).
    pub fn tie_off_settings(&self) -> LockSettings {
        LockSettings {
            style: self.tie_off_style.unwrap_or(self.style),
            length: self.tie_off_length.unwrap_or(self.length),
            count: self.tie_off_count.unwrap_or(self.count),
            tie_off_style: None,
            tie_off_length: None,
            tie_off_count: None,
            ..self.clone()
        }
    }
}

impl Default for LockSettings {
    /// Defaults v2 (D-48), measured from a professional reference: tie-in = run-back of two
    /// 1.0 mm steps; tie-off = one 0.5 mm stitch out and back. Objects saved before keep their
    /// stored values (`back_and_forth`, 0.7 mm × 3) and sew as before.
    fn default() -> Self {
        LockSettings {
            tie_in: true,
            tie_off: true,
            style: LockStyle::RunBack,
            length: 1.0,
            count: 2,
            tie_off_style: Some(LockStyle::BackAndForth),
            tie_off_length: Some(0.5),
            tie_off_count: Some(2),
        }
    }
}
