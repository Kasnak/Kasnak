// Traditional Chinese (beta, machine-translated) strings of draw/i18n.ts; same keys as drawEn, terms in docs/i18n-glossary.md.
import type { drawEn } from '../../draw/i18n';
import type { Localized } from '../en';

export const drawZhHant: Localized<typeof drawEn> = {
  snap: {
    anchor: '錨點',
    centre: '中心',
    intersection: '交點',
    onPath: '路徑上',
    align: '對齊',
  },
  actions: {
    smartGuides: '智慧參考線',
    pen: '鋼筆',
    addPoint: '新增節點',
    deletePoint: '刪除節點',
    convertPoint: '轉換節點',
  },
  flyout: {
    title: '鋼筆與節點工具',
    open: '更多鋼筆工具（長按、按右鍵或 →）',
  },
  hints: {
    pen: '按一下：尖角 · 按右鍵：曲線節點（自動） · 拖曳：平滑曲線 · Alt+拖曳：單一控制桿（尖角） · Shift = 0/45/90° · 按一下第一個節點可封閉 · 按一下所選線條的端點可連接 · 按 Enter 完成',
    addPoint: '按一下輪廓即可在該處新增節點（形狀不變）',
    deletePoint: '按一下節點即可移除（曲線會重新擬合以保持形狀）',
    convertPoint: '按一下節點：尖角 ↔ 平滑 · 拖曳節點：產生新的對稱控制桿 · 拖曳控制桿：只移動該控制桿（尖角）',
  },
  cmd: {
    join: '連接線條',
    close: '封閉線條',
  },
};
