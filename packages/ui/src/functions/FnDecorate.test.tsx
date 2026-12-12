// ui-fn (arrange/digitize), owner report 2026-10-27, in the whole app on the mock engine:
//   - backing out of a decoration is obvious: None before Mirror / Wreath / Array (selection bar and
//     function panel) and "Remove decoration" at the top of the linked copies (one undo step, toast
//     with Undo); a press on the active kind opens the function, never removes; the other ways out —
//     motif → plain stitch, Remove blend layer, Remove envelope at the top, Remove branching for one
//     object of a unit;
//   - the Decorate menu (between Shape and View) and the tool bar's Decorate button; its entries
//     left the Arrange menu; with nothing selected an item says "Select an object first";
//   - Help ▸ About Kasnak and the version in the Settings footer (D-65).

import { afterEach, describe, expect, it } from 'vitest';
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { defaultStitch, type BuildInfo, type Design, type KObject, type StitchKind } from '@kasnak/engine-api';
import { KasnakApp } from '../KasnakApp';
import { createMockEngine, type MockEngine, type MockEngineOptions } from '../testing/mockEngine';
import { SETTINGS } from '../store/controller';
import { makePathObject } from '../lib/objects';
import { rectanglePath } from '../lib/shapes';
import { buildReport, builtText, packageVersion, shownBuild, versionLine } from '../app/buildInfo';
import { DECORATE_SECTIONS } from '../components/shell/DecorateMenu';
import uiPackage from '../../package.json';

afterEach(cleanup);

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

const sq = (x0: number, y0: number, x1: number, y1: number, name: string, stitch: StitchKind = defaultStitch('fill')): KObject => makePathObject(rectanglePath({ x: x0, y: y0 }, { x: x1, y: y1 }), 0, name, stitch);

async function renderApp(objects: KObject[], opts: MockEngineOptions = {}, setup?: (e: MockEngine) => void) {
  const base = createMockEngine().mock.getDesign();
  const design: Design = { ...base, objects };
  // D-69: the studio style shows the full menu bar these tests open
  const engine = createMockEngine({ ...opts, design, settings: { [SETTINGS.firstRun]: true, [SETTINGS.uiStyle]: 'studio', ...(opts.settings ?? {}) } });
  setup?.(engine);
  render(<KasnakApp engine={engine} />);
  await waitFor(() => expect(document.querySelector('.k-properties .k-panel-scroll')).not.toBeNull());
  if (objects.length) await waitFor(() => expect(engine.mock.calls.filter((x) => x === 'objectBounds').length).toBeGreaterThan(0));
  return { engine, d: () => engine.mock.getDesign() };
}

const film = () => within(screen.getByRole('listbox', { name: /Sewing order|Dikiş sırası/ }));
function pick(n: number) {
  const card = film().getAllByRole('option')[n];
  fireEvent.pointerDown(card, { button: 0 });
  fireEvent.pointerUp(card, { button: 0 });
}
const selected = () => film().getAllByRole('option').map((o) => o.getAttribute('aria-selected') === 'true');
const undoTitle = () => screen.getAllByRole('button', { name: /^(Undo|Geri al)/ })[0].getAttribute('aria-label') ?? '';
const bar = () => screen.queryByRole('toolbar', { name: /Selection actions|Seçim işlemleri/ });
const fnPanel = (name: string) => screen.findByRole('complementary', { name });
const key = (k: string, init: KeyboardEventInit = {}) => act(async () => void fireEvent.keyDown(window, { key: k, ...init }));
const kinds = (el: HTMLElement) => within(within(el).getByRole('group', { name: /Kind of copies|Kopya türü/ })).getAllByRole('button');

