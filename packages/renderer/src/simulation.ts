// Sewing-simulation helpers (PLAN.md D-41). Pure; used by the renderer and by the simulator UI.
//
// Progress convention (same as `RenderOptions.progress`): `progress = n + f` means commands
// 0..n-1 are done and command n is f (0 <= f < 1) of the way. A needle move (stitch / jump) is
// interpolated from the previous needle position; instantaneous commands (trim, color change,
// stop, end) happen when they are done, i.e. once `floor(progress) > index`.

import { asDecoded, CMD_COLOR_CHANGE, CMD_END, CMD_JUMP, CMD_STITCH, CMD_STOP, CMD_TRIM } from './buffer';
import type { DecodedStitches, StitchData } from './types';

/** Per-pattern lookup tables that make needle queries O(1). */
export interface SimulationIndex {
  decoded: DecodedStitches;
  /** `lastPos[i]`: index of the last stitch/jump with finite coordinates at or before i (-1: none). */
  lastPos: Int32Array;
  /** `stitchPrefix[i]`: number of stitch commands with index < i (length = commands + 1). */
  stitchPrefix: Uint32Array;
  /** First stitch/jump with finite coordinates (-1: none). */
  firstPos: number;
}

function isPositioned(d: DecodedStitches, i: number): boolean {
  const k = d.kind[i];
  return (k === CMD_STITCH || k === CMD_JUMP) && Number.isFinite(d.x[i]) && Number.isFinite(d.y[i]);
}

export function buildSimulationIndex(decoded: DecodedStitches): SimulationIndex {
  const n = decoded.kind.length;
  const lastPos = new Int32Array(n);
  const stitchPrefix = new Uint32Array(n + 1);
  let last = -1;
  let firstPos = -1;
  let stitches = 0;
  for (let i = 0; i < n; i++) {
    if (isPositioned(decoded, i)) {
      last = i;
      if (firstPos < 0) firstPos = i;
    }
    lastPos[i] = last;
    stitchPrefix[i] = stitches;
    if (decoded.kind[i] === CMD_STITCH) stitches++;
  }
  stitchPrefix[n] = stitches;
  return { decoded, lastPos, stitchPrefix, firstPos };
}

const indexCache = new WeakMap<object, SimulationIndex>();

/**
 * Cached `SimulationIndex` for a buffer or decoded object (keyed by object identity, so the data
 * must not be mutated afterwards; pass a new buffer for new data).
 */
export function simulationIndexFor(data: StitchData | SimulationIndex): SimulationIndex {
  if ('lastPos' in data && 'stitchPrefix' in data) return data;
  const cached = indexCache.get(data);
  if (cached) return cached;
  const index = buildSimulationIndex(asDecoded(data));
  indexCache.set(data, index);
  return index;
}

/** Where the needle is at a given progress. */
export interface NeedleState {
  /** Needle position, mm (interpolated during a stitch / jump move). */
  x: number;
  y: number;
  /** Command being executed (fractional progress) or last executed; -1 before the first. */
  commandIndex: number;
  /** Kind of `commandIndex` (CMD_*), -1 before the first command. */
  kind: number;
  /** Color block at the needle (block of `commandIndex`, or of the first command). */
  block: number;
  /** Stitch commands completed (index < floor(progress)). The one in progress is number +1. */
  stitchIndex: number;
  /** Fraction of the current move (0 when the needle is at rest). */
  t: number;
}

export function createNeedleState(): NeedleState {
  return { x: 0, y: 0, commandIndex: -1, kind: -1, block: 0, stitchIndex: 0, t: 0 };
}

/**
 * Allocation-free needle query (used per frame by the renderer). Returns false when the pattern
 * has no positioned command (then `out` is untouched).
 */
