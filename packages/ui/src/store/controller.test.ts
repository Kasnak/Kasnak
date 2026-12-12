import { describe, expect, it } from 'vitest';
import { defaultFill, newObject } from '@kasnak/engine-api';
import { createI18n } from '../i18n';
import { createMockEngine, type MockEngineOptions } from '../testing/mockEngine';
import { rectanglePath } from '../lib/shapes';
import { makePathObject, switchStitch } from '../lib/objects';
import { stateAngleHandle } from '../tools/handles';
import { translation } from '../lib/geometry';
import { Controller, SETTINGS } from './controller';
import { createAppStore, documentName, isDirty } from './store';
import { cmdLabel, displayLabel } from '../app/labels';
import { createTool, type CanvasPointer, type ToolContext } from '../tools';
import { worldToScreen } from '../lib/view';

async function setup(opts: MockEngineOptions = {}) {
  const engine = createMockEngine({ settings: { [SETTINGS.firstRun]: true }, ...opts });
  const store = createAppStore();
  const c = new Controller(engine, store, createI18n('en'));
  await c.init();
  await c.settled();
  return { engine, store, c };
}

const square = (x = 0, size = 20) => makePathObject(rectanglePath({ x, y: 0 }, { x: x + size, y: size }), 0, `Square ${x}`);

