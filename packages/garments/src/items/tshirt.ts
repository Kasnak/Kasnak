// Crew-neck T-shirt, adult M laid flat: chest 520 mm, length 732 mm (HPS to hem), short sleeves.

import { colors } from '../palette';
import type { Pt } from '../kit/geom';
import { makeGarment } from '../kit/item';
import { bend, pathD } from '../kit/path';
import { collarBack, crewFront, sleeveHemStitches, sleevePlacement } from '../kit/parts';
import { folds, G, groove, stitch, type Ctx, type FoldSpec } from '../kit/render';
import { buildTop, type TopGeom } from '../kit/top';

const W = 900;
const H = 790;
const CX = 450;
const Y0 = 24;

const geom = (back: boolean): TopGeom =>
  buildTop({
    cx: CX,
    y0: Y0,
    neckHalf: 96,
    neck: { kind: 'dip', depth: back ? 9 : 15 },
    shoulder: [234, 40],
    sleeve: { angle: 30, length: 212, end: 180, capBulge: 5, underBulge: -4 },
    armpit: [262, 238],
    lower: [bend([262, 238], [266, 724], -3), { c1: [266, 730], to: [259, 730] }, { c1: [150, 733], c2: [60, 734], to: [0, 734] }],
  });

const FRONT = geom(false);
const BACK = geom(true);

/** Armhole seams and twin-needle hems shared by both views. */
function common(ctx: Ctx, g: TopGeom): string {
  let out = '';
  const arm = pathD(g.shoulder, [bend(g.shoulder, g.armpit, -4)]);
  out += groove(ctx, arm) + groove(ctx, pathD(g.mirror(g.shoulder), [bend(g.mirror(g.shoulder), g.mirror(g.armpit), 4)]), { dx: -0.5 });
  out += sleeveHemStitches(ctx, g, [19, 25]);
  const hem = (o: number): string => {
    const y = 730 - o;
    const p = (x: number, yy: number): Pt => g.R(x, yy);
    return pathD(p(-300, y), [{ c1: p(-150, y + 3.5), c2: p(150, y + 3.5), to: p(300, y) }]);
  };
  out += G({ 'clip-path': ctx.outlineClip }, stitch(ctx, hem(22) + hem(28)));
  return out;
}

const FRONT_FOLDS: FoldSpec[] = [
  // drape from the underarms towards the chest
  [258, 250, 120, 352, 9, 12, 0.55, 'f'],
  [-258, 252, -132, 340, 8, -10, 0.5, 'r'],
  [252, 318, 160, 432, 7, 8, 0.32, 'f'],
  [-250, 330, -175, 420, 6, -6, 0.28, 'r'],
  // sleeves: seam ease and a crease near the armhole
  [244, 70, 266, 228, 9, -4, 0.45, 'r'],
  [-244, 70, -266, 228, 9, 4, 0.45, 'f'],
  [300, 96, 392, 150, 22, 2, 0.4, 'l'],
  [-300, 96, -392, 150, 22, -2, 0.4, 'l'],
  [296, 214, 352, 272, 7, -4, 0.35, 'd'],
  [-300, 216, -350, 270, 6, 4, 0.32, 'd'],
  // chest light
  [-150, 220, 130, 210, 110, -10, 0.45, 'l'],
  // waist ripples
  [-235, 566, 20, 532, 10, -14, 0.42, 'f'],
  [30, 606, 238, 586, 9, -8, 0.36, 'f'],
  [-252, 440, -196, 520, 6, 4, 0.25, 'd'],
  // hem
  [-126, 640, -108, 728, 7, 3, 0.3, 'f'],
  [156, 652, 144, 728, 6, -3, 0.28, 'r'],
];

