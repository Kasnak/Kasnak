// Magnetic snapping (CV-06) for moving, scaling, drawing and Reshape.
//
// Targets: other objects' points (path nodes, satin rails, needle points), their centres and
// bounding-box edges, the hoop (centre and edges), guides (CV-05) and the grid. A point snaps to
// the nearest point target within SNAP_PX screen px; otherwise each axis snaps on its own to the
// nearest vertical / horizontal target line (guide, edge or centre, hoop; the grid only when
// nothing else is near). Moving selections snap their box (left / centre / right, top / middle /
// bottom). The hint (lines across the canvas + a marker) is published as `snapHint` while dragging.
// Alt bypasses (Ctrl where Alt already means "from the centre"). Prefs: `ui.snap`.
//
// Smart guides (`smart`, on by default; draw/SmartGuides.tsx shows them): also where two objects'
// outlines cross, onto an outline, along 0 / 45 / 90° rays from the last placed point (`from`) and
// into line (horizontal / vertical) with anchors, centres and crossings, each with a thin line and
// a label. Shift (with `from`) keeps the 45° constraint and slides into line with the nearest
// target. Priority: a point (anchor, crossing, centre) > two lines crossing > on an outline > one
// line. Outlines and crossings are indexed once per design state (lazily); each query looks at a
// capped number of candidates.
// No runtime imports from the store (the store imports the defaults from here).

import type { Design, KObject, ObjectId, Path, Point, Rect } from '@kasnak/engine-api';
import { flattenPath, transformPath } from '../lib/bezier';
import { constrain45, dist, IDENTITY_AFFINE } from '../lib/geometry';
import { gridSnapStep } from '../shell/grid';
import type { Controller } from '../store/controller';
import type { AppState } from '../store/store';
import { nearestOnLine } from './reshapeGeometry';
import type { ToolContext } from './types';

export interface SnapPrefs {
  /** Master switch. */
  enabled: boolean;
  grid: boolean;
  guides: boolean;
  /** Points of other objects (nodes, rails, needle points). */
  points: boolean;
  /** Centres and bounding-box edges of other objects and the hoop. */
  bounds: boolean;
  /** Smart guides: crossings, outlines, 45° rays, alignment, with labels. */
  smart: boolean;
}

export const DEFAULT_SNAP_PREFS: SnapPrefs = { enabled: true, grid: false, guides: true, points: true, bounds: true, smart: true };
export const SNAP_SETTING = 'ui.snap';
/** Snap distance (screen px). */
export const SNAP_PX = 6;

export type SnapKind = 'grid' | 'guide' | 'point' | 'centre' | 'edge' | 'hoop' | 'intersection' | 'path';

/** Smart-guide feedback: thin lines from what the point lines up with, and what it snapped to. */
export interface SmartHint {
  /** World segments: target → snapped point. */
  lines: [Point, Point][];
  /** 'anchor', 'centre', 'intersection', 'onPath', 'align' or a ray angle such as '45°'. */
  labels: string[];
  at: Point;
}

/** What the overlay shows while a snap is active (world coordinates). */
export interface SnapHint {
  /** Vertical line at x. */
  x: { at: number; kind: SnapKind } | null;
  /** Horizontal line at y. */
  y: { at: number; kind: SnapKind } | null;
  /** Point target. */
  point: { p: Point; kind: SnapKind } | null;
  /** Smart guides (only while they are on). */
  smart?: SmartHint;
}

export function sanitizeSnapPrefs(v: unknown): SnapPrefs {
  const o = (v && typeof v === 'object' ? v : {}) as Partial<Record<keyof SnapPrefs, unknown>>;
  const b = (k: keyof SnapPrefs) => (typeof o[k] === 'boolean' ? (o[k] as boolean) : DEFAULT_SNAP_PREFS[k]);
  return { enabled: b('enabled'), grid: b('grid'), guides: b('guides'), points: b('points'), bounds: b('bounds'), smart: b('smart') };
}

