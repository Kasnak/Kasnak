// createWasmEngine with a fake worker speaking the worker protocol: documents (tabs, D-39) and
// crash recovery.
import { describe, expect, it } from 'vitest';
import type { Design, DocumentChangedEvent, HostApi, Path } from '@kasnak/engine-api';
import { createWasmEngine, type RestartInfo } from './client';
import type { MainToWorker, WorkerToMain } from './protocol';

const design = (name: string, objects = 0): Design =>
  ({
    meta: { name, author: '', notes: '', created: null, modified: null },
    settings: { machine: 'm', hoop: null, fabric: 'f', travel_threshold: 2, trim_threshold: null, thread_chart: null },
    palette: [],
    objects: Array.from({ length: objects }, (_, i) => ({ id: `o${i}` })),
  }) as unknown as Design;

/** Fake engine worker: one design per document; `crash` lists methods that panic. */
class FakeWorker {
  static all: FakeWorker[] = [];
  static crash = new Set<string>();
  /** Methods that fail with [name, message] (non-fatal). */
  static errors = new Map<string, [string, string]>();
  calls: { doc: string; method: string; args: unknown[] }[] = [];
  docs = new Map<string, Design>();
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
      const { id, doc, method, args } = msg;
      this.calls.push({ doc, method, args: args as unknown[] });
      const fail = (name: string, message: string, fatal = false) =>
        this.emit({ id, ok: false, error: { name, message, fatal } });
      if (FakeWorker.crash.has(method)) return fail('EngineCrashedError', `panic in ${method}`, true);
      const error = FakeWorker.errors.get(method);
      if (error) return fail(error[0], error[1]);
      if (method === 'createDoc') {
        if (this.docs.has(doc)) return fail('InvalidInputError', 'exists');
        this.docs.set(doc, design('Untitled'));
        return this.emit({ id, ok: true, result: undefined });
      }
      if (method === 'closeDoc') {
        this.docs.delete(doc);
        return this.emit({ id, ok: true, result: undefined });
      }
      if (!this.docs.has(doc)) return fail('InvalidInputError', `unknown document ${doc}`);
      const state = { revision: 1, canUndo: false, canRedo: false, undoLabel: null, redoLabel: null };
      let result: unknown = state;
      if (method === 'design') result = this.docs.get(doc);
      else if (method === 'loadDesign') this.docs.set(doc, args[0] as Design);
      else if (method === 'openFile') this.docs.set(doc, design(`from ${String(args[0])}`));
      else if (method === 'saveKas') result = new Uint8Array([7]);
      else if (method === 'report' || method === 'exportVector' || method === 'exportMachine') result = new Uint8Array([1, 2]);
      else if (method === 'lastImportReport') result = null;
      else if (method.startsWith('geometry')) result = JSON.stringify({ method, args });
      else if (method === 'densityGrid') result = { origin: { x: 0, y: 0 }, cell: args[0], cols: 1, rows: 1, layers: new Uint8Array([2]) };
      this.emit({ id, ok: true, result });
    });
  }
}

function fakeHost() {
  const autosaves: { name: string; bytes: Uint8Array; docKey?: string }[] = [];
  const host = {
    autosaves,
    async currentAutosave(docKey?: string) {
      if (docKey) return null; // only the legacy autosave exists in this fake
      return { name: 'Rose', savedAt: '2026-10-17T10:00:00.000Z', bytes: new Uint8Array([1, 2]) };
    },
    async autosave(name: string, bytes: Uint8Array, docKey?: string) {
      autosaves.push({ name, bytes, docKey });
    },
    async loadSetting() {
      return null;
    },
    async saveSetting() {},
  };
  return host as unknown as HostApi & { autosaves: typeof autosaves };
}

const tick = () => new Promise((r) => setTimeout(r, 0));
const start = (onRestart?: (i: RestartInfo) => void, host = fakeHost()) =>
  createWasmEngine({ host, createWorker: () => new FakeWorker() as unknown as Worker, onRestart });

