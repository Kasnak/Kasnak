// wave Z (D-66), in the whole app on the mock engine (its `validate` replaced per test):
//   - the issues list: going through issues (bar "n of m", next / previous, Esc), pointing lights
//     up the faulty stitches; a fix that does not help is taken back and not offered again;
//     Hide / Show hidden / Unhide (`set_hidden_issues`); "Fix all" = one undo step, hidden skipped;
//   - "Connect gaps": trims before → after while the slider moves, gaps marked, release = one step;
//   - "Quicker to sew" and "Test swatches" in the function panel (only with the engine calls);
//   - satin options; Turkish texts with the engine's numbers; check limits kept by .kasmachine.

import { afterEach, describe, expect, it, vi } from 'vitest';
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { defaultStitch, type Command, type Design, type KObject, type SimplifyOptions, type SimplifyResult, type StitchKind, type Warning } from '@kasnak/engine-api';
import { KasnakApp } from '../KasnakApp';
import { createMockEngine, type MockEngine } from '../testing/mockEngine';
import { SETTINGS } from '../store/controller';
import { makePathObject } from '../lib/objects';
import { rectanglePath } from '../lib/shapes';
import { createI18n } from '../i18n';
import { warningText } from '../app/labels';
import { parseKasmachine, sanitizeCheckLimits, serializeKasmachine } from '../lib/userMachines';
import { MOCK_MACHINES } from '../testing/mockEngine';
import { issuePlace } from './issues';

afterEach(cleanup);

const sq = (x0: number, y0: number, x1: number, y1: number, name: string, stitch: StitchKind = defaultStitch('fill')): KObject => makePathObject(rectanglePath({ x: x0, y: y0 }, { x: x1, y: y1 }), 0, name, stitch);
const issue = (code: string, object: string | null, extra: Partial<Warning> = {}): Warning => ({ severity: 'warning', code, message: `${code} message`, object, position: null, ...extra });

async function renderApp(objects: KObject[], setup?: (e: MockEngine) => void, design: Partial<Design> = {}) {
  const base = createMockEngine().mock.getDesign();
  // D-69: the studio style shows the full menu bar these tests open
  const engine = createMockEngine({ design: { ...base, ...design, objects }, settings: { [SETTINGS.firstRun]: true, [SETTINGS.uiStyle]: 'studio' } });
  setup?.(engine);
  render(<KasnakApp engine={engine} />);
  await waitFor(() => expect(document.querySelector('.k-properties .k-panel-scroll')).not.toBeNull());
  if (objects.length) await waitFor(() => expect(engine.mock.calls.filter((x) => x === 'objectBounds').length).toBeGreaterThan(0));
  return { engine, d: () => engine.mock.getDesign() };
}

/** The engine reports what `make` finds in its current design. */
const validateWith = (make: (d: Design) => Warning[]) => (e: MockEngine) => {
  e.validate = async () => make(e.mock.getDesign());
};
const objectOf = (d: Design, name: string) => d.objects.find((o) => o.name === name)!;
const openList = async () => fireEvent.click(await screen.findByRole('button', { name: /warnings?, show list/ }));
const popover = () => within(document.querySelector<HTMLElement>('.k-warnings-popover')!);
const rowOf = (name: string) => within(popover().getByText(name).closest('li')!);
const undoTitle = () => screen.getAllByRole('button', { name: /^(Undo|Geri al)/ })[0].getAttribute('aria-label') ?? '';
const film = () => within(screen.getByRole('listbox', { name: /Sewing order/ }));
const selectedNames = () => film().getAllByRole('option').filter((o) => o.getAttribute('aria-selected') === 'true').map((o) => o.textContent);
const bar = () => screen.queryByRole('toolbar', { name: 'Going through the issues' });

function threeIssues(d: Design): Warning[] {
  const a = objectOf(d, 'Leaf');
  const b = objectOf(d, 'Petal');
  const out: Warning[] = [];
  if (a?.stitch.type === 'satin') out.push(issue('satin_too_narrow', a.id));
  if (b) out.push(issue('fill_too_small', b.id, { stitches: [2, 6] }));
  out.push(issue('needle_pile', null, { severity: 'info', position: { x: 70, y: 10 } }));
  return out;
}
const objects = () => [sq(10, -10, 30, 10, 'Leaf', defaultStitch('satin')), sq(-30, -10, -10, 10, 'Petal'), sq(60, 0, 80, 20, 'Stem')];