const loaded = new WeakSet<Controller>();
export function loadSnapPrefs(c: Controller): void {
  if (loaded.has(c)) return;
  loaded.add(c);
  void c.root.host
    .loadSetting<unknown>(SNAP_SETTING)
    .then((v) => {
      if (v !== null && v !== undefined && c.store.getState().snapPrefs === DEFAULT_SNAP_PREFS) c.store.setState({ snapPrefs: sanitizeSnapPrefs(v) });
    })
    .catch(() => undefined);
}
export function setSnapPrefs(c: Controller, patch: Partial<SnapPrefs>): void {
  const next = sanitizeSnapPrefs({ ...c.store.getState().snapPrefs, ...patch });
  c.store.setState({ snapPrefs: next });
  void c.root.host.saveSetting(SNAP_SETTING, next).catch(() => undefined);
}

// ----- targets ---------------------------------------------------------------------------------

interface PointTarget {
  p: Point;
  kind: SnapKind;
  owner: ObjectId | null;
  /** Crossings belong to two objects. */
  owner2?: ObjectId;
  /** Needle points: snapped to, but not lined up with (there are too many). */
  weak?: boolean;
}
interface LineTarget {
  v: number;
  kind: SnapKind;
  owner: ObjectId | null;
}
interface Seg {
  a: Point;
  b: Point;
  owner: ObjectId;
}
interface SmartIndex {
  /** Outline pieces (world, at most BUCKET long) and their buckets. */
  segs: Seg[];
  segBuckets: Map<string, number[]>;
  /** `points` indices that can be lined up with, sorted by x / by y. */
  byX: Uint32Array;
  byY: Uint32Array;
}
interface Targets {
  points: PointTarget[];
  /** Buckets of `points` indices (cell BUCKET mm). */
  buckets: Map<string, number[]>;
  xs: LineTarget[];
  ys: LineTarget[];
  smart?: SmartIndex;
}

const BUCKET = 8;
const MAX_POINTS_PER_OBJECT = 4000;
const MAX_SEGS_PER_OBJECT = 20000;
// shortcut: crossings are found per bucket up to these caps (very dense designs lose some), a sweep
// line if that shows; they keep the first move of a gesture near 30 ms on 5,000 points.
const MAX_PAIR_TESTS = 300_000;
const MAX_CROSSINGS = 4000;
/** Work cap per query: candidates looked at in buckets / in the alignment scan. */
const MAX_CANDIDATES = 4000;
const ALIGN_SCAN = 512;
/** Alignment only with targets this far along the line (screen px). */
const ALIGN_RANGE_PX = 400;
const key = (cx: number, cy: number) => `${cx},${cy}`;
const cell = (v: number) => Math.floor(v / BUCKET);
const bucketPush = (m: Map<string, number[]>, k: string, i: number) => {
  const list = m.get(k);
  if (list) list.push(i);
  else m.set(k, [i]);
};

function apply(m: KObject['transform'], p: Point): Point {
  if (!m) return p;
  return { x: m[0] * p.x + m[2] * p.y + m[4], y: m[1] * p.x + m[3] * p.y + m[5] };
}

/** Snappable points of an object (world). */
export function objectSnapPoints(o: KObject): Point[] {
  const s = o.shape;
  const out: Point[] = [];
  const m = o.transform;
  const push = (p: Point) => out.length < MAX_POINTS_PER_OBJECT && out.push(apply(m, p));
  switch (s.type) {
    case 'path':
      s.path.subpaths.forEach((sp) => sp.nodes.forEach((n) => push(n.p)));
      break;
    case 'column':
      [...s.rail_a.subpaths, ...s.rail_b.subpaths].forEach((sp) => sp.nodes.forEach((n) => push(n.p)));
      break;
    case 'points':
      s.points.forEach(push);
      break;
    case 'stitches':
      s.stitches.forEach((c) => c.kind === 'stitch' && push(c));
      break;
    case 'text':
      if (s.baseline.type === 'path') s.baseline.path.subpaths.forEach((sp) => sp.nodes.forEach((n) => push(n.p)));
      break;
  }
  return out;
}

/** World outline of an object (path subpaths, satin rails, a text's baseline), if it has one. */
function outlineOf(o: KObject): Path | null {
  const s = o.shape;
  const path =
    s.type === 'path' ? s.path : s.type === 'column' ? { subpaths: [...s.rail_a.subpaths, ...s.rail_b.subpaths] } : s.type === 'text' && s.baseline.type === 'path' ? s.baseline.path : null;
  return path && transformPath(path, o.transform ?? IDENTITY_AFFINE);
}

