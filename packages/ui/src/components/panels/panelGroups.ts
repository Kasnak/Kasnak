// ui-fixes (owner report 2026-10-26): which fold-away groups of the properties panel are open.
// One map for the object, multi-selection and design panels (the same group id = the same
// state), stored in the host setting `ui.panelGroups` and loaded once per app.

import { createStore, type StoreApi } from 'zustand/vanilla';
import { useStore } from 'zustand';
import type { Controller } from '../../store/controller';
import { useController } from '../../app/context';

export const PANEL_GROUPS_SETTING = 'ui.panelGroups';

/** Groups open until the user folds them. */
export const DEFAULT_OPEN_GROUPS: ReadonlySet<string> = new Set(['text', 'stitch', 'design.general', 'design.machine', 'design.palette']);

export interface PanelGroupsState {
  open: Record<string, boolean>;
}

const stores = new WeakMap<Controller, StoreApi<PanelGroupsState>>();

export function panelGroupsStore(c: Controller): StoreApi<PanelGroupsState> {
  let s = stores.get(c);
  if (!s) {
    const store = createStore<PanelGroupsState>()(() => ({ open: {} }));
    stores.set(c, store);
    void c.root.host
      .loadSetting<unknown>(PANEL_GROUPS_SETTING)
      .then((v) => {
        const open = sanitizeGroups(v);
        // the user's clicks before the setting arrived win
        if (open) store.setState((st) => ({ open: { ...open, ...st.open } }));
      })
      .catch(() => undefined);
    s = store;
  }
  return s;
}

export function sanitizeGroups(v: unknown): Record<string, boolean> | null {
  if (!v || typeof v !== 'object' || Array.isArray(v)) return null;
  const out: Record<string, boolean> = {};
  for (const [k, x] of Object.entries(v as Record<string, unknown>).slice(0, 200)) {
    if (typeof x === 'boolean' && k.length <= 64) out[k] = x;
  }
  return out;
}

export function isGroupOpen(open: Record<string, boolean>, id: string): boolean {
  return open[id] ?? DEFAULT_OPEN_GROUPS.has(id);
}

export function setGroupOpen(c: Controller, id: string, value: boolean): void {
  const s = panelGroupsStore(c);
  const open = { ...s.getState().open, [id]: value };
  s.setState({ open });
  void c.root.host.saveSetting(PANEL_GROUPS_SETTING, open).catch(() => undefined);
}

export function useGroupOpen(id: string): boolean {
  return useStore(panelGroupsStore(useController()), (s) => isGroupOpen(s.open, id));
}
