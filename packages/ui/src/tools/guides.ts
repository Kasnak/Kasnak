// Guides (CV-05): straight helper lines saved in the design (`design.guides`, `set_guides`, one
// undo step per change). Drag one out of a ruler (top ruler → horizontal, left ruler → vertical),
// drag it with Select to move it, drag it back onto its ruler to delete it, double-click it to
// type its position. "Add centre guides" puts one through the hoop centre each way. A dragged
// guide snaps to object edges / centres, the hoop and the grid (Alt = free, Shift = whole mm).
// No runtime imports from the store.

import type { Guide, Point } from '@kasnak/engine-api';
import { cmdLabel } from '../app/labels';
import type { Controller } from '../store/controller';
import { snapPoint } from './snap';
import type { ToolContext } from './types';
import { reach } from '../lib/fingers';

/** Pointer distance (screen px) that grabs a guide. */
export const GUIDE_HIT_PX = 4;
/** Ruler band width (canvas/Rulers RULER_SIZE). */
const RULER_PX = 20;

/** A guide being dragged: `index` null = a new one coming out of a ruler. */
export interface GuideDrag {
  index: number | null;
  orientation: Guide['orientation'];
  position: number;
  /** Released here it is deleted (over its ruler / outside the canvas). */
  remove: boolean;
}

export const guidesOf = (ctx: Pick<ToolContext, 'state'>): Guide[] => ctx.state().design?.guides ?? [];

/** Index of the guide under the pointer (screen), or null. */
export function guideAt(ctx: ToolContext, screen: Point): number | null {
  const gs = guidesOf(ctx);
  let best: number | null = null;
  let bd = reach(GUIDE_HIT_PX);
  gs.forEach((g, i) => {
    const s = ctx.toScreen(g.orientation === 'vertical' ? { x: g.position, y: 0 } : { x: 0, y: g.position });
    const d = g.orientation === 'vertical' ? Math.abs(s.x - screen.x) : Math.abs(s.y - screen.y);
    if (d <= bd) {
      bd = d;
      best = i;
    }
  });
  return best;
}

/** Replace the guide list as one undo step. */
export function commitGuides(c: Controller, guides: Guide[], labelKey: string): Promise<boolean> {
  return c.exec((d) => {
    const cur = d.guides ?? [];
    if (JSON.stringify(cur) === JSON.stringify(guides)) return null;
    return c.batch([{ type: 'set_guides', guides }], cmdLabel(labelKey));
  });
}

/** Guides through the hoop centre (both directions), unless there already are some. */
export function addCentreGuides(c: Controller): Promise<boolean> {
  const cur = c.store.getState().design?.guides ?? [];
  const next = [...cur];
  if (!cur.some((g) => g.orientation === 'vertical' && Math.abs(g.position) < 1e-6)) next.push({ orientation: 'vertical', position: 0 });
  if (!cur.some((g) => g.orientation === 'horizontal' && Math.abs(g.position) < 1e-6)) next.push({ orientation: 'horizontal', position: 0 });
  return commitGuides(c, next, 'canvasK1.cmd_centreGuides');
}

export function clearGuides(c: Controller): Promise<boolean> {
  return commitGuides(c, [], 'canvasK1.cmd_clearGuides');
}

/** Start dragging guide `index`. */
export function startGuideDrag(ctx: ToolContext, index: number): GuideDrag | null {
  const g = guidesOf(ctx)[index];
  if (!g) return null;
  const drag: GuideDrag = { index, orientation: g.orientation, position: g.position, remove: false };
  ctx.store.setState({ guideDrag: drag });
  return drag;
}

/** Start a new guide out of a ruler: the top ruler gives a horizontal guide, the left one a vertical guide. */
export function startRulerDrag(ctx: ToolContext, screen: Point, world: Point): GuideDrag | null {
  const s = ctx.state();
  if (!s.showRulers || !s.design) return null;
  const top = screen.y < RULER_PX;
  const left = screen.x < RULER_PX;
  if (top === left) return null; // the corner square or not on a ruler
  const orientation: Guide['orientation'] = top ? 'horizontal' : 'vertical';
  const drag: GuideDrag = { index: null, orientation, position: orientation === 'horizontal' ? world.y : world.x, remove: true };
  ctx.store.setState({ guideDrag: drag });
  return drag;
}

/** Follow the pointer: snapping (Alt = free, Shift = whole mm); over its ruler it would be deleted. */
export function moveGuideDrag(ctx: ToolContext, drag: GuideDrag, world: Point, screen: Point, mods: { alt: boolean; shift: boolean }): GuideDrag {
  const s = ctx.state();
  const vertical = drag.orientation === 'vertical';
  let pos = vertical ? world.x : world.y;
  if (mods.shift) pos = Math.round(pos);
  else {
    const r = snapPoint(ctx, world, { bypass: mods.alt, axes: vertical ? 'x' : 'y', excludeGuide: drag.index ?? undefined });
    pos = vertical ? r.p.x : r.p.y;
  }
  const over = s.showRulers ? (vertical ? screen.x < RULER_PX : screen.y < RULER_PX) : vertical ? screen.x < 0 : screen.y < 0;
  const outside = screen.x < 0 || screen.y < 0 || screen.x > s.viewport.width || screen.y > s.viewport.height;
  const next: GuideDrag = { ...drag, position: Math.round(pos * 1000) / 1000, remove: over || outside };
  ctx.store.setState({ guideDrag: next });
  return next;
}

/** Release: add / move / delete as one undo step. */
export function endGuideDrag(ctx: ToolContext, drag: GuideDrag): Promise<boolean> {
  ctx.store.setState({ guideDrag: null });
  const cur = guidesOf(ctx);
  if (drag.index === null) {
    if (drag.remove) return Promise.resolve(false);
    return commitGuides(ctx.controller, [...cur, { orientation: drag.orientation, position: drag.position }], 'canvasK1.cmd_addGuide');
  }
  if (drag.remove) return commitGuides(ctx.controller, cur.filter((_, i) => i !== drag.index), 'canvasK1.cmd_deleteGuide');
  return commitGuides(
    ctx.controller,
    cur.map((g, i) => (i === drag.index ? { ...g, position: drag.position } : g)),
    'canvasK1.cmd_moveGuide',
  );
}

/** Set a guide's position (typed value, mm). */
export function setGuidePosition(c: Controller, index: number, position: number): Promise<boolean> {
  const cur = c.store.getState().design?.guides ?? [];
  if (!cur[index] || !Number.isFinite(position)) return Promise.resolve(false);
  return commitGuides(
    c,
    cur.map((g, i) => (i === index ? { ...g, position } : g)),
    'canvasK1.cmd_moveGuide',
  );
}
