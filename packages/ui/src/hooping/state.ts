// ui-hooping (K5): the multi-hooping state. One small vanilla store per app (like the library's),
// so dragging a hoop or a plan arriving never re-renders the editor:
//   docs      – per tab: hooping mode on, selected hooping, hooping shown alone (view filter)
//   drag      – the hooping being dragged / rotated / nudged (live, not committed yet)
//   plan      – the engine's plan (`hoopingPlan`) and the UI's estimate for the shown revision
//   preview   – the engine's plan of the in-progress hoopings / settings (`hoopingPlan(preview)`)
//               while a hoop is dragged or the overlap slider moves; settingsDraft = those settings
//   prefs     – template grid on, hoop for new hoopings, repeat values (host setting `ui.hooping`)
//   repeat    – the repeat panel's live preview (HO-11)

import { createStore, type StoreApi } from 'zustand/vanilla';
import { useStore } from 'zustand';
import { useShallow } from 'zustand/react/shallow';
import type { Hoop, Hooping, HoopingPlan, HoopingSettings } from '@kasnak/engine-api';
import type { Controller } from '../store/controller';
import { useController } from '../app/context';
import { sanitizeHoop } from '../lib/userHoops';
import type { LocalPlan } from './coverage';
import { REPEAT_MAX, REPEAT_MIN, type RepeatDirection, type RepeatParams } from './layout';

export const HOOPING_SETTING = 'ui.hooping';
/** ui-fn (hooping/roster/font): id of the hooping settings in the function panel (functions.tsx). */
export const HOOPING_FN = 'hooping.panel';

/** Default multi-hooping settings (same as Rust `HoopingSettings::default`). */
export const DEFAULT_HOOPING_SETTINGS: HoopingSettings = { overlap: 2, prefer_edges: true, registration_marks: true, baste_each: true };
export const OVERLAP_MIN = 0;
export const OVERLAP_MAX = 10;
export const BASTING_MARGIN_MIN = 1;
export const BASTING_MARGIN_MAX = 30;
export const DEFAULT_BASTING_MARGIN = 5;

export interface HoopingDocState {
  mode: boolean;
  /** Selected hooping (index in `design.hoopings`). */
  selected: number | null;
  /** Hooping whose stitches are shown alone (canvas and simulator), null = all. */
  view: number | null;
}

export const INITIAL_HOOPING_DOC: HoopingDocState = { mode: false, selected: null, view: null };

export interface HoopingPrefs {
  /** HO-06: draw the hoop's plastic template grid. */
  template: boolean;
  /** Hoop for new hoopings and auto layout (a copy); null = the design's hoop. */
  hoop: Hoop | null;
  repeat: Omit<RepeatParams, 'step'> & { step: number | null };
}

export const DEFAULT_HOOPING_PREFS: HoopingPrefs = { template: false, hoop: null, repeat: { count: 3, direction: 'right', step: null } };

const DIRECTIONS: RepeatDirection[] = ['right', 'down', 'left', 'up'];

export function sanitizeHoopingPrefs(v: unknown): HoopingPrefs {
  if (!v || typeof v !== 'object' || Array.isArray(v)) return DEFAULT_HOOPING_PREFS;
  const o = v as Record<string, unknown>;
  const r = (o.repeat && typeof o.repeat === 'object' ? o.repeat : {}) as Record<string, unknown>;
  const count = typeof r.count === 'number' && Number.isFinite(r.count) ? Math.round(Math.min(REPEAT_MAX, Math.max(REPEAT_MIN, r.count))) : 3;
  const step = typeof r.step === 'number' && Number.isFinite(r.step) && r.step >= 1 && r.step <= 2000 ? r.step : null;
  return {
    template: o.template === true,
    hoop: sanitizeHoop(o.hoop),
    repeat: { count, direction: DIRECTIONS.includes(r.direction as RepeatDirection) ? (r.direction as RepeatDirection) : 'right', step },
  };
}

