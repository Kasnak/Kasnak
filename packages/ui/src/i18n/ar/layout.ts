// Arabic (beta, machine-translated) strings of functions/i18n.ts; same keys as layoutEn, terms in docs/i18n-glossary.md.
import type { layoutEn } from '../../functions/i18n';
import type { Localized } from '../en';

export const layoutAr: Localized<typeof layoutEn> = {
  fn: {
    none: 'لا توجد وظيفة مفتوحة.',
    close: 'إغلاق',
    collapse: 'إخفاء لوحة الوظائف',
    expandNamed: 'إظهار «{{name}}»',
    resize: 'عرض لوحة الوظائف',
    underPanel: 'التحديد تحت هذه اللوحة.',
    moveView: 'تحريك العرض',
  },
  props: {
    collapse: 'إخفاء لوحة الخصائص',
    expand: 'إظهار لوحة الخصائص',
  },
  actions: {
    toggleProps: 'إظهار / إخفاء لوحة الخصائص',
    toggleFn: 'إظهار / إخفاء لوحة الوظائف',
  },
  groups: {
    stitch: 'الخيط والغرزة',
    pullPush: 'الشد والدفع',
    advanced: 'متقدم',
    effects: 'التأثيرات',
    locks: 'قفل البداية والنهاية',
  },
  header: {
    guide: 'دليل: يظهر ولا يُطرَّز أبدًا',
    guideOff: 'تطريز هذا الكائن (ليس دليلًا)',
  },
  bar: {
    label: 'إجراءات التحديد',
    linked: 'نسخة مرتبطة',
    linkedHint: 'عرض إعدادات النسخ المرتبطة',
    motif: 'زخرفة',
    envelope: 'غلاف',
    envelopeHint: 'الثني إلى شكل: قوس، موجة، انتفاخ…',
    needleLabel: 'عند الإبرة في «{{name}}»',
    split: 'التقسيم هنا',
    pins: 'دبابيس',
    pinsHint: 'تثبيت قص أو توقف أو قفل نهاية حيث توجد الإبرة',
  },
  transform: {
    label: 'الموضع والحجم',
    x: 'X (المركز)',
    y: 'Y (المركز)',
    wShort: 'ع',
    hShort: 'ط',
  },
  seq: {
    details: 'تطريز التحديد',
    none: 'حدّد كائنات لضبط طريقة تطريزها: ما يأتي بعدها، والدخول والخروج.',
    after: 'بعد',
    entry: 'دخول / خروج',
    pins: 'وظائف الماكينة',
    unit: 'وحدة',
    chipOpen: 'تفاصيل التطريز مضبوطة للتحديد: افتح ترتيب التطريز',
    chip: {
      trim: 'قص',
      travel: 'انتقال',
      stop: 'توقف',
      entry: 'بداية / نهاية خاصة',
      pins_zero: 'لا وظائف',
      pins_one: 'وظيفة واحدة',
      pins_two: 'وظيفتان',
      pins_few: '{{count}} وظائف',
      pins_many: '{{count}} وظيفة',
      pins_other: '{{count}} وظيفة',
      unit: 'وحدة {{n}}',
    },
  },
};
