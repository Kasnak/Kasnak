// Canvas tote bag: body 380 × 420 mm, two 25 mm webbing-style handles with a 280 mm drop,
// hemmed top with box-X stitched handle attachments.

import { colors } from '../palette';
import { rotate, type Pt } from '../kit/geom';
import { makeGarment } from '../kit/item';
import { bandD, pathD, polyD, symPath, type Run } from '../kit/path';
import { strap } from '../kit/parts';
import { dark, edgeLine, folds, G, P, stitch, type Ctx } from '../kit/render';

const W = 440;
const H = 772;
const CX = 220;
const TOP = 332;
const HANDLE_W = 25;

const body = symPath(CX, [CX, TOP + 5], [
  { c1: [290, TOP + 4], c2: [360, TOP + 1], to: [410, TOP - 1] },
  { c1: [412, 450], c2: [413, 620], to: [411, 738] },
  { c1: [411, 750], to: [399, 750] },
  { to: [CX, 751] },
]);

const handleRun = (lift: number): Run => ({
  start: [132.5, TOP + 14],
  segs: [
    { to: [132.5, 210 - lift] },
    { c1: [132.5, 122 - lift], c2: [170, 66 - lift], to: [CX, 66 - lift] },
    { c1: [270, 66 - lift], c2: [307.5, 122 - lift], to: [307.5, 210 - lift] },
    { to: [307.5, TOP + 14] },
  ],
});
const front = handleRun(0);
// the back handle leans over a little
const tilt = (r: Run): Run => {
  const c: Pt = [CX, TOP];
  const m = (p: Pt): Pt => rotate(p, -7, c);
  return { start: m(r.start), segs: r.segs.map((s) => ({ to: m(s.to), c1: s.c1 && m(s.c1), c2: s.c2 && m(s.c2) })) };
};
const back = tilt(handleRun(-6));

function handles(ctx: Ctx): string {
  const t = ctx.t;
  let out = strap(ctx, back, HANDLE_W, { stitchInset: 3, fill: t.under, shadow: 0, k: 1.3 });
  out += strap(ctx, front, HANDLE_W, { stitchInset: 3 });
  // body over the handle ends
  out += P(body, { fill: t.base });
  out += edgeLine(ctx, pathD([30, TOP - 1], [{ c1: [80, TOP + 1], c2: [150, TOP + 4], to: [CX, TOP + 5] }, { c1: [290, TOP + 4], c2: [360, TOP + 1], to: [410, TOP - 1] }]), 0.9);
  return out;
}

function details(ctx: Ctx): string {
  let out = '';
  // top hem
  const hem = (o: number): string => pathD([24, TOP - 1 + o], [{ c1: [120, TOP + 4 + o], c2: [320, TOP + 4 + o], to: [416, TOP - 1 + o] }]);
  out += G({ 'clip-path': ctx.clip(body) }, stitch(ctx, hem(22) + hem(26)) + dark(ctx, pathD([24, TOP + 30], [{ to: [416, TOP + 30] }, { to: [416, TOP + 36] }, { to: [24, TOP + 36] }], true), 0.35, 2.5));
  // box-X stitches where the handles are sewn inside
  for (const x of [132.5, 307.5]) {
    const x0 = x - 11;
    const x1 = x + 11;
    const y0 = TOP + 3;
    const y1 = TOP + 19;
    out += stitch(ctx, polyD([[x0, y0], [x1, y0], [x1, y1], [x0, y1]], true) + polyD([[x0, y0], [x1, y1]]) + polyD([[x1, y0], [x0, y1]]), { w: 0.6, dash: 1.8 });
  }
  // side seams turn the corner
  out += G({ 'clip-path': ctx.clip(body) }, P(polyD([[30, TOP], [30, 752]]), { fill: 'none', stroke: '#000', 'stroke-opacity': ctx.t.sA(0.8), 'stroke-width': 3, filter: ctx.blur(1.5) }) + P(polyD([[410, TOP], [410, 752]]), { fill: 'none', stroke: '#000', 'stroke-opacity': ctx.t.sA(0.8), 'stroke-width': 3, filter: ctx.blur(1.5) }));
  return out;
}

export const toteFront = makeGarment({
  id: 'tote-front',
  productId: 'tote',
  name: { en: 'Tote bag', tr: 'Bez çanta' },
  category: 'bags',
  view: 'front',
  sizeMm: { width: W, height: H },
  outline: body + bandD(back, HANDLE_W) + bandD(front, HANDLE_W),
  rim: body,
  defaultColors: colors('natural', 'black', 'navy', 'sand', 'red', 'forest-green', 'white', 'royal-blue'),
  grain: { fx: 1.3, fy: 1.3, k: 0.3 },
  light: { cx: 0.42, cy: 0.62, k: 0.9 },
  placements: [{ id: 'tote-centre', name: { en: 'Bag centre', tr: 'Çanta ortası' }, center: { x: CX, y: 548 }, maxSize: { width: 250, height: 250 } }],
  draw(ctx) {
    return {
      base: handles(ctx),
      folds: folds(ctx, (x, y) => [x, y], [
        [70, 400, 350, 610, 9, -14, 0.2, 'f'],
        [CX - 40, TOP + 30, CX - 10, 470, 8, 4, 0.3, 'f'],
        [60, 680, 120, 744, 6, 3, 0.3, 'f'],
        [380, 690, 340, 744, 6, -3, 0.28, 'r'],
        [120, 520, 300, 560, 60, -6, 0.35, 'l'],
      ]),
      details: details(ctx),
    };
  },
});
