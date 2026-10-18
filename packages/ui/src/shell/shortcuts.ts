// Custom shortcuts (CU-03). The action registry (app/actions.ts) defines default keys; the user's
// overrides (store `shortcutOverrides`, host setting `ui.shortcuts`) replace them per action.
// `useActions()` applies them, so menus, the palette, the "?" list, tooltips and the keyboard
// handler all see the same keys. Pure helpers, unit tested.

import type { Action } from '../app/actions';
import { EMPTY_OVERRIDES, isCombo, sanitizeOverrides, type ShortcutOverrides } from './prefs';

/** Actions with the user's keys applied (same order; untouched actions are the same objects). */
export function applyShortcutOverrides(actions: Action[], overrides: ShortcutOverrides): Action[] {
  if (overrides === EMPTY_OVERRIDES || Object.keys(overrides).length === 0) return actions;
  return actions.map((a) => (Object.prototype.hasOwnProperty.call(overrides, a.id) ? { ...a, keys: [...overrides[a.id]] } : a));
}

/** Combos used by more than one action → those actions (in registry order). */
export function findConflicts(actions: readonly Action[]): Map<string, Action[]> {
  const by = new Map<string, Action[]>();
  for (const a of actions) for (const k of a.keys ?? []) by.set(k, [...(by.get(k) ?? []), a]);
  for (const [k, list] of by) if (list.length < 2) by.delete(k);
  return by;
}

/** The other action that already uses `combo`, if any. */
export function conflictFor(actions: readonly Action[], actionId: string, combo: string): Action | null {
  return actions.find((a) => a.id !== actionId && (a.keys ?? []).includes(combo)) ?? null;
}

/**
 * Why a combo cannot be assigned (i18n key under `shell.keys.reserved.*`), or null. These keys are
 * handled before the action registry (canvas gestures, focus, tab switching), so binding them would
 * create a dead shortcut.
 */
export function reservedReason(combo: string, opts: { web: boolean; tabs: boolean }): string | null {
  if (['escape', 'enter', 'space', 'tab', 'shift+tab'].includes(combo)) return 'shell.keys.reserved.canvas';
  if (/^(shift\+)?arrow(up|down|left|right)$/.test(combo)) return 'shell.keys.reserved.nudge';
  const goto = opts.web ? 'alt' : 'mod';
  if (opts.tabs && new RegExp(`^${goto}\\+[1-9]$`).test(combo)) return 'shell.keys.reserved.tabs';
  if (/^(shift|alt|mod)$/.test(combo)) return 'shell.keys.reserved.modifier';
  return null;
}

/** Combos a browser keeps for itself (the web edition warns but allows them). */
const BROWSER_KEYS = new Set(['mod+w', 'mod+t', 'mod+n', 'mod+shift+n', 'mod+shift+t', 'mod+shift+w', 'mod+tab', 'mod+shift+tab', 'mod+q', 'mod+l', 'f5', 'mod+r', 'f11', 'f12']);

export function browserKeeps(combo: string): boolean {
  return BROWSER_KEYS.has(combo);
}

/** Keys only (no modifier pressed yet) that a recorder ignores. */
export function isModifierKey(key: string): boolean {
  return ['Shift', 'Control', 'Alt', 'Meta', 'OS', 'AltGraph', 'CapsLock', 'Fn', 'Hyper', 'Super'].includes(key);
}

/** Bind `combo` to `actionId` (replacing its keys) and remove it from any other action. */
export function assignShortcut(
  overrides: ShortcutOverrides,
  effective: readonly Action[],
  actionId: string,
  combo: string,
  mode: 'replace' | 'add' = 'replace',
): ShortcutOverrides {
  const next: Record<string, readonly string[]> = { ...overrides };
  for (const a of effective) {
    if (a.id !== actionId && (a.keys ?? []).includes(combo)) next[a.id] = (a.keys ?? []).filter((k) => k !== combo);
  }
  const own = effective.find((a) => a.id === actionId)?.keys ?? [];
  next[actionId] = mode === 'add' ? [...own.filter((k) => k !== combo), combo] : [combo];
  return next;
}

/** Remove every shortcut of an action. */
export function clearShortcut(overrides: ShortcutOverrides, actionId: string): ShortcutOverrides {
  return { ...overrides, [actionId]: [] };
}

/** Back to the registry default for one action. */
export function resetShortcut(overrides: ShortcutOverrides, actionId: string): ShortcutOverrides {
  if (!Object.prototype.hasOwnProperty.call(overrides, actionId)) return overrides;
  const next: Record<string, readonly string[]> = { ...overrides };
  delete next[actionId];
  return next;
}

/** Drop overrides that equal the defaults (keeps the stored file small and resets clean). */
export function normalizeOverrides(overrides: ShortcutOverrides, defaults: readonly Action[]): ShortcutOverrides {
  const out: Record<string, readonly string[]> = {};
  for (const [id, keys] of Object.entries(overrides)) {
    const d = defaults.find((a) => a.id === id);
    const dk = d?.keys ?? [];
    if (d && dk.length === keys.length && dk.every((k, i) => k === keys[i])) continue;
    out[id] = keys;
  }
  return Object.keys(out).length ? out : EMPTY_OVERRIDES;
}

// ----- export / import ----------------------------------------------------------------------------

export const SHORTCUTS_FILE_KIND = 'kasnak-shortcuts';

/** JSON text of the user's bindings (only the changed actions), for sharing between computers. */
export function exportShortcuts(overrides: ShortcutOverrides): string {
  const bindings: Record<string, readonly string[]> = {};
  for (const id of Object.keys(overrides).sort()) bindings[id] = overrides[id];
  return JSON.stringify({ kind: SHORTCUTS_FILE_KIND, version: 1, bindings }, null, 2);
}

export interface ImportResult {
  overrides: ShortcutOverrides;
  /** Ids in the file that this edition has no action for (ignored). */
  unknown: string[];
  /** Combos dropped because they are malformed or reserved. */
  rejected: string[];
}

/** Parse an exported file. null when it is not a Kasnak shortcuts file. */
export function importShortcuts(text: string, knownIds: ReadonlySet<string>, opts: { web: boolean; tabs: boolean }): ImportResult | null {
  let data: unknown;
  try {
    data = JSON.parse(text);
  } catch {
    return null;
  }
  const o = data as { kind?: unknown; bindings?: unknown } | null;
  if (!o || typeof o !== 'object' || o.kind !== SHORTCUTS_FILE_KIND || !o.bindings || typeof o.bindings !== 'object') return null;
  const raw = o.bindings as Record<string, unknown>;
  const rejected: string[] = [];
  const cleaned: Record<string, string[]> = {};
  const unknown: string[] = [];
  for (const [id, keys] of Object.entries(raw)) {
    if (!knownIds.has(id)) {
      unknown.push(id);
      continue;
    }
    if (!Array.isArray(keys)) continue;
    cleaned[id] = keys.filter((k) => {
      const ok = isCombo(k) && !reservedReason(k, opts);
      if (!ok) rejected.push(String(k));
      return ok;
    });
  }
  return { overrides: sanitizeOverrides(cleaned), unknown, rejected };
}
