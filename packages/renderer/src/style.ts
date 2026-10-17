// Pure per-frame style computation shared by the WebGL2 and Canvas2D back ends.
// `computeFrameStyle` writes into a caller-owned object so rendering does not allocate.

import { parseHexColor } from './color';
import type { DecodedStitches, ExtendedRenderOptions, ViewState } from './types';

/** Visual diameter of 40 wt embroidery thread. */
export const DEFAULT_THREAD_WIDTH_MM = 0.4;
/** Threads are never drawn thinner than this many device pixels. */
export const MIN_LINE_DEVICE_PX = 1;
/** Opacity of the main pattern when `dimmed`. */
export const DIMMED_ALPHA = 0.28;
export const DEFAULT_OVERLAY_COLOR = '#2f80ff';

export const DEFAULT_VIEW: Readonly<ViewState> = { centerX: 0, centerY: 0, zoom: 4 };
export const DEFAULT_OPTIONS: Readonly<ExtendedRenderOptions> = {
  mode: 'flat',
  showJumps: false,
  progress: undefined,
  background: undefined,
  dimmed: false,
  threadWidthMm: undefined,
};

/** Everything the back ends need for one frame, in device pixels. */
export interface FrameStyle {
  /** Device px per mm. */
  pxPerMm: number;
  threadHalfWidthPx: number;
  patternAlpha: number;
  /** 0..1: cylinder shading, shadows and end darkening (fades out below ~5 px threads). */
  detail: number;
  /** 0..1: twist texture (fades out below ~12 px threads). */
  textureDetail: number;
  shadowOffsetXPx: number;
  shadowOffsetYPx: number;
  shadowBlurPx: number;
  shadowAlpha: number;
  jumpHalfWidthPx: number;
  jumpAlpha: number;
  dashOnPx: number;
  dashPeriodPx: number;
  overlayHalfWidthPx: number;
  glowPx: number;
}

export function createFrameStyle(): FrameStyle {
  return {
    pxPerMm: 1,
    threadHalfWidthPx: 0.5,
    patternAlpha: 1,
    detail: 0,
    textureDetail: 0,
    shadowOffsetXPx: 0,
    shadowOffsetYPx: 0,
    shadowBlurPx: 1,
    shadowAlpha: 0,
    jumpHalfWidthPx: 0.5,
    jumpAlpha: 1,
    dashOnPx: 5,
    dashPeriodPx: 8,
    overlayHalfWidthPx: 1,
    glowPx: 4,
  };
}

export function smoothstep(e0: number, e1: number, x: number): number {
  const t = Math.min(1, Math.max(0, (x - e0) / (e1 - e0)));
  return t * t * (3 - 2 * t);
}

export function threadWidthOf(options: ExtendedRenderOptions): number {
  const w = options.threadWidthMm;
  if (w === undefined || !Number.isFinite(w)) return DEFAULT_THREAD_WIDTH_MM;
  return Math.min(3, Math.max(0.05, w));
}

/**
 * Fill `out` for a frame. `dpr` is the effective device pixel ratio (canvas.width / cssWidth).
 */
export function computeFrameStyle(out: FrameStyle, zoom: number, dpr: number, options: ExtendedRenderOptions): FrameStyle {
  const pxPerMm = zoom * dpr;
  const threadPx = Math.max(threadWidthOf(options) * pxPerMm, MIN_LINE_DEVICE_PX);
  const dimmed = options.dimmed === true;
  const detail = smoothstep(1.5, 7, threadPx);
  out.pxPerMm = pxPerMm;
  out.threadHalfWidthPx = threadPx / 2;
  out.patternAlpha = dimmed ? DIMMED_ALPHA : 1;
  out.detail = detail;
  out.textureDetail = smoothstep(6, 14, threadPx);
  out.shadowOffsetXPx = 0.05 * pxPerMm;
  out.shadowOffsetYPx = 0.08 * pxPerMm;
  out.shadowBlurPx = Math.max(0.1 * pxPerMm, 0.75);
  out.shadowAlpha = 0.35 * detail;
  out.jumpHalfWidthPx = Math.max(0.5, 0.6 * dpr);
  out.jumpAlpha = dimmed ? 0.45 : 0.9;
  out.dashOnPx = 5 * dpr;
  out.dashPeriodPx = 8 * dpr;
  out.overlayHalfWidthPx = out.threadHalfWidthPx * 1.15 + 0.5 * dpr;
  out.glowPx = 4 * dpr;
  return out;
}

/** Merge a partial options object (keys present with `undefined` reset optional fields). */
export function mergeOptions(target: ExtendedRenderOptions, next: Partial<ExtendedRenderOptions>): void {
  if (next.mode === 'flat' || next.mode === 'realistic') target.mode = next.mode;
  if (typeof next.showJumps === 'boolean') target.showJumps = next.showJumps;
  if (typeof next.dimmed === 'boolean') target.dimmed = next.dimmed;
  if ('progress' in next) {
    const p = next.progress;
    target.progress = typeof p === 'number' && !Number.isNaN(p) ? p : undefined;
  }
  if ('background' in next) target.background = typeof next.background === 'string' ? next.background : undefined;
  if ('threadWidthMm' in next) {
    const w = next.threadWidthMm;
    target.threadWidthMm = typeof w === 'number' && Number.isFinite(w) && w > 0 ? w : undefined;
  }
}

/** Jump lines are the thread colour mixed this much towards a contrasting grey. */
export const JUMP_TINT_WEIGHT = 0.35;

/**
 * Grey level (0..1) that jump lines are tinted towards so they stay visible: dark grey on light
 * or transparent backgrounds, light grey on dark backgrounds.
 */
export function jumpTintFor(background: string | undefined): number {
  const c = background === undefined ? null : parseHexColor(background);
  if (!c || c[3] < 128) return 0.22;
  const luminance = (0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]) / 255;
  return luminance < 0.4 ? 0.85 : 0.22;
}

/** Highest color block index in a decoded buffer (-1 when empty). */
export function maxBlockOf(d: DecodedStitches): number {
  let m = -1;
  for (let i = 0; i < d.block.length; i++) if (d.block[i] > m) m = d.block[i];
  return m;
}
