// Ukrainian (beta, machine-translated) strings of functions/i18n.ts; same keys as layoutEn, terms in docs/i18n-glossary.md.
import type { layoutEn } from '../../functions/i18n';
import type { Localized } from '../en';

export const layoutUk: Localized<typeof layoutEn> = {
  fn: {
    none: 'Жодну функцію не відкрито.',
    close: 'Закрити',
    collapse: 'Сховати панель функцій',
    expandNamed: 'Показати «{{name}}»',
    resize: 'Ширина панелі функцій',
    underPanel: 'Виділення під цією панеллю.',
    moveView: 'Посунути вигляд',
  },
  props: {
    collapse: 'Сховати панель властивостей',
    expand: 'Показати панель властивостей',
  },
  actions: {
    toggleProps: 'Показати / сховати панель властивостей',
    toggleFn: 'Показати / сховати панель функцій',
  },
  groups: {
    stitch: 'Нитка і стібок',
    pullPush: 'Стягування й виштовхування',
    advanced: 'Додатково',
    effects: 'Ефекти',
    locks: 'Закріпки',
  },
  header: {
    guide: 'Напрямна: видно, але не вишивається',
    guideOff: 'Вишивати цей об’єкт (не напрямна)',
  },
  bar: {
    label: 'Дії з виділенням',
    linked: 'Пов’язана копія',
    linkedHint: 'Показати налаштування пов’язаних копій',
    motif: 'Мотив',
    envelope: 'Оболонка',
    envelopeHint: 'Вигнути у форму: арка, хвиля, опуклість…',
    needleLabel: 'Під голкою в «{{name}}»',
    split: 'Розділити тут',
    pins: 'Мітки',
    pinsHint: 'Поставити обрізання, зупинку або кінцеву закріпку там, де голка',
  },
  transform: {
    label: 'Положення й розмір',
    x: 'X (центр)',
    y: 'Y (центр)',
    wShort: 'Ш',
    hShort: 'В',
  },
  seq: {
    details: 'Вишивання виділеного',
    none: 'Виберіть об’єкти, щоб задати, як їх вишивати: що йде після них, вхід і вихід.',
    after: 'Після',
    entry: 'Вхід / вихід',
    pins: 'Функції машини',
    unit: 'Блок',
    chipOpen: 'Для виділення задано параметри вишивання: відкрити порядок вишивання',
    chip: {
      trim: 'обрізання',
      travel: 'перехід',
      stop: 'зупинка',
      entry: 'власний початок / кінець',
      pins_one: '{{count}} функція',
      pins_few: '{{count}} функції',
      pins_many: '{{count}} функцій',
      pins_other: '{{count}} функції',
      unit: 'блок {{n}}',
    },
  },
};
