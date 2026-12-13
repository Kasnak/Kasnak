// Canvas comments in the whole app on the mock engine: the Comment tool (Shift+N) pins a comment
// (Enter saves one undo step, Esc cancels), a pin opens its popover with any tool (edit, Resolve /
// Reopen, Delete), dropping on an object attaches, the status bar list (filter, jump), Show on
// canvas, and no pins in Final look or the simulator. Plus the mock engine's follow / detach.

import { afterEach, describe, expect, it } from 'vitest';
import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import type { Design, DesignComment, KObject } from '@kasnak/engine-api';
import { KasnakApp } from '../KasnakApp';
import { createMockEngine } from '../testing/mockEngine';
import { SETTINGS } from '../store/controller';
import { makePathObject } from '../lib/objects';
import { rectanglePath } from '../lib/shapes';

afterEach(cleanup);

// jsdom has no PointerEvent: without it buttons, coordinates and modifier keys never reach the handlers.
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

const petal = (): KObject => makePathObject(rectanglePath({ x: 10, y: -10 }, { x: 30, y: 10 }), 0, 'Petal');
const note = (id: string, x: number, y: number, extra: Partial<DesignComment> = {}): DesignComment => ({ id, at: { x, y }, text: `note ${id}`, ...extra });

async function renderApp(objects: KObject[] = [petal()], extra: Partial<Design> = {}) {
  const base = createMockEngine().mock.getDesign();
  // D-69: the studio style shows the full menu bar; no rulers (the jsdom canvas is 1 px, a press near it would pull a guide)
  const engine = createMockEngine({ settings: { [SETTINGS.firstRun]: true, [SETTINGS.uiStyle]: 'studio', [SETTINGS.rulers]: false }, design: { ...base, objects, ...extra } });
  render(<KasnakApp engine={engine} />);
  await waitFor(() => expect(document.querySelector('.k-properties .k-panel-scroll')).not.toBeNull());
  await waitFor(() => expect(engine.mock.calls.filter((x) => x === 'objectBounds').length).toBeGreaterThan(0));
  // 100 % zoom: a screen pixel is a fraction of a millimetre
  fireEvent.keyDown(window, { key: '1' });
  return { engine, d: () => engine.mock.getDesign() };
}

/** Screen position (whole px, the canvas is at 0,0 in jsdom) of a design point. */
function toScreen(p: { x: number; y: number }) {
  const m = /matrix\(([-\d.e]+) 0 0 [-\d.e]+ ([-\d.e]+) ([-\d.e]+)\)/.exec(document.querySelector('.k-canvas-overlay > g[transform]')!.getAttribute('transform')!)!;
  const [z, tx, ty] = [Number(m[1]), Number(m[2]), Number(m[3])];
  return { x: Math.round(p.x * z + tx), y: Math.round(p.y * z + ty) };
}
const canvas = () => screen.getByRole('application', { name: 'Design canvas' });
function clickAt(p: { x: number; y: number }) {
  const s = toScreen(p);
  fireEvent.pointerDown(canvas(), { button: 0, buttons: 1, clientX: s.x, clientY: s.y, pointerId: 1 });
  fireEvent.pointerUp(canvas(), { button: 0, clientX: s.x, clientY: s.y, pointerId: 1 });
}
/** Drag pin `n` onto design point `to`. */
function dragPin(n: number, to: { x: number; y: number }) {
  const pin = screen.getByRole('button', { name: `Comment ${n}` });
  const from = { x: parseFloat(pin.style.left), y: parseFloat(pin.style.top) };
  const s = toScreen(to);
  fireEvent.pointerDown(pin, { button: 0, clientX: from.x, clientY: from.y, pointerId: 1 });
  fireEvent.pointerMove(pin, { button: 0, clientX: (from.x + s.x) / 2, clientY: (from.y + s.y) / 2, pointerId: 1 });
  fireEvent.pointerMove(pin, { button: 0, clientX: s.x, clientY: s.y, pointerId: 1 });
  fireEvent.pointerUp(pin, { button: 0, clientX: s.x, clientY: s.y, pointerId: 1 });
  fireEvent.click(pin);
}
const undoTitle = () => screen.getAllByRole('button', { name: /^Undo/ })[0].getAttribute('aria-label') ?? '';
const popover = (n: number) => screen.findByRole('dialog', { name: `Comment ${n}` });
const toolButton = () => screen.getByRole('button', { name: 'Comment' });

