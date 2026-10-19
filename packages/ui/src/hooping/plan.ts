// ui-hooping (K5): keeps the hooping plan of the shown document current. The UI's estimate
// (`localPlan`, from the planned stitches) is ready at once; the engine's plan (`hoopingPlan`, the
// real split with colour edges and overlap) follows. One engine request at a time; the newest
// document revision wins; nothing is asked while the design has no hoopings.

import type { HoopingPlan } from '@kasnak/engine-api';
import { decodeBuffer } from '../lib/stitchBuffer';
import { errorMessage } from '../lib/format';
import type { Controller } from '../store/controller';
import type { AppState } from '../store/store';
import { localPlan } from './coverage';
import { hoopingStore, type PlanEntry } from './state';

/** The plan entry for what is shown now (null when it belongs to another tab / revision). */
export function currentPlan(c: Controller): PlanEntry | null {
  const s = c.store.getState();
  const p = hoopingStore(c).getState().plan;
  return p && p.tab === s.activeTab && p.revision === s.doc.revision ? p : null;
}

/** Engine plan of the shown revision, if any. */
export function enginePlan(c: Controller): HoopingPlan | null {
  return currentPlan(c)?.engine ?? null;
}

/** Areas no hooping covers: the engine's count, else the estimate's (stitches), else 0. */
export function uncoveredCount(p: PlanEntry | null): number {
  if (!p) return 0;
  if (p.engine) return p.engine.uncovered.length;
  return p.local?.uncovered ?? 0;
}

export function installPlanSync(c: Controller): () => void {
  const st = hoopingStore(c);
  let gen = 0;
  let inflight = false;
  let pending = false;
  let lastLocalKey = '';
  let disposed = false;

  const key = (s: AppState) => `${s.activeTab}:${s.doc.revision}`;

  const updateLocal = () => {
    const s = c.store.getState();
    const hoopings = s.design?.hoopings ?? [];
    if (!hoopings.length || !s.design) {
      if (st.getState().plan) st.setState({ plan: null });
      lastLocalKey = '';
      return;
    }
    const k = `${key(s)}`;
    const cur = st.getState().plan;
    const sameDoc = cur && cur.tab === s.activeTab && cur.revision === s.doc.revision;
    // The pattern follows the design a moment later: recompute when either changed.
    const localKey = `${k}:${s.pattern?.revision ?? -1}:${s.pattern ? s.pattern.buffer.byteLength : 0}`;
    if (sameDoc && localKey === lastLocalKey) return;
    lastLocalKey = localKey;
    const local = s.pattern ? localPlan(decodeBuffer(s.pattern.buffer), hoopings) : null;
    st.setState({ plan: { tab: s.activeTab, revision: s.doc.revision, engine: sameDoc ? cur!.engine : null, local, error: sameDoc ? cur!.error : null } });
  };

  const pump = async () => {
    if (inflight) {
      pending = true;
      return;
    }
    inflight = true;
    try {
      do {
        pending = false;
        const s = c.store.getState();
        const engine = c.engine;
        const hoopings = s.design?.hoopings ?? [];
        if (!engine.hoopingPlan || !hoopings.length) break;
        const cur = st.getState().plan;
        if (cur && cur.tab === s.activeTab && cur.revision === s.doc.revision && (cur.engine || cur.error)) continue;
        const my = ++gen;
        const tab = s.activeTab;
        const revision = s.doc.revision;
        st.setState({ planBusy: true });
        let plan: HoopingPlan | null = null;
        let error: string | null = null;
        try {
          plan = await engine.hoopingPlan();
        } catch (e) {
          error = errorMessage(e);
        }
        if (disposed) return;
        const now = c.store.getState();
        if (my !== gen || now.activeTab !== tab || now.doc.revision !== revision) {
          pending = true;
          continue;
        }
        const prev = st.getState().plan;
        const local = prev && prev.tab === tab && prev.revision === revision ? prev.local : null;
        st.setState({ plan: { tab, revision, engine: plan, local, error } });
      } while (pending);
    } finally {
      inflight = false;
      if (!disposed) st.setState({ planBusy: false });
    }
  };

  const sync = () => {
    updateLocal();
    void pump();
  };

  const unsub = c.store.subscribe((s, prev) => {
    if (s.design !== prev.design || s.pattern !== prev.pattern || s.activeTab !== prev.activeTab || s.doc !== prev.doc) sync();
  });
  sync();
  return () => {
    disposed = true;
    gen++;
    unsub();
  };
}
