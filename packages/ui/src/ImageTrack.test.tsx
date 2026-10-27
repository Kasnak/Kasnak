// ui-shell (K1 image track): crop, adjustments and live colour preview in image → embroidery
// (AD-03, AD-04), thread chart (AD-05), click-to-digitize modes and refusals (IN-20).

import { afterEach, describe, expect, it, vi } from 'vitest';
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import type { AutoDigitizeOptions } from '@kasnak/engine-api';
import { KasnakApp } from './KasnakApp';
import { createMockEngine, type MockEngineOptions } from './testing/mockEngine';
import { Controller, SETTINGS } from './store/controller';
import { createAppStore } from './store/store';
import { createI18n } from './i18n';
import { installShell } from './shell/install';
import {
  dragCrop,
  effectiveCrop,
  IMAGE_PREFS_SETTING,
  PreviewScheduler,
  regionOptions,
  regionRefusal,
  sanitizeImagePrefs,
  setImagePrefs,
} from './shell/imageTrack';

afterEach(cleanup);

// jsdom has no blob URLs: the dialog needs them for the picture and the preview.
if (typeof URL.createObjectURL !== 'function') {
  let n = 0;
  URL.createObjectURL = () => 'blob:mock/' + ++n;
  URL.revokeObjectURL = () => undefined;
}

function png(w: number, h: number): Uint8Array {
  const b = new Uint8Array(33);
  b.set([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13, 0x49, 0x48, 0x44, 0x52]);
  const dv = new DataView(b.buffer);
  dv.setUint32(16, w);
  dv.setUint32(20, h);
  return b;
}

describe('image track helpers', () => {
  it('prefs are sanitised', () => {
    expect(sanitizeImagePrefs({ brightness: 3, contrast: -0.4, sharpen: -1, thread_chart: '', region_mode: 'zigzag' })).toEqual({
      brightness: 1,
      contrast: -0.4,
      sharpen: 0,
      thread_chart: null,
      region_mode: 'fill',
    });
    expect(sanitizeImagePrefs({ region_mode: 'centre_run', thread_chart: 'madeira' })).toMatchObject({ region_mode: 'centre_run', thread_chart: 'madeira' });
  });

  it('crop handles stay inside the image, keep a minimum size and fractional pixels', () => {
    const r = { x: 10, y: 10, width: 100, height: 50 };
    expect(dragCrop(r, 'se', 1000, 1000, 200, 100)).toEqual({ x: 10, y: 10, width: 190, height: 90 });
    expect(dragCrop(r, 'nw', 200, 0, 200, 100)).toMatchObject({ x: 102, width: 8 });
    expect(dragCrop(r, 'move', -50, 0.25, 200, 100)).toEqual({ x: 0, y: 10.25, width: 100, height: 50 });
    expect(dragCrop(r, 'e', 2.5, 99, 200, 100)).toEqual({ x: 10, y: 10, width: 102.5, height: 50 });
    expect(effectiveCrop({ x: 0, y: 0, width: 200, height: 100 }, 200, 100)).toBeNull();
    expect(effectiveCrop({ x: 1.234, y: 0, width: 150, height: 100 }, 200, 100)).toEqual({ x: 1.23, y: 0, width: 150, height: 100 });
  });

  it('engine refusals map to a remedy', () => {
    expect(regionRefusal('Invalid input: the region is about 12.4 mm wide: too wide for satin (up to 8 mm); use fill')).toEqual({ kind: 'tooWide', widthMm: 12.4, suggest: 'fill' });
    expect(regionRefusal('the region has no centre line long enough for a run (a round or very short shape); use fill or outline run')).toMatchObject({ kind: 'noCentre', suggest: 'outline_run' });
    expect(regionRefusal('No tracing image.')).toBeNull();
  });

  it('the preview scheduler starts at once, keeps one call in flight, and the latest options win', async () => {
    vi.useFakeTimers();
    try {
      const calls: number[] = [];
      const results: number[] = [];
      const resolvers: ((v: number) => void)[] = [];
      let clock = 0;
      const s = new PreviewScheduler<number, number>(
        (o) => {
          calls.push(o);
          return new Promise((r) => resolvers.push(r));
        },
        (r) => results.push(r),
        () => undefined,
        60,
        () => clock,
      );
      s.request(1); // warm-up: immediately
      expect(calls).toEqual([1]);
      s.request(2);
      s.request(3);
      s.request(4); // 2 and 3 are dropped
      expect(calls).toEqual([1]);
      clock = 100;
      resolvers[0](1);
      await vi.runAllTimersAsync();
      expect(calls).toEqual([1, 4]);
      s.request(5);
      clock = 120; // second call still in flight
      resolvers[1](4);
      await Promise.resolve();
      await Promise.resolve();
      // 5 waits for the 60 ms gap after the start of 4 (started at 100)
      expect(calls).toEqual([1, 4]);
      clock = 160;
      await vi.runAllTimersAsync();
      expect(calls).toEqual([1, 4, 5]);
      resolvers[2](5);
      await vi.runAllTimersAsync();
      expect(results).toEqual([1, 4, 5]);
      s.dispose();
    } finally {
      vi.useRealTimers();
    }
  });
});

