// Letters of a text object and their per-letter adjustments (LT-10, D-54): pure helpers.
// A letter index counts the characters (code points) of `text`, '\n' excluded — like Rust
// `GlyphOverride::index`.

import type { GlyphOverride, Point, TextSpec } from '@kasnak/engine-api';

export interface LetterRef {
  /** Letter index (GlyphOverride.index). */
  index: number;
  ch: string;
  /** Line number (0-based). */
  line: number;
  /** Position inside its line (spaces included), i.e. the cluster index of the line. */
  col: number;
}

/** Every character of the text except '\n', with its line and column. */
export function letters(text: string): LetterRef[] {
  const out: LetterRef[] = [];
  let line = 0;
  let col = 0;
  for (const ch of Array.from(text)) {
    if (ch === '\n') {
      line++;
      col = 0;
      continue;
    }
    out.push({ index: out.length, ch, line, col });
    col++;
  }
  return out;
}

/** Characters of each line (code points). */
export function lineChars(text: string): string[][] {
  return text.split('\n').map((l) => Array.from(l));
}

/** Does a character leave ink (not white space)? */
export function isInked(ch: string): boolean {
  return !/^\s$/u.test(ch);
}

export const DEFAULT_OVERRIDE: Omit<GlyphOverride, 'index'> = { offset: { x: 0, y: 0 }, rotation_deg: 0, scale: 1, thread: null };

export function isDefaultOverride(o: GlyphOverride): boolean {
  return Math.abs(o.offset.x) < 1e-6 && Math.abs(o.offset.y) < 1e-6 && Math.abs(o.rotation_deg) < 1e-6 && Math.abs(o.scale - 1) < 1e-6 && (o.thread === null || o.thread === undefined);
}

/** The override of letter `index` (defaults when there is none). */
export function overrideOf(spec: Pick<TextSpec, 'glyph_overrides'>, index: number): GlyphOverride {
  const o = spec.glyph_overrides?.find((g) => g.index === index);
  return o ? { ...o, offset: { ...o.offset } } : { index, ...DEFAULT_OVERRIDE, offset: { x: 0, y: 0 } };
}

const round = (v: number, d = 3) => Math.round(v * 10 ** d) / 10 ** d;

/** Sorted overrides without defaults, rounded; `undefined` when none are left (keeps old files tidy). */
export function normalizeOverrides(list: GlyphOverride[]): GlyphOverride[] | undefined {
  const byIndex = new Map<number, GlyphOverride>();
  for (const g of list) {
    const n: GlyphOverride = {
      index: g.index,
      offset: { x: round(g.offset.x), y: round(g.offset.y) },
      rotation_deg: round(g.rotation_deg, 2),
      scale: round(g.scale, 3),
      thread: g.thread ?? null,
    };
    if (!isDefaultOverride(n)) byIndex.set(n.index, n);
    else byIndex.delete(n.index);
  }
  const out = [...byIndex.values()].sort((a, b) => a.index - b.index);
  return out.length ? out : undefined;
}

/** Spec with the overrides of `indices` changed by `patch` (a function of the current override). */
export function withOverrides<T extends Pick<TextSpec, 'glyph_overrides'>>(spec: T, indices: number[], patch: (o: GlyphOverride) => Partial<GlyphOverride>): T {
  const current = new Map((spec.glyph_overrides ?? []).map((g) => [g.index, g]));
  for (const i of indices) {
    const cur = overrideOf(spec, i);
    current.set(i, { ...cur, ...patch(cur), index: i });
  }
  const next = normalizeOverrides([...current.values()]);
  const out = { ...spec } as T;
  if (next) out.glyph_overrides = next;
  else delete out.glyph_overrides;
  return out;
}

/** Spec with the overrides of `indices` removed (all when `indices` is null). */
export function resetOverrides<T extends Pick<TextSpec, 'glyph_overrides'>>(spec: T, indices: number[] | null): T {
  const out = { ...spec } as T;
  const left = indices === null ? [] : (spec.glyph_overrides ?? []).filter((g) => !indices.includes(g.index));
  if (left.length) out.glyph_overrides = left;
  else delete out.glyph_overrides;
  return out;
}

/**
 * Keep per-letter adjustments on the same letters when the text is edited: letters in the
 * unchanged start keep their index, letters in the unchanged end move with the edit, adjustments
 * of replaced letters are dropped.
 */
export function remapOverrides(oldText: string, newText: string, list: GlyphOverride[] | undefined): GlyphOverride[] | undefined {
  if (!list?.length || oldText === newText) return list;
  const a = letters(oldText).map((l) => l.ch);
  const b = letters(newText).map((l) => l.ch);
  let pre = 0;
  while (pre < a.length && pre < b.length && a[pre] === b[pre]) pre++;
  let suf = 0;
  while (suf < a.length - pre && suf < b.length - pre && a[a.length - 1 - suf] === b[b.length - 1 - suf]) suf++;
  const shift = b.length - a.length;
  const out: GlyphOverride[] = [];
  for (const g of list) {
    if (g.index < pre) out.push(g);
    else if (g.index >= a.length - suf && g.index < a.length) out.push({ ...g, index: g.index + shift });
  }
  return out.length ? out.sort((x, y) => x.index - y.index) : undefined;
}

/** Thread a letter sews in: its override, else the alternating threads, else the object's. */
export function letterThread(spec: Pick<TextSpec, 'glyph_overrides' | 'alternate_threads' | 'text'>, index: number, objectThread: number): number {
  const o = spec.glyph_overrides?.find((g) => g.index === index);
  if (o && o.thread !== null && o.thread !== undefined) return o.thread;
  const alt = spec.alternate_threads ?? [];
  if (alt.length) {
    // Alternating colours cycle over the inked letters only (spaces don't use up a colour).
    const ls = letters(spec.text);
    let k = 0;
    for (const l of ls) {
      if (l.index === index) return alt[k % alt.length];
      if (isInked(l.ch)) k++;
    }
  }
  return objectThread;
}

/** Sewing order of the inked letters for `letter_order` (LT-14). */
export function letterSewingOrder(spec: Pick<TextSpec, 'text' | 'letter_order'>): number[] {
  const inked = letters(spec.text).filter((l) => isInked(l.ch));
  if (spec.letter_order !== 'centre_out') return inked.map((l) => l.index);
  // Per line: middle letter first, then alternately right and left.
  const out: number[] = [];
  const byLine = new Map<number, LetterRef[]>();
  for (const l of inked) byLine.set(l.line, [...(byLine.get(l.line) ?? []), l]);
  for (const line of [...byLine.keys()].sort((x, y) => x - y)) {
    const ls = byLine.get(line)!;
    const mid = Math.floor((ls.length - 1) / 2);
    out.push(ls[mid].index);
    for (let d = 1; out.length < inked.length && (mid + d < ls.length || mid - d >= 0); d++) {
      if (mid + d < ls.length) out.push(ls[mid + d].index);
      if (mid - d >= 0) out.push(ls[mid - d].index);
    }
  }
  return out;
}

/** Rotate a vector by `deg` degrees (clockwise on screen, Y down). */
export function rotateVec(v: Point, deg: number): Point {
  const r = (deg * Math.PI) / 180;
  const c = Math.cos(r);
  const s = Math.sin(r);
  return { x: v.x * c - v.y * s, y: v.x * s + v.y * c };
}
