// The EngineApi contract between the shared UI (packages/ui) and the two engine adapters:
//   - desktop: Tauri IPC  (apps/desktop, adapter in packages/engine-api/src/tauri.ts)
//   - web:     WASM in a Web Worker (packages/engine-wasm)
// Owned by the PM. Signatures are frozen; additions need a docs/contracts.md entry.

import type {
  AutoDigitizeOptions,
  BoolOp,
  ColorPreview,
  Command,
  ConversionRow,
  DensityGrid,
  Design,
  DesignStats,
  ExportOptions,
  FontInfo,
  FontRef,
  HoopingPlan,
  Hooping,
  HoopingSettings,
  GlyphPlacement,
  ImportReport,
  ImportedChart,
  FabricProfile,
  FontList,
  ImageInfo,
  Format,
  JoinStyle,
  MachineProfile,
  MachineImportOptions,
  Motif,
  MotifInfo,
  NamedFile,
  ObjectId,
  Path,
  Point,
  Polyline,
  Rect,
  RenderOptions,
  ReportRequest,
  SvgImportOptions,
  Thread,
  ThreadChart,
  Warning,
  VectorExportOptions,
} from './types';

/** Undo/redo state after any document operation. */
export interface DocState {
  /** Increments on every document change (including undo/redo/open). */
  revision: number;
  canUndo: boolean;
  canRedo: boolean;
  undoLabel: string | null;
  redoLabel: string | null;
}

/** A planned stitch stream in the binary format of docs/contracts.md (12 bytes/command). */
export interface PatternData {
  revision: number;
  buffer: ArrayBuffer;
  /** One thread per color block. */
  threads: Thread[];
}

/** What this edition can do (PLAN.md §10). The UI hides what is not available. */
export interface Features {
  ai: boolean;
  autoDigitize: boolean;
  systemFonts: boolean;
  realisticRender: boolean;
  /** Contour/spiral fill, applique, split satin, manual underlay editing. */
  advancedStitches: boolean;
  productionSheet: boolean;
  /** Web lite limits; null = unlimited. */
  maxStitches: number | null;
  maxObjects: number | null;
}

export interface FileFilter {
  name: string;
  /** Without dots: ['kas'], ['png', 'jpg']. */
  extensions: string[];
}

export interface PickedFile {
  name: string;
  /** Absolute path on desktop; undefined on the web. */
  path?: string;
  bytes: Uint8Array;
}

export interface SavedFile {
  name: string;
  path?: string;
}

export interface RecoveryInfo {
  /** RFC 3339 time of the autosave. */
  savedAt: string;
  name: string;
  bytes: Uint8Array;
  /** Web: left by this same browser tab, i.e. the page was reloaded. It comes back without asking. */
  reloaded?: boolean;
}

/** Which build of Kasnak is running (D-65), shown in Help ▸ About and Settings. */
export interface BuildInfo {
  /** Product version, e.g. "0.2.0" (the same number as the installer and Settings ▸ Apps). */
  version: string;
  /** Short git commit of the build, e.g. "dd8fa8b"; "dev" for an unstamped build. */
  commit: string;
  /** Build time, ISO 8601. */
  built: string;
}

/** A newer build offered by the update feed (D-68). */
export interface UpdateInfo {
  /** e.g. "0.3.1" */
  version: string;
  /** Release notes, when the feed has them. */
  notes?: string;
  /** Release date, when the feed has one. */
  date?: string;
}

/**
 * In-app updates (desktop, D-68). Updates are signed with Kasnak's update key; anything else is
 * refused before it runs.
 */
export interface UpdatesApi {
  /** Web: installing reloads the page. The UI keeps every open design first, and they open again by themselves. */
  reloads?: boolean;
  /** Ask the update feed. null = this is the newest version. Rejects when the feed can't be reached. */
  check(): Promise<UpdateInfo | null>;
  /**
   * Download the update found by the last `check`, verify its signature and install it: Kasnak
   * restarts as the new version (Windows: the program files are swapped in, no setup window).
   * `onProgress` gets the bytes so far and the total when known. Rejects on a failed download,
   * signature or swap (nothing changed).
   */
  install(onProgress?: (done: number, total: number | null) => void): Promise<void>;
}

/**
 * Window controls of a window without the system title bar (desktop on Windows, D-71): the app
 * draws its own title bar with the tabs and these buttons.
 */
