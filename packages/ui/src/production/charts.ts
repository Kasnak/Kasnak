// User thread charts (CO-05, D-51) and the conversion table between two charts (CO-06).
//
// No brand chart is bundled (D-18): users import their own charts (CSV or `.kasthreads`) and keep
// a "My stash" chart of the threads they own. The charts live in the UI preferences (host
// setting `ui.userCharts`), are merged into the store's `charts` (so every chart picker lists
// them) and are sent to the engine with `setUserCharts` when it has it, so engine calls that take
// a chart id (image matching, machine-file import, reports) find them too.
//
// Reading chart files and the conversion table come from the engine when it has them
// (`parseThreadChart`: many encodings, separators and header languages; `conversionTable`), else
// from the TypeScript fallback here (`parseChartFile`, `conversionTable`). Rows that could not be
// read are reported to the user after an import.

import type { ConversionRow as EngineConversionRow, Thread, ThreadChart } from '@kasnak/engine-api';
import { ciede2000, parseHex, rgbToLab, type Lab } from '../lib/color';
import { errorMessage } from '../lib/format';
import type { Controller } from '../store/controller';
import { PROD_SETTINGS, sanitizeChart, sanitizeCharts, sanitizeThread, type UserChart } from './state';

export const STASH_ID = 'user-stash';
export const KASTHREADS_EXT = 'kasthreads';
export const KASTHREADS_FORMAT = 'kasnak-threads';
const MAX_FILE_BYTES = 4 * 1024 * 1024;

export function isUserChartId(id: string | null | undefined): boolean {
  return !!id && id.startsWith('user-');
}

// ----- parsing ---------------------------------------------------------------------------------------

/** Split one CSV line (quotes with "" escapes). */
export function splitCsvLine(line: string, delimiter: string): string[] {
  const out: string[] = [];
  let cur = '';
  let quoted = false;
  for (let i = 0; i < line.length; i++) {
    const ch = line[i];
    if (quoted) {
      if (ch === '"' && line[i + 1] === '"') {
        cur += '"';
        i++;
      } else if (ch === '"') quoted = false;
      else cur += ch;
    } else if (ch === '"' && cur.trim() === '') {
      quoted = true;
      cur = '';
    } else if (ch === delimiter) {
      out.push(cur.trim());
      cur = '';
    } else cur += ch;
  }
  out.push(cur.trim());
  return out;
}

function detectDelimiter(line: string): string {
  const counts = [',', ';', '\t', '|'].map((d) => [d, splitCsvLine(line, d).length] as const);
  counts.sort((a, b) => b[1] - a[1]);
  return counts[0][1] > 1 ? counts[0][0] : ',';
}

type Column = 'code' | 'name' | 'brand' | 'hex' | 'r' | 'g' | 'b';

