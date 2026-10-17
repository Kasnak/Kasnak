// A-line dress with cap sleeves, women's M laid flat: bound scoop neck, fitted bodice with darts,
// waist seam, flared skirt with soft folds. Bust 460 mm, length 966 mm from the HPS.

import { colors } from '../palette';
import type { Pt } from '../kit/geom';
import { makeGarment } from '../kit/item';
import { pathD, polyD, runD, smooth, symRun } from '../kit/path';
import { crewFront, sleeveHemStitches } from '../kit/parts';
import { dark, folds, G, groove, stitch, streak, type Ctx, type FoldSpec } from '../kit/render';
import { buildTop } from '../kit/top';

const W = 720;
const H = 1022;
const CX = 360;
const Y0 = 26;
const WAIST = 385;

const HEM: Pt[] = [
  [328, 944],
  [262, 962],
  [190, 955],
  [118, 966],
  [50, 958],
  [0, 964],
];

const g = buildTop({
  cx: CX,
  y0: Y0,
  neckHalf: 88,
  neck: { kind: 'dip', depth: 14 },
  shoulder: [168, 30],
  sleeve: { angle: 22, length: 100, end: 150, capBulge: 3, underBulge: -3 },
  armpit: [196, 196],
  lower: [
    { c1: [192, 250], c2: [178, 330], to: [178, WAIST] },
    { c1: [182, 470], c2: [262, 760], to: HEM[0] },
    ...smooth(HEM),
  ],
});
const R = g.R;

function seams(ctx: Ctx): string {
  let out = '';
  const waist = pathD(R(-200, WAIST), [{ c1: R(-60, WAIST + 7), c2: R(60, WAIST + 7), to: R(200, WAIST) }]);
  const waistSt = pathD(R(-200, WAIST + 5), [{ c1: R(-60, WAIST + 12), c2: R(60, WAIST + 12), to: R(200, WAIST + 5) }]);
  out += G({ 'clip-path': ctx.outlineClip }, groove(ctx, waist, { w: 1 }) + stitch(ctx, waistSt, { w: 0.6 }));
  // bust darts
  for (const s of [1, -1]) {
    out += dark(ctx, streak(R(84 * s, WAIST + 2), R(78 * s, 268), 4, 0), 0.7, 1.2);
    out += groove(ctx, polyD([R(84 * s, WAIST + 2), R(78 * s, 268)]), { w: 0.7, k: 0.8 });
  }
  // hem stitch following the hem waves
  const hemPts = [...HEM].reverse().map(([x, y]) => R(x, y - 18));
  out += G({ 'clip-path': ctx.outlineClip }, stitch(ctx, runD(symRun(CX, { start: hemPts[0], segs: smooth(hemPts) }))));
  out += sleeveHemStitches(ctx, g, [14]);
  return out;
}

const FOLDS: FoldSpec[] = [
  // skirt folds fanning out from the waist
  [40, 420, 70, 952, 16, -6, 0.45, 'f'],
  [-48, 420, -96, 952, 15, 8, 0.45, 'r'],
  [128, 420, 214, 950, 18, -10, 0.5, 'f'],
  [-138, 422, -226, 950, 17, 10, 0.5, 'r'],
  [176, 470, 300, 940, 12, -6, 0.35, 'f'],
  [-176, 470, -300, 940, 12, 6, 0.35, 'r'],
  // bodice
  [190, 206, 110, 270, 7, 6, 0.4, 'f'],
  [-190, 206, -110, 270, 7, -6, 0.4, 'r'],
  [-120, 200, 110, 200, 90, -6, 0.4, 'l'],
  [-150, 345, 140, 340, 8, -6, 0.25, 'f'],
];

export const dressFront = makeGarment({
  id: 'dress-front',
  productId: 'dress',
  name: { en: 'Dress (front)', tr: 'Elbise (ön)' },
  category: 'dresses',
  view: 'front',
  sizeMm: { width: W, height: H },
  outline: g.outline,
  defaultColors: colors('navy', 'black', 'red', 'white', 'light-blue', 'pink', 'yellow', 'forest-green', 'burgundy'),
  grain: { fx: 1.5, fy: 1.5, k: 0.12 },
  placements: [
    { id: 'left-chest', name: { en: 'Left chest', tr: 'Sol göğüs' }, center: { x: CX + 80, y: Y0 + 178 }, maxSize: { width: 80, height: 80 } },
    { id: 'neckline', name: { en: 'Below the neckline', tr: 'Yaka altı' }, center: { x: CX, y: Y0 + 150 }, maxSize: { width: 180, height: 60 } },
    { id: 'skirt', name: { en: 'Skirt front', tr: 'Etek önü' }, center: { x: CX, y: Y0 + 640 }, maxSize: { width: 260, height: 260 } },
    { id: 'hem-border', name: { en: 'Hem border', tr: 'Etek ucu (bordür)' }, center: { x: CX, y: Y0 + 880 }, maxSize: { width: 380, height: 70 } },
  ],
  draw(ctx) {
    return {
      base: crewFront(ctx, g, { depth: 104, rib: 10, knit: false }),
      folds: folds(ctx, R, FOLDS),
      details: seams(ctx) + groove(ctx, pathD(g.shoulder, [{ c1: g.R(172, 90), c2: g.R(180, 150), to: g.armpit }]), { w: 0.9 }) + groove(ctx, pathD(g.mirror(g.shoulder), [{ c1: g.R(-172, 90), c2: g.R(-180, 150), to: g.mirror(g.armpit) }]), { w: 0.9, dx: -0.5 }),
    };
  },
});
