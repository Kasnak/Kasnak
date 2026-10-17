// Shape builders used by the drawing tools and starter templates. All output is a `Path` in
// world coordinates (mm, Y down) with identity transform.

import type { Path, PathNode, Point } from '@kasnak/engine-api';
import { flattenPath, polylinePath } from './bezier';

/** Cubic approximation constant for a quarter circle. */
export const KAPPA = 0.5522847498;

export function rectanglePath(a: Point, b: Point, cornerRadius = 0): Path {
  const x0 = Math.min(a.x, b.x);
  const y0 = Math.min(a.y, b.y);
  const x1 = Math.max(a.x, b.x);
  const y1 = Math.max(a.y, b.y);
  const r = Math.max(0, Math.min(cornerRadius, (x1 - x0) / 2, (y1 - y0) / 2));
  if (r <= 0) {
    return polylinePath(
      [
        { x: x0, y: y0 },
        { x: x1, y: y0 },
        { x: x1, y: y1 },
        { x: x0, y: y1 },
      ],
      true,
    );
  }
  const k = r * KAPPA;
  const n = (p: Point, hin?: Point, hout?: Point): PathNode => ({ p, h_in: hin, h_out: hout, kind: 'corner' });
  const nodes: PathNode[] = [
    n({ x: x0 + r, y: y0 }, { x: x0 + r - k, y: y0 }),
    n({ x: x1 - r, y: y0 }, undefined, { x: x1 - r + k, y: y0 }),
    n({ x: x1, y: y0 + r }, { x: x1, y: y0 + r - k }),
    n({ x: x1, y: y1 - r }, undefined, { x: x1, y: y1 - r + k }),
    n({ x: x1 - r, y: y1 }, { x: x1 - r + k, y: y1 }),
    n({ x: x0 + r, y: y1 }, undefined, { x: x0 + r - k, y: y1 }),
    n({ x: x0, y: y1 - r }, { x: x0, y: y1 - r + k }),
    n({ x: x0, y: y0 + r }, undefined, { x: x0, y: y0 + r - k }),
  ].map(stripUndefined);
  return { subpaths: [{ closed: true, nodes }] };
}

function stripUndefined(n: PathNode): PathNode {
  const out: PathNode = { p: n.p, kind: n.kind };
  if (n.h_in) out.h_in = n.h_in;
  if (n.h_out) out.h_out = n.h_out;
  return out;
}

/** Ellipse inscribed in the box a–b, four smooth nodes. */
export function ellipsePath(a: Point, b: Point): Path {
  const cx = (a.x + b.x) / 2;
  const cy = (a.y + b.y) / 2;
  const rx = Math.abs(b.x - a.x) / 2;
  const ry = Math.abs(b.y - a.y) / 2;
  const kx = rx * KAPPA;
  const ky = ry * KAPPA;
  const nodes: PathNode[] = [
    { p: { x: cx + rx, y: cy }, h_in: { x: cx + rx, y: cy - ky }, h_out: { x: cx + rx, y: cy + ky }, kind: 'smooth' },
    { p: { x: cx, y: cy + ry }, h_in: { x: cx + kx, y: cy + ry }, h_out: { x: cx - kx, y: cy + ry }, kind: 'smooth' },
    { p: { x: cx - rx, y: cy }, h_in: { x: cx - rx, y: cy + ky }, h_out: { x: cx - rx, y: cy - ky }, kind: 'smooth' },
    { p: { x: cx, y: cy - ry }, h_in: { x: cx - kx, y: cy - ry }, h_out: { x: cx + kx, y: cy - ry }, kind: 'smooth' },
  ];
  return { subpaths: [{ closed: true, nodes }] };
}

/** Regular polygon inscribed in the box a–b (first vertex at the top). */
export function polygonPath(a: Point, b: Point, sides: number): Path {
  const n = Math.max(3, Math.round(sides));
  const cx = (a.x + b.x) / 2;
  const cy = (a.y + b.y) / 2;
  const rx = Math.abs(b.x - a.x) / 2;
  const ry = Math.abs(b.y - a.y) / 2;
  const pts: Point[] = [];
  for (let i = 0; i < n; i++) {
    const ang = -Math.PI / 2 + (i * 2 * Math.PI) / n;
    pts.push({ x: cx + rx * Math.cos(ang), y: cy + ry * Math.sin(ang) });
  }
  return polylinePath(pts, true);
}

