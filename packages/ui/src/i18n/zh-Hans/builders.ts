// Simplified Chinese (beta, machine-translated) strings of builders/i18n.ts; same keys as buildersEn, terms in docs/i18n-glossary.md.
import type { buildersEn } from '../../builders/i18n';
import type { Localized } from '../en';

export const buildersZhHans: Localized<typeof buildersEn> = {
  pivot: '旋转中心：拖动可移动（会吸附到节点和中心） · 双击：回到正中',
  actions: {
    roundCorners: '圆角…',
    transformAgain: '再次变换',
    resetPivot: '旋转中心回到正中',
  },
  round: {
    title: '圆角',
    radius: '半径',
    radiusHint: '每个角只会在其两边允许的范围内变圆。',
    style: '角样式',
    round: '圆角',
    inverted: '内凹',
    chamfer: '倒角',
    count_other: '{{count}} 个尖角',
    none: '请先选择一个在直边之间有尖角的形状。',
  },
  hints: {
    shapeBuilder: '拖过多个区域，将它们合并为一个形状 · Alt+拖动可移除 · 单击一个区域，使其成为独立形状',
    shapeBuilderSelect: '选择两个或更多相互重叠的闭合形状（在此单击形状即可添加）',
    shapeBuilderMany: '形状太多，形状生成器无法处理：最多选择 12 个',
    select: '拖动可移动（松开时按 Ctrl：留下副本） · 拖动圆形控制柄可旋转（Shift = 15°，松开时按 Alt：留下副本） · 单击它显示旋转中心，再把中心拖到任意位置 · Ctrl+Shift+D：再次变换',
    nodes: '拖动节点、控制柄或轮廓 · 单击轮廓添加节点（Alt+单击：曲线） · 拖动角内侧的小控制柄可将其变圆（Shift = 0.5 mm 步进） · Delete 删除 · C 切换尖角/曲线 · 方向键微调 · Alt = 不吸附 · 完成后按 Esc 或 Enter',
  },
  cmd: {
    merge: '合并区域',
    remove: '移除区域',
    roundCorners: '圆角',
    moveCopy: '移动副本',
    rotateCopy: '旋转副本',
    again: '再次变换',
  },
};
