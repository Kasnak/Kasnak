// ui-fixes (owner report 2026-10-26) in the whole app on the mock engine:
//   - linked copies: only the source stays selected after making copies, the function panel shows
//     the settings at once, the kind buttons keep their place and shape, one undo step each;
//   - the properties panel keeps its scroll position across commits and view switches;
//   - fold-away groups (remembered in `ui.panelGroups`), the Style dropdown, the guide toggle;
//   - the selection bar shows the buttons that apply to the selection;
//   - the transform bar (X, Y, W, H, rotation, flips) and the sewing-order details row / chip;
//   - the function panel sits over the canvas without changing it, the canvas keeps taking clicks,
//     collapse / reopen keeps the function and its values; the properties panel hides and shows.

import { afterEach, describe, expect, it } from 'vitest';
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { defaultStitch, defaultTextSpec, newObject, type Design, type KObject, type Path, type StitchKind } from '@kasnak/engine-api';
import { KasnakApp } from '../KasnakApp';
import { createMockEngine, type MockEngine, type MockEngineOptions } from '../testing/mockEngine';
import { SETTINGS } from '../store/controller';
import { makePathObject } from '../lib/objects';
import { rectanglePath } from '../lib/shapes';
import { nudgeFor } from './SelectionUnderPanel';
import { barPosition } from './SelectionBar';
import { clampWidth } from './functionPanel';
import { displayLabel } from '../app/labels';
import { createI18n } from '../i18n';
import { ar } from '../i18n/ar';
import { dropIndex } from '../components/shell/SequencePanel';

afterEach(cleanup);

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

const sq = (x0: number, y0: number, x1: number, y1: number, name: string, stitch: StitchKind = defaultStitch('fill')): KObject => makePathObject(rectanglePath({ x: x0, y: y0 }, { x: x1, y: y1 }), 0, name, stitch);
const runLine = (name: string): KObject => {
  const path: Path = { subpaths: [{ closed: false, nodes: [{ p: { x: -40, y: 30 }, kind: 'corner' }, { p: { x: -10, y: 30 }, kind: 'corner' }] }] };
  return makePathObject(path, 0, name, defaultStitch('run'));
};

async function renderApp(objects: KObject[] = [sq(10, -10, 30, 10, 'Petal')], opts: MockEngineOptions = {}, engine?: MockEngine) {
  const base = createMockEngine().mock.getDesign();
  const design: Design = { ...base, objects };
  const e = engine ?? createMockEngine({ ...opts, design, settings: { [SETTINGS.firstRun]: true, ...(opts.settings ?? {}) } });
  const utils = render(<KasnakApp engine={e} />);
  await waitFor(() => expect(document.querySelector('.k-properties .k-panel-scroll')).not.toBeNull());
  await waitFor(() => expect(e.mock.calls.filter((x) => x === 'objectBounds').length).toBeGreaterThan(0));
  await waitFor(() => expect(document.querySelector('.k-statusbar')?.textContent ?? '').toMatch(/[0-9]/));
  return { engine: e, ...utils, d: () => e.mock.getDesign() };
}

const film = () => within(screen.getByRole('listbox', { name: 'Sewing order' }));
/** Click the n-th card of the sewing-order strip (selects that object exactly). */
function pick(n: number, mods: { ctrlKey?: boolean } = {}) {
  const card = film().getAllByRole('option')[n];
  fireEvent.pointerDown(card, { button: 0, ...mods });
  fireEvent.pointerUp(card, { button: 0, ...mods });
}
const selected = () => film().getAllByRole('option').map((o) => o.getAttribute('aria-selected') === 'true');
const undoTitle = () => screen.getAllByRole('button', { name: /^Undo/ })[0].getAttribute('aria-label') ?? '';
const bar = () => screen.queryByRole('toolbar', { name: 'Selection actions' });
/** The bar's decoration buttons (after the Quick zone, quickbar/QuickZone.test.tsx). */
const decorNames = () => within(bar()!).getAllByRole('button').filter((x) => !x.closest('.k-selbar-quick')).map((x) => x.textContent?.trim());
const fnPanel = (name: string) => screen.findByRole('complementary', { name });
/** Kind buttons of a container: text, classes without 'active', pressed. */
const kindButtons = (el: HTMLElement) =>
  within(within(el).getByRole('group', { name: 'Kind of copies' }))
    .getAllByRole('button')
    .map((b) => ({ text: b.textContent?.trim(), cls: b.className.replace(/\s*active/, ''), pressed: b.getAttribute('aria-pressed') }));
