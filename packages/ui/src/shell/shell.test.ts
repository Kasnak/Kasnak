// ui-shell (K1/K2): preferences, custom shortcuts, history tracking, grid, density map, oval hoops,
// garment underlay geometry, one-click fixes, display filters → renderer options.

import { describe, expect, it } from 'vitest';
import type { DensityGrid, DocState, Warning } from '@kasnak/engine-api';
import { defaultStitch, defaultTextSpec, newObject } from '@kasnak/engine-api';
import type { SegmentList } from '@kasnak/renderer';
import { blocksAt } from './density';
import { getGarment } from '@kasnak/garments';
import { createI18n } from '../i18n';
import { createMockEngine, type MockEngineOptions } from '../testing/mockEngine';
import { Controller, SETTINGS } from '../store/controller';
import { createAppStore, currentHoop } from '../store/store';
import { createActions, eventCombo, type Action } from '../app/actions';
import { makePathObject } from '../lib/objects';
import { rectanglePath } from '../lib/shapes';
import { encodeBuffer, decodeBuffer, CMD_STITCH, CMD_JUMP } from '../lib/stitchBuffer';
import { MM_PER_INCH } from '../lib/units';
import {
  applyShortcutOverrides,
  assignShortcut,
  clearShortcut,
  conflictFor,
  exportShortcuts,
  findConflicts,
  importShortcuts,
  normalizeOverrides,
  reservedReason,
  resetShortcut,
} from './shortcuts';
import { EMPTY_OVERRIDES, sanitizeDisplay, sanitizeGarment, sanitizeGrid, sanitizeOverrides, sanitizeQuickStrip, sanitizeScale, DEFAULT_DISPLAY, isCombo } from './prefs';
import { EMPTY_HISTORY, jumpTo, modelFromState, nextModel, type HistoryModel } from './history';
import { adaptiveSteps, gridSnapStep, gridSpacing, visibleGrid } from './grid';
import { densityColor, densityGridFromBuffer, densitySummary, layersAt } from './density';
import { fitScaleFor, insideField, outOfOvalPath, rectInField } from './hoop';
import { garmentScene, itemToDesignPoint } from './garment';
import { fixesFor, fitDesignToHoop } from './fixes';
import { displayRenderOptions, FLAT_THREAD_SHADING } from './display';
import { installShell, jumpHistory, pinAction, setDisplay, setShortcutOverrides, unpinAction, moveQuick } from './install';
import { stepScale } from './actions';
import { helpContent, topicFor } from './help';

async function setup(opts: MockEngineOptions = {}) {
  const engine = createMockEngine({ settings: { [SETTINGS.firstRun]: true }, ...opts });
  const store = createAppStore();
  const c = new Controller(engine, store, createI18n('en'));
  const uninstall = installShell(c);
  await c.init();
  await c.settled();
  return { engine, store, c, uninstall };
}

const square = (x = 0, size = 20, name = `Square ${x}`) => makePathObject(rectanglePath({ x, y: 0 }, { x: x + size, y: size }), 0, name);
const act = (id: string, keys?: string[]): Action => ({ id, group: 'edit', label: id, keys, run: () => undefined });
const ev = (key: string, init: KeyboardEventInit = {}) => new KeyboardEvent('keydown', { key, ...init });

// ----- preferences ---------------------------------------------------------------------------------

