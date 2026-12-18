// Arabic (beta, machine-translated) strings of brushes/i18n.ts; same keys as brushesEn, terms in docs/i18n-glossary.md.
import type { brushesEn, brushHintsEn, brushToolsEn } from '../../brushes/i18n';
import type { Localized } from '../en';

export const brushToolsAr: Localized<typeof brushToolsEn> = {
  fillBrush: 'فرشاة التعبئة',
  smoothBrush: 'فرشاة التنعيم',
  pathEraser: 'ممحاة المسار',
  joinBrush: 'فرشاة الوصل',
};

export const brushHintsAr: Localized<typeof brushHintsEn> = {
  fillBrush: 'ارسم تعبئة بالخيط النشط · حيث تلامس تعبئةً من الخيط نفسه تصبحان شكلًا واحدًا · Alt+سحب: المسح من تلك التعبئات · [ / ] لتغيير الحجم',
  smoothBrush: 'اسحب على طول خط أو محيط محدد لإزالة التموج من ذلك الجزء · تبقى الزوايا الحادة · إن لم يُحدَّد شيء: الخطوط تحت الفرشاة · [ / ] لتغيير الحجم',
  pathEraser: 'اسحب عبر خط محدد لقص ذلك الجزء (تبقى الأطراف المفتوحة) · في التعبئة تقص ثلمة · إن لم يُحدَّد شيء: ما تحت الفرشاة · [ / ] لتغيير الحجم',
  joinBrush: 'مرّر الفرشاة من طرف مفتوح للخطوط المحددة إلى طرف آخر لوصلها · ومن طرف خط إلى طرفه الآخر لإغلاقه · [ / ] لتغيير الحجم',
};

export const brushesAr: Localized<typeof brushesEn> = {
  size: 'الحجم',
  sizeHint: 'قطر الفرشاة. يصغّره [ ويكبّره ].',
  strength: 'القوة',
  strengthHint: 'مقدار التموج الذي يُزال: القيم الأعلى تنعّم نتوءات أكبر.',
  name: 'تعبئة مرسومة',
  nothing: 'لا شيء تحت الفرشاة لتغييره. حدّد خطًا أو محيطًا أولًا، أو مرّر الفرشاة عبر أحدها.',
  noEnds: 'مرّر الفرشاة من طرف مفتوح لخط إلى طرف آخر.',
  noSmoother: 'هذا الجزء ناعم بأقصى ما تسمح به هذه القوة. ارفع القوة لتنعيم نتوءات أكبر.',
  cmd: {
    paint: 'فرشاة التعبئة',
    erase: 'المسح بفرشاة التعبئة',
    smooth: 'فرشاة التنعيم',
    cut: 'ممحاة المسار',
  },
};
