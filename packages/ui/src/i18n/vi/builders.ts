// Vietnamese (beta, machine-translated) strings of builders/i18n.ts; same keys as buildersEn, terms in docs/i18n-glossary.md.
import type { buildersEn } from '../../builders/i18n';
import type { Localized } from '../en';

export const buildersVi: Localized<typeof buildersEn> = {
  pivot: 'Tâm xoay: kéo để di chuyển (bắt dính vào điểm và tâm) · nhấp đúp: trở về giữa',
  actions: {
    roundCorners: 'Bo tròn góc…',
    transformAgain: 'Biến đổi lại',
    resetPivot: 'Đưa tâm xoay về giữa',
  },
  round: {
    title: 'Bo tròn góc',
    radius: 'Bán kính',
    radiusHint: 'Mỗi góc chỉ bo tròn trong phạm vi các cạnh của nó cho phép.',
    style: 'Kiểu góc',
    round: 'Tròn',
    inverted: 'Lõm',
    chamfer: 'Vát',
    count_other: '{{count}} góc nhọn',
    none: 'Hãy chọn trước một hình có góc nhọn giữa các cạnh thẳng.',
  },
  hints: {
    shapeBuilder: 'Kéo qua các vùng để gộp chúng thành một hình · Alt+kéo để bỏ chúng · nhấp vào một vùng để biến nó thành hình riêng',
    shapeBuilderSelect: 'Chọn hai hình khép kín chồng lên nhau trở lên (nhấp vào hình ở đây để thêm)',
    shapeBuilderMany: 'Quá nhiều hình cho công cụ dựng hình: chọn tối đa 12',
    select: 'Kéo để di chuyển (Ctrl khi thả: để lại một bản sao) · kéo tay cầm tròn để xoay (Shift = 15°, Alt khi thả: để lại một bản sao) · nhấp vào nó để có tâm xoay, rồi kéo tâm đến bất kỳ đâu · Ctrl+Shift+D: biến đổi lại',
    nodes: 'Kéo điểm, tay cầm hoặc đường viền · nhấp vào đường viền để thêm điểm (Alt+nhấp: đường cong) · kéo tay cầm nhỏ bên trong góc để bo tròn (Shift = bước 0,5 mm) · Delete để xóa · C góc/cong · phím mũi tên để dịch nhẹ · Alt = không bắt dính · Esc hoặc Enter khi xong',
  },
  cmd: {
    merge: 'Gộp vùng',
    remove: 'Bỏ vùng',
    roundCorners: 'Bo tròn góc',
    moveCopy: 'Di chuyển một bản sao',
    rotateCopy: 'Xoay một bản sao',
    again: 'Biến đổi lại',
  },
};
