// Snap to the edges of the tracing image (closed / open shape tools, Reshape).
//
// The backdrop image is decoded once per asset (engine.getAsset → ImageBitmap → canvas, at most
// EDGE_MAX_SIDE px on the long side) and turned into an edge map: luminance (transparent pixels
// count as white) → 3×3 Gaussian blur → Sobel gradient → non-maximum suppression (thin ridges)
// → small adaptive threshold. The work runs in row chunks that yield to the browser, so a
// 2000 px image never blocks the pointer. Snapping searches the edge pixels within a screen
// radius of the pointer and takes the strongest one, favouring nearer pixels.

import type { Backdrop, Point } from '@kasnak/engine-api';
import { toLocal } from '../lib/backdrop';
import type { ToolContext } from './types';

export interface EdgeMap {
  width: number;
  height: number;
  /** Edge strength 0..255 on 1 px ridges (0 = no edge). */
  mag: Uint8Array;
}

export interface RgbaImage {
  width: number;
  height: number;
  /** RGBA, row-major. */
  data: Uint8ClampedArray | Uint8Array;
}

/** Long side of the decoded image used for the edge map. */
export const EDGE_MAX_SIDE = 2048;
/** Default snap radius (screen px). */
export const EDGE_SNAP_PX = 10;

const ROWS_PER_SLICE = 96;

const yieldToBrowser = () => new Promise<void>((r) => setTimeout(r, 0));

/** Edge map of an RGBA image; yields every few rows unless `sync`. */
export async function computeEdgeMap(img: RgbaImage, sync = false): Promise<EdgeMap> {
  const { width: w, height: h, data } = img;
  const n = w * h;
  const gray = new Float32Array(n);
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      const i = y * w + x;
      const o = i * 4;
      const a = data[o + 3] / 255;
      const lum = 0.299 * data[o] + 0.587 * data[o + 1] + 0.114 * data[o + 2];
      gray[i] = a * lum + (1 - a) * 255;
    }
    if (!sync && y % ROWS_PER_SLICE === ROWS_PER_SLICE - 1) await yieldToBrowser();
  }
  // Separable 1-2-1 blur (edges clamp).
  const tmp = new Float32Array(n);
  const blur = new Float32Array(n);
  for (let y = 0; y < h; y++) {
    const r = y * w;
    for (let x = 0; x < w; x++) {
      const l = gray[r + Math.max(0, x - 1)];
      const c = gray[r + x];
      const rr = gray[r + Math.min(w - 1, x + 1)];
      tmp[r + x] = (l + 2 * c + rr) / 4;
    }
  }
  for (let y = 0; y < h; y++) {
    const up = Math.max(0, y - 1) * w;
    const r = y * w;
    const dn = Math.min(h - 1, y + 1) * w;
    for (let x = 0; x < w; x++) blur[r + x] = (tmp[up + x] + 2 * tmp[r + x] + tmp[dn + x]) / 4;
    if (!sync && y % ROWS_PER_SLICE === ROWS_PER_SLICE - 1) await yieldToBrowser();
  }
  // Sobel magnitude + direction bin (0: horizontal gradient, 1: 45°, 2: vertical, 3: 135°).
  const mag = new Float32Array(n);
  const dir = new Uint8Array(n);
  let max = 0;
  for (let y = 1; y < h - 1; y++) {
    for (let x = 1; x < w - 1; x++) {
      const i = y * w + x;
      const tl = blur[i - w - 1];
      const t = blur[i - w];
      const tr = blur[i - w + 1];
      const l = blur[i - 1];
      const r = blur[i + 1];
      const bl = blur[i + w - 1];
      const b = blur[i + w];
      const br = blur[i + w + 1];
      const gx = tr + 2 * r + br - tl - 2 * l - bl;
      const gy = bl + 2 * b + br - tl - 2 * t - tr;
      const m = Math.hypot(gx, gy) / 4;
      mag[i] = m;
      if (m > max) max = m;
      let a = Math.atan2(gy, gx);
      if (a < 0) a += Math.PI;
      dir[i] = Math.round(a / (Math.PI / 4)) % 4;
    }
    if (!sync && y % ROWS_PER_SLICE === ROWS_PER_SLICE - 1) await yieldToBrowser();
  }
  // Non-maximum suppression along the gradient + threshold.
  const out = new Uint8Array(n);
  const thr = Math.max(6, max * 0.06);
  const off = [1, w + 1, w, w - 1];
  for (let y = 1; y < h - 1; y++) {
    for (let x = 1; x < w - 1; x++) {
      const i = y * w + x;
      const m = mag[i];
      if (m < thr) continue;
      const k = off[dir[i]];
      if (m < mag[i - k] || m < mag[i + k]) continue;
      out[i] = Math.min(255, Math.round(m));
    }
    if (!sync && y % ROWS_PER_SLICE === ROWS_PER_SLICE - 1) await yieldToBrowser();
  }
  return { width: w, height: h, mag: out };
}

