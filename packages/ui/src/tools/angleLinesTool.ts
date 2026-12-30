// Angle lines tool (IN-09): with a closed fill / satin object (or a satin column) selected — or a
// click on one to pick it — drag lines across it to set the stitch direction there; the engine
// blends between the lines. The new line is previewed live (stitches included) and added on
// release as one undo step. Drag a line's end to move it, click a line and press Delete to remove
// it. Shift = 15° steps. Esc returns to Select. Lines are kept in shape coordinates.

import type { KObject, Point } from '@kasnak/engine-api';
import { cmdLabel } from '../app/labels';
import { dist } from '../lib/geometry';
import { angleLineTarget, canHaveAngleLines, toShapeLine, worldAngleLines } from './angleLines';
import type { MarksPreview } from './marks';
import { nearestOnLine } from './reshapeGeometry';
import type { CanvasPointer, Tool, ToolContext } from './types';
import { reach } from '../lib/fingers';

const HIT_PX = 7;
const DRAG_PX = 4;

type Drag = { k: 'new'; a: Point; b: Point; start: Point; moved: boolean } | { k: 'end'; index: number; end: 0 | 1; b: Point; moved: boolean; start: Point };

export function createAngleLinesTool(ctx: ToolContext): Tool {
  let drag: Drag | null = null;
  let selected: number | null = null;
  let unsub: (() => void) | null = null;

  const target = (): KObject | null => angleLineTarget(ctx.state());

  const linesNow = (o: KObject): [Point, Point][] => {
    const lines = worldAngleLines(o);
    if (drag?.k === 'new' && drag.moved) lines.push([drag.a, drag.b]);
    if (drag?.k === 'end' && drag.moved && lines[drag.index]) lines[drag.index][drag.end] = drag.b;
    return lines;
  };

  const withLines = (o: KObject, world: [Point, Point][]): KObject => ({ ...o, angle_lines: world.map(([a, b]) => toShapeLine(o, a, b)) });

  const publish = () => {
    const o = target();
    if (!o) {
      ctx.store.setState({ toolPreview: null });
      return;
    }
    const lines = linesNow(o);
    const m: MarksPreview = {
      kind: 'marks',
      lines: lines.map(([a, b], i) => ({ a, b, cls: `k-mark-angle${i === selected ? ' selected' : ''}${drag?.k === 'new' && i === lines.length - 1 && drag.moved ? ' new' : ''}` })),
      dots: lines.flatMap(([a, b]) => [
        { p: a, cls: 'k-mark-dot', r: 3.5 },
        { p: b, cls: 'k-mark-dot', r: 3.5 },
      ]),
    };
    ctx.store.setState({ toolPreview: m });
  };

  const previewNow = () => {
    const o = target();
    if (!o) return;
    ctx.controller.preview({ type: 'update_object', object: withLines(o, linesNow(o)) });
  };

  const commit = (o: KObject, lines: [Point, Point][], labelKey: string) =>
    ctx.controller.updateObjects([o.id], (cur) => withLines(cur, lines), cmdLabel(labelKey), { endPreview: true });

  const removeSelected = () => {
    const o = target();
    if (!o || selected === null) return;
    const lines = worldAngleLines(o).filter((_, i) => i !== selected);
    selected = null;
    void commit(o, lines, 'canvasK1.cmd_angleLineDelete');
  };

  const hitEnd = (o: KObject, screen: Point): { index: number; end: 0 | 1 } | null => {
    let best: { index: number; end: 0 | 1 } | null = null;
    let bd = reach(HIT_PX);
    worldAngleLines(o).forEach(([a, b], index) =>
      ([a, b] as const).forEach((p, end) => {
        const d = dist(ctx.toScreen(p), screen);
        if (d <= bd) {
          bd = d;
          best = { index, end: end as 0 | 1 };
        }
      }),
    );
    return best;
  };

  const hitLine = (o: KObject, world: Point): number | null => {
    const tol = ctx.px(reach(HIT_PX));
    let best: number | null = null;
    let bd = tol;
    worldAngleLines(o).forEach(([a, b], i) => {
      const d = nearestOnLine(a, b, world).d;
      if (d <= bd) {
        bd = d;
        best = i;
      }
    });
    return best;
  };

  const constrain = (a: Point, b: Point, shift: boolean): Point => {
    if (!shift) return b;
    const step = Math.PI / 12;
    const ang = Math.round(Math.atan2(b.y - a.y, b.x - a.x) / step) * step;
    const l = dist(a, b);
    return { x: a.x + Math.cos(ang) * l, y: a.y + Math.sin(ang) * l };
  };

  return {
    id: 'angleLines',
    cursor: 'crosshair',
    hint: () => (target() ? 'canvasK1.hint_angleLines' : 'canvasK1.hint_angleLinesSelect'),
    activate() {
      publish();
      unsub = ctx.store.subscribe((s, prev) => {
        if (!drag && (s.design !== prev.design || s.selection !== prev.selection || s.view !== prev.view)) publish();
      });
    },
    down(e: CanvasPointer) {
      if (e.button !== 0) return;
      const o = target();
      if (!o) {
        // pick an object that takes angle lines
        void ctx.controller.hitTest(e.world, ctx.px(reach(5))).then((id) => {
          const hit = id ? ctx.state().design?.objects.find((x) => x.id === id) : null;
          if (hit && canHaveAngleLines(hit)) ctx.controller.select([hit.id]);
          else if (hit) ctx.controller.toast('info', ctx.t('canvasK1.angleLinesNotHere'));
        });
        return;
      }
      const end = hitEnd(o, e.screen);
      if (end) {
        selected = end.index;
        drag = { k: 'end', ...end, b: e.world, moved: false, start: e.screen };
        publish();
        return;
      }
      const line = hitLine(o, e.world);
      if (line !== null) {
        selected = line;
        publish();
        return;
      }
      selected = null;
      drag = { k: 'new', a: e.world, b: e.world, start: e.screen, moved: false };
    },
    move(e) {
      if (!drag) return;
      if (!drag.moved && dist(e.screen, drag.start) <= reach(DRAG_PX)) return;
      drag.moved = true;
      if (drag.k === 'new') drag.b = constrain(drag.a, e.world, e.shift);
      else {
        const o = target();
        const other = o ? worldAngleLines(o)[drag.index]?.[drag.end === 0 ? 1 : 0] : null;
        drag.b = other ? constrain(other, e.world, e.shift) : e.world;
      }
      publish();
      previewNow();
    },
    up() {
      const d = drag;
      drag = null;
      const o = target();
      if (!d || !o || !d.moved) {
        publish();
        return;
      }
      const lines = worldAngleLines(o);
      if (d.k === 'new') {
        if (dist(ctx.toScreen(d.a), ctx.toScreen(d.b)) < 8) {
          ctx.controller.cancelPreview();
          publish();
          return;
        }
        lines.push([d.a, d.b]);
        selected = lines.length - 1;
        void commit(o, lines, 'canvasK1.cmd_angleLine');
      } else {
        if (lines[d.index]) lines[d.index][d.end] = d.b;
        void commit(o, lines, 'canvasK1.cmd_angleLineMove');
      }
      publish();
    },
    key(e) {
      if (e.key === 'Escape') {
        ctx.controller.setTool('select');
        return true;
      }
      if ((e.key === 'Delete' || e.key === 'Backspace') && target() && selected !== null) {
        removeSelected();
        return true;
      }
      return false;
    },
    menu: () => [{ id: 'angleLines.delete', label: 'decor.tool.deleteLine', shortcut: 'delete', enabled: !!target() && selected !== null, run: removeSelected }],
    cancel() {
      if (drag?.moved) ctx.controller.cancelPreview();
      drag = null;
      publish();
    },
    dispose() {
      unsub?.();
      unsub = null;
      ctx.store.setState({ toolPreview: null });
    },
  };
}
