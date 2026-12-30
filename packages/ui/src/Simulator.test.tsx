// Sewing simulator (D-41) — component checks.

import { afterEach, describe, expect, it, vi } from 'vitest';
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { I18nextProvider } from 'react-i18next';
import { defaultStitch, type Design } from '@kasnak/engine-api';
import { KasnakApp } from './KasnakApp';
import { createMockEngine } from './testing/mockEngine';
import { Controller, SETTINGS } from './store/controller';
import { createAppStore } from './store/store';
import { createI18n } from './i18n';
import { AppContext } from './app/context';
import { SimEventCard } from './components/shell/SimulatorPanel';
import { makePathObject } from './lib/objects';
import { rectanglePath } from './lib/shapes';

afterEach(cleanup);

// Record what the canvas asks the stitch renderer to draw (the renderer itself is inert in jsdom).
const renderOptions = vi.hoisted(() => [] as Record<string, unknown>[]);
vi.mock('./canvas/renderer', async (importOriginal) => {
  const real = await importOriginal<typeof import('./canvas/renderer')>();
  return {
    ...real,
    createRenderer: (canvas: HTMLCanvasElement) => {
      const r = real.createRenderer(canvas);
      return Object.assign(Object.create(r), {
        setOptions(o: Record<string, unknown>) {
          renderOptions.push(o);
          r.setOptions(o);
        },
      });
    },
  };
});
const lastSimulation = () => renderOptions[renderOptions.length - 1]?.simulation;

function design(): Design {
  const d = createMockEngine().mock.getDesign();
  const sq = (x: number, thread: number, name: string) => makePathObject(rectanglePath({ x, y: 0 }, { x: x + 12, y: 12 }), thread, name);
  const ap = { ...sq(60, 1, 'Patch'), stitch: defaultStitch('applique') };
  d.objects = [sq(-40, 0, 'First'), sq(-10, 2, 'Second'), ap];
  return d;
}

