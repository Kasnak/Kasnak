// ui-decor (K5): branching and redwork (SQ-09, SQ-10; D-61). A branch unit is a list of objects the
// planner sews as one routed unit (hidden travel along its own lines instead of trims) while every
// object stays editable; a redwork unit replaces its plain running lines by one route that ends
// where it started (doubled segments sewn over the same holes). "Remove branching" takes the
// selected objects out of their units. One undo step each (`set_branches`). An object is in at most
// one unit; units left with fewer than two members (one for redwork) are dropped.

import type { BranchUnit, Design, KObject, ObjectId } from '@kasnak/engine-api';
import { newId } from '@kasnak/engine-api';
import { cmdLabel } from '../app/labels';
import type { Controller } from '../store/controller';

/** The unit `id` belongs to, with its number (1-based, list order). */
export function branchOf(design: Design | null | undefined, id: ObjectId): { unit: BranchUnit; n: number } | null {
  const units = design?.branches ?? [];
  const i = units.findIndex((u) => u.members.includes(id));
  return i < 0 ? null : { unit: units[i], n: i + 1 };
}

/** A plain single-pass running line: what a redwork route replaces. */
export function isRedworkLine(o: KObject): boolean {
  const s = o.stitch;
  return s.type === 'run' && s.repeats === 1 && (s.passes ?? 1) === 1 && (!s.style || s.style.type === 'plain') && o.shape.type === 'path';
}

/** Units after taking `ids` out (short units dropped). */
export function withoutMembers(units: BranchUnit[], ids: Set<ObjectId>): BranchUnit[] {
  return units
    .map((u) => ({ ...u, members: u.members.filter((m) => !ids.has(m)) }))
    .filter((u) => u.members.length >= (u.redwork ? 1 : 2));
}

/** Members of a new unit from the selection: stitched, visible objects in sewing order. */
export function unitMembers(design: Design, selection: ObjectId[]): KObject[] {
  const set = new Set(selection);
  return design.objects.filter((o) => set.has(o.id) && !o.guide && o.visible);
}

/** "Branch selected" (SQ-09) or "Redwork route" (SQ-10). */
export async function branchSelection(c: Controller, redwork: boolean): Promise<boolean> {
  const s = c.store.getState();
  const d = s.design;
  if (!d) return false;
  const members = unitMembers(d, s.selection);
  if (redwork) {
    const lines = members.filter(isRedworkLine);
    if (!lines.length) {
      c.toast('info', c.t('decor.branch.redworkNeedsRuns'));
      return false;
    }
  } else if (members.length < 2) {
    c.toast('info', c.t('decor.branch.needTwo'));
    return false;
  }
  const ok = await c.exec((design) => {
    const m = unitMembers(design, s.selection);
    const ids = new Set(m.map((o) => o.id));
    const units = withoutMembers(design.branches ?? [], ids);
    const unit: BranchUnit = { id: newId(), members: m.map((o) => o.id), ...(redwork ? { redwork: true } : {}) };
    return c.batch([{ type: 'set_branches', branches: [...units, unit] }], cmdLabel(redwork ? 'decor.cmd.redwork' : 'decor.cmd.branch'));
  });
  if (ok && redwork) {
    const others = members.filter((o) => !isRedworkLine(o)).length;
    c.toast('success', others ? c.t('decor.branch.redworkPartial', { count: others }) : c.t('decor.branch.redworkDone'));
  } else if (ok) c.toast('success', c.t('decor.branch.done', { count: members.length }));
  return ok;
}

/** "Remove branching": the selected objects leave their units. */
export function removeBranching(c: Controller, ids?: ObjectId[]): Promise<boolean> {
  return c.exec((design) => {
    const sel = new Set(ids ?? c.store.getState().selection);
    const units = design.branches ?? [];
    if (!units.some((u) => u.members.some((m) => sel.has(m)))) return null;
    // Taking members out of a unit removes the whole unit when the selection holds all of them.
    return c.batch([{ type: 'set_branches', branches: withoutMembers(units, sel) }], cmdLabel('decor.cmd.unbranch'));
  });
}

/** Select every member of a unit. */
export function selectUnit(c: Controller, unitId: string): void {
  const u = c.store.getState().design?.branches?.find((x) => x.id === unitId);
  if (u) c.select([...u.members], { exact: true });
}

/** The selection is (partly) in a unit. */
export function selectionInUnit(design: Design | null, selection: ObjectId[]): boolean {
  return !!design?.branches?.some((u) => u.members.some((m) => selection.includes(m)));
}
