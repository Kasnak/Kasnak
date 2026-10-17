// Bath towel (70 × 140 cm) seen as a close-up of its lower right corner: terry loops, woven
// dobby border, hemmed edges. The towel continues beyond the left and top edges of the artboard,
// where it fades out.

import { colors } from '../palette';
import { makeGarment } from '../kit/item';
import { pathD, polyD } from '../kit/path';
import { folds, G, groove, light, P, stitch, type Ctx } from '../kit/render';

const W = 620;
const H = 470;
const RIGHT = 579;
const BOTTOM = 440;
const BORDER_TOP = 312;
const BORDER_BOTTOM = 372;

const outline = pathD([0, 0], [
  { to: [RIGHT - 1, 0] },
  { c1: [RIGHT + 1, 140], c2: [RIGHT, 300], to: [RIGHT, BOTTOM - 16] },
  { c1: [RIGHT, BOTTOM], to: [RIGHT - 16, BOTTOM] },
  { c1: [400, BOTTOM + 1], c2: [200, BOTTOM - 1], to: [0, BOTTOM] },
], true);

function border(ctx: Ctx): string {
  const t = ctx.t;
  const band = polyD([[0, BORDER_TOP], [RIGHT + 2, BORDER_TOP], [RIGHT + 2, BORDER_BOTTOM], [0, BORDER_BOTTOM]], true);
  let out = '';
  // flat weave: covers most of the terry grain, slight sheen
  out += P(band, { fill: t.base, 'fill-opacity': 0.75 });
  out += light(ctx, band, 0.3);
  let lines = '';
  for (let y = BORDER_TOP + 2.2; y < BORDER_BOTTOM; y += 2.4) lines += `M0 ${y.toFixed(1)}H${RIGHT + 2}`;
  out += P(lines, { stroke: t.ink, 'stroke-opacity': t.inkA(0.22), 'stroke-width': 0.5 });
  // decorative ladder in the middle of the band
  let ladder = '';
  for (let x = 4; x < RIGHT; x += 7) ladder += `M${x} ${BORDER_TOP + 24}V${BORDER_BOTTOM - 24}`;
  out += P(ladder, { stroke: t.ink, 'stroke-opacity': t.inkA(0.5), 'stroke-width': 1.6 });
  out += P(polyD([[0, BORDER_TOP + 21], [RIGHT + 2, BORDER_TOP + 21]]) + polyD([[0, BORDER_BOTTOM - 21], [RIGHT + 2, BORDER_BOTTOM - 21]]), { stroke: t.ink, 'stroke-opacity': t.inkA(0.5), 'stroke-width': 1 });
  // the terry rises above the flat band on both sides
  out += groove(ctx, polyD([[0, BORDER_TOP], [RIGHT + 2, BORDER_TOP]]), { w: 1.6, dx: 0, dy: 1.2 });
  out += groove(ctx, polyD([[0, BORDER_BOTTOM], [RIGHT + 2, BORDER_BOTTOM]]), { w: 1.6, dx: 0, dy: -1.2 });
  return G({ 'clip-path': ctx.outlineClip }, out);
}

function hems(ctx: Ctx): string {
  let out = '';
  out += G(
    { 'clip-path': ctx.outlineClip },
    groove(ctx, polyD([[0, BOTTOM - 15], [RIGHT - 12, BOTTOM - 15]]), { w: 1.3, dx: 0, dy: 1 }) +
      groove(ctx, polyD([[RIGHT - 12, 0], [RIGHT - 12, BOTTOM - 15]]), { w: 1.3, dx: 1, dy: 0 }) +
      stitch(ctx, polyD([[0, BOTTOM - 8], [RIGHT - 6, BOTTOM - 8], [RIGHT - 6, 0]]), { w: 0.8 }) +
      light(ctx, polyD([[0, BOTTOM - 14], [RIGHT - 11, BOTTOM - 14], [RIGHT - 11, 0], [RIGHT - 1, 0], [RIGHT - 1, BOTTOM - 1], [0, BOTTOM - 1]], true), 0.45),
  );
  return out;
}

export const towelCorner = makeGarment({
  id: 'towel-corner',
  productId: 'towel',
  name: { en: 'Bath towel (corner)', tr: 'Banyo havlusu (köşe)' },
  category: 'home',
  view: 'corner',
  sizeMm: { width: W, height: H },
  outline,
  // the towel goes on beyond the artboard: no shadow or edge on the left and top
  shadowPath: pathD([-80, -80], [{ to: [RIGHT - 1, -80] }, { c1: [RIGHT + 1, 140], c2: [RIGHT, 300], to: [RIGHT, BOTTOM - 16] }, { c1: [RIGHT, BOTTOM], to: [RIGHT - 16, BOTTOM] }, { to: [-80, BOTTOM] }], true),
  rim: pathD([RIGHT, -40], [{ to: [RIGHT, BOTTOM] }, { to: [-40, BOTTOM] }]),
  defaultColors: colors('white', 'natural', 'light-blue', 'heather-grey', 'navy', 'pink', 'sand', 'charcoal'),
  grain: { fx: 0.8, fy: 0.8, k: 0.55 },
  shadow: 7,
  light: { cx: 0.3, cy: 0.3, k: 0.55 },
  // fade out where the towel continues beyond the artboard (left and top)
  mask: (ctx) => {
    const fadeTop = ctx.mask(`<rect x="0" y="0" width="${W}" height="${H}" fill="${ctx.linear([0, 0], [0, 110], [[0, '#000', 1], [1, '#fff', 1]])}"/>`);
    const fadeLeft = ctx.linear([0, 0], [140, 0], [[0, '#000', 1], [1, '#fff', 1]]);
    return ctx.mask(`<g mask="${fadeTop}"><rect x="0" y="0" width="${W}" height="${H}" fill="${fadeLeft}"/></g>`);
  },
  placements: [
    { id: 'towel-corner', name: { en: 'Corner (above the border)', tr: 'Köşe (bordür üstü)' }, center: { x: 470, y: 222 }, maxSize: { width: 150, height: 120 } },
    { id: 'towel-border', name: { en: 'On the border', tr: 'Bordür üzeri' }, center: { x: 400, y: 342 }, maxSize: { width: 260, height: 44 } },
  ],
  draw(ctx) {
    return {
      base: '',
      folds: folds(ctx, (x, y) => [x, y], [
        [60, 120, 520, 250, 30, -20, 0.35, 'f'],
        [40, 240, 300, 300, 22, 10, 0.3, 'r'],
        [430, 60, 560, 160, 18, -10, 0.3, 'f'],
        [470, 380, 570, 430, 40, 0, 0.5, 'l'],
      ]),
      details: border(ctx) + hems(ctx),
    };
  },
});
