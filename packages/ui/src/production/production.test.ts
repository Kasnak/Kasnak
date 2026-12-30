// ui-production (K3): colourways, palette followers, charts, harmony, usage, needles, reports,
// exports, vector export, reverse direction, new-object defaults, AI improve, "Why?" texts —
// against the mock engine.

import { describe, expect, it, vi } from 'vitest';
import { defaultSatin, defaultStitch, type Design, type KObject, type Path, type Thread } from '@kasnak/engine-api';
import { createI18n } from '../i18n';
import { en } from '../i18n/en';
import { tr } from '../i18n/tr';
import { createMockEngine, type MockEngineOptions } from '../testing/mockEngine';
import { Controller, SETTINGS } from '../store/controller';
import { createAppStore } from '../store/store';
import { makePathObject } from '../lib/objects';
import { rectanglePath } from '../lib/shapes';
import { cmdLabel, displayLabel } from '../app/labels';
import { removeUnusedThreads } from '../arrange/threads';
import { installProduction, loadProductionPrefs } from './install';
import {
  activeColorway,
  addColorway,
  colorwayPalette,
  deleteColorway,
  effectiveFabric,
  makeMainColorway,
  normalizeThreads,
  renameColorway,
  sameThread,
  setActiveColorway,
  setColorwayThread,
  setFabricColour,
  viewPalette,
  withColorwayView,
} from './colorways';
import { defaultSplitIds, derangement, paletteSources, shuffleColours, splitSlot, splitSlotCommands, withPaletteFollowers } from './palette';
import { addToStash, chartConversion, chartToCsv, conversionTable, mergeCharts, parseChartFile, parseCsvDetailed, parseCsvThreads, parseKasthreads, readChartFile, serializeKasthreads, setUserCharts, splitCsvLine, STASH_ID } from './charts';
import { harmonySuggestions, harmonyTargets, hexToHsl, hslToHex } from './harmony';
import { estimateUsage, shoppingCsv, shoppingList, usageRows } from './usage';
import { needleMatch, rethreadNeeded, setNeedles, suggestNeedles, markLoaded } from './needles';
import { buildReportRequest, bytesToDataUrl, dataUrlBytes, makeReport, saveReportSettings } from './reports';
import { exportRememberedSet, formatLimitWarning, recordExport, runExport, saveExportSet, siblingPath } from './exports';
import { exportVectorFile, hasApplique } from './vector';
import { reverseObject, reversePath, reverseSelection } from './direction';
import { applyObjectDefaults, mergeStitchDefault, storeAsDefault } from './newDefaults';
import { askAiImprove } from './aiImprove';
import { WHY_CODES, whyKeys } from './warnings';
import { PROD_SETTINGS, sanitizeCharts, sanitizeHistory, sanitizeNewDefaults, sanitizeReportSettings } from './state';
import { createProductionActions, cycleColorway } from './actions';
import { updateToCurrentDefaults } from '../components/panels/DefaultsNotice';
import { DEFAULTS_VERSION, defaultLocks } from '@kasnak/engine-api';

const square = (x = 0, thread = 0, size = 20, name = `Square ${x}`): KObject => makePathObject(rectanglePath({ x, y: 0 }, { x: x + size, y: size }), thread, name);
const line = (thread = 0): KObject => {
  const path: Path = { subpaths: [{ closed: false, nodes: [{ p: { x: -20, y: 0 }, kind: 'corner' }, { p: { x: 0, y: 5 }, kind: 'corner' }, { p: { x: 20, y: 0 }, kind: 'corner' }] }] };
  return makePathObject(path, thread, 'Line', defaultStitch('run'));
};

async function setup(objects: KObject[] = [square(0, 0), square(30, 1), square(60, 0)], opts: MockEngineOptions = {}, patch: Partial<Design> = {}) {
  const base = createMockEngine().mock.getDesign();
  const design: Design = { ...base, objects, ...patch };
  const engine = createMockEngine({ ...opts, design, settings: { [SETTINGS.firstRun]: true, ...(opts.settings ?? {}) } });
  const store = createAppStore();
  const c = new Controller(engine, store, createI18n('en'));
  const uninstall = installProduction(c);
  await c.init();
  await c.settled();
  await loadProductionPrefs(c);
  const d = () => engine.mock.getDesign();
  const done = async () => {
    await c.settled();
    await c.settled();
  };
  return { engine, store, c, d, done, uninstall };
}

const navy: Thread = { color: '#1f2a5c', name: 'Navy', brand: 'Mock', code: '2001' };
const gold: Thread = { color: '#d4a017', name: 'Gold', brand: 'Mock', code: '2002' };

// ----- colourways (CO-08, D-49) -------------------------------------------------------------------------

