// ui-lettering (K4) — Envelope (LT-11, AR-21): the selected object's envelope as eight control
// points on the canvas (top curve 0–3, bottom curve 4–7) with the warped frame.
//   drag a point     reshape (live preview, one undo step "Envelope"); Shift also moves its
//                    left–right partner symmetrically
//   click a point    select it; arrows nudge 1 % of the box (Shift 5 %)
//   Delete           remove the envelope; Enter / Esc leave
// Presets and "Remove envelope" are in the options chip (lettering/LetteringChip.tsx).

import type { Envelope, KObject, Point, Rect } from '@kasnak/engine-api';
import { cmdLabel } from '../app/labels';
import { applyAffine, dist, IDENTITY_AFFINE, invert } from '../lib/geometry';
import type { MarksPreview } from './marks';
import type { CanvasPointer, Tool, ToolContext, ToolMenuItem } from './types';
import { canEnvelope, controlPoints, envelopeFrame, identityEnvelope, moveControl, roundEnvelope, shapeBox, toNormalized } from '../lettering/envelope';
import { layoutKey } from '../lettering/layout';
import { textBox } from '../lettering/glyphFeed';
import { setEnvelope, singleObject } from '../lettering/commands';
import { reach } from '../lib/fingers';

const HIT_PX = 9;
const DRAG_PX = 3;
const NUDGE_COMMIT_MS = 450;

