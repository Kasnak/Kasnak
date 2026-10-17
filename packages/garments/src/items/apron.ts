// Bib apron, adult one-size: 700 mm wide skirt, 850 mm long (bib top to hem), adjustable neck
// strap with a slider, waist ties, divided patch pocket.

import { colors } from '../palette';
import type { Pt } from '../kit/geom';
import { makeGarment } from '../kit/item';
import { bandD, flattenPath, offsetPolyline, pathD, polyD, symPath, type Run } from '../kit/path';
import { barTack, strap } from '../kit/parts';
import { edgeLine, folds, G, light, P, stitch, type Ctx } from '../kit/render';

const W = 1000;
const H = 1150;
const CX = 500;
const BIB = 262;
const R = (x: number, y: number): Pt => [CX + x, y];

const body = symPath(CX, R(0, BIB), [
  { to: R(134, BIB) },
  { c1: R(140, BIB), to: R(140, BIB + 6) },
  { to: R(140, 300) },
  { c1: R(142, 420), c2: R(220, 548), to: R(352, 574) },
  { to: R(352, 1092) },
  { c1: R(352, 1112), to: R(332, 1112) },
  { to: R(0, 1114) },
]);

const neck: Run = {
  start: R(-118, BIB + 18),
  segs: [{ to: R(-118, 200) }, { c1: R(-118, 110), c2: R(-70, 48), to: R(0, 48) }, { c1: R(70, 48), c2: R(118, 110), to: R(118, 200) }, { to: R(118, BIB + 18) }],
};
const tieRight: Run = { start: R(336, 588), segs: [{ c1: R(400, 592), c2: R(436, 640), to: R(438, 720) }, { c1: R(440, 820), c2: R(418, 920), to: R(428, 1010) }] };
const tieLeft: Run = { start: R(-336, 590), segs: [{ c1: R(-395, 600), c2: R(-440, 660), to: R(-446, 740) }, { c1: R(-452, 830), c2: R(-436, 900), to: R(-452, 985) }] };

const POCKET_TOP = 700;
const POCKET_BOTTOM = 880;
const pocketD = pathD(R(-255, POCKET_TOP), [
  { to: R(255, POCKET_TOP) },
  { to: R(255, POCKET_BOTTOM - 14) },
  { c1: R(255, POCKET_BOTTOM), to: R(241, POCKET_BOTTOM) },
  { to: R(-241, POCKET_BOTTOM) },
  { c1: R(-255, POCKET_BOTTOM), to: R(-255, POCKET_BOTTOM - 14) },
], true);

function slider(ctx: Ctx, c: Pt): string {
  const d = pathD([c[0] - 18, c[1] - 7], [{ to: [c[0] + 18, c[1] - 7] }, { c1: [c[0] + 21, c[1] - 7], to: [c[0] + 21, c[1] - 4] }, { to: [c[0] + 21, c[1] + 4] }, { c1: [c[0] + 21, c[1] + 7], to: [c[0] + 18, c[1] + 7] }, { to: [c[0] - 18, c[1] + 7] }, { c1: [c[0] - 21, c[1] + 7], to: [c[0] - 21, c[1] + 4] }, { to: [c[0] - 21, c[1] - 4] }, { c1: [c[0] - 21, c[1] - 7], to: [c[0] - 18, c[1] - 7] }], true);
  const steel = ctx.linear([c[0], c[1] - 7], [c[0], c[1] + 7], [
    [0, '#f2f3f5', 1],
    [0.5, '#b9bdc4', 1],
    [1, '#7d828a', 1],
  ]);
  return (
    P(d, { fill: '#000', 'fill-opacity': 0.25, filter: ctx.blur(1.5), transform: 'translate(0.8 2)' }) +
    P(d, { fill: steel }) +
    P(d, { fill: 'none', stroke: '#50545b', 'stroke-opacity': 0.7, 'stroke-width': 0.6 }) +
    P(polyD([[c[0] - 15, c[1]], [c[0] + 15, c[1]]]), { stroke: '#5d6168', 'stroke-width': 2.2, 'stroke-opacity': 0.8 })
  );
}

function under(ctx: Ctx): string {
  let out = strap(ctx, neck, 26, { stitchInset: 3 });
  out += strap(ctx, tieRight, 24, { stitchInset: 3 }) + strap(ctx, tieLeft, 24, { stitchInset: 3 });
  out += slider(ctx, R(118, 188));
  out += P(body, { fill: ctx.t.base }) + edgeLine(ctx, body, 0.8);
  return out;
}

