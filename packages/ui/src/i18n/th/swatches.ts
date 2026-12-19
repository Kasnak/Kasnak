// Thai (beta, machine-translated) strings of swatches/i18n.ts; same keys as swatchesEn, terms in docs/i18n-glossary.md.
import type { swatchesEn } from '../../swatches/i18n';
import type { Localized } from '../en';

export const swatchesTh: Localized<typeof swatchesEn> = {
  action: 'ชิ้นทดสอบ…',
  title: 'ชิ้นทดสอบ',
  intro: 'สำเนาของวัตถุที่เลือกเรียงเป็นตาราง โดยปรับค่าตั้งหนึ่งค่าทีละขั้นจากค่าหนึ่งไปอีกค่าหนึ่ง แต่ละชิ้นมีป้ายบอกค่า ปักทดสอบแล้วเลือกชิ้นที่ดีที่สุด',
  setting: 'ค่าที่ทดสอบ',
  params: {
    spacing: 'ความหนาแน่น (ระยะ)',
    stitch_length: 'ความยาวฝีเข็ม',
    pull_comp: 'ชดเชยการดึง',
    width: 'ความกว้าง',
    angle: 'มุม',
    lean: 'ความเอียง',
  },
  from: 'จาก',
  to: 'ถึง',
  steps: 'จำนวนชิ้น',
  labels: 'ใส่ป้ายค่าให้แต่ละชิ้น',
  count_other: 'สร้าง {{count}} ชิ้น แถวละ {{columns}} ชิ้น',
  make: 'สร้าง',
  selectOne: 'เลือกวัตถุหนึ่งชิ้นก่อน',
  none: 'ชนิดฝีเข็มนี้ไม่มีค่าที่ทดสอบได้',
  failed: 'สร้างชิ้นทดสอบไม่ได้: {{message}}',
  cmd: 'ชิ้นทดสอบ',
};
