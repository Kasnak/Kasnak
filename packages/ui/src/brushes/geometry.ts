// Pure geometry of the brushes (no engine): the brushed region, which objects a fill brush may merge
// with, cutting lines away (path eraser), finding the stretches to smooth (smooth brush) and joining
// or closing open ends (join brush). Areas (union, subtract, offset) and curve refitting are the
// engine's (`EngineApi.geometry`, see fill.ts / paths.ts). All points are world mm.

import type { KObject, Path, PathNode, Point, Rect, SubPath } from '@kasnak/engine-api';
import { cubicAt, flattenSubPath, isClosedPath, segmentCubic, splitCubic, type Cubic } from '../lib/bezier';
import { dist, distToPolyline } from '../lib/geometry';
import { dedupe, simplifyRdp } from '../lib/simplify';
import { reverseNodes } from '../tools/continuePath';

/** The brushed region: everything within `r` mm of the stroke polyline. */
export interface Stroke {
  points: Point[];
  r: number;
}

/** Ends closer than this are merged into one node when joined (mm). */
export const JOIN_EPS = 0.05;

/** The pointer trail as a lean stroke: no repeats, no detail finer than `tolerance` mm. */
export function cleanStroke(points: Point[], tolerance: number): Point[] {
  const pts = dedupe(points, tolerance / 3);
  return pts.length > 2 ? simplifyRdp(pts, tolerance) : pts;
}

export function inStroke(p: Point, s: Stroke): boolean {
  return distToPolyline(p, { points: s.points, closed: false }) <= s.r;
}

/** Bounds of the brushed region. */
export function strokeBox(s: Stroke): Rect {
  const xs = s.points.map((p) => p.x);
  const ys = s.points.map((p) => p.y);
  return { min: { x: Math.min(...xs) - s.r, y: Math.min(...ys) - s.r }, max: { x: Math.max(...xs) + s.r, y: Math.max(...ys) + s.r } };
}

/** A closed path sewn as an area (fill, contour, satin filling the shape…), not as its outline. */
export function isAreaObject(o: KObject): boolean {
  if (o.shape.type !== 'path' || !isClosedPath(o.shape.path)) return false;
  switch (o.stitch.type) {
    case 'run':
    case 'motif_run':
    case 'manual':
    case 'imported':
      return false;
    case 'satin':
      return !o.stitch.centre_line;
    default:
      return true;
  }
}

/** A fill the fill brush may paint into or erase from: an unlocked area of `thread` (no appliqué, guide or envelope). */
export function isBrushFill(o: KObject, thread: number): boolean {
  return o.thread === thread && !o.locked && !o.guide && !o.envelope && o.stitch.type !== 'applique' && isAreaObject(o);
}

/**
 * Fill brush merge rule. `cands`: sewing-order indices of the same-thread fills the paint touches
 * (ascending). `coversPaint(j)`: object j (another thread, sewn after the top candidate) overlaps
 * the paint. `coversBetween(i, j)`: object j of another thread, sewn between candidate i and the
 * top one, overlaps candidate i. The paint is merged into the topmost candidate only when nothing
 * of another thread sewn after it overlaps the paint (so the paint looks as it would on top); a
 * lower candidate joins only when nothing of another thread sewn between them overlaps it (so it
 * may move up). Returns the indices to merge, the kept one (topmost) first; [] = a new object on top.
 */
export async function mergePlan(
  cands: number[],
  count: number,
  otherThread: (j: number) => boolean,
  coversPaint: (j: number) => boolean | Promise<boolean>,
  coversBetween: (i: number, j: number) => boolean | Promise<boolean>,
): Promise<number[]> {
  if (!cands.length) return [];
  const top = cands[cands.length - 1];
  for (let j = top + 1; j < count; j++) if (otherThread(j) && (await coversPaint(j))) return [];
  const out = [top];
  for (const i of cands.slice(0, -1).reverse()) {
    let free = true;
    for (let j = i + 1; j < top && free; j++) if (otherThread(j) && (await coversBetween(i, j))) free = false;
    if (free) out.push(i);
  }
  return out;
}

// ----- path eraser: cut the brushed parts out of lines -------------------------------------------

const polyLen = (c: Cubic) => dist(c[0], c[1]) + dist(c[1], c[2]) + dist(c[2], c[3]);

/** The part of `c` between t0 and t1. */
function subCubic(c: Cubic, t0: number, t1: number): Cubic {
  if (t0 <= 0 && t1 >= 1) return c;
  const head = t1 >= 1 ? c : splitCubic(c, t1)[0];
  return t0 <= 0 ? head : splitCubic(head, t0 / t1)[1];
}

