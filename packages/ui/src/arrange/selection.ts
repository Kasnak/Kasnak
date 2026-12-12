// Selection and everyday object commands of wave K1 (ui-arrange):
//   SE-03 select same (thread / stitch type / similar size), SE-05 walk the sewing order,
//   SE-10 show all / unlock all / hide unselected, SE-13 copy / paste stitch settings,
//   SE-07 paste right after the selection, SE-08 duplicate with the remembered offset + step and
//   repeat, AR-02 make same width / height / size (the last selected object is the reference).
// Every change is one labelled batch (one undo step).

import type { Command, Design, KObject, ObjectId, Point, Rect } from '@kasnak/engine-api';
import { cmdLabel } from '../app/labels';
import { rectCenter, scaling, unionRects } from '../lib/geometry';
import { availableStitchKinds, cloneObjects, withWorldTransform } from '../lib/objects';
import type { Controller } from '../store/controller';
import type { AppState } from '../store/store';
import { copyGroupsCommand, clipboardGroups, groupChain, hasGroups, selectionUnit } from './groups';
import type { StitchSettings } from './state';

// ----- SE-07 paste after the selection ---------------------------------------------------------------

/**
 * Paste commands placed right after the (last) selected object in the sewing order instead of
 * at the end. Without a selection the commands are returned unchanged.
 */
export function placeAfterSelection(cmds: Command[], d: Design, selection: ObjectId[]): Command[] {
  if (!selection.length) return cmds;
  const sel = new Set(selection);
  let last = -1;
  d.objects.forEach((o, i) => {
    if (sel.has(o.id)) last = i;
  });
  if (last < 0) return cmds;
  let k = 0;
  return cmds.map((c) => (c.type === 'add_object' ? { ...c, index: last + 1 + k++ } : c));
}

// ----- SE-03 select same -----------------------------------------------------------------------------

export type SameKind = 'thread' | 'stitch' | 'size';

const kindOf = (o: KObject) => (o.shape.type === 'text' ? 'text' : o.stitch.type);

/** Similar size: width and height within 15 % (at least 0.5 mm) of a reference. */
function similar(a: Rect, b: Rect): boolean {
  const close = (x: number, y: number) => Math.abs(x - y) <= Math.max(0.5, 0.15 * Math.max(x, y));
  return close(a.max.x - a.min.x, b.max.x - b.min.x) && close(a.max.y - a.min.y, b.max.y - b.min.y);
}

/** Visible, unlocked objects like the selected ones. */
export function planSelectSame(s: Pick<AppState, 'design' | 'selection' | 'bounds'>, kind: SameKind): ObjectId[] {
  const d = s.design;
  if (!d || !s.selection.length) return [];
  const sel = new Set(s.selection);
  const refs = d.objects.filter((o) => sel.has(o.id));
  const pool = d.objects.filter((o) => o.visible && !o.locked);
  switch (kind) {
    case 'thread': {
      const threads = new Set(refs.map((o) => o.thread));
      return pool.filter((o) => threads.has(o.thread)).map((o) => o.id);
    }
    case 'stitch': {
      const kinds = new Set(refs.map(kindOf));
      return pool.filter((o) => kinds.has(kindOf(o))).map((o) => o.id);
    }
    case 'size': {
      const boxes = refs.map((o) => s.bounds[o.id]).filter(Boolean);
      return pool.filter((o) => sel.has(o.id) || (s.bounds[o.id] && boxes.some((b) => similar(b, s.bounds[o.id])))).map((o) => o.id);
    }
  }
}

export function selectSame(c: Controller, kind: SameKind): void {
  const ids = planSelectSame(c.store.getState(), kind);
  if (!ids.length) return;
  c.select(ids, { exact: true });
  c.toast('info', c.t('arr.select.sameDone', { count: ids.length }));
}

// ----- SE-05 walk the sewing order -------------------------------------------------------------------

