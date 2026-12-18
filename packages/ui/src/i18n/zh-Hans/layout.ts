// Simplified Chinese (beta, machine-translated) strings of functions/i18n.ts; same keys as layoutEn, terms in docs/i18n-glossary.md.
import type { layoutEn } from '../../functions/i18n';
import type { Localized } from '../en';

export const layoutZhHans: Localized<typeof layoutEn> = {
  fn: {
    none: '没有打开的功能。',
    close: '关闭',
    collapse: '隐藏功能面板',
    expandNamed: '显示“{{name}}”',
    resize: '功能面板宽度',
    underPanel: '选区被此面板挡住了。',
    moveView: '移动视图',
  },
  props: {
    collapse: '隐藏属性面板',
    expand: '显示属性面板',
  },
  actions: {
    toggleProps: '显示 / 隐藏属性面板',
    toggleFn: '显示 / 隐藏功能面板',
  },
  groups: {
    stitch: '绣线与针法',
    pullPush: '拉力与推力',
    advanced: '高级',
    effects: '效果',
    locks: '起针锁与收针锁',
  },
  header: {
    guide: '参考线：只显示，不绣制',
    guideOff: '绣制此对象（不作参考线）',
  },
  bar: {
    label: '选区操作',
    linked: '链接副本',
    linkedHint: '显示链接副本的设置',
    motif: '图案',
    envelope: '封套',
    envelopeHint: '弯曲成某种形状：拱形、波浪、膨胀…',
    needleLabel: '“{{name}}”中针所在位置',
    split: '在此拆分',
    pins: '插入功能',
    pinsHint: '在针所在位置插入剪线、停车或收针锁',
  },
  transform: {
    label: '位置和大小',
    x: 'X（中心）',
    y: 'Y（中心）',
    wShort: '宽',
    hShort: '高',
  },
  seq: {
    details: '选区的绣制方式',
    none: '选择对象以设置其绣制方式：之后接什么、起针点和收针点。',
    after: '之后',
    entry: '起 / 收',
    pins: '机器功能',
    unit: '单元',
    chipOpen: '选区已设置绣制细节：打开绣制顺序',
    chip: {
      trim: '剪线',
      travel: '走线',
      stop: '停车',
      entry: '自定起止点',
      pins_other: '{{count}} 个功能',
      unit: '单元 {{n}}',
    },
  },
};
