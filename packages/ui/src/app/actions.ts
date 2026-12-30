// Action registry: one place for every user command. Menus, the command palette and keyboard
// shortcuts all read from here, so labels, shortcuts and enabled-state stay consistent.

import type { LucideIcon } from 'lucide-react';
import {
  AlignCenterHorizontal,
  AlignCenterVertical,
  AlignEndHorizontal,
  AlignEndVertical,
  AlignStartHorizontal,
  AlignStartVertical,
  ClipboardPaste,
  Copy,
  CopyPlus,
  Download,
  FilePlus,
  FolderOpen,
  Grid3x3,
  Hand,
  ImagePlus,
  Import,
  Keyboard,
  ListOrdered,
  Maximize,
  MousePointer2,
  PenTool,
  Pencil,
  Play,
  Redo2,
  Ruler,
  Save,
  Scissors,
  Settings,
  Sparkles,
  Spline,
  Square,
  Circle,
  Hexagon,
  Star,
  Trash2,
  Type,
  Undo2,
  ZoomIn,
  ZoomOut,
  Image,
  Waypoints,
  Command as CommandIcon,
  AlignHorizontalDistributeCenter,
  AlignVerticalDistributeCenter,
  Slash,
  Route,
  SquareDashed,
  Ribbon,
  Donut,
  Crosshair,
  Sticker,
  SquarePlus,
  X,
  Pipette,
  ImageUp,
  ScanEye,
  Shirt,
  Lasso,
  Activity,
} from 'lucide-react';
import { FINISH_TOOLS, type Controller } from '../store/controller';
import { choosePenTool } from '../draw/penMode';
import type { AppState, ToolId } from '../store/store';
import { alignSelection, distributeSelection } from './arrange';
import { displayLabel } from './labels';
import { canAddBorder, canAddHole } from '../lib/objects';
import { reshapeKind } from '../tools/reshapeTool';
// ui-canvas (K1)
import { CircleDot, CreditCard, FlipHorizontal2, Frame, History, Magnet, MoveDiagonal, Pipette as EyedropperIcon, Slice, SquareDashedMousePointer } from 'lucide-react';
import { addCentreGuides, clearGuides } from '../tools/guides';
import { setSnapPrefs } from '../tools/snap';
import { previousView, zoomToHoop } from '../canvas/viewHistory';
// ui-arrange (K1)
import { createArrangeActions } from '../arrange/actions';
// ui-shell (K1/K2)
import { createShellActions } from '../shell/actions';
// ui-panels (K1/K2)
import { createPanelActions } from '../components/panels/actions';
// ui-library (K3)
import { createLibraryActions } from '../library/actions';
// ui-production (K3)
import { createProductionActions } from '../production/actions';
// ui-hooping (K5)
import { createHoopingActions } from '../hooping/actions';
// ui-lettering (K4)
import { CaseSensitive, Rainbow } from 'lucide-react';
import { createLetteringActions, extendBreakApart } from '../lettering/actions';
// ui-decor (K5)
import { Stamp as StampIcon, Waypoints as GuideIcon, Spline as SplitIcon } from 'lucide-react';
import { createDecorActions } from '../decor/actions';
// ui-elements (K4): element library, add frame, monogram designer, save as element, elements on keys
import { createElementsActions } from '../elements/actions';
// ui-fixes (owner report 2026-10-26): hide / show the properties panel and the function panel
import { createFunctionActions } from '../functions/actions';
import { openAutoDigitize } from '../components/panels/AutoDigitizePanel'; // ui-fn (arrange/digitize)
import { Info } from 'lucide-react'; // ui-fn (arrange/digitize), D-65: About
import { RefreshCw } from 'lucide-react'; // D-68: Check for updates
import { checkForUpdates } from './updates';
// wave Z (D-66): go through the issues, quicker to sew, test swatches
import { createIssueActions } from '../issues/actions';
import { createDrawActions } from '../draw/actions';
import { BRUSH_ICONS, createBrushActions } from '../brushes/actions';
// shaping builders: shape builder, round corners, transform again, rotation centre
import { createBuilderActions, SHAPE_BUILDER_ICON } from '../builders/actions';
import { Bug } from 'lucide-react'; // MA-15: Report a problem
import { openReportPanel } from '../crash';
import { createColumnsActions } from '../columns/actions'; // MA-16
import { convertAction } from '../convert/ConvertPanel'; // D-118
import { GraduationCap } from 'lucide-react'; // D-119: beginner lessons
import { openLessons } from '../lessons/state';
// canvas comments (pins)
import { MapPinPlus } from 'lucide-react';
import { createCommentActions } from '../comments/actions';

