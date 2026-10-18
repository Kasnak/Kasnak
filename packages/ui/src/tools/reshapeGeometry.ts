// Pure geometry of the Reshape tool: insert a node keeping the curve, bend a segment through the
// pointer, automatic curve handles (the tracing tension), nearest points on paths.

import type { Path, PathNode, Point } from '@kasnak/engine-api';
import { cubicAt, segmentCubic, splitCubic, type Cubic } from '../lib/bezier';
import { autoTangent } from './spline';

const EPS = 1e-9;
const sub = (a: Point, b: Point): Point => ({ x: a.x - b.x, y: a.y - b.y });
const add = (a: Point, b: Point): Point => ({ x: a.x + b.x, y: a.y + b.y });
const mul = (a: Point, k: number): Point => ({ x: a.x * k, y: a.y * k });
const len = (a: Point) => Math.hypot(a.x, a.y);
const dist = (a: Point, b: Point) => Math.hypot(a.x - b.x, a.y - b.y);

/**
 * Insert a node at parameter `t` of segment i → i+1 of `nodes` (in place). The split keeps the
 * curve exactly (de Casteljau); a straight segment gets a corner, or with `curve` a smooth node
 * whose handles lie along the line (it bends when moved). Returns the new node's index.
 */
export function insertNode(nodes: PathNode[], i: number, t: number, curve = false): number {
  const a = nodes[i];
  const j = (i + 1) % nodes.length;
  const b = nodes[j];
  const c = segmentCubic(a, b);
  const straight = !a.h_out && !b.h_in;
  const [l, r] = splitCubic(c, t);
  const mid: PathNode = { p: l[3], kind: straight && !curve ? 'corner' : 'smooth' };
  if (!straight) {
    a.h_out = l[1];
    mid.h_in = l[2];
    mid.h_out = r[1];
    b.h_in = r[2];
  } else if (curve) {
    // handles along the line, a third of each side
    mid.h_in = add(mid.p, mul(sub(a.p, mid.p), 1 / 3));
    mid.h_out = add(mid.p, mul(sub(b.p, mid.p), 1 / 3));
  }
  nodes.splice(i + 1, 0, mid);
  return i + 1;
}

/** Keep a smooth / symmetric node's other handle opposite `changed` (length kept, or equal when symmetric). */
export function mirrorHandle(n: PathNode, changed: 'h_in' | 'h_out'): void {
  if (n.kind === 'corner') return;
  const other = changed === 'h_in' ? 'h_out' : 'h_in';
  const h = n[changed];
  const o = n[other];
  if (!h || !o) return;
  const v = sub(n.p, h);
  const vl = len(v);
  if (vl < EPS) return;
  const ol = n.kind === 'symmetric' ? vl : dist(n.p, o);
  n[other] = add(n.p, mul(v, ol / vl));
}

/**
 * Bend segment a → b so the point at parameter `t` moves by `delta`, by moving the two inner
 * control points (weighting towards the nearer end). `orig` is the segment before the drag.
 * Smooth / symmetric end nodes keep their other handle opposite.
 */
export function bendSegment(a: PathNode, b: PathNode, orig: Cubic, t: number, delta: Point): void {
  const tt = Math.min(1 - 1e-3, Math.max(1e-3, t));
  let w: number;
  if (tt <= 1 / 6) w = 0;
  else if (tt <= 0.5) w = Math.pow((6 * tt - 1) / 2, 3) / 2;
  else if (tt <= 5 / 6) w = (1 - Math.pow((6 * (1 - tt) - 1) / 2, 3)) / 2 + 0.5;
  else w = 1;
  const k0 = (1 - w) / (3 * tt * (1 - tt) * (1 - tt));
  const k1 = w / (3 * tt * tt * (1 - tt));
  a.h_out = add(orig[1], mul(delta, k0));
  b.h_in = add(orig[2], mul(delta, k1));
  mirrorHandle(a, 'h_out');
  mirrorHandle(b, 'h_in');
}

/** Make node i a curve point with automatic handles (tangent from its neighbours, tension × segment). */
export function autoCurveNode(nodes: PathNode[], i: number, closed: boolean, tension: number): void {
  const n = nodes.length;
  const node = nodes[i];
  const prev = i > 0 ? nodes[i - 1].p : closed && n > 2 ? nodes[n - 1].p : null;
  const next = i < n - 1 ? nodes[i + 1].p : closed && n > 2 ? nodes[0].p : null;
  const t = autoTangent(prev, node.p, next);
  node.kind = 'smooth';
  delete node.h_in;
  delete node.h_out;
  if (!t) return;
  if (prev) node.h_in = sub(node.p, mul(t, dist(prev, node.p) * tension));
  if (next) node.h_out = add(node.p, mul(t, dist(node.p, next) * tension));
}

/** Make node i a corner (no handles). */
export function cornerNode(node: PathNode): void {
  node.kind = 'corner';
  delete node.h_in;
  delete node.h_out;
}

export interface SegmentHit {
  sp: number;
  i: number;
  t: number;
  p: Point;
  d: number;
}

/** Nearest point on the path's segments to `q` (all subpaths), refined; null when farther than `maxD`. */
export function nearestOnPath(path: Path, q: Point, maxD = Infinity, only?: (sp: number) => boolean): SegmentHit | null {
  let best: SegmentHit | null = null;
  path.subpaths.forEach((sp, spi) => {
    if (only && !only(spi)) return;
    const n = sp.nodes.length;
    const segs = sp.closed ? n : n - 1;
    for (let i = 0; i < segs; i++) {
      const c = segmentCubic(sp.nodes[i], sp.nodes[(i + 1) % n]);
      const steps = 24;
      let bt = 0;
      let bd = Infinity;
      for (let k = 0; k <= steps; k++) {
        const d = dist(cubicAt(c, k / steps), q);
        if (d < bd) {
          bd = d;
          bt = k / steps;
        }
      }
      // refine around the best sample
      let lo = Math.max(0, bt - 1 / steps);
      let hi = Math.min(1, bt + 1 / steps);
      for (let it = 0; it < 40; it++) {
        const m1 = lo + (hi - lo) / 3;
        const m2 = hi - (hi - lo) / 3;
        if (dist(cubicAt(c, m1), q) < dist(cubicAt(c, m2), q)) hi = m2;
        else lo = m1;
      }
      const t = (lo + hi) / 2;
      const p = cubicAt(c, t);
      const d = dist(p, q);
      if (d <= maxD && (!best || d < best.d)) best = { sp: spi, i, t, p, d };
    }
  });
  return best;
}

/** Nearest point on segment a–b to q and its parameter. */
export function nearestOnLine(a: Point, b: Point, q: Point): { p: Point; t: number; d: number } {
  const ab = sub(b, a);
  const l2 = ab.x * ab.x + ab.y * ab.y;
  const t = l2 < EPS ? 0 : Math.min(1, Math.max(0, ((q.x - a.x) * ab.x + (q.y - a.y) * ab.y) / l2));
  const p = add(a, mul(ab, t));
  return { p, t, d: dist(p, q) };
}
