// Japanese (beta, machine-translated) strings of draw/i18n.ts; same keys as drawEn, terms in docs/i18n-glossary.md.
import type { drawEn } from '../../draw/i18n';
import type { Localized } from '../en';

export const drawJa: Localized<typeof drawEn> = {
  snap: {
    anchor: 'アンカー',
    centre: '中心',
    intersection: '交点',
    onPath: 'パス上',
    align: '整列',
  },
  actions: {
    smartGuides: 'スマートガイド',
    pen: 'ペン',
    addPoint: 'ポイントを追加',
    deletePoint: 'ポイントを削除',
    convertPoint: 'ポイントを切り替え',
  },
  flyout: {
    title: 'ペンとポイントのツール',
    open: 'その他のペンツール（長押し、右クリック、または →）',
  },
  hints: {
    pen: 'クリック：角 · 右クリック：曲線ポイント（自動） · ドラッグ：なめらかな曲線 · Alt+ドラッグ：片側だけのハンドル（角） · Shift = 0/45/90° · 最初のポイントをクリックで閉じる · 選択した線の端をクリックで連結 · Enter で終了',
    addPoint: '輪郭をクリックすると、そこにポイントを追加します（形は変わりません）',
    deletePoint: 'ポイントをクリックすると削除します（形を保つように曲線を合わせ直します）',
    convertPoint: 'ポイントをクリック：角 ↔ なめらか · ポイントをドラッグ：新しい対称ハンドル · ハンドルをドラッグ：そのハンドルだけを移動（角）',
  },
  cmd: {
    join: '線を連結',
    close: '線を閉じる',
  },
};
