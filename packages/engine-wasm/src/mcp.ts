// WebMCP (PLAN.md D-32): offer the Kasnak agent tools (kasnak-tools) to AI agents in the
// browser through the page's model context. Off by default; the choice is a persisted setting.
//
// API shapes supported (the standard is still moving; all feature-detected):
//   - current draft:  document.modelContext.registerTool(tool, { signal })  → Promise<void>;
//                     unregister by aborting the signal
//   - Chrome preview: navigator.modelContext.registerTool(tool)             → maybe { unregister() }
//   - older drafts / MCP-B polyfill: navigator.modelContext.provideContext({ tools }) + clearContext()
// A tool's execute() result is MCP-style content ({ content: [{ type: 'text' | 'image' … }] });
// the browser serialises it for the agent. Tool failures are returned as `isError` content
// (a rejected promise would reach the agent as a bare OperationError).

import type { DocumentChangedEvent, HostApi, McpActivity, McpApi, McpStatus } from '@kasnak/engine-api';
import type { ToolDef, ToolOptions, ToolResult } from './protocol';

/** Persisted user choice (HostApi setting). */
export const MCP_ENABLED_SETTING = 'mcp.enabled';
const MAX_ACTIVITY = 50;
/** Extra read-only tool returning kasnak-tools' agent guide (WebMCP has no server instructions). */
export const GUIDE_TOOL = 'kasnak_guide';

export type McpContent =
  | { type: 'text'; text: string }
  | { type: 'image'; data: string; mimeType: string };

export interface McpToolResult {
  content: McpContent[];
  isError?: boolean;
}

/** A tool as registered with the model context. */
export interface WebMcpTool {
  name: string;
  title?: string;
  description: string;
  inputSchema: Record<string, unknown>;
  annotations?: { readOnlyHint?: boolean; destructiveHint?: boolean; idempotentHint?: boolean };
  execute(input: unknown, options?: unknown): Promise<McpToolResult>;
}

/** The part of a model context (spec, Chrome preview or polyfill) that we use. */
export interface ModelContextLike {
  registerTool?(tool: WebMcpTool, options?: { signal?: AbortSignal }): unknown;
  unregisterTool?(name: string): unknown;
  provideContext?(context: { tools: WebMcpTool[] }): unknown;
  clearContext?(): unknown;
}

function usable(mc: unknown): mc is ModelContextLike {
  if (!mc || typeof mc !== 'object') return false;
  const m = mc as ModelContextLike;
  return typeof m.registerTool === 'function' || typeof m.provideContext === 'function';
}

/** The page's model context, if the browser (or a polyfill) offers one. */
export function findModelContext(): ModelContextLike | null {
  const doc = typeof document !== 'undefined' ? (document as unknown as { modelContext?: unknown }).modelContext : undefined;
  if (usable(doc)) return doc;
  const nav = typeof navigator !== 'undefined' ? (navigator as unknown as { modelContext?: unknown }).modelContext : undefined;
  return usable(nav) ? nav : null;
}

/** Register `tools`; resolves to a function that unregisters them again. */
export async function registerTools(mc: ModelContextLike, tools: WebMcpTool[]): Promise<() => Promise<void>> {
  const controller = new AbortController();
  if (typeof mc.registerTool !== 'function') {
    await mc.provideContext?.({ tools });
    return async () => {
      try {
        if (typeof mc.clearContext === 'function') await mc.clearContext();
        else await mc.provideContext?.({ tools: [] });
      } catch {
        // already gone
      }
    };
  }
  const handles: (() => unknown)[] = [];
  const names: string[] = [];
  const registerOne = async (tool: WebMcpTool) => {
    const r = (await mc.registerTool!(tool, { signal: controller.signal })) as { unregister?: () => unknown } | undefined;
    if (r && typeof r.unregister === 'function') handles.push(() => r.unregister!());
    names.push(tool.name);
  };
  for (const tool of tools) {
    try {
      await registerOne(tool);
    } catch (e) {
      // e.g. still registered by an earlier session of this page (HMR): replace it once.
      if (typeof mc.unregisterTool !== 'function') {
        console.warn(`[kasnak] WebMCP: could not register ${tool.name}`, e);
        continue;
      }
      try {
        await mc.unregisterTool(tool.name);
        await registerOne(tool);
      } catch (e2) {
        console.warn(`[kasnak] WebMCP: could not register ${tool.name}`, e2);
      }
    }
  }
  return async () => {
    controller.abort();
    for (const h of handles) {
      try {
        await h();
      } catch {
        // already gone
      }
    }
    if (handles.length === 0 && typeof mc.unregisterTool === 'function') {
      for (const name of names) {
        try {
          await mc.unregisterTool(name);
        } catch {
          // already gone (the signal did it)
        }
      }
    }
  };
}

/** MCP content for a tool result; a `terse` call (wave Z) gets only its own short answer. */
export function toolResultContent(out: ToolResult, terse = false): McpToolResult {
  const lines = [out.text];
  if (!terse && out.changes.length > 0) lines.push('', 'Changes:', ...out.changes.map((c) => `- ${c}`));
  const content: McpContent[] = [{ type: 'text', text: lines.join('\n') }];
  if (out.image_png_base64) content.push({ type: 'image', data: out.image_png_base64, mimeType: 'image/png' });
  return { content };
}

function errorResult(message: string): McpToolResult {
  return { content: [{ type: 'text', text: `Error: ${message}` }], isError: true };
}

