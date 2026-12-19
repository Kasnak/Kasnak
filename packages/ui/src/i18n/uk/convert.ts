// Ukrainian (beta, machine-translated) strings of convert/i18n.ts; same keys as convertEn, terms in docs/i18n-glossary.md.
import type { Localized } from '../en';
import type { convertEn } from '../../convert/i18n';

export const convertUk: Localized<typeof convertEn> = {
  action: 'Перетворити на об’єкти…',
  title: 'Перетворення на об’єкти',
  intro: 'Kasnak знаходить стовпчики гладі, заливки та лінії біжучого стібка в стібках із файлу для машини. Після цього їх можна масштабувати й змінювати, а стібки розраховуються заново з правильною щільністю.',
  keep: 'Початкові стібки залишаються в дизайні прихованими, доки ви їх не видалите.',
  scope: 'Перетворити',
  scopeSelected: 'Виділене',
  scopeAll: 'Увесь дизайн',
  before: 'До',
  after: 'Після',
  found: 'Знайдено',
  rows: {
    satins: 'Стовпчики гладі',
    fills: 'Заливки',
    runs: 'Лінії біжучого стібка',
    triples: 'Потрійні стібки',
    kept: 'Залишено стібками',
  },
  dropped: 'Пропущено стібків підкладки, переходів і закріпок: {{n}}. Kasnak прокладає їх сам.',
  working: 'Читання стібків…',
  nothing: 'Немає що перетворювати: тут немає стібків із файлу для машини або в них нічого не розпізнано.',
  failed: 'Не вдалося прочитати стібки: {{message}}',
  apply: 'Перетворити',
  cmd: 'Перетворення на об’єкти',
  done: 'Готово. Початкові стібки приховано в списку об’єктів.',
};
