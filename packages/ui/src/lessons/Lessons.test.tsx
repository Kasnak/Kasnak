// Beginner lessons (D-119): every lesson is walked in the real app (mock engine) the way a beginner
// does it. At each step the card must point at a control that exists (the highlighted element is
// the one clicked or typed into), and the step must move on only when it really happened.

import { afterEach, describe, expect, it, vi } from 'vitest';
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { KasnakApp } from '../KasnakApp';
import { createMockEngine, type MockEngineOptions } from '../testing/mockEngine';
import { SETTINGS } from '../store/controller';
import { createI18n, LANGUAGES } from '../i18n';
import { ar } from '../i18n/ar';
import { lessonsEn } from './i18n';
import { LESSONS, resolveSelector } from './lessons';
import type { AppMenuItem, AppMenuSection, HostApi, KObject } from '@kasnak/engine-api';
import type { AppState } from '../store/store';
import type { Controller } from '../store/controller';
import { LESSONS_SETTING } from './state';

afterEach(cleanup);

const WAIT = { timeout: 3000 };

async function renderApp(opts: MockEngineOptions = {}) {
  const engine = createMockEngine({ ...opts, settings: { [SETTINGS.firstRun]: true, ...(opts.settings ?? {}) } });
  render(<KasnakApp engine={engine} />);
  await waitFor(() => expect(document.querySelector('.k-properties .k-panel-scroll')).not.toBeNull());
  return engine;
}

const card = () => document.querySelector<HTMLElement>('.k-lesson');
/** Waits until the card shows this step (its heading). */
const atStep = (title: string) => waitFor(() => expect(card()?.querySelector('h3')?.textContent).toBe(title), WAIT);
/** The highlighted control (it must exist). */
async function target(): Promise<HTMLElement> {
  let el: HTMLElement | null = null;
  await waitFor(() => {
    el = document.querySelector<HTMLElement>('[data-lesson-target]');
    expect(el).not.toBeNull();
  }, WAIT);
  return el as unknown as HTMLElement;
}
const steps = (id: string) => lessonsEn[id as 'first'].steps as Record<string, { title: string }>;

function typeInto(field: HTMLElement, text: string) {
  fireEvent.focus(field);
  fireEvent.change(field, { target: { value: text } });
  fireEvent.keyDown(field, { key: 'Enter' });
  fireEvent.blur(field);
}

async function openList() {
  fireEvent.click(screen.getByRole('button', { name: lessonsEn.emptyLink }));
  await waitFor(() => expect(card()).not.toBeNull());
}

async function exportFile(engine: ReturnType<typeof createMockEngine>) {
  fireEvent.click(await target()); // the top bar's Export
  await waitFor(() => expect(document.querySelector('[data-lesson-target]')?.getAttribute('data-lesson')).toBe('export-go'), WAIT);
  const saved = engine.mock.saved.length;
  await act(async () => {
    fireEvent.click(await target());
  });
  await waitFor(() => expect(engine.mock.saved.length).toBe(saved + 1), WAIT);
}

