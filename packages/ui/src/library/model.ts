// Design library (LB-01 … LB-05, ui-library K3): pure logic — search, filters ("fits my hoop",
// rotated fit, oval hoops), sorting, the virtualised grid window, range selection, CSV list and
// small path helpers. No React, no engine: unit tested in library.test.ts.

import type { Hoop, LibraryEntry, Thread } from '@kasnak/engine-api';

/** Vector artwork the engine's importVector reads besides SVG (IO-02 PDF / AI, IO-03 DXF); PostScript-only
 * .ai / .eps files come back with an explaining error, shown as is. */
export const VECTOR_EXTS = ['pdf', 'ai', 'eps', 'dxf'];

// ----- filters -------------------------------------------------------------------------------------

export type SortKey = 'name' | 'modified' | 'stitches' | 'size' | 'colors' | 'format';
export const SORT_KEYS: readonly SortKey[] = ['name', 'modified', 'stitches', 'size', 'colors', 'format'];

/** Colour count filter: exactly 1, up to 3, up to 6, 7 or more. */
export type ColorFilter = 'any' | '1' | '3' | '6' | 'many';
export const COLOR_FILTERS: readonly ColorFilter[] = ['any', '1', '3', '6', 'many'];

/** Stitch count filter: up to n, or more than 50,000. */
export type StitchFilter = 'any' | '5000' | '10000' | '20000' | '50000' | 'more';
export const STITCH_FILTERS: readonly StitchFilter[] = ['any', '5000', '10000', '20000', '50000', 'more'];

export interface LibraryFilters {
  /** Lower-case extensions to show; empty = every format. */
  formats: string[];
  /** Hoop the design must fit: '' = any, 'current' = the active design's hoop, else a hoop key (see `hoopKey`). */
  hoop: string;
  /** "Fits my hoop" also accepts designs that fit when turned 90°. */
  rotate: boolean;
  colors: ColorFilter;
  stitches: StitchFilter;
  /** Only this watched folder ('' = all). */
  folder: string;
}

export const DEFAULT_FILTERS: LibraryFilters = { formats: [], hoop: '', rotate: true, colors: 'any', stitches: 'any', folder: '' };

/** Never trust stored JSON. */
export function sanitizeFilters(v: unknown): LibraryFilters {
  if (!v || typeof v !== 'object' || Array.isArray(v)) return DEFAULT_FILTERS;
  const o = v as Record<string, unknown>;
  const formats = Array.isArray(o.formats) ? [...new Set(o.formats.filter((x): x is string => typeof x === 'string' && /^[a-z0-9]{1,8}$/.test(x)))] : [];
  return {
    formats,
    hoop: typeof o.hoop === 'string' && o.hoop.length <= 200 ? o.hoop : '',
    rotate: typeof o.rotate === 'boolean' ? o.rotate : true,
    colors: COLOR_FILTERS.includes(o.colors as ColorFilter) ? (o.colors as ColorFilter) : 'any',
    stitches: STITCH_FILTERS.includes(o.stitches as StitchFilter) ? (o.stitches as StitchFilter) : 'any',
    folder: typeof o.folder === 'string' && o.folder.length <= 1000 ? o.folder : '',
  };
}

/** How many filters differ from the defaults (badge on the filter button). */
export function activeFilterCount(f: LibraryFilters): number {
  return (f.formats.length ? 1 : 0) + (f.hoop ? 1 : 0) + (f.colors !== 'any' ? 1 : 0) + (f.stitches !== 'any' ? 1 : 0) + (f.folder ? 1 : 0);
}

/** Key of a hoop in the "fits my hoop" choice: machine hoops `m:<id>`, user / design hoops `u:<id>`. */
export function hoopKey(source: 'machine' | 'user', id: string): string {
  return `${source === 'machine' ? 'm' : 'u'}:${id}`;
}

const FIT_EPS = 0.01; // mm

