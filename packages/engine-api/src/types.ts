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
}

export interface FillParams {
  angle_deg: number;
  spacing: number;
  stitch_length: number;
  stagger: number;
  pull_comp: number;
  min_segment: number;
  travel_inset: number;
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
}

export type StitchKind =
  | ({ type: 'run' } & RunParams)
  | ({ type: 'satin' } & SatinParams)
  | ({ type: 'fill' } & FillParams)
  | ({ type: 'contour' } & ContourParams)
  | ({ type: 'applique' } & AppliqueParams)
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

export type LockStyle = 'back_and_forth' | 'triangle' | 'none';

export interface LockSettings {
  tie_in: boolean;
  tie_off: boolean;
  style: LockStyle;
  length: number;
  count: number;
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
}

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
  | { type: 'batch'; commands: Command[]; label: string };

// ----- profiles --------------------------------------------------------------------------

export interface Hoop {
  id: string;
  name: string;
  width: number;
  height: number;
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

export type Format = 'dst' | 'vp3' | 'pes' | 'jef' | 'exp';

export const FORMATS: { id: Format; name: string }[] = [
  { id: 'vp3', name: 'Pfaff / Husqvarna VP3' },
  { id: 'dst', name: 'Tajima DST' },
  { id: 'pes', name: 'Brother PES' },
  { id: 'jef', name: 'Janome JEF' },
  { id: 'exp', name: 'Melco EXP' },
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
}