describe('beginner lessons (D-119)', () => {
  it('walks "Your first design", "Shapes and fills" and "Getting it on fabric" on real controls', async () => {
    const engine = await renderApp();
    await openList();
    fireEvent.click(screen.getByRole('button', { name: `Start: ${lessonsEn.first.title}` }));

    // 1 · Your first design
    const first = steps('first');
    await atStep(first.text.title);
    expect((await target()).dataset.lesson).toBe('empty-text');
    // the pressed Start is gone: the focus is on the new step's heading, not lost on <body>
    await waitFor(() => expect(document.activeElement?.textContent?.trim()).toBe(first.text.title));
    // pause folds the card and drops the highlight; resume brings both back
    fireEvent.click(screen.getByRole('button', { name: lessonsEn.card.pause }));
    await waitFor(() => expect(screen.getByText(new RegExp(lessonsEn.card.paused))).toBeTruthy());
    expect(document.querySelector('[data-lesson-target]')).toBeNull();
    await waitFor(() => expect(document.activeElement?.classList.contains('k-lesson-focus')).toBe(true));
    fireEvent.click(screen.getByRole('button', { name: lessonsEn.card.resume }));
    await waitFor(() => expect(document.activeElement?.textContent?.trim()).toBe(first.text.title));
    fireEvent.click(await target());

    await atStep(first.type.title);
    const box = await target();
    expect(box.tagName).toBe('TEXTAREA');
    fireEvent.change(box, { target: { value: 'Ayşe' } });
    fireEvent.keyDown(box, { key: 'Enter', ctrlKey: true });

    await atStep(first.font.title);
    fireEvent.click(await target());
    const fonts = await screen.findAllByRole('option');
    fireEvent.click(fonts.find((o) => o.getAttribute('aria-selected') === 'false') as HTMLElement);

    await atStep(first.size.title);
    const height = await target();
    expect(height.getAttribute('aria-label')).toBe('Letter height');
    typeInto(height, '20');

    await atStep(first.sew.title);
    fireEvent.click(await target());

    await atStep(first.export.title);
    await exportFile(engine);
    await atStep(lessonsEn.card.finished);
    await waitFor(() => expect(engine.mock.settings.get(LESSONS_SETTING)).toMatchObject({ done: ['first'] }));

    // 2 · Shapes and fills, straight from "Next lesson"
    fireEvent.click(screen.getByRole('button', { name: `${lessonsEn.card.next}: ${lessonsEn.shapes.title}` }));
    const shapes = lessonsEn.shapes.steps;
    await atStep(shapes.tool.title);
    expect((await target()).dataset.tool).toBe('ellipse');
    fireEvent.click(await target());
    await atStep(shapes.draw.title);
    // the keyboard way to draw: Enter on the canvas places the tool's shape (UX F6)
    fireEvent.keyDown(document.querySelector('.k-canvas') as HTMLElement, { key: 'Enter' });

    await atStep(shapes.satin.title);
    fireEvent.click(within(await target()).getByRole('radio', { name: /Satin/ }));
    await atStep(shapes.fill.title);
    fireEvent.click(within(await target()).getByRole('radio', { name: /Fill/ }));
    await atStep(shapes.angle.title);
    fireEvent.click(within(await target()).getByRole('button', { name: /90/ }));
    await atStep(shapes.color.title);
    fireEvent.click(within(await target()).getAllByRole('radio')[2]);
    await atStep(shapes.border.title);
    expect((await target()).dataset.lesson).toBe('add-border');
    fireEvent.click(await target());
    await atStep(lessonsEn.card.finished);
    const objects = engine.mock.getDesign().objects;
    expect(objects.filter((o) => o.shape.type !== 'text').map((o) => o.stitch.type)).toEqual(['fill', 'satin']);

    // 4 · Getting it on fabric, from the list (the hoop has a design, so its first step is skipped)
    fireEvent.click(screen.getByRole('button', { name: lessonsEn.card.all }));
    fireEvent.click(screen.getByRole('button', { name: `Start: ${lessonsEn.fabric.title}` }));
    const fabric = lessonsEn.fabric.steps;
    await atStep(fabric.machine.title);
    const machine = await target();
    expect(machine.getAttribute('aria-label')).toBe('Machine and hoop');
    fireEvent.click(machine); // open: the step waits until the picker is closed again
    await waitFor(() => expect(machine.getAttribute('aria-expanded')).toBe('true'));
    await new Promise((r) => setTimeout(r, 400));
    expect(card()?.querySelector('h3')?.textContent).toBe(fabric.machine.title);
    fireEvent.click(machine);

    await atStep(fabric.fabric.title);
    const fabricMenu = await target();
    fireEvent.keyDown(fabricMenu, { key: 'Enter' });
    const items = await waitFor(() => {
      const list = [...document.querySelectorAll<HTMLElement>('.k-fabric-menu [role="menuitem"]')];
      expect(list.length).toBeGreaterThan(1);
      return list;
    });
    fireEvent.click(items[1]);

    await atStep(fabric.order.title);
    const strip = await target();
    expect(strip.getAttribute('role')).toBe('listbox');
    fireEvent.keyDown(within(strip).getAllByRole('option')[0], { key: 'ArrowRight', altKey: true });

    await atStep(fabric.look.title);
    fireEvent.click(await target());
    await atStep(fabric.save.title);
    fireEvent.keyDown(await screen.findByRole('dialog'), { key: 'Escape' });
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    await exportFile(engine);
    await atStep(lessonsEn.card.finished);
    await waitFor(() => expect(engine.mock.settings.get(LESSONS_SETTING)).toMatchObject({ done: ['first', 'shapes', 'fabric'] }));
  }, 30000);

  it('walks "From a picture" in the desktop app', async () => {
    const engine = await renderApp();
    await openList();
    fireEvent.click(screen.getByRole('button', { name: `Start: ${lessonsEn.picture.title}` }));
    const picture = lessonsEn.picture.steps;
    await atStep(picture.open.title);
    expect((await target()).dataset.lesson).toBe('empty-image');
    fireEvent.click(await target());
    await atStep(picture.pick.title);
    const png = new Uint8Array(33);
    png.set([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13, 0x49, 0x48, 0x44, 0x52]);
    new DataView(png.buffer).setUint32(16, 200);
    new DataView(png.buffer).setUint32(20, 100);
    engine.mock.nextOpenFile = { name: 'logo.png', bytes: png };
    fireEvent.click(await target());
    await atStep(picture.make.title);
    await act(async () => {
      fireEvent.click(await target());
    });
    await atStep(picture.clean.title);
    const strip = await target();
    fireEvent.click(within(strip).getAllByRole('button', { name: 'Delete' })[0]);
    await atStep(picture.sew.title);
    fireEvent.click(await target());
    await atStep(lessonsEn.card.finished);
  }, 15000);

  it('the web edition says the picture lesson is in the desktop app', async () => {
    await renderApp({ platform: 'web' });
    await openList();
    const row = screen.getByText(lessonsEn.picture.title).closest('li') as HTMLElement;
    expect(within(row).getByText(new RegExp(lessonsEn.card.desktopOnly))).toBeTruthy();
    expect(within(row).queryByRole('button', { name: /Start/ })).toBeNull();
    expect(screen.getAllByRole('button', { name: /^Start: / })).toHaveLength(3);
  });

  it('is offered once, when the first-start welcome closes', async () => {
    const engine = createMockEngine();
    render(<KasnakApp engine={engine} />);
    const welcome = await screen.findByRole('dialog');
    fireEvent.click(within(welcome).getByRole('button', { name: 'Skip' }));
    await waitFor(() => expect(card()?.querySelector('h3')?.textContent).toBe(lessonsEn.card.offerTitle));
    await waitFor(() => expect(engine.mock.settings.get(LESSONS_SETTING)).toMatchObject({ offered: true }));
    fireEvent.click(screen.getByRole('button', { name: lessonsEn.card.notNow }));
    expect(card()).toBeNull();
  });

  it('in Arabic the lessons are Arabic, read right to left, and the ring is on the real button', async () => {
    const engine = createMockEngine({ settings: { [SETTINGS.firstRun]: true, [SETTINGS.language]: 'ar' } });
    const set = vi.fn(async (..._: unknown[]) => undefined);
    (engine.host as HostApi).appMenu = { set };
    render(<KasnakApp engine={engine} />);
    await waitFor(() => expect(document.documentElement.dir).toBe('rtl'));
    await waitFor(() => expect(set).toHaveBeenCalled());
    const onAction = (set.mock.calls.at(-1) as unknown as [unknown, unknown, unknown, (id: string) => void])[3];
    act(() => onAction('help.lessons'));
    await atStep(ar.lessons.card.title);
    // no direction or language of its own: the card follows the right-to-left interface
    expect(card()?.hasAttribute('dir')).toBe(false);
    expect(card()?.hasAttribute('lang')).toBe(false);
    fireEvent.click(screen.getByRole('button', { name: `${ar.lessons.card.start}: ${ar.lessons.first.title}` }));
    await atStep(ar.lessons.first.steps.text.title);
    const addText = await target();
    expect(addText.dataset.lesson).toBe('empty-text');
    // the bold name in the text is the highlighted button's own Arabic label
    expect(card()?.querySelector('.k-lesson-text strong')?.textContent).toBe(ar.empty.text);
    expect(addText.textContent).toContain(ar.empty.text);
    fireEvent.click(addText);
    await atStep(ar.lessons.first.steps.type.title);
    expect((await target()).tagName).toBe('TEXTAREA');
  });

  it('is not offered by the welcome window opened at the templates (an upgrading user)', async () => {
    const engine = await renderApp();
    fireEvent.click(screen.getByRole('button', { name: /Start from a template/ }));
    const welcome = await screen.findByRole('dialog');
    fireEvent.click(within(welcome).getByRole('button', { name: 'Close' }));
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    await new Promise((r) => setTimeout(r, 400));
    expect(card()).toBeNull();
    expect(engine.mock.settings.has(LESSONS_SETTING)).toBe(false);
  });

  it('with the menus in the macOS menu bar: Help has the lessons, and their targets stay in the window', async () => {
    const engine = createMockEngine({ settings: { [SETTINGS.firstRun]: true } });
    const set = vi.fn(async (..._: unknown[]) => undefined);
    (engine.host as HostApi).appMenu = { set };
    render(<KasnakApp engine={engine} />);
    await waitFor(() => expect(set).toHaveBeenCalled());
    const [, menus, , onAction] = set.mock.calls.at(-1) as unknown as [AppMenuItem[], AppMenuSection[], unknown, (id: string) => void];
    const help = menus.find((m) => m.label === 'Help')!.items;
    expect(help).toContainEqual(expect.objectContaining({ kind: 'action', id: 'help.lessons', label: lessonsEn.menu, enabled: true }));
    act(() => onAction('help.lessons'));
    await waitFor(() => expect(card()?.querySelector('h3')?.textContent).toBe(lessonsEn.card.title));
    fireEvent.click(screen.getByRole('button', { name: `Start: ${lessonsEn.first.title}` }));
    await atStep(steps('first').text.title);
    expect((await target()).dataset.lesson).toBe('empty-text');
    // the in-window menus are gone, but no lesson step points at a menu: its buttons are still in the window
    expect(screen.queryByRole('button', { name: 'Main menu' })).toBeNull();
    for (const key of ['sim.button', 'finalLook.button', 'export.button', 'machine.pickerTip', 'fabric.title']) {
      expect(document.querySelector(resolveSelector({ t: (k: string) => createI18n('en').t(k) } as unknown as Controller, `[aria-label="{${key}}"]`)), key).not.toBeNull();
    }
    const inMenus = LESSONS.flatMap((l) => l.steps.flatMap((s) => s.targets ?? [])).filter((sel) => /role="?menuitem|k-menu/.test(sel));
    expect(inMenus).toEqual([]);
  });

  describe('step checks', () => {
    const step = (lesson: string, id: string) => LESSONS.find((l) => l.id === lesson)!.steps.find((s) => s.id === id)!;
    const app = (o: Record<string, unknown>) => ({ design: { objects: [] }, production: { history: [] }, toasts: [], ...o }) as unknown as AppState;
    const ctx = (s: AppState, start: AppState, base = start) => ({ c: { t: (k: string) => (k === 'sequence.autoDone' ? 'Sewing order improved.' : k) } as unknown as Controller, s, start, base, target: null, memo: {} });
    const text = (id: string, font: string) => ({ id, shape: { type: 'text', text: 'A', font: { source: 'builtin', id: font }, height_mm: 10 }, stitch: { type: 'satin' }, thread: 0 }) as unknown as KObject;

    it('a machine file counts when its worksheet or picture is recorded after it', () => {
      const old = { id: 'old', kind: 'machine' };
      const start = app({ production: { history: [old] } });
      const now = app({ production: { history: [{ id: 'png', kind: 'picture' }, { id: 'pdf', kind: 'worksheet' }, { id: 'new', kind: 'machine' }, old] } });
      for (const s of [step('first', 'export'), step('fabric', 'save')]) {
        expect(s.done(ctx(now, start))).toBe(true);
        expect(s.done(ctx(app({ production: { history: [{ id: 'png', kind: 'picture' }, old] } }), start))).toBe(false);
      }
    });

    it('an object made again during the step (undo, delete) is compared from when the step first saw it', () => {
      const font = step('first', 'font');
      const x = ctx(app({ design: { objects: [text('t2', 'kasnak-sans')] } }), app({ design: { objects: [] } }));
      expect(font.done(x)).toBe(false);
      expect(font.done({ ...x, s: app({ design: { objects: [text('t2', 'kasnak-script')] } }) })).toBe(true);
    });

    it('the sewing-order step accepts Auto-sequence also when the order stays', () => {
      const order = step('fabric', 'order');
      const objects = [text('a', 'x'), text('b', 'x')];
      const start = app({ design: { objects } });
      expect(order.done(ctx(app({ design: { objects } }), start))).toBe(false);
      expect(order.done(ctx(app({ design: { objects }, toasts: [{ id: 7, kind: 'success', message: 'Sewing order improved.' }] }), start))).toBe(true);
    });
  });

  it('every language has the lessons, with the same names in bold, and every name a step shows', async () => {
    const flat = (o: object, p = ''): [string, string][] =>
      Object.entries(o).flatMap(([k, v]) => (typeof v === 'string' ? [[`${p}${k}`, v]] : flat(v as object, `${p}${k}.`)));
    const en = new Map(flat(lessonsEn));
    const vars = (s: string) => [...s.matchAll(/\{\{(\w+)\}\}/g)].map((m) => m[1]).sort();
    const BOLD = /<b>\{\{(\w+)\}\}<\/b>/g;
    const bold = (s: string) => [...s.matchAll(BOLD)].map((m) => m[1]).sort();
    const i18n = createI18n('en');
    for (const { id } of LANGUAGES) {
      await i18n.changeLanguage(id); // the beta languages load their own chunk, lessons included
      const own = new Map(flat((i18n.getResourceBundle(id, 'translation') as { lessons: object }).lessons));
      expect([...own.keys()], id).toEqual([...en.keys()]);
      for (const [k, v] of en) {
        const text = own.get(k) ?? '';
        expect(vars(text), `${id}: ${k}`).toEqual(vars(v));
        // a button name is bold wherever English has it bold, and nothing else is marked up
        expect(bold(text), `${id}: ${k}`).toEqual(bold(v));
        expect(text.replace(BOLD, ''), `${id}: ${k}`).not.toMatch(/[<>]/);
        // right to left the interface is mirrored: the panel is on the left, the tools on the right
        const side = { ar: { right: 'اليمين', left: 'اليسار' }, he: { right: 'ימין', left: 'שמאל' } }[id as string];
        if (side && /on the right/.test(v)) expect(text, `${id}: ${k}`).toContain(side.left);
        if (side && /on the left/.test(v)) expect(text, `${id}: ${k}`).toContain(side.right);
      }
    }
    await i18n.changeLanguage('en');
    for (const lesson of LESSONS) {
      expect(i18n.exists(`lessons.${lesson.id}.title`)).toBe(true);
      for (const step of lesson.steps) {
        // the text for a mouse and the one for a finger may name different buttons
        const both = ['body', 'body_touch'].map((k) => en.get(`${lesson.id}.steps.${step.id}.${k}`) ?? '').join();
        expect(i18n.exists(`lessons.${lesson.id}.steps.${step.id}.title`), `${lesson.id}.${step.id}`).toBe(true);
        // every {{name}} in the text has a real control's label behind it
        expect([...new Set(vars(both))].sort(), `${lesson.id}.${step.id}`).toEqual(Object.keys(step.names ?? {}).sort());
        for (const key of Object.values(step.names ?? {})) expect(i18n.exists(key), key).toBe(true);
      }
    }
  });
});
