// ui-hooping (K5): keeps the hooping plan of the shown document current. The UI's estimate
// (`localPlan`, from the planned stitches) is ready at once; the engine's plan (`hoopingPlan`, the
// real split with colour edges and overlap) follows. One engine request at a time; the newest
// document revision wins; nothing is asked while the design has no hoopings.
//
// ui-k45 (hooping preview): while a hoop is dragged / nudged / turned or the overlap slider moves,
// `installPreviewPlan` asks `hoopingPlan({ hoopings, settings })` for the in-progress values (a copy
// of the design is planned; the document and its history stay as they are): one request in flight,
// the newest values are asked next (throttled by the engine's answer time), answers of an ended
// gesture or another document are dropped. The canvas and the panel show that live plan (the UI
// estimate only until the first answer, or without `hoopingPlan`); after the drop the same answer
// stands for the committed plan when it matches the document (no second engine call).

import type { Hooping, HoopingPlan, HoopingSettings } from '@kasnak/engine-api';
import { decodeBuffer } from '../lib/stitchBuffer';
import { errorMessage } from '../lib/format';
import type { Controller } from '../store/controller';
import type { AppState } from '../store/store';
import { localPlan } from './coverage';
import { designBox, hoopForNew } from './commands';
import { roundPlacement } from './geometry';
import { hoopingSettingsOf, hoopingStore, type HoopingState, type PlanEntry, type PreviewPlanEntry } from './state';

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
        // ui-k45: the live plan that led to this document (a drop / slider commit) is its plan.
        const live = reusablePreview(c);
        if (live) {
          const prev = st.getState().plan;
          st.setState({ plan: { tab, revision, engine: live, local: prev && prev.tab === tab && prev.revision === revision ? prev.local : null, error: null } });
          continue;
        }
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

// ----- ui-k45 (hooping preview): live plans of in-progress hoopings / settings ----------------------

/** Key of a set of hoopings and split settings (placements rounded like a commit rounds them). */
export function previewKey(hoopings: Hooping[], settings: HoopingSettings): string {
  return JSON.stringify([hoopings.map(roundPlacement), settings]);
}

/** Key of what the shown document is now (its hoopings and split settings). */
export function documentPreviewKey(c: Controller): string {
  const d = c.store.getState().design;
  return previewKey(d?.hoopings ?? [], hoopingSettingsOf(d?.settings));
}

/** Is a hoop being dragged / nudged / turned or a split setting previewed in tab `tab`? */
export function gestureActive(h: Pick<HoopingState, 'drag' | 'settingsDraft'>, tab: string): boolean {
  return (!!h.drag && h.drag.tab === tab) || (!!h.settingsDraft && h.settingsDraft.tab === tab);
}

/**
 * The engine plan to show: during a gesture the live preview's (null until it answered — the UI
 * estimate shows meanwhile), else the shown revision's, else the last live plan while the document
 * catches up with it.
 */
export function shownEnginePlan(h: Pick<HoopingState, 'drag' | 'settingsDraft' | 'preview' | 'plan'>, tab: string, revision: number): { plan: HoopingPlan | null; live: boolean } {
  const live = gestureActive(h, tab);
  const p = h.preview && h.preview.tab === tab ? h.preview.plan : null;
  if (live) return { plan: p, live: true };
  const committed = h.plan && h.plan.tab === tab && h.plan.revision === revision ? h.plan.engine : null;
  return { plan: committed ?? p, live: false };
}

export interface PreviewRequest {
  tab: string;
  revision: number;
  key: string;
  payload: { hoopings?: Hooping[]; settings?: HoopingSettings };
}

/** What the live preview should plan now (null when nothing is in progress). */
export function previewRequest(c: Controller): PreviewRequest | null {
  const s = c.store.getState();
  const h = hoopingStore(c).getState();
  const hoopings = s.design?.hoopings ?? [];
  if (!s.design || !hoopings.length) return null;
  const drag = h.drag && h.drag.tab === s.activeTab && hoopings[h.drag.index] ? h.drag : null;
  const draft = h.settingsDraft && h.settingsDraft.tab === s.activeTab ? h.settingsDraft.settings : null;
  if (!drag && !draft) return null;
  const list = drag ? hoopings.map((x, i) => (i === drag.index ? drag.hooping : x)) : hoopings;
  const settings = { ...hoopingSettingsOf(s.design.settings), ...(draft ?? {}) };
  const payload: PreviewRequest['payload'] = {};
  if (drag) payload.hoopings = list;
  if (draft) payload.settings = settings;
  const key = previewKey(list, settings);
  // Back where the document is (or just committed): its own plan answers, nothing to preview.
  if (key === documentPreviewKey(c)) return null;
  return { tab: s.activeTab, revision: s.doc.revision, key, payload };
}

