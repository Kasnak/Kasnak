// Main-thread side: `createWasmEngine()` starts the engine worker and exposes it as EngineApi.

import type {
  Command,
  Design,
  EngineApi,
  FabricProfile,
  Features,
  FontList,
  Format,
  HostApi,
  MachineProfile,
  ObjectId,
  Point,
  Rect,
  RenderOptions,
  SvgImportOptions,
  ThreadChart,
} from '@kasnak/engine-api';
import { WEB_FEATURES } from './features';
import { createWebHost, type WebHost } from './host';
import {
  ERROR_NAMES,
  namedError,
  type CallMessage,
  type EngineLimits,
  type InitMessage,
  type WorkerMethod,
  type WorkerMethods,
  type WorkerToMain,
} from './protocol';

/** Where the document came from after an engine restart. */
export type RestoreSource =
  /** The last document the UI read with `design()` (nothing or almost nothing lost). */
  | 'live'
  /** This tab's last autosave (used when the live document crashed the engine again). */
  | 'autosave';

/** Reported by `onRestart` after the engine crashed and was restarted. */
export interface RestartInfo {
  /** `source !== null`. */
  restored: boolean;
  /** null: nothing could be restored, the engine starts with an empty design. */
  source: RestoreSource | null;
  /** RFC 3339 time of the restored state; null when nothing was restored. */
  savedAt: string | null;
  /** Crashes within the last minute (1 = first). Repeated crashes fall back to older states. */
  crashes: number;
  /** The crash (`EngineCrashedError`, message includes the Rust panic). */
  error: Error;
}

export interface WasmEngineOptions {
  /** Platform services (default: `createWebHost()`). */
  host?: HostApi;
  /** Override feature flags / limits (e.g. `{ maxStitches: null }` for tests). */
  features?: Partial<Features>;
  /** Create the worker (default: the bundled module worker). */
  createWorker?: () => Worker;
  /**
   * Called after the engine crashed, was restarted and the document restored. History is gone
   * and the revision restarts, so the UI must reload its document state (apps/web remounts
   * KasnakApp) and should tell the user.
   */
  onRestart?: (info: RestartInfo) => void;
}

interface Pending {
  resolve(value: unknown): void;
  reject(reason: Error): void;
}

type Restored = Pick<RestartInfo, 'source' | 'savedAt'>;

/** Crashes closer together than this escalate to an older restore source. */
const CRASH_WINDOW_MS = 60_000;

function defaultWorker(): Worker {
  return new Worker(new URL('./worker.ts', import.meta.url), { type: 'module', name: 'kasnak-engine' });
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
    /** Restore the document; `level` 0 = newest source, higher = older/safer after repeated crashes. */
    private readonly recover: (call: EngineWorker['post'], level: number) => Promise<Restored>,
    private readonly onRestart?: (info: RestartInfo) => void,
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
   * Terminate the crashed worker, start a new one and restore the document. Crashes within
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
      let restored: Restored = { source: null, savedAt: null };
      try {
        await this.start();
        restored = await this.recover(this.post.bind(this), crashes - 1);
      } catch {
        restored = { source: null, savedAt: null };
      }
      // A newer crash (e.g. during the restore) supersedes this restart and reports itself.
      if (gen !== this.restartGen) return;
      this.onRestart?.({ ...restored, restored: restored.source !== null, crashes, error: cause });
    })();
  }

  /** Post a call immediately (no gate). */
  post<M extends WorkerMethod>(method: M, args: WorkerMethods[M]['args']): Promise<WorkerMethods[M]['result']> {
    const worker = this.worker;
    if (!worker) return Promise.reject(namedError(ERROR_NAMES.crashed, 'The engine is restarting.'));
    const id = this.nextId++;
    return new Promise((resolve, reject) => {
      this.pending.set(id, { resolve: resolve as (v: unknown) => void, reject });
      const msg: CallMessage<M> = { id, method, args };
      worker.postMessage(msg);
    });
  }

  /** Call an engine method (in order, after startup/recovery). */
  call<M extends WorkerMethod>(method: M, ...args: WorkerMethods[M]['args']): Promise<WorkerMethods[M]['result']> {
    const run = () => this.post(method, args);
    return this.gate.then(run, run);
  }

  terminate(): void {
    this.worker?.terminate();
    this.worker = null;
    this.failAll(namedError('EngineClosedError', 'The engine was closed.'));
  }
}

/** EngineApi of the web edition, plus `dispose()` and the engine version. */
export interface WasmEngineApi extends EngineApi {
  readonly platform: 'web';
  readonly host: HostApi;
  /** Kasnak version of the wasm engine. */
  readonly version: string;
  /** Terminate the worker. */
  dispose(): void;
  /**
   * Testing only: make the engine panic. The call rejects with `EngineCrashedError`, the worker
   * restarts and the document is restored (`onRestart` reports the outcome).
   */
  debugCrash(): Promise<void>;
}

