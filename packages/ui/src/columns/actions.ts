// "Break into columns" (MA-16): a satin shape (or a text's satin letters) becomes the two-rail
// satin columns it is sewn as (engine `breakIntoColumns`), grouped, one undo step per object.
// In the registry (app/actions.ts): Shape menu, canvas context menu (Shape ›) and command palette.

import { Columns3 } from 'lucide-react';
import type { KObject } from '@kasnak/engine-api';
import type { Action } from '../app/actions';
import type { Controller } from '../store/controller';
import { selectedObjects, type AppState } from '../store/store';
import { isClosedShape } from '../lib/objects';

/** Is `o` sewn as satin columns the engine can hand back as column objects? */
export function canBreakIntoColumns(o: KObject): boolean {
  const st = o.stitch;
  if (o.locked || st.type !== 'satin' || (st.lanes?.length ?? 0) >= 2) return false;
  if (o.shape.type === 'text') return o.shape.glyph_stitch === 'satin' || o.shape.glyph_stitch === 'auto';
  if (o.shape.type !== 'path') return false;
  // Closed areas with a fixed angle or angle lines are sewn as fixed-angle rows, not columns.
  const fixedArea = isClosedShape(o.shape) && !st.centre_line && (st.angle_deg != null || (o.angle_lines?.length ?? 0) > 0);
  return !fixedArea;
}

const breakable = (s: AppState) => selectedObjects(s).filter(canBreakIntoColumns);

/** Break the selected breakable objects into columns (one engine change each); the new objects are selected. */
export async function breakIntoColumns(c: Controller): Promise<boolean> {
  if (!c.engine.breakIntoColumns) return false;
  const targets = breakable(c.store.getState());
  if (!targets.length) return false;
  const before = new Set(c.store.getState().design?.objects.map((o) => o.id) ?? []);
  let ok = true;
  for (const o of targets) ok = (await c.applyEngineChange((e) => e.breakIntoColumns!(o.id))) && ok;
  await c.settled();
  const fresh = (c.store.getState().design?.objects ?? []).filter((o) => !before.has(o.id)).map((o) => o.id);
  if (fresh.length) c.select(fresh, { exact: true });
  if (ok) c.toast('success', c.t('columns.done', { count: fresh.length }));
  return ok;
}

export function createColumnsActions(c: Controller): Action[] {
  return [
    {
      id: 'shape.breakColumns',
      group: 'shape',
      label: 'columns.actions.breakIntoColumns',
      icon: Columns3,
      available: typeof c.engine.breakIntoColumns === 'function',
      enabled: (s) => breakable(s).length > 0,
      run: () => void breakIntoColumns(c),
    },
  ];
}
