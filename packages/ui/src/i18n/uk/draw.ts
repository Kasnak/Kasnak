// Ukrainian (beta, machine-translated) strings of draw/i18n.ts; same keys as drawEn, terms in docs/i18n-glossary.md.
import type { drawEn } from '../../draw/i18n';
import type { Localized } from '../en';

export const drawUk: Localized<typeof drawEn> = {
  snap: {
    anchor: 'вузол',
    centre: 'центр',
    intersection: 'перетин',
    onPath: 'на контурі',
    align: 'вирівнювання',
  },
  actions: {
    smartGuides: 'Розумні напрямні',
    pen: 'Перо',
    addPoint: 'Додати вузол',
    deletePoint: 'Видалити вузол',
    convertPoint: 'Перетворити вузол',
  },
  flyout: {
    title: 'Перо та інструменти вузлів',
    open: 'Інші інструменти пера (довге натискання, клацання правою кнопкою або →)',
  },
  hints: {
    pen: 'Клацання: кут · клацання правою кнопкою: вузол кривої (автоматично) · перетягування: плавна крива · Alt+перетягування: один маркер (кут) · Shift = 0/45/90° · клацніть перший вузол, щоб замкнути · клацніть кінець вибраної лінії, щоб приєднатися · Enter, щоб завершити',
    addPoint: 'Клацніть контур, щоб додати там вузол (форма не зміниться)',
    deletePoint: 'Клацніть вузол, щоб видалити його (криву буде перебудовано, щоб зберегти форму)',
    convertPoint: 'Клацніть вузол: кут ↔ плавний · перетягніть вузол: нові симетричні маркери · перетягніть маркер: рухати лише його (кут)',
  },
  cmd: {
    join: 'З’єднання ліній',
    close: 'Замикання лінії',
  },
};
