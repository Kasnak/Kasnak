// ui-hooping (K5): pure logic (geometry, layouts, coverage, view filter) and the controller-level
// commands, plan sync, view, keys, suggestion and export against the mock engine.

import { afterEach, describe, expect, it, vi } from 'vitest';
import type { Design, Hoop, Hooping, KObject, PatternData } from '@kasnak/engine-api';
import { createI18n } from '../i18n';
import { createMockEngine, type MockEngineOptions } from '../testing/mockEngine';
import { Controller, SETTINGS } from '../store/controller';
import { createAppStore } from '../store/store';
import { makePathObject } from '../lib/objects';
import { rectanglePath } from '../lib/shapes';
import { CMD_JUMP, CMD_STITCH, decodeBuffer, encodeBuffer, type StitchRecord } from '../lib/stitchBuffer';
import { displayLabel } from '../app/labels';
import { frameBox, hoopingFrame, inFrame, matchMarks, normalizeRotation, snapRotation, templateGrid, toLocal, toWorld } from './geometry';
import { autoLayout, defaultRepeatStep, gridAxis, hoopingsFromCells, layoutOverlap, nextPlacement, repeatLayout, usableTiles } from './layout';
import { filterPattern, localPlan, maskHas, outlineMask, uncoveredPath } from './coverage';
import {
  addHooping,
  applyRepeat,
  autoLayoutHoopings,
  clearHoopings,
  designFitsHoop,
  enterHoopingMode,
  exitHoopingMode,
  moveHoopingOrder,
  moveHoopingTo,
  panelReserve,
  removeHooping,
  rotateHoopingTo,
  selectHooping,
  setBasting,
  setBastingMargin,
  setHoopingSettings,
  setTemplateGrid,
  splitOverHoopings,
  toggleHoopingMode,
  turnHooping90,
  viewHooping,
} from './commands';
import { installPlanSync, currentPlan, uncoveredCount } from './plan';
import { installHoopingView, hoopingViewPattern } from './view';
import { installHoopingKeys, installSplitSuggestion, NUDGE_COMMIT_MS } from './install';
import { hoopingDoc, hoopingStore, sanitizeHoopingPrefs, DEFAULT_HOOPING_PREFS } from './state';
import { hoopingExportBlocker, hoopingFileNames, runHoopingExport } from './export';
import { createHoopingActions } from './actions';
import { createActions } from '../app/actions';
import { mockHoopingPlan } from '../testing/mockHooping';
// ui-fn (hooping/roster/font)
import { installHoopingFunction } from './functions';
import { HOOPING_FN } from './state';
import { closeFunctionPanel, functionPanelStore, isFunctionPanelOpen, openFunctionPanel, setFunctionPanelCollapsed } from '../functions/functionPanel';
import { worldToScreen } from '../lib/view';

const hoop100: Hoop = { id: '100x100', name: '100 × 100 mm', width: 100, height: 100 };
const H = (cx: number, cy: number, rot = 0, hoop = hoop100, id = `h${cx}-${cy}`): Hooping => ({ id, name: '', hoop: { ...hoop }, center: { x: cx, y: cy }, rotation_deg: rot });

const sq = (x0: number, y0: number, x1: number, y1: number, thread = 0, name = 'Square'): KObject => makePathObject(rectanglePath({ x: x0, y: y0 }, { x: x1, y: y1 }), thread, name);

/** Two squares 230 mm apart in total: too wide for the 100 × 100 hoop. */
function wideDesign(): Design {
  const base = createMockEngine().mock.getDesign();
  return { ...base, objects: [sq(0, 0, 80, 60, 0, 'Left'), sq(150, 0, 230, 60, 1, 'Right')] };
}

async function setup(design: Design = wideDesign(), opts: MockEngineOptions = {}) {
  const engine = createMockEngine({ ...opts, design, settings: { [SETTINGS.firstRun]: true, ...(opts.settings ?? {}) } });
  const store = createAppStore();
  const i18n = createI18n('en');
  const c = new Controller(engine, store, i18n);
  await c.init();
  await c.settled();
  const settle = async () => {
    await c.settled();
    await c.settled();
  };
  return { engine, store, c, settle, d: () => engine.mock.getDesign() };
}

async function until(cond: () => boolean, ms = 3000): Promise<void> {
  const t0 = Date.now();
  while (!cond()) {
    if (Date.now() - t0 > ms) throw new Error('timeout');
    await new Promise((r) => setTimeout(r, 5));
  }
}

