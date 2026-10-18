// ui-arrange (K1): every arrange / grouping / shaping / selection command against the mock engine
// (including its geometry stand-in), checking the result, the single undo step and its label.

import { describe, expect, it } from 'vitest';
import { defaultSatin, type Design, type Group, type KObject, type Path } from '@kasnak/engine-api';
import { createI18n } from '../i18n';
import { createMockEngine, type MockEngineOptions } from '../testing/mockEngine';
import { ringsArea, ringsOf } from '../testing/mockGeometry';
import { ellipsePath, rectanglePath } from '../lib/shapes';
import { polylinePath } from '../lib/bezier';
import { makePathObject } from '../lib/objects';
import { translation } from '../lib/geometry';
import { decodeBuffer, CMD_STITCH } from '../lib/stitchBuffer';
import { displayLabel } from '../app/labels';
import { createActions } from '../app/actions';
import { Controller, SETTINGS } from '../store/controller';
import { createAppStore } from '../store/store';
import { canGroup, expandToUnits, enterGroupAt, exitGroup, groupObjects, renameGroup, selectGroup, setGroupCollapsed, toggleGroupFlag, groupSelection, ungroupSelection } from './groups';
import {
  copyStitchSettings,
  duplicateSelection,
  hideUnselected,
  makeSameSize,
  pasteStitchSettings,
  planWalk,
  selectSame,
  showAll,
  stepAndRepeat,
  unlockAll,
  walkSelection,
} from './selection';
import { applyClickOrder, cancelClickOrder, moveSelection, planBlockMove, planClickOrder, planObjectMove, startClickOrder, undoLastClick } from './order';
import {
  addKnockdown,
  breakApartSelection,
  closePaths,
  combineSelection,
  intersectSelection,
  planDivide,
  planFillHoles,
  planOffset,
  planSimplify,
  removeHoles,
  subtractSelection,
  weldSelection,
} from './shaping';
import { installColorSolo, planRemoveUnused, removeUnusedThreads, toggleColorSolo, unusedThreads } from './threads';
import { fitsOnlyRotated, rotateToFit } from './hoop';
import { imageFromPaste, installImagePaste } from './clipboardImage';
import { installArrange } from './ArrangeHost';

async function setup(objects: KObject[] = [], opts: MockEngineOptions & { groups?: Group[] } = {}) {
  const base = createMockEngine().mock.getDesign();
  const design: Design = { ...base, settings: { ...base.settings, hoop: '240x150' }, objects, groups: opts.groups ?? [] };
  const engine = createMockEngine({ settings: { [SETTINGS.firstRun]: true }, design, ...opts });
  const store = createAppStore();
  const c = new Controller(engine, store, createI18n('en'));
  await c.init();
  await c.settled();
  return { engine, store, c };
}

const sq = (x: number, y = 0, size = 10, name = `Square ${x}`, thread = 0) => ({ ...makePathObject(rectanglePath({ x, y }, { x: x + size, y: y + size }), thread, name) });
const area = (p: Path) => ringsArea(ringsOf(p));
const shapeOf = (o: KObject | undefined): Path => (o && o.shape.type === 'path' ? o.shape.path : { subpaths: [] });
const undoLabel = (c: Controller) => displayLabel(c.t, c.store.getState().doc.undoLabel);

async function run<T>(c: Controller, p: Promise<T> | T): Promise<T> {
  const v = await p;
  await c.settled();
  return v;
}

// ----- groups (AR-08) --------------------------------------------------------------------------------

