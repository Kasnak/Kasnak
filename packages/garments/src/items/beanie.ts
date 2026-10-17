// Cuffed rib-knit beanie laid flat, adult one-size: 210 mm wide, 236 mm tall with a 78 mm
// turned-up cuff.

import { colors } from '../palette';
import { makeGarment } from '../kit/item';
import { fmt, pathD, polyD, symPath } from '../kit/path';
import { dark, edgeLine, folds, G, light, P, type Ctx } from '../kit/render';

const W = 260;
const H = 286;
const CX = 130;
const CUFF_TOP = 184;

const outline = symPath(CX, [CX, 24], [
  { c1: [192, 24], c2: [233, 30], to: [234, 82] },
  { to: [235, CUFF_TOP - 2] },
  { c1: [238, CUFF_TOP - 1], c2: [239, CUFF_TOP + 2], to: [239, CUFF_TOP + 6] },
  { to: [239, 252] },
  { c1: [239, 260], to: [231, 260] },
  { to: [CX, 261] },
]);

const cuffTopRun = pathD([18, CUFF_TOP + 1], [{ c1: [80, CUFF_TOP - 3], c2: [180, CUFF_TOP + 4], to: [242, CUFF_TOP]}]);

function knit(ctx: Ctx): string {
  const t = ctx.t;
  let dk = '';
  let lt = '';
  const step = 4.4;
  // body ribs gather towards the crown
  for (let x = 28; x <= 232; x += step) {
    const xt = CX + (x - CX) * 0.8;
    dk += `M${fmt(x)} ${CUFF_TOP}Q${fmt(x)} 70 ${fmt(xt)} 18`;
    const xl = x + step * 0.45;
    const xlt = CX + (xl - CX) * 0.8;
    lt += `M${fmt(xl)} ${CUFF_TOP}Q${fmt(xl)} 70 ${fmt(xlt)} 18`;
  }
  // cuff ribs
  for (let x = 22; x <= 238; x += step) {
    dk += `M${fmt(x)} ${CUFF_TOP}L${fmt(x)} 262`;
    lt += `M${fmt(x + step * 0.45)} ${CUFF_TOP}L${fmt(x + step * 0.45)} 262`;
  }
  return G(
    { 'clip-path': ctx.outlineClip },
    P(dk, { fill: 'none', stroke: '#000', 'stroke-opacity': t.sA(0.5), 'stroke-width': 1.4, filter: ctx.blur(0.4) }) +
      P(lt, { fill: 'none', stroke: '#fff', 'stroke-opacity': t.hA(0.7), 'stroke-width': 1.1, filter: ctx.blur(0.3) }),
  );
}

function cuff(ctx: Ctx): string {
  const t = ctx.t;
  let out = '';
  // body disappears under the fold: soft occlusion above the fold line
  out += G({ 'clip-path': ctx.outlineClip }, P(cuffTopRun, { fill: 'none', stroke: '#000', 'stroke-opacity': t.sA(1.3), 'stroke-width': 7, filter: ctx.blur(2.2), transform: 'translate(0 -3)' }));
  // rounded fold of the cuff: highlight just below the edge
  out += G({ 'clip-path': ctx.outlineClip }, P(cuffTopRun, { fill: 'none', stroke: '#fff', 'stroke-opacity': t.hA(1.4), 'stroke-width': 6, filter: ctx.blur(1.8), transform: 'translate(0 4)' }));
  out += G({ 'clip-path': ctx.outlineClip }, edgeLine(ctx, cuffTopRun, 0.8));
  // the cuff bottom (folded edge of the hat) is slightly rounded too
  out += G({ 'clip-path': ctx.outlineClip }, dark(ctx, polyD([[10, 254], [250, 254], [250, 266], [10, 266]], true), 0.6, 3));
  out += light(ctx, polyD([[40, 200], [220, 200], [220, 240], [40, 240]], true), 0.3, 12);
  return out;
}

export const beanieFront = makeGarment({
  id: 'beanie-front',
  productId: 'beanie',
  name: { en: 'Beanie (front)', tr: 'Bere (ön)' },
  category: 'headwear',
  view: 'front',
  sizeMm: { width: W, height: H },
  outline,
  defaultColors: colors('black', 'heather-grey', 'navy', 'burgundy', 'forest-green', 'orange', 'natural', 'red', 'charcoal'),
  shadow: 4,
  light: { cx: 0.42, cy: 0.35, k: 0.8 },
  placements: [
    { id: 'cuff', name: { en: 'Cuff (front)', tr: 'Katlama (ön)' }, center: { x: CX, y: 222 }, maxSize: { width: 100, height: 45 } },
    { id: 'front', name: { en: 'Front (above the cuff)', tr: 'Ön (katlamanın üstü)' }, center: { x: CX, y: 126 }, maxSize: { width: 110, height: 70 } },
  ],
  draw(ctx) {
    return {
      base: knit(ctx),
      folds: folds(ctx, (x, y) => [x, y], [
        [40, 120, 220, 112, 8, -6, 0.35, 'f'],
        [CX - 60, 40, CX - 20, 70, 6, 4, 0.35, 'f'],
        [CX + 60, 40, CX + 22, 72, 6, -4, 0.35, 'r'],
      ]),
      details: cuff(ctx),
    };
  },
});