const key = (k: string, init: KeyboardEventInit = {}) => act(async () => void fireEvent.keyDown(window, { key: k, ...init }));

describe('linked copies (owner report: settings at once, source stays selected, stable buttons)', () => {
  it('Wreath from the selection bar: one step, only the source selected, count and radius visible at once', async () => {
    const { d } = await renderApp([sq(10, -10, 30, 10, 'Petal'), sq(-30, -10, -10, 10, 'Leaf')]);
    pick(0);
    fireEvent.click(within((await waitFor(() => bar()))!).getByRole('button', { name: /Wreath/ }));
    await waitFor(() => expect(d().objects).toHaveLength(7));
    expect(d().links).toHaveLength(1);
    // only the source is selected (it used to be the source and all copies → multi-selection view)
    expect(selected()).toEqual([true, false, false, false, false, false, false]);
    expect((screen.getByRole('textbox', { name: 'Name' }) as HTMLInputElement).value).toBe('Petal');
    const panel = await fnPanel('Linked copies');
    expect((within(panel).getByRole('spinbutton', { name: 'Copies in the circle' }) as HTMLInputElement).value).toBe('6');
    expect(within(panel).getByRole('spinbutton', { name: 'Radius' })).toBeTruthy();
    expect(kindButtons(panel).map((b) => b.pressed)).toEqual(['false', 'false', 'true', 'false']);
    // one undo step for the source's copies
    await waitFor(() => expect(undoTitle()).toMatch(/Wreath/));
    await key('z', { ctrlKey: true });
    await waitFor(() => expect(d().objects).toHaveLength(2));
    expect(d().links ?? []).toEqual([]);
  });

  it('the three kind buttons keep their place and shape before and after; another kind switches in one step', async () => {
    const { d } = await renderApp([sq(10, -10, 30, 10, 'Petal'), sq(-30, -10, -10, 10, 'Leaf')]);
    pick(0);
    fireEvent.click(within((await waitFor(() => bar()))!).getByRole('button', { name: /Mirror/ }));
    const panel = await fnPanel('Linked copies');
    await waitFor(() => expect(d().objects).toHaveLength(3));
    const after = kindButtons(panel);
    // the panel follows the selection: the other object has no copies yet — same buttons, None pressed
    pick(2);
    await waitFor(() => expect(kindButtons(panel).map((b) => b.pressed)).toEqual(['true', 'false', 'false', 'false']));
    const before = kindButtons(panel);
    expect(before.map(({ text, cls }) => ({ text, cls }))).toEqual(after.map(({ text, cls }) => ({ text, cls })));
    expect(before.map((b) => b.text)).toEqual(['None', 'Mirror', 'Wreath', 'Array']);
    // no control turns into tabs
    expect(within(panel).queryByRole('radiogroup', { name: 'Kind of copies' })).toBeNull();
    // Array from the panel: copies of this one, its settings at once
    fireEvent.click(within(panel).getByRole('button', { name: /Array/ }));
    await waitFor(() => expect(within(panel).getByRole('spinbutton', { name: 'Rows' })).toBeTruthy());
    expect(within(panel).getByRole('spinbutton', { name: 'Columns' })).toBeTruthy();
    await waitFor(() => expect(d().links).toHaveLength(2));
    // back to the first source: Wreath switches its kind (one undo step)
    pick(0);
    await waitFor(() => expect(kindButtons(panel).map((b) => b.pressed)).toEqual(['false', 'true', 'false', 'false']));
    const n = d().objects.length;
    fireEvent.click(within(panel).getByRole('button', { name: /Wreath/ }));
    await waitFor(() => expect(d().objects.length).toBe(n + 4));
    await waitFor(() => expect(kindButtons(panel).map((b) => b.pressed)).toEqual(['false', 'false', 'true', 'false']));
    await waitFor(() => expect(undoTitle()).toMatch(/Change linked copies/));
    await key('z', { ctrlKey: true });
    await waitFor(() => expect(d().objects.length).toBe(n));
    expect(d().links?.find((l) => l.source === d().objects[0].id)?.kind.type).toBe('mirror');
  });

  it('several sources: the kind buttons act on all, each link listed with Select', async () => {
    const { d } = await renderApp([sq(10, -10, 30, 10, 'Petal'), sq(-30, -10, -10, 10, 'Leaf')]);
    await key('a', { ctrlKey: true });
    fireEvent.click(within((await waitFor(() => bar()))!).getByRole('button', { name: /Array/ }));
    await waitFor(() => expect(d().links).toHaveLength(2));
    // both sources stay selected, no copies
    await waitFor(() => expect(selected().filter(Boolean)).toHaveLength(2));
    const panel = await fnPanel('Linked copies');
    expect(kindButtons(panel).map((b) => b.pressed)).toEqual(['false', 'false', 'false', 'true']);
    // never the make buttons of the old multi view: a list of the links
    const list = within(panel).getByRole('list', { name: 'Linked copies' });
    expect(within(list).getAllByRole('listitem')).toHaveLength(2);
    fireEvent.click(within(list).getByRole('button', { name: 'Select “Leaf”' }));
    await waitFor(() => expect((screen.getByRole('textbox', { name: 'Name' }) as HTMLInputElement).value).toBe('Leaf'));
    expect(within(panel).getByRole('spinbutton', { name: 'Rows' })).toBeTruthy();
  });
});

