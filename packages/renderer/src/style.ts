// Pure per-frame style computation shared by the WebGL2 and Canvas2D back ends.
// `computeFrameStyle` writes into a caller-owned object so rendering does not allocate.

import { parseHexColor } from './color';
import type { DecodedStitches, ExtendedRenderOptions, SimulationOptions, ViewState } from './types';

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
  simulation: undefined,
  showStitches: true,
  needlePoints: false,
  functionMarkers: false,
  flatShading: 0,
  spread: false,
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
  /** Simulation: loose jump thread half width and maximum sag (device px). */
  looseHalfWidthPx: number;
  looseSagPx: number;
  looseShadowOffsetXPx: number;
  looseShadowOffsetYPx: number;
  /** Simulation: presser-foot ring radius, needle dot radius, stroke width (device px). */
  needleRingPx: number;
  needleDotPx: number;
  needleStrokePx: number;
  /** Simulation: glow radius around recent stitches (device px). */
  recentGlowPx: number;
  /** Flat mode: round-thread shading weight for this frame (0 = solid). */
  flatShade: number;
  /** Needle points: dot radius (device px) and opacity (fades in with zoom). */
  pointRadiusPx: number;
  pointAlpha: number;
  /** Function markers: badge radius (device px). */
  markerRadiusPx: number;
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
    looseHalfWidthPx: 0.5,
    looseSagPx: 0,
    looseShadowOffsetXPx: 1,
    looseShadowOffsetYPx: 1,
    needleRingPx: 10,
    needleDotPx: 2.5,
    needleStrokePx: 1.5,
    recentGlowPx: 3,
    flatShade: 0,
    pointRadiusPx: 1.5,
    pointAlpha: 0,
    markerRadiusPx: 7,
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
  out.looseHalfWidthPx = Math.max(threadPx * 0.7, MIN_LINE_DEVICE_PX) / 2;
  out.looseSagPx = 1.2 * pxPerMm;
  out.looseShadowOffsetXPx = Math.max(0.12 * pxPerMm, dpr);
  out.looseShadowOffsetYPx = Math.max(0.18 * pxPerMm, dpr);
  // Presser foot ~6 mm across, clamped so it stays a readable marker at every zoom.
  out.needleRingPx = clampNum(3 * zoom, 9, 26) * dpr;
  out.needleDotPx = clampNum(0.35 * zoom, 2.2, 4.5) * dpr;
  out.needleStrokePx = 1.6 * dpr;
  out.recentGlowPx = Math.max(3 * dpr, out.threadHalfWidthPx * 0.8);
  // Flat thread look (CV-09): shading only once a thread is wide enough to show a crown and rims.
  const shading = typeof options.flatShading === 'number' && Number.isFinite(options.flatShading) ? clampNum(options.flatShading, 0, 1) : 0;
  out.flatShade = shading * smoothstep(2.5, 6, threadPx);
  // Needle points (CV-10): a fixed-size dot, visible once stitches are a few pixels apart.
  out.pointRadiusPx = clampNum(0.12 * zoom, 1.3, 2.4) * dpr;
  out.pointAlpha = smoothstep(1.5, 4, zoom) * (dimmed ? 0.5 : 1);
  out.markerRadiusPx = clampNum(0.9 * zoom, 5.5, 8) * dpr;
  return out;
}

function clampNum(v: number, lo: number, hi: number): number {
  return v < lo ? lo : v > hi ? hi : v;
}

/** Most recent stitches that can be highlighted. */
export const MAX_RECENT = 5000;
export const DEFAULT_RECENT_COLOR = '#ffb000';

/** Simulation options with every field resolved. */
export type ResolvedSimulation = Required<SimulationOptions>;

export function resolveSimulation(sim: SimulationOptions): ResolvedSimulation {
  const recent = typeof sim.recent === 'number' && Number.isFinite(sim.recent) ? Math.floor(sim.recent) : 0;
  return {
    untrimmedJumps: sim.untrimmedJumps !== false,
    needle: sim.needle !== false,
    recent: Math.min(MAX_RECENT, Math.max(0, recent)),
    recentColor: typeof sim.recentColor === 'string' && parseHexColor(sim.recentColor) ? sim.recentColor : DEFAULT_RECENT_COLOR,
  };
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
  if ('simulation' in next) {
    const sim = next.simulation;
    target.simulation = sim && typeof sim === 'object' ? resolveSimulation(sim) : undefined;
  }
  if (typeof next.showStitches === 'boolean') target.showStitches = next.showStitches;
  if (typeof next.needlePoints === 'boolean') target.needlePoints = next.needlePoints;
  if (typeof next.functionMarkers === 'boolean') target.functionMarkers = next.functionMarkers;
  if (typeof next.spread === 'boolean') target.spread = next.spread;
  if ('flatShading' in next) {
    const v = next.flatShading;
    target.flatShading = typeof v === 'number' && Number.isFinite(v) ? Math.min(1, Math.max(0, v)) : 0;
  }
}

/** Needle marker colours (0..1 RGB): ink for the foot ring, halo for contrast. */
export interface MarkerColors {
  ink: [number, number, number];
  halo: [number, number, number];
}

/**
 * Marker colours that read on the fabric: dark ink with a light halo on light or transparent
 * backgrounds, light ink with a dark halo on dark backgrounds.
 */
export function markerColorsFor(background: string | undefined): MarkerColors {
  const dark = jumpTintFor(background) > 0.5;
  return dark
    ? { ink: [0.95, 0.95, 0.96], halo: [0.05, 0.06, 0.08] }
    : { ink: [0.13, 0.15, 0.18], halo: [1, 1, 1] };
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
