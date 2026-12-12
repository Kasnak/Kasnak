// Closed / open shape tools (point-based digitizing / tracing) and the "new stitch" pickers.

import { afterEach, describe, expect, it } from 'vitest';
import type { KObject, PathNode } from '@kasnak/engine-api';
import { createI18n } from '../i18n';
import { createMockEngine, type MockEngineOptions } from '../testing/mockEngine';
import { worldToScreen } from '../lib/view';
import { pointsToPath } from '../lib/pointPath';
import { cubicAt, polylinePath, segmentCubic } from '../lib/bezier';
import { distToSegment } from '../lib/geometry';
import { makePathObject } from '../lib/objects';
import { stitchForNew } from '../lib/newStitch';
import { Controller, SETTINGS } from '../store/controller';
import { createAppStore } from '../store/store';
import { displayLabel } from '../app/labels';
import { createTool, type CanvasPointer, type ToolContext } from '.';
import { clearEdgeMaps, computeEdgeMap, primeEdgeMap } from './edgeSnap';
import { synthImage } from './testImages';
import { PREVIEW_DEBOUNCE_MS } from './pointShapeTools';
import { setTracePrefs, TRACE_SETTING } from './tracePrefs';
import type { TracePreview } from './traceModel';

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
  const key = (k: string, extra: KeyboardEventInit = {}) => new KeyboardEvent('keydown', { key: k, ...extra });
  const previews = () => engine.mock.calls.filter((x) => x === 'previewPattern').length;
  const trace = (): TracePreview => {
    const p = store.getState().toolPreview;
    if (p?.kind !== 'trace') throw new Error(`trace preview expected, got ${p?.kind}`);
    return p;
  };
  return { engine, store, c, ctx, at, key, previews, trace };
}
const tick = (ms = 20) => new Promise((r) => setTimeout(r, ms));
type Tool = ReturnType<typeof createTool>;
const click = (tool: Tool, p: CanvasPointer) => {
  tool.down!(p);
  tool.up!({ ...p, buttons: 0 });
};
const hover = (tool: Tool, p: CanvasPointer) => tool.move!({ ...p, buttons: 0 });
const strip = (n: PathNode) => JSON.parse(JSON.stringify(n)) as PathNode;

afterEach(() => clearEdgeMaps());

describe('pointsToPath', () => {
  it('corners stay sharp; curve points get smooth, collinear handles from their neighbours', () => {
    const corners = pointsToPath(
      [
        { p: { x: 0, y: 0 }, curve: false },
        { p: { x: 10, y: 0 }, curve: false },
      ],
      false,
    );
    expect(corners.subpaths[0].nodes.map((n) => [n.kind, n.h_in, n.h_out])).toEqual([
      ['corner', undefined, undefined],
      ['corner', undefined, undefined],
    ]);
    const mixed = pointsToPath(
      [
        { p: { x: 0, y: 0 }, curve: false },
        { p: { x: 10, y: 10 }, curve: true },
        { p: { x: 20, y: 0 }, curve: false },
      ],
      false,
    ).subpaths[0].nodes;
    const n = mixed[1];
    expect(n.kind).toBe('smooth');
    expect(n.h_in!.y).toBeCloseTo(10);
    expect(n.h_out!.y).toBeCloseTo(10);
    expect(n.h_in!.x).toBeCloseTo(10 - Math.hypot(10, 10) / 3);
    expect(n.h_out!.x).toBeCloseTo(10 + Math.hypot(10, 10) / 3);
    expect(mixed[0].kind).toBe('corner');
  });

  it('stitchForNew follows the pickers (advanced fills fall back without the feature)', () => {
    const prefs = { newFill: 'contour' as const, newLine: 'triple' as const, newLineWidth: 4 };
    expect(stitchForNew(true, prefs, true).type).toBe('contour');
    expect(stitchForNew(true, prefs, false).type).toBe('fill');
    expect(stitchForNew(false, prefs, true)).toMatchObject({ type: 'run', repeats: 3 });
    expect(stitchForNew(false, { ...prefs, newLine: 'satin' }, true)).toMatchObject({ type: 'satin', width: 4 });
    expect(stitchForNew(true, { ...prefs, newFill: 'satin' }, true)).toMatchObject({ type: 'satin', centre_line: false });
  });
});

