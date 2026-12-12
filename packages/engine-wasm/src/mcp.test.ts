// WebMCP adapter: fake model contexts (current draft with AbortSignal, Chrome preview / MCP-B
// style with unregister(), and the older provideContext API) driven through createWasmEngine
// with a fake engine worker.
import { describe, expect, it } from 'vitest';
import type { DocumentChangedEvent, HostApi } from '@kasnak/engine-api';
import { createWasmEngine } from './client';
import { GUIDE_TOOL, MCP_ENABLED_SETTING, toolResultContent, type ModelContextLike, type WebMcpTool } from './mcp';
import type { MainToWorker, ToolDef, WorkerToMain } from './protocol';

const DEFS: ToolDef[] = [
  {
    name: 'get_design',
    title: 'Get design',
    description: 'Describe the design.',
    input_schema: { type: 'object', properties: {} },
    read_only: true,
    destructive: false,
  },
  {
    name: 'add_shape',
    title: 'Add shape',
    description: 'Add a shape.',
    input_schema: { type: 'object', properties: { kind: { type: 'string' } }, required: ['kind'] },
    read_only: false,
    destructive: false,
  },
  {
    name: 'undo',
    title: 'Undo',
    description: 'Undo the last change.',
    input_schema: { type: 'object', properties: {} },
    read_only: false,
    destructive: true,
  },
  {
    name: 'render_preview',
    title: 'Render preview',
    description: 'Render a PNG.',
    input_schema: { type: 'object', properties: {} },
    read_only: true,
    destructive: false,
  },
];

/** Fake worker implementing the tool methods of the protocol. */
class ToolWorker {
  static calls: { doc: string; method: string; args: unknown[] }[] = [];
  private listeners: ((e: { data: WorkerToMain }) => void)[] = [];
  private revision = 1;
  addEventListener(type: string, l: (e: { data: WorkerToMain }) => void) {
    if (type === 'message') this.listeners.push(l);
  }
  terminate() {}
  private emit(data: WorkerToMain) {
    for (const l of this.listeners) l({ data });
  }
  postMessage(msg: MainToWorker) {
    queueMicrotask(() => {
      if ('type' in msg) return this.emit({ type: 'ready', version: 'test' });
      const { id, doc, method, args } = msg;
      ToolWorker.calls.push({ doc, method, args: args as unknown[] });
      const ok = (result: unknown) => this.emit({ id, ok: true, result });
      if (method === 'toolDefinitions') return ok(DEFS);
      if (method === 'toolInstructions') return ok('Kasnak guide text');
      if (method === 'state') return ok({ revision: this.revision, canUndo: false, canRedo: false, undoLabel: null, redoLabel: null });
      if (method === 'callTool') {
        const [name, toolArgs] = args as [string, Record<string, unknown>];
        if (name === 'add_shape') {
          if (toolArgs.kind !== 'circle') {
            return this.emit({ id, ok: false, error: { name: 'InvalidInputError', message: 'invalid input: kind must be "circle"', fatal: false } });
          }
          this.revision += 1;
          return ok({ text: 'Added circle', changes: ['+ Circle 1'], changed: true, label: 'Add shape', revision: this.revision });
        }
        if (name === 'undo') {
          this.revision += 1; // history move: no command, but the revision changes
          return ok({ text: 'Undone', changes: [], changed: true, label: 'Undo', revision: this.revision });
        }
        if (name === 'render_preview') {
          return ok({ text: 'Preview', image_png_base64: 'iVBORw0K', changes: [], changed: false, label: null, revision: this.revision });
        }
        return ok({ text: '{"objects":0}', changes: [], changed: false, label: null, revision: this.revision });
      }
      ok(null);
    });
  }
}

function memoryHost(initial: Record<string, unknown> = {}) {
  const settings = new Map<string, unknown>(Object.entries(initial));
  return {
    settings,
    async loadSetting<T>(key: string) {
      return (settings.has(key) ? settings.get(key) : null) as T | null;
    },
    async saveSetting<T>(key: string, value: T) {
      settings.set(key, value);
    },
  } as unknown as HostApi & { settings: Map<string, unknown> };
}

