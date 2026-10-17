// Reusable garment parts: necklines, collars, hems, buttons, eyelets, snaps, cords and straps.

import { add, dirDeg, lerp, mul, unit, type Pt } from './geom';
import {
  bandD,
  endOf,
  pathD,
  polyD,
  resample,
  reverseRun,
  runD,
  sampleRun,
  polylineLength,
  translateRun,
  type Run,
} from './path';
import { circle, dark, edgeLine, G, groove, light, metal, P, ribs, stitch, type Ctx } from './render';
import type { TopGeom } from './top';
import type { Placement } from '../types';

/** Evenly spaced points (by arc length) along a run, about one every `spacing` mm. */
export function spaced(r: Run, spacing: number): Pt[] {
  const pts = sampleRun(r, 24);
  const n = Math.max(2, Math.round(polylineLength(pts) / spacing));
  return resample(pts, n);
}

/** Same number of evenly spaced points on two runs (for rib lines between two edges). */
export function pairs(a: Run, b: Run, spacing: number): [Pt[], Pt[]] {
  const pa = sampleRun(a, 24);
  const pb = sampleRun(b, 24);
  const n = Math.max(2, Math.round(Math.max(polylineLength(pa), polylineLength(pb)) / spacing));
  return [resample(pa, n), resample(pb, n)];
}

/** U-shaped neckline from the left end to the right end. */
export function uRun(cx: number, top: number, half: number, depth: number): Run {
  return {
    start: [cx - half, top],
    segs: [
      { c1: [cx - half, top + depth * 0.62], c2: [cx - half * 0.55, top + depth], to: [cx, top + depth] },
      { c1: [cx + half * 0.55, top + depth], c2: [cx + half, top + depth * 0.62], to: [cx + half, top] },
    ],
  };
}

/**
 * Crew neck seen from the front: front rib band, the inside of the back neck (in shade) and the
 * back rib band along the silhouette's top edge.
 */
export function crewFront(ctx: Ctx, g: TopGeom, o: { depth: number; rib: number; knit?: boolean }): string {
  const { cx, y0 } = g;
  const nh = g.neckHalf;
  const r = o.rib;
  const outer = uRun(cx, y0, nh, o.depth);
  const nh2 = nh - r * 0.95;
  const inner = uRun(cx, y0 + 1.5, nh2, o.depth - r - 1.5);
  const dipC = y0 + g.neckDepth + r * 1.3;
  const backInner: Run = {
    start: [cx - nh2, y0 + 1.5],
    segs: [{ c1: [cx - nh2 * 0.45, dipC], c2: [cx + nh2 * 0.45, dipC], to: [cx + nh2, y0 + 1.5] }],
  };
  const insideD = pathD(backInner.start, [...backInner.segs, ...reverseRun(inner).segs], true);
  const t = ctx.t;
  const insideShade = ctx.linear([0, y0], [0, y0 + o.depth - r], [
    [0, '#000', t.sA(1.6)],
    [0.55, '#000', t.sA(0.7)],
    [1, '#000', t.sA(0.25)],
  ]);
  let out = P(insideD, { fill: t.inside });
  out += P(insideD, { fill: insideShade });
  // shadow the front band casts into the opening
  out += G({ 'clip-path': ctx.clip(insideD) }, P(runD(inner), { fill: 'none', stroke: '#000', 'stroke-opacity': t.sA(1.2), 'stroke-width': 5, filter: ctx.blur(2.2) }));
  if (o.knit !== false) {
    // rib textures
    const [fa, fb] = pairs(outer, inner, 3.1);
    out += ribs(ctx, fa, fb, 0.55);
    const [ba, bb] = pairs(g.neckEdge, backInner, 3.1);
    out += ribs(ctx, ba, bb, 0.5);
  } else {
    // woven binding: a topstitch along the band instead of ribs
    out += stitch(ctx, runD(uRun(cx, y0 + 0.5, nh - r * 0.45, o.depth - r * 0.5)), { w: 0.6 });
  }
  // edges: back band inner edge, front band rolled edge, neck seam
  out += edgeLine(ctx, runD(backInner), 0.7);
  out += P(runD(backInner), { fill: 'none', stroke: '#fff', 'stroke-opacity': t.hA(0.8), 'stroke-width': 0.9, transform: 'translate(0 -0.9)' });
  out += edgeLine(ctx, runD(inner), 0.7);
  out += P(runD(inner), { fill: 'none', stroke: '#fff', 'stroke-opacity': t.hA(1), 'stroke-width': 1.3, transform: 'translate(0 1)' });
  out += groove(ctx, runD(outer), { w: 1 });
  return out;
}

