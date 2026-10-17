// Baby bodysuit, size 6–12 months laid flat: envelope (lap) shoulders, short sleeves with
// binding, bound leg openings and a three-snap crotch tab. Chest 230 mm, length 404 mm.

import { colors } from '../palette';
import type { Pt } from '../kit/geom';
import { makeGarment } from '../kit/item';
import { bend, offsetPolyline, pathD, polyD, sampleRun, type Run } from '../kit/path';
import { crewFront, cuffs, snap } from '../kit/parts';
import { dark, edgeLine, folds, G, groove, P, stitch, type Ctx, type FoldSpec } from '../kit/render';
import { buildTop } from '../kit/top';

const W = 440;
const H = 478;
const CX = 220;
const Y0 = 40;

const g = buildTop({
  cx: CX,
  y0: Y0,
  neckHalf: 64,
  neck: { kind: 'dip', depth: 11 },
  shoulder: [114, 22],
  sleeve: { angle: 26, length: 70, end: 82, capBulge: 3, underBulge: -2 },
  cuff: { length: 9, end: 80 },
  armpit: [108, 92],
  lower: [
    { c1: [112, 150], c2: [122, 200], to: [121, 238] },
    { c1: [118, 296], c2: [66, 318], to: [40, 362] },
    { to: [38, 398] },
    { c1: [38, 404], to: [32, 404] },
    { to: [0, 404] },
  ],
});
const R = g.R;

function lapShoulders(ctx: Ctx): string {
  let out = '';
  for (const s of [1, -1]) {
    const edge = pathD(R(58 * s, 2), [{ c1: R(72 * s, 10), c2: R(90 * s, 22), to: R(106 * s, 38) }]);
    out += G({ 'clip-path': ctx.outlineClip }, P(edge, { fill: 'none', stroke: '#000', 'stroke-opacity': ctx.t.sA(1.3), 'stroke-width': 4, filter: ctx.blur(1.5), transform: 'translate(0 2)' }));
    out += edgeLine(ctx, edge, 0.7);
    out += stitch(ctx, pathD(R(58 * s, -2), [{ c1: R(72 * s, 5), c2: R(92 * s, 17), to: R(108 * s, 32) }]), { w: 0.5, dash: 1.8 });
  }
  return out;
}

function legBindings(ctx: Ctx): string {
  const leg: Run = { start: R(121, 238), segs: [{ c1: R(118, 296), c2: R(66, 318), to: R(40, 362) }] };
  const pts = sampleRun(leg, 24);
  // the binding lies inside the outline: offset to the right of travel (towards the body)
  const inner = offsetPolyline(pts, -8);
  const st = offsetPolyline(pts, -6.5);
  let out = '';
  for (const m of [(p: Pt) => p, g.mirror]) {
    out += edgeLine(ctx, polyD(inner.map(m)), 0.6) + stitch(ctx, polyD(st.map(m)), { w: 0.5, dash: 1.8 });
  }
  return out;
}

function tab(ctx: Ctx): string {
  let out = groove(ctx, polyD([R(-40, 362), R(40, 362)]), { w: 0.9 });
  out += dark(ctx, polyD([R(-40, 362), R(40, 362), R(40, 368), R(-40, 368)], true), 0.5, 2);
  out += stitch(ctx, polyD([R(-38, 397), R(38, 397)]), { w: 0.5, dash: 1.8 });
  for (const x of [-22, 0, 22]) out += snap(ctx, R(x, 384), 4.2);
  return out;
}

const FOLDS: FoldSpec[] = [
  [104, 100, 50, 150, 5, 5, 0.4, 'f'],
  [-104, 100, -52, 146, 5, -5, 0.4, 'r'],
  [-90, 230, 10, 214, 6, -6, 0.35, 'f'],
  [20, 270, 100, 262, 5, -4, 0.3, 'r'],
  [-70, 330, -30, 356, 5, 3, 0.3, 'f'],
  [-60, 110, 60, 104, 50, -4, 0.35, 'l'],
];

export const bodysuitFront = makeGarment({
  id: 'bodysuit-front',
  productId: 'bodysuit',
  name: { en: 'Baby bodysuit (front)', tr: 'Bebek badi (ön)' },
  category: 'baby',
  view: 'front',
  sizeMm: { width: W, height: H },
  outline: g.outline,
  defaultColors: colors('white', 'light-blue', 'pink', 'yellow', 'heather-grey', 'natural', 'navy'),
  grain: { fx: 1.6, fy: 0.8, k: 0.12 },
  placements: [
    { id: 'chest', name: { en: 'Chest', tr: 'Göğüs' }, center: { x: CX, y: Y0 + 130 }, maxSize: { width: 100, height: 90 } },
    { id: 'left-chest', name: { en: 'Left chest (small)', tr: 'Sol göğüs (küçük)' }, center: { x: CX + 52, y: Y0 + 104 }, maxSize: { width: 50, height: 50 } },
    { id: 'tummy', name: { en: 'Tummy', tr: 'Karın' }, center: { x: CX, y: Y0 + 260 }, maxSize: { width: 130, height: 100 } },
  ],
  draw(ctx) {
    const arm = groove(ctx, pathD(g.shoulder, [bend(g.shoulder, g.armpit, -2)]), { w: 0.8 }) + groove(ctx, pathD(g.mirror(g.shoulder), [bend(g.mirror(g.shoulder), g.mirror(g.armpit), 2)]), { w: 0.8, dx: -0.5 });
    return {
      base: crewFront(ctx, g, { depth: 52, rib: 9, knit: false }),
      folds: folds(ctx, R, FOLDS),
      details: arm + cuffs(ctx, g, 9, 2.4) + lapShoulders(ctx) + legBindings(ctx) + tab(ctx),
    };
  },
});
