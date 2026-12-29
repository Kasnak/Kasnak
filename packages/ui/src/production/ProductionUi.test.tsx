// ui-production (K3) components against the mock engine: colourway strip and colourway-aware
// palette, thread tools, thread usage, export dialog (export set, colourway, Why?), Print / PDF,
// vector export, charts and conversion, needle map, shopping list, recent exports.

import { afterEach, describe, expect, it } from 'vitest';
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { I18nextProvider } from 'react-i18next';
import * as Tooltip from '@radix-ui/react-tooltip';
import { defaultStitch, type Design, type KObject } from '@kasnak/engine-api';
import { AppContext } from '../app/context';
import { createI18n } from '../i18n';
import { createMockEngine, type MockEngineOptions } from '../testing/mockEngine';
import { Controller, SETTINGS } from '../store/controller';
import { createAppStore, type DialogState } from '../store/store';
import { makePathObject } from '../lib/objects';
import { rectanglePath } from '../lib/shapes';
import { PropertiesPanel } from '../components/panels/PropertiesPanel';
import { DialogHost } from '../components/dialogs/DialogHost';
import { StatusBar } from '../components/shell/StatusBar';
import { installProduction, loadProductionPrefs } from './install';
import { addColorway, setColorwayThread } from './colorways';
import { PROD_SETTINGS } from './state';

afterEach(cleanup);

const square = (x = 0, thread = 0, name = `Square ${x}`): KObject => makePathObject(rectanglePath({ x, y: 0 }, { x: x + 20, y: 20 }), thread, name);

