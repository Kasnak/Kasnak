// ui-arrange (K1): the sewing-order panel's group rows, colour solo and click order, the
// keyboard shortcuts, and the shaping commands in the function panel (live preview, Apply = one undo step).

import { afterEach, describe, expect, it } from 'vitest';
import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import type { Design, Group, KObject } from '@kasnak/engine-api';
import { KasnakApp } from '../KasnakApp';
import { createMockEngine, type MockEngineOptions } from '../testing/mockEngine';
import { ringsArea, ringsOf } from '../testing/mockGeometry';
import { SETTINGS } from '../store/controller';
import { makePathObject } from '../lib/objects';
import { rectanglePath } from '../lib/shapes';

afterEach(cleanup);

// jsdom has no PointerEvent: without it modifier keys (Shift / Ctrl) never reach the handlers.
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

const sq = (x: number, name: string, thread = 0, size = 10) => makePathObject(rectanglePath({ x, y: 0 }, { x: x + size, y: size }), thread, name);

function design(objects: KObject[], groups: Group[] = []): Design {
  const d = createMockEngine().mock.getDesign();
  return { ...d, settings: { ...d.settings, hoop: '240x150' }, objects, groups };
}

async function renderApp(d: Design, opts: MockEngineOptions = {}) {
  const engine = createMockEngine({ settings: { [SETTINGS.firstRun]: true }, design: d, ...opts });
  const utils = render(<KasnakApp engine={engine} />);
  await waitFor(() => expect(document.querySelector('.k-properties .k-panel-scroll')).not.toBeNull());
  return { engine, ...utils };
}

const film = () => screen.getByRole('listbox', { name: 'Sewing order' });
const click = (el: Element, init: Record<string, unknown> = {}) => {
  fireEvent.pointerDown(el, { button: 0, clientX: 0, ...init });
  fireEvent.pointerUp(el, { button: 0, clientX: 0, ...init });
};
const card = (name: string) => within(film()).getAllByRole('option').find((o) => o.textContent?.includes(name))!;

