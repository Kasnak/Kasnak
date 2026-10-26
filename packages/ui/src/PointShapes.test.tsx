// Closed / open shape tools — component checks.

import { afterEach, describe, expect, it } from 'vitest';
import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { KasnakApp } from './KasnakApp';
import { createMockEngine } from './testing/mockEngine';
import { SETTINGS } from './store/controller';

afterEach(cleanup);

async function renderApp() {
  const engine = createMockEngine({ settings: { [SETTINGS.firstRun]: true } });
  render(<KasnakApp engine={engine} />);
  await waitFor(() => expect(document.querySelector('.k-properties .k-panel-scroll')).not.toBeNull());
  return engine;
}

describe('closed / open shape tools', () => {
  it('sit next to the satin column, K / J select them; right click on the canvas opens no menu', async () => {
    await renderApp();
    expect(within(screen.getByRole('group', { name: 'Fills' })).getByRole('button', { name: 'Closed shape (points)' })).toBeTruthy();
    expect(within(screen.getByRole('group', { name: 'Lines and satin' })).getByRole('button', { name: 'Open shape (points)' })).toBeTruthy();
    fireEvent.keyDown(window, { key: 'k' });
    await waitFor(() => expect(screen.getByRole('button', { name: 'Closed shape (points)' }).getAttribute('aria-pressed')).toBe('true'));
    expect(document.querySelector('.k-status-hint')?.textContent).toMatch(/right click or Alt\+click: curve/);
    // options chip: next point kind + "New fills"
    expect(screen.getByRole('radiogroup', { name: 'Next point' })).toBeTruthy();
    expect(screen.getAllByRole('combobox', { name: 'New fills' }).length).toBeGreaterThan(0);
    const canvas = screen.getByRole('application', { name: 'Design canvas' });
    const prevented = !fireEvent.contextMenu(canvas);
    expect(prevented).toBe(true);
    expect(screen.queryByRole('menu')).toBeNull();
    fireEvent.keyDown(window, { key: 'Escape' });
    fireEvent.keyDown(window, { key: 'j' });
    await waitFor(() => expect(screen.getByRole('button', { name: 'Open shape (points)' }).getAttribute('aria-pressed')).toBe('true'));
    expect(screen.getAllByRole('combobox', { name: 'New lines' }).length).toBeGreaterThan(0);
  });

  it('the Design panel pickers are saved per user', async () => {
    const engine = await renderApp();
    fireEvent.click(screen.getByRole('button', { name: 'New objects' })); // ui-fixes (owner report 2026-10-26): a fold-away group
    const section = screen.getByRole('heading', { name: 'New objects' }).closest('section') as HTMLElement;
    fireEvent.change(within(section).getByRole('combobox', { name: 'New lines' }), { target: { value: 'satin' } });
    await waitFor(() => expect(engine.mock.settings.get(SETTINGS.newLine)).toBe('satin'));
    expect(within(section).getByRole('spinbutton', { name: 'Satin width' })).toBeTruthy();
    fireEvent.change(within(section).getByRole('combobox', { name: 'New fills' }), { target: { value: 'applique' } });
    await waitFor(() => expect(engine.mock.settings.get(SETTINGS.newFill)).toBe('applique'));
  });
});
