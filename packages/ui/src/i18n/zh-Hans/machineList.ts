// Simplified Chinese (beta, machine-translated) strings of machines/i18n.ts; same keys as machineListEn, terms in docs/i18n-glossary.md.
import type { machineListEn } from '../../machines/i18n';
import type { Localized } from '../en';

export const machineListZhHans: Localized<typeof machineListEn> = {
  search: '搜索机型',
  searchPlaceholder: '品牌或型号，例如 PE800',
  generic: '任意机器，按文件格式',
  class: {
    home: '家用',
    'home-multi': '家用多针',
    commercial: '商用',
    industrial: '工业',
    other: '其他',
  },
  largest: '最大 {{size}}',
  heads_other: '{{count}} 个机头',
  models_other: '{{count}} 个型号',
  none: '没有与“{{query}}”匹配的机型。',
  findModel: '按品牌和型号查找我的机器',
  customHoop: '自定义绣框…',
  round: '圆形',
  diameter: '直径',
  editHoop: '编辑绣框',
  editHoopNamed: '编辑绣框 {{name}}',
  saveHoop: '保存绣框',
  unverified: '未核实',
  hoopIncluded: '随机附带',
  hoopOptional: '另行购买',
  hoopLegacy: '旧尺寸（未核实）',
  sewingField: '最大绣制范围 {{size}}。',
  turnHoop: '绣框旋转 90°',
  preset: '基于',
  presetCustom: '自定义尺寸',
};
