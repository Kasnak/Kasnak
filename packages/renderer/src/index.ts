// @kasnak/renderer — WebGL2 stitch renderer (flat + realistic thread) with a Canvas2D fallback.
// Contract: docs/contracts.md ("@kasnak/renderer"). Design notes: docs/renderer.md.
//
// The app drives it on demand: set pattern / view / options, then call `render()` (or
// `requestRender()` to coalesce many changes into one frame). Nothing renders by itself except
// after a WebGL context restore.

import { createCanvas2DRenderer, createNullRenderer } from './canvas2d';
import { CONTEXT_ATTRIBUTES, createWebGL2Renderer } from './gl/webgl2';
import type { KasnakStitchRenderer, RendererBackend } from './types';

export type {
  Bounds,
  DecodedStitches,
  ExtendedRenderOptions,
  KasnakStitchRenderer,
  OutlineLine,
  RenderMode,
  RenderOptions,
  RendererBackend,
  SimulationOptions,
  StitchBufferSource,
  StitchData,
  StitchRenderer,
  ViewState,
} from './types';

export {
  BYTES_PER_COMMAND,
  CMD_COLOR_CHANGE,
  CMD_END,
  CMD_JUMP,
  CMD_STITCH,
  CMD_STOP,
  CMD_TRIM,
  clampProgress,
  commandCountOf,
  countCommands,
  countStitches,
  decodeStitchBuffer,
  encodeStitchBuffer,
  needlePosition,
  patternBounds,
  type BoundsOptions,
  type CommandCounts,
  type NeedlePosition,
} from './buffer';
export {
  buildSegments,
  instanceCountAtProgress,
  NEVER_CUT,
  type LooseThreadList,
  type SegmentList,
  type Segments,
} from './segments';
export {
  blockRanges,
  eventsBetween,
  needleState,
  type BlockRange,
  type NeedleState,
  type SimulationEvent,
} from './simulation';
export { buildFunctionMarkers, buildNeedlePoints, markerCountAtProgress, packOutlines, type PointList } from './markers';
export { parseHexColor } from './color';
export {
  drawFabricPieces,
  drawFabricPiecesWith,
  FABRIC_FALLBACK,
  FABRIC_TILE_MM,
  planFabricRaster,
  visibleFabrics,
  type FabricPiece,
  type FabricRasterPlan,
} from './fabric';
export { DEFAULT_THREAD_WIDTH_MM } from './style';
export { bandWidth, CORE_FACTOR, coreWidth, SPREAD_FACTOR, SPREAD_OPEN_MM, spreadOf } from './spread';
export { fitView, isValidView, panBy, screenToWorld, worldToScreen, zoomAt, type Vec2 } from './view';

/** Options for `createStitchRenderer` (addition to the contract). */
export interface CreateRendererOptions {
  /** Force the Canvas2D fallback (testing, very old GPUs). Default: WebGL2 when available. */
  preferBackend?: Exclude<RendererBackend, 'none'>;
  /**
   * WebGL2: keep the drawing buffer after compositing (`preserveDrawingBuffer`). Only needed to
   * read pixels / capture frames outside the task that called `render()`; costs some speed.
   * Not needed for `canvas.captureStream()` when every frame is rendered (see docs/renderer.md).
   */
  preserveDrawingBuffer?: boolean;
}

/**
 * Create a renderer drawing into `canvas`. Uses WebGL2 when available, else a Canvas2D
 * implementation of the same interface (flat mode only), else (no canvas support at all, e.g.
 * jsdom) an inert renderer. Never throws. The canvas CSS size is left to the caller; call
 * `resize` with the CSS size and `window.devicePixelRatio` whenever it changes.
 */
export function createStitchRenderer(canvas: HTMLCanvasElement, options: CreateRendererOptions = {}): KasnakStitchRenderer {
  if (options.preferBackend !== 'canvas2d') {
    let gl: WebGL2RenderingContext | null = null;
    try {
      gl = canvas.getContext('webgl2', { ...CONTEXT_ATTRIBUTES, preserveDrawingBuffer: options.preserveDrawingBuffer === true });
    } catch {
      gl = null;
    }
    if (gl) {
      try {
        return createWebGL2Renderer(canvas, gl);
      } catch (err) {
        // The canvas is now bound to WebGL2, so a 2D context is no longer obtainable.
        console.error('[kasnak/renderer] WebGL2 initialisation failed; nothing will be drawn:', err);
        return createNullRenderer();
      }
    }
  }
  let ctx: CanvasRenderingContext2D | null = null;
  try {
    ctx = canvas.getContext('2d');
  } catch {
    ctx = null;
  }
  if (ctx) return createCanvas2DRenderer(canvas, ctx);
  console.warn('[kasnak/renderer] neither WebGL2 nor Canvas2D is available; stitches will not be drawn');
  return createNullRenderer();
}