describe('sewing simulator', () => {
  it('docked panel: scrubber by thread blocks with stop ticks, keyboard navigation, gated sound / video', async () => {
    render(<KasnakApp engine={createMockEngine({ settings: { [SETTINGS.firstRun]: true }, design: design() })} />);
    await waitFor(() => expect(document.querySelector('.k-properties .k-panel-scroll')).not.toBeNull());
    await screen.findAllByText('Patch');
    await waitFor(() => expect(screen.getByRole('button', { name: 'Export' }).hasAttribute('disabled')).toBe(false));
    fireEvent.keyDown(window, { key: 'r', ctrlKey: true, shiftKey: true });
    const panel = await screen.findByRole('region', { name: 'Sew-out simulator' });
    const scrubber = within(panel).getByRole('slider', { name: 'Simulator position' });
    // three colour blocks (black, red, white) and two appliqué stops
    expect(scrubber.querySelectorAll('.k-sim-block')).toHaveLength(3);
    expect(scrubber.querySelectorAll('.k-sim-tick')).toHaveLength(2);
    // keyboard: → +1, Shift+→ +10, End, Home
    fireEvent.keyDown(window, { key: 'ArrowRight' });
    expect(scrubber.getAttribute('aria-valuenow')).toBe('1');
    fireEvent.keyDown(window, { key: 'ArrowRight', shiftKey: true });
    expect(scrubber.getAttribute('aria-valuenow')).toBe('11');
    fireEvent.keyDown(window, { key: 'End' });
    expect(scrubber.getAttribute('aria-valuenow')).toBe(scrubber.getAttribute('aria-valuemax'));
    fireEvent.keyDown(window, { key: 'Home' });
    expect(scrubber.getAttribute('aria-valuenow')).toBe('0');
    // Space plays / pauses
    fireEvent.keyDown(window, { key: ' ' });
    expect(within(panel).getByRole('button', { name: 'Pause' })).toBeTruthy();
    fireEvent.keyDown(window, { key: ' ' });
    expect(within(panel).getByRole('button', { name: 'Play' })).toBeTruthy();
    // speeds ×1 … Max, the time and stitch counters
    expect(within(panel).getAllByRole('radio').map((r) => r.textContent)).toEqual(['×1', '×2', '×5', '×10', '×50', 'Max']);
    expect(within(panel).getByText(/^Stitch 0 of/)).toBeTruthy();
    // no WebAudio in this browser: no sound switch
    expect(within(panel).queryByRole('switch', { name: 'Sound' })).toBeNull();
    // no H.264 encoder either: the video window offers the GIF alone and says so
    fireEvent.click(within(panel).getByRole('button', { name: /Export video/ }));
    const video = await screen.findByRole('dialog', { name: /Export video/ });
    await waitFor(() => expect(within(video).getAllByRole('radio').map((r) => r.textContent)).toEqual(['GIF']));
    expect(within(video).getByText(/can’t make an MP4/)).toBeTruthy();
    fireEvent.click(within(video).getByRole('button', { name: 'Cancel' }));
    // the sewing order: clicking a card jumps there, the object being sewn is highlighted
    const list = screen.getByRole('listbox', { name: 'Sewing order' });
    await waitFor(() => expect(within(list).getAllByRole('option')[0].getAttribute('aria-current')).toBe('step'));
    const second = within(list).getAllByRole('option')[1];
    fireEvent.pointerDown(second, { button: 0 });
    fireEvent.pointerUp(second, { button: 0 });
    await waitFor(() => expect(second.getAttribute('aria-current')).toBe('step'));
    expect(Number(scrubber.getAttribute('aria-valuenow'))).toBeGreaterThan(0);
    // the renderer draws the needle, loose jump threads and the recent-stitch highlight
    expect(lastSimulation()).toEqual({ untrimmedJumps: true, needle: true, recent: 24 });
    fireEvent.click(within(panel).getByRole('switch', { name: 'Recent stitches' }));
    expect(lastSimulation()).toEqual({ untrimmedJumps: true, needle: true, recent: 0 });
    fireEvent.keyDown(window, { key: 'Escape' });
    await waitFor(() => expect(screen.queryByRole('region', { name: 'Sew-out simulator' })).toBeNull());
    expect(lastSimulation()).toBeNull();
  });

  it('the top bar has a labelled Sew-out button that opens the simulator playing, and closes it', async () => {
    render(<KasnakApp engine={createMockEngine({ settings: { [SETTINGS.firstRun]: true }, design: design() })} />);
    await screen.findAllByText('Patch');
    const button = screen.getByRole('button', { name: 'Sew-out' });
    await waitFor(() => expect(button.hasAttribute('disabled')).toBe(false));
    expect(button.getAttribute('aria-pressed')).toBe('false');
    fireEvent.click(button);
    const panel = await screen.findByRole('region', { name: 'Sew-out simulator' });
    expect(button.getAttribute('aria-pressed')).toBe('true');
    // it starts playing at once
    expect(within(panel).getByRole('button', { name: 'Pause' })).toBeTruthy();
    fireEvent.click(button);
    await waitFor(() => expect(screen.queryByRole('region', { name: 'Sew-out simulator' })).toBeNull());
  });

  it('event cards: the next thread at a colour change, appliqué instructions at stops', async () => {
    const engine = createMockEngine({ settings: { [SETTINGS.firstRun]: true }, design: design() });
    const store = createAppStore();
    const i18n = createI18n('en');
    const c = new Controller(engine, store, i18n);
    await c.init();
    await c.settled();
    render(
      <I18nextProvider i18n={i18n}>
        <AppContext.Provider value={{ controller: c, store, engine }}>
          <SimEventCard />
        </AppContext.Provider>
      </I18nextProvider>,
    );
    act(() => {
      c.openSimulator();
      c.simTogglePlay();
      c.simAdvance(100_000);
    });
    await screen.findByText('Change thread');
    expect(screen.getByText('Red')).toBeTruthy(); // the next block's thread
    await act(async () => {
      await c.loadSimObjects();
      c.simTogglePlay(); // Continue
      c.simAdvance(100_000); // → next colour change (to the appliqué's thread)
      c.simTogglePlay();
      c.simAdvance(100_000); // → first appliqué stop
    });
    await screen.findByText('Machine stop');
    expect(screen.getByText(/Place the appliqué fabric/)).toBeTruthy();
    act(() => {
      c.simTogglePlay();
      c.simAdvance(100_000); // second stop
    });
    expect(await screen.findByText(/Trim the fabric/)).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'Continue' }));
    await waitFor(() => expect(screen.queryByText('Machine stop')).toBeNull());
    c.dispose();
  });
});
