// Generic thread colours of the built-in elements (no brand, no code: the user's chart matching
// applies after inserting). Names in English (stored in the element data) and Turkish (used when
// the UI inserts an element in Turkish).

import type { Thread } from '@kasnak/engine-api';
import type { LocalizedName } from './types';

export interface ElementThread extends Thread {
  /** Localised names; `name` is the English one. */
  names: LocalizedName;
}

const th = (color: string, en: string, tr: string): ElementThread => ({ color, name: en, names: { en, tr } });

export const THREADS = {
  navy: th('#1f2a44', 'Navy', 'Lacivert'),
  gold: th('#c4962c', 'Old gold', 'Eski altın'),
  leaf: th('#3d7a3a', 'Leaf green', 'Yaprak yeşili'),
  sage: th('#7fa86a', 'Sage green', 'Adaçayı yeşili'),
  rose: th('#c23b4e', 'Rose red', 'Gül kırmızısı'),
  wine: th('#7a1f2b', 'Wine red', 'Şarap kırmızısı'),
  blush: th('#e7a3ac', 'Blush pink', 'Pudra pembe'),
  royal: th('#2f5fae', 'Royal blue', 'Kraliyet mavisi'),
  cream: th('#f2e8cf', 'Cream', 'Krem'),
  charcoal: th('#2b2b2e', 'Charcoal', 'Antrasit'),
} as const;

export type ThreadKey = keyof typeof THREADS;

/** A plain `Thread` (what designs store) of an element thread. */
export function plainThread(t: ElementThread | Thread): Thread {
  const out: Thread = { color: t.color, name: t.name };
  if (t.brand) out.brand = t.brand;
  if (t.code) out.code = t.code;
  return out;
}

/** The Turkish (or English) name of a known element thread colour, else the thread's own name. */
export function localThreadName(t: Thread, lang: 'en' | 'tr'): string {
  const known = Object.values(THREADS).find((x) => x.color.toLowerCase() === t.color.toLowerCase() && x.name === t.name);
  return known ? known.names[lang] : t.name;
}
