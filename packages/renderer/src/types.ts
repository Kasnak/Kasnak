// Public types of @kasnak/renderer.
//
// The first block mirrors the frozen contract in docs/contracts.md exactly. Everything after
// "Additions" is extra API (allowed by the contract rules: additions only).

import type { FabricPiece } from './fabric';

export type RenderMode = 'flat' | 'realistic';

/** World mm (Y down); zoom = CSS px per mm. */
export interface ViewState {
  centerX: number;
  centerY: number;
  zoom: number;
}

export interface RenderOptions {
  mode: RenderMode;
  showJumps: boolean;
  /**
   * Draw only the first N commands (simulator); undefined = all. Addition: a fractional value
   * n + f draws command n f of the way (the needle moves along the stitch).
   */
  progress?: number;
  /** CSS hex; undefined = transparent. */
  background?: string;
  /** Draw the main pattern faded (e.g. while editing). */
  dimmed?: boolean;
}

export interface StitchRenderer {
  /** `threadColors`: '#rrggbb' per color block. */
  setPattern(buffer: ArrayBuffer, threadColors: string[]): void;
  /** Highlight (selected object); `null` clears it. */
  setOverlay(buffer: ArrayBuffer | null, color: string): void;
  setView(view: ViewState): void;
  setOptions(options: Partial<RenderOptions>): void;
  resize(cssWidth: number, cssHeight: number, devicePixelRatio: number): void;
  render(): void;
  dispose(): void;
  readonly commandCount: number;
}

// ---------------------------------------------------------------------------------------------
// Additions (not part of the frozen contract)
// ---------------------------------------------------------------------------------------------

/** Decoded binary stitch buffer (structure of arrays, one entry per command). */
export interface DecodedStitches {
  x: Float32Array;
  y: Float32Array;
  /** 0 stitch, 1 jump, 2 trim, 3 color change, 4 stop, 5 end (other values are ignored). */
  kind: Uint8Array;
  /** Color block index (indexes the thread list). */
  block: Uint32Array;
}

/** Anything that holds the 12-byte-per-command stitch buffer. */
export type StitchBufferSource = ArrayBuffer | ArrayBufferView;

/** A stitch buffer, raw or already decoded. Accepted by the helper functions. */
export type StitchData = StitchBufferSource | DecodedStitches;

/** Axis-aligned rectangle in world mm. */
export interface Bounds {
  minX: number;
  minY: number;
  maxX: number;
  maxY: number;
}

/** Which implementation `createStitchRenderer` picked. */
export type RendererBackend = 'webgl2' | 'canvas2d' | 'none';

/**
 * Sewing-simulation extras (PLAN.md D-41). Enabled by `setOptions({ simulation: {...} })`,
 * disabled by `simulation: null`. The object is replaced as a whole, not merged.
 */
export interface SimulationOptions {
  /**
   * Draw jump threads that are still attached (no trim / color change / stop since the jump) as
   * loose threads in their block colour; they disappear when the cut happens. Default true.
   */
  untrimmedJumps?: boolean;
  /** Draw the needle / presser-foot marker at the current needle position. Default true. */
  needle?: boolean;
  /** Highlight the last N stitches (fading with age). Default 0 (off); capped at 5000. */
  recent?: number;
  /** Highlight colour for `recent` (CSS hex). Default '#ffb000'. */
  recentColor?: string;
}

/** Extra options understood by the Kasnak renderer on top of the contract's `RenderOptions`. */
export interface ExtendedRenderOptions extends RenderOptions {
  /** Visual thread diameter in mm (default 0.4 = 40 wt thread). Clamped to [0.05, 3]. */
  threadWidthMm?: number;
  /** Sewing-simulation extras; null / undefined = off. */
  simulation?: SimulationOptions | null;
  // ----- display filters and flat thread look (CV-09, CV-10) -----
  /** Draw the main pattern's stitches. Default true; false keeps jumps, markers, points and the overlay. */
  showStitches?: boolean;
  /** A small dot at every needle penetration of the main pattern (fades in from ~50 % zoom). Default false. */
  needlePoints?: boolean;
  /** Badges at trims (×), stops (pause) and colour changes (next thread colour). Default false. */
  functionMarkers?: boolean;
  /**
   * Flat mode: round-thread shading strength 0..1 (darker rims, soft crown), so neighbouring
   * threads stay distinguishable once a thread is a few pixels wide; threads always use their real
   * width (`threadWidthMm` × zoom). Default 0 = solid colour. Ignored by realistic mode and Canvas2D.
   */
  flatShading?: number;
  /**
   * Final-product drawing (D-96): a matte band of thread colour under every fill and satin stitch,
   * as wide as its rows are apart (see `spread.ts`), so surfaces close up as sewn thread does;
   * the threads keep their width and look on top, running stitches get no band. Later runs hide
   * earlier ones. Default false. WebGL2 only (Canvas2D draws the threads alone).
   */
  spread?: boolean;
}

/** A vector outline drawn by `setOutlines` (display filter CV-10): world mm points. */
export interface OutlineLine {
  /** x0, y0, x1, y1, … in mm. */
  points: ArrayLike<number>;
  closed?: boolean;
  /** CSS hex; a contrasting halo (dark or light) is chosen per line. */
  color: string;
}

/**
 * The object actually returned by `createStitchRenderer`. It is a `StitchRenderer` (the frozen
 * contract) plus a few additions.
 */
export interface KasnakStitchRenderer extends StitchRenderer {
  setOptions(options: Partial<ExtendedRenderOptions>): void;
  /**
   * Vector outlines on top of the stitches (screen-constant 1.4 CSS px lines with a contrasting
   * halo), e.g. a wireframe of every object. `null` / `[]` clears. Uploaded once; panning and
   * zooming cost no upload. Ignores `progress`.
   */
  setOutlines(lines: readonly OutlineLine[] | null): void;
  /**
   * Appliqué fabric pieces (AP-07) drawn after the background and before the stitches (see
   * `fabric.ts`). `null` / `[]` clears; without pieces frames are exactly as before. Pieces
   * with `fromCommand` appear once `progress` reaches it (simulation, sew-out video).
   */
  setFabrics(pieces: readonly FabricPiece[] | null): void;
  /** Implementation in use. Canvas2D only supports flat mode. */
  readonly backend: RendererBackend;
  /** Number of `stitch` commands in the main pattern. */
  readonly stitchCount: number;
  /** True while the WebGL context is lost (rendering is a no-op until it is restored). */
  readonly contextLost: boolean;
  /** Schedule one `render()` on the next animation frame; multiple calls coalesce. */
  requestRender(): void;
}
