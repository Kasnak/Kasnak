// Main-thread side: `createWasmEngine()` starts the engine worker and exposes it as EngineApi.
//
// One worker hosts one engine per open document (tabs, D-39). A `WebSession` owns the worker,
// the host, WebMCP and caches shared by all documents; each document gets its own EngineApi
// object (`documentId`, own undo history, own web limits, own onDocumentChanged listeners).

import type {
  BoolOp,
  Command,
  ExportOptions,
  Design,
  DocumentChangedEvent,
  EngineApi,
  FabricProfile,
  Features,
  FontList,
  FontRef,
  Format,
  GeometryApi,
  Hooping,
  HoopingSettings,
  HostApi,
  JoinStyle,
  MachineImportOptions,
  McpApi,
  MachineProfile,
  MotifInfo,
  ObjectId,
  Path,
  Point,
  Rect,
  RenderOptions,
  ReportRequest,
  SimplifyOptions,
  SwatchOptions,
  SvgImportOptions,
  ThreadChart,
  VectorExportOptions,
} from '@kasnak/engine-api';
import { WEB_FEATURES } from './features';
import { createWebHost, type WebHost } from './host';
import { WebMcp, type ModelContextLike } from './mcp';
import {
  ERROR_NAMES,
  namedError,
  type CallMessage,
  type EngineLimits,
  type InitMessage,
  type Json,
  type WorkerMethod,
  type WorkerMethods,
  type WorkerToMain,
} from './protocol';

/** Where a document came from after an engine restart. */
export type RestoreSource =
  /** The last document the UI read with `design()` (nothing or almost nothing lost). */
  | 'live'
  /** The document's last autosave (used when the live document crashed the engine again). */
  | 'autosave';

/** Reported by `onRestart`, once per open document, after the engine crashed and restarted. */
export interface RestartInfo {
  /** The document (tab) this report is about. */
  documentId: string;
  /** `source !== null`. */
  restored: boolean;
  /** null: nothing could be restored, the document starts with an empty design. */
  source: RestoreSource | null;
  /** RFC 3339 time of the restored state; null when nothing was restored. */
  savedAt: string | null;
  /** Crashes within the last minute (1 = first). Repeated crashes fall back to older states. */
  crashes: number;
  /** The crash (`EngineCrashedError`, message includes the Rust panic). */
  error: Error;
  /**
   * An `onDocumentChanged` listener (the UI) of this document existed when the restore
   * finished; it gets { source: 'engine-restart' } and resyncs itself.
   */
  uiNotified: boolean;
}

export interface WasmEngineOptions {
  /** Platform services (default: `createWebHost()`). */
  host?: HostApi;
  /** Override feature flags / limits (e.g. `{ maxStitches: null }` for tests). */
  features?: Partial<Features>;
  /** Create the worker (default: the bundled module worker). */
  createWorker?: () => Worker;
  /**
   * Called per open document after the engine crashed, was restarted and the documents were
   * restored. History is gone and revisions restart. onDocumentChanged listeners also get
   * { source: 'engine-restart' } and resync themselves; this callback is for logging.
   */
  onRestart?: (info: RestartInfo) => void;
  /** WebMCP model context lookup (default: document/navigator.modelContext; tests inject a fake). */
  modelContext?: () => ModelContextLike | null;
}

/** EngineApi of one web document, plus web extras. */
export interface WasmEngineApi extends EngineApi {
  readonly platform: 'web';
  readonly host: HostApi;
  /** Kasnak version of the wasm engine. */
  readonly version: string;
  /** WebMCP access for AI agents in the browser (D-32), shared by all documents. */
  readonly mcp: McpApi;
  readonly documentId: string;
  onDocumentChanged(listener: (event: DocumentChangedEvent) => void): () => void;
  /** A new, empty document (tab) in the same worker, sharing host and WebMCP. */
  createDocument(): Promise<WasmEngineApi>;
  /** This document became the active tab: WebMCP tools act on it. */
  activate(): Promise<void>;
  /** Close this document and free its engine (refused for the last open document). */
  closeDocument(): Promise<void>;
  /**
   * Documents open in this page's worker session, active first. A page reload starts a new
   * worker, so earlier tabs come back through host.takeRecoveries(), not here.
   */
  listDocuments(): Promise<WasmEngineApi[]>;
  /** Store the UI selection of this document; WebMCP tool calls pass it as `selection`. */
  setSelection(ids: ObjectId[]): Promise<void>;
  /** Tear everything down: unregister WebMCP tools and terminate the worker (all documents). */
  dispose(): Promise<void>;
  /**
   * Testing only: make the engine panic. The call rejects with `EngineCrashedError`, the worker
   * restarts and every open document is restored (`onRestart` reports the outcome).
   */
  debugCrash(): Promise<void>;
}

