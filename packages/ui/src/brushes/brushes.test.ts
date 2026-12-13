// Brushes: the pure geometry (merge rule, eraser pieces, smoothing keeps corners, join / close) and
// the four tools driven like the canvas does (stroke → object, one undo step, options), on the mock
// engine's geometry.

import { describe, expect, it } from 'vitest';
import { defaultStitch, type KObject, type Path, type PathNode, type Point, type SubPath } from '@kasnak/engine-api';
import { createI18n } from '../i18n';
import { createMockEngine, type MockEngineOptions } from '../testing/mockEngine';
import { ringsArea, ringsOf, simplifyPath } from '../testing/mockGeometry';
import { worldToScreen } from '../lib/view';
import { rectanglePath } from '../lib/shapes';
import { makePathObject } from '../lib/objects';
import { cubicAt, flattenSubPath, polylinePath } from '../lib/bezier';
import { distToPolyline } from '../lib/geometry';
import { Controller, SETTINGS } from '../store/controller';
import { createAppStore } from '../store/store';
import { displayLabel } from '../app/labels';
import { createActions } from '../app/actions';
import { findConflicts } from '../shell/shortcuts';
import { createTool, type CanvasPointer, type ToolContext } from '../tools';
import {
  applySmooth,
  closeSubPathAtEnds,
  eraseSubPath,
  isAreaObject,
  joinSubPaths,
  mergePlan,
  openEnds,
  pickEnds,
  smoothedSection,
  smoothPlan,
  smoothPolyline,
  type Stroke,
} from './geometry';
import { brushStore, stepSize } from './state';

const P = (x: number, y: number): Point => ({ x, y });
const line = (...pts: [number, number][]): SubPath => ({ closed: false, nodes: pts.map(([x, y]) => ({ p: P(x, y), kind: 'corner' as const })) });
const ring = (...pts: [number, number][]): SubPath => ({ ...line(...pts), closed: true });
const near = (a: Point, b: Point, eps = 1e-3) => Math.hypot(a.x - b.x, a.y - b.y) < eps;
const area = (p: Path) => ringsArea(ringsOf(p));

describe('fill brush merge rule', () => {
  const other = (threads: number[]) => (j: number) => threads[j] !== 0;
  it('merges into the touched fill when nothing of another thread sewn after it covers the paint', async () => {
    expect(await mergePlan([0], 1, other([0]), () => false, () => false)).toEqual([0]);
    // an object of another thread above covers the paint: a new object on top
    expect(await mergePlan([0], 2, other([0, 1]), (j) => j === 1, () => false)).toEqual([]);
    // the same thread above does not count, nor another thread that misses the paint
    expect(await mergePlan([0], 3, other([0, 0, 1]), (j) => j === 1, () => false)).toEqual([0]);
  });

  it('a lower fill joins the top one only when nothing of another thread between them overlaps it', async () => {
    const threads = [0, 1, 0];
    expect(await mergePlan([0, 2], 3, other(threads), () => false, () => false)).toEqual([2, 0]);
    expect(await mergePlan([0, 2], 3, other(threads), () => false, (i, j) => i === 0 && j === 1)).toEqual([2]);
    expect(await mergePlan([], 3, other(threads), () => false, () => false)).toEqual([]);
  });

  it('only closed shapes sewn as areas are fills', () => {
    const sq = makePathObject(rectanglePath(P(0, 0), P(10, 10)), 0, 'Sq');
    expect(isAreaObject(sq)).toBe(true);
    expect(isAreaObject({ ...sq, stitch: defaultStitch('run') })).toBe(false);
    expect(isAreaObject({ ...sq, stitch: { ...(defaultStitch('satin') as Extract<KObject['stitch'], { type: 'satin' }>), centre_line: true } })).toBe(false);
    expect(isAreaObject(makePathObject(polylinePath([P(0, 0), P(5, 0)], false), 0, 'L'))).toBe(false);
  });
});

