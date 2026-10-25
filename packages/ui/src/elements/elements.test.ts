// ui-elements (K4) logic against the mock engine: inserting elements (LB-07), my elements, elements on
// keys (LB-08), frames around the selection / design (AR-17), the monogram designer's building and
// measuring (LT-20), stored prefs and the library backup.

import { afterEach, describe, expect, it } from 'vitest';
import { getElement, getFrame } from '@kasnak/elements';
import type { Design, KObject } from '@kasnak/engine-api';
import { createI18n } from '../i18n';
import { createMockEngine, type MockEngineOptions } from '../testing/mockEngine';
import { Controller, SETTINGS } from '../store/controller';
import { createAppStore } from '../store/store';
import { displayLabel } from '../app/labels';
import { makePathObject } from '../lib/objects';
import { rectanglePath } from '../lib/shapes';
import { createActions } from '../app/actions';
import { reservedReason } from '../shell/shortcuts';
import { applyRestore, collectBackup, parseBackup } from '../library/backup';
import { closeScratch } from '../lettering/scratch';
import { builtinItem, insertCommands, insertItem, findItem } from './insert';
import { elementsStore, ELEMENTS_SETTINGS, KEY_SLOTS } from './state';
import { installElements } from './install';
import { insertFromKey, openFrame, openPanel, slotActionId } from './actions';
import { assignKey, removeElement, saveSelectionAsElement, selectionAsElement } from './userElements';
import { sanitizeKeys, sanitizeStyles, sanitizeUserElement, sanitizeUserElements } from './prefs';
import { contentPoints, frameCommands, frameTarget } from './frame';
import { buildForm, defaultForm, measureLetters, measuredBox, monogramCommands, normaliseLetters, styleFromForm, unmeasured } from './monogram';

const cleanups: (() => void | Promise<void>)[] = [];
afterEach(async () => {
  for (const f of cleanups.splice(0)) await f();
});

const rect = (x0: number, y0: number, x1: number, y1: number, thread = 0, name = 'Box') => makePathObject(rectanglePath({ x: x0, y: y0 }, { x: x1, y: y1 }), thread, name);

async function setup(objects: KObject[] = [], opts: MockEngineOptions = {}, lang: 'en' | 'tr' = 'en') {
  const base = createMockEngine().mock.getDesign();
  const engine = createMockEngine({ ...opts, design: { ...base, objects }, settings: { [SETTINGS.firstRun]: true, ...(opts.settings ?? {}) } });
  const store = createAppStore();
  const i18n = createI18n(lang);
  const c = new Controller(engine, store, i18n);
  const uninstall = installElements(c);
  await c.init();
  await c.settled();
  if (lang === 'tr') await c.setLanguage('tr');
  // prefs load
  await new Promise((r) => setTimeout(r, 0));
  cleanups.push(async () => {
    uninstall();
    await closeScratch(c);
    c.dispose();
  });
  const label = () => displayLabel(c.t, store.getState().doc.undoLabel);
  return { engine, store, c, label, design: () => store.getState().design! };
}