/**
 * The strongest edge pixel within `r` px of (x, y) (image pixel coordinates, pixel centres at
 * i + 0.5), favouring nearer pixels; null when there is none.
 */
export function findEdge(map: EdgeMap, x: number, y: number, r: number): { x: number; y: number; strength: number } | null {
  if (!(r > 0)) return null;
  const { width: w, height: h, mag } = map;
  // Large radii (zoomed far out) are sampled with a stride so a search stays ~ 64² pixels.
  const step = Math.max(1, Math.ceil(r / 32));
  const x0 = Math.max(0, Math.floor(x - r));
  const x1 = Math.min(w - 1, Math.ceil(x + r));
  const y0 = Math.max(0, Math.floor(y - r));
  const y1 = Math.min(h - 1, Math.ceil(y + r));
  const r2 = r * r;
  let best = -1;
  let bx = 0;
  let by = 0;
  let bs = 0;
  for (let j = y0; j <= y1; j += step) {
    const dy = j + 0.5 - y;
    const row = j * w;
    for (let i = x0; i <= x1; i += step) {
      let m = mag[row + i];
      let ii = i;
      let jj = j;
      if (step > 1) {
        // strongest pixel of the stride cell
        for (let v = j; v < Math.min(h, j + step); v++)
          for (let u = i; u < Math.min(w, i + step); u++) {
            const q = mag[v * w + u];
            if (q > m) {
              m = q;
              ii = u;
              jj = v;
            }
          }
      }
      if (!m) continue;
      const dx = ii + 0.5 - x;
      const ddy = step > 1 ? jj + 0.5 - y : dy;
      const dd = dx * dx + ddy * ddy;
      if (dd > r2) continue;
      const score = m * (1 - 0.6 * (dd / r2));
      if (score > best) {
        best = score;
        bx = ii + 0.5;
        by = jj + 0.5;
        bs = m;
      }
    }
  }
  if (best < 0) return null;
  // Sub-pixel: centroid with the row / column neighbours (a step edge between two pixel columns
  // leaves a 2 px ridge; this puts the snap on the boundary between them).
  const ci = Math.floor(bx);
  const cj = Math.floor(by);
  const at = (u: number, v: number) => (u >= 0 && v >= 0 && u < w && v < h ? mag[v * w + u] : 0);
  const c = at(ci, cj);
  const l = at(ci - 1, cj);
  const rr = at(ci + 1, cj);
  const u = at(ci, cj - 1);
  const d = at(ci, cj + 1);
  const sx = l && rr ? 0 : (rr - l) / (l + c + rr);
  const sy = u && d ? 0 : (d - u) / (u + c + d);
  return { x: bx + sx, y: by + sy, strength: bs };
}

// ----- backdrop placement ↔ edge map pixels ------------------------------------------------------

/** Design point → edge-map pixel coordinates. */
export function worldToImagePx(b: Backdrop, map: { width: number; height: number }, p: Point): Point {
  const l = toLocal(b, p);
  return { x: (l.x / b.width + 0.5) * map.width, y: (l.y / b.height + 0.5) * map.height };
}

/** Edge-map pixel coordinates → design point. */
export function imagePxToWorld(b: Backdrop, map: { width: number; height: number }, q: Point): Point {
  const lx = (q.x / map.width - 0.5) * b.width;
  const ly = (q.y / map.height - 0.5) * b.height;
  const r = (b.rotation_deg * Math.PI) / 180;
  const c = Math.cos(r);
  const s = Math.sin(r);
  return { x: b.center.x + c * lx - s * ly, y: b.center.y + s * lx + c * ly };
}

/** Snap a design point to the backdrop's edge map (radius in design mm); null = no edge near. */
export function snapToEdge(b: Backdrop, map: EdgeMap, p: Point, radiusMm: number): Point | null {
  if (!(b.width > 0 && b.height > 0)) return null;
  const q = worldToImagePx(b, map, p);
  const pxPerMm = Math.max(map.width / b.width, map.height / b.height);
  const hit = findEdge(map, q.x, q.y, radiusMm * pxPerMm);
  return hit ? imagePxToWorld(b, map, hit) : null;
}

// ----- per-asset cache --------------------------------------------------------------------------

