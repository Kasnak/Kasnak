// ui-fn (arrange/digitize) in the whole app on the mock engine:
//   - outline / offset, divide, simplify, fill holes, step and repeat and image → embroidery open in
//     the function panel (never a dialog) from their entry points (shortcuts, palette, tool button,
//     a dropped image); the canvas beside the drawer keeps taking clicks and selecting;
//   - Apply / Make embroidery = one undo step, Ctrl+Z takes it back; Cancel and Esc drop the preview;
//   - the selection bar in the simulator: Split here and Pins only where they apply;
//   - undo of the two-colour blend selects the original object again;
//   - toasts sit above the sewing-order strip (and above the canvas options bar).

import { afterEach, describe, expect, it } from 'vitest';
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { defaultStitch, defaultTextSpec, newObject, type Design, type KObject, type StitchKind } from '@kasnak/engine-api';
import { KasnakApp } from '../KasnakApp';
import { createMockEngine, type MockEngineOptions } from '../testing/mockEngine';
import { SETTINGS } from '../store/controller';
import { makePathObject } from '../lib/objects';
import { rectanglePath } from '../lib/shapes';
import { polylinePath } from '../lib/bezier';
import { needleItems } from './SelectionBar';

afterEach(cleanup);

// jsdom has no PointerEvent: without it buttons, coordinates and modifier keys never reach the handlers.
if (typeof window.PointerEvent === 'undefined') {
  class PointerEventStub extends MouseEvent {
    readonly pointerId: number;
    constructor(type: string, init: PointerEventInit = {}) {
      super(type, init);
      this.pointerId = init.pointerId ?? 1;
    }
  }
  (window as unknown as { PointerEvent: typeof PointerEventStub }).PointerEvent = PointerEventStub;
}
// jsdom has no blob URLs: image → embroidery needs them for the picture and the preview.
if (typeof URL.createObjectURL !== 'function') {
  let n = 0;
  URL.createObjectURL = () => 'blob:mock/' + ++n;
  URL.revokeObjectURL = () => undefined;
}

function png(w: number, h: number): Uint8Array {
  const b = new Uint8Array(33);
  b.set([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13, 0x49, 0x48, 0x44, 0x52]);
  const dv = new DataView(b.buffer);
  dv.setUint32(16, w);
  dv.setUint32(20, h);
  return b;
}

const sq = (x0: number, y0: number, x1: number, y1: number, name: string, stitch: StitchKind = defaultStitch('fill'), thread = 0): KObject => makePathObject(rectanglePath({ x: x0, y: y0 }, { x: x1, y: y1 }), thread, name, stitch);
const donut = () => makePathObject({ subpaths: [...rectanglePath({ x: 0, y: 0 }, { x: 10, y: 10 }).subpaths, ...rectanglePath({ x: 3, y: 3 }, { x: 7, y: 7 }).subpaths] }, 0, 'Donut');
const wobbly = () =>
  makePathObject(
    polylinePath(
      Array.from({ length: 60 }, (_, i) => ({ x: i * 0.5, y: Math.sin(i / 3) * 0.02 })),
      false,
    ),
    0,
    'Wobbly',
    defaultStitch('run'),
  );

async function renderApp(objects: KObject[], opts: MockEngineOptions = {}) {
  const base = createMockEngine().mock.getDesign();
  const design: Design = { ...base, settings: { ...base.settings, hoop: '240x150' }, objects };
  const engine = createMockEngine({ ...opts, design, settings: { [SETTINGS.firstRun]: true, ...(opts.settings ?? {}) } });
  const utils = render(<KasnakApp engine={engine} />);
  await waitFor(() => expect(document.querySelector('.k-properties .k-panel-scroll')).not.toBeNull());
  if (objects.length) await waitFor(() => expect(engine.mock.calls.filter((x) => x === 'objectBounds').length).toBeGreaterThan(0));
  return { engine, ...utils, d: () => engine.mock.getDesign() };
}

