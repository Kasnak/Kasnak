// ui-hooping (K5): "show only this hooping" — the canvas and the simulator show one hooping's
// stitches. The colour solo (CV-11) and this view exclude each other.
//
// ui-k45 (hooping preview): with the engine's `hoopingPattern(index)` the view shows the hooping's
// own stream as its file sews it — its parts with locks, travel and trims, the registration marks and
// the basting — placed on the design by the hooping's `center` and `rotation_deg` (the stream is in
// hoop coordinates). It is both `previewPattern` (canvas) and `simPattern` (the simulator's timeline,
// events and colour blocks follow it exactly). One request at a time, the newest revision wins; until
// it answers (or without the call, or during a live edit preview) the view is the UI estimate:
// `previewPattern` derived from the committed pattern (or the live preview) with the other stitches
// turned into zero-length jumps (same command count, so the simulator's indices on `pattern` stay
// valid). Which stitches belong to the hooping then comes from the engine's part outlines when it has
// answered, else from the hoop fields (first hooping holding a stitch).

import type { Hooping, PatternData } from '@kasnak/engine-api';
import type { Controller } from '../store/controller';
import { clearColorSolo } from '../arrange/threads';
import { filterPattern, frameIndexAt, maskHas, outlineMask, type AreaMask } from './coverage';
import { hoopingFrame } from './geometry';
import { currentPlan } from './plan';
import { hoopingDoc, hoopingStore, patchHoopingDoc } from './state';

/** Patterns this module derived, with what they were made from. */
const SOURCE = new WeakMap<PatternData, { base: PatternData; live: boolean; key: string; engine?: { tab: string; view: number } }>();

const masks = new WeakMap<object, Map<number, AreaMask | null>>();

function maskFor(plan: object, index: number, lines: { points: { x: number; y: number }[]; closed: boolean }[]): AreaMask | null {
  let m = masks.get(plan);
  if (!m) masks.set(plan, (m = new Map()));
  if (!m.has(index)) m.set(index, outlineMask(lines));
  return m.get(index) ?? null;
}

/** The pattern showing only hooping `index`. */
export function hoopingViewPattern(base: PatternData, hoopings: Hooping[], index: number, outlines: { points: { x: number; y: number }[]; closed: boolean }[] | null, planObj: object | null): PatternData {
  const mask = outlines && outlines.length && planObj ? maskFor(planObj, index, outlines) : null;
  if (mask) return filterPattern(base, (x, y) => maskHas(mask, x, y));
  const frames = hoopings.map(hoopingFrame);
  return filterPattern(base, (x, y) => frameIndexAt(frames, x, y) === index);
}

/**
 * ui-k45: a stream in hoop coordinates (origin = hoop centre, hoop axes) placed on the design:
 * rotated clockwise by `rotation_deg` (Y down) and moved to `center` — the engine's
 * `Field::design` (x' = cx + cos·x − sin·y, y' = cy + sin·x + cos·y). Commands and colour blocks
 * stay as they are.
 */
export function placeHoopingPattern(p: PatternData, h: Pick<Hooping, 'center' | 'rotation_deg'>): PatternData {
  const r = ((h.rotation_deg || 0) * Math.PI) / 180;
  const cos = Math.cos(r);
  const sin = Math.sin(r);
  const cx = h.center.x;
  const cy = h.center.y;
  const buffer = p.buffer.slice(0);
  const view = new DataView(buffer);
  const n = Math.floor(buffer.byteLength / 12);
  for (let i = 0; i < n; i++) {
    const o = i * 12;
    const x = view.getFloat32(o, true);
    const y = view.getFloat32(o + 4, true);
    view.setFloat32(o, cx + cos * x - sin * y, true);
    view.setFloat32(o + 4, cy + sin * x + cos * y, true);
  }
  return { ...p, buffer };
}

/** Engine streams kept per tab / revision / hooping (null = the engine refused, e.g. nothing to sew). */
const STREAMS_MAX = 8;

