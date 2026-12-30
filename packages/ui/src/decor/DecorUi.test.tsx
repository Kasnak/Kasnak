// ui-decor (K5) in the whole app on the mock engine: motif kinds in the stitch tiles with the
// visual picker (live preview, one step), patterns and direction (radial handle on the canvas),
// linked copies (panel, canvas axis drag, film badges), simulator pins (trim here, marker, Delete),
// styles (apply, save, manager), lace mode in the Design panel with Why?, Print / PDF options,
// Turkish strings.

import { afterEach, describe, expect, it } from 'vitest';
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { defaultStitch, type Design, type KObject, type StitchKind } from '@kasnak/engine-api';
import { KasnakApp } from '../KasnakApp';
import { createMockEngine, type MockEngineOptions } from '../testing/mockEngine';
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

const sq = (x0: number, y0: number, x1: number, y1: number, name: string, stitch: StitchKind = defaultStitch('fill'), thread = 0): KObject => makePathObject(rectanglePath({ x: x0, y: y0 }, { x: x1, y: y1 }), thread, name, stitch);

function designWith(objects: KObject[], extra: Partial<Design> = {}): Design {
  const base = createMockEngine().mock.getDesign();
  return { ...base, objects, ...extra };
}

async function renderApp(objects: KObject[] = [sq(10, -10, 30, 10, 'Petal')], opts: MockEngineOptions = {}, extra: Partial<Design> = {}) {
  // D-69: the studio style shows the full menu bar these tests open
  const engine = createMockEngine({ settings: { [SETTINGS.firstRun]: true, [SETTINGS.uiStyle]: 'studio', ...(opts.settings ?? {}) }, design: designWith(objects, extra), ...opts });
  const utils = render(<KasnakApp engine={engine} />);
  await waitFor(() => expect(document.querySelector('.k-properties .k-panel-scroll')).not.toBeNull());
  await waitFor(() => expect(engine.mock.calls.filter((x) => x === 'objectBounds').length).toBeGreaterThan(0));
  await waitFor(() => expect(document.querySelector('.k-statusbar')?.textContent ?? '').toMatch(/[0-9]/));
  return { engine, ...utils, d: () => engine.mock.getDesign() };
}

const selectAll = async () => {
  fireEvent.keyDown(window, { key: 'a', ctrlKey: true });
  await screen.findByRole('radiogroup', { name: /Stitch type/ }).catch(() => undefined);
};

/** Undo label shown by the Edit menu's undo button title. */
const undoTitle = () => screen.getAllByRole('button', { name: /^Undo/ })[0].getAttribute('aria-label') ?? '';

const drag = (el: Element, from: { x: number; y: number }, to: { x: number; y: number }) => {
  fireEvent.pointerDown(el, { button: 0, clientX: from.x, clientY: from.y, pointerId: 1 });
  fireEvent.pointerMove(el, { button: 0, clientX: (from.x + to.x) / 2, clientY: (from.y + to.y) / 2, pointerId: 1 });
  fireEvent.pointerMove(el, { button: 0, clientX: to.x, clientY: to.y, pointerId: 1 });
  fireEvent.pointerUp(el, { button: 0, clientX: to.x, clientY: to.y, pointerId: 1 });
};

describe('motif run / motif fill (OS-09, FS-10)', () => {
  it('stitch tiles offer motif kinds; the picker previews live and applies one step', async () => {
    const { engine, d } = await renderApp();
    await selectAll();
    const kinds = await screen.findByRole('radiogroup', { name: 'Stitch type' });
    fireEvent.click(within(kinds).getByRole('radio', { name: 'Motif fill' }));
    await waitFor(() => expect(d().objects[0].stitch).toMatchObject({ type: 'motif_fill', motif: 'builtin:flower' }));
    const btn = await screen.findByRole('button', { name: 'Motif: Flower' });
    fireEvent.click(btn);
    const group = await screen.findByRole('radiogroup', { name: 'Motif' });
    // the library is drawn (32 built-ins, 20 of them motifs)
    await waitFor(() => expect(within(group).getAllByRole('radio').length).toBe(20));
    const before = engine.mock.calls.filter((x) => x === 'previewPattern').length;
    fireEvent.pointerEnter(within(group).getByRole('radio', { name: 'Heart' }));
    await waitFor(() => expect(engine.mock.calls.filter((x) => x === 'previewPattern').length).toBeGreaterThan(before));
    expect(d().objects[0].stitch).toMatchObject({ motif: 'builtin:flower' });
    fireEvent.click(within(group).getByRole('radio', { name: 'Heart' }));
    await waitFor(() => expect(d().objects[0].stitch).toMatchObject({ motif: 'builtin:heart' }));
    await waitFor(() => expect(undoTitle()).toMatch(/Change motif/));
    // the parameters
    expect(screen.getByRole('spinbutton', { name: 'Motif size' })).toBeTruthy();
    expect(screen.getByRole('spinbutton', { name: 'Row spacing' })).toBeTruthy();
  });
});

