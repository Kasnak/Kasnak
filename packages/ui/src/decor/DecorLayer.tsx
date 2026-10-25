// ui-decor (K5): the decorative tools on the canvas, mounted in the overlay SVG (screen space):
//   - linked copies of the selected object's link: mirror axis (drag; snaps to the hoop centre and
//     to 0.5 mm, Alt = free), wreath centre / radius / count knobs, array spacing and count knobs —
//     each drag previews live and is one undo step on release (Esc cancels); a chain badge on every
//     copy (AR-18 … AR-20, D-59);
//   - the radial centre of the selected fill (FS-05), its guide curves (FS-06), split lines (FS-09)
//     and stamps (FS-08) as thin coloured lines;
//   - function pins (SM-03) as small markers: click to choose one (Delete removes it), drag to move.
// The handles' pointer events stop at this layer, so the canvas tool never sees them.

import { memo, useEffect, useMemo, useRef, type PointerEvent as RPointerEvent } from 'react';
import { useTranslation } from 'react-i18next';
import type { KObject, Link, LinkKind, Path, Point, Rect } from '@kasnak/engine-api';
import { useApp, useController } from '../app/context';
import { mapPath, pathToSvg } from '../lib/bezier';
import { screenToWorld } from '../lib/view';
import { badgeColor } from './colors';
import { fillParams, isDecorFill, radialAt, toWorld } from './fills';
import { installDecor } from './install';
import { linkOf, liveCopies, sourceAnchor } from './linkGeometry';
import { ARRAY_MAX, commitLinkDrag, previewLinkKind, wreathCountAt, wreathPoint } from './links';
import { movePin, previewPin } from './pins';
import { decorStore, useDecor, type DecorDrag } from './state';
import { cmdLabel } from '../app/labels';
import { StylesDialog } from './StylesSection';

type ToScreen = (p: Point) => Point;
const SNAP_PX = 6;
/** Copies of all links drawn with badges at most (else only the selected link's). */
const BADGE_LIMIT = 60;
const PIN_LIMIT = 400;

const round = (v: number, step = 0.5) => Math.round(v / step) * step;

export const DecorLayer = memo(function DecorLayer({ toScreen, viewport }: { toScreen: ToScreen; viewport: { width: number; height: number } }) {
  const c = useController();
  useEffect(() => installDecor(c), [c]);
  const tool = useApp((s) => s.tool);
  const sim = useApp((s) => s.simulator.open);
  const design = useApp((s) => s.design);
  const selection = useApp((s) => s.selection);
  const dragging = useApp((s) => s.dragTransform !== null);
  useApp((s) => s.view);
  const sel = selection.length === 1 ? design?.objects.find((o) => o.id === selection[0]) : undefined;
  const info = sel ? linkOf(design, sel.id) : null;
  const interactive = tool === 'select' && !sim && !dragging;
  return (
    <g className="k-decor-layer">
      {!sim && <CopyBadges toScreen={toScreen} selectedLink={info?.link.id ?? null} />}
      {interactive && info && <LinkHandles link={info.link} toScreen={toScreen} viewport={viewport} />}
      {!sim && (tool === 'select' || tool === 'nodes') && sel && isDecorFill(sel) && <FillLines o={sel} toScreen={toScreen} />}
      {interactive && sel && isDecorFill(sel) && fillParams(sel)?.radial_centre && !sel.locked && <RadialHandle o={sel} toScreen={toScreen} />}
      <PinMarkers toScreen={toScreen} interactive={interactive} />
      <StylesDialog />
    </g>
  );
});

/** World point of a pointer event on an overlay element. */
function useWorldAt() {
  const c = useController();
  return (e: RPointerEvent<SVGElement>): Point => {
    const el = e.currentTarget as SVGElement;
    const svg = el.ownerSVGElement ?? el;
    const r = svg.getBoundingClientRect();
    const s = c.store.getState();
    return screenToWorld(s.view, s.viewport, { x: e.clientX - r.left, y: e.clientY - r.top });
  };
}

interface Gesture {
  start: Point;
  moved: boolean;
  onMove: (p: Point, e: RPointerEvent<SVGElement>) => void;
  onEnd: () => void;
}

