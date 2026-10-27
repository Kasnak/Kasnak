// Tool parity wave T1 — component tests: one per new tool, Add hole, skew, appliqué stages, EMB.

import { afterEach, describe, expect, it } from 'vitest';
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { defaultStitch, type Design } from '@kasnak/engine-api';
import { KasnakApp } from './KasnakApp';
import { createMockEngine, type MockEngineOptions } from './testing/mockEngine';
import { SETTINGS } from './store/controller';
import { makePathObject } from './lib/objects';
import { rectanglePath } from './lib/shapes';
import { decomposeAffine } from './lib/geometry';

afterEach(cleanup);

function squareDesign(stitch: 'fill' | 'applique' = 'fill'): Design {
  const d = createMockEngine().mock.getDesign();
  const sq = makePathObject(rectanglePath({ x: -20, y: -20 }, { x: 20, y: 20 }), 1, 'Big square');
  d.objects = [stitch === 'fill' ? sq : { ...sq, name: 'Patch', stitch: defaultStitch('applique') }];
  return d;
}

async function renderApp(opts: MockEngineOptions = {}) {
  const engine = createMockEngine({ settings: { [SETTINGS.firstRun]: true }, ...opts });
  const utils = render(<KasnakApp engine={engine} />);
  await waitFor(() => expect(document.querySelector('.k-properties .k-panel-scroll')).not.toBeNull());
  return { engine, ...utils };
}

const hint = () => document.querySelector('.k-tool-hint')?.textContent ?? '';

function selectFirstCard() {
  const card = within(screen.getByRole('listbox', { name: 'Sewing order' })).getAllByRole('option')[0];
  fireEvent.pointerDown(card, { button: 0 });
  fireEvent.pointerUp(card, { button: 0 });
}

