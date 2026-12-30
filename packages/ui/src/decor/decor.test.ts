// ui-decor (K5): logic and controller-level tests against the mock engine — linked copies (AR-18 …
// AR-20, D-59), motifs (OS-09, FS-10, FS-11, D-60), patterned fills (FS-05 … FS-09), blends (FS-18),
// branching / redwork (SQ-09, SQ-10), pins and split at the needle (SM-03, SM-04), appliqués
// (AP-06, AP-07), lace (SP-02), styles (CU-07), report options and the registry.

import { describe, expect, it } from 'vitest';
import { defaultStitch, type Design, type KObject, type Path, type StitchKind } from '@kasnak/engine-api';
import { createI18n } from '../i18n';
import { en } from '../i18n/en';
import { tr } from '../i18n/tr';
import { createMockEngine, type MockEngineOptions } from '../testing/mockEngine';
import { Controller, SETTINGS } from '../store/controller';
import { createAppStore } from '../store/store';
import { makePathObject, withWorldTransform } from '../lib/objects';
import { rectanglePath } from '../lib/shapes';
import { translation, rotation, multiply } from '../lib/geometry';
import { CMD_STOP, CMD_TRIM, decodeBuffer } from '../lib/stitchBuffer';
import { displayLabel } from '../app/labels';
import { createActions } from '../app/actions';
import { buildReportRequest } from '../production/reports';
import { REPORT_SECTIONS, sanitizeReportSettings } from '../production/state';
import { reportKindsFor, shownSections } from '../production/ReportDialog';
import { whyKeys } from '../production/warnings';
import { fixesFor } from '../shell/fixes';
import { copyCount, linkOf, linkPlacements, nearlyEqual, NIL_ID, sourceAnchor, syncLinks, turnAngle } from './linkGeometry';
import { buildSetLinkKind, createLinks, defaultLinkKind, removeCopies, setLinkKind, unlinkLinks, withLinkFollowers, wreathCountAt, wreathPoint } from './links';
import { asPattern, BUILTIN_MOTIF_IDS, BUILTIN_PATTERN_IDS, builtinEntries, ensureMotifInDesign, loadBuiltinMotifs, makeMotifFromSelection, pickerEntries, previewPathData, usedMotifIds } from './motifs';
import { addGuideCurve, addStamp, blendProfiles, blendThread, blendTwoColours, coverageAt, isDecorFill, radialAt, setRadial, setTexture, stampSelection, toWorld } from './fills';
import { branchOf, branchSelection, removeBranching } from './branches';
import { addPin, movePin, needleTarget, pinAtNeedle, removePin, splitAtNeedle } from './pins';
import { batchAppliques, setFabric, withFabric } from './applique';
import { setLace } from './lace';
import { applyStyle, applyStyleTo, deleteStyle, isStarter, renameStyle, saveStyle, setShared, STARTER_STYLES, styleRows, toggleFavourite } from './styles';
import { decorStore, sanitizeDecorPrefs, setDecorPrefs, DECOR_SETTING } from './state';
import { createDecorActions } from './actions';
import { decorNewStitch } from './install';
import { mockBuiltinMotifs, mockPinnedRuns } from '../testing/mockDecor';
import { createTool, type CanvasPointer, type Tool, type ToolContext } from '../tools';
import { worldToScreen } from '../lib/view';

const sq = (x0: number, y0: number, x1: number, y1: number, thread = 0, name = 'Square', stitch?: StitchKind): KObject => makePathObject(rectanglePath({ x: x0, y: y0 }, { x: x1, y: y1 }), thread, name, stitch);
const runLine = (pts: [number, number][], name = 'Line'): KObject =>
  makePathObject({ subpaths: [{ closed: false, nodes: pts.map(([x, y]) => ({ p: { x, y }, kind: 'corner' as const })) }] }, 0, name, defaultStitch('run'));

function baseDesign(objects: KObject[]): Design {
  const base = createMockEngine().mock.getDesign();
  return { ...base, objects };
}

async function setup(objects: KObject[] = [sq(10, -5, 20, 5, 0, 'Leaf')], opts: MockEngineOptions = {}) {
  const engine = createMockEngine({ ...opts, design: opts.design ?? baseDesign(objects), settings: { [SETTINGS.firstRun]: true, ...(opts.settings ?? {}) } });
  const store = createAppStore();
  const c = new Controller(engine, store, createI18n('en'));
  await c.init();
  await c.settled();
  const settle = async () => {
    await c.settled();
    await c.settled();
  };
  return { engine, store, c, settle, d: () => engine.mock.getDesign() };
}

const undo = (c: Controller) => displayLabel(c.t, c.store.getState().doc.undoLabel);
const close = (a: { x: number; y: number }, b: { x: number; y: number }) => Math.hypot(a.x - b.x, a.y - b.y) < 1e-6;

// ----- linked copies -----------------------------------------------------------------------------

