// SVG building blocks shared by every item: a drawing context that collects <defs> with unique
// ids, plus the shading vocabulary (drop shadow, volume, folds, grain, seams, stitches, ribs).

import type { Tones } from './color';
import { add, lerp, mul, perp, sub, unit, type Pt } from './geom';
import { bend, fmt, pathD, pt, type Box } from './path';

export type Stop = readonly [offset: number, color: string, opacity: number];
type AttrValue = string | number | undefined | null | false;

const esc = (s: string): string => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/"/g, '&quot;');

export function attrs(a: Record<string, AttrValue>): string {
  let out = '';
  for (const [k, v] of Object.entries(a)) {
    if (v === undefined || v === null || v === false) continue;
    out += ` ${k}="${typeof v === 'number' ? fmt(v) : esc(v)}"`;
  }
  return out;
}

export const P = (d: string, a: Record<string, AttrValue> = {}): string => (d ? `<path d="${d}"${attrs(a)}/>` : '');
export const G = (a: Record<string, AttrValue>, inner: string): string => (inner ? `<g${attrs(a)}>${inner}</g>` : '');

let prefixCounter = 0;
/** A fresh id prefix so several inline SVGs on one page never share ids. */
export function nextPrefix(): string {
  prefixCounter += 1;
  return `kg${prefixCounter.toString(36)}-`;
}

/** Drawing context of one SVG document. */
export class Ctx {
  readonly defs: string[] = [];
  /** `url(#…)` of the item's silhouette clip path (set by the renderer before drawing). */
  outlineClip = '';
  private seq = 0;
  private readonly cache = new Map<string, string>();

  constructor(
    readonly prefix: string,
    readonly t: Tones,
    readonly w: number,
    readonly h: number,
  ) {}

  uid(kind: string): string {
    this.seq += 1;
    return `${this.prefix}${kind}${this.seq}`;
  }

  private def(key: string, kind: string, make: (id: string) => string): string {
    let id = this.cache.get(key);
    if (id === undefined) {
      id = this.uid(kind);
      this.cache.set(key, id);
      this.defs.push(make(id));
    }
    return `url(#${id})`;
  }

  private region(): string {
    return `filterUnits="userSpaceOnUse" x="0" y="0" width="${fmt(this.w)}" height="${fmt(this.h)}"`;
  }

  blur(sd: number): string {
    const s = Math.max(0.05, Math.round(sd * 100) / 100);
    return this.def(`blur ${s}`, 'b', (id) => `<filter id="${id}" ${this.region()}><feGaussianBlur stdDeviation="${fmt(s)}"/></filter>`);
  }

  clip(d: string): string {
    return this.def(`clip ${d}`, 'c', (id) => `<clipPath id="${id}" clipPathUnits="userSpaceOnUse"><path d="${d}"/></clipPath>`);
  }

  private stops(stops: readonly Stop[]): string {
    return stops.map(([o, c, a]) => `<stop offset="${fmt(o)}" stop-color="${c}" stop-opacity="${fmt(a)}"/>`).join('');
  }

  linear(a: Pt, b: Pt, stops: readonly Stop[]): string {
    const key = `lin ${pt(a)} ${pt(b)} ${JSON.stringify(stops)}`;
    return this.def(
      key,
      'l',
      (id) =>
        `<linearGradient id="${id}" gradientUnits="userSpaceOnUse" x1="${fmt(a[0])}" y1="${fmt(a[1])}" x2="${fmt(b[0])}" y2="${fmt(b[1])}">${this.stops(stops)}</linearGradient>`,
    );
  }

  /** Elliptical radial gradient centred at `c` with radii `rx`, `ry` (user space). */
  radial(c: Pt, rx: number, ry: number, stops: readonly Stop[], rotateDeg = 0): string {
    const key = `rad ${pt(c)} ${rx} ${ry} ${rotateDeg} ${JSON.stringify(stops)}`;
    return this.def(
      key,
      'r',
      (id) =>
        `<radialGradient id="${id}" gradientUnits="userSpaceOnUse" cx="0" cy="0" r="1" gradientTransform="translate(${pt(c)}) rotate(${fmt(rotateDeg)}) scale(${fmt(rx)} ${fmt(ry)})">${this.stops(stops)}</radialGradient>`,
    );
  }

