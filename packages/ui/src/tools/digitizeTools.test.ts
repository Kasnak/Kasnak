// Tool parity wave T1: satin column, holes, manual stitches, appliqué, skew.

import { describe, expect, it } from 'vitest';
import type { PathNode } from '@kasnak/engine-api';
import { createI18n } from '../i18n';
import { createMockEngine } from '../testing/mockEngine';
import { rectanglePath } from '../lib/shapes';
import { makePathObject } from '../lib/objects';
import { applyAffine, composeLinear, decomposeAffine, skewing, translation } from '../lib/geometry';
import { worldToScreen } from '../lib/view';
import { Controller, SETTINGS } from '../store/controller';
import { createAppStore } from '../store/store';
import { displayLabel } from '../app/labels';
import { createTool, type CanvasPointer, type ToolContext } from '.';
import { columnFromClicks, manualSegments } from './digitizeTools';
import { handlePoints } from './handles';

async function toolSetup() {
  const engine = createMockEngine({ settings: { [SETTINGS.firstRun]: true } });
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
  const key = (k: string) => new KeyboardEvent('keydown', { key: k });
  const tick = () => new Promise((r) => setTimeout(r, 10));
  return { engine, store, c, ctx, at, key, tick };
}

const square = (x = 0, size = 20) => makePathObject(rectanglePath({ x, y: 0 }, { x: x + size, y: size }), 0, `Square ${x}`);
const node = (x: number, y: number): PathNode => ({ p: { x, y }, kind: 'corner' });

describe('columnFromClicks', () => {
  it('needs two left/right pairs and turns each pair into a rung', () => {
    expect(columnFromClicks([node(0, 0), node(0, 10), node(20, 0)])).toBeNull();
    const shape = columnFromClicks([node(0, 0), node(0, 10), node(20, 0), node(20, 10), node(40, 0)])!;
    expect(shape.type).toBe('column');
    expect(shape.rail_a.subpaths[0].nodes.map((n) => n.p)).toEqual([
      { x: 0, y: 0 },
      { x: 20, y: 0 },
    ]);
    expect(shape.rail_b.subpaths[0].nodes.map((n) => n.p)).toEqual([
      { x: 0, y: 10 },
      { x: 20, y: 10 },
    ]);
    // the unpaired 5th click is not part of the column
    expect(shape.rungs).toEqual([
      [
        { x: 0, y: 0 },
        { x: 0, y: 10 },
      ],
      [
        { x: 20, y: 0 },
        { x: 20, y: 10 },
      ],
    ]);
  });
});

describe('manualSegments', () => {
  it('flags stitches longer than the machine allows and shorter than the minimum', () => {
    const segs = manualSegments(
      [
        { x: 0, y: 0 },
        { x: 3, y: 0 },
        { x: 3.1, y: 0 },
      ],
      { x: 13.1, y: 0 },
      0.3,
      7,
    );
    expect(segs.map((s) => s.status)).toEqual(['ok', 'short', 'long']);
    expect(segs.map((s) => s.pending)).toEqual([false, false, true]);
    expect(segs[2].length).toBeCloseTo(10);
  });
});

describe('skew geometry', () => {
  it('skews around an origin and decomposes/composes losslessly', () => {
    const m = skewing(45, 0, { x: 0, y: 10 });
    expect(applyAffine(m, { x: 0, y: 10 })).toEqual({ x: 0, y: 10 }); // origin stays
    const p = applyAffine(m, { x: 0, y: 20 });
    expect(p.x).toBeCloseTo(10);
    expect(p.y).toBeCloseTo(20);
    const lin = composeLinear(30, 20, 2, 0.5);
    const d = decomposeAffine(lin);
    expect(d.rotation).toBeCloseTo(30);
    expect(d.skew).toBeCloseTo(20);
    expect(d.sx).toBeCloseTo(2);
    expect(d.sy).toBeCloseTo(0.5);
  });
});