async function setup(objects: KObject[] = [square(0, 0), square(30, 1), square(60, 0)], opts: MockEngineOptions = {}, dialog?: DialogState) {
  const base = createMockEngine().mock.getDesign();
  const design: Design = { ...base, objects };
  const engine = createMockEngine({ ...opts, design, settings: { [SETTINGS.firstRun]: true, ...(opts.settings ?? {}) } });
  const store = createAppStore();
  const i18n = createI18n('en');
  const c = new Controller(engine, store, i18n);
  installProduction(c);
  await c.init();
  await c.settled();
  await loadProductionPrefs(c);
  if (dialog) c.openDialog(dialog);
  render(
    <I18nextProvider i18n={i18n}>
      <AppContext.Provider value={{ controller: c, store, engine }}>
        <Tooltip.Provider>
          <PropertiesPanel />
          <StatusBar />
          <DialogHost />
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
  return { engine, store, c, settle, d: () => engine.mock.getDesign() };
}

describe('colourway strip and palette (CO-08)', () => {
  it('adds, shows and edits a colourway from the palette; the main palette stays', async () => {
    const { c, store, d, settle } = await setup();
    const strip = screen.getByRole('group', { name: 'Colourways' });
    fireEvent.click(within(strip).getByRole('button', { name: /Add/ }));
    await settle();
    const chips = within(strip).getByRole('radiogroup', { name: 'Colourways' });
    expect(within(chips).getByRole('radio', { name: /Colourway 1/ }).getAttribute('aria-checked')).toBe('true');
    expect(screen.getByRole('status').textContent).toMatch(/Showing “Colourway 1”/);
    // Pick a chart thread for slot 1 through the normal matching popover.
    await act(async () => {
      await setColorwayThread(c, 0, 0, { color: '#123456', name: 'Deep', code: '9' });
    });
    await settle();
    expect(d().palette[0].color).toBe('#1b1b1b');
    expect(screen.getByText(/changed in this colourway/)).toBeTruthy();
    // The thread name field edits the colourway, not the palette.
    const name = screen.getByRole('textbox', { name: 'Thread name, Deep' });
    fireEvent.change(name, { target: { value: 'Deep sea' } });
    fireEvent.blur(name);
    await settle();
    expect(d().colorways![0].threads[0]).toMatchObject({ name: 'Deep sea' });
    expect(d().palette[0].name).toBe('Black');
    // Back to main by keyboard (arrow left on the chip).
    fireEvent.keyDown(within(chips).getByRole('radio', { name: /Colourway 1/ }), { key: 'ArrowLeft' });
    await settle();
    expect(store.getState().productionDoc.colorway).toBeNull();
    c.dispose();
  });

  it('renames with F2 and sets the fabric colour of the version shown', async () => {
    const { c, d, settle } = await setup();
    await act(async () => {
      await addColorway(c);
    });
    await settle();
    const chip = screen.getByRole('radio', { name: /Colourway 1/ });
    fireEvent.keyDown(chip, { key: 'F2' });
    const field = screen.getByRole('textbox', { name: 'Rename' });
    fireEvent.change(field, { target: { value: 'Summer' } });
    fireEvent.keyDown(field, { key: 'Enter' });
    await settle();
    expect(d().colorways![0].name).toBe('Summer');
    fireEvent.click(within(screen.getByRole('radiogroup', { name: 'Fabric of this colourway' })).getByRole('radio', { name: 'Black' }));
    await settle();
    expect(d().colorways![0].fabric_color).toBe('#26282c');
    expect(d().settings.fabric_color ?? null).toBeNull();
    c.dispose();
  });
});

describe('thread tools (CO-10, CO-11, CO-12)', () => {
  it('splits a thread from its menu and shuffles colours', async () => {
    const { c, d, settle } = await setup();
    fireEvent.click(screen.getByRole('button', { name: 'More for Black' }));
    fireEvent.click(await screen.findByRole('button', { name: /Split this thread/ }));
    const apply = await screen.findByRole('button', { name: /Split \(1 object\)/ });
    fireEvent.click(apply);
    await settle();
    expect(d().palette).toHaveLength(11);
    expect(d().objects.map((o) => o.thread)).toEqual([0, 2, 1]);
    const before = d().palette.map((t) => t.color);
    fireEvent.click(screen.getByRole('button', { name: /Shuffle/ }));
    await settle();
    expect(d().palette.map((t) => t.color)).not.toEqual(before);
    c.dispose();
  });

  it('shows colour harmonies from the design’s chart and adds a thread', async () => {
    const { c, d, settle } = await setup();
    await act(async () => {
      await c.setSettings({ thread_chart: 'mock-basic' });
    });
    await settle();
    fireEvent.click(screen.getByRole('button', { name: 'More for Red' }));
    fireEvent.click(await screen.findByRole('button', { name: /Matching colours/ }));
    expect(await screen.findByText(/Matching threads in Mock basic/)).toBeTruthy();
    const add = screen.getAllByRole('button', { name: /^Add Mock .* to the palette$/ });
    expect(add.length).toBeGreaterThan(2);
    fireEvent.click(add[0]);
    await settle();
    expect(d().palette).toHaveLength(11);
    expect(d().palette[10].brand).toBe('Mock');
    c.dispose();
  });
});

describe('thread usage in the Design panel (CO-13)', () => {
  it('lists metres and cones per thread and opens the shopping list', async () => {
    const { c, store } = await setup();
    fireEvent.click(screen.getByRole('button', { name: 'Thread usage' })); // ui-fixes (owner report 2026-10-26): a fold-away group
    const table = screen.getByRole('table');
    const rows = within(table).getAllByRole('row');
    expect(rows.length).toBe(4); // head, 2 threads, total
    expect(within(table).getByRole('rowheader', { name: /Black/ })).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: /Shopping list/ }));
    expect(store.getState().dialog).toMatchObject({ kind: 'production', view: { id: 'shopping' } });
    const qty = await screen.findByRole('spinbutton', { name: 'Pieces to sew' });
    fireEvent.change(qty, { target: { value: '500' } });
    fireEvent.keyDown(qty, { key: 'Enter' });
    await waitFor(() => expect(store.getState().production.usagePrefs.quantity).toBe(500));
    expect(screen.getByText(/For 500 pieces with 10 % extra/)).toBeTruthy();
    c.dispose();
  });
});