describe('the issues list (wave Z)', () => {
  it('goes through the issues one at a time: selected, zoomed, the rest faded; next / previous; Esc leaves', async () => {
    await renderApp(objects(), validateWith(threeIssues));
    await openList();
    // one row per issue: the object it is about and what is wrong
    expect(popover().getByText('Leaf')).toBeTruthy();
    expect(popover().getByText('Whole design')).toBeTruthy();
    // pointing at a row lights up the faulty stitches
    fireEvent.pointerEnter(popover().getByText('Petal').closest('li')!);
    await waitFor(() => expect(document.querySelector('.k-issues-stitches')).not.toBeNull());
    fireEvent.pointerLeave(popover().getByText('Petal').closest('li')!);
    await waitFor(() => expect(document.querySelector('.k-issues-stitches')).toBeNull());
    fireEvent.click(popover().getByText('Petal'));
    await waitFor(() => expect(bar()).not.toBeNull());
    expect(within(bar()!).getByRole('status').textContent).toMatch(/^2 of 3 · fill_too_small message/);
    expect(selectedNames().some((n) => n?.includes('Petal'))).toBe(true);
    expect(document.querySelector('.k-issues-fade')).not.toBeNull();
    expect(document.querySelector('.k-issues-stitches')).not.toBeNull();
    fireEvent.click(within(bar()!).getByRole('button', { name: 'Next issue' }));
    await waitFor(() => expect(within(bar()!).getByRole('status').textContent).toMatch(/^3 of 3 · needle_pile message/));
    fireEvent.click(within(bar()!).getByRole('button', { name: 'Next issue' }));
    await waitFor(() => expect(within(bar()!).getByRole('status').textContent).toMatch(/^1 of 3/));
    expect(selectedNames().some((n) => n?.includes('Leaf'))).toBe(true);
    fireEvent.click(within(bar()!).getByRole('button', { name: 'Previous issue' }));
    await waitFor(() => expect(within(bar()!).getByRole('status').textContent).toMatch(/^3 of 3/));
    await act(async () => void fireEvent.keyDown(window, { key: 'Escape' }));
    await waitFor(() => expect(bar()).toBeNull());
    expect(document.querySelector('.k-issues-fade')).toBeNull();
  });

  it('a fix that does not help is taken back and not offered again; one that helps stays (one undo step)', async () => {
    // the engine keeps reporting the narrow satin whatever its stitch type
    let stubborn = true;
    const { d } = await renderApp(objects(), validateWith((dd) => {
      const a = objectOf(dd, 'Leaf');
      return stubborn || a.stitch.type === 'satin' ? [issue('satin_too_narrow', a.id)] : [];
    }));
    await openList();
    fireEvent.click(rowOf('Leaf').getByRole('button', { name: 'Change to running stitch' }));
    await waitFor(() => expect(screen.getByText('“Change to running stitch” did not solve this issue, so it was taken back.')).toBeTruthy());
    expect(objectOf(d(), 'Leaf').stitch.type).toBe('satin');
    await waitFor(() => expect(rowOf('Leaf').queryByRole('button', { name: 'Change to running stitch' })).toBeNull());
    cleanup();

    stubborn = false;
    const app = await renderApp(objects(), validateWith((dd) => {
      const a = objectOf(dd, 'Leaf');
      return stubborn || a.stitch.type === 'satin' ? [issue('satin_too_narrow', a.id)] : [];
    }));
    await openList();
    // the usual fix is first and highlighted
    const first = rowOf('Leaf').getAllByRole('button')[1];
    expect(first.textContent).toBe('Change to running stitch');
    expect(first.className).toContain('primary');
    fireEvent.click(first);
    await waitFor(() => expect(objectOf(app.d(), 'Leaf').stitch.type).toBe('run'));
    await waitFor(() => expect(undoTitle()).toBe('Undo Change to running stitch'));
    expect(screen.getByRole('button', { name: /0 warnings|No problems/ })).toBeTruthy();
  });

  it('Hide / Show hidden / Unhide write the design’s hidden issues, one undo step each', async () => {
    const { d } = await renderApp(objects(), validateWith(threeIssues));
    await openList();
    fireEvent.click(rowOf('Petal').getByRole('button', { name: 'Hide' }));
    await waitFor(() => expect(d().hidden_issues).toEqual([{ code: 'fill_too_small', object: objectOf(d(), 'Petal').id }]));
    expect(undoTitle()).toBe('Undo Hide issue');
    // not counted, not listed until "Show hidden"
    await waitFor(() => expect(screen.getByRole('button', { name: '2 warnings, show list' })).toBeTruthy());
    expect(popover().queryByText('Petal')).toBeNull();
    fireEvent.click(popover().getByRole('button', { name: 'Show hidden (1)' }));
    const row = popover().getByText('Petal').closest('li')!;
    expect(row.className).toContain('hidden');
    fireEvent.click(within(row).getByRole('button', { name: 'Unhide' }));
    await waitFor(() => expect(d().hidden_issues ?? []).toEqual([]));
    expect(undoTitle()).toBe('Undo Unhide issue');
  });

  it('canvas markers leave hidden issues out, and show them greyed only while “Show hidden” is on', async () => {
    const make = (dd: Design) => ['Leaf', 'Petal'].map((n) => issue('fill_too_small', objectOf(dd, n).id, { position: { x: n === 'Leaf' ? 20 : -20, y: 0 } }));
    const objs = [sq(10, -10, 30, 10, 'Leaf'), sq(-30, -10, -10, 10, 'Petal')];
    // Petal hidden by the design, Leaf flagged hidden by the engine: no markers
    await renderApp(objs, (e) => {
      e.validate = async () => make(e.mock.getDesign()).map((w) => (w.object === objs[0].id ? { ...w, hidden: true } : w));
    }, { hidden_issues: [{ code: 'fill_too_small', object: objs[1].id }] });
    const markers = (sel = '') => document.querySelectorAll(`.k-warning-marker${sel}`).length;
    await waitFor(() => expect(screen.getByRole('button', { name: /No problems|0 warnings/ })).toBeTruthy());
    expect(markers()).toBe(0);
    await openList();
    fireEvent.click(popover().getByRole('button', { name: 'Show hidden (2)' }));
    await waitFor(() => expect(markers('.hidden')).toBe(2));
    fireEvent.click(popover().getByRole('button', { name: 'Hide hidden' }));
    await waitFor(() => expect(markers()).toBe(0));
  });

  it('Fix all applies every visible issue’s usual fix as one undo step and leaves hidden ones alone', async () => {
    const make = (dd: Design) => {
      const out: Warning[] = [];
      for (const o of dd.objects) {
        if (o.stitch.type === 'satin') out.push(issue('satin_too_narrow', o.id));
        if (o.stitch.type === 'fill' && o.name !== 'Stem') out.push(issue('fill_too_small', o.id));
      }
      return out;
    };
    const objs = [sq(10, -10, 30, 10, 'Leaf', defaultStitch('satin')), sq(-30, -10, -10, 10, 'Petal'), sq(60, 0, 80, 20, 'Bud', defaultStitch('satin'))];
    const { d } = await renderApp(objs, validateWith(make), { hidden_issues: [{ code: 'fill_too_small', object: objs[1].id }] });
    await openList();
    fireEvent.click(popover().getByRole('button', { name: 'Fix all' }));
    await waitFor(() => expect(objectOf(d(), 'Leaf').stitch.type).toBe('run'));
    expect(objectOf(d(), 'Bud').stitch.type).toBe('run');
    expect(objectOf(d(), 'Petal').stitch.type).toBe('fill');
    await waitFor(() => expect(undoTitle()).toBe('Undo Fix all issues'));
    fireEvent.click(screen.getAllByRole('button', { name: /^Undo/ })[0]);
    await waitFor(() => expect(objectOf(d(), 'Leaf').stitch.type).toBe('satin'));
    expect(objectOf(d(), 'Bud').stitch.type).toBe('satin');
  });

  it('thread stacks (D-93): “Reduce thread stacks” runs on the selection or the whole design and stays once the design changed', async () => {
    const seen: string[][] = [];
    const setup = (e: MockEngine) => {
      // one design-wide warning that only goes away when every spot is gone: still there afterwards
      e.validate = async () => [issue('thread_stack', null, { position: { x: 20, y: 0 } })];
      const orig = e.reduceThreadStacks!.bind(e);
      e.reduceThreadStacks = (ids) => {
        seen.push(ids);
        return orig(ids);
      };
    };
    const { d } = await renderApp(objects(), setup);
    await openList();
    fireEvent.click(rowOf('Whole design').getByRole('button', { name: 'Reduce thread stacks' }));
    await waitFor(() => expect(undoTitle()).toBe('Undo Reduce thread stacks'));
    expect(seen).toEqual([[]]);
    expect(['Petal', 'Stem'].map((n) => objectOf(d(), n).remove_overlaps)).toEqual([true, true]);
    expect(screen.queryByText(/did not solve this issue/)).toBeNull();
    cleanup();

    seen.length = 0;
    const app = await renderApp(objects(), setup);
    const stem = film().getAllByRole('option')[2];
    fireEvent.pointerDown(stem, { button: 0 });
    fireEvent.pointerUp(stem, { button: 0 });
    await waitFor(() => expect(selectedNames().some((n) => n?.includes('Stem'))).toBe(true));
    await openList();
    fireEvent.click(rowOf('Whole design').getByRole('button', { name: 'Reduce thread stacks' }));
    await waitFor(() => expect(seen).toEqual([[objectOf(app.d(), 'Stem').id]]));
    await waitFor(() => expect(objectOf(app.d(), 'Stem').remove_overlaps).toBe(true));
    expect(objectOf(app.d(), 'Petal').remove_overlaps).toBeUndefined();
  });

  it('Fix all also re-sequences when that is the usual fix (auto-sequence has no command)', async () => {
    let sequenced = false;
    const { engine } = await renderApp(objects(), (e) => {
      e.validate = async () => (sequenced ? [] : [issue('too_many_color_changes', null)]);
      const orig = e.autoSequence.bind(e);
      e.autoSequence = async () => {
        sequenced = true;
        return orig();
      };
    });
    await openList();
    fireEvent.click(popover().getByRole('button', { name: 'Fix all' }));
    await waitFor(() => expect(engine.mock.calls).toContain('autoSequence'));
    await waitFor(() => expect(screen.getByRole('button', { name: /No problems|0 warnings/ })).toBeTruthy());
  });
});

