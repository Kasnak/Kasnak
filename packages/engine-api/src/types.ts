// Kasnak engine JSON types.
//
// These mirror the `serde_json` encoding of `kasnak-core` (and a few `kasnak-engine` types)
// exactly: enums are internally tagged with `"type"` (or `"mode"` / `"source"` where noted),
// snake_case names, millimetres, Y axis down, colors as '#rrggbb'.
// Owned by the PM. Changes must stay in sync with the Rust crates (see docs/contracts.md).

export type ObjectId = string; // UUID

export interface Point {
  x: number;
  y: number;
}

export interface Rect {
  min: Point;
  max: Point;
}

/** SVG matrix [a, b, c, d, e, f]: x' = a*x + c*y + e, y' = b*x + d*y + f. */
export type Affine = [number, number, number, number, number, number];

export const IDENTITY: Affine = [1, 0, 0, 1, 0, 0];

// ----- threads ---------------------------------------------------------------------------

export interface Thread {
  /** '#rrggbb' */
  color: string;
  name: string;
  brand?: string;
  code?: string;
}

export interface ThreadChart {
  id: string;
  name: string;
  threads: Thread[];
}

// ----- paths -----------------------------------------------------------------------------

export type NodeKind = 'corner' | 'smooth' | 'symmetric';

export interface PathNode {
  p: Point;
  /** Incoming handle, absolute position. */
  h_in?: Point;
  /** Outgoing handle, absolute position. */
  h_out?: Point;
  kind: NodeKind;
}

export interface SubPath {
  nodes: PathNode[];
  closed: boolean;
}

export interface Path {
  subpaths: SubPath[];
}

export interface Polyline {
  points: Point[];
  /** Implicit closing segment; the first point is not repeated. */
  closed: boolean;
}

// ----- stitches --------------------------------------------------------------------------

export type CmdKind = 'stitch' | 'jump' | 'trim' | 'color_change' | 'stop' | 'end';

export interface StitchCmd {
  x: number;
  y: number;
  kind: CmdKind;
}

// ----- text ------------------------------------------------------------------------------

export type FontRef =
  | { source: 'builtin'; name: string }
  | { source: 'system'; family: string; bold: boolean; italic: boolean }
  | { source: 'embedded'; asset: string };

export type Baseline =
  | { type: 'straight' }
  | { type: 'arc'; radius: number; clockwise: boolean }
  | { type: 'circle'; radius: number }
  | { type: 'path'; path: Path };

export type TextAlign = 'left' | 'center' | 'right';
export type GlyphStitch = 'auto' | 'satin' | 'fill' | 'run';

export interface TextSpec {
  /** '\n' starts a new line. */
  text: string;
  font: FontRef;
  /** Capital letter height (mm). */
  height_mm: number;
  letter_spacing: number;
  /** Factor of height_mm. */
  line_spacing: number;
  baseline: Baseline;
  align: TextAlign;
  glyph_stitch: GlyphStitch;
  /** 1.0 = normal, > 1 bolder. */
  weight: number;
  /** null = automatic; number = stitch angle (degrees) for fill and satin glyphs, in the glyph frame. */
  angle_deg: number | null;
}

// ----- shapes ----------------------------------------------------------------------------

export type Shape =
  | { type: 'path'; path: Path }
  | { type: 'column'; rail_a: Path; rail_b: Path; rungs: [Point, Point][] }
  | { type: 'points'; points: Point[] }
  | ({ type: 'text' } & TextSpec)
  | { type: 'stitches'; stitches: StitchCmd[] };

// ----- stitch parameters -----------------------------------------------------------------

export interface RunParams {
  length: number;
  /** 1 = run, 3 = bean. */
  repeats: number;
  /** Look of the line (D-45). Missing = plain. */
  style?: RunStyle;
  /** Whole-line repeats (IN-11): open lines alternate direction, closed lines go round again. Missing = 1. */
  passes?: number;
}

/** Look of a running-stitch line (D-45). Random variation is seeded from the object id. */
export type RunStyle =
  | { type: 'plain' }
  | { type: 'back' }
  | { type: 'stem'; width: number }
  | { type: 'blanket'; tooth_length: number; spacing: number; flip: boolean }
  | { type: 'alternating'; every: number }
  | { type: 'handmade'; randomness: number };