const undoText = (c: Controller) => displayLabel(c.t, c.store.getState().doc.undoLabel);

afterEach(() => {
  vi.useRealTimers();
});

// ----- geometry -------------------------------------------------------------------------------------------

describe('hooping geometry', () => {
  it('converts between design and hoop frames and tests rotated rectangles and ovals', () => {
    const f = hoopingFrame(H(50, 20, 90, { id: 'r', name: 'r', width: 100, height: 40 }));
    // turned 90° clockwise: the hoop's width now runs along design y
    expect(inFrame(f, 50, 20 + 45)).toBe(true);
    expect(inFrame(f, 50 + 45, 20)).toBe(false);
    const p = toWorld(f, 10, 5);
    const back = toLocal(f, p.x, p.y);
    expect(back.x).toBeCloseTo(10);
    expect(back.y).toBeCloseTo(5);
    const oval = hoopingFrame(H(0, 0, 0, { id: 'o', name: 'o', width: 100, height: 60, shape: 'oval' }));
    expect(inFrame(oval, 48, 0)).toBe(true);
    expect(inFrame(oval, 45, 25)).toBe(false); // inside the box, outside the ellipse
    expect(inFrame(oval, 48, 0, 5)).toBe(false); // inset
  });

  it('boxes, rotations and snapping', () => {
    const b = frameBox(hoopingFrame(H(0, 0, 90, { id: 'r', name: 'r', width: 100, height: 40 })));
    expect(b.max.x - b.min.x).toBeCloseTo(40);
    expect(b.max.y - b.min.y).toBeCloseTo(100);
    expect(normalizeRotation(270)).toBe(-90);
    expect(normalizeRotation(-180)).toBe(180);
    expect(snapRotation(88)).toBe(90);
    expect(snapRotation(32)).toBe(30);
    expect(snapRotation(33, 0)).toBe(33);
  });

  it('draws the template grid inside the field (HO-06)', () => {
    const rect = templateGrid({ width: 100, height: 80 }, 10);
    // vertical lines at ±10…±50 (10 lines) and horizontal at ±10…±40 (8 lines); the centre cross apart
    expect((rect.minor.match(/M/g) ?? []).length).toBe(18);
    expect(rect.axis).toBe('M-50 0H50M0 -40V40');
    const oval = templateGrid({ width: 100, height: 100, shape: 'oval' }, 10);
    // the line at x = 40 is shorter than the field height on an oval (clipped to the ellipse)
    const m = /M40 (-?[\d.]+)V([\d.]+)/.exec(oval.minor);
    expect(m).not.toBeNull();
    expect(Number(m![2])).toBeLessThan(50);
  });

  it('puts match marks on the overlap of two neighbours (HO-11)', () => {
    const a = hoopingFrame(H(0, 0));
    const b = hoopingFrame(H(80, 0));
    const marks = matchMarks(a, b);
    expect(marks).toHaveLength(2);
    for (const m of marks) {
      expect(m.x).toBeCloseTo(40); // middle of the 30…50 overlap
      expect(inFrame(a, m.x, m.y)).toBe(true);
      expect(inFrame(b, m.x, m.y)).toBe(true);
    }
    expect(matchMarks(a, hoopingFrame(H(200, 0)))).toEqual([]);
    expect(matchMarks(a, hoopingFrame(H(80, 0, 45)))).toEqual([]);
  });
});

// ----- layouts --------------------------------------------------------------------------------------------

