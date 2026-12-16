// Precise drawing: smart guides (CV-06), the pen's Alt handle and joins (IN-04), the point tools
// (IN-17) and the speed of snapping on large designs.

import { afterEach, describe, expect, it } from 'vitest';
import type { KObject, Path, PathNode, Point } from '@kasnak/engine-api';
import { createI18n } from '../i18n';
import { createMockEngine } from '../testing/mockEngine';
import { worldToScreen } from '../lib/view';
import { ellipsePath, rectanglePath } from '../lib/shapes';
import { makePathObject } from '../lib/objects';
import { cubicAt, flattenPath, polylinePath, segmentCubic } from '../lib/bezier';
import { Controller, SETTINGS } from '../store/controller';
import { createAppStore } from '../store/store';
import { displayLabel } from '../app/labels';
import { createTool, type CanvasPointer, type Tool, type ToolContext } from '../tools';
import { nearestOnPath } from '../tools/reshapeGeometry';
import { snapBox, snapPoint } from '../tools/snap';
import { deleteNodeKeepShape } from './pointTools';
import { penMode, type PenMode } from './penMode';
import { drawEn, drawTr } from './i18n';

async function setup() {
  const engine = createMockEngine({ settings: { [SETTINGS.firstRun]: true } });
  const store = createAppStore();
  const i18n = createI18n('en');
  // (mounted as `draw` in i18n/en.ts by the app; added here so the test stands alone)
  i18n.addResourceBundle('en', 'translation', { draw: drawEn }, true, false);
  const c = new Controller(engine, store, i18n);
  await c.init();
  await c.settled();
  store.setState({ viewport: { width: 800, height: 600 } });
  // 4 px / mm: the snap distance (6 px) is 1.5 mm
  c.setView({ centerX: 0, centerY: 0, zoom: 4 });
  const ctx: ToolContext = {
    controller: c,
    store,
    t: c.t,
    state: () => store.getState(),
    px: (n) => n / store.getState().view.zoom,
    toScreen: (p) => worldToScreen(store.getState().view, store.getState().viewport, p),
  };
  const at = (x: number, y: number, extra: Partial<CanvasPointer> = {}): CanvasPointer => ({
    world: { x, y },
    screen: ctx.toScreen({ x, y }),
    button: 0,
    buttons: 1,
    shift: false,
    alt: false,
    mod: false,
    ...extra,
  });
  const applies = () => engine.mock.calls.filter((x) => x === 'apply').length;
  const undoLabel = () => displayLabel(c.t, store.getState().doc.undoLabel);
  const add = async (...objs: KObject[]) => {
    await c.addObjects(objs, 'Add');
    await c.settled();
  };
  const obj = (id: string) => store.getState().design!.objects.find((o) => o.id === id)!;
  const click = (tool: Tool, x: number, y: number, extra: Partial<CanvasPointer> = {}) => {
    tool.move!(at(x, y, { ...extra, buttons: 0 }));
    tool.down!(at(x, y, extra));
    tool.up!(at(x, y, { ...extra, buttons: 0 }));
  };
  const drag = (tool: Tool, from: [number, number], to: [number, number], extra: Partial<CanvasPointer> = {}) => {
    tool.move!(at(from[0], from[1], { ...extra, buttons: 0 }));
    tool.down!(at(from[0], from[1], extra));
    for (let k = 1; k <= 4; k++) tool.move!(at(from[0] + ((to[0] - from[0]) * k) / 4, from[1] + ((to[1] - from[1]) * k) / 4, extra));
    tool.up!(at(to[0], to[1], { ...extra, buttons: 0 }));
  };
  /** The pen group's tool in the given mode. */
  const pen = (mode: PenMode): Tool => {
    penMode.setState({ mode });
    c.setTool('pen');
    const tool = createTool('pen', ctx);
    tool.activate?.();
    return tool;
  };
  return { engine, store, c, ctx, at, applies, undoLabel, add, obj, click, drag, pen };
}

const line = (pts: [number, number][], closed = false, name = 'Line') =>
  makePathObject(
    polylinePath(
      pts.map(([x, y]) => ({ x, y })),
      closed,
    ),
    0,
    name,
  );
const nodesOf = (o: KObject): PathNode[] => (o.shape.type === 'path' ? o.shape.path.subpaths[0].nodes : []);
const pathOf = (o: KObject): Path => (o.shape.type === 'path' ? o.shape.path : { subpaths: [] });
/** Largest distance from points of `a` to the outline `b`. */
const deviation = (a: Path, b: Path) => Math.max(...flattenPath(a, 0.01).flatMap((l) => l.points.map((p) => nearestOnPath(b, p)!.d)));

