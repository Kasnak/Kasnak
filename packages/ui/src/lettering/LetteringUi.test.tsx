// ui-lettering (K4) components against the mock engine: text panel (font picker with previews and
// live preview, symbols at the cursor, size range, effects, personalisation), object panel
// (envelope presets, guide), the name list panel and the font wizard.
// ui-fn (hooping/roster/font): the name list and the font wizard open in the function panel.

import { afterEach, describe, expect, it } from 'vitest';
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { I18nextProvider } from 'react-i18next';
import * as Tooltip from '@radix-ui/react-tooltip';
import { defaultStitch, defaultTextSpec, newObject, type Design, type KObject, type TextSpec } from '@kasnak/engine-api';
import { AppContext } from '../app/context';
import { createI18n } from '../i18n';
import { createMockEngine, type MockEngineOptions } from '../testing/mockEngine';
import { Controller, SETTINGS } from '../store/controller';
import { createAppStore } from '../store/store';
import { translation } from '../lib/geometry';
import { makePathObject } from '../lib/objects';
import { rectanglePath } from '../lib/shapes';
import { displayLabel } from '../app/labels';
import { PropertiesPanel } from '../components/panels/PropertiesPanel';
import { DialogHost } from '../components/dialogs/DialogHost';
import { installLettering, loadLetteringPrefs } from './install';
import { closeScratch } from './scratch';
import { LETTERING_SETTINGS } from './state';
// ui-fixes (owner report 2026-10-26): the envelope's options are in the function panel
import { FunctionPanelHost } from '../functions/FunctionPanelHost';
import { openEnvelopePanel } from './EnvelopePanel';
import { isFunctionPanelOpen } from '../functions/functionPanel';
import { KasnakApp } from '../KasnakApp';

afterEach(cleanup);

const text = (s: string, patch: Partial<TextSpec> = {}): KObject => {
  const o = newObject({ type: 'text', ...defaultTextSpec(), text: s, ...patch }, defaultStitch('satin'), 0, 'Text');
  o.transform = translation(0, 0);
  return o;
};

async function setup(objects: KObject[], opts: MockEngineOptions = {}, patch: Partial<Design> = {}) {
  const base = createMockEngine().mock.getDesign();
  const engine = createMockEngine({ ...opts, design: { ...base, objects, ...patch }, settings: { [SETTINGS.firstRun]: true } });
  const store = createAppStore();
  const i18n = createI18n('en');
  const c = new Controller(engine, store, i18n);
  const uninstall = installLettering(c);
  await c.init();
  await c.settled();
  await loadLetteringPrefs(c);
  c.select([objects[0].id]);
  await c.settled();
  render(
    <I18nextProvider i18n={i18n}>
      <AppContext.Provider value={{ controller: c, store, engine }}>
        <Tooltip.Provider>
          <PropertiesPanel />
          <DialogHost />
          <FunctionPanelHost />
        </Tooltip.Provider>
      </AppContext.Provider>
    </I18nextProvider>,
  );
  const settle = async () => {
    await act(async () => {
      await c.settled();
      await c.settled();
    });
  };
  const obj = () => store.getState().design!.objects.find((o) => o.id === objects[0].id)!;
  const spec = () => obj().shape as TextSpec;
  const label = () => displayLabel(c.t, store.getState().doc.undoLabel);
  return {
    engine,
    store,
    c,
    settle,
    obj,
    spec,
    label,
    done: async () => {
      uninstall();
      await closeScratch(c);
    },
  };
}

