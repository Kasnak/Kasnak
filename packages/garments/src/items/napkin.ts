// Handkerchief / table napkin, 30 × 30 cm laid flat: narrow rolled hem with mitred corners and the
// soft cross creases of being folded in quarters.

import { colors } from '../palette';
import { makeGarment } from '../kit/item';
import { pathD, polyD } from '../kit/path';
import { dark, G, groove, light, P, stitch, streak } from '../kit/render';

const W = 340;
const H = 346;
const X0 = 20;
const Y0 = 18;
const S = 300;
const X1 = X0 + S;
const Y1 = Y0 + S;

const outline = pathD([X0, Y0], [
  { c1: [120, Y0 - 1.5], c2: [220, Y0 + 1.5], to: [X1, Y0] },
  { c1: [X1 + 1.5, 118], c2: [X1 - 1.5, 218], to: [X1, Y1] },
  { c1: [220, Y1 + 1.5], c2: [120, Y1 - 1.5], to: [X0, Y1] },
  { c1: [X0 - 1.5, 218], c2: [X0 + 1.5, 118], to: [X0, Y0] },
], true);

const inset = (d: number): string => polyD([[X0 + d, Y0 + d], [X1 - d, Y0 + d], [X1 - d, Y1 - d], [X0 + d, Y1 - d]], true);
/** Counter-clockwise version, to cut a hole (nonzero fill) inside a clockwise square. */
const insetCCW = (d: number): string => polyD([[X0 + d, Y0 + d], [X0 + d, Y1 - d], [X1 - d, Y1 - d], [X1 - d, Y0 + d]], true);

export const napkinFront = makeGarment({
  id: 'napkin-front',
  productId: 'napkin',
  name: { en: 'Handkerchief / napkin', tr: 'Mendil / peçete' },
  category: 'home',
  view: 'front',
  sizeMm: { width: W, height: H },
  outline,
  defaultColors: colors('white', 'natural', 'light-blue', 'sand', 'navy', 'red', 'pink', 'olive'),
  grain: { fx: 1.4, fy: 1.4, k: 0.3 },
  shadow: 3.5,
  light: { cx: 0.4, cy: 0.35, k: 0.6, rim: 2.5 },
  placements: [
    { id: 'napkin-corner', name: { en: 'Corner monogram', tr: 'Köşe monogramı' }, center: { x: X1 - 58, y: Y1 - 58 }, maxSize: { width: 70, height: 70 } },
    { id: 'napkin-centre', name: { en: 'Centre', tr: 'Orta' }, center: { x: X0 + S / 2, y: Y0 + S / 2 }, maxSize: { width: 150, height: 150 } },
  ],
  draw(ctx) {
    const cx = X0 + S / 2;
    const cy = Y0 + S / 2;
    // quarter-fold creases: a soft valley with a lit ridge beside it
    const creases =
      dark(ctx, streak([cx, Y0], [cx, Y1], 5, 1.5), 0.55, 1.6) +
      light(ctx, streak([cx + 3.5, Y0], [cx + 3.5, Y1], 4, 1.5), 0.7, 1.4) +
      dark(ctx, streak([X0, cy], [X1, cy], 5, -1.5), 0.5, 1.6) +
      light(ctx, streak([X0, cy - 3.5], [X1, cy - 3.5], 4, -1.5), 0.6, 1.4) +
      light(ctx, polyD([[X0, Y0], [cx - 20, Y0], [X0, cy - 20]], true), 0.25, 20);
    let corners = '';
    for (const [x, y, dx, dy] of [
      [X0, Y0, 1, 1],
      [X1, Y0, -1, 1],
      [X1, Y1, -1, -1],
      [X0, Y1, 1, -1],
    ]) corners += polyD([[x, y], [x + 6 * dx, y + 6 * dy]]);
    return {
      base: '',
      folds: creases,
      details: G(
        { 'clip-path': ctx.outlineClip },
        groove(ctx, inset(6.5), { w: 0.8 }) + stitch(ctx, inset(5), { w: 0.55, dash: 1.6 }) + P(corners, { stroke: '#000', 'stroke-opacity': ctx.t.sA(1.2), 'stroke-width': 0.6 }) + light(ctx, inset(0) + insetCCW(6.5), 0.4),
      ),
    };
  },
});
