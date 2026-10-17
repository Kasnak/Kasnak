// Six-panel structured baseball cap seen from the front (slightly from above): front panels with
// a centre seam, side panels, stitched eyelets, top button, pre-curved visor with stitch rows.
// Adult one-size: crown about 200 mm wide in this view, visor 228 mm.

import { colors } from '../palette';
import { lerp, type Pt } from '../kit/geom';
import { makeGarment } from '../kit/item';
import { pathD, polyD, resample, runD, sampleRun, symPath, symRun, translateRun, type Run } from '../kit/path';
import { circle, dark, edgeLine, ellipse, folds, G, groove, P, stitch, type Ctx } from '../kit/render';

const W = 250;
const H = 222;
const CX = 125;

const crownD = symPath(CX, [CX, 38], [
  { c1: [196, 38], c2: [228, 70], to: [228, 140] },
  { to: [227, 151] },
  { c1: [195, 157], c2: [160, 161], to: [CX, 161] },
]);

/** Visor top surface (shifted down by `dy` for its underside): brim seam, tip, front edge. */
const visorPath = (dy: number): string =>
  symPath(CX, [CX, 161 + dy], [
    { c1: [160, 161 + dy], c2: [200, 158 + dy], to: [226, 151 + dy] },
    { c1: [232, 150 + dy], c2: [237, 156 + dy], to: [237, 166 + dy] },
    { c1: [236, 178 + dy], c2: [226, 186 + dy], to: [205, 194 + dy] },
    { c1: [180, 203 + dy], c2: [150, 206 + dy], to: [CX, 206 + dy] },
  ]);
const visorD = visorPath(0);
const visorUnderD = visorPath(3.5);

const brimSeam: Run = symRun(CX, { start: [CX, 161], segs: [{ c1: [160, 161], c2: [200, 158], to: [226, 151] }] });
/** Back edge (brim seam then the tip) and front edge of the visor, tip to tip, for the stitch rows. */
const visorBack: Run = symRun(CX, { start: [CX, 161], segs: [{ c1: [160, 161], c2: [200, 158], to: [226, 151] }, { c1: [232, 150], c2: [237, 156], to: [237, 166] }] });
const visorFront: Run = symRun(CX, {
  start: [CX, 206],
  segs: [
    { c1: [150, 206], c2: [180, 203], to: [205, 194] },
    { c1: [226, 186], c2: [236, 178], to: [237, 166] },
  ],
});

function crown(ctx: Ctx): string {
  const t = ctx.t;
  let out = '';
  // side panels turn away from the viewer
  for (const s of [1, -1]) {
    const x = (v: number): number => CX + (v - CX) * s;
    const side = pathD([x(127), 40], [{ c1: [x(162), 44], c2: [x(198), 80], to: [x(203), 158] }, { to: [x(240), 158] }, { to: [x(240), 10] }], true);
    out += G({ 'clip-path': ctx.clip(crownD) }, dark(ctx, side, 0.35, 5));
  }
  const dome = ctx.radial([CX - 22, 76], 120, 100, [
    [0, '#fff', t.hA(0.9)],
    [0.5, '#fff', 0],
    [1, '#000', t.sA(0.5)],
  ]);
  out += P(crownD, { fill: dome });
  // front panels: soft structure creases
  out += G(
    { 'clip-path': ctx.clip(crownD) },
    folds(ctx, (x, y) => [CX + x, y], [
      [-40, 150, -30, 120, 5, 2, 0.35, 'f'],
      [36, 150, 28, 124, 4, -2, 0.3, 'r'],
    ]),
  );
  return out;
}