/** Pointer handlers for a draggable handle: capture, live moves, commit on release, Esc cancels. */
function useHandle() {
  const c = useController();
  const worldAt = useWorldAt();
  const g = useRef<Gesture | null>(null);
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== 'Escape' || !g.current) return;
      e.preventDefault();
      e.stopPropagation();
      g.current = null;
      decorStore(c).setState({ drag: null });
      c.cancelPreview();
    };
    window.addEventListener('keydown', onKey, true);
    return () => window.removeEventListener('keydown', onKey, true);
  }, [c]);
  return (begin: (start: Point) => Omit<Gesture, 'start' | 'moved'> | null) => ({
    onPointerDown: (e: RPointerEvent<SVGElement>) => {
      if (e.button !== 0) return;
      e.stopPropagation();
      e.preventDefault();
      const start = worldAt(e);
      const h = begin(start);
      if (!h) return;
      (e.currentTarget as Element).setPointerCapture?.(e.pointerId);
      g.current = { ...h, start, moved: false };
    },
    onPointerMove: (e: RPointerEvent<SVGElement>) => {
      const cur = g.current;
      if (!cur) return;
      e.stopPropagation();
      const p = worldAt(e);
      if (!cur.moved && Math.hypot(p.x - cur.start.x, p.y - cur.start.y) * c.store.getState().view.zoom < 3) return;
      cur.moved = true;
      cur.onMove(p, e);
    },
    onPointerUp: (e: RPointerEvent<SVGElement>) => {
      const cur = g.current;
      if (!cur) return;
      e.stopPropagation();
      (e.currentTarget as Element).releasePointerCapture?.(e.pointerId);
      g.current = null;
      if (cur.moved) cur.onEnd();
      else decorStore(c).setState({ drag: null });
    },
    onPointerCancel: () => {
      if (!g.current) return;
      g.current = null;
      decorStore(c).setState({ drag: null });
      c.cancelPreview();
    },
  });
}

// ----- linked copies ----------------------------------------------------------------------------

