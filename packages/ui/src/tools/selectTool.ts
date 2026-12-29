// Select / move / scale / rotate tool, plus the on-canvas fill-angle handle and marquee.
// K1 (ui-canvas): magnetic snapping while moving / scaling (tools/snap.ts; Alt = free, Ctrl when
// scaling), guides (drag on empty canvas, double-click to type), lasso (Alt-drag on empty canvas)
// and crossing line (Ctrl+Alt-drag), Alt-click walks down stacked objects (with a chooser), and
// corner-radius handles on a selected rectangle (drag = all corners, Alt = one).

import type { Affine, Backdrop, ObjectId, Point } from '@kasnak/engine-api';
import { backdropContains, moveBackdrop, resizeBackdrop, rotateBackdrop } from '../lib/backdrop';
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
import { normalizeStitchAngle, objectAngle, withAngle, withWorldTransform } from '../lib/objects';
import { worldToScreen } from '../lib/view';
import {
  backdropHandles,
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
import { cmdLabel } from '../app/labels';
import type { Rect } from '@kasnak/engine-api';
import { showSnapHint, snapBox, snapPoint } from './snap';
import { endGuideDrag, guideAt, moveGuideDrag, startGuideDrag, type GuideDrag } from './guides';
import { radiusFromPointer, radiusHandles, selectedRoundedRect, withRadius, type SelectedRoundedRect } from './roundedRect';
import { nextInStack, objectsByStroke, objectsUnder } from './lasso';
import type { MarksPreview } from './marks';
// shaping builders: rotation centre, copies on release (Ctrl: move, Alt / Ctrl: turn), Transform again
import { commitTransform as commitWithMemory, pivotOf, pivotRadiusPx, pivotShown, pivotTarget, setPivot, togglePivotShown } from '../builders/transform';
import { reach } from '../lib/fingers';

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
      /** A guide under the press (dragged when no object is hit). */
      guide: number | null;
    }
  | { kind: 'move'; start: Point; ids: ObjectId[]; m: Affine; box: Rect | null }
  | { kind: 'marquee'; start: Point; add: boolean }
  | { kind: 'scale'; handle: HandleId; anchor: Point; origin: Point; center: Point; ids: ObjectId[]; m: Affine; box: Rect; piv: Point }
  | { kind: 'rotate'; center: Point; startAngle: number; ids: ObjectId[]; m: Affine; box: Rect; pivoted: boolean; start: Point }
  | { kind: 'skew'; axis: 'x' | 'y'; start: Point; anchor: Point; origin: Point; center: Point; ids: ObjectId[]; m: Affine; box: Rect; piv: Point }
  | { kind: 'pivot'; moved: boolean }
  | { kind: 'angle'; id: ObjectId; angle: number; moved: boolean }
  | { kind: 'pin'; id: ObjectId; which: 'entry' | 'exit'; p: Point }
  | { kind: 'backdrop'; op: 'move' | 'resize' | 'rotate'; start: Point; orig: Backdrop; corner: number; startAngle: number; cur: Backdrop; moved: boolean }
  // K1
  | { kind: 'guide'; drag: GuideDrag }
  | { kind: 'radius'; rr: SelectedRoundedRect; corner: number; r: number; moved: boolean }
  | { kind: 'stroke'; points: Point[]; crossing: boolean; add: boolean };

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
    // Inside a small box a finger means "move": the handles reach in no further than a quarter of it.
    const inside = screen.x > sb.min.x && screen.x < sb.max.x && screen.y > sb.min.y && screen.y < sb.max.y;
    const quarter = Math.min(sb.max.x - sb.min.x, sb.max.y - sb.min.y) / 4;
    let best = inside ? Math.min(reach(HANDLE_HIT_PX), Math.max(HANDLE_HIT_PX, quarter)) : reach(HANDLE_HIT_PX);
    let id: HandleId | null = null;
    for (const h of handlePoints(sb.min, sb.max)) {
      const d = dist(h.p, screen);
      if (d < best || (d === best && !id)) {
        best = d;
        id = h.id;
      }
    }
    return id;
  };

  const angleKnobAt = (screen: Point): boolean => {
    const s = ctx.state();
    const h = stateAngleHandle(s, ctx.toScreen);
    return !!h && dist(h.knob, screen) <= reach(HANDLE_HIT_PX) + 2;
  };

  /** The rotation-centre target under the pointer. */
  const pivotAt = (screen: Point): boolean => {
    const s = ctx.state();
    if (!movable().length) return false;
    const pt = pivotTarget(s, pivotOf(ctx.controller, s), pivotShown(ctx.controller, s), ctx.toScreen);
    return !!pt && dist(pt.screen, screen) <= pivotRadiusPx(s);
  };

  /** Pinned entry/exit marker of the single selected object under the pointer. */
  const pinAt = (screen: Point): { id: ObjectId; which: 'entry' | 'exit' } | null => {
    const s = ctx.state();
    const o = pinnedObject(s);
    if (!o) return null;
    for (const which of ['exit', 'entry'] as const) {
      const p = o[which];
      if (p && dist(ctx.toScreen(p), screen) <= reach(HANDLE_HIT_PX)) return { id: o.id, which };
    }
    return null;
  };

  // ----- tracing image (D-36): unlocked → corners resize, knob rotates, empty drags inside move it
  const editableBackdrop = (): Backdrop | null => {
    const b = ctx.state().design?.backdrop;
    return b && b.visible && !b.locked ? b : null;
  };
  const backdropHandleAt = (screen: Point): { op: 'resize' | 'rotate'; corner: number } | null => {
    const h = backdropHandles(ctx.state(), ctx.toScreen);
    if (!h) return null;
    if (dist(h.knob, screen) <= reach(HANDLE_HIT_PX) + 2) return { op: 'rotate', corner: 0 };
    const i = h.corners.findIndex((c) => dist(c, screen) <= reach(HANDLE_HIT_PX));
    return i >= 0 ? { op: 'resize', corner: i } : null;
  };
  const startBackdrop = (op: 'move' | 'resize' | 'rotate', at: Point, corner = 0) => {
    const b = editableBackdrop();
    if (!b) return false;
    const startAngle = (Math.atan2(at.y - b.center.y, at.x - b.center.x) * 180) / Math.PI;
    mode = { kind: 'backdrop', op, start: at, orig: b, corner, startAngle, cur: b, moved: false };
    return true;
  };

  const preview = (ids: ObjectId[], m: Affine) => {
    ctx.store.setState({ dragTransform: m });
    ctx.controller.previewBuild((d) => ctx.controller.buildUpdate(d, ids, (o) => withWorldTransform(o, m), ''));
  };

  const commitTransform = async (ids: ObjectId[], m: Affine, label: string, opts: { copy: boolean; box: Rect | null; ref: Point | null }) => {
    await commitWithMemory(ctx.controller, ids, m, label, opts);
    await ctx.controller.settled();
    ctx.store.setState({ dragTransform: null });
  };

  const beginDrag = (p: Extract<Mode, { kind: 'pending' }>) => {
    const s = ctx.state();
    if (p.inside) {
      mode = { kind: 'move', start: p.start.world, ids: movable(), m: translation(0, 0), box: selectionBox(ctx.state()) };
    } else if (p.hit) {
      const hit = p.hit;
      if (!s.selection.includes(hit)) {
        if (p.start.shift) ctx.controller.select([...s.selection, hit]);
        else ctx.controller.select([hit]);
      }
      mode = { kind: 'move', start: p.start.world, ids: movable(), m: translation(0, 0), box: selectionBox(ctx.state()) };
    } else if (p.guide !== null) {
      const drag = startGuideDrag(ctx, p.guide);
      if (drag) mode = { kind: 'guide', drag };
    } else if (p.start.alt) {
      // SE-02: Alt-drag = lasso, Ctrl+Alt-drag = crossing line
      mode = { kind: 'stroke', points: [p.start.world], crossing: p.start.mod, add: p.start.shift };
    } else {
      const b = editableBackdrop();
      if (!(b && backdropContains(b, p.start.world) && startBackdrop('move', p.start.world))) {
        mode = { kind: 'marquee', start: p.start.world, add: p.start.shift };
      }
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
        // CV-06: the moved box snaps to guides, other objects, the hoop and the grid (Alt = free)
        if (mode.box) {
          const moved = { min: { x: mode.box.min.x + dx, y: mode.box.min.y + dy }, max: { x: mode.box.max.x + dx, y: mode.box.max.y + dy } };
          const sn = snapBox(ctx, moved, { bypass: e.alt, exclude: new Set(mode.ids) });
          if (!(e.shift && dy === 0)) dy += sn.dy;
          if (!(e.shift && dx === 0)) dx += sn.dx;
          showSnapHint(ctx, sn.hint);
        }
        mode.m = translation(dx, dy);
        if (mode.ids.length) preview(mode.ids, mode.m);
        break;
      }
      case 'pivot': {
        // the rotation centre snaps to anchors, centres and guides (Alt = free)
        const r = snapPoint(ctx, e.world, { bypass: e.alt });
        showSnapHint(ctx, r.hint);
        setPivot(ctx.controller, r.p);
        mode.moved = true;
        break;
      }
      case 'guide':
        mode.drag = moveGuideDrag(ctx, mode.drag, e.world, e.screen, { alt: e.alt, shift: e.shift });
        break;
      case 'radius': {
        mode.r = radiusFromPointer(mode.rr, mode.corner, e.world);
        if (e.shift) mode.r = Math.round(mode.r * 2) / 2;
        mode.moved = true;
        const o = withRadius(mode.rr, mode.r, e.alt ? mode.corner : null);
        ctx.controller.preview({ type: 'update_object', object: o });
        break;
      }
      case 'stroke': {
        const last = mode.points[mode.points.length - 1];
        if (dist(ctx.toScreen(last), e.screen) >= 3) mode.points.push(e.world);
        const marks: MarksPreview = { kind: 'marks', polylines: [{ points: mode.points.slice(), closed: !mode.crossing, cls: mode.crossing ? 'k-mark-crossing' : 'k-mark-lasso' }] };
        ctx.store.setState({ toolPreview: marks });
        break;
      }
      case 'marquee':
        ctx.store.setState({ toolPreview: { kind: 'marquee', rect: rectFromPoints(mode.start, e.world) } });
        break;
      case 'scale': {
        const { anchor, origin, handle } = mode;
        const piv = e.alt ? mode.center : anchor;
        mode.piv = piv;
        const usesX = handle !== 'n' && handle !== 's';
        const usesY = handle !== 'e' && handle !== 'w';
        // CV-06: the dragged handle snaps (Alt scales from the centre here, so Ctrl = free)
        const sn = snapPoint(ctx, e.world, { bypass: e.mod, exclude: new Set(mode.ids), axes: usesX && usesY ? 'xy' : usesX ? 'x' : 'y' });
        showSnapHint(ctx, sn.hint);
        e = { ...e, world: sn.p };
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
      case 'skew': {
        const piv = e.alt ? mode.center : mode.anchor;
        mode.piv = piv;
        if (mode.axis === 'x') {
          const span = mode.origin.y - piv.y;
          const k = Math.abs(span) > 1e-6 ? (e.world.x - mode.start.x) / span : 0;
          mode.m = [1, 0, k, 1, -k * piv.y, 0];
        } else {
          const span = mode.origin.x - piv.x;
          const k = Math.abs(span) > 1e-6 ? (e.world.y - mode.start.y) / span : 0;
          mode.m = [1, k, 0, 1, 0, -k * piv.x];
        }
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
      case 'backdrop': {
        const o = mode.orig;
        let next: Backdrop;
        if (mode.op === 'move') {
          let dx = e.world.x - mode.start.x;
          let dy = e.world.y - mode.start.y;
          if (e.shift) {
            if (Math.abs(dx) > Math.abs(dy)) dy = 0;
            else dx = 0;
          }
          next = moveBackdrop(o, dx, dy);
        } else if (mode.op === 'resize') next = resizeBackdrop(o, mode.corner, e.world, e.shift);
        else next = rotateBackdrop(o, mode.startAngle, o.rotation_deg, e.world, e.shift);
        mode.cur = next;
        mode.moved = true;
        ctx.store.setState({ backdropDrag: next });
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
        // Within ±3° of 0 / 45 / 90 / 135 it snaps (UX F19).
        if (!e.shift) {
          const q = Math.round(a / 45) * 45;
          if (Math.abs(a - q) <= 3) a = q;
        }
        // Stitch rows / columns are symmetric: keep the angle in [0, 180).
        a = normalizeStitchAngle(a);
        mode.angle = a;
        mode.moved = true;
        const id = mode.id;
        ctx.store.setState({ dragAngle: a });
        ctx.controller.previewBuild((d) => ctx.controller.buildUpdate(d, [id], (o) => withAngle(o, a), ''));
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
          const id = await ctx.controller.hitTest(p, ctx.px(reach(5)));
          if (mode.kind === 'idle') void ctx.controller.setHover(id);
        } catch {
          /* ignore */
        }
      }
      hoverBusy = false;
    };
    void pump();
  };

  /** IN-02: corner-radius handle of a selected rectangle under the pointer. */
  const radiusHandleAt = (screen: Point): { rr: SelectedRoundedRect; corner: number } | null => {
    const rr = selectedRoundedRect(ctx.state());
    if (!rr) return null;
    const h = radiusHandles(rr, ctx.toScreen).find((x) => dist(x.screen, screen) <= reach(HANDLE_HIT_PX) - 2);
    return h ? { rr, corner: h.corner } : null;
  };

  /** SE-04: select the next object down the stack under the pointer and offer a chooser. */
  const stackPick = async (e: CanvasPointer) => {
    const stack = await objectsUnder(ctx, e.world, ctx.px(reach(5)));
    const s = ctx.state();
    const cur = s.selection.length === 1 ? s.selection[0] : null;
    const next = nextInStack(stack, cur);
    if (!next) {
      if (!e.shift) ctx.controller.select([]);
      return;
    }
    if (e.shift) ctx.controller.toggleSelect(next);
    else ctx.controller.select([next], { exact: true });
    ctx.store.setState({ stackChooser: stack.length > 1 ? { at: e.screen, ids: stack } : null });
  };

  const tool: Tool = {
    id: 'select',
    get cursor() {
      return cursor;
    },
    hint: () => (ctx.state().selection.length ? 'builders.hints.select' : 'hints.select'),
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
        if (o) {
          // Automatic satin / text: dragging the handle switches to a fixed angle.
          mode = { kind: 'angle', id: o.id, angle: objectAngle(o) ?? 0, moved: false };
          return;
        }
      }
      if (pivotAt(e.screen)) {
        mode = { kind: 'pivot', moved: false };
        return;
      }
      const h = handleAt(e.screen);
      const sb = screenBox();
      if (h && sb) {
        const pts = handlePoints(sb.min, sb.max);
        const center = { x: (sb.box.min.x + sb.box.max.x) / 2, y: (sb.box.min.y + sb.box.max.y) / 2 };
        if (h === 'rotate') {
          // around the moved rotation centre, if any
          const pv = pivotOf(ctx.controller, s);
          const at = pv ?? center;
          const a = (Math.atan2(e.world.y - at.y, e.world.x - at.x) * 180) / Math.PI;
          mode = { kind: 'rotate', center: at, startAngle: a, ids: movable(), m: translation(0, 0), box: sb.box, pivoted: !!pv, start: e.world };
        } else if (s.handleMode === 'skew' && (h === 'n' || h === 's' || h === 'e' || h === 'w')) {
          // Skew: dragging the top/bottom edge slants horizontally, left/right vertically,
          // around the opposite edge (Alt: around the centre).
          const b = sb.box;
          const axis = h === 'n' || h === 's' ? 'x' : 'y';
          const origin = { x: h === 'w' ? b.min.x : b.max.x, y: h === 'n' ? b.min.y : b.max.y };
          const anchor = { x: h === 'w' ? b.max.x : b.min.x, y: h === 'n' ? b.max.y : b.min.y };
          mode = { kind: 'skew', axis, start: e.world, anchor, origin, center, ids: movable(), m: translation(0, 0), box: b, piv: anchor };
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
            box: sb.box,
            piv: toWorld(oppositeHandle(h)),
          };
        }
        return;
      }
      const rh = radiusHandleAt(e.screen);
      if (rh) {
        mode = { kind: 'radius', rr: rh.rr, corner: rh.corner, r: rh.rr.rect.radii[rh.corner], moved: false };
        return;
      }
      const bh = backdropHandleAt(e.screen);
      if (bh && startBackdrop(bh.op, e.world, bh.corner)) return;
      if (s.stackChooser) ctx.store.setState({ stackChooser: null });
      const inside = !!sb && !e.shift && !e.alt && rectContainsPoint(sb.box, e.world, ctx.px(2)) && movable().length > 0;
      const pending: Extract<Mode, { kind: 'pending' }> = { kind: 'pending', start: e, inside, hit: undefined, last: e, dragging: false, guide: guideAt(ctx, e.screen) };
      mode = pending;
      void ctx.controller
        .hitTest(e.world, ctx.px(reach(5)))
        .then((hit) => {
          if (mode !== pending) return;
          pending.hit = hit;
          if (pending.dragging && !pending.inside) beginDrag(pending);
        });
    },
    move(e) {
      if (mode.kind === 'idle') {
        const h = handleAt(e.screen);
        const overKnob = angleKnobAt(e.screen);
        if (overKnob !== ctx.state().angleHover) ctx.store.setState({ angleHover: overKnob });
        const bh = h ? null : backdropHandleAt(e.screen);
        const b = editableBackdrop();
        cursor =
          pivotAt(e.screen)
            ? 'move'
            : angleKnobAt(e.screen) || pinAt(e.screen) || bh?.op === 'rotate'
            ? 'grab'
            : h
              ? handleCursor(h, ctx.state().handleMode)
              : bh
                ? bh.corner % 2 === 0
                  ? 'nwse-resize'
                  : 'nesw-resize'
                : b && !ctx.state().hover && backdropContains(b, e.world)
                  ? 'move'
                  : radiusHandleAt(e.screen)
                    ? 'nwse-resize'
                    : (() => {
                        const gi = ctx.state().hover ? null : guideAt(ctx, e.screen);
                        const g = gi === null ? null : ctx.state().design?.guides?.[gi];
                        return g ? (g.orientation === 'vertical' ? 'col-resize' : 'row-resize') : 'default';
                      })();
        queueHover(e.world);
        return;
      }
      if (mode.kind === 'pending') {
        mode.last = e;
        if (!mode.dragging && dist(e.screen, mode.start.screen) >= reach(DRAG_THRESHOLD_PX)) {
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
          if (m.start.alt && !m.start.mod) {
            // SE-04: Alt-click walks down the objects under the pointer
            void stackPick(m.start);
            break;
          }
          const finish = (hit: ObjectId | null) => {
            if (hit) {
              if (e.shift) ctx.controller.toggleSelect(hit);
              else ctx.controller.select([hit]);
            } else if (!e.shift) ctx.controller.select([]);
          };
          if (m.hit !== undefined) finish(m.hit);
          else
            void ctx.controller.hitTest(m.start.world, ctx.px(reach(5))).then(finish);
          break;
        }
        case 'guide':
          void endGuideDrag(ctx, m.drag);
          break;
        case 'pivot':
          showSnapHint(ctx, null);
          break;
        case 'radius': {
          if (!m.moved) break;
          const o = withRadius(m.rr, m.r, e.alt ? m.corner : null);
          void ctx.controller.updateObjects([o.id], () => o, cmdLabel('canvasK1.cmd_cornerRadius'), { endPreview: true });
          break;
        }
        case 'stroke': {
          ctx.store.setState({ toolPreview: null });
          const pts = [...m.points, e.world];
          const add = m.add;
          void objectsByStroke(ctx, pts, m.crossing).then((ids) => ctx.controller.select(add ? [...new Set([...ctx.state().selection, ...ids])] : ids));
          break;
        }
        case 'move':
        case 'scale':
        case 'skew':
        case 'rotate': {
          showSnapHint(ctx, null);
          const moved = m.m.some((v, i) => Math.abs(v - [1, 0, 0, 1, 0, 0][i]) > 1e-9);
          if (!moved || m.ids.length === 0) {
            ctx.controller.cancelPreview();
            // a click on the rotate handle shows / hides the rotation-centre target
            if (m.kind === 'rotate' && dist(ctx.toScreen(m.start), e.screen) < reach(DRAG_THRESHOLD_PX)) togglePivotShown(ctx.controller);
            break;
          }
          // Ctrl on release leaves a moved copy (Alt already means "no snapping" there); a turn leaves a copy with Alt
          // or Ctrl. Remembered for Transform again.
          const copy = m.kind === 'move' ? e.mod : m.kind === 'rotate' && (e.alt || e.mod);
          const label = copy
            ? cmdLabel(m.kind === 'move' ? 'builders.cmd.moveCopy' : 'builders.cmd.rotateCopy')
            : cmdLabel(m.kind === 'move' ? 'cmd.move' : m.kind === 'scale' ? 'cmd.scale' : m.kind === 'skew' ? 'cmd.skew' : 'cmd.rotate');
          const ref = m.kind === 'move' ? null : m.kind === 'rotate' ? (m.pivoted ? null : m.center) : m.piv;
          void commitTransform(m.ids, m.m, label, { copy, box: m.box, ref });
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
        case 'backdrop': {
          if (!m.moved) {
            ctx.store.setState({ backdropDrag: null });
            break;
          }
          const next = m.cur;
          void ctx.controller.setBackdrop(next, cmdLabel('cmd.backdropAdjust')).then(() => ctx.store.setState({ backdropDrag: null }));
          break;
        }
        case 'pin': {
          const { id, which, p } = m;
          ctx.store.setState({ dragPin: null });
          void ctx.controller.updateObjects([id], (o) => ({ ...o, [which]: p }), cmdLabel('cmd.entry'));
          break;
        }
        case 'angle': {
          const id = m.id;
          const a = m.angle;
          if (!m.moved) {
            ctx.store.setState({ dragAngle: null });
            break;
          }
          void (async () => {
            await ctx.controller.updateObjects([id], (o) => withAngle(o, a), cmdLabel('cmd.stitchAngle'), { endPreview: true });
            ctx.store.setState({ dragAngle: null });
          })();
          break;
        }
        default:
          break;
      }
    },
    doubleClick(e) {
      // double-click the rotation centre: back to the middle
      if (pivotAt(e.screen)) {
        setPivot(ctx.controller, null);
        return;
      }
      void ctx.controller
        .hitTest(e.world, ctx.px(reach(5)))
        .then((hit) => {
          if (!hit) {
            // CV-05: double-click a guide to type its position
            const gi = guideAt(ctx, e.screen);
            if (gi !== null) ctx.store.setState({ guideEdit: gi });
            return;
          }
          const o = ctx.state().design?.objects.find((x) => x.id === hit);
          if (!o) return;
          // ui-arrange (groups, AR-08): the first double-click on a group member enters the group
          if (ctx.controller.enterGroupAt(hit)) return;
          ctx.controller.select([hit]);
          // Text on a straight line / arc: edit its words; everything else (paths, satin columns,
          // text on a path, stitch-only objects): Reshape.
          if (o.shape.type === 'text' && o.shape.baseline.type !== 'path') ctx.store.setState({ focusField: 'text' });
          else if (!o.locked) ctx.controller.setTool('nodes');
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
      if (dir && ids.length && !e.ctrlKey && !e.metaKey && !e.altKey) {
        const step = e.shiftKey ? 5 : 0.5;
        const m = translation(dir[0] * step, dir[1] * step);
        void ctx.controller.updateObjects(ids, (o) => withWorldTransform(o, m), cmdLabel('cmd.nudge'));
        return true;
      }
      return false;
    },
    cancel() {
      if (mode.kind === 'move' || mode.kind === 'scale' || mode.kind === 'skew' || mode.kind === 'rotate' || mode.kind === 'angle') {
        ctx.controller.cancelPreview();
      }
      if (mode.kind === 'radius' && mode.moved) ctx.controller.cancelPreview();
      mode = { kind: 'idle' };
      ctx.store.setState({ toolPreview: null, dragTransform: null, dragAngle: null, dragPin: null, backdropDrag: null, guideDrag: null, snapHint: null });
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
