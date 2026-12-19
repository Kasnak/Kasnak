// Hebrew (beta, machine-translated) strings of convert/i18n.ts; same keys as convertEn, terms in docs/i18n-glossary.md.
import type { Localized } from '../en';
import type { convertEn } from '../../convert/i18n';

export const convertHe: Localized<typeof convertEn> = {
  action: 'המרה לאובייקטים…',
  title: 'המרה לאובייקטים',
  intro: 'Kasnak מזהה עמודות סאטן, מילויים וקווי ריצה בתפרים מקובץ מכונה. אחר כך אפשר לשנות את גודלם ולערוך אותם, והתפרים מחושבים מחדש בצפיפות הנכונה.',
  keep: 'התפרים המקוריים נשארים בעיצוב, מוסתרים, עד שמוחקים אותם.',
  scope: 'המרה',
  scopeSelected: 'הנבחר',
  scopeAll: 'כל העיצוב',
  before: 'לפני',
  after: 'אחרי',
  found: 'נמצא',
  rows: {
    satins: 'עמודות סאטן',
    fills: 'מילויים',
    runs: 'קווי ריצה',
    triples: 'תפרי ריצה משולשים',
    kept: 'נשאר כתפרים',
  },
  dropped: '{{n}} תפרים של שכבת בסיס, מעבר ונעילה מושמטים: Kasnak תופר משלו.',
  working: 'קריאת התפרים…',
  nothing: 'אין מה להמיר: אין כאן תפרים מקובץ מכונה, או שלא זוהה בהם דבר.',
  failed: 'לא ניתן לקרוא את התפרים: {{message}}',
  apply: 'המרה',
  cmd: 'המרה לאובייקטים',
  done: 'ההמרה הושלמה. התפרים המקוריים מוסתרים ברשימת האובייקטים.',
};