  /** Fine fabric grain: fractal noise turned into faint dark (or light) specks. */
  grain(freqX: number, freqY: number, amount: number, lightSpecks: boolean, seed: number): string {
    const a = Math.round(amount * 1000) / 1000;
    const matrix = lightSpecks
      ? `0 0 0 0 1  0 0 0 0 1  0 0 0 0 1  0 ${fmt(-a)} 0 0 ${fmt(a * 0.5)}`
      : `0 0 0 0 0  0 0 0 0 0  0 0 0 0 0  ${fmt(a)} 0 0 0 ${fmt(-a * 0.5)}`;
    return this.def(
      `grain ${freqX} ${freqY} ${a} ${lightSpecks} ${seed}`,
      'n',
      (id) =>
        `<filter id="${id}" ${this.region()}><feTurbulence type="fractalNoise" baseFrequency="${fmt(freqX)} ${fmt(freqY)}" numOctaves="2" seed="${seed}"/><feColorMatrix type="matrix" values="${matrix}"/></filter>`,
    );
  }

  /** Luminance mask from raw SVG content (white = visible). */
  mask(content: string): string {
    return this.def(
      `mask ${content}`,
      'm',
      (id) => `<mask id="${id}" maskUnits="userSpaceOnUse" x="0" y="0" width="${fmt(this.w)}" height="${fmt(this.h)}">${content}</mask>`,
    );
  }
}

// ---------------------------------------------------------------------------------------------
// Shading vocabulary

/** Black shading layer of strength `k`, optionally blurred by `blur` mm. */
export function dark(ctx: Ctx, d: string, k: number, blur = 0): string {
  return P(d, { fill: '#000', 'fill-opacity': ctx.t.sA(k), filter: blur > 0 ? ctx.blur(blur) : undefined });
}

/** White highlight layer of strength `k`. */
export function light(ctx: Ctx, d: string, k: number, blur = 0): string {
  return P(d, { fill: '#fff', 'fill-opacity': ctx.t.hA(k), filter: blur > 0 ? ctx.blur(blur) : undefined });
}

/** Closed lens shape from `a` to `b`: thickness `width` in the middle, the centre line bulging by `curve`. */
export function streak(a: Pt, b: Pt, width: number, curve = 0): string {
  return pathD(a, [bend(a, b, curve + width / 2), bend(b, a, -(curve - width / 2))], true);
}

/**
 * A fabric fold: a soft shadow streak with a highlight ridge beside it (`side` = +1 puts the
 * highlight to the left of a→b, -1 to the right, 0 = shadow only).
 */
export function fold(ctx: Ctx, a: Pt, b: Pt, width: number, curve: number, k: number, side: 1 | -1 | 0 = 1): string {
  const blur = Math.max(0.8, width * 0.32);
  let out = dark(ctx, streak(a, b, width, curve), k, blur);
  if (side !== 0) {
    const n = mul(unit(perp(sub(b, a))), width * 0.8 * side);
    out += light(ctx, streak(add(a, n), add(b, n), width * 0.8, curve), k * 1.1, blur);
  }
  return out;
}

/**
 * Compact fold lists. Each entry: [x1, y1, x2, y2, width, curve, k, kind?] in coordinates made
 * absolute by `map`; kind: 'f' fold with highlight on the left (default), 'r' highlight on the right,
 * 'd' shadow only, 'l' highlight only.
 */
export type FoldSpec = readonly [number, number, number, number, number, number, number, ('f' | 'r' | 'd' | 'l')?];

export function folds(ctx: Ctx, map: (x: number, y: number) => Pt, list: readonly FoldSpec[]): string {
  let out = '';
  for (const [x1, y1, x2, y2, w, c, k, kind = 'f'] of list) {
    const a = map(x1, y1);
    const b = map(x2, y2);
    if (kind === 'l') out += light(ctx, streak(a, b, w, c), k, Math.max(1, w * 0.45));
    else out += fold(ctx, a, b, w, c, k, kind === 'f' ? 1 : kind === 'r' ? -1 : 0);
  }
  return out;
}

