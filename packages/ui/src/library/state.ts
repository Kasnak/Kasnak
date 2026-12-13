// Library state (ui-library, K3). One small vanilla store per app, separate from the editor store:
// browsing, filtering and scrolling thousands of designs never re-renders the editor, and editor
// changes re-render the library only through the few selectors it reads.

import { createStore, type StoreApi } from 'zustand/vanilla';
import { useStore } from 'zustand';
import { useShallow } from 'zustand/react/shallow';
import type { LibraryApi, LibraryEntry } from '@kasnak/engine-api';
import type { Controller } from '../store/controller';
import { useController } from '../app/context';
import { DEFAULT_FILTERS, SORT_KEYS, sanitizeFilters, type LibraryFilters, type SortKey } from './model';
import type { ImportPrefs } from './importOptions';
import type { UserTemplate } from './templates';

export type PaneMode = 'closed' | 'side' | 'full';
export type TileSize = 's' | 'm' | 'l';
export type LibraryLayout = 'grid' | 'list';

/** Remembered view choices (host setting `ui.library`). */
export interface LibraryPrefs {
  filters: LibraryFilters;
  sort: SortKey;
  desc: boolean;
  tile: TileSize;
  layout: LibraryLayout;
  /** Width of the side view (px). */
  width: number;
}

export const LIBRARY_PREFS_SETTING = 'ui.library';
export const SIDE_MIN = 260;
export const SIDE_MAX = 640;
export const DEFAULT_LIBRARY_PREFS: LibraryPrefs = { filters: DEFAULT_FILTERS, sort: 'modified', desc: true, tile: 'm', layout: 'grid', width: 340 };

export function sanitizeLibraryPrefs(v: unknown): LibraryPrefs {
  if (!v || typeof v !== 'object' || Array.isArray(v)) return DEFAULT_LIBRARY_PREFS;
  const o = v as Record<string, unknown>;
  const width = typeof o.width === 'number' && Number.isFinite(o.width) ? Math.round(Math.min(SIDE_MAX, Math.max(SIDE_MIN, o.width))) : DEFAULT_LIBRARY_PREFS.width;
  return {
    filters: sanitizeFilters(o.filters),
    sort: SORT_KEYS.includes(o.sort as SortKey) ? (o.sort as SortKey) : DEFAULT_LIBRARY_PREFS.sort,
    desc: typeof o.desc === 'boolean' ? o.desc : DEFAULT_LIBRARY_PREFS.desc,
    tile: o.tile === 's' || o.tile === 'l' ? o.tile : 'm',
    layout: o.layout === 'list' ? 'list' : 'grid',
    width,
  };
}

export interface LibraryState {
  pane: PaneMode;
  /** Mode the library opens in next time (the last one used). */
  lastOpen: 'side' | 'full';
  folders: string[];
  entries: LibraryEntry[];
  /** D-73: designs opened or saved in Kasnak (host `recent`), newest first. */
  recent: LibraryEntry[];
  /** Scanned at least once. */
  loaded: boolean;
  scanning: { done: number; total: number } | null;
  query: string;
  prefs: LibraryPrefs;
  /** Selected paths. */
  selection: string[];
  /** Range-selection anchor and keyboard focus (paths). */
  anchor: string | null;
  focus: string | null;
  /** A library tile is being dragged (the full view lets the canvas show through). */
  dragging: boolean;
  /** IO-07: remembered import options (host setting `ui.importOptions`). */
  importPrefs: ImportPrefs;
  /** Bumped when a tab's machine-file source changes (the tab bar's "Import options" chip). */
  importsVersion: number;
  /** LB-11: the user's templates (host setting `ui.templates`). */
  templates: UserTemplate[];
}

export function initialLibraryState(): LibraryState {
  return {
    pane: 'closed',
    lastOpen: 'side',
    folders: [],
    entries: [],
    recent: [],
    loaded: false,
    scanning: null,
    query: '',
    prefs: DEFAULT_LIBRARY_PREFS,
    selection: [],
    anchor: null,
    focus: null,
    dragging: false,
    importPrefs: { asked: false, options: { min_stitch: 0, merge_same_color: false, thread_chart: null, lenient: false } },
    importsVersion: 0,
    templates: [],
  };
}

export type LibraryStore = StoreApi<LibraryState>;

const stores = new WeakMap<Controller, LibraryStore>();

/** The library store of an app (created on first use). */
export function libraryStore(c: Controller): LibraryStore {
  let s = stores.get(c);
  if (!s) {
    s = createStore<LibraryState>()(() => initialLibraryState());
    stores.set(c, s);
  }
  return s;
}

/** The host's design library (desktop, D-52); null on the web. */
export function libraryApi(c: Controller): LibraryApi | null {
  return c.root.host.library ?? null;
}

/** Subscribe to a slice of the library store (strict equality). */
export function useLibrary<T>(selector: (s: LibraryState) => T): T {
  return useStore(libraryStore(useController()), selector);
}

/** Subscribe to a derived object / array (shallow equality). */
export function useLibraryShallow<T>(selector: (s: LibraryState) => T): T {
  return useStore(libraryStore(useController()), useShallow(selector));
}

// ----- prefs ---------------------------------------------------------------------------------------

const saveTimers = new WeakMap<Controller, ReturnType<typeof setTimeout>>();

/** Change the remembered view choices (saved after a short pause). */
export function setLibraryPrefs(c: Controller, patch: Partial<LibraryPrefs>): void {
  const st = libraryStore(c);
  const prefs = sanitizeLibraryPrefs({ ...st.getState().prefs, ...patch });
  st.setState({ prefs });
  const old = saveTimers.get(c);
  if (old) clearTimeout(old);
  saveTimers.set(
    c,
    setTimeout(() => {
      try {
        void c.root.host.saveSetting(LIBRARY_PREFS_SETTING, libraryStore(c).getState().prefs).catch(() => undefined);
      } catch {
        /* storage unavailable: kept for this session */
      }
    }, 300),
  );
}

export function setFilters(c: Controller, patch: Partial<LibraryFilters>): void {
  setLibraryPrefs(c, { filters: { ...libraryStore(c).getState().prefs.filters, ...patch } });
}

/** Run `fn` with the app's busy card showing `label`. */
export async function withBusy<T>(c: Controller, label: string, fn: () => Promise<T>): Promise<T> {
  c.store.setState({ busy: label });
  try {
    return await fn();
  } finally {
    c.store.setState({ busy: null });
  }
}

/** Load a host setting; null when missing or storage is unavailable. */
export async function loadSettingSafe<T>(c: Controller, key: string): Promise<T | null> {
  try {
    return (await c.root.host.loadSetting<T>(key)) ?? null;
  } catch {
    return null;
  }
}

/** Save a host setting, best effort. */
export function saveSettingSafe(c: Controller, key: string, value: unknown): Promise<void> {
  try {
    return c.root.host.saveSetting(key, value).catch(() => undefined);
  } catch {
    return Promise.resolve();
  }
}
