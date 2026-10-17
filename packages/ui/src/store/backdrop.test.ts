// Tracing backdrop (D-36): geometry helpers, controller flow, select-tool editing, region tool.

import { describe, expect, it } from 'vitest';
import type { Backdrop } from '@kasnak/engine-api';
import { createI18n } from '../i18n';
import { createMockEngine, type MockEngineOptions } from '../testing/mockEngine';
import { backdropContains, backdropCorners, fitBackdrop, moveBackdrop, resizeBackdrop, rotateBackdrop } from '../lib/backdrop';
import { imageMime, imageSize } from '../lib/image';
import { worldToScreen } from '../lib/view';
import { Controller, SETTINGS } from './controller';
import { createAppStore } from './store';
import { displayLabel } from '../app/labels';
import { createTool, type CanvasPointer, type ToolContext } from '../tools';
import { backdropHandles } from '../tools/handles';

/** A PNG header (signature + IHDR) of the given size — enough for size sniffing and the mock engine. */
function png(w: number, h: number): Uint8Array {
  const b = new Uint8Array(33);
  b.set([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13, 0x49, 0x48, 0x44, 0x52]);
  const dv = new DataView(b.buffer);
  dv.setUint32(16, w);
  dv.setUint32(20, h);
  return b;
}

async function setup(opts: MockEngineOptions = {}) {
  const engine = createMockEngine({ settings: { [SETTINGS.firstRun]: true }, ...opts });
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
  const toWorld = (p: { x: number; y: number }) => ({ x: (p.x - 400) / 4, y: (p.y - 300) / 4 });
  const atScreen = (p: { x: number; y: number }, extra: Partial<CanvasPointer> = {}) => ({ ...at(0, 0, extra), screen: p, world: toWorld(p) });
  return { engine, store, c, ctx, at, atScreen };
}

const tick = (ms = 10) => new Promise((r) => setTimeout(r, ms));
const base: Backdrop = { asset: 'a', center: { x: 0, y: 0 }, width: 40, height: 20, rotation_deg: 0, opacity: 0.5, visible: true, locked: false };

describe('backdrop geometry', () => {
  it('sniffs image type and size', () => {
    expect(imageMime(png(3, 2))).toBe('image/png');
    expect(imageSize(png(300, 200))).toEqual({ width: 300, height: 200 });
    expect(imageSize(new Uint8Array([1, 2, 3]))).toBeNull();
  });

  it('fits inside the hoop with real proportions', () => {
    expect(fitBackdrop({ width: 400, height: 200 }, { width: 100, height: 100 })).toEqual({ center: { x: 0, y: 0 }, width: 100, height: 50 });
    expect(fitBackdrop({ width: 100, height: 300 }, { width: 120, height: 150 })).toEqual({ center: { x: 0, y: 0 }, width: 50, height: 150 });
  });

  it('moves, resizes around the opposite corner (proportional unless free) and rotates', () => {
    expect(moveBackdrop(base, 5, -2).center).toEqual({ x: 5, y: -2 });
    // drag the bottom-right corner from (20,10) to (40,20): top-left stays at (-20,-10)
    const r = resizeBackdrop(base, 2, { x: 40, y: 20 }, false);
    expect(r).toMatchObject({ width: 60, height: 30, center: { x: 10, y: 5 } });
    expect(backdropCorners(r)[0]).toEqual({ x: -20, y: -10 });
    const f = resizeBackdrop(base, 2, { x: 40, y: 10 }, true);
    expect(f).toMatchObject({ width: 60, height: 20 });
    const rot = rotateBackdrop(base, 0, 0, { x: 0, y: 10 }, false);
    expect(rot.rotation_deg).toBe(90);
    expect(rotateBackdrop(base, 0, 0, { x: 10, y: 4 }, true).rotation_deg).toBe(15);
    // rotated by 90°: a point above the centre is inside the (now tall) image
    expect(backdropContains(rot, { x: 0, y: 18 })).toBe(true);
    expect(backdropContains(rot, { x: 18, y: 0 })).toBe(false);
  });
});

