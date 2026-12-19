// Thai (beta, machine-translated) strings of crash/i18n.ts; same keys as crashEn, terms in docs/i18n-glossary.md.
import type { crashEn } from '../../crash/i18n';
import type { Localized } from '../en';

export const crashTh: Localized<typeof crashEn> = {
  fatal: {
    title: 'Kasnak พบปัญหา',
    body: 'บางส่วนของหน้าต่างหยุดทำงาน ไม่มีข้อมูลใดถูกส่งออกไป',
    keptDesktop: 'Kasnak เก็บลายปักที่เปิดอยู่พร้อมการเปลี่ยนแปลงที่ยังไม่บันทึกไว้แล้ว และจะกลับมาเมื่อโหลดใหม่',
    keptWeb: 'การเปลี่ยนแปลงที่ยังไม่บันทึกจะถูกเก็บไว้ก่อนโหลดใหม่ และ Kasnak จะเสนอให้กู้คืน',
    reload: 'โหลดใหม่',
  },
  notice: {
    text: 'ครั้งที่แล้ว Kasnak ปิดตัวโดยไม่คาดคิด',
    showLogs: 'แสดงบันทึก',
  },
  report: {
    action: 'รายงานปัญหา…',
    title: 'รายงานปัญหา',
    version: 'เวอร์ชัน',
    system: 'ระบบ',
    include: 'แนบบันทึกการขัดข้องล่าสุด',
    showLog: 'แสดงบันทึก',
    noLog: 'ไม่มีบันทึกการขัดข้อง',
    what: 'เกิดอะไรขึ้น',
    whatPlaceholder: 'คุณกำลังทำอะไรอยู่ และเกิดข้อผิดพลาดอะไร',
    copy: 'คัดลอกรายงาน',
    showFolder: 'แสดงโฟลเดอร์บันทึก',
    openIssue: 'เปิดหน้ารายงานปัญหา',
    privacy: 'Kasnak ไม่ส่งข้อมูลใดๆ เอง “เปิดหน้ารายงานปัญหา” จะเปิด GitHub ในเบราว์เซอร์พร้อมรายงานที่กรอกไว้ คุณเป็นผู้ตัดสินใจว่าจะโพสต์หรือไม่',
    public: 'หน้ารายงานปัญหาเป็นสาธารณะและต้องมีบัญชี GitHub คุณยังคัดลอกรายงานแล้วส่งทางอีเมลหรือข้อความได้',
  },
};
