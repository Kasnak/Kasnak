// Auto-scroll near the canvas edge while drawing / dragging.

import { describe, expect, it } from 'vitest';
import { AUTO_SCROLL_BAND, AUTO_SCROLL_MAX, autoScrollVelocity } from './autoScroll';

describe('autoScrollVelocity', () => {
  const vp = { width: 800, height: 600 };
  const inset = { left: 20, top: 20 };
  it('is zero away from the edges and grows towards them (rulers excluded)', () => {
    expect(autoScrollVelocity({ x: 400, y: 300 }, vp, inset)).toEqual({ x: 0, y: 0 });
    const near = autoScrollVelocity({ x: 800 - AUTO_SCROLL_BAND / 2, y: 300 }, vp, inset);
    const edge = autoScrollVelocity({ x: 799, y: 300 }, vp, inset);
    expect(near.x).toBeGreaterThan(0);
    expect(edge.x).toBeGreaterThan(near.x);
    expect(edge.x).toBeLessThanOrEqual(AUTO_SCROLL_MAX);
    // left / top bands start after the rulers
    expect(autoScrollVelocity({ x: 20 + AUTO_SCROLL_BAND + 1, y: 300 }, vp, inset).x).toBe(0);
    expect(autoScrollVelocity({ x: 25, y: 25 }, vp, inset).x).toBeLessThan(0);
    expect(autoScrollVelocity({ x: 25, y: 25 }, vp, inset).y).toBeLessThan(0);
  });
});
