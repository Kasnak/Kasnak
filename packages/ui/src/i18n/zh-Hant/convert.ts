// Traditional Chinese (beta, machine-translated) strings of convert/i18n.ts; same keys as convertEn, terms in docs/i18n-glossary.md.
import type { Localized } from '../en';
import type { convertEn } from '../../convert/i18n';

export const convertZhHant: Localized<typeof convertEn> = {
  action: '轉換為物件…',
  title: '轉換為物件',
  intro: 'Kasnak 會在機器檔案的針跡中找出緞紋柱、填充和平針線。之後即可調整大小和修改，針跡會依正確的密度重新產生。',
  keep: '原始針跡會隱藏保留在花樣中，直到你刪除它們。',
  scope: '轉換',
  scopeSelected: '所選',
  scopeAll: '整個花樣',
  before: '轉換前',
  after: '轉換後',
  found: '辨識結果',
  rows: {
    satins: '緞紋柱',
    fills: '填充',
    runs: '平針線',
    triples: '三重平針',
    kept: '保留為針跡',
  },
  dropped: '已略去 {{n}} 針打底、走線和鎖針：Kasnak 會自行產生。',
  working: '正在讀取針跡…',
  nothing: '沒有可轉換的內容：這裡沒有來自機器檔案的針跡，或其中沒有可辨識的部分。',
  failed: '無法讀取針跡：{{message}}',
  apply: '轉換',
  cmd: '轉換為物件',
  done: '已轉換。原始針跡已隱藏在物件清單中。',
};