const film = () => within(screen.getByRole('listbox', { name: 'Sewing order' }));
function pick(n: number) {
  const card = film().getAllByRole('option')[n];
  fireEvent.pointerDown(card, { button: 0 });
  fireEvent.pointerUp(card, { button: 0 });
}
const selected = () => film().getAllByRole('option').map((o) => o.getAttribute('aria-selected') === 'true');
const undoTitle = () => screen.getAllByRole('button', { name: /^Undo/ })[0].getAttribute('aria-label') ?? '';
const fnPanel = (name: string) => screen.findByRole('complementary', { name });
const key = (k: string, init: KeyboardEventInit = {}) => act(async () => void fireEvent.keyDown(window, { key: k, ...init }));
const shapes = (d: Design) => d.objects.map((o) => JSON.stringify(o.shape));

async function fromPalette(query: string, item: string) {
  fireEvent.keyDown(window, { key: 'k', ctrlKey: true });
  const input = await screen.findByLabelText('Type a command…');
  fireEvent.change(input, { target: { value: query } });
  fireEvent.click(await screen.findByText(item));
}

/** Give the canvas a size (jsdom has no layout). */
function sizeCanvas() {
  const cw = Object.getOwnPropertyDescriptor(HTMLElement.prototype, 'clientWidth');
  const ch = Object.getOwnPropertyDescriptor(HTMLElement.prototype, 'clientHeight');
  Object.defineProperty(HTMLElement.prototype, 'clientWidth', {
    configurable: true,
    get(this: HTMLElement) {
      return this.classList.contains('k-canvas') ? 1000 : 0;
    },
  });
  Object.defineProperty(HTMLElement.prototype, 'clientHeight', {
    configurable: true,
    get(this: HTMLElement) {
      return this.classList.contains('k-canvas') ? 700 : 0;
    },
  });
  return () => {
    if (cw) Object.defineProperty(HTMLElement.prototype, 'clientWidth', cw);
    if (ch) Object.defineProperty(HTMLElement.prototype, 'clientHeight', ch);
  };
}

/** The screen centre of the selected object (from the selection handles). */
async function selectionCentre() {
  const box = await waitFor(() => {
    const r = document.querySelector('.k-selection-box .k-bbox');
    expect(r).not.toBeNull();
    return r!;
  });
  return { x: Number(box.getAttribute('x')) + Number(box.getAttribute('width')) / 2, y: Number(box.getAttribute('y')) + Number(box.getAttribute('height')) / 2 };
}

function clickCanvas(at: { x: number; y: number }) {
  const canvas = screen.getByRole('application', { name: 'Design canvas' });
  fireEvent.pointerDown(canvas, { button: 0, clientX: at.x, clientY: at.y, pointerId: 1 });
  fireEvent.pointerUp(canvas, { button: 0, clientX: at.x, clientY: at.y, pointerId: 1 });
}

/** A function panel: inside the properties panel's column, over the canvas, not a dialog. */
function expectFunctionPanel(panel: HTMLElement) {
  expect(panel.classList.contains('k-fn-panel')).toBe(true);
  expect(panel.parentElement?.classList.contains('k-right')).toBe(true);
  expect(screen.getByRole('application', { name: 'Design canvas' }).contains(panel)).toBe(false);
  expect(screen.queryByRole('dialog')).toBeNull();
}

