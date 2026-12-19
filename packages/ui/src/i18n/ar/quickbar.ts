// Arabic (beta, machine-translated) strings of quickbar/i18n.ts; same keys as quickbarEn, terms in docs/i18n-glossary.md.
import type { quickbarEn } from '../../quickbar/i18n';
import type { Localized } from '../en';

export const quickbarAr: Localized<typeof quickbarEn> = {
  zone: 'إجراءات سريعة',
  stitch: 'نوع الغرزة: {{type}}',
  mixed: 'مختلط',
  thread: 'الخيط: {{name}}',
  threadMixed: 'خيوط مختلفة',
  editPoints: 'تعديل النقاط',
  simplify: 'تبسيط المسار',
  duplicate: 'تكرار',
  more: 'المزيد للتحديد…',
  scope: {
    chip: 'للتحديد',
    clear: 'عرض كل الأوامر، لا أوامر التحديد وحدها',
  },
  settings: {
    title: 'لوحة الرسم',
    quick: 'إجراءات سريعة فوق التحديد',
    quickHint: 'نوع الغرزة والخيط وتعديل النقاط والتبسيط والتكرار والمزيد، في الشريط فوق التحديد.',
  },
};
