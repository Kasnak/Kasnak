// The front-end binary stitch buffer (docs/contracts.md): 12 bytes per command,
// [f32 x_mm, f32 y_mm, u32 flags], flags = kind | (color_block << 8), little endian.

import type { Affine, Point } from '@kasnak/engine-api';

export const CMD_STITCH = 0;
export const CMD_JUMP = 1;
export const CMD_TRIM = 2;
export const CMD_COLOR_CHANGE = 3;
export const CMD_STOP = 4;
export const CMD_END = 5;

export interface StitchRecord {
  x: number;
  y: number;
  kind: number;
  block: number;
}

export interface DecodedStitches {
  x: Float32Array;
  y: Float32Array;
  kind: Uint8Array;
  block: Uint32Array;
  count: number;
}

export function decodeBuffer(buffer: ArrayBuffer): DecodedStitches {
  const count = Math.floor(buffer.byteLength / 12);
  const view = new DataView(buffer);
  const x = new Float32Array(count);
  const y = new Float32Array(count);
  const kind = new Uint8Array(count);
  const block = new Uint32Array(count);
  for (let i = 0; i < count; i++) {
    const o = i * 12;
    x[i] = view.getFloat32(o, true);
    y[i] = view.getFloat32(o + 4, true);
    const flags = view.getUint32(o + 8, true);
    kind[i] = flags & 0xff;
    block[i] = flags >>> 8;
  }
  return { x, y, kind, block, count };
}

/**
 * SVG path (design mm) of the sewn stitch segments that leave the sewing field
 * (-hw..hw × -hh..hh): drawn red over the stitches so out-of-hoop parts stand out (UX F1).
 */
export function outOfFieldPath(d: DecodedStitches, hw: number, hh: number, maxSegments = 20000): string {
  const out = (i: number) => d.x[i] < -hw || d.x[i] > hw || d.y[i] < -hh || d.y[i] > hh;
  let path = '';
  let n = 0;
  let open = false;
  for (let i = 1; i < d.count && n < maxSegments; i++) {
    if (d.kind[i] !== CMD_STITCH || d.kind[i - 1] !== CMD_STITCH || !(out(i) || out(i - 1))) {
      open = false;
      continue;
    }
    if (!open) path += `M${d.x[i - 1].toFixed(2)} ${d.y[i - 1].toFixed(2)}`;
    path += `L${d.x[i].toFixed(2)} ${d.y[i].toFixed(2)}`;
    open = true;
    n++;
  }
  return path;
}

/** SVG path (design mm) of every sewn segment — the simulator's faint "still to sew" ghost (UX F25). */
export function stitchPath(d: DecodedStitches, maxSegments = 80000): string {
  const parts: string[] = [];
  let open = false;
  let n = 0;
  for (let i = 1; i < d.count && n < maxSegments; i++) {
    if (d.kind[i] !== CMD_STITCH || d.kind[i - 1] !== CMD_STITCH) {
      open = false;
      continue;
    }
    if (!open) parts.push(`M${d.x[i - 1].toFixed(1)} ${d.y[i - 1].toFixed(1)}`);
    parts.push(`L${d.x[i].toFixed(1)} ${d.y[i].toFixed(1)}`);
    open = true;
    n++;
  }
  return parts.join('');
}

export function encodeBuffer(records: StitchRecord[]): ArrayBuffer {
  const buf = new ArrayBuffer(records.length * 12);
  const view = new DataView(buf);
  records.forEach((r, i) => {
    const o = i * 12;
    view.setFloat32(o, r.x, true);
    view.setFloat32(o + 4, r.y, true);
    view.setUint32(o + 8, (r.kind & 0xff) | (r.block << 8), true);
  });
  return buf;
}

/** Concatenate several buffers into one. */
export function concatBuffers(buffers: ArrayBuffer[]): ArrayBuffer {
  const total = buffers.reduce((s, b) => s + b.byteLength, 0);
  const out = new Uint8Array(total);
  let o = 0;
  for (const b of buffers) {
    out.set(new Uint8Array(b), o);
    o += b.byteLength;
  }
  return out.buffer;
}

/** Copy of `buffer` with every position transformed by `m` (used for live drag previews). */
export function transformBuffer(buffer: ArrayBuffer, m: Affine): ArrayBuffer {
  const out = buffer.slice(0);
  const view = new DataView(out);
  const count = Math.floor(out.byteLength / 12);
  for (let i = 0; i < count; i++) {
    const o = i * 12;
    const x = view.getFloat32(o, true);
    const y = view.getFloat32(o + 4, true);
    view.setFloat32(o, m[0] * x + m[2] * y + m[4], true);
    view.setFloat32(o + 4, m[1] * x + m[3] * y + m[5], true);
  }
  return out;
}

/** Index of the last needle position at or before command `n` (simulator needle marker). */
export function positionAt(d: DecodedStitches, n: number): Point | null {
  const i = Math.min(n, d.count) - 1;
  if (i < 0) return null;
  return { x: d.x[i], y: d.y[i] };
}

/** Number of stitch commands among the first `n` commands. */
export function stitchesBefore(d: DecodedStitches, n: number): number {
  let c = 0;
  const end = Math.min(n, d.count);
  for (let i = 0; i < end; i++) if (d.kind[i] === CMD_STITCH) c++;
  return c;
}