describe('controller', () => {
  it('loads catalogs, settings and the document', async () => {
    const { store, c } = await setup();
    const s = store.getState();
    expect(s.ready).toBe(true);
    expect(s.machines.length).toBeGreaterThan(1);
    expect(s.fabrics.length).toBeGreaterThan(1);
    expect(s.design?.palette.length).toBe(10);
    expect(s.dialog).toBeNull(); // first run already done
    c.dispose();
  });

  it('shows the first-launch wizard on a fresh install', async () => {
    const { store, c } = await setup({ settings: {} });
    expect(store.getState().dialog?.kind).toBe('welcome');
    c.dispose();
  });

  it('offers crash recovery and restores it', async () => {
    const design = createMockEngine().mock.getDesign();
    design.objects.push(square());
    const { store, c } = await setup({
      recovery: { savedAt: new Date().toISOString(), name: 'Lost work', bytes: new TextEncoder().encode(JSON.stringify(design)) },
    });
    const d = store.getState().dialog;
    expect(d?.kind).toBe('recovery');
    if (d?.kind !== 'recovery') throw new Error();
    await c.restoreRecovery(d.info);
    await c.settled();
    expect(store.getState().design?.objects).toHaveLength(1);
    expect(isDirty(store.getState())).toBe(true);
    c.dispose();
  });

  it('adds objects as one labelled undo step and refreshes the mirror', async () => {
    const { store, c } = await setup();
    const a = square(0);
    const b = square(30);
    expect(await c.addObjects([a, b], 'Add two')).toBe(true);
    await c.settled();
    let s = store.getState();
    expect(s.design?.objects.map((o) => o.id)).toEqual([a.id, b.id]);
    expect(s.selection).toEqual([a.id, b.id]);
    expect(s.doc.undoLabel).toBe('Add two');
    expect(s.pattern?.buffer.byteLength).toBeGreaterThan(0);
    expect(Object.keys(s.bounds)).toHaveLength(2);
    expect(s.stats?.object_count).toBe(2);
    expect(s.outlines[a.id]?.length).toBe(1);
    expect(s.overlayBuffer?.byteLength).toBeGreaterThan(0);
    expect(isDirty(s)).toBe(true);

    await c.undo();
    await c.settled();
    s = store.getState();
    expect(s.design?.objects).toHaveLength(0);
    expect(s.selection).toEqual([]);
    await c.redo();
    await c.settled();
    expect(store.getState().design?.objects).toHaveLength(2);
    c.dispose();
  });

  it('builds commands from the latest design when edits are queued', async () => {
    const { store, c } = await setup();
    const a = square();
    await c.addObjects([a], 'Add');
    // two quick edits: the second must see the first
    void c.updateObjects([a.id], (o) => (o.stitch.type === 'fill' ? { ...o, stitch: { ...o.stitch, spacing: 0.5 } } : o), 'Density');
    await c.updateObjects([a.id], (o) => (o.stitch.type === 'fill' ? { ...o, stitch: { ...o.stitch, angle_deg: 10 } } : o), 'Angle');
    const o = store.getState().design!.objects[0];
    expect(o.stitch).toMatchObject({ spacing: 0.5, angle_deg: 10 });
    c.dispose();
  });

  it('previews without committing, then commits once', async () => {
    const { engine, store, c } = await setup();
    const a = square();
    await c.addObjects([a], 'Add');
    await c.settled();
    const rev = store.getState().doc.revision;
    c.previewBuild((d) => c.buildUpdate(d, [a.id], (o) => ({ ...o, transform: translation(50, 0) }), ''));
    await new Promise((r) => setTimeout(r, 10));
    expect(store.getState().previewPattern).not.toBeNull();
    expect(store.getState().doc.revision).toBe(rev);
    expect(engine.mock.getDesign().objects[0].transform).toBeUndefined();
    await c.updateObjects([a.id], (o) => ({ ...o, transform: translation(50, 0) }), 'Move', { endPreview: true });
    await c.settled();
    expect(store.getState().previewPattern).toBeNull();
    expect(engine.mock.getDesign().objects[0].transform).toEqual([1, 0, 0, 1, 50, 0]);
    c.dispose();
  });

  it('copies, pastes, duplicates and deletes', async () => {
    const { store, c } = await setup();
    const a = square();
    await c.addObjects([a], 'Add');
    c.copySelection();
    await c.paste();
    await c.duplicateSelection();
    expect(store.getState().design?.objects).toHaveLength(3);
    c.selectAll();
    await c.deleteSelection();
    expect(store.getState().design?.objects).toHaveLength(0);
    c.dispose();
  });

  it('reorders the sewing order and auto-sequences', async () => {
    const { store, c } = await setup();
    const a = square(0);
    const b = { ...square(30), thread: 2 };
    const d = square(60);
    await c.addObjects([a, b, d], 'Add');
    await c.moveInSequence([d.id], 1);
    expect(store.getState().design?.objects.map((o) => o.id)).toEqual([a.id, d.id, b.id]);
    await c.moveInSequence([a.id], 3);
    expect(store.getState().design?.objects.map((o) => o.id)).toEqual([d.id, b.id, a.id]);
    await c.autoSequence();
    expect(store.getState().design?.objects.map((o) => o.thread)).toEqual([0, 0, 2]);
    c.dispose();
  });

  it('removes a thread and remaps objects', async () => {
    const { store, c } = await setup();
    const a = { ...square(), thread: 3 };
    const b = { ...square(30), thread: 5 };
    await c.addObjects([a, b], 'Add');
    await c.removeThread(3, 2);
    const s = store.getState();
    expect(s.design?.palette).toHaveLength(9);
    expect(s.design?.objects.map((o) => o.thread)).toEqual([2, 4]);
    c.dispose();
  });

  it('enforces the web object limit with a clear message', async () => {
    const { store, c } = await setup({ platform: 'web', features: { maxObjects: 2 } });
    expect(await c.addObjects([square(0), square(30)], 'Add')).toBe(true);
    expect(await c.addObjects([square(60)], 'Add')).toBe(false);
    const t = store.getState().toasts.at(-1);
    expect(t?.kind).toBe('warning'); // limit refusals lead with the limit (UX F39)
    expect(t?.message).toContain('2 objects');
    c.dispose();
  });

  it('saves, then Save writes to the same path without a dialog', async () => {
    const { engine, store, c } = await setup();
    await c.addObjects([square()], 'Add');
    expect(await c.save()).toBe(true);
    expect(engine.mock.saved[0].name).toBe('Untitled design.kas');
    expect(engine.mock.saved[0].path).toBeUndefined();
    expect(isDirty(store.getState())).toBe(false);
    await c.rename('Flowers');
    expect(await c.save()).toBe(true);
    expect(engine.mock.saved[1].path).toBe('C:/Mock/Untitled design.kas');
    c.dispose();
  });

  it('without tabs (no createDocument), New asks before replacing unsaved work', async () => {
    const { store, c } = await setup({ tabs: false });
    await c.addObjects([square()], 'Add');
    const p = c.newDocument();
    await new Promise((r) => setTimeout(r, 0));
    const d = store.getState().dialog;
    expect(d?.kind).toBe('unsaved');
    if (d?.kind !== 'unsaved') throw new Error();
    c.closeDialog();
    d.resolve('discard');
    await p;
    expect(store.getState().design?.objects).toHaveLength(0);
    expect(isDirty(store.getState())).toBe(false);
    c.dispose();
  });

  it('opens a machine file as a new document and exports', async () => {
    const { engine, store, c } = await setup();
    await c.openPicked('flower.dst', new Uint8Array([1, 2, 3]), 'C:/x/flower.dst');
    await c.settled();
    const s = store.getState();
    expect(s.design?.objects[0].shape.type).toBe('stitches');
    expect(s.file.name).toBe('flower');
    expect(s.selection).toHaveLength(0); // opened files start unselected (UX F17)
    expect(c.machineFormats()[0]).toBe('vp3');
    expect(await c.exportMachine('jef', 'flower.jef')).toBe(true);
    expect(engine.mock.saved.at(-1)?.name).toBe('flower.jef');
    c.dispose();
  });

  it('imports SVG with options', async () => {
    const { store, c } = await setup();
    const svg = '<svg xmlns="http://www.w3.org/2000/svg"><rect x="0" y="0" width="10" height="5" fill="#ff0000"/></svg>';
    expect(await c.importSvg(svg, { target_width_mm: 40, center: true }, false, 'a.svg')).toBe(true);
    await c.settled();
    const b = Object.values(store.getState().bounds)[0];
    expect(b.max.x - b.min.x).toBeCloseTo(40, 0);
    c.dispose();
  });

  it('runs the AI flow: consent, proposal, preview, apply as one undo step', async () => {
    const { engine, store, c } = await setup();
    const fill = newObject({ type: 'path', path: rectanglePath({ x: 0, y: 0 }, { x: 10, y: 10 }) }, { type: 'fill', ...defaultFill() }, 0, 'Leaf');
    await c.addObjects([fill], 'Add');
    const presets = await engine.ai!.presets();
    await c.saveAiProvider(presets.find((p) => p.id === 'openai')!, 'sk-test');
    c.setAiProvider('openai');
    const sending = c.sendAi('make the leaves satin');
    await new Promise((r) => setTimeout(r, 0));
    const d = store.getState().dialog;
    expect(d?.kind).toBe('aiConsent');
    if (d?.kind !== 'aiConsent') throw new Error();
    c.closeDialog();
    d.resolve(true);
    await sending;
    const msg = store.getState().aiMessages.at(-1)!;
    expect(msg.role).toBe('assistant');
    expect(msg.turn?.proposal).not.toBeNull();
    expect(store.getState().aiProviders.find((p) => p.id === 'openai')?.consented).toBe(true);
    c.previewAi(msg.id);
    await new Promise((r) => setTimeout(r, 10));
    expect(store.getState().previewPattern).not.toBeNull();
    await c.applyAi(msg.id);
    await c.settled();
    expect(store.getState().design?.objects[0].stitch.type).toBe('satin');
    expect(store.getState().previewPattern).toBeNull();
    await c.undo();
    expect(store.getState().design?.objects[0].stitch.type).toBe('fill');
    c.dispose();
  });

  it('refuses to apply an AI proposal after the design changed', async () => {
    const { engine, store, c } = await setup();
    const fill = newObject({ type: 'path', path: rectanglePath({ x: 0, y: 0 }, { x: 10, y: 10 }) }, { type: 'fill', ...defaultFill() }, 0, 'Leaf');
    await c.addObjects([fill], 'Add');
    const presets = await engine.ai!.presets();
    await c.saveAiProvider(presets.find((p) => p.id === 'ollama')!, null); // local: no consent needed
    c.setAiProvider('ollama');
    await c.sendAi('satin please');
    const msg = store.getState().aiMessages.at(-1)!;
    expect(c.isAiStale(msg.id)).toBe(false);
    await c.rename('Changed meanwhile');
    expect(c.isAiStale(msg.id)).toBe(true);
    await c.applyAi(msg.id);
    expect(store.getState().design?.objects[0].stitch.type).toBe('fill');
    expect(store.getState().toasts.at(-1)?.message).toContain('changed since this suggestion');
    c.dispose();
  });

  it('persists language and theme', async () => {
    const { engine, store, c } = await setup();
    await c.setLanguage('tr');
    c.setTheme('dark');
    expect(store.getState().language).toBe('tr');
    expect(engine.mock.settings.get(SETTINGS.language)).toBe('tr');
    expect(engine.mock.settings.get(SETTINGS.theme)).toBe('dark');
    expect(c.t('menu.file')).toBe('Dosya');
    c.dispose();
  });
});

