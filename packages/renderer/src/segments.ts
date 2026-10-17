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

import { CMD_COLOR_CHANGE, CMD_END, CMD_JUMP, CMD_STITCH, CMD_TRIM } from './buffer';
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

export interface Segments {
  stitches: SegmentList;
  jumps: SegmentList;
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
        continue;
      }
      if (k === CMD_STITCH) {
        if (penValid) {
          if (connected && penBlock === b) stitches.push(penX, penY, x, y, b, i, run);
          else jumps.push(penX, penY, x, y, b, i, ++run);
        }
        connected = true;
      } else {
        if (penValid) jumps.push(penX, penY, x, y, b, i, run);
        run++;
        if (b !== penBlock) connected = false;
      }
      penX = x;
      penY = y;
      penBlock = b;
      penValid = true;
    } else if (k === CMD_TRIM || k === CMD_COLOR_CHANGE) {
      connected = false;
      run++;
    } else if (k === CMD_END) {
      connected = false;
      penValid = false;
      run++;
    }
    // CMD_STOP and unknown kinds: no effect.
  }

  return { stitches: stitches.finish(), jumps: jumps.finish(), commandCount: n, runCount: run + 1 };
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
