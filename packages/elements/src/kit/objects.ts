// Design objects of the artwork (kasnak-core `Object` JSON) and geometry helpers on them: bounds,
// moving / scaling geometry in place (no transform left behind), id refresh.

import {
  defaultFill,
  defaultLocks,
  defaultRun,
  defaultSatin,
  newId,
  type Affine,
  type KObject,
  type Path,
  type Point,
  type Rect,
  type Shape,
  type StitchKind,
} from '@kasnak/engine-api';
import { applyAffine, flattenPath, mapPath, polyPath, smoothPath } from './path';
import { boxOf, r3, rp, type Box } from './vec';
import type { ColumnRails } from './shapes';

export function makeObject(id: string, name: string, thread: number, shape: Shape, stitch: StitchKind): KObject {
  return { id, name, thread, shape, stitch, underlay: { mode: 'auto' }, locks: defaultLocks(), visible: true, locked: false };
}

/** Satin column from rails (stitches follow the rungs). */
export function columnShape(r: ColumnRails): Shape {
  return {
    type: 'column',
    rail_a: smoothPath(r.a, false),
    rail_b: smoothPath(r.b, false),
    rungs: r.rungs.map(([p, q]) => [rp(p), rp(q)] as [Point, Point]),
  };
}

export const satinStitch = (): StitchKind => ({ type: 'satin', ...defaultSatin() });

/** Satin line along a path (`centre_line` for closed paths): a border of `width` mm. */
export function satinLineStitch(width: number, closed: boolean): StitchKind {
  return { type: 'satin', ...defaultSatin(), width: r3(width), centre_line: closed };
}

/** Running stitch; `repeats` 3 = triple (bean) run. */
export function runStitch(repeats: 1 | 3 = 1, length?: number): StitchKind {
  const r = defaultRun();
  return { type: 'run', ...r, repeats, length: length ?? (repeats === 3 ? 2.2 : r.length) };
}

export function fillStitch(angle: number): StitchKind {
  return { type: 'fill', ...defaultFill(), angle_deg: angle };
}

export { polyPath, smoothPath };

// ----- geometry of objects -------------------------------------------------------------------------

function shapePoints(shape: Shape): Point[] {
  switch (shape.type) {
    case 'path':
      return flattenPath(shape.path).flatMap((l) => l.points);
    case 'column':
      return [...flattenPath(shape.rail_a), ...flattenPath(shape.rail_b)].flatMap((l) => l.points);
    case 'points':
      return shape.points;
    case 'stitches':
      return shape.stitches.filter((s) => s.kind === 'stitch' || s.kind === 'jump').map((s) => ({ x: s.x, y: s.y }));
    case 'text':
      return [];
  }
}

/** Half the drawn width of a line object (satin lines, runs), so bounds include the thread. */
function halfWidth(o: KObject): number {
  if (o.stitch.type === 'satin' && o.shape.type === 'path') {
    const closed = o.shape.path.subpaths.every((s) => s.closed);
    if (!closed || o.stitch.centre_line) return o.stitch.width / 2;
  }
  if (o.stitch.type === 'run') return 0.25;
  return 0;
}

/** Bounds of an object's geometry (transform applied, satin line width included); null for text. */
export function objectBox(o: KObject): Box | null {
  const pts = shapePoints(o.shape);
  const m = o.transform;
  const b = boxOf(m ? pts.map((p) => applyAffine(m, p)) : pts);
  if (!b) return null;
  const h = halfWidth(o);
  return { minX: b.minX - h, minY: b.minY - h, maxX: b.maxX + h, maxY: b.maxY + h };
}

export function objectsBox(objects: KObject[]): Box | null {
  let out: Box | null = null;
  for (const o of objects) {
    const b = objectBox(o);
    if (!b) continue;
    out = out ? { minX: Math.min(out.minX, b.minX), minY: Math.min(out.minY, b.minY), maxX: Math.max(out.maxX, b.maxX), maxY: Math.max(out.maxY, b.maxY) } : b;
  }
  return out;
}

export const boxToRect = (b: Box): Rect => ({ min: { x: r3(b.minX), y: r3(b.minY) }, max: { x: r3(b.maxX), y: r3(b.maxY) } });

/**
 * The object with `m` applied to its geometry (paths, rails, rungs, points, entry / exit, angle
 * lines) instead of its transform. Text keeps its geometry and gets `m` composed into its transform.
 * `widthScale` scales satin line widths (default: unchanged, so borders keep their width).
 */
export function bakeAffine(o: KObject, m: Affine, widthScale = 1): KObject {
  const f = (p: Point) => applyAffine(m, p);
  const out: KObject = structuredClone(o);
  if (o.shape.type === 'text') {
    const t = o.transform ?? ([1, 0, 0, 1, 0, 0] as Affine);
    out.transform = multiply(m, t);
    return out;
  }
  // Geometry is baked only for objects without a transform of their own; others compose.
  if (o.transform) {
    out.transform = multiply(m, o.transform);
    return out;
  }
  const sh = out.shape;
  if (sh.type === 'path') sh.path = mapPath(sh.path, f);
  else if (sh.type === 'column') {
    sh.rail_a = mapPath(sh.rail_a, f);
    sh.rail_b = mapPath(sh.rail_b, f);
    sh.rungs = sh.rungs.map(([p, q]) => [rp(f(p)), rp(f(q))] as [Point, Point]);
  } else if (sh.type === 'points') sh.points = sh.points.map((p) => rp(f(p)));
  else if (sh.type === 'stitches') sh.stitches = sh.stitches.map((s) => ({ ...s, ...rp(f(s)) }));
  if (out.entry) out.entry = rp(f(out.entry));
  if (out.exit) out.exit = rp(f(out.exit));
  if (out.angle_lines) out.angle_lines = out.angle_lines.map(([p, q]) => [rp(f(p)), rp(f(q))] as [Point, Point]);
  if (out.stitch.type === 'satin' && widthScale !== 1) out.stitch.width = r3(out.stitch.width * widthScale);
  // A mirrored fill keeps its look: mirror the stitch angle too.
  const det = m[0] * m[3] - m[1] * m[2];
  if (det < 0 && out.stitch.type === 'fill') out.stitch.angle_deg = r3((180 - out.stitch.angle_deg + 360) % 180);
  return out;
}

export function multiply(a: Affine, b: Affine): Affine {
  return [
    a[0] * b[0] + a[2] * b[1],
    a[1] * b[0] + a[3] * b[1],
    a[0] * b[2] + a[2] * b[3],
    a[1] * b[2] + a[3] * b[3],
    a[0] * b[4] + a[2] * b[5] + a[4],
    a[1] * b[4] + a[3] * b[5] + a[5],
  ];
}

export const translate = (dx: number, dy: number): Affine => [1, 0, 0, 1, dx, dy];
export const scaleAbout = (k: number, c: Point = { x: 0, y: 0 }): Affine => [k, 0, 0, k, c.x - k * c.x, c.y - k * c.y];

/** Copies with fresh ids (default random UUIDs). */
export function freshIds(objects: KObject[], id: () => string = newId): KObject[] {
  return objects.map((o) => ({ ...structuredClone(o), id: id() }));
}

/** Closed or open path of an object, if it is a path. */
export function pathOf(o: KObject): Path | null {
  return o.shape.type === 'path' ? o.shape.path : null;
}
