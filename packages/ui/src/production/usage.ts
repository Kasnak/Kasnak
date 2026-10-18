// Thread usage (CO-13, CV-21): metres of top and bobbin thread per palette thread, cones, and a
// shopping list for a production run (quantity × usage + waste allowance, rounded up to whole
// cones). The numbers come from the engine (`DesignStats.thread_usage`); an older engine without
// them gets a clearly marked estimate from the planned stitches.

import type { Design, DesignStats, PatternData, Thread, ThreadUsage } from '@kasnak/engine-api';
import { CMD_JUMP, CMD_STITCH, decodeBuffer } from '../lib/stitchBuffer';
import type { Controller } from '../store/controller';
import { sameThread } from './colorways';
import { PROD_SETTINGS, sanitizeUsagePrefs, type UsagePrefs } from './state';

/** Take-up allowance per needle penetration of the fallback estimate (mm). */
export const ESTIMATE_TAKE_UP_MM = 1;
/** Bobbin thread as a share of the stitch path in the fallback estimate. */
export const ESTIMATE_BOBBIN_SHARE = 0.4;
export const CONE_SIZES = [500, 1000, 2500, 5000] as const;

export interface UsageRow {
  slot: number;
  thread: Thread;
  stitches: number;
  top_m: number;
  bobbin_m: number;
}

/** Palette slot of every colour block of `pattern` (sewing order of visible objects, else by thread value). */
export function blockSlots(pattern: PatternData, design: Design, palette: Thread[] = design.palette): number[] {
  const runs: number[] = [];
  let last: Thread | null = null;
  for (const o of design.objects) {
    if (!o.visible) continue;
    const t = palette[o.thread];
    if (!t) continue;
    if (!last || !sameThread(last, t)) runs.push(o.thread);
    last = t;
  }
  if (runs.length === pattern.threads.length && runs.every((slot, i) => sameThread(palette[slot], pattern.threads[i]))) return runs;
  return pattern.threads.map((t) => Math.max(0, palette.findIndex((p) => sameThread(p, t))));
}

/** Fallback estimate when the engine reports no thread usage: path length + take-up per stitch. */
export function estimateUsage(pattern: PatternData, design: Design, palette: Thread[] = design.palette): ThreadUsage[] {
  const d = decodeBuffer(pattern.buffer);
  const slots = blockSlots(pattern, design, palette);
  const acc = new Map<number, ThreadUsage>();
  const order: number[] = [];
  for (let i = 1; i < d.count; i++) {
    if (d.kind[i] !== CMD_STITCH) continue;
    const prevKind = d.kind[i - 1];
    if (prevKind !== CMD_STITCH && prevKind !== CMD_JUMP) continue;
    const slot = slots[d.block[i]] ?? 0;
    let u = acc.get(slot);
    if (!u) {
      u = { thread: slot, stitches: 0, top_m: 0, bobbin_m: 0 };
      acc.set(slot, u);
      order.push(slot);
    }
    const len = prevKind === CMD_STITCH ? Math.hypot(d.x[i] - d.x[i - 1], d.y[i] - d.y[i - 1]) : 0;
    u.stitches++;
    u.top_m += (len + ESTIMATE_TAKE_UP_MM) / 1000;
    u.bobbin_m += (len * ESTIMATE_BOBBIN_SHARE) / 1000;
  }
  return order.map((s) => acc.get(s)!);
}

/**
 * Rows for the Design panel: the engine's usage when present (estimated = false), else the
 * estimate; threads shown as `palette` (the colourway being viewed).
 */
export function usageRows(
  design: Design | null,
  stats: DesignStats | null,
  pattern: PatternData | null,
  palette: Thread[],
  /** Threads `pattern` was planned with (the viewed colourway), when they differ from `palette`. */
  patternPalette: Thread[] = palette,
): { rows: UsageRow[]; estimated: boolean } {
  if (!design) return { rows: [], estimated: false };
  const fromEngine = stats?.thread_usage;
  const usage = fromEngine ?? (pattern ? estimateUsage(pattern, design, patternPalette) : []);
  const rows = usage
    .filter((u) => palette[u.thread])
    .map((u) => ({ slot: u.thread, thread: palette[u.thread], stitches: u.stitches, top_m: u.top_m, bobbin_m: u.bobbin_m }));
  return { rows, estimated: !fromEngine };
}

export interface ShoppingLine {
  thread: Thread;
  /** Palette slots buying this thread. */
  slots: number[];
  /** Metres for the whole run, waste included. */
  metres: number;
  cones: number;
}

export interface ShoppingList {
  lines: ShoppingLine[];
  bobbinMetres: number;
  topMetres: number;
}

/** Usage × quantity × (1 + waste), grouped by thread (a split slot buys the same cone), cones rounded up. */
export function shoppingList(rows: UsageRow[], opts: { quantity: number; coneMetres: number; waste: number }): ShoppingList {
  const q = Math.max(1, Math.round(opts.quantity));
  const factor = q * (1 + Math.max(0, opts.waste));
  const lines: ShoppingLine[] = [];
  let bobbin = 0;
  for (const r of rows) {
    bobbin += r.bobbin_m * factor;
    const line = lines.find((l) => sameThread(l.thread, r.thread));
    if (line) {
      line.metres += r.top_m * factor;
      line.slots.push(r.slot);
    } else lines.push({ thread: r.thread, slots: [r.slot], metres: r.top_m * factor, cones: 0 });
  }
  const cone = Math.max(1, opts.coneMetres);
  for (const l of lines) l.cones = Math.max(1, Math.ceil(l.metres / cone - 1e-9));
  return { lines, bobbinMetres: bobbin, topMetres: lines.reduce((s, l) => s + l.metres, 0) };
}

const csvCell = (v: string) => (/[",;\n]/.test(v) ? `"${v.replace(/"/g, '""')}"` : v);

/** CSV of a shopping list; `headers` are translated column names. */
export function shoppingCsv(list: ShoppingList, headers: { brand: string; code: string; name: string; colour: string; metres: string; cones: string }, bobbinLabel: string): string {
  const rows = [
    [headers.brand, headers.code, headers.name, headers.colour, headers.metres, headers.cones],
    ...list.lines.map((l) => [l.thread.brand ?? '', l.thread.code ?? '', l.thread.name, l.thread.color.toUpperCase(), l.metres.toFixed(1), String(l.cones)]),
    ['', '', bobbinLabel, '', list.bobbinMetres.toFixed(1), ''],
  ];
  return rows.map((r) => r.map(csvCell).join(',')).join('\n');
}

/** Plain text for the clipboard (one line per thread). */
export function shoppingText(list: ShoppingList, line: (l: ShoppingLine) => string, bobbin: string): string {
  return [...list.lines.map(line), bobbin].join('\n');
}

export function setUsagePrefs(c: Controller, patch: Partial<UsagePrefs>): void {
  const s = c.store.getState();
  const usagePrefs = sanitizeUsagePrefs({ ...s.production.usagePrefs, ...patch });
  c.store.setState({ production: { ...s.production, usagePrefs } });
  void c.root.host.saveSetting(PROD_SETTINGS.usage, usagePrefs).catch(() => undefined);
}
