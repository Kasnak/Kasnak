// Reshape (N): points, segments, holes, satin rails + rungs, text baselines, stitch-only objects.

import { afterEach, describe, expect, it } from 'vitest';
import { defaultStitch, defaultTextSpec, newObject, type KObject, type PathNode, type StitchCmd } from '@kasnak/engine-api';
import { createI18n } from '../i18n';
import { createMockEngine } from '../testing/mockEngine';
import { cubicAt, segmentCubic } from '../lib/bezier';
import { worldToScreen } from '../lib/view';
import { rectanglePath } from '../lib/shapes';
import { makePathObject } from '../lib/objects';
import { translation } from '../lib/geometry';
import { Controller, SETTINGS } from '../store/controller';
import { createAppStore } from '../store/store';
import { displayLabel } from '../app/labels';
import { createTool, type CanvasPointer, type Tool, type ToolContext } from '.';
import { bendSegment, insertNode } from './reshapeGeometry';
import { columnFromClicks } from './digitizeTools';
import { clearEdgeMaps, computeEdgeMap, primeEdgeMap } from './edgeSnap';
import { synthImage } from './testImages';
import type { ReshapePreview } from './reshapeModel';
import { editStitchesAt } from './reshapeTool';
import { CMD_STITCH, decodeBuffer } from '../lib/stitchBuffer';

async function setup() {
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
  const applies = () => engine.mock.calls.filter((x) => x === 'apply').length;
  const previews = () => engine.mock.calls.filter((x) => x === 'previewPattern').length;
  const key = (k: string, extra: KeyboardEventInit = {}) => new KeyboardEvent('keydown', { key: k, ...extra });
  /** Add `o`, select it and start Reshape on it. */
  const reshape = async (o: KObject): Promise<Tool> => {
    await c.addObjects([o], 'Add');
    await c.settled();
    c.select([o.id]);
    c.setTool('nodes');
    const tool = createTool('nodes', ctx);
    tool.activate?.();
    return tool;
  };
  const obj = (id: string) => store.getState().design!.objects.find((o) => o.id === id)!;
  const preview = (): ReshapePreview => {
    const p = store.getState().toolPreview;
    if (p?.kind !== 'reshape') throw new Error('reshape preview expected');
    return p;
  };
  const drag = (tool: Tool, from: [number, number], to: [number, number], extra: Partial<CanvasPointer> = {}) => {
    tool.down!(at(from[0], from[1], extra));
    for (let k = 1; k <= 4; k++) tool.move!(at(from[0] + ((to[0] - from[0]) * k) / 4, from[1] + ((to[1] - from[1]) * k) / 4, extra));
    tool.up!(at(to[0], to[1], { ...extra, buttons: 0 }));
  };
  return { engine, store, c, ctx, at, key, applies, previews, reshape, obj, preview, drag };
}

const square = (size = 20) => makePathObject(rectanglePath({ x: 0, y: 0 }, { x: size, y: size }), 0, 'Square');
const nodesOf = (o: KObject, sp = 0): PathNode[] => (o.shape.type === 'path' ? o.shape.path.subpaths[sp].nodes : []);

afterEach(() => clearEdgeMaps());

