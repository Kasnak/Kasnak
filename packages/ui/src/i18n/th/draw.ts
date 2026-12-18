// Thai (beta, machine-translated) strings of draw/i18n.ts; same keys as drawEn, terms in docs/i18n-glossary.md.
import type { drawEn } from '../../draw/i18n';
import type { Localized } from '../en';

export const drawTh: Localized<typeof drawEn> = {
  snap: {
    anchor: 'จุดยึด',
    centre: 'จุดกึ่งกลาง',
    intersection: 'จุดตัด',
    onPath: 'บนเส้น',
    align: 'แนวตรง',
  },
  actions: {
    smartGuides: 'เส้นไกด์อัจฉริยะ',
    pen: 'ปากกา',
    addPoint: 'เพิ่มจุด',
    deletePoint: 'ลบจุด',
    convertPoint: 'แปลงจุด',
  },
  flyout: {
    title: 'เครื่องมือปากกาและจุด',
    open: 'เครื่องมือปากกาเพิ่มเติม (กดค้าง คลิกขวา หรือ →)',
  },
  hints: {
    pen: 'คลิก: มุม · คลิกขวา: จุดโค้ง (อัตโนมัติ) · ลาก: โค้งเรียบ · Alt+ลาก: ที่จับเดียว (มุม) · Shift = 0/45/90° · คลิกจุดแรกเพื่อปิดเส้น · คลิกปลายของเส้นที่เลือกเพื่อเชื่อม · Enter เพื่อจบ',
    addPoint: 'คลิกบนเส้นขอบเพื่อเพิ่มจุดตรงนั้น (รูปทรงคงเดิม)',
    deletePoint: 'คลิกจุดเพื่อลบออก (เส้นโค้งจะปรับใหม่ให้คงรูปทรงไว้)',
    convertPoint: 'คลิกจุด: มุม ↔ โค้งเรียบ · ลากจุด: ที่จับสมมาตรใหม่ · ลากที่จับ: ย้ายเฉพาะที่จับนั้น (มุม)',
  },
  cmd: {
    join: 'เชื่อมเส้น',
    close: 'ปิดเส้น',
  },
};
