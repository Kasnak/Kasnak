// ui-hooping (K5): "show only this hooping" — the canvas and the simulator show one hooping's
// stitches. The shown pattern (`previewPattern`) is derived from the committed pattern (or a live
// preview) with the other stitches turned into zero-length jumps (same command count, so the
// simulator's indices stay valid). Which stitches belong to the hooping comes from the engine's
// part outlines when it has answered, else from the hoop fields (first hooping holding a stitch).
// The colour solo (CV-11) and this view exclude each other.

import type { Hooping, PatternData } from '@kasnak/engine-api';
import type { Controller } from '../store/controller';
import { clearColorSolo } from '../arrange/threads';
import { filterPattern, frameIndexAt, maskHas, outlineMask, type AreaMask } from './coverage';
import { hoopingFrame } from './geometry';
import { currentPlan } from './plan';
import { hoopingDoc, hoopingStore, patchHoopingDoc } from './state';

/** Patterns this module derived, with what they were made from. */
const SOURCE = new WeakMap<PatternData, { base: PatternData; live: boolean; key: string }>();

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

export function installHoopingView(c: Controller): () => void {
  let busy = false;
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
        if (shown0 && SOURCE.has(shown0)) c.store.setState({ previewPattern: null });
        return;
      }
      // The colour solo and this view exclude each other (its own sync then drops its pattern).
      clearColorSolo(c);
      const s = c.store.getState();
      const shown = s.previewPattern;
      const mine = shown ? SOURCE.get(shown) : undefined;
      const plan = currentPlan(c);
      const part = plan?.engine?.hoopings.find((h) => h.id === hoopings[view].id) ?? plan?.engine?.hoopings[view] ?? null;
      const k = `${view}|${JSON.stringify(hoopings[view])}|${plan?.engine ? 'e' : 'l'}|${hoopings.length}`;
      let base: PatternData | null;
      let live: boolean;
      if (mine) {
        if (mine.key === k && (mine.live || mine.base === s.pattern)) return;
        base = mine.live ? mine.base : s.pattern;
        live = mine.live;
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
    if (s.pattern !== prev.pattern || s.previewPattern !== prev.previewPattern || s.design?.hoopings !== prev.design?.hoopings || s.activeTab !== prev.activeTab) sync();
    // A colour solo switched on ends this view.
    if (s.arrangeDoc.colorSolo && !prev.arrangeDoc.colorSolo && hoopingDoc(c).view !== null) patchHoopingDoc(c, { view: null });
  });
  const st = hoopingStore(c);
  const unsubHooping = st.subscribe((s, prev) => {
    if (s.docs !== prev.docs || s.plan !== prev.plan) sync();
  });
  sync();
  return () => {
    unsubApp();
    unsubHooping();
    const shown = c.store.getState().previewPattern;
    if (shown && SOURCE.has(shown)) c.store.setState({ previewPattern: null });
  };
}
