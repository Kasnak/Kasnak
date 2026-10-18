// ui-production (K3) commands for the registry (app/actions.ts): menus, command palette, custom
// shortcuts (CU-03) and the quick strip (CU-05) all see them. Every document change is one undo step.

import {
  ArrowLeftRight,
  BookMarked,
  FileClock,
  FileOutput,
  Layers3,
  Package,
  Palette,
  PenTool,
  Printer,
  Repeat2,
  ScissorsLineDashed,
  Shuffle,
  SlidersHorizontal,
  Sparkles,
  SplitSquareHorizontal,
  Table2,
  Wand2,
} from 'lucide-react';
import type { Action } from '../app/actions';
import type { Controller } from '../store/controller';
import type { AppState } from '../store/store';
import { selectedObjects } from '../store/store';
import { aiImproveAvailable, askAiImprove, canImproveLast } from './aiImprove';
import { addToStash } from './charts';
import { activeColorway, addColorway, colorways, setActiveColorway, viewPalette } from './colorways';
import { canReverse, reverseSelection } from './direction';
import { exportRememberedSet } from './exports';
import { needleCount } from './needles';
import { canUseAsDefault, storeAsDefault } from './newDefaults';
import { shuffleColours, splitSlot, usedSlots } from './palette';
import { vectorAvailable } from './vector';

const hasObjects = (s: AppState) => (s.design?.objects.length ?? 0) > 0;

/** Objects of the selection that share their thread with unselected objects (they can get their own slot). */
function splittable(s: AppState): { slot: number; ids: string[] } | null {
  const d = s.design;
  if (!d || !s.selection.length) return null;
  const sel = selectedObjects(s);
  const slots = [...new Set(sel.map((o) => o.thread))];
  if (slots.length !== 1) return null;
  const slot = slots[0];
  const others = d.objects.filter((o) => o.thread === slot && !s.selection.includes(o.id));
  return others.length ? { slot, ids: sel.map((o) => o.id) } : null;
}

/** Next / previous colourway in the order main → 1 → 2 → … → main. */
export function cycleColorway(c: Controller, dir: 1 | -1): void {
  const s = c.store.getState();
  const n = colorways(s.design).length;
  if (!n) return;
  const cur = s.productionDoc.colorway === null ? -1 : s.productionDoc.colorway;
  let next = cur + dir;
  if (next >= n) next = -1;
  if (next < -1) next = n - 1;
  setActiveColorway(c, next < 0 ? null : next);
}

export function suggestPalette(c: Controller): void {
  c.store.setState({ aiOpen: true });
  const s = c.store.getState();
  const used = usedSlots(s.design!).map((i) => viewPalette(s)[i]);
  const list = used.map((t) => `${t.name}${t.code ? ` (${t.brand ?? ''} ${t.code})` : ''} ${t.color}`).join(', ');
  const chart = s.charts.find((ch) => ch.id === s.design?.settings.thread_chart);
  void c.sendAi(c.t('prod.shuffle.aiPrompt', { threads: list, chart: chart?.name ?? c.t('palette.noChart') }));
}

