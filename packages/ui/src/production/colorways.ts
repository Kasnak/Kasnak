// CO-08 colourways (D-49): the palette is the main colourway; `design.colorways` holds named
// alternatives that override palette slots sparsely (null / missing = same thread) and may have
// their own fabric colour. Objects keep palette indices, so viewing a colourway never changes the
// document: the canvas shows the pattern the engine plans with the colourway's threads
// (`previewPattern(set_palette(colourway palette))`, see production/hooks.ts), live previews are
// wrapped the same way, and the fabric shown follows the colourway.
//
// Edits are ordinary undoable commands (`set_colorways`, one step each); while a colourway is
// active the palette editor edits that colourway's threads instead of the palette.

import type { Colorway, Command, Design, PatternData, Thread } from '@kasnak/engine-api';
import { cmdLabel } from '../app/labels';
import type { Controller } from '../store/controller';
import type { AppState } from '../store/store';
import { FABRIC_COLORS } from '../store/store';

const norm = (v: string | undefined | null) => (v ?? '').trim().toLowerCase();

/** Same thread (colour, name, brand, code). */
export function sameThread(a: Thread | null | undefined, b: Thread | null | undefined): boolean {
  if (!a || !b) return a === b;
  return norm(a.color) === norm(b.color) && norm(a.name) === norm(b.name) && norm(a.brand) === norm(b.brand) && norm(a.code) === norm(b.code);
}

/** The threads of a colourway: overrides where set, else the palette's thread. */
export function colorwayPalette(palette: Thread[], cw: Colorway | null | undefined): Thread[] {
  if (!cw) return palette;
  return palette.map((t, i) => cw.threads[i] ?? t);
}

/** Overrides trimmed to the palette and without trailing "same" entries; an override equal to the palette thread becomes null. */
export function normalizeThreads(threads: (Thread | null | undefined)[], palette: Thread[]): (Thread | null)[] {
  const out = palette.map((p, i) => {
    const t = threads[i];
    return t && !sameThread(t, p) ? { ...t } : null;
  });
  while (out.length && out[out.length - 1] === null) out.pop();
  return out;
}

export function colorways(d: Design | null | undefined): Colorway[] {
  return d?.colorways ?? EMPTY_COLORWAYS;
}

export const EMPTY_COLORWAYS: Colorway[] = [];

/** The active colourway of the tab (index valid for the design), else null. */
export function activeColorway(s: Pick<AppState, 'design' | 'productionDoc'>): { index: number; colorway: Colorway } | null {
  const i = s.productionDoc.colorway;
  if (i === null) return null;
  const cw = s.design?.colorways?.[i];
  return cw ? { index: i, colorway: cw } : null;
}

/** Index to pass as `colorway` to render / export / report calls (null = main palette). */
export function activeColorwayIndex(s: Pick<AppState, 'design' | 'productionDoc'>): number | null {
  return activeColorway(s)?.index ?? null;
}

let paletteMemo: { palette: Thread[] | null; cw: Colorway | null; out: Thread[] } = { palette: null, cw: null, out: [] };

/** The threads being viewed (active colourway or palette). Memoised: safe as a store selector. */
export function viewPalette(s: Pick<AppState, 'design' | 'productionDoc'>): Thread[] {
  const palette = s.design?.palette ?? EMPTY_PALETTE;
  const cw = activeColorway(s)?.colorway ?? null;
  if (!cw) return palette;
  if (paletteMemo.palette === palette && paletteMemo.cw === cw) return paletteMemo.out;
  const out = colorwayPalette(palette, cw);
  paletteMemo = { palette, cw, out };
  return out;
}

const EMPTY_PALETTE: Thread[] = [];

/** Fabric colour shown: the active colourway's, else the design's main fabric colour, else the app default. */
export function effectiveFabric(s: Pick<AppState, 'design' | 'productionDoc' | 'fabricDefault'>): string {
  const cw = activeColorway(s)?.colorway;
  return cw?.fabric_color || s.design?.settings.fabric_color || s.fabricDefault || FABRIC_COLORS[0].color;
}

/** The command whose preview is the active colourway's pattern (null = main palette). */
export function colorwayViewCommand(s: Pick<AppState, 'design' | 'productionDoc'>): Command | null {
  const a = activeColorway(s);
  if (!a || !s.design) return null;
  return { type: 'set_palette', palette: colorwayPalette(s.design.palette, a.colorway) };
}

/** Last command of `type` inside `cmd` (batches searched in order). */
function lastOf<T extends Command['type']>(cmd: Command, type: T): Extract<Command, { type: T }> | null {
  if (cmd.type === type) return cmd as Extract<Command, { type: T }>;
  if (cmd.type !== 'batch') return null;
  let found: Extract<Command, { type: T }> | null = null;
  for (const c of cmd.commands) found = lastOf(c, type) ?? found;
  return found;
}

