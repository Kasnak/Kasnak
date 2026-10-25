// ui-decor (K5, SP-02): one-click fixes for the lace check `lace_one_direction` (the engine reports a
// point, not an object): the object stitched there gets a crossing underlay, or becomes the lace
// lattice. One undo step each. Offered by shell/fixes.ts next to "Show".

import type { KObject, UnderlayLayer, Warning } from '@kasnak/engine-api';
import { cmdLabel } from '../app/labels';
import type { Controller } from '../store/controller';
import type { Fix } from '../shell/fixes';
import { latticeStitch } from './lace';
import { isClosedShape } from '../lib/objects';

/** A crossing underlay for an object whose stitches run one way (fills: rows at 90°, satins: zig-zag). */
export function crossingUnderlay(o: KObject): UnderlayLayer[] | null {
  if (o.stitch.type === 'fill' || o.stitch.type === 'contour' || o.stitch.type === 'open_fill') {
    return [
      { kind: 'edge_run', spacing: 2, stitch_length: 2.5, inset: 0.4, angle_offset_deg: 0 },
      { kind: 'tatami', spacing: 1.2, stitch_length: 3, inset: 0.4, angle_offset_deg: 90 },
    ];
  }
  if (o.stitch.type === 'satin') return [{ kind: 'double_zig_zag', spacing: 1.2, stitch_length: 2.5, inset: 0.3, angle_offset_deg: 0 }];
  return null;
}

async function objectAt(c: Controller, w: Warning): Promise<KObject | null> {
  if (w.object) return c.store.getState().design?.objects.find((o) => o.id === w.object) ?? null;
  if (!w.position) return null;
  const id = await c.hitTest(w.position, 0.6);
  return (id && c.store.getState().design?.objects.find((o) => o.id === id)) || null;
}

export function laceFixes(c: Controller, w: Warning): Fix[] {
  if (!w.position && !w.object) return [];
  return [
    {
      id: 'laceCrossing',
      label: 'decor.lace.fixCrossing',
      run: async () => {
        const o = await objectAt(c, w);
        const layers = o && !o.locked ? crossingUnderlay(o) : null;
        if (!o || !layers) return;
        await c.updateObjects([o.id], (x) => ({ ...x, underlay: { mode: 'manual', layers } }), cmdLabel('decor.cmd.crossing'));
      },
    },
    {
      id: 'laceLattice',
      label: 'decor.lace.fixLattice',
      run: async () => {
        const o = await objectAt(c, w);
        if (!o || o.locked || o.shape.type !== 'path' || !isClosedShape(o.shape)) return;
        await c.updateObjects([o.id], (x) => ({ ...x, stitch: latticeStitch(), underlay: { mode: 'none' } }), cmdLabel('decor.cmd.lattice'));
      },
    },
  ];
}