function LinkHandles({ link, toScreen, viewport }: { link: Link; toScreen: ToScreen; viewport: { width: number; height: number } }) {
  const { t } = useTranslation();
  const c = useController();
  const tab = useApp((s) => s.activeTab);
  const source = useApp((s) => s.design?.objects.find((o) => o.id === link.source));
  const drag = useDecor((s) => (s.drag && s.drag.what === 'link' && s.drag.linkId === link.id && s.drag.tab === tab ? s.drag : null));
  const handle = useHandle();
  if (!source || source.locked) return null;
  const kind: LinkKind = drag?.kind ?? link.kind;
  const move = drag?.sourceMove ?? null;
  const anchor0 = sourceAnchor(source);
  const anchor = move ? { x: anchor0.x + move.x, y: anchor0.y + move.y } : anchor0;
  const zoom = c.store.getState().view.zoom;
  const snap = (v: number, alt: boolean) => (alt ? Math.round(v * 100) / 100 : Math.abs(v) * zoom < SNAP_PX ? 0 : round(v));

  const live = (k: LinkKind, sourceMove: Point | null, label: string) => {
    decorStore(c).setState({ drag: { what: 'link', tab, linkId: link.id, kind: k, sourceMove, label } });
    previewLinkKind(c, link.id, k, sourceMove);
  };
  const end = () => {
    const d = decorStore(c).getState().drag;
    if (!d || d.what !== 'link') return;
    void commitLinkDrag(c, link.id, d.kind, d.sourceMove, d.label).then(() => {
      if (decorStore(c).getState().drag === d) decorStore(c).setState({ drag: null });
    });
  };
  const sp = (p: Point) => toScreen(p);

  if (kind.type === 'mirror') {
    const cs = sp(kind.centre);
    const vertical = kind.axis !== 'vertical'; // a left–right mirror has a vertical axis line
    const horizontal = kind.axis !== 'horizontal';
    const axisDrag = (which: 'x' | 'y' | 'both') =>
      handle(() => ({
        onMove: (p, e) => {
          const centre = { x: which === 'y' ? kind.centre.x : snap(p.x, e.altKey), y: which === 'x' ? kind.centre.y : snap(p.y, e.altKey) };
          live({ ...kind, centre }, null, 'decor.cmd.moveAxis');
        },
        onEnd: end,
      }));
    return (
      <g className={`k-decor-link mirror${drag ? ' dragging' : ''}`}>
        {vertical && <line className="k-decor-axis" x1={cs.x} y1={0} x2={cs.x} y2={viewport.height} />}
        {horizontal && <line className="k-decor-axis" x1={0} y1={cs.y} x2={viewport.width} y2={cs.y} />}
        {vertical && <line className="k-decor-axis-hit" x1={cs.x} y1={0} x2={cs.x} y2={viewport.height} {...axisDrag('x')} aria-label={t('decor.canvas.axis')} />}
        {horizontal && <line className="k-decor-axis-hit" x1={0} y1={cs.y} x2={viewport.width} y2={cs.y} {...axisDrag('y')} aria-label={t('decor.canvas.axis')} />}
        <path className="k-decor-knob" d={`M${cs.x} ${cs.y - 7}L${cs.x + 7} ${cs.y}L${cs.x} ${cs.y + 7}L${cs.x - 7} ${cs.y}Z`} {...axisDrag(kind.axis === 'both' ? 'both' : vertical ? 'x' : 'y')} aria-label={t('decor.canvas.axis')} />
      </g>
    );
  }

  if (kind.type === 'wreath') {
    const cs = sp(kind.centre);
    const as = sp(anchor);
    const r = Math.hypot(as.x - cs.x, as.y - cs.y);
    const countAt = sp(wreathPoint(kind.centre, anchor, 1, kind.count));
    const centreDrag = handle(() => ({
      onMove: (p, e) => live({ ...kind, centre: { x: snap(p.x, e.altKey), y: snap(p.y, e.altKey) } }, null, 'decor.cmd.moveCentre'),
      onEnd: end,
    }));
    const countDrag = handle(() => ({
      onMove: (p) => live({ ...kind, count: wreathCountAt(kind.centre, anchor0, p) }, null, 'decor.cmd.wreathCount'),
      onEnd: end,
    }));
    const radiusDrag = handle(() => ({
      onMove: (p) => {
        const r0 = Math.hypot(anchor0.x - kind.centre.x, anchor0.y - kind.centre.y);
        const u = r0 > 1e-6 ? { x: (anchor0.x - kind.centre.x) / r0, y: (anchor0.y - kind.centre.y) / r0 } : { x: 0, y: -1 };
        const want = Math.max(0, (p.x - kind.centre.x) * u.x + (p.y - kind.centre.y) * u.y);
        const r1 = round(want);
        live(kind, { x: u.x * (r1 - r0), y: u.y * (r1 - r0) }, 'decor.cmd.wreathRadius');
      },
      onEnd: end,
    }));
    return (
      <g className={`k-decor-link wreath${drag ? ' dragging' : ''}`}>
        <circle className="k-decor-ring" cx={cs.x} cy={cs.y} r={r} />
        <line className="k-decor-spoke" x1={cs.x} y1={cs.y} x2={countAt.x} y2={countAt.y} />
        <line className="k-decor-spoke" x1={cs.x} y1={cs.y} x2={as.x} y2={as.y} />
        <g className="k-decor-knob centre" transform={`translate(${cs.x} ${cs.y})`} {...centreDrag} aria-label={t('decor.canvas.centre')}>
          <circle r={7} />
          <path d="M-4 0H4M0 -4V4" />
        </g>
        <rect className="k-decor-knob radius" x={as.x - 5} y={as.y - 5} width={10} height={10} rx={2} {...radiusDrag} aria-label={t('decor.canvas.radius')} />
        <g className="k-decor-knob count" transform={`translate(${countAt.x} ${countAt.y})`} {...countDrag} aria-label={t('decor.canvas.count')}>
          <circle r={9} />
          <text y={3.5} textAnchor="middle">
            {kind.count}
          </text>
        </g>
      </g>
    );
  }

  // array

  const at = (r: number, col: number) => sp({ x: anchor.x + col * kind.dx, y: anchor.y + r * kind.dy });
  const dxAt = at(0, Math.min(1, kind.cols - 1) || 1);
  const dyAt = at(Math.min(1, kind.rows - 1) || 1, 0);
  const corner = at(kind.rows - 1, kind.cols - 1);
  const dxDrag = handle(() => ({ onMove: (p, e) => live({ ...kind, dx: e.altKey ? p.x - anchor0.x : round(p.x - anchor0.x) }, null, 'decor.cmd.arraySpacing'), onEnd: end }));
  const dyDrag = handle(() => ({ onMove: (p, e) => live({ ...kind, dy: e.altKey ? p.y - anchor0.y : round(p.y - anchor0.y) }, null, 'decor.cmd.arraySpacing'), onEnd: end }));
  const countDrag = handle(() => ({
    onMove: (p) => {
      const cols = Math.abs(kind.dx) > 1e-6 ? Math.round((p.x - anchor0.x) / kind.dx) + 1 : kind.cols;
      const rows = Math.abs(kind.dy) > 1e-6 ? Math.round((p.y - anchor0.y) / kind.dy) + 1 : kind.rows;
      live({ ...kind, cols: Math.max(1, Math.min(ARRAY_MAX, cols)), rows: Math.max(1, Math.min(ARRAY_MAX, rows)) }, null, 'decor.cmd.arrayCount');
    },
    onEnd: end,
  }));
  const cells: Point[] = [];
  for (let r = 0; r < kind.rows; r++) for (let col = 0; col < kind.cols; col++) cells.push(at(r, col));
  return (
    <g className={`k-decor-link array${drag ? ' dragging' : ''}`}>
      {cells.map((p, i) => (
        <circle key={i} className="k-decor-cell" cx={p.x} cy={p.y} r={2.5} />
      ))}
      {kind.cols > 1 && <rect className="k-decor-knob dx" x={dxAt.x - 6} y={dxAt.y - 6} width={12} height={12} rx={2} {...dxDrag} aria-label={t('decor.canvas.dx')} />}
      {kind.rows > 1 && <rect className="k-decor-knob dy" x={dyAt.x - 6} y={dyAt.y - 6} width={12} height={12} rx={2} {...dyDrag} aria-label={t('decor.canvas.dy')} />}
      <g className="k-decor-knob count" transform={`translate(${corner.x + 14} ${corner.y + 14})`} {...countDrag} aria-label={t('decor.canvas.arrayCount')}>
        <rect x={-16} y={-10} width={32} height={20} rx={10} />
        <text y={4} textAnchor="middle">{`${kind.rows}×${kind.cols}`}</text>
      </g>
    </g>
  );
}