export type RunStyleName = RunStyle['type'];

/** Satin corner style (EF-14). */
export type CornerStyle = 'fan' | 'mitre' | 'cap' | 'overlap';

/** Which edges an effect applies to: satin rail A / B sides, fill row starts / ends. */
export type EdgeSides = 'both' | 'a' | 'b';

/** Rough / fluffy edges (DE-01). */
export interface RoughEdge {
  /** Maximum inward shortening of edge stitches (mm). */
  amount: number;
  /** 0 = regular, 1 = fully random. */
  randomness: number;
  sides: EdgeSides;
}

/** Gradient density (FS-17): spacing multipliers at positions 0..1 along the stitch progression. */
export interface DensityProfile {
  stops: { at: number; factor: number }[];
}

export interface SatinParams {
  spacing: number;
  pull_comp: number;
  pull_comp_percent: number;
  short_stitches: boolean;
  split_width: number;
  /** Column width when the path is a centre line (open paths, or closed with centre_line). */
  width: number;
  /** Closed path = satin border loop along it (true) instead of auto columns filling it. */
  centre_line: boolean;
  /** null = automatic (stitches turn with the shape); number = fixed stitch angle in degrees (0 = horizontal, clockwise positive). */
  angle_deg: number | null;
  // ----- wave K2 (D-45). Optional: missing in older designs = old behaviour. -----
  /** Automatic spacing by column width (EF-09); `spacing` applies at ~4 mm. Missing = false; new objects true. */
  auto_spacing?: boolean;
  /** Independent pull compensation [rail A side, rail B side] (mm); null = linked (`pull_comp`). */
  pull_comp_sides?: [number, number] | null;
  /** Push compensation (mm); null = automatic. Missing = 0 (off); new objects null. */
  push_comp?: number | null;
  corner?: CornerStyle;
  /** Raised satin: stacked passes (OS-10). Missing = 1. */
  layers?: number;
  /** Rows along the column instead of across (OS-12). */
  along?: boolean;
  /** Let the machine split long satin stitches (EF-13). */
  keep_long?: boolean;
  rough_edge?: RoughEdge | null;
  density_profile?: DensityProfile | null;
}

export interface FillParams {
  angle_deg: number;
  spacing: number;
  stitch_length: number;
  stagger: number;
  pull_comp: number;
  min_segment: number;
  travel_inset: number;
  /** Random needle offset 0..1 (FS-02). Missing = 0. */
  random_offset?: number;
  rough_edge?: RoughEdge | null;
  density_profile?: DensityProfile | null;
}

export interface ContourParams {
  spacing: number;
  stitch_length: number;
  spiral: boolean;
  inward: boolean;
}

export interface AppliqueParams {
  tack_down_width: number;
  cover_width: number;
  cover_spacing: number;
  stops: boolean;
  /** Cover stitch (AP-03). Missing = satin. */
  cover?: AppliqueCover;
  /** Start with a cutting line + stop (AP-04). */
  cut_line?: boolean;
}

export type AppliqueCover = 'satin' | 'blanket' | 'triple_run' | 'none';

/** Stipple / meander fill (FS-12). */
export interface StippleParams {
  spacing: number;
  stitch_length: number;
  /** 1 = run, 3 = bean. */
  repeats: number;
  /** Look of the wandering line (FS-12). Missing = plain. */
  style?: RunStyle;
}

/** Cross-stitch fill (FS-13). */
export interface CrossParams {
  /** Grid cell (mm). */
  cell: number;
  repeats: number;
  /** Minimum inside fraction of a cell (0..1). */
  coverage: number;
  /** Align the grid to the design origin. */
  design_grid: boolean;
}

export type OpenPattern = 'zigzag' | 'comb' | 'parallel' | 'grid' | 'coil' | 'concentric' | 'string';

/** Open (light) fill (FS-14); also the knockdown base (FS-16, pattern 'grid'). */
export interface OpenFillParams {
  pattern: OpenPattern;
  angle_deg: number;
  spacing: number;
  stitch_length: number;
  /** Route travel along the outline (DE-03). */
  trapunto: boolean;
}

