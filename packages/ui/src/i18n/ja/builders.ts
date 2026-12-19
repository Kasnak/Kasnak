// Japanese (beta, machine-translated) strings of builders/i18n.ts; same keys as buildersEn, terms in docs/i18n-glossary.md.
import type { buildersEn } from '../../builders/i18n';
import type { Localized } from '../en';

export const buildersJa: Localized<typeof buildersEn> = {
  pivot: '回転の中心：ドラッグで移動（ポイントや中心にスナップします） · ダブルクリック：中央に戻す',
  actions: {
    roundCorners: '角を丸める…',
    transformAgain: '変形を繰り返す',
    resetPivot: '回転の中心を中央に戻す',
  },
  round: {
    title: '角を丸める',
    radius: '半径',
    radiusHint: '各角は、両側の辺の長さが許す範囲でのみ丸くなります。',
    style: '角の形',
    round: '丸',
    inverted: '逆丸',
    chamfer: '面取り',
    count_other: '鋭い角：{{count}}個',
    none: '先に、直線の辺の間に鋭い角がある図形を選択してください。',
  },
  hints: {
    shapeBuilder: '領域の上をドラッグすると1つの図形に結合 · Alt+ドラッグで削除 · 領域をクリックすると独立した図形になります',
    shapeBuilderSelect: '重なり合う閉じた図形を2つ以上選択してください（ここで図形をクリックすると追加されます）',
    shapeBuilderMany: 'シェイプビルダーには図形が多すぎます：12個まで選択してください',
    select: 'ドラッグで移動（離すときに Ctrl：コピーを残す） · 丸いハンドルをドラッグで回転（Shift = 15°、離すときに Alt：コピーを残す） · ハンドルをクリックすると回転の中心が出て、好きな位置へドラッグできます · Ctrl+Shift+D：変形を繰り返す',
    nodes: 'ポイント、ハンドル、輪郭をドラッグ · 輪郭をクリックでポイントを追加（Alt+クリック：曲線） · 角の内側の小さなハンドルをドラッグで角を丸める（Shift = 0.5 mm 刻み） · Delete で削除 · C で角/曲線 · 矢印キーで微調整 · Alt = スナップなし · 終わったら Esc か Enter',
  },
  cmd: {
    merge: '領域を結合',
    remove: '領域を削除',
    roundCorners: '角を丸める',
    moveCopy: 'コピーを移動',
    rotateCopy: 'コピーを回転',
    again: '変形を繰り返す',
  },
};
