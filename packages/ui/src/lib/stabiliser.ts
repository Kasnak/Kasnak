// Backing and topping recommendation for a fabric (EF-19). Built-in fabric profiles have a fixed
// recommendation (consistent with their notes); user fabrics use the built-in fabric they were made
// from, else keywords in their notes (English / Turkish). `null` = no recommendation known.

import type { FabricProfile } from '@kasnak/engine-api';

export type Backing = 'tear_away' | 'cut_away' | 'tear_or_cut' | 'light_or_none';
export type Topping = 'none' | 'water_soluble' | 'helps';
export type StabiliserTip = 'noStretch' | 'knockdown' | 'needleHoles' | 'capOrder';

export interface StabiliserAdvice {
  backing: Backing;
  topping: Topping;
  tip?: StabiliserTip;
}

export const BUILTIN_ADVICE: Record<string, StabiliserAdvice> = {
  'woven-cotton': { backing: 'tear_away', topping: 'none' },
  denim: { backing: 'tear_or_cut', topping: 'none' },
  pique: { backing: 'cut_away', topping: 'helps' },
  knit: { backing: 'cut_away', topping: 'none', tip: 'noStretch' },
  fleece: { backing: 'cut_away', topping: 'water_soluble', tip: 'knockdown' },
  towel: { backing: 'tear_or_cut', topping: 'water_soluble', tip: 'knockdown' },
  felt: { backing: 'light_or_none', topping: 'none' },
  leather: { backing: 'tear_or_cut', topping: 'none', tip: 'needleHoles' },
  cap: { backing: 'tear_away', topping: 'none', tip: 'capOrder' },
};

/** Recommendation from free-text notes; null when the notes name no backing. */
export function adviceFromNotes(notes: string): StabiliserAdvice | null {
  const s = notes.toLowerCase();
  const cut = /cut[\s-]?away|kesilebilir|kesilen/.test(s);
  const tear = /tear[\s-]?away|yırtılabilir|yırtılan/.test(s);
  const none = /\bno (backing|stabili[sz]er)\b|telasız/.test(s);
  const water = /water[\s-]?soluble|suda çözünen/.test(s);
  const topping = /topping|üst film/.test(s);
  if (!cut && !tear && !none && !water) return null;
  const backing: Backing = cut && tear ? 'tear_or_cut' : cut ? 'cut_away' : tear ? 'tear_away' : 'light_or_none';
  return { backing, topping: water ? 'water_soluble' : topping ? 'helps' : 'none' };
}

/** The recommendation for a fabric (built-in id, the fabric it was based on, or its notes). */
export function stabiliserAdvice(f: FabricProfile & { basedOn?: string }): StabiliserAdvice | null {
  return BUILTIN_ADVICE[f.id] ?? (f.basedOn ? BUILTIN_ADVICE[f.basedOn] : undefined) ?? adviceFromNotes(f.notes);
}
