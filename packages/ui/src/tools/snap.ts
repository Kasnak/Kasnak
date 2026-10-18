// Magnetic snapping (CV-06) for moving, scaling, drawing and Reshape.
//
// Targets: other objects' points (path nodes, satin rails, needle points), their centres and
// bounding-box edges, the hoop (centre and edges), guides (CV-05) and the grid. A point snaps to
// the nearest point target within SNAP_PX screen px; otherwise each axis snaps on its own to the
// nearest vertical / horizontal target line (guide, edge or centre, hoop; the grid only when
// nothing else is near). Moving selections snap their box (left / centre / right, top / middle /
// bottom). The hint (lines across the canvas + a marker) is published as `snapHint` while dragging.
// Alt bypasses (Ctrl where Alt already means "from the centre"). Prefs: `ui.snap`.
// No runtime imports from the store (the store imports the defaults from here).

import type { Design, KObject, ObjectId, Point, Rect } from '@kasnak/engine-api';
import { gridSnapStep } from '../shell/grid';
import type { Controller } from '../store/controller';
import type { AppState } from '../store/store';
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
}

export const DEFAULT_SNAP_PREFS: SnapPrefs = { enabled: true, grid: false, guides: true, points: true, bounds: true };
export const SNAP_SETTING = 'ui.snap';
/** Snap distance (screen px). */
export const SNAP_PX = 6;

export type SnapKind = 'grid' | 'guide' | 'point' | 'centre' | 'edge' | 'hoop';

/** What the overlay shows while a snap is active (world coordinates). */
export interface SnapHint {
  /** Vertical line at x. */
  x: { at: number; kind: SnapKind } | null;
  /** Horizontal line at y. */
  y: { at: number; kind: SnapKind } | null;
  /** Point target. */
  point: { p: Point; kind: SnapKind } | null;
}

export function sanitizeSnapPrefs(v: unknown): SnapPrefs {
  const o = (v && typeof v === 'object' ? v : {}) as Partial<Record<keyof SnapPrefs, unknown>>;
  const b = (k: keyof SnapPrefs) => (typeof o[k] === 'boolean' ? (o[k] as boolean) : DEFAULT_SNAP_PREFS[k]);
  return { enabled: b('enabled'), grid: b('grid'), guides: b('guides'), points: b('points'), bounds: b('bounds') };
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
}
interface LineTarget {
  v: number;
  kind: SnapKind;
  owner: ObjectId | null;
}
interface Targets {
  points: PointTarget[];
  /** Buckets of `points` indices (cell BUCKET mm). */
  buckets: Map<string, number[]>;
  xs: LineTarget[];
  ys: LineTarget[];
}

const BUCKET = 8;
const MAX_POINTS_PER_OBJECT = 4000;
const key = (cx: number, cy: number) => `${cx},${cy}`;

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

type TargetState = Pick<AppState, 'design' | 'bounds'> & { hoop: { width: number; height: number } | null };
const cache = new WeakMap<Design, { bounds: AppState['bounds']; hoop: string; t: Targets }>();

function buildTargets(s: TargetState): Targets {
  const points: PointTarget[] = [];
  const xs: LineTarget[] = [];
  const ys: LineTarget[] = [];
  for (const o of s.design?.objects ?? []) {
    if (!o.visible) continue;
    for (const p of objectSnapPoints(o)) points.push({ p, kind: 'point', owner: o.id });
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
  points.forEach((t, i) => {
    const k = key(Math.floor(t.p.x / BUCKET), Math.floor(t.p.y / BUCKET));
    const list = buckets.get(k);
    if (list) list.push(i);
    else buckets.set(k, [i]);
  });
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
}

const guidesOf = (s: AppState) => s.design?.guides ?? [];
/** Snap distance in mm (larger with touch input, CU-09). */
const snapTol = (sc: SnapContext) => SNAP_PX * (sc.state.touchMode ? 1.6 : 1) * sc.pxToMm;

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
  const t = targetsOf({ design: sc.state.design, bounds: sc.state.bounds, hoop: sc.hoop });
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
  const t = targetsOf({ design: sc.state.design, bounds: sc.state.bounds, hoop: sc.hoop });
  let best: PointTarget | null = null;
  let bd = tol;
  const consider = (c: PointTarget) => {
    if (c.owner && opts.exclude?.has(c.owner)) return;
    if (c.kind === 'centre' || c.kind === 'hoop' ? !sc.state.snapPrefs.bounds : !sc.state.snapPrefs.points) return;
    const d = Math.hypot(c.p.x - p.x, c.p.y - p.y);
    if (d <= bd) {
      bd = d;
      best = c;
    }
  };
  const r = Math.ceil(tol / BUCKET);
  const cx = Math.floor(p.x / BUCKET);
  const cy = Math.floor(p.y / BUCKET);
  for (let i = cx - r; i <= cx + r; i++)
    for (let j = cy - r; j <= cy + r; j++) for (const idx of t.buckets.get(key(i, j)) ?? []) consider(t.points[idx]);
  for (const q of opts.extraPoints ?? []) if (sc.state.snapPrefs.points) consider({ p: q, kind: 'point', owner: null });
  return best;
}

/** Snap a point. Returns the (possibly) moved point and the hint to show. */
export function snapPointWith(sc: SnapContext, p: Point, opts: SnapOptions = {}): { p: Point; hint: SnapHint | null } {
  const prefs = sc.state.snapPrefs;
  if (opts.bypass || !prefs.enabled) return { p, hint: null };
  const tol = snapTol(sc);
  const axes = opts.axes ?? 'xy';
  if (axes === 'xy') {
    const pt = nearestPoint(sc, p, tol, opts);
    if (pt) return { p: { ...pt.p }, hint: { x: null, y: null, point: { p: { ...pt.p }, kind: pt.kind } } };
  }
  const lx = axes !== 'y' ? axisCandidates(sc, 'x', p.x, tol, opts.exclude, opts.excludeGuide) : null;
  const ly = axes !== 'x' ? axisCandidates(sc, 'y', p.y, tol, opts.exclude, opts.excludeGuide) : null;
  if (!lx && !ly) return { p, hint: null };
  const q = { x: lx ? lx.v : p.x, y: ly ? ly.v : p.y };
  return { p: q, hint: { x: lx ? { at: lx.v, kind: lx.kind } : null, y: ly ? { at: ly.v, kind: ly.kind } : null, point: null } };
}

export function snapPoint(ctx: ToolContext, p: Point, opts: SnapOptions = {}): { p: Point; hint: SnapHint | null } {
  return snapPointWith(snapContext(ctx), p, opts);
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
  return {
    dx: bx?.d ?? 0,
    dy: by?.d ?? 0,
    hint: { x: bx ? { at: bx.l.v, kind: bx.l.kind } : null, y: by ? { at: by.l.v, kind: by.l.kind } : null, point: null },
  };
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
