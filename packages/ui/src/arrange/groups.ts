// AR-08 groups (D-43). Groups are a design-level list of named groups holding object ids, nested
// through `parent`; an object is in at most one group and groups never change the sewing order.
//
// Selection rule: a click on a grouped object selects the whole (top-level) group — unless the
// group was "entered" with a double-click, then its direct children are clicked one by one (a
// child group still as a whole). Everything is computed from one index per design (built once,
// O(objects + groups)), so selection stays instant on large designs.

import { newId, type Command, type Design, type Group, type GroupId, type ObjectId } from '@kasnak/engine-api';
import type { Controller } from '../store/controller';
import type { AppState } from '../store/store';
import { cmdLabel } from '../app/labels';

interface GroupIndex {
  byId: Map<GroupId, Group>;
  /** Group directly holding an object. */
  ofObject: Map<ObjectId, Group>;
  /** Child groups by parent id ('' = top level). */
  children: Map<string, Group[]>;
  /** Sewing-order index of every object. */
  order: Map<ObjectId, number>;
  /** Objects of a group and its sub-groups, in sewing order (filled lazily). */
  subtree: Map<GroupId, ObjectId[]>;
}

const INDEX = new WeakMap<Design, GroupIndex>();

const parentOf = (g: Group): GroupId | null => g.parent ?? null;

function index(d: Design): GroupIndex {
  let ix = INDEX.get(d);
  if (ix) return ix;
  const byId = new Map<GroupId, Group>();
  const ofObject = new Map<ObjectId, Group>();
  const children = new Map<string, Group[]>();
  for (const g of d.groups ?? []) byId.set(g.id, g);
  for (const g of d.groups ?? []) {
    for (const m of g.members) if (!ofObject.has(m)) ofObject.set(m, g);
    const p = parentOf(g);
    const k = p && byId.has(p) ? p : '';
    const list = children.get(k);
    if (list) list.push(g);
    else children.set(k, [g]);
  }
  const order = new Map(d.objects.map((o, i) => [o.id, i]));
  ix = { byId, ofObject, children, order, subtree: new Map() };
  INDEX.set(d, ix);
  return ix;
}

export function hasGroups(d: Design | null | undefined): boolean {
  return !!d?.groups?.length;
}

export function groupById(d: Design, id: GroupId): Group | undefined {
  return index(d).byId.get(id);
}

/** The group directly holding `id`. */
export function groupOf(d: Design, id: ObjectId): Group | undefined {
  return index(d).ofObject.get(id);
}

/** Groups around an object, innermost first (cycle-safe). */
export function groupChain(d: Design, id: ObjectId): Group[] {
  const ix = index(d);
  const out: Group[] = [];
  let g = ix.ofObject.get(id);
  while (g && !out.includes(g)) {
    out.push(g);
    const p = parentOf(g);
    g = p ? ix.byId.get(p) : undefined;
  }
  return out;
}

/** Child groups of a group (null = top level). */
export function childGroups(d: Design, parent: GroupId | null): Group[] {
  return index(d).children.get(parent ?? '') ?? [];
}

/** Every object in a group and its sub-groups, in sewing order. */
export function groupObjects(d: Design, gid: GroupId): ObjectId[] {
  const ix = index(d);
  const cached = ix.subtree.get(gid);
  if (cached) return cached;
  const seen = new Set<GroupId>();
  const ids: ObjectId[] = [];
  const walk = (id: GroupId) => {
    if (seen.has(id)) return;
    seen.add(id);
    const g = ix.byId.get(id);
    if (!g) return;
    for (const m of g.members) if (ix.order.has(m)) ids.push(m);
    for (const c of ix.children.get(id) ?? []) walk(c.id);
  };
  walk(gid);
  ids.sort((a, b) => ix.order.get(a)! - ix.order.get(b)!);
  ix.subtree.set(gid, ids);
  return ids;
}