describe('backing out of a decoration (owner report 2026-10-27)', () => {
  it('None in the selection bar removes the copies and the link: one undo step, a toast with Undo', async () => {
    const { d } = await renderApp([sq(10, -10, 30, 10, 'Petal'), sq(-30, -10, -10, 10, 'Leaf')]);
    pick(0);
    let b = within((await waitFor(() => bar()))!);
    // an object without copies: None is the pressed one
    expect(kinds(bar()!).map((x) => [x.textContent?.trim(), x.getAttribute('aria-pressed')])).toEqual([
      ['None', 'true'],
      ['Mirror', 'false'],
      ['Wreath', 'false'],
      ['Array', 'false'],
    ]);
    fireEvent.click(b.getByRole('button', { name: /Wreath/ }));
    await waitFor(() => expect(d().objects).toHaveLength(7));
    // a press on the active kind only shows its settings
    b = within(bar()!);
    await waitFor(() => expect(b.getByRole('button', { name: /Wreath/ }).getAttribute('aria-pressed')).toBe('true'));
    fireEvent.click(within(await fnPanel('Linked copies')).getAllByRole('button', { name: 'Close' })[0]);
    await waitFor(() => expect(screen.queryByRole('complementary', { name: 'Linked copies' })).toBeNull());
    fireEvent.click(within(bar()!).getByRole('button', { name: /Wreath/ }));
    expect(await fnPanel('Linked copies')).toBeTruthy();
    expect(d().objects).toHaveLength(7);
    // None: copies and link go, the source stays selected
    fireEvent.click(within(bar()!).getByRole('button', { name: /None/ }));
    await waitFor(() => expect(d().objects).toHaveLength(2));
    expect(d().links ?? []).toEqual([]);
    expect(selected()).toEqual([true, false]);
    await waitFor(() => expect(undoTitle()).toBe('Undo Remove decoration'));
    const toast = await screen.findByText('Decoration removed.');
    fireEvent.click(within(toast.closest('.k-toast') as HTMLElement).getByRole('button', { name: 'Undo' }));
    await waitFor(() => expect(d().objects).toHaveLength(7));
    expect(d().links).toHaveLength(1);
  });

  it('the linked copies function has Remove decoration at the top (Turkish: Süslemeyi kaldır)', async () => {
    const { d } = await renderApp([sq(10, -10, 30, 10, 'Petal')], { settings: { [SETTINGS.language]: 'tr' } });
    pick(0);
    fireEvent.click(within((await waitFor(() => bar()))!).getByRole('button', { name: /Ayna/ }));
    const panel = await fnPanel('Bağlı kopyalar');
    await waitFor(() => expect(d().objects).toHaveLength(2));
    // right after the kind buttons, before the settings
    const remove = within(panel).getByRole('button', { name: /Süslemeyi kaldır/ });
    const group = within(panel).getByRole('group', { name: /Kopya türü|Kind of copies/ });
    expect(group.compareDocumentPosition(remove) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    const firstField = within(panel).getAllByRole('spinbutton')[0];
    expect(remove.compareDocumentPosition(firstField) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(kinds(panel)[0].textContent?.trim()).toBe('Yok');
    fireEvent.click(remove);
    await waitFor(() => expect(d().objects).toHaveLength(1));
    await waitFor(() => expect(undoTitle()).toMatch(/Süslemeyi kaldır/));
    await screen.findByText('Süsleme kaldırıldı.');
    await key('z', { ctrlKey: true });
    await waitFor(() => expect(d().objects).toHaveLength(2));
  });

  it('motif lines go back to plain running stitch; a blend layer is removed from either object', async () => {
    const vine = makePathObject({ subpaths: [{ closed: false, nodes: [{ p: { x: -40, y: 30 }, kind: 'corner' }, { p: { x: -10, y: 30 }, kind: 'corner' }] }] }, 0, 'Vine', defaultStitch('motif_run'));
    const { d } = await renderApp([sq(10, -10, 30, 10, 'Petal'), vine]);
    pick(1);
    fireEvent.click(await screen.findByRole('button', { name: 'Back to plain running stitch' }));
    await waitFor(() => expect(d().objects[1].stitch.type).toBe('run'));
    await waitFor(() => expect(undoTitle()).toMatch(/Stitch type/));
    // blend: the layer offers Remove blend layer; the base gets its full density back
    pick(0);
    await key('B', { shiftKey: true });
    await waitFor(() => expect(d().objects).toHaveLength(3));
    expect(d().objects[0].stitch).toHaveProperty('density_profile.stops');
    const remove = await screen.findByRole('button', { name: 'Remove blend layer' });
    expect(screen.queryByRole('button', { name: 'Blend two colours' })).toBeNull();
    fireEvent.click(remove);
    await waitFor(() => expect(d().objects).toHaveLength(2));
    expect((d().objects[0].stitch as { density_profile?: unknown }).density_profile ?? null).toBeNull();
    expect(selected()).toEqual([true, false]);
    await screen.findByText('Blend layer removed.');
    await waitFor(() => expect(screen.getByRole('button', { name: 'Blend two colours' })).toBeTruthy());
    await key('z', { ctrlKey: true });
    await waitFor(() => expect(d().objects).toHaveLength(3));
  });

  it('Remove envelope sits at the top of the envelope; one object of a unit can remove the branching', async () => {
    const { d } = await renderApp([sq(10, -10, 30, 10, 'Petal'), sq(-30, -10, -10, 10, 'Leaf')]);
    pick(0);
    fireEvent.click(within((await waitFor(() => bar()))!).getByRole('button', { name: 'Envelope' }));
    const panel = await fnPanel('Envelope');
    expect(within(panel).queryByRole('button', { name: 'Remove envelope' })).toBeNull();
    fireEvent.click(within(within(panel).getByRole('radiogroup', { name: 'Envelope shapes' })).getByRole('radio', { name: 'Arch up' }));
    await waitFor(() => expect(d().objects[0].envelope?.preset).toBe('arch_up'));
    const first = await waitFor(() => {
      const b = within(panel.querySelector('.k-fn-body') as HTMLElement).getAllByRole('button')[0];
      expect(b.textContent).toMatch(/Remove envelope/);
      return b;
    });
    fireEvent.click(first);
    await waitFor(() => expect(d().objects[0].envelope).toBeUndefined());
    await key('Escape');
    // branching: both, then one of them alone takes the unit apart
    await key('a', { ctrlKey: true });
    fireEvent.click(within((await waitFor(() => bar()))!).getByRole('button', { name: 'Branch' }));
    await waitFor(() => expect(d().branches).toHaveLength(1));
    pick(1);
    await waitFor(() => expect(selected()).toEqual([false, true]));
    fireEvent.click(await within((await waitFor(() => bar()))!).findByRole('button', { name: 'Remove branching' }));
    await waitFor(() => expect(d().branches ?? []).toEqual([]));
  });
});

describe('the Decorate menu and tool button (owner report 2026-10-27)', () => {
  const menuNames = () => within(screen.getByRole('navigation', { name: 'Main menu' })).getAllByRole('button').map((b) => b.textContent);
  const openMenu = async (name: string) => {
    fireEvent.keyDown(within(screen.getByRole('navigation', { name: 'Main menu' })).getByRole('button', { name }), { key: 'Enter' });
    return screen.findByRole('menu');
  };

  it('sits between Shape and View, in sections; its entries left the Arrange menu', async () => {
    await renderApp([sq(10, -10, 30, 10, 'Petal')]);
    const names = menuNames();
    expect(names.indexOf('Decorate')).toBe(names.indexOf('Shape') + 1);
    expect(names.indexOf('View')).toBe(names.indexOf('Decorate') + 1);
    const menu = await openMenu('Decorate');
    const items = within(menu).getAllByRole('menuitem').map((m) => m.textContent ?? '');
    for (const label of ['Mirror symmetry', 'Wreath / kaleidoscope', 'Array (rows × columns)', 'Remove decoration', 'Envelope', 'Blend two colours', 'Guide curves', 'Branch selected', 'Remove branching', 'Element library', 'Add frame…', 'Monogram…', 'Stitch styles…', 'Free-standing lace']) {
      expect(items.some((x) => x.includes(label)), label).toBe(true);
    }
    expect(within(menu).getAllByRole('separator')).toHaveLength(DECORATE_SECTIONS.length - 1);
    fireEvent.keyDown(menu, { key: 'Escape' });
    await waitFor(() => expect(screen.queryByRole('menu')).toBeNull());
    const arrange = await openMenu('Arrange');
    const arrangeItems = within(arrange).getAllByRole('menuitem').map((m) => m.textContent ?? '');
    for (const gone of ['Wreath', 'Mirror symmetry', 'Element library', 'Branch selected', 'Monogram']) expect(arrangeItems.some((x) => x.includes(gone)), gone).toBe(false);
    expect(arrangeItems.length).toBeGreaterThan(4);
  });

  it('with nothing selected an item says what to do instead of looking dead', async () => {
    const { d } = await renderApp([sq(10, -10, 30, 10, 'Petal')]);
    const menu = await openMenu('Decorate');
    const wreath = within(menu).getByRole('menuitem', { name: /Wreath/ });
    expect(wreath.getAttribute('aria-disabled')).toBeNull();
    fireEvent.click(wreath);
    expect(await screen.findByText('Select an object first.')).toBeTruthy();
    expect(d().objects).toHaveLength(1);
    // with the object selected it works
    pick(0);
    await openMenu('Decorate');
    fireEvent.click(within(screen.getByRole('menu')).getByRole('menuitem', { name: /Wreath/ }));
    await waitFor(() => expect(d().objects.length).toBeGreaterThan(1));
  });

  it('the tool bar button opens the same list beside it (non-modal); Elements opens its function', async () => {
    await renderApp([sq(10, -10, 30, 10, 'Petal')]);
    const group = within(screen.getByRole('toolbar', { name: 'Tools' })).getByRole('group', { name: 'Decorate' });
    fireEvent.keyDown(within(group).getByRole('button', { name: 'Decorate' }), { key: 'Enter' });
    const menu = await screen.findByRole('menu', { name: 'Decorate' });
    expect(within(menu).getAllByRole('separator')).toHaveLength(DECORATE_SECTIONS.length - 1);
    // non-modal: the canvas stays reachable (no modal overlay, nothing aria-hidden around it)
    expect(screen.getByRole('application', { name: 'Design canvas' }).closest('[aria-hidden="true"]')).toBeNull();
    fireEvent.click(within(menu).getByRole('menuitem', { name: /Element library/ }));
    expect(await fnPanel('Elements')).toBeTruthy();
  });
});

describe('version (D-65): Help ▸ About Kasnak and the Settings footer', () => {
  it('without build info: the package version and dev', async () => {
    expect(packageVersion).toBe(uiPackage.version);
    expect(packageVersion).toMatch(/^\d+\.\d+\.\d+$/);
    await renderApp([]);
    fireEvent.keyDown(within(screen.getByRole('navigation', { name: 'Main menu' })).getByRole('button', { name: 'Help' }), { key: 'Enter' });
    fireEvent.click(await screen.findByRole('menuitem', { name: /About Kasnak/ }));
    const dlg = await screen.findByRole('dialog', { name: 'About Kasnak' });
    expect(within(dlg).getByTestId('about-version').textContent).toBe(uiPackage.version);
    expect(within(dlg).getByText('dev')).toBeTruthy();
    expect(within(dlg).getByText('AGPL-3.0-or-later')).toBeTruthy();
    fireEvent.click(within(dlg).getAllByRole('button', { name: 'Close' }).at(-1)!);
    // Settings footer
    fireEvent.keyDown(window, { key: ',', ctrlKey: true });
    const settings = await screen.findByRole('dialog', { name: 'Settings' });
    expect(within(settings).getByText(`Kasnak ${uiPackage.version} (dev)`)).toBeTruthy();
    fireEvent.click(within(settings).getByRole('button', { name: 'About Kasnak' }));
    expect(await screen.findByRole('dialog', { name: 'About Kasnak' })).toBeTruthy();
  });

  it('with build info: version, local build time, commit with "+", Copy for bug reports (Turkish)', async () => {
    const info: BuildInfo = { version: '0.2.0', commit: 'dd8fa8b+', built: '2026-10-27T11:03:00Z' };
    const copied: string[] = [];
    const clip = Object.getOwnPropertyDescriptor(navigator, 'clipboard');
    Object.defineProperty(navigator, 'clipboard', { configurable: true, value: { writeText: async (s: string) => void copied.push(s) } });
    try {
      await renderApp([], { settings: { [SETTINGS.language]: 'tr' } }, (e) => {
        e.host.buildInfo = info;
      });
      fireEvent.keyDown(window, { key: ',', ctrlKey: true });
      const settings = await screen.findByRole('dialog', { name: 'Ayarlar' });
      expect(within(settings).getByText('Kasnak 0.2.0 · dd8fa8b+')).toBeTruthy();
      fireEvent.click(within(settings).getByRole('button', { name: 'Kasnak hakkında' }));
      const dlg = await screen.findByRole('dialog', { name: 'Kasnak hakkında' });
      expect(within(dlg).getByText('dd8fa8b+')).toBeTruthy();
      expect(within(dlg).getByText(/kaydedilmemiş değişikliklerle derlendi/)).toBeTruthy();
      expect(within(dlg).getByText(builtText(info.built, 'tr')!)).toBeTruthy();
      fireEvent.click(within(dlg).getByRole('button', { name: /Kopyala/ }));
      await waitFor(() => expect(copied).toHaveLength(1));
      expect(copied[0]).toMatch(/^Kasnak 0\.2\.0 \(desktop\)\nCommit: dd8fa8b\+ \(uncommitted changes\)\nBuilt: 2026-10-27T11:03:00Z\nLicence: AGPL-3\.0-or-later/);
    } finally {
      if (clip) Object.defineProperty(navigator, 'clipboard', clip);
      else delete (navigator as { clipboard?: unknown }).clipboard;
    }
  });

  it('reads the build stamp', () => {
    expect(shownBuild({})).toEqual({ version: packageVersion, commit: 'dev', dirty: false, dev: true, built: null });
    const b = shownBuild({ buildInfo: { version: '0.2.0', commit: 'abc1234', built: 'not a date' } });
    expect(b).toMatchObject({ commit: 'abc1234', dirty: false, dev: false, built: null });
    expect(versionLine(b)).toBe('0.2.0 · abc1234');
    expect(versionLine(shownBuild({ buildInfo: { version: '0.2.0', commit: 'dev', built: '2026-10-27T11:03:00Z' } }))).toBe('0.2.0 (dev)');
    expect(buildReport(b, 'web', 'en')).toContain('Built: unknown');
  });
});