/** Soft drop shadow of the silhouette (ambient + contact). `size` ≈ blur radius in mm. */
export function dropShadow(ctx: Ctx, d: string, size: number): string {
  return (
    P(d, { fill: '#000', 'fill-opacity': 0.2, filter: ctx.blur(size), transform: `translate(0 ${fmt(size * 0.55)})` }) +
    P(d, { fill: '#000', 'fill-opacity': 0.22, filter: ctx.blur(size * 0.2), transform: `translate(0 ${fmt(size * 0.14)})` })
  );
}

/** Dark edge line drawn *under* the fills: only its outer half stays visible. */
export function edgeUnder(ctx: Ctx, d: string, width: number): string {
  return P(d, { fill: 'none', stroke: ctx.t.edge, 'stroke-opacity': 0.55, 'stroke-width': width * 2, 'stroke-linejoin': 'round' });
}

/**
 * Rounded volume: a lit centre, light from the top, and a soft rim where the fabric turns down
 * towards the table (a blurred stroke along the outline).
 */
export function volume(ctx: Ctx, b: Box, outline: string, o: { cx?: number; cy?: number; k?: number; rim?: number } = {}): string {
  const w = b.maxX - b.minX;
  const h = b.maxY - b.minY;
  const k = o.k ?? 1;
  const c: Pt = [b.minX + w * (o.cx ?? 0.44), b.minY + h * (o.cy ?? 0.4)];
  const t = ctx.t;
  const g1 = ctx.radial(c, w * 0.7, h * 0.78, [
    [0, '#fff', t.hA(0.36 * k)],
    [0.5, '#fff', 0],
    [0.75, '#000', 0],
    [1, '#000', t.sA(0.3 * k)],
  ]);
  const g2 = ctx.linear([0, b.minY], [0, b.maxY], [
    [0, '#fff', t.hA(0.3 * k)],
    [0.5, '#fff', 0],
    [1, '#000', t.sA(0.1 * k)],
  ]);
  const r = `M${fmt(b.minX)} ${fmt(b.minY)}H${fmt(b.maxX)}V${fmt(b.maxY)}H${fmt(b.minX)}Z`;
  const rim = o.rim ?? Math.max(4, Math.min(w, h) * 0.035);
  if (!outline || rim <= 0) return P(r, { fill: g1 }) + P(r, { fill: g2 });
  return (
    P(r, { fill: g1 }) +
    P(r, { fill: g2 }) +
    P(outline, { fill: 'none', stroke: '#000', 'stroke-opacity': t.sA(0.55 * k), 'stroke-width': rim * 2, 'stroke-linejoin': 'round', filter: ctx.blur(rim * 0.55) }) +
    P(outline, { fill: 'none', stroke: '#fff', 'stroke-opacity': t.hA(0.6 * k), 'stroke-width': rim * 0.5, 'stroke-linejoin': 'round', filter: ctx.blur(rim * 0.2), transform: `translate(0 ${fmt(rim * 0.25)})` })
  );
}

/** Fine fabric grain over the bounds (call inside the silhouette clip). */
export function grain(ctx: Ctx, b: Box, o: { fx: number; fy: number; k: number; seed?: number }): string {
  const r = `M${fmt(b.minX)} ${fmt(b.minY)}H${fmt(b.maxX)}V${fmt(b.maxY)}H${fmt(b.minX)}Z`;
  const seed = o.seed ?? 3;
  return (
    P(r, { fill: '#000', filter: ctx.grain(o.fx, o.fy, ctx.t.sA(o.k) * 2.6, false, seed) }) +
    P(r, { fill: '#fff', filter: ctx.grain(o.fx, o.fy, ctx.t.hA(o.k) * 2.6, true, seed + 1) })
  );
}