/** ui-arrange (K1): 'shape' = shaping commands (weld, subtract, outline…; menu.shape). */
export type ActionGroup = 'file' | 'edit' | 'arrange' | 'shape' | 'view' | 'tools' | 'help';

export interface Action {
  id: string;
  group: ActionGroup;
  /** i18n key */
  label: string;
  icon?: LucideIcon;
  /** Key combos: 'mod+z', 'mod+shift+z', 'delete', 'v', '+'. First one is shown. */
  keys?: string[];
  run: () => void;
  enabled?: (s: AppState) => boolean;
  /** false = hidden in this edition. */
  available?: boolean;
  /** Dynamic label (e.g. "Undo Move"); returns translated text. */
  dynamicLabel?: (s: AppState) => string;
}

const hasSel = (s: AppState) => s.selection.length > 0;
const hasObjects = (s: AppState) => (s.design?.objects.length ?? 0) > 0;

export const TOOL_ICONS: Record<ToolId, LucideIcon> = {
  select: MousePointer2,
  hand: Hand,
  rect: Square,
  ellipse: Circle,
  polygon: Hexagon,
  star: Star,
  line: Slash,
  pen: PenTool,
  freehand: Pencil,
  satin: Route,
  text: Type,
  nodes: Waypoints,
  measure: Ruler,
  column: Ribbon,
  hole: Donut,
  manual: Crosshair,
  applique: Sticker,
  region: Pipette,
  closedShape: Lasso,
  openShape: Activity,
  // ui-canvas (K1)
  ring: CircleDot,
  knife: Slice,
  eyedropper: EyedropperIcon,
  angleLines: MoveDiagonal,
  mirror: FlipHorizontal2,
  // ui-lettering (K4)
  letters: CaseSensitive,
  envelope: Rainbow,
  // ui-decor (K5)
  guideCurves: GuideIcon,
  splitLines: SplitIcon,
  stamp: StampIcon,
  ...BRUSH_ICONS,
  shapeBuilder: SHAPE_BUILDER_ICON, // shaping builders
  // canvas comments
  comment: MapPinPlus,
};

