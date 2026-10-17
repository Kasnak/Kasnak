// Piqué polo shirt, adult M laid flat: knit collar, three-button placket, rib armbands, drop-tail
// hem with side vents. Chest 536 mm, front length 727 mm from the HPS.

import { colors } from '../palette';
import type { Pt } from '../kit/geom';
import { makeGarment } from '../kit/item';
import { bend, pathD, polyD, runD, symRun, translateRun, type Run } from '../kit/path';
import { barTack, button, cuffs, sleevePlacement } from '../kit/parts';
import { dark, edgeLine, folds, G, groove, light, P, stitch, type Ctx, type FoldSpec } from '../kit/render';
import { buildTop } from '../kit/top';
import { PLACEMENT_NAMES } from './tshirt';

const W = 920;
const H = 820;
const CX = 460;
const Y0 = 40;

const g = buildTop({
  cx: CX,
  y0: Y0,
  neckHalf: 92,
  neck: { kind: 'dip', depth: 3 },
  shoulder: [238, 42],
  sleeve: { angle: 28, length: 190, end: 182, capBulge: 5, underBulge: -4 },
  cuff: { length: 26, end: 170 },
  armpit: [268, 240],
  lower: [bend([268, 240], [270, 700], -3), { to: [271, 744] }, { c1: [271, 750], to: [264, 750] }, { c1: [150, 752], c2: [60, 753], to: [0, 753] }],
});
const R = g.R;

/** Front hem (the back tail shows below it), right half from the centre. */
const frontHem: Run = symRun(CX, {
  start: R(0, 727),
  segs: [{ c1: R(60, 727), c2: R(160, 726), to: R(250, 724) }, { c1: R(268, 723), to: R(270, 700) }],
});

function collar(ctx: Ctx): string {
  const t = ctx.t;
  // the V between the collar wings: inside of the collar stand
  const vD = pathD(R(-86, 5), [{ c1: R(-40, 16), c2: R(40, 16), to: R(86, 5) }, { to: R(16, 64) }, { to: R(0, 68) }, { to: R(-16, 64) }], true);
  let out = P(vD, { fill: t.inside });
  out += P(vD, { fill: ctx.linear(R(0, 5), R(0, 66), [[0, '#000', t.sA(1.4)], [1, '#000', t.sA(0.3)]]) });
  // back of the collar: its lower edge casts a little shadow into the V
  const backEdge = pathD(R(-86, 5), [{ c1: R(-40, 16), c2: R(40, 16), to: R(86, 5) }]);
  out += G({ 'clip-path': ctx.clip(vD) }, P(backEdge, { fill: 'none', stroke: '#000', 'stroke-opacity': t.sA(1.3), 'stroke-width': 6, filter: ctx.blur(2), transform: 'translate(0 2)' }));
  out += edgeLine(ctx, backEdge, 0.8);
  out += P(backEdge, { fill: 'none', stroke: '#fff', 'stroke-opacity': t.hA(1), 'stroke-width': 1.4, transform: 'translate(0 -1.2)' });
  // placket (under the wings)
  out += placket(ctx);
  // the two wings
  const wing = (m: (p: Pt) => Pt): string => {
    const p = (x: number, y: number): Pt => m(R(x, y));
    const d = pathD(
      p(93, -2),
      [
        { c1: p(112, 10), c2: p(122, 44), to: p(110, 76) },
        { c1: p(104, 90), c2: p(96, 100), to: p(88, 110) },
        { c1: p(62, 96), c2: p(34, 78), to: p(14, 64) },
        { c1: p(30, 42), c2: p(58, 12), to: p(93, -2) },
      ],
      true,
    );
    const outerEdge = pathD(p(93, -2), [{ c1: p(112, 10), c2: p(122, 44), to: p(110, 76) }, { c1: p(104, 90), c2: p(96, 100), to: p(88, 110) }]);
    const frontEdge = pathD(p(88, 110), [{ c1: p(62, 96), c2: p(34, 78), to: p(14, 64) }]);
    let w = P(d, { fill: '#000', 'fill-opacity': 0.12 + t.sA(0.9), filter: ctx.blur(2.6), transform: 'translate(1.5 3.5)' });
    w += P(d, { fill: t.base });
    w += G(
      { 'clip-path': ctx.clip(d) },
      P(d, { fill: '#fff', 'fill-opacity': t.hA(0.55) }) +
        P(outerEdge, { fill: 'none', stroke: '#000', 'stroke-opacity': t.sA(0.6), 'stroke-width': 6, filter: ctx.blur(2.4) }) +
        P(frontEdge, { fill: 'none', stroke: '#fff', 'stroke-opacity': t.hA(1), 'stroke-width': 6, filter: ctx.blur(2.2) }) +
        P(pathD(p(16, 62), [{ c1: p(32, 40), c2: p(58, 14), to: p(92, 0) }]), { fill: 'none', stroke: '#000', 'stroke-opacity': t.sA(0.7), 'stroke-width': 5, filter: ctx.blur(2) }),
    );
    w += edgeLine(ctx, d, 0.8);
    // fine tipping line along the outer edge, typical of knit collars
    w += P(pathD(p(90, 2), [{ c1: p(106, 13), c2: p(115, 44), to: p(105, 75) }, { c1: p(100, 88), c2: p(93, 97), to: p(86, 105) }]), {
      fill: 'none',
      stroke: '#000',
      'stroke-opacity': t.sA(0.6),
      'stroke-width': 0.6,
    });
    return w;
  };
  out += wing((q) => q) + wing(g.mirror);
  return out;
}