describe('tracing backdrop (D-36)', () => {
  it('adds an image under the design fitted in the hoop, as one undo step; edits are undoable', async () => {
    const { engine, store, c } = await setup();
    expect(c.backdropSupported).toBe(true);
    expect(await c.addBackdrop('logo.png', png(400, 200))).toBe(true);
    await c.settled();
    await tick();
    const b = store.getState().design!.backdrop!;
    expect(b).toMatchObject({ width: 100, height: 50, rotation_deg: 0, opacity: 0.5, visible: true, locked: true });
    expect(displayLabel(c.t, store.getState().doc.undoLabel)).toBe('Add tracing image');
    expect(store.getState().backdropImage).toMatchObject({ asset: b.asset, width: 400, height: 200 });
    expect(engine.mock.calls).toContain('putAsset');

    await c.patchBackdrop({ opacity: 0.8 }, 'Opacity');
    expect(store.getState().design!.backdrop!.opacity).toBe(0.8);
    await c.undo();
    expect(store.getState().design!.backdrop!.opacity).toBe(0.5);
    await c.removeBackdrop();
    expect(store.getState().design!.backdrop ?? null).toBeNull();
    await tick();
    expect(store.getState().backdropImage).toBeNull();
    await c.undo();
    expect(store.getState().design!.backdrop).toBeTruthy();
    c.dispose();
  });

  it('the image travels inside the .kas file', async () => {
    const { engine, c } = await setup();
    await c.addBackdrop('logo.png', png(100, 100));
    expect(await c.saveAs()).toBe(true);
    const kas = engine.mock.saved.at(-1)!.data;
    const r = await setup();
    await r.c.openPicked('copy.kas', kas, null);
    await r.c.settled();
    await tick();
    const b = r.store.getState().design!.backdrop!;
    expect(b).toBeTruthy();
    expect(r.store.getState().backdropImage?.asset).toBe(b.asset);
    c.dispose();
    r.c.dispose();
  });

  it('locked: the select tool ignores it; unlocked: drag moves it and corners resize it, one undo step each', async () => {
    const { engine, store, c, ctx, at, atScreen } = await setup();
    await c.addBackdrop('logo.png', png(400, 200)); // 100 × 50 around (0,0)
    const tool = createTool('select', ctx);
    // locked: an empty drag is a marquee
    tool.down!(at(10, 5));
    await tick(5);
    tool.move!(at(20, 10));
    expect(store.getState().toolPreview?.kind).toBe('marquee');
    tool.up!(at(20, 10));
    await tick();
    expect(backdropHandles(store.getState(), ctx.toScreen)).toBeNull();

    await c.patchBackdrop({ locked: false }, 'Unlock');
    const applies = () => engine.mock.calls.filter((x) => x === 'apply').length;
    let n = applies();
    tool.down!(at(10, 5));
    await tick(5);
    tool.move!(at(15, 5));
    tool.move!(at(20, 8));
    expect(store.getState().backdropDrag?.center).toEqual({ x: 10, y: 3 });
    tool.up!(at(20, 8));
    await tick();
    await c.settled();
    expect(applies()).toBe(n + 1);
    expect(store.getState().design!.backdrop!.center).toEqual({ x: 10, y: 3 });
    expect(store.getState().backdropDrag).toBeNull();
    expect(displayLabel(c.t, store.getState().doc.undoLabel)).toBe('Move tracing image');

    // corner handle: bottom-right from (60,28) to (110,53) keeps proportions
    const h = backdropHandles(store.getState(), ctx.toScreen)!;
    n = applies();
    tool.down!(atScreen(h.corners[2]));
    tool.move!(at(110, 53));
    tool.up!(at(110, 53));
    await tick();
    await c.settled();
    expect(applies()).toBe(n + 1);
    expect(store.getState().design!.backdrop!).toMatchObject({ width: 150, height: 75 });
    // rotate knob
    const k = backdropHandles(store.getState(), ctx.toScreen)!;
    tool.down!(atScreen(k.knob));
    const b = store.getState().design!.backdrop!;
    tool.move!(at(b.center.x + 40, b.center.y, { shift: true }));
    tool.up!(at(b.center.x + 40, b.center.y, { shift: true }));
    await tick();
    await c.settled();
    expect(store.getState().design!.backdrop!.rotation_deg).toBe(90);
    c.dispose();
  });

  it('objects above an unlocked backdrop are still selected and moved', async () => {
    const { store, c, ctx, at } = await setup();
    await c.addBackdrop('logo.png', png(400, 200));
    await c.patchBackdrop({ locked: false }, 'Unlock');
    const { makePathObject } = await import('../lib/objects');
    const { rectanglePath } = await import('../lib/shapes');
    const sq = makePathObject(rectanglePath({ x: 0, y: 0 }, { x: 10, y: 10 }), 0, 'Square');
    await c.addObjects([sq], 'Add');
    c.select([]);
    await c.settled();
    const tool = createTool('select', ctx);
    tool.down!(at(5, 5));
    await tick(5);
    tool.move!(at(8, 5));
    tool.move!(at(10, 5));
    tool.up!(at(10, 5));
    await tick();
    await c.settled();
    expect(store.getState().design!.objects[0].transform).toEqual([1, 0, 0, 1, 5, 0]);
    expect(store.getState().design!.backdrop!.center).toEqual({ x: 0, y: 0 });
    c.dispose();
  });

  it('Digitize region: click a colour area → objects selected, one undo step; outside → hint', async () => {
    const { store, c, ctx, at } = await setup();
    expect(c.regionSupported).toBe(true);
    await c.addBackdrop('logo.png', png(400, 200));
    store.setState({ regionTolerance: 20 });
    const tool = createTool('region', ctx);
    tool.down!(at(200, 0)); // outside the image
    expect(store.getState().toasts.at(-1)?.message).toMatch(/inside the tracing image/);
    tool.down!(at(10, 5));
    await tick(30);
    await c.settled();
    const s = store.getState();
    expect(s.design!.objects).toHaveLength(1);
    expect(s.selection).toEqual([s.design!.objects[0].id]);
    expect(displayLabel(c.t, s.doc.undoLabel)).toBe('Digitize region');
    c.dispose();
  });

  it('web edition: tracing images yes, region digitizing no', async () => {
    const { c } = await setup({ platform: 'web' });
    expect(c.backdropSupported).toBe(true);
    expect(c.regionSupported).toBe(false);
    c.dispose();
  });

  it('each tab shows its own tracing image', async () => {
    const { store, c } = await setup();
    await c.addBackdrop('a.png', png(10, 10));
    await tick();
    const first = store.getState().activeTab;
    const asset = store.getState().backdropImage?.asset;
    await c.newTab();
    await tick();
    expect(store.getState().backdropImage).toBeNull();
    await c.activateTab(first);
    await tick();
    expect(store.getState().backdropImage?.asset).toBe(asset);
    c.dispose();
  });
});
