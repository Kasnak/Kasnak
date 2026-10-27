// ui-hooping (K5): every multi-hooping change as one labelled undo step (`set_hoopings` /
// `set_settings`), plus the mode, selection and view of the hooping panel.

import type { Design, DesignSettings, Hoop, Hooping, HoopingSettings, Rect } from '@kasnak/engine-api';
import { cmdLabel, type LabelArgs } from '../app/labels';
import { unionRects } from '../lib/geometry';
import { decodeBuffer, CMD_STITCH } from '../lib/stitchBuffer';
import { fitRect } from '../lib/view';
import { currentHoop, type AppState } from '../store/store';
import type { Controller } from '../store/controller';
import { frameBox, hoopingFrame, normalizeRotation, roundPlacement } from './geometry';
import { autoLayout, hoopingsFromCells, layoutOverlap, nextPlacement, repeatLayout, type PointSet, type RepeatParams } from './layout';
import { HOOPING_FN, HOOPING_SETTING, hoopingDoc, hoopingSettingsOf, hoopingStore, patchHoopingDoc, type HoopingPrefs } from './state';
import { closeFunctionPanel, functionPanelStore, isFunctionPanelOpen, setFunctionPanelCollapsed } from '../functions/functionPanel';

export const EMPTY_HOOPINGS: Hooping[] = [];

export function designHoopings(s: Pick<AppState, 'design'>): Hooping[] {
  return s.design?.hoopings ?? EMPTY_HOOPINGS;
}

/** Box of the stitched objects (guides and hidden objects left out), or null. */
export function designBox(s: Pick<AppState, 'design' | 'bounds'>): Rect | null {
  const objs = s.design?.objects ?? [];
  return unionRects(objs.filter((o) => o.visible && !o.guide).map((o) => s.bounds[o.id]).filter((r): r is Rect => !!r));
}

/** Does the design fit the hoop as it is or turned 90°? (true without a design or a hoop.) */
export function designFitsHoop(s: AppState): boolean {
  const hoop = currentHoop(s);
  const b = designBox(s);
  if (!hoop || !b) return true;
  const w = b.max.x - b.min.x;
  const h = b.max.y - b.min.y;
  const fits = (fw: number, fh: number) => {
    if (hoop.shape === 'oval') {
      const a = hoop.width / 2;
      const c = hoop.height / 2;
      return (fw / 2 / a) ** 2 + (fh / 2 / c) ** 2 <= 1 + 1e-6;
    }
    return fw <= hoop.width + 1e-6 && fh <= hoop.height + 1e-6;
  };
  return fits(w, h) || fits(h, w);
}

/** The hoop new hoopings and the auto layout use: the panel's choice, else the design's hoop. */
export function hoopForNew(c: Controller): Hoop {
  const s = c.store.getState();
  return hoopingStore(c).getState().prefs.hoop ?? currentHoop(s) ?? { id: 'default', name: '100 × 100 mm', width: 100, height: 100 };
}

/** Stitch positions inside the objects' boxes (basting and marks outside the design left out), at most ~20k. */
export function layoutPoints(s: Pick<AppState, 'design' | 'bounds' | 'pattern'>): PointSet | null {
  if (!s.pattern) return null;
  const d = decodeBuffer(s.pattern.buffer);
  const rects = (s.design?.objects ?? []).filter((o) => o.visible && !o.guide).map((o) => s.bounds[o.id]).filter((r): r is Rect => !!r);
  let stitches = 0;
  for (let i = 0; i < d.count; i++) if (d.kind[i] === CMD_STITCH) stitches++;
  const every = Math.max(1, Math.ceil(stitches / 20000));
  const xs: number[] = [];
  const ys: number[] = [];
  let k = 0;
  for (let i = 0; i < d.count; i++) {
    if (d.kind[i] !== CMD_STITCH) continue;
    if (k++ % every !== 0) continue;
    const x = d.x[i];
    const y = d.y[i];
    if (rects.length && !rects.some((r) => x >= r.min.x - 0.5 && x <= r.max.x + 0.5 && y >= r.min.y - 0.5 && y <= r.max.y + 0.5)) continue;
    xs.push(x);
    ys.push(y);
  }
  return { x: xs, y: ys, count: xs.length };
}

