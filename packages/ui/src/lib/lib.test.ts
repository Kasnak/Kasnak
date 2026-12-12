import { describe, expect, it } from 'vitest';
import {
  applyAffine,
  boundsOfPoints,
  constrain45,
  distToPolyline,
  invert,
  multiply,
  normalizeDeg,
  pointInPolygon,
  rotation,
  scaling,
  transformRect,
  translation,
  unionRects,
  affineRotationDeg,
} from './geometry';
import { flattenPath, isClosedPath, pathToSvg, polylinePath, polylinesToSvg, splitCubic, cubicAt, type Cubic } from './bezier';
import { borderRing, dragBox, ellipsePath, heartPath, offsetClosedPolyline, polygonPath, rectanglePath, starPath } from './shapes';
import { dedupe, freehandToPath, simplifyRdp, smoothPath } from './simplify';
import { fitRect, gridSteps, isMouseWheel, panBy, PX_PER_MM, screenToWorld, worldToScreen, zoomAt, zoomPercent } from './view';
import { concatBuffers, decodeBuffer, encodeBuffer, positionAt, stitchesBefore, transformBuffer } from './stitchBuffer';
import { baseName, extension, safeFileStem, splitDuration, errorMessage } from './format';

const close = (a: number, b: number, eps = 1e-6) => expect(Math.abs(a - b)).toBeLessThan(eps);

describe('geometry', () => {
  it('multiplies, applies and inverts affine matrices', () => {
    const m = multiply(translation(10, 5), scaling(2, 3));
    const p = applyAffine(m, { x: 1, y: 1 });
    expect(p).toEqual({ x: 12, y: 8 });
    const inv = invert(m)!;
    const q = applyAffine(inv, p);
    close(q.x, 1);
    close(q.y, 1);
    expect(invert([0, 0, 0, 0, 0, 0])).toBeNull();
  });

  it('rotates around an origin (clockwise on screen, Y down)', () => {
    const r = rotation(90, { x: 10, y: 10 });
    const p = applyAffine(r, { x: 20, y: 10 });
    close(p.x, 10);
    close(p.y, 20);
    close(affineRotationDeg(r), 90);
    close(normalizeDeg(270), -90);
    close(normalizeDeg(-180), 180);
  });

  it('scales around an origin', () => {
    const p = applyAffine(scaling(2, 2, { x: 5, y: 5 }), { x: 6, y: 7 });
    expect(p).toEqual({ x: 7, y: 9 });
  });

  it('computes bounds and unions', () => {
    expect(boundsOfPoints([])).toBeNull();
    const u = unionRects([
      { min: { x: 0, y: 0 }, max: { x: 1, y: 1 } },
      { min: { x: -2, y: 0.5 }, max: { x: 0.5, y: 3 } },
    ])!;
    expect(u).toEqual({ min: { x: -2, y: 0 }, max: { x: 1, y: 3 } });
    const t = transformRect(rotation(90), { min: { x: 0, y: 0 }, max: { x: 2, y: 1 } });
    close(t.min.x, -1);
    close(t.max.y, 2);
  });

  it('tests points against polygons and polylines', () => {
    const sq = [
      { x: 0, y: 0 },
      { x: 10, y: 0 },
      { x: 10, y: 10 },
      { x: 0, y: 10 },
    ];
    expect(pointInPolygon({ x: 5, y: 5 }, sq)).toBe(true);
    expect(pointInPolygon({ x: 15, y: 5 }, sq)).toBe(false);
    close(distToPolyline({ x: 5, y: -2 }, { points: sq, closed: true }), 2);
    close(distToPolyline({ x: -3, y: 5 }, { points: sq, closed: false }), Math.hypot(3, 5));
  });

  it('constrains to 45° steps', () => {
    const p = constrain45({ x: 0, y: 0 }, { x: 10, y: 1 });
    close(p.y, 0, 1e-9);
  });
});

