// ui-arrange (K1): the arrange / grouping / shaping / selection commands as registry actions
// (menus, command palette, context menu, shortcuts). `createActions` appends these.

import {
  ArrowDownToLine,
  ArrowUpToLine,
  BringToFront,
  Brush,
  ChevronsDown,
  ChevronsUp,
  CircleDashed,
  ClipboardCopy,
  Combine,
  Equal,
  Expand,
  EyeOff,
  Eye,
  Grid2x2,
  Group,
  ImageDown,
  Layers,
  LockOpen,
  MousePointerClick,
  MoveHorizontal,
  MoveVertical,
  PaintBucket,
  Palette,
  Repeat,
  RotateCw,
  SendToBack,
  Spline,
  Split,
  SquaresIntersect,
  SquaresSubtract,
  SquaresUnite,
  Ungroup,
  Unlink,
  WandSparkles,
  Donut,
} from 'lucide-react';
import type { Action } from '../app/actions';
import type { Controller } from '../store/controller';
import type { AppState } from '../store/store';
import type { ArrangePanel } from './state';
import { canGroup, canUngroup, groupSelection, ungroupSelection } from './groups';
import { applyClickOrder, cancelClickOrder, moveSelection, startClickOrder } from './order';
import {
  copyStitchSettings,
  hideUnselected,
  makeSameSize,
  pasteStitchSettings,
  selectSame,
  showAll,
  unlockAll,
  walkSelection,
} from './selection';
import {
  addKnockdown,
  breakApartSelection,
  canBreakApart,
  canClosePath,
  canCombine,
  canEditHoles,
  canMerge,
  canSimplify,
  closePaths,
  combineSelection,
  intersectSelection,
  removeHoles,
  subtractSelection,
  weldSelection,
} from './shaping';
import { clearColorSolo, removeUnusedThreads, toggleColorSolo, toggleHideUnused, unusedThreads } from './threads';
import { fitsOnlyRotated, rotateToFit } from './hoop';
import { pasteImageFromClipboard } from './clipboardImage';

const hasSel = (s: AppState) => s.selection.length > 0;
const hasObjects = (s: AppState) => (s.design?.objects.length ?? 0) > 0;
const twoOrMore = (s: AppState) => s.selection.length > 1;

/** Open one of the floating shaping panels (live preview, Apply / Cancel). */
export function openPanel(c: Controller, panel: ArrangePanel): void {
  c.store.setState({ arrangeUi: { ...c.store.getState().arrangeUi, panel } });
}

export function closePanel(c: Controller): void {
  if (c.store.getState().arrangeUi.panel) c.store.setState({ arrangeUi: { ...c.store.getState().arrangeUi, panel: null } });
}

function panelFor(c: Controller, kind: 'offset' | 'divide' | 'stepRepeat' | 'simplify' | 'fillHole'): void {
  const s = c.store.getState();
  const sel = s.selection;
  if (!sel.length) return;
  if (kind === 'simplify' || kind === 'fillHole') {
    const id = s.design?.objects.find((o) => sel.includes(o.id) && o.shape.type === 'path')?.id;
    if (id) openPanel(c, { kind, id });
  } else openPanel(c, { kind, ids: [...sel] });
}

/** Thread of the (last) selected object. */
const selectedThread = (s: AppState): number | null => {
  const id = s.selection[s.selection.length - 1];
  return s.design?.objects.find((o) => o.id === id)?.thread ?? null;
};