describe('groups (AR-08)', () => {
  it('Ctrl+G groups the selection in one undo step; a click on a member selects the whole group', async () => {
    const [a, b, x] = [sq(0), sq(20), sq(40)];
    const { engine, store, c } = await setup([a, b, x]);
    c.select([a.id, b.id]);
    expect(canGroup(store.getState())).toBe(true);
    expect(await run(c, groupSelection(c))).toBe(true);
    const groups = engine.mock.getDesign().groups!;
    expect(groups).toHaveLength(1);
    expect(groups[0]).toMatchObject({ name: 'Group 1', members: [a.id, b.id], parent: null });
    expect(undoLabel(c)).toBe('Group');
    // sewing order untouched (D-43)
    expect(engine.mock.getDesign().objects.map((o) => o.id)).toEqual([a.id, b.id, x.id]);
    c.select([b.id]);
    expect(store.getState().selection).toEqual([a.id, b.id]);
    c.select([x.id]);
    expect(store.getState().selection).toEqual([x.id]);
    // Shift+click toggles the group as one
    c.toggleSelect(a.id);
    expect(store.getState().selection.sort()).toEqual([a.id, b.id, x.id].sort());
    c.toggleSelect(b.id);
    expect(store.getState().selection).toEqual([x.id]);
    await run(c, c.undo());
    expect(engine.mock.getDesign().groups ?? []).toHaveLength(0);
    c.dispose();
  });

  it('double-click enters the group (members one by one); clicking outside leaves it', async () => {
    const [a, b, x] = [sq(0), sq(20), sq(40)];
    const groups: Group[] = [{ id: 'g1', name: 'Pair', parent: null, members: [a.id, b.id] }];
    const { store, c } = await setup([a, b, x], { groups });
    c.select([a.id]);
    expect(store.getState().selection).toEqual([a.id, b.id]);
    expect(c.enterGroupAt(b.id)).toBe(true);
    expect(store.getState().arrangeDoc.enteredGroup).toBe('g1');
    expect(store.getState().selection).toEqual([b.id]);
    c.select([a.id]);
    expect(store.getState().selection).toEqual([a.id]);
    // Already inside: a second double-click goes on to Reshape (false)
    expect(enterGroupAt(c, a.id)).toBe(false);
    c.select([x.id]);
    expect(store.getState().arrangeDoc.enteredGroup).toBeNull();
    c.select([a.id]);
    expect(store.getState().selection).toEqual([a.id, b.id]);
    // Ungrouped objects: nothing to enter
    expect(c.enterGroupAt(x.id)).toBe(false);
    c.enterGroupAt(a.id);
    exitGroup(c);
    expect(store.getState().arrangeDoc.enteredGroup).toBeNull();
    expect(store.getState().selection).toEqual([a.id, b.id]);
    c.dispose();
  });

  it('nests groups and ungroups one level at a time', async () => {
    const [a, b, x, y] = [sq(0), sq(20), sq(40), sq(60)];
    const { engine, store, c } = await setup([a, b, x, y]);
    c.select([a.id, b.id]);
    await run(c, groupSelection(c));
    c.select([a.id, x.id]); // the group (a, b) plus x
    expect(store.getState().selection.sort()).toEqual([a.id, b.id, x.id].sort());
    await run(c, groupSelection(c));
    let groups = engine.mock.getDesign().groups!;
    expect(groups).toHaveLength(2);
    const outer = groups.find((g) => g.name === 'Group 2')!;
    const inner = groups.find((g) => g.name === 'Group 1')!;
    expect(inner.parent).toBe(outer.id);
    expect(outer.members).toEqual([x.id]);
    expect(groupObjects(store.getState().design!, outer.id)).toEqual([a.id, b.id, x.id]);
    // a click selects the outer group; entering it lets the inner group be clicked as a whole
    c.select([b.id]);
    expect(store.getState().selection).toEqual([a.id, b.id, x.id]);
    c.enterGroupAt(b.id);
    expect(store.getState().selection).toEqual([a.id, b.id]);
    // ungroup the outer group: the inner group stays, x is loose
    c.select([x.id]);
    expect(store.getState().arrangeDoc.enteredGroup).toBe(outer.id);
    exitGroup(c);
    expect(await run(c, ungroupSelection(c))).toBe(true);
    groups = engine.mock.getDesign().groups!;
    expect(groups).toHaveLength(1);
    expect(groups[0]).toMatchObject({ id: inner.id, parent: null, members: [a.id, b.id] });
    expect(undoLabel(c)).toBe('Ungroup');
    c.dispose();
  });

  it('hide / lock a group as one batch; rename and collapse are saved in the design', async () => {
    const [a, b] = [sq(0), sq(20)];
    const { engine, c } = await setup([a, b], { groups: [{ id: 'g', name: 'Logo', parent: null, members: [a.id, b.id] }] });
    await run(c, toggleGroupFlag(c, 'g', 'visible'));
    expect(engine.mock.getDesign().objects.every((o) => !o.visible)).toBe(true);
    expect(undoLabel(c)).toBe('Show/hide group');
    await run(c, toggleGroupFlag(c, 'g', 'locked'));
    expect(engine.mock.getDesign().objects.every((o) => o.locked)).toBe(true);
    await run(c, renameGroup(c, 'g', 'Badge'));
    await run(c, setGroupCollapsed(c, 'g', true));
    expect(engine.mock.getDesign().groups![0]).toMatchObject({ name: 'Badge', collapsed: true });
    expect(undoLabel(c)).toBe('Collapse group');
    await run(c, c.undo());
    await run(c, c.undo());
    await run(c, c.undo());
    expect(engine.mock.getDesign().objects.every((o) => !o.locked)).toBe(true);
    c.dispose();
  });

  it('groups survive copy / paste (new ids), duplicate and paste into another tab (D-39)', async () => {
    const [a, b, x] = [sq(0), sq(20), sq(40)];
    const { engine, store, c } = await setup([a, b, x], { groups: [{ id: 'g', name: 'Logo', parent: null, members: [a.id, b.id] }] });
    c.select([a.id]);
    c.copySelection();
    expect(store.getState().clipboard?.groups).toHaveLength(1);
    await run(c, c.pasteData(store.getState().clipboard));
    let d = engine.mock.getDesign();
    expect(d.objects).toHaveLength(5);
    expect(d.groups).toHaveLength(2);
    const copy = d.groups!.find((g) => g.id !== 'g')!;
    expect(copy.name).toBe('Logo');
    expect(copy.members.some((m) => m === a.id || m === b.id)).toBe(false);
    expect(store.getState().selection.sort()).toEqual([...copy.members].sort());
    // SE-07: pasted right after the selected objects, before x
    expect(d.objects.map((o) => o.id).indexOf(x.id)).toBe(4);
    // Ctrl+D copies the group too
    await run(c, duplicateSelection(c));
    d = engine.mock.getDesign();
    expect(d.groups).toHaveLength(3);
    // another tab
    c.select([a.id]);
    c.copySelection();
    await run(c, c.newTab());
    await run(c, c.pasteData(store.getState().clipboard));
    const other = c.engine as typeof engine;
    expect(other).not.toBe(engine);
    expect(other.mock.getDesign().groups).toHaveLength(1);
    expect(other.mock.getDesign().groups![0].members).toHaveLength(2);
    c.dispose();
  });

  it('deleting members prunes the group (engine)', async () => {
    const [a, b] = [sq(0), sq(20)];
    const { engine, c } = await setup([a, b], { groups: [{ id: 'g', name: 'G', parent: null, members: [a.id, b.id] }] });
    await run(c, c.deleteObjects([a.id, b.id]));
    expect(engine.mock.getDesign().groups).toEqual([]);
    c.dispose();
  });
});

// ----- shaping ----------------------------------------------------------------------------------------

