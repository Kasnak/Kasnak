// Appliqué fabric under the stitches (AP-07): pieces of fabric (plain colour or a tiled photo /
// print) drawn after the background and before every stitch, in both back-ends, so the live
// realistic view, the sewing simulation and the sew-out video show the sewn piece. Same look as
// the engine's pictures (`kasnak-render` fabric module): a soft shadow towards the bottom-right,
// a slightly darker rim along the cut edge, a plain-weave texture on plain colours (yarns
// ≈ 0.5 mm, only once they are at least 2 device px wide) and photos tiled every 40 mm from
// their centre square.
//
// Canvas2D draws the pieces directly. WebGL2 rasterises the visible pieces once with Canvas2D
// into a texture covering their bounds in world mm, at a power-of-two resolution near the
// current zoom, and draws it as one world-space quad before the stitches: panning costs nothing,
// zooming re-rasterises only when the resolution level changes.

import type { ViewState } from './types';

/** Size of one tile of a fabric photo on the fabric (mm), as on the canvas and in the engine. */
export const FABRIC_TILE_MM = 40;
/** Colour of a piece whose photo is missing (light linen). */
export const FABRIC_FALLBACK = '#d9c7a7';

const YARN_MM = 0.5;
const SHADOW = 'rgba(0, 0, 0, 0.22)';
const SHADOW_OFFSET_MM: [number, number] = [0.12, 0.18];
const SHADOW_BLUR_MM = 0.3;
const RIM = 'rgba(0, 0, 0, 0.14)';
const RIM_MM = 0.35;
/** Device pixels per yarn in the generated weave tile. */
const WEAVE_TILE_PX_PER_YARN = 16;

/** One appliqué fabric piece. */
export interface FabricPiece {
  /** Closed outline rings in design mm, each as `x0, y0, x1, y1, …`; even-odd (inner rings are holes). */
  rings: readonly ArrayLike<number>[];
  /** Plain fabric colour (CSS hex). Used when there is no image (or it is not loaded yet). */
  color?: string | null;
  /** Decoded fabric photo / print, tiled every `tileMm` from its centre square. */
  image?: CanvasImageSource | null;
  /** Tile size on the fabric (mm). Default {@link FABRIC_TILE_MM}. */
  tileMm?: number;
  /**
   * Show the piece only from this command index on while `progress` is set (simulation: the
   * fabric is laid on the hoop at the appliqué's placement stop). Missing = always.
   */
  fromCommand?: number;
}

type Ctx2D = CanvasRenderingContext2D | OffscreenCanvasRenderingContext2D;
type AnyCanvas = HTMLCanvasElement | OffscreenCanvas;

/** A 2D canvas of the given size, or null where none exists (Node / old browsers). */
export function createFabricCanvas(width: number, height: number): { canvas: AnyCanvas; ctx: Ctx2D } | null {
  try {
    const g = globalThis as unknown as { OffscreenCanvas?: new (w: number, h: number) => OffscreenCanvas; document?: Document };
    let canvas: AnyCanvas | null = null;
    if (typeof g.OffscreenCanvas === 'function') canvas = new g.OffscreenCanvas(width, height);
    else if (g.document && typeof g.document.createElement === 'function') {
      const c = g.document.createElement('canvas');
      c.width = width;
      c.height = height;
      canvas = c;
    }
    const ctx = canvas ? (canvas.getContext('2d') as Ctx2D | null) : null;
    return canvas && ctx ? { canvas, ctx } : null;
  } catch {
    return null;
  }
}

/** Pieces visible at `progress` (all of them when no progress is set). */
export function visibleFabrics(pieces: readonly FabricPiece[], progress: number | undefined): FabricPiece[] {
  return pieces.filter((p) => progress === undefined || p.fromCommand === undefined || progress >= p.fromCommand);
}

/** Validated rings (≥ 3 finite points each). */
function ringsOf(p: FabricPiece): number[][] {
  const out: number[][] = [];
  for (const r of p.rings) {
    const pts: number[] = [];
    for (let i = 0; i + 1 < r.length; i += 2) {
      const x = r[i];
      const y = r[i + 1];
      if (Number.isFinite(x) && Number.isFinite(y) && Math.abs(x) < 1e4 && Math.abs(y) < 1e4) pts.push(x, y);
    }
    if (pts.length >= 6) out.push(pts);
  }
  return out;
}

function tracePath(ctx: Ctx2D, rings: number[][]): void {
  ctx.beginPath();
  for (const r of rings) {
    ctx.moveTo(r[0], r[1]);
    for (let i = 2; i < r.length; i += 2) ctx.lineTo(r[i], r[i + 1]);
    ctx.closePath();
  }
}

// ----- fill styles ----------------------------------------------------------------------------

const weaveTiles = new Map<string, AnyCanvas | null>();
const imageTiles = new WeakMap<object, AnyCanvas | null>();

