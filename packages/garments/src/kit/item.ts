// Turns an item definition (outline + drawing function) into a public `Garment`: renders the
// layers in a fixed order and builds the shading mask from the same data.

import type { BoundsMm, Garment, GarmentCategory, GarmentView, LocalizedName, Placement, SizeMm, SvgOptions } from '../types';
import { normalizeColor, tonesFor } from './color';
import { boundsOf, flattenPath, fmt } from './path';
import { Ctx, dropShadow, edgeUnder, G, grain, nextPrefix, P, volume } from './render';

/** Layers an item draws, bottom to top (all optional). */
export interface ItemArt {
  /** Painted right after the base fill: part tints, insides, layers that overlap. */
  base?: string;
  /** Folds and soft shading (clipped to the outline, also used for the shading mask). */
  folds?: string;
  /** Seams, stitching, ribs, hardware. */
  details?: string;
  /** Things lying on top (drawstrings) with their own shadows. */
  over?: string;
}

export interface ItemDef {
  id: string;
  productId: string;
  name: LocalizedName;
  category: GarmentCategory;
  view: GarmentView;
  sizeMm: SizeMm;
  outline: string;
  placements: Placement[];
  defaultColors: string[];
  /** Path casting the drop shadow and carrying the outer edge line (default: the outline). */
  shadowPath?: string;
  /** Drop-shadow blur size in mm (default ≈ 1.4 % of the item's larger side, 3..14). */
  shadow?: number;
  /** Volume light centre (fractions of the item bounds) and strength. */
  light?: { cx?: number; cy?: number; k?: number; rim?: number };
  /** Path whose edges get the soft "turning down" rim shade (default: the outline; false = none). */
  rim?: string | false;
  /** Fabric grain frequency (per mm) and strength. */
  grain?: { fx: number; fy: number; k: number };
  /** Optional luminance mask over the whole drawing (e.g. a fade-out for cropped views). */
  mask?: (ctx: Ctx) => string;
  draw(ctx: Ctx): ItemArt;
}

function render(def: ItemDef, bounds: BoundsMm, fabricColor: string, opts: SvgOptions, maskOnly: boolean): string {
  const hex = normalizeColor(fabricColor);
  if (!hex) throw new TypeError(`@kasnak/garments: not a colour: ${JSON.stringify(fabricColor)}`);
  const { width: w, height: h } = def.sizeMm;
  const ctx = new Ctx(opts.idPrefix ?? nextPrefix(), tonesFor(hex), w, h);
  ctx.outlineClip = ctx.clip(def.outline);
  const art = def.draw(ctx);
  const shading = (def.rim === false ? volume(ctx, bounds, '', def.light) : volume(ctx, bounds, def.rim ?? def.outline, def.light)) + (art.folds ?? '');
  let body: string;
  if (maskOnly) {
    body = G({ 'clip-path': ctx.outlineClip }, shading);
  } else {
    const size = def.shadow ?? Math.min(14, Math.max(3, Math.max(bounds.maxX - bounds.minX, bounds.maxY - bounds.minY) * 0.014));
    body = [
      opts.shadow === false ? '' : dropShadow(ctx, def.shadowPath ?? def.outline, size),
      edgeUnder(ctx, def.shadowPath ?? def.outline, Math.max(0.35, size * 0.06)),
      P(def.outline, { fill: ctx.t.base }),
      art.base ?? '',
      G({ 'clip-path': ctx.outlineClip }, (def.grain ? grain(ctx, bounds, def.grain) : '') + shading),
      art.details ?? '',
      art.over ?? '',
    ].join('');
  }
  if (def.mask) body = G({ mask: def.mask(ctx) }, body);
  return (
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${fmt(w)} ${fmt(h)}" width="${fmt(w)}mm" height="${fmt(h)}mm">` +
    `<defs>${ctx.defs.join('')}</defs>${body}</svg>`
  );
}

export function makeGarment(def: ItemDef): Garment {
  const itemBoundsMm = boundsOf(flattenPath(def.outline));
  return {
    id: def.id,
    productId: def.productId,
    name: def.name,
    category: def.category,
    view: def.view,
    sizeMm: def.sizeMm,
    itemBoundsMm,
    outline: def.outline,
    placements: def.placements,
    defaultColors: def.defaultColors,
    svg: (fabricColor: string, options: SvgOptions = {}) => render(def, itemBoundsMm, fabricColor, options, false),
    shadingMask: (fabricColor = '#9e9e9e', options: SvgOptions = {}) => render(def, itemBoundsMm, fabricColor, options, true),
  };
}