describe('inserting elements (LB-07)', () => {
  it('insertCommands: threads merged (identical reused), objects moved, one group, localised parts', () => {
    const d = createMockEngine().mock.getDesign();
    const wreath = builtinItem(getElement('kasnak.laurel-wreath')!);
    const t = createI18n('tr').t;
    const plan = insertCommands(d, wreath, { at: { x: 10, y: -5 }, thread: null, lang: 'tr', t });
    const palette = plan.commands.find((x) => x.type === 'set_palette');
    expect(palette && palette.type === 'set_palette' && palette.palette.at(-1)!.name).toBe('Yaprak yeşili');
    const adds = plan.commands.filter((x) => x.type === 'add_object');
    expect(adds).toHaveLength(wreath.objects.length);
    expect(plan.ids).toHaveLength(wreath.objects.length);
    for (const a of adds) {
      if (a.type !== 'add_object') continue;
      expect(a.object.transform).toEqual([1, 0, 0, 1, 10, -5]);
      expect(a.object.thread).toBe(d.palette.length);
      expect(wreath.objects.some((o) => o.id === a.object.id)).toBe(false);
    }
    expect(adds.map((a) => (a.type === 'add_object' ? a.object.name : ''))).toContain('Yaprak');
    const groups = plan.commands.find((x) => x.type === 'set_groups');
    expect(groups && groups.type === 'set_groups' && groups.groups.at(-1)).toMatchObject({ name: 'Defne çelengi', members: plan.ids });

    // an identical thread already in the palette is reused (no new palette slot)
    const withLeaf: Design = { ...d, palette: [...d.palette, { color: '#3d7a3a', name: 'Leaf green' }] };
    const again = insertCommands(withLeaf, wreath, { at: { x: 0, y: 0 }, thread: null, lang: 'en', t: createI18n('en').t });
    expect(again.commands.some((x) => x.type === 'set_palette')).toBe(false);

    // one colour: every object gets the active thread
    const mono = insertCommands(d, builtinItem(getElement('kasnak.crown')!), { at: { x: 0, y: 0 }, thread: 3, lang: 'en', t });
    expect(mono.commands.every((x) => x.type !== 'add_object' || x.object.thread === 3)).toBe(true);
    expect(mono.commands.some((x) => x.type === 'set_palette')).toBe(false);
  });

  it('insertItem: one undo step "Insert …", grouped, selected; undo removes it all', async () => {
    const { c, store, label, design } = await setup([rect(-10, -10, 10, 10)]);
    const crown = findItem(c, 'kasnak.crown')!;
    const ids = await insertItem(c, crown, { x: 30, y: 20 });
    await c.settled();
    expect(ids).toHaveLength(crown.objects.length);
    expect(label()).toBe('Insert Crown');
    expect(design().objects).toHaveLength(1 + crown.objects.length);
    expect(store.getState().selection.slice().sort()).toEqual(ids!.slice().sort());
    expect(design().groups?.find((g) => g.name === 'Crown')?.members.length).toBe(crown.objects.length);
    expect(design().palette.some((t) => t.name === 'Old gold')).toBe(true);
    await c.undo();
    await c.settled();
    expect(design().objects).toHaveLength(1);
  });

  it('a single-object element is not grouped; the view centre is the default spot', async () => {
    const { c, store, design } = await setup();
    const one = { ...builtinItem(getElement('kasnak.heart')!), objects: [getElement('kasnak.heart')!.objects[0]] };
    store.setState({ view: { centerX: 12, centerY: 7, zoom: 4 } });
    await insertItem(c, one);
    await c.settled();
    expect(design().objects[0].transform).toEqual([1, 0, 0, 1, 12, 7]);
    expect(design().groups ?? []).toHaveLength(0);
  });

  it('dropping a tile on the canvas inserts at the drop point', async () => {
    const { c, store, design } = await setup();
    store.setState({ viewport: { width: 400, height: 300 } });
    c.setView({ centerX: 0, centerY: 0, zoom: 2 });
    const canvas = document.createElement('div');
    canvas.className = 'k-canvas';
    document.body.appendChild(canvas);
    cleanups.push(() => canvas.remove());
    const ev = new MouseEvent('drop', { bubbles: true, cancelable: true, clientX: 300, clientY: 150 });
    Object.defineProperty(ev, 'dataTransfer', { value: { types: ['application/x-kasnak-element'], getData: () => JSON.stringify({ id: 'kasnak.divider' }) } });
    canvas.dispatchEvent(ev);
    await new Promise((r) => setTimeout(r, 0));
    await c.settled();
    expect(design().objects).toHaveLength(getElement('kasnak.divider')!.objects.length);
    // 100 px right of the centre at 2 px/mm = 50 mm
    expect(design().objects[0].transform![4]).toBeCloseTo(50, 5);
  });
});