/**
 * Does a w × h mm design fit `hoop`? Rectangles compare sides; an oval hoop needs the design's box
 * corners on or inside the ellipse. With `rotate`, a design that fits only turned 90° counts too.
 */
export function fitsHoop(w: number, h: number, hoop: Pick<Hoop, 'width' | 'height' | 'shape'>, rotate: boolean): boolean {
  if (!(w >= 0 && h >= 0) || !(hoop.width > 0 && hoop.height > 0)) return false;
  const fit = (a: number, b: number) => {
    if (hoop.shape === 'oval') {
      const k = (a / hoop.width) ** 2 + (b / hoop.height) ** 2;
      return k <= 1 + FIT_EPS / Math.max(hoop.width, hoop.height);
    }
    return a <= hoop.width + FIT_EPS && b <= hoop.height + FIT_EPS;
  };
  return fit(w, h) || (rotate && fit(h, w));
}

/** Search text normalised for matching: lower case, accents removed, Turkish dotless i folded ("Çiçek" → "cicek"). */
export function normalizeText(s: string): string {
  return s
    .normalize('NFD')
    .replace(/[\u0300-\u036f]/g, '')
    .toLowerCase()
    .replace(/ı/g, 'i');
}

export function queryTokens(q: string): string[] {
  return normalizeText(q)
    .split(/[\s,;]+/)
    .filter(Boolean)
    .slice(0, 12);
}

const haystacks = new WeakMap<LibraryEntry, string>();

/** Everything a search can match: name, format, folder, machine, hoop and thread names / codes. */
function haystack(e: LibraryEntry): string {
  let h = haystacks.get(e);
  if (h === undefined) {
    const threads = e.threads.map((t) => `${t.name} ${t.brand ?? ''} ${t.code ?? ''}`).join(' ');
    h = normalizeText(`${e.name} ${e.ext} ${folderName(e.path)} ${e.machine ?? ''} ${e.hoop ?? ''} ${threads}`);
    haystacks.set(e, h);
  }
  return h;
}

export function matchesQuery(e: LibraryEntry, tokens: string[]): boolean {
  if (!tokens.length) return true;
  const h = haystack(e);
  return tokens.every((t) => h.includes(t));
}

function colorsOk(n: number | null, f: ColorFilter): boolean {
  if (f === 'any') return true;
  if (n === null) return false;
  if (f === '1') return n === 1;
  if (f === 'many') return n >= 7;
  return n <= Number(f);
}

function stitchesOk(n: number | null, f: StitchFilter): boolean {
  if (f === 'any') return true;
  if (n === null) return false;
  if (f === 'more') return n > 50_000;
  return n <= Number(f);
}

/**
 * Entries matching the search and filters, in the order given. `hoop` is the resolved hoop of
 * `filters.hoop` (null = no hoop filter or an unknown key: every size passes).
 */
export function filterEntries(entries: readonly LibraryEntry[], query: string, filters: LibraryFilters, hoop: Pick<Hoop, 'width' | 'height' | 'shape'> | null): LibraryEntry[] {
  const tokens = queryTokens(query);
  const formats = filters.formats.length ? new Set(filters.formats) : null;
  return entries.filter((e) => {
    if (formats && !formats.has(e.ext)) return false;
    if (filters.folder && !isUnder(e.path, filters.folder)) return false;
    if (!colorsOk(e.color_count, filters.colors)) return false;
    if (!stitchesOk(e.stitch_count, filters.stitches)) return false;
    if (hoop) {
      if (e.width_mm === null || e.height_mm === null) return false;
      if (!fitsHoop(e.width_mm, e.height_mm, hoop, filters.rotate)) return false;
    }
    return matchesQuery(e, tokens);
  });
}

const collator = new Intl.Collator(undefined, { numeric: true, sensitivity: 'base' });

