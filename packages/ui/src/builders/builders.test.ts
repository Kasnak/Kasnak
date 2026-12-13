// Shaping builders: overlap regions and the shape builder edit, round corners (limits, styles),
// transform again, the rotation centre and the round-corner handles of Reshape.

import { describe, expect, it } from 'vitest';
import { defaultStitch, type GeometryApi, type KObject, type Path, type Point } from '@kasnak/engine-api';
import { createI18n } from '../i18n';
import { createMockEngine } from '../testing/mockEngine';
import { booleanPath, breakApartPath, ringsArea, ringsOf } from '../testing/mockGeometry';
import { cubicAt, segmentCubic, transformPath } from '../lib/bezier';
import { worldToScreen } from '../lib/view';
import { rectanglePath } from '../lib/shapes';
import { makePathObject } from '../lib/objects';
import { polylinePath } from '../lib/bezier';
import { rectCenter } from '../lib/geometry';
import { Controller, SETTINGS } from '../store/controller';
import { createAppStore } from '../store/store';
import { displayLabel } from '../app/labels';
import { createActions } from '../app/actions';
import { createTool, type CanvasPointer, type Tool, type ToolContext } from '../tools';
import type { MarksPreview } from '../tools/marks';
import type { ReshapePreview } from '../tools/reshapeModel';
import { largestRadius, roundCorners, sharpCorners } from './roundCorners';
import { overlapRegions, planBuild, regionAt } from './shapeBuilder';
import { againMatrix, pivotOf, pivotShown, setPivot, transformAgain, transformStore } from './transform';
import { planRoundCorners } from './RoundCornersPanel';

const rect = (x0: number, y0: number, x1: number, y1: number) => rectanglePath({ x: x0, y: y0 }, { x: x1, y: y1 });
const area = (p: Path) => ringsArea(ringsOf(p));
const geo = {
  boolean: async (op, a, b) => booleanPath(op, a, b),
  breakApart: async (p) => breakApartPath(p),
} as GeometryApi;
const near = (a: Point, b: Point, tol = 1e-6) => Math.hypot(a.x - b.x, a.y - b.y) < tol;
const nodesOf = (o: KObject | undefined) => (o?.shape.type === 'path' ? o.shape.path.subpaths[0].nodes : []);
const worldOf = (o: KObject) => (o.shape.type === 'path' ? (o.transform ? transformPath(o.shape.path, o.transform) : o.shape.path) : { subpaths: [] });

// ----- geometry ------------------------------------------------------------------------------------

