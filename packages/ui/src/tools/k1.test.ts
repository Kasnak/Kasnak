// Wave K1 canvas tools (ui-canvas): snapping, guides, view history, true size, lasso / crossing /
// stacked selection, rounded rectangles, ring, triple manual stitches, continue a line, mirror,
// knife, eyedropper, angle lines.

import { afterEach, describe, expect, it } from 'vitest';
import { defaultStitch, newObject, type KObject, type Path } from '@kasnak/engine-api';
import { createI18n } from '../i18n';
import { createMockEngine, type MockEngineOptions } from '../testing/mockEngine';
import { PX_PER_MM, worldToScreen } from '../lib/view';
import { rectanglePath } from '../lib/shapes';
import { makePathObject } from '../lib/objects';
import { polylinePath } from '../lib/bezier';
import { translation } from '../lib/geometry';
import { Controller, SETTINGS } from '../store/controller';
import { createAppStore } from '../store/store';
import { displayLabel } from '../app/labels';
import { createActions } from '../app/actions';
import { createTool, type CanvasPointer, type Tool, type ToolContext } from '.';
import { DEFAULT_SNAP_PREFS, snapBox, snapPoint } from './snap';
import { addCentreGuides, endGuideDrag, guideAt, moveGuideDrag, setGuidePosition, startRulerDrag } from './guides';
import { parseRoundedRect, roundedRectPath, radiusHandles, selectedRoundedRect } from './roundedRect';
import { ringShape } from './ringTool';
import { tripleStitches } from './digitizeTools';
import { reflection } from './mirrorTool';
import { threadForColor } from './eyedropperTool';
import { primePixels, clearEdgeMaps } from './edgeSnap';
import { crossesLine, insideLasso, nextInStack } from './lasso';
import { previousView, trackViewHistory, zoomToHoop } from '../canvas/viewHistory';
import { saveCalibration } from '../canvas/trueSize';

async function setup(opts: MockEngineOptions = {}) {
  const engine = createMockEngine({ settings: { [SETTINGS.firstRun]: true }, ...opts });
  const store = createAppStore();
  const c = new Controller(engine, store, createI18n('en'));
  await c.init();
  await c.settled();
  store.setState({ viewport: { width: 800, height: 600 }, showRulers: true });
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
  const drag = (tool: Tool, from: [number, number], to: [number, number], extra: Partial<CanvasPointer> = {}) => {
    tool.down!(at(from[0], from[1], extra));
    for (let k = 1; k <= 4; k++) tool.move!(at(from[0] + ((to[0] - from[0]) * k) / 4, from[1] + ((to[1] - from[1]) * k) / 4, extra));
    tool.up!(at(to[0], to[1], { ...extra, buttons: 0 }));
  };
  return { engine, store, c, ctx, at, applies, undoLabel, add, drag };
}
const tick = (ms = 20) => new Promise((r) => setTimeout(r, ms));
const square = (x: number, y: number, size = 10, name = 'Sq') => makePathObject(rectanglePath({ x, y }, { x: x + size, y: y + size }), 0, name);
const nodesOf = (o: KObject) => (o.shape.type === 'path' ? o.shape.path.subpaths[0].nodes : []);

afterEach(() => clearEdgeMaps());

