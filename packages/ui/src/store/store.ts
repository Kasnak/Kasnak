// The app store (Zustand, one instance per <KasnakApp/>). Slices:
//   document mirror  – design, DocState, stats, warnings, bounds, pattern (engine = source of truth)
//   selection        – selected ids, hover, outlines of selected/hovered objects
//   view             – canvas view, render options, simulator
//   tool             – active tool, tool options, transient tool preview
//   ui               – prefs, panels, dialogs, toasts
//   tabs             – open documents (D-39); the document slices above belong to the active tab,
//                      the others are kept as snapshots by the controller (DOC_KEYS)

import { createStore, type StoreApi } from 'zustand/vanilla';
import type {
  Affine,
  AiProvider,
  Backdrop,
  AiTurn,
  Design,
  DesignStats,
  DocState,
  EmbInfo,
  FabricProfile,
  FontList,
  Group,
  KObject,
  MachineProfile,
  McpStatus,
  ObjectId,
  PatternData,
  Path,
  Point,
  Polyline,
  RecoveryInfo,
  Rect,
  Thread,
  ThreadChart,
  Warning,
} from '@kasnak/engine-api';
import type { Size, View } from '../lib/view';
import type { NewFillKind, NewLineKind } from '../lib/newStitch';
import { DEFAULT_DIGITIZE_PREFS, type DigitizePrefs } from '../lib/digitizePrefs';
import { DEFAULT_TRACE_PREFS, type TracePrefs } from '../tools/tracePrefs';
import type { TracePreview } from '../tools/traceModel';
import type { ReshapePreview } from '../tools/reshapeModel';
// ui-panels (K1/K2): units, user hoops / fabrics, design start / end pick
import { DEFAULT_LENGTH_UNIT, type LengthUnit } from '../lib/units';
import { DEFAULT_HOOP_PREFS, type HoopPrefs } from '../lib/userHoops';
import { EMPTY_FABRICS, type UserFabric } from '../lib/userFabrics';
import type { PointPick } from '../lib/pointPick';
import { EMPTY_MACHINES } from '../lib/userMachines';
// ui-canvas (K1)
import { DEFAULT_SNAP_PREFS, type SnapHint, type SnapPrefs } from '../tools/snap';
import type { GuideDrag } from '../tools/guides';
import type { MarksPreview } from '../tools/marks';
// ui-arrange (K1)
import { INITIAL_ARRANGE_DOC, INITIAL_ARRANGE_UI, type ArrangeDocState, type ArrangeUiState } from '../arrange/state';
// ui-shell (K1/K2): shortcuts, quick strip, UI scale, grid, display filters, density, garment, history, help
import type { DensityGrid } from '@kasnak/engine-api';
import {
  DEFAULT_DISPLAY,
  DEFAULT_GRID_PREFS,
  defaultGarment,
  EMPTY_OVERRIDES,
  type DisplayFilters,
  type GarmentUnderlay,
  type GridPrefs,
  type ShortcutOverrides,
} from '../shell/prefs';
import { EMPTY_HISTORY, type HistoryModel } from '../shell/history';
import { DEFAULT_IMAGE_PREFS, type ImagePrefs } from '../shell/imageTrack';
// ui-production (K3): colourways, user charts, reports, export sets, needles, new-object defaults
import { INITIAL_PRODUCTION_DOC, INITIAL_PRODUCTION_UI, type ProductionDocState, type ProductionUiState, type ProductionView } from '../production/state';
// ui-library (K3): dialogs of the library features (types only)
import type { LibraryDialog } from '../library/types';
// ui-lettering (K4): fonts, letter selection, roster preview
import { INITIAL_LETTERING, type LetteringState } from '../lettering/state';

