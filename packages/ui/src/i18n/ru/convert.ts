// Russian (beta, machine-translated) strings of convert/i18n.ts; same keys as convertEn, terms in docs/i18n-glossary.md.
import type { Localized } from '../en';
import type { convertEn } from '../../convert/i18n';

export const convertRu: Localized<typeof convertEn> = {
  action: 'Преобразовать в объекты…',
  title: 'Преобразование в объекты',
  intro: 'Kasnak находит столбики глади, заливки и линии бегущего стежка в стежках из файла для машины. После этого их можно масштабировать и изменять, а стежки рассчитываются заново с правильной плотностью.',
  keep: 'Исходные стежки остаются в дизайне скрытыми, пока вы их не удалите.',
  scope: 'Преобразовать',
  scopeSelected: 'Выделенное',
  scopeAll: 'Весь дизайн',
  before: 'До',
  after: 'После',
  found: 'Найдено',
  rows: {
    satins: 'Столбики глади',
    fills: 'Заливки',
    runs: 'Линии бегущего стежка',
    triples: 'Тройные стежки',
    kept: 'Оставлено стежками',
  },
  dropped: 'Пропущено стежков подложки, переходов и закрепок: {{n}}. Kasnak прокладывает их сам.',
  working: 'Чтение стежков…',
  nothing: 'Нечего преобразовывать: здесь нет стежков из файла для машины или в них ничего не распознано.',
  failed: 'Не удалось прочитать стежки: {{message}}',
  apply: 'Преобразовать',
  cmd: 'Преобразование в объекты',
  done: 'Готово. Исходные стежки скрыты в списке объектов.',
};