/**
 * Start the Kasnak engine (WebAssembly in a module Web Worker) and return the web EngineApi.
 * Rejects if the worker or the wasm module cannot be loaded.
 */
export async function createWasmEngine(options: WasmEngineOptions = {}): Promise<WasmEngineApi> {
  const host = options.host ?? createWebHost();
  const features: Features = { ...WEB_FEATURES, ...options.features };

  // The last document the UI read: the first choice when restoring after a crash (the UI reads
  // design() after every change, so this loses nothing or almost nothing). Same object the UI
  // holds, so it costs no extra memory.
  let live: { design: Design; at: number } | null = null;

  /** level 0: live document → level 1: this tab's autosave → level ≥ 2: empty design. */
  const recover = async (post: EngineWorker['post'], level: number): Promise<Restored> => {
    if (level === 0 && live) {
      try {
        await post('loadDesign', [live.design]);
        return { source: 'live', savedAt: new Date(live.at).toISOString() };
      } catch {
        // fall back to the autosave
      }
    }
    if (level <= 1) {
      const snapshot = await (host as Partial<WebHost>).currentAutosave?.();
      if (snapshot) {
        const name = /\.kas$/i.test(snapshot.name) ? snapshot.name : `${snapshot.name || 'recovered'}.kas`;
        await post('openFile', [name, snapshot.bytes]);
        return { source: 'autosave', savedAt: snapshot.savedAt };
      }
    }
    return { source: null, savedAt: null };
  };

  const onRestart = (info: RestartInfo): void => {
    // Keep the autosave in step with a restored live document, so a reload offers this state
    // rather than an older one. Runs through the normal call path: if the document crashes the
    // engine again, the next restart escalates to the (untouched) older autosave.
    if (info.source === 'live' && live) {
      const name = live.design.meta.name || 'Untitled';
      void api
        .saveKas()
        .then((kas) => host.autosave(name, kas))
        .catch(() => undefined);
    }
    options.onRestart?.(info);
  };

  const rpc = new EngineWorker(
    options.createWorker ?? defaultWorker,
    { maxStitches: features.maxStitches, maxObjects: features.maxObjects },
    recover,
    onRestart,
  );
  await rpc.start();

  // Static catalogs: ask once.
  const once = <T>(f: () => Promise<T>): (() => Promise<T>) => {
    let p: Promise<T> | null = null;
    return () => {
      p ??= f().catch((e: unknown) => {
        p = null;
        throw e;
      });
      return p;
    };
  };
  const machines = once<MachineProfile[]>(() => rpc.call('machines'));
  const fabrics = once<FabricProfile[]>(() => rpc.call('fabrics'));
  const threadCharts = once<ThreadChart[]>(() => rpc.call('threadCharts'));
  const fonts = once<FontList>(() =>
    rpc.call('fonts').then((f) => (features.systemFonts ? f : { builtin: f.builtin, system: [] })),
  );

  const api: WasmEngineApi = {
    platform: 'web',
    features,
    host,
    ai: null,
    version: rpc.version,
    dispose: () => rpc.terminate(),
    debugCrash: () => rpc.call('debugPanic'),

    state: () => rpc.call('state'),
    design: () =>
      rpc.call('design').then((design) => {
        live = { design, at: Date.now() };
        return design;
      }),
    newDesign: () => rpc.call('newDesign'),
    apply: (command: Command) => rpc.call('apply', command),
    undo: () => rpc.call('undo'),
    redo: () => rpc.call('redo'),
    autoSequence: () => rpc.call('autoSequence'),

    pattern: () => rpc.call('pattern'),
    previewPattern: (command: Command) => rpc.call('previewPattern', command),
    objectStitches: (id: ObjectId) => rpc.call('objectStitches', id),
    objectOutlines: (id: ObjectId) => rpc.call('objectOutlines', id),
    objectBounds: () => rpc.call('objectBounds'),
    hitTest: (point: Point, tolerance: number) => rpc.call('hitTest', point.x, point.y, tolerance),
    objectsInRect: (rect: Rect) => rpc.call('objectsInRect', rect.min.x, rect.min.y, rect.max.x, rect.max.y),
    stats: () => rpc.call('stats'),
    validate: () => rpc.call('validate'),

    machines,
    fabrics,
    threadCharts,
    fonts,

    openFile: (fileName: string, bytes: Uint8Array) => rpc.call('openFile', fileName, bytes),
    saveKas: () => rpc.call('saveKas'),
    exportMachine: (format: Format) => rpc.call('exportMachine', format),
    renderPng: (options: Partial<RenderOptions>) => rpc.call('renderPng', options ?? {}),
    importSvg: (svg: string, options: Partial<SvgImportOptions>) => rpc.call('importSvg', svg, options ?? {}),
    autoDigitize: () =>
      Promise.reject(
        namedError(
          ERROR_NAMES.unsupported,
          'Auto-digitizing is not available in Kasnak Web. Get the free Kasnak desktop app to use it.',
        ),
      ),
  };
  return api;
}
