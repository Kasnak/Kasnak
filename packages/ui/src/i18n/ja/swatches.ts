// Japanese (beta, machine-translated) strings of swatches/i18n.ts; same keys as swatchesEn, terms in docs/i18n-glossary.md.
import type { swatchesEn } from '../../swatches/i18n';
import type { Localized } from '../en';

export const swatchesJa: Localized<typeof swatchesEn> = {
  action: '試し縫いサンプル…',
  title: '試し縫いサンプル',
  intro: '選択したオブジェクトのコピーを格子状に並べ、1つの設定をある値から別の値まで段階的に変えて、それぞれに値のラベルを付けます。試し縫いして一番良いものを選んでください。',
  setting: '設定',
  params: {
    spacing: '密度（間隔）',
    stitch_length: '針目の長さ',
    pull_comp: '縮み補正',
    width: '幅',
    angle: '角度',
    lean: '傾き',
  },
  from: '開始値',
  to: '終了値',
  steps: 'サンプル数',
  labels: '各サンプルに値のラベルを付ける',
  count_other: '{{count}}個のサンプルを作成します（1行に{{columns}}個）。',
  make: '作成',
  selectOne: '先にオブジェクトを1つ選択してください。',
  none: 'このステッチの種類には試せる設定がありません。',
  failed: 'サンプルを作成できませんでした：{{message}}',
  cmd: '試し縫いサンプル',
};
