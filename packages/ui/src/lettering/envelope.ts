// Envelopes (LT-11, AR-21, D-54): the shape's bounding box (shape coordinates, before the
// object transform) is mapped between two cubic Bézier curves. Control points are normalised to
// the box (x 0 = left … 1 = right, y 0 = top … 1 = bottom); a point at (u, v) of the box goes to
// lerp(top(u), bottom(u), v). Pure helpers shared by the envelope tool, the object panel and the
// mock engine.

import type { Affine, Envelope, KObject, Point, Polyline, Rect } from '@kasnak/engine-api';
import { applyAffine, boundsOfPoints } from '../lib/geometry';
import { flattenPath } from '../lib/bezier';

export type Quad = [Point, Point, Point, Point];

const p = (x: number, y: number): Point => ({ x, y });
/** A straight edge at height `y`, control points at thirds (like Rust `Envelope::default`). */
const flat = (y: number): Quad => [p(0, y), p(1 / 3, y), p(2 / 3, y), p(1, y)];
/** A straight edge from (0, y0) to (1, y1), control points at thirds. */
const line = (x0: number, y0: number, x1: number, y1: number): Quad => [
  p(x0, y0),
  p(x0 + (x1 - x0) / 3, y0 + (y1 - y0) / 3),
  p(x0 + ((x1 - x0) * 2) / 3, y0 + ((y1 - y0) * 2) / 3),
  p(x1, y1),
];
/** A symmetric curve from (0, end) through `mid` at the centre (cubic with inner points at x 1/3, 2/3). */
const bow = (end: number, mid: number): Quad => {
  // B(0.5) = (end + 3c + 3c + end) / 8 = mid  →  c = (8 mid − 2 end) / 6
  const c = (8 * mid - 2 * end) / 6;
  return [p(0, end), p(1 / 3, c), p(2 / 3, c), p(1, end)];
};

export interface EnvelopePreset {
  id: string;
  top: Quad;
  bottom: Quad;
}

/** Built-in envelope shapes, in chooser order. 'custom' is what any edit of the points becomes. */
export const ENVELOPE_PRESETS: EnvelopePreset[] = [
  { id: 'arch_up', top: bow(0.3, 0), bottom: bow(1, 0.7) },
  { id: 'arch_down', top: bow(0, 0.3), bottom: bow(0.7, 1) },
  { id: 'bridge', top: bow(0.35, 0), bottom: flat(1) },
  { id: 'valley', top: bow(0, 0.4), bottom: flat(1) },
  { id: 'double_arch', top: bow(0.25, 0), bottom: bow(0.75, 1) },
  { id: 'pinch', top: bow(0, 0.25), bottom: bow(1, 0.75) },
  { id: 'pennant', top: line(0, 0, 1, 0.3), bottom: line(0, 1, 1, 0.7) },
  { id: 'pennant_left', top: line(0, 0.3, 1, 0), bottom: line(0, 0.7, 1, 1) },
  { id: 'perspective', top: line(0.18, 0, 0.82, 0), bottom: flat(1) },
  { id: 'perspective_down', top: flat(0), bottom: line(0.18, 1, 0.82, 1) },
  { id: 'diamond', top: [p(0, 0.5), p(0.5, -0.17), p(0.5, -0.17), p(1, 0.5)], bottom: [p(0, 0.5), p(0.5, 1.17), p(0.5, 1.17), p(1, 0.5)] },
  { id: 'wave', top: [p(0, 0.15), p(1 / 3, -0.3), p(2 / 3, 0.6), p(1, 0.15)], bottom: [p(0, 0.85), p(1 / 3, 0.4), p(2 / 3, 1.3), p(1, 0.85)] },
];

export const PRESET_IDS = ENVELOPE_PRESETS.map((e) => e.id);

export function identityEnvelope(): Envelope {
  return { top: flat(0), bottom: flat(1) };
}

export function presetEnvelope(id: string): Envelope | null {
  const e = ENVELOPE_PRESETS.find((x) => x.id === id);
  return e ? { top: e.top.map((q) => ({ ...q })) as Quad, bottom: e.bottom.map((q) => ({ ...q })) as Quad, preset: id } : null;
}

