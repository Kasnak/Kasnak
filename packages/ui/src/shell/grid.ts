// Grid (CV-04): user spacing with major / minor lines, or adaptive spacing that follows the zoom.
// Origin = hoop centre (design 0,0). Lengths in mm; inch users get inch-based adaptive steps
// (lib/units.ts). Used by the canvas background (drawing) and by snapping (ui-canvas).

import { gridSteps as adaptiveMm } from '../lib/view';
import { isInch, MM_PER_INCH, niceLengthStep, type LengthUnit } from '../lib/units';
import type { GridPrefs } from './prefs';

/** Lines closer than this (CSS px) are not drawn; the grid thins out instead of turning grey. */
export const MIN_LINE_PX = 6;

export interface GridSteps {
  /** Minor spacing (mm). */
  minor: number;
  /** Major spacing (mm), a multiple of `minor`. */
  major: number;
}

/** Adaptive steps: minor lines at least ~12 px apart; inch units use inch fractions. */
export function adaptiveSteps(zoom: number, unit: LengthUnit): GridSteps {
  if (!isInch(unit)) return adaptiveMm(zoom, 12);
  const minor = niceLengthStep(12 / zoom, unit);
  const inches = minor / MM_PER_INCH;
  if (inches < 1) {
    const majorIn = [0.25, 0.5, 1, 2].find((m) => m >= inches * 4 - 1e-9) ?? 1;
    return { minor, major: majorIn * MM_PER_INCH };
  }
  return { minor, major: minor * 5 };
}

/** Spacing the user asked for (fixed mode), or the adaptive one. Snapping uses `minor`. */
export function gridSpacing(prefs: GridPrefs, zoom: number, unit: LengthUnit): GridSteps {
  if (prefs.auto) return adaptiveSteps(zoom, unit);
  return { minor: prefs.spacing, major: prefs.spacing * prefs.majorEvery };
}

/**
 * What to draw at this zoom: fixed spacing keeps its values but hides minor lines that would be
 * closer than MIN_LINE_PX (and doubles the major step until it is readable).
 */
export function visibleGrid(prefs: GridPrefs, zoom: number, unit: LengthUnit): { minor: number | null; major: number } {
  const g = gridSpacing(prefs, zoom, unit);
  let major = g.major;
  while (major * zoom < MIN_LINE_PX * 2 && major < 1e5) major *= 2;
  const minor = g.minor * zoom >= MIN_LINE_PX && g.minor < major - 1e-9 ? g.minor : null;
  return { minor, major };
}

/** Snap step (mm) of the grid as shown now: the minor spacing (the store's `gridPrefs`). */
export function gridSnapStep(s: { gridPrefs: GridPrefs; view: { zoom: number }; lengthUnit: LengthUnit }): number {
  return gridSpacing(s.gridPrefs, s.view.zoom, s.lengthUnit).minor;
}

/** Positions k·step inside [min, max] (at most `limit` lines). */
export function gridPositions(min: number, max: number, step: number, limit = 2000): number[] {
  if (!(step > 0) || !Number.isFinite(min) || !Number.isFinite(max)) return [];
  const out: number[] = [];
  const start = Math.ceil(min / step - 1e-9);
  for (let k = start; k * step <= max + 1e-9 && out.length < limit; k++) out.push(k * step);
  return out;
}

/** Is `v` (mm) on a multiple of `step`? */
export function onStep(v: number, step: number): boolean {
  const q = v / step;
  return Math.abs(q - Math.round(q)) < 1e-6;
}
