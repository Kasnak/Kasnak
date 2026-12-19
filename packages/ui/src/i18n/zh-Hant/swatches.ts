// Traditional Chinese (beta, machine-translated) strings of swatches/i18n.ts; same keys as swatchesEn, terms in docs/i18n-glossary.md.
import type { swatchesEn } from '../../swatches/i18n';
import type { Localized } from '../en';

export const swatchesZhHant: Localized<typeof swatchesEn> = {
  action: '試繡樣品…',
  title: '試繡樣品',
  intro: '以格狀排列所選物件的複本，其中一項設定從一個值逐步變到另一個值，每份都標上它的數值。試繡後挑出最好的一份。',
  setting: '設定',
  params: {
    spacing: '密度（間距）',
    stitch_length: '針長',
    pull_comp: '拉力補償',
    width: '寬度',
    angle: '角度',
    lean: '傾斜',
  },
  from: '從',
  to: '到',
  steps: '樣品數',
  labels: '在每個樣品上標示數值',
  count_other: '製作 {{count}} 個樣品，每列 {{columns}} 個。',
  make: '製作',
  selectOne: '請先選取一個物件。',
  none: '此針法沒有可測試的設定。',
  failed: '無法製作樣品：{{message}}',
  cmd: '試繡樣品',
};
