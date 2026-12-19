// Japanese (beta, machine-translated) strings of functions/i18n.ts; same keys as layoutEn, terms in docs/i18n-glossary.md.
import type { layoutEn } from '../../functions/i18n';
import type { Localized } from '../en';

export const layoutJa: Localized<typeof layoutEn> = {
  fn: {
    none: '開いている機能はありません。',
    close: '閉じる',
    collapse: '機能パネルを隠す',
    expandNamed: '「{{name}}」を表示',
    resize: '機能パネルの幅',
    underPanel: '選択範囲がこのパネルの下にあります。',
    moveView: '表示を移動',
  },
  props: {
    collapse: 'プロパティパネルを隠す',
    expand: 'プロパティパネルを表示',
  },
  actions: {
    toggleProps: 'プロパティパネルの表示/非表示',
    toggleFn: '機能パネルの表示/非表示',
  },
  groups: {
    stitch: '糸とステッチ',
    pullPush: '縮みと押し',
    advanced: '詳細',
    effects: 'エフェクト',
    locks: '止め縫い',
  },
  header: {
    guide: 'ガイド：表示のみで縫いません',
    guideOff: 'このオブジェクトを縫う（ガイドにしない）',
  },
  bar: {
    label: '選択範囲の操作',
    linked: 'リンクコピー',
    linkedHint: 'リンクコピーの設定を表示',
    motif: 'モチーフ',
    envelope: 'エンベロープ',
    envelopeHint: '形に沿って曲げる：アーチ、波、膨らみ…',
    needleLabel: '「{{name}}」の針の位置',
    split: 'ここで分割',
    pins: 'ピン',
    pinsHint: '針の位置に糸切り、停止、止め縫いをピン留め',
  },
  transform: {
    label: '位置とサイズ',
    x: 'X（中心）',
    y: 'Y（中心）',
    wShort: '幅',
    hShort: '高さ',
  },
  seq: {
    details: '選択範囲の縫い方',
    none: 'オブジェクトを選択すると、縫い方（後の処理、縫い始めと縫い終わり）を設定できます。',
    after: '後の処理',
    entry: '始点/終点',
    pins: 'ミシン機能',
    unit: 'ユニット',
    chipOpen: '選択範囲に縫い方の詳細が設定されています：縫い順を開く',
    chip: {
      trim: '糸切り',
      travel: '移動縫い',
      stop: '停止',
      entry: '独自の始点/終点',
      pins_other: '機能 {{count}}個',
      unit: 'ユニット {{n}}',
    },
  },
};
