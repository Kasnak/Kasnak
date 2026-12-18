// Thai (beta, machine-translated) strings of quickbar/i18n.ts; same keys as quickbarEn, terms in docs/i18n-glossary.md.
import type { quickbarEn } from '../../quickbar/i18n';
import type { Localized } from '../en';

export const quickbarTh: Localized<typeof quickbarEn> = {
  zone: 'คำสั่งด่วน',
  stitch: 'ชนิดฝีเข็ม: {{type}}',
  mixed: 'ผสม',
  thread: 'ด้าย: {{name}}',
  threadMixed: 'ด้ายต่างกัน',
  editPoints: 'แก้ไขจุด',
  simplify: 'ลดความซับซ้อนของเส้น',
  duplicate: 'ทำสำเนา',
  more: 'เพิ่มเติมสำหรับส่วนที่เลือก…',
  scope: {
    chip: 'สำหรับส่วนที่เลือก',
    clear: 'แสดงทุกคำสั่ง ไม่ใช่เฉพาะคำสั่งสำหรับส่วนที่เลือก',
  },
  settings: {
    title: 'พื้นที่ทำงาน',
    quick: 'คำสั่งด่วนเหนือส่วนที่เลือก',
    quickHint: 'ชนิดฝีเข็ม ด้าย แก้ไขจุด ลดความซับซ้อน ทำสำเนา และเพิ่มเติม ในแถบเหนือส่วนที่เลือก',
  },
};