function crownSeams(ctx: Ctx): string {
  let out = '';
  // centre seam with stitching either side
  out += groove(ctx, polyD([[CX, 40], [CX, 161]]), { w: 0.7, dx: 0.4, dy: 0 });
  out += stitch(ctx, polyD([[CX - 2.6, 42], [CX - 2.6, 159]]) + polyD([[CX + 2.6, 42], [CX + 2.6, 159]]), { w: 0.45, dash: 1.4 });
  for (const s of [1, -1]) {
    const x = (v: number): number => CX + (v - CX) * s;
    out += groove(ctx, pathD([x(127), 40], [{ c1: [x(162), 44], c2: [x(198), 80], to: [x(203), 158] }]), { w: 0.7, dx: -0.4 * s, dy: 0 });
    out += stitch(ctx, pathD([x(126), 43], [{ c1: [x(159), 47], c2: [x(194), 81], to: [x(199), 158] }]), { w: 0.45, dash: 1.4 });
    // stitched eyelets on the front and side panels
    for (const [ex, ey] of [
      [CX + 30, 64],
      [CX + 82, 88],
    ] as const) {
      const c: Pt = [x(ex), ey];
      out += circle(c, 2.6, { fill: 'none', stroke: ctx.t.stitch, 'stroke-width': 1.3, 'stroke-opacity': 0.9 });
      out += circle(c, 1.3, { fill: ctx.t.tint(-0.6) });
    }
  }
  // brim seam stitching on the crown
  out += stitch(ctx, runD(translateRun(brimSeam, 0, -4)), { w: 0.45, dash: 1.4 });
  // top button
  out += ellipse([CX, 42.5], 8.5, 4.6, { fill: '#000', 'fill-opacity': ctx.t.sA(1.2), filter: ctx.blur(1) });
  out += ellipse([CX, 40.5], 8, 4.2, { fill: ctx.t.base });
  out += ellipse([CX, 40.5], 8, 4.2, { fill: ctx.radial([CX - 2, 39], 9, 5, [[0, '#fff', ctx.t.hA(1.6)], [1, '#000', ctx.t.sA(0.9)]]) });
  out += ellipse([CX, 40.5], 8, 4.2, { fill: 'none', stroke: ctx.t.edge, 'stroke-opacity': 0.5, 'stroke-width': 0.4 });
  return out;
}

function visor(ctx: Ctx): string {
  const t = ctx.t;
  let out = '';
  // visor thickness / underside
  out += P(visorUnderD, { fill: t.inside });
  out += P(visorUnderD, { fill: '#000', 'fill-opacity': t.sA(0.8) });
  // top surface
  out += P(visorD, { fill: t.base });
  const sheen = ctx.radial([CX - 10, 182], 112, 28, [
    [0, '#fff', t.hA(1)],
    [0.6, '#fff', 0],
    [1, '#000', t.sA(0.7)],
  ]);
  out += P(visorD, { fill: sheen });
  // the crown casts a soft shadow onto the back of the visor
  out += G({ 'clip-path': ctx.clip(visorD) }, P(runD(brimSeam), { fill: 'none', stroke: '#000', 'stroke-opacity': t.sA(1.2), 'stroke-width': 6, filter: ctx.blur(2) }));
  // stitch rows: parallel to the front edge, converging at the tips
  const back = resample(sampleRun(visorBack, 24), 80);
  const front = resample(sampleRun(visorFront, 24), 80);
  let rows = '';
  for (const f of [0.18, 0.32, 0.46, 0.6, 0.74, 0.88]) rows += polyD(back.map((p, i) => lerp(p, front[i], f)));
  out += G({ 'clip-path': ctx.clip(visorD) }, stitch(ctx, rows, { w: 0.45, dash: 1.4, k: 0.9 }));
  out += edgeLine(ctx, visorD, 0.5);
  out += P(runD(translateRun(visorFront, 0, -0.8)), { fill: 'none', stroke: '#fff', 'stroke-opacity': t.hA(1.2), 'stroke-width': 0.8 });
  return out;
}

export const capFront = makeGarment({
  id: 'cap-front',
  productId: 'cap',
  name: { en: 'Cap (front)', tr: 'Kep şapka (ön)' },
  category: 'headwear',
  view: 'front',
  sizeMm: { width: W, height: H },
  outline: crownD + visorD + visorUnderD,
  rim: crownD,
  defaultColors: colors('black', 'navy', 'white', 'red', 'royal-blue', 'heather-grey', 'olive', 'sand', 'forest-green'),
  grain: { fx: 1.6, fy: 1.6, k: 0.14 },
  shadow: 4,
  light: { cx: 0.4, cy: 0.3, k: 0.6 },
  placements: [
    // standard structured-cap front: 4.25–4.5 in × 2.25 in, bottom ~12 mm above the brim
    { id: 'cap-front', name: { en: 'Front panel', tr: 'Ön panel' }, center: { x: CX, y: 112 }, maxSize: { width: 110, height: 55 } },
  ],
  draw(ctx) {
    return {
      base: crown(ctx),
      folds: '',
      details: crownSeams(ctx) + visor(ctx),
    };
  },
});