describe('colourways', () => {
  it('overrides palette slots sparsely and normalises', () => {
    const pal: Thread[] = [{ color: '#000000', name: 'Black' }, { color: '#ffffff', name: 'White' }, { color: '#ff0000', name: 'Red' }];
    expect(colorwayPalette(pal, { name: 'x', threads: [null, navy] })).toEqual([pal[0], navy, pal[2]]);
    expect(normalizeThreads([{ ...pal[0] }, null, gold, null], pal)).toEqual([null, null, gold]);
    expect(normalizeThreads([null, null], pal)).toEqual([]);
    expect(sameThread({ color: '#ABCDEF', name: 'A ' }, { color: '#abcdef', name: 'a' })).toBe(true);
    expect(sameThread({ color: '#abcdef', name: 'A', code: '1' }, { color: '#abcdef', name: 'A', code: '2' })).toBe(false);
  });

  it('adds a colourway as one undo step, shows it, and the canvas pattern uses its threads', async () => {
    const { store, c, d, done } = await setup();
    expect(await addColorway(c)).toBe(true);
    await done();
    expect(d().colorways).toHaveLength(1);
    expect(d().colorways![0].name).toBe('Colourway 1');
    expect(store.getState().productionDoc.colorway).toBe(0);
    expect(displayLabel(c.t, store.getState().doc.undoLabel)).toBe('Add colourway');
    // Change slot 0 in the colourway: the palette stays, the pattern shows navy.
    await setColorwayThread(c, 0, 0, navy);
    await done();
    expect(d().palette[0].color).toBe('#1b1b1b');
    expect(d().colorways![0].threads[0]).toMatchObject({ color: navy.color });
    expect(store.getState().pattern!.threads.map((t) => t.color)).toContain(navy.color);
    expect(viewPalette(store.getState())[0].color).toBe(navy.color);
    // Back to main: the pattern has the palette colours again.
    setActiveColorway(c, null);
    await done();
    expect(store.getState().pattern!.threads.map((t) => t.color)).not.toContain(navy.color);
    c.dispose();
  });

  it('wraps live previews so they show the viewed colourway', async () => {
    const { store, c, done } = await setup();
    await addColorway(c);
    await setColorwayThread(c, 0, 1, gold);
    await done();
    const d = store.getState().design!;
    const cmd = withColorwayView(store.getState(), { type: 'update_object', object: { ...d.objects[0] } });
    expect(cmd.type).toBe('batch');
    c.preview({ type: 'update_object', object: { ...d.objects[1], transform: [1, 0, 0, 1, 5, 0] } });
    await new Promise((r) => setTimeout(r, 20));
    expect(store.getState().previewPattern!.threads.map((t) => t.color)).toContain(gold.color);
    c.cancelPreview();
    c.dispose();
  });

  it('renames, duplicates, moves, deletes and makes a colourway the main palette', async () => {
    const { store, c, d, done } = await setup();
    await addColorway(c);
    await setColorwayThread(c, 0, 0, navy);
    await renameColorway(c, 0, 'Navy look');
    await addColorway(c, 0); // duplicate
    await done();
    expect(d().colorways!.map((cw) => cw.name)).toEqual(['Navy look', 'Navy look copy']);
    expect(store.getState().productionDoc.colorway).toBe(1);
    await deleteColorway(c, 1);
    await done();
    expect(d().colorways).toHaveLength(1);
    expect(store.getState().productionDoc.colorway).toBeNull();
    // Make main: palette slot 0 becomes navy, the colourway holds the old black.
    await makeMainColorway(c, 0);
    await done();
    expect(d().palette[0].color).toBe(navy.color);
    expect(d().colorways![0].threads[0]!.color).toBe('#1b1b1b');
    await c.undo();
    await done();
    expect(d().palette[0].color).toBe('#1b1b1b');
    c.dispose();
  });

  it('drops a viewed colourway that undo removed', async () => {
    const { store, c, done } = await setup();
    await addColorway(c);
    await done();
    expect(store.getState().productionDoc.colorway).toBe(0);
    await c.undo();
    await done();
    expect(store.getState().productionDoc.colorway).toBeNull();
    expect(activeColorway(store.getState())).toBeNull();
    c.dispose();
  });

  it('cycles colourways main → 1 → 2 → main', async () => {
    const { store, c, done } = await setup();
    await addColorway(c);
    await addColorway(c, null);
    setActiveColorway(c, null);
    await done();
    cycleColorway(c, 1);
    expect(store.getState().productionDoc.colorway).toBe(0);
    cycleColorway(c, 1);
    expect(store.getState().productionDoc.colorway).toBe(1);
    cycleColorway(c, 1);
    expect(store.getState().productionDoc.colorway).toBeNull();
    cycleColorway(c, -1);
    expect(store.getState().productionDoc.colorway).toBe(1);
    c.dispose();
  });
});

describe('fabric colour (CO-08)', () => {
  it('belongs to the design (undoable) and per colourway; the old view preference is the default', async () => {
    const { store, c, d, done } = await setup(undefined, { settings: { [SETTINGS.fabricColor]: '#3e5c86' } });
    expect(store.getState().fabricDefault).toBe('#3e5c86');
    expect(store.getState().fabricColor).toBe('#3e5c86');
    c.setFabricColor('#26282c'); // View ▸ Fabric colour
    await done();
    expect(d().settings.fabric_color).toBe('#26282c');
    expect(store.getState().fabricColor).toBe('#26282c');
    await addColorway(c);
    await done();
    expect(effectiveFabric(store.getState())).toBe('#26282c'); // inherits
    await setFabricColour(c, '#f4f1ea');
    await done();
    expect(d().colorways![0].fabric_color).toBe('#f4f1ea');
    expect(d().settings.fabric_color).toBe('#26282c');
    expect(store.getState().fabricColor).toBe('#f4f1ea');
    setActiveColorway(c, null);
    expect(store.getState().fabricColor).toBe('#26282c');
    await c.undo(); // colourway fabric
    await c.undo(); // add colourway
    await c.undo(); // design fabric
    await done();
    expect(d().settings.fabric_color ?? null).toBeNull();
    expect(store.getState().fabricColor).toBe('#3e5c86');
    c.dispose();
  });
});

// ----- palette structure (D-49, CO-10, CO-11) ---------------------------------------------------------------

describe('palette followers (D-49)', () => {
  it('infers moved slots and keeps recolours in place', () => {
    const base = createMockEngine().mock.getDesign();
    const d: Design = { ...base, objects: [square(0, 0), square(30, 2)] };
    // Remove slot 1 (no objects move).
    const removed = { type: 'set_palette' as const, palette: d.palette.filter((_, i) => i !== 1) };
    expect(paletteSources(d, removed)!.slice(0, 3)).toEqual([0, 2, 3]);
    // Recolour slot 0: identity.
    const recolour = { type: 'set_palette' as const, palette: d.palette.map((t, i) => (i === 0 ? navy : t)) };
    expect(paletteSources(d, recolour)).toEqual(d.palette.map((_, i) => i));
  });

  it('removing a thread updates the colourways and the needle map in the same undo step', async () => {
    const { c, d, done, store } = await setup([square(0, 0), square(30, 1), square(60, 2)]);
    await addColorway(c);
    await setColorwayThread(c, 0, 2, gold);
    await setNeedles(c, [3, 1, 2]);
    await done();
    await c.removeThread(1, 0);
    await done();
    expect(d().palette).toHaveLength(9);
    expect(d().colorways![0].threads[1]).toMatchObject({ color: gold.color }); // old slot 2 → 1
    expect(d().settings.needles).toEqual([3, 2]);
    expect(displayLabel(c.t, store.getState().doc.undoLabel)).toBe(c.t('cmd.removeThread'));
    await c.undo();
    await done();
    expect(d().colorways![0].threads[2]).toMatchObject({ color: gold.color });
    expect(d().settings.needles).toEqual([3, 1, 2]);
    c.dispose();
  });

  it('covers commands built elsewhere (remove unused threads)', async () => {
    const { c, d, done } = await setup([square(0, 0), square(30, 5)]);
    await addColorway(c);
    await setColorwayThread(c, 0, 5, navy);
    await done();
    await removeUnusedThreads(c);
    await done();
    expect(d().palette).toHaveLength(2);
    expect(d().colorways![0].threads[1]).toMatchObject({ color: navy.color });
    c.dispose();
  });

  it('leaves commands alone when the design has no colourways or needles', () => {
    const d = createMockEngine().mock.getDesign();
    const cmd = { type: 'set_palette' as const, palette: d.palette.slice(1) };
    expect(withPaletteFollowers(d, cmd)).toBe(cmd);
  });
});