/** Rib collar band seen from the back: the band between the silhouette top edge and the neck seam, plus neck tape. */
export function collarBack(ctx: Ctx, g: TopGeom, o: { rib: number; tape?: boolean }): string {
  const { cx, y0 } = g;
  const nh = g.neckHalf;
  const r = o.rib;
  const seamDip = y0 + g.neckDepth + r * 1.25;
  const seam: Run = {
    start: [cx - nh + 3, y0 + r * 0.55],
    segs: [{ c1: [cx - nh * 0.5, seamDip], c2: [cx + nh * 0.5, seamDip], to: [cx + nh - 3, y0 + r * 0.55] }],
  };
  let out = '';
  const [a, b] = pairs(g.neckEdge, seam, 3.1);
  out += ribs(ctx, a, b, 0.5);
  out += groove(ctx, runD(seam), { w: 1 });
  if (o.tape !== false) {
    const t1 = translateRun(seam, 0, 4);
    const t2 = translateRun(seam, 0, 11);
    out += stitch(ctx, runD(t1)) + stitch(ctx, runD(t2));
    out += light(ctx, pathD(t1.start, [...t1.segs, ...reverseRun(t2).segs], true), 0.35);
  }
  // the band rolls over the top edge: a light rim
  out += P(runD(g.neckEdge), { fill: 'none', stroke: '#fff', 'stroke-opacity': ctx.t.hA(0.9), 'stroke-width': 1.6, transform: 'translate(0 1.4)' });
  return out;
}

/** Stitch line(s) parallel to a sleeve end (both sleeves), `offsets` mm back from the end. */
export function sleeveHemStitches(ctx: Ctx, g: TopGeom, offsets: readonly number[], useCuff = false): string {
  const outP = useCuff ? g.cuffOut : g.sleeveOut;
  const inP = useCuff ? g.cuffIn : g.sleeveIn;
  let d = '';
  for (const off of offsets) {
    const a = add(add(outP, mul(g.dir, -off)), mul(g.nIn, -14));
    const b = add(add(inP, mul(g.dir, -off)), mul(g.nIn, 14));
    d += `M${a[0]} ${a[1]}L${b[0]} ${b[1]}`;
    const ma = g.mirror(a);
    const mb = g.mirror(b);
    d += `M${ma[0]} ${ma[1]}L${mb[0]} ${mb[1]}`;
  }
  return G({ 'clip-path': ctx.outlineClip }, stitch(ctx, d));
}

/** Seam between a sleeve and its rib cuff, plus rib lines in the cuff (both sides). */
export function cuffs(ctx: Ctx, g: TopGeom, cuffLen: number, spacing = 3.2): string {
  const seamOut = add(g.cuffOut, mul(g.dir, -cuffLen));
  const seamIn = add(g.cuffIn, mul(g.dir, -cuffLen));
  const side = (m: (p: Pt) => Pt): string => {
    const a0 = m(seamOut);
    const a1 = m(seamIn);
    const b0 = m(g.cuffOut);
    const b1 = m(g.cuffIn);
    const n = Math.max(2, Math.round(Math.hypot(a1[0] - a0[0], a1[1] - a0[1]) / spacing));
    const pa: Pt[] = [];
    const pb: Pt[] = [];
    for (let i = 0; i <= n; i++) {
      pa.push(lerp(a0, a1, i / n));
      pb.push(lerp(b0, b1, i / n));
    }
    return ribs(ctx, pa, pb, 0.55) + groove(ctx, polyD([lerp(a0, a1, -0.05), lerp(a0, a1, 1.05)]), { w: 1.1 });
  };
  return G({ 'clip-path': ctx.outlineClip }, side((p) => p) + side(g.mirror));
}

/** Horizontal rib hem band: seam at `top`, rib lines down to `bottom`, between x = cx ± half. */
export function hemBand(ctx: Ctx, cx: number, top: number, bottom: number, half: number, spacing = 3.2): string {
  const pa: Pt[] = [];
  const pb: Pt[] = [];
  const n = Math.round((half * 2) / spacing);
  for (let i = 0; i <= n; i++) {
    const x = cx - half + (2 * half * i) / n;
    pa.push([x, top]);
    pb.push([x, bottom + 4]);
  }
  return G(
    { 'clip-path': ctx.outlineClip },
    ribs(ctx, pa, pb, 0.5) + groove(ctx, polyD([[cx - half - 20, top], [cx + half + 20, top]]), { w: 1.1 }) + dark(ctx, polyD([[cx - half - 20, top], [cx + half + 20, top], [cx + half + 20, top + 8], [cx - half - 20, top + 8]], true), 0.5, 3),
  );
}

