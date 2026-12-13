// Final-product drawing (D-96): how wide the thread of each stitch lies once it is sewn.
//
// Thread lies flat and spreads on the fabric, so the rows of a fill and the zig-zag of a satin
// close up into one surface. With `spread` on, every fill and satin stitch is drawn a little wider
// than the spacing of its threads when they lie open (`coreWidth`, never thinner than the thread),
// so nothing sewn before shows between them, over a matte band of its colour two spacings wide
// (`bandWidth`) that fills what round thread ends, a satin's zig-zag (the triangles at the column
// edges where zig and zag meet) and uneven rows leave open. The shaders light spread threads
// evenly across, so rows that overlap (Kasnak's fills sew adjacent rows half the spacing apart,
// D-33) look the same whichever way they were sewn: no light and dark bands between sections.
// Running stitches and lone details keep the thread width and get no band.
//
// Spacing of stitch i: the nearest stitches of the same run (no jump, trim or colour change in
// between) lying roughly parallel (within 20°) beside its midpoint, one on each side, the nearer
// of the two; a stitch with neighbours on one side only (an outline, the edge row of a fill) gets
// none. Its own neighbours in the stream are skipped (a satin's return stitch, the next stitch of
// a fill row), and so are stitches on the same line (a bean stitch). Fanning stitches (a satin
// round a curve) count the spacing at their far end. In a satin (the stitch turns back over
// itself) the next stitch in the same direction is two rail steps away, so its threads lie half
// that apart. Threads farther apart than SPREAD_OPEN_MM are open stitching (light fills, ripple,
// stipple): the fabric shows there.

import { INSTANCE_STRIDE, type SegmentList } from './segments';

/** The band is this much wider than two thread spacings. */
export const SPREAD_FACTOR = 1.15;
/** A spread thread is this much wider than the spacing of its threads. */
export const CORE_FACTOR = 1.08;
/** Thread spacing above which stitching stays open (mm). */
export const SPREAD_OPEN_MM = 0.65;
/** Stitches within this angle count as parallel. */
const COS_PARALLEL = Math.cos((20 * Math.PI) / 180);
/** Closer than this (mm), a parallel stitch lies on the same line (a bean stitch, a doubled run). */
const SAME_LINE_MM = 0.05;

/** Width of the matte band under a stitch whose threads are `spacing` mm apart. */
export const bandWidth = (spacing: number): number => SPREAD_FACTOR * 2 * spacing;
/** Width a spread stitch is drawn with (mm), at least the thread width (`thread`). */
export const coreWidth = (spacing: number, thread: number): number => Math.max(thread, CORE_FACTOR * spacing);

