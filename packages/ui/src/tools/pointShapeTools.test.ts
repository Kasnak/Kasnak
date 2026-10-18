// Closed / open shape tools (point-based digitizing) and the "new stitch" pickers.

import { describe, expect, it } from 'vitest';
import { createI18n } from '../i18n';
import { createMockEngine, type MockEngineOptions } from '../testing/mockEngine';
import { worldToScreen } from '../lib/view';
import { pointsToPath } from '../lib/pointPath';
import { stitchForNew } from '../lib/newStitch';
import { Controller, SETTINGS } from '../store/controller';
import { createAppStore } from '../store/store';
import { displayLabel } from '../app/labels';
import { createTool, type CanvasPointer, type ToolContext } from '.';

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
  return { engine, store, c, ctx, at, key };
}
const tick = (ms = 20) => new Promise((r) => setTimeout(r, ms));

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
    // tangent along the chord prev → next (horizontal), lengths 1/3 of each segment
    expect(n.h_in!.y).toBeCloseTo(10);
    expect(n.h_out!.y).toBeCloseTo(10);
    expect(n.h_in!.x).toBeCloseTo(10 - Math.hypot(10, 10) / 3);
    expect(n.h_out!.x).toBeCloseTo(10 + Math.hypot(10, 10) / 3);
    expect(mixed[0].kind).toBe('corner');
    // closed: the first point's neighbour wraps around
    const closed = pointsToPath(
      [
        { p: { x: 0, y: 0 }, curve: true },
        { p: { x: 10, y: 0 }, curve: false },
        { p: { x: 10, y: 10 }, curve: false },
      ],
      true,
    ).subpaths[0];
    expect(closed.closed).toBe(true);
    expect(closed.nodes[0].h_in && closed.nodes[0].h_out).toBeTruthy();
    // an open end: one-sided handle only
    const end = pointsToPath(
      [
        { p: { x: 0, y: 0 }, curve: true },
        { p: { x: 10, y: 0 }, curve: false },
      ],
      false,
    ).subpaths[0].nodes[0];
    expect(end.h_in).toBeUndefined();
    expect(end.h_out).toBeTruthy();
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
  it('left click = corner, right click = curve; closes on the first point; one undo step; then H draws a hole', async () => {
    const { engine, store, c, ctx, at, key } = await setup();
    c.setTool('closedShape');
    const tool = createTool('closedShape', ctx);
    expect(tool.hint()).toBe('hints.closedShape');
    tool.down!(at(0, 0));
    tool.down!(at(30, 0));
    tool.down!(at(30, 30, { button: 2 })); // curve
    tool.move!(at(5, 30));
    await tick();
    // live preview of the path and its stitches
    const p = store.getState().toolPreview;
    expect(p?.kind === 'path' && p.curveNodes).toEqual([false, false, true]);
    expect(engine.mock.calls).toContain('previewPattern');
    expect(store.getState().previewPattern).not.toBeNull();
    tool.down!(at(0, 30, { alt: true })); // Alt+click = curve too
    tool.down!(at(0.2, 0.2)); // the first point closes
    await c.settled();
    const o = store.getState().design!.objects[0];
    expect(o.shape.type === 'path' && o.shape.path.subpaths[0].closed).toBe(true);
    expect(o.shape.type === 'path' && o.shape.path.subpaths[0].nodes.map((n) => n.kind)).toEqual(['corner', 'corner', 'smooth', 'smooth']);
    expect(o.stitch.type).toBe('fill');
    expect(displayLabel(c.t, store.getState().doc.undoLabel)).toBe('Add Shape 1');
    expect(store.getState().tool).toBe('closedShape');
    expect(tool.hint()).toBe('hints.closedShapeDone');
    // H: draw a hole into the new shape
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
      tool.down!(at(x, y));
    tool.key!(new KeyboardEvent('keydown', { key: 'Enter' }));
    await c.settled();
    expect(store.getState().design!.objects[0].stitch).toMatchObject({ type: 'satin', centre_line: false });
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
    tool.down!(at(0, 0));
    tool.down!(at(20, 10, { button: 2 }));
    tool.down!(at(40, 0));
    tool.down!(at(40, 0)); // second press of a double click: ignored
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
