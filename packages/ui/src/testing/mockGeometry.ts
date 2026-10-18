// Small polygon geometry for the mock engine's `GeometryApi` (D-46): even-odd booleans by edge
// splitting + classification, mitred offsets, stroke outlines, RDP simplify, islands (break
// apart), divide and knife. Correct for the simple shapes used in tests and the dev harness; the
// real engine (`kasnak-engine::shaping`) is the reference. Results use corner nodes only, like
// the engine (except `breakApart`, which keeps the original subpaths).

import type { BoolOp, Path, Point, SubPath } from '@kasnak/engine-api';
import { flattenPath, flattenSubPath, polylinePath } from '../lib/bezier';
import { distToPolyline, pointInPolygon } from '../lib/geometry';
import { offsetClosedPolyline } from '../lib/shapes';
import { simplifyRdp } from '../lib/simplify';

/** A closed ring: the first point is not repeated. */
export type Ring = Point[];

const FLATTEN = 0.05;

const key = (p: Point) => `${Math.round(p.x * 1e6)}:${Math.round(p.y * 1e6)}`;

/** Twice the signed area in math orientation (> 0 = counter-clockwise with Y up). */
function area2(r: Ring): number {
  let a = 0;
  for (let i = 0; i < r.length; i++) {
    const p = r[i];
    const q = r[(i + 1) % r.length];
    a += p.x * q.y - q.x * p.y;
  }
  return a;
}

export function ringArea(r: Ring): number {
  return Math.abs(area2(r)) / 2;
}

/** Area covered by `rings` with the even-odd rule (outer areas minus holes). */
export function ringsArea(rings: Ring[]): number {
  const depth = ringDepths(rings);
  return rings.reduce((s, r, i) => s + (depth[i] % 2 === 0 ? 1 : -1) * ringArea(r), 0);
}

function dedupeRing(points: Point[]): Ring {
  const out: Point[] = [];
  for (const p of points) if (!out.length || key(out[out.length - 1]) !== key(p)) out.push(p);
  while (out.length > 1 && key(out[0]) === key(out[out.length - 1])) out.pop();
  return out;
}

/** Remove points on a straight line between their neighbours. */
function cleanRing(r: Ring): Ring {
  let pts = dedupeRing(r);
  let changed = true;
  while (changed && pts.length > 3) {
    changed = false;
    for (let i = 0; i < pts.length; i++) {
      const a = pts[(i - 1 + pts.length) % pts.length];
      const b = pts[i];
      const c = pts[(i + 1) % pts.length];
      const cross = (b.x - a.x) * (c.y - b.y) - (b.y - a.y) * (c.x - b.x);
      const scale = Math.hypot(b.x - a.x, b.y - a.y) * Math.hypot(c.x - b.x, c.y - b.y);
      if (Math.abs(cross) <= 1e-9 * Math.max(scale, 1e-12)) {
        pts = pts.filter((_, k) => k !== i);
        changed = true;
        break;
      }
    }
  }
  return pts;
}

/** Closed subpaths of `path` as flattened rings. */
export function ringsOf(path: Path, tolerance = FLATTEN): Ring[] {
  return flattenPath(path, tolerance)
    .filter((l) => l.closed && l.points.length >= 3)
    .map((l) => dedupeRing(l.points))
    .filter((r) => r.length >= 3);
}

/** A path of straight closed subpaths. */
export function pathOfRings(rings: Ring[]): Path {
  return { subpaths: rings.filter((r) => r.length >= 3).map((r) => polylinePath(r, true).subpaths[0]) };
}

function samplePoint(r: Ring): Point {
  const a = r[0];
  const b = r[1 % r.length];
  return { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 };
}

/** Even-odd nesting depth of each ring (0 = outer outline, 1 = hole, 2 = island in a hole…). */
export function ringDepths(rings: Ring[]): number[] {
  return rings.map((r, i) => {
    const p = samplePoint(r);
    let d = 0;
    rings.forEach((o, j) => {
      if (j !== i && pointInPolygon(p, o)) d++;
    });
    return d;
  });
}

