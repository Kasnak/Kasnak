// Team names / personalisation (LT-22, D-56), pure parts: placeholders, the roster grid, pasted or
// imported tables, and the design as one roster row.

import type { Command, Design, KObject, Roster } from '@kasnak/engine-api';

export interface Placeholder {
  id: string;
  column: string;
  /** The template (preview) text. */
  text: string;
}

/** Text objects marked as personalisation fields, in sewing order. */
export function placeholders(design: Design | null | undefined): Placeholder[] {
  const out: Placeholder[] = [];
  for (const o of design?.objects ?? []) {
    if (o.shape.type === 'text' && o.shape.placeholder && o.shape.placeholder.trim()) out.push({ id: o.id, column: o.shape.placeholder.trim(), text: o.shape.text });
  }
  return out;
}

/** Columns of the grid: the roster's own columns, then placeholder columns it doesn't have yet. */
export function rosterColumns(design: Design | null | undefined): string[] {
  const cols = [...(design?.roster?.columns ?? [])];
  const lower = new Set(cols.map((c) => c.toLowerCase()));
  for (const p of placeholders(design)) {
    if (!lower.has(p.column.toLowerCase())) {
      cols.push(p.column);
      lower.add(p.column.toLowerCase());
    }
  }
  return cols;
}

/** The design's roster with every column present and rows padded to the columns. */
export function normalizedRoster(design: Design | null | undefined): Roster {
  const columns = rosterColumns(design);
  const src = design?.roster;
  const index = (c: string) => src?.columns.findIndex((x) => x.toLowerCase() === c.toLowerCase()) ?? -1;
  const map = columns.map(index);
  const rows = (src?.rows ?? []).map((r) => map.map((i) => (i >= 0 ? (r[i] ?? '') : '')));
  return { columns, rows };
}

export function setCell(r: Roster, row: number, col: number, value: string): Roster {
  const rows = r.rows.map((x) => x.slice());
  while (rows.length <= row) rows.push(r.columns.map(() => ''));
  rows[row] = r.columns.map((_, i) => (i === col ? value : (rows[row][i] ?? '')));
  return { columns: r.columns.slice(), rows: trimEmptyRows(rows) };
}

export function addRow(r: Roster, at = r.rows.length): Roster {
  const rows = r.rows.map((x) => x.slice());
  rows.splice(at, 0, r.columns.map(() => ''));
  return { columns: r.columns.slice(), rows };
}

export function removeRows(r: Roster, indices: number[]): Roster {
  const drop = new Set(indices);
  return { columns: r.columns.slice(), rows: r.rows.filter((_, i) => !drop.has(i)) };
}

export function moveRow(r: Roster, from: number, to: number): Roster {
  const rows = r.rows.map((x) => x.slice());
  if (from < 0 || from >= rows.length || to < 0 || to >= rows.length) return r;
  const [m] = rows.splice(from, 1);
  rows.splice(to, 0, m);
  return { columns: r.columns.slice(), rows };
}

/** Trailing rows with no text are dropped (an empty last row is only the editing row). */
function trimEmptyRows(rows: string[][]): string[][] {
  let n = rows.length;
  while (n > 0 && rows[n - 1].every((c) => !c.trim())) n--;
  return rows.slice(0, n);
}

/** Read a pasted / imported table: tab, semicolon or comma separated, with "quoted" cells. */
export function parseTable(text: string): string[][] {
  const src = text.replace(/^﻿/, '').replace(/\r\n?/g, '\n');
  const firstLine = src.split('\n').find((l) => l.trim()) ?? '';
  const sep = firstLine.includes('\t') ? '\t' : (firstLine.match(/;/g)?.length ?? 0) > (firstLine.match(/,/g)?.length ?? 0) ? ';' : firstLine.includes(',') ? ',' : '\t';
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
      continue;
    }
    if (ch === '"' && !cell.trim()) {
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
 * Put a table into the roster from (row, col): a first row naming the columns maps cells by name
 * (an import with headers); otherwise cells go to the columns in order from `col`.
 */
export function pasteTable(r: Roster, table: string[][], row = r.rows.length, col = 0): { roster: Roster; rows: number } {
  if (!table.length) return { roster: r, rows: 0 };
  const header = table[0].map((h) => r.columns.findIndex((c) => c.toLowerCase() === h.trim().toLowerCase()));
  const named = table.length > 1 && header.some((i) => i >= 0) && header.filter((i) => i >= 0).length >= Math.min(r.columns.length, table[0].length);
  const body = named ? table.slice(1) : table;
  const rows = r.rows.map((x) => x.slice());
  body.forEach((cells, k) => {
    const at = row + k;
    while (rows.length <= at) rows.push(r.columns.map(() => ''));
    const target = rows[at];
    cells.forEach((v, j) => {
      const ci = named ? header[j] : col + j;
      if (ci >= 0 && ci < r.columns.length) target[ci] = v;
    });
  });
  return { roster: { columns: r.columns.slice(), rows: trimEmptyRows(rows) }, rows: body.length };
}

/** The roster as the design stores it (null when empty). */
export function storedRoster(r: Roster): Roster | null {
  const rows = trimEmptyRows(r.rows);
  return r.columns.length && rows.length ? { columns: r.columns.slice(), rows } : r.columns.length ? { columns: r.columns.slice(), rows: [] } : null;
}

/** The text of placeholder `p` in roster row `row` (an empty cell = the template text). */
export function cellText(r: Roster, row: number, column: string, fallback: string): string {
  const ci = r.columns.findIndex((c) => c.toLowerCase() === column.toLowerCase());
  const v = ci >= 0 ? r.rows[row]?.[ci] : undefined;
  return v && v.trim() ? v : fallback;
}

/** Commands showing roster row `row` (for a live preview; never committed). */
export function rowPreviewCommand(design: Design, r: Roster, row: number): Command | null {
  const cmds: Command[] = [];
  for (const o of design.objects) {
    if (o.shape.type !== 'text' || !o.shape.placeholder) continue;
    const text = cellText(r, row, o.shape.placeholder, o.shape.text);
    if (text !== o.shape.text) cmds.push({ type: 'update_object', object: { ...o, shape: { ...o.shape, text } } as KObject });
  }
  return cmds.length ? { type: 'batch', commands: cmds, label: '' } : null;
}

/** Label of a roster row for lists ("Ece · 7"). */
export function rowLabel(r: Roster, row: number): string {
  return (r.rows[row] ?? []).filter((c) => c.trim()).join(' · ');
}
