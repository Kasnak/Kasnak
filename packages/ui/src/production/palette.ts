// Palette slot structure (D-49, CO-10, CO-11, CO-14):
//   - followers: a command that removes, inserts or reorders palette slots gets the matching
//     `set_colorways` (and needle map) in the same batch, whoever built it (controller.exec calls
//     `withPaletteFollowers`, so arrange's "Remove unused threads" or "Delete thread" are covered);
//   - split a slot: the chosen objects get their own copy of the thread, so another colourway can
//     give them a different colour;
//   - shuffle colours: the used threads swap places (every used slot changes), one undo step.

import type { Colorway, Command, Design, KObject, Thread } from '@kasnak/engine-api';
import { cmdLabel } from '../app/labels';
import type { Controller } from '../store/controller';
import { activeColorway, normalizeThreads, sameThread, setColorwayThreads, viewPalette } from './colorways';

function collect(cmd: Command, out: Command[] = []): Command[] {
  if (cmd.type === 'batch') for (const c of cmd.commands) collect(c, out);
  else out.push(cmd);
  return out;
}

/**
 * Where each slot of the new palette came from (index into the old palette, -1 = new thread), or
 * null when `cmd` does not set the palette. Same-thread slots are matched in order; objects moved
 * by the same command break ties; a same-length palette with edited threads keeps its indices.
 */
export function paletteSources(d: Design, cmd: Command): number[] | null {
  const flat = collect(cmd);
  const setPal = [...flat].reverse().find((c): c is Extract<Command, { type: 'set_palette' }> => c.type === 'set_palette');
  if (!setPal) return null;
  const old = d.palette;
  const next = setPal.palette;
  // Objects moved by the command: old slot → new slot votes.
  const before = new Map(d.objects.map((o) => [o.id, o.thread]));
  const votes = new Map<string, number>();
  let moves = false;
  for (const c of flat) {
    if (c.type !== 'update_object') continue;
    const was = before.get(c.object.id);
    if (was === undefined) continue;
    if (was !== c.object.thread) moves = true;
    votes.set(`${was}>${c.object.thread}`, (votes.get(`${was}>${c.object.thread}`) ?? 0) + 1);
  }
  // Same number of slots and no object changes its slot: threads were recoloured in place
  // (edit, match all, shuffle), not moved.
  if (next.length === old.length && !moves) return next.map((_, j) => j);
  const used = new Set<number>();
  const sources = next.map(() => -1);
  let last = -1;
  next.forEach((t, j) => {
    const candidates = old.map((_, i) => i).filter((i) => !used.has(i) && sameThread(old[i], t));
    if (!candidates.length) return;
    const voted = candidates.filter((i) => votes.has(`${i}>${j}`));
    const pick = (voted.length === 1 ? voted[0] : undefined) ?? candidates.find((i) => i > last) ?? candidates[0];
    sources[j] = pick;
    used.add(pick);
    last = pick;
  });
  if (next.length === old.length) {
    // Edited threads keep their place (a recolour is not a move).
    sources.forEach((s, j) => {
      if (s === -1 && !used.has(j)) {
        sources[j] = j;
        used.add(j);
      }
    });
  }
  return sources;
}

const isIdentity = (sources: number[], oldLen: number) => sources.length === oldLen && sources.every((s, j) => s === j);

/** Colourways for the new palette (`sources` from `paletteSources`). */
export function remapColorways(list: Colorway[], sources: number[], next: Thread[]): Colorway[] {
  return list.map((cw) => ({ ...cw, threads: normalizeThreads(sources.map((s) => (s >= 0 ? (cw.threads[s] ?? null) : null)), next) }));
}

/** Needle map for the new palette (0 = unassigned). */
export function remapNeedles(needles: number[], sources: number[]): number[] {
  const out = sources.map((s) => (s >= 0 ? (needles[s] ?? 0) : 0));
  while (out.length && out[out.length - 1] === 0) out.pop();
  return out;
}

/**
 * D-49: `cmd` plus the colourway / needle updates a palette structure change needs, in the same
 * batch. Unchanged when the command already sets them, does not touch the palette, or the design
 * has neither colourways nor a needle map.
 */
export function withPaletteFollowers(d: Design, cmd: Command | null): Command | null {
  if (!cmd) return cmd;
  const hasCw = (d.colorways?.length ?? 0) > 0;
  const hasNeedles = (d.settings.needles?.length ?? 0) > 0;
  if (!hasCw && !hasNeedles) return cmd;
  const flat = collect(cmd);
  if (!flat.some((c) => c.type === 'set_palette')) return cmd;
  const sources = paletteSources(d, cmd);
  if (!sources || isIdentity(sources, d.palette.length)) return cmd;
  const next = [...flat].reverse().find((c): c is Extract<Command, { type: 'set_palette' }> => c.type === 'set_palette')!.palette;
  const extra: Command[] = [];
  if (hasCw && !flat.some((c) => c.type === 'set_colorways')) extra.push({ type: 'set_colorways', colorways: remapColorways(d.colorways ?? [], sources, next) });
  if (hasNeedles) {
    const settingsCmd = [...flat].reverse().find((c): c is Extract<Command, { type: 'set_settings' }> => c.type === 'set_settings');
    const base = settingsCmd?.settings ?? d.settings;
    // A command that sets its own needle map wins.
    if (JSON.stringify(base.needles ?? []) === JSON.stringify(d.settings.needles ?? [])) {
      extra.push({ type: 'set_settings', settings: { ...base, needles: remapNeedles(d.settings.needles ?? [], sources) } });
    }
  }
  if (!extra.length) return cmd;
  return cmd.type === 'batch' ? { ...cmd, commands: [...cmd.commands, ...extra] } : { type: 'batch', commands: [cmd, ...extra], label: 'k:cmd.palette' };
}