/** Outer rings counter-clockwise, holes clockwise: the area is always on the left of an edge. */
function orient(rings: Ring[]): Ring[] {
  const depth = ringDepths(rings);
  return rings.map((r, i) => {
    const want = depth[i] % 2 === 0 ? 1 : -1;
    return Math.sign(area2(r)) === want ? r : r.slice().reverse();
  });
}

function insideRings(p: Point, rings: Ring[]): boolean {
  let n = 0;
  for (const r of rings) if (pointInPolygon(p, r)) n++;
  return n % 2 === 1;
}

interface Edge {
  a: Point;
  b: Point;
}

function edgesOf(rings: Ring[]): Edge[] {
  return rings.flatMap((r) => r.map((a, i) => ({ a, b: r[(i + 1) % r.length] })));
}

/** Split points of edge p→p2 against q→q2 ({ t on p, u on q, point }). */
function crossings(p: Point, p2: Point, q: Point, q2: Point): { t: number; u: number; pt: Point }[] {
  const r = { x: p2.x - p.x, y: p2.y - p.y };
  const s = { x: q2.x - q.x, y: q2.y - q.y };
  const rl = Math.hypot(r.x, r.y);
  const sl = Math.hypot(s.x, s.y);
  if (rl < 1e-12 || sl < 1e-12) return [];
  const denom = r.x * s.y - r.y * s.x;
  const qp = { x: q.x - p.x, y: q.y - p.y };
  const eps = 1e-9;
  if (Math.abs(denom) <= 1e-10 * rl * sl) {
    // Parallel: only collinear overlaps matter.
    const off = (qp.x * r.y - qp.y * r.x) / rl;
    if (Math.abs(off) > 1e-7) return [];
    const rr = r.x * r.x + r.y * r.y;
    const t0 = (qp.x * r.x + qp.y * r.y) / rr;
    const t1 = ((q2.x - p.x) * r.x + (q2.y - p.y) * r.y) / rr;
    const lo = Math.max(0, Math.min(t0, t1));
    const hi = Math.min(1, Math.max(t0, t1));
    if (hi - lo <= eps) return [];
    const ss = s.x * s.x + s.y * s.y;
    const at = (t: number) => {
      const pt = t <= eps ? p : t >= 1 - eps ? p2 : Math.abs(t - t0) <= eps ? q : Math.abs(t - t1) <= eps ? q2 : { x: p.x + r.x * t, y: p.y + r.y * t };
      return { t, u: ((pt.x - q.x) * s.x + (pt.y - q.y) * s.y) / ss, pt };
    };
    return [at(lo), at(hi)];
  }
  const t = (qp.x * s.y - qp.y * s.x) / denom;
  const u = (qp.x * r.y - qp.y * r.x) / denom;
  if (t < -eps || t > 1 + eps || u < -eps || u > 1 + eps) return [];
  const pt = u <= eps ? q : u >= 1 - eps ? q2 : t <= eps ? p : t >= 1 - eps ? p2 : { x: p.x + r.x * t, y: p.y + r.y * t };
  return [{ t, u, pt }];
}

/** Split every edge of A at its crossings with B and vice versa. */
function splitEdges(A: Edge[], B: Edge[]): [Edge[], Edge[]] {
  const ca: { t: number; pt: Point }[][] = A.map(() => []);
  const cb: { t: number; pt: Point }[][] = B.map(() => []);
  A.forEach((ea, i) =>
    B.forEach((eb, j) => {
      for (const x of crossings(ea.a, ea.b, eb.a, eb.b)) {
        ca[i].push({ t: x.t, pt: x.pt });
        cb[j].push({ t: x.u, pt: x.pt });
      }
    }),
  );
  const cut = (edges: Edge[], cuts: { t: number; pt: Point }[][]) =>
    edges.flatMap((e, i) => {
      const pts = cuts[i].filter((c) => c.t > 1e-9 && c.t < 1 - 1e-9).sort((x, y) => x.t - y.t);
      const chain = [e.a, ...pts.map((c) => c.pt), e.b];
      const out: Edge[] = [];
      for (let k = 1; k < chain.length; k++) if (key(chain[k - 1]) !== key(chain[k])) out.push({ a: chain[k - 1], b: chain[k] });
      return out;
    });
  return [cut(A, ca), cut(B, cb)];
}