describe('shaping commands in the function panel (ui-fn arrange/digitize)', () => {
  const cases: { title: string; objects: () => KObject[]; select: 'all' | number; open: () => Promise<void>; undo: RegExp; grows: number }[] = [
    { title: 'Outline / offset', objects: () => [sq(0, 0, 10, 10, 'One'), sq(10, 0, 20, 10, 'Two')], select: 'all', open: () => key('o', { code: 'KeyO', ctrlKey: true, altKey: true }), undo: /Outline/, grows: 1 },
    { title: 'Divide overlaps', objects: () => [sq(0, 0, 10, 10, 'One'), sq(5, 0, 15, 10, 'Two')], select: 'all', open: () => key('d', { code: 'KeyD', ctrlKey: true, altKey: true }), undo: /Divide/, grows: 0 },
    { title: 'Simplify', objects: () => [wobbly(), sq(20, 0, 30, 10, 'Two')], select: 0, open: () => fromPalette('simplify', 'Simplify…'), undo: /Simplify/, grows: 0 },
    { title: 'Fill holes', objects: () => [donut(), sq(20, 0, 30, 10, 'Two')], select: 0, open: () => fromPalette('fill holes', 'Fill holes as new objects…'), undo: /Fill holes/, grows: 1 },
    { title: 'Step and repeat', objects: () => [sq(0, 0, 10, 10, 'One'), sq(20, 0, 30, 10, 'Two')], select: 0, open: () => key('r', { code: 'KeyR', ctrlKey: true, altKey: true }), undo: /Step and repeat/, grows: 3 },
  ];

  for (const k of cases) {
    it(`${k.title}: opens in the function panel with a live preview; Apply = one undo step, Ctrl+Z takes it back`, async () => {
      const { engine, d } = await renderApp(k.objects());
      if (k.select === 'all') {
        await key('a', { ctrlKey: true });
        await screen.findByText('2 objects selected');
      } else {
        pick(k.select);
        await waitFor(() => expect(selected()[k.select as number]).toBe(true));
      }
      const before = shapes(d());
      const previews = engine.mock.calls.filter((x) => x === 'previewPattern').length;
      await k.open();
      const panel = await fnPanel(k.title);
      expectFunctionPanel(panel);
      // live preview on the canvas, nothing committed yet
      await waitFor(() => expect(engine.mock.calls.filter((x) => x === 'previewPattern').length).toBeGreaterThan(previews));
      expect(shapes(d())).toEqual(before);
      await waitFor(() => expect((within(panel).getByRole('button', { name: 'Apply' }) as HTMLButtonElement).disabled).toBe(false));
      fireEvent.click(within(panel).getByRole('button', { name: 'Apply' }));
      await waitFor(() => expect(undoTitle()).toMatch(k.undo));
      expect(d().objects.length).toBe(before.length + k.grows);
      expect(shapes(d())).not.toEqual(before);
      expect(screen.queryByRole('complementary', { name: k.title })).toBeNull();
      await key('z', { ctrlKey: true });
      await waitFor(() => expect(shapes(d())).toEqual(before));
    });
  }

  it('the canvas keeps taking clicks while one is open; Cancel drops the preview, nothing changes', async () => {
    const restore = sizeCanvas();
    try {
      const { d } = await renderApp([sq(-40, -10, -20, 10, 'Left'), sq(20, -10, 40, 10, 'Right')]);
      pick(1);
      const right = await selectionCentre();
      pick(0);
      await waitFor(() => expect(selected()).toEqual([true, false]));
      const before = shapes(d());
      await key('r', { code: 'KeyR', ctrlKey: true, altKey: true });
      const panel = await fnPanel('Step and repeat');
      // a click on the canvas selects the other object; the function stays open
      clickCanvas(right);
      await waitFor(() => expect(selected()).toEqual([false, true]));
      expect(screen.getByRole('complementary', { name: 'Step and repeat' })).toBe(panel);
      // pointer events inside the drawer never reach the canvas
      fireEvent.pointerDown(panel, { button: 0, clientX: 900, clientY: 300, pointerId: 1 });
      fireEvent.pointerUp(panel, { button: 0, clientX: 900, clientY: 300, pointerId: 1 });
      expect(selected()).toEqual([false, true]);
      fireEvent.click(within(panel).getByRole('button', { name: 'Cancel' }));
      await waitFor(() => expect(screen.queryByRole('complementary', { name: 'Step and repeat' })).toBeNull());
      expect(shapes(d())).toEqual(before);
      expect(document.querySelector('.k-arr-layer [role="dialog"]')).toBeNull();
    } finally {
      restore();
    }
  });

  it('collapsing keeps the values; another function replaces it and drops its preview', async () => {
    const { d } = await renderApp([sq(0, 0, 10, 10, 'One'), sq(20, 0, 30, 10, 'Two')]);
    pick(0);
    await waitFor(() => expect(selected()[0]).toBe(true));
    await key('r', { code: 'KeyR', ctrlKey: true, altKey: true });
    const panel = await fnPanel('Step and repeat');
    const copies = within(panel).getByRole('spinbutton', { name: 'Copies' }) as HTMLInputElement;
    fireEvent.focus(copies);
    fireEvent.change(copies, { target: { value: '5' } });
    fireEvent.keyDown(copies, { key: 'Enter' });
    fireEvent.click(within(panel).getByRole('button', { name: 'Hide the function panel' }));
    fireEvent.click(screen.getByRole('button', { name: 'Show “Step and repeat”' }));
    const again = await fnPanel('Step and repeat');
    expect((within(again).getByRole('spinbutton', { name: 'Copies' }) as HTMLInputElement).value).toBe('5');
    // outline replaces it (one function at a time)
    await key('o', { code: 'KeyO', ctrlKey: true, altKey: true });
    await fnPanel('Outline / offset');
    expect(screen.queryByRole('complementary', { name: 'Step and repeat' })).toBeNull();
    await key('Escape');
    await waitFor(() => expect(screen.queryByRole('complementary', { name: 'Outline / offset' })).toBeNull());
    expect(d().objects).toHaveLength(2);
  });
});