// ----- CO-10 split a palette slot --------------------------------------------------------------------

/** Objects using `slot`, in sewing order. */
export function objectsOfSlot(d: Design, slot: number): KObject[] {
  return d.objects.filter((o) => o.thread === slot);
}

/**
 * Objects to move by default: the selected ones of that slot, else those in every colour block
 * of it after the first (a thread used in two places can then differ in a colourway).
 */
export function defaultSplitIds(d: Design, slot: number, selection: string[]): string[] {
  const mine = objectsOfSlot(d, slot);
  const sel = mine.filter((o) => selection.includes(o.id)).map((o) => o.id);
  if (sel.length && sel.length < mine.length) return sel;
  const out: string[] = [];
  let block = 0;
  let prev: number | null = null;
  for (const o of d.objects) {
    if (o.thread === slot && prev !== slot) block++;
    if (o.thread === slot && block > 1) out.push(o.id);
    prev = o.thread;
  }
  return out.length < mine.length ? out : mine.slice(Math.ceil(mine.length / 2)).map((o) => o.id);
}

/** Commands splitting `slot`: a copy of its thread right after it, `moveIds` use the copy. */
export function splitSlotCommands(d: Design, slot: number, moveIds: string[]): Command[] {
  if (slot < 0 || slot >= d.palette.length) return [];
  const move = new Set(moveIds);
  const ins = slot + 1;
  const palette = [...d.palette.slice(0, ins), { ...d.palette[slot] }, ...d.palette.slice(ins)];
  const cmds: Command[] = [];
  for (const o of d.objects) {
    const thread = o.thread === slot && move.has(o.id) ? ins : o.thread >= ins ? o.thread + 1 : o.thread;
    if (thread !== o.thread) cmds.push({ type: 'update_object', object: { ...o, thread } });
  }
  cmds.push({ type: 'set_palette', palette });
  if (d.colorways?.length) {
    const colorways = d.colorways.map((cw) => {
      const t = cw.threads.slice();
      while (t.length < d.palette.length) t.push(null);
      t.splice(ins, 0, t[slot] ? { ...t[slot]! } : null);
      return { ...cw, threads: normalizeThreads(t, palette) };
    });
    cmds.push({ type: 'set_colorways', colorways });
  }
  const needles = d.settings.needles;
  if (needles?.length) {
    const n = needles.slice();
    while (n.length < d.palette.length) n.push(0);
    n.splice(ins, 0, n[slot] ?? 0);
    while (n.length && n[n.length - 1] === 0) n.pop();
    cmds.push({ type: 'set_settings', settings: { ...d.settings, needles: n } });
  }
  return cmds;
}

/** Split `slot` (one undo step); the new slot becomes the active thread. */
export async function splitSlot(c: Controller, slot: number, moveIds: string[]): Promise<boolean> {
  if (!moveIds.length) return false;
  const ok = await c.exec((d) => c.batch(splitSlotCommands(d, slot, moveIds), cmdLabel('prod.cmd.splitThread')));
  if (ok) c.store.setState({ activeThread: slot + 1 });
  return ok;
}

// ----- CO-11 shuffle colours ---------------------------------------------------------------------------

/** Sattolo's algorithm: a random cyclic permutation, so no element stays in place (n ≥ 2). */
export function derangement(n: number, rng: () => number = Math.random): number[] {
  const p = Array.from({ length: n }, (_, i) => i);
  for (let i = n - 1; i > 0; i--) {
    const j = Math.floor(rng() * i);
    [p[i], p[j]] = [p[j], p[i]];
  }
  return p;
}

/** Used palette slots in order of first use. */
export function usedSlots(d: Design): number[] {
  const seen: number[] = [];
  for (const o of d.objects) if (!seen.includes(o.thread) && o.thread < d.palette.length) seen.push(o.thread);
  return seen;
}

/**
 * Shuffle colours (CO-11): the used threads move to other used slots — in the active colourway
 * when one is shown (the palette stays), else in the palette. One undo step per shuffle.
 */
export async function shuffleColours(c: Controller, rng: () => number = Math.random): Promise<boolean> {
  const s = c.store.getState();
  const d = s.design;
  if (!d) return false;
  const slots = usedSlots(d);
  if (slots.length < 2) {
    c.toast('info', c.t('prod.shuffle.needTwo'));
    return false;
  }
  const view = viewPalette(s);
  const perm = derangement(slots.length, rng);
  const threads: (Thread | undefined)[] = [];
  slots.forEach((slot, k) => (threads[slot] = { ...view[slots[perm[k]]] }));
  const label = cmdLabel('prod.cmd.shuffle');
  const a = activeColorway(s);
  if (a) return setColorwayThreads(c, a.index, threads, label);
  return c.exec((design) => c.batch([{ type: 'set_palette', palette: design.palette.map((t, i) => threads[i] ?? t) }], label));
}