afterEach(() => penMode.setState({ mode: 'draw' }));

describe('smart guides (CV-06)', () => {
  it('snaps to anchors, centres, crossings and outlines, along 45° rays and into line, each with its label', async () => {
    const { c, ctx, add } = await setup();
    const zig = line([[0, 0], [7, 5], [13, 0], [20, 5]], false, 'Zig');
    const diag = line([[0, 40], [40, 70]], false, 'Diag');
    const cross = line([[0, 70], [40, 40]], false, 'Cross');
    await add(zig, diag, cross);
    // anchor
    let r = snapPoint(ctx, { x: 7.6, y: 5.4 });
    expect(r.p).toEqual({ x: 7, y: 5 });
    expect(r.hint?.smart?.labels).toEqual(['anchor']);
    // where two outlines cross: (20, 55)
    r = snapPoint(ctx, { x: 20.5, y: 55.6 });
    expect(r.p.x).toBeCloseTo(20);
    expect(r.p.y).toBeCloseTo(55);
    expect(r.hint?.smart?.labels).toEqual(['intersection']);
    // on an outline (the diagonal 0,40 → 40,70), away from its points and lines
    r = snapPoint(ctx, { x: 8.3, y: 45.4 });
    expect(r.hint?.smart?.labels).toEqual(['onPath']);
    expect(Math.abs(r.p.y - (40 + 0.75 * r.p.x))).toBeLessThan(1e-6);
    // a 45° ray from the last placed point
    r = snapPoint(ctx, { x: 70.5, y: 109.6 }, { from: { x: 60, y: 100 } });
    expect(r.p.x).toBeCloseTo(70.05);
    expect(r.p.y).toBeCloseTo(110.05);
    expect(r.hint?.smart?.labels).toEqual(['45°']);
    expect(r.hint?.smart?.lines).toEqual([[{ x: 60, y: 100 }, r.p]]);
    // into line (vertically) with an anchor far above
    r = snapPoint(ctx, { x: 7.5, y: 25 });
    expect(r.p).toEqual({ x: 7, y: 25 });
    expect(r.hint?.smart?.labels).toEqual(['align']);
    expect(r.hint?.smart?.lines).toEqual([[{ x: 7, y: 5 }, { x: 7, y: 25 }]]);
    // a moved box says what it lined up with
    const box = snapBox(ctx, { min: { x: 40.6, y: 10 }, max: { x: 50.6, y: 20 } });
    expect(box.dx).toBeCloseTo(-0.6);
    expect(box.hint?.smart?.labels).toEqual(['align']);
    // off: the plain CV-06 snapping, no labels
    c.store.setState({ snapPrefs: { ...c.store.getState().snapPrefs, smart: false } });
    expect(snapPoint(ctx, { x: 7.5, y: 25 }).p).toEqual({ x: 7.5, y: 25 });
    expect(snapPoint(ctx, { x: 7.6, y: 5.4 }).hint?.smart).toBeUndefined();
    c.dispose();
  });

  it('priority: a point beats a nearer outline, two lines crossing beat one line; Shift slides along 45° into line; Alt / Ctrl bypass', async () => {
    const { ctx, add } = await setup();
    const sq = makePathObject(rectanglePath({ x: 30, y: 30 }, { x: 50, y: 50 }), 0, 'Square');
    const zig = line([[0, 0], [7, 5], [13, 0], [20, 5]], false, 'Zig');
    await add(sq, zig);
    // the corner (1.35 mm away) wins over the edge (0.9 mm away)
    let r = snapPoint(ctx, { x: 50.9, y: 49 });
    expect(r.p).toEqual({ x: 50, y: 50 });
    expect(r.hint?.smart?.labels).toEqual(['anchor']);
    // near a 45° ray from (-20, -15) and in line with the anchor (7, 5): their crossing
    r = snapPoint(ctx, { x: 6.6, y: 12.4 }, { from: { x: -20, y: -15 } });
    expect(r.p.x).toBeCloseTo(7);
    expect(r.p.y).toBeCloseTo(12);
    expect(r.hint?.smart?.labels).toEqual(['45°', 'align']);
    // Shift: on the 45° ray, slid into line with x = 7
    r = snapPoint(ctx, { x: 9, y: 10 }, { from: { x: -20, y: -15 }, shift: true });
    expect(r.p.x).toBeCloseTo(7);
    expect(r.p.y).toBeCloseTo(12);
    expect(r.hint?.smart?.labels).toEqual(['45°', 'align']);
    // Shift with the bypass modifier: only the 45° constraint
    r = snapPoint(ctx, { x: 9, y: 10 }, { from: { x: -20, y: -15 }, shift: true, bypass: true });
    expect(r.p.x - -20).toBeCloseTo(r.p.y - -15);
    expect(r.hint).toBeNull();
    expect(snapPoint(ctx, { x: 7.6, y: 5.4 }, { bypass: true }).p).toEqual({ x: 7.6, y: 5.4 });
  });

  it('a pointer move over ~5,000 candidate points takes < 4 ms', async () => {
    const { store, ctx, add } = await setup();
    // 50 overlapping 100-point outlines (5,000 anchors, many crossings)
    let seed = 7;
    const rnd = () => ((seed = (seed * 16807) % 2147483647) / 2147483647);
    const objs: KObject[] = [];
    for (let k = 0; k < 50; k++) {
      const cx = rnd() * 80 - 40;
      const cy = rnd() * 80 - 40;
      const pts: [number, number][] = [];
      for (let i = 0; i < 100; i++) {
        const a = (i / 100) * Math.PI * 2;
        const rad = 10 + rnd() * 15;
        pts.push([cx + Math.cos(a) * rad, cy + Math.sin(a) * rad]);
      }
      objs.push(line(pts, true, `Blob ${k}`));
    }
    await add(...objs);
    expect(store.getState().design!.objects.reduce((n, o) => n + nodesOf(o).length, 0)).toBe(5000);
    let t0 = performance.now();
    snapPoint(ctx, { x: 0, y: 0 }, { from: { x: 1, y: 1 } }); // builds the index (once per design state)
    let build = performance.now() - t0;
    // again after an edit (warm): the cost of the first move of a gesture
    await add(line([[-60, -60], [-50, -50]], false, 'Tick'));
    t0 = performance.now();
    snapPoint(ctx, { x: 0, y: 0 }, { from: { x: 1, y: 1 } });
    build = Math.max(build, 0) && performance.now() - t0;
    const moves = 500;
    let from: Point = { x: 0, y: 0 };
    let worst = 0;
    t0 = performance.now();
    for (let i = 0; i < moves; i++) {
      const s = performance.now();
      const p = { x: rnd() * 100 - 50, y: rnd() * 100 - 50 };
      snapPoint(ctx, p, { from, shift: i % 5 === 0 });
      from = p;
      worst = Math.max(worst, performance.now() - s);
    }
    const mean = (performance.now() - t0) / moves;
    console.info(`smart guides, 5,000 points: index ${build.toFixed(1)} ms, move mean ${mean.toFixed(3)} ms, worst ${worst.toFixed(2)} ms`);
    expect(mean).toBeLessThan(4);
  });
});