describe('sewing order panel (ui-arrange)', () => {
  it('shows a group row; the name selects the group, collapse is saved and undoable', async () => {
    const [a, b, x] = [sq(0, 'Petal A'), sq(20, 'Petal B'), sq(40, 'Stem')];
    const { engine } = await renderApp(design([a, b, x], [{ id: 'g', name: 'Flower', parent: null, members: [a.id, b.id] }]));
    const group = within(film()).getByRole('group', { name: 'Group Flower, 2 objects' });
    expect(within(group).getAllByRole('option')).toHaveLength(2);
    fireEvent.click(within(group).getByRole('button', { name: 'Flower' }));
    await screen.findByText('2 objects selected');
    // collapse → one compact card, saved in the design
    fireEvent.click(within(group).getByRole('button', { name: 'Collapse Flower' }));
    await waitFor(() => expect(engine.mock.getDesign().groups![0].collapsed).toBe(true));
    const collapsed = within(film()).getByRole('group', { name: 'Group Flower, 2 objects' });
    expect(within(collapsed).getAllByRole('option')).toHaveLength(1);
    expect(within(collapsed).getByText('2 objects')).toBeTruthy();
    await screen.findByRole('button', { name: 'Undo Collapse group' });
    // hide the whole group in one step
    fireEvent.click(within(collapsed).getByRole('button', { name: 'Hide Flower' }));
    await waitFor(() => expect(engine.mock.getDesign().objects.filter((o) => !o.visible).map((o) => o.name)).toEqual(['Petal A', 'Petal B']));
    await screen.findByRole('button', { name: 'Undo Show/hide group' });
  });

  it('a card click selects just that member; Shift+click selects a range', async () => {
    const objs = [sq(0, 'One'), sq(20, 'Two'), sq(40, 'Three'), sq(60, 'Four')];
    await renderApp(design(objs, [{ id: 'g', name: 'G', parent: null, members: [objs[0].id, objs[1].id] }]));
    click(card('One'));
    await waitFor(() => expect(card('One').getAttribute('aria-selected')).toBe('true'));
    expect(card('Two').getAttribute('aria-selected')).toBe('false');
    click(card('Four'), { shiftKey: true });
    await waitFor(() => expect(within(film()).getAllByRole('option').filter((o) => o.getAttribute('aria-selected') === 'true')).toHaveLength(4));
  });

  it('Ctrl+G / Ctrl+Shift+G group and ungroup from the keyboard', async () => {
    const objs = [sq(0, 'One'), sq(20, 'Two'), sq(40, 'Three')];
    const { engine } = await renderApp(design(objs));
    click(card('One'));
    click(card('Two'), { ctrlKey: true });
    await screen.findByText('2 objects selected');
    fireEvent.keyDown(window, { key: 'g', ctrlKey: true });
    await waitFor(() => expect(engine.mock.getDesign().groups).toHaveLength(1));
    await within(film()).findByRole('group', { name: 'Group Group 1, 2 objects' });
    fireEvent.keyDown(window, { key: 'G', ctrlKey: true, shiftKey: true });
    await waitFor(() => expect(engine.mock.getDesign().groups).toHaveLength(0));
  });

  it('a colour block head solos its thread (Alt: hides the others); again shows all', async () => {
    const objs = [sq(0, 'Red one', 2), sq(20, 'Blue one', 3)];
    await renderApp(design(objs));
    const heads = within(film()).getAllByRole('button', { name: /Red|Royal Blue/ });
    const red = heads.find((h) => h.textContent?.includes('Red'))!;
    fireEvent.click(red);
    await screen.findByText('Showing Red only');
    expect(red.getAttribute('aria-pressed')).toBe('true');
    fireEvent.click(screen.getByRole('button', { name: 'Show all' }));
    await waitFor(() => expect(screen.queryByText('Showing Red only')).toBeNull());
    fireEvent.click(red, { altKey: true });
    await screen.findByText('Only Red is drawn');
  });

  it('a colour block head hides / locks all its objects in one undo step, per object across groups; mixed → all', async () => {
    const objs = [sq(0, 'A', 2), sq(20, 'B', 2), sq(40, 'C', 2), sq(60, 'D', 3)];
    // the group cuts through the Red and Royal Blue blocks: only its Red member follows the Red head
    const { engine } = await renderApp(design(objs, [{ id: 'g', name: 'Mixed', parent: null, members: [objs[2].id, objs[3].id] }]));
    const flags = (f: 'visible' | 'locked') => engine.mock.getDesign().objects.map((o) => o[f]);
    const blockBtn = (name: string) => within(film()).getByRole('button', { name });

    fireEvent.click(blockBtn('Hide all Red objects'));
    await waitFor(() => expect(flags('visible')).toEqual([false, false, false, true]));
    expect(blockBtn('Show all Red objects').classList.contains('on')).toBe(true);
    await screen.findByRole('button', { name: 'Undo Show/hide colour block' });
    fireEvent.keyDown(window, { key: 'z', ctrlKey: true }); // one step brings all three back
    await waitFor(() => expect(flags('visible')).toEqual([true, true, true, true]));

    // some hidden: a mixed state; the click shows all
    fireEvent.click(within(card('B')).getByRole('button', { name: 'Hide' }));
    const mixed = await within(film()).findByRole('button', { name: 'Show all Red objects (some are hidden)' });
    expect(mixed.classList.contains('mixed')).toBe(true);
    fireEvent.click(mixed);
    await waitFor(() => expect(flags('visible')).toEqual([true, true, true, true]));
    await within(film()).findByRole('button', { name: 'Hide all Red objects' });

    // the lock, the same way
    fireEvent.click(blockBtn('Lock all Red objects'));
    await waitFor(() => expect(flags('locked')).toEqual([true, true, true, false]));
    await screen.findByRole('button', { name: 'Undo Lock/unlock colour block' });
    fireEvent.click(within(card('A')).getByRole('button', { name: 'Unlock' }));
    const mixedLock = await within(film()).findByRole('button', { name: 'Unlock all Red objects (some are locked)' });
    expect(mixedLock.classList.contains('mixed')).toBe(true);
    fireEvent.click(mixedLock);
    await waitFor(() => expect(flags('locked')).toEqual([false, false, false, false]));
    // the Royal Blue head is its own: nothing hidden or locked there
    expect(blockBtn('Hide all Royal Blue objects')).toBeTruthy();
  });

  it('"sew in click order": badges, Enter applies one reorder', async () => {
    const objs = [sq(0, 'One'), sq(20, 'Two'), sq(40, 'Three')];
    const { engine } = await renderApp(design(objs));
    fireEvent.click(screen.getByRole('button', { name: /Click order/ }));
    await screen.findByRole('region', { name: 'Sew in click order…' });
    click(card('Three'));
    click(card('One'));
    await waitFor(() => expect(document.querySelectorAll('.k-arr-badge')).toHaveLength(2));
    expect(screen.getAllByText('2 objects clicked · Enter applies').length).toBeGreaterThan(0);
    fireEvent.keyDown(window, { key: 'Enter' });
    await waitFor(() => expect(engine.mock.getDesign().objects.map((o) => o.name)).toEqual(['Three', 'One', 'Two']));
    await screen.findByRole('button', { name: 'Undo Sew in click order' });
    expect(document.querySelectorAll('.k-arr-badge')).toHaveLength(0);
  });
});

