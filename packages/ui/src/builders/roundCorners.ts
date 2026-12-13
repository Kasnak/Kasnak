// Round corners: the sharp corners of a path (a corner point between two straight sides) and
// their rounding — round (a circular arc tangent to both sides), inverted (an arc centred on the
// corner, cut into the shape) or chamfer (a straight cut). All three cut the sides at the same
// points: `r / tan(θ/2)` from the corner (θ = the angle between the sides), so switching the style
// keeps the size. A corner only goes as far as its sides allow: the whole side, or half of it when
// the corner at its other end is rounded too.
//
// The path model has no radius per corner (PathNode: point, handles, kind), so rounding is a
// one-shot geometry edit: the corner becomes two points joined by the arc / cut.
// shortcut: only corners between straight sides; corners next to curves are left alone, upgrade
// by splitting the curve at the tangent distance if users ask for it.

import type { Path, PathNode, Point } from '@kasnak/engine-api';

export type CornerStyle = 'round' | 'inverted' | 'chamfer';

export interface Corner {
  sp: number;
  i: number;
  p: Point;
  /** Unit vectors from the corner along its incoming (to the previous point) and outgoing side. */
  u: Point;
  v: Point;
  /** Half the angle between the sides (radians, 0 < half < π/2). */
  half: number;
  prevLen: number;
  nextLen: number;
}

const EPS = 1e-6;
const sub = (a: Point, b: Point): Point => ({ x: a.x - b.x, y: a.y - b.y });
const add = (a: Point, b: Point): Point => ({ x: a.x + b.x, y: a.y + b.y });
const mul = (a: Point, k: number): Point => ({ x: a.x * k, y: a.y * k });
const len = (a: Point) => Math.hypot(a.x, a.y);
const unit = (a: Point): Point => mul(a, 1 / (len(a) || 1));

export const cornerKey = (sp: number, i: number) => `${sp}.${i}`;

/** Corner points between two straight sides that turn by more than `minDeg`. */
export function sharpCorners(path: Path, minDeg = 1): Corner[] {
  const out: Corner[] = [];
  path.subpaths.forEach((sp, s) => {
    const n = sp.nodes.length;
    if (n < 3) return;
    for (let i = 0; i < n; i++) {
      if (!sp.closed && (i === 0 || i === n - 1)) continue;
      const node = sp.nodes[i];
      const prev = sp.nodes[(i - 1 + n) % n];
      const next = sp.nodes[(i + 1) % n];
      if (node.kind !== 'corner' || node.h_in || node.h_out || prev.h_out || next.h_in) continue;
      const a = sub(prev.p, node.p);
      const b = sub(next.p, node.p);
      const prevLen = len(a);
      const nextLen = len(b);
      if (prevLen < EPS || nextLen < EPS) continue;
      const u = unit(a);
      const v = unit(b);
      const theta = Math.acos(Math.max(-1, Math.min(1, u.x * v.x + u.y * v.y)));
      if (theta > Math.PI - (minDeg * Math.PI) / 180 || theta < 1e-3) continue;
      out.push({ sp: s, i, p: node.p, u, v, half: theta / 2, prevLen, nextLen });
    }
  });
  return out;
}

/** Largest tangent distance of a corner: each side whole, or half when its other end is rounded too. */
export function maxTangent(c: Corner, prevShared: boolean, nextShared: boolean): number {
  return Math.min(c.prevLen * (prevShared ? 0.5 : 1), c.nextLen * (nextShared ? 0.5 : 1));
}

/** Radius ↔ tangent distance (the same cut points for every style). */
export const tangentOf = (c: Corner, r: number) => r / Math.tan(c.half);
export const radiusOf = (c: Corner, t: number) => t * Math.tan(c.half);