export interface WindowApi {
  minimize(): Promise<void>;
  toggleMaximize(): Promise<void>;
  /** Ask the window to close; the host's close flow still asks about unsaved changes. */
  close(): Promise<void>;
  /** Move the window with the mouse button that is down now (call from a mousedown). */
  startDragging(): Promise<void>;
  isMaximized(): Promise<boolean>;
  /** Called with the new state whenever the window is maximized or restored; returns the unsubscribe function. */
  onMaximizedChange(listener: (maximized: boolean) => void): () => void;
}

/** A crash log (MA-15): plain text kept on this computer; Kasnak never sends it anywhere. */
export interface CrashLog {
  /** File name, e.g. "crash-2026-12-13T101530Z-0000000000.log". */
  name: string;
  /** Desktop: the full path (for `revealPath`). */
  path?: string;
  text: string;
}

export interface CrashStatus {
  /** OS name and version, e.g. "Windows 11 10.0.26100 (x86_64)". */
  os: string;
  /** Desktop: the crash logs folder (for `revealPath`). */
  folder?: string;
  /** The newest crash log, or null. */
  latest: CrashLog | null;
  /** The previous run closed unexpectedly (true once per crash). */
  uncleanExit: boolean;
}

/**
 * Crash logs for "Report a problem" (desktop, MA-15). The user's name in paths is replaced by
 * `<user>`. Without it (web) the UI keeps the last 10 errors in localStorage.
 */
export interface CrashApi {
  /** Write a crash log for a UI error (message and stack). */
  write(text: string): Promise<void>;
  status(): Promise<CrashStatus>;
}

/** One entry of a system menu bar menu (`HostApi.appMenu`). */
export type AppMenuItem =
  | {
      kind: 'action';
      /** Action id; choosing the item calls `onAction(id)`. */
      id: string;
      label: string;
      enabled: boolean;
      /** Set for on/off items (View ▸ Grid). */
      checked?: boolean;
      /** Key combo as the action registry writes it ('mod+shift+z'); shown and handled by the system. */
      keys?: string;
    }
  | { kind: 'separator' }
  /** The system's own clipboard commands: they reach text fields and the page's copy / paste events. */
  | { kind: 'native'; item: 'cut' | 'copy' | 'paste'; label: string };

export interface AppMenuSection {
  label: string;
  items: AppMenuItem[];
}

/** Words of the system menus the UI does not own (macOS app and Window menus), translated. */
export interface AppMenuWords {
  services: string;
  hide: string;
  hideOthers: string;
  showAll: string;
  quit: string;
  window: string;
  minimize: string;
  zoom: string;
  fullscreen: string;
}

/** The system menu bar (desktop on macOS). */
export interface AppMenuApi {
  /**
   * Replace the menu bar: an app menu (`app` items, then Services, Hide…, Quit), `menus` in order,
   * then a Window menu. Choosing an action item calls `onAction` with its id.
   */
  set(app: AppMenuItem[], menus: AppMenuSection[], words: AppMenuWords, onAction: (id: string) => void): Promise<void>;
}

