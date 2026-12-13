// ui-hooping (K5) in the whole app on the mock engine: the suggestion, hooping mode (shortcut,
// panel, auto layout, list with counts, show-only, order), dragging a hoop on the canvas (one undo
// step, the canvas tool untouched), the turn knob, repeat preview with match marks, the template
// grid, basting in the Design panel, the export dialog's "one file per hooping", Turkish strings.
// ui-fn (hooping/roster/font): the mode's settings are in the function panel (role complementary,
// beside the canvas), which keeps taking clicks while it is open.

import { afterEach, describe, expect, it } from 'vitest';
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import type { Design, KObject } from '@kasnak/engine-api';
import { KasnakApp } from '../KasnakApp';
import { createMockEngine, type MockEngineOptions } from '../testing/mockEngine';
import { SETTINGS } from '../store/controller';
import { makePathObject } from '../lib/objects';
import { rectanglePath } from '../lib/shapes';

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

const sq = (x0: number, y0: number, x1: number, y1: number, thread = 0, name = 'Square'): KObject => makePathObject(rectanglePath({ x: x0, y: y0 }, { x: x1, y: y1 }), thread, name);

function wideDesign(): Design {
  const base = createMockEngine().mock.getDesign();
  return { ...base, objects: [sq(0, 0, 80, 60, 0, 'Left'), sq(150, 0, 230, 60, 1, 'Right')] };
}

async function renderApp(opts: MockEngineOptions = {}) {
  // D-69: the studio style shows the full menu bar these tests open
  const engine = createMockEngine({ settings: { [SETTINGS.firstRun]: true, [SETTINGS.uiStyle]: 'studio' }, design: wideDesign(), ...opts });
  const utils = render(<KasnakApp engine={engine} />);
  await waitFor(() => expect(document.querySelector('.k-properties .k-panel-scroll')).not.toBeNull());
  // the design's stitches and boxes have arrived (any language)
  await waitFor(() => expect(engine.mock.calls.filter((x) => x === 'objectBounds').length).toBeGreaterThan(0));
  await waitFor(() => expect(document.querySelector('.k-statusbar')?.textContent ?? '').toMatch(/[0-9]/));
  return { engine, ...utils, d: () => engine.mock.getDesign() };
}

