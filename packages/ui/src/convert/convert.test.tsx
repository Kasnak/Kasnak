// D-118: "Convert to objects" — the button under imported stitches opens the panel, which shows
// what the engine found and applies its commands as one undo step.

import { afterEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { defaultStitch, type ConvertStitchesResult, type KObject } from '@kasnak/engine-api';
import { KasnakApp } from '../KasnakApp';
import { createMockEngine } from '../testing/mockEngine';
import { SETTINGS } from '../store/controller';
import { makePathObject } from '../lib/objects';
import { rectanglePath } from '../lib/shapes';

afterEach(cleanup);

const imported = (): KObject => ({
  ...makePathObject(rectanglePath({ x: 0, y: 0 }, { x: 20, y: 10 }), 0, 'design #1', defaultStitch('fill')),
  shape: { type: 'stitches', stitches: [0, 1, 2, 3].map((i) => ({ x: i * 5, y: i % 2 ? 10 : 0, kind: 'stitch' as const })) },
  stitch: { type: 'imported' },
});

describe('convert to objects (D-118)', () => {
  it('shows what was found and converts in one undo step, keeping the original hidden', async () => {
    const src = imported();
    const base = createMockEngine().mock.getDesign();
    const engine = createMockEngine({ design: { ...base, objects: [src] }, settings: { [SETTINGS.firstRun]: true, [SETTINGS.uiStyle]: 'studio' } });
    const asked: string[][] = [];
    engine.convertStitches = vi.fn(async (ids): Promise<ConvertStitchesResult> => {
      asked.push(ids);
      const made = makePathObject(rectanglePath({ x: 0, y: 0 }, { x: 20, y: 10 }), 0, '', defaultStitch('fill'));
      return {
        objects: 1,
        report: { satins: 2, fills: 1, runs: 0, triple_runs: 0, kept: 0, stitches: 4, dropped: 1, kept_stitches: 0 },
        commands: [
          { type: 'update_object', object: { ...src, visible: false } },
          { type: 'add_object', object: made, index: 1 },
        ],
      };
    });
    render(<KasnakApp engine={engine} />);
    await waitFor(() => expect(engine.mock.calls.filter((x) => x === 'objectBounds').length).toBeGreaterThan(0));
    const card = within(screen.getByRole('listbox', { name: 'Sewing order' })).getAllByRole('option')[0];
    fireEvent.pointerDown(card, { button: 0 });
    fireEvent.pointerUp(card, { button: 0 });
    fireEvent.click(await screen.findByRole('button', { name: 'Convert to objects…' }));
    const panel = within(await screen.findByRole('complementary', { name: 'Convert to objects' }));
    await waitFor(() => expect(within(panel.getByRole('row', { name: /Satin columns/ })).getByRole('cell').textContent).toBe('2'));
    expect(asked.at(-1)).toEqual([src.id]);
    expect(panel.getByRole('img', { name: 'Before' })).toBeTruthy();
    expect(panel.getByRole('img', { name: 'After' })).toBeTruthy();
    fireEvent.click(panel.getByRole('button', { name: 'Convert' }));
    await waitFor(() => expect(engine.mock.getDesign().objects.map((o) => [o.stitch.type, o.visible])).toEqual([['imported', false], ['fill', true]]));
    // The new object is selected, not the hidden original.
    await waitFor(() => expect(within(screen.getByRole('listbox', { name: 'Sewing order' })).getAllByRole('option').filter((o) => o.getAttribute('aria-selected') === 'true').length).toBe(1));
    expect(within(screen.getByRole('listbox', { name: 'Sewing order' })).getAllByRole('option')[1].getAttribute('aria-selected')).toBe('true');
    expect(screen.getAllByRole('button', { name: /^Undo/ })[0].getAttribute('aria-label')).toBe('Undo Convert to objects');
    await waitFor(() => expect(screen.queryByRole('complementary', { name: 'Convert to objects' })).toBeNull());
  });
});
