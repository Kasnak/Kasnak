// Binary stitch buffer (docs/contracts.md, "Front-end binary stitch buffer"):
// 12 bytes per command, little-endian `[f32 x_mm, f32 y_mm, u32 flags]`,
// `flags = kind | (color_block << 8)`.
//
// Everything here is pure (no DOM, no GL) so it can be unit tested in Node.

import type { Bounds, DecodedStitches, StitchBufferSource, StitchData } from './types';

export const BYTES_PER_COMMAND = 12;

export const CMD_STITCH = 0;
export const CMD_JUMP = 1;
export const CMD_TRIM = 2;
export const CMD_COLOR_CHANGE = 3;
export const CMD_STOP = 4;
export const CMD_END = 5;

const LITTLE_ENDIAN = new Uint8Array(new Uint16Array([1]).buffer)[0] === 1;

function bytesOf(source: StitchBufferSource): { buffer: ArrayBufferLike; offset: number; length: number } {
  if (ArrayBuffer.isView(source)) {
    return { buffer: source.buffer, offset: source.byteOffset, length: source.byteLength };
  }
  return { buffer: source, offset: 0, length: source.byteLength };
}

/** Number of whole commands in a buffer (trailing partial bytes are ignored). */
export function commandCountOf(source: StitchBufferSource): number {
  return Math.floor(bytesOf(source).length / BYTES_PER_COMMAND);
}

/**
 * Decode the binary stitch buffer into a structure of arrays. Trailing bytes that do not form
 * a whole 12-byte command are ignored. Accepts an `ArrayBuffer` (contract) or any
 * `ArrayBufferView` over one (e.g. a view into WASM memory) as an addition.
 */
export function decodeStitchBuffer(buffer: StitchBufferSource): DecodedStitches {
  const { buffer: buf, offset, length } = bytesOf(buffer);
  const n = Math.floor(length / BYTES_PER_COMMAND);
  if (LITTLE_ENDIAN && offset % 4 === 0) return decodeFast(buf, offset, n);
  return decodeWithDataView(buf, offset, n);
}

/** Fast path: aligned typed-array views (little-endian hosts — every browser in practice). */
function decodeFast(buf: ArrayBufferLike, offset: number, n: number): DecodedStitches {
  const x = new Float32Array(n);
  const y = new Float32Array(n);
  const kind = new Uint8Array(n);
  const block = new Uint32Array(n);
  const f = new Float32Array(buf, offset, n * 3);
  const u = new Uint32Array(buf, offset, n * 3);
  for (let i = 0, j = 0; i < n; i++, j += 3) {
    x[i] = f[j];
    y[i] = f[j + 1];
    const flags = u[j + 2];
    kind[i] = flags & 0xff;
    block[i] = flags >>> 8;
  }
  return { x, y, kind, block };
}

/** Portable path: unaligned views or big-endian hosts. Exported for tests. */
export function decodeWithDataView(buf: ArrayBufferLike, offset: number, n: number): DecodedStitches {
  const x = new Float32Array(n);
  const y = new Float32Array(n);
  const kind = new Uint8Array(n);
  const block = new Uint32Array(n);
  const dv = new DataView(buf, offset, n * BYTES_PER_COMMAND);
  for (let i = 0, o = 0; i < n; i++, o += BYTES_PER_COMMAND) {
    x[i] = dv.getFloat32(o, true);
    y[i] = dv.getFloat32(o + 4, true);
    const flags = dv.getUint32(o + 8, true);
    kind[i] = flags & 0xff;
    block[i] = flags >>> 8;
  }
  return { x, y, kind, block };
}

/** Encode commands into the binary format (test/demo helper; mirrors `encode_commands`). */
export function encodeStitchBuffer(
  commands: ReadonlyArray<{ x: number; y: number; kind: number; block?: number }>,
): ArrayBuffer {
  const out = new ArrayBuffer(commands.length * BYTES_PER_COMMAND);
  const dv = new DataView(out);
  commands.forEach((c, i) => {
    const o = i * BYTES_PER_COMMAND;
    dv.setFloat32(o, c.x, true);
    dv.setFloat32(o + 4, c.y, true);
    dv.setUint32(o + 8, ((c.kind & 0xff) | ((c.block ?? 0) << 8)) >>> 0, true);
  });
  return out;
}

function isDecoded(data: StitchData): data is DecodedStitches {
  return (
    typeof data === 'object' &&
    data !== null &&
    !ArrayBuffer.isView(data) &&
    'kind' in data &&
    'x' in data &&
    'y' in data &&
    'block' in data
  );
}

