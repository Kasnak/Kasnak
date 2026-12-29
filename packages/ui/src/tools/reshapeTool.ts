// Reshape (N; double-click an object): edit the points of any object.
//   paths      – every subpath (outline and holes): drag points and handles, click the outline to
//                add a point (Alt+click = curve point), drag a segment to bend it
//   satin      – both rails like paths, plus the rungs (stitch direction): drag a rung end (it
//                slides along its rail; Alt = free), click a rung to select it, Ctrl+click a
//                rail to add a rung there, Delete removes selected rungs
//   text       – a text on a path: its baseline
//   stitches   – imported / manual stitches: select (click, Shift+click, box), move, delete
//                needle points; click a stitch line to insert a stitch there
// Shared: box selection and Shift+click for several points, arrows nudge 0.1 mm (Shift 1 mm),
// Delete removes, C (or the context menu) toggles corner / curve with the tracing smoothness,
// dragged points snap to tracing-image edges and to other points (Alt = free), the entry / exit
// (sewing start and end) can be dragged, the stitch-angle handle works as with Select.
// Drags preview live (controller.preview, throttled) and commit on release as one undo step
// "Reshape". Esc or Enter leaves.

import type { Affine, KObject, ObjectId, Path, Point, StitchCmd } from '@kasnak/engine-api';
import { createStore, type StoreApi } from 'zustand/vanilla';
import { cmdLabel } from '../app/labels';
import { segmentCubic, transformPath } from '../lib/bezier';
import { applyAffine, dist, IDENTITY_AFFINE, invert, rectContainsPoint, rectFromPoints, snapAngle } from '../lib/geometry';
import { deepClone, normalizeStitchAngle, objectAngle, withAngle } from '../lib/objects';
import { CMD_JUMP, CMD_STITCH, decodeBuffer, type DecodedStitches } from '../lib/stitchBuffer';
import type { Controller } from '../store/controller';
import { createAutoScroller } from './autoScroll';
import { snapWorldToEdge } from './edgeSnap';
import { angleObject, HANDLE_HIT_PX, stateAngleHandle } from './handles';
import { curveNodes, sharpenNode } from './arcs';
import { bendSegment, insertNode, mirrorHandle, nearestOnLine, nearestOnPath } from './reshapeGeometry';
import type { ReshapePreview } from './reshapeModel';
import { roundnessOf, tensionFor } from './spline';
import { loadTracePrefs } from './tracePrefs';
import type { CanvasPointer, Tool, ToolContext, ToolMenuItem } from './types';
import { isWeakSnap, showSnapHint, snapPoint } from './snap';
// shaping builders: live round corners (a handle inside each sharp corner)
import { mapPath } from '../lib/bezier';
import { formatLength } from '../lib/units';
import { cornerKey, maxTangent, radiusOf, roundCorners, sharpCorners, type Corner } from '../builders/roundCorners';
import { reach } from '../lib/fingers';

const HIT_PX = 8;
const SEG_PX = 6;
const MAGNET_PX = 8;
const DRAG_PX = 3;
const NUDGE_COMMIT_MS = 450;
/** Screen offset of the entry / exit flags from their points. */
export const PIN_FLAG = { entry: { x: -14, y: -16 }, exit: { x: 14, y: -16 } } as const;

type Kind = 'path' | 'column' | 'text' | 'stitches' | 'points';

interface Geo {
  path: Path | null;
  rungs: [Point, Point][];
  stitches: StitchCmd[];
  /** Angle lines (IN-09), shape coordinates. */
  lines?: [Point, Point][];
}

type Drag =
  | { k: 'items'; start: Point; grab: string; grabOrig: Point; orig: Geo; moved: boolean; commitAlways: boolean }
  | { k: 'handle'; sp: number; i: number; which: 'h_in' | 'h_out'; orig: Geo; moved: boolean; start: Point }
  | { k: 'segment'; sp: number; i: number; t: number; at: Point; orig: Geo; moved: boolean; start: Point; alt: boolean }
  | { k: 'marquee'; from: Point; to: Point; add: boolean; moved: boolean; start: Point }
  | { k: 'angle'; angle: number; moved: boolean }
  | { k: 'pin'; which: 'entry' | 'exit'; p: Point; moved: boolean; start: Point }
  | { k: 'corner'; corner: Corner; keys: Set<string>; r: number; orig: Geo; moved: boolean; start: Point };

/** Distance of a round-corner handle from its corner (screen px), and the most handles shown. */
const CORNER_PX = 16;
const MAX_CORNER_HANDLES = 200;

const nodeKey = (sp: number, i: number) => `n${sp}.${i}`;
const rungKey = (r: number, e: 0 | 1) => `r${r}.${e}`;
const stitchKey = (i: number) => `s${i}`;
const lineKey = (l: number, e: 0 | 1) => `g${l}.${e}`;
function parseKey(k: string): { t: 'n'; sp: number; i: number } | { t: 'r'; r: number; e: 0 | 1 } | { t: 's'; i: number } | { t: 'g'; l: number; e: 0 | 1 } {
  if (k[0] === 's') return { t: 's', i: Number(k.slice(1)) };
  const [a, b] = k.slice(1).split('.').map(Number);
  if (k[0] === 'g') return { t: 'g', l: a, e: b as 0 | 1 };
  return k[0] === 'n' ? { t: 'n', sp: a, i: b } : { t: 'r', r: a, e: b as 0 | 1 };
}
const isPositional = (c: StitchCmd) => c.kind === 'stitch' || c.kind === 'jump';
const near = (a: Point, b: Point) => Math.abs(a.x - b.x) < 1e-6 && Math.abs(a.y - b.y) < 1e-6;

// ----- Fix by hand (Issues panel): Edit points with given needle points selected -----------------

interface SelRequest {
  id: ObjectId | null;
  /** Indices into the object's stitch list. */
  stitches: number[];
}
const requests = new WeakMap<Controller, StoreApi<SelRequest>>();
function requestsOf(c: Controller): StoreApi<SelRequest> {
  let st = requests.get(c);
  if (!st) requests.set(c, (st = createStore<SelRequest>()(() => ({ id: null, stitches: [] }))));
  return st;
}

/** Needle points of a stitch-only object (world) with their index in its stitch list. */
function needlePoints(o: KObject): { i: number; p: Point }[] {
  const m = o.transform ?? IDENTITY_AFFINE;
  const sh = o.shape;
  if (sh.type === 'stitches') return sh.stitches.flatMap((c, i) => (isPositional(c) ? [{ i, p: applyAffine(m, c) }] : []));
  if (sh.type === 'points') return sh.points.map((p, i) => ({ i, p: applyAffine(m, p) }));
  return [];
}

/**
 * The object's needle points (indices into its stitch list) sewn at pattern indices [a, b) of the
 * whole design: matched by position, in order, from the object point that starts the longest run
 * of matches (the planner adds jumps, trims and locks around an object's own stitches).
 */