type TargetState = Pick<AppState, 'design' | 'bounds'> & { hoop: { width: number; height: number } | null };
const cache = new WeakMap<Design, { bounds: AppState['bounds']; hoop: string; t: Targets }>();

function buildTargets(s: TargetState): Targets {
  const points: PointTarget[] = [];
  const xs: LineTarget[] = [];
  const ys: LineTarget[] = [];
  for (const o of s.design?.objects ?? []) {
    if (!o.visible) continue;
    const weak = o.shape.type === 'stitches' || o.shape.type === 'points';
    for (const p of objectSnapPoints(o)) points.push({ p, kind: 'point', owner: o.id, weak });
    const b = s.bounds[o.id];
    if (b) {
      const c = { x: (b.min.x + b.max.x) / 2, y: (b.min.y + b.max.y) / 2 };
      points.push({ p: c, kind: 'centre', owner: o.id });
      xs.push({ v: b.min.x, kind: 'edge', owner: o.id }, { v: c.x, kind: 'centre', owner: o.id }, { v: b.max.x, kind: 'edge', owner: o.id });
      ys.push({ v: b.min.y, kind: 'edge', owner: o.id }, { v: c.y, kind: 'centre', owner: o.id }, { v: b.max.y, kind: 'edge', owner: o.id });
    }
  }
  if (s.hoop) {
    const hw = s.hoop.width / 2;
    const hh = s.hoop.height / 2;
    points.push({ p: { x: 0, y: 0 }, kind: 'hoop', owner: null });
    xs.push({ v: -hw, kind: 'hoop', owner: null }, { v: 0, kind: 'hoop', owner: null }, { v: hw, kind: 'hoop', owner: null });
    ys.push({ v: -hh, kind: 'hoop', owner: null }, { v: 0, kind: 'hoop', owner: null }, { v: hh, kind: 'hoop', owner: null });
  }
  const buckets = new Map<string, number[]>();
  points.forEach((t, i) => bucketPush(buckets, key(cell(t.p.x), cell(t.p.y)), i));
  return { points, buckets, xs, ys };
}

function targetsOf(s: TargetState): Targets {
  if (!s.design) return { points: [], buckets: new Map(), xs: [], ys: [] };
  const hoopKey = s.hoop ? `${s.hoop.width}x${s.hoop.height}` : '';
  const c = cache.get(s.design);
  if (c && c.bounds === s.bounds && c.hoop === hoopKey) return c.t;
  const t = buildTargets(s);
  cache.set(s.design, { bounds: s.bounds, hoop: hoopKey, t });
  return t;
}

/** Where segments a–b and c–d cross, if they do. */
export function segmentCrossing(a: Point, b: Point, c: Point, d: Point): Point | null {
  const rx = b.x - a.x;
  const ry = b.y - a.y;
  const sx = d.x - c.x;
  const sy = d.y - c.y;
  const den = rx * sy - ry * sx;
  if (Math.abs(den) < 1e-12) return null;
  const qx = c.x - a.x;
  const qy = c.y - a.y;
  const t = (qx * sy - qy * sx) / den;
  const u = (qx * ry - qy * rx) / den;
  return t >= 0 && t <= 1 && u >= 0 && u <= 1 ? { x: a.x + t * rx, y: a.y + t * ry } : null;
}

