// Vietnamese (beta, machine-translated) strings of convert/i18n.ts; same keys as convertEn, terms in docs/i18n-glossary.md.
import type { Localized } from '../en';
import type { convertEn } from '../../convert/i18n';

export const convertVi: Localized<typeof convertEn> = {
  action: 'Chuyển thành đối tượng…',
  title: 'Chuyển thành đối tượng',
  intro: 'Kasnak tìm các cột satin, vùng lấp nền và đường mũi chạy trong mũi thêu từ file máy thêu. Sau đó bạn có thể đổi kích thước và chỉnh sửa, và mũi thêu được tính lại với mật độ phù hợp.',
  keep: 'Mũi thêu gốc vẫn ở trong mẫu thêu, bị ẩn, cho đến khi bạn xóa.',
  scope: 'Chuyển',
  scopeSelected: 'Đang chọn',
  scopeAll: 'Cả mẫu thêu',
  before: 'Trước',
  after: 'Sau',
  found: 'Tìm thấy',
  rows: {
    satins: 'Cột satin',
    fills: 'Lấp nền',
    runs: 'Đường mũi chạy',
    triples: 'Mũi chạy ba lần',
    kept: 'Giữ là mũi thêu',
  },
  dropped: 'Bỏ qua {{n}} mũi lót, đường chạy nối và mũi khóa: Kasnak tự thêu phần này.',
  working: 'Đang đọc mũi thêu…',
  nothing: 'Không có gì để chuyển: ở đây không có mũi thêu từ file máy thêu, hoặc không nhận ra được gì.',
  failed: 'Không đọc được mũi thêu: {{message}}',
  apply: 'Chuyển',
  cmd: 'Chuyển thành đối tượng',
  done: 'Đã chuyển. Mũi thêu gốc được ẩn trong danh sách đối tượng.',
};