describe('path eraser geometry', () => {
  const across = (x: number, y0: number, y1: number, r = 2): Stroke => ({ points: [P(x, y0), P(x, y1)], r });

  it('cuts the brushed part out of a line, leaving two open ends', () => {
    const pieces = eraseSubPath(line([0, 0], [20, 0]), across(10, -5, 5))!;
    expect(pieces).toHaveLength(2);
    expect(near(pieces[0].nodes[0].p, P(0, 0))).toBe(true);
    expect(near(pieces[0].nodes[1].p, P(8, 0))).toBe(true);
    expect(near(pieces[1].nodes[0].p, P(12, 0))).toBe(true);
    expect(near(pieces[1].nodes[1].p, P(20, 0))).toBe(true);
    expect(pieces.every((p) => !p.closed)).toBe(true);
    // a stroke that misses changes nothing; one that covers everything leaves nothing
    expect(eraseSubPath(line([0, 0], [20, 0]), across(10, 5, 9))).toBeNull();
    expect(eraseSubPath(line([0, 0], [2, 0]), { points: [P(1, 0)], r: 5 })).toEqual([]);
  });

  it('opens a closed outline at the cut: one piece running over the start point', () => {
    const pieces = eraseSubPath(ring([0, 0], [20, 0], [20, 20], [0, 20]), across(10, -1, 1, 1))!;
    expect(pieces).toHaveLength(1);
    const nodes = pieces[0].nodes.map((n) => n.p);
    expect(pieces[0].closed).toBe(false);
    expect(near(nodes[0], P(11, 0))).toBe(true);
    expect(near(nodes[nodes.length - 1], P(9, 0))).toBe(true);
    expect(nodes.slice(1, -1)).toEqual([P(20, 0), P(20, 20), P(0, 20), P(0, 0)]);
  });

  it('keeps the shape of curves (the pieces lie on the original curve)', () => {
    const curve: SubPath = {
      closed: false,
      nodes: [
        { p: P(0, 0), h_out: P(5, 10), kind: 'corner' },
        { p: P(20, 0), h_in: P(15, 10), kind: 'corner' },
      ],
    };
    const original = flattenSubPath(curve, 0.001);
    const pieces = eraseSubPath(curve, across(10, 0, 15, 1.5))!;
    expect(pieces).toHaveLength(2);
    for (const sp of pieces) {
      expect(sp.nodes[0].h_out).toBeDefined();
      const c = [sp.nodes[0].p, sp.nodes[0].h_out!, sp.nodes[1].h_in!, sp.nodes[1].p] as [Point, Point, Point, Point];
      for (const t of [0, 0.25, 0.5, 0.75, 1]) expect(distToPolyline(cubicAt(c, t), original)).toBeLessThan(0.01);
    }
  });
});