describe('documents (tabs)', () => {
  it('gives every document its own engine and closes all but the last', async () => {
    FakeWorker.all = [];
    FakeWorker.crash = new Set();
    const a = await start();
    const b = await a.createDocument();
    expect(a.documentId).not.toBe(b.documentId);
    expect(b.mcp).toBe(a.mcp);
    expect(b.host).toBe(a.host);
    const w = FakeWorker.all[0];
    w.docs.set(a.documentId, design('A', 1));
    w.docs.set(b.documentId, design('B', 2));
    expect((await a.design()).meta.name).toBe('A');
    expect((await b.design()).meta.name).toBe('B');
    expect(w.calls.filter((c) => c.method === 'createDoc').map((c) => c.doc)).toEqual([a.documentId, b.documentId]);

    // listDocuments: active first, then opening order; a document becomes a tab when activated
    await b.activate();
    await a.activate();
    const c = await a.createDocument();
    expect((await a.listDocuments()).map((d) => d.documentId)).toEqual([a.documentId, b.documentId]);
    await c.activate();
    expect((await b.listDocuments()).map((d) => d.documentId)).toEqual([c.documentId, a.documentId, b.documentId]);
    await c.closeDocument();
    expect((await a.listDocuments()).map((d) => d.documentId)).toEqual([a.documentId, b.documentId]);

    await b.closeDocument();
    expect(w.docs.has(b.documentId)).toBe(false);
    await expect(b.state()).rejects.toMatchObject({ name: 'InvalidInputError' });
    await expect(a.closeDocument()).rejects.toMatchObject({ name: 'InvalidInputError' });
    await a.dispose();
    expect(w.terminated).toBe(true);
  });
});

describe('engine crash recovery', () => {
  it('restores the live document, then the autosave, then starts empty', async () => {
    FakeWorker.all = [];
    FakeWorker.crash = new Set(['debugPanic']);
    const host = fakeHost();
    const restarts: RestartInfo[] = [];
    const engine = await start((i) => restarts.push(i), host);
    FakeWorker.all[0].docs.set(engine.documentId, design('Live work', 3));
    expect((await engine.design()).objects).toHaveLength(3); // the UI reads the document

    // 1st crash: the live document is loaded into a new engine for the same document id
    await expect(engine.debugCrash()).rejects.toMatchObject({ name: 'EngineCrashedError' });
    expect((await engine.design()).meta.name).toBe('Live work');
    await tick();
    expect(restarts[0]).toMatchObject({ documentId: engine.documentId, restored: true, source: 'live', crashes: 1 });
    expect(FakeWorker.all[0].terminated).toBe(true);
    expect(FakeWorker.all[1].calls.slice(0, 2).map((c) => c.method)).toEqual(['createDoc', 'loadDesign']);
    // ...and the document's autosave is brought in step with it
    expect(host.autosaves).toEqual([{ name: 'Live work', bytes: new Uint8Array([7]), docKey: engine.documentId }]);

    // 2nd crash within a minute: the live document may be the culprit, use the autosave
    await expect(engine.debugCrash()).rejects.toMatchObject({ name: 'EngineCrashedError' });
    expect((await engine.design()).meta.name).toBe('from Rose.kas');
    expect(restarts[1]).toMatchObject({ source: 'autosave', savedAt: '2026-10-17T10:00:00.000Z', crashes: 2 });

    // 3rd crash: give up restoring, empty design
    await expect(engine.debugCrash()).rejects.toMatchObject({ name: 'EngineCrashedError' });
    expect((await engine.design()).meta.name).toBe('Untitled');
    expect(restarts[2]).toMatchObject({ restored: false, source: null, savedAt: null, crashes: 3 });
    expect(FakeWorker.all).toHaveLength(4);
    await engine.dispose();
  });

  it('restores every open document and tells each one', async () => {
    FakeWorker.all = [];
    FakeWorker.crash = new Set(['debugPanic']);
    const restarts: RestartInfo[] = [];
    const a = await start((i) => restarts.push(i));
    const b = await a.createDocument();
    const w = FakeWorker.all[0];
    w.docs.set(a.documentId, design('A', 1));
    w.docs.set(b.documentId, design('B', 2));
    await a.design();
    await b.design();
    const events: [string, DocumentChangedEvent][] = [];
    a.onDocumentChanged((e) => events.push(['a', e]));
    b.onDocumentChanged((e) => events.push(['b', e]));

    await expect(b.debugCrash()).rejects.toMatchObject({ name: 'EngineCrashedError' });
    expect((await a.design()).meta.name).toBe('A');
    expect((await b.design()).meta.name).toBe('B');
    await tick();
    expect(restarts.map((r) => [r.documentId, r.source, r.uiNotified])).toEqual([
      [a.documentId, 'live', true],
      [b.documentId, 'live', true],
    ]);
    expect(events).toEqual([
      ['a', { revision: 1, source: 'engine-restart', label: 'live' }],
      ['b', { revision: 1, source: 'engine-restart', label: 'live' }],
    ]);
    await a.dispose();
  });

  it('rejects calls that were pending when the engine crashed', async () => {
    FakeWorker.all = [];
    FakeWorker.crash = new Set(['pattern']);
    const engine = await start();
    const results = await Promise.allSettled([engine.pattern(), engine.stats()]);
    expect(results[0]).toMatchObject({ status: 'rejected', reason: { name: 'EngineCrashedError' } });
    // stats was queued behind the crash: it either failed with the crash or ran on the new worker
    expect(['fulfilled', 'rejected']).toContain(results[1].status);
    FakeWorker.crash = new Set();
    await expect(engine.state()).resolves.toMatchObject({ revision: 1 });
    await engine.dispose();
  });
});

