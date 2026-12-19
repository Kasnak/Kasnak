// Vietnamese (beta, machine-translated) strings of draw/i18n.ts; same keys as drawEn, terms in docs/i18n-glossary.md.
import type { drawEn } from '../../draw/i18n';
import type { Localized } from '../en';

export const drawVi: Localized<typeof drawEn> = {
  snap: {
    anchor: 'điểm neo',
    centre: 'tâm',
    intersection: 'giao điểm',
    onPath: 'trên đường',
    align: 'thẳng hàng',
  },
  actions: {
    smartGuides: 'Đường gióng thông minh',
    pen: 'Bút',
    addPoint: 'Thêm điểm',
    deletePoint: 'Xóa điểm',
    convertPoint: 'Chuyển kiểu điểm',
  },
  flyout: {
    title: 'Công cụ bút và điểm',
    open: 'Thêm công cụ bút (nhấn giữ, nhấp chuột phải hoặc →)',
  },
  hints: {
    pen: 'Nhấp: góc · nhấp chuột phải: điểm cong (tự động) · kéo: đường cong mượt · Alt+kéo: một tay cầm (góc) · Shift = 0/45/90° · nhấp vào điểm đầu tiên để khép kín · nhấp vào đầu của một đường đã chọn để nối · Enter để kết thúc',
    addPoint: 'Nhấp vào một đường viền để thêm điểm tại đó (hình vẫn giữ nguyên)',
    deletePoint: 'Nhấp vào một điểm để bỏ nó (đường cong được khớp lại để giữ hình)',
    convertPoint: 'Nhấp vào điểm: góc ↔ mượt · kéo điểm: tay cầm đối xứng mới · kéo tay cầm: chỉ di chuyển tay cầm đó (góc)',
  },
  cmd: {
    join: 'Nối đường',
    close: 'Khép kín đường',
  },
};