describe('shaping (AR-09…AR-16, IN-14…IN-16, FS-16)', () => {
  it('weld keeps the top object (id, settings, place) and is one undo step', async () => {
    const a = sq(0);
    const b = { ...sq(5, 5), stitch: { ...defaultSatin(), type: 'satin' as const } };
    const x = sq(40);
    const { engine, store, c } = await setup([a, b, x]);
    c.select([a.id, b.id]);
    expect(await run(c, weldSelection(c))).toBe(true);
    const d = engine.mock.getDesign();
    expect(d.objects.map((o) => o.id)).toEqual([b.id, x.id]);
    expect(d.objects[0].stitch.type).toBe('satin');
    expect(area(shapeOf(d.objects[0]))).toBeCloseTo(175, 4);
    expect(undoLabel(c)).toBe('Weld');
    expect(store.getState().selection).toEqual([b.id]);
    await run(c, c.undo());
    expect(engine.mock.getDesign().objects).toHaveLength(3);
    c.dispose();
  });

  it('a slow engine shows the busy card after 250 ms (and clears it)', async () => {
    const a = sq(0);
    const b = sq(5, 5);
    const { store, c } = await setup([a, b]);
    const g = c.engine.geometry!;
    const fast = g.boolean.bind(g);
    g.boolean = (op, p, q) => new Promise((r) => setTimeout(() => r(fast(op, p, q)), 400));
    c.select([a.id, b.id]);
    const done = weldSelection(c);
    await new Promise((r) => setTimeout(r, 320));
    expect(store.getState().busy).toBe('Shaping…');
    expect(await done).toBe(true);
    expect(store.getState().busy).toBeNull();
    c.dispose();
  });

  it('weld works on transformed objects (result mapped back into the top object frame)', async () => {
    const a = sq(0);
    const b = { ...sq(0), transform: translation(5, 5) as KObject['transform'] };
    const { engine, c } = await setup([a, b]);
    c.select([a.id, b.id]);
    await run(c, weldSelection(c));
    const top = engine.mock.getDesign().objects[0];
    expect(top.transform).toEqual([1, 0, 0, 1, 5, 5]);
    const world = { subpaths: shapeOf(top).subpaths.map((sp) => ({ ...sp, nodes: sp.nodes.map((n) => ({ ...n, p: { x: n.p.x + 5, y: n.p.y + 5 } })) })) };
    expect(area(world)).toBeCloseTo(175, 4);
    c.dispose();
  });

  it('intersect keeps only the overlap; subtract cuts front from back or back from front', async () => {
    const a = sq(0);
    const b = sq(5, 5);
    let { engine, c } = await setup([a, b]);
    c.select([a.id, b.id]);
    await run(c, intersectSelection(c));
    expect(engine.mock.getDesign().objects).toHaveLength(1);
    expect(area(shapeOf(engine.mock.getDesign().objects[0]))).toBeCloseTo(25, 4);
    expect(undoLabel(c)).toBe('Intersect');
    c.dispose();

    ({ engine, c } = await setup([a, b]));
    c.select([a.id, b.id]);
    await run(c, subtractSelection(c, 'front'));
    let d = engine.mock.getDesign();
    expect(d.objects).toHaveLength(2);
    expect(area(shapeOf(d.objects[0]))).toBeCloseTo(75, 4);
    expect(area(shapeOf(d.objects[1]))).toBeCloseTo(100, 4);
    expect(undoLabel(c)).toBe('Cut out the top shape');
    await run(c, c.undo());
    c.select([a.id, b.id]);
    await run(c, subtractSelection(c, 'back'));
    d = engine.mock.getDesign();
    expect(area(shapeOf(d.objects[0]))).toBeCloseTo(100, 4);
    expect(area(shapeOf(d.objects[1]))).toBeCloseTo(75, 4);
    c.dispose();
  });

  it('a back shape covered completely by the front is removed when subtracting', async () => {
    const small = sq(2, 2, 4);
    const big = sq(0, 0, 10);
    const { engine, c } = await setup([small, big]);
    c.select([small.id, big.id]);
    await run(c, subtractSelection(c, 'front'));
    expect(engine.mock.getDesign().objects.map((o) => o.id)).toEqual([big.id]);
    c.dispose();
  });

  it('divide (overlap) previews and commits one step', async () => {
    const a = sq(0);
    const b = sq(5, 0);
    const { engine, c } = await setup([a, b]);
    const cmd = await planDivide(c, [a.id, b.id], 1);
    expect(cmd).not.toBeNull();
    c.preview(cmd);
    await run(c, c.exec(() => cmd, { endPreview: true }));
    const d = engine.mock.getDesign();
    expect(area(shapeOf(d.objects[0]))).toBeCloseTo(60, 3);
    expect(area(shapeOf(d.objects[1]))).toBeCloseTo(100, 3);
    expect(undoLabel(c)).toBe('Divide overlaps');
    c.dispose();
  });

  it('combine is pure path data (works without engine geometry); shaping actions are hidden without it', async () => {
    const a = sq(0);
    const b = { ...sq(0), transform: translation(30, 0) as KObject['transform'] };
    const { engine, store, c } = await setup([a, b], { geometry: false });
    const ids = createActions(c).map((x) => x.id);
    expect(ids).toContain('shape.combine');
    expect(ids).toContain('shape.closeStraight');
    expect(ids).not.toContain('shape.weld');
    expect(ids).not.toContain('shape.outline');
    c.select([a.id, b.id]);
    await run(c, combineSelection(c));
    const d = engine.mock.getDesign();
    expect(d.objects).toHaveLength(1);
    expect(d.objects[0].id).toBe(b.id);
    expect(shapeOf(d.objects[0]).subpaths).toHaveLength(2);
    expect(store.getState().bounds[b.id].min.x).toBeCloseTo(0, 3);
    expect(undoLabel(c)).toBe('Combine');
    c.dispose();
  });

  it('break apart splits islands (holes stay with their island); pieces join the group', async () => {
    const ring: Path = { subpaths: [...rectanglePath({ x: 0, y: 0 }, { x: 10, y: 10 }).subpaths, ...rectanglePath({ x: 3, y: 3 }, { x: 7, y: 7 }).subpaths, ...rectanglePath({ x: 20, y: 0 }, { x: 30, y: 10 }).subpaths] };
    const o = makePathObject(ring, 0, 'Two parts');
    const x = sq(50);
    const { engine, store, c } = await setup([o, x], { groups: [{ id: 'g', name: 'G', parent: null, members: [o.id, x.id] }] });
    c.select([o.id], { exact: true });
    await run(c, breakApartSelection(c));
    const d = engine.mock.getDesign();
    expect(d.objects).toHaveLength(3);
    expect(d.objects[0].id).toBe(o.id);
    expect(shapeOf(d.objects[0]).subpaths).toHaveLength(2);
    expect(shapeOf(d.objects[1]).subpaths).toHaveLength(1);
    expect(d.objects[1].name).toBe('Two parts 2');
    expect(d.groups![0].members).toContain(d.objects[1].id);
    expect(store.getState().selection).toHaveLength(2);
    expect(undoLabel(c)).toBe('Break apart');
    c.dispose();
  });

  it('outline / offset around several objects: run, satin line and filled ring', async () => {
    const a = sq(0);
    const b = sq(10, 0);
    const { engine, c } = await setup([a, b, sq(40)]);
    const base = await c.engine.geometry!.outline([a.id, b.id]);
    expect(area(base)).toBeCloseTo(200, 3);
    const cmd = await planOffset(c, [a.id, b.id], base, { distance: 2, style: 'run', width: 2 }, 'outline-1');
    await run(c, c.exec(() => cmd));
    let d = engine.mock.getDesign();
    const added = d.objects[2];
    expect(added.id).toBe('outline-1');
    expect(added.stitch).toMatchObject({ type: 'run', repeats: 1 });
    expect(area(shapeOf(added))).toBeCloseTo(24 * 14, 3);
    expect(added.thread).not.toBe(a.thread);
    expect(undoLabel(c)).toBe('Outline');
    await run(c, c.undo());
    const ringCmd = await planOffset(c, [a.id, b.id], base, { distance: 1, style: 'ring', width: 2 }, 'ring-1');
    await run(c, c.exec(() => ringCmd));
    d = engine.mock.getDesign();
    const ring = d.objects.find((o) => o.id === 'ring-1')!;
    expect(ring.stitch.type).toBe('fill');
    expect(area(shapeOf(ring))).toBeCloseTo(26 * 16 - 22 * 12, 3);
    const satin = await planOffset(c, [a.id], await c.engine.geometry!.outline([a.id]), { distance: 0, style: 'satin', width: 3 }, 's');
    expect(satin?.type === 'batch' && satin.commands[0].type === 'add_object' && satin.commands[0].object.stitch).toMatchObject({ type: 'satin', centre_line: true, width: 3 });
    c.dispose();
  });

  it('close path (straight / smooth) offers a fill; one undo step each', async () => {
    const open = makePathObject(polylinePath([{ x: 0, y: 0 }, { x: 10, y: 0 }, { x: 10, y: 10 }], false), 0, 'Line');
    const satinLine = { ...makePathObject(polylinePath([{ x: 20, y: 0 }, { x: 30, y: 0 }, { x: 30, y: 10 }], false), 0, 'Satin line'), stitch: { ...defaultSatin(), type: 'satin' as const } };
    const { engine, store, c } = await setup([open, satinLine]);
    c.select([open.id, satinLine.id]);
    await run(c, closePaths(c, false));
    let d = engine.mock.getDesign();
    expect(shapeOf(d.objects[0]).subpaths[0].closed).toBe(true);
    expect(d.objects[1].stitch).toMatchObject({ type: 'satin', centre_line: true });
    expect(undoLabel(c)).toBe('Close path');
    const toast = store.getState().toasts.find((t) => t.action?.label === 'Make it a fill');
    expect(toast).toBeTruthy();
    toast!.action!.run();
    await c.settled();
    d = engine.mock.getDesign();
    expect(d.objects[0].stitch.type).toBe('fill');
    await run(c, c.undo());
    await run(c, c.undo());
    c.select([open.id]);
    await run(c, closePaths(c, true));
    const sp = shapeOf(engine.mock.getDesign().objects[0]).subpaths[0];
    expect(sp.closed).toBe(true);
    expect(sp.nodes[0].kind).toBe('smooth');
    expect(sp.nodes[2].h_out).toBeTruthy();
    c.dispose();
  });

  it('simplify reports node counts and commits one step', async () => {
    const pts = Array.from({ length: 60 }, (_, i) => ({ x: i * 0.5, y: Math.sin(i / 3) * 0.02 }));
    const o = makePathObject(polylinePath(pts, false), 0, 'Wobbly');
    const { engine, c } = await setup([o]);
    const plan = await planSimplify(c, o.id, 0.2);
    expect(plan?.before).toBe(60);
    expect(plan?.after).toBe(2);
    await run(c, c.exec(() => plan!.cmd));
    expect(shapeOf(engine.mock.getDesign().objects[0]).subpaths[0].nodes).toHaveLength(2);
    expect(undoLabel(c)).toBe('Simplify');
    c.dispose();
  });

  it('remove holes / fill holes exactly or with overlap', async () => {
    const donut = makePathObject({ subpaths: [...rectanglePath({ x: 0, y: 0 }, { x: 10, y: 10 }).subpaths, ...rectanglePath({ x: 3, y: 3 }, { x: 7, y: 7 }).subpaths] }, 0, 'Donut');
    const { engine, store, c } = await setup([donut]);
    c.select([donut.id]);
    store.setState({ activeThread: 2 });
    const exact = await planFillHoles(c, donut.id, 0, ['h1']);
    await run(c, c.exec(() => exact));
    let d = engine.mock.getDesign();
    expect(d.objects.map((o) => o.id)).toEqual([donut.id, 'h1']);
    expect(area(shapeOf(d.objects[1]))).toBeCloseTo(16, 4);
    expect(d.objects[1].thread).toBe(2);
    expect(undoLabel(c)).toBe('Fill holes');
    await run(c, c.undo());
    const lap = await planFillHoles(c, donut.id, 0.5, ['h2']);
    await run(c, c.exec(() => lap));
    d = engine.mock.getDesign();
    expect(area(shapeOf(d.objects[1]))).toBeCloseTo(25, 3);
    await run(c, c.undo());
    c.select([donut.id]);
    await run(c, removeHoles(c));
    expect(shapeOf(engine.mock.getDesign().objects[0]).subpaths).toHaveLength(1);
    expect(undoLabel(c)).toBe('Remove holes');
    c.dispose();
  });

  it('knockdown: grown outline as an open grid fill, sewn first, in the fabric-like thread', async () => {
    const a = sq(0, 0, 10, 'A', 2);
    const b = sq(20, 0, 10, 'B', 3);
    const { engine, store, c } = await setup([a, b]);
    store.setState({ fabricColor: '#f5f5f0' });
    c.select([]);
    await run(c, addKnockdown(c));
    const d = engine.mock.getDesign();
    expect(d.objects).toHaveLength(3);
    const k = d.objects[0];
    expect(k.stitch).toMatchObject({ type: 'open_fill', pattern: 'grid' });
    expect(d.palette[k.thread].name).toBe('White');
    expect(area(shapeOf(k))).toBeCloseTo(2 * 14 * 14, 3);
    expect(undoLabel(c)).toBe('Knockdown');
    expect(store.getState().selection).toEqual([k.id]);
    c.dispose();
  });

  it('suggests a knockdown when the fabric becomes towel', async () => {
    const { store, c } = await setup([sq(0)]);
    const off = installArrange(c);
    await run(c, c.setSettings({ fabric: 'towel' }));
    expect(store.getState().toasts.some((t) => t.action?.label === 'Add knockdown')).toBe(true);
    off();
    c.dispose();
  });
});

