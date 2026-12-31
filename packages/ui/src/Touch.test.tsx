// Phones and tablets (D-121): what fingers and a pen do on the canvas.

import { afterEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { KasnakApp } from './KasnakApp';
import { reach, setFinger } from './lib/fingers';
import { rectanglePath } from './lib/shapes';
import { makePathObject } from './lib/objects';
import { pinchBy, screenToWorld } from './lib/view';
import { SETTINGS } from './store/controller';
import { createMockEngine } from './testing/mockEngine';

afterEach(() => {
  cleanup();
  setFinger(false);
});

// jsdom has no PointerEvent: a mouse event of that type carries the pointer's fields.
function pointer(type: string, id: number, x: number, y: number, pointerType = 'touch') {
  const e = new MouseEvent(`pointer${type}`, { bubbles: true, button: type === 'move' ? -1 : 0, clientX: x, clientY: y });
  Object.assign(e, { pointerId: id, pointerType });
  fireEvent(screen.getByRole('application', { name: 'Design canvas' }), e);
}

async function renderApp(tool: string) {
  render(<KasnakApp engine={createMockEngine({ settings: { [SETTINGS.firstRun]: true } })} />);
  await waitFor(() => expect(document.querySelector('.k-properties .k-panel-scroll')).not.toBeNull());
  fireEvent.keyDown(window, { key: tool });
}
const zoom = () => document.querySelector('.k-status-zoom')!.textContent;
const points = () => document.querySelectorAll('.k-trace-node').length;

describe('fingers and pen on the canvas', () => {
  it('two fingers keep the design under them', () => {
    const size = { width: 400, height: 300 };
    const from = [{ x: 100, y: 100 }, { x: 200, y: 100 }] as [{ x: number; y: number }, { x: number; y: number }];
    const to = [{ x: 80, y: 140 }, { x: 280, y: 140 }] as typeof from;
    const view = { centerX: 3, centerY: -4, zoom: 2 };
    const next = pinchBy(view, size, from, to);
    expect(next.zoom).toBeCloseTo(4);
    for (const i of [0, 1]) {
      const a = screenToWorld(view, size, from[i]);
      const b = screenToWorld(next, size, to[i]);
      expect(b.x).toBeCloseTo(a.x);
      expect(b.y).toBeCloseTo(a.y);
    }
  });

  it('a field on the canvas keeps the menu of the system, the canvas its own', async () => {
    render(<KasnakApp engine={createMockEngine({ settings: { [SETTINGS.firstRun]: true } })} />);
    await waitFor(() => expect(document.querySelector('.k-properties .k-panel-scroll')).not.toBeNull());
    const canvas = screen.getByRole('application', { name: 'Design canvas' });
    const field = canvas.appendChild(document.createElement('input'));
    expect(fireEvent.contextMenu(field)).toBe(true); // nothing prevents the menu of the system
    expect(screen.queryByRole('menu')).toBeNull();
    vi.useFakeTimers();
    fireEvent(field, Object.assign(new MouseEvent('pointerdown', { bubbles: true }), { pointerId: 1, pointerType: 'touch' }));
    vi.advanceTimersByTime(1000);
    vi.useRealTimers();
    expect(screen.queryByRole('menu')).toBeNull();
    fireEvent.contextMenu(canvas);
    expect(await screen.findByRole('menu')).toBeTruthy();
  });

  it('a tap is a click for the tool; a pinch zooms and places nothing', async () => {
    await renderApp('l');
    pointer('down', 1, 200, 150);
    expect(points()).toBe(0); // a second finger may still follow
    pointer('up', 1, 202, 151);
    await waitFor(() => expect(points()).toBe(1));
    expect(reach(8)).toBe(16);

    const before = zoom();
    pointer('down', 1, 100, 100);
    pointer('down', 2, 200, 100);
    pointer('move', 2, 400, 100);
    pointer('up', 2, 400, 100);
    pointer('move', 1, 160, 160); // the finger that stays does not draw
    pointer('up', 1, 160, 160);
    await waitFor(() => expect(zoom()).not.toBe(before));
    expect(points()).toBe(1);
  });

  it('Done and Cancel stand in for Enter and Esc, first in the options bar', async () => {
    const engine = createMockEngine({ settings: { [SETTINGS.firstRun]: true, 'ui.touch': true } });
    render(<KasnakApp engine={engine} />);
    await waitFor(() => expect(document.querySelector('.kasnak-app[data-touch]')).not.toBeNull());
    fireEvent.keyDown(window, { key: 'j' });
    expect(screen.queryByRole('button', { name: 'Done' })).toBeNull();
    const tap = (x: number, y: number) => {
      pointer('down', 1, x, y);
      pointer('up', 1, x, y);
    };
    tap(100, 100);
    await waitFor(() => expect(points()).toBe(1));
    tap(200, 100);
    await waitFor(() => expect(points()).toBe(2));
    expect(document.querySelector('.k-tool-options button')?.textContent?.trim()).toBe('Done');
    const before = engine.mock.getDesign().objects.length;
    fireEvent.click(screen.getByRole('button', { name: 'Done' }));
    await waitFor(() => expect(engine.mock.getDesign().objects.length).toBe(before + 1));
  });

  it('a tap that ends typing and whose end comes late (iPad) opens no menu, and the next tap still draws', async () => {
    await renderApp('l');
    document.body.appendChild(document.createElement('input')).focus();
    vi.useFakeTimers();
    pointer('down', 1, 200, 150);
    vi.advanceTimersByTime(1000);
    vi.useRealTimers();
    expect(screen.queryByRole('menu')).toBeNull();
    fireEvent.touchEnd(screen.getByRole('application', { name: 'Design canvas' }), { changedTouches: [{ identifier: 1 }] });
    pointer('down', 2, 100, 100);
    pointer('up', 2, 100, 100);
    await waitFor(() => expect(points()).toBe(1));
    document.querySelector('body > input')!.remove();
  });

  it('a long press is for the menu, not the tool', async () => {
    await renderApp('l');
    pointer('down', 1, 200, 150);
    fireEvent.contextMenu(screen.getByRole('application', { name: 'Design canvas' }));
    pointer('up', 1, 200, 150);
    expect(points()).toBe(0);
  });

  it('a finger held on a shape opens the menu of that shape, also on an iPhone, which sends no contextmenu event', async () => {
    const objects = [makePathObject(rectanglePath({ x: -999, y: -999 }, { x: 999, y: 999 }), 0, 'Everywhere')];
    render(<KasnakApp engine={createMockEngine({ design: { ...createMockEngine().mock.getDesign(), objects }, settings: { [SETTINGS.firstRun]: true } })} />);
    await waitFor(() => expect(document.querySelector('.k-properties .k-panel-scroll')).not.toBeNull());
    pointer('down', 1, 200, 150);
    expect(await screen.findByRole('menuitem', { name: /^Duplicate/ }, { timeout: 2000 })).toBeTruthy();
    pointer('up', 1, 200, 150);
  });

  it('once a pen draws, a moving finger pans and a palm does nothing', async () => {
    await renderApp('l');
    pointer('down', 9, 200, 150, 'pen');
    pointer('down', 1, 50, 50); // palm
    pointer('move', 1, 90, 90);
    pointer('up', 1, 90, 90);
    pointer('up', 9, 200, 150, 'pen');
    await waitFor(() => expect(points()).toBe(1));
    const node = () => document.querySelector('.k-trace-node')!.outerHTML;
    const before = node();
    pointer('down', 2, 100, 100);
    pointer('move', 2, 160, 100);
    pointer('up', 2, 160, 100);
    await waitFor(() => expect(node()).not.toBe(before)); // the view moved under the point
    expect(points()).toBe(1);
    expect(reach(8)).toBe(16);
    pointer('down', 9, 260, 180, 'pen');
    expect(reach(8)).toBe(8);
    pointer('up', 9, 260, 180, 'pen');
    await waitFor(() => expect(points()).toBe(2));
  });
});