/** The parameter spans [t0, t1] of `c` outside the brushed region (sampled every r/2, edges refined). */
function outsideSpans(c: Cubic, s: Stroke, box: Rect): [number, number][] {
  const xs = c.map((p) => p.x);
  const ys = c.map((p) => p.y);
  if (Math.max(...xs) < box.min.x || Math.min(...xs) > box.max.x || Math.max(...ys) < box.min.y || Math.min(...ys) > box.max.y) return [[0, 1]];
  const k = Math.min(4000, Math.max(4, Math.ceil(polyLen(c) / (s.r / 2))));
  const inside = (t: number) => inStroke(cubicAt(c, t), s);
  const edge = (lo: number, hi: number, loInside: boolean) => {
    for (let n = 0; n < 30; n++) {
      const mid = (lo + hi) / 2;
      if (inside(mid) === loInside) lo = mid;
      else hi = mid;
    }
    return (lo + hi) / 2;
  };
  const spans: [number, number][] = [];
  let prev = inside(0);
  let start: number | null = prev ? null : 0;
  for (let j = 1; j <= k; j++) {
    const t = j / k;
    const cur = inside(t);
    if (cur !== prev) {
      const e = edge((j - 1) / k, t, prev);
      if (cur) {
        spans.push([start!, e]);
        start = null;
      } else start = e;
    }
    prev = cur;
  }
  if (start !== null) spans.push([start, 1]);
  return spans;
}

/** Copy of a node with a handle set (or dropped when it sits on the point). */
function withHandle(n: PathNode, which: 'h_in' | 'h_out', h: Point | undefined): PathNode {
  const out = { ...n };
  if (h && dist(h, n.p) > 1e-9) out[which] = h;
  else delete out[which];
  return out;
}

const runLength = (nodes: PathNode[]) => nodes.reduce((sum, n, i) => (i ? sum + dist(nodes[i - 1].p, n.p) : 0), 0);

/** The subpath without the brushed parts: open pieces (curves keep their shape); null = untouched. */
export function eraseSubPath(sp: SubPath, s: Stroke): SubPath[] | null {
  const n = sp.nodes.length;
  if (n === 0) return null;
  if (n === 1) return inStroke(sp.nodes[0].p, s) ? [] : null;
  const box = strokeBox(s);
  const segs = sp.closed ? n : n - 1;
  const runs: PathNode[][] = [];
  let cur: PathNode[] | null = null;
  let cut = false;
  let firstAtNode0 = false;
  for (let i = 0; i < segs; i++) {
    const a = sp.nodes[i];
    const b = sp.nodes[(i + 1) % n];
    const c = segmentCubic(a, b);
    const straight = !a.h_out && !b.h_in;
    const spans = outsideSpans(c, s, box);
    if (spans.length !== 1 || spans[0][0] > 0 || spans[0][1] < 1) cut = true;
    if (!spans.length || spans[0][0] > 0) {
      if (cur) runs.push(cur);
      cur = null;
    }
    for (const [t0, t1] of spans) {
      const piece = subCubic(c, t0, t1);
      const end = withHandle({ p: piece[3], kind: t1 >= 1 ? b.kind : 'corner' }, 'h_in', straight ? undefined : piece[2]);
      if (t0 <= 0 && cur) {
        cur[cur.length - 1] = withHandle(cur[cur.length - 1], 'h_out', straight ? undefined : piece[1]);
        cur.push(end);
      } else {
        if (cur) runs.push(cur);
        if (i === 0 && t0 <= 0) firstAtNode0 = true;
        const start: PathNode = t0 <= 0 ? { p: a.p, kind: a.kind } : { p: piece[0], kind: 'corner' };
        cur = [withHandle(start, 'h_out', straight ? undefined : piece[1]), end];
      }
      if (t1 < 1) {
        runs.push(cur);
        cur = null;
      }
    }
  }
  if (!cut) return null;
  if (cur) {
    // a cut ring: the piece running over the start point is one piece
    if (sp.closed && firstAtNode0 && runs.length) {
      const first = runs.shift()!;
      const last = cur[cur.length - 1];
      cur = [...cur.slice(0, -1), { ...withHandle(first[0], 'h_in', last.h_in), kind: sp.nodes[0].kind }, ...first.slice(1)];
    }
    runs.push(cur);
  }
  return runs.filter((r) => r.length >= 2 && runLength(r) > 0.05).map((nodes) => ({ closed: false, nodes: nodes.map((x) => (x.h_in || x.h_out ? x : { ...x, kind: 'corner' as const })) }));
}

