// Hebrew (beta, machine-translated) strings of crash/i18n.ts; same keys as crashEn, terms in docs/i18n-glossary.md.
import type { crashEn } from '../../crash/i18n';
import type { Localized } from '../en';

export const crashHe: Localized<typeof crashEn> = {
  fatal: {
    title: 'Kasnak נתקל בבעיה',
    body: 'חלק מהחלון הפסיק לעבוד. שום דבר לא נשלח לשום מקום.',
    keptDesktop: 'העיצובים הפתוחים, עם השינויים שלא נשמרו, נשמרים אצל Kasnak וחוזרים בטעינה מחדש.',
    keptWeb: 'שינויים שלא נשמרו נשמרים לפני הטעינה מחדש, ו-Kasnak מציע לשחזר אותם.',
    reload: 'טעינה מחדש',
  },
  notice: {
    text: 'בפעם הקודמת Kasnak נסגר באופן בלתי צפוי.',
    showLogs: 'הצגת יומנים',
  },
  report: {
    action: 'דיווח על בעיה…',
    title: 'דיווח על בעיה',
    version: 'גרסה',
    system: 'מערכת',
    include: 'צירוף יומן הקריסה האחרון',
    showLog: 'הצגת היומן',
    noLog: 'אין יומן קריסה.',
    what: 'מה קרה?',
    whatPlaceholder: 'מה עשית, ומה השתבש?',
    copy: 'העתקת הדוח',
    showFolder: 'הצגת תיקיית היומנים',
    openIssue: 'פתיחת דף הדיווח',
    privacy: 'Kasnak לא שולח שום דבר בעצמו. “פתיחת דף הדיווח” פותחת את GitHub בדפדפן עם הדוח כבר ממולא; ההחלטה אם לפרסם אותו בידיים שלך.',
    public: 'דף הדיווח ציבורי ודורש חשבון GitHub. אפשר גם להעתיק את הדוח ולשלוח אותו בדוא״ל או בהודעה.',
  },
};