describe('smooth brush geometry', () => {
  // a wobbly line along x (±0.1 mm), a sharp corner at (20, 0), then wobbly up to (20, 20)
  const wobbly = (): SubPath => {
    const pts: [number, number][] = [];
    for (let x = 0; x < 20; x++) pts.push([x, x % 2 ? 0.1 : -0.1]);
    for (let y = 0; y <= 20; y++) pts.push([20 + (y % 2 ? 0.1 : -0.1) * (y ? 1 : 0), y]);
    return line(...pts);
  };
  // what paths.ts does, with the mock engine's simplify: average the wobble out, then refit
  const refit = (nodes: PathNode[], a: number, b: number) => simplifyPath(polylinePath(smoothedSection(nodes, a, b, 0.6), false), 0.3).subpaths[0].nodes;

  it('takes the wobble out with fewer points and keeps the sharp corner', () => {
    const sp = wobbly();
    const stroke: Stroke = { points: [P(0, 0), P(20, 0), P(20, 20)], r: 2 };
    const plan = smoothPlan(sp, stroke)!;
    const out = applySmooth(plan, plan.sections.map(([a, b]) => refit(plan.nodes, a, b)));
    expect(out.nodes.length).toBeLessThan(8);
    expect(out.nodes.some((n) => near(n.p, P(20, -0.1), 0.2))).toBe(true);
    expect(near(out.nodes[0].p, sp.nodes[0].p)).toBe(true);
    expect(near(out.nodes[out.nodes.length - 1].p, sp.nodes[sp.nodes.length - 1].p)).toBe(true);
  });

  it('changes only the brushed part: nodes outside the brush stay as they were', () => {
    const sp = wobbly();
    const stroke: Stroke = { points: [P(6, 0), P(14, 0)], r: 1 };
    const plan = smoothPlan(sp, stroke)!;
    const out = applySmooth(plan, plan.sections.map(([a, b]) => refit(plan.nodes, a, b)));
    expect(out.nodes.length).toBeLessThan(sp.nodes.length);
    const before = sp.nodes.filter((n) => n.p.x < 4.5 || n.p.y > 1).map((n) => n.p);
    for (const p of before) expect(out.nodes.some((n) => n.p.x === p.x && n.p.y === p.y)).toBe(true);
    // a stroke away from the line: nothing to smooth
    expect(smoothPlan(sp, { points: [P(5, 10)], r: 1 })).toBeNull();
  });

  it('a ring is worked from a node outside the brush, and closes again', () => {
    const sp = ring([0, 0], [5, 0.2], [10, -0.2], [15, 0.2], [20, 0], [20, 20], [0, 20]);
    const smooth = (st: Stroke) => {
      const plan = smoothPlan(sp, st)!;
      return applySmooth(plan, plan.sections.map(([a, b]) => refit(plan.nodes, a, b)));
    };
    const out = smooth({ points: [P(4, 0), P(16, 0)], r: 1.5 });
    expect(out.closed).toBe(true);
    expect(out.nodes.map((n) => n.p)).toEqual([P(0, 0), P(20, 0), P(20, 20), P(0, 20)]);
    // the start node under the brush: the ring now starts at the first node outside it
    expect(smooth({ points: [P(-1, 0), P(16, 0)], r: 1.5 }).nodes.map((n) => n.p)).toEqual([P(20, 0), P(20, 20), P(0, 20), P(0, 0)]);
  });

  it('averaging takes out short bumps, keeps a sharp corner and both ends exactly', () => {
    const pts: Point[] = [];
    for (let x = 0; x <= 20; x += 0.5) pts.push(P(x, (x * 2) % 2 ? 0.3 : -0.3));
    for (let y = 0.5; y <= 20; y += 0.5) pts.push(P(20 + ((y * 2) % 2 ? 0.3 : -0.3), y));
    const out = smoothPolyline(pts, 1);
    expect(out[0]).toEqual(pts[0]);
    expect(out[out.length - 1]).toEqual(pts[pts.length - 1]);
    // the corner stays an original point (give or take one wobble)
    expect(out.some((p) => pts.includes(p) && near(p, P(20, 0), 0.8))).toBe(true);
    const mid = out.filter((p) => p.x > 3 && p.x < 17);
    expect(Math.max(...mid.map((p) => Math.abs(p.y)))).toBeLessThan(0.1);
    // a smooth shape larger than the strength keeps its size (a 10 mm circle arc)
    const arc = Array.from({ length: 40 }, (_, k) => P(5 * Math.cos((k * Math.PI) / 39), 5 * Math.sin((k * Math.PI) / 39)));
    for (const p of smoothPolyline(arc, 0.6)) expect(Math.abs(Math.hypot(p.x, p.y) - 5)).toBeLessThan(0.1);
  });
});