describe('connect gaps (wave Z)', () => {
  it('shows the trims before → after while dragging, marks the gaps, and applies on release as one step', async () => {
    // the mock plans trims from trim_threshold only: let the preview's travel_threshold sew every gap
    const setup = (e: MockEngine) => {
      const orig = e.previewPattern.bind(e);
      e.previewPattern = (cmd: Command) =>
        orig(cmd.type === 'set_settings' && cmd.settings.travel_threshold >= 1 ? { ...cmd, settings: { ...cmd.settings, trim_threshold: 1000 } } : cmd);
    };
    const { d } = await renderApp([sq(-40, 0, -30, 10, 'A'), sq(-5, 0, 5, 10, 'B'), sq(30, 0, 40, 10, 'C')], setup);
    fireEvent.click(await screen.findByRole('button', { name: /^Gaps 2 mm/ }));
    const pop = within(document.querySelector<HTMLElement>('.k-connect-popover')!);
    expect(pop.getByRole('status').textContent).toBe('Trims: 2 → 2');
    const slider = pop.getByRole('slider', { name: 'Connect gaps up to' });
    fireEvent.change(slider, { target: { value: '6' } });
    await waitFor(() => expect(pop.getByRole('status').textContent).toBe('Trims: 2 → 0'));
    expect(pop.getByText('2 gaps are sewn instead of trimmed (marked on the canvas).')).toBeTruthy();
    expect(document.querySelectorAll('.k-issues-gap')).toHaveLength(2);
    fireEvent.pointerUp(slider);
    await waitFor(() => expect(d().settings.travel_threshold).toBe(6));
    await waitFor(() => expect(undoTitle()).toBe('Undo Connect gaps'));
    await waitFor(() => expect(document.querySelectorAll('.k-issues-gap')).toHaveLength(0));
  });
});

