// Where each letter of a text object is (LT-10 handles, LT-11 envelope box), as pure functions.
//
// The engine has no "glyph layout" call, so the layout is measured: a probe copy of the text
// (straight baseline, no transform / envelope / effects) is laid out twice with very large letter
// and line spacing, so every letter's outline is far from its neighbours. Clustering the probe
// outlines gives one ink box per letter; positions are linear in the spacing, so the two probes
// extrapolate exactly to the object's own spacing. The straight layout is then placed on the
// object's baseline like kasnak-text does (`layout.rs`: glyph baseline centre at arc length
// pen + advance / 2, rotated to the curve), warped by the envelope and transformed.
// Without probes (no scratch documents) `estimateLayout` clusters the object's own outlines.

import type { Affine, Envelope, GlyphOverride, KObject, Path, Point, Polyline, Rect, TextSpec } from '@kasnak/engine-api';
import { applyAffine, boundsOfPoints, invert, IDENTITY_AFFINE } from '../lib/geometry';
import { flattenPath } from '../lib/bezier';
import { isInked, letters as letterRefs, overrideOf, rotateVec, type LetterRef } from './glyphs';
import { warpPoint } from './envelope';
import { fontScript, startsRtl } from './scripts';

/** One letter in the straight layout (text-local mm at the object's own spacing). */
export interface LetterGeom {
  index: number;
  ch: string;
  line: number;
  /** Ink box; line `l`'s baseline is at y = l × line_spacing × height_mm (vertical: column). */
  box: Rect;
}

export interface TextLayout {
  letters: LetterGeom[];
  /** Measured with probes (true) or estimated from the object's outlines (false). */
  exact: boolean;
}

/** Spacing of the two probes: far enough apart that letters never touch. */
export function probeSpacings(heightMm: number): { a: { ls: number; lsp: number }; b: { ls: number; lsp: number } } {
  const h = Math.max(1, heightMm);
  return { a: { ls: 4 * h + 10, lsp: 6 }, b: { ls: 8 * h + 20, lsp: 12 } };
}

/** The probe copy of a text: same font, size, alignment and characters; nothing that moves letters. */
export function probeSpec(spec: TextSpec, ls: number, lsp: number): TextSpec {
  return {
    text: spec.text,
    font: spec.font,
    height_mm: spec.height_mm,
    letter_spacing: ls,
    line_spacing: lsp,
    baseline: { type: 'straight' },
    align: spec.align,
    glyph_stitch: spec.glyph_stitch,
    weight: spec.weight,
    angle_deg: spec.angle_deg,
    ...(spec.vertical ? { vertical: true } : {}),
  };
}

/** A key of everything that changes the straight layout (cache key of measured layouts). */
export function layoutKey(spec: TextSpec): string {
  return JSON.stringify([spec.text, spec.font, spec.height_mm, spec.letter_spacing, spec.line_spacing, spec.align, spec.weight, spec.glyph_stitch, !!spec.vertical]);
}

function boxOf(lines: Polyline[]): Rect | null {
  return boundsOfPoints(lines.flatMap((l) => l.points));
}

const centre = (r: Rect): Point => ({ x: (r.min.x + r.max.x) / 2, y: (r.min.y + r.max.y) / 2 });

function boxGap(a: Rect, b: Rect): number {
  const dx = Math.max(0, a.min.x - b.max.x, b.min.x - a.max.x);
  const dy = Math.max(0, a.min.y - b.max.y, b.min.y - a.max.y);
  return Math.hypot(dx, dy);
}

/** Single-link clusters of polylines whose boxes are closer than `gap` mm. */
export function clusterPolylines(lines: Polyline[], gap: number): Polyline[][] {
  const items = lines.filter((l) => l.points.length > 0).map((l) => ({ l, b: boxOf([l])! }));
  const parent = items.map((_, i) => i);
  const find = (i: number): number => (parent[i] === i ? i : (parent[i] = find(parent[i])));
  for (let i = 0; i < items.length; i++)
    for (let j = i + 1; j < items.length; j++) if (boxGap(items[i].b, items[j].b) < gap) parent[find(i)] = find(j);
  const groups = new Map<number, Polyline[]>();
  items.forEach((it, i) => {
    const r = find(i);
    groups.set(r, [...(groups.get(r) ?? []), it.l]);
  });
  return [...groups.values()];
}

