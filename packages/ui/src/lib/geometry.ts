// Pure 2D geometry helpers: points, rectangles and affine matrices (SVG order [a b c d e f]).
// World units are millimetres, Y down (D-11).

import type { Affine, Point, Polyline, Rect } from '@kasnak/engine-api';

export const IDENTITY_AFFINE: Affine = [1, 0, 0, 1, 0, 0];

export function pt(x: number, y: number): Point {
  return { x, y };
}

export function add(a: Point, b: Point): Point {
  return { x: a.x + b.x, y: a.y + b.y };
}

export function sub(a: Point, b: Point): Point {
  return { x: a.x - b.x, y: a.y - b.y };
}

export function scale(a: Point, s: number): Point {
  return { x: a.x * s, y: a.y * s };
}

export function dist(a: Point, b: Point): number {
  return Math.hypot(a.x - b.x, a.y - b.y);
}

export function lerp(a: Point, b: Point, t: number): Point {
  return { x: a.x + (b.x - a.x) * t, y: a.y + (b.y - a.y) * t };
}

/** Distance from p to the segment ab. */
export function distToSegment(p: Point, a: Point, b: Point): number {
  const dx = b.x - a.x;
  const dy = b.y - a.y;
  const len2 = dx * dx + dy * dy;
  if (len2 === 0) return dist(p, a);
  let t = ((p.x - a.x) * dx + (p.y - a.y) * dy) / len2;
  t = Math.max(0, Math.min(1, t));
  return Math.hypot(p.x - (a.x + t * dx), p.y - (a.y + t * dy));
}

// ----- affine ------------------------------------------------------------------------------

/** m1 ∘ m2: apply m2 first, then m1. */
export function multiply(m1: Affine, m2: Affine): Affine {
  const [a1, b1, c1, d1, e1, f1] = m1;
  const [a2, b2, c2, d2, e2, f2] = m2;
  return [
    a1 * a2 + c1 * b2,
    b1 * a2 + d1 * b2,
    a1 * c2 + c1 * d2,
    b1 * c2 + d1 * d2,
    a1 * e2 + c1 * f2 + e1,
    b1 * e2 + d1 * f2 + f1,
  ];
}

export function applyAffine(m: Affine, p: Point): Point {
  return { x: m[0] * p.x + m[2] * p.y + m[4], y: m[1] * p.x + m[3] * p.y + m[5] };
}

export function invert(m: Affine): Affine | null {
  const [a, b, c, d, e, f] = m;
  const det = a * d - b * c;
  if (Math.abs(det) < 1e-12) return null;
  const ia = d / det;
  const ib = -b / det;
  const ic = -c / det;
  const id = a / det;
  return [ia, ib, ic, id, -(ia * e + ic * f), -(ib * e + id * f)];
}

export function translation(dx: number, dy: number): Affine {
  return [1, 0, 0, 1, dx, dy];
}

export function scaling(sx: number, sy: number, origin: Point = { x: 0, y: 0 }): Affine {
  return [sx, 0, 0, sy, origin.x - sx * origin.x, origin.y - sy * origin.y];
}

/** Rotation by `deg` degrees (clockwise on screen because Y points down) around `origin`. */
export function rotation(deg: number, origin: Point = { x: 0, y: 0 }): Affine {
  const r = (deg * Math.PI) / 180;
  const cos = Math.cos(r);
  const sin = Math.sin(r);
  return [cos, sin, -sin, cos, origin.x - cos * origin.x + sin * origin.y, origin.y - sin * origin.x - cos * origin.y];
}

export function isIdentity(m: Affine | undefined, eps = 1e-9): boolean {
  if (!m) return true;
  return m.every((v, i) => Math.abs(v - IDENTITY_AFFINE[i]) < eps);
}

/** Rotation angle of the matrix in degrees, in (-180, 180]. */
export function affineRotationDeg(m: Affine | undefined): number {
  if (!m) return 0;
  const deg = (Math.atan2(m[1], m[0]) * 180) / Math.PI;
  return normalizeDeg(deg);
}

export function normalizeDeg(deg: number): number {
  let d = deg % 360;
  if (d > 180) d -= 360;
  if (d <= -180) d += 360;
  return Math.abs(d) < 1e-9 ? 0 : d;
}

// ----- rectangles --------------------------------------------------------------------------

export function rectFromPoints(a: Point, b: Point): Rect {
  return {
    min: { x: Math.min(a.x, b.x), y: Math.min(a.y, b.y) },
    max: { x: Math.max(a.x, b.x), y: Math.max(a.y, b.y) },
  };
}

export function rectWidth(r: Rect): number {
  return r.max.x - r.min.x;
}

export function rectHeight(r: Rect): number {
  return r.max.y - r.min.y;
}

export function rectCenter(r: Rect): Point {
  return { x: (r.min.x + r.max.x) / 2, y: (r.min.y + r.max.y) / 2 };
}

export function unionRects(rects: Iterable<Rect>): Rect | null {
  let out: Rect | null = null;
  for (const r of rects) {
    if (!isFiniteRect(r)) continue;
    if (!out) out = { min: { ...r.min }, max: { ...r.max } };
    else {
      out.min.x = Math.min(out.min.x, r.min.x);
      out.min.y = Math.min(out.min.y, r.min.y);
      out.max.x = Math.max(out.max.x, r.max.x);
      out.max.y = Math.max(out.max.y, r.max.y);
    }
  }
  return out;
}

export function isFiniteRect(r: Rect): boolean {
  return [r.min.x, r.min.y, r.max.x, r.max.y].every(Number.isFinite) && r.max.x >= r.min.x && r.max.y >= r.min.y;
}