export type ToolId =
  | 'select'
  | 'hand'
  | 'rect'
  | 'ellipse'
  | 'polygon'
  | 'star'
  | 'line'
  | 'pen'
  | 'freehand'
  | 'satin'
  | 'text'
  | 'nodes'
  | 'measure'
  | 'column'
  | 'hole'
  | 'manual'
  | 'applique'
  | 'region'
  | 'closedShape'
  | 'openShape'
  // ui-canvas (K1)
  | 'ring'
  | 'knife'
  | 'eyedropper'
  | 'angleLines'
  | 'mirror'
  // ui-lettering (K4): per-letter handles (LT-10), envelope control points (LT-11, AR-21)
  | 'letters'
  | 'envelope'
  // ui-decor (K5): guide curves (FS-06), split lines (FS-09), stamp (FS-08) — tools/decorLinesTool.ts, tools/stampTool.ts
  | 'guideCurves'
  | 'splitLines'
  | 'stamp'
  // brushes: fill brush, smooth brush, path eraser, join brush (brushes/tools.ts)
  | 'fillBrush'
  | 'smoothBrush'
  | 'pathEraser'
  | 'joinBrush'
  // shaping builders: merge / remove areas of overlapping shapes (builders/shapeBuilderTool.ts)
  | 'shapeBuilder'
  // canvas comments (pins), never sewn — comments/tool.ts
  | 'comment';

export type ThemePref = 'system' | 'light' | 'dark';
/** Interface style (D-69): canvas first (floating panels), guided (labelled tool tabs), studio (dense, docked). */
export type UiStyle = 'canvas' | 'guided' | 'studio';
export const UI_STYLES: readonly UiStyle[] = ['canvas', 'guided', 'studio'];
import type { Language } from '../i18n';
export type { Language }; // the ids of i18n LANGUAGES

/** Transient drawing feedback rendered by the SVG overlay (world coordinates). */
export type ToolPreview =
  | {
      kind: 'path';
      path: Path;
      closed: boolean;
      nodes?: Point[];
      handles?: [Point, Point][];
      cursor?: Point;
      /** Highlighted node (node editing). */
      active?: Point;
      /** Node editing (draw the path thin, nodes as squares). */
      editing?: boolean;
      /** Satin column: rung lines between the rails. */
      rungs?: [Point, Point][];
      /** Rail-A / rail-B membership of `nodes` (satin column tool). */
      nodeRails?: (0 | 1)[];
      /** Closed / open shape tools: which nodes are curve points (drawn round). */
      curveNodes?: boolean[];
    }
  | {
      kind: 'manual';
      points: Point[];
      cursor?: Point;
      /** Machine stitch limits (mm) for the length warnings. */
      min: number;
      max: number;
    }
  | { kind: 'polyline'; points: Point[]; closed: boolean }
  | { kind: 'marquee'; rect: Rect }
  | { kind: 'measure'; a: Point; b: Point }
  /** Closed / open shape tools (tools/traceModel.ts). */
  | TracePreview
  /** Reshape tool (tools/reshapeModel.ts). */
  | ReshapePreview
  /** ui-canvas (K1): generic tool marks (tools/marks.ts). */
  | MarksPreview;

export type ConfirmChoice = 'save' | 'discard' | 'cancel';