interface Pending {
  resolve(value: unknown): void;
  reject(reason: Error): void;
}

type Restored = Pick<RestartInfo, 'source' | 'savedAt'>;

/** Largest asset (backdrop image) accepted, like the engine (`MAX_ASSET_BYTES`). */
export const MAX_ASSET_BYTES = 25 * 2 ** 20;
/** Main-thread copy of recent assets kept for crash restores. */
const ASSET_CACHE_BYTES = 25 * 2 ** 20;
/** Crashes closer together than this escalate to an older restore source. */
const CRASH_WINDOW_MS = 60_000;

function defaultWorker(): Worker {
  return new Worker(new URL('./worker.ts', import.meta.url), { type: 'module', name: 'kasnak-engine' });
}

function newDocumentId(): string {
  try {
    return crypto.randomUUID();
  } catch {
    return `doc-${Date.now().toString(36)}-${Math.random().toString(36).slice(2)}`;
  }
}

type Post = <M extends WorkerMethod>(
  doc: string,
  method: M,
  args: WorkerMethods[M]['args'],
) => Promise<WorkerMethods[M]['result']>;

interface RecoverContext {
  /** 0 = newest restore source; higher = older/safer after repeated crashes. */
  level: number;
  crashes: number;
  cause: Error;
  /** False when a newer crash superseded this restart (it reports itself). */
  current(): boolean;
}

/** RPC over one engine worker, restarting it if the engine crashes. */
class EngineWorker {
  private worker: Worker | null = null;
  private nextId = 1;
  private readonly pending = new Map<number, Pending>();
  /** Calls wait for this (worker startup, crash recovery) before being posted. */
  private gate: Promise<unknown> = Promise.resolve();
  private crashTimes: number[] = [];
  private restartGen = 0;
  version = '';

  constructor(
    private readonly create: () => Worker,
    private readonly limits: EngineLimits,
    /** Recreate and restore the documents in a fresh worker, then report. */
    private readonly recover: (post: Post, ctx: RecoverContext) => Promise<void>,
  ) {}

  /** Start a worker; resolves when the wasm module is ready. */
  start(): Promise<void> {
    const worker = this.create();
    this.worker = worker;
    const ready = new Promise<void>((resolve, reject) => {
      worker.addEventListener('message', (e: MessageEvent<WorkerToMain>) => {
        if (this.worker !== worker) return;
        const m = e.data;
        if ('type' in m) {
          if (m.type === 'ready') {
            this.version = m.version;
            resolve();
          } else {
            const err = namedError('EngineInitError', `Could not start the Kasnak engine: ${m.message}`);
            reject(err);
            this.failAll(err);
          }
          return;
        }
        const p = this.pending.get(m.id);
        if (!p) return;
        this.pending.delete(m.id);
        if (m.ok) {
          p.resolve(m.result);
        } else {
          p.reject(namedError(m.error.name, m.error.message));
          if (m.error.fatal) this.restart(namedError(m.error.name, m.error.message));
        }
      });
      worker.addEventListener('error', (e: ErrorEvent) => {
        if (this.worker !== worker) return;
        e.preventDefault();
        const err = namedError('EngineInitError', `The engine worker failed: ${e.message || 'unknown error'}`);
        reject(err);
        this.failAll(err);
      });
    });
    const init: InitMessage = { type: 'init', limits: this.limits };
    worker.postMessage(init);
    this.gate = ready;
    return ready;
  }

  private failAll(err: Error): void {
    const all = [...this.pending.values()];
    this.pending.clear();
    for (const p of all) p.reject(err);
  }

