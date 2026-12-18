// Japanese (beta, machine-translated) strings of quickbar/i18n.ts; same keys as quickbarEn, terms in docs/i18n-glossary.md.
import type { quickbarEn } from '../../quickbar/i18n';
import type { Localized } from '../en';

export const quickbarJa: Localized<typeof quickbarEn> = {
  zone: 'クイック操作',
  stitch: 'ステッチの種類：{{type}}',
  mixed: '混在',
  thread: '糸：{{name}}',
  threadMixed: '異なる糸',
  editPoints: 'ポイントを編集',
  simplify: 'パスを単純化',
  duplicate: '複製',
  more: '選択範囲のその他の操作…',
  scope: {
    chip: '選択範囲用',
    clear: '選択範囲用だけでなく、すべてのコマンドを表示',
  },
  settings: {
    title: 'キャンバス',
    quick: '選択範囲の上にクイック操作を表示',
    quickHint: 'ステッチの種類、糸、ポイントを編集、単純化、複製、その他を、選択範囲の上のバーに表示します。',
  },
};
