// Small 2-D vector helpers (millimetres, Y down — the engine's convention, D-11).

import type { Point } from '@kasnak/engine-api';

export const pt = (x: number, y: number): Point => ({ x, y });
export const add = (a: Point, b: Point): Point => ({ x: a.x + b.x, y: a.y + b.y });
export const sub = (a: Point, b: Point): Point => ({ x: a.x - b.x, y: a.y - b.y });
export const mul = (a: Point, k: number): Point => ({ x: a.x * k, y: a.y * k });
export const len = (a: Point): number => Math.hypot(a.x, a.y);
export const dist = (a: Point, b: Point): number => Math.hypot(a.x - b.x, a.y - b.y);
export const lerp = (a: Point, b: Point, t: number): Point => ({ x: a.x + (b.x - a.x) * t, y: a.y + (b.y - a.y) * t });

/** Unit vector (zero stays zero). */
export function norm(a: Point): Point {
  const l = len(a);
  return l > 1e-12 ? { x: a.x / l, y: a.y / l } : { x: 0, y: 0 };
}

/** `a` turned 90° clockwise on screen (Y down): the left-hand normal of a direction. */
export const perp = (a: Point): Point => ({ x: -a.y, y: a.x });

/** `p` rotated by `deg` (clockwise on screen, Y down) about `c`. */
export function rot(p: Point, deg: number, c: Point = { x: 0, y: 0 }): Point {
  const r = (deg * Math.PI) / 180;
  const cs = Math.cos(r);
  const sn = Math.sin(r);
  const dx = p.x - c.x;
  const dy = p.y - c.y;
  return { x: c.x + dx * cs - dy * sn, y: c.y + dx * sn + dy * cs };
}

/** Point on a circle; `deg` measured clockwise from +x on screen. */
export function polar(c: Point, r: number, deg: number): Point {
  const a = (deg * Math.PI) / 180;
  return { x: c.x + r * Math.cos(a), y: c.y + r * Math.sin(a) };
}

/** Round to 0.001 mm so element data stays small and stable. */
export const r3 = (v: number): number => Math.round(v * 1000) / 1000;
export const rp = (p: Point): Point => ({ x: r3(p.x), y: r3(p.y) });

export interface Box {
  minX: number;
  minY: number;
  maxX: number;
  maxY: number;
}

export function boxOf(points: Iterable<Point>): Box | null {
  let b: Box | null = null;
  for (const p of points) {
    if (!b) b = { minX: p.x, minY: p.y, maxX: p.x, maxY: p.y };
    else {
      if (p.x < b.minX) b.minX = p.x;
      if (p.y < b.minY) b.minY = p.y;
      if (p.x > b.maxX) b.maxX = p.x;
      if (p.y > b.maxY) b.maxY = p.y;
    }
  }
  return b;
}

export const boxCentre = (b: Box): Point => ({ x: (b.minX + b.maxX) / 2, y: (b.minY + b.maxY) / 2 });
export const boxWidth = (b: Box): number => b.maxX - b.minX;
export const boxHeight = (b: Box): number => b.maxY - b.minY;

/** Points of a polyline resampled every `step` mm by arc length (first and last kept). */
export function resample(points: Point[], step: number): Point[] {
  if (points.length < 2) return points.slice();
  const out: Point[] = [points[0]];
  // distance still to go along the polyline until the next sample
  let need = step;
  for (let i = 1; i < points.length; i++) {
    let a = points[i - 1];
    const b = points[i];
    let seg = dist(a, b);
    while (seg >= need && seg > 1e-12) {
      const p = lerp(a, b, need / seg);
      out.push(p);
      a = p;
      seg -= need;
      need = step;
    }
    need -= seg;
  }
  const last = points[points.length - 1];
  if (dist(out[out.length - 1], last) > step * 0.35) out.push(last);
  else out[out.length - 1] = last;
  return out;
}

/** Total length of a polyline. */
export function polyLength(points: Point[]): number {
  let l = 0;
  for (let i = 1; i < points.length; i++) l += dist(points[i - 1], points[i]);
  return l;
}
