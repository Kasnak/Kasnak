// ui-decor (K5): small colour helpers (HSL) for the blend's second thread and the badge colours.

import { parseHex, toHex } from '../lib/color';

export function hexToHsl(hex: string): { h: number; s: number; l: number } {
  const c = parseHex(hex) ?? { r: 128, g: 128, b: 128 };
  const r = c.r / 255;
  const g = c.g / 255;
  const b = c.b / 255;
  const max = Math.max(r, g, b);
  const min = Math.min(r, g, b);
  const l = (max + min) / 2;
  if (max === min) return { h: 0, s: 0, l };
  const d = max - min;
  const s = l > 0.5 ? d / (2 - max - min) : d / (max + min);
  let h = max === r ? (g - b) / d + (g < b ? 6 : 0) : max === g ? (b - r) / d + 2 : (r - g) / d + 4;
  h *= 60;
  return { h, s, l };
}

export function hslToHex(h: number, s: number, l: number): string {
  const ll = Math.max(0, Math.min(1, l));
  const ss = Math.max(0, Math.min(1, s));
  const k = (n: number) => (n + h / 30) % 12;
  const a = ss * Math.min(ll, 1 - ll);
  const f = (n: number) => ll - a * Math.max(-1, Math.min(k(n) - 3, Math.min(9 - k(n), 1)));
  return toHex({ r: Math.round(f(0) * 255), g: Math.round(f(8) * 255), b: Math.round(f(4) * 255) });
}

/** A distinct, readable colour for unit / link number `i` (badges). */
export function badgeColor(i: number): string {
  return hslToHex((i * 137.5 + 200) % 360, 0.62, 0.42);
}