describe('reshape geometry', () => {
  it('adding a point on a curved segment keeps the curve exactly', () => {
    const nodes: PathNode[] = [
      { p: { x: 0, y: 0 }, kind: 'smooth', h_out: { x: 5, y: 10 } },
      { p: { x: 20, y: 0 }, kind: 'smooth', h_in: { x: 15, y: 12 } },
    ];
    const before = segmentCubic(nodes[0], nodes[1]);
    insertNode(nodes, 0, 0.3);
    expect(nodes).toHaveLength(3);
    const left = segmentCubic(nodes[0], nodes[1]);
    const right = segmentCubic(nodes[1], nodes[2]);
    for (const t of [0.1, 0.2, 0.3]) {
      const a = cubicAt(before, t);
      const b = cubicAt(left, t / 0.3);
      expect(b.x).toBeCloseTo(a.x, 9);
      expect(b.y).toBeCloseTo(a.y, 9);
    }
    for (const t of [0.5, 0.8, 1]) {
      const a = cubicAt(before, t);
      const b = cubicAt(right, (t - 0.3) / 0.7);
      expect(b.x).toBeCloseTo(a.x, 9);
      expect(b.y).toBeCloseTo(a.y, 9);
    }
    // a curve point on a straight line: smooth node, handles on the line (shape unchanged)
    const line: PathNode[] = [
      { p: { x: 0, y: 0 }, kind: 'corner' },
      { p: { x: 30, y: 0 }, kind: 'corner' },
    ];
    insertNode(line, 0, 0.5, true);
    expect(line[1].kind).toBe('smooth');
    expect(line[1].h_in!.y).toBeCloseTo(0);
    expect(line[1].h_out!.y).toBeCloseTo(0);
  });

  it('bending a segment moves its grabbed point by exactly the drag and keeps smooth neighbours smooth', () => {
    const a: PathNode = { p: { x: 0, y: 0 }, kind: 'smooth', h_in: { x: -5, y: 0 }, h_out: { x: 5, y: 0 } };
    const b: PathNode = { p: { x: 30, y: 0 }, kind: 'corner' };
    const orig = segmentCubic(a, b);
    for (const t of [0.25, 0.5, 0.7]) {
      const aa = structuredClone(a);
      const bb = structuredClone(b);
      bendSegment(aa, bb, orig, t, { x: 1, y: 6 });
      const p = cubicAt(segmentCubic(aa, bb), t);
      const q = cubicAt(orig, t);
      expect(p.x).toBeCloseTo(q.x + 1, 6);
      expect(p.y).toBeCloseTo(q.y + 6, 6);
      // a's handles stay collinear through a.p
      const cross = (aa.h_out!.x - aa.p.x) * (aa.h_in!.y - aa.p.y) - (aa.h_out!.y - aa.p.y) * (aa.h_in!.x - aa.p.x);
      expect(cross).toBeCloseTo(0, 9);
    }
  });
});

