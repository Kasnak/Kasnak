// Ukrainian (beta, machine-translated) strings of swatches/i18n.ts; same keys as swatchesEn, terms in docs/i18n-glossary.md.
import type { swatchesEn } from '../../swatches/i18n';
import type { Localized } from '../en';

export const swatchesUk: Localized<typeof swatchesEn> = {
  action: 'Тестові зразки…',
  title: 'Тестові зразки',
  intro: 'Копії вибраного об’єкта в сітці: один параметр змінюється кроками від одного значення до іншого, і кожну копію підписано її значенням. Вишийте їх і виберіть найкращу.',
  setting: 'Параметр',
  params: {
    spacing: 'Щільність (крок)',
    stitch_length: 'Довжина стібка',
    pull_comp: 'Компенсація стягування',
    width: 'Ширина',
    angle: 'Кут',
    lean: 'Нахил',
  },
  from: 'Від',
  to: 'До',
  steps: 'Зразки',
  labels: 'Підписати кожен зразок його значенням',
  count_one: 'Буде створено {{count}} зразок, по {{columns}} у ряду.',
  count_few: 'Буде створено {{count}} зразки, по {{columns}} у ряду.',
  count_many: 'Буде створено {{count}} зразків, по {{columns}} у ряду.',
  count_other: 'Буде створено {{count}} зразки, по {{columns}} у ряду.',
  make: 'Створити',
  selectOne: 'Спочатку виберіть один об’єкт.',
  none: 'Цей тип стібка не має параметра для перевірки.',
  failed: 'Не вдалося створити зразки: {{message}}',
  cmd: 'Тестові зразки',
};