/** Platform services (dialogs, settings, autosave). */
export interface HostApi {
  /** Optional (D-65): the running build. */
  buildInfo?: BuildInfo;
  /** Show an open dialog and read the chosen file. null = cancelled. */
  openFile(options: { title?: string; filters: FileFilter[] }): Promise<PickedFile | null>;
  /**
   * Save bytes. With `path` (desktop "Save" of a known file) write there without a dialog;
   * otherwise show a save dialog (desktop) or download (web). null = cancelled.
   */
  saveFile(options: {
    title?: string;
    defaultName: string;
    filters: FileFilter[];
    data: Uint8Array;
    path?: string;
  }): Promise<SavedFile | null>;
  /** Small persistent JSON settings (language, theme, last machine, recent files...). */
  loadSetting<T>(key: string): Promise<T | null>;
  saveSetting<T>(key: string, value: T): Promise<void>;
  /**
   * Store an autosave snapshot (.kas bytes). With tabs (D-39) pass the document's
   * `documentId` as `docKey` so each open document has its own autosave.
   */
  autosave(name: string, kas: Uint8Array, docKey?: string): Promise<void>;
  /** Autosave left by a session that did not close cleanly, if any (first one). */
  takeRecovery(): Promise<RecoveryInfo | null>;
  /** Forget the autosave of `docKey` (or the single legacy autosave when omitted). */
  clearRecovery(docKey?: string): Promise<void>;
  /** Optional (D-39): every autosave left by sessions that did not close cleanly. */
  takeRecoveries?(): Promise<(RecoveryInfo & { docKey: string })[]>;
  /**
   * Optional (D-39): files the OS asks the running app to open (second launch, file
   * association, dock/taskbar drop). The UI opens each in a new tab.
   */
  onOpenFiles?(listener: (files: PickedFile[]) => void): () => void;
  /**
   * Optional (D-121): is a real keyboard connected to this phone or tablet? Calls the listener with the
   * answer, and again when one is connected or removed. Without it, a computer has one and a touch screen none.
   */
  onKeyboard?(listener: (connected: boolean) => void): () => void;
  /** Open an external URL in the system browser. */
  openUrl(url: string): Promise<void>;
  /**
   * Optional (added wave 2): the file the app was launched with (command line / file
   * association), returned once and then null. The UI opens it through its normal open path
   * so the file name and path are kept for Save.
   */
  startupFile?(): Promise<PickedFile | null>;
  /** Optional (desktop, K3): the design library (D-52). */
  library?: LibraryApi;
  /** Optional (desktop, MC-05): removable drives for "Save to USB stick". */
  removableDrives?(): Promise<{ path: string; label: string }[]>;
  /** Optional (desktop): write bytes to a full path chosen earlier (export sets, USB targets). */
  writeFile?(path: string, data: Uint8Array): Promise<void>;
  /**
   * Optional (desktop): like `writeFile`, but never replaces a file: `rose.pes` exists →
   * `rose (2).pes`. Returns the path written (exports of several formats into a chosen folder).
   */
  writeNewFile?(path: string, data: Uint8Array): Promise<string>;
  /** Optional (desktop): reveal a file in the system file manager (export history, OU-14). */
  revealPath?(path: string): Promise<void>;
  /** Optional (phones and tablets, D-121): offer files to other apps through the system's share sheet. */
  shareFiles?(files: { name: string; data: Uint8Array }[]): Promise<void>;
  /** Optional (desktop): let the user choose a folder (conversion / USB destinations); null = cancelled. */
  pickFolder?(options?: { title?: string }): Promise<string | null>;
  /**
   * Optional (web, LT-23): open the personalisation mode (names list, preview, export) for the
   * design given as .kas bytes; the editor keeps its document.
   */
  openPersonalise?(kas: Uint8Array, name: string): Promise<void>;
  /** Optional: in-app updates. Desktop: signed downloads (D-68); web: a reload when the site has a newer version. */
  updates?: UpdatesApi;
  /** Optional (desktop on Windows, D-71): the window has no system title bar; the UI draws one. */
  window?: WindowApi;
  /** Optional (desktop on macOS): the menus live in the system menu bar; the UI hides its own. */
  appMenu?: AppMenuApi;
  /** Optional (desktop, MA-15): crash logs; the UI falls back to localStorage. */
  crashes?: CrashApi;
}

// ----- AI (desktop only) -----------------------------------------------------------------

export type AiProviderKind = 'open_ai_compatible' | 'anthropic' | 'gemini';

export interface AiProviderConfig {
  id: string;
  name: string;
  kind: AiProviderKind;
  base_url: string;
  model: string;
  vision_model: string | null;
  /** Runs on this computer: no cloud consent needed. */
  local: boolean;
  /** One-time cloud consent given. */
  consented: boolean;
}

/** Provider as listed by the app: config plus whether a key is stored in the keychain. */
export interface AiProvider extends AiProviderConfig {
  has_key: boolean;
}

export interface AiChatMessage {
  role: 'user' | 'assistant';
  content: string;
}

export interface AiTurn {
  reply: string;
  /** Proposed changes as one batch command; apply with EngineApi.apply (one undo step). */
  proposal: Command | null;
  changes: string[];
  usage: { input_tokens: number; output_tokens: number } | null;
}

export interface AiApi {
  /** Presets for the "Add provider" dialog (Ollama, LM Studio, OpenAI, Anthropic, Gemini). */
  presets(): Promise<AiProviderConfig[]>;
  providers(): Promise<AiProvider[]>;
  /** Create or update; apiKey: string = store in keychain, '' = delete key, null = keep. */
  saveProvider(config: AiProviderConfig, apiKey: string | null): Promise<AiProvider[]>;
  removeProvider(id: string): Promise<AiProvider[]>;
  testProvider(id: string): Promise<{ ok: boolean; message: string }>;
  listModels(id: string): Promise<string[]>;
  /** One assistant turn on the current document (not modified; see AiTurn.proposal). */
  chat(providerId: string, messages: AiChatMessage[], selection: ObjectId[]): Promise<AiTurn>;
  /**
   * Optional (AD-10): ask a vision model to improve auto-digitized regions (stitch type, angle,
   * order) using the source `image`. Returns a proposal like chat; nothing is applied.
   */
  suggestRegions?(providerId: string, image: Uint8Array, regions: ObjectId[]): Promise<AiTurn>;
}

