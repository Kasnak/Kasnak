// Point-based shapes (closed / open shape tools): corner points stay sharp, curve points get
// smooth Bézier handles from their neighbours (Catmull-Rom style tangents, handle lengths
// proportional to the neighbouring segments so curves don't overshoot).

import type { Path, PathNode, Point } from '@kasnak/engine-api';

export interface ShapePoint {
  p: Point;
  curve: boolean;
}

/** Handle length as a fraction of the neighbouring segment (1/3 ≈ Catmull-Rom, centripetal-like). */
export const CURVE_TENSION = 1 / 3;

/** Path through `points`: corners are `corner` nodes, curve points `smooth` nodes with handles. */
export function pointsToPath(points: ShapePoint[], closed: boolean, tension = CURVE_TENSION): Path {
  const n = points.length;
  const nodes: PathNode[] = points.map((pt, i) => {
    if (!pt.curve) return { p: { ...pt.p }, kind: 'corner' };
    const prev = i > 0 ? points[i - 1].p : closed && n > 2 ? points[n - 1].p : null;
    const next = i < n - 1 ? points[i + 1].p : closed && n > 2 ? points[0].p : null;
    if (!prev && !next) return { p: { ...pt.p }, kind: 'corner' };
    // Tangent: from the previous to the next point (one-sided at an open end).
    const a = prev ?? pt.p;
    const b = next ?? pt.p;
    let tx = b.x - a.x;
    let ty = b.y - a.y;
    const tl = Math.hypot(tx, ty);
    if (tl < 1e-9) return { p: { ...pt.p }, kind: 'corner' };
    tx /= tl;
    ty /= tl;
    const node: PathNode = { p: { ...pt.p }, kind: 'smooth' };
    if (prev) {
      const d = Math.hypot(pt.p.x - prev.x, pt.p.y - prev.y) * tension;
      node.h_in = { x: pt.p.x - tx * d, y: pt.p.y - ty * d };
    }
    if (next) {
      const d = Math.hypot(next.x - pt.p.x, next.y - pt.p.y) * tension;
      node.h_out = { x: pt.p.x + tx * d, y: pt.p.y + ty * d };
    }
    return node;
  });
  return { subpaths: [{ closed, nodes }] };
}
