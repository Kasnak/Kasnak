// Arabic (beta, machine-translated) strings of comments/i18n.ts; same keys as commentsEn, terms in docs/i18n-glossary.md.
import type { commentsEn } from '../../comments/i18n';
import type { Localized } from '../en';

export const commentsAr: Localized<typeof commentsEn> = {
  title: 'التعليقات',
  hint: 'انقر لتثبيت تعليق · إذا وُضع على كائن ارتبط به وتحرك معه · اسحب الدبوس لنقله',
  pin: 'تعليق {{n}}',
  assistant: 'مساعد الذكاء الاصطناعي',
  placeholder: 'ملاحظة لنفسك أو لمساعد الذكاء الاصطناعي…',
  text: 'نص التعليق',
  keys: 'Enter للحفظ · Shift+Enter لسطر جديد · Esc للإلغاء',
  attachedTo: 'مرتبط بـ {{name}}',
  save: 'حفظ',
  resolve: 'حلّ',
  reopen: 'إعادة فتح',
  delete: 'حذف',
  button_zero: 'لا توجد تعليقات مفتوحة، عرض القائمة',
  button_one: 'تعليق مفتوح واحد، عرض القائمة',
  button_two: 'تعليقان مفتوحان، عرض القائمة',
  button_few: '{{count}} تعليقات مفتوحة، عرض القائمة',
  button_many: '{{count}} تعليقًا مفتوحًا، عرض القائمة',
  button_other: '{{count}} تعليق مفتوح، عرض القائمة',
  showPins: 'عرض على لوحة الرسم',
  filter: 'أي التعليقات',
  filters: {
    open: 'المفتوحة',
    resolved: 'المحلولة',
    all: 'الكل',
  },
  empty: {
    open: 'لا توجد تعليقات مفتوحة.',
    resolved: 'لا توجد تعليقات محلولة.',
    all: 'لا توجد تعليقات بعد.',
  },
  cmd: {
    add: 'إضافة تعليق',
    edit: 'تعديل تعليق',
    move: 'نقل تعليق',
    attach: 'ربط تعليق',
    detach: 'فك ربط تعليق',
    resolve: 'حلّ تعليق',
    reopen: 'إعادة فتح تعليق',
    delete: 'حذف تعليق',
    change: 'تغيير التعليقات',
  },
  actions: {
    show: 'إظهار التعليقات أو إخفاؤها',
  },
};
