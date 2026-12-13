// Final look: stitch rasters and the woven fabric (drawn in code, no image assets).
//
// StitchRaster renders the design's stitches (realistic on desktop, flat with thread shading on
// the web) into 2D canvases with one offscreen renderer; with `spread` on (the final product,
// D-96) fill and satin rows close up as sewn thread does. Each slot keeps one raster: `base` (the
// whole design at a moderate resolution, drawn scaled while zooming), `detail` (the visible part
// at screen resolution, rendered once zooming stops) and `export`. `schedule` debounces a render
// so wheel zooming and dragging never wait for the renderer.

import type { PatternData } from '@kasnak/engine-api';
import type { FabricPiece } from '@kasnak/renderer';
import { createRenderer, type StitchRenderer } from '../../canvas/renderer';
import { FLAT_THREAD_SHADING } from '../../shell/display';
import type { BoundsLike, Fit } from '../../lib/preview';

export type RasterMode = 'flat' | 'realistic';
export type RasterSlot = 'base' | 'detail' | 'export';

export interface Raster {
  canvas: HTMLCanvasElement;
  /** Design mm covered by the canvas. */
  area: BoundsLike;
  /** Canvas px per design mm. */
  ppm: number;
  pattern: PatternData;
  mode: RasterMode;
  spread: boolean;
  key: string;
}

/** Largest raster side (px). */
const MAX_PX = 4096;

const areaKey = (a: BoundsLike) => [a.minX, a.minY, a.maxX, a.maxY].map((v) => v.toFixed(1)).join(',');

/** The px per mm a raster of `area` really gets for `wanted` (size cap). */
export function rasterPpm(area: BoundsLike, wanted: number): number {
  return Math.max(0.5, Math.min(wanted, MAX_PX / Math.max(area.maxX - area.minX, area.maxY - area.minY)));
}

export class StitchRaster {
  private glCanvas: HTMLCanvasElement | null = null;
  private renderer: StitchRenderer | null = null;
  private uploaded: PatternData | null = null;
  private fabricsSent: readonly FabricPiece[] | null = null;
  private slots = new Map<RasterSlot, Raster>();
  private pending = new Map<RasterSlot, { key: string; timer: ReturnType<typeof setTimeout> }>();
  /** Appliqué fabric under the stitches (realistic render). */
  fabrics: readonly FabricPiece[] | null = null;
  /** Spread bands: rows of fills and satins closed up (the final product, D-96). */
  spread = false;

  /** The slot's raster when it was made for this pattern, mode and spread. */
  get(slot: RasterSlot, pattern: PatternData, mode: RasterMode): Raster | null {
    const r = this.slots.get(slot);
    return r && r.pattern === pattern && r.mode === mode && r.spread === this.spread ? r : null;
  }

  /** Render now; the same pattern, mode, area and scale come back from the cache. */
  render(slot: RasterSlot, pattern: PatternData, area: BoundsLike, pxPerMm: number, mode: RasterMode): Raster | null {
    if (typeof document === 'undefined') return null;
    const ppm = rasterPpm(area, pxPerMm);
    const key = `${areaKey(area)}|${ppm.toFixed(2)}`;
    const old = this.get(slot, pattern, mode);
    if (old?.key === key) return old;
    const bw = area.maxX - area.minX;
    const bh = area.maxY - area.minY;
    const w = Math.max(1, Math.round(bw * ppm));
    const h = Math.max(1, Math.round(bh * ppm));
    if (!this.glCanvas) {
      this.glCanvas = document.createElement('canvas');
      this.renderer = createRenderer(this.glCanvas);
    }
    const r = this.renderer!;
    r.resize(w, h, 1);
    if (this.uploaded !== pattern) {
      r.setPattern(pattern.buffer, pattern.threads.map((th) => th.color));
      this.uploaded = pattern;
    }
    const fabrics = mode === 'realistic' && this.fabrics?.length ? this.fabrics : null;
    if (fabrics !== this.fabricsSent) {
      r.setFabrics(fabrics);
      this.fabricsSent = fabrics;
    }
    r.setView({ centerX: area.minX + bw / 2, centerY: area.minY + bh / 2, zoom: ppm });
    r.setOptions({ mode, showJumps: false, progress: undefined, background: undefined, flatShading: mode === 'flat' ? FLAT_THREAD_SHADING : 0, spread: this.spread });
    r.render();
    const out = this.slots.get(slot)?.canvas ?? document.createElement('canvas');
    out.width = w;
    out.height = h;
    let ctx: CanvasRenderingContext2D | null = null;
    try {
      ctx = out.getContext('2d');
    } catch {
      ctx = null;
    }
    if (!ctx) return null;
    ctx.clearRect(0, 0, w, h);
    ctx.drawImage(this.glCanvas, 0, 0, w, h);
    const made: Raster = { canvas: out, area, ppm, pattern, mode, spread: this.spread, key };
    this.slots.set(slot, made);
    return made;
  }