describe('auto layout (HO-07)', () => {
  it('spreads the fewest tiles evenly with at least the overlap', () => {
    expect(gridAxis(90, 98, 12)).toEqual({ n: 1, step: 0 });
    const g = gridAxis(230, 98, 12);
    expect(g.n).toBe(3);
    expect(98 - g.step).toBeGreaterThanOrEqual(12 - 1e-9);
  });

  it('covers every stitch with the fewest hoopings and turns the hoop when that needs fewer', () => {
    const hoop = { id: 'w', name: 'w', width: 200, height: 100 };
    // a tall design 90 × 380: straight needs 1 × 5 (98 mm rows), turned 90° needs 1 × 2 (198 mm) → turned wins
    const box = { min: { x: 0, y: 0 }, max: { x: 90, y: 380 } };
    const res = autoLayout({ box, hoop, overlap: 12 });
    expect(res.rotation).toBe(90);
    expect(res.cells.length).toBe(2);
    // every corner of the design box is inside some hooping
    const frames = hoopingsFromCells(res.cells, hoop).map(hoopingFrame);
    for (const p of [box.min, box.max, { x: 0, y: 380 }, { x: 90, y: 0 }, { x: 45, y: 190 }]) expect(frames.some((f) => inFrame(f, p.x, p.y))).toBe(true);
  });

  it('drops grid cells without stitches (L-shaped design)', () => {
    // stitches along the left column and the bottom row of a 280 × 280 box
    const xs: number[] = [];
    const ys: number[] = [];
    for (let v = 0; v <= 280; v += 2) {
      xs.push(5, v);
      ys.push(v, 275);
    }
    const box = { min: { x: 0, y: 0 }, max: { x: 280, y: 280 } };
    const full = autoLayout({ box, hoop: hoop100, overlap: 12 });
    const sparse = autoLayout({ box, hoop: hoop100, overlap: 12, points: { x: xs, y: ys, count: xs.length } });
    expect(full.cells.length).toBe(16);
    expect(sparse.cells.length).toBe(7);
    const frames = hoopingsFromCells(sparse.cells, hoop100).map(hoopingFrame);
    for (let i = 0; i < xs.length; i++) expect(frames.some((f) => inFrame(f, xs[i], ys[i]))).toBe(true);
  });

  it('uses rectangles inside oval hoops, including a strip as tall as the design', () => {
    const oval = { id: 'o', name: 'o', width: 200, height: 140, shape: 'oval' as const };
    const tiles = usableTiles(oval, { w: 400, h: 40 });
    expect(tiles.length).toBeGreaterThan(1);
    const strip = tiles.find((t) => Math.abs(t.h - 40) < 0.1);
    expect(strip).toBeTruthy();
    expect(strip!.w).toBeGreaterThan(tiles[0].w); // wider than the 45° rectangle
    const res = autoLayout({ box: { min: { x: 0, y: 0 }, max: { x: 400, y: 40 } }, hoop: oval, overlap: 12 });
    const frames = hoopingsFromCells(res.cells, oval).map(hoopingFrame);
    for (let x = 0; x <= 400; x += 10) for (const y of [0, 20, 40]) expect(frames.some((f) => inFrame(f, x, y))).toBe(true);
  });

  it('places added hoopings next to the last and builds repeats (HO-11)', () => {
    const first = nextPlacement([], hoop100, { min: { x: 0, y: 0 }, max: { x: 50, y: 30 } }, 12);
    expect(first.center).toEqual({ x: 25, y: 15 });
    const next = nextPlacement([H(0, 0)], hoop100, null, 12);
    expect(next.center.x).toBeCloseTo(88);
    const base = H(0, 0, 90);
    expect(defaultRepeatStep(base, 'right', 12)).toBe(88);
    const list = repeatLayout(base, { count: 4, direction: 'down', step: 70 });
    expect(list.map((h) => h.center.y)).toEqual([0, 70, 140, 210]);
    expect(list[0].id).toBe(base.id);
    expect(new Set(list.map((h) => h.id)).size).toBe(4);
    expect(list.every((h) => h.rotation_deg === 90)).toBe(true);
    expect(layoutOverlap(2)).toBe(12);
  });
});

// ----- coverage and the view filter -------------------------------------------------------------------

function line(x0: number, x1: number, y: number, block = 0): StitchRecord[] {
  const out: StitchRecord[] = [{ x: x0, y, kind: CMD_JUMP, block }];
  for (let x = x0; x <= x1; x += 2) out.push({ x, y, kind: CMD_STITCH, block });
  return out;
}

