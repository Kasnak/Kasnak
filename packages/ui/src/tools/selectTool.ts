// Select / move / scale / rotate tool, plus the on-canvas fill-angle handle and marquee.

import type { Affine, ObjectId, Point } from '@kasnak/engine-api';
import {
  clamp,
  dist,
  normalizeDeg,
  rectContainsPoint,
  rectFromPoints,
  rotation,
  scaling,
  snapAngle,
  translation,
} from '../lib/geometry';
import { withWorldTransform } from '../lib/objects';
import { worldToScreen } from '../lib/view';
import {
  pinnedObject,
  stateAngleHandle,
  angleObject,
  handleCursor,
  handlePoints,
  HANDLE_HIT_PX,
  oppositeHandle,
  selectionBox,
  type HandleId,
} from './handles';
import type { CanvasPointer, Tool, ToolContext } from './types';

const DRAG_THRESHOLD_PX = 3;

type Mode =
  | { kind: 'idle' }
  | {
      kind: 'pending';
      start: CanvasPointer;
      inside: boolean;
      hit: ObjectId | null | undefined; // undefined = hit test in flight
      last: CanvasPointer;
      dragging: boolean;
    }
  | { kind: 'move'; start: Point; ids: ObjectId[]; m: Affine }
  | { kind: 'marquee'; start: Point; add: boolean }
  | { kind: 'scale'; handle: HandleId; anchor: Point; origin: Point; center: Point; ids: ObjectId[]; m: Affine }
  | { kind: 'rotate'; center: Point; startAngle: number; ids: ObjectId[]; m: Affine }
  | { kind: 'angle'; id: ObjectId; angle: number }
  | { kind: 'pin'; id: ObjectId; which: 'entry' | 'exit'; p: Point };