describe('image → embroidery in the function panel (ui-fn arrange/digitize)', () => {
  it('opens from the tool button beside the canvas; the canvas keeps selecting; Make = one undo step', async () => {
    const restore = sizeCanvas();
    try {
      const { engine, d } = await renderApp([sq(-40, -10, -20, 10, 'Left'), sq(20, -10, 40, 10, 'Right')]);
      pick(1);
      const right = await selectionCentre();
      pick(0);
      await waitFor(() => expect(selected()).toEqual([true, false]));
      const tools = screen.getByRole('toolbar', { name: 'Tools' });
      fireEvent.click(within(tools).getByRole('button', { name: 'Image to embroidery…' }));
      const panel = await fnPanel('Image to embroidery');
      expectFunctionPanel(panel);
      // no picture yet: the drop zone and the options; Make waits for a picture
      expect((within(panel).getByRole('button', { name: /Make embroidery/ }) as HTMLButtonElement).disabled).toBe(true);
      // the canvas beside it still selects
      clickCanvas(right);
      await waitFor(() => expect(selected()).toEqual([false, true]));
      expect(screen.getByRole('complementary', { name: 'Image to embroidery' })).toBe(panel);
      engine.mock.nextOpenFile = { name: 'logo.png', bytes: png(200, 100) };
      fireEvent.click(within(panel).getByRole('button', { name: /Choose an image/ }));
      await within(panel).findByText('logo.png');
      // the compact colour preview inside the drawer
      await waitFor(() => expect(within(panel).getByRole('img', { name: 'Preview' })).toBeTruthy());
      await act(async () => {
        fireEvent.click(within(panel).getByRole('button', { name: /Make embroidery/ }));
        await new Promise((r) => setTimeout(r, 50));
      });
      await waitFor(() => expect(d().objects.length).toBeGreaterThan(2));
      await waitFor(() => expect(screen.queryByRole('complementary', { name: 'Image to embroidery' })).toBeNull());
      // the new objects are selected; one undo step takes them away
      await waitFor(() => expect(selected().slice(2).every(Boolean)).toBe(true));
      await key('z', { ctrlKey: true });
      await waitFor(() => expect(d().objects).toHaveLength(2));
    } finally {
      restore();
    }
  });

  it('a dropped image opens it with that picture (also when it is already open); the palette opens it too', async () => {
    const { engine } = await renderApp([]);
    await fromPalette('image to embroidery', 'Image to embroidery…');
    const panel = await fnPanel('Image to embroidery');
    engine.mock.nextOpenFile = { name: 'first.png', bytes: png(60, 60) };
    fireEvent.click(within(panel).getByRole('button', { name: /Choose an image/ }));
    await within(panel).findByText('first.png');
    // drop another picture: Use this image → Image to embroidery replaces the picture on show
    const canvas = screen.getByRole('application', { name: 'Design canvas' });
    const file = new File([png(50, 50) as BlobPart], 'sketch.png', { type: 'image/png' });
    if (typeof file.arrayBuffer !== 'function') Object.defineProperty(file, 'arrayBuffer', { value: async () => png(50, 50).buffer });
    await act(async () => {
      fireEvent.drop(canvas, { dataTransfer: { files: [file], types: ['Files'] } });
      await new Promise((r) => setTimeout(r, 20));
    });
    const ask = await screen.findByRole('dialog', { name: 'Use this image' });
    fireEvent.click(within(ask).getByRole('button', { name: 'Image to embroidery' }));
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    const again = await fnPanel('Image to embroidery');
    await within(again).findByText('sketch.png');
    expect(within(again).queryByText('first.png')).toBeNull();
    // Cancel closes it; the next time starts without a picture
    fireEvent.click(within(again).getByRole('button', { name: 'Cancel' }));
    await waitFor(() => expect(screen.queryByRole('complementary', { name: 'Image to embroidery' })).toBeNull());
    await fromPalette('image to embroidery', 'Image to embroidery…');
    const fresh = await fnPanel('Image to embroidery');
    expect(within(fresh).getByRole('button', { name: /Choose an image/ })).toBeTruthy();
    expect(within(fresh).queryByText('sketch.png')).toBeNull();
  });
});