/** Sorted copy. Unknown values (null) always go last; ties fall back to the name. */
export function sortEntries(entries: readonly LibraryEntry[], key: SortKey, desc: boolean): LibraryEntry[] {
  const dir = desc ? -1 : 1;
  const byName = (a: LibraryEntry, b: LibraryEntry) => collator.compare(a.name, b.name) || collator.compare(a.path, b.path);
  const num = (f: (e: LibraryEntry) => number | null) => (a: LibraryEntry, b: LibraryEntry) => {
    const x = f(a);
    const y = f(b);
    if (x === null && y === null) return byName(a, b);
    if (x === null) return 1;
    if (y === null) return -1;
    return (x - y) * dir || byName(a, b);
  };
  let cmp: (a: LibraryEntry, b: LibraryEntry) => number;
  switch (key) {
    case 'modified':
      cmp = num((e) => {
        const t = Date.parse(e.modified);
        return Number.isFinite(t) ? t : null;
      });
      break;
    case 'stitches':
      cmp = num((e) => e.stitch_count);
      break;
    case 'size':
      cmp = num((e) => (e.width_mm === null || e.height_mm === null ? null : e.width_mm * e.height_mm));
      break;
    case 'colors':
      cmp = num((e) => e.color_count);
      break;
    case 'format':
      cmp = (a, b) => collator.compare(a.ext, b.ext) * dir || byName(a, b);
      break;
    default:
      cmp = (a, b) => byName(a, b) * dir;
  }
  return [...entries].sort(cmp);
}

/** Formats present in the library with their counts, most common first. */
export function formatsIn(entries: readonly LibraryEntry[]): { ext: string; count: number }[] {
  const m = new Map<string, number>();
  for (const e of entries) m.set(e.ext, (m.get(e.ext) ?? 0) + 1);
  return [...m.entries()].map(([ext, count]) => ({ ext, count })).sort((a, b) => b.count - a.count || a.ext.localeCompare(b.ext));
}

// ----- paths ---------------------------------------------------------------------------------------

function trimSeps(p: string): string {
  return p.replace(/[\\/]+$/, '');
}

/** Folder part of a path ("C:\\a\\b.dst" → "C:\\a"). */
export function folderOf(path: string): string {
  const i = Math.max(path.lastIndexOf('/'), path.lastIndexOf('\\'));
  return i > 0 ? path.slice(0, i) : '';
}

/** Last folder name of a path ("C:\\Designs\\Roses\\a.dst" → "Roses"). */
export function folderName(path: string): string {
  const f = folderOf(path);
  const i = Math.max(f.lastIndexOf('/'), f.lastIndexOf('\\'));
  return f.slice(i + 1);
}

/** Last part of a folder path, for labels ("C:\\Designs\\" → "Designs"; "E:\\" → "E:"). */
export function shortFolder(path: string): string {
  const t = trimSeps(path);
  const i = Math.max(t.lastIndexOf('/'), t.lastIndexOf('\\'));
  return t.slice(i + 1) || t || path;
}

/** Same path, ignoring the separator kind, trailing separators and (Windows drive paths) case. */
export function samePath(a: string, b: string): boolean {
  const norm = (p: string) => {
    const s = trimSeps(p.replace(/\\/g, '/'));
    return /^[a-z]:/i.test(s) ? s.toLowerCase() : s;
  };
  return norm(a) === norm(b);
}

/** Is `path` inside `folder` (or the folder itself)? */
export function isUnder(path: string, folder: string): boolean {
  const norm = (p: string) => {
    const s = trimSeps(p.replace(/\\/g, '/'));
    return /^[a-z]:/i.test(s) ? s.toLowerCase() : s;
  };
  const p = norm(path);
  const f = norm(folder);
  return p === f || p.startsWith(`${f}/`);
}

/** Join path parts with the base's separator; empty parts and stray separators are dropped. */
export function joinPath(base: string, ...parts: string[]): string {
  const sep = base.includes('\\') || /^[a-z]:$/i.test(base) ? '\\' : '/';
  const rest = parts.flatMap((p) => p.split(/[\\/]+/)).filter((p) => p && p !== '.');
  const head = trimSeps(base);
  if (!rest.length) return /^[a-z]:$/i.test(head) ? `${head}${sep}` : head || base;
  return [head, ...rest].join(sep);
}

