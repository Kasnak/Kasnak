// Point tools of the pen group (IN-17), on the outlines of path objects (the selected ones first,
// else the one under the pointer); every click or drag is one undo step:
//   add      – click an outline: a point there, the shape unchanged (the curve is split exactly)
//   delete   – click a point: it goes, its two segments refitted as one curve close to the old shape
//   convert  – click a point: corner ↔ smooth; drag a point: new symmetric handles; drag a handle:
//              it moves alone (the point becomes a corner)
// The pen group tool (`pen` tool id) hands the pointer to the pen or to one of these, as chosen in
// draw/penMode.ts.

import type { KObject, Path, Point, SubPath } from '@kasnak/engine-api';
import { cmdLabel } from '../app/labels';
import { cubicAt, isStraight, segmentCubic, transformPath, type Cubic } from '../lib/bezier';
import { applyAffine, dist, IDENTITY_AFFINE, invert, rectContainsPoint } from '../lib/geometry';
import { deepClone } from '../lib/objects';
import { createPenTool } from '../tools/drawTools';
import { curveNodes, sharpenNode } from '../tools/arcs';
import { insertNode, nearestOnPath } from '../tools/reshapeGeometry';
import type { ReshapePreview } from '../tools/reshapeModel';
import { showSnapHint, snapPoint } from '../tools/snap';
import { roundnessOf, tensionFor } from '../tools/spline';
import { loadTracePrefs } from '../tools/tracePrefs';
import type { CanvasPointer, Tool, ToolContext } from '../tools/types';
import { penMode, type PenMode } from './penMode';
import { reach } from '../lib/fingers';

const HIT_PX = 8;
const SEG_PX = 6;
const DRAG_PX = 3;

// ----- geometry ---------------------------------------------------------------------------------

const sub = (a: Point, b: Point): Point => ({ x: a.x - b.x, y: a.y - b.y });
const add = (a: Point, b: Point): Point => ({ x: a.x + b.x, y: a.y + b.y });
const mul = (a: Point, k: number): Point => ({ x: a.x * k, y: a.y * k });
const dot = (a: Point, b: Point) => a.x * b.x + a.y * b.y;
const unit = (v: Point): Point | null => {
  const l = Math.hypot(v.x, v.y);
  return l < 1e-12 ? null : { x: v.x / l, y: v.y / l };
};

/** Unit tangent leaving the cubic's start (`end`: leaving its end backwards). */
function tangent(c: Cubic, end: boolean): Point | null {
  const [a, b, cc, d] = end ? [c[3], c[2], c[1], c[0]] : c;
  return unit(sub(b, a)) ?? unit(sub(cc, a)) ?? unit(sub(d, a));
}

/** Newton step: the parameter of the point of `c` nearest `p`, starting from `t`. */
function newton(c: Cubic, p: Point, t: number): number {
  const mt = 1 - t;
  const q = sub(cubicAt(c, t), p);
  const d1 = add(add(mul(sub(c[1], c[0]), 3 * mt * mt), mul(sub(c[2], c[1]), 6 * mt * t)), mul(sub(c[3], c[2]), 3 * t * t));
  const d2 = add(mul(add(sub(c[2], mul(c[1], 2)), c[0]), 6 * mt), mul(add(sub(c[3], mul(c[2], 2)), c[1]), 6 * t));
  const den = dot(d1, d1) + dot(q, d2);
  return Math.abs(den) < 1e-12 ? t : Math.min(1, Math.max(0, t - dot(q, d1) / den));
}

/**
 * The cubic from p0 to p3 nearest the points `pts` (in order, ends included) with fixed end
 * tangents: t1 out of p0, t2 out of p3 backwards. The handle lengths are least-squares fitted
 * (Schneider), with Newton reparameterisation. Returns [h_out of p0, h_in of p3].
 */
