// ui-panels (K1/K2): properties and design panel controls against the mock engine.

import { afterEach, describe, expect, it } from 'vitest';
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { I18nextProvider } from 'react-i18next';
import * as Tooltip from '@radix-ui/react-tooltip';
import { DEFAULTS_VERSION, defaultStitch, type Design, type KObject, type Path, type StitchKind } from '@kasnak/engine-api';
import { AppContext } from '../../app/context';
import { createI18n } from '../../i18n';
import { createMockEngine, type MockEngineOptions } from '../../testing/mockEngine';
import { Controller, SETTINGS } from '../../store/controller';
import { createAppStore, currentFabric, currentHoop, currentMachine } from '../../store/store';
import { makePathObject } from '../../lib/objects';
import { rectanglePath } from '../../lib/shapes';
import { finishPointPick } from '../../lib/pointPick';
import { serializeKasfabric } from '../../lib/userFabrics';
import { NumberInput } from '../common/NumberInput';
import { PropertiesPanel } from './PropertiesPanel';
import { createPanelActions } from './actions';
import { serializeKasmachine } from '../../lib/userMachines';
import { BACKUP_ASSETS } from '../../library/backup';

afterEach(cleanup);

const rect = (name: string, stitch?: StitchKind, x = 0): KObject => makePathObject(rectanglePath({ x, y: 0 }, { x: x + 20, y: 20 }), 0, name, stitch);
const line = (name: string, stitch: StitchKind): KObject => {
  const path: Path = { subpaths: [{ closed: false, nodes: [{ p: { x: -20, y: 0 }, kind: 'corner' }, { p: { x: 20, y: 0 }, kind: 'corner' }] }] };
  return makePathObject(path, 0, name, stitch);
};
/** A satin as saved before wave K2 (no K2 fields). */
const legacySatin = (): StitchKind => ({ type: 'satin', spacing: 0.4, pull_comp: 0.2, pull_comp_percent: 0, short_stitches: true, split_width: 7, width: 3, centre_line: false, angle_deg: null });

async function setup(objects: KObject[], opts: MockEngineOptions = {}) {
  const base = createMockEngine().mock.getDesign();
  const design: Design = { ...base, objects };
  const engine = createMockEngine({ ...opts, design, settings: { [SETTINGS.firstRun]: true, ...(opts.settings ?? {}) } });
  const store = createAppStore();
  const i18n = createI18n('en');
  const c = new Controller(engine, store, i18n);
  await c.init();
  await c.settled();
  render(
    <I18nextProvider i18n={i18n}>
      <AppContext.Provider value={{ controller: c, store, engine }}>
        <Tooltip.Provider>
          <PropertiesPanel />
        </Tooltip.Provider>
      </AppContext.Provider>
    </I18nextProvider>,
  );
  const select = async (...ids: string[]) => {
    await act(async () => {
      c.select(ids);
      await c.settled();
    });
  };
  const obj = (i = 0) => engine.mock.getDesign().objects[i];
  return { engine, store, c, select, obj };
}

function type(field: HTMLElement, text: string) {
  fireEvent.focus(field);
  fireEvent.change(field, { target: { value: text } });
  fireEvent.keyDown(field, { key: 'Enter' });
  fireEvent.blur(field);
}

const open = (name: string | RegExp) => fireEvent.click(screen.getAllByRole('button', { name })[0]);

describe('NumberInput units (CV-07)', () => {
  it('stays in millimetres outside the app and accepts typed units', () => {
    const seen: number[] = [];
    render(
      <I18nextProvider i18n={createI18n('en')}>
        <NumberInput value={3} unit="mm" decimals={1} ariaLabel="L" onCommit={(v) => seen.push(v)} />
      </I18nextProvider>,
    );
    const f = screen.getByRole('spinbutton', { name: 'L' }) as HTMLInputElement;
    expect(f.value).toBe('3');
    type(f, '1/2 in');
    expect(seen[0]).toBeCloseTo(12.7, 1);
  });

  it('shows inch fractions, parses fractions and steps on the 1/64 grid', async () => {
    const { obj, select } = await setup([line('Line', { ...defaultStitch('satin'), width: 3 } as StitchKind)], { settings: { 'ui.units': 'in-frac' } });
    await select(obj().id);
    const width = (await screen.findByRole('spinbutton', { name: 'Width' })) as HTMLInputElement;
    await waitFor(() => expect(width.value).toBe('0.118'));
    expect(width.parentElement?.textContent).toContain('in');
    type(width, '1/4');
    await waitFor(() => expect(obj().stitch).toMatchObject({ type: 'satin', width: 6.35 }));
    await waitFor(() => expect(width.value).toBe('1/4'));
    // arrow up: +1/64 in on the grid
    fireEvent.focus(width);
    fireEvent.keyDown(width, { key: 'ArrowUp' });
    expect(width.value).toBe('17/64');
  });
});

