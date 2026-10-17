// Pullover hoodie, adult M laid flat: dropped shoulders, long sleeves with rib cuffs, rib hem
// band, kangaroo pocket, lined hood with drawstrings. Chest 568 mm, length 695 mm from the HPS.

import { colors } from '../palette';
import { add, lerp, mul, type Pt } from '../kit/geom';
import { makeGarment } from '../kit/item';
import { bend, offsetPolyline, pathD, polyD, runD, sampleRun, symPath, symRun, type Run } from '../kit/path';
import { cord, cuffs, eyelet, hemBand, sleevePlacement, uRun } from '../kit/parts';
import { dark, edgeLine, folds, G, groove, light, P, stitch, type Ctx, type FoldSpec } from '../kit/render';
import { buildTop, type TopGeom } from '../kit/top';
import { PLACEMENT_NAMES } from './tshirt';

const W = 1330;
const H = 1060;
const CX = 665;
const Y0 = 330;
const BAND_TOP = 622;

const geom = (back: boolean): TopGeom =>
  buildTop({
    cx: CX,
    y0: Y0,
    neckHalf: 100,
    neck: back ? { kind: 'dip', depth: 18 } : { kind: 'u', depth: 88 },
    shoulder: [292, 52],
    sleeve: { angle: 56, length: 560, end: 122, capBulge: 6, underBulge: -6 },
    cuff: { length: 70, end: 92 },
    armpit: [284, 282],
    lower: [
      bend([284, 282], [282, 592], -2),
      { c1: [282, 608], c2: [268, 616], to: [265, BAND_TOP] },
      { to: [265, 686] },
      { c1: [265, 692], to: [259, 692] },
      { c1: [150, 694], c2: [60, 695], to: [0, 695] },
    ],
  });

const FRONT = geom(false);
const BACK = geom(true);

// Hood seen from the front (lying flat behind the body): exterior, drawstring casing, lining.
const hoodExterior = (g: TopGeom): string =>
  symPath(CX, g.R(0, -300), [
    { c1: g.R(106, -300), c2: g.R(182, -222), to: g.R(182, -126) },
    { c1: g.R(182, -46), c2: g.R(152, 4), to: g.R(118, 40) },
    { to: g.R(70, 110) },
    { to: g.R(0, 110) },
  ]);
const casingOuter = (g: TopGeom): Run => ({
  start: g.R(0, -282),
  segs: [
    { c1: g.R(96, -282), c2: g.R(164, -212), to: g.R(164, -124) },
    { c1: g.R(164, -36), c2: g.R(84, 40), to: g.R(0, 90) },
  ],
});
const liningEdge = (g: TopGeom): Run => ({
  start: g.R(0, -252),
  segs: [
    { c1: g.R(78, -252), c2: g.R(138, -196), to: g.R(138, -120) },
    { c1: g.R(138, -44), c2: g.R(72, 24), to: g.R(0, 64) },
  ],
});
const closedSym = (r: Run): string => symPath(CX, r.start, r.segs);

/** Points of a run offset sideways (positive = left of travel). */
const offsetRunD = (r: Run, d: number): string => polyD(offsetPolyline(sampleRun(r, 20), d));

