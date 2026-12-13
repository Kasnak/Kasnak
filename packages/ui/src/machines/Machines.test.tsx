// MA-01: the machine list by brand and model (search, classes, generic first) and custom hoops
// (hoop menu entry, round shape, units, edit, delete). The mock engine's Acme / Zenith machines are
// made-up entries shaped like the researched list.

import { afterEach, describe, expect, it } from 'vitest';
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { I18nextProvider } from 'react-i18next';
import * as Tooltip from '@radix-ui/react-tooltip';
import { AppContext } from '../app/context';
import { createI18n } from '../i18n';
import { createMockEngine, MOCK_MACHINES, type MockEngineOptions } from '../testing/mockEngine';
import { Controller, SETTINGS } from '../store/controller';
import { createAppStore, currentHoop, currentMachine } from '../store/store';
import { PropertiesPanel } from '../components/panels/PropertiesPanel';
import { KasnakApp } from '../KasnakApp';
import { machineOptions } from './machineList';
import { HOOP_PRESETS } from './hoopPresets';

afterEach(cleanup);

async function setup(opts: MockEngineOptions = {}) {
  const engine = createMockEngine({ ...opts, settings: { [SETTINGS.firstRun]: true, ...(opts.settings ?? {}) } });
  const store = createAppStore();
  const i18n = createI18n('en');
  const c = new Controller(engine, store, i18n);
  await c.init();
  await c.settled();
  render(
    <I18nextProvider i18n={i18n}>
      <AppContext.Provider value={{ controller: c, store, engine }}>
        <Tooltip.Provider>
          <PropertiesPanel />
        </Tooltip.Provider>
      </AppContext.Provider>
    </I18nextProvider>,
  );
  return { engine, store, c, i18n };
}

function type(field: HTMLElement, text: string) {
  fireEvent.focus(field);
  fireEvent.change(field, { target: { value: text } });
  fireEvent.keyDown(field, { key: 'Enter' });
  fireEvent.blur(field);
}