describe('preferences (sanitised from host settings)', () => {
  it('shortcuts, quick strip, scale, grid, display, garment', () => {
    expect(sanitizeOverrides({ 'file.save': ['mod+s', 'nonsense key', 42], 'bad id!': ['a'], x: 'no' })).toEqual({ 'file.save': ['mod+s'] });
    expect(sanitizeOverrides(null)).toBe(EMPTY_OVERRIDES);
    expect(sanitizeQuickStrip(['a', 'a', 7, 'b'])).toEqual(['a', 'b']);
    expect(sanitizeScale(3)).toBe(1.5);
    expect(sanitizeScale('x')).toBe(1);
    expect(sanitizeScale(1.234)).toBe(1.23);
    expect(sanitizeGrid({ auto: false, spacing: 0.01, majorEvery: 99 })).toEqual({ auto: false, spacing: 0.5, majorEvery: 20 });
    expect(sanitizeDisplay({ stitches: false, density: true }, true)).toMatchObject({ stitches: false, connectors: true, density: false, threadLook: true });
    const g = sanitizeGarment({ on: true, garmentId: 'nope' });
    expect(g.on).toBe(true);
    expect(getGarment(g.garmentId)).toBeTruthy();
    expect(sanitizeGarment({ garmentId: 'tshirt-front', placementId: 'zzz', color: 'red??' }).placementId).toBe('left-chest');
  });

  it('accepts every combo eventCombo produces for ordinary keys', () => {
    for (const c of ['mod+s', 'shift+1', '?', '+', 'mod++', 'f1', 'mod+shift+arrowleft', 'alt+t', 'delete', "mod+'", 'mod+;']) expect(isCombo(c), c).toBe(true);
    for (const c of ['', 'shift+mod+s', 'mod+S', 'a b']) expect(isCombo(c), c).toBe(false);
  });
});

// ----- custom shortcuts (CU-03) -------------------------------------------------------------------

describe('custom shortcuts', () => {
  const base = [act('a', ['mod+s']), act('b', ['mod+b', 'f2']), act('c')];

  it('overrides replace the keys of one action; untouched actions stay the same objects', () => {
    const out = applyShortcutOverrides(base, { b: ['mod+k'], c: ['x'] });
    expect(out[0]).toBe(base[0]);
    expect(out[1].keys).toEqual(['mod+k']);
    expect(out[2].keys).toEqual(['x']);
    expect(applyShortcutOverrides(base, EMPTY_OVERRIDES)).toBe(base);
  });

  it('assigning a key takes it away from the other action (no dead keys), add keeps the old ones', () => {
    const next = assignShortcut({}, base, 'c', 'mod+s');
    expect(next).toEqual({ a: [], c: ['mod+s'] });
    const eff = applyShortcutOverrides(base, next);
    expect(findConflicts(eff).size).toBe(0);
    expect(assignShortcut({}, base, 'b', 'f3', 'add')).toEqual({ b: ['mod+b', 'f2', 'f3'] });
    expect(conflictFor(base, 'c', 'f2')?.id).toBe('b');
    expect(conflictFor(base, 'b', 'f2')).toBeNull();
  });

  it('remove, reset one, normalise against the defaults', () => {
    let o = clearShortcut({}, 'a');
    expect(applyShortcutOverrides(base, o)[0].keys).toEqual([]);
    o = resetShortcut(o, 'a');
    expect(o).toEqual({});
    expect(normalizeOverrides({ a: ['mod+s'], b: ['mod+q'] }, base)).toEqual({ b: ['mod+q'] });
    expect(normalizeOverrides({ a: ['mod+s'] }, base)).toBe(EMPTY_OVERRIDES);
  });

  it('refuses keys the canvas, focus or tab switching use', () => {
    expect(reservedReason('escape', { web: false, tabs: true })).toBeTruthy();
    expect(reservedReason('shift+arrowup', { web: false, tabs: true })).toBeTruthy();
    expect(reservedReason('mod+3', { web: false, tabs: true })).toBeTruthy();
    expect(reservedReason('alt+3', { web: true, tabs: true })).toBeTruthy();
    expect(reservedReason('mod+3', { web: false, tabs: false })).toBeNull();
    expect(reservedReason('mod+shift+3', { web: false, tabs: true })).toBeNull();
  });

  it('export / import round trip; unknown ids and bad keys are skipped', () => {
    const text = exportShortcuts({ b: ['mod+q'], a: [] });
    expect(JSON.parse(text)).toMatchObject({ kind: 'kasnak-shortcuts', version: 1 });
    const res = importShortcuts(text.replace('"b"', '"b", "zzz": ["x"], "c": ["escape", "mod+e"], "dummy"'.slice(0, 3)), new Set(['a', 'b', 'c']), { web: false, tabs: true });
    expect(res?.overrides).toEqual({ a: [], b: ['mod+q'] });
    const res2 = importShortcuts(JSON.stringify({ kind: 'kasnak-shortcuts', version: 1, bindings: { zzz: ['x'], c: ['escape', 'mod+e'] } }), new Set(['a', 'b', 'c']), { web: false, tabs: true });
    expect(res2).toEqual({ overrides: { c: ['mod+e'] }, unknown: ['zzz'], rejected: ['escape'] });
    expect(importShortcuts('not json', new Set(), { web: false, tabs: true })).toBeNull();
    expect(importShortcuts('{"kind":"other"}', new Set(), { web: false, tabs: true })).toBeNull();
  });

  it('eventCombo keeps Shift for Shift+digit (Shift+1 = fit, Shift+2 = zoom to selection)', () => {
    expect(eventCombo(ev('!', { shiftKey: true, code: 'Digit1' }))).toBe('shift+1');
    expect(eventCombo(ev('"', { shiftKey: true, code: 'Digit2' }))).toBe('shift+2');
    expect(eventCombo(ev('1', { code: 'Digit1' }))).toBe('1');
    expect(eventCombo(ev('?', { shiftKey: true, code: 'Slash' }))).toBe('?');
    expect(eventCombo(ev('F1', { code: 'F1' }))).toBe('f1');
    expect(eventCombo(ev('!', { shiftKey: true, ctrlKey: true, code: 'Digit1' }))).toBe('mod+shift+1');
  });

  it('every default shortcut of the registry is reachable (no duplicates, nothing reserved)', async () => {
    const { c, uninstall } = await setup();
    const actions = createActions(c);
    const conflicts = [...findConflicts(actions).entries()].map(([k, a]) => `${k}: ${a.map((x) => x.id).join(', ')}`);
    expect(conflicts).toEqual([]);
    const reserved = actions.flatMap((a) => (a.keys ?? []).filter((k) => reservedReason(k, { web: false, tabs: c.tabsSupported })).map((k) => `${a.id}: ${k}`));
    expect(reserved).toEqual([]);
    uninstall();
    c.dispose();
  });
});