describe('satin (EF-07, EF-08, EF-09, EF-13, EF-14, OS-10, OS-12)', () => {
  it('old designs show legacy values and edits never add untouched fields (D-45)', async () => {
    const { obj, select } = await setup([rect('Old satin', legacySatin())]);
    await select(obj().id);
    const auto = await screen.findByRole('switch', { name: 'Automatic density' });
    expect(auto.getAttribute('aria-checked')).toBe('false');
    // ui-fixes (owner report 2026-10-26): the Advanced disclosure is the "Pull & push" group
    open('Pull & push');
    const push = screen.getByRole('radiogroup', { name: 'Push compensation' });
    expect(within(push).getByRole('radio', { name: 'Set' }).getAttribute('aria-checked')).toBe('true');
    expect(screen.getByText(/made before push compensation/)).toBeTruthy();
    type(screen.getByRole('spinbutton', { name: 'Density (stitch spacing)' }), '0.5');
    await waitFor(() => expect(obj().stitch).toMatchObject({ spacing: 0.5 }));
    for (const k of ['auto_spacing', 'push_comp', 'corner', 'layers', 'along', 'keep_long', 'rough_edge', 'density_profile', 'pull_comp_sides']) {
      expect(k in obj().stitch, k).toBe(false);
    }
  });

  it('pull compensation per side, push compensation, corners, layers and along', async () => {
    const { obj, select } = await setup([line('Satin line', { ...defaultStitch('satin'), width: 4 } as StitchKind)]);
    await select(obj().id);
    // ui-fixes (owner report 2026-10-26): the Advanced disclosure is the "Pull & push" group
    open('Pull & push');
    fireEvent.click(screen.getByRole('button', { name: /Per side/ }));
    await waitFor(() => expect(obj().stitch).toMatchObject({ pull_comp_sides: [0.2, 0.2] }));
    type(await screen.findByRole('spinbutton', { name: 'Side A' }), '0.4');
    await waitFor(() => expect(obj().stitch).toMatchObject({ pull_comp_sides: [0.4, 0.2] }));
    // link again: one value (the average)
    fireEvent.click(screen.getByRole('button', { name: /Per side/ }));
    await waitFor(() => expect(obj().stitch).toMatchObject({ pull_comp_sides: null, pull_comp: 0.3 }));
    // push compensation: new satins are automatic
    const push = screen.getByRole('radiogroup', { name: 'Push compensation' });
    expect(within(push).getByRole('radio', { name: 'Automatic' }).getAttribute('aria-checked')).toBe('true');
    fireEvent.click(within(push).getByRole('radio', { name: 'Set' }));
    await waitFor(() => expect(obj().stitch).toMatchObject({ push_comp: 0.2 }));
    // corners (centre lines only)
    fireEvent.click(within(screen.getByRole('radiogroup', { name: 'Corners' })).getByRole('radio', { name: 'Mitre' }));
    await waitFor(() => expect(obj().stitch).toMatchObject({ corner: 'mitre' }));
    fireEvent.click(screen.getByRole('switch', { name: 'Let the machine split long stitches' }));
    await waitFor(() => expect(obj().stitch).toMatchObject({ keep_long: true }));
    open('Effects');
    type(screen.getByRole('spinbutton', { name: 'Raised layers' }), '3');
    await waitFor(() => expect(obj().stitch).toMatchObject({ layers: 3 }));
    fireEvent.click(screen.getByRole('switch', { name: 'Rows along the column' }));
    await waitFor(() => expect(obj().stitch).toMatchObject({ along: true }));
  });
});

describe('run styles and passes (OS-04…08, IN-11, DE-02)', () => {
  it('picks a style with its parameters; repeats only for plain lines', async () => {
    const { obj, select } = await setup([line('Run', defaultStitch('run'))]);
    await select(obj().id);
    const styles = await screen.findByRole('radiogroup', { name: 'Line look' });
    expect(within(styles).getAllByRole('radio').map((r) => r.textContent)).toEqual(['Plain', 'Back', 'Stem', 'Blanket', 'Alternating', 'Hand-made']);
    expect(screen.getByRole('combobox', { name: 'Line style' })).toBeTruthy();
    fireEvent.click(within(styles).getByRole('radio', { name: 'Stem' }));
    await waitFor(() => expect(obj().stitch).toMatchObject({ style: { type: 'stem', width: 1.2 } }));
    expect(screen.queryByRole('combobox', { name: 'Line style' })).toBeNull();
    type(screen.getByRole('spinbutton', { name: 'Band width' }), '2');
    await waitFor(() => expect(obj().stitch).toMatchObject({ style: { type: 'stem', width: 2 } }));
    fireEvent.click(within(styles).getByRole('radio', { name: 'Blanket' }));
    await waitFor(() => expect(obj().stitch).toMatchObject({ style: { type: 'blanket', tooth_length: 2.5, spacing: 2.5, flip: false } }));
    fireEvent.click(screen.getByRole('switch', { name: 'Teeth on the other side' }));
    await waitFor(() => expect(obj().stitch).toMatchObject({ style: { type: 'blanket', flip: true } }));
    type(screen.getByRole('spinbutton', { name: 'Passes' }), '2');
    await waitFor(() => expect(obj().stitch).toMatchObject({ passes: 2 }));
    // keyboard: arrows move through the tiles
    const blanket = within(styles).getByRole('radio', { name: 'Blanket' });
    fireEvent.keyDown(blanket, { key: 'ArrowRight' });
    await waitFor(() => expect(obj().stitch).toMatchObject({ style: { type: 'alternating', every: 2 } }));
  });
});