export type DialogState =
  | { kind: 'export' }
  | { kind: 'exportPng' }
  | { kind: 'about' } // ui-fn (arrange/digitize), D-65: Help ▸ About Kasnak
  // ui-fn (arrange/digitize): image → embroidery is a function panel (components/panels/AutoDigitizePanel.tsx)
  | { kind: 'svgImport'; name: string; text: string; replace: boolean }
  | { kind: 'settings'; section?: 'mcp' }
  | { kind: 'aiProviders'; editId?: string }
  | { kind: 'aiConsent'; provider: AiProvider; resolve: (ok: boolean) => void }
  | { kind: 'unsaved'; resolve: (choice: ConfirmChoice) => void }
  | { kind: 'recovery'; info: RecoveryInfo; items?: RecoveryItem[] }
  | { kind: 'welcome'; startAt?: 'templates' }
  | { kind: 'commandPalette'; /** "More" on the selection bar: only the commands for the selection (a chip clears it) */ scope?: 'selection' }
  | { kind: 'shortcuts'; /** ui-shell (CU-03): open in edit mode */ edit?: boolean }
  | { kind: 'emb'; name: string; info: EmbInfo | null }
  | { kind: 'imageDrop'; name: string; bytes: Uint8Array }
  // Final look (the product preview of D-37 is its garment scene)
  | { kind: 'finalLook'; scene?: 'fabric' | 'garment' }
  // ui-production (K3): reports, vector export, charts, needle map, shopping list, export history
  | { kind: 'production'; view: ProductionView }
  // ui-library (K3): batch convert, import options, PDF / AI import, USB stick, template, restore (library/LibraryDialogs.tsx)
  | { kind: 'library'; dialog: LibraryDialog };
// ui-fn (hooping/roster/font): the name list (LT-22) and "Make embroidery font" (LT-04) are no
// longer dialogs: they open in the function panel (lettering/functions.tsx).

/** An autosave to restore; `docKey` identifies it with tabs (D-39). */
export type RecoveryItem = RecoveryInfo & { docKey?: string };

/** One open document in the tab bar (the active tab's live values are in the store itself). */
export interface TabInfo {
  id: string;
  title: string;
  path: string | null;
  dirty: boolean;
}

/**
 * Copied objects (D-39): `object.thread` indexes `threads` (only the threads they use), so a
 * paste into any document can merge them into its palette. `bounds` is the union of the objects'
 * bounds when copied (centring the paste in another tab's view).
 */
export interface ClipboardData {
  /** Identifies one copy (system clipboard round trips: same stamp = our own copy). */
  stamp: string;
  objects: KObject[];
  threads: Thread[];
  bounds: Rect | null;
  /** Tab the objects were copied from (null = another Kasnak window). */
  sourceTab: string | null;
  /** Machine of the source design (informational: coordinates are mm everywhere). */
  machine: string | null;
  /** Pastes into the source tab so far (each lands a little further away). */
  pastes: number;
  /** ui-arrange (K1): groups of the copied objects (D-43), rebuilt with new ids on paste. */
  groups?: Group[];
}

export interface Toast {
  id: number;
  kind: 'info' | 'success' | 'warning' | 'error';
  message: string;
  action?: { label: string; run: () => void };
  /** More buttons after `action` (MA-15: the crash notice). */
  actions?: { label: string; run: () => void }[];
}

export interface SimulatorState {
  open: boolean;
  playing: boolean;
  /** Commands done (0..commandCount), fractional while a stitch is under way (D-41). */
  progress: number;
  /** Playback speed as a multiple of real machine time; 0 = as fast as possible. */
  speed: number;
  /** Keep the needle in view. */
  follow: boolean;
  /** Highlight the most recent stitches. */
  highlight: boolean;
  /** Realistic thread (desktop). */
  realistic: boolean;
  /** Synthesised needle sound. */
  sound: boolean;
  volume: number;
  /** Don't wait at colour changes / stops. */
  autoContinue: boolean;
  /** Waiting at a colour change or stop (command index) until Continue. */
  event: { kind: 'color' | 'stop'; index: number } | null;
}

export const INITIAL_SIMULATOR: SimulatorState = {
  open: false,
  playing: false,
  progress: 0,
  speed: 10,
  follow: false,
  highlight: true,
  realistic: true,
  sound: false,
  volume: 0.4,
  autoContinue: false,
  event: null,
};

export interface AiMessage {
  id: number;
  role: 'user' | 'assistant' | 'error';
  content: string;
  turn?: AiTurn;
  /** Document revision the proposal was computed on (stale after any later edit). */
  revision?: number;
  /** Proposal state for assistant messages with a proposal. */
  status?: 'pending' | 'previewing' | 'applied' | 'discarded';
}