export function cubic(q: Quad, t: number): Point {
  const s = 1 - t;
  const a = s * s * s;
  const b = 3 * s * s * t;
  const c = 3 * s * t * t;
  const d = t * t * t;
  return { x: a * q[0].x + b * q[1].x + c * q[2].x + d * q[3].x, y: a * q[0].y + b * q[1].y + c * q[2].y + d * q[3].y };
}

/** Normalised (u, v) → normalised warped point. */
export function warpNormalized(env: Envelope, u: number, v: number): Point {
  const t = cubic(env.top, u);
  const b = cubic(env.bottom, u);
  return { x: t.x + (b.x - t.x) * v, y: t.y + (b.y - t.y) * v };
}

/** Size of a box, never 0 (a flat shape keeps its other axis). */
function boxSize(box: Rect): { w: number; h: number } {
  return { w: Math.max(1e-6, box.max.x - box.min.x), h: Math.max(1e-6, box.max.y - box.min.y) };
}

/** Warp one shape point (shape coordinates) of an object whose un-warped box is `box`. */
export function warpPoint(env: Envelope, box: Rect, pt: Point): Point {
  const { w, h } = boxSize(box);
  const n = warpNormalized(env, (pt.x - box.min.x) / w, (pt.y - box.min.y) / h);
  return { x: box.min.x + n.x * w, y: box.min.y + n.y * h };
}

/** Normalised box point → shape coordinates. */
export function fromNormalized(box: Rect, n: Point): Point {
  const { w, h } = boxSize(box);
  return { x: box.min.x + n.x * w, y: box.min.y + n.y * h };
}

/** Shape coordinates → normalised box point. */
export function toNormalized(box: Rect, pt: Point): Point {
  const { w, h } = boxSize(box);
  return { x: (pt.x - box.min.x) / w, y: (pt.y - box.min.y) / h };
}

/** Points along a polyline no further apart than `step` (straight edges must bend when warped). */
export function densify(points: Point[], closed: boolean, step: number): Point[] {
  if (points.length < 2) return points.slice();
  const out: Point[] = [];
  const n = points.length;
  const segs = closed ? n : n - 1;
  for (let i = 0; i < segs; i++) {
    const a = points[i];
    const b = points[(i + 1) % n];
    out.push(a);
    const len = Math.hypot(b.x - a.x, b.y - a.y);
    const k = Math.floor(len / step);
    for (let j = 1; j <= k; j++) {
      const t = j / (k + 1);
      out.push({ x: a.x + (b.x - a.x) * t, y: a.y + (b.y - a.y) * t });
    }
  }
  if (!closed) out.push(points[n - 1]);
  return out;
}

/** Warp polylines (shape coordinates); edges are densified to `step` mm first. */
export function warpPolylines(env: Envelope, box: Rect, lines: Polyline[], step = 0.5): Polyline[] {
  return lines.map((l) => ({ closed: l.closed, points: densify(l.points, l.closed, step).map((q) => warpPoint(env, box, q)) }));
}

/** Is this envelope the identity (no visible warp)? */
export function isIdentityEnvelope(env: Envelope | null | undefined, eps = 1e-6): boolean {
  if (!env) return true;
  const id = identityEnvelope();
  return [...env.top, ...env.bottom].every((q, i) => {
    const r = i < 4 ? id.top[i] : id.bottom[i - 4];
    return Math.abs(q.x - r.x) < eps && Math.abs(q.y - r.y) < eps;
  });
}

/** Points of the shape in its own coordinates (no envelope), for the un-warped box; null for text (needs the layout). */
export function shapePoints(o: KObject): Point[] | null {
  const s = o.shape;
  switch (s.type) {
    case 'path':
      return flattenPath(s.path, 0.05).flatMap((l) => l.points);
    case 'column':
      return [...flattenPath(s.rail_a, 0.05), ...flattenPath(s.rail_b, 0.05)].flatMap((l) => l.points);
    case 'points':
      return s.points.slice();
    case 'stitches':
      return s.stitches.filter((c) => c.kind === 'stitch' || c.kind === 'jump').map((c) => ({ x: c.x, y: c.y }));
    case 'text':
      return null;
  }
}