const arrangeItem = async (name: string) => {
  fireEvent.keyDown(screen.getByRole('button', { name: 'Arrange' }), { key: 'Enter' });
  return screen.queryByRole('menuitem', { name: new RegExp(name) });
};

describe('quicker to sew (wave Z)', () => {
  it('is offered only with the engine call', async () => {
    await renderApp([sq(10, -10, 30, 10, 'Leaf')]);
    expect(await arrangeItem('Make it quicker to sew')).toBeNull();
  });

  it('shows the totals before → after live and applies the commands as one undo step', async () => {
    const totals = { threads: 3, color_changes: 2, trims: 5, stitches: 1200, time_s: 300 };
    const calls: unknown[] = [];
    const { d } = await renderApp([sq(10, -10, 30, 10, 'Leaf'), sq(-30, -10, -10, 10, 'Petal')], (e) => {
      e.simplifyDesign = vi.fn(async (o: SimplifyOptions): Promise<SimplifyResult> => {
        calls.push(o);
        const petal = e.mock.getDesign().objects.find((x) => x.name === 'Petal');
        return { before: totals, after: { ...totals, threads: o.threads ?? 3, trims: 1 }, commands: petal ? [{ type: 'remove_objects', ids: [petal.id] }] : [] };
      });
    });
    fireEvent.click((await arrangeItem('Make it quicker to sew'))!);
    const panel = within(await screen.findByRole('complementary', { name: 'Quicker to sew' }));
    await waitFor(() => expect(within(panel.getByRole('row', { name: /Trims/ })).getAllByRole('cell').map((c) => c.textContent)).toEqual(['5', '1']));
    fireEvent.click(panel.getByRole('switch', { name: 'Merge threads' }));
    await waitFor(() => expect(calls.at(-1)).toMatchObject({ threads: 2, group_threads: true, unite: 'none' }));
    await waitFor(() => expect(within(panel.getByRole('row', { name: /Threads/ })).getAllByRole('cell').map((c) => c.textContent)).toEqual(['3', '2']));
    fireEvent.click(panel.getByRole('button', { name: 'Apply' }));
    await waitFor(() => expect(d().objects.map((o) => o.name)).toEqual(['Leaf']));
    expect(undoTitle()).toBe('Undo Make it quicker to sew');
    await waitFor(() => expect(screen.queryByRole('complementary', { name: 'Quicker to sew' })).toBeNull());
  });
});