describe('closed shape tool', () => {
  it('left click = corner, right click = curve; clean tracing line; closes on the first point; one undo step; then H draws a hole', async () => {
    const { engine, store, c, ctx, at, key, previews, trace } = await setup();
    c.setTool('closedShape');
    const tool = createTool('closedShape', ctx);
    expect(tool.hint()).toBe('hints.closedShape');
    click(tool, at(0, 0));
    click(tool, at(30, 0));
    click(tool, at(30, 30, { button: 2 })); // curve
    hover(tool, at(5, 30));
    await tick();
    const p = trace();
    expect(p.points.map((x) => x.curve)).toEqual([false, false, true]);
    expect(p.pending).not.toBeNull();
    expect(p.closingHint).toBe(true);
    expect(p.readout?.length).toBeCloseTo(25);
    expect(p.readout?.angle).toBeCloseTo(180);
    // default "after closing": no stitches while placing points
    expect(previews()).toBe(0);
    expect(store.getState().previewPattern).toBeNull();
    click(tool, at(0, 30, { alt: true })); // Alt+click = curve too
    click(tool, at(0.2, 0.2)); // the first point closes
    await c.settled();
    const o = store.getState().design!.objects[0];
    expect(o.shape.type === 'path' && o.shape.path.subpaths[0].closed).toBe(true);
    expect(o.shape.type === 'path' && o.shape.path.subpaths[0].nodes.map((n) => n.kind)).toEqual(['corner', 'corner', 'smooth', 'smooth']);
    expect(o.stitch.type).toBe('fill');
    expect(displayLabel(c.t, store.getState().doc.undoLabel)).toBe('Add Shape 1');
    expect(engine.mock.calls.filter((x) => x === 'apply').length).toBeGreaterThan(0);
    expect(store.getState().tool).toBe('closedShape');
    expect(tool.hint()).toBe('hints.closedShapeDone');
    expect(tool.key!(key('h'))).toBe(true);
    expect(store.getState().tool).toBe('hole');
    expect(store.getState().selection).toEqual([o.id]);
    c.dispose();
  });

  it('Backspace removes the last point, Shift constrains, the chip makes plain clicks curves, Enter closes', async () => {
    const { store, c, ctx, at, key } = await setup();
    const tool = createTool('closedShape', ctx);
    tool.down!(at(0, 0));
    tool.down!(at(20, 1.5, { shift: true })); // → horizontal
    tool.down!(at(20, 20));
    tool.key!(key('Backspace'));
    store.setState({ nextPointKind: 'curve' });
    tool.down!(at(20, 25));
    tool.down!(at(5, 25));
    tool.key!(key('Enter'));
    await c.settled();
    const nodes = store.getState().design!.objects[0].shape;
    if (nodes.type !== 'path') throw new Error();
    const ns = nodes.path.subpaths[0].nodes;
    expect(ns).toHaveLength(4);
    expect(ns[1].p.y).toBeCloseTo(0);
    expect(ns.map((n) => n.kind)).toEqual(['corner', 'corner', 'smooth', 'smooth']);
    c.dispose();
  });

  it('uses the "New fills" choice', async () => {
    const { engine, store, c, ctx, at } = await setup();
    c.setNewStitch({ newFill: 'satin' });
    expect(engine.mock.settings.get(SETTINGS.newFill)).toBe('satin');
    const tool = createTool('closedShape', ctx);
    for (const [x, y] of [
      [0, 0],
      [20, 0],
      [20, 20],
    ])
      click(tool, at(x, y));
    tool.key!(new KeyboardEvent('keydown', { key: 'Enter' }));
    await c.settled();
    expect(store.getState().design!.objects[0].stitch).toMatchObject({ type: 'satin', centre_line: false });
    c.dispose();
  });

  it('close magnet: the close preview is exactly the shape a click makes; "after closing" previews its stitches once', async () => {
    const { store, c, ctx, at, previews, trace } = await setup();
    const tool = createTool('closedShape', ctx);
    click(tool, at(0, 0, { button: 2 }));
    click(tool, at(30, 0));
    click(tool, at(30, 30, { button: 2 }));
    click(tool, at(0, 30, { button: 2 }));
    hover(tool, at(10, 10));
    expect(trace().snap).toBeNull();
    expect(previews()).toBe(0);
    // 2 mm = 8 px from the first point: inside the magnet
    hover(tool, at(1.4, 1.4));
    const p = trace();
    expect(p.snap).toBe('close');
    expect(p.closed).toBe(true);
    expect(p.cursor).toEqual({ x: 0, y: 0 });
    expect(p.readout?.close).toBe(true);
    hover(tool, at(1.2, 1.5)); // still inside: no second engine call
    await tick();
    expect(previews()).toBe(1);
    expect(store.getState().previewPattern).not.toBeNull();
    const shown = trace().path.subpaths[0].nodes.map(strip);
    click(tool, at(1.2, 1.5));
    await c.settled();
    const o = store.getState().design!.objects[0];
    if (o.shape.type !== 'path') throw new Error();
    expect(o.shape.path.subpaths[0].closed).toBe(true);
    expect(o.shape.path.subpaths[0].nodes.map(strip)).toEqual(shown);
    c.dispose();
  });

  it('leaving the magnet removes the close preview; "Off" never previews', async () => {
    const { store, c, ctx, at, previews } = await setup();
    const tool = createTool('closedShape', ctx);
    for (const [x, y] of [
      [0, 0],
      [30, 0],
      [30, 30],
    ])
      click(tool, at(x, y));
    hover(tool, at(1, 1));
    await tick();
    expect(store.getState().previewPattern).not.toBeNull();
    hover(tool, at(15, 15));
    expect(store.getState().previewPattern).toBeNull();
    setTracePrefs(c, { stitchPreview: 'off' });
    const before = previews();
    hover(tool, at(1, 1));
    click(tool, at(10, 20));
    hover(tool, at(1, 1));
    await tick();
    expect(previews()).toBe(before);
    c.dispose();
  });
});