describe('fill effects (FS-02, DE-01, FS-17)', () => {
  it('random offset, rough edge and gradient density with live editing', async () => {
    const { obj, select, store } = await setup([rect('Fill', defaultStitch('fill'))]);
    await select(obj().id);
    // ui-fixes (owner report 2026-10-26): the Advanced disclosure is the "Pull & push" group
    open('Pull & push');
    type(await screen.findByRole('spinbutton', { name: 'Random needle points' }), '30');
    await waitFor(() => expect(obj().stitch).toMatchObject({ random_offset: 0.3 }));
    open('Effects');
    fireEvent.click(screen.getByRole('switch', { name: 'Rough edge' }));
    await waitFor(() => expect(obj().stitch).toMatchObject({ rough_edge: { amount: 1.5, randomness: 0.7, sides: 'both' } }));
    fireEvent.click(within(await screen.findByRole('radiogroup', { name: 'Edges' })).getByRole('radio', { name: 'Row ends' }));
    await waitFor(() => expect(obj().stitch).toMatchObject({ rough_edge: { sides: 'b' } }));
    fireEvent.click(screen.getByRole('switch', { name: 'Gradient density' }));
    await waitFor(() => expect(obj().stitch).toMatchObject({ density_profile: { stops: [{ at: 0, factor: 1 }, { at: 1, factor: 3 }] } }));
    fireEvent.click(await screen.findByRole('button', { name: /Add point/ }));
    await waitFor(() => expect((obj().stitch as { density_profile: { stops: unknown[] } }).density_profile.stops).toHaveLength(3));
    fireEvent.click(screen.getByRole('button', { name: 'Light middle' }));
    await waitFor(() => expect(obj().stitch).toMatchObject({ density_profile: { stops: [{ at: 0, factor: 1 }, { at: 0.5, factor: 2.5 }, { at: 1, factor: 1 }] } }));
    // keyboard on a stop: live preview at once, one commit after a short rest
    const stop = screen.getByRole('slider', { name: 'Point 2' });
    fireEvent.keyDown(stop, { key: 'ArrowDown' });
    await waitFor(() => expect(store.getState().previewPattern).not.toBeNull());
    await waitFor(() => expect(obj().stitch).toMatchObject({ density_profile: { stops: [{}, { at: 0.5, factor: 2.6 }, {}] } }), { timeout: 2000 });
    fireEvent.click(screen.getByRole('switch', { name: 'Gradient density' }));
    await waitFor(() => expect(obj().stitch).toMatchObject({ density_profile: null }));
  });
});

