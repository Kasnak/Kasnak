// View math shared by the renderer, the app (pan/zoom, hit testing, overlays) and the demo.
// Contract mapping: screenX = (x - centerX) * zoom + cssWidth / 2,
//                   screenY = (y - centerY) * zoom + cssHeight / 2   (world mm, Y down, CSS px).

import type { Bounds, ViewState } from './types';

export interface Vec2 {
  x: number;
  y: number;
}

/** Smallest / largest zoom accepted by the helpers (CSS px per mm). */
export const MIN_ZOOM = 0.01;
export const MAX_ZOOM = 10000;

export function worldToScreen(view: ViewState, cssWidth: number, cssHeight: number, x: number, y: number): Vec2 {
  return {
    x: (x - view.centerX) * view.zoom + cssWidth / 2,
    y: (y - view.centerY) * view.zoom + cssHeight / 2,
  };
}

export function screenToWorld(view: ViewState, cssWidth: number, cssHeight: number, sx: number, sy: number): Vec2 {
  return {
    x: (sx - cssWidth / 2) / view.zoom + view.centerX,
    y: (sy - cssHeight / 2) / view.zoom + view.centerY,
  };
}

/** True when the view has finite numbers and a positive zoom. */
export function isValidView(view: ViewState | null | undefined): view is ViewState {
  return (
    view !== null &&
    view !== undefined &&
    Number.isFinite(view.centerX) &&
    Number.isFinite(view.centerY) &&
    Number.isFinite(view.zoom) &&
    view.zoom > 0
  );
}

/**
 * View that fits `bounds` into a `cssWidth` x `cssHeight` canvas with `paddingPx` free on each
 * side. A degenerate box (single point / line) uses `maxZoom`-limited scaling. `null` bounds give
 * a default view of 100 x 100 mm around the origin (the hoop centre).
 */
export function fitView(
  bounds: Bounds | null,
  cssWidth: number,
  cssHeight: number,
  paddingPx = 24,
  maxZoom = 200,
): ViewState {
  const b = bounds ?? { minX: -50, minY: -50, maxX: 50, maxY: 50 };
  const w = Math.max(1, cssWidth - 2 * paddingPx);
  const h = Math.max(1, cssHeight - 2 * paddingPx);
  const bw = Math.max(b.maxX - b.minX, 1e-6);
  const bh = Math.max(b.maxY - b.minY, 1e-6);
  const zoom = clamp(Math.min(w / bw, h / bh, maxZoom), MIN_ZOOM, MAX_ZOOM);
  return { centerX: (b.minX + b.maxX) / 2, centerY: (b.minY + b.maxY) / 2, zoom };
}

/**
 * Zoom by `factor` keeping the world point under screen position (sx, sy) fixed (mouse wheel).
 */
export function zoomAt(
  view: ViewState,
  cssWidth: number,
  cssHeight: number,
  sx: number,
  sy: number,
  factor: number,
): ViewState {
  const zoom = clamp(view.zoom * factor, MIN_ZOOM, MAX_ZOOM);
  const anchor = screenToWorld(view, cssWidth, cssHeight, sx, sy);
  return {
    centerX: anchor.x - (sx - cssWidth / 2) / zoom,
    centerY: anchor.y - (sy - cssHeight / 2) / zoom,
    zoom,
  };
}

/** Pan by a screen-space delta in CSS px (drag). */
export function panBy(view: ViewState, dxPx: number, dyPx: number): ViewState {
  return { centerX: view.centerX - dxPx / view.zoom, centerY: view.centerY - dyPx / view.zoom, zoom: view.zoom };
}

function clamp(v: number, lo: number, hi: number): number {
  return v < lo ? lo : v > hi ? hi : v;
}
