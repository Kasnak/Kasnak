// Tracing backdrop (D-36) — component tests.

import { afterEach, describe, expect, it } from 'vitest';
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { KasnakApp } from './KasnakApp';
import { createMockEngine, type MockEngineOptions } from './testing/mockEngine';
import { SETTINGS } from './store/controller';

afterEach(cleanup);

const section = () => within(screen.getByRole('heading', { name: 'Tracing image' }).closest('section') as HTMLElement);

function png(w: number, h: number): Uint8Array {
  const b = new Uint8Array(33);
  b.set([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13, 0x49, 0x48, 0x44, 0x52]);
  const dv = new DataView(b.buffer);
  dv.setUint32(16, w);
  dv.setUint32(20, h);
  return b;
}

async function renderApp(opts: MockEngineOptions = {}) {
  const engine = createMockEngine({ settings: { [SETTINGS.firstRun]: true }, ...opts });
  const utils = render(<KasnakApp engine={engine} />);
  await waitFor(() => expect(document.querySelector('.k-properties .k-panel-scroll')).not.toBeNull());
  return { engine, ...utils };
}

describe('tracing image (D-36)', () => {
  it('design panel: add, opacity, unlock, digitize region, remove', async () => {
    const { engine } = await renderApp();
    engine.mock.nextOpenFile = { name: 'logo.png', bytes: png(400, 200) };
    // ui-fixes (owner report 2026-10-26): the Design panel's sections are fold-away groups
    fireEvent.click(screen.getByRole('button', { name: 'Tracing image' }));
    fireEvent.click(screen.getByRole('button', { name: 'Add tracing image…' }));
    await waitFor(() => expect(section().getByText('100 × 50 mm')).toBeTruthy());
    expect(engine.mock.getDesign().backdrop).toMatchObject({ width: 100, height: 50, locked: true, opacity: 0.5 });
    // the background draws it (an <image> under the stitches) once the asset is loaded
    // opacity
    const field = screen.getByRole('spinbutton', { name: 'Opacity' });
    fireEvent.focus(field);
    fireEvent.change(field, { target: { value: '80' } });
    fireEvent.keyDown(field, { key: 'Enter' });
    await waitFor(() => expect(engine.mock.getDesign().backdrop?.opacity).toBe(0.8));
    // unlock
    fireEvent.click(section().getByRole('switch', { name: 'Locked' }));
    await waitFor(() => expect(engine.mock.getDesign().backdrop?.locked).toBe(false));
    await screen.findByText('Drag the image, its corners or the round handle on the canvas.');
    // region mode (desktop)
    fireEvent.click(section().getByRole('button', { name: 'Digitize region' }));
    await waitFor(() => expect(document.querySelector('.k-tool-hint')?.textContent).toMatch(/colour area of the tracing image/));
    expect(screen.getByRole('spinbutton', { name: 'Colour tolerance' })).toBeTruthy();
    // remove (one undo step)
    fireEvent.click(screen.getByRole('button', { name: 'Remove' }));
    await waitFor(() => expect(engine.mock.getDesign().backdrop ?? null).toBeNull());
    fireEvent.keyDown(window, { key: 'z', ctrlKey: true });
    await waitFor(() => expect(engine.mock.getDesign().backdrop).toBeTruthy());
  });

  it('dropping an image asks: tracing image or image to embroidery', async () => {
    const { engine } = await renderApp();
    const canvas = screen.getByRole('application', { name: 'Design canvas' });
    const file = new File([png(50, 50) as BlobPart], 'sketch.png', { type: 'image/png' });
    if (typeof file.arrayBuffer !== 'function') Object.defineProperty(file, 'arrayBuffer', { value: async () => png(50, 50).buffer });
    await act(async () => {
      fireEvent.drop(canvas, { dataTransfer: { files: [file], types: ['Files'] } });
      await new Promise((r) => setTimeout(r, 20));
    });
    const dlg = await screen.findByRole('dialog', { name: 'Use this image' });
    expect(within(dlg).getByRole('button', { name: 'Image to embroidery' })).toBeTruthy();
    fireEvent.click(within(dlg).getByRole('button', { name: 'Use as tracing image' }));
    await waitFor(() => expect(engine.mock.getDesign().backdrop).toMatchObject({ width: 100, height: 100 }));
  });

  it('web: tracing images work, no region digitizing', async () => {
    const { engine } = await renderApp({ platform: 'web' });
    engine.mock.nextOpenFile = { name: 'logo.png', bytes: png(100, 100) };
    fireEvent.click(screen.getByRole('button', { name: 'Tracing image' })); // ui-fixes (owner report 2026-10-26): a fold-away group
    fireEvent.click(screen.getByRole('button', { name: 'Add tracing image…' }));
    await waitFor(() => expect(section().getByText('100 × 100 mm')).toBeTruthy());
    expect(screen.queryByRole('button', { name: 'Digitize region' })).toBeNull();
  });
});
