// @kasnak/engine-wasm — the web EngineApi adapter (engine = WebAssembly in a module Web Worker).
//
//   import { createWasmEngine } from '@kasnak/engine-wasm';
//   const engine = await createWasmEngine();   // EngineApi (platform 'web')
//
// Build the wasm first: `pnpm --filter @kasnak/engine-wasm build:wasm` (see docs/web.md).

export {
  createWasmEngine,
  type RestartInfo,
  type RestoreSource,
  type WasmEngineApi,
  type WasmEngineOptions,
} from './client';
export { WEB_FEATURES, DESKTOP_APP_URL } from './features';
export { HANDOVER_PARAM, handoverIdOf, localQuickStore, openPersonaliseTab, takeHandover, type Handover, type HandoverStore, type QuickStore } from './handover';
export { createWebHost, downloadBytes, type AutosaveSnapshot, type WebHost, type WebHostOptions } from './host';
export { decodeDensityFrame, decodePatternFrame, encodeDensityFrame, encodePatternFrame } from './frame';
export { ERROR_NAMES, isLimitError, namedError, type EngineLimits, type WireError } from './protocol';
export {
  WebMcp,
  findModelContext,
  registerTools,
  toolResultContent,
  GUIDE_TOOL,
  MCP_ENABLED_SETTING,
  type McpToolResult,
  type ModelContextLike,
  type WebMcpTool,
} from './mcp';
export type { ToolDef, ToolOptions, ToolResult } from './protocol';