describe('QA fix round (docs/qa-app.md)', () => {
  it('B1: an edit right after New is not marked saved, and New leaves no undo step', async () => {
    const { store, c, engine } = await setup({ settings: { [SETTINGS.firstRun]: true, [SETTINGS.machine]: 'generic-pes' } });
    expect(engine.mock.getDesign().settings.machine).toBe('generic-pes'); // default applied at start…
    expect(store.getState().doc.canUndo).toBe(false); // …without an undo step
    const newing = c.newDocument();
    const adding = c.addObjects([square()], 'Add square'); // input while New is running
    await Promise.all([newing, adding]);
    await c.settled();
    const s = store.getState();
    expect(s.design?.objects).toHaveLength(1);
    expect(isDirty(s)).toBe(true);
    expect(s.doc.undoLabel).toBe('Add square');
    await c.undo();
    expect(store.getState().doc.canUndo).toBe(false); // no "Design settings" step behind it
    expect(engine.mock.getDesign().settings.machine).toBe('generic-pes');
    c.dispose();
  });

  it('B4: opened files are named after the file and get the default machine', async () => {
    const { store, c, engine } = await setup({ settings: { [SETTINGS.firstRun]: true, [SETTINGS.machine]: 'generic-jef' } });
    await c.openPicked('kasnak-sample.dst', new Uint8Array([1]), 'C:/x/kasnak-sample.dst');
    await c.settled();
    expect(engine.mock.getDesign().meta.name).toBe('Untitled');
    expect(documentName(store.getState(), 'Untitled design')).toBe('kasnak-sample');
    expect(engine.mock.getDesign().settings.machine).toBe('generic-jef');
    expect(c.machineFormats()[0]).toBe('jef');
    expect(await c.saveAs()).toBe(true);
    expect(engine.mock.saved.at(-1)?.name).toBe('kasnak-sample.kas');
    c.dispose();
  });

  it('B5: the saved default machine survives a recovery start and the template shortcut', async () => {
    const design = createMockEngine().mock.getDesign();
    design.objects.push(square());
    const { store, c, engine } = await setup({
      settings: { [SETTINGS.firstRun]: true, [SETTINGS.machine]: 'generic-jef' },
      recovery: { savedAt: new Date().toISOString(), name: 'x', bytes: new TextEncoder().encode(JSON.stringify(design)) },
    });
    expect(store.getState().dialog?.kind).toBe('recovery');
    c.declineRecovery();
    expect(engine.mock.getDesign().settings.machine).toBe('generic-jef');
    // "Start from a template" skips the machine step → machineId null → setting untouched
    await c.finishWelcome(null, [square()], null);
    expect(engine.mock.settings.get(SETTINGS.machine)).toBe('generic-jef');
    c.dispose();
  });

  it('opens HostApi.startupFile through the normal open path', async () => {
    const engine = createMockEngine({ settings: { [SETTINGS.firstRun]: true } });
    let given = false;
    engine.host.startupFile = async () => {
      if (given) return null;
      given = true;
      return { name: 'flower.dst', path: 'C:/designs/flower.dst', bytes: new Uint8Array([1, 2]) };
    };
    const store = createAppStore();
    const c = new Controller(engine, store, createI18n('en'));
    await c.init();
    await c.settled();
    expect(store.getState().design?.objects[0]?.shape.type).toBe('stitches');
    expect(documentName(store.getState(), 'Untitled design')).toBe('flower');
    expect(store.getState().dialog).toBeNull();
    c.dispose();
  });

  it('B7: resizing stitch-only objects beyond ±10 % warns', async () => {
    const { store, c } = await setup();
    await c.openPicked('a.dst', new Uint8Array([1]), null);
    await c.settled();
    const id = store.getState().design!.objects[0].id;
    await c.updateObjects([id], (o) => ({ ...o, transform: [1.05, 0, 0, 1.05, 0, 0] }), 'small');
    await c.settled();
    expect(store.getState().warnings.some((w) => w.code === 'imported_scaled')).toBe(false);
    await c.updateObjects([id], (o) => ({ ...o, transform: [1.85, 0, 0, 1, 0, 0] }), 'big');
    await c.settled();
    expect(store.getState().warnings.find((w) => w.code === 'imported_scaled')?.object).toBe(id);
    expect(store.getState().toasts.some((t) => t.kind === 'warning' && /10 %/.test(t.message))).toBe(true);
    c.dispose();
  });

  it('B10: undo labels follow the current language; new documents get localised thread names', async () => {
    const { store, c } = await setup();
    await c.addObjects([square()], cmdLabel('cmd.template'));
    expect(displayLabel(c.t, store.getState().doc.undoLabel)).toBe('Starter template');
    await c.setLanguage('tr');
    expect(displayLabel(c.t, store.getState().doc.undoLabel)).toBe('Başlangıç şablonu');
    expect(displayLabel(c.t, cmdLabel('cmd.stitchType', { type: '$t:stitch.fill' }))).toBe('Dikiş türü: Dolgu');
    expect(displayLabel(c.t, 'Auto-sequence')).toBe('Otomatik sırala');
    expect(c.t('counts.colors', { count: 1 })).toBe('1 renk');
    await c.setLanguage('en');
    expect(c.t('counts.colors', { count: 1 })).toBe('1 colour');
    expect(c.t('counts.colors', { count: 3 })).toBe('3 colours');
    c.dispose();
  });

  it('B10: a new Turkish document has Turkish thread names (no undo step)', async () => {
    const { store, c } = await setup({ settings: { [SETTINGS.firstRun]: true, [SETTINGS.language]: 'tr' } });
    expect(store.getState().design?.palette[0].name).toBe('Siyah');
    expect(store.getState().doc.canUndo).toBe(false);
    expect(isDirty(store.getState())).toBe(false);
    c.dispose();
  });

  it('B12: Add satin border creates a centre-line border after the shape, selected, one undo step', async () => {
    const { store, c } = await setup();
    const a = square(0);
    const b = square(40);
    await c.addObjects([a, b], 'Add');
    c.select([a.id]);
    expect(await c.addSatinBorder()).toBe(true);
    await c.settled();
    const s = store.getState();
    const objs = s.design!.objects;
    expect(objs.map((o) => o.id)[0]).toBe(a.id);
    const border = objs[1];
    expect(border.stitch).toMatchObject({ type: 'satin', centre_line: true });
    expect(border.thread).toBe(2); // next colour that stands out: White is skipped on natural fabric → Red
    expect(border.name).toBe('Square 0 border');
    expect(s.selection).toEqual([border.id]);
    expect(displayLabel(c.t, s.doc.undoLabel)).toBe('Add satin border');
    // a border itself can't get another border
    expect(await c.addSatinBorder()).toBe(false);
    c.dispose();
  });
});

