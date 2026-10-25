// Personalisation mode (LT-23), pure parts: the design's name fields, the name list (roster),
// pasted / imported tables, the command that shows one row, file names, a ZIP of the exported
// files and small formatting helpers. No engine, no DOM: unit-tested in personalise.test.ts.

import type { Command, Design, KObject, Roster } from '@kasnak/engine-api';

/** A text object marked as a name field (TextSpec.placeholder, LT-22). */
export interface Field {
  /** Object id. */
  id: string;
  /** Roster column the field reads. */
  column: string;
  /** The template text (shown when a cell is empty). */
  text: string;
}

const isText = (o: KObject): o is KObject & { shape: { type: 'text' } & { text: string; placeholder?: string | null } } =>
  o.shape.type === 'text';

/** Name fields of the design, in sewing order (hidden objects and guides included: they are still fields). */
export function fieldsOf(design: Design | null | undefined): Field[] {
  const out: Field[] = [];
  for (const o of design?.objects ?? []) {
    if (!isText(o)) continue;
    const column = o.shape.placeholder?.trim();
    if (column) out.push({ id: o.id, column, text: o.shape.text });
  }
  return out;
}

/** Text objects that are not name fields yet (for "use the texts as name fields"). */
export function plainTexts(design: Design | null | undefined): KObject[] {
  return (design?.objects ?? []).filter((o) => isText(o) && !o.shape.placeholder?.trim());
}

/**
 * Turn the plain texts into name fields: one undo step. Columns are "Name", "Name 2", … in
 * sewing order (a name already used by a field is skipped).
 */
export function makeFieldsCommand(design: Design): Command | null {
  const texts = plainTexts(design);
  if (!texts.length) return null;
  const used = new Set(fieldsOf(design).map((f) => f.column.toLowerCase()));
  let n = 1;
  const next = () => {
    for (;;) {
      const name = n === 1 ? 'Name' : `Name ${n}`;
      n++;
      if (!used.has(name.toLowerCase())) {
        used.add(name.toLowerCase());
        return name;
      }
    }
  };
  const commands: Command[] = texts.map((o) => ({
    type: 'update_object',
    object: { ...o, shape: { ...o.shape, placeholder: next() } } as KObject,
  }));
  return { type: 'batch', commands, label: 'Make name fields' };
}

/** Columns of the list: the roster's own columns, then field columns it does not have yet. */
export function columnsOf(design: Design | null | undefined): string[] {
  const cols = [...(design?.roster?.columns ?? [])];
  const seen = new Set(cols.map((c) => c.toLowerCase()));
  for (const f of fieldsOf(design)) {
    if (!seen.has(f.column.toLowerCase())) {
      cols.push(f.column);
      seen.add(f.column.toLowerCase());
    }
  }
  return cols;
}

/** The design's roster with every column present and every row as long as the columns. */
export function rosterOf(design: Design | null | undefined): Roster {
  const columns = columnsOf(design);
  const src = design?.roster;
  const at = columns.map((c) => src?.columns.findIndex((x) => x.toLowerCase() === c.toLowerCase()) ?? -1);
  const rows = (src?.rows ?? []).map((r) => at.map((i) => (i >= 0 ? (r[i] ?? '') : '')));
  return { columns, rows };
}

/** The roster as stored: rows that have at least one name; `null` when there are none. */
export function storedRoster(r: Roster): Roster | null {
  const rows = r.rows.filter((row) => row.some((c) => c.trim()));
  return rows.length ? { columns: r.columns.slice(), rows: rows.map((row) => row.map((c) => c.trim())) } : null;
}

export function setCell(r: Roster, row: number, col: number, value: string): Roster {
  const rows = r.rows.map((x) => x.slice());
  while (rows.length <= row) rows.push(r.columns.map(() => ''));
  rows[row] = r.columns.map((_, i) => (i === col ? value : (rows[row][i] ?? '')));
  return { columns: r.columns.slice(), rows };
}

export function addRow(r: Roster): Roster {
  return { columns: r.columns.slice(), rows: [...r.rows.map((x) => x.slice()), r.columns.map(() => '')] };
}

export function removeRow(r: Roster, index: number): Roster {
  return { columns: r.columns.slice(), rows: r.rows.filter((_, i) => i !== index) };
}

/**
 * Read pasted text or a CSV file: tab, `;` or `,` separated (the most frequent one in the first
 * line), quoted cells with `""`, a byte-order mark, CRLF; empty lines are dropped.
 */