/** The last live plan when it is exactly the shown document (the gesture was committed). */
function reusablePreview(c: Controller): HoopingPlan | null {
  const s = c.store.getState();
  const h = hoopingStore(c).getState();
  const p: PreviewPlanEntry | null = h.preview;
  if (!p || !p.plan || p.tab !== s.activeTab) return null;
  // Asked on this revision or on the one the commit replaced; same hoopings and settings as now.
  if (s.doc.revision - p.revision > 1 || s.doc.revision < p.revision) return null;
  return p.key === documentPreviewKey(c) ? p.plan : null;
}

/** Keep the live plan of drags and setting previews current (installed with the plan sync). */
export function installPreviewPlan(c: Controller): () => void {
  const st = hoopingStore(c);
  let inflight = false;
  let next: PreviewRequest | null = null;
  let lastKey = '';
  /** Bumped when a gesture starts / ends or the document changes under it: older answers are stale. */
  let session = 0;
  let activeOn: string | null = null;
  let disposed = false;
  let syncing = false;

  const pump = async () => {
    if (inflight) return;
    inflight = true;
    st.setState({ previewBusy: true });
    try {
      while (next && !disposed) {
        const req: PreviewRequest = next;
        next = null;
        const engine = c.engine;
        if (!engine.hoopingPlan) break;
        const my = session;
        let plan: HoopingPlan | null = null;
        let error: string | null = null;
        try {
          plan = await engine.hoopingPlan(req.payload);
        } catch (e) {
          error = errorMessage(e);
        }
        if (disposed) return;
        // A gesture that ended (or another document) meanwhile: stale, dropped.
        if (my !== session || c.engine !== engine) continue;
        st.setState({ preview: { tab: req.tab, revision: req.revision, key: req.key, plan, error } });
      }
    } finally {
      inflight = false;
      if (!disposed) st.setState({ previewBusy: false });
    }
  };

  const sync = () => {
    if (syncing || disposed) return;
    syncing = true;
    try {
      const req = c.engine.hoopingPlan ? previewRequest(c) : null;
      if (req) {
        const on = `${req.tab}|${req.revision}`;
        if (activeOn !== on) {
          // A new gesture (or the document changed under it): the estimate until the first answer.
          activeOn = on;
          session++;
          lastKey = '';
          if (st.getState().preview) st.setState({ preview: null });
        }
        if (req.key !== lastKey) {
          lastKey = req.key;
          next = req;
          void pump();
        }
        return;
      }
      if (activeOn !== null) {
        activeOn = null;
        session++;
        next = null;
        lastKey = '';
      }
      // After the gesture the last live plan stays only while it is what the document now is and
      // the committed plan has not replaced it.
      const p = st.getState().preview;
      if (!p) return;
      const s = c.store.getState();
      if (p.tab !== s.activeTab || currentPlan(c)?.engine || p.key !== documentPreviewKey(c)) st.setState({ preview: null });
    } finally {
      syncing = false;
    }
  };

  const unsubApp = c.store.subscribe((s, prev) => {
    if (s.design !== prev.design || s.activeTab !== prev.activeTab || s.doc !== prev.doc) sync();
  });
  const unsubHooping = st.subscribe((s, prev) => {
    if (s.drag !== prev.drag || s.settingsDraft !== prev.settingsDraft || s.plan !== prev.plan) sync();
  });
  sync();
  return () => {
    disposed = true;
    session++;
    unsubApp();
    unsubHooping();
  };
}

const warmed = new WeakSet<object>();

/**
 * Warm the engine's hooping planner when the hooping panel opens, so the first drag is fast (the
 * first `hooping_plan` costs about twice a warm one). Once per document engine; skipped when the
 * plan of the shown revision was already asked for (the plan sync warmed it). A design without
 * hoopings plans one hoop centred on it as a preview (nothing changes). The answer is not used.
 */
export function warmHoopingPlan(c: Controller): void {
  const engine = c.engine;
  const s = c.store.getState();
  if (!engine.hoopingPlan || !s.design || warmed.has(engine)) return;
  warmed.add(engine);
  const h = hoopingStore(c).getState();
  const cur = currentPlan(c);
  if (h.planBusy || cur?.engine || cur?.error) return;
  const hoopings = s.design.hoopings ?? [];
  let preview: { hoopings: Hooping[] } | undefined;
  if (!hoopings.length) {
    const box = designBox(s);
    if (!box) return;
    const center = { x: (box.min.x + box.max.x) / 2, y: (box.min.y + box.max.y) / 2 };
    preview = { hoopings: [{ id: 'warm-up', name: '', hoop: hoopForNew(c), center, rotation_deg: 0 }] };
  }
  void engine.hoopingPlan(preview).catch(() => undefined);
}
