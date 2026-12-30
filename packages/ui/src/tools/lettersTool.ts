// ui-lettering (K4) — Letters (LT-10): a handle on every letter of the selected text.
//   drag a handle         move the letter(s) (stored as glyph_overrides; the text stays editable)
//   Shift+drag            size about the letter's baseline centre (Shift+click: add / remove a letter)
//   rotate knob           turn the selected letter(s) about their centres (Shift = 15° steps)
//   square handle         size (like Shift+drag)
//   click                 select a letter (its colour, size and turn in the options chip)
//   shadow diamond        drag the text's shadow (LT-17)
//   arrows                nudge 0.1 mm (Shift 1 mm), Tab / Shift+Tab next / previous letter,
//                         Delete resets the selected letters, Ctrl+A selects all, Enter / Esc leave
// Every drag previews live and is one undo step. The letter positions come from the engine's
// `glyphLayout` (lettering/glyphFeed.ts, lettering/placements.ts) when it has the call, else from
// lettering/probe.ts (measured in a scratch document, or estimated from the outlines).

import type { KObject, Point, TextSpec } from '@kasnak/engine-api';
import { cmdLabel } from '../app/labels';
import { dist, IDENTITY_AFFINE, invert, pointInPolygon, rectContainsPoint, rectFromPoints, snapAngle } from '../lib/geometry';
import { deepClone } from '../lib/objects';
import { screenToWorld } from '../lib/view';
import type { MarksPreview } from './marks';
import type { CanvasPointer, Tool, ToolContext, ToolMenuItem } from './types';
import { lettersOnCanvas, layoutKey, worldDeltaToLetter, type LetterOnCanvas, type TextLayout } from '../lettering/layout';
import { measureLayout } from '../lettering/probe';
import { overrideOf, resetOverrides, rotateVec, withOverrides } from '../lettering/glyphs';
import { singleText } from '../lettering/commands';
import { createGlyphFeed, hasGlyphLayout } from '../lettering/glyphFeed';
import { glyphObjectKey, placementDeltaToLetter, placementsOnCanvas, type EngineLetters } from '../lettering/placements';
import { reach } from '../lib/fingers';

const HIT_PX = 9;
const DRAG_PX = 3;
const NUDGE_COMMIT_MS = 450;
const KNOB_PX = 22;

type Drag =
  | { k: 'move'; start: Point; screen: Point; orig: KObject; moved: boolean; grab: number; shiftClick: boolean }
  | { k: 'scale'; start: Point; screen: Point; orig: KObject; moved: boolean; grab: number; pivot: Point }
  | { k: 'rotate'; start: Point; orig: KObject; moved: boolean; pivot: Point; mirror: number }
  | { k: 'shadow'; start: Point; screen: Point; orig: KObject; moved: boolean }
  | { k: 'marquee'; from: Point; to: Point; screen: Point; add: boolean; moved: boolean };