describe('join brush geometry', () => {
  it('joins two ends, the first line keeping its direction', () => {
    const a = line([0, 0], [10, 0]);
    const b = line([12, 0], [20, 0]);
    expect(joinSubPaths(a, false, b, true).nodes.map((n) => n.p)).toEqual([P(0, 0), P(10, 0), P(12, 0), P(20, 0)]);
    // from a's start to b's end
    expect(joinSubPaths(a, true, b, false).nodes.map((n) => n.p)).toEqual([P(12, 0), P(20, 0), P(0, 0), P(10, 0)]);
    // ends on one spot become one node
    expect(joinSubPaths(a, false, line([10, 0], [10, 5]), true).nodes.map((n) => n.p)).toEqual([P(0, 0), P(10, 0), P(10, 5)]);
  });

  it('closes a line between its two ends', () => {
    const u = closeSubPathAtEnds(line([0, 0], [0, 10], [10, 10], [10, 0]))!;
    expect(u.closed).toBe(true);
    expect(u.nodes).toHaveLength(4);
    const loop = closeSubPathAtEnds(line([0, 0], [0, 10], [10, 10], [0, 0.01]))!;
    expect(loop.nodes).toHaveLength(3);
    expect(closeSubPathAtEnds(line([0, 0], [5, 0]))).toBeNull();
  });

  it('picks the ends nearest the stroke start and end', () => {
    const ends = [...openEnds('a', { subpaths: [line([0, 0], [10, 0])] }), ...openEnds('b', { subpaths: [line([12, 0], [20, 0])] })];
    const [x, y] = pickEnds(ends, { points: [P(10, 0), P(12, 0)], r: 1 })!;
    expect([x.id, x.atStart, y.id, y.atStart]).toEqual(['a', false, 'b', true]);
    expect(pickEnds(ends, { points: [P(10, 0)], r: 1 })).toBeNull();
  });

  it('[ and ] step through the sizes', () => {
    expect(stepSize(6, 1)).toBe(8);
    expect(stepSize(6, -1)).toBe(5);
    expect(stepSize(7, -1)).toBe(6);
    expect(stepSize(50, 1)).toBe(50);
  });
});

// ----- the tools, driven like the canvas does ---------------------------------------------------------

async function setup(opts: MockEngineOptions = {}) {
  const engine = createMockEngine({ settings: { [SETTINGS.firstRun]: true }, ...opts });
  const store = createAppStore();
  const c = new Controller(engine, store, createI18n('en'));
  await c.init();
  await c.settled();
  store.setState({ viewport: { width: 800, height: 600 } });
  c.setView({ centerX: 0, centerY: 0, zoom: 4 });
  const ctx: ToolContext = {
    controller: c,
    store,
    t: c.t,
    state: () => store.getState(),
    px: (n) => n / store.getState().view.zoom,
    toScreen: (p) => worldToScreen(store.getState().view, store.getState().viewport, p),
  };
  const at = (x: number, y: number, extra: Partial<CanvasPointer> = {}): CanvasPointer => ({ world: P(x, y), screen: ctx.toScreen(P(x, y)), button: 0, buttons: 1, shift: false, alt: false, mod: false, ...extra });
  const add = async (...objs: KObject[]) => {
    await c.addObjects(objs, 'Add');
    await c.settled();
  };
  /** Press, drag through the points, release; then wait until the stroke is applied. */
  const stroke = async (id: Parameters<typeof createTool>[0], pts: [number, number][], extra: Partial<CanvasPointer> = {}) => {
    const tool = createTool(id, ctx);
    tool.activate?.();
    tool.down!(at(pts[0][0], pts[0][1], extra));
    for (const [x, y] of pts.slice(1)) tool.move!(at(x, y, extra));
    tool.up!(at(pts[pts.length - 1][0], pts[pts.length - 1][1], { ...extra, buttons: 0 }));
    await waitApplied(c);
    return tool;
  };
  const objects = () => store.getState().design!.objects;
  const undoLabel = () => displayLabel(c.t, store.getState().doc.undoLabel);
  const undo = async () => {
    await c.undo();
    await c.settled();
  };
  return { engine, store, c, ctx, at, add, stroke, objects, undoLabel, undo };
}

async function waitApplied(c: Controller) {
  for (let k = 0; k < 100 && brushStore(c).getState().strokes.length; k++) await new Promise((r) => setTimeout(r, 10));
  await c.settled();
}

const square = (x0: number, y0: number, x1: number, y1: number, thread = 0, name = 'Sq') => makePathObject(rectanglePath(P(x0, y0), P(x1, y1)), thread, name);
const pathOf = (o: KObject) => (o.shape.type === 'path' ? o.shape.path : { subpaths: [] });