describe('patterns and direction (FS-05 … FS-09, FS-18)', () => {
  it('radial fill: switch on, drag the centre handle on the canvas (one step)', async () => {
    const { d } = await renderApp();
    await selectAll();
    fireEvent.click(await screen.findByRole('button', { name: 'Patterns and direction' }));
    fireEvent.click(screen.getByRole('switch', { name: 'Radial (rows from a centre)' }));
    await waitFor(() => expect(d().objects[0].stitch).toMatchObject({ radial_centre: { x: 20, y: 0 } }));
    const knob = await waitFor(() => {
      const k = document.querySelector('.k-decor-knob.radial');
      expect(k).not.toBeNull();
      return k!;
    });
    drag(knob, { x: 100, y: 100 }, { x: 140, y: 100 });
    await waitFor(() => {
      const s = d().objects[0].stitch;
      expect(s.type === 'fill' && s.radial_centre!.x).toBeGreaterThan(20);
    });
    await waitFor(() => expect(undoTitle()).toMatch(/Move radial centre/));
    // texture picker, guide-curve / split-line tools, blend
    expect(screen.getByRole('button', { name: /^Fill pattern: None/ })).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: /Draw guide curves/ }));
    await waitFor(() => expect(document.querySelector('.k-tool-options')?.textContent).toMatch(/None/));
    fireEvent.click(screen.getByRole('button', { name: /^Done/ }));
    fireEvent.click(screen.getByRole('button', { name: /Blend two colours/ }));
    await waitFor(() => expect(d().objects).toHaveLength(2));
  });
});

describe('linked copies (AR-18 … AR-20)', () => {
  // ui-fixes (owner report 2026-10-26): made from the selection bar; only the source stays selected
  // and the function panel shows the link's settings at once (it used to select the copies too, so
  // the panel switched to the multi-selection view with the make buttons again).
  it('mirror from the selection bar: source stays selected, settings at once, film badges, canvas axis drag (one step), unlink', async () => {
    const { d } = await renderApp();
    await selectAll();
    const bar = await screen.findByRole('toolbar', { name: 'Selection actions' });
    fireEvent.click(within(bar).getByRole('button', { name: /Mirror/ }));
    await waitFor(() => expect(d().objects).toHaveLength(2));
    expect(d().links?.[0].kind).toMatchObject({ type: 'mirror', axis: 'horizontal', centre: { x: 0 } });
    const panel = await screen.findByRole('complementary', { name: 'Linked copies' });
    expect(within(panel).getByRole('radiogroup', { name: 'Mirror' })).toBeTruthy();
    expect(within(panel).getByRole('button', { name: /Mirror/ }).getAttribute('aria-pressed')).toBe('true');
    expect((screen.getByRole('textbox', { name: 'Name' }) as HTMLInputElement).value).toBe('Petal');
    // film badges
    const list = screen.getByRole('listbox', { name: 'Sewing order' });
    await waitFor(() => expect(within(list).getByRole('img', { name: /Source of 1 linked copy/ })).toBeTruthy());
    expect(within(list).getByRole('img', { name: 'Linked copy (Mirror)' })).toBeTruthy();
    expect(within(list).getAllByRole('option').map((o) => o.getAttribute('aria-selected'))).toEqual(['true', 'false']);
    // the source alone is selected: its handles are on the canvas at once
    const knob = await waitFor(() => {
      const k = document.querySelector('path.k-decor-knob');
      expect(k).not.toBeNull();
      return k!;
    });
    expect(document.querySelectorAll('.k-decor-axis')).toHaveLength(1);
    // grab the knob where it is drawn (screen px; jsdom puts the canvas at 0, 0)
    const [kx, ky] = /^M([-\d.]+) ([-\d.]+)/.exec(knob.getAttribute('d')!)!.slice(1).map(Number);
    drag(knob, { x: kx, y: ky + 7 }, { x: kx - 40, y: ky + 7 });
    await waitFor(() => {
      const k = d().links?.[0].kind;
      expect(k?.type === 'mirror' && k.centre.x).toBeLessThan(0);
    });
    await waitFor(() => expect(undoTitle()).toMatch(/Move mirror axis/));
    // the function panel: axis choice, unlink
    const sec = await screen.findByRole('complementary', { name: 'Linked copies' });
    fireEvent.click(within(sec).getByRole('radio', { name: 'Both' }));
    await waitFor(() => expect(d().objects).toHaveLength(4));
    fireEvent.click(within(sec).getByRole('button', { name: 'Unlink' }));
    await waitFor(() => expect(d().links).toEqual([]));
    expect(d().objects).toHaveLength(4);
  });
});