function placket(ctx: Ctx): string {
  const t = ctx.t;
  const top = 58;
  const bottom = 194;
  const d = polyD([R(-15, top), R(15, top), R(15, bottom), R(-15, bottom)], true);
  let out = P(d, { fill: '#000', 'fill-opacity': t.sA(0.5), filter: ctx.blur(1.5), transform: 'translate(0.8 1.2)' });
  out += P(d, { fill: t.base });
  out += light(ctx, polyD([R(-12, top), R(2, top), R(2, bottom - 4), R(-12, bottom - 4)], true), 0.45, 3);
  out += groove(ctx, polyD([R(-15, top), R(-15, bottom), R(15, bottom), R(15, top)]), { w: 0.9 });
  out += stitch(ctx, polyD([R(-12, top), R(-12, bottom - 3), R(12, bottom - 3), R(12, top)]) + polyD([R(-12, bottom - 15), R(12, bottom - 15)]), { w: 0.65 });
  // buttons
  for (const y of [98, 148]) {
    out += button(ctx, R(0, y), 5.6);
  }
  return out;
}

function backTail(ctx: Ctx): string {
  const t = ctx.t;
  const region = pathD(frontHem.start, [...frontHem.segs, { to: R(320, 800) }, { to: R(-320, 800) }], true);
  const clip = ctx.clip(region);
  let out = G(
    { 'clip-path': ctx.outlineClip },
    G(
      { 'clip-path': clip },
      P(region, { fill: t.inside, 'fill-opacity': 0.75 }) +
        P(runD(frontHem), { fill: 'none', stroke: '#000', 'stroke-opacity': t.sA(1.5), 'stroke-width': 10, filter: ctx.blur(3) }) +
        stitch(ctx, polyD([R(-300, 739), R(300, 739)]), { k: 0.6 }),
    ),
  );
  out += edgeLine(ctx, runD(frontHem), 0.9);
  out += P(runD(frontHem), { fill: 'none', stroke: '#fff', 'stroke-opacity': t.hA(1), 'stroke-width': 1.6, transform: 'translate(0 -1.3)' });
  out += stitch(ctx, runD(translateRun(frontHem, 0, -20)));
  out += barTack(ctx, R(266, 697), 8, 0) + barTack(ctx, R(-266, 697), 8, 0);
  return out;
}

const POLO_FOLDS: FoldSpec[] = [
  [262, 252, 128, 350, 9, 12, 0.55, 'f'],
  [-262, 254, -138, 342, 8, -10, 0.5, 'r'],
  [244, 70, 266, 230, 9, -4, 0.45, 'r'],
  [-244, 70, -266, 230, 9, 4, 0.45, 'f'],
  [298, 92, 392, 140, 22, 2, 0.4, 'l'],
  [-298, 92, -392, 140, 22, -2, 0.4, 'l'],
  [-160, 236, 140, 226, 110, -10, 0.4, 'l'],
  [-240, 560, 10, 530, 10, -14, 0.42, 'f'],
  [40, 610, 240, 590, 9, -8, 0.36, 'f'],
  [-130, 640, -112, 722, 7, 3, 0.3, 'f'],
  [150, 650, 140, 722, 6, -3, 0.28, 'r'],
  [-6, 200, -10, 290, 6, 2, 0.18, 'd'],
];

export const poloFront = makeGarment({
  id: 'polo-front',
  productId: 'polo',
  name: { en: 'Polo shirt (front)', tr: 'Polo yaka tişört (ön)' },
  category: 'tops',
  view: 'front',
  sizeMm: { width: W, height: H },
  outline: g.outline,
  defaultColors: colors('white', 'navy', 'black', 'royal-blue', 'red', 'heather-grey', 'forest-green', 'light-blue'),
  grain: { fx: 1.3, fy: 1.3, k: 0.18 },
  placements: [
    { id: 'left-chest', name: PLACEMENT_NAMES.leftChest, center: { x: CX + 100, y: Y0 + 195 }, maxSize: { width: 100, height: 90 } },
    { id: 'right-chest', name: PLACEMENT_NAMES.rightChest, center: { x: CX - 100, y: Y0 + 195 }, maxSize: { width: 100, height: 90 } },
    sleevePlacement(g, { id: 'left-sleeve', name: PLACEMENT_NAMES.leftSleeve, t: 0.48, size: { width: 75, height: 60 }, view: 'front' }),
  ],
  draw(ctx) {
    const arm = groove(ctx, pathD(g.shoulder, [bend(g.shoulder, g.armpit, -4)])) + groove(ctx, pathD(g.mirror(g.shoulder), [bend(g.mirror(g.shoulder), g.mirror(g.armpit), 4)]), { dx: -0.5 });
    return {
      base: backTail(ctx),
      folds: folds(ctx, R, POLO_FOLDS) + dark(ctx, pathD(R(-100, 60), [{ c1: R(-60, 120), c2: R(60, 120), to: R(100, 60) }], true), 0.25, 8),
      details: arm + cuffs(ctx, g, 26) + collar(ctx),
    };
  },
});