/** Deepest nesting of the design's groups (0 = no groups, 1 = flat groups). */
export function groupDepth(d: Design | null | undefined): number {
  if (!d || !hasGroups(d)) return 0;
  const ix = index(d);
  let max = 0;
  for (const g of d.groups ?? []) {
    let n = 1;
    let p = parentOf(g);
    const seen = new Set<GroupId>([g.id]);
    while (p && ix.byId.has(p) && !seen.has(p)) {
      seen.add(p);
      n++;
      p = parentOf(ix.byId.get(p)!);
    }
    max = Math.max(max, n);
  }
  return max;
}

/** Is the object inside group `gid` (directly or in a sub-group)? */
export function isInGroup(d: Design, id: ObjectId, gid: GroupId): boolean {
  return groupChain(d, id).some((g) => g.id === gid);
}

/**
 * What a click on `id` selects at `level` (the entered group, or null = top level): the child
 * group of that level that contains it (with all its objects), else the object itself.
 */
export function selectionUnit(d: Design, id: ObjectId, level: GroupId | null): { group: Group | null; ids: ObjectId[] } {
  const chain = groupChain(d, id);
  if (!chain.length) return { group: null, ids: [id] };
  let unit: Group | undefined;
  if (level) {
    const at = chain.findIndex((g) => g.id === level);
    if (at === 0) return { group: null, ids: [id] };
    unit = at > 0 ? chain[at - 1] : chain[chain.length - 1];
  } else unit = chain[chain.length - 1];
  return { group: unit, ids: groupObjects(d, unit.id) };
}

/** `ids` widened to whole selection units (request order kept, members in sewing order). */
export function expandToUnits(d: Design, ids: ObjectId[], level: GroupId | null): ObjectId[] {
  if (!hasGroups(d)) return ids;
  const out: ObjectId[] = [];
  const seen = new Set<ObjectId>();
  for (const id of ids) {
    if (seen.has(id)) continue;
    for (const x of selectionUnit(d, id, level).ids) {
      if (!seen.has(x)) {
        seen.add(x);
        out.push(x);
      }
    }
  }
  return out;
}

/** The level a selection lives on: the entered group when every selected object is inside it. */
function levelOf(d: Design, selection: ObjectId[], entered: GroupId | null): GroupId | null {
  if (entered && groupById(d, entered) && selection.every((id) => isInGroup(d, id, entered))) return entered;
  return null;
}

interface Unit {
  group: Group | null;
  id: ObjectId | null;
}

/**
 * Units of a selection at `level`: a child group of that level whose objects are all selected
 * counts as one unit; any other object is its own unit (it leaves its group when regrouped).
 */
function unitsOf(d: Design, selection: ObjectId[], level: GroupId | null): Unit[] {
  const sel = new Set(selection);
  const units: Unit[] = [];
  const doneGroups = new Set<GroupId>();
  const ix = index(d);
  const ordered = [...sel].filter((id) => ix.order.has(id)).sort((a, b) => ix.order.get(a)! - ix.order.get(b)!);
  const full = new Map<GroupId, boolean>();
  const isFull = (g: Group) => {
    let v = full.get(g.id);
    if (v === undefined) full.set(g.id, (v = groupObjects(d, g.id).every((x) => sel.has(x))));
    return v;
  };
  for (const id of ordered) {
    const chain = groupChain(d, id);
    const at = level ? chain.findIndex((g) => g.id === level) : chain.length;
    // Candidate: the outermost group below `level` whose objects are all selected.
    let unit: Group | null = null;
    for (let k = (at < 0 ? chain.length : at) - 1; k >= 0; k--) {
      if (isFull(chain[k])) {
        unit = chain[k];
        break;
      }
    }
    if (unit) {
      if (!doneGroups.has(unit.id)) {
        doneGroups.add(unit.id);
        units.push({ group: unit, id: null });
      }
    } else units.push({ group: null, id });
  }
  // The outermost fully selected group is taken first, so nested unit groups never repeat.
  return units;
}

/** Next free "Group N" name. */
export function nextGroupName(d: Design, base: string): string {
  const names = new Set((d.groups ?? []).map((g) => g.name));
  for (let i = 1; i < 10000; i++) if (!names.has(`${base} ${i}`)) return `${base} ${i}`;
  return base;
}

