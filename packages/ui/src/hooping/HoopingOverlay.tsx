// ui-hooping (K5): the hoopings on the canvas (HO-07 … HO-11, HO-06). Mounted inside the canvas
// overlay SVG (CanvasOverlay.tsx); `HoopingFabric` inside the background (CanvasBackground.tsx).
//
//   - every hooping: frame, dashed sewing field, centre cross, number badge (always shown when the
//     design has hoopings — the badge is the sewing order);
//   - hooping mode: the hoops can be dragged (body or badge; Shift = along one axis) and turned
//     (knob above the selected one; snaps to 5° and to 90° within 3°; Shift = 90° steps, Alt =
//     free) — one undo step per drag; the engine's split is shown as coloured parts per hooping and
//     the areas no hooping covers in red; while dragging, the engine's live plan of the dragged
//     placement (`hoopingPlan(preview)`, ui-k45) shows the parts, uncovered areas and registration
//     marks (`marks_out` solid, `marks_in` outlined; also at rest from the committed plan), and until it
//     answers (or without the call) the stitches outside every hooping turn red (UI estimate);
//   - the hoop template grid (HO-06) and the repeat preview with match marks (HO-11).
// Pointer events on the hoops stop at this layer (the canvas tool never sees them); a middle-button
// or Space drag still pans the canvas.

import { memo, useDeferredValue, useEffect, useMemo, useRef, useState, type PointerEvent as RPointerEvent } from 'react';
import { createPortal } from 'react-dom';
import { useTranslation } from 'react-i18next';
import type { Hooping, Point, Polyline } from '@kasnak/engine-api';
import { useApp, useController } from '../app/context';
import { polylinesToSvg } from '../lib/bezier';
import { decodeBuffer } from '../lib/stitchBuffer';
import { screenToWorld, worldToScreen } from '../lib/view';
import { formatNum } from '../lib/format';
import { isInch } from '../lib/units';
import { frameMargin } from '../shell/hoop';
import { useLengthUnit } from '../components/common/useLengthUnit';
import { currentHoop } from '../store/store';
import { EMPTY_HOOPINGS, moveHoopingTo, rotateHoopingTo, selectHooping } from './commands';
import { uncoveredPath } from './coverage';
import { hoopingColor, hoopingFrame, matchMarks, snapRotation, templateGrid, toWorld } from './geometry';
import { installHooping } from './install';
import { gestureActive, shownEnginePlan } from './plan';
import { HoopingPanel } from './HoopingPanel';
import { hoopingStore, useHooping, useHoopingDoc, type HoopingDrag } from './state';

const worldMatrix = (zoom: number, tx: number, ty: number) => `matrix(${zoom} 0 0 ${zoom} ${tx} ${ty})`;
const placement = (h: Hooping) => `translate(${h.center.x} ${h.center.y}) rotate(${h.rotation_deg || 0})`;
const colorVar = (i: number) => ({ ['--k-hooping-color' as string]: hoopingColor(i) });

/** Hoopings with the one being dragged at its live place. */
function useShownHoopings(tab: string): { hoopings: Hooping[]; drag: HoopingDrag | null } {
  const hoopings = useApp((s) => s.design?.hoopings ?? EMPTY_HOOPINGS);
  const drag = useHooping((s) => (s.drag && s.drag.tab === tab ? s.drag : null));
  const shown = useMemo(() => (drag && hoopings[drag.index] ? hoopings.map((h, i) => (i === drag.index ? drag.hooping : h)) : hoopings), [hoopings, drag]);
  return { hoopings: shown, drag };
}

