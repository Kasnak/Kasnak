// Thai (beta, machine-translated) strings of convert/i18n.ts; same keys as convertEn, terms in docs/i18n-glossary.md.
import type { Localized } from '../en';
import type { convertEn } from '../../convert/i18n';

export const convertTh: Localized<typeof convertEn> = {
  action: 'แปลงเป็นวัตถุ…',
  title: 'แปลงเป็นวัตถุ',
  intro: 'Kasnak จะหาแถบซาติน การถมพื้น และเส้นเดินในฝีเข็มจากไฟล์จักรปัก จากนั้นคุณปรับขนาดและแก้ไขได้ และฝีเข็มจะถูกคำนวณใหม่ด้วยความหนาแน่นที่ถูกต้อง',
  keep: 'ฝีเข็มเดิมจะยังอยู่ในลายปักโดยถูกซ่อนไว้ จนกว่าคุณจะลบ',
  scope: 'แปลง',
  scopeSelected: 'ที่เลือก',
  scopeAll: 'ทั้งลายปัก',
  before: 'ก่อน',
  after: 'หลัง',
  found: 'ที่พบ',
  rows: {
    satins: 'แถบซาติน',
    fills: 'ถมพื้น',
    runs: 'เส้นเดิน',
    triples: 'เดินเส้นสามทับ',
    kept: 'คงไว้เป็นฝีเข็ม',
  },
  dropped: 'ข้ามฝีเข็มรองพื้น เส้นเดินเชื่อม และฝีเข็มล็อก {{n}} ฝีเข็ม เพราะ Kasnak ปักของตัวเอง',
  working: 'กำลังอ่านฝีเข็ม…',
  nothing: 'ไม่มีอะไรให้แปลง ที่นี่ไม่มีฝีเข็มจากไฟล์จักรปัก หรือไม่พบสิ่งที่จดจำได้',
  failed: 'อ่านฝีเข็มไม่ได้: {{message}}',
  apply: 'แปลง',
  cmd: 'แปลงเป็นวัตถุ',
  done: 'แปลงแล้ว ฝีเข็มเดิมถูกซ่อนไว้ในรายการวัตถุ',
};