describe('magnetic snapping (CV-06)', () => {
  it('snaps a point to other objects’ points within 6 px, axis-wise to guides / edges, to the grid only when asked; Alt bypasses', async () => {
    const { store, c, ctx, add } = await setup();
    const sq = square(20, 20);
    await add(sq);
    // 1 mm = 4 px from the corner (20, 20): snaps onto it
    let r = snapPoint(ctx, { x: 20.8, y: 20.6 });
    expect(r.p).toEqual({ x: 20, y: 20 });
    expect(r.hint?.point?.kind).toBe('point');
    expect(snapPoint(ctx, { x: 20.8, y: 20.6 }, { bypass: true }).p).toEqual({ x: 20.8, y: 20.6 });
    expect(snapPoint(ctx, { x: 20.8, y: 20.6 }, { exclude: new Set([sq.id]) }).p).not.toEqual({ x: 20, y: 20 });
    // a guide: x snaps, y stays
    await c.exec(() => ({ type: 'set_guides', guides: [{ orientation: 'vertical', position: -30 }] }));
    r = snapPoint(ctx, { x: -29.3, y: -12.3 });
    expect(r.p).toEqual({ x: -30, y: -12.3 });
    expect(r.hint?.x?.kind).toBe('guide');
    // grid: off by default, on request
    expect(DEFAULT_SNAP_PREFS.grid).toBe(false);
    // (the adaptive grid at 4 px/mm has 5 mm steps)
    expect(snapPoint(ctx, { x: -14.5, y: -12.4 }).p).toEqual({ x: -14.5, y: -12.4 });
    store.setState({ snapPrefs: { ...store.getState().snapPrefs, grid: true } });
    const g = snapPoint(ctx, { x: -14.5, y: -12.4 });
    expect(g.hint?.x?.kind).toBe('grid');
    expect(g.p).toEqual({ x: -15, y: -12.4 });
    // master switch
    store.setState({ snapPrefs: { ...store.getState().snapPrefs, enabled: false } });
    expect(snapPoint(ctx, { x: 20.8, y: 20.6 }).p).toEqual({ x: 20.8, y: 20.6 });
    c.dispose();
  });

  it('moving a selection snaps its box to other objects’ edges and centres, as one undo step; Alt moves freely', async () => {
    const { store, c, ctx, at, add, applies } = await setup();
    const a = square(0, 0, 10, 'A');
    const b = square(30, 30, 10, 'B');
    await add(a, b);
    c.select([a.id]);
    const tool = createTool('select', ctx);
    const n0 = applies();
    tool.down!(at(5, 5));
    await tick();
    tool.move!(at(10, 10));
    tool.move!(at(24.7, 13)); // right edge 29.7 → B's left edge 30
    expect(store.getState().snapHint?.x?.at).toBeCloseTo(30);
    tool.up!(at(24.7, 13, { buttons: 0 }));
    await tick();
    await c.settled();
    expect(applies()).toBe(n0 + 1);
    const m = store.getState().design!.objects.find((o) => o.id === a.id)!.transform!;
    expect(m[4]).toBeCloseTo(20);
    expect(store.getState().snapHint).toBeNull();
    // Alt: free
    tool.down!(at(25, 13, { alt: true }));
    await tick();
    tool.move!(at(28, 16, { alt: true }));
    tool.move!(at(29.6, 16, { alt: true }));
    tool.up!(at(29.6, 16, { alt: true, buttons: 0 }));
    await tick();
    await c.settled();
    expect(store.getState().design!.objects.find((o) => o.id === a.id)!.transform![4]).toBeCloseTo(24.6);
    // snapBox helper directly
    const box = snapBox(ctx, { min: { x: 41, y: 0 }, max: { x: 47, y: 10 } }, { exclude: new Set([a.id]) });
    expect(box.dx).toBeCloseTo(-1); // left edge 41 → B's right edge 40
    c.dispose();
  });
});