function hoodFront(ctx: Ctx, g: TopGeom): string {
  const t = ctx.t;
  const ext = hoodExterior(g);
  const cas = closedSym(casingOuter(g));
  const lin = closedSym(liningEdge(g));
  let out = '';
  // exterior rim turns away: darker towards its outer edge
  out += G({ 'clip-path': ctx.clip(ext) }, dark(ctx, ext, 0.55) + P(ext, { fill: 'none', stroke: '#000', 'stroke-opacity': t.sA(0.9), 'stroke-width': 26, filter: ctx.blur(8) }));
  // casing band
  out += P(cas, { fill: '#000', 'fill-opacity': t.sA(0.8), filter: ctx.blur(3), transform: 'translate(0 2)' });
  out += P(cas, { fill: t.base });
  out += G({ 'clip-path': ctx.clip(cas) }, P(cas, { fill: 'none', stroke: '#fff', 'stroke-opacity': t.hA(0.8), 'stroke-width': 10, filter: ctx.blur(3) }));
  out += edgeLine(ctx, cas, 0.8);
  // lining (inside of the hood), deeper towards the bottom where it tucks into the neck
  const liningShade = ctx.radial(g.R(-20, -150), 190, 260, [
    [0, '#fff', t.hA(0.5)],
    [0.55, '#000', t.sA(0.4)],
    [1, '#000', t.sA(1.6)],
  ]);
  out += P(lin, { fill: t.inside }) + P(lin, { fill: liningShade });
  out += G({ 'clip-path': ctx.clip(lin) }, P(lin, { fill: 'none', stroke: '#000', 'stroke-opacity': t.sA(1.4), 'stroke-width': 12, filter: ctx.blur(4) }));
  // hood centre seam inside
  out += G({ 'clip-path': ctx.clip(lin) }, groove(ctx, polyD([g.R(0, -252), g.R(0, 70)]), { w: 1 }) + stitch(ctx, polyD([g.R(4, -250), g.R(4, 70)]), { w: 0.6 }));
  out += edgeLine(ctx, lin, 0.8);
  // casing stitches (both rows), drawn per half so they stay on the band
  const outerR = casingOuter(g);
  const liningR = liningEdge(g);
  const outerFull = symRun(CX, outerR);
  const liningFull = symRun(CX, liningR);
  out += G({ 'clip-path': ctx.clip(cas) }, stitch(ctx, offsetRunD(outerFull, 6) + offsetRunD(liningFull, -6), { w: 0.65 }));
  // crossover of the two casing ends at the neck
  out += edgeLine(ctx, pathD(g.R(-58, 52), [{ c1: g.R(-30, 70), c2: g.R(-6, 84), to: g.R(14, 92) }]), 0.8);
  return out;
}

function kangaroo(ctx: Ctx, g: TopGeom): string {
  const t = ctx.t;
  const R = g.R;
  const opening: Run = { start: R(150, 430), segs: [{ c1: R(172, 480), c2: R(196, 538), to: R(204, 580) }] };
  const d = pathD(R(-150, 430), [{ to: R(150, 430) }, ...opening.segs, { to: R(206, BAND_TOP) }, { to: R(-206, BAND_TOP) }, { to: R(-204, 580) }, { c1: R(-196, 538), c2: R(-172, 480), to: R(-150, 430) }], true);
  const left: Run = { start: R(-150, 430), segs: [{ c1: R(-172, 480), c2: R(-196, 538), to: R(-204, 580) }] };
  let out = '';
  // the pocket's free edges stand off the body a little
  for (const [r, dx] of [
    [opening, 3],
    [left, -3],
  ] as const) {
    out += P(runD(r), { fill: 'none', stroke: '#000', 'stroke-opacity': t.sA(1.4), 'stroke-width': 7, filter: ctx.blur(2.6), transform: `translate(${dx} 3)` });
  }
  out += P(d, { fill: t.base });
  out += G({ 'clip-path': ctx.clip(d) }, light(ctx, pathD(R(-120, 450), [{ c1: R(-60, 440), c2: R(60, 440), to: R(120, 450) }, { to: R(150, 600) }, { to: R(-150, 600) }], true), 0.25, 22));
  out += edgeLine(ctx, d, 0.8);
  // binding of the openings and topstitching
  out += stitch(ctx, offsetRunD(opening, 7) + offsetRunD(left, -7));
  out += stitch(ctx, polyD([R(-150, 436), R(150, 436)]) + polyD([R(-204, 586), R(-205, BAND_TOP - 4)]) + polyD([R(204, 586), R(205, BAND_TOP - 4)]));
  out += G({ 'clip-path': ctx.clip(d) }, P(runD(opening), { fill: 'none', stroke: '#fff', 'stroke-opacity': t.hA(1.2), 'stroke-width': 2.5, transform: 'translate(-2 0)' }));
  return out;
}

const SLEEVE_FOLDS = (g: TopGeom): FoldSpec[] => {
  // folds across the sleeve at fractions of its length (relative coordinates)
  const top = lerp(g.shoulder, g.armpit, 0.5);
  const end = lerp(g.cuffOut, g.cuffIn, 0.5);
  const list: FoldSpec[] = [];
  const across = g.nIn;
  for (const [f, w, k, skew] of [
    [0.32, 8, 0.45, 18],
    [0.52, 9, 0.55, -14],
    [0.62, 7, 0.4, 10],
    [0.82, 7, 0.4, -8],
  ] as const) {
    const c = lerp(top, end, f);
    const a = add(add(c, mul(across, -46)), mul(g.dir, skew));
    const b = add(add(c, mul(across, 50)), mul(g.dir, -skew));
    for (const m of [(p: Pt) => p, g.mirror]) {
      const pa = m(a);
      const pb = m(b);
      list.push([pa[0] - CX, pa[1] - Y0, pb[0] - CX, pb[1] - Y0, w, 4, k, 'f']);
    }
  }
  return list;
};