// ----- history (SE-09) ------------------------------------------------------------------------------

const doc = (revision: number, undo: string | null, redo: string | null): DocState => ({ revision, canUndo: undo !== null, canRedo: redo !== null, undoLabel: undo, redoLabel: redo });

describe('history tracking', () => {
  it('new steps, undo, redo, and a new step after undo drops the redo steps', () => {
    let m: HistoryModel = EMPTY_HISTORY;
    const states = [doc(0, null, null), doc(1, 'A', null), doc(2, 'B', null), doc(3, 'C', null)];
    for (let i = 1; i < states.length; i++) m = nextModel(m, states[i - 1], states[i]);
    expect(m).toMatchObject({ past: ['A', 'B', 'C'], future: [] });
    m = nextModel(m, states[3], doc(4, 'B', 'C')); // undo
    m = nextModel(m, doc(4, 'B', 'C'), doc(5, 'A', 'B')); // undo
    expect(m).toMatchObject({ past: ['A'], future: ['B', 'C'] });
    m = nextModel(m, doc(5, 'A', 'B'), doc(6, 'B', 'C')); // redo
    expect(m).toMatchObject({ past: ['A', 'B'], future: ['C'] });
    m = nextModel(m, doc(6, 'B', 'C'), doc(7, 'D', null)); // new step
    expect(m).toMatchObject({ past: ['A', 'B', 'D'], future: [] });
  });

  it('identical labels (several "Move" steps)', () => {
    let m = nextModel(EMPTY_HISTORY, doc(0, null, null), doc(1, 'Move', null));
    m = nextModel(m, doc(1, 'Move', null), doc(2, 'Move', null));
    m = nextModel(m, doc(2, 'Move', null), doc(3, 'Move', 'Move')); // undo
    expect(m).toMatchObject({ past: ['Move'], future: ['Move'] });
    m = nextModel(m, doc(3, 'Move', 'Move'), doc(4, null, 'Move')); // undo to the start
    expect(m).toMatchObject({ past: [], future: ['Move', 'Move'], older: false });
  });

  it('history from before tracking: older steps unknown, undo into them keeps the list right', () => {
    let m = modelFromState(doc(9, 'X', null));
    expect(m).toMatchObject({ past: ['X'], older: true });
    m = nextModel(m, doc(9, 'X', null), doc(10, 'W', 'X'));
    expect(m).toMatchObject({ past: ['W'], future: ['X'], older: true });
    m = nextModel(m, doc(10, 'W', 'X'), doc(11, null, 'W'));
    expect(m).toMatchObject({ past: [], future: ['W', 'X'], older: false });
    expect(nextModel(m, doc(11, null, 'W'), doc(0, null, null))).toBe(EMPTY_HISTORY);
  });

  it('jumpTo repeats undo / redo and stops when the engine has nothing more', async () => {
    let pos = 3;
    const api = { undo: async () => void pos--, redo: async () => void pos++, canUndo: () => pos > 0, canRedo: () => pos < 3 };
    const m: HistoryModel = { past: ['A', 'B', 'C'], future: [], older: false, newer: false };
    expect(await jumpTo(api, m, 1)).toBe(2);
    expect(pos).toBe(1);
    expect(await jumpTo(api, { ...m, past: ['A'], future: ['B', 'C'] }, 3)).toBe(2);
    expect(pos).toBe(3);
    expect(await jumpTo(api, m, 0, true)).toBe(3);
    expect(pos).toBe(0);
  });

  it('with the controller: labels per step, jump back and forward, per tab', async () => {
    const { c, store, uninstall } = await setup();
    await c.addObjects([square(0)], 'k:cmd.add|{"name":"One"}');
    await c.addObjects([square(30)], 'k:cmd.add|{"name":"Two"}');
    await c.addObjects([square(60)], 'k:cmd.add|{"name":"Three"}');
    await c.settled();
    expect(store.getState().history.past).toHaveLength(3);
    await jumpHistory(c, 1);
    await c.settled();
    expect(store.getState().design?.objects).toHaveLength(1);
    expect(store.getState().history).toMatchObject({ past: ['k:cmd.add|{"name":"One"}'] });
    expect(store.getState().history.future).toHaveLength(2);
    await jumpHistory(c, 3);
    await c.settled();
    expect(store.getState().design?.objects).toHaveLength(3);
    // a new tab has its own (empty) history; switching back restores this one
    if (c.tabsSupported) {
      const tab1 = store.getState().activeTab;
      await c.newTab();
      await c.settled();
      expect(store.getState().history.past).toHaveLength(0);
      await c.activateTab(tab1);
      await c.settled();
      expect(store.getState().history.past).toHaveLength(3);
    }
    uninstall();
    c.dispose();
  });
});