export function createSelectTool(ctx: ToolContext): Tool {
  let mode: Mode = { kind: 'idle' };
  let hoverBusy = false;
  let hoverQueued: Point | null = null;
  let cursor = 'default';

  const movable = (): ObjectId[] => {
    const s = ctx.state();
    const locked = new Set(s.design?.objects.filter((o) => o.locked).map((o) => o.id));
    return s.selection.filter((id) => !locked.has(id));
  };

  const screenBox = () => {
    const s = ctx.state();
    const box = selectionBox(s);
    if (!box) return null;
    return { box, min: ctx.toScreen(box.min), max: ctx.toScreen(box.max) };
  };

  const handleAt = (screen: Point): HandleId | null => {
    const sb = screenBox();
    if (!sb || movable().length === 0) return null;
    for (const h of handlePoints(sb.min, sb.max)) {
      if (dist(h.p, screen) <= HANDLE_HIT_PX) return h.id;
    }
    return null;
  };

  const angleKnobAt = (screen: Point): boolean => {
    const s = ctx.state();
    const h = stateAngleHandle(s, ctx.toScreen);
    return !!h && dist(h.knob, screen) <= HANDLE_HIT_PX + 2;
  };

  /** Pinned entry/exit marker of the single selected object under the pointer. */
  const pinAt = (screen: Point): { id: ObjectId; which: 'entry' | 'exit' } | null => {
    const s = ctx.state();
    const o = pinnedObject(s);
    if (!o) return null;
    for (const which of ['exit', 'entry'] as const) {
      const p = o[which];
      if (p && dist(ctx.toScreen(p), screen) <= HANDLE_HIT_PX) return { id: o.id, which };
    }
    return null;
  };

  const preview = (ids: ObjectId[], m: Affine) => {
    ctx.store.setState({ dragTransform: m });
    ctx.controller.previewBuild((d) => ctx.controller.buildUpdate(d, ids, (o) => withWorldTransform(o, m), ''));
  };

  const commitTransform = async (ids: ObjectId[], m: Affine, label: string) => {
    const s = ctx.state();
    const imported = s.design?.objects.filter((o) => ids.includes(o.id) && o.shape.type === 'stitches') ?? [];
    const sx = Math.hypot(m[0], m[1]);
    const sy = Math.hypot(m[2], m[3]);
    if (imported.length && (Math.abs(sx - 1) > 0.1 || Math.abs(sy - 1) > 0.1)) {
      ctx.controller.toast('warning', ctx.t('canvas.scaleImportedWarning'));
    }
    await ctx.controller.updateObjects(ids, (o) => withWorldTransform(o, m), label, { endPreview: true });
    await ctx.controller.settled();
    ctx.store.setState({ dragTransform: null });
  };

  const beginDrag = (p: Extract<Mode, { kind: 'pending' }>) => {
    const s = ctx.state();
    if (p.inside) {
      mode = { kind: 'move', start: p.start.world, ids: movable(), m: translation(0, 0) };
    } else if (p.hit) {
      const hit = p.hit;
      if (!s.selection.includes(hit)) {
        if (p.start.shift) ctx.controller.select([...s.selection, hit]);
        else ctx.controller.select([hit]);
      }
      mode = { kind: 'move', start: p.start.world, ids: movable(), m: translation(0, 0) };
    } else {
      mode = { kind: 'marquee', start: p.start.world, add: p.start.shift };
    }
    dragTo(p.last);
  };

  const dragTo = (e: CanvasPointer) => {
    switch (mode.kind) {
      case 'move': {
        let dx = e.world.x - mode.start.x;
        let dy = e.world.y - mode.start.y;
        if (e.shift) {
          if (Math.abs(dx) > Math.abs(dy)) dy = 0;
          else dx = 0;
        }
        mode.m = translation(dx, dy);
        if (mode.ids.length) preview(mode.ids, mode.m);
        break;
      }
      case 'marquee':
        ctx.store.setState({ toolPreview: { kind: 'marquee', rect: rectFromPoints(mode.start, e.world) } });
        break;
      case 'scale': {
        const { anchor, origin, handle } = mode;
        const piv = e.alt ? mode.center : anchor;
        const usesX = handle !== 'n' && handle !== 's';
        const usesY = handle !== 'e' && handle !== 'w';
        const denomX = origin.x - piv.x;
        const denomY = origin.y - piv.y;
        let sx = usesX && Math.abs(denomX) > 1e-6 ? (e.world.x - piv.x) / denomX : 1;
        let sy = usesY && Math.abs(denomY) > 1e-6 ? (e.world.y - piv.y) / denomY : 1;
        const keepAspect = e.shift !== (usesX && usesY); // corners keep aspect by default, shift frees
        if (keepAspect) {
          if (usesX && usesY) {
            const m = Math.abs(sx) > Math.abs(sy) ? sx : sy;
            sx = Math.sign(sx || 1) * Math.abs(m);
            sy = Math.sign(sy || 1) * Math.abs(m);
          } else if (usesX) sy = Math.abs(sx);
          else sx = Math.abs(sy);
        }
        sx = Math.sign(sx || 1) * clamp(Math.abs(sx), 0.02, 50);
        sy = Math.sign(sy || 1) * clamp(Math.abs(sy), 0.02, 50);
        mode.m = scaling(sx, sy, piv);
        preview(mode.ids, mode.m);
        break;
      }
      case 'rotate': {
        const a = (Math.atan2(e.world.y - mode.center.y, e.world.x - mode.center.x) * 180) / Math.PI;
        let delta = normalizeDeg(a - mode.startAngle);
        if (e.shift) delta = snapAngle(delta, 15);
        mode.m = rotation(delta, mode.center);
        preview(mode.ids, mode.m);
        break;
      }
      case 'pin':
        mode.p = e.world;
        ctx.store.setState({ dragPin: { which: mode.which, p: e.world } });
        break;
      case 'angle': {
        const s = ctx.state();
        const h = stateAngleHandle(s, ctx.toScreen);
        if (!h) break;
        let a = (Math.atan2(e.world.y - h.center.y, e.world.x - h.center.x) * 180) / Math.PI;
        a = e.shift ? snapAngle(a, 15) : Math.round(a);
        // Fill rows are symmetric: keep the angle in [0, 180).
        a = ((a % 180) + 180) % 180;
        mode.angle = a;
        const id = mode.id;
        ctx.store.setState({ dragAngle: a });
        ctx.controller.previewBuild((d) =>
          ctx.controller.buildUpdate(
            d,
            [id],
            (o) => (o.stitch.type === 'fill' ? { ...o, stitch: { ...o.stitch, angle_deg: a } } : o),
            '',
          ),
        );
        break;
      }
      default:
        break;
    }
  };

  const queueHover = (world: Point) => {
    hoverQueued = world;
    if (hoverBusy) return;
    const pump = async () => {
      hoverBusy = true;
      while (hoverQueued) {
        const p = hoverQueued;
        hoverQueued = null;
        const s = ctx.state();
        if (mode.kind !== 'idle' || !s.design || s.design.objects.length === 0) break;
        try {
          const id = await ctx.controller.engine.hitTest(p, ctx.px(5));
          if (mode.kind === 'idle') void ctx.controller.setHover(id);
        } catch {
          /* ignore */
        }
      }
      hoverBusy = false;
    };
    void pump();
  };

  const tool: Tool = {
    id: 'select',
    get cursor() {
      return cursor;
    },
    hint: () => 'hints.select',
    down(e) {
      if (e.button !== 0) return;
      const s = ctx.state();
      void ctx.controller.setHover(null);
      const pin = pinAt(e.screen);
      if (pin) {
        mode = { kind: 'pin', ...pin, p: e.world };
        return;
      }
      if (angleKnobAt(e.screen)) {
        const o = angleObject(s);
        if (o && o.stitch.type === 'fill') {
          mode = { kind: 'angle', id: o.id, angle: o.stitch.angle_deg };
          return;
        }
      }
      const h = handleAt(e.screen);
      const sb = screenBox();
      if (h && sb) {
        const pts = handlePoints(sb.min, sb.max);
        const center = { x: (sb.box.min.x + sb.box.max.x) / 2, y: (sb.box.min.y + sb.box.max.y) / 2 };
        if (h === 'rotate') {
          const a = (Math.atan2(e.world.y - center.y, e.world.x - center.x) * 180) / Math.PI;
          mode = { kind: 'rotate', center, startAngle: a, ids: movable(), m: translation(0, 0) };
        } else {
          const toWorld = (id: HandleId) => {
            const p = pts.find((x) => x.id === id)!.p;
            const v = s.view;
            return { x: (p.x - s.viewport.width / 2) / v.zoom + v.centerX, y: (p.y - s.viewport.height / 2) / v.zoom + v.centerY };
          };
          mode = {
            kind: 'scale',
            handle: h,
            anchor: toWorld(oppositeHandle(h)),
            origin: toWorld(h),
            center,
            ids: movable(),
            m: translation(0, 0),
          };
        }
        return;
      }
      const inside = !!sb && !e.shift && rectContainsPoint(sb.box, e.world, ctx.px(2)) && movable().length > 0;
      const pending: Extract<Mode, { kind: 'pending' }> = { kind: 'pending', start: e, inside, hit: undefined, last: e, dragging: false };
      mode = pending;
      ctx.controller.engine
        .hitTest(e.world, ctx.px(5))
        .catch(() => null)
        .then((hit) => {
          if (mode !== pending) return;
          pending.hit = hit;
          if (pending.dragging && !pending.inside) beginDrag(pending);
        });
    },
    move(e) {
      if (mode.kind === 'idle') {
        const h = handleAt(e.screen);
        cursor = angleKnobAt(e.screen) || pinAt(e.screen) ? 'grab' : h ? handleCursor(h) : 'default';
        queueHover(e.world);
        return;
      }
      if (mode.kind === 'pending') {
        mode.last = e;
        if (!mode.dragging && dist(e.screen, mode.start.screen) >= DRAG_THRESHOLD_PX) {
          mode.dragging = true;
          if (mode.inside || mode.hit !== undefined) beginDrag(mode);
        }
        return;
      }
      dragTo(e);
    },
    up(e) {
      const m = mode;
      mode = { kind: 'idle' };
      const s = ctx.state();
      switch (m.kind) {
        case 'pending': {
          const finish = (hit: ObjectId | null) => {
            if (hit) {
              if (e.shift) ctx.controller.toggleSelect(hit);
              else ctx.controller.select([hit]);
            } else if (!e.shift) ctx.controller.select([]);
          };
          if (m.hit !== undefined) finish(m.hit);
          else
            void ctx.controller.engine
              .hitTest(m.start.world, ctx.px(5))
              .catch(() => null)
              .then(finish);
          break;
        }
        case 'move':
        case 'scale':
        case 'rotate': {
          const moved = m.m.some((v, i) => Math.abs(v - [1, 0, 0, 1, 0, 0][i]) > 1e-9);
          if (!moved || m.ids.length === 0) {
            ctx.controller.cancelPreview();
            break;
          }
          const label = ctx.t(m.kind === 'move' ? 'cmd.move' : m.kind === 'scale' ? 'cmd.scale' : 'cmd.rotate');
          void commitTransform(m.ids, m.m, label);
          break;
        }
        case 'marquee': {
          ctx.store.setState({ toolPreview: null });
          const rect = rectFromPoints(m.start, e.world);
          void ctx.controller.engine
            .objectsInRect(rect)
            .catch(() => [] as ObjectId[])
            .then((ids) => {
              const locked = new Set(s.design?.objects.filter((o) => o.locked || !o.visible).map((o) => o.id));
              const hits = ids.filter((id) => !locked.has(id));
              ctx.controller.select(m.add ? [...ctx.state().selection, ...hits] : hits);
            });
          break;
        }
        case 'pin': {
          const { id, which, p } = m;
          ctx.store.setState({ dragPin: null });
          void ctx.controller.updateObjects([id], (o) => ({ ...o, [which]: p }), ctx.t('cmd.entry'));
          break;
        }
        case 'angle': {
          const id = m.id;
          const a = m.angle;
          void (async () => {
            await ctx.controller.updateObjects(
              [id],
              (o) => (o.stitch.type === 'fill' ? { ...o, stitch: { ...o.stitch, angle_deg: a } } : o),
              ctx.t('cmd.fillAngle'),
              { endPreview: true },
            );
            ctx.store.setState({ dragAngle: null });
          })();
          break;
        }
        default:
          break;
      }
    },
    doubleClick(e) {
      void ctx.controller.engine
        .hitTest(e.world, ctx.px(5))
        .catch(() => null)
        .then((hit) => {
          if (!hit) return;
          const o = ctx.state().design?.objects.find((x) => x.id === hit);
          if (!o) return;
          ctx.controller.select([hit]);
          if (o.shape.type === 'text') ctx.store.setState({ focusField: 'text' });
          else if (o.shape.type === 'path' && !o.locked) ctx.controller.setTool('nodes');
        });
    },
    key(e) {
      const ids = movable();
      const arrows: Record<string, [number, number]> = {
        ArrowLeft: [-1, 0],
        ArrowRight: [1, 0],
        ArrowUp: [0, -1],
        ArrowDown: [0, 1],
      };
      const dir = arrows[e.key];
      if (dir && ids.length && !e.ctrlKey && !e.metaKey) {
        const step = e.shiftKey ? 5 : 0.5;
        const m = translation(dir[0] * step, dir[1] * step);
        void ctx.controller.updateObjects(ids, (o) => withWorldTransform(o, m), ctx.t('cmd.nudge'));
        return true;
      }
      return false;
    },
    cancel() {
      if (mode.kind === 'move' || mode.kind === 'scale' || mode.kind === 'rotate' || mode.kind === 'angle') {
        ctx.controller.cancelPreview();
      }
      mode = { kind: 'idle' };
      ctx.store.setState({ toolPreview: null, dragTransform: null, dragAngle: null, dragPin: null });
    },
  };
  return tool;
}

/** Screen-space selection box helper used by tests. */
export function screenSelectionBox(ctx: ToolContext) {
  const s = ctx.state();
  const box = selectionBox(s);
  if (!box) return null;
  return { min: worldToScreen(s.view, s.viewport, box.min), max: worldToScreen(s.view, s.viewport, box.max) };
}
