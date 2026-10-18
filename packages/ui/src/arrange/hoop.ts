// HO-04 rotate to fit: when the design only fits the hoop turned by 90°, the app says so once
// (toast with "Rotate to fit") and offers the command in the palette / Arrange menu.

import type { Rect } from '@kasnak/engine-api';
import { cmdLabel } from '../app/labels';
import { rectCenter, rotation, translation, multiply, unionRects } from '../lib/geometry';
import { withWorldTransform } from '../lib/objects';
import type { Controller } from '../store/controller';
import { currentHoop, type AppState } from '../store/store';

const EPS = 1e-6;

/** Design box, or null without objects. */
function designBox(s: Pick<AppState, 'design' | 'bounds'>): Rect | null {
  const ids = s.design?.objects.map((o) => o.id) ?? [];
  return unionRects(ids.map((id) => s.bounds[id]).filter(Boolean));
}

/** Does the design fit the current hoop only when turned 90°? */
export function fitsOnlyRotated(s: AppState): boolean {
  const hoop = currentHoop(s);
  const b = designBox(s);
  if (!hoop || !b) return false;
  const w = b.max.x - b.min.x;
  const h = b.max.y - b.min.y;
  const fits = w <= hoop.width + EPS && h <= hoop.height + EPS;
  const rotated = h <= hoop.width + EPS && w <= hoop.height + EPS;
  return !fits && rotated;
}

/** Turn the whole design 90° about its centre and centre it in the hoop. One undo step. */
export function rotateToFit(c: Controller): Promise<boolean> {
  const s = c.store.getState();
  const b = designBox(s);
  if (!b || !s.design) return Promise.resolve(false);
  const centre = rectCenter(b);
  const m = multiply(translation(-centre.x, -centre.y), rotation(90, centre));
  return c.updateObjects(
    s.design.objects.map((o) => o.id),
    (o) => withWorldTransform(o, m),
    cmdLabel('arr.cmd.rotateToFit'),
  );
}

/** Suggest "Rotate to fit" when a change makes the design fit only rotated (once per change). */
export function installRotateSuggestion(c: Controller): () => void {
  let was = false;
  return c.store.subscribe((s, prev) => {
    if (s.bounds === prev.bounds && s.design?.settings === prev.design?.settings && s.machines === prev.machines) return;
    const now = fitsOnlyRotated(s);
    if (now && !was && s.ready) c.toast('warning', c.t('arr.hoop.rotateHint'), { label: c.t('arr.hoop.rotateAction'), run: () => void rotateToFit(c) });
    was = now;
  });
}