/** The path without the brushed parts of its lines; null when the brush missed it. */
export function eraseLines(path: Path, s: Stroke): Path | null {
  let changed = false;
  const subpaths: SubPath[] = [];
  for (const sp of path.subpaths) {
    const r = eraseSubPath(sp, s);
    if (r) changed = true;
    subpaths.push(...(r ?? [sp]));
  }
  return changed ? { subpaths } : null;
}

// ----- smooth brush: the stretches to refit --------------------------------------------------------

/**
 * Where to smooth a subpath: `nodes` is the working list (a ring starts at a node outside the brush
 * and repeats it at the end), `sections` are [first, last] index pairs of `nodes`, each a run of
 * brushed nodes plus one fixed node on each side (an open end inside the brush is fixed itself; a
 * ring wholly under the brush keeps its first node). Null when no node is brushed.
 */
export interface SmoothPlan {
  nodes: PathNode[];
  closed: boolean;
  sections: [number, number][];
}

export function smoothPlan(sp: SubPath, s: Stroke): SmoothPlan | null {
  const n = sp.nodes.length;
  const hit = sp.nodes.map((x) => inStroke(x.p, s));
  if (!hit.some(Boolean)) return null;
  if (sp.closed && hit.every(Boolean)) return n >= 3 ? { nodes: [...sp.nodes, sp.nodes[0]], closed: true, sections: [[0, n]] } : null;
  let nodes = sp.nodes;
  let flags = hit;
  if (sp.closed) {
    // rotate so the list starts (and, repeated, ends) at a node outside the brush
    const k = hit.indexOf(false);
    nodes = [...sp.nodes.slice(k), ...sp.nodes.slice(0, k), sp.nodes[k]];
    flags = [...hit.slice(k), ...hit.slice(0, k), false];
  }
  const sections: [number, number][] = [];
  for (let i = 0; i < nodes.length; i++) {
    if (!flags[i]) continue;
    let j = i;
    while (j + 1 < nodes.length && flags[j + 1]) j++;
    const a = Math.max(0, i - 1);
    const b = Math.min(nodes.length - 1, j + 1);
    if (b - a >= 2) sections.push([a, b]);
    i = j;
  }
  return sections.length ? { nodes, closed: sp.closed, sections } : null;
}

const turnAngle = (a: Point, b: Point, c: Point) => {
  const u = Math.atan2(b.y - a.y, b.x - a.x);
  const v = Math.atan2(c.y - b.y, c.x - b.x);
  const d = Math.abs(v - u) % (2 * Math.PI);
  return d > Math.PI ? 2 * Math.PI - d : d;
};

/** Points at the arc lengths `at` (ascending) of a polyline (`cum`: cumulative lengths), clamped to its ends. */
function resample(pts: Point[], cum: number[], at: number[]): Point[] {
  let i = 1;
  return at.map((s) => {
    while (i < cum.length - 1 && cum[i] < s) i++;
    const t = Math.min(1, Math.max(0, (s - cum[i - 1]) / (cum[i] - cum[i - 1] || 1)));
    return { x: pts[i - 1].x + (pts[i].x - pts[i - 1].x) * t, y: pts[i - 1].y + (pts[i].y - pts[i - 1].y) * t };
  });
}

/** Three passes of a moving average over ±`m` samples; the window shrinks at the ends, which stay. */
function blur(run: Point[], m: number): Point[] {
  const n = run.length - 1;
  for (let pass = 0; pass < 3; pass++) {
    run = run.map((p, k) => {
      const r = Math.min(m, k, n - k);
      if (r === 0) return p;
      let x = 0;
      let y = 0;
      for (let q = k - r; q <= k + r; q++) {
        x += run[q].x;
        y += run[q].y;
      }
      return { x: x / (2 * r + 1), y: y / (2 * r + 1) };
    });
  }
  return run;
}

/** A sharp corner: the averaged line turns by more than this between the points 3·w before and after. */
const CORNER = (50 * Math.PI) / 180;

/**
 * The wobble of a polyline averaged out: bumps up to a few `w` mm long go, larger shapes stay.
 * Resampled every w/4 and averaged (three passes over ±w). Sharp corners (where even the averaged
 * line turns sharply, so wobble is no corner) and both ends stay where they are.
 */
