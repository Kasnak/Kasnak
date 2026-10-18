// Segment building: turns the command stream into drawable line segments.
//
// Rules (documented in docs/renderer.md, tested in test/segments.test.ts):
// - The renderer tracks the needle position ("pen"): every finite `stitch` or `jump` moves it.
//   Trim / color change / stop / end carry the current position by contract; their coordinates
//   are ignored.
// - A `stitch` produces a STITCH segment from the pen when the thread is connected: the previous
//   needle command was a stitch or jump in the same color block and no trim / color change / end
//   happened since.
// - Otherwise a needle move produces a JUMP segment (shown only with `showJumps`): every `jump`,
//   and the first `stitch` after a trim, a color change or a block change ("travel").
// - `trim` and `color change` disconnect the thread; `stop` does not (pause, same thread);
//   `end` also forgets the pen. Unknown kinds are ignored. Non-finite coordinates forget the pen.
// - Zero-length segments are dropped (they are invisible; e.g. the stitch on a jump target).
// - Every segment remembers the index of the command that completes it, so "draw the first N
//   commands" maps to "draw the first K instances" by binary search.
// - Every segment also carries a "run" number: it increases at every interruption of the thread
//   (jump, travel, trim, color change, end). The realistic renderer uses it so that a run casts
//   drop shadows on the fabric and on earlier runs but never on its own stitches.
// - Loose threads (simulation): a run of consecutive jumps made while the thread is still
//   attached (no trim / color change / end since the last stitch, same block) drags a thread from
//   the last penetration to the needle. Each such run becomes one LOOSE segment (start of run ->
//   last jump target) with the command that cuts it: the next trim, color change, stop or end
//   (or a block change). Jump runs after a cut carry no thread and produce no loose segment.

import { CMD_COLOR_CHANGE, CMD_END, CMD_JUMP, CMD_STITCH, CMD_STOP, CMD_TRIM } from './buffer';
import type { DecodedStitches } from './types';

/** Segments of one drawing layer (stitches or jumps), in command order. */
export interface SegmentList {
  count: number;
  /** `x0, y0, x1, y1` per segment, mm. */
  coords: Float32Array;
  /** Color block of the command that completes the segment. */
  block: Uint32Array;
  /** Index of the command that completes the segment (strictly ascending). */
  cmd: Uint32Array;
  /** Run number (non-decreasing); see the module comment. */
  run: Uint32Array;
}

/** Loose jump threads (simulation); `cmd` is the last jump of the run. */
export interface LooseThreadList extends SegmentList {
  /** First jump command of the run (`start <= cmd`). */
  start: Uint32Array;
  /**
   * Command index that cuts the thread (non-decreasing). The thread is visible while
   * `floor(progress) <= cut`; `NEVER_CUT` when nothing cuts it.
   */
  cut: Uint32Array;
}

/** `LooseThreadList.cut` value for threads that are never cut. */
export const NEVER_CUT = 0xffffffff;

export interface Segments {
  stitches: SegmentList;
  jumps: SegmentList;
  loose: LooseThreadList;
  commandCount: number;
  /** Highest run number + 1. */
  runCount: number;
}

/** Segments shorter than this (mm) are dropped. */
export const MIN_SEGMENT_LENGTH_MM = 1e-4;

class ListBuilder {
  count = 0;
  readonly coords: Float32Array;
  readonly block: Uint32Array;
  readonly cmd: Uint32Array;
  readonly run: Uint32Array;

  constructor(capacity: number) {
    this.coords = new Float32Array(capacity * 4);
    this.block = new Uint32Array(capacity);
    this.cmd = new Uint32Array(capacity);
    this.run = new Uint32Array(capacity);
  }

  push(x0: number, y0: number, x1: number, y1: number, block: number, cmd: number, run: number): void {
    const dx = x1 - x0;
    const dy = y1 - y0;
    if (dx * dx + dy * dy < MIN_SEGMENT_LENGTH_MM * MIN_SEGMENT_LENGTH_MM) return;
    const i = this.count++;
    const o = i * 4;
    this.coords[o] = x0;
    this.coords[o + 1] = y0;
    this.coords[o + 2] = x1;
    this.coords[o + 3] = y1;
    this.block[i] = block;
    this.cmd[i] = cmd;
    this.run[i] = run;
  }