export interface AppState {
  ready: boolean;
  // document mirror
  design: Design | null;
  doc: DocState;
  stats: DesignStats | null;
  warnings: Warning[];
  bounds: Record<ObjectId, Rect>;
  pattern: PatternData | null;
  /** Live, uncommitted pattern (slider drag, object drag, AI preview). */
  previewPattern: PatternData | null;
  /**
   * ui-k45 (glyphLayout / hooping preview): a stream the simulator sews instead of `pattern` (one
   * hooping's own stream with its marks and basting, D-58); null = `pattern`. Set with
   * `previewPattern` to the same data so the canvas shows what the simulator sews.
   */
  simPattern: PatternData | null;
  savedRevision: number;
  file: { name: string | null; path: string | null };
  /** Number of an untitled document ("Untitled design 2"); 1 = no number (UX F8). */
  untitledN: number;
  // catalogs
  machines: MachineProfile[];
  fabrics: FabricProfile[];
  charts: ThreadChart[];
  fonts: FontList;
  // selection
  selection: ObjectId[];
  hover: ObjectId | null;
  outlines: Record<ObjectId, Polyline[]>;
  /** Stitches of the selected objects (highlight overlay). */
  overlayBuffer: ArrayBuffer | null;
  // view
  view: View;
  viewport: Size;
  renderMode: 'flat' | 'realistic';
  showJumps: boolean;
  showGrid: boolean;
  showRulers: boolean;
  simulator: SimulatorState;
  // tools
  tool: ToolId;
  polygonSides: number;
  starPoints: number;
  toolPreview: ToolPreview | null;
  /** World transform applied to the selection while dragging (overlay feedback). */
  dragTransform: Affine | null;
  /** Fill angle being dragged on canvas (overlay feedback). */
  dragAngle: number | null;
  /** Select tool: edge handles scale (default) or skew. */
  handleMode: 'scale' | 'skew';
  /** Entry/exit pin being dragged (overlay feedback). */
  dragPin: { which: 'entry' | 'exit'; p: Point } | null;
  activeThread: number;
  clipboard: ClipboardData | null;
  /** Saved default machine (first launch / welcome); new documents use it. */
  defaultMachine: string | null;
  /** Colour of the fabric shown inside the hoop: the active colourway's, else the design's, else `fabricDefault` (ui-production K3, kept in sync). */
  fabricColor: string;
  // ui
  language: Language;
  theme: ThemePref;
  uiStyle: UiStyle;
  /** The phone arrangement of the panels, null on tablets and computers (app/device.ts, D-121). */
  phone: 'portrait' | 'landscape' | null;
  /** A real keyboard: only then texts mention its keys (D-121). */
  hasKeyboard: boolean;
  aiOpen: boolean;
  aiProviderId: string | null;
  aiProviders: AiProvider[];
  aiMessages: AiMessage[];
  aiBusy: boolean;
  sequenceOpen: boolean;
  dialog: DialogState | null;
  toasts: Toast[];
  /** Label of a long-running operation (spinner overlay), null when idle. */
  busy: string | null;
  /** Version of the update to offer in the top bar (D-104), null when there is none. */
  update: string | null;
  /** Object to focus in the properties panel (e.g. text field after placing text). */
  focusField: string | null;
  /** MCP status (D-32) when the engine offers it. */
  mcp: McpStatus | null;
  // tabs (D-39)
  tabs: TabInfo[];
  activeTab: string;
  // tracing backdrop (D-36)
  /** Loaded image of `design.backdrop.asset` (blob URL and pixel size). */
  backdropImage: { asset: string; url: string; width: number; height: number } | null;
  /** Backdrop placement while it is being dragged (overlay + background feedback). */
  backdropDrag: Backdrop | null;
  /** Colour tolerance (ΔE) of the "Digitize region" click mode. */
  regionTolerance: number;
  /** i18n key of the active tool's hint, shown in the status bar (UX F5). */
  toolHint: string | null;
  /** The pointer is over the stitch-angle knob (its label shows only then or while dragging, UX F18). */
  angleHover: boolean;
  /** Phone layout: the properties bottom sheet is folded (UX F27). */
  propsCollapsed: boolean;
  /** Simulator: where each object starts in the planned stream (sewing-order highlight / jump). */
  simObjectStarts: { id: string; start: number }[];
  /** Simulator: a trim just happened here (scissors flash). */
  simFlash: { x: number; y: number; at: number } | null;
  // point shape tools
  /** Point kind a plain (left) click places with the closed / open shape tools. */
  nextPointKind: 'corner' | 'curve';
  /** Stitch type of new closed shapes ("New fills"). */
  newFill: NewFillKind;
  /** Stitch type of new open paths ("New lines"). */
  newLine: NewLineKind;
  /** Width of new satin lines (mm). */
  newLineWidth: number;
  /** Last image → embroidery choices (style, line art, contour); also the region tool's contour. */
  digitizePrefs: DigitizePrefs;
  /** Closed / open shape tools: stitch preview, edge snapping, smoothness (tools/tracePrefs.ts). */
  tracePrefs: TracePrefs;
  // ----- ui-panels (K1/K2) -----
  /** Length unit preference (CV-07, lib/units.ts); the engine stays in mm. Host setting `ui.units`. */
  lengthUnit: LengthUnit;
  /** My hoops, favourites, favourites-only filter (HO-03, lib/userHoops.ts). Host setting `ui.hoops`. */
  hoopPrefs: HoopPrefs;
  /** My fabrics (EF-18, lib/userFabrics.ts). Host setting `ui.fabrics`. */
  userFabrics: UserFabric[];
  /** Canvas pick mode for the design start / end point (SQ-11, lib/pointPick.ts); null = off. */
  pointPick: PointPick | null;
  /** My machines (OU-03, lib/userMachines.ts). Host setting `ui.machines`. */
  userMachines: MachineProfile[];
  // ----- ui-canvas (K1) -----
  /** Magnetic snapping toggles (CV-06, tools/snap.ts). */
  snapPrefs: SnapPrefs;
  /** Snap hint drawn while dragging. */
  snapHint: SnapHint | null;
  /** Guide being dragged (CV-05). */
  guideDrag: GuideDrag | null;
  /** Guide whose position is being typed (double-click), by index. */
  guideEdit: number | null;
  /** Alt-click on stacked objects (SE-04): chooser at a screen point, ids top first. */
  stackChooser: { at: Point; ids: ObjectId[] } | null;
  /** Corner radius of new rectangles (mm, IN-02). */
  rectRadius: number;
  /** Manual stitches: sew every stitch three times (IN-12). */
  manualTriple: boolean;
  /** Knife: overlap of the cut pieces (mm, AR-15). */
  knifeOverlap: number;
  /** True-size calibration panel (CV-12). */
  trueSizeOpen: boolean;
  // ----- ui-arrange (K1) -----
  /** Entered group, click-order mode, colour solo, last duplicate (per document, arrange/state.ts). */
  arrangeDoc: ArrangeDocState;
  /** Stitch-settings clipboard, palette filter, open shaping panel (all tabs). */
  arrangeUi: ArrangeUiState;
  // ----- ui-shell (K1/K2) -----
  /** Custom shortcuts (CU-03, shell/shortcuts.ts): action id → combos. Host setting `ui.shortcuts`. */
  shortcutOverrides: ShortcutOverrides;
  /** Actions pinned to the top-bar quick strip (CU-05). Host setting `ui.quickStrip`. */
  quickStrip: string[];
  /** UI scale 0.9 … 1.5 (CU-09). Host setting `ui.scale`. */
  uiScale: number;
  /** Large touch targets (CU-09). Host setting `ui.touch`. */
  touchMode: boolean;
  /** Grid spacing (CV-04, shell/grid.ts); snapping reads `gridSnapStep(s)`. Host setting `ui.grid`. */
  gridPrefs: GridPrefs;
  /** Display filters of the active tab (CV-10, CV-09 thread look, CV-23 density; shell/prefs.ts). */
  display: DisplayFilters;
  /** Garment underlay of the active tab (CV-16, shell/garment.ts). */
  garment: GarmentUnderlay;
  /** Density map of the active tab (CV-23) for document `revision`; null while off or loading. */
  densityGrid: { grid: DensityGrid; revision: number } | null;
  /** History panel shown (SE-09). Host setting `ui.historyOpen`. */
  historyOpen: boolean;
  /** Undo steps of the active tab, tracked on the client (SE-09, shell/history.ts). */
  history: HistoryModel;
  /** Context help card (HL-05): topic id, null = closed. */
  helpTopic: string | null;
  /** The "Show" display-filter popover is open (CV-10). */
  showOpen: boolean;
  /** Image adjustments, thread chart and click-to-digitize mode last used (AD-03…05, IN-20; shell/imageTrack.ts). Host setting `ui.imagePrefs`. */
  imagePrefs: ImagePrefs;
  // ----- ui-production (K3) -----
  /** Colourway shown on the canvas (CO-08), per tab (production/state.ts). */
  productionDoc: ProductionDocState;
  /** User charts, report settings, export sets, needle loads, new-object defaults, recent exports (all tabs). */
  production: ProductionUiState;
  /** Fabric colour of designs without `settings.fabric_color` (the old View ▸ Fabric colour choice, `ui.fabricColor`). */
  fabricDefault: string;
  // ----- ui-lettering (K4) -----
  /** Favourite fonts, my fonts, selected letters, previewed roster row (lettering/state.ts). */
  lettering: LetteringState;
}

