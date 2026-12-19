// Japanese (beta, machine-translated) strings of comments/i18n.ts; same keys as commentsEn, terms in docs/i18n-glossary.md.
import type { commentsEn } from '../../comments/i18n';
import type { Localized } from '../en';

export const commentsJa: Localized<typeof commentsEn> = {
  title: 'コメント',
  hint: 'クリックでコメントをピン留め · オブジェクト上ではそのオブジェクトに付き、一緒に動きます · ピンをドラッグで移動',
  pin: 'コメント {{n}}',
  assistant: 'AI アシスタント',
  placeholder: '自分や AI アシスタントへのメモ…',
  text: 'コメントの内容',
  keys: 'Enter で保存 · Shift+Enter で改行 · Esc でキャンセル',
  attachedTo: '添付先：{{name}}',
  save: '保存',
  resolve: '解決',
  reopen: '再開',
  delete: '削除',
  button_other: '未解決のコメント {{count}}件、一覧を表示',
  showPins: 'キャンバスに表示',
  filter: '表示するコメント',
  filters: {
    open: '未解決',
    resolved: '解決済み',
    all: 'すべて',
  },
  empty: {
    open: '未解決のコメントはありません。',
    resolved: '解決済みのコメントはありません。',
    all: 'コメントはまだありません。',
  },
  cmd: {
    add: 'コメントを追加',
    edit: 'コメントを編集',
    move: 'コメントを移動',
    attach: 'コメントを添付',
    detach: 'コメントの添付を解除',
    resolve: 'コメントを解決',
    reopen: 'コメントを再開',
    delete: 'コメントを削除',
    change: 'コメントを変更',
  },
  actions: {
    show: 'コメントの表示/非表示',
  },
};
