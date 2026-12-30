// The controller: every engine interaction goes through here. It serialises document commands,
// mirrors the engine state into the store after each change, runs live previews, file
// operations, autosave and the AI assistant flow. Components call controller methods and read
// the store; they never call the engine directly for document changes.

import type { i18n as I18n, TFunction } from 'i18next';
import { coarsePointer } from '../app/device';
import { matchLanguage } from '../i18n';
import {
  FORMATS,
  defaultStitch,
  defaultTextSpec,
  newId,
  newObject,
  type StitchKind,
  type AiChatMessage,
  type AiProviderConfig,
  type AutoDigitizeOptions,
  type Command,
  type DocumentChangedEvent,
  type Design,
  type DesignSettings,
  type EngineApi,
  type FileFilter,
  type Format,
  type KObject,
  type ObjectId,
  type PatternData,
  type Rect,
  type RenderOptions,
  type SvgImportOptions,
  type Thread,
  type Warning,
} from '@kasnak/engine-api';
import type { Backdrop, EmbInfo, Point } from '@kasnak/engine-api';
import { fitBackdrop, sameBackdrop } from '../lib/backdrop';
import { blockRanges, buildTimeline, needleAt, objectAt, objectRanges, progressAt, simEvents, timeAt, timeModelFor, type BlockRange, type SimEvent, type Timeline } from '../lib/sim';
import { decodeBuffer, type DecodedStitches } from '../lib/stitchBuffer';
import { NEW_FILL_KINDS, NEW_LINE_KINDS, stitchForNew, type NewFillKind, type NewLineKind } from '../lib/newStitch';
import { outlineOptions, sanitizeDigitizePrefs, type DigitizePrefs } from '../lib/digitizePrefs';
import { imageMime, imageSize } from '../lib/image';
import { centringDelta, makeClipboard, parseClipboard, pasteCommands, serializeClipboard } from '../lib/clipboard';
// ui-arrange (K1): groups (D-43) in selection and clipboard, paste after the selection (SE-07)
import { arrangeSelect, clipboardGroups, copyGroupsCommand, enterGroupAt, toggleUnit } from '../arrange/groups';
import { duplicateSelection as arrangeDuplicate, placeAfterSelection } from '../arrange/selection';
import type { Tool } from '../tools/types';
import { cmdLabel, displayLabel } from '../app/labels';
import { baseName, errorMessage, extension, safeFileStem } from '../lib/format';
import { rectCenter, rectContainsPoint, translation, unionRects } from '../lib/geometry';
import { rectanglePath } from '../lib/shapes';
import { borderThread, canAddBorder, cloneObjects, makePathObject, nextName, IMPORTED_SCALE_LIMIT, importedScaleChange, objectById, removeThreadPlan, reorderIds } from '../lib/objects';
import { concatBuffers } from '../lib/stitchBuffer';
// ui-shell (K1 image track)
import { regionOptions, regionRefusalToast } from '../shell/imageTrack';
// ui-production (K3): colourway view, palette followers (D-49), new-object defaults, export options / history, AI improve
import * as production from '../production/hooks';
// ui-decor (K5): linked-copy followers (D-59), motif of new motif objects (D-60)
import { decorFollowers, decorNewStitch } from '../decor/install';
import { markNewText } from '../lettering/fonts';
import type { AiTurn } from '@kasnak/engine-api';
// ui-library (K3): machine-file import options (IO-07), PDF / AI import (IO-02), readable formats (OU-02)
import type { LibraryHooks } from '../library/types';
import { READABLE_MACHINE_EXTENSIONS } from '@kasnak/engine-api';
import { fitRect, zoomAt, PX_PER_MM } from '../lib/view';
import {
  blankDocSnapshot,
  currentHoop,
  currentMachine,
  docSnapshot,
  documentName,
  isDirty,
  isGenericName,
  suggestedStem,
  type ClipboardData,
  type DocSnapshot,
  type RecoveryItem,
  type TabInfo,
  type AppState,
  type AppStore,
  type ConfirmChoice,
  type DialogState,
  type Language,
  type ThemePref,
  type Toast,
  type UiStyle,
  UI_STYLES,
  type ToolId,
  FABRIC_COLORS,
  pickHoop,
} from './store';

/** Tools that place points until Enter ends the path. */
export const FINISH_TOOLS: ReadonlySet<ToolId> = new Set(['line', 'satin', 'pen', 'closedShape', 'openShape', 'column', 'hole', 'manual', 'applique', 'region', 'ring', 'knife']);

export const SETTINGS = {
  language: 'ui.language',
  theme: 'ui.theme',
  uiStyle: 'ui.style',
  firstRun: 'ui.firstRunDone',
  machine: 'ui.defaultMachine',
  grid: 'ui.showGrid',
  rulers: 'ui.showRulers',
  jumps: 'ui.showJumps',
  renderMode: 'ui.renderMode',
  aiProvider: 'ai.provider',
  sequenceOpen: 'ui.sequenceOpen',
  fabricColor: 'ui.fabricColor',
  newFill: 'ui.newFill',
  newLine: 'ui.newLine',
  newLineWidth: 'ui.newLineWidth',
  digitize: 'ui.digitize',
} as const;

/** English names of the engine's default palette (kasnak-core defaults), localised for new documents. */
export const DEFAULT_THREAD_NAMES = ['Black', 'White', 'Red', 'Royal Blue', 'Green', 'Yellow', 'Orange', 'Purple', 'Brown', 'Grey'];

const AUTOSAVE_MS = 60_000;
/** Web: a page can be reloaded or closed at any moment, so a change is autosaved within this time. */
export const AUTOSAVE_SOON_MS = 2000;
// ui-library (K3, OU-02): every machine format the engine reads (new formats appear automatically)
const MACHINE_EXTS = READABLE_MACHINE_EXTENSIONS;

interface ExecOptions {
  /** Select these ids after the command (default: keep the selection). */
  select?: ObjectId[];
  /** Ends a live preview gesture. */
  endPreview?: boolean;
  /** Don't toast on error (caller handles it). */
  quiet?: boolean;
}

/** Simulation data of the current pattern (D-41). */
export interface SimData {
  decoded: DecodedStitches;
  timeline: Timeline;
  events: SimEvent[];
  blocks: BlockRange[];
}

/** Where a paste lands: offset next to the copy / centred in the view ("auto") or in place. */
export type PasteMode = 'auto' | 'inPlace';

/** One open document (tab, D-39). The active one's data lives in the store; others in `snap`. */
interface DocSession {
  id: string;
  engine: EngineApi;
  /** Document slices while the tab is inactive (null while active). */
  snap: DocSnapshot | null;
  lastAutosaveRevision: number;
  /** Revision whose pattern / bounds / stats are in the mirror. */
  heavyRevision: number;
  /** Changed while inactive (MCP, engine restart): re-read on activation. */
  stale: boolean;
  /** The view follows "fit" (hoop + design) until the user zooms or pans (UX F4). */
  autoFit: boolean;
  /** Re-attached after a reload (listDocuments): fit the view once its data has loaded. */
  fitOnLoad?: boolean;
  unsubscribe: (() => void) | null;
}

export class Controller {
  /** The engine the app was created with: host, AI, MCP and features (shared by every tab). */
  readonly root: EngineApi;
  readonly store: AppStore;
  private sessions: DocSession[] = [];
  private current!: DocSession;
  private sessionCounter = 0;
  private unsubscribeOpenFiles: (() => void) | null = null;
  private unsubscribeKeyboard: (() => void) | null = null;
  private pasteTimer: ReturnType<typeof setTimeout> | null = null;
  private pasteMode: PasteMode = 'auto';
  /** Data a keyboard copy/cut put on the app clipboard; the following copy event writes it to the system clipboard. */
  pendingSystemCopy: ClipboardData | null = null;
  private i18n: I18n;
  private queue: Promise<unknown> = Promise.resolve();
  private refreshGen = 0;
  private selectionGen = 0;
  private previewGen = 0;
  private previewInflight = false;
  private previewNext: Command | null = null;
  private previewActive = false;
  private toastId = 0;
  private aiMsgId = 0;
  private autosaveTimer: ReturnType<typeof setInterval> | null = null;
  private stopAutosaveSoon: (() => void) | null = null;
  /** The page is about to reload with every design kept: no "leave site?" question. */
  reloading = false;
  private hoverGen = 0;
  private disposed = false;
  private initGen = 0;
  /** The tool currently driving the canvas (set by <CanvasView/>). */
  activeTool: Tool | null = null;
  /** Command count of the stitch layer (simulator), set by <CanvasView/>. */
  rendererCommandCount: (() => number) | null = null;
  /** Last pointer position over the canvas (world mm). */
  pointerWorld: Point | null = null;
  /** ui-library (K3): machine-file import options (IO-07) and PDF / AI import (IO-02); set by installLibrary. */
  libraryHooks: LibraryHooks | null = null;

  constructor(engine: EngineApi, store: AppStore, i18n: I18n) {
    this.root = engine;
    this.store = store;
    this.i18n = i18n;
    const first = this.makeSession(engine);
    this.sessions = [first];
    this.current = first;
    store.setState({ tabs: [this.tabInfo(first)], activeTab: first.id });
    // The tracing image follows the document's backdrop asset (also across tabs).
    store.subscribe((s, prev) => {
      const asset = s.design?.backdrop?.asset ?? null;
      if (asset !== (prev.design?.backdrop?.asset ?? null)) void this.loadBackdropImage(asset);
    });
    // The engine knows the UI selection (MCP tools act on "this object").
    store.subscribe((s, prev) => {
      if (s.selection !== prev.selection && this.engine.setSelection) void this.engine.setSelection(s.selection).catch(() => undefined);
    });
    // Refit when the canvas size changes, until the user zooms or pans (UX F4).
    store.subscribe((s, prev) => {
      if (s.viewport !== prev.viewport && this.current.autoFit && s.ready) this.zoomToFit();
    });
    // Keep the active tab's name / dirty dot / path in the tab list current.
    store.subscribe((s, prev) => {
      if (s.design === prev.design && s.file === prev.file && s.doc === prev.doc && s.savedRevision === prev.savedRevision) return;
      const i = s.tabs.findIndex((x) => x.id === this.current.id);
      if (i < 0) return;
      const info = this.tabInfo(this.current);
      const old = s.tabs[i];
      if (old.title === info.title && old.dirty === info.dirty && old.path === info.path) return;
      const tabs = s.tabs.slice();
      tabs[i] = info;
      store.setState({ tabs });
    });
  }

  /** The active document's engine. */
  get engine(): EngineApi {
    return this.current.engine;
  }

  /** Several documents at once (D-39): the engine can create documents. */
  get tabsSupported(): boolean {
    return typeof this.root.createDocument === 'function';
  }

  get t(): TFunction {
    return this.i18n.t.bind(this.i18n) as TFunction;
  }

  private get s(): AppState {
    return this.store.getState();
  }

  private set(partial: Partial<AppState>): void {
    if (!this.disposed) this.store.setState(partial);
  }

  // ----- lifecycle -------------------------------------------------------------------------

