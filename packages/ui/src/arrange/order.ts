// Sewing order (wave K1, ui-arrange):
//   SQ-02 move the selection one step / to the start / to the end — objects, or with Alt whole
//         colour blocks; one undo step each.
//   SQ-03 "sew in click order": click objects in the order they should be sewn (numbered badges
//         on the canvas), Enter applies one reorder, Esc cancels, Backspace takes the last back.

import type { KObject, ObjectId } from '@kasnak/engine-api';
import { cmdLabel } from '../app/labels';
import { colorBlocks } from '../lib/objects';
import type { Controller } from '../store/controller';
import { patchDoc } from './groups';

export type OrderMove = 'forward' | 'backward' | 'start' | 'end';

/** New order after moving the selected items (generic: objects or blocks) one step / to an end. */
export function moveItems<T>(items: T[], selected: (t: T) => boolean, move: OrderMove): T[] {
  const out = items.slice();
  switch (move) {
    case 'forward':
      for (let i = out.length - 2; i >= 0; i--) {
        if (selected(out[i]) && !selected(out[i + 1])) [out[i], out[i + 1]] = [out[i + 1], out[i]];
      }
      return out;
    case 'backward':
      for (let i = 1; i < out.length; i++) {
        if (selected(out[i]) && !selected(out[i - 1])) [out[i], out[i - 1]] = [out[i - 1], out[i]];
      }
      return out;
    case 'start':
      return [...out.filter(selected), ...out.filter((t) => !selected(t))];
    case 'end':
      return [...out.filter((t) => !selected(t)), ...out.filter(selected)];
  }
}

/** Object order after moving the selected objects. */
export function planObjectMove(ids: ObjectId[], selection: ObjectId[], move: OrderMove): ObjectId[] {
  const sel = new Set(selection);
  return moveItems(ids, (id) => sel.has(id), move);
}

/** Object order after moving the colour blocks that hold a selected object. */
export function planBlockMove(objects: KObject[], selection: ObjectId[], move: OrderMove): ObjectId[] {
  const sel = new Set(selection);
  const blocks = colorBlocks(objects);
  const moved = moveItems(blocks, (b) => b.objects.some((o) => sel.has(o.id)), move);
  return moved.flatMap((b) => b.objects.map((o) => o.id));
}

/** Ctrl+[ / ] (Shift: to start / end; Alt: colour blocks). One undo step; nothing when unchanged. */
export function moveSelection(c: Controller, move: OrderMove, blocks = false): Promise<boolean> {
  if (!c.store.getState().selection.length) return Promise.resolve(false);
  return c.exec((d) => {
    const ids = d.objects.map((o) => o.id);
    const sel = c.store.getState().selection;
    const next = blocks ? planBlockMove(d.objects, sel, move) : planObjectMove(ids, sel, move);
    if (next.every((id, i) => id === ids[i])) return null;
    return c.batch([{ type: 'reorder', ids: next }], cmdLabel(blocks ? 'arr.cmd.moveBlocks' : 'arr.cmd.moveOrder'));
  });
}

// ----- SQ-03 sew in click order ------------------------------------------------------------------------

/** The order after "sew in click order": the clicked objects, in click order, start where the earliest of them was. */
export function planClickOrder(ids: ObjectId[], clicked: ObjectId[]): ObjectId[] {
  const known = new Set(ids);
  const list = [...new Set(clicked)].filter((id) => known.has(id));
  if (!list.length) return ids;
  const set = new Set(list);
  const first = ids.findIndex((id) => set.has(id));
  const before = ids.slice(0, first).filter((id) => !set.has(id));
  const after = ids.slice(first).filter((id) => !set.has(id));
  return [...before, ...list, ...after];
}

export function startClickOrder(c: Controller): void {
  patchDoc(c, { clickOrder: [], enteredGroup: null });
  c.select([], { exact: true });
  c.setTool('select');
}

export function cancelClickOrder(c: Controller): void {
  patchDoc(c, { clickOrder: null });
  c.select([], { exact: true });
}

/** Backspace: take the last click back. */
export function undoLastClick(c: Controller): void {
  const list = c.store.getState().arrangeDoc.clickOrder;
  if (!list?.length) return;
  const next = list.slice(0, -1);
  patchDoc(c, { clickOrder: next });
  c.select(next, { exact: true });
}

/** Enter: sew the clicked objects in the clicked order (one undo step) and leave the mode. */
export async function applyClickOrder(c: Controller): Promise<boolean> {
  const clicked = c.store.getState().arrangeDoc.clickOrder ?? [];
  patchDoc(c, { clickOrder: null });
  if (clicked.length < 1) return false;
  return c.exec(
    (d) => {
      const ids = d.objects.map((o) => o.id);
      const next = planClickOrder(ids, clicked);
      if (next.every((id, i) => id === ids[i])) return null;
      return c.batch([{ type: 'reorder', ids: next }], cmdLabel('arr.cmd.clickOrder'));
    },
    { select: clicked },
  );
}