describe('split a slot (CO-10)', () => {
  it('gives the chosen objects their own copy of the thread right after it', async () => {
    const { c, d, done, store } = await setup([square(0, 0), square(30, 1), square(60, 0), square(90, 2)]);
    await addColorway(c);
    await setColorwayThread(c, 0, 0, navy);
    await setNeedles(c, [4, 5, 6]);
    await done();
    const design = d();
    expect(defaultSplitIds(design, 0, [])).toEqual([design.objects[2].id]); // the second block of slot 0
    expect(splitSlotCommands(design, 99, [])).toEqual([]);
    expect(await splitSlot(c, 0, [design.objects[2].id])).toBe(true);
    await done();
    const after = d();
    expect(after.palette).toHaveLength(11);
    expect(after.palette[1]).toEqual(after.palette[0]);
    expect(after.objects.map((o) => o.thread)).toEqual([0, 2, 1, 3]);
    expect(after.colorways![0].threads[1]).toMatchObject({ color: navy.color });
    expect(after.settings.needles).toEqual([4, 4, 5, 6]);
    expect(store.getState().activeThread).toBe(1);
    expect(displayLabel(c.t, store.getState().doc.undoLabel)).toBe('Split thread');
    // Now the colourway can give the split part its own colour.
    await setColorwayThread(c, 0, 1, gold);
    await done();
    expect(d().colorways![0].threads.slice(0, 2).map((t) => t?.color)).toEqual([navy.color, gold.color]);
    c.dispose();
  });
});

describe('shuffle colours (CO-11)', () => {
  it('derangement never keeps an element in place', () => {
    for (let n = 2; n < 9; n++) {
      const p = derangement(n);
      expect([...p].sort()).toEqual(Array.from({ length: n }, (_, i) => i));
      p.forEach((v, i) => expect(v).not.toBe(i));
    }
  });

  it('moves the used threads around as one undo step (palette or viewed colourway)', async () => {
    const { c, d, done } = await setup([square(0, 0), square(30, 1), square(60, 2)]);
    const before = d().palette.map((t) => t.color);
    expect(await shuffleColours(c, () => 0.3)).toBe(true);
    await done();
    const after = d().palette.map((t) => t.color);
    expect(after.slice(0, 3).sort()).toEqual(before.slice(0, 3).sort());
    after.slice(0, 3).forEach((col, i) => expect(col).not.toBe(before[i]));
    expect(after.slice(3)).toEqual(before.slice(3));
    expect(d().objects.map((o) => o.thread)).toEqual([0, 1, 2]);
    // In a colourway: the palette stays.
    await addColorway(c);
    await done();
    const pal = d().palette;
    await shuffleColours(c, () => 0.7);
    await done();
    expect(d().palette).toEqual(pal);
    expect(d().colorways![0].threads.filter(Boolean)).toHaveLength(3);
    c.dispose();
  });
});

// ----- charts (CO-05, CO-06) --------------------------------------------------------------------------------

