// ui-decor (K5): stamp tool (FS-08, tool `stamp`, Shift+T): drag any shape onto a fill — its outline
// is pressed into the fill (needle points line up along it) and the shape is removed (Alt keeps
// it). While the shape hovers over a fill, the fill previews live with the stamp; the drop is one
// undo step "Stamp". Esc cancels, Enter / Esc without a drag go back to Select. "Stamp selection"
// (palette) does the same without dragging for a selected shape and fill.

import type { KObject, ObjectId, Path, Point, Polyline } from '@kasnak/engine-api';
import { cmdLabel } from '../app/labels';
import { flattenPath, transformPath } from '../lib/bezier';
import { dist, IDENTITY_AFFINE, pointInPolygon, rectContainsPoint } from '../lib/geometry';
import { buildStampCommands, isDecorFill, stampPathsOf } from '../decor/fills';
import type { MarksPreview } from './marks';
import type { CanvasPointer, Tool, ToolContext } from './types';
import { reach } from '../lib/fingers';

const DRAG_PX = 4;

interface Drag {
  id: ObjectId;
  start: Point;
  startScreen: Point;
  at: Point;
  moved: boolean;
  world: Path | null;
  target: ObjectId | null;
  keep: boolean;
}

/** Is `p` inside the closed outline of fill `o` (even-odd, holes respected)? */
function insideFill(o: KObject, p: Point): boolean {
  if (o.shape.type !== 'path') return false;
  const rings = flattenPath(transformPath(o.shape.path, o.transform ?? IDENTITY_AFFINE), 0.2).filter((l) => l.closed);
  return rings.filter((l) => pointInPolygon(p, l.points)).length % 2 === 1;
}

export function createStampTool(ctx: ToolContext): Tool {
  let drag: Drag | null = null;

  const moved = (d: Drag): Path | null => (d.world ? transformPath(d.world, [1, 0, 0, 1, d.at.x - d.start.x, d.at.y - d.start.y]) : null);

  /** Topmost unlocked fill under `p` (not the dragged object). */
  const fillAt = (p: Point, except: ObjectId): KObject | null => {
    const s = ctx.state();
    const objs = s.design?.objects ?? [];
    for (let i = objs.length - 1; i >= 0; i--) {
      const o = objs[i];
      if (o.id === except || !o.visible || o.locked || !isDecorFill(o)) continue;
      const b = s.bounds[o.id];
      if (b && !rectContainsPoint(b, p)) continue;
      if (insideFill(o, p)) return o;
    }
    return null;
  };

  const publish = () => {
    if (!drag?.moved) {
      ctx.store.setState({ toolPreview: null });
      return;
    }
    const path = moved(drag);
    const target = drag.target ? ctx.state().design?.objects.find((o) => o.id === drag!.target) : null;
    const m: MarksPreview = {
      kind: 'marks',
      paths: [
        ...(path ? [{ path, cls: `k-decor-stamp dragging${drag.target ? ' over' : ''}` }] : []),
        ...(target && target.shape.type === 'path' ? [{ path: transformPath(target.shape.path, target.transform ?? IDENTITY_AFFINE), cls: 'k-decor-stamp-target', closed: true }] : []),
      ],
      labels: [{ p: drag.at, text: ctx.t(drag.target ? (drag.keep ? 'decor.tool.stampKeep' : 'decor.tool.stampDrop') : 'decor.tool.stampOver') }],
    };
    ctx.store.setState({ toolPreview: m });
  };

  const previewNow = () => {
    const d = drag;
    if (!d) return;
    const path = moved(d);
    if (!d.target || !path) {
      ctx.controller.cancelPreview();
      return;
    }
    ctx.controller.previewBuild((design) => {
      const cmds = buildStampCommands(design, d.target!, [{ id: d.id, world: path }], d.keep);
      return cmds ? { type: 'batch', commands: cmds, label: '' } : null;
    });
  };

  return {
    id: 'stamp',
    cursor: 'copy',
    hint: () => 'decor.hints.stamp',
    down(e: CanvasPointer) {
      if (e.button !== 0) return;
      const start = e.world;
      const screen = e.screen;
      void ctx.controller.hitTest(e.world, ctx.px(reach(5))).then(async (id) => {
        const o = id ? ctx.state().design?.objects.find((x) => x.id === id) : undefined;
        if (!o || o.locked) return;
        let outlines: Polyline[] | undefined = ctx.state().outlines[o.id];
        if (o.shape.type !== 'path' && !outlines) outlines = await ctx.controller.engine.objectOutlines(o.id).catch(() => undefined);
        const world = stampPathsOf(o, outlines);
        if (!world) return;
        drag = { id: o.id, start, startScreen: screen, at: start, moved: false, world, target: null, keep: e.alt };
      });
    },
    move(e) {
      if (!drag) return;
      if (!drag.moved && dist(e.screen, drag.startScreen) <= reach(DRAG_PX)) return;
      drag.moved = true;
      drag.at = e.world;
      drag.keep = e.alt;
      const t = fillAt(e.world, drag.id);
      drag.target = t?.id ?? null;
      publish();
      previewNow();
    },
    up() {
      const d = drag;
      drag = null;
      ctx.store.setState({ toolPreview: null });
      if (!d || !d.moved) return;
      const path = moved(d);
      if (!d.target || !path) {
        ctx.controller.cancelPreview();
        ctx.controller.toast('info', ctx.t('decor.tool.stampMissed'));
        return;
      }
      const target = d.target;
      void ctx.controller.exec((design) => {
        const cmds = buildStampCommands(design, target, [{ id: d.id, world: path }], d.keep);
        return cmds ? ctx.controller.batch(cmds, cmdLabel('decor.cmd.stamp')) : null;
      }, { select: [target], endPreview: true });
    },
    key(e) {
      if (e.key === 'Escape' || e.key === 'Enter') {
        if (drag) {
          drag = null;
          ctx.controller.cancelPreview();
          publish();
          return true;
        }
        ctx.controller.setTool('select');
        return true;
      }
      return false;
    },
    cancel() {
      if (drag?.moved) ctx.controller.cancelPreview();
      drag = null;
      publish();
    },
    dispose() {
      ctx.store.setState({ toolPreview: null });
    },
  };
}