describe('fill brush tool', () => {
  it('a stroke becomes a fill in the active thread (one undo step)', async () => {
    const { c, store, stroke, objects, undoLabel, undo } = await setup();
    store.setState({ activeThread: 1 });
    brushStore(c).setState({ size: 4 });
    await stroke('fillBrush', [
      [0, 0],
      [10, 0],
      [20, 0],
    ]);
    expect(objects()).toHaveLength(1);
    const o = objects()[0];
    expect(o.thread).toBe(1);
    expect(o.stitch.type).toBe('fill');
    expect(o.name).toMatch(/^Painted fill/);
    expect(area(pathOf(o))).toBeGreaterThan(70);
    expect(store.getState().selection).toEqual([o.id]);
    expect(undoLabel()).toBe('Fill brush');
    await undo();
    expect(objects()).toHaveLength(0);
    c.dispose();
  });

  it('paint touching a fill of the same thread becomes one shape with it', async () => {
    const { c, add, stroke, objects } = await setup();
    const sq = square(0, 0, 10, 10);
    await add(sq);
    brushStore(c).setState({ size: 4 });
    await stroke('fillBrush', [
      [8, 5],
      [20, 5],
    ]);
    expect(objects()).toHaveLength(1);
    expect(objects()[0].id).toBe(sq.id);
    expect(area(pathOf(objects()[0]))).toBeGreaterThan(100 + 30);
    c.dispose();
  });

  it('makes a new object on top when a fill of another thread sewn after it overlaps the paint', async () => {
    const { c, add, stroke, objects } = await setup();
    const sq = square(0, 0, 10, 10, 0, 'Under');
    const cover = square(12, 0, 22, 10, 1, 'Cover');
    await add(sq, cover);
    brushStore(c).setState({ size: 4 });
    await stroke('fillBrush', [
      [8, 5],
      [20, 5],
    ]);
    expect(objects()).toHaveLength(3);
    expect(objects()[0].shape).toEqual(sq.shape);
    expect(objects()[2].thread).toBe(0);
    c.dispose();
  });

  it('Alt-paint erases from the fills of the same thread (a hole when inside)', async () => {
    const { c, add, stroke, objects, undoLabel } = await setup();
    const sq = square(0, 0, 20, 20);
    const other = square(0, 0, 20, 20, 1, 'Other');
    await add(sq, other);
    brushStore(c).setState({ size: 4 });
    await stroke('fillBrush', [[10, 10]], { alt: true });
    expect(objects()).toHaveLength(2);
    expect(pathOf(objects()[0]).subpaths.length).toBe(2);
    expect(area(pathOf(objects()[0]))).toBeLessThan(400 - 10);
    expect(objects()[1].shape).toEqual(other.shape);
    expect(undoLabel()).toBe('Erase with the fill brush');
    c.dispose();
  });

  it('[ and ] change the size, which the strokes use', async () => {
    const { c, ctx, at } = await setup();
    const tool = createTool('fillBrush', ctx);
    brushStore(c).setState({ size: 6 });
    expect(tool.key!(new KeyboardEvent('keydown', { key: ']' }))).toBe(true);
    expect(brushStore(c).getState().size).toBe(8);
    tool.key!(new KeyboardEvent('keydown', { key: '[' }));
    tool.key!(new KeyboardEvent('keydown', { key: '[' }));
    expect(brushStore(c).getState().size).toBe(5);
    expect(tool.key!(new KeyboardEvent('keydown', { key: 'a' }))).toBe(false);
    // the brush circle follows the pointer (mouse, pen or touch) and goes when it leaves the canvas
    tool.move!(at(3, 4));
    expect(brushStore(c).getState().cursor).toEqual(P(3, 4));
    tool.leave!();
    expect(brushStore(c).getState().cursor).toBeNull();
    c.dispose();
  });
});

