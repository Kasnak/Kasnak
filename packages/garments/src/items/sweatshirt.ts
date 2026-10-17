// Crew-neck sweatshirt, adult M laid flat: raglan sleeves, rib collar with a V insert, rib cuffs
// and hem band. Chest 560 mm, length 695 mm from the HPS.

import { colors } from '../palette';
import { makeGarment } from '../kit/item';
import { bend, pathD, polyD } from '../kit/path';
import { crewFront, cuffs, hemBand, sleevePlacement } from '../kit/parts';
import { edgeLine, folds, groove, P, ribQuad, stitch, type Ctx, type FoldSpec } from '../kit/render';
import { buildTop } from '../kit/top';
import { PLACEMENT_NAMES } from './tshirt';

const W = 1320;
const H = 765;
const CX = 660;
const Y0 = 32;
const BAND_TOP = 622;

const g = buildTop({
  cx: CX,
  y0: Y0,
  neckHalf: 94,
  neck: { kind: 'dip', depth: 14 },
  shoulder: [262, 58],
  shoulderBulge: 12,
  sleeve: { angle: 52, length: 540, end: 126, capBulge: 9, underBulge: -6 },
  cuff: { length: 70, end: 95 },
  armpit: [282, 284],
  lower: [
    bend([282, 284], [280, 592], -2),
    { c1: [280, 608], c2: [266, 616], to: [263, BAND_TOP] },
    { to: [263, 686] },
    { c1: [263, 692], to: [257, 692] },
    { c1: [150, 694], c2: [60, 695], to: [0, 695] },
  ],
});
const R = g.R;

function raglan(ctx: Ctx): string {
  let out = '';
  for (const s of [1, -1]) {
    const a = R(72 * s, 64);
    const b = R(282 * s, 284);
    const d = pathD(a, [bend(a, b, s * 16)]);
    const d2 = pathD(R(66 * s, 70), [bend(R(66 * s, 70), R(276 * s, 290), s * 16)]);
    out += groove(ctx, d, { w: 1.1, dx: -0.6 * s }) + stitch(ctx, d2, { w: 0.65 });
  }
  return out;
}

function vInsert(ctx: Ctx): string {
  const t = ctx.t;
  const d = polyD([R(-15, 94), R(15, 94), R(0, 122)], true);
  let out = P(d, { fill: t.base });
  out += ribQuad(ctx, R(-15, 94), R(15, 94), R(-1, 122), R(1, 122), 2.6, 0.5);
  out += edgeLine(ctx, d, 0.7);
  out += stitch(ctx, polyD([R(-20, 94), R(0, 128), R(20, 94)]), { w: 0.65 });
  return out;
}

const FOLDS: FoldSpec[] = [
  [274, 300, 160, 380, 9, 10, 0.45, 'f'],
  [-274, 302, -166, 372, 8, -9, 0.42, 'r'],
  [-170, 240, 150, 232, 120, -10, 0.4, 'l'],
  [-250, 500, -20, 470, 10, -12, 0.4, 'f'],
  [40, 540, 250, 520, 9, -8, 0.35, 'f'],
  [-240, 565, -228, 618, 7, 2, 0.35, 'f'],
  [-120, 575, -112, 618, 6, -2, 0.3, 'r'],
  [210, 562, 202, 618, 7, -2, 0.35, 'r'],
  // sleeves (right, then left)
  [330, 260, 400, 220, 8, 4, 0.45, 'f'],
  [400, 380, 470, 330, 9, -4, 0.5, 'f'],
  [450, 470, 520, 430, 7, 4, 0.4, 'f'],
  [-330, 262, -398, 224, 8, -4, 0.45, 'r'],
  [-404, 372, -472, 330, 9, 4, 0.5, 'r'],
  [-452, 478, -520, 434, 7, -4, 0.4, 'r'],
];

export const sweatshirtFront = makeGarment({
  id: 'sweatshirt-front',
  productId: 'sweatshirt',
  name: { en: 'Sweatshirt (front)', tr: 'Sweatshirt (ön)' },
  category: 'tops',
  view: 'front',
  sizeMm: { width: W, height: H },
  outline: g.outline,
  defaultColors: colors('heather-grey', 'navy', 'black', 'white', 'forest-green', 'burgundy', 'sand', 'royal-blue', 'pink'),
  grain: { fx: 1.2, fy: 0.7, k: 0.2 },
  placements: [
    { id: 'left-chest', name: PLACEMENT_NAMES.leftChest, center: { x: CX + 100, y: Y0 + 195 }, maxSize: { width: 100, height: 100 } },
    { id: 'centre-chest', name: PLACEMENT_NAMES.centreChest, center: { x: CX, y: Y0 + 215 }, maxSize: { width: 250, height: 130 } },
    { id: 'full-front', name: PLACEMENT_NAMES.fullFront, center: { x: CX, y: Y0 + 345 }, maxSize: { width: 300, height: 330 } },
    sleevePlacement(g, { id: 'left-sleeve', name: PLACEMENT_NAMES.leftSleeve, t: 0.36, size: { width: 80, height: 80 }, view: 'front' }),
  ],
  draw(ctx) {
    return {
      base: crewFront(ctx, g, { depth: 94, rib: 24 }),
      folds: folds(ctx, R, FOLDS),
      details: raglan(ctx) + vInsert(ctx) + cuffs(ctx, g, 70) + hemBand(ctx, CX, Y0 + BAND_TOP, Y0 + 692, 268),
    };
  },
});
