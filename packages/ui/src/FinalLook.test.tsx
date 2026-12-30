// Final look (with the product preview of D-37 as its garment scene): math helpers and the view.

import { afterEach, describe, expect, it } from 'vitest';
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { getGarment } from '@kasnak/garments';
import type { Design } from '@kasnak/engine-api';
import { KasnakApp } from './KasnakApp';
import { createMockEngine, type MockEngineOptions } from './testing/mockEngine';
import { SETTINGS } from './store/controller';
import { makePathObject } from './lib/objects';
import { rectanglePath } from './lib/shapes';
import { applyMatrix, calibrate, compose, fitBounds, invertPoint, photoMatrix, productName } from './lib/preview';
import { bestPlacement } from './components/preview/FinalLook';

afterEach(cleanup);

describe('preview math', () => {
  it('fits bounds, composes matrices, maps a photo and calibrates', () => {
    const f = fitBounds({ minX: 0, minY: 0, maxX: 100, maxY: 50 }, 220, 220, 10);
    expect(f.zoom).toBeCloseTo(2);
    expect(f.ox).toBeCloseTo(10);
    expect(f.oy).toBeCloseTo(60);
    const m = compose([2, 0, 0, 2, 10, 10], [1, 0, 0, 1, 5, 0]);
    expect(applyMatrix(m, { x: 1, y: 1 })).toEqual({ x: 22, y: 12 });
    // a 20×10 mm design centred on photo pixel (300,200) at 4 px/mm
    const pm = photoMatrix({ minX: 0, minY: 0, maxX: 20, maxY: 10 }, { x: 300, y: 200 }, 4, 0);
    expect(applyMatrix(pm, { x: 10, y: 5 })).toEqual({ x: 300, y: 200 });
    expect(applyMatrix(pm, { x: 20, y: 5 })).toEqual({ x: 340, y: 200 });
    expect(calibrate({ x: 0, y: 0 }, { x: 300, y: 400 }, 100)).toBe(5);
    expect(calibrate({ x: 0, y: 0 }, { x: 1, y: 0 }, 100)).toBeNull();
    expect(productName('T-shirt (front)')).toBe('T-shirt');
    expect(productName('Tişört (ön)')).toBe('Tişört');
    expect(productName('Handkerchief / napkin')).toBe('Handkerchief / napkin');
  });

  it('inverts a rotated, scaled placement', () => {
    const m = compose([2, 0, 0, 2, 10, 20], photoMatrix({ minX: 0, minY: 0, maxX: 20, maxY: 10 }, { x: 50, y: 40 }, 3, 30));
    const q = invertPoint(m, applyMatrix(m, { x: 7, y: -4 }));
    expect(q.x).toBeCloseTo(7);
    expect(q.y).toBeCloseTo(-4);
  });

  it('starts on a placement the design fits', () => {
    const tee = getGarment('tshirt-front')!;
    expect(bestPlacement(tee, { minX: 0, minY: 0, maxX: 90, maxY: 90 })).toBe('left-chest');
    expect(bestPlacement(tee, { minX: 0, minY: 0, maxX: 200, maxY: 120 })).toBe('centre-chest');
  });
});

function design(size: number): Design {
  const d = createMockEngine().mock.getDesign();
  d.objects = [makePathObject(rectanglePath({ x: -size / 2, y: -size / 2 }, { x: size / 2, y: size / 2 }), 2, 'Patch')];
  return d;
}

async function renderApp(opts: MockEngineOptions = {}) {
  const engine = createMockEngine({ settings: { [SETTINGS.firstRun]: true }, design: design(90), ...opts });
  render(<KasnakApp engine={engine} />);
  await waitFor(() => expect(document.querySelector('.k-properties .k-panel-scroll')).not.toBeNull());
  await screen.findAllByText('Patch');
  return engine;
}

/** Open the view from the top bar button; returns the button and the dialog. */
async function openFinalLook() {
  const button = within(document.querySelector('.k-topbar') as HTMLElement).getByRole('button', { name: 'Final look' });
  await waitFor(() => expect((button as HTMLButtonElement).disabled).toBe(false));
  button.focus();
  fireEvent.click(button);
  const dlg = await screen.findByRole('dialog', { name: 'Final look' });
  return { button, dlg };
}

const scale = (dlg: HTMLElement) => dlg.querySelector('.k-final-zoom-value')?.textContent;

