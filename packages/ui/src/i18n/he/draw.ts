// Hebrew (beta, machine-translated) strings of draw/i18n.ts; same keys as drawEn, terms in docs/i18n-glossary.md.
import type { drawEn } from '../../draw/i18n';
import type { Localized } from '../en';

export const drawHe: Localized<typeof drawEn> = {
  snap: {
    anchor: 'נקודת עיגון',
    centre: 'מרכז',
    intersection: 'חיתוך',
    onPath: 'על הנתיב',
    align: 'יישור',
  },
  actions: {
    smartGuides: 'קווי עזר חכמים',
    pen: 'עט',
    addPoint: 'הוספת נקודה',
    deletePoint: 'מחיקת נקודה',
    convertPoint: 'המרת נקודה',
  },
  flyout: {
    title: 'כלי עט ונקודות',
    open: 'עוד כלי עט (לחיצה ארוכה, לחיצה ימנית או →)',
  },
  hints: {
    pen: 'לחיצה: פינה · לחיצה ימנית: נקודת עקומה (אוטומטית) · גרירה: עקומה חלקה · Alt+גרירה: ידית אחת (פינה) · Shift = 0/45/90° · לחיצה על הנקודה הראשונה סוגרת · לחיצה על קצה של קו נבחר מחברת · Enter לסיום',
    addPoint: 'לחיצה על קו מתאר מוסיפה שם נקודה (הצורה לא משתנה)',
    deletePoint: 'לחיצה על נקודה מסירה אותה (העקומה מותאמת מחדש כדי לשמור על הצורה)',
    convertPoint: 'לחיצה על נקודה: פינה ↔ חלקה · גרירת נקודה: ידיות סימטריות חדשות · גרירת ידית: הזזתה לבדה (פינה)',
  },
  cmd: {
    join: 'חיבור קווים',
    close: 'סגירת קו',
  },
};
