// Vietnamese (beta, machine-translated) strings of brushes/i18n.ts; same keys as brushesEn, terms in docs/i18n-glossary.md.
import type { brushesEn, brushHintsEn, brushToolsEn } from '../../brushes/i18n';
import type { Localized } from '../en';

export const brushToolsVi: Localized<typeof brushToolsEn> = {
  fillBrush: 'Cọ lấp nền',
  smoothBrush: 'Cọ làm mượt',
  pathEraser: 'Tẩy đường',
  joinBrush: 'Cọ nối',
};

export const brushHintsVi: Localized<typeof brushHintsEn> = {
  fillBrush: 'Tô lấp nền bằng chỉ đang chọn · chỗ chạm vào vùng lấp nền cùng chỉ, cả hai thành một hình · Alt+kéo: xóa khỏi các vùng lấp nền đó · [ / ] đổi kích thước',
  smoothBrush: 'Kéo dọc một đường hoặc đường viền đã chọn để làm hết gợn ở đoạn đó · góc nhọn được giữ · không chọn gì: các đường dưới cọ · [ / ] đổi kích thước',
  pathEraser: 'Kéo ngang qua một đường đã chọn để cắt bỏ đoạn đó (đầu hở được giữ) · trên vùng lấp nền sẽ khoét một khấc · không chọn gì: phần dưới cọ · [ / ] đổi kích thước',
  joinBrush: 'Quét cọ từ một đầu hở của các đường đã chọn sang đầu hở khác để nối chúng · từ đầu này sang đầu kia của một đường để khép kín nó · [ / ] đổi kích thước',
};

export const brushesVi: Localized<typeof brushesEn> = {
  size: 'Kích thước',
  sizeHint: 'Đường kính cọ. [ và ] làm cọ nhỏ hơn hoặc lớn hơn.',
  strength: 'Độ mạnh',
  strengthHint: 'Mức làm hết gợn: giá trị càng cao càng làm mượt các chỗ gồ lớn hơn.',
  name: 'Vùng lấp nền tô cọ',
  nothing: 'Không có gì dưới cọ để thay đổi. Hãy chọn một đường hoặc đường viền trước, hoặc quét cọ qua nó.',
  noEnds: 'Quét cọ từ một đầu hở của đường sang đầu hở khác.',
  noSmoother: 'Đoạn này đã mượt nhất có thể với độ mạnh này. Tăng độ mạnh để làm mượt các chỗ gồ lớn hơn.',
  cmd: {
    paint: 'Cọ lấp nền',
    erase: 'Xóa bằng cọ lấp nền',
    smooth: 'Cọ làm mượt',
    cut: 'Tẩy đường',
  },
};