describe('coverage (UI estimate)', () => {
  const recs = [...line(-40, 40, 0, 0), ...line(60, 140, 0, 1)];
  const decoded = decodeBuffer(encodeBuffer(recs));
  const stitches = recs.filter((r) => r.kind === CMD_STITCH).length;

  it('counts stitches and colours per hooping and the uncovered ones', () => {
    const p = localPlan(decoded, [H(0, 0), H(100, 0)]);
    expect(p.stitches[0] + p.stitches[1] + p.uncovered).toBe(stitches);
    expect(p.uncovered).toBe(0);
    expect(p.colors).toEqual([1, 1]);
    const one = localPlan(decoded, [H(0, 0)]);
    expect(one.uncovered).toBeGreaterThan(30);
    expect(uncoveredPath(decoded, [H(0, 0)])).toMatch(/^M/);
    expect(uncoveredPath(decoded, [H(0, 0), H(100, 0)])).toBe('');
  });

  it('shows one hooping alone with the same command count (no line across the hidden part)', () => {
    const pattern: PatternData = { revision: 1, buffer: encodeBuffer(recs), threads: [{ color: '#000000', name: 'a' }, { color: '#ff0000', name: 'b' }] };
    const only = filterPattern(pattern, (x) => x > 50);
    const d = decodeBuffer(only.buffer);
    expect(d.count).toBe(recs.length);
    for (let i = 0; i < d.count; i++) {
      if (d.kind[i] === CMD_STITCH) expect(d.x[i]).toBeGreaterThan(50);
    }
    // the first kept stitch does not start at a hidden position far away
    const firstKept = [...d.kind].findIndex((k, i) => k === CMD_STITCH && d.x[i] > 50);
    expect(Math.abs(d.x[firstKept - 1] - d.x[firstKept])).toBeLessThanOrEqual(2 + 1e-6);
    const view = hoopingViewPattern(pattern, [H(0, 0), H(100, 0)], 1, null, null);
    const dv = decodeBuffer(view.buffer);
    expect([...dv.kind].filter((k) => k === CMD_STITCH).length).toBe(41);
  });

  it('builds an area mask from part outlines', () => {
    const m = outlineMask([{ points: [{ x: 0, y: 0 }, { x: 20, y: 0 }, { x: 20, y: 10 }, { x: 0, y: 10 }], closed: true }, { points: [{ x: 50, y: 0 }, { x: 70, y: 0 }], closed: false }])!;
    expect(maskHas(m, 10, 5)).toBe(true);
    expect(maskHas(m, 20.2, 5)).toBe(true); // grown by one cell
    expect(maskHas(m, 35, 5)).toBe(false);
    expect(maskHas(m, 60, 0.5)).toBe(true); // band along an open line
    expect(maskHas(m, 60, 5)).toBe(false);
  });

  it('is fast enough for live dragging (50k stitches, 4 hoopings)', () => {
    const big: StitchRecord[] = [];
    for (let i = 0; i < 50000; i++) big.push({ x: (i % 500) * 0.6 - 150, y: Math.floor(i / 500) * 2 - 100, kind: CMD_STITCH, block: 0 });
    const d = decodeBuffer(encodeBuffer(big));
    const hs = [H(-80, -60), H(80, -60), H(-80, 60), H(80, 60)];
    const t0 = performance.now();
    uncoveredPath(d, hs);
    localPlan(d, hs);
    const ms = performance.now() - t0;
    expect(ms).toBeLessThan(250);
  });
});

describe('preferences', () => {
  it('sanitises the stored preferences', () => {
    expect(sanitizeHoopingPrefs(null)).toEqual(DEFAULT_HOOPING_PREFS);
    const p = sanitizeHoopingPrefs({ template: true, hoop: { id: 'x', name: 'X', width: 5, height: 5 }, repeat: { count: 99, direction: 'sideways', step: -3 } });
    expect(p.template).toBe(true);
    expect(p.hoop).toBeNull(); // too small
    expect(p.repeat).toEqual({ count: 30, direction: 'right', step: null });
  });
});

// ----- controller ----------------------------------------------------------------------------------------

