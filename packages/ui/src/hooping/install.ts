// ui-hooping (K5) runtime glue, installed once per app by the canvas layer (HoopingOverlay) and
// callable from tests: stored preferences, the plan sync and the live plan of drags / setting
// previews (ui-k45), the "show only this hooping" view, the per-tab state kept valid, the "Split
// over several hoopings" suggestion, the mode's keys (Esc, Delete, arrow-key nudge) and (ui-fn
// (hooping/roster/font)) the function panel that follows the mode (functions.tsx).

import type { Controller } from '../store/controller';
import { loadHoopPrefs } from '../lib/userHoops';
import { designFitsHoop, designHoopings, exitHoopingMode, moveHoopingTo, removeHooping, selectHooping, splitOverHoopings } from './commands';
import { installHoopingFunction } from './functions';
import { installPlanSync, installPreviewPlan } from './plan';
import { HOOPING_SETTING, hoopingDoc, hoopingStore, patchHoopingDoc, sanitizeHoopingPrefs } from './state';
import { installHoopingView } from './view';

/** Read the stored preferences (template grid, hoop for new hoopings, repeat values). */
export async function loadHoopingPrefs(c: Controller): Promise<void> {
  let v: unknown = null;
  try {
    v = await c.root.host.loadSetting<unknown>(HOOPING_SETTING);
  } catch {
    v = null;
  }
  const st = hoopingStore(c);
  st.setState({ prefs: sanitizeHoopingPrefs(v), prefsLoaded: true });
}

function isTyping(t: EventTarget | null): boolean {
  const el = t as HTMLElement | null;
  if (!el?.tagName) return false;
  if (el.isContentEditable || el.tagName === 'TEXTAREA' || el.tagName === 'SELECT') return true;
  if (el.tagName !== 'INPUT') return false;
  return !['checkbox', 'radio', 'range', 'button', 'color'].includes((el as HTMLInputElement).type);
}

/** Nudge delay: arrow presses within this time are one undo step. */
export const NUDGE_COMMIT_MS = 600;

/** The mode's keys (window, capture phase, so they win over the editor's own shortcuts). */
export function installHoopingKeys(c: Controller): () => void {
  const st = hoopingStore(c);
  let timer: ReturnType<typeof setTimeout> | null = null;

  const commitNudge = async () => {
    timer = null;
    const d = st.getState().drag;
    if (!d || d.kind !== 'nudge') return;
    await moveHoopingTo(c, d.index, d.hooping.center);
    if (st.getState().drag === d) st.setState({ drag: null });
  };

  const onKey = (e: KeyboardEvent) => {
    if (e.defaultPrevented || isTyping(e.target)) return;
    const s = c.store.getState();
    if (s.dialog) return;
    const doc = hoopingDoc(c);
    if (!doc.mode) return;
    const consume = () => {
      e.preventDefault();
      e.stopPropagation();
    };
    if (e.key === 'Escape') {
      if (s.toolPreview || s.dragTransform || s.pointPick || s.simulator.open) return;
      const h = st.getState();
      consume();
      if (h.drag && h.drag.kind !== 'nudge') st.setState({ drag: null });
      else if (h.repeatOpen) st.setState({ repeatOpen: false, repeatPreview: null });
      else if (doc.selected !== null) selectHooping(c, null);
      else exitHoopingMode(c);
      return;
    }
    const index = doc.selected;
    const list = designHoopings(s);
    if (index === null || !list[index]) return;
    if ((e.key === 'Delete' || e.key === 'Backspace') && !e.ctrlKey && !e.metaKey && !e.altKey) {
      consume();
      void removeHooping(c, index);
      return;
    }
    const dirs: Record<string, [number, number]> = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] };
    const dir = dirs[e.key];
    if (!dir || e.ctrlKey || e.metaKey || s.simulator.open) return;
    consume();
    const step = e.shiftKey ? 10 : e.altKey ? 0.1 : 1;
    const cur = st.getState().drag;
    const base = cur && cur.kind === 'nudge' && cur.index === index && cur.tab === s.activeTab ? cur.hooping : list[index];
    st.setState({ drag: { tab: s.activeTab, index, kind: 'nudge', hooping: { ...base, center: { x: base.center.x + dir[0] * step, y: base.center.y + dir[1] * step } } } });
    if (timer) clearTimeout(timer);
    timer = setTimeout(() => void commitNudge(), NUDGE_COMMIT_MS);
  };
  window.addEventListener('keydown', onKey, true);
  return () => {
    window.removeEventListener('keydown', onKey, true);
    if (timer) {
      clearTimeout(timer);
      void commitNudge();
    }
  };
}

