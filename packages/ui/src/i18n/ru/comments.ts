// Russian (beta, machine-translated) strings of comments/i18n.ts; same keys as commentsEn, terms in docs/i18n-glossary.md.
import type { commentsEn } from '../../comments/i18n';
import type { Localized } from '../en';

export const commentsRu: Localized<typeof commentsEn> = {
  title: 'Комментарии',
  hint: 'Щёлкните, чтобы прикрепить комментарий · на объекте он привязывается к нему и перемещается вместе с ним · перетащите метку, чтобы переместить её',
  pin: 'Комментарий {{n}}',
  assistant: 'ИИ-ассистент',
  placeholder: 'Заметка для себя или для ИИ-ассистента…',
  text: 'Текст комментария',
  keys: 'Enter сохраняет · Shift+Enter новая строка · Esc отменяет',
  attachedTo: 'Привязан к: {{name}}',
  save: 'Сохранить',
  resolve: 'Решить',
  reopen: 'Открыть снова',
  delete: 'Удалить',
  button_one: '{{count}} открытый комментарий, показать список',
  button_few: '{{count}} открытых комментария, показать список',
  button_many: '{{count}} открытых комментариев, показать список',
  button_other: '{{count}} открытых комментария, показать список',
  showPins: 'Показывать на рабочей области',
  filter: 'Какие комментарии',
  filters: {
    open: 'Открытые',
    resolved: 'Решённые',
    all: 'Все',
  },
  empty: {
    open: 'Нет открытых комментариев.',
    resolved: 'Нет решённых комментариев.',
    all: 'Комментариев пока нет.',
  },
  cmd: {
    add: 'Добавление комментария',
    edit: 'Правка комментария',
    move: 'Перемещение комментария',
    attach: 'Привязка комментария',
    detach: 'Отвязка комментария',
    resolve: 'Решение по комментарию',
    reopen: 'Повторное открытие комментария',
    delete: 'Удаление комментария',
    change: 'Изменение комментариев',
  },
  actions: {
    show: 'Показать или скрыть комментарии',
  },
};
