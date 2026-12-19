// Hebrew (beta, machine-translated) strings of simplify/i18n.ts; same keys as simplifyEn, terms in docs/i18n-glossary.md.
import type { simplifyEn } from '../../simplify/i18n';
import type { Localized } from '../en';

export const simplifyHe: Localized<typeof simplifyEn> = {
  action: 'רקמה מהירה יותר…',
  title: 'רקמה מהירה יותר',
  intro: 'פחות חוטים, בלי פרטים זעירים, פחות חיתוכים. הסיכומים מראים מה משתנה לפני ההחלה.',
  threads: 'מיזוג חוטים',
  threadsHint: 'החוטים הדומים ביותר ממוזגים עד שנשאר המספר הזה.',
  threadsLeft: 'חוטים שנשארים',
  details: 'הסרת פרטים קטנים',
  detailsHint: 'צורות קטנות מזה בשני הכיוונים מושמטות.',
  detailsSize: 'קטן מ-',
  connect: 'רקמה מעל רווחים',
  connectHint: 'רווחים של אותו חוט עד לאורך הזה נרקמים במעבר במקום חיתוך.',
  connectSize: 'רווחים עד',
  group: 'רקמת כל חוט ברצף אחד',
  groupHint: 'כל מה ששייך לחוט אחד נרקם יחד, ומה שנמצא למעלה נשאר למעלה.',
  unite: 'איחוד צורות נוגעות של אותו חוט',
  uniteNone: 'לא',
  uniteSame: 'אותו תפר',
  uniteAll: 'הכול',
  totals: 'לפני ← אחרי',
  rows: {
    threads: 'חוטים',
    colorChanges: 'החלפות צבע',
    trims: 'חיתוכי חוט',
    stitches: 'תפרים',
    time: 'זמן רקמה',
  },
  working: 'חישוב הסיכומים…',
  nothing: 'שום דבר לא משתנה בהגדרות האלה.',
  failed: 'לא ניתן היה לחשב את הסיכומים: {{message}}',
  apply: 'החלה',
  cmd: 'רקמה מהירה יותר',
};