export function parseTable(text: string): string[][] {
  const src = text.replace(/^﻿/, '').replace(/\r\n?/g, '\n');
  const first = src.split('\n').find((l) => l.trim()) ?? '';
  const count = (ch: string) => first.split(ch).length - 1;
  const sep = count('\t') > 0 ? '\t' : count(';') >= count(',') && count(';') > 0 ? ';' : count(',') > 0 ? ',' : '\t';
  const rows: string[][] = [];
  let row: string[] = [];
  let cell = '';
  let quoted = false;
  for (let i = 0; i < src.length; i++) {
    const ch = src[i];
    if (quoted) {
      if (ch === '"' && src[i + 1] === '"') {
        cell += '"';
        i++;
      } else if (ch === '"') quoted = false;
      else cell += ch;
    } else if (ch === '"' && !cell.trim()) {
      quoted = true;
      cell = '';
    } else if (ch === sep) {
      row.push(cell.trim());
      cell = '';
    } else if (ch === '\n') {
      row.push(cell.trim());
      rows.push(row);
      row = [];
      cell = '';
    } else cell += ch;
  }
  if (cell.length || row.length) {
    row.push(cell.trim());
    rows.push(row);
  }
  return rows.filter((r) => r.some((c) => c));
}

/**
 * Add a table to the list. A first row that names list columns is a header (cells go to the
 * columns by name); otherwise cells fill the columns in order. Returns the new roster and how
 * many rows were added.
 */
export function addTable(r: Roster, table: string[][]): { roster: Roster; added: number } {
  if (!table.length || !r.columns.length) return { roster: r, added: 0 };
  const lower = r.columns.map((c) => c.toLowerCase());
  const head = table[0].map((c) => c.trim().toLowerCase());
  const isHeader = head.some((c) => c && lower.includes(c));
  const map = isHeader ? head.map((c) => lower.indexOf(c)) : r.columns.map((_, i) => i);
  const body = isHeader ? table.slice(1) : table;
  const rows = r.rows.map((x) => x.slice()).filter((row) => row.some((c) => c.trim()));
  let added = 0;
  for (const line of body) {
    const row = r.columns.map(() => '');
    line.forEach((cell, i) => {
      const at = map[i];
      if (at !== undefined && at >= 0) row[at] = cell;
    });
    if (row.some((c) => c.trim())) {
      rows.push(row);
      added++;
    }
  }
  return { roster: { columns: r.columns.slice(), rows }, added };
}

/** The text of `column` in row `row` (`fallback` when empty). */
export function cellText(r: Roster, row: number, column: string, fallback: string): string {
  const c = r.columns.findIndex((x) => x.toLowerCase() === column.toLowerCase());
  const v = c >= 0 ? (r.rows[row]?.[c] ?? '').trim() : '';
  return v || fallback;
}

/** The command that shows row `row` (every field with its cell; empty cells keep the template text). */
export function rowCommand(design: Design, r: Roster, row: number): Command | null {
  const commands: Command[] = [];
  for (const f of fieldsOf(design)) {
    const o = design.objects.find((x) => x.id === f.id);
    if (!o || !isText(o)) continue;
    const text = cellText(r, row, f.column, f.text);
    if (text !== o.shape.text) commands.push({ type: 'update_object', object: { ...o, shape: { ...o.shape, text } } as KObject });
  }
  if (!commands.length) return null;
  return { type: 'batch', commands, label: 'Preview name' };
}

/** Short label of a row: its first non-empty cell. */
export function rowLabel(r: Roster, row: number): string {
  return r.rows[row]?.find((c) => c.trim())?.trim() ?? '';
}

/** A key for caching per-row results: the row's cells. */
export function rowKey(r: Roster, row: number): string {
  return JSON.stringify(r.columns.map((_, i) => (r.rows[row]?.[i] ?? '').trim()));
}

const UNITS = { en: ['h', 'min', 's'], tr: ['sa', 'dk', 'sn'] } as const;

/** "1 h 02 min", "12 min 05 s", "45 s" (Turkish: sa / dk / sn). */
export function formatDuration(seconds: number, lang: 'en' | 'tr' = 'en'): string {
  const [hu, mu, su] = UNITS[lang];
  if (!Number.isFinite(seconds) || seconds < 0) return '–';
  const s = Math.round(seconds);
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const sec = s % 60;
  if (h > 0) return `${h} ${hu} ${String(m).padStart(2, '0')} ${mu}`;
  if (m > 0) return `${m} ${mu} ${String(sec).padStart(2, '0')} ${su}`;
  return `${sec} ${su}`;
}

