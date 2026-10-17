// Node editing for path objects: drag nodes and Bezier handles, click a segment to add a node,
// Delete removes the active node, C toggles corner/smooth. Edits are previewed live and
// committed as one update per drag.

import type { Affine, KObject, Path, PathNode, Point } from '@kasnak/engine-api';
import { cubicAt, segmentCubic, splitCubic, transformPath } from '../lib/bezier';
import { applyAffine, dist, IDENTITY_AFFINE, invert } from '../lib/geometry';
import { deepClone } from '../lib/objects';
import type { CanvasPointer, Tool, ToolContext } from './types';
import { cmdLabel } from '../app/labels';

const HIT_PX = 8;

interface Ref {
  sp: number;
  i: number;
}

type Drag = { kind: 'node'; ref: Ref; startLocal: Point; orig: PathNode } | { kind: 'handle'; ref: Ref; which: 'h_in' | 'h_out' } | null;

export function createNodeTool(ctx: ToolContext): Tool {
  let objId: string | null = null;
  let path: Path | null = null;
  let transform: Affine = IDENTITY_AFFINE;
  let active: Ref | null = null;
  let drag: Drag = null;
  let changed = false;
  // Satin columns: both rails are edited as one path (rail A's subpaths first); rungs follow
  // the rail nodes they were attached to.
  let railSplit: number | null = null;
  let rungs: [Point, Point][] = [];
  let rungsAtDragStart: [Point, Point][] = [];

  const target = (): KObject | null => {
    const s = ctx.state();
    if (s.selection.length !== 1 || !s.design) return null;
    const o = s.design.objects.find((x) => x.id === s.selection[0]);
    if (!o || (o.shape.type !== 'path' && o.shape.type !== 'column') || o.locked) return null;
    return o;
  };

  const shapeFrom = (p: Path): KObject['shape'] =>
    railSplit === null
      ? { type: 'path', path: deepClone(p) }
      : {
          type: 'column',
          rail_a: { subpaths: deepClone(p.subpaths.slice(0, railSplit)) },
          rail_b: { subpaths: deepClone(p.subpaths.slice(railSplit)) },
          rungs: deepClone(rungs),
        };
  const near = (a: Point, b: Point) => Math.abs(a.x - b.x) < 1e-6 && Math.abs(a.y - b.y) < 1e-6;

  const load = () => {
    const o = target();
    if (!o || (o.shape.type !== 'path' && o.shape.type !== 'column')) {
      objId = null;
      path = null;
      ctx.store.setState({ toolPreview: null });
      return;
    }
    if (objId !== o.id || !drag) {
      objId = o.id;
      transform = o.transform ?? IDENTITY_AFFINE;
      if (o.shape.type === 'column') {
        path = { subpaths: deepClone([...o.shape.rail_a.subpaths, ...o.shape.rail_b.subpaths]) };
        railSplit = o.shape.rail_a.subpaths.length;
        rungs = deepClone(o.shape.rungs);
      } else {
        path = deepClone(o.shape.path);
        railSplit = null;
        rungs = [];
      }
    }
    publish();
  };

  const toLocal = (p: Point): Point => {
    const inv = invert(transform);
    return inv ? applyAffine(inv, p) : p;
  };
  const toWorld = (p: Point): Point => applyAffine(transform, p);

  const publish = () => {
    if (!path) return;
    const world = transformPath(path, transform);
    const nodes: Point[] = [];
    const handles: [Point, Point][] = [];
    world.subpaths.forEach((sp) =>
      sp.nodes.forEach((n) => {
        nodes.push(n.p);
        if (n.h_in) handles.push([n.p, n.h_in]);
        if (n.h_out) handles.push([n.p, n.h_out]);
      }),
    );
    const act = active ? world.subpaths[active.sp]?.nodes[active.i]?.p : undefined;
    ctx.store.setState({
      toolPreview: { kind: 'path', path: world, closed: false, nodes, handles, active: act, editing: true },
    });
  };

  const objectWith = (p: Path): KObject | null => {
    const o = target();
    if (!o) return null;
    return { ...o, shape: shapeFrom(p) };
  };

  const previewNow = () => {
    const o = path && objectWith(path);
    if (o) ctx.controller.preview({ type: 'update_object', object: o });
  };

  const commit = async (labelKey: string) => {
    const p = path;
    const id = objId;
    if (!p || !id) return;
    await ctx.controller.updateObjects(
      [id],
      (o) => (o.shape.type === 'path' || o.shape.type === 'column' ? { ...o, shape: shapeFrom(p) } : o),
      cmdLabel(labelKey),
      { endPreview: true },
    );
  };

  const hitNode = (screen: Point): { ref: Ref; which?: 'h_in' | 'h_out' } | null => {
    if (!path) return null;
    // handles of the active node first (they sit on top)
    if (active) {
      const n = path.subpaths[active.sp]?.nodes[active.i];
      for (const which of ['h_in', 'h_out'] as const) {
        const h = n?.[which];
        if (h && dist(ctx.toScreen(toWorld(h)), screen) <= HIT_PX) return { ref: active, which };
      }
    }
    for (let sp = 0; sp < path.subpaths.length; sp++) {
      const nodes = path.subpaths[sp].nodes;
      for (let i = 0; i < nodes.length; i++) {
        if (dist(ctx.toScreen(toWorld(nodes[i].p)), screen) <= HIT_PX) return { ref: { sp, i } };
        for (const which of ['h_in', 'h_out'] as const) {
          const h = nodes[i][which];
          if (h && dist(ctx.toScreen(toWorld(h)), screen) <= HIT_PX - 2) return { ref: { sp, i }, which };
        }
      }
    }
    return null;
  };

  /** Nearest segment point to `screen` (within tolerance): subpath, segment start index, t. */
  const hitSegment = (screen: Point): { sp: number; i: number; t: number } | null => {
    if (!path) return null;
    let best: { sp: number; i: number; t: number; d: number } | null = null;
    path.subpaths.forEach((sp, spi) => {
      const n = sp.nodes.length;
      const segs = sp.closed ? n : n - 1;
      for (let i = 0; i < segs; i++) {
        const c = segmentCubic(sp.nodes[i], sp.nodes[(i + 1) % n]);
        for (let k = 1; k < 40; k++) {
          const t = k / 40;
          const d = dist(ctx.toScreen(toWorld(cubicAt(c, t))), screen);
          if (!best || d < best.d) best = { sp: spi, i, t, d };
        }
      }
    });
    const b = best as { sp: number; i: number; t: number; d: number } | null;
    return b && b.d <= HIT_PX ? { sp: b.sp, i: b.i, t: b.t } : null;
  };

  const insertNode = (sp: number, i: number, t: number) => {
    if (!path) return;
    const nodes = path.subpaths[sp].nodes;
    const a = nodes[i];
    const b = nodes[(i + 1) % nodes.length];
    const c = segmentCubic(a, b);
    const straight = !a.h_out && !b.h_in;
    const [l, r] = splitCubic(c, t);
    const mid: PathNode = { p: l[3], kind: straight ? 'corner' : 'smooth' };
    if (!straight) {
      a.h_out = l[1];
      mid.h_in = l[2];
      mid.h_out = r[1];
      b.h_in = r[2];
    }
    nodes.splice(i + 1, 0, mid);
    active = { sp, i: i + 1 };
  };

  const deleteActive = (): boolean => {
    if (!path || !active) return false;
    const sp = path.subpaths[active.sp];
    const min = sp.closed ? 3 : 2;
    if (sp.nodes.length <= min) {
      ctx.controller.toast('info', ctx.t('nodes.tooFew'));
      return true;
    }
    const removed = sp.nodes[active.i].p;
    sp.nodes.splice(active.i, 1);
    rungs = rungs.filter((r) => !near(r[0], removed) && !near(r[1], removed));
    active = null;
    publish();
    void commit('cmd.deleteNode');
    return true;
  };

  const toggleKind = (): boolean => {
    if (!path || !active) return false;
    const sp = path.subpaths[active.sp];
    const n = sp.nodes[active.i];
    if (n.h_in || n.h_out) {
      delete n.h_in;
      delete n.h_out;
      n.kind = 'corner';
    } else {
      const len = sp.nodes.length;
      const prev = sp.nodes[(active.i - 1 + len) % len];
      const next = sp.nodes[(active.i + 1) % len];
      const dx = next.p.x - prev.p.x;
      const dy = next.p.y - prev.p.y;
      const l = Math.hypot(dx, dy) || 1;
      const k = Math.min(dist(prev.p, n.p), dist(n.p, next.p)) / 3;
      n.h_in = { x: n.p.x - (dx / l) * k, y: n.p.y - (dy / l) * k };
      n.h_out = { x: n.p.x + (dx / l) * k, y: n.p.y + (dy / l) * k };
      n.kind = 'smooth';
    }
    publish();
    void commit('cmd.nodeType');
    return true;
  };

  let unsub: (() => void) | null = null;

  return {
    activate() {
      load();
      unsub = ctx.store.subscribe((s, prev) => {
        if (s.design !== prev.design || s.selection !== prev.selection) {
          if (!drag) load();
        }
      });
    },
    id: 'nodes',
    cursor: 'default',
    hint: () => (target() ? 'hints.nodes' : 'hints.nodesSelect'),
    down(e: CanvasPointer) {
      if (e.button !== 0) return;
      if (!path) {
        // Allow picking a path object to edit.
        void ctx.controller.engine
          .hitTest(e.world, ctx.px(5))
          .catch(() => null)
          .then((id) => {
            if (id) ctx.controller.select([id]);
          });
        return;
      }
      const h = hitNode(e.screen);
      if (h) {
        active = h.ref;
        const node = path.subpaths[h.ref.sp].nodes[h.ref.i];
        drag = h.which ? { kind: 'handle', ref: h.ref, which: h.which } : { kind: 'node', ref: h.ref, startLocal: toLocal(e.world), orig: deepClone(node) };
        rungsAtDragStart = deepClone(rungs);
        changed = false;
        publish();
        return;
      }
      const seg = hitSegment(e.screen);
      if (seg) {
        insertNode(seg.sp, seg.i, seg.t);
        publish();
        void commit('cmd.addNode');
        return;
      }
      // Clicked elsewhere: leave node editing.
      active = null;
      ctx.controller.setTool('select');
    },
    move(e) {
      if (!drag || !path) return;
      const local = toLocal(e.world);
      const n = path.subpaths[drag.ref.sp].nodes[drag.ref.i];
      if (drag.kind === 'node') {
        const dx = local.x - drag.startLocal.x;
        const dy = local.y - drag.startLocal.y;
        const o = drag.orig;
        n.p = { x: o.p.x + dx, y: o.p.y + dy };
        // Rungs attached to this rail node move with it.
        rungs = rungsAtDragStart.map((r) => r.map((q) => (near(q, o.p) ? { ...n.p } : q)) as [Point, Point]);
        if (o.h_in) n.h_in = { x: o.h_in.x + dx, y: o.h_in.y + dy };
        if (o.h_out) n.h_out = { x: o.h_out.x + dx, y: o.h_out.y + dy };
      } else {
        n[drag.which] = local;
        const other = drag.which === 'h_in' ? 'h_out' : 'h_in';
        if (n.kind !== 'corner' && !e.alt) {
          const vx = n.p.x - local.x;
          const vy = n.p.y - local.y;
          const vl = Math.hypot(vx, vy) || 1;
          const ol = n.kind === 'symmetric' ? vl : n[other] ? dist(n.p, n[other]!) : vl;
          n[other] = { x: n.p.x + (vx / vl) * ol, y: n.p.y + (vy / vl) * ol };
        } else if (e.alt) n.kind = 'corner';
      }
      changed = true;
      publish();
      previewNow();
    },
    up() {
      const d = drag;
      drag = null;
      if (d && changed) void commit(d.kind === 'node' ? 'cmd.moveNode' : 'cmd.moveHandle');
    },
    key(e) {
      if (e.key === 'Escape') {
        if (drag) ctx.controller.cancelPreview();
        drag = null;
        if (active) {
          active = null;
          publish();
        } else ctx.controller.setTool('select');
        return true;
      }
      if ((e.key === 'Delete' || e.key === 'Backspace') && active) return deleteActive();
      if ((e.key === 'c' || e.key === 'C') && !e.ctrlKey && !e.metaKey && active) return toggleKind();
      return false;
    },
    cancel() {
      if (drag) ctx.controller.cancelPreview();
      drag = null;
      active = null;
      publish();
    },
    dispose() {
      unsub?.();
      unsub = null;
      ctx.store.setState({ toolPreview: null });
    },
  };
}
