// Shape builder tool: with two or more closed shapes selected, every region of their overlap
// arrangement is outlined and lights up under the pointer. Drag across regions to merge them into
// one shape, Alt-drag to remove them, click a region to make it a shape of its own (one undo step
// each). With fewer than two shapes selected, a click adds the shape under the pointer to the
// selection (Shift-click with Select works too). Offered only when the engine has geometry.

import type { ObjectId } from '@kasnak/engine-api';
import { dist } from '../lib/geometry';
import type { MarksPreview } from '../tools/marks';
import type { CanvasPointer, Tool, ToolContext } from '../tools/types';
import { applyBuild, builderObjects, MAX_BUILDER_SHAPES, overlapRegions, planBuild, regionAt, worldShape, type Region, type Shape } from './shapeBuilder';
import { reach } from '../lib/fingers';
import { createStore } from 'zustand/vanilla';

const DRAG_PX = 3;

/** On touch screens a button in the options bar stands for Alt: areas are taken away instead of merged. */
export const removeAreas = createStore(() => ({ on: false }));

export function createShapeBuilderTool(ctx: ToolContext): Tool {
  let regions: Region[] = [];
  let shapes: Shape[] = [];
  let built: { key: string; revision: number } | null = null;
  let computing = 0;
  let pending = false;
  let hover = -1;
  let drag: { picked: number[]; start: CanvasPointer; moved: boolean; alt: boolean } | null = null;
  let busy = false;
  let unsub: (() => void) | null = null;

  const key = () => {
    const s = ctx.state();
    return `${s.doc.revision}|${builderObjects(s.design, s.selection).map((o) => o.id).join(',')}`;
  };

  const publish = () => {
    if (!regions.length) {
      if (ctx.state().toolPreview !== null) ctx.store.setState({ toolPreview: null });
      return;
    }
    const picked = new Set(drag?.picked ?? []);
    const remove = !!drag?.alt;
    const marks: MarksPreview = {
      kind: 'marks',
      paths: regions.map((r, i) => ({
        path: r.path,
        closed: true,
        cls: `k-mark-region${picked.has(i) ? (remove ? ' remove' : ' picked') : i === hover ? ' hover' : ''}`,
      })),
    };
    ctx.store.setState({ toolPreview: marks });
  };

  /** Rebuild the regions for the current selection (newest request wins). */
  const rebuild = async () => {
    const k = key();
    if (built?.key === k) return;
    const s = ctx.state();
    const g = ctx.controller.engine.geometry;
    const objs = builderObjects(s.design, s.selection);
    const job = ++computing;
    built = { key: k, revision: s.doc.revision };
    regions = [];
    shapes = [];
    hover = -1;
    pending = !!g && objs.length >= 2 && objs.length <= MAX_BUILDER_SHAPES;
    publish();
    if (!pending || !g) return;
    try {
      const sh = await Promise.all(objs.map(async (o) => ({ id: o.id, path: await worldShape(g, o) })));
      const rs = await overlapRegions(g, sh);
      if (job !== computing) return;
      shapes = sh;
      regions = rs;
    } catch {
      if (job !== computing) return;
      regions = [];
    }
    pending = false;
    publish();
  };

  const ready = () => regions.length > 0 && built?.key === key();

  const pick = (e: CanvasPointer) => {
    if (!drag) return;
    const i = regionAt(regions, e.world);
    if (i >= 0 && !drag.picked.includes(i)) drag.picked.push(i);
  };

  const commit = async (picked: number[], mode: 'merge' | 'remove') => {
    const g = ctx.controller.engine.geometry;
    const s = ctx.state();
    if (!g || !s.design || busy) return;
    busy = true;
    try {
      const revision = built?.revision ?? s.doc.revision;
      const plan = await planBuild(g, s.design.objects, shapes, regions, picked, mode);
      if (plan) await applyBuild(ctx.controller, revision, plan, mode);
    } catch (err) {
      ctx.controller.toast('error', ctx.t('errors.command', { message: err instanceof Error ? err.message : String(err) }));
    } finally {
      busy = false;
      void rebuild();
    }
  };

  return {
    id: 'shapeBuilder',
    get cursor() {
      return drag ? (drag.alt ? 'not-allowed' : 'crosshair') : hover >= 0 ? 'pointer' : 'default';
    },
    hint: () => {
      const s = ctx.state();
      const n = builderObjects(s.design, s.selection).length;
      if (n > MAX_BUILDER_SHAPES) return 'builders.hints.shapeBuilderMany';
      return n < 2 ? 'builders.hints.shapeBuilderSelect' : 'builders.hints.shapeBuilder';
    },
    activate() {
      void rebuild();
      unsub = ctx.store.subscribe((st, prev) => {
        if (!drag && !busy && (st.selection !== prev.selection || st.design !== prev.design)) void rebuild();
      });
    },
    down(e) {
      if (e.button !== 0) return;
      const s = ctx.state();
      const enough = builderObjects(s.design, s.selection).length >= 2;
      if (enough && pending) return; // still working out the areas
      const i = ready() ? regionAt(regions, e.world) : -1;
      if (i >= 0) {
        drag = { picked: [i], start: e, moved: false, alt: e.alt || removeAreas.getState().on };
        publish();
        return;
      }
      // not on a region: the shape under the pointer joins (or leaves) the selection
      void ctx.controller.hitTest(e.world, ctx.px(reach(5))).then((id: ObjectId | null) => {
        if (id) ctx.controller.toggleSelect(id);
      });
    },
    move(e) {
      if (drag) {
        if (!drag.moved && dist(e.screen, drag.start.screen) > reach(DRAG_PX)) drag.moved = true;
        drag.alt = drag.alt || e.alt;
        pick(e);
        publish();
        return;
      }
      const i = ready() ? regionAt(regions, e.world) : -1;
      if (i !== hover) {
        hover = i;
        publish();
      }
    },
    up(e) {
      const d = drag;
      drag = null;
      if (!d) return;
      pick(e);
      publish();
      void commit(d.picked, d.alt || e.alt ? 'remove' : 'merge');
    },
    key(e) {
      if (e.key === 'Escape' && drag) {
        drag = null;
        publish();
        return true;
      }
      return false;
    },
    cancel() {
      drag = null;
      publish();
    },
    dispose() {
      unsub?.();
      unsub = null;
      computing++;
      removeAreas.setState({ on: false });
      ctx.store.setState({ toolPreview: null });
    },
  };
}
