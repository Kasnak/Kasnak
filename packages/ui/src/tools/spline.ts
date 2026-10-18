// Tracing spline of the closed / open shape tools (K / J), also used by Reshape for curve points.
//
// The rule ("frozen tangents"):
//  - A corner point has no handles. A curve point gets a tangent along the direction from its
//    previous to its next point (one-sided at an open end); its in-handle is `tension` × the
//    segment before it, its out-handle `tension` × the segment after it. So a segment depends only
//    on its two end points and their tangents.
//  - When the point after a curve point is placed, that curve point's tangent is frozen (computed
//    from its two neighbours at that moment). Only the last point's tangent stays live: it follows
//    the pointer, which is the pending next point. Adding points therefore never changes an earlier
//    segment, and the rubber band (drawn with the pointer as the pending point) is exactly what a
//    click produces.
//  - The first point of a closed shape is the only exception: its previous neighbour is the last
//    point, known only when the shape closes, so its tangent settles then (the close preview shows
//    it before the click).
//  - A point with an explicit handle (press-and-drag while placing) uses that handle, mirrored, as
//    a symmetric node instead of an automatic tangent.
//  - Moving a placed point re-freezes its own tangent and its neighbours' (a local edit).

import type { PathNode, Point } from '@kasnak/engine-api';

export interface TracePoint {
  p: Point;
  curve: boolean;
  /** Frozen unit tangent (set when the next point was placed). Absent = live. */
  tangent?: Point;
  /** Explicit out-handle (absolute position); the in-handle mirrors it. */
  handle?: Point;
}

export interface TraceBuildOptions {
  closed: boolean;
  /** Handle length as a fraction of the neighbouring segment (see `tensionFor`). */
  tension: number;
  /** Open shapes: the pending point after the last one (the pointer), for its live tangent. */
  next?: Point | null;
}

/** Smoothness slider (0–100) → curve tension. 50 = ⅓ (the Catmull-Rom-like default). */
export const DEFAULT_SMOOTHNESS = 50;
export function tensionFor(smoothness: number): number {
  const s = Math.min(100, Math.max(0, Number.isFinite(smoothness) ? smoothness : DEFAULT_SMOOTHNESS));
  return 0.1 + (s / 100) * 2 * (1 / 3 - 0.1);
}

const EPS = 1e-9;
const d2 = (a: Point, b: Point) => Math.hypot(b.x - a.x, b.y - a.y);

/** Unit tangent of a curve point from its neighbours (one-sided when one is missing). */
export function autoTangent(prev: Point | null, p: Point, next: Point | null): Point | null {
  const a = prev ?? p;
  const b = next ?? p;
  const dx = b.x - a.x;
  const dy = b.y - a.y;
  const l = Math.hypot(dx, dy);
  return l < EPS ? null : { x: dx / l, y: dy / l };
}

/** Bézier nodes of the traced points under the frozen-tangent rule. */
export function traceNodes(points: TracePoint[], o: TraceBuildOptions): PathNode[] {
  const n = points.length;
  const wrap = o.closed && n > 2;
  return points.map((pt, i) => {
    const p = pt.p;
    if (pt.handle && d2(pt.handle, p) > EPS) {
      return { p: { ...p }, kind: 'symmetric', h_in: { x: 2 * p.x - pt.handle.x, y: 2 * p.y - pt.handle.y }, h_out: { ...pt.handle } };
    }
    if (!pt.curve) return { p: { ...p }, kind: 'corner' };
    const prev = i > 0 ? points[i - 1].p : wrap ? points[n - 1].p : null;
    let next = i < n - 1 ? points[i + 1].p : wrap ? points[0].p : (o.next ?? null);
    if (next && d2(next, p) < EPS) next = null;
    // The first point is never frozen (a closed shape settles it when closing).
    const t = i > 0 && pt.tangent ? pt.tangent : autoTangent(prev, p, next);
    if (!t) return { p: { ...p }, kind: 'corner' };
    const node: PathNode = { p: { ...p }, kind: 'smooth' };
    if (prev) {
      const k = d2(prev, p) * o.tension;
      node.h_in = { x: p.x - t.x * k, y: p.y - t.y * k };
    }
    if (next) {
      const k = d2(p, next) * o.tension;
      node.h_out = { x: p.x + t.x * k, y: p.y + t.y * k };
    }
    return node;
  });
}

/** Freeze point `j`'s tangent from its current neighbours (only inner points freeze). */
function refreeze(points: TracePoint[], j: number): void {
  const pt = points[j];
  if (!pt || j < 1 || j > points.length - 2) return;
  if (!pt.curve || pt.handle) {
    if (pt.tangent) points[j] = { ...pt, tangent: undefined };
    return;
  }
  const t = autoTangent(points[j - 1].p, pt.p, points[j + 1].p);
  points[j] = { ...pt, tangent: t ?? undefined };
}

/** Append a point: the previous last point's tangent freezes now. Returns a new array. */
export function placePoint(points: TracePoint[], pt: TracePoint): TracePoint[] {
  const out = [...points, { ...pt }];
  refreeze(out, out.length - 2);
  return out;
}

/** Remove the last point: the new last point's tangent is live again. */
export function removeLastPoint(points: TracePoint[]): TracePoint[] {
  const out = points.slice(0, -1);
  const k = out.length - 1;
  if (k >= 0 && out[k].tangent) out[k] = { ...out[k], tangent: undefined };
  return out;
}

/** Move point `i` to `p` (its explicit handle moves along); neighbours re-freeze. */
export function movePoint(points: TracePoint[], i: number, p: Point): TracePoint[] {
  const out = points.slice();
  const pt = out[i];
  if (!pt) return out;
  const dx = p.x - pt.p.x;
  const dy = p.y - pt.p.y;
  out[i] = { ...pt, p: { ...p }, handle: pt.handle ? { x: pt.handle.x + dx, y: pt.handle.y + dy } : undefined };
  for (const j of [i - 1, i, i + 1]) refreeze(out, j);
  return out;
}

/** Set (or clear, when too short) point `i`'s explicit out-handle. */
export function setHandle(points: TracePoint[], i: number, handle: Point | null): TracePoint[] {
  const out = points.slice();
  const pt = out[i];
  if (!pt) return out;
  out[i] = handle && d2(handle, pt.p) > EPS ? { ...pt, curve: true, handle: { ...handle }, tangent: undefined } : { ...pt, handle: undefined };
  return out;
}

/** Rotate `h` around `p` to the nearest multiple of `stepDeg` (length kept). */
export function snapHandleAngle(p: Point, h: Point, stepDeg = 15): Point {
  const dx = h.x - p.x;
  const dy = h.y - p.y;
  const l = Math.hypot(dx, dy);
  if (l < EPS) return { ...h };
  const step = (stepDeg * Math.PI) / 180;
  const a = Math.round(Math.atan2(dy, dx) / step) * step;
  return { x: p.x + Math.cos(a) * l, y: p.y + Math.sin(a) * l };
}