describe('Reshape tool: paths', () => {
  it('click on the outline adds a point (one undo step, shape unchanged); Alt+click adds a curve point', async () => {
    const { store, c, at, applies, reshape, obj, preview } = await setup();
    const sq = square();
    const tool = await reshape(sq);
    expect(tool.hint()).toBe('builders.hints.nodes'); // paths: the hint also names the round-corner handles
    expect(preview().nodes).toHaveLength(4);
    tool.move!(at(10, 0.3, { buttons: 0 }));
    expect(preview().hoverPoint!.x).toBeCloseTo(10);
    expect(tool.cursor).toBe('copy');
    const n0 = applies();
    tool.down!(at(10, 0.3));
    tool.up!(at(10, 0.3, { buttons: 0 }));
    await c.settled();
    expect(applies()).toBe(n0 + 1);
    expect(displayLabel(c.t, store.getState().doc.undoLabel)).toBe('Add node');
    let ns = nodesOf(obj(sq.id));
    expect(ns).toHaveLength(5);
    expect(ns[1].kind).toBe('corner');
    expect(ns[1].p.x).toBeCloseTo(10, 4);
    expect(ns[1].p.y).toBeCloseTo(0, 6);
    expect(preview().nodes.filter((n) => n.selected)).toHaveLength(1);
    tool.down!(at(20, 10, { alt: true }));
    tool.up!(at(20, 10, { alt: true, buttons: 0 }));
    await c.settled();
    ns = nodesOf(obj(sq.id));
    expect(ns).toHaveLength(6);
    expect(ns.find((n) => n.p.x === 20 && Math.abs(n.p.y - 10) < 1e-6)?.kind).toBe('smooth');
    c.dispose();
  });

  it('dragging a segment bends it through the pointer, live preview and one "Reshape" step on release', async () => {
    const { store, c, applies, previews, reshape, obj, drag } = await setup();
    const sq = square();
    const tool = await reshape(sq);
    const n0 = applies();
    const p0 = previews();
    drag(tool, [10, 0], [10, -6]);
    await c.settled();
    expect(previews()).toBeGreaterThan(p0); // live stitches while dragging
    expect(applies()).toBe(n0 + 1);
    expect(displayLabel(c.t, store.getState().doc.undoLabel)).toBe('Reshape');
    const ns = nodesOf(obj(sq.id));
    const mid = cubicAt(segmentCubic(ns[0], ns[1]), 0.5);
    expect(mid.x).toBeCloseTo(10, 1);
    expect(mid.y).toBeCloseTo(-6, 1);
    // undo restores the square in one step
    await c.undo();
    await c.settled();
    expect(nodesOf(obj(sq.id)).every((n) => !n.h_in && !n.h_out)).toBe(true);
    c.dispose();
  });

  it('box-select and Shift+click several points and move them together; arrows nudge (one step per burst); Delete; C', async () => {
    const { store, c, at, key, applies, reshape, obj, preview, drag } = await setup();
    // exact drag targets: smart-guide rays from the old position are tested in draw/draw.test.ts
    store.setState({ snapPrefs: { ...store.getState().snapPrefs, smart: false } });
    const sq = square();
    const tool = await reshape(sq);
    // box around the two top corners
    drag(tool, [-3, -3], [25, 3]);
    expect(preview().nodes.filter((n) => n.selected)).toHaveLength(2);
    // Shift+click the bottom-right corner too
    tool.down!(at(20, 20, { shift: true }));
    tool.up!(at(20, 20, { shift: true, buttons: 0 }));
    expect(preview().nodes.filter((n) => n.selected)).toHaveLength(3);
    const n0 = applies();
    drag(tool, [0, 0], [4, -2]);
    await c.settled();
    expect(applies()).toBe(n0 + 1);
    let ns = nodesOf(obj(sq.id));
    expect(ns.map((n) => n.p)).toEqual([
      { x: 4, y: -2 },
      { x: 24, y: -2 },
      { x: 24, y: 18 },
      { x: 0, y: 20 },
    ]);
    // arrows: 0.1 mm, Shift 1 mm; a burst is one undo step
    tool.key!(key('ArrowRight'));
    tool.key!(key('ArrowRight'));
    tool.key!(key('ArrowDown', { shiftKey: true }));
    await new Promise((r) => setTimeout(r, 600));
    await c.settled();
    expect(applies()).toBe(n0 + 2);
    ns = nodesOf(obj(sq.id));
    expect(ns[0].p.x).toBeCloseTo(4.2);
    expect(ns[0].p.y).toBeCloseTo(-1);
    expect(ns[3].p).toEqual({ x: 0, y: 20 });
    // C makes the selected points curve points (tracing smoothness), Delete removes one
    tool.key!(key('c'));
    await c.settled();
    expect(nodesOf(obj(sq.id)).filter((n) => n.kind === 'smooth')).toHaveLength(3);
    tool.down!(at(0, 20));
    tool.up!(at(0, 20, { buttons: 0 }));
    tool.key!(key('Delete'));
    await c.settled();
    expect(nodesOf(obj(sq.id))).toHaveLength(3);
    expect(displayLabel(c.t, store.getState().doc.undoLabel)).toBe('Delete node');
    c.dispose();
  });

  it('edits holes (every subpath); a hole can be deleted whole, the last outline cannot', async () => {
    const { c, at, key, reshape, obj, drag } = await setup();
    const path = rectanglePath({ x: 0, y: 0 }, { x: 40, y: 40 });
    path.subpaths.push(rectanglePath({ x: 10, y: 10 }, { x: 20, y: 20 }).subpaths[0]);
    const o = makePathObject(path, 0, 'Donut');
    const tool = await reshape(o);
    drag(tool, [10, 10], [12, 12]);
    await c.settled();
    expect(nodesOf(obj(o.id), 1)[0].p).toEqual({ x: 12, y: 12 });
    // select the whole hole and delete it
    drag(tool, [8, 8], [22, 22]);
    tool.key!(key('Delete'));
    await c.settled();
    const s = obj(o.id).shape;
    expect(s.type === 'path' && s.path.subpaths).toHaveLength(1);
    void at;
    c.dispose();
  });

  it('snaps a dragged point to another point and to tracing-image edges; Alt places freely', async () => {
    const { engine, c, at, reshape, obj, preview } = await setup();
    const asset = await engine.putAsset!(new Uint8Array([7]), 'edge.png');
    primeEdgeMap(asset, await computeEdgeMap(synthImage(200, 100, (x) => x < 100), true)); // edge at x = 30 mm below
    await c.setBackdrop({ asset, center: { x: 30, y: 0 }, width: 100, height: 50, rotation_deg: 0, opacity: 0.5, visible: true, locked: true }, 'Add');
    const sq = square();
    const tool = await reshape(sq);
    // node magnet: drag (20,20) next to (20,0)… it lands on it
    tool.down!(at(20, 20));
    tool.move!(at(20, 10));
    tool.move!(at(21, 1));
    expect(preview().snap?.kind).toBe('node');
    tool.up!(at(21, 1, { buttons: 0 }));
    await c.settled();
    expect(nodesOf(obj(sq.id))[2].p).toEqual({ x: 20, y: 0 });
    // image edge (x = 30)
    tool.down!(at(0, 20));
    tool.move!(at(10, 15));
    tool.move!(at(28.5, 12));
    expect(preview().snap?.kind).toBe('edge');
    tool.up!(at(28.5, 12, { buttons: 0 }));
    await c.settled();
    expect(nodesOf(obj(sq.id))[3].p.x).toBeCloseTo(30, 0);
    // Alt: free
    tool.down!(at(0, 0));
    tool.move!(at(10, 5, { alt: true }));
    tool.move!(at(28.5, 5, { alt: true }));
    expect(preview().snap).toBeNull();
    tool.up!(at(28.5, 5, { alt: true, buttons: 0 }));
    await c.settled();
    expect(nodesOf(obj(sq.id))[0].p).toEqual({ x: 28.5, y: 5 });
    c.dispose();
  });
});

