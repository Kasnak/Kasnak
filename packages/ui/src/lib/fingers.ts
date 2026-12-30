// Fingers hide what they touch and wobble: while one is on the canvas the tools take twice the
// distance to hit a point and to start a drag (D-121). The canvas says which pointer is in use;
// until the first press it is the one the device is made for.

import { coarsePointer } from '../app/device';

let finger: boolean | null = null;
const byFinger = (): boolean => finger ?? coarsePointer();

export function setFinger(on: boolean): void {
  finger = on;
}

/** A hit or drag distance in screen px for the pointer in use. */
export const reach = (px: number): number => (byFinger() ? px * 2 : px);

/** Handles inside a small shape would cover it under a finger, and it could not be moved. Zoomed in they come back. */
export const roomInside = (width: number, height: number): boolean => !byFinger() || Math.min(width, height) >= 120;
