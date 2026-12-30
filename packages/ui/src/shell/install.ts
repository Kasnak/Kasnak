// Runtime glue of the ui-shell features: loads and saves the preferences, keeps display filters and
// the garment underlay per tab, mirrors "connectors" with View ▸ Jumps, tracks the undo history per
// document and fetches the density map. Installed once per <KasnakApp/> (KasnakApp.tsx).

import type { EngineApi } from '@kasnak/engine-api';
import type { Controller } from '../store/controller';
import type { AppState } from '../store/store';
import { DENSITY_CELL_MM } from './density';
import { coarsePointer } from '../app/device';
import { IMAGE_PREFS_SETTING, sanitizeImagePrefs } from './imageTrack';
import { EMPTY_HISTORY, jumpTo, modelFromState, nextModel, type HistoryModel } from './history';
import {
  MAX_QUICK,
  SHELL_SETTINGS,
  sanitizeDisplay,
  sanitizeGarment,
  sanitizeGrid,
  sanitizeOverrides,
  sanitizeQuickStrip,
  sanitizeScale,
  type DisplayFilters,
  type GarmentUnderlay,
  type GridPrefs,
  type ShortcutOverrides,
} from './prefs';

interface TabView {
  display: DisplayFilters;
  garment: GarmentUnderlay;
  history: HistoryModel;
}

interface Runtime {
  /** What a tab seen for the first time starts with (the last choice, density off). */
  defaults: { display: DisplayFilters; garment: GarmentUnderlay };
  tabs: WeakMap<EngineApi, TabView>;
}

const runtimes = new WeakMap<Controller, Runtime>();

function rt(c: Controller): Runtime {
  let r = runtimes.get(c);
  if (!r) {
    const s = c.store.getState();
    r = { defaults: { display: { ...s.display, density: false }, garment: { ...s.garment, on: false } }, tabs: new WeakMap() };
    runtimes.set(c, r);
  }
  return r;
}

function save(c: Controller, key: string, value: unknown): void {
  void c.root.host.saveSetting(key, value).catch(() => undefined);
}

/** Load the preferences and start the subscriptions. Returns the uninstall function. */
export function installShell(c: Controller): () => void {
  const store = c.store;
  const runtime = rt(c);
  let disposed = false;

  // ----- preferences -----
  const host = c.root.host;
  const load = async <T>(key: string): Promise<T | null> => {
    try {
      return await host.loadSetting<T>(key);
    } catch {
      return null;
    }
  };
  void (async () => {
    const [keys, quick, scale, touch, grid, display, garment, historyOpen, jumps, imagePrefs] = await Promise.all([
      load<unknown>(SHELL_SETTINGS.shortcuts),
      load<unknown>(SHELL_SETTINGS.quickStrip),
      load<unknown>(SHELL_SETTINGS.uiScale),
      load<unknown>(SHELL_SETTINGS.touchMode),
      load<unknown>(SHELL_SETTINGS.grid),
      load<unknown>(SHELL_SETTINGS.display),
      load<unknown>(SHELL_SETTINGS.garment),
      load<unknown>(SHELL_SETTINGS.historyOpen),
      load<unknown>('ui.showJumps'),
      load<unknown>(IMAGE_PREFS_SETTING),
    ]);
    if (disposed) return;
    const d = sanitizeDisplay(display, jumps === true);
    const g = sanitizeGarment(garment);
    runtime.defaults = { display: d, garment: { ...g, on: false } };
    store.setState({
      shortcutOverrides: sanitizeOverrides(keys),
      quickStrip: sanitizeQuickStrip(quick),
      uiScale: sanitizeScale(scale),
      touchMode: typeof touch === 'boolean' ? touch : coarsePointer(), // phones and tablets start with large targets
      gridPrefs: sanitizeGrid(grid),
      display: d,
      garment: g,
      historyOpen: historyOpen === true,
      imagePrefs: sanitizeImagePrefs(imagePrefs),
    });
  })();

  // ----- per-tab view state, history, jumps mirror -----
  let lastEngine: EngineApi = c.engine;
  let lastDoc = store.getState().doc;
  if (store.getState().history === EMPTY_HISTORY) store.setState({ history: modelFromState(lastDoc) });

  const unsub = store.subscribe((s: AppState, prev: AppState) => {
    const engine = c.engine;
    if (engine !== lastEngine) {
      // Tab switch (the store already holds the target's document slices).
      runtime.tabs.set(lastEngine, { display: prev.display, garment: prev.garment, history: prev.history });
      const next = runtime.tabs.get(engine);
      lastEngine = engine;
      lastDoc = s.doc;
      store.setState({
        display: next?.display ?? runtime.defaults.display,
        garment: next?.garment ?? runtime.defaults.garment,
        history: next?.history ?? modelFromState(s.doc),
        densityGrid: null,
      });
      if (store.getState().display.density) void refreshDensity();
      return;
    }
    if (s.doc !== lastDoc) {
      const before = lastDoc;
      lastDoc = s.doc;
      const m = nextModel(s.history, before, s.doc);
      if (m !== s.history) store.setState({ history: m });
    }
    // View ▸ Jumps and the "Jumps and travel" filter are one setting.
    if (s.display.connectors !== prev.display.connectors && s.showJumps !== s.display.connectors) c.setPref('showJumps', s.display.connectors);
    else if (s.showJumps !== prev.showJumps && s.display.connectors !== s.showJumps) store.setState({ display: { ...s.display, connectors: s.showJumps } });
    // Density map: asked for as soon as the document changes (in parallel with the pattern).
    if (s.display.density && (s.doc.revision !== prev.doc.revision || !prev.display.density)) void refreshDensity();
    if (!s.display.density && s.densityGrid) store.setState({ densityGrid: null });
  });

  // ----- density map (CV-23) -----
  let inflight = false;
  let again = false;
  const refreshDensity = async (): Promise<void> => {
    if (inflight) {
      again = true;
      return;
    }
    const s = store.getState();
    const engine = c.engine;
    if (!s.display.density || !s.design || typeof engine.densityGrid !== 'function') return;
    const revision = s.doc.revision;
    if (s.densityGrid?.revision === revision) return;
    inflight = true;
    try {
      const grid = await engine.densityGrid(DENSITY_CELL_MM);
      const now = store.getState();
      if (!disposed && engine === c.engine && now.doc.revision === revision && now.display.density) store.setState({ densityGrid: { grid, revision } });
    } catch {
      /* engine busy or the call failed: the map simply stays as it was */
    } finally {
      inflight = false;
    }
    if (again && !disposed) {
      again = false;
      void refreshDensity();
    }
  };
  if (store.getState().display.density) void refreshDensity();

  return () => {
    disposed = true;
    unsub();
  };
}

