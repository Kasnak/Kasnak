// Simplified Chinese (beta, machine-translated) strings of simplify/i18n.ts; same keys as simplifyEn, terms in docs/i18n-glossary.md.
import type { simplifyEn } from '../../simplify/i18n';
import type { Localized } from '../en';

export const simplifyZhHans: Localized<typeof simplifyEn> = {
  action: '让绣制更快…',
  title: '更快绣制',
  intro: '更少的绣线，去掉细小细节，更少的剪线。应用之前，统计数字会显示有哪些变化。',
  threads: '合并绣线',
  threadsHint: '把最相近的绣线合并，直到只剩这么多种。',
  threadsLeft: '剩余绣线',
  details: '移除小细节',
  detailsHint: '两个方向都小于此值的形状将被去掉。',
  detailsSize: '小于',
  connect: '跨过间隙绣制',
  connectHint: '同一绣线不超过此长度的间隙直接绣过去，不剪线。',
  connectSize: '间隙不超过',
  group: '每种绣线一次绣完',
  groupHint: '把同一绣线的所有部分连在一起绣，原本在上层的仍在上层。',
  unite: '合并同一绣线相接的形状',
  uniteNone: '否',
  uniteSame: '相同针法',
  uniteAll: '全部',
  totals: '之前 → 之后',
  rows: {
    threads: '绣线',
    colorChanges: '换色',
    trims: '剪线',
    stitches: '针数',
    time: '绣制时间',
  },
  working: '正在计算统计…',
  nothing: '这些设置不会带来任何变化。',
  failed: '无法计算统计：{{message}}',
  apply: '应用',
  cmd: '让绣制更快',
};
