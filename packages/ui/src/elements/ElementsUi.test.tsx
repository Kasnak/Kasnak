// ui-elements (K4) components against the mock engine: the element library dock (LB-07, LB-08),
// the frame panel (AR-17), the monogram designer (LT-20) and "save selection as element".

import { afterEach, describe, expect, it } from 'vitest';
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { I18nextProvider } from 'react-i18next';
import * as Tooltip from '@radix-ui/react-tooltip';
import { getElement } from '@kasnak/elements';
import type { KObject } from '@kasnak/engine-api';
import { AppContext } from '../app/context';
import { createI18n } from '../i18n';
import { createMockEngine, type MockEngineOptions } from '../testing/mockEngine';
import { Controller, SETTINGS } from '../store/controller';
import { createAppStore } from '../store/store';
import { displayLabel } from '../app/labels';
import { makePathObject } from '../lib/objects';
import { rectanglePath } from '../lib/shapes';
import { closeScratch } from '../lettering/scratch';
import { ElementsDock } from './ElementsPanel';
import { ElementsHost } from './ElementsHost';
import { ElementsLayer } from './ElementsLayer';
import { ToolBar } from '../components/shell/ToolBar';
import { installElements } from './install';
import { openFrame, openLibrary, openPanel } from './actions';
import { elementsStore } from './state';
import { assignKey } from './userElements';

afterEach(cleanup);

const rect = (x0: number, y0: number, x1: number, y1: number, name = 'Box') => makePathObject(rectanglePath({ x: x0, y: y0 }, { x: x1, y: y1 }), 0, name);

async function setup(objects: KObject[] = [], opts: MockEngineOptions = {}, lang: 'en' | 'tr' = 'en') {
  const base = createMockEngine().mock.getDesign();
  const engine = createMockEngine({ ...opts, design: { ...base, objects }, settings: { [SETTINGS.firstRun]: true } });
  const store = createAppStore();
  const i18n = createI18n(lang);
  const c = new Controller(engine, store, i18n);
  const uninstall = installElements(c);
  await c.init();
  await c.settled();
  if (lang === 'tr') await c.setLanguage('tr');
  render(
    <I18nextProvider i18n={i18n}>
      <AppContext.Provider value={{ controller: c, store, engine }}>
        <Tooltip.Provider>
          <ElementsDock />
          <ElementsHost />
        </Tooltip.Provider>
      </AppContext.Provider>
    </I18nextProvider>,
  );
  const settle = async () => {
    await act(async () => {
      await new Promise((r) => setTimeout(r, 0));
      await c.settled();
      await c.settled();
    });
  };
  await settle();
  const label = () => displayLabel(c.t, store.getState().doc.undoLabel);
  const design = () => store.getState().design!;
  return {
    engine,
    store,
    c,
    i18n,
    settle,
    label,
    design,
    done: async () => {
      uninstall();
      await closeScratch(c);
    },
  };
}

const grid = () => document.querySelector<HTMLElement>('.k-el-grid')!;
const tiles = () => within(grid()).queryAllByRole('listitem');
const tile = (name: RegExp | string) => tiles().find((li) => within(li).queryByText(name))!;