describe('pen (IN-04)', () => {
  it('Alt while dragging moves the outgoing handle alone (a corner)', async () => {
    const { store, c, at, pen } = await setup();
    const tool = pen('draw');
    expect(tool.hint()).toBe('draw.hints.pen');
    tool.down!(at(30, 30));
    tool.move!(at(40, 30));
    tool.move!(at(40, 40, { alt: true }));
    tool.up!(at(40, 40, { alt: true, buttons: 0 }));
    tool.down!(at(60, 30));
    tool.up!(at(60, 30, { buttons: 0 }));
    tool.key!(new KeyboardEvent('keydown', { key: 'Enter' }));
    await c.settled();
    const n = nodesOf(store.getState().design!.objects[0])[0];
    expect(n.kind).toBe('corner');
    expect(n.h_out).toEqual({ x: 40, y: 40 });
    expect(n.h_in).toEqual({ x: 20, y: 30 });
    c.dispose();
  });

  it('right click places an automatic curve point (a true arc, live towards the pointer), also when the mouse slips; click and drag as before', async () => {
    const { store, c, at, click, drag, pen } = await setup();
    const tool = pen('draw');
    click(tool, 0, 0);
    click(tool, 20, 10, { button: 2, buttons: 2 });
    tool.move!(at(40, 0, { buttons: 0 }));
    const pv = store.getState().toolPreview;
    if (pv?.kind !== 'path') throw new Error('path preview expected');
    const shown = pv.path.subpaths[0].nodes[1];
    expect(shown.kind).toBe('smooth');
    expect(shown.h_out!.y).toBeCloseTo(10); // along (0,0) → pointer (40,0)
    click(tool, 40, 0);
    drag(tool, [60, 0], [70, 0], { button: 2, buttons: 2 }); // only the left button pulls handles
    drag(tool, [80, 0], [90, 0]);
    tool.key!(new KeyboardEvent('keydown', { key: 'Enter' }));
    await c.settled();
    const ns = nodesOf(store.getState().design!.objects[0]);
    expect(ns.map((n) => n.kind)).toEqual(['corner', 'smooth', 'corner', 'smooth', 'symmetric']);
    expect(ns[1].h_in!.y).toBeCloseTo(10);
    expect(ns[1].h_out!.y).toBeCloseTo(10);
    const handle = (Math.hypot(20, 10) * 2) / 3 / (1 + 20 / Math.hypot(20, 10)); // an arc's handle
    expect(ns[1].h_in!.x).toBeCloseTo(20 - handle);
    expect(ns[1].h_out!.x).toBeCloseTo(20 + handle);
    expect(ns[1].h_out).toEqual(shown.h_out); // the preview was exactly this
    expect(ns[0].h_in).toBeUndefined();
    expect(Math.hypot(ns[0].h_out!.x, ns[0].h_out!.y)).toBeCloseTo(handle); // the corner takes its end of the arc
    expect(ns[3].p).toEqual({ x: 60, y: 0 });
    expect(ns[4]).toMatchObject({ h_out: { x: 90, y: 0 }, h_in: { x: 70, y: 0 } });
    c.dispose();
  });

  it('clicking an open end of a selected line joins the two (one undo step); the continued line’s other end closes it', async () => {
    const { c, add, obj, click, applies, undoLabel, pen } = await setup();
    const b = line([[0, 0], [20, 0]], false, 'B');
    await add(b);
    c.select([b.id]);
    let tool = pen('draw');
    const n0 = applies();
    click(tool, -10, 20);
    click(tool, 10, 30);
    click(tool, 20, 0); // B's end
    await c.settled();
    expect(applies()).toBe(n0 + 1);
    expect(undoLabel()).toBe('Join lines');
    expect(c.store.getState().design!.objects).toHaveLength(1);
    expect(nodesOf(obj(b.id)).map((n) => n.p)).toEqual([
      { x: 0, y: 0 },
      { x: 20, y: 0 },
      { x: 10, y: 30 },
      { x: -10, y: 20 },
    ]);
    // continue it from its end (-10, 20), then click its start (0, 0): a closed shape
    c.select([b.id]);
    tool = pen('draw');
    click(tool, -10, 20);
    click(tool, -20, 0);
    click(tool, 0, 0);
    await c.settled();
    expect(applies()).toBe(n0 + 2);
    expect(undoLabel()).toBe('Close line');
    const sp = pathOf(obj(b.id)).subpaths[0];
    expect(sp.closed).toBe(true);
    expect(sp.nodes.map((n) => n.p)).toEqual([
      { x: 0, y: 0 },
      { x: 20, y: 0 },
      { x: 10, y: 30 },
      { x: -10, y: 20 },
      { x: -20, y: 0 },
    ]);
    c.dispose();
  });
});