const BACK_FOLDS: FoldSpec[] = [
  [258, 250, 130, 340, 8, 10, 0.5, 'f'],
  [-258, 252, -132, 338, 8, -10, 0.5, 'r'],
  [244, 70, 266, 228, 9, -4, 0.45, 'r'],
  [-244, 70, -266, 228, 9, 4, 0.45, 'f'],
  [300, 96, 392, 150, 22, 2, 0.4, 'l'],
  [-300, 96, -392, 150, 22, -2, 0.4, 'l'],
  // shoulder blades
  [-180, 130, -40, 196, 60, 6, 0.35, 'l'],
  [40, 196, 180, 130, 60, 6, 0.35, 'l'],
  [-120, 262, 120, 266, 10, -10, 0.25, 'd'],
  // lower back
  [-236, 546, -10, 580, 10, 12, 0.42, 'f'],
  [36, 524, 240, 508, 9, -8, 0.36, 'r'],
  [112, 650, 122, 728, 7, -3, 0.3, 'f'],
  [-172, 664, -162, 728, 6, 3, 0.28, 'r'],
];

const PLACEMENT_NAMES = {
  leftChest: { en: 'Left chest', tr: 'Sol göğüs' },
  rightChest: { en: 'Right chest', tr: 'Sağ göğüs' },
  centreChest: { en: 'Centre chest', tr: 'Göğüs ortası' },
  fullFront: { en: 'Full front', tr: 'Tam ön' },
  backYoke: { en: 'Back yoke (below collar)', tr: 'Sırt üstü (yaka altı)' },
  fullBack: { en: 'Full back', tr: 'Tam sırt' },
  leftSleeve: { en: 'Left sleeve', tr: 'Sol kol' },
  rightSleeve: { en: 'Right sleeve', tr: 'Sağ kol' },
};
export { PLACEMENT_NAMES };

const TEE_COLORS = colors('white', 'black', 'heather-grey', 'navy', 'red', 'royal-blue', 'forest-green', 'yellow', 'pink', 'sand');

export const tshirtFront = makeGarment({
  id: 'tshirt-front',
  productId: 'tshirt',
  name: { en: 'T-shirt (front)', tr: 'Tişört (ön)' },
  category: 'tops',
  view: 'front',
  sizeMm: { width: W, height: H },
  outline: FRONT.outline,
  defaultColors: TEE_COLORS,
  grain: { fx: 1.6, fy: 0.8, k: 0.12 },
  placements: [
    // wearer's left = viewer's right in a front view
    { id: 'left-chest', name: PLACEMENT_NAMES.leftChest, center: { x: CX + 95, y: Y0 + 190 }, maxSize: { width: 100, height: 100 } },
    { id: 'centre-chest', name: PLACEMENT_NAMES.centreChest, center: { x: CX, y: Y0 + 205 }, maxSize: { width: 250, height: 130 } },
    { id: 'full-front', name: PLACEMENT_NAMES.fullFront, center: { x: CX, y: Y0 + 330 }, maxSize: { width: 280, height: 330 } },
    sleevePlacement(FRONT, { id: 'left-sleeve', name: PLACEMENT_NAMES.leftSleeve, t: 0.52, size: { width: 80, height: 70 }, view: 'front' }),
  ],
  draw(ctx) {
    const g = FRONT;
    return {
      base: crewFront(ctx, g, { depth: 94, rib: 18 }),
      folds: folds(ctx, g.R, FRONT_FOLDS),
      details: common(ctx, g),
    };
  },
});

export const tshirtBack = makeGarment({
  id: 'tshirt-back',
  productId: 'tshirt',
  name: { en: 'T-shirt (back)', tr: 'Tişört (arka)' },
  category: 'tops',
  view: 'back',
  sizeMm: { width: W, height: H },
  outline: BACK.outline,
  defaultColors: TEE_COLORS,
  grain: { fx: 1.6, fy: 0.8, k: 0.12 },
  placements: [
    { id: 'back-yoke', name: PLACEMENT_NAMES.backYoke, center: { x: CX, y: Y0 + 100 }, maxSize: { width: 260, height: 80 } },
    { id: 'full-back', name: PLACEMENT_NAMES.fullBack, center: { x: CX, y: Y0 + 305 }, maxSize: { width: 300, height: 360 } },
  ],
  draw(ctx) {
    const g = BACK;
    return {
      base: '',
      folds: folds(ctx, g.R, BACK_FOLDS),
      details: collarBack(ctx, g, { rib: 17 }) + common(ctx, g),
    };
  },
});

