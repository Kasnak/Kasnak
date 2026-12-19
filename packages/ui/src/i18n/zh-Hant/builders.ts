// Traditional Chinese (beta, machine-translated) strings of builders/i18n.ts; same keys as buildersEn, terms in docs/i18n-glossary.md.
import type { buildersEn } from '../../builders/i18n';
import type { Localized } from '../en';

export const buildersZhHant: Localized<typeof buildersEn> = {
  pivot: '旋轉中心：拖曳可移動（會貼齊節點與中心點） · 按兩下：回到中央',
  actions: {
    roundCorners: '圓角…',
    transformAgain: '再次變形',
    resetPivot: '旋轉中心回到中央',
  },
  round: {
    title: '圓角',
    radius: '半徑',
    radiusHint: '每個角只會在兩側邊長允許的範圍內變圓。',
    style: '角樣式',
    round: '圓角',
    inverted: '內凹',
    chamfer: '斜角',
    count_other: '{{count}} 個尖角',
    none: '請先選取一個在直邊之間有尖角的形狀。',
  },
  hints: {
    shapeBuilder: '拖曳劃過區域可合併成一個形狀 · Alt+拖曳可移除區域 · 按一下某個區域可讓它成為獨立的形狀',
    shapeBuilderSelect: '選取兩個以上互相重疊的封閉形狀（在此按一下形狀即可加入）',
    shapeBuilderMany: '形狀太多，形狀建立工具無法處理：最多選取 12 個',
    select: '拖曳可移動（放開時按 Ctrl：留下一份複本） · 拖曳圓形控制桿可旋轉（Shift = 15°，放開時按 Alt：留下一份複本） · 按一下它可設定旋轉中心，再將中心拖曳到任意位置 · Ctrl+Shift+D：再次變形',
    nodes: '拖曳節點、控制桿或輪廓 · 按一下輪廓可新增節點（Alt+按一下：曲線） · 拖曳角內側的小控制桿可將角變圓（Shift = 每次 0.5 mm） · Delete 刪除 · C 切換尖角／曲線 · 方向鍵微調 · Alt = 不貼齊 · 完成時按 Esc 或 Enter',
  },
  cmd: {
    merge: '合併區域',
    remove: '移除區域',
    roundCorners: '圓角',
    moveCopy: '移動複本',
    rotateCopy: '旋轉複本',
    again: '再次變形',
  },
};