describe('selection bar in the simulator: Split here and Pins (ui-fn arrange/digitize)', () => {
  const needleBar = () => screen.queryByRole('toolbar', { name: /^At the needle in/ });

  it('shows them for the object at the needle while paused, only where they apply', async () => {
    const words = newObject({ type: 'text', ...defaultTextSpec(), text: 'AB' }, defaultStitch('satin'), 0, 'Words');
    const locked = { ...sq(-30, 20, -10, 40, 'Locked', defaultStitch('fill'), 1), locked: true };
    const { d } = await renderApp([sq(10, -10, 30, 10, 'Petal'), words, locked]);
    pick(0);
    expect(needleBar()).toBeNull();
    await waitFor(() => expect(screen.queryByRole('toolbar', { name: 'Selection actions' })).not.toBeNull());
    fireEvent.keyDown(window, { key: 'r', ctrlKey: true, shiftKey: true });
    await screen.findByRole('region', { name: 'Sew-out simulator' });
    // the selection's own bar is gone in the simulator
    expect(screen.queryByRole('toolbar', { name: 'Selection actions' })).toBeNull();
    fireEvent.keyDown(window, { key: 'ArrowRight', shiftKey: true });
    fireEvent.keyDown(window, { key: 'ArrowRight', shiftKey: true });
    const bar = await waitFor(() => {
      const b = screen.getByRole('toolbar', { name: 'At the needle in “Petal”' });
      return b;
    });
    expect(within(bar).getAllByRole('button').map((b) => b.textContent?.trim())).toEqual(['Split here', 'Pins']);
    // Pins: trim here (one undo step), the needle stays
    fireEvent.keyDown(within(bar).getByRole('button', { name: /Pins/ }), { key: 'Enter' });
    fireEvent.click(await screen.findByRole('menuitem', { name: /Trim here/ }));
    await waitFor(() => expect(d().objects[0].pins?.[0].kind).toBe('trim'));
    await waitFor(() => expect(undoTitle()).toMatch(/trim/i));
    // playing: no bar
    fireEvent.keyDown(window, { key: ' ' });
    await waitFor(() => expect(needleBar()).toBeNull());
    fireEvent.keyDown(window, { key: ' ' });
    // the text (a card click jumps the simulator there): pins yes, split no (convert it first)
    pick(1);
    const textBar = await waitFor(() => screen.getByRole('toolbar', { name: 'At the needle in “Words”' }));
    expect(within(textBar).getAllByRole('button').map((b) => b.textContent?.trim())).toEqual(['Pins']);
    // a locked object: nothing applies
    pick(2);
    await waitFor(() => expect(needleBar()).toBeNull());
    // back into the first object: Split here cuts it at the needle (one step, undoable)
    pick(0);
    fireEvent.keyDown(window, { key: 'ArrowRight', shiftKey: true });
    fireEvent.keyDown(window, { key: 'ArrowRight', shiftKey: true });
    const again = await waitFor(() => screen.getByRole('toolbar', { name: 'At the needle in “Petal”' }));
    const n = d().objects.length;
    fireEvent.click(within(again).getByRole('button', { name: /Split here/ }));
    await waitFor(() => expect(d().objects.length).toBe(n + 1));
    await key('z', { ctrlKey: true });
    await waitFor(() => expect(d().objects.length).toBe(n));
    // closing the simulator brings the selection's bar back
    fireEvent.keyDown(window, { key: 'Escape' });
    await waitFor(() => expect(screen.queryByRole('region', { name: 'Sew-out simulator' })).toBeNull());
    expect(needleBar()).toBeNull();
  });

  it('what applies: no split without the engine call or on text; nothing on a locked object', () => {
    const fill = sq(0, 0, 10, 10, 'Fill');
    const text = newObject({ type: 'text', ...defaultTextSpec(), text: 'A' }, defaultStitch('satin'), 0, 'T');
    const split = { engine: { splitObjectAt: () => undefined } };
    expect(needleItems(split, fill)).toEqual(['split', 'pins']);
    expect(needleItems({ engine: {} }, fill)).toEqual(['pins']);
    expect(needleItems(split, text)).toEqual(['pins']);
    expect(needleItems(split, { ...fill, locked: true })).toEqual([]);
    expect(needleItems(split, undefined)).toEqual([]);
  });
});