/** Canvas zoom (px per mm) from the hoopings' world transform. */
const zoomOf = () => Number(/matrix\(([-\d.e]+)/.exec(document.querySelector('.k-hoopings > g')!.getAttribute('transform')!)![1]);

const hoopingShortcut = () => fireEvent.keyDown(window, { key: 'h', code: 'KeyH', ctrlKey: true, altKey: true });

async function openModeWithLayout() {
  hoopingShortcut();
  const panel = await screen.findByRole('complementary', { name: 'Hooping' });
  fireEvent.click(within(panel).getByRole('button', { name: /Auto layout/ }));
  await waitFor(() => expect(within(panel).getAllByRole('listitem')).toHaveLength(3));
  return panel;
}

describe('multi-hooping in the app (HO-07 … HO-11)', () => {
  it('offers to split an oversized design and lays it out in hooping mode', async () => {
    const { d } = await renderApp();
    // toast + Design panel offer
    await screen.findByText('This design is larger than the hoop.');
    expect(screen.getAllByText('Larger than the hoop.').length).toBeGreaterThan(0);
    const panel = await openModeWithLayout();
    expect(d().hoopings).toHaveLength(3);
    // list rows with counts from the engine plan (exact, no "≈")
    await waitFor(() => expect(within(panel).getAllByText(/stitches ·/).length).toBe(3));
    expect(within(panel).queryByText(/≈/)).toBeNull();
    expect(within(panel).getByRole('status').textContent).toBe('Every stitch is in a hooping.');
    // canvas: three hoops with number badges, single hoop no longer drawn
    expect(document.querySelectorAll('.k-hooping[data-hooping]')).toHaveLength(3);
    expect(document.querySelectorAll('.k-hooping-badge')).toHaveLength(3);
    expect(document.querySelector('.k-hoop-outline')).toBeNull();
    // coloured parts from the engine's plan
    await waitFor(() => expect(document.querySelectorAll('.k-hooping-part').length).toBeGreaterThan(0));
    // Done leaves the mode; the hoops stay (passive, not draggable)
    fireEvent.click(within(panel).getByRole('button', { name: 'Done' }));
    await waitFor(() => expect(screen.queryByRole('complementary', { name: 'Hooping' })).toBeNull());
    expect(document.querySelectorAll('.k-hooping[data-hooping]')).toHaveLength(3);
    expect(document.querySelector('.k-hooping-hit')).toBeNull();
    // Design panel summary
    expect(screen.getByText('Sewn in 3 hoopings.')).toBeTruthy();
  });

  it('drags a hoop on the canvas as one undo step without touching the selection', async () => {
    const { d, engine } = await renderApp();
    await openModeWithLayout();
    const before = d().hoopings![0].center;
    const hit = document.querySelector('.k-hooping[data-hooping="0"] .k-hooping-hit') as Element;
    expect(hit).toBeTruthy();
    fireEvent.pointerDown(hit, { button: 0, clientX: 200, clientY: 200, pointerId: 1 });
    fireEvent.pointerMove(hit, { clientX: 260, clientY: 200, pointerId: 1 });
    // live: the drag is shown before anything is committed
    expect(d().hoopings![0].center).toEqual(before);
    fireEvent.pointerUp(hit, { button: 0, clientX: 260, clientY: 200, pointerId: 1 });
    await waitFor(() => expect(d().hoopings![0].center.x).toBeGreaterThan(before.x + 1));
    expect(d().hoopings![0].center.y).toBeCloseTo(before.y);
    expect((await engine.state()).undoLabel).toBe('k:hooping.cmd.move');
    // the canvas tool saw nothing: no object got selected, no marquee
    expect(document.querySelector('.k-marquee')).toBeNull();
    expect(screen.queryByRole('radiogroup', { name: 'Stitch type' })).toBeNull();
    // the selected hoop has a turn knob; turning snaps to 90° near a right angle
    const knob = document.querySelector('.k-hooping-knob-hit') as Element;
    expect(knob).toBeTruthy();
    const cx = Number(knob.getAttribute('cx'));
    const cy = Number(knob.getAttribute('cy'));
    // hoop centre on screen = below the knob by (hh + frame) * zoom + 26 px; pull the knob to the right of the centre
    const h0 = d().hoopings![0];
    const ctr = { x: cx, y: cy + 26 + (h0.hoop.height / 2 + Math.max(3, Math.min(h0.hoop.width, h0.hoop.height) * 0.04)) * zoomOf() };
    fireEvent.pointerDown(knob, { button: 0, clientX: cx, clientY: cy, pointerId: 2 });
    fireEvent.pointerMove(knob, { clientX: ctr.x + 100, clientY: ctr.y + 3, pointerId: 2 });
    fireEvent.pointerUp(knob, { button: 0, clientX: ctr.x + 100, clientY: ctr.y + 3, pointerId: 2 });
    await waitFor(() => expect(d().hoopings![0].rotation_deg).toBe(90));
    expect((await engine.state()).undoLabel).toBe('k:hooping.cmd.rotate');
  });

  // ui-k45 (hooping preview)
  it('shows the engine split live while a hoop is dragged; the View menu lists the hooping actions', async () => {
    const { engine, d } = await renderApp();
    hoopingShortcut();
    await screen.findByRole('complementary', { name: 'Hooping' });
    // opening the panel warmed the planner (one hoop on the design, nothing changed)
    await waitFor(() => expect(engine.mock.hoopingPlanPreviews.some((p) => p?.hoopings?.[0]?.id === 'warm-up')).toBe(true));
    expect(d().hoopings ?? []).toEqual([]);
    const panel = screen.getByRole('complementary', { name: 'Hooping' });
    fireEvent.click(within(panel).getByRole('button', { name: /Auto layout/ }));
    await waitFor(() => expect(within(panel).getAllByRole('listitem')).toHaveLength(3));
    await waitFor(() => expect(document.querySelectorAll('.k-hooping-part').length).toBeGreaterThan(0));
    // the engine's registration marks: sewn last solid, sewn first outlined, in the hooping's colour
    const marks = document.querySelector('.k-hooping-regmarks')!;
    expect(Number(marks.getAttribute('data-marks-in'))).toBeGreaterThan(0);
    expect(Number(marks.getAttribute('data-marks-out'))).toBe(Number(marks.getAttribute('data-marks-in')));
    expect((document.querySelector('.k-hooping-regmark.out') as SVGGElement).style.getPropertyValue('--k-hooping-color')).toBe('#3b6fd8');
    expect((document.querySelector('.k-hooping-regmark.in') as SVGGElement).style.getPropertyValue('--k-hooping-color')).toBe('#e08a1f');
    const marksAt = () => [...document.querySelectorAll('.k-hooping-regmark')].map((g) => g.getAttribute('transform')).join(' ');
    const marksBefore = marksAt();
    const before = d().hoopings![0].center;
    const asked = engine.mock.hoopingPlanPreviews.length;
    const hit = document.querySelector('.k-hooping[data-hooping="0"] .k-hooping-hit') as Element;
    fireEvent.pointerDown(hit, { button: 0, clientX: 200, clientY: 200, pointerId: 1 });
    fireEvent.pointerMove(hit, { clientX: 100, clientY: 200, pointerId: 1 });
    // live: the engine planned the dragged placement; its parts replace the red estimate
    await waitFor(() => expect(engine.mock.hoopingPlanPreviews.length).toBeGreaterThan(asked));
    expect(engine.mock.hoopingPlanPreviews.at(-1)!.hoopings![0].center.x).toBeLessThan(before.x);
    // the settings stay open in the function panel during the drag
    expect(screen.getByRole('complementary', { name: 'Hooping' })).toBe(panel);
    await waitFor(() => expect(document.querySelector('.k-hooping-out')).toBeNull());
    expect(document.querySelectorAll('.k-hooping-part').length).toBeGreaterThan(0);
    // the marks moved with the live answer
    await waitFor(() => expect(marksAt()).not.toBe(marksBefore));
    expect(d().hoopings![0].center).toEqual(before);
    fireEvent.pointerUp(hit, { button: 0, clientX: 100, clientY: 200, pointerId: 1 });
    await waitFor(() => expect(d().hoopings![0].center.x).toBeLessThan(before.x - 1));
    // View menu: hooping mode and the template grid
    fireEvent.keyDown(screen.getByRole('button', { name: 'View' }), { key: 'Enter' });
    expect(await screen.findByRole('menuitem', { name: /Leave hooping mode/ })).toBeTruthy();
    fireEvent.click(await screen.findByRole('menuitem', { name: /Show the hoop template grid/ }));
    await waitFor(() => expect(document.querySelectorAll('.k-hooping-template').length).toBeGreaterThan(0));
  });

  it('shows only one hooping, reorders, repeats with match marks, and draws the template grid', async () => {
    const { d } = await renderApp();
    const panel = await openModeWithLayout();
    const ids = d().hoopings!.map((h) => h.id);
    fireEvent.click(within(panel).getByRole('button', { name: 'Show only Hooping 2' }));
    await waitFor(() => expect(within(panel).getByRole('button', { name: 'Show only Hooping 2' }).getAttribute('aria-pressed')).toBe('true'));
    expect(document.querySelectorAll('.k-hooping.dimmed')).toHaveLength(2);
    fireEvent.click(within(panel).getByRole('button', { name: 'Sew Hooping 1 later' }));
    await waitFor(() => expect(d().hoopings!.map((h) => h.id)).toEqual([ids[1], ids[0], ids[2]]));
    // repeat: live preview with match marks, applied as one step
    fireEvent.click(within(panel).getByRole('button', { name: /Repeat/ }));
    const group = await within(panel).findByRole('group', { name: 'Repeat for a border' });
    await waitFor(() => expect(document.querySelectorAll('.k-hooping-ghost')).toHaveLength(3));
    expect(Number(document.querySelector('.k-hooping-repeat')!.getAttribute('data-marks'))).toBe(4);
    fireEvent.click(within(group).getByRole('button', { name: 'Use 3 hoopings' }));
    await waitFor(() => expect(document.querySelector('.k-hooping-ghost')).toBeNull());
    const hs = d().hoopings!;
    expect(hs).toHaveLength(3);
    expect(new Set(hs.map((h) => h.center.y)).size).toBe(1);
    // template grid (View action / Design panel switch)
    fireEvent.keyDown(window, { key: 'G', code: 'KeyG', shiftKey: true });
    await waitFor(() => expect(document.querySelectorAll('.k-hooping-template').length).toBeGreaterThan(0));
  });

  it('turns basting on for any design in the Design panel', async () => {
    const small = { ...wideDesign(), objects: [sq(0, 0, 40, 30)] };
    const { d } = await renderApp({ design: small });
    const group = screen.getByRole('group', { name: 'Basting and hoopings' });
    fireEvent.click(within(group).getByRole('radio', { name: 'First' }));
    await waitFor(() => expect(d().settings.basting).toBe('first'));
    const dist = within(group).getByRole('spinbutton', { name: 'Distance outside the design' }) as HTMLInputElement;
    fireEvent.change(dist, { target: { value: '9' } });
    fireEvent.keyDown(dist, { key: 'Enter' });
    await waitFor(() => expect(d().settings.basting_margin).toBe(9));
    fireEvent.click(within(group).getByRole('radio', { name: 'Off' }));
    await waitFor(() => expect(d().settings.basting).toBe('off'));
  });

  it('exports one file per hooping from the export dialog', async () => {
    const { engine } = await renderApp({ platform: 'web' });
    const panel = await openModeWithLayout();
    await waitFor(() => expect(within(panel).getByRole('button', { name: /Export…/ }).hasAttribute('disabled')).toBe(false));
    fireEvent.click(within(panel).getByRole('button', { name: /Export…/ }));
    const dialog = await screen.findByRole('dialog', { name: 'Export machine file' });
    const choice = within(dialog).getByRole('group', { name: 'Hoopings' });
    expect(within(choice).getByRole('radio', { name: 'One file per hooping (3)' }).getAttribute('aria-checked')).toBe('true');
    // the worksheet / picture extras are for single files
    expect(within(dialog).queryByRole('group', { name: /Also save/ })).toBeNull();
    fireEvent.click(within(dialog).getByRole('button', { name: /^Export as [A-Z0-9]+$/ }));
    await waitFor(() => expect(engine.mock.saved).toHaveLength(3));
    expect(engine.mock.saved[0].name).toMatch(/-1\.\w+$/);
    expect(engine.mock.hoopingExports).toHaveLength(1);
  });

  it('speaks Turkish', async () => {
    await renderApp({ settings: { [SETTINGS.firstRun]: true, [SETTINGS.language]: 'tr' } });
    hoopingShortcut();
    const panel = await screen.findByRole('complementary', { name: 'Kasnaklama' });
    fireEvent.click(within(panel).getByRole('button', { name: /Otomatik yerleşim/ }));
    await waitFor(() => expect(within(panel).getByText('Kasnaklama 1')).toBeTruthy());
    await act(async () => {
      fireEvent.click(within(panel).getByRole('button', { name: 'Bitti' }));
    });
  });
});

// ui-fn (hooping/roster/font): owner rule — a function's settings never block the design area.
describe('hooping settings in the function panel', () => {
  /** Give the canvas a size (jsdom has no layout). */
  function sizeCanvas() {
    const cw = Object.getOwnPropertyDescriptor(HTMLElement.prototype, 'clientWidth');
    const ch = Object.getOwnPropertyDescriptor(HTMLElement.prototype, 'clientHeight');
    Object.defineProperty(HTMLElement.prototype, 'clientWidth', { configurable: true, get(this: HTMLElement) { return this.classList.contains('k-canvas') ? 1000 : 0; } });
    Object.defineProperty(HTMLElement.prototype, 'clientHeight', { configurable: true, get(this: HTMLElement) { return this.classList.contains('k-canvas') ? 700 : 0; } });
    return () => {
      if (cw) Object.defineProperty(HTMLElement.prototype, 'clientWidth', cw);
      if (ch) Object.defineProperty(HTMLElement.prototype, 'clientHeight', ch);
    };
  }
  const film = () => within(screen.getByRole('listbox', { name: 'Sewing order' }));
  const selected = () => film().getAllByRole('option').map((o) => o.getAttribute('aria-selected') === 'true');
  const click = (el: Element, x: number, y: number) => {
    fireEvent.pointerDown(el, { button: 0, clientX: x, clientY: y, pointerId: 1 });
    fireEvent.pointerUp(el, { button: 0, clientX: x, clientY: y, pointerId: 1 });
  };

  it('opens beside the canvas, which keeps taking clicks; hiding keeps the mode, Done and ✕ leave it', async () => {
    const restore = sizeCanvas();
    try {
      await renderApp();
      const app = document.querySelector('.kasnak-app') as HTMLElement;
      const gridItems = app.children.length;
      const canvas = screen.getByRole('application', { name: 'Design canvas' });
      hoopingShortcut();
      const panel = await screen.findByRole('complementary', { name: 'Hooping' });
      // attached to the properties panel, over the canvas but not part of it; no dialog, no layer on the canvas
      expect(panel.parentElement?.classList.contains('k-right')).toBe(true);
      expect(canvas.contains(panel)).toBe(false);
      expect(app.children.length).toBe(gridItems);
      expect(screen.queryByRole('dialog')).toBeNull();
      expect(document.querySelector('.k-hooping-layer, .k-hooping-panel')).toBeNull();
      expect(document.querySelector('.k-hoopings.mode')).not.toBeNull();
      // the canvas still selects: read Right's box from its selection handles, then click it
      const card = film().getAllByRole('option')[1];
      fireEvent.pointerDown(card, { button: 0 });
      fireEvent.pointerUp(card, { button: 0 });
      const box = await waitFor(() => {
        const r = document.querySelector('.k-selection-box .k-bbox');
        expect(r).not.toBeNull();
        return r!;
      });
      const cx = Number(box.getAttribute('x')) + Number(box.getAttribute('width')) / 2;
      const cy = Number(box.getAttribute('y')) + Number(box.getAttribute('height')) / 2;
      click(canvas, 2, 2);
      await waitFor(() => expect(selected()).toEqual([false, false]));
      click(canvas, cx, cy);
      await waitFor(() => expect(selected()).toEqual([false, true]));
      // the settings stay open (the mode does not depend on the selection)
      expect(screen.getByRole('complementary', { name: 'Hooping' })).toBe(panel);
      // pointer events in the panel never reach the canvas
      click(panel, cx, cy);
      fireEvent.click(within(panel).getByRole('button', { name: /Auto layout/ }));
      await waitFor(() => expect(within(panel).getAllByRole('listitem')).toHaveLength(3));
      expect(selected()).toEqual([false, true]);
      // hidden behind its tab: the mode stays on, the hoops can still be dragged
      fireEvent.click(within(panel).getByRole('button', { name: 'Hide the function panel' }));
      expect(screen.queryByRole('complementary', { name: 'Hooping' })).toBeNull();
      expect(document.querySelector('.k-hooping-hit')).not.toBeNull();
      fireEvent.click(screen.getByRole('button', { name: 'Show “Hooping”' }));
      const again = await screen.findByRole('complementary', { name: 'Hooping' });
      // ✕ closes the function and leaves the mode
      fireEvent.click(within(again).getByRole('button', { name: 'Close' }));
      await waitFor(() => expect(document.querySelector('.k-hoopings.mode')).toBeNull());
      expect(screen.queryByRole('button', { name: 'Show “Hooping”' })).toBeNull();
      // the View menu opens it again
      fireEvent.keyDown(screen.getByRole('button', { name: 'View' }), { key: 'Enter' });
      fireEvent.click(await screen.findByRole('menuitem', { name: /^Hooping mode/ }));
      expect(await screen.findByRole('complementary', { name: 'Hooping' })).toBeTruthy();
      expect(document.querySelector('.k-hoopings.mode')).not.toBeNull();
    } finally {
      restore();
    }
  });
});
