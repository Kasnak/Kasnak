// The selection bar's Quick zone in the whole app on the mock engine: what it shows, the stitch chip
// (one undo step, "Mixed"), More = the palette scoped to the selection (the chip clears it), the
// setting that turns it off, and the overflow into More when the bar is short of room.

import { afterEach, describe, expect, it, vi } from 'vitest';
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { defaultStitch, type Design, type KObject, type Path, type StitchKind } from '@kasnak/engine-api';
import { KasnakApp } from '../KasnakApp';
import { createMockEngine, type MockEngineOptions } from '../testing/mockEngine';
import { SETTINGS } from '../store/controller';
import { makePathObject } from '../lib/objects';
import { rectanglePath } from '../lib/shapes';
import { QUICK_ZONE_SETTING } from './QuickZone';

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

if (typeof window.PointerEvent === 'undefined') {
  class PointerEventStub extends MouseEvent {
    readonly pointerId: number;
    constructor(type: string, init: PointerEventInit = {}) {
      super(type, init);
      this.pointerId = init.pointerId ?? 1;
    }
  }
  (window as unknown as { PointerEvent: typeof PointerEventStub }).PointerEvent = PointerEventStub;
}

const sq = (name: string, stitch: StitchKind = defaultStitch('fill')): KObject => makePathObject(rectanglePath({ x: 10, y: -10 }, { x: 30, y: 10 }), 0, name, stitch);
const runLine = (name: string): KObject => {
  const path: Path = { subpaths: [{ closed: false, nodes: [{ p: { x: -40, y: 30 }, kind: 'corner' }, { p: { x: -10, y: 30 }, kind: 'corner' }] }] };
  return { ...makePathObject(path, 1, name, defaultStitch('run')) };
};

async function renderApp(objects: KObject[], opts: MockEngineOptions = {}) {
  const base = createMockEngine().mock.getDesign();
  const design: Design = { ...base, objects };
  const e = createMockEngine({ ...opts, design, settings: { [SETTINGS.firstRun]: true, ...(opts.settings ?? {}) } });
  render(<KasnakApp engine={e} />);
  await waitFor(() => expect(document.querySelector('.k-properties .k-panel-scroll')).not.toBeNull());
  await waitFor(() => expect(e.mock.calls.filter((x) => x === 'objectBounds').length).toBeGreaterThan(0));
  return { engine: e, d: () => e.mock.getDesign() };
}

const film = () => within(screen.getByRole('listbox', { name: 'Sewing order' }));
function pick(n: number) {
  const card = film().getAllByRole('option')[n];
  fireEvent.pointerDown(card, { button: 0 });
  fireEvent.pointerUp(card, { button: 0 });
}
const key = (k: string, init: KeyboardEventInit = {}) => act(async () => void fireEvent.keyDown(window, { key: k, ...init }));
const bar = () => screen.queryByRole('toolbar', { name: 'Selection actions' });
const zone = () => within(bar()!).queryByRole('group', { name: 'Quick actions' });
const quickNames = () => within(zone()!).getAllByRole('button').map((b) => b.getAttribute('aria-label'));
const undoTitle = () => screen.getAllByRole('button', { name: /^Undo/ })[0].getAttribute('aria-label') ?? '';
/** Command ids listed by the open palette. */
const paletteIds = () => [...document.querySelectorAll('#k-palette-list [role="option"]')].map((o) => o.id.replace(/^k-cmd-/, ''));