export function fitCubic(p0: Point, p3: Point, t1: Point, t2: Point, pts: Point[]): [Point, Point] {
  const u: number[] = [0];
  for (let i = 1; i < pts.length; i++) u.push(u[i - 1] + dist(pts[i], pts[i - 1]));
  const total = u[u.length - 1] || 1;
  for (let i = 0; i < u.length; i++) u[i] /= total;
  const chord = dist(p0, p3);
  let h: [Point, Point] = [add(p0, mul(t1, chord / 3)), add(p3, mul(t2, chord / 3))];
  for (let pass = 0; pass < 6; pass++) {
    let c00 = 0;
    let c01 = 0;
    let c11 = 0;
    let x0 = 0;
    let x1 = 0;
    pts.forEach((pt, i) => {
      const t = u[i];
      const mt = 1 - t;
      const b0 = mt * mt * mt;
      const b1 = 3 * mt * mt * t;
      const b2 = 3 * mt * t * t;
      const b3 = t * t * t;
      const a1 = mul(t1, b1);
      const a2 = mul(t2, b2);
      c00 += dot(a1, a1);
      c01 += dot(a1, a2);
      c11 += dot(a2, a2);
      const r = sub(pt, add(mul(p0, b0 + b1), mul(p3, b2 + b3)));
      x0 += dot(a1, r);
      x1 += dot(a2, r);
    });
    const det = c00 * c11 - c01 * c01;
    let l1 = Math.abs(det) > 1e-12 ? (x0 * c11 - x1 * c01) / det : 0;
    let l2 = Math.abs(det) > 1e-12 ? (c00 * x1 - c01 * x0) / det : 0;
    // a degenerate or backwards fit: thirds of the chord
    if (!(l1 > 1e-6 * chord && l2 > 1e-6 * chord)) l1 = l2 = chord / 3;
    h = [add(p0, mul(t1, l1)), add(p3, mul(t2, l2))];
    const c: Cubic = [p0, h[0], h[1], p3];
    for (let i = 1; i < pts.length - 1; i++) u[i] = newton(c, pts[i], u[i]);
  }
  return h;
}

/**
 * Remove node i of the subpath (in place), refitting its two segments as one curve that keeps
 * the shape as close as possible (straight on both sides: a straight line). False when the
 * subpath would get too few points (open: 2, closed: 3).
 */
export function deleteNodeKeepShape(sp: SubPath, i: number): boolean {
  const ns = sp.nodes;
  const n = ns.length;
  if (n <= (sp.closed ? 3 : 2)) return false;
  if (!sp.closed && (i === 0 || i === n - 1)) {
    ns.splice(i, 1);
    return true;
  }
  const a = ns[(i - 1 + n) % n];
  const b = ns[(i + 1) % n];
  const c1 = segmentCubic(a, ns[i]);
  const c2 = segmentCubic(ns[i], b);
  ns.splice(i, 1);
  if (isStraight(c1) && isStraight(c2)) return true;
  const t1 = tangent(c1, false);
  const t2 = tangent(c2, true);
  if (!t1 || !t2 || dist(a.p, b.p) < 1e-9) return true;
  const pts: Point[] = [];
  for (let k = 0; k <= 24; k++) pts.push(cubicAt(c1, k / 24));
  for (let k = 1; k <= 24; k++) pts.push(cubicAt(c2, k / 24));
  [a.h_out, b.h_in] = fitCubic(a.p, b.p, t1, t2, pts);
  // the fitted handle lengths differ from the other side's
  if (a.kind === 'symmetric') a.kind = 'smooth';
  if (b.kind === 'symmetric') b.kind = 'smooth';
  return true;
}

// ----- point tools --------------------------------------------------------------------------------

interface NodeHit {
  o: KObject;
  sp: number;
  i: number;
}
interface SegHit {
  o: KObject;
  sp: number;
  i: number;
  t: number;
  p: Point;
}
type Drag = NodeHit & { which: 'h_in' | 'h_out' | null; start: Point; orig: Path; work: Path; moved: boolean };