// ----- MCP: let external AI apps use Kasnak (D-32) ---------------------------------------

/** One recent tool call made by an external AI app. */
export interface McpActivity {
  /** RFC 3339 time. */
  at: string;
  tool: string;
  ok: boolean;
  /** Undo label of the change, if the tool changed the design. */
  change: string | null;
}

export interface McpStatus {
  /** Desktop: local MCP server (Streamable HTTP + stdio bridge). Web: WebMCP in the page. */
  transport: 'http' | 'webmcp';
  /** Server running / tools registered. */
  enabled: boolean;
  /** Desktop: always true. Web: the browser exposes navigator.modelContext. */
  available: boolean;
  /** Desktop: endpoint, e.g. "http://127.0.0.1:47123/mcp". */
  url: string | null;
  /** Desktop: bearer token AI apps must send. */
  token: string | null;
  /** Ready-to-paste client configurations (e.g. Claude Desktop, Claude Code, generic). */
  snippets: { client: string; text: string }[];
  /** Most recent tool calls, newest first (max ~50). */
  activity: McpActivity[];
}

export interface McpApi {
  status(): Promise<McpStatus>;
  /** Off by default; the user turns it on in Settings. */
  setEnabled(enabled: boolean): Promise<McpStatus>;
  /** Desktop: new token (disconnects clients using the old one). Web: no-op. */
  regenerateToken(): Promise<McpStatus>;
}

/** The document changed outside the UI's own commands (MCP tool call, engine restart…). */
export interface DocumentChangedEvent {
  revision: number;
  source: 'mcp' | 'engine-restart' | 'external';
  /** Short description, e.g. the undo label or tool name. */
  label: string | null;
}

// ----- engine ----------------------------------------------------------------------------

export interface EngineApi {
  /** 'mobile' (D-121): the desktop's engine on a phone or tablet. */
  readonly platform: 'desktop' | 'web' | 'mobile';
  readonly features: Features;
  readonly host: HostApi;
  /** null when features.ai is false. */
  readonly ai: AiApi | null;
  /** Optional (D-32): MCP access for external AI apps; undefined/null = not offered. */
  readonly mcp?: McpApi | null;
  /**
   * Optional (D-32): subscribe to document changes made outside the UI's own commands. The UI
   * re-reads design()/state() and refreshes. Returns an unsubscribe function.
   */
  onDocumentChanged?(listener: (event: DocumentChangedEvent) => void): () => void;

  // ----- multiple documents / tabs (D-39) -----
  /** Optional: stable id of this document (used as autosave docKey). */
  readonly documentId?: string;
  /**
   * Optional: a new, independent document (empty design, own undo history) sharing this
   * engine's host, ai and mcp. The UI opens one per tab.
   */
  createDocument?(): Promise<EngineApi>;
  /** Optional: this document became the active tab (MCP acts on it; window title). */
  activate?(): Promise<void>;
  /** Optional: close this document and free its engine. Never called on the last open one. */
  closeDocument?(): Promise<void>;
  /**
   * Optional: every document the host keeps alive (e.g. after a webview reload), active one
   * first, so the UI can re-attach all tabs.
   */
  listDocuments?(): Promise<EngineApi[]>;
  /** Optional: the UI's current selection in this document (MCP tools use it as "this"). */
  setSelection?(ids: ObjectId[]): Promise<void>;

  // document
  state(): Promise<DocState>;
  design(): Promise<Design>;
  newDesign(): Promise<DocState>;
  apply(command: Command): Promise<DocState>;
  undo(): Promise<DocState>;
  redo(): Promise<DocState>;
  /** Reorder objects to minimise color changes and travel (one undo step). */
  autoSequence(): Promise<DocState>;

  // stitches & analysis
  pattern(): Promise<PatternData>;
  /** Pattern as it would be after `command`, without changing the document. */
  previewPattern(command: Command): Promise<PatternData>;
  /** One object's stitches (binary format, color block 0). */
  objectStitches(id: ObjectId): Promise<ArrayBuffer>;
  /** Flattened outlines in design coordinates for the editing overlay. */
  objectOutlines(id: ObjectId): Promise<Polyline[]>;
  objectBounds(): Promise<Record<ObjectId, Rect>>;
  hitTest(point: Point, tolerance: number): Promise<ObjectId | null>;
  objectsInRect(rect: Rect): Promise<ObjectId[]>;
  stats(): Promise<DesignStats>;
  validate(): Promise<Warning[]>;