/** One hoop in its own (rotated) frame: frame, field, centre cross. */
function HoopShape({ h }: { h: Hooping }) {
  const hw = h.hoop.width / 2;
  const hh = h.hoop.height / 2;
  const fm = frameMargin(h.hoop);
  const r = Math.min(hw, hh) * 0.08;
  const oval = h.hoop.shape === 'oval';
  return (
    <>
      {oval ? (
        <ellipse className="k-hooping-frame" rx={hw + fm} ry={hh + fm} vectorEffect="non-scaling-stroke" />
      ) : (
        <rect className="k-hooping-frame" x={-hw - fm} y={-hh - fm} width={2 * (hw + fm)} height={2 * (hh + fm)} rx={r + fm} ry={r + fm} vectorEffect="non-scaling-stroke" />
      )}
      {oval ? (
        <ellipse className="k-hooping-field" rx={hw} ry={hh} vectorEffect="non-scaling-stroke" />
      ) : (
        <rect className="k-hooping-field" x={-hw} y={-hh} width={2 * hw} height={2 * hh} vectorEffect="non-scaling-stroke" />
      )}
      <path className="k-hooping-centre" d="M-3 0H3M0 -3V3" vectorEffect="non-scaling-stroke" />
    </>
  );
}

type Handlers = {
  onPointerDown: (e: RPointerEvent<SVGElement>) => void;
  onPointerMove: (e: RPointerEvent<SVGElement>) => void;
  onPointerUp: (e: RPointerEvent<SVGElement>) => void;
  onPointerCancel: () => void;
};

/** Hit area of a hoop (field + frame band). */
function HoopHit({ h, handlers, label }: { h: Hooping; handlers: Handlers; label: string }) {
  const hw = h.hoop.width / 2;
  const hh = h.hoop.height / 2;
  const fm = frameMargin(h.hoop);
  return h.hoop.shape === 'oval' ? (
    <ellipse className="k-hooping-hit" rx={hw + fm} ry={hh + fm} aria-label={label} {...handlers} />
  ) : (
    <rect className="k-hooping-hit" x={-hw - fm} y={-hh - fm} width={2 * (hw + fm)} height={2 * (hh + fm)} aria-label={label} {...handlers} />
  );
}

/**
 * The engine's split: each hooping's parts in its colour, the areas no hooping covers in red. While
 * a hoop is dragged or the overlap previewed, the live plan of the in-progress values (ui-k45).
 */
const PlanParts = memo(function PlanParts({ ids }: { ids: string[] }) {
  const tab = useApp((s) => s.activeTab);
  const revision = useApp((s) => s.doc.revision);
  const plan = useHooping((s) => shownEnginePlan(s, tab, revision).plan);
  const paths = useMemo(() => {
    if (!plan) return null;
    return {
      parts: plan.hoopings.map((p, i) => {
        const k = ids.indexOf(p.id);
        return { d: polylinesToSvg(p.outlines as Polyline[]), color: hoopingColor(k >= 0 ? k : i) };
      }),
      uncovered: polylinesToSvg(plan.uncovered as Polyline[]),
    };
  }, [plan, ids]);
  if (!paths) return null;
  return (
    <g className="k-hooping-plan">
      {paths.parts.map((p, i) => (p.d ? <path key={i} className="k-hooping-part" d={p.d} style={{ fill: p.color, stroke: p.color }} vectorEffect="non-scaling-stroke" /> : null))}
      {paths.uncovered && <path className="k-hooping-uncovered" d={paths.uncovered} vectorEffect="non-scaling-stroke" />}
    </g>
  );
});

/**
 * ui-k45: the engine's registration marks (`marks_out` sewn last: solid; `marks_in` sewn first:
 * outlined), small crosshairs in screen space in the hooping's colour — from the same plan as the
 * parts, so they follow a drag with the engine's live answers.
 */