describe('appliqué and new kinds (AP-03, AP-04, FS-12…14)', () => {
  it('appliqué cover and cutting line', async () => {
    const { obj, select } = await setup([rect('Patch', defaultStitch('applique'))]);
    await select(obj().id);
    const cover = await screen.findByRole('radiogroup', { name: 'Cover stitch' });
    fireEvent.click(within(cover).getByRole('radio', { name: 'Blanket' }));
    await waitFor(() => expect(obj().stitch).toMatchObject({ cover: 'blanket' }));
    fireEvent.click(within(cover).getByRole('radio', { name: 'Raw edge' }));
    await waitFor(() => expect(obj().stitch).toMatchObject({ cover: 'none' }));
    expect(screen.queryByRole('spinbutton', { name: 'Cover satin width' })).toBeNull();
    fireEvent.click(screen.getByRole('switch', { name: 'Cutting line first' }));
    await waitFor(() => expect(obj().stitch).toMatchObject({ cut_line: true }));
  });

  it('stipple, cross-stitch and open fill in the stitch type tiles, with a pattern chooser', async () => {
    const { obj, select } = await setup([rect('Shape', defaultStitch('fill'))]);
    await select(obj().id);
    const kinds = await screen.findByRole('radiogroup', { name: 'Stitch type' });
    expect(within(kinds).getByRole('radio', { name: 'Stipple' })).toBeTruthy();
    fireEvent.click(within(kinds).getByRole('radio', { name: 'Cross-stitch' }));
    await waitFor(() => expect(obj().stitch).toMatchObject({ type: 'cross', cell: 2.5 }));
    type(await screen.findByRole('spinbutton', { name: 'Cross size' }), '3');
    await waitFor(() => expect(obj().stitch).toMatchObject({ cell: 3 }));
    fireEvent.click(within(screen.getByRole('radiogroup', { name: 'Stitch type' })).getByRole('radio', { name: 'Open fill' }));
    await waitFor(() => expect(obj().stitch).toMatchObject({ type: 'open_fill', pattern: 'zigzag' }));
    const patterns = await screen.findByRole('radiogroup', { name: 'Pattern' });
    expect(within(patterns).getAllByRole('radio')).toHaveLength(7);
    fireEvent.click(within(patterns).getByRole('radio', { name: 'Grid' }));
    await waitFor(() => expect(obj().stitch).toMatchObject({ pattern: 'grid' }));
    fireEvent.click(screen.getByRole('button', { name: '90°' }));
    await waitFor(() => expect(obj().stitch).toMatchObject({ angle_deg: 90 }));
    fireEvent.click(within(screen.getByRole('radiogroup', { name: 'Stitch type' })).getByRole('radio', { name: 'Stipple' }));
    await waitFor(() => expect(obj().stitch).toMatchObject({ type: 'stipple', spacing: 2.5 }));
    expect(screen.getByRole('spinbutton', { name: 'Line spacing' })).toBeTruthy();
  });
});

describe('object sewing options (SQ-06, EF-20, IN-09)', () => {
  it('after-this-object chip, remove hidden stitching, angle lines', async () => {
    const withLines: KObject = { ...rect('Fill', defaultStitch('fill')), angle_lines: [[{ x: 0, y: 0 }, { x: 20, y: 20 }], [{ x: 0, y: 20 }, { x: 20, y: 0 }]] };
    const { obj, select } = await setup([withLines]);
    await select(obj().id);
    expect(await screen.findByText('2 lines')).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: /Clear angle lines/ }));
    await waitFor(() => expect('angle_lines' in obj()).toBe(false));
    // ui-fixes (owner report 2026-10-26): "After this object" moved to the sewing-order strip (functions/Layout.test.tsx)
    expect(screen.queryByRole('radiogroup', { name: 'After this object' })).toBeNull();
    // D-81: on by default in a new design (defaults v6), so the first click switches them off
    fireEvent.click(screen.getByRole('switch', { name: 'Remove hidden stitching' }));
    await waitFor(() => expect(obj().remove_overlaps).toBe(false));
    fireEvent.click(screen.getByRole('switch', { name: 'Skip hidden edge runs' }));
    await waitFor(() => expect(obj().skip_hidden_edge_run).toBe(false));
  });

  it('remove hidden stitching: a missing value follows the design (on from defaults v6, off for shading and before v6)', async () => {
    const plain = rect('Plain', defaultStitch('fill'));
    const shading = rect('Shading', { ...defaultStitch('fill'), density_profile: { stops: [{ at: 0, factor: 1 }, { at: 1, factor: 3 }] } } as StitchKind, 30);
    const { c, obj, select } = await setup([plain, shading]);
    const sw = () => screen.getByRole('switch', { name: 'Remove hidden stitching' });
    await select(plain.id);
    expect((await screen.findByRole('switch', { name: 'Remove hidden stitching' })).getAttribute('aria-checked')).toBe('true');
    fireEvent.click(sw());
    await waitFor(() => expect(obj(0).remove_overlaps).toBe(false));
    await select(shading.id);
    await waitFor(() => expect(sw().getAttribute('aria-checked')).toBe('false'));
    fireEvent.click(sw());
    await waitFor(() => expect(obj(1).remove_overlaps).toBe(true));
    // an older design keeps its old meaning: missing = off
    await act(async () => {
      await c.undo();
      await c.undo();
      await c.setSettings({ defaults_version: 5 });
      await c.settled();
    });
    expect('remove_overlaps' in obj(0)).toBe(false);
    await select(plain.id);
    await waitFor(() => expect(sw().getAttribute('aria-checked')).toBe('false'));
  });

  it('skip hidden edge runs: fills only, Mixed on a mixed selection, all set at once', async () => {
    const a = { ...rect('A', defaultStitch('fill')), skip_hidden_edge_run: false };
    const b = { ...rect('B', defaultStitch('fill'), 30), skip_hidden_edge_run: true };
    const { engine, select } = await setup([a, b]);
    await select(a.id, b.id);
    const sw = await screen.findByRole('switch', { name: 'Skip hidden edge runs' });
    expect(sw.parentElement?.textContent).toContain('Mixed');
    fireEvent.click(sw);
    await waitFor(() => expect(engine.mock.getDesign().objects.map((o) => o.skip_hidden_edge_run)).toEqual([true, true]));
  });
});