describe('round corners (geometry)', () => {
  it('finds the sharp corners between straight sides only', () => {
    expect(sharpCorners(rect(0, 0, 20, 10))).toHaveLength(4);
    // an open line: its ends are no corners; a straight-through point neither
    expect(sharpCorners(polylinePath([{ x: 0, y: 0 }, { x: 10, y: 0 }, { x: 20, y: 0 }, { x: 20, y: 10 }], false)).map((c) => c.i)).toEqual([2]);
    // a corner next to a curve is left alone
    const p = rect(0, 0, 20, 10);
    p.subpaths[0].nodes[1].h_out = { x: 22, y: 2 };
    expect(sharpCorners(p).map((c) => c.i)).toEqual([0, 3]);
  });

  it('round: tangent arcs of the radius; every point of the arc is r from its centre', () => {
    const out = roundCorners(rect(0, 0, 20, 10), 3, 'round');
    const ns = out.subpaths[0].nodes;
    expect(ns).toHaveLength(8);
    // top-left corner (0,0): the arc runs from (0,3) to (3,0) around (3,3)
    const i = ns.findIndex((n) => near(n.p, { x: 0, y: 3 }));
    const j = (i + 1) % ns.length;
    expect(near(ns[j].p, { x: 3, y: 0 })).toBe(true);
    const c = segmentCubic(ns[i], ns[j]);
    for (const t of [0.25, 0.5, 0.75]) expect(Math.hypot(cubicAt(c, t).x - 3, cubicAt(c, t).y - 3)).toBeCloseTo(3, 2);
    expect(ns[i].kind).toBe('smooth');
  });

  it('each corner only as far as its sides allow (half a side shared with another rounded corner)', () => {
    // 20 × 10: the short sides are shared, so 5 mm at most; the short sides vanish into the arcs
    const out = roundCorners(rect(0, 0, 20, 10), 100, 'round');
    const ns = out.subpaths[0].nodes;
    expect(ns).toHaveLength(6);
    expect(ns.some((n) => near(n.p, { x: 0, y: 5 }) && n.kind === 'smooth' && n.h_in && n.h_out)).toBe(true);
    expect(ns.some((n) => near(n.p, { x: 5, y: 0 }))).toBe(true);
    expect(largestRadius(rect(0, 0, 20, 10))).toBeCloseTo(5, 6);
    // only one corner: it may use the whole short side
    const one = roundCorners(rect(0, 0, 20, 10), 100, 'round', (_, i) => i === 0);
    expect(one.subpaths[0].nodes.some((n) => near(n.p, { x: 10, y: 0 }))).toBe(true);
    expect(one.subpaths[0].nodes.some((n) => near(n.p, { x: 0, y: 10 }))).toBe(true);
    // a sharp 45° corner: tangent distance r / tan(22.5°)
    const wedge = polylinePath([{ x: 0, y: 0 }, { x: 50, y: 0 }, { x: 0, y: 50 }], true);
    const w = roundCorners(wedge, 2, 'round', (_, i) => i === 1).subpaths[0].nodes;
    const t = 2 / Math.tan(Math.PI / 8);
    expect(w.some((n) => near(n.p, { x: 50 - t, y: 0 }, 1e-6))).toBe(true);
  });

  it('chamfer: a straight cut between the same points', () => {
    const ns = roundCorners(rect(0, 0, 20, 10), 2, 'chamfer').subpaths[0].nodes;
    expect(ns).toHaveLength(8);
    expect(ns.every((n) => n.kind === 'corner' && !n.h_in && !n.h_out)).toBe(true);
    expect(ns.some((n) => near(n.p, { x: 0, y: 2 }))).toBe(true);
    expect(ns.some((n) => near(n.p, { x: 2, y: 0 }))).toBe(true);
  });

  it('inverted: an arc centred on the corner, bending into the shape', () => {
    const ns = roundCorners(rect(0, 0, 20, 10), 3, 'inverted').subpaths[0].nodes;
    expect(ns).toHaveLength(8);
    const i = ns.findIndex((n) => near(n.p, { x: 0, y: 3 }));
    const c = segmentCubic(ns[i], ns[(i + 1) % ns.length]);
    for (const t of [0.25, 0.5, 0.75]) expect(Math.hypot(cubicAt(c, t).x, cubicAt(c, t).y)).toBeCloseTo(3, 2);
    // the middle of the arc lies inside the rectangle (cut in), not outside
    expect(cubicAt(c, 0.5).x).toBeGreaterThan(0);
    expect(cubicAt(c, 0.5).y).toBeGreaterThan(0);
  });

  it('nothing to round: the same path back', () => {
    const p = rect(0, 0, 20, 10);
    expect(roundCorners(p, 0, 'round')).toBe(p);
  });
});

describe('shape builder (geometry)', () => {
  const A = { id: 'A', path: rect(0, 0, 10, 10) };
  const B = { id: 'B', path: rect(5, 5, 15, 15) };

  it('splits two overlapping squares into three regions, each with the shapes covering it', async () => {
    const rs = await overlapRegions(geo, [A, B]);
    expect(rs.map((r) => [r.ids.join('+'), Math.round(area(r.path))]).sort((x, y) => String(x[0]).localeCompare(String(y[0])))).toEqual([
      ['A', 75],
      ['A+B', 25],
      ['B', 75],
    ]);
    expect(rs[regionAt(rs, { x: 7, y: 7 })].ids).toEqual(['A', 'B']);
    expect(rs[regionAt(rs, { x: 2, y: 2 })].ids).toEqual(['A']);
    expect(regionAt(rs, { x: 30, y: 30 })).toBe(-1);
  });

  it('a band across a square: its two outer islands are separate regions', async () => {
    const band = { id: 'C', path: rect(-5, 4, 15, 6) };
    const rs = await overlapRegions(geo, [A, band]);
    expect(rs.filter((r) => r.ids.join() === 'A')).toHaveLength(2);
    expect(rs.filter((r) => r.ids.join() === 'C')).toHaveLength(2);
  });

  it('merge, make a region its own shape, remove', async () => {
    const objs = [makePathObject(A.path, 0, 'A'), makePathObject(B.path, 1, 'B')];
    const shapes = [
      { id: objs[0].id, path: A.path },
      { id: objs[1].id, path: B.path },
    ];
    const rs = await overlapRegions(geo, shapes);
    const idx = (p: Point) => regionAt(rs, p);
    // all three: one shape (the first region's top object, B's settings), the other removed
    let plan = (await planBuild(geo, objs, shapes, rs, [idx({ x: 12, y: 12 }), idx({ x: 7, y: 7 }), idx({ x: 2, y: 2 })], 'merge'))!;
    const upd = plan.cmds.filter((x) => x.type === 'update_object');
    expect(upd).toHaveLength(1);
    expect(upd[0].type === 'update_object' && upd[0].object.thread).toBe(1);
    expect(upd[0].type === 'update_object' && Math.round(area(worldOf(upd[0].object)))).toBe(175);
    expect(plan.cmds.find((x) => x.type === 'remove_objects')).toMatchObject({ ids: [objs[0].id] });
    // the overlap alone: a new shape with the top object's settings; both keep the rest
    plan = (await planBuild(geo, objs, shapes, rs, [idx({ x: 7, y: 7 })], 'merge'))!;
    const add = plan.cmds.find((x) => x.type === 'add_object');
    expect(add && add.type === 'add_object' && Math.round(area(worldOf(add.object)))).toBe(25);
    expect(add && add.type === 'add_object' && add.object.thread).toBe(1);
    expect(plan.cmds.filter((x) => x.type === 'update_object').map((x) => (x.type === 'update_object' ? Math.round(area(worldOf(x.object))) : 0))).toEqual([75, 75]);
    // remove the overlap: no new shape
    plan = (await planBuild(geo, objs, shapes, rs, [idx({ x: 7, y: 7 })], 'remove'))!;
    expect(plan.cmds.some((x) => x.type === 'add_object')).toBe(false);
    expect(plan.cmds.filter((x) => x.type === 'update_object')).toHaveLength(2);
  });
});