  async init(): Promise<void> {
    // StrictMode mounts twice: a newer init() supersedes an older one still running.
    this.disposed = false;
    const gen = ++this.initGen;
    const stale = () => gen !== this.initGen || this.disposed;
    const host = this.engine.host;
    const load = async <T>(key: string): Promise<T | null> => {
      try {
        return await host.loadSetting<T>(key);
      } catch {
        return null;
      }
    };
    const [newFill, newLine, newLineWidth, digitizePrefs] = await Promise.all([
      load<NewFillKind>(SETTINGS.newFill),
      load<NewLineKind>(SETTINGS.newLine),
      load<number>(SETTINGS.newLineWidth),
      load<unknown>(SETTINGS.digitize),
    ]);
    const [language, theme, grid, rulers, jumps, renderMode, firstRun, aiProvider, seqOpen, defaultMachine, fabricColor, uiStyle] = await Promise.all([
      load<Language>(SETTINGS.language),
      load<ThemePref>(SETTINGS.theme),
      load<boolean>(SETTINGS.grid),
      load<boolean>(SETTINGS.rulers),
      load<boolean>(SETTINGS.jumps),
      load<'flat' | 'realistic'>(SETTINGS.renderMode),
      load<boolean>(SETTINGS.firstRun),
      load<string>(SETTINGS.aiProvider),
      load<boolean>(SETTINGS.sequenceOpen),
      load<string>(SETTINGS.machine),
      load<string>(SETTINGS.fabricColor),
      load<UiStyle>(SETTINGS.uiStyle),
    ]);
    if (stale()) return;
    // the stored choice, else the system / browser language when it is one of ours; the first start on a phone or
    // tablet is in English and asks (D-121)
    const lang: Language = matchLanguage(language) ?? (this.engine.platform === 'mobile' && !firstRun ? null : matchLanguage(navigatorLanguage())) ?? 'en';
    await this.i18n.changeLanguage(lang);
    this.set({
      language: lang,
      theme: theme ?? 'system',
      // with large touch targets the studio tool bar is longer than a tablet's screen (D-121)
      uiStyle: uiStyle && UI_STYLES.includes(uiStyle) ? uiStyle : coarsePointer() ? 'guided' : 'studio',
      showGrid: grid ?? true,
      showRulers: rulers ?? !this.store.getState().phone,
      showJumps: jumps ?? false,
      renderMode: renderMode === 'realistic' && this.engine.features.realisticRender ? 'realistic' : 'flat',
      aiProviderId: aiProvider,
      // Phones start with the sewing order and the properties sheet folded (UX F27).
      sequenceOpen: this.store.getState().phone ? false : (seqOpen ?? true),
      propsCollapsed: !!this.store.getState().phone,
      defaultMachine,
      fabricColor: fabricColor ?? FABRIC_COLORS[0].color,
      // ui-production (K3, CO-08): the old view preference is the fabric of designs that have none
      fabricDefault: fabricColor ?? FABRIC_COLORS[0].color,
      newFill: newFill && NEW_FILL_KINDS.includes(newFill) ? newFill : 'fill',
      newLine: newLine && NEW_LINE_KINDS.includes(newLine) ? newLine : 'run',
      newLineWidth: typeof newLineWidth === 'number' && newLineWidth > 0 ? newLineWidth : 3,
      digitizePrefs: sanitizeDigitizePrefs(digitizePrefs),
    });

    try {
      const [machines, fabrics, charts, fonts] = await Promise.all([
        this.engine.machines(),
        this.engine.fabrics(),
        this.engine.threadCharts().catch(() => []),
        this.engine.fonts().catch(() => ({ builtin: [], system: [] })),
      ]);
      this.set({
        machines,
        fabrics,
        charts,
        fonts: this.engine.features.systemFonts ? fonts : { builtin: fonts.builtin, system: [] },
      });
    } catch (e) {
      this.toast('error', this.t('errors.engine', { message: errorMessage(e) }));
    }

    if (stale()) return;
    // After a webview reload the host may keep several documents alive: re-attach them as tabs.
    await this.reattachDocuments();
    if (stale()) return;
    // The engine's initial document gets the user's defaults (no undo step), then input is on.
    const fresh = await this.run(() => this.setupFreshDocument());
    if (!fresh) {
      // The engine already holds a document (e.g. reloaded host): mirror it as saved.
      const doc = await this.engine.state();
      await this.syncDocument(doc);
      this.set({ savedRevision: doc.revision });
    }
    if (stale()) return;
    this.set({ ready: true });
    this.zoomToFit(true);
    void this.loadAiProviders();
    // Live document changes from outside the UI (MCP tool calls, engine restarts) — D-32.
    for (const session of this.sessions) this.watch(session);
    void this.current.engine.activate?.().catch(() => undefined);
    // Files the OS asks the running app to open (second launch, file association) — D-39.
    this.unsubscribeOpenFiles?.();
    this.unsubscribeOpenFiles = host.onOpenFiles?.((files) => void this.openFiles(files)) ?? null;
    this.unsubscribeKeyboard?.();
    this.set({ hasKeyboard: !coarsePointer() });
    this.unsubscribeKeyboard = host.onKeyboard?.((hasKeyboard) => this.set({ hasKeyboard })) ?? null;
    void this.loadMcp();

    // A file the app was launched with (desktop file association / command line).
    let opened = false;
    if (host.startupFile) {
      try {
        const f = await host.startupFile();
        if (stale()) return;
        if (f) {
          opened = true;
          await this.openPicked(f.name, f.bytes, f.path ?? null);
        }
      } catch (e) {
        this.toast('error', this.t('errors.open', { message: errorMessage(e) }));
      }
    }

    // Crash recovery, then the first-launch wizard.
    let recovered = false;
    try {
      const items = await this.takeRecoveries();
      if (stale()) return;
      // A reloaded page carries on where it was; work from a closed or crashed session is offered.
      const reloaded = items.filter((i) => i.reloaded).sort((a, b) => a.savedAt.localeCompare(b.savedAt));
      const left = items.filter((i) => !i.reloaded);
      recovered = items.length > 0;
      if (reloaded.length) await this.restoreRecoveries(reloaded);
      if (stale()) return;
      if (left.length) this.openDialog({ kind: 'recovery', info: left[0], items: left });
    } catch {
      /* no recovery available */
    }
    if (!recovered && !firstRun && !opened) this.openDialog({ kind: 'welcome' });

    if (stale()) return;
    if (this.autosaveTimer) clearInterval(this.autosaveTimer);
    this.autosaveTimer = setInterval(() => void this.autosave(), AUTOSAVE_MS);
    this.stopAutosaveSoon?.();
    this.stopAutosaveSoon = this.root.platform === 'desktop' ? null : this.autosaveSoon();
  }

  /** Web, phones: autosave shortly after a change and when the page is hidden (tab switch, phone lock, closing). */
  private autosaveSoon(): () => void {
    let timer: ReturnType<typeof setTimeout> | null = null;
    const off = this.store.subscribe((s, prev) => {
      if (s.doc.revision === prev.doc.revision || timer) return;
      timer = setTimeout(() => {
        timer = null;
        void this.autosave();
      }, AUTOSAVE_SOON_MS);
    });
    const onHide = () => {
      if (document.visibilityState !== 'hidden') return;
      // a phone may end the app now: a word still in its box belongs to the design first
      const field = document.activeElement;
      if (this.root.platform === 'mobile' && field instanceof HTMLElement) {
        field.blur();
        setTimeout(() => void this.autosave(), 300);
      }
      void this.autosave();
    };
    document.addEventListener('visibilitychange', onHide);
    return () => {
      off();
      if (timer) clearTimeout(timer);
      document.removeEventListener('visibilitychange', onHide);
    };
  }

  dispose(): void {
    this.disposed = true;
    if (this.autosaveTimer) clearInterval(this.autosaveTimer);
    this.stopAutosaveSoon?.();
    if (this.pasteTimer) clearTimeout(this.pasteTimer);
    for (const session of this.sessions) {
      session.unsubscribe?.();
      session.unsubscribe = null;
    }
    this.unsubscribeOpenFiles?.();
    this.unsubscribeOpenFiles = null;
    this.unsubscribeKeyboard?.();
    this.unsubscribeKeyboard = null;
  }

  /**
   * `listDocuments()` (optional): every document the host still holds, active first. Each becomes a
   * tab; inactive ones get their design and state now (names in the tab bar), the rest of their
   * data when first shown.
   */
  private async reattachDocuments(): Promise<void> {
    const list = this.root.listDocuments;
    if (!list || this.sessions.length !== 1) return;
    let docs: EngineApi[];
    try {
      docs = await list.call(this.root);
    } catch {
      return;
    }
    if (!docs.length || (docs.length === 1 && (docs[0] === this.root || docs[0].documentId === this.root.documentId))) return;
    const rootSession = this.sessions[0];
    const sessions: DocSession[] = [];
    for (const e of docs) {
      if (e === this.root || (e.documentId !== undefined && e.documentId === this.root.documentId)) {
        if (!sessions.includes(rootSession)) sessions.push(rootSession);
        continue;
      }
      const s = this.makeSession(e);
      s.fitOnLoad = true;
      sessions.push(s);
    }
    if (!sessions.includes(rootSession)) sessions.push(rootSession);
    // Inactive tabs: design + state now, so their names and dirty state show.
    for (const s of sessions.slice(1)) {
      try {
        const [state, design] = await Promise.all([s.engine.state(), s.engine.design()]);
        s.snap = { ...blankDocSnapshot(), design, doc: state, savedRevision: state.revision };
      } catch {
        s.snap = blankDocSnapshot();
      }
    }
    this.sessions = sessions;
    this.current = sessions[0];
    this.current.snap = null;
    for (const s of sessions) this.watch(s);
    this.syncTabs();
  }

  /** Autosaves left by an unclean exit: one per document with tabs, else the single legacy one. */
  private async takeRecoveries(): Promise<RecoveryItem[]> {
    const host = this.root.host;
    const many = host.takeRecoveries ? await host.takeRecoveries().catch(() => []) : [];
    if (many.length) return many;
    const one = await host.takeRecovery().catch(() => null);
    return one ? [one] : [];
  }

  /**
   * The document changed outside the UI's own commands: re-read it in place (view, file name and
   * the selection of objects that still exist are kept), mark it unsaved and tell the user.
   * An inactive tab is only marked: it is re-read when it becomes active.
   */
  private async onExternalChange(session: DocSession, e: DocumentChangedEvent): Promise<void> {
    if (session !== this.current) {
      session.stale = true;
      if (session.snap) session.snap = { ...session.snap, savedRevision: -1 };
      this.syncTabs();
      return;
    }
    await this.run(async () => {
      this.cancelPreview();
      await this.syncDocument(null);
      // Changed by someone else: not what is on disk any more.
      this.set({ savedRevision: -1 });
    });
    if (e.source === 'mcp') {
      const what = displayLabel(this.t, e.label) ?? this.t('mcp.someChange');
      this.toast('info', this.t('mcp.changed', { label: what }), { label: this.t('menu.undo'), run: () => void this.undo() });
    } else if (e.source === 'engine-restart') {
      this.toast('warning', this.t('mcp.restarted'));
    } else {
      this.toast('info', this.t('mcp.external'));
    }
    if (this.s.mcp?.enabled) void this.loadMcp();
  }

  // ----- MCP (D-32) ------------------------------------------------------------------------

  async loadMcp(): Promise<void> {
    const mcp = this.engine.mcp;
    if (!mcp) return;
    try {
      this.set({ mcp: await mcp.status() });
    } catch {
      /* not available right now */
    }
  }

  async setMcpEnabled(on: boolean): Promise<void> {
    const mcp = this.engine.mcp;
    if (!mcp) return;
    try {
      const st = await mcp.setEnabled(on);
      this.set({ mcp: st });
      if (on && !st.enabled) this.toast('warning', this.t(st.available ? 'mcp.enableFailed' : 'mcp.unavailable'));
    } catch (err) {
      this.toast('error', this.t('mcp.error', { message: errorMessage(err) }));
    }
  }

  async regenerateMcpToken(): Promise<void> {
    const mcp = this.engine.mcp;
    if (!mcp) return;
    try {
      this.set({ mcp: await mcp.regenerateToken() });
      this.toast('success', this.t('mcp.tokenRegenerated'));
    } catch (err) {
      this.toast('error', this.t('mcp.error', { message: errorMessage(err) }));
    }
  }

  /** Copy text to the clipboard (with a fallback for older webviews). */
  async copyText(text: string): Promise<boolean> {
    try {
      const clipboard = (globalThis.navigator as Navigator | undefined)?.clipboard as Clipboard | undefined;
      if (clipboard && typeof clipboard.writeText === 'function') {
        await clipboard.writeText(text);
      } else {
        const ta = document.createElement('textarea');
        ta.value = text;
        ta.style.position = 'fixed';
        ta.style.opacity = '0';
        document.body.appendChild(ta);
        ta.select();
        const ok = document.execCommand?.('copy') ?? false;
        ta.remove();
        if (!ok) throw new Error('copy failed');
      }
      this.toast('success', this.t('common.copied'));
      return true;
    } catch {
      this.toast('error', this.t('common.copyFailed'));
      return false;
    }
  }

  // ----- command queue -------------------------------------------------------------------

  /** Run `fn` after every previously queued engine operation has finished. */
  run<T>(fn: () => Promise<T>): Promise<T> {
    const next = this.queue.then(fn, fn);
    this.queue = next.catch(() => undefined);
    return next;
  }

  /**
   * Build a command from the *current* design (after all queued commands ran) and apply it.
   * Returns false when nothing was applied.
   */
  exec(build: (design: Design) => Command | null, opts: ExecOptions = {}): Promise<boolean> {
    return this.run(async () => {
      const design = this.s.design;
      if (!design) return false;
      // ui-production (K3, D-49): palette slot changes carry the colourways / needle map along
      // ui-decor (K5, D-59): edits of linked copies unlink them, moving a whole link moves its centre
      const cmd = decorFollowers(this, design, production.withPaletteFollowers(design, build(design)));
      // Any commit ends a live preview: the refreshed pattern replaces it.
      const hadPreview = this.previewActive || this.s.previewPattern !== null;
      this.endPreviewGesture();
      if (!cmd) {
        if (hadPreview) this.set({ previewPattern: null });
        return false;
      }
      const limit = this.checkObjectLimit(design, cmd);
      if (limit) {
        if (hadPreview) this.set({ previewPattern: null });
        this.limitToast(limit);
        return false;
      }
      try {
        const doc = await this.engine.apply(cmd);
        await this.syncDocument(doc, opts.select);
        return true;
      } catch (e) {
        if (hadPreview) this.set({ previewPattern: null });
        if (!opts.quiet) this.commandError(e);
        return false;
      }
    });
  }

  /**
   * Toast for a refused command. Web edition limit refusals lead with the limit itself (no "That
   * change didn't work" prefix) and offer the desktop app (UX F39).
   */
  private commandError(e: unknown): void {
    const message = errorMessage(e);
    const limit = (e as { name?: string } | null)?.name === 'LimitError' || /\bup to [\d.,\s]+(stitches|objects)\b/i.test(message);
    if (limit) {
      this.limitToast(message);
      return;
    }
    this.toast('error', this.t('errors.command', { message }));
  }

  /** A web edition limit: the limit itself, plus the free desktop app as the way out. */
  limitToast(message: string): void {
    const web = this.root.platform === 'web';
    this.toast('warning', message, web ? { label: this.t('web.getDesktop'), run: () => void this.root.host.openUrl('https://kasnak.org') } : undefined);
  }

  /** Wrap commands in one labelled batch (= one undo step with a translated label). */
  batch(commands: Command[], label: string): Command | null {
    if (commands.length === 0) return null;
    return { type: 'batch', commands, label };
  }

  /** Apply `mutate` to each object in `ids` as one undo step. */
  updateObjects(ids: ObjectId[], mutate: (o: KObject, d: Design) => KObject, label: string, opts: ExecOptions = {}) {
    return this.exec((d) => this.buildUpdate(d, ids, mutate, label), opts);
  }

  buildUpdate(d: Design, ids: ObjectId[], mutate: (o: KObject, d: Design) => KObject, label: string): Command | null {
    const cmds: Command[] = [];
    for (const id of ids) {
      const o = objectById(d, id);
      if (!o) continue;
      const n = mutate(o, d);
      if (n !== o && JSON.stringify(n) !== JSON.stringify(o)) cmds.push({ type: 'update_object', object: n });
    }
    return this.batch(cmds, label);
  }

