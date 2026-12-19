// Thai (beta, machine-translated) strings of functions/i18n.ts; same keys as layoutEn, terms in docs/i18n-glossary.md.
import type { layoutEn } from '../../functions/i18n';
import type { Localized } from '../en';

export const layoutTh: Localized<typeof layoutEn> = {
  fn: {
    none: 'ไม่มีฟังก์ชันที่เปิดอยู่',
    close: 'ปิด',
    collapse: 'ซ่อนแผงฟังก์ชัน',
    expandNamed: 'แสดง “{{name}}”',
    resize: 'ความกว้างแผงฟังก์ชัน',
    underPanel: 'ส่วนที่เลือกอยู่ใต้แผงนี้',
    moveView: 'เลื่อนมุมมอง',
  },
  props: {
    collapse: 'ซ่อนแผงคุณสมบัติ',
    expand: 'แสดงแผงคุณสมบัติ',
  },
  actions: {
    toggleProps: 'แสดง / ซ่อนแผงคุณสมบัติ',
    toggleFn: 'แสดง / ซ่อนแผงฟังก์ชัน',
  },
  groups: {
    stitch: 'ด้ายและฝีเข็ม',
    pullPush: 'การดึงและการดัน',
    advanced: 'ขั้นสูง',
    effects: 'เอฟเฟกต์',
    locks: 'ล็อกต้นและล็อกปลาย',
  },
  header: {
    guide: 'เส้นนำ: แสดงแต่ไม่ปัก',
    guideOff: 'ปักวัตถุนี้ (ไม่ใช่เส้นนำ)',
  },
  bar: {
    label: 'คำสั่งสำหรับส่วนที่เลือก',
    linked: 'สำเนาที่ลิงก์',
    linkedHint: 'แสดงการตั้งค่าของสำเนาที่ลิงก์',
    motif: 'ลวดลาย',
    envelope: 'บิดรูปทรง',
    envelopeHint: 'ดัดให้เป็นรูปทรง: โค้ง คลื่น พอง…',
    needleLabel: 'ที่เข็มใน “{{name}}”',
    split: 'แยกตรงนี้',
    pins: 'หมุด',
    pinsHint: 'ปักหมุดตัดด้าย หยุด หรือล็อกปลายตรงตำแหน่งเข็ม',
  },
  transform: {
    label: 'ตำแหน่งและขนาด',
    x: 'X (กึ่งกลาง)',
    y: 'Y (กึ่งกลาง)',
    wShort: 'ก',
    hShort: 'ส',
  },
  seq: {
    details: 'การปักของส่วนที่เลือก',
    none: 'เลือกวัตถุเพื่อกำหนดวิธีปัก: สิ่งที่ตามหลัง จุดเข้าและจุดออก',
    after: 'หลังจากนั้น',
    entry: 'เข้า / ออก',
    pins: 'ฟังก์ชันจักร',
    unit: 'หน่วย',
    chipOpen: 'ส่วนที่เลือกมีการตั้งค่าการปักไว้: เปิดลำดับการปัก',
    chip: {
      trim: 'ตัดด้าย',
      travel: 'เดินเชื่อม',
      stop: 'หยุด',
      entry: 'จุดเริ่ม / จุดจบของตัวเอง',
      pins_other: '{{count}} ฟังก์ชัน',
      unit: 'หน่วย {{n}}',
    },
  },
};
