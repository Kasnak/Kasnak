// Messages between the main thread (client.ts) and the engine worker (worker.ts).
//
//   main → worker   { type: 'init', limits }                 once, first message
//                   { id, method, args }                     one per EngineApi call
//   worker → main   { type: 'ready', version }               after the wasm module is instantiated
//                   { type: 'init-error', message }          instantiation failed
//                   { id, ok: true, result }                 call succeeded
//                   { id, ok: false, error }                 call failed (error.fatal = engine crashed)
//
// Calls are handled strictly in order. Binary results (Uint8Array / ArrayBuffer / PatternData)
// are transferred, not copied. Binary arguments are copied (callers keep their buffers).

import type {
  Command,
  Design,
  DesignStats,
  DocState,
  FabricProfile,
  FontList,
  Format,
  MachineProfile,
  ObjectId,
  PatternData,
  Polyline,
  Rect,
  RenderOptions,
  SvgImportOptions,
  ThreadChart,
  Warning,
} from '@kasnak/engine-api';

/** Limits passed to the engine (null = unlimited). */
export interface EngineLimits {
  maxStitches: number | null;
  maxObjects: number | null;
}

/** Every worker method: argument tuple and result type. */
export interface WorkerMethods {
  state: { args: []; result: DocState };
  design: { args: []; result: Design };
  newDesign: { args: []; result: DocState };
  apply: { args: [command: Command]; result: DocState };
  undo: { args: []; result: DocState };
  redo: { args: []; result: DocState };
  autoSequence: { args: []; result: DocState };
  pattern: { args: []; result: PatternData };
  previewPattern: { args: [command: Command]; result: PatternData };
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
  openFile: { args: [fileName: string, bytes: Uint8Array]; result: ObjectId[] };
  saveKas: { args: []; result: Uint8Array };
  exportMachine: { args: [format: Format]; result: Uint8Array };
  renderPng: { args: [options: Partial<RenderOptions>]; result: Uint8Array };
  importSvg: { args: [svg: string, options: Partial<SvgImportOptions>]; result: ObjectId[] };
  /** Testing only: make the engine panic (exercises crash recovery). */
  debugPanic: { args: []; result: void };
  /** Crash recovery: replace the document with a design, clearing history (no limits). */
  loadDesign: { args: [design: Design]; result: DocState };
}

export type WorkerMethod = keyof WorkerMethods;

export interface InitMessage {
  type: 'init';
  limits: EngineLimits;
}

export interface CallMessage<M extends WorkerMethod = WorkerMethod> {
  id: number;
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