describe('text panel (LT-02, LT-15, LT-16, LT-17, LT-19, LT-14, LT-22)', () => {
  it('font picker: groups, previews of the text, live preview on hover, apply = one step, favourites', async () => {
    const { store, spec, label, settle, engine, done } = await setup([text('Ada')]);
    fireEvent.click(screen.getByRole('button', { name: /^Font: Kasnak Sans/ }));
    const list = await screen.findByRole('listbox', { name: 'Font' });
    expect(within(list).getAllByRole('option').map((o) => o.textContent)).toEqual(expect.arrayContaining([expect.stringContaining('Kasnak Script')]));
    fireEvent.click(screen.getByRole('radio', { name: 'Script' }));
    const options = within(list).getAllByRole('option');
    expect(options.length).toBe(1);
    // previews of "Ada" arrive from the scratch document
    await waitFor(() => expect(list.querySelector('svg.k-lt-preview')).not.toBeNull());
    fireEvent.pointerEnter(options[0]);
    await waitFor(() => expect(store.getState().previewPattern).not.toBeNull());
    fireEvent.click(within(options[0]).getByRole('button', { name: /Add Kasnak Script to favourites/ }));
    expect(engine.mock.settings.get(LETTERING_SETTINGS.favourites)).toEqual(['b:kasnak-script']);
    fireEvent.click(options[0]);
    await settle();
    expect(spec().font).toEqual({ source: 'builtin', name: 'kasnak-script' });
    expect(label()).toBe('Change font');
    await done();
  });

  // ui-k45 (D-64)
  it('lettering stitch "Outline": in the picker with a picture and a hint, one step, sewn like Run for now', async () => {
    const { spec, obj, label, settle, store, engine, done } = await setup([text('ABC', { height_mm: 10 })]);
    const pick = screen.getByRole('combobox', { name: 'Letters sewn as' }) as HTMLSelectElement;
    expect([...pick.options].map((o) => o.textContent)).toEqual(['Automatic', 'Satin', 'Fill', 'Running stitch', 'Outline']);
    const kind = obj().stitch;
    fireEvent.change(pick, { target: { value: 'run' } });
    await settle();
    expect(spec().glyph_stitch).toBe('run');
    const runStitches = store.getState().stats!.stitch_count;
    const runLabel = label();
    expect(screen.queryByText(/Hollow letters/)).toBeNull();
    fireEvent.change(pick, { target: { value: 'outline' } });
    await settle();
    expect(spec().glyph_stitch).toBe('outline');
    expect(label()).toBe(runLabel);
    expect(obj().stitch).toEqual(kind);
    expect(screen.getByText(/Hollow letters/)).toBeTruthy();
    expect(document.querySelector('.k-lt-glyph-ico svg')).not.toBeNull();
    // the engine sews it like a running stitch until the real stitch lands
    expect(store.getState().stats!.stitch_count).toBe(runStitches);
    // converted to objects, the letters are Run objects like 'run' ones
    await engine.textToObjects!(obj().id);
    expect(engine.mock.getDesign().objects.map((o) => o.stitch.type)).toEqual(['run', 'run', 'run']);
    await done();
  });

  it('size range with a fix, symbols at the cursor, effects and layout', async () => {
    const { spec, label, settle, done } = await setup([text('AB', { height_mm: 6, font: { source: 'builtin', name: 'kasnak-script' } })]);
    await screen.findByText(/Smaller than this font sews well \(8–80 mm\)/);
    fireEvent.click(screen.getByRole('button', { name: 'Use 8 mm' }));
    await settle();
    expect(spec().height_mm).toBe(8);
    await screen.findByText('Good size for this font: 8–80 mm.');
    // symbol at the cursor (between A and B)
    const area = screen.getByLabelText('Text') as HTMLTextAreaElement;
    area.setSelectionRange(1, 1);
    fireEvent.select(area);
    fireEvent.click(screen.getByRole('button', { name: 'Insert a symbol or accented letter' }));
    fireEvent.click(await screen.findByRole('gridcell', { name: 'Insert Ş' }));
    await settle();
    expect(spec().text).toBe('AŞB');
    expect(label()).toBe('Insert Ş');
    // effects
    fireEvent.click(screen.getByRole('button', { name: 'Effects' }));
    fireEvent.click(screen.getByRole('switch', { name: 'Border' }));
    await settle();
    expect(spec().border).toEqual({ stitch: 'satin', width: 1.5, offset: 1, thread: null });
    expect(label()).toBe('Lettering effects');
    fireEvent.click(screen.getByRole('radio', { name: 'Run' }));
    await settle();
    expect(spec().border?.stitch).toBe('run');
    fireEvent.click(screen.getByRole('switch', { name: 'Shadow' }));
    fireEvent.click(screen.getByRole('switch', { name: 'Alternating colours' }));
    await settle();
    expect(spec().shadow?.stitch).toBe('fill');
    expect(spec().alternate_threads).toEqual([0, 1]);
    fireEvent.click(screen.getByRole('switch', { name: 'Border' }));
    await settle();
    expect(spec().border).toBeUndefined();
    // layout
    fireEvent.click(screen.getByRole('switch', { name: 'Vertical (letters stacked)' }));
    fireEvent.click(screen.getByRole('radio', { name: 'Centre out' }));
    await settle();
    expect(spec().vertical).toBe(true);
    expect(spec().letter_order).toBe('centre_out');
    await done();
  });

  it('personalisation: name field, the name list panel, paste, preview of a row, export', async () => {
    const { store, spec, settle, engine, done } = await setup([text('NAME')]);
    fireEvent.click(screen.getByRole('switch', { name: 'Name field (personalisation)' }));
    await settle();
    expect(spec().placeholder).toBe('Name');
    fireEvent.click(screen.getByRole('button', { name: 'Name list (team names)…' }));
    const panel = await screen.findByRole('complementary', { name: 'Name list' });
    const first = within(panel).getByLabelText('Name, row 1') as HTMLInputElement;
    fireEvent.focus(first);
    fireEvent.paste(first, { clipboardData: { getData: () => 'Ece\nAli\nZeynep\n' } });
    await settle();
    expect(store.getState().design!.roster).toEqual({ columns: ['Name'], rows: [['Ece'], ['Ali'], ['Zeynep']] });
    // focusing a row previews it on the canvas
    fireEvent.focus(within(panel).getByLabelText('Name, row 2'));
    await waitFor(() => expect(store.getState().lettering.rosterRow).toBe(1));
    await waitFor(() => expect(store.getState().previewPattern).not.toBeNull());
    // type a new name into the new-row line
    const fresh = within(panel).getByLabelText('Name, row 4');
    fireEvent.change(fresh, { target: { value: 'Can' } });
    fireEvent.blur(fresh);
    await settle();
    expect(store.getState().design!.roster!.rows.length).toBe(4);
    fireEvent.click(within(panel).getByRole('radio', { name: 'One file, stop between names' }));
    fireEvent.click(within(panel).getByRole('button', { name: 'Export names' }));
    await waitFor(() => expect(engine.mock.rosterExports.length).toBe(1));
    expect(engine.mock.rosterExports[0].options.combined).toBe(true);
    fireEvent.click(within(panel).getByRole('button', { name: 'Close' }));
    expect(store.getState().lettering.rosterRow).toBeNull();
    expect(screen.queryByRole('complementary', { name: 'Name list' })).toBeNull();
    await done();
  });
});

