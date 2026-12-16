// Tracing spline of the closed / open shape tools (K / J), also used by Reshape for curve points.
//
// The rule:
//  - The line rounds through its curve points as in tools/arcs.ts: true arcs, also out of and into corners.
//  - Directions are frozen: when the point after a curve point is placed, that curve point's direction is
//    settled. Only the last point's stays live: it follows the pointer, which is the pending next point.
//    Adding points therefore never changes an earlier segment, and the rubber band (drawn with the pointer
//    as the pending point) is exactly what a click produces.
//  - The first point of a closed shape is the only exception: its previous neighbour is the last point,
//    known only when the shape closes, so it settles then (the close preview shows it before the click).
//  - A point with an explicit handle (press-and-drag while placing) uses that handle, mirrored, as a
//    symmetric node instead.
//  - Moving a placed point re-freezes its own direction and its neighbours' (a local edit).

import type { PathNode, Point } from '@kasnak/engine-api';
import { arcTangent, roundNodes } from './arcs';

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
  /** See `tensionFor`: ⅓ = true arcs. */
  tension: number;
  /** Open shapes: the pending point after the last one (the pointer), for its live tangent. */
  next?: Point | null;
}

/** Smoothness slider (0–100) → curve tension: how far curves bulge. 50 = ⅓, true arcs. */
export const DEFAULT_SMOOTHNESS = 50;
export function tensionFor(smoothness: number): number {
  const s = Math.min(100, Math.max(0, Number.isFinite(smoothness) ? smoothness : DEFAULT_SMOOTHNESS));
  return 0.1 + (s / 100) * 2 * (1 / 3 - 0.1);
}

const EPS = 1e-9;
const d2 = (a: Point, b: Point) => Math.hypot(b.x - a.x, b.y - a.y);

/** Handles scale of `roundNodes` for a tension. */
export const roundnessOf = (tension: number): number => tension * 3;

/** Bézier nodes of the traced points (directions frozen where the next point is placed). */
export function traceNodes(points: TracePoint[], o: TraceBuildOptions): PathNode[] {
  const mirrored = (pt: TracePoint) => pt.handle && d2(pt.handle, pt.p) > EPS && { h_in: { x: 2 * pt.p.x - pt.handle.x, y: 2 * pt.p.y - pt.handle.y }, h_out: pt.handle };
  // The first point is never frozen (a closed shape settles it when closing).
  const list = points.map((pt, i) => ({ p: pt.p, curve: pt.curve, tangent: i > 0 ? pt.tangent : undefined, ...mirrored(pt) }));
  const nodes = roundNodes(list, { closed: o.closed, roundness: roundnessOf(o.tension), next: o.next });
  nodes.forEach((n, i) => {
    if (mirrored(points[i])) n.kind = 'symmetric';
  });
  return nodes;
}

/** Freeze point `j`'s tangent from its current neighbours (only inner points freeze). */
function refreeze(points: TracePoint[], j: number): void {
  const pt = points[j];
  if (!pt || j < 1 || j > points.length - 2) return;
  if (!pt.curve || pt.handle) {
    if (pt.tangent) points[j] = { ...pt, tangent: undefined };
    return;
  }
  const t = arcTangent(points[j - 1].p, pt.p, points[j + 1].p);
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