/** Replace the hoopings as one undo step (no step when nothing changes). */
export function setHoopings(c: Controller, build: (cur: Hooping[], d: Design) => Hooping[] | null, labelKey: string, args?: LabelArgs): Promise<boolean> {
  return c.exec((d) => {
    const cur = d.hoopings ?? [];
    const next = build(cur, d);
    if (!next) return null;
    const rounded = next.map(roundPlacement);
    if (JSON.stringify(rounded) === JSON.stringify(cur)) return null;
    return c.batch([{ type: 'set_hoopings', hoopings: rounded }], cmdLabel(labelKey, args));
  });
}

// ----- layouts -------------------------------------------------------------------------------------------

/** HO-07: the fewest hoopings covering the design, with the panel's hoop. One undo step. */
export async function autoLayoutHoopings(c: Controller): Promise<boolean> {
  const s = c.store.getState();
  const box = designBox(s);
  if (!s.design || !box) {
    c.toast('info', c.t('hooping.toast.empty'));
    return false;
  }
  const hoop = hoopForNew(c);
  const settings = hoopingSettingsOf(s.design.settings);
  const res = autoLayout({ box, points: layoutPoints(s), hoop, overlap: layoutOverlap(settings.overlap) });
  const next = hoopingsFromCells(res.cells, hoop);
  const ok = await setHoopings(c, () => next, 'hooping.cmd.auto', { count: next.length });
  if (ok) {
    patchHoopingDoc(c, { selected: null, view: null });
    if (hoopingDoc(c).mode) fitHoopingsInView(c);
    c.toast('success', c.t(res.rotation ? 'hooping.toast.autoTurned' : 'hooping.toast.auto', { count: next.length }));
  }
  return ok;
}

/** Add one hooping next to the last (or on the design). One undo step; the new one is selected. */
export async function addHooping(c: Controller): Promise<boolean> {
  const s = c.store.getState();
  const hoop = hoopForNew(c);
  const settings = hoopingSettingsOf(s.design?.settings);
  const cur = designHoopings(s);
  const cell = nextPlacement(cur, hoop, designBox(s), layoutOverlap(settings.overlap));
  const ok = await setHoopings(c, (h) => [...h, ...hoopingsFromCells([cell], hoop)], 'hooping.cmd.add');
  if (ok) patchHoopingDoc(c, { selected: designHoopings(c.store.getState()).length - 1 });
  return ok;
}

export async function removeHooping(c: Controller, index: number): Promise<boolean> {
  const ok = await setHoopings(c, (h) => (index >= 0 && index < h.length ? h.filter((_, i) => i !== index) : null), 'hooping.cmd.remove');
  if (ok) {
    const n = designHoopings(c.store.getState()).length;
    const doc = hoopingDoc(c);
    patchHoopingDoc(c, { selected: n ? Math.min(index, n - 1) : null, view: doc.view === index ? null : doc.view !== null && doc.view > index ? doc.view - 1 : doc.view });
  }
  return ok;
}

/** Back to one hoop: every hooping removed (one undo step). */
export async function clearHoopings(c: Controller): Promise<boolean> {
  const ok = await setHoopings(c, (h) => (h.length ? [] : null), 'hooping.cmd.clear');
  if (ok) patchHoopingDoc(c, { selected: null, view: null });
  return ok;
}

/** Update one hooping (move, turn, hoop, name). */
export function updateHooping(c: Controller, index: number, patch: Partial<Hooping>, labelKey: string): Promise<boolean> {
  return setHoopings(c, (h) => (index >= 0 && index < h.length ? h.map((x, i) => (i === index ? { ...x, ...patch } : x)) : null), labelKey);
}

export function moveHoopingTo(c: Controller, index: number, center: { x: number; y: number }): Promise<boolean> {
  return updateHooping(c, index, { center }, 'hooping.cmd.move');
}

export function rotateHoopingTo(c: Controller, index: number, deg: number): Promise<boolean> {
  return updateHooping(c, index, { rotation_deg: normalizeRotation(deg) }, 'hooping.cmd.rotate');
}

export function turnHooping90(c: Controller, index: number): Promise<boolean> {
  const h = designHoopings(c.store.getState())[index];
  if (!h) return Promise.resolve(false);
  return rotateHoopingTo(c, index, h.rotation_deg + 90);
}

export function setHoopingHoop(c: Controller, index: number, hoop: Hoop): Promise<boolean> {
  return updateHooping(c, index, { hoop: { ...hoop } }, 'hooping.cmd.hoop');
}

export function renameHooping(c: Controller, index: number, name: string): Promise<boolean> {
  return updateHooping(c, index, { name: name.trim().slice(0, 60) }, 'hooping.cmd.rename');
}

