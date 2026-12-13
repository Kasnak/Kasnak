// Tool registry: id → factory, plus toolbar metadata (icon, shortcut).

import type { ToolId } from '../store/store';
import {
  createBoxTool,
  createFreehandTool,
  createHandTool,
  createMeasureTool,
  createTextTool,
} from './drawTools';
import { createReshapeTool } from './reshapeTool';
import { createAppliqueTool, createColumnTool, createHoleTool, createManualTool } from './digitizeTools';
import { createRegionTool } from './regionTool';
import { createPointShapeTool } from './pointShapeTools';
import { createSelectTool } from './selectTool';
import type { Tool, ToolContext } from './types';
import { createRingTool } from './ringTool';
import { createKnifeTool } from './knifeTool';
import { createEyedropperTool } from './eyedropperTool';
import { createAngleLinesTool } from './angleLinesTool';
import { createMirrorTool } from './mirrorTool';
// ui-lettering (K4): per-letter handles, envelope control points
import { createLettersTool } from './lettersTool';
import { createEnvelopeTool } from './envelopeTool';
// ui-decor (K5): guide curves, split lines, stamp
import { createDecorLinesTool } from './decorLinesTool';
import { createStampTool } from './stampTool';
// IN-04 / IN-17: the pen and its point tools (add, delete, convert point) share the pen id
import { createPenGroupTool } from '../draw/pointTools';
// brushes: fill brush, smooth brush, path eraser, join brush
import { createBrushToolById } from '../brushes/tools';
import { createShapeBuilderTool } from '../builders/shapeBuilderTool'; // shaping builders
// canvas comments (pins)
import { createCommentTool } from '../comments/tool';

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
    case 'satin':
    case 'closedShape':
    case 'openShape':
      return createPointShapeTool(ctx, id);
    case 'pen':
      return createPenGroupTool(ctx);
    case 'freehand':
      return createFreehandTool(ctx);
    case 'text':
      return createTextTool(ctx);
    case 'nodes':
      return createReshapeTool(ctx);
    case 'measure':
      return createMeasureTool(ctx);
    case 'column':
      return createColumnTool(ctx);
    case 'hole':
      return createHoleTool(ctx);
    case 'manual':
      return createManualTool(ctx);
    case 'applique':
      return createAppliqueTool(ctx);
    case 'region':
      return createRegionTool(ctx);
    case 'ring':
      return createRingTool(ctx);
    case 'knife':
      return createKnifeTool(ctx);
    case 'eyedropper':
      return createEyedropperTool(ctx);
    case 'angleLines':
      return createAngleLinesTool(ctx);
    case 'mirror':
      return createMirrorTool(ctx);
    // ui-lettering (K4)
    case 'letters':
      return createLettersTool(ctx);
    case 'envelope':
      return createEnvelopeTool(ctx);
    // ui-decor (K5)
    case 'guideCurves':
    case 'splitLines':
      return createDecorLinesTool(ctx, id);
    case 'stamp':
      return createStampTool(ctx);
    case 'fillBrush':
    case 'smoothBrush':
    case 'pathEraser':
    case 'joinBrush':
      return createBrushToolById(ctx, id);
    case 'shapeBuilder':
      return createShapeBuilderTool(ctx);
    case 'comment':
      return createCommentTool(ctx);
  }
}

/** Single-key tool shortcuts (PLAN: V R E P L T S F H; plus N nodes, M measure, C column, O holes, U manual, A appliqué). */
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
  c: 'column',
  o: 'hole',
  u: 'manual',
  a: 'applique',
  k: 'closedShape',
  j: 'openShape',
  i: 'eyedropper',
};

export function toolShortcut(id: ToolId): string | undefined {
  const k = Object.entries(TOOL_KEYS).find(([, v]) => v === id)?.[0];
  return k?.toUpperCase();
}

export type { Tool, ToolContext, CanvasPointer, ToolMenuItem } from './types';