/** The two or three nodes replacing corner `c` with tangent distance `t`. */
function cornerNodes(c: Corner, t: number, style: CornerStyle): PathNode[] {
  const p1 = add(c.p, mul(c.u, t));
  const p2 = add(c.p, mul(c.v, t));
  if (style === 'chamfer') return [{ p: p1, kind: 'corner' }, { p: p2, kind: 'corner' }];
  if (style === 'round') {
    // arc of radius r turning by π − θ; handle length r · 4/3 · tan(turn / 4)
    const r = radiusOf(c, t);
    const h = r * (4 / 3) * Math.tan((Math.PI - 2 * c.half) / 4);
    return [
      { p: p1, kind: 'smooth', h_out: add(p1, mul(c.u, -h)) },
      { p: p2, kind: 'smooth', h_in: add(p2, mul(c.v, -h)) },
    ];
  }
  // inverted: arc of radius t centred on the corner, sweeping the angle θ between the sides
  const h = t * (4 / 3) * Math.tan(c.half / 2);
  const dot = c.u.x * c.v.x + c.u.y * c.v.y;
  const w1 = unit(sub(c.v, mul(c.u, dot)));
  const w2 = unit(sub(c.u, mul(c.v, dot)));
  return [
    { p: p1, kind: 'corner', h_out: add(p1, mul(w1, h)) },
    { p: p2, kind: 'corner', h_in: add(p2, mul(w2, h)) },
  ];
}

/** Merge consecutive nodes at the same place (a corner rounded to the full side meets its neighbour). */
function mergeTouching(nodes: PathNode[], closed: boolean): PathNode[] {
  const same = (a: PathNode, b: PathNode) => Math.abs(a.p.x - b.p.x) < 1e-7 && Math.abs(a.p.y - b.p.y) < 1e-7;
  const join = (a: PathNode, b: PathNode): PathNode => {
    const n: PathNode = { p: a.p, kind: a.kind !== 'corner' && b.kind !== 'corner' ? 'smooth' : 'corner' };
    if (a.h_in) n.h_in = a.h_in;
    if (b.h_out) n.h_out = b.h_out;
    return n;
  };
  const out: PathNode[] = [];
  for (const n of nodes) {
    if (out.length && same(out[out.length - 1], n)) out[out.length - 1] = join(out[out.length - 1], n);
    else out.push(n);
  }
  if (closed && out.length > 1 && same(out[out.length - 1], out[0])) out[0] = join(out.pop()!, out[0]);
  return out;
}

/**
 * Round the sharp corners of `path` (all, or those `only` accepts) with radius `r` (mm, same units
 * as the path) in `style`. Each corner is limited by its sides. Corners not rounded stay as they are.
 */
export function roundCorners(path: Path, r: number, style: CornerStyle, only?: (sp: number, i: number) => boolean): Path {
  const corners = sharpCorners(path).filter((c) => !only || only(c.sp, c.i));
  if (r <= EPS || !corners.length) return path;
  const picked = new Map(corners.map((c) => [cornerKey(c.sp, c.i), c]));
  return {
    subpaths: path.subpaths.map((sp, s) => {
      const n = sp.nodes.length;
      const nodes: PathNode[] = [];
      sp.nodes.forEach((node, i) => {
        const c = picked.get(cornerKey(s, i));
        if (!c) {
          nodes.push(structuredClone(node));
          return;
        }
        const prevShared = picked.has(cornerKey(s, (i - 1 + n) % n));
        const nextShared = picked.has(cornerKey(s, (i + 1) % n));
        const t = Math.min(tangentOf(c, r), maxTangent(c, prevShared, nextShared));
        if (t <= EPS) nodes.push(structuredClone(node));
        else nodes.push(...cornerNodes(c, t, style));
      });
      return { closed: sp.closed, nodes: mergeTouching(nodes, sp.closed) };
    }),
  };
}

/** Largest radius any of the corners reaches (for slider ranges). */
export function largestRadius(path: Path): number {
  const corners = sharpCorners(path);
  const keys = new Set(corners.map((c) => cornerKey(c.sp, c.i)));
  return corners.reduce((m, c) => {
    const n = path.subpaths[c.sp].nodes.length;
    const t = maxTangent(c, keys.has(cornerKey(c.sp, (c.i - 1 + n) % n)), keys.has(cornerKey(c.sp, (c.i + 1) % n)));
    return Math.max(m, radiusOf(c, t));
  }, 0);
}
