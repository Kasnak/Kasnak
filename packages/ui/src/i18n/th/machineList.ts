// Thai (beta, machine-translated) strings of machines/i18n.ts; same keys as machineListEn, terms in docs/i18n-glossary.md.
import type { machineListEn } from '../../machines/i18n';
import type { Localized } from '../en';

export const machineListTh: Localized<typeof machineListEn> = {
  search: 'ค้นหาจักร',
  searchPlaceholder: 'ยี่ห้อหรือรุ่น เช่น PE800',
  generic: 'จักรใดก็ได้ ตามรูปแบบไฟล์',
  class: {
    home: 'ใช้ในบ้าน',
    'home-multi': 'ใช้ในบ้าน หลายเข็ม',
    commercial: 'เชิงพาณิชย์',
    industrial: 'อุตสาหกรรม',
    other: 'อื่นๆ',
  },
  largest: 'ใหญ่สุด {{size}}',
  heads_other: '{{count}} หัว',
  models_other: '{{count}} รุ่น',
  none: 'ไม่มีจักรที่ตรงกับ “{{query}}”',
  findModel: 'หาจักรของฉันตามยี่ห้อและรุ่น',
  customHoop: 'สะดึงกำหนดเอง…',
  round: 'กลม',
  diameter: 'เส้นผ่านศูนย์กลาง',
  editHoop: 'แก้ไขสะดึง',
  editHoopNamed: 'แก้ไขสะดึง {{name}}',
  saveHoop: 'บันทึกสะดึง',
  unverified: 'ยังไม่ยืนยัน',
  hoopIncluded: 'มาพร้อมจักร',
  hoopOptional: 'ขายแยก',
  hoopLegacy: 'ขนาดรุ่นเก่า (ยังไม่ยืนยัน)',
  sewingField: 'ปักได้ถึง {{size}}',
  turnHoop: 'หมุนสะดึง 90°',
  preset: 'เริ่มจาก',
  presetCustom: 'ขนาดที่กำหนดเอง',
};