/** Star with `points` tips inscribed in the box a–b; `innerRatio` = inner / outer radius. */
export function starPath(a: Point, b: Point, points: number, innerRatio = 0.45): Path {
  const n = Math.max(3, Math.round(points));
  const cx = (a.x + b.x) / 2;
  const cy = (a.y + b.y) / 2;
  const rx = Math.abs(b.x - a.x) / 2;
  const ry = Math.abs(b.y - a.y) / 2;
  const pts: Point[] = [];
  for (let i = 0; i < n * 2; i++) {
    const ang = -Math.PI / 2 + (i * Math.PI) / n;
    const r = i % 2 === 0 ? 1 : innerRatio;
    pts.push({ x: cx + rx * r * Math.cos(ang), y: cy + ry * r * Math.sin(ang) });
  }
  return polylinePath(pts, true);
}

/** A heart centred on `c`, `size` mm wide (used by the starter templates). */
export function heartPath(c: Point, size: number): Path {
  const s = size / 2;
  const P = (x: number, y: number): Point => ({ x: c.x + x * s, y: c.y + y * s });
  const nodes: PathNode[] = [
    // top notch
    { p: P(0, -0.45), h_in: P(-0.1, -0.85), h_out: P(0.1, -0.85), kind: 'corner' },
    { p: P(0.55, -0.95), h_in: P(0.3, -0.98), h_out: P(0.85, -0.92), kind: 'smooth' },
    { p: P(1, -0.4), h_in: P(1.02, -0.75), h_out: P(0.98, -0.05), kind: 'smooth' },
    // bottom tip
    { p: P(0, 0.95), h_in: P(0.6, 0.45), h_out: P(-0.6, 0.45), kind: 'corner' },
    { p: P(-1, -0.4), h_in: P(-0.98, -0.05), h_out: P(-1.02, -0.75), kind: 'smooth' },
    { p: P(-0.55, -0.95), h_in: P(-0.85, -0.92), h_out: P(-0.3, -0.98), kind: 'smooth' },
  ];
  return { subpaths: [{ closed: true, nodes }] };
}

/** Offset a closed polyline by `d` mm (positive = outward), mitred with a limit. */
export function offsetClosedPolyline(points: Point[], d: number, miterLimit = 3): Point[] {
  const n = points.length;
  if (n < 3) return points.slice();
  // Shoelace area > 0 means counter-clockwise in math orientation: outward normal of an edge
  // (dx, dy) is then (dy, -dx). Flip for the other orientation.
  let area = 0;
  for (let i = 0; i < n; i++) {
    const a = points[i];
    const b = points[(i + 1) % n];
    area += a.x * b.y - b.x * a.y;
  }
  const s = area > 0 ? 1 : -1;
  const normal = (a: Point, b: Point): Point => {
    const dx = b.x - a.x;
    const dy = b.y - a.y;
    const l = Math.hypot(dx, dy) || 1;
    return { x: (s * dy) / l, y: (-s * dx) / l };
  };
  const out: Point[] = [];
  for (let i = 0; i < n; i++) {
    const prev = points[(i - 1 + n) % n];
    const cur = points[i];
    const next = points[(i + 1) % n];
    const n1 = normal(prev, cur);
    const n2 = normal(cur, next);
    let mx = n1.x + n2.x;
    let my = n1.y + n2.y;
    const ml = Math.hypot(mx, my);
    if (ml < 1e-9) {
      mx = n2.x;
      my = n2.y;
    } else {
      mx /= ml;
      my /= ml;
    }
    const cos = Math.max(mx * n2.x + my * n2.y, 1 / miterLimit);
    out.push({ x: cur.x + (mx * d) / cos, y: cur.y + (my * d) / cos });
  }
  return out;
}

/**
 * A satin border ring around a closed path: a closed path with an outer and an inner ring
 * (`width` mm apart). The engine sews a ring with one hole as a satin column between them.
 */
export function borderRing(path: Path, width: number, tolerance = 0.05): Path {
  const subpaths = flattenPath(path, tolerance)
    .filter((l) => l.points.length >= 3)
    .flatMap((l) => {
      const outer = offsetClosedPolyline(l.points, width / 2);
      const inner = offsetClosedPolyline(l.points, -width / 2);
      return [polylinePath(outer, true).subpaths[0], polylinePath(inner, true).subpaths[0]];
    });
  return { subpaths };
}

/** Constrain the drag box a–b to a square (shift) and/or grow it from the centre (alt). */
export function dragBox(a: Point, b: Point, square: boolean, fromCenter: boolean): [Point, Point] {
  let dx = b.x - a.x;
  let dy = b.y - a.y;
  if (square) {
    const m = Math.max(Math.abs(dx), Math.abs(dy));
    dx = Math.sign(dx || 1) * m;
    dy = Math.sign(dy || 1) * m;
  }
  if (fromCenter) return [{ x: a.x - dx, y: a.y - dy }, { x: a.x + dx, y: a.y + dy }];
  return [a, { x: a.x + dx, y: a.y + dy }];
}
