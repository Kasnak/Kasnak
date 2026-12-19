// Traditional Chinese (beta, machine-translated) strings of simplify/i18n.ts; same keys as simplifyEn, terms in docs/i18n-glossary.md.
import type { simplifyEn } from '../../simplify/i18n';
import type { Localized } from '../en';

export const simplifyZhHant: Localized<typeof simplifyEn> = {
  action: '讓刺繡更快…',
  title: '更快繡完',
  intro: '更少繡線、沒有細小細節、更少剪線。套用前，總計會先顯示有哪些變化。',
  threads: '合併繡線',
  threadsHint: '將最相近的繡線合併，直到只剩這麼多種。',
  threadsLeft: '剩餘繡線',
  details: '移除細小細節',
  detailsHint: '兩個方向都小於此值的形狀會被略去。',
  detailsSize: '小於',
  connect: '直接繡過間隙',
  connectHint: '同一繡線中不超過此長度的間隙，會直接繡過去而不剪線。',
  connectSize: '間隙上限',
  group: '每種繡線一次繡完',
  groupHint: '將同一繡線的所有部分一起繡，並讓原本在上層的部分仍留在上層。',
  unite: '合併同一繡線中相接觸的形狀',
  uniteNone: '否',
  uniteSame: '相同針法',
  uniteAll: '全部',
  totals: '之前 → 之後',
  rows: {
    threads: '繡線',
    colorChanges: '換色',
    trims: '剪線',
    stitches: '針數',
    time: '刺繡時間',
  },
  working: '正在計算總計…',
  nothing: '以這些設定不會有任何變化。',
  failed: '無法計算總計：{{message}}',
  apply: '套用',
  cmd: '讓刺繡更快',
};
