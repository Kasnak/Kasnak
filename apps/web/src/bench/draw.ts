// Canvas 2D drawing of the binary stitch buffer (docs/contracts.md) for the test bench.

import type { Rect } from '@kasnak/engine-api';

export interface View {
  centerX: number;
  centerY: number;
  /** CSS px per mm. */
  zoom: number;
}

export interface Decoded {
  x: Float32Array;
  y: Float32Array;
  kind: Uint8Array;
  block: Uint32Array;
  count: number;
}

export function decode(buffer: ArrayBuffer): Decoded {
  const count = Math.floor(buffer.byteLength / 12);
  const f = new Float32Array(buffer, 0, count * 3);
  const u = new Uint32Array(buffer, 0, count * 3);
  const x = new Float32Array(count);
  const y = new Float32Array(count);
  const kind = new Uint8Array(count);
  const block = new Uint32Array(count);
  for (let i = 0; i < count; i++) {
    x[i] = f[i * 3];
    y[i] = f[i * 3 + 1];
    const flags = u[i * 3 + 2];
    kind[i] = flags & 0xff;
    block[i] = flags >>> 8;
  }
  return { x, y, kind, block, count };
}

export function bounds(d: Decoded): Rect | null {
  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;
  for (let i = 0; i < d.count; i++) {
    if (d.kind[i] > 1) continue; // only stitches and jumps move
    minX = Math.min(minX, d.x[i]);
    minY = Math.min(minY, d.y[i]);
    maxX = Math.max(maxX, d.x[i]);
    maxY = Math.max(maxY, d.y[i]);
  }
  return minX <= maxX ? { min: { x: minX, y: minY }, max: { x: maxX, y: maxY } } : null;
}

/** View that fits `r` (plus a margin) into a canvas of `w` × `h` CSS px. */
export function fit(r: Rect, w: number, h: number): View {
  const rw = Math.max(r.max.x - r.min.x, 1);
  const rh = Math.max(r.max.y - r.min.y, 1);
  const zoom = Math.min((w * 0.9) / rw, (h * 0.9) / rh);
  return { centerX: (r.min.x + r.max.x) / 2, centerY: (r.min.y + r.max.y) / 2, zoom: Math.max(zoom, 0.05) };
}

export function toScreen(v: View, w: number, h: number, x: number, y: number): [number, number] {
  return [(x - v.centerX) * v.zoom + w / 2, (y - v.centerY) * v.zoom + h / 2];
}

export function toWorld(v: View, w: number, h: number, sx: number, sy: number): { x: number; y: number } {
  return { x: (sx - w / 2) / v.zoom + v.centerX, y: (sy - h / 2) / v.zoom + v.centerY };
}

/** Draw stitches: a stitch command sews from the previous position to its own. */
export function drawStitches(
  ctx: CanvasRenderingContext2D,
  d: Decoded,
  colorOf: (block: number) => string,
  v: View,
  w: number,
  h: number,
  options: { showJumps: boolean; lineWidth: number },
): void {
  ctx.lineCap = 'round';
  ctx.lineJoin = 'round';
  let px = NaN;
  let py = NaN;
  let currentBlock = -1;
  let open = false;
  const flush = () => {
    if (open) ctx.stroke();
    open = false;
  };
  ctx.lineWidth = options.lineWidth;
  for (let i = 0; i < d.count; i++) {
    const k = d.kind[i];
    if (k > 1) continue;
    const [sx, sy] = toScreen(v, w, h, d.x[i], d.y[i]);
    if (k === 0 && !Number.isNaN(px)) {
      if (d.block[i] !== currentBlock || !open) {
        flush();
        currentBlock = d.block[i];
        ctx.strokeStyle = colorOf(currentBlock);
        ctx.beginPath();
        ctx.moveTo(px, py);
        open = true;
      }
      ctx.lineTo(sx, sy);
    } else if (k === 1) {
      flush();
      if (options.showJumps && !Number.isNaN(px)) {
        ctx.save();
        ctx.setLineDash([3, 3]);
        ctx.lineWidth = 1;
        ctx.strokeStyle = 'rgba(120,120,120,0.6)';
        ctx.beginPath();
        ctx.moveTo(px, py);
        ctx.lineTo(sx, sy);
        ctx.stroke();
        ctx.restore();
        ctx.lineWidth = options.lineWidth;
      }
    }
    px = sx;
    py = sy;
  }
  flush();
}
