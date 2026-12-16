// D-71: Kasnak's own title bar (desktop on Windows) and "Open containing folder" on a tab.

import { afterEach, describe, expect, it, vi } from 'vitest';
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import type { HostApi, WindowApi } from '@kasnak/engine-api';
import { KasnakApp } from '../../KasnakApp';
import { createMockEngine, type MockEngineOptions } from '../../testing/mockEngine';
import { SETTINGS } from '../../store/controller';

afterEach(cleanup);

function fakeWindow() {
  let listener: ((m: boolean) => void) | null = null;
  const win: WindowApi = {
    minimize: vi.fn(async () => undefined),
    toggleMaximize: vi.fn(async () => undefined),
    close: vi.fn(async () => undefined),
    startDragging: vi.fn(async () => undefined),
    isMaximized: vi.fn(async () => false),
    onMaximizedChange: (l) => {
      listener = l;
      return () => (listener = null);
    },
  };
  return { win, setMaximized: (m: boolean) => listener?.(m) };
}

async function renderApp(opts: MockEngineOptions & { win?: WindowApi } = {}) {
  const engine = createMockEngine({ settings: { [SETTINGS.firstRun]: true }, ...opts });
  if (opts.win) (engine.host as HostApi).window = opts.win;
  const utils = render(<KasnakApp engine={engine} />);
  await waitFor(() => expect(document.querySelector('.k-properties .k-panel-scroll')).not.toBeNull());
  return { engine, ...utils };
}

const titleBar = () => document.querySelector<HTMLElement>('.k-titlebar');
const designTab = () => within(screen.getByRole('tablist', { name: 'Open designs' })).getAllByRole('tab')[0];

describe('title bar (D-71)', () => {
  it('holds the tabs and the window buttons where the host draws no title bar', async () => {
    const { win, setMaximized } = fakeWindow();
    await renderApp({ win });
    const bar = titleBar()!;
    expect(bar).not.toBeNull();
    expect(document.querySelector('.kasnak-app')!.hasAttribute('data-titlebar')).toBe(true);
    // the tabs moved up from the canvas
    expect(within(bar).getByRole('tablist', { name: 'Open designs' })).toBeTruthy();
    expect(document.querySelector('.k-main .k-tabbar')).toBeNull();

    fireEvent.click(within(bar).getByRole('button', { name: 'Minimise' }));
    fireEvent.click(within(bar).getByRole('button', { name: 'Maximise' }));
    fireEvent.click(within(bar).getByRole('button', { name: 'Close' }));
    expect(win.minimize).toHaveBeenCalledTimes(1);
    expect(win.toggleMaximize).toHaveBeenCalledTimes(1);
    expect(win.close).toHaveBeenCalledTimes(1);

    act(() => setMaximized(true));
    expect(within(bar).getByRole('button', { name: 'Restore' })).toBeTruthy();
  });

  it('moves the window from its empty part, maximises on double-click, leaves tabs alone', async () => {
    const { win } = fakeWindow();
    await renderApp({ win });
    const drag = document.querySelector('.k-titlebar-drag')!;
    fireEvent.mouseDown(drag, { button: 0, detail: 1 });
    expect(win.startDragging).toHaveBeenCalledTimes(1);
    fireEvent.mouseDown(drag, { button: 0, detail: 2 });
    expect(win.toggleMaximize).toHaveBeenCalledTimes(1);
    // a tab or a right click does not move the window
    fireEvent.mouseDown(within(titleBar()!).getAllByRole('tab')[0], { button: 0, detail: 1 });
    fireEvent.mouseDown(drag, { button: 2, detail: 1 });
    expect(win.startDragging).toHaveBeenCalledTimes(1);
  });

  it('is absent where the system draws the title bar (web, other systems)', async () => {
    await renderApp({ platform: 'web' });
    expect(titleBar()).toBeNull();
    expect(document.querySelector('.kasnak-app')!.hasAttribute('data-titlebar')).toBe(false);
  });
});

describe('the page title on the web (D-114)', () => {
  it("is the page's own until there is a design", async () => {
    document.title = 'changed by an earlier test';
    await renderApp({ platform: 'web' });
    await waitFor(() => expect(document.title).toBe('')); // what the test page had when the UI loaded
    fireEvent.click(screen.getByRole('button', { name: /Add text/ }));
    await waitFor(() => expect(document.title).toBe('• Untitled design — Kasnak'));
  });
});

describe('Open containing folder (D-71)', () => {
  const openMenu = async () => {
    fireEvent.contextMenu(designTab());
    return screen.findByRole('menuitem', { name: /Open containing folder/ });
  };

  it('is greyed out until the design is saved, then shows the file in its folder', async () => {
    const { engine } = await renderApp();
    const item = await openMenu();
    expect(item.getAttribute('aria-disabled')).toBe('true');
    expect(item.textContent).toMatch(/not saved yet/);
    fireEvent.keyDown(document.activeElement ?? document.body, { key: 'Escape' });
    await waitFor(() => expect(screen.queryByRole('menuitem', { name: /Open containing folder/ })).toBeNull());

    fireEvent.keyDown(window, { key: 's', ctrlKey: true });
    await waitFor(() => expect(engine.mock.saved).toHaveLength(1));
    fireEvent.click(await openMenu());
    await waitFor(() => expect(engine.mock.revealed).toEqual(['C:/Mock/Untitled design.kas']));
  });

  it('is not offered where there are no folders to show (web)', async () => {
    await renderApp({ platform: 'web' });
    fireEvent.contextMenu(designTab());
    await screen.findByRole('menuitem', { name: /^Close tab/ });
    expect(screen.queryByRole('menuitem', { name: /Open containing folder/ })).toBeNull();
  });
});
