// ui-decor (K5): drawing tool for the lines of a fill — guide curves (FS-06, tool `guideCurves`,
// Shift+F) and split lines (FS-09, tool `splitLines`, Shift+X). With a fill selected (or a click on
// one to pick it): drag = draw a line (freehand, smoothed; Shift = straight), the new line previews
// live with the stitches and is added on release as one undo step. The lines' points can be dragged
// (the line's own reshape; one step), a click on a line chooses it, Delete removes it, Enter / Esc
// go back to Select. A fill takes at most two guide curves: a third replaces the oldest (toast).
// Lines are stored in the object's shape coordinates.

import type { KObject, Path, Point } from '@kasnak/engine-api';
import { cmdLabel } from '../app/labels';
import { flattenPath, mapPath } from '../lib/bezier';
import { dist } from '../lib/geometry';
import { freehandToPath } from '../lib/simplify';
import { fillParams, isDecorFill, MAX_GUIDE_CURVES, pathToShape, pathToWorld, selectedFill, withFill } from '../decor/fills';
import type { MarksPreview } from './marks';
import type { CanvasPointer, Tool, ToolContext } from './types';
import { reach } from '../lib/fingers';

const HIT_PX = 8;
const DRAG_PX = 3;

export type DecorLineKind = 'guideCurves' | 'splitLines';

type Drag =
  | { k: 'draw'; pts: Point[]; start: Point; moved: boolean; straight: boolean }
  | { k: 'node'; line: number; sp: number; node: number; from: Point; to: Point; start: Point; moved: boolean };