  /**
   * Terminate the crashed worker, start a new one and restore the documents. Crashes within
   * CRASH_WINDOW_MS of each other escalate the restore level (live document → autosave →
   * empty), so a document that crashes the engine cannot cause a restart loop.
   */
  private restart(cause: Error): void {
    this.failAll(namedError(ERROR_NAMES.crashed, cause.message));
    this.worker?.terminate();
    this.worker = null;
    const now = Date.now();
    this.crashTimes = this.crashTimes.filter((t) => now - t < CRASH_WINDOW_MS).concat(now);
    const crashes = this.crashTimes.length;
    const gen = ++this.restartGen;
    this.gate = (async () => {
      try {
        await this.start();
      } catch {
        return;
      }
      await this.recover(this.post.bind(this) as Post, {
        level: crashes - 1,
        crashes,
        cause,
        current: () => gen === this.restartGen,
      }).catch(() => undefined);
    })();
  }

  /** Post a call immediately (no gate). */
  post<M extends WorkerMethod>(
    doc: string,
    method: M,
    args: WorkerMethods[M]['args'],
  ): Promise<WorkerMethods[M]['result']> {
    const worker = this.worker;
    if (!worker) return Promise.reject(namedError(ERROR_NAMES.crashed, 'The engine is restarting.'));
    const id = this.nextId++;
    return new Promise((resolve, reject) => {
      this.pending.set(id, { resolve: resolve as (v: unknown) => void, reject });
      const msg: CallMessage<M> = { id, doc, method, args };
      worker.postMessage(msg);
    });
  }

  /** Call an engine method of document `doc` (in order, after startup/recovery). */
  call<M extends WorkerMethod>(
    doc: string,
    method: M,
    ...args: WorkerMethods[M]['args']
  ): Promise<WorkerMethods[M]['result']> {
    const run = () => this.post(doc, method, args);
    return this.gate.then(run, run);
  }

  terminate(): void {
    this.worker?.terminate();
    this.worker = null;
    this.failAll(namedError('EngineClosedError', 'The engine was closed.'));
  }
}

/** One open document. */
interface DocRecord {
  id: string;
  /**
   * The last design the UI read: the first choice when restoring after a crash (the UI reads
   * design() after every change, so this loses nothing or almost nothing). Same object the UI
   * holds, so it costs no extra memory.
   */
  live: { design: Design; at: number } | null;
  listeners: Set<(event: DocumentChangedEvent) => void>;
  /** The UI's selection (setSelection): WebMCP tools get it as "this". */
  selection: ObjectId[];
  /**
   * Shown as a tab (activated at least once; the first document always). Documents that never
   * were are the UI's scratch documents (import previews, library insert): never listed, never
   * the WebMCP target by fallback.
   */
  tab: boolean;
  api: WasmEngineApi;
}

/** Ask once (per session), with the caller's document. */
function once<T>(f: (doc: string) => Promise<T>): (doc: string) => Promise<T> {
  let p: Promise<T> | null = null;
  return (doc) => {
    p ??= f(doc).catch((e: unknown) => {
      p = null;
      throw e;
    });
    return p;
  };
}

/** Worker, host, WebMCP and caches shared by all open documents. */
class WebSession {
  readonly docs = new Map<string, DocRecord>();
  private active: string | null = null;
  readonly host: HostApi;
  readonly features: Features;
  readonly rpc: EngineWorker;
  readonly mcp: WebMcp;
  /**
   * Assets (backdrop images) this page put or read, newest last, ≤ ASSET_CACHE_BYTES in total:
   * a live restore loads only the Design JSON, so backdrop images are put back from here.
   */
  private readonly assetCache = new Map<string, Uint8Array>();
  /** The user's thread charts (session-wide; re-sent to a restarted worker). */
  userCharts: ThreadChart[] | null = null;
  private readonly machines: (doc: string) => Promise<MachineProfile[]>;
  private readonly fabrics: (doc: string) => Promise<FabricProfile[]>;
  private readonly threadCharts: (doc: string) => Promise<ThreadChart[]>;
  private readonly fonts: (doc: string) => Promise<FontList>;
  readonly motifs: (doc: string) => Promise<MotifInfo[]>;