describe('bezier', () => {
  it('flattens straight polylines exactly', () => {
    const p = polylinePath(
      [
        { x: 0, y: 0 },
        { x: 10, y: 0 },
        { x: 10, y: 5 },
      ],
      true,
    );
    const [l] = flattenPath(p);
    expect(l.closed).toBe(true);
    expect(l.points).toHaveLength(3);
    expect(isClosedPath(p)).toBe(true);
    expect(pathToSvg(p)).toBe('M0.000 0.000L10.000 0.000L10.000 5.000L0.000 0.000Z');
  });

  it('flattens an ellipse within tolerance of the true circle', () => {
    const [l] = flattenPath(ellipsePath({ x: -10, y: -10 }, { x: 10, y: 10 }), 0.01);
    expect(l.points.length).toBeGreaterThan(16);
    for (const p of l.points) close(Math.hypot(p.x, p.y), 10, 0.03);
  });

  it('splits cubics consistently', () => {
    const c = [
      { x: 0, y: 0 },
      { x: 0, y: 10 },
      { x: 10, y: 10 },
      { x: 10, y: 0 },
    ] as Cubic;
    const [a, b] = splitCubic(c, 0.3);
    const m = cubicAt(c, 0.3);
    close(a[3].x, m.x);
    close(b[0].y, m.y);
    close(cubicAt(b, 0.5).x, cubicAt(c, 0.65).x);
  });

  it('writes polylines as SVG', () => {
    expect(polylinesToSvg([{ points: [{ x: 1, y: 2 }, { x: 3, y: 4 }], closed: false }])).toBe('M1.000 2.000L3.000 4.000');
  });
});

describe('shapes', () => {
  it('builds rectangles (sharp and rounded)', () => {
    const r = rectanglePath({ x: 10, y: 10 }, { x: 0, y: 0 });
    expect(r.subpaths[0].nodes.map((n) => n.p)).toEqual([
      { x: 0, y: 0 },
      { x: 10, y: 0 },
      { x: 10, y: 10 },
      { x: 0, y: 10 },
    ]);
    const rr = rectanglePath({ x: 0, y: 0 }, { x: 20, y: 10 }, 3);
    expect(rr.subpaths[0].nodes).toHaveLength(8);
    const b = boundsOfPoints(flattenPath(rr)[0].points)!;
    close(b.max.x, 20, 0.05);
  });

  it('builds polygons and stars', () => {
    expect(polygonPath({ x: -5, y: -5 }, { x: 5, y: 5 }, 6).subpaths[0].nodes).toHaveLength(6);
    const s = starPath({ x: -5, y: -5 }, { x: 5, y: 5 }, 5, 0.5);
    expect(s.subpaths[0].nodes).toHaveLength(10);
    close(s.subpaths[0].nodes[0].p.y, -5);
  });

  it('offsets closed polylines outward and inward regardless of orientation', () => {
    const sq = [
      { x: 0, y: 0 },
      { x: 10, y: 0 },
      { x: 10, y: 10 },
      { x: 0, y: 10 },
    ];
    for (const pts of [sq, sq.slice().reverse()]) {
      const out = boundsOfPoints(offsetClosedPolyline(pts, 1))!;
      expect(out).toEqual({ min: { x: -1, y: -1 }, max: { x: 11, y: 11 } });
      const inn = boundsOfPoints(offsetClosedPolyline(pts, -1))!;
      expect(inn).toEqual({ min: { x: 1, y: 1 }, max: { x: 9, y: 9 } });
    }
  });

  it('builds satin border rings (outer + hole)', () => {
    const ring = borderRing(ellipsePath({ x: -20, y: -20 }, { x: 20, y: 20 }), 4);
    expect(ring.subpaths).toHaveLength(2);
    expect(ring.subpaths.every((s) => s.closed)).toBe(true);
    const [outer, inner] = flattenPath(ring);
    for (const p of outer.points) close(Math.hypot(p.x, p.y), 22, 0.1);
    for (const p of inner.points) close(Math.hypot(p.x, p.y), 18, 0.1);
    expect(borderRing(heartPath({ x: 0, y: 0 }, 40), 3).subpaths).toHaveLength(2);
  });

  it('constrains drag boxes', () => {
    const [a, b] = dragBox({ x: 0, y: 0 }, { x: 10, y: 4 }, true, false);
    expect(a).toEqual({ x: 0, y: 0 });
    expect(b).toEqual({ x: 10, y: 10 });
    const [c, d] = dragBox({ x: 0, y: 0 }, { x: 3, y: 2 }, false, true);
    expect(c).toEqual({ x: -3, y: -2 });
    expect(d).toEqual({ x: 3, y: 2 });
  });
});