export function writeNeedleState(index: SimulationIndex, progress: number | undefined, out: NeedleState): boolean {
  const d = index.decoded;
  const total = d.kind.length;
  if (index.firstPos < 0) return false;
  let whole = total;
  let frac = 0;
  if (progress !== undefined && !Number.isNaN(progress) && progress < total) {
    whole = progress <= 0 ? 0 : Math.floor(progress);
    frac = progress <= 0 ? 0 : progress - whole;
  }
  const current = frac > 0 && whole < total ? whole : whole - 1;
  const prev = whole >= 1 ? index.lastPos[whole - 1] : -1;
  out.commandIndex = current;
  out.kind = current >= 0 ? d.kind[current] : -1;
  out.block = d.block[current >= 0 ? current : 0];
  out.stitchIndex = index.stitchPrefix[whole];
  out.t = 0;
  if (current === whole && isPositioned(d, whole)) {
    if (prev >= 0) {
      out.x = d.x[prev] + (d.x[whole] - d.x[prev]) * frac;
      out.y = d.y[prev] + (d.y[whole] - d.y[prev]) * frac;
      out.t = frac;
    } else {
      out.x = d.x[whole];
      out.y = d.y[whole];
    }
    return true;
  }
  const at = current >= 0 ? index.lastPos[current] : -1;
  const pos = at >= 0 ? at : index.firstPos;
  out.x = d.x[pos];
  out.y = d.y[pos];
  return true;
}

/**
 * Needle state at `progress` (fractional allowed; undefined = end). Before the first command the
 * needle sits on the first position. `null` when the pattern has no stitch/jump positions.
 * Repeated calls with the same buffer/decoded object are O(1) (lookup tables are cached).
 */
export function needleState(data: StitchData | SimulationIndex, progress?: number): NeedleState | null {
  const out = createNeedleState();
  return writeNeedleState(simulationIndexFor(data), progress, out) ? out : null;
}

/** A simulator event crossed while progress advances. */
export interface SimulationEvent {
  /** Command index. */
  index: number;
  /** CMD_JUMP (first jump of a run of jumps), CMD_TRIM, CMD_COLOR_CHANGE, CMD_STOP or CMD_END. */
  kind: number;
  /** Block of the command. A color change ends `block`; the next thread is `block + 1`. */
  block: number;
  /** Needle position at the event (mm). */
  x: number;
  y: number;
}

/**
 * Events completed while progress moves from `from` to `to` (to > from): commands with index in
 * `[floor(from), floor(to))` of kind trim, color change, stop, end, and the first jump of every
 * run of consecutive jumps. Empty when `to <= from`. undefined means "end of pattern".
 */
export function eventsBetween(data: StitchData | SimulationIndex, from: number | undefined, to: number | undefined): SimulationEvent[] {
  const index = simulationIndexFor(data);
  const d = index.decoded;
  const total = d.kind.length;
  const a = toWhole(from, total);
  const b = toWhole(to, total);
  const out: SimulationEvent[] = [];
  for (let i = a; i < b; i++) {
    const k = d.kind[i];
    const isEvent =
      k === CMD_TRIM ||
      k === CMD_COLOR_CHANGE ||
      k === CMD_STOP ||
      k === CMD_END ||
      (k === CMD_JUMP && (i === 0 || d.kind[i - 1] !== CMD_JUMP));
    if (!isEvent) continue;
    const at = index.lastPos[i] >= 0 ? index.lastPos[i] : index.firstPos;
    out.push({ index: i, kind: k, block: d.block[i], x: at >= 0 ? d.x[at] : 0, y: at >= 0 ? d.y[at] : 0 });
  }
  return out;
}

function toWhole(p: number | undefined, total: number): number {
  if (p === undefined || Number.isNaN(p) || p >= total) return total;
  return p <= 0 ? 0 : Math.floor(p);
}

/** One contiguous range of commands sharing a color block (for a thread-coloured scrubber). */
export interface BlockRange {
  block: number;
  /** First command index. */
  start: number;
  /** One past the last command index. */
  end: number;
  /** Stitch commands in the range. */
  stitches: number;
}

/**
 * Contiguous command ranges per color block, in order (normally one per block; a block that
 * reappears later gets another range).
 */
export function blockRanges(data: StitchData | SimulationIndex): BlockRange[] {
  const d = 'lastPos' in data && 'stitchPrefix' in data ? data.decoded : asDecoded(data);
  const n = d.kind.length;
  const out: BlockRange[] = [];
  let start = 0;
  let stitches = 0;
  for (let i = 0; i < n; i++) {
    if (i > 0 && d.block[i] !== d.block[i - 1]) {
      out.push({ block: d.block[i - 1], start, end: i, stitches });
      start = i;
      stitches = 0;
    }
    if (d.kind[i] === CMD_STITCH) stitches++;
  }
  if (n > 0) out.push({ block: d.block[n - 1], start, end: n, stitches });
  return out;
}