function parseRgb(color: string): [number, number, number] | null {
  const m = /^#?([0-9a-f]{6})$/i.exec(color.trim());
  if (!m) return null;
  const v = parseInt(m[1], 16);
  return [(v >> 16) & 255, (v >> 8) & 255, v & 255];
}

/** A 2 × 2-yarn plain-weave tile (1 mm × 1 mm) of `color`, or null without canvases. */
function weaveTile(color: string): AnyCanvas | null {
  const cached = weaveTiles.get(color);
  if (cached !== undefined) return cached;
  const rgb = parseRgb(color);
  const n = 2 * WEAVE_TILE_PX_PER_YARN;
  const made = rgb ? createFabricCanvas(n, n) : null;
  let tile: AnyCanvas | null = null;
  const img = made && rgb && typeof made.ctx.createImageData === 'function' ? made.ctx.createImageData(n, n) : null;
  if (made && rgb && img && img.data) {
    for (let y = 0; y < n; y++) {
      for (let x = 0; x < n; x++) {
        const cx = Math.floor(x / WEAVE_TILE_PX_PER_YARN);
        const cy = Math.floor(y / WEAVE_TILE_PX_PER_YARN);
        const warpOnTop = (cx + cy) % 2 === 0;
        const t = ((warpOnTop ? x : y) % WEAVE_TILE_PX_PER_YARN + 0.5) / WEAVE_TILE_PX_PER_YARN;
        const shade = 1 + 0.11 * (Math.sin(Math.PI * t) - 0.637);
        const i = (y * n + x) * 4;
        img.data[i] = Math.min(255, rgb[0] * shade);
        img.data[i + 1] = Math.min(255, rgb[1] * shade);
        img.data[i + 2] = Math.min(255, rgb[2] * shade);
        img.data[i + 3] = 255;
      }
    }
    made.ctx.putImageData(img, 0, 0);
    tile = made.canvas;
  }
  if (weaveTiles.size > 64) weaveTiles.clear();
  weaveTiles.set(color, tile);
  return tile;
}

/** The centre square of an image as its own canvas (pattern source), or null. */
function imageTile(image: CanvasImageSource): AnyCanvas | null {
  const key = image as unknown as object;
  const cached = imageTiles.get(key);
  if (cached !== undefined) return cached;
  const size = sourceSize(image);
  let tile: AnyCanvas | null = null;
  if (size) {
    const side = Math.max(1, Math.min(size[0], size[1], 2048));
    const made = createFabricCanvas(side, side);
    if (made) {
      const s = Math.min(size[0], size[1]);
      made.ctx.drawImage(image, (size[0] - s) / 2, (size[1] - s) / 2, s, s, 0, 0, side, side);
      tile = made.canvas;
    }
  }
  imageTiles.set(key, tile);
  return tile;
}

function sourceSize(image: CanvasImageSource): [number, number] | null {
  const i = image as { naturalWidth?: number; naturalHeight?: number; videoWidth?: number; videoHeight?: number; width?: unknown; height?: unknown };
  const w = i.naturalWidth || i.videoWidth || (typeof i.width === 'number' ? i.width : 0);
  const h = i.naturalHeight || i.videoHeight || (typeof i.height === 'number' ? i.height : 0);
  return w > 0 && h > 0 ? [w, h] : null;
}

/** Scale a pattern so `px` pattern pixels span `mm` world mm (the context is in world mm). */
function scalePattern(p: CanvasPattern, px: number, mm: number): void {
  const M = (globalThis as { DOMMatrix?: new (init?: number[]) => DOMMatrix }).DOMMatrix;
  if (typeof p.setTransform === 'function' && M) {
    const k = mm / px;
    p.setTransform(new M([k, 0, 0, k, 0, 0]));
  }
}

function fillStyleOf(ctx: Ctx2D, p: FabricPiece, pxPerMm: number): string | CanvasPattern {
  if (p.image) {
    const tile = imageTile(p.image);
    const pattern = tile ? ctx.createPattern(tile, 'repeat') : null;
    if (pattern) {
      const side = (tile as { width: number }).width;
      scalePattern(pattern, side, p.tileMm && p.tileMm > 0.1 ? p.tileMm : FABRIC_TILE_MM);
      return pattern;
    }
  }
  const color = p.color && parseRgb(p.color) ? p.color : FABRIC_FALLBACK;
  // The weave shows only when a yarn is at least 2 device px wide.
  if (YARN_MM * pxPerMm >= 2) {
    const tile = weaveTile(color);
    const pattern = tile ? ctx.createPattern(tile, 'repeat') : null;
    if (pattern) {
      scalePattern(pattern, 2 * WEAVE_TILE_PX_PER_YARN, 2 * YARN_MM);
      return pattern;
    }
  }
  return color;
}

