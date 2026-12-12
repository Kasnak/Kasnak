// FS-20 tartan sett editor and OS-15 multicolour satin lanes, against the mock engine.

import { afterEach, describe, expect, it } from 'vitest';
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { I18nextProvider } from 'react-i18next';
import * as Tooltip from '@radix-ui/react-tooltip';
import { defaultStitch, type Design, type KObject, type Path, type StitchKind } from '@kasnak/engine-api';
import { AppContext } from '../../app/context';
import { createI18n } from '../../i18n';
import { createMockEngine } from '../../testing/mockEngine';
import { Controller, SETTINGS } from '../../store/controller';
import { createAppStore } from '../../store/store';
import { makePathObject, removeThreadPlan } from '../../lib/objects';
import { rectanglePath } from '../../lib/shapes';
import { unusedThreads } from '../../arrange/threads';
import { PropertiesPanel } from './PropertiesPanel';

afterEach(cleanup);

const rect = (stitch: StitchKind): KObject => makePathObject(rectanglePath({ x: 0, y: 0 }, { x: 20, y: 20 }), 0, 'Shape', stitch);
const line = (stitch: StitchKind): KObject => {
  const path: Path = { subpaths: [{ closed: false, nodes: [{ p: { x: -20, y: 0 }, kind: 'corner' }, { p: { x: 20, y: 0 }, kind: 'corner' }] }] };
  return makePathObject(path, 0, 'Line', stitch);
};

async function setup(objects: KObject[]) {
  const base = createMockEngine().mock.getDesign();
  const design: Design = { ...base, objects };
  const engine = createMockEngine({ design, settings: { [SETTINGS.firstRun]: true } });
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
  const obj = () => engine.mock.getDesign().objects[0];
  await act(async () => {
    c.select([obj().id]);
    await c.settled();
  });
  return { obj };
}

function type(field: HTMLElement, text: string) {
  fireEvent.focus(field);
  fireEvent.change(field, { target: { value: text } });
  fireEvent.keyDown(field, { key: 'Enter' });
  fireEvent.blur(field);
}

/** The `k`-th palette swatch of a thread chooser. */
const pick = (group: string, k: number) => fireEvent.click(within(screen.getByRole('radiogroup', { name: group })).getAllByRole('radio')[k]);

describe('tartan (FS-20)', () => {
  it('is a fill kind with a stripe editor: threads, widths, add / remove, mirror, angle', async () => {
    const { obj } = await setup([rect(defaultStitch('fill'))]);
    const kinds = await screen.findByRole('radiogroup', { name: 'Stitch type' });
    fireEvent.click(within(kinds).getByRole('radio', { name: 'Tartan' }));
    await waitFor(() => expect(obj().stitch).toMatchObject({ type: 'tartan', mirror: true, spacing: 0.8, sett: [{ width: 6, thread: 0 }, { width: 1.5, thread: 1 }, { width: 3, thread: 2 }] }));
    const stripes = await screen.findByRole('list', { name: 'Tartan stripes' });
    expect(within(stripes).getAllByRole('listitem')).toHaveLength(3);
    pick('Stripe 2 thread', 4);
    await waitFor(() => expect(obj().stitch).toMatchObject({ sett: [{ thread: 0 }, { thread: 4 }, { thread: 2 }] }));
    type(within(within(stripes).getAllByRole('listitem')[0]).getByRole('spinbutton', { name: 'Width' }), '8');
    await waitFor(() => expect(obj().stitch).toMatchObject({ sett: [{ width: 8 }, {}, {}] }));
    fireEvent.click(screen.getByRole('button', { name: /Add stripe/ }));
    await waitFor(() => expect(obj().stitch).toMatchObject({ sett: [{}, {}, {}, { width: 2, thread: 3 }] }));
    fireEvent.click(screen.getByRole('button', { name: 'Remove stripe 1' }));
    await waitFor(() => expect(obj().stitch).toMatchObject({ sett: [{ thread: 4 }, { thread: 2 }, { thread: 3 }] }));
    fireEvent.click(screen.getByRole('switch', { name: 'Mirror the sett' }));
    await waitFor(() => expect(obj().stitch).toMatchObject({ mirror: false }));
    type(screen.getByRole('spinbutton', { name: 'Density (each layer)' }), '1');
    await waitFor(() => expect(obj().stitch).toMatchObject({ spacing: 1 }));
    fireEvent.click(screen.getByRole('button', { name: '90°' }));
    await waitFor(() => expect(obj().stitch).toMatchObject({ angle_deg: 90 }));
    // tartan takes underlay like a fill
    expect(screen.getAllByText('Underlay').length).toBeGreaterThan(0);
  });

  it('a one-stripe sett cannot lose its last stripe', async () => {
    await setup([rect({ ...defaultStitch('tartan'), sett: [{ width: 4, thread: 1 }] } as StitchKind)]);
    await screen.findByRole('list', { name: 'Tartan stripes' });
    expect(screen.queryByRole('button', { name: 'Remove stripe 1' })).toBeNull();
  });
});