describe('transform again (matrix)', () => {
  it('a move repeats as it is; a rotation about the box centre follows the new box; a moved centre stays', () => {
    const box = { min: { x: 0, y: 0 }, max: { x: 10, y: 10 } };
    const next = { min: { x: 20, y: 0 }, max: { x: 30, y: 10 } };
    expect(againMatrix({ m: [1, 0, 0, 1, 5, 0], frac: null, ref: { x: 0, y: 0 }, copy: false }, next)).toEqual([1, 0, 0, 1, 5, 0]);
    // 90° about (5, 5), replayed on a box centred at (25, 5): turns about (25, 5)
    const rot: [number, number, number, number, number, number] = [0, 1, -1, 0, 10, 0];
    const m = againMatrix({ m: rot, frac: { x: 0.5, y: 0.5 }, ref: { x: 5, y: 5 }, copy: false }, next);
    expect(m[4] * 1 + m[0] * 25 + m[2] * 5).toBeCloseTo(25, 9);
    expect(m[5] + m[1] * 25 + m[3] * 5).toBeCloseTo(5, 9);
    void box;
  });
});

// ----- tools (controller + mock engine) ---------------------------------------------------------------

async function setup() {
  const engine = createMockEngine({ settings: { [SETTINGS.firstRun]: true } });
  const store = createAppStore();
  const c = new Controller(engine, store, createI18n('en'));
  await c.init();
  await c.settled();
  store.setState({ viewport: { width: 800, height: 600 } });
  c.setView({ centerX: 10, centerY: 10, zoom: 8 });
  const ctx: ToolContext = {
    controller: c,
    store,
    t: c.t,
    state: () => store.getState(),
    px: (n) => n / store.getState().view.zoom,
    toScreen: (p) => worldToScreen(store.getState().view, store.getState().viewport, p),
  };
  const toWorld = (s: Point): Point => {
    const v = store.getState().view;
    const vp = store.getState().viewport;
    return { x: (s.x - vp.width / 2) / v.zoom + v.centerX, y: (s.y - vp.height / 2) / v.zoom + v.centerY };
  };
  const at = (x: number, y: number, extra: Partial<CanvasPointer> = {}): CanvasPointer => ({ world: { x, y }, screen: ctx.toScreen({ x, y }), button: 0, buttons: 1, shift: false, alt: false, mod: false, ...extra });
  const drag = async (tool: Tool, from: Point, to: Point, extra: Partial<CanvasPointer> = {}, up: Partial<CanvasPointer> = extra) => {
    tool.down!(at(from.x, from.y, extra));
    await tick();
    for (let k = 1; k <= 4; k++) tool.move!(at(from.x + ((to.x - from.x) * k) / 4, from.y + ((to.y - from.y) * k) / 4, extra));
    tool.up!(at(to.x, to.y, { ...up, buttons: 0 }));
    await tick(30);
    await c.settled();
    await tick();
  };
  const applies = () => engine.mock.calls.filter((x) => x === 'apply').length;
  const undoLabel = () => displayLabel(c.t, store.getState().doc.undoLabel);
  const objects = () => store.getState().design!.objects;
  const add = async (...objs: KObject[]) => {
    await c.addObjects(objs, 'Add');
    await c.settled();
  };
  return { engine, store, c, ctx, at, toWorld, drag, applies, undoLabel, objects, add };
}
const tick = (ms = 10) => new Promise((r) => setTimeout(r, ms));
async function until(ok: () => boolean, ms = 3000) {
  const end = Date.now() + ms;
  while (!ok() && Date.now() < end) await tick();
}

