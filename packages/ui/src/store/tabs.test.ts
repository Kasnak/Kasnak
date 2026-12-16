// Tabs (D-39): several documents, per-tab state, cross-tab clipboard, close prompts, recovery.

import { describe, expect, it, vi } from 'vitest';
import type { Design, KObject } from '@kasnak/engine-api';
import { createI18n } from '../i18n';
import { createMockEngine, type MockEngineOptions } from '../testing/mockEngine';
import { rectanglePath } from '../lib/shapes';
import { makePathObject } from '../lib/objects';
import { CLIPBOARD_PREFIX, makeClipboard, mergeThreads, parseClipboard, serializeClipboard } from '../lib/clipboard';
import { AUTOSAVE_SOON_MS, Controller, SETTINGS } from './controller';
import { createAppStore, isDirty } from './store';
import { displayLabel } from '../app/labels';

async function setup(opts: MockEngineOptions = {}) {
  const engine = createMockEngine({ settings: { [SETTINGS.firstRun]: true }, ...opts });
  const store = createAppStore();
  const c = new Controller(engine, store, createI18n('en'));
  await c.init();
  await c.settled();
  return { engine, store, c };
}

const square = (x = 0, size = 20, thread = 0): KObject => ({ ...makePathObject(rectanglePath({ x, y: 0 }, { x: x + size, y: size }), thread, `Square ${x}`) });
const kas = (d: Design) => new TextEncoder().encode(JSON.stringify(d));
const tick = (ms = 0) => new Promise((r) => setTimeout(r, ms));