/** Outline pieces, crossings (added to the point targets) and the alignment order, built once per design state. */
function smartIndex(t: Targets, objects: KObject[]): SmartIndex {
  if (t.smart) return t.smart;
  const segs: Seg[] = [];
  const segBuckets = new Map<string, number[]>();
  for (const o of objects) {
    const path = o.visible ? outlineOf(o) : null;
    if (!path) continue;
    let n = 0;
    for (const line of flattenPath(path)) {
      const pts = line.points;
      const m = line.closed ? pts.length : pts.length - 1;
      for (let i = 0; i < m && n < MAX_SEGS_PER_OBJECT; i++) {
        const a = pts[i];
        const b = pts[(i + 1) % pts.length];
        // pieces no longer than a bucket: each lies in at most 2 × 2 buckets
        const k = Math.max(1, Math.ceil(dist(a, b) / BUCKET));
        for (let j = 0; j < k; j++, n++) {
          const pa = { x: a.x + ((b.x - a.x) * j) / k, y: a.y + ((b.y - a.y) * j) / k };
          const pb = { x: a.x + ((b.x - a.x) * (j + 1)) / k, y: a.y + ((b.y - a.y) * (j + 1)) / k };
          const idx = segs.push({ a: pa, b: pb, owner: o.id }) - 1;
          for (let cx = cell(Math.min(pa.x, pb.x)); cx <= cell(Math.max(pa.x, pb.x)); cx++)
            for (let cy = cell(Math.min(pa.y, pb.y)); cy <= cell(Math.max(pa.y, pb.y)); cy++) bucketPush(segBuckets, key(cx, cy), idx);
        }
      }
    }
  }
  // Two objects' outlines crossing: tested per bucket, kept by the bucket that holds the point.
  let tests = 0;
  let found = 0;
  scan: for (const [k, list] of segBuckets) {
    for (let i = 0; i < list.length; i++) {
      const s = segs[list[i]];
      for (let j = i + 1; j < list.length; j++) {
        const u = segs[list[j]];
        if (s.owner === u.owner) continue;
        if (++tests > MAX_PAIR_TESTS || found >= MAX_CROSSINGS) break scan;
        const q = segmentCrossing(s.a, s.b, u.a, u.b);
        if (!q || key(cell(q.x), cell(q.y)) !== k) continue;
        found++;
        bucketPush(t.buckets, k, t.points.push({ p: q, kind: 'intersection', owner: s.owner, owner2: u.owner }) - 1);
      }
    }
  }
  const alignable: number[] = [];
  t.points.forEach((p, i) => !p.weak && alignable.push(i));
  const order = (v: (p: Point) => number) => {
    const keys = new Float64Array(t.points.length);
    for (const i of alignable) keys[i] = v(t.points[i].p);
    return Uint32Array.from(alignable).sort((a, b) => keys[a] - keys[b]);
  };
  const byX = order((p) => p.x);
  const byY = order((p) => p.y);
  t.smart = { segs, segBuckets, byX, byY };
  return t.smart;
}

/** Grid spacing (mm) to snap to: the minor step of the user's grid (CV-04, ui-shell shell/grid.ts). */
export function gridSpacing(s: Pick<AppState, 'view' | 'gridPrefs' | 'lengthUnit'>): number {
  return gridSnapStep(s);
}

// ----- queries -----------------------------------------------------------------------------------

export interface SnapContext {
  state: AppState;
  hoop: { width: number; height: number } | null;
  /** mm per screen px. */
  pxToMm: number;
}

function snapContext(ctx: ToolContext): SnapContext {
  const s = ctx.state();
  return { state: s, hoop: currentHoopOf(s), pxToMm: ctx.px(1) };
}

function currentHoopOf(s: AppState): { width: number; height: number } | null {
  const d = s.design;
  if (!d) return null;
  const custom = d.settings.custom_hoop;
  if (custom && custom.id === d.settings.hoop) return custom;
  const m = s.machines.find((x) => x.id === d.settings.machine);
  return m?.hoops.find((h) => h.id === d.settings.hoop) ?? m?.hoops[0] ?? null;
}

export interface SnapOptions {
  /** Objects whose own targets don't count (the ones being moved / edited). */
  exclude?: ReadonlySet<ObjectId>;
  /** Held modifier: no snapping. */
  bypass?: boolean;
  /** Snap only these axes (scaling an edge). */
  axes?: 'xy' | 'x' | 'y';
  /** Extra point targets (world), e.g. the edited object's other nodes. */
  extraPoints?: Point[];
  /** A guide (index) that is being dragged: not a target. */
  excludeGuide?: number;
  /** Smart guides: the last placed point (0 / 45 / 90° rays start here). */
  from?: Point;
  /** Shift held: stay on the nearest 45° ray from `from` (and slide into line with a target). */
  shift?: boolean;
}

const guidesOf = (s: AppState) => s.design?.guides ?? [];
/** Snap distance in mm (larger with touch input, CU-09). */
const snapTol = (sc: SnapContext) => SNAP_PX * (sc.state.touchMode ? 1.6 : 1) * sc.pxToMm;
const targetsFor = (sc: SnapContext) => targetsOf({ design: sc.state.design, bounds: sc.state.bounds, hoop: sc.hoop });
const excluded = (c: PointTarget, opts: SnapOptions) => !!opts.exclude && ((!!c.owner && opts.exclude.has(c.owner)) || (!!c.owner2 && opts.exclude.has(c.owner2)));
const allowed = (sc: SnapContext, c: PointTarget) => {
  const prefs = sc.state.snapPrefs;
  if (c.kind === 'intersection') return prefs.smart;
  return c.kind === 'centre' || c.kind === 'hoop' ? prefs.bounds : prefs.points;
};