describe('shape builder tool', () => {
  it('shows the regions, merges a drag across them in one undo step, Alt-drag removes, a click splits one off', async () => {
    const { store, c, ctx, drag, applies, undoLabel, objects, add } = await setup();
    const a = makePathObject(rect(0, 0, 10, 10), 0, 'A');
    const b = makePathObject(rect(5, 5, 15, 15), 1, 'B');
    await add(a, b);
    c.select([a.id, b.id]);
    expect(createActions(c).some((x) => x.id === 'tool.shapeBuilder' && x.keys?.[0] === 'w')).toBe(true);
    const tool = createTool('shapeBuilder', ctx);
    tool.activate!();
    const regions = () => (store.getState().toolPreview as MarksPreview | null)?.paths ?? [];
    await until(() => regions().length === 3);
    expect(regions()).toHaveLength(3);
    expect(tool.hint()).toBe('builders.hints.shapeBuilder');
    // hover lights up one region
    tool.move!({ ...ctxAt(ctx, 2, 2), buttons: 0 });
    expect(regions().filter((r) => r.cls.includes('hover'))).toHaveLength(1);

    // click the overlap: it becomes a shape of its own (B's settings), one undo step
    let before = applies();
    await drag(tool, { x: 7, y: 7 }, { x: 7, y: 7 });
    await until(() => objects().length === 3);
    expect(objects()).toHaveLength(3);
    expect(applies() - before).toBe(1);
    expect(undoLabel()).toBe('Merge areas');
    expect(objects().map((o) => Math.round(area(worldOf(o))))).toEqual([75, 75, 25]);
    expect(objects()[2].thread).toBe(1);
    await c.undo();
    await c.settled();
    expect(objects()).toHaveLength(2);

    // drag from A's part across the overlap into B's part: one shape, one undo step
    c.select([a.id, b.id]);
    await until(() => regions().length === 3);
    before = applies();
    await drag(tool, { x: 2, y: 2 }, { x: 12, y: 12 });
    await until(() => objects().length === 1);
    expect(applies() - before).toBe(1);
    expect(Math.round(area(worldOf(objects()[0])))).toBe(175);
    await c.undo();
    await c.settled();

    // Alt-drag over the overlap removes it from both
    c.select([a.id, b.id]);
    await until(() => regions().length === 3);
    await drag(tool, { x: 6, y: 6 }, { x: 9, y: 9 }, { alt: true });
    await until(() => undoLabel() === 'Remove areas');
    expect(objects().map((o) => Math.round(area(worldOf(o))))).toEqual([75, 75]);
    tool.dispose!();
    c.dispose();
  });

  it('with fewer than two shapes selected a click adds the shape under the pointer', async () => {
    const { c, ctx, objects, add, store } = await setup();
    await add(makePathObject(rect(0, 0, 10, 10), 0, 'A'), makePathObject(rect(5, 5, 15, 15), 1, 'B'));
    c.select([]);
    const tool = createTool('shapeBuilder', ctx);
    tool.activate!();
    expect(tool.hint()).toBe('builders.hints.shapeBuilderSelect');
    tool.down!(ctxAt(ctx, 2, 2));
    tool.up!(ctxAt(ctx, 2, 2));
    await until(() => store.getState().selection.length === 1);
    tool.down!(ctxAt(ctx, 13, 13));
    await until(() => store.getState().selection.length === 2);
    expect(store.getState().selection).toEqual(objects().map((o) => o.id));
    tool.dispose!();
    c.dispose();
  });
});

function ctxAt(ctx: ToolContext, x: number, y: number): CanvasPointer {
  return { world: { x, y }, screen: ctx.toScreen({ x, y }), button: 0, buttons: 1, shift: false, alt: false, mod: false };
}

