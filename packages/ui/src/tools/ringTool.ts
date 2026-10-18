// Ring tool (IN-03): drag the outer size (Shift = circle, Alt = from the centre), release, then
// move inwards to set the band width and click (or Enter) → a satin ring: a satin column whose
// rails are the outer and inner ellipse, with radial rungs. Esc cancels.

import { defaultStitch, newObject, type Point } from '@kasnak/engine-api';
import { cmdLabel } from '../app/labels';
import { dist } from '../lib/geometry';
import { nextName } from '../lib/objects';
import { dragBox, ellipsePath } from '../lib/shapes';
import { formatLength } from '../lib/units';
import { showSnapHint, snapPoint } from './snap';
import type { MarksPreview } from './marks';
import type { CanvasPointer, Tool, ToolContext } from './types';

export const RING_DEFAULT_WIDTH = 4;
const RUNGS = 8;

export interface RingGeometry {
  c: Point;
  rx: number;
  ry: number;
  width: number;
}

/** Outer and inner rails (closed ellipses, same start and direction) and radial rungs. */
export function ringShape(g: RingGeometry) {
  const w = Math.max(0.3, Math.min(g.width, Math.min(g.rx, g.ry) - 0.2));
  const outer = ellipsePath({ x: g.c.x - g.rx, y: g.c.y - g.ry }, { x: g.c.x + g.rx, y: g.c.y + g.ry });
  const irx = g.rx - w;
  const iry = g.ry - w;
  const inner = ellipsePath({ x: g.c.x - irx, y: g.c.y - iry }, { x: g.c.x + irx, y: g.c.y + iry });
  const rungs: [Point, Point][] = [];
  for (let i = 0; i < RUNGS; i++) {
    const a = (i / RUNGS) * Math.PI * 2;
    rungs.push([
      { x: g.c.x + g.rx * Math.cos(a), y: g.c.y + g.ry * Math.sin(a) },
      { x: g.c.x + irx * Math.cos(a), y: g.c.y + iry * Math.sin(a) },
    ]);
  }
  return { type: 'column' as const, rail_a: outer, rail_b: inner, rungs };
}

export function createRingTool(ctx: ToolContext): Tool {
  let start: Point | null = null;
  let outer: { c: Point; rx: number; ry: number } | null = null;
  let width = RING_DEFAULT_WIDTH;
  let phase: 'idle' | 'outer' | 'width' = 'idle';

  const len = (mm: number) => formatLength(mm, ctx.state().lengthUnit, { locale: ctx.state().language, decimals: 1, withUnit: true });
  const marks = (cursor: Point | null) => {
    if (!outer) return;
    const g: RingGeometry = { ...outer, width };
    const sh = ringShape(g);
    const m: MarksPreview = {
      kind: 'marks',
      paths: [
        { path: sh.rail_a, cls: 'k-mark-path' },
        { path: sh.rail_b, cls: phase === 'width' ? 'k-mark-path' : 'k-mark-path faint' },
      ],
      lines: phase === 'width' ? sh.rungs.map(([a, b]) => ({ a, b, cls: 'k-mark-rung' })) : [],
      labels: cursor
        ? [{ p: cursor, text: phase === 'width' ? `${ctx.t('canvasK1.ringWidth')}: ${len(width)}` : `${len(outer.rx * 2)} × ${len(outer.ry * 2)}` }]
        : [],
    };
    ctx.store.setState({ toolPreview: m });
  };

  const reset = () => {
    start = null;
    outer = null;
    width = RING_DEFAULT_WIDTH;
    phase = 'idle';
    showSnapHint(ctx, null);
    ctx.store.setState({ toolPreview: null });
  };

  const commit = () => {
    if (!outer) return reset();
    const shape = ringShape({ ...outer, width });
    reset();
    const s = ctx.state();
    const thread = Math.min(s.activeThread, Math.max(0, (s.design?.palette.length ?? 1) - 1));
    const obj = newObject(shape, defaultStitch('satin'), thread, nextName(s.design, ctx.t('canvasK1.ringName')));
    void ctx.controller.addObjects([obj], cmdLabel('cmd.add', { name: obj.name })).then((ok) => ok && ctx.controller.setTool('select'));
  };

  const snapped = (e: CanvasPointer) => {
    const r = snapPoint(ctx, e.world, { bypass: e.mod });
    showSnapHint(ctx, r.hint);
    return r.p;
  };

  return {
    id: 'ring',
    cursor: 'crosshair',
    hint: () => (phase === 'width' ? 'canvasK1.hint_ringWidth' : 'canvasK1.hint_ring'),
    down(e) {
      if (e.button !== 0) return;
      if (phase === 'width') {
        commit();
        return;
      }
      start = snapped(e);
      phase = 'outer';
    },
    move(e) {
      if (phase === 'outer' && start) {
        const [a, b] = dragBox(start, snapped(e), e.shift, e.alt);
        outer = { c: { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 }, rx: Math.abs(b.x - a.x) / 2, ry: Math.abs(b.y - a.y) / 2 };
        marks(e.world);
      } else if (phase === 'width' && outer) {
        // distance from the pointer to the outer ellipse, measured inwards
        const dx = (e.world.x - outer.c.x) / outer.rx;
        const dy = (e.world.y - outer.c.y) / outer.ry;
        const k = Math.min(1, Math.hypot(dx, dy));
        width = Math.max(0.3, (1 - k) * Math.min(outer.rx, outer.ry));
        if (e.shift) width = Math.max(0.5, Math.round(width * 2) / 2);
        marks(e.world);
      }
    },
    up(e) {
      if (phase !== 'outer' || !start) return;
      showSnapHint(ctx, null);
      if (!outer || dist(ctx.toScreen(start), e.screen) < 4 || outer.rx < 1 || outer.ry < 1) {
        // a click: a 30 mm ring centred there
        outer = { c: start, rx: 15, ry: 15 };
      }
      phase = 'width';
      marks(e.world);
    },
    key(e) {
      if (e.key === 'Enter' && phase === 'width') {
        commit();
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