describe('export dialog (OU-08, CO-08, HL-02)', () => {
  it('exports the chosen colourway with the remembered set in one step', async () => {
    const { c, engine, settle } = await setup(undefined, {}, undefined);
    await act(async () => {
      await addColorway(c);
    });
    await settle();
    act(() => c.openDialog({ kind: 'export' }));
    const dialog = await screen.findByRole('dialog');
    expect((within(dialog).getByRole('combobox', { name: 'Colourway' }) as HTMLSelectElement).value).toBe('0');
    fireEvent.click(within(dialog).getByRole('switch', { name: 'Worksheet (PDF)' }));
    fireEvent.click(within(dialog).getByRole('switch', { name: 'Picture (PNG)' }));
    fireEvent.click(within(dialog).getByRole('button', { name: /Export as VP3/ }));
    await waitFor(() => expect(engine.mock.written).toHaveLength(2));
    expect(engine.mock.exports.at(-1)).toEqual({ format: 'vp3', options: { colorway: 0 } });
    expect(engine.mock.settings.get(PROD_SETTINGS.exportSets)).toEqual({ 'generic-vp3': { formats: ['vp3'], worksheet: true, png: true } });
    c.dispose();
  });

  const formatList = (dialog: HTMLElement) => within(within(dialog).getByRole('group', { name: 'Format' }));
  const box = (dialog: HTMLElement, ext: string) => formatList(dialog).getByRole('checkbox', { name: new RegExp(`^\\.${ext}`) }) as HTMLInputElement;

  it('ticks several formats (All toggle, button label), writes them into one folder and remembers them', async () => {
    const { c, engine } = await setup(undefined, { pickFolder: 'D:\\Out' }, { kind: 'export' });
    const dialog = await screen.findByRole('dialog');
    const all = formatList(dialog).getByRole('checkbox', { name: 'All formats' }) as HTMLInputElement;
    const boxes = () => formatList(dialog).getAllByRole('checkbox') as HTMLInputElement[];
    expect(box(dialog, 'vp3').checked).toBe(true);
    expect(all.checked).toBe(false);
    expect(all.indeterminate).toBe(true);
    within(dialog).getByRole('button', { name: 'Export as VP3' });
    fireEvent.click(box(dialog, 'dst'));
    within(dialog).getByRole('button', { name: 'Export 2 formats' });
    expect(within(dialog).getByText(/one folder for all the files/)).toBeTruthy();
    fireEvent.click(all);
    expect(boxes().every((b) => b.checked)).toBe(true);
    within(dialog).getByRole('button', { name: 'Export 6 formats' });
    fireEvent.click(all);
    expect(boxes().some((b) => b.checked)).toBe(false);
    expect((within(dialog).getByRole('button', { name: 'Export as VP3' }) as HTMLButtonElement).disabled).toBe(true);
    fireEvent.click(box(dialog, 'pes'));
    fireEvent.click(box(dialog, 'vp3'));
    fireEvent.click(within(dialog).getByRole('button', { name: 'Export 2 formats' }));
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    expect(engine.mock.calls.filter((k) => k === 'host.pickFolder')).toHaveLength(1);
    expect(engine.mock.written.map((w) => w.path)).toEqual([expect.stringMatching(/^D:\\Out\\.+\.vp3$/), expect.stringMatching(/^D:\\Out\\.+\.pes$/)]);
    expect(engine.mock.settings.get(PROD_SETTINGS.exportSets)).toEqual({ 'generic-vp3': { formats: ['vp3', 'pes'], worksheet: false, png: false } });
    // opened again: the remembered formats are ticked
    act(() => c.openDialog({ kind: 'export' }));
    const again = await screen.findByRole('dialog');
    expect(box(again, 'pes').checked).toBe(true);
    within(again).getByRole('button', { name: 'Export 2 formats' });
    c.dispose();
  });

  it('warns on the row of a format that cannot hold the design; lists what failed and why', async () => {
    const { c, engine, store } = await setup(undefined, { pickFolder: 'D:\\Out' });
    act(() => store.setState({ stats: { ...store.getState().stats!, thread_count: 300 } }));
    act(() => c.openDialog({ kind: 'export' }));
    const dialog = await screen.findByRole('dialog');
    expect(box(dialog, 'pes').closest('label')!.textContent).toContain('PES holds at most 255 colour blocks; this design has 300.');
    expect(box(dialog, 'vp3').closest('label')!.textContent).not.toContain('at most');
    const exportMachine = engine.exportMachine;
    engine.exportMachine = (f, o) => (f === 'pes' ? Promise.reject(new Error('PES/PEC stores at most 255 colors')) : exportMachine(f, o));
    fireEvent.click(box(dialog, 'pes'));
    fireEvent.click(within(dialog).getByRole('button', { name: 'Export 2 formats' }));
    const alert = await within(dialog).findByRole('alert');
    expect(alert.textContent).toMatch(/Saved: .+\.vp3/);
    expect(alert.textContent).toMatch(/Not saved:.+\.pes: PES\/PEC stores at most 255 colors/);
    expect(engine.mock.written).toHaveLength(1);
    c.dispose();
  });

  it('web: several formats download one by one, with a note', async () => {
    const { c, engine } = await setup(undefined, { platform: 'web' }, { kind: 'export' });
    const dialog = await screen.findByRole('dialog');
    fireEvent.click(box(dialog, 'dst'));
    expect(within(dialog).getByText(/Each file downloads on its own/)).toBeTruthy();
    fireEvent.click(within(dialog).getByRole('button', { name: 'Export 2 formats' }));
    await waitFor(() => expect(engine.mock.saved.map((s) => s.name.split('.').pop())).toEqual(['vp3', 'dst']));
    c.dispose();
  });

  it('explains warnings with Why?', async () => {
    const huge = makePathObject(rectanglePath({ x: -200, y: -10 }, { x: 200, y: 10 }), 0, 'Huge');
    const { c } = await setup([huge], {}, { kind: 'export' });
    const dialog = await screen.findByRole('dialog');
    fireEvent.click(within(dialog).getAllByRole('button', { name: /^Why:/ })[0]);
    expect(await screen.findByText(/cannot reach stitches outside its sewing field/)).toBeTruthy();
    c.dispose();
  });

  it('the status bar offers Why? on each warning', async () => {
    const huge = makePathObject(rectanglePath({ x: -200, y: -10 }, { x: 200, y: 10 }), 0, 'Huge');
    const { c } = await setup([huge]);
    fireEvent.click(screen.getByRole('button', { name: /problem|warning/i }));
    expect((await screen.findAllByRole('button', { name: /^Why:/ })).length).toBeGreaterThan(0);
    c.dispose();
  });
});