function nearestLine(lines: LineTarget[], v: number, tol: number, exclude?: ReadonlySet<ObjectId>): LineTarget | null {
  let best: LineTarget | null = null;
  let bd = tol;
  for (const l of lines) {
    if (l.owner && exclude?.has(l.owner)) continue;
    const d = Math.abs(l.v - v);
    if (d <= bd) {
      bd = d;
      best = l;
    }
  }
  return best;
}

function axisCandidates(sc: SnapContext, axis: 'x' | 'y', v: number, tol: number, exclude?: ReadonlySet<ObjectId>, excludeGuide?: number): LineTarget | null {
  const prefs = sc.state.snapPrefs;
  const t = targetsFor(sc);
  let best: LineTarget | null = null;
  const consider = (l: LineTarget | null) => {
    if (l && (!best || Math.abs(l.v - v) < Math.abs(best.v - v))) best = l;
  };
  if (prefs.guides) {
    const lines = guidesOf(sc.state)
      .filter((g, i) => i !== excludeGuide && (axis === 'x' ? g.orientation === 'vertical' : g.orientation === 'horizontal'))
      .map((g) => ({ v: g.position, kind: 'guide' as const, owner: null }));
    consider(nearestLine(lines, v, tol));
  }
  if (prefs.bounds) consider(nearestLine(axis === 'x' ? t.xs : t.ys, v, tol, exclude));
  if (!best && prefs.grid) {
    const g = gridSpacing(sc.state);
    const gv = Math.round(v / g) * g;
    if (Math.abs(gv - v) <= tol) best = { v: gv, kind: 'grid', owner: null };
  }
  return best;
}

function nearestPoint(sc: SnapContext, p: Point, tol: number, opts: SnapOptions): PointTarget | null {
  const t = targetsFor(sc);
  if (sc.state.snapPrefs.smart) smartIndex(t, sc.state.design?.objects ?? []);
  let best: PointTarget | null = null;
  let bd = tol;
  const consider = (c: PointTarget) => {
    if (excluded(c, opts) || !allowed(sc, c)) return;
    const d = Math.hypot(c.p.x - p.x, c.p.y - p.y);
    if (d <= bd) {
      bd = d;
      best = c;
    }
  };
  const r = Math.ceil(tol / BUCKET);
  const cx = cell(p.x);
  const cy = cell(p.y);
  let budget = MAX_CANDIDATES;
  for (let i = cx - r; i <= cx + r; i++)
    for (let j = cy - r; j <= cy + r; j++)
      for (const idx of t.buckets.get(key(i, j)) ?? []) {
        if (--budget < 0) break;
        consider(t.points[idx]);
      }
  for (const q of opts.extraPoints ?? []) consider({ p: q, kind: 'point', owner: null });
  return best;
}

// ----- smart guides ---------------------------------------------------------------------------

/** A line the point can snap onto: a target line across the canvas (`axis`) or a smart guide (`label`). */
interface Guide {
  o: Point;
  /** Unit direction. */
  d: Point;
  /** Distance from the pointer (mm). */
  e: number;
  axis?: { which: 'x' | 'y'; at: number; kind: SnapKind };
  /** Smart guide: drawn from `src` to the snapped point. */
  src?: Point;
  label?: string;
}

const VERTICAL: Point = { x: 0, y: 1 };
const HORIZONTAL: Point = { x: 1, y: 0 };
const RAYS: Point[] = [HORIZONTAL, { x: Math.SQRT1_2, y: Math.SQRT1_2 }, VERTICAL, { x: -Math.SQRT1_2, y: Math.SQRT1_2 }];
const POINT_LABEL: Partial<Record<SnapKind, string>> = { point: 'anchor', centre: 'centre', hoop: 'centre', intersection: 'intersection' };