  /** Compact copy (drops unused capacity). */
  finish(): SegmentList {
    const n = this.count;
    return {
      count: n,
      coords: this.coords.slice(0, n * 4),
      block: this.block.slice(0, n),
      cmd: this.cmd.slice(0, n),
      run: this.run.slice(0, n),
    };
  }
}

export function buildSegments(d: DecodedStitches): Segments {
  const n = d.kind.length;
  const stitches = new ListBuilder(n);
  const jumps = new ListBuilder(n);
  const loose = new ListBuilder(n);
  const looseStart = new Uint32Array(n);
  const looseCut = new Uint32Array(n);
  let pendingFrom = 0; // loose[pendingFrom..count) still wait for their cut
  let threadCut = true; // no thread attached to the needle (start, after trim / color change / end)
  let chain = false; // inside a run of jumps that drags a thread
  let chainStart = 0;
  let chainLast = 0;
  let chainX0 = 0;
  let chainY0 = 0;
  let chainX1 = 0;
  let chainY1 = 0;
  let chainBlock = 0;
  const closeChain = (): void => {
    if (!chain) return;
    chain = false;
    const before = loose.count;
    loose.push(chainX0, chainY0, chainX1, chainY1, chainBlock, chainLast, 0);
    if (loose.count > before) {
      looseStart[before] = chainStart;
      looseCut[before] = NEVER_CUT;
    }
  };
  const resolveCuts = (index: number): void => {
    closeChain();
    for (let j = pendingFrom; j < loose.count; j++) looseCut[j] = index;
    pendingFrom = loose.count;
  };

  let penValid = false;
  let penX = 0;
  let penY = 0;
  let penBlock = 0;
  let connected = false;
  let run = 0;

  for (let i = 0; i < n; i++) {
    const k = d.kind[i];
    if (k === CMD_STITCH || k === CMD_JUMP) {
      const x = d.x[i];
      const y = d.y[i];
      const b = d.block[i];
      if (!Number.isFinite(x) || !Number.isFinite(y)) {
        penValid = false;
        connected = false;
        run++;
        resolveCuts(i);
        threadCut = true;
        continue;
      }
      // A block change means another thread: anything dragged so far is cut just before.
      if (penValid && b !== penBlock && !threadCut) {
        resolveCuts(i - 1);
        threadCut = true;
      }
      if (k === CMD_STITCH) {
        closeChain();
        if (penValid) {
          if (connected && penBlock === b) stitches.push(penX, penY, x, y, b, i, run);
          else jumps.push(penX, penY, x, y, b, i, ++run);
        }
        connected = true;
        threadCut = false;
      } else {
        if (penValid) jumps.push(penX, penY, x, y, b, i, run);
        run++;
        if (b !== penBlock) connected = false;
        if (penValid && !threadCut) {
          if (!chain) {
            chain = true;
            chainStart = i;
            chainX0 = penX;
            chainY0 = penY;
            chainBlock = b;
          }
          chainLast = i;
          chainX1 = x;
          chainY1 = y;
        }
      }
      penX = x;
      penY = y;
      penBlock = b;
      penValid = true;
    } else if (k === CMD_TRIM || k === CMD_COLOR_CHANGE) {
      connected = false;
      run++;
      resolveCuts(i);
      threadCut = true;
    } else if (k === CMD_END) {
      connected = false;
      penValid = false;
      run++;
      resolveCuts(i);
      threadCut = true;
    } else if (k === CMD_STOP) {
      // A pause keeps the thread, but loose jump threads are cut there (operator / machine).
      resolveCuts(i);
    }
    // Unknown kinds: no effect.
  }
  closeChain();

  const looseList = loose.finish();
  return {
    stitches: stitches.finish(),
    jumps: jumps.finish(),
    loose: { ...looseList, start: looseStart.slice(0, looseList.count), cut: looseCut.slice(0, looseList.count) },
    commandCount: n,
    runCount: run + 1,
  };
}

/**
 * Number of instances to draw so that only segments completed by the first `progress` commands
 * appear. `cmd` must be ascending (as produced by `buildSegments`). undefined/NaN = all.
 */
