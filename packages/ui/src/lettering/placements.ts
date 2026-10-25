// ui-k45 (glyphLayout): the letter handles (LT-10) and the text box (LT-11) from the engine's
// `glyphLayout(id)` — where each letter of a text object sits, in design mm, with its envelope and
// transform applied. Used whenever the engine has the call; `probe.ts` (measured in a scratch
// document) and `estimateLayout` (from the outlines) stay the fallback for adapters without it.
//
// Index convention (same as the probe and `GlyphOverride.index`): a letter's index counts the
// characters (code points) of `text` with '\n' left out; letters that sew nothing (spaces, characters
// the font lacks) get no placement, so indices skip them ("A BC" → 0, 2, 3). A cluster of several
// characters (combining marks, ligatures) has the index of its first character. Overrides are
// therefore matched by `index` directly.
//
// Placements answer for the object as the engine had it (`ref`). While the user drags, nudges or
// the next answer is on its way, the handles of the *shown* object (other overrides, another
// transform) are derived from the ref's placements in shape space (before the transform), with the
// engine's override model: the size changes about the baseline centre and moves the ink centre
// (`centre` = the rotation pivot, `base` = the scale pivot), the rotation turns about the centre, the
// shift is in the baseline frame. No engine call per frame; exact for the ref itself and for
// transform changes, a close preview for override changes under an envelope.

import type { Affine, GlyphOverride, GlyphPlacement, KObject, Point, Rect } from '@kasnak/engine-api';
import { applyAffine, boundsOfPoints, IDENTITY_AFFINE, invert } from '../lib/geometry';
import { letters as letterRefs, overrideOf, rotateVec } from './glyphs';
import { layoutKey, type LetterOnCanvas } from './layout';

const RAD = Math.PI / 180;

/** Engine placements and the version of the text object they were computed for. */
export interface EngineLetters {
  ref: KObject;
  placements: GlyphPlacement[];
}

/** One placement in shape space (the text's own coordinates, before its transform). */
interface ShapeLetter {
  index: number;
  /** Ink centre (rotation pivot). */
  c: Point;
  /** Baseline centre (scale pivot). */
  b: Point;
  /** Direction of the letter's x axis incl. its override rotation (degrees). */
  phi: number;
  /** Baseline direction without the override rotation (degrees). */
  theta: number;
  /** Ink box in the letter frame (origin `b`, x along `phi`, y down), shape mm. */
  box: Rect;
  /** Centre → base vector at scale 1, in the letter frame. */
  u: Point;
  /** The ref's override of this letter. */
  o: GlyphOverride;
}

const lin = (m: Affine, v: Point): Point => ({ x: m[0] * v.x + m[2] * v.y, y: m[1] * v.x + m[3] * v.y });
const dir = (deg: number): Point => ({ x: Math.cos(deg * RAD), y: Math.sin(deg * RAD) });
const angleOf = (v: Point): number => Math.atan2(v.y, v.x) / RAD;
const len = (v: Point): number => Math.hypot(v.x, v.y);

const shapeCache = new WeakMap<GlyphPlacement[], { ref: KObject; letters: Map<number, ShapeLetter> }>();

/** The ref's placements in shape space (cached per answer). */
function shapeLetters(e: EngineLetters): Map<number, ShapeLetter> {
  const hit = shapeCache.get(e.placements);
  if (hit && hit.ref === e.ref) return hit.letters;
  const m = e.ref.transform ?? IDENTITY_AFFINE;
  const inv = invert(m) ?? IDENTITY_AFFINE;
  const spec = e.ref.shape.type === 'text' ? e.ref.shape : null;
  const out = new Map<number, ShapeLetter>();
  for (const p of e.placements) {
    const o = spec ? overrideOf(spec, p.index) : { index: p.index, offset: { x: 0, y: 0 }, rotation_deg: 0, scale: 1, thread: null };
    // The engine's angle and box are in design mm (stretched by the transform): back to shape space.
    const phi = angleOf(lin(inv, dir(p.angle_deg)));
    const sx = len(lin(m, dir(phi))) || 1;
    const sy = len(lin(m, dir(phi + 90))) || 1;
    const c = applyAffine(inv, p.centre);
    const b = applyAffine(inv, p.base);
    const s0 = Math.max(1e-6, o.scale);
    const cb = rotateVec({ x: b.x - c.x, y: b.y - c.y }, -phi);
    out.set(p.index, {
      index: p.index,
      c,
      b,
      phi,
      theta: phi - o.rotation_deg,
      box: { min: { x: p.box.min.x / sx, y: p.box.min.y / sy }, max: { x: p.box.max.x / sx, y: p.box.max.y / sy } },
      u: { x: cb.x / s0, y: cb.y / s0 },
      o,
    });
  }
  shapeCache.set(e.placements, { ref: e.ref, letters: out });
  return out;
}

/**
 * Can the ref's placements stand for `shown`? Same object and the same letters on the same
 * baseline / envelope — only overrides, effects or the transform may differ.
 */
