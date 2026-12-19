// Japanese (beta, machine-translated) strings of convert/i18n.ts; same keys as convertEn, terms in docs/i18n-glossary.md.
import type { Localized } from '../en';
import type { convertEn } from '../../convert/i18n';

export const convertJa: Localized<typeof convertEn> = {
  action: 'オブジェクトに変換…',
  title: 'オブジェクトに変換',
  intro: 'Kasnak がミシン用ファイルのステッチからサテンコラム、フィル、ランニングラインを見つけます。その後はサイズ変更や編集ができ、ステッチは正しい密度で作り直されます。',
  keep: '元のステッチは、削除するまで非表示のままデザインに残ります。',
  scope: '変換',
  scopeSelected: '選択範囲',
  scopeAll: 'デザイン全体',
  before: '変換前',
  after: '変換後',
  found: '検出結果',
  rows: {
    satins: 'サテンコラム',
    fills: 'フィル',
    runs: 'ランニングライン',
    triples: 'トリプルステッチ',
    kept: 'ステッチのまま',
  },
  dropped: '下縫い、移動縫い、止め縫いの {{n}} 針は省きます。Kasnak が独自に縫います。',
  working: 'ステッチを読み取っています…',
  nothing: '変換するものがありません。ここにミシン用ファイルのステッチがないか、認識できるものがありません。',
  failed: 'ステッチを読み取れませんでした：{{message}}',
  apply: '変換',
  cmd: 'オブジェクトに変換',
  done: '変換しました。元のステッチはオブジェクト一覧で非表示になっています。',
};