// ----- selection ------------------------------------------------------------------------------------------

describe('selection (SE-03, SE-05, SE-07, SE-08, SE-10, SE-13, AR-02)', () => {
  it('select same thread / stitch type / similar size (hidden and locked objects left out)', async () => {
    const a = sq(0, 0, 10, 'a', 1);
    const b = sq(20, 0, 10, 'b', 1);
    const big = sq(40, 0, 30, 'big', 1);
    const run1 = { ...makePathObject(polylinePath([{ x: 0, y: 40 }, { x: 10, y: 40 }], false), 2, 'run') };
    const hidden = { ...sq(80, 0, 10, 'hidden', 1), visible: false };
    const locked = { ...sq(100, 0, 10, 'locked', 1), locked: true };
    const { store, c } = await setup([a, b, big, run1, hidden, locked]);
    c.select([a.id]);
    selectSame(c, 'thread');
    expect(store.getState().selection).toEqual([a.id, b.id, big.id]);
    c.select([run1.id]);
    selectSame(c, 'stitch');
    expect(store.getState().selection).toEqual([run1.id]);
    c.select([a.id]);
    selectSame(c, 'stitch');
    expect(store.getState().selection).toEqual([a.id, b.id, big.id]);
    c.select([a.id]);
    selectSame(c, 'size');
    expect(store.getState().selection).toEqual([a.id, b.id]);
    c.dispose();
  });

  it('Tab / Shift+Tab walk the sewing order; extending adds', async () => {
    const [a, b, x] = [sq(0), { ...sq(20), visible: false }, sq(40)];
    const { store, c } = await setup([a, b, x]);
    expect(planWalk(store.getState().design!, [], 1, false)).toEqual([a.id]);
    walkSelection(c, 1);
    expect(store.getState().selection).toEqual([a.id]);
    walkSelection(c, 1); // hidden b is skipped
    expect(store.getState().selection).toEqual([x.id]);
    expect(walkSelection(c, 1)).toBe(false);
    walkSelection(c, -1, true);
    expect(store.getState().selection).toEqual([x.id, a.id]);
    // keyboard: Tab on the canvas only
    const off = installArrange(c);
    const canvas = document.createElement('div');
    canvas.className = 'k-canvas';
    canvas.tabIndex = 0;
    document.body.appendChild(canvas);
    c.select([a.id]);
    canvas.dispatchEvent(new KeyboardEvent('keydown', { key: 'Tab', bubbles: true, cancelable: true }));
    expect(store.getState().selection).toEqual([x.id]);
    canvas.dispatchEvent(new KeyboardEvent('keydown', { key: 'Tab', shiftKey: true, bubbles: true, cancelable: true }));
    expect(store.getState().selection).toEqual([a.id]);
    const button = document.createElement('button');
    document.body.appendChild(button);
    const ev = new KeyboardEvent('keydown', { key: 'Tab', bubbles: true, cancelable: true });
    button.dispatchEvent(ev);
    expect(ev.defaultPrevented).toBe(false); // focus navigation untouched elsewhere
    canvas.remove();
    button.remove();
    off();
    c.dispose();
  });

  it('show all / unlock all / hide unselected: one batch each', async () => {
    const [a, b, x] = [{ ...sq(0), visible: false }, { ...sq(20), locked: true }, sq(40)];
    const { engine, c } = await setup([a, b, x]);
    await run(c, showAll(c));
    expect(engine.mock.getDesign().objects.every((o) => o.visible)).toBe(true);
    expect(undoLabel(c)).toBe('Show all');
    await run(c, unlockAll(c));
    expect(engine.mock.getDesign().objects.every((o) => !o.locked)).toBe(true);
    c.select([x.id]);
    await run(c, hideUnselected(c));
    expect(engine.mock.getDesign().objects.map((o) => o.visible)).toEqual([false, false, true]);
    expect(undoLabel(c)).toBe('Hide unselected');
    c.dispose();
  });

  it('copy / paste stitch settings (Ctrl+Alt+C / V); shapes that cannot take them are skipped', async () => {
    const src = { ...sq(0), stitch: { ...defaultSatin(), type: 'satin' as const, spacing: 0.33 }, underlay: { mode: 'none' as const } };
    const dst = sq(20);
    const line = makePathObject(polylinePath([{ x: 0, y: 40 }, { x: 10, y: 40 }], false), 0, 'line');
    const fill = { ...sq(40), stitch: { type: 'fill' as const, angle_deg: 10, spacing: 0.5, stitch_length: 3, stagger: 4, pull_comp: 0.2, min_segment: 0.5, travel_inset: 0.4 } };
    const { engine, store, c } = await setup([src, dst, line, fill]);
    c.select([src.id]);
    expect(copyStitchSettings(c)).toBe(true);
    c.select([dst.id, line.id]);
    await run(c, pasteStitchSettings(c));
    let d = engine.mock.getDesign();
    expect(d.objects[1].stitch).toMatchObject({ type: 'satin', spacing: 0.33 });
    expect(d.objects[1].underlay).toEqual({ mode: 'none' });
    expect(d.objects[2].stitch.type).toBe('satin'); // open line takes satin (satin line)
    expect(undoLabel(c)).toBe('Paste stitch settings');
    // fill onto an open line is refused for that object
    c.select([fill.id]);
    copyStitchSettings(c);
    c.select([line.id, dst.id]);
    await run(c, pasteStitchSettings(c));
    d = engine.mock.getDesign();
    expect(d.objects[2].stitch.type).toBe('satin');
    expect(d.objects[1].stitch).toMatchObject({ type: 'fill', angle_deg: 10 });
    expect(store.getState().toasts.some((t) => /kept its settings/.test(t.message))).toBe(true);
    c.dispose();
  });

  it('paste goes right after the selected object (SE-07)', async () => {
    const [a, b, x] = [sq(0), sq(20), sq(40)];
    const { engine, store, c } = await setup([a, b, x]);
    c.select([x.id]);
    c.copySelection();
    c.select([a.id]);
    await run(c, c.pasteData(store.getState().clipboard));
    const ids = engine.mock.getDesign().objects.map((o) => o.id);
    expect(ids[0]).toBe(a.id);
    expect(ids[1]).toBe(store.getState().selection[0]);
    expect(ids.slice(2)).toEqual([b.id, x.id]);
    c.dispose();
  });

  it('Ctrl+D repeats the offset the last copy was moved by; step and repeat makes N copies', async () => {
    const a = sq(0);
    const { engine, store, c } = await setup([a]);
    c.select([a.id]);
    await run(c, duplicateSelection(c));
    let d = engine.mock.getDesign();
    const first = d.objects[1];
    expect(first.transform).toEqual([1, 0, 0, 1, 3, 3]);
    // the user moves the copy to +15, 0
    await run(c, c.updateObjects([first.id], (o) => ({ ...o, transform: [1, 0, 0, 1, 15, 0] }), 'move'));
    await run(c, duplicateSelection(c));
    d = engine.mock.getDesign();
    expect(d.objects[2].transform).toEqual([1, 0, 0, 1, 30, 0]);
    expect(undoLabel(c)).toBe('Duplicate');
    await run(c, duplicateSelection(c));
    expect(engine.mock.getDesign().objects[3].transform).toEqual([1, 0, 0, 1, 45, 0]);
    // step and repeat
    c.select([a.id]);
    await run(c, stepAndRepeat(c, [a.id], 3, { x: 0, y: 12 }));
    d = engine.mock.getDesign();
    expect(d.objects).toHaveLength(7);
    expect(d.objects.slice(1, 4).map((o) => o.transform?.[5])).toEqual([12, 24, 36]);
    expect(undoLabel(c)).toBe('Step and repeat (3 copies)');
    expect(store.getState().selection).toEqual([d.objects[3].id]);
    c.dispose();
  });

  it('make same width / height / size: the last selected object is the reference', async () => {
    const a = sq(0, 0, 10);
    const b = sq(20, 0, 20);
    const { store, c } = await setup([a, b]);
    c.select([b.id]);
    c.toggleSelect(a.id);
    await run(c, makeSameSize(c, 'width'));
    let bb = store.getState().bounds[b.id];
    expect(bb.max.x - bb.min.x).toBeCloseTo(10, 1);
    expect(bb.max.y - bb.min.y).toBeCloseTo(20, 1);
    expect(undoLabel(c)).toBe('Make same width');
    await run(c, c.undo());
    c.select([b.id]);
    c.toggleSelect(a.id);
    await run(c, makeSameSize(c, 'size'));
    bb = store.getState().bounds[b.id];
    expect(bb.max.x - bb.min.x).toBeCloseTo(10, 1);
    expect(bb.max.y - bb.min.y).toBeCloseTo(10, 1);
    // centre kept
    expect((bb.min.x + bb.max.x) / 2).toBeCloseTo(30, 1);
    c.dispose();
  });
});

