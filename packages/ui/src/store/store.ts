// The app store (Zustand, one instance per <KasnakApp/>). Slices:
//   document mirror  – design, DocState, stats, warnings, bounds, pattern (engine = source of truth)
//   selection        – selected ids, hover, outlines of selected/hovered objects
//   view             – canvas view, render options, simulator
//   tool             – active tool, tool options, transient tool preview
//   ui               – prefs, panels, dialogs, toasts

import { createStore, type StoreApi } from 'zustand/vanilla';
import type {
  Affine,
  AiProvider,
  AiTurn,
  Design,
  DesignStats,
  DocState,
  FabricProfile,
  FontList,
  KObject,
  MachineProfile,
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
  | 'measure';

export type ThemePref = 'system' | 'light' | 'dark';
export type Language = 'en' | 'tr';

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
    }
  | { kind: 'polyline'; points: Point[]; closed: boolean }
  | { kind: 'marquee'; rect: Rect }
  | { kind: 'measure'; a: Point; b: Point };

export type ConfirmChoice = 'save' | 'discard' | 'cancel';

export type DialogState =
  | { kind: 'export' }
  | { kind: 'exportPng' }
  | { kind: 'autoDigitize' }
  | { kind: 'svgImport'; name: string; text: string; replace: boolean }
  | { kind: 'settings' }
  | { kind: 'aiProviders'; editId?: string }
  | { kind: 'aiConsent'; provider: AiProvider; resolve: (ok: boolean) => void }
  | { kind: 'unsaved'; resolve: (choice: ConfirmChoice) => void }
  | { kind: 'recovery'; info: RecoveryInfo }
  | { kind: 'welcome' }
  | { kind: 'commandPalette' }
  | { kind: 'shortcuts' };

export interface Toast {
  id: number;
  kind: 'info' | 'success' | 'warning' | 'error';
  message: string;
  action?: { label: string; run: () => void };
}

export interface SimulatorState {
  open: boolean;
  playing: boolean;
  /** Commands drawn (0..commandCount). */
  progress: number;
  /** Stitches per second. */
  speed: number;
}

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
  savedRevision: number;
  file: { name: string | null; path: string | null };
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
  /** Entry/exit pin being dragged (overlay feedback). */
  dragPin: { which: 'entry' | 'exit'; p: Point } | null;
  activeThread: number;
  clipboard: KObject[];
  // ui
  language: Language;
  theme: ThemePref;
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
  /** Object to focus in the properties panel (e.g. text field after placing text). */
  focusField: string | null;
}

/** Stable empty values for selectors (avoid new references on every store read). */
export const EMPTY_THREADS: Thread[] = [];
export const EMPTY_OBJECTS: KObject[] = [];
export const EMPTY_IDS: ObjectId[] = [];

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
    savedRevision: 0,
    file: { name: null, path: null },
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
    simulator: { open: false, playing: false, progress: 0, speed: 200 },
    tool: 'select',
    polygonSides: 6,
    starPoints: 5,
    toolPreview: null,
    dragTransform: null,
    dragAngle: null,
    dragPin: null,
    activeThread: 0,
    clipboard: [],
    language: 'en',
    theme: 'system',
    aiOpen: false,
    aiProviderId: null,
    aiProviders: [],
    aiMessages: [],
    aiBusy: false,
    sequenceOpen: true,
    dialog: null,
    toasts: [],
    busy: null,
    focusField: null,
  };
}

export type AppStore = StoreApi<AppState>;

export function createAppStore(): AppStore {
  return createStore<AppState>()(() => initialState());
}

// ----- derived selectors -------------------------------------------------------------------

export function isDirty(s: AppState): boolean {
  return s.doc.revision !== s.savedRevision;
}

export function selectedObjects(s: AppState): KObject[] {
  if (!s.design) return [];
  const set = new Set(s.selection);
  return s.design.objects.filter((o) => set.has(o.id));
}

export function currentMachine(s: AppState): MachineProfile | undefined {
  const id = s.design?.settings.machine;
  return s.machines.find((m) => m.id === id) ?? s.machines[0];
}

export function currentHoop(s: AppState) {
  const m = currentMachine(s);
  if (!m) return undefined;
  const id = s.design?.settings.hoop;
  return m.hoops.find((h) => h.id === id) ?? m.hoops[0];
}

export function currentFabric(s: AppState): FabricProfile | undefined {
  const id = s.design?.settings.fabric;
  return s.fabrics.find((f) => f.id === id) ?? s.fabrics[0];
}

export function documentName(s: AppState, untitled: string): string {
  return s.design?.meta.name || s.file.name || untitled;
}
