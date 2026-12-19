// Japanese (beta, machine-translated) strings of machines/i18n.ts; same keys as machineListEn, terms in docs/i18n-glossary.md.
import type { machineListEn } from '../../machines/i18n';
import type { Localized } from '../en';

export const machineListJa: Localized<typeof machineListEn> = {
  search: 'ミシンを検索',
  searchPlaceholder: 'メーカーまたは機種（例：PE800）',
  generic: '任意のミシン（ファイル形式で選択）',
  class: {
    home: '家庭用',
    'home-multi': '家庭用多針',
    commercial: '業務用',
    industrial: '工業用',
    other: 'その他',
  },
  largest: '最大 {{size}}',
  heads_other: '{{count}}頭',
  models_other: '{{count}}機種',
  none: '「{{query}}」に一致するミシンはありません。',
  findModel: 'メーカーと機種でミシンを探す',
  customHoop: 'カスタム枠…',
  round: '円形',
  diameter: '直径',
  editHoop: '枠を編集',
  editHoopNamed: '枠「{{name}}」を編集',
  saveHoop: '枠を保存',
  unverified: '未確認',
  hoopIncluded: 'ミシンに付属',
  hoopOptional: '別売',
  hoopLegacy: '旧サイズ（未確認）',
  sewingField: '刺しゅう範囲は最大 {{size}} です。',
  turnHoop: '枠を90°回転',
  preset: '基にするサイズ',
  presetCustom: '独自のサイズ',
};
