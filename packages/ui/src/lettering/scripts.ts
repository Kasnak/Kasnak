// Chinese, Japanese and Korean lettering (D-112): which built-in fonts are for which language, and
// the font that has the characters of a text (also for Cyrillic, Greek and Vietnamese text, D-115).

import { useEffect, useState } from 'react';
import { DEFAULT_BUILTIN_FONT, type FontRef } from '@kasnak/engine-api';
import type { Controller } from '../store/controller';
import { loadFontInfo } from './fonts';

export type Script = 'chinese' | 'japanese' | 'korean';
export const SCRIPTS: Script[] = ['chinese', 'japanese', 'korean'];

const KANA = /[\u3041-\u30ff]/;
const HANGUL = /[\uac00-\ud7a3\u3131-\u318e]/;
const HAN = /\p{Script=Han}/u;
/** Greek, Cyrillic and the Vietnamese letters (D-115): not every font has them. */
const MORE = /[\u0370-\u04ff\u01a0\u01a1\u01af\u01b0\u1ea0-\u1ef9]/;

/** The plain font of each language: chosen for new text. */
const PLAIN = { simplified: 'kasnak-chinese-simplified', traditional: 'kasnak-chinese-traditional', japanese: 'kasnak-japanese', korean: 'kasnak-korean' };

/** Language of a built-in font, by its name (null: for Latin text). */
export function fontScript(name: string): Script | null {
  return SCRIPTS.find((s) => name.startsWith(`kasnak-${s}`)) ?? null;
}

/** The languages a text may be in (Chinese characters are used in two of them). */
export function textScripts(text: string): Set<Script> {
  if (KANA.test(text)) return new Set(['japanese']);
  const out = new Set<Script>();
  if (HANGUL.test(text)) out.add('korean');
  if (HAN.test(text)) out.add('chinese').add('japanese');
  return out;
}

/** "Embroidery" in the writing of a font: its preview while the text is in another language. */
export function scriptSample(name: string): string {
  if (name.startsWith('kasnak-chinese-traditional')) return '刺繡';
  return { chinese: '刺绣', japanese: '刺しゅう', korean: '자수' }[fontScript(name) ?? 'chinese'];
}

/** Chinese characters alone can be any of three fonts: the user's own language first. */
function hanFonts(languages: readonly string[]): string[] {
  const own = languages.map((l) => (/^ja/i.test(l) ? PLAIN.japanese : /^zh-(tw|hk|mo|hant)/i.test(l) ? PLAIN.traditional : /^zh/i.test(l) ? PLAIN.simplified : null));
  return [...new Set([...own.filter((f): f is string => !!f), PLAIN.simplified, PLAIN.traditional, PLAIN.japanese])];
}

/** The built-in font for a Chinese, Japanese or Korean text, or the first that has every letter of a Greek,
 * Cyrillic or Vietnamese text; null for other text. */
export async function scriptFont(c: Controller, text: string, languages: readonly string[] = navigator.languages ?? []): Promise<FontRef | null> {
  const font = (name: string): FontRef | null => (c.store.getState().fonts.builtin.includes(name) ? { source: 'builtin', name } : null);
  if (KANA.test(text)) return font(PLAIN.japanese);
  if (HANGUL.test(text)) return font(PLAIN.korean);
  const han = [...text].filter((ch) => HAN.test(ch));
  if (!han.length) return MORE.test(text) ? letterFont(c, text) : null;
  const fonts = hanFonts(languages).map(font).filter((f): f is FontRef => !!f);
  for (const f of fonts) {
    const chars = new Set((await loadFontInfo(c.engine, f))?.chars);
    if (han.every((ch) => chars.has(ch))) return f;
  }
  return fonts[0] ?? null;
}

/** The default font first, then the plain sans, then the others in list order (not the East Asian ones). */
async function letterFont(c: Controller, text: string): Promise<FontRef | null> {
  const builtin = c.store.getState().fonts.builtin;
  const letters = [...new Set(text)].filter((ch) => /\p{L}/u.test(ch));
  for (const name of new Set([DEFAULT_BUILTIN_FONT, 'kasnak-geometric', ...builtin])) {
    if (!builtin.includes(name) || fontScript(name)) continue;
    const font: FontRef = { source: 'builtin', name };
    const chars = new Set((await loadFontInfo(c.engine, font))?.chars);
    if (letters.every((ch) => chars.has(ch))) return font;
  }
  return null;
}

/** `scriptFont` for React (null while it is not known). */
export function useScriptFont(c: Controller, text: string): FontRef | null {
  const [state, setState] = useState<{ text: string; font: FontRef | null } | null>(null);
  useEffect(() => {
    let live = true;
    void scriptFont(c, text).then((font) => live && setState({ text, font }));
    return () => {
      live = false;
    };
  }, [c, text]);
  return state?.text === text ? state.font : null;
}

/** Fonts that new text leaves by itself when it gets Chinese, Japanese or Korean characters. */
export const followsText = (f: FontRef): boolean => f.source === 'builtin' && (f.name === DEFAULT_BUILTIN_FONT || Object.values(PLAIN).includes(f.name));
