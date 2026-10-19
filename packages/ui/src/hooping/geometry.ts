// ui-hooping (K5): pure geometry of hoopings (HO-07 … HO-11, D-58). A hooping is a hoop copy
// placed on the design: centre in design mm, rotation in degrees clockwise (Y down, so the same
// sense as SVG `rotate()` and lib/geometry `rotation()`). Everything here works in the hoop's
// local frame (origin = hoop centre, x along the hoop's width) and converts with one rotation.

import type { Hoop, Hooping, Point, Rect } from '@kasnak/engine-api';

/** A hooping's sewing field, ready for fast point tests. */
export interface Frame {
  cx: number;
  cy: number;
  cos: number;
  sin: number;
  /** Half width / height of the sewing field (mm). */
  hw: number;
  hh: number;
  oval: boolean;
  rotation: number;
}

export function hoopingFrame(h: Pick<Hooping, 'hoop' | 'center' | 'rotation_deg'>): Frame {
  const r = ((h.rotation_deg || 0) * Math.PI) / 180;
  return {
    cx: h.center.x,
    cy: h.center.y,
    cos: Math.cos(r),
    sin: Math.sin(r),
    hw: Math.max(0.5, h.hoop.width / 2),
    hh: Math.max(0.5, h.hoop.height / 2),
    oval: h.hoop.shape === 'oval',
    rotation: h.rotation_deg || 0,
  };
}

/** Design point → hoop-local point. */
export function toLocal(f: Frame, x: number, y: number): Point {
  const dx = x - f.cx;
  const dy = y - f.cy;
  return { x: f.cos * dx + f.sin * dy, y: -f.sin * dx + f.cos * dy };
}

/** Hoop-local point → design point. */
export function toWorld(f: Frame, lx: number, ly: number): Point {
  return { x: f.cx + f.cos * lx - f.sin * ly, y: f.cy + f.sin * lx + f.cos * ly };
}

/** Is the design point inside the sewing field (`inset` mm inside its edge; negative = outside)? */
export function inFrame(f: Frame, x: number, y: number, inset = 0): boolean {
  const dx = x - f.cx;
  const dy = y - f.cy;
  const lx = f.cos * dx + f.sin * dy;
  const ly = -f.sin * dx + f.cos * dy;
  const a = f.hw - inset;
  const b = f.hh - inset;
  if (a <= 0 || b <= 0) return false;
  if (f.oval) return (lx * lx) / (a * a) + (ly * ly) / (b * b) <= 1 + 1e-9;
  return Math.abs(lx) <= a + 1e-9 && Math.abs(ly) <= b + 1e-9;
}

/** Axis-aligned box (design mm) of the sewing field. */
export function frameBox(f: Frame): Rect {
  const c = Math.abs(f.cos);
  const s = Math.abs(f.sin);
  const ex = f.oval ? Math.sqrt((f.hw * c) ** 2 + (f.hh * s) ** 2) : f.hw * c + f.hh * s;
  const ey = f.oval ? Math.sqrt((f.hw * s) ** 2 + (f.hh * c) ** 2) : f.hw * s + f.hh * c;
  return { min: { x: f.cx - ex, y: f.cy - ey }, max: { x: f.cx + ex, y: f.cy + ey } };
}

/** The four field corners (design mm), clockwise from the hoop's top left. */
export function frameCorners(f: Frame): Point[] {
  return [toWorld(f, -f.hw, -f.hh), toWorld(f, f.hw, -f.hh), toWorld(f, f.hw, f.hh), toWorld(f, -f.hw, f.hh)];
}

/** Angle in (-180, 180]. */
export function normalizeRotation(deg: number): number {
  let d = deg % 360;
  if (d <= -180) d += 360;
  if (d > 180) d -= 360;
  return Math.abs(d) < 1e-9 ? 0 : d;
}

/**
 * Snap a dragged rotation: multiples of 90° within 3°, else `step` degrees (0 = free).
 */
export function snapRotation(deg: number, step = 5): number {
  const n = normalizeRotation(deg);
  const right = Math.round(n / 90) * 90;
  if (Math.abs(n - right) <= 3) return normalizeRotation(right);
  return step > 0 ? normalizeRotation(Math.round(n / step) * step) : n;
}

/**
 * Distinct colours for the parts of each hooping on the canvas and in the panel. No red: red
 * means "not covered by any hooping".
 */
export const HOOPING_COLORS = ['#3b6fd8', '#e08a1f', '#12a594', '#8e5bd6', '#6f9a1f', '#d1468f', '#9a6b3b', '#1f9fc4'] as const;

export function hoopingColor(i: number): string {
  return HOOPING_COLORS[((i % HOOPING_COLORS.length) + HOOPING_COLORS.length) % HOOPING_COLORS.length];
}

