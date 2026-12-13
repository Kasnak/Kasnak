// Mirror across a drawn line (AR-06): with objects selected, drag the mirror axis (Shift = 15°
// steps); the selection is previewed mirrored and applied on release (one undo step). Hold Alt
// when releasing to keep the originals and add mirrored copies. Back to Select afterwards.

import { newId, type Affine, type Point } from '@kasnak/engine-api';
import { cmdLabel } from '../app/labels';
import { dist } from '../lib/geometry';
import { withWorldTransform } from '../lib/objects';
import { showSnapHint, snapPoint } from './snap';
import type { MarksPreview } from './marks';
import type { Tool, ToolContext } from './types';
import { selectionBox } from './handles';
import { rememberTransform } from '../builders/transform'; // Transform again

/** Reflection across the line through a and b. */
export function reflection(a: Point, b: Point): Affine | null {
  const l = dist(a, b);
  if (l < 1e-9) return null;
  const ux = (b.x - a.x) / l;
  const uy = (b.y - a.y) / l;
  const m00 = 2 * ux * ux - 1;
  const m01 = 2 * ux * uy;
  const m11 = 2 * uy * uy - 1;
  // x' = R (x - a) + a
  return [m00, m01, m01, m11, a.x - (m00 * a.x + m01 * a.y), a.y - (m01 * a.x + m11 * a.y)];
}

export function createMirrorTool(ctx: ToolContext): Tool {
  let a: Point | null = null;
  let m: Affine | null = null;

  const ids = () => {
    const s = ctx.state();
    const locked = new Set(s.design?.objects.filter((o) => o.locked).map((o) => o.id));
    return s.selection.filter((id) => !locked.has(id));
  };

  const reset = () => {
    a = null;
    m = null;
    showSnapHint(ctx, null);
    ctx.store.setState({ toolPreview: null, dragTransform: null });
  };

  return {
    id: 'mirror',
    cursor: 'crosshair',
    hint: () => (ids().length ? 'canvasK1.hint_mirror' : 'canvasK1.hint_mirrorSelect'),
    down(e) {
      if (e.button !== 0 || !ids().length) return;
      const r = snapPoint(ctx, e.world, { bypass: e.mod, exclude: new Set(ids()) });
      a = r.p;
    },
    move(e) {
      if (!a) return;
      let b = e.world;
      if (e.shift) {
        const step = Math.PI / 12;
        const ang = Math.round(Math.atan2(b.y - a.y, b.x - a.x) / step) * step;
        const l = dist(a, b);
        b = { x: a.x + Math.cos(ang) * l, y: a.y + Math.sin(ang) * l };
        showSnapHint(ctx, null);
      } else {
        const r = snapPoint(ctx, b, { bypass: e.mod, exclude: new Set(ids()) });
        showSnapHint(ctx, r.hint);
        b = r.p;
      }
      m = dist(ctx.toScreen(a), ctx.toScreen(b)) > 4 ? reflection(a, b) : null;
      // the axis, extended across the canvas
      const dir = { x: b.x - a.x, y: b.y - a.y };
      const l = Math.hypot(dir.x, dir.y) || 1;
      const far = 2000;
      const marks: MarksPreview = {
        kind: 'marks',
        lines: [
          { a: { x: a.x - (dir.x / l) * far, y: a.y - (dir.y / l) * far }, b: { x: a.x + (dir.x / l) * far, y: a.y + (dir.y / l) * far }, cls: 'k-mark-axis' },
          { a, b, cls: 'k-mark-axis strong' },
        ],
        dots: [
          { p: a, cls: 'k-mark-dot', r: 3.5 },
          { p: b, cls: 'k-mark-dot', r: 3.5 },
        ],
      };
      ctx.store.setState({ toolPreview: marks, dragTransform: m });
      const list = ids();
      const mm = m;
      if (mm) ctx.controller.previewBuild((d) => ctx.controller.buildUpdate(d, list, (o) => withWorldTransform(o, mm), ''));
    },
    up(e) {
      const mm = m;
      const list = ids();
      const box = selectionBox({ ...ctx.state(), dragTransform: null });
      reset();
      if (mm && list.length && box) rememberTransform(ctx.controller, mm, box, { x: (box.min.x + box.max.x) / 2, y: (box.min.y + box.max.y) / 2 }, e.alt);
      if (!mm || !list.length) {
        ctx.controller.cancelPreview();
        return;
      }
      if (e.alt) {
        // keep the originals: add mirrored copies after them
        const s = ctx.state();
        const copies = (s.design?.objects ?? []).filter((o) => list.includes(o.id)).map((o) => ({ ...withWorldTransform(structuredClone(o), mm), id: newId() }));
        ctx.controller.cancelPreview();
        void ctx.controller.addObjects(copies, cmdLabel('canvasK1.cmd_mirrorCopy')).then((ok) => ok && ctx.controller.setTool('select'));
        return;
      }
      void ctx.controller.updateObjects(list, (o) => withWorldTransform(o, mm), cmdLabel('canvasK1.cmd_mirrorLine'), { endPreview: true }).then(() => ctx.controller.setTool('select'));
    },
    cancel() {
      if (m) ctx.controller.cancelPreview();
      reset();
    },
    dispose() {
      showSnapHint(ctx, null);
      ctx.store.setState({ dragTransform: null });
    },
  };
}
