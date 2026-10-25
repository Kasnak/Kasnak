// Parametric frames (AR-17, LT-21): every frame is rebuilt for the content it surrounds — the
// border keeps its width (it is never scaled), the gap to the content is exactly the margin, and
// round / diagonal frames fit the content's own outline (not just its box) when points are given.
// Borders are closed paths sewn as satin borders (`centre_line`), so width and stitch type stay
// editable afterwards (switch to running / triple run in the object panel).

import { newId, type KObject, type Path, type PathNode, type Point, type Thread } from '@kasnak/engine-api';
import { idSeq } from './kit/ids';
import { boxToRect, columnShape, makeObject, objectsBox, runStitch, satinLineStitch, satinStitch } from './kit/objects';
import { ellipseSubPath, flattenSubPath, polyPath } from './kit/path';
import { dot } from './kit/shapes';
import { THREADS, plainThread } from './threads';
import { add, dist, mul, polar, pt, rp } from './kit/vec';
import type { BuiltFrame, FrameDef, FrameOptions, FrameStitch } from './types';

// ----- a tiny path builder (lines, circular arcs, cubics) -------------------------------------------------

class PathBuilder {
  private nodes: PathNode[] = [];
  private cur: Point = { x: 0, y: 0 };

  moveTo(p: Point): this {
    this.nodes.push({ p: rp(p), kind: 'corner' });
    this.cur = p;
    return this;
  }

  lineTo(p: Point): this {
    if (dist(p, this.cur) < 1e-6) return this;
    this.nodes.push({ p: rp(p), kind: 'corner' });
    this.cur = p;
    return this;
  }

  cubicTo(c1: Point, c2: Point, p: Point, kind: PathNode['kind'] = 'corner'): this {
    const last = this.nodes[this.nodes.length - 1];
    last.h_out = rp(c1);
    this.nodes.push({ p: rp(p), h_in: rp(c2), kind });
    this.cur = p;
    return this;
  }

  /** Circular arc around `c` from the current point (at angle `a0`) to angle `a1` (degrees). */
  arc(c: Point, r: number, a0: number, a1: number): this {
    const pieces = Math.max(1, Math.ceil(Math.abs(a1 - a0) / 90 - 1e-9));
    const step = (a1 - a0) / pieces;
    const k = (4 / 3) * Math.tan((Math.abs(step) * Math.PI) / 720) * r;
    const sgn = Math.sign(step);
    const tangent = (a: number) => {
      const rad = (a * Math.PI) / 180;
      return { x: -Math.sin(rad) * sgn, y: Math.cos(rad) * sgn };
    };
    for (let i = 0; i < pieces; i++) {
      const s = a0 + step * i;
      const e = s + step;
      const p0 = polar(c, r, s);
      const p1 = polar(c, r, e);
      this.cubicTo(add(p0, mul(tangent(s), k)), add(p1, mul(tangent(e), -k)), p1, 'smooth');
    }
    return this;
  }

  close(): Path {
    const first = this.nodes[0];
    const last = this.nodes[this.nodes.length - 1];
    if (this.nodes.length > 1 && dist(first.p, last.p) < 1e-6) {
      if (last.h_in) first.h_in = last.h_in;
      this.nodes.pop();
    }
    return { subpaths: [{ nodes: this.nodes, closed: true }] };
  }
}

function roundedRect(c: Point, w: number, h: number, r: number): Path {
  const x0 = c.x - w / 2;
  const x1 = c.x + w / 2;
  const y0 = c.y - h / 2;
  const y1 = c.y + h / 2;
  const rr = Math.max(0, Math.min(r, w / 2 - 0.01, h / 2 - 0.01));
  if (rr < 0.05) return polyPath([pt(x0, y0), pt(x1, y0), pt(x1, y1), pt(x0, y1)], true);
  return new PathBuilder()
    .moveTo(pt(x0 + rr, y0))
    .lineTo(pt(x1 - rr, y0))
    .arc(pt(x1 - rr, y0 + rr), rr, -90, 0)
    .lineTo(pt(x1, y1 - rr))
    .arc(pt(x1 - rr, y1 - rr), rr, 0, 90)
    .lineTo(pt(x0 + rr, y1))
    .arc(pt(x0 + rr, y1 - rr), rr, 90, 180)
    .lineTo(pt(x0, y0 + rr))
    .arc(pt(x0 + rr, y0 + rr), rr, 180, 270)
    .close();
}