describe('waves K1 / K2 (D-46)', () => {
  const sq: Path = { subpaths: [{ closed: true, nodes: [{ p: { x: 0, y: 0 }, kind: 'corner' }] }] };

  it('routes geometry and densityGrid calls to the document engine', async () => {
    FakeWorker.all = [];
    FakeWorker.crash = new Set();
    const a = await start();
    const b = await a.createDocument();
    const g = b.geometry!;
    expect(g).toBeDefined();
    expect(a.previewColors).toBeUndefined(); // web lite: no image dialog (D-23)
    // The fake worker echoes { method, args } as JSON text; paths travel as JSON text.
    const echo = (r: unknown) => r as unknown as { method: string; args: unknown[] };
    const t = JSON.stringify;
    expect(echo(await g.outline(['x']))).toEqual({ method: 'geometryOutline', args: [['x']] });
    expect(echo(await g.boolean('xor', sq, sq))).toEqual({ method: 'geometryBoolean', args: ['xor', t(sq), t(sq)] });
    expect(echo(await g.offset(sq, 2))).toEqual({ method: 'geometryOffset', args: [t(sq), 2, null] });
    expect(echo(await g.offset(sq, -1, 'bevel'))).toEqual({ method: 'geometryOffset', args: [t(sq), -1, 'bevel'] });
    expect(echo(await g.simplify(sq, 0.2))).toEqual({ method: 'geometrySimplify', args: [t(sq), 0.2] });
    expect(echo(await g.breakApart(sq))).toEqual({ method: 'geometryBreakApart', args: [t(sq)] });
    expect(echo(await g.divide([sq], 0.3))).toEqual({ method: 'geometryDivide', args: [t([sq]), 0.3] });
    const line = [{ x: 0, y: 0 }, { x: 1, y: 1 }];
    expect(echo(await g.knife(sq, line, 0.1))).toEqual({ method: 'geometryKnife', args: [t(sq), t(line), 0.1] });
    for (const c of FakeWorker.all[0].calls.filter((c) => c.method !== 'geometryOutline' && c.method.startsWith('geometry'))) {
      expect(c.args.filter((x) => typeof x === 'object' && x !== null)).toEqual([]); // no object clones
    }
    const grid = await b.densityGrid!(0.5);
    expect(grid).toMatchObject({ cell: 0.5, cols: 1, rows: 1 });
    expect(Array.from(grid.layers)).toEqual([2]);
    const w = FakeWorker.all[0];
    expect(w.calls.filter((c) => c.method.startsWith('geometry') || c.method === 'densityGrid').every((c) => c.doc === b.documentId)).toBe(true);
    await a.dispose();
  });

  it('engine errors keep their name and English message', async () => {
    FakeWorker.all = [];
    FakeWorker.errors = new Map([['geometryOffset', ['InvalidInputError', 'invalid input: offset distance must be a finite number']]]);
    const a = await start();
    await expect(a.geometry!.offset(sq, Number.NaN)).rejects.toMatchObject({
      name: 'InvalidInputError',
      message: 'invalid input: offset distance must be a finite number',
    });
    FakeWorker.errors = new Map();
    await expect(a.state()).resolves.toMatchObject({ revision: 1 });
    await a.dispose();
  });

  it('keeps the web lite limits', async () => {
    FakeWorker.all = [];
    const a = await start();
    expect(a.features).toMatchObject({ maxStitches: 30_000, maxObjects: 50, advancedStitches: false, autoDigitize: false });
    await a.dispose();
  });
});

