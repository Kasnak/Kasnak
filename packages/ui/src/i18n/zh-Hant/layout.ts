// Traditional Chinese (beta, machine-translated) strings of functions/i18n.ts; same keys as layoutEn, terms in docs/i18n-glossary.md.
import type { layoutEn } from '../../functions/i18n';
import type { Localized } from '../en';

export const layoutZhHant: Localized<typeof layoutEn> = {
  fn: {
    none: '沒有開啟任何功能。',
    close: '關閉',
    collapse: '隱藏功能面板',
    expandNamed: '顯示「{{name}}」',
    resize: '功能面板寬度',
    underPanel: '選取範圍被此面板擋住了。',
    moveView: '移動檢視',
  },
  props: {
    collapse: '隱藏屬性面板',
    expand: '顯示屬性面板',
  },
  actions: {
    toggleProps: '顯示／隱藏屬性面板',
    toggleFn: '顯示／隱藏功能面板',
  },
  groups: {
    stitch: '繡線與針法',
    pullPush: '拉力與推力',
    advanced: '進階',
    effects: '效果',
    locks: '起針鎖與收針鎖',
  },
  header: {
    guide: '參考物件：只顯示，不刺繡',
    guideOff: '刺繡此物件（非參考物件）',
  },
  bar: {
    label: '選取範圍動作',
    linked: '連結複本',
    linkedHint: '顯示連結複本的設定',
    motif: '圖案',
    envelope: '封套',
    envelopeHint: '彎曲成某種形狀：拱形、波浪、膨脹…',
    needleLabel: '「{{name}}」中的目前針位',
    split: '在此分割',
    pins: '機器功能',
    pinsHint: '在目前針位加入剪線、停止或收針鎖',
  },
  transform: {
    label: '位置與大小',
    x: 'X（中心）',
    y: 'Y（中心）',
    wShort: '寬',
    hShort: '高',
  },
  seq: {
    details: '選取範圍的刺繡設定',
    none: '選取物件以設定刺繡方式：之後的動作、入針與出針。',
    after: '之後',
    entry: '入針／出針',
    pins: '機器功能',
    unit: '單元',
    chipOpen: '已為選取範圍設定刺繡細節：開啟刺繡順序',
    chip: {
      trim: '剪線',
      travel: '走線',
      stop: '停止',
      entry: '自訂起點／終點',
      pins_other: '{{count}} 個功能',
      unit: '單元 {{n}}',
    },
  },
};
