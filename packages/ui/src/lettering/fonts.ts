// Fonts for lettering (LT-02, LT-04, LT-15, LT-16, D-55): keys, groups, favourites, the user's own
// embroidery fonts, and the engine's font facts (`fontInfo`, cached per document).

import { useEffect, useState } from 'react';
import type { EngineApi, FontInfo, FontRef, KObject } from '@kasnak/engine-api';
import { DEFAULT_BUILTIN_FONT, SMALL_TEXT_FONT } from '@kasnak/engine-api';
import type { Controller } from '../store/controller';
import { cmdLabel } from '../app/labels';
import { errorMessage } from '../lib/format';
import { fromBase64, LETTERING_SETTINGS, MAX_FONT_BYTES, MAX_MY_FONTS, toBase64, type LetteringState, type MyFont } from './state';
import { rememberFontBytes } from './scratch';

export type FontCategory = 'script' | 'serif' | 'sans' | 'block' | 'small';
export const FONT_CATEGORIES: FontCategory[] = ['script', 'serif', 'sans', 'block', 'small'];

export function fontKey(f: FontRef): string {
  switch (f.source) {
    case 'builtin':
      return `b:${f.name}`;
    case 'system':
      return `s:${f.family}`;
    case 'embedded':
      return `e:${f.asset}`;
  }
}

/** Font of a key (system fonts regular; the bold / italic switches set the style). */
export function fontFromKey(key: string): FontRef {
  if (key.startsWith('s:')) return { source: 'system', family: key.slice(2), bold: false, italic: false };
  if (key.startsWith('e:')) return { source: 'embedded', asset: key.slice(2) };
  return { source: 'builtin', name: key.slice(2) };
}

export function prettyFontName(name: string): string {
  return name
    .split(/[-_]/)
    .map((w) => (w ? w[0].toUpperCase() + w.slice(1) : w))
    .join(' ');
}

/** Display name of a font (embedded fonts by the name of "my font" they came from). */
export function fontName(f: FontRef, myFonts: MyFont[] = []): string {
  if (f.source === 'builtin') return prettyFontName(f.name);
  if (f.source === 'system') return f.family;
  return myFonts.find((m) => m.asset === f.asset)?.name ?? f.asset.replace(/\.[^.]+$/, '');
}

/**
 * Group of a font for the picker. The engine does not say, so it is read from the name; small
 * fonts are the ones the engine recommends up to ~10 mm (LT-15).
 */
export function fontCategory(name: string, info?: FontInfo | null): FontCategory {
  const n = name.toLowerCase();
  if ((info && info.max_height_mm <= 12) || /\b(small|mini|tiny|micro)\b|-small\b/.test(n)) return 'small';
  if (/script|hand|brush|cursive|callig|pacifico|dancing|satisfy|vibes|lobster|comic|marker|signature|kalam|caveat|allura|sacramento|monogram/.test(n)) return 'script';
  if (/block|black|heavy|impact|college|varsity|stencil|anton|bebas|oswald|condensed|slab|mono|typewriter|athletic|jersey/.test(n)) return 'block';
  if (/sans/.test(n)) return 'sans';
  if (/serif|times|georgia|garamond|roman|book|playfair|merriweather|lora|baskerville|didot|bodoni|cambria|palatino|cormorant|caslon/.test(n)) return 'serif';
  return 'sans';
}

// ----- font facts (engine.fontInfo, LT-15 / LT-16) ------------------------------------------------

const infoCache = new WeakMap<EngineApi, Map<string, Promise<FontInfo | null>>>();

export function fontInfoAvailable(engine: EngineApi): boolean {
  return typeof engine.fontInfo === 'function';
}

/** Cached `engine.fontInfo(font)`; null when the engine has no answer. */
export function loadFontInfo(engine: EngineApi, font: FontRef): Promise<FontInfo | null> {
  if (!engine.fontInfo) return Promise.resolve(null);
  let m = infoCache.get(engine);
  if (!m) infoCache.set(engine, (m = new Map()));
  const k = fontKey(font);
  let p = m.get(k);
  if (!p) {
    p = engine.fontInfo(font).catch(() => null);
    m.set(k, p);
  }
  return p;
}