/** Rectangle whose corners are cut by inward quarter circles of radius `rc` (centred on the corners). */
function notchedRect(c: Point, w: number, h: number, rc: number): Path {
  const x0 = c.x - w / 2;
  const x1 = c.x + w / 2;
  const y0 = c.y - h / 2;
  const y1 = c.y + h / 2;
  return new PathBuilder()
    .moveTo(pt(x0 + rc, y0))
    .lineTo(pt(x1 - rc, y0))
    .arc(pt(x1, y0), rc, 180, 90)
    .lineTo(pt(x1, y1 - rc))
    .arc(pt(x1, y1), rc, 270, 180)
    .lineTo(pt(x0 + rc, y1))
    .arc(pt(x0, y1), rc, 0, -90)
    .lineTo(pt(x0, y0 + rc))
    .arc(pt(x0, y0), rc, 90, 0)
    .close();
}

/** Heater shield around a w × h box: straight top and sides, curved bottom meeting in a point. */
function shieldPath(c: Point, w: number, h: number): Path {
  const x0 = c.x - w / 2;
  const x1 = c.x + w / 2;
  const y0 = c.y - h / 2;
  const y1 = c.y + h / 2;
  const yb = y1 + 0.42 * w;
  return new PathBuilder()
    .moveTo(pt(x0, y0))
    .lineTo(pt(x1, y0))
    .lineTo(pt(x1, y1))
    .cubicTo(pt(x1, y1 + 0.5 * (yb - y1)), pt(c.x + 0.26 * w, yb - 0.16 * w), pt(c.x, yb))
    .cubicTo(pt(c.x - 0.26 * w, yb - 0.16 * w), pt(x0, y1 + 0.5 * (yb - y1)), pt(x0, y1))
    .close();
}

/** Scalloped circle: `n` round bumps of `depth` on a circle of radius `r0` (valleys = corners). */
function scallopPath(c: Point, r0: number, depth: number): Path {
  const n = Math.max(8, Math.round((2 * Math.PI * r0) / 8.5));
  const pts: Point[] = [];
  const per = 8;
  for (let k = 0; k < n; k++) {
    for (let j = 0; j < per; j++) {
      const u = j / per;
      pts.push(polar(c, r0 + depth * Math.sin(Math.PI * u), -90 + (360 * (k + u)) / n));
    }
  }
  return polyPath(pts, true);
}

// ----- fitting ------------------------------------------------------------------------------------------

interface Fit {
  c: Point;
  w: number;
  h: number;
  pts: Point[];
}

function fitOf(o: FrameOptions): Fit {
  const c = o.centre ?? { x: 0, y: 0 };
  const w = Math.max(0.5, o.width);
  const h = Math.max(0.5, o.height);
  const corners = [pt(c.x - w / 2, c.y - h / 2), pt(c.x + w / 2, c.y - h / 2), pt(c.x + w / 2, c.y + h / 2), pt(c.x - w / 2, c.y + h / 2)];
  const pts = o.points && o.points.length ? o.points : corners;
  return { c, w, h, pts };
}

/** Smallest circle radius around `c` holding every point. */
const circleFit = (f: Fit) => Math.max(0.5, ...f.pts.map((p) => dist(p, f.c)));

/** Semi-axes of the smallest ellipse with the box's proportions holding every point. */
function ellipseFit(f: Fit): [number, number] {
  const a0 = f.w / 2;
  const b0 = f.h / 2;
  const k = Math.max(0.01, ...f.pts.map((p) => Math.hypot((p.x - f.c.x) / a0, (p.y - f.c.y) / b0)));
  return [a0 * k, b0 * k];
}

