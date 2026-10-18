// Tracing options of the closed / open shape tools, saved per user (host setting `ui.trace`):
// stitch preview while drawing, snap to tracing-image edges, smoothness (curve tension).
// No runtime imports from the store (the store imports the defaults from here).

import type { Controller } from '../store/controller';
import { DEFAULT_SMOOTHNESS } from './spline';

/** Stitch preview while placing points: never, when the pointer would close the shape, always. */
export type TraceStitchPreview = 'off' | 'closing' | 'always';
export const TRACE_STITCH_PREVIEWS: readonly TraceStitchPreview[] = ['off', 'closing', 'always'];

export interface TracePrefs {
  stitchPreview: TraceStitchPreview;
  /** Snap points to the tracing image's edges (when a tracing image is shown). */
  snapEdges: boolean;
  /** Curve smoothness 0–100 (50 = default tension ⅓). */
  smoothness: number;
}

export const DEFAULT_TRACE_PREFS: TracePrefs = { stitchPreview: 'closing', snapEdges: true, smoothness: DEFAULT_SMOOTHNESS };

export const TRACE_SETTING = 'ui.trace';

export function sanitizeTracePrefs(v: unknown): TracePrefs {
  const o = (v && typeof v === 'object' ? v : {}) as Partial<Record<keyof TracePrefs, unknown>>;
  const sp = o.stitchPreview;
  const sm = o.smoothness;
  return {
    stitchPreview: typeof sp === 'string' && (TRACE_STITCH_PREVIEWS as readonly string[]).includes(sp) ? (sp as TraceStitchPreview) : DEFAULT_TRACE_PREFS.stitchPreview,
    snapEdges: typeof o.snapEdges === 'boolean' ? o.snapEdges : DEFAULT_TRACE_PREFS.snapEdges,
    smoothness: typeof sm === 'number' && Number.isFinite(sm) ? Math.min(100, Math.max(0, Math.round(sm))) : DEFAULT_TRACE_PREFS.smoothness,
  };
}

const loaded = new WeakSet<Controller>();

/** Read the saved options once per controller (the tools and the options chip call this). */
export function loadTracePrefs(c: Controller): void {
  if (loaded.has(c)) return;
  loaded.add(c);
  void c.root.host
    .loadSetting<unknown>(TRACE_SETTING)
    .then((v) => {
      // A choice made meanwhile wins over the saved one.
      if (v !== null && v !== undefined && c.store.getState().tracePrefs === DEFAULT_TRACE_PREFS) c.store.setState({ tracePrefs: sanitizeTracePrefs(v) });
    })
    .catch(() => undefined);
}

const saveTimers = new WeakMap<Controller, ReturnType<typeof setTimeout>>();

/** Change options now; the host setting is written once the slider rests (250 ms). */
export function setTracePrefs(c: Controller, patch: Partial<TracePrefs>): void {
  const next = sanitizeTracePrefs({ ...c.store.getState().tracePrefs, ...patch });
  c.store.setState({ tracePrefs: next });
  const old = saveTimers.get(c);
  if (old !== undefined) clearTimeout(old);
  saveTimers.set(
    c,
    setTimeout(() => {
      saveTimers.delete(c);
      void c.root.host.saveSetting(TRACE_SETTING, c.store.getState().tracePrefs).catch(() => undefined);
    }, 250),
  );
}