describe('thread charts', () => {
  it('parses CSV with headers, without headers, RGB columns, semicolons and quotes', () => {
    expect(splitCsvLine('"a, b",c,"d ""x"""', ',')).toEqual(['a, b', 'c', 'd "x"']);
    const a = parseCsvThreads('Code,Name,Hex,Brand\n1001,Red,#FF0000,Isa\n1002,"Sky, light",00aaff,Isa\nbad,row,zz,\n');
    expect(a).toEqual([
      { color: '#ff0000', name: 'Red', code: '1001', brand: 'Isa' },
      { color: '#00aaff', name: 'Sky, light', code: '1002', brand: 'Isa' },
    ]);
    const b = parseCsvThreads('name;r;g;b\nGrass;0;128;0\n');
    expect(b).toEqual([{ color: '#008000', name: 'Grass' }]);
    const c = parseCsvThreads('2203\tBlush\t#f4c2c2\n2204\tPlum\t#8e4585\n');
    expect(c.map((t) => [t.code, t.name, t.color])).toEqual([
      ['2203', 'Blush', '#f4c2c2'],
      ['2204', 'Plum', '#8e4585'],
    ]);
    const d = parseCsvThreads('Lemon,255,247,0\n');
    expect(d).toEqual([{ color: '#fff700', name: 'Lemon' }]);
  });

  it('reads and writes .kasthreads and imports through parseChartFile', () => {
    const chart = { id: 'user-x', name: 'Mine', threads: [navy, gold] };
    const bytes = serializeKasthreads(chart);
    expect(parseKasthreads(new TextDecoder().decode(bytes))).toEqual({ name: 'Mine', threads: [navy, gold] });
    expect(JSON.parse(new TextDecoder().decode(bytes)).threads).toHaveLength(2); // where the engine looks for them
    const upTo091 = new TextEncoder().encode(JSON.stringify({ format: 'kasnak-threads', version: 1, chart: { name: 'Mine', threads: [navy, gold] } }));
    expect(parseChartFile('mine.kasthreads', upTo091).threads).toEqual([navy, gold]);
    const parsed = parseChartFile('mine.kasthreads', bytes);
    expect(parsed.id.startsWith('user-')).toBe(true);
    expect(parsed.threads).toHaveLength(2);
    const csv = parseChartFile('Shop threads.csv', new TextEncoder().encode(chartToCsv(chart)));
    expect(csv.name).toBe('Shop threads');
    expect(csv.threads).toEqual([navy, gold]);
    expect(() => parseChartFile('empty.csv', new TextEncoder().encode('nothing here'))).toThrow();
  });

  it('converts between charts with the nearest thread', () => {
    const to: Thread[] = [{ color: '#000000', name: 'K' }, { color: '#ff0000', name: 'R' }, { color: '#0000ff', name: 'B' }];
    const rows = conversionTable([{ color: '#ee1111', name: 'red-ish' }, { color: '#111122', name: 'ink' }], to);
    expect(rows.map((r) => r.to?.name)).toEqual(['R', 'K']);
    expect(rows[0].distance).toBeGreaterThan(0);
    expect(rows[0].alt).not.toBeNull();
  });

  it('merges user charts into every picker, keeps them in the host settings and sends them to the engine', async () => {
    const { store, c, engine } = await setup();
    const engineCharts = store.getState().charts.length;
    setUserCharts(c, [{ id: 'user-a', name: 'A', threads: [navy] }]);
    await new Promise((r) => setTimeout(r, 0));
    expect(store.getState().charts.map((ch) => ch.id)).toContain('user-a');
    expect(store.getState().charts).toHaveLength(engineCharts + 1);
    expect(engine.mock.userCharts().map((ch) => ch.id)).toEqual(['user-a']);
    expect(engine.mock.settings.get(PROD_SETTINGS.userCharts)).toHaveLength(1);
    expect(addToStash(c, [gold, gold, navy])).toBe(2);
    expect(addToStash(c, [gold])).toBe(0);
    expect(store.getState().production.userCharts[0].id).toBe(STASH_ID);
    expect(mergeCharts([{ id: 'user-a', name: 'old', threads: [] }, { id: 'x', name: 'X', threads: [] }], [{ id: 'user-a', name: 'A', threads: [] }]).map((ch) => ch.name)).toEqual(['X', 'A']);
    // A user chart can drive the engine's chart calls (preview colours accept it).
    const prev = await engine.previewColors!(new Uint8Array(4), { max_colors: 2, thread_chart: 'user-a' });
    expect(prev.thread_names[0]).toBe('Navy');
    c.dispose();
  });

  it('reports the rows it could not read', () => {
    const r = parseCsvDetailed('code,name,hex\n1,Red,#ff0000\n2,Broken,nope\n\n3,Blue,#0000ff\n');
    expect(r.threads.map((t) => t.name)).toEqual(['Red', 'Blue']);
    expect(r.skipped).toEqual(['line 3: 2,Broken,nope']);
  });

  it('prefers the engine’s chart reader and conversion table, with the TypeScript path as fallback', async () => {
    const { c, engine } = await setup();
    const bytes = new TextEncoder().encode('brand,code,name,hex\nIsa,10,Rose,#ff66aa\nIsa,11,Moss,#55743a\n,,bad,zz\n');
    const viaEngine = await readChartFile(c, 'Isa.csv', bytes);
    expect(engine.mock.calls).toContain('parseThreadChart');
    expect(viaEngine.chart.id.startsWith('user-')).toBe(true);
    expect(viaEngine.chart.threads.map((t) => t.brand)).toEqual(['Isa', 'Isa']);
    expect(viaEngine.skipped).toHaveLength(1);
    setUserCharts(c, [viaEngine.chart]);
    await new Promise((r) => setTimeout(r, 0));
    const lines = await chartConversion(c, viaEngine.chart.id, 'mock-basic', viaEngine.chart.threads, []);
    expect(engine.mock.calls).toContain('conversionTable');
    expect(lines).toHaveLength(2);
    expect(lines[0].to?.brand).toBe('Mock');
    expect(lines[0].distance).toBeGreaterThanOrEqual(0);
    c.dispose();
    // Without the helpers: the same results from the UI's own reader and matcher.
    const { c: c2, engine: e2 } = await setup(undefined, { chartHelpers: false });
    const local = await readChartFile(c2, 'Isa.csv', bytes);
    expect(e2.mock.calls).not.toContain('parseThreadChart');
    expect(local.chart.threads).toEqual(viaEngine.chart.threads);
    const to: Thread[] = [{ color: '#ff0000', name: 'R' }];
    expect((await chartConversion(c2, 'a', 'b', local.chart.threads, to))[0].to?.name).toBe('R');
    c2.dispose();
  });

  it('loads stored charts (sanitised) on start', async () => {
    const stored = [{ id: 'user-b', name: 'B', threads: [{ color: '#ABCDEF', name: 'Ice' }, { color: 'nope' }] }, { id: 'not-user', name: 'x', threads: [] }];
    const { store } = await setup(undefined, { settings: { [PROD_SETTINGS.userCharts]: stored } });
    expect(store.getState().production.userCharts).toEqual([{ id: 'user-b', name: 'B', threads: [{ color: '#abcdef', name: 'Ice' }] }]);
    expect(store.getState().charts.some((ch) => ch.id === 'user-b')).toBe(true);
    expect(sanitizeCharts('junk')).toEqual([]);
  });
});

describe('colour harmony (CO-12)', () => {
  it('rotates hues and limits suggestions to the chart', () => {
    const hsl = hexToHsl('#ff0000')!;
    expect(Math.round(hsl.h)).toBe(0);
    expect(hslToHex({ h: 120, s: 1, l: 0.5 })).toBe('#00ff00');
    expect(harmonyTargets('#ff0000', 'complementary')).toEqual(['#00ffff']);
    expect(harmonyTargets('#ff0000', 'triadic')).toEqual(['#00ff00', '#0000ff']);
    const chart: Thread[] = [
      { color: '#00e0e0', name: 'Cyan' },
      { color: '#10f010', name: 'Green' },
      { color: '#1010f0', name: 'Blue' },
      { color: '#ff0000', name: 'Red' },
      { color: '#800000', name: 'Maroon' },
    ];
    const s = harmonySuggestions('#ff0000', chart);
    expect(s.find((x) => x.kind === 'complementary')!.threads[0].thread.name).toBe('Cyan');
    expect(s.find((x) => x.kind === 'triadic')!.threads.map((x) => x.thread.name)).toEqual(['Green', 'Blue']);
    for (const g of s) for (const m of g.threads) expect(chart).toContain(m.thread);
    // The base colour is never suggested; a grey only gets shades.
    for (const g of s) expect(g.threads.some((m) => m.thread.color === '#ff0000')).toBe(false);
    expect(harmonySuggestions('#808080', chart).map((x) => x.kind)).toEqual(['shades']);
  });
});

// ----- thread usage (CO-13) ---------------------------------------------------------------------------------