/** Groups after grouping `selection` (Ctrl+G); null when there is nothing to group. */
export function planGroup(d: Design, selection: ObjectId[], entered: GroupId | null, name: string): { groups: Group[]; group: Group } | null {
  if (!selection.length) return null;
  const level = levelOf(d, selection, entered);
  const units = unitsOf(d, selection, level);
  if (!units.length || (units.length === 1 && units[0].group)) return null;
  const groups = structuredClone(d.groups ?? []);
  const byId = new Map(groups.map((g) => [g.id, g]));
  const group: Group = { id: newId(), name, parent: level, members: [], collapsed: false };
  const loose = new Set(units.filter((u) => u.id).map((u) => u.id!));
  for (const g of groups) if (g.members.some((m) => loose.has(m))) g.members = g.members.filter((m) => !loose.has(m));
  const order = index(d).order;
  group.members = [...loose].sort((a, b) => order.get(a)! - order.get(b)!);
  for (const u of units) if (u.group) byId.get(u.group.id)!.parent = group.id;
  groups.push(group);
  return { groups, group };
}

/** Groups after ungrouping the selected groups (Ctrl+Shift+G); null when none is selected. */
export function planUngroup(d: Design, selection: ObjectId[], entered: GroupId | null): Group[] | null {
  if (!selection.length || !hasGroups(d)) return null;
  const level = levelOf(d, selection, entered);
  let targets = unitsOf(d, selection, level)
    .map((u) => u.group)
    .filter((g): g is Group => !!g);
  // Everything inside the entered group is selected: ungroup the entered group itself.
  if (!targets.length && level && groupObjects(d, level).every((id) => selection.includes(id))) targets = [groupById(d, level)!];
  if (!targets.length) return null;
  let groups = structuredClone(d.groups ?? []);
  for (const t of targets) {
    const target = groups.find((g) => g.id === t.id);
    if (!target) continue;
    const parent = parentOf(target);
    const up = parent ? groups.find((g) => g.id === parent) : undefined;
    if (up) up.members = [...up.members, ...target.members];
    for (const g of groups) if (parentOf(g) === target.id) g.parent = parent;
    groups = groups.filter((g) => g.id !== target.id);
  }
  return groups;
}

/**
 * Groups of copied objects (clipboard, D-39): only the groups that hold copied objects, with
 * members restricted to them; parents that were not copied are dropped.
 */
export function clipboardGroups(d: Design, ids: ObjectId[]): Group[] {
  if (!hasGroups(d)) return [];
  const copied = new Set(ids);
  const keep = new Set<GroupId>();
  for (const id of ids) for (const g of groupChain(d, id)) keep.add(g.id);
  return (d.groups ?? [])
    .filter((g) => keep.has(g.id))
    .map((g) => ({ ...structuredClone(g), members: g.members.filter((m) => copied.has(m)), parent: g.parent && keep.has(g.parent) ? g.parent : null }));
}

/** Groups with new ids for pasted / duplicated objects (`idMap`: old object id → new id). */
export function remapGroups(groups: Group[], idMap: Map<ObjectId, ObjectId>): Group[] {
  const gid = new Map(groups.map((g) => [g.id, newId()]));
  return groups
    .map((g) => ({
      ...structuredClone(g),
      id: gid.get(g.id)!,
      parent: g.parent ? (gid.get(g.parent) ?? null) : null,
      members: g.members.map((m) => idMap.get(m)).filter((m): m is ObjectId => !!m),
    }))
    .filter((g) => g.members.length > 0 || groups.some((c) => c.parent === g.id));
}

/** `set_groups` adding copies of `groups` for objects copied as `copies` (same order as `originals`). */
export function copyGroupsCommand(d: Design, groups: Group[] | undefined, originals: ObjectId[], copies: ObjectId[]): Command | null {
  if (!groups?.length) return null;
  const map = new Map(originals.map((id, i) => [id, copies[i]]));
  const fresh = remapGroups(groups, map);
  return fresh.length ? { type: 'set_groups', groups: [...structuredClone(d.groups ?? []), ...fresh] } : null;
}

