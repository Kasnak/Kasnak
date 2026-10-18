// Drawing tools: rectangle, ellipse, polygon, star (drag a box), line / satin line (click
// points), pen (Bezier), freehand, text, hand (pan) and measure.

import {
  defaultSatin,
  defaultStitch,
  defaultTextSpec,
  newObject,
  type Path,
  type PathNode,
  type Point,
  type StitchKind,
} from '@kasnak/engine-api';
import { polylinePath, isClosedPath } from '../lib/bezier';
import { constrain45, dist, translation } from '../lib/geometry';
import { makePathObject, nextName } from '../lib/objects';
import { dragBox, ellipsePath, polygonPath, rectanglePath, starPath } from '../lib/shapes';
import { freehandToPath } from '../lib/simplify';
import { panBy } from '../lib/view';
import type { ToolId } from '../store/store';
import type { CanvasPointer, Tool, ToolContext } from './types';
import { cmdLabel } from '../app/labels';

const DEFAULT_SIZE_MM = 30;
const CLOSE_PX = 9;

/** Add a new path object with the active thread, select it and return to the select tool. */
async function commitPath(ctx: ToolContext, path: Path, nameKey: string, stitch?: StitchKind) {
  const s = ctx.state();
  const thread = Math.min(s.activeThread, Math.max(0, (s.design?.palette.length ?? 1) - 1));
  // Without an explicit stitch: the "New fills" / "New lines" choice.
  const obj = makePathObject(path, thread, nextName(s.design, ctx.t(nameKey)), stitch ?? ctx.controller.newStitch(isClosedPath(path)));
  ctx.store.setState({ toolPreview: null });
  const ok = await ctx.controller.addObjects([obj], cmdLabel('cmd.add', { name: obj.name }));
  if (ok) ctx.controller.setTool('select');
}

// ----- box shapes ----------------------------------------------------------------------------

type BoxKind = 'rect' | 'ellipse' | 'polygon' | 'star';

export function createBoxTool(ctx: ToolContext, kind: BoxKind): Tool {
  let start: Point | null = null;
  let dragged = false;

  const build = (a: Point, b: Point): Path => {
    const s = ctx.state();
    switch (kind) {
      case 'rect':
        return rectanglePath(a, b);
      case 'ellipse':
        return ellipsePath(a, b);
      case 'polygon':
        return polygonPath(a, b, s.polygonSides);
      case 'star':
        return starPath(a, b, s.starPoints, s.starPoints <= 5 ? 0.42 : 0.55);
    }
  };
  const nameKey = `shapes.${kind}`;

  const box = (e: CanvasPointer): [Point, Point] => dragBox(start!, e.world, e.shift, e.alt);

  return {
    id: kind,
    cursor: 'crosshair',
    hint: () => `hints.${kind}`,
    down(e) {
      if (e.button !== 0) return;
      start = e.world;
      dragged = false;
    },
    move(e) {
      if (!start) return;
      if (!dragged && dist(ctx.toScreen(start), e.screen) < 4) return;
      dragged = true;
      const [a, b] = box(e);
      ctx.store.setState({ toolPreview: { kind: 'path', path: build(a, b), closed: true } });
    },
    up(e) {
      if (!start) return;
      let a: Point;
      let b: Point;
      if (dragged) [a, b] = box(e);
      else {
        // A click creates a default-sized shape centred on the click.
        const h = DEFAULT_SIZE_MM / 2;
        a = { x: start.x - h, y: start.y - h };
        b = { x: start.x + h, y: start.y + h };
      }
      start = null;
      if (Math.abs(b.x - a.x) < 0.5 || Math.abs(b.y - a.y) < 0.5) {
        ctx.store.setState({ toolPreview: null });
        return;
      }
      void commitPath(ctx, build(a, b), nameKey);
    },
    cancel() {
      start = null;
      ctx.store.setState({ toolPreview: null });
    },
  };
}

// ----- polyline-like tools (line, satin line) -------------------------------------------------------

