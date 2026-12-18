// D-69: the three interface styles. Studio (the default since 2026-12-19) keeps the menu bar, canvas
// first folds the menus behind the logo, guided shows a labelled tab per tool group; Settings switches
// and remembers the style.

import { afterEach, describe, expect, it } from 'vitest';
import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { KasnakApp } from './KasnakApp';
import { createMockEngine } from './testing/mockEngine';
import { SETTINGS } from './store/controller';

afterEach(cleanup);

async function renderApp(settings: Record<string, unknown> = {}) {
  const engine = createMockEngine({ settings: { [SETTINGS.firstRun]: true, ...settings } });
  render(<KasnakApp engine={engine} />);
  await waitFor(() => expect(document.querySelector('.k-properties .k-panel-scroll')).not.toBeNull());
  return engine;
}

describe('interface styles (D-69)', () => {
  it('studio is the default: the full menu bar', async () => {
    await renderApp();
    expect(document.documentElement.dataset.uiStyle).toBe('studio');
    const bar = screen.getByRole('navigation', { name: 'Main menu' });
    for (const name of ['File', 'Edit', 'Arrange', 'View', 'Help']) expect(within(bar).getByRole('button', { name })).toBeTruthy();
  });

  it('canvas first: the menus sit behind the Kasnak button, every tool stays on the rail', async () => {
    await renderApp({ [SETTINGS.uiStyle]: 'canvas' });
    await waitFor(() => expect(document.documentElement.dataset.uiStyle).toBe('canvas'));
    expect(screen.queryByRole('navigation', { name: 'Main menu' })).toBeNull();
    fireEvent.keyDown(screen.getByRole('button', { name: 'Main menu' }), { key: 'Enter' });
    const menu = await screen.findByRole('menu');
    for (const name of ['File', 'Edit', 'Arrange', 'View', 'Help']) expect(within(menu).getByRole('menuitem', { name })).toBeTruthy();
    expect(within(screen.getByRole('toolbar', { name: 'Tools' })).getByRole('button', { name: 'Rectangle' })).toBeTruthy();
  });

  it('guided: one labelled tab per tool group opens its tools; picking one closes it', async () => {
    await renderApp({ [SETTINGS.uiStyle]: 'guided' });
    await waitFor(() => expect(document.documentElement.dataset.uiStyle).toBe('guided'));
    expect(screen.getByRole('button', { name: 'Main menu' }).textContent).toContain('Menu');
    const tools = screen.getByRole('toolbar', { name: 'Tools' });
    expect(within(tools).queryByRole('button', { name: 'Rectangle' })).toBeNull();
    const tab = within(tools).getByRole('button', { name: 'Shapes' });
    expect(tab.textContent).toContain('Shapes');
    fireEvent.click(tab);
    const group = await screen.findByRole('group', { name: 'Shapes' });
    fireEvent.click(within(group).getByRole('button', { name: 'Rectangle' }));
    await waitFor(() => expect(screen.queryByRole('group', { name: 'Shapes' })).toBeNull());
    await waitFor(() => expect(tab.classList.contains('active')).toBe(true));
  });

  it('Settings switches the style at once and remembers it', async () => {
    const engine = await renderApp({ [SETTINGS.uiStyle]: 'canvas' });
    await waitFor(() => expect(document.documentElement.dataset.uiStyle).toBe('canvas'));
    fireEvent.click(screen.getByRole('button', { name: 'Settings' }));
    const styles = await screen.findByRole('radiogroup', { name: 'Style' });
    expect(within(styles).getByRole('radio', { name: /Canvas first/ }).getAttribute('aria-checked')).toBe('true');
    fireEvent.click(within(styles).getByRole('radio', { name: /Studio/ }));
    await waitFor(() => expect(document.documentElement.dataset.uiStyle).toBe('studio'));
    expect(engine.mock.settings.get(SETTINGS.uiStyle)).toBe('studio');
    // arrows move through the styles like any radio group
    fireEvent.keyDown(within(styles).getByRole('radio', { name: /Studio/ }), { key: 'ArrowLeft' });
    await waitFor(() => expect(document.documentElement.dataset.uiStyle).toBe('guided'));
    fireEvent.keyDown(within(styles).getByRole('radio', { name: /Guided/ }), { key: 'ArrowRight' });
    await waitFor(() => expect(document.documentElement.dataset.uiStyle).toBe('studio'));
    fireEvent.keyDown(document.activeElement ?? document.body, { key: 'Escape' });
    await waitFor(() => expect(screen.getByRole('navigation', { name: 'Main menu' })).toBeTruthy());
    expect(screen.getByRole('button', { name: 'File' })).toBeTruthy();
  });

  it('an unknown stored style falls back to the default, studio', async () => {
    await renderApp({ [SETTINGS.uiStyle]: 'neon' });
    await waitFor(() => expect(document.documentElement.dataset.uiStyle).toBe('studio'));
  });
});
