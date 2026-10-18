// Colour harmony helper (CO-12): colours that go with a thread — complementary, analogous,
// triadic, split-complementary, tetradic and tints / shades — each matched to the nearest thread
// of the chosen chart, so every suggestion is a thread the user can buy (or owns, with "My
// stash"). Hue rotations happen in HSL; the chart match uses CIEDE2000.

import type { Thread } from '@kasnak/engine-api';
import { parseHex, toHex } from '../lib/color';
import { nearestIn } from './charts';

export type HarmonyKind = 'complementary' | 'analogous' | 'triadic' | 'split' | 'tetradic' | 'shades';

export const HARMONY_KINDS: HarmonyKind[] = ['complementary', 'analogous', 'triadic', 'split', 'tetradic', 'shades'];

interface Hsl {
  h: number;
  s: number;
  l: number;
}

export function hexToHsl(hex: string): Hsl | null {
  const c = parseHex(hex);
  if (!c) return null;
  const r = c.r / 255;
  const g = c.g / 255;
  const b = c.b / 255;
  const max = Math.max(r, g, b);
  const min = Math.min(r, g, b);
  const l = (max + min) / 2;
  const d = max - min;
  if (d === 0) return { h: 0, s: 0, l };
  const s = d / (1 - Math.abs(2 * l - 1));
  let h: number;
  if (max === r) h = ((g - b) / d) % 6;
  else if (max === g) h = (b - r) / d + 2;
  else h = (r - g) / d + 4;
  return { h: (h * 60 + 360) % 360, s, l };
}

export function hslToHex({ h, s, l }: Hsl): string {
  const c = (1 - Math.abs(2 * l - 1)) * s;
  const x = c * (1 - Math.abs(((h / 60) % 2) - 1));
  const m = l - c / 2;
  const [r, g, b] = h < 60 ? [c, x, 0] : h < 120 ? [x, c, 0] : h < 180 ? [0, c, x] : h < 240 ? [0, x, c] : h < 300 ? [x, 0, c] : [c, 0, x];
  return toHex({ r: (r + m) * 255, g: (g + m) * 255, b: (b + m) * 255 });
}

const rot = (hsl: Hsl, deg: number): string => hslToHex({ ...hsl, h: (hsl.h + deg + 360) % 360 });

/** Target colours of a harmony (without the base colour itself). */
export function harmonyTargets(hex: string, kind: HarmonyKind): string[] {
  const hsl = hexToHsl(hex);
  if (!hsl) return [];
  switch (kind) {
    case 'complementary':
      return [rot(hsl, 180)];
    case 'analogous':
      return [rot(hsl, -30), rot(hsl, 30)];
    case 'triadic':
      return [rot(hsl, 120), rot(hsl, 240)];
    case 'split':
      return [rot(hsl, 150), rot(hsl, 210)];
    case 'tetradic':
      return [rot(hsl, 90), rot(hsl, 180), rot(hsl, 270)];
    case 'shades': {
      const out: string[] = [];
      for (const l of [hsl.l - 0.3, hsl.l - 0.15, hsl.l + 0.15, hsl.l + 0.3]) if (l > 0.04 && l < 0.97) out.push(hslToHex({ ...hsl, l }));
      return out;
    }
  }
}

export interface HarmonySuggestion {
  kind: HarmonyKind;
  /** Chart threads nearest to the targets (duplicates and the base thread removed). */
  threads: { thread: Thread; target: string; distance: number }[];
}

/**
 * Harmonies of `hex` limited to `chart` (CO-12). A thread equal to the base colour is never
 * suggested; a grey base (no hue) only gets shades.
 */
export function harmonySuggestions(hex: string, chart: Thread[], kinds: HarmonyKind[] = HARMONY_KINDS): HarmonySuggestion[] {
  const hsl = hexToHsl(hex);
  if (!hsl || !chart.length) return [];
  const grey = hsl.s < 0.08;
  const base = hex.toLowerCase();
  return kinds
    .filter((k) => !grey || k === 'shades')
    .map((kind) => {
      const seen = new Set<string>([base]);
      const threads: HarmonySuggestion['threads'] = [];
      for (const target of harmonyTargets(hex, kind)) {
        const m = nearestIn(target, chart, 3).find((x) => !seen.has(x.thread.color.toLowerCase()));
        if (!m) continue;
        seen.add(m.thread.color.toLowerCase());
        threads.push({ thread: m.thread, target, distance: m.distance });
      }
      return { kind, threads };
    })
    .filter((s) => s.threads.length > 0);
}