describe('my elements', () => {
  it('saves the selection centred with only its threads and groups; same name replaces; persisted', async () => {
    const a = rect(10, 10, 30, 20, 2, 'A');
    const b = rect(30, 10, 50, 30, 4, 'B');
    const other = rect(-50, -50, -40, -40, 1, 'Other');
    const { c, engine, design } = await setup([a, b, other]);
    c.select([a.id, b.id]);
    await c.settled();
    const el = saveSelectionAsElement(c, 'Club logo', ['logo', 'Club'])!;
    expect(el.id).toMatch(/^my\./);
    expect(el.objects).toHaveLength(2);
    expect(el.threads).toEqual([design().palette[2], design().palette[4]]);
    expect(el.objects.map((o) => o.thread)).toEqual([0, 1]);
    expect(el.tags).toEqual(['logo', 'club']);
    // centred: the union box (10..50, 10..30) moved by (-30, -20)
    expect(el.objects[0].transform![4]).toBeCloseTo(-30, 0);
    expect(el.objects[0].transform![5]).toBeCloseTo(-20, 0);
    const s0 = c.store.getState();
    const bw = Math.max(s0.bounds[a.id].max.x, s0.bounds[b.id].max.x) - Math.min(s0.bounds[a.id].min.x, s0.bounds[b.id].min.x);
    expect(el.size.width).toBeCloseTo(bw, 5);
    expect(el.size.width).toBeGreaterThanOrEqual(40);
    expect(engine.mock.settings.get(ELEMENTS_SETTINGS.mine)).toHaveLength(1);
    // the same name replaces the element (same id)
    c.select([a.id]);
    const again = saveSelectionAsElement(c, 'club LOGO')!;
    expect(again.id).toBe(el.id);
    expect(elementsStore(c).getState().mine).toHaveLength(1);
    expect(elementsStore(c).getState().mine[0].objects).toHaveLength(1);
  });

  it('keeps groups of the saved objects and rebuilds them under the element group on insert', async () => {
    const a = rect(0, 0, 10, 10);
    const b = rect(20, 0, 30, 10);
    const cc = rect(40, 0, 50, 10);
    const base = createMockEngine().mock.getDesign();
    const d: Design = { ...base, objects: [a, b, cc], groups: [{ id: crypto.randomUUID(), name: 'Pair', parent: null, members: [a.id, b.id] }] };
    const el = selectionAsElement(d, [a.id, b.id, cc.id], { [a.id]: { min: { x: 0, y: 0 }, max: { x: 10, y: 10 } }, [b.id]: { min: { x: 20, y: 0 }, max: { x: 30, y: 10 } }, [cc.id]: { min: { x: 40, y: 0 }, max: { x: 50, y: 10 } } }, 'Three')!;
    expect(el.groups).toHaveLength(1);
    expect(el.groups[0].members).toHaveLength(2);
    const { c, design } = await setup();
    elementsStore(c).setState({ mine: [el] });
    await insertItem(c, findItem(c, el.id)!, { x: 0, y: 0 });
    await c.settled();
    const groups = design().groups!;
    const top = groups.find((g) => g.name === 'Three')!;
    const pair = groups.find((g) => g.name === 'Pair')!;
    expect(pair.parent).toBe(top.id);
    expect(top.members).toHaveLength(1);
    expect(pair.members).toHaveLength(2);
  });

  it('delete offers undo, and its keys come back too', async () => {
    const { c, store } = await setup([rect(0, 0, 10, 10)]);
    c.select([store.getState().design!.objects[0].id]);
    const el = saveSelectionAsElement(c, 'Box')!;
    assignKey(c, '3', el.id);
    removeElement(c, el.id);
    expect(elementsStore(c).getState().mine).toHaveLength(0);
    expect(elementsStore(c).getState().keys['3']).toBeUndefined();
    const toast = store.getState().toasts.at(-1)!;
    toast.action!.run();
    expect(elementsStore(c).getState().mine.map((e) => e.id)).toEqual([el.id]);
    expect(elementsStore(c).getState().keys['3']).toBe(el.id);
  });

  it('sanitisers drop damaged data and bound sizes', () => {
    expect(sanitizeUserElement({ id: 'my.x', name: 'x', threads: [{ color: '#zzz', name: 'bad' }], objects: [{}] })).toBeNull();
    expect(sanitizeUserElement({ id: 'evil', threads: [], objects: [] })).toBeNull();
    const ok = { id: 'my.a', name: ' A ', threads: [{ color: '#AABBCC', name: 'T' }], objects: [rect(0, 0, 1, 1)], groups: [{ id: 'g', members: ['nope'] }] };
    const s = sanitizeUserElement(ok)!;
    expect(s.name).toBe('A');
    expect(s.threads[0].color).toBe('#aabbcc');
    expect(s.groups[0].members).toEqual([]);
    expect(sanitizeUserElement({ ...ok, objects: [{ ...rect(0, 0, 1, 1), thread: 5 }] })).toBeNull();
    const huge = { ...ok, name: 'x'.repeat(3_000_000) };
    expect(sanitizeUserElement(huge)).toBeNull();
    expect(sanitizeUserElements([ok, ok, 'junk'])).toHaveLength(1);
    expect(sanitizeKeys({ 1: 'kasnak.crown', 2: 'javascript:alert(1)', 11: 'kasnak.heart' })).toEqual({ 1: 'kasnak.crown' });
    expect(sanitizeStyles([{ id: 's', layout: 'nope' }])).toEqual([]);
  });
});

