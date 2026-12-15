// ui-shell (K1/K2) in the full app: quick strip, custom shortcuts, Show popover, history panel,
// F1 help, one-click fixes, UI scale / touch, oval hoop, garment underlay, density legend.

import { afterEach, describe, expect, it, vi } from 'vitest';
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import type { Design } from '@kasnak/engine-api';
import { KasnakApp } from './KasnakApp';
import { createMockEngine, type MockEngineOptions } from './testing/mockEngine';
import { SETTINGS } from './store/controller';
import { makePathObject } from './lib/objects';
import { rectanglePath } from './lib/shapes';

afterEach(() => {
  cleanup();
  document.documentElement.style.removeProperty('--k-ui-scale');
});

function design(size = 20): Design {
  const d = createMockEngine().mock.getDesign();
  d.objects = [makePathObject(rectanglePath({ x: -size / 2, y: -size / 2 }, { x: size / 2, y: size / 2 }), 0, 'Square')];
  return d;
}

async function renderApp(opts: MockEngineOptions = {}) {
  const engine = createMockEngine({ settings: { [SETTINGS.firstRun]: true }, ...opts });
  const utils = render(<KasnakApp engine={engine} />);
  await waitFor(() => expect(document.querySelector('.k-properties .k-panel-scroll')).not.toBeNull());
  return { engine, ...utils };
}

const press = (key: string, init: KeyboardEventInit = {}) => fireEvent.keyDown(window, { key, ...init });

describe('update button (D-104)', () => {
  it('shows once an update is found; installs, opens what is new, and skips', async () => {
    const engine = createMockEngine({ settings: { [SETTINGS.firstRun]: true } });
    const install = vi.fn(async () => undefined);
    const openUrl = vi.spyOn(engine.host, 'openUrl');
    engine.host.updates = { check: async () => ({ version: '9.9.9' }), install };
    render(<KasnakApp engine={engine} />);
    await waitFor(() => expect(document.querySelector('.k-properties .k-panel-scroll')).not.toBeNull());
    expect(screen.queryByRole('button', { name: /^Update to/ })).toBeNull();

    press('k', { ctrlKey: true });
    const input = await screen.findByRole('textbox', { name: /Type a command|search/i });
    fireEvent.change(input, { target: { value: 'check for updates' } });
    fireEvent.keyDown(input, { key: 'Enter' });
    fireEvent.click(await screen.findByRole('button', { name: 'Update to 9.9.9' }));
    await waitFor(() => expect(install).toHaveBeenCalledTimes(1));

    const more = () => fireEvent.keyDown(screen.getByRole('button', { name: 'More about this update' }), { key: 'Enter' });
    more();
    fireEvent.click(await screen.findByRole('menuitem', { name: "What's new in 9.9.9" }));
    expect(openUrl).toHaveBeenCalledWith('https://github.com/Kasnak/kasnak-releases/releases/tag/v9.9.9');
    await waitFor(() => expect(screen.queryByRole('menu')).toBeNull());
    more();
    fireEvent.click(await screen.findByRole('menuitem', { name: 'Skip this version' }));
    await waitFor(() => expect(screen.queryByRole('button', { name: 'Update to 9.9.9' })).toBeNull());
  });
});

describe('quick strip (CU-05)', () => {
  it('pins from the command palette (Alt+Enter), runs, and unpins from its context menu', async () => {
    await renderApp({ design: design() });
    const strip = screen.getByRole('toolbar', { name: 'Quick strip' });
    expect(within(strip).queryAllByRole('button')).toHaveLength(1); // only "+"
    press('k', { ctrlKey: true });
    const input = await screen.findByRole('textbox', { name: /Type a command|search/i });
    fireEvent.change(input, { target: { value: 'select all' } });
    fireEvent.keyDown(input, { key: 'Enter', altKey: true });
    // (the palette hides the rest of the app from assistive tech while it is open)
    fireEvent.keyDown(input, { key: 'Escape' });
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    await waitFor(() => expect(within(strip).getByRole('button', { name: 'Select all' })).toBeTruthy());
    fireEvent.click(within(strip).getByRole('button', { name: 'Select all' }));
    await waitFor(() => expect(screen.getByText(/1 object|Square/)).toBeTruthy());
    fireEvent.contextMenu(within(strip).getByRole('button', { name: 'Select all' }));
    fireEvent.click(await screen.findByRole('menuitem', { name: 'Remove from the quick strip' }));
    await waitFor(() => expect(within(strip).queryByRole('button', { name: 'Select all' })).toBeNull());
  });
});