/** The plan shown for one tab / document revision. */
export interface PlanEntry {
  tab: string;
  revision: number;
  /** The engine's plan; null while it is computed or when the engine has no `hoopingPlan`. */
  engine: HoopingPlan | null;
  /** The UI's estimate from the planned stitches (always there once a pattern is). */
  local: LocalPlan | null;
  /** The engine refused (message), e.g. a hoop without a field. */
  error: string | null;
}

export interface HoopingDrag {
  tab: string;
  index: number;
  hooping: Hooping;
  kind: 'move' | 'rotate' | 'nudge';
}

/** The engine's plan of in-progress hoopings / settings (live preview, nothing committed). */
export interface PreviewPlanEntry {
  tab: string;
  /** Document revision the request was made on. */
  revision: number;
  /** `previewKey` of the hoopings and settings it answers for. */
  key: string;
  plan: HoopingPlan | null;
  error: string | null;
}

/** Split settings being previewed (the overlap slider moving), not committed yet. */
export interface SettingsDraft {
  tab: string;
  settings: Partial<HoopingSettings>;
}

export interface HoopingState {
  docs: Record<string, HoopingDocState>;
  drag: HoopingDrag | null;
  plan: PlanEntry | null;
  /** An engine plan request is running. */
  planBusy: boolean;
  /** Settings previewed by the panel (overlap slider) until they are committed or cancelled. */
  settingsDraft: SettingsDraft | null;
  /** The newest live plan of a drag / settings preview (kept until the committed plan replaces it). */
  preview: PreviewPlanEntry | null;
  /** A live plan request is running. */
  previewBusy: boolean;
  prefs: HoopingPrefs;
  prefsLoaded: boolean;
  /** HO-11: the repeat panel is open; its proposed hoopings while open. */
  repeatOpen: boolean;
  repeatPreview: Hooping[] | null;
}

export function initialHoopingState(): HoopingState {
  return { docs: {}, drag: null, plan: null, planBusy: false, settingsDraft: null, preview: null, previewBusy: false, prefs: DEFAULT_HOOPING_PREFS, prefsLoaded: false, repeatOpen: false, repeatPreview: null };
}

export type HoopingStore = StoreApi<HoopingState>;

const stores = new WeakMap<Controller, HoopingStore>();

/** The hooping store of an app (created on first use). */
export function hoopingStore(c: Controller): HoopingStore {
  let s = stores.get(c);
  if (!s) {
    s = createStore<HoopingState>()(() => initialHoopingState());
    stores.set(c, s);
  }
  return s;
}

/** Per-tab state of the active tab. */
export function hoopingDoc(c: Controller): HoopingDocState {
  return hoopingStore(c).getState().docs[c.store.getState().activeTab] ?? INITIAL_HOOPING_DOC;
}

export function patchHoopingDoc(c: Controller, patch: Partial<HoopingDocState>): void {
  const tab = c.store.getState().activeTab;
  const st = hoopingStore(c);
  const cur = st.getState().docs[tab] ?? INITIAL_HOOPING_DOC;
  const next = { ...cur, ...patch };
  if (next.mode === cur.mode && next.selected === cur.selected && next.view === cur.view) return;
  st.setState({ docs: { ...st.getState().docs, [tab]: next } });
}

/** Subscribe to a slice of the hooping store (strict equality). */
export function useHooping<T>(selector: (s: HoopingState) => T): T {
  return useStore(hoopingStore(useController()), selector);
}

export function useHoopingShallow<T>(selector: (s: HoopingState) => T): T {
  return useStore(hoopingStore(useController()), useShallow(selector));
}

/** The active tab's hooping state (re-renders when the tab or its state changes). */
export function useHoopingDoc(tab: string): HoopingDocState {
  return useHooping((s) => s.docs[tab] ?? INITIAL_HOOPING_DOC);
}

/** The design's multi-hooping settings with the defaults for missing values. */
export function hoopingSettingsOf(settings: { hooping?: HoopingSettings } | undefined | null): HoopingSettings {
  return { ...DEFAULT_HOOPING_SETTINGS, ...(settings?.hooping ?? {}) };
}
