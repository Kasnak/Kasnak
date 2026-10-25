// "My elements" (LB-07): save the selection as a reusable element (objects centred, only the threads
// they use, their groups), rename, delete with undo; and the key assignments (LB-08).

import { newId, type Design, type Rect } from '@kasnak/engine-api';
import type { Controller } from '../store/controller';
import { makeClipboard } from '../lib/clipboard';
import { rectCenter } from '../lib/geometry';
import { withWorldTransform } from '../lib/objects';
import { translation } from '../lib/geometry';
import { clipboardGroups, remapGroups } from '../arrange/groups';
import { MAX_ELEMENT_CHARS, MAX_MY_ELEMENTS, KEY_SLOTS, elementsStore, type KeySlot, type UserElement } from './state';
import { setKeys, setMine } from './prefs';

/** The selected objects of `d` as a user element (null when nothing is selected). Pure. */
export function selectionAsElement(d: Design, ids: readonly string[], bounds: Record<string, Rect>, name: string, tags: string[] = []): UserElement | null {
  const sel = new Set(ids);
  const objs = d.objects.filter((o) => sel.has(o.id));
  if (!objs.length) return null;
  const data = makeClipboard(d, objs, bounds, null);
  const c = data.bounds ? rectCenter(data.bounds) : { x: 0, y: 0 };
  const idMap = new Map<string, string>();
  const objects = data.objects.map((o) => {
    const id = newId();
    idMap.set(o.id, id);
    return { ...withWorldTransform(o, translation(-c.x, -c.y)), id };
  });
  const groups = remapGroups(clipboardGroups(d, objs.map((o) => o.id)), idMap);
  const b = data.bounds;
  return {
    id: `my.${newId()}`,
    name: name.trim().slice(0, 80) || 'Element',
    tags: tags.map((t) => t.toLocaleLowerCase()).filter(Boolean).slice(0, 30),
    created: new Date().toISOString(),
    threads: data.threads,
    objects,
    groups,
    size: b ? { width: b.max.x - b.min.x, height: b.max.y - b.min.y } : { width: 0, height: 0 },
  };
}

export function elementNamed(list: readonly UserElement[], name: string): UserElement | undefined {
  const n = name.trim().toLocaleLowerCase();
  return list.find((e) => e.name.toLocaleLowerCase() === n);
}

/** "Save selection as element": a user element of the same name is replaced. */
export function saveSelectionAsElement(c: Controller, name: string, tags: string[] = []): UserElement | null {
  const s = c.store.getState();
  if (!s.design || !s.selection.length) {
    c.toast('info', c.t('elements.save.nothing'));
    return null;
  }
  const el = selectionAsElement(s.design, s.selection, s.bounds, name, tags);
  if (!el) return null;
  if (JSON.stringify(el).length > MAX_ELEMENT_CHARS) {
    c.toast('error', c.t('elements.save.tooBig'));
    return null;
  }
  const list = elementsStore(c).getState().mine;
  const old = elementNamed(list, el.name);
  const saved = old ? { ...el, id: old.id } : el;
  const rest = list.filter((e) => e.id !== saved.id);
  if (!old && rest.length >= MAX_MY_ELEMENTS) {
    c.toast('error', c.t('elements.save.full', { max: MAX_MY_ELEMENTS }));
    return null;
  }
  setMine(c, [saved, ...rest]);
  c.toast('success', c.t(old ? 'elements.save.replaced' : 'elements.save.saved', { name: saved.name }));
  return saved;
}

export function renameElement(c: Controller, id: string, name: string): void {
  const n = name.trim().slice(0, 80);
  if (!n) return;
  setMine(
    c,
    elementsStore(c)
      .getState()
      .mine.map((e) => (e.id === id ? { ...e, name: n } : e)),
  );
}

/** Delete a user element (and its keys); the toast offers Undo. */
export function removeElement(c: Controller, id: string): void {
  const st = elementsStore(c).getState();
  const i = st.mine.findIndex((e) => e.id === id);
  if (i < 0) return;
  const removed = st.mine[i];
  const keysBefore = st.keys;
  setMine(
    c,
    st.mine.filter((e) => e.id !== id),
  );
  const keys = { ...st.keys };
  for (const slot of KEY_SLOTS) if (keys[slot] === id) delete keys[slot];
  setKeys(c, keys);
  c.toast('info', c.t('elements.panel.deleted', { name: removed.name }), {
    label: c.t('elements.panel.undo'),
    run: () => {
      const now = elementsStore(c).getState();
      if (now.mine.some((e) => e.id === removed.id)) return;
      const next = now.mine.slice();
      next.splice(Math.min(i, next.length), 0, removed);
      setMine(c, next);
      const k = { ...now.keys };
      for (const slot of KEY_SLOTS) if (keysBefore[slot] === removed.id && !k[slot]) k[slot] = removed.id;
      setKeys(c, k);
    },
  });
}

/** Put an element on a key slot (null clears it). */
export function assignKey(c: Controller, slot: KeySlot, id: string | null): void {
  const keys = { ...elementsStore(c).getState().keys };
  if (id) keys[slot] = id;
  else delete keys[slot];
  setKeys(c, keys);
}