/** A sewn-through button with two holes and a soft shadow. */
export function button(ctx: Ctx, c: Pt, r: number): string {
  const t = ctx.t;
  const shine = ctx.radial([c[0] - r * 0.3, c[1] - r * 0.35], r * 1.5, r * 1.5, [
    [0, '#fff', t.hA(2.2)],
    [0.5, '#fff', 0],
    [1, '#000', t.sA(1.4)],
  ]);
  return (
    circle([c[0] + r * 0.12, c[1] + r * 0.3], r * 1.05, { fill: '#000', 'fill-opacity': t.sA(1.4) + 0.08, filter: ctx.blur(r * 0.25) }) +
    circle(c, r, { fill: t.tint(t.L > 0.5 ? -0.06 : 0.1) }) +
    circle(c, r, { fill: shine }) +
    circle(c, r * 0.72, { fill: 'none', stroke: '#000', 'stroke-opacity': t.sA(0.9), 'stroke-width': r * 0.08 }) +
    circle(c, r, { fill: 'none', stroke: t.edge, 'stroke-opacity': 0.5, 'stroke-width': r * 0.08 }) +
    circle([c[0] - r * 0.28, c[1]], r * 0.13, { fill: t.tint(-0.55) }) +
    circle([c[0] + r * 0.28, c[1]], r * 0.13, { fill: t.tint(-0.55) })
  );
}

/** Metal eyelet (grommet). */
export function eyelet(ctx: Ctx, c: Pt, r: number): string {
  return (
    circle([c[0], c[1] + r * 0.25], r * 1.08, { fill: '#000', 'fill-opacity': 0.25, filter: ctx.blur(r * 0.25) }) +
    circle(c, r, { fill: metal(ctx, c, r) }) +
    circle(c, r, { fill: 'none', stroke: '#4b4f56', 'stroke-opacity': 0.6, 'stroke-width': r * 0.08 }) +
    circle(c, r * 0.55, { fill: ctx.t.tint(-0.6) }) +
    circle(c, r * 0.55, { fill: 'none', stroke: '#2f3237', 'stroke-opacity': 0.6, 'stroke-width': r * 0.08 })
  );
}

/** Metal press stud seen from the front. */
export function snap(ctx: Ctx, c: Pt, r: number): string {
  return (
    circle([c[0], c[1] + r * 0.25], r * 1.05, { fill: '#000', 'fill-opacity': 0.22, filter: ctx.blur(r * 0.3) }) +
    circle(c, r, { fill: metal(ctx, c, r) }) +
    circle(c, r * 0.45, { fill: 'none', stroke: '#6d7178', 'stroke-opacity': 0.7, 'stroke-width': r * 0.12 }) +
    circle(c, r, { fill: 'none', stroke: '#4b4f56', 'stroke-opacity': 0.55, 'stroke-width': r * 0.08 })
  );
}

/** Fabric strap / tie of `width` following a run: shadow, fill, edges, optional edge stitching. */
export function strap(ctx: Ctx, r: Run, width: number, o: { stitchInset?: number; shadow?: number; fill?: string; k?: number } = {}): string {
  const t = ctx.t;
  const d = bandD(r, width);
  const shadow = o.shadow ?? width * 0.18;
  let out = '';
  if (shadow > 0) out += P(d, { fill: '#000', 'fill-opacity': 0.22, filter: ctx.blur(shadow), transform: `translate(${shadow * 0.2} ${shadow * 0.6})` });
  out += P(d, { fill: o.fill ?? t.base });
  // rounded look: dark rims, light centre
  const c = sampleRun(r, 20);
  const centre = polyD(c);
  out += P(d, { fill: 'none', stroke: '#000', 'stroke-opacity': t.sA(0.9 * (o.k ?? 1)), 'stroke-width': width * 0.18, filter: ctx.blur(width * 0.08), 'clip-path': ctx.clip(d) });
  out += P(centre, { fill: 'none', stroke: '#fff', 'stroke-opacity': t.hA(0.7), 'stroke-width': width * 0.3, filter: ctx.blur(width * 0.1) });
  out += edgeLine(ctx, d, 0.7);
  if (o.stitchInset !== undefined) {
    const inset = width / 2 - o.stitchInset;
    const pts = sampleRun(r, 20);
    const off = (dd: number): string => {
      const shifted = pts.map((p, i) => {
        const a = pts[Math.max(0, i - 1)];
        const b = pts[Math.min(pts.length - 1, i + 1)];
        const n = unit([b[1] - a[1], a[0] - b[0]]);
        return add(p, mul(n, dd));
      });
      return polyD(shifted);
    };
    out += stitch(ctx, off(inset) + off(-inset), { w: 0.65 });
  }
  return out;
}