describe('elements on keys (LB-08)', () => {
  it('ten slots in the registry: Alt+digit on the desktop, Alt+Shift+digit on the web, none reserved', async () => {
    const { c } = await setup();
    const acts = createActions(c);
    for (const slot of KEY_SLOTS) {
      const a = acts.find((x) => x.id === slotActionId(slot))!;
      expect(a.keys).toEqual([`alt+${slot}`]);
      expect(reservedReason(a.keys![0], { web: false, tabs: true })).toBeNull();
    }
    const web = await setup([], { platform: 'web' });
    const wa = createActions(web.c).find((x) => x.id === 'elements.key1')!;
    expect(wa.keys).toEqual(['alt+shift+1']);
    expect(reservedReason('alt+shift+1', { web: true, tabs: true })).toBeNull();
    // the library, frame and monogram actions are in the Arrange menu group
    expect(acts.filter((a) => ['arrange.elements', 'arrange.addFrame', 'arrange.monogram', 'arrange.saveElement'].includes(a.id)).every((a) => a.group === 'arrange')).toBe(true);
  });

  it('an empty slot explains how to assign; an assigned one inserts, then the next lands beside it', async () => {
    const { c, store, design } = await setup();
    c.setView({ centerX: 0, centerY: 0, zoom: 4 });
    expect(await insertFromKey(c, '1')).toBe(false);
    expect(store.getState().toasts.at(-1)!.message).toContain('Alt+1');
    assignKey(c, '1', 'kasnak.flower');
    const acts = createActions(c);
    expect(acts.find((a) => a.id === 'elements.key1')!.dynamicLabel!(store.getState())).toBe('Insert element on key 1: Flower');
    expect(await insertFromKey(c, '1')).toBe(true);
    await c.settled();
    const w = getElement('kasnak.flower')!.size.width;
    const x = (o: KObject) => o.transform?.[4] ?? 0;
    const first = x(design().objects[0]);
    expect(first).toBeCloseTo(0, 5);
    expect(await insertFromKey(c, '1')).toBe(true);
    await c.settled();
    const second = x(design().objects.at(-1)!);
    expect(second - first).toBeCloseTo(w + 1.5, 5);
    // after selecting something else, the next one goes to the pointer / view centre again
    c.select([]);
    await insertFromKey(c, '1');
    await c.settled();
    expect(x(design().objects.at(-1)!)).toBeCloseTo(0, 5);
    // stored
    expect(await c.root.host.loadSetting(ELEMENTS_SETTINGS.keys)).toEqual({ 1: 'kasnak.flower' });
  });

  it('a monogram layout on a key opens the designer', async () => {
    const { c } = await setup();
    assignKey(c, '2', 'kasnak.monogram.circle');
    await insertFromKey(c, '2');
    expect(elementsStore(c).getState().panel).toEqual({ kind: 'monogram', layout: 'circle' });
  });
});

