// Messages between the main thread (client.ts) and the engine worker (worker.ts).
//
//   main → worker   { type: 'init', limits }                 once, first message
//                   { id, doc, method, args }                one per EngineApi call; doc = document id
//   worker → main   { type: 'ready', version }               after the wasm module is instantiated
//                   { type: 'init-error', message }          instantiation failed
//                   { id, ok: true, result }                 call succeeded
//                   { id, ok: false, error }                 call failed (error.fatal = engine crashed)
//
// Calls are handled strictly in order. Binary results (Uint8Array / ArrayBuffer / PatternData)
// are transferred, not copied. Binary arguments are copied (callers keep their buffers).
//
// The worker hosts one engine (WasmEngine) per open document (tabs, D-39): `createDoc` /
// `closeDoc` add and free them; every other call runs on the engine of `doc`. A Rust panic
// kills all of them (one wasm instance); the client then restores every open document.

import type {
  BoolOp,
  Command,
  ConversionRow,
  CutInfo,
  DensityGrid,
  Design,
  DesignStats,
  DocState,
  EmbInfo,
  ExportOptions,
  FabricProfile,
  FontInfo,
  FontList,
  FontRef,
  Format,
  GlyphPlacement,
  Hooping,
  HoopingPlan,
  HoopingSettings,
  ImportReport,
  ImportedChart,
  JoinStyle,
  MachineImportOptions,
  MachineProfile,
  Motif,
  MotifInfo,
  NamedFile,
  ObjectId,
  Path,
  PatternData,
  Point,
  Polyline,
  Rect,
  RenderOptions,
  ReportRequest,
  SimplifyOptions,
  SimplifyResult,
  ConvertStitchesResult,
  StitchMetrics,
  SwatchOptions,
  SvgImportOptions,
  ThreadChart,
  VectorExportOptions,
  Warning,
} from '@kasnak/engine-api';

/** JSON text of a `T` (the type parameter only documents what the text holds). */
export type Json<T> = string & { readonly __jsonOf?: T };

/** Limits passed to the engine (null = unlimited). */
export interface EngineLimits {
  maxStitches: number | null;
  maxObjects: number | null;
}