// ----- grid (CV-04) -----------------------------------------------------------------------------------

describe('grid', () => {
  it('adaptive steps in mm and inches', () => {
    expect(adaptiveSteps(4, 'mm')).toEqual({ minor: 5, major: 10 });
    const inch = adaptiveSteps(4, 'in');
    expect(inch.minor).toBeCloseTo(MM_PER_INCH / 8); // 1/8 in ≥ 3 mm
    expect(inch.major).toBeCloseTo(MM_PER_INCH / 2);
  });

  it('fixed spacing with a major line every n; dense minor lines are hidden, majors thinned', () => {
    const prefs = { auto: false, spacing: 2, majorEvery: 5 };
    expect(gridSpacing(prefs, 4, 'mm')).toEqual({ minor: 2, major: 10 });
    expect(visibleGrid(prefs, 4, 'mm')).toEqual({ minor: 2, major: 10 });
    expect(visibleGrid(prefs, 1, 'mm')).toEqual({ minor: null, major: 20 });
    expect(gridSnapStep({ gridPrefs: prefs, view: { zoom: 0.5 }, lengthUnit: 'mm' })).toBe(2);
    expect(gridSnapStep({ gridPrefs: { ...prefs, auto: true }, view: { zoom: 4 }, lengthUnit: 'mm' })).toBe(5);
  });
});

// ----- density map (CV-23) --------------------------------------------------------------------------

