// wave Z (D-66): the issues behind the status bar's checks button — the engine's validation
// warnings with their fixes (shell/fixes.ts), hiding, "Fix all" and going through them one by one.
//
//   - a fix is one undo step; when validation afterwards is worse or unchanged for its issue it is
//     taken back (undo) and not offered again for that issue (`refused`, for the session);
//   - "Fix all" batches every visible issue's usual fix (the first offered one with a command) into
//     one undo step, built in slices so the window stays responsive; taken back when it did not
//     lower the number of issues; hidden issues are never touched;
//   - hidden issues: `Design.hidden_issues` (code + object), written with `set_hidden_issues`; an
//     issue counts as hidden when the engine says so or the design lists it;
//   - going through issues: the current one's object is selected, the view zooms to the place
//     (stitches at fault, else the object, else the point; at least 10 mm across) and the canvas
//     layer (IssuesCanvas.tsx) fades the rest.

import { useMemo } from 'react';
import { createStore, type StoreApi } from 'zustand/vanilla';
import { useStore } from 'zustand';
import type { Command, Design, HiddenIssue, PatternData, Point, Rect, Warning } from '@kasnak/engine-api';
import type { Controller } from '../store/controller';
import type { AppState } from '../store/store';
import { useApp, useController } from '../app/context';
import { cmdLabel } from '../app/labels';
import { fixesFor, type Fix } from '../shell/fixes';
import { editStitchesAt } from '../tools/reshapeTool';
import { fitRect } from '../lib/view';
import { CMD_STITCH, decodeBuffer, type DecodedStitches } from '../lib/stitchBuffer';

export interface IssuesState {
  /** Issue pointed at in the list (`issueKey`): lit on the canvas. */
  hover: string | null;
  /** Going through the issues: the current one (`issueKey`) and its place in the list. */
  step: { key: string; index: number } | null;
  /** Fixes taken back (`issueId` → fix ids): not offered again. */
  refused: Record<string, string[]>;
  showHidden: boolean;
  fixingAll: boolean;
  /** "Connect gaps" preview: trims that would be sewn across instead (design mm). */
  gaps: { from: Point; to: Point }[] | null;
}

const stores = new WeakMap<Controller, StoreApi<IssuesState>>();

export function issuesStore(c: Controller): StoreApi<IssuesState> {
  let s = stores.get(c);
  if (!s) {
    const st = createStore<IssuesState>()(() => ({ hover: null, step: null, refused: {}, showHidden: false, fixingAll: false, gaps: null }));
    // another tab: its own issues
    c.store.subscribe((a, b) => {
      if (a.activeTab !== b.activeTab) st.setState({ hover: null, step: null, gaps: null });
    });
    stores.set(c, st);
    s = st;
  }
  return s;
}

export function useIssuesState<T>(selector: (s: IssuesState) => T): T {
  return useStore(issuesStore(useController()), selector);
}

/** The issue as `Design.hidden_issues` names it. */
export const issueId = (w: Pick<Warning, 'code' | 'object'>) => `${w.code}|${w.object ?? ''}`;
/** One row of the list (several issues can share code and object). */
export const issueKey = (w: Warning) => `${issueId(w)}|${w.stitches?.[0] ?? ''}|${w.position ? `${w.position.x.toFixed(2)},${w.position.y.toFixed(2)}` : ''}`;

const sameHidden = (h: HiddenIssue, w: Pick<Warning, 'code' | 'object'>) => h.code === w.code && (h.object ?? null) === (w.object ?? null);

export function isHidden(d: Design | null | undefined, w: Warning): boolean {
  return !!w.hidden || !!d?.hidden_issues?.some((h) => sameHidden(h, w));
}

export function splitIssues(s: Pick<AppState, 'warnings' | 'design'>): { visible: Warning[]; hidden: Warning[] } {
  const visible: Warning[] = [];
  const hidden: Warning[] = [];
  for (const w of s.warnings) (isHidden(s.design, w) ? hidden : visible).push(w);
  return { visible, hidden };
}

export function useIssues(): { visible: Warning[]; hidden: Warning[] } {
  const warnings = useApp((s) => s.warnings);
  const design = useApp((s) => s.design);
  return useMemo(() => splitIssues({ warnings, design }), [warnings, design]);
}

/** The canvas markers' issues: the visible ones, plus the hidden ones (`hidden: true`, greyed) while "Show hidden" is on. */
export function useMarkerIssues(): Warning[] {
  const { visible, hidden } = useIssues();
  const showHidden = useIssuesState((s) => s.showHidden);
  return useMemo(() => (showHidden ? [...visible, ...hidden.map((w) => ({ ...w, hidden: true }))] : visible), [visible, hidden, showHidden]);
}