  // catalogs
  machines(): Promise<MachineProfile[]>;
  fabrics(): Promise<FabricProfile[]>;
  threadCharts(): Promise<ThreadChart[]>;
  fonts(): Promise<FontList>;

  // files
  /** .kas replaces the document; .svg and machine files are added. Returns new object ids. */
  openFile(fileName: string, bytes: Uint8Array, options?: MachineImportOptions): Promise<ObjectId[]>;
  saveKas(): Promise<Uint8Array>;
  exportMachine(format: Format, options?: ExportOptions): Promise<Uint8Array>;
  renderPng(options: Partial<RenderOptions>): Promise<Uint8Array>;
  importSvg(svg: string, options: Partial<SvgImportOptions>): Promise<ObjectId[]>;
  /** Desktop only (features.autoDigitize). */
  autoDigitize(image: Uint8Array, options: Partial<AutoDigitizeOptions>): Promise<ObjectId[]>;
  /**
   * Optional (added wave 1): analyse an image for the digitize dialog — detected background,
   * suggested color count, main colors. Undefined when the adapter does not provide it.
   */
  analyzeImage?(image: Uint8Array): Promise<ImageInfo>;
  /**
   * Optional (D-34): read an EMB file's preview and metadata. The design data inside EMB is
   * encrypted by its vendor and is never read; the UI explains how to export stitches instead.
   */
  readEmb?(bytes: Uint8Array): Promise<EmbInfo>;

  // ----- tracing backdrop (D-36) -----
  /**
   * Optional: store image bytes (PNG/JPEG/WebP/BMP) as a design asset; returns its
   * content-addressed asset name. Saved inside the .kas. Not an undo step by itself — place it
   * with apply({ type: 'set_backdrop', backdrop: { asset, ... } }).
   * Since K4 (D-55) it also takes fonts (.kasfont from convertFont, TrueType / OpenType): the name
   * is `font-<16 hex>.<ext>`, used as `{ source: 'embedded', asset }`; text waiting for it regenerates.
   */
  putAsset?(bytes: Uint8Array, fileName: string): Promise<string>;
  /** Optional: an asset's bytes (e.g. to display the backdrop image). */
  getAsset?(name: string): Promise<Uint8Array>;
  /**
   * Optional (desktop, features.autoDigitize): digitize only the backdrop region around
   * `point` (design mm) — similar colours connected to the clicked pixel. One undo step.
   */
  digitizeBackdropRegion?(
    point: Point,
    options: Partial<AutoDigitizeOptions> & { tolerance?: number },
  ): Promise<ObjectId[]>;

  // ----- wave K1 / K2 (D-46) -----
  /**
   * Optional: colour-reduction preview for the image dialog (AD-04), using the same crop /
   * adjustment / colour options as autoDigitize. Fast enough to call on slider changes
   * (debounced). Desktop and web.
   */
  previewColors?(image: Uint8Array, options: Partial<AutoDigitizeOptions>): Promise<ColorPreview>;
  /** Optional: shape geometry operations (AR-09…AR-16, IN-15/16). Pure: nothing is changed. */
  geometry?: GeometryApi;
  /**
   * Optional: thread-layer coverage of the whole design (CV-23 density map). `cell` in mm
   * (0.5–5); the engine may enlarge it to stay under ~1 M cells.
   */
  densityGrid?(cell: number): Promise<DensityGrid>;