describe('guides (CV-05)', () => {
  it('drag out of a ruler, move, type a position, drag back to delete — one undo step each', async () => {
    const { store, c, ctx, at, applies, undoLabel } = await setup();
    // the top ruler (screen y < 20) gives a horizontal guide
    let g = startRulerDrag(ctx, { x: 300, y: 10 }, { x: -25, y: -72.5 })!;
    expect(g.orientation).toBe('horizontal');
    g = moveGuideDrag(ctx, g, { x: -25, y: 12.3 }, ctx.toScreen({ x: -25, y: 12.3 }), { alt: false, shift: true });
    expect(g.position).toBe(12);
    expect(store.getState().guideDrag?.position).toBe(12);
    const n0 = applies();
    await endGuideDrag(ctx, g);
    await c.settled();
    expect(applies()).toBe(n0 + 1);
    expect(undoLabel()).toBe('Add guide');
    expect(store.getState().design!.guides).toEqual([{ orientation: 'horizontal', position: 12 }]);
    // Select: drag the guide on empty canvas
    const tool = createTool('select', ctx);
    expect(guideAt(ctx, ctx.toScreen({ x: 60, y: 12 }))).toBe(0);
    tool.down!(at(60, 12));
    await tick();
    tool.move!(at(60, 16));
    tool.move!(at(60, 20, { shift: true }));
    tool.up!(at(60, 20, { buttons: 0 }));
    await c.settled();
    expect(store.getState().design!.guides![0].position).toBe(20);
    expect(undoLabel()).toBe('Move guide');
    // double-click opens the position field; a typed value moves it
    tool.doubleClick!(at(60, 20));
    await tick();
    expect(store.getState().guideEdit).toBe(0);
    await setGuidePosition(c, 0, -7.5);
    await c.settled();
    expect(store.getState().design!.guides![0].position).toBe(-7.5);
    // back onto the ruler: deleted
    tool.down!(at(60, -7.5));
    await tick();
    tool.move!(at(60, -20));
    tool.move!({ ...at(60, -73), screen: { x: 300, y: 8 } });
    expect(store.getState().guideDrag?.remove).toBe(true);
    tool.up!({ ...at(60, -73), screen: { x: 300, y: 8 }, buttons: 0 });
    await c.settled();
    expect(store.getState().design!.guides).toEqual([]);
    expect(undoLabel()).toBe('Delete guide');
    // centre guides
    await addCentreGuides(c);
    await c.settled();
    expect(store.getState().design!.guides).toHaveLength(2);
    c.dispose();
  });
});

describe('view (CV-01, CV-12)', () => {
  it('previous view walks back through rested views; zoom to hoop fits the sewing field', async () => {
    const { store, c } = await setup();
    const stop = trackViewHistory(c);
    const v0 = store.getState().view;
    c.setView({ centerX: 10, centerY: 0, zoom: 8 });
    await tick(420);
    c.setView({ centerX: 50, centerY: 20, zoom: 12 });
    await tick(420);
    expect(previousView(c)).toBe(true);
    expect(store.getState().view).toEqual({ centerX: 10, centerY: 0, zoom: 8 });
    expect(previousView(c)).toBe(true);
    expect(store.getState().view).toEqual(v0);
    expect(previousView(c)).toBe(false);
    zoomToHoop(c);
    expect(store.getState().view.centerX).toBeCloseTo(0);
    expect(store.getState().view.zoom).toBeGreaterThan(1);
    stop();
    c.dispose();
  });

  it('true-size calibration makes 100 % real millimetres and is saved per device', async () => {
    const { store, c } = await setup();
    saveCalibration(4.2);
    expect(PX_PER_MM).toBeCloseTo(4.2);
    c.zoom100();
    expect(store.getState().view.zoom).toBeCloseTo(4.2);
    expect(localStorage.getItem('kasnak.screenPxPerMm')).toBe('4.2');
    saveCalibration(null);
    expect(PX_PER_MM).toBeCloseTo(96 / 25.4);
    c.dispose();
  });
});