describe('element library (LB-07, LB-08)', () => {
  it('browses categories, searches in Turkish, inserts on click (one colour when asked)', async () => {
    const t = await setup([], {}, 'tr');
    act(() => openLibrary(t.c, true));
    const panel = screen.getByRole('region', { name: 'Öğeler' });
    expect(tiles().length).toBeGreaterThanOrEqual(27);
    fireEvent.click(within(panel).getByRole('button', { name: 'Çerçeveler' }));
    expect(tiles()).toHaveLength(8);
    fireEvent.click(within(panel).getByRole('button', { name: 'Tümü' }));
    fireEvent.change(within(panel).getByRole('searchbox'), { target: { value: 'defne' } });
    await waitFor(() => expect(tiles()).toHaveLength(2));
    // click = insert at the view centre, one step, grouped and selected
    fireEvent.click(within(tile('Defne dalı')).getAllByRole('button')[0]);
    await t.settle();
    expect(t.label()).toBe('Defne dalı ekle');
    expect(t.design().objects).toHaveLength(getElement('kasnak.laurel-branch')!.objects.length);
    expect(t.store.getState().selection).toHaveLength(t.design().objects.length);
    // nothing found
    fireEvent.change(within(panel).getByRole('searchbox'), { target: { value: 'zzz' } });
    await waitFor(() => expect(within(panel).getByText('“zzz” ile eşleşen öğe yok.')).toBeTruthy());
    // one colour: the active thread
    fireEvent.change(within(panel).getByRole('searchbox'), { target: { value: '' } });
    fireEvent.click(within(panel).getByRole('switch', { name: 'Etkin ipliği kullan' }));
    expect(elementsStore(t.c).getState().mono).toBe(true);
    act(() => t.store.setState({ activeThread: 3 }));
    const before = t.design().objects.length;
    fireEvent.click(within(tile('Taç')).getAllByRole('button')[0]);
    await t.settle();
    expect(t.design().objects.slice(before).every((o) => o.thread === 3)).toBe(true);
    // My elements: explains how to add one
    fireEvent.click(within(panel).getByRole('button', { name: 'Öğelerim' }));
    expect(within(panel).getByText('Nesneleri seçip “Seçimi öğe olarak kaydet” ile burada saklayın.')).toBeTruthy();
    await t.done();
  });

  it('shows elements on keys, clears a key, and closes with Esc', async () => {
    const t = await setup();
    act(() => {
      openLibrary(t.c, true);
      assignKey(t.c, '4', 'kasnak.stars');
    });
    const panel = screen.getByRole('region', { name: 'Elements' });
    expect(within(tile('Stars')).getByText('Alt+4')).toBeTruthy();
    const keys = within(panel).getByText('Elements on keys').closest('details')!;
    expect(within(keys).getByText('Stars')).toBeTruthy();
    fireEvent.click(within(keys).getByRole('button', { name: 'Remove from Alt+4' }));
    expect(elementsStore(t.c).getState().keys['4']).toBeUndefined();
    // the tile menu inserts too
    fireEvent.keyDown(within(tile('Flower')).getByRole('button', { name: 'More for Flower' }), { key: 'Enter' });
    fireEvent.click(await screen.findByRole('menuitem', { name: 'Insert at the centre' }));
    await t.settle();
    expect(t.label()).toBe('Insert Flower');
    fireEvent.keyDown(within(panel).getByRole('searchbox'), { key: 'Escape' });
    expect(screen.queryByRole('region', { name: 'Elements' })).toBeNull();
    await t.done();
  });
});

describe('frame panel (AR-17)', () => {
  it('previews live, adds the frame as one step around the selection; Esc / Cancel drop the preview', async () => {
    const a = rect(0, 0, 30, 12, 'Name');
    const t = await setup([a, rect(60, 60, 70, 70, 'Far')]);
    t.c.select([a.id]);
    await t.settle();
    act(() => openFrame(t.c, 'oval'));
    await t.settle();
    const dlg = screen.getByRole('dialog', { name: 'Add frame' });
    expect(within(dlg).getByText('Around the selected object')).toBeTruthy();
    await waitFor(() => expect(t.store.getState().previewPattern).not.toBeNull());
    // another shape and gap, still previewing; Cancel restores
    fireEvent.click(within(dlg).getByRole('radio', { name: 'Shield' }));
    fireEvent.click(within(dlg).getByRole('button', { name: 'Cancel' }));
    await t.settle();
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(t.store.getState().previewPattern).toBeNull();
    expect(t.design().objects).toHaveLength(2);
    // again, and add it
    act(() => openFrame(t.c, 'rounded-badge'));
    await t.settle();
    const dlg2 = screen.getByRole('dialog', { name: 'Add frame' });
    const margin = within(dlg2).getByRole('spinbutton', { name: 'Gap' });
    fireEvent.change(margin, { target: { value: '6' } });
    fireEvent.keyDown(margin, { key: 'Enter' });
    fireEvent.click(within(dlg2).getByRole('radio', { name: 'Triple run' }));
    fireEvent.click(within(dlg2).getByRole('button', { name: 'Add frame' }));
    await t.settle();
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(t.label()).toBe('Add frame');
    const added = t.design().objects.slice(2);
    expect(added.map((o) => o.name)).toEqual(['Frame inner line', 'Frame']);
    expect(added.every((o) => o.stitch.type === 'run' && o.stitch.repeats === 3)).toBe(true);
    // gap kept: the frame is at least 6 mm away from the name's box
    const ys = added.flatMap((o) => (o.shape.type === 'path' ? o.shape.path.subpaths[0].nodes.map((n) => n.p.y) : []));
    expect(Math.min(...ys)).toBeLessThan(-5);
    expect(t.design().groups!.at(-1)!.members).toEqual(added.map((o) => o.id));
    // Esc closes a new panel and drops its preview
    act(() => openFrame(t.c, 'circle'));
    await t.settle();
    await waitFor(() => expect(t.store.getState().previewPattern).not.toBeNull());
    fireEvent.keyDown(window, { key: 'Escape' });
    await t.settle();
    expect(elementsStore(t.c).getState().panel).toBeNull();
    expect(t.store.getState().previewPattern).toBeNull();
    await t.done();
  });
});

