// Ukrainian (beta, machine-translated) strings of quickbar/i18n.ts; same keys as quickbarEn, terms in docs/i18n-glossary.md.
import type { quickbarEn } from '../../quickbar/i18n';
import type { Localized } from '../en';

export const quickbarUk: Localized<typeof quickbarEn> = {
  zone: 'Швидкі дії',
  stitch: 'Тип стібка: {{type}}',
  mixed: 'Різні',
  thread: 'Нитка: {{name}}',
  threadMixed: 'Різні нитки',
  editPoints: 'Редагувати вузли',
  simplify: 'Спростити контур',
  duplicate: 'Дублювати',
  more: 'Ще для виділення…',
  scope: {
    chip: 'Для виділення',
    clear: 'Показати всі команди, а не лише для виділення',
  },
  settings: {
    title: 'Робоча область',
    quick: 'Швидкі дії над виділенням',
    quickHint: 'Тип стібка, нитка, редагування вузлів, спрощення, дублювання та «Ще» на панелі над виділенням.',
  },
};
