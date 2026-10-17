// Work / coach-style jacket seen from the back, adult M laid flat: turn-down collar, back yoke,
// side-back panel seams, button cuffs with plackets, waistband with side tabs.
// Chest 580 mm, back length 643 mm from the HPS.

import { colors } from '../palette';
import { add, lerp, mul, type Pt } from '../kit/geom';
import { makeGarment } from '../kit/item';
import { bend, pathD, polyD, runD, translateRun, type Run } from '../kit/path';
import { button } from '../kit/parts';
import { dark, edgeLine, folds, G, groove, light, P, stitch, type Ctx, type FoldSpec } from '../kit/render';
import { buildTop } from '../kit/top';
import { PLACEMENT_NAMES } from './tshirt';

const W = 1150;
const H = 725;
const CX = 575;
const Y0 = 42;
const BAND_TOP = 582;
const CUFF = 60;

const g = buildTop({
  cx: CX,
  y0: Y0,
  neckHalf: 100,
  neck: { kind: 'dip', depth: -4 },
  shoulder: [240, 48],
  sleeve: { angle: 60, length: 560, end: 140, capBulge: 6, underBulge: -5 },
  cuff: { length: CUFF, end: 122 },
  armpit: [290, 272],
  lower: [
    bend([290, 272], [285, 566], -3),
    { c1: [285, 576], c2: [281, 580], to: [280, BAND_TOP] },
    { to: [280, 637] },
    { c1: [280, 643], to: [274, 643] },
    { c1: [150, 644], c2: [60, 644], to: [0, 644] },
  ],
});
const R = g.R;

function collar(ctx: Ctx): string {
  const t = ctx.t;
  const lower: Run = { start: R(126, 18), segs: [{ c1: R(92, 54), c2: R(-92, 54), to: R(-126, 18) }] };
  const d = pathD(g.neckEdge.start, [...g.neckEdge.segs, { c1: R(112, 3), c2: R(121, 10), to: R(126, 18) }, ...lower.segs, { c1: R(-121, 10), c2: R(-112, 3), to: R(-100, 0) }], true);
  let out = P(d, { fill: '#000', 'fill-opacity': 0.08 + t.sA(1), filter: ctx.blur(3), transform: 'translate(0 3.5)' });
  out += P(d, { fill: t.base });
  out += G(
    { 'clip-path': ctx.clip(d) },
    light(ctx, d, 0.6) +
      P(runD(lower), { fill: 'none', stroke: '#000', 'stroke-opacity': t.sA(0.7), 'stroke-width': 7, filter: ctx.blur(2.4) }) +
      P(runD(g.neckEdge), { fill: 'none', stroke: '#fff', 'stroke-opacity': t.hA(1.2), 'stroke-width': 4, filter: ctx.blur(1.4), transform: 'translate(0 2)' }),
  );
  out += edgeLine(ctx, d, 0.8);
  out += stitch(ctx, runD(translateRun(lower, 0, -6)), { w: 0.65 });
  return out;
}

function seams(ctx: Ctx): string {
  let out = '';
  // back yoke with twin topstitching
  const yoke = (o: number): string => pathD(R(-300, 150 + o), [{ c1: R(-100, 156 + o), c2: R(100, 156 + o), to: R(300, 150 + o) }]);
  out += G({ 'clip-path': ctx.outlineClip }, groove(ctx, yoke(0), { w: 1.1 }) + stitch(ctx, yoke(4) + yoke(10), { w: 0.65 }));
  // side-back panel seams
  for (const s of [1, -1]) {
    const d = pathD(R(178 * s, 155), [{ c1: R(176 * s, 300), c2: R(172 * s, 450), to: R(170 * s, BAND_TOP) }]);
    const st = pathD(R((178 + 5) * s, 160), [{ c1: R((176 + 5) * s, 300), c2: R((172 + 5) * s, 450), to: R((170 + 5) * s, BAND_TOP - 2) }]);
    out += groove(ctx, d, { w: 1 }) + stitch(ctx, st, { w: 0.65 });
  }
  // waistband
  const band = polyD([R(-300, BAND_TOP), R(300, BAND_TOP)]);
  out += G(
    { 'clip-path': ctx.outlineClip },
    groove(ctx, band, { w: 1.1 }) + stitch(ctx, polyD([R(-300, BAND_TOP + 4), R(300, BAND_TOP + 4)]) + polyD([R(-300, 636), R(300, 636)]), { w: 0.65 }) + dark(ctx, polyD([R(-300, BAND_TOP), R(300, BAND_TOP), R(300, BAND_TOP + 8), R(-300, BAND_TOP + 8)], true), 0.5, 3),
  );
  // side adjuster tabs
  for (const s of [1, -1]) {
    const x0 = 212 * s;
    const x1 = 262 * s;
    const d = pathD(R(x0, 598), [{ to: R(x1 - 6 * s, 598) }, { c1: R(x1, 598), to: R(x1, 604) }, { to: R(x1, 618) }, { c1: R(x1, 624), to: R(x1 - 6 * s, 624) }, { to: R(x0, 624) }], true);
    out += P(d, { fill: '#000', 'fill-opacity': ctx.t.sA(1), filter: ctx.blur(1.6), transform: 'translate(0.6 1.6)' }) + P(d, { fill: ctx.t.base }) + light(ctx, d, 0.5) + edgeLine(ctx, d, 0.7);
    out += stitch(ctx, polyD([R(x0, 601), R(x1 - 5 * s, 601), R(x1 - 3 * s, 611), R(x1 - 5 * s, 621), R(x0, 621)]), { w: 0.6 });
    out += button(ctx, R(244 * s, 611), 5.5);
  }
  // armholes
  out += groove(ctx, pathD(g.shoulder, [bend(g.shoulder, g.armpit, -5)])) + groove(ctx, pathD(g.mirror(g.shoulder), [bend(g.mirror(g.shoulder), g.mirror(g.armpit), 5)]), { dx: -0.5 });
  out += stitch(ctx, pathD(add(g.shoulder, [-5, 2]), [bend(add(g.shoulder, [-5, 2]), add(g.armpit, [-5, 0]), -5)]), { w: 0.6 });
  out += stitch(ctx, pathD(g.mirror(add(g.shoulder, [-5, 2])), [bend(g.mirror(add(g.shoulder, [-5, 2])), g.mirror(add(g.armpit, [-5, 0])), 5)]), { w: 0.6 });
  return out;
}