export type StitchKind =
  | ({ type: 'run' } & RunParams)
  | ({ type: 'satin' } & SatinParams)
  | ({ type: 'fill' } & FillParams)
  | ({ type: 'contour' } & ContourParams)
  | ({ type: 'applique' } & AppliqueParams)
  | ({ type: 'stipple' } & StippleParams)
  | ({ type: 'cross' } & CrossParams)
  | ({ type: 'open_fill' } & OpenFillParams)
  | { type: 'manual' }
  | { type: 'imported' };

export type StitchKindName = StitchKind['type'];

export type UnderlayKind = 'center_run' | 'edge_run' | 'zig_zag' | 'double_zig_zag' | 'tatami';

export interface UnderlayLayer {
  kind: UnderlayKind;
  spacing: number;
  stitch_length: number;
  inset: number;
  angle_offset_deg: number;
}

/** Tagged with "mode". */
export type Underlay = { mode: 'auto' } | { mode: 'none' } | { mode: 'manual'; layers: UnderlayLayer[] };

/** 'run_back' (D-48): `count` steps of `length` forward along the path, then back over the same holes. */
export type LockStyle = 'back_and_forth' | 'triangle' | 'run_back' | 'none';

export interface LockSettings {
  tie_in: boolean;
  tie_off: boolean;
  style: LockStyle;
  length: number;
  count: number;
  /** Tie-off shape / length / count when different from the tie-in (D-48); missing = same. */
  tie_off_style?: LockStyle | null;
  tie_off_length?: number | null;
  tie_off_count?: number | null;
}

// ----- objects & design ------------------------------------------------------------------

export interface KObject {
  id: ObjectId;
  name: string;
  /** Index into Design.palette. */
  thread: number;
  shape: Shape;
  /** Omitted when identity. */
  transform?: Affine;
  stitch: StitchKind;
  underlay: Underlay;
  locks: LockSettings;
  entry?: Point;
  exit?: Point;
  visible: boolean;
  locked: boolean;
  /** Stitch-direction lines across a closed fill/satin (IN-09), shape coordinates (before transform). */
  angle_lines?: [Point, Point][];
  /** Remove stitching hidden under objects sewn later (EF-20). */
  remove_overlaps?: boolean;
  /** Connection to the next object (SQ-06). Missing = 'auto'. */
  connector?: Connector;
}

/** How the machine gets from an object to the next (SQ-06). */
export type Connector = 'auto' | 'trim' | 'travel' | 'stop';

export type GroupId = string; // UUID

/** Named group (D-43): editing aid only; never changes sewing order. An object is in at most one group. */
export interface Group {
  id: GroupId;
  name: string;
  parent?: GroupId | null;
  /** Objects directly in this group. */
  members: ObjectId[];
  collapsed?: boolean;
}

/** Guide line (CV-05): horizontal at y = position or vertical at x = position (mm). */
export interface Guide {
  orientation: 'horizontal' | 'vertical';
  position: number;
}

/** Design start / end point (SQ-11). */
export type Anchor = { type: 'auto' } | { type: 'centre' } | { type: 'point'; at: Point };

export interface DesignMeta {
  name: string;
  author: string;
  notes: string;
  created: string | null;
  modified: string | null;
}

export interface DesignSettings {
  machine: string;
  hoop: string | null;
  fabric: string;
  travel_threshold: number;
  trim_threshold: number | null;
  thread_chart: string | null;
  /** Generation defaults version the design was made with (D-31). */
  defaults_version: number;
  /** User hoop copied into the design (HO-03, D-44); used when `hoop === custom_hoop.id`. */
  custom_hoop?: Hoop | null;
  /** User fabric copied into the design (EF-18, D-44); used when `fabric === custom_fabric.id`. */
  custom_fabric?: FabricProfile | null;
  /** Missing = auto. */
  start?: Anchor;
  end?: Anchor;
  /** Longest hidden-travel stitch (mm, SQ-07). Missing = 2.5. */
  travel_length?: number;
  /** Fabric colour of the main colorway ('#rrggbb', CO-08); null = app default. */
  fabric_color?: string | null;
  /** Needle per palette slot for multi-needle machines (1-based; 0 / missing = unassigned, CO-14). */
  needles?: number[];
  /** User machine profile copied into the design (OU-03, D-44); used when `machine === custom_machine.id`. */
  custom_machine?: MachineProfile | null;
}