describe('shaping panels and shortcuts (ui-arrange)', () => {
  it('Ctrl+Alt+O opens outline / offset: live preview while adjusting, Apply = one undo step', async () => {
    const objs = [sq(0, 'One'), sq(10, 'Two')];
    const { engine } = await renderApp(design(objs));
    fireEvent.keyDown(window, { key: 'a', ctrlKey: true });
    await screen.findByText('2 objects selected');
    fireEvent.keyDown(window, { key: 'o', code: 'KeyO', ctrlKey: true, altKey: true });
    const panel = await screen.findByRole('complementary', { name: 'Outline / offset' });
    await waitFor(() => expect(engine.mock.calls).toContain('previewPattern'));
    expect(engine.mock.getDesign().objects).toHaveLength(2); // preview only
    fireEvent.click(within(panel).getByRole('radio', { name: 'Filled ring' }));
    fireEvent.click(within(panel).getByRole('button', { name: 'Apply' }));
    await waitFor(() => expect(engine.mock.getDesign().objects).toHaveLength(3));
    const ring = engine.mock.getDesign().objects[2];
    expect(ring.stitch.type).toBe('fill');
    expect(ring.shape.type === 'path' && ringsArea(ringsOf(ring.shape.path))).toBeCloseTo(28 * 18 - 24 * 14, 3);
    await screen.findByRole('button', { name: 'Undo Outline' });
    expect(screen.queryByRole('complementary', { name: 'Outline / offset' })).toBeNull();
  });

  it('Esc cancels a panel and drops its preview; nothing changes', async () => {
    const objs = [sq(0, 'One'), sq(5, 'Two')];
    const { engine } = await renderApp(design(objs));
    fireEvent.keyDown(window, { key: 'a', ctrlKey: true });
    await screen.findByText('2 objects selected');
    fireEvent.keyDown(window, { key: 'd', code: 'KeyD', ctrlKey: true, altKey: true });
    await screen.findByRole('complementary', { name: 'Divide overlaps' });
    fireEvent.keyDown(window, { key: 'Escape' });
    await waitFor(() => expect(screen.queryByRole('complementary', { name: 'Divide overlaps' })).toBeNull());
    expect(engine.mock.getDesign().objects.map((o) => o.shape)).toEqual(objs.map((o) => o.shape));
  });

  it('weld from the command palette ("union" finds it) and with Ctrl+Alt+U', async () => {
    const objs = [sq(0, 'One'), sq(5, 'Two')];
    const { engine } = await renderApp(design(objs));
    fireEvent.keyDown(window, { key: 'a', ctrlKey: true });
    await screen.findByText('2 objects selected');
    fireEvent.keyDown(window, { key: 'k', ctrlKey: true });
    const input = await screen.findByLabelText('Type a command…');
    fireEvent.change(input, { target: { value: 'union' } });
    fireEvent.click(await screen.findByText('Weld (join shapes)'));
    await waitFor(() => expect(engine.mock.getDesign().objects).toHaveLength(1));
    await screen.findByRole('button', { name: 'Undo Weld' });
    fireEvent.keyDown(window, { key: 'z', ctrlKey: true });
    await waitFor(() => expect(engine.mock.getDesign().objects).toHaveLength(2));
    fireEvent.keyDown(window, { key: 'a', ctrlKey: true });
    await screen.findByText('2 objects selected');
    fireEvent.keyDown(window, { key: 'u', code: 'KeyU', ctrlKey: true, altKey: true });
    await waitFor(() => expect(engine.mock.getDesign().objects).toHaveLength(1));
  });

  it('Ctrl+Alt+C / Ctrl+Alt+V copy and paste stitch settings', async () => {
    const a = { ...sq(0, 'Satin square'), stitch: { type: 'satin' as const, spacing: 0.3, pull_comp: 0.2, pull_comp_percent: 0, short_stitches: true, split_width: 7, width: 3, centre_line: false, angle_deg: null } };
    const b = sq(20, 'Plain');
    const { engine } = await renderApp(design([a, b]));
    click(card('Satin square'));
    await waitFor(() => expect(card('Satin square').getAttribute('aria-selected')).toBe('true'));
    fireEvent.keyDown(window, { key: 'c', code: 'KeyC', ctrlKey: true, altKey: true });
    await screen.findByText(/Stitch settings copied/);
    click(card('Plain'));
    await waitFor(() => expect(card('Plain').getAttribute('aria-selected')).toBe('true'));
    fireEvent.keyDown(window, { key: 'v', code: 'KeyV', ctrlKey: true, altKey: true });
    await waitFor(() => expect(engine.mock.getDesign().objects[1].stitch).toMatchObject({ type: 'satin', spacing: 0.3 }));
  });

  it('without engine geometry the geometry-based commands are hidden, combine stays', async () => {
    await renderApp(design([sq(0, 'One'), sq(20, 'Two')]), { geometry: false });
    fireEvent.keyDown(window, { key: 'a', ctrlKey: true });
    await screen.findByText('2 objects selected');
    fireEvent.keyDown(window, { key: 'k', ctrlKey: true });
    const input = await screen.findByLabelText('Type a command…');
    fireEvent.change(input, { target: { value: 'weld' } });
    await waitFor(() => expect(screen.queryByText('Weld (join shapes)')).toBeNull());
    fireEvent.change(input, { target: { value: 'combine' } });
    await screen.findByText('Combine into one object');
  });
});