describe('Reshape tool: satin columns', () => {
  const column = () => {
    const shape = columnFromClicks(
      [
        [0, 0],
        [0, 10],
        [40, 0],
        [40, 10],
      ].map(([x, y]) => ({ p: { x, y }, kind: 'corner' as const })),
    )!;
    return newObject(shape, defaultStitch('satin'), 0, 'Column');
  };

  it('Ctrl+click on a rail adds a rung; a rung end slides along its rail; Delete removes a selected rung', async () => {
    const { c, at, key, reshape, obj, preview, drag } = await setup();
    const col = column();
    const tool = await reshape(col);
    expect(tool.hint()).toBe('hints.nodesColumn');
    expect(preview().rungs).toHaveLength(2);
    tool.down!(at(20, 0.4, { mod: true }));
    await c.settled();
    let s = obj(col.id).shape;
    if (s.type !== 'column') throw new Error();
    expect(s.rungs).toHaveLength(3);
    // ordered along rail A: the new rung is the middle one, from rail A to rail B
    expect(s.rungs[1][0].x).toBeCloseTo(20);
    expect(s.rungs[1][0].y).toBeCloseTo(0);
    expect(s.rungs[1][1].y).toBeCloseTo(10);
    // drag its rail-B end: it stays on rail B (y = 10) while sliding
    drag(tool, [20, 10], [28, 14]);
    await c.settled();
    s = obj(col.id).shape;
    if (s.type !== 'column') throw new Error();
    expect(s.rungs[1][1].y).toBeCloseTo(10);
    expect(s.rungs[1][1].x).toBeCloseTo(28);
    // click the rung line to select it, Delete removes it (rails stay)
    tool.down!(at(24, 5));
    tool.up!(at(24, 5, { buttons: 0 }));
    expect(preview().rungs[1]).toMatchObject({ selA: true, selB: true });
    tool.key!(key('Delete'));
    await c.settled();
    s = obj(col.id).shape;
    if (s.type !== 'column') throw new Error();
    expect(s.rungs).toHaveLength(2);
    expect(s.rail_a.subpaths[0].nodes).toHaveLength(2);
    c.dispose();
  });

  it('moving a rail point carries the rungs attached to it', async () => {
    const { store, c, reshape, obj, drag } = await setup();
    store.setState({ snapPrefs: { ...store.getState().snapPrefs, smart: false } });
    const col = column();
    const tool = await reshape(col);
    drag(tool, [40, 0], [44, -3]);
    await c.settled();
    const s = obj(col.id).shape;
    if (s.type !== 'column') throw new Error();
    expect(s.rail_a.subpaths[0].nodes[1].p).toEqual({ x: 44, y: -3 });
    expect(s.rungs[1][0]).toEqual({ x: 44, y: -3 });
    c.dispose();
  });
});

