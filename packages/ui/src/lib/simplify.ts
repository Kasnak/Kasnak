// Freehand stroke processing: Ramer–Douglas–Peucker simplification followed by Catmull-Rom →
// cubic Bezier smoothing.

import type { Path, PathNode, Point } from '@kasnak/engine-api';
import { dist, distToSegment } from './geometry';

/** Ramer–Douglas–Peucker simplification (iterative, keeps first and last point). */
export function simplifyRdp(points: Point[], tolerance: number): Point[] {
  if (points.length <= 2) return points.slice();
  const keep = new Uint8Array(points.length);
  keep[0] = 1;
  keep[points.length - 1] = 1;
  const stack: [number, number][] = [[0, points.length - 1]];
  while (stack.length) {
    const [s, e] = stack.pop()!;
    let maxD = -1;
    let idx = -1;
    for (let i = s + 1; i < e; i++) {
      const d = distToSegment(points[i], points[s], points[e]);
      if (d > maxD) {
        maxD = d;
        idx = i;
      }
    }
    if (idx >= 0 && maxD > tolerance) {
      keep[idx] = 1;
      stack.push([s, idx], [idx, e]);
    }
  }
  return points.filter((_, i) => keep[i] === 1);
}

/** Remove points closer than `minDist` to the previously kept point. */
export function dedupe(points: Point[], minDist: number): Point[] {
  const out: Point[] = [];
  for (const p of points) {
    if (out.length === 0 || dist(out[out.length - 1], p) >= minDist) out.push(p);
  }
  if (points.length > 1 && out.length > 0 && out[out.length - 1] !== points[points.length - 1]) {
    out[out.length - 1] = points[points.length - 1];
  }
  return out;
}

/**
 * Smooth path through `points` (Catmull-Rom with tension `t`, converted to cubic Beziers).
 * Sharp turns (> `cornerDeg`) become corner nodes so drawn corners stay crisp.
 */
export function smoothPath(points: Point[], closed: boolean, t = 0.5, cornerDeg = 70): Path {
  const n = points.length;
  if (n < 3) {
    return { subpaths: [{ closed: false, nodes: points.map((p) => ({ p, kind: 'corner' as const })) }] };
  }
  const at = (i: number): Point => {
    if (closed) return points[((i % n) + n) % n];
    return points[Math.max(0, Math.min(n - 1, i))];
  };
  const nodes: PathNode[] = [];
  for (let i = 0; i < n; i++) {
    const p = points[i];
    const prev = at(i - 1);
    const next = at(i + 1);
    const isEnd = !closed && (i === 0 || i === n - 1);
    const a1 = Math.atan2(p.y - prev.y, p.x - prev.x);
    const a2 = Math.atan2(next.y - p.y, next.x - p.x);
    let turn = Math.abs(a2 - a1) * (180 / Math.PI);
    if (turn > 180) turn = 360 - turn;
    if (isEnd || turn > cornerDeg) {
      nodes.push({ p, kind: 'corner' });
      continue;
    }
    // Catmull-Rom tangent direction; handle lengths follow the neighbouring segment lengths
    // (avoids overshoot on unevenly spaced points). t = 0.5 gives the classic 1/3 length.
    const tl = Math.hypot(next.x - prev.x, next.y - prev.y) || 1;
    const ux = (next.x - prev.x) / tl;
    const uy = (next.y - prev.y) / tl;
    const kIn = dist(prev, p) * (2 * t) / 3;
    const kOut = dist(p, next) * (2 * t) / 3;
    nodes.push({
      p,
      h_in: { x: p.x - ux * kIn, y: p.y - uy * kIn },
      h_out: { x: p.x + ux * kOut, y: p.y + uy * kOut },
      kind: 'smooth',
    });
  }
  return { subpaths: [{ closed, nodes }] };
}

/** Freehand stroke → smooth path. `tolerance` in mm (usually ~1.5 screen px). */
export function freehandToPath(raw: Point[], tolerance: number, closeDistance: number): Path | null {
  const pts = dedupe(raw, tolerance / 3);
  if (pts.length < 2) return null;
  let closed = false;
  if (pts.length > 3 && dist(pts[0], pts[pts.length - 1]) <= closeDistance) {
    closed = true;
    pts.pop();
  }
  const simplified = simplifyRdp(pts, tolerance);
  if (simplified.length < 2) return null;
  if (closed && simplified.length < 3) closed = false;
  return smoothPath(simplified, closed);
}
