// Arabic (beta, machine-translated) strings of swatches/i18n.ts; same keys as swatchesEn, terms in docs/i18n-glossary.md.
import type { swatchesEn } from '../../swatches/i18n';
import type { Localized } from '../en';

export const swatchesAr: Localized<typeof swatchesEn> = {
  action: 'عيّنات اختبار…',
  title: 'عيّنات اختبار',
  intro: 'نسخ من الكائن المحدد في شبكة، يتدرج فيها إعداد واحد من قيمة إلى أخرى، وتُوسم كل نسخة بقيمتها. طرّزها واختر الأفضل.',
  setting: 'الإعداد',
  params: {
    spacing: 'الكثافة (التباعد)',
    stitch_length: 'طول الغرزة',
    pull_comp: 'تعويض الشد',
    width: 'العرض',
    angle: 'الزاوية',
    lean: 'الميل',
  },
  from: 'من',
  to: 'إلى',
  steps: 'العيّنات',
  labels: 'وسم كل عيّنة بقيمتها',
  count_zero: 'لن تُصنع أي عيّنة.',
  count_one: 'تُصنع عيّنة واحدة، {{columns}} في كل صف.',
  count_two: 'تُصنع عيّنتان، {{columns}} في كل صف.',
  count_few: 'تُصنع {{count}} عيّنات، {{columns}} في كل صف.',
  count_many: 'تُصنع {{count}} عيّنة، {{columns}} في كل صف.',
  count_other: 'تُصنع {{count}} عيّنة، {{columns}} في كل صف.',
  make: 'إنشاء',
  selectOne: 'حدّد كائنًا واحدًا أولًا.',
  none: 'لا يوجد في نوع الغرزة هذا إعداد يمكن اختباره.',
  failed: 'تعذّر إنشاء العيّنات: {{message}}',
  cmd: 'عيّنات اختبار',
};
