// The brushes' own state (fill brush, smooth brush, path eraser, join brush): options of the tool
// options bar and what the brush layer draws (cursor circle, strokes in progress or being applied).
// One small vanilla store per app, so a pointer move re-renders only the brush layer.

import { createStore, type StoreApi } from 'zustand/vanilla';
import { useStore } from 'zustand';
import type { Point } from '@kasnak/engine-api';
import type { Controller } from '../store/controller';
import { useController } from '../app/context';

/** A stroke drawn on the canvas (world mm): live while dragging, then until it is applied. */
export interface BrushStroke {
  points: Point[];
  /** Brush radius (mm). */
  r: number;
  look: 'paint' | 'erase' | 'path';
  /** Paint: the active thread's colour. */
  color?: string;
}

export interface BrushState {
  /** Brush diameter (mm). */
  size: number;
  /** Smooth brush strength 1–10. */
  strength: number;
  /** Pointer position over the canvas (world mm); null when away. */
  cursor: Point | null;
  strokes: BrushStroke[];
}

/** Sizes the [ and ] keys step through (mm). */
export const SIZE_STEPS = [0.5, 1, 1.5, 2, 3, 4, 5, 6, 8, 10, 12, 15, 20, 25, 30, 40, 50];
export const SIZE_MIN = SIZE_STEPS[0];
export const SIZE_MAX = SIZE_STEPS[SIZE_STEPS.length - 1];
export const STRENGTH_MAX = 10;

const stores = new WeakMap<Controller, StoreApi<BrushState>>();

export function brushStore(c: Controller): StoreApi<BrushState> {
  let s = stores.get(c);
  if (!s) {
    s = createStore<BrushState>()(() => ({ size: 6, strength: 4, cursor: null, strokes: [] }));
    stores.set(c, s);
  }
  return s;
}

export function useBrush<T>(select: (s: BrushState) => T): T {
  return useStore(brushStore(useController()), select);
}

export const clampSize = (v: number) => Math.min(SIZE_MAX, Math.max(SIZE_MIN, Math.round(v * 10) / 10));
export const clampStrength = (v: number) => Math.min(STRENGTH_MAX, Math.max(1, Math.round(v)));

/** The next larger (`dir` 1) or smaller (-1) size of SIZE_STEPS. */
export function stepSize(size: number, dir: 1 | -1): number {
  const next = dir > 0 ? SIZE_STEPS.find((s) => s > size + 1e-9) : [...SIZE_STEPS].reverse().find((s) => s < size - 1e-9);
  return next ?? size;
}

/** Smooth brush tolerance (mm) for a strength: 1 → 0.15 mm … 10 → 1.5 mm. */
export const smoothTolerance = (strength: number) => 0.15 * clampStrength(strength);