async function renderApp(opts: MockEngineOptions = {}) {
  const engine = createMockEngine({ settings: { [SETTINGS.firstRun]: true }, ...opts });
  render(<KasnakApp engine={engine} />);
  await waitFor(() => expect(document.querySelector('.k-properties .k-panel-scroll')).not.toBeNull());
  return engine;
}

async function openDialog(engine: ReturnType<typeof createMockEngine>) {
  engine.mock.nextOpenFile = { name: 'logo.png', bytes: png(240, 240) };
  fireEvent.click(screen.getAllByRole('button', { name: /Image to embroidery/ })[0]);
  const dlg = await screen.findByRole('complementary', { name: 'Image to embroidery' }) // ui-fn (arrange/digitize): the function panel;
  fireEvent.click(within(dlg).getByRole('button', { name: /Choose an image/ }));
  await within(dlg).findByText('logo.png');
  return dlg;
}

describe('image → embroidery: live preview, adjustments, chart, crop', () => {
  it('warms the preview at once, follows the sliders and the chart, and passes everything to Make', async () => {
    const engine = await renderApp();
    const previews: Partial<AutoDigitizeOptions>[] = [];
    const origPreview = engine.previewColors!.bind(engine);
    engine.previewColors = (img, o) => {
      previews.push(o);
      return origPreview(img, o);
    };
    const made: Partial<AutoDigitizeOptions>[] = [];
    const origMake = engine.autoDigitize.bind(engine);
    engine.autoDigitize = (img, o) => {
      made.push(o);
      return origMake(img, o);
    };
    const dlg = await openDialog(engine);
    // warm-up call as soon as the picture is there
    await waitFor(() => expect(previews.length).toBeGreaterThanOrEqual(1));
    await waitFor(() => expect(within(dlg).getByRole('img', { name: 'Preview' })).toBeTruthy());
    expect(within(dlg).getByText(/3 colours/)).toBeTruthy();

    // contrast slider: previewed live, remembered on release
    const contrast = within(dlg).getAllByRole('slider', { name: 'Contrast' })[0];
    fireEvent.change(contrast, { target: { value: '40' } });
    await waitFor(() => expect(previews.at(-1)).toMatchObject({ contrast: 0.4 }));
    fireEvent.pointerUp(contrast);
    await waitFor(() => expect(engine.mock.settings.get(IMAGE_PREFS_SETTING)).toMatchObject({ contrast: 0.4 }));

    // thread chart: matched names under the preview
    fireEvent.change(within(dlg).getByRole('combobox', { name: 'Thread chart' }), { target: { value: 'mock-basic' } });
    await waitFor(() => expect(previews.at(-1)).toMatchObject({ thread_chart: 'mock-basic' }));
    await waitFor(() => expect(within(dlg).getAllByText(/^Mock /).length).toBeGreaterThan(0));

    // crop: the original view with handles (size from the image analysis in jsdom)
    fireEvent.click(within(dlg).getByRole('radio', { name: /Original/ }));
    const handle = await within(dlg).findByRole('button', { name: 'Bottom right corner of the crop' });
    fireEvent.keyDown(handle, { key: 'ArrowLeft', shiftKey: true });
    fireEvent.keyDown(handle, { key: 'ArrowUp' });
    await waitFor(() => expect(previews.at(-1)?.crop).toEqual({ x: 0, y: 0, width: 230, height: 239 }));
    expect(within(dlg).getByText('Crop 230 × 239 px')).toBeTruthy();

    await act(async () => {
      fireEvent.click(within(dlg).getByRole('button', { name: /Make embroidery/ }));
      await new Promise((r) => setTimeout(r, 30));
    });
    await waitFor(() => expect(made).toHaveLength(1));
    expect(made[0]).toMatchObject({ contrast: 0.4, brightness: 0, sharpen: 0, thread_chart: 'mock-basic', crop: { x: 0, y: 0, width: 230, height: 239 } });
    expect(engine.mock.settings.get(IMAGE_PREFS_SETTING)).toMatchObject({ thread_chart: 'mock-basic' });
  });

  it('without previewColors: no preview, the original with crop and the options still work', async () => {
    const engine = await renderApp({ previewColors: false });
    const dlg = await openDialog(engine);
    expect(within(dlg).queryByRole('radiogroup', { name: 'Picture view' })).toBeNull();
    expect(within(dlg).getByRole('combobox', { name: 'Thread chart' })).toBeTruthy();
    expect(within(dlg).getAllByRole('slider', { name: 'Brightness' }).length).toBeGreaterThan(0);
  });
});