describe('thread usage', () => {
  it('reads the engine’s per-thread usage and shows the viewed colourway’s threads', async () => {
    const { store, c, done } = await setup();
    const s = store.getState();
    const { rows, estimated } = usageRows(s.design, s.stats, s.pattern, viewPalette(s));
    expect(estimated).toBe(false);
    expect(rows.map((r) => r.slot)).toEqual([0, 1]);
    expect(rows[0].top_m).toBeGreaterThan(rows[1].top_m); // two squares in slot 0
    expect(rows[0].bobbin_m).toBeLessThan(rows[0].top_m);
    await addColorway(c);
    await setColorwayThread(c, 0, 0, navy);
    await done();
    const s2 = store.getState();
    expect(usageRows(s2.design, s2.stats, s2.pattern, viewPalette(s2)).rows[0].thread.color).toBe(navy.color);
    c.dispose();
  });

  it('estimates from the stitches when the engine reports nothing', async () => {
    const { store } = await setup(undefined, { threadUsage: false });
    const s = store.getState();
    expect(s.stats?.thread_usage).toBeUndefined();
    const { rows, estimated } = usageRows(s.design, s.stats, s.pattern, s.design!.palette);
    expect(estimated).toBe(true);
    expect(rows.map((r) => r.slot)).toEqual([0, 1]);
    expect(estimateUsage(s.pattern!, s.design!)[0].stitches).toBeGreaterThan(10);
  });

  it('makes a shopping list: quantity, waste, whole cones, one line per thread', () => {
    const rows = [
      { slot: 0, thread: navy, stitches: 1000, top_m: 30, bobbin_m: 10 },
      { slot: 3, thread: { ...navy }, stitches: 500, top_m: 20, bobbin_m: 5 },
      { slot: 1, thread: gold, stitches: 100, top_m: 2, bobbin_m: 1 },
    ];
    const list = shoppingList(rows, { quantity: 100, coneMetres: 1000, waste: 0.1 });
    expect(list.lines).toHaveLength(2);
    expect(list.lines[0].slots).toEqual([0, 3]);
    expect(list.lines[0].metres).toBeCloseTo(5500, 6);
    expect(list.lines[0].cones).toBe(6);
    expect(list.lines[1].cones).toBe(1);
    expect(list.bobbinMetres).toBeCloseTo(1760, 6);
    const csv = shoppingCsv(list, { brand: 'Brand', code: 'Code', name: 'Name', colour: 'Colour', metres: 'Metres', cones: 'Cones' }, 'Bobbin');
    expect(csv.split('\n')[1]).toBe('Mock,2001,Navy,#1F2A5C,5500.0,6');
  });
});

// ----- needles (CO-14) ---------------------------------------------------------------------------------------

describe('needle map', () => {
  const pal: Thread[] = [navy, gold, { color: '#ffffff', name: 'White' }, { ...navy }];
  it('keeps loaded threads, uses empty needles first and reports rethreading', () => {
    const loads = [null, { ...gold }, { color: '#ff0000', name: 'Red' }, null];
    const plan = suggestNeedles([0, 1, 2, 3], pal, loads, 4);
    expect(plan.needles[1]).toBe(2); // gold stays on needle 2
    expect(plan.needles[0]).toBe(1); // empty needle first
    expect(plan.needles[3]).toBe(1); // same thread, same needle
    expect(plan.needles[2]).toBe(4);
    expect(plan.kept).toBe(1);
    expect(plan.rethread).toEqual([1, 4]);
    expect(plan.overflow).toBe(false);
    expect(rethreadNeeded(plan.needles, pal, loads)).toEqual([1, 4]);
    const tight = suggestNeedles([0, 1, 2], pal, [], 2);
    expect(tight.overflow).toBe(true);
    expect(needleMatch({ color: '#000001', name: 'x', code: '2001', brand: 'mock' }, navy)).toBe(true);
    expect(needleMatch({ color: '#1f2a5d', name: 'Navy' }, { color: '#1f2a5c', name: 'Navy' })).toBe(true);
  });

  it('stores the map as one undo step and remembers the machine threading', async () => {
    const { c, d, store, engine, done } = await setup(undefined, {}, {});
    await c.setMachine('generic-dst');
    await setNeedles(c, [2, 1, 0, 0]);
    await done();
    expect(d().settings.needles).toEqual([2, 1]);
    expect(displayLabel(c.t, store.getState().doc.undoLabel)).toBe('Needle map');
    markLoaded(c, 'generic-dst', 12, [2, 1], d().palette);
    expect(store.getState().production.needleLoads['generic-dst'][1]).toMatchObject({ color: d().palette[0].color });
    expect(engine.mock.settings.get(PROD_SETTINGS.needleLoads)).toBeTruthy();
    c.dispose();
  });
});

// ----- reports, exports, vector -------------------------------------------------------------------------------

describe('reports (OU-04…07)', () => {
  it('builds the request from the report settings and the choices', async () => {
    const { c, engine, store } = await setup();
    const logo = bytesToDataUrl(new Uint8Array([0x89, 0x50, 0x4e, 0x47]), 'image/png');
    expect(dataUrlBytes(logo)).toEqual(new Uint8Array([0x89, 0x50, 0x4e, 0x47]));
    saveReportSettings(c, { company: 'Atelier', logo, page: 'letter' });
    store.setState({ lengthUnit: 'in' });
    const req = buildReportRequest(c, { kind: 'approval', colorway: null, customer: ' Ayşe ', sections: { colors: false }, mockup: new Uint8Array([1]) });
    expect(req).toMatchObject({ kind: 'approval', page: 'letter', units: 'inch', language: 'en', company: 'Atelier', customer: 'Ayşe', sections: { picture: true, colors: false, notes: true } });
    expect(req.logo).toBeInstanceOf(Uint8Array);
    expect(req.mockup_png).toEqual(new Uint8Array([1]));
    const ws = buildReportRequest(c, { kind: 'worksheet', colorway: 0, mockup: new Uint8Array([1]) });
    expect(ws.mockup_png).toBeUndefined();
    expect(Object.keys(ws.sections!)).toContain('needles');
    const pdf = await makeReport(c, buildReportRequest(c, { kind: 'placement', colorway: null }));
    expect(new TextDecoder().decode(pdf!)).toMatch(/^%PDF/);
    expect(engine.mock.reports.at(-1)!.kind).toBe('placement');
    expect(sanitizeReportSettings({ company: 7, logo: 'javascript:1', sections: { worksheet: { colors: false, bogus: true } } })).toMatchObject({ company: '', logo: null, sections: { worksheet: { colors: false } } });
    c.dispose();
  });

  it('says so when the engine cannot make reports', async () => {
    const { c, store } = await setup(undefined, { report: false });
    expect(await makeReport(c, buildReportRequest(c, { kind: 'worksheet', colorway: null }))).toBeNull();
    expect(store.getState().toasts.at(-1)!.message).toMatch(/newer Kasnak engine/);
    c.dispose();
  });
});

