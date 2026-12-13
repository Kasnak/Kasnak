// Rotation centre and "Transform again" (per app, like the function panel store).
//
// Rotation centre: a click on Select's round rotate handle shows a small target at the selection's
// centre (it stays hidden otherwise, so a drag from the middle of a selection still moves it);
// dragged elsewhere (it snaps like any point), rotating turns around it. It belongs to the selection
// it was set for: another selection (or none) hides it and puts it back in the centre. Transforms of
// the selection carry a moved centre along.
//
// Transform again (Ctrl+Shift+D; Ctrl+D is Duplicate): repeats the last move / rotate / scale /
// skew / mirror on the current selection — again on the same objects, or, when the last one left
// a copy (Ctrl on release of a move, Alt or Ctrl of a turn, Alt with the mirror tool), another copy, selected, so a row or ring of copies builds up. The
// transform is replayed relative to the selection (its reference point — the box point it was
// anchored at — moves with it), except a rotation around a moved centre, which keeps that centre.

import { newId, type Affine, type Command, type KObject, type ObjectId, type Point, type Rect } from '@kasnak/engine-api';
import { createStore, type StoreApi } from 'zustand/vanilla';
import { useStore } from 'zustand';
import { cmdLabel } from '../app/labels';
import { applyAffine, multiply, translation } from '../lib/geometry';
import { withWorldTransform } from '../lib/objects';
import { selectionBox } from '../tools/handles';
import type { Controller } from '../store/controller';
import type { AppState } from '../store/store';

export interface LastTransform {
  m: Affine;
  /** Reference point as a fraction of the selection box (null = absolute: `m` as it was). */
  frac: Point | null;
  /** The reference point when it was applied (world). */
  ref: Point;
  copy: boolean;
}

export interface TransformState {
  /** Moved rotation centre and the selection it belongs to. */
  pivot: { p: Point; key: string } | null;
  /** The selection whose centre target is shown (rotate handle clicked). */
  shown: string | null;
  last: LastTransform | null;
}

const stores = new WeakMap<Controller, StoreApi<TransformState>>();

export function transformStore(c: Controller): StoreApi<TransformState> {
  let s = stores.get(c);
  if (!s) {
    const st = (s = createStore<TransformState>()(() => ({ pivot: null, shown: null, last: null })));
    stores.set(c, st);
    // another selection puts the centre back in the middle (also when the same objects are picked again later)
    let prev = selectionKey(c.store.getState().selection);
    c.store.subscribe((app) => {
      const k = selectionKey(app.selection);
      if (k === prev) return;
      prev = k;
      if (st.getState().pivot || st.getState().shown) st.setState({ pivot: null, shown: null });
    });
  }
  return s;
}

export function useTransformState<T>(c: Controller, selector: (s: TransformState) => T): T {
  return useStore(transformStore(c), selector);
}

export const selectionKey = (selection: readonly ObjectId[]) => [...selection].sort().join(',');

/** The moved rotation centre of the current selection, or null (= the box centre). */
export function pivotOf(c: Controller, s: Pick<AppState, 'selection'> = c.store.getState()): Point | null {
  const pv = transformStore(c).getState().pivot;
  return pv && s.selection.length && pv.key === selectionKey(s.selection) ? pv.p : null;
}

export function setPivot(c: Controller, p: Point | null): void {
  transformStore(c).setState({ pivot: p ? { p, key: selectionKey(c.store.getState().selection) } : null });
}

/** Is the centre target of the current selection shown (rotate handle clicked, or the centre moved)? */
export function pivotShown(c: Controller, s: Pick<AppState, 'selection'> = c.store.getState()): boolean {
  return !!pivotOf(c, s) || (s.selection.length > 0 && transformStore(c).getState().shown === selectionKey(s.selection));
}

/** A click on the rotate handle: show / hide the centre target. */
export function togglePivotShown(c: Controller): void {
  const key = selectionKey(c.store.getState().selection);
  const st = transformStore(c);
  st.setState({ shown: st.getState().shown === key ? null : key });
}

/** Hit / draw size of the centre target (larger in large-touch mode). */
export const pivotRadiusPx = (s: Pick<AppState, 'touchMode'>) => (s.touchMode ? 13 : 8);