/** A small chain badge at the top-right of every linked copy. */
function CopyBadges({ toScreen, selectedLink }: { toScreen: ToScreen; selectedLink: string | null }) {
  const { t } = useTranslation();
  const links = useApp((s) => s.design?.links);
  const bounds = useApp((s) => s.bounds);
  const items = useMemo(() => {
    const all = links ?? [];
    const total = all.reduce((n, l) => n + liveCopies(l).length, 0);
    const shown = total <= BADGE_LIMIT ? all : all.filter((l) => l.id === selectedLink);
    const out: { id: string; r: Rect; n: number }[] = [];
    shown.forEach((l) => {
      const n = all.indexOf(l);
      for (const id of liveCopies(l)) if (bounds[id]) out.push({ id, r: bounds[id], n });
    });
    return out;
  }, [links, bounds, selectedLink]);
  if (!items.length) return null;
  return (
    <g className="k-decor-badges">
      {items.map(({ id, r, n }) => {
        const p = toScreen({ x: r.max.x, y: r.min.y });
        return (
          <g key={id} className="k-decor-copy-badge" transform={`translate(${p.x + 2} ${p.y - 2})`} style={{ ['--k-decor-badge' as string]: badgeColor(n) }}>
            <title>{t('decor.canvas.copyBadge')}</title>
            <rect x={-1} y={-13} width={16} height={13} rx={4} />
            <path d="M4 -5.5h-1a2 2 0 010-4h1.5M8.5 -9.5h1a2 2 0 010 4H8M5 -7.5h4" />
          </g>
        );
      })}
    </g>
  );
}

// ----- fills -------------------------------------------------------------------------------------

function FillLines({ o, toScreen }: { o: KObject; toScreen: ToScreen }) {
  const f = fillParams(o);
  const draw = (p: Path, cls: string, key: string) => <path key={key} className={cls} d={pathToSvg(mapPath(p, (q) => toScreen(toWorld(o, q))))} />;
  if (!f) return null;
  return (
    <g className="k-decor-fill-lines">
      {(f.guide_curves ?? []).map((p, i) => draw(p, 'k-decor-guide', `g${i}`))}
      {(f.split_lines ?? []).map((p, i) => draw(p, 'k-decor-split', `s${i}`))}
      {(f.stamps ?? []).map((p, i) => draw(p, 'k-decor-stamp', `t${i}`))}
    </g>
  );
}