/** Sew a hooping one place earlier (-1) or later (+1). */
export async function moveHoopingOrder(c: Controller, index: number, dir: -1 | 1): Promise<boolean> {
  const to = index + dir;
  const ok = await setHoopings(
    c,
    (h) => {
      if (index < 0 || index >= h.length || to < 0 || to >= h.length) return null;
      const next = h.slice();
      [next[index], next[to]] = [next[to], next[index]];
      return next;
    },
    'hooping.cmd.order',
  );
  if (ok) {
    const doc = hoopingDoc(c);
    const swap = (v: number | null) => (v === index ? to : v === to ? index : v);
    patchHoopingDoc(c, { selected: swap(doc.selected), view: swap(doc.view) });
  }
  return ok;
}

/** The base of a repeat: the selected hooping, else the first, else the design's hoop on the design. */
export function repeatBase(c: Controller): Hooping {
  const s = c.store.getState();
  const list = designHoopings(s);
  const sel = hoopingDoc(c).selected;
  const base = (sel !== null ? list[sel] : undefined) ?? list[0];
  if (base) return base;
  const box = designBox(s);
  const hoop = hoopForNew(c);
  const cell = nextPlacement([], hoop, box, 0);
  // Start at the left / top end of the design so the repeat runs along it.
  const center = box ? { x: box.min.x + hoop.width / 2, y: (box.min.y + box.max.y) / 2 } : cell.center;
  return { ...hoopingsFromCells([{ center, rotation_deg: 0 }], hoop)[0] };
}

/** HO-11: replace the hoopings by a repeat of the base hooping. One undo step. */
export async function applyRepeat(c: Controller, params: RepeatParams): Promise<boolean> {
  const base = repeatBase(c);
  const next = repeatLayout(base, params);
  const ok = await setHoopings(c, () => next, 'hooping.cmd.repeat', { count: next.length });
  if (ok) {
    patchHoopingDoc(c, { selected: 0, view: null });
    if (hoopingDoc(c).mode) fitHoopingsInView(c);
  }
  return ok;
}

// ----- settings (HO-08, HO-09, HO-10) ---------------------------------------------------------------------

export function setHoopingSettings(c: Controller, patch: Partial<HoopingSettings>): Promise<boolean> {
  return c.exec((d) => {
    const cur = hoopingSettingsOf(d.settings);
    const next = { ...cur, ...patch };
    if (JSON.stringify(next) === JSON.stringify(cur)) return null;
    return c.batch([{ type: 'set_settings', settings: { ...d.settings, hooping: next } }], cmdLabel('hooping.cmd.settings'));
  });
}

/**
 * ui-k45 (hooping preview): show split settings live (the overlap slider moving): the engine plans
 * a copy with them (plan.ts, `installPreviewPlan`); nothing is committed until `setHoopingSettings`.
 */
export function previewHoopingSettings(c: Controller, patch: Partial<HoopingSettings>): void {
  const st = hoopingStore(c);
  const tab = c.store.getState().activeTab;
  const cur = st.getState().settingsDraft;
  st.setState({ settingsDraft: { tab, settings: { ...(cur && cur.tab === tab ? cur.settings : {}), ...patch } } });
}

/** End a settings preview (after its commit, or cancelled). */
export function endHoopingSettingsPreview(c: Controller): void {
  const st = hoopingStore(c);
  if (st.getState().settingsDraft) st.setState({ settingsDraft: null });
}

/** Commit previewed split settings as one step, then end the preview. */
export async function commitHoopingSettings(c: Controller, patch: Partial<HoopingSettings>): Promise<boolean> {
  try {
    return await setHoopingSettings(c, patch);
  } finally {
    endHoopingSettingsPreview(c);
  }
}

export function setBasting(c: Controller, basting: NonNullable<DesignSettings['basting']>): Promise<boolean> {
  return c.exec((d) => {
    if ((d.settings.basting ?? 'off') === basting) return null;
    return c.batch([{ type: 'set_settings', settings: { ...d.settings, basting } }], cmdLabel('hooping.cmd.basting'));
  });
}

export function setBastingMargin(c: Controller, margin: number): Promise<boolean> {
  return c.exec((d) => {
    if ((d.settings.basting_margin ?? 5) === margin) return null;
    return c.batch([{ type: 'set_settings', settings: { ...d.settings, basting_margin: margin } }], cmdLabel('hooping.cmd.bastingMargin'));
  });
}

/** Live preview of a basting distance (the engine's pattern with it, nothing committed). */
export function previewBastingMargin(c: Controller, margin: number): void {
  const d = c.store.getState().design;
  if (!d) return;
  c.preview({ type: 'set_settings', settings: { ...d.settings, basting_margin: margin } });
}

