// Arabic (beta, machine-translated) strings of draw/i18n.ts; same keys as drawEn, terms in docs/i18n-glossary.md.
import type { drawEn } from '../../draw/i18n';
import type { Localized } from '../en';

export const drawAr: Localized<typeof drawEn> = {
  snap: {
    anchor: 'نقطة ارتكاز',
    centre: 'مركز',
    intersection: 'تقاطع',
    onPath: 'على المسار',
    align: 'محاذاة',
  },
  actions: {
    smartGuides: 'الأدلة الذكية',
    pen: 'القلم',
    addPoint: 'إضافة نقطة',
    deletePoint: 'حذف نقطة',
    convertPoint: 'تحويل نقطة',
  },
  flyout: {
    title: 'أدوات القلم والنقاط',
    open: 'مزيد من أدوات القلم (ضغطة مطوّلة أو نقر بالزر الأيمن أو →)',
  },
  hints: {
    pen: 'نقر: زاوية · نقر بالزر الأيمن: نقطة منحنى (تلقائية) · سحب: منحنى ناعم · Alt+سحب: مقبض واحد (زاوية) · Shift = 0/45/90° · انقر على النقطة الأولى للإغلاق · انقر على طرف خط محدد للوصل · Enter للإنهاء',
    addPoint: 'انقر على محيط لإضافة نقطة هناك (يبقى الشكل كما هو)',
    deletePoint: 'انقر على نقطة لإزالتها (يُعاد ضبط المنحنى ليحافظ على الشكل)',
    convertPoint: 'انقر على نقطة: زاوية ↔ ناعمة · اسحب نقطة: مقابض متناظرة جديدة · اسحب مقبضًا: يتحرك وحده (زاوية)',
  },
  cmd: {
    join: 'وصل الخطوط',
    close: 'إغلاق الخط',
  },
};