  // ----- wave K3 (D-49…D-52) -----
  /** Optional: a printable PDF (worksheet, approval sheet, true-size placement print). */
  report?(request: ReportRequest): Promise<Uint8Array>;
  /** Optional: SVG / DXF of outlines, stitch lines or appliqué cut pieces (OU-11, AP-05). */
  exportVector?(options: VectorExportOptions): Promise<Uint8Array>;
  /** Optional: import PDF / AI vector artwork like SVG (IO-02). One undo step. */
  importVector?(fileName: string, bytes: Uint8Array, options: Partial<SvgImportOptions>): Promise<ObjectId[]>;
  /**
   * Optional: the user's own thread charts (CO-05, D-51) for this session, so engine calls that
   * take a chart id (auto-digitize, import options, reports) also find them. Replaces the list.
   */
  setUserCharts?(charts: ThreadChart[]): Promise<void>;
  /**
   * Optional (D-53): "Update to current defaults" — sets the defaults version and moves values the
   * user never changed (old fixed satin density, old lock stitches) to the new defaults. One undo step.
   */
  upgradeDefaults?(): Promise<DocState>;
  /**
   * Optional (D-81): run the thread-layer cap over `ids` (empty = the whole design) so no spot is
   * over 6 layers deep. One undo step "Reduce thread stacks"; none when nothing changes. The engine
   * keeps the change only when it lowers the stacks.
   */
  reduceThreadStacks?(ids: ObjectId[]): Promise<DocState>;
  // ----- waves K4 / K5 (D-54…D-61) -----
  /** Optional: size range, characters and kind of a font (LT-02, LT-15, LT-16). */
  fontInfo?(font: FontRef): Promise<FontInfo>;
  /** Optional (LT-18): replace a text object by its letters as ordinary objects; one undo step. */
  textToObjects?(id: ObjectId): Promise<DocState>;
  /** Optional (MA-16): replace a satin path (or a text's satin letters) by the two-rail columns it is sewn as, grouped; one undo step. */
  breakIntoColumns?(id: ObjectId): Promise<DocState>;
  /**
   * Optional (LT-04, D-55): convert a TrueType / OpenType font into a Kasnak embroidery font
   * (.kasfont bytes) with automatic fixes; the user is responsible for the font's licence.
   */
  convertFont?(fileName: string, bytes: Uint8Array): Promise<{ kasfont: Uint8Array; name: string; notes: string[] }>;
  /**
   * Optional (LT-22, D-56): one machine file per roster row (`combined` false) or one file with a
   * stop between the rows (`combined` true).
   */
  exportRoster?(format: Format, options: { combined: boolean; colorway?: number | null }): Promise<NamedFile[]>;
  /** Optional (D-58): how the design splits over its hoopings. */
  hoopingPlan?(preview?: { hoopings?: Hooping[]; settings?: HoopingSettings }): Promise<HoopingPlan>;
  /** Optional (D-58): the stitch stream of one hooping (with its registration marks and basting), for the simulator. */
  hoopingPattern?(index: number): Promise<PatternData>;
  /** Optional (LT-10): where each letter of a text object sits (design mm), for the letter handles. */
  glyphLayout?(id: ObjectId): Promise<GlyphPlacement[]>;
  /** Optional (D-58): one machine file per hooping, in sewing order. */
  exportHoopings?(format: Format, options?: ExportOptions): Promise<NamedFile[]>;
  /** Optional (SM-04): split an object at the stitch nearest `point`; one undo step. */
  splitObjectAt?(id: ObjectId, point: Point): Promise<DocState>;
  /** Optional (AP-06): resolve overlapping appliqués and batch their stages; one undo step. */
  batchApplique?(ids: ObjectId[]): Promise<DocState>;
  /** Optional (D-60): built-in motifs and fill patterns for pickers. */
  builtinMotifs?(): Promise<MotifInfo[]>;
  /** Optional (D-60): make a motif from a run object's lines (normalised); not applied. */
  motifFromObject?(id: ObjectId): Promise<Motif>;
  /** Optional: what the import options changed when the last machine file was opened (IO-07); null otherwise. */
  lastImportReport?(): Promise<ImportReport | null>;
  /** Optional: read a user thread chart from CSV or .kasthreads (CO-05). Pure. */
  parseThreadChart?(fileName: string, bytes: Uint8Array): Promise<ImportedChart>;
  /** Optional: nearest thread of chart `toId` for every thread of chart `fromId` (CO-06; user charts included). */
  conversionTable?(fromId: string, toId: string): Promise<ConversionRow[]>;

  // ----- wave Z (D-66) -----
  /**
   * Optional: make the design quicker to sew (fewer threads, no tiny details, fewer trims).
   * Pure: returns the commands (apply them as one `batch`) and the totals before / after.
   */
  simplifyDesign?(options: SimplifyOptions): Promise<SimplifyResult>;
  /**
   * Optional (D-118): turn stitches imported from a machine file (`ids`, empty = all that can be
   * converted) into satin, fill and running objects. Pure: returns what was found and the commands
   * (apply them as one `batch`); each original stays in the design, hidden, before what it became.
   */
  convertStitches?(ids: ObjectId[]): Promise<ConvertStitchesResult>;
  /**
   * Optional: test swatches of object `id`: copies in a grid with one setting stepped from
   * `from` to `to`, each labelled with its value. Pure: returns the commands to apply as one `batch`.
   */
  makeSwatches?(id: ObjectId, options: SwatchOptions): Promise<Command[]>;
  /** Optional: stitch-quality measurement of the current design's stitches. */
  measure?(): Promise<StitchMetrics>;
  /** Optional: every trim of the current pattern with where and why. */
  cuts?(): Promise<CutInfo[]>;

