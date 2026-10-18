// Needle map for multi-needle machines (CO-14): which needle sews each palette thread
// (`settings.needles`, 1-based, 0 = unassigned), what is threaded on each machine (UI preference
// per machine id, `ui.needleLoads`) and a suggestion that keeps threads already on the machine
// where they are, so a new job needs as little rethreading as possible.

import type { AppState } from '../store/store';
import { currentMachine } from '../store/store';
import type { MachineProfile, Thread } from '@kasnak/engine-api';
import { cmdLabel } from '../app/labels';
import { hexDistance } from '../lib/color';
import type { Controller } from '../store/controller';
import { sameThread } from './colorways';
import { usedSlots } from './palette';
import { PROD_SETTINGS } from './state';

/** The design's machine (a user machine copied into the design wins, OU-03). */
export function designMachine(s: Pick<AppState, 'design' | 'machines'>): MachineProfile | undefined {
  const custom = s.design?.settings.custom_machine;
  if (custom && custom.id === s.design?.settings.machine) return custom;
  return currentMachine(s as AppState);
}

export function needleCount(s: Pick<AppState, 'design' | 'machines'>): number {
  return Math.max(1, designMachine(s)?.needles ?? 1);
}

const n = (v: string | undefined) => (v ?? '').trim().toLowerCase();

/** The same thread on the machine: same brand and code, else the same colour (ΔE00 < 2) and name. */
export function needleMatch(loaded: Thread | null | undefined, wanted: Thread): boolean {
  if (!loaded) return false;
  if (loaded.code && wanted.code) return n(loaded.code) === n(wanted.code) && (!loaded.brand || !wanted.brand || n(loaded.brand) === n(wanted.brand));
  if (hexDistance(loaded.color, wanted.color) >= 2) return false;
  return !loaded.name || !wanted.name || n(loaded.name) === n(wanted.name) || hexDistance(loaded.color, wanted.color) < 0.5;
}

export interface NeedlePlan {
  /** Needle per palette slot (0 = not used). */
  needles: number[];
  /** Needles that must be (re)threaded for this design. */
  rethread: number[];
  /** Threads already on the right needle. */
  kept: number;
  /** More different threads than needles: some needles are rethreaded during the run. */
  overflow: boolean;
}

/**
 * Suggest needles for the used `slots` (sewing order). Slots with the same thread share a needle;
 * a thread already loaded stays on its needle; new threads go to empty needles first, then to
 * needles whose thread this design does not need.
 */
export function suggestNeedles(slots: number[], palette: Thread[], loads: (Thread | null | undefined)[], count: number): NeedlePlan {
  const groups: { thread: Thread; slots: number[] }[] = [];
  for (const slot of slots) {
    const t = palette[slot];
    if (!t) continue;
    const g = groups.find((x) => sameThread(x.thread, t));
    if (g) g.slots.push(slot);
    else groups.push({ thread: t, slots: [slot] });
  }
  const needles = palette.map(() => 0);
  const taken = new Set<number>();
  const rethread: number[] = [];
  let kept = 0;
  const assign = (g: (typeof groups)[number], needle: number) => {
    for (const s of g.slots) needles[s] = needle;
    taken.add(needle);
  };
  const pending: typeof groups = [];
  for (const g of groups) {
    let hit = 0;
    for (let k = 1; k <= count; k++) if (!taken.has(k) && needleMatch(loads[k - 1], g.thread)) {
      hit = k;
      break;
    }
    if (hit) {
      assign(g, hit);
      kept++;
    } else pending.push(g);
  }
  const wanted = (t: Thread | null | undefined) => !!t && groups.some((g) => needleMatch(t, g.thread));
  const free: number[] = [];
  for (let k = 1; k <= count; k++) if (!taken.has(k) && !loads[k - 1]) free.push(k);
  for (let k = 1; k <= count; k++) if (!taken.has(k) && loads[k - 1] && !wanted(loads[k - 1])) free.push(k);
  for (let k = 1; k <= count; k++) if (!taken.has(k) && !free.includes(k)) free.push(k);
  let overflow = false;
  pending.forEach((g, i) => {
    const needle = free[i] ?? ((i - free.length) % count) + 1;
    if (free[i] === undefined) overflow = true;
    assign(g, needle);
    if (!rethread.includes(needle)) rethread.push(needle);
  });
  return { needles, rethread: rethread.sort((a, b) => a - b), kept, overflow };
}

/** Needles that need (re)threading for the current map, given what is loaded. */
export function rethreadNeeded(needles: number[], palette: Thread[], loads: (Thread | null | undefined)[]): number[] {
  const out = new Set<number>();
  needles.forEach((needle, slot) => {
    if (needle > 0 && palette[slot] && !needleMatch(loads[needle - 1], palette[slot])) out.add(needle);
  });
  return [...out].sort((a, b) => a - b);
}

/** Write the needle map (one undo step); trailing zeros trimmed. */
export function setNeedles(c: Controller, needles: number[]): Promise<boolean> {
  const next = needles.slice();
  while (next.length && next[next.length - 1] === 0) next.pop();
  return c.setSettings({ needles: next }, cmdLabel('prod.cmd.needles'));
}

/** A stored needle list padded / cut to `count` needles. */
export function padLoads(list: (Thread | null)[] | undefined, count: number): (Thread | null)[] {
  const l = list ?? [];
  return Array.from({ length: count }, (_, i) => l[i] ?? null);
}

export function loadsOf(s: Pick<AppState, 'production'>, machineId: string, count: number): (Thread | null)[] {
  return padLoads(s.production.needleLoads[machineId], count);
}

export function setLoads(c: Controller, machineId: string, loads: (Thread | null)[]): void {
  const s = c.store.getState();
  const needleLoads = { ...s.production.needleLoads, [machineId]: loads.map((t) => (t ? { ...t } : null)) };
  c.store.setState({ production: { ...s.production, needleLoads } });
  void c.root.host.saveSetting(PROD_SETTINGS.needleLoads, needleLoads).catch(() => undefined);
}

/** Remember that the machine is now threaded as this design's needle map says. */
export function markLoaded(c: Controller, machineId: string, count: number, needles: number[], palette: Thread[]): void {
  const loads = loadsOf(c.store.getState(), machineId, count);
  needles.forEach((needle, slot) => {
    if (needle > 0 && needle <= count && palette[slot]) loads[needle - 1] = { ...palette[slot] };
  });
  setLoads(c, machineId, loads);
}

/** Used slots of the design (sewing order), for the editor. */
export { usedSlots };