describe('custom shortcuts (CU-03)', () => {
  it('records a new key in the editor; it runs, shows in tooltips and frees the old owner', async () => {
    const { engine } = await renderApp({ design: design() });
    press('?', { shiftKey: true });
    const dlg = await screen.findByRole('dialog', { name: 'Keyboard shortcuts' });
    fireEvent.click(within(dlg).getByRole('button', { name: 'Customise' }));
    fireEvent.change(within(dlg).getByRole('textbox', { name: 'Search commands or keys' }), { target: { value: 'select all' } });
    fireEvent.click(within(dlg).getByRole('button', { name: /Change the shortcut of Select all/ }));
    const rec = within(dlg).getByRole('button', { name: 'Press the new shortcut…' });
    // Ctrl+K belongs to the command palette: conflict → use it here instead
    fireEvent.keyDown(rec, { key: 'k', ctrlKey: true, code: 'KeyK' });
    expect(within(dlg).getByRole('alert').textContent).toMatch(/already used by “Command palette”/);
    fireEvent.click(within(dlg).getByRole('button', { name: 'Use it here instead' }));
    await waitFor(() => expect(within(dlg).getByRole('button', { name: /Select all: Ctrl\+K/ })).toBeTruthy());
    // a reserved key is refused with the reason
    fireEvent.click(within(dlg).getByRole('button', { name: /Select all: Ctrl\+K/ }));
    fireEvent.keyDown(within(dlg).getByRole('button', { name: 'Press the new shortcut…' }), { key: 'Escape' });
    fireEvent.click(within(dlg).getByRole('button', { name: 'Done' }));
    fireEvent.click(within(dlg).getAllByRole('button', { name: 'Close' })[0]);
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    press('k', { ctrlKey: true });
    await waitFor(() => expect(document.querySelectorAll('.k-outline-selected').length).toBe(1));
    expect(screen.queryByRole('dialog', { name: 'Command palette' })).toBeNull();
    expect(await engine.host.loadSetting('ui.shortcuts')).toMatchObject({ 'edit.selectAll': ['mod+k'], 'help.palette': [] });
  });

  it('refuses keys the canvas uses', async () => {
    await renderApp();
    press('?', { shiftKey: true });
    const dlg = await screen.findByRole('dialog', { name: 'Keyboard shortcuts' });
    fireEvent.click(within(dlg).getByRole('button', { name: 'Customise' }));
    fireEvent.change(within(dlg).getByRole('textbox', { name: 'Search commands or keys' }), { target: { value: 'duplicate' } });
    fireEvent.click(within(dlg).getAllByRole('button', { name: /Change the shortcut of Duplicate/ })[0]);
    fireEvent.keyDown(within(dlg).getByRole('button', { name: 'Press the new shortcut…' }), { key: 'Enter' });
    expect(within(dlg).getByRole('alert').textContent).toMatch(/canvas/);
  });
});

describe('Show popover and display filters (CV-10, CV-23, CV-16)', () => {
  it('switches filters, the density legend and the garment underlay', async () => {
    await renderApp({ design: design() });
    fireEvent.click(screen.getByRole('button', { name: 'Show' }));
    const pop = await screen.findByText('Show on the canvas');
    const panel = pop.closest('.k-show-panel') as HTMLElement;
    fireEvent.click(within(panel).getByRole('switch', { name: 'Needle points' }));
    await waitFor(() => expect(screen.getByRole('button', { name: /Show — 1 display filter on/ })).toBeTruthy());
    fireEvent.click(within(panel).getByRole('switch', { name: 'Density map' }));
    await waitFor(() => expect(document.querySelector('.k-density-legend:not(.inline)')).not.toBeNull());
    fireEvent.click(within(panel).getByRole('switch', { name: 'Show the garment under the design' }));
    await waitFor(() => expect(document.querySelector('.k-garment-layer')).not.toBeNull());
    expect(within(panel).getByRole('combobox', { name: 'Item' })).toBeTruthy();
    fireEvent.click(within(panel).getByRole('switch', { name: 'Outlines' }));
    await waitFor(() => expect(document.querySelector('.k-outlines-layer')).not.toBeNull());
  });

  it('hides the density switch for an engine without densityGrid', async () => {
    await renderApp({ densityGrid: false } as MockEngineOptions);
    fireEvent.click(screen.getByRole('button', { name: 'Show' }));
    const sw = await screen.findByRole('switch', { name: 'Density map' });
    expect((sw as HTMLButtonElement).disabled).toBe(true);
  });
});

