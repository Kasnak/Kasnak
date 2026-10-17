// Fabric colour handling: parsing, mixing and the derived tones every drawing uses so the shading
// stays believable on white, black and saturated fabrics.

export interface Rgb {
  r: number;
  g: number;
  b: number;
}

const clamp01 = (v: number): number => Math.min(1, Math.max(0, v));

/** Parse `#rgb`, `#rgba`, `#rrggbb`, `#rrggbbaa` or `rgb()/rgba()` (alpha ignored). */
export function parseColor(input: string): Rgb | null {
  const s = input.trim().toLowerCase();
  let m = /^#([0-9a-f]{3,4})$/.exec(s);
  if (m) {
    const h = m[1];
    return { r: parseInt(h[0] + h[0], 16), g: parseInt(h[1] + h[1], 16), b: parseInt(h[2] + h[2], 16) };
  }
  m = /^#([0-9a-f]{6})(?:[0-9a-f]{2})?$/.exec(s);
  if (m) {
    const h = m[1];
    return { r: parseInt(h.slice(0, 2), 16), g: parseInt(h.slice(2, 4), 16), b: parseInt(h.slice(4, 6), 16) };
  }
  m = /^rgba?\(\s*(\d{1,3})\s*[,\s]\s*(\d{1,3})\s*[,\s]\s*(\d{1,3})\s*(?:[,/]\s*[\d.]+%?\s*)?\)$/.exec(s);
  if (m) {
    const r = Number(m[1]);
    const g = Number(m[2]);
    const b = Number(m[3]);
    if (r > 255 || g > 255 || b > 255) return null;
    return { r, g, b };
  }
  return null;
}

export function toHex(c: Rgb): string {
  const h = (v: number): string =>
    Math.round(Math.min(255, Math.max(0, v)))
      .toString(16)
      .padStart(2, '0');
  return `#${h(c.r)}${h(c.g)}${h(c.b)}`;
}

/** `#rrggbb` (lower case) or `null` when the input is not a supported colour. */
export function normalizeColor(input: string): string | null {
  const c = parseColor(input);
  return c ? toHex(c) : null;
}

/** True when `input` is a colour the artwork accepts. */
export const isFabricColor = (input: string): boolean => parseColor(input) !== null;

export function mix(a: Rgb, b: Rgb, t: number): Rgb {
  return { r: a.r + (b.r - a.r) * t, g: a.g + (b.g - a.g) * t, b: a.b + (b.b - a.b) * t };
}

const lin = (v: number): number => {
  const c = v / 255;
  return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
};

/** WCAG relative luminance (0..1). */
export const luminance = (c: Rgb): number => 0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b);

/** Perceptual lightness (CIE L* / 100, 0..1). */
export function lightness(c: Rgb): number {
  const y = luminance(c);
  const l = y > 0.008856 ? 1.16 * Math.cbrt(y) - 0.16 : (903.3 * y) / 100;
  return clamp01(l);
}

const BLACK: Rgb = { r: 0, g: 0, b: 0 };
const WHITE: Rgb = { r: 255, g: 255, b: 255 };

/** Colours and shading strengths derived from one fabric colour. */
export interface Tones {
  /** The fabric colour, `#rrggbb`. */
  base: string;
  /** Perceptual lightness of the fabric (0 = black, 1 = white). */
  L: number;
  /** Inner side of the fabric seen through openings (in shade). */
  inside: string;
  /** A layer lying behind another one (back handle, under-placket). */
  under: string;
  /** Tone-on-tone topstitching thread. */
  stitch: string;
  /** Outer edge line. */
  edge: string;
  /** Colour for fine texture lines (ribs, weave): black on light fabric, white on dark. */
  ink: string;
  /** Opacity of a black shading layer of strength `k` (0..1+). */
  sA(k: number): number;
  /** Opacity of a white highlight layer of strength `k`. */
  hA(k: number): number;
  /** Opacity for `ink` texture lines of strength `k`. */
  inkA(k: number): number;
  /** A tint of the fabric (`t` < 0 darkens, `t` > 0 lightens). */
  tint(t: number): string;
}

const round3 = (n: number): number => Math.round(n * 1000) / 1000;

export function tonesFor(hex: string): Tones {
  const c = parseColor(hex);
  if (!c) throw new TypeError(`@kasnak/garments: not a colour: ${hex}`);
  const L = lightness(c);
  const sA = (k: number): number => round3(clamp01(k * (0.12 + 0.18 * L)));
  const hA = (k: number): number => round3(clamp01(k * (0.05 + 0.24 * (1 - L) ** 1.6)));
  const darkFabric = L < 0.32;
  const tint = (t: number): string => toHex(t < 0 ? mix(c, BLACK, -t) : mix(c, WHITE, t));
  return {
    base: toHex(c),
    L,
    inside: tint(-(0.16 + 0.1 * L)),
    under: tint(-(0.08 + 0.06 * L)),
    stitch: L > 0.42 ? tint(-0.32) : tint(0.3),
    edge: tint(-0.5),
    ink: darkFabric ? '#ffffff' : '#000000',
    sA,
    hA,
    inkA: (k: number) => (darkFabric ? hA(k * 0.9) : sA(k)),
    tint,
  };
}
