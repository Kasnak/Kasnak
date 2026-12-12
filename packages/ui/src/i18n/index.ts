// i18next setup: one instance per app (no global singleton). English and Turkish are bundled; the
// other languages are separate chunks loaded the moment they are picked (English fills any gap).

import i18next, { type BackendModule, type i18n as I18n } from 'i18next';
import { initReactI18next } from 'react-i18next';
import { en } from './en';
import { tr } from './tr';

/** Each language in its own name; `beta` = machine-translated (terms: docs/i18n-glossary.md). */
export const LANGUAGES = [
  { id: 'en', name: 'English' },
  { id: 'tr', name: 'Türkçe' },
  { id: 'de', name: 'Deutsch', beta: true },
  { id: 'es', name: 'Español', beta: true },
  { id: 'fr', name: 'Français', beta: true },
] as const;

export type Language = (typeof LANGUAGES)[number]['id'];

/** Our language for a stored choice or a system / browser language tag ("de-AT" → "de"), else null. */
export function matchLanguage(tag: unknown): Language | null {
  const base = typeof tag === 'string' ? tag.toLowerCase().split(/[-_]/)[0] : '';
  return LANGUAGES.find((l) => l.id === base)?.id ?? null;
}

// One dynamic import per language, so each one is its own chunk.
const LAZY: Record<string, () => Promise<object>> = {
  de: () => import('./de').then((m) => m.de),
  es: () => import('./es').then((m) => m.es),
  fr: () => import('./fr').then((m) => m.fr),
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
      interpolation: { escapeValue: false },
      initAsync: false,
      showSupportNotice: false,
      returnNull: false,
    });
  return inst;
}