export function createActions(c: Controller): Action[] {
  const f = c.engine.features;
  const t = c.t;
  const tabs = tabCombos(c.engine.platform === 'web');
  const tool = (id: ToolId, key?: string): Action => ({
    id: `tool.${id}`,
    group: 'tools',
    label: `tools.${id}`,
    icon: TOOL_ICONS[id],
    keys: key ? [key] : undefined,
    run: () => c.setTool(id),
  });
  const list: Action[] = [
    // file
    { id: 'file.new', group: 'file', label: 'menu.new', icon: FilePlus, keys: ['mod+n'], run: () => void c.newDocument() },
    { id: 'file.newTab', group: 'file', label: 'menu.newTab', icon: SquarePlus, keys: [tabs.newTab], available: c.tabsSupported, run: () => void c.newTab() },
    { id: 'file.open', group: 'file', label: 'menu.open', icon: FolderOpen, keys: ['mod+o'], run: () => void c.open() },
    { id: 'file.import', group: 'file', label: 'menu.import', icon: Import, keys: ['mod+i'], run: () => void c.importFile() },
    {
      id: 'file.importImage',
      group: 'file',
      label: 'menu.importImage',
      icon: ImagePlus,
      available: f.autoDigitize,
      run: () => openAutoDigitize(c), // ui-fn (arrange/digitize): the function panel
    },
    {
      id: 'file.addBackdrop',
      group: 'file',
      label: 'menu.addBackdrop',
      icon: ImageUp,
      available: c.backdropSupported,
      run: () => void c.addBackdropFile(),
    },
    { id: 'file.save', group: 'file', label: 'menu.save', icon: Save, keys: ['mod+s'], run: () => void c.save() },
    { id: 'file.saveAs', group: 'file', label: 'menu.saveAs', keys: ['mod+shift+s'], run: () => void c.saveAs() },
    { id: 'file.closeTab', group: 'file', label: 'menu.closeTab', icon: X, keys: [tabs.close], available: c.tabsSupported, run: () => void c.closeTab() },
    {
      id: 'file.export',
      group: 'file',
      label: 'menu.export',
      icon: Download,
      keys: ['mod+e'],
      enabled: hasObjects,
      run: () => c.openDialog({ kind: 'export' }),
    },
    {
      id: 'file.exportPng',
      group: 'file',
      label: 'menu.exportPng',
      icon: Image,
      keys: ['mod+shift+e'],
      enabled: hasObjects,
      run: () => c.openDialog({ kind: 'exportPng' }),
    },
    // edit
    {
      id: 'edit.undo',
      group: 'edit',
      label: 'menu.undo',
      icon: Undo2,
      keys: ['mod+z'],
      enabled: (s) => s.doc.canUndo || (!!s.toolPreview && FINISH_TOOLS.has(s.tool)),
      dynamicLabel: (s) => (s.doc.undoLabel ? t('menu.undoX', { label: displayLabel(t, s.doc.undoLabel) }) : t('menu.undo')),
      run: () => c.undoStep(),
    },
    {
      id: 'edit.redo',
      group: 'edit',
      label: 'menu.redo',
      icon: Redo2,
      keys: ['mod+y', 'mod+shift+z'],
      enabled: (s) => s.doc.canRedo,
      dynamicLabel: (s) => (s.doc.redoLabel ? t('menu.redoX', { label: displayLabel(t, s.doc.redoLabel) }) : t('menu.redo')),
      run: () => void c.redo(),
    },
    { id: 'edit.cut', group: 'edit', label: 'menu.cut', icon: Scissors, keys: ['mod+x'], enabled: hasSel, run: () => c.copy(true) },
    { id: 'edit.copy', group: 'edit', label: 'menu.copy', icon: Copy, keys: ['mod+c'], enabled: hasSel, run: () => c.copy() },
    // Paste may come from another Kasnak window (system clipboard), so it stays enabled.
    { id: 'edit.paste', group: 'edit', label: 'menu.paste', icon: ClipboardPaste, keys: ['mod+v'], run: () => void c.paste('auto') },
    { id: 'edit.pasteInPlace', group: 'edit', label: 'menu.pasteInPlace', keys: ['mod+shift+v'], run: () => void c.paste('inPlace') },
    {
      id: 'edit.duplicate',
      group: 'edit',
      label: 'menu.duplicate',
      icon: CopyPlus,
      keys: ['mod+d'],
      enabled: hasSel,
      run: () => void c.duplicateSelection(),
    },
    {
      id: 'edit.delete',
      group: 'edit',
      label: 'menu.delete',
      icon: Trash2,
      keys: ['delete', 'backspace'],
      enabled: hasSel,
      run: () => void c.deleteSelection(),
    },
    {
      id: 'edit.addBorder',
      group: 'edit',
      label: 'menu.addBorder',
      icon: SquareDashed,
      enabled: (s) => !!s.design?.objects.some((o) => s.selection.includes(o.id) && canAddBorder(o)),
      run: () => void c.addSatinBorder(),
    },
    {
      id: 'edit.addHole',
      group: 'edit',
      label: 'menu.addHole',
      icon: Donut,
      enabled: (s) => s.selection.length === 1 && !!s.design?.objects.some((o) => o.id === s.selection[0] && canAddHole(o)),
      run: () => c.setTool('hole'),
    },
    {
      id: 'edit.reshape',
      group: 'edit',
      label: 'menu.reshape',
      icon: TOOL_ICONS.nodes,
      enabled: (s) => s.selection.length === 1 && !!s.design?.objects.some((o) => o.id === s.selection[0] && !o.locked && reshapeKind(o) !== null),
      run: () => c.setTool('nodes'),
    },
    { id: 'edit.addText', group: 'edit', label: 'menu.addText', icon: TOOL_ICONS.text, run: () => void c.addTextAtCenter() },
    { id: 'edit.addShape', group: 'edit', label: 'menu.addShape', icon: TOOL_ICONS.rect, run: () => void c.addShapeAtCenter() },
    { id: 'edit.selectAll', group: 'edit', label: 'menu.selectAll', keys: ['mod+a'], enabled: hasObjects, run: () => c.selectAll() },
    { id: 'edit.deselect', group: 'edit', label: 'menu.deselect', enabled: hasSel, run: () => c.select([]) },
    {
      id: 'edit.autoSequence',
      group: 'edit',
      label: 'sequence.auto',
      icon: ListOrdered,
      enabled: (s) => (s.design?.objects.length ?? 0) > 1,
      run: () => void c.autoSequence(),
    },
    // arrange
    { id: 'arrange.left', group: 'arrange', label: 'arrange.left', icon: AlignStartVertical, enabled: hasSel, run: () => alignSelection(c, 'left') },
    {
      id: 'arrange.hcenter',
      group: 'arrange',
      label: 'arrange.hcenter',
      icon: AlignCenterVertical,
      enabled: hasSel,
      run: () => alignSelection(c, 'hcenter'),
    },
    { id: 'arrange.right', group: 'arrange', label: 'arrange.right', icon: AlignEndVertical, enabled: hasSel, run: () => alignSelection(c, 'right') },
    { id: 'arrange.top', group: 'arrange', label: 'arrange.top', icon: AlignStartHorizontal, enabled: hasSel, run: () => alignSelection(c, 'top') },
    {
      id: 'arrange.vcenter',
      group: 'arrange',
      label: 'arrange.vcenter',
      icon: AlignCenterHorizontal,
      enabled: hasSel,
      run: () => alignSelection(c, 'vcenter'),
    },
    {
      id: 'arrange.bottom',
      group: 'arrange',
      label: 'arrange.bottom',
      icon: AlignEndHorizontal,
      enabled: hasSel,
      run: () => alignSelection(c, 'bottom'),
    },
    {
      id: 'arrange.distributeH',
      group: 'arrange',
      label: 'arrange.distributeH',
      icon: AlignHorizontalDistributeCenter,
      enabled: (s) => s.selection.length > 2,
      run: () => distributeSelection(c, 'x'),
    },
    {
      id: 'arrange.distributeV',
      group: 'arrange',
      label: 'arrange.distributeV',
      icon: AlignVerticalDistributeCenter,
      enabled: (s) => s.selection.length > 2,
      run: () => distributeSelection(c, 'y'),
    },
    // view
    {
      id: 'view.finalLook',
      group: 'view',
      label: 'finalLook.button',
      icon: Shirt,
      keys: ['alt+shift+p'],
      enabled: hasObjects,
      run: () => c.openDialog({ kind: 'finalLook' }),
    },
    {
      id: 'view.productPreview',
      group: 'view',
      label: 'preview.open',
      icon: ScanEye,
      enabled: hasObjects,
      run: () => c.openDialog({ kind: 'finalLook', scene: 'garment' }),
    },
    { id: 'view.nextTab', group: 'view', label: 'tabs.next', keys: [tabs.next], available: c.tabsSupported, run: () => void c.nextTab(1) },
    { id: 'view.prevTab', group: 'view', label: 'tabs.prev', keys: [tabs.prev], available: c.tabsSupported, run: () => void c.nextTab(-1) },
    { id: 'view.zoomIn', group: 'view', label: 'view.zoomIn', icon: ZoomIn, keys: ['+', '=', 'mod+='], run: () => c.zoomBy(1.25) },
    { id: 'view.zoomOut', group: 'view', label: 'view.zoomOut', icon: ZoomOut, keys: ['-', 'mod+-'], run: () => c.zoomBy(0.8) },
    { id: 'view.fit', group: 'view', label: 'view.fit', icon: Maximize, keys: ['0', 'shift+1'], run: () => c.zoomToFit() },
    { id: 'view.zoom100', group: 'view', label: 'view.zoom100', keys: ['1'], run: () => c.zoom100() },
    { id: 'view.zoomSelection', group: 'view', label: 'view.zoomSelection', keys: ['shift+2'], enabled: hasSel, run: () => c.zoomToSelection() },
    {
      id: 'view.simulator',
      group: 'view',
      label: 'view.simulator',
      icon: Play,
      keys: ['mod+shift+r'],
      enabled: hasObjects,
      run: () => c.openSimulator(!c.store.getState().simulator.open),
    },
    { id: 'view.grid', group: 'view', label: 'view.grid', icon: Grid3x3, keys: ["mod+'"], run: () => c.setPref('showGrid', !c.store.getState().showGrid) },
    { id: 'view.rulers', group: 'view', label: 'view.rulers', icon: Ruler, keys: ['mod+shift+u'], run: () => c.setPref('showRulers', !c.store.getState().showRulers) },
    { id: 'view.jumps', group: 'view', label: 'view.jumps', icon: Spline, keys: ['mod+shift+j'], run: () => c.setPref('showJumps', !c.store.getState().showJumps) },
    {
      id: 'view.realistic',
      group: 'view',
      label: 'view.realistic',
      available: f.realisticRender,
      keys: ['mod+shift+t'],
      run: () => c.setRenderMode(c.store.getState().renderMode === 'flat' ? 'realistic' : 'flat'),
    },
    { id: 'view.sequence', group: 'view', label: 'view.sequence', icon: ListOrdered, run: () => c.setPref('sequenceOpen', !c.store.getState().sequenceOpen) },
    {
      id: 'view.ai',
      group: 'view',
      label: 'ai.title',
      icon: Sparkles,
      available: !!c.engine.ai,
      keys: ['mod+shift+a'],
      run: () => c.store.setState({ aiOpen: !c.store.getState().aiOpen }),
    },
    // tools
    tool('select', 'v'),
    tool('hand', 'h'),
    tool('rect', 'r'),
    tool('ellipse', 'e'),
    tool('polygon'),
    tool('star'),
    tool('line', 'l'),
    { ...tool('pen', 'p'), run: () => choosePenTool(c, 'draw') }, // also from its point tools
    tool('freehand', 'f'),
    tool('satin', 's'),
    tool('text', 't'),
    tool('nodes', 'n'),
    tool('measure', 'm'),
    tool('column', 'c'),
    tool('closedShape', 'k'),
    tool('openShape', 'j'),
    tool('hole', 'o'),
    tool('manual', 'u'),
    { ...tool('applique', 'a'), available: f.advancedStitches },
    { ...tool('region'), available: c.regionSupported, enabled: (s) => !!s.design?.backdrop },
    // ----- ui-canvas (K1) -----
    tool('ring'),
    { ...tool('knife'), available: !!c.engine.geometry },
    tool('eyedropper', 'i'),
    tool('angleLines'),
    { id: 'arrange.mirrorLine', group: 'arrange', label: 'canvasK1.mirrorLine', icon: FlipHorizontal2, enabled: hasSel, run: () => c.setTool('mirror') },
    {
      id: 'view.previous',
      group: 'view',
      label: 'canvasK1.view_previous',
      icon: History,
      // the web edition uses Alt+← for tabs (UX F9)
      keys: [c.engine.platform === 'web' ? 'alt+shift+arrowleft' : 'alt+arrowleft'],
      run: () => void previousView(c),
    },
    { id: 'view.zoomHoop', group: 'view', label: 'canvasK1.view_zoomHoop', icon: Frame, keys: ['shift+h'], run: () => zoomToHoop(c) },
    {
      id: 'view.snap',
      group: 'view',
      label: 'canvasK1.view_snap',
      icon: Magnet,
      keys: ['mod+;'],
      run: () => setSnapPrefs(c, { enabled: !c.store.getState().snapPrefs.enabled }),
    },
    { id: 'view.centreGuides', group: 'view', label: 'canvasK1.view_centreGuides', icon: SquareDashedMousePointer, enabled: (s) => !!s.design, run: () => void addCentreGuides(c) },
    { id: 'view.clearGuides', group: 'view', label: 'canvasK1.view_clearGuides', enabled: (s) => (s.design?.guides?.length ?? 0) > 0, run: () => void clearGuides(c) },
    { id: 'view.trueSize', group: 'view', label: 'canvasK1.view_trueSize', icon: CreditCard, run: () => c.store.setState({ trueSizeOpen: true }) },
    // help
    { id: 'help.palette', group: 'help', label: 'help.commandPalette', icon: CommandIcon, keys: ['mod+k'], run: () => c.openDialog({ kind: 'commandPalette' }) },
    { id: 'help.shortcuts', group: 'help', label: 'help.shortcuts', icon: Keyboard, keys: ['?', 'shift+/'], run: () => c.openDialog({ kind: 'shortcuts' }) },
    { id: 'help.settings', group: 'help', label: 'menu.settings', icon: Settings, keys: ['mod+,'], run: () => c.openDialog({ kind: 'settings' }) },
    { id: 'help.welcome', group: 'help', label: 'help.welcome', run: () => c.openDialog({ kind: 'welcome', startAt: 'templates' }) },
    { id: 'help.lessons', group: 'help', label: 'lessons.menu', icon: GraduationCap, run: () => openLessons(c) }, // D-119
    {
      id: 'help.website',
      group: 'help',
      label: 'help.website',
      run: () => void c.engine.host.openUrl('https://kasnak.org').catch(() => undefined),
    },
    // D-68: desktop only (the web edition updates through its service worker)
    { id: 'help.updates', group: 'help', label: 'menu.checkUpdates', icon: RefreshCw, available: !!c.root.host.updates, run: () => void checkForUpdates(c, true) },
    { id: 'help.reportProblem', group: 'help', label: 'crash.report.action', icon: Bug, run: () => openReportPanel(c) }, // MA-15
    { id: 'help.about', group: 'help', label: 'menu.about', icon: Info, run: () => c.openDialog({ kind: 'about' }) }, // ui-fn (arrange/digitize), D-65
  ];
  // ui-arrange (K1): groups, sewing order, shaping, selection, stitch settings, threads
  list.push(...createArrangeActions(c));
  // ui-shell (K1/K2): history, display filters, density, garment, F1 help, shortcuts, UI scale
  list.push(...createShellActions(c));
  // ui-panels (K1/K2): units, after-this-object connector, remove hidden stitching, angle lines
  list.push(...createPanelActions(c));
  // ui-library (K3): design library, templates, import options, USB stick, share, backup / restore
  list.push(...createLibraryActions(c));
  // ui-production (K3): colourways, threads, needles, reports, export set / history, vector export, reverse, defaults, AI improve
  list.push(...createProductionActions(c));
  // ui-hooping (K5): hooping mode, split / auto layout / repeat, export per hooping, hoop template grid
  list.push(...createHoopingActions(c));
  // ui-lettering (K4): letters, envelopes, fonts, symbols, convert to objects, guides, name list; break apart takes text
  list.push(...createLetteringActions(c));
  extendBreakApart(list, c);
  // ui-decor (K5): linked copies, branching / redwork, fill tools, motifs, appliqué batching, lace, styles, simulator pins
  list.push(...createDecorActions(c));
  // ui-elements (K4): element library (LB-07), elements on keys (LB-08), add frame (AR-17), monogram designer (LT-20)
  list.push(...createElementsActions(c));
  // ui-fixes (owner report 2026-10-26)
  list.push(...createFunctionActions(c));
  // wave Z (D-66)
  list.push(...createIssueActions(c));
  list.push(...createDrawActions(c));
  list.push(...createBrushActions(c));
  list.push(...createBuilderActions(c)); // shaping builders
  // MA-16: break a satin shape into its columns
  list.push(...createColumnsActions(c));
  // D-118: turn machine-file stitches into objects
  list.push(convertAction(c));
  // canvas comments (pins): the Comment tool, show / hide the pins
  list.push(...createCommentActions(c));
  return list.filter((a) => a.available !== false);
}