// ----- setters (persisted) ----------------------------------------------------------------------

export function setShortcutOverrides(c: Controller, overrides: ShortcutOverrides): void {
  c.store.setState({ shortcutOverrides: overrides });
  save(c, SHELL_SETTINGS.shortcuts, overrides);
}

export function setQuickStrip(c: Controller, ids: string[]): void {
  const list = [...new Set(ids)].slice(0, MAX_QUICK);
  c.store.setState({ quickStrip: list });
  save(c, SHELL_SETTINGS.quickStrip, list);
}

/** Pin an action; false when the strip is full. */
export function pinAction(c: Controller, id: string): boolean {
  const cur = c.store.getState().quickStrip;
  if (cur.includes(id)) return true;
  if (cur.length >= MAX_QUICK) return false;
  setQuickStrip(c, [...cur, id]);
  return true;
}

export function unpinAction(c: Controller, id: string): void {
  setQuickStrip(
    c,
    c.store.getState().quickStrip.filter((x) => x !== id),
  );
}

export function moveQuick(c: Controller, id: string, dir: -1 | 1): void {
  const list = [...c.store.getState().quickStrip];
  const i = list.indexOf(id);
  const j = i + dir;
  if (i < 0 || j < 0 || j >= list.length) return;
  [list[i], list[j]] = [list[j], list[i]];
  setQuickStrip(c, list);
}

export function setUiScale(c: Controller, scale: number): void {
  const v = sanitizeScale(scale);
  c.store.setState({ uiScale: v });
  save(c, SHELL_SETTINGS.uiScale, v);
}

export function setTouchMode(c: Controller, on: boolean): void {
  c.store.setState({ touchMode: on });
  save(c, SHELL_SETTINGS.touchMode, on);
}

export function setGridPrefs(c: Controller, patch: Partial<GridPrefs>): void {
  const next = sanitizeGrid({ ...c.store.getState().gridPrefs, ...patch });
  c.store.setState({ gridPrefs: next });
  save(c, SHELL_SETTINGS.grid, next);
}

/** Change the active tab's display filters; new tabs start with the same choice (density off). */
export function setDisplay(c: Controller, patch: Partial<DisplayFilters>): void {
  const next = { ...c.store.getState().display, ...patch };
  c.store.setState({ display: next });
  const runtime = rt(c);
  runtime.defaults = { ...runtime.defaults, display: { ...next, density: false } };
  const { density: _density, ...persisted } = next;
  void _density;
  save(c, SHELL_SETTINGS.display, persisted);
}

export function setGarment(c: Controller, patch: Partial<GarmentUnderlay>): void {
  const next = sanitizeGarment({ ...c.store.getState().garment, ...patch });
  c.store.setState({ garment: next });
  const runtime = rt(c);
  runtime.defaults = { ...runtime.defaults, garment: { ...next, on: false } };
  save(c, SHELL_SETTINGS.garment, next);
}

export function setHistoryOpen(c: Controller, open: boolean): void {
  c.store.setState({ historyOpen: open });
  save(c, SHELL_SETTINGS.historyOpen, open);
}

export function openHelp(c: Controller, topic: string | null): void {
  c.store.setState({ helpTopic: topic });
}

/** History panel: go to `position` (number of applied known steps); `toStart` = before every step. */
export function jumpHistory(c: Controller, position: number, toStart = false): Promise<number> {
  const store = c.store;
  return jumpTo(
    {
      undo: () => c.undo(),
      redo: () => c.redo(),
      canUndo: () => store.getState().doc.canUndo,
      canRedo: () => store.getState().doc.canRedo,
    },
    store.getState().history,
    position,
    toStart,
  );
}