describe('selection (SE-02, SE-04)', () => {
  it('Alt-drag lasso selects enclosed objects, Ctrl+Alt-drag selects crossed ones', async () => {
    const { store, c, ctx, at, add } = await setup();
    const a = square(0, 0, 10, 'A');
    const b = square(20, 0, 10, 'B');
    const d = square(0, 20, 10, 'D');
    await add(a, b, d);
    c.select([]);
    const tool = createTool('select', ctx);
    // a loop around A and B only
    const loop: [number, number][] = [
      [-3, -3],
      [35, -3],
      [35, 13],
      [-3, 13],
    ];
    tool.down!(at(-3, -3, { alt: true }));
    await tick();
    for (const [x, y] of loop.slice(1)) tool.move!(at(x, y, { alt: true }));
    expect(store.getState().toolPreview?.kind).toBe('marks');
    tool.up!(at(-3, 12, { alt: true, buttons: 0 }));
    await tick(40);
    expect([...store.getState().selection].sort()).toEqual([a.id, b.id].sort());
    // crossing line through A and D
    tool.down!(at(5, -5, { alt: true, mod: true }));
    await tick();
    tool.move!(at(5, 10, { alt: true, mod: true }));
    tool.move!(at(5, 35, { alt: true, mod: true }));
    tool.up!(at(5, 35, { alt: true, mod: true, buttons: 0 }));
    await tick(40);
    expect([...store.getState().selection].sort()).toEqual([a.id, d.id].sort());
    // helpers
    expect(insideLasso([{ points: [{ x: 1, y: 1 }], closed: false }], [{ x: 0, y: 0 }, { x: 2, y: 0 }, { x: 2, y: 2 }, { x: 0, y: 2 }])).toBe(true);
    expect(crossesLine([{ points: [{ x: 0, y: 1 }, { x: 2, y: 1 }], closed: false }], [{ x: 1, y: 0 }, { x: 1, y: 2 }])).toBe(true);
    c.dispose();
  });

  it('Alt-click walks down stacked objects and offers a chooser', async () => {
    const { store, c, ctx, at, add } = await setup();
    const bottom = square(0, 0, 20, 'Bottom');
    const top = square(5, 5, 10, 'Top');
    await add(bottom, top);
    c.select([]);
    const tool = createTool('select', ctx);
    const altClick = async () => {
      tool.down!(at(10, 10, { alt: true }));
      tool.up!(at(10, 10, { alt: true, buttons: 0 }));
      await tick(40);
    };
    await altClick();
    expect(store.getState().selection).toEqual([top.id]);
    expect(store.getState().stackChooser?.ids).toEqual([top.id, bottom.id]);
    await altClick();
    expect(store.getState().selection).toEqual([bottom.id]);
    await altClick();
    expect(store.getState().selection).toEqual([top.id]);
    expect(nextInStack(['a', 'b'], 'b')).toBe('a');
    c.dispose();
  });
});