function PlanMarks({ ids, toScreen }: { ids: string[]; toScreen: (p: Point) => Point }) {
  const tab = useApp((s) => s.activeTab);
  const revision = useApp((s) => s.doc.revision);
  const plan = useHooping((s) => shownEnginePlan(s, tab, revision).plan);
  if (!plan) return null;
  const marks = plan.hoopings.flatMap((p, i) => {
    const k = ids.indexOf(p.id);
    const color = hoopingColor(k >= 0 ? k : i);
    return [...(p.marks_in ?? []).map((m) => ({ m, color, kind: 'in' as const })), ...(p.marks_out ?? []).map((m) => ({ m, color, kind: 'out' as const }))];
  });
  if (!marks.length) return null;
  return (
    <g className="k-hooping-regmarks" aria-hidden data-marks-in={marks.filter((x) => x.kind === 'in').length} data-marks-out={marks.filter((x) => x.kind === 'out').length}>
      {marks.map(({ m, color, kind }, j) => {
        const s = toScreen(m);
        return (
          <g key={j} className={`k-hooping-regmark ${kind}`} transform={`translate(${s.x} ${s.y})`} style={{ ['--k-hooping-color' as string]: color }}>
            <circle r={kind === 'out' ? 3.5 : 6.5} />
            <path d="M-9 0H9M0 -9V9" />
          </g>
        );
      })}
    </g>
  );
}

/** Stitches outside every hooping, red (the UI's estimate; live while a hoop moves). */
const UncoveredStitches = memo(function UncoveredStitches({ hoopings }: { hoopings: Hooping[] }) {
  const pattern = useApp((s) => s.pattern);
  const decoded = useMemo(() => (pattern ? decodeBuffer(pattern.buffer) : null), [pattern]);
  const deferred = useDeferredValue(hoopings);
  const d = useMemo(() => (decoded && deferred.length ? uncoveredPath(decoded, deferred) : ''), [decoded, deferred]);
  if (!d) return null;
  return <path className="k-out-of-hoop k-hooping-out" d={d} vectorEffect="non-scaling-stroke" />;
});

/** HO-06: the hoop's plastic template grid (10 mm, or ½ in with inch units) and centre cross. */
function TemplateGrid({ h }: { h: Hooping }) {
  const unit = useLengthUnit();
  const step = isInch(unit) ? 12.7 : 10;
  const g = useMemo(() => templateGrid(h.hoop, step), [h.hoop, step]);
  return (
    <g className="k-hooping-template" transform={placement(h)} data-step={step}>
      <path className="k-hooping-template-minor" d={g.minor} vectorEffect="non-scaling-stroke" />
      <path className="k-hooping-template-axis" d={g.axis} vectorEffect="non-scaling-stroke" />
    </g>
  );
}

/** HO-11: the proposed repeat (dashed hoops) and the match marks between neighbours. */
function RepeatPreview({ list, world, toScreen }: { list: Hooping[]; world: string; toScreen: (p: Point) => Point }) {
  const marks = useMemo(() => {
    const frames = list.map(hoopingFrame);
    const out: Point[] = [];
    for (let i = 0; i + 1 < frames.length; i++) out.push(...matchMarks(frames[i], frames[i + 1]));
    return out;
  }, [list]);
  return (
    <g className="k-hooping-repeat" data-marks={marks.length}>
      <g transform={world}>
        {list.map((h, i) => (
          <g key={`${h.id}-${i}`} transform={placement(h)} className="k-hooping-ghost">
            <HoopShape h={h} />
          </g>
        ))}
      </g>
      {marks.map((p, i) => {
        const s = toScreen(p);
        return (
          <g key={i} className="k-hooping-mark" transform={`translate(${s.x} ${s.y})`}>
            <circle r={6} />
            <path d="M-9 0H9M0 -9V9" />
          </g>
        );
      })}
    </g>
  );
}