export function instanceCountAtProgress(cmd: Uint32Array, count: number, progress: number | undefined): number {
  if (progress === undefined || Number.isNaN(progress)) return count;
  if (progress <= 0) return 0;
  const p = Math.floor(Math.min(progress, 4294967296));
  // First index whose command index is >= p.
  let lo = 0;
  let hi = count;
  while (lo < hi) {
    const mid = (lo + hi) >>> 1;
    if (cmd[mid] < p) lo = mid + 1;
    else hi = mid;
  }
  return lo;
}

/** Which instances of a layer to draw at a (possibly fractional) progress. */
export interface LayerProgress {
  /** First instance to draw (loose threads: earlier ones are already cut). */
  first: number;
  /** Instances `[first, full)` are drawn completely. */
  full: number;
  /** Instance `full` is drawn partially, ending at the needle. */
  partial: boolean;
}

export function createLayerProgress(): LayerProgress {
  return { first: 0, full: 0, partial: false };
}

/**
 * Stitch / jump layer at `progress` (fractional allowed): segments completed by commands before
 * `floor(progress)` are full; the segment completed by command `floor(progress)` is partial when
 * the fraction is > 0. undefined / NaN / >= total = everything. Writes into `out`.
 */
export function layerProgress(
  cmd: Uint32Array,
  count: number,
  progress: number | undefined,
  total: number,
  out: LayerProgress,
): LayerProgress {
  out.first = 0;
  if (progress === undefined || Number.isNaN(progress) || progress >= total) {
    out.full = count;
    out.partial = false;
    return out;
  }
  const whole = progress <= 0 ? 0 : Math.floor(progress);
  const frac = progress <= 0 ? 0 : progress - whole;
  const full = instanceCountAtProgress(cmd, count, whole);
  out.full = full;
  out.partial = frac > 0 && full < count && cmd[full] === whole;
  return out;
}

/**
 * Loose threads visible at `progress`: started (`start < floor(progress)`, or equal with a
 * fraction > 0) and not yet cut (`floor(progress) <= cut`). As `cmd` and `cut` are both
 * non-decreasing, the visible set is the contiguous range `[first, full)` plus at most one
 * partial run at index `full`. Writes into `out`.
 */
export function looseProgress(
  list: LooseThreadList,
  progress: number | undefined,
  total: number,
  out: LayerProgress,
): LayerProgress {
  let whole = total;
  let frac = 0;
  if (progress !== undefined && !Number.isNaN(progress) && progress < total) {
    whole = progress <= 0 ? 0 : Math.floor(progress);
    frac = progress <= 0 ? 0 : progress - whole;
  }
  const count = list.count;
  let lo = 0; // first index whose cut >= whole
  let hi = count;
  while (lo < hi) {
    const mid = (lo + hi) >>> 1;
    if (list.cut[mid] < whole) lo = mid + 1;
    else hi = mid;
  }
  const full = instanceCountAtProgress(list.cmd, count, whole);
  out.first = Math.min(lo, full);
  out.full = full;
  out.partial = full < count && lo <= full && (list.start[full] < whole || (list.start[full] === whole && frac > 0));
  return out;
}

/** Bytes per GPU instance: f32 x0, y0, x1, y1 + u8 r, g, b, a + f32 run. */
export const INSTANCE_STRIDE = 24;

/**
 * Interleave a segment list into the GPU instance layout. `palette` holds RGBA bytes per color
 * block (4 bytes each); blocks beyond the palette wrap around it.
 */
export function packInstances(list: SegmentList, palette: Uint8Array): ArrayBuffer {
  const out = new ArrayBuffer(list.count * INSTANCE_STRIDE);
  const f = new Float32Array(out);
  const bytes = new Uint8Array(out);
  const colors = Math.max(1, Math.floor(palette.length / 4));
  for (let i = 0; i < list.count; i++) {
    const fo = i * 6;
    const so = i * 4;
    f[fo] = list.coords[so];
    f[fo + 1] = list.coords[so + 1];
    f[fo + 2] = list.coords[so + 2];
    f[fo + 3] = list.coords[so + 3];
    const bo = i * INSTANCE_STRIDE + 16;
    const po = (list.block[i] % colors) * 4;
    bytes[bo] = palette[po] ?? 0;
    bytes[bo + 1] = palette[po + 1] ?? 0;
    bytes[bo + 2] = palette[po + 2] ?? 0;
    bytes[bo + 3] = palette[po + 3] ?? 255;
    f[fo + 5] = list.run[i];
  }
  return out;
}