describe('monogram designer (LT-20)', () => {
  it('builds a live monogram from the initials and adds it as one editable group; styles are saved', async () => {
    const t = await setup();
    act(() => openPanel(t.c, { kind: 'monogram', layout: 'classic' }));
    await t.settle();
    const dlg = screen.getByRole('dialog', { name: 'Monogram' });
    const initials = within(dlg).getByRole('textbox', { name: 'Initials' });
    fireEvent.change(initials, { target: { value: 'b d k x' } });
    expect((initials as HTMLInputElement).value).toBe('BDK');
    await t.settle();
    await waitFor(() => expect(t.store.getState().previewPattern).not.toBeNull());
    // frame and ornament choices
    fireEvent.change(within(dlg).getByRole('combobox', { name: 'Frame' }), { target: { value: 'circle' } });
    fireEvent.change(within(dlg).getByRole('combobox', { name: 'Ornament' }), { target: { value: '' } });
    // save the style
    fireEvent.click(within(dlg).getByRole('button', { name: 'Save as my style' }));
    const name = within(dlg).getByRole('textbox', { name: 'Style name' });
    fireEvent.change(name, { target: { value: 'Ring' } });
    fireEvent.submit(name.closest('form')!);
    expect(elementsStore(t.c).getState().styles.map((s) => s.name)).toEqual(['Ring']);
    expect(elementsStore(t.c).getState().styles[0].frame).toBe('circle');
    // add
    fireEvent.click(within(dlg).getByRole('button', { name: 'Add monogram' }));
    await t.settle();
    expect(t.label()).toBe('Add monogram');
    const texts = t.design().objects.filter((o) => o.shape.type === 'text');
    expect(texts.map((o) => (o.shape.type === 'text' ? o.shape.text : '')).sort()).toEqual(['B', 'D', 'K']);
    expect(t.design().objects.some((o) => o.name === 'Frame')).toBe(true);
    expect(t.design().groups!.at(-1)!.name).toBe('Monogram BDK');
    expect(screen.queryByRole('dialog')).toBeNull();
    // the style comes back as a chip; choosing a layout tile changes the layout
    act(() => openPanel(t.c, { kind: 'monogram', layout: 'circle' }));
    await t.settle();
    const dlg2 = screen.getByRole('dialog', { name: 'Monogram' });
    expect(within(dlg2).getByRole('radio', { name: 'Circle' }).getAttribute('aria-checked')).toBe('true');
    fireEvent.click(within(dlg2).getByRole('button', { name: 'Ring' }));
    expect(within(dlg2).getByRole('radio', { name: 'Classic three letters' }).getAttribute('aria-checked')).toBe('true');
    fireEvent.click(within(dlg2).getByRole('button', { name: 'Cancel' }));
    await t.settle();
    expect(t.store.getState().previewPattern).toBeNull();
    await t.done();
  });
});