// ----- sewing order -------------------------------------------------------------------------------------

describe('sewing order (SQ-02, SQ-03)', () => {
  it('plans object and colour-block moves', () => {
    expect(planObjectMove(['a', 'b', 'c', 'd'], ['b'], 'forward')).toEqual(['a', 'c', 'b', 'd']);
    expect(planObjectMove(['a', 'b', 'c', 'd'], ['b', 'c'], 'forward')).toEqual(['a', 'd', 'b', 'c']);
    expect(planObjectMove(['a', 'b', 'c', 'd'], ['c'], 'backward')).toEqual(['a', 'c', 'b', 'd']);
    expect(planObjectMove(['a', 'b', 'c', 'd'], ['b', 'd'], 'start')).toEqual(['b', 'd', 'a', 'c']);
    expect(planObjectMove(['a', 'b', 'c', 'd'], ['a', 'c'], 'end')).toEqual(['b', 'd', 'a', 'c']);
    const objs = [sq(0, 0, 10, 'r1', 2), sq(1, 0, 10, 'r2', 2), sq(2, 0, 10, 'b1', 3), sq(3, 0, 10, 'g1', 4)];
    expect(planBlockMove(objs, [objs[0].id], 'forward')).toEqual([objs[2].id, objs[0].id, objs[1].id, objs[3].id]);
    expect(planBlockMove(objs, [objs[3].id], 'start')).toEqual([objs[3].id, objs[0].id, objs[1].id, objs[2].id]);
    expect(planClickOrder(['a', 'b', 'c', 'd', 'e'], ['d', 'b'])).toEqual(['a', 'd', 'b', 'c', 'e']);
  });

  it('Ctrl+[ / ] move one step, Shift to start / end, Alt whole colour blocks (one undo step)', async () => {
    const objs = [sq(0, 0, 10, 'a', 2), sq(20, 0, 10, 'b', 3), sq(40, 0, 10, 'c', 3), sq(60, 0, 10, 'd', 4)];
    const { engine, c } = await setup(objs);
    const order = () => engine.mock.getDesign().objects.map((o) => o.name);
    c.select([objs[0].id]);
    await run(c, moveSelection(c, 'forward'));
    expect(order()).toEqual(['b', 'a', 'c', 'd']);
    expect(undoLabel(c)).toBe('Change sewing order');
    await run(c, moveSelection(c, 'end'));
    expect(order()).toEqual(['b', 'c', 'd', 'a']);
    expect(await run(c, moveSelection(c, 'forward'))).toBe(false); // already last: nothing
    c.select([objs[1].id]);
    await run(c, moveSelection(c, 'end', true));
    expect(order()).toEqual(['d', 'a', 'b', 'c']);
    expect(undoLabel(c)).toBe('Move colour block');
    // keyboard: registry keys
    const actions = createActions(c);
    expect(actions.find((a) => a.keys?.includes('mod+]'))?.id).toBe('arrange.orderForward');
    expect(actions.find((a) => a.keys?.includes('mod+shift+['))?.id).toBe('arrange.orderStart');
    expect(actions.find((a) => a.keys?.includes('mod+alt+]'))?.id).toBe('arrange.blockForward');
    c.dispose();
  });

  it('"sew in click order" collects clicks, Backspace takes one back, Enter applies one reorder', async () => {
    const objs = [sq(0, 0, 10, 'a'), sq(20, 0, 10, 'b'), sq(40, 0, 10, 'c'), sq(60, 0, 10, 'd')];
    const { engine, store, c } = await setup(objs, { groups: [{ id: 'g', name: 'G', parent: null, members: [objs[2].id, objs[3].id] }] });
    const off = installArrange(c);
    startClickOrder(c);
    expect(store.getState().arrangeDoc.clickOrder).toEqual([]);
    c.select([objs[1].id]);
    c.select([objs[0].id]);
    c.select([objs[1].id]); // again: no change
    expect(store.getState().arrangeDoc.clickOrder).toEqual([objs[1].id, objs[0].id]);
    c.select([]); // empty canvas click keeps the list
    expect(store.getState().selection).toEqual([objs[1].id, objs[0].id]);
    c.select([objs[3].id]); // a group comes as a whole
    expect(store.getState().arrangeDoc.clickOrder).toEqual([objs[1].id, objs[0].id, objs[2].id, objs[3].id]);
    undoLastClick(c);
    expect(store.getState().arrangeDoc.clickOrder).toHaveLength(3);
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', cancelable: true }));
    await c.settled();
    expect(engine.mock.getDesign().objects.map((o) => o.name)).toEqual(['b', 'a', 'c', 'd']);
    expect(undoLabel(c)).toBe('Sew in click order');
    expect(store.getState().arrangeDoc.clickOrder).toBeNull();
    startClickOrder(c);
    c.select([objs[3].id]);
    cancelClickOrder(c);
    expect(store.getState().arrangeDoc.clickOrder).toBeNull();
    expect(await run(c, applyClickOrder(c))).toBe(false);
    off();
    c.dispose();
  });
});