describe('Print / PDF (OU-04…07)', () => {
  it('makes and saves each report kind with the chosen sections and company', async () => {
    const { c, engine } = await setup(undefined, { settings: { [PROD_SETTINGS.report]: { company: 'Atelier Ece' } } }, { kind: 'production', view: { id: 'report' } });
    const dialog = await screen.findByRole('dialog', { name: 'Print / PDF' });
    fireEvent.click(within(dialog).getByRole('checkbox', { name: 'Sewing order' }));
    fireEvent.click(within(dialog).getByRole('button', { name: /Save PDF/ }));
    await waitFor(() => expect(engine.mock.saved.at(-1)?.name).toMatch(/-worksheet\.pdf$/));
    expect(engine.mock.reports.at(-1)).toMatchObject({ kind: 'worksheet', company: 'Atelier Ece', sections: { sequence: false, colors: true } });
    c.dispose();
  });

  it('approval and placement prints', async () => {
    const { c, engine } = await setup(undefined, {}, { kind: 'production', view: { id: 'report', kind: 'approval' } });
    const dialog = await screen.findByRole('dialog', { name: 'Print / PDF' });
    expect(within(dialog).getByRole('radio', { name: /Approval sheet/ }).getAttribute('aria-checked')).toBe('true');
    fireEvent.change(within(dialog).getByRole('textbox', { name: 'Customer' }), { target: { value: 'Ayşe' } });
    fireEvent.click(within(dialog).getByRole('button', { name: /Save PDF/ }));
    await waitFor(() => expect(engine.mock.reports.at(-1)).toMatchObject({ kind: 'approval', customer: 'Ayşe' }));
    c.dispose();
  });

  it('shows no preview where the page cannot show a PDF (Android)', async () => {
    const can = Object.getOwnPropertyDescriptor(navigator, 'pdfViewerEnabled');
    for (const value of [true, false]) {
      Object.defineProperty(navigator, 'pdfViewerEnabled', { value, configurable: true });
      const { c } = await setup(undefined, {}, { kind: 'production', view: { id: 'report' } });
      const dialog = await screen.findByRole('dialog', { name: 'Print / PDF' });
      expect(!!dialog.querySelector('.k-prod-report-preview')).toBe(value);
      expect((within(dialog).getByRole('button', { name: /Save PDF/ }) as HTMLButtonElement).disabled).toBe(false);
      c.dispose();
      cleanup();
    }
    if (can) Object.defineProperty(navigator, 'pdfViewerEnabled', can);
    else delete (navigator as { pdfViewerEnabled?: boolean }).pdfViewerEnabled;
  });

  it('explains when the engine cannot make PDFs', async () => {
    const { c } = await setup(undefined, { report: false }, { kind: 'production', view: { id: 'report' } });
    const dialog = await screen.findByRole('dialog', { name: 'Print / PDF' });
    expect(within(dialog).getByText(/newer Kasnak engine/)).toBeTruthy();
    expect((within(dialog).getByRole('button', { name: /Save PDF/ }) as HTMLButtonElement).disabled).toBe(true);
    c.dispose();
  });
});

describe('vector export (OU-11, AP-05)', () => {
  it('appliqué pieces are offered only with appliqué; mirrored DXF is saved', async () => {
    const patch = makePathObject(rectanglePath({ x: 0, y: 0 }, { x: 10, y: 10 }), 0, 'Patch', defaultStitch('applique'));
    const { c, engine } = await setup([square(), patch], {}, { kind: 'production', view: { id: 'vector', content: 'applique_pieces' } });
    const dialog = await screen.findByRole('dialog', { name: 'Export outlines' });
    expect(within(dialog).getByRole('radio', { name: /Appliqué pieces/ }).getAttribute('aria-checked')).toBe('true');
    // Live SVG preview of exactly what will be written.
    expect(await within(dialog).findByRole('img', { name: 'Preview of the export' })).toBeTruthy();
    expect(engine.mock.vectorExports.some((v) => v.format === 'svg' && v.content === 'applique_pieces')).toBe(true);
    fireEvent.click(within(dialog).getByRole('switch', { name: 'Mirror' }));
    fireEvent.click(within(dialog).getByRole('button', { name: /Save DXF/ }));
    await waitFor(() => expect(engine.mock.saved.at(-1)?.name).toMatch(/cut-pieces-mirrored\.dxf$/));
    c.dispose();
  });
});

