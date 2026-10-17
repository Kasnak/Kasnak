// Tab bar (D-39) — component tests.

import { afterEach, describe, expect, it } from 'vitest';
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import type { Design } from '@kasnak/engine-api';
import { KasnakApp } from './KasnakApp';
import { createMockEngine, type MockEngineOptions } from './testing/mockEngine';
import { SETTINGS } from './store/controller';
import { makePathObject } from './lib/objects';
import { rectanglePath } from './lib/shapes';
import { makeClipboard, serializeClipboard } from './lib/clipboard';

afterEach(cleanup);

function design(name: string): Design {
  const d = createMockEngine().mock.getDesign();
  d.meta.name = name;
  d.objects = [makePathObject(rectanglePath({ x: -10, y: -10 }, { x: 10, y: 10 }), 2, 'Red square')];
  return d;
}

async function renderApp(opts: MockEngineOptions = {}) {
  const engine = createMockEngine({ settings: { [SETTINGS.firstRun]: true }, ...opts });
  const utils = render(<KasnakApp engine={engine} />);
  await waitFor(() => expect(document.querySelector('.k-properties .k-panel-scroll')).not.toBeNull());
  return { engine, ...utils };
}

const tabs = () => within(screen.getByRole('tablist', { name: 'Open designs' })).getAllByRole('tab');
const click = (el: Element) => {
  fireEvent.pointerDown(el, { button: 0, clientX: 10 });
  fireEvent.pointerUp(el, { button: 0, clientX: 10 });
  fireEvent.click(el);
};

describe('tab bar (D-39)', () => {
  it('new tab, switch, keyboard shortcuts, dirty dot, close', async () => {
    await renderApp({ design: design('Roses') });
    expect(tabs().map((t) => t.textContent)).toEqual(['Roses']);
    fireEvent.click(screen.getByRole('button', { name: 'New tab' }));
    await waitFor(() => expect(tabs()).toHaveLength(2));
    expect(tabs()[1].getAttribute('aria-selected')).toBe('true');
    expect(tabs()[1].textContent).toBe('Untitled design');
    // the new tab is empty
    await screen.findByText('Objects appear here in the order they are sewn.');
    // click the first tab: its objects are back
    click(tabs()[0]);
    await waitFor(() => expect(tabs()[0].getAttribute('aria-selected')).toBe('true'));
    await screen.findAllByText('Red square');
    // Ctrl+T, Ctrl+Tab, Ctrl+1
    fireEvent.keyDown(window, { key: 't', ctrlKey: true });
    await waitFor(() => expect(tabs()).toHaveLength(3));
    fireEvent.keyDown(window, { key: 'Tab', ctrlKey: true });
    await waitFor(() => expect(tabs()[0].getAttribute('aria-selected')).toBe('true'));
    fireEvent.keyDown(window, { key: '3', ctrlKey: true });
    await waitFor(() => expect(tabs()[2].getAttribute('aria-selected')).toBe('true'));
    // Ctrl+W closes a clean tab without asking
    fireEvent.keyDown(window, { key: 'w', ctrlKey: true });
    await waitFor(() => expect(tabs()).toHaveLength(2));
    expect(screen.queryByRole('dialog')).toBeNull();
    // an edit shows the unsaved dot; closing then asks
    click(tabs()[0]);
    await waitFor(() => expect(tabs()[0].getAttribute('aria-selected')).toBe('true'));
    fireEvent.keyDown(window, { key: 'a', ctrlKey: true });
    fireEvent.keyDown(window, { key: 'Delete' });
    await waitFor(() => expect(within(tabs()[0]).getByRole('img', { name: 'Unsaved changes' })).toBeTruthy());
    fireEvent.click(screen.getByRole('button', { name: 'Close Roses' }));
    const dlg = await screen.findByRole('dialog', { name: 'Save changes?' });
    expect(within(dlg).getByText('“Roses” has changes that aren’t saved yet.')).toBeTruthy();
    fireEvent.click(within(dlg).getByRole('button', { name: 'Don’t save' }));
    await waitFor(() => expect(tabs()).toHaveLength(1));
    // middle click closes; the last tab stays (empty Untitled)
    fireEvent(tabs()[0].parentElement!, new MouseEvent('auxclick', { bubbles: true, button: 1 }));
    await waitFor(() => expect(tabs()).toHaveLength(1));
    expect(tabs()[0].textContent).toBe('Untitled design');
  });

  it('copy in one tab, Ctrl+V in another pastes with the threads (app clipboard fallback)', async () => {
    const { engine } = await renderApp({ design: design('Roses') });
    fireEvent.keyDown(window, { key: 'a', ctrlKey: true });
    await screen.findAllByText('Red square');
    fireEvent.keyDown(window, { key: 'c', ctrlKey: true });
    fireEvent.click(screen.getByRole('button', { name: 'New tab' }));
    await waitFor(() => expect(tabs()).toHaveLength(2));
    await act(async () => {
      fireEvent.keyDown(window, { key: 'v', ctrlKey: true });
      await new Promise((r) => setTimeout(r, 120));
    });
    await waitFor(() => expect(engine.mock.active().mock.getDesign().objects).toHaveLength(1));
    expect(engine.mock.active().mock.getDesign().objects[0].thread).toBe(2); // Red, reused
  });

  it('a paste event with objects copied in another window pastes them', async () => {
    const { engine } = await renderApp();
    const other = createMockEngine().mock.getDesign();
    other.palette = [{ color: '#ff00aa', name: 'Pink' }];
    const o = makePathObject(rectanglePath({ x: 0, y: 0 }, { x: 5, y: 5 }), 0, 'Pink square');
    other.objects = [o];
    const text = serializeClipboard(makeClipboard(other, [o], {}, 'x'));
    await act(async () => {
      fireEvent.paste(document, { clipboardData: { getData: () => text } });
      await new Promise((r) => setTimeout(r, 20));
    });
    await waitFor(() => expect(engine.mock.getDesign().objects).toHaveLength(1));
    expect(engine.mock.getDesign().palette.at(-1)?.name).toBe('Pink');
  });

  it('without createDocument there is no tab bar', async () => {
    await renderApp({ tabs: false });
    expect(screen.queryByRole('tablist')).toBeNull();
    expect(screen.queryByRole('button', { name: 'New tab' })).toBeNull();
  });
});