/** Decode if needed. */
export function asDecoded(data: StitchData): DecodedStitches {
  return isDecoded(data) ? data : decodeStitchBuffer(data);
}

/** Command statistics of a buffer. */
export interface CommandCounts {
  commands: number;
  stitches: number;
  jumps: number;
  trims: number;
  colorChanges: number;
  stops: number;
  ends: number;
  /** Highest color block index + 1 (0 for an empty buffer). */
  colorBlocks: number;
}

export function countCommands(data: StitchData): CommandCounts {
  const d = asDecoded(data);
  const counts: CommandCounts = {
    commands: d.kind.length,
    stitches: 0,
    jumps: 0,
    trims: 0,
    colorChanges: 0,
    stops: 0,
    ends: 0,
    colorBlocks: 0,
  };
  let maxBlock = -1;
  for (let i = 0; i < d.kind.length; i++) {
    switch (d.kind[i]) {
      case CMD_STITCH:
        counts.stitches++;
        break;
      case CMD_JUMP:
        counts.jumps++;
        break;
      case CMD_TRIM:
        counts.trims++;
        break;
      case CMD_COLOR_CHANGE:
        counts.colorChanges++;
        break;
      case CMD_STOP:
        counts.stops++;
        break;
      case CMD_END:
        counts.ends++;
        break;
      default:
        break;
    }
    if (d.block[i] > maxBlock) maxBlock = d.block[i];
  }
  counts.colorBlocks = maxBlock + 1;
  return counts;
}

/** Number of `stitch` (kind 0) commands. */
export function countStitches(data: StitchData): number {
  const d = asDecoded(data);
  let n = 0;
  for (let i = 0; i < d.kind.length; i++) if (d.kind[i] === CMD_STITCH) n++;
  return n;
}

export interface BoundsOptions {
  /** Also include jump targets (default false: only stitch positions). */
  includeJumps?: boolean;
  /** Only consider the first N commands (like `RenderOptions.progress`). */
  progress?: number;
}

/**
 * World-space bounding box of the needle positions (for "zoom to fit"). Only `stitch` commands
 * count unless `includeJumps`; non-finite coordinates are skipped. `null` when nothing counts.
 * The box covers needle penetrations; add half a thread width (0.2 mm) if you need the ink box.
 */
export function patternBounds(data: StitchData, options: BoundsOptions = {}): Bounds | null {
  const d = asDecoded(data);
  const n = clampProgress(options.progress, d.kind.length);
  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;
  for (let i = 0; i < n; i++) {
    const k = d.kind[i];
    if (k !== CMD_STITCH && !(options.includeJumps === true && k === CMD_JUMP)) continue;
    const x = d.x[i];
    const y = d.y[i];
    if (!Number.isFinite(x) || !Number.isFinite(y)) continue;
    if (x < minX) minX = x;
    if (x > maxX) maxX = x;
    if (y < minY) minY = y;
    if (y > maxY) maxY = y;
  }
  return minX <= maxX ? { minX, minY, maxX, maxY } : null;
}

/** Where the needle is after the first `progress` commands (simulator marker). */
export interface NeedlePosition {
  x: number;
  y: number;
  block: number;
  /** Index of the stitch/jump command that put the needle there. */
  commandIndex: number;
  kind: typeof CMD_STITCH | typeof CMD_JUMP;
}

/**
 * Needle position after the first `progress` commands (undefined = all): the last `stitch` or
 * `jump` with finite coordinates before that point. `null` when there is none.
 */
export function needlePosition(data: StitchData, progress?: number): NeedlePosition | null {
  const d = asDecoded(data);
  const n = clampProgress(progress, d.kind.length);
  for (let i = n - 1; i >= 0; i--) {
    const k = d.kind[i];
    if (k !== CMD_STITCH && k !== CMD_JUMP) continue;
    const x = d.x[i];
    const y = d.y[i];
    if (!Number.isFinite(x) || !Number.isFinite(y)) continue;
    return { x, y, block: d.block[i], commandIndex: i, kind: k === CMD_STITCH ? CMD_STITCH : CMD_JUMP };
  }
  return null;
}

/**
 * Normalise a `progress` value to a command count in [0, total]: undefined/NaN/+Inf = all,
 * fractional values are floored, negatives are 0.
 */
export function clampProgress(progress: number | undefined, total: number): number {
  if (progress === undefined || Number.isNaN(progress)) return total;
  if (progress <= 0) return 0;
  if (progress >= total) return total;
  return Math.floor(progress);
}
