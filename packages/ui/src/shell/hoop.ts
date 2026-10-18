// Hoop shapes (HO-03, D-44): rectangular and oval sewing fields. Pure geometry for the canvas
// background / frame, the out-of-field tint and the "fit to hoop" fix.

import type { Hoop, Rect } from '@kasnak/engine-api';
import { CMD_STITCH, type DecodedStitches } from '../lib/stitchBuffer';

export type HoopShape = 'rect' | 'oval';

export function hoopShape(h: Pick<Hoop, 'shape'> | null | undefined): HoopShape {
  return h?.shape === 'oval' ? 'oval' : 'rect';
}

/** Is the design point inside the sewing field (origin = hoop centre)? */
export function insideField(h: Pick<Hoop, 'width' | 'height' | 'shape'>, x: number, y: number, eps = 1e-6): boolean {
  const hw = h.width / 2;
  const hh = h.height / 2;
  if (hoopShape(h) === 'oval') return (x * x) / (hw * hw) + (y * y) / (hh * hh) <= 1 + eps;
  return Math.abs(x) <= hw + eps && Math.abs(y) <= hh + eps;
}

/**
 * Largest uniform scale (≤ `max`) that makes a rectangle of `w` × `h` fit the field with `margin`
 * mm to spare, when centred: rectangle → per axis; oval → the box corners on the ellipse.
 */
export function fitScaleFor(h: Pick<Hoop, 'width' | 'height' | 'shape'>, w: number, hgt: number, margin = 1, max = 1): number {
  const a = Math.max(0.5, h.width / 2 - margin);
  const b = Math.max(0.5, h.height / 2 - margin);
  if (w <= 0 && hgt <= 0) return max;
  let s: number;
  if (hoopShape(h) === 'oval') {
    const k = Math.sqrt((w / 2 / a) ** 2 + (hgt / 2 / b) ** 2);
    s = k > 0 ? 1 / k : max;
  } else {
    s = Math.min(w > 0 ? (2 * a) / w : Infinity, hgt > 0 ? (2 * b) / hgt : Infinity);
  }
  return Math.min(max, s);
}

/** Does `rect` (design mm) fit inside the field as it is? */
export function rectInField(h: Pick<Hoop, 'width' | 'height' | 'shape'>, r: Rect): boolean {
  const pts = [r.min, r.max, { x: r.min.x, y: r.max.y }, { x: r.max.x, y: r.min.y }];
  return pts.every((p) => insideField(h, p.x, p.y, 1e-3));
}

/** SVG path (design mm) of the stitch segments that leave an oval field (`a`, `b` = semi-axes). */
export function outOfOvalPath(d: DecodedStitches, a: number, b: number, maxSegments = 20000): string {
  const out = (i: number) => (d.x[i] * d.x[i]) / (a * a) + (d.y[i] * d.y[i]) / (b * b) > 1;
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

/** Margin (mm) between the sewing field and the drawn hoop frame (same rule as CanvasOverlay). */
export function frameMargin(h: Pick<Hoop, 'width' | 'height'>): number {
  return Math.max(3, Math.min(h.width, h.height) * 0.04);
}