describe('tracing: rubber band, frozen tangents, handles, editing', () => {
  it('the rubber band is exactly the geometry a click commits (incl. the live tangent of the previous curve point)', async () => {
    const { c, ctx, at, trace } = await setup();
    const tool = createTool('openShape', ctx);
    click(tool, at(0, 0));
    click(tool, at(20, 10, { button: 2 })); // curve point: its tangent is live
    for (const [x, y, alt] of [
      [40, -5, false],
      [55, 15, true], // Alt: the pending point is a curve point
      [70, 0, false],
    ] as const) {
      hover(tool, at(x, y, { alt }));
      const before = trace();
      const expected = [...before.path.subpaths[0].nodes, before.pending!.subpaths[0].nodes[1]].map(strip);
      click(tool, at(x, y, { alt }));
      const after = trace();
      expect(after.pending).toBeNull(); // the pointer is on the new point
      expect(after.path.subpaths[0].nodes.map(strip)).toEqual(expected);
    }
    // Earlier segments stay put while the pointer moves on.
    const fixed = trace().path.subpaths[0].nodes.slice(0, -1).map(strip);
    hover(tool, at(90, 40));
    expect(trace().path.subpaths[0].nodes.slice(0, -1).map(strip)).toEqual(fixed);
    c.dispose();
  });

  it('press-and-drag pulls an explicit handle (Shift = 15°), kept as a symmetric node', async () => {
    const { store, c, ctx, at, trace } = await setup();
    const tool = createTool('openShape', ctx);
    click(tool, at(0, 0));
    tool.down!(at(20, 0));
    tool.move!(at(25, 0.6, { shift: true })); // ~7° → snapped to 0°
    let p = trace();
    expect(p.handles).toHaveLength(2);
    expect(p.handles[0][1].y).toBeCloseTo(0);
    expect(p.readout?.angle).toBeCloseTo(0);
    tool.move!(at(25, 3)); // free
    tool.up!(at(25, 3, { buttons: 0 }));
    p = trace();
    expect(p.points[1]).toMatchObject({ curve: true, explicit: true });
    click(tool, at(40, 10));
    tool.key!(new KeyboardEvent('keydown', { key: 'Enter' }));
    await c.settled();
    const o = store.getState().design!.objects[0];
    if (o.shape.type !== 'path') throw new Error();
    expect(o.shape.path.subpaths[0].nodes[1]).toEqual({ p: { x: 20, y: 0 }, kind: 'symmetric', h_in: { x: 15, y: -3 }, h_out: { x: 25, y: 3 } });
    c.dispose();
  });

  it('drag a placed point to move it; Ctrl+Z / Ctrl+Y undo and redo point edits; zoom keeps the shape', async () => {
    const { store, c, ctx, at, key, trace } = await setup();
    const tool = createTool('openShape', ctx);
    tool.activate?.();
    click(tool, at(0, 0));
    click(tool, at(20, 0));
    click(tool, at(40, 0));
    // drag the middle point
    tool.down!(at(20, 0));
    tool.move!(at(20, 5));
    tool.move!(at(22, 8));
    expect(trace().active).toBe(1);
    tool.up!(at(22, 8, { buttons: 0 }));
    expect(trace().points.map((x) => x.p)).toEqual([
      { x: 0, y: 0 },
      { x: 22, y: 8 },
      { x: 40, y: 0 },
    ]);
    expect(tool.key!(key('z', { ctrlKey: true }))).toBe(true); // undo the move
    expect(trace().points[1].p).toEqual({ x: 20, y: 0 });
    expect(tool.key!(key('z', { ctrlKey: true }))).toBe(true); // undo the last point
    expect(trace().points).toHaveLength(2);
    expect(tool.key!(key('y', { ctrlKey: true }))).toBe(true); // redo
    expect(trace().points).toHaveLength(3);
    // zoom around: the points stay, the rubber band follows the pointer's new world position
    hover(tool, at(50, 10));
    const screen = ctx.toScreen({ x: 50, y: 10 });
    c.setView({ centerX: 10, centerY: 0, zoom: 8 });
    const p = trace();
    expect(p.points).toHaveLength(3);
    const expected = { x: (screen.x - 400) / 8 + 10, y: (screen.y - 300) / 8 };
    expect(p.cursor!.x).toBeCloseTo(expected.x);
    expect(p.cursor!.y).toBeCloseTo(expected.y);
    // Escape cancels the shape; with nothing drawn, Ctrl+Z is the document's again
    expect(tool.key!(key('Escape'))).toBe(true);
    expect(store.getState().toolPreview).toBeNull();
    expect(tool.key!(key('z', { ctrlKey: true }))).toBe(false);
    tool.dispose?.();
    c.dispose();
  });
});