/** The un-warped box of a non-text object (shape coordinates). */
export function shapeBox(o: KObject): Rect | null {
  const pts = shapePoints(o);
  return pts ? boundsOfPoints(pts) : null;
}

/** Can this object take an envelope? (stitch-only objects keep their needle points.) */
export function canEnvelope(o: KObject): boolean {
  return o.shape.type !== 'stitches' && o.shape.type !== 'points';
}

/**
 * Approximate un-warped box from the warped shape's box `warped` (shape coordinates): the
 * envelope region's normalised extent maps onto it. Used for text when only its (warped)
 * outlines are known.
 */
export function unwarpBox(env: Envelope, warped: Rect): Rect {
  const pts: Point[] = [];
  for (let i = 0; i <= 24; i++) {
    const u = i / 24;
    pts.push(warpNormalized(env, u, 0), warpNormalized(env, u, 1));
  }
  const n = boundsOfPoints(pts)!;
  const nw = Math.max(1e-6, n.max.x - n.min.x);
  const nh = Math.max(1e-6, n.max.y - n.min.y);
  const w = (warped.max.x - warped.min.x) / nw;
  const h = (warped.max.y - warped.min.y) / nh;
  const min = { x: warped.min.x - n.min.x * w, y: warped.min.y - n.min.y * h };
  return { min, max: { x: min.x + w, y: min.y + h } };
}

/** The envelope's frame (top curve, right side, bottom curve back, left side) in world mm. */
export function envelopeFrame(env: Envelope, box: Rect, m: Affine, steps = 32): Point[] {
  const out: Point[] = [];
  const at = (u: number, v: number) => applyAffine(m, fromNormalized(box, warpNormalized(env, u, v)));
  for (let i = 0; i <= steps; i++) out.push(at(i / steps, 0));
  for (let i = steps; i >= 0; i--) out.push(at(i / steps, 1));
  return out;
}

/** World positions of the 8 control points (top 0–3, bottom 4–7). */
export function controlPoints(env: Envelope, box: Rect, m: Affine): Point[] {
  return [...env.top, ...env.bottom].map((q) => applyAffine(m, fromNormalized(box, q)));
}

/** Envelope with control point `i` (0–7) moved to normalised `n`; `mirror` also moves its left–right partner symmetrically. */
export function moveControl(env: Envelope, i: number, n: Point, mirror = false): Envelope {
  const top = env.top.map((q) => ({ ...q })) as Quad;
  const bottom = env.bottom.map((q) => ({ ...q })) as Quad;
  const set = (k: number, q: Point) => {
    if (k < 4) top[k] = q;
    else bottom[k - 4] = q;
  };
  set(i, n);
  if (mirror) {
    const j = i < 4 ? 3 - i : 4 + (3 - (i - 4));
    if (j !== i) set(j, { x: 1 - n.x, y: n.y });
  }
  return { top, bottom, preset: 'custom' };
}

/** Round control points (keeps saved files tidy). */
export function roundEnvelope(env: Envelope, decimals = 4): Envelope {
  const f = 10 ** decimals;
  const r = (q: Point) => ({ x: Math.round(q.x * f) / f, y: Math.round(q.y * f) / f });
  return { top: env.top.map(r) as Quad, bottom: env.bottom.map(r) as Quad, ...(env.preset ? { preset: env.preset } : {}) };
}

/** Small SVG path (viewBox 0 0 40 28) of a preset's shape, for chooser tiles. */
export function presetIconPath(env: Envelope): string {
  const pad = { x: 6, y: 5, w: 28, h: 18 };
  const pt = (n: Point) => `${(pad.x + n.x * pad.w).toFixed(1)} ${(pad.y + n.y * pad.h).toFixed(1)}`;
  const top: string[] = [];
  const bottom: string[] = [];
  for (let i = 0; i <= 16; i++) {
    top.push(pt(warpNormalized(env, i / 16, 0)));
    bottom.push(pt(warpNormalized(env, (16 - i) / 16, 1)));
  }
  return `M${top.join('L')}L${bottom.join('L')}Z`;
}
