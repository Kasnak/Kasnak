// Color parsing and per-block palettes.

/** RGBA, 0–255 per channel. */
export type Rgba = [number, number, number, number];

/**
 * Parse '#rgb', '#rgba', '#rrggbb' or '#rrggbbaa' (the '#' is optional). Returns `null` for
 * anything else.
 */
export function parseHexColor(text: string | null | undefined): Rgba | null {
  if (typeof text !== 'string') return null;
  let s = text.trim();
  if (s.startsWith('#')) s = s.slice(1);
  if (!/^[0-9a-fA-F]+$/.test(s)) return null;
  if (s.length === 3 || s.length === 4) {
    const v = [...s].map((c) => parseInt(c + c, 16));
    return [v[0], v[1], v[2], s.length === 4 ? v[3] : 255];
  }
  if (s.length === 6 || s.length === 8) {
    const v: number[] = [];
    for (let i = 0; i < s.length; i += 2) v.push(parseInt(s.slice(i, i + 2), 16));
    return [v[0], v[1], v[2], s.length === 8 ? v[3] : 255];
  }
  return null;
}

/**
 * Colors used when a block has no (valid) thread color: a readable cycle so that mismatched
 * data still shows distinct blocks.
 */
export const FALLBACK_COLORS: readonly string[] = [
  '#1f5fbf',
  '#d0302b',
  '#2e9e44',
  '#e3a21a',
  '#7b3fb5',
  '#1aa3a3',
  '#d4508f',
  '#5a5a5a',
];

/** Palettes never grow beyond this many entries (hostile block indices wrap around). */
export const MAX_PALETTE_SIZE = 65536;

/**
 * RGBA bytes per color block (4 bytes each) for `blockCount` blocks. Block i uses
 * `threadColors[i]` when it parses, else a fallback color. At least one entry is returned.
 */
export function buildPalette(threadColors: readonly string[], blockCount: number): Uint8Array {
  const n = Math.min(MAX_PALETTE_SIZE, Math.max(1, blockCount, threadColors.length));
  const out = new Uint8Array(n * 4);
  for (let i = 0; i < n; i++) {
    const c = parseHexColor(threadColors[i]) ?? parseHexColor(FALLBACK_COLORS[i % FALLBACK_COLORS.length]);
    const rgba = c ?? [128, 128, 128, 255];
    out[i * 4] = rgba[0];
    out[i * 4 + 1] = rgba[1];
    out[i * 4 + 2] = rgba[2];
    out[i * 4 + 3] = 255; // thread is opaque; alpha in thread colors is ignored
  }
  return out;
}

/** CSS 'rgb(r g b)' strings for a palette built by `buildPalette`. */
export function paletteToCss(palette: Uint8Array): string[] {
  const out: string[] = [];
  for (let i = 0; i + 3 < palette.length; i += 4) {
    out.push(`rgb(${palette[i]} ${palette[i + 1]} ${palette[i + 2]})`);
  }
  return out;
}
