// ui-fixes (owner report 2026-10-26): the function panel — the settings of one design function
// (linked copies, motif from a line, envelope, …) in a drawer that opens over the canvas, attached
// to the left edge of the properties panel. It never resizes or moves the canvas, and only its own
// rectangle takes clicks: selecting, moving, zooming and the canvas handles keep working beside it.
//
//   - one function at a time: opening another one replaces it (the old one's `onClose` runs);
//     opening the same id again keeps its state and shows it;
//   - ✕ (or Esc while the focus is inside) closes the function; the collapse button only hides
//     the drawer: a tab on the properties panel's edge brings it back with the same function and
//     values (the body stays mounted while collapsed);
//   - `appliesTo` closes it by itself when the selection / document no longer fits the function;
//   - the width (resizable, 260–520 px) is a host setting (`ui.functionPanel`); the collapsed
//     state lives for the session.
//
// API (per app, like the decor / hooping stores):
//   openFunctionPanel(c, { id, title, render, icon?, onClose?, appliesTo? })
//   closeFunctionPanel(c, id?)          close (only when `id` is the open one, if given)
//   isFunctionPanelOpen(c, id?)         open (and, with `id`, showing that function)?
//   setFunctionPanelCollapsed(c, v) / toggleFunctionPanel(c)
//   useFunctionPanel(selector)          React hook on the state; functionPanelStore(c) = the store

import type { ReactNode } from 'react';
import type { TFunction } from 'i18next';
import { createStore, type StoreApi } from 'zustand/vanilla';
import { useStore } from 'zustand';
import type { Controller } from '../store/controller';
import type { AppState } from '../store/store';
import { useController } from '../app/context';

export const FUNCTION_PANEL_SETTING = 'ui.functionPanel';
export const FN_WIDTH_DEFAULT = 300;
export const FN_WIDTH_MIN = 260;
export const FN_WIDTH_MAX = 520;

export interface FunctionSpec {
  /** Stable id, e.g. 'decor.links', 'elements.frame'. */
  id: string;
  /** Header text, or a function of `t` (follows the interface language). */
  title: string | ((t: TFunction) => string);
  /**
   * The body. Rendered as its own React component keyed by `id`, so hooks may be used inside;
   * it re-renders with the app (use `useApp` for live values).
   */
  render: () => ReactNode;
  /** Small icon for the header and the collapsed tab (decorative). */
  icon?: ReactNode;
  /** Runs once when this function closes (✕, Esc, replaced, closeFunctionPanel). */
  onClose?: () => void;
  /** Checked after every store change: false closes the function (e.g. nothing selected). */
  appliesTo?: (s: AppState) => boolean;
}

export interface FunctionPanelState {
  current: FunctionSpec | null;
  /** Hidden behind its tab (the body stays mounted). */
  collapsed: boolean;
  width: number;
  /** Bumped by every open call: the host focuses / scrolls the body. */
  openSeq: number;
}

export type FunctionPanelStore = StoreApi<FunctionPanelState>;

const stores = new WeakMap<Controller, FunctionPanelStore>();

export function functionPanelStore(c: Controller): FunctionPanelStore {
  let s = stores.get(c);
  if (!s) {
    s = createStore<FunctionPanelState>()(() => ({ current: null, collapsed: false, width: FN_WIDTH_DEFAULT, openSeq: 0 }));
    stores.set(c, s);
    loadWidth(c, s);
    watchApplies(c, s);
  }
  return s;
}

export function useFunctionPanel<T>(selector: (s: FunctionPanelState) => T): T {
  return useStore(functionPanelStore(useController()), selector);
}

/** Show `spec` (replacing any other function). */
export function openFunctionPanel(c: Controller, spec: FunctionSpec): void {
  const s = functionPanelStore(c);
  const cur = s.getState().current;
  if (cur && cur.id !== spec.id) cur.onClose?.();
  s.setState((st) => ({ current: spec, collapsed: false, openSeq: st.openSeq + 1 }));
}

/** Close the function (only when `id` is the open one, if given). */
export function closeFunctionPanel(c: Controller, id?: string): void {
  const s = functionPanelStore(c);
  const cur = s.getState().current;
  if (!cur || (id !== undefined && cur.id !== id)) return;
  s.setState({ current: null, collapsed: false });
  cur.onClose?.();
}

export function isFunctionPanelOpen(c: Controller, id?: string): boolean {
  const cur = functionPanelStore(c).getState().current;
  return !!cur && (id === undefined || cur.id === id);
}

export function setFunctionPanelCollapsed(c: Controller, collapsed: boolean): void {
  const s = functionPanelStore(c);
  if (!s.getState().current) return;
  s.setState({ collapsed });
}

/** Shortcut / palette: hide or bring back the open function. */
export function toggleFunctionPanel(c: Controller): void {
  const s = functionPanelStore(c).getState();
  if (!s.current) {
    c.toast('info', c.t('layout.fn.none'));
    return;
  }
  setFunctionPanelCollapsed(c, !s.collapsed);
}

export function setFunctionPanelWidth(c: Controller, width: number, save = true): void {
  const w = clampWidth(width);
  functionPanelStore(c).setState({ width: w });
  if (save) void c.root.host.saveSetting(FUNCTION_PANEL_SETTING, { width: w }).catch(() => undefined);
}

export function clampWidth(w: number): number {
  return Math.round(Math.max(FN_WIDTH_MIN, Math.min(FN_WIDTH_MAX, Number.isFinite(w) ? w : FN_WIDTH_DEFAULT)));
}

function loadWidth(c: Controller, s: FunctionPanelStore): void {
  void c.root.host
    .loadSetting<unknown>(FUNCTION_PANEL_SETTING)
    .then((v) => {
      const w = v && typeof v === 'object' ? (v as { width?: unknown }).width : undefined;
      if (typeof w === 'number') s.setState({ width: clampWidth(w) });
    })
    .catch(() => undefined);
}

/** Close a function whose `appliesTo` no longer holds (selection or document changed). */
function watchApplies(c: Controller, s: FunctionPanelStore): void {
  c.store.subscribe((st, prev) => {
    const cur = s.getState().current;
    if (!cur?.appliesTo) return;
    if (st.selection === prev.selection && st.design === prev.design && st.activeTab === prev.activeTab) return;
    if (!cur.appliesTo(st)) closeFunctionPanel(c, cur.id);
  });
}