describe('simulator: machine functions at the needle (SM-03, SM-04)', () => {
  it('trim here adds a pin; its marker can be chosen and deleted', async () => {
    const { d } = await renderApp([sq(10, -10, 30, 10, 'Petal'), sq(-30, -10, -10, 10, 'Leaf', defaultStitch('fill'), 1)]);
    fireEvent.keyDown(window, { key: 'r', ctrlKey: true, shiftKey: true });
    const panel = await screen.findByRole('region', { name: 'Sew-out simulator' });
    fireEvent.keyDown(window, { key: 'ArrowRight', shiftKey: true });
    fireEvent.keyDown(window, { key: 'ArrowRight', shiftKey: true });
    const group = await within(panel).findByRole('group', { name: 'At the needle' });
    await waitFor(() => expect((within(group).getByRole('button', { name: /Trim here/ }) as HTMLButtonElement).disabled).toBe(false));
    fireEvent.click(within(group).getByRole('button', { name: /Trim here/ }));
    await waitFor(() => expect(d().objects[0].pins?.[0].kind).toBe('trim'));
    expect(within(group).getByRole('button', { name: /Split object here/ })).toBeTruthy();
    fireEvent.keyDown(window, { key: 'Escape' });
    await waitFor(() => expect(screen.queryByRole('region', { name: 'Sew-out simulator' })).toBeNull());
    // the marker on the canvas: click chooses it, Delete removes the pin (not the object)
    const marker = await waitFor(() => {
      const m = document.querySelector('.k-decor-pin.trim');
      expect(m).not.toBeNull();
      return m!;
    });
    fireEvent.pointerDown(marker, { button: 0, clientX: 5, clientY: 5 });
    fireEvent.pointerUp(marker, { button: 0, clientX: 5, clientY: 5 });
    await waitFor(() => expect(document.querySelector('.k-decor-pin.trim.selected')).not.toBeNull());
    fireEvent.keyDown(window, { key: 'Delete' });
    await waitFor(() => expect(d().objects[0].pins).toBeUndefined());
    expect(d().objects).toHaveLength(2);
  });
});

describe('styles (CU-07)', () => {
  it('applies a starter style, saves one and lists it in the manager', async () => {
    // ui-fixes (owner report 2026-10-26): the Style dropdown of the panel header; the manager is in
    // the function panel (not a modal dialog)
    const { d } = await renderApp();
    await selectAll();
    const menu = () => fireEvent.keyDown(screen.getByRole('button', { name: 'Style: apply, save, manage' }), { key: 'Enter' });
    menu();
    fireEvent.click(await screen.findByRole('menuitem', { name: /Towel fill/ }));
    await waitFor(() => expect(d().objects[0].stitch).toMatchObject({ spacing: 0.36 }));
    expect(d().objects[0].underlay.mode).toBe('manual');
    menu();
    fireEvent.click(await screen.findByRole('menuitem', { name: /Save as style/ }));
    const dialog = await screen.findByRole('complementary', { name: 'Stitch styles' });
    expect(screen.queryByRole('dialog')).toBeNull();
    const name = within(dialog).getByRole('textbox', { name: 'Style name' });
    fireEvent.change(name, { target: { value: 'Thick towel' } });
    fireEvent.click(within(dialog).getByRole('button', { name: 'Save' }));
    await screen.findByText(/Style “Thick towel” saved/);
    expect(within(dialog).getByText('Thick towel')).toBeTruthy();
    fireEvent.click(within(dialog).getByRole('switch', { name: 'Share “Thick towel” with this design' }));
    await waitFor(() => expect(d().styles?.[0].name).toBe('Thick towel'));
  });
});