describe('hooping commands (one undo step each)', () => {
  it('splits a design that is too big: fewest hoopings, one undo step, every stitch covered', async () => {
    const { c, d, settle } = await setup();
    expect(designFitsHoop(c.store.getState())).toBe(false);
    await splitOverHoopings(c);
    await settle();
    expect(hoopingDoc(c).mode).toBe(true);
    expect(d().hoopings).toHaveLength(3);
    expect(undoText(c)).toBe('Auto layout (3 hoopings)');
    const plan = mockHoopingPlan(d(), () => []);
    expect(plan.hoopings).toHaveLength(3);
    const total = c.store.getState().stats!.stitch_count;
    const local = localPlan(decodeBuffer(c.store.getState().pattern!.buffer), d().hoopings!);
    expect(local.uncovered).toBe(0);
    expect(local.stitches.reduce((a, b) => a + b, 0)).toBe(total);
    await c.undo();
    await settle();
    expect(d().hoopings ?? []).toHaveLength(0);
  });

  it('adds, moves, turns, reorders, removes and clears — each one labelled step', async () => {
    const { c, d, settle } = await setup();
    await addHooping(c);
    await addHooping(c);
    await settle();
    expect(d().hoopings).toHaveLength(2);
    expect(hoopingDoc(c).selected).toBe(1);
    expect(undoText(c)).toBe('Add hooping');
    await moveHoopingTo(c, 0, { x: 10.123, y: -5 });
    expect(d().hoopings![0].center).toEqual({ x: 10.12, y: -5 });
    expect(undoText(c)).toBe('Move hooping');
    await rotateHoopingTo(c, 0, 450);
    expect(d().hoopings![0].rotation_deg).toBe(90);
    await turnHooping90(c, 0);
    expect(d().hoopings![0].rotation_deg).toBe(180);
    expect(undoText(c)).toBe('Turn hooping');
    const ids = d().hoopings!.map((h) => h.id);
    selectHooping(c, 0);
    await moveHoopingOrder(c, 0, 1);
    expect(d().hoopings!.map((h) => h.id)).toEqual([ids[1], ids[0]]);
    expect(hoopingDoc(c).selected).toBe(1);
    expect(undoText(c)).toBe('Change hooping order');
    // a no-op makes no step
    const rev = c.store.getState().doc.revision;
    await moveHoopingTo(c, 1, d().hoopings![1].center);
    expect(c.store.getState().doc.revision).toBe(rev);
    await removeHooping(c, 0);
    expect(d().hoopings).toHaveLength(1);
    expect(undoText(c)).toBe('Remove hooping');
    await clearHoopings(c);
    expect(d().hoopings).toHaveLength(0);
    expect(undoText(c)).toBe('Back to one hoop');
    await settle();
  });

  it('settings: overlap, colour edges, marks, baste each, basting and its distance (HO-08 … HO-10)', async () => {
    const { c, d } = await setup();
    await setHoopingSettings(c, { overlap: 3.5, registration_marks: false });
    expect(d().settings.hooping).toEqual({ overlap: 3.5, prefer_edges: true, registration_marks: false, baste_each: true });
    expect(undoText(c)).toBe('Hooping settings');
    await setBasting(c, 'first');
    expect(d().settings.basting).toBe('first');
    expect(undoText(c)).toBe('Basting');
    await setBastingMargin(c, 8);
    expect(d().settings.basting_margin).toBe(8);
    expect(undoText(c)).toBe('Basting distance');
    const rev = c.store.getState().doc.revision;
    await setBasting(c, 'first');
    expect(c.store.getState().doc.revision).toBe(rev);
  });

  it('repeats the selected hooping along a line (HO-11)', async () => {
    const { c, d } = await setup();
    await addHooping(c);
    selectHooping(c, 0);
    const base = d().hoopings![0];
    await applyRepeat(c, { count: 4, direction: 'right', step: 70 });
    const hs = d().hoopings!;
    expect(hs).toHaveLength(4);
    expect(hs.map((h) => Math.round(h.center.x - base.center.x))).toEqual([0, 70, 140, 210]);
    expect(undoText(c)).toBe('Repeat (4 hoopings)');
  });

  it('enters and leaves the mode; the template grid is remembered', async () => {
    const { c, engine } = await setup();
    toggleHoopingMode(c);
    expect(hoopingDoc(c).mode).toBe(true);
    selectHooping(c, 0);
    exitHoopingMode(c);
    expect(hoopingDoc(c)).toEqual({ mode: false, selected: null, view: null });
    setTemplateGrid(c, true);
    await new Promise((r) => setTimeout(r, 0));
    expect((engine.mock.settings.get('ui.hooping') as { template: boolean }).template).toBe(true);
  });
});

