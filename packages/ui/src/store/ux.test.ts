// UX review 1 (docs/ux/review-1.md): controller-level checks.

import { describe, expect, it } from 'vitest';
import { defaultTextSpec, defaultStitch, newObject, type Design, type MachineProfile } from '@kasnak/engine-api';
import { createI18n } from '../i18n';
import { en } from '../i18n/en';
import { createMockEngine, type MockEngineOptions } from '../testing/mockEngine';
import { rectanglePath } from '../lib/shapes';
import { makePathObject } from '../lib/objects';
import { encodeBuffer, decodeBuffer, outOfFieldPath } from '../lib/stitchBuffer';
import { formatCombo, tabCombos } from '../app/actions';
import { Controller, SETTINGS } from './controller';
import { createAppStore, documentName, pickHoop, suggestedStem } from './store';
import { createTool, type ToolContext } from '../tools';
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
const text = (s: string, x = 0, y = 0) => {
  const o = newObject({ type: 'text', ...defaultTextSpec(), text: s }, defaultStitch('satin'), 0, 'Text');
  o.transform = [1, 0, 0, 1, x, y];
  return o;
};
const tick = (ms = 10) => new Promise((r) => setTimeout(r, ms));

describe('F1: the document always has a concrete hoop', () => {
  const m = { hoops: [{ id: 'a', name: 'a', width: 100, height: 100 }, { id: 'b', name: 'b', width: 200, height: 140 }, { id: 'c', name: 'c', width: 130, height: 180 }] } as MachineProfile;
  it('pickHoop: smallest that fits, else largest, else the default', () => {
    expect(pickHoop(m, null)).toBe('a');
    expect(pickHoop(m, { width: 90, height: 90 })).toBe('a');
    expect(pickHoop(m, { width: 101, height: 40 })).toBe('c'); // smallest area that fits
    expect(pickHoop(m, { width: 150, height: 40 })).toBe('b');
    expect(pickHoop(m, { width: 120, height: 170 })).toBe('c');
    expect(pickHoop(m, { width: 400, height: 400 })).toBe('b'); // none fits: the largest by area
  });

  it('new documents and machine changes store a hoop id', async () => {
    const { engine, c } = await setup();
    expect(engine.mock.getDesign().settings.hoop).toBe('100x100');
    await c.addObjects([{ ...square(0, 110) }], 'Add');
    await c.settled();
    await c.setMachine('generic-pes');
    expect(engine.mock.getDesign().settings).toMatchObject({ machine: 'generic-pes', hoop: '130x180' });
    c.dispose();
  });

  it('marks stitches outside the sewing field', () => {
    const d = decodeBuffer(
      encodeBuffer([
        { x: 0, y: 0, kind: 0, block: 0 },
        { x: 10, y: 0, kind: 0, block: 0 },
        { x: 60, y: 0, kind: 0, block: 0 },
        { x: 70, y: 0, kind: 1, block: 0 },
      ]),
    );
    expect(outOfFieldPath(d, 50, 50)).toBe('M10.00 0.00L60.00 0.00');
    expect(outOfFieldPath(d, 100, 100)).toBe('');
  });
});

describe('F3: text is hit anywhere inside its box', () => {
  it('between letters selects the text, unless something above it was hit', async () => {
    const { store, c } = await setup();
    const bg = square(-40, 120);
    const t = text('HELLO', 0, 60); // on top of the background square
    await c.addObjects([bg, t], 'Add');
    await c.settled();
    const b = store.getState().bounds[t.id];
    const mid = { x: (b.min.x + b.max.x) / 2, y: (b.min.y + b.max.y) / 2 };
    expect(await c.hitTest(mid, 0.5)).toBe(t.id);
    expect(await c.hitTest({ x: b.max.x + 10, y: mid.y }, 0.5)).toBe(bg.id);
    c.dispose();
  });
});

describe('F4: fit shows the hoop and the design, and follows the window until the user zooms', () => {
  it('refits on viewport changes until a manual zoom', async () => {
    const { store, c } = await setup();
    store.setState({ ready: true, viewport: { width: 1000, height: 800 } });
    c.zoomToFit();
    const z1 = store.getState().view.zoom;
    store.setState({ viewport: { width: 500, height: 400 } });
    const ratio = store.getState().view.zoom / z1;
    expect(ratio).toBeGreaterThan(0.45);
    expect(ratio).toBeLessThan(0.55);
    c.zoomBy(1.25);
    const z2 = store.getState().view.zoom;
    store.setState({ viewport: { width: 1000, height: 800 } });
    expect(store.getState().view.zoom).toBe(z2); // the user zoomed: no refit
    c.dispose();
  });

  it('a large design and the hoop both fit', async () => {
    const { store, c } = await setup();
    store.setState({ viewport: { width: 1000, height: 1000 } });
    await c.addObjects([square(0, 20)], 'Add'); // inside the 100 mm hoop
    await c.settled();
    c.zoomToFit();
    // the 100 mm hoop (+8 %) fills the view, not the 20 mm square
    expect(store.getState().view.zoom).toBeLessThan(10);
    c.dispose();
  });
});