/** Fixes that only select or show: never taken back. */
const NAV_FIXES = new Set(['select', 'show', 'designSettings', 'fixByHand']);
/** Fixes that check themselves: the engine keeps the change only when it lowers the stacks (D-93), so they stay when the document changed. */
const SELF_CHECKED_FIXES = new Set(['reduceThreadStacks']);

/** The fixes the list offers for `w`, the usual one first: no refused ones, no plain "select". */
export function offeredFixes(c: Controller, w: Warning, all: readonly Warning[]): Fix[] {
  const refused = issuesStore(c).getState().refused[issueId(w)] ?? [];
  const out = fixesFor(c, w, all).filter((f) => f.id !== 'select' && f.id !== 'show' && !refused.includes(f.id));
  const id = w.object;
  if (id && w.stitches) {
    out.push({
      id: 'fixByHand',
      label: 'issues.fixByHand',
      hint: 'issues.fixByHandHint',
      run: () => {
        // Edit points on the object, its needle points at fault selected
        editStitchesAt(c, id, w.stitches ?? null);
        zoomToIssue(c, w);
      },
    });
  }
  return out;
}

function counts(c: Controller, w: Warning): { same: number; total: number } {
  const { visible } = splitIssues(c.store.getState());
  return { same: visible.filter((x) => issueId(x) === issueId(w)).length, total: visible.length };
}

function refuse(c: Controller, w: Warning, fixId: string): void {
  const st = issuesStore(c);
  const id = issueId(w);
  const cur = st.getState().refused;
  st.setState({ refused: { ...cur, [id]: [...(cur[id] ?? []), fixId] } });
}

/**
 * Run `fix` for `w`. A fix that changes the design is taken back when the issue is still there as
 * often as before or the design has more issues afterwards; it is not offered again for `w`.
 * Resolves true when the fix stays.
 */
export async function applyFix(c: Controller, w: Warning, fix: Fix): Promise<boolean> {
  if (NAV_FIXES.has(fix.id)) {
    await fix.run();
    return true;
  }
  await c.settled();
  const rev = c.store.getState().doc.revision;
  const before = counts(c, w);
  await fix.run();
  await c.settled();
  if (c.store.getState().doc.revision === rev) {
    refuse(c, w, fix.id);
    return false;
  }
  if (SELF_CHECKED_FIXES.has(fix.id)) return true;
  const after = counts(c, w);
  if (after.same < before.same && after.total <= before.total) return true;
  await c.undo();
  await c.settled();
  refuse(c, w, fix.id);
  c.toast('info', c.t('issues.fixUndone', { fix: c.t(fix.label) }));
  return false;
}

/** The design after `cmd`, for the commands "Fix all" builds next (only what fixes produce). */
export function applyLocal(d: Design, cmd: Command): Design {
  switch (cmd.type) {
    case 'batch':
      return cmd.commands.reduce(applyLocal, d);
    case 'update_object':
      return { ...d, objects: d.objects.map((o) => (o.id === cmd.object.id ? cmd.object : o)) };
    case 'remove_objects':
      return { ...d, objects: d.objects.filter((o) => !cmd.ids.includes(o.id)) };
    case 'set_settings':
      return { ...d, settings: cmd.settings };
    case 'set_backdrop':
      return { ...d, backdrop: cmd.backdrop };
    default:
      return d;
  }
}

const tick = () => new Promise<void>((r) => setTimeout(r, 0));

/**
 * Every visible issue's usual fix as one undo step, plus one more when the design must be
 * re-sequenced (auto-sequence is an engine action, not a command); taken back when it did not help.
 */
export async function fixAll(c: Controller): Promise<void> {
  const st = issuesStore(c);
  if (st.getState().fixingAll) return;
  st.setState({ fixingAll: true });
  try {
    await c.settled();
    const s = c.store.getState();
    if (!s.design) return;
    const { visible } = splitIssues(s);
    let d = s.design;
    const commands: Command[] = [];
    let resequence = false;
    for (let i = 0; i < visible.length; i++) {
      const fix = offeredFixes(c, visible[i], visible)[0];
      const cmd = fix?.build?.(d);
      if (cmd) {
        commands.push(cmd);
        d = applyLocal(d, cmd);
      } else if (fix?.id === 'autoSequence') resequence = true;
      if (i % 16 === 15) await tick(); // keep the window responsive on long lists
    }
    if (!commands.length && !resequence) {
      c.toast('info', c.t('issues.fixAllNone'));
      return;
    }
    let steps = 0;
    if (commands.length) {
      if (!(await c.exec(() => c.batch(commands, cmdLabel('issues.cmd.fixAll'))))) return;
      steps++;
    }
    if (resequence) {
      await c.autoSequence();
      steps++;
    }
    await c.settled();
    if (splitIssues(c.store.getState()).visible.length < visible.length) return;
    for (let k = 0; k < steps; k++) await c.undo();
    await c.settled();
    c.toast('info', c.t('issues.fixAllUndone'));
  } finally {
    st.setState({ fixingAll: false });
  }
}