// ui-fixes (owner report 2026-10-26): the envelope's options moved to the function panel (opened from
// the selection bar or by the envelope tool), the guide switch to a toggle in the panel header.
describe('envelope (LT-11, AR-21) in the function panel and the guide toggle (OS-13)', () => {
  it('a preset previews on hover, applies on click and opens the point editor; guide toggle', async () => {
    const sq = makePathObject(rectanglePath({ x: 0, y: 0 }, { x: 20, y: 20 }), 0, 'Square');
    const { c, store, obj, label, settle, done } = await setup([sq]);
    act(() => openEnvelopePanel(c));
    const panel = await screen.findByRole('complementary', { name: 'Envelope' });
    const tiles = within(panel).getByRole('radiogroup', { name: 'Envelope shapes' });
    const arch = within(tiles).getByRole('radio', { name: 'Arch up' });
    fireEvent.pointerEnter(arch);
    await waitFor(() => expect(store.getState().previewPattern).not.toBeNull());
    fireEvent.click(arch);
    await settle();
    expect(obj().envelope?.preset).toBe('arch_up');
    expect(label()).toBe('Envelope');
    expect(store.getState().tool).toBe('envelope');
    fireEvent.click(within(panel).getByRole('button', { name: 'Remove envelope' }));
    await settle();
    expect(obj().envelope).toBeUndefined();
    const guide = screen.getByRole('button', { name: 'Guide' });
    expect(guide.getAttribute('aria-pressed')).toBe('false');
    fireEvent.click(guide);
    await settle();
    expect(obj().guide).toBe(true);
    expect(screen.getByRole('button', { name: 'Guide' }).getAttribute('aria-pressed')).toBe('true');
    expect(store.getState().stats!.stitch_count).toBe(0);
    await done();
  });
});

