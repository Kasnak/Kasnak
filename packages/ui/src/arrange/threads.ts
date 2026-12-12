// Threads (wave K1, ui-arrange):
//   CO-09 remove / hide the palette threads no object uses,
//   CV-11 view one colour: a click on a colour block of the sewing-order film shows that thread
//         alone — the other threads are dimmed (Alt-click: hidden). A view setting only; the
//         document is not changed.

import type { Command, Design, PatternData, Thread } from '@kasnak/engine-api';
import { cmdLabel } from '../app/labels';
import { parseHex, toHex } from '../lib/color';
import { CMD_JUMP, CMD_STITCH } from '../lib/stitchBuffer';
import type { Controller } from '../store/controller';
import { patchDoc } from './groups';
import { mapThreads, objectThreads } from '../lib/objects';
// ui-production (K3, CO-08)
import { viewPalette } from '../production/colorways';

// ----- CO-09 unused threads ----------------------------------------------------------------------------

/** Palette indices no object uses. */
export function unusedThreads(d: Design | null | undefined): number[] {
  if (!d) return [];
  const used = new Set(d.objects.flatMap(objectThreads));
  return d.palette.map((_, i) => i).filter((i) => !used.has(i));
}

/** Commands removing the unused threads (objects remapped first, so indices stay valid). Keeps one thread. */
export function planRemoveUnused(d: Design): Command[] {
  let unused = new Set(unusedThreads(d));
  if (!unused.size) return [];
  if (unused.size === d.palette.length) unused = new Set([...unused].slice(1));
  const map = new Map<number, number>();
  let k = 0;
  d.palette.forEach((_, i) => {
    if (!unused.has(i)) map.set(i, k++);
  });
  const cmds: Command[] = d.objects
    .filter((o) => objectThreads(o).some((t) => map.get(t) !== t))
    .map((o) => ({ type: 'update_object', object: mapThreads(o, (t) => map.get(t) ?? 0) }));
  cmds.push({ type: 'set_palette', palette: d.palette.filter((_, i) => !unused.has(i)) });
  return cmds;
}

export async function removeUnusedThreads(c: Controller): Promise<boolean> {
  const d = c.store.getState().design;
  const n = unusedThreads(d).length;
  if (!d || !n) {
    c.toast('info', c.t('arr.threads.noneUnused'));
    return false;
  }
  const ok = await c.exec((design) => c.batch(planRemoveUnused(design), cmdLabel('arr.cmd.removeUnused')));
  if (ok) {
    const s = c.store.getState();
    // The solo thread may have moved: show everything again.
    if (s.arrangeDoc.colorSolo) patchDoc(c, { colorSolo: null });
    c.toast('success', c.t('arr.threads.removed', { count: n }));
  }
  return ok;
}

/** Palette shows / hides unused threads (a view preference; PaletteEditor reads `arrangeUi.hideUnusedThreads`). */
export function toggleHideUnused(c: Controller): void {
  const ui = c.store.getState().arrangeUi;
  c.store.setState({ arrangeUi: { ...ui, hideUnusedThreads: !ui.hideUnusedThreads } });
}

// ----- CV-11 view one colour ---------------------------------------------------------------------------

/** Click on a colour block: show `thread` alone (again = show all); Alt: hide the others instead of dimming. */
export function toggleColorSolo(c: Controller, thread: number, hide = false): void {
  const cur = c.store.getState().arrangeDoc.colorSolo;
  patchDoc(c, { colorSolo: cur && cur.thread === thread && cur.hide === hide ? null : { thread, hide } });
}

export function clearColorSolo(c: Controller): void {
  if (c.store.getState().arrangeDoc.colorSolo) patchDoc(c, { colorSolo: null });
}

const norm = (v: string | undefined) => (v ?? '').trim().toLowerCase();
const sameThread = (a: Thread, b: Thread) => norm(a.color) === norm(b.color) && norm(a.name) === norm(b.name);

/** Mix `hex` towards `toward` by `t` (0..1). */
export function mixHex(hex: string, toward: string, t: number): string {
  const a = parseHex(hex);
  const b = parseHex(toward);
  if (!a || !b) return hex;
  return toHex({ r: a.r + (b.r - a.r) * t, g: a.g + (b.g - a.g) * t, b: a.b + (b.b - a.b) * t });
}

/**
 * The pattern with only `thread`'s colour blocks at full strength: other blocks are faded into
 * the fabric colour, or (hide) turned into zero-length jumps so nothing of them is drawn. The
 * command count stays the same (the simulator and highlights keep their indices).
 */