const BODY_FOLDS: FoldSpec[] = [
  [276, 300, 160, 380, 9, 10, 0.45, 'f'],
  [-276, 302, -166, 372, 8, -9, 0.42, 'r'],
  [-170, 250, 150, 240, 120, -10, 0.4, 'l'],
  // blousing above the hem band
  [-240, 560, -228, 618, 7, 2, 0.35, 'f'],
  [-160, 575, -152, 618, 6, -2, 0.3, 'r'],
  [230, 562, 222, 618, 7, -2, 0.35, 'r'],
  [-260, 470, -60, 440, 9, -10, 0.3, 'f'],
];

function bodyDetails(ctx: Ctx, g: TopGeom): string {
  let out = '';
  out += groove(ctx, pathD(g.shoulder, [bend(g.shoulder, g.armpit, -3)])) + groove(ctx, pathD(g.mirror(g.shoulder), [bend(g.mirror(g.shoulder), g.mirror(g.armpit), 3)]), { dx: -0.5 });
  out += cuffs(ctx, g, 70);
  out += hemBand(ctx, CX, Y0 + BAND_TOP, Y0 + 692, 270);
  return out;
}

const HOODIE_COLORS = colors('heather-grey', 'black', 'navy', 'white', 'charcoal', 'burgundy', 'forest-green', 'royal-blue', 'sand', 'pink');

export const hoodieFront = makeGarment({
  id: 'hoodie-front',
  productId: 'hoodie',
  name: { en: 'Hoodie (front)', tr: 'Kapüşonlu sweatshirt (ön)' },
  category: 'tops',
  view: 'front',
  sizeMm: { width: W, height: H },
  outline: hoodExterior(FRONT) + FRONT.outline,
  rim: FRONT.outline,
  defaultColors: HOODIE_COLORS,
  grain: { fx: 1.2, fy: 0.7, k: 0.2 },
  placements: [
    { id: 'left-chest', name: PLACEMENT_NAMES.leftChest, center: { x: CX + 108, y: Y0 + 200 }, maxSize: { width: 100, height: 100 } },
    { id: 'centre-chest', name: PLACEMENT_NAMES.centreChest, center: { x: CX, y: Y0 + 315 }, maxSize: { width: 250, height: 130 } },
    sleevePlacement(FRONT, { id: 'left-sleeve', name: PLACEMENT_NAMES.leftSleeve, t: 0.3, size: { width: 80, height: 80 }, view: 'front' }),
  ],
  draw(ctx) {
    const g = FRONT;
    const t = ctx.t;
    // hood behind, then the body painted over it
    let base = hoodFront(ctx, g);
    base += P(g.outline, { fill: t.base });
    // the body's neckline casts a shadow on the hood lining
    const neck = uRun(CX, Y0, 100, 88);
    base += G({ 'clip-path': ctx.clip(closedSym(casingOuter(g))) }, P(runD(neck), { fill: 'none', stroke: '#000', 'stroke-opacity': t.sA(1.2), 'stroke-width': 8, filter: ctx.blur(3), transform: 'translate(0 -2)' }));
    base += kangaroo(ctx, g);
    const strings =
      cord(ctx, { start: g.R(36, 63), segs: [{ c1: g.R(42, 120), c2: g.R(48, 180), to: g.R(44, 246) }] }, 7, 24) +
      cord(ctx, { start: g.R(-36, 63), segs: [{ c1: g.R(-42, 130), c2: g.R(-34, 196), to: g.R(-40, 262) }] }, 7, 24);
    return {
      base,
      folds: folds(ctx, g.R, [...BODY_FOLDS, ...SLEEVE_FOLDS(g)]),
      details:
        bodyDetails(ctx, g) +
        groove(ctx, runD(neck), { w: 1.1 }) +
        stitch(ctx, runD(uRun(CX, Y0 + 5, 100, 88))) +
        edgeLine(ctx, runD(neck), 0.8) +
        eyelet(ctx, g.R(36, 63), 5) +
        eyelet(ctx, g.R(-36, 63), 5),
      over: strings,
    };
  },
});