/** Font facts for React (undefined while loading, null when not available). */
export function useFontInfo(c: Controller, font: FontRef | null): FontInfo | null | undefined {
  const engine = c.engine;
  const key = font ? fontKey(font) : '';
  const [state, setState] = useState<{ key: string; info: FontInfo | null } | null>(null);
  useEffect(() => {
    if (!font) return;
    let live = true;
    void loadFontInfo(engine, font).then((info) => live && setState({ key, info }));
    return () => {
      live = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [engine, key]);
  if (!font) return null;
  return state && state.key === key ? state.info : undefined;
}

/** Where the letter height stands against the font's recommended range (LT-15). */
export function sizeStatus(height: number, info: FontInfo | null | undefined): 'ok' | 'small' | 'large' | null {
  if (!info || !(info.max_height_mm > 0)) return null;
  if (height < info.min_height_mm - 1e-6) return 'small';
  if (height > info.max_height_mm + 1e-6) return 'large';
  return 'ok';
}

/** Characters offered by the picker when the engine can't list a font's characters. */
export const FALLBACK_CHARS = Array.from(
  'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789ÇĞİÖŞÜçğıöşüÄËÏÖÜäëïöüÀÁÂÃÅÈÉÊÌÍÎÒÓÔÕÙÚÛÑàáâãåèéêìíîòóôõùúûñßÆæØøŒœ.,:;!?¡¿\'"&@#%*+-=/()[]{}<>_~°§©®™€£$¥♥★✓•…–—«»„“”‘’',
);

/** Groups of the character picker. */
export function charGroup(ch: string): 'letters' | 'accented' | 'digits' | 'punctuation' | 'symbols' | 'cjk' {
  if (/^[A-Za-z]$/.test(ch)) return 'letters';
  if (/^[\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}\p{Script=Hangul}\p{Script=Bopomofo}]$/u.test(ch)) return 'cjk';
  if (/^\p{L}$/u.test(ch)) return 'accented';
  if (/^\p{N}$/u.test(ch)) return 'digits';
  if (/^\p{P}$/u.test(ch)) return 'punctuation';
  return 'symbols';
}

// ----- favourites and my fonts -----------------------------------------------------------------

function patchLettering(c: Controller, patch: Partial<LetteringState>): LetteringState {
  const next = { ...c.store.getState().lettering, ...patch };
  c.store.setState({ lettering: next });
  return next;
}

export function toggleFavourite(c: Controller, key: string): void {
  const fav = c.store.getState().lettering.favourites;
  const next = fav.includes(key) ? fav.filter((k) => k !== key) : [...fav, key];
  patchLettering(c, { favourites: next });
  void c.root.host.saveSetting(LETTERING_SETTINGS.favourites, next).catch(() => undefined);
}

function saveMyFonts(c: Controller, list: MyFont[]): void {
  patchLettering(c, { myFonts: list });
  void c.root.host.saveSetting(LETTERING_SETTINGS.myFonts, list).catch(() => c.toast('error', c.t('lettering.wizard.saveFailed')));
}

/** Add a converted font to My fonts (same name = replaced). */
export function addMyFont(c: Controller, name: string, bytes: Uint8Array, notes: string[], source: string): MyFont | null {
  if (bytes.length > MAX_FONT_BYTES) {
    c.toast('error', c.t('lettering.wizard.tooBig'));
    return null;
  }
  const list = c.store.getState().lettering.myFonts;
  const clean = name.trim().slice(0, 80) || 'My font';
  const old = list.find((f) => f.name.toLowerCase() === clean.toLowerCase());
  const font: MyFont = { id: old?.id ?? `font-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 6)}`, name: clean, data: toBase64(bytes), size: bytes.length, notes, source, created: new Date().toISOString() };
  const next = [font, ...list.filter((f) => f !== old)].slice(0, MAX_MY_FONTS);
  saveMyFonts(c, next);
  return font;
}

export function removeMyFont(c: Controller, id: string): void {
  saveMyFonts(
    c,
    c.store.getState().lettering.myFonts.filter((f) => f.id !== id),
  );
  const fav = c.store.getState().lettering.favourites.filter((k) => k !== `m:${id}`);
  patchLettering(c, { favourites: fav });
}

/** Embed one of my fonts in the current design (an asset; the text's font change is the undo step). */
export async function embedMyFont(c: Controller, font: MyFont): Promise<FontRef | null> {
  const e = c.engine;
  if (!e.putAsset) {
    c.toast('error', c.t('lettering.fonts.noEmbed'));
    return null;
  }
  try {
    const bytes = fromBase64(font.data);
    const asset = await e.putAsset(bytes, `${font.name}.kasfont`);
    rememberFontBytes(c, asset, bytes);
    if (font.asset !== asset) {
      const list = c.store.getState().lettering.myFonts.map((f) => (f.id === font.id ? { ...f, asset } : f));
      saveMyFonts(c, list);
    }
    return { source: 'embedded', asset };
  } catch (err) {
    c.toast('error', c.t('errors.command', { message: errorMessage(err) }));
    return null;
  }
}

/** Use a font for text objects `ids` (one undo step); my fonts are embedded first. */
export async function applyFont(c: Controller, ids: string[], key: string): Promise<boolean> {
  let font: FontRef | null;
  if (key.startsWith('m:')) {
    const mine = c.store.getState().lettering.myFonts.find((f) => `m:${f.id}` === key);
    font = mine ? await embedMyFont(c, mine) : null;
  } else font = fontFromKey(key);
  if (!font) return false;
  const f = font;
  for (const id of ids) newTexts.get(c)?.delete(id);
  return c.updateObjects(ids, (o) => (o.shape.type === 'text' ? { ...o, shape: { ...o.shape, font: o.shape.font.source === 'system' && f.source === 'system' ? { ...f, bold: o.shape.font.bold, italic: o.shape.font.italic } : f } } : o), cmdLabel('lettering.cmd.font'), { endPreview: true });
}

// ----- small lettering (Zigzag head-to-head) ---------------------------------------------------------

/** The built-in font made for small lettering: offered, and picked for new text, below a font's range. */
export const SMALL_FONT: FontRef = { source: 'builtin', name: SMALL_TEXT_FONT };
export const isSmallFont = (f: FontRef): boolean => f.source === 'builtin' && f.name === SMALL_TEXT_FONT;

/** Text objects added in this session that may still switch to the small-text font. */
const newTexts = new WeakMap<Controller, Set<string>>();

/** A text object was just added with the default font (text tool, "Add text"). */
export function markNewText(c: Controller, id: string): void {
  let s = newTexts.get(c);
  if (!s) newTexts.set(c, (s = new Set()));
  s.add(id);
}

/** Was this text added in this session and never given a font by hand or by its size? */
export const isNewText = (c: Controller, id: string): boolean => !!newTexts.get(c)?.has(id);

/**
 * The small-text font for new text `obj` given height `height` (once): when the text still has the
 * default font, the height is below that font's range (`info`) and inside the small font's
 * (`smallInfo`). Else null. Existing text (loaded or edited before) never switches.
 */
export function smallFontForNewText(c: Controller, obj: KObject, height: number, info: FontInfo | null | undefined, smallInfo: FontInfo | null | undefined): FontRef | null {
  const ids = newTexts.get(c);
  const spec = obj.shape.type === 'text' ? obj.shape : null;
  if (!spec || !ids?.has(obj.id) || spec.font.source !== 'builtin' || spec.font.name !== DEFAULT_BUILTIN_FONT) return null;
  if (sizeStatus(height, info) !== 'small' || sizeStatus(height, smallInfo) !== 'ok') return null;
  ids.delete(obj.id);
  return SMALL_FONT;
}
