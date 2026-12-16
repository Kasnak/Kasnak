// How a line rounds through clicked points: the curve points (right click) of every point tool, the
// pen and Reshape.
//
//  - At a curve point the line runs along the circle through it and its two neighbours, so three points
//    make a true arc and curve points around a circle give that circle, however unevenly they were clicked.
//  - From a corner to a curve point it is that arc too: the line leaves the corner already turning.
//  - Corner to corner is straight.
//  - Handle lengths are Hobby's (J. D. Hobby, "Smooth, easy to compute interpolating splines", 1986): exact
//    for arcs, and no flat or pointed spots where two different bends meet.
//
// A segment depends only on its two ends and their directions.

import type { PathNode, Point } from '@kasnak/engine-api';

export interface RoundPoint {
  p: Point;
  curve: boolean;
  /** Direction already settled (unit vector), instead of the circle through the neighbours. */
  tangent?: Point;
  /** Handles pulled by hand (absolute): kept as they are. */
  h_in?: Point;
  h_out?: Point;
}

const EPS = 1e-9;
/** Below this bend (radians, about 0.3°) a side that has a corner stays a plain straight line. */
const STRAIGHT = 0.005;
/** Longest handle, as a fraction of its segment (more than half a turn in one segment). */
const MAX_HANDLE = 1.4;
/** Two handles make an arc when their bends differ by less than this (radians, about 1°). */
const ARC_TOL = 0.02;

const minus = (a: Point, b: Point): Point => ({ x: a.x - b.x, y: a.y - b.y });
const along = (p: Point, t: Point, k: number): Point => ({ x: p.x + t.x * k, y: p.y + t.y * k });
function unit(v: Point): Point | null {
  const l = Math.hypot(v.x, v.y);
  return l < EPS ? null : { x: v.x / l, y: v.y / l };
}
/** Signed angle from `a` to `b`. */
const turn = (a: Point, b: Point) => Math.atan2(a.x * b.y - a.y * b.x, a.x * b.x + a.y * b.y);

/**
 * Direction of the line at `p`: that of the circle through its neighbours. When one neighbour is more than
 * twice as far as the other, the circle would swing out on the long side, so the direction leans more and
 * more along that side, and the short one takes the bend. With one neighbour: straight to or from it.
 */
export function arcTangent(prev: Point | null, p: Point, next: Point | null): Point | null {
  const a = prev && minus(p, prev);
  const b = next && minus(next, p);
  const la = a ? Math.hypot(a.x, a.y) : 0;
  const lb = b ? Math.hypot(b.x, b.y) : 0;
  if (!a || la < EPS) return b && unit(b);
  if (!b || lb < EPS) return unit(a);
  const ratio = Math.min(la, lb) / Math.max(la, lb);
  const e = 2 * Math.min(1, Math.max(0, (ratio - 0.1) / 0.4)); // 2 = circle, 0 = previous to next point
  const ka = Math.pow(la, -e);
  const kb = Math.pow(lb, -e);
  // straight back: no circle; turn across
  return unit({ x: a.x * ka + b.x * kb, y: a.y * ka + b.y * kb }) ?? unit({ x: -a.y, y: a.x });
}

/**
 * How much of the arc a curve point keeps: all of it up to a turn of 140° (more than three points on a whole
 * circle need), less when the line nearly doubles back. The circle through a narrow tip would be a balloon.
 */
function arcShare(prev: Point | null, p: Point, next: Point | null): number {
  if (!prev || !next) return 1;
  const deg = (Math.abs(turn(minus(p, prev), minus(next, p))) * 180) / Math.PI;
  return 1 - 0.75 * Math.min(1, Math.max(0, (deg - 140) / 35));
}

/** Hobby's handle length (fraction of the segment) for a line bending by `theta` here and `phi` at the other end. */
function handleLength(theta: number, phi: number): number {
  const [st, ct, sp, cp] = [Math.sin(theta), Math.cos(theta), Math.sin(phi), Math.cos(phi)];
  const r5 = Math.sqrt(5);
  const d = 3 * (1 + ((r5 - 1) / 2) * ct + ((3 - r5) / 2) * cp);
  if (d < 0.1) return MAX_HANDLE;
  return Math.min(MAX_HANDLE, Math.max(0.1, (2 + Math.SQRT2 * (st - sp / 16) * (sp - st / 16) * (ct - cp)) / d));
}

/**
 * Bézier nodes through `points`. `roundness` scales the automatic handles (1 = true arcs). `next` is the pending
 * point after the last one of an open line.
 */
export function roundNodes(points: RoundPoint[], o: { closed: boolean; roundness: number; next?: Point | null }): PathNode[] {
  const n = points.length;
  const wrap = o.closed && n > 2;
  const nb = (i: number): Point | null => (i < 0 ? (wrap ? points[n - 1].p : null) : i >= n ? (wrap ? points[0].p : (o.next ?? null)) : points[i].p);
  const explicit = (q: RoundPoint) => !!(q.h_in || q.h_out);
  const dirs = points.map((q, i) => (q.curve && !explicit(q) ? (q.tangent ?? arcTangent(nb(i - 1), q.p, nb(i + 1))) : null));
  const share = points.map((q, i) => (dirs[i] ? arcShare(nb(i - 1), q.p, nb(i + 1)) : 1));
  // A curve point at an open end has one neighbour: it ends the arc that its neighbour starts.
  const openEnd = (i: number, j: number) => {
    const t = dirs[j];
    const u = unit(minus(points[j].p, points[i].p));
    if (dirs[i] && t && u) dirs[i] = mirror(t, u);
  };
  if (!wrap && n > 1 && (n > 2 || o.next)) {
    openEnd(0, 1);
    if (n > 2 && !o.next) openEnd(n - 1, n - 2);
  }

  const nodes: PathNode[] = points.map((q, i) => ({ p: { ...q.p }, kind: dirs[i] ? 'smooth' : 'corner', ...(q.h_in && { h_in: { ...q.h_in } }), ...(q.h_out && { h_out: { ...q.h_out } }) }));
  const last = wrap ? n : n - 1;
  for (let i = 0; i < last; i++) segment(points, dirs, nodes, i, (i + 1) % n, o.roundness * Math.min(share[i], share[(i + 1) % n]));
  // the open end towards the pending point
  if (!wrap && o.next && n) {
    const t = dirs[n - 1];
    const v = minus(o.next, points[n - 1].p);
    const u = unit(v);
    if (t && u && !nodes[n - 1].h_out) {
      const a = turn(u, t);
      nodes[n - 1].h_out = along(points[n - 1].p, t, handleLength(a, a) * Math.hypot(v.x, v.y) * o.roundness * share[n - 1]);
    }
  }
  return nodes;
}