export const HoopingOverlay = memo(function HoopingOverlay() {
  const { t, i18n } = useTranslation();
  const c = useController();
  useEffect(() => installHooping(c), [c]);
  const tab = useApp((s) => s.activeTab);
  const doc = useHoopingDoc(tab);
  const { hoopings, drag } = useShownHoopings(tab);
  const view = useApp((s) => s.view);
  const viewport = useApp((s) => s.viewport);
  const simulatorOpen = useApp((s) => s.simulator.open);
  const hoop = useApp(currentHoop);
  const template = useHooping((s) => s.prefs.template);
  const repeatPreview = useHooping((s) => (s.repeatOpen ? s.repeatPreview : null));
  // ui-k45: the engine's live plan answered for the gesture → it replaces the UI estimate.
  const liveEngine = useHooping((s) => gestureActive(s, tab) && !!s.preview && s.preview.tab === tab && !!s.preview.plan);
  const ids = useMemo(() => hoopings.map((h) => h.id), [hoopings]);
  const space = useRef(false);
  const gesture = useRef<{ index: number; kind: 'move' | 'rotate'; start: Point; base: Hooping; startAngle: number; moved: boolean } | null>(null);

  // Space held = the canvas pans; let those drags through.
  useEffect(() => {
    const down = (e: KeyboardEvent) => {
      if (e.code === 'Space') space.current = true;
    };
    const up = (e: KeyboardEvent) => {
      if (e.code === 'Space') space.current = false;
    };
    window.addEventListener('keydown', down);
    window.addEventListener('keyup', up);
    return () => {
      window.removeEventListener('keydown', down);
      window.removeEventListener('keyup', up);
    };
  }, []);

  const { zoom } = view;
  const tx = viewport.width / 2 - view.centerX * zoom;
  const ty = viewport.height / 2 - view.centerY * zoom;
  const world = worldMatrix(zoom, tx, ty);
  const toScreen = (p: Point): Point => worldToScreen(view, viewport, p);
  const interactive = doc.mode && !simulatorOpen;

  const worldAt = (e: RPointerEvent<SVGElement>): Point => {
    const el = e.currentTarget as SVGElement;
    const svg = el.ownerSVGElement ?? el;
    const r = svg.getBoundingClientRect();
    const s = c.store.getState();
    return screenToWorld(s.view, s.viewport, { x: e.clientX - r.left, y: e.clientY - r.top });
  };

  const handlersFor = (index: number, kind: 'move' | 'rotate'): Handlers => ({
    onPointerDown: (e) => {
      if (!interactive || e.button !== 0 || space.current) return;
      e.stopPropagation();
      e.preventDefault();
      (e.currentTarget as Element).setPointerCapture?.(e.pointerId);
      const base = c.store.getState().design?.hoopings?.[index];
      if (!base) return;
      selectHooping(c, index);
      const start = worldAt(e);
      gesture.current = { index, kind, start, base, startAngle: (Math.atan2(start.y - base.center.y, start.x - base.center.x) * 180) / Math.PI, moved: false };
    },
    onPointerMove: (e) => {
      const g = gesture.current;
      if (!g) return;
      e.stopPropagation();
      const p = worldAt(e);
      const st = hoopingStore(c);
      if (g.kind === 'move') {
        let dx = p.x - g.start.x;
        let dy = p.y - g.start.y;
        if (!g.moved && Math.hypot(dx, dy) * c.store.getState().view.zoom < 3) return;
        g.moved = true;
        if (e.shiftKey) {
          if (Math.abs(dx) >= Math.abs(dy)) dy = 0;
          else dx = 0;
        }
        const center = { x: Math.round((g.base.center.x + dx) * 10) / 10, y: Math.round((g.base.center.y + dy) * 10) / 10 };
        st.setState({ drag: { tab, index: g.index, kind: 'move', hooping: { ...g.base, center } } });
      } else {
        const a = (Math.atan2(p.y - g.base.center.y, p.x - g.base.center.x) * 180) / Math.PI;
        g.moved = true;
        const raw = g.base.rotation_deg + (a - g.startAngle);
        const rot = e.altKey ? Math.round(raw * 10) / 10 : snapRotation(raw, e.shiftKey ? 90 : 5);
        st.setState({ drag: { tab, index: g.index, kind: 'rotate', hooping: { ...g.base, rotation_deg: rot } } });
      }
    },
    onPointerUp: (e) => {
      const g = gesture.current;
      if (!g) return;
      e.stopPropagation();
      (e.currentTarget as Element).releasePointerCapture?.(e.pointerId);
      gesture.current = null;
      const st = hoopingStore(c);
      const d = st.getState().drag;
      if (!g.moved || !d || d.index !== g.index || d.kind === 'nudge') return;
      void (async () => {
        if (g.kind === 'move') await moveHoopingTo(c, g.index, d.hooping.center);
        else await rotateHoopingTo(c, g.index, d.hooping.rotation_deg);
        if (st.getState().drag === d) st.setState({ drag: null });
      })();
    },
    onPointerCancel: () => {
      gesture.current = null;
      const st = hoopingStore(c);
      if (st.getState().drag && st.getState().drag?.kind !== 'nudge') st.setState({ drag: null });
    },
  });

  const order = hoopings.map((_, i) => i).filter((i) => i !== doc.selected);
  if (doc.selected !== null && doc.selected < hoopings.length) order.push(doc.selected);
  const sel = doc.selected !== null ? hoopings[doc.selected] : undefined;
  const templateFor: Hooping[] = !template ? [] : hoopings.length ? (sel ? [sel] : hoopings) : hoop ? [{ id: 'hoop', name: '', hoop, center: { x: 0, y: 0 }, rotation_deg: 0 }] : [];

  // Screen-space decorations: number badges, the turn knob, the angle while turning.
  const badges = hoopings.map((h, i) => {
    const f = hoopingFrame(h);
    const fm = frameMargin(h.hoop);
    const corner = h.hoop.shape === 'oval' ? toWorld(f, -(f.hw + fm) * Math.SQRT1_2, -(f.hh + fm) * Math.SQRT1_2) : toWorld(f, -f.hw - fm, -f.hh - fm);
    return { i, p: toScreen(corner) };
  });
  let knob: { stem: Point; p: Point; angle: number } | null = null;
  if (sel && interactive) {
    const f = hoopingFrame(sel);
    const fm = frameMargin(sel.hoop);
    const top = toScreen(toWorld(f, 0, -f.hh - fm));
    const r = (sel.rotation_deg * Math.PI) / 180;
    knob = { stem: top, p: { x: top.x + Math.sin(r) * 26, y: top.y - Math.cos(r) * 26 }, angle: sel.rotation_deg };
  }

  return (
    <g className={`k-hoopings${doc.mode ? ' mode' : ''}`} data-hooping-count={hoopings.length}>
      <g transform={world}>
        {doc.mode && !simulatorOpen && <PlanParts ids={ids} />}
        {hoopings.length > 0 && !simulatorOpen && !(doc.mode && liveEngine) && <UncoveredStitches hoopings={hoopings} />}
        {order.map((i) => {
          const h = hoopings[i];
          return (
            <g
              key={h.id}
              transform={placement(h)}
              className={`k-hooping${i === doc.selected && doc.mode ? ' selected' : ''}${interactive ? ' interactive' : ''}${doc.view !== null && doc.view !== i ? ' dimmed' : ''}`}
              style={colorVar(i)}
              data-hooping={i}
            >
              <HoopShape h={h} />
              {interactive && <HoopHit h={h} handlers={handlersFor(i, 'move')} label={t('hooping.canvas.hoop', { n: i + 1 })} />}
            </g>
          );
        })}
        {templateFor.map((h) => (
          <TemplateGrid key={`t-${h.id}`} h={h} />
        ))}
      </g>
      {doc.mode && !simulatorOpen && <PlanMarks ids={ids} toScreen={toScreen} />}
      {repeatPreview && <RepeatPreview list={repeatPreview} world={world} toScreen={toScreen} />}
      {badges.map(({ i, p }) => (
        <g
          key={`b${i}`}
          className={`k-hooping-badge${interactive ? ' interactive' : ''}${i === doc.selected && doc.mode ? ' selected' : ''}`}
          transform={`translate(${p.x} ${p.y})`}
          style={colorVar(i)}
          data-badge={i}
          {...(interactive ? handlersFor(i, 'move') : {})}
        >
          <circle r={11} />
          <text y={4} textAnchor="middle">
            {i + 1}
          </text>
        </g>
      ))}
      {knob && doc.selected !== null && (
        <g className="k-hooping-knob" style={colorVar(doc.selected)}>
          <line x1={knob.stem.x} y1={knob.stem.y} x2={knob.p.x} y2={knob.p.y} />
          <circle className="k-hooping-knob-hit" cx={knob.p.x} cy={knob.p.y} r={7} aria-label={t('hooping.canvas.turn')} {...handlersFor(doc.selected, 'rotate')} />
          {drag?.kind === 'rotate' && (
            <text x={knob.p.x + 12} y={knob.p.y - 8}>
              {`${formatNum(knob.angle, i18n.language, 1)}°`}
            </text>
          )}
        </g>
      )}
      <HoopingHost />
    </g>
  );
});