/** Alternative colour version of a design (CO-08, D-49). The palette is the main colorway. */
export interface Colorway {
  name: string;
  /** threads[slot] replaces palette slot `slot`; null / missing = same as the palette. */
  threads: (Thread | null)[];
  /** Fabric colour of this version; null = settings.fabric_color. */
  fabric_color?: string | null;
}

/** Design origin (0,0) is the hoop centre. */
export interface Design {
  meta: DesignMeta;
  settings: DesignSettings;
  palette: Thread[];
  /** Sewing order. */
  objects: KObject[];
  /** Optional tracing image under the design (D-36). */
  backdrop?: Backdrop | null;
  /** Object groups (D-43). Missing = none. */
  groups?: Group[];
  /** Guide lines (CV-05). Missing = none. */
  guides?: Guide[];
  /** Alternative colorways (CO-08, D-49). Missing = none. */
  colorways?: Colorway[];
}

/** Tracing image placed under the design; bytes are an engine asset (D-36). */
export interface Backdrop {
  /** Asset name (see EngineApi.putAsset / getAsset). */
  asset: string;
  /** Centre of the image in design mm. */
  center: Point;
  width: number;
  height: number;
  rotation_deg: number;
  /** 0..1 */
  opacity: number;
  visible: boolean;
  locked: boolean;
}

// ----- commands --------------------------------------------------------------------------

export type Command =
  | { type: 'add_object'; object: KObject; index?: number | null }
  | { type: 'update_object'; object: KObject }
  | { type: 'remove_objects'; ids: ObjectId[] }
  | { type: 'reorder'; ids: ObjectId[] }
  | { type: 'set_palette'; palette: Thread[] }
  | { type: 'set_settings'; settings: DesignSettings }
  | { type: 'set_meta'; meta: DesignMeta }
  | { type: 'set_backdrop'; backdrop: Backdrop | null }
  | { type: 'set_groups'; groups: Group[] }
  | { type: 'set_guides'; guides: Guide[] }
  | { type: 'set_colorways'; colorways: Colorway[] }
  | { type: 'batch'; commands: Command[]; label: string };

// ----- profiles --------------------------------------------------------------------------

export interface Hoop {
  id: string;
  name: string;
  width: number;
  height: number;
  /** Sewing-field shape. Missing = 'rect'. */
  shape?: 'rect' | 'oval';
}

export type ColorChangeMode = 'stop' | 'needle_change';
export type TrimMode = { type: 'command' } | { type: 'jumps'; count: number } | { type: 'none' };

export interface MachineProfile {
  id: string;
  brand: string;
  model: string;
  /** Extensions, preferred first. */
  formats: string[];
  needles: number;
  trimmer: boolean;
  color_change: ColorChangeMode;
  trim_mode: TrimMode;
  max_stitch: number;
  min_stitch: number;
  max_jump: number;
  trim_threshold: number;
  hoops: Hoop[];
  notes: string;
}

export type UnderlayStrength = 'light' | 'standard' | 'strong';

export interface FabricProfile {
  id: string;
  name: string;
  spacing_factor: number;
  pull_comp_add: number;
  underlay: UnderlayStrength;
  notes: string;
  /** Sewn on a cap frame (centre-out order, no reordering). Missing = false. */
  cap?: boolean;
}

// ----- engine results --------------------------------------------------------------------

export interface DesignStats {
  object_count: number;
  stitch_count: number;
  jump_count: number;
  trim_count: number;
  color_changes: number;
  stops: number;
  /** Colour blocks in sewing order (= color_changes + 1). */
  thread_count: number;
  /** Number of different threads (spools) used. */
  distinct_threads: number;
  width_mm: number;
  height_mm: number;
  estimated_seconds: number;
  /** Thread used per palette slot (CO-13), in sewing order of first use. Missing in older engines. */
  thread_usage?: ThreadUsage[];
}

/** Thread consumption of one palette slot (CO-13). */
export interface ThreadUsage {
  /** Palette index. */
  thread: number;
  stitches: number;
  /** Top thread length in metres (stitch path + take-up allowance per penetration). */
  top_m: number;
  /** Estimated bobbin thread in metres. */
  bobbin_m: number;
}