describe('machine list by brand and model (MA-01)', () => {
  it('lists generic profiles first, then classes and brands; searches; picking a model sets its hoops', async () => {
    const { engine, store } = await setup();
    fireEvent.click(screen.getByRole('button', { name: /^Machine: / }));
    const list = await screen.findByRole('group', { name: 'Machine' });
    expect(within(list).getAllByRole('heading').map((h) => h.textContent)).toEqual(['Any machine, by file format', 'Home', 'Home multi-needle', 'Industrial']);
    expect(within(list).getAllByRole('button')[0].textContent).toMatch(/^Pfaff \/ Husqvarna Viking \(VP3\)/);
    // brand → model: closed until opened
    expect(within(list).queryByRole('button', { name: /Stitch 100/ })).toBeNull();
    fireEvent.click(within(list).getAllByRole('button', { name: /^Acme/ })[0]);
    expect(within(list).getByRole('button', { name: /Stitch 100/ }).textContent).toContain('1 needle · PES, DST · largest 180 × 130 mm');
    // unverified specifications are shown, with the notes as the tooltip
    fireEvent.click(within(list).getAllByRole('button', { name: /^Acme/ })[1]);
    const pro = within(list).getByRole('button', { name: /Pro 10/ });
    expect(pro.textContent).toContain('· unverified');
    expect(pro.getAttribute('title')).toMatch(/File format assumed/);
    // search (case and word order don't matter)
    fireEvent.change(screen.getByRole('searchbox', { name: 'Search machines' }), { target: { value: '1506 ZENITH' } });
    const found = within(list).getByRole('button', { name: /Z-1506/ });
    expect(found.textContent).toContain('15 needles · 6 heads · DST · largest 500 × 400 mm');
    expect(within(list).queryByRole('button', { name: /Stitch 100/ })).toBeNull();
    fireEvent.click(found);
    await waitFor(() => expect(engine.mock.getDesign().settings.machine).toBe('zenith-z-1506'));
    expect(currentMachine(store.getState())?.id).toBe('zenith-z-1506');
    const hoops = screen.getByRole('combobox', { name: 'Hoop' }) as HTMLSelectElement;
    expect([...hoops.options].map((o) => o.text)).toEqual(['Round 15', 'Frame 500 × 400', 'Custom hoop…']);
    expect([...hoops.querySelectorAll('optgroup')].map((g) => g.label)).toEqual(['Comes with the machine', 'Sold separately']);
    expect(screen.getByText('Sews up to 150 × 150 mm.')).toBeTruthy();
    // turn a hoop by 90° (built-in hoops are landscape) and back
    expect(screen.queryByRole('button', { name: 'Turn the hoop 90°' })).toBeNull(); // round: nothing to turn
    fireEvent.change(hoops, { target: { value: 'zenith-frame' } });
    await waitFor(() => expect(engine.mock.getDesign().settings.hoop).toBe('zenith-frame'));
    fireEvent.click(screen.getByRole('button', { name: 'Turn the hoop 90°' }));
    await waitFor(() => expect(engine.mock.getDesign().settings.hoop).toBe('zenith-frame-turned'));
    expect(engine.mock.getDesign().settings.custom_hoop).toMatchObject({ width: 400, height: 500 });
    expect(currentHoop(store.getState())).toMatchObject({ width: 400, height: 500 });
    fireEvent.click(screen.getByRole('button', { name: 'Turn the hoop 90°' }));
    await waitFor(() => expect(engine.mock.getDesign().settings.hoop).toBe('zenith-frame'));
    // the chosen brand starts open; a search without matches says so
    fireEvent.click(screen.getByRole('button', { name: 'Machine: Zenith Z-1506' }));
    const again = await screen.findByRole('group', { name: 'Machine' });
    expect(within(again).getByRole('button', { name: /Z-1506/ }).getAttribute('aria-current')).toBe('true');
    fireEvent.change(screen.getByRole('searchbox', { name: 'Search machines' }), { target: { value: 'nothing' } });
    expect(screen.getByText('No machine matches “nothing”.')).toBeTruthy();
  });

  it('groups plain machine menus by brand, generic profiles first', async () => {
    const i18n = createI18n('en');
    await i18n.loadLanguages('en');
    const opts = machineOptions(i18n.t, MOCK_MACHINES);
    expect(opts.slice(0, 4).every((o) => !o.group)).toBe(true);
    expect(opts.slice(4).map((o) => `${o.group}: ${o.label}`)).toEqual(['Acme: Stitch 100', 'Acme: Pro 10', 'Pfaff: Creative 1.5', 'Zenith: Z-1506']);
  });

  it('finds a model in the first-run welcome', async () => {
    const engine = createMockEngine({ settings: {} });
    render(<KasnakApp engine={engine} />);
    await screen.findByText('Welcome to Kasnak');
    expect(screen.queryByRole('radio', { name: /Pro 10/ })).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Find my machine by brand and model' }));
    fireEvent.change(screen.getByRole('searchbox', { name: 'Search machines' }), { target: { value: 'pro 10' } });
    fireEvent.click(screen.getByRole('button', { name: /^Pro 10/ }));
    expect(screen.getByRole('radio', { name: /Acme Pro 10/ }).getAttribute('aria-checked')).toBe('true');
    fireEvent.click(screen.getByRole('button', { name: /Next/ }));
    fireEvent.click(await screen.findByRole('button', { name: /Heart with border/ }));
    await waitFor(() => expect(engine.mock.settings.get(SETTINGS.machine)).toBe('acme-pro-10'));
  });
});