export function patternToObjectStitches(d: DecodedStitches, range: [number, number], own: { i: number; p: Point }[], tol = 0.06): number[] {
  const hit = (i: number, j: number) => Math.abs(d.x[i] - own[j].p.x) <= tol && Math.abs(d.y[i] - own[j].p.y) <= tol;
  const idx: number[] = [];
  for (let i = Math.max(0, range[0]); i < Math.min(range[1], d.count); i++) if (d.kind[i] === CMD_STITCH || d.kind[i] === CMD_JUMP) idx.push(i);
  let start = -1;
  let best = 0;
  for (let j = 0; idx.length && j < own.length; j++) {
    let run = 0;
    while (run < idx.length && j + run < own.length && hit(idx[run], j + run)) run++;
    if (run > best) {
      best = run;
      start = j;
    }
  }
  if (start < 0) return [];
  const out: number[] = [];
  let j = start;
  for (const i of idx)
    for (let k = j; k < Math.min(own.length, j + 8); k++)
      if (hit(i, k)) {
        out.push(own[k].i);
        j = k + 1;
        break;
      }
  return out;
}

/**
 * Open Edit points on object `id` with the needle points sewn at `range` selected (`Warning.stitches`:
 * half-open, indices into the whole design's pattern()). Objects without needle points (all but
 * imported / manual stitches) just open in Edit points.
 */
export function editStitchesAt(c: Controller, id: ObjectId, range: [number, number] | null): void {
  const s = c.store.getState();
  const o = s.design?.objects.find((x) => x.id === id);
  const own = o ? needlePoints(o) : [];
  const stitches = range && s.pattern && own.length ? patternToObjectStitches(decodeBuffer(s.pattern.buffer), range, own) : [];
  requestsOf(c).setState({ id, stitches });
  c.select([id], { exact: true });
  c.setTool('nodes');
}

/** Which shapes Reshape edits (text only on a path baseline; the others show a note). */
export function reshapeKind(o: KObject): Kind | null {
  switch (o.shape.type) {
    case 'path':
    case 'column':
    case 'stitches':
    case 'points':
      return o.shape.type;
    case 'text':
      return 'text';
    default:
      return null;
  }
}