describe('plan sync, view and export', () => {
  it('keeps the engine plan of the shown revision and falls back to the estimate', async () => {
    const { c, settle } = await setup();
    const stop = installPlanSync(c);
    await autoLayoutHoopings(c);
    await settle();
    await until(() => !!currentPlan(c)?.engine);
    const plan = currentPlan(c)!;
    expect(plan.engine!.hoopings).toHaveLength(3);
    expect(plan.engine!.hoopings.reduce((a, h) => a + h.stitch_count, 0)).toBe(c.store.getState().stats!.stitch_count);
    expect(uncoveredCount(plan)).toBe(0);
    // move a hooping away: areas uncovered, export refused
    await moveHoopingTo(c, 0, { x: -400, y: 0 });
    await settle();
    await until(() => !!currentPlan(c)?.engine);
    expect(uncoveredCount(currentPlan(c))).toBeGreaterThan(0);
    expect(hoopingExportBlocker(c)).toBe('hooping.export.uncovered');
    stop();
  });

  it('uses the UI estimate without engine.hoopingPlan', async () => {
    const { c, settle } = await setup(wideDesign(), { hooping: false });
    const stop = installPlanSync(c);
    await autoLayoutHoopings(c);
    await settle();
    await until(() => !!currentPlan(c)?.local);
    expect(currentPlan(c)!.engine).toBeNull();
    expect(currentPlan(c)!.local!.stitches).toHaveLength(3);
    expect(hoopingExportBlocker(c)).toBe('hooping.export.unavailable');
    stop();
  });

  it('shows one hooping alone and ends the colour solo', async () => {
    // ui-k45: the filter is the fallback without engine.hoopingPattern (preview.test.ts covers the stream)
    const { c, settle } = await setup(wideDesign(), { hoopingPattern: false });
    const stopPlan = installPlanSync(c);
    const stop = installHoopingView(c);
    await autoLayoutHoopings(c);
    await settle();
    await until(() => !!currentPlan(c)?.engine);
    c.store.setState({ arrangeDoc: { ...c.store.getState().arrangeDoc, colorSolo: { thread: 0, hide: false } } });
    viewHooping(c, 0);
    await until(() => c.store.getState().previewPattern !== null);
    const s = c.store.getState();
    expect(s.arrangeDoc.colorSolo).toBeNull();
    const all = decodeBuffer(s.pattern!.buffer);
    const shown = decodeBuffer(s.previewPattern!.buffer);
    expect(shown.count).toBe(all.count);
    const count = (d: typeof all) => [...d.kind].filter((k) => k === CMD_STITCH).length;
    expect(count(shown)).toBeLessThan(count(all));
    expect(count(shown)).toBeGreaterThan(0);
    viewHooping(c, null);
    await until(() => c.store.getState().previewPattern === null);
    stop();
    stopPlan();
  });

  it('exports one file per hooping: web downloads each, desktop writes into a chosen folder', async () => {
    const web = await setup(wideDesign(), { platform: 'web' });
    const stopWeb = installPlanSync(web.c);
    await autoLayoutHoopings(web.c);
    await web.settle();
    await until(() => !!currentPlan(web.c)?.engine);
    const n = await runHoopingExport(web.c, { formats: ['dst'], stem: 'Border', colorway: null, target: { kind: 'files' } });
    expect(n?.written).toHaveLength(3);
    expect(web.engine.mock.saved.map((f) => f.name)).toEqual(['Border-1.dst', 'Border-2.dst', 'Border-3.dst']);
    expect(new TextDecoder().decode(web.engine.mock.saved[1].data)).toMatch(/hooping 2\/3/);
    expect(web.engine.mock.hoopingExports).toEqual([{ format: 'dst' }]);
    stopWeb();

    const desk = await setup(wideDesign(), { platform: 'desktop', pickFolder: 'C:\\Stick\\Designs' });
    const stopDesk = installPlanSync(desk.c);
    await autoLayoutHoopings(desk.c);
    await desk.settle();
    await until(() => !!currentPlan(desk.c)?.engine);
    expect((await runHoopingExport(desk.c, { formats: ['vp3'], stem: 'Big', colorway: null, target: { kind: 'files' } }))?.written).toHaveLength(3);
    expect(desk.engine.mock.written.map((w) => w.path)).toEqual(['C:\\Stick\\Designs\\Big-1.vp3', 'C:\\Stick\\Designs\\Big-2.vp3', 'C:\\Stick\\Designs\\Big-3.vp3']);
    expect(desk.c.store.getState().production.history.slice(0, 3).every((h) => h.kind === 'machine')).toBe(true);
    // USB stick target
    expect((await runHoopingExport(desk.c, { formats: ['vp3'], stem: 'Big', colorway: null, target: { kind: 'usb', target: { drive: 'E:\\', label: 'STICK', folder: 'emb', format: 'vp3' } } }))?.written).toHaveLength(3);
    expect(desk.engine.mock.written.slice(-1)[0].path).toBe('E:\\emb\\Big-3.vp3');
    stopDesk();
  });

  it('exports every hooping in every ticked format; a failing format does not stop the others', async () => {
    const desk = await setup(wideDesign(), { platform: 'desktop', pickFolder: 'D:\\Out' });
    const stop = installPlanSync(desk.c);
    await autoLayoutHoopings(desk.c);
    await desk.settle();
    await until(() => !!currentPlan(desk.c)?.engine);
    const res = await runHoopingExport(desk.c, { formats: ['dst', 'pes'], stem: 'Big', colorway: null, target: { kind: 'files' } });
    expect(desk.engine.mock.calls.filter((k) => k === 'host.pickFolder')).toHaveLength(1);
    expect(res?.written.map((w) => w.name)).toEqual(['Big-1.dst', 'Big-2.dst', 'Big-3.dst', 'Big-1.pes', 'Big-2.pes', 'Big-3.pes']);
    expect(desk.engine.mock.hoopingExports.map((e) => e.format)).toEqual(['dst', 'pes']);
    // a format the engine refuses: the others are still written, the reason is reported
    const exportHoopings = desk.engine.exportHoopings!;
    desk.engine.exportHoopings = (f, o) => (f === 'vp3' ? Promise.reject(new Error('too many colors for VP3')) : exportHoopings(f, o));
    const again = await runHoopingExport(desk.c, { formats: ['vp3', 'dst'], stem: 'Big', colorway: null, target: { kind: 'files' } });
    expect(again?.failed).toEqual([{ name: 'VP3', reason: 'too many colors for VP3' }]);
    // already in the folder from the first export: kept, the new ones get "(2)"
    expect(again?.written.map((w) => w.name)).toEqual(['Big-1 (2).dst', 'Big-2 (2).dst', 'Big-3 (2).dst']);
    expect(desk.c.store.getState().toasts.at(-1)).toMatchObject({ kind: 'warning', message: 'Saved 3 of 6 files.' });
    stop();
  });

  it('names files by order and hooping name', () => {
    expect(hoopingFileNames('Rose / big', [{ name: '' }, { name: 'Left: top' }], 'pes')).toEqual(['Rose big-1.pes', 'Rose big-2-Left top.pes']);
  });
});

