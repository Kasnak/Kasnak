// Auto-scroll while drawing / dragging: when the pointer rests near the canvas edge the view pans
// that way (speed grows towards the edge). Shared by the point tools and Reshape.

import type { Point } from '@kasnak/engine-api';
import { panBy, type Size } from '../lib/view';
import { RULER_SIZE } from '../canvas/Rulers';
import type { ToolContext } from './types';

/** Width of the edge band (px) and top speed (px per frame). */
export const AUTO_SCROLL_BAND = 28;
export const AUTO_SCROLL_MAX = 16;
/** Without a pressed button the pointer must rest in the band this long first (ms). */
export const AUTO_SCROLL_DWELL = 250;

/** Pan velocity (screen px per frame; positive = towards right / bottom) for a pointer at `p`. */
export function autoScrollVelocity(p: Point, viewport: Size, inset: { left: number; top: number }): Point {
  const ramp = (depth: number) => {
    if (depth <= 0) return 0;
    const k = Math.min(1, depth / AUTO_SCROLL_BAND);
    return Math.max(1, AUTO_SCROLL_MAX * k * k);
  };
  const left = AUTO_SCROLL_BAND - (p.x - inset.left);
  const right = AUTO_SCROLL_BAND - (viewport.width - p.x);
  const top = AUTO_SCROLL_BAND - (p.y - inset.top);
  const bottom = AUTO_SCROLL_BAND - (viewport.height - p.y);
  return { x: ramp(right) - ramp(left), y: ramp(bottom) - ramp(top) };
}

const raf = (f: () => void): number =>
  typeof requestAnimationFrame === 'function' ? requestAnimationFrame(f) : (setTimeout(f, 16) as unknown as number);
const caf = (id: number) => (typeof cancelAnimationFrame === 'function' ? cancelAnimationFrame(id) : clearTimeout(id));

/** Is the canvas surface (not a chip, button or field on top of it) under this canvas point? */
function overCanvasSurface(p: Point): boolean {
  if (typeof document === 'undefined' || typeof document.elementFromPoint !== 'function') return true;
  const canvas = document.querySelector('.k-canvas');
  if (!canvas) return true;
  const r = canvas.getBoundingClientRect();
  const el = document.elementFromPoint(r.left + p.x, r.top + p.y);
  if (!el) return false;
  return !!el.closest('.k-canvas') && !el.closest('button, input, select, label, [role="group"], [role="radiogroup"], .k-tool-options');
}

/**
 * Drives the auto-scroll loop. `update(screen, pressed)` after every pointer move; `active()`
 * says whether the tool is drawing / dragging. Panning changes the view; the tool re-maps its
 * pointer from the view change.
 */
export function createAutoScroller(ctx: ToolContext, active: () => boolean) {
  let pos: Point | null = null;
  let pressed = false;
  let since = 0;
  let frame: number | null = null;

  const stop = () => {
    if (frame !== null) caf(frame);
    frame = null;
  };

  const tick = () => {
    frame = null;
    const s = ctx.state();
    // The pointer left the canvas (CanvasView clears pointerWorld) or the gesture ended.
    if (!pos || !active() || ctx.controller.pointerWorld === null) return;
    const inset = s.showRulers ? { left: RULER_SIZE, top: RULER_SIZE } : { left: 0, top: 0 };
    const v = autoScrollVelocity(pos, s.viewport, inset);
    if (!v.x && !v.y) return;
    const now = typeof performance !== 'undefined' ? performance.now() : Date.now();
    if (!pressed && now - since < AUTO_SCROLL_DWELL) {
      frame = raf(tick);
      return;
    }
    // Schedule first: the view change below re-enters the tool (and `update`) synchronously.
    frame = raf(tick);
    if (!pressed && !overCanvasSurface(pos)) return;
    ctx.controller.setView(panBy(s.view, -v.x, -v.y));
  };

  return {
    update(screen: Point, isPressed: boolean) {
      const s = ctx.state();
      const inset = s.showRulers ? { left: RULER_SIZE, top: RULER_SIZE } : { left: 0, top: 0 };
      const v = autoScrollVelocity(screen, s.viewport, inset);
      const w = pos ? autoScrollVelocity(pos, s.viewport, inset) : null;
      const wasIn = !!w && !!(w.x || w.y);
      pos = screen;
      pressed = isPressed;
      if (!v.x && !v.y) {
        stop();
        return;
      }
      if (!wasIn) since = typeof performance !== 'undefined' ? performance.now() : Date.now();
      if (frame === null && active()) frame = raf(tick);
    },
    stop() {
      stop();
      pos = null;
    },
  };
}
