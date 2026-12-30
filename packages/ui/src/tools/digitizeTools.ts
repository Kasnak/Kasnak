// Digitizing tools (tool parity wave T1):
//   column   – satin column from two rails: clicks alternate left / right edge (right click = curve
//              point on that rail, drag = pull a curve handle)
//   hole     – draw holes into the selected closed shape (or an outline first, then holes)
//   manual   – place needle points one by one (manual stitches)
//   applique – draw a closed shape that becomes an appliqué object

import {
  defaultStitch,
  newId,
  newObject,
  type KObject,
  type Path,
  type PathNode,
  type Point,
  type Shape,
} from '@kasnak/engine-api';
import { cmdLabel } from '../app/labels';
import { transformPath } from '../lib/bezier';
import { constrain45, dist, IDENTITY_AFFINE, invert, rectContainsPoint } from '../lib/geometry';
import { canAddHole, nextName } from '../lib/objects';
import { currentMachine } from '../store/store';
import type { CanvasPointer, Tool, ToolContext } from './types';
import { showSnapHint, snapPoint } from './snap';
import { tensionFor, traceNodes, type TracePoint } from './spline';
import { loadTracePrefs } from './tracePrefs';
import { reach } from '../lib/fingers';

/** IN-12: triple stitches — every stitch a→b is sewn a→b→a→b. */
export function tripleStitches(points: Point[]): Point[] {
  if (points.length < 2) return points.slice();
  const out: Point[] = [points[0]];
  for (let i = 1; i < points.length; i++) out.push(points[i], points[i - 1], points[i]);
  return out;
}

const CLOSE_PX = 9;

function activeThread(ctx: ToolContext): number {
  const s = ctx.state();
  return Math.min(s.activeThread, Math.max(0, (s.design?.palette.length ?? 1) - 1));
}

/**
 * Places Bezier nodes like the pen: a click makes a corner, a press-and-drag pulls symmetric
 * handles for a smooth curve.
 */
class NodePlacer {
  nodes: PathNode[] = [];
  dragging = false;
  constructor(private ctx: ToolContext) {}
  down(p: Point): void {
    this.nodes.push({ p, kind: 'corner' });
    this.dragging = true;
  }
  drag(e: CanvasPointer): void {
    const n = this.nodes[this.nodes.length - 1];
    if (!n) return;
    if (dist(this.ctx.toScreen(n.p), e.screen) > 3) {
      n.h_out = e.world;
      n.h_in = { x: 2 * n.p.x - e.world.x, y: 2 * n.p.y - e.world.y };
      n.kind = 'symmetric';
    } else {
      delete n.h_out;
      delete n.h_in;
      n.kind = 'corner';
    }
  }
  /** Drop the node a double click's second press added on top of the previous one. */
  dropDoubleClickDuplicate(): void {
    const n = this.nodes.length;
    if (n >= 2 && dist(this.ctx.toScreen(this.nodes[n - 1].p), this.ctx.toScreen(this.nodes[n - 2].p)) < 4) this.nodes.pop();
  }
  handles(): [Point, Point][] {
    const out: [Point, Point][] = [];
    for (const n of this.nodes) {
      if (n.h_in) out.push([n.p, n.h_in]);
      if (n.h_out) out.push([n.p, n.h_out]);
    }
    return out;
  }
  reset(): void {
    this.nodes = [];
    this.dragging = false;
  }
}

const copyNodes = (nodes: PathNode[]): PathNode[] => nodes.map((n) => structuredClone(n));

// ----- satin column from two rails -------------------------------------------------------------

/** Build a column shape from clicks that alternate between the two rails (A, B, A, B, …). */
export function columnFromClicks(nodes: PathNode[]): Extract<Shape, { type: 'column' }> | null {
  const pairs = Math.floor(nodes.length / 2);
  if (pairs < 2) return null;
  const a: PathNode[] = [];
  const b: PathNode[] = [];
  for (let i = 0; i < pairs; i++) {
    a.push(structuredClone(nodes[2 * i]));
    b.push(structuredClone(nodes[2 * i + 1]));
  }
  return {
    type: 'column',
    rail_a: { subpaths: [{ closed: false, nodes: a }] },
    rail_b: { subpaths: [{ closed: false, nodes: b }] },
    // Each left/right click pair is a rung, so the stitch direction follows the user's pairs.
    rungs: a.map((n, i) => [{ ...n.p }, { ...b[i].p }] as [Point, Point]),
  };
}

