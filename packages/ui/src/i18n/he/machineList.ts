// Hebrew (beta, machine-translated) strings of machines/i18n.ts; same keys as machineListEn, terms in docs/i18n-glossary.md.
import type { machineListEn } from '../../machines/i18n';
import type { Localized } from '../en';

export const machineListHe: Localized<typeof machineListEn> = {
  search: 'חיפוש מכונות',
  searchPlaceholder: 'יצרן או דגם, למשל PE800',
  generic: 'כל מכונה, לפי פורמט קובץ',
  class: {
    home: 'ביתית',
    'home-multi': 'ביתית רב-מחטית',
    commercial: 'מסחרית',
    industrial: 'תעשייתית',
    other: 'אחר',
  },
  largest: 'הגדול ביותר {{size}}',
  heads_one: 'ראש אחד',
  heads_two: 'שני ראשים',
  heads_other: '{{count}} ראשים',
  models_one: 'דגם אחד',
  models_two: 'שני דגמים',
  models_other: '{{count}} דגמים',
  none: 'אין מכונה שמתאימה ל“{{query}}”.',
  findModel: 'חיפוש המכונה שלי לפי יצרן ודגם',
  customHoop: 'חישוק מותאם…',
  round: 'עגול',
  diameter: 'קוטר',
  editHoop: 'עריכת חישוק',
  editHoopNamed: 'עריכת החישוק {{name}}',
  saveHoop: 'שמירת חישוק',
  unverified: 'לא מאומת',
  hoopIncluded: 'מגיע עם המכונה',
  hoopOptional: 'נמכר בנפרד',
  hoopLegacy: 'מידה ישנה (לא מאומתת)',
  sewingField: 'רוקמת עד {{size}}.',
  turnHoop: 'סיבוב החישוק ב-90°',
  preset: 'נקודת התחלה',
  presetCustom: 'מידה משלי',
};
