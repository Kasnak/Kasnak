// Product preview math (D-37): fitting an item or photo into the view, design → item / photo
// matrices, own-photo scale calibration.

import type { Point, Rect } from '@kasnak/engine-api';

/** [a, b, c, d, e, f]: x' = a·x + c·y + e, y' = b·x + d·y + f (SVG / canvas order). */
export type Matrix = [number, number, number, number, number, number];

/** Screen placement of an item / photo: screen = (ox, oy) + zoom · point. */
export interface Fit {
  zoom: number;
  ox: number;
  oy: number;
}

export interface BoundsLike {
  minX: number;
  minY: number;
  maxX: number;
  maxY: number;
}

/** Fit `r` into a `w`×`h` box with `pad` px margin, centred. */
export function fitBounds(r: BoundsLike, w: number, h: number, pad: number): Fit {
  const bw = Math.max(1e-6, r.maxX - r.minX);
  const bh = Math.max(1e-6, r.maxY - r.minY);
  const zoom = Math.max(1e-6, Math.min((w - 2 * pad) / bw, (h - 2 * pad) / bh));
  return { zoom, ox: w / 2 - zoom * (r.minX + bw / 2), oy: h / 2 - zoom * (r.minY + bh / 2) };
}

export function rectToBounds(r: Rect): BoundsLike {
  return { minX: r.min.x, minY: r.min.y, maxX: r.max.x, maxY: r.max.y };
}

/** m1 ∘ m2 (apply m2 first). */
export function compose(m1: Matrix, m2: Matrix): Matrix {
  const [a1, b1, c1, d1, e1, f1] = m1;
  const [a2, b2, c2, d2, e2, f2] = m2;
  return [a1 * a2 + c1 * b2, b1 * a2 + d1 * b2, a1 * c2 + c1 * d2, b1 * c2 + d1 * d2, a1 * e2 + c1 * f2 + e1, b1 * e2 + d1 * f2 + f1];
}

export function fitMatrix(f: Fit): Matrix {
  return [f.zoom, 0, 0, f.zoom, f.ox, f.oy];
}

export function applyMatrix(m: Matrix, p: Point): Point {
  return { x: m[0] * p.x + m[2] * p.y + m[4], y: m[1] * p.x + m[3] * p.y + m[5] };
}

/** The point that `m` maps onto `p` (inverse of `applyMatrix`); `m` must not be degenerate. */
export function invertPoint(m: Matrix, p: Point): Point {
  const det = m[0] * m[3] - m[1] * m[2];
  const x = p.x - m[4];
  const y = p.y - m[5];
  return { x: (m[3] * x - m[2] * y) / det, y: (m[0] * y - m[1] * x) / det };
}

/** Move a design → item matrix by an extra offset (item mm), e.g. after dragging the design. */
export function withOffset(m: Matrix, dx: number, dy: number): Matrix {
  return [m[0], m[1], m[2], m[3], m[4] + dx, m[5] + dy];
}

/** Design mm → photo px: the design's centre at `center`, `pxPerMm` scale, rotated clockwise. */
export function photoMatrix(design: BoundsLike, center: Point, pxPerMm: number, rotationDeg: number): Matrix {
  const r = (rotationDeg * Math.PI) / 180;
  const cos = Math.cos(r) * pxPerMm;
  const sin = Math.sin(r) * pxPerMm;
  const cx = (design.minX + design.maxX) / 2;
  const cy = (design.minY + design.maxY) / 2;
  return [cos, sin, -sin, cos, center.x - (cos * cx - sin * cy), center.y - (sin * cx + cos * cy)];
}

/** Photo pixels per mm from a line of known length; null for a degenerate line or length. */
export function calibrate(a: Point, b: Point, mm: number): number | null {
  const px = Math.hypot(b.x - a.x, b.y - a.y);
  if (!(px >= 3) || !(mm > 0)) return null;
  return px / mm;
}

/** "Product" name of a garment view: its name without the "(front)" / "(ön)" suffix. */
export function productName(viewName: string): string {
  return viewName.replace(/\s*\([^)]*\)\s*$/, '').trim() || viewName;
}