/**
 * A live-preview command shown in the active colourway: `cmd` followed by `set_palette` with the
 * colourway's threads (taken from the palette / colourways `cmd` itself sets, if any).
 */
export function withColorwayView(s: Pick<AppState, 'design' | 'productionDoc'>, cmd: Command): Command {
  const i = s.productionDoc.colorway;
  if (i === null || !s.design) return cmd;
  const palette = lastOf(cmd, 'set_palette')?.palette ?? s.design.palette;
  const cw = (lastOf(cmd, 'set_colorways')?.colorways ?? s.design.colorways ?? [])[i];
  if (!cw) return cmd;
  return { type: 'batch', commands: [cmd, { type: 'set_palette', palette: colorwayPalette(palette, cw) }], label: 'preview' };
}

// ----- names --------------------------------------------------------------------------------------

/** "Colourway 2", "Colourway 3"… (the smallest free number). */
export function nextColorwayName(list: Colorway[], base: string): string {
  const used = new Set(list.map((c) => c.name.trim()));
  for (let n = list.length + 1; ; n++) if (!used.has(`${base} ${n}`)) return `${base} ${n}`;
}

/** "Navy copy", "Navy copy 2"… */
export function copyName(list: Colorway[], name: string, copy: string): string {
  const used = new Set(list.map((c) => c.name.trim()));
  const first = `${name} ${copy}`;
  if (!used.has(first)) return first;
  for (let n = 2; ; n++) if (!used.has(`${first} ${n}`)) return `${first} ${n}`;
}

// ----- commands ------------------------------------------------------------------------------------

function setColorways(c: Controller, build: (d: Design, list: Colorway[]) => Colorway[] | null, label: string, extra?: (d: Design) => Command[]): Promise<boolean> {
  return c.exec((d) => {
    const list = colorways(d);
    const next = build(d, list);
    if (!next) return null;
    if (JSON.stringify(next) === JSON.stringify(list) && !extra) return null;
    return c.batch([{ type: 'set_colorways', colorways: next }, ...(extra?.(d) ?? [])], label);
  });
}

/** Show colourway `index` (null = main palette) on the canvas. A view change, not an undo step. */
export function setActiveColorway(c: Controller, index: number | null): void {
  const s = c.store.getState();
  const valid = index !== null && index >= 0 && index < colorways(s.design).length ? index : null;
  if (s.productionDoc.colorway === valid) return;
  c.cancelPreview();
  c.store.setState({ productionDoc: { ...s.productionDoc, colorway: valid } });
  c.refreshPattern();
}

/** Add a colourway (a copy of `from`; null / undefined = same threads as the palette) and show it. */
export async function addColorway(c: Controller, from: number | null = null, name?: string): Promise<boolean> {
  let at = -1;
  const ok = await setColorways(
    c,
    (d, list) => {
      const src = from === null ? null : list[from];
      const cw: Colorway = src
        ? { name: name ?? copyName(list, src.name, c.t('prod.cw.copy')), threads: src.threads.map((t) => (t ? { ...t } : null)), fabric_color: src.fabric_color ?? null }
        : { name: name ?? nextColorwayName(list, c.t('prod.cw.base')), threads: [], fabric_color: null };
      void d;
      at = src && from !== null ? from + 1 : list.length;
      const next = list.slice();
      next.splice(at, 0, cw);
      return next;
    },
    cmdLabel(from === null ? 'prod.cmd.addColorway' : 'prod.cmd.duplicateColorway'),
  );
  if (ok && at >= 0) {
    // Colourways after the insert point moved one place: keep viewing the new one.
    setActiveColorway(c, at);
  }
  return ok;
}

export function renameColorway(c: Controller, index: number, name: string): Promise<boolean> {
  const n = name.trim().slice(0, 60);
  if (!n) return Promise.resolve(false);
  return setColorways(c, (_d, list) => (list[index] && list[index].name !== n ? list.map((cw, i) => (i === index ? { ...cw, name: n } : cw)) : null), cmdLabel('prod.cmd.renameColorway'));
}

export async function deleteColorway(c: Controller, index: number): Promise<boolean> {
  const before = c.store.getState().productionDoc.colorway;
  const ok = await setColorways(c, (_d, list) => (list[index] ? list.filter((_, i) => i !== index) : null), cmdLabel('prod.cmd.deleteColorway'));
  if (ok && before !== null) {
    const s = c.store.getState();
    const n = before === index ? null : before > index ? before - 1 : before;
    c.store.setState({ productionDoc: { ...s.productionDoc, colorway: n } });
    c.refreshPattern();
  }
  return ok;
}

