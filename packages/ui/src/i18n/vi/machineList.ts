// Vietnamese (beta, machine-translated) strings of machines/i18n.ts; same keys as machineListEn, terms in docs/i18n-glossary.md.
import type { machineListEn } from '../../machines/i18n';
import type { Localized } from '../en';

export const machineListVi: Localized<typeof machineListEn> = {
  search: 'Tìm máy thêu',
  searchPlaceholder: 'Hãng hoặc model, vd. PE800',
  generic: 'Máy bất kỳ, theo định dạng file',
  class: {
    home: 'Gia đình',
    'home-multi': 'Gia đình nhiều kim',
    commercial: 'Thương mại',
    industrial: 'Công nghiệp',
    other: 'Khác',
  },
  largest: 'lớn nhất {{size}}',
  heads_other: '{{count}} đầu',
  models_other: '{{count}} model',
  none: 'Không có máy nào khớp với “{{query}}”.',
  findModel: 'Tìm máy của tôi theo hãng và model',
  customHoop: 'Khung thêu tùy chỉnh…',
  round: 'Tròn',
  diameter: 'Đường kính',
  editHoop: 'Sửa khung thêu',
  editHoopNamed: 'Sửa khung thêu {{name}}',
  saveHoop: 'Lưu khung thêu',
  unverified: 'chưa kiểm chứng',
  hoopIncluded: 'Đi kèm máy',
  hoopOptional: 'Bán riêng',
  hoopLegacy: 'Cỡ cũ (chưa kiểm chứng)',
  sewingField: 'Thêu được tối đa {{size}}.',
  turnHoop: 'Xoay khung thêu 90°',
  preset: 'Bắt đầu từ',
  presetCustom: 'Cỡ do tôi tự đặt',
};
