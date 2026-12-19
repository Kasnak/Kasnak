// Vietnamese (beta, machine-translated) strings of simplify/i18n.ts; same keys as simplifyEn, terms in docs/i18n-glossary.md.
import type { simplifyEn } from '../../simplify/i18n';
import type { Localized } from '../en';

export const simplifyVi: Localized<typeof simplifyEn> = {
  action: 'Thêu nhanh hơn…',
  title: 'Thêu nhanh hơn',
  intro: 'Ít chỉ hơn, bỏ chi tiết quá nhỏ, ít lần cắt chỉ hơn. Bảng tổng cho thấy những gì thay đổi trước khi bạn áp dụng.',
  threads: 'Gộp chỉ',
  threadsHint: 'Các chỉ giống nhau nhất được gộp lại cho đến khi chỉ còn số lượng này.',
  threadsLeft: 'Số chỉ còn lại',
  details: 'Bỏ chi tiết nhỏ',
  detailsHint: 'Các hình nhỏ hơn mức này theo cả hai chiều sẽ bị bỏ đi.',
  detailsSize: 'Nhỏ hơn',
  connect: 'Thêu nối qua khe hở',
  connectHint: 'Các khe hở của cùng một chỉ dài tới mức này được thêu nối qua thay vì cắt chỉ.',
  connectSize: 'Khe hở tới',
  group: 'Thêu mỗi chỉ một lượt',
  groupHint: 'Thêu liền mọi phần cùng một chỉ, phần nằm trên vẫn giữ ở trên.',
  unite: 'Hợp nhất các hình chạm nhau cùng chỉ',
  uniteNone: 'Không',
  uniteSame: 'Cùng mũi',
  uniteAll: 'Tất cả',
  totals: 'Trước → sau',
  rows: {
    threads: 'Chỉ',
    colorChanges: 'Đổi màu',
    trims: 'Cắt chỉ',
    stitches: 'Mũi thêu',
    time: 'Thời gian thêu',
  },
  working: 'Đang tính tổng…',
  nothing: 'Không có gì thay đổi với các thiết lập này.',
  failed: 'Không tính được tổng: {{message}}',
  apply: 'Áp dụng',
  cmd: 'Thêu nhanh hơn',
};