/** A folder name typed by the user, made safe: no "..", no reserved characters. */
export function safeFolder(folder: string): string {
  return folder
    .split(/[\\/]+/)
    .map((p) =>
      p
        .trim()
        // eslint-disable-next-line no-control-regex
        .replace(/[<>:"|?*\u0000-\u001f]/g, ''),
    )
    .filter((p) => p && p !== '.' && p !== '..')
    .join('/');
}

// ----- virtualised grid ----------------------------------------------------------------------------

export interface GridWindow {
  cols: number;
  /** Tile width (px), stretched to fill the row. */
  tile: number;
  rowHeight: number;
  rows: number;
  /** First and last row to render (inclusive; last < first when nothing is shown). */
  first: number;
  last: number;
  /** Height of the whole scroll content (px). */
  height: number;
}

/**
 * Which rows of a virtualised grid to render. `minTile` is the smallest tile width; tiles stretch
 * so the row is filled. `caption` is the text height under each square thumbnail; `fixedRow`
 * (list layout) replaces the square + caption with a fixed row height and one column.
 */
export function gridWindow(p: {
  width: number;
  height: number;
  scrollTop: number;
  count: number;
  minTile: number;
  gap: number;
  pad: number;
  caption: number;
  overscan?: number;
  fixedRow?: number;
}): GridWindow {
  const overscan = p.overscan ?? 2;
  const inner = Math.max(1, p.width - p.pad * 2);
  const cols = p.fixedRow ? 1 : Math.max(1, Math.floor((inner + p.gap) / (p.minTile + p.gap)));
  const tile = p.fixedRow ? inner : (inner - p.gap * (cols - 1)) / cols;
  const rowHeight = p.fixedRow ?? tile + p.caption + p.gap;
  const rows = Math.ceil(p.count / cols);
  const height = rows ? rows * rowHeight + p.pad * 2 - (p.fixedRow ? 0 : p.gap) : 0;
  if (!rows) return { cols, tile, rowHeight, rows, first: 0, last: -1, height };
  const top = Math.max(0, p.scrollTop - p.pad);
  const first = Math.max(0, Math.floor(top / rowHeight) - overscan);
  const last = Math.min(rows - 1, Math.floor((top + Math.max(0, p.height)) / rowHeight) + overscan);
  return { cols, tile, rowHeight, rows, first, last, height };
}

/** scrollTop that brings row `row` into view (null = already visible). */
export function scrollToRow(row: number, rowHeight: number, pad: number, scrollTop: number, viewHeight: number): number | null {
  const top = pad + row * rowHeight;
  const bottom = top + rowHeight;
  if (top < scrollTop) return Math.max(0, top - pad);
  if (bottom > scrollTop + viewHeight) return bottom - viewHeight + pad;
  return null;
}

// ----- selection -----------------------------------------------------------------------------------

/** Paths from `anchor` to `target` (inclusive) in `order`; just the target when the anchor is gone. */
export function rangeSelect(order: readonly string[], anchor: string | null, target: string): string[] {
  const b = order.indexOf(target);
  if (b < 0) return [];
  const a = anchor === null ? -1 : order.indexOf(anchor);
  if (a < 0) return [target];
  const [lo, hi] = a <= b ? [a, b] : [b, a];
  return order.slice(lo, hi + 1);
}

// ----- formatting ----------------------------------------------------------------------------------

/** "12 KB", "1.4 MB" (binary units, locale digits). */
export function bytesLabel(n: number, locale: string): string {
  const fmt = (v: number, d: number) => new Intl.NumberFormat(locale, { maximumFractionDigits: d }).format(v);
  if (n < 1024) return `${fmt(n, 0)} B`;
  if (n < 1024 * 1024) return `${fmt(n / 1024, 0)} KB`;
  return `${fmt(n / (1024 * 1024), 1)} MB`;
}

/** Page size for printed sheets: Letter in the US and Canada, A4 elsewhere. */
export function defaultPage(locale: string): 'a4' | 'letter' {
  return /^en-(us|ca)\b/i.test(locale) || /^es-(us|mx)\b/i.test(locale) ? 'letter' : 'a4';
}

/** "Name (Brand 1234)". */
export function threadText(t: Thread): string {
  const code = [t.brand, t.code].filter(Boolean).join(' ');
  return code ? `${t.name} (${code})` : t.name;
}

// ----- CSV (LB-05) ---------------------------------------------------------------------------------

export interface CsvOptions {
  /** Column headers in the user's language, in the order of `CSV_COLUMNS`. */
  headers: Record<CsvColumn, string>;
  /** ';' with decimal commas (Turkish / most of Europe, what their spreadsheets expect), ',' otherwise. */
  separator: ',' | ';';
}

export const CSV_COLUMNS = ['name', 'format', 'width', 'height', 'stitches', 'colors', 'threads', 'machine', 'hoop', 'bytes', 'modified', 'folder', 'path', 'error'] as const;
export type CsvColumn = (typeof CSV_COLUMNS)[number];

/** The separator a spreadsheet in this language expects. */
export function csvSeparator(language: string): ',' | ';' {
  return /^(tr|de|fr|es|it|nl|pt|pl|ru|cs|da|fi|sv|nb|hu|ro|el|uk)\b/i.test(language) ? ';' : ',';
}

/**
 * A CSV design list (UTF-8 with BOM so spreadsheets read Turkish letters, CRLF lines). Text that a
 * spreadsheet would run as a formula (= + - @ at the start) is prefixed with an apostrophe.
 */
export function libraryCsv(entries: readonly LibraryEntry[], opts: CsvOptions): string {
  const sep = opts.separator;
  const dec = (n: number | null, d = 1) => (n === null ? '' : (Math.round(n * 10 ** d) / 10 ** d).toString().replace('.', sep === ';' ? ',' : '.'));
  const text = (s: string | null) => {
    const v = s ?? '';
    return /^[=+\-@\t\r]/.test(v) ? `'${v}` : v;
  };
  const cell = (v: string) => (v.includes(sep) || /["\r\n]/.test(v) ? `"${v.replace(/"/g, '""')}"` : v);
  const lines = [CSV_COLUMNS.map((c) => cell(opts.headers[c])).join(sep)];
  for (const e of entries) {
    const row: Record<CsvColumn, string> = {
      name: text(e.name),
      format: e.ext.toUpperCase(),
      width: dec(e.width_mm),
      height: dec(e.height_mm),
      stitches: e.stitch_count === null ? '' : String(e.stitch_count),
      colors: e.color_count === null ? '' : String(e.color_count),
      threads: text(e.threads.map(threadText).join(' / ')),
      machine: text(e.machine),
      hoop: text(e.hoop),
      bytes: String(e.size_bytes),
      modified: e.modified,
      folder: text(folderOf(e.path)),
      path: text(e.path),
      error: text(e.error),
    };
    lines.push(CSV_COLUMNS.map((c) => cell(row[c])).join(sep));
  }
  return `\ufeff${lines.join('\r\n')}\r\n`;
}

// ----- base64 (templates, backups) -----------------------------------------------------------------

export function toBase64(bytes: Uint8Array): string {
  let s = '';
  const CHUNK = 0x8000;
  for (let i = 0; i < bytes.length; i += CHUNK) s += String.fromCharCode(...bytes.subarray(i, i + CHUNK));
  return btoa(s);
}

export function fromBase64(b64: string): Uint8Array {
  const s = atob(b64);
  const out = new Uint8Array(s.length);
  for (let i = 0; i < s.length; i++) out[i] = s.charCodeAt(i);
  return out;
}

/** MIME type of thumbnail / preview bytes (JPEG or PNG). */
export function imageMimeOf(bytes: Uint8Array): string {
  return bytes[0] === 0xff && bytes[1] === 0xd8 ? 'image/jpeg' : 'image/png';
}