describe('satin column tool', () => {
  it('alternates rails, previews rungs and stitches, removes with Backspace, finishes with Enter', async () => {
    const { store, c, ctx, at, key, tick } = await toolSetup();
    c.setTool('column');
    const tool = createTool('column', ctx);
    expect(tool.hint()).toBe('hints.columnA');
    const click = (x: number, y: number) => {
      tool.down!(at(x, y));
      tool.up!(at(x, y));
    };
    click(0, 0);
    expect(tool.hint()).toBe('hints.columnB');
    click(0, 10);
    click(30, 0);
    click(30, 10);
    let p = store.getState().toolPreview;
    expect(p?.kind === 'path' && p.rungs).toHaveLength(2);
    expect(p?.kind === 'path' && p.nodeRails).toEqual([0, 1, 0, 1]);
    // live stitches of the column (preview, not committed)
    await tick();
    expect(store.getState().previewPattern).not.toBeNull();
    expect(store.getState().design!.objects).toHaveLength(0);
    // Backspace removes the last point; a drag makes a curve node
    expect(tool.key!(key('Backspace'))).toBe(true);
    expect(tool.hint()).toBe('hints.columnB');
    tool.down!(at(30, 12));
    tool.move!(at(40, 12));
    tool.up!(at(40, 12));
    p = store.getState().toolPreview;
    expect(p?.kind === 'path' && p.handles?.length).toBe(2);
    expect(tool.key!(key('Enter'))).toBe(true);
    await c.settled();
    const o = store.getState().design!.objects[0];
    expect(o.name).toBe('Satin column 1');
    expect(o.stitch.type).toBe('satin');
    if (o.shape.type !== 'column') throw new Error('column expected');
    expect(o.shape.rungs).toHaveLength(2);
    expect(o.shape.rail_b.subpaths[0].nodes[1]).toMatchObject({ kind: 'symmetric', p: { x: 30, y: 12 } });
    expect(displayLabel(c.t, store.getState().doc.undoLabel)).toBe('Add Satin column 1');
    expect(store.getState().tool).toBe('select');
    expect(store.getState().toolPreview).toBeNull();
    c.dispose();
  });

  it('a double click finishes without adding a stray point; too few points add nothing', async () => {
    const { store, c, ctx, at } = await toolSetup();
    const tool = createTool('column', ctx);
    for (const [x, y] of [
      [0, 0],
      [0, 8],
      [20, 0],
      [20, 8],
      [20, 8], // second press of the double click
    ]) {
      tool.down!(at(x, y));
      tool.up!(at(x, y));
    }
    tool.doubleClick!(at(20, 8));
    await c.settled();
    const o = store.getState().design!.objects[0];
    expect(o.shape.type === 'column' && o.shape.rail_a.subpaths[0].nodes).toHaveLength(2);
    expect(o.shape.type === 'column' && o.shape.rail_b.subpaths[0].nodes).toHaveLength(2);
    const t2 = createTool('column', ctx);
    t2.down!(at(50, 0));
    t2.down!(at(50, 8));
    t2.key!(new KeyboardEvent('keydown', { key: 'Enter' }));
    await c.settled();
    expect(store.getState().design!.objects).toHaveLength(1);
    c.dispose();
  });
});

describe('satin column: right click = curve point', () => {
  it('puts a curve point on the current rail; its arc follows that rail; left clicks stay corners', async () => {
    const { store, c, ctx, at, key } = await toolSetup();
    const tool = createTool('column', ctx);
    const click = (x: number, y: number, button = 0) => {
      tool.down!(at(x, y, { button, buttons: button === 2 ? 2 : 1 }));
      tool.up!(at(x, y, { button, buttons: 0 }));
    };
    click(0, 0);
    click(0, 10);
    click(20, -5, 2); // rail A: a curve point
    expect(tool.hint()).toBe('hints.columnB');
    click(20, 8);
    click(40, 0);
    click(40, 10);
    tool.key!(key('Enter'));
    await c.settled();
    const o = store.getState().design!.objects[0];
    if (o.shape.type !== 'column') throw new Error('column expected');
    const a = o.shape.rail_a.subpaths[0].nodes;
    expect(a.map((n) => n.kind)).toEqual(['corner', 'smooth', 'corner']);
    // tangent along its own rail's neighbours (0,0) → (40,0), not towards the other rail
    expect(a[1].h_in!.y).toBeCloseTo(-5);
    expect(a[1].h_out!.y).toBeCloseTo(-5);
    expect(a[1].h_out!.x).toBeCloseTo(20 + (Math.hypot(20, 5) * 2) / 3 / (1 + 20 / Math.hypot(20, 5))); // a true arc
    expect(o.shape.rail_b.subpaths[0].nodes).toEqual([node(0, 10), node(20, 8), node(40, 10)]);
    expect(o.shape.rungs).toHaveLength(3);
    c.dispose();
  });
});

