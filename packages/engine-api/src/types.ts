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
/** 'outline' (D-64): hollow letters, both stroke edges as running stitches sewn twice. */
export type GlyphStitch = 'auto' | 'satin' | 'fill' | 'run' | 'outline';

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
  // ----- wave K4 (D-54, D-56). Optional; missing = no effect. -----
  /** Per-letter adjustments (LT-10). */
  glyph_overrides?: GlyphOverride[];
  /** Border around the letters (LT-17). */
  border?: TextBorder | null;
  /** Drop shadow (LT-17). */
  shadow?: TextShadow | null;
  /** Palette indices cycled letter by letter (LT-17). */
  alternate_threads?: number[];
  /** Letters stacked top to bottom (LT-19). */
  vertical?: boolean;
  /** Sewing order of the letters (LT-14). Missing = 'auto'. */
  letter_order?: LetterOrder;
  /** Personalisation field: roster column name (LT-22, D-56). */
  placeholder?: string | null;
}

/** Per-letter adjustment (LT-10). `index` counts characters of `text`, '\n' excluded. */
export interface GlyphOverride {
  index: number;
  /** Shift in the letter's frame (mm; x along the baseline, y down). */
  offset: Point;
  rotation_deg: number;
  /** 1 = unchanged. */
  scale: number;
  /** Palette index; null = object / alternating thread. */
  thread: number | null;
}

export type BorderStitch = 'run' | 'bean' | 'satin';

export interface TextBorder {
  stitch: BorderStitch;
  /** Satin width (mm). */
  width: number;
  /** Distance from the letters (mm). */
  offset: number;
  thread: number | null;
}

export interface TextShadow {
  /** Shift (mm, y down). */
  offset: Point;
  stitch: 'fill' | 'run';
  thread: number | null;
}

export type LetterOrder = 'auto' | 'left_to_right' | 'centre_out';

/**
 * Envelope (LT-11, AR-21, D-54): the shape's bounding box (shape coordinates, before transform)
 * mapped between two cubic Bézier curves; control points in normalised box coordinates
 * (x 0 = left … 1 = right, y 0 = top … 1 = bottom).
 */
export interface Envelope {
  top: [Point, Point, Point, Point];
  bottom: [Point, Point, Point, Point];
  /** UI preset label, e.g. 'arch_up'. */
  preset?: string;
}

/** Machine function pinned to a point of an object's stitching (SM-03, D-61). */
export interface FunctionPin {
  /** Design mm; applied after the object's stitch nearest to it. */
  at: Point;
  kind: 'trim' | 'stop' | 'tie_off';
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
  /** Lean from square across the column, degrees; + = forward (wave Z, D-66). Missing = 0. */
  lean_deg?: number;
  /** Zig-zag stepping (wave Z). Missing = 'auto' (old pattern). */
  zigzag?: SatinZigzag;
  /** Top-stitch pattern (wave Z). Missing = 'plain'. */
  top?: SatinTop;
  /**
   * Multicolour satin (OS-15): lanes across the column from side A (rail A; a centre line's right
   * side) to side B, each its own colour block; underlay under the whole column. Fewer than 2 =
   * one colour (missing = old behaviour); more than 4 are ignored.
   */
  lanes?: SatinLane[];
}

/** One lane of a multicolour satin. */
export interface SatinLane {
  /** Palette index. */
  thread: number;
  /** Share of the column width (shares are normalised to sum to 1). */
  fraction: number;
}

/** auto = the pattern up to 0.2.0; even = both legs slant the same; straight = one leg square across. */
export type SatinZigzag = 'auto' | 'even' | 'straight';
/** plain satin; s_stitch = textured S-shaped crossings; zigzag = open zig-zag top. */
export type SatinTop = 'plain' | 's_stitch' | 'zigzag';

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
  // ----- wave K5 (D-60). Shape coordinates; missing = no effect. -----
  /** Radial fill centre (FS-05). */
  radial_centre?: Point | null;
  /** 1–2 guide curves the rows follow (FS-06). */
  guide_curves?: Path[];
  /** Patterned fill (FS-07). */
  texture?: FillTexture | null;
  /** Embossed stamp outlines (FS-08). */
  stamps?: Path[];
  /** User split lines (FS-09). */
  split_lines?: Path[];
}

/** Patterned fill (FS-07): a "builtin:…" pattern or a Design.motifs pattern id, tiled. */
export interface FillTexture {
  pattern: string;
  /** Tile size (mm). */
  scale: number;
  angle_deg: number;
}

