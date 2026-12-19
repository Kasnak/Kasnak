// The product mock-up for an approval sheet (OU-05, D-37) when the user did not set one up in the
// product preview: the design at true size on the first garment placement it fits (realistic
// render where the edition has it), with the garment's shading, as PNG bytes. The same drawing
// as the product preview's "Export mock-up" (item SVG → stitches through the placement matrix →
// shading mask on the stitches only). Returns null where there is no canvas (tests, very old
// browsers): the report is then made without a mock-up.

import { GARMENTS, getGarment, normalizeColor, placementTransform, type Garment } from '@kasnak/garments';
import type { PatternData } from '@kasnak/engine-api';
import { createRenderer } from '../canvas/renderer';
import { unionRects } from '../lib/geometry';
import { compose, fitBounds, fitMatrix, rectToBounds, type BoundsLike } from '../lib/preview';
import type { Controller } from '../store/controller';

/** The garment (front view of a T-shirt by default) and the first placement the design fits. */
export function autoPlacement(design: BoundsLike, garmentId?: string): { garment: Garment; placement: string; fits: boolean } {
  const garment = (garmentId && getGarment(garmentId)) || GARMENTS[0];
  const fit = garment.placements.find((p) => placementTransform(garment, p.id, design).fits);
  return { garment, placement: (fit ?? garment.placements[0]).id, fits: !!fit };
}

function loadSvg(svg: string): Promise<HTMLImageElement | null> {
  if (typeof Image === 'undefined' || typeof URL.createObjectURL !== 'function') return Promise.resolve(null);
  return new Promise((resolve) => {
    const url = URL.createObjectURL(new Blob([svg], { type: 'image/svg+xml' }));
    const img = new Image();
    img.onload = () => {
      URL.revokeObjectURL(url);
      resolve(img);
    };
    img.onerror = () => {
      URL.revokeObjectURL(url);
      resolve(null);
    };
    img.src = url;
  });
}

export function stitchLayer(pattern: PatternData, area: BoundsLike, ppm: number, realistic: boolean): HTMLCanvasElement | null {
  const bw = area.maxX - area.minX;
  const bh = area.maxY - area.minY;
  const scale = Math.max(0.5, Math.min(ppm, 4096 / Math.max(bw, bh)));
  const w = Math.max(1, Math.round(bw * scale));
  const h = Math.max(1, Math.round(bh * scale));
  const gl = document.createElement('canvas');
  const r = createRenderer(gl);
  try {
    r.resize(w, h, 1);
    r.setPattern(pattern.buffer, pattern.threads.map((t) => t.color));
    r.setView({ centerX: area.minX + bw / 2, centerY: area.minY + bh / 2, zoom: scale });
    r.setOptions({ mode: realistic ? 'realistic' : 'flat', showJumps: false, progress: undefined, background: undefined });
    r.render();
    const out = document.createElement('canvas');
    out.width = w;
    out.height = h;
    const ctx = out.getContext('2d');
    if (!ctx) return null;
    ctx.drawImage(gl, 0, 0, w, h);
    return out;
  } catch {
    return null;
  } finally {
    r.dispose();
  }
}

/** PNG of the design on a garment (`maxPx` on the long side), or null when it cannot be drawn here. */
export async function renderAutoMockup(
  c: Controller,
  opts: { garmentId?: string; colour?: string; maxPx?: number; pattern?: PatternData | null } = {},
): Promise<{ png: Uint8Array; label: string } | null> {
  if (typeof document === 'undefined') return null;
  const s = c.store.getState();
  const pattern = opts.pattern ?? s.pattern;
  const r = unionRects(Object.values(s.bounds));
  if (!pattern || !r) return null;
  const design = rectToBounds(r);
  const { garment, placement } = autoPlacement(design, opts.garmentId);
  const hex = normalizeColor(opts.colour ?? '') ?? garment.defaultColors[0];
  const [base, mask] = await Promise.all([
    loadSvg(garment.svg(hex, { idPrefix: `kmk-${garment.id}` })),
    garment.shadingMask ? loadSvg(garment.shadingMask(hex, { idPrefix: `kmm-${garment.id}` })) : Promise.resolve(null),
  ]);
  if (!base) return null;
  const maxPx = opts.maxPx ?? 1600;
  const b = garment.itemBoundsMm;
  const ppm = maxPx / (1.08 * Math.max(b.maxX - b.minX, b.maxY - b.minY));
  const w = Math.round((b.maxX - b.minX) * ppm * 1.08);
  const h = Math.round((b.maxY - b.minY) * ppm * 1.08);
  const canvas = document.createElement('canvas');
  canvas.width = w;
  canvas.height = h;
  let ctx: CanvasRenderingContext2D | null = null;
  try {
    ctx = canvas.getContext('2d');
  } catch {
    ctx = null;
  }
  if (!ctx || typeof canvas.toBlob !== 'function') return null;
  const margin = 0.04 * Math.max(b.maxX - b.minX, b.maxY - b.minY);
  const fit = fitBounds({ minX: b.minX - margin, minY: b.minY - margin, maxX: b.maxX + margin, maxY: b.maxY + margin }, w, h, 0);
  ctx.fillStyle = '#ffffff';
  ctx.fillRect(0, 0, w, h);
  ctx.drawImage(base, fit.ox, fit.oy, garment.sizeMm.width * fit.zoom, garment.sizeMm.height * fit.zoom);
  const m = compose(fitMatrix(fit), placementTransform(garment, placement, design).matrix);
  const area = { minX: design.minX - 2, minY: design.minY - 2, maxX: design.maxX + 2, maxY: design.maxY + 2 };
  const img = stitchLayer(pattern, area, Math.hypot(m[0], m[1]), c.engine.features.realisticRender);
  if (img) {
    const layer = document.createElement('canvas');
    layer.width = w;
    layer.height = h;
    const l = layer.getContext('2d');
    if (l) {
      l.setTransform(...m);
      l.drawImage(img, area.minX, area.minY, area.maxX - area.minX, area.maxY - area.minY);
      if (mask) {
        l.setTransform(1, 0, 0, 1, 0, 0);
        l.globalCompositeOperation = 'source-atop';
        l.globalAlpha = 0.85;
        l.drawImage(mask, fit.ox, fit.oy, garment.sizeMm.width * fit.zoom, garment.sizeMm.height * fit.zoom);
      }
      ctx.drawImage(layer, 0, 0);
    }
  }
  const blob = await new Promise<Blob | null>((res) => canvas.toBlob(res, 'image/png'));
  if (!blob) return null;
  const lang = s.language === 'tr' ? 'tr' : 'en';
  const place = garment.placements.find((p) => p.id === placement);
  return { png: new Uint8Array(await blob.arrayBuffer()), label: `${garment.name[lang]} · ${place?.name[lang] ?? placement}` };
}

/** The product preview's "Use on the approval sheet": keep its mock-up for the next approval sheet and open the report dialog. */
export function sendMockupToApproval(c: Controller, png: Uint8Array, label: string): void {
  const s = c.store.getState();
  c.store.setState({ production: { ...s.production, mockup: { png, label } } });
  c.openDialog({ kind: 'production', view: { id: 'report', kind: 'approval' } });
}