/** `set_groups` putting `newIds` into the group that holds `like` (break apart, fill hole…). */
export function joinGroupCommand(d: Design, like: ObjectId, newIds: ObjectId[]): Command | null {
  const g = groupOf(d, like);
  if (!g || !newIds.length) return null;
  const groups = structuredClone(d.groups ?? []);
  const target = groups.find((x) => x.id === g.id)!;
  target.members = [...target.members, ...newIds];
  return { type: 'set_groups', groups };
}

// ----- controller glue ------------------------------------------------------------------------------

export function patchDoc(c: Controller, patch: Partial<AppState['arrangeDoc']>): void {
  const s = c.store.getState();
  c.store.setState({ arrangeDoc: { ...s.arrangeDoc, ...patch } });
}

/**
 * The selection a request becomes (called by `Controller.select`): whole groups unless `exact`
 * or inside the entered group; "sew in click order" collects the clicked objects instead.
 */
export function arrangeSelect(c: Controller, ids: ObjectId[], exact: boolean): ObjectId[] {
  const s = c.store.getState();
  const d = s.design;
  const doc = s.arrangeDoc;
  if (doc.clickOrder && !exact) {
    // SQ-03: every click adds the clicked object (or its group) after the ones clicked before.
    const list = doc.clickOrder;
    const units = d ? expandToUnits(d, ids, doc.enteredGroup) : ids;
    const added = units.filter((id) => !list.includes(id));
    const next = added.length ? [...list, ...added] : list;
    if (next !== list) patchDoc(c, { clickOrder: next });
    return next;
  }
  if (!d || !hasGroups(d)) {
    if (doc.enteredGroup) patchDoc(c, { enteredGroup: null });
    return ids;
  }
  let entered = doc.enteredGroup && groupById(d, doc.enteredGroup) ? doc.enteredGroup : null;
  // Selecting anything outside the entered group leaves it.
  if (entered && !exact && !ids.some((id) => isInGroup(d, id, entered!))) entered = null;
  if (entered !== doc.enteredGroup) patchDoc(c, { enteredGroup: entered });
  return exact ? ids : expandToUnits(d, ids, entered);
}

/** The ids a toggle (Shift+click) of `id` adds or removes. */
export function toggleUnit(c: Controller, id: ObjectId): ObjectId[] {
  const s = c.store.getState();
  const d = s.design;
  if (!d || !hasGroups(d) || s.arrangeDoc.clickOrder) return [id];
  return selectionUnit(d, id, s.arrangeDoc.enteredGroup).ids;
}

/**
 * Double-click on a grouped object (select tool): enter its group and select just that object
 * (or the sub-group it is in). Returns false when there is no group to enter, so the caller
 * carries on (Reshape, text editing).
 */
export function enterGroupAt(c: Controller, id: ObjectId): boolean {
  const s = c.store.getState();
  const d = s.design;
  if (!d || !hasGroups(d)) return false;
  const chain = groupChain(d, id);
  if (!chain.length) return false;
  const entered = s.arrangeDoc.enteredGroup;
  const at = entered ? chain.findIndex((g) => g.id === entered) : chain.length;
  // Already at the object's own level: nothing to enter.
  if (at === 0) return false;
  const next = chain[(at < 0 ? chain.length : at) - 1];
  patchDoc(c, { enteredGroup: next.id });
  c.select(selectionUnit(d, id, next.id).ids, { exact: true });
  return true;
}

/** Leave the entered group (Esc on the canvas chip). */
export function exitGroup(c: Controller): void {
  const s = c.store.getState();
  const d = s.design;
  const g = d && s.arrangeDoc.enteredGroup ? groupById(d, s.arrangeDoc.enteredGroup) : undefined;
  patchDoc(c, { enteredGroup: g ? parentOf(g) : null });
  if (g && d) c.select(groupObjects(d, g.id), { exact: true });
}