/**
 * Letter boxes of one probe: clusters in reading order matched to the inked letters of each line
 * (`has` = the font has the character; letters it lacks leave no ink). Null when they don't match.
 */
export function readProbe(spec: TextSpec, lsp: number, outlines: Polyline[], has?: (ch: string) => boolean): Map<number, Rect> | null {
  const h = Math.max(0.5, spec.height_mm);
  const clusters = clusterPolylines(outlines, 1.2 * h)
    .map((g) => boxOf(g))
    .filter((b): b is Rect => !!b);
  const refs = letterRefs(spec.text).filter((l) => isInked(l.ch) && (!has || has(l.ch)));
  const byLine = new Map<number, LetterRef[]>();
  for (const l of refs) byLine.set(l.line, [...(byLine.get(l.line) ?? []), l]);
  const out = new Map<number, Rect>();
  const vertical = !!spec.vertical;
  // Lines: horizontal text by the baseline pitch (letters sit ~0.4 h above their baseline);
  // vertical text by rank of the columns (left to right).
  const lineOf = new Map<Rect, number>();
  if (!vertical) {
    for (const b of clusters) lineOf.set(b, Math.round((centre(b).y + 0.4 * h) / (lsp * h)));
  } else {
    const cols = clusterPolylines(
      clusters.map((b) => ({ closed: false, points: [b.min, b.max] })),
      2 * h,
    )
      .map((g) => boxOf(g)!)
      // East Asian fonts: the first column is the one on the right.
      .sort((a, b) => (spec.font.source === 'builtin' && fontScript(spec.font.name) ? b.min.x - a.min.x : a.min.x - b.min.x));
    const inkedLines = [...byLine.keys()].sort((a, b) => a - b);
    for (const b of clusters) {
      const k = cols.findIndex((c) => b.min.x >= c.min.x - 1e-6 && b.max.x <= c.max.x + 1e-6);
      lineOf.set(b, inkedLines[k] ?? -1);
    }
  }
  for (const [line, ls] of byLine) {
    // Right-to-left lines (Arabic, Hebrew) read from the right. shortcut: a left-to-right word inside
    // such a line is matched in the wrong order; ask the engine for letter places if that matters.
    const rtl = !vertical && startsRtl(ls.map((l) => l.ch).join(''));
    let mine = clusters.filter((b) => lineOf.get(b) === line).sort((a, b) => (vertical ? centre(a).y - centre(b).y : (rtl ? -1 : 1) * (centre(a).x - centre(b).x)));
    // Parts of one letter that ended up apart (rare): merge the closest neighbours.
    while (mine.length > ls.length && mine.length > 1) {
      let best = 0;
      let bd = Infinity;
      for (let i = 0; i + 1 < mine.length; i++) {
        const d = boxGap(mine[i], mine[i + 1]);
        if (d < bd) {
          bd = d;
          best = i;
        }
      }
      const a = mine[best];
      const b = mine[best + 1];
      const m: Rect = { min: { x: Math.min(a.min.x, b.min.x), y: Math.min(a.min.y, b.min.y) }, max: { x: Math.max(a.max.x, b.max.x), y: Math.max(a.max.y, b.max.y) } };
      mine = [...mine.slice(0, best), m, ...mine.slice(best + 2)];
    }
    if (mine.length !== ls.length) return null;
    ls.forEach((l, i) => out.set(l.index, mine[i]));
  }
  if (out.size !== refs.length) return null;
  return out;
}

/** Combine two probes into the layout at the object's own spacing (positions are linear in the spacing). */
export function combineProbes(
  spec: TextSpec,
  a: { ls: number; lsp: number; boxes: Map<number, Rect> },
  b: { ls: number; lsp: number; boxes: Map<number, Rect> },
): LetterGeom[] {
  const refs = letterRefs(spec.text);
  const vertical = !!spec.vertical;
  const tLs = (spec.letter_spacing - a.ls) / (b.ls - a.ls);
  const tLsp = (spec.line_spacing - a.lsp) / (b.lsp - a.lsp);
  const out: LetterGeom[] = [];
  for (const r of refs) {
    const ba = a.boxes.get(r.index);
    const bb = b.boxes.get(r.index);
    if (!ba || !bb) continue;
    const ca = centre(ba);
    const cb = centre(bb);
    // Letter spacing moves letters along the line (down a vertical stack); line spacing moves lines.
    const tx = vertical ? tLsp : tLs;
    const ty = vertical ? tLs : tLsp;
    const dx = (cb.x - ca.x) * tx;
    const dy = (cb.y - ca.y) * ty;
    out.push({ index: r.index, ch: r.ch, line: r.line, box: { min: { x: ba.min.x + dx, y: ba.min.y + dy }, max: { x: ba.max.x + dx, y: ba.max.y + dy } } });
  }
  return out;
}