const maps = new Map<string, EdgeMap | null>();
const loading = new Map<string, Promise<EdgeMap | null>>();

/** Tests / callers that already have pixels: use this edge map for `asset`. */
export function primeEdgeMap(asset: string, map: EdgeMap | null): void {
  maps.set(asset, map);
  loading.delete(asset);
}

export function clearEdgeMaps(): void {
  maps.clear();
  loading.clear();
  pixels.clear();
  pixLoading.clear();
}

// Decoded pixels per asset (shared by edge snapping and the eyedropper, CO-03).
const pixels = new Map<string, RgbaImage | null>();
const pixLoading = new Map<string, Promise<RgbaImage | null>>();

/** Tests: use these pixels for `asset`. */
export function primePixels(asset: string, img: RgbaImage | null): void {
  pixels.set(asset, img);
  pixLoading.delete(asset);
}

function loadPixels(ctx: ToolContext, asset: string): Promise<RgbaImage | null> {
  if (pixels.has(asset)) return Promise.resolve(pixels.get(asset) ?? null);
  let job = pixLoading.get(asset);
  if (!job) {
    const engine = ctx.controller.engine;
    const started: Promise<RgbaImage | null> = (async () => {
      try {
        if (!engine.getAsset) return null;
        return await decodeAsset(await engine.getAsset(asset));
      } catch {
        return null;
      }
    })().then((img) => {
      if (pixLoading.get(asset) === started) {
        pixels.set(asset, img);
        pixLoading.delete(asset);
      }
      return img;
    });
    job = started;
    pixLoading.set(asset, job);
  }
  return job;
}

/** The decoded pixels of `asset` when ready (≤ EDGE_MAX_SIDE px); otherwise starts decoding and returns null. */
export function pixelsFor(ctx: ToolContext, asset: string, onReady?: () => void): RgbaImage | null {
  if (pixels.has(asset)) return pixels.get(asset) ?? null;
  void loadPixels(ctx, asset).then(() => onReady?.());
  return null;
}

async function decodeAsset(bytes: Uint8Array): Promise<RgbaImage | null> {
  if (typeof createImageBitmap !== 'function') return null;
  const bmp = await createImageBitmap(new Blob([bytes as BlobPart]));
  const s = Math.min(1, EDGE_MAX_SIDE / Math.max(bmp.width, bmp.height, 1));
  const w = Math.max(1, Math.round(bmp.width * s));
  const h = Math.max(1, Math.round(bmp.height * s));
  let g: OffscreenCanvasRenderingContext2D | CanvasRenderingContext2D | null = null;
  if (typeof OffscreenCanvas !== 'undefined') g = new OffscreenCanvas(w, h).getContext('2d');
  else if (typeof document !== 'undefined') {
    const c = document.createElement('canvas');
    c.width = w;
    c.height = h;
    g = c.getContext('2d');
  }
  if (!g) return null;
  g.drawImage(bmp, 0, 0, w, h);
  bmp.close?.();
  return g.getImageData(0, 0, w, h);
}

/**
 * The edge map of `asset` when ready; otherwise starts building it (once) and returns null.
 * `onReady` runs when a build started by this call finishes.
 */
export function edgeMapFor(ctx: ToolContext, asset: string, onReady?: () => void): EdgeMap | null {
  if (maps.has(asset)) return maps.get(asset) ?? null;
  if (!loading.has(asset)) {
    const job = (async () => {
      try {
        const img = await loadPixels(ctx, asset);
        return img ? await computeEdgeMap(img) : null;
      } catch {
        return null;
      }
    })().then((m) => {
      if (loading.get(asset) === job) {
        maps.set(asset, m);
        loading.delete(asset);
        onReady?.();
      }
      return m;
    });
    loading.set(asset, job);
  }
  return null;
}

/** The visible tracing image when "Snap to image edges" applies (prefs on, image shown). */
export function snapBackdrop(ctx: ToolContext): Backdrop | null {
  const s = ctx.state();
  const b = s.design?.backdrop;
  if (!b || !b.visible || !s.tracePrefs.snapEdges) return null;
  return b;
}

/** Snap `world` to the nearest strong image edge within `radiusPx` screen px (null = none). */
export function snapWorldToEdge(ctx: ToolContext, world: Point, radiusPx = EDGE_SNAP_PX, onReady?: () => void): Point | null {
  const b = snapBackdrop(ctx);
  if (!b) return null;
  const map = edgeMapFor(ctx, b.asset, onReady);
  if (!map) return null;
  return snapToEdge(b, map, world, ctx.px(radiusPx));
}