export function createDecorLinesTool(ctx: ToolContext, kind: DecorLineKind): Tool {
  const key = kind === 'guideCurves' ? 'guide_curves' : 'split_lines';
  const cls = kind === 'guideCurves' ? 'k-decor-guide' : 'k-decor-split';
  let drag: Drag | null = null;
  let chosen: number | null = null;
  let unsub: (() => void) | null = null;

  const target = (): KObject | null => selectedFill(ctx.state());
  const worldLines = (o: KObject): Path[] => (fillParams(o)?.[key] ?? []).map((p) => pathToWorld(o, p));

  /** The lines as they look now (with the line being drawn / the point being dragged). */
  const linesNow = (o: KObject): Path[] => {
    const lines = worldLines(o);
    if (drag?.k === 'node' && drag.moved) {
      const dx = drag.to.x - drag.from.x;
      const dy = drag.to.y - drag.from.y;
      const l = lines[drag.line];
      if (l) {
        const sp = l.subpaths[drag.sp];
        const n = sp?.nodes[drag.node];
        if (n) {
          const mv = (p?: Point) => (p ? { x: p.x + dx, y: p.y + dy } : undefined);
          sp.nodes[drag.node] = { ...n, p: mv(n.p)!, ...(n.h_in ? { h_in: mv(n.h_in) } : {}), ...(n.h_out ? { h_out: mv(n.h_out) } : {}) };
        }
      }
    }
    return lines;
  };

  const strokePath = (d: Extract<Drag, { k: 'draw' }>): Path | null => {
    if (d.straight) {
      const a = d.pts[0];
      const b = d.pts[d.pts.length - 1];
      return dist(ctx.toScreen(a), ctx.toScreen(b)) < 8 ? null : { subpaths: [{ closed: false, nodes: [{ p: a, kind: 'corner' }, { p: b, kind: 'corner' }] }] };
    }
    if (d.pts.length < 3) return null;
    const p = freehandToPath(d.pts, ctx.px(1.5), 0);
    if (!p) return null;
    const flat = flattenPath(p, 0.2)[0];
    if (!flat || flat.points.length < 2) return null;
    let len = 0;
    for (let i = 1; i < flat.points.length; i++) len += dist(flat.points[i - 1], flat.points[i]);
    return len < ctx.px(10) ? null : { subpaths: p.subpaths.map((sp) => ({ ...sp, closed: false })) };
  };

  const withLines = (o: KObject, world: Path[]): KObject => withFill(o, key, world.map((p) => pathToShape(o, p)));

  const publish = () => {
    const o = target();
    if (!o) {
      ctx.store.setState({ toolPreview: null });
      return;
    }
    const lines = linesNow(o);
    const m: MarksPreview = {
      kind: 'marks',
      paths: lines.map((p, i) => ({ path: p, cls: `${cls}${i === chosen ? ' chosen' : ''}` })),
      dots: lines.flatMap((p) => p.subpaths.flatMap((sp) => sp.nodes.map((n) => ({ p: n.p, cls: 'k-decor-line-node', r: 3.5, shape: 'square' as const })))),
      polylines: drag?.k === 'draw' && drag.moved ? [{ points: drag.straight ? [drag.pts[0], drag.pts[drag.pts.length - 1]] : drag.pts, closed: false, cls: `${cls} drawing` }] : [],
    };
    ctx.store.setState({ toolPreview: m });
  };

  const previewNow = () => {
    const o = target();
    if (!o) return;
    const lines = linesNow(o);
    if (drag?.k === 'draw' && drag.moved && drag.pts.length > 1) {
      const pts = drag.straight ? [drag.pts[0], drag.pts[drag.pts.length - 1]] : drag.pts;
      lines.push({ subpaths: [{ closed: false, nodes: pts.map((p) => ({ p, kind: 'corner' as const })) }] });
    }
    ctx.controller.preview({ type: 'update_object', object: withLines(o, kind === 'guideCurves' ? lines.slice(-MAX_GUIDE_CURVES) : lines) });
  };

  const commit = (o: KObject, lines: Path[], label: string) => ctx.controller.updateObjects([o.id], (cur) => withLines(cur, lines), cmdLabel(label), { endPreview: true });

  const hitNode = (o: KObject, screen: Point) => {
    let best: { line: number; sp: number; node: number; p: Point } | null = null;
    let bd = reach(HIT_PX);
    worldLines(o).forEach((l, line) =>
      l.subpaths.forEach((sp, spi) =>
        sp.nodes.forEach((n, node) => {
          const d = dist(ctx.toScreen(n.p), screen);
          if (d <= bd) {
            bd = d;
            best = { line, sp: spi, node, p: n.p };
          }
        }),
      ),
    );
    return best as { line: number; sp: number; node: number; p: Point } | null;
  };

  const hitLine = (o: KObject, screen: Point): number | null => {
    let best: number | null = null;
    let bd = reach(HIT_PX);
    worldLines(o).forEach((l, i) => {
      for (const fl of flattenPath(mapPath(l, ctx.toScreen), 0.5)) {
        for (let k = 1; k < fl.points.length; k++) {
          const a = fl.points[k - 1];
          const b = fl.points[k];
          const vx = b.x - a.x;
          const vy = b.y - a.y;
          const len2 = vx * vx + vy * vy || 1;
          const t = Math.max(0, Math.min(1, ((screen.x - a.x) * vx + (screen.y - a.y) * vy) / len2));
          const d = Math.hypot(screen.x - (a.x + t * vx), screen.y - (a.y + t * vy));
          if (d <= bd) {
            bd = d;
            best = i;
          }
        }
      }
    });
    return best;
  };

  return {
    id: kind,
    cursor: 'crosshair',
    hint: () => (target() ? `decor.hints.${kind}` : `decor.hints.${kind}Select`),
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
        void ctx.controller.hitTest(e.world, ctx.px(reach(5))).then((id) => {
          const hit = id ? ctx.state().design?.objects.find((x) => x.id === id) : null;
          if (hit && isDecorFill(hit) && !hit.locked) ctx.controller.select([hit.id]);
          else if (hit) ctx.controller.toast('info', ctx.t('decor.fill.linesNotHere'));
        });
        return;
      }
      const node = hitNode(o, e.screen);
      if (node) {
        chosen = node.line;
        drag = { k: 'node', line: node.line, sp: node.sp, node: node.node, from: node.p, to: node.p, start: e.screen, moved: false };
        publish();
        return;
      }
      const line = hitLine(o, e.screen);
      if (line !== null) {
        chosen = line;
        publish();
        return;
      }
      chosen = null;
      drag = { k: 'draw', pts: [e.world], start: e.screen, moved: false, straight: e.shift };
    },
    move(e) {
      if (!drag) return;
      if (!drag.moved && dist(e.screen, drag.start) <= reach(DRAG_PX)) return;
      drag.moved = true;
      if (drag.k === 'draw') {
        drag.straight = drag.straight || e.shift;
        drag.pts.push(e.world);
      } else drag.to = e.world;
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
      if (d.k === 'draw') {
        const p = strokePath(d);
        if (!p) {
          ctx.controller.cancelPreview();
          publish();
          return;
        }
        let lines = [...worldLines(o), p];
        if (kind === 'guideCurves' && lines.length > MAX_GUIDE_CURVES) {
          lines = lines.slice(-MAX_GUIDE_CURVES);
          ctx.controller.toast('info', ctx.t('decor.fill.guidesReplaced'));
        }
        chosen = lines.length - 1;
        void commit(o, lines, kind === 'guideCurves' ? 'decor.cmd.addGuide' : 'decor.cmd.addSplit');
      } else {
        drag = d;
        const lines = linesNow(o);
        drag = null;
        void commit(o, lines, 'decor.cmd.reshapeLine');
      }
      publish();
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
      const o = target();
      if ((e.key === 'Delete' || e.key === 'Backspace') && o && chosen !== null) {
        const lines = worldLines(o).filter((_, i) => i !== chosen);
        chosen = null;
        void commit(o, lines, kind === 'guideCurves' ? 'decor.cmd.removeGuide' : 'decor.cmd.removeSplit');
        return true;
      }
      return false;
    },
    menu() {
      const o = target();
      return [
        { id: 'decor.lines.delete', label: 'decor.tool.deleteLine', shortcut: 'delete', enabled: !!o && chosen !== null, run: () => o && chosen !== null && void commit(o, worldLines(o).filter((_, i) => i !== chosen), kind === 'guideCurves' ? 'decor.cmd.removeGuide' : 'decor.cmd.removeSplit') },
        { id: 'decor.lines.done', label: 'decor.tool.done', enabled: true, run: () => ctx.controller.setTool('select') },
      ];
    },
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