// ----- baselines (kasnak-text layout.rs) -------------------------------------------------------

interface Track {
  pts: Point[];
  cum: number[];
  closed: boolean;
}

function makeTrack(path: Path): Track | null {
  const poly = flattenPath(path, 0.05).find((l) => l.points.length >= 2);
  if (!poly) return null;
  const pts = poly.points.slice();
  if (poly.closed) pts.push(pts[0]);
  const cum = [0];
  for (let i = 1; i < pts.length; i++) cum.push(cum[i - 1] + Math.hypot(pts[i].x - pts[i - 1].x, pts[i].y - pts[i - 1].y));
  if (cum[cum.length - 1] < 1e-6) return null;
  return { pts, cum, closed: poly.closed };
}

function trackLength(t: Track): number {
  return t.cum[t.cum.length - 1];
}

function trackPoint(t: Track, u0: number): Point {
  const total = trackLength(t);
  const n = t.pts.length;
  const u = t.closed ? ((u0 % total) + total) % total : u0;
  const dirOf = (a: Point, b: Point) => {
    const l = Math.hypot(b.x - a.x, b.y - a.y) || 1;
    return { x: (b.x - a.x) / l, y: (b.y - a.y) / l };
  };
  if (u <= 0) {
    const d = dirOf(t.pts[0], t.pts[1]);
    return { x: t.pts[0].x + d.x * u, y: t.pts[0].y + d.y * u };
  }
  if (u >= total) {
    const d = dirOf(t.pts[n - 2], t.pts[n - 1]);
    return { x: t.pts[n - 1].x + d.x * (u - total), y: t.pts[n - 1].y + d.y * (u - total) };
  }
  let i = 1;
  while (i < n - 1 && t.cum[i] <= u) i++;
  const seg = t.cum[i] - t.cum[i - 1];
  const k = seg > 1e-12 ? (u - t.cum[i - 1]) / seg : 0;
  return { x: t.pts[i - 1].x + (t.pts[i].x - t.pts[i - 1].x) * k, y: t.pts[i - 1].y + (t.pts[i].y - t.pts[i - 1].y) * k };
}

const trackCache = new WeakMap<Path, Track | null>();

/**
 * Where a glyph with straight-layout baseline centre (u, d) goes on the object's baseline:
 * its position and rotation (degrees, clockwise).
 */
export function placeOnBaseline(spec: Pick<TextSpec, 'baseline' | 'align'>, u: number, d: number, advance: number): { pos: Point; angle: number } {
  const b = spec.baseline;
  switch (b.type) {
    case 'straight':
      return { pos: { x: u, y: d }, angle: 0 };
    case 'arc': {
      const R = b.radius;
      if (b.clockwise) {
        const r = Math.max(1e-3, R - d);
        const phi = u / r;
        return { pos: { x: r * Math.sin(phi), y: R - r * Math.cos(phi) }, angle: (phi * 180) / Math.PI };
      }
      const r = R + d;
      const phi = u / r;
      return { pos: { x: r * Math.sin(phi), y: -R + r * Math.cos(phi) }, angle: (-phi * 180) / Math.PI };
    }
    case 'circle': {
      const r = Math.max(1e-3, b.radius - d);
      const phi = u / r;
      return { pos: { x: r * Math.sin(phi), y: -r * Math.cos(phi) }, angle: (phi * 180) / Math.PI };
    }
    case 'path': {
      let t = trackCache.get(b.path);
      if (t === undefined) {
        t = makeTrack(b.path);
        trackCache.set(b.path, t);
      }
      if (!t) return { pos: { x: u, y: d }, angle: 0 };
      const anchor = spec.align === 'left' ? 0 : spec.align === 'center' ? trackLength(t) / 2 : trackLength(t);
      const half = Math.max(0.05, advance / 2);
      const p0 = trackPoint(t, anchor + u - half);
      const p1 = trackPoint(t, anchor + u + half);
      const theta = Math.hypot(p1.x - p0.x, p1.y - p0.y) > 1e-9 ? Math.atan2(p1.y - p0.y, p1.x - p0.x) : 0;
      const at = trackPoint(t, anchor + u);
      return { pos: { x: at.x - Math.sin(theta) * d, y: at.y + Math.cos(theta) * d }, angle: (theta * 180) / Math.PI };
    }
  }
}

