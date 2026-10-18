// Garment underlay in the canvas (CV-16): the product artwork of @kasnak/garments (the same as the
// product preview, D-37) under the design at true size. The chosen placement's centre sits on the
// hoop centre (design origin) and the placement is turned upright, so what is digitized in the hoop
// lands on the garment exactly as it will be sewn.

import { getGarment, normalizeColor, type Garment, type Placement } from '@kasnak/garments';
import type { GarmentUnderlay } from './prefs';

export interface GarmentScene {
  garment: Garment;
  placement: Placement;
  /** Fabric colour actually used ('#rrggbb'). */
  color: string;
  /**
   * Item → design transform as an SVG transform string (item mm → design mm): rotate the item by
   * minus the placement angle around the placement centre and move that centre to the origin.
   */
  itemToDesign: string;
  /** The same as a matrix [a, b, c, d, e, f]. */
  matrix: [number, number, number, number, number, number];
}

export function garmentScene(u: GarmentUnderlay): GarmentScene | null {
  const garment = getGarment(u.garmentId);
  if (!garment) return null;
  const placement = garment.placements.find((p) => p.id === u.placementId) ?? garment.placements[0];
  if (!placement) return null;
  const rot = -(placement.rotationDeg ?? 0);
  const rad = (rot * Math.PI) / 180;
  const cos = Math.cos(rad);
  const sin = Math.sin(rad);
  const { x: px, y: py } = placement.center;
  // design = R(rot) · (item − P)
  const matrix: [number, number, number, number, number, number] = [cos, sin, -sin, cos, -(cos * px - sin * py), -(sin * px + cos * py)];
  const color = normalizeColor(u.color) ?? garment.defaultColors[0] ?? '#ffffff';
  return { garment, placement, color, itemToDesign: `matrix(${matrix.join(' ')})`, matrix };
}

/** Apply the scene matrix to an item point (tests, hit checks). */
export function itemToDesignPoint(m: GarmentScene['matrix'], x: number, y: number): { x: number; y: number } {
  return { x: m[0] * x + m[2] * y + m[4], y: m[1] * x + m[3] * y + m[5] };
}