describe('multicolour satin (OS-15)', () => {
  it('turns lanes on, sets shares and threads, adds / removes lanes and turns them off again', async () => {
    const { obj } = await setup([line({ ...defaultStitch('satin'), width: 6 } as StitchKind)]);
    fireEvent.click(screen.getAllByRole('button', { name: 'Effects' })[0]);
    fireEvent.click(await screen.findByRole('switch', { name: 'Multicolour' }));
    await waitFor(() => expect(obj().stitch).toMatchObject({ lanes: [{ thread: 0, fraction: 0.5 }, { thread: 1, fraction: 0.5 }] }));
    const lanes = await screen.findByRole('list', { name: 'Colour lanes, from side A to side B' });
    type(within(within(lanes).getAllByRole('listitem')[0]).getByRole('spinbutton', { name: 'Share of the width' }), '70');
    await waitFor(() => {
      const l = (obj().stitch as { lanes: { fraction: number }[] }).lanes;
      expect(l[0].fraction).toBeCloseTo(0.7);
      expect(l[1].fraction).toBeCloseTo(0.3);
    });
    pick('Lane 2 thread', 3);
    await waitFor(() => expect(obj().stitch).toMatchObject({ lanes: [{ thread: 0 }, { thread: 3 }] }));
    fireEvent.click(screen.getByRole('button', { name: /Add lane/ }));
    await waitFor(() => expect(obj().stitch).toMatchObject({ lanes: [{ thread: 0 }, { thread: 3 }, { thread: 4 }] }));
    expect((obj().stitch as { lanes: { fraction: number }[] }).lanes.every((l) => Math.abs(l.fraction - 1 / 3) < 0.01)).toBe(true);
    fireEvent.click(screen.getByRole('button', { name: /Add lane/ }));
    await waitFor(() => expect((obj().stitch as { lanes: unknown[] }).lanes).toHaveLength(4));
    expect(screen.queryByRole('button', { name: /Add lane/ })).toBeNull(); // 4 at most
    fireEvent.click(screen.getByRole('button', { name: 'Remove lane 1' }));
    await waitFor(() => expect(obj().stitch).toMatchObject({ lanes: [{ thread: 3 }, { thread: 4 }, {}] }));
    fireEvent.click(screen.getByRole('switch', { name: 'Multicolour' }));
    await waitFor(() => expect('lanes' in obj().stitch).toBe(false));
  });
});

describe('palette slots of stripes and lanes', () => {
  it('count as used and follow a removed thread', () => {
    const base = createMockEngine().mock.getDesign();
    const tartan = rect({ ...defaultStitch('tartan'), sett: [{ width: 4, thread: 3 }, { width: 2, thread: 5 }] } as StitchKind);
    const satin = line({ ...defaultStitch('satin'), lanes: [{ thread: 2, fraction: 0.5 }, { thread: 5, fraction: 0.5 }] } as StitchKind);
    const d: Design = { ...base, objects: [tartan, satin] };
    const unused = unusedThreads(d);
    for (const used of [0, 2, 3, 5]) expect(unused).not.toContain(used);
    // remove thread 3 (stripes using it move to thread 1); later slots shift down by one
    const plan = removeThreadPlan(d, 3, 1);
    const [t, s] = plan.updates;
    expect(t.stitch).toMatchObject({ sett: [{ thread: 1 }, { thread: 4 }] });
    expect(s.stitch).toMatchObject({ lanes: [{ thread: 2 }, { thread: 4 }] });
  });
});