  private countAdds(cmd: Command): number {
    switch (cmd.type) {
      case 'add_object':
        return 1;
      case 'remove_objects':
        return -cmd.ids.length;
      case 'batch':
        return cmd.commands.reduce((s, c) => s + this.countAdds(c), 0);
      default:
        return 0;
    }
  }

  private checkObjectLimit(design: Design, cmd: Command): string | null {
    const max = this.engine.features.maxObjects;
    if (max == null) return null;
    const adds = this.countAdds(cmd);
    if (adds > 0 && design.objects.length + adds > max) return this.t('limits.objects', { max });
    return null;
  }

  // ----- document mirror -----------------------------------------------------------------

  /** Pull design + state after a change; heavy data (pattern, bounds, stats...) follows async. */
  private async syncDocument(doc?: { revision: number } | null, select?: ObjectId[]): Promise<void> {
    const [state, design] = await Promise.all([this.engine.state(), this.engine.design()]);
    const ids = new Set(design.objects.map((o) => o.id));
    const selection = (select ?? this.s.selection).filter((id) => ids.has(id));
    const activeThread = Math.min(this.s.activeThread, Math.max(0, design.palette.length - 1));
    const prev = this.s.design;
    this.set({ doc: state, design, selection, activeThread, hover: null });
    void doc;
    // PLAN §9.3: warn once when a stitch-only object gets scaled beyond ±10 %.
    if (prev) {
      const before = new Map(prev.objects.map((o) => [o.id, importedScaleChange(o)]));
      const crossed = design.objects.some((o) => {
        const now = importedScaleChange(o);
        const was = before.get(o.id);
        return now !== null && was !== undefined && was !== null && now > IMPORTED_SCALE_LIMIT && was <= IMPORTED_SCALE_LIMIT;
      });
      if (crossed) this.toast('warning', this.t('canvas.scaleImportedWarning'));
    }
    this.heavyPromise = this.refreshHeavy(state.revision);
    this.selectionPromise = this.loadSelectionData();
  }

  /** Checks the UI adds to the engine's validation (over-scaled stitch-only objects). */
  private uiWarnings(bounds: Record<ObjectId, Rect>): Warning[] {
    const d = this.s.design;
    if (!d) return [];
    return d.objects.flatMap((o) => {
      const change = importedScaleChange(o);
      if (change === null || change <= IMPORTED_SCALE_LIMIT) return [];
      const b = bounds[o.id];
      const percent = Math.round(change * 100);
      return [
        {
          severity: 'warning' as const,
          code: 'imported_scaled',
          message: `${o.name || 'Imported stitches'} is resized by ${percent} %: stitch-only designs lose quality beyond 10 %.`,
          object: o.id,
          position: b ? rectCenter(b) : null,
        },
      ];
    });
  }

  private heavyPromise: Promise<void> = Promise.resolve();
  private selectionPromise: Promise<void> = Promise.resolve();

  /** Resolves when queued commands and the follow-up data refreshes are done. */
  async settled(): Promise<void> {
    await this.queue;
    await Promise.all([this.heavyPromise, this.selectionPromise]);
  }

  /** Pattern, bounds, stats and warnings for `revision` (newer refreshes win). */
  private async refreshHeavy(revision: number): Promise<void> {
    const gen = ++this.refreshGen;
    const session = this.current;
    const e = session.engine;
    const [pattern, bounds, stats, warnings] = await Promise.all([
      // ui-production (K3, CO-08): the active colourway's pattern
      production.viewPattern(this.s, e).catch((err) => {
        this.toast('error', this.t('errors.engine', { message: errorMessage(err) }));
        return null;
      }),
      e.objectBounds().catch(() => ({}) as Record<ObjectId, Rect>),
      e.stats().catch(() => null),
      e.validate().catch(() => []),
    ]);
    if (gen !== this.refreshGen || this.disposed || session !== this.current) return;
    session.heavyRevision = revision;
    const patch: Partial<AppState> = { bounds, stats, warnings: [...warnings, ...this.uiWarnings(bounds)] };
    if (pattern) patch.pattern = pattern;
    if (!this.previewActive) patch.previewPattern = null;
    this.set(patch);
    const sim = this.s.simulator;
    if (sim.open && pattern) {
      const count = Math.floor(pattern.buffer.byteLength / 12);
      if (sim.progress > count) this.set({ simulator: { ...sim, progress: count } });
    }
  }

  /** Outlines and stitch highlight of the selected objects. */
  async loadSelectionData(): Promise<void> {
    const gen = ++this.selectionGen;
    const session = this.current;
    const ids = this.s.selection;
    if (ids.length === 0) {
      this.set({ outlines: {}, overlayBuffer: null });
      return;
    }
    try {
      const [outlines, buffers] = await Promise.all([
        Promise.all(ids.map((id) => session.engine.objectOutlines(id).catch(() => []))),
        Promise.all(ids.map((id) => session.engine.objectStitches(id).catch(() => new ArrayBuffer(0)))),
      ]);
      if (gen !== this.selectionGen || session !== this.current) return;
      const map: AppState['outlines'] = {};
      ids.forEach((id, i) => (map[id] = outlines[i]));
      this.set({ outlines: map, overlayBuffer: concatBuffers(buffers) });
    } catch {
      /* ignore: selection changed or engine busy */
    }
  }

  async setHover(id: ObjectId | null): Promise<void> {
    if (this.s.hover === id) return;
    const gen = ++this.hoverGen;
    if (id === null || this.s.selection.includes(id)) {
      this.set({ hover: id });
      return;
    }
    if (!this.s.outlines[id]) {
      const session = this.current;
      const lines = await session.engine.objectOutlines(id).catch(() => []);
      if (gen !== this.hoverGen || session !== this.current) return;
      this.set({ hover: id, outlines: { ...this.s.outlines, [id]: lines } });
    } else this.set({ hover: id });
  }

  // ----- selection -----------------------------------------------------------------------

  /**
   * The object under `p`: the engine's stitch hit test, except that text counts anywhere inside
   * its bounding box (between letters, inside an "o") unless something above it was hit (UX F3).
   */
  async hitTest(p: Point, tolerance: number): Promise<ObjectId | null> {
    const session = this.current;
    const hit = await session.engine.hitTest(p, tolerance).catch(() => null);
    if (session !== this.current) return null;
    const d = this.s.design;
    if (!d) return hit;
    const order = new Map(d.objects.map((o, i) => [o.id, i]));
    for (let i = d.objects.length - 1; i >= 0; i--) {
      const o = d.objects[i];
      if (o.shape.type !== 'text' || !o.visible) continue;
      const b = this.s.bounds[o.id];
      if (!b || !rectContainsPoint(b, p, tolerance)) continue;
      return hit && (order.get(hit) ?? -1) > i ? hit : o.id;
    }
    return hit;
  }

  /**
   * Set the selection. ui-arrange (K1): a grouped object brings its whole group unless `exact`
   * or inside the entered group (D-43); in "sew in click order" mode clicks are collected.
   */
  select(ids: ObjectId[], opts?: { exact?: boolean }): void {
    const design = this.s.design;
    const valid = new Set(design?.objects.map((o) => o.id) ?? []);
    const next = [...new Set(arrangeSelect(this, ids, opts?.exact ?? false))].filter((id) => valid.has(id));
    const cur = this.s.selection;
    if (next.length === cur.length && next.every((id, i) => id === cur[i])) return;
    this.set({ selection: next, focusField: null });
    const first = next.length === 1 ? objectById(design, next[0]) : undefined;
    if (first) this.set({ activeThread: first.thread });
    this.selectionPromise = this.loadSelectionData();
  }

  toggleSelect(id: ObjectId): void {
    const cur = this.s.selection;
    // ui-arrange (K1): a group toggles as a whole.
    const unit = toggleUnit(this, id);
    this.select(cur.includes(id) ? cur.filter((x) => !unit.includes(x)) : [...cur, ...unit.filter((x) => !cur.includes(x))]);
  }

  /** ui-arrange (K1): double-click on a grouped object enters its group (select tool). */
  enterGroupAt(id: ObjectId): boolean {
    return enterGroupAt(this, id);
  }

  selectAll(): void {
    this.select(this.s.design?.objects.filter((o) => o.visible && !o.locked).map((o) => o.id) ?? []);
  }

  // ----- live preview ----------------------------------------------------------------------

  /** Show the pattern as it would be after `cmd` without committing (throttled, latest wins). */
  preview(cmd: Command | null): void {
    if (!cmd) return;
    this.previewActive = true;
    this.previewNext = cmd;
    if (!this.previewInflight) void this.pumpPreview();
  }

  /** Like `preview`, but builds the command from the current design. */
  previewBuild(build: (d: Design) => Command | null): void {
    const d = this.s.design;
    if (d) this.preview(build(d));
  }

  private async pumpPreview(): Promise<void> {
    this.previewInflight = true;
    while (this.previewNext) {
      const cmd = this.previewNext;
      this.previewNext = null;
      const gen = this.previewGen;
      const session = this.current;
      try {
        // ui-production (K3, CO-08): previews show the active colourway too
        const p: PatternData = await session.engine.previewPattern(production.withColorwayView(this.s, cmd));
        if (gen === this.previewGen && this.previewActive && session === this.current) this.set({ previewPattern: p });
      } catch {
        /* invalid intermediate value: keep the last good preview */
      }
    }
    this.previewInflight = false;
  }

  private endPreviewGesture(): void {
    this.previewGen++;
    this.previewNext = null;
    this.previewActive = false;
    if (this.s.aiMessages.some((m) => m.status === 'previewing')) {
      this.set({ aiMessages: this.s.aiMessages.map((m) => (m.status === 'previewing' ? { ...m, status: 'pending' } : m)) });
    }
  }

  /** Abort a preview gesture and show the committed pattern again. */
  cancelPreview(): void {
    this.endPreviewGesture();
    this.set({ previewPattern: null, dragTransform: null, dragAngle: null });
  }

  // ----- undo / redo ------------------------------------------------------------------------

  /** The Undo of the person drawing: while a path is being placed, its last point; else the last change. */
  undoStep(): void {
    if (this.s.toolPreview && FINISH_TOOLS.has(this.s.tool) && this.activeTool?.key?.(new KeyboardEvent('keydown', { key: 'Backspace' }))) return;
    void this.undo();
  }

  undo(): Promise<void> {
    return this.run(async () => {
      if (!this.s.doc.canUndo) return;
      this.cancelPreview();
      const doc = await this.engine.undo();
      await this.syncDocument(doc);
    });
  }

  redo(): Promise<void> {
    return this.run(async () => {
      if (!this.s.doc.canRedo) return;
      this.cancelPreview();
      const doc = await this.engine.redo();
      await this.syncDocument(doc);
    });
  }

  // ----- object editing -----------------------------------------------------------------

  addObjects(objects: KObject[], label: string, index?: number): Promise<boolean> {
    // ui-production (K3, CU-08): new objects get the stored underlay / lock stitches of their type
    objects = production.applyObjectDefaults(this.s, objects, label);
    const cmds: Command[] = objects.map((object, i) => ({
      type: 'add_object',
      object,
      index: index === undefined ? null : index + i,
    }));
    return this.exec(() => this.batch(cmds, label), { select: objects.map((o) => o.id) });
  }

  deleteSelection(): Promise<boolean> {
    const ids = this.s.selection;
    if (ids.length === 0) return Promise.resolve(false);
    return this.exec(() => this.batch([{ type: 'remove_objects', ids }], cmdLabel('cmd.delete')), { select: [] });
  }

  deleteObjects(ids: ObjectId[]): Promise<boolean> {
    return this.exec(() => this.batch([{ type: 'remove_objects', ids }], cmdLabel('cmd.delete')), {
      select: this.s.selection.filter((id) => !ids.includes(id)),
    });
  }

  /**
   * Add a satin border along the outline of every selected closed shape: a copy of the shape
   * sewn as a satin centre line (`centre_line`) right after it, in the next palette colour.
   * One undo step; the new borders are selected.
   */
  addSatinBorder(): Promise<boolean> {
    const d0 = this.s.design;
    if (!d0) return Promise.resolve(false);
    const targets = d0.objects.filter((o) => this.s.selection.includes(o.id) && canAddBorder(o));
    if (!targets.length) return Promise.resolve(false);
    const newIds = new Map(targets.map((o) => [o.id, newId()]));
    return this.exec(
      (d) => {
        const cmds: Command[] = [];
        const items = d.objects
          .map((o, index) => ({ o, index }))
          .filter(({ o }) => newIds.has(o.id) && canAddBorder(o))
          .sort((a, b) => b.index - a.index); // insert from the end so indices stay valid
        for (const { o, index } of items) {
          const thread = borderThread(d.palette, o.thread, this.s.fabricColor);
          const border: KObject = {
            ...newObject(structuredClone(o.shape), { ...defaultStitch('satin'), centre_line: true } as StitchKind, thread),
            id: newIds.get(o.id)!,
            name: this.t('shapes.border', { name: o.name || this.t('shapes.shape') }),
          };
          if (o.transform) border.transform = [...o.transform] as KObject['transform'];
          cmds.push({ type: 'add_object', object: border, index: index + 1 });
        }
        return this.batch(cmds, cmdLabel('cmd.addBorder'));
      },
      { select: [...newIds.values()] },
    );
  }

  /**
   * Duplicate right after the selection. ui-arrange (K1, SE-08): +3 mm the first time; when the
   * previous copy is still selected, the offset it was moved by is repeated; groups are copied.
   */
  duplicateSelection(): Promise<boolean> {
    return arrangeDuplicate(this);
  }