describe('linked copies: geometry like the engine (D-59)', () => {
  it('mirror, wreath, kaleidoscope and array placements', () => {
    const s = sq(10, -2, 16, 2);
    const apply = (m: number[], p: { x: number; y: number }) => ({ x: m[0] * p.x + m[2] * p.y + m[4], y: m[1] * p.x + m[3] * p.y + m[5] });
    const h = linkPlacements({ type: 'mirror', axis: 'horizontal', centre: { x: 0, y: 0 } }, s);
    expect(h).toHaveLength(1);
    expect(close(apply(h[0], { x: 13, y: 1 }), { x: -13, y: 1 })).toBe(true);
    const both = linkPlacements({ type: 'mirror', axis: 'both', centre: { x: 1, y: 1 } }, s);
    expect(both).toHaveLength(3);
    expect(close(apply(both[2], { x: 3, y: 4 }), { x: -1, y: -2 })).toBe(true);
    const w = linkPlacements({ type: 'wreath', count: 4, centre: { x: 0, y: 0 } }, s);
    expect(w).toHaveLength(3);
    // a quarter turn clockwise on screen: +x goes to +y
    expect(close(apply(w[0], { x: 13, y: 0 }), { x: 0, y: 13 })).toBe(true);
    const k = linkPlacements({ type: 'wreath', count: 4, centre: { x: 0, y: 0 }, kaleidoscope: true }, s);
    expect(close(apply(k[0], { x: 13, y: 1 }), { x: 1, y: 13 })).toBe(true);
    const a = linkPlacements({ type: 'array', rows: 2, cols: 3, dx: 10, dy: 5 }, s);
    expect(a).toHaveLength(5);
    expect(close(apply(a[4], { x: 0, y: 0 }), { x: 20, y: 5 })).toBe(true);
    expect(copyCount({ type: 'array', rows: 2, cols: 3, dx: 1, dy: 1 })).toBe(5);
    expect(sourceAnchor(s)).toEqual({ x: 13, y: 0 });
  });

  it('copies turn and mirror their stitch direction; sync prunes deleted objects', () => {
    const s: KObject = { ...sq(10, -2, 16, 2, 1), stitch: { ...defaultStitch('fill'), angle_deg: 30 } as StitchKind, pins: [{ at: { x: 12, y: 0 }, kind: 'trim' }] };
    const c1: KObject = { ...sq(0, 0, 1, 1, 3, 'copy'), connector: 'trim' };
    const c2 = sq(0, 0, 1, 1, 3);
    const d = baseDesign([s, c1, c2]);
    d.palette = [...d.palette, ...d.palette];
    d.links = [{ id: 'l', source: s.id, copies: [c1.id, c2.id], kind: { type: 'mirror', axis: 'both', centre: { x: 0, y: 0 } } }];
    syncLinks(d);
    const a = d.objects[1];
    expect(a.name).toBe('copy');
    expect(a.connector).toBe('trim');
    expect(a.thread).toBe(1);
    expect(a.pins?.[0].at).toEqual({ x: -12, y: 0 });
    expect(a.stitch.type === 'fill' && ((a.stitch.angle_deg - 150) % 180 === 0 || Math.abs(Math.abs(a.stitch.angle_deg) - 150) < 1e-9)).toBe(true);
    expect(turnAngle(30, [-1, 0, 0, 1, 0, 0])).toBeCloseTo(150);
    // copy deleted: its slot becomes nil, the other keeps its place
    d.objects = d.objects.filter((o) => o.id !== c1.id);
    syncLinks(d);
    expect(d.links![0].copies).toEqual([NIL_ID, c2.id]);
    // source deleted: the link goes, the copy stays
    d.objects = d.objects.filter((o) => o.id !== s.id);
    syncLinks(d);
    expect(d.links).toEqual([]);
    expect(nearlyEqual({ a: 1, b: [] }, { a: 1 + 1e-9 })).toBe(true);
  });

  it('wreath count knob and placement helpers', () => {
    const p = wreathPoint({ x: 0, y: 0 }, { x: 10, y: 0 }, 1, 4);
    expect(p.x).toBeCloseTo(0);
    expect(p.y).toBeCloseTo(10);
    expect(wreathCountAt({ x: 0, y: 0 }, { x: 10, y: 0 }, { x: 0, y: 10 })).toBe(4);
    expect(wreathCountAt({ x: 0, y: 0 }, { x: 10, y: 0 }, { x: 10, y: 1 })).toBe(63);
    expect(wreathCountAt({ x: 0, y: 0 }, { x: 10, y: 0 }, { x: 10, y: 0.05 })).toBe(72);
    expect(defaultLinkKind('mirror', { min: { x: 5, y: -5 }, max: { x: 20, y: 5 } })).toMatchObject({ axis: 'horizontal', centre: { x: 0 } });
    expect(defaultLinkKind('mirror', { min: { x: -5, y: -5 }, max: { x: 20, y: 5 } })).toMatchObject({ centre: { x: 20, y: 5 } });
    // "Both" makes three copies, and none of them lies on the shape
    const above = { min: { x: 5, y: -30 }, max: { x: 20, y: -10 } };
    expect(defaultLinkKind('mirror', above)).toMatchObject({ centre: { x: 0, y: 0 } });
    expect(defaultLinkKind('array', { min: { x: 0, y: 0 }, max: { x: 20, y: 10 } })).toEqual({ type: 'array', rows: 2, cols: 2, dx: 25, dy: 15 });
  });
});

