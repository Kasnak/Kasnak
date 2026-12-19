// Arabic (beta, machine-translated) strings of builders/i18n.ts; same keys as buildersEn, terms in docs/i18n-glossary.md.
import type { buildersEn } from '../../builders/i18n';
import type { Localized } from '../en';

export const buildersAr: Localized<typeof buildersEn> = {
  pivot: 'مركز الدوران: اسحبه لنقله (يلتصق بالنقاط والمراكز) · نقر مزدوج: يعود إلى المنتصف',
  actions: {
    roundCorners: 'تدوير الزوايا…',
    transformAgain: 'تكرار التحويل',
    resetPivot: 'إعادة مركز الدوران إلى المنتصف',
  },
  round: {
    title: 'تدوير الزوايا',
    radius: 'نصف القطر',
    radiusHint: 'تُدوَّر كل زاوية بالقدر الذي تسمح به أضلاعها فقط.',
    style: 'نمط الزاوية',
    round: 'مستدير',
    inverted: 'معكوس',
    chamfer: 'مشطوف',
    count_zero: 'لا توجد زوايا حادة',
    count_one: 'زاوية حادة واحدة',
    count_two: 'زاويتان حادتان',
    count_few: '{{count}} زوايا حادة',
    count_many: '{{count}} زاوية حادة',
    count_other: '{{count}} زاوية حادة',
    none: 'حدّد أولًا شكلًا فيه زوايا حادة بين أضلاع مستقيمة.',
  },
  hints: {
    shapeBuilder: 'اسحب عبر المساحات لدمجها في شكل واحد · Alt+سحب يزيلها · انقر على مساحة لتجعلها شكلًا مستقلًا',
    shapeBuilderSelect: 'حدّد شكلين مغلقين متداخلين أو أكثر (انقر على الأشكال هنا لإضافتها)',
    shapeBuilderMany: 'الأشكال كثيرة جدًا على منشئ الأشكال: حدّد 12 شكلًا على الأكثر',
    select: 'اسحب للنقل (Ctrl عند الإفلات: يترك نسخة) · اسحب المقبض الدائري للتدوير (Shift = 15°، Alt عند الإفلات: يترك نسخة) · انقر عليه لإظهار مركز الدوران، ثم اسحب المركز إلى أي مكان · Ctrl+Shift+D: تكرار التحويل',
    nodes: 'اسحب النقاط أو المقابض أو المحيط · انقر على المحيط لإضافة نقطة (Alt+نقر: منحنى) · اسحب المقبض الصغير داخل الزاوية لتدويرها (Shift = خطوات 0.5 mm) · Delete للحذف · C زاوية/منحنى · الأسهم للتحريك الدقيق · Alt = بلا التقاط · Esc أو Enter عند الانتهاء',
  },
  cmd: {
    merge: 'دمج المساحات',
    remove: 'إزالة المساحات',
    roundCorners: 'تدوير الزوايا',
    moveCopy: 'نقل نسخة',
    rotateCopy: 'تدوير نسخة',
    again: 'تكرار التحويل',
  },
};