describe('canvas comments', () => {
  it('the Comment tool pins a comment where you click: Enter saves one undo step, Esc cancels', async () => {
    const { d } = await renderApp();
    fireEvent.keyDown(window, { key: 'N', shiftKey: true });
    await waitFor(() => expect(toolButton().getAttribute('aria-pressed')).toBe('true'));
    expect(document.querySelector('.k-tool-hint')?.textContent).toMatch(/Click to pin a comment/);
    clickAt({ x: -40, y: 30 });
    const pop = await popover(1);
    // a new pin on empty canvas: not attached
    expect(within(pop).queryByText(/Attached to/)).toBeNull();
    const box = within(pop).getByRole('textbox', { name: 'Comment text' });
    await waitFor(() => expect(document.activeElement).toBe(box));
    fireEvent.change(box, { target: { value: 'make this brighter' } });
    fireEvent.keyDown(box, { key: 'Enter' });
    await waitFor(() => expect(d().comments).toHaveLength(1));
    const c = d().comments![0];
    expect(c).toMatchObject({ text: 'make this brighter', object: null, author: 'user' });
    expect(c.at.x).toBeCloseTo(-40, 0);
    expect(c.at.y).toBeCloseTo(30, 0);
    expect(c.id).toMatch(/^[0-9a-f-]{36}$/);
    await waitFor(() => expect(undoTitle()).toBe('Undo Add comment'));
    await waitFor(() => expect(screen.queryByRole('dialog', { name: 'Comment 1' })).toBeNull());
    expect(screen.getByRole('button', { name: 'Comment 1' })).toBeTruthy();

    // Esc drops a new one (and only that: the tool stays)
    clickAt({ x: -40, y: -30 });
    const pop2 = await popover(2);
    fireEvent.change(within(pop2).getByRole('textbox'), { target: { value: 'never mind' } });
    fireEvent.keyDown(within(pop2).getByRole('textbox'), { key: 'Escape' });
    await waitFor(() => expect(screen.queryByRole('dialog', { name: 'Comment 2' })).toBeNull());
    expect(screen.queryByRole('button', { name: 'Comment 2' })).toBeNull();
    expect(d().comments).toHaveLength(1);
    expect(toolButton().getAttribute('aria-pressed')).toBe('true');

    // Shift+Enter is a new line, not a save
    clickAt({ x: -40, y: -30 });
    const pop3 = await popover(2);
    fireEvent.change(within(pop3).getByRole('textbox'), { target: { value: 'two' } });
    fireEvent.keyDown(within(pop3).getByRole('textbox'), { key: 'Enter', shiftKey: true });
    expect(d().comments).toHaveLength(1);
    fireEvent.keyDown(within(pop3).getByRole('textbox'), { key: 'Escape' });

    // one step: undo takes the comment away
    fireEvent.keyDown(window, { key: 'z', ctrlKey: true });
    await waitFor(() => expect(d().comments ?? []).toHaveLength(0));
    expect(screen.queryByRole('button', { name: 'Comment 1' })).toBeNull();
  });

  it('a pin opens its popover with any tool: edit, resolve, reopen and delete are one step each', async () => {
    const { d } = await renderApp([petal()], { comments: [note('a', -40, 30), note('b', -40, -30, { author: 'assistant', text: 'from the assistant' })] });
    // the assistant's pin looks different
    const ai = screen.getByRole('button', { name: 'Comment 2' });
    expect(ai.className).toContain('assistant');
    expect(ai.querySelector('.k-comment-ai')).not.toBeNull();
    expect(screen.getByRole('button', { name: 'Comment 1' }).className).not.toContain('assistant');

    fireEvent.click(screen.getByRole('button', { name: 'Comment 1' }));
    let pop = await popover(1);
    const box = within(pop).getByRole('textbox', { name: 'Comment text' });
    expect((box as HTMLTextAreaElement).value).toBe('note a');
    fireEvent.change(box, { target: { value: 'thicker satin here' } });
    fireEvent.click(within(pop).getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(d().comments![0].text).toBe('thicker satin here'));
    await waitFor(() => expect(undoTitle()).toBe('Undo Edit comment'));

    fireEvent.click(screen.getByRole('button', { name: 'Comment 1' }));
    pop = await popover(1);
    // a real click presses first: the press must not reach the canvas (it would close the popover)
    const resolve = within(pop).getByRole('button', { name: 'Resolve' });
    fireEvent.pointerDown(resolve, { button: 0, pointerId: 1 });
    expect(resolve.isConnected).toBe(true);
    fireEvent.click(resolve);
    await waitFor(() => expect(d().comments![0].resolved).toBe(true));
    await waitFor(() => expect(undoTitle()).toBe('Undo Resolve comment'));
    await waitFor(() => expect(screen.getByRole('button', { name: 'Comment 1' }).className).toContain('resolved'));

    fireEvent.click(screen.getByRole('button', { name: 'Comment 1' }));
    pop = await popover(1);
    fireEvent.click(within(pop).getByRole('button', { name: 'Reopen' }));
    await waitFor(() => expect(d().comments![0].resolved).toBe(false));
    await waitFor(() => expect(undoTitle()).toBe('Undo Reopen comment'));

    // the assistant's comment says who wrote it
    fireEvent.click(screen.getByRole('button', { name: 'Comment 2' }));
    pop = await popover(2);
    expect(within(pop).getByText(/AI assistant/)).toBeTruthy();
    fireEvent.click(within(pop).getByRole('button', { name: 'Delete' }));
    await waitFor(() => expect(d().comments!.map((x) => x.id)).toEqual(['a']));
    await waitFor(() => expect(undoTitle()).toBe('Undo Delete comment'));
    expect(screen.queryByRole('dialog', { name: 'Comment 2' })).toBeNull();
    expect(screen.queryByRole('button', { name: 'Comment 2' })).toBeNull();
  });

  it('dropping a pin on an object attaches it; on empty canvas it is detached; deleting the object detaches it', async () => {
    const { d } = await renderApp();
    const id = d().objects[0].id;
    fireEvent.keyDown(window, { key: 'N', shiftKey: true });
    clickAt({ x: 20, y: 0 });
    const pop = await popover(1);
    expect(within(pop).getByText('Attached to Petal')).toBeTruthy();
    fireEvent.change(within(pop).getByRole('textbox'), { target: { value: 'brighter' } });
    fireEvent.keyDown(within(pop).getByRole('textbox'), { key: 'Enter' });
    await waitFor(() => expect(d().comments?.[0]?.object).toBe(id));
    expect(screen.getByRole('button', { name: 'Comment 1' }).getAttribute('title')).toBe('brighter\nAttached to Petal');

    dragPin(1, { x: -40, y: 30 });
    await waitFor(() => expect(d().comments![0].object).toBeNull());
    expect(d().comments![0].at.x).toBeCloseTo(-40, 0);
    await waitFor(() => expect(undoTitle()).toBe('Undo Detach comment'));
    // a drag is not a click: no popover
    expect(screen.queryByRole('dialog', { name: 'Comment 1' })).toBeNull();

    dragPin(1, { x: 15, y: 5 });
    await waitFor(() => expect(d().comments![0].object).toBe(id));
    await waitFor(() => expect(undoTitle()).toBe('Undo Attach comment'));

    dragPin(1, { x: 25, y: -5 });
    await waitFor(() => expect(d().comments![0].at.x).toBeCloseTo(25, 0));
    await waitFor(() => expect(undoTitle()).toBe('Undo Move comment'));
    expect(d().comments![0].object).toBe(id);

    // the object is deleted: the comment stays where it was, detached
    fireEvent.keyDown(window, { key: 'Escape' });
    fireEvent.keyDown(window, { key: 'a', ctrlKey: true });
    fireEvent.keyDown(window, { key: 'Delete' });
    await waitFor(() => expect(d().objects).toHaveLength(0));
    expect(d().comments![0]).toMatchObject({ object: null });
    expect(d().comments![0].at.x).toBeCloseTo(25, 0);
  });

  it('the list: open / resolved / all, a click brings the pin into view and opens it; Show on canvas', async () => {
    const { d } = await renderApp([petal()], {
      comments: [note('a', -40, 30), note('b', 60, 40, { resolved: true }), note('c', 80, -50, { author: 'assistant', object: petal().id })],
    });
    fireEvent.click(screen.getByRole('button', { name: '2 open comments, show list' }));
    const list = () => within(document.querySelector<HTMLElement>('.k-comments-popover')!);
    await waitFor(() => expect(document.querySelector('.k-comments-popover')).not.toBeNull());
    const rows = () => list().queryAllByRole('listitem').map((li) => li.textContent);
    // numbered by list position (the pins and the AI assistant use the same numbers)
    expect(rows()).toEqual(['1note a', '3note cAI assistant']);
    fireEvent.click(list().getByRole('radio', { name: 'Resolved' }));
    expect(rows()).toEqual(['2note b']);
    fireEvent.click(list().getByRole('radio', { name: 'All' }));
    expect(rows()).toHaveLength(3);

    // Show on canvas: a view setting, not a design change
    const before = undoTitle();
    fireEvent.click(list().getByRole('switch', { name: 'Show on canvas' }));
    await waitFor(() => expect(screen.queryByRole('button', { name: 'Comment 1' })).toBeNull());
    expect(document.querySelectorAll('.k-comment-pin')).toHaveLength(0);
    expect(undoTitle()).toBe(before);
    expect(d().comments).toHaveLength(3);
    fireEvent.click(list().getByRole('switch', { name: 'Show on canvas' }));
    await waitFor(() => expect(document.querySelectorAll('.k-comment-pin')).toHaveLength(3));

    // jump: the pin comes to the middle of the view and opens
    fireEvent.click(list().getByText('note b'));
    await waitFor(() => expect(document.querySelector('.k-comments-popover')).toBeNull());
    await popover(2);
    const svg = document.querySelector('.k-canvas-overlay')!;
    const pin = screen.getByRole('button', { name: 'Comment 2' });
    expect(parseFloat(pin.style.left)).toBeCloseTo(Number(svg.getAttribute('width')) / 2, 1);
    expect(parseFloat(pin.style.top)).toBeCloseTo(Number(svg.getAttribute('height')) / 2, 1);
  });

  it('pins are not in Final look and are hidden while the simulator is open', async () => {
    await renderApp([petal()], { comments: [note('a', -40, 30)] });
    expect(document.querySelectorAll('.k-comment-pin')).toHaveLength(1);
    fireEvent.keyDown(window, { key: 'P', code: 'KeyP', altKey: true, shiftKey: true });
    const dlg = await screen.findByRole('dialog', { name: 'Final look' });
    expect(dlg.querySelector('.k-comment-pin, .k-comments-layer')).toBeNull();
    fireEvent.keyDown(dlg, { key: 'Escape' });
    await waitFor(() => expect(screen.queryByRole('dialog', { name: 'Final look' })).toBeNull());

    fireEvent.keyDown(window, { key: 'r', ctrlKey: true, shiftKey: true });
    await waitFor(() => expect(document.querySelector('.k-sim-panel')).not.toBeNull());
    expect(document.querySelector('.k-comment-pin')).toBeNull();
    fireEvent.keyDown(window, { key: 'r', ctrlKey: true, shiftKey: true });
    await waitFor(() => expect(document.querySelectorAll('.k-comment-pin')).toHaveLength(1));
  });

  it('mock engine: an attached comment follows its object; the object deleted, it stays, detached', async () => {
    const o = petal();
    const base = createMockEngine().mock.getDesign();
    const engine = createMockEngine({ design: { ...base, objects: [o], comments: [note('a', 20, 0, { object: o.id }), note('b', 0, 0)] } });
    await engine.apply({ type: 'update_object', object: { ...o, transform: [1, 0, 0, 1, 5, -2] } });
    expect(engine.mock.getDesign().comments!.map((x) => x.at)).toEqual([{ x: 25, y: -2 }, { x: 0, y: 0 }]);
    await engine.apply({ type: 'set_comments', comments: [...engine.mock.getDesign().comments!, note('c', 1, 1, { object: 'gone' })] });
    expect(engine.mock.getDesign().comments![2].object).toBeNull();
    await engine.apply({ type: 'remove_objects', ids: [o.id] });
    expect(engine.mock.getDesign().comments![0]).toMatchObject({ at: { x: 25, y: -2 }, object: null });
  });
});