describe('linked copies: remove copies (audit)', () => {
  it('Remove copies keeps the source selected and the function open', async () => {
    const { d } = await renderApp();
    pick(0);
    fireEvent.click(within((await waitFor(() => bar()))!).getByRole('button', { name: /Wreath/ }));
    const panel = await fnPanel('Linked copies');
    await waitFor(() => expect(d().objects).toHaveLength(6));
    fireEvent.click(within(panel).getByRole('button', { name: /Remove copies/ }));
    await waitFor(() => expect(d().objects).toHaveLength(1));
    expect(selected()).toEqual([true]);
    await waitFor(() => expect(kindButtons(screen.getByRole('complementary', { name: 'Linked copies' })).map((b) => b.pressed)).toEqual(['true', 'false', 'false', 'false']));
  });
});

describe('properties panel scroll (owner report: no jump to the top)', () => {
  it('keeps the position on commits and restores it per view kind', async () => {
    const { d } = await renderApp([sq(10, -10, 30, 10, 'Petal'), sq(-30, -10, -10, 10, 'Leaf')]);
    pick(0);
    await screen.findByRole('textbox', { name: 'Name' });
    const scroller = document.querySelector('.k-properties .k-panel-scroll') as HTMLElement;
    scroller.scrollTop = 140;
    fireEvent.scroll(scroller);
    // a commit (stitch setting) keeps the same container and position
    fireEvent.click(screen.getByRole('switch', { name: 'Remove hidden stitching' }));
    await waitFor(() => expect(d().objects[0].remove_overlaps).toBe(false)); // D-81: on by default (defaults v6)
    expect(document.querySelector('.k-properties .k-panel-scroll')).toBe(scroller);
    expect(scroller.scrollTop).toBe(140);
    // the app's own action (Mirror) keeps the object view: no jump
    fireEvent.click(within(bar()!).getByRole('button', { name: /Mirror/ }));
    await waitFor(() => expect(d().objects).toHaveLength(3));
    expect(document.querySelector('.k-properties .k-panel-scroll')).toBe(scroller);
    expect(scroller.scrollTop).toBe(140);
    // multi-selection: its own position (top at first), then back: the object view's position
    await key('a', { ctrlKey: true });
    await waitFor(() => expect(screen.getByText(/objects selected/)).toBeTruthy());
    expect(scroller.scrollTop).toBe(0);
    scroller.scrollTop = 60;
    fireEvent.scroll(scroller);
    pick(0);
    await screen.findByRole('textbox', { name: 'Name' });
    expect(document.querySelector('.k-properties .k-panel-scroll')).toBe(scroller);
    expect(scroller.scrollTop).toBe(140);
    await key('a', { ctrlKey: true });
    await waitFor(() => expect(screen.getByText(/objects selected/)).toBeTruthy());
    expect(scroller.scrollTop).toBe(60);
  });
});

