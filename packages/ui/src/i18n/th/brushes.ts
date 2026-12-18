// Thai (beta, machine-translated) strings of brushes/i18n.ts; same keys as brushesEn, terms in docs/i18n-glossary.md.
import type { brushesEn, brushHintsEn, brushToolsEn } from '../../brushes/i18n';
import type { Localized } from '../en';

export const brushToolsTh: Localized<typeof brushToolsEn> = {
  fillBrush: 'แปรงถมพื้น',
  smoothBrush: 'แปรงเกลี่ยเรียบ',
  pathEraser: 'ยางลบเส้น',
  joinBrush: 'แปรงเชื่อมเส้น',
};

export const brushHintsTh: Localized<typeof brushHintsEn> = {
  fillBrush: 'ระบายถมพื้นด้วยด้ายที่ใช้อยู่ · เมื่อแตะถมพื้นด้ายเดียวกัน ทั้งสองจะรวมเป็นรูปทรงเดียว · Alt+ลาก: ลบออกจากถมพื้นเหล่านั้น · [ / ] ปรับขนาด',
  smoothBrush: 'ลากไปตามเส้นหรือเส้นขอบที่เลือกเพื่อลบรอยหยักในส่วนนั้น · มุมแหลมคงเดิม · ไม่ได้เลือกอะไร: ใช้เส้นที่อยู่ใต้แปรง · [ / ] ปรับขนาด',
  pathEraser: 'ลากผ่านเส้นที่เลือกเพื่อตัดส่วนนั้นออก (ปลายเปิดคงเดิม) · บนถมพื้นจะตัดเป็นรอยบาก · ไม่ได้เลือกอะไร: ใช้สิ่งที่อยู่ใต้แปรง · [ / ] ปรับขนาด',
  joinBrush: 'ลากแปรงจากปลายเปิดหนึ่งของเส้นที่เลือกไปยังอีกปลายเพื่อเชื่อมกัน · ลากจากปลายหนึ่งของเส้นไปยังปลายอีกด้านเพื่อปิดเส้น · [ / ] ปรับขนาด',
};

export const brushesTh: Localized<typeof brushesEn> = {
  size: 'ขนาด',
  sizeHint: 'เส้นผ่านศูนย์กลางของแปรง กด [ และ ] เพื่อลดหรือเพิ่มขนาด',
  strength: 'ความแรง',
  strengthHint: 'ปริมาณรอยหยักที่ลบออก ค่าสูงจะเกลี่ยส่วนนูนที่ใหญ่ขึ้นได้',
  name: 'ถมพื้นด้วยแปรง',
  nothing: 'ไม่มีสิ่งใดใต้แปรงให้เปลี่ยน เลือกเส้นหรือเส้นขอบก่อน หรือลากแปรงผ่านเส้น',
  noEnds: 'ลากแปรงจากปลายเปิดหนึ่งของเส้นไปยังอีกปลายหนึ่ง',
  noSmoother: 'ส่วนนี้เรียบที่สุดแล้วสำหรับความแรงนี้ เพิ่มความแรงเพื่อเกลี่ยส่วนนูนที่ใหญ่ขึ้น',
  cmd: {
    paint: 'แปรงถมพื้น',
    erase: 'ลบด้วยแปรงถมพื้น',
    smooth: 'แปรงเกลี่ยเรียบ',
    cut: 'ยางลบเส้น',
  },
};