describe('MCP and external changes (D-32)', () => {
  it('re-syncs in place after an AI app change: keeps view and selection, marks unsaved, offers Undo', async () => {
    const { store, c, engine } = await setup();
    const a = square(0);
    const b = square(40);
    await c.addObjects([a, b], 'Add');
    await c.save();
    c.select([a.id]);
    const view = { centerX: 12, centerY: -7, zoom: 6 };
    c.setView(view);
    expect(isDirty(store.getState())).toBe(false);
    // the AI app recolours b and deletes nothing
    const bObj = engine.mock.getDesign().objects[1];
    engine.mock.externalChange({ type: 'update_object', object: { ...bObj, thread: 4 } }, cmdLabel('cmd.thread'));
    await new Promise((r) => setTimeout(r, 10));
    await c.settled();
    const s = store.getState();
    expect(s.design?.objects[1].thread).toBe(4);
    expect(s.view).toEqual(view);
    expect(s.selection).toEqual([a.id]);
    expect(isDirty(s)).toBe(true);
    const toast = s.toasts.at(-1)!;
    expect(toast.message).toBe('Changed by an AI app: Change thread');
    expect(toast.action?.label).toBe('Undo');
    toast.action!.run();
    await new Promise((r) => setTimeout(r, 10));
    await c.settled();
    expect(store.getState().design?.objects[1].thread).toBe(0);
    c.dispose();
  });

  it('drops the selection of objects an AI app removed', async () => {
    const { store, c, engine } = await setup();
    const a = square(0);
    await c.addObjects([a], 'Add');
    c.select([a.id]);
    engine.mock.externalChange({ type: 'remove_objects', ids: [a.id] }, 'Delete');
    await new Promise((r) => setTimeout(r, 10));
    await c.settled();
    expect(store.getState().selection).toEqual([]);
    c.dispose();
  });

  it('tells the user about an engine restart', async () => {
    const { store, c, engine } = await setup();
    await c.addObjects([square()], 'Add');
    engine.mock.restart(createMockEngine().mock.getDesign());
    await new Promise((r) => setTimeout(r, 10));
    await c.settled();
    expect(store.getState().design?.objects).toHaveLength(0);
    expect(store.getState().doc.canUndo).toBe(false);
    expect(isDirty(store.getState())).toBe(true);
    expect(store.getState().toasts.at(-1)?.message).toMatch(/engine restarted/);
    c.dispose();
  });

  it('turns MCP on and off and makes a new token', async () => {
    const { store, c } = await setup();
    expect(store.getState().mcp?.enabled).toBe(false);
    await c.setMcpEnabled(true);
    const st = store.getState().mcp!;
    expect(st.enabled).toBe(true);
    expect(st.url).toMatch(/^http:\/\/127\.0\.0\.1/);
    const before = st.token;
    await c.regenerateMcpToken();
    expect(store.getState().mcp?.token).not.toBe(before);
    await c.setMcpEnabled(false);
    expect(store.getState().mcp?.enabled).toBe(false);
    c.dispose();
  });

  it('web: WebMCP unavailable stays off with a clear message', async () => {
    const { store, c } = await setup({ platform: 'web', mcpAvailable: false });
    await c.setMcpEnabled(true);
    expect(store.getState().mcp?.enabled).toBe(false);
    expect(store.getState().toasts.at(-1)?.message).toMatch(/isn’t available/);
    c.dispose();
  });
});