function fillBuffer(spacing: number, passes: number): ArrayBuffer {
  const recs: { x: number; y: number; kind: number; block: number }[] = [{ x: 0, y: 0, kind: CMD_JUMP, block: 0 }];
  // back-and-forth rows like a tatami fill
  for (let p = 0; p < passes; p++)
    for (let r = 0, y = 0; y <= 10 + 1e-9; r++, y += spacing) {
      const [a, b] = r % 2 ? [10, 0] : [0, 10];
      recs.push({ x: a, y, kind: CMD_STITCH, block: 0 }, { x: b, y, kind: CMD_STITCH, block: 0 });
    }
  return encodeBuffer(recs);
}

describe('density grid', () => {
  it('one pass of 0.4 mm rows is one layer, two passes two', () => {
    const one = densityGridFromBuffer(fillBuffer(0.4, 1), 1);
    expect(layersAt(one, 5, 5)).toBe(1);
    const two = densityGridFromBuffer(fillBuffer(0.4, 2), 1);
    expect(layersAt(two, 5, 5)).toBe(2);
    expect(layersAt(two, 50, 50)).toBeNull();
    expect(densitySummary(two).max).toBeGreaterThanOrEqual(2);
  });

  it('empty pattern → empty grid; colours by bins', () => {
    expect(densityGridFromBuffer(new ArrayBuffer(0), 1)).toMatchObject({ cols: 0, rows: 0 });
    expect(densityColor(0)[3]).toBe(0);
    expect(densityColor(1)).not.toEqual(densityColor(5));
    expect(densityColor(200)).toEqual(densityColor(7));
  });
});

// ----- oval hoops (HO-03) ------------------------------------------------------------------------------

describe('oval hoops', () => {
  const oval = { width: 100, height: 60, shape: 'oval' as const };
  const rect = { width: 100, height: 60 };
  it('inside the field and fit scale', () => {
    expect(insideField(oval, 49, 0)).toBe(true);
    expect(insideField(oval, 40, 25)).toBe(false); // outside the ellipse, inside the box
    expect(insideField(rect, 40, 25)).toBe(true);
    expect(fitScaleFor(rect, 200, 30, 0)).toBeCloseTo(0.5);
    // a 60 × 36 box fits the 100 × 60 ellipse when its corners are on it: k = 1 / √(0.3² + 0.3²·…)
    const k = fitScaleFor(oval, 100, 60, 0, 10);
    expect(k).toBeCloseTo(1 / Math.SQRT2);
    expect(rectInField(oval, { min: { x: -30, y: -18 }, max: { x: 30, y: 18 } })).toBe(true);
    expect(rectInField(oval, { min: { x: -45, y: -25 }, max: { x: 45, y: 25 } })).toBe(false);
  });

  it('stitches leaving the oval are traced', () => {
    const d = decodeBuffer(encodeBuffer([
      { x: 0, y: 0, kind: CMD_STITCH, block: 0 },
      { x: 10, y: 0, kind: CMD_STITCH, block: 0 },
      { x: 45, y: 25, kind: CMD_STITCH, block: 0 },
    ]));
    expect(outOfOvalPath(d, 50, 30)).toBe('M10.00 0.00L45.00 25.00');
  });
});

// ----- garment underlay (CV-16) -----------------------------------------------------------------------

describe('garment underlay geometry', () => {
  it('the placement centre lands on the hoop centre; a rotated placement is upright', () => {
    const g = getGarment('tshirt-front')!;
    const chest = g.placements.find((p) => p.id === 'left-chest')!;
    const s = garmentScene({ on: true, garmentId: g.id, placementId: chest.id, color: '#ffffff', opacity: 1 })!;
    const p = itemToDesignPoint(s.matrix, chest.center.x, chest.center.y);
    expect(p.x).toBeCloseTo(0);
    expect(p.y).toBeCloseTo(0);
    const sleeve = g.placements.find((x) => (x.rotationDeg ?? 0) !== 0);
    if (sleeve) {
      const r = garmentScene({ on: true, garmentId: g.id, placementId: sleeve.id, color: '#ffffff', opacity: 1 })!;
      // a point to the right of the sleeve centre along its own axis maps onto +x
      const rad = ((sleeve.rotationDeg ?? 0) * Math.PI) / 180;
      const q = itemToDesignPoint(r.matrix, sleeve.center.x + 10 * Math.cos(rad), sleeve.center.y + 10 * Math.sin(rad));
      expect(q.x).toBeCloseTo(10);
      expect(q.y).toBeCloseTo(0);
    }
  });
});