/** Current draft: registerTool(tool, { signal }) → Promise<void>, removal by aborting. */
function draftContext() {
  const tools = new Map<string, WebMcpTool>();
  const mc: ModelContextLike = {
    async registerTool(tool: WebMcpTool, options?: { signal?: AbortSignal }) {
      if (tools.has(tool.name)) throw new DOMException('duplicate', 'InvalidStateError');
      tools.set(tool.name, tool);
      options?.signal?.addEventListener('abort', () => tools.delete(tool.name));
    },
  };
  return { mc, tools };
}

/** Chrome preview / MCP-B style: registerTool returns { unregister() } and ignores signals. */
function handleContext() {
  const tools = new Map<string, WebMcpTool>();
  const mc: ModelContextLike = {
    registerTool(tool: WebMcpTool) {
      tools.set(tool.name, tool);
      return { unregister: () => tools.delete(tool.name) };
    },
  };
  return { mc, tools };
}

/** Older drafts: provideContext({ tools }) / clearContext(). */
function provideContext() {
  let tools: WebMcpTool[] = [];
  const mc: ModelContextLike = {
    provideContext(ctx: { tools: WebMcpTool[] }) {
      tools = ctx.tools;
    },
    clearContext() {
      tools = [];
    },
  };
  return { mc, tools: () => tools };
}

const start = (host: HostApi, mc: ModelContextLike | null) =>
  createWasmEngine({ host, createWorker: () => new ToolWorker() as unknown as Worker, modelContext: () => mc });