export function placementsFit(ref: KObject, shown: KObject): boolean {
  if (ref.id !== shown.id || ref.shape.type !== 'text' || shown.shape.type !== 'text') return false;
  const a = ref.shape;
  const b = shown.shape;
  return layoutKey(a) === layoutKey(b) && JSON.stringify(a.baseline) === JSON.stringify(b.baseline) && JSON.stringify(ref.envelope ?? null) === JSON.stringify(shown.envelope ?? null);
}

/** One letter of `shown` in shape space: the ref placement moved by the change of its override. */
function shownLetter(l: ShapeLetter, o1: GlyphOverride): { c: Point; b: Point; phi: number; theta: number; box: Rect } {
  const o0 = l.o;
  const s0 = Math.max(1e-6, o0.scale);
  const s1 = o1.scale;
  const same = s1 === o0.scale && o1.rotation_deg === o0.rotation_deg && o1.offset.x === o0.offset.x && o1.offset.y === o0.offset.y;
  if (same) return { c: l.c, b: l.b, phi: l.phi, theta: l.theta, box: l.box };
  // Centre: a bigger letter grows away from its baseline centre; the shift is in the baseline frame.
  const dc = rotateVec({ x: o1.offset.x - o0.offset.x - (s1 - s0) * l.u.x, y: o1.offset.y - o0.offset.y - (s1 - s0) * l.u.y }, l.theta);
  const c = { x: l.c.x + dc.x, y: l.c.y + dc.y };
  const phi = l.theta + o1.rotation_deg;
  // Base: turned with the letter about its centre, at the new size (delta form: exact for the ref).
  const b1 = rotateVec({ x: l.u.x * s1, y: l.u.y * s1 }, phi);
  const b0 = rotateVec({ x: l.u.x * s0, y: l.u.y * s0 }, l.phi);
  const b = { x: l.b.x + dc.x + b1.x - b0.x, y: l.b.y + dc.y + b1.y - b0.y };
  const k = s1 / s0;
  return { c, b, phi, theta: l.theta, box: { min: { x: l.box.min.x * k, y: l.box.min.y * k }, max: { x: l.box.max.x * k, y: l.box.max.y * k } } };
}

/**
 * The letter handles of `shown` (world mm) from the engine's placements of `ref`. Empty when the
 * placements can't stand for it (the text, font, baseline or envelope changed: wait for the next
 * answer).
 */
export function placementsOnCanvas(e: EngineLetters, shown: KObject): LetterOnCanvas[] {
  if (!placementsFit(e.ref, shown) || shown.shape.type !== 'text') return [];
  const spec = shown.shape;
  const map = shapeLetters(e);
  const m = shown.transform ?? IDENTITY_AFFINE;
  const chars = new Map(letterRefs(spec.text).map((r) => [r.index, r.ch]));
  const worldAngle = (deg: number) => angleOf(lin(m, dir(deg)));
  const out: LetterOnCanvas[] = [];
  for (const p of e.placements) {
    const l = map.get(p.index);
    if (!l) continue;
    const s = shownLetter(l, overrideOf(spec, p.index));
    const corner = (x: number, y: number) => {
      const v = rotateVec({ x, y }, s.phi);
      return applyAffine(m, { x: s.b.x + v.x, y: s.b.y + v.y });
    };
    out.push({
      index: p.index,
      ch: chars.get(p.index) ?? '',
      centre: applyAffine(m, s.c),
      base: applyAffine(m, s.b),
      corners: [corner(s.box.min.x, s.box.min.y), corner(s.box.max.x, s.box.min.y), corner(s.box.max.x, s.box.max.y), corner(s.box.min.x, s.box.max.y)],
      angle: worldAngle(s.phi),
      frameAngle: worldAngle(s.theta),
      size: Math.max(0.5, (s.box.max.y - s.box.min.y) * (len(lin(m, dir(s.phi + 90))) || 1)),
    });
  }
  return out;
}

/** A world-space drag delta in letter `index`'s baseline frame (the override's offset), like `worldDeltaToLetter`. */
export function placementDeltaToLetter(e: EngineLetters, o: KObject, index: number, d: Point): Point {
  const l = shapeLetters(e).get(index);
  if (!l) return { x: 0, y: 0 };
  const inv = invert(o.transform ?? IDENTITY_AFFINE) ?? IDENTITY_AFFINE;
  return rotateVec(lin(inv, d), -l.theta);
}

/**
 * The text's un-warped box in shape coordinates (the envelope box, LT-11): the letters' ink boxes.
 * Exact for a text without an envelope; with one, the placements are already warped (callers
 * unwarp or prefer another source).
 */
export function placementsShapeBox(e: EngineLetters): Rect | null {
  const pts: Point[] = [];
  for (const l of shapeLetters(e).values()) {
    for (const q of [l.box.min, { x: l.box.max.x, y: l.box.min.y }, l.box.max, { x: l.box.min.x, y: l.box.max.y }]) {
      const v = rotateVec(q, l.phi);
      pts.push({ x: l.b.x + v.x, y: l.b.y + v.y });
    }
  }
  return boundsOfPoints(pts);
}

/** Key of everything about a text object that moves its letters (when to ask the engine again). */
export function glyphObjectKey(o: KObject, defaultsVersion = 0): string {
  return JSON.stringify([o.id, o.shape, o.transform ?? null, o.envelope ?? null, defaultsVersion]);
}