describe('selection bar: Quick zone', () => {
  it('shows what applies to the selection, before the decorations; Duplicate and Edit points work', async () => {
    const { d } = await renderApp([sq('Petal')]);
    expect(bar()).toBeNull();
    pick(0);
    await waitFor(() => expect(zone()).not.toBeNull());
    const thread = d().palette[0].name;
    expect(quickNames()).toEqual(['Stitch type: Fill', `Thread: 1. ${thread}`, 'Edit points', 'Simplify the path', 'Duplicate', 'More for the selection…']);
    // the chip shows the type's name; the zone comes first, the decorations after it
    expect(within(zone()!).getByRole('button', { name: 'Stitch type: Fill' }).textContent).toBe('Fill');
    expect(bar()!.firstElementChild?.getAttribute('aria-label')).toBe('Quick actions');
    expect(within(bar()!).getByRole('button', { name: /Mirror/ })).toBeTruthy();
    // Duplicate: one more object
    fireEvent.click(within(zone()!).getByRole('button', { name: 'Duplicate' }));
    await waitFor(() => expect(d().objects).toHaveLength(2));
    // Edit points: the reshape tool on the selection (the bar hides with other tools)
    fireEvent.click(within(zone()!).getByRole('button', { name: 'Edit points' }));
    await waitFor(() => expect(bar()).toBeNull());
    expect(screen.getByRole('button', { name: /^Reshape/ }).getAttribute('aria-pressed')).toBe('true');
  });

  it('the stitch chip sets the type from a non-modal menu in one undo step', async () => {
    const { d } = await renderApp([sq('Petal')]);
    pick(0);
    await waitFor(() => expect(zone()).not.toBeNull());
    fireEvent.keyDown(within(zone()!).getByRole('button', { name: 'Stitch type: Fill' }), { key: 'Enter' });
    const menu = await screen.findByRole('menu');
    const kinds = within(menu).getAllByRole('menuitemradio');
    expect(kinds.map((k) => k.textContent)).toEqual(expect.arrayContaining(['Fill', 'Satin', 'Running stitch']));
    expect(within(menu).getByRole('menuitemradio', { name: 'Fill' }).getAttribute('aria-checked')).toBe('true');
    fireEvent.click(within(menu).getByRole('menuitemradio', { name: 'Satin' }));
    await waitFor(() => expect(d().objects[0].stitch.type).toBe('satin'));
    await waitFor(() => expect(within(zone()!).getByRole('button', { name: 'Stitch type: Satin' })).toBeTruthy());
    await waitFor(() => expect(undoTitle()).toBe('Undo Stitch type: Satin'));
    await key('z', { ctrlKey: true });
    await waitFor(() => expect(d().objects[0].stitch.type).toBe('fill'));
  });

  it('shows "Mixed" for several stitch types and offers the types all of them take', async () => {
    const { d } = await renderApp([sq('Petal'), runLine('Vine')]);
    await key('a', { ctrlKey: true });
    await waitFor(() => expect(zone()).not.toBeNull());
    const chip = within(zone()!).getByRole('button', { name: 'Stitch type: Mixed' });
    expect(chip.textContent).toBe('Mixed');
    // two threads: the swatch says so
    expect(within(zone()!).getByRole('button', { name: 'Thread: Different threads' })).toBeTruthy();
    // no Edit points for several objects
    expect(quickNames()).not.toContain('Edit points');
    fireEvent.keyDown(chip, { key: 'Enter' });
    const menu = await screen.findByRole('menu');
    const names = within(menu).getAllByRole('menuitemradio').map((k) => k.textContent);
    expect(names).toEqual(expect.arrayContaining(['Running stitch', 'Satin']));
    expect(names).not.toContain('Fill'); // an open line takes no fill
    expect(within(menu).getAllByRole('menuitemradio').every((k) => k.getAttribute('aria-checked') === 'false')).toBe(true);
    fireEvent.click(within(menu).getByRole('menuitemradio', { name: 'Running stitch' }));
    await waitFor(() => expect(d().objects.map((o) => o.stitch.type)).toEqual(['run', 'run']));
    await key('z', { ctrlKey: true });
    await waitFor(() => expect(d().objects.map((o) => o.stitch.type)).toEqual(['fill', 'run']));
  });

  it('More opens the command palette scoped to the selection; the chip clears the scope', async () => {
    await renderApp([sq('Petal')]);
    pick(0);
    await waitFor(() => expect(zone()).not.toBeNull());
    fireEvent.click(within(zone()!).getByRole('button', { name: 'More for the selection…' }));
    const dialog = await screen.findByRole('dialog', { name: 'Command palette' });
    const ids = paletteIds();
    expect(ids).toEqual(expect.arrayContaining(['edit.duplicate', 'edit.delete', 'edit.reshape', 'shape.simplify']));
    // nothing that works without a selection
    expect(ids).not.toContain('file.new');
    expect(ids).not.toContain('edit.undo');
    // search inside the scope
    fireEvent.change(within(dialog).getByRole('textbox'), { target: { value: 'dupl' } });
    expect(paletteIds()).toContain('edit.duplicate');
    expect(paletteIds()).not.toContain('edit.delete');
    fireEvent.change(within(dialog).getByRole('textbox'), { target: { value: '' } });
    fireEvent.click(within(dialog).getByRole('button', { name: /^For the selection/ }));
    await waitFor(() => expect(paletteIds()).toContain('file.new'));
    expect(within(dialog).queryByRole('button', { name: /^For the selection/ })).toBeNull();
  });

  it('a setting turns the zone off (Settings › Canvas); the decorations stay', async () => {
    const { engine } = await renderApp([sq('Petal')]);
    pick(0);
    await waitFor(() => expect(zone()).not.toBeNull());
    await key(',', { ctrlKey: true });
    const dialog = await screen.findByRole('dialog', { name: 'Settings' });
    const sw = within(dialog).getByRole('switch', { name: 'Quick actions above the selection' });
    expect(sw.getAttribute('aria-checked')).toBe('true');
    fireEvent.click(sw);
    expect(sw.getAttribute('aria-checked')).toBe('false');
    fireEvent.keyDown(dialog, { key: 'Escape' });
    await waitFor(() => expect(screen.queryByRole('dialog', { name: 'Settings' })).toBeNull());
    await waitFor(() => expect(bar()).not.toBeNull());
    expect(zone()).toBeNull();
    expect(within(bar()!).getByRole('button', { name: /Mirror/ })).toBeTruthy();
    await waitFor(() => expect(engine.mock.settings.get(QUICK_ZONE_SETTING)).toBe(false));
  });

  it('stays off when the setting is off at start', async () => {
    await renderApp([sq('Petal')], { settings: { [QUICK_ZONE_SETTING]: false } });
    pick(0);
    await waitFor(() => expect(bar()).not.toBeNull());
    await waitFor(() => expect(zone()).toBeNull());
  });

  it('short of room, Edit points / Simplify / Duplicate move into More (stitch, thread and More stay)', async () => {
    // jsdom has no layout: an 800 px canvas, the bar 60 px per button
    vi.spyOn(HTMLElement.prototype, 'clientWidth', 'get').mockReturnValue(800);
    vi.spyOn(HTMLElement.prototype, 'offsetWidth', 'get').mockImplementation(function (this: HTMLElement) {
      return this.classList.contains('k-selbar') ? this.querySelectorAll('button').length * 60 : 0;
    });
    await renderApp([sq('Petal')]);
    pick(0);
    await waitFor(() => expect(zone()).not.toBeNull());
    // 11 buttons would be 660 px (> 640): the zone keeps three
    expect(quickNames()).toEqual(['Stitch type: Fill', expect.stringMatching(/^Thread: /), 'More for the selection…']);
    expect(within(bar()!).getAllByRole('button').length * 60).toBeLessThanOrEqual(640);
    fireEvent.click(within(zone()!).getByRole('button', { name: 'More for the selection…' }));
    await screen.findByRole('dialog', { name: 'Command palette' });
    expect(paletteIds()).toEqual(expect.arrayContaining(['edit.reshape', 'shape.simplify', 'edit.duplicate']));
  });
});