describe('WebMCP', () => {
  it('is off by default and reports availability', async () => {
    const engine = await start(memoryHost(), null);
    const s = await engine.mcp.status();
    expect(s).toMatchObject({ transport: 'webmcp', enabled: false, available: false, url: null, token: null, activity: [] });
    // turning it on without browser support keeps the choice but registers nothing
    const host = memoryHost();
    const e2 = await start(host, null);
    expect(await e2.mcp.setEnabled(true)).toMatchObject({ enabled: false, available: false });
    expect(host.settings.get(MCP_ENABLED_SETTING)).toBe(true);
    engine.dispose();
    e2.dispose();
  });

  it('registers every tool, executes through the worker, fires events, unregisters', async () => {
    const { mc, tools } = draftContext();
    const host = memoryHost();
    const engine = await start(host, mc);
    const events: DocumentChangedEvent[] = [];
    engine.onDocumentChanged((e) => events.push(e));

    const s = await engine.mcp.setEnabled(true);
    expect(s).toMatchObject({ enabled: true, available: true });
    expect(host.settings.get(MCP_ENABLED_SETTING)).toBe(true);
    expect([...tools.keys()].sort()).toEqual([GUIDE_TOOL, 'add_shape', 'get_design', 'render_preview', 'undo'].sort());
    const add = tools.get('add_shape')!;
    expect(add.inputSchema).toEqual(DEFS[1].input_schema);
    expect(add.annotations).toEqual({ readOnlyHint: false, destructiveHint: false });
    expect(tools.get('get_design')!.annotations?.readOnlyHint).toBe(true);

    // the guide tool returns kasnak-tools' instructions
    expect(await tools.get(GUIDE_TOOL)!.execute({})).toEqual({ content: [{ type: 'text', text: 'Kasnak guide text' }] });

    // a mutating call: worker callTool with the args, MCP content, document event, activity
    const r = await add.execute({ kind: 'circle' });
    expect(r).toEqual({ content: [{ type: 'text', text: 'Added circle\n\nChanges:\n- + Circle 1' }] });
    const call = ToolWorker.calls.filter((c) => c.method === 'callTool').at(-1)!;
    expect(call.args).toEqual(['add_shape', { kind: 'circle' }, [], { vision: true }]);
    expect(events).toEqual([{ revision: 2, source: 'mcp', label: 'Add shape' }]);

    // read-only call: no event; image content for PNGs; JSON-string input tolerated
    const png = await tools.get('render_preview')!.execute('{}');
    expect(png.content[1]).toEqual({ type: 'image', data: 'iVBORw0K', mimeType: 'image/png' });
    expect(events).toHaveLength(1);

    // invalid arguments come back as isError content (not a rejected promise)
    const bad = await add.execute({ kind: 'square' });
    expect(bad.isError).toBe(true);
    expect(bad.content[0]).toMatchObject({ type: 'text', text: expect.stringContaining('kind must be "circle"') });
    expect(events).toHaveLength(1);

    const st = await engine.mcp.status();
    expect(st.activity.map((a) => [a.tool, a.ok, a.change])).toEqual([
      ['add_shape', false, null],
      ['render_preview', true, null],
      ['add_shape', true, 'Add shape'],
    ]);

    // undo: no command, but the revision moved → document event with the tool title
    await tools.get('undo')!.execute({});
    expect(events.at(-1)).toEqual({ revision: 3, source: 'mcp', label: 'Undo' });

    // off: unregistered via the abort signal, choice saved, stale callers get an error
    expect(await engine.mcp.setEnabled(false)).toMatchObject({ enabled: false });
    expect(tools.size).toBe(0);
    expect(host.settings.get(MCP_ENABLED_SETTING)).toBe(false);
    expect((await add.execute({ kind: 'circle' })).isError).toBe(true);
    expect(await engine.mcp.regenerateToken()).toMatchObject({ token: null });
    engine.dispose();
  });

  it('a terse call gets only its own answer, without the change lines', () => {
    const out = { text: '{"ok":true}', changes: ['+ Circle 1'], changed: true, label: 'Add shape', revision: 2 };
    expect(toolResultContent(out).content[0]).toMatchObject({ text: expect.stringContaining('Changes:') });
    expect(toolResultContent(out, true)).toEqual({ content: [{ type: 'text', text: '{"ok":true}' }] });
  });

  it('restores the saved choice at startup and works with unregister() handles', async () => {
    const { mc, tools } = handleContext();
    const engine = await start(memoryHost({ [MCP_ENABLED_SETTING]: true }), mc);
    expect(await engine.mcp.status()).toMatchObject({ enabled: true });
    expect(tools.size).toBe(DEFS.length + 1);
    // enabling twice does not register twice
    await engine.mcp.setEnabled(true);
    expect(tools.size).toBe(DEFS.length + 1);
    await engine.dispose(); // unregisters, keeps the saved choice
    await new Promise((r) => setTimeout(r, 0));
    expect(tools.size).toBe(0);
  });

  it('acts on the active document (tabs)', async () => {
    const { mc, tools } = draftContext();
    const a = await start(memoryHost(), mc);
    const b = await a.createDocument();
    const seen: string[] = [];
    a.onDocumentChanged(() => seen.push('a'));
    b.onDocumentChanged(() => seen.push('b'));
    await a.mcp.setEnabled(true);

    await tools.get('add_shape')!.execute({ kind: 'circle' }); // no tab activated yet: the first
    expect(ToolWorker.calls.filter((c) => c.method === 'callTool').at(-1)!.doc).toBe(a.documentId);
    await b.activate();
    await b.setSelection(['obj-1', 'obj-2']);
    await a.setSelection(['other']);
    await tools.get('add_shape')!.execute({ kind: 'circle' });
    const last = ToolWorker.calls.filter((c) => c.method === 'callTool').at(-1)!;
    expect(last.doc).toBe(b.documentId);
    // the active document's UI selection is passed to kasnak-tools as `selection`
    expect(last.args[2]).toEqual(['obj-1', 'obj-2']);
    expect(seen).toEqual(['a', 'b']);
    // closing the active tab falls back to the first one
    await b.closeDocument();
    await tools.get('get_design')!.execute({});
    expect(ToolWorker.calls.filter((c) => c.method === 'callTool').at(-1)!.doc).toBe(a.documentId);
    await a.dispose();
  });

  it('supports the older provideContext / clearContext API', async () => {
    const { mc, tools } = provideContext();
    const engine = await start(memoryHost(), mc);
    await engine.mcp.setEnabled(true);
    expect(tools().map((t) => t.name)).toContain('add_shape');
    await engine.mcp.setEnabled(false);
    expect(tools()).toEqual([]);
    engine.dispose();
  });
});
