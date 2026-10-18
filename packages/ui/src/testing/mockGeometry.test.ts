import { describe, expect, it } from 'vitest';
import type { Path } from '@kasnak/engine-api';
import { rectanglePath } from '../lib/shapes';
import { booleanPath, breakApartPath, dividePaths, knifePath, nodeCount, offsetPath, ringsArea, ringsOf, simplifyPath } from './mockGeometry';
import { polylinePath } from '../lib/bezier';

const rect = (x0: number, y0: number, x1: number, y1: number) => rectanglePath({ x: x0, y: y0 }, { x: x1, y: y1 });
const area = (p: Path) => ringsArea(ringsOf(p));
const withHole = (): Path => ({ subpaths: [...rect(0, 0, 10, 10).subpaths, ...rect(3, 3, 7, 7).subpaths] });

describe('mock geometry (booleans)', () => {
  const a = rect(0, 0, 10, 10);
  const b = rect(5, 5, 15, 15);

  it('union / intersect / subtract / xor of overlapping squares', () => {
    expect(area(booleanPath('union', a, b))).toBeCloseTo(175, 6);
    expect(area(booleanPath('intersect', a, b))).toBeCloseTo(25, 6);
    expect(area(booleanPath('subtract', a, b))).toBeCloseTo(75, 6);
    expect(area(booleanPath('subtract', b, a))).toBeCloseTo(75, 6);
    expect(area(booleanPath('xor', a, b))).toBeCloseTo(150, 6);
    expect(booleanPath('union', a, b).subpaths).toHaveLength(1);
  });

  it('handles shared edges and disjoint shapes', () => {
    const c = rect(10, 0, 20, 10);
    const u = booleanPath('union', a, c);
    expect(area(u)).toBeCloseTo(200, 6);
    expect(u.subpaths).toHaveLength(1);
    expect(u.subpaths[0].nodes).toHaveLength(4);
    expect(area(booleanPath('intersect', a, c))).toBeCloseTo(0, 6);
    const far = rect(30, 30, 40, 40);
    expect(booleanPath('union', a, far).subpaths).toHaveLength(2);
    expect(area(booleanPath('subtract', a, rect(0, 0, 10, 5)))).toBeCloseTo(50, 6);
  });

  it('keeps holes', () => {
    expect(area(withHole())).toBeCloseTo(84, 6);
    expect(area(booleanPath('union', withHole(), rect(20, 0, 30, 10)))).toBeCloseTo(184, 6);
    // Filling the hole by a union with a square covering it.
    expect(area(booleanPath('union', withHole(), rect(2, 2, 8, 8)))).toBeCloseTo(100, 6);
    // Cutting a hole out of a square.
    expect(area(booleanPath('subtract', a, rect(3, 3, 7, 7)))).toBeCloseTo(84, 6);
  });
});

describe('mock geometry (offset, simplify, islands)', () => {
  it('offsets closed areas outward and inward', () => {
    expect(area(offsetPath(rect(0, 0, 10, 10), 1))).toBeCloseTo(144, 6);
    expect(area(offsetPath(rect(0, 0, 10, 10), -1))).toBeCloseTo(64, 6);
    expect(offsetPath(rect(0, 0, 10, 10), -6).subpaths).toHaveLength(0);
    // The hole shrinks when the shape grows.
    expect(area(offsetPath(withHole(), 1))).toBeCloseTo(144 - 4, 6);
  });

  it('strokes open lines', () => {
    const line = polylinePath([{ x: 0, y: 0 }, { x: 10, y: 0 }], false);
    expect(area(offsetPath(line, 0.5))).toBeCloseTo(11, 6);
  });

  it('simplifies to fewer nodes', () => {
    const pts = Array.from({ length: 50 }, (_, i) => ({ x: i, y: Math.sin(i) * 0.01 }));
    const p = simplifyPath(polylinePath(pts, false), 0.1);
    expect(nodeCount(p)).toBe(2);
  });

  it('breaks apart islands with their own holes', () => {
    const path: Path = { subpaths: [...withHole().subpaths, ...rect(20, 0, 30, 10).subpaths, ...polylinePath([{ x: 0, y: 20 }, { x: 5, y: 20 }], false).subpaths] };
    const parts = breakApartPath(path);
    expect(parts).toHaveLength(3);
    expect(parts[0].subpaths).toHaveLength(2);
    expect(area(parts[0])).toBeCloseTo(84, 6);
    expect(parts[2].subpaths[0].closed).toBe(false);
  });

  it('divides overlaps, front on top', () => {
    const [back, front] = dividePaths([rect(0, 0, 10, 10), rect(5, 0, 15, 10)], 0);
    expect(area(back)).toBeCloseTo(50, 6);
    expect(area(front)).toBeCloseTo(100, 6);
    const [back2] = dividePaths([rect(0, 0, 10, 10), rect(5, 0, 15, 10)], 1);
    expect(area(back2)).toBeCloseTo(60, 4);
  });

  it('cuts with a knife', () => {
    const pieces = knifePath(rect(0, 0, 10, 10), [{ x: 5, y: -5 }, { x: 5, y: 15 }], 0);
    expect(pieces).toHaveLength(2);
    expect(pieces.map(area).sort((x, y) => x - y)).toEqual([expect.closeTo(50, 6), expect.closeTo(50, 6)]);
    const lap = knifePath(rect(0, 0, 10, 10), [{ x: 5, y: -5 }, { x: 5, y: 15 }], 1);
    expect(lap.map(area).reduce((s, v) => s + v, 0)).toBeCloseTo(110, 4);
    const open = knifePath(polylinePath([{ x: 0, y: 0 }, { x: 10, y: 0 }], false), [{ x: 5, y: -5 }, { x: 5, y: 5 }], 0);
    expect(open).toHaveLength(2);
  });
});
