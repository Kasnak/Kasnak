// Eyedropper (CO-03, key I): hover shows the colour under the pointer; a click on an object makes
// its thread the active thread, a click on the tracing image picks the image colour and snaps it
// to the nearest thread — a palette thread when one is close (ΔE00 ≤ 8), else the nearest thread
// of the design's thread chart (added to the palette), else a new thread of that colour. Shift+click
// also gives the picked thread to the selected objects (one undo step). Esc returns to Select.

import type { Point, Thread } from '@kasnak/engine-api';
import { cmdLabel } from '../app/labels';
import { nearestThreads, toHex } from '../lib/color';
import { pixelsFor, worldToImagePx } from './edgeSnap';
import type { MarksPreview } from './marks';
import type { CanvasPointer, Tool, ToolContext } from './types';
import { reach } from '../lib/fingers';

/** Palette threads closer than this (CIEDE2000) are reused instead of adding a thread. */
export const PALETTE_MATCH_DE = 8;

/** The tracing-image colour under a design point (averaged 3×3), or null. */
export function imageColorAt(ctx: ToolContext, world: Point, onReady?: () => void): string | null {
  const b = ctx.state().design?.backdrop;
  if (!b || !b.visible) return null;
  const img = pixelsFor(ctx, b.asset, onReady);
  if (!img) return null;
  const q = worldToImagePx(b, img, world);
  const cx = Math.floor(q.x);
  const cy = Math.floor(q.y);
  if (cx < 0 || cy < 0 || cx >= img.width || cy >= img.height) return null;
  let r = 0;
  let g = 0;
  let bl = 0;
  let n = 0;
  for (let y = cy - 1; y <= cy + 1; y++)
    for (let x = cx - 1; x <= cx + 1; x++) {
      if (x < 0 || y < 0 || x >= img.width || y >= img.height) continue;
      const o = (y * img.width + x) * 4;
      if (img.data[o + 3] < 8) continue;
      r += img.data[o];
      g += img.data[o + 1];
      bl += img.data[o + 2];
      n++;
    }
  if (!n) return null;
  return toHex({ r: Math.round(r / n), g: Math.round(g / n), b: Math.round(bl / n) });
}

/** Where an image colour lands: an existing palette index, or a thread to add. */
export function threadForColor(palette: Thread[], chart: Thread[] | null, hex: string): { index: number } | { add: Thread } {
  const p = nearestThreads(hex, palette)[0];
  if (p && p.distance <= PALETTE_MATCH_DE) return { index: p.index };
  const c = chart ? nearestThreads(hex, chart)[0] : undefined;
  if (c) {
    const same = palette.findIndex((t) => t.color.toLowerCase() === c.thread.color.toLowerCase() && t.name === c.thread.name);
    return same >= 0 ? { index: same } : { add: { ...c.thread } };
  }
  return { add: { color: hex, name: hex.toUpperCase() } };
}

export function createEyedropperTool(ctx: ToolContext): Tool {
  let hoverBusy = false;
  let queued: CanvasPointer | null = null;

  const label = (p: Point, hex: string, name: string) => {
    const m: MarksPreview = { kind: 'marks', labels: [{ p, text: name, swatch: hex, cls: 'k-eyedropper-label' }] };
    ctx.store.setState({ toolPreview: m });
  };

  const sample = async (e: CanvasPointer): Promise<{ kind: 'object'; thread: number } | { kind: 'image'; hex: string } | null> => {
    const id = await ctx.controller.hitTest(e.world, ctx.px(reach(4))).catch(() => null);
    const s = ctx.state();
    const o = id ? s.design?.objects.find((x) => x.id === id) : null;
    if (o) return { kind: 'object', thread: o.thread };
    const hex = imageColorAt(ctx, e.world, () => queued && void pump());
    return hex ? { kind: 'image', hex } : null;
  };

  const pump = async () => {
    if (hoverBusy) return;
    hoverBusy = true;
    while (queued) {
      const e = queued;
      queued = null;
      const r = await sample(e);
      const s = ctx.state();
      if (!r) ctx.store.setState({ toolPreview: null });
      else if (r.kind === 'object') {
        const th = s.design?.palette[r.thread];
        if (th) label(e.world, th.color, th.name);
      } else {
        const chart = s.charts.find((c) => c.id === s.design?.settings.thread_chart)?.threads ?? null;
        const t = threadForColor(s.design?.palette ?? [], chart, r.hex);
        const th = 'index' in t ? s.design?.palette[t.index] : t.add;
        label(e.world, th?.color ?? r.hex, th ? `${th.name}${'add' in t ? ` (${ctx.t('canvasK1.newThread')})` : ''}` : r.hex);
      }
    }
    hoverBusy = false;
  };

  const apply = async (e: CanvasPointer) => {
    const r = await sample(e);
    const s = ctx.state();
    if (!r || !s.design) return;
    let index: number;
    if (r.kind === 'object') index = r.thread;
    else {
      const chart = s.charts.find((c) => c.id === s.design?.settings.thread_chart)?.threads ?? null;
      const t = threadForColor(s.design.palette, chart, r.hex);
      if ('index' in t) index = t.index;
      else {
        const palette = [...s.design.palette, t.add];
        const ok = await ctx.controller.setPalette(palette, cmdLabel('canvasK1.cmd_pickColor'));
        if (!ok) return;
        index = palette.length - 1;
      }
    }
    ctx.store.setState({ activeThread: index });
    const sel = ctx.state().selection;
    if (e.shift && sel.length) {
      await ctx.controller.updateObjects(sel, (o) => (o.locked ? o : { ...o, thread: index }), cmdLabel('canvasK1.cmd_applyThread'));
    }
  };

  return {
    id: 'eyedropper',
    cursor: 'copy',
    hint: () => 'canvasK1.hint_eyedropper',
    down(e) {
      if (e.button !== 0) return;
      void apply(e);
    },
    move(e) {
      queued = e;
      void pump();
    },
    key(e) {
      if (e.key === 'Escape') {
        ctx.controller.setTool('select');
        return true;
      }
      return false;
    },
    cancel() {
      queued = null;
      ctx.store.setState({ toolPreview: null });
    },
  };
}
