// i18next setup: one instance per app (no global singleton), English + Turkish bundled.

import i18next, { type i18n as I18n } from 'i18next';
import { initReactI18next } from 'react-i18next';
import { en } from './en';
import { tr } from './tr';

export const LANGUAGES = [
  { id: 'en', name: 'English' },
  { id: 'tr', name: 'Türkçe' },
] as const;

export function createI18n(lng: 'en' | 'tr' = 'en'): I18n {
  const inst = i18next.createInstance();
  void inst.use(initReactI18next).init({
    resources: { en: { translation: en }, tr: { translation: tr } },
    lng,
    fallbackLng: 'en',
    interpolation: { escapeValue: false },
    initAsync: false,
    showSupportNotice: false,
    returnNull: false,
  });
  return inst;
}
