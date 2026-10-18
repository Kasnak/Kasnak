// Display-filter layers (CV-10): needle points and function markers (trim, stop, colour change).
//
// Pure: command stream → point lists in command order (so `progress` maps to an instance count by
// binary search, like the segment layers) → GPU instance data.
//
// - Needle points: every finite `stitch` command is a needle penetration at its position.
// - Function markers: trims, stops and colour changes, drawn at the needle position when they
//   happen (their own coordinates are ignored by contract; before any needle position the command's
//   own finite coordinates are used, else the marker is dropped). Several markers at the same
//   position (e.g. trim then colour change) get increasing `slot` numbers so they sit side by side.
// - A colour-change marker carries the block of the NEXT thread (`block + 1`), the one to load.

import { CMD_COLOR_CHANGE, CMD_END, CMD_JUMP, CMD_STITCH, CMD_STOP, CMD_TRIM } from './buffer';
import { INSTANCE_STRIDE } from './segments';
import { parseHexColor } from './color';
import type { DecodedStitches, OutlineLine } from './types';

/** Points of one marker layer, in command order. */
export interface PointList {
  count: number;
  /** `x, y` per point, mm. */
  coords: Float32Array;
  /** CMD_* kind of the command. */
  kind: Uint8Array;
  /** Colour block shown by the point (colour change: the next thread). */
  block: Uint32Array;
  /** Command index (strictly ascending). */
  cmd: Uint32Array;
  /** Side-by-side slot for markers at the same position (0 = first). */
  slot: Uint8Array;
}

function finishList(n: number, coords: Float32Array, kind: Uint8Array, block: Uint32Array, cmd: Uint32Array, slot: Uint8Array): PointList {
  return {
    count: n,
    coords: coords.slice(0, n * 2),
    kind: kind.slice(0, n),
    block: block.slice(0, n),
    cmd: cmd.slice(0, n),
    slot: slot.slice(0, n),
  };
}

/** Needle penetrations (one point per finite stitch command). */
export function buildNeedlePoints(d: DecodedStitches): PointList {
  const n = d.kind.length;
  const coords = new Float32Array(n * 2);
  const kind = new Uint8Array(n);
  const block = new Uint32Array(n);
  const cmd = new Uint32Array(n);
  const slot = new Uint8Array(n);
  let c = 0;
  for (let i = 0; i < n; i++) {
    if (d.kind[i] !== CMD_STITCH) continue;
    const x = d.x[i];
    const y = d.y[i];
    if (!Number.isFinite(x) || !Number.isFinite(y)) continue;
    coords[c * 2] = x;
    coords[c * 2 + 1] = y;
    kind[c] = CMD_STITCH;
    block[c] = d.block[i];
    cmd[c] = i;
    c++;
  }
  return finishList(c, coords, kind, block, cmd, slot);
}

/** Trim, stop and colour-change markers at the needle position. */
export function buildFunctionMarkers(d: DecodedStitches): PointList {
  const n = d.kind.length;
  let cap = 0;
  for (let i = 0; i < n; i++) {
    const k = d.kind[i];
    if (k === CMD_TRIM || k === CMD_STOP || k === CMD_COLOR_CHANGE) cap++;
  }
  const coords = new Float32Array(cap * 2);
  const kind = new Uint8Array(cap);
  const block = new Uint32Array(cap);
  const cmd = new Uint32Array(cap);
  const slot = new Uint8Array(cap);
  let c = 0;
  let penValid = false;
  let penX = 0;
  let penY = 0;
  for (let i = 0; i < n; i++) {
    const k = d.kind[i];
    if (k === CMD_STITCH || k === CMD_JUMP) {
      const x = d.x[i];
      const y = d.y[i];
      if (Number.isFinite(x) && Number.isFinite(y)) {
        penX = x;
        penY = y;
        penValid = true;
      } else penValid = false;
      continue;
    }
    if (k === CMD_END) {
      penValid = false;
      continue;
    }
    if (k !== CMD_TRIM && k !== CMD_STOP && k !== CMD_COLOR_CHANGE) continue;
    let x = penX;
    let y = penY;
    if (!penValid) {
      if (!Number.isFinite(d.x[i]) || !Number.isFinite(d.y[i])) continue;
      x = d.x[i];
      y = d.y[i];
    }
    const prev = c - 1;
    const same = prev >= 0 && coords[prev * 2] === Math.fround(x) && coords[prev * 2 + 1] === Math.fround(y);
    coords[c * 2] = x;
    coords[c * 2 + 1] = y;
    kind[c] = k;
    block[c] = k === CMD_COLOR_CHANGE ? d.block[i] + 1 : d.block[i];
    cmd[c] = i;
    slot[c] = same ? Math.min(255, slot[prev] + 1) : 0;
    c++;
  }
  return finishList(c, coords, kind, block, cmd, slot);
}

/**
 * Needle points in the segment instance layout (zero-length segments: the line shader draws them
 * as discs), so they share the line program and VAO setup. Colour bytes are unused (white).
 */
