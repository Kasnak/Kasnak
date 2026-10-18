// Angle lines (IN-09): stitch-direction lines drawn across a closed fill / satin object; the
// engine blends the stitch direction between them. Stored in `Object.angle_lines` in shape
// coordinates (before the object's transform).

import type { KObject, Point } from '@kasnak/engine-api';
import { applyAffine, IDENTITY_AFFINE, invert } from '../lib/geometry';
import { isClosedPath } from '../lib/bezier';
import type { AppState } from '../store/store';

/** Objects that take angle lines: closed fills / satins / contours (paths) and satin columns. */
export function canHaveAngleLines(o: KObject): boolean {
  if (o.locked) return false;
  const st = o.stitch.type;
  if (o.shape.type === 'column') return true;
  if (o.shape.type !== 'path' || !isClosedPath(o.shape.path)) return false;
  return st === 'fill' || st === 'satin' || st === 'contour';
}

/** The single selected object that takes angle lines. */
export function angleLineTarget(s: Pick<AppState, 'selection' | 'design'>): KObject | null {
  if (s.selection.length !== 1 || !s.design) return null;
  const o = s.design.objects.find((x) => x.id === s.selection[0]);
  return o && canHaveAngleLines(o) ? o : null;
}

/** World positions of an object's angle lines. */
export function worldAngleLines(o: KObject): [Point, Point][] {
  const m = o.transform ?? IDENTITY_AFFINE;
  return (o.angle_lines ?? []).map(([a, b]) => [applyAffine(m, a), applyAffine(m, b)]);
}

/** A world line in the object's shape coordinates. */
export function toShapeLine(o: KObject, a: Point, b: Point): [Point, Point] {
  const inv = invert(o.transform ?? IDENTITY_AFFINE) ?? IDENTITY_AFFINE;
  return [applyAffine(inv, a), applyAffine(inv, b)];
}

/** Lines shown on the canvas: the selected object's, with Select, Reshape and the angle-lines tool. */
export function angleLinesOf(s: Pick<AppState, 'selection' | 'design' | 'tool'>): [Point, Point][] {
  if (s.tool !== 'select' && s.tool !== 'angleLines') return [];
  const o = angleLineTarget(s);
  return o ? worldAngleLines(o) : [];
}