describe('tracing: snap to image edges', () => {
  async function withImage() {
    const env = await setup();
    // 200×100 px image over 100×50 mm: black left half, white right half → edge at x = 30 mm (away from the hoop centre line).
    const asset = await env.engine.putAsset!(new Uint8Array([1, 2, 3]), 'edge.png');
    primeEdgeMap(asset, await computeEdgeMap(synthImage(200, 100, (x) => x < 100), true));
    await env.c.setBackdrop({ asset, center: { x: 30, y: 0 }, width: 100, height: 50, rotation_deg: 0, opacity: 0.5, visible: true, locked: true }, 'Add');
    await env.c.settled();
    return env;
  }

  it('snaps the pending point to the edge within 10 px; Alt places freely; the click lands on the snap', async () => {
    const { store, c, ctx, at, trace } = await withImage();
    const tool = createTool('closedShape', ctx);
    hover(tool, at(31.5, 5)); // 6 px from the edge: the snap target shows before the first click
    let p = trace();
    expect(p.snap).toBe('edge');
    expect(p.cursor!.x).toBeCloseTo(30, 1);
    click(tool, at(31.5, 5));
    expect(trace().points[0].p.x).toBeCloseTo(30, 1);
    hover(tool, at(34, 12)); // 16 px away: no snap
    expect(trace().snap).toBeNull();
    hover(tool, at(28.5, 12, { alt: true }));
    p = trace();
    expect(p.snap).toBeNull();
    expect(p.cursor).toEqual({ x: 28.5, y: 12 });
    hover(tool, at(28.5, 12));
    expect(trace().snap).toBe('edge');
    expect(trace().raw).toEqual({ x: 28.5, y: 12 });
    // the option turns it off
    setTracePrefs(c, { snapEdges: false });
    hover(tool, at(28.5, 12));
    expect(trace().snap).toBeNull();
    expect(store.getState().tracePrefs.snapEdges).toBe(false);
    c.dispose();
  });

  it('a hidden tracing image does not snap', async () => {
    const { c, ctx, at, trace } = await withImage();
    await c.patchBackdrop({ visible: false }, 'Hide');
    await c.settled();
    const tool = createTool('openShape', ctx);
    click(tool, at(40, 0));
    hover(tool, at(31.5, 5));
    expect(trace().snap).toBeNull();
    c.dispose();
  });
});

