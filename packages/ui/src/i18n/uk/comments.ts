// Ukrainian (beta, machine-translated) strings of comments/i18n.ts; same keys as commentsEn, terms in docs/i18n-glossary.md.
import type { commentsEn } from '../../comments/i18n';
import type { Localized } from '../en';

export const commentsUk: Localized<typeof commentsEn> = {
  title: 'Коментарі',
  hint: 'Клацніть, щоб закріпити коментар · на об’єкті він прив’язується до нього й рухається разом із ним · перетягніть шпильку, щоб перемістити її',
  pin: 'Коментар {{n}}',
  assistant: 'ШІ-помічник',
  placeholder: 'Нотатка для себе чи для ШІ-помічника…',
  text: 'Текст коментаря',
  keys: 'Enter — зберегти · Shift+Enter — новий рядок · Esc — скасувати',
  attachedTo: 'Прив’язано до: {{name}}',
  save: 'Зберегти',
  resolve: 'Вирішено',
  reopen: 'Відкрити знову',
  delete: 'Видалити',
  button_one: '{{count}} відкритий коментар, показати список',
  button_few: '{{count}} відкриті коментарі, показати список',
  button_many: '{{count}} відкритих коментарів, показати список',
  button_other: '{{count}} відкриті коментарі, показати список',
  showPins: 'Показувати в робочій області',
  filter: 'Які коментарі',
  filters: {
    open: 'Відкриті',
    resolved: 'Вирішені',
    all: 'Усі',
  },
  empty: {
    open: 'Немає відкритих коментарів.',
    resolved: 'Немає вирішених коментарів.',
    all: 'Коментарів ще немає.',
  },
  cmd: {
    add: 'Додавання коментаря',
    edit: 'Редагування коментаря',
    move: 'Переміщення коментаря',
    attach: 'Прив’язування коментаря',
    detach: 'Відв’язування коментаря',
    resolve: 'Вирішення коментаря',
    reopen: 'Повторне відкриття коментаря',
    delete: 'Видалення коментаря',
    change: 'Зміна коментарів',
  },
  actions: {
    show: 'Показати або сховати коментарі',
  },
};