  /**
   * Copy the selected objects and the threads they use to the app clipboard (shared by all tabs).
   * Returns the data, or null when nothing is selected.
   */
  copySelection(): ClipboardData | null {
    const d = this.s.design;
    if (!d) return null;
    const sel = d.objects.filter((o) => this.s.selection.includes(o.id));
    if (!sel.length) return null;
    const data = makeClipboard(d, sel, this.s.bounds, this.current.id);
    // ui-arrange (K1): groups travel with their objects (D-43).
    const groups = clipboardGroups(d, sel.map((o) => o.id));
    if (groups.length) data.groups = groups;
    this.set({ clipboard: data });
    return data;
  }

  /** ui-arrange (K1): a paste event carried an image (IO-10): drop the armed app-clipboard paste. */
  disarmPaste(): void {
    if (this.pasteTimer) clearTimeout(this.pasteTimer);
    this.pasteTimer = null;
  }

  cutSelection(): ClipboardData | null {
    const data = this.copySelection();
    if (data) void this.deleteSelection();
    return data;
  }

  /** Copy (menu / palette): app clipboard plus, best effort, the system clipboard. */
  copy(cut = false): void {
    const data = cut ? this.cutSelection() : this.copySelection();
    if (data) void writeSystemText(serializeClipboard(data));
  }

  /**
   * Paste from a menu (no paste event): the system clipboard when it holds objects copied in
   * another Kasnak window, else the app clipboard. `auto`: next to the copy in the same tab, centred
   * in the view in another tab; `inPlace`: same coordinates.
   */
  async paste(mode: PasteMode = 'auto'): Promise<boolean> {
    const text = await readSystemText();
    return this.pasteData(this.pickClipboard(parseClipboard(text)), mode);
  }

  /**
   * Keyboard paste: the browser's paste event (which carries the system clipboard without a
   * permission prompt) normally follows; if it does not come, paste the app clipboard.
   */
  armPaste(mode: PasteMode): void {
    if (this.pasteTimer) clearTimeout(this.pasteTimer);
    this.pasteMode = mode;
    this.pasteTimer = setTimeout(() => {
      this.pasteTimer = null;
      void this.pasteData(this.s.clipboard, mode);
    }, 60);
  }

  /** The browser's paste event with the system clipboard text. */
  pasteFromEvent(text: string | null): Promise<boolean> {
    const mode = this.pasteTimer ? this.pasteMode : 'auto';
    if (this.pasteTimer) clearTimeout(this.pasteTimer);
    this.pasteTimer = null;
    return this.pasteData(this.pickClipboard(parseClipboard(text)), mode);
  }

  /** Objects copied in another window (different stamp) win over the app clipboard. */
  private pickClipboard(external: ClipboardData | null): ClipboardData | null {
    const own = this.s.clipboard;
    if (external && (!own || external.stamp !== own.stamp)) return external;
    return own;
  }

  /** Paste clipboard data as one undo step: threads merged into the palette, objects added. */
  async pasteData(data: ClipboardData | null, mode: PasteMode = 'auto'): Promise<boolean> {
    if (!data || data.objects.length === 0) return false;
    const sameTab = data.sourceTab === this.current.id;
    let delta = { x: 0, y: 0 };
    if (mode === 'auto') {
      if (sameTab) {
        const k = 2 * (data.pastes + 1);
        delta = { x: k, y: k };
      } else delta = centringDelta(data, { x: this.s.view.centerX, y: this.s.view.centerY });
    }
    const objects = cloneObjects(data.objects, delta.x, delta.y);
    const ok = await this.exec(
      (d) => {
        // ui-arrange (K1): right after the selected object in the sewing order (SE-07), with
        // the copied groups rebuilt for the new ids (D-43).
        const cmds = placeAfterSelection(pasteCommands(d, data.threads, objects), d, this.s.selection);
        const groups = copyGroupsCommand(d, data.groups, data.objects.map((o) => o.id), objects.map((o) => o.id));
        return this.batch(groups ? [...cmds, groups] : cmds, cmdLabel('cmd.paste'));
      },
      { select: objects.map((o) => o.id) },
    );
    // The next paste into the same tab lands a bit further away.
    if (ok && sameTab && mode === 'auto' && this.s.clipboard?.stamp === data.stamp) this.set({ clipboard: { ...data, pastes: data.pastes + 1 } });
    return ok;
  }

  reorder(ids: ObjectId[]): Promise<boolean> {
    return this.exec(() => this.batch([{ type: 'reorder', ids }], cmdLabel('cmd.reorder')));
  }

  moveInSequence(moving: ObjectId[], target: number): Promise<boolean> {
    return this.exec((d) => {
      const ids = d.objects.map((o) => o.id);
      const next = reorderIds(ids, moving, target);
      if (next.every((id, i) => id === ids[i])) return null;
      return this.batch([{ type: 'reorder', ids: next }], cmdLabel('cmd.reorder'));
    });
  }

  autoSequence(): Promise<void> {
    return this.run(async () => {
      try {
        const doc = await this.engine.autoSequence();
        await this.syncDocument(doc);
        this.toast('success', this.t('sequence.autoDone'));
      } catch (e) {
        this.toast('error', this.t('errors.command', { message: errorMessage(e) }));
      }
    });
  }

  setSettings(patch: Partial<DesignSettings>, label?: string): Promise<boolean> {
    return this.exec((d) => {
      const settings = { ...d.settings, ...patch };
      if (JSON.stringify(settings) === JSON.stringify(d.settings)) return null;
      return this.batch([{ type: 'set_settings', settings }], label ?? cmdLabel('cmd.settings'));
    });
  }

  /** Switch machine and store the hoop that fits the design (UX F1). One undo step. */
  setMachine(machineId: string): Promise<boolean> {
    const profile = this.s.machines.find((m) => m.id === machineId);
    if (!profile) return Promise.resolve(false);
    const r = unionRects(Object.values(this.s.bounds));
    const size = r ? { width: r.max.x - r.min.x, height: r.max.y - r.min.y } : null;
    return this.setSettings({ machine: machineId, hoop: pickHoop(profile, size) }, cmdLabel('cmd.machine'));
  }

  rename(name: string): Promise<boolean> {
    return this.exec((d) => {
      if (d.meta.name === name) return null;
      return this.batch([{ type: 'set_meta', meta: { ...d.meta, name } }], cmdLabel('cmd.renameDesign'));
    });
  }

  setPalette(palette: Thread[], label?: string): Promise<boolean> {
    return this.exec(() => this.batch([{ type: 'set_palette', palette }], label ?? cmdLabel('cmd.palette')));
  }

  removeThread(index: number, replacement: number): Promise<boolean> {
    return this.exec((d) => {
      if (d.palette.length <= 1) return null;
      const plan = removeThreadPlan(d, index, replacement);
      const cmds: Command[] = plan.updates.map((object) => ({ type: 'update_object', object }));
      cmds.push({ type: 'set_palette', palette: plan.palette });
      return this.batch(cmds, cmdLabel('cmd.removeThread'));
    });
  }

  // ----- view ------------------------------------------------------------------------------

  /** A view change by the user (wheel, pan, zoom buttons): stop following "fit". */
  setView(view: AppState['view']): void {
    this.current.autoFit = false;
    this.set({ view });
  }

  /**
   * Fit the hoop and the design (whichever is larger) with an 8 % margin (UX F4); the view then
   * follows canvas size changes until the user zooms or pans. `hoopOnly` is kept for callers.
   */
  zoomToFit(hoopOnly = false): void {
    void hoopOnly;
    const s = this.s;
    const design = unionRects(Object.values(s.bounds));
    const hoop = currentHoop(s);
    const hoopRect = hoop ? { min: { x: -hoop.width / 2, y: -hoop.height / 2 }, max: { x: hoop.width / 2, y: hoop.height / 2 } } : null;
    let rect: Rect = unionRects([design, hoopRect].filter((r): r is Rect => !!r)) ?? { min: { x: -50, y: -50 }, max: { x: 50, y: 50 } };
    const mx = (rect.max.x - rect.min.x) * 0.08;
    const my = (rect.max.y - rect.min.y) * 0.08;
    rect = { min: { x: rect.min.x - mx, y: rect.min.y - my }, max: { x: rect.max.x + mx, y: rect.max.y + my } };
    this.current.autoFit = true;
    this.set({ view: fitRect(rect, s.viewport, 12) });
  }

  zoomToSelection(): void {
    const s = this.s;
    const rect = unionRects(s.selection.map((id) => s.bounds[id]).filter(Boolean));
    if (!rect) return;
    this.current.autoFit = false;
    this.set({ view: fitRect(rect, s.viewport, 80) });
  }

  zoom100(): void {
    this.current.autoFit = false;
    this.set({ view: { ...this.s.view, zoom: PX_PER_MM } });
  }

  zoomBy(factor: number): void {
    const s = this.s;
    this.current.autoFit = false;
    this.set({ view: zoomAt(s.view, s.viewport, { x: s.viewport.width / 2, y: s.viewport.height / 2 }, factor) });
  }

  centerOn(rect: Rect): void {
    const c = rectCenter(rect);
    this.current.autoFit = false;
    this.set({ view: { ...this.s.view, centerX: c.x, centerY: c.y } });
  }

  setTool(tool: ToolId): void {
    if (this.s.tool === tool) return;
    this.set({ tool, toolPreview: null });
  }

  // ----- keyboard creation (UX F6) -----------------------------------------------------------

  /** Tools whose click places a default object (keyboard: Enter on the canvas). */
  static readonly PLACE_TOOLS: ReadonlySet<ToolId> = new Set(['rect', 'ellipse', 'polygon', 'star', 'text']);
  /** Tools that use the right button (curve points); the canvas context menu stays closed for them. */
  static readonly RIGHT_CLICK_TOOLS: ReadonlySet<ToolId> = new Set(['closedShape', 'openShape', 'line', 'satin', 'pen', 'column']);

  /** Place the active click tool's default object at the view centre, as a click there would. */
  placeAtCenter(): boolean {
    const tool = this.activeTool;
    if (!tool || !Controller.PLACE_TOOLS.has(tool.id)) return false;
    const s = this.s;
    const p = {
      world: { x: s.view.centerX, y: s.view.centerY },
      screen: { x: s.viewport.width / 2, y: s.viewport.height / 2 },
      button: 0,
      buttons: 1,
      shift: false,
      alt: false,
      mod: false,
    };
    tool.down?.(p);
    tool.up?.(p);
    return true;
  }

  private activeThreadIndex(): number {
    const s = this.s;
    return Math.min(s.activeThread, Math.max(0, (s.design?.palette.length ?? 1) - 1));
  }

  /** "Add text": a text object at the view centre with its Text field focused (all selected). */
  async addTextAtCenter(): Promise<boolean> {
    const s = this.s;
    const obj = newObject({ type: 'text', ...defaultTextSpec(), text: this.t('tools.defaultText') }, defaultStitch('satin'), this.activeThreadIndex(), nextName(s.design, this.t('shapes.text')));
    obj.transform = translation(s.view.centerX, s.view.centerY);
    const ok = await this.addObjects([obj], cmdLabel('cmd.add', { name: obj.name }));
    if (ok) {
      markNewText(this, obj.id);
      this.setTool('select');
      this.set({ focusField: 'text' });
    }
    return ok;
  }

  /** "Add shape at centre": a 30 mm filled square at the view centre. */
  addShapeAtCenter(): Promise<boolean> {
    const s = this.s;
    const c = { x: s.view.centerX, y: s.view.centerY };
    const obj = makePathObject(rectanglePath({ x: c.x - 15, y: c.y - 15 }, { x: c.x + 15, y: c.y + 15 }), this.activeThreadIndex(), nextName(s.design, this.t('shapes.rect')), this.newStitch(true));
    return this.addObjects([obj], cmdLabel('cmd.add', { name: obj.name }));
  }

  // ----- prefs -------------------------------------------------------------------------------

  async setLanguage(lang: Language): Promise<void> {
    await this.i18n.changeLanguage(lang);
    this.set({ language: lang });
    this.syncTabs();
    void this.engine.host.saveSetting(SETTINGS.language, lang).catch(() => undefined);
  }

  setTheme(theme: ThemePref): void {
    this.set({ theme });
    void this.engine.host.saveSetting(SETTINGS.theme, theme).catch(() => undefined);
  }

  /** D-69: the interface style (canvas first, guided, studio). */
  setUiStyle(uiStyle: UiStyle): void {
    this.set({ uiStyle });
    void this.engine.host.saveSetting(SETTINGS.uiStyle, uiStyle).catch(() => undefined);
  }

  setPref(key: 'showGrid' | 'showRulers' | 'showJumps' | 'sequenceOpen', value: boolean): void {
    this.set({ [key]: value } as Partial<AppState>);
    const map = { showGrid: SETTINGS.grid, showRulers: SETTINGS.rulers, showJumps: SETTINGS.jumps, sequenceOpen: SETTINGS.sequenceOpen };
    void this.engine.host.saveSetting(map[key], value).catch(() => undefined);
  }

  /** "New fills" / "New lines" pickers: stitch types for new objects, saved per user. */
  setNewStitch(patch: Partial<Pick<AppState, 'newFill' | 'newLine' | 'newLineWidth'>>): void {
    this.set(patch);
    if (patch.newFill) void this.root.host.saveSetting(SETTINGS.newFill, patch.newFill).catch(() => undefined);
    if (patch.newLine) void this.root.host.saveSetting(SETTINGS.newLine, patch.newLine).catch(() => undefined);
    if (patch.newLineWidth !== undefined) void this.root.host.saveSetting(SETTINGS.newLineWidth, patch.newLineWidth).catch(() => undefined);
  }

  /** Image → embroidery choices: remembered for the next time (and the region tool's contour). */
  setDigitizePrefs(patch: Partial<DigitizePrefs>): void {
    const next = sanitizeDigitizePrefs({ ...this.s.digitizePrefs, ...patch });
    this.set({ digitizePrefs: next });
    void this.root.host.saveSetting(SETTINGS.digitize, next).catch(() => undefined);
  }