export function packPointsAsSegments(list: PointList): ArrayBuffer {
  const out = new ArrayBuffer(list.count * INSTANCE_STRIDE);
  const f = new Float32Array(out);
  const bytes = new Uint8Array(out);
  for (let i = 0; i < list.count; i++) {
    const fo = i * 6;
    const x = list.coords[i * 2];
    const y = list.coords[i * 2 + 1];
    f[fo] = x;
    f[fo + 1] = y;
    f[fo + 2] = x;
    f[fo + 3] = y;
    const bo = i * INSTANCE_STRIDE + 16;
    bytes[bo] = bytes[bo + 1] = bytes[bo + 2] = bytes[bo + 3] = 255;
    f[fo + 5] = 0;
  }
  return out;
}

/** Bytes per marker instance: f32 x, y, kind, slot + u8 r, g, b, a. */
export const MARKER_STRIDE = 20;

/** Marker instances; the colour is the block's thread colour (colour change: the next thread). */
export function packMarkers(list: PointList, palette: Uint8Array): ArrayBuffer {
  const out = new ArrayBuffer(list.count * MARKER_STRIDE);
  const f = new Float32Array(out);
  const bytes = new Uint8Array(out);
  const colors = Math.max(1, Math.floor(palette.length / 4));
  for (let i = 0; i < list.count; i++) {
    const fo = i * 5;
    f[fo] = list.coords[i * 2];
    f[fo + 1] = list.coords[i * 2 + 1];
    f[fo + 2] = list.kind[i];
    f[fo + 3] = list.slot[i];
    const bo = i * MARKER_STRIDE + 16;
    const po = (list.block[i] % colors) * 4;
    bytes[bo] = palette[po] ?? 0;
    bytes[bo + 1] = palette[po + 1] ?? 0;
    bytes[bo + 2] = palette[po + 2] ?? 0;
    bytes[bo + 3] = 255;
  }
  return out;
}

/**
 * Outlines → two segment instance buffers in the segment layout: the line colours and their halos
 * (dark under light lines, light under dark ones). Degenerate segments are dropped.
 */
export function packOutlines(lines: readonly OutlineLine[]): { lines: ArrayBuffer; halos: ArrayBuffer; count: number } {
  let n = 0;
  for (const l of lines) {
    const pts = Math.floor(l.points.length / 2);
    if (pts >= 2) n += pts - 1 + (l.closed && pts > 2 ? 1 : 0);
  }
  const out = new ArrayBuffer(n * INSTANCE_STRIDE);
  const halo = new ArrayBuffer(n * INSTANCE_STRIDE);
  const f = new Float32Array(out);
  const fh = new Float32Array(halo);
  const b = new Uint8Array(out);
  const bh = new Uint8Array(halo);
  let k = 0;
  for (const l of lines) {
    const c = parseHexColor(l.color) ?? [90, 90, 90, 255];
    const light = (0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]) / 255 > 0.62;
    const h: [number, number, number, number] = light ? [20, 22, 26, 150] : [255, 255, 255, 200];
    const p = l.points;
    const pts = Math.floor(p.length / 2);
    if (pts < 2) continue;
    const segs = pts - 1 + (l.closed && pts > 2 ? 1 : 0);
    for (let s = 0; s < segs; s++) {
      const i0 = s;
      const i1 = (s + 1) % pts;
      const x0 = p[i0 * 2];
      const y0 = p[i0 * 2 + 1];
      const x1 = p[i1 * 2];
      const y1 = p[i1 * 2 + 1];
      if (!Number.isFinite(x0) || !Number.isFinite(y0) || !Number.isFinite(x1) || !Number.isFinite(y1)) continue;
      const fo = k * 6;
      f[fo] = fh[fo] = x0;
      f[fo + 1] = fh[fo + 1] = y0;
      f[fo + 2] = fh[fo + 2] = x1;
      f[fo + 3] = fh[fo + 3] = y1;
      const bo = k * INSTANCE_STRIDE + 16;
      b[bo] = c[0];
      b[bo + 1] = c[1];
      b[bo + 2] = c[2];
      b[bo + 3] = 255;
      bh[bo] = h[0];
      bh[bo + 1] = h[1];
      bh[bo + 2] = h[2];
      bh[bo + 3] = h[3];
      k++;
    }
  }
  return { lines: out.slice(0, k * INSTANCE_STRIDE), halos: halo.slice(0, k * INSTANCE_STRIDE), count: k };
}

/** Marker instances to draw at `progress`: markers whose command happened (`cmd < floor(progress)`). */
export function markerCountAtProgress(list: PointList, progress: number | undefined, total: number): number {
  if (progress === undefined || Number.isNaN(progress) || progress >= total) return list.count;
  if (progress <= 0) return 0;
  const p = Math.floor(progress);
  let lo = 0;
  let hi = list.count;
  while (lo < hi) {
    const mid = (lo + hi) >>> 1;
    if (list.cmd[mid] < p) lo = mid + 1;
    else hi = mid;
  }
  return lo;
}
