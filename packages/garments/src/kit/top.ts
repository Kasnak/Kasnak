// Parametric body for "tops" laid flat (tees, polos, hoodies, sweatshirts, jackets, bodysuits,
// dresses): neck, shoulder, sleeve (optional cuff), underarm, then a garment-specific lower part.
// The outline is symmetric; all points returned are on the right half (viewer's right).

import { add, dirDeg, mul, type Pt } from './geom';
import { bend, line, mirrorPt, symPath, symRun, translateSeg, type Run, type Seg } from './path';

export interface TopSpec {
  /** Centre line x and the shoulder/neck point (HPS) height, artboard mm. */
  cx: number;
  y0: number;
  /** Half the neck width between the two HPS points. */
  neckHalf: number;
  /** Top edge between the HPS points: a shallow dip (back neckline / collar) or a deep U (front neck opening). */
  neck: { kind: 'dip' | 'u'; depth: number };
  /** Right shoulder point, relative to (cx, y0). */
  shoulder: Pt;
  shoulderBulge?: number;
  sleeve: { angle: number; length: number; end: number; capBulge?: number; underBulge?: number };
  cuff?: { length: number; end: number };
  /** Right underarm point, relative. */
  armpit: Pt;
  /** Segments (relative coordinates) from the armpit down to the bottom centre (x = 0). */
  lower: Seg[];
}

export interface TopGeom {
  cx: number;
  y0: number;
  neckHalf: number;
  neckDepth: number;
  outline: string;
  hps: Pt;
  shoulder: Pt;
  sleeveOut: Pt;
  sleeveIn: Pt;
  cuffOut: Pt;
  cuffIn: Pt;
  armpit: Pt;
  /** Sleeve direction (shoulder → cuff) and its inward normal (top edge → underside). */
  dir: Pt;
  nIn: Pt;
  /** Silhouette top edge from the left HPS to the right HPS. */
  neckEdge: Run;
  /** Relative → absolute. */
  R(x: number, y: number): Pt;
  mirror(p: Pt): Pt;
}

export function buildTop(s: TopSpec): TopGeom {
  const R = (x: number, y: number): Pt => [s.cx + x, s.y0 + y];
  const nh = s.neckHalf;
  const d = s.neck.depth;
  const hps = R(nh, 0);
  const start = R(0, d);
  const neckSeg: Seg =
    s.neck.kind === 'u' ? { c1: R(nh * 0.55, d), c2: R(nh, d * 0.62), to: hps } : { c1: R(nh * 0.5, d), c2: R(nh * 0.86, d * 0.28), to: hps };
  const shoulder = R(s.shoulder[0], s.shoulder[1]);
  const dir = dirDeg(s.sleeve.angle);
  const nIn: Pt = [-dir[1], dir[0]];
  const sleeveOut = add(shoulder, mul(dir, s.sleeve.length));
  const sleeveIn = add(sleeveOut, mul(nIn, s.sleeve.end));
  let cuffOut = sleeveOut;
  let cuffIn = sleeveIn;
  const segs: Seg[] = [neckSeg, bend(hps, shoulder, s.shoulderBulge ?? 0), bend(shoulder, sleeveOut, s.sleeve.capBulge ?? 4)];
  if (s.cuff) {
    const inset = (s.sleeve.end - s.cuff.end) / 2;
    cuffOut = add(add(sleeveOut, mul(dir, s.cuff.length)), mul(nIn, inset));
    cuffIn = add(cuffOut, mul(nIn, s.cuff.end));
    segs.push(line(cuffOut), line(cuffIn), line(sleeveIn));
  } else {
    segs.push(line(sleeveIn));
  }
  const armpit = R(s.armpit[0], s.armpit[1]);
  segs.push(bend(sleeveIn, armpit, s.sleeve.underBulge ?? -3));
  for (const seg of s.lower) segs.push(translateSeg(seg, s.cx, s.y0));
  const neckRight: Run = { start, segs: [neckSeg] };
  return {
    cx: s.cx,
    y0: s.y0,
    neckHalf: nh,
    neckDepth: d,
    outline: symPath(s.cx, start, segs),
    hps,
    shoulder,
    sleeveOut,
    sleeveIn,
    cuffOut,
    cuffIn,
    armpit,
    dir,
    nIn,
    neckEdge: symRun(s.cx, neckRight),
    R,
    mirror: (p: Pt) => mirrorPt(p, s.cx),
  };
}