export function smoothPolyline(points: Point[], w: number): Point[] {
  const pts = points.filter((p, i) => i === 0 || dist(p, points[i - 1]) > 1e-9);
  if (pts.length < 3 || !(w > 0)) return pts;
  const cum = pts.map(() => 0);
  for (let i = 1; i < pts.length; i++) cum[i] = cum[i - 1] + dist(pts[i - 1], pts[i]);
  const total = cum[cum.length - 1];
  const h = w / 4;
  const N = Math.max(2, Math.ceil(total / h));
  const soft = blur(resample(pts, cum, Array.from({ length: N + 1 }, (_, k) => (total * k) / N)), 4);
  const at = (s: number) => soft[Math.min(N, Math.max(0, Math.round((s / total) * N)))];
  const turn = pts.map((_, i) => (i === 0 || i === pts.length - 1 ? 0 : turnAngle(at(cum[i] - 3 * w), at(cum[i]), at(cum[i] + 3 * w))));
  const cuts = [0];
  for (let i = 1; i < pts.length - 1; i++) {
    if (turn[i] <= CORNER) continue;
    let j = i;
    while (j + 1 < pts.length - 1 && turn[j + 1] > CORNER) j++;
    let best = i;
    for (let k = i; k <= j; k++) if (turn[k] > turn[best]) best = k;
    cuts.push(best);
    i = j;
  }
  cuts.push(pts.length - 1);
  const out: Point[] = [pts[0]];
  for (let c = 1; c < cuts.length; c++) {
    const a = cuts[c - 1];
    const b = cuts[c];
    const n = Math.max(1, Math.ceil((cum[b] - cum[a]) / h));
    const run = resample(pts, cum, Array.from({ length: n + 1 }, (_, k) => cum[a] + ((cum[b] - cum[a]) * k) / n));
    run[0] = pts[a];
    run[n] = pts[b];
    out.push(...blur(run, 4).slice(1));
  }
  return out;
}

/** The section [a, b] of a plan, flattened and smoothed (see smoothPolyline): what the refit follows. */
export function smoothedSection(nodes: PathNode[], a: number, b: number, w: number): Point[] {
  return smoothPolyline(flattenSubPath(sectionPath(nodes, a, b).subpaths[0], Math.min(0.05, w / 10)).points, w);
}

/** Are two directions (from a point) opposite within ~6°, i.e. a smooth joint? */
function smoothJoint(p: Point, hin: Point | undefined, hout: Point | undefined): boolean {
  if (!hin || !hout) return false;
  const a = { x: p.x - hin.x, y: p.y - hin.y };
  const b = { x: hout.x - p.x, y: hout.y - p.y };
  const l = Math.hypot(a.x, a.y) * Math.hypot(b.x, b.y);
  return l > 0 && (a.x * b.x + a.y * b.y) / l > 0.995;
}

/** `free` turned to point straight away from `keep` (same length): a smooth fixed node stays smooth. */
function aligned(p: Point, keep: Point | undefined, free: Point | undefined): Point | undefined {
  const kl = keep ? dist(keep, p) : 0;
  const fl = free ? dist(free, p) : 0;
  if (!keep || !free || kl < 1e-9 || fl < 1e-9) return free;
  return { x: p.x + ((p.x - keep.x) / kl) * fl, y: p.y + ((p.y - keep.y) / kl) * fl };
}

/**
 * The subpath with each section replaced by its refit (`fits[k]` for `plan.sections[k]`: an open
 * node list from the section's first to its last point; null = keep). The fixed nodes keep their
 * outer handles, so the path outside the brush does not move.
 */