  /** The stitch a new closed or open path gets (from the pickers). */
  newStitch(closed: boolean): StitchKind {
    // ui-production (K3, CU-08): the stored parameters of that stitch type
    // ui-decor (K5): new motif lines / fills get the motif chosen next to the pickers
    return decorNewStitch(this, production.applyStitchDefault(this.s, stitchForNew(closed, this.s, this.engine.features.advancedStitches)));
  }

  /**
   * ui-production (K3, CO-08): the fabric colour belongs to the design (`settings.fabric_color`)
   * or to the colourway being viewed — one undo step; the shown `fabricColor` follows.
   */
  setFabricColor(color: string): void {
    void production.setFabricColour(this, color);
  }

  setRenderMode(mode: 'flat' | 'realistic'): void {
    if (mode === 'realistic' && !this.engine.features.realisticRender) return;
    this.set({ renderMode: mode });
    void this.engine.host.saveSetting(SETTINGS.renderMode, mode).catch(() => undefined);
  }

  // ----- dialogs & toasts ------------------------------------------------------------------

  openDialog(dialog: DialogState): void {
    this.set({ dialog });
  }

  closeDialog(): void {
    this.set({ dialog: null });
  }

  /** `ms`: how long it stays (default 4 s, errors 8 s). */
  toast(kind: Toast['kind'], message: string, action?: Toast['action'], ms?: number): void {
    const id = ++this.toastId;
    this.set({ toasts: [...this.s.toasts, { id, kind, message, action }].slice(-4) });
    ms ??= kind === 'error' ? 8000 : 4000;
    setTimeout(() => this.dismissToast(id), ms);
  }

  dismissToast(id: number): void {
    this.set({ toasts: this.s.toasts.filter((t) => t.id !== id) });
  }

  private confirmUnsaved(): Promise<ConfirmChoice> {
    if (!isDirty(this.s)) return Promise.resolve('discard');
    return new Promise((resolve) => this.openDialog({ kind: 'unsaved', resolve }));
  }

  /** Ask to save pending changes. Resolves true when it is OK to replace the document. */
  async guardUnsaved(): Promise<boolean> {
    const choice = await this.confirmUnsaved();
    if (choice === 'cancel') return false;
    if (choice === 'save') return this.save();
    return true;
  }

  private async withBusy<T>(label: string, fn: () => Promise<T>): Promise<T> {
    this.set({ busy: label });
    try {
      return await fn();
    } finally {
      this.set({ busy: null });
    }
  }

  // ----- sewing simulation (D-41) ------------------------------------------------------------

  private simCache: { pattern: PatternData; needles: number; data: SimData } | null = null;

  /** Decoded stream, machine-time timeline, events and colour blocks of the current pattern. */
  simData(): SimData | null {
    const pattern = this.s.simPattern ?? this.s.pattern; // ui-k45 (glyphLayout / hooping preview): one hooping's stream
    if (!pattern) return null;
    const machine = currentMachine(this.s);
    const needles = machine?.needles ?? 1;
    const c = this.simCache;
    if (c && c.pattern === pattern && c.needles === needles) return c.data;
    const decoded = decodeBuffer(pattern.buffer);
    const data: SimData = { decoded, timeline: buildTimeline(decoded, timeModelFor(machine)), events: simEvents(decoded), blocks: blockRanges(decoded) };
    this.simCache = { pattern, needles, data };
    return data;
  }

  private simObjectsFor: PatternData | null = null;
  private simObjectsPromise: Promise<void> = Promise.resolve();

  /** Where each object starts in the stream (for the sewing-order highlight and object jumps). */
  async loadSimObjects(): Promise<void> {
    const pattern = this.s.simPattern ?? this.s.pattern; // ui-k45 (glyphLayout / hooping preview)
    const data = this.simData();
    const design = this.s.design;
    if (!pattern || !data || !design) return;
    if (this.simObjectsFor === pattern) return this.simObjectsPromise;
    this.simObjectsFor = pattern;
    this.simObjectsPromise = this.computeSimObjects(pattern, data, design);
    return this.simObjectsPromise;
  }

  private async computeSimObjects(pattern: PatternData, data: SimData, design: Design): Promise<void> {
    const session = this.current;
    const firsts = await Promise.all(
      design.objects
        .filter((o) => o.visible)
        .map(async (o) => {
          try {
            const buf = await session.engine.objectStitches(o.id);
            const d = decodeBuffer(buf);
            for (let i = 0; i < d.count; i++) if (d.kind[i] === 0) return { id: o.id, first: { x: d.x[i], y: d.y[i] } };
          } catch {
            /* object without stitches */
          }
          return { id: o.id, first: null };
        }),
    );
    if (session !== this.current || (this.s.simPattern ?? this.s.pattern) !== pattern) return; // ui-k45 (glyphLayout / hooping preview)
    this.set({ simObjectStarts: objectRanges(data.decoded, firsts) });
  }

  private setSim(patch: Partial<AppState['simulator']>): void {
    this.set({ simulator: { ...this.s.simulator, ...patch } });
  }

  openSimulator(open = true): void {
    if (open) {
      this.setSim({ open: true, playing: false, progress: 0, event: null });
      void this.loadSimObjects();
    } else this.setSim({ open: false, playing: false, event: null });
  }

  /** Seek to a (fractional) command count; stops playback and clears a pending event. */
  simSeek(progress: number): void {
    const d = this.simData();
    const max = d?.decoded.count ?? 0;
    this.setSim({ progress: Math.max(0, Math.min(max, progress)), playing: false, event: null });
  }

  simStep(n: number): void {
    this.simSeek(Math.round(this.s.simulator.progress) + n);
  }

  simTogglePlay(): void {
    const sim = this.s.simulator;
    const d = this.simData();
    if (!d) return;
    if (sim.event) {
      // Continue after a colour change / stop: the event is done.
      this.setSim({ event: null, progress: sim.event.index + 1, playing: true });
      return;
    }
    if (sim.playing) this.setSim({ playing: false });
    else this.setSim({ playing: true, progress: sim.progress >= d.decoded.count ? 0 : sim.progress });
  }

  /** Previous / next object start. */
  simJumpObject(dir: 1 | -1): void {
    const starts = this.s.simObjectStarts;
    const p = Math.floor(this.s.simulator.progress);
    const target = dir > 0 ? starts.find((r) => r.start > p) : [...starts].reverse().find((r) => r.start < p);
    if (target) this.simSeek(target.start);
    else this.simSeek(dir > 0 ? (this.simData()?.decoded.count ?? 0) : 0);
  }

  /** Previous / next colour block start. */
  simJumpColor(dir: 1 | -1): void {
    const d = this.simData();
    if (!d) return;
    const p = Math.floor(this.s.simulator.progress);
    const target = dir > 0 ? d.blocks.find((b) => b.start > p) : [...d.blocks].reverse().find((b) => b.start < p);
    if (target) this.simSeek(target.start);
    else this.simSeek(dir > 0 ? d.decoded.count : 0);
  }

  simJumpToObject(id: string): void {
    const r = this.s.simObjectStarts.find((x) => x.id === id);
    if (r) this.simSeek(r.start);
  }

  /** Machine-time multiplier of "Max": the whole sew-out in about 30 s (at least ×50). */
  simMaxSpeed(): number {
    const d = this.simData();
    return Math.max(50, (d?.timeline.total ?? 0) / 30);
  }

  /**
   * Advance playback by `dt` seconds of real time at the chosen speed. Stops at colour changes
   * and stops (unless auto-continue), flashes trims, ends at the end. Returns the needle drops
   * done (for the sound) and the needle position (for "follow needle").
   */
  simAdvance(dt: number, now = performance.now()): { stitches: number; needle: Point | null } {
    const d = this.simData();
    const sim = this.s.simulator;
    if (!d || !sim.playing || sim.event) return { stitches: 0, needle: null };
    const speed = sim.speed > 0 ? sim.speed : this.simMaxSpeed();
    const from = sim.progress;
    let to = progressAt(d.timeline, timeAt(d.timeline, from) + dt * speed);
    let event: AppState['simulator']['event'] = null;
    let flash: AppState['simFlash'] = null;
    for (const e of d.events) {
      if (e.index < from) continue;
      if (e.index >= to) break;
      if (e.kind === 'trim') {
        flash = { x: d.decoded.x[e.index], y: d.decoded.y[e.index], at: now };
        continue;
      }
      if (!sim.autoContinue) {
        to = e.index; // wait before the colour change / stop
        event = { kind: e.kind, index: e.index };
        break;
      }
    }
    let stitches = 0;
    for (let i = Math.ceil(from); i < Math.floor(to); i++) if (d.decoded.kind[i] === 0) stitches++;
    const end = to >= d.decoded.count;
    this.setSim({ progress: Math.min(to, d.decoded.count), playing: !end && !event, event });
    if (flash) this.set({ simFlash: flash });
    return { stitches, needle: needleAt(d.decoded, to) };
  }

  /** The object being sewn now. */
  simCurrentObject(): string | null {
    return objectAt(this.s.simObjectStarts, this.s.simulator.progress)?.id ?? null;
  }

  // ----- tracing backdrop (D-36) ------------------------------------------------------------

  /** The engine can keep image assets: tracing images are offered. */
  get backdropSupported(): boolean {
    return typeof this.engine.putAsset === 'function' && typeof this.engine.getAsset === 'function';
  }

  /** Click-to-digitize a backdrop region (desktop). */
  get regionSupported(): boolean {
    return this.engine.features.autoDigitize && typeof this.engine.digitizeBackdropRegion === 'function';
  }

  private backdropCache = new Map<string, { url: string; width: number; height: number }>();

  /** Load the image of `asset` (blob URL + pixel size) for the canvas. */
  private async loadBackdropImage(asset: string | null): Promise<void> {
    if (!asset) {
      this.set({ backdropImage: null });
      return;
    }
    const cached = this.backdropCache.get(asset);
    if (cached) {
      this.set({ backdropImage: { asset, ...cached } });
      return;
    }
    const engine = this.engine;
    if (!engine.getAsset) return;
    try {
      const bytes = await engine.getAsset(asset);
      const size = imageSize(bytes) ?? { width: 0, height: 0 };
      const url = typeof URL.createObjectURL === 'function' ? URL.createObjectURL(new Blob([bytes as BlobPart], { type: imageMime(bytes) })) : '';
      this.backdropCache.set(asset, { url, ...size });
      if (this.s.design?.backdrop?.asset === asset) this.set({ backdropImage: { asset, url, ...size } });
    } catch {
      /* missing asset: nothing to draw */
    }
  }

  /** File → Add tracing image…: pick an image and place it. */
  async addBackdropFile(): Promise<void> {
    let picked;
    try {
      picked = await this.root.host.openFile({
        title: this.t('menu.addBackdrop'),
        filters: [{ name: this.t('files.images'), extensions: ['png', 'jpg', 'jpeg', 'webp', 'bmp', 'gif'] }],
      });
    } catch (e) {
      this.toast('error', this.t('errors.open', { message: errorMessage(e) }));
      return;
    }
    if (picked) await this.addBackdrop(picked.name, picked.bytes);
  }

  /**
   * Put an image under the design as the tracing backdrop (replacing the current one): real
   * proportions, fitted inside the hoop, half transparent, locked. One undo step.
   */
  async addBackdrop(name: string, bytes: Uint8Array): Promise<boolean> {
    const engine = this.engine;
    if (!engine.putAsset) return false;
    const placement = fitBackdrop(imageSize(bytes), currentHoop(this.s));
    let asset: string;
    try {
      asset = await this.run(() => engine.putAsset!(bytes, name));
    } catch (e) {
      this.toast('error', this.t('backdrop.failed', { message: errorMessage(e) }));
      return false;
    }
    const backdrop: Backdrop = { asset, ...placement, rotation_deg: 0, opacity: 0.5, visible: true, locked: true };
    const ok = await this.setBackdrop(backdrop, cmdLabel('cmd.addBackdrop'));
    // The toast offers to unlock right away (UX F34).
    if (ok) this.toast('success', this.t('backdrop.added'), { label: this.t('backdrop.unlockAction'), run: () => void this.patchBackdrop({ locked: false }, cmdLabel('cmd.backdrop')) });
    return ok;
  }

  /** Replace the backdrop placement (null removes it). One undo step; no-op when unchanged. */
  setBackdrop(next: Backdrop | null, label: string): Promise<boolean> {
    return this.exec((d) => (sameBackdrop(d.backdrop, next) ? null : this.batch([{ type: 'set_backdrop', backdrop: next }], label)));
  }

  /** Change some backdrop fields (opacity, visible, locked…). */
  patchBackdrop(patch: Partial<Backdrop>, label: string): Promise<boolean> {
    return this.exec((d) => {
      if (!d.backdrop) return null;
      const next = { ...d.backdrop, ...patch };
      return sameBackdrop(d.backdrop, next) ? null : this.batch([{ type: 'set_backdrop', backdrop: next }], label);
    });
  }

  removeBackdrop(): Promise<boolean> {
    return this.setBackdrop(null, cmdLabel('cmd.removeBackdrop'));
  }

  /** Fit the image inside the hoop again (keeps rotation 0, real proportions). */
  fitBackdropToHoop(): Promise<boolean> {
    const img = this.s.backdropImage;
    const placement = fitBackdrop(img && img.width ? img : null, currentHoop(this.s));
    return this.patchBackdrop({ ...placement, rotation_deg: 0 }, cmdLabel('cmd.backdrop'));
  }

