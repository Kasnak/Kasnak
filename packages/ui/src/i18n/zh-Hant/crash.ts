// Traditional Chinese (beta, machine-translated) strings of crash/i18n.ts; same keys as crashEn, terms in docs/i18n-glossary.md.
import type { crashEn } from '../../crash/i18n';
import type { Localized } from '../en';

export const crashZhHant: Localized<typeof crashEn> = {
  fatal: {
    title: 'Kasnak 遇到問題',
    body: '視窗的一部分停止運作。沒有任何資料被傳送出去。',
    keptDesktop: 'Kasnak 會保留你開啟的花樣及其未儲存的變更，重新載入後就會回來。',
    keptWeb: '重新載入前會先保存未儲存的變更，之後 Kasnak 會提供還原選項。',
    reload: '重新載入',
  },
  notice: {
    text: 'Kasnak 上次意外關閉。',
    showLogs: '顯示記錄檔',
  },
  report: {
    action: '回報問題…',
    title: '回報問題',
    version: '版本',
    system: '系統',
    include: '附上最近一次的當機記錄',
    showLog: '顯示記錄',
    noLog: '沒有當機記錄。',
    what: '發生了什麼事？',
    whatPlaceholder: '你當時在做什麼？出了什麼問題？',
    copy: '複製報告',
    showFolder: '顯示記錄檔資料夾',
    openIssue: '開啟問題頁面',
    privacy: 'Kasnak 不會自行傳送任何資料。「開啟問題頁面」會在瀏覽器中開啟 GitHub，並預先填好報告；是否發布由你決定。',
    public: '問題頁面是公開的，且需要 GitHub 帳號。你也可以複製報告，再透過電子郵件或訊息傳送。',
  },
};
