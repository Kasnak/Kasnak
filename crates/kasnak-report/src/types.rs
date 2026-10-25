//! Public input types of the reports (JSON shapes match `@kasnak/engine-api`).

use kasnak_core::{FabricProfile, Hoop, MachineProfile, Point, Polyline, Roster, Thread};
use serde::{Deserialize, Serialize};

/// Which report to build (`ReportKind` in `@kasnak/engine-api`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReportKind {
    /// Production worksheet for the machine operator (OU-04).
    #[default]
    Worksheet,
    /// Customer approval sheet with the product mock-up (OU-05).
    Approval,
    /// True-size placement print (OU-07, HO-06).
    Placement,
    /// Order sheet of a multi-hoop design (D-58): numbered hoop map, per-hooping counts,
    /// registration-mark positions and the re-hooping steps.
    Hoopings,
}

/// Paper size.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PageSize {
    /// ISO A4, 210 × 297 mm.
    #[default]
    A4,
    /// US Letter, 8.5 × 11 in (215.9 × 279.4 mm).
    Letter,
}

impl PageSize {
    /// Portrait width and height in mm.
    pub fn size_mm(self) -> (f64, f64) {
        match self {
            PageSize::A4 => (210.0, 297.0),
            PageSize::Letter => (215.9, 279.4),
        }
    }
}

/// Units used for sizes and lengths on the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Units {
    /// Millimetres (thread lengths in metres).
    #[default]
    Mm,
    /// Inches (thread lengths in yards).
    Inch,
}

/// Language of the labels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Language {
    /// English.
    #[default]
    En,
    /// Turkish.
    Tr,
}

/// Optional sections (`ReportRequest.sections`); `None` = the kind's default.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Sections {
    /// Design picture.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub picture: Option<bool>,
    /// Thread list (approval: colours of every colorway).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub colors: Option<bool>,
    /// Colour sequence (one row per colour block).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sequence: Option<bool>,
    /// Machine stops and their reasons.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stops: Option<bool>,
    /// Fabric with backing / topping advice (EF-19).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fabric: Option<bool>,
    /// Hoop (placement print: the hoop outline).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hoop: Option<bool>,
    /// Needle numbers (CO-14).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub needles: Option<bool>,
    /// Thread usage per spool (CO-13).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thread_usage: Option<bool>,
    /// Notes (request notes and design notes).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<bool>,
    /// Team-names roster (D-56), worksheet.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub roster: Option<bool>,
    /// Guide objects (D-54) as thin dashed outlines on pictures and the placement print.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub guides: Option<bool>,
}

/// A printable PDF report request (`ReportRequest` in `@kasnak/engine-api`).
///
/// The binary members of the TypeScript type (`logo`, `mockup_png`) never travel in JSON: they
/// are separate byte arguments of [`report`](crate::report). If an adapter still sends them as
/// JSON members they are ignored.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ReportRequest {
    /// Which report.
    pub kind: ReportKind,
    /// Colorway index (CO-08, D-49); `None` = the main palette. Validated by the engine.
    pub colorway: Option<usize>,
    /// Paper size (default A4).
    pub page: PageSize,
    /// Units (default mm).
    pub units: Units,
    /// Label language (default English).
    pub language: Language,
    /// Company name for the header (OU-06).
    pub company: Option<String>,
    /// Customer name (approval sheet; also shown on the worksheet).
    pub customer: Option<String>,
    /// Free notes printed on the report.
    pub notes: Option<String>,
    /// Sections to include; missing = the kind's defaults.
    pub sections: Sections,
}

/// Thread consumption of one palette slot (CO-13; `ThreadUsage` in `@kasnak/engine-api`).
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ThreadUsage {
    /// Palette index.
    pub thread: usize,
    /// Needle penetrations sewn with this thread.
    pub stitches: usize,
    /// Top thread length in metres.
    pub top_m: f64,
    /// Bobbin thread length in metres.
    pub bobbin_m: f64,
}

