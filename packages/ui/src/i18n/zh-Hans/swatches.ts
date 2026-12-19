// Simplified Chinese (beta, machine-translated) strings of swatches/i18n.ts; same keys as swatchesEn, terms in docs/i18n-glossary.md.
import type { swatchesEn } from '../../swatches/i18n';
import type { Localized } from '../en';

export const swatchesZhHans: Localized<typeof swatchesEn> = {
  action: '试绣样…',
  title: '试绣样',
  intro: '将选中对象按网格复制多份，某一项设置从一个值逐步变到另一个值，每份都标注其数值。绣出来后挑选效果最好的。',
  setting: '设置项',
  params: {
    spacing: '密度（针距）',
    stitch_length: '针长',
    pull_comp: '拉力补偿',
    width: '宽度',
    angle: '角度',
    lean: '倾斜',
  },
  from: '起始值',
  to: '结束值',
  steps: '样数',
  labels: '为每个试绣样标注数值',
  count_other: '生成 {{count}} 个试绣样，每行 {{columns}} 个。',
  make: '生成',
  selectOne: '请先选择一个对象。',
  none: '此针法没有可测试的设置。',
  failed: '无法生成试绣样：{{message}}',
  cmd: '试绣样',
};