/** Store fields that belong to one document; the controller swaps them when the tab changes. */
export const DOC_KEYS = [
  'design',
  'doc',
  'stats',
  'warnings',
  'bounds',
  'pattern',
  'savedRevision',
  'file',
  'untitledN',
  'selection',
  'outlines',
  'overlayBuffer',
  'view',
  'simulator',
  'activeThread',
  'aiMessages',
  // ui-arrange (K1)
  'arrangeDoc',
  // ui-production (K3)
  'productionDoc',
] as const satisfies readonly (keyof AppState)[];

export type DocSnapshot = Pick<AppState, (typeof DOC_KEYS)[number]>;

/** The document slices of `s` (a snapshot of the active tab). */
export function docSnapshot(s: AppState): DocSnapshot {
  const out = {} as Record<string, unknown>;
  for (const k of DOC_KEYS) out[k] = s[k];
  return out as DocSnapshot;
}

/** Document slices of a brand-new, empty tab. */
export function blankDocSnapshot(): DocSnapshot {
  return docSnapshot(initialState());
}

/** Stable empty values for selectors (avoid new references on every store read). */
export const EMPTY_THREADS: Thread[] = [];
export const EMPTY_OBJECTS: KObject[] = [];
export const EMPTY_IDS: ObjectId[] = [];