describe('tool parity (T1)', () => {
  it('tool bar: grouped tools with name + shortcut; each new tool activates with its hint', async () => {
    await renderApp({ design: squareDesign() });
    const special = screen.getByRole('group', { name: 'Special' });
    expect(within(special).getByRole('button', { name: 'Manual stitches' })).toBeTruthy();
    expect(within(special).getByRole('button', { name: 'Appliqué' })).toBeTruthy();
    expect(within(screen.getByRole('group', { name: 'Lines and satin' })).getByRole('button', { name: 'Satin column (two rails)' })).toBeTruthy();
    expect(within(screen.getByRole('group', { name: 'Fills' })).getByRole('button', { name: 'Fill with holes' })).toBeTruthy();
    expect(screen.getByRole('group', { name: 'Select and edit' })).toBeTruthy();
    expect(screen.getByRole('group', { name: 'Lettering' })).toBeTruthy();

    const cases: [string, string, RegExp][] = [
      ['Satin column (two rails)', 'c', /first side of the column/],
      ['Fill with holes', 'o', /Draw the outline/],
      ['Manual stitches', 'u', /Click each needle point/],
      ['Appliqué', 'a', /Draw the fabric piece/],
    ];
    for (const [name, key, text] of cases) {
      const btn = screen.getByRole('button', { name });
      fireEvent.click(btn);
      await waitFor(() => expect(btn.getAttribute('aria-pressed')).toBe('true'));
      expect(hint()).toMatch(text);
      fireEvent.keyDown(window, { key: 'Escape' });
      await waitFor(() => expect(btn.getAttribute('aria-pressed')).toBe('false'));
      // the keyboard shortcut selects the same tool
      fireEvent.keyDown(window, { key });
      await waitFor(() => expect(btn.getAttribute('aria-pressed')).toBe('true'));
      fireEvent.keyDown(window, { key: 'Escape' });
    }
  });

  it('web edition hides the appliqué tool (advanced stitches)', async () => {
    await renderApp({ platform: 'web' });
    expect(screen.queryByRole('button', { name: 'Appliqué' })).toBeNull();
    expect(screen.getByRole('button', { name: 'Satin column (two rails)' })).toBeTruthy();
  });

  it('"Add hole" on a selected fill switches to the hole tool aimed at it', async () => {
    await renderApp({ design: squareDesign() });
    selectFirstCard();
    const btn = await screen.findByRole('button', { name: 'Add hole' });
    fireEvent.click(btn);
    await waitFor(() => expect(screen.getByRole('button', { name: 'Fill with holes' }).getAttribute('aria-pressed')).toBe('true'));
    expect(hint()).toMatch(/Draw a hole inside the selected shape/);
  });

  it('appliqué tool offers to convert the selected closed shape', async () => {
    const { engine } = await renderApp({ design: squareDesign() });
    selectFirstCard();
    await screen.findByRole('button', { name: 'Add hole' });
    fireEvent.click(screen.getByRole('button', { name: 'Appliqué' }));
    fireEvent.click(await screen.findByRole('button', { name: 'Make the selected shape an appliqué' }));
    await waitFor(() => expect(engine.mock.getDesign().objects[0].stitch.type).toBe('applique'));
  });

  it('sequence list shows an appliqué as one object with its three stages', async () => {
    await renderApp({ design: squareDesign('applique') });
    const card = within(screen.getByRole('listbox', { name: 'Sewing order' })).getAllByRole('option')[0];
    expect(card.getAttribute('title')).toMatch(/three stages.*machine stops/s);
    expect(within(card).getByRole('img', { name: 'Three stages with machine stops' })).toBeTruthy();
  });

  it('skew: handle mode toggle and the transform field (one undo step)', async () => {
    const { engine } = await renderApp({ design: squareDesign() });
    selectFirstCard();
    const handles = await screen.findByRole('radiogroup', { name: 'Handles' });
    const skewRadio = within(handles).getByRole('radio', { name: 'Skew' });
    fireEvent.click(skewRadio);
    await waitFor(() => expect(skewRadio.getAttribute('aria-checked')).toBe('true'));
    const field = screen.getByRole('spinbutton', { name: 'Skew' });
    fireEvent.focus(field);
    fireEvent.change(field, { target: { value: '20' } });
    fireEvent.keyDown(field, { key: 'Enter' });
    await waitFor(() => expect(decomposeAffine(engine.mock.getDesign().objects[0].transform).skew).toBeCloseTo(20));
    // the square's centre stays put
    const m = engine.mock.getDesign().objects[0].transform!;
    expect(m[4]).toBeCloseTo(0);
    expect(m[5]).toBeCloseTo(0);
    fireEvent.keyDown(window, { key: 'z', ctrlKey: true });
    await waitFor(() => expect(engine.mock.getDesign().objects[0].transform ?? null).toBeNull());
  });

  it('EMB (desktop): shows the preview and metadata, never opens it, offers to digitize the preview', async () => {
    const { engine } = await renderApp({ design: squareDesign() });
    engine.mock.nextOpenFile = { name: 'rose.emb', bytes: new Uint8Array([1, 2, 3]) };
    await act(async () => {
      fireEvent.keyDown(window, { key: 'o', ctrlKey: true });
    });
    const dialog = await screen.findByRole('dialog', { name: 'rose.emb: preview only' });
    expect(within(dialog).getByText('Rose badge')).toBeTruthy();
    expect(within(dialog).getByText('Mock Studio')).toBeTruthy();
    expect(within(dialog).getByText(/encrypted by its vendor/)).toBeTruthy();
    expect(within(dialog).getByText(/export the design as VP3, DST or PES/)).toBeTruthy();
    expect(engine.mock.calls).toContain('readEmb');
    expect(engine.mock.calls).not.toContain('openFile');
    // the open document is untouched
    expect(engine.mock.getDesign().objects).toHaveLength(1);
    fireEvent.click(within(dialog).getByRole('button', { name: 'Digitize this preview' }));
    const digitize = await screen.findByRole('complementary', { name: 'Image to embroidery' }) // ui-fn (arrange/digitize): the function panel;
    expect(within(digitize).getByText(/small preview stored in the EMB file/)).toBeTruthy();
    expect(within(digitize).getByText('rose.jpg')).toBeTruthy();
  });

  it('EMB (web, no readEmb): explanation only, Close', async () => {
    const { engine } = await renderApp({ platform: 'web' });
    const opensBefore = engine.mock.calls.filter((x) => x === 'openFile').length; // the new document's own setup
    engine.mock.nextOpenFile = { name: 'logo.EMB', bytes: new Uint8Array([1]) };
    await act(async () => {
      fireEvent.keyDown(window, { key: 'o', ctrlKey: true });
    });
    const dialog = await screen.findByRole('dialog', { name: 'logo.EMB: preview only' });
    expect(within(dialog).getByText(/encrypted by its vendor/)).toBeTruthy();
    expect(within(dialog).queryByRole('button', { name: 'Digitize this preview' })).toBeNull();
    expect(engine.mock.calls.filter((x) => x === 'openFile')).toHaveLength(opensBefore);
    // the footer button (the header × is also called Close)
    fireEvent.click(within(dialog).getAllByRole('button', { name: 'Close' }).at(-1)!);
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
  });
});