describe('save selection as element', () => {
  it('saves to My elements and shows it in the library; rename', async () => {
    const a = rect(0, 0, 10, 10, 'Logo');
    const t = await setup([a]);
    t.c.select([a.id]);
    await t.settle();
    act(() => openPanel(t.c, { kind: 'save' }));
    const dlg = screen.getByRole('dialog', { name: 'Save as element' });
    expect((within(dlg).getByRole('textbox', { name: 'Name' }) as HTMLInputElement).value).toBe('Logo');
    fireEvent.change(within(dlg).getByRole('textbox', { name: 'Name' }), { target: { value: 'Club badge' } });
    fireEvent.click(within(dlg).getByRole('button', { name: 'Save' }));
    await t.settle();
    const st = elementsStore(t.c).getState();
    expect(st.mine.map((e) => e.name)).toEqual(['Club badge']);
    expect(st.open).toBe(true);
    expect(st.category).toBe('mine');
    expect(screen.getByRole('region', { name: 'Elements' })).toBeTruthy();
    expect(tiles()).toHaveLength(1);
    // rename
    act(() => openPanel(t.c, { kind: 'save', renameId: st.mine[0].id }));
    const ren = screen.getByRole('dialog', { name: 'Rename element' });
    fireEvent.change(within(ren).getByRole('textbox', { name: 'Name' }), { target: { value: 'Badge' } });
    fireEvent.click(within(ren).getByRole('button', { name: 'Save' }));
    expect(elementsStore(t.c).getState().mine[0].name).toBe('Badge');
    await t.done();
  });
});

