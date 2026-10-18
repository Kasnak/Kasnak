// Edge map + snapping on synthetic images.

import { describe, expect, it } from 'vitest';
import type { Backdrop } from '@kasnak/engine-api';
import { computeEdgeMap, findEdge, imagePxToWorld, snapToEdge, worldToImagePx } from './edgeSnap';
import { synthImage } from './testImages';

describe('edge map', () => {
  it('finds a vertical step edge on the pixel boundary, within the radius only', async () => {
    const map = await computeEdgeMap(synthImage(120, 60, (x) => x < 60), true);
    const hit = findEdge(map, 55, 30, 10)!;
    expect(hit).not.toBeNull();
    expect(hit.x).toBeCloseTo(60, 0);
    expect(Math.abs(hit.y - 30)).toBeLessThan(1.5);
    expect(findEdge(map, 40, 30, 10)).toBeNull();
    // the flat areas have no edges at all
    expect(map.mag.slice(0, 120 * 5).some((v, i) => v > 0 && Math.abs((i % 120) - 60) > 3)).toBe(false);
  });

  it('prefers the stronger edge, then the nearer one', async () => {
    // grey step at x = 40 (weak), black/white step at x = 50 (strong)
    const w = 100;
    const img = synthImage(w, 40, (x) => x >= 50);
    for (let y = 0; y < 40; y++)
      for (let x = 40; x < 50; x++) {
        const o = (y * w + x) * 4;
        img.data[o] = img.data[o + 1] = img.data[o + 2] = 225;
      }
    const map = await computeEdgeMap(img, true);
    expect(findEdge(map, 44, 20, 10)!.x).toBeCloseTo(50, 0);
    expect(findEdge(map, 38, 20, 4)!.x).toBeCloseTo(40, 0);
  });

  it('maps design ↔ image pixels through a rotated, scaled backdrop', async () => {
    const b: Backdrop = { asset: 'a', center: { x: 10, y: -5 }, width: 60, height: 30, rotation_deg: 30, opacity: 0.5, visible: true, locked: true };
    const map = { width: 120, height: 60 };
    const p = { x: 13.3, y: 2.1 };
    const q = worldToImagePx(b, map, p);
    const back = imagePxToWorld(b, map, q);
    expect(back.x).toBeCloseTo(p.x);
    expect(back.y).toBeCloseTo(p.y);
    // edge at image x = 60 → the backdrop's vertical centre line
    const edges = await computeEdgeMap(synthImage(120, 60, (x) => x < 60), true);
    const s = snapToEdge({ ...b, rotation_deg: 0 }, edges, { x: 11.5, y: -5 }, 3)!;
    expect(s.x).toBeCloseTo(10, 0);
  });
});