export function createColumnTool(ctx: ToolContext): Tool {
  /** The clicks, alternating rail A / rail B; a curve point's handles follow the spline.ts rule along its own rail. */
  let pts: TracePoint[] = [];
  let dragging = false;
  let cursor: Point | null = null;
  let previewId = newId();

  /** The clicks as Bézier nodes (A, B, A, B, …). */
  const placed = (): PathNode[] => {
    const o = { closed: false, tension: tensionFor(ctx.state().tracePrefs.smoothness) };
    const rails = [0, 1].map((r) => traceNodes(pts.filter((_, i) => i % 2 === r), o));
    return pts.map((_, i) => rails[i % 2][i >> 1]);
  };
  const handles = (nodes: PathNode[]): [Point, Point][] =>
    pts.flatMap((pt, i) => (pt.handle ? ([[nodes[i].p, nodes[i].h_in!], [nodes[i].p, nodes[i].h_out!]] as [Point, Point][]) : []));

  const columnObject = (shape: Extract<Shape, { type: 'column' }>, name: string): KObject => {
    const obj = newObject(shape, defaultStitch('satin'), activeThread(ctx), name);
    return obj;
  };

  const update = () => {
    const nodes = placed();
    if (nodes.length === 0) {
      ctx.store.setState({ toolPreview: null });
      return;
    }
    const a = nodes.filter((_, i) => i % 2 === 0);
    const b = nodes.filter((_, i) => i % 2 === 1);
    const subpaths = [a, b].filter((r) => r.length).map((r) => ({ closed: false, nodes: copyNodes(r) }));
    const rungs: [Point, Point][] = [];
    for (let i = 0; i + 1 < nodes.length; i += 2) rungs.push([nodes[i].p, nodes[i + 1].p]);
    ctx.store.setState({
      toolPreview: {
        kind: 'path',
        path: { subpaths },
        closed: false,
        nodes: nodes.map((n) => n.p),
        nodeRails: nodes.map((_, i) => (i % 2) as 0 | 1),
        handles: handles(nodes),
        rungs,
        cursor: cursor ?? undefined,
      },
    });
    // Live stitches of the column so far (not committed).
    const shape = columnFromClicks(nodes);
    if (shape && !dragging) {
      const obj = { ...columnObject(shape, ''), id: previewId };
      ctx.controller.preview({ type: 'add_object', object: obj, index: null });
    }
  };

  const reset = () => {
    pts = [];
    dragging = false;
    cursor = null;
    previewId = newId();
    ctx.store.setState({ toolPreview: null });
  };

  const finish = () => {
    const shape = columnFromClicks(placed());
    reset();
    if (!shape) {
      ctx.controller.cancelPreview();
      return;
    }
    const s = ctx.state();
    const obj = columnObject(shape, nextName(s.design, ctx.t('shapes.column')));
    void ctx.controller.addObjects([obj], cmdLabel('cmd.add', { name: obj.name })).then((ok) => ok && ctx.controller.setTool('select'));
  };

  return {
    id: 'column',
    cursor: 'crosshair',
    hint: () => (pts.length % 2 === 0 ? 'hints.columnA' : 'hints.columnB'),
    activate: () => loadTracePrefs(ctx.controller),
    down(e) {
      if (e.button !== 0 && e.button !== 2) return;
      // A second press on the same spot (the double click that finishes) adds nothing.
      const last = pts[pts.length - 1];
      if (last && dist(ctx.toScreen(last.p), e.screen) < 4) return;
      pts.push({ p: e.world, curve: e.button === 2 });
      // a right click is always a plain curve point: only the left button pulls handles
      dragging = e.button === 0;
      cursor = null;
      update();
    },
    move(e) {
      if (dragging) {
        // pull a symmetric handle (back within 3 px: none)
        const i = pts.length - 1;
        pts[i] = { ...pts[i], handle: dist(ctx.toScreen(pts[i].p), e.screen) > 3 ? e.world : undefined };
      } else cursor = e.world;
      update();
    },
    up() {
      dragging = false;
      update();
    },
    doubleClick() {
      finish();
    },
    key(e) {
      if (e.key === 'Enter') {
        finish();
        return true;
      }
      if (e.key === 'Backspace' && pts.length) {
        pts.pop();
        if (pts.length < 4) ctx.controller.cancelPreview();
        update();
        return true;
      }
      return false;
    },
    cancel() {
      if (pts.length) ctx.controller.cancelPreview();
      reset();
    },
  };
}

