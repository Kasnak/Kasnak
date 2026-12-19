// Arabic (beta, machine-translated) strings of convert/i18n.ts; same keys as convertEn, terms in docs/i18n-glossary.md.
import type { Localized } from '../en';
import type { convertEn } from '../../convert/i18n';

export const convertAr: Localized<typeof convertEn> = {
  action: 'تحويل إلى كائنات…',
  title: 'تحويل إلى كائنات',
  intro: 'يعثر Kasnak على أعمدة الساتان والتعبئات والخطوط الجارية في غرز ملف الماكينة. بعد ذلك يمكنك تغيير حجمها وتعديلها، ويُعاد حساب الغرز بالكثافة الصحيحة.',
  keep: 'تبقى الغرز الأصلية في التصميم مخفية حتى تحذفها.',
  scope: 'التحويل',
  scopeSelected: 'المحدد',
  scopeAll: 'التصميم كله',
  before: 'قبل',
  after: 'بعد',
  found: 'ما وُجد',
  rows: {
    satins: 'أعمدة ساتان',
    fills: 'تعبئات',
    runs: 'خطوط جارية',
    triples: 'غرز جارية ثلاثية',
    kept: 'بقيت غرزًا',
  },
  dropped: 'تُستبعد غرز طبقة الأساس والانتقال والقفل (عددها {{n}}): يخيط Kasnak غرزه الخاصة.',
  working: 'جارٍ قراءة الغرز…',
  nothing: 'لا شيء للتحويل: لا توجد هنا غرز من ملف ماكينة، أو لم يُتعرّف على شيء فيها.',
  failed: 'تعذّرت قراءة الغرز: {{message}}',
  apply: 'تحويل',
  cmd: 'تحويل إلى كائنات',
  done: 'تم التحويل. الغرز الأصلية مخفية في قائمة الكائنات.',
};
