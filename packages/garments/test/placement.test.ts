import { describe, expect, it } from 'vitest';
import { getGarment, placementCorners, placementTransform } from '../src/index';

const apply = (m: number[], x: number, y: number): [number, number] => [m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]];

describe('placementTransform', () => {
  const tee = getGarment('tshirt-front')!;
  const lc = tee.placements.find((p) => p.id === 'left-chest')!;

  it('centres the design on the placement at real size', () => {
    const bounds = { minX: -40, minY: -30, maxX: 40, maxY: 30 };
    const t = placementTransform(tee, 'left-chest', bounds);
    expect(t.scale).toBe(1);
    expect(t.rotationDeg).toBe(0);
    expect(t.fits).toBe(true);
    expect(t.fitScale).toBe(1);
    expect(t.translateMm).toEqual({ x: lc.center.x, y: lc.center.y });
    expect(apply(t.matrix, 0, 0)).toEqual([lc.center.x, lc.center.y]);
    // real size: an 80 mm wide design stays 80 mm wide
    const [x0] = apply(t.matrix, -40, 0);
    const [x1] = apply(t.matrix, 40, 0);
    expect(x1 - x0).toBeCloseTo(80, 6);
    expect(t.svgTransform).toBe(`matrix(${t.matrix.join(' ')})`);
  });

  it('works for designs not centred on the origin', () => {
    const t = placementTransform(tee, 'left-chest', { minX: 100, minY: 200, maxX: 160, maxY: 240 });
    expect(apply(t.matrix, 130, 220)).toEqual([lc.center.x, lc.center.y]);
    expect(t.translateMm).toEqual({ x: lc.center.x - 130, y: lc.center.y - 220 });
  });

  it('reports designs larger than the area', () => {
    const t = placementTransform(tee, 'left-chest', { minX: 0, minY: 0, maxX: lc.maxSize.width * 2, maxY: 50 });
    expect(t.fits).toBe(false);
    expect(t.fitScale).toBeCloseTo(0.5, 6);
    expect(placementTransform(tee, 'left-chest', { minX: 0, minY: 0, maxX: lc.maxSize.width, maxY: lc.maxSize.height }).fits).toBe(true);
    expect(placementTransform(tee, 'left-chest', { minX: 0, minY: 0, maxX: 10, maxY: lc.maxSize.height + 1 }).fits).toBe(false);
  });

  it('rotates with the placement around its centre', () => {
    const s = tee.placements.find((p) => p.id === 'left-sleeve')!;
    const t = placementTransform(tee, 'left-sleeve', { minX: -10, minY: -10, maxX: 10, maxY: 10 });
    expect(t.rotationDeg).toBe(s.rotationDeg);
    expect(apply(t.matrix, 0, 0)[0]).toBeCloseTo(s.center.x, 3);
    expect(apply(t.matrix, 0, 0)[1]).toBeCloseTo(s.center.y, 3);
    // the design's x axis follows the rotation
    const [ax, ay] = apply(t.matrix, 10, 0);
    const angle = (Math.atan2(ay - s.center.y, ax - s.center.x) * 180) / Math.PI;
    expect(angle).toBeCloseTo(s.rotationDeg!, 3);
    // corners of the area match the transform of the area's own rectangle
    const corners = placementCorners(s);
    const tl = apply(placementTransform(tee, 'left-sleeve', { minX: 0, minY: 0, maxX: s.maxSize.width, maxY: s.maxSize.height }).matrix, 0, 0);
    expect(tl[0]).toBeCloseTo(corners[0].x, 3);
    expect(tl[1]).toBeCloseTo(corners[0].y, 3);
  });

  it('throws for an unknown placement', () => {
    expect(() => placementTransform(tee, 'nope', { minX: 0, minY: 0, maxX: 1, maxY: 1 })).toThrow(RangeError);
  });
});
