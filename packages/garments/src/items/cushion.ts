// Square cushion / pillow, 45 × 45 cm, plumply filled: concave sides, pointed corners with small
// pleats, knife-edge seam.

import { colors } from '../palette';
import type { Pt } from '../kit/geom';
import { makeGarment } from '../kit/item';
import { flattenPath, offsetPolyline, polyD, symPath } from '../kit/path';
import { folds, G, groove, type FoldSpec } from '../kit/render';

const W = 500;
const H = 500;
const CX = 250;
const CY = 244;

const outline = symPath(CX, [CX, 32], [
  { c1: [330, 30], c2: [420, 24], to: [477, 18] },
  { c1: [467, 92], c2: [464, 168], to: [465, CY] },
  { c1: [466, 320], c2: [468, 396], to: [477, 470] },
  { c1: [420, 464], c2: [330, 458], to: [CX, 456] },
]);

/** Pleats radiating from each corner (mirrored to all four corners). */
function cornerFolds(): FoldSpec[] {
  const one: [number, number, number, number, number, number, number][] = [
    [470, 26, 404, 70, 5, 4, 0.5],
    [466, 30, 420, 100, 4, -3, 0.4],
    [462, 24, 380, 44, 4, -2, 0.35],
  ];
  const list: FoldSpec[] = [];
  for (const [sx, sy] of [
    [1, 1],
    [-1, 1],
    [1, -1],
    [-1, -1],
  ]) {
    for (const [x1, y1, x2, y2, w, c, k] of one) {
      const m = (x: number, y: number): Pt => [CX + (x - CX) * sx, CY + (y - CY) * sy];
      const a = m(x1, y1);
      const b = m(x2, y2);
      list.push([a[0], a[1], b[0], b[1], w, c * sx * sy, k, sx * sy > 0 ? 'f' : 'r']);
    }
  }
  return list;
}

export const cushionFront = makeGarment({
  id: 'cushion-front',
  productId: 'cushion',
  name: { en: 'Cushion', tr: 'Kırlent' },
  category: 'home',
  view: 'front',
  sizeMm: { width: W, height: H },
  outline,
  defaultColors: colors('natural', 'heather-grey', 'navy', 'sand', 'forest-green', 'burgundy', 'white', 'yellow', 'charcoal'),
  grain: { fx: 1.1, fy: 1.1, k: 0.35 },
  light: { cx: 0.42, cy: 0.38, k: 1.4, rim: 34 },
  placements: [{ id: 'cushion-centre', name: { en: 'Cushion centre', tr: 'Kırlent ortası' }, center: { x: CX, y: CY }, maxSize: { width: 280, height: 280 } }],
  draw(ctx) {
    const seam = polyD(offsetPolyline(flattenPath(outline)[0], -4), true);
    return {
      base: '',
      folds: folds(ctx, (x, y) => [x, y], [...cornerFolds(), [120, 120, 380, 140, 120, -10, 0.45, 'l']]),
      details: G({ 'clip-path': ctx.outlineClip }, groove(ctx, seam, { w: 1, dx: 0.4, dy: 0.6 })),
    };
  },
});