/**
 * The floating hooping panel, rendered into the canvas area (`.k-canvas-wrap`). The layer is a
 * portal child of the canvas in React's tree, so pointer, click and drag events are stopped at its
 * root: they never reach the canvas tool.
 */
function HoopingHost() {
  const tab = useApp((s) => s.activeTab);
  const doc = useHoopingDoc(tab);
  const anchor = useRef<SVGGElement>(null);
  const [host, setHost] = useState<HTMLElement | null>(null);
  useEffect(() => {
    setHost((anchor.current?.closest('.k-canvas-wrap') as HTMLElement | null) ?? null);
  }, []);
  const stop = (e: { stopPropagation: () => void }) => e.stopPropagation();
  return (
    <g ref={anchor} className="k-hooping-anchor">
      {host &&
        doc.mode &&
        createPortal(
          <div
            className="k-hooping-layer"
            onPointerDown={stop}
            onPointerMove={stop}
            onPointerUp={stop}
            onPointerCancel={stop}
            onDoubleClick={stop}
            onContextMenu={stop}
            onDragOver={stop}
            onDrop={stop}
          >
            <HoopingPanel />
          </div>,
          host,
        )}
    </g>
  );
}

/**
 * Fabric under each hooping (CanvasBackground; replaces the single hoop's fabric when the design
 * has hoopings). Follows a hoop while it is dragged.
 */
