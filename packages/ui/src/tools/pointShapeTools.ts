// Closed shape (K) and open shape (J): point-by-point digitizing, made for tracing over the
// reference image.
//   Click = corner point, right click / Alt+click (or the "Next point: Curve" chip) = curve point.
//   Press and drag while placing = pull that point's curve handle (pen-like, overrides the
//   automatic tangent; Shift = 15° steps). Drag an already placed point to move it.
//   Shift constrains the next point to 0/45/90°. Backspace removes the last point, Ctrl+Z / Ctrl+Y
//   undo / redo point edits inside the tool, Esc cancels.
//   closed: click the first point (magnetic) or Enter closes; then H draws a hole inside it, Enter
//           finishes, a click starts the next shape.
//   open:   Enter or double-click finishes.
//   line / satin line (L / S): like open, plus a click on the first point (3+ points)
//           closes it (line → closed shape, satin → `centre_line` border loop). Alt = no snapping
//           only (a corner, as these tools always did; right click or the chip make curves), and
//           no snapping to tracing-image edges, so corner-only lines come out as before.
// Keyboard: arrow keys move a point cursor (Shift = 10 mm); Enter drops a point there (Alt+Enter
// a curve point); Enter again without moving finishes.
//
// While drawing, the overlay shows a clean tracing line (tools/traceOverlay.tsx): the placed
// points (true arcs, tools/arcs.ts; directions freeze as in tools/spline.ts) plus a rubber band to the pointer
// that is exactly what a click there makes. Points snap to tracing-image edges (tools/edgeSnap.ts;
// Alt or Ctrl = free). Stitches are previewed per the "Stitch preview while drawing" option:
// off, when the pointer is on the first point ready to close (default), or always (debounced).
// Nothing calls the engine on pointer moves otherwise.

import { defaultSatin, newId, newObject, type KObject, type Path, type PathNode, type Point, type StitchKind } from '@kasnak/engine-api';
import { cmdLabel } from '../app/labels';
import { dist } from '../lib/geometry';
import { nextName } from '../lib/objects';
import { screenToWorld } from '../lib/view';
import { createAutoScroller } from './autoScroll';
import { EDGE_SNAP_PX, snapWorldToEdge } from './edgeSnap';
import { movePoint, placePoint, removeLastPoint, setHandle, snapHandleAngle, tensionFor, traceNodes, type TracePoint } from './spline';
import { loadTracePrefs } from './tracePrefs';
// ui-canvas (K1): magnetic snapping (CV-06) and continuing a line (IN-13)
import { isWeakSnap, showSnapHint, snapPoint } from './snap';
import { commitContinued, hitContinueEnd, joinContinued, type ContinueBase } from './continuePath';
import type { PathNode as KPathNode } from '@kasnak/engine-api';
import type { TracePreview, TraceSnapKind } from './traceModel';
import type { CanvasPointer, Tool, ToolContext } from './types';
import { reach } from '../lib/fingers';

/** Magnetic close radius around the first point (screen px). */
export const CLOSE_PX = 10;
/** Pressing this close to a placed point grabs it. */
const NODE_HIT_PX = 6;
const DRAG_PX = 3;
/** "Always" stitch preview: wait this long after the last change. */
export const PREVIEW_DEBOUNCE_MS = 120;

type Press =
  /** A point placed by this press; dragging with the left button pulls its handle (`pulls`). */
  | { kind: 'new'; index: number; start: Point; dragging: boolean; pulls: boolean }
  /** Pressed on a placed point (or the close magnet): a drag moves it, a click closes / places. */
  | { kind: 'node'; index: number; start: Point; dragged: boolean; moved: boolean; close: boolean; onNode: boolean };

interface Mods {
  shift: boolean;
  alt: boolean;
  mod: boolean;
  buttons: number;
}

export type PointShapeToolId = 'closedShape' | 'openShape' | 'line' | 'satin';