/**
 * Fabric colours for the hoop area (view setting). The light natural default keeps every dark
 * thread clearly visible in both themes (black thread ≈ 15:1); darker fabrics are for light threads.
 */
export const FABRIC_COLORS = [
  { id: 'natural', color: '#f4f1ea' },
  { id: 'grey', color: '#a7a9ad' },
  { id: 'denim', color: '#3e5c86' },
  { id: 'black', color: '#26282c' },
] as const;

export const initialDocState: DocState = { revision: 0, canUndo: false, canRedo: false, undoLabel: null, redoLabel: null };

export function initialState(): AppState {
  return {
    ready: false,
    design: null,
    doc: initialDocState,
    stats: null,
    warnings: [],
    bounds: {},
    pattern: null,
    previewPattern: null,
    simPattern: null, // ui-k45 (glyphLayout / hooping preview)
    savedRevision: 0,
    file: { name: null, path: null },
    untitledN: 1,
    machines: [],
    fabrics: [],
    charts: [],
    fonts: { builtin: [], system: [] },
    selection: [],
    hover: null,
    outlines: {},
    overlayBuffer: null,
    view: { centerX: 0, centerY: 0, zoom: 4 },
    viewport: { width: 800, height: 600 },
    renderMode: 'flat',
    showJumps: false,
    showGrid: true,
    showRulers: true,
    simulator: INITIAL_SIMULATOR,
    tool: 'select',
    polygonSides: 6,
    starPoints: 5,
    toolPreview: null,
    dragTransform: null,
    dragAngle: null,
    dragPin: null,
    handleMode: 'scale',
    activeThread: 0,
    clipboard: null,
    defaultMachine: null,
    fabricColor: FABRIC_COLORS[0].color,
    language: 'en',
    theme: 'system',
    uiStyle: 'studio',
    phone: null,
    hasKeyboard: true,
    aiOpen: false,
    aiProviderId: null,
    aiProviders: [],
    aiMessages: [],
    aiBusy: false,
    sequenceOpen: true,
    dialog: null,
    toasts: [],
    busy: null,
    update: null,
    focusField: null,
    mcp: null,
    tabs: [],
    activeTab: '',
    backdropImage: null,
    backdropDrag: null,
    regionTolerance: 12,
    toolHint: null,
    angleHover: false,
    propsCollapsed: false,
    simObjectStarts: [],
    simFlash: null,
    nextPointKind: 'corner',
    newFill: 'fill',
    newLine: 'run',
    newLineWidth: 3,
    digitizePrefs: DEFAULT_DIGITIZE_PREFS,
    tracePrefs: DEFAULT_TRACE_PREFS,
    // ui-panels (K1/K2)
    lengthUnit: DEFAULT_LENGTH_UNIT,
    hoopPrefs: DEFAULT_HOOP_PREFS,
    userFabrics: EMPTY_FABRICS,
    pointPick: null,
    userMachines: EMPTY_MACHINES,
    // ui-canvas (K1)
    snapPrefs: DEFAULT_SNAP_PREFS,
    snapHint: null,
    guideDrag: null,
    guideEdit: null,
    stackChooser: null,
    rectRadius: 0,
    manualTriple: false,
    knifeOverlap: 0,
    trueSizeOpen: false,
    // ui-arrange (K1)
    arrangeDoc: INITIAL_ARRANGE_DOC,
    arrangeUi: INITIAL_ARRANGE_UI,
    // ui-shell (K1/K2)
    shortcutOverrides: EMPTY_OVERRIDES,
    quickStrip: [],
    uiScale: 1,
    touchMode: false,
    gridPrefs: DEFAULT_GRID_PREFS,
    display: DEFAULT_DISPLAY,
    garment: defaultGarment(),
    densityGrid: null,
    historyOpen: false,
    history: EMPTY_HISTORY,
    helpTopic: null,
    showOpen: false,
    imagePrefs: DEFAULT_IMAGE_PREFS,
    // ui-production (K3)
    productionDoc: INITIAL_PRODUCTION_DOC,
    production: INITIAL_PRODUCTION_UI,
    fabricDefault: FABRIC_COLORS[0].color,
    // ui-lettering (K4)
    lettering: INITIAL_LETTERING,
  };
}

