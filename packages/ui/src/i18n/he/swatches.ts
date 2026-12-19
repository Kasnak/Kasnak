// Hebrew (beta, machine-translated) strings of swatches/i18n.ts; same keys as swatchesEn, terms in docs/i18n-glossary.md.
import type { swatchesEn } from '../../swatches/i18n';
import type { Localized } from '../en';

export const swatchesHe: Localized<typeof swatchesEn> = {
  action: 'דוגמאות בדיקה…',
  title: 'דוגמאות בדיקה',
  intro: 'עותקים של האובייקט הנבחר ברשת, כשהגדרה אחת משתנה בצעדים מערך אחד לאחר, וכל עותק מסומן בערך שלו. רוקמים אותם ובוחרים את הטוב ביותר.',
  setting: 'הגדרה',
  params: {
    spacing: 'צפיפות (מרווח)',
    stitch_length: 'אורך תפר',
    pull_comp: 'פיצוי משיכה',
    width: 'רוחב',
    angle: 'זווית',
    lean: 'הטיה',
  },
  from: 'מ-',
  to: 'עד',
  steps: 'דוגמאות',
  labels: 'סימון כל דוגמה בערך שלה',
  count_one: 'נוצרת דוגמה אחת, {{columns}} בכל שורה.',
  count_two: 'נוצרות שתי דוגמאות, {{columns}} בכל שורה.',
  count_other: 'נוצרות {{count}} דוגמאות, {{columns}} בכל שורה.',
  make: 'יצירה',
  selectOne: 'יש לבחור קודם אובייקט אחד.',
  none: 'לסוג התפר הזה אין הגדרה לבדיקה.',
  failed: 'לא ניתן היה ליצור את הדוגמאות: {{message}}',
  cmd: 'דוגמאות בדיקה',
};