// ----- one letter on the canvas ----------------------------------------------------------------

/** Baseline centre of a letter in the straight layout. */
export function letterBase(spec: Pick<TextSpec, 'height_mm' | 'line_spacing' | 'vertical'>, g: LetterGeom): Point {
  if (spec.vertical) return { x: (g.box.min.x + g.box.max.x) / 2, y: g.box.max.y };
  return { x: (g.box.min.x + g.box.max.x) / 2, y: g.line * spec.line_spacing * spec.height_mm };
}

/** A straight-layout point of letter `g` after its override, placed on the baseline (text-local). */
export function letterPoint(spec: TextSpec, g: LetterGeom, o: Omit<GlyphOverride, 'index'>, q: Point): Point {
  const base = letterBase(spec, g);
  const c = centre(g.box);
  // Rotation about the letter's centre, size about its baseline centre, then the shift — all in
  // the letter's own frame (x along the baseline, y down).
  const rq = rotateVec({ x: q.x - c.x, y: q.y - c.y }, o.rotation_deg);
  const local = { x: c.x - base.x + rq.x, y: c.y - base.y + rq.y };
  const v = { x: local.x * o.scale + o.offset.x, y: local.y * o.scale + o.offset.y };
  const pl = placeOnBaseline(baselineOf(spec), base.x, base.y, g.box.max.x - g.box.min.x);
  const r = rotateVec(v, pl.angle);
  return { x: pl.pos.x + r.x, y: pl.pos.y + r.y };
}

/** Angle of a letter's frame on the baseline (degrees, text-local). */
export function letterAngle(spec: TextSpec, g: LetterGeom): number {
  const base = letterBase(spec, g);
  return placeOnBaseline(baselineOf(spec), base.x, base.y, g.box.max.x - g.box.min.x).angle;
}

/** Vertical text stacks letters upright: its baseline shape is not used (assumption until the engine documents it). */
function baselineOf(spec: TextSpec): Pick<TextSpec, 'baseline' | 'align'> {
  return spec.vertical ? { baseline: { type: 'straight' }, align: spec.align } : spec;
}

/** The text's un-warped box in shape coordinates (letters after their overrides, on the baseline). */
export function textShapeBox(spec: TextSpec, layout: LetterGeom[]): Rect | null {
  const pts: Point[] = [];
  for (const g of layout) {
    const o = overrideOf(spec, g.index);
    for (const q of [g.box.min, { x: g.box.max.x, y: g.box.min.y }, g.box.max, { x: g.box.min.x, y: g.box.max.y }]) pts.push(letterPoint(spec, g, o, q));
  }
  return boundsOfPoints(pts);
}

export interface LetterOnCanvas {
  index: number;
  ch: string;
  /** World position of the letter's centre (the handle). */
  centre: Point;
  /** World position of its baseline centre (scale pivot). */
  base: Point;
  /** Box corners (world), for the selection frame. */
  corners: Point[];
  /** World angle of the letter's frame incl. its rotation (degrees). */
  angle: number;
  /** World angle of the baseline frame without the letter's rotation (degrees). */
  frameAngle: number;
  /** Letter height on screen scale (world mm). */
  size: number;
}

/** Shape → world mapping of a text object: envelope (with its box) then transform. */
export function textMapper(o: KObject, spec: TextSpec, layout: LetterGeom[]): (p: Point) => Point {
  const m: Affine = o.transform ?? IDENTITY_AFFINE;
  const env: Envelope | null | undefined = o.envelope;
  const box = env ? textShapeBox(spec, layout) : null;
  return (p) => applyAffine(m, env && box ? warpPoint(env, box, p) : p);
}

