// ui-hooping (K5): what the hoopings cover, computed in the UI from the planned stitches. Used for
// the live preview while a hoop is dragged (stitches no hooping covers turn red at once), as the
// fallback numbers when the engine has no `hoopingPlan`, and to show one hooping's stitches alone
// (the view filter / per-hooping sew-out preview).
//
// A stitch belongs to the first hooping (in sewing order) whose field holds it; the engine's split
// (`hoopingPlan`, colour edges, overlap) is the reference once it has answered.

import type { Hooping, PatternData, Polyline, Rect } from '@kasnak/engine-api';
import { CMD_JUMP, CMD_STITCH, type DecodedStitches } from '../lib/stitchBuffer';
import { hoopingFrame, inFrame, type Frame } from './geometry';

/** Local estimate of a hooping plan. */
export interface LocalPlan {
  /** Stitches sewn in each hooping (first hooping holding the stitch). */
  stitches: number[];
  /** Colour blocks with stitches in each hooping. */
  colors: number[];
  /** Stitches no hooping holds. */
  uncovered: number;
}

/** Index of the first frame holding (x, y), or -1. */
export function frameIndexAt(frames: Frame[], x: number, y: number): number {
  for (let i = 0; i < frames.length; i++) if (inFrame(frames[i], x, y)) return i;
  return -1;
}

export function localPlan(d: DecodedStitches, hoopings: Hooping[]): LocalPlan {
  const frames = hoopings.map(hoopingFrame);
  const stitches = new Array<number>(frames.length).fill(0);
  const blocks = frames.map(() => new Set<number>());
  let uncovered = 0;
  for (let i = 0; i < d.count; i++) {
    if (d.kind[i] !== CMD_STITCH) continue;
    const k = frameIndexAt(frames, d.x[i], d.y[i]);
    if (k < 0) uncovered++;
    else {
      stitches[k]++;
      blocks[k].add(d.block[i]);
    }
  }
  return { stitches, colors: blocks.map((b) => b.size), uncovered };
}

/**
 * SVG path (design mm) of the stitch segments with an end outside every hooping — drawn red over
 * the stitches, like the single hoop's out-of-field tint (UX F1).
 */
