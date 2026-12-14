// The user's last image → embroidery choices (style, line art, contour), saved in the host
// settings and also used by "Digitize region" for the contour.

import type { AutoDigitizeOptions } from '@kasnak/engine-api';

export type DigitizePrefs = Pick<AutoDigitizeOptions, 'style' | 'line_art' | 'outlines' | 'outline_color' | 'outline_style' | 'outline_width_mm'> & {
  /** Portrait detail level 1–5. */
  portrait_detail: number;
};

/** Same as the engine's defaults (outlines off). */
export const DEFAULT_DIGITIZE_PREFS: DigitizePrefs = {
  style: 'auto',
  line_art: 'auto',
  outlines: false,
  outline_color: null,
  outline_style: 'bean',
  outline_width_mm: 0.9,
  portrait_detail: 3,
};

const STYLES: DigitizePrefs['style'][] = ['auto', 'logo', 'illustration', 'photo', 'portrait'];
const LINE_ART: DigitizePrefs['line_art'][] = ['auto', 'on', 'off'];
const OUTLINE_STYLES: DigitizePrefs['outline_style'][] = ['run', 'bean', 'satin'];

/** A stored value made safe (unknown / damaged fields fall back to the defaults). */
export function sanitizeDigitizePrefs(v: unknown): DigitizePrefs {
  const o = (v && typeof v === 'object' ? v : {}) as Partial<DigitizePrefs>;
  const d = DEFAULT_DIGITIZE_PREFS;
  return {
    style: STYLES.includes(o.style as DigitizePrefs['style']) ? (o.style as DigitizePrefs['style']) : d.style,
    line_art: LINE_ART.includes(o.line_art as DigitizePrefs['line_art']) ? (o.line_art as DigitizePrefs['line_art']) : d.line_art,
    outlines: typeof o.outlines === 'boolean' ? o.outlines : d.outlines,
    outline_color: typeof o.outline_color === 'string' && /^#[0-9a-f]{6}$/i.test(o.outline_color) ? o.outline_color.toLowerCase() : null,
    outline_style: OUTLINE_STYLES.includes(o.outline_style as DigitizePrefs['outline_style']) ? (o.outline_style as DigitizePrefs['outline_style']) : d.outline_style,
    outline_width_mm: typeof o.outline_width_mm === 'number' && o.outline_width_mm >= 0.3 && o.outline_width_mm <= 10 ? o.outline_width_mm : d.outline_width_mm,
    portrait_detail: typeof o.portrait_detail === 'number' && Number.isInteger(o.portrait_detail) && o.portrait_detail >= 1 && o.portrait_detail <= 5 ? o.portrait_detail : d.portrait_detail,
  };
}

/** The contour options passed to the engine (the width only matters for satin). */
export function outlineOptions(p: DigitizePrefs): Partial<AutoDigitizeOptions> {
  return { outlines: p.outlines, outline_color: p.outline_color, outline_style: p.outline_style, outline_width_mm: p.outline_width_mm };
}
