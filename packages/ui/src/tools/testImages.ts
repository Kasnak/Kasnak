// Synthetic images for the edge-snapping tests.

import type { RgbaImage } from './edgeSnap';

/** w×h opaque image, black where `dark(x, y)`, else white. */
export function synthImage(w: number, h: number, dark: (x: number, y: number) => boolean): RgbaImage {
  const data = new Uint8ClampedArray(w * h * 4);
  for (let y = 0; y < h; y++)
    for (let x = 0; x < w; x++) {
      const v = dark(x, y) ? 0 : 255;
      const o = (y * w + x) * 4;
      data[o] = data[o + 1] = data[o + 2] = v;
      data[o + 3] = 255;
    }
  return { width: w, height: h, data };
}