export type AppStore = StoreApi<AppState>;

export function createAppStore(): AppStore {
  return createStore<AppState>()(() => initialState());
}

// ----- derived selectors -------------------------------------------------------------------

export function isDirty(s: Pick<AppState, 'doc' | 'savedRevision'>): boolean {
  return s.doc.revision !== s.savedRevision;
}

export function selectedObjects(s: AppState): KObject[] {
  if (!s.design) return [];
  const set = new Set(s.selection);
  return s.design.objects.filter((o) => set.has(o.id));
}

export function currentMachine(s: AppState): MachineProfile | undefined {
  const id = s.design?.settings.machine;
  // ui-panels (K3): a user machine copied into the design wins when selected (OU-03, D-44)
  const custom = s.design?.settings.custom_machine;
  if (custom && custom.id === id) return custom;
  return s.machines.find((m) => m.id === id) ?? s.machines[0];
}

export function currentHoop(s: AppState) {
  // ui-panels (K1/K2): a user hoop copied into the design wins when selected (D-44)
  const custom = s.design?.settings.custom_hoop;
  if (custom && custom.id === s.design?.settings.hoop) return custom;
  const m = currentMachine(s);
  if (!m) return undefined;
  const id = s.design?.settings.hoop;
  return m.hoops.find((h) => h.id === id) ?? m.hoops[0];
}