/** '0°', '45°' or '90°': the ray's angle from the horizontal. */
function rayLabel(d: Point): string {
  const a = Math.round((Math.abs(Math.atan2(d.y, d.x)) * 180) / Math.PI);
  return `${Math.min(a, 180 - a)}°`;
}
const project = (g: Guide, p: Point): Point => {
  const t = (p.x - g.o.x) * g.d.x + (p.y - g.o.y) * g.d.y;
  return { x: g.o.x + t * g.d.x, y: g.o.y + t * g.d.y };
};
function meet(g: Guide, h: Guide): Point | null {
  const den = g.d.x * h.d.y - g.d.y * h.d.x;
  if (Math.abs(den) < 1e-9) return null;
  const t = ((h.o.x - g.o.x) * h.d.y - (h.o.y - g.o.y) * h.d.x) / den;
  return { x: g.o.x + t * g.d.x, y: g.o.y + t * g.d.y };
}
/** The nearer guide (ties keep `a`). */
const nearer = (a: Guide | null, b: Guide | null): Guide | null => (!a ? b : !b ? a : b.e < a.e ? b : a);

function hintOf(q: Point, guides: Guide[], point: SnapHint['point'] = null, label?: string): SnapHint {
  const h: SnapHint = { x: null, y: null, point };
  const lines: [Point, Point][] = [];
  const labels: string[] = label ? [label] : [];
  for (const g of guides) {
    if (g.axis) h[g.axis.which] = { at: g.axis.at, kind: g.axis.kind };
    if (g.label) {
      labels.push(g.label);
      if (g.src) lines.push([g.src, q]);
    }
  }
  if (labels.length) h.smart = { lines, labels, at: q };
  return h;
}

const axisGuide = (which: 'x' | 'y', l: LineTarget | null, p: Point): Guide | null =>
  l && { o: which === 'x' ? { x: l.v, y: p.y } : { x: p.x, y: l.v }, d: which === 'x' ? VERTICAL : HORIZONTAL, e: Math.abs(l.v - p[which]), axis: { which, at: l.v, kind: l.kind } };

/** Line up with the target whose x (`which` = 'x', a vertical guide) or y is nearest to the point's. */
function alignGuide(sc: SnapContext, which: 'x' | 'y', p: Point, tol: number, opts: SnapOptions): Guide | null {
  const t = targetsFor(sc);
  const order = which === 'x' ? smartIndex(t, sc.state.design?.objects ?? []).byX : smartIndex(t, sc.state.design?.objects ?? []).byY;
  const other = which === 'x' ? 'y' : 'x';
  const range = ALIGN_RANGE_PX * sc.pxToMm;
  let best: { src: Point; e: number; along: number } | null = null;
  const consider = (q: Point) => {
    const e = Math.abs(q[which] - p[which]);
    const along = Math.abs(q[other] - p[other]);
    if (e > tol || along > range || along < 1e-9) return;
    if (!best || e < best.e - 1e-9 || (e <= best.e + 1e-9 && along < best.along)) best = { src: q, e, along };
  };
  // first target with a coordinate ≥ the point's − tol, then a capped scan
  let lo = 0;
  let hi = order.length;
  while (lo < hi) {
    const m = (lo + hi) >> 1;
    if (t.points[order[m]].p[which] < p[which] - tol) lo = m + 1;
    else hi = m;
  }
  for (let k = lo, n = 0; k < order.length && n < ALIGN_SCAN; k++, n++) {
    const c = t.points[order[k]];
    if (c.p[which] > p[which] + tol) break;
    if (!excluded(c, opts) && allowed(sc, c)) consider(c.p);
  }
  for (const q of opts.extraPoints ?? []) consider(q);
  const b = best as { src: Point; e: number } | null;
  return b && { o: b.src, d: which === 'x' ? VERTICAL : HORIZONTAL, e: b.e, src: b.src, label: 'align' };
}

/** The 0 / 45 / 90° ray from `from` nearest the point, within tol (none right at `from`). */
function rayGuide(from: Point, p: Point, tol: number): Guide | null {
  const vx = p.x - from.x;
  const vy = p.y - from.y;
  if (Math.hypot(vx, vy) <= tol) return null;
  let best: Guide | null = null;
  for (const d of RAYS) {
    const e = Math.abs(d.x * vy - d.y * vx);
    if (e <= tol && (!best || e < best.e)) best = { o: from, d, e, src: from, label: rayLabel(d) };
  }
  return best;
}