const pathOf = (o: KObject): Path => (o.shape.type === 'path' ? o.shape.path : { subpaths: [] });
const worldPathOf = (o: KObject, path: Path = pathOf(o)): Path => transformPath(path, o.transform ?? IDENTITY_AFFINE);
const sameNode = (a: NodeHit | null, o: KObject, sp: number, i: number) => !!a && a.o.id === o.id && a.sp === sp && a.i === i;

export function createPointTool(ctx: ToolContext, mode: Exclude<PenMode, 'draw'>): Tool {
  let hoverNode: NodeHit | null = null;
  let hoverHandle: (NodeHit & { which: 'h_in' | 'h_out' }) | null = null;
  let hoverSeg: SegHit | null = null;
  let drag: Drag | null = null;
  let focusId: string | null = null;

  /** Path objects that may be edited near `world`: the selected ones first, then the topmost. */
  const candidates = (world: Point): KObject[] => {
    const s = ctx.state();
    const objs = (s.design?.objects ?? []).filter((o) => o.shape.type === 'path' && o.visible && !o.locked);
    const sel = objs.filter((o) => s.selection.includes(o.id));
    const rest = objs.filter((o) => !s.selection.includes(o.id)).reverse();
    const pad = ctx.px(reach(HIT_PX));
    return [...sel, ...rest].filter((o) => {
      const b = s.bounds[o.id];
      return !b || rectContainsPoint(b, world, pad);
    });
  };

  const nodeAt = (e: CanvasPointer): NodeHit | null => {
    let best: NodeHit | null = null;
    let bd = reach(HIT_PX);
    for (const o of candidates(e.world))
      worldPathOf(o).subpaths.forEach((sp, si) =>
        sp.nodes.forEach((n, i) => {
          const d = dist(ctx.toScreen(n.p), e.screen);
          if (d < bd) {
            bd = d;
            best = { o, sp: si, i };
          }
        }),
      );
    return best;
  };

  const segAt = (e: CanvasPointer): SegHit | null => {
    let best: (SegHit & { d: number }) | null = null;
    for (const o of candidates(e.world)) {
      const h = nearestOnPath(worldPathOf(o), e.world, ctx.px(reach(SEG_PX)));
      if (h && (!best || h.d < best.d)) best = { o, sp: h.sp, i: h.i, t: h.t, p: h.p, d: h.d };
    }
    return best;
  };

  /** Convert: a handle of the shown object under the pointer. */
  const handleAt = (e: CanvasPointer): (NodeHit & { which: 'h_in' | 'h_out' }) | null => {
    const o = focus();
    if (!o) return null;
    let best: (NodeHit & { which: 'h_in' | 'h_out' }) | null = null;
    let bd = reach(HIT_PX);
    worldPathOf(o).subpaths.forEach((sp, si) =>
      sp.nodes.forEach((n, i) => {
        for (const which of ['h_in', 'h_out'] as const) {
          const h = n[which];
          const shown = which === 'h_in' ? sp.closed || i > 0 : sp.closed || i < sp.nodes.length - 1;
          const d = h && shown ? dist(ctx.toScreen(h), e.screen) : Infinity;
          if (d < bd) {
            bd = d;
            best = { o, sp: si, i, which };
          }
        }
      }),
    );
    return best;
  };

  /** The object whose points are shown: the one being edited or hovered, else the selected path. */
  const focus = (): KObject | null => {
    const s = ctx.state();
    const objs = s.design?.objects ?? [];
    const id = drag?.o.id ?? focusId;
    const o = id ? objs.find((x) => x.id === id) : undefined;
    if (o && o.shape.type === 'path') return o;
    return objs.find((x) => s.selection.includes(x.id) && x.shape.type === 'path' && !x.locked) ?? null;
  };

  const publish = () => {
    const s = ctx.state();
    const o = focus();
    if (!o) {
      if (s.toolPreview !== null) ctx.store.setState({ toolPreview: null });
      return;
    }
    const wp = worldPathOf(o, drag && drag.o.id === o.id ? drag.work : pathOf(o));
    const nodes: ReshapePreview['nodes'] = [];
    const handles: [Point, Point][] = [];
    wp.subpaths.forEach((sp, si) =>
      sp.nodes.forEach((n, i) => {
        const marked = sameNode(hoverNode, o, si, i) || sameNode(drag, o, si, i) || sameNode(hoverHandle, o, si, i);
        nodes.push({ p: n.p, curve: n.kind !== 'corner', selected: marked, first: i === 0 && !sp.closed });
        if (mode !== 'convert') return;
        if (n.h_in && (sp.closed || i > 0)) handles.push([n.p, n.h_in]);
        if (n.h_out && (sp.closed || i < sp.nodes.length - 1)) handles.push([n.p, n.h_out]);
      }),
    );
    let seg: Path | null = null;
    if (mode === 'add' && hoverSeg && hoverSeg.o.id === o.id) {
      const sp = wp.subpaths[hoverSeg.sp];
      seg = { subpaths: [{ closed: false, nodes: [sp.nodes[hoverSeg.i], sp.nodes[(hoverSeg.i + 1) % sp.nodes.length]] }] };
    }
    const preview: ReshapePreview = {
      kind: 'reshape',
      path: wp,
      nodes,
      handles,
      rungs: [],
      angleLines: [],
      stitches: [],
      stitchSel: [],
      hoverSeg: seg,
      hoverPoint: seg ? hoverSeg!.p : null,
      marquee: null,
      snap: null,
      start: null,
      end: null,
      note: null,
      noteAt: null,
    };
    ctx.store.setState({ toolPreview: preview });
  };

  /** Write the edited path back (one undo step) and select its object. */
  const commit = (o: KObject, path: Path, labelKey: string) => {
    focusId = o.id;
    if (!ctx.state().selection.includes(o.id)) ctx.controller.select([o.id]);
    void ctx.controller
      .updateObjects([o.id], (x) => (x.shape.type === 'path' ? { ...x, shape: { type: 'path', path: deepClone(path) } } : x), cmdLabel(labelKey), { endPreview: true })
      .then(publish);
  };

  const cancel = () => {
    if (drag) ctx.controller.cancelPreview();
    drag = null;
    showSnapHint(ctx, null);
    publish();
  };

  const updateHover = (e: CanvasPointer) => {
    hoverHandle = mode === 'convert' ? handleAt(e) : null;
    hoverNode = hoverHandle || mode === 'add' ? null : nodeAt(e);
    hoverSeg = mode === 'add' ? segAt(e) : null;
    const o = hoverHandle?.o ?? hoverNode?.o ?? hoverSeg?.o;
    if (o) focusId = o.id;
    publish();
  };

  return {
    id: 'pen',
    get cursor() {
      if (drag) return 'grabbing';
      if (mode === 'add') return hoverSeg ? 'copy' : 'crosshair';
      return hoverNode || hoverHandle ? 'pointer' : 'crosshair';
    },
    hint: () => `draw.hints.${mode}Point`,
    activate() {
      loadTracePrefs(ctx.controller);
      publish();
    },
    down(e) {
      if (e.button !== 0) return;
      if (mode === 'add') {
        const h = segAt(e);
        if (!h) return;
        const path = deepClone(pathOf(h.o));
        insertNode(path.subpaths[h.sp].nodes, h.i, h.t);
        hoverSeg = null;
        commit(h.o, path, 'cmd.addNode');
        return;
      }
      if (mode === 'delete') {
        const h = nodeAt(e);
        if (!h) return;
        const path = deepClone(pathOf(h.o));
        if (!deleteNodeKeepShape(path.subpaths[h.sp], h.i)) {
          ctx.controller.toast('info', ctx.t('nodes.tooFew'));
          return;
        }
        hoverNode = null;
        commit(h.o, path, 'cmd.deleteNode');
        return;
      }
      const hh = handleAt(e);
      const h = hh ?? nodeAt(e);
      if (!h) return;
      const orig = deepClone(pathOf(h.o));
      drag = { o: h.o, sp: h.sp, i: h.i, which: hh?.which ?? null, start: e.screen, orig, work: orig, moved: false };
    },
    move(e) {
      const d = drag;
      if (!d) {
        updateHover(e);
        return;
      }
      if (!d.moved && dist(e.screen, d.start) <= reach(DRAG_PX)) return;
      d.moved = true;
      const m = d.o.transform ?? IDENTITY_AFFINE;
      const work = deepClone(d.orig);
      const n = work.subpaths[d.sp].nodes[d.i];
      // the handle snaps: smart-guide rays from its point, Shift keeps to them, Alt / Ctrl = free
      const r = snapPoint(ctx, e.world, { bypass: e.alt || e.mod, from: applyAffine(m, n.p), shift: e.shift, exclude: new Set([d.o.id]) });
      showSnapHint(ctx, r.hint);
      const q = applyAffine(invert(m) ?? IDENTITY_AFFINE, r.p);
      if (d.which) {
        n[d.which] = q;
        n.kind = 'corner';
      } else {
        n.h_out = q;
        n.h_in = { x: 2 * n.p.x - q.x, y: 2 * n.p.y - q.y };
        n.kind = 'symmetric';
      }
      d.work = work;
      ctx.controller.preview({ type: 'update_object', object: { ...d.o, shape: { type: 'path', path: work } } });
      publish();
    },
    up() {
      const d = drag;
      drag = null;
      showSnapHint(ctx, null);
      if (!d) return;
      if (d.moved) commit(d.o, d.work, 'cmd.nodeType');
      else if (!d.which) {
        // a click on a point: corner ↔ smooth (automatic handles, the tracing smoothness)
        const path = deepClone(d.orig);
        const sp = path.subpaths[d.sp];
        if (sp.nodes[d.i].kind === 'corner') curveNodes(sp.nodes, [d.i], sp.closed, roundnessOf(tensionFor(ctx.state().tracePrefs.smoothness)));
        else sharpenNode(sp.nodes, d.i, sp.closed);
        commit(d.o, path, 'cmd.nodeType');
      }
      publish();
    },
    key(e) {
      if (e.key !== 'Escape' || !drag) return false;
      cancel();
      return true;
    },
    cancel,
    dispose() {
      showSnapHint(ctx, null);
      ctx.store.setState({ toolPreview: null });
    },
  };
}