/** Every inked letter's handle data in world mm. */
export function lettersOnCanvas(o: KObject, layout: LetterGeom[]): LetterOnCanvas[] {
  if (o.shape.type !== 'text') return [];
  const spec = o.shape;
  const map = textMapper(o, spec, layout);
  const m = o.transform ?? IDENTITY_AFFINE;
  const worldAngle = (deg: number) => {
    const v = rotateVec({ x: 1, y: 0 }, deg);
    const w = { x: m[0] * v.x + m[2] * v.y, y: m[1] * v.x + m[3] * v.y };
    return (Math.atan2(w.y, w.x) * 180) / Math.PI;
  };
  return layout.map((g) => {
    const ov = overrideOf(spec, g.index);
    const c = centre(g.box);
    const base = letterBase(spec, g);
    const frame = letterAngle(spec, g);
    const corners = [g.box.min, { x: g.box.max.x, y: g.box.min.y }, g.box.max, { x: g.box.min.x, y: g.box.max.y }].map((q) => map(letterPoint(spec, g, ov, q)));
    return {
      index: g.index,
      ch: g.ch,
      centre: map(letterPoint(spec, g, ov, c)),
      base: map(letterPoint(spec, g, ov, base)),
      corners,
      angle: worldAngle(frame + ov.rotation_deg),
      frameAngle: worldAngle(frame),
      size: Math.max(0.5, (g.box.max.y - g.box.min.y) * ov.scale) * Math.sqrt(Math.abs(m[0] * m[3] - m[1] * m[2])),
    };
  });
}

/** A world-space drag delta in a letter's frame (x along its baseline, y down), for overrides. */
export function worldDeltaToLetter(o: KObject, spec: TextSpec, g: LetterGeom, d: Point): Point {
  const inv = invert(o.transform ?? IDENTITY_AFFINE) ?? IDENTITY_AFFINE;
  const local = { x: inv[0] * d.x + inv[2] * d.y, y: inv[1] * d.x + inv[3] * d.y };
  return rotateVec(local, -letterAngle(spec, g));
}

// ----- fallback: estimate from the object's own outlines ---------------------------------------

/**
 * Letters estimated from the object's outlines (world), when probes are not possible. Works for
 * straight baselines without an envelope; letters that touch are spread evenly over their line.
 */
export function estimateLayout(o: KObject, outlines: Polyline[]): TextLayout | null {
  if (o.shape.type !== 'text') return null;
  const spec = o.shape;
  if (spec.baseline.type !== 'straight' || spec.vertical || o.envelope) return null;
  const inv = invert(o.transform ?? IDENTITY_AFFINE) ?? IDENTITY_AFFINE;
  const local = outlines.map((l) => ({ closed: l.closed, points: l.points.map((p) => applyAffine(inv, p)) }));
  const h = Math.max(0.5, spec.height_mm);
  const refs = letterRefs(spec.text).filter((l) => isInked(l.ch));
  const clusters = clusterPolylines(local, 0.08 * h)
    .map((g) => boxOf(g))
    .filter((b): b is Rect => !!b);
  const out: LetterGeom[] = [];
  const lsp = Math.max(0.1, spec.line_spacing);
  const lines = new Map<number, LetterRef[]>();
  for (const l of refs) lines.set(l.line, [...(lines.get(l.line) ?? []), l]);
  for (const [line, ls] of lines) {
    // Right-to-left lines read from the right (as in readProbe).
    const dir = startsRtl(ls.map((l) => l.ch).join('')) ? -1 : 1;
    const mine = clusters.filter((b) => Math.round((centre(b).y + 0.4 * h) / (lsp * h)) === line).sort((a, b) => dir * (centre(a).x - centre(b).x));
    if (!mine.length) continue;
    if (mine.length === ls.length) {
      ls.forEach((l, i) => out.push({ index: l.index, ch: l.ch, line, box: mine[i] }));
      continue;
    }
    // Spread the letters evenly over the line's ink.
    const all = mine.reduce((a, b) => ({ min: { x: Math.min(a.min.x, b.min.x), y: Math.min(a.min.y, b.min.y) }, max: { x: Math.max(a.max.x, b.max.x), y: Math.max(a.max.y, b.max.y) } }));
    const w = (all.max.x - all.min.x) / ls.length;
    ls.forEach((l, i) => {
      const k = dir > 0 ? i : ls.length - 1 - i;
      out.push({ index: l.index, ch: l.ch, line, box: { min: { x: all.min.x + k * w, y: all.min.y }, max: { x: all.min.x + (k + 1) * w, y: all.max.y } } });
    });
  }
  // The outlines show moved letters: take their shifts back out (rotation / size are ignored).
  for (const g of out) {
    const ov = overrideOf(spec, g.index).offset;
    g.box = { min: { x: g.box.min.x - ov.x, y: g.box.min.y - ov.y }, max: { x: g.box.max.x - ov.x, y: g.box.max.y - ov.y } };
  }
  return out.length ? { letters: out, exact: false } : null;
}
