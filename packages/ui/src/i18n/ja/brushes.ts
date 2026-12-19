// Japanese (beta, machine-translated) strings of brushes/i18n.ts; same keys as brushesEn, terms in docs/i18n-glossary.md.
import type { brushesEn, brushHintsEn, brushToolsEn } from '../../brushes/i18n';
import type { Localized } from '../en';

export const brushToolsJa: Localized<typeof brushToolsEn> = {
  fillBrush: 'フィルブラシ',
  smoothBrush: 'スムーズブラシ',
  pathEraser: 'パス消しゴム',
  joinBrush: '連結ブラシ',
};

export const brushHintsJa: Localized<typeof brushHintsEn> = {
  fillBrush: 'アクティブな糸でフィルを描きます · 同じ糸のフィルに触れると両方が1つの図形になります · Alt+ドラッグ：それらのフィルから消去 · [ / ] でサイズ変更',
  smoothBrush: '選択した線や輪郭に沿ってドラッグすると、その部分のガタつきを取ります · 鋭い角は残ります · 何も選択していない場合：ブラシの下の線 · [ / ] でサイズ変更',
  pathEraser: '選択した線の上をドラッグすると、その部分を切り取ります（開いた端は残ります） · フィルでは切り込みを入れます · 何も選択していない場合：ブラシの下にあるもの · [ / ] でサイズ変更',
  joinBrush: '選択した線の開いた端から別の開いた端までなぞると連結します · 1本の線の端からもう一方の端までなぞると閉じます · [ / ] でサイズ変更',
};

export const brushesJa: Localized<typeof brushesEn> = {
  size: 'サイズ',
  sizeHint: 'ブラシの直径です。[ と ] で小さく・大きくします。',
  strength: '強さ',
  strengthHint: 'ガタつきを取る量です。値が大きいほど大きな凹凸をなめらかにします。',
  name: 'ペイントしたフィル',
  nothing: 'ブラシの下に変更できるものがありません。先に線か輪郭を選択するか、その上をブラシでなぞってください。',
  noEnds: '線の開いた端から別の開いた端までブラシでなぞってください。',
  noSmoother: 'この部分はこの強さでできる限りなめらかになっています。大きな凹凸をなめらかにするには強さを上げてください。',
  cmd: {
    paint: 'フィルブラシ',
    erase: 'フィルブラシで消去',
    smooth: 'スムーズブラシ',
    cut: 'パス消しゴム',
  },
};