/** Next / previous visible object in sewing order from the selection; `extend` adds it. */
export function planWalk(d: Design, selection: ObjectId[], dir: 1 | -1, extend: boolean): ObjectId[] | null {
  const objs = d.objects;
  if (!objs.length) return null;
  const sel = new Set(selection);
  let from = dir > 0 ? -1 : objs.length;
  objs.forEach((o, i) => {
    if (sel.has(o.id)) from = dir > 0 ? Math.max(from, i) : from === objs.length ? i : Math.min(from, i);
  });
  for (let i = from + dir; i >= 0 && i < objs.length; i += dir) {
    if (!objs[i].visible || sel.has(objs[i].id)) continue;
    return extend ? [...selection, objs[i].id] : [objs[i].id];
  }
  return null;
}

/** Tab / Shift+Tab on the canvas (SE-05): select the next / previous object in sewing order. */
export function walkSelection(c: Controller, dir: 1 | -1, extend = false): boolean {
  const s = c.store.getState();
  if (!s.design) return false;
  const next = planWalk(s.design, s.selection, dir, extend);
  if (!next) return false;
  c.select(next, { exact: true });
  return true;
}

// ----- SE-10 show / unlock / hide in bulk ------------------------------------------------------------

export function showAll(c: Controller): Promise<boolean> {
  const d = c.store.getState().design;
  const ids = d?.objects.filter((o) => !o.visible).map((o) => o.id) ?? [];
  return ids.length ? c.updateObjects(ids, (o) => ({ ...o, visible: true }), cmdLabel('arr.cmd.showAll')) : Promise.resolve(false);
}

export function unlockAll(c: Controller): Promise<boolean> {
  const d = c.store.getState().design;
  const ids = d?.objects.filter((o) => o.locked).map((o) => o.id) ?? [];
  return ids.length ? c.updateObjects(ids, (o) => ({ ...o, locked: false }), cmdLabel('arr.cmd.unlockAll')) : Promise.resolve(false);
}

export function hideUnselected(c: Controller): Promise<boolean> {
  const s = c.store.getState();
  const sel = new Set(s.selection);
  const ids = s.design?.objects.filter((o) => o.visible && !sel.has(o.id)).map((o) => o.id) ?? [];
  return ids.length ? c.updateObjects(ids, (o) => ({ ...o, visible: false }), cmdLabel('arr.cmd.hideUnselected')) : Promise.resolve(false);
}

// ----- SE-13 stitch settings ------------------------------------------------------------------------

export function stitchSettingsOf(o: KObject): StitchSettings {
  const out: StitchSettings = { stitch: structuredClone(o.stitch), underlay: structuredClone(o.underlay), locks: structuredClone(o.locks) };
  if (o.remove_overlaps !== undefined) out.remove_overlaps = o.remove_overlaps;
  if (o.skip_hidden_edge_run !== undefined) out.skip_hidden_edge_run = o.skip_hidden_edge_run;
  if (o.connector !== undefined) out.connector = o.connector;
  return out;
}

/** Can `o` take these settings (its shape allows the stitch type)? */
export function acceptsSettings(o: KObject, st: StitchSettings): boolean {
  if (o.locked) return false;
  if (o.shape.type === 'text') return o.stitch.type === st.stitch.type;
  return availableStitchKinds(o, true).includes(st.stitch.type);
}

/** `o` with the copied stitch type, parameters, underlay, lock stitches and connection. */
export function applySettings(o: KObject, st: StitchSettings): KObject {
  const out: KObject = { ...o, stitch: structuredClone(st.stitch), underlay: structuredClone(st.underlay), locks: structuredClone(st.locks) };
  if (st.remove_overlaps !== undefined) out.remove_overlaps = st.remove_overlaps;
  else delete out.remove_overlaps;
  if (st.skip_hidden_edge_run !== undefined) out.skip_hidden_edge_run = st.skip_hidden_edge_run;
  else delete out.skip_hidden_edge_run;
  if (st.connector !== undefined) out.connector = st.connector;
  else delete out.connector;
  return out;
}

/** Ctrl+Alt+C: copy the stitch settings of the selected object (the last one clicked). */
export function copyStitchSettings(c: Controller): boolean {
  const s = c.store.getState();
  const id = s.selection[s.selection.length - 1];
  const o = s.design?.objects.find((x) => x.id === id);
  if (!o) return false;
  c.store.setState({ arrangeUi: { ...s.arrangeUi, stitchClipboard: stitchSettingsOf(o) } });
  c.toast('success', c.t('arr.settings.copied', { type: c.t(`stitch.${o.stitch.type}`) }));
  return true;
}