export function createPointShapeTool(ctx: ToolContext, id: PointShapeToolId): Tool {
  const closed = id === 'closedShape';
  /** Line / satin line: open, but a click on the first point closes it. */
  const polyline = id === 'line' || id === 'satin';
  const minPoints = closed ? 3 : 2;
  let points: TracePoint[] = [];
  /** The pending point (pointer after snapping / constraining). */
  let cursor: Point | null = null;
  let raw: Point | null = null;
  let snap: TraceSnapKind | null = null;
  let lastScreen: Point | null = null;
  let mods: Mods = { shift: false, alt: false, mod: false, buttons: 0 };
  let press: Press | null = null;
  let undoStack: TracePoint[][] = [];
  let redoStack: TracePoint[][] = [];
  /** Keyboard point cursor moved since the last drop (Enter drops instead of finishing). */
  let keyMoved = false;
  let previewId = newId();
  /** Closed tool: a shape was just closed — H adds a hole, Enter finishes. */
  let justClosed: string | null = null;
  /** What the stitch preview shows: the close result, the live shape, or nothing. */
  let previewShown: 'close' | 'live' | null = null;
  let previewTimer: ReturnType<typeof setTimeout> | null = null;
  let unsub: (() => void) | null = null;
  /** IN-13: continuing the selected open line from this end. */
  let base: ContinueBase | null = null;

  const prefs = () => ctx.state().tracePrefs;
  const tension = () => tensionFor(prefs().smoothness);

  const thread = () => {
    const s = ctx.state();
    return Math.min(s.activeThread, Math.max(0, (s.design?.palette.length ?? 1) - 1));
  };

  const pathOf = (pts: TracePoint[], isClosed: boolean): Path => ({
    subpaths: [{ closed: isClosed, nodes: traceNodes(pts, { closed: isClosed, tension: tension() }) }],
  });

  // A satin line that comes back to its start is a border loop: a closed path sewn along its
  // centre line (`centre_line`), not auto columns filling the shape.
  const stitchFor = (isClosed: boolean): StitchKind =>
    id === 'satin' ? { type: 'satin', ...defaultSatin(), centre_line: isClosed } : ctx.controller.newStitch(polyline ? isClosed : closed);

  const buildObject = (pts: TracePoint[], name: string, isClosed = closed): KObject =>
    newObject({ type: 'path', path: pathOf(pts, isClosed) }, stitchFor(isClosed), thread(), name);

  /** Kind of a plain placement: the chip's choice (or curve with right click / Alt). */
  const nextCurve = (force = false) => force || ctx.state().nextPointKind === 'curve';
  /** Alt+click makes a curve point (line / satin line: Alt only places freely, as before). */
  const altCurve = !polyline;
  const closable = () => (closed || polyline) && !base && points.length >= 3;
  const inMagnet = (screen: Point) => closable() && dist(ctx.toScreen(points[0].p), screen) <= reach(CLOSE_PX);

  const hitNode = (screen: Point): number => {
    let best = -1;
    let bd = reach(NODE_HIT_PX);
    points.forEach((pt, i) => {
      const d = dist(ctx.toScreen(pt.p), screen);
      if (d <= bd) {
        bd = d;
        best = i;
      }
    });
    return best;
  };

  /** Re-run the last pointer move (edge map ready, view changed, options changed). */
  const refresh = () => {
    if (!lastScreen) return publish();
    const s = ctx.state();
    move({ world: screenToWorld(s.view, s.viewport, lastScreen), screen: lastScreen, button: -1, buttons: mods.buttons, shift: mods.shift, alt: mods.alt, mod: mods.mod });
  };

  /** Edge snapping unless Alt / Ctrl (free placement). */
  /**
   * Free placement: other objects' points, centres / edges and guides (CV-06) win; then the
   * tracing image's edges; then the grid. Alt or Ctrl = no snapping at all.
   */
  const freePosition = (world: Point, m: Mods, dragged = -1): { p: Point; snap: TraceSnapKind | null } => {
    if (!m.alt && !m.mod) {
      // smart guides: rays from the last point while placing a new one
      const from = dragged < 0 ? points[points.length - 1]?.p : undefined;
      const sn = snapPoint(ctx, world, { extraPoints: points.filter((_, i) => i !== dragged).map((pt) => pt.p), from });
      if (sn.hint && !isWeakSnap(sn.hint)) {
        showSnapHint(ctx, sn.hint);
        return { p: sn.p, snap: null };
      }
      const e = polyline ? null : snapWorldToEdge(ctx, world, EDGE_SNAP_PX, refresh);
      if (e) {
        showSnapHint(ctx, null);
        return { p: e, snap: 'edge' };
      }
      showSnapHint(ctx, sn.hint);
      return { p: sn.p, snap: null };
    }
    showSnapHint(ctx, null);
    return { p: world, snap: null };
  };

  /** Where a click would put the next point: close magnet > Shift constraint > edge snap > pointer. */
  const effective = (world: Point, screen: Point, m: Mods): { p: Point; snap: TraceSnapKind | null } => {
    if (inMagnet(screen)) {
      showSnapHint(ctx, null);
      return { p: { ...points[0].p }, snap: 'close' };
    }
    const last = points[points.length - 1];
    if (m.shift && last) {
      const sn = snapPoint(ctx, world, { bypass: m.alt || m.mod, from: last.p, shift: true, extraPoints: points.map((pt) => pt.p) });
      showSnapHint(ctx, sn.hint);
      return { p: sn.p, snap: null };
    }
    return freePosition(world, m);
  };

  // ----- overlay + stitch preview -------------------------------------------------------------

  const setPreview = (p: TracePreview | null) => {
    if (p === null && ctx.state().toolPreview === null) return;
    ctx.store.setState({ toolPreview: p });
  };

  /** The pointer is on the first point: the shape shows (and a click makes) its closed form. */
  const closingNow = () => snap === 'close' && closable() && (!press || (press.kind === 'node' && press.close && !press.dragged));

  /** The pending point as a click would place it now (null while pressing or on the last point). */
  const pendingPoint = (): TracePoint | null => {
    const last = points[points.length - 1];
    if (!cursor || !last || press || snap === 'close') return null;
    if (dist(cursor, last.p) < 1e-9) return null;
    return { p: cursor, curve: nextCurve(altCurve && mods.alt) };
  };

  const publish = () => {
    if (!points.length) {
      // Before the first point: just the snap target / keyboard cursor.
      setPreview(
        cursor && (snap || keyMoved)
          ? { kind: 'trace', path: { subpaths: [] }, closed: false, pending: null, points: [], handles: [], cursor, raw: snap === 'edge' ? raw : null, snap, closingHint: false, readout: null, active: null }
          : null,
      );
      updateStitchPreview();
      return;
    }
    const t = tension();
    const closing = closingNow();
    const pend = pendingPoint();
    let nodes: PathNode[];
    let pending: Path | null = null;
    if (closing) nodes = traceNodes(points, { closed: true, tension: t });
    else if (pend) {
      const all = traceNodes([...points, pend], { closed: false, tension: t });
      nodes = all.slice(0, -1);
      pending = { subpaths: [{ closed: false, nodes: all.slice(-2) }] };
    } else nodes = traceNodes(points, { closed: false, tension: t });
    const last = points[points.length - 1];
    const handles: [Point, Point][] = [];
    for (const pt of points)
      if (pt.handle) {
        handles.push([pt.p, pt.handle]);
        handles.push([pt.p, { x: 2 * pt.p.x - pt.handle.x, y: 2 * pt.p.y - pt.handle.y }]);
      }
    let readout: TracePreview['readout'] = null;
    // Counter-clockwise from +x (as the measure tool), in (-180, 180].
    const angleOf = (a: Point, b: Point) => {
      const deg = (Math.atan2(a.y - b.y, b.x - a.x) * 180) / Math.PI;
      return deg <= -180 + 1e-9 ? deg + 360 : deg + 0;
    };
    if (press?.kind === 'new' && press.dragging) {
      const pt = points[press.index];
      if (pt.handle) readout = { length: dist(pt.p, pt.handle), angle: angleOf(pt.p, pt.handle), close: false };
    }
    const dragNode = press?.kind === 'node' && press.moved;
    // The pointer marker shows while hovering, while dragging a placed point and while pressing to close.
    const showPointer = !press || dragNode || closing;
    if (showPointer && !dragNode && cursor) readout = { length: dist(last.p, cursor), angle: angleOf(last.p, cursor), close: closing };
    setPreview({
      kind: 'trace',
      path: { subpaths: [{ closed: closing, nodes: base ? [...base.nodes.slice(0, -1), ...nodes] : nodes }] },
      closed: closing,
      pending,
      points: points.map((pt) => ({ p: pt.p, curve: pt.curve, explicit: !!pt.handle })),
      handles,
      cursor: showPointer ? cursor : null,
      raw: showPointer && snap === 'edge' ? raw : null,
      snap: showPointer ? snap : null,
      closingHint: closed && !closing && !press && points.length >= 2 && !!cursor,
      readout,
      active: dragNode && press ? press.index : null,
    });
    updateStitchPreview();
  };

  const clearTimer = () => {
    if (previewTimer !== null) clearTimeout(previewTimer);
    previewTimer = null;
  };

  const stopStitchPreview = () => {
    clearTimer();
    if (previewShown) ctx.controller.cancelPreview();
    previewShown = null;
  };

  /** The shape the "Always" preview shows: placed points plus the pending one. */
  const liveShape = (): { pts: TracePoint[]; isClosed: boolean } | null => {
    const pend = pendingPoint();
    const pts = pend ? placePoint(points, pend) : points;
    if (pts.length < minPoints) return null;
    return { pts, isClosed: closed && (pts.length >= 3 || snap === 'close') };
  };

  const updateStitchPreview = () => {
    const mode = prefs().stitchPreview;
    const closing = closingNow();
    if (closing && mode !== 'off') {
      clearTimer();
      if (previewShown !== 'close') {
        previewShown = 'close';
        ctx.controller.preview({ type: 'add_object', object: { ...buildObject(points, '', true), id: previewId }, index: null });
      }
      return;
    }
    if (mode !== 'always' || !points.length) {
      if (previewShown) stopStitchPreview();
      return;
    }
    // Always: debounced, nothing per pointer move.
    clearTimer();
    previewTimer = setTimeout(() => {
      previewTimer = null;
      const live = liveShape();
      if (!live) {
        if (previewShown) stopStitchPreview();
        return;
      }
      previewShown = 'live';
      ctx.controller.preview({ type: 'add_object', object: { ...buildObject(live.pts, '', live.isClosed), id: previewId }, index: null });
    }, PREVIEW_DEBOUNCE_MS);
  };

  // ----- editing ---------------------------------------------------------------------------------

  const pushUndo = () => {
    undoStack.push(points);
    if (undoStack.length > 500) undoStack.shift();
    redoStack = [];
  };

  const add = (p: Point, curve: boolean) => {
    justClosed = null;
    pushUndo();
    points = placePoint(points, { p, curve });
    keyMoved = false;
  };

  const resetDrawing = () => {
    base = null;
    showSnapHint(ctx, null);
    points = [];
    cursor = null;
    raw = null;
    snap = null;
    press = null;
    keyMoved = false;
    undoStack = [];
    redoStack = [];
    previewId = newId();
    clearTimer();
    previewShown = null;
    scroller.stop();
  };

  const reset = () => {
    const had = points.length > 0 || previewShown !== null;
    clearTimer();
    if (had) ctx.controller.cancelPreview();
    resetDrawing();
    setPreview(null);
  };

  const finish = async (isClosed = closed) => {
    if (points.length < minPoints) return;
    const pts = points;
    const b = base;
    resetDrawing();
    if (b) {
      // IN-13: the continued line goes back into its object (one undo step)
      lastScreen = null;
      setPreview(null);
      const nodes: KPathNode[] = traceNodes(pts, { closed: false, tension: tension() });
      const ok = await commitContinued(ctx, b, joinContinued(b, nodes));
      if (ok) ctx.controller.setTool('select');
      return;
    }
    lastScreen = null;
    setPreview(null);
    const s = ctx.state();
    const nameKey = id === 'satin' ? 'shapes.satin' : !isClosed ? 'shapes.line' : polyline ? 'shapes.polygonShape' : 'shapes.shape';
    const obj = buildObject(pts, nextName(s.design, ctx.t(nameKey)), isClosed);
    const ok = await ctx.controller.addObjects([obj], cmdLabel('cmd.add', { name: obj.name }));
    if (!ok) return;
    if (closed) {
      // Stay in the tool: H draws a hole into the new shape, Enter finishes, a click starts the next one.
      justClosed = obj.id;
      setPreview(null);
    } else ctx.controller.setTool('select');
  };

  const keyboardCursor = (): Point => {
    const s = ctx.state();
    return cursor ?? ctx.controller.pointerWorld ?? { x: s.view.centerX, y: s.view.centerY };
  };

  const scroller = createAutoScroller(ctx, () => points.length > 0 || press !== null);

  // ----- pointer ---------------------------------------------------------------------------------

  const setMods = (e: CanvasPointer) => {
    mods = { shift: e.shift, alt: e.alt, mod: e.mod, buttons: e.buttons };
    lastScreen = e.screen;
    raw = e.world;
  };

  const endPress = (e: CanvasPointer) => {
    const pr = press;
    press = null;
    if (!pr || pr.kind === 'new' || pr.dragged) return;
    if (pr.close) {
      void finish(true);
      return;
    }
    // A click on a placed point: the last one is a double click's second press (ignored);
    // any other one places a new point there, as a click anywhere would.
    if (pr.index === points.length - 1) return;
    const r = effective(e.world, e.screen, mods);
    add(r.p, nextCurve(e.button === 2 || (altCurve && e.alt)));
  };

  function down(e: CanvasPointer) {
    if (e.button !== 0 && e.button !== 2) return;
    if (press) endPress(e); // a press without release (synthetic events)
    setMods(e);
    keyMoved = false;
    const hit = hitNode(e.screen);
    if (inMagnet(e.screen)) {
      press = { kind: 'node', index: 0, start: e.screen, dragged: false, moved: false, close: true, onNode: hit === 0 };
      publish();
      return;
    }
    if (hit >= 0) {
      press = { kind: 'node', index: hit, start: e.screen, dragged: false, moved: false, close: false, onNode: true };
      publish();
      return;
    }
    if (!closed && !points.length && e.button === 0) {
      const b = hitContinueEnd(ctx, e.screen);
      if (b) {
        // continue the selected open line from this end (its end point becomes the first point)
        const end = b.nodes[b.nodes.length - 1];
        // line / satin line: a corner where the new part starts (as these tools always did)
        const smooth = !polyline && end.kind !== 'corner';
        const handle = smooth && end.h_in ? { x: 2 * end.p.x - end.h_in.x, y: 2 * end.p.y - end.h_in.y } : undefined;
        justClosed = null;
        base = b;
        points = [{ p: { ...end.p }, curve: smooth, handle }];
        cursor = { ...end.p };
        publish();
        return;
      }
    }
    const r = effective(e.world, e.screen, mods);
    add(r.p, nextCurve(e.button === 2 || (altCurve && e.alt)));
    press = { kind: 'new', index: points.length - 1, start: e.screen, dragging: false, pulls: e.button === 0 };
    cursor = r.p;
    snap = r.snap;
    publish();
  }

  function move(e: CanvasPointer) {
    setMods(e);
    keyMoved = false;
    scroller.update(e.screen, !!press && e.buttons !== 0);
    if (press?.kind === 'new') {
      if (press.pulls && !press.dragging && dist(e.screen, press.start) > reach(DRAG_PX)) press.dragging = true;
      if (press.dragging) {
        const p = points[press.index].p;
        points = setHandle(points, press.index, e.shift ? snapHandleAngle(p, e.world) : e.world);
        snap = null;
      }
      publish();
      return;
    }
    if (press?.kind === 'node') {
      if (!press.dragged && dist(e.screen, press.start) > reach(DRAG_PX)) press.dragged = true;
      if (press.dragged && press.onNode) {
        if (!press.moved) {
          press.moved = true;
          pushUndo();
        }
        const r = freePosition(e.world, mods, press.index);
        points = movePoint(points, press.index, r.p);
        cursor = r.p;
        snap = r.snap;
      }
      publish();
      return;
    }
    const r = effective(e.world, e.screen, mods);
    cursor = r.p;
    snap = r.snap;
    publish();
  }

  function up(e: CanvasPointer) {
    if (!press) return;
    setMods(e);
    endPress(e);
    if (!points.length) return; // closed (finish) or nothing
    const r = effective(e.world, e.screen, mods);
    cursor = r.p;
    snap = r.snap;
    publish();
  }

  // ----- keyboard ----------------------------------------------------------------------------------

  const restore = (pts: TracePoint[]) => {
    points = pts;
    press = null;
    if (!points.length) {
      stopStitchPreview();
      cursor = null;
      setPreview(null);
      return;
    }
    refresh();
  };

  function key(e: KeyboardEvent): boolean {
    const mod = e.ctrlKey || e.metaKey;
    const k = e.key.toLowerCase();
    // In-tool undo / redo of point edits (the document undo when nothing is being drawn).
    if (mod && !e.altKey && k === 'z' && !e.shiftKey) {
      if (!undoStack.length) return false;
      redoStack.push(points);
      restore(undoStack.pop()!);
      return true;
    }
    if (mod && !e.altKey && ((k === 'z' && e.shiftKey) || k === 'y')) {
      if (!redoStack.length) return false;
      undoStack.push(points);
      restore(redoStack.pop()!);
      return true;
    }
    if (e.key === 'Escape') {
      if (points.length || press) {
        reset();
        return true;
      }
      // Nothing drawn: drop the snap marker; the app then leaves the tool.
      cursor = null;
      setPreview(null);
      return false;
    }
    // A key while the button is still down ends that press (its point stays).
    if (press && (e.key === 'Enter' || e.key === 'Backspace')) press = null;
    // Keys typed on a focused button / panel control are not for the canvas.
    const target = e.target as HTMLElement | null;
    const onCanvas = !target || target === document.body || !!target.closest?.('.k-canvas');
    if (!onCanvas) return false;
    if (justClosed && k === 'h' && !mod && !e.altKey) {
      ctx.controller.select([justClosed]);
      justClosed = null;
      ctx.controller.setTool('hole');
      return true;
    }
    const arrows: Record<string, [number, number]> = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] };
    const dir = arrows[e.key];
    if (dir && !mod && !e.altKey) {
      const step = e.shiftKey ? 10 : 1;
      const c = keyboardCursor();
      cursor = { x: c.x + dir[0] * step, y: c.y + dir[1] * step };
      snap = null;
      keyMoved = true;
      lastScreen = null;
      publish();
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
        const p = keyboardCursor();
        const last = points[points.length - 1];
        if (last && dist(ctx.toScreen(last.p), ctx.toScreen(p)) < 1) return true;
        add(p, e.altKey || nextCurve());
        cursor = p;
        publish();
        return true;
      }
      void finish();
      return true;
    }
    if (e.key === 'Backspace' && points.length && !press) {
      pushUndo();
      points = removeLastPoint(points);
      if (!points.length) {
        stopStitchPreview();
        setPreview(null);
        return true;
      }
      refresh();
      return true;
    }
    return false;
  }

  return {
    id,
    cursor: 'crosshair',
    hint: () => (justClosed ? 'hints.closedShapeDone' : `hints.${id}`),
    down,
    move,
    up,
    doubleClick() {
      if (!closed) void finish();
    },
    key,
    activate() {
      loadTracePrefs(ctx.controller);
      // Zoom / pan (wheel, space-drag, middle-drag, auto-scroll) keeps the shape; the rubber band
      // follows the pointer's new world position.
      unsub = ctx.store.subscribe((s, prev) => {
        if (s.view !== prev.view || s.viewport !== prev.viewport) {
          if (lastScreen && (points.length || press || snap)) refresh();
        } else if (s.tracePrefs !== prev.tracePrefs || s.nextPointKind !== prev.nextPointKind || s.design?.backdrop !== prev.design?.backdrop) {
          if (points.length || cursor) refresh();
        }
      });
    },
    cancel() {
      justClosed = null;
      reset();
    },
    dispose() {
      unsub?.();
      unsub = null;
      scroller.stop();
      clearTimer();
    },
  };
}
