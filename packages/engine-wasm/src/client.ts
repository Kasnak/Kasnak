// Main-thread side: `createWasmEngine()` starts the engine worker and exposes it as EngineApi.

import type {
  Command,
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

export interface WasmEngineOptions {
  /** Platform services (default: `createWebHost()`). */
  host?: HostApi;
  /** Override feature flags / limits (e.g. `{ maxStitches: null }` for tests). */
  features?: Partial<Features>;
  /** Create the worker (default: the bundled module worker). */
  createWorker?: () => Worker;
  /** Called after the engine crashed and was restarted (the UI should reload its state). */
  onRestart?: (info: { restored: boolean; error: Error }) => void;
}

interface Pending {
  resolve(value: unknown): void;
  reject(reason: Error): void;
}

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
  private recovering = false;
  version = '';

  constructor(
    private readonly create: () => Worker,
    private readonly limits: EngineLimits,
    private readonly recover: (call: EngineWorker['post']) => Promise<boolean>,
    private readonly onRestart?: WasmEngineOptions['onRestart'],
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

  /** Terminate the crashed worker, start a new one and try to restore the document. */
  private restart(cause: Error): void {
    this.failAll(namedError(ERROR_NAMES.crashed, cause.message));
    this.worker?.terminate();
    this.worker = null;
    const skipRestore = this.recovering; // crashed while restoring: start empty
    this.recovering = true;
    this.gate = (async () => {
      let restored = false;
      try {
        await this.start();
        if (!skipRestore) restored = await this.recover(this.post.bind(this));
      } catch {
        restored = false;
      } finally {
        this.recovering = false;
      }
      this.onRestart?.({ restored, error: cause });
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
   * restarts and this tab's last autosave is reloaded (`onRestart` reports the outcome).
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

  const recover = async (post: EngineWorker['post']): Promise<boolean> => {
    const snapshot = await (host as Partial<WebHost>).currentAutosave?.();
    if (!snapshot) return false;
    const name = /\.kas$/i.test(snapshot.name) ? snapshot.name : `${snapshot.name || 'recovered'}.kas`;
    await post('openFile', [name, snapshot.bytes]);
    return true;
  };

  const rpc = new EngineWorker(
    options.createWorker ?? defaultWorker,
    { maxStitches: features.maxStitches, maxObjects: features.maxObjects },
    recover,
    options.onRestart,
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
    design: () => rpc.call('design'),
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