describe('shapes (IN-02, IN-03, IN-12, IN-13)', () => {
  it('rounded rectangles: built and recognised; radius handles (drag = all corners, Alt = one) as one undo step; new rectangles use the corner radius', async () => {
    const path = roundedRectPath({ x0: 0, y0: 0, x1: 40, y1: 20, radii: [5, 0, 3, 3] });
    expect(parseRoundedRect(path)).toMatchObject({ x0: 0, y0: 0, x1: 40, y1: 20, radii: [5, 0, 3, 3] });
    expect(parseRoundedRect(rectanglePath({ x: 0, y: 0 }, { x: 10, y: 5 }))?.radii).toEqual([0, 0, 0, 0]);
    expect(parseRoundedRect(polylinePath([{ x: 0, y: 0 }, { x: 10, y: 0 }, { x: 5, y: 8 }], true))).toBeNull();

    const { store, c, ctx, at, add, applies, undoLabel } = await setup();
    const rect = { ...makePathObject(rectanglePath({ x: 0, y: 0 }, { x: 40, y: 20 }), 0, 'R'), transform: translation(10, 10) };
    await add(rect);
    c.select([rect.id]);
    const rr = selectedRoundedRect(store.getState())!;
    expect(rr).not.toBeNull();
    const h = radiusHandles(rr, ctx.toScreen)[0]; // top-left
    const tool = createTool('select', ctx);
    const n0 = applies();
    const w = h.world;
    tool.down!({ ...at(w.x, w.y), screen: h.screen });
    tool.move!(at(w.x + 2, w.y + 2));
    tool.move!(at(14, 14)); // local (4, 4) → radius 4
    tool.up!(at(14, 14, { buttons: 0 }));
    await c.settled();
    expect(applies()).toBe(n0 + 1);
    expect(undoLabel()).toBe('Corner radius');
    let o = store.getState().design!.objects[0];
    expect(o.shape.type === 'path' && parseRoundedRect(o.shape.path)?.radii).toEqual([4, 4, 4, 4]);
    // Alt: just that corner
    const rr2 = selectedRoundedRect(store.getState())!;
    const h2 = radiusHandles(rr2, ctx.toScreen)[2]; // bottom-right
    tool.down!({ ...at(h2.world.x, h2.world.y, { alt: true }), screen: h2.screen });
    tool.move!(at(h2.world.x - 1, h2.world.y - 1, { alt: true }));
    tool.move!(at(50 - 6, 30 - 6, { alt: true }));
    tool.up!(at(50 - 6, 30 - 6, { alt: true, buttons: 0 }));
    await c.settled();
    o = store.getState().design!.objects[0];
    expect(o.shape.type === 'path' && parseRoundedRect(o.shape.path)?.radii).toEqual([4, 4, 6, 4]);
    // the rectangle tool with a corner radius
    store.setState({ rectRadius: 3 });
    const rt = createTool('rect', ctx);
    rt.down!(at(-60, -40, { mod: true }));
    rt.move!(at(-50, -30, { mod: true }));
    rt.up!(at(-40, -30, { mod: true }));
    await c.settled();
    const nr = store.getState().design!.objects[1];
    expect(nr.shape.type === 'path' && parseRoundedRect(nr.shape.path)?.radii).toEqual([3, 3, 3, 3]);
    c.dispose();
  });

  it('ring tool: outer size, then band width → a satin column with closed rails and radial rungs (one undo step)', async () => {
    const sh = ringShape({ c: { x: 0, y: 0 }, rx: 20, ry: 10, width: 4 });
    expect(sh.rail_a.subpaths[0].closed && sh.rail_b.subpaths[0].closed).toBe(true);
    expect(sh.rail_b.subpaths[0].nodes[0].p).toEqual({ x: 16, y: 0 });
    expect(sh.rungs).toHaveLength(8);

    const { store, c, ctx, at, applies, undoLabel } = await setup();
    const tool = createTool('ring', ctx);
    expect(tool.hint()).toBe('canvasK1.hint_ring');
    tool.down!(at(-21, -21, { mod: true }));
    tool.move!(at(0, 0, { mod: true }));
    tool.move!(at(19, 19, { mod: true }));
    tool.up!(at(19, 19, { mod: true, buttons: 0 }));
    expect(tool.hint()).toBe('canvasK1.hint_ringWidth');
    tool.move!(at(14, -1, { buttons: 0 })); // 6 mm inside the outer circle (r = 20, centre (-1,-1))
    const n0 = applies();
    tool.down!(at(14, -1));
    await c.settled();
    expect(applies()).toBe(n0 + 1);
    const o = store.getState().design!.objects[0];
    expect(o.shape.type).toBe('column');
    expect(o.stitch.type).toBe('satin');
    if (o.shape.type !== 'column') throw new Error();
    expect(o.shape.rail_a.subpaths[0].nodes[0].p.x).toBeCloseTo(19);
    expect(o.shape.rail_b.subpaths[0].nodes[0].p.x).toBeCloseTo(14, 0);
    expect(undoLabel()).toBe('Add Ring 1');
    c.dispose();
  });

  it('manual stitches: triple mode sews every stitch three times', async () => {
    expect(tripleStitches([{ x: 0, y: 0 }, { x: 3, y: 0 }, { x: 6, y: 1 }])).toEqual([
      { x: 0, y: 0 },
      { x: 3, y: 0 },
      { x: 0, y: 0 },
      { x: 3, y: 0 },
      { x: 6, y: 1 },
      { x: 3, y: 0 },
      { x: 6, y: 1 },
    ]);
    const { store, c, ctx, at } = await setup();
    store.setState({ manualTriple: true });
    const tool = createTool('manual', ctx);
    tool.down!(at(-31, -33, { alt: true }));
    tool.down!(at(-27, -33, { alt: true }));
    tool.key!(new KeyboardEvent('keydown', { key: 'Enter' }));
    await c.settled();
    const o = store.getState().design!.objects[0];
    expect(o.shape.type === 'points' && o.shape.points).toHaveLength(4);
    c.dispose();
  });

  it('line tools continue the selected open line from its end (or its start, keeping the direction) as one undo step', async () => {
    const { store, c, ctx, at, add, applies, undoLabel } = await setup();
    const line = { ...makePathObject(polylinePath([{ x: 0, y: 0 }, { x: 20, y: 0 }], false), 0, 'Line'), transform: translation(5, 5) };
    await add(line);
    c.select([line.id]);
    c.setTool('line');
    const tool = createTool('line', ctx);
    const n0 = applies();
    tool.down!(at(25, 5)); // the end (world)
    tool.down!(at(35, 15, { alt: true }));
    tool.key!(new KeyboardEvent('keydown', { key: 'Enter' }));
    await c.settled();
    expect(applies()).toBe(n0 + 1);
    expect(undoLabel()).toBe('Continue line');
    let o = store.getState().design!.objects[0];
    expect(store.getState().design!.objects).toHaveLength(1);
    expect(nodesOf(o).map((n) => n.p)).toEqual([
      { x: 0, y: 0 },
      { x: 20, y: 0 },
      { x: 30, y: 10 },
    ]);
    // from the start with the open-shape tool: new points go before it
    c.select([line.id]);
    c.setTool('openShape');
    const j = createTool('openShape', ctx);
    j.down!(at(5, 5));
    j.up!(at(5, 5, { buttons: 0 }));
    j.down!(at(-5, 5, { alt: true }));
    j.up!(at(-5, 5, { alt: true, buttons: 0 }));
    j.key!(new KeyboardEvent('keydown', { key: 'Enter' }));
    await c.settled();
    o = store.getState().design!.objects[0];
    expect(nodesOf(o).map((n) => n.p)).toEqual([
      { x: -10, y: 0 },
      { x: 0, y: 0 },
      { x: 20, y: 0 },
      { x: 30, y: 10 },
    ]);
    c.dispose();
  });
});