describe('linked copies in the app (AR-18 … AR-20)', () => {
  it('mirror symmetry: one step, the source drives the copy, unlink keeps it', async () => {
    const { c, d, settle, engine } = await setup();
    const src = d().objects[0];
    c.select([src.id]);
    expect(await createLinks(c, 'mirror')).toBe(true);
    await settle();
    expect(d().objects).toHaveLength(2);
    expect(d().links).toHaveLength(1);
    expect(undo(c)).toBe('Mirror symmetry');
    const copy = d().objects[1];
    expect(linkOf(d(), copy.id)?.role).toBe('copy');
    // ui-fixes (owner report 2026-10-26): only the source stays selected (its settings show at once)
    expect(c.store.getState().selection).toEqual([src.id]);
    // drawn right of the hoop centre: mirrored across x = 0
    expect(c.store.getState().bounds[copy.id]!.max.x).toBeLessThanOrEqual(-9.9);
    // edit the source: the copy follows in the same step
    await c.updateObjects([src.id], (o) => withWorldTransform(o, translation(5, 0)), 'move');
    await settle();
    const moved = d().objects[1];
    expect(c.store.getState().bounds[moved.id]!.max.x).toBeLessThanOrEqual(-14.9);
    await c.undo();
    await settle();
    expect(c.store.getState().bounds[d().objects[1].id]!.max.x).toBeGreaterThan(-14.9);
    // unlink: the copy stays where it is
    await unlinkLinks(c, [d().links![0].id]);
    await settle();
    expect(d().links).toEqual([]);
    expect(d().objects).toHaveLength(2);
    expect(engine.mock.calls.filter((x) => x === 'apply').length).toBeGreaterThan(2);
  });

  it('changing the kind / count adds or removes copies in one step', async () => {
    const { c, d, settle } = await setup();
    c.select([d().objects[0].id]);
    await createLinks(c, 'wreath');
    await settle();
    expect(d().objects).toHaveLength(6);
    const link = d().links![0];
    await setLinkKind(c, link.id, { type: 'wreath', count: 8, centre: { x: 0, y: 0 }, kaleidoscope: true });
    await settle();
    expect(d().objects).toHaveLength(8);
    expect(d().links![0].copies).toHaveLength(7);
    await setLinkKind(c, link.id, { type: 'array', rows: 1, cols: 2, dx: 15, dy: 0 });
    await settle();
    expect(d().objects).toHaveLength(2);
    await c.undo();
    await settle();
    expect(d().objects).toHaveLength(8);
    expect(buildSetLinkKind(c, d(), link.id, d().links![0].kind)).toBeNull();
    await removeCopies(c, link.id);
    await settle();
    expect(d().objects).toHaveLength(1);
    expect(d().links).toEqual([]);
  });

  it('editing a copy alone unlinks it; a new thread only keeps the link (own threads)', async () => {
    const { c, d, settle, store } = await setup();
    c.select([d().objects[0].id]);
    await createLinks(c, 'array');
    await settle();
    const [, c1, c2] = d().objects;
    // recolour one copy: the link stays, copies keep their own threads
    await c.updateObjects([c1.id], (o) => ({ ...o, thread: 1 }), 'thread');
    await settle();
    expect(d().links![0].sync_thread).toBe(false);
    expect(d().objects[1].thread).toBe(1);
    // reshape another copy: that one is unlinked (slot nil), with a toast
    await c.updateObjects([c2.id], (o) => withWorldTransform(o, translation(0, 30)), 'move');
    await settle();
    expect(d().links![0].copies[1]).toBe(NIL_ID);
    expect(store.getState().toasts.some((t) => /no longer follows/.test(t.message))).toBe(true);
    // renaming a copy changes nothing
    await c.updateObjects([c1.id], (o) => ({ ...o, name: 'Corner' }), 'rename');
    await settle();
    expect(d().links![0].copies[0]).toBe(c1.id);
  });

  it('moving the whole mirror pair moves its axis; turning it unlinks', async () => {
    const { c, d, settle } = await setup();
    c.select([d().objects[0].id]);
    await createLinks(c, 'mirror');
    await settle();
    const ids = d().objects.map((o) => o.id);
    await c.updateObjects(ids, (o) => withWorldTransform(o, translation(7, 3)), 'move');
    await settle();
    expect(d().links![0].kind).toMatchObject({ type: 'mirror', centre: { x: 7, y: 8 } });
    await c.updateObjects(ids, (o) => withWorldTransform(o, rotation(30, { x: 7, y: 0 })), 'turn');
    await settle();
    expect(d().links).toEqual([]);
    // the pure helper: no update of copies = no change
    const des = d();
    const cmd = { type: 'batch' as const, label: 'x', commands: [{ type: 'set_palette' as const, palette: des.palette }] };
    expect(withLinkFollowers(des, cmd)).toBe(cmd);
    void multiply;
  });
});

// ----- motifs ------------------------------------------------------------------------------------

describe('motifs (OS-09, FS-10, FS-11, D-60)', () => {
  it('lists built-ins (drawings or fallback ids), the design and my motifs', async () => {
    const lib = mockBuiltinMotifs();
    expect(lib.filter((m) => m.kind === 'motif')).toHaveLength(20);
    expect(lib.filter((m) => m.kind === 'pattern')).toHaveLength(12);
    expect(builtinEntries(null, 'motif').map((e) => e.id)).toEqual(BUILTIN_MOTIF_IDS.map((x) => `builtin:${x}`));
    expect(builtinEntries(null, 'pattern')).toHaveLength(BUILTIN_PATTERN_IDS.length);
    const mine = [{ id: 'm1', name: 'Mine', kind: 'motif' as const, path: lib[0].path }];
    const design = { ...baseDesign([]), motifs: [{ id: 'd1', name: 'Design', kind: 'motif' as const, path: lib[1].path }] };
    const e = pickerEntries(design, mine, lib, 'motif');
    expect(e.slice(0, 2).map((x) => [x.id, x.source])).toEqual([
      ['d1', 'design'],
      ['m1', 'mine'],
    ]);
    expect(previewPathData(lib[0].path, 'motif', 2)).toMatch(/^M/);
    const p = asPattern({ id: 'x', name: 'x', kind: 'motif', path: { subpaths: [{ closed: false, nodes: [{ p: { x: 2, y: -1 }, kind: 'corner' }, { p: { x: 6, y: 1 }, kind: 'corner' }] }] } });
    expect(p.kind).toBe('pattern');
    expect(p.path.subpaths[0].nodes.map((n) => n.p)).toEqual([
      { x: 0, y: 0 },
      { x: 1, y: 0.5 },
    ]);
    const { engine } = await setup();
    expect(await loadBuiltinMotifs(engine)).toHaveLength(32);
    expect(await loadBuiltinMotifs(createMockEngine({ decor: false }))).toBeNull();
  });

  it('makes a motif from a line into the design and My motifs (one step); a mine motif is copied when used', async () => {
    const { c, d, settle, engine } = await setup([runLine([[0, 0], [10, 3], [20, 0]], 'Wave')]);
    c.select([d().objects[0].id]);
    const m = await makeMotifFromSelection(c);
    await settle();
    expect(m).not.toBeNull();
    expect(d().motifs).toHaveLength(1);
    expect(d().motifs![0]).toMatchObject({ name: 'Wave', kind: 'motif' });
    expect(undo(c)).toBe('Make motif');
    expect(decorStore(c).getState().prefs.myMotifs[0].id).toBe(m!.id);
    expect(engine.mock.settings.get(DECOR_SETTING)).toBeTruthy();
    // in a design without it: ensureMotifInDesign adds it
    const other = baseDesign([]);
    expect(ensureMotifInDesign(c, other, m!.id)).toEqual([{ type: 'set_motifs', motifs: [m] }]);
    expect(ensureMotifInDesign(c, other, 'builtin:leaf')).toEqual([]);
    // a pattern is scaled into a tile
    const pat = await makeMotifFromSelection(c, 'pattern');
    await settle();
    expect(pat?.kind).toBe('pattern');
    expect(d().motifs).toHaveLength(2);
    // used ids
    expect([...usedMotifIds({ ...d(), objects: [{ ...d().objects[0], stitch: { ...defaultStitch('motif_run'), motif: m!.id } as StitchKind }] })]).toEqual([m!.id]);
  });

  it('new motif lines get the chosen motif when the design has it', async () => {
    const { c } = await setup();
    setDecorPrefs(c, { newMotifRun: 'builtin:heart', newMotifFill: 'user-x' });
    expect(decorNewStitch(c, defaultStitch('motif_run'))).toMatchObject({ motif: 'builtin:heart' });
    // a motif the design lacks falls back to the default
    expect(decorNewStitch(c, defaultStitch('motif_fill'))).toMatchObject({ motif: 'builtin:flower' });
    c.store.setState({ newLine: 'motif_run' });
    expect(c.newStitch(false)).toMatchObject({ type: 'motif_run', motif: 'builtin:heart' });
    c.store.setState({ newFill: 'lattice' });
    expect(c.newStitch(true)).toMatchObject({ type: 'open_fill', pattern: 'lattice' });
  });
});

