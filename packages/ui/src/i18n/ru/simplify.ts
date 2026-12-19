// Russian (beta, machine-translated) strings of simplify/i18n.ts; same keys as simplifyEn, terms in docs/i18n-glossary.md.
import type { simplifyEn } from '../../simplify/i18n';
import type { Localized } from '../en';

export const simplifyRu: Localized<typeof simplifyEn> = {
  action: 'Ускорить вышивку…',
  title: 'Ускорение вышивки',
  intro: 'Меньше нитей, никаких мелких деталей, меньше обрезок. Итоги показывают, что изменится, ещё до применения.',
  threads: 'Объединить нити',
  threadsHint: 'Самые похожие нити объединяются, пока не останется столько.',
  threadsLeft: 'Осталось нитей',
  details: 'Убрать мелкие детали',
  detailsHint: 'Фигуры меньше этого размера в обоих направлениях не вышиваются.',
  detailsSize: 'Меньше чем',
  connect: 'Прошивать промежутки',
  connectHint: 'Промежутки одной нити не длиннее этого прошиваются, а не обрезаются.',
  connectSize: 'Промежутки до',
  group: 'Каждую нить за один проход',
  groupHint: 'Вышивает всё одной нити подряд, при этом то, что лежит сверху, остаётся сверху.',
  unite: 'Объединить соприкасающиеся фигуры одной нити',
  uniteNone: 'Нет',
  uniteSame: 'С тем же стежком',
  uniteAll: 'Все',
  totals: 'До → после',
  rows: {
    threads: 'Нити',
    colorChanges: 'Смены цвета',
    trims: 'Обрезки',
    stitches: 'Стежки',
    time: 'Время вышивки',
  },
  working: 'Подсчёт итогов…',
  nothing: 'С этими параметрами ничего не меняется.',
  failed: 'Не удалось подсчитать итоги: {{message}}',
  apply: 'Применить',
  cmd: 'Ускорение вышивки',
};