export function createLettersTool(ctx: ToolContext): Tool {
  let objId: string | null = null;
  let layout: TextLayout | null = null;
  let layoutFor = '';
  let status: 'none' | 'loading' | 'ready' | 'unavailable' = 'none';
  let drag: Drag | null = null;
  let hover: number | 'rotate' | 'scale' | 'shadow' | null = null;
  let unsub: (() => void) | null = null;
  let nudgeTimer: ReturnType<typeof setTimeout> | null = null;
  let pending: KObject | null = null;
  let readout: string | null = null;
  let gen = 0;

  const target = (): KObject | null => singleText(ctx.state());
  const spec = (o: KObject | null): TextSpec | null => (o && o.shape.type === 'text' ? o.shape : null);

  const selected = (): number[] => {
    const s = ctx.state().lettering.letterSel;
    return s && s.id === objId ? s.indices : [];
  };
  const setSelected = (indices: number[]) => {
    const st = ctx.state().lettering;
    const next = objId && indices.length ? { id: objId, indices: [...new Set(indices)].sort((a, b) => a - b) } : null;
    if (JSON.stringify(next) !== JSON.stringify(st.letterSel)) ctx.store.setState({ lettering: { ...st, letterSel: next } });
  };

  // ----- layout ------------------------------------------------------------------------------------

  // The engine's placements (glyphLayout); a version it could not lay out uses the probe instead.
  let failedKey: string | null = null;
  const feed = createGlyphFeed(ctx.controller, {
    answer: (e) => {
      if (e.ref.id !== objId) return;
      status = 'ready';
      publish();
    },
    error: (ref) => {
      if (ref.id !== objId) return;
      failedKey = glyphObjectKey(ref, ctx.state().design?.settings.defaults_version ?? 0);
      layoutFor = '';
      load();
    },
  });
  const useEngine = (o: KObject) => hasGlyphLayout(ctx.controller) && failedKey !== glyphObjectKey(o, ctx.state().design?.settings.defaults_version ?? 0);
  const engineLetters = (): EngineLetters | null => feed.current(objId);

  const load = () => {
    const o = target();
    if (!o) {
      objId = null;
      layout = null;
      status = 'none';
      feed.follow(null);
      publish();
      return;
    }
    if (objId !== o.id) {
      setSelected([]);
      failedKey = null;
    }
    objId = o.id;
    if (useEngine(o)) {
      feed.follow(o);
      status = engineLetters() ? 'ready' : 'loading';
      publish();
      return;
    }
    feed.follow(null);
    const key = layoutKey(spec(o)!);
    if (key === layoutFor && layout) {
      publish();
      return;
    }
    layoutFor = key;
    status = 'loading';
    publish();
    const my = ++gen;
    void measureLayout(ctx.controller, o, ctx.state().outlines[o.id]).then((l) => {
      if (my !== gen) return;
      layout = l;
      status = l ? 'ready' : 'unavailable';
      publish();
    });
  };

  /** The object being edited as shown now (pending drag / nudge result first). */
  const current = (): KObject | null => pending ?? target();

  const canvasLetters = (): LetterOnCanvas[] => {
    const o = current();
    if (!o) return [];
    const e = engineLetters();
    if (e) return placementsOnCanvas(e, o);
    return layout ? lettersOnCanvas(o, layout.letters) : [];
  };

  const geomOf = (index: number) => layout?.letters.find((g) => g.index === index) ?? null;

  /** A world drag delta as a change of letter `index`'s offset (its baseline frame). */
  const toLetter = (base: KObject, s: TextSpec, index: number, world: Point): Point => {
    const e = engineLetters();
    if (e) return placementDeltaToLetter(e, base, index, world);
    const g = geomOf(index);
    return g ? worldDeltaToLetter(base, s, g, world) : { x: 0, y: 0 };
  };

  /** Screen positions of the rotate knob and size handle of the grabbed letter. */
  const knobs = (l: LetterOnCanvas): { rotate: Point; scale: Point } => {
    const c = ctx.toScreen(l.centre);
    const up = rotateVec({ x: 0, y: -1 }, l.angle);
    const half = l.size / 2 / Math.max(1e-9, ctx.px(1));
    const rotate = { x: c.x + up.x * (half + KNOB_PX), y: c.y + up.y * (half + KNOB_PX) };
    const corner = ctx.toScreen(l.corners[1]);
    // away from the letter's own handle, so that a finger can hit either
    const d = dist(corner, c);
    const out = Math.max(1, (reach(HIT_PX) * 2 + 4) / Math.max(1, d));
    return { rotate, scale: { x: c.x + (corner.x - c.x) * out, y: c.y + (corner.y - c.y) * out } };
  };

  const shadowHandle = (): Point | null => {
    const o = current();
    const s = spec(o);
    if (!o || !s?.shadow) return null;
    const b = ctx.state().bounds[o.id];
    if (!b) return null;
    const m = o.transform ?? IDENTITY_AFFINE;
    const off = { x: m[0] * s.shadow.offset.x + m[2] * s.shadow.offset.y, y: m[1] * s.shadow.offset.x + m[3] * s.shadow.offset.y };
    // Drawn at the box's bottom-right corner, moved by the shadow offset × 4 so small offsets are grabbable.
    return { x: b.max.x + off.x * 4, y: b.max.y + off.y * 4 };
  };

  // ----- overlay -----------------------------------------------------------------------------------

  const publish = () => {
    const s = ctx.state();
    const o = current();
    if (!objId || !o) {
      if (s.toolPreview !== null) ctx.store.setState({ toolPreview: null });
      return;
    }
    const sel = new Set(selected());
    const marks: MarksPreview = { kind: 'marks', dots: [], lines: [], polylines: [], labels: [] };
    const ls = canvasLetters();
    const spc = spec(o)!;
    for (const l of ls) {
      const isSel = sel.has(l.index);
      const adjusted = !!spc.glyph_overrides?.some((g) => g.index === l.index);
      if (isSel) marks.polylines!.push({ points: l.corners, closed: true, cls: 'k-letter-frame' });
      marks.dots!.push({ p: l.centre, cls: `k-letter-handle${isSel ? ' selected' : ''}${adjusted ? ' adjusted' : ''}${hover === l.index ? ' hover' : ''}`, r: isSel ? 5 : 4 });
    }
    const grab = ls.find((l) => sel.has(l.index));
    if (grab) {
      const k = knobs(grab);
      const toWorld = (p: Point) => screenToWorld(s.view, s.viewport, p);
      marks.lines!.push({ a: grab.centre, b: toWorld(k.rotate), cls: 'k-letter-stem' });
      marks.dots!.push({ p: toWorld(k.rotate), cls: `k-letter-rotate${hover === 'rotate' ? ' hover' : ''}`, r: 5 });
      marks.dots!.push({ p: toWorld(k.scale), cls: `k-letter-scale${hover === 'scale' ? ' hover' : ''}`, r: 4, shape: 'square' });
    }
    const sh = shadowHandle();
    if (sh) marks.dots!.push({ p: sh, cls: `k-shadow-handle${hover === 'shadow' ? ' hover' : ''}`, r: 6, shape: 'diamond' });
    if (drag?.k === 'marquee' && drag.moved) {
      const r = rectFromPoints(drag.from, drag.to);
      marks.polylines!.push({ points: [r.min, { x: r.max.x, y: r.min.y }, r.max, { x: r.min.x, y: r.max.y }], closed: true, cls: 'k-letter-marquee' });
    }
    const b = s.bounds[o.id];
    if (status !== 'ready' && b) marks.labels!.push({ p: { x: b.min.x, y: b.max.y }, text: ctx.t(status === 'loading' ? 'lettering.letters.measuring' : 'lettering.letters.unavailable'), cls: 'k-letter-note' });
    if (readout && drag) {
      const at = grab?.centre ?? (b ? { x: b.max.x, y: b.min.y } : null);
      if (at) marks.labels!.push({ p: at, text: readout });
    }
    ctx.store.setState({ toolPreview: marks });
  };

  // ----- hit testing -------------------------------------------------------------------------------

  const hitTest = (e: CanvasPointer): number | 'rotate' | 'scale' | 'shadow' | null => {
    const ls = canvasLetters();
    const sel = new Set(selected());
    const grab = ls.find((l) => sel.has(l.index));
    if (grab) {
      const k = knobs(grab);
      if (dist(k.rotate, e.screen) <= reach(HIT_PX)) return 'rotate';
      if (dist(k.scale, e.screen) <= reach(HIT_PX)) return 'scale';
    }
    const sh = shadowHandle();
    if (sh && dist(ctx.toScreen(sh), e.screen) <= reach(HIT_PX) + 1) return 'shadow';
    let best: number | null = null;
    let bd = reach(HIT_PX);
    for (const l of ls) {
      const d = dist(ctx.toScreen(l.centre), e.screen);
      if (d < bd) {
        bd = d;
        best = l.index;
      }
    }
    if (best !== null) return best;
    // Inside a letter's box also grabs it.
    for (const l of ls) if (pointInPolygon(e.world, l.corners)) return l.index;
    return null;
  };

  // ----- edits -------------------------------------------------------------------------------------

  const withSpecOf = (o: KObject, mut: (s: TextSpec) => TextSpec): KObject => (o.shape.type === 'text' ? { ...o, shape: { ...mut(o.shape), type: 'text' } } : o);

  const preview = (o: KObject) => {
    pending = o;
    publish();
    ctx.controller.preview({ type: 'update_object', object: o });
  };

  const commit = (labelKey: string) => {
    const o = pending;
    const id = objId;
    if (!o || !id) return;
    void ctx.controller.updateObjects([id], () => o, cmdLabel(labelKey), { endPreview: true }).then(() => {
      if (pending === o) pending = null;
      publish();
    });
  };

  const flushNudge = () => {
    if (nudgeTimer === null) return;
    clearTimeout(nudgeTimer);
    nudgeTimer = null;
    commit('lettering.cmd.moveLetter');
  };

  const moveBy = (base: KObject, indices: number[], world: Point): KObject =>
    withSpecOf(base, (s) =>
      withOverrides(s, indices, (ov) => {
        const d = toLetter(base, s, ov.index, world);
        return { offset: { x: ov.offset.x + d.x, y: ov.offset.y + d.y } };
      }),
    );

  const nudge = (dx: number, dy: number): boolean => {
    const o = current();
    const idx = selected();
    if (!o || !idx.length) return false;
    preview(moveBy(o, idx, { x: dx, y: dy }));
    if (nudgeTimer !== null) clearTimeout(nudgeTimer);
    nudgeTimer = setTimeout(() => {
      nudgeTimer = null;
      commit('lettering.cmd.moveLetter');
    }, NUDGE_COMMIT_MS);
    return true;
  };

  const resetSelected = (all: boolean): boolean => {
    flushNudge();
    const o = target();
    const idx = selected();
    if (!o || (!all && !idx.length)) return false;
    pending = withSpecOf(o, (s) => resetOverrides(s, all ? null : idx));
    commit(all ? 'lettering.cmd.resetAllLetters' : 'lettering.cmd.resetLetter');
    return true;
  };

  const step = (dir: 1 | -1): boolean => {
    const ls = canvasLetters();
    if (!ls.length) return false;
    const cur = selected();
    const i = cur.length ? ls.findIndex((l) => l.index === (dir > 0 ? cur[cur.length - 1] : cur[0])) : -1;
    const next = ls[(i + dir + ls.length) % ls.length];
    setSelected([next.index]);
    publish();
    return true;
  };

  const leave = (): boolean => {
    flushNudge();
    ctx.controller.setTool('select');
    return true;
  };

  // ----- pointer ---------------------------------------------------------------------------------

  function down(e: CanvasPointer) {
    if (e.button !== 0) return;
    flushNudge();
    const o = target();
    if (!o) {
      void ctx.controller.hitTest(e.world, ctx.px(reach(5))).then((id) => id && ctx.controller.select([id]));
      return;
    }
    const h = hitTest(e);
    const orig = deepClone(o);
    if (h === 'rotate') {
      const grab = canvasLetters().find((l) => selected().includes(l.index));
      if (!grab) return;
      const m = o.transform ?? IDENTITY_AFFINE;
      drag = { k: 'rotate', start: e.world, orig, moved: false, pivot: grab.centre, mirror: m[0] * m[3] - m[1] * m[2] < 0 ? -1 : 1 };
      return;
    }
    if (h === 'scale') {
      const grab = canvasLetters().find((l) => selected().includes(l.index));
      if (!grab) return;
      drag = { k: 'scale', start: e.world, screen: e.screen, orig, moved: false, grab: grab.index, pivot: grab.base };
      return;
    }
    if (h === 'shadow') {
      drag = { k: 'shadow', start: e.world, screen: e.screen, orig, moved: false };
      return;
    }
    if (typeof h === 'number') {
      const sel = selected();
      if (!e.shift && !sel.includes(h)) setSelected([h]);
      publish();
      drag = { k: 'move', start: e.world, screen: e.screen, orig, moved: false, grab: h, shiftClick: e.shift };
      return;
    }
    drag = { k: 'marquee', from: e.world, to: e.world, screen: e.screen, add: e.shift, moved: false };
  }

  function move(e: CanvasPointer) {
    if (!drag) {
      const h = objId ? hitTest(e) : null;
      if (h !== hover) {
        hover = h;
        publish();
      }
      return;
    }
    const d = drag;
    const far = 'screen' in d ? dist(e.screen, d.screen) > reach(DRAG_PX) : true;
    if (!d.moved && !far) return;
    d.moved = true;
    const loc = ctx.t('lettering.letters.unit');
    switch (d.k) {
      case 'move': {
        // Shift+drag on a letter sizes it (LT-10).
        if (d.shiftClick) {
          const l = canvasLetters().find((x) => x.index === d.grab);
          drag = { k: 'scale', start: d.start, screen: d.screen, orig: d.orig, moved: true, grab: d.grab, pivot: l?.base ?? d.start };
          if (!selected().includes(d.grab)) setSelected([...selected(), d.grab]);
          move(e);
          return;
        }
        const delta = { x: e.world.x - d.start.x, y: e.world.y - d.start.y };
        readout = `${delta.x >= 0 ? '+' : ''}${delta.x.toFixed(1)}, ${delta.y >= 0 ? '+' : ''}${delta.y.toFixed(1)} ${loc}`;
        preview(moveBy(d.orig, selected(), delta));
        return;
      }
      case 'scale': {
        const r0 = Math.max(1e-6, dist(d.start, d.pivot));
        const f = dist(e.world, d.pivot) / r0;
        const idx = selected();
        let shown = 1;
        const next = withSpecOf(d.orig, (s) =>
          withOverrides(s, idx, (ov) => {
            const sc = Math.min(5, Math.max(0.2, Math.round(overrideOf(spec(d.orig)!, ov.index).scale * f * 100) / 100));
            if (ov.index === d.grab) shown = sc;
            return { scale: sc };
          }),
        );
        readout = `${Math.round(shown * 100)} %`;
        preview(next);
        return;
      }
      case 'rotate': {
        const a0 = Math.atan2(d.start.y - d.pivot.y, d.start.x - d.pivot.x);
        const a1 = Math.atan2(e.world.y - d.pivot.y, e.world.x - d.pivot.x);
        const delta = (((a1 - a0) * 180) / Math.PI) * d.mirror;
        const idx = selected();
        let shown = 0;
        const next = withSpecOf(d.orig, (s) =>
          withOverrides(s, idx, (ov) => {
            let r = overrideOf(spec(d.orig)!, ov.index).rotation_deg + delta;
            r = e.shift ? snapAngle(r, 15) : Math.round(r);
            r = ((((r + 180) % 360) + 360) % 360) - 180;
            shown = r;
            return { rotation_deg: r };
          }),
        );
        readout = `${shown}°`;
        preview(next);
        return;
      }
      case 'shadow': {
        const s0 = spec(d.orig)?.shadow;
        if (!s0) return;
        const inv = invert(d.orig.transform ?? IDENTITY_AFFINE) ?? IDENTITY_AFFINE;
        // The handle moves 4× the offset (see shadowHandle).
        const w = { x: (e.world.x - d.start.x) / 4, y: (e.world.y - d.start.y) / 4 };
        const l = { x: inv[0] * w.x + inv[2] * w.y, y: inv[1] * w.x + inv[3] * w.y };
        const off = { x: Math.round((s0.offset.x + l.x) * 20) / 20, y: Math.round((s0.offset.y + l.y) * 20) / 20 };
        readout = `${off.x.toFixed(2)}, ${off.y.toFixed(2)} ${loc}`;
        preview(withSpecOf(d.orig, (s) => ({ ...s, shadow: { ...s0, offset: off } })));
        return;
      }
      case 'marquee':
        d.to = e.world;
        publish();
        return;
    }
  }

  function up(e: CanvasPointer) {
    const d = drag;
    drag = null;
    readout = null;
    if (!d) return;
    switch (d.k) {
      case 'move':
        if (!d.moved) {
          // A click: Shift toggles the letter in the selection.
          if (d.shiftClick) {
            const sel = selected();
            setSelected(sel.includes(d.grab) ? sel.filter((i) => i !== d.grab) : [...sel, d.grab]);
          }
          publish();
          return;
        }
        commit('lettering.cmd.moveLetter');
        return;
      case 'scale':
        if (d.moved) commit('lettering.cmd.scaleLetter');
        else publish();
        return;
      case 'rotate':
        if (d.moved) commit('lettering.cmd.rotateLetter');
        else publish();
        return;
      case 'shadow':
        if (d.moved) commit('lettering.cmd.shadowOffset');
        else publish();
        return;
      case 'marquee': {
        if (d.moved) {
          const r = rectFromPoints(d.from, d.to);
          const inside = canvasLetters()
            .filter((l) => rectContainsPoint(r, l.centre))
            .map((l) => l.index);
          setSelected(d.add ? [...selected(), ...inside] : inside);
          publish();
          return;
        }
        if (selected().length && !d.add) {
          setSelected([]);
          publish();
          return;
        }
        void ctx.controller.hitTest(e.world, ctx.px(reach(5))).then((id) => {
          if (id && id !== objId) ctx.controller.select([id]);
          else if (!id) leave();
        });
        return;
      }
    }
  }

  const cancelDrag = (): boolean => {
    if (!drag) return false;
    drag = null;
    readout = null;
    pending = null;
    ctx.controller.cancelPreview();
    publish();
    return true;
  };

  function key(e: KeyboardEvent): boolean {
    const mod = e.ctrlKey || e.metaKey;
    if (e.key === 'Escape') {
      if (cancelDrag()) return true;
      if (selected().length) {
        setSelected([]);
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
    if (mod && !e.altKey && e.key.toLowerCase() === 'a') {
      setSelected(canvasLetters().map((l) => l.index));
      publish();
      return true;
    }
    if (e.key === 'Tab' && !mod && !e.altKey) return step(e.shiftKey ? -1 : 1);
    if ((e.key === 'Delete' || e.key === 'Backspace') && selected().length) return resetSelected(false);
    const arrows: Record<string, [number, number]> = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] };
    const dir = arrows[e.key];
    if (dir && !mod && !e.altKey && selected().length) {
      const s = e.shiftKey ? 1 : 0.1;
      return nudge(dir[0] * s, dir[1] * s);
    }
    return false;
  }

  const menu = (): ToolMenuItem[] => {
    if (!objId) return [];
    const has = selected().length > 0;
    const any = !!spec(target())?.glyph_overrides?.length;
    return [
      { id: 'letters.reset', label: 'lettering.letters.reset', shortcut: 'delete', enabled: has, run: () => resetSelected(false) },
      { id: 'letters.resetAll', label: 'lettering.letters.resetAll', enabled: any, run: () => resetSelected(true) },
      {
        id: 'letters.selectAll',
        label: 'lettering.letters.selectAll',
        shortcut: 'mod+a',
        enabled: true,
        run: () => {
          setSelected(canvasLetters().map((l) => l.index));
          publish();
        },
      },
      { id: 'letters.done', label: 'lettering.letters.done', shortcut: 'enter', enabled: true, run: () => leave() },
    ];
  };

  return {
    id: 'letters',
    get cursor() {
      if (drag) return drag.k === 'marquee' ? 'crosshair' : 'grabbing';
      if (hover === 'rotate') return 'grab';
      if (hover === 'scale') return 'nwse-resize';
      if (hover !== null) return 'move';
      return 'default';
    },
    hint: () => {
      if (!objId) return 'lettering.hints.lettersSelect';
      if (status === 'loading') return 'lettering.hints.lettersLoading';
      if (status === 'unavailable') return 'lettering.hints.lettersUnavailable';
      return selected().length ? 'lettering.hints.lettersSelected' : 'lettering.hints.letters';
    },
    activate() {
      load();
      unsub = ctx.store.subscribe((s, prev) => {
        if (s.design !== prev.design || s.selection !== prev.selection) {
          if (!drag && nudgeTimer === null) {
            pending = null;
            load();
          }
          return;
        }
        if (s.view !== prev.view || s.bounds !== prev.bounds || s.lettering.letterSel !== prev.lettering.letterSel) publish();
        // Outlines arrive after the selection: a layout estimate may use them.
        if (s.outlines !== prev.outlines && status === 'unavailable') {
          layoutFor = '';
          load();
        }
      });
    },
    down,
    move,
    up,
    key,
    menu,
    cancel() {
      cancelDrag();
    },
    dispose() {
      flushNudge();
      gen++;
      feed.dispose();
      unsub?.();
      unsub = null;
      ctx.store.setState({ toolPreview: null });
    },
  };
}