/** The spacing of each segment's threads in mm; 0 = no spread (the thread as it is). */
export function spreadOf(list: SegmentList): Float32Array {
  const n = list.count;
  const out = new Float32Array(n);
  if (n < 3) return out;
  const c = list.coords;
  const run = list.run;
  const len = new Float32Array(n);
  const ux = new Float32Array(n);
  const uy = new Float32Array(n);
  // Every segment goes into each grid cell of its bounding box; a cell is as wide as the widest
  // gap that counts (a satin's two rail steps), so the 3 × 3 cells round a midpoint hold every
  // segment that matters to it.
  const cell = 2 * SPREAD_OPEN_MM + 0.3;
  const grid = new Map<number, number[]>();
  const key = (ix: number, iy: number) => (ix + 32768) * 65536 + (iy + 32768);
  for (let i = 0; i < n; i++) {
    const o = i * 4;
    const dx = c[o + 2] - c[o];
    const dy = c[o + 3] - c[o + 1];
    const l = Math.hypot(dx, dy);
    len[i] = l;
    if (l < 1e-3) continue;
    ux[i] = dx / l;
    uy[i] = dy / l;
    const x0 = Math.floor(Math.min(c[o], c[o + 2]) / cell);
    const x1 = Math.floor(Math.max(c[o], c[o + 2]) / cell);
    const y0 = Math.floor(Math.min(c[o + 1], c[o + 3]) / cell);
    const y1 = Math.floor(Math.max(c[o + 1], c[o + 3]) / cell);
    for (let ix = x0; ix <= x1; ix++) {
      for (let iy = y0; iy <= y1; iy++) {
        const k = key(ix, iy);
        const list = grid.get(k);
        if (list) list.push(i);
        else grid.set(k, [i]);
      }
    }
  }
  /** Does segment k (a stream neighbour of i) turn back over i, as a satin's return stitch does? */
  const turnsBack = (i: number, k: number): boolean => {
    if (k < 0 || k >= n || run[k] !== run[i] || len[k] < 1e-3) return false;
    if (ux[i] * ux[k] + uy[i] * uy[k] > -0.5) return false;
    const o = k * 4;
    const t = ((c[o] + c[o + 2]) / 2 - c[i * 4]) * ux[i] + ((c[o + 1] + c[o + 3]) / 2 - c[i * 4 + 1]) * uy[i];
    return t >= 0 && t <= len[i];
  };
  const seen = new Int32Array(n).fill(-1);
  for (let i = 0; i < n; i++) {
    if (len[i] < 1e-3) continue;
    const o = i * 4;
    const mx = (c[o] + c[o + 2]) / 2;
    const my = (c[o + 1] + c[o + 3]) / 2;
    let left = Infinity;
    let right = Infinity;
    const cx = Math.floor(mx / cell);
    const cy = Math.floor(my / cell);
    for (let ix = cx - 1; ix <= cx + 1; ix++) {
      for (let iy = cy - 1; iy <= cy + 1; iy++) {
        const list = grid.get(key(ix, iy));
        if (!list) continue;
        for (const j of list) {
          if (seen[j] === i) continue;
          seen[j] = i;
          if (j === i || j === i - 1 || j === i + 1 || run[j] !== run[i]) continue;
          const dot = ux[i] * ux[j] + uy[i] * uy[j];
          if (Math.abs(dot) < COS_PARALLEL) continue;
          const q = j * 4;
          const rx = mx - c[q];
          const ry = my - c[q + 1];
          const t = rx * ux[j] + ry * uy[j];
          if (t < 0 || t > len[j]) continue; // j must lie beside the midpoint, not before or after it
          const across = ux[j] * ry - uy[j] * rx; // signed distance of the midpoint from j's line
          if (Math.abs(across) < SAME_LINE_MM) continue;
          const gap = Math.abs(across) + 0.5 * len[i] * Math.sqrt(Math.max(0, 1 - dot * dot));
          // Which side of i: the foot point on j against i's normal (-uy, ux).
          const side = (c[q] + ux[j] * t - mx) * -uy[i] + (c[q + 1] + uy[j] * t - my) * ux[i];
          if (side >= 0) left = Math.min(left, gap);
          else right = Math.min(right, gap);
        }
      }
    }
    if (left === Infinity || right === Infinity) continue;
    const zigzag = turnsBack(i, i - 1) || turnsBack(i, i + 1);
    const spacing = Math.min(left, right) / (zigzag ? 2 : 1);
    if (spacing <= SPREAD_OPEN_MM) out[i] = spacing;
  }
  return out;
}

/**
 * Store the spacing in the alpha byte of packed instances (`packInstances`), which the shaders
 * read only with `spread` on: spacing / SPREAD_OPEN_MM × 255, 0 = none.
 */
export function writeSpread(instances: ArrayBuffer, spacing: Float32Array): void {
  const bytes = new Uint8Array(instances);
  const n = Math.min(spacing.length, Math.floor(bytes.length / INSTANCE_STRIDE));
  for (let i = 0; i < n; i++) {
    const s = spacing[i];
    bytes[i * INSTANCE_STRIDE + 19] = s > 0 ? Math.max(1, Math.min(255, Math.round((s / SPREAD_OPEN_MM) * 255))) : 0;
  }
}

/**
 * GLSL: decode that byte (`a`, the normalized alpha) into the band and spread thread half widths
 * in device px. A segment without spread gets no band and the plain thread.
 */
export const SPREAD_GLSL = /* glsl */ `
vec2 spreadHalfWidths(float a, float threadHalfPx, float pxPerMm) {
  float spacing = a * ${SPREAD_OPEN_MM.toFixed(4)};
  if (spacing <= 0.0) return vec2(0.0, threadHalfPx);
  float band = ${SPREAD_FACTOR.toFixed(4)} * spacing * pxPerMm;
  float core = max(threadHalfPx, ${CORE_FACTOR.toFixed(4)} * spacing * 0.5 * pxPerMm);
  return vec2(band, core);
}
`;