/** Hide (or show again) `w`: one undo step. */
export function setIssueHidden(c: Controller, w: Warning, hide: boolean): Promise<boolean> {
  return c.exec((d) => {
    const list = d.hidden_issues ?? [];
    if (list.some((h) => sameHidden(h, w)) === hide) return null;
    const hidden = hide ? [...list, { code: w.code, object: w.object ?? null }] : list.filter((h) => !sameHidden(h, w));
    return c.batch([{ type: 'set_hidden_issues', hidden }], cmdLabel(hide ? 'issues.cmd.hide' : 'issues.cmd.unhide'));
  });
}

// ----- the place of an issue ------------------------------------------------------------------------

const decoded = new WeakMap<ArrayBuffer, DecodedStitches>();

function decodedOf(p: PatternData): DecodedStitches {
  let d = decoded.get(p.buffer);
  if (!d) {
    d = decodeBuffer(p.buffer);
    decoded.set(p.buffer, d);
  }
  return d;
}

/** The faulty stitch segments of `w` (design mm), from the stitch before the range to its end. */
export function faultySegments(pattern: PatternData | null, w: Warning): [Point, Point][] {
  if (!pattern || !w.stitches) return [];
  const d = decodedOf(pattern);
  const [a, b] = w.stitches;
  const out: [Point, Point][] = [];
  for (let i = Math.max(1, a); i < Math.min(b, d.count); i++) {
    if (d.kind[i] !== CMD_STITCH) continue;
    out.push([
      { x: d.x[i - 1], y: d.y[i - 1] },
      { x: d.x[i], y: d.y[i] },
    ]);
  }
  return out;
}

/** Where `w` is (at least `min` mm across), or null for a design-wide issue without a place. */
export function issuePlace(s: Pick<AppState, 'pattern' | 'bounds'>, w: Warning, min = 10): Rect | null {
  const pts = faultySegments(s.pattern, w).flat();
  let r: Rect | null = null;
  if (pts.length) {
    r = { min: { x: Math.min(...pts.map((p) => p.x)), y: Math.min(...pts.map((p) => p.y)) }, max: { x: Math.max(...pts.map((p) => p.x)), y: Math.max(...pts.map((p) => p.y)) } };
  } else if (w.object && s.bounds[w.object]) r = s.bounds[w.object];
  else if (w.position) r = { min: w.position, max: w.position };
  if (!r) return null;
  const cx = (r.min.x + r.max.x) / 2;
  const cy = (r.min.y + r.max.y) / 2;
  const hw = Math.max(r.max.x - r.min.x, min) / 2;
  const hh = Math.max(r.max.y - r.min.y, min) / 2;
  return { min: { x: cx - hw, y: cy - hh }, max: { x: cx + hw, y: cy + hh } };
}

export function zoomToIssue(c: Controller, w: Warning): void {
  const s = c.store.getState();
  const r = issuePlace(s, w);
  if (r) c.setView(fitRect(r, s.viewport, 60));
}

// ----- going through the issues -----------------------------------------------------------------------

function show(c: Controller, w: Warning, index: number): void {
  issuesStore(c).setState({ step: { key: issueKey(w), index }, hover: null });
  if (w.object) c.select([w.object], { exact: true });
  zoomToIssue(c, w);
}

/** Start at `w` (default: the first visible issue). */
export function startSteps(c: Controller, w?: Warning): void {
  const { visible } = splitIssues(c.store.getState());
  const i = w ? Math.max(0, visible.findIndex((x) => issueKey(x) === issueKey(w))) : 0;
  if (visible[i]) show(c, visible[i], i);
}

/** The current issue and its index (the next one in its place when it went away), or null. */
export function currentStep(c: Controller): { w: Warning; index: number; total: number } | null {
  const step = issuesStore(c).getState().step;
  if (!step) return null;
  const { visible } = splitIssues(c.store.getState());
  if (!visible.length) return null;
  const found = visible.findIndex((x) => issueKey(x) === step.key);
  const index = found >= 0 ? found : Math.min(step.index, visible.length - 1);
  return { w: visible[index], index, total: visible.length };
}

export function stepBy(c: Controller, delta: number): void {
  const cur = currentStep(c);
  if (!cur) return;
  const { visible } = splitIssues(c.store.getState());
  const i = (cur.index + delta + visible.length) % visible.length;
  show(c, visible[i], i);
}

export function stopSteps(c: Controller): void {
  issuesStore(c).setState({ step: null });
}