describe('audit leftovers (ui-fn arrange/digitize)', () => {
  it('undo of the two-colour blend selects the original object again (redo / undo again too)', async () => {
    const { d } = await renderApp([sq(10, -10, 30, 10, 'Petal'), sq(-30, -10, -10, 10, 'Leaf')]);
    pick(0);
    await waitFor(() => expect(selected()).toEqual([true, false]));
    await key('B', { shiftKey: true });
    await waitFor(() => expect(d().objects).toHaveLength(3));
    // the new layer is selected (to choose its colour)
    await waitFor(() => expect(selected()).toEqual([false, true, false]));
    await key('z', { ctrlKey: true });
    await waitFor(() => expect(d().objects).toHaveLength(2));
    await waitFor(() => expect(selected()).toEqual([true, false]));
    await key('y', { ctrlKey: true });
    await waitFor(() => expect(d().objects).toHaveLength(3));
    pick(1);
    await waitFor(() => expect(selected()).toEqual([false, true, false]));
    await key('z', { ctrlKey: true });
    await waitFor(() => expect(d().objects).toHaveLength(2));
    await waitFor(() => expect(selected()).toEqual([true, false]));
    // deleting the layer by hand is not an undo: the selection stays empty
    await key('B', { shiftKey: true });
    await waitFor(() => expect(d().objects).toHaveLength(3));
    await waitFor(() => expect(selected()).toEqual([false, true, false]));
    await key('Delete');
    await waitFor(() => expect(d().objects).toHaveLength(2));
    expect(selected()).toEqual([false, false]);
  });

  it('the function panel ends at the top of the strip (and the simulator), so both stay usable', async () => {
    const box = (left: number, top: number, width: number, height: number) => ({ left, top, width, height, right: left + width, bottom: top + height, x: left, y: top, toJSON: () => ({}) }) as DOMRect;
    // the properties column runs from 50 to 870; the canvas area ends at 742 (strip below it)
    const canvasBottom = 742;
    HTMLElement.prototype.getBoundingClientRect = function (this: HTMLElement) {
      if (this.classList.contains('k-right')) return box(1124, 50, 316, 820);
      if (this.classList.contains('k-canvas-wrap')) return box(52, 82, 1070, canvasBottom - 82);
      return box(0, 0, 0, 0);
    };
    try {
      await renderApp([sq(0, 0, 10, 10, 'One'), sq(20, 0, 30, 10, 'Two')]);
      const right = document.querySelector('.k-right') as HTMLElement;
      expect(right.style.getPropertyValue('--k-fn-bottom')).toBe('');
      pick(0);
      await key('r', { code: 'KeyR', ctrlKey: true, altKey: true });
      const panel = await fnPanel('Step and repeat');
      // (870 − 742) / 820 of the column: the drawer and its tab stop above the strip
      expect(right.style.getPropertyValue('--k-fn-bottom')).toBe('15.61%');
      // the strip and its header buttons are not inside the drawer's area any more
      expect(panel.parentElement).toBe(right);
      expect(screen.getByRole('listbox', { name: 'Sewing order' }).closest('.k-right')).toBeNull();
      // closed: nothing left behind
      fireEvent.click(within(panel).getByRole('button', { name: 'Cancel' }));
      await waitFor(() => expect(right.style.getPropertyValue('--k-fn-bottom')).toBe(''));
    } finally {
      delete (HTMLElement.prototype as { getBoundingClientRect?: unknown }).getBoundingClientRect;
    }
  });

  it('toasts sit above the sewing-order strip and the canvas options bar, centred on the canvas', async () => {
    // jsdom has no layout: the canvas area and the canvas options bar get their boxes here
    const box = (left: number, top: number, width: number, height: number) => ({ left, top, width, height, right: left + width, bottom: top + height, x: left, y: top, toJSON: () => ({}) }) as DOMRect;
    let toolBar = false;
    HTMLElement.prototype.getBoundingClientRect = function (this: HTMLElement) {
      if (this.classList.contains('k-canvas-wrap')) return box(52, 60, 1000, 600);
      if (this.classList.contains('k-tool-options')) return toolBar ? box(80, 610, 600, 38) : box(0, 0, 0, 0);
      return box(0, 0, 0, 0);
    };
    try {
      await renderApp([sq(10, -10, 30, 10, 'Petal')]);
      pick(0);
      fireEvent.keyDown(window, { key: 'c', code: 'KeyC', ctrlKey: true, altKey: true });
      await screen.findByText(/Stitch settings copied/);
      const toasts = document.querySelector('.k-toasts') as HTMLElement;
      // the canvas area ends at 660 px: the strip below it stays uncovered
      await waitFor(() => expect(toasts.style.getPropertyValue('--k-toast-bottom')).toBe(`${window.innerHeight - 660 + 10}px`));
      expect(toasts.style.getPropertyValue('--k-toast-x')).toBe('552px');
      // a canvas options bar at the bottom of the canvas: above it
      toolBar = true;
      fireEvent.keyDown(window, { key: 'c', code: 'KeyC', ctrlKey: true, altKey: true });
      await waitFor(() => expect(toasts.style.getPropertyValue('--k-toast-bottom')).toBe(`${window.innerHeight - 610 + 10}px`));
    } finally {
      delete (HTMLElement.prototype as { getBoundingClientRect?: unknown }).getBoundingClientRect; // Element.prototype's again
    }
  });
});