describe('Reshape tool: text and stitch-only objects', () => {
  it('edits a text baseline path (in the object transform)', async () => {
    const { c, reshape, obj, drag } = await setup();
    const t = newObject(
      {
        type: 'text',
        ...defaultTextSpec(),
        text: 'Hi',
        baseline: {
          type: 'path',
          path: {
            subpaths: [
              {
                closed: false,
                nodes: [
                  { p: { x: 0, y: 0 }, kind: 'corner' },
                  { p: { x: 30, y: 0 }, kind: 'corner' },
                ],
              },
            ],
          },
        },
      },
      defaultStitch('satin'),
      0,
      'Text',
    );
    t.transform = translation(10, 5);
    const tool = await reshape(t);
    expect(tool.hint()).toBe('hints.nodes');
    drag(tool, [40, 5], [40, -5]); // world = local (30,0) + (10,5)
    await c.settled();
    const s = obj(t.id).shape;
    expect(s.type === 'text' && s.baseline.type === 'path' && s.baseline.path.subpaths[0].nodes[1].p).toEqual({ x: 30, y: -10 });
    c.dispose();
  });

  it('text on a straight line shows a note instead of points', async () => {
    const { c, reshape, preview } = await setup();
    const t = newObject({ type: 'text', ...defaultTextSpec(), text: 'Hi' }, defaultStitch('satin'), 0, 'Text');
    const tool = await reshape(t);
    expect(tool.hint()).toBe('hints.nodesText');
    expect(preview().nodes).toHaveLength(0);
    expect(preview().note).toBe('nodes.textNoPath');
    c.dispose();
  });

  it('stitch-only: box-select and delete needle points, insert a stitch on a stitch line, move one; one step each', async () => {
    const { store, c, at, key, applies, reshape, obj, preview, drag } = await setup();
    const stitches: StitchCmd[] = [];
    for (let i = 0; i <= 10; i++) stitches.push({ x: i * 3, y: i % 2 ? 4 : 0, kind: 'stitch' });
    stitches.push({ x: 30, y: 0, kind: 'trim' });
    const o = newObject({ type: 'stitches', stitches }, { type: 'imported' }, 0, 'Imported');
    const tool = await reshape(o);
    expect(tool.hint()).toBe('hints.nodesStitches');
    expect(preview().stitches).toHaveLength(11);
    // box around stitches 2..4 (x 6..12)
    drag(tool, [5, -2], [13, 6]);
    expect(preview().stitchSel).toHaveLength(3);
    const n0 = applies();
    tool.key!(key('Delete'));
    await c.settled();
    expect(applies()).toBe(n0 + 1);
    let s = obj(o.id).shape;
    if (s.type !== 'stitches') throw new Error();
    expect(s.stitches).toHaveLength(9);
    expect(s.stitches.at(-1)!.kind).toBe('trim');
    // insert a stitch on the line from (24,0) to (27,4)
    tool.down!(at(25.5, 2));
    tool.up!(at(25.5, 2, { buttons: 0 }));
    await c.settled();
    s = obj(o.id).shape;
    if (s.type !== 'stitches') throw new Error();
    expect(s.stitches).toHaveLength(10);
    expect(s.stitches[6]).toMatchObject({ kind: 'stitch' });
    expect(s.stitches[6].x).toBeCloseTo(25.5, 1);
    // move a needle point (Alt: free, no snapping to the hoop centre line)
    drag(tool, [0, 0], [1, -2], { alt: true });
    await c.settled();
    s = obj(o.id).shape;
    if (s.type !== 'stitches') throw new Error();
    expect(s.stitches[0]).toMatchObject({ x: 1, y: -2 });
    expect(displayLabel(c.t, store.getState().doc.undoLabel)).toBe('Reshape');
    c.dispose();
  });

  it('Fix by hand: a warning’s pattern range opens Edit points with those needle points of its object selected', async () => {
    const { store, c, ctx, preview } = await setup();
    const run = (n: number, y: number, kinds: (i: number) => StitchCmd['kind'] = () => 'stitch'): StitchCmd[] =>
      Array.from({ length: n }, (_, i) => ({ x: i * 2, y, kind: kinds(i) }));
    // A sews first, so pattern indices are not B's own; B is moved and has a trim among its stitches
    const a = newObject({ type: 'stitches', stitches: run(6, -20) }, { type: 'imported' }, 0, 'A');
    const b = { ...newObject({ type: 'stitches', stitches: run(12, 0, (i) => (i === 2 ? 'trim' : 'stitch')) }, { type: 'imported' }, 0, 'B'), transform: translation(5, 7) as KObject['transform'] };
    await c.addObjects([a, b], 'Add');
    await c.settled();
    const d = decodeBuffer(store.getState().pattern!.buffer);
    // the pattern index of B's needle point 4, (8, 0) moved to (13, 7)
    const k = Array.from({ length: d.count }, (_, i) => i).find((i) => d.kind[i] === CMD_STITCH && Math.abs(d.x[i] - 13) < 1e-3 && Math.abs(d.y[i] - 7) < 1e-3)!;
    expect(k).toBeGreaterThan(4);
    editStitchesAt(c, b.id, [k, k + 3]);
    expect(store.getState().tool).toBe('nodes');
    expect(store.getState().selection).toEqual([b.id]);
    const tool = createTool('nodes', ctx);
    tool.activate?.();
    // needle points 4, 5, 6 of B (its list positions 3, 4, 5: the trim is not a needle point)
    expect(preview().stitchSel).toEqual([3, 4, 5]);
    // again while editing: the new range is selected
    editStitchesAt(c, b.id, [k + 5, k + 6]);
    expect(preview().stitchSel).toEqual([8]);
    tool.dispose?.();
    c.dispose();
  });
});

