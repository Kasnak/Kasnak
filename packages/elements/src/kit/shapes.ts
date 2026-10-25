// Shape recipes for the artwork: tapered satin columns along a centre line, leaves, petals, satin
// dots and diamonds, stars, spirals and hearts. Everything is generated from a few numbers so the
// artwork is original, small and easy to tune.

import type { Point } from '@kasnak/engine-api';
import { add, dist, lerp, mul, norm, perp, polar, polyLength, resample, sub } from './vec';

/** Two rails running in the same direction plus rungs (pairs of rail nodes) for a satin column. */
export interface ColumnRails {
  a: Point[];
  b: Point[];
  rungs: [Point, Point][];
}

export interface TaperOptions {
  /** Distance between rail nodes (mm). Default 2.4. */
  nodeSpacing?: number;
  /** A rung every n-th rail node (n ≥ 1). Default 2. */
  rungEvery?: number;
}

/**
 * Satin column of varying width along a centre line: `width(s)` gives the column width (mm) at the
 * relative arc length s ∈ [0, 1]. Rail nodes sit every `nodeSpacing` mm; rungs pair rail nodes so
 * stitches stay square to the centre line through tight curls.
 */
export function taper(centre: Point[], width: (s: number) => number, opts: TaperOptions = {}): ColumnRails {
  const total = polyLength(centre);
  const step = Math.min(0.5, total / 40);
  const pts = resample(centre, step);
  const n = pts.length;
  const cum: number[] = [0];
  for (let i = 1; i < n; i++) cum.push(cum[i - 1] + dist(pts[i - 1], pts[i]));
  const L = cum[n - 1] || 1;
  const spacing = opts.nodeSpacing ?? 2.4;
  const every = Math.max(1, Math.round(spacing / step));
  const idx: number[] = [];
  for (let i = 0; i < n - 1; i += every) idx.push(i);
  // avoid a very short last segment
  if (idx.length > 1 && n - 1 - idx[idx.length - 1] < every / 2) idx.pop();
  idx.push(n - 1);
  const a: Point[] = [];
  const b: Point[] = [];
  for (const i of idx) {
    const prev = pts[Math.max(0, i - 2)];
    const next = pts[Math.min(n - 1, i + 2)];
    const nrm = perp(norm(sub(next, prev)));
    const w = Math.max(0.3, width(cum[i] / L)) / 2;
    a.push(add(pts[i], mul(nrm, w)));
    b.push(add(pts[i], mul(nrm, -w)));
  }
  const rungEvery = Math.max(1, opts.rungEvery ?? 2);
  const rungs: [Point, Point][] = [];
  for (let k = 0; k < a.length; k += rungEvery) rungs.push([a[k], b[k]]);
  if ((a.length - 1) % rungEvery !== 0) rungs.push([a[a.length - 1], b[b.length - 1]]);
  return { a, b, rungs };
}

/** Centre line of a gently bent stroke from `p0` to `p1` (`bend` = sideways bulge / length). */
export function bentLine(p0: Point, p1: Point, bend = 0, n = 24): Point[] {
  const d = sub(p1, p0);
  const side = perp(norm(d));
  const L = Math.hypot(d.x, d.y);
  const out: Point[] = [];
  for (let i = 0; i <= n; i++) {
    const t = i / n;
    out.push(add(lerp(p0, p1, t), mul(side, bend * L * Math.sin(Math.PI * t))));
  }
  return out;
}

/** Leaf width profile: pointed at both ends, widest a little before the middle. */
export const leafProfile = (s: number): number => Math.pow(Math.sin(Math.PI * Math.pow(s, 0.82)), 0.85);

/** Satin leaf from `base` to `tip`, `width` at its widest, bent sideways by `bend`. */
export function leaf(base: Point, tip: Point, width: number, bend = 0): ColumnRails {
  const L = dist(base, tip);
  return taper(bentLine(base, tip, bend), (s) => Math.max(0.4, width * leafProfile(s)), { nodeSpacing: Math.max(1.2, L / 7), rungEvery: 1 });
}

/**
 * Veined satin leaf that starts and ends at its base: one column runs up the left half (outline ↔
 * midrib) and back down the right half, so the leaf's stitching returns to the stem — the next leaf
 * is reached by travel hidden under the stem (sewn afterwards) instead of a trim. Rungs slant from
 * the edge towards the base, giving the classic herringbone vein.
 */