/** Semi-axes of an ellipse whose every point is at least `d` outside the ellipse (a, b). */
function ellipseOffset(a: number, b: number, d: number): [number, number] {
  const inner: Point[] = [];
  for (let i = 0; i < 256; i++) {
    const t = (2 * Math.PI * i) / 256;
    inner.push(pt(a * Math.cos(t), b * Math.sin(t)));
  }
  let s = 1;
  for (let iter = 0; iter < 12; iter++) {
    const A = a + d * s;
    const B = b + d * s;
    let min = Infinity;
    for (let i = 0; i < 64; i++) {
      const t = (2 * Math.PI * i) / 64;
      const p = pt(A * Math.cos(t), B * Math.sin(t));
      for (const q of inner) min = Math.min(min, dist(p, q));
    }
    if (min >= d - 0.02) return [A, B];
    s *= 1 + (d - min) / Math.max(d, 0.1) + 0.02;
  }
  return [a + d * s, b + d * s];
}

/** Half-diagonals of the smallest rhombus with the box's proportions holding every point. */
function diamondFit(f: Fit): [number, number] {
  const a0 = f.w / 2;
  const b0 = f.h / 2;
  const k = Math.max(0.01, ...f.pts.map((p) => Math.abs(p.x - f.c.x) / a0 + Math.abs(p.y - f.c.y) / b0));
  return [a0 * k, b0 * k];
}

// ----- objects ------------------------------------------------------------------------------------------

interface Ctx {
  id: () => string;
  thread: Thread;
}

function borderObject(ctx: Ctx, name: string, path: Path, stitch: FrameStitch, width: number): KObject {
  const st = stitch === 'satin' ? satinLineStitch(width, true) : runStitch(stitch === 'bean' ? 3 : 1);
  return makeObject(ctx.id(), name, 0, { type: 'path', path }, st);
}

/** Distance from the content to the border's centre line. */
function centreOffset(o: FrameOptions, width: number): number {
  const stitch = o.stitch ?? 'satin';
  return Math.max(0, o.margin) + (stitch === 'satin' ? width / 2 : 0.4);
}

function finish(ctx: Ctx, objects: KObject[]): BuiltFrame {
  const box = objectsBox(objects)!;
  return { objects, threads: [ctx.thread], bounds: boxToRect(box) };
}

function context(o: FrameOptions, frameId: string): Ctx {
  return { id: o.idPrefix ? idSeq(`${o.idPrefix}:${frameId}`) : newId, thread: o.thread ? { ...o.thread } : plainThread(THREADS.navy) };
}

const NAMES = {
  frame: 'Frame',
  inner: 'Frame inner line',
  corner: 'Frame corner',
};

function frame(def: Omit<FrameDef, 'build'> & { make(o: FrameOptions, f: Fit, ctx: Ctx, bw: number): KObject[] }): FrameDef {
  return {
    id: def.id,
    name: def.name,
    tags: def.tags,
    border: def.border,
    margin: def.margin,
    sample: def.sample,
    build(o) {
      const ctx = context(o, def.id);
      const bw = Math.max(0.6, Math.min(8, o.border ?? def.border));
      return finish(ctx, def.make(o, fitOf(o), ctx, bw));
    },
  };
}

export const circleFrame = frame({
  id: 'circle',
  name: { en: 'Circle', tr: 'Daire' },
  tags: ['circle', 'round', 'ring', 'daire', 'yuvarlak', 'halka'],
  border: 3,
  margin: 4,
  sample: { width: 36, height: 36 },
  make(o, f, ctx, bw) {
    const r = circleFit(f) + centreOffset(o, bw);
    return [borderObject(ctx, NAMES.frame, { subpaths: [ellipseSubPath(f.c, r, r)] }, o.stitch ?? 'satin', bw)];
  },
});