export type Severity = 'info' | 'warning' | 'error';

export interface Warning {
  severity: Severity;
  /** Stable code, e.g. 'hoop_too_small'. */
  code: string;
  message: string;
  object: ObjectId | null;
  position: Point | null;
}

export interface FontList {
  builtin: string[];
  system: string[];
}

/** Machine formats Kasnak writes (export). */
export type Format = 'dst' | 'vp3' | 'pes' | 'jef' | 'exp' | 'tap';

export const FORMATS: { id: Format; name: string }[] = [
  { id: 'vp3', name: 'Pfaff / Husqvarna VP3' },
  { id: 'dst', name: 'Tajima DST' },
  { id: 'pes', name: 'Brother PES' },
  { id: 'jef', name: 'Janome JEF' },
  { id: 'exp', name: 'Melco EXP' },
  { id: 'tap', name: 'Happy TAP' },
];

/** Machine formats Kasnak opens but does not write (OU-02, K3). */
export const READ_ONLY_FORMATS: { ext: string; name: string }[] = [
  { ext: 'sew', name: 'Janome SEW' },
  { ext: 'u01', name: 'Barudan U01' },
];

/** Every machine-file extension Kasnak can open (lower case, no dot). */
export const READABLE_MACHINE_EXTENSIONS: string[] = [
  ...FORMATS.map((f) => f.id as string),
  ...READ_ONLY_FORMATS.map((f) => f.ext),
];

// ----- options ---------------------------------------------------------------------------

export interface AutoDigitizeOptions {
  width_mm: number;
  max_colors: number;
  remove_background: boolean;
  /** 0 = simple, 1 = fine detail. */
  detail: number;
  min_region_mm2: number;
  /** Add one contrasting contour around every visible region boundary (sewn last). */
  outlines: boolean;
  /** Heuristic preset; 'auto' picks illustration or logo (never photo). */
  style: 'auto' | 'logo' | 'illustration' | 'photo';
  /** Detect dark thin strokes as line art (sewn last as run/bean/satin line). */
  line_art: 'auto' | 'on' | 'off';
  /** Contour thread '#rrggbb'; null = darkest line-art colour, else #1b1b1b. */
  outline_color: string | null;
  /** Contour stitch: running, triple (bean) or satin line. */
  outline_style: 'run' | 'bean' | 'satin';
  /** Satin contour width (mm, 0.3–10). */
  outline_width_mm: number;
  // ----- wave K1 image track (D-46). Optional; missing = unchanged image. -----
  /** Crop in image pixels, applied first; null = whole image (AD-03). */
  crop?: { x: number; y: number; width: number; height: number } | null;
  /** -1..1, 0 = unchanged (AD-04). */
  brightness?: number;
  /** -1..1, 0 = unchanged (AD-04). */
  contrast?: number;
  /** 0..1, 0 = off (AD-04). */
  sharpen?: number;
  /** Match region colours to this thread chart id while digitizing (AD-05); null = image colours. */
  thread_chart?: string | null;
  /** Click-to-digitize only (IN-20): what the clicked region becomes. Missing = 'fill'. */
  region_mode?: RegionMode;
}

/** Click-to-digitize mode (IN-20). */
export type RegionMode = 'fill' | 'satin' | 'centre_run' | 'outline_run';

/** Colour-reduction preview of an image (AD-04). */
export interface ColorPreview {
  /** PNG of the reduced image (longest side ≤ 512 px), after crop / adjustments / background removal. */
  png: Uint8Array;
  width_px: number;
  height_px: number;
  /** Final colours ('#rrggbb'), largest area first; thread-matched when `thread_chart` is set. */
  palette: string[];
  /** Thread names when matched to a chart (same order as palette), else empty. */
  thread_names: string[];
}

/** Boolean operation on closed paths (AR-09…AR-11). `xor` keeps the non-overlapping parts. */
export type BoolOp = 'union' | 'subtract' | 'intersect' | 'xor';

/** Offset corner join. */
export type JoinStyle = 'round' | 'miter' | 'bevel';