// ----- fills ---------------------------------------------------------------------------------------

describe('patterned and shaped fills (FS-05 … FS-09, FS-18)', () => {
  it('radial centre in shape coordinates; guide curves at most two; texture; one step each', async () => {
    const fill: KObject = { ...sq(0, 0, 20, 10, 0, 'Fill', defaultStitch('fill')), transform: [1, 0, 0, 1, 5, 0] };
    const { c, d, settle } = await setup([fill]);
    const id = d().objects[0].id;
    await setRadial(c, [id], true);
    await settle();
    const f1 = d().objects[0].stitch;
    expect(f1.type === 'fill' && f1.radial_centre).toEqual({ x: 10, y: 5 });
    expect(undo(c)).toBe('Radial fill');
    const moved = radialAt(d().objects[0], { x: 9, y: 2 });
    expect(moved.stitch.type === 'fill' && moved.stitch.radial_centre).toEqual({ x: 4, y: 2 });
    expect(toWorld(moved, { x: 4, y: 2 })).toEqual({ x: 9, y: 2 });
    await setRadial(c, [id], false);
    await settle();
    expect('radial_centre' in d().objects[0].stitch).toBe(false);
    // guide curves
    const curve: Path = { subpaths: [{ closed: false, nodes: [{ p: { x: 5, y: 0 }, kind: 'corner' }, { p: { x: 25, y: 10 }, kind: 'corner' }] }] };
    let o = d().objects[0];
    for (let i = 0; i < 3; i++) {
      const r = addGuideCurve(o, curve);
      o = r.obj;
      expect(r.replaced).toBe(i === 2);
    }
    expect(o.stitch.type === 'fill' && o.stitch.guide_curves).toHaveLength(2);
    expect(o.stitch.type === 'fill' && o.stitch.guide_curves![0].subpaths[0].nodes[0].p).toEqual({ x: 0, y: 0 });
    await setTexture(c, [id], { pattern: 'builtin:brick', scale: 6, angle_deg: 15 });
    await settle();
    expect(d().objects[0].stitch).toMatchObject({ texture: { pattern: 'builtin:brick', scale: 6, angle_deg: 15 } });
    await setTexture(c, [id], null);
    await settle();
    expect('texture' in d().objects[0].stitch).toBe(false);
    expect(isDecorFill(d().objects[0])).toBe(true);
  });

  it('stamps: the shape is pressed into the fill and removed (one step)', async () => {
    const fill = sq(0, 0, 40, 40, 0, 'Back', defaultStitch('fill'));
    const heart = sq(10, 10, 20, 20, 1, 'Heart', defaultStitch('fill'));
    const { c, d, settle } = await setup([fill, heart]);
    c.select([fill.id, heart.id]);
    // the selection's last fill is the target: select the shape first
    c.select([heart.id, fill.id]);
    expect(await stampSelection(c)).toBe(true);
    await settle();
    expect(d().objects).toHaveLength(1);
    const st = d().objects[0].stitch;
    expect(st.type === 'fill' && st.stamps).toHaveLength(1);
    expect(undo(c)).toBe('Stamp');
    expect(addStamp(fill, rectanglePath({ x: 0, y: 0 }, { x: 1, y: 1 })).stitch).toMatchObject({ stamps: [expect.anything()] });
  });

  it('two-colour blend: a complementary layer in another thread right after (one step)', async () => {
    const { c, d, settle } = await setup([sq(0, 0, 30, 20, 0, 'Sky', defaultStitch('fill'))]);
    c.select([d().objects[0].id]);
    const id = await blendTwoColours(c);
    await settle();
    expect(d().objects).toHaveLength(2);
    expect(d().objects[1].id).toBe(id);
    expect(d().objects[1].thread).not.toBe(d().objects[0].thread);
    const a = d().objects[0].stitch;
    const b = d().objects[1].stitch;
    expect(a.type === 'fill' && b.type === 'fill').toBe(true);
    if (a.type === 'fill' && b.type === 'fill') {
      for (const t of [0, 0.25, 0.5, 0.75, 1]) expect(Math.abs(coverageAt(a.density_profile, t) + coverageAt(b.density_profile, t) - 1.25)).toBeLessThan(0.1);
      expect(coverageAt(a.density_profile, 0)).toBeCloseTo(1);
      expect(coverageAt(b.density_profile, 1)).toBeCloseTo(1);
    }
    expect(undo(c)).toBe('Blend two colours');
    expect(c.store.getState().selection).toEqual([id]);
    expect(blendProfiles(null).base.stops).toHaveLength(4);
    // one-thread palette: a new lighter / darker thread is added
    const r = blendThread([{ color: '#202020', name: 'Black' }], 0, 0);
    expect(r.thread).toBe(1);
    expect(r.palette).toHaveLength(2);
  });
});

