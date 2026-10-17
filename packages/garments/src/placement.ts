// Placing a design (its bounding box in design mm) on an item at real size.

import type { BoundsMm, Garment, Placement, PlacementTransform, PointMm } from './types';

const EPS = 0.01; // mm tolerance for "fits"
const round = (n: number, f: number): number => {
  const v = Math.round(n * f) / f;
  return Object.is(v, -0) ? 0 : v;
};
const r4 = (n: number): number => round(n, 1e4);
const r6 = (n: number): number => round(n, 1e6);

function findPlacement(garment: Garment, placementId: string): Placement {
  const p = garment.placements.find((q) => q.id === placementId);
  if (!p) throw new RangeError(`@kasnak/garments: ${garment.id} has no placement "${placementId}"`);
  return p;
}

/**
 * Where to draw a design so its bounding-box centre sits on the placement centre at real size,
 * rotated with the placement. Item point = matrix × design point.
 */
export function placementTransform(garment: Garment, placementId: string, designBoundsMm: BoundsMm): PlacementTransform {
  const p = findPlacement(garment, placementId);
  const w = Math.max(0, designBoundsMm.maxX - designBoundsMm.minX);
  const h = Math.max(0, designBoundsMm.maxY - designBoundsMm.minY);
  const dcx = (designBoundsMm.minX + designBoundsMm.maxX) / 2;
  const dcy = (designBoundsMm.minY + designBoundsMm.maxY) / 2;
  const rot = p.rotationDeg ?? 0;
  const rad = (rot * Math.PI) / 180;
  const cos = Math.cos(rad);
  const sin = Math.sin(rad);
  // item = R · (design − designCentre) + placementCentre
  const e = p.center.x - (cos * dcx - sin * dcy);
  const f = p.center.y - (sin * dcx + cos * dcy);
  const matrix: [number, number, number, number, number, number] = [r6(cos), r6(sin), r6(-sin), r6(cos), r4(e), r4(f)];
  const fits = w <= p.maxSize.width + EPS && h <= p.maxSize.height + EPS;
  const fitScale = Math.min(1, w > 0 ? p.maxSize.width / w : 1, h > 0 ? p.maxSize.height / h : 1);
  return {
    scale: 1,
    translateMm: { x: r4(p.center.x - dcx), y: r4(p.center.y - dcy) },
    rotationDeg: rot,
    fits,
    fitScale: r4(fitScale),
    matrix,
    svgTransform: `matrix(${matrix.join(' ')})`,
  };
}

/** The four corners of a placement area (item mm): top-left, top-right, bottom-right, bottom-left. */
export function placementCorners(placement: Placement): PointMm[] {
  const { center, maxSize } = placement;
  const rad = ((placement.rotationDeg ?? 0) * Math.PI) / 180;
  const cos = Math.cos(rad);
  const sin = Math.sin(rad);
  const hw = maxSize.width / 2;
  const hh = maxSize.height / 2;
  return [
    [-hw, -hh],
    [hw, -hh],
    [hw, hh],
    [-hw, hh],
  ].map(([x, y]) => ({ x: r4(center.x + x * cos - y * sin), y: r4(center.y + x * sin + y * cos) }));
}