// ----- display filters → renderer (CV-10, CV-09, CV-23) ------------------------------------------

describe('display filters', () => {
  it('map to renderer options; density dims the stitches', () => {
    expect(displayRenderOptions({ display: DEFAULT_DISPLAY })).toEqual({ showStitches: true, needlePoints: false, functionMarkers: false, showJumps: false, flatShading: FLAT_THREAD_SHADING });
    expect(displayRenderOptions({ display: { ...DEFAULT_DISPLAY, density: true, threadLook: false } })).toMatchObject({ dimmed: true, flatShading: 0 });
  });

  it('per tab: a new tab starts with the last choice (density off); View ▸ Jumps is the connectors filter', async () => {
    const { c, store, uninstall } = await setup();
    setDisplay(c, { needlePoints: true, density: true });
    expect(store.getState().display).toMatchObject({ needlePoints: true, density: true });
    c.setPref('showJumps', true);
    expect(store.getState().display.connectors).toBe(true);
    setDisplay(c, { connectors: false });
    expect(store.getState().showJumps).toBe(false);
    if (c.tabsSupported) {
      const tab1 = store.getState().activeTab;
      await c.newTab();
      await c.settled();
      expect(store.getState().display).toMatchObject({ needlePoints: true, density: false });
      setDisplay(c, { needlePoints: false });
      await c.activateTab(tab1);
      await c.settled();
      expect(store.getState().display).toMatchObject({ needlePoints: true, density: true });
    }
    uninstall();
    c.dispose();
  });

  it('density map: fetched for each new pattern while on, dropped when off', async () => {
    const { c, store, engine, uninstall } = await setup();
    await c.addObjects([square(0)], 'Add');
    await c.settled();
    let calls = 0;
    const orig = engine.densityGrid!.bind(engine);
    engine.densityGrid = (cell: number) => {
      calls++;
      return orig(cell);
    };
    setDisplay(c, { density: true });
    await new Promise((r) => setTimeout(r, 30));
    expect(store.getState().densityGrid?.revision).toBe(store.getState().doc.revision);
    const before = calls;
    await c.addObjects([square(40)], 'Add');
    await c.settled();
    await new Promise((r) => setTimeout(r, 30));
    expect(calls).toBeGreaterThan(before);
    expect(store.getState().densityGrid?.revision).toBe(store.getState().doc.revision);
    setDisplay(c, { density: false });
    expect(store.getState().densityGrid).toBeNull();
    uninstall();
    c.dispose();
  });
});

// ----- quick strip, UI scale ------------------------------------------------------------------------

describe('quick strip and UI scale', () => {
  it('pin, move, unpin; saved', async () => {
    const { c, store, engine, uninstall } = await setup();
    expect(pinAction(c, 'file.save')).toBe(true);
    pinAction(c, 'edit.undo');
    moveQuick(c, 'edit.undo', -1);
    expect(store.getState().quickStrip).toEqual(['edit.undo', 'file.save']);
    unpinAction(c, 'edit.undo');
    expect(store.getState().quickStrip).toEqual(['file.save']);
    expect(await engine.host.loadSetting('ui.quickStrip')).toEqual(['file.save']);
    uninstall();
    c.dispose();
  });

  it('scale steps', () => {
    expect(stepScale(1, 1)).toBe(1.1);
    expect(stepScale(1, -1)).toBe(0.9);
    expect(stepScale(1.5, 1)).toBe(1.5);
  });

  it('custom shortcuts are loaded from the host and saved', async () => {
    const { c, store, engine, uninstall } = await setup({ settings: { [SETTINGS.firstRun]: true, 'ui.shortcuts': { 'file.save': ['mod+shift+k'] } } });
    await new Promise((r) => setTimeout(r, 10));
    expect(store.getState().shortcutOverrides).toEqual({ 'file.save': ['mod+shift+k'] });
    setShortcutOverrides(c, { 'file.open': [] });
    expect(await engine.host.loadSetting('ui.shortcuts')).toEqual({ 'file.open': [] });
    uninstall();
    c.dispose();
  });
});

