// Japanese (beta, machine-translated) strings of crash/i18n.ts; same keys as crashEn, terms in docs/i18n-glossary.md.
import type { crashEn } from '../../crash/i18n';
import type { Localized } from '../en';

export const crashJa: Localized<typeof crashEn> = {
  fatal: {
    title: 'Kasnak で問題が発生しました',
    body: 'ウィンドウの一部が動作しなくなりました。どこにも何も送信されていません。',
    keptDesktop: '開いているデザインは未保存の変更も含めて Kasnak が保持しており、再読み込みすると元に戻ります。',
    keptWeb: '未保存の変更は再読み込みの前に保存され、Kasnak が復元を提案します。',
    reload: '再読み込み',
  },
  notice: {
    text: '前回、Kasnak は予期せず終了しました。',
    showLogs: 'ログを表示',
  },
  report: {
    action: '問題を報告…',
    title: '問題を報告',
    version: 'バージョン',
    system: 'システム',
    include: '最新のクラッシュログを含める',
    showLog: 'ログを表示',
    noLog: 'クラッシュログはありません。',
    what: '何が起きましたか？',
    whatPlaceholder: '何をしていて、何がうまくいきませんでしたか？',
    copy: 'レポートをコピー',
    showFolder: 'ログフォルダーを表示',
    openIssue: 'Issue ページを開く',
    privacy: 'Kasnak が自分から何かを送信することはありません。「Issue ページを開く」を押すと、レポートを記入した状態で GitHub がブラウザーで開きます。投稿するかどうかはご自身で決めてください。',
    public: 'Issue ページは公開されており、GitHub アカウントが必要です。レポートをコピーして、メールやメッセージで送ることもできます。',
  },
};
