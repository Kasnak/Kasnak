// Traditional Chinese (beta, machine-translated) strings of quickbar/i18n.ts; same keys as quickbarEn, terms in docs/i18n-glossary.md.
import type { quickbarEn } from '../../quickbar/i18n';
import type { Localized } from '../en';

export const quickbarZhHant: Localized<typeof quickbarEn> = {
  zone: '快速動作',
  stitch: '針法：{{type}}',
  mixed: '混合',
  thread: '繡線：{{name}}',
  threadMixed: '不同繡線',
  editPoints: '編輯節點',
  simplify: '簡化路徑',
  duplicate: '再製',
  more: '選取範圍的更多指令…',
  scope: {
    chip: '僅限選取範圍',
    clear: '顯示所有指令，而不只是選取範圍的指令',
  },
  settings: {
    title: '畫布',
    quick: '選取範圍上方的快速動作',
    quickHint: '在選取範圍上方的工具列中顯示針法、繡線、編輯節點、簡化、再製和「更多」。',
  },
};