// ----- threads, solo, hoop, image paste -----------------------------------------------------------------

describe('threads, colour solo, rotate to fit, image paste', () => {
  it('removes unused threads (objects remapped) in one step', async () => {
    const a = sq(0, 0, 10, 'a', 3);
    const b = sq(20, 0, 10, 'b', 7);
    const { engine, store, c } = await setup([a, b]);
    expect(unusedThreads(store.getState().design)).toHaveLength(8);
    expect(planRemoveUnused(store.getState().design!)).toHaveLength(3);
    await run(c, removeUnusedThreads(c));
    const d = engine.mock.getDesign();
    expect(d.palette.map((t) => t.name)).toEqual(['Royal Blue', 'Purple']);
    expect(d.objects.map((o) => o.thread)).toEqual([0, 1]);
    expect(undoLabel(c)).toBe('Remove unused threads');
    c.dispose();
  });

  it('solo dims the other threads, Alt hides them, and follows new patterns', async () => {
    const a = sq(0, 0, 10, 'a', 0);
    const b = sq(20, 0, 10, 'b', 2);
    const { store, c } = await setup([a, b]);
    const off = installColorSolo(c);
    const pattern = store.getState().pattern!;
    toggleColorSolo(c, 2);
    let shown = store.getState().previewPattern!;
    expect(shown).toBeTruthy();
    expect(shown.threads[1].color).toBe(pattern.threads[1].color);
    expect(shown.threads[0].color).not.toBe(pattern.threads[0].color);
    // a commit refreshes the pattern: still solo'd
    await run(c, c.updateObjects([b.id], (o) => ({ ...o, name: 'B' }), 'rename'));
    shown = store.getState().previewPattern!;
    expect(shown).toBeTruthy();
    expect(shown.threads[0].color).not.toBe(store.getState().pattern!.threads[0].color);
    // hide: the other block's stitches become zero-length jumps; command count unchanged
    toggleColorSolo(c, 2, true);
    shown = store.getState().previewPattern!;
    const dec = decodeBuffer(shown.buffer);
    const orig = decodeBuffer(store.getState().pattern!.buffer);
    expect(dec.count).toBe(orig.count);
    for (let i = 0; i < dec.count; i++) if (dec.block[i] === 0) expect(dec.kind[i]).not.toBe(CMD_STITCH);
    expect([...dec.kind].filter((k, i) => k === CMD_STITCH && dec.block[i] === 1).length).toBeGreaterThan(0);
    toggleColorSolo(c, 2, true);
    expect(store.getState().previewPattern).toBeNull();
    off();
    c.dispose();
  });

  it('rotate to fit: only when the design fits the hoop turned 90°', async () => {
    // 100 x 100 hoop; a 60 x 110 design fits only when turned
    const tall = makePathObject(rectanglePath({ x: -30, y: -55 }, { x: 30, y: 55 }), 0, 'Tall');
    const { engine, store, c } = await setup([tall]);
    await run(c, c.setSettings({ hoop: '100x100', machine: 'generic-vp3' }));
    expect(fitsOnlyRotated(store.getState())).toBe(false); // 110 > 100 either way
    await run(c, c.setSettings({ hoop: '120x115' }));
    expect(fitsOnlyRotated(store.getState())).toBe(false); // fits as is (60 x 110 in 120 x 115)
    const wide = makePathObject(rectanglePath({ x: -50, y: -60 }, { x: 50, y: 60 }), 0, 'Wide');
    await run(c, c.addObjects([wide], 'add'));
    await run(c, c.deleteObjects([tall.id]));
    // 100 x 120 in 120 x 115: only turned
    expect(fitsOnlyRotated(store.getState())).toBe(true);
    await run(c, rotateToFit(c));
    const b = store.getState().bounds[wide.id];
    expect(b.max.x - b.min.x).toBeCloseTo(120, 0);
    expect(fitsOnlyRotated(store.getState())).toBe(false);
    expect(undoLabel(c)).toBe('Rotate to fit');
    expect(engine.mock.getDesign().objects).toHaveLength(1);
    c.dispose();
  });

  it('a pasted image opens the tracing-image / embroidery choice; Kasnak objects win', async () => {
    const { store, c } = await setup([sq(0)]);
    const bytes = new Uint8Array([137, 80, 78, 71, 13, 10, 26, 10]);
    const file = { type: 'image/png', arrayBuffer: async () => bytes.buffer } as unknown as File;
    const data = (text: string) =>
      ({ getData: () => text, items: [{ kind: 'file', type: 'image/png', getAsFile: () => file }], files: [] }) as unknown as DataTransfer;
    expect(imageFromPaste(data(''))).toBe(file);
    expect(imageFromPaste(data('kasnak-objects/v1:{}'))).toBeNull();
    const off = installImagePaste(c);
    const ev = new Event('paste', { bubbles: true, cancelable: true });
    Object.defineProperty(ev, 'clipboardData', { value: data('') });
    document.body.dispatchEvent(ev);
    expect(ev.defaultPrevented).toBe(true);
    await new Promise((r) => setTimeout(r, 0));
    await new Promise((r) => setTimeout(r, 0));
    expect(store.getState().dialog).toMatchObject({ kind: 'imageDrop', name: 'Pasted image.png' });
    off();
    c.dispose();
  });
});