/** Tone-on-tone dashed topstitching. */
export function stitch(ctx: Ctx, d: string, o: { w?: number; dash?: number; k?: number } = {}): string {
  const dash = o.dash ?? 2.6;
  return P(d, {
    fill: 'none',
    stroke: ctx.t.stitch,
    'stroke-opacity': 0.85 * (o.k ?? 1),
    'stroke-width': o.w ?? 0.75,
    'stroke-dasharray': `${fmt(dash)} ${fmt(dash * 0.6)}`,
    'stroke-linecap': 'round',
  });
}

/** A sewn seam: a fine shadow groove with a light ridge beside it. */
export function groove(ctx: Ctx, d: string, o: { w?: number; k?: number; dx?: number; dy?: number } = {}): string {
  const w = o.w ?? 1;
  const k = o.k ?? 1;
  return (
    P(d, { fill: 'none', stroke: '#000', 'stroke-opacity': ctx.t.sA(1.5 * k), 'stroke-width': w, 'stroke-linecap': 'round' }) +
    P(d, {
      fill: 'none',
      stroke: '#fff',
      'stroke-opacity': ctx.t.hA(1.1 * k),
      'stroke-width': w * 0.7,
      'stroke-linecap': 'round',
      transform: `translate(${fmt(o.dx ?? 0.5)} ${fmt(o.dy ?? 0.8)})`,
    })
  );
}

/** A plain fine line (edges of overlapping parts). */
export function edgeLine(ctx: Ctx, d: string, w = 0.8, k = 1): string {
  return P(d, { fill: 'none', stroke: ctx.t.edge, 'stroke-opacity': 0.45 * k, 'stroke-width': w, 'stroke-linecap': 'round', 'stroke-linejoin': 'round' });
}

/** Knit rib texture: lines between matching points of two edges, with a highlight beside each. */
export function ribs(ctx: Ctx, a: readonly Pt[], b: readonly Pt[], k = 0.6, w = 0.55): string {
  let dk = '';
  let lt = '';
  const n = Math.min(a.length, b.length);
  for (let i = 0; i < n; i++) {
    dk += `M${pt(a[i])}L${pt(b[i])}`;
    if (i + 1 < n) {
      const pa = lerp(a[i], a[i + 1], 0.45);
      const pb = lerp(b[i], b[i + 1], 0.45);
      lt += `M${pt(pa)}L${pt(pb)}`;
    }
  }
  return (
    P(dk, { fill: 'none', stroke: '#000', 'stroke-opacity': ctx.t.sA(k), 'stroke-width': w }) +
    P(lt, { fill: 'none', stroke: '#fff', 'stroke-opacity': ctx.t.hA(k * 0.8), 'stroke-width': w * 0.9 })
  );
}

/** Rib texture across a quadrilateral band: `a0→a1` is one edge, `b0→b1` the opposite edge. */
export function ribQuad(ctx: Ctx, a0: Pt, a1: Pt, b0: Pt, b1: Pt, spacing: number, k = 0.6): string {
  const n = Math.max(2, Math.round(Math.hypot(a1[0] - a0[0], a1[1] - a0[1]) / spacing));
  const a: Pt[] = [];
  const b: Pt[] = [];
  for (let i = 0; i <= n; i++) {
    a.push(lerp(a0, a1, i / n));
    b.push(lerp(b0, b1, i / n));
  }
  return ribs(ctx, a, b, k);
}

/** A metal part gradient (eyelets, buckles, snaps): neutral steel independent of the fabric. */
export function metal(ctx: Ctx, c: Pt, r: number): string {
  return ctx.radial([c[0] - r * 0.35, c[1] - r * 0.4], r * 1.6, r * 1.6, [
    [0, '#f4f5f7', 1],
    [0.45, '#c3c6cc', 1],
    [1, '#73777f', 1],
  ]);
}

export function circle(c: Pt, r: number, a: Record<string, AttrValue> = {}): string {
  return `<circle cx="${fmt(c[0])}" cy="${fmt(c[1])}" r="${fmt(r)}"${attrs(a)}/>`;
}

export function ellipse(c: Pt, rx: number, ry: number, a: Record<string, AttrValue> = {}): string {
  return `<ellipse cx="${fmt(c[0])}" cy="${fmt(c[1])}" rx="${fmt(rx)}" ry="${fmt(ry)}"${attrs(a)}/>`;
}
