// Engine paths (`Path` of @kasnak/engine-api: sub-paths of nodes with absolute cubic handles) built
// from points, plus flattening, bounds and SVG path data for previews.

import type { Affine, Path, PathNode, Point, Polyline, SubPath } from '@kasnak/engine-api';
import { add, boxOf, mul, polar, rp, sub, type Box } from './vec';

const KAPPA = 0.5522847498307936;

/**
 * Smooth path through `points` (Catmull-Rom → cubic Bézier, handles = tangent / 6 · tension).
 * Open paths have no handle before the first and after the last node.
 */
export function smoothPath(points: Point[], closed: boolean, tension = 1): Path {
  return { subpaths: [smoothSubPath(points, closed, tension)] };
}

export function smoothSubPath(points: Point[], closed: boolean, tension = 1): SubPath {
  const n = points.length;
  const nodes: PathNode[] = points.map((p, i) => {
    const prev = closed ? points[(i - 1 + n) % n] : points[Math.max(0, i - 1)];
    const next = closed ? points[(i + 1) % n] : points[Math.min(n - 1, i + 1)];
    const t = mul(sub(next, prev), tension / 6);
    const node: PathNode = { p: rp(p), kind: 'smooth' };
    if (closed || i > 0) node.h_in = rp(sub(p, t));
    if (closed || i < n - 1) node.h_out = rp(add(p, t));
    return node;
  });
  return { nodes, closed };
}

/** Straight segments between `points` (corner nodes). */
export function polyPath(points: Point[], closed: boolean): Path {
  return { subpaths: [polySubPath(points, closed)] };
}

export function polySubPath(points: Point[], closed: boolean): SubPath {
  return { nodes: points.map((p) => ({ p: rp(p), kind: 'corner' as const })), closed };
}

/** Ellipse as four cubic arcs, starting at the top, clockwise on screen (Y down). */
export function ellipseSubPath(c: Point, rx: number, ry: number): SubPath {
  const kx = rx * KAPPA;
  const ky = ry * KAPPA;
  const top = { x: c.x, y: c.y - ry };
  const right = { x: c.x + rx, y: c.y };
  const bottom = { x: c.x, y: c.y + ry };
  const left = { x: c.x - rx, y: c.y };
  const node = (p: Point, hin: Point, hout: Point): PathNode => ({ p: rp(p), h_in: rp(hin), h_out: rp(hout), kind: 'symmetric' });
  return {
    closed: true,
    nodes: [
      node(top, { x: top.x - kx, y: top.y }, { x: top.x + kx, y: top.y }),
      node(right, { x: right.x, y: right.y - ky }, { x: right.x, y: right.y + ky }),
      node(bottom, { x: bottom.x + kx, y: bottom.y }, { x: bottom.x - kx, y: bottom.y }),
      node(left, { x: left.x, y: left.y + ky }, { x: left.x, y: left.y - ky }),
    ],
  };
}

export const ellipsePath = (c: Point, rx: number, ry: number): Path => ({ subpaths: [ellipseSubPath(c, rx, ry)] });
export const circlePath = (c: Point, r: number): Path => ellipsePath(c, r, r);

/** Points along a circular arc from `a0` to `a1` degrees (clockwise on screen when a1 > a0). */
export function arcPoints(c: Point, r: number, a0: number, a1: number, n: number): Point[] {
  const out: Point[] = [];
  for (let i = 0; i <= n; i++) out.push(polar(c, r, a0 + ((a1 - a0) * i) / n));
  return out;
}

// ----- flattening, bounds, transforms ---------------------------------------------------------------

function cubicAt(a: Point, b: Point, c: Point, d: Point, t: number): Point {
  const s = 1 - t;
  const k0 = s * s * s;
  const k1 = 3 * s * s * t;
  const k2 = 3 * s * t * t;
  const k3 = t * t * t;
  return { x: k0 * a.x + k1 * b.x + k2 * c.x + k3 * d.x, y: k0 * a.y + k1 * b.y + k2 * c.y + k3 * d.y };
}

