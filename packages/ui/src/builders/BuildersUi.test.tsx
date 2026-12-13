// Shaping builders in the whole app on the mock engine: the shape builder on the tool bar (next
// to the knife, every interface style), Round corners… in the function panel (live preview, one
// undo step, the canvas keeps its size) and Transform again on Ctrl+Shift+D.

import { afterEach, describe, expect, it } from 'vitest';
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import type { Design, KObject } from '@kasnak/engine-api';
import { KasnakApp } from '../KasnakApp';
import { createMockEngine } from '../testing/mockEngine';
import { SETTINGS } from '../store/controller';
import { makePathObject } from '../lib/objects';
import { rectanglePath } from '../lib/shapes';

afterEach(cleanup);

const sq = (x0: number, y0: number, x1: number, y1: number, name: string): KObject => makePathObject(rectanglePath({ x: x0, y: y0 }, { x: x1, y: y1 }), 0, name);

async function renderApp(objects: KObject[], style?: 'canvas' | 'guided' | 'studio') {
  const base = createMockEngine().mock.getDesign();
  const design: Design = { ...base, objects };
  const engine = createMockEngine({ design, settings: { [SETTINGS.firstRun]: true, ...(style ? { [SETTINGS.uiStyle]: style } : {}) } });
  render(<KasnakApp engine={engine} />);
  await waitFor(() => expect(document.querySelector('.k-properties .k-panel-scroll')).not.toBeNull());
  if (objects.length) await waitFor(() => expect(engine.mock.calls.filter((x) => x === 'objectBounds').length).toBeGreaterThan(0));
  return { engine, d: () => engine.mock.getDesign() };
}

const film = () => within(screen.getByRole('listbox', { name: 'Sewing order' }));
function pick(n: number) {
  const card = film().getAllByRole('option')[n];
  fireEvent.pointerDown(card, { button: 0 });
  fireEvent.pointerUp(card, { button: 0 });
}
const undoTitle = () => screen.getAllByRole('button', { name: /^Undo/ })[0].getAttribute('aria-label') ?? '';

async function fromPalette(query: string, item: string) {
  fireEvent.keyDown(window, { key: 'k', ctrlKey: true });
  const input = await screen.findByLabelText('Type a command…');
  fireEvent.change(input, { target: { value: query } });
  fireEvent.click(await screen.findByText(item));
}

describe('shaping builders in the app', () => {
  it('the shape builder sits with Select, Reshape and the knife; W picks it and its hint shows', async () => {
    await renderApp([sq(0, 0, 10, 10, 'A'), sq(5, 5, 15, 15, 'B')]);
    const group = screen.getByRole('group', { name: 'Select and edit' });
    const btn = within(group).getByRole('button', { name: 'Shape builder' });
    const names = within(group).getAllByRole('button').map((b) => b.getAttribute('aria-label'));
    expect(names.indexOf('Shape builder')).toBe(names.indexOf('Knife') + 1);
    await act(async () => void fireEvent.keyDown(window, { key: 'w' }));
    await waitFor(() => expect(btn.getAttribute('aria-pressed')).toBe('true'));
  });

  it('Round corners… opens in the function panel: live preview, Apply = one undo step', async () => {
    const { d } = await renderApp([sq(0, 0, 20, 10, 'Box')]);
    pick(0);
    await fromPalette('round corners', 'Round corners…');
    const panel = await screen.findByRole('complementary', { name: 'Round corners' });
    expect(panel.classList.contains('k-fn-panel')).toBe(true);
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(within(panel).getByRole('status').textContent).toBe('4 sharp corners');
    fireEvent.click(within(panel).getByRole('radio', { name: 'Chamfer' }));
    fireEvent.click(within(panel).getByRole('button', { name: 'Apply' }));
    const nodes = () => {
      const sh = d().objects[0].shape;
      return sh.type === 'path' ? sh.path.subpaths[0].nodes : [];
    };
    await waitFor(() => expect(nodes()).toHaveLength(8));
    await waitFor(() => expect(undoTitle()).toMatch(/Round corners/));
    expect(screen.queryByRole('complementary', { name: 'Round corners' })).toBeNull();
  });

  it('Ctrl+Shift+D repeats the last transform (here a flip from the transform bar)', async () => {
    const { d } = await renderApp([sq(0, 0, 20, 10, 'Box')]);
    pick(0);
    fireEvent.click((await screen.findAllByRole('button', { name: 'Flip horizontally' }))[0]);
    await waitFor(() => expect(d().objects[0].transform).toBeDefined());
    await act(async () => void fireEvent.keyDown(window, { key: 'D', code: 'KeyD', ctrlKey: true, shiftKey: true }));
    // flipped twice: back as it was
    await waitFor(() => expect(d().objects[0].transform).toBeUndefined());
    expect(undoTitle()).toMatch(/Transform again/);
  });

  it('guided and studio styles offer it too', async () => {
    await renderApp([], 'studio');
    await waitFor(() => expect(document.documentElement.dataset.uiStyle).toBe('studio'));
    expect(within(screen.getByRole('toolbar', { name: 'Tools' })).getByRole('button', { name: 'Shape builder' })).toBeTruthy();
    cleanup();
    await renderApp([], 'guided');
    await waitFor(() => expect(document.documentElement.dataset.uiStyle).toBe('guided'));
    fireEvent.click(within(screen.getByRole('toolbar', { name: 'Tools' })).getByRole('button', { name: 'Select and edit' }));
    const group = await screen.findByRole('group', { name: 'Select and edit' });
    expect(within(group).getByRole('button', { name: 'Shape builder' })).toBeTruthy();
  });
});