describe('fold-away groups, header (owner layout)', () => {
  it('groups fold, are remembered in ui.panelGroups and come back in a new session', async () => {
    const { engine, unmount } = await renderApp();
    pick(0);
    const stitch = await screen.findByRole('button', { name: 'Thread & stitch' });
    expect(stitch.getAttribute('aria-expanded')).toBe('true');
    const underlay = screen.getByRole('button', { name: 'Underlay' });
    expect(underlay.getAttribute('aria-expanded')).toBe('false');
    expect(screen.queryByRole('radiogroup', { name: 'Underlay' })).toBeNull();
    fireEvent.click(underlay);
    expect(screen.getByRole('button', { name: 'Underlay' }).getAttribute('aria-expanded')).toBe('true');
    expect(screen.getByRole('radiogroup', { name: 'Underlay' })).toBeTruthy();
    fireEvent.click(stitch);
    expect(screen.queryByRole('radiogroup', { name: 'Stitch type' })).toBeNull();
    await waitFor(() => expect(engine.mock.settings.get('ui.panelGroups')).toMatchObject({ underlay: true, stitch: false }));
    // keyboard: a real button
    expect(underlay.tagName).toBe('BUTTON');
    unmount();
    await renderApp(undefined, {}, engine);
    pick(0);
    await waitFor(() => expect(screen.getByRole('button', { name: 'Underlay' }).getAttribute('aria-expanded')).toBe('true'));
    expect(screen.getByRole('button', { name: 'Thread & stitch' }).getAttribute('aria-expanded')).toBe('false');
    // the Design panel uses the same groups
    await key('Escape');
    const props = within(document.querySelector('.k-properties') as HTMLElement);
    await waitFor(() => expect(props.getByRole('button', { name: 'Machine and hoop' }).getAttribute('aria-expanded')).toBe('true'));
    expect(props.getByRole('button', { name: 'Tracing image' }).getAttribute('aria-expanded')).toBe('false');
  });

  it('a text object starts with its Lettering group; the header has the guide toggle and the Style dropdown', async () => {
    const lettering = newObject({ type: 'text', ...defaultTextSpec(), text: 'AB' }, defaultStitch('satin'), 0, 'Words');
    const { d } = await renderApp([sq(10, -10, 30, 10, 'Petal'), lettering]);
    pick(0);
    const header = (await screen.findByRole('textbox', { name: 'Name' })).parentElement as HTMLElement;
    expect(within(header).getByRole('button', { name: 'Guide' })).toBeTruthy();
    expect(within(header).getByRole('button', { name: 'Style: apply, save, manage' })).toBeTruthy();
    expect(within(header).getByRole('button', { name: 'Hide the properties panel' })).toBeTruthy();
    // gone from the panel: transform, after-object, linked copies, styles sections
    expect(screen.queryByRole('heading', { name: 'Position and size' })).toBeNull();
    expect(screen.queryByRole('heading', { name: 'Linked copies' })).toBeNull();
    expect(screen.queryByRole('heading', { name: 'Styles' })).toBeNull();
    fireEvent.click(within(header).getByRole('button', { name: 'Guide' }));
    await waitFor(() => expect(d().objects[0].guide).toBe(true));
    // text
    pick(1);
    const groups = await waitFor(() => {
      const g = [...document.querySelectorAll('.k-properties .k-group-toggle')].map((b) => b.textContent);
      expect(g[0]).toBe('Text');
      return g;
    });
    expect(groups).toContain('Thread & stitch');
  });
});