export function createArrangeActions(c: Controller): Action[] {
  const geo = !!c.engine.geometry;
  return [
    // ----- groups (AR-08) -----
    { id: 'arrange.group', group: 'arrange', label: 'arr.actions.group', icon: Group, keys: ['mod+g'], enabled: canGroup, run: () => void groupSelection(c) },
    { id: 'arrange.ungroup', group: 'arrange', label: 'arr.actions.ungroup', icon: Ungroup, keys: ['mod+shift+g'], enabled: canUngroup, run: () => void ungroupSelection(c) },
    // ----- sewing order (SQ-02) -----
    { id: 'arrange.orderForward', group: 'arrange', label: 'arr.actions.orderForward', icon: ChevronsDown, keys: ['mod+]'], enabled: hasSel, run: () => void moveSelection(c, 'forward') },
    { id: 'arrange.orderBackward', group: 'arrange', label: 'arr.actions.orderBackward', icon: ChevronsUp, keys: ['mod+['], enabled: hasSel, run: () => void moveSelection(c, 'backward') },
    { id: 'arrange.orderEnd', group: 'arrange', label: 'arr.actions.orderEnd', icon: BringToFront, keys: ['mod+shift+]', 'mod+}'], enabled: hasSel, run: () => void moveSelection(c, 'end') },
    { id: 'arrange.orderStart', group: 'arrange', label: 'arr.actions.orderStart', icon: SendToBack, keys: ['mod+shift+[', 'mod+{'], enabled: hasSel, run: () => void moveSelection(c, 'start') },
    { id: 'arrange.blockForward', group: 'edit', label: 'arr.actions.blockForward', icon: ArrowDownToLine, keys: ['mod+alt+]'], enabled: hasSel, run: () => void moveSelection(c, 'forward', true) },
    { id: 'arrange.blockBackward', group: 'edit', label: 'arr.actions.blockBackward', icon: ArrowUpToLine, keys: ['mod+alt+['], enabled: hasSel, run: () => void moveSelection(c, 'backward', true) },
    { id: 'arrange.blockEnd', group: 'edit', label: 'arr.actions.blockEnd', keys: ['mod+alt+shift+]', 'mod+alt+}'], enabled: hasSel, run: () => void moveSelection(c, 'end', true) },
    { id: 'arrange.blockStart', group: 'edit', label: 'arr.actions.blockStart', keys: ['mod+alt+shift+[', 'mod+alt+{'], enabled: hasSel, run: () => void moveSelection(c, 'start', true) },
    {
      id: 'arrange.clickOrder',
      group: 'arrange',
      label: 'arr.actions.clickOrder',
      icon: MousePointerClick,
      enabled: (s) => (s.design?.objects.length ?? 0) > 1,
      dynamicLabel: (s) => c.t(s.arrangeDoc.clickOrder ? 'arr.actions.clickOrderApply' : 'arr.actions.clickOrder'),
      run: () => (c.store.getState().arrangeDoc.clickOrder ? void applyClickOrder(c) : startClickOrder(c)),
    },
    { id: 'arrange.clickOrderCancel', group: 'arrange', label: 'arr.actions.clickOrderCancel', enabled: (s) => !!s.arrangeDoc.clickOrder, run: () => cancelClickOrder(c) },
    // ----- make same size (AR-02) -----
    { id: 'arrange.sameWidth', group: 'arrange', label: 'arr.actions.sameWidth', icon: MoveHorizontal, enabled: twoOrMore, run: () => void makeSameSize(c, 'width') },
    { id: 'arrange.sameHeight', group: 'arrange', label: 'arr.actions.sameHeight', icon: MoveVertical, enabled: twoOrMore, run: () => void makeSameSize(c, 'height') },
    { id: 'arrange.sameSize', group: 'arrange', label: 'arr.actions.sameSize', icon: Expand, enabled: twoOrMore, run: () => void makeSameSize(c, 'size') },
    // ----- hoop (HO-04) -----
    { id: 'arrange.rotateToFit', group: 'arrange', label: 'arr.actions.rotateToFit', icon: RotateCw, enabled: fitsOnlyRotated, run: () => void rotateToFit(c) },
    // ----- shaping -----
    { id: 'shape.weld', group: 'shape', label: 'arr.actions.weld', icon: SquaresUnite, keys: ['mod+alt+u'], available: geo, enabled: canMerge, run: () => void weldSelection(c) },
    { id: 'shape.subtract', group: 'shape', label: 'arr.actions.subtract', icon: SquaresSubtract, keys: ['mod+alt+-'], available: geo, enabled: canMerge, run: () => void subtractSelection(c, 'front') },
    { id: 'shape.subtractBack', group: 'shape', label: 'arr.actions.subtractBack', available: geo, enabled: canMerge, run: () => void subtractSelection(c, 'back') },
    { id: 'shape.intersect', group: 'shape', label: 'arr.actions.intersect', icon: SquaresIntersect, keys: ['mod+alt+i'], available: geo, enabled: canMerge, run: () => void intersectSelection(c) },
    { id: 'shape.divide', group: 'shape', label: 'arr.actions.divide', icon: Split, keys: ['mod+alt+d'], available: geo, enabled: canMerge, run: () => panelFor(c, 'divide') },
    { id: 'shape.combine', group: 'shape', label: 'arr.actions.combine', icon: Combine, keys: ['mod+alt+j'], enabled: canCombine, run: () => void combineSelection(c) },
    { id: 'shape.breakApart', group: 'shape', label: 'arr.actions.breakApart', icon: Unlink, keys: ['mod+alt+k'], available: geo, enabled: canBreakApart, run: () => void breakApartSelection(c) },
    { id: 'shape.outline', group: 'shape', label: 'arr.actions.outline', icon: CircleDashed, keys: ['mod+alt+o'], available: geo, enabled: hasSel, run: () => panelFor(c, 'offset') },
    { id: 'shape.closeStraight', group: 'shape', label: 'arr.actions.closeStraight', icon: Spline, enabled: canClosePath, run: () => void closePaths(c, false) },
    { id: 'shape.closeSmooth', group: 'shape', label: 'arr.actions.closeSmooth', enabled: canClosePath, run: () => void closePaths(c, true) },
    { id: 'shape.simplify', group: 'shape', label: 'arr.actions.simplify', icon: WandSparkles, available: geo, enabled: canSimplify, run: () => panelFor(c, 'simplify') },
    { id: 'shape.removeHoles', group: 'shape', label: 'arr.actions.removeHoles', icon: Donut, enabled: canEditHoles, run: () => void removeHoles(c) },
    { id: 'shape.fillHoles', group: 'shape', label: 'arr.actions.fillHoles', icon: PaintBucket, enabled: canEditHoles, run: () => panelFor(c, 'fillHole') },
    { id: 'shape.knockdown', group: 'shape', label: 'arr.actions.knockdown', icon: Grid2x2, available: geo, enabled: hasObjects, run: () => void addKnockdown(c) },
    // ----- selection (SE-03, SE-05, SE-10) -----
    { id: 'edit.selectSameThread', group: 'edit', label: 'arr.actions.selectSameThread', icon: Palette, enabled: hasSel, run: () => selectSame(c, 'thread') },
    { id: 'edit.selectSameStitch', group: 'edit', label: 'arr.actions.selectSameStitch', icon: Layers, enabled: hasSel, run: () => selectSame(c, 'stitch') },
    { id: 'edit.selectSameSize', group: 'edit', label: 'arr.actions.selectSameSize', icon: Equal, enabled: hasSel, run: () => selectSame(c, 'size') },
    // Tab / Shift+Tab on the canvas (ArrangeHost): not registry keys, so Tab keeps moving focus elsewhere.
    { id: 'edit.selectNext', group: 'edit', label: 'arr.actions.selectNext', enabled: hasObjects, run: () => void walkSelection(c, 1) },
    { id: 'edit.selectPrevious', group: 'edit', label: 'arr.actions.selectPrevious', enabled: hasObjects, run: () => void walkSelection(c, -1) },
    { id: 'edit.extendNext', group: 'edit', label: 'arr.actions.extendNext', enabled: hasSel, run: () => void walkSelection(c, 1, true) },
    { id: 'edit.extendPrevious', group: 'edit', label: 'arr.actions.extendPrevious', enabled: hasSel, run: () => void walkSelection(c, -1, true) },
    { id: 'edit.showAll', group: 'edit', label: 'arr.actions.showAll', icon: Eye, enabled: (s) => !!s.design?.objects.some((o) => !o.visible), run: () => void showAll(c) },
    { id: 'edit.unlockAll', group: 'edit', label: 'arr.actions.unlockAll', icon: LockOpen, enabled: (s) => !!s.design?.objects.some((o) => o.locked), run: () => void unlockAll(c) },
    { id: 'edit.hideUnselected', group: 'edit', label: 'arr.actions.hideUnselected', icon: EyeOff, enabled: hasSel, run: () => void hideUnselected(c) },
    // ----- stitch settings (SE-13) -----
    { id: 'edit.copySettings', group: 'edit', label: 'arr.actions.copySettings', icon: ClipboardCopy, keys: ['mod+alt+c'], enabled: hasSel, run: () => void copyStitchSettings(c) },
    { id: 'edit.pasteSettings', group: 'edit', label: 'arr.actions.pasteSettings', icon: Brush, keys: ['mod+alt+v'], enabled: (s) => hasSel(s) && !!s.arrangeUi.stitchClipboard, run: () => void pasteStitchSettings(c) },
    // ----- duplicate / step and repeat (SE-08), paste image (IO-10) -----
    { id: 'edit.stepRepeat', group: 'edit', label: 'arr.actions.stepRepeat', icon: Repeat, keys: ['mod+alt+r'], enabled: hasSel, run: () => panelFor(c, 'stepRepeat') },
    { id: 'edit.pasteImage', group: 'edit', label: 'arr.actions.pasteImage', icon: ImageDown, available: c.backdropSupported || c.engine.features.autoDigitize, run: () => void pasteImageFromClipboard(c) },
    // ----- threads (CO-09, CV-11) -----
    { id: 'edit.removeUnusedThreads', group: 'edit', label: 'arr.actions.removeUnusedThreads', icon: Palette, enabled: (s) => unusedThreads(s.design).length > 0, run: () => void removeUnusedThreads(c) },
    {
      id: 'view.hideUnusedThreads',
      group: 'view',
      label: 'arr.actions.hideUnusedThreads',
      dynamicLabel: (s) => c.t(s.arrangeUi.hideUnusedThreads ? 'arr.actions.showUnusedThreads' : 'arr.actions.hideUnusedThreads'),
      run: () => toggleHideUnused(c),
    },
    {
      id: 'view.soloThread',
      group: 'view',
      label: 'arr.actions.soloThread',
      enabled: (s) => selectedThread(s) !== null,
      run: () => {
        const th = selectedThread(c.store.getState());
        if (th !== null) toggleColorSolo(c, th);
      },
    },
    { id: 'view.soloOff', group: 'view', label: 'arr.actions.soloOff', enabled: (s) => !!s.arrangeDoc.colorSolo, run: () => clearColorSolo(c) },
  ];
}

