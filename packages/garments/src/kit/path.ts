// Path building (mirrored garment halves, smooth curves, straps) and path flattening (bounds,
// point-in-outline tests). Generated paths only use absolute M, L, Q, C and Z commands.

import { add, cubicAt, dist, lerp, mul, perp, quadAt, sub, unit, type Pt } from './geom';

/** One path segment ending at `to`: a line (no controls), a quadratic (`c1`) or a cubic (`c1`, `c2`). */
export interface Seg {
  to: Pt;
  c1?: Pt;
  c2?: Pt;
}

/** A path piece: a start point plus segments. */
export interface Run {
  start: Pt;
  segs: Seg[];
}

/** Number formatting for SVG output: at most two decimals (0.01 mm), no "-0". */
export function fmt(n: number): string {
  const r = Math.round(n * 100) / 100;
  return Object.is(r, -0) || r === 0 ? '0' : String(r);
}

export const pt = (p: Pt): string => `${fmt(p[0])} ${fmt(p[1])}`;

export const line = (to: Pt): Seg => ({ to });

export function segD(s: Seg): string {
  if (s.c1 && s.c2) return `C${pt(s.c1)} ${pt(s.c2)} ${pt(s.to)}`;
  if (s.c1) return `Q${pt(s.c1)} ${pt(s.to)}`;
  return `L${pt(s.to)}`;
}

export function pathD(start: Pt, segs: readonly Seg[], close = false): string {
  return `M${pt(start)}${segs.map(segD).join('')}${close ? 'Z' : ''}`;
}

export const runD = (r: Run, close = false): string => pathD(r.start, r.segs, close);

/** Polyline / polygon path. */
export function polyD(pts: readonly Pt[], close = false): string {
  if (pts.length === 0) return '';
  return `M${pts.map(pt).join('L')}${close ? 'Z' : ''}`;
}

export const mirrorPt = (p: Pt, cx: number): Pt => [2 * cx - p[0], p[1]];

export function mirrorSeg(s: Seg, cx: number): Seg {
  return {
    to: mirrorPt(s.to, cx),
    c1: s.c1 && mirrorPt(s.c1, cx),
    c2: s.c2 && mirrorPt(s.c2, cx),
  };
}

/** Mirror a run around the vertical line x = cx (same direction of travel). */
export function mirrorRun(r: Run, cx: number): Run {
  return { start: mirrorPt(r.start, cx), segs: r.segs.map((s) => mirrorSeg(s, cx)) };
}

export function translateSeg(s: Seg, dx: number, dy: number): Seg {
  const m = (p: Pt): Pt => [p[0] + dx, p[1] + dy];
  return { to: m(s.to), c1: s.c1 && m(s.c1), c2: s.c2 && m(s.c2) };
}

export function translateRun(r: Run, dx: number, dy: number): Run {
  return { start: [r.start[0] + dx, r.start[1] + dy], segs: r.segs.map((s) => translateSeg(s, dx, dy)) };
}

/** The same curve travelled backwards. */
export function reverseRun(r: Run): Run {
  const pts: Pt[] = [r.start, ...r.segs.map((s) => s.to)];
  const segs: Seg[] = [];
  for (let i = r.segs.length - 1; i >= 0; i--) {
    const s = r.segs[i];
    const to = pts[i];
    if (s.c1 && s.c2) segs.push({ c1: s.c2, c2: s.c1, to });
    else if (s.c1) segs.push({ c1: s.c1, to });
    else segs.push({ to });
  }
  return { start: pts[pts.length - 1], segs };
}

export const endOf = (r: Run): Pt => (r.segs.length ? r.segs[r.segs.length - 1].to : r.start);

/**
 * Closed, left/right symmetric outline. `start` lies on the centre line (top), `segs` trace the
 * right half (x > cx, travelling clockwise on screen) and end on the centre line; the left half is
 * the mirror image travelled back up.
 */
export function symPath(cx: number, start: Pt, segs: readonly Seg[]): string {
  const pts: Pt[] = [start, ...segs.map((s) => s.to)];
  const out: Seg[] = [...segs];
  const end = pts[pts.length - 1];
  const mEnd = mirrorPt(end, cx);
  if (Math.abs(mEnd[0] - end[0]) > 1e-6) out.push(line(mEnd));
  for (let i = segs.length - 1; i >= 0; i--) {
    const s = segs[i];
    const to = mirrorPt(pts[i], cx);
    if (s.c1 && s.c2) out.push({ c1: mirrorPt(s.c2, cx), c2: mirrorPt(s.c1, cx), to });
    else if (s.c1) out.push({ c1: mirrorPt(s.c1, cx), to });
    else out.push({ to });
  }
  return pathD(start, out, true);
}