// ----- the pen group --------------------------------------------------------------------------------

/** The `pen` tool: the pen or one of its point tools (draw/penMode.ts), switched live. */
export function createPenGroupTool(ctx: ToolContext): Tool {
  const make = (m: PenMode): Tool => (m === 'draw' ? createPenTool(ctx) : createPointTool(ctx, m));
  let mode = penMode.getState().mode;
  let inner = make(mode);
  let unsub: (() => void) | null = null;
  return {
    id: 'pen',
    get cursor() {
      return inner.cursor;
    },
    hint: () => inner.hint(),
    down: (e) => inner.down?.(e),
    move: (e) => inner.move?.(e),
    up: (e) => inner.up?.(e),
    doubleClick: (e) => inner.doubleClick?.(e),
    key: (e) => inner.key?.(e) ?? false,
    menu: () => inner.menu?.() ?? [],
    cancel: () => inner.cancel(),
    activate() {
      inner.activate?.();
      unsub = penMode.subscribe((s) => {
        if (s.mode === mode) return;
        inner.cancel();
        inner.dispose?.();
        mode = s.mode;
        inner = make(mode);
        inner.activate?.();
      });
    },
    dispose() {
      unsub?.();
      unsub = null;
      inner.dispose?.();
      // leaving the tool: the pen button is the pen again
      penMode.setState({ mode: 'draw' });
    },
  };
}