const HEADER_WORDS: Record<Column, RegExp> = {
  code: /^(code|number|no\.?|nr\.?|#|id|kod|numara|ref(erence)?|article|art\.?)$/i,
  name: /^(name|colou?r ?name|description|desc|ad|isim|renk adı|renk adi|title)$/i,
  brand: /^(brand|manufacturer|make|maker|marka|üretici|uretici|line|series)$/i,
  hex: /^(hex|html|colou?r|rgb ?hex|hex ?code|web|renk|hex renk)$/i,
  r: /^(r|red|kırmızı|kirmizi)$/i,
  g: /^(g|green|yeşil|yesil)$/i,
  b: /^(b|blue|mavi)$/i,
};

const HEX_CELL = /^#?([0-9a-f]{6}|[0-9a-f]{3})$/i;
const BYTE = /^\d{1,3}$/;

function hexOf(v: string): string | null {
  const m = HEX_CELL.exec(v.trim());
  if (!m) return null;
  const c = parseHex(m[1]);
  return c ? `#${[c.r, c.g, c.b].map((x) => x.toString(16).padStart(2, '0')).join('')}` : null;
}

function rgbHex(r: string, g: string, b: string): string | null {
  if (![r, g, b].every((x) => BYTE.test(x.trim()))) return null;
  const v = [r, g, b].map((x) => Number(x));
  if (v.some((x) => x > 255)) return null;
  return `#${v.map((x) => x.toString(16).padStart(2, '0')).join('')}`;
}

/** Threads from CSV text: header names when there are any, else every row is guessed. */
export function parseCsvThreads(text: string): Thread[] {
  return parseCsvDetailed(text).threads;
}

/** Like `parseCsvThreads`, plus the rows that had no readable colour ("line N: …"). */
export function parseCsvDetailed(text: string): { threads: Thread[]; skipped: string[] } {
  const numbered = text
    .replace(/^\uFEFF/, '')
    .split(/\r?\n/)
    .map((l, i) => ({ l, n: i + 1 }))
    .filter(({ l }) => l.trim() && !/^\s*(\/\/|#\s)/.test(l));
  const lines = numbered.map((x) => x.l);
  const skipped: string[] = [];
  if (!lines.length) return { threads: [], skipped };
  const delimiter = detectDelimiter(lines[0]);
  const rows = lines.map((l) => splitCsvLine(l, delimiter));
  const head = rows[0];
  const cols: Partial<Record<Column, number>> = {};
  head.forEach((cell, i) => {
    for (const k of Object.keys(HEADER_WORDS) as Column[]) if (cols[k] === undefined && HEADER_WORDS[k].test(cell.trim())) cols[k] = i;
  });
  const hasHeader = cols.hex !== undefined || (cols.r !== undefined && cols.g !== undefined && cols.b !== undefined) || (cols.name !== undefined && cols.code !== undefined);
  const out: Thread[] = [];
  const first = hasHeader ? 1 : 0;
  for (let r = first; r < rows.length; r++) {
    const row = rows[r];
    let color: string | null = null;
    let name = '';
    let code = '';
    let brand = '';
    if (hasHeader) {
      if (cols.hex !== undefined) color = hexOf(row[cols.hex] ?? '');
      if (!color && cols.r !== undefined && cols.g !== undefined && cols.b !== undefined) color = rgbHex(row[cols.r] ?? '', row[cols.g] ?? '', row[cols.b] ?? '');
      name = cols.name !== undefined ? (row[cols.name] ?? '') : '';
      code = cols.code !== undefined ? (row[cols.code] ?? '') : '';
      brand = cols.brand !== undefined ? (row[cols.brand] ?? '') : '';
    } else {
      // Guess: a hex cell or three 0..255 cells in a row are the colour; the first other text is
      // the name, a short number-like cell before it the code.
      const used = new Set<number>();
      row.forEach((cell, i) => {
        if (!color && hexOf(cell) && !BYTE.test(cell)) {
          color = hexOf(cell);
          used.add(i);
        }
      });
      if (!color) {
        for (let i = 0; i + 2 < row.length && !color; i++) {
          const h = rgbHex(row[i], row[i + 1], row[i + 2]);
          if (h) {
            color = h;
            used.add(i).add(i + 1).add(i + 2);
          }
        }
      }
      row.forEach((cell, i) => {
        if (used.has(i) || !cell) return;
        if (!code && /^[A-Za-z]{0,3}[-\s]?\d[\w.-]{0,9}$/.test(cell) && !name) code = cell;
        else if (!name && /[A-Za-zÇĞİÖŞÜçğıöşü]/.test(cell)) name = cell;
      });
    }
    if (!color) {
      skipped.push(`line ${numbered[r].n}: ${lines[r].slice(0, 60)}`);
      continue;
    }
    const t = sanitizeThread({ color, name: name || code, brand: brand || undefined, code: code || undefined });
    if (t) out.push(t);
    else skipped.push(`line ${numbered[r].n}: ${lines[r].slice(0, 60)}`);
  }
  return { threads: out, skipped };
}

/** A `.kasthreads` file: `{ format: 'kasnak-threads', version: 1, name, threads }` (a bare thread list, and `chart: { name, threads }` as written up to 0.9.1, are accepted too). */
export function parseKasthreads(text: string): { name: string | null; threads: Thread[] } {
  const v = JSON.parse(text) as unknown;
  const body = (v && typeof v === 'object' && !Array.isArray(v) && 'chart' in v ? (v as { chart: unknown }).chart : v) as unknown;
  const list = Array.isArray(body) ? body : body && typeof body === 'object' ? (body as { threads?: unknown }).threads : null;
  if (!Array.isArray(list)) throw new Error('not a thread chart');
  const name = body && typeof body === 'object' && !Array.isArray(body) && typeof (body as { name?: unknown }).name === 'string' ? (body as { name: string }).name : null;
  return { name, threads: list.map(sanitizeThread).filter((t): t is Thread => !!t) };
}

function stem(fileName: string): string {
  const base = fileName.split(/[\\/]/).pop() ?? fileName;
  const dot = base.lastIndexOf('.');
  return (dot > 0 ? base.slice(0, dot) : base).trim() || 'Chart';
}

export function newChartId(): string {
  return `user-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 8)}`;
}

/** Parse a chart file (CSV / TXT / `.kasthreads`). Throws with a message when nothing usable is in it. */
export function parseChartFile(fileName: string, bytes: Uint8Array): UserChart {
  return parseChartFileDetailed(fileName, bytes).chart;
}

/** The TypeScript reader (fallback of `engine.parseThreadChart`): the chart and the rows it skipped. */
export function parseChartFileDetailed(fileName: string, bytes: Uint8Array): { chart: UserChart; skipped: string[] } {
  if (bytes.length > MAX_FILE_BYTES) throw new Error('file too large');
  const text = new TextDecoder().decode(bytes);
  const ext = fileName.split('.').pop()?.toLowerCase() ?? '';
  const isJson = ext === KASTHREADS_EXT || ext === 'json' || /^\s*[[{]/.test(text);
  const parsed = isJson ? { ...parseKasthreads(text), skipped: [] as string[] } : { name: null, ...parseCsvDetailed(text) };
  if (!parsed.threads.length) throw new Error('no threads found');
  const chart = sanitizeChart({ id: newChartId(), name: parsed.name || stem(fileName), threads: dedupe(parsed.threads), imported: new Date().toISOString() });
  if (!chart) throw new Error('no threads found');
  return { chart, skipped: parsed.skipped };
}

/**
 * Read a chart file: the engine's reader when it has one (`parseThreadChart`), else the
 * TypeScript fallback. The result always gets a fresh `user-` id; a detected brand fills threads
 * without one.
 */
export async function readChartFile(c: Controller, fileName: string, bytes: Uint8Array): Promise<{ chart: UserChart; skipped: string[] }> {
  const parse = c.engine.parseThreadChart;
  if (typeof parse !== 'function') return parseChartFileDetailed(fileName, bytes);
  const r = await parse.call(c.engine, fileName, bytes).catch((e: unknown) => {
    // up to 0.9.1 Kasnak wrote the threads one level deeper than its engine reads them
    if (!fileName.toLowerCase().endsWith(`.${KASTHREADS_EXT}`)) throw e;
    const old = parseChartFileDetailed(fileName, bytes);
    return { ...old, brand: undefined };
  });
  const brand = r.brand?.trim() || undefined;
  const threads = dedupe(r.chart.threads.map((t) => sanitizeThread(brand && !t.brand ? { ...t, brand } : t)).filter((t): t is Thread => !!t));
  if (!threads.length) throw new Error('no threads found');
  const chart = sanitizeChart({ id: newChartId(), name: r.chart.name?.trim() || stem(fileName), threads, imported: new Date().toISOString() });
  if (!chart) throw new Error('no threads found');
  return { chart, skipped: r.skipped ?? [] };
}

function dedupe(threads: Thread[]): Thread[] {
  const seen = new Set<string>();
  return threads.filter((t) => {
    const k = `${t.brand ?? ''}|${t.code ?? ''}|${t.color}|${t.name}`.toLowerCase();
    if (seen.has(k)) return false;
    seen.add(k);
    return true;
  });
}

export function serializeKasthreads(chart: ThreadChart): Uint8Array {
  const body = { format: KASTHREADS_FORMAT, version: 1, name: chart.name, threads: chart.threads };
  return new TextEncoder().encode(JSON.stringify(body, null, 2));
}

const csvCell = (v: string) => (/[",;\n]/.test(v) ? `"${v.replace(/"/g, '""')}"` : v);

export function chartToCsv(chart: ThreadChart): string {
  return ['brand,code,name,hex', ...chart.threads.map((t) => [t.brand ?? '', t.code ?? '', t.name, t.color].map(csvCell).join(','))].join('\n');
}

// ----- matching (CO-06) ---------------------------------------------------------------------------------

interface Prepared {
  thread: Thread;
  index: number;
  lab: Lab;
}

const prepCache = new WeakMap<Thread[], Prepared[]>();

function prepare(threads: Thread[]): Prepared[] {
  const hit = prepCache.get(threads);
  if (hit) return hit;
  const out: Prepared[] = [];
  threads.forEach((thread, index) => {
    const c = parseHex(thread.color);
    if (c) out.push({ thread, index, lab: rgbToLab(c) });
  });
  prepCache.set(threads, out);
  return out;
}

/** Nearest `count` threads by CIEDE2000; ΔE76 pre-selects candidates so large charts stay fast. */
export function nearestIn(hex: string, threads: Thread[], count = 1): { thread: Thread; index: number; distance: number }[] {
  const c = parseHex(hex);
  if (!c) return [];
  const lab = rgbToLab(c);
  const prepared = prepare(threads);
  const pre = prepared
    .map((p) => ({ p, d: Math.hypot(p.lab.L - lab.L, p.lab.a - lab.a, p.lab.b - lab.b) }))
    .sort((a, b) => a.d - b.d)
    .slice(0, Math.max(12, count * 3));
  return pre
    .map(({ p }) => ({ thread: p.thread, index: p.index, distance: ciede2000(lab, p.lab) }))
    .sort((a, b) => a.distance - b.distance)
    .slice(0, count);
}

export interface ConversionLine {
  from: Thread;
  to: Thread | null;
  distance: number;
  /** Second-best alternative (when close, the user may prefer it). */
  alt: Thread | null;
  altDistance: number;
}

/** The nearest `to` thread for every thread of `from` (CO-06). */
export function conversionTable(from: Thread[], to: Thread[]): ConversionLine[] {
  return from.map((t) => {
    const [a, b] = nearestIn(t.color, to, 2);
    return { from: t, to: a?.thread ?? null, distance: a?.distance ?? Infinity, alt: b?.thread ?? null, altDistance: b?.distance ?? Infinity };
  });
}

/** The engine's conversion rows (`engine.conversionTable`) as table lines. */
export function fromEngineRows(rows: EngineConversionRow[]): ConversionLine[] {
  return rows.map((r) => ({ from: r.from, to: r.to, distance: r.delta_e ?? Infinity, alt: null, altDistance: Infinity }));
}

/**
 * The conversion table between two charts: the engine's (`conversionTable`, user charts included
 * after `setUserCharts`) when it has one, else computed here. Thread lists that are not a chart
 * (the design's own threads) always use the local matcher.
 */
export async function chartConversion(c: Controller, fromId: string, toId: string, from: Thread[], to: Thread[]): Promise<ConversionLine[]> {
  const table = c.engine.conversionTable;
  if (typeof table === 'function') {
    try {
      return fromEngineRows(await table.call(c.engine, fromId, toId));
    } catch {
      /* an engine that does not know a chart yet: fall back */
    }
  }
  return conversionTable(from, to);
}

/** Match quality words for a ΔE00 distance. */
export function matchQuality(distance: number): 'exact' | 'close' | 'fair' | 'poor' {
  if (distance < 1) return 'exact';
  if (distance < 3) return 'close';
  if (distance < 6) return 'fair';
  return 'poor';
}

export function conversionCsv(rows: ConversionLine[], fromName: string, toName: string): string {
  const head = [`${fromName} code`, `${fromName} name`, `${fromName} hex`, `${toName} code`, `${toName} name`, `${toName} hex`, 'dE00'].map(csvCell).join(',');
  return [
    head,
    ...rows.map((r) =>
      [r.from.code ?? '', r.from.name, r.from.color, r.to?.code ?? '', r.to?.name ?? '', r.to?.color ?? '', Number.isFinite(r.distance) ? r.distance.toFixed(1) : ''].map(csvCell).join(','),
    ),
  ].join('\n');
}

// ----- store, host setting, engine -------------------------------------------------------------------------

/** Engine charts (`threadCharts()`) plus the user's charts (theirs win on the same id). */
export function mergeCharts(engineCharts: ThreadChart[], user: UserChart[]): ThreadChart[] {
  const ids = new Set(user.map((c) => c.id));
  return [...engineCharts.filter((c) => !ids.has(c.id) && !isUserChartId(c.id)), ...user];
}

export function userCharts(c: Controller): UserChart[] {
  return c.store.getState().production.userCharts;
}

/** Replace the user's charts: store (merged into `charts`), host setting and engine. */
export function setUserCharts(c: Controller, list: UserChart[]): void {
  const clean = sanitizeCharts(list);
  const s = c.store.getState();
  c.store.setState({ production: { ...s.production, userCharts: clean } });
  void c.root.host.saveSetting(PROD_SETTINGS.userCharts, clean).catch(() => undefined);
  void pushUserCharts(c);
}

/** Send the user's charts to the engine (every open document's engine) when it has `setUserCharts`. */
export async function pushUserCharts(c: Controller): Promise<void> {
  const charts = userCharts(c);
  const engines = new Set([c.root, c.engine]);
  for (const e of engines) {
    if (typeof e.setUserCharts !== 'function') continue;
    try {
      await e.setUserCharts(charts);
    } catch {
      /* an engine without chart support: the UI keeps working with its own copy */
    }
  }
}

/** The last import's skipped rows, shown in the charts dialog until the next import. */
const lastImports = new WeakMap<Controller, { name: string; skipped: string[] }>();
function setLastImport(c: Controller, v: { name: string; skipped: string[] }): void {
  lastImports.set(c, v);
}
export function lastImport(c: Controller): { name: string; skipped: string[] } | null {
  return lastImports.get(c) ?? null;
}

export function stashChart(c: Controller): UserChart | null {
  return userCharts(c).find((ch) => ch.id === STASH_ID) ?? null;
}

/** Add threads to "My stash" (created on first use); duplicates are skipped. Returns how many were added. */
export function addToStash(c: Controller, threads: Thread[]): number {
  const list = userCharts(c);
  const cur = list.find((ch) => ch.id === STASH_ID) ?? { id: STASH_ID, name: c.t('prod.charts.stashName'), threads: [], stash: true };
  const before = cur.threads.length;
  const merged = dedupe([...cur.threads, ...threads.map((t) => ({ ...t }))]);
  const next = { ...cur, threads: merged, stash: true };
  setUserCharts(c, list.some((ch) => ch.id === STASH_ID) ? list.map((ch) => (ch.id === STASH_ID ? next : ch)) : [next, ...list]);
  return merged.length - before;
}

export function removeFromStash(c: Controller, index: number): void {
  const list = userCharts(c);
  setUserCharts(c, list.map((ch) => (ch.id === STASH_ID ? { ...ch, threads: ch.threads.filter((_, i) => i !== index) } : ch)));
}

export function renameChart(c: Controller, id: string, name: string): void {
  const n = name.trim().slice(0, 80);
  if (!n) return;
  setUserCharts(c, userCharts(c).map((ch) => (ch.id === id ? { ...ch, name: n } : ch)));
}

export function deleteChart(c: Controller, id: string): void {
  setUserCharts(c, userCharts(c).filter((ch) => ch.id !== id));
}

/** Import a chart file through the host's open dialog; returns the new chart or null. */
export async function importChart(c: Controller): Promise<UserChart | null> {
  const f = await c.root.host
    .openFile({ title: c.t('prod.charts.import'), filters: [{ name: c.t('prod.charts.fileFilter'), extensions: ['csv', 'txt', KASTHREADS_EXT, 'json'] }] })
    .catch(() => null);
  if (!f) return null;
  try {
    const { chart, skipped } = await readChartFile(c, f.name, f.bytes);
    setUserCharts(c, [...userCharts(c), chart]);
    c.toast('success', c.t('prod.charts.importDone', { name: chart.name, count: chart.threads.length }));
    if (skipped.length) c.toast('warning', c.t('prod.charts.skipped', { count: skipped.length, rows: skipped.slice(0, 3).join(' · ') }));
    setLastImport(c, { name: chart.name, skipped });
    return chart;
  } catch (e) {
    c.toast('error', c.t('prod.charts.importFailed', { message: errorMessage(e) }));
    return null;
  }
}

export async function exportChart(c: Controller, chart: ThreadChart, format: 'kasthreads' | 'csv'): Promise<boolean> {
  const data = format === 'csv' ? new TextEncoder().encode(chartToCsv(chart)) : serializeKasthreads(chart);
  const name = `${stem(chart.name) || 'chart'}.${format === 'csv' ? 'csv' : KASTHREADS_EXT}`;
  const saved = await c.root.host
    .saveFile({ title: c.t('prod.charts.export'), defaultName: name, filters: [{ name: format === 'csv' ? 'CSV' : c.t('prod.charts.fileFilter'), extensions: [format === 'csv' ? 'csv' : KASTHREADS_EXT] }], data })
    .catch((e) => c.toast('error', c.t('errors.export', { message: errorMessage(e) })));
  if (saved) c.toast('success', c.t('export.done', { name: saved.name }));
  return !!saved;
}
