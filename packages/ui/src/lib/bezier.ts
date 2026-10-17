// Bezier path helpers: flattening, transforming and measuring `Path` values.
// Nodes store absolute handle positions (types.ts): the segment from node i to node i+1 is the
// cubic (p_i, h_out_i ?? p_i, h_in_{i+1} ?? p_{i+1}, p_{i+1}).

import type { Affine, Path, PathNode, Point, Polyline, SubPath } from '@kasnak/engine-api';
import { applyAffine, dist } from './geometry';

export type Cubic = [Point, Point, Point, Point];

export function segmentCubic(a: PathNode, b: PathNode): Cubic {
  return [a.p, a.h_out ?? a.p, b.h_in ?? b.p, b.p];
}

export function isStraight(c: Cubic, eps = 1e-9): boolean {
  return dist(c[0], c[1]) < eps && dist(c[2], c[3]) < eps;
}

export function cubicAt(c: Cubic, t: number): Point {
  const mt = 1 - t;
  const a = mt * mt * mt;
  const b = 3 * mt * mt * t;
  const cc = 3 * mt * t * t;
  const d = t * t * t;
  return {
    x: a * c[0].x + b * c[1].x + cc * c[2].x + d * c[3].x,
    y: a * c[0].y + b * c[1].y + cc * c[2].y + d * c[3].y,
  };
}

/** Split a cubic at t (de Casteljau). */
export function splitCubic(c: Cubic, t: number): [Cubic, Cubic] {
  const l = (p: Point, q: Point): Point => ({ x: p.x + (q.x - p.x) * t, y: p.y + (q.y - p.y) * t });
  const p01 = l(c[0], c[1]);
  const p12 = l(c[1], c[2]);
  const p23 = l(c[2], c[3]);
  const p012 = l(p01, p12);
  const p123 = l(p12, p23);
  const m = l(p012, p123);
  return [
    [c[0], p01, p012, m],
    [m, p123, p23, c[3]],
  ];
}

/** Max distance of the control points from the chord: a cheap flatness bound. */
function flatness(c: Cubic): number {
  const [p0, p1, p2, p3] = c;
  const dx = p3.x - p0.x;
  const dy = p3.y - p0.y;
  const len = Math.hypot(dx, dy);
  if (len < 1e-12) return Math.max(dist(p0, p1), dist(p0, p2));
  const d1 = Math.abs((p1.x - p0.x) * dy - (p1.y - p0.y) * dx) / len;
  const d2 = Math.abs((p2.x - p0.x) * dy - (p2.y - p0.y) * dx) / len;
  return Math.max(d1, d2);
}

/** Append the flattened cubic (excluding its first point) to `out`. */
export function flattenCubic(c: Cubic, tolerance: number, out: Point[], depth = 0): void {
  if (isStraight(c) || depth > 16 || flatness(c) <= tolerance) {
    out.push(c[3]);
    return;
  }
  const [a, b] = splitCubic(c, 0.5);
  flattenCubic(a, tolerance, out, depth + 1);
  flattenCubic(b, tolerance, out, depth + 1);
}

export function flattenSubPath(sp: SubPath, tolerance = 0.05): Polyline {
  const nodes = sp.nodes;
  if (nodes.length === 0) return { points: [], closed: sp.closed };
  const pts: Point[] = [nodes[0].p];
  for (let i = 1; i < nodes.length; i++) flattenCubic(segmentCubic(nodes[i - 1], nodes[i]), tolerance, pts);
  if (sp.closed && nodes.length > 1) {
    flattenCubic(segmentCubic(nodes[nodes.length - 1], nodes[0]), tolerance, pts);
    // The closing segment ends at the first point; drop the duplicate.
    if (pts.length > 1 && dist(pts[pts.length - 1], pts[0]) < 1e-9) pts.pop();
  }
  return { points: pts, closed: sp.closed };
}

export function flattenPath(path: Path, tolerance = 0.05): Polyline[] {
  return path.subpaths.map((sp) => flattenSubPath(sp, tolerance)).filter((l) => l.points.length > 0);
}

function mapNode(n: PathNode, f: (p: Point) => Point): PathNode {
  const out: PathNode = { p: f(n.p), kind: n.kind };
  if (n.h_in) out.h_in = f(n.h_in);
  if (n.h_out) out.h_out = f(n.h_out);
  return out;
}

export function mapPath(path: Path, f: (p: Point) => Point): Path {
  return { subpaths: path.subpaths.map((sp) => ({ closed: sp.closed, nodes: sp.nodes.map((n) => mapNode(n, f)) })) };
}

export function transformPath(path: Path, m: Affine): Path {
  return mapPath(path, (p) => applyAffine(m, p));
}

export function transformPolyline(line: Polyline, m: Affine): Polyline {
  return { closed: line.closed, points: line.points.map((p) => applyAffine(m, p)) };
}

export function isClosedPath(path: Path): boolean {
  return path.subpaths.length > 0 && path.subpaths.every((sp) => sp.closed);
}

/** A path made of straight segments through `points`. */
export function polylinePath(points: Point[], closed: boolean): Path {
  return { subpaths: [{ closed, nodes: points.map((p) => ({ p: { ...p }, kind: 'corner' as const })) }] };
}

/** SVG path data for polylines (world coordinates). */
export function polylinesToSvg(lines: Polyline[]): string {
  let d = '';
  for (const l of lines) {
    if (l.points.length === 0) continue;
    d += `M${l.points[0].x.toFixed(3)} ${l.points[0].y.toFixed(3)}`;
    for (let i = 1; i < l.points.length; i++) d += `L${l.points[i].x.toFixed(3)} ${l.points[i].y.toFixed(3)}`;
    if (l.closed) d += 'Z';
  }
  return d;
}

/** SVG path data for a Path (keeps curves). */
export function pathToSvg(path: Path): string {
  let d = '';
  const f = (p: Point) => `${p.x.toFixed(3)} ${p.y.toFixed(3)}`;
  for (const sp of path.subpaths) {
    const n = sp.nodes;
    if (n.length === 0) continue;
    d += `M${f(n[0].p)}`;
    const seg = (a: PathNode, b: PathNode) => {
      const c = segmentCubic(a, b);
      d += isStraight(c) ? `L${f(b.p)}` : `C${f(c[1])} ${f(c[2])} ${f(c[3])}`;
    };
    for (let i = 1; i < n.length; i++) seg(n[i - 1], n[i]);
    if (sp.closed && n.length > 1) {
      seg(n[n.length - 1], n[0]);
      d += 'Z';
    }
  }
  return d;
}