describe('tracing: stitch preview option', () => {
  it('"Always" previews debounced; Off / After closing make no engine calls while placing points', async () => {
    const { engine, c, ctx, at, previews } = await setup();
    for (const mode of ['off', 'closing'] as const) {
      setTracePrefs(c, { stitchPreview: mode });
      const tool = createTool('openShape', ctx);
      const before = previews();
      click(tool, at(0, 0));
      for (let i = 1; i < 20; i++) hover(tool, at(i * 2, i));
      click(tool, at(40, 20));
      click(tool, at(60, 0, { button: 2 }));
      hover(tool, at(70, 5));
      await tick(PREVIEW_DEBOUNCE_MS + 30);
      expect(previews()).toBe(before);
      tool.cancel();
    }
    setTracePrefs(c, { stitchPreview: 'always' });
    const tool = createTool('openShape', ctx);
    const before = previews();
    click(tool, at(0, 0));
    for (let i = 1; i < 20; i++) hover(tool, at(i * 2, i));
    expect(previews()).toBe(before); // nothing per pointer move
    await tick(PREVIEW_DEBOUNCE_MS + 30);
    expect(previews()).toBe(before + 1);
    await c.settled();
    expect(c.store.getState().previewPattern).not.toBeNull();
    // saved for next time
    await tick(300);
    expect(engine.mock.settings.get(TRACE_SETTING)).toMatchObject({ stitchPreview: 'always' });
    tool.cancel();
    expect(c.store.getState().previewPattern).toBeNull();
    c.dispose();
  });
});

describe('open shape tool', () => {
  it('uses "New lines", finishes with Enter or double-click, keeps curve kinds', async () => {
    const { store, c, ctx, at } = await setup();
    c.setNewStitch({ newLine: 'satin', newLineWidth: 4 });
    c.setTool('openShape');
    const tool = createTool('openShape', ctx);
    expect(tool.hint()).toBe('hints.openShape');
    click(tool, at(0, 0));
    click(tool, at(20, 10, { button: 2 }));
    click(tool, at(40, 0));
    click(tool, at(40, 0)); // second press of a double click: ignored
    tool.doubleClick!(at(40, 0));
    await c.settled();
    const o = store.getState().design!.objects[0];
    expect(o.stitch).toMatchObject({ type: 'satin', width: 4 });
    expect(o.shape.type === 'path' && o.shape.path.subpaths[0]).toMatchObject({ closed: false });
    expect(o.shape.type === 'path' && o.shape.path.subpaths[0].nodes.map((n) => n.kind)).toEqual(['corner', 'smooth', 'corner']);
    expect(store.getState().tool).toBe('select');
    c.dispose();
  });

  it('keyboard: arrows move the point cursor, Enter drops a point, Enter again finishes', async () => {
    const { store, c, ctx, key } = await setup();
    const tool = createTool('openShape', ctx);
    tool.key!(key('Enter')); // first point at the view centre
    tool.key!(key('ArrowRight', { shiftKey: true })); // +10 mm
    tool.key!(key('ArrowRight', { shiftKey: true }));
    tool.key!(key('Enter', { altKey: true })); // a curve point
    tool.key!(key('ArrowDown', { shiftKey: true }));
    tool.key!(key('Enter'));
    tool.key!(key('Enter')); // nothing moved: finish
    await c.settled();
    const o = store.getState().design!.objects[0];
    if (o.shape.type !== 'path') throw new Error();
    const ns = o.shape.path.subpaths[0].nodes;
    expect(ns.map((n) => n.p)).toEqual([
      { x: 0, y: 0 },
      { x: 20, y: 0 },
      { x: 20, y: 10 },
    ]);
    expect(ns[1].kind).toBe('smooth');
    expect(o.stitch.type).toBe('run');
    c.dispose();
  });
});