describe('tool bar buttons, preview outline, embedded fonts', () => {
  it('the lettering group has Elements and Monogram designer buttons whose tooltips show the shortcuts', async () => {
    const t = await setup();
    cleanup();
    render(
      <I18nextProvider i18n={t.i18n}>
        <AppContext.Provider value={{ controller: t.c, store: t.store, engine: t.engine }}>
          <Tooltip.Provider delayDuration={0}>
            <ToolBar />
            <ElementsDock />
            <ElementsHost />
          </Tooltip.Provider>
        </AppContext.Provider>
      </I18nextProvider>,
    );
    const group = screen.getByRole('group', { name: 'Lettering' });
    const lib = within(group).getByRole('button', { name: 'Element library' });
    const mono = within(group).getByRole('button', { name: 'Monogram designer' });
    expect(lib.getAttribute('aria-keyshortcuts')).toBe('Alt+Shift+B');
    expect(mono.getAttribute('aria-keyshortcuts')).toBe('Alt+Shift+M');
    fireEvent.focus(lib);
    await waitFor(() => expect(screen.getAllByText('Alt+Shift+B').length).toBeGreaterThan(0));
    fireEvent.click(lib);
    expect(elementsStore(t.c).getState().open).toBe(true);
    expect(lib.getAttribute('aria-pressed')).toBe('true');
    expect(screen.getByRole('region', { name: 'Elements' })).toBeTruthy();
    fireEvent.click(mono);
    expect(elementsStore(t.c).getState().panel).toEqual({ kind: 'monogram', layout: 'classic' });
    await t.settle();
    expect(mono.getAttribute('aria-pressed')).toBe('true');
    fireEvent.click(mono);
    expect(elementsStore(t.c).getState().panel).toBeNull();
    await t.done();
  });

  it('a dashed box outlines the frame being previewed on the canvas overlay, gone when the panel closes', async () => {
    const a = rect(0, 0, 20, 10);
    const t = await setup([a]);
    const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
    document.body.appendChild(svg);
    const { container } = render(
      <AppContext.Provider value={{ controller: t.c, store: t.store, engine: t.engine }}>
        <svg>
          <ElementsLayer toScreen={(p) => ({ x: p.x * 2, y: p.y * 2 })} />
        </svg>
      </AppContext.Provider>,
    );
    act(() => openFrame(t.c, 'circle'));
    await t.settle();
    const box = elementsStore(t.c).getState().previewBox!;
    expect(box.min.x).toBeLessThan(0);
    expect(box.max.x).toBeGreaterThan(20);
    const r = container.querySelector('rect.k-el-preview-box')!;
    expect(Number(r.getAttribute('width'))).toBeCloseTo((box.max.x - box.min.x) * 2 + 6, 3);
    act(() => openPanel(t.c, null));
    await t.settle();
    expect(elementsStore(t.c).getState().previewBox).toBeNull();
    expect(container.querySelector('rect.k-el-preview-box')).toBeNull();
    svg.remove();
    await t.done();
  });

  it("offers the design's embedded fonts and my fonts (embedded when chosen) for the letters", async () => {
    const kasfont = (name: string) => btoa(JSON.stringify({ format: 'kasfont', name, min_height_mm: 6, max_height_mm: 60, chars: Array.from('ABCDEFGHIJKLMNOPQRSTUVWXYZ') }));
    const t = await setup();
    // a font already embedded in the design (used by a text object)
    const asset = await t.engine.putAsset!(Uint8Array.from(atob(kasfont('House')), (ch) => ch.charCodeAt(0)), 'House.kasfont');
    const textObj: KObject = {
      ...rect(0, 0, 1, 1),
      shape: { type: 'text', text: 'Hi', font: { source: 'embedded', asset }, height_mm: 10, letter_spacing: 0, line_spacing: 1.3, baseline: { type: 'straight' }, align: 'center', glyph_stitch: 'auto', weight: 1, angle_deg: null },
      stitch: { type: 'satin', spacing: 0.4, pull_comp: 0.2, pull_comp_percent: 0, short_stitches: true, split_width: 7, width: 3, centre_line: false, angle_deg: null },
    };
    await t.c.addObjects([textObj], 'k:cmd.add');
    act(() =>
      t.store.setState({
        lettering: { ...t.store.getState().lettering, myFonts: [{ id: 'f1', name: 'Club Script', data: kasfont('Club Script'), size: 10, notes: [], source: 'club.ttf', created: '2026-01-01' }] },
      }),
    );
    await t.settle();
    act(() => openPanel(t.c, { kind: 'monogram', layout: 'single' }));
    await t.settle();
    const dlg = screen.getByRole('dialog', { name: 'Monogram' });
    const select = within(dlg).getByRole('combobox', { name: 'Font' }) as HTMLSelectElement;
    const groups = [...select.querySelectorAll('optgroup')].map((g) => g.label);
    expect(groups.slice(0, 3)).toEqual(['In this design', 'My fonts', 'Kasnak fonts']);
    expect(within(select).getByRole('option', { name: 'Club Script' })).toBeTruthy();
    // the design's own font
    fireEvent.change(select, { target: { value: `e:${asset}` } });
    await t.settle();
    fireEvent.click(within(dlg).getByRole('button', { name: 'Add monogram' }));
    await t.settle();
    const letter = t.design().objects.filter((o) => o.shape.type === 'text').at(-1)!;
    expect(letter.shape.type === 'text' && letter.shape.font).toEqual({ source: 'embedded', asset });
    // a my font is embedded when chosen
    act(() => openPanel(t.c, { kind: 'monogram', layout: 'single' }));
    await t.settle();
    const dlg2 = screen.getByRole('dialog', { name: 'Monogram' });
    fireEvent.change(within(dlg2).getByRole('combobox', { name: 'Font' }), { target: { value: 'm:f1' } });
    await t.settle();
    await waitFor(() => expect((within(dlg2).getByRole('combobox', { name: 'Font' }) as HTMLSelectElement).value).toMatch(/^e:/));
    fireEvent.click(within(dlg2).getByRole('button', { name: 'Add monogram' }));
    await t.settle();
    const mine = t.design().objects.filter((o) => o.shape.type === 'text').at(-1)!;
    expect(mine.shape.type === 'text' && mine.shape.font.source).toBe('embedded');
    expect(mine.shape.type === 'text' && mine.shape.font.source === 'embedded' && mine.shape.font.asset).not.toBe(asset);
    await t.done();
  });
});
