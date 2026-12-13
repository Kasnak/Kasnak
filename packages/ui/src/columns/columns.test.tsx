// MA-12 ripple in the stitch type tiles, and MA-16 "Break into columns" (registry action: Shape
// menu, canvas context menu, command palette) against the mock engine.

import { afterEach, describe, expect, it } from 'vitest';
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { I18nextProvider } from 'react-i18next';
import * as Tooltip from '@radix-ui/react-tooltip';
import { defaultStitch, defaultTextSpec, newObject, type KObject, type StitchKind } from '@kasnak/engine-api';
import { AppContext } from '../app/context';
import { createActions } from '../app/actions';
import { displayLabel } from '../app/labels';
import { createI18n } from '../i18n';
import { createMockEngine, type MockEngineOptions } from '../testing/mockEngine';
import { Controller, SETTINGS } from '../store/controller';
import { createAppStore } from '../store/store';
import { availableStitchKinds, makePathObject } from '../lib/objects';
import { rectanglePath } from '../lib/shapes';
import { PropertiesPanel } from '../components/panels/PropertiesPanel';
import { canBreakIntoColumns } from './actions';

afterEach(cleanup);

const rect = (name: string, stitch: StitchKind, x = 0): KObject => makePathObject(rectanglePath({ x, y: 0 }, { x: x + 20, y: 20 }), 0, name, stitch);
const satin = (): StitchKind => ({ ...defaultStitch('satin'), centre_line: false }) as StitchKind;

async function setup(objects: KObject[], opts: MockEngineOptions = {}, panel = false) {
  const base = createMockEngine().mock.getDesign();
  const engine = createMockEngine({ ...opts, design: { ...base, objects }, settings: { [SETTINGS.firstRun]: true } });
  const store = createAppStore();
  const i18n = createI18n('en');
  const c = new Controller(engine, store, i18n);
  await c.init();
  await c.settled();
  if (panel) {
    render(
      <I18nextProvider i18n={i18n}>
        <AppContext.Provider value={{ controller: c, store, engine }}>
          <Tooltip.Provider>
            <PropertiesPanel />
          </Tooltip.Provider>
        </AppContext.Provider>
      </I18nextProvider>,
    );
  }
  const select = async (...ids: string[]) => {
    await act(async () => {
      c.select(ids);
      await c.settled();
    });
  };
  const obj = (i = 0) => engine.mock.getDesign().objects[i];
  return { engine, store, c, select, obj };
}

describe('ripple fill (MA-12)', () => {
  it('is a stitch type of closed shapes with spacing, length, spiral and line style', async () => {
    const shape = rect('Shape', defaultStitch('fill'));
    expect(availableStitchKinds(shape, true)).toContain('ripple');
    expect(availableStitchKinds(shape, false)).not.toContain('ripple');
    const { obj, select } = await setup([shape], {}, true);
    await select(obj().id);
    const kinds = await screen.findByRole('radiogroup', { name: 'Stitch type' });
    fireEvent.click(within(kinds).getByRole('radio', { name: 'Ripple' }));
    await waitFor(() => expect(obj().stitch).toEqual({ type: 'ripple', spacing: 3, stitch_length: 2.5, spiral: false, repeats: 1 }));
    expect(await screen.findByRole('spinbutton', { name: 'Row spacing' })).toBeTruthy();
    expect(screen.getAllByRole('spinbutton', { name: 'Stitch length' }).length).toBeGreaterThan(0);
    fireEvent.click(screen.getByRole('switch', { name: 'Spiral (one continuous path)' }));
    await waitFor(() => expect(obj().stitch).toMatchObject({ spiral: true }));
    fireEvent.change(screen.getByRole('combobox', { name: 'Line style' }), { target: { value: '3' } });
    await waitFor(() => expect(obj().stitch).toMatchObject({ repeats: 3 }));
  });
});

describe('break into columns (MA-16)', () => {
  it('is enabled only for a breakable satin and runs the engine command as one undo step', async () => {
    const s = rect('Satin', satin());
    const fill = rect('Fill', defaultStitch('fill'), 30);
    const locked = { ...rect('Locked', satin(), 60), locked: true };
    const fixed = rect('Fixed', { ...satin(), angle_deg: 30 } as StitchKind, 90);
    const text = newObject({ type: 'text', ...defaultTextSpec(), text: 'A' }, defaultStitch('satin'), 0, 'Text');
    expect([s, fill, locked, fixed, text].map(canBreakIntoColumns)).toEqual([true, false, false, false, true]);
    const { c, store, select } = await setup([s, fill, locked, fixed]);
    const action = createActions(c).find((a) => a.id === 'shape.breakColumns')!;
    expect(action.group).toBe('shape');
    for (const id of [fill.id, locked.id, fixed.id]) {
      await select(id);
      expect(action.enabled!(store.getState()), id).toBe(false);
    }
    await select(s.id);
    expect(action.enabled!(store.getState())).toBe(true);
    action.run();
    await waitFor(() => expect(store.getState().design!.objects.length).toBe(5));
    const d = store.getState().design!;
    expect(d.objects.slice(0, 2).map((o) => o.shape.type)).toEqual(['column', 'column']);
    expect(d.objects.slice(0, 2).every((o) => o.stitch.type === 'satin' && o.thread === s.thread)).toBe(true);
    expect(store.getState().selection).toEqual(d.objects.slice(0, 2).map((o) => o.id));
    expect(displayLabel(c.t, store.getState().doc.undoLabel)).toBe('Break into columns');
    await act(async () => {
      await c.undo();
    });
    expect(store.getState().design!.objects[0].id).toBe(s.id);
    c.dispose();
  });

  it('is left out where the engine has no break command', async () => {
    const { c } = await setup([], { breakIntoColumns: false });
    expect(createActions(c).some((a) => a.id === 'shape.breakColumns')).toBe(false);
    c.dispose();
  });
});