/** HO-07: when the design stops fitting its hoop (even turned), offer to split it (once per change). */
export function installSplitSuggestion(c: Controller): () => void {
  const fitsByTab = new Map<string, boolean>();
  return c.store.subscribe((s, prev) => {
    if (s.bounds === prev.bounds && s.design?.settings === prev.design?.settings && s.design?.hoopings === prev.design?.hoopings && s.machines === prev.machines && s.ready === prev.ready && s.activeTab === prev.activeTab) return;
    if (!s.ready || !s.design) return;
    // (A design whose boxes have not arrived yet counts as fitting: the toast comes with the boxes.)
    const fits = (s.design.hoopings?.length ?? 0) > 0 || !s.design.objects.length || designFitsHoop(s);
    const was = fitsByTab.get(s.activeTab) ?? true;
    fitsByTab.set(s.activeTab, fits);
    const text = c.t('hooping.suggest.text');
    if (!fits && was && !hoopingDoc(c).mode) c.toast('warning', text, { label: c.t('hooping.suggest.action'), run: () => void splitOverHoopings(c) });
    // Split (or fitting again): the offer is out of date.
    if (fits && !was) for (const t of s.toasts.filter((x) => x.message === text)) c.dismissToast(t.id);
  });
}

/** Keep the per-tab state valid (indices after undo, drags of another tab). */
export function installDocSync(c: Controller): () => void {
  const st = hoopingStore(c);
  return c.store.subscribe((s, prev) => {
    if (s.activeTab !== prev.activeTab) st.setState({ drag: null, repeatOpen: false, repeatPreview: null, settingsDraft: null });
    if (s.design?.hoopings === prev.design?.hoopings && s.activeTab === prev.activeTab) return;
    const n = s.design?.hoopings?.length ?? 0;
    const doc = hoopingDoc(c);
    const fix = (v: number | null) => (v !== null && v >= n ? null : v);
    if (fix(doc.selected) !== doc.selected || fix(doc.view) !== doc.view) patchHoopingDoc(c, { selected: fix(doc.selected), view: fix(doc.view) });
    // A drag shown for a placement that has been committed (or undone) ends.
    const d = st.getState().drag;
    if (d && d.kind !== 'nudge' && s.design?.hoopings !== prev.design?.hoopings) st.setState({ drag: null });
  });
}

const installed = new WeakMap<Controller, { count: number; uninstall: () => void }>();

/** Install everything once per controller (reference counted: StrictMode mounts twice). */
export function installHooping(c: Controller): () => void {
  const cur = installed.get(c);
  if (cur) {
    cur.count++;
    return () => release(c);
  }
  loadHoopPrefs(c);
  if (!hoopingStore(c).getState().prefsLoaded) void loadHoopingPrefs(c);
  const parts = [installPlanSync(c), installPreviewPlan(c), installHoopingView(c), installDocSync(c), installSplitSuggestion(c), installHoopingKeys(c), installHoopingFunction(c)];
  installed.set(c, { count: 1, uninstall: () => parts.forEach((u) => u()) });
  return () => release(c);
}

function release(c: Controller): void {
  const cur = installed.get(c);
  if (!cur) return;
  cur.count--;
  if (cur.count > 0) return;
  installed.delete(c);
  cur.uninstall();
}