describe('lace mode and reports (SP-02, D-58)', () => {
  it('lace switch in the Design panel; lace warnings with Why?', async () => {
    const { d } = await renderApp([sq(10, -10, 30, 10, 'Petal'), sq(60, 30, 70, 40, 'Dot')]);
    fireEvent.click(screen.getByRole('button', { name: 'Decorative' })); // ui-fixes (owner report 2026-10-26): a fold-away group
    fireEvent.click(await screen.findByRole('switch', { name: 'Free-standing lace' }));
    await waitFor(() => expect(d().settings.lace).toBe(true));
    await screen.findByText(/New fills are now a lace lattice/);
    fireEvent.click(await screen.findByRole('button', { name: /warning/i }));
    const why = await screen.findAllByRole('button', { name: /^Why: Free-standing lace/ });
    fireEvent.click(why[0]);
    expect((await screen.findAllByText(/stabiliser is washed away|slide apart/)).length).toBeGreaterThan(0);
  });

  it('Print / PDF offers the hooping order sheet and the name list', async () => {
    const hoopings = [{ id: 'h1', name: '', hoop: { id: '100x100', name: '100 × 100 mm', width: 100, height: 100 }, center: { x: 0, y: 0 }, rotation_deg: 0 }];
    const { engine } = await renderApp(undefined, {}, { hoopings, roster: { columns: ['name'], rows: [['Ali'], ['Ece']] } });
    fireEvent.keyDown(window, { key: 'p', ctrlKey: true });
    const dialog = await screen.findByRole('dialog', { name: 'Print / PDF' });
    expect(within(dialog).getByRole('checkbox', { name: 'Name list' })).toBeTruthy();
    fireEvent.click(within(dialog).getByRole('radio', { name: /Hooping order sheet/ }));
    expect(within(dialog).getByText(/hoop each part in this order/)).toBeTruthy();
    fireEvent.click(within(dialog).getByRole('button', { name: /Save PDF/ }));
    await waitFor(() => expect(engine.mock.reports.at(-1)).toMatchObject({ kind: 'hoopings', sections: { picture: true, hoop: true } }));
  });
});

describe('Turkish', () => {
  it('shows the decorative sections in Turkish', async () => {
    await renderApp(undefined, { settings: { [SETTINGS.firstRun]: true, [SETTINGS.language]: 'tr' } });
    await act(async () => {
      fireEvent.keyDown(window, { key: 'a', ctrlKey: true });
    });
    // ui-fixes (owner report 2026-10-26): linked copies start from the selection bar, styles from
    // the panel header's Style dropdown
    const bar = await screen.findByRole('toolbar', { name: 'Seçim işlemleri' });
    expect(within(bar).getByRole('group', { name: 'Kopya türü' })).toBeTruthy();
    expect(within(bar).getByRole('button', { name: /Çelenk/ })).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Desenler ve yön' })).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Stil: uygula, kaydet, yönet' })).toBeTruthy();
    expect(screen.getByRole('button', { name: 'İplik ve dikiş' }).getAttribute('aria-expanded')).toBe('true');
  });
});

