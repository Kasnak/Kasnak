import { useMemo } from 'react';
import { useApp, useController } from './context';
import { createActions, formatCombo, type Action } from './actions';
import type { Controller } from '../store/controller';
// ui-shell (K1/K2): custom shortcuts (CU-03) apply to every consumer of the registry
import { applyShortcutOverrides } from '../shell/shortcuts';

/** The registry is built once per app instance (its actions read the controller when they run). */
const registries = new WeakMap<Controller, Action[]>();

function registryOf(c: Controller): Action[] {
  let list = registries.get(c);
  if (!list) {
    list = createActions(c);
    registries.set(c, list);
  }
  return list;
}

/** The action registry for this app instance, with the user's shortcuts (stable until they change). */
export function useActions(): Action[] {
  const c = useController();
  const overrides = useApp((s) => s.shortcutOverrides);
  return useMemo(() => applyShortcutOverrides(registryOf(c), overrides), [c, overrides]);
}

/** Registry defaults (no user shortcuts): the shortcut editor's "reset" values. */
export function useDefaultActions(): Action[] {
  return registryOf(useController());
}

/** Effective keys of an action (custom shortcuts applied), for non-React code. */
export function effectiveKeys(c: Controller, actionId: string): readonly string[] {
  const overrides = c.store.getState().shortcutOverrides;
  if (Object.prototype.hasOwnProperty.call(overrides, actionId)) return overrides[actionId];
  return registryOf(c).find((a) => a.id === actionId)?.keys ?? [];
}

/**
 * The shortcut of an action as shown in tooltips ("Ctrl+Shift+S"), following custom shortcuts;
 * undefined when the action has none. Use it wherever a shortcut is displayed.
 */
export function useShortcut(actionId: string): string | undefined {
  const c = useController();
  useApp((s) => s.shortcutOverrides);
  const keys = effectiveKeys(c, actionId);
  return keys[0] ? formatCombo(keys[0]) : undefined;
}