// ----- mode, selection, view -----------------------------------------------------------------------------

export function hoopingModeOn(c: Controller): boolean {
  return hoopingDoc(c).mode;
}

/**
 * ui-fn (hooping/roster/font): width (px) the function panel with the hooping settings covers at the
 * right of the canvas while the mode is on (it lies over the canvas; nothing when hidden behind its tab).
 */
export function panelReserve(c: Controller): number {
  const w = c.store.getState().viewport.width;
  if (!hoopingDoc(c).mode || w < 760) return 0;
  const fn = functionPanelStore(c).getState();
  if (fn.current?.id === HOOPING_FN && fn.collapsed) return 0;
  return Math.min(fn.width, w * 0.5);
}

/** Fit the view to the design and every hooping (left of the function panel while it is shown). */
export function fitHoopingsInView(c: Controller): void {
  const s = c.store.getState();
  const rects = designHoopings(s).map((h) => frameBox(hoopingFrame(h)));
  const box = designBox(s);
  const r = unionRects(box ? [...rects, box] : rects);
  if (!r) return;
  const reserve = panelReserve(c);
  const v = fitRect(r, { width: s.viewport.width - reserve, height: s.viewport.height }, 48);
  c.setView({ ...v, centerX: v.centerX + reserve / 2 / v.zoom });
}

/** ui-fn (hooping/roster/font): bring the hooping settings back when they are hidden behind their tab. */
export function showHoopingPanel(c: Controller): void {
  if (isFunctionPanelOpen(c, HOOPING_FN)) setFunctionPanelCollapsed(c, false);
}

/** Hooping mode on: its settings open in the function panel (functions.tsx follows the mode). */
export function enterHoopingMode(c: Controller): void {
  if (!c.store.getState().design) return;
  if (c.store.getState().simulator.open) c.openSimulator(false);
  patchHoopingDoc(c, { mode: true });
  showHoopingPanel(c);
  fitHoopingsInView(c);
}

export function exitHoopingMode(c: Controller): void {
  patchHoopingDoc(c, { mode: false, selected: null, view: null });
  hoopingStore(c).setState({ drag: null, repeatOpen: false, repeatPreview: null, settingsDraft: null });
  closeFunctionPanel(c, HOOPING_FN);
}

export function toggleHoopingMode(c: Controller): void {
  if (hoopingModeOn(c)) exitHoopingMode(c);
  else enterHoopingMode(c);
}

/** "Split over several hoopings": hooping mode, with an automatic layout when there is none yet. */
export async function splitOverHoopings(c: Controller): Promise<boolean> {
  enterHoopingMode(c);
  if (designHoopings(c.store.getState()).length) return true;
  return autoLayoutHoopings(c);
}

export function selectHooping(c: Controller, index: number | null): void {
  patchHoopingDoc(c, { selected: index });
}

/** Show only this hooping's stitches (null = all). */
export function viewHooping(c: Controller, index: number | null): void {
  patchHoopingDoc(c, { view: index });
}

/** Sew-out preview of one hooping: its stitches alone in the simulator. */
export function simulateHooping(c: Controller, index: number): void {
  patchHoopingDoc(c, { view: index, selected: index });
  c.openSimulator(true);
}

/** Toggle the hoop template grid (HO-06); remembered (`ui.hooping`). */
export function setTemplateGrid(c: Controller, on: boolean): void {
  const st = hoopingStore(c);
  const prefs = { ...st.getState().prefs, template: on };
  st.setState({ prefs });
  void c.root.host.saveSetting(HOOPING_SETTING, prefs).catch(() => undefined);
}

/** The hoop for new hoopings / auto layout (remembered). */
export function setNewHoop(c: Controller, hoop: Hoop | null): void {
  const st = hoopingStore(c);
  const prefs = { ...st.getState().prefs, hoop: hoop ? { ...hoop } : null };
  st.setState({ prefs });
  void c.root.host.saveSetting(HOOPING_SETTING, prefs).catch(() => undefined);
}

export function setRepeatPrefs(c: Controller, repeat: Partial<HoopingPrefs['repeat']>): void {
  const st = hoopingStore(c);
  const prefs = { ...st.getState().prefs, repeat: { ...st.getState().prefs.repeat, ...repeat } };
  st.setState({ prefs });
  void c.root.host.saveSetting(HOOPING_SETTING, prefs).catch(() => undefined);
}

