// Shape builders for the engine test bench (design coordinates: mm, Y down, origin = hoop centre).

import {
  defaultStitch,
  defaultTextSpec,
  newObject,
  type Affine,
  type KObject,
  type Path,
  type PathNode,
  type Point,
} from '@kasnak/engine-api';

const corner = (x: number, y: number): PathNode => ({ p: { x, y }, kind: 'corner' });

export function rectPath(x: number, y: number, w: number, h: number): Path {
  return { subpaths: [{ closed: true, nodes: [corner(x, y), corner(x + w, y), corner(x + w, y + h), corner(x, y + h)] }] };
}

/** Ellipse as four cubic Béziers (clockwise on screen). */
export function ellipsePath(cx: number, cy: number, rx: number, ry: number): Path {
  const k = 0.5522847498;
  const node = (x: number, y: number, hin: Point, hout: Point): PathNode => ({
    p: { x, y },
    h_in: hin,
    h_out: hout,
    kind: 'symmetric',
  });
  return {
    subpaths: [
      {
        closed: true,
        nodes: [
          node(cx + rx, cy, { x: cx + rx, y: cy - k * ry }, { x: cx + rx, y: cy + k * ry }),
          node(cx, cy + ry, { x: cx + k * rx, y: cy + ry }, { x: cx - k * rx, y: cy + ry }),
          node(cx - rx, cy, { x: cx - rx, y: cy + k * ry }, { x: cx - rx, y: cy - k * ry }),
          node(cx, cy - ry, { x: cx - k * rx, y: cy - ry }, { x: cx + k * rx, y: cy - ry }),
        ],
      },
    ],
  };
}

export function polylinePath(points: Point[], closed: boolean): Path {
  return { subpaths: [{ closed, nodes: points.map((p) => corner(p.x, p.y)) }] };
}

export function starPoints(cx: number, cy: number, outer: number, inner: number, n: number): Point[] {
  const pts: Point[] = [];
  for (let i = 0; i < n * 2; i++) {
    const r = i % 2 === 0 ? outer : inner;
    const a = -Math.PI / 2 + (i * Math.PI) / n;
    pts.push({ x: cx + r * Math.cos(a), y: cy + r * Math.sin(a) });
  }
  return pts;
}

export function wavePoints(x0: number, y0: number, length: number, amplitude: number, steps = 24): Point[] {
  const pts: Point[] = [];
  for (let i = 0; i <= steps; i++) {
    const t = i / steps;
    pts.push({ x: x0 + t * length, y: y0 + amplitude * Math.sin(t * Math.PI * 2) });
  }
  return pts;
}

export type SampleKind = 'fill-rect' | 'fill-ellipse' | 'satin-line' | 'run-star' | 'text';

export const SAMPLES: { kind: SampleKind; label: string }[] = [
  { kind: 'fill-rect', label: 'Fill square' },
  { kind: 'fill-ellipse', label: 'Fill ellipse' },
  { kind: 'satin-line', label: 'Satin line' },
  { kind: 'run-star', label: 'Run star' },
  { kind: 'text', label: 'Text' },
];

/** Grid slot `i` inside a 100 × 100 mm hoop (centre origin). */
export function slot(i: number): Point {
  const col = i % 3;
  const row = Math.floor(i / 3) % 3;
  return { x: -30 + col * 30, y: -30 + row * 30 };
}

/** A sample object of `kind` centred at `c`. */
export function sampleObject(kind: SampleKind, c: Point, thread: number, n: number): KObject {
  switch (kind) {
    case 'fill-rect':
      return newObject({ type: 'path', path: rectPath(c.x - 10, c.y - 10, 20, 20) }, defaultStitch('fill'), thread, `Square ${n}`);
    case 'fill-ellipse':
      return newObject({ type: 'path', path: ellipsePath(c.x, c.y, 12, 8) }, defaultStitch('fill'), thread, `Ellipse ${n}`);
    case 'satin-line':
      return newObject(
        { type: 'path', path: polylinePath(wavePoints(c.x - 12, c.y, 24, 4), false) },
        defaultStitch('satin'),
        thread,
        `Satin ${n}`,
      );
    case 'run-star':
      return newObject(
        { type: 'path', path: polylinePath(starPoints(c.x, c.y, 12, 5, 5), true) },
        defaultStitch('run'),
        thread,
        `Star ${n}`,
      );
    case 'text': {
      const o = newObject(
        { type: 'text', ...defaultTextSpec(), text: 'Kasnak', height_mm: 8 },
        defaultStitch('satin'),
        thread,
        `Text ${n}`,
      );
      const t: Affine = [1, 0, 0, 1, c.x, c.y];
      return { ...o, transform: t };
    }
  }
}