describe('frames (AR-17)', () => {
  it('targets the selection, else the whole design; content points from outlines', async () => {
    const a = rect(0, 0, 20, 10);
    const b = rect(40, 0, 60, 10);
    const { c, store } = await setup([a, b]);
    let s = store.getState();
    expect(frameTarget(s)).toMatchObject({ ids: [a.id, b.id], selection: false });
    expect(frameTarget(s)!.rect.min.x).toBeLessThanOrEqual(0);
    expect(frameTarget(s)!.rect.max.x).toBeGreaterThanOrEqual(60);
    c.select([b.id]);
    await c.settled();
    s = store.getState();
    const t = frameTarget(s)!;
    expect(t).toMatchObject({ ids: [b.id], selection: true });
    const pts = contentPoints(t, s.outlines);
    expect(pts.length).toBeGreaterThanOrEqual(4);
    expect(contentPoints(t, {})).toHaveLength(4);
  });

  it('frameCommands: built around the box with the margin, the chosen palette thread or a new one', async () => {
    const { store } = await setup([rect(0, 0, 30, 20)]);
    const s = store.getState();
    const target = frameTarget(s)!;
    const t = createI18n('en').t;
    const plan = frameCommands(s.design!, target, contentPoints(target, {}), { frameId: 'rounded-badge', margin: 3, border: 3, stitch: 'satin', thread: 2 }, t)!;
    const adds = plan.commands.filter((x) => x.type === 'add_object');
    expect(adds).toHaveLength(2);
    expect(adds.every((x) => x.type === 'add_object' && x.object.thread === 2)).toBe(true);
    expect(plan.commands.find((x) => x.type === 'set_groups')).toBeTruthy();
    const red = frameCommands(s.design!, target, [], { frameId: 'circle', margin: 3, border: 2, stitch: 'bean', thread: { color: '#ff0000', name: 'Red' } }, t)!;
    expect(red.commands[0].type).toBe('set_palette');
    const add = red.commands.find((x) => x.type === 'add_object');
    expect(add && add.type === 'add_object' && add.object.stitch.type === 'run' && add.object.stitch.repeats).toBe(3);
    expect(frameCommands(s.design!, target, [], { frameId: 'nope', margin: 3, border: 2, stitch: 'satin', thread: 0 }, t)).toBeNull();
  });

  it('openFrame refuses an empty design and remembers the last shape', async () => {
    const empty = await setup();
    openFrame(empty.c);
    expect(elementsStore(empty.c).getState().panel).toBeNull();
    const { c } = await setup([rect(0, 0, 10, 10)]);
    openFrame(c, 'shield');
    openFrame(c);
    expect(elementsStore(c).getState().panel).toEqual({ kind: 'frame', frameId: 'shield' });
    openPanel(c, null);
    expect(getFrame('shield')).toBeTruthy();
  });
});