describe('test swatches (wave Z)', () => {
  it('offers the settings of the stitch type and applies the swatches as one undo step', async () => {
    const asked: unknown[] = [];
    const { d } = await renderApp([sq(10, -10, 30, 10, 'Leaf', defaultStitch('satin'))], (e) => {
      e.makeSwatches = vi.fn(async (id, o) => {
        asked.push({ id, ...o });
        const src = e.mock.getDesign().objects.find((x) => x.id === id)!;
        return [1, 2].map((i): Command => ({ type: 'add_object', object: { ...src, id: `sw${i}`, name: `Swatch ${i}` }, index: null }));
      });
    });
    expect(await arrangeItem('Test swatches')).not.toBeNull();
    fireEvent.keyDown(document.activeElement ?? document.body, { key: 'Escape' });
    // select the satin, then open it
    const card = film().getAllByRole('option')[0];
    fireEvent.pointerDown(card, { button: 0 });
    fireEvent.pointerUp(card, { button: 0 });
    fireEvent.click((await arrangeItem('Test swatches'))!);
    const panel = within(await screen.findByRole('complementary', { name: 'Test swatches' }));
    const setting = panel.getByRole('combobox', { name: 'Setting' });
    expect(within(setting).getAllByRole('option').map((o) => o.textContent)).toEqual(['Density (spacing)', 'Pull compensation', 'Angle', 'Lean']);
    fireEvent.change(setting, { target: { value: 'lean' } });
    expect(panel.getByText('Makes 5 swatches, 3 per row.')).toBeTruthy();
    fireEvent.click(panel.getByRole('button', { name: 'Make' }));
    await waitFor(() => expect(d().objects).toHaveLength(3));
    expect(asked[0]).toMatchObject({ param: 'lean', from: 0, to: 15, steps: 5, labels: true });
    expect(undoTitle()).toBe('Undo Test swatches');
  });
});

