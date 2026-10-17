// The controller: every engine interaction goes through here. It serialises document commands,
// mirrors the engine state into the store after each change, runs live previews, file
// operations, autosave and the AI assistant flow. Components call controller methods and read
// the store; they never call the engine directly for document changes.

import type { i18n as I18n, TFunction } from 'i18next';
import {
  FORMATS,
  defaultStitch,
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
import type { Point } from '@kasnak/engine-api';
import type { Tool } from '../tools/types';
import { cmdLabel, displayLabel } from '../app/labels';
import { baseName, errorMessage, extension, safeFileStem } from '../lib/format';
import { rectCenter, unionRects } from '../lib/geometry';
import { borderThread, canAddBorder, cloneObjects, IMPORTED_SCALE_LIMIT, importedScaleChange, indexOfObject, objectById, removeThreadPlan, reorderIds } from '../lib/objects';
import { concatBuffers } from '../lib/stitchBuffer';
import { fitRect, zoomAt, PX_PER_MM } from '../lib/view';
import {
  currentHoop,
  currentMachine,
  documentName,
  isDirty,
  type AppState,
  type AppStore,
  type ConfirmChoice,
  type DialogState,
  type Language,
  type ThemePref,
  type Toast,
  type ToolId,
  FABRIC_COLORS,
} from './store';

export const SETTINGS = {
  language: 'ui.language',
  theme: 'ui.theme',
  firstRun: 'ui.firstRunDone',
  machine: 'ui.defaultMachine',
  grid: 'ui.showGrid',
  rulers: 'ui.showRulers',
  jumps: 'ui.showJumps',
  renderMode: 'ui.renderMode',
  aiProvider: 'ai.provider',
  sequenceOpen: 'ui.sequenceOpen',
  fabricColor: 'ui.fabricColor',
} as const;

/** English names of the engine's default palette (kasnak-core defaults), localised for new documents. */
export const DEFAULT_THREAD_NAMES = ['Black', 'White', 'Red', 'Royal Blue', 'Green', 'Yellow', 'Orange', 'Purple', 'Brown', 'Grey'];

const AUTOSAVE_MS = 60_000;
const MACHINE_EXTS = ['dst', 'vp3', 'pes', 'jef', 'exp'];

interface ExecOptions {
  /** Select these ids after the command (default: keep the selection). */
  select?: ObjectId[];
  /** Ends a live preview gesture. */
  endPreview?: boolean;
  /** Don't toast on error (caller handles it). */
  quiet?: boolean;
}

export class Controller {
  readonly engine: EngineApi;
  readonly store: AppStore;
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
  private lastAutosaveRevision = -1;
  private hoverGen = 0;
  private disposed = false;
  private initGen = 0;
  /** The tool currently driving the canvas (set by <CanvasView/>). */
  activeTool: Tool | null = null;
  /** Command count of the stitch layer (simulator), set by <CanvasView/>. */
  rendererCommandCount: (() => number) | null = null;
  /** Last pointer position over the canvas (world mm). */
  pointerWorld: Point | null = null;
  /** Image dropped on the canvas, picked up by the auto-digitize dialog. */
  pendingImage: { name: string; bytes: Uint8Array } | null = null;

  constructor(engine: EngineApi, store: AppStore, i18n: I18n) {
    this.engine = engine;
    this.store = store;
    this.i18n = i18n;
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
    const [language, theme, grid, rulers, jumps, renderMode, firstRun, aiProvider, seqOpen, defaultMachine, fabricColor] = await Promise.all([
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
    ]);
    if (stale()) return;
    const lang: Language = language ?? (navigatorLanguage().startsWith('tr') ? 'tr' : 'en');
    await this.i18n.changeLanguage(lang);
    this.set({
      language: lang,
      theme: theme ?? 'system',
      showGrid: grid ?? true,
      showRulers: rulers ?? true,
      showJumps: jumps ?? false,
      renderMode: renderMode === 'realistic' && this.engine.features.realisticRender ? 'realistic' : 'flat',
      aiProviderId: aiProvider,
      sequenceOpen: seqOpen ?? true,
      defaultMachine,
      fabricColor: fabricColor ?? FABRIC_COLORS[0].color,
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
    this.unsubscribeDocChanges?.();
    this.unsubscribeDocChanges = this.engine.onDocumentChanged?.((e) => void this.onExternalChange(e)) ?? null;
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
      const info = await host.takeRecovery();
      if (stale()) return;
      if (info) {
        recovered = true;
        this.openDialog({ kind: 'recovery', info });
      }
    } catch {
      /* no recovery available */
    }
    if (!recovered && !firstRun && !opened) this.openDialog({ kind: 'welcome' });

    if (stale()) return;
    if (this.autosaveTimer) clearInterval(this.autosaveTimer);
    this.autosaveTimer = setInterval(() => void this.autosave(), AUTOSAVE_MS);
  }

  dispose(): void {
    this.disposed = true;
    if (this.autosaveTimer) clearInterval(this.autosaveTimer);
    this.unsubscribeDocChanges?.();
    this.unsubscribeDocChanges = null;
  }

  private unsubscribeDocChanges: (() => void) | null = null;

  /**
   * The document changed outside the UI's own commands: re-read it in place (view, file name and
   * the selection of objects that still exist are kept), mark it unsaved and tell the user.
   */
  private async onExternalChange(e: DocumentChangedEvent): Promise<void> {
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
      const cmd = build(design);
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
        this.toast('error', limit);
        return false;
      }
      try {
        const doc = await this.engine.apply(cmd);
        await this.syncDocument(doc, opts.select);
        return true;
      } catch (e) {
        if (hadPreview) this.set({ previewPattern: null });
        if (!opts.quiet) this.toast('error', this.t('errors.command', { message: errorMessage(e) }));
        return false;
      }
    });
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
    const e = this.engine;
    const [pattern, bounds, stats, warnings] = await Promise.all([
      e.pattern().catch((err) => {
        this.toast('error', this.t('errors.engine', { message: errorMessage(err) }));
        return null;
      }),
      e.objectBounds().catch(() => ({}) as Record<ObjectId, Rect>),
      e.stats().catch(() => null),
      e.validate().catch(() => []),
    ]);
    if (gen !== this.refreshGen || this.disposed) return;
    const patch: Partial<AppState> = { bounds, stats, warnings: [...warnings, ...this.uiWarnings(bounds)] };
    if (pattern) patch.pattern = pattern;
    if (!this.previewActive) patch.previewPattern = null;
    this.set(patch);
    const sim = this.s.simulator;
    if (sim.open && pattern) {
      const count = Math.floor(pattern.buffer.byteLength / 12);
      if (sim.progress > count) this.set({ simulator: { ...sim, progress: count } });
    }
    void revision;
  }

  /** Outlines and stitch highlight of the selected objects. */
  async loadSelectionData(): Promise<void> {
    const gen = ++this.selectionGen;
    const ids = this.s.selection;
    if (ids.length === 0) {
      this.set({ outlines: {}, overlayBuffer: null });
      return;
    }
    try {
      const [outlines, buffers] = await Promise.all([
        Promise.all(ids.map((id) => this.engine.objectOutlines(id).catch(() => []))),
        Promise.all(ids.map((id) => this.engine.objectStitches(id).catch(() => new ArrayBuffer(0)))),
      ]);
      if (gen !== this.selectionGen) return;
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
      const lines = await this.engine.objectOutlines(id).catch(() => []);
      if (gen !== this.hoverGen) return;
      this.set({ hover: id, outlines: { ...this.s.outlines, [id]: lines } });
    } else this.set({ hover: id });
  }

  // ----- selection -----------------------------------------------------------------------

  select(ids: ObjectId[]): void {
    const design = this.s.design;
    const valid = new Set(design?.objects.map((o) => o.id) ?? []);
    const next = [...new Set(ids)].filter((id) => valid.has(id));
    const cur = this.s.selection;
    if (next.length === cur.length && next.every((id, i) => id === cur[i])) return;
    this.set({ selection: next, focusField: null });
    const first = next.length === 1 ? objectById(design, next[0]) : undefined;
    if (first) this.set({ activeThread: first.thread });
    this.selectionPromise = this.loadSelectionData();
  }

  toggleSelect(id: ObjectId): void {
    const cur = this.s.selection;
    this.select(cur.includes(id) ? cur.filter((x) => x !== id) : [...cur, id]);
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
      try {
        const p: PatternData = await this.engine.previewPattern(cmd);
        if (gen === this.previewGen && this.previewActive) this.set({ previewPattern: p });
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

  duplicateSelection(): Promise<boolean> {
    const d = this.s.design;
    if (!d || this.s.selection.length === 0) return Promise.resolve(false);
    const sel = d.objects.filter((o) => this.s.selection.includes(o.id));
    const copies = cloneObjects(sel, 3, 3);
    const lastIndex = Math.max(...sel.map((o) => indexOfObject(d, o.id)));
    return this.addObjects(copies, cmdLabel('cmd.duplicate'), lastIndex + 1);
  }

  copySelection(): void {
    const d = this.s.design;
    if (!d) return;
    const sel = d.objects.filter((o) => this.s.selection.includes(o.id));
    if (sel.length) this.set({ clipboard: cloneObjects(sel) });
  }

  cutSelection(): void {
    this.copySelection();
    void this.deleteSelection();
  }

  paste(): Promise<boolean> {
    const clip = this.s.clipboard;
    if (clip.length === 0) return Promise.resolve(false);
    const palette = this.s.design?.palette.length ?? 1;
    const copies = cloneObjects(clip, 2, 2).map((o) => ({ ...o, thread: Math.min(o.thread, palette - 1) }));
    // Next paste lands a bit further away.
    this.set({ clipboard: cloneObjects(clip, 2, 2) });
    return this.addObjects(copies, cmdLabel('cmd.paste'));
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

  setView(view: AppState['view']): void {
    this.set({ view });
  }

  zoomToFit(hoopOnly = false): void {
    const s = this.s;
    const design = unionRects(Object.values(s.bounds));
    const hoop = currentHoop(s);
    let rect: Rect | null = hoopOnly ? null : design;
    if (!rect && hoop) rect = { min: { x: -hoop.width / 2, y: -hoop.height / 2 }, max: { x: hoop.width / 2, y: hoop.height / 2 } };
    if (!rect) rect = { min: { x: -50, y: -50 }, max: { x: 50, y: 50 } };
    this.set({ view: fitRect(rect, s.viewport, 48) });
  }

  zoomToSelection(): void {
    const s = this.s;
    const rect = unionRects(s.selection.map((id) => s.bounds[id]).filter(Boolean));
    if (rect) this.set({ view: fitRect(rect, s.viewport, 80) });
  }

  zoom100(): void {
    this.set({ view: { ...this.s.view, zoom: PX_PER_MM } });
  }

  zoomBy(factor: number): void {
    const s = this.s;
    this.set({ view: zoomAt(s.view, s.viewport, { x: s.viewport.width / 2, y: s.viewport.height / 2 }, factor) });
  }

  centerOn(rect: Rect): void {
    const c = rectCenter(rect);
    this.set({ view: { ...this.s.view, centerX: c.x, centerY: c.y } });
  }

  setTool(tool: ToolId): void {
    if (this.s.tool === tool) return;
    this.set({ tool, toolPreview: null });
  }

  // ----- prefs -------------------------------------------------------------------------------

  async setLanguage(lang: Language): Promise<void> {
    await this.i18n.changeLanguage(lang);
    this.set({ language: lang });
    void this.engine.host.saveSetting(SETTINGS.language, lang).catch(() => undefined);
  }

  setTheme(theme: ThemePref): void {
    this.set({ theme });
    void this.engine.host.saveSetting(SETTINGS.theme, theme).catch(() => undefined);
  }

  setPref(key: 'showGrid' | 'showRulers' | 'showJumps' | 'sequenceOpen', value: boolean): void {
    this.set({ [key]: value } as Partial<AppState>);
    const map = { showGrid: SETTINGS.grid, showRulers: SETTINGS.rulers, showJumps: SETTINGS.jumps, sequenceOpen: SETTINGS.sequenceOpen };
    void this.engine.host.saveSetting(map[key], value).catch(() => undefined);
  }

  setFabricColor(color: string): void {
    this.set({ fabricColor: color });
    void this.engine.host.saveSetting(SETTINGS.fabricColor, color).catch(() => undefined);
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

  toast(kind: Toast['kind'], message: string, action?: Toast['action']): void {
    const id = ++this.toastId;
    this.set({ toasts: [...this.s.toasts, { id, kind, message, action }].slice(-4) });
    const ms = kind === 'error' ? 8000 : 4000;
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

  // ----- files ---------------------------------------------------------------------------

  private filters(kind: 'open' | 'import'): FileFilter[] {
    const t = this.t;
    const all = kind === 'open' ? ['kas', 'svg', ...MACHINE_EXTS] : ['svg', ...MACHINE_EXTS];
    const f: FileFilter[] = [{ name: t('files.allSupported'), extensions: all }];
    if (kind === 'open') f.push({ name: t('files.kas'), extensions: ['kas'] });
    f.push({ name: t('files.svg'), extensions: ['svg'] }, { name: t('files.machine'), extensions: MACHINE_EXTS });
    return f;
  }

  async newDocument(): Promise<void> {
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
      const machine = this.s.defaultMachine;
      if (machine && machine !== d.settings.machine && this.s.machines.some((m) => m.id === machine)) {
        cmds.push({ type: 'set_settings', settings: { ...d.settings, machine, hoop: null } });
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
    if (!['kas', 'svg', ...MACHINE_EXTS].includes(ext)) {
      this.toast('error', this.t('errors.unsupported', { name }));
      return;
    }
    if (!(await this.guardUnsaved())) return;
    if (ext === 'svg') {
      this.openDialog({ kind: 'svgImport', name, text: new TextDecoder().decode(bytes), replace: true });
      return;
    }
    await this.withBusy(this.t('busy.opening'), () =>
      this.run(async () => {
        try {
          const isKas = ext === 'kas';
          if (!isKas) {
            // A machine file opens as a new document with the user's default machine.
            await this.engine.newDesign();
            await this.setupFreshDocument();
          }
          const ids = await this.engine.openFile(name, bytes);
          this.set({ file: { name: isKas ? name : baseName(name), path: isKas ? path : null }, selection: [] });
          await this.syncDocument(null, isKas ? [] : ids);
          this.set({ savedRevision: this.s.doc.revision });
        } catch (e) {
          this.toast('error', this.t('errors.open', { message: errorMessage(e) }));
        }
      }),
    );
    void this.engine.host.clearRecovery().catch(() => undefined);
    await this.waitForBounds();
    this.zoomToFit();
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
    if (ext === 'svg') {
      this.openDialog({ kind: 'svgImport', name, text: new TextDecoder().decode(bytes), replace: false });
      return;
    }
    if (!MACHINE_EXTS.includes(ext)) {
      this.toast('error', this.t('errors.unsupported', { name }));
      return;
    }
    const before = this.s.design?.objects.length ?? 0;
    const max = this.engine.features.maxObjects;
    if (max != null && before >= max) {
      this.toast('error', this.t('limits.objects', { max }));
      return;
    }
    await this.withBusy(this.t('busy.importing'), () =>
      this.run(async () => {
        try {
          const ids = await this.engine.openFile(name, bytes);
          await this.syncDocument(null, ids);
        } catch (e) {
          this.toast('error', this.t('errors.open', { message: errorMessage(e) }));
        }
      }),
    );
    await this.waitForBounds();
    this.zoomToFit();
  }

  async importSvg(text: string, options: SvgImportOptions, replace: boolean, name: string): Promise<boolean> {
    let ok = false;
    await this.withBusy(this.t('busy.importing'), () =>
      this.run(async () => {
        try {
          if (replace) {
            await this.engine.newDesign();
            await this.setupFreshDocument();
            this.set({ file: { name: baseName(name), path: null }, selection: [] });
          }
          const ids = await this.engine.importSvg(text, options);
          await this.syncDocument(null, ids);
          if (replace) this.set({ savedRevision: this.s.doc.revision });
          ok = true;
        } catch (e) {
          this.toast('error', this.t('errors.svg', { message: errorMessage(e) }));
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
    if (path && this.engine.platform === 'desktop' && extension(name ?? path) === 'kas') return this.saveTo(path);
    return this.saveAs();
  }

  saveAs(): Promise<boolean> {
    return this.saveTo(undefined);
  }

  private async saveTo(path: string | undefined): Promise<boolean> {
    try {
      const { bytes, revision } = await this.run(async () => ({
        bytes: await this.engine.saveKas(),
        revision: this.s.doc.revision,
      }));
      const stem = safeFileStem(documentName(this.s, ''), this.t('app.untitled'));
      const saved = await this.engine.host.saveFile({
        title: this.t('menu.saveAs'),
        defaultName: `${stem}.kas`,
        filters: [{ name: this.t('files.kas'), extensions: ['kas'] }],
        data: bytes,
        path,
      });
      if (!saved) return false;
      this.set({ file: { name: saved.name, path: saved.path ?? null }, savedRevision: revision });
      this.lastAutosaveRevision = revision;
      void this.engine.host.clearRecovery().catch(() => undefined);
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
      const data = await this.withBusy(this.t('busy.exporting'), () => this.run(() => this.engine.exportMachine(format)));
      const info = FORMATS.find((f) => f.id === format);
      const saved = await this.engine.host.saveFile({
        title: this.t('export.title'),
        defaultName: fileName,
        filters: [{ name: info?.name ?? format.toUpperCase(), extensions: [format] }],
        data,
      });
      if (!saved) return false;
      this.toast('success', this.t('export.done', { name: saved.name }));
      return true;
    } catch (e) {
      this.toast('error', this.t('errors.export', { message: errorMessage(e) }));
      return false;
    }
  }

  async exportPng(options: Partial<RenderOptions>, fileName: string): Promise<boolean> {
    try {
      const data = await this.withBusy(this.t('busy.exporting'), () => this.run(() => this.engine.renderPng(options)));
      const saved = await this.engine.host.saveFile({
        title: this.t('exportPng.title'),
        defaultName: fileName,
        filters: [{ name: 'PNG', extensions: ['png'] }],
        data,
      });
      if (!saved) return false;
      this.toast('success', this.t('export.done', { name: saved.name }));
      return true;
    } catch (e) {
      this.toast('error', this.t('errors.export', { message: errorMessage(e) }));
      return false;
    }
  }

  async autoDigitize(image: Uint8Array, options: Partial<AutoDigitizeOptions>, name: string): Promise<boolean> {
    let ok = false;
    await this.withBusy(this.t('busy.digitizing'), () =>
      this.run(async () => {
        try {
          const ids = await this.engine.autoDigitize(image, options);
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

  async restoreRecovery(info: { name: string; bytes: Uint8Array }): Promise<void> {
    this.closeDialog();
    await this.run(async () => {
      try {
        const name = info.name.toLowerCase().endsWith('.kas') ? info.name : `${info.name || 'recovered'}.kas`;
        await this.engine.openFile(name, info.bytes);
        this.set({ file: { name: baseName(name), path: null } });
        await this.syncDocument(null, []);
        this.set({ savedRevision: -1 });
        this.toast('success', this.t('recovery.restored'));
      } catch (e) {
        this.toast('error', this.t('errors.open', { message: errorMessage(e) }));
      }
    });
    await this.waitForBounds();
    this.zoomToFit();
  }

  declineRecovery(): void {
    this.closeDialog();
    void this.engine.host.clearRecovery().catch(() => undefined);
  }

  private async autosave(): Promise<void> {
    const s = this.s;
    if (!isDirty(s) || s.doc.revision === this.lastAutosaveRevision) return;
    try {
      const revision = s.doc.revision;
      const bytes = await this.run(() => this.engine.saveKas());
      await this.engine.host.autosave(documentName(s, this.t('app.untitled')), bytes);
      this.lastAutosaveRevision = revision;
    } catch {
      /* autosave is best effort */
    }
  }

  async finishWelcome(machineId: string | null, template: KObject[] | null, palette: Thread[] | null): Promise<void> {
    this.closeDialog();
    void this.engine.host.saveSetting(SETTINGS.firstRun, true).catch(() => undefined);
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
      this.set({ aiMessages: [...this.s.aiMessages, msg] });
    } catch (e) {
      this.set({ aiMessages: [...this.s.aiMessages, { id: ++this.aiMsgId, role: 'error', content: errorMessage(e) }] });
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

  // ----- misc ----------------------------------------------------------------------------

  machineFormats(): Format[] {
    const m = currentMachine(this.s);
    const preferred = (m?.formats ?? []).filter((f): f is Format => FORMATS.some((x) => x.id === f));
    return [...preferred, ...FORMATS.map((f) => f.id).filter((f) => !preferred.includes(f))];
  }
}

function navigatorLanguage(): string {
  try {
    return (globalThis.navigator?.language ?? 'en').toLowerCase();
  } catch {
    return 'en';
  }
}