/** Move colourway `from` to position `to` (the viewed one follows). */
export async function moveColorway(c: Controller, from: number, to: number): Promise<boolean> {
  const ok = await setColorways(
    c,
    (_d, list) => {
      if (!list[from] || to < 0 || to >= list.length || to === from) return null;
      const next = list.slice();
      const [cw] = next.splice(from, 1);
      next.splice(to, 0, cw);
      return next;
    },
    cmdLabel('prod.cmd.moveColorway'),
  );
  if (ok) {
    const s = c.store.getState();
    if (s.productionDoc.colorway === from) c.store.setState({ productionDoc: { ...s.productionDoc, colorway: to } });
  }
  return ok;
}

/** Colourways with slot `slot` of colourway `index` set to `thread` (null / same as the palette = no override). */
export function withColorwayThread(d: Design, index: number, slot: number, thread: Thread | null): Colorway[] | null {
  const list = colorways(d);
  const cw = list[index];
  if (!cw || slot < 0 || slot >= d.palette.length) return null;
  const threads = cw.threads.slice();
  while (threads.length <= slot) threads.push(null);
  threads[slot] = thread;
  return list.map((x, i) => (i === index ? { ...x, threads: normalizeThreads(threads, d.palette) } : x));
}

/** Thread of slot `slot` in colourway `index` (one undo step). */
export function setColorwayThread(c: Controller, index: number, slot: number, thread: Thread | null, label?: string): Promise<boolean> {
  return setColorways(c, (d) => withColorwayThread(d, index, slot, thread), label ?? cmdLabel('prod.cmd.colorwayThread'));
}

/** Several slots at once (match all, shuffle): `threads[slot]`, undefined = unchanged. */
export function setColorwayThreads(c: Controller, index: number, threads: (Thread | null | undefined)[], label: string): Promise<boolean> {
  return setColorways(
    c,
    (d, list) => {
      const cw = list[index];
      if (!cw) return null;
      const merged = d.palette.map((_, i) => (threads[i] === undefined ? (cw.threads[i] ?? null) : threads[i]));
      return list.map((x, i) => (i === index ? { ...x, threads: normalizeThreads(merged, d.palette) } : x));
    },
    label,
  );
}

/** Live preview of a colourway thread (the canvas shows the colourway while dragging the colour). */
export function previewColorwayThread(c: Controller, index: number, slot: number, thread: Thread): void {
  const d = c.store.getState().design;
  const next = d ? withColorwayThread(d, index, slot, thread) : null;
  if (next) c.preview({ type: 'set_colorways', colorways: next });
}

/**
 * Fabric colour of the viewed version: the active colourway's (null = like the main design), else
 * the design's main fabric colour (`settings.fabric_color`). One undo step.
 */
export function setFabricColour(c: Controller, color: string | null): Promise<boolean> {
  const s = c.store.getState();
  const a = activeColorway(s);
  if (a) {
    return setColorways(c, (_d, list) => list.map((cw, i) => (i === a.index ? { ...cw, fabric_color: color } : cw)), cmdLabel('prod.cmd.fabricColour'));
  }
  return c.setSettings({ fabric_color: color }, cmdLabel('prod.cmd.fabricColour'));
}

/**
 * Make colourway `index` the main palette: its threads become the palette, the old palette becomes
 * that colourway (fabric colours swap too); other colourways keep their look. One undo step.
 */
export function makeMainColorway(c: Controller, index: number): Promise<boolean> {
  return c.exec((d) => {
    const list = colorways(d);
    const cw = list[index];
    if (!cw) return null;
    const old = d.palette;
    const next = colorwayPalette(old, cw);
    const swapped: Colorway = { ...cw, threads: normalizeThreads(old, next), fabric_color: d.settings.fabric_color ?? null };
    const others = list.map((x, i) => (i === index ? swapped : { ...x, threads: normalizeThreads(old.map((t, k) => x.threads[k] ?? t), next) }));
    return c.batch(
      [
        { type: 'set_palette', palette: next },
        { type: 'set_colorways', colorways: others },
        { type: 'set_settings', settings: { ...d.settings, fabric_color: cw.fabric_color ?? d.settings.fabric_color ?? null } },
      ],
      cmdLabel('prod.cmd.makeMain'),
    );
  });
}

/** The colourway's override of each slot (for the palette list): null = same as the palette. */
export function overrideOf(d: Design | null, index: number | null, slot: number): Thread | null {
  if (!d || index === null) return null;
  return d.colorways?.[index]?.threads[slot] ?? null;
}

/** The planned pattern of colourway `index` (null = main palette) without changing anything (mock-ups, previews). */
export async function patternForColorway(c: Controller, index: number | null): Promise<PatternData | null> {
  const s = c.store.getState();
  if (!s.design) return null;
  if (index === s.productionDoc.colorway || (index === null && activeColorway(s) === null)) return s.pattern;
  const cw = index === null ? null : s.design.colorways?.[index];
  const cmd: Command = { type: 'set_palette', palette: colorwayPalette(s.design.palette, cw) };
  try {
    return await c.engine.previewPattern(cmd);
  } catch {
    return null;
  }
}
