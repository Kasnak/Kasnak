// Phones and tablets (D-121): which layout, and one panel at a time on a phone.

import { afterEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { KasnakApp } from './KasnakApp';
import { phoneLayout } from './app/device';
import { SETTINGS } from './store/controller';
import { createMockEngine } from './testing/mockEngine';

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

/** A device: its screen, how it is held, and whether a finger is the main pointer. */
function device(width: number, height: number, touch = true) {
  vi.stubGlobal('screen', { width, height, orientation: { type: width > height ? 'landscape-primary' : 'portrait-primary', addEventListener() {}, removeEventListener() {} } });
  vi.stubGlobal('innerWidth', width);
  vi.stubGlobal('matchMedia', (query: string) => ({ matches: touch && /coarse|hover: none/.test(query), addEventListener() {}, removeEventListener() {} }));
}

describe('phone layout', () => {
  it('phones by their screen (the keyboard only shrinks the window), tablets not, narrow windows as before', () => {
    device(390, 844);
    expect(phoneLayout()).toBe('portrait');
    device(844, 390);
    expect(phoneLayout()).toBe('landscape');
    vi.stubGlobal('innerHeight', 120);
    expect(phoneLayout()).toBe('landscape');
    device(820, 1180);
    expect(phoneLayout()).toBeNull();
    device(1920, 1080, false);
    expect(phoneLayout()).toBeNull();
    vi.stubGlobal('innerWidth', 700);
    expect(phoneLayout()).toBe('portrait');
  });

  it('an iPhone held sideways, which says portrait all the time', () => {
    device(390, 844);
    vi.spyOn(navigator, 'userAgent', 'get').mockReturnValue('Mozilla/5.0 (iPhone; CPU iPhone OS 18_7 like Mac OS X)');
    expect(phoneLayout()).toBe('portrait');
    vi.stubGlobal('innerWidth', 844);
    expect(phoneLayout()).toBe('landscape');
    // turned upright while typing: the window is wider than tall, the phone is not
    vi.stubGlobal('innerWidth', 390);
    vi.stubGlobal('innerHeight', 246);
    vi.stubGlobal('matchMedia', (query: string) => ({ matches: /coarse|landscape/.test(query) }));
    expect(phoneLayout()).toBe('portrait');
  });

  it('an Android phone stays a phone when a mouse is attached', () => {
    device(863, 360, false);
    expect(phoneLayout()).toBeNull();
    vi.spyOn(navigator, 'userAgent', 'get').mockReturnValue('Mozilla/5.0 (Linux; Android 14; Pixel 7; wv)');
    expect(phoneLayout()).toBe('landscape');
  });

  it('a phone opens the properties and the sewing order one at a time, from the bar above the tools', async () => {
    device(390, 844);
    render(<KasnakApp engine={createMockEngine({ settings: { [SETTINGS.firstRun]: true } })} />);
    const props = await screen.findByRole('button', { name: 'Properties', expanded: false });
    fireEvent.click(props);
    await waitFor(() => expect(props.getAttribute('aria-expanded')).toBe('true'));
    const order = document.querySelectorAll<HTMLElement>('.k-sheetbar button')[1];
    fireEvent.click(order);
    await waitFor(() => expect(order.getAttribute('aria-expanded')).toBe('true'));
    expect(props.getAttribute('aria-expanded')).toBe('false');
  });

  it("Android's Back closes the top one first, and leaves the app only when nothing is open", async () => {
    device(390, 844);
    render(<KasnakApp engine={createMockEngine({ settings: { [SETTINGS.firstRun]: true } })} />);
    const props = await screen.findByRole('button', { name: 'Properties', expanded: false });
    const back = () => !fireEvent(window, new Event('kasnak-back', { cancelable: true })); // what MainActivity.kt sends
    expect(back()).toBe(false);

    fireEvent.click(props); // a sheet
    fireEvent.keyDown(document.body, { key: ',', ctrlKey: true }); // over it a window: the settings
    await screen.findByRole('dialog');
    expect(back()).toBe(true);
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    expect(props.getAttribute('aria-expanded')).toBe('true');
    expect(back()).toBe(true);
    await waitFor(() => expect(props.getAttribute('aria-expanded')).toBe('false'));

    fireEvent.keyDown(document.body, { key: 'r' }); // a drawing tool
    const shapes = () => document.querySelector('.k-gtab.active')?.textContent;
    await waitFor(() => expect(shapes()).toBe('Shapes'));
    expect(back()).toBe(true);
    await waitFor(() => expect(shapes()).toBe('Select'));
    expect(back()).toBe(false);
  });

  it.each([
    ['guided', undefined],
    ['studio', 'studio'],
  ])('a tablet starts in the %s style when %s was chosen', async (style, saved) => {
    device(820, 1180);
    render(<KasnakApp engine={createMockEngine({ settings: { [SETTINGS.firstRun]: true, ...(saved && { [SETTINGS.uiStyle]: saved }) } })} />);
    await waitFor(() => expect(document.querySelector<HTMLElement>('.kasnak-app')?.dataset).toMatchObject({ touch: '', uiStyle: style }));
  });
});