describe('selection bar', () => {
  it('shows only what applies to the selection, and hides with other tools', async () => {
    await renderApp([sq(10, -10, 30, 10, 'Petal'), runLine('Vine')]);
    expect(bar()).toBeNull();
    pick(0);
    await waitFor(() => expect(bar()).not.toBeNull());
    expect(decorNames()).toEqual(['None', 'Mirror', 'Wreath', 'Array', 'Envelope']);
    pick(1);
    await waitFor(() => expect(within(bar()!).queryByRole('button', { name: 'Motif' })).not.toBeNull());
    expect(decorNames()).toEqual(['None', 'Mirror', 'Wreath', 'Array', 'Motif', 'Envelope']);
    await key('a', { ctrlKey: true });
    await waitFor(() => expect(within(bar()!).queryByRole('button', { name: 'Branch' })).not.toBeNull());
    expect(decorNames()).toEqual(['None', 'Mirror', 'Wreath', 'Array', 'Branch', 'Redwork']);
    // another tool: no bar
    await key('r');
    await waitFor(() => expect(bar()).toBeNull());
  });

  it('a copy offers its linked copies; Motif and Envelope open their functions', async () => {
    const { d } = await renderApp([sq(10, -10, 30, 10, 'Petal'), runLine('Vine')]);
    pick(0);
    fireEvent.click(within((await waitFor(() => bar()))!).getByRole('button', { name: /Mirror/ }));
    await waitFor(() => expect(d().objects).toHaveLength(3));
    pick(1); // the copy (right after its source)
    await waitFor(() => expect(within(bar()!).queryByRole('button', { name: 'Linked copy' })).not.toBeNull());
    fireEvent.click(within(bar()!).getByRole('button', { name: 'Linked copy' }));
    const panel = await fnPanel('Linked copies');
    expect(within(panel).getByRole('button', { name: /Select the source/ })).toBeTruthy();
    pick(2);
    await waitFor(() => expect(within(bar()!).queryByRole('button', { name: 'Motif' })).not.toBeNull());
    fireEvent.click(within(bar()!).getByRole('button', { name: 'Motif' }));
    const motif = await fnPanel('Make motif from this line');
    fireEvent.click(within(motif).getByRole('button', { name: /Make motif/ }));
    await waitFor(() => expect(d().motifs?.length).toBe(1));
    expect(await within(motif).findByRole('list', { name: 'Made from this line' })).toBeTruthy();
    // one function at a time: Envelope replaces it (and starts the envelope tool)
    fireEvent.click(within(bar()!).getByRole('button', { name: 'Envelope' }));
    expect(await fnPanel('Envelope')).toBeTruthy();
    expect(screen.queryByRole('complementary', { name: 'Make motif from this line' })).toBeNull();
  });

  it('sits above the selection, below it at the top edge, never under the function panel', () => {
    expect(barPosition({ x: 100, y: 200 }, { x: 200, y: 300 }, { w: 120, h: 32 }, { width: 800, height: 600 })).toEqual({ x: 90, y: 132 });
    expect(barPosition({ x: 100, y: 20 }, { x: 200, y: 120 }, { w: 120, h: 32 }, { width: 800, height: 600 })).toEqual({ x: 90, y: 136 });
    expect(barPosition({ x: 700, y: 200 }, { x: 790, y: 300 }, { w: 120, h: 32 }, { width: 800, height: 600 }, 300).x).toBe(372);
  });
});

describe('transform bar (position and size under the canvas)', () => {
  it('X, Y, W, H with the proportions lock, rotation and flips: live, one undo step', async () => {
    const { d, engine } = await renderApp();
    pick(0);
    const group = await screen.findByRole('group', { name: 'Position and size' });
    expect(group.closest('.k-tool-options')).not.toBeNull();
    const w = within(group).getByRole('spinbutton', { name: 'W' }) as HTMLInputElement;
    expect(w.value).toBe('20');
    expect((within(group).getByRole('spinbutton', { name: 'X (centre)' }) as HTMLInputElement).value).toBe('20');
    const before = engine.mock.calls.filter((x) => x === 'previewPattern').length;
    fireEvent.focus(w);
    fireEvent.change(w, { target: { value: '40' } });
    await waitFor(() => expect(engine.mock.calls.filter((x) => x === 'previewPattern').length).toBeGreaterThan(before));
    fireEvent.keyDown(w, { key: 'Enter' });
    fireEvent.blur(w);
    await waitFor(() => expect((within(group).getByRole('spinbutton', { name: 'H' }) as HTMLInputElement).value).toBe('40'));
    await waitFor(() => expect(undoTitle()).toMatch(/Resize/));
    fireEvent.click(within(group).getByRole('button', { name: 'Flip horizontally' }));
    await waitFor(() => expect(undoTitle()).toMatch(/Flip/));
    expect(within(group).getByRole('spinbutton', { name: 'Rotation' })).toBeTruthy();
    // Skew handles chosen: the skew angle too
    expect(within(group).queryByRole('spinbutton', { name: 'Skew' })).toBeNull();
    fireEvent.click(screen.getByRole('radio', { name: 'Skew' }));
    expect(await within(screen.getByRole('group', { name: 'Position and size' })).findByRole('spinbutton', { name: 'Skew' })).toBeTruthy();
    void d;
  });
});

