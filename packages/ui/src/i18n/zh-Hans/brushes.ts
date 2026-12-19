// Simplified Chinese (beta, machine-translated) strings of brushes/i18n.ts; same keys as brushesEn, terms in docs/i18n-glossary.md.
import type { brushesEn, brushHintsEn, brushToolsEn } from '../../brushes/i18n';
import type { Localized } from '../en';

export const brushToolsZhHans: Localized<typeof brushToolsEn> = {
  fillBrush: '填充画笔',
  smoothBrush: '平滑画笔',
  pathEraser: '路径橡皮擦',
  joinBrush: '连接画笔',
};

export const brushHintsZhHans: Localized<typeof brushHintsEn> = {
  fillBrush: '用当前绣线画出填充 · 碰到同一绣线的填充时，两者合为一个形状 · Alt+拖动：从这些填充中擦除 · [ / ] 调整大小',
  smoothBrush: '沿选中的线条或轮廓拖动，去掉该处的抖动 · 尖角保留 · 未选中时：处理画笔下的线条 · [ / ] 调整大小',
  pathEraser: '在选中的线条上拖动，剪掉该段（开口端保留） · 在填充上会切出一个缺口 · 未选中时：处理画笔下的内容 · [ / ] 调整大小',
  joinBrush: '从选中线条的一个开口端刷到另一个开口端，将它们连接 · 从一条线的一端刷到另一端，将其闭合 · [ / ] 调整大小',
};

export const brushesZhHans: Localized<typeof brushesEn> = {
  size: '大小',
  sizeHint: '画笔直径。[ 和 ] 缩小或放大。',
  strength: '强度',
  strengthHint: '去除多少抖动：数值越高，能抹平的凸起越大。',
  name: '画笔填充',
  nothing: '画笔下没有可修改的内容。请先选中一条线或轮廓，或从其上刷过。',
  noEnds: '请从一条线的开口端刷到另一个开口端。',
  noSmoother: '在此强度下，这部分已经足够平滑。提高强度可抹平更大的凸起。',
  cmd: {
    paint: '填充画笔',
    erase: '用填充画笔擦除',
    smooth: '平滑画笔',
    cut: '路径橡皮擦',
  },
};
