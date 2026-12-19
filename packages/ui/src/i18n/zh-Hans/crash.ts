// Simplified Chinese (beta, machine-translated) strings of crash/i18n.ts; same keys as crashEn, terms in docs/i18n-glossary.md.
import type { crashEn } from '../../crash/i18n';
import type { Localized } from '../en';

export const crashZhHans: Localized<typeof crashEn> = {
  fatal: {
    title: 'Kasnak 遇到了问题',
    body: '窗口的一部分停止了工作。没有向任何地方发送任何内容。',
    keptDesktop: 'Kasnak 保留了你打开的花样及其未保存的更改，重新加载后会恢复。',
    keptWeb: '重新加载前会先保存未保存的更改，Kasnak 会提示你恢复。',
    reload: '重新加载',
  },
  notice: {
    text: 'Kasnak 上次意外关闭。',
    showLogs: '显示日志',
  },
  report: {
    action: '报告问题…',
    title: '报告问题',
    version: '版本',
    system: '系统',
    include: '附上最近的崩溃日志',
    showLog: '显示日志',
    noLog: '没有崩溃日志。',
    what: '发生了什么？',
    whatPlaceholder: '你当时在做什么，出了什么问题？',
    copy: '复制报告',
    showFolder: '显示日志文件夹',
    openIssue: '打开问题页面',
    privacy: 'Kasnak 不会自行发送任何内容。“打开问题页面”会在浏览器中打开已填好报告的 GitHub 页面；是否发布由你决定。',
    public: '问题页面是公开的，需要 GitHub 账号。你也可以复制报告，通过电子邮件或消息发送。',
  },
};