export function soloPattern(p: PatternData, palette: Thread[], solo: { thread: number; hide: boolean }, fabric: string): PatternData {
  const target = palette[solo.thread];
  if (!target) return p;
  const keep = p.threads.map((t) => sameThread(t, target));
  if (!solo.hide) return { ...p, threads: p.threads.map((t, i) => (keep[i] ? t : { ...t, color: mixHex(t.color, fabric, 0.82) })) };
  const buffer = p.buffer.slice(0);
  const view = new DataView(buffer);
  const n = Math.floor(buffer.byteLength / 12);
  let lastX = 0;
  let lastY = 0;
  let anchored = false;
  for (let i = 0; i < n; i++) {
    const o = i * 12;
    const flags = view.getUint32(o + 8, true);
    const kind = flags & 0xff;
    const block = flags >>> 8;
    if (keep[block]) {
      lastX = view.getFloat32(o, true);
      lastY = view.getFloat32(o + 4, true);
      anchored = true;
      continue;
    }
    if (!anchored) {
      // Before the first kept stitch: park at the first kept position.
      for (let j = i; j < n; j++) {
        const f = view.getUint32(j * 12 + 8, true);
        if (keep[f >>> 8]) {
          lastX = view.getFloat32(j * 12, true);
          lastY = view.getFloat32(j * 12 + 4, true);
          break;
        }
      }
      anchored = true;
    }
    view.setFloat32(o, lastX, true);
    view.setFloat32(o + 4, lastY, true);
    if (kind === CMD_STITCH) view.setUint32(o + 8, (block << 8) | CMD_JUMP, true);
  }
  return { ...p, buffer };
}

/** Stitch patterns this module derived (so a refresh never solos a solo'd pattern twice). */
const DERIVED = new WeakSet<PatternData>();

/**
 * Keep the shown pattern solo'd while `arrangeDoc.colorSolo` is set: the derived pattern is put
 * in `previewPattern` (what the canvas draws) whenever the pattern, a live preview, the palette
 * or the fabric colour changes. Returns the unsubscribe function.
 */
export function installColorSolo(c: Controller): () => void {
  let busy = false;
  const sync = () => {
    if (busy) return;
    const s = c.store.getState();
    const solo = s.arrangeDoc.colorSolo;
    const shown = s.previewPattern;
    busy = true;
    try {
      if (!solo || !s.design || !s.design.palette[solo.thread]) {
        if (solo && s.design && !s.design.palette[solo.thread]) patchDoc(c, { colorSolo: null });
        if (shown && DERIVED.has(shown)) c.store.setState({ previewPattern: null });
        return;
      }
      // ui-production (K3, CO-08): the pattern shows the viewed colourway's threads
      const palette = viewPalette(s);
      const key = soloKey(palette, solo, s.fabricColor);
      // The base: a live preview (slider drag…) when one is shown, else the committed pattern.
      let base: PatternData | null;
      let live: boolean;
      const src = shown ? SOURCE.get(shown) : undefined;
      if (src) {
        if (src.key === key && (src.live || src.base === s.pattern)) return;
        base = src.live ? src.base : s.pattern;
        live = src.live;
      } else {
        base = shown ?? s.pattern;
        live = !!shown;
      }
      if (!base) return;
      const derived = soloPattern(base, palette, solo, s.fabricColor);
      DERIVED.add(derived);
      SOURCE.set(derived, { base, live, key });
      c.store.setState({ previewPattern: derived });
    } finally {
      busy = false;
    }
  };
  const unsub = c.store.subscribe((s, prev) => {
    if (s.pattern !== prev.pattern || s.previewPattern !== prev.previewPattern || s.arrangeDoc.colorSolo !== prev.arrangeDoc.colorSolo || s.design?.palette !== prev.design?.palette || s.fabricColor !== prev.fabricColor || s.design?.colorways !== prev.design?.colorways || s.productionDoc !== prev.productionDoc) sync();
  });
  sync();
  return unsub;
}

/** What a derived pattern was made from (committed or live pattern) and with which settings. */
const SOURCE = new WeakMap<PatternData, { base: PatternData; live: boolean; key: string }>();

const soloKey = (palette: Thread[], solo: { thread: number; hide: boolean }, fabric: string) => `${solo.thread}|${solo.hide}|${fabric}|${palette[solo.thread]?.color}|${palette[solo.thread]?.name}`;