  // ----- D-96 -----
  /**
   * Optional: the stitching the finished piece shows, for the Final look view. Every visible
   * object generated without underlay, in sewing order, joined by jumps: no travel, lock stitches
   * or trims (colour blocks as the threads change). `command` as in `previewPattern` (the active
   * colourway's palette). Drawing only: never planned, exported or counted.
   */
  topPattern?(command?: Command | null): Promise<PatternData>;
}

/** Options of `simplifyDesign`; a missing / null field leaves that aspect alone. */
export interface SimplifyOptions {
  /** Merge the most alike threads until this many remain (each pair keeps the thread that sews more). */
  threads?: number | null;
  /** Remove details (objects) smaller than this in both directions (mm). */
  min_detail_mm?: number | null;
  /** Sew same-colour gaps up to this length instead of trimming (sets `travel_threshold`, mm). */
  connect_mm?: number | null;
  /** Sew each thread together (auto-sequence by colour, keeping layering). */
  group_threads?: boolean;
  /** Unite touching shapes of one thread: none, only those sewn the same way, or all. */
  unite?: 'none' | 'same_type' | 'all';
}

export interface SimplifyTotals {
  threads: number;
  color_changes: number;
  trims: number;
  stitches: number;
  /** Sewing time (s), the stats time model. */
  time_s: number;
}

export interface SimplifyResult {
  before: SimplifyTotals;
  after: SimplifyTotals;
  /** Apply as one `batch`; empty when nothing would change. */
  commands: Command[];
}

/** What `convertStitches` found (D-118). Needle drops are counted in the imported stitches. */
export interface ConvertStitchesReport {
  satins: number;
  fills: number;
  runs: number;
  triple_runs: number;
  /** Pieces kept as stitches (not recognised). */
  kept: number;
  /** Needle drops read. */
  stitches: number;
  /** Needle drops of underlay, travel, tie-ins and connections left out (Kasnak sews its own). */
  dropped: number;
  /** Needle drops kept as stitches. */
  kept_stitches: number;
}

export interface ConvertStitchesResult {
  /** Imported objects that would be converted. */
  objects: number;
  report: ConvertStitchesReport;
  /** Apply as one `batch`; empty when there is nothing to convert. */
  commands: Command[];
}

/** Options of `makeSwatches`. */
export interface SwatchOptions {
  /** The setting stepped across the swatches. */
  param: 'spacing' | 'stitch_length' | 'pull_comp' | 'width' | 'angle' | 'lean';
  from: number;
  to: number;
  /** Number of swatches (2–25). */
  steps: number;
  /** Swatches per row; default: as square as possible. */
  columns?: number;
  /** Gap between swatches (mm); default 5. */
  gap_mm?: number;
  /** Label each swatch with its value as running-stitch text; default true. */
  labels?: boolean;
}

/**
 * Stitch-quality measurement (wave Z; the same definitions as `kasnak measure`,
 * docs/quality/benchmark-method.md). Lengths in mm, areas in mm², time in s. The engine
 * fills what it measures; the authoritative field list is the kasnak-measure crate.
 */
export interface StitchMetrics {
  needle_drops: number;
  /** British spelling, as the crate serialises it. */
  colour_changes: number;
  stops: number;
  trims: number;
  trims_at_block_end: number;
  jumps: number;
  /** Running stitches between parts that no later stitching covers. */
  visible_travel_mm: number;
  /** Stitches under 0.4 mm. */
  short_stitches: number;
  /** Stitches over 12 mm. */
  long_stitches: number;
  /** §1 home-machine time model. */
  sewing_time_s: number;
  width_mm: number;
  height_mm: number;
  /** connectors, locks, stitch_length, density, satin_pile, satin_spacing, fill, shape, …: see the crate. */
  [key: string]: unknown;
}

/** One trim: where it is in the pattern and why it is there. */
export interface CutInfo {
  /** Index into pattern().stitches. */
  at: number;
  x: number;
  y: number;
  reason: 'colour_change' | 'end' | 'forced_by_object' | 'between_letters' | 'gap' | 'short_gap';
  /** Length of the gap the cut bridges (mm). */
  gap_mm: number;
  /** Locked on both sides. */
  locked: boolean;
}

// ----- design library (desktop host, LB-01…LB-11, D-52) -------------------------------------