/** Symmetric open run from the left end to the right end through `right` (the right half, starting on the centre line). */
export function symRun(cx: number, right: Run): Run {
  const left = reverseRun(mirrorRun(right, cx));
  const segs = [...left.segs];
  if (Math.abs(right.start[0] - cx) > 1e-6) segs.push(line(right.start));
  return { start: left.start, segs: [...segs, ...right.segs] };
}

/**
 * A gentle arc-like cubic from `from` to `to`, bulging by about `bulge` mm to the left of the
 * direction of travel (screen coordinates: travelling right, positive bulges up).
 */
export function bend(from: Pt, to: Pt, bulge: number): Seg {
  const c = sub(to, from);
  const n = mul(unit(perp(c)), (bulge * 4) / 3);
  return { c1: add(add(from, mul(c, 1 / 3)), n), c2: add(add(from, mul(c, 2 / 3)), n), to };
}

/** Catmull-Rom spline through `points` as cubic segments (starting at points[0]). */
export function smooth(points: readonly Pt[], closed = false, tension = 1): Seg[] {
  const n = points.length;
  const segs: Seg[] = [];
  const at = (i: number): Pt => {
    if (closed) return points[((i % n) + n) % n];
    return points[Math.max(0, Math.min(n - 1, i))];
  };
  const count = closed ? n : n - 1;
  for (let i = 0; i < count; i++) {
    const p0 = at(i - 1);
    const p1 = at(i);
    const p2 = at(i + 1);
    const p3 = at(i + 2);
    const k = tension / 6;
    segs.push({
      c1: add(p1, mul(sub(p2, p0), k)),
      c2: sub(p2, mul(sub(p3, p1), k)),
      to: p2,
    });
  }
  return segs;
}

export function smoothD(points: readonly Pt[], closed = false, tension = 1): string {
  return pathD(points[0], smooth(points, closed, tension), closed);
}

/** Points along a run (`steps` per curved segment). */
export function sampleRun(r: Run, steps = 16): Pt[] {
  const out: Pt[] = [r.start];
  let cur = r.start;
  for (const s of r.segs) {
    if (s.c1 && s.c2) {
      for (let i = 1; i <= steps; i++) out.push(cubicAt(cur, s.c1, s.c2, s.to, i / steps));
    } else if (s.c1) {
      for (let i = 1; i <= steps; i++) out.push(quadAt(cur, s.c1, s.to, i / steps));
    } else out.push(s.to);
    cur = s.to;
  }
  return out;
}

export function polylineLength(pts: readonly Pt[]): number {
  let l = 0;
  for (let i = 1; i < pts.length; i++) l += dist(pts[i - 1], pts[i]);
  return l;
}

/** `count + 1` points evenly spaced by arc length along a polyline (both ends included). */
export function resample(pts: readonly Pt[], count: number): Pt[] {
  const total = polylineLength(pts);
  const out: Pt[] = [];
  if (pts.length === 0) return out;
  let seg = 1;
  let acc = 0;
  for (let i = 0; i <= count; i++) {
    const target = (total * i) / count;
    while (seg < pts.length - 1 && acc + dist(pts[seg - 1], pts[seg]) < target) {
      acc += dist(pts[seg - 1], pts[seg]);
      seg++;
    }
    const a = pts[seg - 1] ?? pts[0];
    const b = pts[seg] ?? a;
    const l = dist(a, b);
    out.push(l > 1e-9 ? lerp(a, b, Math.min(1, Math.max(0, (target - acc) / l))) : a);
  }
  return out;
}

/** Offset a polyline sideways by `d` mm (positive = left of travel = up when travelling right). */
export function offsetPolyline(pts: readonly Pt[], d: number): Pt[] {
  const n = pts.length;
  return pts.map((p, i) => {
    const a = pts[Math.max(0, i - 1)];
    const b = pts[Math.min(n - 1, i + 1)];
    const nrm = unit(perp(sub(b, a)));
    return add(p, mul(nrm, d));
  });
}

/** Signed area; positive = clockwise on screen (Y down). */
export function signedArea(poly: readonly Pt[]): number {
  let s = 0;
  for (let i = 0; i < poly.length; i++) {
    const a = poly[i];
    const b = poly[(i + 1) % poly.length];
    s += a[0] * b[1] - b[0] * a[1];
  }
  return s / 2;
}

/** Closed outline of a strap / cord of `width` mm following the run (clockwise). */
export function bandPolygon(r: Run, width: number, steps = 20): Pt[] {
  const c = sampleRun(r, steps);
  const left = offsetPolyline(c, width / 2);
  const right = offsetPolyline(c, -width / 2).reverse();
  const poly = [...left, ...right];
  return signedArea(poly) < 0 ? poly.reverse() : poly;
}

export const bandD = (r: Run, width: number, steps = 20): string => polyD(bandPolygon(r, width, steps), true);

// ---------------------------------------------------------------------------------------------
// Flattening (tests, bounds, placement checks)

const TOKEN = /[a-zA-Z]|[-+]?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?/g;