describe('final look', () => {
  it('opens full-window on fabric from the top bar button, with no editing chrome; Esc returns to editing', async () => {
    await renderApp();
    const { button, dlg } = await openFinalLook();
    expect(dlg.classList.contains('k-modal-full')).toBe(true);
    const strip = within(dlg).getByRole('radiogroup', { name: 'Show on' });
    expect(within(strip).getByRole('radio', { name: 'On fabric' }).getAttribute('aria-checked')).toBe('true');
    expect(within(dlg).getByRole('img', { name: 'The finished design on fabric' })).toBeTruthy();
    // focus moved into the view
    expect(dlg.contains(document.activeElement)).toBe(true);
    // desktop: realistic render, no web note
    expect(within(dlg).queryByText(/realistic thread view is in the desktop app/)).toBeNull();
    fireEvent.keyDown(document.activeElement ?? document.body, { key: 'Escape' });
    await waitFor(() => expect(screen.queryByRole('dialog', { name: 'Final look' })).toBeNull());
    await waitFor(() => expect(document.activeElement).toBe(button));
  });

  it('opens from its shortcut (Alt+Shift+P), and "Preview on product" opens it on the garment scene', async () => {
    await renderApp();
    fireEvent.keyDown(window, { key: 'P', code: 'KeyP', altKey: true, shiftKey: true });
    let dlg = await screen.findByRole('dialog', { name: 'Final look' });
    expect(within(dlg).getByRole('radio', { name: 'On fabric' }).getAttribute('aria-checked')).toBe('true');
    fireEvent.keyDown(document.activeElement ?? document.body, { key: 'Escape' });
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    // the palette finds both commands
    fireEvent.keyDown(window, { key: 'k', ctrlKey: true });
    fireEvent.change(await screen.findByLabelText('Type a command…'), { target: { value: 'Preview on product' } });
    fireEvent.click(await screen.findByText('Preview on product'));
    dlg = await screen.findByRole('dialog', { name: 'Final look' });
    expect(within(dlg).getByRole('radio', { name: 'T-shirt' }).getAttribute('aria-checked')).toBe('true');
  });

  it('switches scenes: garments with placements and the fits / too-large hint, colours, my photo; arrow keys walk the strip', async () => {
    await renderApp();
    const { dlg } = await openFinalLook();
    const strip = within(dlg).getByRole('radiogroup', { name: 'Show on' });
    fireEvent.click(within(strip).getByRole('radio', { name: 'T-shirt' }));
    expect(within(strip).getByRole('radio', { name: 'T-shirt' }).getAttribute('aria-checked')).toBe('true');
    const placements = within(dlg).getByRole('radiogroup', { name: 'Placement' });
    expect(within(placements).getByRole('radio', { name: /Left chest/ }).getAttribute('aria-checked')).toBe('true');
    expect(within(dlg).getByRole('status').textContent).toMatch(/^Fits: the design is 90 × 90 mm/);
    // the back of the T-shirt
    fireEvent.click(within(dlg).getByRole('radio', { name: 'Back' }));
    await waitFor(() => expect(within(dlg).getByRole('radio', { name: /Back yoke|Full back/, checked: true })).toBeTruthy());
    // a cap: too large, with the scale that would fit
    fireEvent.click(within(strip).getByRole('radio', { name: 'Cap' }));
    await waitFor(() => expect(within(dlg).getByRole('status').textContent).toMatch(/Too large for this placement.*61 %/));
    // fabric colour
    const navy = within(dlg).getByRole('radio', { name: 'Navy' });
    fireEvent.click(navy);
    expect(navy.getAttribute('aria-checked')).toBe('true');
    // the keyboard: one tab stop, arrows move the choice
    const cap = within(strip).getByRole('radio', { name: 'Cap' });
    expect(cap.tabIndex).toBe(0);
    fireEvent.keyDown(cap, { key: 'ArrowLeft' });
    const before = within(strip).getAllByRole('radio').find((r) => r.getAttribute('aria-checked') === 'true')!;
    expect(before).not.toBe(cap);
    expect(document.activeElement).toBe(before);
    fireEvent.keyDown(before, { key: 'Home' });
    expect(within(strip).getByRole('radio', { name: 'On fabric' }).getAttribute('aria-checked')).toBe('true');
    // own photo
    fireEvent.click(within(strip).getByRole('radio', { name: 'My photo' }));
    expect(within(dlg).getAllByRole('button', { name: /Choose a photo/ }).length).toBeGreaterThan(0);
  });

  it('zoom buttons: true size, 2× and 4× close-ups and back to fit', async () => {
    await renderApp();
    const { dlg } = await openFinalLook();
    const zoom = within(dlg).getByRole('group', { name: 'Zoom' });
    const fit = scale(dlg);
    fireEvent.click(within(zoom).getByRole('button', { name: '4× close-up' }));
    expect(scale(dlg)).toBe('400 %');
    expect(within(zoom).getByRole('button', { name: '4× close-up' }).getAttribute('aria-pressed')).toBe('true');
    fireEvent.click(within(zoom).getByRole('button', { name: '2× close-up' }));
    expect(scale(dlg)).toBe('200 %');
    fireEvent.click(within(zoom).getByRole('button', { name: 'True size' }));
    expect(scale(dlg)).toBe('100 %');
    fireEvent.click(within(zoom).getByRole('button', { name: 'Fit' }));
    expect(scale(dlg)).toBe(fit);
    // the keyboard on the picture zooms too
    fireEvent.keyDown(within(dlg).getByRole('img'), { key: '+' });
    expect(within(zoom).getByRole('button', { name: 'Fit' }).getAttribute('aria-pressed')).toBe('false');
    // on a garment the close-up is the placement's stitches at 4× real size
    fireEvent.click(within(dlg).getByRole('radio', { name: 'T-shirt' }));
    expect(within(zoom).getByRole('button', { name: 'Fit' }).getAttribute('aria-pressed')).toBe('true');
    fireEvent.click(within(zoom).getByRole('button', { name: '4× close-up' }));
    expect(scale(dlg)).toBe('400 %');
  });

  it('exports the current scene as PNG', async () => {
    const engine = await renderApp();
    const { dlg } = await openFinalLook();
    // a canvas for this test (jsdom draws nothing): every call answers, toBlob gives a PNG
    const fake: object = new Proxy(() => undefined, {
      get: (_t, k) => (k === 'valueOf' ? () => 0 : k === 'toString' ? () => '' : typeof k === 'symbol' || k === 'then' ? undefined : fake),
      apply: () => fake,
      set: () => true,
    });
    const proto = HTMLCanvasElement.prototype;
    const { getContext, toBlob } = proto;
    proto.getContext = ((type: string) => (type === '2d' ? fake : null)) as unknown as typeof getContext;
    proto.toBlob = function (cb: BlobCallback) {
      cb({ arrayBuffer: async () => new Uint8Array([137, 80, 78, 71]).buffer } as Blob); // jsdom's Blob has no arrayBuffer()
    };
    try {
      fireEvent.click(within(dlg).getByRole('button', { name: /Export mock-up PNG/ }));
      await waitFor(() => expect(engine.mock.saved.at(-1)?.name).toMatch(/-fabric\.png$/));
      expect(Array.from(engine.mock.saved.at(-1)!.data)).toEqual([137, 80, 78, 71]);
      fireEvent.click(within(dlg).getByRole('radio', { name: 'T-shirt' }));
      await act(async () => {
        fireEvent.click(within(dlg).getByRole('button', { name: /Export mock-up PNG/ }));
      });
      await waitFor(() => expect(engine.mock.saved.at(-1)?.name).toMatch(/-tshirt-front\.png$/));
      engine.host.saveFile = () => Promise.reject(new Error('the disk is full'));
      fireEvent.click(within(dlg).getByRole('button', { name: /Export mock-up PNG/ }));
      await screen.findByText(/the disk is full/); // a save that fails is told
    } finally {
      proto.getContext = getContext;
      proto.toBlob = toBlob;
    }
  });

  it('shows the final product by default (the top stitching), and every stitch on request', async () => {
    const engine = await renderApp();
    const { dlg } = await openFinalLook();
    await waitFor(() => expect(engine.mock.calls).toContain('topPattern'));
    const all = within(dlg).getByRole('switch', { name: 'Show all stitches' });
    expect(all.getAttribute('aria-checked')).toBe('false');
    expect(within(dlg).getByText(/Off: only the stitching the finished piece shows/)).toBeTruthy();
    const asked = engine.mock.calls.filter((c) => c === 'topPattern').length;
    fireEvent.click(all);
    expect(all.getAttribute('aria-checked')).toBe('true');
    // back to the final product: the top stitching of this pattern is kept, not fetched again
    fireEvent.click(all);
    expect(all.getAttribute('aria-checked')).toBe('false');
    expect(engine.mock.calls.filter((c) => c === 'topPattern').length).toBe(asked);
  });

  it('web edition: the best render there, with a one-line note about the desktop app', async () => {
    await renderApp({ platform: 'web' });
    const { dlg } = await openFinalLook();
    expect(within(dlg).getByText(/Flat view: the realistic thread view is in the desktop app\./)).toBeTruthy();
  });
});