export function createLineTool(ctx: ToolContext, variant: 'line' | 'satin'): Tool {
  let pts: Point[] = [];
  let cursor: Point | null = null;

  const update = () => {
    if (pts.length === 0) {
      ctx.store.setState({ toolPreview: null });
      return;
    }
    const all = cursor ? [...pts, cursor] : pts;
    ctx.store.setState({
      toolPreview: { kind: 'path', path: polylinePath(all, false), closed: false, nodes: pts, cursor: cursor ?? undefined },
    });
  };

  const finish = (closed: boolean) => {
    const points = pts;
    pts = [];
    cursor = null;
    ctx.store.setState({ toolPreview: null });
    if (points.length < 2 || (closed && points.length < 3)) return;
    if (variant === 'satin') {
      // A satin line that comes back to its start is a border loop: a closed path sewn along
      // its centre line (`centre_line`), not auto columns filling the shape.
      const stitch: StitchKind = { type: 'satin', ...defaultSatin(), centre_line: closed };
      void commitPath(ctx, polylinePath(points, closed), 'shapes.satin', stitch);
    } else void commitPath(ctx, polylinePath(points, closed), closed ? 'shapes.polygonShape' : 'shapes.line');
  };

  const snapPoint = (e: CanvasPointer): Point => (e.shift && pts.length ? constrain45(pts[pts.length - 1], e.world) : e.world);

  return {
    id: variant,
    cursor: 'crosshair',
    hint: () => (variant === 'satin' ? 'hints.satin' : 'hints.line'),
    down(e) {
      if (e.button !== 0) return;
      if (pts.length >= 3 && dist(ctx.toScreen(pts[0]), e.screen) <= CLOSE_PX) {
        finish(true);
        return;
      }
      const p = snapPoint(e);
      if (pts.length && dist(ctx.toScreen(pts[pts.length - 1]), ctx.toScreen(p)) < 2) return;
      pts.push(p);
      update();
    },
    move(e) {
      if (pts.length === 0) return;
      cursor = snapPoint(e);
      update();
    },
    doubleClick() {
      finish(false);
    },
    key(e) {
      if (e.key === 'Enter') {
        finish(false);
        return true;
      }
      if (e.key === 'Backspace' && pts.length) {
        pts.pop();
        update();
        return true;
      }
      return false;
    },
    cancel() {
      pts = [];
      cursor = null;
      ctx.store.setState({ toolPreview: null });
    },
  };
}

// ----- pen (Bezier) ------------------------------------------------------------------------------

export function createPenTool(ctx: ToolContext): Tool {
  let nodes: PathNode[] = [];
  let dragging = false;
  let cursor: Point | null = null;

  const pathOf = (list: PathNode[], closed: boolean): Path => ({
    subpaths: [{ closed, nodes: list.map((n) => ({ ...n })) }],
  });

  const update = () => {
    if (nodes.length === 0) {
      ctx.store.setState({ toolPreview: null });
      return;
    }
    const list = cursor && !dragging ? [...nodes, { p: cursor, kind: 'corner' as const }] : nodes;
    const handles: [Point, Point][] = [];
    for (const n of nodes) {
      if (n.h_in) handles.push([n.p, n.h_in]);
      if (n.h_out) handles.push([n.p, n.h_out]);
    }
    ctx.store.setState({
      toolPreview: { kind: 'path', path: pathOf(list, false), closed: false, nodes: nodes.map((n) => n.p), handles },
    });
  };

  const finish = (closed: boolean) => {
    const list = nodes;
    nodes = [];
    dragging = false;
    cursor = null;
    ctx.store.setState({ toolPreview: null });
    if (list.length < 2 || (closed && list.length < 3 && !list.some((n) => n.h_out || n.h_in))) return;
    void commitPath(ctx, pathOf(list, closed), closed ? 'shapes.shape' : 'shapes.curve');
  };

  return {
    id: 'pen',
    cursor: 'crosshair',
    hint: () => 'hints.pen',
    down(e) {
      if (e.button !== 0) return;
      if (nodes.length >= 2 && dist(ctx.toScreen(nodes[0].p), e.screen) <= CLOSE_PX) {
        finish(true);
        return;
      }
      nodes.push({ p: e.world, kind: 'corner' });
      dragging = true;
      update();
    },
    move(e) {
      if (nodes.length === 0) return;
      if (dragging) {
        const n = nodes[nodes.length - 1];
        if (dist(ctx.toScreen(n.p), e.screen) > 3) {
          n.h_out = e.world;
          n.h_in = { x: 2 * n.p.x - e.world.x, y: 2 * n.p.y - e.world.y };
          n.kind = 'symmetric';
        } else {
          delete n.h_out;
          delete n.h_in;
          n.kind = 'corner';
        }
      } else cursor = e.shift ? constrain45(nodes[nodes.length - 1].p, e.world) : e.world;
      update();
    },
    up() {
      dragging = false;
    },
    doubleClick() {
      // The double click's second press added a node on top of the previous one: drop it.
      if (nodes.length >= 2) {
        const a = nodes[nodes.length - 1];
        const b = nodes[nodes.length - 2];
        if (dist(ctx.toScreen(a.p), ctx.toScreen(b.p)) < 4) nodes.pop();
      }
      finish(false);
    },
    key(e) {
      if (e.key === 'Enter') {
        finish(false);
        return true;
      }
      if (e.key === 'Backspace' && nodes.length) {
        nodes.pop();
        update();
        return true;
      }
      return false;
    },
    cancel() {
      nodes = [];
      dragging = false;
      cursor = null;
      ctx.store.setState({ toolPreview: null });
    },
  };
}