/** Ctrl+Alt+V: give the selected objects the copied stitch settings (one undo step). */
export async function pasteStitchSettings(c: Controller): Promise<boolean> {
  const s = c.store.getState();
  const st = s.arrangeUi.stitchClipboard;
  if (!st || !s.design) return false;
  const targets = s.design.objects.filter((o) => s.selection.includes(o.id));
  const ok = targets.filter((o) => acceptsSettings(o, st));
  const skipped = targets.length - ok.length;
  const done = ok.length ? await c.updateObjects(ok.map((o) => o.id), (o) => (acceptsSettings(o, st) ? applySettings(o, st) : o), cmdLabel('arr.cmd.pasteSettings')) : false;
  if (skipped) c.toast('info', c.t('arr.settings.skipped', { count: skipped }));
  return done;
}

// ----- SE-08 duplicate, step and repeat ---------------------------------------------------------------

/** First duplicate offset (mm), like the duplicate before K1. */
export const DUPLICATE_OFFSET: Point = { x: 3, y: 3 };

const sameSet = (a: ObjectId[], b: ObjectId[]) => a.length === b.length && a.every((id) => b.includes(id));

/**
 * The offset of the next duplicate: when the selection is the previous duplicate, the distance
 * it now has from its originals (the user may have moved it) — "transform again"; else 3 mm.
 */
export function nextDuplicateOffset(s: Pick<AppState, 'selection' | 'bounds' | 'arrangeDoc'>): Point {
  const last = s.arrangeDoc.lastDuplicate;
  if (!last || !sameSet(last.ids, s.selection)) return DUPLICATE_OFFSET;
  const now = unionRects(last.ids.map((id) => s.bounds[id]).filter(Boolean));
  const src = unionRects(last.sourceIds.map((id) => s.bounds[id]).filter(Boolean));
  if (!now || !src) return last.offset;
  const a = rectCenter(now);
  const b = rectCenter(src);
  // Rounded to 0.1 µm so float noise from the bounds never creeps into transforms.
  const r = (v: number) => Math.round(v * 1e4) / 1e4 + 0;
  const off = { x: r(a.x - b.x), y: r(a.y - b.y) };
  return Math.hypot(off.x, off.y) > 1e-6 ? off : last.offset;
}

/** Commands adding `count` copies of `objs` (each `offset` further), right after them, groups copied. */
function repeatCommands(d: Design, objs: KObject[], offset: Point, count: number): { cmds: Command[]; ids: ObjectId[][] } {
  const order = new Map(d.objects.map((o, i) => [o.id, i]));
  let at = Math.max(...objs.map((o) => order.get(o.id) ?? -1)) + 1;
  const groups = hasGroups(d) ? clipboardGroups(d, objs.map((o) => o.id)) : [];
  const cmds: Command[] = [];
  const ids: ObjectId[][] = [];
  let design = d;
  for (let k = 1; k <= count; k++) {
    const copies = cloneObjects(objs, offset.x * k, offset.y * k);
    for (const object of copies) cmds.push({ type: 'add_object', object, index: at++ });
    const g = copyGroupsCommand(design, groups, objs.map((o) => o.id), copies.map((o) => o.id));
    if (g && g.type === 'set_groups') {
      cmds.push(g);
      design = { ...design, groups: g.groups };
    }
    ids.push(copies.map((o) => o.id));
  }
  return { cmds, ids };
}

/** Ctrl+D (SE-08): duplicate the selection; repeating it repeats the last offset. One undo step. */
export async function duplicateSelection(c: Controller): Promise<boolean> {
  const s = c.store.getState();
  const d = s.design;
  if (!d || !s.selection.length) return false;
  const objs = d.objects.filter((o) => s.selection.includes(o.id));
  const offset = nextDuplicateOffset(s);
  const { cmds, ids } = repeatCommands(d, objs, offset, 1);
  const ok = await c.exec(() => c.batch(cmds, cmdLabel('cmd.duplicate')), { select: ids[0] });
  if (ok) c.store.setState({ arrangeDoc: { ...c.store.getState().arrangeDoc, lastDuplicate: { sourceIds: objs.map((o) => o.id), ids: ids[0], offset } } });
  return ok;
}