/**
 * Flatten an SVG path into polygons (one per subpath). Supports M L H V C S Q T Z in absolute and
 * relative form; arcs are not used by this package and are rejected.
 */
export function flattenPath(d: string, steps = 16): Pt[][] {
  const tokens = d.match(TOKEN) ?? [];
  const polys: Pt[][] = [];
  let poly: Pt[] | null = null;
  let i = 0;
  let cmd = '';
  let x = 0;
  let y = 0;
  let sx = 0;
  let sy = 0;
  let lastC: Pt | null = null;
  let lastQ: Pt | null = null;
  const isCmd = (t: string): boolean => /^[a-zA-Z]$/.test(t);
  const num = (): number => {
    const t = tokens[i++];
    if (t === undefined || isCmd(t)) throw new Error(`flattenPath: number expected in "${d.slice(0, 40)}…"`);
    return Number(t);
  };
  const ensure = (): Pt[] => {
    if (!poly) {
      poly = [[x, y]];
      polys.push(poly);
    }
    return poly;
  };
  while (i < tokens.length) {
    if (isCmd(tokens[i])) cmd = tokens[i++];
    else if (!cmd) throw new Error('flattenPath: path must start with a command');
    const rel = cmd !== cmd.toUpperCase();
    const ox = rel ? x : 0;
    const oy = rel ? y : 0;
    switch (cmd.toUpperCase()) {
      case 'M': {
        x = num() + ox;
        y = num() + oy;
        sx = x;
        sy = y;
        poly = [[x, y]];
        polys.push(poly);
        cmd = rel ? 'l' : 'L';
        lastC = lastQ = null;
        break;
      }
      case 'L': {
        x = num() + ox;
        y = num() + oy;
        ensure().push([x, y]);
        lastC = lastQ = null;
        break;
      }
      case 'H': {
        x = num() + ox;
        ensure().push([x, y]);
        lastC = lastQ = null;
        break;
      }
      case 'V': {
        y = num() + oy;
        ensure().push([x, y]);
        lastC = lastQ = null;
        break;
      }
      case 'C':
      case 'S': {
        const p0: Pt = [x, y];
        let c1: Pt;
        if (cmd.toUpperCase() === 'C') c1 = [num() + ox, num() + oy];
        else c1 = lastC ? [2 * x - lastC[0], 2 * y - lastC[1]] : p0;
        const c2: Pt = [num() + ox, num() + oy];
        const p3: Pt = [num() + ox, num() + oy];
        const target = ensure();
        for (let k = 1; k <= steps; k++) target.push(cubicAt(p0, c1, c2, p3, k / steps));
        [x, y] = p3;
        lastC = c2;
        lastQ = null;
        break;
      }
      case 'Q':
      case 'T': {
        const p0: Pt = [x, y];
        let c: Pt;
        if (cmd.toUpperCase() === 'Q') c = [num() + ox, num() + oy];
        else c = lastQ ? [2 * x - lastQ[0], 2 * y - lastQ[1]] : p0;
        const p2: Pt = [num() + ox, num() + oy];
        const target = ensure();
        for (let k = 1; k <= steps; k++) target.push(quadAt(p0, c, p2, k / steps));
        [x, y] = p2;
        lastQ = c;
        lastC = null;
        break;
      }
      case 'Z': {
        x = sx;
        y = sy;
        poly = null;
        cmd = '';
        lastC = lastQ = null;
        break;
      }
      default:
        throw new Error(`flattenPath: unsupported command "${cmd}"`);
    }
  }
  return polys;
}

/** Even-odd point-in-polygon test. */
export function pointInPolygon(p: Pt, poly: readonly Pt[]): boolean {
  let inside = false;
  for (let i = 0, j = poly.length - 1; i < poly.length; j = i++) {
    const a = poly[i];
    const b = poly[j];
    if (a[1] > p[1] !== b[1] > p[1] && p[0] < ((b[0] - a[0]) * (p[1] - a[1])) / (b[1] - a[1]) + a[0]) inside = !inside;
  }
  return inside;
}

/** Inside the union of the outline's subpaths. */
export function insideOutline(p: Pt, polys: readonly (readonly Pt[])[]): boolean {
  return polys.some((poly) => pointInPolygon(p, poly));
}

export interface Box {
  minX: number;
  minY: number;
  maxX: number;
  maxY: number;
}

export function boundsOf(polys: readonly (readonly Pt[])[]): Box {
  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;
  for (const poly of polys)
    for (const [px, py] of poly) {
      if (px < minX) minX = px;
      if (py < minY) minY = py;
      if (px > maxX) maxX = px;
      if (py > maxY) maxY = py;
    }
  const r = (n: number): number => Math.round(n * 100) / 100;
  return { minX: r(minX), minY: r(minY), maxX: r(maxX), maxY: r(maxY) };
}