describe('freehand', () => {
  it('simplifies collinear points away', () => {
    const pts = Array.from({ length: 50 }, (_, i) => ({ x: i, y: 0 }));
    expect(simplifyRdp(pts, 0.1)).toEqual([pts[0], pts[49]]);
    expect(dedupe([{ x: 0, y: 0 }, { x: 0.01, y: 0 }, { x: 1, y: 0 }], 0.1)).toHaveLength(2);
  });

  it('keeps corners and smooths curves', () => {
    const p = smoothPath(
      [
        { x: 0, y: 0 },
        { x: 10, y: 1 },
        { x: 20, y: 0 },
        { x: 20, y: 20 },
      ],
      false,
    );
    const nodes = p.subpaths[0].nodes;
    expect(nodes[0].kind).toBe('corner');
    expect(nodes[1].kind).toBe('smooth');
    expect(nodes[2].kind).toBe('corner'); // 90° turn
  });

  it('closes strokes that end near the start', () => {
    const circle = Array.from({ length: 60 }, (_, i) => ({ x: Math.cos((i / 60) * 6.2) * 20, y: Math.sin((i / 60) * 6.2) * 20 }));
    const p = freehandToPath(circle, 0.3, 4)!;
    expect(p.subpaths[0].closed).toBe(true);
    expect(p.subpaths[0].nodes.every((n) => n.kind === 'smooth' && n.h_in && n.h_out)).toBe(true); // curves, not straight segments
    const open = freehandToPath(circle.slice(0, 30), 0.3, 4)!;
    expect(open.subpaths[0].closed).toBe(false);
    expect(freehandToPath([{ x: 0, y: 0 }], 0.3, 4)).toBeNull();
  });
});

describe('view', () => {
  const size = { width: 800, height: 600 };
  it('round-trips screen and world coordinates', () => {
    const v = { centerX: 10, centerY: -5, zoom: 4 };
    const s = worldToScreen(v, size, { x: 12, y: 0 });
    expect(s).toEqual({ x: 408, y: 320 });
    expect(screenToWorld(v, size, s)).toEqual({ x: 12, y: 0 });
  });

  it('zooms around the cursor', () => {
    const v = { centerX: 0, centerY: 0, zoom: 2 };
    const cursor = { x: 100, y: 50 };
    const before = screenToWorld(v, size, cursor);
    const z = zoomAt(v, size, cursor, 2);
    const after = screenToWorld(z, size, cursor);
    close(after.x, before.x);
    close(after.y, before.y);
    expect(z.zoom).toBe(4);
    expect(panBy(v, 20, 0).centerX).toBe(-10);
  });

  it('fits rectangles and reports zoom percent', () => {
    const v = fitRect({ min: { x: -50, y: -25 }, max: { x: 50, y: 25 } }, size, 0);
    expect(v.zoom).toBe(8);
    expect(v.centerX).toBe(0);
    close(zoomPercent({ centerX: 0, centerY: 0, zoom: PX_PER_MM }), 100);
  });

  it('picks adaptive grid steps', () => {
    expect(gridSteps(4, 10)).toEqual({ minor: 5, major: 10 });
    expect(gridSteps(20, 10)).toEqual({ minor: 0.5, major: 1 });
    expect(gridSteps(1, 10)).toEqual({ minor: 10, major: 100 });
  });

  it('tells mouse wheels from trackpads', () => {
    expect(isMouseWheel({ deltaX: 0, deltaY: 100, deltaMode: 0 })).toBe(true);
    expect(isMouseWheel({ deltaX: 0, deltaY: 3, deltaMode: 1 })).toBe(true);
    expect(isMouseWheel({ deltaX: 2.5, deltaY: 7.25, deltaMode: 0 })).toBe(false);
  });
});

describe('stitch buffer', () => {
  it('encodes, decodes, transforms and concatenates', () => {
    const buf = encodeBuffer([
      { x: 1, y: 2, kind: 1, block: 0 },
      { x: 3, y: 4, kind: 0, block: 0 },
      { x: 5, y: 6, kind: 0, block: 2 },
    ]);
    expect(buf.byteLength).toBe(36);
    const d = decodeBuffer(buf);
    expect(d.count).toBe(3);
    expect(Array.from(d.kind)).toEqual([1, 0, 0]);
    expect(Array.from(d.block)).toEqual([0, 0, 2]);
    expect(stitchesBefore(d, 3)).toBe(2);
    expect(positionAt(d, 2)).toEqual({ x: 3, y: 4 });
    expect(positionAt(d, 0)).toBeNull();
    const moved = decodeBuffer(transformBuffer(buf, translation(10, 0)));
    expect(moved.x[0]).toBe(11);
    expect(decodeBuffer(concatBuffers([buf, buf])).count).toBe(6);
  });
});

describe('format', () => {
  it('handles file names and durations', () => {
    expect(baseName('C:\\x\\flower.dst')).toBe('flower');
    expect(extension('a/b/Logo.SVG')).toBe('svg');
    expect(safeFileStem('  a<b>:c  ', 'x')).toBe('abc');
    expect(safeFileStem('', 'fallback')).toBe('fallback');
    expect(splitDuration(3725)).toEqual({ h: 1, m: 2, s: 5 });
    expect(errorMessage(new Error('boom'))).toBe('boom');
    expect(errorMessage({ message: 'x' })).toBe('x');
  });
});