/** Nearest point on another object's outline within tol. */
function onOutline(sc: SnapContext, p: Point, tol: number, opts: SnapOptions): Point | null {
  const idx = smartIndex(targetsFor(sc), sc.state.design?.objects ?? []);
  let best: Point | null = null;
  let bd = tol;
  const r = Math.ceil(tol / BUCKET);
  const cx = cell(p.x);
  const cy = cell(p.y);
  let budget = MAX_CANDIDATES;
  for (let i = cx - r; i <= cx + r; i++)
    for (let j = cy - r; j <= cy + r; j++)
      for (const k of idx.segBuckets.get(key(i, j)) ?? []) {
        if (--budget < 0) return best;
        const s = idx.segs[k];
        if (opts.exclude?.has(s.owner)) continue;
        const h = nearestOnLine(s.a, s.b, p);
        if (h.d < bd) {
          bd = h.d;
          best = h.p;
        }
      }
  return best;
}

/** The vertical / horizontal guides near `p`: target lines across the canvas or alignment with a target. */
function lineGuides(sc: SnapContext, p: Point, tol: number, opts: SnapOptions): [Guide | null, Guide | null] {
  const lx = axisCandidates(sc, 'x', p.x, tol, opts.exclude, opts.excludeGuide);
  const ly = axisCandidates(sc, 'y', p.y, tol, opts.exclude, opts.excludeGuide);
  return [nearer(axisGuide('x', lx, p), alignGuide(sc, 'x', p, tol, opts)), nearer(axisGuide('y', ly, p), alignGuide(sc, 'y', p, tol, opts))];
}

/** The nearest crossing of two of the guides within `reach` of `p`. */
function bestCrossing(pairs: [Guide | null, Guide | null][], p: Point, reach: number): { q: Point; gs: Guide[] } | null {
  let best: { q: Point; gs: Guide[]; d: number } | null = null;
  for (const [g, h] of pairs) {
    const q = g && h ? meet(g, h) : null;
    const d = q ? dist(q, p) : Infinity;
    if (q && d <= reach && (!best || d < best.d)) best = { q, gs: [g!, h!], d };
  }
  return best;
}

function smartSnap(sc: SnapContext, p: Point, tol: number, opts: SnapOptions): { p: Point; hint: SnapHint | null } {
  const [X, Y] = lineGuides(sc, p, tol, opts);
  const R = opts.from ? rayGuide(opts.from, p, tol) : null;
  const both = bestCrossing([[R, X], [R, Y], [X, Y]], p, tol * 1.5);
  if (both) return { p: both.q, hint: hintOf(both.q, both.gs) };
  const on = onOutline(sc, p, tol, opts);
  if (on) return { p: on, hint: hintOf(on, [], { p: on, kind: 'path' }, 'onPath') };
  const one = nearer(nearer(R, X), Y);
  if (!one) return { p, hint: null };
  const q = project(one, p);
  return { p: q, hint: hintOf(q, [one]) };
}

/** Shift: the nearest 45° ray from `from`, slid into line with the nearest target. */
function slideOnRay(sc: SnapContext, from: Point, p: Point, opts: SnapOptions): { p: Point; hint: SnapHint | null } {
  const q = constrain45(from, p);
  const prefs = sc.state.snapPrefs;
  const len = dist(q, from);
  if (opts.bypass || !prefs.enabled || !prefs.smart || len < 1e-9) return { p: q, hint: null };
  const tol = snapTol(sc);
  const d = { x: (q.x - from.x) / len, y: (q.y - from.y) / len };
  const R: Guide = { o: from, d, e: 0, src: from, label: rayLabel(d) };
  const [X, Y] = lineGuides(sc, q, tol, opts);
  const c = bestCrossing([[R, X], [R, Y]], q, tol * 1.5);
  return c ? { p: c.q, hint: hintOf(c.q, c.gs) } : { p: q, hint: hintOf(q, [R]) };
}

