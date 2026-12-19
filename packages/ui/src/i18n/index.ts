// i18next setup: one instance per app (no global singleton). English and Turkish are bundled; the
// other languages are separate chunks loaded the moment they are picked (English fills any gap).

import i18next, { type BackendModule, type i18n as I18n } from 'i18next';
import { initReactI18next } from 'react-i18next';
import { en } from './en';
import { tr } from './tr';

/**
 * Each language in its own name; `beta` = machine-translated (terms: docs/i18n-glossary.md);
 * `rtl` = the interface mirrors (D-116), except the canvas.
 */
export const LANGUAGES = [
  { id: 'en', name: 'English' },
  { id: 'tr', name: 'Türkçe' },
  { id: 'de', name: 'Deutsch', beta: true },
  { id: 'es', name: 'Español', beta: true },
  { id: 'fr', name: 'Français', beta: true },
  { id: 'zh-Hans', name: '中文（简体）', beta: true },
  { id: 'zh-Hant', name: '中文（繁體）', beta: true },
  { id: 'ja', name: '日本語', beta: true },
  { id: 'ko', name: '한국어', beta: true },
  { id: 'ru', name: 'Русский', beta: true },
  { id: 'uk', name: 'Українська', beta: true },
  { id: 'el', name: 'Ελληνικά', beta: true },
  { id: 'vi', name: 'Tiếng Việt', beta: true },
  { id: 'ar', name: 'العربية', beta: true, rtl: true },
  { id: 'he', name: 'עברית', beta: true, rtl: true },
  { id: 'hi', name: 'हिन्दी', beta: true },
  { id: 'th', name: 'ไทย', beta: true },
] as const;

export type Language = (typeof LANGUAGES)[number]['id'];

/** Our language for a stored choice or a system / browser language tag ("de-AT" → "de"), else null. */
export function matchLanguage(tag: unknown): Language | null {
  if (typeof tag !== 'string') return null;
  const parts = tag.toLowerCase().split(/[-_]/);
  // Chinese: traditional for the Hant script or Taiwan, Hong Kong, Macau; else simplified
  if (parts[0] === 'zh') return parts.some((p) => ['hant', 'tw', 'hk', 'mo'].includes(p)) ? 'zh-Hant' : 'zh-Hans';
  if (parts[0] === 'iw') return 'he'; // old code of Hebrew, still sent by some systems
  return LANGUAGES.find((l) => l.id === parts[0])?.id ?? null;
}

/** 'rtl' for the languages that read right to left, else 'ltr'. */
export function languageDir(lang: Language): 'rtl' | 'ltr' {
  return LANGUAGES.some((l) => l.id === lang && 'rtl' in l) ? 'rtl' : 'ltr';
}

// One dynamic import per language, so each one is its own chunk.
const LAZY: Record<string, () => Promise<object>> = {
  de: () => import('./de').then((m) => m.de),
  es: () => import('./es').then((m) => m.es),
  fr: () => import('./fr').then((m) => m.fr),
  'zh-Hans': () => import('./zh-Hans').then((m) => m.zhHans),
  'zh-Hant': () => import('./zh-Hant').then((m) => m.zhHant),
  ja: () => import('./ja').then((m) => m.ja),
  ko: () => import('./ko').then((m) => m.ko),
  ru: () => import('./ru').then((m) => m.ru),
  uk: () => import('./uk').then((m) => m.uk),
  el: () => import('./el').then((m) => m.el),
  vi: () => import('./vi').then((m) => m.vi),
  ar: () => import('./ar').then((m) => m.ar),
  he: () => import('./he').then((m) => m.he),
  hi: () => import('./hi').then((m) => m.hi),
  th: () => import('./th').then((m) => m.th),
};

const lazyBackend: BackendModule = {
  type: 'backend',
  init() {},
  read(lng, _ns, done) {
    const load = LAZY[lng];
    if (!load) return done(new Error(`no strings for language "${lng}"`), false);
    load().then(
      (strings) => done(null, strings),
      (e: Error) => done(e, false),
    );
  },
};

export function createI18n(lng: Language = 'en'): I18n {
  const inst = i18next.createInstance();
  void inst
    .use(initReactI18next)
    .use(lazyBackend)
    .init({
      resources: { en: { translation: en }, tr: { translation: tr } },
      partialBundledLanguages: true,
      lng,
      fallbackLng: 'en',
      load: 'currentOnly', // "zh-Hant", not also "zh"
      interpolation: { escapeValue: false },
      initAsync: false,
      showSupportNotice: false,
      returnNull: false,
    });
  return inst;
}