// Hood seen from the back: it lies flat above the shoulders, over the back neckline.
const hoodBackD = symPath(CX, BACK.R(0, -305), [
  { c1: BACK.R(110, -305), c2: BACK.R(184, -226), to: BACK.R(184, -128) },
  { c1: BACK.R(184, -50), c2: BACK.R(160, 2), to: BACK.R(128, 26) },
  { c1: BACK.R(90, 40), c2: BACK.R(40, 44), to: BACK.R(0, 44) },
]);

function hoodBack(ctx: Ctx, g: TopGeom): string {
  const t = ctx.t;
  const d = hoodBackD;
  let out = '';
  out += G({ 'clip-path': ctx.clip(g.outline) }, P(d, { fill: '#000', 'fill-opacity': t.sA(1.3) + 0.06, filter: ctx.blur(5), transform: 'translate(0 5)' }));
  out += P(d, { fill: t.base });
  const dome = ctx.radial(g.R(-30, -170), 200, 230, [
    [0, '#fff', t.hA(0.7)],
    [0.55, '#fff', 0],
    [0.8, '#000', t.sA(0.2)],
    [1, '#000', t.sA(0.9)],
  ]);
  out += P(d, { fill: dome });
  out += G(
    { 'clip-path': ctx.clip(d) },
    P(d, { fill: 'none', stroke: '#000', 'stroke-opacity': t.sA(0.8), 'stroke-width': 16, filter: ctx.blur(5) }) +
      dark(ctx, pathD(g.R(-150, 10), [{ c1: g.R(-60, 30), c2: g.R(60, 30), to: g.R(150, 10) }, { to: g.R(150, 50) }, { to: g.R(-150, 50) }], true), 0.5, 8) +
      folds(ctx, g.R, [
        [-120, -60, -40, 0, 9, -6, 0.4, 'f'],
        [110, -80, 40, -10, 8, 6, 0.35, 'r'],
      ]),
  );
  // centre seam with twin topstitching
  out += G({ 'clip-path': ctx.clip(d) }, groove(ctx, polyD([g.R(0, -305), g.R(0, 46)]), { w: 1.1 }) + stitch(ctx, polyD([g.R(-4, -300), g.R(-4, 46)]) + polyD([g.R(4, -300), g.R(4, 46)]), { w: 0.65 }));
  out += edgeLine(ctx, d, 0.8);
  // the casing band edge peeks along the outer rim
  const rim: Run = {
    start: g.R(0, -296),
    segs: [
      { c1: g.R(104, -296), c2: g.R(175, -222), to: g.R(175, -128) },
      { c1: g.R(175, -54), c2: g.R(154, -4), to: g.R(124, 20) },
    ],
  };
  out += G({ 'clip-path': ctx.clip(d) }, stitch(ctx, runD(symRun(CX, rim)), { w: 0.6, k: 0.8 }));
  return out;
}

const BACK_FOLDS: FoldSpec[] = [
  [276, 300, 160, 380, 9, 10, 0.45, 'f'],
  [-276, 302, -166, 372, 8, -9, 0.42, 'r'],
  [-190, 170, -50, 230, 60, 6, 0.35, 'l'],
  [50, 230, 190, 170, 60, 6, 0.35, 'l'],
  [-240, 470, -20, 500, 10, 12, 0.4, 'f'],
  [40, 450, 240, 440, 9, -8, 0.35, 'r'],
  [-200, 565, -190, 618, 7, 2, 0.35, 'f'],
  [180, 568, 172, 618, 6, -2, 0.3, 'r'],
];

export const hoodieBack = makeGarment({
  id: 'hoodie-back',
  productId: 'hoodie',
  name: { en: 'Hoodie (back)', tr: 'Kapüşonlu sweatshirt (arka)' },
  category: 'tops',
  view: 'back',
  sizeMm: { width: W, height: H },
  outline: hoodBackD + BACK.outline,
  rim: BACK.outline,
  defaultColors: HOODIE_COLORS,
  grain: { fx: 1.2, fy: 0.7, k: 0.2 },
  placements: [
    { id: 'back-yoke', name: PLACEMENT_NAMES.backYoke, center: { x: CX, y: Y0 + 110 }, maxSize: { width: 250, height: 70 } },
    { id: 'full-back', name: PLACEMENT_NAMES.fullBack, center: { x: CX, y: Y0 + 330 }, maxSize: { width: 300, height: 330 } },
  ],
  draw(ctx) {
    const g = BACK;
    return {
      base: '',
      folds: folds(ctx, g.R, [...BACK_FOLDS, ...SLEEVE_FOLDS(g)]),
      details: bodyDetails(ctx, g) + hoodBack(ctx, g),
    };
  },
});

