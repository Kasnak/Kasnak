// Hebrew (beta, machine-translated) strings of quickbar/i18n.ts; same keys as quickbarEn, terms in docs/i18n-glossary.md.
import type { quickbarEn } from '../../quickbar/i18n';
import type { Localized } from '../en';

export const quickbarHe: Localized<typeof quickbarEn> = {
  zone: 'פעולות מהירות',
  stitch: 'סוג תפר: {{type}}',
  mixed: 'מעורב',
  thread: 'חוט: {{name}}',
  threadMixed: 'חוטים שונים',
  editPoints: 'עריכת נקודות',
  simplify: 'פישוט הנתיב',
  duplicate: 'שכפול',
  more: 'עוד לבחירה…',
  scope: {
    chip: 'לבחירה',
    clear: 'הצגת כל הפקודות, לא רק אלה של הבחירה',
  },
  settings: {
    title: 'קנבס',
    quick: 'פעולות מהירות מעל הבחירה',
    quickHint: 'סוג תפר, חוט, עריכת נקודות, פישוט, שכפול ועוד, בסרגל שמעל הבחירה.',
  },
};