type Class = 'in' | 'out' | 'same' | 'opposite';

function classify(edges: Edge[], other: Edge[], otherRings: Ring[]): Class[] {
  const keys = new Set(other.map((e) => `${key(e.a)}|${key(e.b)}`));
  return edges.map((e) => {
    if (keys.has(`${key(e.a)}|${key(e.b)}`)) return 'same';
    if (keys.has(`${key(e.b)}|${key(e.a)}`)) return 'opposite';
    const m = { x: (e.a.x + e.b.x) / 2, y: (e.a.y + e.b.y) / 2 };
    return insideRings(m, otherRings) ? 'in' : 'out';
  });
}

/** Join directed edges into closed rings. */
function link(edges: Edge[]): Ring[] {
  const from = new Map<string, number[]>();
  edges.forEach((e, i) => {
    const k = key(e.a);
    const l = from.get(k);
    if (l) l.push(i);
    else from.set(k, [i]);
  });
  const used = new Uint8Array(edges.length);
  const rings: Ring[] = [];
  for (let i = 0; i < edges.length; i++) {
    if (used[i]) continue;
    const ring: Point[] = [];
    let cur = i;
    let closed = false;
    for (let steps = 0; steps <= edges.length; steps++) {
      used[cur] = 1;
      ring.push(edges[cur].a);
      const end = key(edges[cur].b);
      if (end === key(edges[i].a)) {
        closed = true;
        break;
      }
      const next = (from.get(end) ?? []).find((j) => !used[j]);
      if (next === undefined) break;
      cur = next;
    }
    if (closed) {
      const r = cleanRing(ring);
      if (r.length >= 3 && ringArea(r) > 1e-9) rings.push(r);
    }
  }
  return rings;
}

/** Boolean operation on two ring sets (even-odd areas). */
export function booleanRings(op: BoolOp, a: Ring[], b: Ring[]): Ring[] {
  if (op === 'xor') return [...booleanRings('subtract', a, b), ...booleanRings('subtract', b, a)];
  const A = orient(a);
  const B = orient(b);
  if (!B.length) return op === 'intersect' ? [] : A.map(cleanRing);
  if (!A.length) return op === 'union' ? B.map(cleanRing) : [];
  const [ea, eb] = splitEdges(edgesOf(A), edgesOf(B));
  const ka = classify(ea, eb, B);
  const kb = classify(eb, ea, A);
  const keep: Edge[] = [];
  switch (op) {
    case 'union':
      ea.forEach((e, i) => (ka[i] === 'out' || ka[i] === 'same') && keep.push(e));
      eb.forEach((e, i) => kb[i] === 'out' && keep.push(e));
      break;
    case 'intersect':
      ea.forEach((e, i) => (ka[i] === 'in' || ka[i] === 'same') && keep.push(e));
      eb.forEach((e, i) => kb[i] === 'in' && keep.push(e));
      break;
    case 'subtract':
      ea.forEach((e, i) => (ka[i] === 'out' || ka[i] === 'opposite') && keep.push(e));
      eb.forEach((e, i) => kb[i] === 'in' && keep.push({ a: e.b, b: e.a }));
      break;
  }
  return link(keep);
}

export function booleanPath(op: BoolOp, a: Path, b: Path): Path {
  return pathOfRings(booleanRings(op, ringsOf(a), ringsOf(b)));
}

/** Union of several ring sets. */
export function unionAll(sets: Ring[][]): Ring[] {
  return sets.reduce<Ring[]>((acc, s) => (acc.length ? booleanRings('union', acc, s) : s.map(cleanRing)), []);
}