// ----- freehand ----------------------------------------------------------------------------

export function createFreehandTool(ctx: ToolContext): Tool {
  let pts: Point[] | null = null;
  return {
    id: 'freehand',
    cursor: 'crosshair',
    hint: () => 'hints.freehand',
    down(e) {
      if (e.button !== 0) return;
      pts = [e.world];
    },
    move(e) {
      if (!pts) return;
      pts.push(e.world);
      ctx.store.setState({ toolPreview: { kind: 'polyline', points: pts.slice(), closed: false } });
    },
    up() {
      const raw = pts;
      pts = null;
      ctx.store.setState({ toolPreview: null });
      if (!raw || raw.length < 3) return;
      const path = freehandToPath(raw, ctx.px(1.5), ctx.px(12));
      if (path) void commitPath(ctx, path, path.subpaths[0]?.closed ? 'shapes.shape' : 'shapes.curve');
    },
    cancel() {
      pts = null;
      ctx.store.setState({ toolPreview: null });
    },
  };
}

// ----- text ---------------------------------------------------------------------------------------

export function createTextTool(ctx: ToolContext): Tool {
  return {
    id: 'text',
    cursor: 'text',
    hint: () => 'hints.text',
    down(e) {
      if (e.button !== 0) return;
      const s = ctx.state();
      const thread = Math.min(s.activeThread, Math.max(0, (s.design?.palette.length ?? 1) - 1));
      const spec = { ...defaultTextSpec(), text: ctx.t('tools.defaultText') };
      const obj = newObject({ type: 'text', ...spec }, defaultStitch('satin'), thread, nextName(s.design, ctx.t('shapes.text')));
      obj.transform = translation(e.world.x, e.world.y);
      void ctx.controller.addObjects([obj], cmdLabel('cmd.add', { name: obj.name })).then((ok) => {
        if (!ok) return;
        ctx.controller.setTool('select');
        ctx.store.setState({ focusField: 'text' });
      });
    },
    cancel() {},
  };
}

// ----- hand -------------------------------------------------------------------------------

export function createHandTool(ctx: ToolContext): Tool {
  let last: Point | null = null;
  return {
    id: 'hand',
    get cursor() {
      return last ? 'grabbing' : 'grab';
    },
    hint: () => 'hints.hand',
    down(e) {
      last = e.screen;
    },
    move(e) {
      if (!last) return;
      const s = ctx.state();
      ctx.controller.setView(panBy(s.view, e.screen.x - last.x, e.screen.y - last.y));
      last = e.screen;
    },
    up() {
      last = null;
    },
    cancel() {
      last = null;
    },
  };
}

// ----- measure ------------------------------------------------------------------------------

export function createMeasureTool(ctx: ToolContext): Tool {
  let a: Point | null = null;
  return {
    id: 'measure',
    cursor: 'crosshair',
    hint: () => 'hints.measure',
    down(e) {
      if (e.button !== 0) return;
      a = e.world;
      ctx.store.setState({ toolPreview: { kind: 'measure', a, b: a } });
    },
    move(e) {
      if (!a) return;
      const b = e.shift ? constrain45(a, e.world) : e.world;
      ctx.store.setState({ toolPreview: { kind: 'measure', a, b } });
    },
    up() {
      // Keep the last measurement visible until the next one / Esc.
      a = null;
    },
    cancel() {
      a = null;
      ctx.store.setState({ toolPreview: null });
    },
  };
}

export const DRAW_TOOL_IDS: ToolId[] = ['rect', 'ellipse', 'polygon', 'star', 'line', 'pen', 'freehand', 'satin', 'text'];