describe('exports (OU-08, OU-14, CO-08)', () => {
  it('writes the machine file, worksheet and picture in one step next to each other (desktop)', async () => {
    const { c, engine, store, done } = await setup();
    await addColorway(c);
    await setColorwayThread(c, 0, 0, navy);
    await done();
    const res = await runExport(c, { formats: ['dst'], stem: 'Badge', colorway: 0, worksheet: true, png: true });
    expect(res).toEqual({ written: [{ name: 'Badge.dst', path: 'C:/Mock/Badge.dst' }], failed: [] });
    expect(engine.mock.exports.at(-1)).toEqual({ format: 'dst', options: { colorway: 0 } });
    expect(new TextDecoder().decode(engine.mock.saved.at(-1)!.data)).toContain(navy.color);
    expect(engine.mock.written.map((w) => w.path)).toEqual(['C:/Mock/Badge-worksheet.pdf', 'C:/Mock/Badge.png']);
    expect(engine.mock.reports.at(-1)).toMatchObject({ kind: 'worksheet', colorway: 0 });
    expect(engine.mock.renders.at(-1)).toMatchObject({ colorway: 0 });
    const h = store.getState().production.history;
    expect(h.map((x) => x.kind)).toEqual(['png', 'report', 'machine']);
    expect(engine.mock.settings.get(PROD_SETTINGS.history)).toHaveLength(3);
    expect(siblingPath('C:\\a\\b.dst', 'b.png')).toBe('C:\\a\\b.png');
    c.dispose();
  });

  it('saves each extra file through the host on the web', async () => {
    const { c, engine } = await setup(undefined, { platform: 'web' });
    expect((await runExport(c, { formats: ['pes'], stem: 'Web', colorway: null, png: true }))?.written).toHaveLength(1);
    expect(engine.mock.exports.at(-1)).toEqual({ format: 'pes' });
    expect(engine.mock.saved.map((s) => s.name)).toEqual(['Web.pes', 'Web.png']);
    c.dispose();
  });

  it('several formats on the desktop: one folder, every file recorded, nothing replaced', async () => {
    const { c, engine, store } = await setup(undefined, { pickFolder: 'D:\\Out' });
    const res = await runExport(c, { formats: ['pes', 'dst'], stem: 'Badge', colorway: null, worksheet: true, png: true });
    expect(engine.mock.calls.filter((k) => k === 'host.pickFolder')).toHaveLength(1);
    expect(engine.mock.saved).toHaveLength(0);
    expect(res?.failed).toEqual([]);
    expect(engine.mock.written.map((w) => w.path)).toEqual(['D:\\Out\\Badge.pes', 'D:\\Out\\Badge.dst', 'D:\\Out\\Badge-worksheet.pdf', 'D:\\Out\\Badge.png']);
    expect(engine.mock.exports.map((e) => e.format)).toEqual(['pes', 'dst']);
    expect(store.getState().production.history.map((h) => h.name)).toEqual(['Badge.png', 'Badge-worksheet.pdf', 'Badge.dst', 'Badge.pes']);
    expect(store.getState().toasts.at(-1)).toMatchObject({ kind: 'success', message: '4 files saved.', action: { label: 'Show in folder' } });
    // the same export again keeps the first files
    const again = await runExport(c, { formats: ['pes', 'dst'], stem: 'Badge', colorway: null });
    expect(again?.written.map((w) => w.name)).toEqual(['Badge (2).pes', 'Badge (2).dst']);
    // a cancelled folder dialog writes nothing
    const n = engine.mock.written.length;
    const cancelled = await setup(undefined, { pickFolder: null });
    expect(await runExport(cancelled.c, { formats: ['pes', 'dst'], stem: 'Badge', colorway: null })).toBeNull();
    expect(cancelled.engine.mock.written).toHaveLength(0);
    expect(engine.mock.written).toHaveLength(n);
    cancelled.c.dispose();
    c.dispose();
  });

  it('several formats: one failing format does not stop the others', async () => {
    const { c, engine, store } = await setup(undefined, { pickFolder: 'D:\\Out' });
    const exportMachine = engine.exportMachine;
    engine.exportMachine = (f, o) => (f === 'pes' ? Promise.reject(new Error('PES/PEC stores at most 255 colors; this design has 300')) : exportMachine(f, o));
    const res = await runExport(c, { formats: ['vp3', 'pes', 'dst'], stem: 'Rose', colorway: null });
    expect(res?.written.map((w) => w.name)).toEqual(['Rose.vp3', 'Rose.dst']);
    expect(res?.failed).toEqual([{ name: 'Rose.pes', reason: 'PES/PEC stores at most 255 colors; this design has 300' }]);
    expect(store.getState().toasts.at(-1)).toMatchObject({ kind: 'warning', message: expect.stringMatching(/^2 of 3 files saved\. Not saved: Rose\.pes: PES\/PEC stores at most 255/) });
    c.dispose();
  });

  it('several formats on the web: one download each, then all of them as one ZIP', async () => {
    const { c, engine, store } = await setup(undefined, { platform: 'web' });
    const res = await runExport(c, { formats: ['pes', 'jef'], stem: 'Web', colorway: null, png: true });
    expect(res?.written.map((w) => w.name)).toEqual(['Web.pes', 'Web.jef', 'Web.png']);
    expect(engine.mock.saved.map((s) => s.name)).toEqual(['Web.pes', 'Web.jef', 'Web.png']);
    const toast = store.getState().toasts.at(-1)!;
    expect(toast).toMatchObject({ kind: 'success', action: { label: 'Download as ZIP' } });
    toast.action!.run();
    await vi.waitFor(() => expect(engine.mock.saved.at(-1)?.name).toBe('Web.zip'));
    const zip = engine.mock.saved.at(-1)!.data;
    expect(String.fromCharCode(zip[0], zip[1])).toBe('PK');
    expect(new TextDecoder().decode(zip)).toContain('Web.jef');
    c.dispose();
  });

  it('warns on a format that cannot hold the design, and remembers every ticked format', async () => {
    const { c, engine } = await setup(undefined, { pickFolder: 'D:\\Out' });
    const stats = { ...c.store.getState().stats!, thread_count: 300, color_changes: 1200, stitch_count: 5000 };
    expect(formatLimitWarning(c, 'pes', stats)).toBe('PES holds at most 255 colour blocks; this design has 300.');
    expect(formatLimitWarning(c, 'dst', stats)).toMatch(/^The DST header counts at most 999 colour changes/);
    expect(formatLimitWarning(c, 'vp3', stats)).toBeNull();
    expect(formatLimitWarning(c, 'pes', { ...stats, thread_count: 255 })).toBeNull();
    expect(formatLimitWarning(c, 'pes', null)).toBeNull();
    // "Export set" from the menu writes every remembered format
    saveExportSet(c, 'generic-vp3', { formats: ['vp3', 'exp'], worksheet: false, png: false });
    expect(await exportRememberedSet(c)).toBe(true);
    expect(engine.mock.written.map((w) => w.path)).toEqual(['D:\\Out\\Untitled design.vp3', 'D:\\Out\\Untitled design.exp']);
    c.dispose();
  });

  it('the controller exports pass the viewed colourway; history is capped and sanitised', async () => {
    const { c, engine, done, store } = await setup();
    expect(await c.exportMachine('vp3', 'x.vp3')).toBe(true);
    expect(engine.mock.exports.at(-1)).toEqual({ format: 'vp3' });
    await addColorway(c);
    await done();
    await c.exportMachine('vp3', 'y.vp3');
    expect(engine.mock.exports.at(-1)).toEqual({ format: 'vp3', options: { colorway: 0 } });
    await c.exportPng({ width_px: 100, height_px: 100 }, 'z.png');
    expect(engine.mock.renders.at(-1)!.colorway).toBe(0);
    for (let i = 0; i < 60; i++) recordExport(c, { name: `f${i}.dst`, kind: 'machine', format: 'dst' });
    expect(store.getState().production.history).toHaveLength(50);
    expect(sanitizeHistory([{ name: 'a', at: 'now', kind: 'nope' }, { name: 'b', at: 'now', kind: 'png' }])).toHaveLength(1);
    c.dispose();
  });

  it('exports vectors (outlines, mirrored DXF, appliqué pieces)', async () => {
    const appl = makePathObject(rectanglePath({ x: 0, y: 0 }, { x: 10, y: 10 }), 0, 'Patch', defaultStitch('applique'));
    const { c, engine, d } = await setup([square(0, 0), appl]);
    expect(hasApplique(d())).toBe(true);
    expect(await exportVectorFile(c, { format: 'svg', content: 'outlines' })).toBe(true);
    expect(new TextDecoder().decode(engine.mock.saved.at(-1)!.data)).toMatch(/^<svg/);
    expect(engine.mock.saved.at(-1)!.name).toMatch(/-outlines.svg$/);
    await exportVectorFile(c, { format: 'dxf', content: 'applique_pieces', mirror: true });
    expect(engine.mock.saved.at(-1)!.name).toMatch(/-cut-pieces-mirrored.dxf$/);
    expect(new TextDecoder().decode(engine.mock.saved.at(-1)!.data)).toContain('LWPOLYLINE');
    expect(engine.mock.vectorExports.at(-1)).toMatchObject({ mirror: true, content: 'applique_pieces' });
    c.dispose();
  });
});