describe('tabs (D-39)', () => {
  it('each tab keeps its own document, selection, view and AI chat; switching restores them without re-fetching', async () => {
    const { engine, store, c } = await setup();
    expect(c.tabsSupported).toBe(true);
    const a = square();
    await c.addObjects([a], 'Add');
    await c.settled();
    c.setView({ centerX: 12, centerY: -4, zoom: 7 });
    store.setState({ aiMessages: [{ id: 1, role: 'user', content: 'hello' }] });
    const firstTab = store.getState().activeTab;

    await c.newTab();
    await c.settled();
    let s = store.getState();
    expect(s.tabs).toHaveLength(2);
    expect(s.activeTab).not.toBe(firstTab);
    expect(s.design?.objects).toHaveLength(0);
    expect(s.selection).toEqual([]);
    expect(s.aiMessages).toEqual([]);
    expect(s.doc.canUndo).toBe(false);
    expect(isDirty(s)).toBe(false);
    expect(engine.mock.active()).not.toBe(engine); // MCP acts on the new tab
    await c.addObjects([square(50), square(80)], 'Add two');
    await c.settled();

    const heavy = engine.mock.calls.filter((x) => x === 'pattern').length;
    await c.activateTab(firstTab);
    await c.settled();
    s = store.getState();
    expect(s.design?.objects.map((o) => o.id)).toEqual([a.id]);
    expect(s.selection).toEqual([a.id]);
    expect(s.view).toEqual({ centerX: 12, centerY: -4, zoom: 7 });
    expect(s.aiMessages).toHaveLength(1);
    expect(s.pattern).not.toBeNull();
    expect(s.tabs.find((t) => t.id !== firstTab)?.dirty).toBe(true);
    expect(engine.mock.calls.filter((x) => x === 'pattern').length).toBe(heavy); // nothing re-fetched
    expect(engine.mock.active()).toBe(engine);
    // undo acts on the active tab only
    await c.undo();
    expect(store.getState().design?.objects).toHaveLength(0);
    await c.nextTab(1);
    expect(store.getState().design?.objects).toHaveLength(2);
    c.dispose();
  });

  it('Open reuses an untouched Untitled tab, otherwise opens a new tab; an already open file is just shown', async () => {
    const { store, c } = await setup();
    await c.openPicked('a.dst', new Uint8Array([1]), 'C:/x/a.dst');
    await c.settled();
    expect(store.getState().tabs).toHaveLength(1);
    expect(store.getState().file.name).toBe('a');
    await c.openPicked('b.dst', new Uint8Array([1]), 'C:/x/b.dst');
    await c.settled();
    expect(store.getState().tabs).toHaveLength(2);
    expect(store.getState().file.name).toBe('b');
    // .kas with a path: opening it again shows its tab
    const d = createMockEngine().mock.getDesign();
    d.objects = [square()];
    await c.openPicked('c.kas', kas(d), 'C:/x/c.kas');
    expect(store.getState().tabs).toHaveLength(3);
    const cTab = store.getState().activeTab;
    await c.activateTab(store.getState().tabs[0].id);
    await c.openPicked('c.kas', kas(d), 'C:/x/c.kas');
    expect(store.getState().tabs).toHaveLength(3);
    expect(store.getState().activeTab).toBe(cTab);
    // Import adds to the current tab
    await c.importPicked('d.dst', new Uint8Array([1]));
    await c.settled();
    expect(store.getState().tabs).toHaveLength(3);
    expect(store.getState().design?.objects).toHaveLength(2);
    c.dispose();
  });

  it('New opens a new tab without asking; files from the OS open one tab each', async () => {
    const { engine, store, c } = await setup();
    await c.addObjects([square()], 'Add');
    await c.newDocument();
    expect(store.getState().dialog).toBeNull();
    expect(store.getState().tabs).toHaveLength(2);
    engine.mock.openFiles([
      { name: 'x.dst', path: 'C:/x/x.dst', bytes: new Uint8Array([1]) },
      { name: 'y.dst', path: 'C:/x/y.dst', bytes: new Uint8Array([2]) },
    ]);
    await tick(20);
    await c.settled();
    // the empty new tab was reused for the first file
    expect(store.getState().tabs.map((t) => t.title)).toEqual(['Untitled design', 'x', 'y']);
    c.dispose();
  });

  it('copy in one tab, paste in another: threads merged into the palette, one undo step', async () => {
    const { store, c } = await setup();
    const teal = { color: '#2a9d8f', name: 'Teal' };
    await c.setPalette([...store.getState().design!.palette, teal]);
    const tealIndex = store.getState().design!.palette.length - 1;
    const a = square(0, 20, tealIndex);
    const b = square(30, 10, 0); // Black: exists in the target too
    await c.addObjects([a, b], 'Add');
    await c.settled();
    const data = c.copySelection()!;
    expect(data.threads.map((t) => t.name)).toEqual(['Black', 'Teal']);

    await c.newTab();
    c.setView({ centerX: 100, centerY: 100, zoom: 4 });
    const before = store.getState().design!.palette.length;
    expect(await c.paste()).toBe(true);
    await c.settled();
    const d = store.getState().design!;
    expect(d.palette).toHaveLength(before + 1); // Teal appended once, Black reused
    expect(d.palette.at(-1)).toMatchObject(teal);
    const pastedA = d.objects.find((o) => o.name === a.name)!;
    const pastedB = d.objects.find((o) => o.name === b.name)!;
    expect(pastedA.thread).toBe(before);
    expect(pastedB.thread).toBe(0);
    expect(pastedA.id).not.toBe(a.id);
    // another tab: centred in the view
    const bounds = Object.values(store.getState().bounds);
    const cx = (Math.min(...bounds.map((r) => r.min.x)) + Math.max(...bounds.map((r) => r.max.x))) / 2;
    expect(cx).toBeCloseTo(100, 0);
    expect(store.getState().selection).toHaveLength(2);
    expect(displayLabel(c.t, store.getState().doc.undoLabel)).toBe('Paste');
    await c.undo();
    expect(store.getState().design!.objects).toHaveLength(0);
    expect(store.getState().design!.palette).toHaveLength(before);

    // paste in place keeps the coordinates
    await c.paste('inPlace');
    await c.settled();
    const inPlace = store.getState().design!.objects.find((o) => o.name === a.name)!;
    expect(inPlace.transform ?? null).toBeNull();
    c.dispose();
  });

  it('same tab: each paste lands a little further away', async () => {
    const { store, c } = await setup();
    await c.addObjects([square()], 'Add');
    c.copySelection();
    await c.paste();
    await c.paste();
    await c.settled();
    const t = store.getState().design!.objects.map((o) => o.transform?.[4] ?? 0);
    expect(t).toEqual([0, 2, 4]);
    c.dispose();
  });

  it('system clipboard text: objects copied in another Kasnak window paste with their threads', async () => {
    const { store, c } = await setup();
    const other = createMockEngine().mock.getDesign();
    other.palette = [{ color: '#ff00aa', name: 'Pink' }];
    const o = square(0, 10, 0);
    other.objects = [o];
    const text = serializeClipboard(makeClipboard(other, [o], { [o.id]: { min: { x: 0, y: 0 }, max: { x: 10, y: 10 } } }, 'elsewhere'));
    expect(text.startsWith(CLIPBOARD_PREFIX)).toBe(true);
    expect(parseClipboard('hello')).toBeNull();
    expect(parseClipboard(CLIPBOARD_PREFIX + '{"broken"')).toBeNull();
    const parsed = parseClipboard(text)!;
    expect(parsed.sourceTab).toBeNull();
    expect(await c.pasteFromEvent(text)).toBe(true);
    await c.settled();
    const d = store.getState().design!;
    expect(d.palette.at(-1)?.name).toBe('Pink');
    expect(d.objects[0].thread).toBe(d.palette.length - 1);
    c.dispose();
  });

  it('mergeThreads reuses identical threads (case-insensitive) and appends the rest', () => {
    const palette = [
      { color: '#000000', name: 'Black' },
      { color: '#FFFFFF', name: 'White' },
    ];
    const r = mergeThreads(palette, [
      { color: '#ffffff', name: 'white' },
      { color: '#ff0000', name: 'Red' },
      { color: '#000000', name: 'Black', code: '1000' },
    ]);
    expect(r.map).toEqual([1, 2, 3]);
    expect(r.palette).toHaveLength(4);
    expect(mergeThreads(palette, [{ color: '#000000', name: 'Black' }])).toMatchObject({ changed: false, map: [0] });
  });

  it('closing a tab with unsaved changes asks; the last tab becomes an empty Untitled', async () => {
    const { engine, store, c } = await setup();
    const first = store.getState().activeTab;
    await c.newTab();
    await c.addObjects([square()], 'Add');
    const second = store.getState().activeTab;
    await c.activateTab(first);

    // closing the dirty background tab shows it and asks
    let closing = c.closeTab(second);
    await tick(10);
    let d = store.getState().dialog;
    expect(store.getState().activeTab).toBe(second);
    expect(d?.kind).toBe('unsaved');
    if (d?.kind !== 'unsaved') throw new Error();
    c.closeDialog();
    d.resolve('cancel');
    expect(await closing).toBe(false);
    expect(store.getState().tabs).toHaveLength(2);

    closing = c.closeTab(second);
    await tick(10);
    d = store.getState().dialog;
    if (d?.kind !== 'unsaved') throw new Error();
    c.closeDialog();
    d.resolve('discard');
    expect(await closing).toBe(true);
    expect(store.getState().tabs).toHaveLength(1);
    expect(store.getState().activeTab).toBe(first);
    expect(engine.mock.calls).toContain('closeDocument');
    expect(engine.mock.documents()).toHaveLength(1);

    // the last tab is reset, not closed
    await c.addObjects([square()], 'Add');
    closing = c.closeTab();
    await tick(10);
    d = store.getState().dialog;
    if (d?.kind !== 'unsaved') throw new Error();
    c.closeDialog();
    d.resolve('discard');
    await closing;
    await c.settled();
    expect(store.getState().tabs).toHaveLength(1);
    expect(store.getState().design?.objects).toHaveLength(0);
    expect(store.getState().doc.canUndo).toBe(false);
    expect(c.anyDirty()).toBe(false);
    c.dispose();
  });

  it('the window close guard sees unsaved changes in any tab', async () => {
    const { c } = await setup();
    await c.addObjects([square()], 'Add');
    await c.newTab();
    expect(isDirty(c.store.getState())).toBe(false);
    expect(c.anyDirty()).toBe(true);
    c.dispose();
  });

  it('autosaves each unsaved tab under its own key; recovery restores each into its own tab', async () => {
    const { engine, c } = await setup();
    await c.addObjects([square()], 'Add');
    await c.newTab();
    await c.addObjects([square(40)], 'Add');
    await c.autosave();
    const keys = engine.mock.autosaves.map((a) => a.docKey);
    expect(keys).toHaveLength(2);
    expect(new Set(keys).size).toBe(2);
    c.dispose();

    const d1 = createMockEngine().mock.getDesign();
    d1.objects = [square()];
    const d2 = createMockEngine().mock.getDesign();
    d2.objects = [square(), square(30)];
    const now = new Date().toISOString();
    const r = await setup({
      recoveries: [
        { docKey: 'old-1', name: 'Rose', savedAt: now, bytes: kas(d1) },
        { docKey: 'old-2', name: 'Tulip', savedAt: now, bytes: kas(d2) },
      ],
    });
    const dlg = r.store.getState().dialog;
    expect(dlg?.kind).toBe('recovery');
    if (dlg?.kind !== 'recovery') throw new Error();
    expect(dlg.items).toHaveLength(2);
    await r.c.restoreRecoveries(dlg.items!);
    await r.c.settled();
    const s = r.store.getState();
    expect(s.tabs).toHaveLength(2);
    expect(s.design?.objects).toHaveLength(2); // Tulip is active
    expect(s.tabs.every((t) => t.dirty || t.id === s.activeTab)).toBe(true);
    expect(r.engine.mock.clearedRecoveries).toEqual(expect.arrayContaining(['old-1', 'old-2']));
    r.c.dispose();
  });

  it('a reloaded page carries on without asking, and drops the old copies only once it has new ones', async () => {
    const d = createMockEngine().mock.getDesign();
    d.objects = [square()];
    const item = (docKey: string, name: string, savedAt: string) => ({ docKey, name, savedAt, bytes: kas(d), reloaded: true });
    const recoveries = [item('old-2', 'Tulip', '2026-12-16T10:00:02Z'), item('old-1', 'Rose', '2026-12-16T10:00:01Z')];
    const r = await setup({ recoveries });
    await r.c.settled();
    expect(r.store.getState().dialog).toBeNull();
    expect(r.store.getState().tabs.map((t) => t.title)).toEqual(['Rose', 'Tulip']);
    expect(r.engine.mock.autosaves.map((a) => a.name)).toEqual(['Rose', 'Tulip']);
    expect(r.engine.mock.clearedRecoveries).toEqual(expect.arrayContaining(['old-1', 'old-2']));
    r.c.dispose();
  });

  it('keeps the old copy when the restored design cannot be stored', async () => {
    const d = createMockEngine().mock.getDesign();
    d.objects = [square()];
    const { engine, store, c } = await setup({ recoveries: [{ docKey: 'old-1', name: 'Rose', savedAt: new Date().toISOString(), bytes: kas(d) }] });
    const dlg = store.getState().dialog;
    if (dlg?.kind !== 'recovery') throw new Error();
    engine.host.autosave = () => Promise.reject(new Error('quota'));
    await c.restoreRecovery(dlg.info);
    expect(store.getState().design?.objects).toHaveLength(1);
    expect(engine.mock.clearedRecoveries).not.toContain('old-1');
    c.dispose();
  });

  it('web: a change is autosaved within seconds, and at once when the page is hidden', async () => {
    const { engine, c } = await setup({ platform: 'web' });
    await c.addObjects([square()], 'Add');
    await c.settled();
    expect(engine.mock.autosaves).toHaveLength(0);
    await vi.waitFor(() => expect(engine.mock.autosaves).toHaveLength(1), { timeout: AUTOSAVE_SOON_MS + 1500 });
    await c.addObjects([square(40)], 'Add');
    await c.settled();
    const visible = vi.spyOn(document, 'visibilityState', 'get').mockReturnValue('hidden');
    document.dispatchEvent(new Event('visibilitychange'));
    await vi.waitFor(() => expect(engine.mock.autosaves).toHaveLength(2), { timeout: 500 });
    visible.mockRestore();
    c.dispose();
  });

  it('opening a file keeps the autosaves of the other tabs and the work of a crashed session', async () => {
    const d = createMockEngine().mock.getDesign();
    d.objects = [square()];
    // Started by double-clicking a design after a crash: the crashed work is still offered.
    const started = createMockEngine({
      platform: 'desktop',
      settings: { [SETTINGS.firstRun]: true },
      recoveries: [{ docKey: 'old-1', name: 'Rose', savedAt: new Date().toISOString(), bytes: kas(d) }],
    });
    started.host.startupFile = async () => ({ name: 'tulip.kas', bytes: kas(d), path: 'C:/x/tulip.kas' });
    const store = createAppStore();
    const first = new Controller(started, store, createI18n('en'));
    await first.init();
    await first.settled();
    expect(store.getState().dialog?.kind).toBe('recovery');
    first.dispose();

    const { engine, c } = await setup();
    await c.addObjects([square()], 'Add');
    await c.autosave();
    const unsaved = c.engine.documentId;
    expect(engine.mock.autosaves.map((a) => a.docKey)).toEqual([unsaved]);
    await c.openPicked('tulip.kas', kas(d), 'C:/x/tulip.kas');
    await c.openPicked('broken.kas', new Uint8Array([1]), 'C:/x/broken.kas');
    expect(engine.mock.clearedRecoveries).not.toContain(undefined);
    expect(engine.mock.clearedRecoveries).not.toContain(unsaved);
    c.dispose();
  });

  it('declining recovery clears every autosave', async () => {
    const d1 = createMockEngine().mock.getDesign();
    const now = new Date().toISOString();
    const { engine, store, c } = await setup({
      recoveries: [
        { docKey: 'k1', name: 'A', savedAt: now, bytes: kas(d1) },
        { docKey: 'k2', name: 'B', savedAt: now, bytes: kas(d1) },
      ],
    });
    const dlg = store.getState().dialog;
    if (dlg?.kind !== 'recovery') throw new Error();
    c.declineRecovery(dlg.items);
    await tick();
    expect(engine.mock.clearedRecoveries).toEqual(['k1', 'k2']);
    c.dispose();
  });

  it('an outside change to a background tab is picked up when it becomes active', async () => {
    const { engine, store, c } = await setup();
    const first = store.getState().activeTab;
    await c.newTab();
    engine.mock.externalChange({ type: 'add_object', object: square(), index: null }, 'AI added a square');
    await tick();
    expect(store.getState().design?.objects).toHaveLength(0);
    expect(store.getState().tabs.find((t) => t.id === first)?.dirty).toBe(true);
    await c.activateTab(first);
    await c.settled();
    expect(store.getState().design?.objects).toHaveLength(1);
    c.dispose();
  });

  it('duplicate tab and copy whole design to a new tab', async () => {
    const { store, c } = await setup();
    await c.rename('Roses');
    await c.addObjects([square(), square(30)], 'Add');
    const first = store.getState().activeTab;
    await c.duplicateTab(first);
    await c.settled();
    let s = store.getState();
    expect(s.tabs).toHaveLength(2);
    expect(s.design?.objects).toHaveLength(2);
    expect(s.design?.meta.name).toBe('Roses copy');
    expect(s.doc.canUndo).toBe(false);
    expect(isDirty(s)).toBe(true);
    await c.copyDesignToNewTab(first);
    await c.settled();
    s = store.getState();
    expect(s.tabs).toHaveLength(3);
    expect(s.design?.objects).toHaveLength(2);
    expect(displayLabel(c.t, s.doc.undoLabel)).toBe('Paste');
    c.dispose();
  });

  it('reorders tabs and switches with Ctrl+number semantics', async () => {
    const { store, c } = await setup();
    await c.newTab();
    await c.newTab();
    const ids = store.getState().tabs.map((t) => t.id);
    c.moveTab(ids[2], 0);
    expect(store.getState().tabs.map((t) => t.id)).toEqual([ids[2], ids[0], ids[1]]);
    await c.activateIndex(1);
    expect(store.getState().activeTab).toBe(ids[0]);
    await c.activateIndex(8); // Ctrl+9 = last
    expect(store.getState().activeTab).toBe(ids[1]);
    await c.nextTab(1);
    expect(store.getState().activeTab).toBe(ids[2]);
    c.dispose();
  });
});