// ----- keyboard matching -----------------------------------------------------------------------

export function isMac(): boolean {
  try {
    return /mac|iphone|ipad/i.test(globalThis.navigator?.platform ?? '');
  } catch {
    return false;
  }
}

/** Normalised combo of a keyboard event: 'mod+shift+z', 'delete', '+', 'v'. */
export function eventCombo(e: KeyboardEvent): string {
  const parts: string[] = [];
  if (e.ctrlKey || e.metaKey) parts.push('mod');
  if (e.altKey) parts.push('alt');
  let key = e.key.length === 1 ? e.key.toLowerCase() : e.key.toLowerCase();
  // Shift is implied by symbols like '+', '?' – keep it only for letters/digits/named keys.
  const symbol = e.key.length === 1 && !/[a-z0-9]/i.test(e.key);
  let shift = e.shiftKey && !symbol;
  if (key === ' ') key = 'space';
  if (key === 'del') key = 'delete';
  // Alt (Option on a Mac) changes e.key into another character: use the physical key.
  if (e.altKey && /^Key[A-Z]$/.test(e.code ?? '')) key = e.code.slice(3).toLowerCase();
  if (e.altKey && /^Digit\d$/.test(e.code ?? '')) key = e.code.slice(5);
  // Shift+digit produces a symbol on most layouts ('!' for Shift+1): recover the digit from the
  // physical key and keep Shift, so 'shift+1' / 'shift+2' bindings work (ui-shell fix, CU-03).
  if (e.shiftKey && /^Digit\d$/.test(e.code ?? '') && !/[0-9]/.test(key)) {
    key = e.code.slice(5);
    shift = true;
  }
  if (shift) parts.push('shift');
  parts.push(key);
  return parts.join('+');
}