describe('monogram designer (LT-20)', () => {
  it('measures letters once in the scratch document and builds editable text objects in one group', async () => {
    const { c, design, label } = await setup();
    const form = { ...defaultForm('classic', ['kasnak-sans', 'kasnak-serif']), letters: 'AKY' };
    expect(form.font).toEqual({ source: 'builtin', name: 'kasnak-serif' });
    const need = unmeasured(c, form);
    expect(need.map((n) => n.ch)).toEqual(['A', 'K', 'Y']);
    await measureLetters(c, need);
    expect(unmeasured(c, form)).toEqual([]);
    const box = measuredBox(c, form.font, 'A')!;
    expect(box.max.x).toBeGreaterThan(box.min.x);
    const built = buildForm(c, form, { x: 5, y: 5 });
    expect(built.letterIds).toHaveLength(3);
    const ok = await c.exec((d) => c.batch(monogramCommands(d, built, form.letters, c.t).commands, 'k:elements.cmd.monogram'));
    expect(ok).toBe(true);
    await c.settled();
    expect(label()).toBe('Add monogram');
    const texts = design().objects.filter((o) => o.shape.type === 'text');
    expect(texts).toHaveLength(3);
    expect(design().groups!.at(-1)!.name).toBe('Monogram AKY');
    expect(design().groups!.at(-1)!.members).toHaveLength(design().objects.length);
  });

  it('measures letters of an embedded font too (copied into the scratch document)', async () => {
    const { c, engine } = await setup();
    const kasfont = JSON.stringify({ format: 'kasfont', name: 'House', min_height_mm: 6, max_height_mm: 60, chars: ['A', 'B'] });
    const asset = await engine.putAsset!(new TextEncoder().encode(kasfont), 'House.kasfont');
    const font = { source: 'embedded' as const, asset };
    await measureLetters(c, [{ font, ch: 'A' }]);
    const box = measuredBox(c, font, 'A');
    expect(box).not.toBeNull();
    expect(box!.max.y - box!.min.y).toBeGreaterThan(5);
  });

  it('letters: upper case in the UI language, spaces dropped, at most the layout count; styles keep all but the letters', () => {
    expect(normaliseLetters('a b i', 'classic', 'tr')).toBe('ABİ');
    expect(normaliseLetters('abcd', 'classic', 'en')).toBe('ABC');
    expect(normaliseLetters('abcd', 'single', 'en')).toBe('A');
    const form = { ...defaultForm('circle', ['kasnak-block']), letters: 'XYZ' };
    const style = styleFromForm(form, ' Wedding ');
    expect(style.name).toBe('Wedding');
    expect('letters' in style).toBe(false);
    expect(sanitizeStyles([style])).toEqual([style]);
  });
});

describe('prefs and backup', () => {
  it('loads stored elements, keys and styles; backs them up and restores them merged', async () => {
    const el = { id: 'my.saved', name: 'Saved', tags: [], created: '2026-01-01T00:00:00.000Z', threads: [{ color: '#112233', name: 'Ink' }], objects: [rect(0, 0, 5, 5)], groups: [], size: { width: 5, height: 5 } };
    const style = styleFromForm({ ...defaultForm('single', ['kasnak-script']), letters: 'D' }, 'Mine', 'style1');
    const { c, engine } = await setup([], { settings: { [ELEMENTS_SETTINGS.mine]: [el], [ELEMENTS_SETTINGS.keys]: { 5: 'my.saved' }, [ELEMENTS_SETTINGS.styles]: [style] } });
    const st = elementsStore(c).getState();
    expect(st.loaded).toBe(true);
    expect(st.mine.map((e) => e.id)).toEqual(['my.saved']);
    expect(st.keys).toEqual({ 5: 'my.saved' });
    expect(st.styles.map((s) => s.id)).toEqual(['style1']);
    const backup = await collectBackup(c);
    expect(Object.keys(backup.items)).toEqual(expect.arrayContaining([ELEMENTS_SETTINGS.mine, ELEMENTS_SETTINGS.keys, ELEMENTS_SETTINGS.styles]));
    // restore into a fresh app: merged into settings and the running store
    const other = await setup();
    const changed = await applyRestore(other.c, parseBackup(new TextEncoder().encode(JSON.stringify(backup))));
    expect(changed).toEqual(expect.arrayContaining([ELEMENTS_SETTINGS.mine, ELEMENTS_SETTINGS.keys, ELEMENTS_SETTINGS.styles]));
    expect(elementsStore(other.c).getState().mine.map((e) => e.id)).toEqual(['my.saved']);
    expect(elementsStore(other.c).getState().keys).toEqual({ 5: 'my.saved' });
    void engine;
  });
});

