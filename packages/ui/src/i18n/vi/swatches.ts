// Vietnamese (beta, machine-translated) strings of swatches/i18n.ts; same keys as swatchesEn, terms in docs/i18n-glossary.md.
import type { swatchesEn } from '../../swatches/i18n';
import type { Localized } from '../en';

export const swatchesVi: Localized<typeof swatchesEn> = {
  action: 'Mẫu thử…',
  title: 'Mẫu thử',
  intro: 'Các bản sao của đối tượng đã chọn xếp thành lưới, một thiết lập tăng dần từ giá trị này đến giá trị khác, mỗi mẫu ghi nhãn giá trị của nó. Hãy thêu thử và chọn mẫu đẹp nhất.',
  setting: 'Thiết lập',
  params: {
    spacing: 'Mật độ (khoảng cách)',
    stitch_length: 'Độ dài mũi',
    pull_comp: 'Bù co',
    width: 'Độ rộng',
    angle: 'Góc',
    lean: 'Độ nghiêng',
  },
  from: 'Từ',
  to: 'Đến',
  steps: 'Số mẫu',
  labels: 'Ghi nhãn giá trị cho mỗi mẫu',
  count_other: 'Tạo {{count}} mẫu thử, {{columns}} mẫu mỗi hàng.',
  make: 'Tạo',
  selectOne: 'Hãy chọn một đối tượng trước.',
  none: 'Kiểu mũi thêu này không có thiết lập nào để thử.',
  failed: 'Không tạo được mẫu thử: {{message}}',
  cmd: 'Mẫu thử',
};
