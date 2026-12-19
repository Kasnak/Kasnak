// Thai (beta, machine-translated) strings of builders/i18n.ts; same keys as buildersEn, terms in docs/i18n-glossary.md.
import type { buildersEn } from '../../builders/i18n';
import type { Localized } from '../en';

export const buildersTh: Localized<typeof buildersEn> = {
  pivot: 'จุดหมุน: ลากเพื่อย้าย (ยึดติดกับจุดและจุดกึ่งกลาง) · ดับเบิลคลิก: กลับไปตรงกลาง',
  actions: {
    roundCorners: 'ลบมุมโค้ง…',
    transformAgain: 'แปลงซ้ำ',
    resetPivot: 'จุดหมุนกลับไปตรงกลาง',
  },
  round: {
    title: 'ลบมุมโค้ง',
    radius: 'รัศมี',
    radiusHint: 'แต่ละมุมจะโค้งได้เท่าที่ด้านของมุมนั้นยอมให้',
    style: 'แบบมุม',
    round: 'โค้ง',
    inverted: 'โค้งเว้า',
    chamfer: 'ตัดมุม',
    count_other: 'มุมแหลม {{count}} มุม',
    none: 'เลือกรูปทรงที่มีมุมแหลมระหว่างด้านตรงก่อน',
  },
  hints: {
    shapeBuilder: 'ลากผ่านพื้นที่เพื่อรวมเป็นรูปทรงเดียว · Alt+ลาก เพื่อนำออก · คลิกพื้นที่เพื่อแยกเป็นรูปทรงของตัวเอง',
    shapeBuilderSelect: 'เลือกรูปทรงปิดที่ซ้อนกันตั้งแต่สองรูปขึ้นไป (คลิกรูปทรงที่นี่เพื่อเพิ่ม)',
    shapeBuilderMany: 'รูปทรงมากเกินไปสำหรับตัวสร้างรูปทรง: เลือกได้สูงสุด 12 รูป',
    select: 'ลากเพื่อย้าย (กด Ctrl ตอนปล่อย: ทิ้งสำเนาไว้) · ลากที่จับกลมเพื่อหมุน (Shift = 15°, กด Alt ตอนปล่อย: ทิ้งสำเนาไว้) · คลิกที่จับนั้นเพื่อแสดงจุดหมุน แล้วลากไปที่ใดก็ได้ · Ctrl+Shift+D: แปลงซ้ำ',
    nodes: 'ลากจุด ที่จับ หรือเส้นขอบ · คลิกเส้นขอบเพื่อเพิ่มจุด (Alt+คลิก: เส้นโค้ง) · ลากที่จับเล็กในมุมเพื่อลบมุมโค้ง (Shift = ทีละ 0.5 mm) · Delete เพื่อลบ · C มุม/โค้ง · ปุ่มลูกศรเพื่อขยับ · Alt = ไม่ยึดติด · Esc หรือ Enter เมื่อเสร็จ',
  },
  cmd: {
    merge: 'รวมพื้นที่',
    remove: 'นำพื้นที่ออก',
    roundCorners: 'ลบมุมโค้ง',
    moveCopy: 'ย้ายสำเนา',
    rotateCopy: 'หมุนสำเนา',
    again: 'แปลงซ้ำ',
  },
};
