// Closed shape (K) and open shape (J): fast point-by-point digitizing, made for tracing over the
// reference image. Left click = corner point, right click (or Alt+click, or the "Next point:
// curve" chip) = curve point. Curve points get smooth handles from their neighbours, corners stay
// sharp. Shift constrains to 0/45/90°. Backspace removes the last point, Esc cancels.
//   closed: click the first point (or Enter) closes; then H draws a hole inside, Enter finishes.
//   open:   Enter or double-click finishes.
// Keyboard: arrow keys move a point cursor (Shift = 10 mm); Enter drops a point there (Alt+Enter
// a curve point); Enter again without moving finishes.
// While placing, the path and the stitches it will get are previewed (controller.preview).

import { newId, newObject, type KObject, type Point } from '@kasnak/engine-api';
import { cmdLabel } from '../app/labels';
import { constrain45, dist } from '../lib/geometry';
import { nextName } from '../lib/objects';
import { pointsToPath, type ShapePoint } from '../lib/pointPath';
import type { CanvasPointer, Tool, ToolContext } from './types';

const CLOSE_PX = 9;
const DUPLICATE_PX = 4;

export function createPointShapeTool(ctx: ToolContext, closed: boolean): Tool {
  const id = closed ? 'closedShape' : 'openShape';
  let points: ShapePoint[] = [];
  let cursor: Point | null = null;
  /** Keyboard point cursor moved since the last drop (Enter drops instead of finishing). */
  let keyMoved = false;
  let previewId = newId();
  /** Closed tool: a shape was just closed — H adds a hole, Enter finishes. */
  let justClosed: string | null = null;

  const minPoints = closed ? 3 : 2;

  const thread = () => {
    const s = ctx.state();
    return Math.min(s.activeThread, Math.max(0, (s.design?.palette.length ?? 1) - 1));
  };

  const buildObject = (pts: ShapePoint[], name: string): KObject =>
    newObject({ type: 'path', path: pointsToPath(pts, closed) }, ctx.controller.newStitch(closed), thread(), name);

  const update = () => {
    if (!points.length) {
      ctx.store.setState({ toolPreview: null });
      return;
    }
    // The cursor is shown as a (pending) next point of the path.
    const withCursor = cursor ? [...points, { p: cursor, curve: nextCurve(false) }] : points;
    const path = pointsToPath(withCursor, closed && withCursor.length >= 3);
    ctx.store.setState({
      toolPreview: {
        kind: 'path',
        path,
        closed: closed && withCursor.length >= 3,
        nodes: points.map((pt) => pt.p),
        curveNodes: points.map((pt) => pt.curve),
        cursor: cursor ?? undefined,
      },
    });
    // Live stitches of the shape as it would be now (throttled by the controller).
    if (withCursor.length >= minPoints) {
      const obj = { ...buildObject(withCursor, ''), id: previewId };
      ctx.controller.preview({ type: 'add_object', object: obj, index: null });
    }
  };

  const reset = () => {
    if (points.length) ctx.controller.cancelPreview();
    points = [];
    cursor = null;
    keyMoved = false;
    previewId = newId();
    ctx.store.setState({ toolPreview: null });
  };

  /** Kind of a plain placement: the chip's choice (or curve with right click / Alt). */
  const nextCurve = (forceCurve: boolean) => forceCurve || ctx.state().nextPointKind === 'curve';

  const place = (p: Point, curve: boolean, shift: boolean) => {
    justClosed = null;
    const last = points[points.length - 1];
    const q = shift && last ? constrain45(last.p, p) : p;
    if (last && dist(ctx.toScreen(last.p), ctx.toScreen(q)) < DUPLICATE_PX) return; // a double click's second press
    points.push({ p: q, curve });
    keyMoved = false;
    update();
  };

  const finish = async () => {
    if (points.length < minPoints) return;
    const pts = points;
    points = [];
    cursor = null;
    previewId = newId();
    ctx.store.setState({ toolPreview: null });
    const s = ctx.state();
    const obj = buildObject(pts, nextName(s.design, ctx.t(closed ? 'shapes.shape' : 'shapes.line')));
    const ok = await ctx.controller.addObjects([obj], cmdLabel('cmd.add', { name: obj.name }));
    if (!ok) return;
    if (closed) {
      // Stay in the tool: H draws a hole into the new shape, Enter finishes, a click starts the next one.
      justClosed = obj.id;
      ctx.store.setState({ toolPreview: null });
    } else ctx.controller.setTool('select');
  };

  const keyboardCursor = (): Point => {
    const s = ctx.state();
    return cursor ?? ctx.controller.pointerWorld ?? { x: s.view.centerX, y: s.view.centerY };
  };

  return {
    id,
    cursor: 'crosshair',
    hint: () => (justClosed ? 'hints.closedShapeDone' : closed ? 'hints.closedShape' : 'hints.openShape'),
    down(e: CanvasPointer) {
      if (e.button !== 0 && e.button !== 2) return;
      const curve = e.button === 2 || e.alt || nextCurve(false);
      // Closed tool: a click on the first point closes the shape.
      if (closed && points.length >= minPoints && dist(ctx.toScreen(points[0].p), e.screen) <= CLOSE_PX) {
        void finish();
        return;
      }
      place(e.world, curve, e.shift);
    },
    move(e: CanvasPointer) {
      if (!points.length) return;
      const last = points[points.length - 1];
      cursor = e.shift ? constrain45(last.p, e.world) : e.world;
      keyMoved = false;
      update();
    },
    doubleClick() {
      if (!closed) void finish();
    },
    key(e: KeyboardEvent) {
      // Keys typed on a focused button / panel control are not for the canvas.
      const target = e.target as HTMLElement | null;
      const onCanvas = !target || target === document.body || !!target.closest?.('.k-canvas');
      if (!onCanvas) return false;
      if (justClosed && (e.key === 'h' || e.key === 'H') && !e.ctrlKey && !e.metaKey && !e.altKey) {
        ctx.controller.select([justClosed]);
        justClosed = null;
        ctx.controller.setTool('hole');
        return true;
      }
      const arrows: Record<string, [number, number]> = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] };
      const dir = arrows[e.key];
      if (dir && !e.ctrlKey && !e.metaKey && !e.altKey) {
        const step = e.shiftKey ? 10 : 1;
        const c = keyboardCursor();
        cursor = { x: c.x + dir[0] * step, y: c.y + dir[1] * step };
        keyMoved = true;
        if (points.length) update();
        else ctx.store.setState({ toolPreview: { kind: 'path', path: { subpaths: [] }, closed: false, nodes: [], cursor } });
        return true;
      }
      if (e.key === 'Enter') {
        if (justClosed) {
          justClosed = null;
          ctx.controller.setTool('select');
          return true;
        }
        // Keyboard: drop a point at the moved cursor (or the first point at the cursor / centre).
        if (keyMoved || points.length === 0) {
          place(keyboardCursor(), e.altKey || nextCurve(false), false);
          return true;
        }
        void finish();
        return true;
      }
      if (e.key === 'Backspace' && points.length) {
        points.pop();
        if (points.length < minPoints) ctx.controller.cancelPreview();
        update();
        return true;
      }
      return false;
    },
    cancel() {
      justClosed = null;
      reset();
    },
  };
}