describe('line and satin line: right click = curve point', () => {
  const sub = (o: KObject) => {
    if (o.shape.type !== 'path') throw new Error('path expected');
    return o.shape.path.subpaths[0];
  };

  it('left clicks give the same corner nodes as before; a right click makes a curve point and the line bends; Alt = a free corner', async () => {
    const { store, c, ctx, at, key } = await setup();
    c.setTool('line');
    const tool = createTool('line', ctx);
    expect(tool.hint()).toBe('hints.line');
    click(tool, at(0, 0));
    click(tool, at(20, 0));
    click(tool, at(20, 20));
    tool.key!(key('Enter'));
    await c.settled();
    let o = store.getState().design!.objects[0];
    const corners = polylinePath(
      [
        { x: 0, y: 0 },
        { x: 20, y: 0 },
        { x: 20, y: 20 },
      ],
      false,
    ).subpaths[0];
    expect(sub(o)).toEqual(corners);
    expect(o.stitch.type).toBe('run');
    expect(o.name).toBe('Line 1');
    expect(store.getState().tool).toBe('select');

    const t2 = createTool('line', ctx);
    click(t2, at(0, 30));
    click(t2, at(20, 40, { button: 2, buttons: 2 })); // curve point
    click(t2, at(40, 30, { alt: true })); // Alt only places freely: still a corner
    t2.key!(key('Enter'));
    await c.settled();
    o = store.getState().design!.objects[1];
    const sp = sub(o);
    expect(sp.nodes.map((n) => n.kind)).toEqual(['corner', 'smooth', 'corner']);
    const mid = sp.nodes[1];
    // tangent along previous → next point (horizontal); handles ⅓ of the neighbouring segments (default smoothness)
    expect(mid.h_in!.y).toBeCloseTo(40);
    expect(mid.h_out!.y).toBeCloseTo(40);
    expect(mid.h_out!.x - 20).toBeCloseTo(Math.hypot(20, 10) / 3);
    expect(20 - mid.h_in!.x).toBeCloseTo(Math.hypot(20, 10) / 3);
    // the line bends: halfway along the first segment it leaves the straight chord
    expect(distToSegment(cubicAt(segmentCubic(sp.nodes[0], mid), 0.5), { x: 0, y: 30 }, { x: 20, y: 40 })).toBeGreaterThan(0.5);
    c.dispose();
  });

  it('line: the chip makes plain clicks curves; a click on the first point closes it into a shape ("New fills")', async () => {
    const { store, c, ctx, at, trace } = await setup();
    const tool = createTool('line', ctx);
    click(tool, at(0, 0));
    store.setState({ nextPointKind: 'curve' });
    click(tool, at(30, 0));
    store.setState({ nextPointKind: 'corner' });
    click(tool, at(15, 20, { button: 2, buttons: 2 }));
    expect(trace().points.map((p) => p.curve)).toEqual([false, true, true]);
    hover(tool, at(1, 1));
    expect(trace().snap).toBe('close');
    click(tool, at(1, 1));
    await c.settled();
    const o = store.getState().design!.objects[0];
    expect(sub(o).closed).toBe(true);
    expect(sub(o).nodes.map((n) => n.kind)).toEqual(['corner', 'smooth', 'smooth']);
    expect(o.stitch.type).toBe('fill');
    expect(o.name).toBe('Shape 1');
    c.dispose();
  });

  it('satin line: curve points survive closing on the first point (a centre_line border loop); Backspace removes the last point', async () => {
    const { store, c, ctx, at, key, trace } = await setup();
    c.setTool('satin');
    const tool = createTool('satin', ctx);
    expect(tool.hint()).toBe('hints.satin');
    click(tool, at(0, 0));
    click(tool, at(30, 0, { button: 2, buttons: 2 }));
    click(tool, at(30, 30));
    click(tool, at(50, 50));
    expect(tool.key!(key('Backspace'))).toBe(true);
    expect(trace().points).toHaveLength(3);
    click(tool, at(0, 30, { button: 2, buttons: 2 }));
    click(tool, at(0.5, 0.5)); // the first point closes
    await c.settled();
    const o = store.getState().design!.objects[0];
    expect(o.stitch).toMatchObject({ type: 'satin', centre_line: true, width: 3 });
    expect(o.name).toBe('Satin line 1');
    expect(sub(o).closed).toBe(true);
    expect(sub(o).nodes.map((n) => n.kind)).toEqual(['corner', 'smooth', 'corner', 'smooth']);
    expect(store.getState().tool).toBe('select');
    // open: a satin line along its centre (Enter)
    const t2 = createTool('satin', ctx);
    click(t2, at(60, 0));
    click(t2, at(80, 10, { button: 2, buttons: 2 }));
    click(t2, at(100, 0));
    t2.key!(key('Enter'));
    await c.settled();
    const open = store.getState().design!.objects[1];
    expect(open.stitch).toMatchObject({ type: 'satin', centre_line: false });
    expect(sub(open).nodes.map((n) => n.kind)).toEqual(['corner', 'smooth', 'corner']);
    c.dispose();
  });

  it('line continues the selected open line (IN-13): a corner where it joins (as before), right clicks add curve points', async () => {
    const { store, c, ctx, at, key } = await setup();
    const base = makePathObject(
      {
        subpaths: [
          {
            closed: false,
            nodes: [
              { p: { x: 0, y: 0 }, kind: 'corner' },
              { p: { x: 20, y: 0 }, kind: 'smooth', h_in: { x: 15, y: -5 } },
            ],
          },
        ],
      },
      0,
      'Base',
    );
    await c.addObjects([base], 'Add');
    await c.settled();
    c.select([base.id]);
    c.setTool('line');
    const tool = createTool('line', ctx);
    click(tool, at(20, 0)); // its end
    click(tool, at(40, 10, { button: 2, buttons: 2 }));
    click(tool, at(60, 0));
    tool.key!(key('Enter'));
    await c.settled();
    expect(store.getState().design!.objects).toHaveLength(1);
    expect(displayLabel(c.t, store.getState().doc.undoLabel)).toBe('Continue line');
    const ns = sub(store.getState().design!.objects[0]).nodes;
    expect(ns.map((n) => n.p)).toEqual([
      { x: 0, y: 0 },
      { x: 20, y: 0 },
      { x: 40, y: 10 },
      { x: 60, y: 0 },
    ]);
    expect(ns[1]).toEqual({ p: { x: 20, y: 0 }, kind: 'corner', h_in: { x: 15, y: -5 } });
    expect(ns.map((n) => n.kind)).toEqual(['corner', 'corner', 'smooth', 'corner']);
    expect(store.getState().tool).toBe('select');
    c.dispose();
  });

  it('right click goes to the line tools, the pen and the column, not to the canvas menu', () => {
    for (const t of ['closedShape', 'openShape', 'line', 'satin', 'pen', 'column'] as const) expect(Controller.RIGHT_CLICK_TOOLS.has(t)).toBe(true);
    expect(Controller.RIGHT_CLICK_TOOLS.has('freehand')).toBe(false);
  });
});

describe('existing shape tools use the pickers', () => {
  it('rectangle → "New fills"; line → "New lines"; web falls back from advanced fills', async () => {
    const { store, c, ctx, at } = await setup();
    c.setNewStitch({ newFill: 'contour', newLine: 'triple' });
    const rect = createTool('rect', ctx);
    rect.down!(at(0, 0));
    rect.up!(at(0, 0));
    await c.settled();
    expect(store.getState().design!.objects[0].stitch.type).toBe('contour');
    const line = createTool('line', ctx);
    line.down!(at(40, 0));
    line.down!(at(60, 0));
    line.key!(new KeyboardEvent('keydown', { key: 'Enter' }));
    await c.settled();
    expect(store.getState().design!.objects[1].stitch).toMatchObject({ type: 'run', repeats: 3 });
    c.dispose();
    const web = await setup({ platform: 'web' });
    web.c.setNewStitch({ newFill: 'contour' });
    expect(web.c.newStitch(true).type).toBe('fill');
    web.c.dispose();
  });
});
