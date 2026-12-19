// Simplified Chinese (beta, machine-translated) strings of draw/i18n.ts; same keys as drawEn, terms in docs/i18n-glossary.md.
import type { drawEn } from '../../draw/i18n';
import type { Localized } from '../en';

export const drawZhHans: Localized<typeof drawEn> = {
  snap: {
    anchor: '节点',
    centre: '中心',
    intersection: '交点',
    onPath: '路径上',
    align: '对齐',
  },
  actions: {
    smartGuides: '智能参考线',
    pen: '钢笔',
    addPoint: '添加节点',
    deletePoint: '删除节点',
    convertPoint: '转换节点',
  },
  flyout: {
    title: '钢笔和节点工具',
    open: '更多钢笔工具（长按、右键或 →）',
  },
  hints: {
    pen: '单击：尖角 · 右键：曲线节点（自动） · 拖动：平滑曲线 · Alt+拖动：单个控制柄（尖角） · Shift = 0/45/90° · 单击第一个节点可闭合 · 单击选中线条的端点可连接 · 按 Enter 完成',
    addPoint: '单击轮廓，在该处添加节点（形状不变）',
    deletePoint: '单击节点将其删除（曲线会重新拟合以保持形状）',
    convertPoint: '单击节点：尖角 ↔ 平滑 · 拖动节点：生成新的对称控制柄 · 拖动控制柄：单独移动它（尖角）',
  },
  cmd: {
    join: '连接线条',
    close: '闭合线条',
  },
};