describe('lace warnings in the warnings panel (SP-02, HL-02)', () => {
  const laceDesign = () => ({ settings: { ...createMockEngine().mock.getDesign().settings, lace: true } });
  const objs = () => [sq(10, -10, 30, 10, 'Petal'), sq(60, 30, 70, 40, 'Dot')];

  it('Turkish: own summaries and own Why? texts (not the engine’s English, not the generic text)', async () => {
    await renderApp(objs(), { settings: { [SETTINGS.firstRun]: true, [SETTINGS.language]: 'tr' } }, laceDesign());
    fireEvent.click(await screen.findByRole('button', { name: /uyarı, listeyi göster/ }));
    expect(await screen.findAllByText('Bağımsız dantel: bir parça geri kalana bağlı değil ve düşecek.')).not.toHaveLength(0);
    expect(screen.getAllByText('Bağımsız dantel: burada dikişler tek yönde; çapraz bir katman ekleyin.')).not.toHaveLength(0);
    expect(screen.queryByText(/Free-standing lace/)).toBeNull();
    fireEvent.click(screen.getAllByRole('button', { name: 'Neden: Bağımsız dantel: bir parça geri kalana bağlı değil ve düşecek.' })[0]);
    expect(await screen.findByText(/Bağımsız dantelde tela suyla çözülür/)).toBeTruthy();
    expect(screen.queryByText(/kötü dikilebilecek veya planlandığı gibi/)).toBeNull();
    fireEvent.keyDown(document.activeElement ?? document.body, { key: 'Escape' });
    fireEvent.click(screen.getAllByRole('button', { name: 'Neden: Bağımsız dantel: burada dikişler tek yönde; çapraz bir katman ekleyin.' })[0]);
    expect(await screen.findByText(/tela olmadan kayarlar/)).toBeTruthy();
    // the fixes of the lace check
    expect(screen.getAllByRole('button', { name: 'Çapraz alt dikiş ekle' }).length).toBeGreaterThan(0);
  });

  it('English: the engine’s message and the lace Why? text', async () => {
    await renderApp(objs(), {}, laceDesign());
    fireEvent.click(await screen.findByRole('button', { name: /warnings?, show list/ }));
    const why = await screen.findAllByRole('button', { name: /^Why: Free-standing lace: stitching of|^Why: Free-standing lace: stitching is not connected/ });
    fireEvent.click(why[0]);
    expect(await screen.findByText(/a part that no stitching joins to the rest falls out/)).toBeTruthy();
    expect(screen.queryByText('Kasnak found something that may sew badly or not as planned.')).toBeNull();
  });
});

describe('File ▸ Personalise names… (LT-23)', () => {
  it('only with the host call; hands the .kas bytes and the name to the host; found as "team" in the palette', async () => {
    const calls: { kas: Uint8Array; name: string }[] = [];
    const engine = createMockEngine({ settings: { [SETTINGS.firstRun]: true, [SETTINGS.uiStyle]: 'studio' }, design: designWith([sq(10, -10, 30, 10, 'Name')], { meta: { name: 'Team shirts', author: '', notes: '', created: null, modified: null } }) });
    engine.host.openPersonalise = async (kas: Uint8Array, name: string) => {
      calls.push({ kas, name });
    };
    render(<KasnakApp engine={engine} />);
    await waitFor(() => expect(document.querySelector('.k-properties .k-panel-scroll')).not.toBeNull());
    await waitFor(() => expect(engine.mock.calls.filter((x) => x === 'objectBounds').length).toBeGreaterThan(0));
    // File menu
    fireEvent.keyDown(screen.getByRole('button', { name: 'File' }), { key: 'Enter' });
    fireEvent.click(await screen.findByRole('menuitem', { name: /Personalise names…/ }));
    await waitFor(() => expect(calls).toHaveLength(1));
    expect(calls[0].name).toBe('Team shirts');
    expect(JSON.parse(new TextDecoder().decode(calls[0].kas)).objects[0].name).toBe('Name');
    expect(engine.mock.calls).toContain('saveKas');
    // the palette finds it by "team"
    fireEvent.keyDown(window, { key: 'k', ctrlKey: true });
    fireEvent.change(await screen.findByLabelText('Type a command…'), { target: { value: 'team' } });
    fireEvent.click(await screen.findByText('Personalise names…'));
    await waitFor(() => expect(calls).toHaveLength(2));
  });

  it('is not offered without the host call (desktop)', async () => {
    await renderApp();
    fireEvent.keyDown(screen.getByRole('button', { name: 'File' }), { key: 'Enter' });
    await screen.findByRole('menuitem', { name: /Print \/ PDF/ });
    expect(screen.queryByRole('menuitem', { name: /Personalise names/ })).toBeNull();
  });
});