describe('make embroidery font (LT-04)', () => {
  it('licence first, convert, review notes and glyphs, save to My fonts and use it', async () => {
    const { c, store, engine, spec, settle, done } = await setup([text('Ada')]);
    // from the font list's button (also the File menu / palette action)
    fireEvent.click(screen.getByRole('button', { name: /^Font: Kasnak Sans/ }));
    await screen.findByRole('listbox', { name: 'Font' });
    fireEvent.click(screen.getByRole('button', { name: /Make embroidery font/ }));
    const dlg = await screen.findByRole('complementary', { name: 'Make an embroidery font' });
    expect(screen.queryByRole('dialog')).toBeNull();
    const choose = within(dlg).getByRole('button', { name: /Choose a font file/ });
    expect((choose as HTMLButtonElement).disabled).toBe(true);
    fireEvent.click(within(dlg).getByRole('checkbox', { name: 'I may use this font for embroidery' }));
    engine.mock.nextOpenFile = { name: 'Brush-Hand.ttf', bytes: new Uint8Array([0, 1, 0, 0, 1, 2]) };
    fireEvent.click(choose);
    await within(dlg).findByText('What was fixed');
    expect(engine.mock.convertedFonts).toEqual(['Brush-Hand.ttf']);
    expect((within(dlg).getByLabelText('Name') as HTMLInputElement).value).toBe('Brush Hand');
    await waitFor(() => expect(dlg.querySelectorAll('.k-lt-glyph svg.k-lt-preview').length).toBeGreaterThan(20));
    fireEvent.click(within(dlg).getByRole('button', { name: 'Save and use for the text' }));
    await settle();
    await waitFor(() => expect(spec().font.source).toBe('embedded'));
    expect(store.getState().lettering.myFonts.map((f) => f.name)).toEqual(['Brush Hand']);
    expect(store.getState().dialog).toBeNull();
    // saving closes the function
    expect(isFunctionPanelOpen(c)).toBe(false);
    await done();
  });
});

// ui-fn (hooping/roster/font): owner rule — a function's settings never block the design area. The
// name list and the font wizard in the whole app: from their entry points into the function panel
// (beside the canvas, no dialog), and the canvas keeps taking clicks while they are open.
describe('name list and font wizard in the function panel', () => {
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

  it('open from the shortcut and the palette beside the canvas, which keeps selecting', async () => {
    const restore = sizeCanvas();
    try {
      const base = createMockEngine().mock.getDesign();
      const square = makePathObject(rectanglePath({ x: 40, y: -10 }, { x: 60, y: 10 }), 0, 'Square');
      const engine = createMockEngine({ design: { ...base, objects: [text('NAME', { placeholder: 'Name' }), square] }, settings: { [SETTINGS.firstRun]: true } });
      render(<KasnakApp engine={engine} />);
      await waitFor(() => expect(document.querySelector('.k-properties .k-panel-scroll')).not.toBeNull());
      await waitFor(() => expect(engine.mock.calls.filter((x) => x === 'objectBounds').length).toBeGreaterThan(0));
      const app = document.querySelector('.kasnak-app') as HTMLElement;
      const gridItems = app.children.length;
      const canvas = screen.getByRole('application', { name: 'Design canvas' });
      // the square's box on screen (from its selection handles)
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

      // Ctrl+Alt+N: the name list
      fireEvent.keyDown(window, { key: 'n', code: 'KeyN', ctrlKey: true, altKey: true });
      const roster = await screen.findByRole('complementary', { name: 'Name list' });
      expect(roster.parentElement?.classList.contains('k-right')).toBe(true);
      expect(canvas.contains(roster)).toBe(false);
      expect(app.children.length).toBe(gridItems);
      expect(screen.queryByRole('dialog')).toBeNull();
      expect(within(roster).getByLabelText('Name, row 1')).toBeTruthy();
      click(canvas, cx, cy);
      await waitFor(() => expect(selected()).toEqual([false, true]));
      expect(screen.getByRole('complementary', { name: 'Name list' })).toBe(roster);
      // pointer events in the panel never reach the canvas
      click(roster, 2, 2);
      expect(selected()).toEqual([false, true]);

      // command palette → Make embroidery font…: replaces the name list (one function at a time)
      fireEvent.keyDown(window, { key: 'k', ctrlKey: true });
      fireEvent.change(await screen.findByRole('textbox'), { target: { value: 'embroidery font' } });
      fireEvent.click(await screen.findByRole('option', { name: /Make embroidery font/ }));
      const wizard = await screen.findByRole('complementary', { name: 'Make an embroidery font' });
      expect(screen.queryByRole('complementary', { name: 'Name list' })).toBeNull();
      expect(screen.queryByRole('dialog')).toBeNull();
      expect(within(wizard).getByRole('checkbox', { name: 'I may use this font for embroidery' })).toBeTruthy();
      click(canvas, 2, 2);
      await waitFor(() => expect(selected()).toEqual([false, false]));
      click(canvas, cx, cy);
      await waitFor(() => expect(selected()).toEqual([false, true]));
      expect(screen.getByRole('complementary', { name: 'Make an embroidery font' })).toBe(wizard);
      // Cancel closes it
      fireEvent.click(within(wizard).getByRole('button', { name: 'Cancel' }));
      await waitFor(() => expect(screen.queryByRole('complementary', { name: 'Make an embroidery font' })).toBeNull());
    } finally {
      restore();
    }
  });
});