  constructor(private readonly options: WasmEngineOptions) {
    this.host = options.host ?? createWebHost();
    this.features = { ...WEB_FEATURES, ...options.features };
    this.rpc = new EngineWorker(
      options.createWorker ?? defaultWorker,
      { maxStitches: this.features.maxStitches, maxObjects: this.features.maxObjects },
      (post, ctx) => this.recover(post, ctx),
    );
    const rpc = this.rpc;
    this.machines = once((doc) => rpc.call(doc, 'machines'));
    this.fabrics = once((doc) => rpc.call(doc, 'fabrics'));
    this.threadCharts = once((doc) => rpc.call(doc, 'threadCharts'));
    this.motifs = once((doc) => rpc.call(doc, 'builtinMotifs'));
    this.fonts = once((doc) =>
      rpc.call(doc, 'fonts').then((f) => (this.features.systemFonts ? f : { builtin: f.builtin, system: [] })),
    );
    // WebMCP acts on the active document.
    this.mcp = new WebMcp({
      host: this.host,
      definitions: (opts) => rpc.call(this.activeId(), 'toolDefinitions', opts),
      instructions: () => rpc.call(this.activeId(), 'toolInstructions'),
      call: (name, args, opts) => {
        const doc = this.activeId();
        return rpc.call(doc, 'callTool', name, args, this.docs.get(doc)?.selection ?? [], opts);
      },
      documentChanged: (event) => this.emit(this.activeId(), event),
      modelContext: options.modelContext,
    });
  }

  /** Open documents of this page's worker session, active first, then in opening order. */
  listDocuments(): WasmEngineApi[] {
    const all = [...this.docs.values()].filter((d) => d.tab || d.id === this.active);
    const active = this.docs.has(this.active ?? '') ? this.active : null;
    return [...all.filter((d) => d.id === active), ...all.filter((d) => d.id !== active)].map((d) => d.api);
  }

  activeId(): string {
    if (this.active && this.docs.has(this.active)) return this.active;
    const docs = [...this.docs.values()];
    const first = docs.find((d) => d.tab) ?? docs[0];
    if (!first) throw namedError('EngineClosedError', 'No document is open.');
    return first.id;
  }

  emit(doc: string, event: DocumentChangedEvent): void {
    for (const l of [...(this.docs.get(doc)?.listeners ?? [])]) {
      try {
        l(event);
      } catch (e) {
        console.error('[kasnak] onDocumentChanged listener failed', e);
      }
    }
  }

  private rememberAsset(name: string, bytes: Uint8Array): void {
    if (bytes.byteLength > ASSET_CACHE_BYTES) return;
    this.assetCache.delete(name);
    this.assetCache.set(name, bytes);
    let total = 0;
    for (const b of this.assetCache.values()) total += b.byteLength;
    for (const [k, b] of this.assetCache) {
      if (total <= ASSET_CACHE_BYTES) break;
      this.assetCache.delete(k);
      total -= b.byteLength;
    }
  }

  /** A new document with its own engine in the worker. */
  async openDocument(tab = false): Promise<WasmEngineApi> {
    const id = newDocumentId();
    await this.rpc.call(id, 'createDoc');
    const rec: DocRecord = { id, live: null, selection: [], tab, listeners: new Set(), api: null as unknown as WasmEngineApi };
    rec.api = this.makeApi(rec);
    this.docs.set(id, rec);
    return rec.api;
  }

  async closeDocument(id: string): Promise<void> {
    if (!this.docs.has(id)) return;
    if (this.docs.size <= 1) throw namedError('InvalidInputError', 'The last open document cannot be closed.');
    this.docs.delete(id);
    if (this.active === id) this.active = null;
    await this.rpc.call(id, 'closeDoc').catch(() => undefined);
  }

  async dispose(): Promise<void> {
    await this.mcp.shutdown().catch(() => undefined);
    this.rpc.terminate();
  }

