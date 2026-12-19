// Thai (beta, machine-translated) strings of comments/i18n.ts; same keys as commentsEn, terms in docs/i18n-glossary.md.
import type { commentsEn } from '../../comments/i18n';
import type { Localized } from '../en';

export const commentsTh: Localized<typeof commentsEn> = {
  title: 'ความคิดเห็น',
  hint: 'คลิกเพื่อปักหมุดความคิดเห็น · ถ้าปักบนวัตถุ จะติดกับวัตถุและเคลื่อนไปด้วย · ลากหมุดเพื่อย้าย',
  pin: 'ความคิดเห็น {{n}}',
  assistant: 'ผู้ช่วย AI',
  placeholder: 'บันทึกสำหรับตัวเองหรือผู้ช่วย AI…',
  text: 'ข้อความความคิดเห็น',
  keys: 'Enter บันทึก · Shift+Enter ขึ้นบรรทัดใหม่ · Esc ยกเลิก',
  attachedTo: 'ติดกับ {{name}}',
  save: 'บันทึก',
  resolve: 'แก้ไขแล้ว',
  reopen: 'เปิดอีกครั้ง',
  delete: 'ลบ',
  button_other: 'ความคิดเห็นที่เปิดอยู่ {{count}} รายการ แสดงรายการ',
  showPins: 'แสดงบนพื้นที่ทำงาน',
  filter: 'ความคิดเห็นที่แสดง',
  filters: {
    open: 'เปิดอยู่',
    resolved: 'แก้ไขแล้ว',
    all: 'ทั้งหมด',
  },
  empty: {
    open: 'ไม่มีความคิดเห็นที่เปิดอยู่',
    resolved: 'ไม่มีความคิดเห็นที่แก้ไขแล้ว',
    all: 'ยังไม่มีความคิดเห็น',
  },
  cmd: {
    add: 'เพิ่มความคิดเห็น',
    edit: 'แก้ไขความคิดเห็น',
    move: 'ย้ายความคิดเห็น',
    attach: 'ติดความคิดเห็น',
    detach: 'แยกความคิดเห็น',
    resolve: 'ปิดความคิดเห็นว่าแก้ไขแล้ว',
    reopen: 'เปิดความคิดเห็นอีกครั้ง',
    delete: 'ลบความคิดเห็น',
    change: 'เปลี่ยนความคิดเห็น',
  },
  actions: {
    show: 'แสดงหรือซ่อนความคิดเห็น',
  },
};