describe('hole tool', () => {
  const triangle = (tool: ReturnType<typeof createTool>, at: (x: number, y: number) => CanvasPointer, x0: number, y0: number) => {
    tool.down!(at(x0, y0));
    tool.up!(at(x0, y0));
    tool.down!(at(x0 + 10, y0));
    tool.up!(at(x0 + 10, y0));
    tool.down!(at(x0 + 5, y0 + 8));
    tool.up!(at(x0 + 5, y0 + 8));
    tool.down!(at(x0, y0)); // the first point closes
  };

  it('adds a hole to the selected fill as one undo step (even-odd subpath)', async () => {
    const { store, c, ctx, at } = await toolSetup();
    const sq = square(0, 20);
    await c.addObjects([sq], 'Add');
    await c.settled();
    const tool = createTool('hole', ctx);
    expect(tool.hint()).toBe('hints.hole');
    triangle(tool, at, 5, 5);
    await c.settled();
    const o = store.getState().design!.objects[0];
    expect(o.shape.type === 'path' && o.shape.path.subpaths).toHaveLength(2);
    expect(o.shape.type === 'path' && o.shape.path.subpaths[1]).toMatchObject({ closed: true });
    expect(displayLabel(c.t, store.getState().doc.undoLabel)).toBe('Add hole');
    // the outline mirror shows the hole too
    expect(store.getState().outlines[o.id]).toHaveLength(2);
    c.dispose();
  });

  it('maps the hole into a transformed object and refuses holes outside it', async () => {
    const { store, c, ctx, at } = await toolSetup();
    const sq = { ...square(0, 20), transform: translation(100, 0) };
    await c.addObjects([sq], 'Add');
    await c.settled();
    const tool = createTool('hole', ctx);
    triangle(tool, at, 105, 5);
    await c.settled();
    let o = store.getState().design!.objects[0];
    expect(o.shape.type === 'path' && o.shape.path.subpaths[1].nodes[0].p).toEqual({ x: 5, y: 5 });
    const rev = store.getState().doc.revision;
    triangle(tool, at, -50, -50);
    await c.settled();
    o = store.getState().design!.objects[0];
    expect(store.getState().doc.revision).toBe(rev);
    expect(o.shape.type === 'path' && o.shape.path.subpaths).toHaveLength(2);
    expect(store.getState().toasts.some((t) => t.message.includes('outside'))).toBe(true);
    c.dispose();
  });

  it('without a selection the first shape is the outline, the next ones its holes', async () => {
    const { store, c, ctx, at, key } = await toolSetup();
    const tool = createTool('hole', ctx);
    expect(tool.hint()).toBe('hints.holeOutline');
    for (const [x, y] of [
      [0, 0],
      [40, 0],
      [40, 40],
      [0, 40],
    ]) {
      tool.down!(at(x, y));
      tool.up!(at(x, y));
    }
    tool.key!(key('Enter'));
    await c.settled();
    expect(store.getState().design!.objects).toHaveLength(1);
    expect(store.getState().design!.objects[0].stitch.type).toBe('fill');
    expect(tool.hint()).toBe('hints.hole');
    triangle(tool, at, 10, 10);
    await c.settled();
    const o = store.getState().design!.objects[0];
    expect(o.shape.type === 'path' && o.shape.path.subpaths).toHaveLength(2);
    c.dispose();
  });
});