// ----- performance (D-47 responsiveness) ----------------------------------------------------------------

describe('performance', () => {
  it('group widening on 500 objects (50 nested groups) adds well under a millisecond to a selection', async () => {
    const objs = Array.from({ length: 500 }, (_, i) => sq((i % 25) * 12, Math.floor(i / 25) * 12, 10, 'o' + i, i % 5));
    const groups: Group[] = Array.from({ length: 50 }, (_, g) => ({ id: 'g' + g, name: 'G' + g, parent: g % 2 ? 'g' + (g - 1) : null, members: objs.slice(g * 10, g * 10 + 10).map((o) => o.id) }));
    const { store, c } = await setup(objs, { groups });
    const d = store.getState().design!;
    const ids = objs.map((o) => o.id);
    // cold: the first call builds the per-design group index
    let t = performance.now();
    expandToUnits(d, [ids[123]], null);
    const cold = performance.now() - t;
    // Median and 95th percentile of 200 clicks (a single GC pause on a loaded machine is not the code).
    const samples: number[] = [];
    for (let k = 0; k < 200; k++) {
      t = performance.now();
      expandToUnits(d, [ids[(k * 37) % 500]], null);
      samples.push(performance.now() - t);
    }
    samples.sort((x, y) => x - y);
    const median = samples[100];
    const p95 = samples[190];
    t = performance.now();
    const all = expandToUnits(d, ids, null);
    const wide = performance.now() - t;
    expect(all).toHaveLength(500);
    t = performance.now();
    const can = canGroup({ ...store.getState(), selection: ids });
    const units = performance.now() - t;
    expect(can).toBe(true); // 25 top-level groups, one unit each
    // the whole controller.select (mock engine outline / stitch calls included) for reference
    t = performance.now();
    c.select(ids);
    const full = performance.now() - t;
    expect(store.getState().selection).toHaveLength(500);
    // eslint-disable-next-line no-console
    console.info(
      '[perf] 500 objects / 50 groups: index build ' + cold.toFixed(2) + ' ms · widen one click median ' + median.toFixed(3) + ' ms, p95 ' + p95.toFixed(3) + ' ms · widen 500 ' + wide.toFixed(2) +
        ' ms · units of 500 ' + units.toFixed(2) + ' ms · full select() on the mock engine ' + full.toFixed(1) + ' ms',
    );
    // Budgets with head-room for a loaded CI machine (the whole suite runs in parallel); the
    // D-47 bar is "no main-thread task > 50 ms" — typical values are ~100× below these.
    expect(cold).toBeLessThan(25);
    expect(median).toBeLessThan(1);
    expect(p95).toBeLessThan(8);
    expect(wide).toBeLessThan(25);
    expect(units).toBeLessThan(25);
    c.dispose();
  });

  it('colour solo of a 50k-stitch pattern takes well under 50 ms', async () => {
    const { store, c } = await setup([sq(0, 0, 10, 'a', 0), sq(20, 0, 10, 'b', 2)]);
    const { soloPattern } = await import('./threads');
    const n = 50_000;
    const buf = new ArrayBuffer(n * 12);
    const v = new DataView(buf);
    for (let i = 0; i < n; i++) {
      v.setFloat32(i * 12, i % 100, true);
      v.setFloat32(i * 12 + 4, Math.floor(i / 100), true);
      v.setUint32(i * 12 + 8, ((i < n / 2 ? 0 : 1) << 8) | 0, true);
    }
    const pattern = { revision: 1, buffer: buf, threads: [store.getState().design!.palette[0], store.getState().design!.palette[2]] };
    const t0 = performance.now();
    soloPattern(pattern, store.getState().design!.palette, { thread: 2, hide: true }, '#ffffff');
    const hide = performance.now() - t0;
    const t1 = performance.now();
    soloPattern(pattern, store.getState().design!.palette, { thread: 2, hide: false }, '#ffffff');
    const dim = performance.now() - t1;
    // eslint-disable-next-line no-console
    console.info(`[perf] solo 50k stitches: hide ${hide.toFixed(2)} ms · dim ${dim.toFixed(3)} ms`);
    expect(hide).toBeLessThan(50);
    expect(dim).toBeLessThan(5);
    c.dispose();
  });
});

void ellipsePath;
void selectGroup;