// ----- objects (SQ-13, CU-08, AD-10) --------------------------------------------------------------------------

describe('reverse sewing direction (SQ-13)', () => {
  it('reverses paths, rails and swaps pins', () => {
    const p: Path = { subpaths: [{ closed: false, nodes: [{ p: { x: 0, y: 0 }, h_out: { x: 1, y: 1 }, kind: 'smooth' }, { p: { x: 5, y: 0 }, h_in: { x: 4, y: 1 }, kind: 'smooth' }] }] };
    const r = reversePath(p);
    expect(r.subpaths[0].nodes.map((n) => n.p.x)).toEqual([5, 0]);
    expect(r.subpaths[0].nodes[0].h_out).toEqual({ x: 4, y: 1 });
    expect(r.subpaths[0].nodes[1].h_in).toEqual({ x: 1, y: 1 });
    const closed = reversePath(rectanglePath({ x: 0, y: 0 }, { x: 10, y: 10 }));
    const orig = rectanglePath({ x: 0, y: 0 }, { x: 10, y: 10 }).subpaths[0].nodes.map((n) => n.p);
    expect(closed.subpaths[0].nodes.map((n) => n.p)).toEqual([orig[0], ...orig.slice(1).reverse()]);
    const fill = { ...square(), entry: { x: 1, y: 1 }, exit: { x: 9, y: 9 } };
    const rf = reverseObject(fill);
    expect([rf.entry, rf.exit]).toEqual([{ x: 9, y: 9 }, { x: 1, y: 1 }]);
    const col: KObject = { ...square(), shape: { type: 'column', rail_a: p, rail_b: p, rungs: [[{ x: 0, y: 0 }, { x: 0, y: 1 }], [{ x: 5, y: 0 }, { x: 5, y: 1 }]] }, stitch: { type: 'satin', ...defaultSatin() } };
    const rc = reverseObject(col);
    expect(rc.shape.type === 'column' && rc.shape.rungs[0][0].x).toBe(5);
  });

  it('reverses the selection as one undo step; areas without pins get the old ends swapped', async () => {
    const { c, d, store, done } = await setup([line(), square(30, 1)]);
    c.select(d().objects.map((o) => o.id));
    await done();
    const firstBefore = d().objects[0].shape;
    expect(await reverseSelection(c)).toBe(true);
    await done();
    const after = d();
    expect(after.objects[0].shape).not.toEqual(firstBefore);
    expect(after.objects[1].entry).toBeTruthy();
    expect(after.objects[1].exit).toBeTruthy();
    expect(displayLabel(c.t, store.getState().doc.undoLabel)).toBe('Reverse sewing direction');
    await c.undo();
    await done();
    expect(d().objects[1].entry).toBeUndefined();
    c.dispose();
  });
});