  /** Digitize the backdrop region around `point` (one undo step); the new objects are selected. */
  async digitizeRegion(point: Point): Promise<boolean> {
    const engine = this.engine;
    if (!engine.digitizeBackdropRegion) return false;
    let ok = false;
    await this.withBusy(this.t('busy.digitizing'), () =>
      this.run(async () => {
        try {
          // The region gets the same contour choices as image → embroidery.
          // ui-shell (IN-20, AD-05): the click mode and the remembered thread chart
          const ids = await engine.digitizeBackdropRegion!(point, { tolerance: this.s.regionTolerance, ...outlineOptions(this.s.digitizePrefs), ...regionOptions(this.s) });
          await this.syncDocument(null, ids);
          ok = ids.length > 0;
          if (!ok) this.toast('info', this.t('backdrop.regionEmpty'));
        } catch (e) {
          // ui-shell (IN-20): a refusal that names a remedy ("use fill") becomes a toast with that action
          if (!regionRefusalToast(this, errorMessage(e), point)) this.toast('error', this.t('errors.digitize', { message: errorMessage(e) }));
        }
      }),
    );
    return ok;
  }

  // ----- tabs (D-39) ------------------------------------------------------------------------

  private makeSession(engine: EngineApi): DocSession {
    let id = engine.documentId ?? `doc-${++this.sessionCounter}`;
    while (this.sessions.some((x) => x.id === id)) id = `${id}-${++this.sessionCounter}`;
    return { id, engine, snap: null, lastAutosaveRevision: -1, heavyRevision: -1, stale: false, autoFit: true, unsubscribe: null };
  }

  private watch(session: DocSession): void {
    session.unsubscribe?.();
    session.unsubscribe = session.engine.onDocumentChanged?.((e) => void this.onExternalChange(session, e)) ?? null;
  }

  /** Document slices of a tab: live from the store for the active one, else its snapshot. */
  private stateOf(session: DocSession): DocSnapshot {
    return session === this.current ? docSnapshot(this.s) : (session.snap ?? blankDocSnapshot());
  }

  /** Update a tab's document slices (store when active, snapshot otherwise). */
  private patchDoc(session: DocSession, patch: Partial<DocSnapshot>): void {
    if (session === this.current) this.set(patch);
    else if (this.sessions.includes(session)) {
      session.snap = { ...(session.snap ?? blankDocSnapshot()), ...patch };
      this.syncTabs();
    }
  }

  private tabInfo(session: DocSession): TabInfo {
    const st = this.stateOf(session);
    return { id: session.id, title: documentName(st, this.t('app.untitled')), path: st.file.path, dirty: isDirty(st) };
  }

  private syncTabs(): void {
    this.set({ tabs: this.sessions.map((x) => this.tabInfo(x)), activeTab: this.current.id });
  }

  /** Is the active document an untouched, empty "Untitled" (Open may reuse its tab)? */
  isUntouched(): boolean {
    const s = this.s;
    return !!s.design && s.design.objects.length === 0 && !isDirty(s) && !s.doc.canUndo && !s.doc.canRedo && !s.file.name && !s.file.path;
  }

  /** Any open document with unsaved changes (window close guard). */
  anyDirty(): boolean {
    return this.sessions.some((x) => isDirty(this.stateOf(x)));
  }

  /**
   * Make `target` the active tab. Must run inside `run()`. The outgoing tab's document slices
   * are kept as a snapshot; the target's are put back into the store as they were.
   */
  private switchToLocked(target: DocSession): void {
    if (target === this.current) return;
    this.activeTool?.cancel();
    this.endPreviewGesture();
    if (this.pasteTimer) clearTimeout(this.pasteTimer);
    this.pasteTimer = null;
    // Late answers for the outgoing document are dropped.
    this.refreshGen++;
    this.selectionGen++;
    this.hoverGen++;
    const out = this.current;
    out.snap = docSnapshot(this.s);
    const snap = target.snap ?? blankDocSnapshot();
    target.snap = null;
    this.current = target;
    this.set({
      ...snap,
      simulator: { ...snap.simulator, playing: false },
      previewPattern: null,
      simPattern: null, // ui-k45 (glyphLayout / hooping preview)
      hover: null,
      toolPreview: null,
      dragTransform: null,
      dragAngle: null,
      dragPin: null,
      backdropDrag: null,
      focusField: null,
      // Node editing holds the outgoing document's path.
      ...(this.s.tool === 'nodes' ? { tool: 'select' as const } : {}),
    });
    this.syncTabs();
    void target.engine.activate?.().catch(() => undefined);
  }

  /** After a switch: re-read a tab that changed meanwhile, finish data that was still loading. */
  private async afterSwitchLocked(target: DocSession): Promise<void> {
    if (target.stale) {
      target.stale = false;
      await this.syncDocument(null);
      return;
    }
    if (this.s.design && target.heavyRevision !== this.s.doc.revision) this.heavyPromise = this.refreshHeavy(this.s.doc.revision);
    if (this.s.selection.some((id) => !this.s.outlines[id])) this.selectionPromise = this.loadSelectionData();
    if (target.fitOnLoad) {
      target.fitOnLoad = false;
      void this.heavyPromise.then(() => {
        if (this.current === target) this.zoomToFit();
      });
    }
  }

  /** A new, empty document in a new tab (made active). Must run inside `run()`. */
  private async newSessionLocked(): Promise<DocSession> {
    const engine = await this.root.createDocument!();
    const session = this.makeSession(engine);
    this.sessions.push(session);
    this.watch(session);
    this.switchToLocked(session);
    return session;
  }

  /** Where a file opens: the current tab when it is untouched (or without tabs), else a new tab. */
  private async openTargetLocked(): Promise<{ session: DocSession; created: boolean }> {
    if (!this.tabsSupported || this.isUntouched()) return { session: this.current, created: false };
    return { session: await this.newSessionLocked(), created: true };
  }

  /** Close a tab that is not the last one. Must run inside `run()`. */
  private async closeSessionLocked(session: DocSession): Promise<void> {
    const i = this.sessions.indexOf(session);
    if (i < 0 || this.sessions.length < 2) return;
    if (session === this.current) {
      const next = this.sessions[i + 1] ?? this.sessions[i - 1];
      this.switchToLocked(next);
      await this.afterSwitchLocked(next);
    }
    this.sessions.splice(this.sessions.indexOf(session), 1);
    session.unsubscribe?.();
    session.unsubscribe = null;
    session.snap = null;
    void this.root.host.clearRecovery(session.engine.documentId).catch(() => undefined);
    await session.engine.closeDocument?.().catch(() => undefined);
    this.syncTabs();
  }

  async activateTab(id: string): Promise<void> {
    const target = this.sessions.find((x) => x.id === id);
    if (!target || target === this.current) return;
    await this.run(async () => {
      if (!this.sessions.includes(target)) return;
      this.switchToLocked(target);
      await this.afterSwitchLocked(target);
    });
  }

  /** Rename a tab's document (double-click on the tab): one undo step in that document. */
  async renameTab(id: string, name: string): Promise<void> {
    const n = name.trim();
    if (!n) return;
    await this.activateTab(id);
    await this.rename(n);
  }

  /** Ctrl+Tab / Ctrl+Shift+Tab. */
  async nextTab(delta: 1 | -1): Promise<void> {
    const n = this.sessions.length;
    if (n < 2) return;
    const i = this.sessions.indexOf(this.current);
    await this.activateTab(this.sessions[(i + delta + n) % n].id);
  }

  /** Ctrl+1…8 = that tab, Ctrl+9 = the last one (like browsers). */
  async activateIndex(index: number): Promise<void> {
    const n = this.sessions.length;
    const target = index >= 8 ? this.sessions[n - 1] : this.sessions[index];
    if (target) await this.activateTab(target.id);
  }

  /** Drag-to-reorder in the tab bar. */
  moveTab(id: string, toIndex: number): void {
    const from = this.sessions.findIndex((x) => x.id === id);
    if (from < 0) return;
    const [session] = this.sessions.splice(from, 1);
    this.sessions.splice(Math.max(0, Math.min(this.sessions.length, toIndex)), 0, session);
    this.syncTabs();
  }

  /** Smallest free "Untitled design N" number among the open tabs (UX F8). */
  private nextUntitledN(): number {
    const used = new Set(this.sessions.map((x) => this.stateOf(x)).filter((st) => !st.file.name && isGenericName(st.design?.meta.name, this.t('app.untitled'))).map((st) => st.untitledN));
    let n = 1;
    while (used.has(n)) n++;
    return n;
  }

  async newTab(): Promise<void> {
    if (!this.tabsSupported) return this.newDocument();
    try {
      await this.run(async () => {
        const n = this.nextUntitledN();
        await this.newSessionLocked();
        this.set({ untitledN: n });
        await this.setupFreshDocument();
      });
    } catch (e) {
      this.toast('error', this.t('errors.engine', { message: errorMessage(e) }));
      return;
    }
    this.zoomToFit(true);
  }

  /**
   * Close a tab. Unsaved changes ask Save / Don't save / Cancel (the tab is shown first). The last
   * tab is never closed: it becomes an empty "Untitled" document. Returns false when cancelled.
   */
  async closeTab(id?: string): Promise<boolean> {
    const session = id ? this.sessions.find((x) => x.id === id) : this.current;
    if (!session) return false;
    if (isDirty(this.stateOf(session))) {
      if (session !== this.current) await this.activateTab(session.id);
      if (!(await this.guardUnsaved())) return false;
    }
    if (this.sessions.length > 1) {
      await this.run(() => this.closeSessionLocked(session));
      return true;
    }
    await this.run(async () => {
      this.activeTool?.cancel();
      this.cancelPreview();
      await this.engine.newDesign();
      this.set({ file: { name: null, path: null }, selection: [], aiMessages: [], simulator: { ...this.s.simulator, open: false, playing: false, progress: 0 } });
      await this.setupFreshDocument();
    });
    void this.root.host.clearRecovery(session.engine.documentId).catch(() => undefined);
    this.zoomToFit(true);
    return true;
  }

  async closeOtherTabs(id: string): Promise<void> {
    for (const session of this.sessions.filter((x) => x.id !== id)) {
      if (!(await this.closeTab(session.id))) return;
    }
    await this.activateTab(id);
  }

  /** "Duplicate tab": an exact copy of the document (settings, palette, objects) in a new tab, unsaved. */
  async duplicateTab(id: string): Promise<void> {
    const src = this.sessions.find((x) => x.id === id);
    if (!src || !this.tabsSupported) return;
    const st = this.stateOf(src);
    const copyName = this.t('tabs.copyName', { name: documentName(st, this.t('app.untitled')) });
    try {
      await this.run(async () => {
        const bytes = await src.engine.saveKas();
        await this.newSessionLocked();
        await this.engine.openFile('copy.kas', bytes);
        const d = await this.engine.design();
        if (!isGenericName(d.meta.name, this.t('app.untitled'))) {
          // Rename without an undo step: the copy is reloaded from its own bytes.
          await this.engine.apply({ type: 'set_meta', meta: { ...d.meta, name: copyName } });
          await this.engine.openFile('copy.kas', await this.engine.saveKas());
          this.set({ file: { name: null, path: null } });
        } else this.set({ file: { name: `${copyName}.kas`, path: null } });
        await this.syncDocument(null, []);
        this.set({ savedRevision: -1, view: st.view });
      });
    } catch (e) {
      this.toast('error', this.t('errors.open', { message: errorMessage(e) }));
    }
  }

  /** "Copy whole design to new tab": every object and its threads pasted into a new document. */
  async copyDesignToNewTab(id: string): Promise<void> {
    const src = this.sessions.find((x) => x.id === id);
    if (!src || !this.tabsSupported) return;
    const st = this.stateOf(src);
    if (!st.design || st.design.objects.length === 0) return;
    const data = makeClipboard(st.design, st.design.objects, st.bounds, src.id);
    // ui-arrange (K1): with its groups (D-43).
    const groups = clipboardGroups(st.design, st.design.objects.map((o) => o.id));
    if (groups.length) data.groups = groups;
    await this.newTab();
    await this.pasteData(data, 'inPlace');
    await this.waitForBounds();
    this.zoomToFit();
  }

  /** Files the OS asked us to open: one tab each. */
  async openFiles(files: { name: string; bytes: Uint8Array; path?: string }[]): Promise<void> {
    for (const f of files) await this.openPicked(f.name, f.bytes, f.path ?? null);
  }

  // ----- files ---------------------------------------------------------------------------

  private filters(kind: 'open' | 'import'): FileFilter[] {
    const t = this.t;
    const all = kind === 'open' ? ['kas', 'svg', ...MACHINE_EXTS, 'emb'] : ['svg', ...MACHINE_EXTS];
    const f: FileFilter[] = [{ name: t('files.allSupported'), extensions: all }];
    if (kind === 'open') f.push({ name: t('files.kas'), extensions: ['kas'] });
    f.push({ name: t('files.svg'), extensions: ['svg'] }, { name: t('files.machine'), extensions: MACHINE_EXTS });
    // EMB (D-34): listed so users can pick it; it only shows its preview and how to export.
    if (kind === 'open') f.push({ name: t('files.emb'), extensions: ['emb'] });
    // ui-library (K3, IO-02): PDF / AI artwork when the engine can import it
    const vector = this.libraryHooks?.vectorExts() ?? [];
    if (vector.length) {
      f[0] = { ...f[0], extensions: [...f[0].extensions, ...vector] };
      f.push({ name: t('library.files.vector'), extensions: vector });
    }
    return f;
  }

  async newDocument(): Promise<void> {
    if (this.tabsSupported) return this.newTab();
    // When the document is clean, queue the new document synchronously, so input that follows
    // (even in the same tick) lands in the new document, never in the old one.
    if (isDirty(this.s) && !(await this.guardUnsaved())) return;
    // Everything happens inside one queued operation: input that arrives meanwhile (a click with
    // the Text tool…) is applied only after the new document is set up and marked saved.
    await this.run(async () => {
      await this.engine.newDesign();
      this.set({ file: { name: null, path: null }, selection: [] });
      await this.setupFreshDocument();
    });
    void this.engine.host.clearRecovery().catch(() => undefined);
    this.zoomToFit(true);
  }