// ----- drawing --------------------------------------------------------------------------------

/**
 * Draw `pieces` onto a 2D context whose pixels cover the viewport (`cssWidth × cssHeight` CSS px
 * at `dpr` device px per CSS px), in the renderer's view. Leaves the transform at identity.
 */
export function drawFabricPieces(
  ctx: Ctx2D,
  pieces: readonly FabricPiece[],
  view: ViewState,
  cssWidth: number,
  cssHeight: number,
  dpr: number,
): void {
  const k = view.zoom * dpr;
  const tx = (cssWidth / 2 - view.centerX * view.zoom) * dpr;
  const ty = (cssHeight / 2 - view.centerY * view.zoom) * dpr;
  drawFabricPiecesWith(ctx, pieces, k, tx, ty);
}

/** Draw `pieces` with the world → pixel transform `[k 0 0 k tx ty]` (k = px per mm). */
export function drawFabricPiecesWith(ctx: Ctx2D, pieces: readonly FabricPiece[], k: number, tx: number, ty: number): void {
  if (!(k > 0) || !Number.isFinite(k) || !Number.isFinite(tx) || !Number.isFinite(ty)) return;
  for (const p of pieces) {
    const rings = ringsOf(p);
    if (!rings.length) continue;
    ctx.save();
    ctx.setTransform(k, 0, 0, k, tx, ty);
    tracePath(ctx, rings);
    // Fabric with its shadow (shadow sizes are device px, not transformed).
    ctx.shadowColor = SHADOW;
    ctx.shadowBlur = SHADOW_BLUR_MM * k;
    ctx.shadowOffsetX = SHADOW_OFFSET_MM[0] * k;
    ctx.shadowOffsetY = SHADOW_OFFSET_MM[1] * k;
    ctx.fillStyle = fillStyleOf(ctx, p, k);
    ctx.fill('evenodd');
    // Darker rim inside the cut edge.
    ctx.shadowColor = 'rgba(0, 0, 0, 0)';
    ctx.shadowBlur = 0;
    ctx.shadowOffsetX = 0;
    ctx.shadowOffsetY = 0;
    ctx.clip('evenodd');
    ctx.lineWidth = RIM_MM;
    ctx.strokeStyle = RIM;
    ctx.stroke();
    ctx.restore();
  }
  ctx.setTransform(1, 0, 0, 1, 0, 0);
}

/** World-space raster of fabric pieces for the WebGL2 back-end. */
export interface FabricRasterPlan {
  /** Covered world rectangle (mm). */
  minX: number;
  minY: number;
  width: number;
  height: number;
  /** Raster resolution (px per mm, a power of two). */
  pxPerMm: number;
  /** Raster size (px). */
  pxWidth: number;
  pxHeight: number;
  /** Changes whenever the raster must be redrawn. */
  key: string;
}

/** Margin around the pieces for the shadow (mm). */
const RASTER_MARGIN_MM = 1;

/**
 * Plan the raster of the visible pieces: their bounds (plus the shadow margin) at the power of
 * two nearest to `devicePxPerMm` (the zoom), limited to `maxSide` px per side. `null` when no
 * visible piece has a valid outline.
 */
export function planFabricRaster(
  version: number,
  visible: readonly FabricPiece[],
  all: readonly FabricPiece[],
  devicePxPerMm: number,
  maxSide: number,
): FabricRasterPlan | null {
  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;
  for (const p of visible) {
    for (const r of ringsOf(p)) {
      for (let i = 0; i < r.length; i += 2) {
        minX = Math.min(minX, r[i]);
        maxX = Math.max(maxX, r[i]);
        minY = Math.min(minY, r[i + 1]);
        maxY = Math.max(maxY, r[i + 1]);
      }
    }
  }
  if (!(maxX > minX && maxY > minY)) return null;
  const width = maxX - minX + 2 * RASTER_MARGIN_MM;
  const height = maxY - minY + 2 * RASTER_MARGIN_MM;
  minX -= RASTER_MARGIN_MM;
  minY -= RASTER_MARGIN_MM;
  const want = Number.isFinite(devicePxPerMm) && devicePxPerMm > 0 ? devicePxPerMm : 1;
  let pxPerMm = 2 ** Math.round(Math.log2(want));
  const limit = Math.max(16, maxSide);
  while (pxPerMm > 1 / 64 && (width * pxPerMm > limit || height * pxPerMm > limit)) pxPerMm /= 2;
  const pxWidth = Math.max(1, Math.ceil(width * pxPerMm));
  const pxHeight = Math.max(1, Math.ceil(height * pxPerMm));
  let mask = '';
  for (const p of all) mask += visible.includes(p) ? '1' : '0';
  return { minX, minY, width, height, pxPerMm, pxWidth, pxHeight, key: `${version}|${pxPerMm}|${mask}` };
}