describe('history panel (SE-09)', () => {
  it('lists the steps and jumps back and forward', async () => {
    const { engine } = await renderApp({ design: design() });
    press('d', { ctrlKey: true }); // nothing selected: no step
    press('a', { ctrlKey: true });
    press('d', { ctrlKey: true });
    await waitFor(() => expect(engine.mock.getDesign().objects).toHaveLength(2));
    press('d', { ctrlKey: true });
    await waitFor(() => expect(engine.mock.getDesign().objects).toHaveLength(3));
    press('h', { ctrlKey: true, shiftKey: true });
    const panel = await screen.findByRole('region', { name: 'History' });
    const steps = within(panel).getAllByRole('button', { name: /Duplicate/ });
    expect(steps).toHaveLength(2);
    fireEvent.click(within(panel).getByRole('button', { name: /Start/ }));
    await waitFor(() => expect(engine.mock.getDesign().objects).toHaveLength(1));
    fireEvent.click(within(panel).getAllByRole('button', { name: /Duplicate/ })[1]);
    await waitFor(() => expect(engine.mock.getDesign().objects).toHaveLength(3));
  });
});

describe('context help (HL-05)', () => {
  it('F1 explains the active tool and follows tool changes; Esc closes', async () => {
    await renderApp();
    press('r');
    press('F1');
    const card = await screen.findByRole('dialog', { name: 'Rectangle' });
    expect(within(card).getByText('What it does')).toBeTruthy();
    expect(within(card).getByText('R')).toBeTruthy();
    press('e');
    await waitFor(() => expect(screen.getByRole('dialog', { name: 'Ellipse' })).toBeTruthy());
    press('Escape');
    await waitFor(() => expect(screen.queryByRole('dialog', { name: 'Ellipse' })).toBeNull());
  });
});

describe('one-click fixes (CV-22)', () => {
  it('the warnings list offers "Shrink to fit the hoop" for a design larger than the hoop', async () => {
    const { engine } = await renderApp({ design: design(400) });
    const btn = await screen.findByRole('button', { name: /warning/ });
    fireEvent.click(btn);
    const fix = await screen.findByRole('button', { name: 'Shrink to fit the hoop' });
    fireEvent.click(fix);
    await waitFor(() => {
      const o = engine.mock.getDesign().objects[0];
      expect(o.transform?.[0]).toBeLessThan(1);
    });
  });
});

describe('interface size and touch (CU-09)', () => {
  it('Settings scales the chrome and enlarges touch targets', async () => {
    const { container, engine } = await renderApp();
    press(',', { ctrlKey: true });
    const dlg = await screen.findByRole('dialog', { name: 'Settings' });
    fireEvent.click(within(dlg).getByRole('radio', { name: '125 %' }));
    await waitFor(() => expect(container.querySelector('.kasnak-app')?.getAttribute('data-ui-scale')).toBe('1.25'));
    expect(document.documentElement.style.getPropertyValue('--k-ui-scale')).toBe('1.25');
    fireEvent.click(within(dlg).getByRole('switch', { name: 'Large touch targets' }));
    await waitFor(() => expect(container.querySelector('.kasnak-app')?.hasAttribute('data-touch')).toBe(true));
    expect(await engine.host.loadSetting('ui.scale')).toBe(1.25);
    expect(await engine.host.loadSetting('ui.touch')).toBe(true);
  });
});

describe('oval hoops (HO-03)', () => {
  it('draws an elliptical fabric and frame', async () => {
    const d = design();
    d.settings = { ...d.settings, custom_hoop: { id: 'oval-1', name: 'Oval 100 × 60', width: 100, height: 60, shape: 'oval' }, hoop: 'oval-1' };
    await renderApp({ design: d });
    await waitFor(() => expect(document.querySelector('ellipse.k-hoop-fabric')).not.toBeNull());
    expect(document.querySelector('ellipse.k-hoop-frame')).not.toBeNull();
    expect(document.querySelector('ellipse.k-hoop-outline')).not.toBeNull();
    expect(document.querySelector('rect.k-hoop-outline')).toBeNull();
    await act(async () => undefined);
  });
});