/** Same placement (centre, rotation, hoop size / shape) within a small tolerance. */
export function samePlacement(a: Hooping, b: Hooping): boolean {
  return (
    Math.abs(a.center.x - b.center.x) < 1e-6 &&
    Math.abs(a.center.y - b.center.y) < 1e-6 &&
    Math.abs(normalizeRotation(a.rotation_deg - b.rotation_deg)) < 1e-6 &&
    a.hoop.width === b.hoop.width &&
    a.hoop.height === b.hoop.height &&
    (a.hoop.shape ?? 'rect') === (b.hoop.shape ?? 'rect')
  );
}

/** Round a placement to 0.01 mm / 0.01° (stable files, no float noise from drags). */
export function roundPlacement(h: Hooping): Hooping {
  const r = (v: number) => Math.round(v * 100) / 100;
  return { ...h, center: { x: r(h.center.x), y: r(h.center.y) }, rotation_deg: r(normalizeRotation(h.rotation_deg)) };
}

/**
 * Template grid lines of a hoop (HO-06) in hoop-local mm: lines every `step` mm through the centre,
 * clipped to the sewing field (rectangle or ellipse). `axis` lines are the centre cross.
 */
export function templateGrid(hoop: Pick<Hoop, 'width' | 'height' | 'shape'>, step: number): { minor: string; axis: string } {
  const hw = hoop.width / 2;
  const hh = hoop.height / 2;
  const oval = hoop.shape === 'oval';
  const s = Math.max(1, step);
  let minor = '';
  const f = (v: number) => (Math.round(v * 100) / 100).toString();
  // vertical lines at x = k·s
  for (let k = Math.ceil(-hw / s); k * s <= hw + 1e-9; k++) {
    const x = k * s;
    if (k === 0) continue;
    const half = oval ? hh * Math.sqrt(Math.max(0, 1 - (x * x) / (hw * hw))) : hh;
    if (half <= 0.01) continue;
    minor += `M${f(x)} ${f(-half)}V${f(half)}`;
  }
  for (let k = Math.ceil(-hh / s); k * s <= hh + 1e-9; k++) {
    const y = k * s;
    if (k === 0) continue;
    const half = oval ? hw * Math.sqrt(Math.max(0, 1 - (y * y) / (hh * hh))) : hw;
    if (half <= 0.01) continue;
    minor += `M${f(-half)} ${f(y)}H${f(half)}`;
  }
  const axis = `M${f(-hw)} 0H${f(hw)}M0 ${f(-hh)}V${f(hh)}`;
  return { minor, axis };
}

/**
 * Match marks (HO-11) between two hoopings with the same rotation: two crosses on the middle line
 * of their overlap, near the ends of the shared strip (design mm). Empty when they do not overlap
 * or are turned differently.
 */
export function matchMarks(a: Frame, b: Frame): Point[] {
  if (Math.abs(normalizeRotation(a.rotation - b.rotation)) > 0.5) return [];
  const d = toLocal(a, b.cx, b.cy);
  const horizontal = Math.abs(d.x) >= Math.abs(d.y);
  const lo = (c: number, h: number, bh: number) => Math.max(-h, c - bh);
  const hi = (c: number, h: number, bh: number) => Math.min(h, c + bh);
  const x0 = lo(d.x, a.hw, b.hw);
  const x1 = hi(d.x, a.hw, b.hw);
  const y0 = lo(d.y, a.hh, b.hh);
  const y1 = hi(d.y, a.hh, b.hh);
  if (x1 - x0 <= 0.01 || y1 - y0 <= 0.01) return [];
  if (horizontal) {
    const mx = (x0 + x1) / 2;
    const inset = Math.min(10, (y1 - y0) * 0.2);
    let ys = [y0 + inset, y1 - inset];
    if (a.oval || b.oval) ys = ys.map((y) => clampToEllipses(a, b, mx, y, true));
    return ys.map((y) => toWorld(a, mx, y));
  }
  const my = (y0 + y1) / 2;
  const inset = Math.min(10, (x1 - x0) * 0.2);
  let xs = [x0 + inset, x1 - inset];
  if (a.oval || b.oval) xs = xs.map((x) => clampToEllipses(a, b, x, my, false));
  return xs.map((x) => toWorld(a, x, my));
}

/** Pull a mark along one axis until it is inside both (oval) fields with 5 mm to spare. */
function clampToEllipses(a: Frame, b: Frame, x: number, y: number, moveY: boolean): number {
  let v = moveY ? y : x;
  for (let i = 0; i < 60; i++) {
    const p = moveY ? toWorld(a, x, v) : toWorld(a, v, y);
    if (inFrame(a, p.x, p.y, 5) && inFrame(b, p.x, p.y, 5)) return v;
    v *= 0.95;
  }
  return v;
}