  /**
   * Give a brand-new (empty, no history) engine document the user's defaults — saved default
   * machine, thread names in the UI language — **without** an undo step: the defaults are
   * applied, then the document is reloaded from `.kas` bytes, which clears the history.
   * Marks the result as saved. Must run inside `run()`.
   */
  private async setupFreshDocument(): Promise<boolean> {
    const [d, st] = await Promise.all([this.engine.design(), this.engine.state()]);
    if (d.objects.length > 0 || st.canUndo || st.canRedo) return false;
    {
      const cmds: Command[] = [];
      const wanted = this.s.defaultMachine && this.s.machines.some((m) => m.id === this.s.defaultMachine) ? this.s.defaultMachine : d.settings.machine;
      const profile = this.s.machines.find((m) => m.id === wanted);
      // Always a concrete hoop (UX F1): validation, the canvas and export agree on it.
      const hoop = profile ? (profile.hoops.some((h) => h.id === d.settings.hoop) && wanted === d.settings.machine ? d.settings.hoop : pickHoop(profile, null)) : d.settings.hoop;
      if (wanted !== d.settings.machine || hoop !== d.settings.hoop) {
        cmds.push({ type: 'set_settings', settings: { ...d.settings, machine: wanted, hoop } });
      }
      const palette = this.localizedDefaultPalette(d.palette);
      if (palette) cmds.push({ type: 'set_palette', palette });
      if (cmds.length) {
        try {
          await this.engine.apply({ type: 'batch', commands: cmds, label: '' });
          const bytes = await this.engine.saveKas();
          await this.engine.openFile('untitled.kas', bytes);
        } catch {
          /* keep the engine defaults rather than fail New */
        }
      }
    }
    const doc = await this.engine.state();
    await this.syncDocument(doc, []);
    this.set({ savedRevision: doc.revision });
    return true;
  }

  /** The engine's default palette with thread names in the UI language (null = unchanged). */
  private localizedDefaultPalette(palette: Thread[]): Thread[] | null {
    if (this.i18n.language.startsWith('en')) return null;
    if (!palette.length || !palette.every((p) => DEFAULT_THREAD_NAMES.includes(p.name))) return null;
    const next = palette.map((p) => ({ ...p, name: this.t(`defaultThreads.${p.name.replace(/\s+/g, '')}`, { defaultValue: p.name }) }));
    return next.some((p, i) => p.name !== palette[i].name) ? next : null;
  }

  async open(): Promise<void> {
    let picked;
    try {
      picked = await this.engine.host.openFile({ title: this.t('menu.open'), filters: this.filters('open') });
    } catch (e) {
      this.toast('error', this.t('errors.open', { message: errorMessage(e) }));
      return;
    }
    if (!picked) return;
    await this.openPicked(picked.name, picked.bytes, picked.path ?? null);
  }

  /** Open a file as the document (also used for drag & drop). */
  async openPicked(name: string, bytes: Uint8Array, path: string | null): Promise<void> {
    const ext = extension(name);
    if (ext === 'emb') return this.showEmb(name, bytes);
    const vector = this.libraryHooks?.vectorExts().includes(ext) ?? false; // ui-library (K3, IO-02)
    if (!['kas', 'svg', ...MACHINE_EXTS].includes(ext) && !vector) {
      // ui-library (K3, OU-02): a known embroidery format the engine doesn't read explains itself
      if (this.libraryHooks?.explainUnsupported(name, bytes)) return;
      this.toast('error', this.t('errors.unsupported', { name }));
      return;
    }
    if (this.tabsSupported) {
      // Already open (same file): show that tab.
      const open = path ? this.sessions.find((x) => this.stateOf(x).file.path === path) : undefined;
      if (open) {
        await this.activateTab(open.id);
        return;
      }
    } else if (!(await this.guardUnsaved())) return;
    if (ext === 'svg') {
      this.openDialog({ kind: 'svgImport', name, text: new TextDecoder().decode(bytes), replace: true });
      return;
    }
    // ui-library (K3): PDF / AI artwork (IO-02); machine-file import options, asked once (IO-07)
    if (vector) return this.libraryHooks!.openVector(name, bytes, true);
    const importOptions = MACHINE_EXTS.includes(ext) && this.libraryHooks ? await this.libraryHooks.importOptions(name, bytes) : undefined;
    if (importOptions === null) return;
    await this.withBusy(this.t('busy.opening'), () =>
      this.run(async () => {
        let target: { session: DocSession; created: boolean } | null = null;
        try {
          target = await this.openTargetLocked();
          const isKas = ext === 'kas';
          if (!isKas) {
            // A machine file opens as a new document with the user's default machine.
            if (!target.created) await this.engine.newDesign();
            await this.setupFreshDocument();
          }
          const ids = importOptions ? await this.engine.openFile(name, bytes, importOptions) : await this.engine.openFile(name, bytes);
          if (!isKas) this.libraryHooks?.opened(this.engine, name, bytes, importOptions, true); // ui-library (K3, IO-07)
          this.set({ file: { name: isKas ? name : baseName(name), path: isKas ? path : null }, selection: [] });
          // Opened files start with nothing selected (UX F17).
          void ids;
          await this.syncDocument(null, []);
          this.set({ savedRevision: this.s.doc.revision });
          this.current.lastAutosaveRevision = this.s.doc.revision;
          // Only this document's autosave: without a key the desktop drops every tab's and the crashed session's.
          void this.root.host.clearRecovery(target.session.engine.documentId).catch(() => undefined);
        } catch (e) {
          this.toast('error', this.t('errors.open', { message: errorMessage(e) }));
          if (target?.created) await this.closeSessionLocked(target.session);
        }
      }),
    );
    await this.waitForBounds();
    this.zoomToFit();
  }

  /**
   * EMB files (D-34) are never opened: their design data is encrypted by the vendor. Show the
   * embedded preview and metadata (when the engine can read them) and explain how to export.
   */
  async showEmb(name: string, bytes: Uint8Array): Promise<void> {
    let info: EmbInfo | null = null;
    const read = this.engine.readEmb;
    if (read) {
      try {
        info = await this.withBusy(this.t('busy.opening'), () => read.call(this.engine, bytes));
      } catch {
        info = null;
      }
    }
    this.openDialog({ kind: 'emb', name, info });
  }

  async importFile(): Promise<void> {
    let picked;
    try {
      picked = await this.engine.host.openFile({ title: this.t('menu.import'), filters: this.filters('import') });
    } catch (e) {
      this.toast('error', this.t('errors.open', { message: errorMessage(e) }));
      return;
    }
    if (!picked) return;
    await this.importPicked(picked.name, picked.bytes);
  }

  async importPicked(name: string, bytes: Uint8Array): Promise<void> {
    const ext = extension(name);
    if (ext === 'kas') return this.openPicked(name, bytes, null);
    if (ext === 'emb') return this.showEmb(name, bytes);
    if (ext === 'svg') {
      this.openDialog({ kind: 'svgImport', name, text: new TextDecoder().decode(bytes), replace: false });
      return;
    }
    // ui-library (K3, IO-02): PDF / AI artwork
    if (this.libraryHooks?.vectorExts().includes(ext)) return this.libraryHooks.openVector(name, bytes, false);
    if (!MACHINE_EXTS.includes(ext)) {
      if (this.libraryHooks?.explainUnsupported(name, bytes)) return; // ui-library (K3, OU-02)
      this.toast('error', this.t('errors.unsupported', { name }));
      return;
    }
    const before = this.s.design?.objects.length ?? 0;
    const max = this.engine.features.maxObjects;
    if (max != null && before >= max) {
      this.toast('error', this.t('limits.objects', { max }));
      return;
    }
    // ui-library (K3, IO-07): machine-file import options, asked once
    const importOptions = this.libraryHooks ? await this.libraryHooks.importOptions(name, bytes) : undefined;
    if (importOptions === null) return;
    await this.withBusy(this.t('busy.importing'), () =>
      this.run(async () => {
        try {
          const ids = importOptions ? await this.engine.openFile(name, bytes, importOptions) : await this.engine.openFile(name, bytes);
          this.libraryHooks?.opened(this.engine, name, bytes, importOptions, false); // ui-library (K3, IO-07)
          await this.syncDocument(null, ids);
        } catch (e) {
          this.toast('error', this.t('errors.open', { message: errorMessage(e) }));
        }
      }),
    );
    await this.waitForBounds();
    this.zoomToFit();
  }

  /** `vector` (ui-library K3, IO-02): PDF / AI bytes imported with `engine.importVector` instead of `text`. */
  async importSvg(text: string, options: SvgImportOptions, replace: boolean, name: string, vector?: Uint8Array): Promise<boolean> {
    let ok = false;
    await this.withBusy(this.t('busy.importing'), () =>
      this.run(async () => {
        let target: { session: DocSession; created: boolean } | null = null;
        try {
          if (replace) {
            target = await this.openTargetLocked();
            if (!target.created) await this.engine.newDesign();
            await this.setupFreshDocument();
            this.set({ file: { name: baseName(name), path: null }, selection: [] });
          }
          const ids = vector && this.engine.importVector ? await this.engine.importVector(name, vector, options) : await this.engine.importSvg(text, options);
          await this.syncDocument(null, ids);
          if (replace) this.set({ savedRevision: this.s.doc.revision });
          ok = true;
        } catch (e) {
          this.toast('error', this.t(vector ? 'library.errors.vector' : 'errors.svg', { message: errorMessage(e) }));
          if (target?.created) await this.closeSessionLocked(target.session);
        }
      }),
    );
    if (ok) {
      await this.waitForBounds();
      this.zoomToFit();
    }
    return ok;
  }

  /** Save to the known path (desktop) or fall back to Save As. */
  async save(): Promise<boolean> {
    const { path, name } = this.s.file;
    if (path && this.engine.platform !== 'web' && extension(name ?? path) === 'kas') return this.saveTo(path);
    return this.saveAs();
  }

  saveAs(): Promise<boolean> {
    return this.saveTo(undefined);
  }

  private async saveTo(path: string | undefined): Promise<boolean> {
    // The tab may change while the save dialog is open: the result goes to this document.
    const session = this.current;
    try {
      const { bytes, revision } = await this.run(async () => ({
        bytes: await session.engine.saveKas(),
        revision: this.stateOf(session).doc.revision,
      }));
      const stem = safeFileStem(suggestedStem(this.stateOf(session), this.t('app.untitled')), this.t('app.untitled'));
      const saved = await this.engine.host.saveFile({
        title: this.t('menu.saveAs'),
        defaultName: `${stem}.kas`,
        filters: [{ name: this.t('files.kas'), extensions: ['kas'] }],
        data: bytes,
        path,
      });
      if (!saved) return false;
      this.patchDoc(session, { file: { name: saved.name, path: saved.path ?? null }, savedRevision: revision });
      session.lastAutosaveRevision = revision;
      void this.root.host.clearRecovery(session.engine.documentId).catch(() => undefined);
      this.toast('success', this.t('files.saved', { name: saved.name }));
      return true;
    } catch (e) {
      this.toast('error', this.t('errors.save', { message: errorMessage(e) }));
      return false;
    }
  }

  /** Export a machine file. Returns true when written. */
  async exportMachine(format: Format, fileName: string): Promise<boolean> {
    const max = this.engine.features.maxStitches;
    if (max != null && (this.s.stats?.stitch_count ?? 0) > max) {
      this.toast('error', this.t('limits.stitches', { max }));
      return false;
    }
    try {
      // ui-production (K3, CO-08): the active colourway (older adapters get the old call)
      const options = production.machineExportOptions(this.s);
      const data = await this.withBusy(this.t('busy.exporting'), () => this.run(() => (options ? this.engine.exportMachine(format, options) : this.engine.exportMachine(format))));
      const info = FORMATS.find((f) => f.id === format);
      const saved = await this.engine.host.saveFile({
        title: this.t('export.title'),
        defaultName: fileName,
        filters: [{ name: info?.name ?? format.toUpperCase(), extensions: [format] }],
        data,
      });
      if (!saved) return false;
      production.recordExport(this, { name: saved.name, path: saved.path, kind: 'machine', format }); // ui-production (K3, OU-14)
      this.toast('success', this.t('export.done', { name: saved.name }));
      return true;
    } catch (e) {
      this.toast('error', this.t('errors.export', { message: errorMessage(e) }));
      return false;
    }
  }

  async exportPng(options: Partial<RenderOptions>, fileName: string): Promise<boolean> {
    try {
      // ui-production (K3, CO-08): the active colourway
      const opts = production.renderOptionsWithColorway(this.s, options);
      const data = await this.withBusy(this.t('busy.exporting'), () => this.run(() => this.engine.renderPng(opts)));
      const saved = await this.engine.host.saveFile({
        title: this.t('exportPng.title'),
        defaultName: fileName,
        filters: [{ name: 'PNG', extensions: ['png'] }],
        data,
      });
      if (!saved) return false;
      production.recordExport(this, { name: saved.name, path: saved.path, kind: 'png', format: 'png' }); // ui-production (K3, OU-14)
      this.toast('success', this.t('export.done', { name: saved.name }));
      return true;
    } catch (e) {
      this.toast('error', this.t('errors.export', { message: errorMessage(e) }));
      return false;
    }
  }