describe('click-to-digitize modes (IN-20)', () => {
  async function setup(opts: MockEngineOptions = {}) {
    const engine = createMockEngine({ settings: { [SETTINGS.firstRun]: true }, ...opts });
    const store = createAppStore();
    const c = new Controller(engine, store, createI18n('en'));
    const uninstall = installShell(c);
    await c.init();
    await c.settled();
    await c.addBackdrop('a.png', png(100, 100));
    return { engine, store, c, uninstall };
  }

  it('passes the mode and the chart; a refusal becomes a toast whose action retries in the suggested mode', async () => {
    const { engine, store, c, uninstall } = await setup();
    const seen: Partial<AutoDigitizeOptions>[] = [];
    const orig = engine.digitizeBackdropRegion!.bind(engine);
    engine.digitizeBackdropRegion = (p, o) => {
      seen.push(o);
      if (o.region_mode === 'satin') return Promise.reject(new Error('Invalid input: the region is about 12.4 mm wide: too wide for satin (up to 8 mm); use fill'));
      return orig(p, o);
    };
    setImagePrefs(c, { region_mode: 'satin', thread_chart: 'mock-basic' });
    expect(regionOptions(store.getState())).toEqual({ region_mode: 'satin', thread_chart: 'mock-basic' });
    expect(await c.digitizeRegion({ x: 0, y: 0 })).toBe(false);
    const toast = store.getState().toasts.at(-1)!;
    expect(toast).toMatchObject({ kind: 'warning', message: 'This area is about 12.4 mm wide: too wide for satin (up to 8 mm).' });
    expect(toast.action?.label).toBe('Use fill');
    await act(async () => {
      toast.action!.run();
      await new Promise((r) => setTimeout(r, 20));
    });
    await c.settled();
    expect(seen.at(-1)).toMatchObject({ region_mode: 'fill', thread_chart: 'mock-basic' });
    expect(store.getState().imagePrefs.region_mode).toBe('fill');
    expect(engine.mock.getDesign().objects.some((o) => o.name === 'Region')).toBe(true);
    uninstall();
    c.dispose();
  });

  it('the region tool shows the mode chip (remembered)', async () => {
    const engine = await renderApp();
    const store = createAppStore();
    void store;
    engine.mock.nextOpenFile = { name: 'trace.png', bytes: png(100, 100) };
    fireEvent.click(screen.getByRole('button', { name: 'Tracing image' })); // ui-fixes (owner report 2026-10-26): a fold-away group
    fireEvent.click(screen.getAllByRole('button', { name: /Add tracing image/ })[0]);
    await waitFor(() => expect(engine.mock.getDesign().backdrop).toBeTruthy());
    const regionBtn = await within(screen.getByRole('toolbar', { name: 'Tools' })).findByRole('button', { name: 'Digitize region' });
    fireEvent.click(regionBtn);
    const chip = await screen.findByRole('radiogroup', { name: 'A click makes' });
    fireEvent.click(within(chip).getByRole('radio', { name: 'Centre run' }));
    await waitFor(() => expect(engine.mock.settings.get(IMAGE_PREFS_SETTING)).toMatchObject({ region_mode: 'centre_run' }));
  });
});