describe('custom hoops (MA-01, HO-03)', () => {
  it('starts a custom hoop from a standard hoop of the researched list', async () => {
    const { engine } = await setup();
    const midi = HOOP_PRESETS.findIndex((p) => p.system === 'BERNINA home' && p.name === 'Midi');
    expect(midi).toBeGreaterThanOrEqual(0);
    fireEvent.click(screen.getByRole('button', { name: /Add hoop/ }));
    const form = screen.getByRole('form', { name: 'Add hoop' });
    const presets = within(form).getByRole('combobox', { name: 'Start from' }) as HTMLSelectElement;
    expect(presets.querySelectorAll('optgroup').length).toBeGreaterThan(40); // by system
    fireEvent.change(presets, { target: { value: String(midi) } });
    expect((within(form).getByRole('textbox', { name: 'Hoop name' }) as HTMLInputElement).value).toBe('Bernina Midi');
    fireEvent.click(within(form).getByRole('button', { name: 'Add and use' }));
    await waitFor(() => expect(engine.mock.getDesign().settings.custom_hoop).toMatchObject({ name: 'Bernina Midi', width: 265, height: 165, shape: 'rect' }));
  });

  it('adds a round hoop from the hoop menu in inches, edits it in millimetres and deletes it', async () => {
    const { engine, store } = await setup({ settings: { 'ui.units': 'in' } });
    await act(async () => undefined);
    fireEvent.change(screen.getByRole('combobox', { name: 'Hoop' }), { target: { value: '__custom-hoop__' } });
    const form = screen.getByRole('form', { name: 'Add hoop' });
    fireEvent.change(within(form).getByRole('textbox', { name: 'Hoop name' }), { target: { value: 'Round 8' } });
    fireEvent.click(within(form).getByRole('radio', { name: 'Round' }));
    expect(within(form).queryByRole('spinbutton', { name: 'Sewing height' })).toBeNull();
    const diameter = within(form).getByRole('spinbutton', { name: 'Diameter' });
    expect(diameter.parentElement?.textContent).toContain('in');
    type(diameter, '8'); // 8 in = 203.2 mm
    fireEvent.click(within(form).getByRole('button', { name: 'Add and use' }));
    await waitFor(() => expect(engine.mock.getDesign().settings.custom_hoop).toMatchObject({ name: 'Round 8', width: 203.2, height: 203.2, shape: 'oval' }));
    const id = engine.mock.getDesign().settings.custom_hoop!.id;
    expect(engine.mock.getDesign().settings.hoop).toBe(id);

    // edit: typed millimetres win over the inch preference; the design's copy follows
    fireEvent.click(screen.getByRole('button', { name: /My hoops \(1\)/ }));
    fireEvent.click(screen.getByRole('button', { name: 'Edit hoop Round 8' }));
    const edit = screen.getByRole('form', { name: 'Edit hoop' });
    expect(within(edit).getByRole('radio', { name: 'Round' }).getAttribute('aria-checked')).toBe('true');
    fireEvent.click(within(edit).getByRole('radio', { name: 'Rectangle' }));
    fireEvent.change(within(edit).getByRole('textbox', { name: 'Hoop name' }), { target: { value: 'Magnetic' } });
    type(within(edit).getByRole('spinbutton', { name: 'Sewing width' }), '300mm');
    type(within(edit).getByRole('spinbutton', { name: 'Sewing height' }), '200 mm');
    fireEvent.click(within(edit).getByRole('button', { name: 'Save hoop' }));
    await waitFor(() => expect(engine.mock.getDesign().settings.custom_hoop).toMatchObject({ id, name: 'Magnetic', width: 300, height: 200, shape: 'rect' }));
    expect(store.getState().hoopPrefs.mine).toEqual([expect.objectContaining({ id, name: 'Magnetic', width: 300, height: 200 })]);
    expect(currentHoop(store.getState())).toMatchObject({ width: 300, height: 200 });

    // delete: gone from my hoops, the design keeps its copy
    fireEvent.click(screen.getByRole('button', { name: 'Remove hoop Magnetic' }));
    expect(store.getState().hoopPrefs.mine).toEqual([]);
    expect(engine.mock.getDesign().settings.custom_hoop?.name).toBe('Magnetic');
  });
});