// ----- branching, pins, split -----------------------------------------------------------------------

describe('branching and redwork (SQ-09, SQ-10)', () => {
  it('branch selected, redwork needs running lines, remove branching', async () => {
    const lines = [runLine([[0, 0], [10, 0]], 'A'), runLine([[10, 0], [10, 10]], 'B'), sq(30, 0, 40, 10, 0, 'Box', defaultStitch('fill'))];
    const { c, d, settle, store } = await setup(lines);
    const ids = d().objects.map((o) => o.id);
    c.select([ids[2]]);
    expect(await branchSelection(c, false)).toBe(false);
    expect(await branchSelection(c, true)).toBe(false);
    expect(store.getState().toasts.at(-1)?.message).toMatch(/Redwork/);
    c.select(ids);
    expect(await branchSelection(c, false)).toBe(true);
    await settle();
    expect(d().branches).toHaveLength(1);
    expect(branchOf(d(), ids[1])?.n).toBe(1);
    c.select(ids.slice(0, 2));
    expect(await branchSelection(c, true)).toBe(true);
    await settle();
    // the two lines moved to a redwork unit; the box alone is no longer a unit
    expect(d().branches).toEqual([expect.objectContaining({ members: ids.slice(0, 2), redwork: true })]);
    expect(undo(c)).toBe('Redwork route');
    await removeBranching(c, [ids[0], ids[1]]);
    await settle();
    expect(d().branches).toEqual([]);
  });
});

describe('pins and split at the needle (SM-03, SM-04)', () => {
  it('adds, moves and removes pins; pins move with the object', async () => {
    const { c, d, settle } = await setup([sq(0, 0, 20, 10, 0, 'Fill', defaultStitch('fill'))]);
    const id = d().objects[0].id;
    await addPin(c, id, { x: 5, y: 5 }, 'trim');
    await settle();
    expect(d().objects[0].pins).toEqual([{ at: { x: 5, y: 5 }, kind: 'trim' }]);
    expect(undo(c)).toBe('Insert trim');
    await movePin(c, id, 0, { x: 6, y: 4 });
    await settle();
    expect(d().objects[0].pins![0].at).toEqual({ x: 6, y: 4 });
    expect(withWorldTransform(d().objects[0], translation(10, 0)).pins![0].at).toEqual({ x: 16, y: 4 });
    // the mock plans a trim there
    const trims = () => {
      const p = c.store.getState().pattern!;
      const dec = decodeBuffer(p.buffer);
      let n = 0;
      for (let i = 0; i < dec.count; i++) if (dec.kind[i] === CMD_TRIM) n++;
      return n;
    };
    expect(trims()).toBeGreaterThan(0);
    await removePin(c, id, 0);
    await settle();
    expect(d().objects[0].pins).toBeUndefined();
    const runs = mockPinnedRuns({ ...d().objects[0], pins: [{ at: { x: 2, y: 0 }, kind: 'stop' }] }, [[{ x: 0, y: 0 }, { x: 2, y: 0 }, { x: 4, y: 0 }]]);
    expect(runs.runs).toHaveLength(2);
    expect(runs.after.get(0)).toBe('stop');
  });

  it('simulator: stop and trim at the needle, split there (engine), one step each', async () => {
    const { c, d, settle } = await setup([sq(0, 0, 30, 10, 0, 'Band', defaultStitch('fill')), runLine([[0, 20], [30, 20]], 'Line')]);
    c.openSimulator(true);
    await c.loadSimObjects();
    await settle();
    const data = c.simData()!;
    c.simSeek(Math.floor(data.decoded.count / 4));
    const target = needleTarget(c);
    expect(target?.id).toBe(d().objects[0].id);
    expect(await pinAtNeedle(c, 'stop')).toBe(true);
    await settle();
    expect(d().objects[0].pins?.[0].kind).toBe('stop');
    const dec = decodeBuffer(c.store.getState().pattern!.buffer);
    let stops = 0;
    for (let i = 0; i < dec.count; i++) if (dec.kind[i] === CMD_STOP) stops++;
    expect(stops).toBe(1);
    expect(undo(c)).toBe('Insert stop');
    // split the line at the needle
    const lineStart = c.store.getState().simObjectStarts.find((r) => r.id === d().objects[1].id)!.start;
    c.simSeek(lineStart + 6);
    expect(await splitAtNeedle(c)).toBe(true);
    await settle();
    expect(d().objects).toHaveLength(3);
    expect(d().objects[2].name).toBe('Line (2)');
    expect(undo(c)).toBe('Split object');
    c.openSimulator(false);
    expect(await pinAtNeedle(c, 'trim')).toBe(false);
  });
});

// ----- appliqués ----------------------------------------------------------------------------------

