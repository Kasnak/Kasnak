// Arabic (beta, machine-translated) strings of crash/i18n.ts; same keys as crashEn, terms in docs/i18n-glossary.md.
import type { crashEn } from '../../crash/i18n';
import type { Localized } from '../en';

export const crashAr: Localized<typeof crashEn> = {
  fatal: {
    title: 'واجه Kasnak مشكلة',
    body: 'توقف جزء من النافذة عن العمل. لم يُرسَل أي شيء إلى أي مكان.',
    keptDesktop: 'يحتفظ Kasnak بتصاميمك المفتوحة مع تغييراتها غير المحفوظة، وتعود عند إعادة التحميل.',
    keptWeb: 'تُحفظ التغييرات غير المحفوظة قبل إعادة التحميل، ويعرض Kasnak استعادتها.',
    reload: 'إعادة التحميل',
  },
  notice: {
    text: 'أُغلق Kasnak بشكل غير متوقع في المرة السابقة.',
    showLogs: 'عرض السجلات',
  },
  report: {
    action: 'الإبلاغ عن مشكلة…',
    title: 'الإبلاغ عن مشكلة',
    version: 'الإصدار',
    system: 'النظام',
    include: 'تضمين آخر سجل أعطال',
    showLog: 'عرض السجل',
    noLog: 'لا يوجد سجل أعطال.',
    what: 'ماذا حدث؟',
    whatPlaceholder: 'ماذا كنت تفعل، وما الذي حدث خطأ؟',
    copy: 'نسخ التقرير',
    showFolder: 'عرض مجلد السجلات',
    openIssue: 'فتح صفحة البلاغ',
    privacy: 'لا يرسل Kasnak أي شيء من تلقاء نفسه. يفتح زر «فتح صفحة البلاغ» موقع GitHub في متصفحك والتقرير معبّأ؛ وأنت من يقرر نشره أم لا.',
    public: 'صفحة البلاغ عامة وتتطلب حسابًا على GitHub. يمكنك أيضًا نسخ التقرير وإرساله بالبريد الإلكتروني أو في رسالة.',
  },
};
