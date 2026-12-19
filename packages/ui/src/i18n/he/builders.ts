// Hebrew (beta, machine-translated) strings of builders/i18n.ts; same keys as buildersEn, terms in docs/i18n-glossary.md.
import type { buildersEn } from '../../builders/i18n';
import type { Localized } from '../en';

export const buildersHe: Localized<typeof buildersEn> = {
  pivot: 'מרכז סיבוב: גרירה מזיזה אותו (נצמד לנקודות ולמרכזים) · לחיצה כפולה: חזרה לאמצע',
  actions: {
    roundCorners: 'עיגול פינות…',
    transformAgain: 'חזרה על השינוי',
    resetPivot: 'החזרת מרכז הסיבוב לאמצע',
  },
  round: {
    title: 'עיגול פינות',
    radius: 'רדיוס',
    radiusHint: 'כל פינה מתעגלת רק עד כמה שהצלעות שלה מאפשרות.',
    style: 'סגנון פינה',
    round: 'מעוגלת',
    inverted: 'הפוכה',
    chamfer: 'קטומה',
    count_one: 'פינה חדה אחת',
    count_two: 'שתי פינות חדות',
    count_other: '{{count}} פינות חדות',
    none: 'יש לבחור קודם צורה עם פינות חדות בין צלעות ישרות.',
  },
  hints: {
    shapeBuilder: 'גרירה על פני אזורים מאחדת אותם לצורה אחת · Alt+גרירה מסירה אותם · לחיצה על אזור הופכת אותו לצורה נפרדת',
    shapeBuilderSelect: 'יש לבחור שתי צורות סגורות חופפות או יותר (לחיצה על צורות כאן מוסיפה אותן)',
    shapeBuilderMany: 'יותר מדי צורות לבונה הצורות: יש לבחור עד 12',
    select: 'גרירה להזזה (Ctrl בשחרור: השארת עותק) · גרירת הידית העגולה לסיבוב (Shift = 15°, Alt בשחרור: השארת עותק) · לחיצה עליה למרכז הסיבוב, ואז אפשר לגרור אותו לכל מקום · Ctrl+Shift+D: חזרה על השינוי',
    nodes: 'גרירת נקודות, ידיות או קו המתאר · לחיצה על קו המתאר מוסיפה נקודה (Alt+לחיצה: עקומה) · גרירת הידית הקטנה שבתוך פינה מעגלת אותה (Shift = צעדים של 0.5 mm) · Delete מוחק · C פינה/עקומה · החצים מזיזים מעט · Alt = ללא הצמדה · Esc או Enter לסיום',
  },
  cmd: {
    merge: 'איחוד אזורים',
    remove: 'הסרת אזורים',
    roundCorners: 'עיגול פינות',
    moveCopy: 'הזזת עותק',
    rotateCopy: 'סיבוב עותק',
    again: 'חזרה על השינוי',
  },
};
