// Traditional Chinese (beta, machine-translated) strings of brushes/i18n.ts; same keys as brushesEn, terms in docs/i18n-glossary.md.
import type { brushesEn, brushHintsEn, brushToolsEn } from '../../brushes/i18n';
import type { Localized } from '../en';

export const brushToolsZhHant: Localized<typeof brushToolsEn> = {
  fillBrush: '填充筆刷',
  smoothBrush: '平滑筆刷',
  pathEraser: '路徑橡皮擦',
  joinBrush: '連接筆刷',
};

export const brushHintsZhHant: Localized<typeof brushHintsEn> = {
  fillBrush: '以目前的繡線繪製填充 · 碰到同一繡線的填充時，兩者會合併成一個形狀 · Alt+拖曳：從這些填充中擦除 · [ / ] 調整大小',
  smoothBrush: '沿著選取的線條或輪廓拖曳，消除該處的抖動 · 尖角會保留 · 未選取時：處理筆刷下的線條 · [ / ] 調整大小',
  pathEraser: '拖曳劃過選取的線條，剪掉該部分（開放端點會保留） · 在填充上會切出缺口 · 未選取時：處理筆刷下的物件 · [ / ] 調整大小',
  joinBrush: '從選取線條的一個開放端點刷到另一個端點即可連接 · 從一條線的一端刷到另一端即可封閉 · [ / ] 調整大小',
};

export const brushesZhHant: Localized<typeof brushesEn> = {
  size: '大小',
  sizeHint: '筆刷直徑。按 [ 和 ] 可縮小或放大。',
  strength: '強度',
  strengthHint: '要消除多少抖動：數值越高，可平滑越大的起伏。',
  name: '繪製的填充',
  nothing: '筆刷下沒有可變更的內容。請先選取一條線或輪廓，或以筆刷劃過它。',
  noEnds: '請從一條線的開放端點刷到另一個開放端點。',
  noSmoother: '以目前的強度，這部分已經不能更平滑了。提高強度可平滑更大的起伏。',
  cmd: {
    paint: '填充筆刷',
    erase: '以填充筆刷擦除',
    smooth: '平滑筆刷',
    cut: '路徑橡皮擦',
  },
};
