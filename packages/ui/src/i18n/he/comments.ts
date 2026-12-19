// Hebrew (beta, machine-translated) strings of comments/i18n.ts; same keys as commentsEn, terms in docs/i18n-glossary.md.
import type { commentsEn } from '../../comments/i18n';
import type { Localized } from '../en';

export const commentsHe: Localized<typeof commentsEn> = {
  title: 'הערות',
  hint: 'לחיצה מצמידה הערה · על אובייקט היא מוצמדת אליו וזזה איתו · גרירת סיכה מזיזה אותה',
  pin: 'הערה {{n}}',
  assistant: 'עוזר AI',
  placeholder: 'הערה לעצמך או לעוזר ה-AI…',
  text: 'טקסט ההערה',
  keys: 'Enter שומר · Shift+Enter שורה חדשה · Esc מבטל',
  attachedTo: 'מוצמדת אל {{name}}',
  save: 'שמירה',
  resolve: 'סימון כטופלה',
  reopen: 'פתיחה מחדש',
  delete: 'מחיקה',
  button_one: 'הערה פתוחה אחת, הצגת הרשימה',
  button_two: 'שתי הערות פתוחות, הצגת הרשימה',
  button_other: '{{count}} הערות פתוחות, הצגת הרשימה',
  showPins: 'הצגה על הקנבס',
  filter: 'אילו הערות',
  filters: {
    open: 'פתוחות',
    resolved: 'שטופלו',
    all: 'הכול',
  },
  empty: {
    open: 'אין הערות פתוחות.',
    resolved: 'אין הערות שטופלו.',
    all: 'אין עדיין הערות.',
  },
  cmd: {
    add: 'הוספת הערה',
    edit: 'עריכת הערה',
    move: 'הזזת הערה',
    attach: 'הצמדת הערה',
    detach: 'ניתוק הערה',
    resolve: 'סימון הערה כטופלה',
    reopen: 'פתיחת הערה מחדש',
    delete: 'מחיקת הערה',
    change: 'שינוי הערות',
  },
  actions: {
    show: 'הצגה או הסתרה של הערות',
  },
};