// ----- one-click fixes (CV-22) ----------------------------------------------------------------------

describe('one-click fixes', () => {
  const warn = (code: string, object: string | null = null): Warning => ({ severity: 'warning', code, message: code, object, position: null });

  it('maps codes to actions: hoop, auto-sequence, tiny objects, satin → fill, select', async () => {
    const { c, store, uninstall } = await setup();
    const a = square(0, 1, 'Tiny');
    const b = square(10, 20, 'Big');
    await c.addObjects([a, b], 'Add');
    await c.settled();
    const ids = (w: Warning) => fixesFor(c, w, [w]).map((f) => f.id);
    expect(ids(warn('too_many_trims'))).toEqual(['autoSequence']);
    expect(ids(warn('satin_too_wide', b.id))).toEqual(['toFill', 'select']);
    expect(ids(warn('unknown_fabric'))).toEqual(['designSettings']);
    expect(ids(warn('density_too_high', b.id))).toEqual(['select']);
    // tiny objects: remove all flagged ones in one step
    const tiny = warn('tiny_object', a.id);
    const fix = fixesFor(c, tiny, [tiny]).find((f) => f.id === 'removeTiny')!;
    await fix.run();
    await c.settled();
    expect(store.getState().design?.objects.map((o) => o.name)).toEqual(['Big']);
    expect(store.getState().doc.undoLabel).toBe('k:cmd.delete');
    uninstall();
    c.dispose();
  });

  it('small lettering: Kasnak Small, or the font’s smallest size; stacked fills: turn the upper rows', async () => {
    const { c, store, uninstall } = await setup();
    const text = newObject({ type: 'text', ...defaultTextSpec(), text: 'Ab', height_mm: 5 }, defaultStitch('satin'), 0, 'T');
    const lower = square(0, 30, 'Lower');
    const upper = square(10, 10, 'Upper');
    await c.addObjects([text, lower, upper], 'Add');
    await c.settled();
    const small: Warning = { ...warn('text_below_font_range', text.id), message: 'Lettering "T" is 5.0 mm high; its font sews well from 6.5 mm and smaller letters fill in. Use Kasnak Small for this size, or make it 6.5 mm.' };
    expect(fixesFor(c, small, [small]).map((f) => f.id)).toEqual(['smallFont', 'biggerText', 'select']);
    await fixesFor(c, small, [small])[0].run();
    await c.settled();
    const t = store.getState().design!.objects.find((o) => o.id === text.id)!;
    expect(t.shape.type === 'text' && t.shape.font).toEqual({ source: 'builtin', name: 'kasnak-small' });
    const stacked: Warning = { ...warn('fills_same_direction', upper.id), severity: 'info', message: 'Fill "Upper" lies on "Lower" with its rows running the same way: the rows sink into each other and both pull the same way. Turn "Upper" to 135°.' };
    const turn = fixesFor(c, stacked, [stacked])[0];
    expect(turn.id).toBe('turnFill');
    await turn.run();
    await c.settled();
    const u = store.getState().design!.objects.find((o) => o.id === upper.id)!;
    expect(u.stitch.type === 'fill' && u.stitch.angle_deg).toBe(135);
    uninstall();
    c.dispose();
  });

  it('fit to hoop scales and centres the whole design in one step; oval hoops use the ellipse', async () => {
    const { c, store, uninstall } = await setup();
    const hoop = currentHoop(store.getState())!;
    await c.addObjects([square(0, hoop.width * 2, 'Huge')], 'Add');
    await c.settled();
    expect(fixesFor(c, warn('hoop_too_small'), []).map((f) => f.id)).toContain('fitHoop');
    await fitDesignToHoop(c, true);
    await c.settled();
    const b = Object.values(store.getState().bounds)[0];
    expect(b.max.x - b.min.x).toBeLessThanOrEqual(hoop.width);
    expect((b.min.x + b.max.x) / 2).toBeCloseTo(0, 1);
    expect((b.min.y + b.max.y) / 2).toBeCloseTo(0, 1);
    // an oval custom hoop: the box corners must end up inside the ellipse
    const s = store.getState().design!.settings;
    await c.setSettings({ custom_hoop: { id: 'oval-1', name: 'Oval', width: 100, height: 60, shape: 'oval' }, hoop: 'oval-1' });
    await c.settled();
    expect(currentHoop(store.getState())?.shape).toBe('oval');
    await fitDesignToHoop(c, true);
    await c.settled();
    const b2 = Object.values(store.getState().bounds)[0];
    expect(rectInField({ width: 100, height: 60, shape: 'oval' }, b2)).toBe(true);
    void s;
    uninstall();
    c.dispose();
  });
});

