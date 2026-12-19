// Japanese (beta, machine-translated) strings of simplify/i18n.ts; same keys as simplifyEn, terms in docs/i18n-glossary.md.
import type { simplifyEn } from '../../simplify/i18n';
import type { Localized } from '../en';

export const simplifyJa: Localized<typeof simplifyEn> = {
  action: '刺しゅう時間を短縮…',
  title: '刺しゅう時間の短縮',
  intro: '糸の数を減らし、細かすぎる部分をなくし、糸切りを減らします。適用する前に、何が変わるかを合計で確認できます。',
  threads: '糸をまとめる',
  threadsHint: '最も似ている糸どうしを、この数になるまでまとめます。',
  threadsLeft: '残す糸の数',
  details: '小さな部分を削除',
  detailsHint: '縦横ともにこれより小さい図形は除外します。',
  detailsSize: '次より小さい',
  connect: 'すき間をまたいで縫う',
  connectHint: '同じ糸のすき間がこの長さまでなら、糸切りせずにまたいで縫います。',
  connectSize: 'すき間の上限',
  group: '糸ごとにまとめて縫う',
  groupHint: '同じ糸の部分をまとめて縫います。上に重なっている部分は上のままです。',
  unite: '同じ糸の接している図形を結合',
  uniteNone: 'しない',
  uniteSame: '同じステッチ',
  uniteAll: 'すべて',
  totals: '変更前 → 変更後',
  rows: {
    threads: '糸',
    colorChanges: '色替え',
    trims: '糸切り',
    stitches: '針数',
    time: '刺しゅう時間',
  },
  working: '合計を計算中…',
  nothing: 'この設定では何も変わりません。',
  failed: '合計を計算できませんでした：{{message}}',
  apply: '適用',
  cmd: '刺しゅう時間を短縮',
};