describe('multi-selection (SE-14)', () => {
  it('shows Mixed for different values and sets all objects in one undo step', async () => {
    const a = { ...rect('A', defaultStitch('fill')), remove_overlaps: false };
    const b = { ...rect('B', { ...defaultStitch('fill'), spacing: 0.6 } as StitchKind, 30), remove_overlaps: true };
    const { engine, c, select } = await setup([a, b]);
    await select(a.id, b.id);
    const density = (await screen.findByRole('spinbutton', { name: 'Density (row spacing)' })) as HTMLInputElement;
    expect(density.value).toBe('');
    expect(density.placeholder).toBe('Mixed');
    const overlap = screen.getByRole('switch', { name: 'Remove hidden stitching' });
    expect(overlap.parentElement?.textContent).toContain('Mixed');
    const rev = engine.mock.getDesign().objects.length;
    expect(rev).toBe(2);
    type(density, '0.5');
    await waitFor(() => expect(engine.mock.getDesign().objects.map((o) => (o.stitch as { spacing: number }).spacing)).toEqual([0.5, 0.5]));
    await act(async () => {
      await c.undo();
      await c.settled();
    });
    expect(engine.mock.getDesign().objects.map((o) => (o.stitch as { spacing: number }).spacing)).toEqual([0.4, 0.6]);
    // common lock and underlay settings are editable too
    // ui-fixes (owner report 2026-10-26): in the "Tie-in & tie-off" group
    open('Tie-in & tie-off');
    fireEvent.click(screen.getByRole('switch', { name: 'Tie-in at the start' }));
    await waitFor(() => expect(engine.mock.getDesign().objects.every((o) => !o.locks.tie_in)).toBe(true));
  });
});

describe('design panel (SQ-07, SQ-11, LB-10, CV-07)', () => {
  it('info, start / end point, travel length and units', async () => {
    const { engine, store, c } = await setup([rect('Fill', defaultStitch('fill'))]);
    const d = () => engine.mock.getDesign();
    open('Info and notes');
    const author = screen.getByRole('textbox', { name: 'Author' });
    fireEvent.change(author, { target: { value: 'Ada' } });
    fireEvent.blur(author);
    await waitFor(() => expect(d().meta.author).toBe('Ada'));
    const notes = screen.getByRole('textbox', { name: 'Notes' });
    fireEvent.change(notes, { target: { value: 'Order 42' } });
    fireEvent.blur(notes);
    await waitFor(() => expect(d().meta.notes).toBe('Order 42'));

    // ui-fixes (owner report 2026-10-26): the Design panel's sections are fold-away groups
    open('Fabric');
    open('Start and end point');
    fireEvent.click(within(screen.getByRole('radiogroup', { name: 'Start' })).getByRole('radio', { name: 'Hoop centre' }));
    await waitFor(() => expect(d().settings.start).toEqual({ type: 'centre' }));
    // Point: one click starts the canvas pick, the canvas click sets it (one undo step)
    fireEvent.click(within(screen.getByRole('radiogroup', { name: 'End' })).getByRole('radio', { name: 'Point' }));
    expect(store.getState().pointPick).toMatchObject({ target: 'end' });
    expect(screen.getByRole('status').textContent).toMatch(/where the design should end/);
    await act(async () => {
      await finishPointPick(c, { x: 10.123, y: -5 });
      await c.settled();
    });
    expect(d().settings.end).toEqual({ type: 'point', at: { x: 10.12, y: -5 } });
    expect(store.getState().pointPick).toBeNull();
    type(screen.getByRole('spinbutton', { name: 'End X' }), '12');
    await waitFor(() => expect(d().settings.end).toEqual({ type: 'point', at: { x: 12, y: -5 } }));
    // typing instead of picking
    fireEvent.click(within(screen.getByRole('radiogroup', { name: 'Start' })).getByRole('radio', { name: 'Point' }));
    fireEvent.click(screen.getByRole('button', { name: 'Type X / Y' }));
    await waitFor(() => expect(d().settings.start).toEqual({ type: 'point', at: { x: 0, y: 0 } }));

    open('Jumps and trims');
    const advanced = screen.getAllByRole('button', { name: 'Advanced' });
    fireEvent.click(advanced[advanced.length - 1]);
    const travel = screen.getByRole('spinbutton', { name: 'Travel stitch length' }) as HTMLInputElement;
    expect(travel.value).toBe('2.5');
    type(travel, '2');
    await waitFor(() => expect(d().settings.travel_length).toBe(2));

    open('Units');
    fireEvent.click(within(screen.getByRole('radiogroup', { name: 'Lengths in' })).getByRole('radio', { name: 'inch' }));
    expect(store.getState().lengthUnit).toBe('in');
    await waitFor(() => expect(engine.mock.settings.get('ui.units')).toBe('in'));
    expect((screen.getByRole('spinbutton', { name: 'Travel stitch length' }) as HTMLInputElement).value).toBe('0.079');
  });
});