describe('sewing-order strip: how the selection is sewn', () => {
  it('after-object, entry / exit in the strip row; the folded strip shows a chip that opens it', async () => {
    const { d } = await renderApp();
    const row = () => screen.getByRole('group', { name: 'Sewing of the selection' });
    // ui-fn (arrange/digitize), audit: in the strip's header while something is selected (no row of its own)
    expect(screen.queryByRole('group', { name: 'Sewing of the selection' })).toBeNull();
    pick(0);
    await waitFor(() => expect(row().closest('.k-sequence-header')).not.toBeNull());
    const after = await within(row()).findByRole('radiogroup', { name: 'After this object' });
    fireEvent.click(within(after).getByRole('radio', { name: 'Trim' }));
    await waitFor(() => expect(d().objects[0].connector).toBe('trim'));
    await waitFor(() => expect(undoTitle()).toMatch(/After this object/));
    fireEvent.click(within(row()).getByRole('button', { name: 'Entry: Pin' }));
    await waitFor(() => expect(d().objects[0].entry).toBeTruthy());
    expect(within(row()).getByRole('button', { name: 'Entry: Unpin' }).getAttribute('aria-pressed')).toBe('true');
    // fold the strip: a chip says what is set and opens it again
    fireEvent.click(screen.getByRole('button', { name: /Sewing order/ }));
    const chip = await screen.findByRole('button', { name: /open the sewing order/ });
    expect(chip.textContent).toMatch(/↦ trim/);
    expect(chip.textContent).toMatch(/own start \/ end/);
    fireEvent.click(chip);
    await waitFor(() => expect(screen.getByRole('group', { name: 'Sewing of the selection' })).toBeTruthy());
  });
});