describe('appliqué tool', () => {
  it('turns the closed shape drawn into an appliqué object', async () => {
    const { store, c, ctx, at } = await toolSetup();
    c.setTool('applique');
    const tool = createTool('applique', ctx);
    expect(tool.hint()).toBe('hints.applique');
    for (const [x, y] of [
      [0, 0],
      [30, 0],
      [30, 30],
    ]) {
      tool.down!(at(x, y));
      tool.up!(at(x, y));
    }
    tool.move!(at(0, 30));
    expect(store.getState().toolPreview?.kind).toBe('path');
    // Backspace drops the last node, Enter closes
    tool.key!(new KeyboardEvent('keydown', { key: 'Backspace' }));
    tool.down!(at(30, 30));
    tool.up!(at(30, 30));
    tool.down!(at(0, 30));
    tool.up!(at(0, 30));
    tool.key!(new KeyboardEvent('keydown', { key: 'Enter' }));
    await c.settled();
    const o = store.getState().design!.objects[0];
    expect(o.stitch.type).toBe('applique');
    expect(o.name).toBe('Appliqué 1');
    expect(o.shape.type === 'path' && o.shape.path.subpaths[0].nodes).toHaveLength(4);
    expect(store.getState().tool).toBe('select');
    c.dispose();
  });
});

describe('manual stitch tool', () => {
  it('places needle points with 45° constraint and length warnings', async () => {
    const { store, c, ctx, at, key } = await toolSetup();
    const tool = createTool('manual', ctx);
    expect(tool.hint()).toBe('hints.manual');
    tool.down!(at(0, 0));
    tool.move!(at(10, 0.5));
    let p = store.getState().toolPreview;
    if (p?.kind !== 'manual') throw new Error('manual preview expected');
    expect(p.max).toBe(7);
    expect(p.min).toBe(0.3);
    expect(manualSegments(p.points, p.cursor, p.min, p.max)[0].status).toBe('long');
    tool.down!(at(4, 3.6, { shift: true })); // snaps to 45°
    p = store.getState().toolPreview;
    if (p?.kind !== 'manual') throw new Error();
    expect(p.points[1].x).toBeCloseTo(p.points[1].y);
    tool.down!(at(8, 4));
    tool.key!(key('Backspace'));
    tool.down!(at(8, 5, { alt: true })); // Alt: exactly here (no smart-guide ray from the last stitch)
    tool.key!(key('Enter'));
    await c.settled();
    const o = store.getState().design!.objects[0];
    expect(o.stitch.type).toBe('manual');
    expect(o.shape.type === 'points' && o.shape.points).toHaveLength(3);
    expect(o.shape.type === 'points' && o.shape.points[2]).toEqual({ x: 8, y: 5 });
    expect(o.name).toBe('Manual stitches 1');
    c.dispose();
  });
});

describe('skew handles', () => {
  it('dragging a side handle in skew mode slants the selection as one undo step', async () => {
    const { engine, store, c, ctx, at, tick } = await toolSetup();
    const sq = square(0, 20);
    await c.addObjects([sq], 'Add');
    await c.settled();
    store.setState({ handleMode: 'skew' });
    const s = store.getState();
    const b = s.bounds[sq.id];
    const min = ctx.toScreen(b.min);
    const max = ctx.toScreen(b.max);
    const n = handlePoints(min, max).find((h) => h.id === 's')!.p;
    const toWorld = (p: { x: number; y: number }) => ({ x: (p.x - 400) / 4, y: (p.y - 300) / 4 });
    const tool = createTool('select', ctx);
    const applies = engine.mock.calls.filter((x) => x === 'apply').length;
    tool.down!({ ...at(0, 0), screen: n, world: toWorld(n) });
    const w = toWorld(n);
    tool.move!(at(w.x + 5, w.y));
    tool.move!(at(w.x + 10, w.y));
    const live = store.getState().dragTransform!;
    expect(live[2]).toBeCloseTo(0.5);
    expect([live[0], live[1], live[3]]).toEqual([1, 0, 1]);
    tool.up!(at(w.x + 10, w.y));
    await tick();
    await c.settled();
    expect(engine.mock.calls.filter((x) => x === 'apply').length).toBe(applies + 1);
    const m = engine.mock.getDesign().objects[0].transform!;
    expect(m[2]).toBeCloseTo(0.5);
    expect(m[1]).toBeCloseTo(0);
    expect(displayLabel(c.t, store.getState().doc.undoLabel)).toBe('Skew');
    c.dispose();
  });
});