export function createEnvelopeTool(ctx: ToolContext): Tool {
  let objId: string | null = null;
  let box: Rect | null = null;
  let boxFor = '';
  let status: 'none' | 'loading' | 'ready' | 'unavailable' = 'none';
  let env: Envelope = identityEnvelope();
  let selected: number | null = null;
  let hover: number | null = null;
  let drag: { i: number; start: Point; orig: Envelope; moved: boolean } | null = null;
  let unsub: (() => void) | null = null;
  let nudgeTimer: ReturnType<typeof setTimeout> | null = null;
  let gen = 0;

  const target = (): KObject | null => {
    const o = singleObject(ctx.state());
    return o && canEnvelope(o) ? o : null;
  };

  const boxKey = (o: KObject) => (o.shape.type === 'text' ? `t|${o.id}|${layoutKey(o.shape)}|${JSON.stringify(o.shape.glyph_overrides ?? [])}|${JSON.stringify(o.shape.baseline)}` : `s|${o.id}|${JSON.stringify(o.shape)}`);

  const load = () => {
    const o = target();
    if (!o) {
      objId = null;
      box = null;
      status = 'none';
      publish();
      return;
    }
    if (objId !== o.id) selected = null;
    objId = o.id;
    if (!drag && nudgeTimer === null) env = o.envelope ? structuredClone(o.envelope) : identityEnvelope();
    const key = boxKey(o);
    if (key === boxFor && box) {
      publish();
      return;
    }
    boxFor = key;
    if (o.shape.type !== 'text') {
      box = shapeBox(o);
      status = box ? 'ready' : 'unavailable';
      publish();
      return;
    }
    status = 'loading';
    publish();
    const my = ++gen;
    // ui-k45 (glyphLayout): the engine's letter placements when it has them, else measured
    void textBox(ctx.controller, o).then((b) => {
      if (my !== gen) return;
      box = b;
      status = box ? 'ready' : 'unavailable';
      publish();
    });
  };

  const objectNow = (): KObject | null => ctx.state().design?.objects.find((x) => x.id === objId) ?? null;

  const points = (): Point[] => {
    const o = objectNow();
    return o && box ? controlPoints(env, box, o.transform ?? IDENTITY_AFFINE) : [];
  };

  const publish = () => {
    const s = ctx.state();
    const o = objectNow();
    if (!objId || !o) {
      if (s.toolPreview !== null) ctx.store.setState({ toolPreview: null });
      return;
    }
    const marks: MarksPreview = { kind: 'marks', dots: [], lines: [], polylines: [], labels: [] };
    if (box) {
      const m = o.transform ?? IDENTITY_AFFINE;
      marks.polylines!.push({ points: envelopeFrame(env, box, m), closed: true, cls: 'k-envelope-frame' });
      const pts = points();
      for (const [a, b] of [
        [0, 1],
        [2, 3],
        [4, 5],
        [6, 7],
      ])
        marks.lines!.push({ a: pts[a], b: pts[b], cls: 'k-envelope-arm' });
      pts.forEach((p, i) => {
        const corner = i % 4 === 0 || i % 4 === 3;
        marks.dots!.push({ p, cls: `k-envelope-point${corner ? ' corner' : ''}${selected === i ? ' selected' : ''}${hover === i ? ' hover' : ''}`, r: corner ? 5 : 4.5, shape: corner ? 'square' : 'circle' });
      });
    } else {
      const b = s.bounds[o.id];
      if (b) marks.labels!.push({ p: { x: b.min.x, y: b.max.y }, text: ctx.t(status === 'loading' ? 'lettering.letters.measuring' : 'lettering.envelope.unavailable'), cls: 'k-letter-note' });
    }
    ctx.store.setState({ toolPreview: marks });
  };

  const hit = (screen: Point): number | null => {
    let best: number | null = null;
    let bd = reach(HIT_PX);
    points().forEach((p, i) => {
      const d = dist(ctx.toScreen(p), screen);
      if (d < bd) {
        bd = d;
        best = i;
      }
    });
    return best;
  };

  const local = (o: KObject, world: Point): Point => applyAffine(invert(o.transform ?? IDENTITY_AFFINE) ?? IDENTITY_AFFINE, world);

  const previewEnv = (e: Envelope) => {
    const o = objectNow();
    if (!o) return;
    env = e;
    publish();
    ctx.controller.preview({ type: 'update_object', object: { ...o, envelope: roundEnvelope(e) } });
  };

  const commit = () => {
    const id = objId;
    if (!id) return;
    void setEnvelope(ctx.controller, [id], env);
  };

  const flushNudge = () => {
    if (nudgeTimer === null) return;
    clearTimeout(nudgeTimer);
    nudgeTimer = null;
    commit();
  };

  const leave = () => {
    flushNudge();
    ctx.controller.setTool('select');
    return true;
  };

  function down(e: CanvasPointer) {
    if (e.button !== 0) return;
    flushNudge();
    const o = target();
    if (!o) {
      void ctx.controller.hitTest(e.world, ctx.px(reach(5))).then((id) => id && ctx.controller.select([id]));
      return;
    }
    const i = hit(e.screen);
    if (i !== null) {
      selected = i;
      drag = { i, start: e.screen, orig: structuredClone(env), moved: false };
      publish();
      return;
    }
    selected = null;
    publish();
    void ctx.controller.hitTest(e.world, ctx.px(reach(5))).then((id) => {
      if (id && id !== objId) ctx.controller.select([id]);
      else if (!id) leave();
    });
  }

  function move(e: CanvasPointer) {
    if (!drag) {
      const h = objId ? hit(e.screen) : null;
      if (h !== hover) {
        hover = h;
        publish();
      }
      return;
    }
    if (!drag.moved && dist(e.screen, drag.start) <= reach(DRAG_PX)) return;
    drag.moved = true;
    const o = objectNow();
    if (!o || !box) return;
    const n = toNormalized(box, local(o, e.world));
    previewEnv(moveControl(drag.orig, drag.i, { x: Math.round(n.x * 1000) / 1000, y: Math.round(n.y * 1000) / 1000 }, e.shift));
  }

  function up() {
    const d = drag;
    drag = null;
    if (d?.moved) commit();
  }

  function key(e: KeyboardEvent): boolean {
    const mod = e.ctrlKey || e.metaKey;
    if (e.key === 'Escape') {
      if (drag) {
        env = drag.orig;
        drag = null;
        ctx.controller.cancelPreview();
        publish();
        return true;
      }
      if (selected !== null) {
        selected = null;
        publish();
        return true;
      }
      return leave();
    }
    const t = e.target as HTMLElement | null;
    const onCanvas = !t || t === document.body || !!t.closest?.('.k-canvas');
    if (!onCanvas) return false;
    if (e.key === 'Enter' && !mod) return leave();
    if (!objId || drag) return false;
    if ((e.key === 'Delete' || e.key === 'Backspace') && objectNow()?.envelope) {
      flushNudge();
      void setEnvelope(ctx.controller, [objId], null);
      return true;
    }
    const arrows: Record<string, [number, number]> = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] };
    const dir = arrows[e.key];
    if (dir && selected !== null && !mod && !e.altKey) {
      const step = e.shiftKey ? 0.05 : 0.01;
      const cur = selected < 4 ? env.top[selected] : env.bottom[selected - 4];
      previewEnv(moveControl(env, selected, { x: Math.round((cur.x + dir[0] * step) * 1000) / 1000, y: Math.round((cur.y + dir[1] * step) * 1000) / 1000 }));
      if (nudgeTimer !== null) clearTimeout(nudgeTimer);
      nudgeTimer = setTimeout(() => {
        nudgeTimer = null;
        commit();
      }, NUDGE_COMMIT_MS);
      return true;
    }
    return false;
  }

  const menu = (): ToolMenuItem[] => {
    if (!objId) return [];
    const has = !!objectNow()?.envelope;
    return [
      { id: 'envelope.remove', label: 'lettering.envelope.remove', shortcut: 'delete', enabled: has, run: () => void setEnvelope(ctx.controller, [objId!], null) },
      { id: 'envelope.done', label: 'lettering.letters.done', shortcut: 'enter', enabled: true, run: () => void leave() },
    ];
  };

  return {
    id: 'envelope',
    get cursor() {
      return drag ? 'grabbing' : hover !== null ? 'move' : 'default';
    },
    hint: () => (!objId ? 'lettering.hints.envelopeSelect' : status === 'loading' ? 'lettering.hints.lettersLoading' : status === 'unavailable' ? 'lettering.hints.envelopeUnavailable' : 'lettering.hints.envelope'),
    activate() {
      load();
      unsub = ctx.store.subscribe((s, prev) => {
        if (s.design !== prev.design || s.selection !== prev.selection) {
          if (!drag && nudgeTimer === null) load();
          return;
        }
        if (s.view !== prev.view || s.bounds !== prev.bounds) publish();
      });
    },
    down,
    move,
    up,
    key,
    menu,
    cancel() {
      if (drag) {
        env = drag.orig;
        drag = null;
        ctx.controller.cancelPreview();
        publish();
      }
    },
    dispose() {
      flushNudge();
      gen++;
      unsub?.();
      unsub = null;
      ctx.store.setState({ toolPreview: null });
    },
  };
}

/** Label key of an envelope command (for tests). */
export const ENVELOPE_LABEL = cmdLabel('lettering.cmd.envelope');