describe('hoops and fabrics (HO-03, EF-18, EF-19)', () => {
  it('adds a custom oval hoop, uses it, favourites it', async () => {
    const { engine, store } = await setup([]);
    fireEvent.click(screen.getByRole('button', { name: /Add hoop/ }));
    const form = screen.getByRole('form', { name: 'Add hoop' });
    fireEvent.click(within(form).getByRole('button', { name: 'Add and use' }));
    expect(within(form).getByRole('alert').textContent).toMatch(/name/);
    fireEvent.change(within(form).getByRole('textbox', { name: 'Hoop name' }), { target: { value: 'Magnetic' } });
    type(within(form).getByRole('spinbutton', { name: 'Sewing width' }), '130');
    type(within(form).getByRole('spinbutton', { name: 'Sewing height' }), '180');
    fireEvent.click(within(form).getByRole('radio', { name: 'Oval' }));
    fireEvent.click(within(form).getByRole('button', { name: 'Add and use' }));
    await waitFor(() => expect(engine.mock.getDesign().settings.custom_hoop).toMatchObject({ name: 'Magnetic', width: 130, height: 180, shape: 'oval' }));
    const s = engine.mock.getDesign().settings;
    expect(s.hoop).toBe(s.custom_hoop?.id);
    expect(currentHoop(store.getState())).toMatchObject({ name: 'Magnetic' });
    expect((engine.mock.settings.get('ui.hoops') as { mine: unknown[] }).mine).toHaveLength(1);
    fireEvent.click(screen.getByRole('button', { name: 'Add to favourite hoops' }));
    expect(store.getState().hoopPrefs.favourites).toEqual([s.hoop]);
    fireEvent.click(screen.getByRole('switch', { name: 'Show favourite hoops only' }));
    const hoopSelect = screen.getByRole('combobox', { name: 'Hoop' }) as HTMLSelectElement;
    expect([...hoopSelect.options].map((o) => o.text)).toEqual(['Magnetic (130 × 180 mm · Oval) ★', 'Custom hoop…']); // MA-01: + "Custom hoop…"
  });

  it('shows the stabiliser, saves my fabric, exports and imports .kasfabric', async () => {
    const { engine, store } = await setup([]);
    open('Fabric'); // ui-fixes (owner report 2026-10-26): a fold-away group
    fireEvent.change(screen.getByRole('combobox', { name: 'Fabric' }), { target: { value: 'towel' } });
    await waitFor(() => expect(engine.mock.getDesign().settings.fabric).toBe('towel'));
    const note = await screen.findByRole('note', { name: 'Recommended stabiliser' });
    expect(note.textContent).toMatch(/water-soluble film/);
    fireEvent.click(screen.getByRole('button', { name: /Save as my fabric/ }));
    const form = screen.getByRole('form', { name: 'Save as my fabric' });
    expect((within(form).getByRole('textbox', { name: 'Fabric name' }) as HTMLInputElement).value).toBe('Towel / terry (mine)');
    type(within(form).getByRole('spinbutton', { name: 'Density factor' }), '1.2');
    fireEvent.click(within(form).getByRole('radio', { name: 'Light' }));
    fireEvent.click(within(form).getByRole('button', { name: 'Save and use' }));
    await waitFor(() => expect(engine.mock.getDesign().settings.custom_fabric).toMatchObject({ name: 'Towel / terry (mine)', spacing_factor: 1.2, underlay: 'light' }));
    const st = engine.mock.getDesign().settings;
    expect(st.fabric).toBe(st.custom_fabric?.id);
    expect(currentFabric(store.getState())?.id).toBe(st.fabric);
    // still the towel advice (made from the towel profile)
    expect(screen.getByRole('note', { name: 'Recommended stabiliser' }).textContent).toMatch(/water-soluble film/);
    open(/My fabrics \(1\)/);
    fireEvent.click(screen.getByRole('button', { name: /Export Towel \/ terry \(mine\)/ }));
    await waitFor(() => expect(engine.mock.saved.at(-1)?.name).toBe('Towel  terry (mine).kasfabric'));
    engine.mock.nextOpenFile = {
      name: 'felt.kasfabric',
      bytes: serializeKasfabric({ id: 'user-felt', name: 'Shop felt', spacing_factor: 1, pull_comp_add: 0, underlay: 'light', notes: '' }),
    };
    fireEvent.click(screen.getByRole('button', { name: /Import fabric/ }));
    await waitFor(() => expect(store.getState().userFabrics.map((f) => f.name)).toEqual(['Towel / terry (mine)', 'Shop felt']));
    expect(engine.mock.settings.get('ui.fabrics')).toHaveLength(2);
  });
});

