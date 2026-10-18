// UX review 1 (docs/ux/review-1.md) — component checks.

import { afterEach, describe, expect, it } from 'vitest';
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import type { Design } from '@kasnak/engine-api';
import { KasnakApp } from './KasnakApp';
import { createMockEngine, type MockEngineOptions } from './testing/mockEngine';
import { SETTINGS } from './store/controller';
import { makePathObject } from './lib/objects';
import { rectanglePath } from './lib/shapes';

afterEach(cleanup);

function design(): Design {
  const d = createMockEngine().mock.getDesign();
  d.objects = [makePathObject(rectanglePath({ x: -10, y: -10 }, { x: 10, y: 10 }), 2, 'Red square')];
  return d;
}

async function renderApp(opts: MockEngineOptions = {}) {
  const engine = createMockEngine({ settings: { [SETTINGS.firstRun]: true }, ...opts });
  const utils = render(<KasnakApp engine={engine} />);
  await waitFor(() => expect(document.querySelector('.k-properties .k-panel-scroll')).not.toBeNull());
  return { engine, ...utils };
}

function selectFirstCard() {
  const card = within(screen.getByRole('listbox', { name: 'Sewing order' })).getAllByRole('option')[0];
  fireEvent.pointerDown(card, { button: 0 });
  fireEvent.pointerUp(card, { button: 0 });
}

describe('UX review 1', () => {
  it('F2: object actions sit under the object header; F24: threads in the status bar', async () => {
    await renderApp({ design: design() });
    selectFirstCard();
    const group = await screen.findByRole('group', { name: 'Object actions' });
    expect(within(group).getByRole('button', { name: /Duplicate/ })).toBeTruthy();
    expect(within(group).getByRole('button', { name: /Delete/ })).toBeTruthy();
    expect(within(group).getByRole('button', { name: /Add satin border/ })).toBeTruthy();
    await waitFor(() => expect(document.querySelector('.k-statusbar .s-colors')?.textContent).toMatch(/Threads\s*1.*colour change/));
  });

  it('F5: the tool hint is in the status bar; F6: Enter on the canvas places the tool’s object', async () => {
    const { engine } = await renderApp();
    fireEvent.keyDown(window, { key: 'r' });
    await waitFor(() => expect(document.querySelector('.k-statusbar .k-status-hint')?.textContent).toMatch(/Drag to draw/));
    // only the options chip (in a corner) is on the canvas — no hint text over the work
    expect(document.querySelector('.k-tool-options .k-tool-hint')).toBeNull();
    const canvas = screen.getByRole('application', { name: 'Design canvas' });
    canvas.focus();
    await act(async () => {
      fireEvent.keyDown(canvas, { key: 'Enter' });
      await new Promise((r) => setTimeout(r, 30));
    });
    await waitFor(() => expect(engine.mock.getDesign().objects).toHaveLength(1));
    expect(engine.mock.getDesign().objects[0].name).toBe('Rectangle 1');
  });

  it('F6: "Add text" in the empty state adds text right away', async () => {
    const { engine } = await renderApp();
    fireEvent.click(screen.getByRole('button', { name: /Add text/ }));
    await waitFor(() => expect(engine.mock.getDesign().objects[0]?.shape.type).toBe('text'));
  });

  it('F12/F13: the welcome needs a choice or Skip; outside clicks do not dismiss it', async () => {
    const { engine } = await renderApp({ settings: {} });
    await screen.findByText('Welcome to Kasnak');
    expect(screen.getByRole('button', { name: /Next/ }).hasAttribute('disabled')).toBe(true);
    fireEvent.pointerDown(document.body);
    expect(screen.getByText('Welcome to Kasnak')).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'Skip' }));
    await waitFor(() => expect(screen.queryByText('Welcome to Kasnak')).toBeNull());
    expect(engine.mock.settings.get(SETTINGS.firstRun)).toBe(true);
    expect(engine.mock.settings.has(SETTINGS.machine)).toBe(false);
  });

  it('F15: the web empty state offers tracing and points to the desktop app', async () => {
    await renderApp({ platform: 'web' });
    expect(screen.getByRole('button', { name: /Trace an image/ })).toBeTruthy();
    expect(screen.getByRole('button', { name: /Image to embroidery: in the free desktop app/ })).toBeTruthy();
  });

  it('F26: recovery lists each design with a checkbox; only the chosen ones are restored', async () => {
    const d = createMockEngine().mock.getDesign();
    d.objects = [makePathObject(rectanglePath({ x: 0, y: 0 }, { x: 5, y: 5 }), 0, 'A')];
    const bytes = new TextEncoder().encode(JSON.stringify(d));
    const now = new Date().toISOString();
    const { engine } = await renderApp({
      recoveries: [
        { docKey: 'k1', name: 'Rose', savedAt: now, bytes },
        { docKey: 'k2', name: 'Tulip', savedAt: now, bytes },
      ],
    });
    const dlg = await screen.findByRole('dialog', { name: 'Restore unsaved work?' });
    const boxes = within(dlg).getAllByRole('checkbox');
    expect(boxes).toHaveLength(2);
    fireEvent.click(boxes[1]);
    fireEvent.click(within(dlg).getByRole('button', { name: 'Restore 1' }));
    await waitFor(() => expect(screen.getAllByRole('tab')).toHaveLength(1));
    await waitFor(() => expect(engine.mock.clearedRecoveries).toEqual(expect.arrayContaining(['k1', 'k2'])));
  });

  it('F35: the command palette finds actions by synonyms', async () => {
    await renderApp();
    fireEvent.keyDown(window, { key: 'k', ctrlKey: true });
    const input = await screen.findByRole('textbox');
    fireEvent.change(input, { target: { value: 'lettering' } });
    expect(await screen.findByText('Add text')).toBeTruthy();
  });

  it('F8: double-click a tab to rename the document', async () => {
    const { engine } = await renderApp({ design: design() });
    const tab = screen.getAllByRole('tab')[0];
    fireEvent.doubleClick(tab);
    const input = await screen.findByRole('textbox', { name: 'Rename' });
    fireEvent.change(input, { target: { value: 'Patch for Ayşe' } });
    fireEvent.keyDown(input, { key: 'Enter' });
    fireEvent.blur(input);
    await waitFor(() => expect(engine.mock.getDesign().meta.name).toBe('Patch for Ayşe'));
    expect(screen.getAllByRole('tab')[0].textContent).toMatch(/^Patch for Ayşe/);
  });

  it('F33: flat / realistic switch on the canvas (desktop only); F9: web tab shortcuts use Alt', async () => {
    await renderApp();
    expect(screen.getByRole('radiogroup', { name: 'Stitch view' })).toBeTruthy();
    cleanup();
    await renderApp({ platform: 'web' });
    expect(screen.queryByRole('radiogroup', { name: 'Stitch view' })).toBeNull();
    expect(screen.getByRole('button', { name: 'New tab' }).getAttribute('title')).toMatch(/Alt\+T/);
  });
});
