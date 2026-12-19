// Vietnamese (beta, machine-translated) strings of crash/i18n.ts; same keys as crashEn, terms in docs/i18n-glossary.md.
import type { crashEn } from '../../crash/i18n';
import type { Localized } from '../en';

export const crashVi: Localized<typeof crashEn> = {
  fatal: {
    title: 'Kasnak gặp sự cố',
    body: 'Một phần của cửa sổ đã ngừng hoạt động. Không có gì được gửi đi đâu cả.',
    keptDesktop: 'Các mẫu thêu đang mở cùng các thay đổi chưa lưu vẫn được Kasnak giữ lại và sẽ quay lại khi bạn tải lại.',
    keptWeb: 'Các thay đổi chưa lưu được cất giữ trước khi tải lại, và Kasnak sẽ đề nghị khôi phục chúng.',
    reload: 'Tải lại',
  },
  notice: {
    text: 'Lần trước Kasnak đã đóng bất ngờ.',
    showLogs: 'Xem nhật ký',
  },
  report: {
    action: 'Báo cáo sự cố…',
    title: 'Báo cáo sự cố',
    version: 'Phiên bản',
    system: 'Hệ thống',
    include: 'Kèm nhật ký sự cố gần nhất',
    showLog: 'Xem nhật ký',
    noLog: 'Không có nhật ký sự cố.',
    what: 'Đã xảy ra chuyện gì?',
    whatPlaceholder: 'Bạn đang làm gì, và điều gì đã không ổn?',
    copy: 'Sao chép báo cáo',
    showFolder: 'Mở thư mục nhật ký',
    openIssue: 'Mở trang báo lỗi',
    privacy: 'Kasnak không tự gửi bất cứ thứ gì. “Mở trang báo lỗi” sẽ mở GitHub trong trình duyệt với báo cáo đã điền sẵn; bạn quyết định có đăng hay không.',
    public: 'Trang báo lỗi là công khai và cần tài khoản GitHub. Bạn cũng có thể sao chép báo cáo và gửi qua email hoặc tin nhắn.',
  },
};