describe('live preview latency (D-47)', () => {
  it('a slider / typed value reaches the preview pattern quickly (mock engine)', async () => {
    const { obj, select, store } = await setup([rect('Fill', defaultStitch('fill'))]);
    await select(obj().id);
    const field = await screen.findByRole('spinbutton', { name: 'Density (row spacing)' });
    const times: number[] = [];
    for (let i = 0; i < 5; i++) {
      store.setState({ previewPattern: null });
      const t0 = performance.now();
      fireEvent.focus(field);
      fireEvent.change(field, { target: { value: String(0.45 + i * 0.05) } });
      await waitFor(() => expect(store.getState().previewPattern).not.toBeNull(), { interval: 1 });
      times.push(performance.now() - t0);
      fireEvent.keyDown(field, { key: 'Escape' });
    }
    times.sort((x, y) => x - y);
    // UI side of the < 100 ms budget: field → controller → engine → store (median)
    expect(times[2]).toBeLessThan(100);
    console.info(`[ui-panels] preview latency (mock engine) median ${times[2].toFixed(1)} ms, max ${times[4].toFixed(1)} ms`);
  });
});

describe('palette actions (ui-panels)', () => {
  it('units, after-this-object, remove hidden stitching and clear angle lines', async () => {
    const withLines: KObject = { ...rect('Fill', defaultStitch('fill')), angle_lines: [[{ x: 0, y: 0 }, { x: 20, y: 20 }]] };
    const { c, store, select, obj } = await setup([withLines]);
    const actions = createPanelActions(c);
    const run = async (id: string) => {
      const a = actions.find((x) => x.id === id);
      expect(a, id).toBeTruthy();
      expect(a!.enabled?.(store.getState()) ?? true, id).toBe(true);
      await act(async () => {
        a!.run();
        await c.settled();
      });
    };
    await run('view.units.inFrac');
    expect(store.getState().lengthUnit).toBe('in-frac');
    await select(obj().id);
    await run('edit.connector.stop');
    await waitFor(() => expect(obj().connector).toBe('stop'));
    // D-81: on by default in a new design, so the toggles switch them off
    await run('edit.removeHiddenStitching');
    await waitFor(() => expect(obj().remove_overlaps).toBe(false));
    await run('edit.skipHiddenEdgeRun');
    await waitFor(() => expect(obj().skip_hidden_edge_run).toBe(false));
    await run('edit.clearAngleLines');
    await waitFor(() => expect('angle_lines' in obj()).toBe(false));
    expect(actions.find((a) => a.id === 'edit.clearAngleLines')!.enabled!(store.getState())).toBe(false);
  });
});

describe('lock stitches and defaults (D-48)', () => {
  it('run back style and a separate tie-off, writing only touched fields', async () => {
    const old = rect('Old', defaultStitch('fill'));
    old.locks = { tie_in: true, tie_off: true, style: 'back_and_forth', length: 0.7, count: 3 };
    const { obj, select } = await setup([old]);
    await select(obj().id);
    // ui-fixes (owner report 2026-10-26): the "Tie-in & tie-off" group
    open('Tie-in & tie-off');
    const locks = screen.getByRole('heading', { name: 'Tie-in & tie-off' }).closest('section') as HTMLElement;
    fireEvent.click(within(locks).getByRole('button', { name: 'Advanced' }));
    const style = within(locks).getByRole('combobox', { name: 'Style' }) as HTMLSelectElement;
    expect([...style.options].map((o) => o.value)).toContain('run_back');
    fireEvent.change(style, { target: { value: 'run_back' } });
    await waitFor(() => expect(obj().locks.style).toBe('run_back'));
    expect('tie_off_style' in obj().locks).toBe(false);
    fireEvent.click(within(locks).getByRole('button', { name: 'Tie-off differs' }));
    const own = within(locks).getByRole('switch', { name: 'Own tie-off settings' });
    expect(own.getAttribute('aria-checked')).toBe('false');
    fireEvent.click(own);
    await waitFor(() => expect(obj().locks).toMatchObject({ tie_off_style: 'back_and_forth', tie_off_length: 0.5, tie_off_count: 2 }));
    type(within(locks).getByRole('spinbutton', { name: 'Tie-off length' }), '0.6');
    await waitFor(() => expect(obj().locks.tie_off_length).toBe(0.6));
    expect(obj().locks.length).toBe(0.7);
    fireEvent.click(within(locks).getByRole('switch', { name: 'Own tie-off settings' }));
    await waitFor(() => expect('tie_off_length' in obj().locks).toBe(false));
    expect(obj().locks).toEqual({ tie_in: true, tie_off: true, style: 'run_back', length: 0.7, count: 3 });
  });

  it('designs made with older defaults offer an update (one undo step, also in the palette)', async () => {
    const { engine, c, store } = await setup([rect('Fill', defaultStitch('fill'))]);
    const d = () => engine.mock.getDesign();
    await act(async () => {
      await c.setSettings({ defaults_version: 1 });
      await c.settled();
    });
    const note = await screen.findByRole('note', { name: 'Made with older stitch defaults' });
    expect(createPanelActions(c).find((a) => a.id === 'edit.updateDefaults')!.enabled!(store.getState())).toBe(true);
    fireEvent.click(within(note).getByRole('button', { name: /Update/ }));
    await waitFor(() => expect(d().settings.defaults_version).toBe(DEFAULTS_VERSION));
    await waitFor(() => expect(screen.queryByRole('note', { name: 'Made with older stitch defaults' })).toBeNull());
    expect(createPanelActions(c).find((a) => a.id === 'edit.updateDefaults')!.enabled!(store.getState())).toBe(false);
    await act(async () => {
      await c.undo();
      await c.settled();
    });
    expect(d().settings.defaults_version).toBe(1);
  });
});