/** How the WebMCP adapter reaches the engine. */
export interface WebMcpDeps {
  host: HostApi;
  definitions(options: ToolOptions): Promise<ToolDef[]>;
  instructions(): Promise<string>;
  call(name: string, args: unknown, options: ToolOptions): Promise<ToolResult>;
  /** Called after a tool changed the document. */
  documentChanged(event: DocumentChangedEvent): void;
  /** Model context lookup (tests inject a fake). */
  modelContext?: () => ModelContextLike | null;
}

/** McpApi for the web edition (transport 'webmcp'). */
export class WebMcp implements McpApi {
  private unregister: (() => Promise<void>) | null = null;
  private activity: McpActivity[] = [];
  private toolCount = 0;
  /** Serialises enable/disable. */
  private queue: Promise<unknown> = Promise.resolve();
  private readonly options: ToolOptions = { vision: true };

  constructor(private readonly deps: WebMcpDeps) {}

  private context(): ModelContextLike | null {
    return (this.deps.modelContext ?? findModelContext)();
  }

  private snapshot(): McpStatus {
    return {
      transport: 'webmcp',
      enabled: this.unregister !== null,
      available: this.context() !== null,
      url: null,
      token: null,
      snippets: [],
      activity: [...this.activity],
    };
  }

  /** Number of tools currently registered (0 when disabled). */
  get registeredTools(): number {
    return this.unregister ? this.toolCount : 0;
  }

  async status(): Promise<McpStatus> {
    await this.queue;
    return this.snapshot();
  }

  /**
   * Turn WebMCP on/off and remember the choice. `enabled` in the status means "tools are
   * registered": it stays false while the browser has no model context (`available: false`),
   * but the choice is kept and applied on a later visit.
   */
  setEnabled(enabled: boolean): Promise<McpStatus> {
    return this.serial(async () => {
      try {
        await this.deps.host.saveSetting(MCP_ENABLED_SETTING, enabled);
      } catch {
        // best effort
      }
      await (enabled ? this.register() : this.unregisterAll());
      return this.snapshot();
    });
  }

  /** No tokens on the web. */
  regenerateToken(): Promise<McpStatus> {
    return this.status();
  }

  /** Unregister the tools without changing the saved choice (engine disposed). */
  shutdown(): Promise<void> {
    return this.serial(() => this.unregisterAll());
  }

  /** Apply the saved choice (called once at startup). */
  restore(): Promise<McpStatus> {
    return this.serial(async () => {
      let saved: boolean | null = null;
      try {
        saved = await this.deps.host.loadSetting<boolean>(MCP_ENABLED_SETTING);
      } catch {
        saved = null;
      }
      if (saved === true) await this.register();
      return this.snapshot();
    });
  }

  private serial<T>(fn: () => Promise<T>): Promise<T> {
    const next = this.queue.then(fn, fn);
    this.queue = next.catch(() => undefined);
    return next;
  }

  private async register(): Promise<void> {
    if (this.unregister) return;
    const mc = this.context();
    if (!mc) return;
    const [defs, guide] = await Promise.all([
      this.deps.definitions(this.options),
      this.deps.instructions().catch(() => ''),
    ]);
    const tools = defs.map((d) => this.tool(d));
    if (guide.trim() && !defs.some((d) => d.name === GUIDE_TOOL)) {
      tools.unshift({
        name: GUIDE_TOOL,
        title: 'Kasnak guide',
        description:
          'Read this first: how Kasnak (machine-embroidery design) works — units (mm, Y down, origin = hoop centre), stitch types, safe parameter ranges and how to use the Kasnak tools.',
        inputSchema: { type: 'object', properties: {}, additionalProperties: false },
        annotations: { readOnlyHint: true },
        execute: async () => ({ content: [{ type: 'text', text: guide }] }),
      });
    }
    this.unregister = await registerTools(mc, tools);
    this.toolCount = tools.length;
  }

  private async unregisterAll(): Promise<void> {
    const u = this.unregister;
    this.unregister = null;
    this.toolCount = 0;
    if (u) await u();
  }

  private record(tool: string, ok: boolean, change: string | null): void {
    this.activity = [{ at: new Date().toISOString(), tool, ok, change }, ...this.activity].slice(0, MAX_ACTIVITY);
  }

  private tool(def: ToolDef): WebMcpTool {
    return {
      name: def.name,
      title: def.title,
      description: def.description,
      inputSchema: def.input_schema ?? { type: 'object', properties: {} },
      annotations: { readOnlyHint: def.read_only, destructiveHint: def.destructive },
      execute: async (input: unknown) => {
        if (!this.unregister) return errorResult('Kasnak tools are turned off in Kasnak (Settings).');
        let args = input;
        if (typeof args === 'string') {
          try {
            args = JSON.parse(args) as unknown;
          } catch {
            return errorResult('arguments must be a JSON object');
          }
        }
        try {
          const out = await this.deps.call(def.name, args ?? {}, this.options);
          this.record(def.name, true, out.changed ? out.label : null);
          if (out.changed) {
            this.deps.documentChanged({ revision: out.revision, source: 'mcp', label: out.label ?? def.title ?? def.name });
          }
          return toolResultContent(out, (args as { terse?: unknown } | null)?.terse === true);
        } catch (e) {
          this.record(def.name, false, null);
          return errorResult(e instanceof Error ? e.message : String(e));
        }
      },
    };
  }
}