function cuffs(ctx: Ctx): string {
  let out = '';
  const seamOut = add(g.cuffOut, mul(g.dir, -CUFF));
  const seamIn = add(g.cuffIn, mul(g.dir, -CUFF));
  for (const m of [(p: Pt) => p, g.mirror]) {
    const a = m(lerp(seamOut, seamIn, -0.06));
    const b = m(lerp(seamOut, seamIn, 1.06));
    out += groove(ctx, polyD([a, b]), { w: 1.1 });
    const s1 = m(add(lerp(g.cuffOut, g.cuffIn, -0.05), mul(g.dir, -5)));
    const s2 = m(add(lerp(g.cuffOut, g.cuffIn, 1.05), mul(g.dir, -5)));
    out += stitch(ctx, polyD([s1, s2]) + polyD([m(add(lerp(seamOut, seamIn, -0.05), mul(g.dir, 4))), m(add(lerp(seamOut, seamIn, 1.05), mul(g.dir, 4)))]), { w: 0.6 });
    // sleeve placket on the back of the sleeve, with the cuff button
    const p0 = lerp(seamOut, seamIn, 0.7);
    const p1 = add(p0, mul(g.dir, -100));
    out += groove(ctx, polyD([m(p0), m(p1)]), { w: 0.9 });
    out += stitch(ctx, polyD([m(add(p0, mul(g.nIn, 6))), m(add(p1, mul(g.nIn, 6))), m(add(p1, mul(g.nIn, 0)))]), { w: 0.55 });
    out += button(ctx, m(add(lerp(g.cuffOut, g.cuffIn, 0.78), mul(g.dir, -CUFF / 2))), 5.5);
  }
  return G({ 'clip-path': ctx.outlineClip }, out);
}

function sleeveFolds(): FoldSpec[] {
  const top = lerp(g.shoulder, g.armpit, 0.5);
  const end = lerp(g.cuffOut, g.cuffIn, 0.5);
  const list: FoldSpec[] = [];
  for (const [f, w, k, skew] of [
    [0.3, 8, 0.4, 16],
    [0.47, 10, 0.55, -18],
    [0.55, 8, 0.45, 12],
    [0.64, 7, 0.4, -10],
    [0.8, 7, 0.35, 8],
  ] as const) {
    const c = lerp(top, end, f);
    const a = add(add(c, mul(g.nIn, -56)), mul(g.dir, skew));
    const b = add(add(c, mul(g.nIn, 58)), mul(g.dir, -skew));
    for (const m of [(p: Pt) => p, g.mirror]) {
      const pa = m(a);
      const pb = m(b);
      list.push([pa[0] - CX, pa[1] - Y0, pb[0] - CX, pb[1] - Y0, w, 4, k, 'f']);
    }
  }
  return list;
}

const BODY_FOLDS: FoldSpec[] = [
  [282, 290, 190, 360, 9, 9, 0.45, 'f'],
  [-282, 292, -190, 356, 8, -8, 0.42, 'r'],
  [-200, 200, -40, 260, 70, 6, 0.4, 'l'],
  [40, 260, 200, 200, 70, 6, 0.4, 'l'],
  [-150, 430, 40, 455, 9, 10, 0.35, 'f'],
  // gathering above the waistband
  [-250, 540, -244, 580, 6, 2, 0.35, 'f'],
  [-120, 545, -116, 580, 6, -2, 0.3, 'r'],
  [80, 542, 84, 580, 6, 2, 0.3, 'f'],
  [236, 540, 230, 580, 6, -2, 0.35, 'r'],
];

export const jacketBack = makeGarment({
  id: 'jacket-back',
  productId: 'jacket',
  name: { en: 'Jacket (back)', tr: 'Mont (arka)' },
  category: 'outerwear',
  view: 'back',
  sizeMm: { width: W, height: H },
  outline: g.outline,
  defaultColors: colors('black', 'navy', 'olive', 'charcoal', 'sand', 'royal-blue', 'red', 'forest-green'),
  grain: { fx: 1.4, fy: 1.4, k: 0.16 },
  light: { k: 1.2 },
  placements: [
    { id: 'back-yoke', name: PLACEMENT_NAMES.backYoke, center: { x: CX, y: Y0 + 102 }, maxSize: { width: 260, height: 70 } },
    { id: 'full-back', name: PLACEMENT_NAMES.fullBack, center: { x: CX, y: Y0 + 360 }, maxSize: { width: 300, height: 300 } },
  ],
  draw(ctx) {
    return {
      base: '',
      folds: folds(ctx, R, [...BODY_FOLDS, ...sleeveFolds()]),
      details: seams(ctx) + cuffs(ctx) + collar(ctx),
    };
  },
});