/** A sub-path as a polyline (`steps` points per curved segment). */
export function flattenSubPath(sp: SubPath, steps = 12): Polyline {
  const pts: Point[] = [];
  const n = sp.nodes.length;
  if (!n) return { points: [], closed: sp.closed };
  pts.push(sp.nodes[0].p);
  const segs = sp.closed ? n : n - 1;
  for (let i = 0; i < segs; i++) {
    const a = sp.nodes[i];
    const b = sp.nodes[(i + 1) % n];
    if (!a.h_out && !b.h_in) {
      pts.push(b.p);
      continue;
    }
    const c1 = a.h_out ?? a.p;
    const c2 = b.h_in ?? b.p;
    for (let k = 1; k <= steps; k++) pts.push(cubicAt(a.p, c1, c2, b.p, k / steps));
  }
  if (sp.closed && pts.length > 1) pts.pop();
  return { points: pts, closed: sp.closed };
}

export function flattenPath(path: Path, steps = 12): Polyline[] {
  return path.subpaths.map((sp) => flattenSubPath(sp, steps));
}

export function pathBox(path: Path): Box | null {
  return boxOf(flattenPath(path).flatMap((l) => l.points));
}

export function applyAffine(m: Affine, p: Point): Point {
  return { x: m[0] * p.x + m[2] * p.y + m[4], y: m[1] * p.x + m[3] * p.y + m[5] };
}

/** Every point of a path (nodes and handles) mapped by `f`. */
export function mapPath(path: Path, f: (p: Point) => Point): Path {
  return {
    subpaths: path.subpaths.map((sp) => ({
      closed: sp.closed,
      nodes: sp.nodes.map((n) => {
        const out: PathNode = { p: rp(f(n.p)), kind: n.kind };
        if (n.h_in) out.h_in = rp(f(n.h_in));
        if (n.h_out) out.h_out = rp(f(n.h_out));
        return out;
      }),
    })),
  };
}

/** The same path in the opposite direction (handles swapped). */
export function reversePath(path: Path): Path {
  return {
    subpaths: path.subpaths.map((sp) => ({
      closed: sp.closed,
      nodes: sp.nodes
        .slice()
        .reverse()
        .map((n) => {
          const out: PathNode = { p: n.p, kind: n.kind };
          if (n.h_out) out.h_in = n.h_out;
          if (n.h_in) out.h_out = n.h_in;
          return out;
        }),
    })),
  };
}

const f2 = (v: number): string => {
  const s = (Math.round(v * 100) / 100).toString();
  return s === '-0' ? '0' : s;
};

/** SVG path data (M / L / C / Z). */
export function pathD(path: Path): string {
  let d = '';
  for (const sp of path.subpaths) {
    const n = sp.nodes.length;
    if (!n) continue;
    d += `M${f2(sp.nodes[0].p.x)} ${f2(sp.nodes[0].p.y)}`;
    const segs = sp.closed ? n : n - 1;
    for (let i = 0; i < segs; i++) {
      const a = sp.nodes[i];
      const b = sp.nodes[(i + 1) % n];
      if (!a.h_out && !b.h_in) d += `L${f2(b.p.x)} ${f2(b.p.y)}`;
      else {
        const c1 = a.h_out ?? a.p;
        const c2 = b.h_in ?? b.p;
        d += `C${f2(c1.x)} ${f2(c1.y)} ${f2(c2.x)} ${f2(c2.y)} ${f2(b.p.x)} ${f2(b.p.y)}`;
      }
    }
    if (sp.closed) d += 'Z';
  }
  return d;
}

/** SVG path data of a polyline. */
export function polylineD(points: Point[], closed: boolean): string {
  if (!points.length) return '';
  return points.map((p, i) => `${i ? 'L' : 'M'}${f2(p.x)} ${f2(p.y)}`).join('') + (closed ? 'Z' : '');
}