export function rectContainsPoint(r: Rect, p: Point, pad = 0): boolean {
  return p.x >= r.min.x - pad && p.x <= r.max.x + pad && p.y >= r.min.y - pad && p.y <= r.max.y + pad;
}

export function rectsIntersect(a: Rect, b: Rect): boolean {
  return a.min.x <= b.max.x && a.max.x >= b.min.x && a.min.y <= b.max.y && a.max.y >= b.min.y;
}

/** Axis-aligned bounds of a rectangle after an affine transform. */
export function transformRect(m: Affine, r: Rect): Rect {
  const corners = [r.min, { x: r.max.x, y: r.min.y }, r.max, { x: r.min.x, y: r.max.y }].map((p) => applyAffine(m, p));
  return boundsOfPoints(corners) ?? r;
}

export function boundsOfPoints(points: Iterable<Point>): Rect | null {
  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;
  let any = false;
  for (const p of points) {
    any = true;
    if (p.x < minX) minX = p.x;
    if (p.y < minY) minY = p.y;
    if (p.x > maxX) maxX = p.x;
    if (p.y > maxY) maxY = p.y;
  }
  return any ? { min: { x: minX, y: minY }, max: { x: maxX, y: maxY } } : null;
}

export function boundsOfPolylines(lines: Polyline[]): Rect | null {
  return boundsOfPoints(lines.flatMap((l) => l.points));
}

// ----- polygons -------------------------------------------------------------------------------

/** Even-odd point-in-polygon test. */
export function pointInPolygon(p: Point, poly: Point[]): boolean {
  let inside = false;
  for (let i = 0, j = poly.length - 1; i < poly.length; j = i++) {
    const a = poly[i];
    const b = poly[j];
    if (a.y > p.y !== b.y > p.y && p.x < ((b.x - a.x) * (p.y - a.y)) / (b.y - a.y) + a.x) inside = !inside;
  }
  return inside;
}

/** Shortest distance from p to a polyline (closed polylines include the closing segment). */
export function distToPolyline(p: Point, line: Polyline): number {
  const pts = line.points;
  if (pts.length === 0) return Infinity;
  if (pts.length === 1) return dist(p, pts[0]);
  let best = Infinity;
  const n = line.closed ? pts.length : pts.length - 1;
  for (let i = 0; i < n; i++) {
    best = Math.min(best, distToSegment(p, pts[i], pts[(i + 1) % pts.length]));
  }
  return best;
}

export function polylineLength(points: Point[], closed = false): number {
  let len = 0;
  for (let i = 1; i < points.length; i++) len += dist(points[i - 1], points[i]);
  if (closed && points.length > 2) len += dist(points[points.length - 1], points[0]);
  return len;
}

/** Signed area (positive = clockwise on a Y-down screen). */
export function signedArea(points: Point[]): number {
  let a = 0;
  for (let i = 0, j = points.length - 1; i < points.length; j = i++) {
    a += (points[j].x - points[i].x) * (points[j].y + points[i].y);
  }
  return a / 2;
}

export function snapAngle(deg: number, step: number): number {
  return Math.round(deg / step) * step;
}

/** Constrain a vector to the nearest multiple of 45°. */
export function constrain45(origin: Point, p: Point): Point {
  const d = sub(p, origin);
  const len = Math.hypot(d.x, d.y);
  if (len === 0) return p;
  const ang = Math.round(Math.atan2(d.y, d.x) / (Math.PI / 4)) * (Math.PI / 4);
  return { x: origin.x + Math.cos(ang) * len, y: origin.y + Math.sin(ang) * len };
}

export function round(v: number, decimals = 2): number {
  const f = 10 ** decimals;
  return Math.round(v * f) / f;
}

export function clamp(v: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, v));
}

// ----- skew -------------------------------------------------------------------------------------

/** Skew around `origin`: x' = x + tan(kx)·(y − oy), y' = y + tan(ky)·(x − ox) (degrees). */
export function skewing(kxDeg: number, kyDeg: number, origin: Point = { x: 0, y: 0 }): Affine {
  const tx = Math.tan((kxDeg * Math.PI) / 180);
  const ty = Math.tan((kyDeg * Math.PI) / 180);
  return [1, ty, tx, 1, -tx * origin.y, -ty * origin.x];
}

/**
 * Split the linear part of `m` into rotation · horizontal skew · scale (all in the object's own
 * frame): m = R(rotation) · [[1, tan(skew)], [0, 1]] · diag(sx, sy).
 */
export function decomposeAffine(m: Affine | undefined): { rotation: number; skew: number; sx: number; sy: number } {
  const [a, b, c, d] = m ?? IDENTITY_AFFINE;
  const sx = Math.hypot(a, b) || 1e-12;
  const r = Math.atan2(b, a);
  const cos = Math.cos(r);
  const sin = Math.sin(r);
  const sy = -sin * c + cos * d;
  const t = Math.abs(sy) > 1e-12 ? (cos * c + sin * d) / sy : 0;
  return { rotation: (r * 180) / Math.PI, skew: (Math.atan(t) * 180) / Math.PI, sx, sy };
}

/** Linear part (no translation) from rotation · skew · scale, the inverse of `decomposeAffine`. */
export function composeLinear(rotation: number, skew: number, sx: number, sy: number): Affine {
  const r = (rotation * Math.PI) / 180;
  const cos = Math.cos(r);
  const sin = Math.sin(r);
  const t = Math.tan((skew * Math.PI) / 180);
  return [cos * sx, sin * sx, (cos * t - sin) * sy, (sin * t + cos) * sy, 0, 0];
}
