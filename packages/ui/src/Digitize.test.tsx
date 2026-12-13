// Image → embroidery: style, line art and contour options (remembered), and the region tool's contour.

import { afterEach, describe, expect, it } from 'vitest';
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import type { AutoDigitizeOptions } from '@kasnak/engine-api';
import { KasnakApp } from './KasnakApp';
import { createMockEngine } from './testing/mockEngine';
import { SETTINGS } from './store/controller';
import { DEFAULT_DIGITIZE_PREFS, sanitizeDigitizePrefs } from './lib/digitizePrefs';
import { createI18n } from './i18n';
import { Controller } from './store/controller';
import { createAppStore } from './store/store';

afterEach(cleanup);

function png(w: number, h: number): Uint8Array {
  const b = new Uint8Array(33);
  b.set([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13, 0x49, 0x48, 0x44, 0x52]);
  const dv = new DataView(b.buffer);
  dv.setUint32(16, w);
  dv.setUint32(20, h);
  return b;
}

describe('digitize prefs', () => {
  it('sanitizes stored values', () => {
    expect(sanitizeDigitizePrefs(null)).toEqual(DEFAULT_DIGITIZE_PREFS);
    expect(sanitizeDigitizePrefs({ style: 'photo', outline_color: '#ABCDEF', outline_width_mm: 50, line_art: 'maybe' })).toMatchObject({
      style: 'photo',
      outline_color: '#abcdef',
      outline_width_mm: 0.9,
      line_art: 'auto',
    });
  });
});

describe('image → embroidery options', () => {
  it('style, line art and contour reach the engine and are remembered', async () => {
    const engine = createMockEngine({ settings: { [SETTINGS.firstRun]: true } });
    const seen: Partial<AutoDigitizeOptions>[] = [];
    const orig = engine.autoDigitize.bind(engine);
    engine.autoDigitize = (img, o) => {
      seen.push(o);
      return orig(img, o);
    };
    render(<KasnakApp engine={engine} />);
    await waitFor(() => expect(document.querySelector('.k-properties .k-panel-scroll')).not.toBeNull());
    engine.mock.nextOpenFile = { name: 'logo.png', bytes: png(200, 100) };
    fireEvent.click(screen.getAllByRole('button', { name: /Image to embroidery/ })[0]);
    const dlg = await screen.findByRole('complementary', { name: 'Image to embroidery' }) // ui-fn (arrange/digitize): the function panel;
    fireEvent.click(within(dlg).getByRole('button', { name: /Choose an image/ }));
    await within(dlg).findByText('logo.png');

    const style = within(dlg).getByRole('radiogroup', { name: 'Style' });
    fireEvent.click(within(style).getByRole('radio', { name: 'Illustration' }));
    expect(within(dlg).getByText(/Drawings with shading/)).toBeTruthy();
    fireEvent.change(within(dlg).getByRole('combobox', { name: 'Outlines from the drawing' }), { target: { value: 'on' } });
    // contour options only while the switch is on
    expect(within(dlg).queryByRole('combobox', { name: 'Contour stitch' })).toBeNull();
    fireEvent.click(within(dlg).getByRole('switch', { name: 'Add contour' }));
    fireEvent.change(await within(dlg).findByRole('combobox', { name: 'Contour stitch' }), { target: { value: 'satin' } });
    const width = await within(dlg).findByRole('spinbutton', { name: 'Contour width' });
    fireEvent.focus(width);
    fireEvent.change(width, { target: { value: '2' } });
    fireEvent.keyDown(width, { key: 'Enter' });
    // colour: a palette thread
    fireEvent.click(within(dlg).getByRole('button', { name: /Contour colour: Auto/ }));
    fireEvent.click(await screen.findByRole('option', { name: 'Red' }));

    await act(async () => {
      fireEvent.click(within(dlg).getByRole('button', { name: /Make embroidery/ }));
      await new Promise((r) => setTimeout(r, 50));
    });
    await waitFor(() => expect(seen).toHaveLength(1));
    expect(seen[0]).toMatchObject({ style: 'illustration', line_art: 'on', outlines: true, outline_style: 'satin', outline_width_mm: 2 });
    expect(seen[0].outline_color).toMatch(/^#[0-9a-f]{6}$/);
    await waitFor(() => expect(engine.mock.getDesign().objects.some((o) => o.name === 'Contour' && o.stitch.type === 'satin')).toBe(true));
    // remembered for the next time
    expect(engine.mock.settings.get(SETTINGS.digitize)).toMatchObject({ style: 'illustration', outlines: true, outline_style: 'satin' });
  });

  it('portrait (faceless) is sized by its height, without background or line-art options', async () => {
    const engine = createMockEngine({ settings: { [SETTINGS.firstRun]: true } });
    const seen: Partial<AutoDigitizeOptions>[] = [];
    const orig = engine.autoDigitize.bind(engine);
    engine.autoDigitize = (img, o) => {
      seen.push(o);
      return orig(img, o);
    };
    render(<KasnakApp engine={engine} />);
    await waitFor(() => expect(document.querySelector('.k-properties .k-panel-scroll')).not.toBeNull());
    engine.mock.nextOpenFile = { name: 'us.jpg', bytes: png(300, 400) };
    fireEvent.click(screen.getAllByRole('button', { name: /Image to embroidery/ })[0]);
    const dlg = await screen.findByRole('complementary', { name: 'Image to embroidery' });
    fireEvent.click(within(dlg).getByRole('button', { name: /Choose an image/ }));
    await within(dlg).findByText('us.jpg');
    fireEvent.click(within(within(dlg).getByRole('radiogroup', { name: 'Style' })).getByRole('radio', { name: 'Portrait (faceless)' }));
    expect(within(dlg).getByText(/background removed, flat hair/)).toBeTruthy();
    expect(within(dlg).getByRole('spinbutton', { name: 'Design height' })).toBeTruthy();
    expect(within(dlg).queryByRole('spinbutton', { name: 'Design width' })).toBeNull();
    expect(within(dlg).queryByRole('switch', { name: 'Remove background' })).toBeNull();
    expect(within(dlg).queryByRole('combobox', { name: 'Outlines from the drawing' })).toBeNull();
    await act(async () => {
      fireEvent.click(within(dlg).getByRole('button', { name: /Make embroidery/ }));
      await new Promise((r) => setTimeout(r, 50));
    });
    await waitFor(() => expect(seen).toHaveLength(1));
    expect(seen[0]).toMatchObject({ style: 'portrait', height_mm: 90 });
    expect(engine.mock.settings.get(SETTINGS.digitize)).toMatchObject({ style: 'portrait' });
  });

  it('the region tool uses the same contour choices', async () => {
    const engine = createMockEngine({ settings: { [SETTINGS.firstRun]: true, [SETTINGS.digitize]: { outlines: true, outline_style: 'run', outline_color: '#112233' } } });
    const store = createAppStore();
    const c = new Controller(engine, store, createI18n('en'));
    await c.init();
    await c.settled();
    await c.addBackdrop('a.png', png(100, 100));
    expect(await c.digitizeRegion({ x: 0, y: 0 })).toBe(true);
    const d = engine.mock.getDesign();
    const contour = d.objects.find((o) => o.name === 'Contour')!;
    expect(contour.stitch).toMatchObject({ type: 'run', repeats: 1 });
    expect(d.palette[contour.thread].color).toBe('#112233');
    c.dispose();
  });
});