export function applySmooth(plan: SmoothPlan, fits: (PathNode[] | null)[]): SubPath {
  let nodes = plan.nodes.map((x) => structuredClone(x));
  // from the last section to the first: indices before a splice stay valid
  for (let k = plan.sections.length - 1; k >= 0; k--) {
    const fit = fits[k];
    const [a, b] = plan.sections[k];
    if (!fit || fit.length < 2 || fit.length >= b - a + 1) continue;
    const first = nodes[a];
    const last = nodes[b];
    const head: PathNode = { ...structuredClone(fit[0]), p: first.p };
    const tail: PathNode = { ...structuredClone(fit[fit.length - 1]), p: last.p };
    const keepS = first.kind !== 'corner';
    const keepE = last.kind !== 'corner';
    const start = withHandle(withHandle(head, 'h_in', first.h_in), 'h_out', keepS ? aligned(head.p, first.h_in, head.h_out) : head.h_out);
    const end = withHandle(withHandle(tail, 'h_out', last.h_out), 'h_in', keepE ? aligned(tail.p, last.h_out, tail.h_in) : tail.h_in);
    start.kind = keepS && smoothJoint(start.p, start.h_in, start.h_out) ? 'smooth' : 'corner';
    end.kind = keepE && smoothJoint(end.p, end.h_in, end.h_out) ? 'smooth' : 'corner';
    nodes = [...nodes.slice(0, a), start, ...fit.slice(1, -1).map((x) => structuredClone(x)), end, ...nodes.slice(b + 1)];
  }
  if (plan.closed && nodes.length > 1) {
    // the repeated start node: its incoming handle goes back to the first node
    const last = nodes.pop()!;
    nodes[0] = withHandle(nodes[0], 'h_in', last.h_in);
    if (nodes[0].kind !== 'corner' && !smoothJoint(nodes[0].p, nodes[0].h_in, nodes[0].h_out)) nodes[0].kind = 'corner';
  }
  return { closed: plan.closed, nodes };
}

/** An open node list as its own path (the first point has no incoming, the last no outgoing handle). */
export function sectionPath(nodes: PathNode[], a: number, b: number): Path {
  const list = nodes.slice(a, b + 1).map((x) => structuredClone(x));
  delete list[0].h_in;
  delete list[list.length - 1].h_out;
  return { subpaths: [{ closed: false, nodes: list }] };
}

// ----- join brush: open ends ------------------------------------------------------------------------

/** An open end: object, subpath index, which end, where. */
export interface PathEnd {
  id: string;
  sp: number;
  atStart: boolean;
  p: Point;
}

export function openEnds(id: string, path: Path): PathEnd[] {
  return path.subpaths.flatMap((sp, i) =>
    sp.closed || sp.nodes.length < 2
      ? []
      : [
          { id, sp: i, atStart: true, p: sp.nodes[0].p },
          { id, sp: i, atStart: false, p: sp.nodes[sp.nodes.length - 1].p },
        ],
  );
}

/** The two ends a stroke scrubs between: under the brush, the one nearest its start and (another) nearest its end. */
export function pickEnds(ends: PathEnd[], s: Stroke): [PathEnd, PathEnd] | null {
  const touched = ends.filter((e) => inStroke(e.p, s));
  if (touched.length < 2) return null;
  const nearest = (list: PathEnd[], p: Point) => list.reduce((best, e) => (dist(e.p, p) < dist(best.p, p) ? e : best));
  const a = nearest(touched, s.points[0]);
  const b = nearest(
    touched.filter((e) => e !== a),
    s.points[s.points.length - 1],
  );
  return [a, b];
}

/** One open subpath: `a` continued from its end `aAtStart` into `b` at its end `bAtStart`; `a` keeps its direction. */
export function joinSubPaths(a: SubPath, aAtStart: boolean, b: SubPath, bAtStart: boolean): SubPath {
  const head = aAtStart ? reverseNodes(a.nodes) : a.nodes.map((x) => structuredClone(x));
  const tail = bAtStart ? b.nodes.map((x) => structuredClone(x)) : reverseNodes(b.nodes);
  const last = head[head.length - 1];
  delete last.h_out;
  delete tail[0].h_in;
  let nodes: PathNode[];
  if (dist(last.p, tail[0].p) <= JOIN_EPS) {
    const joint = withHandle({ ...last, kind: 'corner' }, 'h_out', tail[0].h_out);
    nodes = [...head.slice(0, -1), joint, ...tail.slice(1)];
  } else nodes = [...head, ...tail];
  return { closed: false, nodes: aAtStart ? reverseNodes(nodes) : nodes };
}

/** The open subpath closed with a straight segment (ends on one spot become one node); null when too short. */
export function closeSubPathAtEnds(sp: SubPath): SubPath | null {
  const nodes = sp.nodes.map((x) => structuredClone(x));
  if (nodes.length < 2) return null;
  delete nodes[0].h_in;
  delete nodes[nodes.length - 1].h_out;
  if (nodes.length >= 3 && dist(nodes[0].p, nodes[nodes.length - 1].p) <= JOIN_EPS) {
    const last = nodes.pop()!;
    nodes[0] = withHandle({ ...nodes[0], kind: 'corner' }, 'h_in', last.h_in);
  }
  if (nodes.length < 3 && !nodes.some((x) => x.h_in || x.h_out)) return null;
  return { closed: true, nodes };
}