describe('appliqués (AP-06, AP-07)', () => {
  it('batches overlapping appliqués into one unit (engine, one step) and keeps their fabric', async () => {
    const a = sq(0, 0, 30, 30, 0, 'A', defaultStitch('applique'));
    const b = sq(15, 15, 45, 45, 1, 'B', defaultStitch('applique'));
    const { c, d, settle } = await setup([a, b]);
    c.select([a.id]);
    expect(await batchAppliques(c)).toBe(false);
    c.select([a.id, b.id]);
    expect(await batchAppliques(c)).toBe(true);
    await settle();
    expect(d().branches?.[0].members).toEqual([a.id, b.id]);
    expect(undo(c)).toBe('Batch appliqués');
    await setFabric(c, [a.id], { color: '#c8102e', name: 'Red felt' });
    await settle();
    expect(d().objects[0].stitch).toMatchObject({ fabric: { color: '#c8102e', image: null, name: 'Red felt' } });
    expect(undo(c)).toBe('Appliqué fabric');
    await setFabric(c, [a.id], null);
    await settle();
    expect('fabric' in d().objects[0].stitch).toBe(false);
    expect(withFabric(d().objects[0], { color: null, image: null, name: ' ' }).stitch).not.toHaveProperty('fabric');
  });
});

// ----- lace ----------------------------------------------------------------------------------------

describe('free-standing lace (SP-02)', () => {
  it('lace mode: setting, lattice for new fills, checks with Why? and fixes', async () => {
    const { c, d, settle, store } = await setup([sq(0, 0, 20, 20, 0, 'Petal', defaultStitch('fill')), sq(50, 50, 60, 60, 0, 'Dot', defaultStitch('fill'))]);
    store.setState({ newFill: 'satin' });
    expect(await setLace(c, true)).toBe(true);
    await settle();
    expect(d().settings.lace).toBe(true);
    expect(store.getState().newFill).toBe('lattice');
    expect(undo(c)).toBe('Free-standing lace on');
    const codes = store.getState().warnings.map((w) => w.code);
    expect(codes).toContain('lace_one_direction');
    expect(codes).toContain('lace_island');
    for (const code of ['lace_island', 'lace_one_direction']) expect(whyKeys(code).why).toBe(`prod.why.${code}.why`);
    // fixes: a crossing underlay at the reported point
    const w = store.getState().warnings.find((x) => x.code === 'lace_one_direction')!;
    const fixes = fixesFor(c, w, store.getState().warnings);
    expect(fixes.map((f) => f.id)).toEqual(['laceCrossing', 'laceLattice', 'show']);
    await fixes[0].run();
    await settle();
    expect(d().objects.some((o) => o.underlay.mode === 'manual')).toBe(true);
    await setLace(c, false);
    await settle();
    expect(store.getState().newFill).toBe('satin');
  });
});

// ----- styles ---------------------------------------------------------------------------------------

describe('named styles (CU-07)', () => {
  it('starter styles fit by stitch type and keep shape-bound values', async () => {
    const satinLine: KObject = { ...runLine([[0, 0], [20, 0]], 'S'), stitch: { ...defaultStitch('satin'), width: 5 } as StitchKind };
    const small = STARTER_STYLES.find((s) => s.id === 'starter:small_lettering_satin')!;
    const styled = applyStyleTo(satinLine, small, true);
    expect(styled.stitch).toMatchObject({ type: 'satin', width: 5, spacing: 0.38 });
    expect(styled.underlay.mode).toBe('manual');
    const towel = STARTER_STYLES.find((s) => s.id === 'starter:towel_fill')!;
    const fill: KObject = { ...sq(0, 0, 10, 10, 0, 'F', { ...defaultStitch('fill'), angle_deg: 120, radial_centre: { x: 1, y: 1 } } as StitchKind) };
    expect(applyStyleTo(fill, towel, true).stitch).toMatchObject({ angle_deg: 120, radial_centre: { x: 1, y: 1 }, spacing: 0.36 });
    // an open line cannot take a fill style
    expect(applyStyleTo(satinLine, towel, true)).toBe(satinLine);
    expect(isStarter(towel.id)).toBe(true);
  });

  it('save, apply (one step), favourite, rename, share with the design, delete', async () => {
    const { c, d, settle, engine } = await setup([sq(0, 0, 20, 20, 0, 'A', { ...defaultStitch('fill'), spacing: 0.55 } as StitchKind), sq(30, 0, 50, 20, 0, 'B', defaultStitch('fill'))]);
    const [a, b] = d().objects;
    const st = saveStyle(c, a, ' Airy ');
    expect(st?.name).toBe('Airy');
    expect((engine.mock.settings.get(DECOR_SETTING) as { styles: unknown[] }).styles).toHaveLength(1);
    c.select([b.id]);
    expect(await applyStyle(c, st!)).toBe(1);
    await settle();
    expect(d().objects[1].stitch).toMatchObject({ spacing: 0.55 });
    expect(undo(c)).toBe('Apply style “Airy”');
    toggleFavourite(c, st!.id);
    expect(styleRows(c, d())[0].style.id).toBe(st!.id);
    await setShared(c, st!, true);
    await settle();
    expect(d().styles?.map((s) => s.id)).toEqual([st!.id]);
    await renameStyle(c, st!.id, 'Airy fill');
    await settle();
    expect(d().styles?.[0].name).toBe('Airy fill');
    deleteStyle(c, st!.id);
    // still in the design (shared): listed as the design's
    expect(styleRows(c, d()).find((r) => r.style.id === st!.id)?.source).toBe('design');
    deleteStyle(c, 'starter:bold_outline');
    expect(styleRows(c, d()).some((r) => r.style.id === 'starter:bold_outline')).toBe(false);
  });

  it('sanitises stored preferences', () => {
    const p = sanitizeDecorPrefs({ styles: [{ id: 'x', name: 'X', stitch: { type: 'fill', spacing: 0.4 } }, { id: 'x', name: 'dup', stitch: { type: 'fill' } }, { id: 'y', name: '', stitch: { type: 'fill' } }, { id: 'z', name: 'Z', stitch: { type: 'bogus' } }], favourites: ['x', 3], myMotifs: [{ id: 'builtin:leaf' }, { id: 'm', name: 'M', path: { subpaths: [{ closed: false, nodes: [{ p: { x: 0, y: 0 } }, { p: { x: 1, y: 0 } }] }] } }], lacePrevFill: 'nope' });
    expect(p.styles.map((s) => s.id)).toEqual(['x']);
    expect(p.favourites).toEqual(['x']);
    expect(p.myMotifs.map((m) => m.id)).toEqual(['m']);
    expect(p.lacePrevFill).toBeNull();
    expect(sanitizeDecorPrefs(null).newMotifRun).toBe('builtin:leaf');
  });
});