describe('point tools (IN-17)', () => {
  it('Add point: on a line and on a curve, the shape stays exactly the same (one undo step each)', async () => {
    const { c, add, obj, click, applies, undoLabel, pen } = await setup();
    const l = line([[0, 0], [20, 0]]);
    const curve = makePathObject(
      { subpaths: [{ closed: false, nodes: [{ p: { x: 30, y: 0 }, h_out: { x: 30, y: 20 }, kind: 'corner' }, { p: { x: 60, y: 0 }, h_in: { x: 60, y: 20 }, kind: 'corner' }] }] },
      0,
      'Curve',
    );
    await add(l, curve);
    const before = structuredClone(pathOf(obj(curve.id)));
    const tool = pen('add');
    expect(tool.hint()).toBe('draw.hints.addPoint');
    const n0 = applies();
    click(tool, 10, 0.3);
    await c.settled();
    expect(applies()).toBe(n0 + 1);
    expect(undoLabel()).toBe('Add node');
    const round = (p: Point) => ({ x: Math.round(p.x * 1e3) / 1e3, y: Math.round(p.y * 1e3) / 1e3 });
    expect(nodesOf(obj(l.id)).map((n) => [round(n.p), !!n.h_in || !!n.h_out])).toEqual([
      [{ x: 0, y: 0 }, false],
      [{ x: 10, y: 0 }, false],
      [{ x: 20, y: 0 }, false],
    ]);
    const q = cubicAt(segmentCubic(before.subpaths[0].nodes[0], before.subpaths[0].nodes[1]), 0.3);
    click(tool, q.x, q.y + 0.2);
    await c.settled();
    expect(applies()).toBe(n0 + 2);
    expect(nodesOf(obj(curve.id))).toHaveLength(3);
    expect(deviation(pathOf(obj(curve.id)), before)).toBeLessThan(1e-3);
    expect(deviation(before, pathOf(obj(curve.id)))).toBeLessThan(1e-3);
    // Delete point: the added points go again, the line straight and the curve as it was
    const del = pen('delete');
    click(del, 10, 0);
    const mid = nodesOf(obj(curve.id))[1].p;
    click(del, mid.x, mid.y);
    await c.settled();
    expect(applies()).toBe(n0 + 4);
    expect(undoLabel()).toBe('Delete node');
    expect(nodesOf(obj(l.id)).map((n) => n.p)).toEqual([
      { x: 0, y: 0 },
      { x: 20, y: 0 },
    ]);
    expect(nodesOf(obj(curve.id))).toHaveLength(2);
    expect(deviation(pathOf(obj(curve.id)), before)).toBeLessThan(0.01);
    expect(deviation(before, pathOf(obj(curve.id)))).toBeLessThan(0.01);
    // too few points left: refused
    click(del, 0, 0);
    await c.settled();
    expect(applies()).toBe(n0 + 4);
    c.dispose();
  });

  it('Delete point refits the curve: much closer to the old shape than dropping the point', () => {
    const circle = ellipsePath({ x: -20, y: -20 }, { x: 20, y: 20 });
    const refit = structuredClone(circle);
    const naive = structuredClone(circle);
    expect(deleteNodeKeepShape(refit.subpaths[0], 1)).toBe(true);
    naive.subpaths[0].nodes.splice(1, 1);
    const off = (p: Path) => Math.max(...flattenPath(p, 0.01)[0].points.map((q) => Math.abs(Math.hypot(q.x, q.y) - 20)));
    expect(off(refit)).toBeLessThan(off(naive) / 3);
    expect(off(refit)).toBeLessThan(4);
  });

  it('Convert point: click toggles corner ↔ smooth; drag pulls symmetric handles; dragging a handle breaks it (one undo step each)', async () => {
    const { c, add, obj, click, drag, applies, pen } = await setup();
    const sq = makePathObject(rectanglePath({ x: 30, y: 30 }, { x: 50, y: 50 }), 0, 'Square');
    await add(sq);
    const tool = pen('convert');
    const i = nodesOf(obj(sq.id)).findIndex((n) => n.p.x === 50 && n.p.y === 30);
    const node = () => nodesOf(obj(sq.id))[i];
    const n0 = applies();
    click(tool, 50, 30);
    await c.settled();
    expect(node().kind).toBe('smooth');
    expect(node().h_in && node().h_out).toBeTruthy();
    click(tool, 50, 30);
    await c.settled();
    expect(node().kind).toBe('corner');
    expect(node().h_in ?? node().h_out).toBeUndefined();
    drag(tool, [50, 30], [55, 30]);
    await c.settled();
    expect(node()).toMatchObject({ kind: 'symmetric', h_out: { x: 55, y: 30 }, h_in: { x: 45, y: 30 } });
    drag(tool, [55, 30], [55, 35]);
    await c.settled();
    expect(node()).toMatchObject({ kind: 'corner', h_out: { x: 55, y: 35 }, h_in: { x: 45, y: 30 } });
    expect(applies()).toBe(n0 + 4);
    c.dispose();
  });

  it('the pen button’s choice switches the live tool; leaving it returns to the pen', async () => {
    const { ctx, c } = await setup();
    penMode.setState({ mode: 'draw' });
    const tool = createTool('pen', ctx);
    tool.activate?.();
    expect(tool.hint()).toBe('draw.hints.pen');
    penMode.setState({ mode: 'convert' });
    expect(tool.hint()).toBe('draw.hints.convertPoint');
    tool.dispose?.();
    expect(penMode.getState().mode).toBe('draw');
    c.dispose();
  });
});

describe('draw strings', () => {
  it('English and Turkish have the same keys', () => {
    const keys = (o: object, pre = ''): string[] =>
      Object.entries(o).flatMap(([k, v]) => (typeof v === 'string' ? [pre + k] : keys(v as object, `${pre}${k}.`)));
    expect(keys(drawTr).sort()).toEqual(keys(drawEn).sort());
  });
});