/** A file-name stem from a design name (characters file systems refuse replaced). */
export function safeStem(name: string, fallback = 'design'): string {
  const s = name.replace(/[\\/:*?"<>|\u0000-\u001f]+/g, '_').replace(/\s+/g, ' ').trim().replace(/^\.+/, '');
  return s.slice(0, 80) || fallback;
}

// ----- ZIP (stored entries, CRC-32, UTF-8 names) -------------------------------------------------

const CRC_TABLE = (() => {
  const t = new Uint32Array(256);
  for (let n = 0; n < 256; n++) {
    let c = n;
    for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    t[n] = c >>> 0;
  }
  return t;
})();

export function crc32(bytes: Uint8Array): number {
  let c = 0xffffffff;
  for (let i = 0; i < bytes.length; i++) c = CRC_TABLE[(c ^ bytes[i]) & 0xff] ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
}

/**
 * A ZIP archive of `files` (stored, no compression: machine files are small and compress poorly).
 * Names are UTF-8 (general purpose flag bit 11); a repeated name gets " (2)", " (3)", …
 */
export function zipFiles(files: { name: string; bytes: Uint8Array }[]): Uint8Array {
  const enc = new TextEncoder();
  const used = new Set<string>();
  const unique = (name: string) => {
    if (!used.has(name.toLowerCase())) {
      used.add(name.toLowerCase());
      return name;
    }
    const dot = name.lastIndexOf('.');
    const [stem, ext] = dot > 0 ? [name.slice(0, dot), name.slice(dot)] : [name, ''];
    for (let n = 2; ; n++) {
      const candidate = `${stem} (${n})${ext}`;
      if (!used.has(candidate.toLowerCase())) {
        used.add(candidate.toLowerCase());
        return candidate;
      }
    }
  };
  const entries = files.map((f) => ({ name: enc.encode(unique(f.name)), bytes: f.bytes, crc: crc32(f.bytes) }));
  const localSize = entries.reduce((n, e) => n + 30 + e.name.length + e.bytes.length, 0);
  const centralSize = entries.reduce((n, e) => n + 46 + e.name.length, 0);
  const out = new Uint8Array(localSize + centralSize + 22);
  const v = new DataView(out.buffer);
  let at = 0;
  const offsets: number[] = [];
  for (const e of entries) {
    offsets.push(at);
    v.setUint32(at, 0x04034b50, true);
    v.setUint16(at + 4, 20, true); // version needed
    v.setUint16(at + 6, 0x0800, true); // UTF-8 names
    v.setUint16(at + 8, 0, true); // stored
    v.setUint16(at + 10, 0, true); // time
    v.setUint16(at + 12, 0x21, true); // date 1980-01-01
    v.setUint32(at + 14, e.crc, true);
    v.setUint32(at + 18, e.bytes.length, true);
    v.setUint32(at + 22, e.bytes.length, true);
    v.setUint16(at + 26, e.name.length, true);
    v.setUint16(at + 28, 0, true);
    out.set(e.name, at + 30);
    out.set(e.bytes, at + 30 + e.name.length);
    at += 30 + e.name.length + e.bytes.length;
  }
  const central = at;
  entries.forEach((e, i) => {
    v.setUint32(at, 0x02014b50, true);
    v.setUint16(at + 4, 20, true); // version made by
    v.setUint16(at + 6, 20, true);
    v.setUint16(at + 8, 0x0800, true);
    v.setUint16(at + 10, 0, true);
    v.setUint16(at + 12, 0, true);
    v.setUint16(at + 14, 0x21, true);
    v.setUint32(at + 16, e.crc, true);
    v.setUint32(at + 20, e.bytes.length, true);
    v.setUint32(at + 24, e.bytes.length, true);
    v.setUint16(at + 28, e.name.length, true);
    // extra, comment, disk, internal attributes: 0
    v.setUint32(at + 38, 0, true); // external attributes
    v.setUint32(at + 42, offsets[i], true);
    out.set(e.name, at + 46);
    at += 46 + e.name.length;
  });
  v.setUint32(at, 0x06054b50, true);
  v.setUint16(at + 8, entries.length, true);
  v.setUint16(at + 10, entries.length, true);
  v.setUint32(at + 12, at - central, true);
  v.setUint32(at + 16, central, true);
  return out;
}

/** Base64 to bytes (templates of the editor are stored as base64). */
export function fromBase64(b64: string): Uint8Array {
  const bin = atob(b64);
  const out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
  return out;
}