/** Motif run (OS-09, D-60). */
export interface MotifRunParams {
  /** "builtin:…" or a Design.motifs id. */
  motif: string;
  /** Length of one motif (mm). */
  size: number;
  /** Gap between motifs (mm). */
  spacing: number;
  flip: boolean;
  /** Mirror every other motif. */
  alternate: boolean;
  repeats: number;
}

/** Motif fill (FS-10, FS-11, D-60). */
export interface MotifFillParams {
  motif: string;
  size: number;
  spacing_x: number;
  spacing_y: number;
  /** 0..1 of spacing_x. */
  row_offset: number;
  angle_deg: number;
  repeats: number;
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
  /** Fabric shown in previews and reports (AP-07). */
  fabric?: AppliqueFabric | null;
}

export interface AppliqueFabric {
  /** '#rrggbb' */
  color: string | null;
  /** Asset name of a fabric photo / print, tiled; wins over color. */
  image: string | null;
  name: string;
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

export type OpenPattern = 'zigzag' | 'comb' | 'parallel' | 'grid' | 'coil' | 'concentric' | 'string' | 'lattice';

/** Open (light) fill (FS-14); also the knockdown base (FS-16, pattern 'grid'). */
export interface OpenFillParams {
  pattern: OpenPattern;
  angle_deg: number;
  spacing: number;
  stitch_length: number;
  /** Route travel along the outline (DE-03). */
  trapunto: boolean;
}

/** One stripe of a tartan sett. */
export interface TartanStripe {
  /** Stripe width (mm). */
  width: number;
  /** Palette index. */
  thread: number;
}

/**
 * Tartan fill (FS-20): the sett repeats as warp stripes (rows at angle_deg) and weft stripes (rows
 * at angle_deg + 90), each layer an open tatami. One colour block per thread, in sett order.
 */
export interface TartanParams {
  /** Stripes in order; empty = one stripe in the object's thread. */
  sett: TartanStripe[];
  /** A B C → A B C B A … */
  mirror: boolean;
  angle_deg: number;
  /** Density of each layer, like FillParams.spacing. */
  spacing: number;
  stitch_length: number;
}

/** Ripple fill (MA-12): open running rows following the outline inward, or one spiral. */
export interface RippleParams {
  /** Distance between rows (mm). */
  spacing: number;
  stitch_length: number;
  /** One spiral instead of rings. */
  spiral: boolean;
  /** 1 = single run, 3 = triple run. */
  repeats: number;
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
  | ({ type: 'motif_run' } & MotifRunParams)
  | ({ type: 'motif_fill' } & MotifFillParams)
  | ({ type: 'tartan' } & TartanParams)
  | ({ type: 'ripple' } & RippleParams)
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
  /** Edge run / double zig-zag of a satin: mm left free at its start and end (joints in letters). */
  clear_ends?: [number, number];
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
  /** Fills: no edge-run underlay around outlines that objects sewn later mostly cover (set by auto-digitize). */
  skip_hidden_edge_run?: boolean;
  /** Connection to the next object (SQ-06). Missing = 'auto'. */
  connector?: Connector;
  /** Guide object: shown and printed, never stitched (OS-13, D-54). */
  guide?: boolean;
  /** Warp of the shape (LT-11, AR-21, D-54). */
  envelope?: Envelope | null;
  /** Machine functions pinned to the stitching (SM-03, D-61). */
  pins?: FunctionPin[];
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
  /** Basting run around the design (HO-10, D-58). Missing = 'off'. */
  basting?: 'off' | 'first' | 'before_first_stop';
  /** Basting distance outside the design (mm). Missing = 5. */
  basting_margin?: number;
  /** Multi-hooping settings (D-58). */
  hooping?: HoopingSettings;
  /** Free-standing lace design (SP-02, D-60). */
  lace?: boolean;
  /** "Sew exactly as listed": true = list order; false = same-thread colour blocks joined where nothing between overlaps them. Missing = by defaults version (grouped from 6 on). */
  sew_as_listed?: boolean | null;
}

/** Alternative colour version of a design (CO-08, D-49). The palette is the main colorway. */
export interface Colorway {
  name: string;
  /** threads[slot] replaces palette slot `slot`; null / missing = same as the palette. */
  threads: (Thread | null)[];
  /** Fabric colour of this version; null = settings.fabric_color. */
  fabric_color?: string | null;
}

/** Multi-hooping settings (HO-07…HO-09, D-58). */
export interface HoopingSettings {
  /** Overlap of split objects (mm). */
  overlap: number;
  /** Split along colour edges / gaps where possible. */
  prefer_edges: boolean;
  registration_marks: boolean;
  /** Baste every hooping. */
  baste_each: boolean;
}

/** One hooping of a multi-hoop design (D-58). */
export interface Hooping {
  id: string;
  name: string;
  /** A copy of the hoop (portable). */
  hoop: Hoop;
  /** Hoop centre in design mm. */
  center: Point;
  rotation_deg: number;
}

/** Embedded motif or fill-pattern tile (D-60). Built-ins ('builtin:…') are not stored here. */
export interface Motif {
  id: string;
  name: string;
  kind: 'motif' | 'pattern';
  /** Motif: run lines in a unit box (x 0..1 along, y −0.5..0.5 across). Pattern: lines of one tile (0..1) along which needle points align. */
  path: Path;
}

/** Personalisation list (LT-22, D-56). */
export interface Roster {
  columns: string[];
  /** rows[r][c]; missing cells = the preview text. */
  rows: string[][];
}

export type LinkKind =
  | { type: 'mirror'; axis: 'horizontal' | 'vertical' | 'both'; centre: Point }
  | { type: 'wreath'; count: number; centre: Point; kaleidoscope?: boolean }
  | { type: 'array'; rows: number; cols: number; dx: number; dy: number };

/** Copies kept in sync with a source object by the engine (AR-18…AR-20, D-59). */
export interface Link {
  id: string;
  source: ObjectId;
  /** Copy objects; a deleted copy leaves the nil UUID in its slot so the others keep their places. */
  copies: ObjectId[];
  kind: LinkKind;
  /** Copies follow the source's thread. Missing = true. */
  sync_thread?: boolean;
}

/** Objects sewn as one routed unit (SQ-09 branching, SQ-10 redwork, D-61). */
export interface BranchUnit {
  id: string;
  members: ObjectId[];
  redwork?: boolean;
}

/** Named stitch settings shared with the design (CU-07, D-61). */
export interface NamedStyle {
  id: string;
  name: string;
  stitch: StitchKind;
  underlay?: Underlay;
  locks?: LockSettings;
}

/** Facts about a font for the lettering UI (LT-02, LT-15, LT-16). */
export interface FontInfo {
  name: string;
  /** Recommended capital height range (mm) for good sew-outs. */
  min_height_mm: number;
  max_height_mm: number;
  /** Characters the font has. */
  chars: string[];
  /** 'stroke' fonts sew as satin columns / runs; 'outline' fonts as fills and auto satin. */
  kind: 'stroke' | 'outline';
  /** Licence of a bundled font (e.g. 'SIL OFL 1.1'), or null. */
  license: string | null;
  /** Style group for pickers. Missing in older engines. */
  category?: 'script' | 'serif' | 'sans' | 'block' | 'small' | 'other';
}

/** One machine file of a roster or multi-hoop export. */
export interface NamedFile {
  name: string;
  bytes: Uint8Array;
}

/** Built-in motif / pattern for pickers (D-60). */
export interface MotifInfo {
  id: string;
  name: string;
  kind: 'motif' | 'pattern';
  /** Drawing for a preview (same convention as Motif.path). */
  path: Path;
}

/** Engine's plan for a multi-hoop design (D-58). */
export interface HoopingPlan {
  hoopings: {
    id: string;
    stitch_count: number;
    color_count: number;
    /** Outlines of the object parts in this hooping (design mm), for the canvas preview. */
    outlines: Polyline[];
    /** Registration-mark centres (design mm) sewn first, aligning to an earlier hooping. Missing = none. */
    marks_in?: Point[];
    /** Registration-mark centres (design mm) sewn last, for the next hooping. Missing = none. */
    marks_out?: Point[];
  }[];
  /** Design areas no hooping covers (design mm); must be empty to export. */
  uncovered: Polyline[];
  warnings: Warning[];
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
  /** Hoopings of a multi-hoop design (HO-07, D-58). */
  hoopings?: Hooping[];
  /** Embedded motifs and fill patterns (D-60). */
  motifs?: Motif[];
  /** Personalisation list (LT-22, D-56). */
  roster?: Roster | null;
  /** Linked copies: symmetry, wreaths, arrays (D-59). */
  links?: Link[];
  /** Branching / redwork units (D-61). */
  branches?: BranchUnit[];
  /** Named stitch styles shared with the design (CU-07, D-61). */
  styles?: NamedStyle[];
  /** Issues the user decided to leave (wave Z, D-66). */
  hidden_issues?: HiddenIssue[];
  /** Notes pinned on the canvas; never sewn, exported or rendered. Missing = none. */
  comments?: DesignComment[];
}

/** A note pinned on the canvas (`Design.comments`). Its canvas number is its list position + 1. */
export interface DesignComment {
  /** UUID. */
  id: string;
  /** Pin position (design mm); follows the attached object when the object moves. */
  at: Point;
  text: string;
  /** The object it is about; cleared (detached) when the object is deleted. */
  object?: ObjectId | null;
  resolved?: boolean;
  /** Missing = 'user'. */
  author?: 'user' | 'assistant';
  /** RFC 3339, when known. */
  created?: string | null;
}

/** A hidden validation issue: warning code + object (null = design-wide). */
export interface HiddenIssue {
  code: string;
  object?: ObjectId | null;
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
  | { type: 'set_hoopings'; hoopings: Hooping[] }
  | { type: 'set_motifs'; motifs: Motif[] }
  | { type: 'set_roster'; roster: Roster | null }
  | { type: 'set_links'; links: Link[] }
  | { type: 'set_branches'; branches: BranchUnit[] }
  | { type: 'set_styles'; styles: NamedStyle[] }
  | { type: 'set_hidden_issues'; hidden: HiddenIssue[] }
  | { type: 'set_comments'; comments: DesignComment[] }
  | { type: 'batch'; commands: Command[]; label: string };

// ----- profiles --------------------------------------------------------------------------

export interface Hoop {
  id: string;
  name: string;
  width: number;
  height: number;
  /** Sewing-field shape. Missing = 'rect'. */
  shape?: 'rect' | 'oval';
  /** Built-in list (MA-01): true = comes with the machine, false = sold separately, missing = unknown. */
  included?: boolean | null;
  /** An older built-in size kept so designs that chose it still open; listed last. */
  legacy?: boolean;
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
  /** Where design checks draw the line (wave Z, D-66). Missing = built-in limits. */
  check_limits?: CheckLimits | null;
  /** Built-in list (MA-01): machine class; missing for user machines and the generic profiles. */
  class?: MachineClass | null;
  /** Sewing heads of multi-head machines. */
  heads?: number | null;
  /** Top speed from the maker's specifications (stitches per minute). */
  speed?: number | null;
  /** A cap frame is available. */
  cap?: boolean;
  /** Public pages the specifications come from. */
  sources?: string[];
  /** The specifications could not be confirmed (shown as unverified). */
  unverified?: boolean;
}

/** Classes of the built-in machine list (MA-01). */
export type MachineClass = 'home' | 'home-multi' | 'commercial' | 'industrial';
export const MACHINE_CLASSES: MachineClass[] = ['home', 'home-multi', 'commercial', 'industrial'];

/** Design-check thresholds in mm (density: mm of thread per mm²). null / missing = built in. */
export interface CheckLimits {
  narrowest_satin?: number | null;
  widest_satin?: number | null;
  smallest_fill?: number | null;
  narrowest_fill?: number | null;
  smallest_letters?: number | null;
  narrowest_gap?: number | null;
  longest_uncut_jump?: number | null;
  shortest_piece_between_cuts?: number | null;
  density?: number | null;
  hoop_margin?: number | null;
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
  /** Stitches at fault: half-open index range into pattern().stitches (wave Z). */
  stitches?: [number, number] | null;
  /** Hidden by the user (Design.hidden_issues): listed greyed (wave Z). */
  hidden?: boolean;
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
  /** Heuristic preset; 'auto' picks illustration or logo (never photo). 'portrait': faceless
   *  portrait of the people in a photo (desktop only: needs the person-segmentation model). */
  style: 'auto' | 'logo' | 'illustration' | 'photo' | 'portrait';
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
  /** Trace only (AD-06): the region outlines as guide objects (never stitched). Missing = false. */
  outlines_only?: boolean;
  /** Design height in mm instead of the width (the width follows the picture); missing / null = width_mm. */
  height_mm?: number | null;
  /** Portrait only: detail level 1–5 (1 = silhouettes only, 5 = most lines and accessories; the face stays faceless); missing / null = 3. */
  portrait_detail?: number | null;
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

/** 'hoopings' (D-58): order sheet of a multi-hoop design (numbered hoop map, per-hooping counts, mark positions). */
export type ReportKind = 'worksheet' | 'approval' | 'placement' | 'hoopings';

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
  sections?: Partial<
    Record<
      'picture' | 'colors' | 'sequence' | 'stops' | 'fabric' | 'hoop' | 'needles' | 'thread_usage' | 'notes' | 'roster' | 'guides',
      boolean
    >
  >;
}

/** Where one letter of a text object sits (LT-10), in design mm after transform / envelope. */
export interface GlyphPlacement {
  /** Letter index as in GlyphOverride.index. */
  index: number;
  /** Ink centre (rotation pivot of overrides). */
  centre: Point;
  /** Baseline centre (scale pivot of overrides). */
  base: Point;
  /** Baseline direction (degrees). */
  angle_deg: number;
  /** Ink bounds in the letter's own frame (mm). */
  box: Rect;
}
