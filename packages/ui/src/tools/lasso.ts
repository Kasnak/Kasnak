// Lasso and crossing-line selection (SE-02) and "select the object underneath" (SE-04).
//   lasso    (Alt-drag on empty canvas): objects whose outline lies entirely inside the loop
//   crossing (Ctrl+Alt-drag): objects whose outline the drawn line crosses
//   stacked  (Alt-click): all objects under the pointer, top first; repeated Alt-clicks walk down
// Outlines come from engine.objectOutlines (design mm, transforms applied).

import type { ObjectId, Point, Polyline, Rect } from '@kasnak/engine-api';
import { distToPolyline, pointInPolygon } from '../lib/geometry';
import type { ToolContext } from './types';

export const boundsOfPoints = (pts: Point[]): Rect => ({
  min: { x: Math.min(...pts.map((p) => p.x)), y: Math.min(...pts.map((p) => p.y)) },
  max: { x: Math.max(...pts.map((p) => p.x)), y: Math.max(...pts.map((p) => p.y)) },
});

/** Do segments p1–p2 and q1–q2 intersect? */
export function segmentsIntersect(p1: Point, p2: Point, q1: Point, q2: Point): boolean {
  const d = (a: Point, b: Point, c: Point) => (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
  const d1 = d(q1, q2, p1);
  const d2 = d(q1, q2, p2);
  const d3 = d(p1, p2, q1);
  const d4 = d(p1, p2, q2);
  if (((d1 > 0 && d2 < 0) || (d1 < 0 && d2 > 0)) && ((d3 > 0 && d4 < 0) || (d3 < 0 && d4 > 0))) return true;
  const on = (a: Point, b: Point, c: Point) => Math.min(a.x, b.x) <= c.x && c.x <= Math.max(a.x, b.x) && Math.min(a.y, b.y) <= c.y && c.y <= Math.max(a.y, b.y);
  return (d1 === 0 && on(q1, q2, p1)) || (d2 === 0 && on(q1, q2, p2)) || (d3 === 0 && on(p1, p2, q1)) || (d4 === 0 && on(p1, p2, q2));
}

/** Every outline point inside the loop. */
export function insideLasso(outline: Polyline[], loop: Point[]): boolean {
  let any = false;
  for (const l of outline)
    for (const p of l.points) {
      any = true;
      if (!pointInPolygon(p, loop)) return false;
    }
  return any;
}

/** The line crosses (or touches) an outline. */
export function crossesLine(outline: Polyline[], line: Point[]): boolean {
  for (const l of outline) {
    const pts = l.closed ? [...l.points, l.points[0]] : l.points;
    for (let i = 1; i < pts.length; i++) for (let j = 1; j < line.length; j++) if (segmentsIntersect(pts[i - 1], pts[i], line[j - 1], line[j])) return true;
  }
  return false;
}

const rectsOverlap = (a: Rect, b: Rect) => a.min.x <= b.max.x && a.max.x >= b.min.x && a.min.y <= b.max.y && a.max.y >= b.min.y;

/** Selectable objects (visible, unlocked) whose bounds touch `r`, in sewing order. */
function candidates(ctx: ToolContext, r: Rect): ObjectId[] {
  const s = ctx.state();
  return (s.design?.objects ?? []).filter((o) => o.visible && !o.locked && s.bounds[o.id] && rectsOverlap(s.bounds[o.id], r)).map((o) => o.id);
}

/** Objects selected by a lasso loop (inside) or a crossing line. */
export async function objectsByStroke(ctx: ToolContext, pts: Point[], crossing: boolean): Promise<ObjectId[]> {
  if (pts.length < 2) return [];
  const ids = candidates(ctx, boundsOfPoints(pts));
  const out: ObjectId[] = [];
  const outlines = await Promise.all(ids.map((id) => ctx.controller.engine.objectOutlines(id).catch(() => [] as Polyline[])));
  ids.forEach((id, i) => {
    if (crossing ? crossesLine(outlines[i], pts) : insideLasso(outlines[i], pts)) out.push(id);
  });
  return out;
}

/** Objects under a point (closed outlines contain it, lines within `tol` mm), top first. */
export async function objectsUnder(ctx: ToolContext, p: Point, tol: number): Promise<ObjectId[]> {
  const r = { min: { x: p.x - tol, y: p.y - tol }, max: { x: p.x + tol, y: p.y + tol } };
  const ids = candidates(ctx, r);
  const outlines = await Promise.all(ids.map((id) => ctx.controller.engine.objectOutlines(id).catch(() => [] as Polyline[])));
  const hits: ObjectId[] = [];
  ids.forEach((id, i) => {
    const ol = outlines[i];
    // even-odd over all closed rings (holes), or near any line
    let inside = false;
    for (const l of ol) if (l.closed && l.points.length >= 3 && pointInPolygon(p, l.points)) inside = !inside;
    if (inside || ol.some((l) => distToPolyline(p, l) <= tol)) hits.push(id);
  });
  return hits.reverse(); // sewn last = on top
}

/** The next object down the stack after `current` (wraps); the top one when `current` isn't in it. */
export function nextInStack(stack: ObjectId[], current: ObjectId | null): ObjectId | null {
  if (!stack.length) return null;
  const i = current ? stack.indexOf(current) : -1;
  return stack[(i + 1) % stack.length];
}