/// Numbers and resolved profiles the engine knows and the report prints.
///
/// [`ReportStats::from_pattern`] fills everything that can be derived from the design and the
/// planned pattern; the engine then sets [`estimated_seconds`](Self::estimated_seconds),
/// [`thread_usage`](Self::thread_usage) and, when it knows better, the profiles and
/// [`block_slots`](Self::block_slots).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ReportStats {
    /// Width of the stitched area (needle drops only, mm).
    pub width_mm: f64,
    /// Height of the stitched area (needle drops only, mm).
    pub height_mm: f64,
    /// Needle penetrations.
    pub stitch_count: usize,
    /// Jumps.
    pub jump_count: usize,
    /// Trims.
    pub trim_count: usize,
    /// Colour changes.
    pub color_changes: usize,
    /// Machine stops that are not colour changes (appliqué, `Stop` connectors).
    pub stops: usize,
    /// Estimated sewing time (s); 0 = unknown (the line is left out).
    pub estimated_seconds: f64,
    /// The palette as seen in the requested colorway, in slot order (`Design::colorway_palette`).
    /// Empty = computed from the design and `ReportRequest::colorway`.
    pub palette: Vec<Thread>,
    /// Palette slot of every colour block of the pattern, in sewing order (`None` = unknown,
    /// e.g. imported stitches). Empty = derived by matching block threads to the palette.
    pub block_slots: Vec<Option<usize>>,
    /// Thread usage per palette slot (CO-13), slots in order of first use. Empty = the usage
    /// columns are left out.
    pub thread_usage: Vec<ThreadUsage>,
    /// Resolved machine profile (built-in or the design's `custom_machine`).
    pub machine: Option<MachineProfile>,
    /// Resolved hoop (machine hoop or the design's `custom_hoop`), if one is chosen.
    pub hoop: Option<Hoop>,
    /// Resolved fabric profile (built-in or the design's `custom_fabric`).
    pub fabric: Option<FabricProfile>,
    /// Outlines of the guide objects (D-54; design mm), drawn thin and dashed, never stitched.
    /// Empty = nothing drawn.
    pub guides: Vec<Polyline>,
    /// Team-names roster (D-56) for the worksheet; `None` = the design's own roster, if any.
    pub roster: Option<Roster>,
    /// The hoopings of a multi-hoop design in sewing order (D-58), for the `hoopings` order
    /// sheet. Empty = the design is sewn in one hooping.
    pub hoopings: Vec<HoopingSheetEntry>,
    /// Appliqué fabric pieces drawn under the stitches of every design picture (AP-07;
    /// `Engine::applique_fabrics`). Never in JSON. Empty = pictures as before.
    #[serde(skip)]
    pub fabrics: Vec<kasnak_render::FabricRegion>,
}

/// One hooping of a multi-hoop design on the order sheet (D-58). The engine fills it from its
/// hooping plan; positions are design mm.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct HoopingSheetEntry {
    /// `Hooping::name`; empty = "Hooping k".
    pub name: String,
    /// The hoop of this hooping (`None` = unknown: no outline is drawn).
    pub hoop: Option<Hoop>,
    /// Hoop centre (design mm).
    pub center: Point,
    /// Hoop rotation (degrees, clockwise), as `Hooping::rotation_deg`.
    pub rotation_deg: f64,
    /// Needle penetrations of this hooping's file.
    pub stitch_count: usize,
    /// Threads of this hooping's colour blocks, in sewing order.
    pub threads: Vec<Thread>,
    /// Estimated sewing time (s); 0 = unknown.
    pub estimated_seconds: f64,
    /// Registration marks sewn by an earlier hooping that this hooping is aligned to (design
    /// mm; they are sewn again first in this hooping).
    pub marks_in: Vec<Point>,
    /// Registration marks sewn last in this hooping for a later one (design mm).
    pub marks_out: Vec<Point>,
    /// Outlines of the parts sewn in this hooping (design mm), shaded on the map.
    pub outlines: Vec<Polyline>,
    /// Machine file of this hooping (e.g. `"Rose - 2 of 3.dst"`), if known.
    pub file: Option<String>,
}

/// One design on a contact sheet (LB-04). Filled by the desktop library from a `LibraryEntry`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ContactEntry {
    /// Display name (usually the file name without extension).
    pub name: String,
    /// Lower-case file extension without dot (`"kas"`, `"dst"`…); empty = not shown.
    pub ext: String,
    /// Thumbnail as PNG or JPEG bytes (`None` = a placeholder box). Never in JSON.
    #[serde(skip)]
    pub thumbnail: Option<Vec<u8>>,
    /// Stitched width (mm).
    pub width_mm: Option<f64>,
    /// Stitched height (mm).
    pub height_mm: Option<f64>,
    /// Needle penetrations.
    pub stitch_count: Option<u64>,
    /// Colour blocks.
    pub color_count: Option<u32>,
    /// Threads in sewing order (swatches; at most 16 are drawn).
    pub threads: Vec<Thread>,
    /// Error text when the file could not be read (printed instead of the numbers).
    pub error: Option<String>,
}

/// Options of a contact sheet (LB-04).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ContactOptions {
    /// Paper size.
    pub page: PageSize,
    /// Units of the sizes.
    pub units: Units,
    /// Label language.
    pub language: Language,
    /// Heading (e.g. the folder name); `None` = "Design catalogue".
    pub title: Option<String>,
    /// Company name in the header.
    pub company: Option<String>,
    /// Thumbnails per row (2–6); `None` = 4.
    pub columns: Option<u32>,
}