describe('smooth brush, path eraser and join brush tools', () => {
  const wobblyLine = (): KObject => {
    const pts: Point[] = [];
    for (let x = 0; x <= 30; x++) pts.push(P(x, x % 2 ? 0.15 : -0.15));
    return { ...makePathObject(polylinePath(pts, false), 0, 'Wobbly'), stitch: defaultStitch('run') };
  };

  it('smooth brush: fewer points along the brushed part, one undo step', async () => {
    const { c, add, stroke, objects, undoLabel, undo } = await setup();
    const o = wobblyLine();
    await add(o);
    c.select([o.id]);
    brushStore(c).setState({ size: 4, strength: 4 });
    await stroke('smoothBrush', [
      [5, 0],
      [25, 0],
    ]);
    const after = pathOf(objects()[0]).subpaths[0].nodes;
    expect(after.length).toBeLessThan(15);
    expect(after[0].p).toEqual(P(0, -0.15));
    expect(undoLabel()).toBe('Smooth brush');
    await undo();
    expect(pathOf(objects()[0]).subpaths[0].nodes).toHaveLength(31);
    c.dispose();
  });

  it('path eraser: a line loses the brushed part; a fill gets a notch', async () => {
    const { c, add, stroke, objects, undoLabel } = await setup();
    const l = { ...makePathObject(polylinePath([P(0, 0), P(30, 0)], false), 0, 'Line'), stitch: defaultStitch('run') };
    const sq = square(40, 0, 60, 20);
    await add(l, sq);
    c.select([l.id, sq.id]);
    brushStore(c).setState({ size: 4 });
    await stroke('pathEraser', [
      [15, -5],
      [15, 5],
    ]);
    const sps = pathOf(objects()[0]).subpaths;
    expect(sps).toHaveLength(2);
    expect(sps.every((sp) => !sp.closed)).toBe(true);
    expect(undoLabel()).toBe('Path eraser');
    await stroke('pathEraser', [
      [50, -5],
      [50, 5],
    ]);
    const notched = pathOf(objects()[1]);
    expect(notched.subpaths.every((sp) => sp.closed)).toBe(true);
    expect(area(notched)).toBeLessThan(400 - 10);
    c.dispose();
  });

  it('join brush: joins two selected lines between their ends; closes one line between its two ends', async () => {
    const { c, add, stroke, objects, undoLabel } = await setup();
    const a = { ...makePathObject(polylinePath([P(0, 0), P(10, 0)], false), 0, 'A'), stitch: defaultStitch('run') };
    const b = { ...makePathObject(polylinePath([P(13, 0), P(20, 0)], false), 0, 'B'), stitch: defaultStitch('run') };
    await add(a, b);
    c.select([a.id, b.id]);
    brushStore(c).setState({ size: 2 });
    await stroke('joinBrush', [
      [10, 0],
      [13, 0],
    ]);
    expect(objects()).toHaveLength(1);
    expect(pathOf(objects()[0]).subpaths[0].nodes.map((n) => n.p)).toEqual([P(0, 0), P(10, 0), P(13, 0), P(20, 0)]);
    expect(undoLabel()).toBe('Join lines');
    const u = { ...makePathObject(polylinePath([P(0, 10), P(0, 20), P(10, 20), P(10, 11)], false), 0, 'U'), stitch: defaultStitch('run') };
    await add(u);
    c.select([u.id]);
    await stroke('joinBrush', [
      [0, 10],
      [10, 11],
    ]);
    expect(pathOf(objects()[1]).subpaths[0].closed).toBe(true);
    expect(undoLabel()).toBe('Close line');
    c.dispose();
  });

  it('nothing under the brush: a hint, no change', async () => {
    const { c, add, stroke, store } = await setup();
    await add(wobblyLine());
    c.select([]);
    const n = store.getState().doc.revision;
    await stroke('pathEraser', [
      [10, 30],
      [20, 30],
    ]);
    expect(store.getState().doc.revision).toBe(n);
    expect(store.getState().toasts.some((t) => /Nothing under the brush/.test(t.message))).toBe(true);
    c.dispose();
  });
});

describe('brush actions', () => {
  it('each brush has a free shortcut in the registry; hidden without geometry', async () => {
    const { c } = await setup();
    const actions = createActions(c);
    const keys = Object.fromEntries(['fillBrush', 'smoothBrush', 'pathEraser', 'joinBrush'].map((id) => [id, actions.find((a) => a.id === `tool.${id}`)?.keys]));
    expect(keys).toEqual({ fillBrush: ['b'], smoothBrush: ['shift+s'], pathEraser: ['x'], joinBrush: ['shift+j'] });
    expect([...findConflicts(actions).keys()]).toEqual([]);
    c.dispose();
    const web = await setup({ geometry: false });
    expect(createActions(web.c).some((a) => a.id === 'tool.fillBrush')).toBe(false);
    web.c.dispose();
  });
});