function details(ctx: Ctx): string {
  const t = ctx.t;
  let out = '';
  // hems all round
  const poly = flattenPath(body)[0];
  out += stitch(ctx, polyD(offsetPolyline(poly, -9), true));
  // patch pocket
  out += P(pocketD, { fill: '#000', 'fill-opacity': t.sA(1), filter: ctx.blur(2.5), transform: 'translate(1.5 3)' });
  out += P(pocketD, { fill: t.base });
  out += light(ctx, pocketD, 0.25);
  out += edgeLine(ctx, pocketD, 0.8);
  out += stitch(ctx, polyD([R(-255, POCKET_TOP + 14), R(255, POCKET_TOP + 14)]) + polyD([R(-255, POCKET_TOP + 20), R(255, POCKET_TOP + 20)]), { w: 0.7 });
  out += stitch(ctx, pathD(R(-249, POCKET_TOP), [{ to: R(-249, POCKET_BOTTOM - 14) }, { c1: R(-249, POCKET_BOTTOM - 6), to: R(-241, POCKET_BOTTOM - 6) }, { to: R(241, POCKET_BOTTOM - 6) }, { c1: R(249, POCKET_BOTTOM - 6), to: R(249, POCKET_BOTTOM - 14) }, { to: R(249, POCKET_TOP) }]), { w: 0.7 });
  out += stitch(ctx, polyD([R(-3, POCKET_TOP), R(-3, POCKET_BOTTOM - 6)]) + polyD([R(3, POCKET_TOP), R(3, POCKET_BOTTOM - 6)]), { w: 0.7 });
  out += P(polyD([R(-255, POCKET_TOP), R(255, POCKET_TOP)]), { stroke: '#fff', 'stroke-opacity': t.hA(1.2), 'stroke-width': 1.6, transform: 'translate(0 1.2)' });
  out += barTack(ctx, R(-249, POCKET_TOP + 4), 8, 90) + barTack(ctx, R(249, POCKET_TOP + 4), 8, 90) + barTack(ctx, R(0, POCKET_TOP + 5), 10, 90);
  // pocket openings gape a little
  out += G({ 'clip-path': ctx.clip(pocketD) }, P(polyD([R(-250, POCKET_TOP + 3), R(-6, POCKET_TOP + 3)]) + polyD([R(6, POCKET_TOP + 3), R(250, POCKET_TOP + 3)]), { fill: 'none', stroke: '#000', 'stroke-opacity': t.sA(1), 'stroke-width': 4, filter: ctx.blur(1.6) }));
  return out;
}

export const apronFront = makeGarment({
  id: 'apron-front',
  productId: 'apron',
  name: { en: 'Apron', tr: 'Önlük' },
  category: 'home',
  view: 'front',
  sizeMm: { width: W, height: H },
  outline: body + bandD(neck, 26) + bandD(tieRight, 24) + bandD(tieLeft, 24),
  rim: body,
  defaultColors: colors('black', 'navy', 'natural', 'red', 'olive', 'charcoal', 'white', 'burgundy', 'sand'),
  grain: { fx: 1.4, fy: 1.4, k: 0.22 },
  light: { cx: 0.45, cy: 0.38, k: 0.9 },
  placements: [
    { id: 'apron-chest', name: { en: 'Chest (bib)', tr: 'Göğüs (önlük üstü)' }, center: { x: CX, y: 395 }, maxSize: { width: 200, height: 150 } },
    // wearer's left = viewer's right
    { id: 'pocket-left', name: { en: 'Left pocket', tr: 'Sol cep' }, center: { x: CX + 127, y: 802 }, maxSize: { width: 160, height: 90 } },
    { id: 'pocket-right', name: { en: 'Right pocket', tr: 'Sağ cep' }, center: { x: CX - 127, y: 802 }, maxSize: { width: 160, height: 90 } },
  ],
  draw(ctx) {
    return {
      base: under(ctx),
      folds: folds(ctx, R, [
        [-200, 620, -240, 1080, 16, 6, 0.4, 'f'],
        [-40, 640, -20, 1090, 12, -4, 0.3, 'r'],
        [190, 610, 240, 1080, 16, -6, 0.4, 'r'],
        [-300, 590, 300, 586, 9, -8, 0.3, 'f'],
        [-90, 300, 90, 300, 90, -6, 0.4, 'l'],
        [-120, 520, -40, 560, 8, 4, 0.3, 'f'],
      ]),
      details: details(ctx),
    };
  },
});