/**
 * The hoop a design should use on `machine` (UX F1: the document always stores a concrete hoop):
 * the smallest one the design fits in, else the largest; the machine's default without a design.
 */
export function pickHoop(machine: MachineProfile, design: { width: number; height: number } | null): string | null {
  const hoops = machine.hoops;
  if (!hoops.length) return null;
  if (!design || design.width <= 0 || design.height <= 0) return hoops[0].id;
  const area = (h: { width: number; height: number }) => h.width * h.height;
  const fits = hoops.filter((h) => h.width + 1e-6 >= design.width && h.height + 1e-6 >= design.height).sort((a, b) => area(a) - area(b));
  if (fits.length) return fits[0].id;
  return [...hoops].sort((a, b) => area(b) - area(a))[0].id;
}

export function currentFabric(s: AppState): FabricProfile | undefined {
  const id = s.design?.settings.fabric;
  // ui-panels (K1/K2): a user fabric copied into the design wins when selected (D-44)
  const custom = s.design?.settings.custom_fabric;
  if (custom && custom.id === id) return custom;
  return s.fabrics.find((f) => f.id === id) ?? s.fabrics[0];
}

/** Is this the engine's or the UI's placeholder name rather than a name the user chose? */
export function isGenericName(name: string | null | undefined, untitled?: string): boolean {
  const n = (name ?? '').trim();
  return !n || /^untitled( design)?$/i.test(n) || (!!untitled && n === untitled);
}

/** The document's display name: its own name, else the opened file's name, else "Untitled". */
export function documentName(s: Pick<AppState, 'design' | 'file'> & Partial<Pick<AppState, 'untitledN'>>, untitled: string): string {
  const meta = s.design?.meta.name ?? '';
  if (!isGenericName(meta, untitled)) return meta.trim();
  if (s.file.name) return fileStem(s.file.name);
  return (s.untitledN ?? 1) > 1 ? `${untitled} ${s.untitledN}` : untitled;
}

/** A lettering-only design's text (first line, ≤ 40 characters), e.g. for a default file name. */
export function letteringName(design: Design | null | undefined): string | null {
  const objs = design?.objects ?? [];
  if (!objs.length || !objs.every((o) => o.shape.type === 'text')) return null;
  const first = objs[0].shape.type === 'text' ? objs[0].shape.text.split('\n')[0].trim() : '';
  return first ? first.slice(0, 40) : null;
}

/** File name stem for Save / Export: the document name, or the text of an untitled lettering design. */
export function suggestedStem(s: Pick<AppState, 'design' | 'file' | 'untitledN'>, untitled: string): string {
  const named = !isGenericName(s.design?.meta.name, untitled) || !!s.file.name;
  return (!named && letteringName(s.design)) || documentName(s, untitled);
}

function fileStem(name: string): string {
  const base = name.split(/[\\/]/).pop() ?? name;
  const dot = base.lastIndexOf('.');
  return dot > 0 ? base.slice(0, dot) : base;
}