describe('thread charts (CO-05, CO-06)', () => {
  it('shows the rows an import could not read', async () => {
    const { c, engine } = await setup(undefined, {}, { kind: 'production', view: { id: 'charts', tab: 'mine' } });
    engine.mock.nextOpenFile = { name: 'Odd.csv', bytes: new TextEncoder().encode('code,name,hex\n10,Rose,#ff66aa\n11,Moss,green-ish\n') };
    fireEvent.click(await screen.findByRole('button', { name: /Import chart/ }));
    expect(await screen.findByText(/1 row of “Odd” could not be read/)).toBeTruthy();
    expect(screen.getByText('line 3: 11,Moss,green-ish')).toBeTruthy();
    c.dispose();
  });

  it('imports a CSV chart into My charts', async () => {
    const { c, engine, store } = await setup(undefined, {}, { kind: 'production', view: { id: 'charts', tab: 'mine' } });
    engine.mock.nextOpenFile = { name: 'Shop.csv', bytes: new TextEncoder().encode('code,name,hex\n10,Rose,#ff66aa\n11,Moss,#55743a\n') };
    fireEvent.click(await screen.findByRole('button', { name: /Import chart/ }));
    await waitFor(() => expect(store.getState().production.userCharts.map((ch) => ch.name)).toEqual(['Shop']));
    expect(screen.getByText(/2 threads/)).toBeTruthy();
    expect(engine.mock.userCharts().map((ch) => ch.name)).toEqual(['Shop']);
    c.dispose();
  });

  it('converts the design’s threads to another chart as a new colourway', async () => {
    const { c, d, store } = await setup(undefined, {}, { kind: 'production', view: { id: 'charts', tab: 'convert' } });
    const dialog = await screen.findByRole('dialog', { name: 'Thread charts' });
    expect(within(dialog).getByRole('tab', { name: 'Conversion table' }).getAttribute('aria-selected')).toBe('true');
    const rows = within(dialog).getAllByRole('row');
    expect(rows.length).toBe(3); // head + 2 used threads
    fireEvent.click(within(dialog).getByRole('button', { name: /Make a Mock basic colourway/ }));
    await waitFor(() => expect(d().colorways?.[0]?.name).toBe('Mock basic'));
    expect(d().colorways![0].threads.filter(Boolean).every((t) => t!.brand === 'Mock')).toBe(true);
    expect(store.getState().productionDoc.colorway).toBe(0);
    c.dispose();
  });
});

describe('needle map (CO-14)', () => {
  it('suggests needles for a multi-needle machine and applies them as one step', async () => {
    const { c, d, store, settle } = await setup();
    await act(async () => {
      await c.setMachine('generic-dst');
    });
    await settle();
    expect(screen.getByText(/Needles: none chosen yet for 2 threads/)).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: /Needle map/ }));
    const dialog = await screen.findByRole('dialog', { name: 'Needle map' });
    expect(within(dialog).getAllByRole('listitem')).toHaveLength(12);
    fireEvent.click(within(dialog).getByRole('button', { name: 'Apply' }));
    await settle();
    expect(d().settings.needles).toEqual([1, 2]);
    expect(store.getState().production.needleLoads['generic-dst'].slice(0, 2).map((t) => t?.name)).toEqual(['Black', 'White']);
    expect(screen.getByText(/Needles: 2 of 2 threads · 0 to thread/)).toBeTruthy();
    c.dispose();
  });
});

describe('recent exports (OU-14)', () => {
  it('lists exports and shows them in the folder', async () => {
    const { c, engine } = await setup();
    await act(async () => {
      await c.exportMachine('vp3', 'Badge.vp3');
      c.openDialog({ kind: 'production', view: { id: 'history' } });
    });
    const dialog = await screen.findByRole('dialog', { name: 'Recent exports' });
    expect(within(dialog).getByText('Badge.vp3')).toBeTruthy();
    fireEvent.click(within(dialog).getByRole('button', { name: /Show in folder/ }));
    await waitFor(() => expect(engine.mock.revealed).toEqual(['C:/Mock/Badge.vp3']));
    c.dispose();
  });
});
