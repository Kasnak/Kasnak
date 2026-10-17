// Tracing backdrop geometry (D-36): placement in design mm (centre, size, rotation), corners,
// hit testing and the move / resize / rotate edits of the select tool.

import type { Backdrop, Point } from '@kasnak/engine-api';
import type { ImageSize } from './image';

const rad = (deg: number) => (deg * Math.PI) / 180;

/** Unit vectors of the image's own x (u) and y (v) axes in design space. */
function axes(b: Backdrop): { u: Point; v: Point } {
  const r = rad(b.rotation_deg);
  return { u: { x: Math.cos(r), y: Math.sin(r) }, v: { x: -Math.sin(r), y: Math.cos(r) } };
}

/** Image point (local, centred, mm) → design point. */
function toDesign(b: Backdrop, lx: number, ly: number): Point {
  const { u, v } = axes(b);
  return { x: b.center.x + u.x * lx + v.x * ly, y: b.center.y + u.y * lx + v.y * ly };
}

/** Design point → image-local point (centred, mm). */
export function toLocal(b: Backdrop, p: Point): Point {
  const { u, v } = axes(b);
  const dx = p.x - b.center.x;
  const dy = p.y - b.center.y;
  return { x: dx * u.x + dy * u.y, y: dx * v.x + dy * v.y };
}

/** Corners in design space: top-left, top-right, bottom-right, bottom-left (of the image). */
export function backdropCorners(b: Backdrop): [Point, Point, Point, Point] {
  const w = b.width / 2;
  const h = b.height / 2;
  return [toDesign(b, -w, -h), toDesign(b, w, -h), toDesign(b, w, h), toDesign(b, -w, h)];
}

/** Rotate knob: above the middle of the image's top edge, `offset` mm away. */
export function backdropRotateKnob(b: Backdrop, offset: number): Point {
  return toDesign(b, 0, -b.height / 2 - offset);
}

export function backdropContains(b: Backdrop, p: Point): boolean {
  const l = toLocal(b, p);
  return Math.abs(l.x) <= b.width / 2 && Math.abs(l.y) <= b.height / 2;
}

/** Size and centre that fit the image inside the hoop (or a 100 mm square), centred. */
export function fitBackdrop(img: ImageSize | null, hoop: { width: number; height: number } | null | undefined): Pick<Backdrop, 'center' | 'width' | 'height'> {
  const box = hoop ?? { width: 100, height: 100 };
  const iw = img && img.width > 0 ? img.width : 1;
  const ih = img && img.height > 0 ? img.height : 1;
  const s = Math.min(box.width / iw, box.height / ih);
  return { center: { x: 0, y: 0 }, width: round2(iw * s), height: round2(ih * s) };
}

export function moveBackdrop(b: Backdrop, dx: number, dy: number): Backdrop {
  return { ...b, center: { x: round2(b.center.x + dx), y: round2(b.center.y + dy) } };
}

/**
 * Resize by dragging corner `corner` (0..3, see `backdropCorners`) to `p`; the opposite corner
 * stays put. Proportions are kept unless `free`.
 */
export function resizeBackdrop(b: Backdrop, corner: number, p: Point, free: boolean): Backdrop {
  const sx = corner === 1 || corner === 2 ? 1 : -1; // dragged corner's side, image-local
  const sy = corner === 2 || corner === 3 ? 1 : -1;
  const anchor = toDesign(b, (-sx * b.width) / 2, (-sy * b.height) / 2);
  const { u, v } = axes(b);
  const d = { x: p.x - anchor.x, y: p.y - anchor.y };
  let w = Math.max(1, sx * (d.x * u.x + d.y * u.y));
  let h = Math.max(1, sy * (d.x * v.x + d.y * v.y));
  if (!free) {
    const s = Math.max(w / b.width, h / b.height);
    w = Math.max(1, b.width * s);
    h = Math.max(1, b.height * s);
  }
  const center = {
    x: anchor.x + u.x * ((sx * w) / 2) + v.x * ((sy * h) / 2),
    y: anchor.y + u.y * ((sx * w) / 2) + v.y * ((sy * h) / 2),
  };
  return { ...b, center: { x: round2(center.x), y: round2(center.y) }, width: round2(w), height: round2(h) };
}

/** Rotation from dragging the knob: the angle of `p` around the centre (Shift = 15° steps). */
export function rotateBackdrop(b: Backdrop, startAngle: number, startRotation: number, p: Point, snap: boolean): Backdrop {
  const a = (Math.atan2(p.y - b.center.y, p.x - b.center.x) * 180) / Math.PI;
  let r = startRotation + (a - startAngle);
  if (snap) r = Math.round(r / 15) * 15;
  r = ((((r + 180) % 360) + 360) % 360) - 180;
  return { ...b, rotation_deg: Math.round(r * 10) / 10 };
}

export function sameBackdrop(a: Backdrop | null | undefined, b: Backdrop | null | undefined): boolean {
  return JSON.stringify(a ?? null) === JSON.stringify(b ?? null);
}

function round2(v: number): number {
  return Math.round(v * 100) / 100;
}