describe('function panel (owner: over the canvas, attached to the side panel, never blocking)', () => {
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

  it('opens over the canvas inside the properties panel: the canvas keeps its size and takes clicks and selection', async () => {
    const restore = sizeCanvas();
    try {
      const { d } = await renderApp([sq(10, -10, 30, 10, 'Petal'), sq(-30, -10, -10, 10, 'Leaf')]);
      const app = document.querySelector('.kasnak-app') as HTMLElement;
      const gridItems = app.children.length;
      const canvas = screen.getByRole('application', { name: 'Design canvas' });
      pick(0);
      fireEvent.keyDown(screen.getByRole('button', { name: 'Style: apply, save, manage' }), { key: 'Enter' });
      fireEvent.click(await screen.findByRole('menuitem', { name: /Manage styles/ }));
      const panel = await fnPanel('Stitch styles');
      // attached to the properties panel, not part of the canvas or the grid
      expect(panel.parentElement?.classList.contains('k-right')).toBe(true);
      expect(canvas.contains(panel)).toBe(false);
      expect(app.children.length).toBe(gridItems);
      expect(screen.queryByRole('dialog')).toBeNull();
      // the canvas still selects: read Leaf's box from the selection handles, then click it
      pick(1);
      const box = await waitFor(() => {
        const r = document.querySelector('.k-selection-box .k-bbox');
        expect(r).not.toBeNull();
        return r!;
      });
      const cx = Number(box.getAttribute('x')) + Number(box.getAttribute('width')) / 2;
      const cy = Number(box.getAttribute('y')) + Number(box.getAttribute('height')) / 2;
      pick(0);
      await waitFor(() => expect(selected()).toEqual([true, false]));
      fireEvent.pointerDown(canvas, { button: 0, clientX: cx, clientY: cy, pointerId: 1 });
      fireEvent.pointerUp(canvas, { button: 0, clientX: cx, clientY: cy, pointerId: 1 });
      await waitFor(() => expect(selected()).toEqual([false, true]));
      // and a click on empty canvas deselects; the panel stays (one function, independent of the selection)
      fireEvent.pointerDown(canvas, { button: 0, clientX: 5, clientY: 5, pointerId: 1 });
      fireEvent.pointerUp(canvas, { button: 0, clientX: 5, clientY: 5, pointerId: 1 });
      await waitFor(() => expect(selected()).toEqual([false, false]));
      expect(screen.getByRole('complementary', { name: 'Stitch styles' })).toBeTruthy();
      // pointer events in the panel never reach the canvas
      const n = d().objects.length;
      fireEvent.pointerDown(panel, { button: 0, clientX: 900, clientY: 300, pointerId: 1 });
      fireEvent.pointerUp(panel, { button: 0, clientX: 900, clientY: 300, pointerId: 1 });
      expect(d().objects.length).toBe(n);
    } finally {
      restore();
    }
  });

  it('collapse keeps the function and its values; the tab brings it back; ✕ and Esc close it', async () => {
    await renderApp();
    pick(0);
    fireEvent.keyDown(screen.getByRole('button', { name: 'Style: apply, save, manage' }), { key: 'Enter' });
    fireEvent.click(await screen.findByRole('menuitem', { name: /Save as style/ }));
    const panel = await fnPanel('Stitch styles');
    const name = within(panel).getByRole('textbox', { name: 'Style name' }) as HTMLInputElement;
    fireEvent.change(name, { target: { value: 'My towel' } });
    fireEvent.click(within(panel).getByRole('button', { name: 'Hide the function panel' }));
    expect(screen.queryByRole('complementary', { name: 'Stitch styles' })).toBeNull();
    const tab = screen.getByRole('button', { name: 'Show “Stitch styles”' });
    fireEvent.click(tab);
    const again = await fnPanel('Stitch styles');
    expect((within(again).getByRole('textbox', { name: 'Style name' }) as HTMLInputElement).value).toBe('My towel');
    // the shortcut hides and shows it too (rebindable action)
    await key('Y', { shiftKey: true });
    await waitFor(() => expect(screen.queryByRole('complementary', { name: 'Stitch styles' })).toBeNull());
    await key('Y', { shiftKey: true });
    expect(await fnPanel('Stitch styles')).toBeTruthy();
    // Esc on the canvas does not close it; Esc inside does (a text field takes its own Esc first)
    await key('Escape');
    expect(screen.getByRole('complementary', { name: 'Stitch styles' })).toBeTruthy();
    fireEvent.keyDown(within(again).getByRole('button', { name: 'Hide the function panel' }), { key: 'Escape' });
    await waitFor(() => expect(screen.queryByRole('complementary', { name: 'Stitch styles' })).toBeNull());
    expect(screen.queryByRole('button', { name: /Show “Stitch styles”/ })).toBeNull();
  });

  it('the move-view nudge and width limits', () => {
    expect(nudgeFor(100, 300, 1000, 300)).toBe(0);
    expect(nudgeFor(600, 800, 1000, 300)).toBe(-124);
    expect(nudgeFor(0, 900, 1000, 300)).toBe(-100);
    expect(clampWidth(100)).toBe(260);
    expect(clampWidth(9000)).toBe(520);
  });
});