/** Outline of an open polyline with half width `h` (square caps). */
export function strokeRing(points: Point[], h: number): Ring {
  const pts = points.filter((p, i) => i === 0 || key(p) !== key(points[i - 1]));
  if (pts.length === 0) return [];
  if (pts.length === 1) {
    const p = pts[0];
    return [
      { x: p.x - h, y: p.y - h },
      { x: p.x + h, y: p.y - h },
      { x: p.x + h, y: p.y + h },
      { x: p.x - h, y: p.y + h },
    ];
  }
  const n = pts.length;
  const dir = (a: Point, b: Point) => {
    const l = Math.hypot(b.x - a.x, b.y - a.y) || 1;
    return { x: (b.x - a.x) / l, y: (b.y - a.y) / l };
  };
  const ext = pts.slice();
  const d0 = dir(pts[0], pts[1]);
  const d1 = dir(pts[n - 2], pts[n - 1]);
  ext[0] = { x: pts[0].x - d0.x * h, y: pts[0].y - d0.y * h };
  ext[n - 1] = { x: pts[n - 1].x + d1.x * h, y: pts[n - 1].y + d1.y * h };
  const left: Point[] = [];
  const right: Point[] = [];
  for (let i = 0; i < n; i++) {
    // Mitred normal between the incoming and the outgoing segment.
    const a = i === 0 ? dir(ext[0], ext[1]) : dir(ext[i - 1], ext[i]);
    const b = i === n - 1 ? dir(ext[n - 2], ext[n - 1]) : dir(ext[i], ext[i + 1]);
    let nx = -a.y - b.y;
    let ny = a.x + b.x;
    const l = Math.hypot(nx, ny);
    if (l < 1e-9) {
      nx = -b.y;
      ny = b.x;
    } else {
      nx /= l;
      ny /= l;
    }
    const cos = Math.max(0.3, nx * -b.y + ny * b.x);
    left.push({ x: ext[i].x + (nx * h) / cos, y: ext[i].y + (ny * h) / cos });
    right.push({ x: ext[i].x - (nx * h) / cos, y: ext[i].y - (ny * h) / cos });
  }
  return [...left, ...right.reverse()];
}

/** Grow (> 0) or shrink (< 0) closed areas; open subpaths become stroke outlines of |distance|. */
export function offsetPath(path: Path, distance: number): Path {
  const closed = ringsOf(path);
  const depth = ringDepths(closed);
  const islands: Ring[][] = [];
  const holes: Ring[] = [];
  closed.forEach((r, i) => {
    const hole = depth[i] % 2 === 1;
    const d = hole ? -distance : distance;
    const out = offsetClosedPolyline(r, d);
    if (ringArea(out) < 1e-6) return;
    // Shrinking beyond the shape's size: the mitred ring crosses over itself, so its corners end
    // up closer to the original outline than |d| (or outside it). Then the ring is gone.
    if (d < 0 && out.some((p) => !pointInPolygon(p, r) || distToPolyline(p, { points: r, closed: true }) < -d * 0.999)) return;
    if (hole) holes.push(out);
    else islands.push([out]);
  });
  for (const line of flattenPath(path, FLATTEN).filter((l) => !l.closed)) {
    const ring = strokeRing(line.points, Math.abs(distance));
    if (ring.length >= 3) islands.push([ring]);
  }
  let rings = distance > 0 ? unionAll(islands) : islands.flat();
  if (holes.length) rings = booleanRings('subtract', rings, holes);
  return pathOfRings(rings);
}

/** Fewer nodes within `tolerance` mm (corner nodes). */
export function simplifyPath(path: Path, tolerance: number): Path {
  return {
    subpaths: path.subpaths.map((sp) => {
      const l = flattenSubPath(sp, FLATTEN);
      if (sp.closed) {
        const pts = l.points.length >= 3 ? simplifyRdp([...l.points, l.points[0]], tolerance).slice(0, -1) : l.points;
        return polylinePath(pts.length >= 3 ? pts : l.points, true).subpaths[0];
      }
      return polylinePath(simplifyRdp(l.points, tolerance), false).subpaths[0];
    }),
  };
}

