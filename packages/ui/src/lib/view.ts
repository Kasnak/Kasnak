// Canvas view math. Matches the renderer contract:
//   screenX = (x - centerX) * zoom + width / 2,  screenY = (y - centerY) * zoom + height / 2
// zoom = CSS px per mm.

import type { Point, Rect } from '@kasnak/engine-api';
import { clamp } from './geometry';

export interface View {
  centerX: number;
  centerY: number;
  zoom: number;
}

export interface Size {
  width: number;
  height: number;
}

export const MIN_ZOOM = 0.25;
export const MAX_ZOOM = 250;
/** CSS px per mm of a nominal 96 dpi screen. */
export const DEFAULT_PX_PER_MM = 96 / 25.4;
/**
 * CSS px per mm at "100 %" (1 mm on screen = 1 mm): 96 dpi unless the screen was calibrated
 * (ui-canvas K1, CV-12: canvas/trueSize.ts). A live binding: importers see calibration changes.
 */
export let PX_PER_MM = DEFAULT_PX_PER_MM;
/** ui-canvas (K1): use a calibrated px-per-mm (null = 96 dpi). */
export function setScreenPxPerMm(pxPerMm: number | null): void {
  PX_PER_MM = pxPerMm && pxPerMm > 0 ? pxPerMm : DEFAULT_PX_PER_MM;
}

export function worldToScreen(v: View, s: Size, p: Point): Point {
  return { x: (p.x - v.centerX) * v.zoom + s.width / 2, y: (p.y - v.centerY) * v.zoom + s.height / 2 };
}

export function screenToWorld(v: View, s: Size, p: Point): Point {
  return { x: (p.x - s.width / 2) / v.zoom + v.centerX, y: (p.y - s.height / 2) / v.zoom + v.centerY };
}

/** Zoom by `factor` keeping the world point under `screen` fixed. */
export function zoomAt(v: View, s: Size, screen: Point, factor: number): View {
  const zoom = clamp(v.zoom * factor, MIN_ZOOM, MAX_ZOOM);
  const before = screenToWorld(v, s, screen);
  const next = { ...v, zoom };
  const after = screenToWorld(next, s, screen);
  return { centerX: v.centerX + (before.x - after.x), centerY: v.centerY + (before.y - after.y), zoom };
}

/** Two fingers move from `from` to `to`: the design stays under them (zoom and pan in one). */
export function pinchBy(v: View, s: Size, from: [Point, Point], to: [Point, Point]): View {
  const mid = ([a, b]: [Point, Point]) => ({ x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 });
  const gap = ([a, b]: [Point, Point]) => Math.max(1, Math.hypot(a.x - b.x, a.y - b.y));
  const m0 = mid(from);
  const m1 = mid(to);
  return zoomAt(panBy(v, m1.x - m0.x, m1.y - m0.y), s, m1, gap(to) / gap(from));
}

export function panBy(v: View, dxScreen: number, dyScreen: number): View {
  return { ...v, centerX: v.centerX - dxScreen / v.zoom, centerY: v.centerY - dyScreen / v.zoom };
}

/** View that fits `rect` into the viewport with `paddingPx` on each side. */
export function fitRect(rect: Rect, s: Size, paddingPx = 40): View {
  const w = Math.max(rect.max.x - rect.min.x, 1);
  const h = Math.max(rect.max.y - rect.min.y, 1);
  const availW = Math.max(s.width - paddingPx * 2, 50);
  const availH = Math.max(s.height - paddingPx * 2, 50);
  const zoom = clamp(Math.min(availW / w, availH / h), MIN_ZOOM, MAX_ZOOM);
  return { centerX: (rect.min.x + rect.max.x) / 2, centerY: (rect.min.y + rect.max.y) / 2, zoom };
}

export function zoomPercent(v: View): number {
  return (v.zoom / PX_PER_MM) * 100;
}

/** Visible world rectangle. */
export function visibleRect(v: View, s: Size): Rect {
  return { min: screenToWorld(v, s, { x: 0, y: 0 }), max: screenToWorld(v, s, { x: s.width, y: s.height }) };
}

const NICE_STEPS = [0.5, 1, 2, 5, 10, 20, 50, 100, 200, 500];

/** Adaptive grid: the minor step is the smallest "nice" step at least `minPx` apart. */
export function gridSteps(zoom: number, minPx = 10): { minor: number; major: number } {
  let minor = NICE_STEPS[NICE_STEPS.length - 1];
  for (const s of NICE_STEPS) {
    if (s * zoom >= minPx) {
      minor = s;
      break;
    }
  }
  // Major lines every 5 or 10 minor steps depending on the decade (1→10, 2→10, 5→50 ...).
  const lead = Math.round(minor / 10 ** Math.floor(Math.log10(minor)));
  const major = lead === 2 ? minor * 5 : minor * (lead === 5 ? 2 : 10);
  return { minor, major };
}

/** Wheel heuristics: a classic mouse wheel notch zooms, trackpad scrolling pans. */
export function isMouseWheel(e: { deltaX: number; deltaY: number; deltaMode: number }): boolean {
  if (e.deltaMode === 1 || e.deltaMode === 2) return true; // line / page mode = wheel
  return e.deltaX === 0 && Math.abs(e.deltaY) >= 50 && Number.isInteger(e.deltaY);
}