/** Where the rotation-centre target is (world and screen), or null when it is not shown. */
export function pivotTarget(s: Pick<AppState, 'selection' | 'bounds' | 'dragTransform'>, pivot: Point | null, shown: boolean, toScreen: (p: Point) => Point): { world: Point; screen: Point; moved: boolean } | null {
  const box = selectionBox(s);
  if (!box || (!pivot && !shown)) return null;
  const world = pivot ? (s.dragTransform ? applyAffine(s.dragTransform, pivot) : pivot) : { x: (box.min.x + box.max.x) / 2, y: (box.min.y + box.max.y) / 2 };
  return { world, screen: toScreen(world), moved: !!pivot };
}

/** After a transform of the selection: a moved centre goes along with it. */
export function carryPivot(c: Controller, m: Affine): void {
  const p = pivotOf(c);
  if (p) setPivot(c, applyAffine(m, p));
}

/** Remember a transform for "Transform again"; `ref` = the point it was anchored at (null = absolute). */
export function rememberTransform(c: Controller, m: Affine, box: Rect | null, ref: Point | null, copy: boolean): void {
  let frac: Point | null = null;
  let at = ref ?? { x: 0, y: 0 };
  if (ref && box) {
    const w = box.max.x - box.min.x;
    const h = box.max.y - box.min.y;
    frac = { x: w > 1e-9 ? (ref.x - box.min.x) / w : 0.5, y: h > 1e-9 ? (ref.y - box.min.y) / h : 0.5 };
  } else at = { x: 0, y: 0 };
  transformStore(c).setState({ last: { m, frac, ref: at, copy } });
}

/** The remembered transform for the current selection box (re-anchored), or null. */
export function againMatrix(last: LastTransform, box: Rect | null): Affine {
  if (!last.frac || !box) return last.m;
  const r = { x: box.min.x + last.frac.x * (box.max.x - box.min.x), y: box.min.y + last.frac.y * (box.max.y - box.min.y) };
  const dx = r.x - last.ref.x;
  const dy = r.y - last.ref.y;
  // the same transform, shifted with its reference point: T(δ) · m · T(−δ)
  return multiply(translation(dx, dy), multiply(last.m, translation(-dx, -dy)));
}

/** Copies of `objs` with `m` applied, sewn right after the last of them. */
export function copyCommands(objects: KObject[], objs: KObject[], m: Affine): { cmds: Command[]; ids: ObjectId[] } {
  let at = Math.max(...objs.map((o) => objects.indexOf(o))) + 1;
  const copies = objs.map((o) => ({ ...withWorldTransform(structuredClone(o), m), id: newId() }));
  return { cmds: copies.map((object) => ({ type: 'add_object', object, index: at++ })), ids: copies.map((o) => o.id) };
}

/** Commit a transform of `ids` (or a transformed copy of them, selected), remembering it. */
export async function commitTransform(c: Controller, ids: ObjectId[], m: Affine, label: string, opts: { copy: boolean; box: Rect | null; ref: Point | null }): Promise<boolean> {
  const d = c.store.getState().design;
  if (!d || !ids.length) return false;
  let ok: boolean;
  if (opts.copy) {
    const objs = d.objects.filter((o) => ids.includes(o.id));
    const plan = copyCommands(d.objects, objs, m);
    ok = await c.exec(() => c.batch(plan.cmds, label), { select: plan.ids, endPreview: true });
  } else {
    ok = await c.updateObjects(ids, (o) => withWorldTransform(o, m), label, { endPreview: true });
    if (ok) carryPivot(c, m);
  }
  if (ok) rememberTransform(c, m, opts.box, opts.ref, opts.copy);
  return ok;
}

export const canTransformAgain = (c: Controller) => (s: AppState) => s.selection.length > 0 && !!transformStore(c).getState().last;

/** Ctrl+Shift+D: repeat the last transform on the selection (another copy when it made one). */
export async function transformAgain(c: Controller): Promise<boolean> {
  const s = c.store.getState();
  const last = transformStore(c).getState().last;
  const locked = new Set(s.design?.objects.filter((o) => o.locked).map((o) => o.id));
  const ids = s.selection.filter((id) => !locked.has(id));
  if (!last || !ids.length || !s.design) return false;
  const box = selectionBox({ ...s, dragTransform: null });
  const m = againMatrix(last, box);
  const label = cmdLabel('builders.cmd.again');
  let ok: boolean;
  if (last.copy) {
    const plan = copyCommands(s.design.objects, s.design.objects.filter((o) => ids.includes(o.id)), m);
    ok = await c.exec(() => c.batch(plan.cmds, label), { select: plan.ids });
  } else {
    ok = await c.updateObjects(ids, (o) => withWorldTransform(o, m), label);
    if (ok) carryPivot(c, m);
  }
  return ok;
}
