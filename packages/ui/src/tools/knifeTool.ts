// Knife (AR-15): draw a cut line — drag for a straight cut (Shift = 15° steps), or click points
// and finish with Enter / double-click. The selected path objects (or, with nothing selected, every
// unlocked path object the line crosses) are cut with `engine.geometry.knife`; each piece keeps the
// object's settings and takes its place in the sewing order. One undo step. The tool is offered
// only when the engine has geometry operations.

import { newId, type KObject, type ObjectId, type Path, type Point, type Rect } from '@kasnak/engine-api';
import { cmdLabel } from '../app/labels';
import { transformPath } from '../lib/bezier';
import { dist, IDENTITY_AFFINE, rectsIntersect } from '../lib/geometry';
import { showSnapHint, snapPoint } from './snap';
import type { MarksPreview } from './marks';
import type { CanvasPointer, Tool, ToolContext } from './types';
import { reach } from '../lib/fingers';

const DRAG_PX = 4;

const rectOf = (pts: Point[]): Rect => ({
  min: { x: Math.min(...pts.map((p) => p.x)), y: Math.min(...pts.map((p) => p.y)) },
  max: { x: Math.max(...pts.map((p) => p.x)), y: Math.max(...pts.map((p) => p.y)) },
});

/** Rotate b around a to the nearest multiple of 15°. */
function snap15(a: Point, b: Point): Point {
  const l = dist(a, b);
  const step = Math.PI / 12;
  const ang = Math.round(Math.atan2(b.y - a.y, b.x - a.x) / step) * step;
  return { x: a.x + Math.cos(ang) * l, y: a.y + Math.sin(ang) * l };
}

/** Cut `targets` along `line` (world) and build the replacing command. */
export async function knifeCommand(ctx: ToolContext, line: Point[], overlap: number): Promise<{ ids: ObjectId[]; cut: number } | null> {
  const geo = ctx.controller.engine.geometry;
  const s = ctx.state();
  if (!geo || !s.design || line.length < 2) return null;
  const lineBox = rectOf(line);
  const selected = new Set(s.selection);
  const objs = s.design.objects;
  const targets = objs
    .map((o, index) => ({ o, index }))
    .filter(({ o }) => o.shape.type === 'path' && !o.locked && o.visible && (selected.size ? selected.has(o.id) : !!s.bounds[o.id] && rectsIntersect(s.bounds[o.id], lineBox)));
  const pieces: { index: number; o: KObject; paths: Path[] }[] = [];
  for (const { o, index } of targets) {
    if (o.shape.type !== 'path') continue;
    const world = transformPath(o.shape.path, o.transform ?? IDENTITY_AFFINE);
    try {
      const paths = await geo.knife(world, line, overlap);
      if (paths.length >= 2) pieces.push({ index, o, paths });
    } catch {
      /* not cut */
    }
  }
  if (!pieces.length) return null;
  // Build from the last object to the first so the indices stay valid.
  const newIds: ObjectId[] = [];
  const ok = await ctx.controller.exec((d) => {
    const cmds: import('@kasnak/engine-api').Command[] = [];
    for (const p of [...pieces].sort((a, b) => b.index - a.index)) {
      const index = d.objects.findIndex((x) => x.id === p.o.id);
      if (index < 0) continue;
      p.paths.forEach((path, k) => {
        const id = newId();
        newIds.push(id);
        const piece: KObject = { ...structuredClone(p.o), id, name: `${p.o.name} ${k + 1}`, shape: { type: 'path', path }, angle_lines: undefined };
        delete piece.transform;
        delete piece.entry;
        delete piece.exit;
        delete piece.angle_lines;
        cmds.push({ type: 'add_object', object: piece, index: index + k });
      });
      cmds.push({ type: 'remove_objects', ids: [p.o.id] });
    }
    return ctx.controller.batch(cmds, cmdLabel('canvasK1.cmd_knife'));
  }, { select: newIds });
  return ok ? { ids: newIds, cut: pieces.length } : null;
}

export function createKnifeTool(ctx: ToolContext): Tool {
  let pts: Point[] = [];
  let dragStart: { world: Point; screen: Point } | null = null;
  let dragging = false;
  let cursor: Point | null = null;
  let busy = false;

  const publish = () => {
    const line = cursor ? [...pts, cursor] : pts;
    if (line.length < 1) {
      ctx.store.setState({ toolPreview: null });
      return;
    }
    const m: MarksPreview = {
      kind: 'marks',
      polylines: [{ points: line, closed: false, cls: 'k-mark-knife' }],
      dots: pts.map((p) => ({ p, cls: 'k-mark-dot', r: 3 })),
    };
    ctx.store.setState({ toolPreview: m });
  };

  const point = (e: CanvasPointer): Point => {
    const last = pts[pts.length - 1];
    if (e.shift && last) return snap15(last, e.world);
    const r = snapPoint(ctx, e.world, { bypass: e.alt || e.mod });
    showSnapHint(ctx, r.hint);
    return r.p;
  };

  const reset = () => {
    pts = [];
    cursor = null;
    dragStart = null;
    dragging = false;
    showSnapHint(ctx, null);
    ctx.store.setState({ toolPreview: null });
  };

  const cut = () => {
    const line = pts;
    reset();
    if (line.length < 2 || busy) return;
    busy = true;
    void knifeCommand(ctx, line, ctx.state().knifeOverlap).then((r) => {
      busy = false;
      if (!r) ctx.controller.toast('info', ctx.t('canvasK1.knifeNothing'));
    });
  };

  return {
    id: 'knife',
    cursor: 'crosshair',
    hint: () => 'canvasK1.hint_knife',
    down(e) {
      if (e.button !== 0) return;
      const p = point(e);
      if (!pts.length) pts = [p];
      dragStart = { world: p, screen: e.screen };
      dragging = false;
      publish();
    },
    move(e) {
      if (!pts.length) return;
      if (dragStart && !dragging && dist(e.screen, dragStart.screen) > reach(DRAG_PX) && pts.length === 1) dragging = true;
      cursor = point(e);
      publish();
    },
    up(e) {
      if (!dragStart) return;
      const p = point(e);
      dragStart = null;
      if (dragging) {
        // a drag is one straight cut
        pts = [pts[0], p];
        cut();
        return;
      }
      const last = pts[pts.length - 1];
      if (pts.length >= 1 && dist(ctx.toScreen(last), e.screen) > 2) pts.push(p);
      publish();
    },
    doubleClick() {
      cut();
    },
    key(e) {
      if (e.key === 'Enter') {
        cut();
        return true;
      }
      if (e.key === 'Backspace' && pts.length) {
        pts.pop();
        publish();
        return true;
      }
      return false;
    },
    cancel() {
      reset();
    },
    dispose() {
      showSnapHint(ctx, null);
    },
  };
}