export function createReshapeTool(ctx: ToolContext): Tool {
  let objId: string | null = null;
  let kind: Kind | null = null;
  let transform: Affine = IDENTITY_AFFINE;
  let inv: Affine = IDENTITY_AFFINE;
  let geo: Geo = { path: null, rungs: [], stitches: [] };
  let railSplit = 0;
  let editable = false;
  let sel = new Set<string>();
  let drag: Drag | null = null;
  let hover: { key: string | null; seg: { sp: number; i: number; t: number; p: Point } | null; stitchSeg: { i: number; p: Point } | null; rung: number | null } = {
    key: null,
    seg: null,
    stitchSeg: null,
    rung: null,
  };
  let snapMark: ReshapePreview['snap'] = null;
  let overCorner = false;
  let lastWorld: Point | null = null;
  let nudgeTimer: ReturnType<typeof setTimeout> | null = null;
  let smoothTimer: ReturnType<typeof setTimeout> | null = null;
  let worldPathCache: Path | null = null;
  let unsub: (() => void) | null = null;
  let unsubRequests: (() => void) | null = null;

  const W = (p: Point) => applyAffine(transform, p);
  const L = (p: Point) => applyAffine(inv, p);
  const tension = () => tensionFor(ctx.state().tracePrefs.smoothness);
  const tolMm = (px: number) => ctx.px(px);

  const target = (): KObject | null => {
    const s = ctx.state();
    if (s.selection.length !== 1 || !s.design) return null;
    const o = s.design.objects.find((x) => x.id === s.selection[0]);
    return o && !o.locked && reshapeKind(o) ? o : null;
  };

  const invalidate = () => {
    worldPathCache = null;
  };
  const worldPath = (): Path | null => {
    if (!geo.path) return null;
    if (!worldPathCache) worldPathCache = transformPath(geo.path, transform);
    return worldPathCache;
  };

  // ----- load / build ----------------------------------------------------------------------------

  const load = () => {
    const o = target();
    if (!o) {
      objId = null;
      kind = null;
      geo = { path: null, rungs: [], stitches: [] };
      sel.clear();
      invalidate();
      publish();
      return;
    }
    const same = objId === o.id;
    objId = o.id;
    kind = reshapeKind(o);
    transform = o.transform ?? IDENTITY_AFFINE;
    inv = invert(transform) ?? IDENTITY_AFFINE;
    editable = true;
    const sh = o.shape;
    if (sh.type === 'column') {
      geo = { path: { subpaths: deepClone([...sh.rail_a.subpaths, ...sh.rail_b.subpaths]) }, rungs: deepClone(sh.rungs), stitches: [] };
      railSplit = sh.rail_a.subpaths.length;
    } else if (sh.type === 'path') geo = { path: deepClone(sh.path), rungs: [], stitches: [] };
    else if (sh.type === 'text') {
      editable = sh.baseline.type === 'path';
      geo = { path: sh.baseline.type === 'path' ? deepClone(sh.baseline.path) : null, rungs: [], stitches: [] };
    } else if (sh.type === 'stitches') geo = { path: null, rungs: [], stitches: deepClone(sh.stitches) };
    else if (sh.type === 'points') geo = { path: null, rungs: [], stitches: sh.points.map((p) => ({ x: p.x, y: p.y, kind: 'stitch' as const })) };
    geo.lines = deepClone(o.angle_lines ?? []);
    if (!same) sel.clear();
    else sel = new Set([...sel].filter(valid));
    const req = requestsOf(ctx.controller).getState();
    if (req.id === o.id) {
      sel = new Set(req.stitches.map(stitchKey).filter(valid));
      requestsOf(ctx.controller).setState({ id: null, stitches: [] });
    }
    invalidate();
    publish();
  };

  const valid = (k: string): boolean => {
    const r = parseKey(k);
    if (r.t === 'n') return !!geo.path?.subpaths[r.sp]?.nodes[r.i];
    if (r.t === 'r') return !!geo.rungs[r.r];
    if (r.t === 'g') return !!geo.lines?.[r.l];
    return !!geo.stitches[r.i] && isPositional(geo.stitches[r.i]);
  };

  const objectWith = (g: Geo): KObject | null => {
    const found = ctx.state().design?.objects.find((x) => x.id === objId);
    if (!found) return null;
    // Angle lines (IN-09) travel with the object; none stays "none" (unchanged objects stay equal).
    const o: KObject = g.lines && (g.lines.length || found.angle_lines) ? { ...found, angle_lines: deepClone(g.lines) } : found;
    const sh = o.shape;
    switch (sh.type) {
      case 'path':
        return g.path ? { ...o, shape: { type: 'path', path: deepClone(g.path) } } : o;
      case 'column':
        return g.path
          ? {
              ...o,
              shape: {
                type: 'column',
                rail_a: { subpaths: deepClone(g.path.subpaths.slice(0, railSplit)) },
                rail_b: { subpaths: deepClone(g.path.subpaths.slice(railSplit)) },
                rungs: deepClone(g.rungs),
              },
            }
          : o;
      case 'text':
        return g.path ? { ...o, shape: { ...sh, baseline: { type: 'path', path: deepClone(g.path) } } } : o;
      case 'stitches':
        return { ...o, shape: { type: 'stitches', stitches: deepClone(g.stitches) } };
      case 'points':
        return { ...o, shape: { type: 'points', points: g.stitches.map((c) => ({ x: c.x, y: c.y })) } };
      default:
        return o;
    }
  };

  const previewNow = () => {
    const o = objectWith(geo);
    if (o) ctx.controller.preview({ type: 'update_object', object: o });
  };

  const commit = (labelKey: string) => {
    const id = objId;
    const o = objectWith(geo);
    if (!id || !o) return;
    // A refused change (engine error): show the object as it is again.
    void ctx.controller.updateObjects([id], () => o, cmdLabel(labelKey), { endPreview: true }).then((ok) => {
      if (!ok && !drag) load();
    });
  };

  const flushNudge = () => {
    if (nudgeTimer === null) return;
    clearTimeout(nudgeTimer);
    nudgeTimer = null;
    commit('cmd.reshape');
  };
  const flushSmooth = () => {
    if (smoothTimer === null) return;
    clearTimeout(smoothTimer);
    smoothTimer = null;
    commit('cmd.reshape');
  };

  // ----- items -------------------------------------------------------------------------------------

  /** Local position of an item. */
  const itemPos = (k: string, g: Geo = geo): Point | null => {
    const r = parseKey(k);
    if (r.t === 'n') return g.path?.subpaths[r.sp]?.nodes[r.i]?.p ?? null;
    if (r.t === 'r') return g.rungs[r.r]?.[r.e] ?? null;
    if (r.t === 'g') return g.lines?.[r.l]?.[r.e] ?? null;
    const c = g.stitches[r.i];
    return c ? { x: c.x, y: c.y } : null;
  };

  const allItems = (): string[] => {
    const out: string[] = [];
    geo.path?.subpaths.forEach((sp, s) => sp.nodes.forEach((_, i) => out.push(nodeKey(s, i))));
    geo.rungs.forEach((_, r) => out.push(rungKey(r, 0), rungKey(r, 1)));
    geo.stitches.forEach((c, i) => isPositional(c) && out.push(stitchKey(i)));
    geo.lines?.forEach((_, l) => out.push(lineKey(l, 0), lineKey(l, 1)));
    return out;
  };

  /** Move the given items by a local delta, from the snapshot `orig` (rungs on moved rail nodes follow). */
  const moveItems = (orig: Geo, keys: Iterable<string>, d: Point): Geo => {
    const g: Geo = { path: orig.path ? deepClone(orig.path) : null, rungs: deepClone(orig.rungs), stitches: orig.stitches.map((c) => ({ ...c })), lines: deepClone(orig.lines ?? []) };
    const tr = (p: Point): Point => ({ x: p.x + d.x, y: p.y + d.y });
    const movedRungEnds = new Set<string>();
    const ks = [...keys];
    for (const k of ks) {
      const r = parseKey(k);
      if (r.t === 'r') {
        if (!g.rungs[r.r]) continue;
        g.rungs[r.r][r.e] = tr(orig.rungs[r.r][r.e]);
        movedRungEnds.add(k);
      } else if (r.t === 'g') {
        const ol = orig.lines?.[r.l];
        if (ol && g.lines?.[r.l]) g.lines[r.l][r.e] = tr(ol[r.e]);
      } else if (r.t === 's') {
        const c = g.stitches[r.i];
        if (c) {
          c.x = orig.stitches[r.i].x + d.x;
          c.y = orig.stitches[r.i].y + d.y;
        }
      }
    }
    for (const k of ks) {
      const r = parseKey(k);
      if (r.t !== 'n' || !g.path) continue;
      const n = g.path.subpaths[r.sp]?.nodes[r.i];
      const o = orig.path?.subpaths[r.sp]?.nodes[r.i];
      if (!n || !o) continue;
      n.p = tr(o.p);
      if (o.h_in) n.h_in = tr(o.h_in);
      if (o.h_out) n.h_out = tr(o.h_out);
      // rungs attached to this rail node move with it
      orig.rungs.forEach((rg, ri) =>
        ([0, 1] as const).forEach((e) => {
          const rk = rungKey(ri, e);
          if (!movedRungEnds.has(rk) && near(rg[e], o.p)) {
            g.rungs[ri][e] = tr(rg[e]);
            movedRungEnds.add(rk);
          }
        }),
      );
    }
    return g;
  };

  // ----- hit testing (screen tolerance, world space) -------------------------------------------

  const screenOf = (local: Point) => ctx.toScreen(W(local));

  const hitHandle = (screen: Point): { sp: number; i: number; which: 'h_in' | 'h_out' } | null => {
    if (!geo.path) return null;
    for (const k of sel) {
      const r = parseKey(k);
      if (r.t !== 'n') continue;
      const n = geo.path.subpaths[r.sp]?.nodes[r.i];
      if (!n) continue;
      for (const which of ['h_in', 'h_out'] as const) {
        const h = n[which];
        if (h && dist(screenOf(h), screen) <= reach(HIT_PX)) return { sp: r.sp, i: r.i, which };
      }
    }
    return null;
  };

  const hitItem = (screen: Point, world: Point): string | null => {
    let best: string | null = null;
    let bd = reach(HIT_PX);
    // Rail points win over rung ends sitting on them (strictly nearer needed to switch).
    const consider = (k: string, local: Point) => {
      const d = dist(screenOf(local), screen);
      if (d < bd || (d <= bd && best === null)) {
        bd = d;
        best = k;
      }
    };
    geo.path?.subpaths.forEach((sp, s) => sp.nodes.forEach((n, i) => consider(nodeKey(s, i), n.p)));
    geo.rungs.forEach((rg, r) => {
      consider(rungKey(r, 0), rg[0]);
      consider(rungKey(r, 1), rg[1]);
    });
    geo.lines?.forEach((ln, l) => {
      consider(lineKey(l, 0), ln[0]);
      consider(lineKey(l, 1), ln[1]);
    });
    if (geo.stitches.length) {
      // many points: compare in world mm first
      const tol = tolMm(reach(HIT_PX));
      geo.stitches.forEach((c, i) => {
        if (!isPositional(c)) return;
        const w = W(c);
        if (Math.abs(w.x - world.x) > tol || Math.abs(w.y - world.y) > tol) return;
        consider(stitchKey(i), c);
      });
    }
    return best;
  };

  const hitSegment = (world: Point) => {
    const wp = worldPath();
    if (!wp) return null;
    const h = nearestOnPath(wp, world, tolMm(reach(SEG_PX)));
    return h ? { sp: h.sp, i: h.i, t: h.t, p: h.p } : null;
  };

  const hitRung = (world: Point): number | null => {
    let best: number | null = null;
    let bd = tolMm(reach(SEG_PX));
    geo.rungs.forEach((rg, r) => {
      const d = nearestOnLine(W(rg[0]), W(rg[1]), world).d;
      if (d <= bd) {
        bd = d;
        best = r;
      }
    });
    return best;
  };

  const hitStitchSeg = (world: Point): { i: number; p: Point } | null => {
    const tol = tolMm(reach(SEG_PX));
    let best: { i: number; p: Point; d: number } | null = null;
    const st = geo.stitches;
    for (let i = 0; i + 1 < st.length; i++) {
      if (!isPositional(st[i]) || st[i + 1].kind !== 'stitch') continue;
      const a = W(st[i]);
      const b = W(st[i + 1]);
      if (Math.min(a.x, b.x) - tol > world.x || Math.max(a.x, b.x) + tol < world.x || Math.min(a.y, b.y) - tol > world.y || Math.max(a.y, b.y) + tol < world.y) continue;
      const h = nearestOnLine(a, b, world);
      if (h.d <= tol && (!best || h.d < best.d)) best = { i, p: h.p, d: h.d };
    }
    return best ? { i: best.i, p: best.p } : null;
  };

  const pinMarks = () => {
    const s = ctx.state();
    const o = s.design?.objects.find((x) => x.id === objId);
    if (!o) return { start: null, end: null };
    let first: Point | null = null;
    let dir: Point | null = null;
    let last: Point | null = null;
    const buf = s.overlayBuffer;
    if (buf && buf.byteLength >= 12) {
      const d = decodeBuffer(buf);
      for (let i = 0; i < d.count; i++) {
        if (d.kind[i] !== CMD_STITCH && d.kind[i] !== CMD_JUMP) continue;
        if (!first) first = { x: d.x[i], y: d.y[i] };
        else if (!dir && Math.hypot(d.x[i] - first.x, d.y[i] - first.y) > 0.8) {
          const l = Math.hypot(d.x[i] - first.x, d.y[i] - first.y);
          dir = { x: (d.x[i] - first.x) / l, y: (d.y[i] - first.y) / l };
        }
        last = { x: d.x[i], y: d.y[i] };
      }
    }
    const pd = drag?.k === 'pin' ? drag : null;
    const entry = pd?.which === 'entry' ? pd.p : (o.entry ?? first);
    const exit = pd?.which === 'exit' ? pd.p : (o.exit ?? last);
    return {
      start: entry ? { p: entry, dir: o.entry || pd?.which === 'entry' ? null : dir, pinned: !!o.entry || pd?.which === 'entry' } : null,
      end: exit ? { p: exit, pinned: !!o.exit || pd?.which === 'exit' } : null,
    };
  };

  /** The start / end markers are grabbed by a small flag beside the point (points stay clickable). */
  const hitPin = (screen: Point): 'entry' | 'exit' | null => {
    const m = pinMarks();
    const flag = (p: Point, o: Point) => {
      const s = ctx.toScreen(p);
      return dist({ x: s.x + o.x, y: s.y + o.y }, screen) <= reach(HIT_PX);
    };
    if (m.start && flag(m.start.p, PIN_FLAG.entry)) return 'entry';
    if (m.end && flag(m.end.p, PIN_FLAG.exit)) return 'exit';
    return null;
  };

  const angleKnobAt = (screen: Point): boolean => {
    const h = stateAngleHandle(ctx.state(), ctx.toScreen);
    return !!h && dist(h.knob, screen) <= reach(HANDLE_HIT_PX) + 2;
  };

  // ----- snapping -------------------------------------------------------------------------------

  /**
   * Snap the grabbed point (world): other points of this object (magnet) > other objects' points,
   * centres / edges and guides (CV-06) > tracing-image edges > grid > free. Alt = free. Smart
   * guides add rays from where the point was (`from`, world); Shift keeps to them.
   */
  const snapGrab = (world: Point, screen: Point, alt: boolean, grab: string, from?: Point, shift = false): Point => {
    snapMark = null;
    showSnapHint(ctx, null);
    if (alt) return world;
    const exclude = objId ? new Set([objId]) : undefined;
    if (shift && from) {
      const r = snapPoint(ctx, world, { exclude, from, shift });
      showSnapHint(ctx, r.hint);
      return r.p;
    }
    let best: Point | null = null;
    let bd = reach(MAGNET_PX);
    geo.path?.subpaths.forEach((sp, s) =>
      sp.nodes.forEach((n, i) => {
        const k = nodeKey(s, i);
        if (sel.has(k) || k === grab) return;
        const w = W(n.p);
        const d = dist(ctx.toScreen(w), screen);
        if (d < bd) {
          bd = d;
          best = w;
        }
      }),
    );
    if (best) {
      snapMark = { p: best, kind: 'node' };
      return best;
    }
    const sn = snapPoint(ctx, world, { exclude, from });
    if (sn.hint && !isWeakSnap(sn.hint)) {
      showSnapHint(ctx, sn.hint);
      return sn.p;
    }
    if (parseKey(grab).t === 'n') {
      const e = snapWorldToEdge(ctx, world, 10, () => publish());
      if (e) {
        snapMark = { p: e, kind: 'edge' };
        return e;
      }
    }
    showSnapHint(ctx, sn.hint);
    return sn.p;
  };

  // ----- round corners ------------------------------------------------------------------------------

  const bisector = (c: Corner): Point => {
    const x = c.u.x + c.v.x;
    const y = c.u.y + c.v.y;
    const l = Math.hypot(x, y) || 1;
    return { x: x / l, y: y / l };
  };
  /** Handle of a corner rounded with radius r: the arc centre's line, CORNER_PX further in (world). */
  const cornerHandleAt = (c: Corner, r: number): Point => {
    const b = bisector(c);
    const d = r / Math.sin(c.half) + tolMm(CORNER_PX);
    return { x: c.p.x + b.x * d, y: c.p.y + b.y * d };
  };
  /** Sharp corners of an edited path whose sides are long enough on screen for a handle. */
  const roundable = (): Corner[] => {
    const wp = kind === 'path' && editable ? worldPath() : null;
    if (!wp) return [];
    const min = tolMm(CORNER_PX * 2);
    return sharpCorners(wp)
      .filter((c) => Math.min(c.prevLen, c.nextLen) >= min)
      .slice(0, MAX_CORNER_HANDLES);
  };
  const cornerRadiusPx = () => (ctx.state().touchMode ? 11 : 6);
  const hitCorner = (screen: Point): Corner | null => {
    let best: Corner | null = null;
    let bd = cornerRadiusPx() + 1;
    for (const c of roundable()) {
      const d = dist(ctx.toScreen(cornerHandleAt(c, 0)), screen);
      if (d < bd) {
        bd = d;
        best = c;
      }
    }
    return best;
  };

  // ----- overlay ----------------------------------------------------------------------------------

  const publish = () => {
    const s = ctx.state();
    const o = s.design?.objects.find((x) => x.id === objId);
    if (!objId || !kind || !o) {
      if (s.toolPreview !== null) ctx.store.setState({ toolPreview: null });
      return;
    }
    const wp = worldPath();
    const nodes: ReshapePreview['nodes'] = [];
    const handles: [Point, Point][] = [];
    geo.path?.subpaths.forEach((sp, si) =>
      sp.nodes.forEach((n, i) => {
        const selected = sel.has(nodeKey(si, i));
        const w = W(n.p);
        nodes.push({ p: w, curve: n.kind !== 'corner', selected, first: i === 0 && !sp.closed });
        if (selected) {
          if (n.h_in && (sp.closed || i > 0)) handles.push([w, W(n.h_in)]);
          if (n.h_out && (sp.closed || i < sp.nodes.length - 1)) handles.push([w, W(n.h_out)]);
        }
      }),
    );
    const rungs = geo.rungs.map((rg, r) => ({ a: W(rg[0]), b: W(rg[1]), selA: sel.has(rungKey(r, 0)), selB: sel.has(rungKey(r, 1)) }));
    const angleLines = (geo.lines ?? []).map((ln, l) => ({ a: W(ln[0]), b: W(ln[1]), selA: sel.has(lineKey(l, 0)), selB: sel.has(lineKey(l, 1)) }));
    const stitches: Point[] = [];
    const stitchSel: number[] = [];
    geo.stitches.forEach((c, i) => {
      if (!isPositional(c)) return;
      if (sel.has(stitchKey(i))) stitchSel.push(stitches.length);
      stitches.push(W(c));
    });
    let hoverSeg: Path | null = null;
    let hoverPoint: Point | null = null;
    if (!drag && wp && hover.seg && !hover.key) {
      const sp = wp.subpaths[hover.seg.sp];
      const a = sp.nodes[hover.seg.i];
      const b = sp.nodes[(hover.seg.i + 1) % sp.nodes.length];
      hoverSeg = { subpaths: [{ closed: false, nodes: [a, b] }] };
      hoverPoint = hover.seg.p;
    } else if (!drag && hover.stitchSeg && !hover.key) hoverPoint = hover.stitchSeg.p;
    const pins = drag && drag.k !== 'pin' && drag.k !== 'angle' && drag.k !== 'marquee' ? { start: null, end: null } : pinMarks();
    const box = s.bounds[objId];
    const preview: ReshapePreview = {
      kind: 'reshape',
      path: wp,
      nodes,
      handles,
      rungs,
      angleLines,
      stitches,
      stitchSel,
      hoverSeg,
      hoverPoint,
      marquee: drag?.k === 'marquee' && drag.moved ? rectFromPoints(drag.from, drag.to) : null,
      snap: drag?.k === 'items' && drag.moved ? snapMark : null,
      start: pins.start,
      end: pins.end,
      note: editable ? null : 'nodes.textNoPath',
      noteAt: !editable && box ? { x: (box.min.x + box.max.x) / 2, y: box.max.y } : null,
      corners: drag?.k === 'corner' ? [{ p: cornerHandleAt(drag.corner, drag.r), active: true }] : drag ? [] : roundable().map((c) => ({ p: cornerHandleAt(c, 0), active: false })),
      cornerSize: cornerRadiusPx() - 1.5,
      cornerLabel:
        drag?.k === 'corner' && drag.moved
          ? { p: cornerHandleAt(drag.corner, drag.r), text: formatLength(drag.r, s.lengthUnit, { locale: s.language, decimals: 2, withUnit: true }) }
          : null,
    };
    ctx.store.setState({ toolPreview: preview });
  };

  // ----- edits ---------------------------------------------------------------------------------------

  const selectedNodes = (): { sp: number; i: number }[] =>
    [...sel]
      .map(parseKey)
      .filter((r): r is { t: 'n'; sp: number; i: number } => r.t === 'n')
      .map((r) => ({ sp: r.sp, i: r.i }));

  const setKind = (curve: boolean): boolean => {
    const ns = selectedNodes();
    if (!ns.length || !geo.path) return false;
    flushNudge();
    geo.path.subpaths.forEach((sub, sp) => {
      const which = ns.filter((r) => r.sp === sp && sub.nodes[r.i]).map((r) => r.i);
      if (curve) curveNodes(sub.nodes, which, sub.closed, roundnessOf(tension()));
      else for (const i of which) sharpenNode(sub.nodes, i, sub.closed);
    });
    invalidate();
    publish();
    commit('cmd.nodeType');
    return true;
  };

  const toggleKind = (): boolean => {
    const ns = selectedNodes();
    if (!ns.length || !geo.path) return false;
    const anyCorner = ns.some(({ sp, i }) => geo.path!.subpaths[sp]?.nodes[i]?.kind === 'corner');
    return setKind(anyCorner);
  };

  const deleteSelected = (): boolean => {
    if (!sel.size) return false;
    flushNudge();
    const g: Geo = { path: geo.path ? deepClone(geo.path) : null, rungs: deepClone(geo.rungs), stitches: geo.stitches.map((c) => ({ ...c })), lines: deepClone(geo.lines ?? []) };
    const parsed = [...sel].map(parseKey);
    // stitches
    const sIdx = new Set(parsed.filter((r) => r.t === 's').map((r) => (r as { i: number }).i));
    if (sIdx.size) {
      const left = g.stitches.filter((_, i) => !sIdx.has(i));
      const minLeft = kind === 'points' ? 2 : 1;
      if (left.filter(isPositional).length < minLeft) {
        ctx.controller.toast('info', ctx.t('nodes.tooFewStitches'));
        return true;
      }
      g.stitches = left;
    }
    // rungs
    const rIdx = new Set(parsed.filter((r) => r.t === 'r').map((r) => (r as { r: number }).r));
    const gIdx = new Set(parsed.filter((r) => r.t === 'g').map((r) => (r as { l: number }).l));
    if (gIdx.size) g.lines = (g.lines ?? []).filter((_, l) => !gIdx.has(l));
    // nodes, per subpath (from the end so indices stay valid)
    const removedPts: Point[] = [];
    let refused = false;
    if (g.path) {
      const bySp = new Map<number, number[]>();
      for (const r of parsed) if (r.t === 'n') bySp.set(r.sp, [...(bySp.get(r.sp) ?? []), r.i]);
      const dropSubpaths: number[] = [];
      for (const [sp, idx] of bySp) {
        const sub = g.path.subpaths[sp];
        if (!sub) continue;
        const min = sub.closed ? 3 : 2;
        const remaining = sub.nodes.length - idx.length;
        if (remaining >= min) {
          for (const i of [...idx].sort((a, b) => b - a)) removedPts.push(...sub.nodes.splice(i, 1).map((n) => n.p));
          continue;
        }
        // A whole hole / extra subpath of a shape may go; its last outline, a satin rail or a
        // text baseline may not.
        const others = g.path.subpaths.length - dropSubpaths.length > 1;
        if (kind === 'path' && others) {
          dropSubpaths.push(sp);
          removedPts.push(...sub.nodes.map((n) => n.p));
        } else refused = true;
      }
      for (const sp of dropSubpaths.sort((a, b) => b - a)) g.path.subpaths.splice(sp, 1);
    }
    g.rungs = g.rungs.filter((rg, r) => !rIdx.has(r) && !removedPts.some((p) => near(rg[0], p) || near(rg[1], p)));
    if (refused) ctx.controller.toast('info', ctx.t('nodes.tooFew'));
    const changed = JSON.stringify(g) !== JSON.stringify(geo);
    if (!changed) return true;
    geo = g;
    sel.clear();
    invalidate();
    publish();
    commit('cmd.deleteNode');
    return true;
  };

  const nudge = (dxWorld: number, dyWorld: number) => {
    if (!sel.size) return false;
    const a = L({ x: 0, y: 0 });
    const b = L({ x: dxWorld, y: dyWorld });
    const d = { x: b.x - a.x, y: b.y - a.y };
    geo = moveItems(geo, sel, d);
    invalidate();
    publish();
    previewNow();
    if (nudgeTimer !== null) clearTimeout(nudgeTimer);
    nudgeTimer = setTimeout(() => {
      nudgeTimer = null;
      commit('cmd.reshape');
    }, NUDGE_COMMIT_MS);
    return true;
  };

  /** Satin column: add a rung from the rail point nearest `world` to the nearest point of the other rail. */
  const addRungAt = (world: Point): boolean => {
    if (kind !== 'column' || !geo.path) return false;
    const local = L(world);
    const h = nearestOnPath(geo.path, local);
    if (!h) return false;
    const onA = h.sp < railSplit;
    const other = nearestOnPath(geo.path, h.p, Infinity, (sp) => (onA ? sp >= railSplit : sp < railSplit));
    if (!other) return false;
    const rung: [Point, Point] = onA ? [h.p, other.p] : [other.p, h.p];
    // Keep the rungs in order along rail A (the stitch direction blends between neighbours).
    const path = geo.path;
    const along = (p: Point) => {
      const q = nearestOnPath(path, p, Infinity, (sp) => sp < railSplit);
      return q ? q.sp * 1e6 + q.i + q.t : 0;
    };
    const rungs = [...geo.rungs, rung].sort((a, b) => along(a[0]) - along(b[0]));
    const ri = rungs.indexOf(rung);
    geo = { ...geo, rungs };
    sel = new Set([rungKey(ri, 0), rungKey(ri, 1)]);
    invalidate();
    publish();
    commit('cmd.addRung');
    return true;
  };

  const selectAll = () => {
    sel = new Set(allItems());
    publish();
    return true;
  };

  const leave = () => {
    flushNudge();
    flushSmooth();
    ctx.controller.setTool('select');
    return true;
  };

  // ----- pointer ------------------------------------------------------------------------------------

  const scroller = createAutoScroller(ctx, () => !!drag && drag.k !== 'angle');

  const updateHover = (e: CanvasPointer) => {
    const key = editable ? hitItem(e.screen, e.world) : null;
    const seg = !key && editable && geo.path ? hitSegment(e.world) : null;
    const stitchSeg = !key && editable && geo.stitches.length && geo.stitches.length <= 60000 ? hitStitchSeg(e.world) : null;
    const rung = !key && !seg && kind === 'column' ? hitRung(e.world) : null;
    overCorner = !key && editable && !!hitCorner(e.screen);
    const changed = key !== hover.key || JSON.stringify(seg) !== JSON.stringify(hover.seg) || JSON.stringify(stitchSeg) !== JSON.stringify(hover.stitchSeg) || rung !== hover.rung;
    hover = { key, seg, stitchSeg, rung };
    if (changed) publish();
  };

  const snapshot = (): Geo => ({ path: geo.path ? deepClone(geo.path) : null, rungs: deepClone(geo.rungs), stitches: geo.stitches.map((c) => ({ ...c })), lines: deepClone(geo.lines ?? []) });

  function down(e: CanvasPointer) {
    if (e.button !== 0) return;
    lastWorld = e.world;
    flushNudge();
    flushSmooth();
    if (!objId) {
      // Pick an object to reshape.
      void ctx.controller.hitTest(e.world, ctx.px(reach(5))).then((id) => {
        if (id) ctx.controller.select([id]);
      });
      return;
    }
    // Priority: handles > points > entry / exit flags > stitch-angle knob > lines > box selection.
    const h = editable ? hitHandle(e.screen) : null;
    if (h) {
      drag = { k: 'handle', ...h, orig: snapshot(), moved: false, start: e.screen };
      return;
    }
    const key = editable ? hitItem(e.screen, e.world) : null;
    const corner = !key && editable ? hitCorner(e.screen) : null;
    if (corner) {
      // the corner's point selected: every selected sharp corner rounds with it
      const own = nodeKey(corner.sp, corner.i);
      const keys = new Set([cornerKey(corner.sp, corner.i)]);
      if (sel.has(own)) for (const c of roundable()) if (sel.has(nodeKey(c.sp, c.i))) keys.add(cornerKey(c.sp, c.i));
      drag = { k: 'corner', corner, keys, r: 0, orig: snapshot(), moved: false, start: e.screen };
      publish();
      return;
    }
    if (!key) {
      const pin = hitPin(e.screen);
      if (pin) {
        drag = { k: 'pin', which: pin, p: e.world, moved: false, start: e.screen };
        return;
      }
      if (angleKnobAt(e.screen)) {
        const o = angleObject(ctx.state());
        if (o) {
          drag = { k: 'angle', angle: objectAngle(o) ?? 0, moved: false };
          return;
        }
      }
    }
    if (!editable) {
      drag = { k: 'marquee', from: e.world, to: e.world, add: e.shift, moved: false, start: e.screen };
      return;
    }
    if (key) {
      if (e.shift) {
        if (sel.has(key)) sel.delete(key);
        else sel.add(key);
      } else if (!sel.has(key)) sel = new Set([key]);
      publish();
      if (!sel.has(key)) return; // Shift+click deselected it
      drag = { k: 'items', start: e.screen, grab: key, grabOrig: itemPos(key)!, orig: snapshot(), moved: false, commitAlways: false };
      return;
    }
    if (kind === 'column' && e.mod) {
      addRungAt(e.world);
      return;
    }
    const seg = geo.path ? hitSegment(e.world) : null;
    if (seg) {
      drag = { k: 'segment', sp: seg.sp, i: seg.i, t: seg.t, at: L(seg.p), orig: snapshot(), moved: false, start: e.screen, alt: e.alt };
      return;
    }
    const rung = kind === 'column' ? hitRung(e.world) : null;
    if (rung !== null) {
      const ks = [rungKey(rung, 0), rungKey(rung, 1)];
      if (e.shift) ks.forEach((k) => sel.add(k));
      else sel = new Set(ks);
      publish();
      drag = { k: 'items', start: e.screen, grab: ks[0], grabOrig: itemPos(ks[0])!, orig: snapshot(), moved: false, commitAlways: false };
      return;
    }
    const ss = geo.stitches.length ? hitStitchSeg(e.world) : null;
    if (ss) {
      // Insert a needle point on the stitch line; dragging moves it right away.
      const local = L(ss.p);
      geo.stitches.splice(ss.i + 1, 0, { x: local.x, y: local.y, kind: 'stitch' });
      const k = stitchKey(ss.i + 1);
      sel = new Set([k]);
      invalidate();
      publish();
      drag = { k: 'items', start: e.screen, grab: k, grabOrig: local, orig: snapshot(), moved: false, commitAlways: true };
      return;
    }
    drag = { k: 'marquee', from: e.world, to: e.world, add: e.shift, moved: false, start: e.screen };
  }

  function move(e: CanvasPointer) {
    lastWorld = e.world;
    if (!drag) {
      if (objId) updateHover(e);
      return;
    }
    scroller.update(e.screen, e.buttons !== 0);
    const d = drag;
    switch (d.k) {
      case 'items': {
        if (!d.moved && dist(e.screen, d.start) <= reach(DRAG_PX)) return;
        d.moved = true;
        const r = parseKey(d.grab);
        let targetLocal: Point;
        if (r.t === 'r' && !e.alt && geo.path) {
          // a rung end slides along its rail
          const h = nearestOnPath(d.orig.path ?? geo.path, L(e.world), Infinity, (sp) => (r.e === 0 ? sp < railSplit : sp >= railSplit));
          targetLocal = h ? h.p : L(e.world);
          snapMark = null;
        } else targetLocal = L(snapGrab(e.world, e.screen, e.alt, d.grab, W(d.grabOrig), e.shift));
        const delta = { x: targetLocal.x - d.grabOrig.x, y: targetLocal.y - d.grabOrig.y };
        // Dragging one end of a selected rung turns that rung (its other end stays).
        let keys: Set<string> = sel;
        if (r.t === 'r' && sel.size === 2 && sel.has(rungKey(r.r, r.e === 0 ? 1 : 0))) keys = new Set([d.grab]);
        geo = moveItems(d.orig, keys, delta);
        // Rung ends belong on their rails.
        if (kind === 'column' && !e.alt && geo.path) {
          const path = geo.path;
          for (const k of keys) {
            const q = parseKey(k);
            if (q.t !== 'r' || !geo.rungs[q.r]) continue;
            const h = nearestOnPath(path, geo.rungs[q.r][q.e], Infinity, (sp) => (q.e === 0 ? sp < railSplit : sp >= railSplit));
            if (h) geo.rungs[q.r][q.e] = h.p;
          }
        }
        invalidate();
        publish();
        previewNow();
        return;
      }
      case 'handle': {
        if (!d.moved && dist(e.screen, d.start) <= reach(DRAG_PX)) return;
        d.moved = true;
        const g = deepClone(d.orig);
        const n = g.path?.subpaths[d.sp]?.nodes[d.i];
        if (!n) return;
        // the handle snaps (smart guides: rays from its point, Shift keeps to them; Ctrl = free)
        const r = snapPoint(ctx, e.world, { bypass: e.mod, from: W(n.p), shift: e.shift, exclude: objId ? new Set([objId]) : undefined });
        showSnapHint(ctx, r.hint);
        n[d.which] = L(r.p);
        if (e.alt) n.kind = 'corner';
        else mirrorHandle(n, d.which);
        geo = { ...geo, path: g.path };
        invalidate();
        publish();
        previewNow();
        return;
      }
      case 'segment': {
        if (!d.moved && dist(e.screen, d.start) <= reach(DRAG_PX)) return;
        d.moved = true;
        const g = deepClone(d.orig);
        const sub = g.path?.subpaths[d.sp];
        const osub = d.orig.path?.subpaths[d.sp];
        if (!sub || !osub) return;
        const j = (d.i + 1) % sub.nodes.length;
        const local = L(e.world);
        bendSegment(sub.nodes[d.i], sub.nodes[j], segmentCubic(osub.nodes[d.i], osub.nodes[j]), d.t, { x: local.x - d.at.x, y: local.y - d.at.y });
        geo = { ...geo, path: g.path };
        invalidate();
        publish();
        previewNow();
        return;
      }
      case 'corner': {
        if (!d.moved && dist(e.screen, d.start) <= reach(DRAG_PX)) return;
        d.moved = true;
        const c = d.corner;
        const b = bisector(c);
        const along = (e.world.x - c.p.x) * b.x + (e.world.y - c.p.y) * b.y - tolMm(CORNER_PX);
        const n = d.orig.path?.subpaths[c.sp]?.nodes.length ?? 0;
        const rMax = radiusOf(c, maxTangent(c, d.keys.has(cornerKey(c.sp, (c.i - 1 + n) % n)), d.keys.has(cornerKey(c.sp, (c.i + 1) % n))));
        let r = Math.min(rMax, Math.max(0, along * Math.sin(c.half)));
        if (e.shift) r = Math.min(rMax, Math.round(r * 2) / 2);
        d.r = r;
        if (d.orig.path) geo = { ...geo, path: mapPath(roundCorners(transformPath(d.orig.path, transform), r, 'round', (sp, i) => d.keys.has(cornerKey(sp, i))), L) };
        invalidate();
        publish();
        previewNow();
        return;
      }
      case 'marquee':
        if (!d.moved && dist(e.screen, d.start) <= reach(DRAG_PX)) return;
        d.moved = true;
        d.to = e.world;
        publish();
        return;
      case 'pin':
        if (!d.moved && dist(e.screen, d.start) <= reach(DRAG_PX)) return;
        d.moved = true;
        d.p = e.alt ? e.world : (snapGrabPin(e) ?? e.world);
        publish();
        return;
      case 'angle': {
        const s = ctx.state();
        const h = stateAngleHandle(s, ctx.toScreen);
        const o = angleObject(s);
        if (!h || !o) return;
        let a = (Math.atan2(e.world.y - h.center.y, e.world.x - h.center.x) * 180) / Math.PI;
        a = e.shift ? snapAngle(a, 15) : Math.round(a);
        if (!e.shift) {
          const q = Math.round(a / 45) * 45;
          if (Math.abs(a - q) <= 3) a = q;
        }
        a = normalizeStitchAngle(a);
        d.angle = a;
        d.moved = true;
        const id = o.id;
        ctx.store.setState({ dragAngle: a });
        ctx.controller.previewBuild((dd) => ctx.controller.buildUpdate(dd, [id], (oo) => withAngle(oo, a), ''));
        return;
      }
    }
  }

  /** Entry / exit pins snap onto the object's outline (they belong on it). */
  const snapGrabPin = (e: CanvasPointer): Point | null => {
    const wp = worldPath();
    if (!wp) return null;
    const h = nearestOnPath(wp, e.world, tolMm(reach(MAGNET_PX)));
    return h ? h.p : null;
  };

  function up(e: CanvasPointer) {
    const d = drag;
    drag = null;
    scroller.stop();
    if (!d) return;
    switch (d.k) {
      case 'items':
        snapMark = null;
        showSnapHint(ctx, null);
        if (d.moved || d.commitAlways) commit('cmd.reshape');
        publish();
        return;
      case 'handle':
      case 'segment':
        showSnapHint(ctx, null);
        if (d.moved) commit('cmd.reshape');
        else if (d.k === 'segment' && geo.path) {
          // a click on the outline adds a point there (Alt: a curve point)
          const sub = geo.path.subpaths[d.sp];
          if (sub) {
            const ni = insertNode(sub.nodes, d.i, d.t, d.alt || e.alt);
            // indices after the insert moved: select just the new point
            sel = new Set([nodeKey(d.sp, ni)]);
            invalidate();
            commit('cmd.addNode');
          }
        }
        publish();
        return;
      case 'corner':
        if (d.moved && d.r > 0) {
          sel.clear();
          commit('builders.cmd.roundCorners');
        } else {
          geo = d.orig;
          invalidate();
          ctx.controller.cancelPreview();
        }
        publish();
        return;
      case 'marquee': {
        if (d.moved) {
          const r = rectFromPoints(d.from, d.to);
          const inside = allItems().filter((k) => {
            const p = itemPos(k);
            return p && rectContainsPoint(r, W(p));
          });
          sel = d.add ? new Set([...sel, ...inside]) : new Set(inside);
          publish();
          return;
        }
        // A plain click on empty canvas: deselect points; with none selected, another object
        // under the pointer becomes the one to reshape, empty canvas leaves.
        if (sel.size && !d.add) {
          sel.clear();
          publish();
          return;
        }
        void ctx.controller.hitTest(e.world, ctx.px(reach(5))).then((id) => {
          if (id && id !== objId) ctx.controller.select([id]);
          else if (!id) leave();
        });
        return;
      }
      case 'pin': {
        if (!d.moved) return;
        const { which, p } = d;
        const id = objId;
        if (id) void ctx.controller.updateObjects([id], (o) => ({ ...o, [which]: p }), cmdLabel('cmd.entry'));
        publish();
        return;
      }
      case 'angle': {
        if (!d.moved) {
          ctx.store.setState({ dragAngle: null });
          return;
        }
        const o = angleObject(ctx.state());
        const a = d.angle;
        if (!o) return;
        void (async () => {
          await ctx.controller.updateObjects([o.id], (oo) => withAngle(oo, a), cmdLabel('cmd.stitchAngle'), { endPreview: true });
          ctx.store.setState({ dragAngle: null });
        })();
        return;
      }
    }
  }

  const cancelDrag = (): boolean => {
    if (!drag) return false;
    const d = drag;
    drag = null;
    scroller.stop();
    if ('orig' in d) {
      geo = d.orig;
      invalidate();
    }
    ctx.controller.cancelPreview();
    ctx.store.setState({ dragAngle: null });
    showSnapHint(ctx, null);
    publish();
    return true;
  };

  function key(e: KeyboardEvent): boolean {
    const mod = e.ctrlKey || e.metaKey;
    if (e.key === 'Escape') {
      if (cancelDrag()) return true;
      return leave();
    }
    const target = e.target as HTMLElement | null;
    const onCanvas = !target || target === document.body || !!target.closest?.('.k-canvas');
    if (!onCanvas) return false;
    if (e.key === 'Enter' && !mod) return leave();
    if (!objId || drag) return false;
    if (mod && !e.altKey && e.key.toLowerCase() === 'a') return selectAll();
    if ((e.key === 'Delete' || e.key === 'Backspace') && sel.size) return deleteSelected();
    if ((e.key === 'c' || e.key === 'C') && !mod && !e.altKey) return toggleKind();
    const arrows: Record<string, [number, number]> = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] };
    const dir = arrows[e.key];
    if (dir && !mod && !e.altKey && sel.size) {
      const step = e.shiftKey ? 1 : 0.1;
      return nudge(dir[0] * step, dir[1] * step);
    }
    return false;
  }

  const menu = (): ToolMenuItem[] => {
    if (!objId || !editable) return [];
    // Right click over a point that isn't selected acts on that point. (The menu is built while
    // React renders it, so the overlay update waits for a microtask.)
    if (hover.key && !sel.has(hover.key)) {
      sel = new Set([hover.key]);
      queueMicrotask(publish);
    }
    const hasNodes = selectedNodes().length > 0;
    const items: ToolMenuItem[] = [
      { id: 'reshape.curve', label: 'nodes.makeCurve', shortcut: 'c', enabled: hasNodes, run: () => setKind(true) },
      { id: 'reshape.corner', label: 'nodes.makeCorner', shortcut: 'c', enabled: hasNodes, run: () => setKind(false) },
      { id: 'reshape.delete', label: 'nodes.deletePoints', shortcut: 'delete', enabled: sel.size > 0, run: () => deleteSelected() },
    ];
    if (geo.path && lastWorld && hover.seg) {
      const seg = hover.seg;
      items.push({
        id: 'reshape.add',
        label: 'nodes.addPointHere',
        enabled: true,
        run: () => {
          const sub = geo.path?.subpaths[seg.sp];
          if (!sub) return;
          const ni = insertNode(sub.nodes, seg.i, seg.t, false);
          sel = new Set([nodeKey(seg.sp, ni)]);
          invalidate();
          publish();
          commit('cmd.addNode');
        },
      });
    }
    if (kind === 'column' && lastWorld) {
      const w = lastWorld;
      items.push({ id: 'reshape.addRung', label: 'nodes.addRung', shortcut: 'mod+click', enabled: true, run: () => addRungAt(w) });
    }
    items.push({ id: 'reshape.selectAll', label: 'nodes.selectAll', shortcut: 'mod+a', enabled: true, run: () => selectAll() });
    items.push({ id: 'reshape.done', label: 'nodes.done', shortcut: 'enter', enabled: true, run: () => leave() });
    return items;
  };

  return {
    id: 'nodes',
    get cursor() {
      if (drag) return drag.k === 'marquee' ? 'crosshair' : 'grabbing';
      if (hover.key) return 'move';
      if (overCorner) return 'nwse-resize';
      if (hover.seg || hover.stitchSeg) return 'copy';
      if (hover.rung !== null) return 'pointer';
      return 'default';
    },
    hint: () => {
      if (!objId || !kind) return 'hints.nodesSelect';
      if (!editable) return 'hints.nodesText';
      if (kind === 'column') return 'hints.nodesColumn';
      if (kind === 'stitches' || kind === 'points') return 'hints.nodesStitches';
      return kind === 'path' ? 'builders.hints.nodes' : 'hints.nodes';
    },
    activate() {
      loadTracePrefs(ctx.controller);
      load();
      // Fix by hand while already editing: take the new selection
      unsubRequests = requestsOf(ctx.controller).subscribe((r) => r.id && !drag && load());
      unsub = ctx.store.subscribe((s, prev) => {
        if (s.design !== prev.design || s.selection !== prev.selection) {
          if (!drag && nudgeTimer === null && smoothTimer === null) load();
          return;
        }
        if (s.view !== prev.view) {
          invalidate();
          publish();
        } else if (s.overlayBuffer !== prev.overlayBuffer || s.bounds !== prev.bounds) publish();
        // Smoothness slider: re-shape the selected curve points with the new tension.
        if (s.tracePrefs.smoothness !== prev.tracePrefs.smoothness && geo.path) {
          const chosen = selectedNodes();
          let any = false;
          geo.path.subpaths.forEach((sub, sp) => {
            const which = chosen.filter((r) => r.sp === sp && sub.nodes[r.i] && sub.nodes[r.i].kind !== 'corner').map((r) => r.i);
            if (!which.length) return;
            curveNodes(sub.nodes, which, sub.closed, roundnessOf(tension()));
            any = true;
          });
          if (any) {
            invalidate();
            publish();
            previewNow();
            if (smoothTimer !== null) clearTimeout(smoothTimer);
            smoothTimer = setTimeout(() => {
              smoothTimer = null;
              commit('cmd.reshape');
            }, NUDGE_COMMIT_MS);
          }
        }
      });
    },
    down,
    move,
    up,
    doubleClick(e) {
      if (!objId) return;
      const k = hitItem(e.screen, e.world);
      if (k && parseKey(k).t === 'n') {
        sel = new Set([k]);
        toggleKind();
        return;
      }
      if (k || hitSegment(e.world)) return;
      void ctx.controller.hitTest(e.world, ctx.px(reach(5))).then((id) => {
        if (id && id !== objId) ctx.controller.select([id]);
      });
    },
    key,
    menu,
    cancel() {
      cancelDrag();
    },
    dispose() {
      flushNudge();
      flushSmooth();
      unsub?.();
      unsub = null;
      unsubRequests?.();
      unsubRequests = null;
      scroller.stop();
      ctx.store.setState({ toolPreview: null });
    },
  };
}
