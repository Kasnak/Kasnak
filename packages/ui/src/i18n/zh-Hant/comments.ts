// Traditional Chinese (beta, machine-translated) strings of comments/i18n.ts; same keys as commentsEn, terms in docs/i18n-glossary.md.
import type { commentsEn } from '../../comments/i18n';
import type { Localized } from '../en';

export const commentsZhHant: Localized<typeof commentsEn> = {
  title: '註解',
  hint: '按一下可釘選註解 · 放在物件上時會附加到該物件並隨之移動 · 拖曳圖釘可移動註解',
  pin: '註解 {{n}}',
  assistant: 'AI 助理',
  placeholder: '寫給自己或 AI 助理的備註…',
  text: '註解文字',
  keys: 'Enter 儲存 · Shift+Enter 換行 · Esc 取消',
  attachedTo: '附加於 {{name}}',
  save: '儲存',
  resolve: '解決',
  reopen: '重新開啟',
  delete: '刪除',
  button_other: '{{count}} 則未解決的註解，顯示清單',
  showPins: '在畫布上顯示',
  filter: '顯示哪些註解',
  filters: {
    open: '未解決',
    resolved: '已解決',
    all: '全部',
  },
  empty: {
    open: '沒有未解決的註解。',
    resolved: '沒有已解決的註解。',
    all: '尚無註解。',
  },
  cmd: {
    add: '新增註解',
    edit: '編輯註解',
    move: '移動註解',
    attach: '附加註解',
    detach: '取消附加註解',
    resolve: '解決註解',
    reopen: '重新開啟註解',
    delete: '刪除註解',
    change: '變更註解',
  },
  actions: {
    show: '顯示或隱藏註解',
  },
};
