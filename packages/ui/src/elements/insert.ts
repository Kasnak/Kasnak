// Inserting elements (LB-07): built-in and user elements become ordinary objects of the design —
// threads merged into the palette (identical threads reused), one group named after the element,
// one undo step, selected afterwards. Placement: centred on a point (view centre, drop point, key).

import { ELEMENTS, localThreadName, type ElementCategory, type ElementDef, type LocalizedName, type MonogramLayoutId } from '@kasnak/elements';
import { newId, type Command, type Design, type Group, type KObject, type Point, type Thread } from '@kasnak/engine-api';
import type { TFunction } from 'i18next';
import type { Controller } from '../store/controller';
import { cmdLabel } from '../app/labels';
import { pasteCommands } from '../lib/clipboard';
import { translation } from '../lib/geometry';
import { withWorldTransform } from '../lib/objects';
import { remapGroups } from '../arrange/groups';
import { elementsStore, type UserElement } from './state';

/** One library entry, built-in or the user's own. */
export interface ElementItem {
  id: string;
  name: LocalizedName;
  category: ElementCategory | 'mine';
  tags: string[];
  threads: Thread[];
  objects: KObject[];
  groups: Group[];
  size: { width: number; height: number };
  frame?: string;
  layout?: MonogramLayoutId;
  mine: boolean;
}

export function builtinItem(el: ElementDef): ElementItem {
  return {
    id: el.id,
    name: el.name,
    category: el.category,
    tags: el.tags,
    threads: el.threads,
    objects: el.objects,
    groups: [],
    size: el.size,
    frame: el.frame,
    layout: el.layout,
    mine: false,
  };
}

export function userItem(u: UserElement): ElementItem {
  return { id: u.id, name: { en: u.name, tr: u.name }, category: 'mine', tags: u.tags, threads: u.threads, objects: u.objects, groups: u.groups, size: u.size, mine: true };
}

export const BUILTIN_ITEMS: ElementItem[] = ELEMENTS.map(builtinItem);

const itemCache = new WeakMap<UserElement[], ElementItem[]>();

/** Built-in items followed by the user's elements (stable per list). */
export function allItems(mine: UserElement[]): ElementItem[] {
  let list = itemCache.get(mine);
  if (!list) {
    list = [...BUILTIN_ITEMS, ...mine.map(userItem)];
    itemCache.set(mine, list);
  }
  return list;
}

export function findItem(c: Controller, id: string): ElementItem | undefined {
  return allItems(elementsStore(c).getState().mine).find((x) => x.id === id);
}

export const itemName = (item: ElementItem, lang: string): string => (lang === 'tr' ? item.name.tr : item.name.en);

export interface InsertOptions {
  /** Centre of the inserted element (design mm). */
  at: Point;
  /** Palette index every object gets (one colour), or null for the element's own threads. */
  thread: number | null;
  lang: 'en' | 'tr';
  t: TFunction;
}

/**
 * Commands that add `item` to `d`: palette merge, objects (fresh ids, moved to `at`, localised part
 * names for built-ins) and its group(s). Pure.
 */
export function insertCommands(d: Design, item: ElementItem, o: InsertOptions): { commands: Command[]; ids: string[] } {
  const idMap = new Map<string, string>();
  const objects = item.objects.map((src) => {
    const copy: KObject = { ...structuredClone(src), id: newId() };
    idMap.set(src.id, copy.id);
    if (!item.mine) copy.name = o.t(`elements.parts.${src.name}`, { defaultValue: src.name });
    return withWorldTransform(copy, translation(o.at.x, o.at.y));
  });
  let commands: Command[];
  if (o.thread !== null) {
    const thread = Math.max(0, Math.min(o.thread, d.palette.length - 1));
    commands = objects.map((obj) => ({ type: 'add_object', object: { ...obj, thread }, index: null }));
  } else {
    const threads = item.mine ? item.threads : item.threads.map((t) => ({ ...t, name: localThreadName(t, o.lang) }));
    commands = pasteCommands(d, threads, objects);
  }
  if (objects.length > 1) {
    const copied = remapGroups(item.groups, idMap);
    const inCopied = new Set(copied.flatMap((g) => g.members));
    const top: Group = { id: newId(), name: itemName(item, o.lang), parent: null, members: objects.map((x) => x.id).filter((id) => !inCopied.has(id)) };
    for (const g of copied) if (!g.parent) g.parent = top.id;
    commands.push({ type: 'set_groups', groups: [...structuredClone(d.groups ?? []), top, ...copied] });
  }
  return { commands, ids: objects.map((x) => x.id) };
}

/** Insert an element as one undo step "Insert <name>", centred on `at` (default: the view centre). */
export async function insertItem(c: Controller, item: ElementItem, at?: Point | null): Promise<string[] | null> {
  if (!item.objects.length) return null;
  const s = c.store.getState();
  const st = elementsStore(c).getState();
  const lang = s.language === 'tr' ? 'tr' : 'en';
  const centre = at ?? { x: s.view.centerX, y: s.view.centerY };
  // filled while the command is built (the queue may run it later); the controller selects them
  const ids: string[] = [];
  const ok = await c.exec(
    (d) => {
      const plan = insertCommands(d, item, { at: centre, thread: st.mono ? s.activeThread : null, lang, t: c.t });
      ids.push(...plan.ids);
      return c.batch(plan.commands, cmdLabel('elements.cmd.insert', { name: itemName(item, lang) }));
    },
    { select: ids },
  );
  return ok ? ids : null;
}
