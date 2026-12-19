// Hebrew (beta, machine-translated) strings of functions/i18n.ts; same keys as layoutEn, terms in docs/i18n-glossary.md.
import type { layoutEn } from '../../functions/i18n';
import type { Localized } from '../en';

export const layoutHe: Localized<typeof layoutEn> = {
  fn: {
    none: 'אין פונקציה פתוחה.',
    close: 'סגירה',
    collapse: 'הסתרת חלונית הפונקציות',
    expandNamed: 'הצגת “{{name}}”',
    resize: 'רוחב חלונית הפונקציות',
    underPanel: 'הבחירה נמצאת מתחת לחלונית הזו.',
    moveView: 'הזזת התצוגה',
  },
  props: {
    collapse: 'הסתרת חלונית המאפיינים',
    expand: 'הצגת חלונית המאפיינים',
  },
  actions: {
    toggleProps: 'הצגה / הסתרה של חלונית המאפיינים',
    toggleFn: 'הצגה / הסתרה של חלונית הפונקציות',
  },
  groups: {
    stitch: 'חוט ותפר',
    pullPush: 'משיכה ודחיפה',
    advanced: 'מתקדם',
    effects: 'אפקטים',
    locks: 'נעילת התחלה וסיום',
  },
  header: {
    guide: 'אובייקט עזר: מוצג, אף פעם לא נרקם',
    guideOff: 'רקמת האובייקט הזה (לא אובייקט עזר)',
  },
  bar: {
    label: 'פעולות על הבחירה',
    linked: 'עותק מקושר',
    linkedHint: 'הצגת ההגדרות של העותקים המקושרים',
    motif: 'מוטיב',
    envelope: 'מעטפת',
    envelopeHint: 'כיפוף לצורה: קשת, גל, בליטה…',
    needleLabel: 'במקום המחט ב“{{name}}”',
    split: 'פיצול כאן',
    pins: 'סיכות',
    pinsHint: 'הצמדת חיתוך, עצירה או נעילת סיום במקום שבו נמצאת המחט',
  },
  transform: {
    label: 'מיקום וגודל',
    x: 'X (מרכז)',
    y: 'Y (מרכז)',
    wShort: 'ר',
    hShort: 'ג',
  },
  seq: {
    details: 'רקמת הבחירה',
    none: 'יש לבחור אובייקטים כדי לקבוע איך הם נרקמים: מה בא אחריהם, כניסה ויציאה.',
    after: 'אחרי',
    entry: 'כניסה / יציאה',
    pins: 'פונקציות מכונה',
    unit: 'יחידה',
    chipOpen: 'לבחירה נקבעו פרטי רקמה: פתיחת סדר הרקמה',
    chip: {
      trim: 'חיתוך',
      travel: 'מעבר',
      stop: 'עצירה',
      entry: 'התחלה / סיום משלו',
      pins_one: 'פונקציה אחת',
      pins_two: 'שתי פונקציות',
      pins_other: '{{count}} פונקציות',
      unit: 'יחידה {{n}}',
    },
  },
};