  async autoDigitize(image: Uint8Array, options: Partial<AutoDigitizeOptions>, name: string): Promise<boolean> {
    let ok = false;
    let newIds: ObjectId[] = []; // ui-production (K3, AD-10)
    await this.withBusy(this.t('busy.digitizing'), () =>
      this.run(async () => {
        try {
          const ids = await this.engine.autoDigitize(image, options);
          newIds = ids;
          if (!this.s.file.name && !this.s.design?.meta.name) this.set({ file: { name: baseName(name), path: null } });
          await this.syncDocument(null, ids);
          ok = true;
        } catch (e) {
          this.toast('error', this.t('errors.digitize', { message: errorMessage(e) }));
        }
      }),
    );
    if (ok) {
      await this.waitForBounds();
      this.zoomToFit();
      this.toast('success', this.t('digitize.done'));
      production.afterAutoDigitize(this, image, newIds); // ui-production (K3, AD-10)
    }
    return ok;
  }

  /** Wait until heavy data for the current revision has arrived (for zoom-to-fit). */
  private async waitForBounds(): Promise<void> {
    const rev = this.s.doc.revision;
    for (let i = 0; i < 40; i++) {
      const ids = this.s.design?.objects.map((o) => o.id) ?? [];
      if (ids.every((id) => this.s.bounds[id]) && this.s.doc.revision === rev) return;
      await new Promise((r) => setTimeout(r, 25));
    }
  }

  async restoreRecovery(info: RecoveryItem): Promise<void> {
    await this.restoreRecoveries([info], true);
  }

  /**
   * Restore every autosave, each in its own tab (the first one into the current tab when it is untouched, or
   * always with `replace`). An old copy goes only after the restored design has an autosave of its own, so a
   * reload in between loses nothing.
   */
  async restoreRecoveries(items: RecoveryItem[], replace = false): Promise<void> {
    this.closeDialog();
    const restored: RecoveryItem[] = [];
    for (let i = 0; i < items.length; i++) {
      if (await this.restoreOne(items[i], i > 0 || (!replace && !this.isUntouched()))) restored.push(items[i]);
      await this.waitForBounds();
      this.zoomToFit();
    }
    if (!restored.length) return;
    this.toast('success', this.t('recovery.restored'));
    if (!(await this.autosave())) return;
    for (const { docKey } of restored) if (docKey !== undefined) void this.root.host.clearRecovery(docKey).catch(() => undefined);
  }

  private restoreOne(info: RecoveryItem, newTab: boolean): Promise<boolean> {
    return this.run(async () => {
      try {
        if (newTab && this.tabsSupported) await this.newSessionLocked();
        const name = info.name.toLowerCase().endsWith('.kas') ? info.name : `${info.name || 'recovered'}.kas`;
        await this.engine.openFile(name, info.bytes);
        this.set({ file: { name: baseName(name), path: null } });
        await this.syncDocument(null, []);
        this.set({ savedRevision: -1 });
        return true;
      } catch (e) {
        this.toast('error', this.t('errors.open', { message: errorMessage(e) }));
        return false;
      }
    });
  }

  declineRecovery(items?: RecoveryItem[]): void {
    this.closeDialog();
    const keys = items?.length ? items.map((i) => i.docKey) : [undefined];
    for (const key of new Set(keys)) void this.root.host.clearRecovery(key).catch(() => undefined);
  }

  /**
   * Autosave every unsaved document (each under its own key with tabs); `all` also takes saved ones with
   * something in them. Returns whether everything is stored.
   */
  async autosave(all = false): Promise<boolean> {
    let ok = true;
    for (const session of [...this.sessions]) {
      const st = this.stateOf(session);
      const wanted = isDirty(st) || (all && !!st.design?.objects.length);
      // `all` writes again even when nothing changed: saving a file drops its autosave.
      if (!wanted || (!all && st.doc.revision === session.lastAutosaveRevision)) continue;
      try {
        const revision = st.doc.revision;
        const bytes = await this.run(() => session.engine.saveKas());
        await this.root.host.autosave(documentName(st, this.t('app.untitled')), bytes, session.engine.documentId);
        session.lastAutosaveRevision = revision;
      } catch {
        ok = false; // the next autosave tries again
      }
    }
    return ok;
  }

  async finishWelcome(machineId: string | null, template: KObject[] | null, palette: Thread[] | null, templateName?: string): Promise<void> {
    this.closeDialog();
    void this.engine.host.saveSetting(SETTINGS.firstRun, true).catch(() => undefined);
    if (this.engine.platform === 'mobile') void this.engine.host.saveSetting(SETTINGS.language, this.s.language).catch(() => undefined);
    if (machineId) {
      // An explicit choice becomes the saved default; an empty document adopts it right away
      // (without an undo step). A design with objects keeps its own machine.
      this.set({ defaultMachine: machineId });
      void this.engine.host.saveSetting(SETTINGS.machine, machineId).catch(() => undefined);
      await this.run(() => this.setupFreshDocument());
    }
    if (template && template.length) {
      const cmds: Command[] = [];
      if (palette) cmds.push({ type: 'set_palette', palette });
      template.forEach((object) => cmds.push({ type: 'add_object', object, index: null }));
      // The document is named after the template (UX F8) unless it already has a name.
      const d = this.s.design;
      if (templateName && d && isGenericName(d.meta.name, this.t('app.untitled'))) cmds.push({ type: 'set_meta', meta: { ...d.meta, name: templateName } });
      await this.exec(() => this.batch(cmds, cmdLabel('cmd.template')), { select: [] });
      this.set({ savedRevision: this.s.doc.revision });
    }
    await this.waitForBounds();
    this.zoomToFit(!template);
  }

  // ----- AI ------------------------------------------------------------------------------------

  async loadAiProviders(): Promise<void> {
    const ai = this.engine.ai;
    if (!ai) return;
    try {
      const providers = await ai.providers();
      const cur = this.s.aiProviderId;
      const id = providers.some((p) => p.id === cur) ? cur : (providers[0]?.id ?? null);
      this.set({ aiProviders: providers, aiProviderId: id });
    } catch {
      /* AI unavailable */
    }
  }

  setAiProvider(id: string): void {
    this.set({ aiProviderId: id });
    void this.engine.host.saveSetting(SETTINGS.aiProvider, id).catch(() => undefined);
  }

  async saveAiProvider(config: AiProviderConfig, apiKey: string | null): Promise<void> {
    const ai = this.engine.ai;
    if (!ai) return;
    const providers = await ai.saveProvider(config, apiKey);
    this.set({ aiProviders: providers });
    if (!this.s.aiProviderId) this.setAiProvider(config.id);
  }

  async removeAiProvider(id: string): Promise<void> {
    const ai = this.engine.ai;
    if (!ai) return;
    const providers = await ai.removeProvider(id);
    const cur = this.s.aiProviderId === id ? (providers[0]?.id ?? null) : this.s.aiProviderId;
    this.set({ aiProviders: providers, aiProviderId: cur });
  }

  /** Ask for one-time consent before the first request to a cloud provider. */
  private async ensureConsent(providerId: string): Promise<boolean> {
    const p = this.s.aiProviders.find((x) => x.id === providerId);
    if (!p) return false;
    if (p.local || p.consented) return true;
    const ok = await new Promise<boolean>((resolve) => this.openDialog({ kind: 'aiConsent', provider: p, resolve }));
    if (!ok) return false;
    const { has_key: _hasKey, ...config } = p;
    void _hasKey;
    await this.saveAiProvider({ ...config, consented: true }, null);
    return true;
  }

  async sendAi(text: string): Promise<void> {
    const ai = this.engine.ai;
    const providerId = this.s.aiProviderId;
    if (!ai || !providerId || !text.trim() || this.s.aiBusy) return;
    if (!(await this.ensureConsent(providerId))) return;
    const revision = this.s.doc.revision;
    const session = this.current;
    const append = (m: AppState['aiMessages'][number]) => this.patchDoc(session, { aiMessages: [...this.stateOf(session).aiMessages, m] });
    const userMsg = { id: ++this.aiMsgId, role: 'user' as const, content: text.trim() };
    this.set({ aiMessages: [...this.s.aiMessages, userMsg], aiBusy: true });
    const history: AiChatMessage[] = this.s.aiMessages
      .filter((m) => m.role !== 'error')
      .map((m) => ({ role: m.role as 'user' | 'assistant', content: m.content }));
    try {
      const turn = await ai.chat(providerId, history, this.s.selection);
      const msg = {
        id: ++this.aiMsgId,
        role: 'assistant' as const,
        content: turn.reply,
        turn,
        revision,
        status: turn.proposal ? ('pending' as const) : undefined,
      };
      append(msg);
    } catch (e) {
      append({ id: ++this.aiMsgId, role: 'error', content: errorMessage(e) });
    } finally {
      this.set({ aiBusy: false });
    }
  }

  private setAiStatus(id: number, status: 'pending' | 'previewing' | 'applied' | 'discarded'): void {
    this.set({
      aiMessages: this.s.aiMessages.map((m) =>
        m.id === id ? { ...m, status } : m.status === 'previewing' && status === 'previewing' ? { ...m, status: 'pending' } : m,
      ),
    });
  }

  previewAi(id: number): void {
    const m = this.s.aiMessages.find((x) => x.id === id);
    if (!m?.turn?.proposal) return;
    if (m.status === 'previewing') {
      this.cancelPreview();
      this.setAiStatus(id, 'pending');
      return;
    }
    this.cancelPreview();
    this.preview(m.turn.proposal);
    this.setAiStatus(id, 'previewing');
  }

  /** A proposal is only valid for the revision it was computed on. */
  isAiStale(id: number): boolean {
    const m = this.s.aiMessages.find((x) => x.id === id);
    return !!m && m.revision !== undefined && m.revision !== this.s.doc.revision;
  }

  async applyAi(id: number): Promise<void> {
    const m = this.s.aiMessages.find((x) => x.id === id);
    if (!m?.turn?.proposal) return;
    if (this.isAiStale(id)) {
      this.toast('warning', this.t('ai.stale'));
      return;
    }
    const proposal = m.turn.proposal;
    const cmd: Command = proposal.type === 'batch' ? proposal : this.batch([proposal], cmdLabel('ai.applyLabel'))!;
    const ok = await this.exec(() => cmd, { endPreview: true });
    if (ok) this.setAiStatus(id, 'applied');
  }

  discardAi(id: number): void {
    const m = this.s.aiMessages.find((x) => x.id === id);
    if (m?.status === 'previewing') this.cancelPreview();
    this.setAiStatus(id, 'discarded');
  }

  clearAiChat(): void {
    this.cancelPreview();
    this.set({ aiMessages: [] });
  }

  // ----- ui-production (K3) ----------------------------------------------------------------

  /**
   * Run a document change the engine makes itself (e.g. `upgradeDefaults`, D-53) in the command
   * queue: ends a live preview, refreshes the mirror; false (with a toast) when it fails.
   */
  applyEngineChange(fn: (engine: EngineApi) => Promise<{ revision: number }>): Promise<boolean> {
    return this.run(async () => {
      this.endPreviewGesture();
      try {
        const doc = await fn(this.engine);
        await this.syncDocument(doc);
        return true;
      } catch (e) {
        this.commandError(e);
        return false;
      }
    });
  }

  /** D-81: the engine's thread-layer cap over `ids` ([] = the whole design), one undo step; no-op without the engine method. */
  reduceThreadStacks(ids: ObjectId[] = []): Promise<boolean> {
    if (typeof this.engine.reduceThreadStacks !== 'function') return Promise.resolve(false);
    return this.applyEngineChange((e) => e.reduceThreadStacks!(ids));
  }

  /** Re-read the pattern the canvas shows (e.g. after switching the viewed colourway, CO-08). */
  refreshPattern(): void {
    this.heavyPromise = this.refreshHeavy(this.s.doc.revision);
  }

  /** One-time cloud consent for `providerId` (true when local or already given). */
  aiConsent(providerId: string): Promise<boolean> {
    return this.ensureConsent(providerId);
  }

  /** Put a request and the assistant's answer (with its proposal) into the chat; returns the answer's id. */
  addAiTurn(request: string, turn: AiTurn, revision: number): number | null {
    const user = { id: ++this.aiMsgId, role: 'user' as const, content: request };
    const answer = { id: ++this.aiMsgId, role: 'assistant' as const, content: turn.reply, turn, revision, status: turn.proposal ? ('pending' as const) : undefined };
    this.set({ aiMessages: [...this.s.aiMessages, user, answer] });
    return answer.id;
  }

  /** Put a request and its error into the chat. */
  addAiError(request: string, message: string): void {
    this.set({ aiMessages: [...this.s.aiMessages, { id: ++this.aiMsgId, role: 'user', content: request }, { id: ++this.aiMsgId, role: 'error', content: message }] });
  }

  // ----- misc ----------------------------------------------------------------------------

  machineFormats(): Format[] {
    const m = currentMachine(this.s);
    const preferred = (m?.formats ?? []).filter((f): f is Format => FORMATS.some((x) => x.id === f));
    return [...preferred, ...FORMATS.map((f) => f.id).filter((f) => !preferred.includes(f))];
  }
}

/** Best-effort write to the system clipboard (no error when the platform refuses). */
async function writeSystemText(text: string): Promise<void> {
  try {
    const cb = (globalThis.navigator as Navigator | undefined)?.clipboard as Clipboard | undefined;
    if (cb && typeof cb.writeText === 'function') await cb.writeText(text);
  } catch {
    /* not allowed here: the app clipboard still works */
  }
}

/** Best-effort read of the system clipboard text (null when unavailable or not allowed in time). */
async function readSystemText(): Promise<string | null> {
  try {
    const cb = (globalThis.navigator as Navigator | undefined)?.clipboard as Clipboard | undefined;
    if (!cb || typeof cb.readText !== 'function') return null;
    return await Promise.race([cb.readText(), new Promise<null>((r) => setTimeout(() => r(null), 1500))]);
  } catch {
    return null;
  }
}

function navigatorLanguage(): string {
  try {
    return (globalThis.navigator?.language ?? 'en').toLowerCase();
  } catch {
    return 'en';
  }
}
