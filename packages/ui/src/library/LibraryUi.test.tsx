// ui-library (K3) — component tests against the mock engine and a fake desktop library:
// library view (LB-01/02), batch conversion (LB-03), contact sheet (LB-04), CSV (LB-05), drag to
// insert, import options (IO-07), PDF / AI import (IO-02), USB stick (MC-05), share (OU-12),
// templates (LB-11) and the library backup (LB-09).

import { afterEach, describe, expect, it } from 'vitest';
import { act, cleanup, createEvent, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import type { Design, LibraryEntry } from '@kasnak/engine-api';
import { KasnakApp } from '../KasnakApp';
import { createMockEngine, type MockEngineOptions } from '../testing/mockEngine';
import { SETTINGS } from '../store/controller';
import { makePathObject } from '../lib/objects';
import { rectanglePath } from '../lib/shapes';
import { attachDesktopServices, createFakeLibrary, fakeEntries, fakeEntry } from './fakeLibrary';
import { LIBRARY_DRAG_TYPE } from './install';
import { IMPORT_PREFS_SETTING, KEEP_AS_IS } from './importOptions';

afterEach(cleanup);

function design(name = 'Badge'): Design {
  const d = createMockEngine().mock.getDesign();
  d.meta.name = name;
  d.objects = [makePathObject(rectanglePath({ x: -10, y: -10 }, { x: 10, y: 10 }), 2, 'Red square')];
  return d;
}

const ASKED = { [IMPORT_PREFS_SETTING]: { asked: true, options: KEEP_AS_IS } };

async function renderApp(
  opts: { entries?: LibraryEntry[]; settings?: Record<string, unknown>; drives?: { path: string; label: string }[]; library?: boolean; engine?: MockEngineOptions } = {},
) {
  const engine = createMockEngine({ settings: { [SETTINGS.firstRun]: true, ...opts.settings }, ...opts.engine });
  const lib = opts.library === false ? null : createFakeLibrary({ entries: opts.entries ?? fakeEntries(40) });
  const host = attachDesktopServices(engine, lib, opts.drives ?? []);
  const utils = render(<KasnakApp engine={engine} />);
  await waitFor(() => expect(document.querySelector('.k-properties .k-panel-scroll')).not.toBeNull());
  return { engine, lib: lib!, host, ...utils };
}

const press = (key: string, init: KeyboardEventInit = {}) => fireEvent.keyDown(window, { key, ...init });
const tabs = () => within(screen.getByRole('tablist', { name: 'Open designs' })).getAllByRole('tab');

async function openLibrary() {
  fireEvent.click(screen.getByRole('button', { name: 'Library' }));
  const pane = await screen.findByRole('region', { name: 'Design library' });
  const list = await within(pane).findByRole('listbox', { name: 'Designs' });
  return { pane, list };
}

describe('design library view (LB-01, LB-02)', () => {
  it('opens beside the canvas, shows a virtualised grid, searches and filters', async () => {
    const entries = fakeEntries(2000);
    entries[0] = fakeEntry('C:\\Designs\\Çiçek bahçesi.pes', { width_mm: 90, height_mm: 80, color_count: 2 });
    const { lib } = await renderApp({ entries });
    const { pane, list } = await openLibrary();
    expect(pane.dataset.mode).toBe('side');
    expect(lib.fake.calls).toEqual(['folders', 'recent', 'scan']);
    await waitFor(() => expect(within(pane).getByText('2,000 designs')).toBeTruthy());
    // only the tiles on screen are in the DOM
    const shown = within(list).getAllByRole('option');
    expect(shown.length).toBeGreaterThan(3);
    expect(shown.length).toBeLessThan(60);
    expect(shown[0].getAttribute('aria-setsize')).toBe('2000');
    // thumbnails are asked for the visible tiles only
    await waitFor(() => expect(lib.fake.thumbnails.length).toBeGreaterThan(0));
    expect(lib.fake.thumbnails.length).toBeLessThanOrEqual(shown.length);
    // accent-insensitive search
    fireEvent.change(within(pane).getByRole('searchbox', { name: 'Search designs' }), { target: { value: 'cicek' } });
    await waitFor(() => expect(within(list).getAllByRole('option')).toHaveLength(1));
    expect(within(pane).getByText('1 of 2,000')).toBeTruthy();
    fireEvent.change(within(pane).getByRole('searchbox', { name: 'Search designs' }), { target: { value: '' } });
    // filter: one format
    fireEvent.click(within(pane).getByRole('button', { name: 'Filters' }));
    const pop = await screen.findByRole('dialog');
    fireEvent.click(within(pop).getByRole('button', { name: /^DST/ }));
    await waitFor(() => expect(within(pane).getByText(/of 2,000/)).toBeTruthy());
    const chip = within(pane).getByRole('group', { name: 'Active filters' });
    expect(within(chip).getByText('DST')).toBeTruthy();
    for (const o of within(list).getAllByRole('option')) expect(o.getAttribute('aria-label')).toContain('DST');
    fireEvent.click(within(chip).getByRole('button', { name: 'Remove the filter “DST”' }));
    await waitFor(() => expect(within(pane).getByText('2,000 designs')).toBeTruthy());
    // full view and back; close
    fireEvent.click(within(pane).getByRole('button', { name: 'Full view' }));
    await waitFor(() => expect(screen.getByRole('region', { name: 'Design library' }).dataset.mode).toBe('full'));
    fireEvent.click(screen.getByRole('button', { name: 'Close the library' }));
    await waitFor(() => expect(screen.queryByRole('region', { name: 'Design library' })).toBeNull());
    // reopens in the last mode, without scanning again
    fireEvent.click(screen.getByRole('button', { name: 'Library' }));
    await waitFor(() => expect(screen.getByRole('region', { name: 'Design library' }).dataset.mode).toBe('full'));
    expect(lib.fake.calls.filter((c) => c === 'scan')).toHaveLength(1);
  });

  it('is not offered without a host library (web)', async () => {
    await renderApp({ library: false, engine: { platform: 'web' } });
    expect(screen.queryByRole('button', { name: 'Library' })).toBeNull();
    press('l', { ctrlKey: true, shiftKey: true });
    expect(screen.queryByRole('region', { name: 'Design library' })).toBeNull();
  });

  it('asks for a folder when there is none', async () => {
    const { lib } = await renderApp({ entries: [] });
    lib.fake.folders = [];
    const pane = (await (async () => {
      fireEvent.click(screen.getByRole('button', { name: 'Library' }));
      return screen.findByRole('region', { name: 'Design library' });
    })()) as HTMLElement;
    await within(pane).findByText('All your designs in one place');
    lib.fake.nextFolder = 'D:\\Stick';
    lib.fake.entries = [fakeEntry('D:\\Stick\\Rose.pes')];
    fireEvent.click(within(pane).getByRole('button', { name: 'Add a folder…' }));
    await within(pane).findByRole('option', { name: /Rose/ });
    expect(lib.fake.calls).toContain('scan:D:\\Stick');
  });

  it('selects with click, Ctrl and Shift, keeps keys in the library, opens with Enter in tabs', async () => {
    const entries = ['A', 'B', 'C', 'D'].map((n) => fakeEntry(`C:\\Designs\\${n}.pes`));
    // listed by name (the default sort is the newest first)
    const { lib } = await renderApp({ entries, settings: { ...ASKED, 'ui.library': { sort: 'name', desc: false } } });
    const { pane, list } = await openLibrary();
    const opt = (n: string) => within(list).getByRole('option', { name: new RegExp(`^${n},`) });
    fireEvent.click(opt('A'));
    fireEvent.click(opt('C'), { ctrlKey: true });
    expect(opt('A').getAttribute('aria-selected')).toBe('true');
    expect(opt('B').getAttribute('aria-selected')).toBe('false');
    fireEvent.click(opt('D'), { shiftKey: true });
    expect(['A', 'B', 'C', 'D'].map((n) => opt(n).getAttribute('aria-selected'))).toEqual(['false', 'false', 'true', 'true']);
    expect(within(pane).getByText('2 selected')).toBeTruthy();
    // single keys stay in the library: "r" does not pick the rectangle tool
    fireEvent.keyDown(list, { key: 'r' });
    expect(document.querySelector('[data-tool="rect"]')?.getAttribute('aria-pressed')).toBe('false');
    // arrows move, Shift extends, Ctrl+A selects all
    fireEvent.keyDown(list, { key: 'a', ctrlKey: true });
    expect(within(pane).getByText('4 selected')).toBeTruthy();
    fireEvent.keyDown(list, { key: 'Escape' });
    expect(within(pane).queryByText(/selected$/)).toBeNull();
    fireEvent.click(opt('B'));
    fireEvent.keyDown(list, { key: 'ArrowRight', shiftKey: true });
    expect(within(pane).getByText('2 selected')).toBeTruthy();
    // Enter opens both, each in a tab (the empty Untitled tab is reused)
    fireEvent.keyDown(list, { key: 'Enter' });
    await waitFor(() => expect(tabs().map((t) => t.textContent)).toEqual(['B', 'C']));
    expect(lib.fake.calls).toEqual(expect.arrayContaining(['open:C:\\Designs\\B.pes', 'open:C:\\Designs\\C.pes']));
    // double-click opens one more
    fireEvent.doubleClick(opt('D'));
    await waitFor(() => expect(tabs()).toHaveLength(3));
  });
});

describe('batch conversion, contact sheet, CSV (LB-03 … LB-05)', () => {
  it('converts the selection with the chosen format and destination; shows results and errors', async () => {
    const entries = ['Rose', 'Leaf', 'Star'].map((n) => fakeEntry(`C:\\Designs\\${n}.pes`));
    const { lib } = await renderApp({ entries, drives: [{ path: 'E:\\', label: 'STICK' }] });
    lib.fake.failConvert.add('C:\\Designs\\Leaf.pes');
    const { pane, list } = await openLibrary();
    fireEvent.keyDown(list, { key: 'a', ctrlKey: true });
    fireEvent.click(within(pane).getByRole('button', { name: 'Convert…' }));
    const dlg = await screen.findByRole('dialog', { name: 'Convert 3 designs' });
    fireEvent.change(within(dlg).getByRole('combobox', { name: 'Format' }), { target: { value: 'dst' } });
    await waitFor(() => expect(within(dlg).getByRole('option', { name: 'STICK (E:\\)' })).toBeTruthy());
    fireEvent.change(within(dlg).getByRole('combobox', { name: 'Save to' }), { target: { value: 'drive:E:\\' } });
    fireEvent.change(within(dlg).getByRole('textbox', { name: 'Folder on the stick' }), { target: { value: 'Embroidery' } });
    fireEvent.click(within(dlg).getByRole('button', { name: 'Convert 3 to DST' }));
    await within(dlg).findByText('2 converted · 1 failed');
    expect(lib.fake.converted[0]).toMatchObject({ format: 'dst', options: { outDir: 'E:\\Embroidery' } });
    expect([...lib.fake.converted[0].paths].sort()).toEqual(entries.map((e) => e.path).sort());
    expect(within(dlg).getByText('The file is damaged.')).toBeTruthy();
    fireEvent.click(within(dlg).getByRole('button', { name: 'Show Rose.dst in its folder' }));
    await waitFor(() => expect(lib.fake.revealed).toEqual(['E:\\Embroidery\\Rose.dst']));
    // (the footer's Close; the header × has the same name)
    fireEvent.click(within(dlg).getAllByRole('button', { name: 'Close' }).at(-1)!);
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
  });

  it('makes a contact sheet PDF and a CSV list of the selection', async () => {
    const entries = ['Rose', 'Leaf'].map((n) => fakeEntry(`C:\\Designs\\${n}.pes`));
    // listed by name (the default sort is the newest first)
    const { lib, engine } = await renderApp({ entries, settings: { 'ui.library': { sort: 'name', desc: false } } });
    const { pane, list } = await openLibrary();
    fireEvent.keyDown(list, { key: 'a', ctrlKey: true });
    fireEvent.click(within(pane).getByRole('button', { name: 'Contact sheet (PDF)' }));
    await waitFor(() => expect(engine.mock.saved.at(-1)?.name).toBe('Contact sheet.pdf'));
    // (jsdom reports en-US: Letter paper)
    expect(lib.fake.contactSheets[0]).toEqual({ paths: ['C:\\Designs\\Leaf.pes', 'C:\\Designs\\Rose.pes'], options: { page: 'letter', language: 'en' } });
    fireEvent.click(within(pane).getByRole('button', { name: 'Design list (CSV)' }));
    await waitFor(() => expect(engine.mock.saved.at(-1)?.name).toBe('Designs.csv'));
    const csv = new TextDecoder().decode(engine.mock.saved.at(-1)!.data);
    expect(csv).toContain('Name,Format,Width (mm)');
    expect(csv).toContain('Rose,PES');
    expect(csv).toContain('Leaf,PES');
  });
});

describe('drag a design onto the canvas (LB-01)', () => {
  it('inserts it at the drop point as one undo step, threads merged', async () => {
    const entries = [fakeEntry('C:\\Designs\\Badge.kas')];
    const { lib, engine } = await renderApp({ entries });
    lib.fake.files.set('C:\\Designs\\Badge.kas', { name: 'Badge.kas', path: 'C:\\Designs\\Badge.kas', bytes: new TextEncoder().encode(JSON.stringify(design())) });
    await openLibrary();
    const canvas = document.querySelector('.k-canvas') as HTMLElement;
    const dataTransfer = { types: [LIBRARY_DRAG_TYPE], getData: (t: string) => (t === LIBRARY_DRAG_TYPE ? JSON.stringify({ paths: ['C:\\Designs\\Badge.kas'] }) : ''), dropEffect: 'none' };
    fireEvent.dragOver(canvas, { dataTransfer });
    expect(canvas.classList.contains('k-lib-drop')).toBe(true);
    const drop = createEvent.drop(canvas, { dataTransfer });
    Object.defineProperties(drop, { clientX: { value: 50 }, clientY: { value: 40 } }); // (jsdom has no DragEvent)
    fireEvent(canvas, drop);
    await waitFor(() => expect(engine.mock.active().mock.getDesign().objects).toHaveLength(1));
    expect(canvas.classList.contains('k-lib-drop')).toBe(false);
    const st = await engine.mock.active().state();
    expect(st.undoLabel).toBe('k:library.cmdInsert|{"name":"Badge"}');
    // dropped away from the view centre: the object moved there
    const o = engine.mock.active().mock.getDesign().objects[0];
    expect(Math.abs(o.transform?.[4] ?? 0) + Math.abs(o.transform?.[5] ?? 0)).toBeGreaterThan(1);
    // the scratch document used to read the file is gone again
    expect(engine.mock.documents()).toHaveLength(1);
  });
});

describe('machine-file import options (IO-07)', () => {
  it('asks once with a live preview, passes the options to openFile and offers them again from the tab', async () => {
    const { engine } = await renderApp();
    engine.mock.nextOpenFile = { name: 'flower.dst', bytes: new Uint8Array([1, 2, 3]) };
    press('o', { ctrlKey: true });
    const dlg = await screen.findByRole('dialog', { name: 'Opening machine files' });
    // live preview of this very file (scratch document)
    await within(dlg).findByText('Stitches');
    fireEvent.click(within(dlg).getByRole('switch', { name: 'Merge colour blocks of the same colour' }));
    const min = within(dlg).getByRole('spinbutton', { name: 'Drop stitches shorter than' });
    fireEvent.change(min, { target: { value: '0.3' } });
    fireEvent.keyDown(min, { key: 'Enter' });
    fireEvent.click(within(dlg).getByRole('button', { name: 'Open' }));
    await waitFor(() => expect(tabs().map((t) => t.textContent)).toEqual(['flower']));
    expect(engine.mock.openOptions).toContainEqual({ name: 'flower.dst', options: { min_stitch: 0.3, merge_same_color: true } });
    expect(engine.mock.settings.get(IMPORT_PREFS_SETTING)).toEqual({ asked: true, options: { min_stitch: 0.3, merge_same_color: true, thread_chart: null, lenient: false } });
    // the scratch preview documents are closed
    await waitFor(() => expect(engine.mock.documents()).toHaveLength(1));
    // the next machine file opens without asking, with the same options
    engine.mock.nextOpenFile = { name: 'leaf.pes', bytes: new Uint8Array([1]) };
    press('o', { ctrlKey: true });
    await waitFor(() => expect(tabs()).toHaveLength(2));
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(engine.mock.openOptions.at(-1)).toEqual({ name: 'leaf.pes', options: { min_stitch: 0.3, merge_same_color: true } });
    // the tab offers the options again; opening again replaces the (unchanged) tab
    fireEvent.click(screen.getByRole('button', { name: /PES.*Import options/ }));
    const again = await screen.findByRole('dialog', { name: 'Import options of this file' });
    fireEvent.click(within(again).getByRole('switch', { name: 'Merge colour blocks of the same colour' }));
    fireEvent.click(within(again).getByRole('button', { name: 'Open again' }));
    await waitFor(() => expect(engine.mock.openOptions.at(-1)).toEqual({ name: 'leaf.pes', options: { min_stitch: 0.3 } }));
    await waitFor(() => expect(tabs().map((t) => t.textContent)).toEqual(['flower', 'leaf']));
  });

  it('cancelling the question cancels the open and asks again next time', async () => {
    const { engine } = await renderApp();
    engine.mock.nextOpenFile = { name: 'a.dst', bytes: new Uint8Array([1]) };
    press('o', { ctrlKey: true });
    const dlg = await screen.findByRole('dialog', { name: 'Opening machine files' });
    fireEvent.click(within(dlg).getByRole('button', { name: 'Cancel' }));
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    expect(engine.mock.openOptions.filter((o) => o.name === 'a.dst' && engine.mock.documents().length === 1)).toBeTruthy();
    expect(tabs().map((t) => t.textContent)).toEqual(['Untitled design']);
    engine.mock.nextOpenFile = { name: 'a.dst', bytes: new Uint8Array([1]) };
    press('o', { ctrlKey: true });
    await screen.findByRole('dialog', { name: 'Opening machine files' });
  });

  it('says what the options changed; warnings of a lenient read are never silent', async () => {
    const { engine } = await renderApp({ settings: { [IMPORT_PREFS_SETTING]: { asked: true, options: { min_stitch: 0.3, merge_same_color: true, thread_chart: null, lenient: true } } } });
    engine.mock.nextOpenFile = { name: 'old.dst', bytes: new Uint8Array([1, 2]) };
    press('o', { ctrlKey: true });
    // short summary toast (mock report: 12 stitches, 1 block, 1 warning)
    await screen.findByText('old.dst: Removed 12 tiny stitches · merged 1 colour block · 1 warning');
    // the tab's chip carries the warning
    const chip = await screen.findByRole('button', { name: /1 warning while reading this file/ });
    // the toast's Details list the warnings
    fireEvent.click(screen.getByRole('button', { name: 'Details' }));
    const dlg = await screen.findByRole('dialog', { name: 'What the import options changed' });
    expect(within(dlg).getByText('1 warning while reading')).toBeTruthy();
    expect(within(dlg).getAllByRole('listitem').map((li) => li.textContent?.trim())).toContain('Removed 12 tiny stitches');
    fireEvent.click(within(dlg).getAllByRole('button', { name: 'Close' }).at(-1)!);
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    // and the import options of the tab show the same report
    fireEvent.click(chip);
    const again = await screen.findByRole('dialog', { name: 'Import options of this file' });
    expect(within(again).getByRole('region', { name: 'When this tab was opened' })).toBeTruthy();
  });

  it('a known format the engine cannot read explains itself (message as is)', async () => {
    const { engine } = await renderApp({ settings: ASKED });
    engine.mock.nextOpenFile = { name: 'old.hus', bytes: new Uint8Array([1]) };
    press('o', { ctrlKey: true });
    await screen.findByText(/^HUS files are not supported yet/);
    expect(tabs()).toHaveLength(1);
    await waitFor(() => expect(engine.mock.documents()).toHaveLength(1)); // the scratch document is gone
  });

  it('the palette edits the remembered options', async () => {
    const { engine } = await renderApp({ settings: ASKED });
    press('k', { ctrlKey: true });
    const input = await screen.findByRole('textbox', { name: /Type a command|search/i });
    fireEvent.change(input, { target: { value: 'import options' } });
    fireEvent.keyDown(input, { key: 'Enter' });
    const dlg = await screen.findByRole('dialog', { name: 'Opening machine files' });
    fireEvent.click(within(dlg).getByRole('switch', { name: 'Read damaged files as far as possible' }));
    fireEvent.click(within(dlg).getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(engine.mock.settings.get(IMPORT_PREFS_SETTING)).toMatchObject({ asked: true, options: { lenient: true } }));
  });
});

describe('PDF / AI artwork (IO-02)', () => {
  it('opens with the SVG import options through importVector', async () => {
    const { engine } = await renderApp();
    engine.mock.nextOpenFile = { name: 'logo.pdf', bytes: new TextEncoder().encode('%PDF-1.4') };
    press('o', { ctrlKey: true });
    const dlg = await screen.findByRole('dialog', { name: 'Import vector artwork' });
    fireEvent.click(within(dlg).getByRole('button', { name: 'Import' }));
    await waitFor(() => expect(engine.mock.calls).toContain('importVector'));
    await waitFor(() => expect(engine.mock.active().mock.getDesign().objects.length).toBeGreaterThan(0));
    expect(tabs().map((t) => t.textContent)).toEqual(['logo']);
  });

  it('DXF drawings import the same way (IO-03), added to the current design with Import', async () => {
    const { engine } = await renderApp({ engine: { design: design() } });
    engine.mock.nextOpenFile = { name: 'cut.dxf', bytes: new TextEncoder().encode('0\nSECTION') };
    press('i', { ctrlKey: true });
    const dlg = await screen.findByRole('dialog', { name: 'Import vector artwork' });
    fireEvent.click(within(dlg).getByRole('button', { name: 'Import' }));
    await waitFor(() => expect(engine.mock.calls).toContain('importVector'));
    await waitFor(() => expect(engine.mock.active().mock.getDesign().objects.length).toBe(2));
    expect(tabs()).toHaveLength(1);
  });

  it('is refused like any unknown file when the engine cannot import vectors', async () => {
    const { engine } = await renderApp({ engine: { importVector: false } });
    engine.mock.nextOpenFile = { name: 'logo.ai', bytes: new Uint8Array([1]) };
    press('o', { ctrlKey: true });
    await screen.findByText('logo.ai isn’t a supported file type.');
  });
});

describe('USB stick (MC-05) and share (OU-12)', () => {
  it('asks for the stick once per machine, then saves in one click', async () => {
    const { host, engine } = await renderApp({ engine: { design: design() }, drives: [{ path: 'E:\\', label: 'STICK' }] });
    press('s', { ctrlKey: true, altKey: true, code: 'KeyS' } as KeyboardEventInit);
    const dlg = await screen.findByRole('dialog', { name: 'Save to USB stick' });
    await waitFor(() => expect((within(dlg).getByRole('combobox', { name: 'USB stick' }) as HTMLSelectElement).value).toBe('E:\\'));
    fireEvent.change(within(dlg).getByRole('textbox', { name: 'Folder on the stick' }), { target: { value: 'Embroidery' } });
    const fmt = (within(dlg).getByRole('combobox', { name: 'Format' }) as HTMLSelectElement).value;
    fireEvent.click(within(dlg).getByRole('button', { name: 'Save to the stick' }));
    await waitFor(() => expect(host.writes).toHaveLength(1));
    expect(host.writes[0].path).toBe(`E:\\Embroidery\\Badge.${fmt}`);
    await screen.findByText(`Saved Badge.${fmt} on STICK`);
    const machine = engine.mock.getDesign().settings.machine;
    expect((engine.mock.settings.get('ui.usbTargets') as Record<string, unknown>)[machine]).toEqual({ drive: 'E:\\', label: 'STICK', folder: 'Embroidery', format: fmt });
    // one click from now on
    press('s', { ctrlKey: true, altKey: true, code: 'KeyS' } as KeyboardEventInit);
    await waitFor(() => expect(host.writes).toHaveLength(2));
    expect(screen.queryByRole('dialog')).toBeNull();
    // stick pulled out: the dialog explains
    host.drives.length = 0;
    press('s', { ctrlKey: true, altKey: true, code: 'KeyS' } as KeyboardEventInit);
    const again = await screen.findByRole('dialog', { name: 'Save to USB stick' });
    await within(again).findByText('Plug in the stick and press “Look again”.');
  });

  it('desktop "Show in folder" reveals the saved file, or asks to save first', async () => {
    const { host, engine } = await renderApp({ engine: { design: design() } });
    press('k', { ctrlKey: true });
    let input = await screen.findByRole('textbox', { name: /Type a command|search/i });
    fireEvent.change(input, { target: { value: 'show in folder' } });
    fireEvent.keyDown(input, { key: 'Enter' });
    await screen.findByText('Save the design first, then it can be shown in its folder.');
    expect(host.revealed).toEqual([]);
    // saved file → revealed
    press('s', { ctrlKey: true });
    await waitFor(() => expect(engine.mock.saved).toHaveLength(1));
    press('k', { ctrlKey: true });
    input = await screen.findByRole('textbox', { name: /Type a command|search/i });
    fireEvent.change(input, { target: { value: 'show in folder' } });
    fireEvent.keyDown(input, { key: 'Enter' });
    await waitFor(() => expect(host.revealed).toEqual(['C:/Mock/Badge.kas']));
  });
});

describe('templates (LB-11)', () => {
  it('saves the design as a template and starts a new design from it in a new tab', async () => {
    const { engine } = await renderApp({ engine: { design: design('Club badge') } });
    press('k', { ctrlKey: true });
    const input = await screen.findByRole('textbox', { name: /Type a command|search/i });
    fireEvent.change(input, { target: { value: 'save as template' } });
    fireEvent.keyDown(input, { key: 'Enter' });
    const dlg = await screen.findByRole('dialog', { name: 'Save as template' });
    expect((within(dlg).getByRole('textbox', { name: 'Template name' }) as HTMLInputElement).value).toBe('Club badge');
    fireEvent.click(within(dlg).getByRole('button', { name: 'Save template' }));
    await screen.findByText('Saved the template “Club badge”');
    const stored = engine.mock.settings.get('ui.templates') as { name: string; kas: string }[];
    expect(stored.map((t) => t.name)).toEqual(['Club badge']);
    // New from template… → the welcome's template step lists it
    press('k', { ctrlKey: true });
    const input2 = await screen.findByRole('textbox', { name: /Type a command|search/i });
    fireEvent.change(input2, { target: { value: 'new from template' } });
    fireEvent.keyDown(input2, { key: 'Enter' });
    const welcome = await screen.findByRole('dialog', { name: 'How would you like to start?' });
    const mine = within(welcome).getByRole('region', { name: 'My templates' });
    fireEvent.click(within(mine).getByRole('button', { name: /^Club badge/ }));
    await waitFor(() => expect(tabs()).toHaveLength(2));
    await waitFor(() => expect(engine.mock.active().mock.getDesign().objects).toHaveLength(1));
    expect(tabs()[1].textContent).toBe('Club badge');
  });

  it('a starter template on top of existing work opens in a new tab', async () => {
    const { engine } = await renderApp({ engine: { design: design() } });
    press('k', { ctrlKey: true });
    const input = await screen.findByRole('textbox', { name: /Type a command|search/i });
    fireEvent.change(input, { target: { value: 'new from template' } });
    fireEvent.keyDown(input, { key: 'Enter' });
    const welcome = await screen.findByRole('dialog', { name: 'How would you like to start?' });
    const heart = within(welcome).getAllByRole('button').find((b) => b.classList.contains('k-template-card') && !b.hasAttribute('disabled') && /heart/i.test(b.textContent ?? ''));
    expect(heart).toBeTruthy();
    fireEvent.click(heart!);
    await waitFor(() => expect(tabs()).toHaveLength(2));
    await waitFor(() => expect(engine.mock.active().mock.getDesign().objects.length).toBe(2));
    expect(engine.mock.documents()[0].mock.getDesign().objects).toHaveLength(1);
  });
});

describe('library backup (LB-09)', () => {
  it('exports the user assets and merges a backup back', async () => {
    const hoops = { mine: [{ id: 'user-a', name: 'Cap frame', width: 130, height: 60 }], favourites: [], favouritesOnly: false };
    const { engine } = await renderApp({ settings: { 'ui.hoops': hoops, 'ui.quickStrip': ['edit.undo'], 'ui.exportSets': { m1: { formats: ['pes'], worksheet: true, png: false } } } });
    press('k', { ctrlKey: true });
    let input = await screen.findByRole('textbox', { name: /Type a command|search/i });
    fireEvent.change(input, { target: { value: 'export my kasnak library' } });
    fireEvent.keyDown(input, { key: 'Enter' });
    await waitFor(() => expect(engine.mock.saved.at(-1)?.name).toMatch(/^Kasnak library \d{4}-\d{2}-\d{2}\.kasbackup$/));
    const backup = JSON.parse(new TextDecoder().decode(engine.mock.saved.at(-1)!.data));
    expect(backup.format).toBe('kasnak-library');
    expect(Object.keys(backup.items).sort()).toEqual(['ui.exportSets', 'ui.hoops', 'ui.quickStrip']);
    // restore a backup from another computer: merged, nothing lost
    backup.items['ui.hoops'].mine = [{ id: 'user-b', name: 'Big', width: 300, height: 200 }];
    backup.items['ui.quickStrip'] = ['view.fit'];
    backup.items['ui.exportSets'] = { m2: { formats: ['dst'], worksheet: false, png: true } };
    engine.mock.nextOpenFile = { name: 'old.kasbackup', bytes: new TextEncoder().encode(JSON.stringify(backup)) };
    press('k', { ctrlKey: true });
    input = await screen.findByRole('textbox', { name: /Type a command|search/i });
    fireEvent.change(input, { target: { value: 'restore my kasnak library' } });
    fireEvent.keyDown(input, { key: 'Enter' });
    const dlg = await screen.findByRole('dialog', { name: 'Restore my Kasnak library' });
    expect(within(dlg).getByText('My hoops').nextSibling?.textContent).toBe('1 new');
    fireEvent.click(within(dlg).getByRole('button', { name: 'Merge into my library' }));
    await screen.findByText('Restored 3 parts of your library.');
    expect((engine.mock.settings.get('ui.hoops') as typeof hoops).mine.map((h) => h.id)).toEqual(['user-a', 'user-b']);
    expect(engine.mock.settings.get('ui.quickStrip')).toEqual(['edit.undo', 'view.fit']);
    expect(Object.keys(engine.mock.settings.get('ui.exportSets') as object).sort()).toEqual(['m1', 'm2']);
    // the running app sees the merged quick strip at once
    await waitFor(() => expect(within(screen.getByRole('toolbar', { name: 'Quick strip' })).getByRole('button', { name: 'Zoom to fit' })).toBeTruthy());
  });

  it('refuses a file that is not a backup', async () => {
    const { engine } = await renderApp();
    engine.mock.nextOpenFile = { name: 'notes.json', bytes: new TextEncoder().encode('{"hello":1}') };
    press('k', { ctrlKey: true });
    const input = await screen.findByRole('textbox', { name: /Type a command|search/i });
    fireEvent.change(input, { target: { value: 'restore my kasnak library' } });
    fireEvent.keyDown(input, { key: 'Enter' });
    await screen.findByText('notes.json isn’t a Kasnak library backup.');
  });
});

describe('performance (D-47)', () => {
  it('opens a 10,000-design library and filters it quickly', async () => {
    await renderApp({ entries: fakeEntries(10_000) });
    const t0 = performance.now();
    const { pane, list } = await openLibrary();
    await waitFor(() => expect(within(pane).getByText('10,000 designs')).toBeTruthy());
    const openMs = performance.now() - t0;
    expect(within(list).getAllByRole('option').length).toBeLessThan(60);
    const t1 = performance.now();
    await act(async () => {
      fireEvent.change(within(pane).getByRole('searchbox', { name: 'Search designs' }), { target: { value: 'design 0999' } });
    });
    await waitFor(() => expect(within(list).getAllByRole('option').length).toBeLessThan(15));
    const searchMs = performance.now() - t1;
    // generous bounds for jsdom on a busy machine; the real numbers are in docs/ui.md §17
    expect(openMs).toBeLessThan(3000);
    expect(searchMs).toBeLessThan(1500);
  });
});

describe('recent designs (D-73)', () => {
  const DOCS = 'C:\\Users\\me\\Documents\\Kasnak';
  async function renderRecent(folders: string[]) {
    const engine = createMockEngine({ settings: { [SETTINGS.firstRun]: true } });
    const lib = createFakeLibrary({
      folders,
      entries: [...fakeEntries(5, DOCS), ...fakeEntries(3, 'C:\\Designs')],
      recent: [fakeEntry(`${DOCS}\\Elric brothers.kas`), fakeEntry('C:\\Users\\me\\Desktop\\edward.kas')],
    });
    attachDesktopServices(engine, lib);
    render(<KasnakApp engine={engine} />);
    await waitFor(() => expect(document.querySelector('.k-properties .k-panel-scroll')).not.toBeNull());
    return lib;
  }

  it('shows the designs opened or saved in Kasnak while no folder is watched, and adds their folder in one click', async () => {
    const lib = await renderRecent([]);
    const { pane, list } = await openLibrary();
    await waitFor(() => expect(within(list).getAllByRole('option')).toHaveLength(2));
    expect(within(pane).getByRole('note').textContent).toMatch(/Kasnak/);
    fireEvent.click(within(pane).getByRole('button', { name: 'Add Kasnak' }));
    await waitFor(() => expect(lib.fake.calls).toContain(`addRecentFolder:${DOCS}`));
    expect(lib.fake.folders).toEqual([DOCS]);
    // now the folder's designs are listed, and the offer is gone
    await waitFor(() => expect(within(within(pane).getByRole('listbox', { name: 'Designs' })).getAllByRole('option')).toHaveLength(5));
    expect(within(pane).queryByRole('note')).toBeNull();
  });

  it('keeps the recent designs one choice away in the folders menu', async () => {
    await renderRecent(['C:\\Designs']);
    const { pane, list } = await openLibrary();
    await waitFor(() => expect(within(list).getAllByRole('option')).toHaveLength(3));
    fireEvent.keyDown(within(pane).getByRole('button', { name: 'Folders' }), { key: 'Enter' });
    fireEvent.click(await screen.findByRole('menuitemradio', { name: 'Recent designs' }));
    await waitFor(() => expect(within(within(pane).getByRole('listbox', { name: 'Designs' })).getAllByRole('option')).toHaveLength(2));
  });
});