describe('keys, suggestion and actions', () => {
  it('Delete removes the selected hooping, arrows nudge as one step, Esc leaves the mode', async () => {
    const { c, d, settle } = await setup();
    const stop = installHoopingKeys(c);
    await autoLayoutHoopings(c);
    await settle();
    enterHoopingMode(c);
    selectHooping(c, 1);
    const before = d().hoopings![1].center;
    const key = (k: string, extra: KeyboardEventInit = {}) => window.dispatchEvent(new KeyboardEvent('keydown', { key: k, bubbles: true, cancelable: true, ...extra }));
    key('ArrowRight');
    key('ArrowRight', { shiftKey: true });
    key('ArrowDown');
    expect(hoopingStore(c).getState().drag?.hooping.center).toEqual({ x: before.x + 11, y: before.y + 1 });
    const rev = c.store.getState().doc.revision;
    await new Promise((r) => setTimeout(r, NUDGE_COMMIT_MS + 60));
    await settle();
    expect(c.store.getState().doc.revision).toBe(rev + 1);
    expect(d().hoopings![1].center).toEqual({ x: before.x + 11, y: before.y + 1 });
    expect(undoText(c)).toBe('Move hooping');
    key('Delete');
    await settle();
    expect(d().hoopings).toHaveLength(2);
    key('Escape'); // deselect
    expect(hoopingDoc(c).selected).toBeNull();
    key('Escape'); // leave
    expect(hoopingDoc(c).mode).toBe(false);
    stop();
  });

  it('suggests splitting when the design stops fitting its hoop', async () => {
    const small = { ...wideDesign(), objects: [sq(0, 0, 60, 40)] };
    const { c, settle } = await setup(small);
    const stop = installSplitSuggestion(c);
    c.store.setState({ ready: true });
    const id = c.store.getState().design!.objects[0].id;
    await c.updateObjects([id], (o) => ({ ...o, transform: [4, 0, 0, 1, 0, 0] }), 'k:cmd.editObject');
    await settle();
    const toast = c.store.getState().toasts.find((t) => t.message === 'This design is larger than the hoop.');
    expect(toast?.action?.label).toBe('Split over several hoopings');
    stop();
  });

  it('registers palette actions with free shortcuts', async () => {
    const { c } = await setup();
    const acts = createHoopingActions(c);
    expect(acts.map((a) => a.id)).toEqual(['arrange.hooping', 'arrange.hoopingSplit', 'arrange.hoopingAuto', 'arrange.hoopingRepeat', 'file.exportHoopings', 'view.hoopTemplate']);
    const all = createActions(c);
    const keys = all.flatMap((a) => a.keys ?? []);
    for (const k of ['mod+alt+h', 'shift+g']) expect(keys.filter((x) => x === k)).toHaveLength(1);
    all.find((a) => a.id === 'view.hoopTemplate')!.run();
    expect(hoopingStore(c).getState().prefs.template).toBe(true);
    expect(all.find((a) => a.id === 'view.hoopTemplate')!.dynamicLabel!(c.store.getState())).toBe('Hide the hoop template grid');
  });
});