describe('transform again, Alt copies, rotation centre (Select)', () => {
  it('Ctrl+Shift+D repeats a move; after a Ctrl-release copy it makes another copy at the same offset', async () => {
    const { store, c, ctx, drag, objects, add, undoLabel } = await setup();
    const a = makePathObject(rect(0, 0, 10, 10), 0, 'A');
    await add(a);
    c.select([a.id]);
    const sel = createTool('select', ctx);
    expect(createActions(c).find((x) => x.id === 'edit.transformAgain')?.keys).toEqual(['mod+shift+d']);
    await drag(sel, { x: 3, y: 3 }, { x: 13, y: 3 });
    await until(() => Math.round(store.getState().bounds[a.id]?.min.x ?? 0) === 10);
    expect(await transformAgain(c)).toBe(true);
    await c.settled();
    expect(store.getState().bounds[a.id].min.x).toBeCloseTo(20, 6);
    expect(undoLabel()).toBe('Transform again');

    // Ctrl down on release: a moved copy, selected
    await drag(sel, { x: 23, y: 3 }, { x: 23, y: 18 }, {}, { mod: true });
    await until(() => objects().length === 2);
    expect(undoLabel()).toBe('Move a copy');
    expect(store.getState().bounds[a.id].min.x).toBeCloseTo(20, 6);
    expect(store.getState().bounds[a.id].min.y).toBeCloseTo(0, 6);
    const copy = store.getState().selection[0];
    expect(copy).not.toBe(a.id);
    expect(store.getState().bounds[copy].min.y).toBeCloseTo(15, 6);
    // again: one more copy 15 mm further, the newest selected (a row builds up)
    await transformAgain(c);
    await c.settled();
    expect(objects()).toHaveLength(3);
    const third = store.getState().selection[0];
    expect(store.getState().bounds[third].min.y).toBeCloseTo(30, 6);
    c.dispose();
  });

  it('the centre target moves (snapping to points); rotating turns around it; Alt on release leaves a turned copy; another selection resets it', async () => {
    const { store, c, ctx, drag, objects, add, toWorld, at } = await setup();
    // running stitch: no stitch-angle knob near the rotate handle
    const a = makePathObject(rect(0, 0, 10, 10), 0, 'A', defaultStitch('run'));
    const b = makePathObject(rect(30, 0, 40, 10), 0, 'B', defaultStitch('run'));
    await add(a, b);
    c.select([a.id]);
    const sel = createTool('select', ctx);
    // hidden until the rotate handle is clicked (a drag from the middle still moves the selection)
    const knob0 = toWorld({ x: ctx.toScreen({ x: 5, y: 0 }).x, y: ctx.toScreen({ x: 5, y: 0 }).y - 26 });
    expect(pivotShown(c)).toBe(false);
    sel.down!(at(knob0.x, knob0.y));
    sel.up!(at(knob0.x, knob0.y, { buttons: 0 }));
    expect(pivotShown(c)).toBe(true);
    // drag the target from the centre (5, 5) to near the corner (0.3, 0.2): it snaps onto (0, 0)
    await drag(sel, { x: 5, y: 5 }, { x: 0.3, y: 0.2 });
    expect(pivotOf(c)).toEqual({ x: 0, y: 0 });
    expect(objects()[0].transform).toBeUndefined(); // the object did not move
    // the rotate knob (26 px above the top middle), turned a quarter around (0, 0)
    const knob = toWorld({ x: ctx.toScreen({ x: 5, y: 0 }).x, y: ctx.toScreen({ x: 5, y: 0 }).y - 26 });
    const r = Math.hypot(knob.x, knob.y);
    const a0 = Math.atan2(knob.y, knob.x);
    const turned = { x: r * Math.cos(a0 + Math.PI / 2), y: r * Math.sin(a0 + Math.PI / 2) };
    await drag(sel, knob, turned, { shift: true });
    await until(() => !!objects()[0].transform);
    const box = store.getState().bounds[a.id];
    expect(rectCenter(box).x).toBeCloseTo(-5, 4);
    expect(rectCenter(box).y).toBeCloseTo(5, 4);
    expect(pivotOf(c)).toEqual({ x: 0, y: 0 }); // turning around it leaves it in place
    // Alt on release: the original stays, a turned copy is added (and selected: the centre resets)
    const knob2 = toWorld({ x: ctx.toScreen({ x: -5, y: 0 }).x, y: ctx.toScreen({ x: -5, y: 0 }).y - 26 });
    const r2 = Math.hypot(knob2.x, knob2.y);
    const b0 = Math.atan2(knob2.y, knob2.x);
    await drag(sel, knob2, { x: r2 * Math.cos(b0 + Math.PI / 2), y: r2 * Math.sin(b0 + Math.PI / 2) }, { shift: true, alt: true });
    await until(() => objects().length === 3);
    expect(rectCenter(store.getState().bounds[a.id]).x).toBeCloseTo(-5, 4);
    const copy = store.getState().selection[0];
    expect(rectCenter(store.getState().bounds[copy]).x).toBeCloseTo(-5, 4);
    expect(rectCenter(store.getState().bounds[copy]).y).toBeCloseTo(-5, 4);
    expect(pivotOf(c)).toBeNull();
    // Transform again keeps the moved centre: a ring of copies
    await transformAgain(c);
    await c.settled();
    const fourth = store.getState().selection[0];
    expect(rectCenter(store.getState().bounds[fourth]).x).toBeCloseTo(5, 4);
    expect(rectCenter(store.getState().bounds[fourth]).y).toBeCloseTo(-5, 4);
    // a set centre belongs to its selection
    c.select([b.id]);
    setPivot(c, { x: 1, y: 1 });
    expect(pivotOf(c)).toEqual({ x: 1, y: 1 });
    c.select([a.id]);
    expect(pivotOf(c)).toBeNull();
    c.select([b.id]);
    expect(pivotOf(c)).toBeNull(); // picking the same objects again later: back in the middle
    expect(transformStore(c).getState().last?.copy).toBe(true);
    c.dispose();
  });
});