describe('wave K3 (D-49…D-53)', () => {
  it('routes the K3 calls; report images travel as bytes next to the request', async () => {
    FakeWorker.all = [];
    FakeWorker.crash = new Set();
    FakeWorker.errors = new Map();
    const a = await start();
    const w = FakeWorker.all[0];
    const last = () => w.calls[w.calls.length - 1];
    const logo = new Uint8Array([0x89, 0x50]);
    const mockup = new Uint8Array([0xff, 0xd8]);
    expect(Array.from(await a.report!({ kind: 'approval', colorway: 1, logo, mockup_png: mockup }))).toEqual([1, 2]);
    const [request, l, m] = last().args as [string, Uint8Array, Uint8Array];
    expect(last().method).toBe('report');
    expect(JSON.parse(request)).toEqual({ kind: 'approval', colorway: 1 });
    expect(Array.from(l)).toEqual([0x89, 0x50]);
    expect(Array.from(m)).toEqual([0xff, 0xd8]);
    await a.report!({ kind: 'worksheet' });
    expect(last().args.slice(1)).toEqual([null, null]);

    await a.openFile('a.dst', new Uint8Array([1]), { min_stitch: 0.4 });
    expect(last()).toMatchObject({ method: 'openFile', args: ['a.dst', new Uint8Array([1]), { min_stitch: 0.4 }] });
    await a.openFile('b.dst', new Uint8Array([1]));
    expect(last().args[2]).toBeNull();
    await a.exportMachine('tap', { colorway: 0 });
    expect(last()).toMatchObject({ method: 'exportMachine', args: ['tap', { colorway: 0 }] });
    await a.exportVector!({ format: 'dxf', content: 'applique_pieces', mirror: true });
    expect(last()).toMatchObject({ method: 'exportVector', args: [{ format: 'dxf', content: 'applique_pieces', mirror: true }] });
    await a.importVector!('art.pdf', new Uint8Array([0x25]), { center: true });
    expect(last()).toMatchObject({ method: 'importVector', args: ['art.pdf', new Uint8Array([0x25]), { center: true }] });
    expect(await a.lastImportReport!()).toBeNull();
    await a.parseThreadChart!('x.csv', new Uint8Array([1]));
    expect(last()).toMatchObject({ method: 'parseThreadChart', args: ['x.csv', new Uint8Array([1])] });
    await a.conversionTable!('a', 'b');
    expect(last()).toMatchObject({ method: 'conversionTable', args: ['a', 'b'] });
    await a.upgradeDefaults!();
    expect(last().method).toBe('upgradeDefaults');
    await a.reduceThreadStacks!(['a']);
    expect(last()).toMatchObject({ method: 'reduceThreadStacks', args: [['a']] });
    await a.dispose();
  });

  it('user charts are session-wide and come back after an engine restart', async () => {
    FakeWorker.all = [];
    FakeWorker.crash = new Set(['debugPanic']);
    const a = await start();
    const charts = [{ id: 'user-1', name: 'Mine', threads: [{ color: '#ff0000', name: 'Red' }] }];
    await a.setUserCharts!(charts);
    expect(FakeWorker.all[0].calls.at(-1)).toMatchObject({ method: 'setUserCharts', args: [charts] });
    await expect(a.debugCrash()).rejects.toMatchObject({ name: 'EngineCrashedError' });
    await a.state();
    const calls = FakeWorker.all[1].calls.map((c) => c.method);
    expect(calls.slice(0, 2)).toEqual(['createDoc', 'setUserCharts']);
    await a.dispose();
  });

  it('scratch documents (never activated) are not listed and never the WebMCP target by fallback', async () => {
    FakeWorker.all = [];
    FakeWorker.crash = new Set();
    const a = await start();
    const scratch = await a.createDocument();
    const tab = await a.createDocument();
    await tab.activate();
    expect((await a.listDocuments()).map((d) => d.documentId)).toEqual([tab.documentId, a.documentId]);
    await tab.closeDocument();
    // The active tab is gone: the first tab (not the earlier scratch document) is the target.
    expect((await a.listDocuments()).map((d) => d.documentId)).toEqual([a.documentId]);
    await scratch.closeDocument();
    await a.dispose();
  });
});