/** Every worker method: argument tuple and result type. */
export interface WorkerMethods {
  /** Create the engine of a new document (`doc`), with the init limits. */
  createDoc: { args: []; result: void };
  /** Free the engine of `doc`. */
  closeDoc: { args: []; result: void };
  state: { args: []; result: DocState };
  design: { args: []; result: Design };
  newDesign: { args: []; result: DocState };
  apply: { args: [command: Command]; result: DocState };
  undo: { args: []; result: DocState };
  redo: { args: []; result: DocState };
  autoSequence: { args: []; result: DocState };
  pattern: { args: []; result: PatternData };
  previewPattern: { args: [command: Command]; result: PatternData };
  topPattern: { args: [command: Command | null]; result: PatternData };
  objectStitches: { args: [id: ObjectId]; result: ArrayBuffer };
  objectOutlines: { args: [id: ObjectId]; result: Polyline[] };
  objectBounds: { args: []; result: Record<ObjectId, Rect> };
  hitTest: { args: [x: number, y: number, tolerance: number]; result: ObjectId | null };
  objectsInRect: { args: [minX: number, minY: number, maxX: number, maxY: number]; result: ObjectId[] };
  stats: { args: []; result: DesignStats };
  validate: { args: []; result: Warning[] };
  machines: { args: []; result: MachineProfile[] };
  fabrics: { args: []; result: FabricProfile[] };
  threadCharts: { args: []; result: ThreadChart[] };
  fonts: { args: []; result: FontList };
  /** `options`: machine-file import options (IO-07); missing = keep the file as it is. */
  openFile: { args: [fileName: string, bytes: Uint8Array, options?: MachineImportOptions | null]; result: ObjectId[] };
  saveKas: { args: []; result: Uint8Array };
  exportMachine: { args: [format: Format, options?: ExportOptions | null]; result: Uint8Array };
  renderPng: { args: [options: Partial<RenderOptions>]; result: Uint8Array };
  importSvg: { args: [svg: string, options: Partial<SvgImportOptions>]; result: ObjectId[] };
  /** Testing only: make the engine panic (exercises crash recovery). */
  debugPanic: { args: []; result: void };
  /** Crash recovery: replace the document with a design, clearing history (no limits). */
  loadDesign: { args: [design: Design]; result: DocState };
  /** Tracing backdrop assets (D-36) and EMB preview (D-34). */
  putAsset: { args: [bytes: Uint8Array, fileName: string]; result: string };
  getAsset: { args: [name: string]; result: Uint8Array };
  readEmb: { args: [bytes: Uint8Array]; result: EmbInfo };
  /**
   * Shaping (EngineApi.geometry, D-46): pure, except geometryOutline reads the document. Paths,
   * path lists and the knife line travel as **JSON text** both ways (`Json<T>`): a string crosses
   * postMessage as one copy, while an object needs a structured-clone walk on both threads (about
   * 3 ms each way for a 2,000-node path). The client stringifies / parses; the worker passes the
   * text straight to and from the wasm engine.
   */
  geometryOutline: { args: [ids: ObjectId[]]; result: Json<Path> };
  geometryBoolean: { args: [op: BoolOp, a: Json<Path>, b: Json<Path>]; result: Json<Path> };
  geometryOffset: { args: [path: Json<Path>, distance: number, join: JoinStyle | null]; result: Json<Path> };
  geometrySimplify: { args: [path: Json<Path>, tolerance: number]; result: Json<Path> };
  geometryBreakApart: { args: [path: Json<Path>]; result: Json<Path[]> };
  geometryDivide: { args: [paths: Json<Path[]>, overlap: number]; result: Json<Path[]> };
  geometryKnife: { args: [path: Json<Path>, line: Json<Point[]>, overlap: number]; result: Json<Path[]> };
  /** Density map (CV-23): layers decoded from a binary frame and transferred. */
  densityGrid: { args: [cell: number]; result: DensityGrid };
  // ----- wave K3 (D-49…D-53) -----
  /** A PDF report: the request without its images, then the logo / mock-up bytes (null = none). */
  report: { args: [request: Json<ReportRequest>, logo: Uint8Array | null, mockup: Uint8Array | null]; result: Uint8Array };
  exportVector: { args: [options: VectorExportOptions]; result: Uint8Array };
  importVector: { args: [fileName: string, bytes: Uint8Array, options: Partial<SvgImportOptions>]; result: ObjectId[] };
  /** Session-wide: the worker gives the charts to every engine, also to documents created later. */
  setUserCharts: { args: [charts: ThreadChart[]]; result: void };
  lastImportReport: { args: []; result: ImportReport | null };
  parseThreadChart: { args: [fileName: string, bytes: Uint8Array]; result: ImportedChart };
  conversionTable: { args: [fromId: string, toId: string]; result: ConversionRow[] };
  upgradeDefaults: { args: []; result: DocState };
  reduceThreadStacks: { args: [ids: ObjectId[]]; result: DocState };
  // ----- waves K4 / K5 (D-54…D-61) -----
  fontInfo: { args: [font: FontRef]; result: FontInfo };
  /** Limit-guarded: refused with LimitError (and undone) when it grows the design over a limit. */
  /** Converted font: name, notes and the .kasfont bytes (transferred). */
  convertFont: { args: [fileName: string, bytes: Uint8Array]; result: { kasfont: Uint8Array; name: string; notes: string[] } };
  textToObjects: { args: [id: ObjectId]; result: DocState };
  breakIntoColumns: { args: [id: ObjectId]; result: DocState };
  glyphLayout: { args: [id: ObjectId]; result: GlyphPlacement[] };
  /** Files with their own (transferred) bytes. */
  exportRoster: { args: [format: Format, options: { combined: boolean; colorway?: number | null }]; result: NamedFile[] };
  exportHoopings: { args: [format: Format, options: ExportOptions | null]; result: NamedFile[] };
  hoopingPlan: { args: [preview: { hoopings?: Hooping[]; settings?: HoopingSettings } | null]; result: HoopingPlan };
  hoopingPattern: { args: [index: number]; result: PatternData };
  splitObjectAt: { args: [id: ObjectId, x: number, y: number]; result: DocState };
  batchApplique: { args: [ids: ObjectId[]]; result: DocState };
  builtinMotifs: { args: []; result: MotifInfo[] };
  motifFromObject: { args: [id: ObjectId]; result: Motif };
  // ----- wave Z (D-66) -----
  /** Pure: commands to apply as one `batch`, and the totals before / after. */
  simplifyDesign: { args: [options: SimplifyOptions]; result: SimplifyResult };
  convertStitches: { args: [ids: ObjectId[]]; result: ConvertStitchesResult };
  /** Pure: the swatch commands to apply as one `batch`. */
  makeSwatches: { args: [id: ObjectId, options: SwatchOptions]; result: Command[] };
  /** Stitch-quality numbers and the trims of the planned stitches (kasnak-measure). */
  measure: { args: []; result: StitchMetrics };
  cuts: { args: []; result: CutInfo[] };
  /** Agent tools (kasnak-tools, D-32); never file tools on the web. */
  toolDefinitions: { args: [options: ToolOptions]; result: ToolDef[] };
  toolInstructions: { args: []; result: string };
  /** Run a tool; mutating tools are one undo step and respect the web limits. */
  callTool: { args: [name: string, args: unknown, selection: ObjectId[], options: ToolOptions]; result: ToolResult };
}