describe('defaults for new objects (CU-08)', () => {
  it('merges stored parameters but keeps what the picker decides', () => {
    const stored = { ...defaultStitch('satin'), spacing: 0.33, width: 9, centre_line: false } as const;
    const picked = { ...defaultStitch('satin'), width: 2, centre_line: true };
    const m = mergeStitchDefault(picked as never, stored as never);
    expect(m).toMatchObject({ type: 'satin', spacing: 0.33, width: 2, centre_line: true });
    const run = mergeStitchDefault({ ...defaultStitch('run'), repeats: 3 } as never, { ...defaultStitch('run'), length: 3.1 } as never);
    expect(run).toMatchObject({ length: 3.1, repeats: 3 });
    expect(mergeStitchDefault(defaultStitch('fill'), undefined)).toEqual(defaultStitch('fill'));
  });

  it('stores the selected object’s settings and applies them to new shapes', async () => {
    const custom = { ...square(), stitch: { ...defaultStitch('fill'), angle_deg: 30, spacing: 0.35 }, underlay: { mode: 'none' as const } };
    const { c, d, store, engine, done } = await setup([custom]);
    c.select([d().objects[0].id]);
    await done();
    expect(storeAsDefault(c)).toBe(true);
    expect(sanitizeNewDefaults(engine.mock.settings.get(PROD_SETTINGS.newDefaults)).fill?.stitch).toMatchObject({ angle_deg: 30 });
    await c.addShapeAtCenter();
    await done();
    const added = d().objects[1];
    expect(added.stitch).toMatchObject({ type: 'fill', angle_deg: 30, spacing: 0.35 });
    expect(added.underlay).toEqual({ mode: 'none' });
    // Pastes and other additions are not touched.
    expect(applyObjectDefaults(store.getState(), [square()], cmdLabel('cmd.paste'))[0].underlay).toEqual({ mode: 'auto' });
    c.dispose();
  });
});

describe('AI improve after auto-digitizing (AD-10)', () => {
  it('offers it, previews the proposal and applies it as one undo step', async () => {
    const { c, store, d, done } = await setup([]);
    await c.saveAiProvider({ id: 'ollama', name: 'Ollama', kind: 'open_ai_compatible', base_url: 'http://localhost:11434/v1', model: 'm', vision_model: 'v', local: true, consented: false }, null);
    c.setAiProvider('ollama');
    expect(await c.autoDigitize(new Uint8Array([1, 2, 3]), { width_mm: 60 }, 'logo.png')).toBe(true);
    await done();
    expect(store.getState().toasts.some((t) => t.action?.label === 'Ask AI to improve')).toBe(true);
    const angles = d().objects.map((o) => (o.stitch.type === 'fill' ? o.stitch.angle_deg : null));
    expect(await askAiImprove(c)).toBe(true);
    await new Promise((r) => setTimeout(r, 30));
    const msg = store.getState().aiMessages.at(-1)!;
    expect(msg.status).toBe('previewing');
    expect(store.getState().aiOpen).toBe(true);
    await c.applyAi(msg.id);
    await done();
    expect(d().objects.map((o) => (o.stitch.type === 'fill' ? o.stitch.angle_deg : null))).not.toEqual(angles);
    await c.undo();
    await done();
    expect(d().objects.map((o) => (o.stitch.type === 'fill' ? o.stitch.angle_deg : null))).toEqual(angles);
    c.dispose();
  });
});

// ----- "Why?" texts (HL-02) and registry ---------------------------------------------------------------------

describe('warnings explained (HL-02)', () => {
  it('has a plain explanation for every known warning code in English and Turkish', () => {
    const get = (o: unknown, key: string) => key.split('.').reduce<unknown>((v, k) => (v as Record<string, unknown> | undefined)?.[k], o);
    const codes = Object.keys((en.warnings as { codes: Record<string, string> }).codes);
    for (const code of [...WHY_CODES, ...codes]) {
      const k = whyKeys(code);
      for (const lang of [en, tr]) {
        expect(typeof get(lang, k.why), `${code} why`).toBe('string');
        expect(typeof get(lang, k.cause), `${code} cause`).toBe('string');
      }
    }
    // Every warning code the UI knows has its own text (not the generic one).
    for (const code of codes) expect(whyKeys(code).why, code).toBe(`prod.why.${code}.why`);
    expect(whyKeys('brand_new_code').why).toBe('prod.why.generic.why');
  });

  it('registers every production action once with a label', async () => {
    const { c } = await setup();
    const actions = createProductionActions(c);
    const ids = actions.map((a) => a.id);
    expect(new Set(ids).size).toBe(ids.length);
    const get = (key: string) => key.split('.').reduce<unknown>((v, k) => (v as Record<string, unknown> | undefined)?.[k], en);
    for (const a of actions) expect(typeof get(a.label), a.id).toBe('string');
    c.dispose();
  });
});

// ----- D-53: "Update to current defaults" through the engine ----------------------------------------------

describe('update to current defaults (D-53)', () => {
  const oldSatin = (): KObject => ({
    ...square(0, 0, 20, 'Old satin'),
    stitch: { type: 'satin', spacing: 0.4, pull_comp: 0.2, pull_comp_percent: 0, short_stitches: true, split_width: 7, width: 3, centre_line: false, angle_deg: null },
    locks: { tie_in: true, tie_off: false, style: 'back_and_forth', length: 0.7, count: 3 },
  });
  const edited = (): KObject => ({ ...oldSatin(), name: 'Edited', stitch: { ...oldSatin().stitch, spacing: 0.5, push_comp: 0.1 } as KObject['stitch'], locks: { tie_in: true, tie_off: true, style: 'triangle', length: 0.7, count: 3 } });

  it('upgrades untouched satin density and lock stitches through the engine, as one undo step', async () => {
    const { c, d, store, done, engine } = await setup([oldSatin(), edited()], {}, {});
    await c.setSettings({ defaults_version: 1 });
    await done();
    expect(await updateToCurrentDefaults(c)).toBe(true);
    await done();
    expect(engine.mock.calls).toContain('upgradeDefaults');
    const [a, b] = d().objects;
    expect(d().settings.defaults_version).toBe(DEFAULTS_VERSION);
    expect(a.stitch).toMatchObject({ auto_spacing: true, push_comp: null });
    expect(a.locks).toEqual({ ...defaultLocks(), tie_in: true, tie_off: false });
    expect(b.stitch).toMatchObject({ spacing: 0.5, push_comp: 0.1 });
    expect('auto_spacing' in b.stitch).toBe(false);
    expect(b.locks.style).toBe('triangle');
    expect(displayLabel(c.t, store.getState().doc.undoLabel)).toBe(c.t('cmd.updateDefaults'));
    await c.undo();
    await done();
    expect(d().settings.defaults_version).toBe(1);
    expect(d().objects[0].locks.style).toBe('back_and_forth');
    c.dispose();
  });

  it('older engines only get the new defaults version', async () => {
    const { c, d, done } = await setup([oldSatin()], { upgradeDefaults: false });
    await c.setSettings({ defaults_version: 1 });
    await done();
    await updateToCurrentDefaults(c);
    await done();
    expect(d().settings.defaults_version).toBe(DEFAULTS_VERSION);
    expect(d().objects[0].locks.style).toBe('back_and_forth');
    c.dispose();
  });
});