// ----- closed shapes: holes and appliqué -------------------------------------------------------

/** The selected object holes can be added to: one unlocked closed path. */
export function holeTarget(ctx: ToolContext): KObject | null {
  const s = ctx.state();
  if (s.selection.length !== 1 || !s.design) return null;
  const o = s.design.objects.find((x) => x.id === s.selection[0]);
  return o && canAddHole(o) ? o : null;
}

/**
 * Shared state machine for drawing one closed shape: click = corner, drag = curve, click the
 * first node (or Enter with ≥ 3 nodes) closes; Backspace removes the last node.
 */
function closedShapeTool(
  ctx: ToolContext,
  id: 'hole' | 'applique',
  hint: () => string,
  onClosed: (path: Path) => void,
): Tool {
  const placer = new NodePlacer(ctx);
  let cursor: Point | null = null;
  const update = () => {
    const nodes = placer.nodes;
    if (!nodes.length) {
      ctx.store.setState({ toolPreview: null });
      return;
    }
    const list = cursor && !placer.dragging ? [...copyNodes(nodes), { p: cursor, kind: 'corner' as const }] : copyNodes(nodes);
    ctx.store.setState({
      toolPreview: { kind: 'path', path: { subpaths: [{ closed: false, nodes: list }] }, closed: false, nodes: nodes.map((n) => n.p), handles: placer.handles() },
    });
  };
  const close = () => {
    const nodes = copyNodes(placer.nodes);
    placer.reset();
    cursor = null;
    ctx.store.setState({ toolPreview: null });
    if (nodes.length < 3 && !nodes.some((n) => n.h_in || n.h_out)) return;
    if (nodes.length < 2) return;
    onClosed({ subpaths: [{ closed: true, nodes }] });
  };
  return {
    id,
    cursor: 'crosshair',
    hint,
    down(e) {
      if (e.button !== 0) return;
      if (placer.nodes.length >= 2 && dist(ctx.toScreen(placer.nodes[0].p), e.screen) <= reach(CLOSE_PX)) {
        close();
        return;
      }
      placer.down(e.world);
      update();
    },
    move(e) {
      if (placer.dragging) placer.drag(e);
      else if (placer.nodes.length) cursor = e.shift ? constrain45(placer.nodes[placer.nodes.length - 1].p, e.world) : e.world;
      update();
    },
    up() {
      placer.dragging = false;
    },
    doubleClick() {
      placer.dropDoubleClickDuplicate();
      close();
    },
    key(e) {
      if (e.key === 'Enter') {
        close();
        return true;
      }
      if (e.key === 'Backspace' && placer.nodes.length) {
        placer.nodes.pop();
        update();
        return true;
      }
      return false;
    },
    cancel() {
      placer.reset();
      cursor = null;
      ctx.store.setState({ toolPreview: null });
    },
  };
}

/**
 * Holes: with a closed shape selected, every closed path drawn becomes an extra subpath (a hole,
 * even-odd) of that shape. With nothing suitable selected, the first closed path becomes a new
 * fill object (the outline), which stays selected so the next ones are its holes.
 */
export function createHoleTool(ctx: ToolContext): Tool {
  return closedShapeTool(
    ctx,
    'hole',
    () => (holeTarget(ctx) ? 'hints.hole' : 'hints.holeOutline'),
    (worldPath) => {
      const target = holeTarget(ctx);
      if (!target) {
        const s = ctx.state();
        const obj = newObject({ type: 'path', path: worldPath }, defaultStitch('fill'), activeThread(ctx), nextName(s.design, ctx.t('shapes.shape')));
        void ctx.controller.addObjects([obj], cmdLabel('cmd.add', { name: obj.name }));
        return;
      }
      const bounds = ctx.state().bounds[target.id];
      const pts = worldPath.subpaths[0].nodes.map((n) => n.p);
      if (bounds && !pts.some((p) => rectContainsPoint(bounds, p))) {
        ctx.controller.toast('warning', ctx.t('tools.holeOutside'));
        return;
      }
      // Into the object's own coordinates (its transform is applied when stitching).
      const inv = invert(target.transform ?? IDENTITY_AFFINE) ?? IDENTITY_AFFINE;
      const local = transformPath(worldPath, inv);
      void ctx.controller.updateObjects(
        [target.id],
        (o) => (o.shape.type === 'path' ? { ...o, shape: { type: 'path', path: { subpaths: [...o.shape.path.subpaths, ...local.subpaths] } } } : o),
        cmdLabel('cmd.addHole'),
      );
    },
  );
}