describe('tools', () => {
  async function toolSetup() {
    const env = await setup();
    env.store.setState({ viewport: { width: 800, height: 600 } });
    env.c.setView({ centerX: 0, centerY: 0, zoom: 4 });
    const ctx: ToolContext = {
      controller: env.c,
      store: env.store,
      t: env.c.t,
      state: () => env.store.getState(),
      px: (n) => n / env.store.getState().view.zoom,
      toScreen: (p) => worldToScreen(env.store.getState().view, env.store.getState().viewport, p),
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
    return { ...env, ctx, at };
  }

  it('draws a rectangle by dragging and switches back to select', async () => {
    const { store, c, ctx, at } = await toolSetup();
    c.setTool('rect');
    const tool = createTool('rect', ctx);
    tool.down!(at(-10, -10));
    tool.move!(at(10, 5));
    expect(store.getState().toolPreview?.kind).toBe('path');
    tool.up!(at(10, 5));
    await c.settled();
    const o = store.getState().design!.objects[0];
    expect(o.stitch.type).toBe('fill');
    expect(o.name).toBe('Rectangle 1');
    expect(store.getState().tool).toBe('select');
    expect(store.getState().bounds[o.id].max.x).toBeCloseTo(10, 0);
    c.dispose();
  });

  it('draws an open polyline as a running stitch and closes on the first point', async () => {
    const { store, c, ctx, at } = await toolSetup();
    const tool = createTool('line', ctx);
    tool.down!(at(0, 0));
    tool.down!(at(20, 0));
    tool.down!(at(20, 20));
    tool.key!(new KeyboardEvent('keydown', { key: 'Enter' }));
    await c.settled();
    expect(store.getState().design!.objects[0].stitch.type).toBe('run');
    const t2 = createTool('line', ctx);
    t2.down!(at(30, 0));
    t2.down!(at(50, 0));
    t2.down!(at(50, 20));
    t2.down!(at(30, 0)); // a click on the first point closes (on release: a drag would move it)
    t2.up!(at(30, 0, { buttons: 0 }));
    await c.settled();
    expect(store.getState().design!.objects[1].stitch.type).toBe('fill');
    c.dispose();
  });

  it('creates satin lines with a width', async () => {
    const { store, c, ctx, at } = await toolSetup();
    const tool = createTool('satin', ctx);
    tool.down!(at(0, 0));
    tool.down!(at(30, 10));
    tool.doubleClick!(at(30, 10));
    await c.settled();
    expect(store.getState().design!.objects[0].stitch).toMatchObject({ type: 'satin', width: 3, centre_line: false });
    // closing the loop on the first point → closed path sewn as a border (centre_line)
    const loop = createTool('satin', ctx);
    for (const [x, y] of [
      [40, 0],
      [70, 0],
      [70, 30],
      [40, 30],
      [40, 0],
    ])
      loop.down!(at(x, y));
    loop.up!(at(40, 0, { buttons: 0 })); // closes on release
    await c.settled();
    const o = store.getState().design!.objects[1];
    expect(o.stitch).toMatchObject({ type: 'satin', centre_line: true, width: 3 });
    expect(o.shape.type === 'path' && o.shape.path.subpaths[0]).toMatchObject({ closed: true });
    expect(o.shape.type === 'path' && o.shape.path.subpaths[0].nodes).toHaveLength(4);
    c.dispose();
  });

  it('places text and asks the panel to focus the text field', async () => {
    const { store, c, ctx, at } = await toolSetup();
    createTool('text', ctx).down!(at(5, 6));
    await c.settled();
    const o = store.getState().design!.objects[0];
    expect(o.shape.type).toBe('text');
    expect(o.transform).toEqual([1, 0, 0, 1, 5, 6]);
    expect(store.getState().focusField).toBe('text');
    c.dispose();
  });

  it('selects, moves with one update per drag, and nudges', async () => {
    const { engine, store, c, ctx, at } = await toolSetup();
    const a = square(0, 20);
    await c.addObjects([a], 'Add');
    c.select([]);
    await c.settled();
    const tool = createTool('select', ctx);
    // click selects
    tool.down!(at(10, 10));
    await new Promise((r) => setTimeout(r, 5));
    tool.up!(at(10, 10));
    await new Promise((r) => setTimeout(r, 5));
    expect(store.getState().selection).toEqual([a.id]);
    // drag moves
    const applies = engine.mock.calls.filter((x) => x === 'apply').length;
    tool.down!(at(10, 10));
    tool.move!(at(15, 10));
    tool.move!(at(20, 12));
    expect(store.getState().dragTransform).toEqual([1, 0, 0, 1, 10, 2]);
    tool.up!(at(20, 12));
    await new Promise((r) => setTimeout(r, 20));
    await c.settled();
    expect(engine.mock.calls.filter((x) => x === 'apply').length).toBe(applies + 1);
    expect(engine.mock.getDesign().objects[0].transform).toEqual([1, 0, 0, 1, 10, 2]);
    expect(store.getState().dragTransform).toBeNull();
    // arrow nudge
    expect(tool.key!(new KeyboardEvent('keydown', { key: 'ArrowRight', shiftKey: true }))).toBe(true);
    await c.settled();
    expect(engine.mock.getDesign().objects[0].transform).toEqual([1, 0, 0, 1, 15, 2]);
    c.dispose();
  });

  it('the angle handle switches an automatic satin to a fixed angle (one undo step)', async () => {
    const { store, c, ctx, at } = await toolSetup();
    const satin = switchStitch(square(0, 20), 'satin');
    await c.addObjects([satin], 'Add');
    await c.settled();
    expect(store.getState().design!.objects[0].stitch).toMatchObject({ type: 'satin', angle_deg: null });
    const h = stateAngleHandle(store.getState(), ctx.toScreen)!;
    expect(h.auto).toBe(true);
    const tool = createTool('select', ctx);
    const toWorld = (p: { x: number; y: number }) => ({ x: (p.x - 400) / 4, y: (p.y - 300) / 4 });
    // a click on the knob without dragging keeps it automatic
    tool.down!({ ...at(0, 0), screen: h.knob, world: toWorld(h.knob) });
    tool.up!({ ...at(0, 0), screen: h.knob, world: toWorld(h.knob) });
    await c.settled();
    expect(store.getState().design!.objects[0].stitch).toMatchObject({ angle_deg: null });
    // dragging it down (90° clockwise from the centre) sets a fixed angle with live preview
    tool.down!({ ...at(0, 0), screen: h.knob, world: toWorld(h.knob) });
    tool.move!(at(h.center.x, h.center.y + 10));
    expect(store.getState().dragAngle).toBe(90);
    tool.up!(at(h.center.x, h.center.y + 10));
    await new Promise((r) => setTimeout(r, 10));
    await c.settled();
    expect(store.getState().design!.objects[0].stitch).toMatchObject({ type: 'satin', angle_deg: 90 });
    expect(displayLabel(c.t, store.getState().doc.undoLabel)).toBe('Stitch angle');
    expect(store.getState().dragAngle).toBeNull();
    c.dispose();
  });

  it('selects with a marquee', async () => {
    const { store, c, ctx, at } = await toolSetup();
    const a = square(0, 10);
    const b = square(40, 10);
    await c.addObjects([a, b], 'Add');
    c.select([]);
    const tool = createTool('select', ctx);
    tool.down!(at(-20, -20));
    await new Promise((r) => setTimeout(r, 5));
    tool.move!(at(20, 20));
    expect(store.getState().toolPreview?.kind).toBe('marquee');
    tool.up!(at(20, 20));
    await new Promise((r) => setTimeout(r, 5));
    expect(store.getState().selection).toEqual([a.id]);
    c.dispose();
  });
});
