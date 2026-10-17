// Tool registry: id → factory, plus toolbar metadata (icon, shortcut).

import type { ToolId } from '../store/store';
import {
  createBoxTool,
  createFreehandTool,
  createHandTool,
  createLineTool,
  createMeasureTool,
  createPenTool,
  createTextTool,
} from './drawTools';
import { createNodeTool } from './nodeTool';
import { createSelectTool } from './selectTool';
import type { Tool, ToolContext } from './types';

export function createTool(id: ToolId, ctx: ToolContext): Tool {
  switch (id) {
    case 'select':
      return createSelectTool(ctx);
    case 'hand':
      return createHandTool(ctx);
    case 'rect':
    case 'ellipse':
    case 'polygon':
    case 'star':
      return createBoxTool(ctx, id);
    case 'line':
      return createLineTool(ctx, 'line');
    case 'satin':
      return createLineTool(ctx, 'satin');
    case 'pen':
      return createPenTool(ctx);
    case 'freehand':
      return createFreehandTool(ctx);
    case 'text':
      return createTextTool(ctx);
    case 'nodes':
      return createNodeTool(ctx);
    case 'measure':
      return createMeasureTool(ctx);
  }
}

/** Single-key tool shortcuts (PLAN: V R E P L T S F H; plus N nodes, M measure). */
export const TOOL_KEYS: Partial<Record<string, ToolId>> = {
  v: 'select',
  r: 'rect',
  e: 'ellipse',
  p: 'pen',
  l: 'line',
  t: 'text',
  s: 'satin',
  f: 'freehand',
  h: 'hand',
  n: 'nodes',
  m: 'measure',
};

export function toolShortcut(id: ToolId): string | undefined {
  const k = Object.entries(TOOL_KEYS).find(([, v]) => v === id)?.[0];
  return k?.toUpperCase();
}

export type { Tool, ToolContext, CanvasPointer } from './types';