export function uncoveredPath(d: DecodedStitches, hoopings: Hooping[], maxSegments = 20000): string {
  if (!hoopings.length) return '';
  const frames = hoopings.map(hoopingFrame);
  const out = new Uint8Array(d.count);
  for (let i = 0; i < d.count; i++) if (d.kind[i] === CMD_STITCH) out[i] = frameIndexAt(frames, d.x[i], d.y[i]) < 0 ? 1 : 0;
  let path = '';
  let n = 0;
  let open = false;
  for (let i = 1; i < d.count && n < maxSegments; i++) {
    if (d.kind[i] !== CMD_STITCH || d.kind[i - 1] !== CMD_STITCH || !(out[i] || out[i - 1])) {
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

// ----- one hooping's stitches (view filter) ------------------------------------------------------------

/** A raster of the area a hooping sews (from the engine's part outlines). */
export interface AreaMask {
  x0: number;
  y0: number;
  cell: number;
  w: number;
  h: number;
  bits: Uint8Array;
}

const MAX_CELLS = 1_500_000;

/**
 * Raster mask of the parts of one hooping: closed outlines are filled (each on its own, so holes
 * of an object stay filled — the view errs on showing a stitch), open lines get a 1 mm band, and
 * the result grows by one cell so stitches right on an outline count as inside.
 */
export function outlineMask(lines: Polyline[], cell = 0.5): AreaMask | null {
  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;
  for (const l of lines)
    for (const p of l.points) {
      if (p.x < minX) minX = p.x;
      if (p.y < minY) minY = p.y;
      if (p.x > maxX) maxX = p.x;
      if (p.y > maxY) maxY = p.y;
    }
  if (!Number.isFinite(minX)) return null;
  const pad = 2;
  let c = cell;
  while (((maxX - minX + 2 * pad) / c) * ((maxY - minY + 2 * pad) / c) > MAX_CELLS) c *= 1.5;
  const x0 = minX - pad;
  const y0 = minY - pad;
  const w = Math.ceil((maxX - minX + 2 * pad) / c) + 1;
  const h = Math.ceil((maxY - minY + 2 * pad) / c) + 1;
  const bits = new Uint8Array(w * h);
  for (const l of lines) {
    if (l.closed && l.points.length >= 3) fillRing(bits, w, h, x0, y0, c, l.points);
    strokeLine(bits, w, h, x0, y0, c, l.points, l.closed, 1);
  }
  dilate(bits, w, h);
  return { x0, y0, cell: c, w, h, bits };
}

export function maskHas(m: AreaMask, x: number, y: number): boolean {
  const i = Math.floor((x - m.x0) / m.cell);
  const j = Math.floor((y - m.y0) / m.cell);
  if (i < 0 || j < 0 || i >= m.w || j >= m.h) return false;
  return m.bits[j * m.w + i] === 1;
}

/** Even-odd scanline fill of one ring (cell centres), edge-driven: O(edges + crossings). */
function fillRing(bits: Uint8Array, w: number, h: number, x0: number, y0: number, c: number, pts: { x: number; y: number }[]): void {
  const rows = new Map<number, number[]>();
  const n = pts.length;
  for (let k = 0; k < n; k++) {
    const a = pts[k];
    const b = pts[(k + 1) % n];
    if (a.y === b.y) continue;
    const ya = (a.y - y0) / c - 0.5;
    const yb = (b.y - y0) / c - 0.5;
    const lo = Math.max(0, Math.ceil(Math.min(ya, yb)));
    const hi = Math.min(h - 1, Math.ceil(Math.max(ya, yb)) - 1);
    for (let j = lo; j <= hi; j++) {
      const t = (j - ya) / (yb - ya);
      const x = (a.x - x0) / c - 0.5 + t * ((b.x - x0) / c - (a.x - x0) / c);
      let list = rows.get(j);
      if (!list) rows.set(j, (list = []));
      list.push(x);
    }
  }
  for (const [j, xs] of rows) {
    xs.sort((p, q) => p - q);
    for (let k = 0; k + 1 < xs.length; k += 2) {
      const i0 = Math.max(0, Math.ceil(xs[k]));
      const i1 = Math.min(w - 1, Math.floor(xs[k + 1]));
      for (let i = i0; i <= i1; i++) bits[j * w + i] = 1;
    }
  }
}

/** A band of `radius` mm along a polyline. */
function strokeLine(bits: Uint8Array, w: number, h: number, x0: number, y0: number, c: number, pts: { x: number; y: number }[], closed: boolean, radius: number): void {
  const r = Math.max(1, Math.round(radius / c));
  const stamp = (x: number, y: number) => {
    const ci = Math.floor((x - x0) / c);
    const cj = Math.floor((y - y0) / c);
    for (let j = Math.max(0, cj - r); j <= Math.min(h - 1, cj + r); j++) for (let i = Math.max(0, ci - r); i <= Math.min(w - 1, ci + r); i++) bits[j * w + i] = 1;
  };
  const segs = closed ? pts.length : pts.length - 1;
  if (pts.length === 1) stamp(pts[0].x, pts[0].y);
  for (let k = 0; k < segs; k++) {
    const a = pts[k];
    const b = pts[(k + 1) % pts.length];
    const len = Math.hypot(b.x - a.x, b.y - a.y);
    const steps = Math.max(1, Math.ceil(len / c));
    for (let s = 0; s <= steps; s++) stamp(a.x + ((b.x - a.x) * s) / steps, a.y + ((b.y - a.y) * s) / steps);
  }
}

function dilate(bits: Uint8Array, w: number, h: number): void {
  const src = bits.slice();
  for (let j = 0; j < h; j++)
    for (let i = 0; i < w; i++) {
      if (src[j * w + i]) continue;
      if ((i > 0 && src[j * w + i - 1]) || (i + 1 < w && src[j * w + i + 1]) || (j > 0 && src[(j - 1) * w + i]) || (j + 1 < h && src[(j + 1) * w + i])) bits[j * w + i] = 1;
    }
}

/**
 * The pattern with only the stitches `keep` accepts: the others become zero-length jumps parked at
 * the last kept position, except the move into the next kept stitch (a jump to where that stitch
 * starts), so no line crosses the hidden area. The command count stays the same, so the simulator
 * and highlights keep their indices.
 */
export function filterPattern(p: PatternData, keep: (x: number, y: number) => boolean): PatternData {
  const buffer = p.buffer.slice(0);
  const view = new DataView(buffer);
  const n = Math.floor(buffer.byteLength / 12);
  const kept = new Uint8Array(n);
  let firstKept = -1;
  for (let i = 0; i < n; i++) {
    const kind = view.getUint32(i * 12 + 8, true) & 0xff;
    if (kind !== CMD_STITCH) continue;
    if (keep(view.getFloat32(i * 12, true), view.getFloat32(i * 12 + 4, true))) {
      kept[i] = 1;
      if (firstKept < 0) firstKept = i;
    }
  }
  if (firstKept < 0) {
    // Nothing to show: every stitch becomes a jump to the origin of the first command.
    for (let i = 0; i < n; i++) {
      const flags = view.getUint32(i * 12 + 8, true);
      if ((flags & 0xff) === CMD_STITCH) view.setUint32(i * 12 + 8, (flags & ~0xff) | CMD_JUMP, true);
    }
    return { ...p, buffer };
  }
  let lastX = view.getFloat32(firstKept * 12, true);
  let lastY = view.getFloat32(firstKept * 12 + 4, true);
  for (let i = 0; i < n; i++) {
    const o = i * 12;
    const flags = view.getUint32(o + 8, true);
    const kind = flags & 0xff;
    if (kind === CMD_STITCH && kept[i]) {
      lastX = view.getFloat32(o, true);
      lastY = view.getFloat32(o + 4, true);
      continue;
    }
    // Jumps, trims, colour changes and stops stay as they are (a jump may lead into a kept run).
    if (kind !== CMD_STITCH) continue;
    // A hidden stitch becomes a jump: to where the next kept stitch starts, else parked.
    view.setUint32(o + 8, (flags & ~0xff) | CMD_JUMP, true);
    if (!(i + 1 < n && kept[i + 1] === 1)) {
      view.setFloat32(o, lastX, true);
      view.setFloat32(o + 4, lastY, true);
    }
  }
  return { ...p, buffer };
}

/** Box of all stitches (design mm), or null. */
export function stitchBox(d: DecodedStitches): Rect | null {
  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;
  for (let i = 0; i < d.count; i++) {
    if (d.kind[i] !== CMD_STITCH) continue;
    const x = d.x[i];
    const y = d.y[i];
    if (x < minX) minX = x;
    if (y < minY) minY = y;
    if (x > maxX) maxX = x;
    if (y > maxY) maxY = y;
  }
  return Number.isFinite(minX) ? { min: { x: minX, y: minY }, max: { x: maxX, y: maxY } } : null;
}
