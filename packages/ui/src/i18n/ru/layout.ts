// Russian (beta, machine-translated) strings of functions/i18n.ts; same keys as layoutEn, terms in docs/i18n-glossary.md.
import type { layoutEn } from '../../functions/i18n';
import type { Localized } from '../en';

export const layoutRu: Localized<typeof layoutEn> = {
  fn: {
    none: 'Ни одна функция не открыта.',
    close: 'Закрыть',
    collapse: 'Скрыть панель функций',
    expandNamed: 'Показать «{{name}}»',
    resize: 'Ширина панели функций',
    underPanel: 'Выделение находится под этой панелью.',
    moveView: 'Сдвинуть вид',
  },
  props: {
    collapse: 'Скрыть панель свойств',
    expand: 'Показать панель свойств',
  },
  actions: {
    toggleProps: 'Показать / скрыть панель свойств',
    toggleFn: 'Показать / скрыть панель функций',
  },
  groups: {
    stitch: 'Нить и стежок',
    pullPush: 'Стягивание и выталкивание',
    advanced: 'Дополнительно',
    effects: 'Эффекты',
    locks: 'Закрепки',
  },
  header: {
    guide: 'Направляющая: видна, но не вышивается',
    guideOff: 'Вышивать этот объект (не направляющая)',
  },
  bar: {
    label: 'Действия с выделением',
    linked: 'Связанная копия',
    linkedHint: 'Показать параметры связанных копий',
    motif: 'Мотив',
    envelope: 'Оболочка',
    envelopeHint: 'Изогнуть по форме: арка, волна, выпуклость…',
    needleLabel: 'У иглы в «{{name}}»',
    split: 'Разделить здесь',
    pins: 'Метки',
    pinsHint: 'Поставить обрезку, остановку или закрепку там, где сейчас игла',
  },
  transform: {
    label: 'Положение и размер',
    x: 'X (центр)',
    y: 'Y (центр)',
    wShort: 'Ш',
    hShort: 'В',
  },
  seq: {
    details: 'Как вышивается выделение',
    none: 'Выберите объекты, чтобы задать, как они вышиваются: что идёт после них, вход и выход.',
    after: 'После',
    entry: 'Вход / выход',
    pins: 'Функции машины',
    unit: 'Блок',
    chipOpen: 'Для выделения заданы параметры вышивки: открыть порядок вышивки',
    chip: {
      trim: 'обрезка',
      travel: 'переход',
      stop: 'остановка',
      entry: 'свои начало / конец',
      pins_one: '{{count}} функция',
      pins_few: '{{count}} функции',
      pins_many: '{{count}} функций',
      pins_other: '{{count}} функции',
      unit: 'блок {{n}}',
    },
  },
};
