// Fingers hide what they touch and wobble: while one is on the canvas the tools take twice the
// distance to hit a point and to start a drag (D-121). The canvas says which pointer is in use.

let finger = false;

export function setFinger(on: boolean): void {
  finger = on;
}

/** A hit or drag distance in screen px for the pointer in use. */
export const reach = (px: number): number => (finger ? px * 2 : px);
