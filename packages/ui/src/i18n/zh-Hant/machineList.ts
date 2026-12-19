// Traditional Chinese (beta, machine-translated) strings of machines/i18n.ts; same keys as machineListEn, terms in docs/i18n-glossary.md.
import type { machineListEn } from '../../machines/i18n';
import type { Localized } from '../en';

export const machineListZhHant: Localized<typeof machineListEn> = {
  search: '搜尋機器',
  searchPlaceholder: '品牌或型號，例如 PE800',
  generic: '任何機器（依檔案格式）',
  class: {
    home: '家用',
    'home-multi': '家用多針',
    commercial: '商用',
    industrial: '工業用',
    other: '其他',
  },
  largest: '最大 {{size}}',
  heads_other: '{{count}} 個機頭',
  models_other: '{{count}} 個型號',
  none: '沒有符合「{{query}}」的機器。',
  findModel: '依品牌和型號尋找我的機器',
  customHoop: '自訂繡框…',
  round: '圓形',
  diameter: '直徑',
  editHoop: '編輯繡框',
  editHoopNamed: '編輯繡框 {{name}}',
  saveHoop: '儲存繡框',
  unverified: '未驗證',
  hoopIncluded: '隨機附贈',
  hoopOptional: '另售',
  hoopLegacy: '舊尺寸（未驗證）',
  sewingField: '最大刺繡範圍 {{size}}。',
  turnHoop: '將繡框旋轉 90°',
  preset: '起始尺寸',
  presetCustom: '自訂尺寸',
};
