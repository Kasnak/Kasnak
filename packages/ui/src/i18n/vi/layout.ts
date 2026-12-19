// Vietnamese (beta, machine-translated) strings of functions/i18n.ts; same keys as layoutEn, terms in docs/i18n-glossary.md.
import type { layoutEn } from '../../functions/i18n';
import type { Localized } from '../en';

export const layoutVi: Localized<typeof layoutEn> = {
  fn: {
    none: 'Chưa mở chức năng nào.',
    close: 'Đóng',
    collapse: 'Ẩn bảng chức năng',
    expandNamed: 'Hiện “{{name}}”',
    resize: 'Độ rộng bảng chức năng',
    underPanel: 'Vùng chọn đang nằm dưới bảng này.',
    moveView: 'Dịch khung nhìn',
  },
  props: {
    collapse: 'Ẩn bảng thuộc tính',
    expand: 'Hiện bảng thuộc tính',
  },
  actions: {
    toggleProps: 'Hiện / ẩn bảng thuộc tính',
    toggleFn: 'Hiện / ẩn bảng chức năng',
  },
  groups: {
    stitch: 'Chỉ & mũi thêu',
    pullPush: 'Bù co & giãn',
    advanced: 'Nâng cao',
    effects: 'Hiệu ứng',
    locks: 'Khóa đầu & khóa cuối',
  },
  header: {
    guide: 'Đường dẫn: hiển thị, không bao giờ thêu',
    guideOff: 'Thêu đối tượng này (không phải đường dẫn)',
  },
  bar: {
    label: 'Thao tác với vùng chọn',
    linked: 'Bản sao liên kết',
    linkedHint: 'Hiện thiết lập của các bản sao liên kết',
    motif: 'Hoa văn',
    envelope: 'Biến dạng bao',
    envelopeHint: 'Uốn theo một hình: vòm, sóng, phình…',
    needleLabel: 'Tại kim trong “{{name}}”',
    split: 'Tách tại đây',
    pins: 'Chức năng máy',
    pinsHint: 'Ghim cắt chỉ, dừng hoặc khóa cuối tại vị trí kim',
  },
  transform: {
    label: 'Vị trí và kích thước',
    x: 'X (tâm)',
    y: 'Y (tâm)',
    wShort: 'R',
    hShort: 'C',
  },
  seq: {
    details: 'Cách thêu vùng chọn',
    none: 'Chọn đối tượng để đặt cách chúng được thêu: điều gì đến sau chúng, điểm vào và điểm ra.',
    after: 'Sau đó',
    entry: 'Vào / ra',
    pins: 'Chức năng máy',
    unit: 'Cụm',
    chipOpen: 'Vùng chọn có thiết lập cách thêu riêng: mở thứ tự thêu',
    chip: {
      trim: 'cắt chỉ',
      travel: 'chạy nối',
      stop: 'dừng',
      entry: 'điểm đầu / cuối riêng',
      pins_other: '{{count}} chức năng máy',
      unit: 'cụm {{n}}',
    },
  },
};