/** Islands: one path per outer outline with its own holes; open subpaths one each. Keeps curves. */
export function breakApartPath(path: Path): Path[] {
  const closedIdx = path.subpaths.map((sp, i) => (sp.closed ? i : -1)).filter((i) => i >= 0);
  const rings = closedIdx.map((i) => dedupeRing(flattenSubPath(path.subpaths[i], FLATTEN).points));
  const depth = ringDepths(rings);
  const out: { at: number; subpaths: SubPath[] }[] = [];
  rings.forEach((r, k) => {
    if (depth[k] % 2 !== 0 || r.length < 3) return;
    const subpaths = [path.subpaths[closedIdx[k]]];
    rings.forEach((h, j) => {
      if (j !== k && depth[j] === depth[k] + 1 && h.length >= 3 && pointInPolygon(samplePoint(h), r)) subpaths.push(path.subpaths[closedIdx[j]]);
    });
    out.push({ at: closedIdx[k], subpaths: structuredClone(subpaths) });
  });
  path.subpaths.forEach((sp, i) => {
    if (!sp.closed && sp.nodes.length) out.push({ at: i, subpaths: [structuredClone(sp)] });
  });
  return out.sort((a, b) => a.at - b.at).map((x) => ({ subpaths: x.subpaths }));
}

/** Front (last) on top: each piece loses the area of the paths after it (shrunk by `overlap`). */
export function dividePaths(paths: Path[], overlap: number): Path[] {
  return paths.map((p, i) => {
    const own = ringsOf(p);
    let rings = own;
    for (const front of paths.slice(i + 1)) rings = booleanRings('subtract', rings, ringsOf(front));
    // The piece reaches `overlap` mm under the shapes in front (staying inside its own shape).
    if (overlap > 0 && rings.length && rings !== own) rings = booleanRings('intersect', own, ringsOf(offsetPath(pathOfRings(rings), overlap)));
    return pathOfRings(rings);
  });
}

/** A huge polygon on one side of the polyline `line` (for the knife). */
function sideOf(line: Point[]): Ring {
  const L = 1e5;
  const n = line.length;
  const unit = (a: Point, b: Point) => {
    const l = Math.hypot(b.x - a.x, b.y - a.y) || 1;
    return { x: (b.x - a.x) / l, y: (b.y - a.y) / l };
  };
  const d0 = unit(line[0], line[1]);
  const d1 = unit(line[n - 2], line[n - 1]);
  const start = { x: line[0].x - d0.x * L, y: line[0].y - d0.y * L };
  const end = { x: line[n - 1].x + d1.x * L, y: line[n - 1].y + d1.y * L };
  return [start, ...line, end, { x: end.x - d1.y * L, y: end.y + d1.x * L }, { x: start.x - d0.y * L, y: start.y + d0.x * L }];
}

/** Split an open polyline wherever it crosses `line`. */
function cutPolyline(points: Point[], line: Point[]): Point[][] {
  const pieces: Point[][] = [[points[0]]];
  for (let i = 1; i < points.length; i++) {
    const hits: { t: number; pt: Point }[] = [];
    for (let j = 1; j < line.length; j++) for (const x of crossings(points[i - 1], points[i], line[j - 1], line[j])) if (x.t > 1e-9 && x.t < 1 - 1e-9) hits.push(x);
    hits.sort((a, b) => a.t - b.t);
    for (const h of hits) {
      pieces[pieces.length - 1].push(h.pt);
      pieces.push([h.pt]);
    }
    pieces[pieces.length - 1].push(points[i]);
  }
  return pieces.filter((p) => p.length >= 2);
}

/** Cut along a polyline; closed pieces overlap by `overlap` mm. */
export function knifePath(path: Path, line: Point[], overlap: number): Path[] {
  if (line.length < 2) return [structuredClone(path)];
  const rings = ringsOf(path);
  const out: Path[] = [];
  if (rings.length) {
    const side = sideOf(line);
    const grow = (d: number) => (d === 0 ? [side] : ringsOf(offsetPath(pathOfRings([side]), d)));
    const a = booleanRings('intersect', rings, grow(overlap / 2));
    const b = booleanRings('subtract', rings, grow(-overlap / 2));
    for (const part of [a, b]) if (part.length) out.push(...breakApartPath(pathOfRings(part)));
  }
  for (const l of flattenPath(path, FLATTEN).filter((x) => !x.closed)) {
    for (const piece of cutPolyline(l.points, line)) out.push(polylinePath(piece, false));
  }
  return out;
}

/** Number of nodes of a path (for the simplify readout). */
export function nodeCount(path: Path): number {
  return path.subpaths.reduce((s, sp) => s + sp.nodes.length, 0);
}
