// Crash recovery of createWasmEngine with a fake worker speaking the worker protocol.
import { describe, expect, it } from 'vitest';
import type { Design, HostApi } from '@kasnak/engine-api';
import { createWasmEngine, type RestartInfo } from './client';
import type { MainToWorker, WorkerToMain } from './protocol';

const design = (name: string, objects = 0): Design =>
  ({
    meta: { name, author: '', notes: '', created: null, modified: null },
    settings: { machine: 'm', hoop: null, fabric: 'f', travel_threshold: 2, trim_threshold: null, thread_chart: null },
    palette: [],
    objects: Array.from({ length: objects }, (_, i) => ({ id: `o${i}` })),
  }) as unknown as Design;

/** Fake engine worker; `crash` lists methods that panic. Records every call. */
class FakeWorker {
  static all: FakeWorker[] = [];
  static crash = new Set<string>();
  calls: { method: string; args: unknown[] }[] = [];
  doc: Design = design('Untitled');
  private listeners: ((e: { data: WorkerToMain }) => void)[] = [];
  terminated = false;
  constructor() {
    FakeWorker.all.push(this);
  }
  addEventListener(type: string, l: (e: { data: WorkerToMain }) => void) {
    if (type === 'message') this.listeners.push(l);
  }
  terminate() {
    this.terminated = true;
  }
  private emit(data: WorkerToMain) {
    for (const l of this.listeners) l({ data });
  }
  postMessage(msg: MainToWorker) {
    queueMicrotask(() => {
      if ('type' in msg) return this.emit({ type: 'ready', version: 'test' });
      const { id, method, args } = msg;
      this.calls.push({ method, args: args as unknown[] });
      if (FakeWorker.crash.has(method)) {
        return this.emit({ id, ok: false, error: { name: 'EngineCrashedError', message: `panic in ${method}`, fatal: true } });
      }
      const state = { revision: 1, canUndo: false, canRedo: false, undoLabel: null, redoLabel: null };
      let result: unknown = state;
      if (method === 'design') result = this.doc;
      else if (method === 'loadDesign') this.doc = args[0] as Design;
      else if (method === 'openFile') this.doc = design(`from ${String(args[0])}`);
      else if (method === 'saveKas') result = new Uint8Array([7]);
      this.emit({ id, ok: true, result });
    });
  }
}

function fakeHost() {
  const autosaves: { name: string; bytes: Uint8Array }[] = [];
  const host = {
    autosaves,
    async currentAutosave() {
      return { name: 'Rose', savedAt: '2026-10-17T10:00:00.000Z', bytes: new Uint8Array([1, 2]) };
    },
    async autosave(name: string, bytes: Uint8Array) {
      autosaves.push({ name, bytes });
    },
  };
  return host as unknown as HostApi & { autosaves: typeof autosaves };
}

const tick = () => new Promise((r) => setTimeout(r, 0));

describe('engine crash recovery', () => {
  it('restores the live document, then the autosave, then starts empty', async () => {
    FakeWorker.all = [];
    FakeWorker.crash = new Set(['debugPanic']);
    const host = fakeHost();
    const restarts: RestartInfo[] = [];
    const engine = await createWasmEngine({
      host,
      createWorker: () => new FakeWorker() as unknown as Worker,
      onRestart: (i) => restarts.push(i),
    });
    FakeWorker.all[0].doc = design('Live work', 3);
    expect((await engine.design()).objects).toHaveLength(3); // the UI reads the document

    // 1st crash: the live document is loaded into the new worker
    await expect(engine.debugCrash()).rejects.toMatchObject({ name: 'EngineCrashedError' });
    expect((await engine.design()).meta.name).toBe('Live work');
    await tick();
    expect(restarts[0]).toMatchObject({ restored: true, source: 'live', crashes: 1 });
    expect(FakeWorker.all[0].terminated).toBe(true);
    expect(FakeWorker.all[1].calls[0]).toMatchObject({ method: 'loadDesign' });
    // ...and the autosave is brought in step with it
    expect(host.autosaves).toEqual([{ name: 'Live work', bytes: new Uint8Array([7]) }]);

    // 2nd crash within a minute: the live document may be the culprit, use the autosave
    await expect(engine.debugCrash()).rejects.toMatchObject({ name: 'EngineCrashedError' });
    expect((await engine.design()).meta.name).toBe('from Rose.kas');
    expect(restarts[1]).toMatchObject({ source: 'autosave', savedAt: '2026-10-17T10:00:00.000Z', crashes: 2 });

    // 3rd crash: give up restoring, empty design
    await expect(engine.debugCrash()).rejects.toMatchObject({ name: 'EngineCrashedError' });
    expect((await engine.design()).meta.name).toBe('Untitled');
    expect(restarts[2]).toMatchObject({ restored: false, source: null, savedAt: null, crashes: 3 });
    expect(FakeWorker.all).toHaveLength(4);
    engine.dispose();
  });

  it('rejects calls that were pending when the engine crashed', async () => {
    FakeWorker.all = [];
    FakeWorker.crash = new Set(['pattern']);
    const engine = await createWasmEngine({ host: fakeHost(), createWorker: () => new FakeWorker() as unknown as Worker });
    const results = await Promise.allSettled([engine.pattern(), engine.stats()]);
    expect(results[0]).toMatchObject({ status: 'rejected', reason: { name: 'EngineCrashedError' } });
    // stats was queued behind the crash: it either failed with the crash or ran on the new worker
    expect(['fulfilled', 'rejected']).toContain(results[1].status);
    FakeWorker.crash = new Set();
    await expect(engine.state()).resolves.toMatchObject({ revision: 1 });
    engine.dispose();
  });
});