/** kasnak-tools `ToolOptions` (the web never offers file tools). */
export interface ToolOptions {
  /** Offer `render_preview` (results carry a PNG). */
  vision: boolean;
}

/** kasnak-tools `ToolDef` (serde JSON). */
export interface ToolDef {
  name: string;
  title: string;
  description: string;
  /** JSON Schema of the arguments. */
  input_schema: Record<string, unknown>;
  read_only: boolean;
  destructive: boolean;
}

/** crates/kasnak-wasm `WebToolOutput`. */
export interface ToolResult {
  /** Result for the model. */
  text: string;
  /** PNG (e.g. render_preview) as base64. */
  image_png_base64?: string;
  command?: Command;
  changes: string[];
  /** One undo step was added. */
  changed: boolean;
  /** Undo label of the change. */
  label: string | null;
  /** Document revision after the call. */
  revision: number;
}

export type WorkerMethod = keyof WorkerMethods;

export interface InitMessage {
  type: 'init';
  limits: EngineLimits;
}

export interface CallMessage<M extends WorkerMethod = WorkerMethod> {
  id: number;
  /** Document (engine) the call runs on. */
  doc: string;
  method: M;
  args: WorkerMethods[M]['args'];
}

export type MainToWorker = InitMessage | CallMessage;

/** Error as sent over postMessage. */
export interface WireError {
  /** JS error name: 'LimitError', 'ParseError', 'InvalidInputError', 'UnsupportedError', ... */
  name: string;
  message: string;
  /** The wasm instance trapped (Rust panic); the worker is unusable and gets restarted. */
  fatal: boolean;
}

export type WorkerToMain =
  | { type: 'ready'; version: string }
  | { type: 'init-error'; message: string }
  | { id: number; ok: true; result: unknown }
  | { id: number; ok: false; error: WireError };

/** Error names used by the web adapter itself (in addition to the engine's). */
export const ERROR_NAMES = {
  /** A change would grow the design beyond the web lite limits. */
  limit: 'LimitError',
  /** A feature that the web edition does not have. */
  unsupported: 'UnsupportedError',
  /** The engine crashed; the worker was restarted (and the last autosave restored). */
  crashed: 'EngineCrashedError',
} as const;

/** Make an Error with a specific `name`. */
export function namedError(name: string, message: string): Error {
  const e = new Error(message);
  e.name = name;
  return e;
}

/** True if `e` is the error raised when a change would exceed the web lite limits. */
export function isLimitError(e: unknown): boolean {
  return e instanceof Error && e.name === ERROR_NAMES.limit;
}
