// Simplified Chinese (beta, machine-translated) strings of quickbar/i18n.ts; same keys as quickbarEn, terms in docs/i18n-glossary.md.
import type { quickbarEn } from '../../quickbar/i18n';
import type { Localized } from '../en';

export const quickbarZhHans: Localized<typeof quickbarEn> = {
  zone: '快捷操作',
  stitch: '针法：{{type}}',
  mixed: '混合',
  thread: '绣线：{{name}}',
  threadMixed: '不同绣线',
  editPoints: '编辑节点',
  simplify: '简化路径',
  duplicate: '创建副本',
  more: '选区的更多操作…',
  scope: {
    chip: '仅限选区',
    clear: '显示所有命令，而不只是选区相关的命令',
  },
  settings: {
    title: '画布',
    quick: '在选区上方显示快捷操作',
    quickHint: '在选区上方的工具条中显示针法、绣线、编辑节点、简化、创建副本和“更多”。',
  },
};
