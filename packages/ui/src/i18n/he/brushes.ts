// Hebrew (beta, machine-translated) strings of brushes/i18n.ts; same keys as brushesEn, terms in docs/i18n-glossary.md.
import type { brushesEn, brushHintsEn, brushToolsEn } from '../../brushes/i18n';
import type { Localized } from '../en';

export const brushToolsHe: Localized<typeof brushToolsEn> = {
  fillBrush: 'מברשת מילוי',
  smoothBrush: 'מברשת החלקה',
  pathEraser: 'מחק נתיב',
  joinBrush: 'מברשת חיבור',
};

export const brushHintsHe: Localized<typeof brushHintsEn> = {
  fillBrush: 'צביעת מילוי בחוט הפעיל · היכן שהוא נוגע במילוי של אותו חוט, שניהם הופכים לצורה אחת · Alt+גרירה: מחיקה מהמילויים האלה · [ / ] שינוי הגודל',
  smoothBrush: 'גרירה לאורך קו או קו מתאר נבחר מסירה את הרעד מאותו חלק · פינות חדות נשמרות · כשלא נבחר דבר: הקווים שמתחת למברשת · [ / ] שינוי הגודל',
  pathEraser: 'גרירה לרוחב קו נבחר חותכת ומסירה את החלק הזה (קצוות פתוחים נשמרים) · על מילוי היא חותכת חריץ · כשלא נבחר דבר: מה שמתחת למברשת · [ / ] שינוי הגודל',
  joinBrush: 'הברשה מקצה פתוח אחד של הקווים הנבחרים לקצה אחר מחברת אותם · מקצה אחד של קו לקצהו השני סוגרת אותו · [ / ] שינוי הגודל',
};

export const brushesHe: Localized<typeof brushesEn> = {
  size: 'גודל',
  sizeHint: 'קוטר המברשת. [ ו-] מקטינים או מגדילים אותה.',
  strength: 'עוצמה',
  strengthHint: 'כמה רעד מוסר: ערכים גבוהים יותר מחליקים בליטות גדולות יותר.',
  name: 'מילוי צבוע',
  nothing: 'אין מתחת למברשת שום דבר לשנות. יש לבחור קודם קו או קו מתאר, או להעביר עליו את המברשת.',
  noEnds: 'יש להעביר את המברשת מקצה פתוח אחד של קו לקצה אחר.',
  noSmoother: 'החלק הזה חלק ככל שהעוצמה הזו מאפשרת. יש להגביר את העוצמה כדי להחליק בליטות גדולות יותר.',
  cmd: {
    paint: 'מברשת מילוי',
    erase: 'מחיקה במברשת המילוי',
    smooth: 'מברשת החלקה',
    cut: 'מחק נתיב',
  },
};