function RadialHandle({ o, toScreen }: { o: KObject; toScreen: ToScreen }) {
  const { t } = useTranslation();
  const c = useController();
  const tab = useApp((s) => s.activeTab);
  const drag = useDecor((s) => (s.drag && s.drag.what === 'radial' && s.drag.id === o.id && s.drag.tab === tab ? s.drag : null));
  const handle = useHandle();
  const centre = drag?.centre ?? toWorld(o, fillParams(o)!.radial_centre!);
  const cs = toScreen(centre);
  const h = handle(() => ({
    onMove: (p, e) => {
      const q = e.altKey ? p : { x: round(p.x, 0.1), y: round(p.y, 0.1) };
      decorStore(c).setState({ drag: { what: 'radial', tab, id: o.id, centre: q } });
      c.previewBuild((d) => c.buildUpdate(d, [o.id], (x) => radialAt(x, q), ''));
    },
    onEnd: () => {
      const d = decorStore(c).getState().drag;
      if (!d || d.what !== 'radial') return;
      void c.updateObjects([o.id], (x) => radialAt(x, d.centre), cmdLabel('decor.cmd.radialCentre'), { endPreview: true }).then(() => {
        if (decorStore(c).getState().drag === d) decorStore(c).setState({ drag: null });
      });
    },
  }));
  return (
    <g className={`k-decor-knob radial${drag ? ' dragging' : ''}`} transform={`translate(${cs.x} ${cs.y})`} {...h} aria-label={t('decor.canvas.radial')}>
      <title>{t('decor.canvas.radial')}</title>
      <circle r={8} />
      <path d="M-12 0H-5M5 0H12M0 -12V-5M0 5V12" />
    </g>
  );
}

// ----- pins --------------------------------------------------------------------------------------

function PinMarkers({ toScreen, interactive }: { toScreen: ToScreen; interactive: boolean }) {
  const { t } = useTranslation();
  const c = useController();
  const objects = useApp((s) => s.design?.objects);
  const tab = useApp((s) => s.activeTab);
  const selected = useDecor((s) => (s.selectedPin && s.selectedPin.tab === tab ? s.selectedPin : null));
  const drag = useDecor((s) => (s.drag && s.drag.what === 'pin' && s.drag.tab === tab ? s.drag : null));
  const handle = useHandle();
  const pins = useMemo(() => {
    const out: { id: string; index: number; at: Point; kind: string; locked: boolean }[] = [];
    for (const o of objects ?? []) {
      if (!o.visible || !o.pins?.length) continue;
      o.pins.forEach((p, index) => out.push({ id: o.id, index, at: p.at, kind: p.kind, locked: o.locked }));
      if (out.length >= PIN_LIMIT) break;
    }
    return out;
  }, [objects]);
  if (!pins.length) return null;
  return (
    <g className="k-decor-pins">
      {pins.map((p) => {
        const live = drag && drag.what === 'pin' && drag.id === p.id && drag.index === p.index ? drag.at : p.at;
        const s = toScreen(live);
        const isSel = selected?.id === p.id && selected.index === p.index;
        const h =
          interactive && !p.locked
            ? handle(() => {
                decorStore(c).setState({ selectedPin: { tab, id: p.id, index: p.index } });
                return {
                  onMove: (q: Point) => {
                    const at = { x: Math.round(q.x * 100) / 100, y: Math.round(q.y * 100) / 100 };
                    decorStore(c).setState({ drag: { what: 'pin', tab, id: p.id, index: p.index, at } as DecorDrag });
                    previewPin(c, p.id, p.index, at);
                  },
                  onEnd: () => {
                    const d = decorStore(c).getState().drag;
                    if (!d || d.what !== 'pin') return;
                    void movePin(c, d.id, d.index, d.at).then(() => {
                      if (decorStore(c).getState().drag === d) decorStore(c).setState({ drag: null });
                    });
                  },
                };
              })
            : {};
        const label = t(`decor.pin.kinds.${p.kind}`);
        return (
          <g key={`${p.id}-${p.index}`} className={`k-decor-pin ${p.kind}${isSel ? ' selected' : ''}${interactive && !p.locked ? ' interactive' : ''}`} transform={`translate(${s.x} ${s.y})`} {...h} aria-label={label}>
            <title>{label}</title>
            <path d="M0 0L-6 -9H6Z" />
            <circle cx={0} cy={-13} r={6.5} />
            <text y={-10} textAnchor="middle">
              {p.kind === 'trim' ? '✂' : p.kind === 'stop' ? '❚❚' : '∩'}
            </text>
          </g>
        );
      })}
    </g>
  );
}