  /** level 0: live document → level 1: its autosave → level ≥ 2: empty design. */
  private async restoreDoc(post: Post, rec: DocRecord, level: number, first: boolean): Promise<Restored> {
    if (level === 0 && rec.live) {
      try {
        await post(rec.id, 'loadDesign', [rec.live.design]);
        const backdrop = rec.live.design.backdrop?.asset;
        const bytes = backdrop ? this.assetCache.get(backdrop) : undefined;
        if (backdrop && bytes) await post(rec.id, 'putAsset', [bytes, backdrop]).catch(() => undefined);
        return { source: 'live', savedAt: new Date(rec.live.at).toISOString() };
      } catch {
        // fall back to the autosave
      }
    }
    if (level <= 1) {
      const host = this.host as Partial<WebHost>;
      // Per-document autosave (docKey = documentId); the first document also accepts the
      // single legacy autosave of a UI that does not pass docKeys.
      const snapshot = (await host.currentAutosave?.(rec.id)) ?? (first ? await host.currentAutosave?.() : null);
      if (snapshot) {
        const name = /\.kas$/i.test(snapshot.name) ? snapshot.name : `${snapshot.name || 'recovered'}.kas`;
        await post(rec.id, 'openFile', [name, snapshot.bytes]);
        return { source: 'autosave', savedAt: snapshot.savedAt };
      }
    }
    return { source: null, savedAt: null };
  }

  /** Recreate every open document in the fresh worker, restore it, then report per document. */
  private async recover(post: Post, ctx: RecoverContext): Promise<void> {
    const results: [DocRecord, Restored][] = [];
    let first = true;
    for (const rec of this.docs.values()) {
      let restored: Restored = { source: null, savedAt: null };
      try {
        await post(rec.id, 'createDoc', []);
        // The new worker has no user charts yet (they are session-wide in the worker).
        if (first && this.userCharts) await post(rec.id, 'setUserCharts', [this.userCharts]).catch(() => undefined);
        restored = await this.restoreDoc(post, rec, ctx.level, first);
      } catch {
        restored = { source: null, savedAt: null };
      }
      first = false;
      results.push([rec, restored]);
    }
    if (!ctx.current()) return;
    // Runs inside the restart gate: engine calls made here run right after it opens.
    for (const [rec, restored] of results) {
      // Keep the autosave in step with a restored live document, so a reload offers this
      // state. Through the normal call path: if the document crashes the engine again, the
      // next restart escalates to the (untouched) older autosave.
      if (restored.source === 'live' && rec.live) {
        const name = rec.live.design.meta.name || 'Untitled';
        void rec.api
          .saveKas()
          .then((kas) => this.host.autosave(name, kas, rec.id))
          .catch(() => undefined);
      }
      const uiNotified = rec.listeners.size > 0;
      void rec.api
        .state()
        .then((s) => this.emit(rec.id, { revision: s.revision, source: 'engine-restart', label: restored.source }))
        .catch(() => undefined);
      this.options.onRestart?.({
        documentId: rec.id,
        ...restored,
        restored: restored.source !== null,
        crashes: ctx.crashes,
        error: ctx.cause,
        uiNotified,
      });
    }
  }

