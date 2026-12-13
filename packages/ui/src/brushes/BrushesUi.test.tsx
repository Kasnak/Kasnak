// Brushes in the app: next to the pencil in all three interface styles (D-69), shortcuts, status-bar
// hints, options in the tool options bar, the brush layer on the canvas.

import { afterEach, describe, expect, it } from 'vitest';
import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { KasnakApp } from '../KasnakApp';
import { createMockEngine } from '../testing/mockEngine';
import { SETTINGS } from '../store/controller';

afterEach(cleanup);

async function renderApp(settings: Record<string, unknown> = {}) {
  const engine = createMockEngine({ settings: { [SETTINGS.firstRun]: true, ...settings } });
  render(<KasnakApp engine={engine} />);
  await waitFor(() => expect(document.querySelector('.k-properties .k-panel-scroll')).not.toBeNull());
  return engine;
}

const BRUSHES = ['Fill brush', 'Smooth brush', 'Path eraser', 'Join brush'];
const hint = () => document.querySelector('.k-tool-hint')?.textContent ?? '';

describe('brushes in the app', () => {
  it('sit with the pencil in the lines group (canvas first and studio)', async () => {
    for (const style of ['canvas', 'studio']) {
      await renderApp({ [SETTINGS.uiStyle]: style });
      await waitFor(() => expect(document.documentElement.dataset.uiStyle).toBe(style));
      const group = screen.getByRole('group', { name: 'Lines and satin' });
      const names = within(group)
        .getAllByRole('button')
        .map((b) => b.getAttribute('aria-label'));
      expect(names.slice(names.indexOf('Freehand'), names.indexOf('Freehand') + 5)).toEqual(['Freehand', ...BRUSHES]);
      cleanup();
    }
  });

  it('guided: the lines tab opens them', async () => {
    await renderApp({ [SETTINGS.uiStyle]: 'guided' });
    await waitFor(() => expect(document.documentElement.dataset.uiStyle).toBe('guided'));
    fireEvent.click(within(screen.getByRole('toolbar', { name: 'Tools' })).getByRole('button', { name: 'Lines and satin' }));
    const group = await screen.findByRole('group', { name: 'Lines and satin' });
    for (const name of BRUSHES) expect(within(group).getByRole('button', { name })).toBeTruthy();
    fireEvent.click(within(group).getByRole('button', { name: 'Path eraser' }));
    await waitFor(() => expect(hint()).toMatch(/cut that part away/));
  });

  it('shortcuts pick them; the hint and the options follow', async () => {
    await renderApp();
    const cases: [string, Partial<KeyboardEventInit>, RegExp][] = [
      ['Fill brush', { key: 'b', code: 'KeyB' }, /Paint a fill in the active thread/],
      ['Smooth brush', { key: 'S', code: 'KeyS', shiftKey: true }, /take the wobble out/],
      ['Path eraser', { key: 'x', code: 'KeyX' }, /cut that part away/],
      ['Join brush', { key: 'J', code: 'KeyJ', shiftKey: true }, /to join them/],
    ];
    for (const [name, key, text] of cases) {
      fireEvent.keyDown(window, key);
      await waitFor(() => expect(screen.getByRole('button', { name }).getAttribute('aria-pressed')).toBe('true'));
      expect(hint()).toMatch(text);
      const options = document.querySelector('.k-tool-options') as HTMLElement;
      expect(within(options).getByRole('slider', { name: 'Size' })).toBeTruthy();
      expect(!!within(options).queryByRole('slider', { name: 'Strength' })).toBe(name === 'Smooth brush');
      // the fill brush offers the "New fills" choice like the other closed-shape tools
      expect(!!within(options).queryByLabelText('New fills')).toBe(name === 'Fill brush');
    }
  });

  it('the size slider and [ ] change the brush', async () => {
    await renderApp();
    fireEvent.keyDown(window, { key: 'b', code: 'KeyB' });
    const slider = await screen.findByRole('slider', { name: 'Size' });
    fireEvent.change(slider, { target: { value: '10' } });
    expect((slider as HTMLInputElement).value).toBe('10');
    fireEvent.keyDown(window, { key: ']', code: 'BracketRight' });
    await waitFor(() => expect((screen.getByRole('slider', { name: 'Size' }) as HTMLInputElement).value).toBe('12'));
  });
});