/** Snap a point. Returns the (possibly) moved point and the hint to show. */
export function snapPointWith(sc: SnapContext, p: Point, opts: SnapOptions = {}): { p: Point; hint: SnapHint | null } {
  if (opts.shift && opts.from) return slideOnRay(sc, opts.from, p, opts);
  const prefs = sc.state.snapPrefs;
  if (opts.bypass || !prefs.enabled) return { p, hint: null };
  const tol = snapTol(sc);
  const axes = opts.axes ?? 'xy';
  const smart = prefs.smart && axes === 'xy';
  if (axes === 'xy') {
    const pt = nearestPoint(sc, p, tol, opts);
    if (pt) {
      const at = { ...pt.p };
      const hint: SnapHint = { x: null, y: null, point: { p: { ...pt.p }, kind: pt.kind } };
      if (smart) hint.smart = { lines: [], labels: [POINT_LABEL[pt.kind] ?? 'anchor'], at };
      return { p: at, hint };
    }
  }
  if (smart) return smartSnap(sc, p, tol, opts);
  const lx = axes !== 'y' ? axisCandidates(sc, 'x', p.x, tol, opts.exclude, opts.excludeGuide) : null;
  const ly = axes !== 'x' ? axisCandidates(sc, 'y', p.y, tol, opts.exclude, opts.excludeGuide) : null;
  if (!lx && !ly) return { p, hint: null };
  const q = { x: lx ? lx.v : p.x, y: ly ? ly.v : p.y };
  return { p: q, hint: { x: lx ? { at: lx.v, kind: lx.kind } : null, y: ly ? { at: ly.v, kind: ly.kind } : null, point: null } };
}

export function snapPoint(ctx: ToolContext, p: Point, opts: SnapOptions = {}): { p: Point; hint: SnapHint | null } {
  return snapPointWith(snapContext(ctx), p, opts);
}

/** The hint is only the grid or smart-guide lines (rays, alignment): weaker than tracing-image edges. */
export function isWeakSnap(h: SnapHint | null): boolean {
  return !!h && !h.point && (h.x?.kind ?? 'grid') === 'grid' && (h.y?.kind ?? 'grid') === 'grid';
}

/**
 * Snap a moving box: its left / centre / right and top / middle / bottom against the line
 * targets. Returns the correction to add to the move and the hint.
 */
export function snapBoxWith(sc: SnapContext, box: Rect, opts: SnapOptions = {}): { dx: number; dy: number; hint: SnapHint | null } {
  const prefs = sc.state.snapPrefs;
  if (opts.bypass || !prefs.enabled) return { dx: 0, dy: 0, hint: null };
  const tol = snapTol(sc);
  const pick = (axis: 'x' | 'y', vs: number[]) => {
    let best: { d: number; l: LineTarget } | null = null;
    for (const v of vs) {
      const l = axisCandidates(sc, axis, v, tol, opts.exclude);
      if (l && (!best || Math.abs(l.v - v) < Math.abs(best.d))) best = { d: Math.abs(l.v - v) < 1e-9 ? 0 : l.v - v, l };
    }
    return best;
  };
  const bx = pick('x', [box.min.x, (box.min.x + box.max.x) / 2, box.max.x]);
  const by = pick('y', [box.min.y, (box.min.y + box.max.y) / 2, box.max.y]);
  if (!bx && !by) return { dx: 0, dy: 0, hint: null };
  const hint: SnapHint = { x: bx ? { at: bx.l.v, kind: bx.l.kind } : null, y: by ? { at: by.l.v, kind: by.l.kind } : null, point: null };
  // smart guides: say what the box lined up with, beside its top-right corner
  const label = (k?: SnapKind): string | null => (k === 'centre' ? 'centre' : k === 'edge' || k === 'hoop' ? 'align' : null);
  const labels = [...new Set([label(bx?.l.kind), label(by?.l.kind)])].filter((k): k is string => !!k);
  if (prefs.smart && labels.length) hint.smart = { lines: [], labels, at: { x: box.max.x + (bx?.d ?? 0), y: box.min.y + (by?.d ?? 0) } };
  return { dx: bx?.d ?? 0, dy: by?.d ?? 0, hint };
}

export function snapBox(ctx: ToolContext, box: Rect, opts: SnapOptions = {}) {
  return snapBoxWith(snapContext(ctx), box, opts);
}

/** Publish (or clear) the hint drawn by the overlay. */
export function showSnapHint(ctx: ToolContext, hint: SnapHint | null): void {
  const cur = ctx.state().snapHint;
  if (!hint && !cur) return;
  if (hint && cur && JSON.stringify(hint) === JSON.stringify(cur)) return;
  ctx.store.setState({ snapHint: hint });
}