export function veinedLeaf(base: Point, tip: Point, width: number, bend = 0): ColumnRails {
  const n = Math.max(6, Math.round(dist(base, tip) / 1.3));
  const axis = bentLine(base, tip, bend, n * 4);
  const pts = resample(axis, polyLength(axis) / n);
  const m = pts.length;
  const half = (i: number) => Math.max(0.12, (width / 2) * leafProfile(i / (m - 1)));
  const normalAt = (i: number) => perp(norm(sub(pts[Math.min(m - 1, i + 1)], pts[Math.max(0, i - 1)])));
  const edgeL: Point[] = [];
  const edgeR: Point[] = [];
  const ribL: Point[] = [];
  const ribR: Point[] = [];
  for (let i = 0; i < m; i++) {
    const nrm = normalAt(i);
    const w = i === m - 1 ? 0 : half(i);
    edgeL.push(add(pts[i], mul(nrm, w)));
    edgeR.push(add(pts[i], mul(nrm, -w)));
    // the midrib, a hair to each side so the two halves never share a needle hole line
    const r = i === m - 1 ? 0 : 0.06;
    ribL.push(add(pts[i], mul(nrm, r)));
    ribR.push(add(pts[i], mul(nrm, -r)));
  }
  const a = [...edgeL, ...edgeR.slice(0, -1).reverse()];
  const b = [...ribL, ...ribR.slice(0, -1).reverse()];
  // herringbone: the edge point pairs with the midrib a little nearer the base
  const lag = Math.max(1, Math.round(m * 0.12));
  const rungs: [Point, Point][] = [];
  for (let i = 1; i < m - 1; i++) rungs.push([edgeL[i], ribL[Math.max(0, i - lag)]]);
  for (let i = m - 2; i >= 1; i--) rungs.push([edgeR[i], ribR[Math.max(0, i - lag)]]);
  return { a, b, rungs: [[a[0], b[0]], ...rungs, [a[a.length - 1], b[b.length - 1]]] };
}

/** Petal width profile: narrow at the base, rounded end. */
export function petalProfile(s: number): number {
  const m = 0.6;
  if (s <= m) return 0.38 + 0.62 * Math.sin((Math.PI / 2) * (s / m));
  const u = (s - m) / (1 - m);
  return Math.sqrt(Math.max(0, 1 - u * u));
}

export function petal(base: Point, tip: Point, width: number, bend = 0): ColumnRails {
  const L = dist(base, tip);
  return taper(bentLine(base, tip, bend), (s) => Math.max(0.5, width * petalProfile(s)), { nodeSpacing: Math.max(1.2, L / 7), rungEvery: 1 });
}

/** Satin dot: two half circles from top to bottom, stitched straight across. */
export function dot(c: Point, r: number): ColumnRails {
  const n = 6;
  const a: Point[] = [];
  const b: Point[] = [];
  for (let i = 0; i <= n; i++) {
    const t = i / n;
    a.push(polar(c, r, -100 - 160 * t)); // left half, top → bottom
    b.push(polar(c, r, -80 + 160 * t)); // right half, top → bottom
  }
  return { a, b, rungs: a.map((p, i) => [p, b[i]] as [Point, Point]) };
}

/** Satin diamond (rhombus) stitched across, `w` × `h`. */
export function diamond(c: Point, w: number, h: number): ColumnRails {
  const top = { x: c.x, y: c.y - h / 2 };
  const bottom = { x: c.x, y: c.y + h / 2 };
  const left = { x: c.x - w / 2, y: c.y };
  const right = { x: c.x + w / 2, y: c.y };
  const nudge = (p: Point, q: Point) => lerp(p, q, 0.06);
  const a = [nudge(top, left), left, nudge(bottom, left)];
  const b = [nudge(top, right), right, nudge(bottom, right)];
  return { a, b, rungs: [[a[0], b[0]], [a[1], b[1]], [a[2], b[2]]] };
}

/** Star outline points (`points` tips), first tip pointing at `rotation` degrees (−90 = up). */
export function starPoints(c: Point, outer: number, inner: number, points = 5, rotation = -90): Point[] {
  const out: Point[] = [];
  for (let i = 0; i < points * 2; i++) out.push(polar(c, i % 2 === 0 ? outer : inner, rotation + (180 / points) * i));
  return out;
}

/** Spiral from radius `r0` at `a0` degrees to radius `r1` at `a1` degrees around `c`. */
export function spiral(c: Point, r0: number, a0: number, r1: number, a1: number, n = 24): Point[] {
  const out: Point[] = [];
  for (let i = 0; i <= n; i++) {
    const t = i / n;
    out.push(polar(c, r0 + (r1 - r0) * t, a0 + (a1 - a0) * t));
  }
  return out;
}

/** Heart outline (closed, clockwise from the top dip), `w` wide, centred on `c`. */
export function heartPoints(c: Point, w: number, n = 28): Point[] {
  // A classic parametric heart; x ∈ [−16, 16], y ∈ [−12, 17] in its own units.
  const k = w / 32;
  const out: Point[] = [];
  for (let i = 0; i < n; i++) {
    const t = (2 * Math.PI * i) / n;
    const x = 16 * Math.pow(Math.sin(t), 3);
    const y = -(13 * Math.cos(t) - 5 * Math.cos(2 * t) - 2 * Math.cos(3 * t) - Math.cos(4 * t));
    out.push({ x: c.x + x * k, y: c.y + (y - 2.4) * k });
  }
  return out;
}

/** Concatenate point runs, dropping a duplicated joint. */
export function join(...runs: Point[][]): Point[] {
  const out: Point[] = [];
  for (const r of runs) {
    for (const p of r) {
      const last = out[out.length - 1];
      if (!last || dist(last, p) > 1e-6) out.push(p);
    }
  }
  return out;
}

/** Mirror points left ↔ right about x = `x0`. */
export const mirrorX = (pts: Point[], x0 = 0): Point[] => pts.map((p) => ({ x: 2 * x0 - p.x, y: p.y }));