describe('my machines (OU-03)', () => {
  it('saves the current machine as my machine with an advanced editor, exports, imports and backs up', async () => {
    const { engine, store } = await setup([], { settings: { 'ui.units': 'in' } });
    const baseTrimmer = currentMachine(store.getState())!.trimmer;
    fireEvent.click(screen.getByRole('button', { name: /Save as my machine/ }));
    const form = screen.getByRole('form', { name: 'Save as my machine' });
    fireEvent.change(within(form).getByRole('textbox', { name: 'Brand' }), { target: { value: 'Shop' } });
    fireEvent.change(within(form).getByRole('textbox', { name: 'Model or name' }), { target: { value: 'Ten needle' } });
    const formats = within(form).getByRole('group', { name: 'File formats' });
    fireEvent.click(within(formats).getByRole('button', { name: 'DST' }));
    type(within(form).getByRole('spinbutton', { name: 'Needles' }), '10');
    fireEvent.click(within(form).getByRole('button', { name: 'Advanced' }));
    fireEvent.click(within(form).getByRole('switch', { name: 'Thread trimmer' }));
    fireEvent.click(within(within(form).getByRole('radiogroup', { name: 'Colour change' })).getByRole('radio', { name: 'Needle change' }));
    fireEvent.click(within(within(form).getByRole('radiogroup', { name: 'Trims are written as' })).getByRole('radio', { name: 'Jumps' }));
    type(within(form).getByRole('spinbutton', { name: 'Jumps per trim' }), '4');
    // lengths in the user's unit (inches here): 0.5 in = 12.7 mm
    const longest = within(form).getByRole('spinbutton', { name: 'Longest stitch' });
    expect(longest.parentElement?.textContent).toContain('in');
    type(longest, '0.5');
    fireEvent.click(within(form).getByRole('button', { name: 'Save and use' }));
    await waitFor(() => expect(engine.mock.getDesign().settings.custom_machine).toMatchObject({ brand: 'Shop', model: 'Ten needle', needles: 10, trimmer: !baseTrimmer, color_change: 'needle_change', trim_mode: { type: 'jumps', count: 4 } }));
    const s = engine.mock.getDesign().settings;
    expect(s.machine).toBe(s.custom_machine?.id);
    expect(s.custom_machine?.formats).toContain('dst');
    expect(s.custom_machine?.max_stitch).toBeCloseTo(12.7, 2);
    expect(currentMachine(store.getState())?.id).toBe(s.machine);
    expect(engine.mock.settings.get('ui.machines')).toHaveLength(1);
    expect(screen.getByRole('button', { name: /^Machine: / }).textContent).toBe('Shop Ten needle'); // MA-01: the picker button
    // export / import
    fireEvent.click(screen.getByRole('button', { name: /My machines \(1\)/ }));
    fireEvent.click(screen.getByRole('button', { name: 'Export Shop Ten needle as a .kasmachine file' }));
    await waitFor(() => expect(engine.mock.saved.at(-1)?.name).toBe('Shop Ten needle.kasmachine'));
    engine.mock.nextOpenFile = { name: 'b.kasmachine', bytes: serializeKasmachine({ ...s.custom_machine!, id: 'user-other', brand: 'Other', model: 'One' }) };
    fireEvent.click(screen.getByRole('button', { name: /Import machine/ }));
    await waitFor(() => expect(store.getState().userMachines.map((m) => m.brand)).toEqual(['Shop', 'Other']));
    // the library backup carries ui.machines
    const asset = BACKUP_ASSETS.find((a) => a.key === 'ui.machines');
    expect(asset?.count(engine.mock.settings.get('ui.machines'))).toBe(2);
  });
});