export const HoopingFabric = memo(function HoopingFabric({ color, onGarment }: { color: string; onGarment: boolean }) {
  const tab = useApp((s) => s.activeTab);
  const { hoopings } = useShownHoopings(tab);
  const view = useApp((s) => s.view);
  const viewport = useApp((s) => s.viewport);
  const { zoom } = view;
  const tx = viewport.width / 2 - view.centerX * zoom;
  const ty = viewport.height / 2 - view.centerY * zoom;
  if (!hoopings.length) return null;
  const cls = `k-hoop-fabric${onGarment ? ' on-garment' : ''}`;
  const style = onGarment ? undefined : { fill: color };
  return (
    <g transform={worldMatrix(zoom, tx, ty)} className="k-hooping-fabric-layer">
      {hoopings.map((h) => {
        const hw = h.hoop.width / 2;
        const hh = h.hoop.height / 2;
        const fm = frameMargin(h.hoop);
        const r = Math.min(hw, hh) * 0.08 + fm;
        return (
          <g key={h.id} transform={placement(h)}>
            {h.hoop.shape === 'oval' ? (
              <ellipse className={cls} style={style} rx={hw + fm} ry={hh + fm} />
            ) : (
              <rect className={cls} style={style} x={-hw - fm} y={-hh - fm} width={2 * (hw + fm)} height={2 * (hh + fm)} rx={r} ry={r} />
            )}
          </g>
        );
      })}
    </g>
  );
});

/** Does the shown design have hoopings? (the single hoop is then not drawn) */
export function useHasHoopings(): boolean {
  return useApp((s) => (s.design?.hoopings?.length ?? 0) > 0);
}
