// Selection box and handle geometry, shared by the select tool and the SVG overlay.

import type { Affine, KObject, Point, Rect } from '@kasnak/engine-api';
import { applyAffine, rectCenter, transformRect, unionRects } from '../lib/geometry';
import { angleKind, objectAngle } from '../lib/objects';
import { roomInside } from '../lib/fingers';
import type { AppState } from '../store/store';
import { backdropCorners, backdropRotateKnob } from '../lib/backdrop';

export type HandleId = 'nw' | 'n' | 'ne' | 'e' | 'se' | 's' | 'sw' | 'w' | 'rotate';

export const ROTATE_OFFSET_PX = 26;
export const HANDLE_HIT_PX = 8;
export const ANGLE_HANDLE_PX = 56;

/** World-space bounding box of the selection (with the live drag transform applied). */
export function selectionBox(s: Pick<AppState, 'selection' | 'bounds' | 'dragTransform'>): Rect | null {
  return computeSelectionBox(s.selection, s.bounds, s.dragTransform);
}

export function computeSelectionBox(selection: string[], bounds: Record<string, Rect>, drag: Affine | null): Rect | null {
  const rects = selection.map((id) => bounds[id]).filter((r): r is Rect => !!r);
  const box = unionRects(rects);
  if (!box) return null;
  return drag ? transformRect(drag, box) : box;
}

/** Handle positions in screen px for a screen-space box. */
export function handlePoints(min: Point, max: Point): { id: HandleId; p: Point }[] {
  const cx = (min.x + max.x) / 2;
  const cy = (min.y + max.y) / 2;
  return [
    { id: 'nw', p: { x: min.x, y: min.y } },
    { id: 'n', p: { x: cx, y: min.y } },
    { id: 'ne', p: { x: max.x, y: min.y } },
    { id: 'e', p: { x: max.x, y: cy } },
    { id: 'se', p: { x: max.x, y: max.y } },
    { id: 's', p: { x: cx, y: max.y } },
    { id: 'sw', p: { x: min.x, y: max.y } },
    { id: 'w', p: { x: min.x, y: cy } },
    { id: 'rotate', p: { x: cx, y: min.y - ROTATE_OFFSET_PX } },
  ];
}

/** The handle opposite to `id` (scale anchor). */
export function oppositeHandle(id: HandleId): HandleId {
  const map: Record<HandleId, HandleId> = {
    nw: 'se',
    n: 's',
    ne: 'sw',
    e: 'w',
    se: 'nw',
    s: 'n',
    sw: 'ne',
    w: 'e',
    rotate: 'rotate',
  };
  return map[id];
}

export function handleCursor(id: HandleId, mode: 'scale' | 'skew' = 'scale'): string {
  if (mode === 'skew' && (id === 'n' || id === 's')) return 'ew-resize';
  if (mode === 'skew' && (id === 'e' || id === 'w')) return 'ns-resize';
  switch (id) {
    case 'nw':
    case 'se':
      return 'nwse-resize';
    case 'ne':
    case 'sw':
      return 'nesw-resize';
    case 'n':
    case 's':
      return 'ns-resize';
    case 'e':
    case 'w':
      return 'ew-resize';
    default:
      return 'grab';
  }
}

/** The object whose fill angle can be edited on canvas (single fill object), if any. */
export function angleObject(s: Pick<AppState, 'selection' | 'design'>): KObject | null {
  if (s.selection.length !== 1 || !s.design) return null;
  const o = s.design.objects.find((x) => x.id === s.selection[0]);
  if (!o || angleKind(o) === null || o.locked || !o.visible) return null;
  return o;
}

/**
 * Centre (world) and knob (screen) of the stitch-angle handle (fill, satin, text). `auto` = the
 * object has an automatic angle: the handle is drawn at 0° and dragging it makes the angle fixed.
 */
export function angleHandle(
  o: KObject | null,
  bounds: Record<string, Rect>,
  drag: Affine | null,
  dragAngle: number | null,
  toScreen: (p: Point) => Point,
): { center: Point; knob: Point; angle: number; auto: boolean } | null {
  if (!o) return null;
  const current = objectAngle(o);
  if (current === undefined) return null;
  const box = bounds[o.id];
  if (!box) return null;
  const c = rectCenter(drag ? transformRect(drag, box) : box);
  const [a, b] = [toScreen(box.min), toScreen(box.max)];
  if (dragAngle === null && !roomInside(b.x - a.x, b.y - a.y)) return null;
  const auto = dragAngle === null && current === null;
  const angle = dragAngle ?? current ?? 0;
  const sc = toScreen(c);
  const r = (angle * Math.PI) / 180;
  return { center: c, knob: { x: sc.x + Math.cos(r) * ANGLE_HANDLE_PX, y: sc.y + Math.sin(r) * ANGLE_HANDLE_PX }, angle, auto };
}

export function stateAngleHandle(s: AppState, toScreen: (p: Point) => Point) {
  return angleHandle(angleObject(s), s.bounds, s.dragTransform, s.dragAngle, toScreen);
}

/** The single selected object if it has a pinned entry or exit point. */
/** Screen positions of an unlocked tracing image's corner handles and rotate knob (D-36). */
export function backdropHandles(s: Pick<AppState, 'design' | 'backdropDrag' | 'tool' | 'view'>, toScreen: (p: Point) => Point) {
  const b = s.backdropDrag ?? s.design?.backdrop ?? null;
  if (!b || !b.visible || b.locked || s.tool !== 'select') return null;
  const corners = backdropCorners(b).map(toScreen);
  const topMid = toScreen(backdropRotateKnob(b, 0));
  const knob = toScreen(backdropRotateKnob(b, ROTATE_OFFSET_PX / s.view.zoom));
  return { backdrop: b, corners, topMid, knob };
}

export function pinnedObject(s: Pick<AppState, 'selection' | 'design'>): KObject | null {
  if (s.selection.length !== 1 || !s.design) return null;
  const o = s.design.objects.find((x) => x.id === s.selection[0]);
  return o && !o.locked && (o.entry || o.exit) ? o : null;
}

/** Apply an optional live drag transform to a world point. */
export function applyToPoint(m: Affine | null, p: Point): Point {
  return m ? applyAffine(m, p) : p;
}
