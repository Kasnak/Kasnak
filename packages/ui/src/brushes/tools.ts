// The four brushes as canvas tools, in the drawing group next to the pencil: fill brush, smooth
// brush, path eraser and join brush. They share the gesture: a round brush (size in mm, [ and ]
// step it), drawn by brushes/BrushLayer.tsx; press and drag (mouse, pen or touch) makes a stroke,
// which is applied when released. Strokes queue, so painting on while one is applied loses none.

import { dist } from '../lib/geometry';
import type { ToolId } from '../store/store';
import type { Controller } from '../store/controller';
import type { Tool, ToolContext } from '../tools/types';
import { paintStroke } from './fill';
import { cleanStroke, type Stroke } from './geometry';
import { eraseStroke, joinStroke, smoothStroke } from './paths';
import { brushStore, clampSize, smoothTolerance, stepSize, type BrushStroke } from './state';

export const BRUSH_TOOLS: ReadonlySet<ToolId> = new Set<ToolId>(['fillBrush', 'smoothBrush', 'pathEraser', 'joinBrush']);

type Apply = (c: Controller, s: Stroke, alt: boolean) => Promise<unknown>;

export function setBrushSize(c: Controller, size: number): void {
  brushStore(c).setState({ size: clampSize(size) });
}

function createBrushTool(ctx: ToolContext, id: ToolId, look: (alt: boolean) => BrushStroke['look'], apply: Apply): Tool {
  const c = ctx.controller;
  const store = brushStore(c);
  let live: BrushStroke | null = null;
  let alt = false;
  let queue: Promise<unknown> = Promise.resolve();
  const strokes = (list: BrushStroke[]) => store.setState({ strokes: list });
  const end = () => {
    if (live) strokes(store.getState().strokes.filter((x) => x !== live));
    live = null;
    // the empty marks keep Esc for the stroke (Esc without one leaves the tool)
    if (ctx.state().toolPreview?.kind === 'marks') ctx.store.setState({ toolPreview: null });
  };
  return {
    id,
    cursor: 'crosshair',
    hint: () => `hints.${id}`,
    down(e) {
      if (e.button !== 0) return;
      alt = e.alt;
      const s = ctx.state();
      const color = id === 'fillBrush' && !alt ? s.design?.palette[Math.min(s.activeThread, s.design.palette.length - 1)]?.color : undefined;
      live = { points: [e.world], r: store.getState().size / 2, look: look(alt), color };
      store.setState({ cursor: e.world, strokes: [...store.getState().strokes, live] });
      ctx.store.setState({ toolPreview: { kind: 'marks' } });
    },
    move(e) {
      if (live && dist(ctx.toScreen(live.points[live.points.length - 1]), e.screen) >= 1.5) {
        const next = { ...live, points: [...live.points, e.world] };
        strokes(store.getState().strokes.map((x) => (x === live ? next : x)));
        live = next;
      }
      store.setState({ cursor: e.world });
    },
    up(e) {
      if (!live) return;
      const done = live.points.length > 1 || dist(live.points[0], e.world) === 0 ? live : { ...live, points: [...live.points, e.world] };
      strokes(store.getState().strokes.map((x) => (x === live ? done : x)));
      live = null;
      end();
      const stroke: Stroke = { points: cleanStroke(done.points, Math.min(ctx.px(1), done.r / 4)), r: done.r };
      const shownAlt = alt;
      queue = queue
        .then(() => apply(c, stroke, shownAlt))
        .catch(() => undefined)
        .then(() => strokes(store.getState().strokes.filter((x) => x !== done)));
    },
    key(e) {
      // AltGr types [ and ] on many layouts (Turkish, German…): it reports Ctrl+Alt, so let it through
      const altGr = e.getModifierState?.('AltGraph') ?? false;
      if ((e.key !== '[' && e.key !== ']') || (!altGr && (e.ctrlKey || e.metaKey || e.altKey))) return false;
      setBrushSize(c, stepSize(store.getState().size, e.key === ']' ? 1 : -1));
      return true;
    },
    leave() {
      store.setState({ cursor: null });
    },
    cancel: end,
    dispose() {
      end();
      store.setState({ cursor: null });
    },
  };
}

export function createBrushToolById(ctx: ToolContext, id: ToolId): Tool {
  switch (id) {
    case 'smoothBrush':
      return createBrushTool(ctx, id, () => 'path', (c, s) => smoothStroke(c, s, smoothTolerance(brushStore(c).getState().strength)));
    case 'pathEraser':
      return createBrushTool(ctx, id, () => 'erase', (c, s) => eraseStroke(c, s));
    case 'joinBrush':
      return createBrushTool(ctx, id, () => 'path', (c, s) => joinStroke(c, s));
    default:
      return createBrushTool(ctx, 'fillBrush', (alt) => (alt ? 'erase' : 'paint'), (c, s, alt) => paintStroke(c, s, alt));
  }
}