// ----- context help (HL-05) ---------------------------------------------------------------------------

describe('context help', () => {
  it('tool, panel and fallback topics, with the current shortcuts', async () => {
    const i18n = createI18n('en');
    const t = i18n.t.bind(i18n);
    const actions = [act('tool.rect', ['r']), act('help.context', ['f1'])];
    const rect = helpContent(t, 'tool.rect', actions);
    expect(rect.title).toBe('Rectangle');
    expect(rect.what).toMatch(/rectangle/i);
    expect(rect.steps.length).toBeGreaterThan(1);
    expect(rect.keys.map((k) => k.combos[0])).toEqual(['r', 'f1']);
    // a tool without its own help text falls back to its status-bar hint
    const hole = helpContent(t, 'tool.measure', actions);
    expect(hole.what).toBeTruthy();
    const panel = helpContent(t, 'panel.sequence', actions);
    expect(panel.kind).toBe('panel');
    expect(panel.steps.length).toBeGreaterThan(0);
    await i18n.changeLanguage('tr');
    expect(helpContent(t, 'tool.rect', actions).what).toMatch(/dikdörtgen/i);
  });

  it('topic: focused panel first, else the active tool', () => {
    const host = document.createElement('div');
    host.innerHTML = '<div class="k-right"><input id="f" /></div><div class="k-sequence"><button id="s"></button></div><button class="k-tool-btn" aria-label="Pen" id="t"></button>';
    document.body.appendChild(host);
    const st = { tool: 'select' as const, selection: [] };
    expect(topicFor(host.querySelector('#f'), st)).toBe('panel.design');
    expect(topicFor(host.querySelector('#f'), { ...st, selection: ['x'] })).toBe('panel.object');
    expect(topicFor(host.querySelector('#s'), st)).toBe('panel.sequence');
    expect(topicFor(host.querySelector('#t'), st, (l) => (l === 'Pen' ? 'pen' : null))).toBe('tool.pen');
    expect(topicFor(null, st)).toBe('tool.select');
    host.remove();
  });
});

describe('density map hover: threads under the pointer (CV-23)', () => {
  it('lists the colour blocks whose stitches cross the hovered cell, in sewing order, each once', () => {
    const grid: DensityGrid = { origin: { x: 0, y: 0 }, cell: 1, cols: 10, rows: 10, layers: new Uint8Array(100).fill(1) };
    // block 2 crosses cell (5, 5) first, then block 0 twice, block 1 stays far away
    const lines: [number, number, number, number, number][] = [
      [0, 5.5, 9, 5.5, 2],
      [8, 1, 9, 1, 1],
      [5.5, 0, 5.5, 9, 0],
      [5.25, 0, 5.25, 9, 0],
    ];
    const segs: SegmentList = {
      count: lines.length,
      coords: Float32Array.from(lines.flatMap(([a, b, c, d]) => [a, b, c, d])),
      block: Uint32Array.from(lines.map((l) => l[4])),
      cmd: Uint32Array.from(lines.map((_, i) => i)),
      run: new Uint32Array(lines.length),
    };
    expect(blocksAt(segs, grid, 5.4, 5.4)).toEqual([2, 0]);
    expect(blocksAt(segs, grid, 8.5, 1.2)).toEqual([1]);
    // a stitch just outside the cell still counts when its thread (0.4 mm) touches it
    expect(blocksAt(segs, grid, 4.9, 1.5)).toEqual([]);
    expect(blocksAt(segs, grid, 4.9, 5.0)).toEqual([2]);
    expect(blocksAt(segs, grid, 20, 20)).toEqual([]);
  });
});