/** Human-readable shortcut for display ("Ctrl+Shift+S", "⌘⇧S"). */
/**
 * Tab shortcuts (D-39). Browsers keep Ctrl+T / Ctrl+W / Ctrl+Tab / Ctrl+1…9 for themselves, so
 * the web edition uses Alt-based ones (UX F9); the desktop app uses the familiar Ctrl ones.
 */
export function tabCombos(web: boolean) {
  return web
    ? { newTab: 'alt+t', close: 'alt+w', next: 'alt+arrowright', prev: 'alt+arrowleft', goto: 'alt' }
    : { newTab: 'mod+t', close: 'mod+w', next: 'mod+tab', prev: 'mod+shift+tab', goto: 'mod' };
}

export function formatCombo(combo: string): string {
  const mac = isMac();
  if (combo === '+') return '+';
  return combo
    .split('+')
    .filter(Boolean)
    .map((p) => {
      switch (p) {
        case 'mod':
          return mac ? '⌘' : 'Ctrl';
        case 'shift':
          return mac ? '⇧' : 'Shift';
        case 'alt':
          return mac ? '⌥' : 'Alt';
        case 'delete':
          return 'Del';
        case 'backspace':
          return '⌫';
        case 'escape':
          return 'Esc';
        case 'arrowleft':
          return '←';
        case 'arrowright':
          return '→';
        case 'arrowup':
          return '↑';
        case 'arrowdown':
          return '↓';
        default:
          return p.length === 1 ? p.toUpperCase() : p[0].toUpperCase() + p.slice(1);
      }
    })
    .join(mac ? '' : '+')
    .replace(/\+\+$/, '++');
}

export function findAction(actions: Action[], combo: string): Action | undefined {
  return actions.find((a) => a.keys?.includes(combo));
}
