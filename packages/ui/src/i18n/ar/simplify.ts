// Arabic (beta, machine-translated) strings of simplify/i18n.ts; same keys as simplifyEn, terms in docs/i18n-glossary.md.
import type { simplifyEn } from '../../simplify/i18n';
import type { Localized } from '../en';

export const simplifyAr: Localized<typeof simplifyEn> = {
  action: 'تطريز أسرع…',
  title: 'تطريز أسرع',
  intro: 'خيوط أقل، بلا تفاصيل دقيقة، وعمليات قص أقل. تُظهر المجاميع ما سيتغير قبل أن تطبّقه.',
  threads: 'دمج الخيوط',
  threadsHint: 'تُدمج الخيوط الأكثر تشابهًا حتى يتبقى هذا العدد.',
  threadsLeft: 'الخيوط المتبقية',
  details: 'إزالة التفاصيل الصغيرة',
  detailsHint: 'تُستبعد الأشكال الأصغر من هذا في الاتجاهين كليهما.',
  detailsSize: 'أصغر من',
  connect: 'التطريز عبر الفجوات',
  connectHint: 'الفجوات في الخيط الواحد حتى هذا الطول تُطرَّز عبرها بدلًا من قص الخيط.',
  connectSize: 'فجوات حتى',
  group: 'تطريز كل خيط دفعة واحدة',
  groupHint: 'يطرّز كل ما هو بخيط واحد معًا، مع إبقاء ما في الأعلى في الأعلى.',
  unite: 'دمج الأشكال المتلامسة من الخيط نفسه',
  uniteNone: 'لا',
  uniteSame: 'الغرزة نفسها',
  uniteAll: 'الكل',
  totals: 'قبل ← بعد',
  rows: {
    threads: 'الخيوط',
    colorChanges: 'تغييرات اللون',
    trims: 'عمليات القص',
    stitches: 'الغرز',
    time: 'مدة التطريز',
  },
  working: 'جارٍ حساب المجاميع…',
  nothing: 'لا شيء يتغير بهذه الإعدادات.',
  failed: 'تعذّر حساب المجاميع: {{message}}',
  apply: 'تطبيق',
  cmd: 'تطريز أسرع',
};
