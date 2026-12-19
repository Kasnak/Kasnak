// Vietnamese (beta, machine-translated) strings of comments/i18n.ts; same keys as commentsEn, terms in docs/i18n-glossary.md.
import type { commentsEn } from '../../comments/i18n';
import type { Localized } from '../en';

export const commentsVi: Localized<typeof commentsEn> = {
  title: 'Bình luận',
  hint: 'Nhấp để ghim một bình luận · trên một đối tượng, bình luận được gắn vào và di chuyển theo nó · kéo ghim để di chuyển',
  pin: 'Bình luận {{n}}',
  assistant: 'Trợ lý AI',
  placeholder: 'Ghi chú cho bạn hoặc cho trợ lý AI…',
  text: 'Nội dung bình luận',
  keys: 'Enter để lưu · Shift+Enter xuống dòng · Esc để hủy',
  attachedTo: 'Gắn vào {{name}}',
  save: 'Lưu',
  resolve: 'Giải quyết',
  reopen: 'Mở lại',
  delete: 'Xóa',
  button_other: '{{count}} bình luận đang mở, hiện danh sách',
  showPins: 'Hiện trên khung vẽ',
  filter: 'Bình luận nào',
  filters: {
    open: 'Đang mở',
    resolved: 'Đã giải quyết',
    all: 'Tất cả',
  },
  empty: {
    open: 'Không có bình luận đang mở.',
    resolved: 'Không có bình luận đã giải quyết.',
    all: 'Chưa có bình luận nào.',
  },
  cmd: {
    add: 'Thêm bình luận',
    edit: 'Sửa bình luận',
    move: 'Di chuyển bình luận',
    attach: 'Gắn bình luận',
    detach: 'Gỡ bình luận',
    resolve: 'Giải quyết bình luận',
    reopen: 'Mở lại bình luận',
    delete: 'Xóa bình luận',
    change: 'Thay đổi bình luận',
  },
  actions: {
    show: 'Hiện hoặc ẩn bình luận',
  },
};