  private makeApi(rec: DocRecord): WasmEngineApi {
    const rpc = this.rpc;
    const doc = rec.id;
    // Shaping calls (D-46): pure, so any document's engine can run them; outline reads this one.
    // Paths cross to the worker as JSON text (see protocol.ts: much cheaper than cloning objects).
    const text = JSON.stringify;
    const path = async (p: Promise<Json<Path>>): Promise<Path> => JSON.parse(await p) as Path;
    const paths = async (p: Promise<Json<Path[]>>): Promise<Path[]> => JSON.parse(await p) as Path[];
    const geometry: GeometryApi = {
      outline: (ids: ObjectId[]) => path(rpc.call(doc, 'geometryOutline', ids)),
      boolean: (op: BoolOp, a: Path, b: Path) => path(rpc.call(doc, 'geometryBoolean', op, text(a), text(b))),
      offset: (p: Path, distance: number, join?: JoinStyle) =>
        path(rpc.call(doc, 'geometryOffset', text(p), distance, join ?? null)),
      simplify: (p: Path, tolerance: number) => path(rpc.call(doc, 'geometrySimplify', text(p), tolerance)),
      breakApart: (p: Path) => paths(rpc.call(doc, 'geometryBreakApart', text(p))),
      divide: (list: Path[], overlap: number) => paths(rpc.call(doc, 'geometryDivide', text(list ?? []), overlap)),
      knife: (p: Path, line: Point[], overlap: number) =>
        paths(rpc.call(doc, 'geometryKnife', text(p), text(line ?? []), overlap)),
    };
    return {
      platform: 'web',
      features: this.features,
      host: this.host,
      ai: null,
      mcp: this.mcp,
      documentId: doc,
      version: rpc.version,
      onDocumentChanged: (listener) => {
        rec.listeners.add(listener);
        return () => {
          rec.listeners.delete(listener);
        };
      },
      createDocument: () => this.openDocument(),
      activate: async () => {
        if (this.docs.has(doc)) {
          this.active = doc;
          rec.tab = true;
        }
      },
      closeDocument: () => this.closeDocument(doc),
      listDocuments: async () => this.listDocuments(),
      setSelection: async (ids: ObjectId[]) => {
        rec.selection = [...ids];
      },
      dispose: () => this.dispose(),
      debugCrash: () => rpc.call(doc, 'debugPanic'),

      state: () => rpc.call(doc, 'state'),
      design: () =>
        rpc.call(doc, 'design').then((design) => {
          rec.live = { design, at: Date.now() };
          return design;
        }),
      newDesign: () => rpc.call(doc, 'newDesign'),
      apply: (command: Command) => rpc.call(doc, 'apply', command),
      undo: () => rpc.call(doc, 'undo'),
      redo: () => rpc.call(doc, 'redo'),
      autoSequence: () => rpc.call(doc, 'autoSequence'),

      pattern: () => rpc.call(doc, 'pattern'),
      previewPattern: (command: Command) => rpc.call(doc, 'previewPattern', command),
      topPattern: (command?: Command | null) => rpc.call(doc, 'topPattern', command ?? null),
      objectStitches: (id: ObjectId) => rpc.call(doc, 'objectStitches', id),
      objectOutlines: (id: ObjectId) => rpc.call(doc, 'objectOutlines', id),
      objectBounds: () => rpc.call(doc, 'objectBounds'),
      hitTest: (point: Point, tolerance: number) => rpc.call(doc, 'hitTest', point.x, point.y, tolerance),
      objectsInRect: (rect: Rect) =>
        rpc.call(doc, 'objectsInRect', rect.min.x, rect.min.y, rect.max.x, rect.max.y),
      stats: () => rpc.call(doc, 'stats'),
      validate: () => rpc.call(doc, 'validate'),

      machines: () => this.machines(doc),
      fabrics: () => this.fabrics(doc),
      threadCharts: () => this.threadCharts(doc),
      fonts: () => this.fonts(doc),

      openFile: (fileName: string, bytes: Uint8Array, options?: MachineImportOptions) =>
        rpc.call(doc, 'openFile', fileName, bytes, options ?? null),
      saveKas: () => rpc.call(doc, 'saveKas'),
      exportMachine: (format: Format, options?: ExportOptions) => rpc.call(doc, 'exportMachine', format, options ?? null),
      renderPng: (options: Partial<RenderOptions>) => rpc.call(doc, 'renderPng', options ?? {}),
      importSvg: (svg: string, options: Partial<SvgImportOptions>) =>
        rpc.call(doc, 'importSvg', svg, options ?? {}),
      readEmb: (bytes: Uint8Array) => rpc.call(doc, 'readEmb', bytes),
      putAsset: async (bytes: Uint8Array, fileName: string) => {
        // Same cap as the engine, checked before copying the bytes into wasm memory.
        if (bytes.byteLength > MAX_ASSET_BYTES) {
          throw namedError(
            'InvalidInputError',
            `${fileName} is too large (${Math.ceil(bytes.byteLength / 2 ** 20)} MB; the limit is ${MAX_ASSET_BYTES / 2 ** 20} MB)`,
          );
        }
        const name = await rpc.call(doc, 'putAsset', bytes, fileName);
        this.rememberAsset(name, bytes);
        return name;
      },
      getAsset: async (name: string) => {
        const bytes = await rpc.call(doc, 'getAsset', name);
        this.rememberAsset(name, bytes);
        return bytes;
      },
      geometry,
      densityGrid: (cell: number) => rpc.call(doc, 'densityGrid', cell),

      // wave K3 (D-49…D-53)
      report: (request: ReportRequest) => {
        // Images travel as bytes next to the request, never inside its JSON.
        const { logo, mockup_png: mockup, ...rest } = request;
        return rpc.call(doc, 'report', JSON.stringify(rest), logo ?? null, mockup ?? null);
      },
      exportVector: (options: VectorExportOptions) => rpc.call(doc, 'exportVector', options),
      importVector: (fileName: string, bytes: Uint8Array, options: Partial<SvgImportOptions>) =>
        rpc.call(doc, 'importVector', fileName, bytes, options ?? {}),
      setUserCharts: async (charts: ThreadChart[]) => {
        this.userCharts = [...charts];
        await rpc.call(doc, 'setUserCharts', this.userCharts);
      },
      lastImportReport: () => rpc.call(doc, 'lastImportReport'),
      parseThreadChart: (fileName: string, bytes: Uint8Array) => rpc.call(doc, 'parseThreadChart', fileName, bytes),
      conversionTable: (fromId: string, toId: string) => rpc.call(doc, 'conversionTable', fromId, toId),
      upgradeDefaults: () => rpc.call(doc, 'upgradeDefaults'),
      reduceThreadStacks: (ids: ObjectId[]) => rpc.call(doc, 'reduceThreadStacks', ids),

      // waves K4 / K5 (D-54…D-61)
      fontInfo: (font: FontRef) => rpc.call(doc, 'fontInfo', font),
      textToObjects: (id: ObjectId) => rpc.call(doc, 'textToObjects', id),
      breakIntoColumns: (id: ObjectId) => rpc.call(doc, 'breakIntoColumns', id),
      convertFont: (fileName: string, bytes: Uint8Array) => rpc.call(doc, 'convertFont', fileName, bytes),
      exportRoster: (format: Format, options: { combined: boolean; colorway?: number | null }) =>
        rpc.call(doc, 'exportRoster', format, options),
      hoopingPlan: (preview?: { hoopings?: Hooping[]; settings?: HoopingSettings }) => rpc.call(doc, 'hoopingPlan', preview ?? null),
      hoopingPattern: (index: number) => rpc.call(doc, 'hoopingPattern', index),
      glyphLayout: (id: ObjectId) => rpc.call(doc, 'glyphLayout', id),
      exportHoopings: (format: Format, options?: ExportOptions) => rpc.call(doc, 'exportHoopings', format, options ?? null),
      splitObjectAt: (id: ObjectId, point: Point) => rpc.call(doc, 'splitObjectAt', id, point.x, point.y),
      batchApplique: (ids: ObjectId[]) => rpc.call(doc, 'batchApplique', ids),
      builtinMotifs: () => this.motifs(doc),
      motifFromObject: (id: ObjectId) => rpc.call(doc, 'motifFromObject', id),

      // wave Z (D-66)
      simplifyDesign: (options: SimplifyOptions) => rpc.call(doc, 'simplifyDesign', options),
      convertStitches: (ids: ObjectId[]) => rpc.call(doc, 'convertStitches', ids),
      makeSwatches: (id: ObjectId, options: SwatchOptions) => rpc.call(doc, 'makeSwatches', id, options),
      measure: () => rpc.call(doc, 'measure'),
      cuts: () => rpc.call(doc, 'cuts'),
      autoDigitize: () =>
        Promise.reject(
          namedError(
            ERROR_NAMES.unsupported,
            'Auto-digitizing is not available in Kasnak Web. Get the free Kasnak desktop app to use it.',
          ),
        ),
    };
  }
}

/**
 * Start the Kasnak engine (WebAssembly in a module Web Worker) and return the web EngineApi of
 * the first document; more documents (tabs) come from `createDocument()`.
 * Rejects if the worker or the wasm module cannot be loaded.
 */
export async function createWasmEngine(options: WasmEngineOptions = {}): Promise<WasmEngineApi> {
  const session = new WebSession(options);
  await session.rpc.start();
  const first = await session.openDocument(true);
  // Re-register the agent tools if the user turned WebMCP on in an earlier session.
  void session.mcp.restore().catch(() => undefined);
  return first;
}