/** Appliqué: the closed shape drawn becomes an appliqué object (placement, tack-down, cover). */
export function createAppliqueTool(ctx: ToolContext): Tool {
  return closedShapeTool(
    ctx,
    'applique',
    () => 'hints.applique',
    (path) => {
      const s = ctx.state();
      const obj = newObject({ type: 'path', path }, defaultStitch('applique'), activeThread(ctx), nextName(s.design, ctx.t('shapes.applique')));
      void ctx.controller.addObjects([obj], cmdLabel('cmd.add', { name: obj.name })).then((ok) => ok && ctx.controller.setTool('select'));
    },
  );
}

// ----- manual stitches -----------------------------------------------------------------------

/** Machine stitch limits used for the manual tool's warnings. */
export function stitchLimits(ctx: ToolContext): { min: number; max: number } {
  const m = currentMachine(ctx.state());
  return { min: m?.min_stitch ?? 0.3, max: m?.max_stitch ?? 7 };
}

export function createManualTool(ctx: ToolContext): Tool {
  let points: Point[] = [];
  let cursor: Point | null = null;
  const update = () => {
    if (!points.length) {
      ctx.store.setState({ toolPreview: null });
      return;
    }
    ctx.store.setState({ toolPreview: { kind: 'manual', points: points.slice(), cursor: cursor ?? undefined, ...stitchLimits(ctx) } });
  };
  const place = (e: CanvasPointer): Point => {
    // smart guides: rays from the last stitch (Shift keeps to them)
    const r = snapPoint(ctx, e.world, { bypass: e.alt || e.mod, extraPoints: points, from: points[points.length - 1], shift: e.shift });
    showSnapHint(ctx, r.hint);
    return r.p;
  };
  const finish = () => {
    const pts = ctx.state().manualTriple ? tripleStitches(points) : points;
    points = [];
    cursor = null;
    showSnapHint(ctx, null);
    ctx.store.setState({ toolPreview: null });
    if (pts.length < 2) return;
    const s = ctx.state();
    const obj = newObject({ type: 'points', points: pts }, { type: 'manual' }, activeThread(ctx), nextName(s.design, ctx.t('shapes.manual')));
    void ctx.controller.addObjects([obj], cmdLabel('cmd.add', { name: obj.name })).then((ok) => ok && ctx.controller.setTool('select'));
  };
  return {
    id: 'manual',
    cursor: 'crosshair',
    hint: () => 'hints.manual',
    down(e) {
      if (e.button !== 0) return;
      const p = place(e);
      if (points.length && dist(ctx.toScreen(points[points.length - 1]), ctx.toScreen(p)) < 4) return;
      points.push(p);
      update();
    },
    move(e) {
      if (!points.length) return;
      cursor = place(e);
      update();
    },
    doubleClick() {
      finish();
    },
    key(e) {
      if (e.key === 'Enter') {
        finish();
        return true;
      }
      if (e.key === 'Backspace' && points.length) {
        points.pop();
        update();
        return true;
      }
      return false;
    },
    cancel() {
      points = [];
      cursor = null;
      showSnapHint(ctx, null);
      ctx.store.setState({ toolPreview: null });
    },
  };
}

/** Stitch lengths of a manual stitch preview with warnings (for the overlay and tests). */
export function manualSegments(points: Point[], cursor: Point | undefined, min: number, max: number) {
  const all = cursor ? [...points, cursor] : points;
  const out: { a: Point; b: Point; length: number; status: 'ok' | 'long' | 'short'; pending: boolean }[] = [];
  for (let i = 1; i < all.length; i++) {
    const length = dist(all[i - 1], all[i]);
    out.push({ a: all[i - 1], b: all[i], length, status: length > max ? 'long' : length < min ? 'short' : 'ok', pending: !!cursor && i === all.length - 1 });
  }
  return out;
}