describe('waves K4 / K5 (D-54…D-61)', () => {
  it('routes every K4 / K5 call to its document with the right arguments', async () => {
    FakeWorker.all = [];
    FakeWorker.crash = new Set();
    FakeWorker.errors = new Map();
    const a = await start();
    const w = FakeWorker.all[0];
    const last = () => w.calls[w.calls.length - 1];
    const font = { source: 'builtin' as const, name: 'kasnak-sans' };
    await a.fontInfo!(font);
    expect(last()).toMatchObject({ method: 'fontInfo', args: [font], doc: a.documentId });
    await a.textToObjects!('t1');
    expect(last()).toMatchObject({ method: 'textToObjects', args: ['t1'] });
    await a.breakIntoColumns!('s1');
    expect(last()).toMatchObject({ method: 'breakIntoColumns', args: ['s1'] });
    await a.convertFont!('f.ttf', new Uint8Array([0, 1, 0, 0]));
    expect(last()).toMatchObject({ method: 'convertFont', args: ['f.ttf', new Uint8Array([0, 1, 0, 0])] });
    await a.exportRoster!('dst', { combined: true });
    expect(last()).toMatchObject({ method: 'exportRoster', args: ['dst', { combined: true }] });
    await a.hoopingPlan!();
    expect(last()).toMatchObject({ method: 'hoopingPlan', args: [null] });
    await a.hoopingPlan!({ settings: { overlap: 2, prefer_edges: true, registration_marks: false, baste_each: false } });
    expect(last().args[0]).toMatchObject({ settings: { overlap: 2 } });
    await a.hoopingPattern!(1);
    expect(last()).toMatchObject({ method: 'hoopingPattern', args: [1] });
    await a.topPattern!();
    expect(last()).toMatchObject({ method: 'topPattern', args: [null] });
    await a.glyphLayout!('t1');
    expect(last()).toMatchObject({ method: 'glyphLayout', args: ['t1'] });
    await a.exportHoopings!('pes');
    expect(last()).toMatchObject({ method: 'exportHoopings', args: ['pes', null] });
    await a.splitObjectAt!('o1', { x: 3, y: 4 });
    expect(last()).toMatchObject({ method: 'splitObjectAt', args: ['o1', 3, 4] });
    await a.batchApplique!(['a', 'b']);
    expect(last()).toMatchObject({ method: 'batchApplique', args: [['a', 'b']] });
    await a.motifFromObject!('r1');
    expect(last()).toMatchObject({ method: 'motifFromObject', args: ['r1'] });
    // wave Z (D-66)
    await a.simplifyDesign!({ threads: 3, unite: 'same_type' });
    expect(last()).toMatchObject({ method: 'simplifyDesign', args: [{ threads: 3, unite: 'same_type' }] });
    await a.convertStitches!(['o1']);
    expect(last()).toMatchObject({ method: 'convertStitches', args: [['o1']] });
    await a.makeSwatches!('o1', { param: 'angle', from: 0, to: 90, steps: 3 });
    expect(last()).toMatchObject({ method: 'makeSwatches', args: ['o1', { param: 'angle', from: 0, to: 90, steps: 3 }] });
    await a.measure!();
    expect(last()).toMatchObject({ method: 'measure', args: [] });
    await a.cuts!();
    expect(last()).toMatchObject({ method: 'cuts', args: [] });
    // Built-in motifs are asked once per session.
    await a.builtinMotifs!();
    const b = await a.createDocument();
    await b.builtinMotifs!();
    expect(w.calls.filter((c) => c.method === 'builtinMotifs')).toHaveLength(1);
    await a.dispose();
  });
});