/** Stitch coverage grid of the whole design (CV-23, EF-20). */
export interface DensityGrid {
  /** Top-left corner of cell (0, 0) in design mm. */
  origin: Point;
  /** Cell size (mm). */
  cell: number;
  cols: number;
  rows: number;
  /** Row-major, cols × rows: how many thread layers cover each cell (0..255, saturating). */
  layers: Uint8Array;
}

/** Result of analysing an image before auto-digitizing (kasnak_image::ImageInfo). */
export interface ImageInfo {
  width_px: number;
  height_px: number;
  has_transparency: boolean;
  /** Detected background color ('#rrggbb'), removed when remove_background is on. */
  background: string | null;
  /** Content size after background removal (px); design height = width_mm × h / w. */
  content_width_px: number;
  content_height_px: number;
  /** Suggested max_colors. */
  suggested_colors: number;
  /** Main colors, most frequent first. */
  palette: string[];
}

export interface SvgImportOptions {
  target_width_mm: number | null;
  center: boolean;
}

export interface RenderOptions {
  width_px: number;
  height_px: number;
  /** '#rrggbb' or null = transparent. */
  background: string | null;
  realistic: boolean;
  show_jumps: boolean;
  padding_px: number;
  /** Render colorway `n` (CO-08); null / missing = main palette. */
  colorway?: number | null;
}

/** Machine-file export options (K3). */
export interface ExportOptions {
  /** Write colorway `n` (CO-08); null = main palette. */
  colorway?: number | null;
}

/** Options for opening machine files (IO-07). All optional; missing = keep the file as it is. */
/** What machine-file import options changed (kasnak_formats::ImportReport). */
export interface ImportReport {
  removed_stitches: number;
  merged_blocks: number;
  mapped_threads: number;
  /** Largest CIEDE2000 difference of the chart replacements; 0 when none. */
  max_delta_e: number;
  /** Damage skipped by lenient reading and other notes; empty for a clean file. */
  warnings: string[];
}

/** A user thread chart read from CSV or .kasthreads (CO-05, D-51). */
export interface ImportedChart {
  chart: ThreadChart;
  brand: string | null;
  /** Rows that could not be read ("line N: …"). */
  skipped: string[];
}

/** One row of a chart-to-chart conversion table (CO-06). */
export interface ConversionRow {
  from_index: number;
  from: Thread;
  /** null when the target chart is empty. */
  to_index: number | null;
  to: Thread | null;
  delta_e: number | null;
}

export interface MachineImportOptions {
  /** Drop stitches shorter than this (mm); 0 = keep all. */
  min_stitch?: number;
  /** Merge consecutive colour blocks of the same colour. */
  merge_same_color?: boolean;
  /** Map the file's colours to this thread chart id; null = keep. */
  thread_chart?: string | null;
  /** Read past recoverable errors (truncated or odd files) instead of failing. */
  lenient?: boolean;
}

/** Vector export (OU-11, AP-05). */
export interface VectorExportOptions {
  format: 'svg' | 'dxf';
  /** outlines = object outlines; stitches = stitch lines; applique_pieces = cut lines of appliqué fabric pieces. */
  content: 'outlines' | 'stitches' | 'applique_pieces';
  /** Mirror horizontally (for cutting from the back of the fabric). */
  mirror?: boolean;
  colorway?: number | null;
}

export type ReportKind = 'worksheet' | 'approval' | 'placement';

/** A printable PDF report (OU-04 worksheet, OU-05 approval sheet, OU-07 true-size placement print). */
export interface ReportRequest {
  kind: ReportKind;
  colorway?: number | null;
  page?: 'a4' | 'letter';
  units?: 'mm' | 'inch';
  language?: 'en' | 'tr';
  /** Company name and logo (PNG / JPEG bytes) for the header (OU-06). */
  company?: string;
  logo?: Uint8Array | null;
  customer?: string;
  notes?: string;
  /** Approval sheet: product mock-up rendered by the UI (D-37), PNG bytes. */
  mockup_png?: Uint8Array | null;
  /** Sections to include; missing = the kind's defaults. */
  sections?: Partial<Record<'picture' | 'colors' | 'sequence' | 'stops' | 'fabric' | 'hoop' | 'needles' | 'thread_usage' | 'notes', boolean>>;
}
