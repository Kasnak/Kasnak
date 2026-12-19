// Simplified Chinese (beta, machine-translated) strings of convert/i18n.ts; same keys as convertEn, terms in docs/i18n-glossary.md.
import type { Localized } from '../en';
import type { convertEn } from '../../convert/i18n';

export const convertZhHans: Localized<typeof convertEn> = {
  action: '转换为对象…',
  title: '转换为对象',
  intro: 'Kasnak 会在机器文件的针迹中找出缎纹柱、填充和平针线。之后即可调整大小和修改，针迹会按正确的密度重新生成。',
  keep: '原始针迹会隐藏保留在花样中，直到你删除它们。',
  scope: '转换',
  scopeSelected: '所选',
  scopeAll: '整个花样',
  before: '转换前',
  after: '转换后',
  found: '识别结果',
  rows: {
    satins: '缎纹柱',
    fills: '填充',
    runs: '平针线',
    triples: '三重平针',
    kept: '保留为针迹',
  },
  dropped: '已略去 {{n}} 针打底、走线和锁针：Kasnak 会自己生成。',
  working: '正在读取针迹…',
  nothing: '没有可转换的内容：这里没有来自机器文件的针迹，或其中没有可识别的部分。',
  failed: '无法读取针迹：{{message}}',
  apply: '转换',
  cmd: '转换为对象',
  done: '已转换。原始针迹已隐藏在对象列表中。',
};