// ----- reports, registry, strings ------------------------------------------------------------------

describe('Print / PDF: hooping order sheet, name list and guides', () => {
  it('older saved settings without the new kind / sections fall back to the defaults', () => {
    const s = sanitizeReportSettings({ company: 'A', sections: { worksheet: { colors: false } } });
    expect(s.sections.hoopings).toEqual({ picture: true, colors: true, hoop: true, notes: true, guides: true });
    expect(s.sections.worksheet).toMatchObject({ colors: false, roster: true, guides: true });
    expect(sanitizeReportSettings({ sections: { hoopings: { guides: false, roster: 'x' } } }).sections.hoopings.guides).toBe(false);
    expect(REPORT_SECTIONS.worksheet).toContain('roster');
  });

  it('offers the hooping kind with hoopings and the sections that apply', async () => {
    const plain = baseDesign([sq(0, 0, 10, 10)]);
    expect(reportKindsFor(plain)).toEqual(['worksheet', 'approval', 'placement']);
    const withHoopings = { ...plain, hoopings: [{ id: 'h', name: '', hoop: { id: 'x', name: 'x', width: 100, height: 100 }, center: { x: 0, y: 0 }, rotation_deg: 0 }] };
    expect(reportKindsFor(withHoopings)).toContain('hoopings');
    expect(shownSections('worksheet', plain)).not.toContain('roster');
    expect(shownSections('worksheet', { ...plain, roster: { columns: ['name'], rows: [['Ali']] }, objects: [{ ...plain.objects[0], guide: true }] })).toEqual(expect.arrayContaining(['roster', 'guides']));
    const { c } = await setup();
    const req = buildReportRequest(c, { kind: 'hoopings', colorway: null });
    expect(req.sections).toEqual({ picture: true, colors: true, hoop: true, notes: true, guides: true });
  });
});

describe('registry and strings', () => {
  it('registers every decor action once with a label in English and Turkish, without shortcut clashes', async () => {
    const { c } = await setup();
    const mine = createDecorActions(c);
    const ids = mine.map((a) => a.id);
    expect(new Set(ids).size).toBe(ids.length);
    const get = (o: unknown, key: string) => key.split('.').reduce<unknown>((v, k) => (v as Record<string, unknown> | undefined)?.[k], o);
    for (const a of mine) {
      expect(typeof get(en, a.label), a.id).toBe('string');
      expect(typeof get(tr, a.label), a.id).toBe('string');
    }
    const all = createActions(c);
    const myIds = new Set(ids);
    for (const a of mine)
      for (const k of a.keys ?? []) {
        const other = all.find((x) => !myIds.has(x.id) && x.keys?.includes(k));
        expect(other?.id, `${k}: ${a.id}`).toBeUndefined();
        expect(mine.filter((x) => x.keys?.includes(k)), k).toHaveLength(1);
      }
    for (const id of ['arrange.mirrorSymmetry', 'arrange.wreath', 'arrange.array', 'arrange.branch', 'arrange.redwork', 'tool.guideCurves', 'tool.splitLines', 'tool.stamp', 'edit.blendColours', 'view.simTrim']) expect(all.some((a) => a.id === id), id).toBe(true);
    // web lite: no motif making without advanced stitches
    const web = await setup(undefined, { platform: 'web' });
    expect(createDecorActions(web.c).some((a) => a.id === 'edit.makeMotif' && a.available !== false)).toBe(false);
  });
});

// ----- tools (FS-06, FS-08, FS-09) -------------------------------------------------------------------

