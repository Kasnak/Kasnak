// Simplified Chinese (beta, machine-translated) strings of comments/i18n.ts; same keys as commentsEn, terms in docs/i18n-glossary.md.
import type { commentsEn } from '../../comments/i18n';
import type { Localized } from '../en';

export const commentsZhHans: Localized<typeof commentsEn> = {
  title: '批注',
  hint: '单击可钉上批注 · 钉在对象上时会附着并随对象移动 · 拖动图钉可移动批注',
  pin: '批注 {{n}}',
  assistant: 'AI 助手',
  placeholder: '写给自己或 AI 助手的备注…',
  text: '批注内容',
  keys: 'Enter 保存 · Shift+Enter 换行 · Esc 取消',
  attachedTo: '附着于 {{name}}',
  save: '保存',
  resolve: '解决',
  reopen: '重新打开',
  delete: '删除',
  button_other: '{{count}} 条未解决批注，显示列表',
  showPins: '在画布上显示',
  filter: '显示哪些批注',
  filters: {
    open: '未解决',
    resolved: '已解决',
    all: '全部',
  },
  empty: {
    open: '没有未解决的批注。',
    resolved: '没有已解决的批注。',
    all: '还没有批注。',
  },
  cmd: {
    add: '添加批注',
    edit: '编辑批注',
    move: '移动批注',
    attach: '附着批注',
    detach: '取消附着批注',
    resolve: '解决批注',
    reopen: '重新打开批注',
    delete: '删除批注',
    change: '修改批注',
  },
  actions: {
    show: '显示或隐藏批注',
  },
};