  /** Render after `delay` ms unless asked for another one first; `done` runs when it is ready. */
  schedule(slot: RasterSlot, pattern: PatternData, area: BoundsLike, pxPerMm: number, mode: RasterMode, done: () => void, delay = 150): void {
    const key = `${areaKey(area)}|${rasterPpm(area, pxPerMm).toFixed(2)}`;
    if (this.get(slot, pattern, mode)?.key === key) return; // made already: never loop
    const p = this.pending.get(slot);
    if (p?.key === `${key}|${mode}|${this.spread}`) return;
    if (p) clearTimeout(p.timer);
    const timer = setTimeout(() => {
      this.pending.delete(slot);
      if (this.render(slot, pattern, area, pxPerMm, mode)) done();
    }, delay);
    this.pending.set(slot, { key: `${key}|${mode}|${this.spread}`, timer });
  }

  dispose(): void {
    for (const p of this.pending.values()) clearTimeout(p.timer);
    this.pending.clear();
    this.renderer?.dispose();
    this.renderer = null;
    this.glCanvas = null;
    this.uploaded = null;
    this.fabricsSent = null;
    this.slots.clear();
  }
}

/** Thread pitch of the drawn fabric (mm): a medium plain weave. */
const PITCH_MM = 0.45;
let weaveTile: HTMLCanvasElement | null = null;

/** One plain-weave repeat (2 × 2 threads, 16 px each): warp and weft alternate on top. */
function weave(): HTMLCanvasElement | null {
  if (weaveTile) return weaveTile;
  const tile = document.createElement('canvas');
  tile.width = tile.height = 32;
  const g = tile.getContext('2d');
  if (!g) return null;
  for (let i = 0; i < 2; i++) {
    for (let j = 0; j < 2; j++) {
      const x = i * 16;
      const y = j * 16;
      const warp = (i + j) % 2 === 0;
      // Dark between the threads, a soft highlight on the crown of the thread on top.
      const grad = warp ? g.createLinearGradient(x, 0, x + 16, 0) : g.createLinearGradient(0, y, 0, y + 16);
      grad.addColorStop(0, 'rgba(0,0,0,0.45)');
      grad.addColorStop(0.5, 'rgba(255,255,255,0.3)');
      grad.addColorStop(1, 'rgba(0,0,0,0.45)');
      g.fillStyle = grad;
      g.fillRect(x, y, 16, 16);
    }
  }
  weaveTile = tile;
  return tile;
}

/**
 * Fabric in `colour` under the whole w×h canvas, its weave fixed to the design (`fit` maps design
 * mm to canvas px), so it zooms and pans with the stitches; a soft light falls off to the edges.
 */
export function drawFabric(ctx: CanvasRenderingContext2D, w: number, h: number, colour: string, fit: Fit): void {
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  ctx.fillStyle = colour;
  ctx.fillRect(0, 0, w, h);
  const tile = weave();
  // The weave fades out while a thread is under ~2 px (it would only shimmer).
  const threadPx = PITCH_MM * fit.zoom;
  const strength = Math.min(1, Math.max(0, (threadPx - 1.5) / 4)) * 0.35;
  if (tile && strength > 0 && typeof DOMMatrix !== 'undefined') {
    const pat = ctx.createPattern(tile, 'repeat');
    if (pat) {
      const s = (2 * PITCH_MM * fit.zoom) / 32;
      pat.setTransform(new DOMMatrix([s, 0, 0, s, fit.ox, fit.oy]));
      ctx.globalAlpha = strength;
      ctx.fillStyle = pat;
      ctx.fillRect(0, 0, w, h);
      ctx.globalAlpha = 1;
    }
  }
  const light = ctx.createRadialGradient(w / 2, h * 0.4, 0, w / 2, h * 0.4, Math.hypot(w, h) * 0.6);
  light.addColorStop(0, 'rgba(255,255,255,0.06)');
  light.addColorStop(1, 'rgba(0,0,0,0.16)');
  ctx.fillStyle = light;
  ctx.fillRect(0, 0, w, h);
}
