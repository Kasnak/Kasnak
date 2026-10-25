// ui-decor (K5): free-standing lace mode (SP-02; D-60). The design setting `settings.lace` turns on
// the engine's lace check (warnings `lace_island`, `lace_one_direction`, each with a Why? text and
// a one-click fix) and makes new fills the lace lattice (an open fill with the `lattice` pattern
// whose rows lock around each other); switching it off gives the previous "New fills" back.

import type { KObject, ObjectId } from '@kasnak/engine-api';
import { defaultStitch } from '@kasnak/engine-api';
import { cmdLabel } from '../app/labels';
import { isClosedShape } from '../lib/objects';
import type { Controller } from '../store/controller';
import { decorStore, setDecorPrefs } from './state';

export function laceOn(c: Controller): boolean {
  return c.store.getState().design?.settings.lace === true;
}

/** The lattice stitch for lace (open fill, lattice pattern, 2 mm). */
export function latticeStitch(): KObject['stitch'] {
  const s = defaultStitch('open_fill');
  return s.type === 'open_fill' ? { ...s, pattern: 'lattice', spacing: 2 } : s;
}

/** Turn lace mode on / off (one undo step for the design; the "New fills" choice follows). */
export async function setLace(c: Controller, on: boolean): Promise<boolean> {
  const s = c.store.getState();
  if (!s.design || (s.design.settings.lace === true) === on) return false;
  const ok = await c.exec((d) => c.batch([{ type: 'set_settings', settings: { ...d.settings, lace: on } }], cmdLabel(on ? 'decor.cmd.laceOn' : 'decor.cmd.laceOff')));
  if (!ok) return false;
  const prefs = decorStore(c).getState().prefs;
  const cur = c.store.getState().newFill;
  if (on && cur !== 'lattice') {
    setDecorPrefs(c, { lacePrevFill: cur });
    c.setNewStitch({ newFill: 'lattice' });
    c.toast('info', c.t('decor.lace.newFills'));
  } else if (!on && cur === 'lattice') {
    c.setNewStitch({ newFill: prefs.lacePrevFill && prefs.lacePrevFill !== 'lattice' ? prefs.lacePrevFill : 'fill' });
    setDecorPrefs(c, { lacePrevFill: null });
  }
  return true;
}

/** Fix for a lace warning: give the object a lattice (closed shapes become the lace lattice). */
export function makeLattice(c: Controller, ids: ObjectId[]): Promise<boolean> {
  return c.updateObjects(ids, (o) => (o.shape.type === 'path' && isClosedShape(o.shape) && !o.locked ? { ...o, stitch: latticeStitch() } : o), cmdLabel('decor.cmd.lattice'));
}
