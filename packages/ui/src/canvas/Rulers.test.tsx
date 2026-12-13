// The ruler corner's gear (owner request 2026-12-13): a non-modal popover with the app-wide length
// unit (now with centimetres), rulers and grid; the ruler labels follow the unit.

import { afterEach, describe, expect, it } from 'vitest';
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { I18nextProvider } from 'react-i18next';
import { defaultStitch, type Design } from '@kasnak/engine-api';
import { KasnakApp } from '../KasnakApp';
import { AppContext } from '../app/context';
import { createI18n } from '../i18n';
import { createMockEngine } from '../testing/mockEngine';
import { Controller, SETTINGS } from '../store/controller';
import { createAppStore } from '../store/store';
import { makePathObject } from '../lib/objects';
import { rectanglePath } from '../lib/shapes';
import { Rulers } from './Rulers';

afterEach(cleanup);

// jsdom has no PointerEvent: without it the card's `button` never reaches the handlers.
if (typeof window.PointerEvent === 'undefined') {
  (window as unknown as { PointerEvent: typeof MouseEvent }).PointerEvent = class extends MouseEvent {};
}

const gear = () => screen.getByRole('button', { name: 'Ruler settings' });
const unitRadio = (name: string) => within(screen.getByRole('radiogroup', { name: 'Lengths in' })).getByRole('radio', { name });

describe('ruler corner settings', () => {
  it('the gear opens the popover; centimetres reach the size fields and are saved', async () => {
    const base = createMockEngine().mock.getDesign();
    const design: Design = { ...base, objects: [makePathObject(rectanglePath({ x: 10, y: -10 }, { x: 30, y: 10 }), 0, 'Petal', defaultStitch('fill'))] };
    const engine = createMockEngine({ design, settings: { [SETTINGS.firstRun]: true } });
    render(<KasnakApp engine={engine} />);
    await waitFor(() => expect(document.querySelector('.k-properties .k-panel-scroll')).not.toBeNull());
    const card = within(screen.getByRole('listbox', { name: 'Sewing order' })).getAllByRole('option')[0];
    fireEvent.pointerDown(card, { button: 0 });
    fireEvent.pointerUp(card, { button: 0 });
    const size = await screen.findByRole('group', { name: 'Position and size' });
    const w = () => within(size).getByRole('spinbutton', { name: 'W' }) as HTMLInputElement;
    expect(w().value).toBe('20');

    fireEvent.click(gear());
    const pop = await screen.findByRole('dialog', { name: 'Rulers and grid' });
    expect(within(pop).getByRole('switch', { name: 'Rulers' }).getAttribute('aria-checked')).toBe('true');
    expect(within(pop).getByRole('switch', { name: 'Automatic spacing' })).toBeTruthy();
    fireEvent.click(unitRadio('cm'));
    await waitFor(() => expect(w().value).toBe('2'));
    expect(w().parentElement?.textContent).toContain('cm');
    await waitFor(() => expect(engine.mock.settings.get('ui.units')).toBe('cm'));
    // stitch settings stay in millimetres in cm mode (no "0,04 cm")
    const spacing = screen.getAllByRole('spinbutton').find((el) => /Density \(row spacing\)/.test(el.getAttribute('aria-label') ?? ''));
    expect(spacing).toBeTruthy();
    expect(spacing!.parentElement?.textContent).toContain('mm');
    expect((spacing as HTMLInputElement).value).toBe('0.4');
    // typed centimetres are centimetres: 3 cm = 30 mm
    fireEvent.focus(w());
    fireEvent.change(w(), { target: { value: '3' } });
    fireEvent.keyDown(w(), { key: 'Enter' });
    fireEvent.blur(w());
    await waitFor(() => expect(within(size).getByRole('spinbutton', { name: 'H' }) as HTMLInputElement).toHaveProperty('value', '3'));

    // the grid switch is the app's grid toggle
    const grid = within(pop).getByRole('switch', { name: 'Grid' });
    const was = grid.getAttribute('aria-checked') === 'true';
    fireEvent.click(grid);
    await waitFor(() => expect(engine.mock.settings.get('ui.showGrid')).toBe(!was));
  });

  it('labels the ruler ticks in the unit: mm, cm, inch fractions', async () => {
    const engine = createMockEngine({ settings: { [SETTINGS.firstRun]: true } });
    const store = createAppStore();
    const i18n = createI18n('en');
    const c = new Controller(engine, store, i18n);
    await c.init();
    await c.settled();
    render(
      <I18nextProvider i18n={i18n}>
        <AppContext.Provider value={{ controller: c, store, engine }}>
          <Rulers />
        </AppContext.Provider>
      </I18nextProvider>,
    );
    // 4 px per mm on an 800 px canvas: −100 … 100 mm across
    act(() => store.setState({ view: { centerX: 0, centerY: 0, zoom: 4 }, viewport: { width: 800, height: 600 } }));
    const labels = () => [...document.querySelectorAll('.k-ruler-top .k-ruler-label')].map((x) => x.textContent);
    expect(labels()).toContain('20');
    expect(labels()).toContain('40');

    fireEvent.click(gear());
    fireEvent.click(unitRadio('cm'));
    await waitFor(() => expect(labels()).toContain('2'));
    expect(labels()).toContain('4');
    expect(labels()).not.toContain('40');

    fireEvent.click(unitRadio('inch ⅛'));
    await waitFor(() => expect(labels()).toContain('1/2'));
    expect(labels()).toContain('1 1/2');
  });
});