export function installHoopingView(c: Controller): () => void {
  let busy = false;
  let disposed = false;
  const streams = new Map<string, PatternData | null>();
  let fetching = false;
  let wanted: { key: string; index: number; hooping: Hooping } | null = null;

  /** ui-k45: ask the engine for one hooping's stream (one request at a time, the newest wins). */
  const fetchStream = async () => {
    if (fetching) return;
    fetching = true;
    try {
      while (wanted && !disposed) {
        const w = wanted;
        wanted = null;
        if (streams.has(w.key)) continue;
        const engine = c.engine;
        if (!engine.hoopingPattern) break;
        let placed: PatternData | null = null;
        try {
          placed = placeHoopingPattern(await engine.hoopingPattern(w.index), w.hooping);
        } catch {
          placed = null;
        }
        if (disposed) return;
        if (c.engine !== engine) continue;
        streams.set(w.key, placed);
        while (streams.size > STREAMS_MAX) streams.delete(streams.keys().next().value!);
      }
    } finally {
      fetching = false;
    }
    if (!disposed) sync();
  };

  const sync = () => {
    if (busy) return;
    busy = true;
    try {
      const view = hoopingDoc(c).view;
      const s0 = c.store.getState();
      const hoopings = s0.design?.hoopings ?? [];
      if (view === null || !hoopings[view]) {
        if (view !== null) patchHoopingDoc(c, { view: null });
        const shown0 = s0.previewPattern;
        const patch: { previewPattern?: null; simPattern?: null } = {};
        if (shown0 && SOURCE.has(shown0)) patch.previewPattern = null;
        if (s0.simPattern && SOURCE.has(s0.simPattern)) patch.simPattern = null;
        if (Object.keys(patch).length) c.store.setState(patch);
        return;
      }
      // The colour solo and this view exclude each other (its own sync then drops its pattern).
      clearColorSolo(c);
      const s = c.store.getState();
      const shown = s.previewPattern;
      const mine = shown ? SOURCE.get(shown) : undefined;
      // ui-k45: the engine's own stream of the hooping, unless a live edit preview is showing.
      const liveEdit = (shown && !mine) || mine?.live;
      if (c.engine.hoopingPattern && !liveEdit) {
        const key = `${s.activeTab}|${s.doc.revision}|${view}`;
        const placed = streams.get(key);
        if (placed) {
          if (shown !== placed || s.simPattern !== placed) {
            SOURCE.set(placed, { base: placed, live: false, key, engine: { tab: s.activeTab, view } });
            c.store.setState({ previewPattern: placed, simPattern: placed });
          }
          return;
        }
        if (placed === undefined) {
          wanted = { key, index: view, hooping: hoopings[view] };
          void fetchStream();
          // Until it answers, an earlier stream of the same hooping stays (no flicker on edits; the
          // controller drops `previewPattern` after a commit, `simPattern` still holds it).
          const earlier = [shown, s.simPattern].find((p) => {
            const e = p ? SOURCE.get(p)?.engine : undefined;
            return !!e && e.tab === s.activeTab && e.view === view;
          });
          if (earlier) {
            if (shown !== earlier) c.store.setState({ previewPattern: earlier });
            return;
          }
        }
        // placed === null: the engine refused (nothing to sew) — the estimate below shows that.
      }
      if (s.simPattern && SOURCE.has(s.simPattern)) c.store.setState({ simPattern: null });
      const plan = currentPlan(c);
      const part = plan?.engine?.hoopings.find((h) => h.id === hoopings[view].id) ?? plan?.engine?.hoopings[view] ?? null;
      const k = `${view}|${JSON.stringify(hoopings[view])}|${plan?.engine ? 'e' : 'l'}|${hoopings.length}`;
      let base: PatternData | null;
      let live: boolean;
      if (mine && !mine.engine) {
        if (mine.key === k && (mine.live || mine.base === s.pattern)) return;
        base = mine.live ? mine.base : s.pattern;
        live = mine.live;
      } else if (mine) {
        base = s.pattern;
        live = false;
      } else {
        base = shown ?? s.pattern;
        live = !!shown;
      }
      if (!base) return;
      const derived = hoopingViewPattern(base, hoopings, view, part?.outlines ?? null, plan?.engine ?? null);
      SOURCE.set(derived, { base, live, key: k });
      c.store.setState({ previewPattern: derived });
    } finally {
      busy = false;
    }
  };
  const unsubApp = c.store.subscribe((s, prev) => {
    if (s.pattern !== prev.pattern || s.previewPattern !== prev.previewPattern || s.design?.hoopings !== prev.design?.hoopings || s.activeTab !== prev.activeTab || s.doc.revision !== prev.doc.revision) sync();
    // A colour solo switched on ends this view.
    if (s.arrangeDoc.colorSolo && !prev.arrangeDoc.colorSolo && hoopingDoc(c).view !== null) patchHoopingDoc(c, { view: null });
  });
  const st = hoopingStore(c);
  const unsubHooping = st.subscribe((s, prev) => {
    if (s.docs !== prev.docs || s.plan !== prev.plan) sync();
  });
  sync();
  return () => {
    disposed = true;
    unsubApp();
    unsubHooping();
    const s = c.store.getState();
    const patch: { previewPattern?: null; simPattern?: null } = {};
    if (s.previewPattern && SOURCE.has(s.previewPattern)) patch.previewPattern = null;
    if (s.simPattern && SOURCE.has(s.simPattern)) patch.simPattern = null;
    if (Object.keys(patch).length) c.store.setState(patch);
  };
}