export const ovalFrame = frame({
  id: 'oval',
  name: { en: 'Oval', tr: 'Oval' },
  tags: ['oval', 'ellipse', 'elips', 'oval'],
  border: 3,
  margin: 4,
  sample: { width: 48, height: 30 },
  make(o, f, ctx, bw) {
    const [a, b] = ellipseFit(f);
    const [A, B] = ellipseOffset(a, b, centreOffset(o, bw));
    return [borderObject(ctx, NAMES.frame, { subpaths: [ellipseSubPath(f.c, A, B)] }, o.stitch ?? 'satin', bw)];
  },
});

export const doubleRingFrame = frame({
  id: 'double-ring',
  name: { en: 'Double ring', tr: 'Çift halka' },
  tags: ['double', 'ring', 'circle', 'badge', 'çift', 'halka', 'daire', 'rozet'],
  border: 3,
  margin: 3.5,
  sample: { width: 36, height: 36 },
  make(o, f, ctx, bw) {
    const stitch = o.stitch ?? 'satin';
    const inside = circleFit(f) + Math.max(0, o.margin);
    const thin = stitch === 'satin' ? 1 : 0;
    const r1 = inside + (stitch === 'satin' ? thin / 2 : 0.4);
    const r2 = inside + thin + 1.6 + (stitch === 'satin' ? bw / 2 : 0.4);
    return [
      borderObject(ctx, NAMES.inner, { subpaths: [ellipseSubPath(f.c, r1, r1)] }, stitch === 'satin' ? 'satin' : stitch, 1),
      borderObject(ctx, NAMES.frame, { subpaths: [ellipseSubPath(f.c, r2, r2)] }, stitch, bw),
    ];
  },
});

export const scallopFrame = frame({
  id: 'scalloped-circle',
  name: { en: 'Scalloped circle', tr: 'Fistolu daire' },
  tags: ['scallop', 'scalloped', 'lace', 'doily', 'circle', 'fisto', 'dantel', 'daire'],
  border: 2.2,
  margin: 4,
  sample: { width: 36, height: 36 },
  make(o, f, ctx, bw) {
    const r0 = circleFit(f) + centreOffset(o, bw);
    return [borderObject(ctx, NAMES.frame, scallopPath(f.c, r0, 2.6), o.stitch ?? 'satin', bw)];
  },
});

export const badgeFrame = frame({
  id: 'rounded-badge',
  name: { en: 'Rounded badge', tr: 'Yuvarlak köşeli rozet' },
  tags: ['badge', 'patch', 'rounded', 'rectangle', 'label', 'rozet', 'arma', 'yama', 'etiket'],
  border: 3,
  margin: 3.5,
  sample: { width: 50, height: 28 },
  make(o, f, ctx, bw) {
    const stitch = o.stitch ?? 'satin';
    const m = Math.max(0, o.margin);
    const thin = stitch === 'satin' ? 1 : 0;
    const d1 = m + (stitch === 'satin' ? thin / 2 : 0.4);
    const d2 = m + thin + 1.4 + (stitch === 'satin' ? bw / 2 : 0.4);
    // corner radius of the inner line; the content's corners must stay d away from the arcs
    const r1 = Math.max(d1, Math.min(12, 0.28 * Math.min(f.w, f.h) + d1));
    const e1 = Math.max(d1, r1 - (r1 - d1) / Math.SQRT2);
    const e2 = e1 + (d2 - d1);
    return [
      borderObject(ctx, NAMES.inner, roundedRect(f.c, f.w + 2 * e1, f.h + 2 * e1, r1), stitch, 1),
      borderObject(ctx, NAMES.frame, roundedRect(f.c, f.w + 2 * e2, f.h + 2 * e2, r1 + (d2 - d1)), stitch, bw),
    ];
  },
});