/** One design file found in a library folder. Metadata comes from .kas metadata (D-31) or the machine file. */
export interface LibraryEntry {
  path: string;
  name: string;
  /** Lower-case extension without dot. */
  ext: string;
  size_bytes: number;
  /** RFC 3339. */
  modified: string;
  width_mm: number | null;
  height_mm: number | null;
  stitch_count: number | null;
  color_count: number | null;
  threads: Thread[];
  machine: string | null;
  hoop: string | null;
  /** Error text when the file could not be read. */
  error: string | null;
}

export interface ConvertResult {
  path: string;
  /** Written file, or null on error. */
  output: string | null;
  error: string | null;
}

export interface LibraryApi {
  /** Watched folders. */
  folders(): Promise<string[]>;
  /** Ask the user for a folder and add it; null = cancelled. */
  addFolder(): Promise<string | null>;
  removeFolder(path: string): Promise<void>;
  /** Optional (D-73): designs opened or saved in Kasnak, newest first (those that still exist). */
  recent?(): Promise<LibraryEntry[]>;
  /**
   * Optional (D-73): watch the folder of a recent design without the folder dialog (the user chose
   * it by opening or saving there). Any other folder is refused. Returns the folder.
   */
  addRecentFolder?(path: string): Promise<string | null>;
  /** Scan watched folders (or one folder), recursively; progress via the optional callback. */
  scan(folder?: string, onProgress?: (done: number, total: number) => void): Promise<LibraryEntry[]>;
  /** JPEG/PNG thumbnail of a design file (from the .kas thumbnail or rendered), or null. */
  thumbnail(path: string, sizePx: number): Promise<Uint8Array | null>;
  /** Read a file for opening in a tab. */
  open(path: string): Promise<PickedFile>;
  /** Batch-convert files to a machine format (LB-03); output next to each file or in `outDir`. */
  convert(
    paths: string[],
    format: Format,
    options?: { outDir?: string; machine?: string; import?: MachineImportOptions },
    onProgress?: (done: number, total: number) => void,
  ): Promise<ConvertResult[]>;
  /** PDF contact sheet of the files (LB-04). */
  contactSheet(paths: string[], options?: { page?: 'a4' | 'letter'; language?: 'en' | 'tr' }): Promise<Uint8Array>;
  /** Reveal a file or folder in the system file manager. */
  reveal(path: string): Promise<void>;
}

/**
 * Geometry operations used by the shaping commands. All inputs and outputs are in design mm;
 * results use corner nodes only (curves are flattened, 0.05 mm tolerance; refit with
 * `simplify(result, 0.05)` if smooth nodes are wanted). They change nothing: the UI applies
 * results with normal commands (one undo step per action).
 *
 * Every area result is cleaned (D-47): nodes closer than 0.01 mm merged, collinear nodes removed,
 * islands and holes under 0.3 mm² or thinner than 0.1 mm dropped, outer rings clockwise and holes
 * counter-clockwise. Invalid input rejects with an English message.
 */
export interface GeometryApi {
  /**
   * The area covered by objects as one closed path (outer outlines + holes), transforms applied:
   * closed shapes by their outline, columns by the area between the rails, open lines by their
   * stroke (run: 0.5 mm, satin line: its width), text by its glyph areas.
   */
  outline(ids: ObjectId[]): Promise<Path>;
  boolean(op: BoolOp, a: Path, b: Path): Promise<Path>;
  /** Grow (> 0) or shrink (< 0) closed areas; open subpaths become stroke outlines. */
  offset(path: Path, distance: number, join?: JoinStyle): Promise<Path>;
  /** Fewer nodes within `tolerance` mm; curves are refitted as smooth nodes where possible. */
  simplify(path: Path, tolerance: number): Promise<Path>;
  /** Separate islands: one path per outer outline with its own holes (AR-14, IN-16). */
  breakApart(path: Path): Promise<Path[]>;
  /**
   * Split overlapping areas into adjoining pieces, front (last) on top; pieces overlap by
   * `overlap` mm (AR-12). Returns exactly one path per input, same order (a piece may hold
   * several islands; uncovered inputs come back with their original nodes).
   */
  divide(paths: Path[], overlap: number): Promise<Path[]>;
  /**
   * Cut a closed or open path along a polyline; closed pieces overlap by `overlap` mm (AR-15).
   * Returns `[input]` (cleaned) when the line cuts nothing.
   */
  knife(path: Path, line: Point[], overlap: number): Promise<Path[]>;
}

/** Preview and metadata of an EMB file (D-34). */
export interface EmbInfo {
  title: string | null;
  author: string | null;
  subject: string | null;
  comments: string | null;
  /** JPEG bytes of the embedded design preview, if present. */
  previewJpeg: Uint8Array | null;
}