describe('Reshape tool: entering and leaving', () => {
  it('double-click with Select enters Reshape for any object; Esc / Enter leave; the context menu offers point commands', async () => {
    const { store, c, ctx, at, key } = await setup();
    const stitches: StitchCmd[] = [
      { x: 0, y: 0, kind: 'stitch' },
      { x: 10, y: 0, kind: 'stitch' },
    ];
    const o = newObject({ type: 'stitches', stitches }, { type: 'imported' }, 0, 'Imported');
    await c.addObjects([o], 'Add');
    await c.settled();
    const sel = createTool('select', ctx);
    sel.doubleClick!(at(5, 0));
    await c.settled();
    await new Promise((r) => setTimeout(r, 10));
    expect(store.getState().tool).toBe('nodes');
    expect(store.getState().selection).toEqual([o.id]);
    const tool = createTool('nodes', ctx);
    c.activeTool = tool;
    tool.activate?.();
    tool.move!(at(0, 0, { buttons: 0 }));
    const items = tool.menu!();
    expect(items.map((x) => x.id)).toContain('reshape.delete');
    expect(items.find((x) => x.id === 'reshape.delete')!.enabled).toBe(true); // the point under the pointer
    expect(tool.key!(key('Escape'))).toBe(true);
    expect(store.getState().tool).toBe('select');
    c.setTool('nodes');
    expect(tool.key!(key('Enter'))).toBe(true);
    expect(store.getState().tool).toBe('select');
    tool.dispose?.();
    c.dispose();
  });
});