export const cornersFrame = frame({
  id: 'rectangle-corners',
  name: { en: 'Rectangle with corners', tr: 'Köşeli dikdörtgen' },
  tags: ['rectangle', 'corners', 'notched', 'classic', 'label', 'dikdörtgen', 'köşe', 'klasik', 'etiket'],
  border: 1.8,
  margin: 4,
  sample: { width: 50, height: 30 },
  make(o, f, ctx, bw) {
    const d = centreOffset(o, bw);
    const rc = Math.min(6, 0.16 * Math.min(f.w, f.h) + 1.5 + d * 0.3);
    // the notches (quarter circles around the corners) keep d away from the content's corners
    const e = Math.max(d, (d + rc) / Math.SQRT2);
    const W = f.w + 2 * e;
    const H = f.h + 2 * e;
    const out: KObject[] = [borderObject(ctx, NAMES.frame, notchedRect(f.c, W, H, rc), o.stitch ?? 'satin', bw)];
    const r = Math.min(1.6, rc * 0.32);
    for (const [sx, sy] of [
      [-1, -1],
      [1, -1],
      [1, 1],
      [-1, 1],
    ]) {
      const k = pt(f.c.x + (sx * W) / 2, f.c.y + (sy * H) / 2);
      out.push(makeObject(ctx.id(), NAMES.corner, 0, columnShape(dot(k, r)), satinStitch()));
    }
    return out;
  },
});

export const diamondFrame = frame({
  id: 'diamond',
  name: { en: 'Diamond', tr: 'Baklava' },
  tags: ['diamond', 'rhombus', 'lozenge', 'baklava', 'eşkenar dörtgen', 'karo'],
  border: 2.6,
  margin: 3.5,
  sample: { width: 30, height: 30 },
  make(o, f, ctx, bw) {
    const [A, B] = diamondFit(f);
    const d = centreOffset(o, bw);
    const k = 1 + (d * Math.hypot(A, B)) / (A * B);
    const a = A * k;
    const b = B * k;
    const path = polyPath([pt(f.c.x, f.c.y - b), pt(f.c.x + a, f.c.y), pt(f.c.x, f.c.y + b), pt(f.c.x - a, f.c.y)], true);
    return [borderObject(ctx, NAMES.frame, path, o.stitch ?? 'satin', bw)];
  },
});

export const shieldFrame = frame({
  id: 'shield',
  name: { en: 'Shield', tr: 'Kalkan' },
  tags: ['shield', 'crest', 'heraldic', 'emblem', 'kalkan', 'arma', 'amblem'],
  border: 3,
  margin: 4,
  sample: { width: 36, height: 30 },
  make(o, f, ctx, bw) {
    const d = centreOffset(o, bw);
    return [borderObject(ctx, NAMES.frame, shieldPath(f.c, f.w + 2 * d, f.h + 2 * d), o.stitch ?? 'satin', bw)];
  },
});

/** Every frame in library order. */
export const FRAMES: FrameDef[] = [circleFrame, ovalFrame, doubleRingFrame, scallopFrame, badgeFrame, cornersFrame, diamondFrame, shieldFrame];

export function getFrame(id: string): FrameDef | undefined {
  return FRAMES.find((f) => f.id === id);
}

/** Smallest distance from `p` to a flattened frame outline (tests, UI checks). */
export function distanceToPath(p: Point, path: Path): number {
  let best = Infinity;
  for (const sp of path.subpaths) {
    const pts = flattenSubPath(sp, 24).points;
    const n = pts.length;
    for (let i = 0; i < n; i++) {
      const a = pts[i];
      const b = pts[(i + 1) % n];
      const dx = b.x - a.x;
      const dy = b.y - a.y;
      const l2 = dx * dx + dy * dy;
      const t = l2 > 0 ? Math.max(0, Math.min(1, ((p.x - a.x) * dx + (p.y - a.y) * dy) / l2)) : 0;
      best = Math.min(best, Math.hypot(p.x - (a.x + t * dx), p.y - (a.y + t * dy)));
    }
  }
  return best;
}

