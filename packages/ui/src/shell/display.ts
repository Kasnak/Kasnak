// Display filters → stitch renderer options (CV-10, CV-09, CV-23). CanvasView spreads
// `displayRenderOptions(s)` into its `setOptions` call and re-pushes when `s.display` changes.

import type { ExtendedRenderOptions } from '@kasnak/renderer';
import type { DisplayFilters } from './prefs';

/** Round-thread shading strength of the flat view's "thread look" (CV-09). */
export const FLAT_THREAD_SHADING = 0.55;

export function displayRenderOptions(s: { display: DisplayFilters }): Partial<ExtendedRenderOptions> {
  const d = s.display;
  const out: Partial<ExtendedRenderOptions> = {
    showStitches: d.stitches,
    needlePoints: d.needlePoints,
    functionMarkers: d.markers,
    showJumps: d.connectors,
    flatShading: d.threadLook ? FLAT_THREAD_SHADING : 0,
  };
  // The density map reads best over faded stitches.
  if (d.density) out.dimmed = true;
  return out;
}

/** Number of filters that differ from "stitches only" (badge on the Show button). */
export function activeFilterCount(d: DisplayFilters): number {
  return (d.stitches ? 0 : 1) + (d.outlines ? 1 : 0) + (d.needlePoints ? 1 : 0) + (d.connectors ? 1 : 0) + (d.markers ? 1 : 0) + (d.density ? 1 : 0);
}
