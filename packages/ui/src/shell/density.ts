// Density map (CV-23): colours, legend bins and a client-side coverage grid.
//
// The engine's `densityGrid(cell)` (EngineApi, optional, D-46) is the source of truth for the map.
// `densityGridFromBuffer` computes a comparable grid from a 12-byte stitch buffer; the mock engine
// uses it (testing / dev harness), it is not a stitch reference.
//
// Layers = thread area covering a cell / cell area (a 0.4 mm thread every 0.4 mm = 1 layer),
// rounded, at least 1 where a thread covers a sixth of the cell, saturating at 255.

import type { DensityGrid } from '@kasnak/engine-api';
import { buildSegments, decodeStitchBuffer } from '@kasnak/renderer';

/** Visual thread diameter used for coverage (40 wt). */
export const COVERAGE_THREAD_MM = 0.4;
/** Default cell size (mm) asked from the engine. */
export const DENSITY_CELL_MM = 1;
/** The engine keeps grids under about this many cells. */
const MAX_CELLS = 1_000_000;

export function densityGridFromBuffer(buffer: ArrayBuffer | ArrayBufferView, cell: number, threadMm = COVERAGE_THREAD_MM): DensityGrid {
  const segs = buildSegments(decodeStitchBuffer(buffer)).stitches;
  let c = Number.isFinite(cell) && cell > 0 ? cell : DENSITY_CELL_MM;
  if (segs.count === 0) return { origin: { x: 0, y: 0 }, cell: c, cols: 0, rows: 0, layers: new Uint8Array(0) };
  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;
  const xy = segs.coords;
  for (let i = 0; i < segs.count * 4; i += 2) {
    const x = xy[i];
    const y = xy[i + 1];
    if (x < minX) minX = x;
    if (x > maxX) maxX = x;
    if (y < minY) minY = y;
    if (y > maxY) maxY = y;
  }
  const pad = threadMm / 2;
  minX -= pad;
  minY -= pad;
  maxX += pad;
  maxY += pad;
  // Enlarge the cell until the grid stays under MAX_CELLS.
  while (((maxX - minX) / c + 1) * ((maxY - minY) / c + 1) > MAX_CELLS) c *= 1.5;
  const ox = Math.floor(minX / c) * c;
  const oy = Math.floor(minY / c) * c;
  const cols = Math.max(1, Math.ceil((maxX - ox) / c));
  const rows = Math.max(1, Math.ceil((maxY - oy) / c));
  const area = new Float32Array(cols * rows);
  const step = c / 2;
  for (let i = 0; i < segs.count; i++) {
    const x0 = xy[i * 4];
    const y0 = xy[i * 4 + 1];
    const x1 = xy[i * 4 + 2];
    const y1 = xy[i * 4 + 3];
    const len = Math.hypot(x1 - x0, y1 - y0);
    const n = Math.max(1, Math.ceil(len / step));
    const piece = (len / n) * threadMm;
    for (let k = 0; k < n; k++) {
      const t = (k + 0.5) / n;
      const col = Math.floor((x0 + (x1 - x0) * t - ox) / c);
      const row = Math.floor((y0 + (y1 - y0) * t - oy) / c);
      if (col >= 0 && col < cols && row >= 0 && row < rows) area[row * cols + col] += piece;
    }
  }
  const cellArea = c * c;
  const layers = new Uint8Array(cols * rows);
  for (let i = 0; i < area.length; i++) {
    const a = area[i] / cellArea;
    if (a <= 0) continue;
    layers[i] = Math.min(255, Math.max(a >= 1 / 6 ? 1 : 0, Math.round(a)));
  }
  return { origin: { x: ox, y: oy }, cell: c, cols, rows, layers };
}

/** Layer count of the cell under a design point (null outside the grid). */
export function layersAt(grid: DensityGrid, x: number, y: number): number | null {
  const col = Math.floor((x - grid.origin.x) / grid.cell);
  const row = Math.floor((y - grid.origin.y) / grid.cell);
  if (col < 0 || row < 0 || col >= grid.cols || row >= grid.rows) return null;
  return grid.layers[row * grid.cols + col] ?? null;
}

/**
 * Legend bins (layers → colour). Sequential from a calm teal (one layer, normal) through yellow and
 * orange to red (too thick) and a deep purple for heavy pile-ups; text labels and the hover readout
 * carry the meaning too, so it never relies on colour alone.
 */
export const DENSITY_BINS: { min: number; label: string; rgba: [number, number, number, number] }[] = [
  { min: 1, label: '1', rgba: [56, 178, 172, 110] },
  { min: 2, label: '2', rgba: [132, 204, 22, 150] },
  { min: 3, label: '3', rgba: [250, 204, 21, 175] },
  { min: 4, label: '4', rgba: [249, 115, 22, 195] },
  { min: 5, label: '5', rgba: [220, 38, 38, 210] },
  { min: 7, label: '7+', rgba: [126, 34, 206, 225] },
];

/** Colour of a layer count (transparent for 0). */
export function densityColor(layers: number): [number, number, number, number] {
  let out: [number, number, number, number] = [0, 0, 0, 0];
  for (const b of DENSITY_BINS) if (layers >= b.min) out = b.rgba;
  return out;
}

/** RGBA pixels (one per cell, row-major) for drawing the grid into a cols × rows canvas. */
export function densityPixels(grid: DensityGrid): Uint8ClampedArray {
  const px = new Uint8ClampedArray(grid.cols * grid.rows * 4);
  const lut: [number, number, number, number][] = [];
  for (let i = 0; i < 256; i++) lut.push(densityColor(i));
  for (let i = 0; i < grid.cols * grid.rows; i++) {
    const c = lut[grid.layers[i] ?? 0];
    px[i * 4] = c[0];
    px[i * 4 + 1] = c[1];
    px[i * 4 + 2] = c[2];
    px[i * 4 + 3] = c[3];
  }
  return px;
}

/** Summary for the legend: share of stitched cells at 4+ layers ("thick"). */
export function densitySummary(grid: DensityGrid): { stitched: number; thick: number; max: number } {
  let stitched = 0;
  let thick = 0;
  let max = 0;
  for (let i = 0; i < grid.layers.length; i++) {
    const v = grid.layers[i];
    if (!v) continue;
    stitched++;
    if (v >= 4) thick++;
    if (v > max) max = v;
  }
  return { stitched, thick, max };
}