/** `t` mirrored in the direction `u`: the other end of the arc over a chord along `u`. */
const mirror = (t: Point, u: Point): Point => {
  const d = 2 * (t.x * u.x + t.y * u.y);
  return { x: d * u.x - t.x, y: d * u.y - t.y };
};

function segment(points: RoundPoint[], dirs: (Point | null)[], nodes: PathNode[], i: number, j: number, roundness: number): void {
  const [a, b] = [points[i], points[j]];
  const v = minus(b.p, a.p);
  const chord = Math.hypot(v.x, v.y);
  const u = unit(v);
  if (!u) return;
  let out = a.h_out ? unit(minus(a.h_out, a.p)) : dirs[i];
  let into = b.h_in ? unit(minus(b.p, b.h_in)) : dirs[j];
  // A corner takes the arc of an automatic other end (not of a handle pulled by hand).
  if (!out && into && !b.h_in) out = mirror(into, u);
  else if (!into && out && !a.h_out) into = mirror(out, u);
  const theta = out ? turn(u, out) : 0;
  const phi = into ? turn(into, u) : 0;
  const corner = (dir: Point | null, bend: number) => !dir && Math.abs(bend) < STRAIGHT;
  if (out && !a.h_out && !corner(dirs[i], theta)) nodes[i].h_out = along(a.p, out, handleLength(theta, phi) * chord * roundness);
  if (into && !b.h_in && !corner(dirs[j], phi)) nodes[j].h_in = along(b.p, into, -handleLength(phi, theta) * chord * roundness);
}

/** Is a → b one automatic arc (both ends bend alike)? Then the handle of a corner there is automatic too. */
function isArc(a: PathNode, b: PathNode): boolean {
  const u = unit(minus(b.p, a.p));
  const out = a.h_out && unit(minus(a.h_out, a.p));
  const into = b.h_in && unit(minus(b.p, b.h_in));
  return !!(u && out && into) && Math.abs(turn(u, out) - turn(into, u)) < ARC_TOL;
}

/** The neighbours of node `i`: [index, before]. */
function around(n: number, i: number, closed: boolean): [number, boolean][] {
  const wrap = closed && n > 2;
  const out: [number, boolean][] = [];
  if (i > 0 || wrap) out.push([(i + n - 1) % n, true]);
  if (i < n - 1 || wrap) out.push([(i + 1) % n, false]);
  return out;
}

/** Make the nodes `which` automatic curve points (in place); corners beside them take the arc. */
export function curveNodes(nodes: PathNode[], which: number[], closed: boolean, roundness: number): void {
  const n = nodes.length;
  const auto = new Set(which.filter((i) => nodes[i]));
  // Handles of corners that only continue an arc are worked out again.
  const free = new Set<string>();
  for (const i of auto)
    for (const [j, before] of around(n, i, closed)) {
      if (auto.has(j) || nodes[j].kind !== 'corner') continue;
      const key = before ? 'h_out' : 'h_in';
      if (!nodes[j][key] || isArc(before ? nodes[j] : nodes[i], before ? nodes[i] : nodes[j])) free.add(`${j}:${key}`);
    }
  const kept = (i: number, key: 'h_in' | 'h_out') => (free.has(`${i}:${key}`) ? undefined : nodes[i][key]);
  const points = nodes.map((q, i): RoundPoint => (auto.has(i) ? { p: q.p, curve: true } : { p: q.p, curve: false, h_in: kept(i, 'h_in'), h_out: kept(i, 'h_out') }));
  const fresh = roundNodes(points, { closed, roundness });
  for (const i of auto) {
    nodes[i] = fresh[i].kind === 'smooth' ? fresh[i] : { ...fresh[i], kind: 'smooth' };
    for (const [j, before] of around(n, i, closed)) {
      const key = before ? 'h_out' : 'h_in';
      if (!free.has(`${j}:${key}`)) continue;
      if (fresh[j][key]) nodes[j][key] = fresh[j][key];
      else delete nodes[j][key];
    }
  }
}

/** Make node `i` a corner (no handles); a side that was an arc to another corner becomes straight. */
export function sharpenNode(nodes: PathNode[], i: number, closed: boolean): void {
  for (const [j, before] of around(nodes.length, i, closed)) {
    if (nodes[j].kind === 'corner' && isArc(before ? nodes[j] : nodes[i], before ? nodes[i] : nodes[j])) delete nodes[j][before ? 'h_out' : 'h_in'];
  }
  nodes[i].kind = 'corner';
  delete nodes[i].h_in;
  delete nodes[i].h_out;
}