describe('F6: keyboard creation', () => {
  it('Enter-style placement puts the tool’s default object at the view centre; Add text focuses the field', async () => {
    const { store, c } = await setup();
    store.setState({ viewport: { width: 800, height: 600 } });
    c.setView({ centerX: 12, centerY: -8, zoom: 4 });
    const ctx: ToolContext = {
      controller: c,
      store,
      t: c.t,
      state: () => store.getState(),
      px: (n) => n / store.getState().view.zoom,
      toScreen: (p) => worldToScreen(store.getState().view, store.getState().viewport, p),
    };
    c.setTool('ellipse');
    c.activeTool = createTool('ellipse', ctx);
    expect(c.placeAtCenter()).toBe(true);
    await c.settled();
    const b = Object.values(store.getState().bounds)[0];
    expect((b.min.x + b.max.x) / 2).toBeCloseTo(12, 0);
    expect((b.min.y + b.max.y) / 2).toBeCloseTo(-8, 0);
    expect(await c.addTextAtCenter()).toBe(true);
    expect(store.getState().focusField).toBe('text');
    expect(store.getState().design!.objects.at(-1)?.shape.type).toBe('text');
    c.dispose();
  });
});

describe('F8: distinguishable document names', () => {
  it('numbers new untitled tabs, names templates and lettering exports, renames tabs', async () => {
    const { store, c } = await setup();
    await c.newTab();
    expect(store.getState().tabs.map((t) => t.title)).toEqual(['Untitled design', 'Untitled design 2']);
    await c.newTab();
    expect(store.getState().tabs.at(-1)?.title).toBe('Untitled design 3');
    // lettering-only untitled design → its text
    await c.addObjects([text('Ayşe Yılmaz')], 'Add');
    expect(suggestedStem(store.getState(), 'Untitled design')).toBe('Ayşe Yılmaz');
    await c.renameTab(store.getState().activeTab, 'Name patch');
    expect(documentName(store.getState(), 'Untitled design')).toBe('Name patch');
    expect(store.getState().tabs.at(-1)?.title).toBe('Name patch');
    c.dispose();
  });

  it('a template names the document', async () => {
    const { store, c } = await setup();
    await c.finishWelcome(null, [square()], null, 'Heart with border');
    expect(store.getState().design?.meta.name).toBe('Heart with border');
    expect(store.getState().doc.canUndo).toBe(true);
    c.dispose();
  });
});

describe('F9: tab shortcuts on the web avoid browser-reserved keys', () => {
  it('Alt on the web, Ctrl on the desktop', () => {
    expect(tabCombos(true)).toMatchObject({ newTab: 'alt+t', close: 'alt+w', next: 'alt+arrowright', goto: 'alt' });
    expect(tabCombos(false)).toMatchObject({ newTab: 'mod+t', close: 'mod+w', next: 'mod+tab', goto: 'mod' });
    expect(formatCombo('alt+arrowright')).toMatch(/→$/);
  });
});

describe('F21: one English spelling', () => {
  it('English strings use “colour” and “centre” (en-GB)', () => {
    const bad: string[] = [];
    const walk = (o: unknown, path: string) => {
      if (typeof o === 'string') {
        const visible = o.replace(/\{\{[^}]*\}\}/g, '');
        if (/\bcolor|\bcenter/i.test(visible)) bad.push(`${path}: ${o}`);
      } else if (o && typeof o === 'object') for (const [k, v] of Object.entries(o)) walk(v, path ? `${path}.${k}` : k);
    };
    walk(en, '');
    expect(bad).toEqual([]);
  });
});

describe('F39: limit refusals', () => {
  it('lead with the limit and offer the desktop app on the web', async () => {
    const { engine, store, c } = await setup({ platform: 'web', features: { maxObjects: 1 } });
    await c.addObjects([square()], 'Add');
    await c.addObjects([square(30)], 'Add');
    const toast = store.getState().toasts.at(-1)!;
    expect(toast.message.startsWith('That change')).toBe(false);
    expect(toast.action?.label).toMatch(/desktop app/);
    toast.action!.run();
    expect(engine.mock.urls).toContain('https://kasnak.org');
    c.dispose();
  });
});

describe('contract: setSelection and listDocuments', () => {
  it('tells the engine the selection (MCP "this object")', async () => {
    const { engine, c } = await setup();
    const a = square();
    await c.addObjects([a], 'Add');
    await tick();
    expect(engine.mock.selection()).toEqual([a.id]);
    c.select([]);
    await tick();
    expect(engine.mock.selection()).toEqual([]);
    c.dispose();
  });

  it('re-attaches every document the host still holds after a reload', async () => {
    const d2: Design = createMockEngine().mock.getDesign();
    d2.meta.name = 'Second';
    d2.objects = [square(), square(30)];
    const { store, c } = await setup({ moreDocuments: [d2] });
    expect(store.getState().tabs.map((t) => t.title)).toEqual(['Untitled design', 'Second']);
    await c.activateTab(store.getState().tabs[1].id);
    await c.settled();
    expect(store.getState().design?.objects).toHaveLength(2);
    expect(store.getState().pattern).not.toBeNull();
    c.dispose();
  });
});