/** Step and repeat: `count` copies, each `offset` further. One undo step; the last copy is selected. */
export async function stepAndRepeat(c: Controller, ids: ObjectId[], count: number, offset: Point): Promise<boolean> {
  const d = c.store.getState().design;
  if (!d || count < 1) return false;
  const objs = d.objects.filter((o) => ids.includes(o.id));
  if (!objs.length) return false;
  const plan = repeatCommands(d, objs, offset, Math.min(200, Math.round(count)));
  const last = plan.ids[plan.ids.length - 1];
  const ok = await c.exec(() => c.batch(plan.cmds, cmdLabel('arr.cmd.stepRepeat', { count: plan.ids.length })), { select: last });
  if (ok) {
    const prev = plan.ids.length > 1 ? plan.ids[plan.ids.length - 2] : objs.map((o) => o.id);
    c.store.setState({ arrangeDoc: { ...c.store.getState().arrangeDoc, lastDuplicate: { sourceIds: prev, ids: last, offset } } });
  }
  return ok;
}

/** Preview of step and repeat (live while the numbers change). */
export function stepAndRepeatCommand(d: Design, ids: ObjectId[], count: number, offset: Point): Command | null {
  const objs = d.objects.filter((o) => ids.includes(o.id));
  if (!objs.length || count < 1) return null;
  return { type: 'batch', commands: repeatCommands(d, objs, offset, Math.min(200, Math.round(count))).cmds, label: '' };
}

// ----- AR-02 make same width / height / size ---------------------------------------------------------

export type SameSize = 'width' | 'height' | 'size';

/**
 * Scale every selected unit (a group as a whole) about its own centre so its box matches the
 * reference unit's — the one holding the object selected last. Locked objects stay.
 */
export function planSameSize(s: Pick<AppState, 'design' | 'selection' | 'bounds' | 'arrangeDoc'>, which: SameSize): Map<ObjectId, ReturnType<typeof scaling>> | null {
  const d = s.design;
  if (!d || s.selection.length < 2) return null;
  const locked = new Set(d.objects.filter((o) => o.locked).map((o) => o.id));
  const units: ObjectId[][] = [];
  const seen = new Set<ObjectId>();
  for (const id of s.selection) {
    if (seen.has(id)) continue;
    const grouped = hasGroups(d) && groupChain(d, id).length > 0;
    const unit = grouped ? selectionUnit(d, id, s.arrangeDoc.enteredGroup).ids.filter((x) => s.selection.includes(x)) : [id];
    unit.forEach((x) => seen.add(x));
    units.push(unit);
  }
  if (units.length < 2) return null;
  const box = (ids: ObjectId[]) => unionRects(ids.map((id) => s.bounds[id]).filter(Boolean));
  const lastId = s.selection[s.selection.length - 1];
  const ref = units.find((u) => u.includes(lastId)) ?? units[units.length - 1];
  const rb = box(ref);
  if (!rb) return null;
  const rw = rb.max.x - rb.min.x;
  const rh = rb.max.y - rb.min.y;
  const out = new Map<ObjectId, ReturnType<typeof scaling>>();
  for (const u of units) {
    if (u === ref) continue;
    const b = box(u);
    if (!b) continue;
    const w = b.max.x - b.min.x;
    const h = b.max.y - b.min.y;
    const sx = which !== 'height' && w > 1e-6 && rw > 1e-6 ? rw / w : 1;
    const sy = which !== 'width' && h > 1e-6 && rh > 1e-6 ? rh / h : 1;
    if (Math.abs(sx - 1) < 1e-9 && Math.abs(sy - 1) < 1e-9) continue;
    const m = scaling(sx, sy, rectCenter(b));
    for (const id of u) if (!locked.has(id)) out.set(id, m);
  }
  return out;
}

export function makeSameSize(c: Controller, which: SameSize): Promise<boolean> {
  const plan = planSameSize(c.store.getState(), which);
  if (!plan || !plan.size) return Promise.resolve(false);
  const label = which === 'width' ? 'arr.cmd.sameWidth' : which === 'height' ? 'arr.cmd.sameHeight' : 'arr.cmd.sameSize';
  return c.updateObjects([...plan.keys()], (o) => withWorldTransform(o, plan.get(o.id)!), cmdLabel(label));
}