/** Ctrl+G: group the selection (one undo step); the new group is selected. */
export function groupSelection(c: Controller): Promise<boolean> {
  const sel = c.store.getState().selection;
  if (!sel.length) return Promise.resolve(false);
  return c.exec((d) => {
    const plan = planGroup(d, c.store.getState().selection, c.store.getState().arrangeDoc.enteredGroup, nextGroupName(d, c.t('arr.groups.defaultName')));
    return plan ? c.batch([{ type: 'set_groups', groups: plan.groups }], cmdLabel('arr.cmd.group')) : null;
  });
}

/** Ctrl+Shift+G: ungroup the selected groups (one undo step); the objects stay selected. */
export async function ungroupSelection(c: Controller): Promise<boolean> {
  const ok = await c.exec((d) => {
    const s = c.store.getState();
    const groups = planUngroup(d, s.selection, s.arrangeDoc.enteredGroup);
    return groups ? c.batch([{ type: 'set_groups', groups }], cmdLabel('arr.cmd.ungroup')) : null;
  });
  if (!ok) c.toast('info', c.t('arr.groups.nothingToUngroup'));
  return ok;
}

/** Can the selection be grouped / ungrouped (menus, palette)? */
export function canGroup(s: { design: Design | null; selection: ObjectId[]; arrangeDoc: { enteredGroup: GroupId | null } }): boolean {
  if (!s.design || !s.selection.length) return false;
  const level = levelOf(s.design, s.selection, s.arrangeDoc.enteredGroup);
  const units = unitsOf(s.design, s.selection, level);
  return units.length > 1 || (units.length === 1 && !units[0].group);
}

export function canUngroup(s: { design: Design | null; selection: ObjectId[]; arrangeDoc: { enteredGroup: GroupId | null } }): boolean {
  return !!s.design && hasGroups(s.design) && s.selection.length > 0 && planUngroup(s.design, s.selection, s.arrangeDoc.enteredGroup) !== null;
}

function patchGroup(c: Controller, gid: GroupId, patch: Partial<Group>, label: string): Promise<boolean> {
  return c.exec((d) => {
    const groups = structuredClone(d.groups ?? []);
    const g = groups.find((x) => x.id === gid);
    if (!g) return null;
    const next = { ...g, ...patch };
    if (JSON.stringify(next) === JSON.stringify(g)) return null;
    Object.assign(g, patch);
    return c.batch([{ type: 'set_groups', groups }], label);
  });
}

export function renameGroup(c: Controller, gid: GroupId, name: string): Promise<boolean> {
  const n = name.trim();
  return n ? patchGroup(c, gid, { name: n }, cmdLabel('arr.cmd.renameGroup')) : Promise.resolve(false);
}

/** Collapse / expand a group row in the sewing order (saved in the design, D-43). */
export function setGroupCollapsed(c: Controller, gid: GroupId, collapsed: boolean): Promise<boolean> {
  return patchGroup(c, gid, { collapsed }, cmdLabel(collapsed ? 'arr.cmd.collapseGroup' : 'arr.cmd.expandGroup'));
}

/** Hide / lock a group: applied to all its objects as one batch. */
export function toggleGroupFlag(c: Controller, gid: GroupId, field: 'visible' | 'locked'): Promise<boolean> {
  const d = c.store.getState().design;
  if (!d) return Promise.resolve(false);
  const ids = groupObjects(d, gid);
  const objs = d.objects.filter((o) => ids.includes(o.id));
  const value = field === 'visible' ? !objs.every((o) => o.visible) : !objs.every((o) => o.locked);
  return c.updateObjects(ids, (o) => ({ ...o, [field]: value }), cmdLabel(field === 'visible' ? 'arr.cmd.groupVisibility' : 'arr.cmd.groupLock'));
}

/** Select a whole group from the sewing order (exact, no further widening). */
export function selectGroup(c: Controller, gid: GroupId, add = false): void {
  const d = c.store.getState().design;
  if (!d) return;
  const ids = groupObjects(d, gid);
  const cur = c.store.getState().selection;
  const g = groupById(d, gid);
  patchDoc(c, { enteredGroup: g ? parentOf(g) : null });
  c.select(add ? [...cur, ...ids.filter((id) => !cur.includes(id))] : ids, { exact: true });
}