/** A round cord (drawstring) with an aglet at the end. */
export function cord(ctx: Ctx, r: Run, width: number, aglet: number): string {
  const t = ctx.t;
  const pts = sampleRun(r, 24);
  const total = polylineLength(pts);
  const cut = Math.max(0, total - aglet);
  // split the polyline at `cut`
  const body: Pt[] = [pts[0]];
  const tip: Pt[] = [];
  let acc = 0;
  for (let i = 1; i < pts.length; i++) {
    const l = Math.hypot(pts[i][0] - pts[i - 1][0], pts[i][1] - pts[i - 1][1]);
    if (acc + l <= cut) body.push(pts[i]);
    else {
      if (tip.length === 0) {
        const p = lerp(pts[i - 1], pts[i], l > 0 ? (cut - acc) / l : 0);
        body.push(p);
        tip.push(p);
      }
      tip.push(pts[i]);
    }
    acc += l;
  }
  const bodyRun: Run = { start: body[0], segs: body.slice(1).map((p) => ({ to: p })) };
  const tipRun: Run = { start: tip[0] ?? endOf(bodyRun), segs: tip.slice(1).map((p) => ({ to: p })) };
  let out = '';
  const bd = bandD(bodyRun, width, 1);
  out += P(bd, { fill: '#000', 'fill-opacity': 0.25, filter: ctx.blur(width * 0.45), transform: `translate(${width * 0.25} ${width * 0.5})` });
  out += P(bd, { fill: t.base });
  out += P(bd, { fill: 'none', stroke: '#000', 'stroke-opacity': t.sA(1.2), 'stroke-width': width * 0.3, 'clip-path': ctx.clip(bd), filter: ctx.blur(width * 0.12) });
  out += P(polyD(body), { fill: 'none', stroke: '#fff', 'stroke-opacity': t.hA(1.2), 'stroke-width': width * 0.25, transform: `translate(${-width * 0.12} 0)` });
  out += edgeLine(ctx, bd, 0.6);
  if (tip.length > 1) {
    const td = bandD(tipRun, width * 0.82, 1);
    const tipFill = t.tint(t.L > 0.5 ? -0.35 : 0.25);
    out += P(td, { fill: '#000', 'fill-opacity': 0.25, filter: ctx.blur(width * 0.4), transform: `translate(${width * 0.25} ${width * 0.5})` });
    out += P(td, { fill: tipFill });
    out += P(polyD(tip), { fill: 'none', stroke: '#fff', 'stroke-opacity': 0.35, 'stroke-width': width * 0.2, transform: `translate(${-width * 0.15} 0)` });
    out += P(td, { fill: 'none', stroke: '#000', 'stroke-opacity': 0.35, 'stroke-width': 0.6 });
  }
  return out;
}

/** Bar tack (short dense zig-zag) centred at `c`, `len` long at `angle` degrees. */
export function barTack(ctx: Ctx, c: Pt, len: number, angle = 0): string {
  const d = dirDeg(angle);
  const n: Pt = [-d[1], d[0]];
  const a = add(c, mul(d, -len / 2));
  let path = `M${a[0]} ${a[1]}`;
  const steps = Math.max(4, Math.round(len / 0.9));
  for (let i = 1; i <= steps; i++) {
    const p = add(add(c, mul(d, -len / 2 + (len * i) / steps)), mul(n, i % 2 ? 1.1 : -1.1));
    path += `L${p[0]} ${p[1]}`;
  }
  return P(path, { fill: 'none', stroke: ctx.t.stitch, 'stroke-opacity': 0.9, 'stroke-width': 0.5 });
}


/**
 * A placement centred along a sleeve: `t` = 0 at the armhole, 1 at the sleeve end. `wearerLeft`
 * picks the wearer's left sleeve (viewer's right in a front view, viewer's left in a back view).
 */
export function sleevePlacement(
  g: TopGeom,
  o: { id: string; name: { en: string; tr: string }; t: number; size: { width: number; height: number }; view: 'front' | 'back' },
): Placement {
  const top = lerp(g.shoulder, g.armpit, 0.5);
  const end = lerp(g.sleeveOut, g.sleeveIn, 0.5);
  const c = lerp(top, end, o.t);
  const angle = (Math.atan2(g.dir[1], g.dir[0]) * 180) / Math.PI;
  const rot = Math.round((angle - 90) * 10) / 10;
  const right = o.view === 'front';
  const center = right ? c : g.mirror(c);
  return {
    id: o.id,
    name: o.name,
    center: { x: Math.round(center[0] * 10) / 10, y: Math.round(center[1] * 10) / 10 },
    maxSize: o.size,
    rotationDeg: right ? rot : -rot,
  };
}