describe('arrange (AR-06, AR-15)', () => {
  it('mirror across a drawn line (one undo step; Alt keeps the original)', async () => {
    const m = reflection({ x: 0, y: 0 }, { x: 0, y: 10 })!; // the y axis
    expect(m).toEqual([-1, 0, 0, 1, 0, 0]);
    const { store, c, ctx, at, add, undoLabel } = await setup();
    const sq = square(10, 0, 10);
    await add(sq);
    c.select([sq.id]);
    const tool = createTool('mirror', ctx);
    tool.down!(at(0, -30, { mod: true }));
    tool.move!(at(0, -10, { mod: true }));
    tool.move!(at(0, 30, { mod: true }));
    expect(store.getState().dragTransform).toEqual([-1, 0, 0, 1, 0, 0]);
    tool.up!(at(0, 30, { mod: true, buttons: 0 }));
    await c.settled();
    expect(undoLabel()).toBe('Mirror across line');
    expect(store.getState().design!.objects[0].transform?.[0]).toBeCloseTo(-1);
    tool.down!(at(0, -30, { mod: true }));
    tool.move!(at(0, 30, { mod: true }));
    tool.up!(at(0, 30, { mod: true, alt: true, buttons: 0 }));
    await c.settled();
    expect(store.getState().design!.objects).toHaveLength(2);
    c.dispose();
  });

  it('knife cuts the shapes the line crosses into pieces that keep their settings (one undo step); hidden without geometry', async () => {
    const { store, c, ctx, at, add, applies, undoLabel } = await setup();
    const sq = { ...square(0, 0, 20, 'Patch'), thread: 0 };
    sq.stitch = defaultStitch('satin');
    await add(sq);
    c.select([]);
    const tool = createTool('knife', ctx);
    const n0 = applies();
    tool.down!(at(10, -10, { mod: true }));
    tool.move!(at(10, 0, { mod: true }));
    tool.move!(at(10, 30, { mod: true }));
    tool.up!(at(10, 30, { mod: true, buttons: 0 }));
    await tick(60);
    await c.settled();
    expect(applies()).toBe(n0 + 1);
    expect(undoLabel()).toBe('Knife');
    const objs = store.getState().design!.objects;
    expect(objs).toHaveLength(2);
    expect(objs.every((o) => o.stitch.type === 'satin' && o.name.startsWith('Patch'))).toBe(true);
    expect(store.getState().selection).toHaveLength(2);
    // no geometry: no knife
    const web = await setup({ geometry: false });
    const actions = createActions(web.c);
    expect(actions.find((a) => a.id === 'tool.knife')?.available ?? false).toBe(false);
    web.c.dispose();
    c.dispose();
  });
});

