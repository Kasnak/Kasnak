// Thai (beta, machine-translated) strings of simplify/i18n.ts; same keys as simplifyEn, terms in docs/i18n-glossary.md.
import type { simplifyEn } from '../../simplify/i18n';
import type { Localized } from '../en';

export const simplifyTh: Localized<typeof simplifyEn> = {
  action: 'ทำให้ปักได้เร็วขึ้น…',
  title: 'ปักได้เร็วขึ้น',
  intro: 'ด้ายน้อยลง ไม่มีรายละเอียดจิ๋ว ตัดด้ายน้อยลง ยอดรวมแสดงสิ่งที่เปลี่ยนก่อนที่คุณจะนำไปใช้',
  threads: 'รวมด้าย',
  threadsHint: 'ด้ายที่คล้ายกันที่สุดจะถูกรวมจนเหลือตามจำนวนนี้',
  threadsLeft: 'ด้ายที่เหลือ',
  details: 'นำรายละเอียดเล็กออก',
  detailsHint: 'รูปทรงที่เล็กกว่าค่านี้ทั้งสองทิศทางจะถูกตัดทิ้ง',
  detailsSize: 'เล็กกว่า',
  connect: 'ปักข้ามช่องว่าง',
  connectHint: 'ช่องว่างของด้ายสีเดียวกันที่ยาวไม่เกินค่านี้จะปักข้ามแทนการตัดด้าย',
  connectSize: 'ช่องว่างไม่เกิน',
  group: 'ปักด้ายแต่ละสีให้จบในรอบเดียว',
  groupHint: 'ปักทุกส่วนของด้ายสีเดียวกันต่อเนื่องกัน โดยสิ่งที่อยู่ด้านบนยังคงอยู่ด้านบน',
  unite: 'รวมรูปทรงที่แตะกันของด้ายสีเดียวกัน',
  uniteNone: 'ไม่',
  uniteSame: 'ฝีเข็มเดียวกัน',
  uniteAll: 'ทั้งหมด',
  totals: 'ก่อน → หลัง',
  rows: {
    threads: 'ด้าย',
    colorChanges: 'เปลี่ยนสี',
    trims: 'ตัดด้าย',
    stitches: 'ฝีเข็ม',
    time: 'เวลาปัก',
  },
  working: 'กำลังคำนวณยอดรวม…',
  nothing: 'การตั้งค่านี้ไม่ทำให้มีอะไรเปลี่ยน',
  failed: 'คำนวณยอดรวมไม่ได้: {{message}}',
  apply: 'ใช้',
  cmd: 'ทำให้ปักได้เร็วขึ้น',
};