export function createProductionActions(c: Controller): Action[] {
  const open = (view: Parameters<Controller['openDialog']>[0]) => () => c.openDialog(view);
  return [
    // ----- output -----
    { id: 'file.report', group: 'file', label: 'prod.actions.report', icon: Printer, keys: ['mod+p'], enabled: hasObjects, run: open({ kind: 'production', view: { id: 'report' } }) },
    { id: 'file.exportSet', group: 'file', label: 'prod.actions.exportSet', icon: Package, enabled: hasObjects, run: () => void exportRememberedSet(c) },
    {
      id: 'file.exportVector',
      group: 'file',
      label: 'prod.actions.exportVector',
      icon: PenTool,
      available: vectorAvailable(c),
      enabled: hasObjects,
      run: open({ kind: 'production', view: { id: 'vector' } }),
    },
    { id: 'file.exportHistory', group: 'file', label: 'prod.actions.history', icon: FileClock, run: open({ kind: 'production', view: { id: 'history' } }) },
    { id: 'file.shoppingList', group: 'file', label: 'prod.actions.shopping', icon: Table2, enabled: hasObjects, run: open({ kind: 'production', view: { id: 'shopping' } }) },
    // ----- colourways (CO-08) -----
    { id: 'view.colorway.next', group: 'view', label: 'prod.actions.nextColorway', icon: Layers3, keys: ['shift+c'], enabled: (s) => colorways(s.design).length > 0, run: () => cycleColorway(c, 1) },
    { id: 'view.colorway.prev', group: 'view', label: 'prod.actions.prevColorway', icon: Layers3, enabled: (s) => colorways(s.design).length > 0, run: () => cycleColorway(c, -1) },
    { id: 'view.colorway.main', group: 'view', label: 'prod.actions.mainColorway', icon: Palette, enabled: (s) => !!activeColorway(s), run: () => setActiveColorway(c, null) },
    { id: 'edit.addColorway', group: 'edit', label: 'prod.actions.addColorway', icon: Layers3, enabled: (s) => !!s.design, run: () => void addColorway(c, c.store.getState().productionDoc.colorway) },
    // ----- threads (CO-05, CO-06, CO-10, CO-11, CO-14) -----
    { id: 'edit.shuffleColours', group: 'edit', label: 'prod.actions.shuffle', icon: Shuffle, enabled: (s) => !!s.design && usedSlots(s.design).length > 1, run: () => void shuffleColours(c) },
    { id: 'edit.suggestPalette', group: 'edit', label: 'prod.actions.suggestPalette', icon: Sparkles, available: !!c.engine.ai, enabled: hasObjects, run: () => suggestPalette(c) },
    {
      id: 'edit.splitThread',
      group: 'edit',
      label: 'prod.actions.splitThread',
      icon: SplitSquareHorizontal,
      enabled: (s) => !!splittable(s),
      run: () => {
        const sp = splittable(c.store.getState());
        if (sp) void splitSlot(c, sp.slot, sp.ids);
      },
    },
    { id: 'edit.needleMap', group: 'edit', label: 'prod.actions.needles', icon: SlidersHorizontal, enabled: (s) => hasObjects(s) && needleCount(s) > 1, run: open({ kind: 'production', view: { id: 'needles' } }) },
    { id: 'edit.threadCharts', group: 'edit', label: 'prod.actions.charts', icon: BookMarked, run: open({ kind: 'production', view: { id: 'charts', tab: 'mine' } }) },
    { id: 'edit.convertCharts', group: 'edit', label: 'prod.actions.convert', icon: ArrowLeftRight, run: open({ kind: 'production', view: { id: 'charts', tab: 'convert' } }) },
    {
      id: 'edit.addToStash',
      group: 'edit',
      label: 'prod.actions.addToStash',
      icon: BookMarked,
      enabled: hasObjects,
      run: () => {
        const s = c.store.getState();
        const added = addToStash(c, usedSlots(s.design!).map((i) => viewPalette(s)[i]));
        c.toast('success', c.t('prod.charts.addedToStash', { count: added }));
      },
    },
    // ----- objects (SQ-13, CU-08, AD-10) -----
    { id: 'edit.reverseDirection', group: 'edit', label: 'prod.actions.reverse', icon: Repeat2, keys: ['shift+r'], enabled: (s) => canReverse(selectedObjects(s)), run: () => void reverseSelection(c) },
    {
      id: 'edit.useAsDefault',
      group: 'edit',
      label: 'prod.actions.useAsDefault',
      icon: FileOutput,
      enabled: (s) => s.selection.length === 1 && canUseAsDefault(selectedObjects(s)[0]),
      run: () => void storeAsDefault(c),
    },
    { id: 'edit.aiImprove', group: 'edit', label: 'prod.actions.aiImprove', icon: Wand2, available: !!c.engine.ai, enabled: () => aiImproveAvailable(c) && canImproveLast(c), run: () => void askAiImprove(c) },
    { id: 'file.cutFiles', group: 'file', label: 'prod.actions.cutFiles', icon: ScissorsLineDashed, available: vectorAvailable(c), enabled: (s) => !!s.design?.objects.some((o) => o.stitch.type === 'applique'), run: open({ kind: 'production', view: { id: 'vector', content: 'applique_pieces' } }) },
  ];
}