describe('decorative tools', () => {
  async function toolSetup(objects: KObject[]) {
    const s = await setup(objects);
    s.store.setState({ viewport: { width: 800, height: 600 } });
    s.c.setView({ centerX: 0, centerY: 0, zoom: 4 });
    const ctx: ToolContext = {
      controller: s.c,
      store: s.store,
      t: s.c.t,
      state: () => s.store.getState(),
      px: (n) => n / s.store.getState().view.zoom,
      toScreen: (p) => worldToScreen(s.store.getState().view, s.store.getState().viewport, p),
    };
    const at = (x: number, y: number, extra: Partial<CanvasPointer> = {}): CanvasPointer => ({ world: { x, y }, screen: ctx.toScreen({ x, y }), button: 0, buttons: 1, shift: false, alt: false, mod: false, ...extra });
    const stroke = (tool: Tool, pts: [number, number][], extra: Partial<CanvasPointer> = {}) => {
      tool.down!(at(pts[0][0], pts[0][1], extra));
      for (const [x, y] of pts.slice(1)) tool.move!(at(x, y, extra));
      const last = pts[pts.length - 1];
      tool.up!(at(last[0], last[1], { ...extra, buttons: 0 }));
    };
    return { ...s, ctx, at, stroke };
  }
  const curve: [number, number][] = Array.from({ length: 12 }, (_, i) => [i * 3, Math.sin(i / 2) * 5]);

  it('guide curves: draw (live preview, one step), at most two, Delete removes the chosen one', async () => {
    const { c, d, settle, ctx, stroke, engine, at } = await toolSetup([sq(-5, -15, 40, 15, 0, 'Sky', defaultStitch('fill'))]);
    c.select([d().objects[0].id]);
    const tool = createTool('guideCurves', ctx);
    tool.activate?.();
    expect(tool.hint()).toBe('decor.hints.guideCurves');
    const previews = engine.mock.calls.filter((x) => x === 'previewPattern').length;
    stroke(tool, curve);
    await settle();
    expect(engine.mock.calls.filter((x) => x === 'previewPattern').length).toBeGreaterThan(previews);
    const g = () => (d().objects[0].stitch.type === 'fill' ? (d().objects[0].stitch as { guide_curves?: Path[] }).guide_curves ?? [] : []);
    expect(g()).toHaveLength(1);
    expect(undo(c)).toBe('Add guide curve');
    stroke(tool, curve.map(([x, y]) => [x, y + 8]));
    await settle();
    stroke(tool, curve.map(([x, y]) => [x, y - 8]));
    await settle();
    expect(g()).toHaveLength(2);
    expect(c.store.getState().toasts.some((t) => /oldest was replaced/.test(t.message))).toBe(true);
    // Shift = straight line
    stroke(tool, [[0, 0], [10, 2], [30, 0]], { shift: true });
    await settle();
    expect(g()[1].subpaths[0].nodes).toHaveLength(2);
    // choose the last curve by clicking on it, Delete removes it
    tool.down!(at(15, 0));
    tool.up!(at(15, 0, { buttons: 0 }));
    expect(tool.key!(new KeyboardEvent('keydown', { key: 'Delete' }))).toBe(true);
    await settle();
    expect(g()).toHaveLength(1);
    expect(tool.key!(new KeyboardEvent('keydown', { key: 'Escape' }))).toBe(true);
    expect(c.store.getState().tool).toBe('select');
    tool.dispose?.();
  });

  it('split lines and stamps: drag a shape onto a fill (one step, the shape is used up)', async () => {
    const back = sq(-20, -20, 20, 20, 0, 'Back', defaultStitch('fill'));
    const star = sq(30, -5, 40, 5, 1, 'Star', defaultStitch('run'));
    const { c, d, settle, ctx, stroke } = await toolSetup([back, star]);
    c.select([back.id]);
    const split = createTool('splitLines', ctx);
    split.activate?.();
    stroke(split, curve.map(([x, y]) => [x - 15, y]));
    await settle();
    expect(d().objects[0].stitch).toMatchObject({ split_lines: [expect.anything()] });
    expect(undo(c)).toBe('Add split line');
    split.dispose?.();
    const stamp = createTool('stamp', ctx);
    // press on the shape's outline (a running-stitch square is hollow)
    stamp.down!({ world: { x: 30, y: 0 }, screen: ctx.toScreen({ x: 30, y: 0 }), button: 0, buttons: 1, shift: false, alt: false, mod: false });
    await settle();
    await new Promise((r) => setTimeout(r, 10));
    stamp.move!({ world: { x: 20, y: 0 }, screen: ctx.toScreen({ x: 20, y: 0 }), button: 0, buttons: 1, shift: false, alt: false, mod: false });
    stamp.move!({ world: { x: 0, y: 0 }, screen: ctx.toScreen({ x: 0, y: 0 }), button: 0, buttons: 1, shift: false, alt: false, mod: false });
    expect(c.store.getState().toolPreview).toMatchObject({ kind: 'marks' });
    stamp.up!({ world: { x: 0, y: 0 }, screen: ctx.toScreen({ x: 0, y: 0 }), button: 0, buttons: 0, shift: false, alt: false, mod: false });
    await settle();
    expect(d().objects).toHaveLength(1);
    const st = d().objects[0].stitch;
    expect(st.type === 'fill' && st.stamps).toHaveLength(1);
    // the stamp lies where it was dropped (moved by −30 mm), in the fill's shape coordinates
    const xs = st.type === 'fill' ? st.stamps![0].subpaths[0].nodes.map((n) => n.p.x) : [];
    expect(Math.min(...xs)).toBeCloseTo(0);
    expect(undo(c)).toBe('Stamp');
  });
});

// ----- responsiveness (D-47) ------------------------------------------------------------------------

describe('responsiveness (D-47)', () => {
  it('link followers and sync stay fast on a big design (2,000 objects, 100 wreaths)', () => {
    const objects: KObject[] = [];
    const links: NonNullable<Design['links']> = [];
    for (let i = 0; i < 100; i++) {
      const src = sq(i, 0, i + 5, 5, 0, `S${i}`, defaultStitch('fill'));
      objects.push(src);
      const copies: string[] = [];
      for (let k = 0; k < 19; k++) {
        const cp = { ...src, id: crypto.randomUUID(), name: `C${i}-${k}` };
        objects.push(cp);
        copies.push(cp.id);
      }
      links.push({ id: `l${i}`, source: src.id, copies, kind: { type: 'wreath', count: 20, centre: { x: 0, y: 0 } } });
    }
    const d = { ...baseDesign(objects), links };
    let t0 = performance.now();
    syncLinks(d);
    const syncMs = performance.now() - t0;
    // the user moves every object (select all + drag): one update per object
    const cmd = { type: 'batch' as const, label: 'Move', commands: d.objects.map((o) => ({ type: 'update_object' as const, object: withWorldTransform(o, translation(3, 1)) })) };
    t0 = performance.now();
    const out = withLinkFollowers(d, cmd);
    const followMs = performance.now() - t0;
    expect(out && out.type === 'batch' && out.commands.at(-1)?.type).toBe('set_links');
    expect(syncMs).toBeLessThan(250);
    expect(followMs).toBeLessThan(250);
    console.info(`[D-47] syncLinks 2,000 objects: ${syncMs.toFixed(1)} ms; followers for a 2,000-object move: ${followMs.toFixed(1)} ms`);
  });
});