describe('properties panel hides for more canvas', () => {
  it('collapses to a strip and expands again (button and shortcut); listed in the palette', async () => {
    await renderApp();
    const app = document.querySelector('.kasnak-app') as HTMLElement;
    fireEvent.click(screen.getByRole('button', { name: 'Hide the properties panel' }));
    expect(app.classList.contains('k-props-collapsed')).toBe(true);
    expect((document.querySelector('.k-properties') as HTMLElement).hidden).toBe(true);
    // selecting keeps it hidden on a desktop (the user hid it on purpose)
    pick(0);
    expect(app.classList.contains('k-props-collapsed')).toBe(true);
    fireEvent.click(screen.getByRole('button', { name: 'Show the properties panel' }));
    expect(app.classList.contains('k-props-collapsed')).toBe(false);
    expect((document.querySelector('.k-properties') as HTMLElement).hidden).toBe(false);
    await key('P', { shiftKey: true });
    expect(app.classList.contains('k-props-collapsed')).toBe(true);
    await key('P', { shiftKey: true });
    expect(app.classList.contains('k-props-collapsed')).toBe(false);
    fireEvent.keyDown(window, { key: 'k', ctrlKey: true });
    const palette = await screen.findByRole('dialog');
    fireEvent.change(within(palette).getByRole('textbox'), { target: { value: 'properties panel' } });
    expect(await within(palette).findByText('Show / hide the properties panel')).toBeTruthy();
  });
});

describe('audit fixes', () => {
  it('the engine label of Convert text to objects is translated (Turkish undo menu)', () => {
    const tr = createI18n('tr');
    expect(displayLabel(tr.t, 'Convert text to objects')).toBe('Yazıyı nesnelere dönüştür');
  });

  it('applying a starter style names it in the undo label (not its id)', async () => {
    const { d } = await renderApp();
    pick(0);
    fireEvent.keyDown(await screen.findByRole('button', { name: 'Style: apply, save, manage' }), { key: 'Enter' });
    fireEvent.click(await screen.findByRole('menuitem', { name: /Towel fill/ }));
    await waitFor(() => expect(d().objects[0].stitch).toMatchObject({ spacing: 0.36 }));
    await waitFor(() => expect(undoTitle()).toMatch(/Apply style “Towel fill”/));
  });
});

describe('right to left (D-116): Arabic and Hebrew mirror the interface, not the canvas', () => {
  it('the move-view nudge, the selection bar and a drop in the sewing order follow the mirrored side', () => {
    // the function panel covers the left 300 px: pan right until the selection clears it
    expect(nudgeFor(200, 400, 1000, 300, true)).toBe(124);
    expect(nudgeFor(700, 900, 1000, 300, true)).toBe(0);
    expect(barPosition({ x: 10, y: 200 }, { x: 100, y: 300 }, { w: 120, h: 32 }, { width: 800, height: 600 }, 300, true).x).toBe(308);
    // cards run right to left: card 0 at 300..400, card 1 at 200..300
    const cards = [
      { index: 0, left: 300, width: 100 },
      { index: 1, left: 200, width: 100 },
    ];
    expect(dropIndex(380, cards, 2, true)).toBe(0);
    expect(dropIndex(320, cards, 2, true)).toBe(1);
    expect(dropIndex(210, cards, 2, true)).toBe(2);
    expect(dropIndex(320, cards.map((c, i) => ({ ...c, left: 100 * i })), 2)).toBe(2); // left to right as before
  });

  it('the function drawer, hanging on its left side, widens to the right (keys and pointer)', async () => {
    await renderApp(undefined, { settings: { [SETTINGS.language]: 'ar' } });
    await waitFor(() => expect(document.documentElement.dir).toBe('rtl'));
    const card = screen.getAllByRole('option')[0];
    fireEvent.pointerDown(card, { button: 0 });
    fireEvent.pointerUp(card, { button: 0 });
    fireEvent.keyDown(screen.getByRole('button', { name: ar.decor.styles.menu }), { key: 'Enter' });
    fireEvent.click(await screen.findByRole('menuitem', { name: (n) => n.includes(ar.decor.styles.save.replace('…', '')) }));
    const panel = await fnPanel(ar.decor.styles.manager);
    const handle = within(panel).getByRole('separator', { name: ar.layout.fn.resize });
    const w0 = Number(handle.getAttribute('aria-valuenow'));
    fireEvent.keyDown(handle, { key: 'ArrowRight' });
    await waitFor(() => expect(Number(handle.getAttribute('aria-valuenow'))).toBe(w0 + 20));
    fireEvent.pointerDown(handle, { button: 0, clientX: 500 });
    fireEvent.pointerMove(handle, { clientX: 540 });
    fireEvent.pointerUp(handle, { clientX: 540 });
    await waitFor(() => expect(Number(handle.getAttribute('aria-valuenow'))).toBe(w0 + 60));
  });
});
