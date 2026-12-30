// Rounded rectangles with a radius per corner (IN-02). The radius is baked into the path (plain
// Bézier arcs), and a path that is such a rectangle is recognised again, so a selected rectangle
// shows corner-radius handles with Select: drag one = all corners, Alt = just that corner.

import type { KObject, Path, PathNode, Point } from '@kasnak/engine-api';
import { applyAffine, IDENTITY_AFFINE, invert } from '../lib/geometry';
import type { AppState } from '../store/store';
import { roomInside } from '../lib/fingers';

/** Radii: top-left, top-right, bottom-right, bottom-left (mm). */
export type Radii = [number, number, number, number];

export interface RoundedRect {
  x0: number;
  y0: number;
  x1: number;
  y1: number;
  radii: Radii;
}

const K = 0.5522847498;
const EPS = 1e-6;

/** Largest radius a corner can have (half the shorter side). */
export const maxRadius = (r: Pick<RoundedRect, 'x0' | 'y0' | 'x1' | 'y1'>) => Math.min(r.x1 - r.x0, r.y1 - r.y0) / 2;

/** Closed path of the rectangle, clockwise from the top-left corner (y down). */
export function roundedRectPath(rect: RoundedRect): Path {
  const { x0, y0, x1, y1 } = rect;
  const m = maxRadius(rect);
  const [a, b, c, d] = rect.radii.map((r) => Math.max(0, Math.min(m, r))) as Radii;
  const nodes: PathNode[] = [];
  const corner = (p: Point) => nodes.push({ p, kind: 'corner' });
  // top-left end of the arc on the top edge
  if (a > EPS) nodes.push({ p: { x: x0 + a, y: y0 }, kind: 'smooth', h_in: { x: x0 + a - K * a, y: y0 } });
  else corner({ x: x0, y: y0 });
  if (b > EPS) {
    nodes.push({ p: { x: x1 - b, y: y0 }, kind: 'smooth', h_out: { x: x1 - b + K * b, y: y0 } });
    nodes.push({ p: { x: x1, y: y0 + b }, kind: 'smooth', h_in: { x: x1, y: y0 + b - K * b } });
  } else corner({ x: x1, y: y0 });
  if (c > EPS) {
    nodes.push({ p: { x: x1, y: y1 - c }, kind: 'smooth', h_out: { x: x1, y: y1 - c + K * c } });
    nodes.push({ p: { x: x1 - c, y: y1 }, kind: 'smooth', h_in: { x: x1 - c + K * c, y: y1 } });
  } else corner({ x: x1, y: y1 });
  if (d > EPS) {
    nodes.push({ p: { x: x0 + d, y: y1 }, kind: 'smooth', h_out: { x: x0 + d - K * d, y: y1 } });
    nodes.push({ p: { x: x0, y: y1 - d }, kind: 'smooth', h_in: { x: x0, y: y1 - d + K * d } });
  } else corner({ x: x0, y: y1 });
  if (a > EPS) nodes.push({ p: { x: x0, y: y0 + a }, kind: 'smooth', h_out: { x: x0, y: y0 + a - K * a } });
  return { subpaths: [{ closed: true, nodes }] };
}

const close = (a: Point | undefined, b: Point | undefined, tol: number) =>
  (!a && !b) || (!!a && !!b && Math.abs(a.x - b.x) <= tol && Math.abs(a.y - b.y) <= tol);

/** The rounded rectangle a path is (any start node, either direction of corners kept), or null. */
export function parseRoundedRect(path: Path): RoundedRect | null {
  if (path.subpaths.length !== 1 || !path.subpaths[0].closed) return null;
  const ns = path.subpaths[0].nodes;
  if (ns.length < 4 || ns.length > 8) return null;
  const xs = ns.map((n) => n.p.x);
  const ys = ns.map((n) => n.p.y);
  const x0 = Math.min(...xs);
  const x1 = Math.max(...xs);
  const y0 = Math.min(...ys);
  const y1 = Math.max(...ys);
  if (x1 - x0 < EPS || y1 - y0 < EPS) return null;
  const tol = Math.max(1e-4, (x1 - x0 + y1 - y0) * 1e-6);
  const on = (n: PathNode) => Math.abs(n.p.x - x0) <= tol || Math.abs(n.p.x - x1) <= tol || Math.abs(n.p.y - y0) <= tol || Math.abs(n.p.y - y1) <= tol;
  if (!ns.every(on)) return null;
  // radius of each corner from the nodes on its two edges
  const top = ns.filter((n) => Math.abs(n.p.y - y0) <= tol).map((n) => n.p.x);
  const bottom = ns.filter((n) => Math.abs(n.p.y - y1) <= tol).map((n) => n.p.x);
  const left = ns.filter((n) => Math.abs(n.p.x - x0) <= tol).map((n) => n.p.y);
  const right = ns.filter((n) => Math.abs(n.p.x - x1) <= tol).map((n) => n.p.y);
  if (!top.length || !bottom.length || !left.length || !right.length) return null;
  const radii: Radii = [Math.min(...top) - x0, x1 - Math.max(...top), x1 - Math.max(...bottom), Math.min(...bottom) - x0];
  const check: Radii = [Math.min(...left) - y0, Math.min(...right) - y0, y1 - Math.max(...right), y1 - Math.max(...left)];
  for (let i = 0; i < 4; i++) if (Math.abs(radii[i] - check[i]) > tol * 10) return null;
  const rect: RoundedRect = { x0, y0, x1, y1, radii: radii.map((r) => (r < tol ? 0 : r)) as Radii };
  // It must be exactly the path we would build (in some rotation).
  const ref = roundedRectPath(rect).subpaths[0].nodes;
  if (ref.length !== ns.length) return null;
  const htol = tol * 10;
  for (let shift = 0; shift < ns.length; shift++) {
    let ok = true;
    for (let i = 0; i < ns.length && ok; i++) {
      const a = ref[i];
      const b = ns[(i + shift) % ns.length];
      ok = close(a.p, b.p, htol) && close(a.h_in, b.h_in, htol) && close(a.h_out, b.h_out, htol);
    }
    if (ok) return rect;
  }
  return null;
}