describe('eyedropper (CO-03) and angle lines (IN-09)', () => {
  it('picks an object’s thread; image colours snap to the palette or the chart', async () => {
    expect(threadForColor([{ color: '#ff0000', name: 'Red' }], null, '#fa0505')).toEqual({ index: 0 });
    expect(threadForColor([{ color: '#ff0000', name: 'Red' }], [{ color: '#00ff00', name: 'Green' }], '#05f005')).toEqual({ add: { color: '#00ff00', name: 'Green' } });
    expect(threadForColor([], null, '#123456')).toEqual({ add: { color: '#123456', name: '#123456' } });

    const { engine, store, c, ctx, at, add } = await setup();
    const sq = { ...square(0, 0, 10), thread: 2 };
    await add(sq);
    const tool = createTool('eyedropper', ctx);
    tool.down!(at(5, 5));
    await tick(40);
    expect(store.getState().activeThread).toBe(2);
    // the tracing image: a pure blue image → a new / matching thread
    const asset = await engine.putAsset!(new Uint8Array([9]), 'blue.png');
    const data = new Uint8ClampedArray(4 * 4 * 4);
    for (let i = 0; i < 16; i++) data.set([20, 40, 220, 255], i * 4);
    primePixels(asset, { width: 4, height: 4, data });
    await c.setBackdrop({ asset, center: { x: 50, y: 0 }, width: 20, height: 20, rotation_deg: 0, opacity: 0.5, visible: true, locked: true }, 'Add');
    await c.settled();
    const before = store.getState().design!.palette.length;
    tool.down!(at(50, 0));
    await tick(60);
    await c.settled();
    const pal = store.getState().design!.palette;
    const idx = store.getState().activeThread;
    // either an existing blue was close enough or one was added
    expect(pal[idx].color.toLowerCase()).toMatch(/^#/);
    expect(pal.length === before || pal.length === before + 1).toBe(true);
    c.dispose();
  });

  it('angle lines: drag across a fill adds a line in shape coordinates (one undo step); Delete removes; Reshape edits them', async () => {
    const { store, c, ctx, at, add, applies, undoLabel } = await setup();
    const fill = { ...square(0, 0, 30, 'Fill'), transform: translation(10, 0) };
    await add(fill);
    c.select([fill.id]);
    const tool = createTool('angleLines', ctx);
    tool.activate?.();
    expect(tool.hint()).toBe('canvasK1.hint_angleLines');
    const n0 = applies();
    tool.down!(at(15, 5));
    tool.move!(at(20, 10));
    tool.move!(at(35, 25));
    expect(store.getState().toolPreview?.kind).toBe('marks');
    tool.up!(at(35, 25, { buttons: 0 }));
    await c.settled();
    expect(applies()).toBe(n0 + 1);
    expect(undoLabel()).toBe('Add angle line');
    let o = store.getState().design!.objects[0];
    expect(o.angle_lines).toEqual([
      [
        { x: 5, y: 5 },
        { x: 25, y: 25 },
      ],
    ]);
    // Reshape: drag an angle-line end
    c.setTool('nodes');
    const rs = createTool('nodes', ctx);
    rs.activate?.();
    rs.down!(at(35, 25, { alt: true }));
    rs.move!(at(36, 24, { alt: true }));
    rs.move!(at(38, 22, { alt: true }));
    rs.up!(at(38, 22, { alt: true, buttons: 0 }));
    await c.settled();
    o = store.getState().design!.objects[0];
    expect(o.angle_lines?.[0][1]).toEqual({ x: 28, y: 22 });
    rs.dispose?.();
    // the tool: click the line, Delete
    c.setTool('angleLines');
    tool.down!(at(26.5, 13.5)); // the middle of the moved line (15,5)–(38,22)
    tool.up!(at(26.5, 13.5, { buttons: 0 }));
    expect(tool.key!(new KeyboardEvent('keydown', { key: 'Delete' }))).toBe(true);
    await c.settled();
    expect(store.getState().design!.objects[0].angle_lines).toEqual([]);
    tool.dispose?.();
    c.dispose();
  });
});

describe('closed-path guard', () => {
  it('knife pieces of an unknown path stay paths', () => {
    const p: Path = rectanglePath({ x: 0, y: 0 }, { x: 1, y: 1 });
    expect(p.subpaths[0].closed).toBe(true);
    expect(newObject({ type: 'path', path: p }, defaultStitch('fill'), 0, 'x').shape.type).toBe('path');
  });
});
