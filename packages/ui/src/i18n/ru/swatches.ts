// Russian (beta, machine-translated) strings of swatches/i18n.ts; same keys as swatchesEn, terms in docs/i18n-glossary.md.
import type { swatchesEn } from '../../swatches/i18n';
import type { Localized } from '../en';

export const swatchesRu: Localized<typeof swatchesEn> = {
  action: 'Тестовые образцы…',
  title: 'Тестовые образцы',
  intro: 'Копии выбранного объекта сеткой: один параметр меняется по шагам от одного значения к другому, на каждой копии подписано её значение. Вышейте их и выберите лучшую.',
  setting: 'Параметр',
  params: {
    spacing: 'Плотность (шаг)',
    stitch_length: 'Длина стежка',
    pull_comp: 'Компенсация стягивания',
    width: 'Ширина',
    angle: 'Угол',
    lean: 'Наклон',
  },
  from: 'От',
  to: 'До',
  steps: 'Образцы',
  labels: 'Подписать каждый образец его значением',
  count_one: 'Будет {{count}} образец, по {{columns}} в ряду.',
  count_few: 'Будет {{count}} образца, по {{columns}} в ряду.',
  count_many: 'Будет {{count}} образцов, по {{columns}} в ряду.',
  count_other: 'Будет {{count}} образца, по {{columns}} в ряду.',
  make: 'Создать',
  selectOne: 'Сначала выберите один объект.',
  none: 'У этого типа стежка нет параметра для проверки.',
  failed: 'Не удалось создать образцы: {{message}}',
  cmd: 'Тестовые образцы',
};