describe('round corners (Reshape handle, command)', () => {
  it('dragging a corner handle into the corner rounds it, one undo step; the selected corners go with it', async () => {
    const { store, c, ctx, drag, objects, add, applies, undoLabel } = await setup();
    const a = makePathObject(rect(0, 0, 20, 10), 0, 'A');
    await add(a);
    c.select([a.id]);
    const tool = createTool('nodes', ctx);
    tool.activate!();
    const prev = () => store.getState().toolPreview as ReshapePreview;
    expect(prev().corners).toHaveLength(4);
    expect(tool.hint()).toBe('builders.hints.nodes');
    // the top-left handle sits inside the corner, on its bisector
    const h = prev().corners![0].p;
    expect(h.x).toBeCloseTo(h.y, 6);
    const before = applies();
    // 3 mm further in along the bisector → radius 3 · sin 45°
    await drag(tool, h, { x: h.x + 3 / Math.SQRT2, y: h.y + 3 / Math.SQRT2 });
    await until(() => nodesOf(objects()[0]).length === 5);
    expect(applies() - before).toBe(1);
    expect(undoLabel()).toBe('Round corners');
    expect(nodesOf(objects()[0]).some((n) => near(n.p, { x: 0, y: 3 / Math.SQRT2 }, 1e-3))).toBe(true);
    await c.undo();
    await c.settled();
    // all corners selected: one handle rounds every one, each as far as its sides allow
    tool.dispose!();
    const t2 = createTool('nodes', ctx);
    t2.activate!();
    t2.key!(new KeyboardEvent('keydown', { key: 'a', ctrlKey: true }));
    const h2 = (store.getState().toolPreview as ReshapePreview).corners![0].p;
    await drag(t2, h2, { x: h2.x + 40, y: h2.y + 40 });
    await until(() => nodesOf(objects()[0]).length === 6);
    expect(nodesOf(objects()[0])).toHaveLength(6); // radius 5: the short sides become half circles
    t2.dispose!();
    c.dispose();
  });

  it('Round corners… plans every sharp corner of the selection in the chosen style', async () => {
    const { c, objects, add } = await setup();
    await add(makePathObject(rect(0, 0, 20, 10), 0, 'A'));
    const d = c.store.getState().design!;
    const cmd = planRoundCorners(d, [objects()[0].id], 2, 'chamfer');
    expect(cmd?.type === 'batch' && cmd.commands).toHaveLength(1);
    await c.exec(() => cmd);
    await c.settled();
    expect(nodesOf(objects()[0])).toHaveLength(8);
    expect(displayLabel(c.t, c.store.getState().doc.undoLabel)).toBe('Round corners');
    // round: no sharp corners are left afterwards
    await c.exec(() => planRoundCorners(c.store.getState().design!, [objects()[0].id], 1, 'round'));
    await c.settled();
    expect(planRoundCorners(c.store.getState().design!, [objects()[0].id], 1, 'round')).toBeNull();
    c.dispose();
  });
});