// ui-fn (hooping/roster/font): the mode's settings are in the function panel (no longer a panel
// floating on the canvas); the panel follows the mode of the tab on show.
describe('hooping settings in the function panel', () => {
  it('opens with the mode, per tab; closing it or another function leaves the mode; hiding keeps it', async () => {
    const { c, store } = await setup();
    const stop = installHoopingFunction(c);
    enterHoopingMode(c);
    expect(isFunctionPanelOpen(c, HOOPING_FN)).toBe(true);
    // hidden behind its tab: still in the mode; entering again (Design panel "Edit", Repeat) shows it
    setFunctionPanelCollapsed(c, true);
    expect(hoopingDoc(c).mode).toBe(true);
    enterHoopingMode(c);
    expect(functionPanelStore(c).getState().collapsed).toBe(false);
    // closing the function (Done, ✕, Esc inside it) leaves the mode
    closeFunctionPanel(c, HOOPING_FN);
    expect(hoopingDoc(c).mode).toBe(false);
    // leaving the mode (Esc on the canvas, the menus) closes it
    toggleHoopingMode(c);
    expect(isFunctionPanelOpen(c, HOOPING_FN)).toBe(true);
    toggleHoopingMode(c);
    expect(isFunctionPanelOpen(c)).toBe(false);
    // one function at a time: another one replaces it and the mode ends
    enterHoopingMode(c);
    openFunctionPanel(c, { id: 'test.other', title: 'Other', render: () => null });
    expect(isFunctionPanelOpen(c, 'test.other')).toBe(true);
    expect(hoopingDoc(c).mode).toBe(false);
    closeFunctionPanel(c);
    // per tab: a new tab is not in the mode; back on the first one the settings open again
    enterHoopingMode(c);
    const first = store.getState().activeTab;
    await c.newTab();
    expect(store.getState().activeTab).not.toBe(first);
    expect(hoopingDoc(c).mode).toBe(false);
    expect(isFunctionPanelOpen(c)).toBe(false);
    await c.activateTab(first);
    expect(hoopingDoc(c).mode).toBe(true);
    expect(isFunctionPanelOpen(c, HOOPING_FN)).toBe(true);
    stop();
  });

  it('fits the view beside the panel, which lies over the right of the canvas', async () => {
    const { c, store, settle } = await setup();
    store.setState({ viewport: { width: 1200, height: 800 } });
    const stop = installHoopingFunction(c);
    await autoLayoutHoopings(c);
    await settle();
    enterHoopingMode(c);
    expect(panelReserve(c)).toBe(300);
    const s = store.getState();
    const boxes = s.design!.hoopings!.map((h) => frameBox(hoopingFrame(h)));
    const left = worldToScreen(s.view, s.viewport, { x: Math.min(...boxes.map((b) => b.min.x)), y: 0 }).x;
    const right = worldToScreen(s.view, s.viewport, { x: Math.max(...boxes.map((b) => b.max.x)), y: 0 }).x;
    // centred in the free part left of the panel (0 … 900 px)
    expect((left + right) / 2).toBeCloseTo(450, 0);
    expect(right).toBeLessThan(900);
    // hidden behind its tab, or on a narrow screen: nothing to keep clear
    setFunctionPanelCollapsed(c, true);
    expect(panelReserve(c)).toBe(0);
    setFunctionPanelCollapsed(c, false);
    store.setState({ viewport: { width: 700, height: 800 } });
    expect(panelReserve(c)).toBe(0);
    stop();
  });
});