describe('satin options (wave Z)', () => {
  it('lean, zig-zag and top are one undo step each; missing fields read as the old pattern', async () => {
    const { d } = await renderApp([sq(10, -10, 30, 10, 'Leaf', defaultStitch('satin'))]);
    const card = film().getAllByRole('option')[0];
    fireEvent.pointerDown(card, { button: 0 });
    fireEvent.pointerUp(card, { button: 0 });
    const zz = await screen.findByRole('radiogroup', { name: 'Zig-zag' });
    expect(within(zz).getByRole('radio', { name: 'Auto' }).getAttribute('aria-checked')).toBe('true');
    fireEvent.click(within(zz).getByRole('radio', { name: 'Even' }));
    await waitFor(() => expect(d().objects[0].stitch).toMatchObject({ zigzag: 'even' }));
    fireEvent.click(within(screen.getByRole('radiogroup', { name: 'Top' })).getByRole('radio', { name: 'S-stitch' }));
    await waitFor(() => expect(d().objects[0].stitch).toMatchObject({ zigzag: 'even', top: 's_stitch' }));
    expect(undoTitle()).toMatch(/^Undo .*Top/);
  });
});

describe('texts and limits (wave Z)', () => {
  it('Turkish texts carry the engine’s numbers; unknown codes fall back to the engine’s message', () => {
    const tr = createI18n('tr');
    const w = (code: string, message: string): Warning => ({ severity: 'warning', code, message, object: null, position: null });
    expect(warningText(tr.t, 'tr', w('satin_too_narrow', 'Satin "Leaf" is at most 0.40 mm wide; satin narrower than 0.5 mm sews as a ridge of needle holes.'))).toMatch(/^Saten en fazla 0,4 mm genişlikte; 0,5 mm’den dar/);
    expect(warningText(tr.t, 'tr', w('jump_not_trimmed', '3 jumps longer than 4.0 mm are not trimmed (longest 7.5 mm); loose jump threads snag.'))).toBe('4 mm’den uzun 3 atlama kesilmiyor (en uzunu 7,5 mm).');
    expect(warningText(tr.t, 'tr', w('near_hoop_edge', 'Reworded entirely.'))).toBe('Tasarım kasnak kenarına çok yaklaşıyor.');
    const stack = 'Thread lies over 6 layers deep in 3 spots (14.0 mm² in all, up to 9 layers near (12.5, -3.5) mm): the fabric puckers and the needle can deflect or break there. Reduce thread stacks lightens what lies under them.';
    expect(warningText(tr.t, 'tr', w('thread_stack', stack))).toBe('İplik 3 noktada 6 kattan fazla üst üste biniyor (toplam 14 mm², (12,5; -3,5) mm yakınında 9 kata kadar): orada kumaş büzülür, iğne sapabilir veya kırılabilir.');
    expect(warningText(tr.t, 'tr', w('brand_new_code', 'The engine’s own words.'))).toBe('The engine’s own words.');
  });

  it('the place of an issue is at least 10 mm across, around its object or point', () => {
    const w = issue('tiny_object', 'a');
    expect(issuePlace({ pattern: null, bounds: { a: { min: { x: 1, y: 1 }, max: { x: 3, y: 2 } } } }, w)).toEqual({ min: { x: -3, y: -3.5 }, max: { x: 7, y: 6.5 } });
    expect(issuePlace({ pattern: null, bounds: {} }, issue('needle_pile', null, { position: { x: 5, y: 5 } }))).toEqual({ min: { x: 0, y: 0 }, max: { x: 10, y: 10 } });
    expect(issuePlace({ pattern: null, bounds: {} }, issue('too_many_trims', null))).toBeNull();
  });

  it('check limits are made safe and travel with .kasmachine files', () => {
    expect(sanitizeCheckLimits({ narrowest_satin: 0.8, density: -1, hoop_margin: 'x', smallest_fill: 2.345 })).toEqual({ narrowest_satin: 0.8, smallest_fill: 2.35 });
    expect(sanitizeCheckLimits({})).toBeNull();
    const m = { ...MOCK_MACHINES[0], id: 'user-1', check_limits: { longest_uncut_jump: 6 } };
    expect(parseKasmachine(serializeKasmachine(m)).check_limits).toEqual({ longest_uncut_jump: 6 });
    expect(parseKasmachine(serializeKasmachine({ ...m, check_limits: null })).check_limits).toBeUndefined();
  });
});