export interface SelectedRoundedRect {
  object: KObject;
  rect: RoundedRect;
}

/** The single selected, unlocked rectangle (rounded or not), if any. */
export function selectedRoundedRect(s: Pick<AppState, 'selection' | 'design'>): SelectedRoundedRect | null {
  if (s.selection.length !== 1 || !s.design) return null;
  const o = s.design.objects.find((x) => x.id === s.selection[0]);
  if (!o || o.locked || !o.visible || o.shape.type !== 'path') return null;
  const rect = parseRoundedRect(o.shape.path);
  return rect ? { object: o, rect } : null;
}

/** Handle positions (local / world / screen): at each arc centre, at least `minPx` inside the corner. */
export function radiusHandles(rr: SelectedRoundedRect, toScreen: (p: Point) => Point, minPx = 14): { corner: number; local: Point; world: Point; screen: Point }[] {
  const m = rr.object.transform ?? IDENTITY_AFFINE;
  const scale = Math.max(1e-9, Math.hypot(m[0], m[1]));
  const s0 = toScreen(applyAffine(m, { x: 0, y: 0 }));
  const s1 = toScreen(applyAffine(m, { x: 1, y: 0 }));
  const pxPerLocal = Math.max(1e-9, Math.hypot(s1.x - s0.x, s1.y - s0.y));
  void scale;
  if (!roomInside((rr.rect.x1 - rr.rect.x0) * pxPerLocal, (rr.rect.y1 - rr.rect.y0) * pxPerLocal)) return [];
  const minLocal = Math.min(minPx / pxPerLocal, maxRadius(rr.rect));
  const { x0, y0, x1, y1, radii } = rr.rect;
  const corners: [Point, Point][] = [
    [{ x: x0, y: y0 }, { x: 1, y: 1 }],
    [{ x: x1, y: y0 }, { x: -1, y: 1 }],
    [{ x: x1, y: y1 }, { x: -1, y: -1 }],
    [{ x: x0, y: y1 }, { x: 1, y: -1 }],
  ];
  return corners.map(([c, dir], i) => {
    const d = Math.max(radii[i], minLocal);
    const local = { x: c.x + dir.x * d, y: c.y + dir.y * d };
    const world = applyAffine(m, local);
    return { corner: i, local, world, screen: toScreen(world) };
  });
}

/** Radius for corner `i` when its handle is dragged to `world` (projection on the corner diagonal). */
export function radiusFromPointer(rr: SelectedRoundedRect, corner: number, world: Point): number {
  const inv = invert(rr.object.transform ?? IDENTITY_AFFINE) ?? IDENTITY_AFFINE;
  const l = applyAffine(inv, world);
  const { x0, y0, x1, y1 } = rr.rect;
  const dx = corner === 0 || corner === 3 ? l.x - x0 : x1 - l.x;
  const dy = corner === 0 || corner === 1 ? l.y - y0 : y1 - l.y;
  return Math.max(0, Math.min(maxRadius(rr.rect), (dx + dy) / 2));
}

/** The object with new radii (all corners, or only `corner` when given). */
export function withRadius(rr: SelectedRoundedRect, r: number, corner: number | null): KObject {
  const radii = rr.rect.radii.map((v, i) => (corner === null || i === corner ? r : v)) as Radii;
  return { ...rr.object, shape: { type: 'path', path: roundedRectPath({ ...rr.rect, radii }) } };
}
